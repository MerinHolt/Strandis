mod common;

use common::{array, bytes_to_hex, fixture, hex_to_bytes, text, u64_of};
use serde_json::Value;
use strandis_protocol::{
    chunk_video_frame, encode_video_chunk_frame, parse_video_chunk_header, ChunkOutcome,
    ProtocolError, VideoChunkAssembler, VideoChunkHeader, MAX_JPEG_BYTES, VIDEO_CHUNK_DATA_MAX,
    VIDEO_CHUNK_HEADER_LEN, VIDEO_CHUNK_PAYLOAD_MAX,
};

fn chunk_payload(chunk: &Value) -> Vec<u8> {
    let frame_id = u64_of(chunk, "frameId") as u32;
    let offset = u64_of(chunk, "offset") as u32;
    let total_len = u64_of(chunk, "totalLen") as u32;
    let flags = u64_of(chunk, "flags") as u8;
    let data_length = u64_of(chunk, "dataLength") as usize;
    let data = match chunk.get("dataHex") {
        Some(Value::String(hex)) => {
            let bytes = hex_to_bytes(hex);
            assert_eq!(bytes.len(), data_length);
            bytes
        }
        Some(Value::Null) => vec![0u8; data_length],
        _ => panic!("chunk has bad dataHex"),
    };
    let mut payload = Vec::with_capacity(VIDEO_CHUNK_HEADER_LEN + data.len());
    payload.extend_from_slice(&frame_id.to_be_bytes());
    payload.extend_from_slice(&offset.to_be_bytes());
    payload.extend_from_slice(&total_len.to_be_bytes());
    payload.push(flags);
    payload.extend_from_slice(&data);
    payload
}

fn build_header_only(
    frame_id: u32,
    offset: u32,
    total_len: u32,
    flags: u8,
    data_length: usize,
) -> Vec<u8> {
    let mut payload = Vec::with_capacity(VIDEO_CHUNK_HEADER_LEN + data_length);
    payload.extend_from_slice(&frame_id.to_be_bytes());
    payload.extend_from_slice(&offset.to_be_bytes());
    payload.extend_from_slice(&total_len.to_be_bytes());
    payload.push(flags);
    payload.resize(VIDEO_CHUNK_HEADER_LEN + data_length, 0);
    payload
}

#[test]
fn golden_valid_video_chunk_sequences_complete_and_drop_as_expected() {
    let fixture_value = fixture("video_chunks.json");
    let valid = array(&fixture_value, "valid");
    assert_eq!(valid.len(), 4);
    for case in valid {
        let name = text(case, "name");
        let chunks = array(case, "chunks");
        let expected = &case["expected"];
        let mut assembler = VideoChunkAssembler::new();
        let mut completed_ids = Vec::new();
        let mut completed_hex = Vec::new();
        let mut dropped_ids = Vec::new();
        let mut active: Option<u32> = None;

        for chunk in chunks {
            let payload = chunk_payload(chunk);
            assert_eq!(
                payload.len(),
                VIDEO_CHUNK_HEADER_LEN + u64_of(chunk, "dataLength") as usize
            );
            let (header, data) = parse_video_chunk_header(&payload)
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            assert_eq!(header.frame_id as u64, u64_of(chunk, "frameId"), "{name}");
            assert_eq!(header.offset as u64, u64_of(chunk, "offset"), "{name}");
            assert_eq!(header.total_len as u64, u64_of(chunk, "totalLen"), "{name}");
            assert_eq!(header.flags as u64, u64_of(chunk, "flags"), "{name}");
            assert_eq!(data.len() as u64, u64_of(chunk, "dataLength"), "{name}");

            let frame = encode_video_chunk_frame(&payload).unwrap();
            assert_eq!(frame[0], 2, "{name}");
            assert_eq!(
                u32::from_be_bytes([frame[1], frame[2], frame[3], frame[4]]) as usize,
                payload.len(),
                "{name}"
            );
            assert_eq!(&frame[5..], payload.as_slice(), "{name}");

            let outcome: ChunkOutcome = assembler
                .push(&payload)
                .unwrap_or_else(|error| panic!("{name}: {error}"));
            if outcome.dropped_partial {
                dropped_ids.push(active.expect("dropped frame was active"));
            }
            if let Some(complete) = outcome.frame {
                completed_ids.push(header.frame_id as u64);
                completed_hex.push(bytes_to_hex(&complete));
                active = None;
            }
            if header.flags & 1 != 0 && header.flags & 2 == 0 {
                active = Some(header.frame_id);
            }
        }

        let expected_ids: Vec<u64> = expected["completedFrameIds"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_u64().unwrap())
            .collect();
        let expected_hex: Vec<String> = expected["completedHex"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_str().unwrap().to_string())
            .collect();
        let expected_dropped: Vec<u32> = expected["droppedFrameIds"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_u64().unwrap() as u32)
            .collect();
        assert_eq!(completed_ids, expected_ids, "{name}");
        assert_eq!(completed_hex, expected_hex, "{name}");
        assert_eq!(dropped_ids, expected_dropped, "{name}");
    }
}

#[test]
fn golden_video_chunk_header_vectors_are_big_endian_and_exact() {
    let fixture_value = fixture("video_chunks.json");
    let vectors = array(&fixture_value, "headerVectors");
    assert_eq!(vectors.len(), 4);
    for vector in vectors {
        let name = text(vector, "name");
        let frame_id = u64_of(vector, "frameId") as u32;
        let offset = u64_of(vector, "offset") as u32;
        let total_len = u64_of(vector, "totalLen") as u32;
        let flags = u64_of(vector, "flags") as u8;
        let data_length = u64_of(vector, "dataLength") as usize;
        let payload = build_header_only(frame_id, offset, total_len, flags, data_length);

        assert_eq!(
            bytes_to_hex(&payload[..VIDEO_CHUNK_HEADER_LEN]),
            text(vector, "headerHex"),
            "{name}"
        );
        assert_eq!(
            payload.len() as u64,
            u64_of(vector, "payloadLength"),
            "{name}"
        );
        if let Some(expected_data) = vector.get("dataHex").and_then(Value::as_str) {
            assert_eq!(
                &payload[VIDEO_CHUNK_HEADER_LEN..],
                hex_to_bytes(expected_data).as_slice()
            );
        }

        let (header, data) =
            parse_video_chunk_header(&payload).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(
            header,
            VideoChunkHeader {
                frame_id,
                offset,
                total_len,
                flags
            },
            "{name}"
        );
        assert_eq!(data.len(), data_length, "{name}");
        let frame = encode_video_chunk_frame(&payload).unwrap();
        assert_eq!(frame.len() as u64, u64_of(vector, "frameLength"), "{name}");
        assert_eq!(frame[0], 2, "{name}");
        assert_eq!(
            u32::from_be_bytes([frame[1], frame[2], frame[3], frame[4]]) as usize,
            VIDEO_CHUNK_HEADER_LEN + data_length,
            "{name}"
        );
    }
    let limits = &fixture_value["limits"];
    assert_eq!(
        u64_of(limits, "minPayloadLength") as usize,
        VIDEO_CHUNK_HEADER_LEN + 1
    );
    assert_eq!(
        u64_of(limits, "maxPayloadLength") as usize,
        VIDEO_CHUNK_PAYLOAD_MAX
    );
    assert_eq!(u64_of(limits, "minDataLength") as usize, 1);
    assert_eq!(
        u64_of(limits, "maxDataLength") as usize,
        VIDEO_CHUNK_DATA_MAX
    );
    assert_eq!(u64_of(limits, "maxTotalLen") as usize, MAX_JPEG_BYTES);
}

#[test]
fn golden_invalid_video_chunk_sequences_are_rejected() {
    let fixture_value = fixture("video_chunks.json");
    let invalid = array(&fixture_value, "invalid");
    assert_eq!(invalid.len(), 16);
    for case in invalid {
        let name = text(case, "name");
        let chunks = array(case, "chunks");
        let mut assembler = VideoChunkAssembler::new();
        let mut rejected = false;
        for chunk in chunks {
            let payload = chunk_payload(chunk);
            if parse_video_chunk_header(&payload).is_err() {
                rejected = true;
                break;
            }
            if assembler.push(&payload).is_err() {
                rejected = true;
                break;
            }
        }
        assert!(rejected, "invalid video chunk sequence accepted: {name}");
    }
}

#[test]
fn header_errors_cover_each_wire_invariant() {
    assert_eq!(
        parse_video_chunk_header(&[]),
        Err(ProtocolError::ZeroLength)
    );
    assert!(matches!(
        parse_video_chunk_header(&vec![0u8; VIDEO_CHUNK_PAYLOAD_MAX + 1]),
        Err(ProtocolError::LengthExceedsCap { kind: 2, .. })
    ));
    assert!(parse_video_chunk_header(&[0u8; VIDEO_CHUNK_HEADER_LEN]).is_err());
    let mut reserved = build_header_only(1, 0, 4, 0x07, 4);
    assert!(parse_video_chunk_header(&reserved).is_err());
    reserved[12] = 0x03;
    assert!(parse_video_chunk_header(&reserved).is_ok());
    assert!(parse_video_chunk_header(&build_header_only(1, 0, 0, 3, 1)).is_err());
    assert!(
        parse_video_chunk_header(&build_header_only(1, 0, MAX_JPEG_BYTES as u32 + 1, 3, 1))
            .is_err()
    );
    assert!(parse_video_chunk_header(&build_header_only(1, 1, 2, 3, 1)).is_err());
    assert!(parse_video_chunk_header(&build_header_only(1, 0, 2, 3, 3)).is_err());
    assert!(parse_video_chunk_header(&build_header_only(1, 0, 8, 3, 4)).is_err());
    assert!(parse_video_chunk_header(&build_header_only(1, 0, 4, 1, 4)).is_err());
    assert!(parse_video_chunk_header(&build_header_only(1, 0, 4, 0, 1)).is_ok());
    let mut assembler = VideoChunkAssembler::new();
    assert!(assembler.push(&build_header_only(1, 0, 4, 0, 1)).is_err());
}

#[test]
fn chunk_video_frame_splits_roundtrip_and_boundaries() {
    let small = vec![0xFF, 0xD8, 0xFF, 0xD9];
    let chunks = chunk_video_frame(42, &small).unwrap();
    assert_eq!(chunks.len(), 1);
    assert_eq!(chunks[0][..13], [0, 0, 0, 42, 0, 0, 0, 0, 0, 0, 0, 4, 3]);
    assert_eq!(&chunks[0][13..], small.as_slice());

    let exact = vec![0xAB; VIDEO_CHUNK_DATA_MAX];
    let exact_chunks = chunk_video_frame(1, &exact).unwrap();
    assert_eq!(exact_chunks.len(), 1);
    assert_eq!(exact_chunks[0][12], 3);

    let plus_one = vec![0x5A; VIDEO_CHUNK_DATA_MAX + 1];
    let split = chunk_video_frame(2, &plus_one).unwrap();
    assert_eq!(split.len(), 2);
    assert_eq!(split[0][12], 1);
    assert_eq!(split[1][12], 2);
    assert_eq!(
        u32::from_be_bytes(split[1][4..8].try_into().unwrap()),
        VIDEO_CHUNK_DATA_MAX as u32
    );
    assert_eq!(split[1].len(), VIDEO_CHUNK_HEADER_LEN + 1);
    assert_eq!(split[0].len(), VIDEO_CHUNK_PAYLOAD_MAX);

    let jpeg: Vec<u8> = (0..MAX_JPEG_BYTES).map(|i| (i * 37 % 251) as u8).collect();
    let chunks = chunk_video_frame(u32::MAX, &jpeg).unwrap();
    assert_eq!(chunks.len(), MAX_JPEG_BYTES.div_ceil(VIDEO_CHUNK_DATA_MAX));
    assert_eq!(chunks[0][12], 1);
    assert_eq!(chunks.last().unwrap()[12], 2);
    let mut rebuilt = Vec::with_capacity(MAX_JPEG_BYTES);
    let mut assembler = VideoChunkAssembler::new();
    let mut previous_end = 0usize;
    for (index, payload) in chunks.iter().enumerate() {
        assert!(payload.len() >= 14 && payload.len() <= VIDEO_CHUNK_PAYLOAD_MAX);
        let (header, data) = parse_video_chunk_header(payload).unwrap();
        assert_eq!(header.frame_id, u32::MAX);
        assert_eq!(header.offset as usize, previous_end);
        assert_eq!(header.total_len as usize, MAX_JPEG_BYTES);
        assert_eq!(
            header.flags,
            if index == 0 {
                1
            } else if index + 1 == chunks.len() {
                2
            } else {
                0
            }
        );
        assert!(!data.is_empty() && data.len() <= VIDEO_CHUNK_DATA_MAX);
        previous_end += data.len();
        rebuilt.extend_from_slice(data);
        let frame = encode_video_chunk_frame(payload).unwrap();
        assert!(frame.len() <= 16384);
        let outcome = assembler.push(&frame[5..]).unwrap();
        if index + 1 == chunks.len() {
            assert_eq!(outcome.frame.as_deref(), Some(jpeg.as_slice()));
        } else {
            assert!(outcome.frame.is_none());
        }
    }
    assert_eq!(rebuilt, jpeg);
    assert_eq!(previous_end, MAX_JPEG_BYTES);

    assert!(chunk_video_frame(1, &[]).is_err());
    assert!(chunk_video_frame(1, &vec![0u8; MAX_JPEG_BYTES + 1]).is_err());
}
