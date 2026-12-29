mod common;

use common::{array, bytes_to_hex, fixture, hex_to_bytes, text, u64_of};
use strandis_protocol::{
    encode_client_message, encode_json_frame, encode_server_message, encode_video_chunk_frame,
    parse_client_post_auth, parse_client_pre_auth, parse_server_post_auth, parse_server_pre_auth,
    parse_video_chunk_header, validate_frame_header, ClientMessage, FrameKind, Phase,
    ProtocolError, VideoChunkAssembler, VIDEO_CHUNK_HEADER_LEN, VIDEO_CHUNK_PAYLOAD_MAX,
};

fn is_pre_auth_message_name(name: &str) -> bool {
    matches!(
        name,
        "hello_password"
            | "hello_approval"
            | "auth_session_password_formatted"
            | "auth_session_password_lowercase_spaces"
            | "auth_permanent_password"
            | "auth_approval_omitted_password"
            | "auth_approval_null_password"
            | "approvalPending"
    ) || name.starts_with("authErr_")
}

fn parse_json_frame(name: &str, direction: &str, payload: &[u8]) -> Result<Vec<u8>, ProtocolError> {
    let pre_auth = is_pre_auth_message_name(name);
    match (direction, pre_auth) {
        ("client->server", true) => {
            let message = parse_client_pre_auth(payload)?;
            encode_client_message(&message)
        }
        ("client->server", false) => {
            let message = parse_client_post_auth(payload)?.ok_or_else(|| {
                ProtocolError::MalformedMessage("known message was ignored".to_string())
            })?;
            encode_client_message(&message)
        }
        ("server->client", true) => {
            let message = parse_server_pre_auth(payload)?;
            encode_server_message(&message)
        }
        ("server->client", false) => {
            let message = parse_server_post_auth(payload)?.ok_or_else(|| {
                ProtocolError::MalformedMessage("known message was ignored".to_string())
            })?;
            encode_server_message(&message)
        }
        (other, _) => panic!("unexpected direction {other}"),
    }
}

#[test]
fn golden_frames_decode_reencode_and_match_messages() {
    let frames_fixture = fixture("frames.json");
    let messages_fixture = fixture("messages.json");
    let frames = array(&frames_fixture, "frames");
    let messages = array(&messages_fixture, "messages");
    assert_eq!(frames.len(), 14);
    assert_eq!(messages.len(), 44);

    let mut assembler = VideoChunkAssembler::new();
    let mut completed: Vec<(u32, Vec<u8>)> = Vec::new();

    for frame in frames {
        let name = text(frame, "name");
        let direction = text(frame, "direction");
        let kind = u64_of(frame, "kind") as u8;
        let payload_length = u64_of(frame, "payloadLength") as u32;
        let frame_bytes = hex_to_bytes(text(frame, "frameHex"));
        let payload = hex_to_bytes(text(frame, "payloadHex"));

        assert_eq!(frame_bytes[0], kind, "{name}");
        let declared = u32::from_be_bytes([
            frame_bytes[1],
            frame_bytes[2],
            frame_bytes[3],
            frame_bytes[4],
        ]);
        assert_eq!(declared, payload_length, "{name}");
        assert_eq!(frame_bytes.len(), 5 + payload_length as usize, "{name}");
        assert_eq!(&frame_bytes[5..], payload.as_slice(), "{name}");
        assert_eq!(bytes_to_hex(&payload), text(frame, "payloadHex"), "{name}");

        let kind_enum = validate_frame_header(kind, declared, Phase::PostAuth)
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        match kind_enum {
            FrameKind::Json => {
                assert_eq!(kind, 1);
                let message_name = text(frame, "messageName");
                if is_pre_auth_message_name(message_name) {
                    validate_frame_header(kind, declared, Phase::PreAuth)
                        .unwrap_or_else(|error| panic!("{name}: {error}"));
                }
                let reencoded = parse_json_frame(message_name, direction, &payload)
                    .unwrap_or_else(|error| panic!("{name}: {error}"));
                assert_eq!(
                    reencoded, payload,
                    "{name}: re-encoded JSON must be byte-identical"
                );
                let linked = messages
                    .iter()
                    .find(|entry| text(entry, "name") == message_name)
                    .unwrap_or_else(|| panic!("{name}: missing linked message {message_name}"));
                let parsed_frame: serde_json::Value = serde_json::from_slice(&payload).unwrap();
                assert_eq!(
                    parsed_frame, linked["message"],
                    "{name}: payload must match linked message"
                );
            }
            FrameKind::VideoChunk => {
                assert_eq!(kind, 2);
                assert!(
                    validate_frame_header(kind, declared, Phase::PreAuth).is_err(),
                    "{name}: video chunks are post-auth only"
                );
                let chunk = &frame["chunk"];
                let data_len = (payload.len() - VIDEO_CHUNK_HEADER_LEN) as u64;
                let (header, data) = parse_video_chunk_header(&payload)
                    .unwrap_or_else(|error| panic!("{name}: {error}"));
                assert_eq!(
                    u64::from(header.frame_id),
                    u64_of(chunk, "frameId"),
                    "{name}"
                );
                assert_eq!(u64::from(header.offset), u64_of(chunk, "offset"), "{name}");
                assert_eq!(
                    u64::from(header.total_len),
                    u64_of(chunk, "totalLen"),
                    "{name}"
                );
                assert_eq!(u64::from(header.flags), u64_of(chunk, "flags"), "{name}");
                assert_eq!(data_len, u64_of(chunk, "dataLength"), "{name}");
                assert_eq!(encode_video_chunk_frame(&payload).unwrap(), frame_bytes);
                let outcome = assembler.push(&payload).unwrap();
                if let Some(complete) = outcome.frame {
                    completed.push((header.frame_id, complete));
                }
                let _ = data;
            }
        }
    }

    assert_eq!(completed.len(), 3);
    assert_eq!(completed[0], (1, hex_to_bytes("ffd8ffd9")));
    assert_eq!(completed[1], (7, hex_to_bytes("ffd8ffe000ffd9")));
    assert_eq!(completed[2], (8, hex_to_bytes("ffd8ffe000104a464600ffd9")));
}

fn invalid_frame_is_rejected(frame: &serde_json::Value) -> bool {
    let name = text(frame, "name");
    let direction = text(frame, "direction");
    let kind = u64_of(frame, "kind") as u8;
    let bytes = hex_to_bytes(text(frame, "frameHex"));
    if bytes.len() < 5 {
        return true;
    }
    let length = u32::from_be_bytes([bytes[1], bytes[2], bytes[3], bytes[4]]);
    let phase = if name.contains("pre_auth") {
        Phase::PreAuth
    } else {
        Phase::PostAuth
    };
    if validate_frame_header(kind, length, phase).is_err() {
        return true;
    }
    if kind == 2 && direction != "server->client" {
        return true;
    }
    let payload = &bytes[5..];
    if payload.len() != length as usize {
        return true;
    }
    match kind {
        1 => parse_client_post_auth(payload).is_err() || parse_client_pre_auth(payload).is_err(),
        2 => parse_video_chunk_header(payload).is_err(),
        _ => false,
    }
}

#[test]
fn golden_invalid_frames_are_rejected() {
    let frames_fixture = fixture("frames.json");
    let invalid = array(&frames_fixture, "invalidFrames");
    assert_eq!(invalid.len(), 8);
    for frame in invalid {
        let name = text(frame, "name");
        assert!(
            invalid_frame_is_rejected(frame),
            "invalid frame accepted: {name}"
        );
    }

    let too_large = invalid
        .iter()
        .find(|entry| text(entry, "name") == "json_payload_too_large_pre_auth_header_only")
        .unwrap();
    let bytes = hex_to_bytes(text(too_large, "frameHex"));
    let length = u32::from_be_bytes([bytes[1], bytes[2], bytes[3], bytes[4]]);
    assert_eq!(length, 4097);
    assert_eq!(
        validate_frame_header(1, length, Phase::PreAuth),
        Err(ProtocolError::LengthExceedsCap {
            kind: 1,
            length: 4097,
            cap: 4096
        })
    );
    assert_eq!(
        validate_frame_header(3, 1, Phase::PostAuth),
        Err(ProtocolError::ReservedKind(3))
    );
    assert_eq!(
        validate_frame_header(4, 1, Phase::PreAuth),
        Err(ProtocolError::ReservedKind(4))
    );
    assert_eq!(
        validate_frame_header(5, 1, Phase::PostAuth),
        Err(ProtocolError::UnsupportedKind(5))
    );
    assert_eq!(
        validate_frame_header(0, 1, Phase::PostAuth),
        Err(ProtocolError::UnsupportedKind(0))
    );
    assert_eq!(
        validate_frame_header(255, 1, Phase::PostAuth),
        Err(ProtocolError::UnsupportedKind(255))
    );
}

#[test]
fn frame_header_boundaries_are_enforced_before_payloads() {
    assert_eq!(
        validate_frame_header(1, 0, Phase::PreAuth),
        Err(ProtocolError::ZeroLength)
    );
    assert_eq!(
        validate_frame_header(1, 1, Phase::PreAuth),
        Ok(FrameKind::Json)
    );
    assert_eq!(
        validate_frame_header(1, 4096, Phase::PreAuth),
        Ok(FrameKind::Json)
    );
    assert_eq!(
        validate_frame_header(1, 4097, Phase::PreAuth),
        Err(ProtocolError::LengthExceedsCap {
            kind: 1,
            length: 4097,
            cap: 4096
        })
    );
    assert_eq!(
        validate_frame_header(1, 65536, Phase::PostAuth),
        Ok(FrameKind::Json)
    );
    assert_eq!(
        validate_frame_header(1, 65537, Phase::PostAuth),
        Err(ProtocolError::LengthExceedsCap {
            kind: 1,
            length: 65537,
            cap: 65536
        })
    );
    assert!(validate_frame_header(2, 17, Phase::PreAuth).is_err());
    assert_eq!(
        validate_frame_header(2, 0, Phase::PostAuth),
        Err(ProtocolError::ZeroLength)
    );
    assert!(validate_frame_header(2, 13, Phase::PostAuth).is_err());
    assert_eq!(
        validate_frame_header(2, 14, Phase::PostAuth),
        Ok(FrameKind::VideoChunk)
    );
    assert_eq!(
        validate_frame_header(2, VIDEO_CHUNK_PAYLOAD_MAX as u32, Phase::PostAuth),
        Ok(FrameKind::VideoChunk)
    );
    assert!(validate_frame_header(2, VIDEO_CHUNK_PAYLOAD_MAX as u32 + 1, Phase::PostAuth).is_err());
}

#[test]
fn encode_frame_helpers_validate_and_emit_big_endian_headers() {
    let frame = encode_json_frame(Phase::PreAuth, b"{}").unwrap();
    assert_eq!(frame, vec![1, 0, 0, 0, 2, b'{', b'}']);
    assert_eq!(
        encode_json_frame(Phase::PreAuth, b""),
        Err(ProtocolError::ZeroLength)
    );
    let over = vec![b' '; 4097];
    assert!(matches!(
        encode_json_frame(Phase::PreAuth, &over),
        Err(ProtocolError::LengthExceedsCap {
            kind: 1,
            cap: 4096,
            ..
        })
    ));
    assert!(encode_json_frame(Phase::PostAuth, &vec![b' '; 65536]).is_ok());
    assert!(encode_json_frame(Phase::PostAuth, &vec![b' '; 65537]).is_err());

    let chunk_payload = [0u8; 14];
    let chunk_frame = encode_video_chunk_frame(&chunk_payload).unwrap();
    assert_eq!(&chunk_frame[..5], &[2, 0, 0, 0, 14]);
    assert_eq!(&chunk_frame[5..], &chunk_payload);
    assert!(encode_video_chunk_frame(&[0u8; 13]).is_err());
    assert!(encode_video_chunk_frame(&vec![0u8; 16380]).is_err());
}

#[test]
fn unicode_text_frame_sizes_match_spec() {
    let fixture_payload =
        "{\"type\":\"input\",\"events\":[{\"event\":\"text\",\"text\":\"Grüße, 世界! 😀\"}]}";
    assert_eq!(fixture_payload.len(), 75);
    let message = parse_client_post_auth(fixture_payload.as_bytes())
        .unwrap()
        .unwrap();
    match message {
        ClientMessage::Input(ref events) => match &events[0] {
            strandis_protocol::InputEvent::Text { text } => {
                assert_eq!(text, "Grüße, 世界! 😀");
                assert_eq!(text.len(), 21);
            }
            other => panic!("unexpected event {other:?}"),
        },
        other => panic!("unexpected message {other:?}"),
    }
    let encoded = encode_client_message(&message).unwrap();
    assert_eq!(encoded, fixture_payload.as_bytes());
    let framed = encode_json_frame(Phase::PostAuth, &encoded).unwrap();
    assert_eq!(framed.len(), 80);
    assert_eq!(&framed[..5], &[1, 0, 0, 0, 75]);
}
