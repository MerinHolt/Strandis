//! Blocking capture/encode worker thread and deterministic raw-frame downscale.

use crate::frames::encode_server_frame;
use crate::host_stream::StreamControl;
use crate::host_stream::VideoSlot;
use crate::platform::{CoreConfig, FrameSource, FrameSourceFactory, RawFrame};
use crate::types::StreamStateName;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use strandis_protocol as protocol;
use tokio::sync::mpsc;

/// Deterministic nearest-neighbor downscale from raw BGRA to target dimensions.
pub fn scale_bgra(raw: &RawFrame, target_w: u32, target_h: u32) -> Option<Vec<u8>> {
    if raw.width == 0 || raw.height == 0 || target_w == 0 || target_h == 0 {
        return None;
    }
    let expected = raw.width as usize * raw.height as usize * 4;
    if raw.pixels.len() < expected {
        return None;
    }
    if raw.width == target_w && raw.height == target_h {
        return Some(raw.pixels[..expected].to_vec());
    }
    let mut out = vec![0u8; target_w as usize * target_h as usize * 4];
    for ty in 0..target_h {
        let sy = ((u64::from(ty) * u64::from(raw.height)) / u64::from(target_h))
            .min(u64::from(raw.height - 1)) as usize;
        for tx in 0..target_w {
            let sx = ((u64::from(tx) * u64::from(raw.width)) / u64::from(target_w))
                .min(u64::from(raw.width - 1)) as usize;
            let src = (sy * raw.width as usize + sx) * 4;
            let dst = (ty as usize * target_w as usize + tx as usize) * 4;
            out[dst..dst + 4].copy_from_slice(&raw.pixels[src..src + 4]);
        }
    }
    Some(out)
}

/// Prepares a frame source without spawning the encode worker thread.
pub fn create_video_source(config: &CoreConfig) -> Result<Box<dyn FrameSource>, String> {
    let factory: FrameSourceFactory = config
        .frame_source
        .clone()
        .ok_or_else(|| "video capture is not configured".to_string())?;
    factory().map_err(|error| format!("capture unavailable: {error}"))
}

/// Handle to the blocking capture/encode worker thread.
pub struct VideoWorker {
    join: Option<JoinHandle<()>>,
    start_tx: Option<std::sync::mpsc::SyncSender<()>>,
}

impl VideoWorker {
    /// Releases the worker to begin capturing after the initial stream state is queued.
    pub fn start(&mut self) {
        if let Some(tx) = self.start_tx.take() {
            let _ = tx.send(());
        }
    }

    pub fn stop_and_join(mut self, control: &Arc<Mutex<StreamControl>>) {
        {
            let mut guard = match control.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            guard.running = false;
        }
        self.start_tx.take();
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

struct VideoWorkerArgs {
    control: Arc<Mutex<StreamControl>>,
    slot: Arc<VideoSlot>,
    ctl_tx: mpsc::Sender<Vec<u8>>,
    source: Box<dyn FrameSource>,
}

/// Spawns the blocking capture/encode thread for an already created source.
pub fn spawn_video_worker(
    control: Arc<Mutex<StreamControl>>,
    slot: Arc<VideoSlot>,
    ctl_tx: mpsc::Sender<Vec<u8>>,
    source: Box<dyn FrameSource>,
) -> Option<VideoWorker> {
    let (start_tx, start_rx) = std::sync::mpsc::sync_channel::<()>(1);
    let args = VideoWorkerArgs {
        control,
        slot,
        ctl_tx,
        source,
    };
    let join = std::thread::Builder::new()
        .name("strandis-video".to_string())
        .spawn(move || run_video_worker(args, start_rx))
        .ok()?;
    Some(VideoWorker {
        join: Some(join),
        start_tx: Some(start_tx),
    })
}

fn is_running(control: &Arc<Mutex<StreamControl>>) -> bool {
    match control.lock() {
        Ok(guard) => guard.running,
        Err(poisoned) => poisoned.into_inner().running,
    }
}

fn worker_state(control: &Arc<Mutex<StreamControl>>) -> (bool, StreamStateName) {
    let guard = match control.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    let alive = guard.running
        && !matches!(
            guard.state,
            StreamStateName::Error | StreamStateName::Stopped
        );
    (alive, guard.state)
}

fn run_video_worker(args: VideoWorkerArgs, start_rx: std::sync::mpsc::Receiver<()>) {
    let VideoWorkerArgs {
        control,
        slot,
        ctl_tx,
        mut source,
    } = args;
    if start_rx.recv().is_err() {
        source.shutdown();
        return;
    }
    let mut frame_id: u32 = 1;
    let mut last_submit = Instant::now()
        .checked_sub(Duration::from_secs(1))
        .unwrap_or_else(Instant::now);
    loop {
        let (alive, state) = worker_state(&control);
        if !alive {
            break;
        }
        if state != StreamStateName::Running {
            std::thread::sleep(Duration::from_millis(10));
            continue;
        }
        let raw = match source.next_frame(Duration::from_millis(20)) {
            Ok(Some(raw)) => raw,
            Ok(None) => continue,
            Err(error) => {
                fail_stream(&control, &slot, &ctl_tx, format!("capture failed: {error}"));
                break;
            }
        };
        let (alive, state, effective) = {
            let guard = match control.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            let alive = guard.running
                && !matches!(
                    guard.state,
                    StreamStateName::Error | StreamStateName::Stopped
                );
            (alive, guard.state, guard.effective)
        };
        if !alive {
            break;
        }
        if state != StreamStateName::Running {
            continue;
        }
        let Some(pixels) = scale_bgra(
            &raw,
            u32::from(effective.width),
            u32::from(effective.height),
        ) else {
            continue;
        };
        let Ok(quality) = strandis_win32::EncodeQuality::new(effective.quality) else {
            continue;
        };
        let encoded = match strandis_win32::encode_bgra_to_jpeg(
            &pixels,
            u32::from(effective.width),
            u32::from(effective.height),
            quality,
        ) {
            Ok(encoded) => encoded,
            Err(error) => {
                fail_stream(&control, &slot, &ctl_tx, format!("encode failed: {error}"));
                break;
            }
        };
        let frame = crate::host_stream::VideoFrame {
            frame_id,
            jpeg: encoded.bytes,
        };
        frame_id = frame_id.wrapping_add(1).max(1);
        let (alive, state) = worker_state(&control);
        if !alive {
            break;
        }
        if state != StreamStateName::Running {
            continue;
        }
        if slot.set(frame) {
            if let Some(frame) =
                crate::host_stream::degrade_frame(&control, "host send backpressure")
            {
                crate::host_writer::queue_blocking(&ctl_tx, frame);
            }
        }
        let fps = effective.fps.clamp(5, 24);
        let interval = Duration::from_secs_f64(1.0 / f64::from(fps));
        let elapsed = last_submit.elapsed();
        if elapsed < interval {
            sleep_checked(&control, interval - elapsed);
        }
        last_submit = Instant::now();
    }
    source.shutdown();
}

fn sleep_checked(control: &Arc<Mutex<StreamControl>>, mut remaining: Duration) {
    while !remaining.is_zero() && is_running(control) {
        let step = remaining.min(Duration::from_millis(10));
        std::thread::sleep(step);
        remaining = remaining.saturating_sub(step);
    }
}

fn fail_stream(
    control: &Arc<Mutex<StreamControl>>,
    slot: &VideoSlot,
    ctl_tx: &mpsc::Sender<Vec<u8>>,
    reason: String,
) {
    let message = {
        let mut guard = match control.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.running = false;
        guard.state = StreamStateName::Error;
        guard.reason = Some(reason.chars().take(128).collect());
        slot.clear();
        guard.to_message()
    };
    if let Ok(frame) = encode_server_frame(protocol::Phase::PostAuth, &message) {
        crate::host_writer::queue_blocking(ctl_tx, frame);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host_stream::VideoFrame;
    use crate::types::StreamConfig;

    #[test]
    fn fail_stream_clears_slot_and_sets_error_state() {
        let control = Arc::new(Mutex::new(StreamControl::new(
            StreamConfig::default(),
            1920,
            1080,
        )));
        let slot = Arc::new(VideoSlot::new());
        slot.set(VideoFrame {
            frame_id: 1,
            jpeg: vec![0xFF, 0xD8, 0xFF, 0xD9],
        });
        let (tx, mut rx) = mpsc::channel(4);
        fail_stream(&control, &slot, &tx, "boom".to_string());
        assert!(slot.take().is_none());
        let guard = match control.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        assert!(!guard.running);
        assert_eq!(guard.state, StreamStateName::Error);
        assert_eq!(guard.reason.as_deref(), Some("boom"));
        assert!(rx.try_recv().is_ok());
    }
}
