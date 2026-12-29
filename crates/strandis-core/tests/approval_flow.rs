//! Host approval mode: prompts, allow/deny, cancellation and saved-pin reconnect.

mod support;

use std::sync::Arc;
use std::time::Duration;
use strandis_core::{
    ClientPhase, HistoryDirection, HistoryResult, HostAuthMode, PasswordMode, StreamConfig,
};
use support::*;

#[tokio::test(flavor = "multi_thread")]
async fn approval_allow_controls_and_saved_pin_reconnect() {
    let host_sink = RecordingSink::new();
    let host_node = TestNode::new("approval-host", test_config(Arc::clone(&host_sink)));
    let client_node = TestNode::new("approval-client", test_config(RecordingSink::new()));
    let host = &host_node.core;
    let client = &client_node.core;
    let port = free_port().await;

    save_settings(host, "Approval Desk", port, PasswordMode::Approval).await;
    let started = host.host_start().await.unwrap();
    assert!(started.running);
    assert_eq!(started.auth_mode, HostAuthMode::Approval);
    assert!(started.session_password.is_none());
    let host_pin = started.pin.clone().expect("host pin");
    let rotate_error = expect_error(host.host_rotate_password().await);
    assert_eq!(rotate_error.code, "invalidState");

    let idle = host.host_approve("missing".to_string(), true).await;
    assert_eq!(expect_error(idle).code, "invalidState");

    client
        .client_connect(
            "127.0.0.1".to_string(),
            port,
            None,
            None,
            Some("Guest".to_string()),
        )
        .await
        .unwrap();
    let trust = wait_client(client, "awaiting trust", |status| {
        status.phase == ClientPhase::AwaitingTrust
    })
    .await;
    assert_eq!(trust.auth_mode, Some(HostAuthMode::Approval));
    assert!(!trust.trusted_pin);

    let confirming = client
        .client_confirm_trust(true, true, None, None)
        .await
        .unwrap();
    assert_eq!(confirming.phase, ClientPhase::AwaitingApproval);
    assert!(confirming.approval_pending);
    assert!(confirming.trusted_pin);

    let pending = wait_host(host, "pending approval", |status| {
        status.pending_approval.is_some()
    })
    .await;
    let request = pending.pending_approval.clone().expect("pending request");
    assert_eq!(request.client_name, "Guest");
    assert_eq!(request.remote_address, "127.0.0.1");
    assert!(!request.request_id.is_empty());
    assert_eq!(pending.controller_name, None);

    let config_error = expect_error(
        client
            .client_configure_stream(StreamConfig::default())
            .await,
    );
    assert_eq!(config_error.code, "invalidState");
    let submit_error = expect_error(client.client_submit_auth("ignored".to_string()).await);
    assert_eq!(submit_error.code, "invalidState");
    let input_error = expect_error(
        client
            .client_send_input(vec![strandis_core::InputEvent::PointerMove {
                x: 10,
                y: 10,
            }])
            .await,
    );
    assert_eq!(input_error.code, "invalidState");
    client.client_send_input(Vec::new()).await.unwrap();

    let wrong = expect_error(host.host_approve("not-the-id".to_string(), true).await);
    assert_eq!(wrong.code, "invalidState");

    let approved = host
        .host_approve(request.request_id.clone(), true)
        .await
        .unwrap();
    assert!(approved.pending_approval.is_none());

    let active = wait_client(client, "active after approval", |status| {
        status.phase == ClientPhase::Active
    })
    .await;
    assert!(!active.approval_pending);
    assert_eq!(active.permissions.map(|p| p.control), Some(true));
    let saved_id = active.saved_host_id.clone().expect("saved host id");

    let host_active = wait_host(host, "controller active", |status| {
        status.session_id.is_some()
    })
    .await;
    assert_eq!(host_active.controller_name.as_deref(), Some("Guest"));
    assert_eq!(host_active.session_id, active.session_id);

    let duplicate = expect_error(host.host_approve(request.request_id, true).await);
    assert_eq!(duplicate.code, "invalidState");

    let paused = host.host_set_control(false).await.unwrap();
    assert!(!paused.control);
    wait_client(client, "view only", |status| {
        status.permissions.map(|p| p.control) == Some(false)
    })
    .await;
    host.host_set_control(true).await.unwrap();
    wait_client(client, "control restored", |status| {
        status.permissions.map(|p| p.control) == Some(true)
    })
    .await;

    let disconnected = client.client_disconnect().await.unwrap();
    assert_eq!(disconnected.phase, ClientPhase::Disconnected);
    wait_host(host, "released", |status| {
        status.session_id.is_none() && status.controller_name.is_none()
    })
    .await;

    let hosts = client.hosts_list().await.unwrap();
    assert_eq!(hosts.len(), 1);
    assert_eq!(hosts[0].pin, host_pin);
    assert_eq!(hosts[0].id, saved_id);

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
    assert!(connecting.trusted_pin);
    assert_eq!(connecting.label.as_deref(), Some("Guest"));
    let awaiting = wait_client(client, "auto approval pending", |status| {
        status.phase == ClientPhase::AwaitingApproval && status.approval_pending
    })
    .await;
    assert_eq!(awaiting.saved_host_id.as_deref(), Some(saved_id.as_str()));
    assert!(awaiting.trusted_pin);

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
    assert!(phases.iter().any(|phase| phase == "awaitingApproval"));
    assert!(!phases.iter().any(|phase| phase == "awaitingTrust"));

    let second_pending = wait_host(host, "second pending", |status| {
        status.pending_approval.is_some()
    })
    .await;
    let second_request = second_pending.pending_approval.clone().unwrap();
    host.host_approve(second_request.request_id, true)
        .await
        .unwrap();
    wait_client(client, "second active", |status| {
        status.phase == ClientPhase::Active
    })
    .await;

    client.client_disconnect().await.unwrap();
    wait_host(host, "second released", |status| {
        status.session_id.is_none()
    })
    .await;

    let host_history = host.history_list().await.unwrap();
    assert_eq!(host_history.len(), 4);
    assert_eq!(host_history[0].direction, HistoryDirection::Hosted);
    assert_eq!(host_history[0].result, HistoryResult::Disconnected);
    assert_eq!(host_history[1].result, HistoryResult::Connected);
    assert_eq!(host_history[2].result, HistoryResult::Disconnected);
    assert_eq!(host_history[3].result, HistoryResult::Connected);

    host.host_stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn approval_deny_reports_error_and_keeps_host_available() {
    let host_node = TestNode::new("deny-host", test_config(RecordingSink::new()));
    let client_node = TestNode::new("deny-client", test_config(RecordingSink::new()));
    let host = &host_node.core;
    let client = &client_node.core;
    let port = free_port().await;

    save_settings(host, "Deny Host", port, PasswordMode::Approval).await;
    let started = host.host_start().await.unwrap();
    let host_pin = started.pin.clone().expect("host pin");

    let connecting = client
        .client_connect(
            "127.0.0.1".to_string(),
            port,
            Some(host_pin.clone()),
            None,
            Some("Intruder".to_string()),
        )
        .await
        .unwrap();
    assert_eq!(connecting.phase, ClientPhase::Connecting);
    assert_eq!(connecting.pin.as_deref(), Some(host_pin.as_str()));
    assert!(!connecting.trusted_pin);

    let trust = wait_client(client, "awaiting trust", |status| {
        status.phase == ClientPhase::AwaitingTrust
    })
    .await;
    assert_eq!(trust.pin.as_deref(), Some(host_pin.as_str()));
    client
        .client_confirm_trust(true, false, None, None)
        .await
        .unwrap();
    let pending = wait_host(host, "pending deny", |status| {
        status.pending_approval.is_some()
    })
    .await;
    let request = pending.pending_approval.clone().unwrap();
    assert_eq!(request.client_name, "Intruder");

    host.host_approve(request.request_id, false).await.unwrap();
    let rejected = wait_client(client, "approval denied", |status| {
        status.phase == ClientPhase::Error
    })
    .await;
    let error = rejected.error.expect("client error");
    assert_eq!(error.code, "approvalDenied");
    assert_eq!(error.message, "approval denied");
    assert!(error.retry_after_ms.is_none());
    assert!(!rejected.approval_pending);

    let history = client.history_list().await.unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].direction, HistoryDirection::Controlled);
    assert_eq!(history[0].result, HistoryResult::AuthFailed);
    assert_eq!(history[0].detail.as_deref(), Some("approval denied"));

    assert!(client.hosts_list().await.unwrap().is_empty());
    assert!(host.history_list().await.unwrap().is_empty());
    let after = host.host_get_status().await.unwrap();
    assert!(after.running);
    assert!(after.pending_approval.is_none());
    assert!(after.controller_name.is_none());
    assert!(after.session_id.is_none());

    let cleared = client.client_disconnect().await.unwrap();
    assert_eq!(cleared, strandis_core::ClientStatus::default());
    host.host_stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn cancel_pending_approval_and_stop_during_prompt() {
    let host_node = TestNode::new("cancel-host", test_config(RecordingSink::new()));
    let client_node = TestNode::new("cancel-client", test_config(RecordingSink::new()));
    let host = &host_node.core;
    let client = &client_node.core;
    let port = free_port().await;

    save_settings(host, "Cancel Host", port, PasswordMode::Approval).await;
    host.host_start().await.unwrap();

    client
        .client_connect(
            "127.0.0.1".to_string(),
            port,
            None,
            None,
            Some("Visitor".to_string()),
        )
        .await
        .unwrap();
    wait_client(client, "awaiting trust", |status| {
        status.phase == ClientPhase::AwaitingTrust
    })
    .await;
    client
        .client_confirm_trust(true, true, None, None)
        .await
        .unwrap();
    let pending = wait_host(host, "pending visitor", |status| {
        status.pending_approval.is_some()
    })
    .await;
    let request_id = pending.pending_approval.unwrap().request_id;

    let cancelled = client.client_cancel_connect().await.unwrap();
    assert_eq!(cancelled, strandis_core::ClientStatus::default());
    wait_host(host, "pending cleared", |status| {
        status.pending_approval.is_none()
    })
    .await;
    let stale = expect_error(host.host_approve(request_id, true).await);
    assert_eq!(stale.code, "invalidState");
    assert!(client.history_list().await.unwrap().is_empty());
    assert!(host.history_list().await.unwrap().is_empty());
    assert!(client.hosts_list().await.unwrap().len() == 1);

    let second = client
        .client_connect(
            "127.0.0.1".to_string(),
            port,
            None,
            None,
            Some("Stopping Guest".to_string()),
        )
        .await
        .unwrap();
    assert!(second.trusted_pin);
    wait_client(client, "second approval pending", |status| {
        status.phase == ClientPhase::AwaitingApproval && status.approval_pending
    })
    .await;
    let second_pending = wait_host(host, "second pending", |status| {
        status.pending_approval.is_some()
    })
    .await;
    assert_eq!(
        second_pending.pending_approval.unwrap().client_name,
        "Stopping Guest"
    );

    let stopped = host.host_stop().await.unwrap();
    assert!(!stopped.running);
    assert!(stopped.pending_approval.is_none());
    let errored = wait_client(client, "host stopping error", |status| {
        status.phase == ClientPhase::Error
    })
    .await;
    let error = errored.error.expect("client error");
    assert_eq!(error.code, "internalError");
    assert_eq!(error.message, "host stopping");
    assert!(host.history_list().await.unwrap().is_empty());
    client.client_disconnect().await.unwrap();
}
