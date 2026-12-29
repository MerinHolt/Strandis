package dev.strandis.controller.protocol

/** Machine-readable protocol error categories used by tests and UI error mapping. */
enum class ProtocolErrorReason {
    ZeroLength,
    ReservedKind,
    UnknownKind,
    JsonPayloadTooLarge,
    VideoPayloadTooShort,
    VideoPayloadTooLarge,
    VideoFromClient,
    VideoNotPostAuth,
    TruncatedFrame,
    MalformedJson,
    SchemaViolation,
    PhaseViolation,
    DirectionViolation,
    InputTooLarge,
    InvalidChunkFlags,
    InvalidChunkFrameId,
    InvalidChunkOffset,
    InvalidChunkTotalLen,
    InvalidChunkData,
    UnexpectedContinuation,
    PartialFrameDropped,
}

class ProtocolException(
    val reason: ProtocolErrorReason,
    message: String,
) : Exception(message)

/** Shared protocol limits from docs/PROTOCOL.md (v1). */
object Limits {
    const val PRE_AUTH_JSON_MAX = 4096
    const val POST_AUTH_JSON_MAX = 65536
    const val INPUT_JSON_MAX = 4096
    const val VIDEO_CHUNK_HEADER = 13
    const val VIDEO_PAYLOAD_MIN = 14
    const val VIDEO_PAYLOAD_MAX = 16379
    const val VIDEO_DATA_MIN = 1
    const val VIDEO_DATA_MAX = 16366
    const val VIDEO_FRAME_TOTAL_MIN = 1
    const val VIDEO_FRAME_TOTAL_MAX = 2097152
    const val FRAME_HEADER = 5
    const val FRAME_MAX = 16384
    const val MAX_INPUT_EVENTS = 64
    const val MAX_TEXT_UTF8 = 1024
    const val MAX_PASSWORD_UTF8 = 256
    const val MAX_NAME_CODE_POINTS = 64
    const val MAX_MESSAGE_CODE_POINTS = 256
    const val MAX_REASON_CODE_POINTS = 128
    const val MAX_INVITE_BYTES = 512
    const val MAX_HOSTNAME_LENGTH = 253
    const val PROTOCOL_VERSION = 1
    const val ALPN = "strandis/1"
    const val FLAG_FIRST = 1
    const val FLAG_LAST = 2
    const val STREAM_DEFAULT_WIDTH = 1600
    const val STREAM_DEFAULT_FPS = 15
    const val STREAM_DEFAULT_QUALITY = 55
}

fun utf8Size(text: String): Int = text.toByteArray(Charsets.UTF_8).size

fun codePointLength(text: String): Int = text.codePointCount(0, text.length)
