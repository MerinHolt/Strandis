package dev.strandis.controller.protocol

import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.long
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test

class VideoChunkTest {
    private val doc = Fixtures.jsonObject("golden/video_chunks.json")

    private fun chunkPayload(chunk: kotlinx.serialization.json.JsonObject): ByteArray {
        val frameId = chunk["frameId"]!!.jsonPrimitive.long
        val offset = chunk["offset"]!!.jsonPrimitive.long
        val totalLen = chunk["totalLen"]!!.jsonPrimitive.long
        val flags = chunk["flags"]!!.jsonPrimitive.int
        val dataLength = chunk["dataLength"]!!.jsonPrimitive.int
        val dataHex = chunk["dataHex"]?.let { if (it is JsonNull) null else it.jsonPrimitive.content }
        val data = if (dataHex != null) Fixtures.hex(dataHex) else ByteArray(dataLength)
        assertEquals("fixture dataLength", dataLength, data.size)
        val header = VideoChunkCodec.encodeHeader(frameId, offset, totalLen, flags)
        val out = ByteArray(header.size + data.size)
        header.copyInto(out)
        data.copyInto(out, header.size)
        return out
    }

    @Test
    fun validSequencesAssembleExpectedFrames() {
        val valid = doc["valid"] as JsonArray
        assertEquals(4, valid.size)
        for (element in valid) {
            val entry = element.jsonObject
            val name = entry["name"]!!.jsonPrimitive.content
            val assembler = ChunkAssembler()
            val completedIds = ArrayList<Long>()
            val completedHex = ArrayList<String>()
            val droppedIds = ArrayList<Long>()
            for (chunkElement in entry["chunks"]!!.jsonArray) {
                val outcome = assembler.accept(chunkPayload(chunkElement.jsonObject))
                outcome.droppedFrameId?.let { droppedIds.add(it) }
                outcome.completed?.let {
                    completedIds.add(it.frameId)
                    completedHex.add(Fixtures.toHex(it.jpeg))
                    assertTrue("$name frame size", it.jpeg.size in Limits.VIDEO_FRAME_TOTAL_MIN..Limits.VIDEO_FRAME_TOTAL_MAX)
                }
            }
            val expected = entry["expected"]!!.jsonObject
            val expIds = expected["completedFrameIds"]!!.jsonArray.map { it.jsonPrimitive.long }
            val expHex = expected["completedHex"]!!.jsonArray.map { it.jsonPrimitive.content }
            val expDropped = expected["droppedFrameIds"]!!.jsonArray.map { it.jsonPrimitive.long }
            assertEquals("$name ids", expIds, completedIds)
            assertEquals("$name payloads", expHex, completedHex)
            assertEquals("$name dropped", expDropped, droppedIds)
        }
    }

    @Test
    fun headerVectorsEncodeAndValidate() {
        val vectors = doc["headerVectors"] as JsonArray
        assertEquals(4, vectors.size)
        for (element in vectors) {
            val entry = element.jsonObject
            val name = entry["name"]!!.jsonPrimitive.content
            val frameId = entry["frameId"]!!.jsonPrimitive.long
            val offset = entry["offset"]!!.jsonPrimitive.long
            val totalLen = entry["totalLen"]!!.jsonPrimitive.long
            val flags = entry["flags"]!!.jsonPrimitive.int
            val dataLength = entry["dataLength"]!!.jsonPrimitive.int
            val headerHex = entry["headerHex"]!!.jsonPrimitive.content
            val payloadLength = entry["payloadLength"]!!.jsonPrimitive.int
            val frameLength = entry["frameLength"]!!.jsonPrimitive.int
            assertArrayEquals("$name header", Fixtures.hex(headerHex), VideoChunkCodec.encodeHeader(frameId, offset, totalLen, flags))
            assertEquals("$name payload length", payloadLength, Limits.VIDEO_CHUNK_HEADER + dataLength)
            assertEquals("$name frame length", frameLength, Limits.FRAME_HEADER + payloadLength)
            assertTrue("$name frame bound", frameLength <= Limits.FRAME_MAX)
            val payload = ByteArray(payloadLength)
            Fixtures.hex(headerHex).copyInto(payload)
            val parsed = VideoChunkCodec.parse(payload)
            assertEquals("$name parsed frameId", frameId, parsed.frameId)
            assertEquals("$name parsed offset", offset, parsed.offset)
            assertEquals("$name parsed totalLen", totalLen, parsed.totalLen)
            assertEquals("$name parsed flags", flags, parsed.flags)
            assertEquals("$name parsed dataLength", dataLength, parsed.data.size)
        }
    }

    @Test
    fun invalidChunksRejected() {
        val invalid = doc["invalid"] as JsonArray
        assertEquals(16, invalid.size)
        for (element in invalid) {
            val entry = element.jsonObject
            val name = entry["name"]!!.jsonPrimitive.content
            val assembler = ChunkAssembler()
            try {
                for (chunkElement in entry["chunks"]!!.jsonArray) {
                    assembler.accept(chunkPayload(chunkElement.jsonObject))
                }
                fail("invalid chunk sequence accepted: $name")
            } catch (expected: ProtocolException) {
                assertTrue("$name reason", expected.reason != ProtocolErrorReason.MalformedJson)
            }
        }
    }

    @Test
    fun parseRejectsOutOfRangePayloadSizes() {
        try {
            VideoChunkCodec.parse(ByteArray(13))
            fail("empty data accepted")
        } catch (expected: ProtocolException) {
            assertEquals(ProtocolErrorReason.VideoPayloadTooShort, expected.reason)
        }
        try {
            VideoChunkCodec.parse(ByteArray(Limits.VIDEO_PAYLOAD_MAX + 1))
            fail("oversize payload accepted")
        } catch (expected: ProtocolException) {
            assertEquals(ProtocolErrorReason.VideoPayloadTooLarge, expected.reason)
        }
    }

    @Test
    fun resetDropsPartialFrame() {
        val assembler = ChunkAssembler()
        val partial = chunkPayload(
            Fixtures.json.parseToJsonElement(
                "{\"frameId\":9,\"offset\":0,\"totalLen\":8,\"flags\":1,\"dataHex\":\"01020304\",\"dataLength\":4}",
            ).jsonObject,
        )
        val outcome = assembler.accept(partial)
        assertEquals(null, outcome.completed)
        assertTrue(assembler.hasPartial)
        assertEquals(9L, assembler.reset())
        assertEquals(null, assembler.reset())
    }
}
