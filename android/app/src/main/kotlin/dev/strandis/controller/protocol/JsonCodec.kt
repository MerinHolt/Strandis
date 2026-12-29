package dev.strandis.controller.protocol

import java.math.BigInteger
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive

internal object JsonCodec {
    val json: Json = Json {
        isLenient = false
        ignoreUnknownKeys = true
        encodeDefaults = false
        explicitNulls = false
    }

    fun encodeObject(obj: JsonObject): ByteArray =
        json.encodeToString(JsonObject.serializer(), obj).toByteArray(Charsets.UTF_8)

    fun uint64Number(value: ULong): JsonPrimitive = JsonPrimitive(BigInteger(value.toString()))

    fun parseStrict(payload: ByteArray): JsonObject = StrictJson.decodeObject(payload)
}

internal fun schemaError(message: String): Nothing =
    throw ProtocolException(ProtocolErrorReason.SchemaViolation, message)

internal fun JsonObject.requiredString(name: String): String {
    val element = this[name] ?: schemaError("missing $name")
    if (element is JsonNull) schemaError("null $name")
    val primitive = element as? JsonPrimitive ?: schemaError("not string $name")
    if (!primitive.isString) schemaError("not string $name")
    return primitive.content
}

internal fun JsonObject.optionalString(name: String): String? {
    val element = this[name] ?: return null
    if (element is JsonNull) return null
    val primitive = element as? JsonPrimitive ?: schemaError("not string $name")
    if (!primitive.isString) schemaError("not string $name")
    return primitive.content
}

private fun JsonObject.requireIntPrimitive(name: String): String {
    val element = this[name] ?: schemaError("missing $name")
    if (element is JsonNull) schemaError("null $name")
    val primitive = element as? JsonPrimitive ?: schemaError("not integer $name")
    if (primitive.isString) schemaError("not integer $name")
    val content = primitive.content
    if (content.isEmpty() || content == "-0") schemaError("bad integer $name")
    val body = if (content.startsWith("-")) content.substring(1) else content
    if (body.isEmpty() || !body.all { it in '0'..'9' }) schemaError("bad integer $name")
    if (body.length > 1 && body.startsWith("0")) schemaError("bad integer $name")
    return content
}

internal fun JsonObject.requiredLong(name: String, min: Long, max: Long): Long {
    val raw = requireIntPrimitive(name)
    val value = raw.toLongOrNull() ?: schemaError("out of range $name")
    if (value < min || value > max) schemaError("out of range $name")
    return value
}

internal fun JsonObject.requiredUInt32(name: String): Long = requiredLong(name, 0L, 4294967295L)

internal fun JsonObject.requiredULong(name: String): ULong {
    val raw = requireIntPrimitive(name)
    if (raw.startsWith("-")) schemaError("negative uint64 $name")
    return raw.toULongOrNull() ?: schemaError("out of range $name")
}

internal fun JsonObject.optionalLong(name: String, min: Long, max: Long): Long? {
    val element = this[name] ?: return null
    if (element is JsonNull) return null
    return requiredLong(name, min, max)
}

internal fun JsonObject.requiredBool(name: String): Boolean {
    val element = this[name] ?: schemaError("missing $name")
    if (element is JsonNull) schemaError("null $name")
    val primitive = element as? JsonPrimitive ?: schemaError("not bool $name")
    if (primitive.isString) schemaError("not bool $name")
    return when (primitive.content) {
        "true" -> true
        "false" -> false
        else -> schemaError("not bool $name")
    }
}

internal fun JsonObject.requiredObject(name: String): JsonObject {
    val element = this[name] ?: schemaError("missing $name")
    if (element is JsonNull) schemaError("null $name")
    return element as? JsonObject ?: schemaError("not object $name")
}

internal fun JsonObject.requiredArray(name: String): JsonArray {
    val element = this[name] ?: schemaError("missing $name")
    if (element is JsonNull) schemaError("null $name")
    return element as? JsonArray ?: schemaError("not array $name")
}

internal fun JsonObject.hasNonNull(name: String): Boolean {
    val element = this[name] ?: return false
    return element !is JsonNull
}

internal fun String.requireCodePoints(min: Int, max: Int, field: String): String {
    val count = codePointLength(this)
    if (count < min || count > max) schemaError("code points out of range $field")
    return this
}

internal fun String.requireUtf8Bytes(min: Int, max: Int, field: String): String {
    val size = utf8Size(this)
    if (size < min || size > max) schemaError("utf-8 bytes out of range $field")
    return this
}

internal fun JsonElement.asObjectOrNull(): JsonObject? = this as? JsonObject
