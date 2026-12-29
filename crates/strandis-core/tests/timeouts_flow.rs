//! Shortened timeout semantics: auth deadline, TLS/hello startup and idle close.

mod support;

use std::time::{Duration, Instant};
use strandis_core::{ClientPhase, HistoryResult, PasswordMode, Timings};
use support::fake_host::test_acceptor;
use support::raw::RawClient;
use support::*;
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

async fn holding_tcp_server() -> (u16, JoinHandle<()>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let handle = tokio::spawn(async move {
        if let Ok((stream, _)) = listener.accept().await {
            tokio::time::sleep(Duration::from_secs(5)).await;
            drop(stream);
        }
    });
    (port, handle)
}

async fn silent_tls_server() -> (u16, JoinHandle<()>) {
    let acceptor = test_acceptor();
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let handle = tokio::spawn(async move {
        if let Ok((tcp, _)) = listener.accept().await {
            if let Ok(stream) = acceptor.accept(tcp).await {
                tokio::time::sleep(Duration::from_secs(5)).await;
                drop(stream);
            }
        }
    });
    (port, handle)
}

async fn connect_and_expect_timeout(
    tag: &str,
    port: u16,
    timings: Timings,
    expected_message: &str,
) -> ClientPhase {
    let mut config = test_config(RecordingSink::new());
    config.timings = timings;
    let client_node = TestNode::new(tag, config);
    let client = &client_node.core;
    let started = Instant::now();
    client
        .client_connect(
            "127.0.0.1".to_string(),
            port,
            None,
            None,
            Some("Timed Client".to_string()),
        )
        .await
        .unwrap();
    let failed = wait_client(client, "timeout error", |status| {
        status.phase == ClientPhase::Error
    })
    .await;
    let elapsed = started.elapsed();
    let error = failed.error.expect("client error");
    assert_eq!(error.code, "timeout");
    assert!(
        error.message.contains(expected_message),
        "unexpected message: {}",
        error.message
    );
    assert!(
        elapsed >= Duration::from_millis(170),
        "timeout fired too early: {elapsed:?}"
    );
    assert!(
        elapsed < Duration::from_secs(4),
        "timeout fired too late: {elapsed:?}"
    );
    let history = client.history_list().await.unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].result, HistoryResult::Error);
    failed.phase
}

#[tokio::test(flavor = "multi_thread")]
async fn host_pre_auth_deadline_returns_timeout_and_closes() {
    let timings = Timings {
        auth_deadline: Duration::from_millis(250),
        ..Timings::default()
    };
    let mut config = test_config(RecordingSink::new());
    config.timings = timings;
    let node = TestNode::new("auth-deadline", config);
    let port = free_port().await;
    save_settings(&node.core, "Deadline Host", port, PasswordMode::Session).await;
    node.core.host_start().await.unwrap();

    let mut raw = RawClient::connect(port).await;
    let hello = raw.read_json().await.expect("hello");
    assert_eq!(hello["type"], "hello");
    let started = Instant::now();
    let err = raw.read_json().await.expect("authErr");
    let elapsed = started.elapsed();
    assert_eq!(err["type"], "authErr");
    assert_eq!(err["code"], "timeout");
    assert!(
        err["message"]
            .as_str()
            .unwrap_or_default()
            .contains("timed out"),
        "unexpected message: {err}"
    );
    assert!(
        elapsed >= Duration::from_millis(170),
        "auth deadline fired too early: {elapsed:?}"
    );
    assert!(
        elapsed < Duration::from_secs(3),
        "auth deadline too slow: {elapsed:?}"
    );
    let closed = tokio::time::timeout(Duration::from_secs(3), raw.read_frame()).await;
    assert!(
        matches!(closed, Ok(None)),
        "connection stayed open after auth timeout"
    );
    assert!(node.core.history_list().await.unwrap().is_empty());
    node.core.host_stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn client_tls_handshake_is_bounded_by_timings() {
    let (port, server) = holding_tcp_server().await;
    let timings = Timings {
        tls_handshake: Duration::from_millis(250),
        connect_timeout: Duration::from_secs(2),
        auth_deadline: Duration::from_secs(2),
        ..Timings::default()
    };
    connect_and_expect_timeout("tls-timeout", port, timings, "TLS handshake timed out").await;
    server.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn client_hello_read_is_bounded_by_auth_deadline() {
    let (port, server) = silent_tls_server().await;
    let timings = Timings {
        tls_handshake: Duration::from_secs(2),
        auth_deadline: Duration::from_millis(250),
        connect_timeout: Duration::from_secs(2),
        ..Timings::default()
    };
    connect_and_expect_timeout("hello-timeout", port, timings, "hello").await;
    server.abort();
}

#[tokio::test(flavor = "multi_thread")]
async fn client_idle_timeout_ends_silent_session() {
    let host_node = TestNode::new("idle-host", test_config(RecordingSink::new()));
    let host = &host_node.core;
    let timings = Timings {
        idle_timeout: Duration::from_millis(350),
        ping_interval: Duration::from_secs(30),
        stats_interval: Duration::from_secs(30),
        loop_tick: Duration::from_millis(20),
        ..Timings::default()
    };
    let mut config = test_config(RecordingSink::new());
    config.timings = timings;
    let client_node = TestNode::new("idle-client", config);
    let client = &client_node.core;
    let port = free_port().await;

    save_settings(host, "Idle Host", port, PasswordMode::Session).await;
    let started = host.host_start().await.unwrap();
    let password = started.session_password.expect("session password");
    let confirmed = connect_first_trust(client, port, "Idle Client").await;
    assert_eq!(confirmed.phase, ClientPhase::AwaitingPassword);
    client.client_submit_auth(password).await.unwrap();
    wait_client(client, "idle active", |status| {
        status.phase == ClientPhase::Active
    })
    .await;
    let failed = wait_client(client, "idle timeout", |status| {
        status.phase == ClientPhase::Error
    })
    .await;
    let error = failed.error.expect("client error");
    assert_eq!(error.code, "timeout");
    assert_eq!(error.message, "connection idle timeout");
    let history = client.history_list().await.unwrap();
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].result, HistoryResult::Error);
    assert_eq!(history[1].result, HistoryResult::Connected);
    wait_host(host, "client released after idle", |status| {
        status.session_id.is_none()
    })
    .await;
    client.client_disconnect().await.unwrap();
    host.host_stop().await.unwrap();
}
