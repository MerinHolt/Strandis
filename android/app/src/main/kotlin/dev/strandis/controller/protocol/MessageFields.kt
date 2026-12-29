package dev.strandis.controller.protocol

import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

internal fun parsePermissions(obj: JsonObject): Boolean = obj.requiredBool("control")

internal fun encodePermissions(control: Boolean): JsonObject = buildJsonObject {
    put("control", control)
}

internal fun parseStreamRequest(obj: JsonObject): StreamRequest {
    val request = StreamRequest(
        maxWidth = obj.requiredLong("maxWidth", 640, 2560).toInt(),
        maxFps = obj.requiredLong("maxFps", 5, 24).toInt(),
        quality = obj.requiredLong("quality", 40, 85).toInt(),
    )
    if (request.maxWidth % 2 != 0) schemaError("maxWidth must be even")
    return request
}

internal fun encodeStreamRequest(request: StreamRequest): JsonObject {
    if (!request.isValid()) schemaError("invalid stream request")
    return buildJsonObject {
        put("maxWidth", request.maxWidth)
        put("maxFps", request.maxFps)
        put("quality", request.quality)
    }
}

internal fun parseStreamEffective(obj: JsonObject): StreamEffective {
    val effective = StreamEffective(
        width = obj.requiredLong("width", 2, 2560).toInt(),
        height = obj.requiredLong("height", 2, 8192).toInt(),
        fps = obj.requiredLong("fps", 5, 24).toInt(),
        quality = obj.requiredLong("quality", 40, 85).toInt(),
    )
    if (!effective.isValid()) schemaError("invalid effective stream values")
    return effective
}

internal fun encodeStreamEffective(effective: StreamEffective): JsonObject {
    if (!effective.isValid()) schemaError("invalid effective stream values")
    return buildJsonObject {
        put("width", effective.width)
        put("height", effective.height)
        put("fps", effective.fps)
        put("quality", effective.quality)
    }
}

internal fun validateOptionalCodePoints(value: String?, max: Int, field: String): String? {
    if (value != null) value.requireCodePoints(0, max, field)
    return value
}

internal fun validateName(value: String, field: String): String {
    value.requireCodePoints(1, Limits.MAX_NAME_CODE_POINTS, field)
    return value
}
