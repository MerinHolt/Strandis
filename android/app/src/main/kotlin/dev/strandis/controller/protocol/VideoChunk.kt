package dev.strandis.controller.protocol

data class CompleteFrame(val frameId: Long, val jpeg: ByteArray)

data class VideoChunk(
    val frameId: Long,
    val offset: Long,
    val totalLen: Long,
    val flags: Int,
    val data: ByteArray,
)

data class ChunkOutcome(
    val completed: CompleteFrame?,
    val droppedFrameId: Long?,
    val acceptedDataBytes: Int,
)

object VideoChunkCodec {
    fun parse(payload: ByteArray): VideoChunk {
        if (payload.size < Limits.VIDEO_PAYLOAD_MIN) {
            throw ProtocolException(ProtocolErrorReason.VideoPayloadTooShort, "chunk payload too short")
        }
        if (payload.size > Limits.VIDEO_PAYLOAD_MAX) {
            throw ProtocolException(ProtocolErrorReason.VideoPayloadTooLarge, "chunk payload too large")
        }
        val frameId = readU32(payload, 0)
        val offset = readU32(payload, 4)
        val totalLen = readU32(payload, 8)
        val flags = payload[12].toInt() and 0xFF
        if ((flags and 0xFC) != 0) {
            throw ProtocolException(ProtocolErrorReason.InvalidChunkFlags, "reserved flag bits")
        }
        val dataLength = payload.size - Limits.VIDEO_CHUNK_HEADER
        if (dataLength < Limits.VIDEO_DATA_MIN || dataLength > Limits.VIDEO_DATA_MAX) {
            throw ProtocolException(ProtocolErrorReason.VideoPayloadTooLarge, "chunk data length")
        }
        if (totalLen < Limits.VIDEO_FRAME_TOTAL_MIN || totalLen > Limits.VIDEO_FRAME_TOTAL_MAX) {
            throw ProtocolException(ProtocolErrorReason.InvalidChunkTotalLen, "totalLen out of range")
        }
        val data = payload.copyOfRange(Limits.VIDEO_CHUNK_HEADER, payload.size)
        return VideoChunk(frameId, offset, totalLen, flags, data)
    }

    fun encodeChunk(chunk: VideoChunk): ByteArray {
        val out = ByteArray(Limits.VIDEO_CHUNK_HEADER + chunk.data.size)
        writeU32(out, 0, chunk.frameId)
        writeU32(out, 4, chunk.offset)
        writeU32(out, 8, chunk.totalLen)
        out[12] = chunk.flags.toByte()
        chunk.data.copyInto(out, Limits.VIDEO_CHUNK_HEADER)
        return out
    }

    fun encodeHeader(frameId: Long, offset: Long, totalLen: Long, flags: Int): ByteArray {
        val out = ByteArray(Limits.VIDEO_CHUNK_HEADER)
        writeU32(out, 0, frameId)
        writeU32(out, 4, offset)
        writeU32(out, 8, totalLen)
        out[12] = flags.toByte()
        return out
    }

    private fun readU32(bytes: ByteArray, at: Int): Long =
        ((bytes[at].toLong() and 0xFF) shl 24) or
            ((bytes[at + 1].toLong() and 0xFF) shl 16) or
            ((bytes[at + 2].toLong() and 0xFF) shl 8) or
            (bytes[at + 3].toLong() and 0xFF)

    private fun writeU32(bytes: ByteArray, at: Int, value: Long) {
        bytes[at] = ((value ushr 24) and 0xFF).toByte()
        bytes[at + 1] = ((value ushr 16) and 0xFF).toByte()
        bytes[at + 2] = ((value ushr 8) and 0xFF).toByte()
        bytes[at + 3] = (value and 0xFF).toByte()
    }
}

/** Single in-flight frame chunk assembler. One instance per connection. */
class ChunkAssembler {
    private var partialId: Long = -1
    private var partialTotal: Int = 0
    private var partialLen: Int = 0
    private var buffer: ByteArray? = null

    val hasPartial: Boolean get() = buffer != null

    fun accept(payload: ByteArray): ChunkOutcome {
        val chunk = VideoChunkCodec.parse(payload)
        val isFirst = (chunk.flags and Limits.FLAG_FIRST) != 0
        val isLast = (chunk.flags and Limits.FLAG_LAST) != 0
        val data = chunk.data
        var droppedId: Long? = null
        if (isFirst) {
            if (chunk.offset != 0L) {
                throw ProtocolException(ProtocolErrorReason.InvalidChunkOffset, "FIRST offset must be zero")
            }
            if (buffer != null) {
                droppedId = partialId
                clearPartial()
            }
            val total = chunk.totalLen
            if (data.size.toLong() > total) {
                throw ProtocolException(ProtocolErrorReason.InvalidChunkData, "data exceeds totalLen")
            }
            if (isLast) {
                if (data.size.toLong() != total) {
                    throw ProtocolException(ProtocolErrorReason.InvalidChunkData, "LAST before totalLen")
                }
                return ChunkOutcome(CompleteFrame(chunk.frameId, data), droppedId, data.size)
            }
            if (data.size.toLong() >= total) {
                throw ProtocolException(ProtocolErrorReason.InvalidChunkData, "non-LAST reaches totalLen")
            }
            val newBuffer = ByteArray(total.toInt())
            data.copyInto(newBuffer, 0)
            buffer = newBuffer
            partialId = chunk.frameId
            partialTotal = total.toInt()
            partialLen = data.size
            return ChunkOutcome(null, droppedId, data.size)
        }

        val current = buffer
            ?: throw ProtocolException(ProtocolErrorReason.UnexpectedContinuation, "continuation without partial")
        if (chunk.frameId != partialId) {
            throw ProtocolException(ProtocolErrorReason.InvalidChunkFrameId, "frameId mismatch")
        }
        if (chunk.offset != partialLen.toLong()) {
            throw ProtocolException(ProtocolErrorReason.InvalidChunkOffset, "offset not contiguous")
        }
        if (chunk.totalLen != partialTotal.toLong()) {
            throw ProtocolException(ProtocolErrorReason.InvalidChunkTotalLen, "totalLen changed")
        }
        val end = chunk.offset + data.size
        if (end > partialTotal.toLong()) {
            throw ProtocolException(ProtocolErrorReason.InvalidChunkData, "chunk exceeds totalLen")
        }
        data.copyInto(current, partialLen)
        partialLen += data.size
        if (isLast) {
            if (end != partialTotal.toLong()) {
                throw ProtocolException(ProtocolErrorReason.InvalidChunkData, "LAST before totalLen")
            }
            val frame = CompleteFrame(partialId, current.copyOf(partialTotal))
            clearPartial()
            return ChunkOutcome(frame, droppedId, data.size)
        }
        if (end >= partialTotal.toLong()) {
            throw ProtocolException(ProtocolErrorReason.InvalidChunkData, "non-LAST reaches totalLen")
        }
        return ChunkOutcome(null, droppedId, data.size)
    }

    /** Discards any partial frame (stream pause/reset), returning its id if one was dropped. */
    fun reset(): Long? {
        if (buffer == null) return null
        val id = partialId
        clearPartial()
        return id
    }

    private fun clearPartial() {
        buffer = null
        partialId = -1
        partialTotal = 0
        partialLen = 0
    }
}
