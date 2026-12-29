//! Permanent-password mode: Argon2id verification, limiter lock and reset.

mod support;

use std::time::Duration;
use strandis_core::{
    ClientPhase, ClientStatus, Core, HistoryDirection, HistoryResult, HostAuthMode, PasswordMode,
    Settings,
};
use support::*;

/// Reconnects with the saved pin and submits one wrong password while locked.
///
/// A contender that arrives while the host is still closing the previous
/// rejected connection correctly receives `busy` (PROTOCOL.md 6.2); retry
/// until the bounded teardown finishes so the second attempt reaches the
/// limiter. The caller validates the final history entries.
async fn submit_locked_attempt(client: &Core, port: u16, saved_id: &str) -> ClientStatus {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let second = client
            .client_connect(
                "127.0.0.1".to_string(),
                port,
                None,
                Some(saved_id.to_string()),
                None,
            )
            .await
            .unwrap();
        assert!(second.trusted_pin);
        wait_client(client, "awaiting password again", |status| {
            status.phase == ClientPhase::AwaitingPassword
        })
        .await;
        client
            .client_submit_auth("another-wrong-password".to_string())
            .await
            .unwrap();
        let ended = wait_client(client, "second auth outcome", |status| {
            status.phase == ClientPhase::Error
        })
        .await;
        let error = ended.error.as_ref().expect("client error");
        if error.code == "locked" {
            return ended;
        }
        assert_eq!(error.code, "busy", "unexpected second auth error");
        assert!(
            tokio::time::Instant::now() < deadline,
            "host stayed busy while closing the first rejected connection"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn permanent_password_auth_limiter_and_reset() {
    let mut host_config = test_config(RecordingSink::new());
    host_config.timings.auth_deadline = Duration::from_secs(30);
    let mut client_config = test_config(RecordingSink::new());
    client_config.timings.auth_deadline = Duration::from_secs(30);
    let host_node = TestNode::new("permanent-auth-host", host_config);
    let client_node = TestNode::new("permanent-auth-client", client_config);
    let host = &host_node.core;
    let client = &client_node.core;
    let port = free_port().await;
    let password = "correct horse battery staple".to_string();

    host.settings_set_permanent_password(password.clone())
        .await
        .unwrap();
    let saved = host
        .settings_save(Settings {
            host_name: "Vault".to_string(),
            port,
            password_mode: PasswordMode::Permanent,
            permanent_password_configured: false,
            prevent_sleep: true,
        })
        .await
        .unwrap();
    assert_eq!(saved.password_mode, PasswordMode::Permanent);
    assert!(saved.permanent_password_configured);

    let mut host_events = host.subscribe_events();
    let started = host.host_start().await.unwrap();
    assert!(started.running);
    assert_eq!(started.auth_mode, HostAuthMode::Password);
    assert!(started.session_password.is_none());
    let rotate_error = expect_error(host.host_rotate_password().await);
    assert_eq!(rotate_error.code, "invalidState");

    let confirmed = connect_first_trust(client, port, "Vault User").await;
    assert_eq!(confirmed.phase, ClientPhase::AwaitingPassword);
    let saved_id = confirmed.saved_host_id.clone().expect("saved host id");

    let submitting = client
        .client_submit_auth("definitely-wrong-password".to_string())
        .await
        .unwrap();
    assert_eq!(submitting.phase, ClientPhase::Authenticating);

    let rejected = wait_client(client, "invalid credentials", |status| {
        status.phase == ClientPhase::Error
    })
    .await;
    let error = rejected.error.expect("client error");
    assert_eq!(error.code, "invalidCredentials");
    assert_eq!(error.message, "invalid credentials");
    assert!(error.retry_after_ms.is_none());

    let client_history = client.history_list().await.unwrap();
    assert_eq!(client_history.len(), 1);
    assert_eq!(client_history[0].direction, HistoryDirection::Controlled);
    assert_eq!(client_history[0].result, HistoryResult::AuthFailed);
    assert_eq!(
        client_history[0].detail.as_deref(),
        Some("invalid credentials")
    );

    let after_failure = host.host_get_status().await.unwrap();
    assert_eq!(after_failure.limiter.failures, 1);
    assert!(after_failure.limiter.locked);
    assert!(after_failure.limiter.retry_after_ms > 0);
    assert!(after_failure.limiter.retry_after_ms <= 1_000);
    assert!(after_failure.limiter.persistent_error.is_none());

    let event = wait_event(&mut host_events, "locked host status", |event| {
        event.kind == "hostStatus"
            && event
                .payload
                .get("limiter")
                .and_then(|limiter| limiter.get("locked"))
                .and_then(|locked| locked.as_bool())
                == Some(true)
    })
    .await;
    let event_limiter = event
        .payload
        .get("limiter")
        .expect("hostStatus limiter payload");
    assert_eq!(
        event_limiter
            .get("failures")
            .and_then(|value| value.as_u64()),
        Some(1)
    );
    let event_retry = event_limiter
        .get("retryAfterMs")
        .and_then(|value| value.as_u64())
        .expect("hostStatus retryAfterMs");
    assert!((1..=1_000).contains(&event_retry));
    assert!(event_limiter
        .get("persistentError")
        .is_none_or(|value| value.is_null()));

    let locked = submit_locked_attempt(client, port, &saved_id).await;
    let error = locked.error.expect("client error");
    assert_eq!(error.code, "locked");
    assert_eq!(error.message, "too many failed attempts");
    let retry_after = error.retry_after_ms.expect("retry hint");
    assert!(retry_after > 0);
    assert!(retry_after <= 1_000);

    let history = client.history_list().await.unwrap();
    assert!(history.len() >= 2);
    assert_eq!(history[0].result, HistoryResult::AuthFailed);
    assert_eq!(
        history[0].detail.as_deref(),
        Some("too many failed attempts")
    );
    let first = history.last().expect("first history entry");
    assert_eq!(first.result, HistoryResult::AuthFailed);
    assert_eq!(first.detail.as_deref(), Some("invalid credentials"));
    for middle in &history[1..history.len() - 1] {
        assert_eq!(middle.result, HistoryResult::Error);
        assert_eq!(middle.detail.as_deref(), Some("host is busy"));
    }

    let reset = host.host_reset_limiter().await.unwrap();
    assert!(!reset.limiter.locked);
    assert_eq!(reset.limiter.failures, 0);
    assert_eq!(reset.limiter.retry_after_ms, 0);

    client
        .client_connect(
            "127.0.0.1".to_string(),
            port,
            None,
            Some(saved_id.clone()),
            None,
        )
        .await
        .unwrap();
    wait_client(client, "awaiting password final", |status| {
        status.phase == ClientPhase::AwaitingPassword
    })
    .await;
    let submitting = client.client_submit_auth(password).await.unwrap();
    assert_eq!(submitting.phase, ClientPhase::Authenticating);
    let active = wait_client(client, "active with permanent password", |status| {
        status.phase == ClientPhase::Active
    })
    .await;
    assert_eq!(active.saved_host_id.as_deref(), Some(saved_id.as_str()));
    assert_eq!(active.auth_mode, Some(HostAuthMode::Password));
    assert_eq!(active.permissions.map(|p| p.control), Some(true));

    let host_active = wait_host(host, "vault controller", |status| {
        status.session_id.is_some()
    })
    .await;
    assert_eq!(host_active.controller_name.as_deref(), Some("Vault User"));
    assert!(host_active.limiter.failures == 0);
    assert!(!host_active.limiter.locked);

    client.client_disconnect().await.unwrap();
    wait_host(host, "vault released", |status| status.session_id.is_none()).await;
    host.host_stop().await.unwrap();
}
