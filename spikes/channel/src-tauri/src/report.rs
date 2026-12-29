//! Rust-side statistics, output-path resolution and report rendering.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::stream::{FrameTiming, StreamOutcome, HEADER_BYTES};

pub fn round3(value: f64) -> f64 {
    (value * 1000.0).round() / 1000.0
}

/// Linear-interpolation percentile (same definition as the JS harness):
/// position = (n - 1) * q / 100, interpolating between the neighbouring ranks.
pub fn percentile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    if sorted.len() == 1 {
        return sorted[0];
    }
    let position = (sorted.len() - 1) as f64 * (q / 100.0);
    let low = position.floor() as usize;
    let high = position.ceil() as usize;
    let frac = position - low as f64;
    sorted[low] + (sorted[high] - sorted[low]) * frac
}

pub fn summarize_ms(values: &[f64]) -> Value {
    if values.is_empty() {
        return Value::Null;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let sum: f64 = sorted.iter().sum();
    let mean = sum / sorted.len() as f64;
    json!({
        "count": sorted.len(),
        "min": round3(sorted[0]),
        "p50": round3(percentile(&sorted, 50.0)),
        "p90": round3(percentile(&sorted, 90.0)),
        "p95": round3(percentile(&sorted, 95.0)),
        "p99": round3(percentile(&sorted, 99.0)),
        "max": round3(sorted[sorted.len() - 1]),
        "mean": round3(mean),
    })
}

fn summarize_us(values: &[u64]) -> Value {
    let ms: Vec<f64> = values.iter().map(|v| *v as f64 / 1000.0).collect();
    summarize_ms(&ms)
}

fn raw_ms_from_us(values: &[u64]) -> Vec<f64> {
    values.iter().map(|v| round3(*v as f64 / 1000.0)).collect()
}

pub fn build_rust_stats(outcome: &StreamOutcome) -> Value {
    let warmup = outcome.warmup;
    let measured: Vec<&FrameTiming> = outcome
        .timings
        .iter()
        .filter(|timing| timing.index >= warmup)
        .collect();

    let generate_us: Vec<u64> = measured.iter().map(|t| t.generate_us).collect();
    let encode_us: Vec<u64> = measured.iter().map(|t| t.encode_us).collect();
    let lag_us: Vec<u64> = measured.iter().map(|t| t.send_lag_us).collect();
    let send_elapsed_all_us: Vec<u64> = outcome.timings.iter().map(|t| t.send_elapsed_us).collect();

    let mut jpeg_sizes: Vec<usize> = measured.iter().map(|t| t.jpeg_bytes).collect();
    jpeg_sizes.sort_unstable();
    let (jpeg_avg, jpeg_min, jpeg_max) = if jpeg_sizes.is_empty() {
        (0.0, 0usize, 0usize)
    } else {
        let sum: usize = jpeg_sizes.iter().sum();
        (
            sum as f64 / jpeg_sizes.len() as f64,
            jpeg_sizes[0],
            jpeg_sizes[jpeg_sizes.len() - 1],
        )
    };
    let total_payload_bytes: usize = outcome
        .timings
        .iter()
        .map(|t| t.jpeg_bytes + HEADER_BYTES)
        .sum();

    let achieved_send_fps = if measured.len() >= 2 {
        let first = measured[0].send_elapsed_us;
        let last = measured[measured.len() - 1].send_elapsed_us;
        let span_us = last.saturating_sub(first);
        if span_us > 0 {
            round3((measured.len() - 1) as f64 * 1_000_000.0 / span_us as f64)
        } else {
            0.0
        }
    } else {
        0.0
    };

    let late_frames_over_2ms = lag_us.iter().filter(|lag| **lag > 2_000).count();
    let late_frames_over_10ms = lag_us.iter().filter(|lag| **lag > 10_000).count();
    let first_frame = outcome.timings.first().map(|t| {
        json!({
            "index": t.index,
            "generateMs": round3(t.generate_us as f64 / 1000.0),
            "encodeMs": round3(t.encode_us as f64 / 1000.0),
            "sendLagMs": round3(t.send_lag_us as f64 / 1000.0),
            "jpegBytes": t.jpeg_bytes,
        })
    });

    json!({
        "width": outcome.width,
        "height": outcome.height,
        "fpsRequested": outcome.fps,
        "quality": outcome.quality,
        "warmupFrames": warmup,
        "framesRequestedMeasured": outcome.frames_requested,
        "framesPlanned": outcome.frames_planned,
        "framesSent": outcome.frames_sent,
        "sendError": outcome.send_error,
        "intervalMicros": outcome.interval_micros,
        "streamElapsedMs": round3(outcome.stream_elapsed_micros as f64 / 1000.0),
        "achievedSendFps": achieved_send_fps,
        "lateFramesOver2ms": late_frames_over_2ms,
        "lateFramesOver10ms": late_frames_over_10ms,
        "firstFrame": first_frame,
        "generateMs": summarize_us(&generate_us),
        "encodeMs": summarize_us(&encode_us),
        "sendLagMs": summarize_us(&lag_us),
        "jpegBytes": {
            "avg": round3(jpeg_avg),
            "min": jpeg_min,
            "max": jpeg_max,
            "totalPayloadBytesIncludingHeader": total_payload_bytes,
        },
        "raw": {
            "measuredEncodeMs": raw_ms_from_us(&encode_us),
            "measuredGenerateMs": raw_ms_from_us(&generate_us),
            "measuredSendLagMs": raw_ms_from_us(&lag_us),
            "allSendElapsedMs": raw_ms_from_us(&send_elapsed_all_us),
            "allSendUnixMicros": outcome.timings.iter().map(|t| t.send_unix_micros).collect::<Vec<u64>>(),
            "allJpegBytes": outcome.timings.iter().map(|t| t.jpeg_bytes).collect::<Vec<usize>>(),
        },
    })
}

/// Resolves the report path: `STRANDIS_SPIKE_OUT` when set, otherwise
/// `<crate>/../RESULTS.json` (`spikes/channel/RESULTS.json`) relative to the
/// source tree this binary was compiled from.
pub fn resolve_out_path() -> PathBuf {
    if let Ok(configured) = std::env::var("STRANDIS_SPIKE_OUT") {
        if !configured.trim().is_empty() {
            return PathBuf::from(configured);
        }
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("RESULTS.json")
}

pub fn build_meta(out_path: &Path) -> Value {
    json!({
        "outPath": out_path.display().to_string(),
        "tauriVersion": tauri::VERSION,
        "spikeCrateVersion": env!("CARGO_PKG_VERSION"),
        "targetOs": std::env::consts::OS,
        "targetArch": std::env::consts::ARCH,
        "executable": std::env::current_exe().ok().map(|path| path.display().to_string()),
        "timestampUnixMs": std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_millis() as u64),
    })
}

pub fn write_json(path: &Path, document: &Value) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|error| format!("failed to create {}: {error}", parent.display()))?;
        }
    }
    let serialized = serde_json::to_string_pretty(document)
        .map_err(|error| format!("failed to serialize report: {error}"))?;
    std::fs::write(path, serialized)
        .map_err(|error| format!("failed to write {}: {error}", path.display()))
}

fn value_at<'a>(document: &'a Value, pointer: &str) -> &'a Value {
    static MISSING: Value = Value::Null;
    document.pointer(pointer).unwrap_or(&MISSING)
}

/// One-line stdout summary printed when the report has been written.
pub fn summary_line(document: &Value, out_path: &Path) -> String {
    let status = value_at(document, "/status");
    format!(
        "[strandis-channel-spike] status={status} frames_sent={sent}/{planned} measured={measured} \
e2e_ms p50={e2e50} p95={e2e95} max={e2emax} decode_paint_ms p50={dp50} p95={dp95} \
fps={fps} jpeg_avg_bytes={jpeg} out={out}",
        status = status,
        sent = value_at(document, "/rust/framesSent"),
        planned = value_at(document, "/rust/framesPlanned"),
        measured = value_at(document, "/frames/measuredRecorded"),
        e2e50 = value_at(document, "/stats/endToEndMs/p50"),
        e2e95 = value_at(document, "/stats/endToEndMs/p95"),
        e2emax = value_at(document, "/stats/endToEndMs/max"),
        dp50 = value_at(document, "/stats/decodePaintJsMs/p50"),
        dp95 = value_at(document, "/stats/decodePaintJsMs/p95"),
        fps = value_at(document, "/stats/achievedFps"),
        jpeg = value_at(document, "/rust/jpegBytes/avg"),
        out = out_path.display(),
    )
}
