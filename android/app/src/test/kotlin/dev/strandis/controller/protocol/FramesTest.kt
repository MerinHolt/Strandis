package dev.strandis.controller.protocol

import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.long
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test

class FramesTest {
    private val doc = Fixtures.jsonObject("golden/frames.json")

    private fun phaseFor(entry: JsonObject): SessionPhase {
        val name = entry["name"]!!.jsonPrimitive.content
        val messageName = entry["messageName"]?.jsonPrimitive?.content ?: ""
        return if (entry["kind"]!!.jsonPrimitive.int == 1 &&
            (messageName.startsWith("hello") || messageName.startsWith("auth") && !messageName.startsWith("authOk"))
        ) {
            SessionPhase.PRE_AUTH
        } else {
            SessionPhase.POST_AUTH
        }
    }

    private fun directionFor(value: String): FrameDirection =
        if (value == "client->server") FrameDirection.CLIENT_TO_SERVER else FrameDirection.SERVER_TO_CLIENT

    @Test
    fun validFramesParseAndReencodeExactly() {
        val frames = doc["frames"] as JsonArray
        assertEquals(14, frames.size)
        for (element in frames) {
            val entry = element.jsonObject
            val name = entry["name"]!!.jsonPrimitive.content
            val frameBytes = Fixtures.hex(entry["frameHex"]!!.jsonPrimitive.content)
            val payloadBytes = Fixtures.hex(entry["payloadHex"]!!.jsonPrimitive.content)
            val kind = entry["kind"]!!.jsonPrimitive.int
            val payloadLength = entry["payloadLength"]!!.jsonPrimitive.long.toInt()
            val direction = directionFor(entry["direction"]!!.jsonPrimitive.content)
            val phase = phaseFor(entry)

            assertEquals("$name payload length", payloadLength, payloadBytes.size)
            assertEquals("$name frame length", 5 + payloadLength, frameBytes.size)
            val header = FrameCodec.parseHeader(frameBytes.copyOfRange(0, 5), phase, direction)
            assertEquals("$name kind", kind, header.kindCode)
            assertEquals("$name length", payloadLength.toLong(), header.length)
            assertArrayEquals("$name payload", payloadBytes, frameBytes.copyOfRange(5, frameBytes.size))

            val frameKind = if (kind == 1) FrameKind.JSON else FrameKind.VIDEO_CHUNK
            val encoded = FrameCodec.encode(frameKind, payloadBytes)
            assertArrayEquals("$name re-encoded", frameBytes, encoded)

            if (kind == 1) {
                val msgObj = JsonCodec.parseStrict(payloadBytes)
                val wireType = msgObj["type"]!!.jsonPrimitive.content
                if (entry["messageName"]!!.jsonPrimitive.content.startsWith("hello")) {
                    assertEquals("hello", wireType)
                } else {
                    assertTrue("$name json type", wireType.isNotEmpty())
                }
                if (direction == FrameDirection.CLIENT_TO_SERVER) {
                    ClientCodec.decode(payloadBytes, phase)
                } else {
                    ServerCodec.decode(payloadBytes, phase)
                }
            } else {
                val chunk = VideoChunkCodec.parse(payloadBytes)
                val meta = entry["chunk"]!!.jsonObject
                assertEquals("$name frameId", meta["frameId"]!!.jsonPrimitive.long, chunk.frameId)
                assertEquals("$name offset", meta["offset"]!!.jsonPrimitive.long, chunk.offset)
                assertEquals("$name totalLen", meta["totalLen"]!!.jsonPrimitive.long, chunk.totalLen)
                assertEquals("$name flags", meta["flags"]!!.jsonPrimitive.int, chunk.flags)
                assertEquals("$name dataLength", meta["dataLength"]!!.jsonPrimitive.int, chunk.data.size)
            }
        }
    }

    @Test
    fun invalidFramesAreRejected() {
        val invalid = doc["invalidFrames"] as JsonArray
        assertEquals(8, invalid.size)
        for (element in invalid) {
            val entry = element.jsonObject
            val name = entry["name"]!!.jsonPrimitive.content
            val frameBytes = Fixtures.hex(entry["frameHex"]!!.jsonPrimitive.content)
            val direction = directionFor(entry["direction"]!!.jsonPrimitive.content)
            val phase = if (name == "json_payload_too_large_pre_auth_header_only") {
                SessionPhase.PRE_AUTH
            } else {
                SessionPhase.POST_AUTH
            }
            try {
                val header = FrameCodec.parseHeader(frameBytes.copyOfRange(0, 5), phase, direction)
                if (header.kindCode == 2) {
                    if (header.length >= 14 && frameBytes.size >= 18) {
                        VideoChunkCodec.parse(frameBytes.copyOfRange(5, frameBytes.size))
                    }
                }
                fail("invalid frame accepted: $name")
            } catch (expected: ProtocolException) {
                assertTrue("$name reason", expected.reason != ProtocolErrorReason.MalformedJson)
            }
        }
    }

    @Test
    fun headerOversizeRejectedBeforePayloadAllocation() {
        val header = Fixtures.hex("0100001001")
        try {
            FrameCodec.parseHeader(header, SessionPhase.PRE_AUTH, FrameDirection.CLIENT_TO_SERVER)
            fail("oversize pre-auth header accepted")
        } catch (expected: ProtocolException) {
            assertEquals(ProtocolErrorReason.JsonPayloadTooLarge, expected.reason)
        }
        try {
            FrameCodec.parseHeader(Fixtures.hex("01ffffffff"), SessionPhase.POST_AUTH, FrameDirection.SERVER_TO_CLIENT)
            fail("huge post-auth header accepted")
        } catch (expected: ProtocolException) {
            assertEquals(ProtocolErrorReason.JsonPayloadTooLarge, expected.reason)
        }
    }

    @Test
    fun kindAndLengthValidation() {
        val cases = listOf(
            Triple("0000000001ff", SessionPhase.PRE_AUTH, ProtocolErrorReason.UnknownKind),
            Triple("0300000001ff", SessionPhase.PRE_AUTH, ProtocolErrorReason.ReservedKind),
            Triple("0400000001ff", SessionPhase.POST_AUTH, ProtocolErrorReason.ReservedKind),
            Triple("0500000001ff", SessionPhase.POST_AUTH, ProtocolErrorReason.UnknownKind),
            Triple("0100000000", SessionPhase.POST_AUTH, ProtocolErrorReason.ZeroLength),
            Triple("020000000d00000000000000000000000000", SessionPhase.POST_AUTH, ProtocolErrorReason.VideoPayloadTooShort),
            Triple("02000000050102030405", SessionPhase.PRE_AUTH, ProtocolErrorReason.VideoNotPostAuth),
        )
        for ((hex, phase, reason) in cases) {
            try {
                FrameCodec.parseHeader(Fixtures.hex(hex), phase, FrameDirection.SERVER_TO_CLIENT)
                fail("accepted $hex")
            } catch (expected: ProtocolException) {
                assertEquals(hex, reason, expected.reason)
            }
        }
        try {
            FrameCodec.parseHeader(Fixtures.hex("0101"), SessionPhase.PRE_AUTH, FrameDirection.SERVER_TO_CLIENT)
            fail("short header accepted")
        } catch (expected: ProtocolException) {
            assertEquals(ProtocolErrorReason.TruncatedFrame, expected.reason)
        }
        val maxVideo = FrameCodec.parseHeader(
            Fixtures.hex("0200003ffb"),
            SessionPhase.POST_AUTH,
            FrameDirection.SERVER_TO_CLIENT,
        )
        assertEquals(16379L, maxVideo.length)
        assertEquals(16384L, Limits.FRAME_HEADER + maxVideo.length)
    }
}
