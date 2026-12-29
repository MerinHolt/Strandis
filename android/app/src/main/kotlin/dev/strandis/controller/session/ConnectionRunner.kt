package dev.strandis.controller.session

import dev.strandis.controller.data.HistoryResult
import dev.strandis.controller.data.HostRepository
import dev.strandis.controller.net.TlsConnector
import dev.strandis.controller.net.TlsException
import dev.strandis.controller.net.TlsFailureKind
import dev.strandis.controller.protocol.AuthMessage
import dev.strandis.controller.protocol.AuthMode
import dev.strandis.controller.protocol.ByeMessage
import dev.strandis.controller.protocol.ClientCodec
import dev.strandis.controller.protocol.ConfigureStreamMessage
import dev.strandis.controller.protocol.FrameCodec
import dev.strandis.controller.protocol.FrameKind
import dev.strandis.controller.protocol.InputBatchCodec
import dev.strandis.controller.protocol.InputEvent
import dev.strandis.controller.protocol.ManualInput
import dev.strandis.controller.protocol.ProtocolException
import dev.strandis.controller.protocol.StreamRequest
import java.util.concurrent.atomic.AtomicBoolean
import javax.net.ssl.SSLSocket
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.withTimeoutOrNull

private const val CLOSE_WAIT_MS = 1000L

internal class ConnectionRunner(
    val controller: SessionController,
    val target: ConnectTarget,
    val repository: HostRepository,
    val video: VideoPipeline,
    val inputPipeline: InputPipeline,
    val scope: CoroutineScope,
    val generation: Long,
) {
    val terminated = AtomicBoolean(false)
    private val historyRecorded = AtomicBoolean(false)
    @Volatile var socket: SSLSocket? = null
    @Volatile var writerChannel: Channel<ByteArray>? = null
    @Volatile var writerJob: Job? = null
    @Volatile var timersJob: Job? = null
    @Volatile var closing = false
    @Volatile var authenticated = false
    @Volatile var controlEnabled = false
    @Volatile var authSent = false
    @Volatile var helloReceived = false
    @Volatile var hostName = ""
    @Volatile var authMode = AuthMode.PASSWORD
    @Volatile var pinHex = ""
    @Volatile var safetyCode = ""
    @Volatile var tlsProtocol = ""
    @Volatile var alreadySaved = false
    @Volatile var lastRxMs = nowMs()
    @Volatile var lastPingId = 0L
    @Volatile var lastPingSentNs = 0L
    @Volatile var rttMs = 0L

    fun isCurrent(): Boolean = generation == controller.currentGeneration()

    fun isActiveControl(): Boolean =
        !terminated.get() && !closing && authenticated && controlEnabled

    suspend fun run() {
        val saved = try {
            repository.findSaved(target.host, target.port)
        } catch (error: Exception) {
            null
        }
        if (saved != null && target.invitePin != null && saved.pin != target.invitePin) {
            fail(
                ErrorInfo(
                    ConnectionErrorKind.PinMismatch,
                    target.host,
                    target.port,
                    canResetTrust = true,
                    detail = "invite pin differs from saved pin",
                ),
                HistoryResult.PIN_MISMATCH,
            )
            return
        }
        alreadySaved = saved != null
        val expectedPin = saved?.pin ?: target.invitePin
        val tls = try {
            TlsConnector.connect(
                host = target.host,
                port = target.port,
                expectedPinHex = expectedPin,
                forceUnknownPin = expectedPin == null,
            )
        } catch (error: TlsException) {
            fail(mapTlsError(error, hadSavedPin = saved != null), mapTlsHistory(error))
            return
        } catch (error: Exception) {
            fail(ErrorInfo(ConnectionErrorKind.Network, target.host, target.port), HistoryResult.NETWORK_ERROR)
            return
        }
        if (terminated.get()) {
            TlsConnector.closeQuietly(tls.socket)
            return
        }
        pinHex = tls.pinHex
        safetyCode = tls.safetyCode
        tlsProtocol = tls.tlsProtocol
        socket = tls.socket
        try {
            startWriter(tls.socket)
            readLoop(tls.socket)
        } catch (error: ProtocolException) {
            fail(ErrorInfo(ConnectionErrorKind.Protocol, target.host, target.port), HistoryResult.PROTOCOL_ERROR)
        } catch (error: Exception) {
            if (!terminated.get() && !closing) {
                fail(ErrorInfo(ConnectionErrorKind.Network, target.host, target.port), HistoryResult.NETWORK_ERROR)
            }
        } finally {
            if (!terminated.get() && !closing) {
                fail(ErrorInfo(ConnectionErrorKind.ConnectionClosed, target.host, target.port), HistoryResult.NETWORK_ERROR)
            }
            closeResources()
        }
    }

    suspend fun confirmTrust(savePin: Boolean) {
        if (terminated.get() || closing || !isCurrent() || !helloReceived) return
        if (controller.state.value !is SessionUiState.AwaitingTrust) return
        if (!alreadySaved && savePin) {
            try {
                repository.saveHost(target.host, target.port, pinHex, safetyCode, target.label)
            } catch (error: Exception) {
                fail(ErrorInfo(ConnectionErrorKind.Internal, target.host, target.port), HistoryResult.INTERNAL_ERROR)
                return
            }
            alreadySaved = true
        }
        if (authMode == AuthMode.PASSWORD) {
            controller.updateState(generation) { current ->
                if (current is SessionUiState.AwaitingTrust) {
                    SessionUiState.AwaitingPassword(target.host, target.port, safetyCode, hostName, sent = false)
                } else current
            }
        } else {
            sendAuth(null)
            if (!terminated.get()) {
                controller.updateState(generation) { current ->
                    if (current is SessionUiState.AwaitingTrust) {
                        SessionUiState.AwaitingApproval(target.host, target.port, safetyCode)
                    } else current
                }
            }
        }
    }

    fun submitPassword(password: String) {
        if (terminated.get() || closing || authSent || authMode != AuthMode.PASSWORD) return
        val current = controller.state.value as? SessionUiState.AwaitingPassword ?: return
        if (current.sent) return
        if (!ManualInput.isValidPassword(password)) return
        sendAuth(password.ifEmpty { null })
        if (terminated.get()) return
        controller.updateState(generation) { state ->
            if (state is SessionUiState.AwaitingPassword) state.copy(sent = true) else state
        }
    }

    fun configureStream(request: StreamRequest): Boolean {
        if (terminated.get() || closing || !authenticated) return false
        if (!request.isValid()) return false
        return try {
            enqueue(frameFor(ClientCodec.encode(ConfigureStreamMessage(request))))
        } catch (error: Exception) {
            false
        }
    }

    fun sendInputBatch(events: List<InputEvent>): Boolean {
        if (!isActiveControl() || events.isEmpty()) return false
        return try {
            enqueue(frameFor(InputBatchCodec.encode(events)))
        } catch (error: ProtocolException) {
            false
        }
    }

    suspend fun gracefulDisconnect() {
        if (terminated.get()) return
        val wasActiveControl = isActiveControl()
        if (authenticated) {
            inputPipeline.releaseAllNow(force = wasActiveControl)
            if (!wasActiveControl) inputPipeline.clearForRevoke()
            closing = true
            sendBye()
        } else {
            inputPipeline.resetSession()
            closing = true
        }
        controller.setState(generation, SessionUiState.Closing)
        writerChannel?.close()
        val job = writerJob
        if (job != null) {
            withTimeoutOrNull(CLOSE_WAIT_MS) { job.join() }
        }
        if (!terminated.compareAndSet(false, true)) return
        closeResources()
        controller.publishDisconnected(generation)
    }

    fun cancelByUser() {
        if (!terminated.compareAndSet(false, true)) return
        closing = true
        closeResources()
        if (!authenticated) recordHistory(HistoryResult.CANCELLED)
        controller.publishDisconnected(generation)
    }

    fun closeSilently() {
        terminated.set(true)
        closing = true
        closeResources()
    }

    fun sendBye() {
        try {
            enqueue(frameFor(ClientCodec.encode(ByeMessage)))
        } catch (error: Exception) {
            // Best-effort graceful bye before closing.
        }
    }

    fun sendAuth(password: String?) {
        if (authSent) return
        authSent = true
        try {
            val payload = ClientCodec.encode(AuthMessage(password = password, clientName = "Strandis Android"))
            if (!enqueue(frameFor(payload))) {
                fail(ErrorInfo(ConnectionErrorKind.Network, target.host, target.port), HistoryResult.NETWORK_ERROR)
            }
        } catch (error: Exception) {
            fail(ErrorInfo(ConnectionErrorKind.Protocol, target.host, target.port), HistoryResult.PROTOCOL_ERROR)
        }
    }

    fun frameFor(payload: ByteArray): ByteArray = FrameCodec.encode(FrameKind.JSON, payload)

    fun enqueue(frame: ByteArray): Boolean {
        val channel = writerChannel ?: return false
        return channel.trySend(frame).isSuccess
    }

    fun protocolViolation() {
        fail(ErrorInfo(ConnectionErrorKind.Protocol, target.host, target.port), HistoryResult.PROTOCOL_ERROR)
    }

    fun fail(info: ErrorInfo, historyResult: String?) {
        if (!terminated.compareAndSet(false, true)) return
        closing = true
        if (historyResult != null) recordHistory(historyResult)
        closeResources()
        controller.publishError(generation, info)
    }

    fun recordHistory(result: String) {
        if (!historyRecorded.compareAndSet(false, true)) return
        controller.recordHistory(target.host, target.port, result)
    }

    private fun mapTlsError(error: TlsException, hadSavedPin: Boolean): ErrorInfo {
        val kind = when (error.kind) {
            TlsFailureKind.Network -> ConnectionErrorKind.Network
            TlsFailureKind.Timeout -> ConnectionErrorKind.Timeout
            TlsFailureKind.Handshake -> ConnectionErrorKind.TlsHandshake
            TlsFailureKind.PinMismatch -> ConnectionErrorKind.PinMismatch
            TlsFailureKind.Alpn -> ConnectionErrorKind.Alpn
            TlsFailureKind.Protocol -> ConnectionErrorKind.Protocol
            TlsFailureKind.Cipher -> ConnectionErrorKind.TlsHandshake
            TlsFailureKind.Internal -> ConnectionErrorKind.Internal
        }
        return ErrorInfo(
            kind = kind,
            host = target.host,
            port = target.port,
            canResetTrust = kind == ConnectionErrorKind.PinMismatch && hadSavedPin,
        )
    }

    private fun mapTlsHistory(error: TlsException): String = when (error.kind) {
        TlsFailureKind.PinMismatch -> HistoryResult.PIN_MISMATCH
        TlsFailureKind.Protocol -> HistoryResult.PROTOCOL_ERROR
        TlsFailureKind.Internal -> HistoryResult.INTERNAL_ERROR
        else -> HistoryResult.NETWORK_ERROR
    }

    private fun closeResources() {
        closing = true
        timersJob?.cancel()
        timersJob = null
        writerChannel?.close()
        val job = writerJob
        writerJob = null
        if (job != null) job.cancel()
        TlsConnector.closeQuietly(socket)
        socket = null
        inputPipeline.resetSession()
        video.endSession()
    }

}
