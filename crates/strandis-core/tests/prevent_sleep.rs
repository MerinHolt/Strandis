//! Sleep-prevention setting round-trip across save, load and password changes.

mod support;

use std::sync::Arc;
use strandis_core::{PasswordMode, Settings};
use support::*;

#[tokio::test(flavor = "multi_thread")]
async fn prevent_sleep_round_trips_and_survives_password_changes() {
    let sink = RecordingSink::new();
    let node = TestNode::new("prevent-sleep", test_config(Arc::clone(&sink)));
    let core = &node.core;

    let initial = core.settings_get().await.unwrap();
    assert!(initial.prevent_sleep);

    let desired = Settings {
        host_name: "Desk".to_string(),
        port: 8123,
        password_mode: PasswordMode::Session,
        permanent_password_configured: false,
        prevent_sleep: false,
    };
    let saved = core.settings_save(desired).await.unwrap();
    assert!(!saved.prevent_sleep);

    let configured = core
        .settings_set_permanent_password("correct horse battery staple".to_string())
        .await
        .unwrap();
    assert!(!configured.prevent_sleep);

    let cleared = core.settings_clear_permanent_password().await.unwrap();
    assert!(!cleared.prevent_sleep);

    let reopened = node.reopen(test_config(RecordingSink::new()));
    assert!(!reopened.settings_get().await.unwrap().prevent_sleep);
}
