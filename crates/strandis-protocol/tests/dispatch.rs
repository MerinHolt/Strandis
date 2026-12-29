use strandis_protocol::{
    parse_client_post_auth, parse_client_pre_auth, parse_server_post_auth, parse_server_pre_auth,
    ClientMessage, ProtocolError, ServerMessage,
};

const VALID_AUTH_OK: &str = r#"{"type":"authOk","protocolVersion":1,"sessionId":1,"permissions":{"control":true},"stream":{"maxWidth":1600,"maxFps":15,"quality":55}}"#;
const VALID_STREAM_STATE: &str = r#"{"type":"streamState","state":"running","requested":{"maxWidth":1600,"maxFps":15,"quality":55},"effective":{"width":1600,"height":900,"fps":15,"quality":55}}"#;

fn parse_client(json: &str) -> Result<Option<ClientMessage>, ProtocolError> {
    parse_client_post_auth(json.as_bytes())
}

fn parse_server_post(json: &str) -> Result<Option<ServerMessage>, ProtocolError> {
    parse_server_post_auth(json.as_bytes())
}

#[test]
fn phase_and_direction_dispatch_is_strict() {
    let pre_client_cases = [
        r#"{"type":"ping","id":1,"clientTimeMs":2}"#,
        r#"{"type":"bye"}"#,
        r#"{"type":"streamStats","framesReceived":0,"framesDropped":0,"bytesReceived":0,"decodeMsAvg":0,"rttMs":0}"#,
        r#"{"type":"configureStream","maxWidth":1600,"maxFps":15,"quality":55}"#,
        r#"{"type":"input","events":[{"event":"text","text":"x"}]}"#,
        r#"{"type":"hello","protocolVersion":1,"hostName":"h","authMode":"password"}"#,
        VALID_AUTH_OK,
        VALID_STREAM_STATE,
        r#"{"type":"permissionUpdate","permissions":{"control":true}}"#,
        r#"{"type":"pong","id":1,"clientTimeMs":2}"#,
        r#"{"type":"error","code":"protocolError"}"#,
        r#"{"type":"approvalPending"}"#,
        r#"{"type":"authErr","code":"busy"}"#,
    ];
    for case in pre_client_cases {
        assert!(
            parse_client_pre_auth(case.as_bytes()).is_err(),
            "pre-auth client accepted {case}"
        );
    }
    assert_eq!(
        parse_client_pre_auth(br#"{"type":"futureThing"}"#),
        Err(ProtocolError::UnknownPreAuthType("futureThing".to_string()))
    );
    assert!(matches!(
        parse_client_pre_auth(br#"{"type":"auth"}"#),
        Err(ProtocolError::MalformedMessage(_))
    ));
    assert!(matches!(
        parse_client_pre_auth(br#"{"protocolVersion":1}"#),
        Err(ProtocolError::MalformedMessage(_))
    ));

    // Post-auth client: auth and server messages are errors.
    assert!(parse_client(r#"{"type":"auth","protocolVersion":1,"clientName":"x"}"#).is_err());
    let server_messages = [
        r#"{"type":"hello","protocolVersion":1,"hostName":"h","authMode":"password"}"#,
        r#"{"type":"approvalPending"}"#,
        r#"{"type":"authErr","code":"busy"}"#,
        VALID_AUTH_OK,
        VALID_STREAM_STATE,
        r#"{"type":"permissionUpdate","permissions":{"control":true}}"#,
        r#"{"type":"pong","id":1,"clientTimeMs":2}"#,
        r#"{"type":"error","code":"protocolError"}"#,
    ];
    for case in server_messages {
        assert!(
            parse_client(case).is_err(),
            "post-auth client accepted {case}"
        );
    }
    assert_eq!(
        parse_client(r#"{"type":"futureType","payload":[1,2,3]}"#),
        Ok(None)
    );
    assert!(parse_client(r#"{"type":"futureType","payload":1.5}"#).is_err());
    assert!(parse_client(r#"{"type":"futureType"}"#).is_ok());
    assert!(parse_client(r#"{"type":7}"#).is_err());

    // Pre-auth server: only hello/approvalPending/authErr/authOk.
    for case in [
        "{}",
        r#"{"type":"auth","protocolVersion":1,"clientName":"x"}"#,
        r#"{"type":"ping","id":1,"clientTimeMs":2}"#,
        r#"{"type":"bye"}"#,
        VALID_STREAM_STATE,
        r#"{"type":"permissionUpdate","permissions":{"control":true}}"#,
        r#"{"type":"pong","id":1,"clientTimeMs":2}"#,
        r#"{"type":"error","code":"protocolError"}"#,
        r#"{"type":"configureStream","maxWidth":1600,"maxFps":15,"quality":55}"#,
    ] {
        assert!(
            parse_server_pre_auth(case.as_bytes()).is_err(),
            "pre-auth server accepted {case}"
        );
    }
    assert_eq!(
        parse_server_pre_auth(br#"{"type":"futureThing"}"#),
        Err(ProtocolError::UnknownPreAuthType("futureThing".to_string()))
    );
    assert!(parse_server_pre_auth(
        br#"{"type":"hello","protocolVersion":1,"hostName":"h","authMode":"password"}"#
    )
    .is_ok());
    assert!(parse_server_pre_auth(br#"{"type":"approvalPending"}"#).is_ok());
    assert!(parse_server_pre_auth(br#"{"type":"authErr","code":"busy"}"#).is_ok());
    assert!(parse_server_pre_auth(VALID_AUTH_OK.as_bytes()).is_ok());

    // Post-auth server: pre-auth server messages and client messages are errors.
    for case in [
        r#"{"type":"hello","protocolVersion":1,"hostName":"h","authMode":"password"}"#,
        r#"{"type":"approvalPending"}"#,
        r#"{"type":"authErr","code":"busy"}"#,
        VALID_AUTH_OK,
        r#"{"type":"auth","protocolVersion":1,"clientName":"x"}"#,
        r#"{"type":"configureStream","maxWidth":1600,"maxFps":15,"quality":55}"#,
        r#"{"type":"ping","id":1,"clientTimeMs":2}"#,
        r#"{"type":"bye"}"#,
        r#"{"type":"input","events":[{"event":"text","text":"x"}]}"#,
        r#"{"type":"streamStats","framesReceived":0,"framesDropped":0,"bytesReceived":0,"decodeMsAvg":0,"rttMs":0}"#,
    ] {
        assert!(
            parse_server_post(case).is_err(),
            "post-auth server accepted {case}"
        );
    }
    assert_eq!(
        parse_server_post(r#"{"type":"futureType","anything":[true,null]}"#),
        Ok(None)
    );
    assert!(parse_server_post(VALID_STREAM_STATE).unwrap().is_some());
    assert!(
        parse_server_post(r#"{"type":"permissionUpdate","permissions":{"control":false}}"#)
            .unwrap()
            .is_some()
    );
    assert!(
        parse_server_post(r#"{"type":"pong","id":1,"clientTimeMs":2}"#)
            .unwrap()
            .is_some()
    );
    assert!(
        parse_server_post(r#"{"type":"error","code":"permissionDenied"}"#)
            .unwrap()
            .is_some()
    );
}

#[test]
fn auth_err_rules_are_enforced_on_parse() {
    let auth_err = |extra: &str| {
        parse_server_pre_auth(format!(r#"{{"type":"authErr","code":"locked"{extra}}}"#).as_bytes())
    };
    assert!(auth_err("").is_err());
    assert!(auth_err(r#","retryAfterMs":null"#).is_err());
    assert!(auth_err(r#","retryAfterMs":0"#).is_err());
    assert!(auth_err(r#","retryAfterMs":30001"#).is_err());
    assert!(auth_err(r#","retryAfterMs":1.5"#).is_err());
    assert!(auth_err(r#","retryAfterMs":1"#).is_ok());
    assert!(auth_err(r#","retryAfterMs":30000"#).is_ok());
    let busy = |extra: &str| {
        parse_server_pre_auth(format!(r#"{{"type":"authErr","code":"busy"{extra}}}"#).as_bytes())
    };
    assert!(busy("").is_ok());
    assert!(busy(r#","retryAfterMs":null"#).is_ok());
    assert!(busy(r#","retryAfterMs":1"#).is_err());
    assert!(busy(r#","retryAfterMs":0"#).is_err());
    assert!(busy(r#","message":"""#).is_ok());
    assert!(busy(&format!(r#","message":"{}""#, "m".repeat(256))).is_ok());
    assert!(busy(&format!(r#","message":"{}""#, "m".repeat(257))).is_err());
    assert!(busy(r#","message":null"#).is_ok());
    assert!(parse_server_pre_auth(br#"{"type":"authErr","code":"unknown"}"#).is_err());
    assert!(parse_server_pre_auth(br#"{"type":"authErr"}"#).is_err());
    assert!(parse_server_pre_auth(
        br#"{"type":"authErr","code":"locked","retryAfterMs":16000,"message":"wait"}"#
    )
    .is_ok());
}
