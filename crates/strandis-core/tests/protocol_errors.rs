//! Protocol-level pre-auth and post-auth error handling against a real host.

mod support;

use serde_json::{json, Value};
use std::time::Duration;
use strandis_core::PasswordMode;
use support::raw::RawClient;
use support::*;

async fn hosted_password_host(tag: &str) -> (TestNode, u16, String) {
    let node = TestNode::new(tag, test_config(RecordingSink::new()));
    let port = free_port().await;
    save_settings(&node.core, "Protocol Host", port, PasswordMode::Session).await;
    let status = node.core.host_start().await.unwrap();
    let password = status.session_password.expect("session password");
    (node, port, password)
}

async fn connect_and_read_hello(port: u16) -> RawClient {
    let mut client = RawClient::connect(port).await;
    let hello = client.read_json().await.expect("hello frame");
    assert_eq!(hello["type"], "hello");
    client
}

async fn read_auth_err(client: &mut RawClient) -> Value {
    let value = client.read_json().await.expect("authErr frame");
    assert_eq!(value["type"], "authErr", "unexpected frame: {value}");
    value
}

async fn assert_closed(mut client: RawClient) {
    let result = tokio::time::timeout(Duration::from_secs(3), client.read_frame()).await;
    match result {
        Ok(None) => {}
        Ok(Some((kind, payload))) => {
            panic!(
                "expected close, got frame kind={kind} len={}",
                payload.len()
            )
        }
        Err(_) => panic!("host did not close connection after authErr"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn frame_header_violations_return_protocol_error_and_close() {
    let (node, port, _password) = hosted_password_host("frame-errors").await;
    let cases: [(u8, u32); 5] = [(3, 1), (4, 0), (1, 0), (1, 4097), (1, 8192)];
    for (kind, length) in cases {
        let mut client = connect_and_read_hello(port).await;
        client.write_header(kind, length).await;
        let err = read_auth_err(&mut client).await;
        assert_eq!(
            err["code"], "protocolError",
            "case kind={kind} len={length}"
        );
        let message = err["message"].as_str().unwrap_or_default();
        assert!(!message.is_empty(), "case kind={kind} len={length}");
        assert_closed(client).await;
    }
    let status = node.core.host_get_status().await.unwrap();
    assert_eq!(status.limiter.failures, 0);
    assert!(status.pending_approval.is_none());
    node.core.host_stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn malformed_and_unknown_pre_auth_messages_are_rejected() {
    let (node, port, _password) = hosted_password_host("payload-errors").await;

    let bad_json = [b"{not-json".as_slice(), b"[]".as_slice()];
    for payload in bad_json {
        let mut client = connect_and_read_hello(port).await;
        client.write_frame(1, payload).await;
        let err = read_auth_err(&mut client).await;
        assert_eq!(err["code"], "protocolError");
        assert_closed(client).await;
    }

    let unknown_type = json!({ "type": "mysteryMessage" });
    let known_non_auth = json!({ "type": "ping", "id": 1, "clientTimeMs": 2 });
    let missing_fields = json!({ "type": "auth", "protocolVersion": 1 });
    for message in [unknown_type, known_non_auth, missing_fields] {
        let mut client = connect_and_read_hello(port).await;
        client.write_json(&message).await;
        let err = read_auth_err(&mut client).await;
        assert_eq!(err["code"], "protocolError", "message: {message}");
        assert_closed(client).await;
    }

    let mut oversized = connect_and_read_hello(port).await;
    let long_password = "a".repeat(300);
    oversized
        .write_json(&json!({
            "type": "auth",
            "protocolVersion": 1,
            "clientName": "Raw Client",
            "password": long_password,
        }))
        .await;
    let err = read_auth_err(&mut oversized).await;
    assert_eq!(err["code"], "protocolError");
    assert!(
        err["message"].as_str().unwrap_or_default().contains("256"),
        "unexpected message: {err}"
    );
    assert_closed(oversized).await;

    let status = node.core.host_get_status().await.unwrap();
    assert_eq!(status.limiter.failures, 0);
    assert!(node.core.history_list().await.unwrap().is_empty());
    node.core.host_stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn unsupported_protocol_version_returns_unsupported_version() {
    let (node, port, _password) = hosted_password_host("version-error").await;
    let mut client = connect_and_read_hello(port).await;
    client
        .write_json(&json!({
            "type": "auth",
            "protocolVersion": 2,
            "clientName": "Future Client",
        }))
        .await;
    let err = read_auth_err(&mut client).await;
    assert_eq!(err["code"], "unsupportedVersion");
    assert_eq!(err["message"], "unsupported protocol version");
    assert_closed(client).await;
    let status = node.core.host_get_status().await.unwrap();
    assert_eq!(status.limiter.failures, 0);
    assert!(status.pending_approval.is_none());
    node.core.host_stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn post_auth_protocol_violation_sends_error_and_records_history() {
    let (node, port, password) = hosted_password_host("post-auth-error").await;
    let mut client = connect_and_read_hello(port).await;
    client
        .write_json(&json!({
            "type": "auth",
            "protocolVersion": 1,
            "clientName": "Raw Controller",
            "password": password,
        }))
        .await;
    let auth_ok = client.read_json_until("authOk").await;
    assert_eq!(auth_ok["type"], "authOk");
    assert_eq!(auth_ok["sessionId"], 1);
    client.write_header(3, 1).await;
    let err = client.read_json_until("error").await;
    assert_eq!(err["code"], "protocolError");
    assert!(err["message"].as_str().is_some_and(|text| !text.is_empty()));
    assert_closed(client).await;

    wait_host(&node.core, "raw session released", |status| {
        status.session_id.is_none()
    })
    .await;
    let history = node.core.history_list().await.unwrap();
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].result, strandis_core::HistoryResult::Error);
    assert_eq!(history[1].result, strandis_core::HistoryResult::Connected);
    node.core.host_stop().await.unwrap();
}
