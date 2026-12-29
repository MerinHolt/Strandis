//! Benchmark report rendering for `capture-bench`.

use crate::stats::{summarize, summarize_sizes};
use strandis_win32::{CaptureBackend, CaptureBackendPreference};

pub(crate) struct Report {
    pub(crate) quality: u8,
    pub(crate) composite_cursor: bool,
    pub(crate) frames: usize,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) encoded_dims: (u32, u32),
    pub(crate) elapsed_ms: f64,
    pub(crate) effective_fps: f64,
    pub(crate) attempts: u64,
    pub(crate) dropped: u64,
    pub(crate) timeouts: u64,
    pub(crate) errors: u64,
    pub(crate) cursor_composited: u64,
    pub(crate) capture_ms: Vec<f64>,
    pub(crate) encode_ms: Vec<f64>,
    pub(crate) jpeg_sizes: Vec<usize>,
    pub(crate) jpeg_valid: bool,
    pub(crate) sof: Option<(u16, u16)>,
    pub(crate) requested_backend: CaptureBackendPreference,
    pub(crate) active_backend: CaptureBackend,
    pub(crate) initial_backend: CaptureBackend,
    pub(crate) fallback_reason: Option<String>,
}

fn fallback_label(fallback: &Option<String>) -> &str {
    fallback.as_deref().unwrap_or("none")
}

fn sof_label(sof: Option<(u16, u16)>) -> String {
    match sof {
        Some((width, height)) => format!("{width}x{height}"),
        None => "none".to_string(),
    }
}

pub(crate) fn print_report(report: &Report) {
    let capture = summarize(&report.capture_ms);
    let encode = summarize(&report.encode_ms);
    let sizes = summarize_sizes(&report.jpeg_sizes);
    let elapsed_secs = report.elapsed_ms / 1000.0;
    let attempt_rate = if elapsed_secs > 0.0 {
        report.attempts as f64 / elapsed_secs
    } else {
        0.0
    };
    let expected_sof = Some((report.encoded_dims.0 as u16, report.encoded_dims.1 as u16));
    println!(
        "-- benchmark quality={} composite_cursor={} backend={} --",
        report.quality, report.composite_cursor, report.active_backend
    );
    println!(
        "backend: requested={} initial={} active={} fallback={}",
        report.requested_backend,
        report.initial_backend,
        report.active_backend,
        fallback_label(&report.fallback_reason)
    );
    println!(
        "frames: measured={} frame={}x{} encoded={}x{} elapsed_ms={:.1} effective_fps={:.2} capture_attempts={} capture_attempt_fps={:.1} dropped={} timeouts={} errors={}",
        report.frames,
        report.width,
        report.height,
        report.encoded_dims.0,
        report.encoded_dims.1,
        report.elapsed_ms,
        report.effective_fps,
        report.attempts,
        attempt_rate,
        report.dropped,
        report.timeouts,
        report.errors
    );
    println!(
        "capture_ms: mean={:.3} p50={:.3} p95={:.3} max={:.3}",
        capture.mean, capture.p50, capture.p95, capture.max
    );
    println!(
        "encode_ms:  mean={:.3} p50={:.3} p95={:.3} max={:.3}",
        encode.mean, encode.p50, encode.p95, encode.max
    );
    println!(
        "jpeg_bytes: mean={:.1} min={} max={}",
        sizes.mean, sizes.min, sizes.max
    );
    println!(
        "jpeg_check: markers={} sof={} expected_sof={}x{} sof_matches={} cursor_composited_frames={}/{}",
        report.jpeg_valid,
        sof_label(report.sof),
        report.encoded_dims.0,
        report.encoded_dims.1,
        report.sof == expected_sof,
        report.cursor_composited,
        report.frames
    );
}

pub(crate) fn print_cursor_report(report: &Report) {
    let capture = summarize(&report.capture_ms);
    let encode = summarize(&report.encode_ms);
    let sizes = summarize_sizes(&report.jpeg_sizes);
    println!(
        "cursor={}: backend={} frames={} frame={}x{} capture_ms p50={:.3} p95={:.3} mean={:.3} encode_ms p50={:.3} mean={:.3} jpeg_bytes_mean={:.1} cursor_composited_frames={}/{} effective_fps={:.2} fallback={}",
        report.composite_cursor,
        report.active_backend,
        report.frames,
        report.width,
        report.height,
        capture.p50,
        capture.p95,
        capture.mean,
        encode.p50,
        encode.mean,
        sizes.mean,
        report.cursor_composited,
        report.frames,
        report.effective_fps,
        fallback_label(&report.fallback_reason)
    );
}
