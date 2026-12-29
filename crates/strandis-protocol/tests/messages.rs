mod common;

use common::{array, fixture, text};
use serde_json::Value;
use strandis_protocol::{
    encode_client_message, encode_server_message, parse_client_post_auth, parse_client_pre_auth,
    parse_server_post_auth, parse_server_pre_auth, AuthErrCode, ClientMessage, ErrorCode,
    InputEvent, KeyAction, PointerButton, ServerMessage, StreamStateKind,
};

fn strip_nulls(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut out = serde_json::Map::new();
            for (key, item) in map {
                if item.is_null() {
                    continue;
                }
                out.insert(key.clone(), strip_nulls(item));
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(strip_nulls).collect()),
        other => other.clone(),
    }
}

fn message_type(message: &Value) -> &str {
    text(message, "type")
}

fn encode_and_check(parsed: &ParsedMessage, expected: &Value, name: &str) {
    let encoded = match parsed {
        ParsedMessage::Client(message) => {
            encode_client_message(message).unwrap_or_else(|e| panic!("{name}: {e}"))
        }
        ParsedMessage::Server(message) => {
            encode_server_message(message).unwrap_or_else(|e| panic!("{name}: {e}"))
        }
    };
    let encoded_value: Value = serde_json::from_slice(&encoded)
        .unwrap_or_else(|e| panic!("{name}: encoded payload is not JSON: {e}"));
    assert_eq!(
        strip_nulls(&encoded_value),
        strip_nulls(expected),
        "{name}: re-encoded JSON differs semantically"
    );
}

enum ParsedMessage {
    Client(ClientMessage),
    Server(ServerMessage),
}

fn parse_entry(direction: &str, message: &Value) -> ParsedMessage {
    let kind = message_type(message);
    let bytes = serde_json::to_vec(message).unwrap();
    match direction {
        "client->server" => {
            if kind == "auth" {
                ParsedMessage::Client(parse_client_pre_auth(&bytes).unwrap())
            } else {
                let parsed = parse_client_post_auth(&bytes)
                    .unwrap()
                    .expect("known client message must parse");
                ParsedMessage::Client(parsed)
            }
        }
        "server->client" => {
            if matches!(kind, "hello" | "approvalPending" | "authErr" | "authOk") {
                ParsedMessage::Server(parse_server_pre_auth(&bytes).unwrap())
            } else {
                let parsed = parse_server_post_auth(&bytes)
                    .unwrap()
                    .expect("known server message must parse");
                ParsedMessage::Server(parsed)
            }
        }
        other => panic!("unexpected direction {other}"),
    }
}

#[test]
fn golden_messages_parse_and_reencode_in_their_phase() {
    let fixture_value = fixture("messages.json");
    let messages = array(&fixture_value, "messages");
    assert_eq!(messages.len(), 44);

    let mut names = Vec::new();
    for entry in messages {
        let name = text(entry, "name");
        let direction = text(entry, "direction");
        let phase = text(entry, "phase");
        let message = &entry["message"];
        names.push(name.to_string());
        assert!(
            phase == "pre-auth" || phase == "post-auth",
            "{name}: bad phase {phase}"
        );

        let parsed = parse_entry(direction, message);
        match &parsed {
            ParsedMessage::Client(client) => match client {
                ClientMessage::Auth(auth) => {
                    assert_eq!(phase, "pre-auth", "{name}");
                    assert_eq!(auth.protocol_version, 1);
                    assert!((1..=64).contains(&auth.client_name.chars().count()));
                }
                ClientMessage::ConfigureStream(_) => assert_eq!(phase, "post-auth", "{name}"),
                ClientMessage::StreamStats(_) => assert_eq!(phase, "post-auth", "{name}"),
                ClientMessage::Input(_) => assert_eq!(phase, "post-auth", "{name}"),
                ClientMessage::Ping { .. } => assert_eq!(phase, "post-auth", "{name}"),
                ClientMessage::Bye => assert_eq!(phase, "post-auth", "{name}"),
            },
            ParsedMessage::Server(server) => match server {
                ServerMessage::Hello(hello) => {
                    assert_eq!(phase, "pre-auth", "{name}");
                    assert_eq!(hello.protocol_version, 1);
                }
                ServerMessage::ApprovalPending => assert_eq!(phase, "pre-auth", "{name}"),
                ServerMessage::AuthErr(_) => assert_eq!(phase, "pre-auth", "{name}"),
                ServerMessage::AuthOk(ok) => {
                    assert_eq!(phase, "post-auth", "{name}");
                    assert_eq!(ok.protocol_version, 1);
                }
                ServerMessage::StreamState(_) => assert_eq!(phase, "post-auth", "{name}"),
                ServerMessage::PermissionUpdate(_) => assert_eq!(phase, "post-auth", "{name}"),
                ServerMessage::Pong { .. } => assert_eq!(phase, "post-auth", "{name}"),
                ServerMessage::Error(_) => assert_eq!(phase, "post-auth", "{name}"),
            },
        }
        encode_and_check(&parsed, message, name);
    }

    // Every fixture name is unique.
    let mut sorted = names.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), names.len());
}

#[test]
fn golden_message_details_are_preserved() {
    let fixture_value = fixture("messages.json");
    let messages = array(&fixture_value, "messages");
    let find = |name: &str| {
        messages
            .iter()
            .find(|entry| text(entry, "name") == name)
            .unwrap_or_else(|| panic!("missing message {name}"))["message"]
            .clone()
    };

    let lower = find("auth_session_password_lowercase_spaces");
    let ParsedMessage::Client(ClientMessage::Auth(auth)) = parse_entry("client->server", &lower)
    else {
        panic!("expected auth");
    };
    assert_eq!(auth.password.as_deref(), Some("7k3m 9qx2 v8rt"));
    assert_eq!(auth.client_name, "Android controller");

    let null_pw = find("auth_approval_null_password");
    let ParsedMessage::Client(ClientMessage::Auth(auth)) = parse_entry("client->server", &null_pw)
    else {
        panic!("expected auth");
    };
    assert_eq!(auth.password, None);

    let unicode = find("input_text_unicode");
    let ParsedMessage::Client(ClientMessage::Input(events)) =
        parse_entry("client->server", &unicode)
    else {
        panic!("expected input");
    };
    assert_eq!(
        events,
        vec![InputEvent::Text {
            text: "Grüße, 世界! 😀".to_string()
        }]
    );

    let batch = find("input_batch_64_pointerMoves");
    let ParsedMessage::Client(ClientMessage::Input(events)) = parse_entry("client->server", &batch)
    else {
        panic!("expected input");
    };
    assert_eq!(events.len(), 64);
    assert_eq!(events[63], InputEvent::PointerMove { x: 63000, y: 31500 });

    let unknown_key = find("input_unknown_key_code_ignored");
    let ParsedMessage::Client(ClientMessage::Input(events)) =
        parse_entry("client->server", &unknown_key)
    else {
        panic!("expected input");
    };
    assert_eq!(
        events,
        vec![InputEvent::Key {
            code: "FutureKey".to_string(),
            action: KeyAction::Down
        }]
    );

    let wheel = find("input_wheel");
    let ParsedMessage::Client(ClientMessage::Input(events)) = parse_entry("client->server", &wheel)
    else {
        panic!("expected input");
    };
    assert_eq!(
        events,
        vec![InputEvent::Wheel {
            x: 0,
            y: 65535,
            delta_x: -120,
            delta_y: 240
        }]
    );

    let click = find("input_pointerClick");
    let ParsedMessage::Client(ClientMessage::Input(events)) = parse_entry("client->server", &click)
    else {
        panic!("expected input");
    };
    assert_eq!(events.len(), 3);
    assert_eq!(
        events[1],
        InputEvent::PointerButton {
            x: 1000,
            y: 2000,
            button: PointerButton::Left,
            pressed: true
        }
    );

    for (name, expected) in [
        ("streamState_running", StreamStateKind::Running),
        ("streamState_paused", StreamStateKind::Paused),
        ("streamState_stopped", StreamStateKind::Stopped),
        ("streamState_error", StreamStateKind::Error),
    ] {
        let message = find(name);
        let ParsedMessage::Server(ServerMessage::StreamState(state)) =
            parse_entry("server->client", &message)
        else {
            panic!("expected streamState for {name}");
        };
        assert_eq!(state.state, expected);
    }

    for (name, expected) in [
        (
            "authErr_unsupportedVersion",
            AuthErrCode::UnsupportedVersion,
        ),
        ("authErr_busy", AuthErrCode::Busy),
        ("authErr_locked", AuthErrCode::Locked),
        (
            "authErr_invalidCredentials",
            AuthErrCode::InvalidCredentials,
        ),
        ("authErr_approvalDenied", AuthErrCode::ApprovalDenied),
        ("authErr_protocolError", AuthErrCode::ProtocolError),
        ("authErr_internalError", AuthErrCode::InternalError),
        ("authErr_timeout", AuthErrCode::Timeout),
    ] {
        let message = find(name);
        let ParsedMessage::Server(ServerMessage::AuthErr(error)) =
            parse_entry("server->client", &message)
        else {
            panic!("expected authErr for {name}");
        };
        assert_eq!(error.code, expected);
        if expected == AuthErrCode::Locked {
            assert!(error.retry_after_ms.is_some());
        } else {
            assert_eq!(error.retry_after_ms, None);
        }
    }

    for (name, expected) in [
        ("error_protocolError", ErrorCode::ProtocolError),
        ("error_permissionDenied", ErrorCode::PermissionDenied),
        ("error_internalError", ErrorCode::InternalError),
    ] {
        let message = find(name);
        let ParsedMessage::Server(ServerMessage::Error(error)) =
            parse_entry("server->client", &message)
        else {
            panic!("expected error for {name}");
        };
        assert_eq!(error.code, expected);
    }

    let ping = find("ping");
    let ParsedMessage::Client(ClientMessage::Ping { id, client_time_ms }) =
        parse_entry("client->server", &ping)
    else {
        panic!("expected ping");
    };
    assert_eq!(id, 7);
    assert_eq!(client_time_ms, 1_234_567_890_123);
}
