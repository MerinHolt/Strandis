package dev.strandis.controller.protocol

enum class AuthMode(val wire: String) {
    PASSWORD("password"),
    APPROVAL("approval");

    companion object {
        fun fromWire(value: String): AuthMode? = entries.firstOrNull { it.wire == value }
    }
}

enum class AuthErrCode(val wire: String) {
    UNSUPPORTED_VERSION("unsupportedVersion"),
    BUSY("busy"),
    LOCKED("locked"),
    INVALID_CREDENTIALS("invalidCredentials"),
    APPROVAL_DENIED("approvalDenied"),
    PROTOCOL_ERROR("protocolError"),
    INTERNAL_ERROR("internalError"),
    TIMEOUT("timeout");

    companion object {
        fun fromWire(value: String): AuthErrCode? = entries.firstOrNull { it.wire == value }
    }
}

enum class PostErrorCode(val wire: String) {
    PROTOCOL_ERROR("protocolError"),
    PERMISSION_DENIED("permissionDenied"),
    INTERNAL_ERROR("internalError");

    companion object {
        fun fromWire(value: String): PostErrorCode? = entries.firstOrNull { it.wire == value }
    }
}

enum class StreamRunState(val wire: String) {
    RUNNING("running"),
    PAUSED("paused"),
    STOPPED("stopped"),
    ERROR("error");

    companion object {
        fun fromWire(value: String): StreamRunState? = entries.firstOrNull { it.wire == value }
    }
}

data class StreamRequest(
    val maxWidth: Int = Limits.STREAM_DEFAULT_WIDTH,
    val maxFps: Int = Limits.STREAM_DEFAULT_FPS,
    val quality: Int = Limits.STREAM_DEFAULT_QUALITY,
) {
    fun isValid(): Boolean =
        maxWidth in 640..2560 && maxWidth % 2 == 0 && maxFps in 5..24 && quality in 40..85
}

data class StreamEffective(
    val width: Int,
    val height: Int,
    val fps: Int,
    val quality: Int,
) {
    fun isValid(): Boolean =
        width in 2..2560 && width % 2 == 0 && height in 2..8192 && height % 2 == 0 &&
            fps in 5..24 && quality in 40..85
}

sealed interface ClientMessage

data class AuthMessage(
    val password: String? = null,
    val clientName: String = DEFAULT_CLIENT_NAME,
) : ClientMessage {
    companion object {
        const val DEFAULT_CLIENT_NAME = "Strandis Android"
    }
}

data class ConfigureStreamMessage(val request: StreamRequest) : ClientMessage

data class StreamStatsMessage(
    val framesReceived: ULong,
    val framesDropped: ULong,
    val bytesReceived: ULong,
    val decodeMsAvg: Long,
    val rttMs: Long,
) : ClientMessage

data class InputMessage(val events: List<InputEvent>) : ClientMessage

data class PingMessage(val id: Long, val clientTimeMs: ULong) : ClientMessage

data object ByeMessage : ClientMessage

data class UnknownClientMessage(val type: String) : ClientMessage

sealed interface ServerMessage

data class HelloMessage(
    val protocolVersion: Long,
    val hostName: String,
    val authMode: AuthMode,
) : ServerMessage

data object ApprovalPendingMessage : ServerMessage

data class AuthOkMessage(
    val protocolVersion: Int,
    val sessionId: Long,
    val control: Boolean,
    val stream: StreamRequest,
) : ServerMessage

data class AuthErrMessage(
    val code: AuthErrCode,
    val message: String?,
    val retryAfterMs: Long?,
) : ServerMessage

data class StreamStateMessage(
    val state: StreamRunState,
    val requested: StreamRequest,
    val effective: StreamEffective,
    val reason: String?,
) : ServerMessage

data class PermissionUpdateMessage(val control: Boolean) : ServerMessage

data class PongMessage(val id: Long, val clientTimeMs: ULong) : ServerMessage

data class ErrorMessage(
    val code: PostErrorCode,
    val message: String?,
) : ServerMessage

data class UnknownServerMessage(val type: String) : ServerMessage
