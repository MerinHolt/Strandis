package dev.strandis.controller.protocol

import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

/** Frame envelope: [kind u8][length u32 BE][payload]. */
enum class FrameKind(val code: Int) {
    JSON(1),
    VIDEO_CHUNK(2),
}

enum class SessionPhase { PRE_AUTH, POST_AUTH }

enum class FrameDirection { CLIENT_TO_SERVER, SERVER_TO_CLIENT }

data class Frame(val kind: FrameKind, val payload: ByteArray)

class FrameHeader(val kindCode: Int, val length: Long)

object FrameCodec {
    fun encode(kind: FrameKind, payload: ByteArray): ByteArray {
        val out = ByteArray(Limits.FRAME_HEADER + payload.size)
        out[0] = kind.code.toByte()
        out[1] = ((payload.size ushr 24) and 0xFF).toByte()
        out[2] = ((payload.size ushr 16) and 0xFF).toByte()
        out[3] = ((payload.size ushr 8) and 0xFF).toByte()
        out[4] = (payload.size and 0xFF).toByte()
        payload.copyInto(out, Limits.FRAME_HEADER)
        return out
    }

    fun encodeJson(obj: JsonObject): ByteArray = encode(FrameKind.JSON, JsonCodec.encodeObject(obj))

    /**
     * Validates a 5-byte header against phase, direction, kind and size caps.
     * Never allocates based on attacker-controlled length.
     */
    fun parseHeader(header: ByteArray, phase: SessionPhase, direction: FrameDirection): FrameHeader {
        if (header.size < Limits.FRAME_HEADER) {
            throw ProtocolException(ProtocolErrorReason.TruncatedFrame, "short frame header")
        }
        val kindCode = header[0].toInt() and 0xFF
        val length = ((header[1].toLong() and 0xFF) shl 24) or
            ((header[2].toLong() and 0xFF) shl 16) or
            ((header[3].toLong() and 0xFF) shl 8) or
            (header[4].toLong() and 0xFF)
        val headerParsed = FrameHeader(kindCode, length)
        validateHeader(headerParsed, phase, direction)
        return headerParsed
    }

    private fun validateHeader(header: FrameHeader, phase: SessionPhase, direction: FrameDirection) {
        val kindCode = header.kindCode
        val length = header.length
        when (kindCode) {
            1 -> {
                if (length == 0L) {
                    throw ProtocolException(ProtocolErrorReason.ZeroLength, "zero length json frame")
                }
                val cap = if (phase == SessionPhase.PRE_AUTH) {
                    Limits.PRE_AUTH_JSON_MAX
                } else {
                    Limits.POST_AUTH_JSON_MAX
                }
                if (length > cap) {
                    throw ProtocolException(ProtocolErrorReason.JsonPayloadTooLarge, "json frame exceeds cap")
                }
            }
            2 -> {
                if (phase != SessionPhase.POST_AUTH) {
                    throw ProtocolException(ProtocolErrorReason.VideoNotPostAuth, "video chunk before auth")
                }
                if (direction == FrameDirection.CLIENT_TO_SERVER) {
                    throw ProtocolException(ProtocolErrorReason.VideoFromClient, "client sent video chunk")
                }
                if (length < Limits.VIDEO_PAYLOAD_MIN) {
                    throw ProtocolException(ProtocolErrorReason.VideoPayloadTooShort, "video payload too short")
                }
                if (length > Limits.VIDEO_PAYLOAD_MAX || Limits.FRAME_HEADER + length > Limits.FRAME_MAX) {
                    throw ProtocolException(ProtocolErrorReason.VideoPayloadTooLarge, "video payload too large")
                }
            }
            3, 4 -> throw ProtocolException(ProtocolErrorReason.ReservedKind, "reserved frame kind")
            else -> throw ProtocolException(ProtocolErrorReason.UnknownKind, "unknown frame kind")
        }
        if (header.length < 0) {
            throw ProtocolException(ProtocolErrorReason.UnknownKind, "negative length")
        }
    }

    fun kindName(kindCode: Int): String? = when (kindCode) {
        1 -> "json"
        2 -> "video_chunk"
        3 -> "file_chunk_reserved"
        4 -> "clipboard_text_reserved"
        else -> null
    }
}
