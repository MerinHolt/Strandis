//! Frame streaming loop: synthetic pattern -> JPEG -> Tauri Channel.
//!
//! Wire format of the channel:
//!   1. one JSON control message: `{ "type": "start", ... }`
//!   2. `warmup + frames` binary messages, each laid out as
//!      `[u64 little-endian sendUnixMicros][JPEG bytes]`.
//!
//! The send timestamp is taken immediately before `channel.send`, on the same
//! wall clock (`UNIX_EPOCH` microseconds) the frontend synchronises against via
//! the `clock_now` command.

use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::ipc::{Channel, InvokeResponseBody};

use crate::pattern::PatternGenerator;

pub const WARMUP_FRAMES: u32 = 10;
pub const HEADER_BYTES: usize = 8;

#[derive(Clone, Debug)]
pub struct StreamRequest {
    pub frames: u32,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub quality: u8,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FrameTiming {
    pub index: u32,
    pub generate_us: u64,
    pub encode_us: u64,
    pub send_lag_us: u64,
    pub send_elapsed_us: u64,
    pub send_unix_micros: u64,
    pub jpeg_bytes: usize,
}

#[derive(Clone, Debug)]
pub struct StreamOutcome {
    pub frames_requested: u32,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub quality: u8,
    pub warmup: u32,
    pub frames_planned: u32,
    pub frames_sent: u32,
    pub interval_micros: u64,
    pub stream_elapsed_micros: u64,
    pub send_error: Option<String>,
    pub timings: Vec<FrameTiming>,
}

pub fn now_unix_micros() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_micros() as u64)
}

/// Waits until `target`, sleeping in coarse steps and spinning for the last
/// 1.5 ms so the pacing loop stays accurate across Windows timer granularity.
fn sleep_until(target: Instant) {
    const SPIN_WINDOW: Duration = Duration::from_micros(1_500);
    loop {
        let now = Instant::now();
        if now >= target {
            return;
        }
        let remaining = target - now;
        if remaining > SPIN_WINDOW {
            std::thread::sleep(remaining - SPIN_WINDOW);
        } else {
            std::hint::spin_loop();
        }
    }
}

pub fn run_stream(channel: Channel<InvokeResponseBody>, req: &StreamRequest) -> StreamOutcome {
    let interval_micros = 1_000_000u64 / u64::from(req.fps.max(1));
    let interval = Duration::from_micros(interval_micros);
    let total = req.frames.saturating_add(WARMUP_FRAMES);
    let mut generator = PatternGenerator::new(req.width, req.height);

    let control = serde_json::json!({
        "type": "start",
        "epochUnixMicros": now_unix_micros(),
        "warmup": WARMUP_FRAMES,
        "measuredFrames": req.frames,
        "intervalMicros": interval_micros,
        "headerBytes": HEADER_BYTES,
        "width": req.width,
        "height": req.height,
        "fps": req.fps,
        "quality": req.quality,
        "tauriVersion": tauri::VERSION,
    });

    let mut send_error = None;
    if let Err(error) = channel.send(InvokeResponseBody::Json(control.to_string())) {
        send_error = Some(format!("start control message failed: {error}"));
    }

    let start = Instant::now();
    let mut timings: Vec<FrameTiming> = Vec::with_capacity(total as usize);
    let mut jpeg: Vec<u8> = Vec::with_capacity(256 * 1024);
    let mut frames_sent = 0u32;

    if send_error.is_none() {
        for index in 0..total {
            // Frame 0 is due one interval after `start`, which gives the first
            // (cold) encode the same budget as every later frame.
            let target = start + interval * (index + 1);

            let generate_start = Instant::now();
            generator.render(index);
            let generate_us = generate_start.elapsed().as_micros() as u64;

            let encode_start = Instant::now();
            jpeg.clear();
            let encode_result = {
                let encoder = jpeg_encoder::Encoder::new(&mut jpeg, req.quality);
                encoder.encode(
                    generator.pixels(),
                    req.width as u16,
                    req.height as u16,
                    jpeg_encoder::ColorType::Rgb,
                )
            };
            let encode_us = encode_start.elapsed().as_micros() as u64;
            if let Err(error) = encode_result {
                send_error = Some(format!("jpeg encode failed at frame {index}: {error}"));
                break;
            }

            sleep_until(target);
            let now = Instant::now();
            let send_lag_us = now.saturating_duration_since(target).as_micros() as u64;
            let send_unix_micros = now_unix_micros();
            let send_elapsed_us = now.saturating_duration_since(start).as_micros() as u64;
            let jpeg_bytes = jpeg.len();

            let mut chunk = Vec::with_capacity(HEADER_BYTES + jpeg_bytes);
            chunk.extend_from_slice(&send_unix_micros.to_le_bytes());
            chunk.extend_from_slice(&jpeg);

            match channel.send(InvokeResponseBody::Raw(chunk)) {
                Ok(()) => {
                    frames_sent += 1;
                    timings.push(FrameTiming {
                        index,
                        generate_us,
                        encode_us,
                        send_lag_us,
                        send_elapsed_us,
                        send_unix_micros,
                        jpeg_bytes,
                    });
                }
                Err(error) => {
                    send_error = Some(format!("channel send failed at frame {index}: {error}"));
                    break;
                }
            }
        }
    }

    StreamOutcome {
        frames_requested: req.frames,
        width: req.width,
        height: req.height,
        fps: req.fps,
        quality: req.quality,
        warmup: WARMUP_FRAMES,
        frames_planned: total,
        frames_sent,
        interval_micros,
        stream_elapsed_micros: start.elapsed().as_micros() as u64,
        send_error,
        timings,
    }
}
