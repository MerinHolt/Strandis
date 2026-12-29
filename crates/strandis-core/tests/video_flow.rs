//! Video stream ordering, JPEG delivery and configureStream effective math.

mod support;

use std::sync::Arc;
use std::time::Duration;
use strandis_core::{ClientPhase, EffectiveStream, StreamConfig, StreamStateName};
use support::*;

fn jpeg_dimensions(jpeg: &[u8]) -> Option<(u16, u16)> {
    if jpeg.len() < 4 || jpeg[0] != 0xFF || jpeg[1] != 0xD8 {
        return None;
    }
    let mut index = 0usize;
    while index + 9 <= jpeg.len() {
        if jpeg[index] == 0xFF && matches!(jpeg[index + 1], 0xC0..=0xC2) {
            let height = u16::from_be_bytes([jpeg[index + 5], jpeg[index + 6]]);
            let width = u16::from_be_bytes([jpeg[index + 7], jpeg[index + 8]]);
            return Some((width, height));
        }
        index += 1;
    }
    None
}

struct IdleSource;

impl strandis_core::FrameSource for IdleSource {
    fn next_frame(&mut self, timeout: Duration) -> Result<Option<strandis_core::RawFrame>, String> {
        std::thread::sleep(timeout);
        Ok(None)
    }

    fn shutdown(&mut self) {}
}

fn idle_frame_source() -> strandis_core::FrameSourceFactory {
    Arc::new(|| Ok(Box::new(IdleSource) as Box<dyn strandis_core::FrameSource>))
}

async fn wait_for_video_dims(
    rx: &mut tokio::sync::mpsc::UnboundedReceiver<Vec<u8>>,
    expected: (u16, u16),
) -> Vec<u8> {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        assert!(
            !remaining.is_zero(),
            "timed out waiting for video {expected:?}"
        );
        let message = tokio::time::timeout(remaining, rx.recv())
            .await
            .expect("video message timeout")
            .expect("video sink open");
        if message.len() <= 8 {
            continue;
        }
        let jpeg = &message[8..];
        if jpeg_dimensions(jpeg) == Some(expected) {
            return message;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn video_frames_arrive_after_stream_state_as_timestamped_jpeg() {
    let mut host_config = test_config(RecordingSink::new());
    host_config.frame_source = Some(synthetic_frame_source(640, 360));
    let host_node = TestNode::new("video-host", host_config);
    let client_node = TestNode::new("video-client", test_config(RecordingSink::new()));
    let host = &host_node.core;
    let client = &client_node.core;
    let port = free_port().await;

    let (sender, mut receiver) = tokio::sync::mpsc::unbounded_channel::<Vec<u8>>();
    client
        .client_subscribe_video(Arc::new(move |message: Vec<u8>| {
            let _ = sender.send(message);
        }))
        .await
        .unwrap();

    save_settings(
        host,
        "Video Host",
        port,
        strandis_core::PasswordMode::Session,
    )
    .await;
    let started = host.host_start().await.unwrap();
    let password = started.session_password.clone().expect("session password");

    let confirmed = connect_first_trust(client, port, "Video Client").await;
    assert_eq!(confirmed.phase, ClientPhase::AwaitingPassword);
    client.client_submit_auth(password).await.unwrap();
    wait_client(client, "video active", |status| {
        status.phase == ClientPhase::Active
    })
    .await;
    let running = wait_client(client, "stream running", |status| {
        status.stream_state == Some(StreamStateName::Running) && status.effective.is_some()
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

    let request = StreamConfig {
        max_width: 640,
        max_fps: 5,
        quality: 40,
    };
    client.client_configure_stream(request).await.unwrap();
    wait_client(client, "640 stream", |status| {
        status.effective
            == Some(EffectiveStream {
                width: 640,
                height: 360,
                fps: 5,
                quality: 40,
            })
    })
    .await;
    let status = client.client_get_status().await.unwrap();
    assert_eq!(status.stream_state, Some(StreamStateName::Running));
    assert!(status.error.is_none());

    let message = wait_for_video_dims(&mut receiver, (640, 360)).await;
    assert!(message.len() > 16);
    let micros = u64::from_le_bytes([
        message[0], message[1], message[2], message[3], message[4], message[5], message[6],
        message[7],
    ]);
    assert!(micros > 0);
    let jpeg = &message[8..];
    assert_eq!(&jpeg[..2], &[0xFF, 0xD8]);
    assert_eq!(jpeg_dimensions(jpeg), Some((640, 360)));
    assert_eq!(
        client.client_get_status().await.unwrap().phase,
        ClientPhase::Active
    );

    client.client_disconnect().await.unwrap();
    wait_host(host, "video released", |status| status.session_id.is_none()).await;
    host.host_stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn configure_stream_validates_and_clamps_without_upscaling() {
    let mut host_config = test_config(RecordingSink::new());
    host_config.frame_source = Some(idle_frame_source());
    let host_node = TestNode::new("stream-math-host", host_config);
    let client_node = TestNode::new("stream-math-client", test_config(RecordingSink::new()));
    let host = &host_node.core;
    let client = &client_node.core;
    let port = free_port().await;

    save_settings(
        host,
        "Math Host",
        port,
        strandis_core::PasswordMode::Session,
    )
    .await;
    let started = host.host_start().await.unwrap();
    let password = started.session_password.clone().expect("session password");
    let confirmed = connect_first_trust(client, port, "Math Client").await;
    assert_eq!(confirmed.phase, ClientPhase::AwaitingPassword);
    client.client_submit_auth(password).await.unwrap();
    wait_client(client, "math active", |status| {
        status.phase == ClientPhase::Active
    })
    .await;

    let invalid = [
        StreamConfig {
            max_width: 641,
            max_fps: 15,
            quality: 55,
        },
        StreamConfig {
            max_width: 638,
            max_fps: 15,
            quality: 55,
        },
        StreamConfig {
            max_width: 2562,
            max_fps: 15,
            quality: 55,
        },
        StreamConfig {
            max_width: 1280,
            max_fps: 4,
            quality: 55,
        },
        StreamConfig {
            max_width: 1280,
            max_fps: 25,
            quality: 55,
        },
        StreamConfig {
            max_width: 1280,
            max_fps: 15,
            quality: 39,
        },
        StreamConfig {
            max_width: 1280,
            max_fps: 15,
            quality: 86,
        },
    ];
    for config in invalid {
        let error = expect_error(client.client_configure_stream(config).await);
        assert_eq!(error.code, "invalidInput", "config {config:?}");
    }

    let cases = [
        (
            StreamConfig {
                max_width: 2560,
                max_fps: 24,
                quality: 85,
            },
            EffectiveStream {
                width: 1920,
                height: 1080,
                fps: 24,
                quality: 85,
            },
        ),
        (
            StreamConfig {
                max_width: 1000,
                max_fps: 10,
                quality: 50,
            },
            EffectiveStream {
                width: 1000,
                height: 562,
                fps: 10,
                quality: 50,
            },
        ),
        (
            StreamConfig {
                max_width: 640,
                max_fps: 5,
                quality: 40,
            },
            EffectiveStream {
                width: 640,
                height: 360,
                fps: 5,
                quality: 40,
            },
        ),
    ];
    for (request, expected) in cases {
        client.client_configure_stream(request).await.unwrap();
        let status = wait_client(client, "effective update", |status| {
            status.effective == Some(expected)
        })
        .await;
        assert_eq!(status.stream, Some(request));
        assert_eq!(status.stream_state, Some(StreamStateName::Running));
    }

    client.client_disconnect().await.unwrap();
    wait_host(host, "math released", |status| status.session_id.is_none()).await;
    host.host_stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn host_without_frame_source_reports_error_stream_state() {
    let host_node = TestNode::new("no-source-host", test_config(RecordingSink::new()));
    let client_node = TestNode::new("no-source-client", test_config(RecordingSink::new()));
    let host = &host_node.core;
    let client = &client_node.core;
    let port = free_port().await;

    save_settings(
        host,
        "No Source Host",
        port,
        strandis_core::PasswordMode::Session,
    )
    .await;
    let started = host.host_start().await.unwrap();
    let password = started.session_password.expect("session password");
    let confirmed = connect_first_trust(client, port, "No Source Client").await;
    assert_eq!(confirmed.phase, ClientPhase::AwaitingPassword);
    client.client_submit_auth(password).await.unwrap();
    let status = wait_client(client, "stream error", |status| {
        status.stream_state == Some(StreamStateName::Error)
    })
    .await;
    assert_ne!(status.stream_state, Some(StreamStateName::Running));
    assert!(status.stream_reason.is_some());
    assert_eq!(
        status.effective,
        Some(EffectiveStream {
            width: 1600,
            height: 900,
            fps: 15,
            quality: 55,
        })
    );

    client.client_disconnect().await.unwrap();
    wait_host(host, "no-source released", |status| {
        status.session_id.is_none()
    })
    .await;
    host.host_stop().await.unwrap();
}
