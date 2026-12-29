//! Immediate reconnect after a clean disconnect must never observe a busy host.

mod support;

use strandis_core::{ClientPhase, ClientStatus, PasswordMode};
use support::*;

#[tokio::test(flavor = "multi_thread")]
async fn immediate_reconnect_after_disconnect_is_never_busy() {
    let host_node = TestNode::new("reconnect-cycle-host", test_config(RecordingSink::new()));
    let client_node = TestNode::new("reconnect-cycle-client", test_config(RecordingSink::new()));
    let host = &host_node.core;
    let client = &client_node.core;
    let port = free_port().await;

    save_settings(host, "Cycle Host", port, PasswordMode::Session).await;
    let started = host.host_start().await.unwrap();
    let password = started.session_password.clone().expect("session password");

    let confirmed = connect_first_trust(client, port, "Cycle Client").await;
    let saved_id = confirmed.saved_host_id.clone().expect("saved host id");
    client.client_submit_auth(password.clone()).await.unwrap();
    wait_client(client, "initial active", |status| {
        status.phase == ClientPhase::Active
    })
    .await;

    for cycle in 0..8 {
        let disconnected = client.client_disconnect().await.unwrap();
        assert_eq!(disconnected, ClientStatus::default());
        let host_status = host.host_get_status().await.unwrap();
        assert!(
            host_status.session_id.is_none() && host_status.controller_name.is_none(),
            "cycle {cycle}: host still owns a session after clean disconnect"
        );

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
        wait_client(client, "reconnect awaiting password", |status| {
            status.phase == ClientPhase::AwaitingPassword
        })
        .await;
        client.client_submit_auth(password.clone()).await.unwrap();
        let active = wait_client(client, "reconnect active", |status| {
            status.phase == ClientPhase::Active
        })
        .await;
        assert!(
            active.error.is_none(),
            "cycle {cycle}: reconnect reported an error: {:?}",
            active.error
        );
    }

    client.client_disconnect().await.unwrap();
    host.host_stop().await.unwrap();
}
