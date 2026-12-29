//! Pure Strandis v1 protocol implementation.
//!
//! This crate contains no I/O, no async runtime and no platform bindings. It
//! implements framing validation, strict JSON message parsing/encoding,
//! video-chunk reassembly, pin and safety-code helpers, invite parsing and the
//! embedded v1 key map as specified by `docs/PROTOCOL.md`.

mod client;
mod frame;
mod invite;
mod json;
mod keymap;
mod messages;
mod pin;
mod server;
mod validate;
mod video;

use std::fmt;

pub use client::{encode_client_message, parse_client_post_auth, parse_client_pre_auth};
pub use frame::{encode_json_frame, encode_video_chunk_frame, validate_frame_header};
pub use invite::{format_invite, parse_invite, Invite, InviteError};
pub use keymap::{key_codes, key_to_vk, VkKey};
pub use messages::{
    AuthErr, AuthErrCode, AuthMessage, AuthMode, AuthOk, ClientMessage, ErrorCode, ErrorMessage,
    Hello, InputEvent, KeyAction, Permissions, PointerButton, ServerMessage, StreamEffective,
    StreamRequest, StreamState, StreamStateKind, StreamStats,
};
pub use pin::{format_pin, parse_pin_strict, safety_code};
pub use server::{encode_server_message, parse_server_post_auth, parse_server_pre_auth};
pub use video::{
    chunk_video_frame, parse_video_chunk_header, ChunkOutcome, VideoChunkAssembler,
    VideoChunkHeader,
};

/// Protocol version carried in `hello`, `auth` and `authOk`.
pub const PROTOCOL_VERSION: u32 = 1;
/// Maximum JSON payload bytes before and including `authOk`.
pub const MAX_PRE_AUTH_JSON: usize = 4096;
/// Maximum JSON payload bytes after `authOk`.
pub const MAX_POST_AUTH_JSON: usize = 65536;
/// Maximum `input` message JSON payload bytes.
pub const MAX_INPUT_JSON: usize = 4096;
/// Maximum number of input events in one `input` batch.
pub const MAX_INPUT_EVENTS: usize = 64;
/// Maximum JPEG frame size in bytes.
pub const MAX_JPEG_BYTES: usize = 2 * 1024 * 1024;
/// Length of a `VIDEO_CHUNK` header inside its payload.
pub const VIDEO_CHUNK_HEADER_LEN: usize = 13;
/// Maximum JPEG data bytes carried by one `VIDEO_CHUNK`.
pub const VIDEO_CHUNK_DATA_MAX: usize = 16366;
/// Maximum `VIDEO_CHUNK` payload length (header + data).
pub const VIDEO_CHUNK_PAYLOAD_MAX: usize = 16379;
/// Maximum concurrent pre-auth connections on the host.
pub const MAX_PRE_AUTH_CONNECTIONS: usize = 8;

/// Connection phase governing JSON payload caps and allowed messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    PreAuth,
    PostAuth,
}

/// Frame kinds defined by protocol v1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameKind {
    Json,
    VideoChunk,
}

/// All protocol-layer failures. Messages never carry credentials or secrets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProtocolError {
    UnsupportedKind(u8),
    ReservedKind(u8),
    ZeroLength,
    LengthExceedsCap { kind: u8, length: u32, cap: u32 },
    InvalidFrameHeader,
    MalformedJson(String),
    MalformedMessage(String),
    UnsupportedVersion(i64),
    UnknownPreAuthType(String),
    InvalidInput(String),
    InvalidChunk(String),
    InvalidPin,
    InvalidFingerprint,
    Invite(InviteError),
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProtocolError::UnsupportedKind(k) => write!(f, "unsupported frame kind {k}"),
            ProtocolError::ReservedKind(k) => write!(f, "reserved frame kind {k}"),
            ProtocolError::ZeroLength => write!(f, "frame length must not be zero"),
            ProtocolError::LengthExceedsCap { kind, length, cap } => {
                write!(f, "frame kind {kind} length {length} exceeds cap {cap}")
            }
            ProtocolError::InvalidFrameHeader => write!(f, "invalid frame header"),
            ProtocolError::MalformedJson(detail) => write!(f, "malformed JSON: {detail}"),
            ProtocolError::MalformedMessage(detail) => {
                write!(f, "malformed message: {detail}")
            }
            ProtocolError::UnsupportedVersion(v) => {
                write!(f, "unsupported protocol version {v}")
            }
            ProtocolError::UnknownPreAuthType(t) => {
                write!(f, "unknown pre-auth message type {t:?}")
            }
            ProtocolError::InvalidInput(detail) => write!(f, "invalid input: {detail}"),
            ProtocolError::InvalidChunk(detail) => write!(f, "invalid video chunk: {detail}"),
            ProtocolError::InvalidPin => write!(f, "invalid fingerprint pin"),
            ProtocolError::InvalidFingerprint => write!(f, "invalid fingerprint"),
            ProtocolError::Invite(e) => write!(f, "invalid invite: {e}"),
        }
    }
}

impl std::error::Error for ProtocolError {}

impl From<InviteError> for ProtocolError {
    fn from(value: InviteError) -> Self {
        ProtocolError::Invite(value)
    }
}
