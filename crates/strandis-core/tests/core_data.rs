//! Settings, saved hosts, history, limiter, network diagnostics and events.

mod support;

use std::sync::Arc;
use strandis_core::limiter::Limiter;
use strandis_core::{PasswordMode, SavedHost, Settings};
use support::*;

fn settings(host_name: &str, port: u16, mode: PasswordMode) -> Settings {
    Settings {
        host_name: host_name.to_string(),
        port,
        password_mode: mode,
        permanent_password_configured: false,
        prevent_sleep: true,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn settings_defaults_and_validation() {
    let sink = RecordingSink::new();
    let node = TestNode::new("settings", test_config(Arc::clone(&sink)));
    let core = &node.core;

    let initial = core.settings_get().await.unwrap();
    assert_eq!(initial.host_name, "Strandis Host");
    assert_eq!(initial.port, 7443);
    assert_eq!(initial.password_mode, PasswordMode::Approval);
    assert!(!initial.permanent_password_configured);
    assert!(initial.prevent_sleep);

    let bad_port = expect_error(
        core.settings_save(settings("Desk", 0, PasswordMode::Session))
            .await,
    );
    assert_eq!(bad_port.code, "invalidInput");
    let empty_name = expect_error(
        core.settings_save(settings("", 8123, PasswordMode::Session))
            .await,
    );
    assert_eq!(empty_name.code, "invalidInput");
    let long_name = "x".repeat(65);
    let too_long = expect_error(
        core.settings_save(settings(&long_name, 8123, PasswordMode::Session))
            .await,
    );
    assert_eq!(too_long.code, "invalidInput");
    let control = expect_error(
        core.settings_save(settings("Desk\u{7}", 8123, PasswordMode::Session))
            .await,
    );
    assert_eq!(control.code, "invalidInput");

    let no_credential = expect_error(
        core.settings_save(settings("Desk", 8123, PasswordMode::Permanent))
            .await,
    );
    assert_eq!(no_credential.code, "invalidInput");
    assert!(no_credential.message.contains("permanent"));

    let saved = core
        .settings_save(settings("Desk", 8123, PasswordMode::Session))
        .await
        .unwrap();
    assert_eq!(saved.host_name, "Desk");
    assert_eq!(saved.port, 8123);
    assert!(!saved.permanent_password_configured);

    let reopened = node.reopen(test_config(RecordingSink::new()));
    let reloaded = reopened.settings_get().await.unwrap();
    assert_eq!(reloaded.host_name, "Desk");
    assert_eq!(reloaded.port, 8123);
    assert_eq!(reloaded.password_mode, PasswordMode::Session);
}

#[tokio::test(flavor = "multi_thread")]
async fn permanent_password_lifecycle() {
    let sink = RecordingSink::new();
    let node = TestNode::new("permanent", test_config(Arc::clone(&sink)));
    let core = &node.core;

    core.settings_save(settings("Desk", 8123, PasswordMode::Session))
        .await
        .unwrap();

    let short = expect_error(
        core.settings_set_permanent_password("short".to_string())
            .await,
    );
    assert_eq!(short.code, "invalidInput");
    let oversized = "p".repeat(257);
    let too_long = expect_error(core.settings_set_permanent_password(oversized).await);
    assert_eq!(too_long.code, "invalidInput");

    let password = "correct horse battery staple".to_string();
    let configured = core
        .settings_set_permanent_password(password.clone())
        .await
        .unwrap();
    assert!(configured.permanent_password_configured);
    assert_eq!(configured.password_mode, PasswordMode::Session);
    assert!(node.dir.data_dir().join("permanent-password.json").exists());

    let permanent = core
        .settings_save(settings("Desk", 8123, PasswordMode::Permanent))
        .await
        .unwrap();
    assert_eq!(permanent.password_mode, PasswordMode::Permanent);
    assert!(permanent.permanent_password_configured);

    let reopened = node.reopen(test_config(RecordingSink::new()));
    let reloaded = reopened.settings_get().await.unwrap();
    assert_eq!(reloaded.password_mode, PasswordMode::Permanent);
    assert!(reloaded.permanent_password_configured);

    let cleared = core.settings_clear_permanent_password().await.unwrap();
    assert_eq!(cleared.password_mode, PasswordMode::Approval);
    assert!(!cleared.permanent_password_configured);
    assert!(!node.dir.data_dir().join("permanent-password.json").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn saved_hosts_lifecycle() {
    let sink = RecordingSink::new();
    let node = TestNode::new("hosts", test_config(Arc::clone(&sink)));
    let core = &node.core;
    let pin = "ab".repeat(32);

    let saved = core
        .hosts_save(SavedHost {
            id: String::new(),
            label: "Home".to_string(),
            host: "10.0.0.5".to_string(),
            port: 7443,
            pin: pin.clone(),
            safety_code: String::new(),
            last_connected_at: None,
        })
        .await
        .unwrap();
    assert_eq!(saved.len(), 1);
    let entry = saved[0].clone();
    assert!(!entry.id.is_empty());
    assert_eq!(entry.pin, pin);
    assert_eq!(entry.safety_code, "ABAB-ABAB-ABAB-ABAB");

    let updated = core
        .hosts_save(SavedHost {
            id: String::new(),
            label: "Updated".to_string(),
            host: "10.0.0.5".to_string(),
            port: 7443,
            pin: pin.clone(),
            safety_code: String::new(),
            last_connected_at: Some("2024-01-01T00:00:00Z".to_string()),
        })
        .await
        .unwrap();
    assert_eq!(updated.len(), 1);
    assert_eq!(updated[0].id, entry.id);
    assert_eq!(updated[0].label, "Updated");
    assert_eq!(
        updated[0].last_connected_at.as_deref(),
        Some("2024-01-01T00:00:00Z")
    );

    let reset = core.hosts_reset_trust(entry.id.clone()).await.unwrap();
    assert_eq!(reset.len(), 1);
    assert!(reset[0].pin.is_empty());
    assert!(reset[0].safety_code.is_empty());
    assert_eq!(reset[0].label, "Updated");

    let empty_host = expect_error(
        core.hosts_save(SavedHost {
            id: String::new(),
            label: "Bad".to_string(),
            host: "   ".to_string(),
            port: 7443,
            pin: String::new(),
            safety_code: String::new(),
            last_connected_at: None,
        })
        .await,
    );
    assert_eq!(empty_host.code, "invalidInput");
    let bad_port = expect_error(
        core.hosts_save(SavedHost {
            id: String::new(),
            label: "Bad".to_string(),
            host: "10.0.0.6".to_string(),
            port: 0,
            pin: String::new(),
            safety_code: String::new(),
            last_connected_at: None,
        })
        .await,
    );
    assert_eq!(bad_port.code, "invalidInput");
    let long_label = expect_error(
        core.hosts_save(SavedHost {
            id: String::new(),
            label: "l".repeat(81),
            host: "10.0.0.6".to_string(),
            port: 7443,
            pin: String::new(),
            safety_code: String::new(),
            last_connected_at: None,
        })
        .await,
    );
    assert_eq!(long_label.code, "invalidInput");

    let opened = node.reopen(test_config(RecordingSink::new()));
    assert_eq!(opened.hosts_list().await.unwrap().len(), 1);

    let removed = core.hosts_remove(entry.id).await.unwrap();
    assert!(removed.is_empty());
    assert!(core.hosts_list().await.unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn history_clear_and_event_envelope() {
    let sink = RecordingSink::new();
    let node = TestNode::new("events", test_config(Arc::clone(&sink)));
    let core = &node.core;
    let mut rx = core.subscribe_events();

    assert!(core.history_list().await.unwrap().is_empty());
    let cleared = core.history_clear().await.unwrap();
    assert!(cleared.is_empty());

    let first = wait_event(&mut rx, "history", |event| event.kind == "history").await;
    assert_eq!(first.v, 1);
    assert!(first.seq >= 1);
    assert!(first.ts > 0);
    let session = first.session_id.clone();
    assert!(!session.is_empty());
    assert_eq!(first.payload.as_array().map(|items| items.len()), Some(0));

    let _ = core.host_reset_limiter().await.unwrap();
    let second = wait_event(&mut rx, "hostStatus", |event| event.kind == "hostStatus").await;
    assert_eq!(second.v, 1);
    assert!(second.seq > first.seq);
    assert_eq!(second.session_id, session);
    assert_eq!(
        second.payload.get("running").and_then(|v| v.as_bool()),
        Some(false)
    );
    let limiter = second
        .payload
        .get("limiter")
        .and_then(|value| value.get("locked"))
        .and_then(|value| value.as_bool());
    assert_eq!(limiter, Some(false));

    let host = core.host_get_status().await.unwrap();
    assert!(!host.running);
    assert_eq!(host.limiter.failures, 0);
    assert!(!host.limiter.locked);
}

#[tokio::test(flavor = "multi_thread")]
async fn limiter_corrupt_file_recovers_after_reset() {
    let dir = TempDir::new("limiter-corrupt");
    let paths = dir.paths();
    std::fs::create_dir_all(paths.data_dir.clone()).unwrap();
    std::fs::write(paths.data_dir.join("auth-limiter.json"), b"not-json").unwrap();
    let core = strandis_core::Core::new(paths.clone(), test_config(RecordingSink::new())).unwrap();

    let status = core.host_get_status().await.unwrap();
    assert!(status.limiter.locked);
    assert_eq!(status.limiter.retry_after_ms, 30_000);
    assert!(status.limiter.persistent_error.is_some());

    let reset = core.host_reset_limiter().await.unwrap();
    assert!(!reset.limiter.locked);
    assert_eq!(reset.limiter.failures, 0);
    assert_eq!(reset.limiter.retry_after_ms, 0);
    assert!(reset.limiter.persistent_error.is_none());

    let reopened = strandis_core::Core::new(paths, test_config(RecordingSink::new())).unwrap();
    let reloaded = reopened.host_get_status().await.unwrap();
    assert!(!reloaded.limiter.locked);
    assert_eq!(reloaded.limiter.failures, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn limiter_inconsistent_file_is_corrupt_until_reset() {
    let dir = TempDir::new("limiter-inconsistent");
    let paths = dir.paths();
    std::fs::create_dir_all(paths.data_dir.clone()).unwrap();
    std::fs::write(
        paths.data_dir.join("auth-limiter.json"),
        br#"{"failures":4}"#,
    )
    .unwrap();
    let core = strandis_core::Core::new(paths.clone(), test_config(RecordingSink::new())).unwrap();

    let status = core.host_get_status().await.unwrap();
    assert!(status.limiter.locked);
    assert_eq!(status.limiter.failures, 0);
    assert_eq!(status.limiter.retry_after_ms, 30_000);
    assert!(status.limiter.persistent_error.is_some());

    let reset = core.host_reset_limiter().await.unwrap();
    assert!(!reset.limiter.locked);
    assert_eq!(reset.limiter.failures, 0);
    assert!(reset.limiter.persistent_error.is_none());

    let reopened = strandis_core::Core::new(paths, test_config(RecordingSink::new())).unwrap();
    let reloaded = reopened.host_get_status().await.unwrap();
    assert!(!reloaded.limiter.locked);
    assert_eq!(reloaded.limiter.failures, 0);
}

#[test]
fn limiter_backoff_schedule_and_persistence() {
    assert_eq!(Limiter::delay_for(0), 0);
    assert_eq!(Limiter::delay_for(1), 1_000);
    assert_eq!(Limiter::delay_for(2), 2_000);
    assert_eq!(Limiter::delay_for(3), 4_000);
    assert_eq!(Limiter::delay_for(4), 8_000);
    assert_eq!(Limiter::delay_for(5), 16_000);
    assert_eq!(Limiter::delay_for(6), 30_000);
    assert_eq!(Limiter::delay_for(64), 30_000);

    let dir = TempDir::new("limiter-schedule");
    let data = dir.data_dir();
    std::fs::create_dir_all(&data).unwrap();
    let limiter = Limiter::load(&data);
    assert!(limiter.check(10_000).is_ok());

    let first = limiter.record_failure(10_000);
    assert_eq!(first.failures, 1);
    assert!(first.locked);
    assert_eq!(first.retry_after_ms, 1_000);
    assert_eq!(limiter.check(10_500), Err(500));
    assert!(limiter.check(11_000).is_ok());

    let second = limiter.record_failure(11_000);
    assert_eq!(second.failures, 2);
    assert_eq!(second.retry_after_ms, 2_000);
    assert_eq!(limiter.check(12_000), Err(1_000));

    let reloaded = Limiter::load(&data);
    assert_eq!(reloaded.status(12_000).failures, 2);
    assert!(reloaded.status(12_000).locked);

    let reset = limiter.reset(12_500);
    assert_eq!(reset.failures, 0);
    assert!(!reset.locked);
    assert_eq!(reset.retry_after_ms, 0);
    assert!(limiter.check(12_500).is_ok());
    assert_eq!(Limiter::load(&data).status(12_500).failures, 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn network_diagnostics_use_injected_addresses() {
    let sink = RecordingSink::new();
    let mut config = test_config(Arc::clone(&sink));
    config.local_addresses = Some(Arc::new(|| {
        vec!["192.168.1.10".to_string(), "127.0.0.1".to_string()]
    }));
    let node = TestNode::new("network", config);
    let diagnostics = node.core.network_diagnostics().await.unwrap();
    assert_eq!(diagnostics.adapters.len(), 1);
    assert_eq!(diagnostics.adapters[0].name, "injected");
    assert_eq!(
        diagnostics.adapters[0].ipv4,
        vec!["192.168.1.10".to_string(), "127.0.0.1".to_string()]
    );
    assert!(diagnostics.adapters[0].is_up);
    assert!(!diagnostics.default_route_is_tun);
    assert!(diagnostics.warning.is_none());

    let host = node.core.host_get_status().await.unwrap();
    assert_eq!(host.addresses, diagnostics.adapters[0].ipv4);
    let invite = host.invite.expect("invite available");
    assert!(invite.starts_with("strandis://192.168.1.10:7443?fp="));
    let pin = host.pin.expect("pin available");
    assert_eq!(pin.len(), 64);
    assert!(host.safety_code.is_some());
}
