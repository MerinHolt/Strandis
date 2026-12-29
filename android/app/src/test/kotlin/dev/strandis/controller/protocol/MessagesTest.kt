package dev.strandis.controller.protocol

import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.boolean
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test

class MessagesTest {
    private val doc = Fixtures.jsonObject("golden/messages.json")
    private val framesDoc = Fixtures.jsonObject("golden/frames.json")

    private fun stripNulls(element: JsonElement): JsonElement = when (element) {
        is JsonObject -> JsonObject(
            element.mapNotNull { (key, value) ->
                if (value is JsonNull) null else key to stripNulls(value)
            }.toMap(),
        )
        is JsonArray -> JsonArray(element.map { stripNulls(it) })
        else -> element
    }

    private fun phaseOf(value: String): SessionPhase =
        if (value == "pre-auth") SessionPhase.PRE_AUTH else SessionPhase.POST_AUTH

    @Test
    fun allFixtureMessagesRoundTrip() {
        val messages = doc["messages"] as JsonArray
        assertEquals(44, messages.size)
        for (element in messages) {
            val entry = element.jsonObject
            val name = entry["name"]!!.jsonPrimitive.content
            val direction = entry["direction"]!!.jsonPrimitive.content
            val phase = phaseOf(entry["phase"]!!.jsonPrimitive.content)
            val message = entry["message"]!!.jsonObject
            val payload = Fixtures.json.encodeToString(JsonObject.serializer(), message)
                .toByteArray(Charsets.UTF_8)
            val decoded: Any = if (direction == "client->server") {
                ClientCodec.decode(payload, phase)
            } else {
                ServerCodec.decode(payload, phase)
            }
            val encodedObj = when (decoded) {
                is ClientMessage -> ClientCodec.encodeObject(decoded)
                is ServerMessage -> ServerCodec.encodeObject(decoded)
                else -> error("unexpected")
            }
            assertEquals("$name normalized roundtrip", stripNulls(message), stripNulls(encodedObj))
            val encodedBytes = when (decoded) {
                is ClientMessage -> ClientCodec.encode(decoded)
                is ServerMessage -> ServerCodec.encode(decoded)
                else -> error("unexpected")
            }
            val decodedAgain = if (direction == "client->server") {
                ClientCodec.decode(encodedBytes, phase)
            } else {
                ServerCodec.decode(encodedBytes, phase)
            }
            assertEquals("$name decode stability", decoded, decodedAgain)
        }
    }

    @Test
    fun framePayloadsMatchLinkedMessages() {
        val messages = (doc["messages"] as JsonArray).associate {
            val obj = it.jsonObject
            obj["name"]!!.jsonPrimitive.content to obj
        }
        val frames = framesDoc["frames"] as JsonArray
        for (element in frames) {
            val entry = element.jsonObject
            if (entry["kind"]!!.jsonPrimitive.int != 1) continue
            val messageName = entry["messageName"]!!.jsonPrimitive.content
            val linked = messages[messageName] ?: error("missing linked message $messageName")
            val direction = entry["direction"]!!.jsonPrimitive.content
            val phase = phaseOf(linked["phase"]!!.jsonPrimitive.content)
            val payload = Fixtures.hex(entry["payloadHex"]!!.jsonPrimitive.content)
            val decoded = if (direction == "client->server") {
                ClientCodec.decode(payload, phase)
            } else {
                ServerCodec.decode(payload, phase)
            }
            val encoded = when (decoded) {
                is ClientMessage -> ClientCodec.encodeObject(decoded)
                is ServerMessage -> ServerCodec.encodeObject(decoded)
                else -> error("unexpected")
            }
            assertEquals(messageName, stripNulls(linked["message"]!!.jsonObject), stripNulls(encoded))
        }
    }

    @Test
    fun compactEncodingsMatchGoldenFrames() {
        val frames = (framesDoc["frames"] as JsonArray).associate {
            val obj = it.jsonObject
            obj["name"]!!.jsonPrimitive.content to Fixtures.hex(obj["payloadHex"]!!.jsonPrimitive.content)
        }
        val hello = ServerCodec.encode(HelloMessage(1, "Strandis Host", AuthMode.PASSWORD))
        assertEquals(Fixtures.toHex(frames.getValue("json_hello_password")), Fixtures.toHex(hello))
        val auth = ClientCodec.encode(AuthMessage("7K3M-9QX2-V8RT", "Android controller"))
        assertEquals(Fixtures.toHex(frames.getValue("json_auth_session_password_formatted")), Fixtures.toHex(auth))
        val configure = ClientCodec.encode(ConfigureStreamMessage(StreamRequest(1920, 20, 70)))
        assertEquals(Fixtures.toHex(frames.getValue("json_configureStream_mid")), Fixtures.toHex(configure))
        val ping = ClientCodec.encode(PingMessage(7, 1234567890123UL))
        assertEquals(Fixtures.toHex(frames.getValue("json_ping")), Fixtures.toHex(ping))
        val stream = ServerCodec.encode(
            StreamStateMessage(
                StreamRunState.RUNNING,
                StreamRequest(1600, 15, 55),
                StreamEffective(1600, 900, 15, 55),
                null,
            ),
        )
        assertEquals(Fixtures.toHex(frames.getValue("json_streamState_running")), Fixtures.toHex(stream))
        val click = ClientCodec.encode(
            InputMessage(
                listOf(
                    InputEvent.PointerMove(1000, 2000),
                    InputEvent.PointerButton(1000, 2000, MouseButton.LEFT, true),
                    InputEvent.PointerButton(1000, 2000, MouseButton.LEFT, false),
                ),
            ),
        )
        assertEquals(Fixtures.toHex(frames.getValue("json_input_pointerClick")), Fixtures.toHex(click))
    }

    private fun obj(text: String): ByteArray = text.toByteArray(Charsets.UTF_8)

    private fun expectProtocolError(name: String, block: () -> Unit) {
        try {
            block()
            fail("expected protocol error: $name")
        } catch (expected: ProtocolException) {
            assertNotNull(name, expected.reason)
        }
    }

    @Test
    fun malformedJsonAndNumbersRejected() {
        val post = SessionPhase.POST_AUTH
        expectProtocolError("not object") { ServerCodec.decode(obj("[]").let { byteArrayOf(0x5b, 0x5d) }, post) }
        expectProtocolError("invalid utf8") { ServerCodec.decode(byteArrayOf(0x7b, 0xff.toByte(), 0x7d), post) }
        expectProtocolError("bom") {
            ServerCodec.decode(byteArrayOf(0xEF.toByte(), 0xBB.toByte(), 0xBF.toByte()) + obj("{\"type\":\"bye\"}"), post)
        }
        expectProtocolError("duplicate key") { ServerCodec.decode(obj("{\"type\":\"error\",\"type\":\"error\",\"code\":\"internalError\"}"), post) }
        expectProtocolError("trailing data") { ServerCodec.decode(obj("{\"type\":\"bye\"} {}"), post) }
        expectProtocolError("float") { ServerCodec.decode(obj("{\"type\":\"pong\",\"id\":1,\"clientTimeMs\":1.5}"), post) }
        expectProtocolError("exponent") { ServerCodec.decode(obj("{\"type\":\"pong\",\"id\":1,\"clientTimeMs\":1e3}"), post) }
        expectProtocolError("negative zero") { ServerCodec.decode(obj("{\"type\":\"pong\",\"id\":-0,\"clientTimeMs\":1}"), post) }
        expectProtocolError("leading zero") { ServerCodec.decode(obj("{\"type\":\"pong\",\"id\":01,\"clientTimeMs\":1}"), post) }
        expectProtocolError("control char in string") { ServerCodec.decode(obj("{\"type\":\"error\",\"code\":\"internalError\",\"message\":\"a\nb\"}"), post) }
        expectProtocolError("bad escape") { ServerCodec.decode(obj("{\"type\":\"error\",\"code\":\"internalError\",\"message\":\"\\q\"}"), post) }
        expectProtocolError("empty message") { ServerCodec.decode(ByteArray(0), post) }
    }

    @Test
    fun unknownTypesAndDirectionsHandled() {
        val unknownPost = ServerCodec.decode(obj("{\"type\":\"futureThing\",\"x\":1}"), SessionPhase.POST_AUTH)
        assertEquals(UnknownServerMessage("futureThing"), unknownPost)
        expectProtocolError("unknown pre-auth server") {
            ServerCodec.decode(obj("{\"type\":\"futureThing\"}"), SessionPhase.PRE_AUTH)
        }
        expectProtocolError("unknown pre-auth client") {
            ClientCodec.decode(obj("{\"type\":\"futureThing\"}"), SessionPhase.PRE_AUTH)
        }
        assertEquals(
            UnknownClientMessage("futureClient"),
            ClientCodec.decode(obj("{\"type\":\"futureClient\"}"), SessionPhase.POST_AUTH),
        )
        expectProtocolError("hello post-auth") { ServerCodec.decode(obj("{\"type\":\"hello\",\"protocolVersion\":1,\"hostName\":\"H\",\"authMode\":\"password\"}"), SessionPhase.POST_AUTH) }
        expectProtocolError("authOk pre-auth") {
            ServerCodec.decode(
                obj("{\"type\":\"authOk\",\"protocolVersion\":1,\"sessionId\":1,\"permissions\":{\"control\":true},\"stream\":{\"maxWidth\":1600,\"maxFps\":15,\"quality\":55}}"),
                SessionPhase.PRE_AUTH,
            )
        }
        expectProtocolError("auth post-auth") {
            ClientCodec.decode(obj("{\"type\":\"auth\",\"protocolVersion\":1,\"clientName\":\"x\"}"), SessionPhase.POST_AUTH)
        }
        expectProtocolError("configureStream pre-auth") {
            ClientCodec.decode(obj("{\"type\":\"configureStream\",\"maxWidth\":1600,\"maxFps\":15,\"quality\":55}"), SessionPhase.PRE_AUTH)
        }
        expectProtocolError("server message wrong direction") {
            ClientCodec.decode(obj("{\"type\":\"pong\",\"id\":1,\"clientTimeMs\":1}"), SessionPhase.POST_AUTH)
        }
        val unsupported = ServerCodec.decode(obj("{\"type\":\"hello\",\"protocolVersion\":2}"), SessionPhase.PRE_AUTH)
        assertEquals(HelloMessage(2, "", AuthMode.PASSWORD), unsupported)
    }

    @Test
    fun helloValidation() {
        expectProtocolError("missing version") { ServerCodec.decode(obj("{\"type\":\"hello\",\"hostName\":\"H\",\"authMode\":\"password\"}"), SessionPhase.PRE_AUTH) }
        expectProtocolError("missing hostName") { ServerCodec.decode(obj("{\"type\":\"hello\",\"protocolVersion\":1,\"authMode\":\"password\"}"), SessionPhase.PRE_AUTH) }
        expectProtocolError("bad authMode") { ServerCodec.decode(obj("{\"type\":\"hello\",\"protocolVersion\":1,\"hostName\":\"H\",\"authMode\":\"other\"}"), SessionPhase.PRE_AUTH) }
        expectProtocolError("hostName empty") { ServerCodec.decode(obj("{\"type\":\"hello\",\"protocolVersion\":1,\"hostName\":\"\",\"authMode\":\"password\"}"), SessionPhase.PRE_AUTH) }
        expectProtocolError("hostName too long") {
            ServerCodec.decode(obj("{\"type\":\"hello\",\"protocolVersion\":1,\"hostName\":\"${"a".repeat(65)}\",\"authMode\":\"password\"}"), SessionPhase.PRE_AUTH)
        }
        val maxName = "😀".repeat(64)
        val ok = ServerCodec.decode(
            Fixtures.json.encodeToString(
                JsonObject.serializer(),
                buildJsonObject {
                    put("type", "hello")
                    put("protocolVersion", 1)
                    put("hostName", maxName)
                    put("authMode", "approval")
                    put("extra", "ignored")
                },
            ).toByteArray(),
            SessionPhase.PRE_AUTH,
        )
        assertEquals(HelloMessage(1, maxName, AuthMode.APPROVAL), ok)
    }

    @Test
    fun authAndAuthErrValidation() {
        val pre = SessionPhase.PRE_AUTH
        val valid = ClientCodec.decode(obj("{\"type\":\"auth\",\"protocolVersion\":1,\"clientName\":\"x\",\"password\":null,\"extra\":true}"), pre)
        assertEquals(AuthMessage(null, "x"), valid)
        val longPassword = "a".repeat(256)
        assertNotNull(ClientCodec.decode(obj("{\"type\":\"auth\",\"protocolVersion\":1,\"clientName\":\"x\",\"password\":\"$longPassword\"}"), pre))
        expectProtocolError("password 257 bytes") {
            ClientCodec.decode(obj("{\"type\":\"auth\",\"protocolVersion\":1,\"clientName\":\"x\",\"password\":\"${"a".repeat(257)}\"}"), pre)
        }
        expectProtocolError("password not string") {
            ClientCodec.decode(obj("{\"type\":\"auth\",\"protocolVersion\":1,\"clientName\":\"x\",\"password\":5}"), pre)
        }
        expectProtocolError("auth version 2") {
            ClientCodec.decode(obj("{\"type\":\"auth\",\"protocolVersion\":2,\"clientName\":\"x\"}"), pre)
        }
        expectProtocolError("clientName empty") {
            ClientCodec.decode(obj("{\"type\":\"auth\",\"protocolVersion\":1,\"clientName\":\"\"}"), pre)
        }
        expectProtocolError("clientName 65") {
            ClientCodec.decode(obj("{\"type\":\"auth\",\"protocolVersion\":1,\"clientName\":\"${"b".repeat(65)}\"}"), pre)
        }
        expectProtocolError("locked missing retry") {
            ServerCodec.decode(obj("{\"type\":\"authErr\",\"code\":\"locked\"}"), pre)
        }
        expectProtocolError("locked retry zero") {
            ServerCodec.decode(obj("{\"type\":\"authErr\",\"code\":\"locked\",\"retryAfterMs\":0}"), pre)
        }
        expectProtocolError("locked retry high") {
            ServerCodec.decode(obj("{\"type\":\"authErr\",\"code\":\"locked\",\"retryAfterMs\":30001}"), pre)
        }
        expectProtocolError("locked retry null") {
            ServerCodec.decode(obj("{\"type\":\"authErr\",\"code\":\"locked\",\"retryAfterMs\":null}"), pre)
        }
        expectProtocolError("busy with retry") {
            ServerCodec.decode(obj("{\"type\":\"authErr\",\"code\":\"busy\",\"retryAfterMs\":10}"), pre)
        }
        val busyNull = ServerCodec.decode(obj("{\"type\":\"authErr\",\"code\":\"busy\",\"retryAfterMs\":null,\"message\":null}"), pre)
        assertEquals(AuthErrMessage(AuthErrCode.BUSY, null, null), busyNull)
        val locked = ServerCodec.decode(obj("{\"type\":\"authErr\",\"code\":\"locked\",\"retryAfterMs\":30000}"), pre)
        assertEquals(AuthErrMessage(AuthErrCode.LOCKED, null, 30000L), locked)
        expectProtocolError("unknown authErr code") {
            ServerCodec.decode(obj("{\"type\":\"authErr\",\"code\":\"other\"}"), pre)
        }
        expectProtocolError("message too long") {
            ServerCodec.decode(obj("{\"type\":\"authErr\",\"code\":\"busy\",\"message\":\"${"m".repeat(257)}\"}"), pre)
        }
    }
}
