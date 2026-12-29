package dev.strandis.controller.session

import dev.strandis.controller.data.HistoryResult
import dev.strandis.controller.protocol.ApprovalPendingMessage
import dev.strandis.controller.protocol.AuthErrCode
import dev.strandis.controller.protocol.AuthErrMessage
import dev.strandis.controller.protocol.AuthMode
import dev.strandis.controller.protocol.AuthOkMessage
import dev.strandis.controller.protocol.ErrorMessage
import dev.strandis.controller.protocol.HelloMessage
import dev.strandis.controller.protocol.Limits
import dev.strandis.controller.protocol.PermissionUpdateMessage
import dev.strandis.controller.protocol.PongMessage
import dev.strandis.controller.protocol.PostErrorCode
import dev.strandis.controller.protocol.ProtocolErrorReason
import dev.strandis.controller.protocol.ProtocolException
import dev.strandis.controller.protocol.ServerCodec
import dev.strandis.controller.protocol.ServerMessage
import dev.strandis.controller.protocol.StreamRunState
import dev.strandis.controller.protocol.StreamStateMessage
import dev.strandis.controller.protocol.UnknownServerMessage
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch

internal fun ConnectionRunner.handleJsonPayload(payload: ByteArray) {
    val message: ServerMessage = ServerCodec.decodeForClient(payload, authenticated)
    if (!authenticated) {
        when (message) {
            is HelloMessage -> handleHello(message)
            ApprovalPendingMessage -> handleApprovalPending()
            is AuthErrMessage -> handleAuthErr(message)
            is AuthOkMessage -> handleAuthOk(message)
            is UnknownServerMessage -> throw ProtocolException(ProtocolErrorReason.SchemaViolation, "unknown pre-auth type")
            else -> throw ProtocolException(ProtocolErrorReason.PhaseViolation, "unexpected pre-auth message")
        }
        return
    }
    when (message) {
        is StreamStateMessage -> handleStreamState(message)
        is PermissionUpdateMessage -> handlePermission(message)
        is PongMessage -> handlePong(message)
        is ErrorMessage -> handlePostError(message)
        is AuthOkMessage -> throw ProtocolException(ProtocolErrorReason.PhaseViolation, "duplicate authOk")
        is UnknownServerMessage -> Unit
        else -> throw ProtocolException(ProtocolErrorReason.PhaseViolation, "unexpected post-auth message")
    }
}

internal fun ConnectionRunner.handleHello(message: HelloMessage) {
    if (helloReceived) throw ProtocolException(ProtocolErrorReason.PhaseViolation, "duplicate hello")
    if (message.protocolVersion != Limits.PROTOCOL_VERSION.toLong()) {
        fail(
            ErrorInfo(ConnectionErrorKind.UnsupportedVersion, target.host, target.port),
            HistoryResult.AUTH_FAILED,
        )
        return
    }
    helloReceived = true
    hostName = message.hostName
    authMode = message.authMode
    if (alreadySaved) {
        if (authMode == AuthMode.PASSWORD) {
            controller.setState(
                generation,
                SessionUiState.AwaitingPassword(target.host, target.port, safetyCode, hostName, sent = false),
            )
        } else {
            sendAuth(null)
            if (!terminated.get()) {
                controller.setState(generation, SessionUiState.AwaitingApproval(target.host, target.port, safetyCode))
            }
        }
    } else {
        controller.setState(
            generation,
            SessionUiState.AwaitingTrust(
                host = target.host,
                port = target.port,
                safetyCode = safetyCode,
                pin = pinHex,
                hostName = hostName,
                authMode = authMode,
            ),
        )
    }
}

internal fun ConnectionRunner.handleApprovalPending() {
    if (!authSent || authMode != AuthMode.APPROVAL) {
        throw ProtocolException(ProtocolErrorReason.PhaseViolation, "approvalPending without approval auth")
    }
    controller.setState(generation, SessionUiState.AwaitingApproval(target.host, target.port, safetyCode))
}

internal fun ConnectionRunner.handleAuthOk(message: AuthOkMessage) {
    if (!authSent || authenticated) {
        throw ProtocolException(ProtocolErrorReason.PhaseViolation, "authOk before auth")
    }
    authenticated = true
    controlEnabled = message.control
    lastRxMs = nowNs() / 1_000_000L
    video.resetSession()
    inputPipeline.resetSession()
    controller.onAuthenticated(generation, target, message, tlsProtocol)
    recordHistory(HistoryResult.CONNECTED)
    scope.launch(Dispatchers.IO) {
        try {
            repository.touchConnected(target.host, target.port)
        } catch (error: Exception) {
            // Timestamp update is best-effort.
        }
    }
    startTimers()
}

internal fun ConnectionRunner.handleAuthErr(message: AuthErrMessage) {
    val kind = when (message.code) {
        AuthErrCode.UNSUPPORTED_VERSION -> ConnectionErrorKind.UnsupportedVersion
        AuthErrCode.BUSY -> ConnectionErrorKind.Busy
        AuthErrCode.LOCKED -> ConnectionErrorKind.Locked
        AuthErrCode.INVALID_CREDENTIALS -> ConnectionErrorKind.InvalidCredentials
        AuthErrCode.APPROVAL_DENIED -> ConnectionErrorKind.ApprovalDenied
        AuthErrCode.PROTOCOL_ERROR -> ConnectionErrorKind.Protocol
        AuthErrCode.INTERNAL_ERROR -> ConnectionErrorKind.Internal
        AuthErrCode.TIMEOUT -> ConnectionErrorKind.AuthTimeout
    }
    fail(
        ErrorInfo(
            kind = kind,
            host = target.host,
            port = target.port,
            retryAfterMs = message.retryAfterMs,
            detail = message.message,
        ),
        HistoryResult.AUTH_FAILED,
    )
}

internal fun ConnectionRunner.handlePostError(message: ErrorMessage) {
    if (message.code == PostErrorCode.PERMISSION_DENIED) return
    val kind = if (message.code == PostErrorCode.PROTOCOL_ERROR) {
        ConnectionErrorKind.Protocol
    } else {
        ConnectionErrorKind.Internal
    }
    val history = if (kind == ConnectionErrorKind.Protocol) HistoryResult.PROTOCOL_ERROR else HistoryResult.INTERNAL_ERROR
    fail(ErrorInfo(kind, target.host, target.port, detail = message.message), history)
}

internal fun ConnectionRunner.handleStreamState(message: StreamStateMessage) {
    if (message.state != StreamRunState.RUNNING) {
        video.onStreamStopped()
    }
    controller.updateState(generation) { current ->
        if (current is SessionUiState.Active) {
            current.copy(
                requested = message.requested,
                effective = message.effective,
                streamState = message.state,
            )
        } else current
    }
}

internal fun ConnectionRunner.handlePermission(message: PermissionUpdateMessage) {
    controlEnabled = message.control
    if (!message.control) inputPipeline.clearForRevoke()
    controller.updateState(generation) { current ->
        if (current is SessionUiState.Active) current.copy(control = message.control) else current
    }
}

internal fun ConnectionRunner.handlePong(message: PongMessage) {
    if (message.id != lastPingId || lastPingSentNs == 0L) return
    val elapsedMs = ((System.nanoTime() - lastPingSentNs) / 1_000_000L).coerceAtLeast(0L)
    rttMs = elapsedMs.coerceIn(0, 4_294_967_295L)
    lastPingSentNs = 0L
}

internal fun ConnectionRunner.handleVideoPayload(payload: ByteArray) {
    if (!authenticated) throw ProtocolException(ProtocolErrorReason.VideoNotPostAuth, "video before auth")
    val active = controller.state.value as? SessionUiState.Active
        ?: throw ProtocolException(ProtocolErrorReason.PhaseViolation, "video outside active session")
    if (active.streamState != StreamRunState.RUNNING) {
        throw ProtocolException(ProtocolErrorReason.PhaseViolation, "video while stream not running")
    }
    video.onChunk(payload)
}

private fun nowNs(): Long = System.nanoTime()
