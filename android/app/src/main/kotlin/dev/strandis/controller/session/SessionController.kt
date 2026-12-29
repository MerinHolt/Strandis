package dev.strandis.controller.session

import dev.strandis.controller.data.ControlSettings
import dev.strandis.controller.data.HostRepository
import dev.strandis.controller.protocol.AuthOkMessage
import dev.strandis.controller.protocol.ManualInput
import dev.strandis.controller.protocol.MouseButton
import dev.strandis.controller.protocol.StreamRequest
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import java.util.concurrent.atomic.AtomicLong

/**
 * Owns the single foreground connection attempt. No auto-reconnect and no background work:
 * the UI calls connect() explicitly and disconnect() when leaving the foreground.
 */
class SessionController(
    private val repository: HostRepository,
    val video: VideoPipeline,
    private val scope: CoroutineScope,
) {
    private val lock = Any()
    private val generationCounter = AtomicLong(0L)
    private val _state = MutableStateFlow<SessionUiState>(SessionUiState.Disconnected)
    val state: StateFlow<SessionUiState> = _state.asStateFlow()

    private val _control = MutableStateFlow(ControlSettings())
    val control: StateFlow<ControlSettings> = _control.asStateFlow()
    private val controlGate = ControlUpdateGate()
    private val controlWrites = Channel<ControlUpdateGate.PendingWrite>(Channel.UNLIMITED)

    @Volatile private var runner: ConnectionRunner? = null

    init {
        // Single sequential writer keeps rapid preference updates persisted in order.
        scope.launch {
            for (write in controlWrites) {
                try {
                    repository.saveControl(write.settings)
                    controlGate.onPersisted(write.version)
                } catch (error: Exception) {
                    // Control preferences are best-effort; the in-memory value stays active.
                }
            }
        }
        scope.launch {
            repository.document.collect { document ->
                // Non-null only before the first local edit; later documents are stale.
                controlGate.onDocument(document.control)?.let { clean -> _control.value = clean }
            }
        }
    }

    fun updateControl(settings: ControlSettings) {
        val write = controlGate.localUpdate(settings)
        _control.value = write.settings
        controlWrites.trySend(write)
    }

    val inputPipeline = InputPipeline(
        scope = scope,
        canSend = { runner?.isActiveControl() == true },
        sender = { events -> runner?.sendInputBatch(events) == true },
    )

    fun currentGeneration(): Long = generationCounter.get()

    fun setState(generation: Long, state: SessionUiState) {
        synchronized(lock) {
            if (generation == generationCounter.get()) _state.value = state
        }
    }

    fun updateState(generation: Long, transform: (SessionUiState) -> SessionUiState) {
        synchronized(lock) {
            if (generation == generationCounter.get()) _state.value = transform(_state.value)
        }
    }

    fun onAuthenticated(
        generation: Long,
        target: ConnectTarget,
        message: AuthOkMessage,
        tlsProtocol: String,
    ) {
        updateState(generation) { current ->
            if (current is SessionUiState.AwaitingPassword || current is SessionUiState.AwaitingApproval) {
                SessionUiState.Active(
                    host = target.host,
                    port = target.port,
                    sessionId = message.sessionId,
                    control = message.control,
                    requested = message.stream,
                    effective = null,
                    streamState = null,
                    tlsProtocol = tlsProtocol,
                )
            } else current
        }
    }

    fun publishError(generation: Long, info: ErrorInfo) {
        synchronized(lock) {
            if (generation == generationCounter.get()) {
                runner = null
                _state.value = SessionUiState.Error(info)
            }
        }
    }

    fun publishDisconnected(generation: Long) {
        synchronized(lock) {
            if (generation == generationCounter.get()) {
                runner = null
                _state.value = SessionUiState.Disconnected
            }
        }
    }

    fun recordHistory(host: String, port: Int, result: String) {
        scope.launch(Dispatchers.IO) {
            try {
                repository.addHistory(host, port, result)
            } catch (error: Exception) {
                // History is best-effort and already bounded.
            }
        }
    }

    fun connect(target: ConnectTarget) {
        val host = ManualInput.normalizeHost(target.host) ?: return
        if (target.port !in 1..65535) return
        val normalized = target.copy(host = host)
        val previous: ConnectionRunner?
        val next: ConnectionRunner
        val generation: Long
        synchronized(lock) {
            previous = runner
            runner = null
            previous?.closeSilently()
            generation = generationCounter.incrementAndGet()
            _state.value = SessionUiState.Connecting(host, target.port)
            next = ConnectionRunner(
                controller = this,
                target = normalized,
                repository = repository,
                video = video,
                inputPipeline = inputPipeline,
                scope = scope,
                generation = generation,
            )
            runner = next
        }
        scope.launch(Dispatchers.IO) { next.run() }
    }

    fun disconnect() {
        var found: ConnectionRunner? = null
        synchronized(lock) {
            found = runner
            if (found == null && _state.value is SessionUiState.Error) {
                _state.value = SessionUiState.Disconnected
            }
        }
        val current = found ?: return
        if (current.authenticated) {
            scope.launch(Dispatchers.IO) { current.gracefulDisconnect() }
        } else {
            current.cancelByUser()
        }
    }

    fun confirmTrust(savePin: Boolean) {
        val current = runner ?: return
        scope.launch(Dispatchers.IO) { current.confirmTrust(savePin) }
    }

    fun submitPassword(password: String) {
        runner?.submitPassword(password)
    }

    fun configureStream(request: StreamRequest): Boolean {
        if (!request.isValid()) return false
        val current = runner ?: return false
        val sent = current.configureStream(request)
        if (sent) {
            updateState(current.generation) { state ->
                if (state is SessionUiState.Active) state.copy(requested = request) else state
            }
        }
        return sent
    }

    fun resetTrust(host: String, port: Int, onDone: () -> Unit = {}) {
        scope.launch(Dispatchers.IO) {
            try {
                repository.resetTrust(host, port)
            } catch (error: Exception) {
                // Nothing secret is involved; the error card stays available.
            }
            synchronized(lock) {
                if (_state.value is SessionUiState.Error) _state.value = SessionUiState.Disconnected
            }
            onDone()
        }
    }

    fun clearError() {
        synchronized(lock) {
            if (_state.value is SessionUiState.Error) _state.value = SessionUiState.Disconnected
        }
    }

    fun pointerMove(x: Int, y: Int) = inputPipeline.pointerMove(x, y)

    fun pointerButton(x: Int, y: Int, button: MouseButton, pressed: Boolean) =
        inputPipeline.pointerButton(x, y, button, pressed)

    fun wheel(x: Int, y: Int, deltaX: Int, deltaY: Int) = inputPipeline.wheel(x, y, deltaX, deltaY)

    fun key(code: String, down: Boolean) = inputPipeline.key(code, down)

    fun text(text: String) = inputPipeline.text(text)

    fun isKeyHeld(code: String): Boolean = inputPipeline.isHeld(code)

    fun isTextBlocked(): Boolean = inputPipeline.isTextBlocked()

    /** Releases locally held keys/buttons; used before teardown and when leaving foreground. */
    fun releaseAllInputs(force: Boolean = true) = inputPipeline.releaseAllNow(force)

    fun shutdown() {
        synchronized(lock) {
            runner?.closeSilently()
            runner = null
            generationCounter.incrementAndGet()
            _state.value = SessionUiState.Disconnected
        }
        video.shutdown()
    }
}
