//! First-trust edge cases, pin mismatches, busy host and bounded history.

mod support;

use strandis_core::history::{make_entry, HistoryStore, HISTORY_LIMIT};
use strandis_core::{
    ClientPhase, ClientStatus, HistoryDirection, HistoryResult, PasswordMode, SavedHost,
};
use support::*;

#[tokio::test(flavor = "multi_thread")]
async fn first_trust_decline_and_accept_without_saving() {
    let host_node = TestNode::new("trust-edge-host", test_config(RecordingSink::new()));
    let client_node = TestNode::new("trust-edge-client", test_config(RecordingSink::new()));
    let host = &host_node.core;
    let client = &client_node.core;
    let port = free_port().await;

    save_settings(host, "Trust Desk", port, PasswordMode::Approval).await;
    host.host_start().await.unwrap();

    client
        .client_connect(
            "127.0.0.1".to_string(),
            port,
            None,
            None,
            Some("First Visitor".to_string()),
        )
        .await
        .unwrap();
    wait_client(client, "awaiting trust", |status| {
        status.phase == ClientPhase::AwaitingTrust
    })
    .await;
    let declined = client
        .client_confirm_trust(false, false, None, None)
        .await
        .unwrap();
    assert_eq!(declined, ClientStatus::default());
    tokio::time::sleep(std::time::Duration::from_millis(120)).await;
    assert!(client.hosts_list().await.unwrap().is_empty());
    assert!(client.history_list().await.unwrap().is_empty());
    assert!(host.history_list().await.unwrap().is_empty());
    let after_decline = host.host_get_status().await.unwrap();
    assert!(after_decline.pending_approval.is_none());
    assert_eq!(after_decline.limiter.failures, 0);
    assert!(after_decline.controller_name.is_none());

    let second = client
        .client_connect(
            "127.0.0.1".to_string(),
            port,
            None,
            None,
            Some("No Save Guest".to_string()),
        )
        .await
        .unwrap();
    assert_eq!(second.phase, ClientPhase::Connecting);
    wait_client(client, "second trust", |status| {
        status.phase == ClientPhase::AwaitingTrust
    })
    .await;
    let accepted = client
        .client_confirm_trust(true, false, None, None)
        .await
        .unwrap();
    assert_eq!(accepted.phase, ClientPhase::AwaitingApproval);
    assert!(accepted.approval_pending);
    assert!(!accepted.trusted_pin);
    assert!(accepted.saved_host_id.is_none());
    assert!(client.hosts_list().await.unwrap().is_empty());

    let pending = wait_host(host, "pending without save", |status| {
        status.pending_approval.is_some()
    })
    .await;
    assert_eq!(
        pending
            .pending_approval
            .as_ref()
            .map(|request| request.client_name.as_str()),
        Some("No Save Guest")
    );
    host.host_stop().await.unwrap();
    wait_client(client, "stopped approval", |status| {
        status.phase == ClientPhase::Error
    })
    .await;
    client.client_disconnect().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn pin_mismatch_is_reported_before_any_auth() {
    let host_node = TestNode::new("pin-mismatch-host", test_config(RecordingSink::new()));
    let client_node = TestNode::new("pin-mismatch-client", test_config(RecordingSink::new()));
    let host = &host_node.core;
    let client = &client_node.core;
    let port = free_port().await;

    save_settings(host, "Pin Host", port, PasswordMode::Session).await;
    let started = host.host_start().await.unwrap();
    let host_pin = started.pin.clone().expect("host pin");
    let wrong_pin = "00".repeat(32);
    assert_ne!(host_pin, wrong_pin);

    let saved = client
        .hosts_save(SavedHost {
            id: String::new(),
            label: "Wrong Pin Entry".to_string(),
            host: "127.0.0.1".to_string(),
            port,
            pin: wrong_pin.clone(),
            safety_code: String::new(),
            last_connected_at: None,
        })
        .await
        .unwrap();
    let saved_id = saved[0].id.clone();

    let explicit_conflict = expect_error(
        client
            .client_connect(
                "127.0.0.1".to_string(),
                port,
                Some(host_pin.clone()),
                Some(saved_id.clone()),
                None,
            )
            .await,
    );
    assert_eq!(explicit_conflict.code, "pinMismatch");
    assert!(explicit_conflict.message.contains("saved host pin"));
    assert!(host.history_list().await.unwrap().is_empty());
    assert_eq!(host.host_get_status().await.unwrap().limiter.failures, 0);

    let connecting = client
        .client_connect("127.0.0.1".to_string(), port, None, Some(saved_id), None)
        .await
        .unwrap();
    assert!(connecting.trusted_pin);
    let failed = wait_client(client, "pin mismatch", |status| {
        status.phase == ClientPhase::Error
    })
    .await;
    let error = failed.error.expect("client error");
    assert_eq!(error.code, "pinMismatch");
    assert!(error.message.contains("does not match"));
    assert!(host.history_list().await.unwrap().is_empty());
    let status = host.host_get_status().await.unwrap();
    assert_eq!(status.limiter.failures, 0);
    assert!(status.pending_approval.is_none());
    let history = client.history_list().await.unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].result, HistoryResult::Error);
    host.host_stop().await.unwrap();
    client.client_disconnect().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn busy_second_controller_does_not_change_limiter() {
    let host_node = TestNode::new("busy-host", test_config(RecordingSink::new()));
    let first_node = TestNode::new("busy-first", test_config(RecordingSink::new()));
    let second_node = TestNode::new("busy-second", test_config(RecordingSink::new()));
    let host = &host_node.core;
    let first = &first_node.core;
    let second = &second_node.core;
    let port = free_port().await;

    save_settings(host, "Busy Host", port, PasswordMode::Session).await;
    let started = host.host_start().await.unwrap();
    let password = started.session_password.clone().expect("session password");

    let confirmed = connect_first_trust(first, port, "Owner").await;
    assert_eq!(confirmed.phase, ClientPhase::AwaitingPassword);
    first.client_submit_auth(password.clone()).await.unwrap();
    wait_client(first, "owner active", |status| {
        status.phase == ClientPhase::Active
    })
    .await;

    second
        .client_connect(
            "127.0.0.1".to_string(),
            port,
            None,
            None,
            Some("Second Controller".to_string()),
        )
        .await
        .unwrap();
    wait_client(second, "second trust", |status| {
        status.phase == ClientPhase::AwaitingTrust
    })
    .await;
    let second_pending = second
        .client_confirm_trust(true, false, None, None)
        .await
        .unwrap();
    assert_eq!(second_pending.phase, ClientPhase::AwaitingPassword);
    second.client_submit_auth(password).await.unwrap();
    let rejected = wait_client(second, "busy error", |status| {
        status.phase == ClientPhase::Error
    })
    .await;
    let error = rejected.error.expect("client error");
    assert_eq!(error.code, "busy");
    assert_eq!(error.message, "host is busy");
    assert!(error.retry_after_ms.is_none());

    let host_status = host.host_get_status().await.unwrap();
    assert_eq!(host_status.limiter.failures, 0);
    assert!(!host_status.limiter.locked);
    assert_eq!(host_status.controller_name.as_deref(), Some("Owner"));
    assert_eq!(
        first.client_get_status().await.unwrap().phase,
        ClientPhase::Active
    );
    let host_history = host.history_list().await.unwrap();
    assert_eq!(host_history.len(), 1);
    assert_eq!(host_history[0].result, HistoryResult::Connected);

    first.client_disconnect().await.unwrap();
    second.client_disconnect().await.unwrap();
    host.host_stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn connection_refused_records_history() {
    let client_node = TestNode::new("refused-client", test_config(RecordingSink::new()));
    let client = &client_node.core;
    let port = free_port().await;

    client
        .client_connect(
            "127.0.0.1".to_string(),
            port,
            None,
            None,
            Some("Nobody".to_string()),
        )
        .await
        .unwrap();
    let failed = wait_client(client, "refused", |status| {
        status.phase == ClientPhase::Error
    })
    .await;
    let error = failed.error.expect("client error");
    assert_eq!(error.code, "connectionRefused");
    assert!(error.message.contains("refused"));
    let history = client.history_list().await.unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].direction, HistoryDirection::Controlled);
    assert_eq!(history[0].result, HistoryResult::Error);
    assert_eq!(history[0].peer, format!("127.0.0.1:{port}"));
    assert_eq!(
        client.client_disconnect().await.unwrap(),
        ClientStatus::default()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn history_is_bounded_and_persists_across_restart() {
    let dir = TempDir::new("history-bound");
    let data_dir = dir.data_dir();
    std::fs::create_dir_all(&data_dir).unwrap();
    let store = HistoryStore::load(&data_dir);
    for index in 0..(HISTORY_LIMIT + 7) {
        let entry = make_entry(
            HistoryDirection::Hosted,
            format!("peer-{index}"),
            "Bound Host",
            7443,
            HistoryResult::Connected,
            None,
        );
        store.push(entry).unwrap();
    }
    assert_eq!(store.list().len(), HISTORY_LIMIT);

    let core = strandis_core::Core::new(dir.paths(), test_config(RecordingSink::new())).unwrap();
    let entries = core.history_list().await.unwrap();
    assert_eq!(entries.len(), HISTORY_LIMIT);
    assert_eq!(entries[0].peer, format!("peer-{}", HISTORY_LIMIT + 6));
    assert_eq!(entries[HISTORY_LIMIT - 1].peer, "peer-7");
    assert!(entries.iter().all(|entry| entry.peer != "peer-0"));

    let reopened =
        strandis_core::Core::new(dir.paths(), test_config(RecordingSink::new())).unwrap();
    let reloaded = reopened.history_list().await.unwrap();
    assert_eq!(reloaded.len(), HISTORY_LIMIT);
    assert_eq!(reloaded[0].peer, format!("peer-{}", HISTORY_LIMIT + 6));
    assert_eq!(reloaded[HISTORY_LIMIT - 1].peer, "peer-7");
}
