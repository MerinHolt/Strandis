//! Input mapping, coalescing, text splitting, validation and release-all paths.

mod support;

use std::sync::Arc;
use std::time::Duration;
use strandis_core::{ClientPhase, InputEvent, KeyActionKind, PointerButtonKind};
use support::*;

fn expected_pixel(coord: u16, extent: i32) -> i32 {
    ((i64::from(coord) * (i64::from(extent) - 1) + 32767) / 65535) as i32
}

async fn active_pair(
    tag: &str,
    timings: strandis_core::Timings,
) -> (TestNode, TestNode, Arc<RecordingSink>) {
    let host_sink = RecordingSink::new();
    let mut host_config = test_config(Arc::clone(&host_sink));
    host_config.timings = timings.clone();
    host_config.frame_source = Some(synthetic_frame_source(640, 360));
    let mut client_config = test_config(RecordingSink::new());
    client_config.timings = timings;
    let host_node = TestNode::new(&format!("{tag}-host"), host_config);
    let client_node = TestNode::new(&format!("{tag}-client"), client_config);
    let host = &host_node.core;
    let client = &client_node.core;
    let port = free_port().await;
    save_settings(
        host,
        "Input Host",
        port,
        strandis_core::PasswordMode::Session,
    )
    .await;
    let started = host.host_start().await.unwrap();
    let password = started.session_password.expect("session password");
    let confirmed = connect_first_trust(client, port, "Input Client").await;
    assert_eq!(confirmed.phase, ClientPhase::AwaitingPassword);
    client.client_submit_auth(password).await.unwrap();
    wait_client(client, "input active", |status| {
        status.phase == ClientPhase::Active
    })
    .await;
    wait_client(client, "stream running", |status| {
        status.stream_state == Some(strandis_core::StreamStateName::Running)
    })
    .await;
    (host_node, client_node, host_sink)
}

#[tokio::test(flavor = "multi_thread")]
async fn coalesces_moves_maps_inputs_and_splits_text() {
    let timings = strandis_core::Timings {
        pointer_move_interval: Duration::from_millis(200),
        ..strandis_core::Timings::default()
    };
    let (host_node, client_node, host_sink) = active_pair("coalesce", timings).await;
    let host = &host_node.core;
    let client = &client_node.core;

    let moves = [
        (1000u16, 1000u16),
        (2000, 2000),
        (3000, 3000),
        (32768, 32768),
        (16384, 49152),
    ];
    let events: Vec<InputEvent> = moves
        .iter()
        .map(|(x, y)| InputEvent::PointerMove { x: *x, y: *y })
        .collect();
    client.client_send_input(events).await.unwrap();
    let first = Recorded::Move {
        px: expected_pixel(1000, 1920),
        py: expected_pixel(1000, 1080),
    };
    let last = Recorded::Move {
        px: expected_pixel(16384, 1920),
        py: expected_pixel(49152, 1080),
    };
    wait_sink(&host_sink, "coalesced final move", |events| {
        events.contains(&last)
    })
    .await;
    let snapshot = host_sink.snapshot();
    let recorded_moves: Vec<Recorded> = snapshot
        .into_iter()
        .filter(|event| matches!(event, Recorded::Move { .. }))
        .collect();
    assert_eq!(recorded_moves, vec![first, last]);

    host_sink.clear();
    client
        .client_send_input(vec![InputEvent::PointerButton {
            x: 0,
            y: 0,
            button: PointerButtonKind::Left,
            pressed: true,
        }])
        .await
        .unwrap();
    client
        .client_send_input(vec![
            InputEvent::PointerButton {
                x: 0,
                y: 0,
                button: PointerButtonKind::Left,
                pressed: true,
            },
            InputEvent::Wheel {
                x: 0,
                y: 0,
                delta_x: 120,
                delta_y: -240,
            },
        ])
        .await
        .unwrap();
    wait_sink(&host_sink, "button and wheel", |events| {
        events.contains(&Recorded::Wheel { dx: 120, dy: -240 })
    })
    .await;
    let snapshot = host_sink.snapshot();
    assert_eq!(
        snapshot
            .iter()
            .filter(|event| matches!(event, Recorded::Button { .. }))
            .count(),
        1
    );
    assert!(snapshot.contains(&Recorded::Move { px: 0, py: 0 }));
    assert!(snapshot.contains(&Recorded::Button {
        button: PointerButtonKind::Left,
        pressed: true,
    }));

    host_sink.clear();
    let mapped = strandis_protocol::key_to_vk("KeyA").expect("KeyA mapping");
    client
        .client_send_input(vec![
            InputEvent::Key {
                code: "KeyA".to_string(),
                action: KeyActionKind::Down,
            },
            InputEvent::Key {
                code: "KeyA".to_string(),
                action: KeyActionKind::Up,
            },
        ])
        .await
        .unwrap();
    wait_sink(&host_sink, "key mapping", |events| {
        events.contains(&Recorded::Key {
            vk: mapped.vk,
            extended: mapped.extended,
            up: true,
        })
    })
    .await;
    let snapshot = host_sink.snapshot();
    assert!(snapshot.contains(&Recorded::Key {
        vk: mapped.vk,
        extended: mapped.extended,
        up: false,
    }));

    host_sink.clear();
    let paragraph = "The quick brown fox jumps over the lazy dog. ".repeat(70);
    client
        .client_send_input(vec![InputEvent::Text {
            text: paragraph.clone(),
        }])
        .await
        .unwrap();
    let collected = wait_sink(&host_sink, "split text", |events| {
        let total: usize = events
            .iter()
            .filter_map(|event| match event {
                Recorded::Text(text) => Some(text.len()),
                _ => None,
            })
            .sum();
        total >= paragraph.len()
    })
    .await;
    let chunks: Vec<String> = collected
        .into_iter()
        .filter_map(|event| match event {
            Recorded::Text(text) => Some(text),
            _ => None,
        })
        .collect();
    assert!(chunks.len() > 1);
    assert!(chunks.iter().all(|chunk| chunk.len() <= 1024));
    assert_eq!(chunks.concat(), paragraph);

    let invalid_wheel = expect_error(
        client
            .client_send_input(vec![InputEvent::Wheel {
                x: 0,
                y: 0,
                delta_x: 1201,
                delta_y: 0,
            }])
            .await,
    );
    assert_eq!(invalid_wheel.code, "invalidInput");
    let invalid_key = expect_error(
        client
            .client_send_input(vec![InputEvent::Key {
                code: "bad-key!".to_string(),
                action: KeyActionKind::Down,
            }])
            .await,
    );
    assert_eq!(invalid_key.code, "invalidInput");
    let empty_text = expect_error(
        client
            .client_send_input(vec![InputEvent::Text {
                text: String::new(),
            }])
            .await,
    );
    assert_eq!(empty_text.code, "invalidInput");
    client.client_send_input(Vec::new()).await.unwrap();

    client.client_disconnect().await.unwrap();
    host.host_stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn held_inputs_release_on_control_disable_disconnect_and_stop() {
    let host_sink = RecordingSink::new();
    let host_node = TestNode::new("release-host", test_config(Arc::clone(&host_sink)));
    let client_node = TestNode::new("release-client", test_config(RecordingSink::new()));
    let host = &host_node.core;
    let client = &client_node.core;
    let port = free_port().await;

    save_settings(
        host,
        "Release Host",
        port,
        strandis_core::PasswordMode::Session,
    )
    .await;
    let started = host.host_start().await.unwrap();
    let password = started.session_password.clone().expect("session password");
    let confirmed = connect_first_trust(client, port, "Release Client").await;
    assert_eq!(confirmed.phase, ClientPhase::AwaitingPassword);
    let saved_id = confirmed.saved_host_id.clone().expect("saved host");
    client.client_submit_auth(password.clone()).await.unwrap();
    wait_client(client, "release active", |status| {
        status.phase == ClientPhase::Active
    })
    .await;

    let shift = strandis_protocol::key_to_vk("ShiftLeft").expect("ShiftLeft mapping");
    let key_b = strandis_protocol::key_to_vk("KeyB").expect("KeyB mapping");
    let key_c = strandis_protocol::key_to_vk("KeyC").expect("KeyC mapping");
    client
        .client_send_input(vec![
            InputEvent::Key {
                code: "ShiftLeft".to_string(),
                action: KeyActionKind::Down,
            },
            InputEvent::PointerButton {
                x: 0,
                y: 0,
                button: PointerButtonKind::Right,
                pressed: true,
            },
        ])
        .await
        .unwrap();
    wait_sink(&host_sink, "held shift and right", |events| {
        events.contains(&Recorded::Key {
            vk: shift.vk,
            extended: shift.extended,
            up: false,
        }) && events.contains(&Recorded::Button {
            button: PointerButtonKind::Right,
            pressed: true,
        })
    })
    .await;

    host_sink.clear();
    host.host_set_control(false).await.unwrap();
    wait_client(client, "control disabled", |status| {
        status.permissions.map(|p| p.control) == Some(false)
    })
    .await;
    wait_sink(&host_sink, "control release", |events| {
        events.contains(&Recorded::Key {
            vk: shift.vk,
            extended: shift.extended,
            up: true,
        }) && events.contains(&Recorded::Button {
            button: PointerButtonKind::Right,
            pressed: false,
        })
    })
    .await;

    host.host_set_control(true).await.unwrap();
    wait_client(client, "control restored", |status| {
        status.permissions.map(|p| p.control) == Some(true)
    })
    .await;
    host_sink.clear();
    client
        .client_send_input(vec![
            InputEvent::Key {
                code: "KeyB".to_string(),
                action: KeyActionKind::Down,
            },
            InputEvent::PointerButton {
                x: 0,
                y: 0,
                button: PointerButtonKind::Left,
                pressed: true,
            },
        ])
        .await
        .unwrap();
    wait_sink(&host_sink, "held before disconnect", |events| {
        events.contains(&Recorded::Key {
            vk: key_b.vk,
            extended: key_b.extended,
            up: false,
        }) && events.contains(&Recorded::Button {
            button: PointerButtonKind::Left,
            pressed: true,
        })
    })
    .await;
    host_sink.clear();
    client.client_disconnect().await.unwrap();
    wait_sink(&host_sink, "disconnect release", |events| {
        events.contains(&Recorded::Key {
            vk: key_b.vk,
            extended: key_b.extended,
            up: true,
        }) && events.contains(&Recorded::Button {
            button: PointerButtonKind::Left,
            pressed: false,
        })
    })
    .await;
    wait_host(host, "released after disconnect", |status| {
        status.session_id.is_none()
    })
    .await;

    client
        .client_connect("127.0.0.1".to_string(), port, None, Some(saved_id), None)
        .await
        .unwrap();
    wait_client(client, "saved reconnect password", |status| {
        status.phase == ClientPhase::AwaitingPassword
    })
    .await;
    client.client_submit_auth(password).await.unwrap();
    wait_client(client, "second active", |status| {
        status.phase == ClientPhase::Active
    })
    .await;
    host_sink.clear();
    client
        .client_send_input(vec![InputEvent::Key {
            code: "KeyC".to_string(),
            action: KeyActionKind::Down,
        }])
        .await
        .unwrap();
    wait_sink(&host_sink, "held before stop", |events| {
        events.contains(&Recorded::Key {
            vk: key_c.vk,
            extended: key_c.extended,
            up: false,
        })
    })
    .await;
    host_sink.clear();
    host.host_stop().await.unwrap();
    wait_sink(&host_sink, "stop release", |events| {
        events.contains(&Recorded::Key {
            vk: key_c.vk,
            extended: key_c.extended,
            up: true,
        })
    })
    .await;
    client.client_disconnect().await.unwrap();
}
