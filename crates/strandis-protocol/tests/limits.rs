mod common;

use strandis_protocol::{
    parse_client_post_auth, parse_client_pre_auth, parse_server_post_auth, parse_server_pre_auth,
    ClientMessage, ClientMessage::Input, InputEvent, ProtocolError, ServerMessage,
};

fn padded(prefix: &str, suffix: &str, target: usize) -> Vec<u8> {
    let base = format!("{prefix}{suffix}");
    assert!(
        base.len() <= target,
        "target {target} below base {}",
        base.len()
    );
    let fill = target - base.len();
    format!("{prefix}{}{suffix}", "a".repeat(fill)).into_bytes()
}

fn parse_client(json: &str) -> Result<Option<ClientMessage>, ProtocolError> {
    parse_client_post_auth(json.as_bytes())
}

fn parse_server_post(json: &str) -> Result<Option<ServerMessage>, ProtocolError> {
    parse_server_post_auth(json.as_bytes())
}

fn expect_server_post_err(json: &str) {
    assert!(
        parse_server_post(json).is_err(),
        "expected error for {json}"
    );
}

#[test]
fn payload_caps_are_enforced() {
    let auth_prefix = r#"{"type":"auth","protocolVersion":1,"clientName":"x","pad":""#;
    let auth_suffix = r#""}"#;
    let auth_exact = padded(auth_prefix, auth_suffix, 4096);
    assert!(parse_client_pre_auth(&auth_exact).is_ok());
    let auth_over = padded(auth_prefix, auth_suffix, 4097);
    assert_eq!(
        parse_client_pre_auth(&auth_over),
        Err(ProtocolError::LengthExceedsCap {
            kind: 1,
            length: 4097,
            cap: 4096
        })
    );
    assert_eq!(parse_client_pre_auth(&[]), Err(ProtocolError::ZeroLength));
    let byte_over = vec![b' '; 4097];
    assert!(parse_client_pre_auth(&byte_over).is_err());

    let ping_prefix = r#"{"type":"ping","id":1,"clientTimeMs":2,"pad":""#;
    let ping_suffix = r#""}"#;
    assert!(
        parse_client(&String::from_utf8(padded(ping_prefix, ping_suffix, 4097)).unwrap()).is_ok()
    );
    let exact_post = padded(ping_prefix, ping_suffix, 65536);
    assert!(parse_client_post_auth(&exact_post).unwrap().is_some());
    let over_post = padded(ping_prefix, ping_suffix, 65537);
    assert_eq!(
        parse_client_post_auth(&over_post),
        Err(ProtocolError::LengthExceedsCap {
            kind: 1,
            length: 65537,
            cap: 65536
        })
    );
    assert_eq!(parse_client_post_auth(&[]), Err(ProtocolError::ZeroLength));

    let hello_prefix =
        r#"{"type":"hello","protocolVersion":1,"hostName":"h","authMode":"password","pad":""#;
    let hello_suffix = r#""}"#;
    let exact_hello = padded(hello_prefix, hello_suffix, 4096);
    assert!(parse_server_pre_auth(&exact_hello).is_ok());
    let over_hello = padded(hello_prefix, hello_suffix, 4097);
    assert_eq!(
        parse_server_pre_auth(&over_hello),
        Err(ProtocolError::LengthExceedsCap {
            kind: 1,
            length: 4097,
            cap: 4096
        })
    );
    let post_prefix = r#"{"type":"pong","id":1,"clientTimeMs":2,"pad":""#;
    let post_suffix = r#""}"#;
    assert!(
        parse_server_post_auth(&padded(post_prefix, post_suffix, 65536))
            .unwrap()
            .is_some()
    );
    assert!(parse_server_post_auth(&padded(post_prefix, post_suffix, 65537)).is_err());
}

#[test]
fn input_payload_and_batch_limits() {
    let prefix = r#"{"type":"input","events":[{"event":"pointerMove","x":1,"y":2}],"pad":""#;
    let suffix = r#""}"#;
    let exact = padded(prefix, suffix, 4096);
    assert!(parse_client_post_auth(&exact).unwrap().is_some());
    let over = padded(prefix, suffix, 4097);
    assert_eq!(
        parse_client_post_auth(&over),
        Err(ProtocolError::LengthExceedsCap {
            kind: 1,
            length: 4097,
            cap: 4096
        })
    );

    let batch = |count: usize| {
        let events: Vec<String> = (0..count)
            .map(|_| r#"{"event":"pointerMove","x":1,"y":2}"#.to_string())
            .collect();
        format!(r#"{{"type":"input","events":[{}]}}"#, events.join(","))
    };
    let ok64 = parse_client(&batch(64)).unwrap().unwrap();
    match ok64 {
        ClientMessage::Input(events) => assert_eq!(events.len(), 64),
        other => panic!("unexpected {other:?}"),
    }
    assert!(matches!(
        parse_client(&batch(65)),
        Err(ProtocolError::InvalidInput(_))
    ));
    assert!(matches!(
        parse_client(&batch(0)),
        Err(ProtocolError::InvalidInput(_))
    ));
    assert!(parse_client(r#"{"type":"input","events":null}"#).is_err());
    assert!(parse_client(r#"{"type":"input","events":{}}"#).is_err());
    assert!(parse_client(r#"{"type":"input"}"#).is_err());
}

#[test]
fn input_event_validation_and_unknown_tags() {
    let input = |events: &str| parse_client(&format!(r#"{{"type":"input","events":[{events}]}}"#));
    let err = |events: &str| {
        assert!(input(events).is_err(), "expected rejection for {events}");
    };

    assert!(input(r#"{"event":"pointerMove","x":0,"y":65535}"#).is_ok());
    assert!(
        input(r#"{"event":"pointerButton","x":1,"y":2,"button":"middle","pressed":false}"#).is_ok()
    );
    assert!(input(r#"{"event":"wheel","x":1,"y":2,"deltaX":-1200,"deltaY":1200}"#).is_ok());
    assert!(input(r#"{"event":"key","code":"KeyA","action":"up"}"#).is_ok());
    assert!(input(r#"{"event":"text","text":"a"}"#).is_ok());

    err(r#"{"event":"pointerMove","x":65536,"y":0}"#);
    err(r#"{"event":"pointerMove","x":-1,"y":0}"#);
    err(r#"{"event":"pointerMove","x":1.0,"y":0}"#);
    err(r#"{"event":"pointerMove","x":"1","y":0}"#);
    err(r#"{"event":"pointerMove","x":1}"#);
    err(r#"{"event":"pointerButton","x":1,"y":2,"button":"left"}"#);
    err(r#"{"event":"pointerButton","x":1,"y":2,"button":"left","pressed":1}"#);
    err(r#"{"event":"pointerButton","x":1,"y":2,"button":"left","pressed":null}"#);
    err(r#"{"event":"pointerButton","x":1,"y":2,"button":"Left","pressed":true}"#);
    err(r#"{"event":"pointerButton","x":1,"y":2,"button":"back","pressed":true}"#);
    err(r#"{"event":"wheel","x":1,"y":2,"deltaX":1201,"deltaY":0}"#);
    err(r#"{"event":"wheel","x":1,"y":2,"deltaX":0,"deltaY":-1201}"#);
    err(r#"{"event":"wheel","x":1,"y":2,"deltaX":120.5,"deltaY":0}"#);
    err(r#"{"event":"key","code":"","action":"down"}"#);
    err(r#"{"event":"key","code":"Key_A","action":"down"}"#);
    let long_code = "A".repeat(33);
    err(&format!(
        r#"{{"event":"key","code":"{long_code}","action":"down"}}"#
    ));
    err(r#"{"event":"key","code":"KeyA","action":"press"}"#);
    err(r#"{"event":"key","code":"KeyA"}"#);
    err(r#"{"event":"text","text":""}"#);
    let long_text = "x".repeat(1025);
    err(&format!(r#"{{"event":"text","text":"{long_text}"}}"#));
    err(r#"{"event":"text","text":null}"#);
    err(r#"{"x":1,"y":2}"#);
    err(r#"{"event":5,"x":1,"y":2}"#);
    err("null");
    err("[]");
    err(r#"42"#);
    err(r#"{"event":"pointerMove","x":1,"y":2},{"event":"pointerMove","x":99999,"y":2}"#);
    assert!(input(
        r#"{"event":"pointerMove","x":1,"y":2},{"event":"futureEvent","x":99999,"bad":[true]}"#
    )
    .is_ok());
    let filtered = input(r#"{"event":"futureEvent","x":1},{"event":"pointerMove","x":3,"y":4}"#)
        .unwrap()
        .unwrap();
    let ClientMessage::Input(events) = filtered else {
        panic!("expected input");
    };
    assert_eq!(events, vec![InputEvent::PointerMove { x: 3, y: 4 }]);
    let all_unknown = input(r#"{"event":"futureEvent"}"#).unwrap().unwrap();
    assert_eq!(all_unknown, Input(vec![]));
}

#[test]
fn protocol_version_rules() {
    let version_err = |version: &str| {
        parse_client_pre_auth(
            format!(r#"{{"type":"auth","protocolVersion":{version},"clientName":"x"}}"#).as_bytes(),
        )
    };
    assert_eq!(version_err("2"), Err(ProtocolError::UnsupportedVersion(2)));
    assert_eq!(version_err("0"), Err(ProtocolError::UnsupportedVersion(0)));
    assert_eq!(
        version_err("-1"),
        Err(ProtocolError::UnsupportedVersion(-1))
    );
    assert_eq!(
        version_err("18446744073709551615"),
        Err(ProtocolError::UnsupportedVersion(i64::MAX))
    );
    assert!(matches!(
        version_err("1.0"),
        Err(ProtocolError::MalformedJson(_))
    ));
    assert!(matches!(
        version_err("\"1\""),
        Err(ProtocolError::MalformedMessage(_))
    ));
    assert!(matches!(
        version_err("null"),
        Err(ProtocolError::MalformedMessage(_))
    ));
    assert!(matches!(
        parse_client_pre_auth(br#"{"type":"auth","clientName":"x"}"#),
        Err(ProtocolError::MalformedMessage(_))
    ));
    assert!(
        parse_client_pre_auth(br#"{"type":"auth","protocolVersion":1,"clientName":"x"}"#).is_ok()
    );

    let hello_version = |version: &str| {
        parse_server_pre_auth(
            format!(r#"{{"type":"hello","protocolVersion":{version},"hostName":"h","authMode":"password"}}"#).as_bytes(),
        )
    };
    assert_eq!(
        hello_version("2"),
        Err(ProtocolError::UnsupportedVersion(2))
    );
    assert!(matches!(
        hello_version("\"1\""),
        Err(ProtocolError::MalformedMessage(_))
    ));
    assert!(matches!(
        hello_version("1.0"),
        Err(ProtocolError::MalformedJson(_))
    ));

    let auth_ok_version = |version: &str| {
        parse_server_pre_auth(
            format!(r#"{{"type":"authOk","protocolVersion":{version},"sessionId":1,"permissions":{{"control":true}},"stream":{{"maxWidth":1600,"maxFps":15,"quality":55}}}}"#).as_bytes(),
        )
    };
    assert_eq!(
        auth_ok_version("2"),
        Err(ProtocolError::UnsupportedVersion(2))
    );
    assert!(auth_ok_version("1").is_ok());
}

#[test]
fn server_field_ranges_and_null_required_fields() {
    let hello = |json: &str| parse_server_pre_auth(json.as_bytes());
    assert!(
        hello(r#"{"type":"hello","protocolVersion":1,"hostName":"","authMode":"password"}"#)
            .is_err()
    );
    assert!(hello(&format!(
        r#"{{"type":"hello","protocolVersion":1,"hostName":"{}","authMode":"password"}}"#,
        "h".repeat(64)
    ))
    .is_ok());
    assert!(hello(&format!(
        r#"{{"type":"hello","protocolVersion":1,"hostName":"{}","authMode":"password"}}"#,
        "h".repeat(65)
    ))
    .is_err());
    assert!(hello(&format!(
        r#"{{"type":"hello","protocolVersion":1,"hostName":"{}","authMode":"approval"}}"#,
        "😀".repeat(64)
    ))
    .is_ok());
    assert!(
        hello(r#"{"type":"hello","protocolVersion":1,"hostName":"h","authMode":"none"}"#).is_err()
    );
    assert!(
        hello(r#"{"type":"hello","protocolVersion":1,"hostName":null,"authMode":"password"}"#)
            .is_err()
    );

    let stream_state = |requested: &str, effective: &str, extra: &str| {
        parse_server_post_auth(
            format!(r#"{{"type":"streamState","state":"running","requested":{requested},"effective":{effective}{extra}}}"#).as_bytes(),
        )
    };
    let req = |max_width: i64, max_fps: i64, quality: i64| {
        format!(r#"{{"maxWidth":{max_width},"maxFps":{max_fps},"quality":{quality}}}"#)
    };
    let eff = |w: i64, h: i64, fps: i64, q: i64| {
        format!(r#"{{"width":{w},"height":{h},"fps":{fps},"quality":{q}}}"#)
    };
    let ok_eff = eff(1600, 900, 15, 55);
    assert!(stream_state(&req(640, 5, 40), &eff(2, 2, 5, 40), "").is_ok());
    assert!(stream_state(&req(2560, 24, 85), &eff(2560, 8192, 24, 85), "").is_ok());
    for (w, f, q) in [
        (639, 15, 55),
        (641, 15, 55),
        (2561, 15, 55),
        (1600, 4, 55),
        (1600, 25, 55),
        (1600, 15, 39),
        (1600, 15, 86),
    ] {
        assert!(
            stream_state(&req(w, f, q), &ok_eff, "").is_err(),
            "requested {w}/{f}/{q} accepted"
        );
    }
    for (w, h, fps, q) in [
        (0, 900, 15, 55),
        (1, 900, 15, 55),
        (3, 900, 15, 55),
        (2561, 900, 15, 55),
        (1600, 0, 15, 55),
        (1600, 1, 15, 55),
        (1600, 3, 15, 55),
        (1600, 8193, 15, 55),
        (1600, 900, 4, 55),
        (1600, 900, 25, 55),
        (1600, 900, 15, 39),
        (1600, 900, 15, 86),
    ] {
        assert!(
            stream_state(&req(1600, 15, 55), &eff(w, h, fps, q), "").is_err(),
            "effective {w}/{h}/{fps}/{q} accepted"
        );
    }
    assert!(stream_state(
        &req(1600, 15, 55),
        &ok_eff,
        &format!(r#","reason":"{}""#, "r".repeat(128))
    )
    .is_ok());
    assert!(stream_state(
        &req(1600, 15, 55),
        &ok_eff,
        &format!(r#","reason":"{}""#, "r".repeat(129))
    )
    .is_err());
    assert!(stream_state(&req(1600, 15, 55), &ok_eff, r#","reason":null"#).is_ok());
    assert!(parse_server_post(r#"{"type":"streamState","state":"idle","requested":{"maxWidth":1600,"maxFps":15,"quality":55},"effective":{"width":1600,"height":900,"fps":15,"quality":55}}"#).is_err());

    assert!(
        parse_server_post(r#"{"type":"permissionUpdate","permissions":{"control":false}}"#).is_ok()
    );
    expect_server_post_err(r#"{"type":"permissionUpdate","permissions":{}}"#);
    expect_server_post_err(r#"{"type":"permissionUpdate","permissions":{"control":1}}"#);
    expect_server_post_err(r#"{"type":"permissionUpdate","permissions":null}"#);
    expect_server_post_err(r#"{"type":"permissionUpdate"}"#);

    assert!(
        parse_server_post(r#"{"type":"error","code":"permissionDenied","message":null}"#).is_ok()
    );
    expect_server_post_err(r#"{"type":"error","code":"approvalDenied"}"#);
    expect_server_post_err(r#"{"type":"error","code":5}"#);
    expect_server_post_err(&format!(
        r#"{{"type":"error","code":"internalError","message":"{}"}}"#,
        "x".repeat(257)
    ));
    assert!(parse_server_post(&format!(
        r#"{{"type":"error","code":"internalError","message":"{}"}}"#,
        "x".repeat(256)
    ))
    .is_ok());
}
