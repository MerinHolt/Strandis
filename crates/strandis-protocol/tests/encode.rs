mod common;

use strandis_protocol::{
    encode_client_message, encode_server_message, parse_client_post_auth, parse_client_pre_auth,
    parse_server_post_auth, parse_server_pre_auth, AuthMessage, AuthOk, ClientMessage, Hello,
    InputEvent, KeyAction, Permissions, ProtocolError, ServerMessage, StreamRequest, StreamStats,
};

fn client_pre(json: &str) -> Result<ClientMessage, ProtocolError> {
    parse_client_pre_auth(json.as_bytes())
}

fn parse_post(json: &str) -> Result<Option<ClientMessage>, ProtocolError> {
    parse_client_post_auth(json.as_bytes())
}

#[test]
fn u64_and_u32_boundaries_roundtrip_exactly() {
    let ping = r#"{"type":"ping","id":4294967295,"clientTimeMs":18446744073709551615}"#;
    let parsed = parse_post(ping).unwrap().unwrap();
    assert_eq!(
        parsed,
        ClientMessage::Ping {
            id: u32::MAX,
            client_time_ms: u64::MAX
        }
    );
    assert_eq!(encode_client_message(&parsed).unwrap(), ping.as_bytes());
    assert_eq!(
        encode_client_message(&parsed).unwrap(),
        br#"{"type":"ping","id":4294967295,"clientTimeMs":18446744073709551615}"#
    );

    let stats = br#"{"type":"streamStats","framesReceived":18446744073709551615,"framesDropped":0,"bytesReceived":9007199254740993,"decodeMsAvg":4294967295,"rttMs":0}"#;
    let parsed = parse_post(std::str::from_utf8(stats).unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(
        parsed,
        ClientMessage::StreamStats(StreamStats {
            frames_received: u64::MAX,
            frames_dropped: 0,
            bytes_received: 9_007_199_254_740_993,
            decode_ms_avg: u32::MAX,
            rtt_ms: 0,
        })
    );
    assert_eq!(encode_client_message(&parsed).unwrap(), stats);

    let pong = r#"{"type":"pong","id":4294967295,"clientTimeMs":18446744073709551615}"#;
    let parsed = parse_server_post_auth(pong.as_bytes()).unwrap().unwrap();
    assert_eq!(
        parsed,
        ServerMessage::Pong {
            id: u32::MAX,
            client_time_ms: u64::MAX
        }
    );
    assert_eq!(encode_server_message(&parsed).unwrap(), pong.as_bytes());

    for bad in [
        r#"{"type":"ping","id":4294967296,"clientTimeMs":0}"#,
        r#"{"type":"ping","id":-1,"clientTimeMs":0}"#,
        r#"{"type":"ping","id":1,"clientTimeMs":18446744073709551616}"#,
        r#"{"type":"ping","id":1,"clientTimeMs":-1}"#,
        r#"{"type":"ping","id":1,"clientTimeMs":1e3}"#,
        r#"{"type":"ping","id":1,"clientTimeMs":1.0}"#,
        r#"{"type":"ping","id":1,"clientTimeMs":"2"}"#,
        r#"{"type":"ping","id":1,"clientTimeMs":null}"#,
        r#"{"type":"ping","id":null,"clientTimeMs":2}"#,
        r#"{"type":"ping","id":1}"#,
    ] {
        assert!(parse_post(bad).is_err(), "accepted {bad}");
    }
    for bad in [
        r#"{"type":"pong","id":4294967296,"clientTimeMs":0}"#,
        r#"{"type":"pong","id":1,"clientTimeMs":18446744073709551616}"#,
        r#"{"type":"pong","id":null,"clientTimeMs":1}"#,
    ] {
        assert!(
            parse_server_post_auth(bad.as_bytes()).is_err(),
            "accepted {bad}"
        );
    }
}

#[test]
fn auth_and_hello_field_bounds() {
    let auth = |client_name: &str, password: Option<&str>| match password {
        Some(pw) => format!(
            r#"{{"type":"auth","protocolVersion":1,"clientName":"{client_name}","password":"{pw}"}}"#
        ),
        None => format!(r#"{{"type":"auth","protocolVersion":1,"clientName":"{client_name}"}}"#),
    };
    assert!(client_pre(&auth("", None)).is_err());
    assert!(client_pre(&auth(&"a".repeat(64), None)).is_ok());
    assert!(client_pre(&auth(&"a".repeat(65), None)).is_err());
    assert!(client_pre(&auth(&"😀".repeat(64), None)).is_ok());
    assert!(client_pre(&auth("x", Some(""))).is_ok());
    assert!(client_pre(&auth("x", Some(&"a".repeat(256)))).is_ok());
    assert!(client_pre(&auth("x", Some(&"a".repeat(257)))).is_err());
    assert!(client_pre(&auth("x", Some(&"é".repeat(128)))).is_ok());
    assert!(client_pre(&auth("x", Some(&"é".repeat(129)))).is_err());
    assert!(
        client_pre(r#"{"type":"auth","protocolVersion":1,"clientName":"x","password":null}"#)
            .is_ok()
    );
    assert!(
        client_pre(r#"{"type":"auth","protocolVersion":1,"clientName":"x","password":5}"#).is_err()
    );
    assert!(client_pre(r#"{"type":"auth","protocolVersion":1,"clientName":null}"#).is_err());
    assert!(client_pre(r#"{"type":"auth","protocolVersion":1}"#).is_err());

    let hello = |host: &str| {
        parse_server_pre_auth(
            format!(r#"{{"type":"hello","protocolVersion":1,"hostName":"{host}","authMode":"password"}}"#).as_bytes(),
        )
    };
    assert!(hello("").is_err());
    assert!(hello(&"h".repeat(64)).is_ok());
    assert!(hello(&"h".repeat(65)).is_err());
    assert!(hello(&"😀".repeat(64)).is_ok());
    assert!(hello(&"😀".repeat(65)).is_err());

    let auth_ok = |permissions: &str, stream: &str| {
        parse_server_pre_auth(
            format!(r#"{{"type":"authOk","protocolVersion":1,"sessionId":42,"permissions":{permissions},"stream":{stream}}}"#).as_bytes(),
        )
    };
    let good_stream = r#"{"maxWidth":1600,"maxFps":15,"quality":55}"#;
    assert!(auth_ok(r#"{"control":true}"#, good_stream).is_ok());
    assert!(auth_ok(r#"{"control":false}"#, good_stream).is_ok());
    assert!(auth_ok(
        r#"{"control":true}"#,
        r#"{"maxWidth":641,"maxFps":15,"quality":55}"#
    )
    .is_err());
    assert!(auth_ok(r#"{"control":true}"#, r#"{"maxWidth":1600,"maxFps":15}"#).is_err());
    assert!(auth_ok(
        r#"{"control":true}"#,
        r#"{"maxWidth":1600,"maxFps":25,"quality":55}"#
    )
    .is_err());
    assert!(auth_ok(r#"{}"#, good_stream).is_err());
    assert!(auth_ok(r#"null"#, good_stream).is_err());
}

#[test]
fn configure_stream_and_encode_validation() {
    let configure = |w: i64, f: i64, q: i64| {
        parse_post(&format!(
            r#"{{"type":"configureStream","maxWidth":{w},"maxFps":{f},"quality":{q}}}"#
        ))
    };
    assert!(configure(640, 5, 40).unwrap().is_some());
    assert!(configure(2560, 24, 85).unwrap().is_some());
    for (w, f, q) in [
        (639, 15, 55),
        (640, 4, 55),
        (640, 5, 39),
        (641, 15, 55),
        (2561, 15, 55),
        (1600, 25, 55),
        (1600, 15, 86),
    ] {
        assert!(
            configure(w, f, q).is_err(),
            "configureStream {w}/{f}/{q} accepted"
        );
    }

    // Encoding validates constructed values and emits compact JSON.
    let good_auth = ClientMessage::Auth(AuthMessage {
        protocol_version: 1,
        client_name: "Desktop".to_string(),
        password: None,
    });
    assert_eq!(
        encode_client_message(&good_auth).unwrap(),
        br#"{"type":"auth","protocolVersion":1,"clientName":"Desktop"}"#
    );
    let with_pw = ClientMessage::Auth(AuthMessage {
        protocol_version: 1,
        client_name: "Desktop".to_string(),
        password: Some("pw".to_string()),
    });
    assert_eq!(
        encode_client_message(&with_pw).unwrap(),
        br#"{"type":"auth","protocolVersion":1,"password":"pw","clientName":"Desktop"}"#
    );
    assert_eq!(
        encode_client_message(&ClientMessage::Auth(AuthMessage {
            protocol_version: 2,
            client_name: "x".to_string(),
            password: None,
        })),
        Err(ProtocolError::UnsupportedVersion(2))
    );
    assert!(encode_client_message(&ClientMessage::Auth(AuthMessage {
        protocol_version: 1,
        client_name: String::new(),
        password: None,
    }))
    .is_err());
    assert!(encode_client_message(&ClientMessage::Auth(AuthMessage {
        protocol_version: 1,
        client_name: "x".to_string(),
        password: Some("a".repeat(257)),
    }))
    .is_err());

    assert!(
        encode_client_message(&ClientMessage::ConfigureStream(StreamRequest {
            max_width: 641,
            max_fps: 15,
            quality: 55,
        }))
        .is_err()
    );
    assert!(
        encode_client_message(&ClientMessage::ConfigureStream(StreamRequest {
            max_width: 2560,
            max_fps: 24,
            quality: 85,
        }))
        .is_ok()
    );

    assert!(matches!(
        encode_client_message(&ClientMessage::Input(vec![])),
        Err(ProtocolError::InvalidInput(_))
    ));
    let too_many = vec![InputEvent::PointerMove { x: 0, y: 0 }; 65];
    assert!(matches!(
        encode_client_message(&ClientMessage::Input(too_many)),
        Err(ProtocolError::InvalidInput(_))
    ));
    assert!(matches!(
        encode_client_message(&ClientMessage::Input(vec![InputEvent::Wheel {
            x: 0,
            y: 0,
            delta_x: 1201,
            delta_y: 0,
        }])),
        Err(ProtocolError::InvalidInput(_))
    ));
    assert!(matches!(
        encode_client_message(&ClientMessage::Input(vec![InputEvent::Key {
            code: "bad_code".to_string(),
            action: KeyAction::Down,
        }])),
        Err(ProtocolError::InvalidInput(_))
    ));
    assert!(matches!(
        encode_client_message(&ClientMessage::Input(vec![InputEvent::Text {
            text: String::new(),
        }])),
        Err(ProtocolError::InvalidInput(_))
    ));
    let max_text = InputEvent::Text {
        text: "x".repeat(1024),
    };
    assert!(encode_client_message(&ClientMessage::Input(vec![max_text])).is_ok());
    let oversized_batch: Vec<InputEvent> = (0..64)
        .map(|_| InputEvent::Text {
            text: "x".repeat(100),
        })
        .collect();
    assert!(matches!(
        encode_client_message(&ClientMessage::Input(oversized_batch)),
        Err(ProtocolError::LengthExceedsCap {
            kind: 1,
            cap: 4096,
            ..
        })
    ));

    assert_eq!(
        encode_server_message(&ServerMessage::Hello(Hello {
            protocol_version: 1,
            host_name: "Strandis Host".to_string(),
            auth_mode: strandis_protocol::AuthMode::Password,
        }))
        .unwrap(),
        br#"{"type":"hello","protocolVersion":1,"hostName":"Strandis Host","authMode":"password"}"#
    );
    assert_eq!(
        encode_server_message(&ServerMessage::Hello(Hello {
            protocol_version: 2,
            host_name: "h".to_string(),
            auth_mode: strandis_protocol::AuthMode::Approval,
        })),
        Err(ProtocolError::UnsupportedVersion(2))
    );
    assert!(encode_server_message(&ServerMessage::Hello(Hello {
        protocol_version: 1,
        host_name: String::new(),
        auth_mode: strandis_protocol::AuthMode::Approval,
    }))
    .is_err());
    assert_eq!(
        encode_server_message(&ServerMessage::ApprovalPending).unwrap(),
        br#"{"type":"approvalPending"}"#
    );
    assert_eq!(
        encode_server_message(&ServerMessage::PermissionUpdate(Permissions {
            control: false
        }))
        .unwrap(),
        br#"{"type":"permissionUpdate","permissions":{"control":false}}"#
    );

    let good_ok = AuthOk {
        protocol_version: 1,
        session_id: 1,
        permissions: Permissions { control: true },
        stream: StreamRequest::default(),
    };
    assert!(encode_server_message(&ServerMessage::AuthOk(good_ok)).is_ok());
    assert!(encode_server_message(&ServerMessage::AuthOk(AuthOk {
        protocol_version: 2,
        session_id: 1,
        permissions: Permissions { control: true },
        stream: StreamRequest::default(),
    }))
    .is_err());
    assert!(encode_server_message(&ServerMessage::AuthOk(AuthOk {
        protocol_version: 1,
        session_id: 1,
        permissions: Permissions { control: true },
        stream: StreamRequest {
            max_width: 1600,
            max_fps: 15,
            quality: 86
        },
    }))
    .is_err());
}
