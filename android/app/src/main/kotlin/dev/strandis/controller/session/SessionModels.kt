package dev.strandis.controller.session

import dev.strandis.controller.protocol.AuthMode
import dev.strandis.controller.protocol.StreamEffective
import dev.strandis.controller.protocol.StreamRequest
import dev.strandis.controller.protocol.StreamRunState

enum class ConnectionErrorKind {
    Network,
    Timeout,
    TlsHandshake,
    PinMismatch,
    Alpn,
    Protocol,
    UnsupportedVersion,
    Busy,
    Locked,
    InvalidCredentials,
    ApprovalDenied,
    AuthTimeout,
    Internal,
    ConnectionClosed,
    IdleTimeout,
    WriteTimeout,
}

data class ErrorInfo(
    val kind: ConnectionErrorKind,
    val host: String,
    val port: Int,
    val retryAfterMs: Long? = null,
    val detail: String? = null,
    val canResetTrust: Boolean = false,
)

/** Destination requested by the user (manual form or parsed invite); fp is a pin, never a password. */
data class ConnectTarget(
    val host: String,
    val port: Int,
    val invitePin: String? = null,
    val label: String? = null,
)

sealed interface SessionUiState {
    data object Disconnected : SessionUiState
    data class Connecting(val host: String, val port: Int) : SessionUiState
    data class AwaitingTrust(
        val host: String,
        val port: Int,
        val safetyCode: String,
        val pin: String,
        val hostName: String,
        val authMode: AuthMode,
    ) : SessionUiState
    data class AwaitingPassword(
        val host: String,
        val port: Int,
        val safetyCode: String,
        val hostName: String,
        val sent: Boolean,
    ) : SessionUiState
    data class AwaitingApproval(
        val host: String,
        val port: Int,
        val safetyCode: String,
    ) : SessionUiState
    data class Active(
        val host: String,
        val port: Int,
        val sessionId: Long,
        val control: Boolean,
        val requested: StreamRequest,
        val effective: StreamEffective? = null,
        val streamState: StreamRunState? = null,
        val tlsProtocol: String = "",
    ) : SessionUiState
    data object Closing : SessionUiState
    data class Error(val info: ErrorInfo) : SessionUiState
}
