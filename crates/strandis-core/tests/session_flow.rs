//! Loopback session-password flow: trust, auth, stream, input, control, history.

mod support;

use std::sync::Arc;
use std::time::Duration;
use strandis_core::{
    ClientPhase, ClientStatus, EffectiveStream, InputEvent, KeyActionKind, PasswordMode,
    PointerButtonKind, StreamConfig, StreamStateName,
};
use support::*;

#[tokio::test(flavor = "multi_thread")]
async fn session_password_full_flow() {
    let host_sink = RecordingSink::new();
    let _client_sink = RecordingSink::new();
    let mut host_config = test_config(Arc::clone(&host_sink));
    host_config.frame_source = Some(synthetic_frame_source(640, 360));
    let host_node = TestNode::new("flow-host", host_config);
    let client_node = TestNode::new("flow-client", test_config(Arc::clone(&_client_sink)));
    let host = &host_node.core;
    let client = &client_node.core;
    let port = free_port().await;

    save_settings(host, "Studio", port, PasswordMode::Session).await;
    let started = host.host_start().await.unwrap();
    assert!(started.running);
    assert_eq!(started.host_name, "Studio");
    assert_eq!(started.port, port);
    assert!(started.session_password.is_some());
    let host_pin = started.pin.clone().expect("host pin");
    assert_eq!(host_pin.len(), 64);

    let rotated = host.host_rotate_password().await.unwrap();
    let password = rotated.session_password.clone().expect("session password");
    assert_ne!(rotated.session_password, started.session_password);

    let initial = client.client_get_status().await.unwrap();
    assert_eq!(initial, ClientStatus::default());

    let mut events = client.subscribe_events();
    let connecting = client
        .client_connect(
            "127.0.0.1".to_string(),
            port,
            None,
            None,
            Some("Test Client".to_string()),
        )
        .await
        .unwrap();
    assert_eq!(connecting.phase, ClientPhase::Connecting);
    assert_eq!(connecting.host.as_deref(), Some("127.0.0.1"));
    assert_eq!(connecting.port, Some(port));
    assert_eq!(connecting.label.as_deref(), Some("Test Client"));
    assert_eq!(
        connecting.destination.as_deref(),
        Some(format!("127.0.0.1:{port}").as_str())
    );
    assert!(!connecting.trusted_pin);
    assert!(connecting.error.is_none());

    let trust = wait_client(client, "awaiting trust", |status| {
        status.phase == ClientPhase::AwaitingTrust
    })
    .await;
    assert_eq!(trust.pin.as_deref(), Some(host_pin.as_str()));
    assert!(trust.safety_code.is_some());
    assert!(!trust.trusted_pin);
    assert_eq!(trust.auth_mode, Some(strandis_core::HostAuthMode::Password));

    let confirmed = client
        .client_confirm_trust(true, true, None, None)
        .await
        .unwrap();
    assert_eq!(confirmed.phase, ClientPhase::AwaitingPassword);
    assert!(confirmed.trusted_pin);
    let saved_id = confirmed.saved_host_id.clone().expect("saved host id");
    let hosts = client.hosts_list().await.unwrap();
    assert_eq!(hosts.len(), 1);
    assert_eq!(hosts[0].label, "Test Client");
    assert_eq!(hosts[0].pin, host_pin);
    assert_eq!(hosts[0].id, saved_id);

    let submitting = client.client_submit_auth(password.clone()).await.unwrap();
    assert_eq!(submitting.phase, ClientPhase::Authenticating);

    let active = wait_client(client, "active", |status| {
        status.phase == ClientPhase::Active
    })
    .await;
    assert_eq!(active.permissions.map(|p| p.control), Some(true));
    let session_id = active.session_id.expect("session id");
    assert_eq!(active.stream, Some(StreamConfig::default()));
    assert!(active.error.is_none());

    let running = wait_client(client, "stream running", |status| {
        status.stream_state == Some(StreamStateName::Running)
    })
    .await;
    assert_eq!(
        running.effective,
        Some(EffectiveStream {
            width: 1600,
            height: 900,
            fps: 15,
            quality: 55,
        })
    );

    let active_event = wait_event(&mut events, "active status", |event| {
        event.kind == "clientStatus"
            && event.payload.get("phase").and_then(|v| v.as_str()) == Some("active")
    })
    .await;
    assert_eq!(active_event.v, 1);
    assert!(active_event.seq >= 1);

    let host_session = wait_host(host, "active controller", |status| {
        status.controller_name.as_deref() == Some("Test Client")
    })
    .await;
    assert_eq!(host_session.session_id, Some(session_id));
    assert_eq!(host_session.session_id, active.session_id);

    let bad_stream = expect_error(
        client
            .client_configure_stream(StreamConfig {
                max_width: 600,
                max_fps: 10,
                quality: 50,
            })
            .await,
    );
    assert_eq!(bad_stream.code, "invalidInput");

    let request = StreamConfig {
        max_width: 1280,
        max_fps: 10,
        quality: 50,
    };
    client.client_configure_stream(request).await.unwrap();
    let updated = wait_client(client, "configured stream", |status| {
        status.effective
            == Some(EffectiveStream {
                width: 1280,
                height: 720,
                fps: 10,
                quality: 50,
            })
    })
    .await;
    assert_eq!(updated.stream, Some(request));

    let left_down = InputEvent::PointerButton {
        x: 1000,
        y: 500,
        button: PointerButtonKind::Left,
        pressed: true,
    };
    client.client_send_input(vec![left_down]).await.unwrap();
    wait_sink(&host_sink, "pointer button", |events| {
        events.iter().any(|event| {
            *event
                == Recorded::Button {
                    button: PointerButtonKind::Left,
                    pressed: true,
                }
        })
    })
    .await;

    let key_down = InputEvent::Key {
        code: "KeyA".to_string(),
        action: KeyActionKind::Down,
    };
    let key_up = InputEvent::Key {
        code: "KeyA".to_string(),
        action: KeyActionKind::Up,
    };
    client
        .client_send_input(vec![
            key_down,
            key_up,
            InputEvent::Text {
                text: "Hi".to_string(),
            },
        ])
        .await
        .unwrap();
    wait_sink(&host_sink, "key and text", |events| {
        let key = events
            .iter()
            .any(|event| matches!(event, Recorded::Key { up: false, .. }));
        let release = events
            .iter()
            .any(|event| matches!(event, Recorded::Key { up: true, .. }));
        let text = events
            .iter()
            .any(|event| *event == Recorded::Text("Hi".to_string()));
        key && release && text
    })
    .await;

    let paused = host.host_set_control(false).await.unwrap();
    assert!(!paused.control);
    let view_only = wait_client(client, "control disabled", |status| {
        status.permissions.map(|p| p.control) == Some(false)
    })
    .await;
    assert_eq!(view_only.phase, ClientPhase::Active);
    let permission_event = wait_event(&mut events, "permission update", |event| {
        event.kind == "permissionUpdate"
            && event.payload.get("control").and_then(|v| v.as_bool()) == Some(false)
    })
    .await;
    assert_eq!(permission_event.v, 1);

    host_sink.clear();
    let dropped = InputEvent::PointerMove { x: 4000, y: 4000 };
    client.client_send_input(vec![dropped]).await.unwrap();
    tokio::time::sleep(Duration::from_millis(250)).await;
    assert!(host_sink.snapshot().is_empty());

    let resumed = host.host_set_control(true).await.unwrap();
    assert!(resumed.control);
    wait_client(client, "control enabled", |status| {
        status.permissions.map(|p| p.control) == Some(true)
    })
    .await;
    client
        .client_send_input(vec![InputEvent::PointerMove { x: 32768, y: 32768 }])
        .await
        .unwrap();
    let recorded = wait_sink(&host_sink, "pointer move", |events| {
        events
            .iter()
            .any(|event| matches!(event, Recorded::Move { .. }))
    })
    .await;
    assert!(recorded.contains(&Recorded::Move { px: 960, py: 540 }));

    let disconnected = client.client_disconnect().await.unwrap();
    assert_eq!(disconnected, ClientStatus::default());
    let after_host = wait_host(host, "controller cleared", |status| {
        status.controller_name.is_none() && status.session_id.is_none()
    })
    .await;
    assert!(after_host.running);

    let client_history = wait_client(client, "client history", |status| {
        status.phase == ClientPhase::Disconnected
    })
    .await;
    assert_eq!(client_history, ClientStatus::default());
    tokio::time::sleep(Duration::from_millis(120)).await;

    let client_entries = client.history_list().await.unwrap();
    assert_eq!(client_entries.len(), 2);
    assert_eq!(
        client_entries[0].direction,
        strandis_core::HistoryDirection::Controlled
    );
    assert_eq!(
        client_entries[0].result,
        strandis_core::HistoryResult::Disconnected
    );
    assert_eq!(
        client_entries[1].result,
        strandis_core::HistoryResult::Connected
    );
    assert_eq!(client_entries[0].peer, format!("127.0.0.1:{port}"));

    let host_entries = host.history_list().await.unwrap();
    assert_eq!(host_entries.len(), 2);
    assert_eq!(
        host_entries[0].direction,
        strandis_core::HistoryDirection::Hosted
    );
    assert_eq!(
        host_entries[0].result,
        strandis_core::HistoryResult::Disconnected
    );
    assert_eq!(host_entries[0].peer, "Test Client");
    assert_eq!(
        host_entries[1].result,
        strandis_core::HistoryResult::Connected
    );

    let hosts = client.hosts_list().await.unwrap();
    assert!(hosts[0].last_connected_at.is_some());

    let stopped = host.host_stop().await.unwrap();
    assert!(!stopped.running);
    assert!(stopped.session_password.is_none());
    assert!(stopped.controller_name.is_none());
    assert!(host.host_get_status().await.unwrap().error.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn saved_pin_reconnect_skips_trust_prompt() {
    let host_sink = RecordingSink::new();
    let host_node = TestNode::new("reconnect-host", test_config(Arc::clone(&host_sink)));
    let client_node = TestNode::new("reconnect-client", test_config(RecordingSink::new()));
    let host = &host_node.core;
    let client = &client_node.core;
    let port = free_port().await;

    save_settings(host, "Reconnect", port, PasswordMode::Session).await;
    let started = host.host_start().await.unwrap();
    let password = started.session_password.clone().expect("session password");

    let confirmed = connect_first_trust(client, port, "Reconnect Client").await;
    assert_eq!(confirmed.phase, ClientPhase::AwaitingPassword);
    let saved_id = confirmed.saved_host_id.clone().expect("saved host id");
    client.client_submit_auth(password.clone()).await.unwrap();
    wait_client(client, "first active", |status| {
        status.phase == ClientPhase::Active
    })
    .await;
    let disconnected = client.client_disconnect().await.unwrap();
    assert_eq!(disconnected, ClientStatus::default());

    let mut events = client.subscribe_events();
    let connecting = client
        .client_connect(
            "127.0.0.1".to_string(),
            port,
            None,
            Some(saved_id.clone()),
            None,
        )
        .await
        .unwrap();
    assert_eq!(connecting.phase, ClientPhase::Connecting);
    assert!(connecting.trusted_pin);
    assert_eq!(connecting.label.as_deref(), Some("Reconnect Client"));

    let awaiting = wait_client(client, "direct awaiting password", |status| {
        status.phase == ClientPhase::AwaitingPassword
    })
    .await;
    assert!(awaiting.trusted_pin);
    assert_eq!(awaiting.saved_host_id.as_deref(), Some(saved_id.as_str()));
    assert_eq!(awaiting.label.as_deref(), Some("Reconnect Client"));
    assert!(awaiting.auth_mode.is_some());

    tokio::time::sleep(Duration::from_millis(50)).await;
    let mut phases = Vec::new();
    while let Ok(event) = events.try_recv() {
        if event.kind == "clientStatus" {
            if let Some(phase) = event.payload.get("phase").and_then(|v| v.as_str()) {
                phases.push(phase.to_string());
            }
        }
    }
    assert!(phases.iter().any(|phase| phase == "connecting"));
    assert!(phases.iter().any(|phase| phase == "awaitingPassword"));
    assert!(!phases.iter().any(|phase| phase == "awaitingTrust"));

    client.client_submit_auth(password).await.unwrap();
    let active = wait_client(client, "second active", |status| {
        status.phase == ClientPhase::Active
    })
    .await;
    assert_eq!(active.saved_host_id, Some(saved_id));
    assert!(active.trusted_pin);

    client.client_disconnect().await.unwrap();
    wait_host(host, "released", |status| {
        status.controller_name.is_none() && status.session_id.is_none()
    })
    .await;
    host.host_stop().await.unwrap();
}
