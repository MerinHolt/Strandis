package dev.strandis.controller.protocol

import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put

object ServerCodec {
    fun encode(message: ServerMessage): ByteArray {
        val bytes = JsonCodec.encodeObject(encodeObject(message))
        val phase = when (message) {
            is HelloMessage, ApprovalPendingMessage, is AuthErrMessage -> SessionPhase.PRE_AUTH
            else -> SessionPhase.POST_AUTH
        }
        val cap = if (phase == SessionPhase.PRE_AUTH) Limits.PRE_AUTH_JSON_MAX else Limits.POST_AUTH_JSON_MAX
        if (bytes.size > cap) {
            throw ProtocolException(ProtocolErrorReason.JsonPayloadTooLarge, "server message too large")
        }
        return bytes
    }

    fun encodeObject(message: ServerMessage): JsonObject = when (message) {
        is HelloMessage -> {
            if (message.protocolVersion != Limits.PROTOCOL_VERSION.toLong()) schemaError("hello version")
            validateName(message.hostName, "hostName")
            buildJsonObject {
                put("type", "hello")
                put("protocolVersion", Limits.PROTOCOL_VERSION)
                put("hostName", message.hostName)
                put("authMode", message.authMode.wire)
            }
        }
        ApprovalPendingMessage -> buildJsonObject { put("type", "approvalPending") }
        is AuthOkMessage -> {
            if (message.protocolVersion != Limits.PROTOCOL_VERSION) schemaError("authOk version")
            if (message.sessionId !in 0..4294967295L) schemaError("sessionId range")
            buildJsonObject {
                put("type", "authOk")
                put("protocolVersion", message.protocolVersion)
                put("sessionId", message.sessionId)
                put("permissions", encodePermissions(message.control))
                put("stream", encodeStreamRequest(message.stream))
            }
        }
        is AuthErrMessage -> {
            validateOptionalCodePoints(message.message, Limits.MAX_MESSAGE_CODE_POINTS, "message")
            if (message.code == AuthErrCode.LOCKED) {
                val retry = message.retryAfterMs
                if (retry == null || retry !in 1..30000) schemaError("locked requires retryAfterMs")
            } else if (message.retryAfterMs != null) {
                schemaError("retryAfterMs only allowed when locked")
            }
            buildJsonObject {
                put("type", "authErr")
                put("code", message.code.wire)
                message.message?.let { put("message", it) }
                message.retryAfterMs?.let { put("retryAfterMs", it) }
            }
        }
        is StreamStateMessage -> {
            validateOptionalCodePoints(message.reason, Limits.MAX_REASON_CODE_POINTS, "reason")
            buildJsonObject {
                put("type", "streamState")
                put("state", message.state.wire)
                put("requested", encodeStreamRequest(message.requested))
                put("effective", encodeStreamEffective(message.effective))
                message.reason?.let { put("reason", it) }
            }
        }
        is PermissionUpdateMessage -> buildJsonObject {
            put("type", "permissionUpdate")
            put("permissions", encodePermissions(message.control))
        }
        is PongMessage -> {
            if (message.id !in 0..4294967295L) schemaError("pong id range")
            buildJsonObject {
                put("type", "pong")
                put("id", message.id)
                put("clientTimeMs", JsonCodec.uint64Number(message.clientTimeMs))
            }
        }
        is ErrorMessage -> {
            validateOptionalCodePoints(message.message, Limits.MAX_MESSAGE_CODE_POINTS, "message")
            buildJsonObject {
                put("type", "error")
                put("code", message.code.wire)
                message.message?.let { put("message", it) }
            }
        }
        is UnknownServerMessage -> schemaError("unknown message cannot be encoded")
    }

    /** Decodes a server frame payload against the connection phase; pre-auth authOk is the transition frame. */
    fun decodeForClient(payload: ByteArray, authenticated: Boolean): ServerMessage {
        if (authenticated) return decode(payload, SessionPhase.POST_AUTH)
        val type = try {
            val element = JsonCodec.parseStrict(payload)["type"]
            (element as? kotlinx.serialization.json.JsonPrimitive)?.takeIf { it.isString }?.content
        } catch (error: Exception) {
            null
        }
        return if (type == "authOk") decode(payload, SessionPhase.POST_AUTH) else decode(payload, SessionPhase.PRE_AUTH)
    }

    fun decode(payload: ByteArray, phase: SessionPhase): ServerMessage {
        val cap = if (phase == SessionPhase.PRE_AUTH) Limits.PRE_AUTH_JSON_MAX else Limits.POST_AUTH_JSON_MAX
        if (payload.size > cap) {
            throw ProtocolException(ProtocolErrorReason.JsonPayloadTooLarge, "payload exceeds phase cap")
        }
        val obj = JsonCodec.parseStrict(payload)
        val type = obj.requiredString("type")
        return when (type) {
            "hello" -> {
                if (phase != SessionPhase.PRE_AUTH) phaseError("hello after authOk")
                decodeHello(obj)
            }
            "approvalPending" -> {
                if (phase != SessionPhase.PRE_AUTH) phaseError("approvalPending after authOk")
                ApprovalPendingMessage
            }
            "authErr" -> {
                if (phase != SessionPhase.PRE_AUTH) phaseError("authErr after authOk")
                decodeAuthErr(obj)
            }
            "authOk" -> {
                if (phase != SessionPhase.POST_AUTH) phaseError("authOk before auth")
                decodeAuthOk(obj)
            }
            "streamState" -> {
                if (phase != SessionPhase.POST_AUTH) phaseError("streamState before auth")
                decodeStreamState(obj)
            }
            "permissionUpdate" -> {
                if (phase != SessionPhase.POST_AUTH) phaseError("permissionUpdate before auth")
                PermissionUpdateMessage(parsePermissions(obj.requiredObject("permissions")))
            }
            "pong" -> {
                if (phase != SessionPhase.POST_AUTH) phaseError("pong before auth")
                PongMessage(
                    id = obj.requiredUInt32("id"),
                    clientTimeMs = obj.requiredULong("clientTimeMs"),
                )
            }
            "error" -> {
                if (phase != SessionPhase.POST_AUTH) phaseError("error before auth")
                decodeError(obj)
            }
            in CLIENT_ONLY_TYPES -> phaseError("client message in server direction")
            else -> {
                if (phase == SessionPhase.PRE_AUTH) schemaError("unknown pre-auth server message")
                UnknownServerMessage(type)
            }
        }
    }

    private val CLIENT_ONLY_TYPES = setOf(
        "auth", "configureStream", "streamStats", "input", "ping", "bye",
    )

    private fun decodeHello(obj: JsonObject): HelloMessage {
        val version = obj.requiredLong("protocolVersion", Long.MIN_VALUE, Long.MAX_VALUE)
        if (version != Limits.PROTOCOL_VERSION.toLong()) {
            return HelloMessage(version, "", AuthMode.PASSWORD)
        }
        val hostName = validateName(obj.requiredString("hostName"), "hostName")
        val authMode = AuthMode.fromWire(obj.requiredString("authMode")) ?: schemaError("bad authMode")
        return HelloMessage(version, hostName, authMode)
    }

    private fun decodeAuthOk(obj: JsonObject): AuthOkMessage {
        val version = obj.requiredLong("protocolVersion", 0, 4294967295L)
        if (version != Limits.PROTOCOL_VERSION.toLong()) schemaError("authOk protocolVersion")
        return AuthOkMessage(
            protocolVersion = version.toInt(),
            sessionId = obj.requiredUInt32("sessionId"),
            control = parsePermissions(obj.requiredObject("permissions")),
            stream = parseStreamRequest(obj.requiredObject("stream")),
        )
    }

    private fun decodeAuthErr(obj: JsonObject): AuthErrMessage {
        val code = AuthErrCode.fromWire(obj.requiredString("code")) ?: schemaError("bad authErr code")
        val message = validateOptionalCodePoints(obj.optionalString("message"), Limits.MAX_MESSAGE_CODE_POINTS, "message")
        val retryElement = obj["retryAfterMs"]
        if (code == AuthErrCode.LOCKED) {
            if (retryElement == null || retryElement is JsonNull) schemaError("locked requires retryAfterMs")
            val retry = obj.requiredLong("retryAfterMs", 1, 30000)
            return AuthErrMessage(code, message, retry)
        }
        if (retryElement != null && retryElement !is JsonNull) schemaError("retryAfterMs only for locked")
        return AuthErrMessage(code, message, null)
    }

    private fun decodeStreamState(obj: JsonObject): StreamStateMessage {
        val state = StreamRunState.fromWire(obj.requiredString("state")) ?: schemaError("bad stream state")
        val requested = parseStreamRequest(obj.requiredObject("requested"))
        val effective = parseStreamEffective(obj.requiredObject("effective"))
        val reason = validateOptionalCodePoints(obj.optionalString("reason"), Limits.MAX_REASON_CODE_POINTS, "reason")
        return StreamStateMessage(state, requested, effective, reason)
    }

    private fun decodeError(obj: JsonObject): ErrorMessage {
        val code = PostErrorCode.fromWire(obj.requiredString("code")) ?: schemaError("bad error code")
        val message = validateOptionalCodePoints(obj.optionalString("message"), Limits.MAX_MESSAGE_CODE_POINTS, "message")
        return ErrorMessage(code, message)
    }

    private fun phaseError(message: String): Nothing =
        throw ProtocolException(ProtocolErrorReason.PhaseViolation, message)
}
