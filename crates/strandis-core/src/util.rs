//! Small shared helpers: clocks, timestamps, host formatting and validation.

use std::time::{SystemTime, UNIX_EPOCH};
use time::format_description::well_known::Rfc3339;
use time::OffsetDateTime;

/// Milliseconds since the Unix epoch, saturating at zero before 1970.
pub fn unix_ms_now() -> u64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(duration) => u64::try_from(duration.as_millis()).unwrap_or(u64::MAX),
        Err(_) => 0,
    }
}

/// Microseconds since the Unix epoch, saturating at zero before 1970.
pub fn unix_micros_now() -> u64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(duration) => u64::try_from(duration.as_micros()).unwrap_or(u64::MAX),
        Err(_) => 0,
    }
}

/// Current UTC time formatted as RFC 3339.
pub fn now_rfc3339() -> String {
    match OffsetDateTime::now_utc().format(&Rfc3339) {
        Ok(text) => text,
        Err(_) => "1970-01-01T00:00:00Z".to_string(),
    }
}

/// Fills `buffer` with cryptographically secure random bytes.
pub fn random_bytes(buffer: &mut [u8]) -> Result<(), String> {
    getrandom::getrandom(buffer).map_err(|error| format!("random source failed: {error}"))
}

/// Trims a host literal and removes IPv6 brackets.
pub fn normalize_host_literal(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('[') && trimmed.ends_with(']') {
        trimmed[1..trimmed.len() - 1].trim().to_string()
    } else {
        trimmed.to_string()
    }
}

/// Formats host and port for display (`[ipv6]:port` when needed).
pub fn format_host_port(host: &str, port: u16) -> String {
    if host.contains(':') && !(host.starts_with('[') && host.ends_with(']')) {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

/// Validates the host display name: 1..=64 scalar values, no control chars.
pub fn validate_host_name(name: &str) -> Result<(), String> {
    let count = name.chars().count();
    if count == 0 || count > 64 {
        return Err("host name must contain 1..=64 characters".to_string());
    }
    for ch in name.chars() {
        let code = ch as u32;
        if code <= 0x1F || code == 0x7F {
            return Err("host name must not contain control characters".to_string());
        }
    }
    Ok(())
}

/// Validates a TCP port in `1..=65535`.
pub fn validate_port(port: u16) -> Result<(), String> {
    if port == 0 {
        return Err("port must be in 1..=65535".to_string());
    }
    Ok(())
}

/// Returns whether `code` is a supported key-map style code (`1..=32`
/// ASCII alphanumerics).
pub fn is_valid_key_code(code: &str) -> bool {
    let bytes = code.as_bytes();
    !bytes.is_empty() && bytes.len() <= 32 && bytes.iter().all(u8::is_ascii_alphanumeric)
}
