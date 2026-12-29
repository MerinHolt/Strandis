//! Client-to-server message parsing and encoding.

use crate::json::{
    field, opt_str, parse_object, req_array, req_i16_range, req_str, req_u16, req_u32, req_u64,
    JsonValue,
};
use crate::messages::{
    is_known_message_type, AuthMessage, ClientMessage, InputEvent, KeyAction, StreamStats,
};
use crate::validate::{
    check_scalar_len, is_valid_key_code, parse_protocol_version, parse_stream_request,
    pointer_button_parse, require_message_type, validate_input_event, validate_stream_request,
    write_input_event, write_json_string,
};
use crate::ProtocolError;
use crate::{MAX_INPUT_EVENTS, MAX_INPUT_JSON, MAX_POST_AUTH_JSON, MAX_PRE_AUTH_JSON};

fn len_u32(len: usize) -> u32 {
    u32::try_from(len).unwrap_or(u32::MAX)
}

pub(crate) fn check_json_payload_len(payload: &[u8], cap: usize) -> Result<(), ProtocolError> {
    if payload.is_empty() {
        return Err(ProtocolError::ZeroLength);
    }
    if payload.len() > cap {
        return Err(ProtocolError::LengthExceedsCap {
            kind: 1,
            length: len_u32(payload.len()),
            cap: len_u32(cap),
        });
    }
    Ok(())
}

fn malformed(detail: String) -> ProtocolError {
    ProtocolError::MalformedMessage(detail)
}

fn invalid_input(detail: String) -> ProtocolError {
    ProtocolError::InvalidInput(detail)
}

fn parse_auth_message(obj: &[(String, JsonValue)]) -> Result<AuthMessage, ProtocolError> {
    let protocol_version = parse_protocol_version(obj)?;
    let client_name = req_str(obj, "clientName").map_err(malformed)?.to_string();
    check_scalar_len(&client_name, 1, 64, "clientName").map_err(malformed)?;
    let password = opt_str(obj, "password")
        .map_err(malformed)?
        .map(str::to_string);
    if let Some(text) = &password {
        if text.len() > 256 {
            return Err(malformed(
                "field `password` exceeds 256 UTF-8 bytes".to_string(),
            ));
        }
    }
    Ok(AuthMessage {
        protocol_version,
        client_name,
        password,
    })
}

fn parse_input_event(item: &JsonValue) -> Result<Option<InputEvent>, ProtocolError> {
    let obj = item
        .as_object()
        .ok_or_else(|| invalid_input("input event must be an object".to_string()))?;
    let tag = match field(obj, "event") {
        Some(JsonValue::Str(text)) => text.as_str(),
        _ => {
            return Err(invalid_input(
                "input event must have a string `event`".to_string(),
            ));
        }
    };
    let event = match tag {
        "pointerMove" => InputEvent::PointerMove {
            x: req_u16(obj, "x").map_err(invalid_input)?,
            y: req_u16(obj, "y").map_err(invalid_input)?,
        },
        "pointerButton" => {
            let x = req_u16(obj, "x").map_err(invalid_input)?;
            let y = req_u16(obj, "y").map_err(invalid_input)?;
            let button_text = req_str(obj, "button").map_err(invalid_input)?;
            let button = pointer_button_parse(button_text)
                .ok_or_else(|| invalid_input("invalid pointer button".to_string()))?;
            let pressed = match field(obj, "pressed") {
                Some(JsonValue::Bool(value)) => *value,
                _ => {
                    return Err(invalid_input(
                        "field `pressed` must be a boolean".to_string(),
                    ));
                }
            };
            InputEvent::PointerButton {
                x,
                y,
                button,
                pressed,
            }
        }
        "wheel" => InputEvent::Wheel {
            x: req_u16(obj, "x").map_err(invalid_input)?,
            y: req_u16(obj, "y").map_err(invalid_input)?,
            delta_x: req_i16_range(obj, "deltaX", -1200, 1200).map_err(invalid_input)?,
            delta_y: req_i16_range(obj, "deltaY", -1200, 1200).map_err(invalid_input)?,
        },
        "key" => {
            let code = req_str(obj, "code").map_err(invalid_input)?.to_string();
            if !is_valid_key_code(&code) {
                return Err(invalid_input(
                    "key code must be 1..=32 ASCII alphanumerics".to_string(),
                ));
            }
            let action_text = req_str(obj, "action").map_err(invalid_input)?;
            let action = KeyAction::parse(action_text)
                .ok_or_else(|| invalid_input("invalid key action".to_string()))?;
            InputEvent::Key { code, action }
        }
        "text" => {
            let text = req_str(obj, "text").map_err(invalid_input)?.to_string();
            if text.is_empty() || text.len() > 1024 {
                return Err(invalid_input(
                    "text event must be 1..=1024 UTF-8 bytes".to_string(),
                ));
            }
            InputEvent::Text { text }
        }
        _ => return Ok(None),
    };
    Ok(Some(event))
}

fn parse_input_events(
    obj: &[(String, JsonValue)],
    payload_len: usize,
) -> Result<Vec<InputEvent>, ProtocolError> {
    if payload_len > MAX_INPUT_JSON {
        return Err(ProtocolError::LengthExceedsCap {
            kind: 1,
            length: len_u32(payload_len),
            cap: MAX_INPUT_JSON as u32,
        });
    }
    let items = req_array(obj, "events").map_err(invalid_input)?;
    if items.is_empty() || items.len() > MAX_INPUT_EVENTS {
        return Err(invalid_input(format!(
            "input batch size {} is outside 1..={MAX_INPUT_EVENTS}",
            items.len()
        )));
    }
    let mut events = Vec::with_capacity(items.len());
    for item in items {
        if let Some(event) = parse_input_event(item)? {
            events.push(event);
        }
    }
    Ok(events)
}

/// Parses one pre-auth client JSON payload (only `auth` is allowed).
pub fn parse_client_pre_auth(payload: &[u8]) -> Result<ClientMessage, ProtocolError> {
    check_json_payload_len(payload, MAX_PRE_AUTH_JSON)?;
    let obj = parse_object(payload).map_err(ProtocolError::MalformedJson)?;
    let msg_type = require_message_type(&obj).map_err(malformed)?;
    if msg_type == "auth" {
        return Ok(ClientMessage::Auth(parse_auth_message(&obj)?));
    }
    if is_known_message_type(msg_type) {
        return Err(malformed(format!(
            "message type `{msg_type}` is not valid client pre-auth"
        )));
    }
    Err(ProtocolError::UnknownPreAuthType(msg_type.to_string()))
}

/// Parses one post-auth client JSON payload. Unknown message types return
/// `Ok(None)`; known types in the wrong direction or phase are errors.
pub fn parse_client_post_auth(payload: &[u8]) -> Result<Option<ClientMessage>, ProtocolError> {
    check_json_payload_len(payload, MAX_POST_AUTH_JSON)?;
    let obj = parse_object(payload).map_err(ProtocolError::MalformedJson)?;
    let msg_type = require_message_type(&obj).map_err(malformed)?;
    let message = match msg_type {
        "configureStream" => {
            ClientMessage::ConfigureStream(parse_stream_request(&obj).map_err(malformed)?)
        }
        "streamStats" => ClientMessage::StreamStats(StreamStats {
            frames_received: req_u64(&obj, "framesReceived").map_err(malformed)?,
            frames_dropped: req_u64(&obj, "framesDropped").map_err(malformed)?,
            bytes_received: req_u64(&obj, "bytesReceived").map_err(malformed)?,
            decode_ms_avg: req_u32(&obj, "decodeMsAvg").map_err(malformed)?,
            rtt_ms: req_u32(&obj, "rttMs").map_err(malformed)?,
        }),
        "input" => ClientMessage::Input(parse_input_events(&obj, payload.len())?),
        "ping" => ClientMessage::Ping {
            id: req_u32(&obj, "id").map_err(malformed)?,
            client_time_ms: req_u64(&obj, "clientTimeMs").map_err(malformed)?,
        },
        "bye" => ClientMessage::Bye,
        "auth" => {
            return Err(malformed(
                "message type `auth` is only valid pre-auth".to_string(),
            ));
        }
        other if is_known_message_type(other) => {
            return Err(malformed(format!(
                "message type `{other}` is not valid client post-auth"
            )));
        }
        _ => return Ok(None),
    };
    Ok(Some(message))
}

fn validate_auth_encode(auth: &AuthMessage) -> Result<(), ProtocolError> {
    if auth.protocol_version != crate::PROTOCOL_VERSION {
        return Err(ProtocolError::UnsupportedVersion(i64::from(
            auth.protocol_version,
        )));
    }
    check_scalar_len(&auth.client_name, 1, 64, "clientName").map_err(malformed)?;
    if let Some(text) = &auth.password {
        if text.len() > 256 {
            return Err(malformed(
                "field `password` exceeds 256 UTF-8 bytes".to_string(),
            ));
        }
    }
    Ok(())
}

fn encode_auth(auth: &AuthMessage) -> Result<Vec<u8>, ProtocolError> {
    validate_auth_encode(auth)?;
    let mut out = String::new();
    out.push_str("{\"type\":\"auth\",\"protocolVersion\":");
    out.push_str(&auth.protocol_version.to_string());
    if let Some(password) = &auth.password {
        out.push_str(",\"password\":");
        write_json_string(&mut out, password);
    }
    out.push_str(",\"clientName\":");
    write_json_string(&mut out, &auth.client_name);
    out.push('}');
    finish(out, MAX_PRE_AUTH_JSON)
}

fn encode_input(events: &[InputEvent]) -> Result<Vec<u8>, ProtocolError> {
    if events.is_empty() || events.len() > MAX_INPUT_EVENTS {
        return Err(invalid_input(format!(
            "input batch size {} is outside 1..={MAX_INPUT_EVENTS}",
            events.len()
        )));
    }
    for event in events {
        validate_input_event(event).map_err(invalid_input)?;
    }
    let mut out = String::new();
    out.push_str("{\"type\":\"input\",\"events\":[");
    for (index, event) in events.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        write_input_event(&mut out, event);
    }
    out.push_str("]}");
    finish(out, MAX_INPUT_JSON)
}

fn finish(out: String, cap: usize) -> Result<Vec<u8>, ProtocolError> {
    let bytes = out.into_bytes();
    if bytes.len() > cap {
        return Err(ProtocolError::LengthExceedsCap {
            kind: 1,
            length: len_u32(bytes.len()),
            cap: len_u32(cap),
        });
    }
    Ok(bytes)
}

/// Serializes a client message to compact JSON, validating every invariant
/// (including the applicable payload cap).
pub fn encode_client_message(msg: &ClientMessage) -> Result<Vec<u8>, ProtocolError> {
    match msg {
        ClientMessage::Auth(auth) => encode_auth(auth),
        ClientMessage::ConfigureStream(request) => {
            validate_stream_request(request).map_err(malformed)?;
            let mut out = String::new();
            out.push_str("{\"type\":\"configureStream\",\"maxWidth\":");
            out.push_str(&request.max_width.to_string());
            out.push_str(",\"maxFps\":");
            out.push_str(&request.max_fps.to_string());
            out.push_str(",\"quality\":");
            out.push_str(&request.quality.to_string());
            out.push('}');
            finish(out, MAX_POST_AUTH_JSON)
        }
        ClientMessage::StreamStats(stats) => {
            let mut out = String::new();
            out.push_str("{\"type\":\"streamStats\",\"framesReceived\":");
            out.push_str(&stats.frames_received.to_string());
            out.push_str(",\"framesDropped\":");
            out.push_str(&stats.frames_dropped.to_string());
            out.push_str(",\"bytesReceived\":");
            out.push_str(&stats.bytes_received.to_string());
            out.push_str(",\"decodeMsAvg\":");
            out.push_str(&stats.decode_ms_avg.to_string());
            out.push_str(",\"rttMs\":");
            out.push_str(&stats.rtt_ms.to_string());
            out.push('}');
            finish(out, MAX_POST_AUTH_JSON)
        }
        ClientMessage::Input(events) => encode_input(events),
        ClientMessage::Ping { id, client_time_ms } => {
            let mut out = String::new();
            out.push_str("{\"type\":\"ping\",\"id\":");
            out.push_str(&id.to_string());
            out.push_str(",\"clientTimeMs\":");
            out.push_str(&client_time_ms.to_string());
            out.push('}');
            finish(out, MAX_POST_AUTH_JSON)
        }
        ClientMessage::Bye => finish("{\"type\":\"bye\"}".to_string(), MAX_POST_AUTH_JSON),
    }
}
