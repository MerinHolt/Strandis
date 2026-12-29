//! Frame header validation and frame encoding (kind, big-endian length, payload).

use crate::{FrameKind, Phase, ProtocolError};
use crate::{
    MAX_POST_AUTH_JSON, MAX_PRE_AUTH_JSON, VIDEO_CHUNK_HEADER_LEN, VIDEO_CHUNK_PAYLOAD_MAX,
};

fn clamp_u32(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

/// Validates a frame header `(kind, payload length)` for the given phase
/// before any payload allocation occurs.
pub fn validate_frame_header(
    kind: u8,
    length: u32,
    phase: Phase,
) -> Result<FrameKind, ProtocolError> {
    match kind {
        1 => {
            let cap = match phase {
                Phase::PreAuth => MAX_PRE_AUTH_JSON,
                Phase::PostAuth => MAX_POST_AUTH_JSON,
            };
            let cap_u32 = cap as u32;
            if length == 0 {
                Err(ProtocolError::ZeroLength)
            } else if length > cap_u32 {
                Err(ProtocolError::LengthExceedsCap {
                    kind: 1,
                    length,
                    cap: cap_u32,
                })
            } else {
                Ok(FrameKind::Json)
            }
        }
        2 => {
            if phase != Phase::PostAuth {
                return Err(ProtocolError::InvalidFrameHeader);
            }
            let min_len = (VIDEO_CHUNK_HEADER_LEN + 1) as u32;
            if length == 0 {
                Err(ProtocolError::ZeroLength)
            } else if length < min_len {
                Err(ProtocolError::InvalidFrameHeader)
            } else if length > VIDEO_CHUNK_PAYLOAD_MAX as u32 {
                Err(ProtocolError::LengthExceedsCap {
                    kind: 2,
                    length,
                    cap: VIDEO_CHUNK_PAYLOAD_MAX as u32,
                })
            } else {
                Ok(FrameKind::VideoChunk)
            }
        }
        3 | 4 => Err(ProtocolError::ReservedKind(kind)),
        other => Err(ProtocolError::UnsupportedKind(other)),
    }
}

/// Builds a kind-1 JSON frame from `payload` after validating its length cap.
pub fn encode_json_frame(phase: Phase, payload: &[u8]) -> Result<Vec<u8>, ProtocolError> {
    let length = clamp_u32(payload.len());
    validate_frame_header(1, length, phase)?;
    let mut frame = Vec::with_capacity(5 + payload.len());
    frame.push(1);
    frame.extend_from_slice(&length.to_be_bytes());
    frame.extend_from_slice(payload);
    Ok(frame)
}

/// Builds a kind-2 video chunk frame (post-auth server-to-client only).
pub fn encode_video_chunk_frame(payload: &[u8]) -> Result<Vec<u8>, ProtocolError> {
    let length = clamp_u32(payload.len());
    validate_frame_header(2, length, Phase::PostAuth)?;
    let mut frame = Vec::with_capacity(5 + payload.len());
    frame.push(2);
    frame.extend_from_slice(&length.to_be_bytes());
    frame.extend_from_slice(payload);
    Ok(frame)
}
