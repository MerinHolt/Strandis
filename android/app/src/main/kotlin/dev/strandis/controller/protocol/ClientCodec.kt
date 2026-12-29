package dev.strandis.controller.protocol

import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

object ClientCodec {
    fun encode(message: ClientMessage): ByteArray {
        val bytes = JsonCodec.encodeObject(encodeObject(message))
        val cap = if (message is AuthMessage) Limits.PRE_AUTH_JSON_MAX else Limits.POST_AUTH_JSON_MAX
        if (bytes.size > cap) {
            throw ProtocolException(ProtocolErrorReason.JsonPayloadTooLarge, "client message too large")
        }
        return bytes
    }

    fun encodeObject(message: ClientMessage): JsonObject = when (message) {
        is AuthMessage -> {
            validateName(message.clientName, "clientName")
            message.password?.let { it.requireUtf8Bytes(0, Limits.MAX_PASSWORD_UTF8, "password") }
            buildJsonObject {
                put("type", "auth")
                put("protocolVersion", Limits.PROTOCOL_VERSION)
                if (message.password != null) put("password", message.password)
                put("clientName", message.clientName)
            }
        }
        is ConfigureStreamMessage -> {
            if (!message.request.isValid()) schemaError("invalid configureStream values")
            buildJsonObject {
                put("type", "configureStream")
                put("maxWidth", message.request.maxWidth)
                put("maxFps", message.request.maxFps)
                put("quality", message.request.quality)
            }
        }
        is StreamStatsMessage -> {
            if (message.decodeMsAvg !in 0..4294967295L || message.rttMs !in 0..4294967295L) {
                schemaError("streamStats uint32 range")
            }
            buildJsonObject {
                put("type", "streamStats")
                put("framesReceived", JsonCodec.uint64Number(message.framesReceived))
                put("framesDropped", JsonCodec.uint64Number(message.framesDropped))
                put("bytesReceived", JsonCodec.uint64Number(message.bytesReceived))
                put("decodeMsAvg", message.decodeMsAvg)
                put("rttMs", message.rttMs)
            }
        }
        is InputMessage -> InputBatchCodec.encodeObject(message.events)
        is PingMessage -> {
            if (message.id !in 0..4294967295L) schemaError("ping id uint32 range")
            buildJsonObject {
                put("type", "ping")
                put("id", message.id)
                put("clientTimeMs", JsonCodec.uint64Number(message.clientTimeMs))
            }
        }
        ByeMessage -> buildJsonObject { put("type", "bye") }
        is UnknownClientMessage -> schemaError("unknown message cannot be encoded")
    }

    fun decode(payload: ByteArray, phase: SessionPhase): ClientMessage {
        val cap = if (phase == SessionPhase.PRE_AUTH) Limits.PRE_AUTH_JSON_MAX else Limits.POST_AUTH_JSON_MAX
        if (payload.size > cap) {
            throw ProtocolException(ProtocolErrorReason.JsonPayloadTooLarge, "payload exceeds phase cap")
        }
        val obj = JsonCodec.parseStrict(payload)
        val type = obj.requiredString("type")
        return when (type) {
            "auth" -> {
                if (phase != SessionPhase.PRE_AUTH) phaseError("auth after authOk")
                decodeAuth(obj)
            }
            "configureStream" -> {
                if (phase != SessionPhase.POST_AUTH) phaseError("configureStream pre-auth")
                ConfigureStreamMessage(parseStreamRequest(obj))
            }
            "streamStats" -> {
                if (phase != SessionPhase.POST_AUTH) phaseError("streamStats pre-auth")
                decodeStreamStats(obj)
            }
            "input" -> {
                if (phase != SessionPhase.POST_AUTH) phaseError("input pre-auth")
                if (payload.size > Limits.INPUT_JSON_MAX) {
                    throw ProtocolException(ProtocolErrorReason.InputTooLarge, "input payload exceeds 4096")
                }
                InputMessage(InputBatchCodec.decode(payload))
            }
            "ping" -> {
                if (phase != SessionPhase.POST_AUTH) phaseError("ping pre-auth")
                PingMessage(
                    id = obj.requiredUInt32("id"),
                    clientTimeMs = obj.requiredULong("clientTimeMs"),
                )
            }
            "bye" -> {
                if (phase != SessionPhase.POST_AUTH) phaseError("bye pre-auth")
                ByeMessage
            }
            in SERVER_ONLY_TYPES -> phaseError("server message in client direction")
            else -> {
                if (phase == SessionPhase.PRE_AUTH) schemaError("unknown pre-auth message type")
                UnknownClientMessage(type)
            }
        }
    }

    private val SERVER_ONLY_TYPES = setOf(
        "hello", "approvalPending", "authErr", "authOk",
        "streamState", "permissionUpdate", "pong", "error",
    )

    private fun decodeAuth(obj: JsonObject): AuthMessage {
        val version = obj.requiredLong("protocolVersion", 0, 4294967295L)
        if (version != Limits.PROTOCOL_VERSION.toLong()) schemaError("auth protocolVersion must be 1")
        val clientName = validateName(obj.requiredString("clientName"), "clientName")
        val password = obj.optionalString("password")
        if (password != null) password.requireUtf8Bytes(0, Limits.MAX_PASSWORD_UTF8, "password")
        return AuthMessage(password = password, clientName = clientName)
    }

    private fun decodeStreamStats(obj: JsonObject): StreamStatsMessage = StreamStatsMessage(
        framesReceived = obj.requiredULong("framesReceived"),
        framesDropped = obj.requiredULong("framesDropped"),
        bytesReceived = obj.requiredULong("bytesReceived"),
        decodeMsAvg = obj.requiredUInt32("decodeMsAvg"),
        rttMs = obj.requiredUInt32("rttMs"),
    )

    private fun phaseError(message: String): Nothing =
        throw ProtocolException(ProtocolErrorReason.PhaseViolation, message)
}
