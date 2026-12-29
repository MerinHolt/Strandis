package dev.strandis.controller.protocol

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test

class StrictMessagesTest {
    private fun bytes(text: String): ByteArray = text.toByteArray(Charsets.UTF_8)

    private fun expectError(name: String, block: () -> Unit) {
        try {
            block()
            fail("expected protocol error: $name")
        } catch (expected: ProtocolException) {
            assertTrue("$name reason missing", expected.reason != ProtocolErrorReason.MalformedJson || name.contains("json"))
        }
    }

    private fun inputJson(vararg events: String): String =
        "{\"type\":\"input\",\"events\":[${events.joinToString(",")}]}"

    @Test
    fun streamSettingsBounds() {
        val post = SessionPhase.POST_AUTH
        expectError("odd width") { ClientCodec.decode(bytes("{\"type\":\"configureStream\",\"maxWidth\":1601,\"maxFps\":15,\"quality\":55}"), post) }
        expectError("width low") { ClientCodec.decode(bytes("{\"type\":\"configureStream\",\"maxWidth\":638,\"maxFps\":15,\"quality\":55}"), post) }
        expectError("width high") { ClientCodec.decode(bytes("{\"type\":\"configureStream\",\"maxWidth\":2562,\"maxFps\":15,\"quality\":55}"), post) }
        expectError("fps low") { ClientCodec.decode(bytes("{\"type\":\"configureStream\",\"maxWidth\":640,\"maxFps\":4,\"quality\":55}"), post) }
        expectError("fps high") { ClientCodec.decode(bytes("{\"type\":\"configureStream\",\"maxWidth\":640,\"maxFps\":25,\"quality\":55}"), post) }
        expectError("quality low") { ClientCodec.decode(bytes("{\"type\":\"configureStream\",\"maxWidth\":640,\"maxFps\":5,\"quality\":39}"), post) }
        expectError("quality high") { ClientCodec.decode(bytes("{\"type\":\"configureStream\",\"maxWidth\":640,\"maxFps\":5,\"quality\":86}"), post) }
        expectError("missing field") { ClientCodec.decode(bytes("{\"type\":\"configureStream\",\"maxWidth\":640,\"maxFps\":5}"), post) }
        expectError("null field") { ClientCodec.decode(bytes("{\"type\":\"configureStream\",\"maxWidth\":null,\"maxFps\":5,\"quality\":40}"), post) }
        expectError("bool for int") { ClientCodec.decode(bytes("{\"type\":\"configureStream\",\"maxWidth\":true,\"maxFps\":5,\"quality\":40}"), post) }
        val ok = ClientCodec.encode(ConfigureStreamMessage(StreamRequest(640, 5, 85)))
        assertTrue(ok.size < 200)
    }

    @Test
    fun streamStateBounds() {
        val base = "{\"type\":\"streamState\",\"state\":\"running\"," +
            "\"requested\":{\"maxWidth\":1600,\"maxFps\":15,\"quality\":55}," +
            "\"effective\":{\"width\":1600,\"height\":900,\"fps\":15,\"quality\":55}%s}"
        fun state(extra: String) = base.format(extra ?: "")
        ServerCodec.decode(bytes(base.format("")), SessionPhase.POST_AUTH)
        ServerCodec.decode(bytes(base.format(",\"reason\":null,\"extra\":1")), SessionPhase.POST_AUTH)
        expectError("odd effective width") {
            ServerCodec.decode(bytes("{\"type\":\"streamState\",\"state\":\"running\",\"requested\":{\"maxWidth\":1600,\"maxFps\":15,\"quality\":55},\"effective\":{\"width\":1601,\"height\":900,\"fps\":15,\"quality\":55}}"), SessionPhase.POST_AUTH)
        }
        expectError("odd effective height") {
            ServerCodec.decode(bytes("{\"type\":\"streamState\",\"state\":\"running\",\"requested\":{\"maxWidth\":1600,\"maxFps\":15,\"quality\":55},\"effective\":{\"width\":1600,\"height\":901,\"fps\":15,\"quality\":55}}"), SessionPhase.POST_AUTH)
        }
        expectError("height max") {
            ServerCodec.decode(bytes("{\"type\":\"streamState\",\"state\":\"running\",\"requested\":{\"maxWidth\":1600,\"maxFps\":15,\"quality\":55},\"effective\":{\"width\":1600,\"height\":8194,\"fps\":15,\"quality\":55}}"), SessionPhase.POST_AUTH)
        }
        expectError("bad state") {
            ServerCodec.decode(bytes("{\"type\":\"streamState\",\"state\":\"idle\",\"requested\":{\"maxWidth\":1600,\"maxFps\":15,\"quality\":55},\"effective\":{\"width\":1600,\"height\":900,\"fps\":15,\"quality\":55}}"), SessionPhase.POST_AUTH)
        }
        expectError("reason too long") {
            ServerCodec.decode(bytes(state(",\"reason\":\"${"r".repeat(129)}\"")), SessionPhase.POST_AUTH)
        }
        expectError("requested odd") {
            ServerCodec.decode(bytes("{\"type\":\"streamState\",\"state\":\"paused\",\"requested\":{\"maxWidth\":1601,\"maxFps\":15,\"quality\":55},\"effective\":{\"width\":1600,\"height\":900,\"fps\":15,\"quality\":55}}"), SessionPhase.POST_AUTH)
        }
    }

    @Test
    fun statsAndPingBounds() {
        val post = SessionPhase.POST_AUTH
        val max64 = "18446744073709551615"
        val stats = ClientCodec.decode(
            bytes("{\"type\":\"streamStats\",\"framesReceived\":$max64,\"framesDropped\":$max64,\"bytesReceived\":$max64,\"decodeMsAvg\":4294967295,\"rttMs\":4294967295}"),
            post,
        ) as StreamStatsMessage
        assertEquals(ULong.MAX_VALUE, stats.framesReceived)
        assertEquals(ULong.MAX_VALUE, stats.bytesReceived)
        assertEquals(4294967295L, stats.rttMs)
        expectError("uint64 overflow") {
            ClientCodec.decode(bytes("{\"type\":\"streamStats\",\"framesReceived\":18446744073709551616,\"framesDropped\":0,\"bytesReceived\":0,\"decodeMsAvg\":0,\"rttMs\":0}"), post)
        }
        expectError("negative uint64") {
            ClientCodec.decode(bytes("{\"type\":\"streamStats\",\"framesReceived\":-1,\"framesDropped\":0,\"bytesReceived\":0,\"decodeMsAvg\":0,\"rttMs\":0}"), post)
        }
        expectError("decodeMsAvg overflow") {
            ClientCodec.decode(bytes("{\"type\":\"streamStats\",\"framesReceived\":0,\"framesDropped\":0,\"bytesReceived\":0,\"decodeMsAvg\":4294967296,\"rttMs\":0}"), post)
        }
        expectError("ping id overflow") {
            ClientCodec.decode(bytes("{\"type\":\"ping\",\"id\":4294967296,\"clientTimeMs\":0}"), post)
        }
        val pong = ServerCodec.decode(bytes("{\"type\":\"pong\",\"id\":4294967295,\"clientTimeMs\":$max64}"), post) as PongMessage
        assertEquals(ULong.MAX_VALUE, pong.clientTimeMs)
        val ping = ClientCodec.decode(bytes("{\"type\":\"ping\",\"id\":0,\"clientTimeMs\":$max64}"), post) as PingMessage
        assertEquals(ULong.MAX_VALUE, ping.clientTimeMs)
        expectError("error bad code") {
            ServerCodec.decode(bytes("{\"type\":\"error\",\"code\":\"timeout\"}"), post)
        }
        expectError("error message too long") {
            ServerCodec.decode(bytes("{\"type\":\"error\",\"code\":\"internalError\",\"message\":\"${"x".repeat(257)}\"}"), post)
        }
        val error = ServerCodec.decode(bytes("{\"type\":\"error\",\"code\":\"permissionDenied\",\"message\":null}"), post)
        assertEquals(ErrorMessage(PostErrorCode.PERMISSION_DENIED, null), error)
    }

    @Test
    fun inputEventValidation() {
        val post = SessionPhase.POST_AUTH
        val decoded = InputBatchCodec.decode(
            bytes(inputJson(
                "{\"event\":\"pointerMove\",\"x\":0,\"y\":65535}",
                "{\"event\":\"pointerButton\",\"x\":1,\"y\":2,\"button\":\"middle\",\"pressed\":false}",
                "{\"event\":\"wheel\",\"x\":3,\"y\":4,\"deltaX\":-1200,\"deltaY\":1200}",
                "{\"event\":\"key\",\"code\":\"KeyA\",\"action\":\"down\"}",
                "{\"event\":\"text\",\"text\":\"hi\"}",
            )),
        )
        assertEquals(5, decoded.size)
        val unknown = InputBatchCodec.decode(bytes(inputJson("{\"event\":\"futureEvent\",\"a\":1}")))
        assertTrue(unknown.isEmpty())
        expectError("pointer x high") { InputBatchCodec.decode(bytes(inputJson("{\"event\":\"pointerMove\",\"x\":65536,\"y\":0}"))) }
        expectError("pointer x negative") { InputBatchCodec.decode(bytes(inputJson("{\"event\":\"pointerMove\",\"x\":-1,\"y\":0}"))) }
        expectError("pointer missing y") { InputBatchCodec.decode(bytes(inputJson("{\"event\":\"pointerMove\",\"x\":1}"))) }
        expectError("bad button") { InputBatchCodec.decode(bytes(inputJson("{\"event\":\"pointerButton\",\"x\":1,\"y\":2,\"button\":\"back\",\"pressed\":true}"))) }
        expectError("bad pressed type") { InputBatchCodec.decode(bytes(inputJson("{\"event\":\"pointerButton\",\"x\":1,\"y\":2,\"button\":\"left\",\"pressed\":1}"))) }
        expectError("wheel high") { InputBatchCodec.decode(bytes(inputJson("{\"event\":\"wheel\",\"x\":1,\"y\":2,\"deltaX\":1201,\"deltaY\":0}"))) }
        expectError("wheel low") { InputBatchCodec.decode(bytes(inputJson("{\"event\":\"wheel\",\"x\":1,\"y\":2,\"deltaX\":0,\"deltaY\":-1201}"))) }
        expectError("bad key chars") { InputBatchCodec.decode(bytes(inputJson("{\"event\":\"key\",\"code\":\"Key-A\",\"action\":\"down\"}"))) }
        expectError("key too long") { InputBatchCodec.decode(bytes(inputJson("{\"event\":\"key\",\"code\":\"${"A".repeat(33)}\",\"action\":\"down\"}"))) }
        expectError("bad key action") { InputBatchCodec.decode(bytes(inputJson("{\"event\":\"key\",\"code\":\"KeyA\",\"action\":\"press\"}"))) }
        expectError("empty text") { InputBatchCodec.decode(bytes(inputJson("{\"event\":\"text\",\"text\":\"\"}"))) }
        expectError("text 1025 bytes") { InputBatchCodec.decode(bytes(inputJson("{\"event\":\"text\",\"text\":\"${"a".repeat(1025)}\"}"))) }
        expectError("missing event tag") { InputBatchCodec.decode(bytes(inputJson("{\"x\":1}"))) }
        expectError("non-string event tag") { InputBatchCodec.decode(bytes(inputJson("{\"event\":5}"))) }
        expectError("no events") { InputBatchCodec.decode(bytes("{\"type\":\"input\",\"events\":[]}")) }
        val many = (1..65).joinToString(",") { "{\"event\":\"pointerMove\",\"x\":$it,\"y\":0}" }
        expectError("65 events") { InputBatchCodec.decode(bytes("{\"type\":\"input\",\"events\":[$many]}")) }
        val e1024 = "a".repeat(1024)
        val maxText = InputBatchCodec.decode(bytes(inputJson("{\"event\":\"text\",\"text\":\"$e1024\"}")))
        assertEquals(1, maxText.size)
        val oversized = (1..5).joinToString(",") { "{\"event\":\"text\",\"text\":\"${"a".repeat(1000)}\"}" }
        val bigPayload = bytes(inputJson(oversized))
        assertTrue(bigPayload.size > 4096)
        expectError("input payload over 4096") { ClientCodec.decode(bigPayload, post) }
        expectError("input over 4096 direct") { InputBatchCodec.decode(bigPayload) }
    }
}
