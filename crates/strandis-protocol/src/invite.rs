//! Strict invite string parsing and canonical formatting (no passwords, no
//! auto-connect).

use crate::pin::{format_pin, parse_pin_strict};
use std::fmt;
use std::net::Ipv6Addr;

const MAX_INVITE_BYTES: usize = 512;

/// Invite parser rejection labels, matching the frozen fixture `reason` names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InviteError {
    TooLong,
    InvalidCharacter,
    WrongScheme,
    UserInfo,
    InvalidHost,
    MissingPort,
    InvalidPort,
    InvalidPath,
    Fragment,
    MalformedQuery,
    DuplicateParameter,
    UnknownParameter,
    MissingFingerprint,
    InvalidFingerprint,
}

impl InviteError {
    pub fn as_str(self) -> &'static str {
        match self {
            InviteError::TooLong => "tooLong",
            InviteError::InvalidCharacter => "invalidCharacter",
            InviteError::WrongScheme => "wrongScheme",
            InviteError::UserInfo => "userInfo",
            InviteError::InvalidHost => "invalidHost",
            InviteError::MissingPort => "missingPort",
            InviteError::InvalidPort => "invalidPort",
            InviteError::InvalidPath => "invalidPath",
            InviteError::Fragment => "fragment",
            InviteError::MalformedQuery => "malformedQuery",
            InviteError::DuplicateParameter => "duplicateParameter",
            InviteError::UnknownParameter => "unknownParameter",
            InviteError::MissingFingerprint => "missingFingerprint",
            InviteError::InvalidFingerprint => "invalidFingerprint",
        }
    }
}

impl fmt::Display for InviteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::error::Error for InviteError {}

/// Parsed invite destination: normalized host, numeric port and pin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invite {
    pub host: String,
    pub port: u16,
    pub fp: [u8; 32],
}

fn is_printable_ascii(text: &str) -> bool {
    text.bytes().all(|byte| (0x21..=0x7E).contains(&byte))
}

fn normalize_ipv4(host: &str) -> Result<String, InviteError> {
    let mut octets = 0usize;
    for part in host.split('.') {
        octets += 1;
        if part.is_empty() || part.len() > 3 {
            return Err(InviteError::InvalidHost);
        }
        if !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(InviteError::InvalidHost);
        }
        if part.len() > 1 && part.starts_with('0') {
            return Err(InviteError::InvalidHost);
        }
        let value: u16 = part.parse().map_err(|_| InviteError::InvalidHost)?;
        if value > 255 {
            return Err(InviteError::InvalidHost);
        }
    }
    if octets != 4 {
        return Err(InviteError::InvalidHost);
    }
    Ok(host.to_string())
}

fn normalize_hostname(host: &str) -> Result<String, InviteError> {
    if host.len() > 253 || host.ends_with('.') {
        return Err(InviteError::InvalidHost);
    }
    for label in host.split('.') {
        let bytes = label.as_bytes();
        if bytes.is_empty() || bytes.len() > 63 {
            return Err(InviteError::InvalidHost);
        }
        if bytes[0] == b'-' || bytes[bytes.len() - 1] == b'-' {
            return Err(InviteError::InvalidHost);
        }
        if !bytes
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || *byte == b'-')
        {
            return Err(InviteError::InvalidHost);
        }
    }
    Ok(host.to_ascii_lowercase())
}

fn normalize_host(host: &str) -> Result<String, InviteError> {
    if host.is_empty() {
        return Err(InviteError::InvalidHost);
    }
    let digits_and_dots = host
        .bytes()
        .all(|byte| byte.is_ascii_digit() || byte == b'.');
    if digits_and_dots {
        normalize_ipv4(host)
    } else {
        normalize_hostname(host)
    }
}

fn parse_port(text: &str) -> Result<u16, InviteError> {
    if text.is_empty() || text.len() > 5 {
        return Err(InviteError::InvalidPort);
    }
    if !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(InviteError::InvalidPort);
    }
    if text.len() > 1 && text.starts_with('0') {
        return Err(InviteError::InvalidPort);
    }
    let value: u32 = text.parse().map_err(|_| InviteError::InvalidPort)?;
    if value == 0 || value > 65535 {
        return Err(InviteError::InvalidPort);
    }
    Ok(value as u16)
}

fn parse_authority(authority: &str) -> Result<(String, u16), InviteError> {
    if authority.contains('@') {
        return Err(InviteError::UserInfo);
    }
    if authority.is_empty() {
        return Err(InviteError::InvalidHost);
    }
    if let Some(rest) = authority.strip_prefix('[') {
        let close = rest.find(']').ok_or(InviteError::InvalidHost)?;
        let inside = &rest[..close];
        let after = &rest[close + 1..];
        if inside.is_empty() {
            return Err(InviteError::InvalidHost);
        }
        let address: Ipv6Addr = inside.parse().map_err(|_| InviteError::InvalidHost)?;
        let host = address.to_string();
        let port_text = match after.strip_prefix(':') {
            Some(text) => text,
            None if after.is_empty() => return Err(InviteError::MissingPort),
            None => return Err(InviteError::InvalidHost),
        };
        let port = parse_port(port_text)?;
        return Ok((host, port));
    }
    if authority.contains('[') || authority.contains(']') {
        return Err(InviteError::InvalidHost);
    }
    let colons = authority.bytes().filter(|byte| *byte == b':').count();
    if colons == 0 {
        return Err(InviteError::MissingPort);
    }
    if colons > 1 {
        return Err(InviteError::InvalidHost);
    }
    let (host_part, port_part) = authority.split_once(':').ok_or(InviteError::InvalidHost)?;
    let host = normalize_host(host_part)?;
    let port = parse_port(port_part)?;
    Ok((host, port))
}

fn parse_fingerprint_query(query: Option<&str>) -> Result<[u8; 32], InviteError> {
    let query = match query {
        Some(text) if !text.is_empty() => text,
        _ => return Err(InviteError::MissingFingerprint),
    };
    let segments: Vec<&str> = query.split('&').collect();
    let has_fp = segments.iter().any(|segment| {
        let key = segment.split_once('=').map(|(k, _)| k).unwrap_or(segment);
        key == "fp"
    });
    if !has_fp {
        return Err(InviteError::MissingFingerprint);
    }
    for segment in &segments {
        match segment.split_once('=') {
            Some((key, _)) if !key.is_empty() => {}
            _ => return Err(InviteError::MalformedQuery),
        }
    }
    let mut fp_value: Option<&str> = None;
    let mut fp_count = 0usize;
    for segment in &segments {
        let (key, value) = segment.split_once('=').ok_or(InviteError::MalformedQuery)?;
        if key != "fp" {
            return Err(InviteError::UnknownParameter);
        }
        fp_count += 1;
        fp_value = Some(value);
    }
    if fp_count > 1 {
        return Err(InviteError::DuplicateParameter);
    }
    let value = fp_value.ok_or(InviteError::MissingFingerprint)?;
    parse_pin_strict(value).map_err(|_| InviteError::InvalidFingerprint)
}

/// Parses one strict invite string per `docs/PROTOCOL.md` §3.
pub fn parse_invite(text: &str) -> Result<Invite, InviteError> {
    if text.len() > MAX_INVITE_BYTES {
        return Err(InviteError::TooLong);
    }
    if !is_printable_ascii(text) {
        return Err(InviteError::InvalidCharacter);
    }
    let rest = text
        .strip_prefix("strandis://")
        .ok_or(InviteError::WrongScheme)?;
    if rest.contains('#') {
        return Err(InviteError::Fragment);
    }
    let (authority, query) = match rest.split_once('?') {
        Some((before, after)) => (before, Some(after)),
        None => (rest, None),
    };
    if authority.contains('/') {
        return Err(InviteError::InvalidPath);
    }
    let (host, port) = parse_authority(authority)?;
    let fp = parse_fingerprint_query(query)?;
    Ok(Invite { host, port, fp })
}

fn canonical_wire_host(host: &str) -> Result<String, InviteError> {
    if let Some(inner) = host.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
        let address: Ipv6Addr = inner.parse().map_err(|_| InviteError::InvalidHost)?;
        return Ok(format!("[{}]", address));
    }
    if host.contains(':') {
        let address: Ipv6Addr = host.parse().map_err(|_| InviteError::InvalidHost)?;
        return Ok(format!("[{}]", address));
    }
    normalize_host(host)
}

/// Formats a canonical invite string, validating host, port and total length.
pub fn format_invite(host: &str, port: u16, fp: &[u8; 32]) -> Result<String, InviteError> {
    if port == 0 {
        return Err(InviteError::InvalidPort);
    }
    if !is_printable_ascii(host) {
        return Err(InviteError::InvalidCharacter);
    }
    let wire_host = canonical_wire_host(host)?;
    let invite = format!("strandis://{wire_host}:{port}?fp={}", format_pin(fp));
    if invite.len() > MAX_INVITE_BYTES {
        return Err(InviteError::TooLong);
    }
    Ok(invite)
}
