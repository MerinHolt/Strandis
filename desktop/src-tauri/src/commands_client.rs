//! Client-side commands of the renderer IPC contract, including the binary
//! video channel.

use std::sync::Arc;

use strandis_core::{ClientStatus, Core, InputEvent, StrandisError, StreamConfig, VideoSink};
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::State;

#[tauri::command]
pub async fn client_get_status(core: State<'_, Arc<Core>>) -> Result<ClientStatus, StrandisError> {
    core.client_get_status().await
}

/// `saved_host_id` maps to the renderer key `savedHostId` via Tauri's default
/// camelCase argument renaming.
#[tauri::command]
pub async fn client_connect(
    core: State<'_, Arc<Core>>,
    host: String,
    port: u16,
    pin: Option<String>,
    saved_host_id: Option<String>,
    label: Option<String>,
) -> Result<ClientStatus, StrandisError> {
    core.client_connect(host, port, pin, saved_host_id, label)
        .await
}

/// `save_pin` maps to the renderer key `savePin` via Tauri's default camelCase
/// argument renaming.
#[tauri::command]
pub async fn client_confirm_trust(
    core: State<'_, Arc<Core>>,
    accept: bool,
    save_pin: bool,
    label: Option<String>,
    password: Option<String>,
) -> Result<ClientStatus, StrandisError> {
    core.client_confirm_trust(accept, save_pin, label, password)
        .await
}

#[tauri::command]
pub async fn client_submit_auth(
    core: State<'_, Arc<Core>>,
    password: String,
) -> Result<ClientStatus, StrandisError> {
    core.client_submit_auth(password).await
}

#[tauri::command]
pub async fn client_cancel_connect(
    core: State<'_, Arc<Core>>,
) -> Result<ClientStatus, StrandisError> {
    core.client_cancel_connect().await
}

#[tauri::command]
pub async fn client_disconnect(core: State<'_, Arc<Core>>) -> Result<ClientStatus, StrandisError> {
    core.client_disconnect().await
}

#[tauri::command]
pub async fn client_send_input(
    core: State<'_, Arc<Core>>,
    events: Vec<InputEvent>,
) -> Result<(), StrandisError> {
    core.client_send_input(events).await
}

fn build_stream_config(max_width: u16, max_fps: u8, quality: u8) -> StreamConfig {
    StreamConfig {
        max_width,
        max_fps,
        quality,
    }
}

/// `max_width` / `max_fps` map to the renderer keys `maxWidth` / `maxFps` via
/// Tauri's default camelCase argument renaming.
#[tauri::command]
pub async fn client_configure_stream(
    core: State<'_, Arc<Core>>,
    max_width: u16,
    max_fps: u8,
    quality: u8,
) -> Result<(), StrandisError> {
    let config = build_stream_config(max_width, max_fps, quality);
    core.client_configure_stream(config).await
}

/// Wraps the IPC channel in the core's `VideoSink` callback. Each message is
/// forwarded as raw bytes: `[8-byte LE unix micros][JPEG]`.
fn video_sink(channel: Channel<InvokeResponseBody>) -> VideoSink {
    Arc::new(move |bytes: Vec<u8>| {
        let _ = channel.send(InvokeResponseBody::Raw(bytes));
    })
}

#[tauri::command]
pub async fn client_subscribe_video(
    core: State<'_, Arc<Core>>,
    channel: Channel<InvokeResponseBody>,
) -> Result<(), StrandisError> {
    core.client_subscribe_video(video_sink(channel)).await
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    #[test]
    fn stream_config_maps_renderer_arguments() {
        let config = build_stream_config(1280, 15, 55);
        assert_eq!(config.max_width, 1280);
        assert_eq!(config.max_fps, 15);
        assert_eq!(config.quality, 55);
        assert!(config.validate().is_ok());
    }

    #[test]
    fn video_sink_forwards_raw_bytes_to_the_channel() {
        let received: Arc<Mutex<Vec<Vec<u8>>>> = Arc::new(Mutex::new(Vec::new()));
        let sink_slot = Arc::clone(&received);
        let channel = Channel::new(move |body| {
            if let InvokeResponseBody::Raw(bytes) = body {
                if let Ok(mut guard) = sink_slot.lock() {
                    guard.push(bytes);
                }
            }
            Ok(())
        });

        let sink = video_sink(channel);
        sink(vec![1, 2, 3]);
        sink(vec![4, 5]);

        let guard = received.lock().expect("video sink test lock");
        assert_eq!(guard.len(), 2);
        assert_eq!(guard[0], vec![1, 2, 3]);
        assert_eq!(guard[1], vec![4, 5]);
    }
}
