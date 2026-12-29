//! Host pin formatting/parsing and safety-code rendering.

use crate::ProtocolError;

fn nibble_to_hex(nibble: u8) -> char {
    match nibble & 0x0F {
        0..=9 => (b'0' + (nibble & 0x0F)) as char,
        value => (b'a' + (value - 10)) as char,
    }
}

fn hex_from_lower(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    }
}

fn format_lower_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(nibble_to_hex(byte >> 4));
        out.push(nibble_to_hex(byte & 0x0F));
    }
    out
}

/// Renders the safety code from the first 8 bytes of the SHA-256 fingerprint
/// as uppercase `XXXX-XXXX-XXXX-XXXX`.
pub fn safety_code(fingerprint: &[u8; 32]) -> String {
    let hex = format_lower_hex(&fingerprint[..8]).to_ascii_uppercase();
    format!(
        "{}-{}-{}-{}",
        &hex[0..4],
        &hex[4..8],
        &hex[8..12],
        &hex[12..16]
    )
}

/// Formats a 32-byte fingerprint as 64 lowercase hex characters.
pub fn format_pin(pin: &[u8; 32]) -> String {
    format_lower_hex(pin)
}

/// Parses a pin strictly: exactly 64 lowercase hex characters `[0-9a-f]`,
/// with no whitespace, uppercase letters or separators.
pub fn parse_pin_strict(text: &str) -> Result<[u8; 32], ProtocolError> {
    let bytes = text.as_bytes();
    if bytes.len() != 64 {
        return Err(ProtocolError::InvalidPin);
    }
    let mut out = [0u8; 32];
    for (index, pair) in bytes.as_chunks::<2>().0.iter().enumerate() {
        let high = hex_from_lower(pair[0]).ok_or(ProtocolError::InvalidPin)?;
        let low = hex_from_lower(pair[1]).ok_or(ProtocolError::InvalidPin)?;
        out[index] = (high << 4) | low;
    }
    Ok(out)
}
