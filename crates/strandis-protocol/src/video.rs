//! VIDEO_CHUNK header parsing, stateful reassembly and frame chunking.

use crate::ProtocolError;
use crate::{
    MAX_JPEG_BYTES, VIDEO_CHUNK_DATA_MAX, VIDEO_CHUNK_HEADER_LEN, VIDEO_CHUNK_PAYLOAD_MAX,
};

const FLAG_FIRST: u8 = 0x01;
const FLAG_LAST: u8 = 0x02;

/// Parsed 13-byte VIDEO_CHUNK header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoChunkHeader {
    pub frame_id: u32,
    pub offset: u32,
    pub total_len: u32,
    pub flags: u8,
}

/// Result of feeding one VIDEO_CHUNK payload into an assembler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkOutcome {
    pub frame: Option<Vec<u8>>,
    pub dropped_partial: bool,
}

fn be_u32(bytes: &[u8], start: usize) -> u32 {
    u32::from_be_bytes([
        bytes[start],
        bytes[start + 1],
        bytes[start + 2],
        bytes[start + 3],
    ])
}

/// Validates a VIDEO_CHUNK payload and returns its header plus JPEG data slice.
pub fn parse_video_chunk_header(
    payload: &[u8],
) -> Result<(VideoChunkHeader, &[u8]), ProtocolError> {
    let length = payload.len();
    if length == 0 {
        return Err(ProtocolError::ZeroLength);
    }
    if length > VIDEO_CHUNK_PAYLOAD_MAX {
        return Err(ProtocolError::LengthExceedsCap {
            kind: 2,
            length: u32::try_from(length).unwrap_or(u32::MAX),
            cap: VIDEO_CHUNK_PAYLOAD_MAX as u32,
        });
    }
    if length < VIDEO_CHUNK_HEADER_LEN + 1 {
        return Err(ProtocolError::InvalidChunk(format!(
            "payload length {length} is below the minimum 14"
        )));
    }
    let header = VideoChunkHeader {
        frame_id: be_u32(payload, 0),
        offset: be_u32(payload, 4),
        total_len: be_u32(payload, 8),
        flags: payload[12],
    };
    let data = &payload[VIDEO_CHUNK_HEADER_LEN..];
    validate_chunk_fields(&header, data.len() as u32)?;
    Ok((header, data))
}

fn validate_chunk_fields(header: &VideoChunkHeader, data_len: u32) -> Result<(), ProtocolError> {
    if header.flags & !(FLAG_FIRST | FLAG_LAST) != 0 {
        return Err(ProtocolError::InvalidChunk(
            "reserved flag bits must be zero".to_string(),
        ));
    }
    if data_len == 0 || data_len as usize > VIDEO_CHUNK_DATA_MAX {
        return Err(ProtocolError::InvalidChunk(
            "chunk data length is out of range".to_string(),
        ));
    }
    let total = u64::from(header.total_len);
    if header.total_len == 0 || total > MAX_JPEG_BYTES as u64 {
        return Err(ProtocolError::InvalidChunk(
            "totalLen is out of range 1..=2097152".to_string(),
        ));
    }
    let end = u64::from(header.offset) + u64::from(data_len);
    if end > total {
        return Err(ProtocolError::InvalidChunk(
            "chunk extends past totalLen".to_string(),
        ));
    }
    let first = header.flags & FLAG_FIRST != 0;
    let last = header.flags & FLAG_LAST != 0;
    if first && header.offset != 0 {
        return Err(ProtocolError::InvalidChunk(
            "FIRST chunk offset must be zero".to_string(),
        ));
    }
    if last && end != total {
        return Err(ProtocolError::InvalidChunk(
            "LAST chunk must end exactly at totalLen".to_string(),
        ));
    }
    if !last && end >= total {
        return Err(ProtocolError::InvalidChunk(
            "non-LAST chunk must end before totalLen".to_string(),
        ));
    }
    Ok(())
}

#[derive(Debug)]
struct PartialFrame {
    frame_id: u32,
    total_len: u32,
    data: Vec<u8>,
}

/// Stateful single-frame VIDEO_CHUNK reassembler.
#[derive(Debug, Default)]
pub struct VideoChunkAssembler {
    partial: Option<PartialFrame>,
}

impl VideoChunkAssembler {
    pub fn new() -> Self {
        Self { partial: None }
    }

    pub fn push(&mut self, payload: &[u8]) -> Result<ChunkOutcome, ProtocolError> {
        let (header, data) = parse_video_chunk_header(payload)?;
        let first = header.flags & FLAG_FIRST != 0;
        let last = header.flags & FLAG_LAST != 0;
        if first {
            let dropped_partial = self.partial.take().is_some();
            if last {
                return Ok(ChunkOutcome {
                    frame: Some(data.to_vec()),
                    dropped_partial,
                });
            }
            let mut buffer = Vec::with_capacity(header.total_len as usize);
            buffer.extend_from_slice(data);
            self.partial = Some(PartialFrame {
                frame_id: header.frame_id,
                total_len: header.total_len,
                data: buffer,
            });
            return Ok(ChunkOutcome {
                frame: None,
                dropped_partial,
            });
        }
        let partial = self.partial.as_mut().ok_or_else(|| {
            ProtocolError::InvalidChunk("continuation chunk without a partial frame".to_string())
        })?;
        if partial.frame_id != header.frame_id {
            return Err(ProtocolError::InvalidChunk(
                "frameId does not match the partial frame".to_string(),
            ));
        }
        if partial.total_len != header.total_len {
            return Err(ProtocolError::InvalidChunk(
                "totalLen does not match the partial frame".to_string(),
            ));
        }
        if u64::from(header.offset) != partial.data.len() as u64 {
            return Err(ProtocolError::InvalidChunk(
                "chunk offset is not contiguous".to_string(),
            ));
        }
        partial.data.extend_from_slice(data);
        if last {
            let completed = self.partial.take().map(|frame| frame.data);
            Ok(ChunkOutcome {
                frame: completed,
                dropped_partial: false,
            })
        } else {
            Ok(ChunkOutcome {
                frame: None,
                dropped_partial: false,
            })
        }
    }
}

/// Splits a JPEG frame into VIDEO_CHUNK payloads with complete headers.
pub fn chunk_video_frame(frame_id: u32, jpeg: &[u8]) -> Result<Vec<Vec<u8>>, ProtocolError> {
    let total = jpeg.len();
    if total == 0 || total > MAX_JPEG_BYTES {
        return Err(ProtocolError::InvalidChunk(format!(
            "JPEG length {total} is out of range"
        )));
    }
    let total_len = total as u32;
    let mut chunks = Vec::new();
    let mut offset = 0usize;
    while offset < total {
        let end = (offset + VIDEO_CHUNK_DATA_MAX).min(total);
        let data = &jpeg[offset..end];
        let mut flags = 0u8;
        if offset == 0 {
            flags |= FLAG_FIRST;
        }
        if end == total {
            flags |= FLAG_LAST;
        }
        let mut chunk = Vec::with_capacity(VIDEO_CHUNK_HEADER_LEN + data.len());
        chunk.extend_from_slice(&frame_id.to_be_bytes());
        chunk.extend_from_slice(&(offset as u32).to_be_bytes());
        chunk.extend_from_slice(&total_len.to_be_bytes());
        chunk.push(flags);
        chunk.extend_from_slice(data);
        chunks.push(chunk);
        offset = end;
    }
    Ok(chunks)
}
