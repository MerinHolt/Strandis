//! Server-to-client message parsing and encoding.

use crate::client::check_json_payload_len;
use crate::json::{
    field, opt_str, parse_object, req_int, req_object, req_str, req_u32, req_u64, JsonValue,
};
use crate::messages::{
    is_known_message_type, AuthErr, AuthErrCode, AuthMode, AuthOk, ErrorCode, ErrorMessage, Hello,
    ServerMessage, StreamState, StreamStateKind,
};
use crate::validate::{
    check_optional_scalar_len, check_scalar_len, parse_permissions, parse_protocol_version,
    parse_stream_effective, parse_stream_request, require_message_type, validate_stream_effective,
    validate_stream_request, write_json_field_str, write_json_string, write_optional_string_field,
    write_permissions, write_stream_effective, write_stream_request,
};
use crate::ProtocolError;
use crate::{MAX_POST_AUTH_JSON, MAX_PRE_AUTH_JSON};

fn malformed(detail: String) -> ProtocolError {
    ProtocolError::MalformedMessage(detail)
}

fn parse_hello(obj: &[(String, JsonValue)]) -> Result<Hello, ProtocolError> {
    let protocol_version = parse_protocol_version(obj)?;
    let host_name = req_str(obj, "hostName").map_err(malformed)?.to_string();
    check_scalar_len(&host_name, 1, 64, "hostName").map_err(malformed)?;
    let mode_text = req_str(obj, "authMode").map_err(malformed)?;
    let auth_mode = AuthMode::parse(mode_text)
        .ok_or_else(|| malformed("invalid `authMode` value".to_string()))?;
    Ok(Hello {
        protocol_version,
        host_name,
        auth_mode,
    })
}

fn parse_auth_ok(obj: &[(String, JsonValue)]) -> Result<AuthOk, ProtocolError> {
    let protocol_version = parse_protocol_version(obj)?;
    let session_id = req_u32(obj, "sessionId").map_err(malformed)?;
    let permissions_obj = req_object(obj, "permissions").map_err(malformed)?;
    let permissions = parse_permissions(permissions_obj).map_err(malformed)?;
    let stream_obj = req_object(obj, "stream").map_err(malformed)?;
    let stream = parse_stream_request(stream_obj).map_err(malformed)?;
    Ok(AuthOk {
        protocol_version,
        session_id,
        permissions,
        stream,
    })
}

fn parse_auth_err(obj: &[(String, JsonValue)]) -> Result<AuthErr, ProtocolError> {
    let code_text = req_str(obj, "code").map_err(malformed)?;
    let code = AuthErrCode::parse(code_text)
        .ok_or_else(|| malformed("invalid `authErr` code".to_string()))?;
    let message = opt_str(obj, "message")
        .map_err(malformed)?
        .map(str::to_string);
    check_optional_scalar_len(&message, 256, "message").map_err(malformed)?;
    let retry_after_ms = if code == AuthErrCode::Locked {
        let value = req_int(obj, "retryAfterMs").map_err(malformed)?;
        let parsed = u32::try_from(value)
            .map_err(|_| malformed("field `retryAfterMs` is out of range".to_string()))?;
        if !(1..=30000).contains(&parsed) {
            return Err(malformed(
                "field `retryAfterMs` must be 1..=30000".to_string(),
            ));
        }
        Some(parsed)
    } else {
        if let Some(value) = field(obj, "retryAfterMs") {
            if !matches!(value, JsonValue::Null) {
                return Err(malformed(
                    "field `retryAfterMs` is only valid when code is `locked`".to_string(),
                ));
            }
        }
        None
    };
    Ok(AuthErr {
        code,
        message,
        retry_after_ms,
    })
}

fn parse_stream_state(obj: &[(String, JsonValue)]) -> Result<StreamState, ProtocolError> {
    let state_text = req_str(obj, "state").map_err(malformed)?;
    let state = StreamStateKind::parse(state_text)
        .ok_or_else(|| malformed("invalid `streamState.state` value".to_string()))?;
    let requested_obj = req_object(obj, "requested").map_err(malformed)?;
    let requested = parse_stream_request(requested_obj).map_err(malformed)?;
    let effective_obj = req_object(obj, "effective").map_err(malformed)?;
    let effective = parse_stream_effective(effective_obj).map_err(malformed)?;
    let reason = opt_str(obj, "reason")
        .map_err(malformed)?
        .map(str::to_string);
    check_optional_scalar_len(&reason, 128, "reason").map_err(malformed)?;
    Ok(StreamState {
        state,
        requested,
        effective,
        reason,
    })
}

fn parse_error_message(obj: &[(String, JsonValue)]) -> Result<ErrorMessage, ProtocolError> {
    let code_text = req_str(obj, "code").map_err(malformed)?;
    let code =
        ErrorCode::parse(code_text).ok_or_else(|| malformed("invalid `error` code".to_string()))?;
    let message = opt_str(obj, "message")
        .map_err(malformed)?
        .map(str::to_string);
    check_optional_scalar_len(&message, 256, "message").map_err(malformed)?;
    Ok(ErrorMessage { code, message })
}

/// Parses one pre-auth server JSON payload: `hello`, `approvalPending`,
/// `authErr` or `authOk` (the frame that completes pre-auth).
pub fn parse_server_pre_auth(payload: &[u8]) -> Result<ServerMessage, ProtocolError> {
    check_json_payload_len(payload, MAX_PRE_AUTH_JSON)?;
    let obj = parse_object(payload).map_err(ProtocolError::MalformedJson)?;
    let msg_type = require_message_type(&obj).map_err(malformed)?;
    let message = match msg_type {
        "hello" => ServerMessage::Hello(parse_hello(&obj)?),
        "approvalPending" => ServerMessage::ApprovalPending,
        "authErr" => ServerMessage::AuthErr(parse_auth_err(&obj)?),
        "authOk" => ServerMessage::AuthOk(parse_auth_ok(&obj)?),
        other if is_known_message_type(other) => {
            return Err(malformed(format!(
                "message type `{other}` is not valid server pre-auth"
            )));
        }
        other => return Err(ProtocolError::UnknownPreAuthType(other.to_string())),
    };
    Ok(message)
}

/// Parses one post-auth server JSON payload. Unknown message types return
/// `Ok(None)`; known types in the wrong direction or phase are errors.
pub fn parse_server_post_auth(payload: &[u8]) -> Result<Option<ServerMessage>, ProtocolError> {
    check_json_payload_len(payload, MAX_POST_AUTH_JSON)?;
    let obj = parse_object(payload).map_err(ProtocolError::MalformedJson)?;
    let msg_type = require_message_type(&obj).map_err(malformed)?;
    let message = match msg_type {
        "streamState" => ServerMessage::StreamState(parse_stream_state(&obj)?),
        "permissionUpdate" => {
            let permissions_obj = req_object(&obj, "permissions").map_err(malformed)?;
            let permissions = parse_permissions(permissions_obj).map_err(malformed)?;
            ServerMessage::PermissionUpdate(permissions)
        }
        "pong" => ServerMessage::Pong {
            id: req_u32(&obj, "id").map_err(malformed)?,
            client_time_ms: req_u64(&obj, "clientTimeMs").map_err(malformed)?,
        },
        "error" => ServerMessage::Error(parse_error_message(&obj)?),
        other if is_known_message_type(other) => {
            return Err(malformed(format!(
                "message type `{other}` is not valid server post-auth"
            )));
        }
        _ => return Ok(None),
    };
    Ok(Some(message))
}

fn finish(out: String, cap: usize) -> Result<Vec<u8>, ProtocolError> {
    let bytes = out.into_bytes();
    if bytes.len() > cap {
        return Err(ProtocolError::LengthExceedsCap {
            kind: 1,
            length: u32::try_from(bytes.len()).unwrap_or(u32::MAX),
            cap: u32::try_from(cap).unwrap_or(u32::MAX),
        });
    }
    Ok(bytes)
}

fn validate_hello(hello: &Hello) -> Result<(), ProtocolError> {
    if hello.protocol_version != crate::PROTOCOL_VERSION {
        return Err(ProtocolError::UnsupportedVersion(i64::from(
            hello.protocol_version,
        )));
    }
    check_scalar_len(&hello.host_name, 1, 64, "hostName").map_err(malformed)?;
    Ok(())
}

fn validate_auth_ok(auth_ok: &AuthOk) -> Result<(), ProtocolError> {
    if auth_ok.protocol_version != crate::PROTOCOL_VERSION {
        return Err(ProtocolError::UnsupportedVersion(i64::from(
            auth_ok.protocol_version,
        )));
    }
    validate_stream_request(&auth_ok.stream).map_err(malformed)?;
    Ok(())
}

fn validate_auth_err(auth_err: &AuthErr) -> Result<(), ProtocolError> {
    check_optional_scalar_len(&auth_err.message, 256, "message").map_err(malformed)?;
    if auth_err.code == AuthErrCode::Locked {
        match auth_err.retry_after_ms {
            Some(ms) if (1..=30000).contains(&ms) => {}
            _ => {
                return Err(malformed(
                    "`retryAfterMs` must be 1..=30000 when code is `locked`".to_string(),
                ));
            }
        }
    } else if auth_err.retry_after_ms.is_some() {
        return Err(malformed(
            "`retryAfterMs` is only valid when code is `locked`".to_string(),
        ));
    }
    Ok(())
}

fn validate_stream_state(state: &StreamState) -> Result<(), ProtocolError> {
    validate_stream_request(&state.requested).map_err(malformed)?;
    validate_stream_effective(&state.effective).map_err(malformed)?;
    check_optional_scalar_len(&state.reason, 128, "reason").map_err(malformed)?;
    Ok(())
}

fn validate_error_message(error: &ErrorMessage) -> Result<(), ProtocolError> {
    check_optional_scalar_len(&error.message, 256, "message").map_err(malformed)?;
    Ok(())
}

fn encode_stream_state(state: &StreamState) -> Result<Vec<u8>, ProtocolError> {
    validate_stream_state(state)?;
    let mut out = String::new();
    out.push_str("{\"type\":\"streamState\",\"state\":");
    write_json_string(&mut out, state.state.as_str());
    out.push_str(",\"requested\":");
    write_stream_request(&mut out, &state.requested);
    out.push_str(",\"effective\":");
    write_stream_effective(&mut out, &state.effective);
    write_optional_string_field(&mut out, "reason", &state.reason);
    out.push('}');
    finish(out, MAX_POST_AUTH_JSON)
}

fn encode_auth_err(auth_err: &AuthErr) -> Result<Vec<u8>, ProtocolError> {
    validate_auth_err(auth_err)?;
    let mut out = String::new();
    out.push_str("{\"type\":\"authErr\",\"code\":");
    write_json_string(&mut out, auth_err.code.as_str());
    if let Some(message) = &auth_err.message {
        out.push(',');
        write_json_field_str(&mut out, "message", message);
    }
    if let Some(ms) = auth_err.retry_after_ms {
        out.push_str(",\"retryAfterMs\":");
        out.push_str(&ms.to_string());
    }
    out.push('}');
    finish(out, MAX_PRE_AUTH_JSON)
}

fn encode_message_box(code: ErrorCode, message: &Option<String>) -> Result<Vec<u8>, ProtocolError> {
    let mut out = String::new();
    out.push_str("{\"type\":\"error\",\"code\":");
    write_json_string(&mut out, code.as_str());
    write_optional_string_field(&mut out, "message", message);
    out.push('}');
    finish(out, MAX_POST_AUTH_JSON)
}

/// Serializes a server message to compact JSON, validating every invariant
/// (including the applicable payload cap; `authOk` still uses the pre-auth cap).
pub fn encode_server_message(msg: &ServerMessage) -> Result<Vec<u8>, ProtocolError> {
    match msg {
        ServerMessage::Hello(hello) => {
            validate_hello(hello)?;
            let mut out = String::new();
            out.push_str("{\"type\":\"hello\",\"protocolVersion\":");
            out.push_str(&hello.protocol_version.to_string());
            out.push_str(",\"hostName\":");
            write_json_string(&mut out, &hello.host_name);
            out.push_str(",\"authMode\":");
            write_json_string(&mut out, hello.auth_mode.as_str());
            out.push('}');
            finish(out, MAX_PRE_AUTH_JSON)
        }
        ServerMessage::ApprovalPending => finish(
            "{\"type\":\"approvalPending\"}".to_string(),
            MAX_PRE_AUTH_JSON,
        ),
        ServerMessage::AuthOk(auth_ok) => {
            validate_auth_ok(auth_ok)?;
            let mut out = String::new();
            out.push_str("{\"type\":\"authOk\",\"protocolVersion\":");
            out.push_str(&auth_ok.protocol_version.to_string());
            out.push_str(",\"sessionId\":");
            out.push_str(&auth_ok.session_id.to_string());
            out.push_str(",\"permissions\":");
            write_permissions(&mut out, &auth_ok.permissions);
            out.push_str(",\"stream\":");
            write_stream_request(&mut out, &auth_ok.stream);
            out.push('}');
            finish(out, MAX_PRE_AUTH_JSON)
        }
        ServerMessage::AuthErr(auth_err) => encode_auth_err(auth_err),
        ServerMessage::StreamState(state) => encode_stream_state(state),
        ServerMessage::PermissionUpdate(permissions) => {
            let mut out = String::new();
            out.push_str("{\"type\":\"permissionUpdate\",\"permissions\":");
            write_permissions(&mut out, permissions);
            out.push('}');
            finish(out, MAX_POST_AUTH_JSON)
        }
        ServerMessage::Pong { id, client_time_ms } => {
            let mut out = String::new();
            out.push_str("{\"type\":\"pong\",\"id\":");
            out.push_str(&id.to_string());
            out.push_str(",\"clientTimeMs\":");
            out.push_str(&client_time_ms.to_string());
            out.push('}');
            finish(out, MAX_POST_AUTH_JSON)
        }
        ServerMessage::Error(error) => {
            validate_error_message(error)?;
            encode_message_box(error.code, &error.message)
        }
    }
}
