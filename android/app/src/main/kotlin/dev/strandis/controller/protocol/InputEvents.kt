package dev.strandis.controller.protocol

import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

enum class MouseButton(val wire: String) {
    LEFT("left"),
    RIGHT("right"),
    MIDDLE("middle");

    companion object {
        fun fromWire(value: String): MouseButton? = entries.firstOrNull { it.wire == value }
    }
}

enum class KeyAction(val wire: String) {
    DOWN("down"),
    UP("up");

    companion object {
        fun fromWire(value: String): KeyAction? = entries.firstOrNull { it.wire == value }
    }
}

sealed interface InputEvent {
    data class PointerMove(val x: Int, val y: Int) : InputEvent
    data class PointerButton(val x: Int, val y: Int, val button: MouseButton, val pressed: Boolean) : InputEvent
    data class Wheel(val x: Int, val y: Int, val deltaX: Int, val deltaY: Int) : InputEvent
    data class Key(val code: String, val action: KeyAction) : InputEvent
    data class Text(val text: String) : InputEvent
}

object InputBatchCodec {
    fun encode(events: List<InputEvent>): ByteArray {
        if (events.isEmpty() || events.size > Limits.MAX_INPUT_EVENTS) schemaError("input event count")
        val bytes = JsonCodec.encodeObject(encodeObject(events))
        if (bytes.size > Limits.INPUT_JSON_MAX) schemaError("input payload exceeds 4096 bytes")
        return bytes
    }

    fun encodeObject(events: List<InputEvent>): JsonObject = buildJsonObject {
        put("type", "input")
        put("events", buildJsonArray { for (event in events) add(encodeEvent(event)) })
    }

    fun encodeEvent(event: InputEvent): JsonObject = when (event) {
        is InputEvent.PointerMove -> buildJsonObject {
            put("event", "pointerMove")
            put("x", event.x)
            put("y", event.y)
        }
        is InputEvent.PointerButton -> buildJsonObject {
            put("event", "pointerButton")
            put("x", event.x)
            put("y", event.y)
            put("button", event.button.wire)
            put("pressed", event.pressed)
        }
        is InputEvent.Wheel -> buildJsonObject {
            put("event", "wheel")
            put("x", event.x)
            put("y", event.y)
            put("deltaX", event.deltaX)
            put("deltaY", event.deltaY)
        }
        is InputEvent.Key -> buildJsonObject {
            put("event", "key")
            put("code", event.code)
            put("action", event.action.wire)
        }
        is InputEvent.Text -> buildJsonObject {
            put("event", "text")
            put("text", event.text)
        }
    }

    fun decode(payload: ByteArray): List<InputEvent> {
        if (payload.size > Limits.INPUT_JSON_MAX) {
            throw ProtocolException(ProtocolErrorReason.InputTooLarge, "input payload exceeds 4096 bytes")
        }
        val obj = JsonCodec.parseStrict(payload)
        if (obj.requiredString("type") != "input") schemaError("not input message")
        val array = obj.requiredArray("events")
        if (array.size < 1 || array.size > Limits.MAX_INPUT_EVENTS) schemaError("input events count")
        val result = ArrayList<InputEvent>(array.size)
        for (element in array) {
            val eventObj = element as? JsonObject ?: schemaError("event not object")
            val event = decodeEvent(eventObj)
            if (event != null) result.add(event)
        }
        return result
    }

    /** Returns null for unknown event tags (ignored). */
    fun decodeEvent(obj: JsonObject): InputEvent? {
        val tag = obj.requiredString("event")
        return when (tag) {
            "pointerMove" -> InputEvent.PointerMove(
                x = obj.requiredLong("x", 0, 65535).toInt(),
                y = obj.requiredLong("y", 0, 65535).toInt(),
            )
            "pointerButton" -> {
                val button = MouseButton.fromWire(obj.requiredString("button"))
                    ?: schemaError("bad button")
                InputEvent.PointerButton(
                    x = obj.requiredLong("x", 0, 65535).toInt(),
                    y = obj.requiredLong("y", 0, 65535).toInt(),
                    button = button,
                    pressed = obj.requiredBool("pressed"),
                )
            }
            "wheel" -> InputEvent.Wheel(
                x = obj.requiredLong("x", 0, 65535).toInt(),
                y = obj.requiredLong("y", 0, 65535).toInt(),
                deltaX = obj.requiredLong("deltaX", -1200, 1200).toInt(),
                deltaY = obj.requiredLong("deltaY", -1200, 1200).toInt(),
            )
            "key" -> {
                val code = obj.requiredString("code")
                if (code.length !in 1..32 || !code.all { it in 'A'..'Z' || it in 'a'..'z' || it in '0'..'9' }) {
                    schemaError("bad key code")
                }
                val action = KeyAction.fromWire(obj.requiredString("action")) ?: schemaError("bad key action")
                InputEvent.Key(code, action)
            }
            "text" -> {
                val text = obj.requiredString("text")
                if (utf8Size(text) !in 1..Limits.MAX_TEXT_UTF8) schemaError("text byte length")
                InputEvent.Text(text)
            }
            else -> null
        }
    }

    fun eventsArraySize(bytes: ByteArray): Int? {
        return try {
            val obj = StrictJson.decodeObject(bytes)
            (obj["events"] as? JsonArray)?.size
        } catch (e: ProtocolException) {
            null
        }
    }

    @Suppress("unused")
    fun textEvent(text: String): InputEvent.Text {
        if (utf8Size(text) !in 1..Limits.MAX_TEXT_UTF8) schemaError("text byte length")
        return InputEvent.Text(text)
    }

    @Suppress("unused")
    fun primitive(value: String): JsonPrimitive = JsonPrimitive(value)
}
