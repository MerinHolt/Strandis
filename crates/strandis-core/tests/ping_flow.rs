//! Ping cadence and pong echo behavior for client and host sides.

mod support;

use serde_json::{json, Value};
use std::time::{Duration, Instant};
use strandis_core::{ClientPhase, PasswordMode, Timings};
use support::fake_host::{read_json, test_acceptor, write_json};
use support::raw::RawClient;
use support::*;
use tokio::net::TcpListener;

async fn read_until_closed(raw: &mut RawClient) -> bool {
    loop {
        match raw.read_frame().await {
            None => return true,
            Some(_) => continue,
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn host_pong_echoes_id_and_client_time() {
    let host_node = TestNode::new("pong-host", test_config(RecordingSink::new()));
    let host = &host_node.core;
    let port = free_port().await;
    save_settings(host, "Pong Host", port, PasswordMode::Session).await;
    let started = host.host_start().await.unwrap();
    let password = started.session_password.expect("session password");

    let mut raw = RawClient::connect(port).await;
    let hello = raw.read_json().await.expect("hello");
    assert_eq!(hello["type"], "hello");
    raw.write_json(&json!({
        "type": "auth",
        "protocolVersion": 1,
        "clientName": "Pong Client",
        "password": password,
    }))
    .await;
    let ok = raw.read_json_until("authOk").await;
    assert_eq!(ok["type"], "authOk");

    for (id, client_time_ms) in [(424242u32, 1_234_567_890_123u64), (7, 987_654_321)] {
        raw.write_json(&json!({
            "type": "ping",
            "id": id,
            "clientTimeMs": client_time_ms,
        }))
        .await;
        let pong = raw.read_json_until("pong").await;
        assert_eq!(pong["type"], "pong");
        assert_eq!(pong["id"].as_u64(), Some(u64::from(id)));
        assert_eq!(pong["clientTimeMs"].as_u64(), Some(client_time_ms));
    }
    raw.write_json(&json!({ "type": "bye" })).await;
    let closed = tokio::time::timeout(Duration::from_secs(3), read_until_closed(&mut raw)).await;
    assert!(matches!(closed, Ok(true)), "host did not close after bye");
    wait_host(host, "pong session closed", |status| {
        status.session_id.is_none()
    })
    .await;
    host.host_stop().await.unwrap();
}

async fn spawn_fake_ping_host() -> (
    u16,
    tokio::sync::mpsc::UnboundedReceiver<(u32, u64, Instant)>,
    tokio::task::JoinHandle<()>,
) {
    let acceptor = test_acceptor();
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<(u32, u64, Instant)>();
    let handle = tokio::spawn(async move {
        let (tcp, _) = listener.accept().await.expect("accept");
        let mut stream = acceptor.accept(tcp).await.expect("tls accept");
        write_json(
            &mut stream,
            &json!({
                "type": "hello",
                "protocolVersion": 1,
                "hostName": "Fake Ping Host",
                "authMode": "password",
            }),
        )
        .await;
        let auth = read_json(&mut stream).await.expect("auth message");
        assert_eq!(auth["type"], "auth");
        write_json(
            &mut stream,
            &json!({
                "type": "authOk",
                "protocolVersion": 1,
                "sessionId": 7,
                "permissions": { "control": true },
                "stream": { "maxWidth": 1600, "maxFps": 15, "quality": 55 },
            }),
        )
        .await;
        write_json(
            &mut stream,
            &json!({
                "type": "streamState",
                "state": "running",
                "requested": { "maxWidth": 1600, "maxFps": 15, "quality": 55 },
                "effective": {
                    "width": 1600,
                    "height": 900,
                    "fps": 15,
                    "quality": 55,
                },
            }),
        )
        .await;
        loop {
            let Some(message) = read_json(&mut stream).await else {
                break;
            };
            match message["type"].as_str() {
                Some("ping") => {
                    let id = message["id"].as_u64().expect("ping id") as u32;
                    let client_time_ms =
                        message["clientTimeMs"].as_u64().expect("ping clientTimeMs");
                    let _ = tx.send((id, client_time_ms, Instant::now()));
                    let reply: Value = json!({
                        "type": "pong",
                        "id": id,
                        "clientTimeMs": client_time_ms,
                    });
                    write_json(&mut stream, &reply).await;
                }
                Some("bye") => break,
                _ => {}
            }
        }
    });
    (port, rx, handle)
}

#[tokio::test(flavor = "multi_thread")]
async fn client_sends_periodic_pings_and_accepts_pongs() {
    let (port, mut pings, server) = spawn_fake_ping_host().await;
    let timings = Timings {
        ping_interval: Duration::from_millis(140),
        loop_tick: Duration::from_millis(20),
        stats_interval: Duration::from_secs(30),
        idle_timeout: Duration::from_secs(10),
        ..Timings::default()
    };
    let mut config = test_config(RecordingSink::new());
    config.timings = timings;
    let client_node = TestNode::new("ping-cadence", config);
    let client = &client_node.core;

    let confirmed = connect_first_trust(client, port, "Ping Client").await;
    assert_eq!(confirmed.phase, ClientPhase::AwaitingPassword);
    client
        .client_submit_auth("any-password".to_string())
        .await
        .unwrap();
    wait_client(client, "ping active", |status| {
        status.phase == ClientPhase::Active
    })
    .await;

    let mut collected = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(5);
    while collected.len() < 3 {
        let remaining = deadline.saturating_duration_since(Instant::now());
        assert!(!remaining.is_zero(), "timed out waiting for pings");
        let ping = tokio::time::timeout(remaining, pings.recv())
            .await
            .expect("ping timeout")
            .expect("ping channel");
        collected.push(ping);
    }
    assert!(collected[0].0 < collected[1].0);
    assert!(collected[1].0 < collected[2].0);
    for (_, client_time_ms, _) in &collected {
        assert!(*client_time_ms > 1_600_000_000_000);
    }
    let gap_one = collected[1].2.duration_since(collected[0].2);
    let gap_two = collected[2].2.duration_since(collected[1].2);
    assert!(
        gap_one >= Duration::from_millis(80),
        "ping gap too short: {gap_one:?}"
    );
    assert!(
        gap_two >= Duration::from_millis(80),
        "ping gap too short: {gap_two:?}"
    );
    assert!(
        gap_one < Duration::from_secs(2),
        "ping gap too long: {gap_one:?}"
    );
    assert!(
        gap_two < Duration::from_secs(2),
        "ping gap too long: {gap_two:?}"
    );

    tokio::time::sleep(Duration::from_millis(80)).await;
    let status = client.client_get_status().await.unwrap();
    assert_eq!(status.phase, ClientPhase::Active);
    assert!(status.error.is_none());
    client.client_disconnect().await.unwrap();
    tokio::time::timeout(Duration::from_secs(3), server)
        .await
        .expect("server task timeout")
        .expect("server task join");
}
