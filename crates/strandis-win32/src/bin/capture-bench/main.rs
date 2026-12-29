//! capture-bench: measures primary-monitor capture and JPEG encode latency.
//!
//! Captured pixels are never written to disk or logged; only timings, sizes,
//! backend diagnostics and structural JPEG checks are reported.

mod cli;
mod report;
mod stats;

use cli::{parse_args, Args, USAGE};
use report::{print_cursor_report, print_report, Report};
use std::process::ExitCode;
use std::time::Instant;
use strandis_win32::{
    cursor_snapshot, enable_per_monitor_dpi_awareness, encode_bgra_to_jpeg, enumerate_monitors,
    even_dimensions, looks_like_jpeg, parse_sof_dimensions, CaptureBackendPreference, CaptureError,
    CaptureWorker, CaptureWorkerConfig, EncodeQuality,
};

fn main() -> ExitCode {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    if raw_args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let args = match parse_args(&raw_args) {
        Ok(args) => args,
        Err(message) => {
            eprintln!("argument error: {message}");
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("capture-bench failed: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &Args) -> Result<(), CaptureError> {
    println!("== Strandis capture benchmark ==");
    println!("backend_requested: {}", args.backend.label());
    let dpi = enable_per_monitor_dpi_awareness();
    println!(
        "dpi: requested=PER_MONITOR_AWARE_V2 set_call={} set_call_error={} effective={}",
        if dpi.set_call_succeeded {
            "ok"
        } else {
            "failed"
        },
        dpi.set_call_error,
        dpi.effective.label()
    );

    let monitors = enumerate_monitors()?;
    println!("monitors: {}", monitors.len());
    let mut primary = None;
    for (index, monitor) in monitors.iter().enumerate() {
        println!(
            "  [{index}] device={} primary={} rect=({},{})..({},{}) size={}x{} work=({},{})..({},{})",
            monitor.device,
            monitor.is_primary,
            monitor.rect.left,
            monitor.rect.top,
            monitor.rect.right,
            monitor.rect.bottom,
            monitor.width(),
            monitor.height(),
            monitor.work.left,
            monitor.work.top,
            monitor.work.right,
            monitor.work.bottom
        );
        if monitor.is_primary {
            primary = Some(monitor);
        }
    }
    let primary = match primary {
        Some(primary) => primary,
        None => return Err(CaptureError::NoPrimaryMonitor),
    };
    let raw_width = primary.width().max(0) as u32;
    let raw_height = primary.height().max(0) as u32;
    let (even_width, even_height) = even_dimensions(raw_width, raw_height);
    println!(
        "primary: device={} size={}x{} even={}x{}",
        primary.device, raw_width, raw_height, even_width, even_height
    );
    match cursor_snapshot() {
        Ok(cursor) => println!(
            "cursor: visible={} pos=({},{}) on_primary={}",
            cursor.visible,
            cursor.x,
            cursor.y,
            primary.rect.contains(cursor.x, cursor.y)
        ),
        Err(error) => println!("cursor: snapshot failed: {error}"),
    }

    for &quality_value in &args.qualities {
        let quality = EncodeQuality::new(quality_value)?;
        let report = run_measured(quality, args.frames, args.warmup, true, args.backend)?;
        print_report(&report);
    }

    if args.cursor_test_frames > 0 {
        let quality = EncodeQuality::new(args.qualities[0])?;
        println!(
            "-- cursor composition comparison quality={} frames={} warmup=2 --",
            quality.value(),
            args.cursor_test_frames
        );
        for composite in [false, true] {
            let report =
                run_measured(quality, args.cursor_test_frames, 2, composite, args.backend)?;
            print_cursor_report(&report);
        }
    }
    Ok(())
}

fn run_measured(
    quality: EncodeQuality,
    frames: usize,
    warmup: usize,
    composite_cursor: bool,
    backend: CaptureBackendPreference,
) -> Result<Report, CaptureError> {
    let worker = CaptureWorker::spawn(CaptureWorkerConfig {
        composite_cursor,
        buffer_pool_size: 4,
        backend,
    })?;
    let initial_diagnostics = worker.diagnostics();
    for _ in 0..warmup {
        let frame = worker.recv()?;
        worker.recycle(frame);
    }
    let attempts_before = worker.counters().capture_attempts();
    let dropped_before = worker.counters().dropped_frames();
    let timeouts_before = worker.counters().frame_timeouts();
    let errors_before = worker.counters().capture_errors();

    let mut capture_ms = Vec::with_capacity(frames);
    let mut encode_ms = Vec::with_capacity(frames);
    let mut jpeg_sizes = Vec::with_capacity(frames);
    let mut width = 0u32;
    let mut height = 0u32;
    let mut encoded_dims = (0u32, 0u32);
    let mut cursor_composited = 0u64;
    let mut jpeg_valid = true;
    let mut sof = None;

    let start = Instant::now();
    for _ in 0..frames {
        let frame = worker.recv()?;
        let encode_start = Instant::now();
        let encoded = encode_bgra_to_jpeg(&frame.pixels, frame.width, frame.height, quality)?;
        let encode_elapsed = encode_start.elapsed();

        if frame.cursor_composited {
            cursor_composited += 1;
        }
        width = frame.width;
        height = frame.height;
        capture_ms.push(frame.capture_duration.as_secs_f64() * 1000.0);
        encode_ms.push(encode_elapsed.as_secs_f64() * 1000.0);
        jpeg_sizes.push(encoded.bytes.len());
        if !looks_like_jpeg(&encoded.bytes) {
            jpeg_valid = false;
        }
        if sof.is_none() {
            sof = parse_sof_dimensions(&encoded.bytes);
        }
        encoded_dims = (encoded.width, encoded.height);
        worker.recycle(frame);
    }
    let elapsed = start.elapsed();
    let attempts = worker
        .counters()
        .capture_attempts()
        .saturating_sub(attempts_before);
    let dropped = worker
        .counters()
        .dropped_frames()
        .saturating_sub(dropped_before);
    let timeouts = worker
        .counters()
        .frame_timeouts()
        .saturating_sub(timeouts_before);
    let errors = worker
        .counters()
        .capture_errors()
        .saturating_sub(errors_before);
    let final_diagnostics = worker.diagnostics();
    worker.shutdown()?;

    let elapsed_secs = elapsed.as_secs_f64();
    let effective_fps = if elapsed_secs > 0.0 {
        frames as f64 / elapsed_secs
    } else {
        0.0
    };
    Ok(Report {
        quality: quality.value(),
        composite_cursor,
        frames,
        width,
        height,
        encoded_dims,
        elapsed_ms: elapsed_secs * 1000.0,
        effective_fps,
        attempts,
        dropped,
        timeouts,
        errors,
        cursor_composited,
        capture_ms,
        encode_ms,
        jpeg_sizes,
        jpeg_valid,
        sof,
        requested_backend: backend,
        active_backend: final_diagnostics.active,
        initial_backend: initial_diagnostics.active,
        fallback_reason: final_diagnostics.fallback_reason,
    })
}
