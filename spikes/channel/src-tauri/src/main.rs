//! Strandis Wave 0 spike: Tauri v2 `Channel<InvokeResponseBody>` -> canvas.
//!
//! Flow:
//!   1. the UI calls `spike_config` / `clock_now` and then `start_stream`;
//!   2. `start_stream` spawns a paced encoder thread that pushes
//!      `[u64 LE sendUnixMicros][JPEG]` raw chunks through the channel;
//!   3. the UI measures receive/decode/draw/rAF-paint timings and calls
//!      `report_stats` with a JSON string;
//!   4. `report_stats` merges Rust-side stats, writes `RESULTS.json`, prints a
//!      one-line summary and exits the app with code 0 (ok) or 1 (error).
//!
//! A watchdog thread guarantees the process terminates with code 2 and a
//! timeout report if the UI never reports (for example if the webview fails).

mod pattern;
mod report;
mod stream;

use std::any::Any;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;
use tauri::ipc::{Channel, InvokeResponseBody};
use tauri::{AppHandle, Manager, State};

use crate::stream::{now_unix_micros, run_stream, StreamOutcome, StreamRequest};

const REPORT_TIMEOUT: Duration = Duration::from_secs(90);
const DEFAULT_WIDTH: u32 = 1600;
const DEFAULT_HEIGHT: u32 = 900;
const DEFAULT_FPS: u32 = 20;
const DEFAULT_FRAMES: u32 = 240;
const DEFAULT_QUALITY: u32 = 55;

#[derive(Default)]
struct SpikeState {
    outcome: Mutex<Option<StreamOutcome>>,
    started: Arc<AtomicBool>,
    reported: Arc<AtomicBool>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SpikeConfig {
    width: u32,
    height: u32,
    fps: u32,
    frames: u32,
    quality: u8,
    warmup: u32,
    tauri_version: &'static str,
}

fn env_u32(name: &str, default: u32) -> Result<u32, String> {
    match std::env::var(name) {
        Ok(raw) if !raw.trim().is_empty() => raw
            .trim()
            .parse::<u32>()
            .map_err(|error| format!("{name} must be an unsigned integer: {error}")),
        _ => Ok(default),
    }
}

/// Validates stream parameters on the privileged side of the IPC boundary.
fn validate_params(
    width: u32,
    height: u32,
    fps: u32,
    frames: u32,
    quality: u32,
) -> Result<(), String> {
    if !(64..=3840).contains(&width) || !(64..=2160).contains(&height) {
        return Err(format!("dimensions out of range: {width}x{height}"));
    }
    if !width.is_multiple_of(2) || !height.is_multiple_of(2) {
        return Err(format!(
            "dimensions must be even for 4:2:0 JPEG: {width}x{height}"
        ));
    }
    if !(1..=60).contains(&fps) {
        return Err(format!("fps out of range 1..=60: {fps}"));
    }
    if !(1..=10_000).contains(&frames) {
        return Err(format!("frames out of range 1..=10000: {frames}"));
    }
    if !(1..=100).contains(&quality) {
        return Err(format!("quality out of range 1..=100: {quality}"));
    }
    Ok(())
}

fn load_config() -> Result<SpikeConfig, String> {
    let width = env_u32("STRANDIS_SPIKE_WIDTH", DEFAULT_WIDTH)?;
    let height = env_u32("STRANDIS_SPIKE_HEIGHT", DEFAULT_HEIGHT)?;
    let fps = env_u32("STRANDIS_SPIKE_FPS", DEFAULT_FPS)?;
    let frames = env_u32("STRANDIS_SPIKE_FRAMES", DEFAULT_FRAMES)?;
    let quality = env_u32("STRANDIS_SPIKE_QUALITY", DEFAULT_QUALITY)?;
    validate_params(width, height, fps, frames, quality)?;
    Ok(SpikeConfig {
        width,
        height,
        fps,
        frames,
        quality: quality as u8,
        warmup: stream::WARMUP_FRAMES,
        tauri_version: tauri::VERSION,
    })
}

fn panic_message(payload: Box<dyn Any + Send>) -> String {
    payload
        .downcast_ref::<&str>()
        .map(|message| (*message).to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown panic payload".to_string())
}

#[tauri::command]
fn clock_now() -> u64 {
    now_unix_micros()
}

#[tauri::command]
fn spike_config() -> Result<SpikeConfig, String> {
    load_config()
}

#[tauri::command]
fn start_stream(
    app: AppHandle,
    channel: Channel<InvokeResponseBody>,
    frames: u32,
    width: u32,
    height: u32,
    fps: u32,
    quality: u8,
) -> Result<(), String> {
    validate_params(width, height, fps, frames, u32::from(quality))?;

    let started_flag = app.state::<SpikeState>().started.clone();
    if started_flag.swap(true, Ordering::SeqCst) {
        return Err("stream already started".to_string());
    }

    let request = StreamRequest {
        frames,
        width,
        height,
        fps,
        quality,
    };

    let spawn_result = std::thread::Builder::new()
        .name("strandis-spike-stream".to_string())
        .spawn(move || {
            let state = app.state::<SpikeState>();
            let notifier = channel.clone();
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                run_stream(channel, &request)
            }));
            match outcome {
                Ok(outcome) => {
                    let failure = outcome.send_error.clone();
                    if let Ok(mut slot) = state.outcome.lock() {
                        *slot = Some(outcome);
                    }
                    if let Some(message) = failure {
                        let body = serde_json::json!({ "type": "error", "message": message });
                        let _ = notifier.send(InvokeResponseBody::Json(body.to_string()));
                    }
                }
                Err(payload) => {
                    let message = panic_message(payload);
                    let body = serde_json::json!({
                        "type": "error",
                        "message": format!("stream thread panicked: {message}"),
                    });
                    let _ = notifier.send(InvokeResponseBody::Json(body.to_string()));
                }
            }
        });

    if let Err(error) = spawn_result {
        started_flag.store(false, Ordering::SeqCst);
        return Err(format!("failed to spawn stream thread: {error}"));
    }
    Ok(())
}

#[tauri::command]
fn report_stats(
    app: AppHandle,
    payload: String,
    state: State<'_, SpikeState>,
) -> Result<String, String> {
    let out_path = report::resolve_out_path();
    state.reported.store(true, Ordering::SeqCst);

    let (status, mut document) = match serde_json::from_str::<Value>(&payload) {
        Ok(value) if value.is_object() => {
            let status = value
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("error")
                .to_string();
            (status, value)
        }
        Ok(value) => (
            "error".to_string(),
            serde_json::json!({
                "status": "error",
                "error": "report payload is not a JSON object",
                "payload": value,
            }),
        ),
        Err(error) => (
            "error".to_string(),
            serde_json::json!({
                "status": "error",
                "error": format!("report payload is not valid JSON: {error}"),
            }),
        ),
    };

    let outcome = state.outcome.lock().ok().and_then(|mut slot| slot.take());
    let rust_stats = outcome
        .as_ref()
        .map(report::build_rust_stats)
        .unwrap_or(Value::Null);
    if let Some(object) = document.as_object_mut() {
        object.insert("rust".to_string(), rust_stats);
        object.insert("meta".to_string(), report::build_meta(&out_path));
    }

    report::write_json(&out_path, &document)?;
    println!("{}", report::summary_line(&document, &out_path));

    let exit_code: i32 = if status == "ok" { 0 } else { 1 };
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        app.exit(exit_code);
    });
    Ok(out_path.display().to_string())
}

fn write_timeout_report(out_path: &Path) {
    let document = serde_json::json!({
        "status": "timeout",
        "error": format!("no report_stats received within {} s", REPORT_TIMEOUT.as_secs()),
        "meta": report::build_meta(out_path),
    });
    if let Err(error) = report::write_json(out_path, &document) {
        eprintln!("[strandis-channel-spike] watchdog could not write report: {error}");
    }
    eprintln!(
        "[strandis-channel-spike] TIMEOUT: no report_stats within {} s; exiting with code 2",
        REPORT_TIMEOUT.as_secs()
    );
}

fn spawn_watchdog(reported: Arc<AtomicBool>, out_path: PathBuf) {
    let spawn_result = std::thread::Builder::new()
        .name("strandis-spike-watchdog".to_string())
        .spawn(move || {
            let deadline = Instant::now() + REPORT_TIMEOUT;
            while Instant::now() < deadline {
                if reported.load(Ordering::SeqCst) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(250));
            }
            if reported.load(Ordering::SeqCst) {
                return;
            }
            write_timeout_report(&out_path);
            std::process::exit(2);
        });
    if let Err(error) = spawn_result {
        eprintln!("[strandis-channel-spike] failed to spawn watchdog thread: {error}");
    }
}

fn main() {
    let out_path = report::resolve_out_path();
    println!(
        "[strandis-channel-spike] starting (tauri {}), report path: {}",
        tauri::VERSION,
        out_path.display()
    );

    let setup_out_path = out_path.clone();
    let build_result = tauri::Builder::default()
        .manage(SpikeState::default())
        .invoke_handler(tauri::generate_handler![
            clock_now,
            spike_config,
            start_stream,
            report_stats
        ])
        .setup(move |app| {
            let reported = app.state::<SpikeState>().reported.clone();
            spawn_watchdog(reported, setup_out_path);
            Ok(())
        })
        .build(tauri::generate_context!());

    match build_result {
        Ok(app) => app.run(|_handle, _event| {}),
        Err(error) => {
            eprintln!("[strandis-channel-spike] failed to start Tauri app: {error}");
            std::process::exit(3);
        }
    }
}
