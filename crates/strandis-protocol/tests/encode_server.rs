mod common;

use strandis_protocol::{
    encode_client_message, encode_server_message, AuthErr, AuthErrCode, ClientMessage, ErrorCode,
    ErrorMessage, InputEvent, PointerButton, ProtocolError, ServerMessage, StreamEffective,
    StreamRequest, StreamState, StreamStateKind,
};
#[test]
fn server_auth_err_stream_state_and_error_encoding_validation() {
    assert_eq!(
        encode_server_message(&ServerMessage::AuthErr(AuthErr {
            code: AuthErrCode::Locked,
            message: None,
            retry_after_ms: None,
        })),
        Err(ProtocolError::MalformedMessage(
            "`retryAfterMs` must be 1..=30000 when code is `locked`".to_string()
        ))
    );
    assert!(encode_server_message(&ServerMessage::AuthErr(AuthErr {
        code: AuthErrCode::Locked,
        message: Some("wait".to_string()),
        retry_after_ms: Some(0),
    }))
    .is_err());
    assert!(encode_server_message(&ServerMessage::AuthErr(AuthErr {
        code: AuthErrCode::Locked,
        message: None,
        retry_after_ms: Some(1),
    }))
    .is_ok());
    assert_eq!(
        encode_server_message(&ServerMessage::AuthErr(AuthErr {
            code: AuthErrCode::Busy,
            message: None,
            retry_after_ms: Some(1),
        }))
        .unwrap_err()
        .to_string(),
        "malformed message: `retryAfterMs` is only valid when code is `locked`"
    );
    assert!(encode_server_message(&ServerMessage::AuthErr(AuthErr {
        code: AuthErrCode::Busy,
        message: Some("m".repeat(257)),
        retry_after_ms: None,
    }))
    .is_err());
    assert_eq!(
        encode_server_message(&ServerMessage::AuthErr(AuthErr {
            code: AuthErrCode::InvalidCredentials,
            message: None,
            retry_after_ms: None,
        }))
        .unwrap(),
        br#"{"type":"authErr","code":"invalidCredentials"}"#
    );

    let state = StreamState {
        state: StreamStateKind::Paused,
        requested: StreamRequest::default(),
        effective: StreamEffective {
            width: 1600,
            height: 900,
            fps: 15,
            quality: 55,
        },
        reason: None,
    };
    assert_eq!(
        encode_server_message(&ServerMessage::StreamState(state.clone())).unwrap(),
        br#"{"type":"streamState","state":"paused","requested":{"maxWidth":1600,"maxFps":15,"quality":55},"effective":{"width":1600,"height":900,"fps":15,"quality":55}}"#
    );
    let mut bad = state.clone();
    bad.reason = Some("r".repeat(129));
    assert!(encode_server_message(&ServerMessage::StreamState(bad)).is_err());
    let mut bad = state.clone();
    bad.effective.width = 0;
    assert!(encode_server_message(&ServerMessage::StreamState(bad)).is_err());
    let mut bad = state.clone();
    bad.effective.height = 9001;
    assert!(encode_server_message(&ServerMessage::StreamState(bad)).is_err());
    let mut bad = state.clone();
    bad.requested.max_fps = 25;
    assert!(encode_server_message(&ServerMessage::StreamState(bad)).is_err());
    let mut good_reason = state;
    good_reason.reason = Some("paused".to_string());
    assert!(encode_server_message(&ServerMessage::StreamState(good_reason)).is_ok());

    assert_eq!(
        encode_server_message(&ServerMessage::Error(ErrorMessage {
            code: ErrorCode::PermissionDenied,
            message: None,
        }))
        .unwrap(),
        br#"{"type":"error","code":"permissionDenied"}"#
    );
    assert!(encode_server_message(&ServerMessage::Error(ErrorMessage {
        code: ErrorCode::InternalError,
        message: Some("m".repeat(257)),
    }))
    .is_err());

    // Input pointer/button serialization shape matches the golden form.
    let click = ClientMessage::Input(vec![
        InputEvent::PointerMove { x: 1000, y: 2000 },
        InputEvent::PointerButton {
            x: 1000,
            y: 2000,
            button: PointerButton::Left,
            pressed: true,
        },
    ]);
    assert_eq!(
        encode_client_message(&click).unwrap(),
        br#"{"type":"input","events":[{"event":"pointerMove","x":1000,"y":2000},{"event":"pointerButton","x":1000,"y":2000,"button":"left","pressed":true}]}"#
    );
}
