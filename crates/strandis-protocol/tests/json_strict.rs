use strandis_protocol::{
    parse_client_post_auth, parse_client_pre_auth, parse_server_post_auth, parse_server_pre_auth,
    ClientMessage, ProtocolError,
};

fn post(json: &str) -> Result<Option<ClientMessage>, ProtocolError> {
    parse_client_post_auth(json.as_bytes())
}

#[test]
fn top_level_must_be_one_json_object() {
    for bad in ["[]", "\"str\"", "null", "true", "false", "1", "-2"] {
        assert!(post(bad).is_err(), "accepted non-object {bad}");
    }
    assert!(post("   ").is_err());
    assert!(parse_client_post_auth(b"").is_err());
    assert_eq!(parse_client_post_auth(b""), Err(ProtocolError::ZeroLength));

    // Insignificant RFC 8259 whitespace is accepted around the object.
    assert!(post(" \t\r\n{\"type\":\"bye\"}\t\n ").unwrap().is_some());
    // Trailing data is rejected.
    assert!(post(r#"{"type":"bye"} {}"#).is_err());
    assert!(post(r#"{"type":"bye"}x"#).is_err());
    assert!(post(r#"{"type":"bye"}{"type":"bye"}"#).is_err());
    // BOM is not allowed.
    let mut bom = vec![0xEF, 0xBB, 0xBF];
    bom.extend_from_slice(br#"{"type":"bye"}"#);
    assert!(parse_client_post_auth(&bom).is_err());
    // Invalid UTF-8 anywhere is rejected.
    let invalid = b"{\"type\":\"bye\",\"x\":\"\xFF\"}";
    assert!(parse_client_post_auth(invalid).is_err());
    assert!(parse_server_post_auth(invalid).is_err());
}

#[test]
fn duplicate_members_and_trailing_commas_are_rejected() {
    assert!(post(r#"{"type":"ping","type":"bye","id":1,"clientTimeMs":2}"#).is_err());
    assert!(post(r#"{"type":"bye","x":1,"x":2}"#).is_err());
    assert!(post(
        r#"{"type":"input","events":[{"event":"pointerMove","event":"pointerMove","x":1,"y":2}]}"#
    )
    .is_err());
    assert!(post(r#"{"type":"bye","nested":{"a":1,"a":2}}"#).is_err());
    assert!(post(r#"{"type":"bye",}"#).is_err());
    assert!(post(r#"{,"type":"bye"}"#).is_err());
    assert!(post(r#"{"type":"bye","events":[1,]}"#).is_err());
    assert!(post(r#"{type:"bye"}"#).is_err());
    assert!(post(r#"{'type':'bye'}"#).is_err());
}

#[test]
fn numbers_strictly_plain_integers() {
    for bad in [
        r#"{"type":"ping","id":1.0,"clientTimeMs":2}"#,
        r#"{"type":"ping","id":1e2,"clientTimeMs":2}"#,
        r#"{"type":"ping","id":1E2,"clientTimeMs":2}"#,
        r#"{"type":"ping","id":1.5,"clientTimeMs":2}"#,
        r#"{"type":"ping","id":-0,"clientTimeMs":2}"#,
        r#"{"type":"ping","id":01,"clientTimeMs":2}"#,
        r#"{"type":"ping","id":+1,"clientTimeMs":2}"#,
        r#"{"type":"ping","id":.5,"clientTimeMs":2}"#,
        r#"{"type":"ping","id":NaN,"clientTimeMs":2}"#,
        r#"{"type":"ping","id":Infinity,"clientTimeMs":2}"#,
        r#"{"type":"ping","id":-Infinity,"clientTimeMs":2}"#,
        r#"{"type":"ping","id":12345678901234567890123456789012345678901,"clientTimeMs":2}"#,
        r#"{"type":"ping","id":1,"clientTimeMs":18446744073709551615.0}"#,
        r#"{"type":"bye","unknown":1.25}"#,
        r#"{"type":"bye","unknown":-0}"#,
    ] {
        assert!(post(bad).is_err(), "accepted float/odd number: {bad}");
    }
}

#[test]
fn strings_escapes_and_control_characters() {
    assert!(post(r#"{"type":"bye","x":"\ud83d\ude00"}"#).is_ok());
    assert!(post(r#"{"type":"bye","x":"\u0000"}"#).is_ok());
    assert!(post(r#"{"type":"bye","x":"\"\\\/\b\f\n\r\t"}"#).is_ok());
    assert!(post(r#"{"type":"bye","x":"a\/b"}"#).is_ok());
    for bad in [
        r#"{"type":"bye","x":"\ud83d"}"#,
        r#"{"type":"bye","x":"\ude00"}"#,
        r#"{"type":"bye","x":"\ud83d\u0041"}"#,
        r#"{"type":"bye","x":"\ud83dX"}"#,
        r#"{"type":"bye","x":"\x41"}"#,
        r#"{"type":"bye","x":"\u12"}"#,
        r#"{"type":"bye","x":"\u12G4"}"#,
    ] {
        assert!(post(bad).is_err(), "accepted bad escape: {bad}");
    }
    let raw_control = b"{\"type\":\"bye\",\"x\":\"a\x01b\"}";
    assert!(parse_client_post_auth(raw_control).is_err());
    let raw_newline = b"{\"type\":\"bye\",\"x\":\"a\nb\"}";
    assert!(parse_client_post_auth(raw_newline).is_err());
    let raw_tab = b"{\"type\":\"bye\",\"x\":\"a\tb\"}";
    assert!(parse_client_post_auth(raw_tab).is_err());
    assert!(post("{\"type\":\"bye\"} // comment").is_err());
    assert!(post("/* c */ {\"type\":\"bye\"}").is_err());
    assert!(post(r#"{"type":"bye","x":"unterminated}"#).is_err());
}

#[test]
fn nesting_depth_is_bounded() {
    let mut deep = String::from(r#"{"type":"bye","x":"#);
    deep.push_str(&"[".repeat(40));
    deep.push_str(&"]".repeat(40));
    deep.push('}');
    assert!(post(&deep).is_err());
    let shallow = r#"{"type":"bye","x":[[[1,2],{"a":true}]]}"#;
    assert!(post(shallow).is_ok());
    assert!(post(r#"{"type":"bye","x":1,"y":true,"z":null,"w":{}}"#).is_ok());
}

#[test]
fn unknown_fields_are_ignored_and_nulls_only_for_optional_fields() {
    assert!(
        post(r#"{"type":"ping","id":1,"clientTimeMs":2,"extra":{"a":[1,true,null,"s"]}}"#)
            .unwrap()
            .is_some()
    );
    assert!(post(r#"{"type":"bye","extra":1}"#).unwrap().is_some());
    assert!(parse_client_pre_auth(
        br#"{"type":"auth","protocolVersion":1,"clientName":"x","password":null,"extra":[1]}"#
    )
    .is_ok());
    assert!(parse_client_pre_auth(
        br#"{"type":"auth","protocolVersion":1,"clientName":"x","extra":1.5}"#
    )
    .is_err());
    assert!(parse_server_pre_auth(
        br#"{"type":"authErr","code":"busy","message":null,"retryAfterMs":null}"#
    )
    .is_ok());
    assert!(parse_server_post_auth(
        br#"{"type":"permissionUpdate","permissions":{"control":true,"future":null}}"#
    )
    .is_ok());

    // Required fields must not be null or missing.
    assert!(post(r#"{"type":"bye"}"#).unwrap().is_some());
    assert!(post(r#"{"type":"ping","id":1,"clientTimeMs":null}"#).is_err());
    assert!(
        post(r#"{"type":"configureStream","maxWidth":null,"maxFps":15,"quality":55}"#).is_err()
    );
    assert!(parse_server_post_auth(br#"{"type":"pong","id":1}"#).is_err());
    assert!(parse_server_pre_auth(
        br#"{"type":"hello","protocolVersion":null,"hostName":"h","authMode":"password"}"#
    )
    .is_err());
}

#[test]
fn input_text_byte_limit_and_unicode_scalar_rules() {
    let text_event = |content: &str| {
        format!(r#"{{"type":"input","events":[{{"event":"text","text":"{content}"}}]}}"#)
    };
    // 256 four-byte emoji = 1024 UTF-8 bytes; 257 exceed the byte cap.
    assert!(post(&text_event(&"😀".repeat(256))).unwrap().is_some());
    assert!(post(&text_event(&"😀".repeat(257))).is_err());
    // clientName is counted in Unicode scalar values, not bytes.
    let name = "é".repeat(64);
    let auth = format!(r#"{{"type":"auth","protocolVersion":1,"clientName":"{name}"}}"#);
    assert!(parse_client_pre_auth(auth.as_bytes()).is_ok());
    let too_long_name = "é".repeat(65);
    let bad = format!(r#"{{"type":"auth","protocolVersion":1,"clientName":"{too_long_name}"}}"#);
    assert!(parse_client_pre_auth(bad.as_bytes()).is_err());
    // Astral-plane scalar counts as one code point.
    let astral = "😀".repeat(64);
    let auth = format!(r#"{{"type":"auth","protocolVersion":1,"clientName":"{astral}"}}"#);
    assert!(parse_client_pre_auth(auth.as_bytes()).is_ok());
}

#[test]
fn structurally_invalid_json_never_panics() {
    let cases: [&[u8]; 12] = [
        b"{",
        b"}",
        b"{\"type\":}",
        b"{\"type\" \"bye\"}",
        b"{\"type\":\"bye\"",
        b"{\"type\":\"bye\",}",
        b"{\"type\":\"input\",\"events\":[",
        b"{\"type\":\"input\",\"events\":[{}]}",
        b"[\"type\"]",
        b"{\"type\":\"bye\",\"x\":tru}",
        b"{\"type\":\"bye\",\"x\":nul}",
        b"{\"type\":\"bye\",\"x\":\"a\\uD800\"}",
    ];
    for case in cases {
        assert!(
            parse_client_post_auth(case).is_err(),
            "accepted {:?}",
            String::from_utf8_lossy(case)
        );
        assert!(parse_server_post_auth(case).is_err());
    }
}
