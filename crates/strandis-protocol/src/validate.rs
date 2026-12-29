//! Shared field validators, sub-object parsers and compact JSON writers.

use std::fmt::Write as _;

use crate::json::{req_bool, req_int, req_str};
use crate::messages::{InputEvent, Permissions, PointerButton, StreamEffective, StreamRequest};

/// Appends a JSON string literal with minimal escaping. Characters outside the
/// ASCII control range are emitted as UTF-8.
pub(crate) fn write_json_string(out: &mut String, text: &str) {
    out.push('"');
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Appends `"key":` followed by a JSON string literal.
pub(crate) fn write_json_field_str(out: &mut String, key: &str, value: &str) {
    write_json_string(out, key);
    out.push(':');
    write_json_string(out, value);
}

pub(crate) fn check_scalar_len(
    text: &str,
    min: usize,
    max: usize,
    name: &str,
) -> Result<(), String> {
    let count = text.chars().count();
    if count < min || count > max {
        return Err(format!(
            "field `{name}` length {count} is out of range {min}..={max}"
        ));
    }
    Ok(())
}

pub(crate) fn check_optional_scalar_len(
    text: &Option<String>,
    max: usize,
    name: &str,
) -> Result<(), String> {
    match text {
        Some(value) => check_scalar_len(value, 0, max, name),
        None => Ok(()),
    }
}

pub(crate) fn validate_stream_request(request: &StreamRequest) -> Result<(), String> {
    if request.max_width < 640 || request.max_width > 2560 || !request.max_width.is_multiple_of(2) {
        return Err(format!(
            "field `maxWidth` value {} is invalid",
            request.max_width
        ));
    }
    if !(5..=24).contains(&request.max_fps) {
        return Err(format!(
            "field `maxFps` value {} is out of range",
            request.max_fps
        ));
    }
    if !(40..=85).contains(&request.quality) {
        return Err(format!(
            "field `quality` value {} is out of range",
            request.quality
        ));
    }
    Ok(())
}

pub(crate) fn validate_stream_effective(effective: &StreamEffective) -> Result<(), String> {
    if effective.width < 2 || effective.width > 2560 || !effective.width.is_multiple_of(2) {
        return Err(format!(
            "field `width` value {} is invalid",
            effective.width
        ));
    }
    if effective.height < 2 || effective.height > 8192 || !effective.height.is_multiple_of(2) {
        return Err(format!(
            "field `height` value {} is invalid",
            effective.height
        ));
    }
    if !(5..=24).contains(&effective.fps) {
        return Err(format!(
            "field `fps` value {} is out of range",
            effective.fps
        ));
    }
    if !(40..=85).contains(&effective.quality) {
        return Err(format!(
            "field `quality` value {} is out of range",
            effective.quality
        ));
    }
    Ok(())
}

pub(crate) fn is_valid_key_code(code: &str) -> bool {
    let bytes = code.as_bytes();
    !bytes.is_empty() && bytes.len() <= 32 && bytes.iter().all(|b| b.is_ascii_alphanumeric())
}

pub(crate) fn validate_input_event(event: &InputEvent) -> Result<(), String> {
    match event {
        InputEvent::PointerMove { .. } => Ok(()),
        InputEvent::PointerButton { .. } => Ok(()),
        InputEvent::Wheel {
            delta_x, delta_y, ..
        } => {
            if !(-1200..=1200).contains(delta_x) || !(-1200..=1200).contains(delta_y) {
                return Err("wheel delta is out of range -1200..=1200".to_string());
            }
            Ok(())
        }
        InputEvent::Key { code, .. } => {
            if !is_valid_key_code(code) {
                return Err("key code must be 1..=32 ASCII alphanumerics".to_string());
            }
            Ok(())
        }
        InputEvent::Text { text } => {
            let bytes = text.len();
            if !(1..=1024).contains(&bytes) {
                return Err("text event must be 1..=1024 UTF-8 bytes".to_string());
            }
            Ok(())
        }
    }
}

pub(crate) fn parse_permissions(
    obj: &[(String, crate::json::JsonValue)],
) -> Result<Permissions, String> {
    let control = req_bool(obj, "control")?;
    Ok(Permissions { control })
}

pub(crate) fn parse_stream_request(
    obj: &[(String, crate::json::JsonValue)],
) -> Result<StreamRequest, String> {
    let max_width = req_int(obj, "maxWidth")?;
    let max_fps = req_int(obj, "maxFps")?;
    let quality = req_int(obj, "quality")?;
    let request = StreamRequest {
        max_width: u16::try_from(max_width)
            .map_err(|_| "field `maxWidth` is out of range".to_string())?,
        max_fps: u8::try_from(max_fps).map_err(|_| "field `maxFps` is out of range".to_string())?,
        quality: u8::try_from(quality)
            .map_err(|_| "field `quality` is out of range".to_string())?,
    };
    validate_stream_request(&request)?;
    Ok(request)
}

pub(crate) fn parse_stream_effective(
    obj: &[(String, crate::json::JsonValue)],
) -> Result<StreamEffective, String> {
    let width = req_int(obj, "width")?;
    let height = req_int(obj, "height")?;
    let fps = req_int(obj, "fps")?;
    let quality = req_int(obj, "quality")?;
    let effective = StreamEffective {
        width: u16::try_from(width).map_err(|_| "field `width` is out of range".to_string())?,
        height: u16::try_from(height).map_err(|_| "field `height` is out of range".to_string())?,
        fps: u8::try_from(fps).map_err(|_| "field `fps` is out of range".to_string())?,
        quality: u8::try_from(quality)
            .map_err(|_| "field `quality` is out of range".to_string())?,
    };
    validate_stream_effective(&effective)?;
    Ok(effective)
}

pub(crate) fn write_permissions(out: &mut String, permissions: &Permissions) {
    out.push_str("{\"control\":");
    out.push_str(if permissions.control { "true" } else { "false" });
    out.push('}');
}

pub(crate) fn write_stream_request(out: &mut String, request: &StreamRequest) {
    out.push_str("{\"maxWidth\":");
    out.push_str(&request.max_width.to_string());
    out.push_str(",\"maxFps\":");
    out.push_str(&request.max_fps.to_string());
    out.push_str(",\"quality\":");
    out.push_str(&request.quality.to_string());
    out.push('}');
}

pub(crate) fn write_stream_effective(out: &mut String, effective: &StreamEffective) {
    out.push_str("{\"width\":");
    out.push_str(&effective.width.to_string());
    out.push_str(",\"height\":");
    out.push_str(&effective.height.to_string());
    out.push_str(",\"fps\":");
    out.push_str(&effective.fps.to_string());
    out.push_str(",\"quality\":");
    out.push_str(&effective.quality.to_string());
    out.push('}');
}

pub(crate) fn write_optional_string_field(out: &mut String, key: &str, value: &Option<String>) {
    if let Some(text) = value {
        out.push(',');
        write_json_field_str(out, key, text);
    }
}

pub(crate) fn write_input_event(out: &mut String, event: &InputEvent) {
    match event {
        InputEvent::PointerMove { x, y } => {
            out.push_str("{\"event\":\"pointerMove\",\"x\":");
            out.push_str(&x.to_string());
            out.push_str(",\"y\":");
            out.push_str(&y.to_string());
            out.push('}');
        }
        InputEvent::PointerButton {
            x,
            y,
            button,
            pressed,
        } => {
            out.push_str("{\"event\":\"pointerButton\",\"x\":");
            out.push_str(&x.to_string());
            out.push_str(",\"y\":");
            out.push_str(&y.to_string());
            out.push_str(",\"button\":");
            write_json_string(out, button.as_str());
            out.push_str(",\"pressed\":");
            out.push_str(if *pressed { "true" } else { "false" });
            out.push('}');
        }
        InputEvent::Wheel {
            x,
            y,
            delta_x,
            delta_y,
        } => {
            out.push_str("{\"event\":\"wheel\",\"x\":");
            out.push_str(&x.to_string());
            out.push_str(",\"y\":");
            out.push_str(&y.to_string());
            out.push_str(",\"deltaX\":");
            out.push_str(&delta_x.to_string());
            out.push_str(",\"deltaY\":");
            out.push_str(&delta_y.to_string());
            out.push('}');
        }
        InputEvent::Key { code, action } => {
            out.push_str("{\"event\":\"key\",\"code\":");
            write_json_string(out, code);
            out.push_str(",\"action\":");
            write_json_string(out, action.as_str());
            out.push('}');
        }
        InputEvent::Text { text } => {
            out.push_str("{\"event\":\"text\",\"text\":");
            write_json_string(out, text);
            out.push('}');
        }
    }
}

pub(crate) fn pointer_button_parse(text: &str) -> Option<PointerButton> {
    PointerButton::parse(text)
}

pub(crate) fn require_message_type(
    obj: &[(String, crate::json::JsonValue)],
) -> Result<&str, String> {
    req_str(obj, "type")
}

/// Parses `protocolVersion` as a required integer and requires version 1.
/// Missing or non-integer values are malformed; other integers report
/// `UnsupportedVersion`.
pub(crate) fn parse_protocol_version(
    obj: &[(String, crate::json::JsonValue)],
) -> Result<u32, crate::ProtocolError> {
    let value = req_int(obj, "protocolVersion").map_err(crate::ProtocolError::MalformedMessage)?;
    if value != i128::from(crate::PROTOCOL_VERSION) {
        let clamped = i64::try_from(value).unwrap_or(if value < 0 { i64::MIN } else { i64::MAX });
        return Err(crate::ProtocolError::UnsupportedVersion(clamped));
    }
    Ok(crate::PROTOCOL_VERSION)
}
