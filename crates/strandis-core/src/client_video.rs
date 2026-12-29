//! Client-side VIDEO_CHUNK reassembly, JPEG decode accounting and sink delivery.

use crate::error::StrandisError;
use crate::state::Inner;
use crate::types::VideoSink;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc as std_mpsc;
use std::sync::{Arc, Mutex};
use std::time::Instant;
use strandis_protocol as protocol;

/// Snapshot of client video counters for one `streamStats` interval.
#[derive(Debug, Clone, Copy, Default)]
pub struct VideoStats {
    pub frames_received: u64,
    pub frames_dropped: u64,
    pub bytes_received: u64,
    pub decode_ms_avg: u32,
}

struct Counters {
    frames_received: AtomicU64,
    frames_dropped: AtomicU64,
    bytes_received: AtomicU64,
    busy: AtomicBool,
    stopped: Mutex<bool>,
    decode: Mutex<(u64, u64)>,
}

impl Counters {
    fn new() -> Self {
        Self {
            frames_received: AtomicU64::new(0),
            frames_dropped: AtomicU64::new(0),
            bytes_received: AtomicU64::new(0),
            busy: AtomicBool::new(false),
            stopped: Mutex::new(false),
            decode: Mutex::new((0, 0)),
        }
    }

    fn record_decode(&self, elapsed_ms: u64) {
        let mut guard = match self.decode.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.0 = guard.0.saturating_add(elapsed_ms);
        guard.1 = guard.1.saturating_add(1);
    }

    fn take_decode_average(&self) -> u32 {
        let mut guard = match self.decode.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let (sum, count) = *guard;
        *guard = (0, 0);
        match sum.checked_div(count) {
            Some(avg) => u32::try_from(avg).unwrap_or(u32::MAX),
            None => 0,
        }
    }
}

/// Decodes complete JPEG frames on one background worker and feeds the sink.
pub struct ClientVideo {
    counters: Arc<Counters>,
    sender: Option<std_mpsc::Sender<Vec<u8>>>,
    assembler: protocol::VideoChunkAssembler,
    partial_open: bool,
}

impl ClientVideo {
    /// Starts the decode worker; frames arriving while it is busy are dropped.
    pub fn new(inner: Arc<Inner>) -> Self {
        let counters = Arc::new(Counters::new());
        let (tx, rx) = std_mpsc::channel::<Vec<u8>>();
        let worker_counters = Arc::clone(&counters);
        let spawn_result = std::thread::Builder::new()
            .name("strandis-client-decode".to_string())
            .spawn(move || decode_worker(inner, rx, worker_counters));
        let sender = if spawn_result.is_ok() { Some(tx) } else { None };
        Self {
            counters,
            sender,
            assembler: protocol::VideoChunkAssembler::new(),
            partial_open: false,
        }
    }

    /// Parses one VIDEO_CHUNK payload, accounting bytes and dispatching frames.
    pub fn on_chunk(&mut self, payload: &[u8]) -> Result<(), StrandisError> {
        let outcome = self
            .assembler
            .push(payload)
            .map_err(|error| StrandisError::new("protocolError", error.to_string()))?;
        let data_len = payload
            .len()
            .saturating_sub(protocol::VIDEO_CHUNK_HEADER_LEN);
        self.counters
            .bytes_received
            .fetch_add(data_len as u64, Ordering::Relaxed);
        if outcome.dropped_partial {
            self.counters.frames_dropped.fetch_add(1, Ordering::Relaxed);
        }
        match outcome.frame {
            Some(jpeg) => {
                self.partial_open = false;
                self.counters
                    .frames_received
                    .fetch_add(1, Ordering::Relaxed);
                self.submit(jpeg);
            }
            None => {
                self.partial_open = true;
            }
        }
        Ok(())
    }

    /// Discards a partial frame (stream reset, EOF or teardown) and counts it.
    pub fn discard_partial(&mut self) {
        if self.partial_open {
            self.partial_open = false;
            self.assembler = protocol::VideoChunkAssembler::new();
            self.counters.frames_dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Finishes the connection: drops any incomplete frame and stops the worker.
    pub fn finish(&mut self) {
        self.discard_partial();
        {
            let mut stopped = match self.counters.stopped.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            *stopped = true;
        }
        self.sender = None;
    }

    /// Returns cumulative counters and the decode average since the last call.
    pub fn stats_snapshot(&self) -> VideoStats {
        VideoStats {
            frames_received: self.counters.frames_received.load(Ordering::Relaxed),
            frames_dropped: self.counters.frames_dropped.load(Ordering::Relaxed),
            bytes_received: self.counters.bytes_received.load(Ordering::Relaxed),
            decode_ms_avg: self.counters.take_decode_average(),
        }
    }

    fn submit(&mut self, jpeg: Vec<u8>) {
        if self.counters.busy.swap(true, Ordering::AcqRel) {
            self.counters.frames_dropped.fetch_add(1, Ordering::Relaxed);
            return;
        }
        let sent = match &self.sender {
            Some(sender) => sender.send(jpeg).is_ok(),
            None => false,
        };
        if !sent {
            self.counters.busy.store(false, Ordering::Release);
            self.counters.frames_dropped.fetch_add(1, Ordering::Relaxed);
        }
    }
}

fn current_sink(inner: &Inner) -> Option<VideoSink> {
    match inner.video_sink.lock() {
        Ok(guard) => guard.clone(),
        Err(poisoned) => poisoned.into_inner().clone(),
    }
}

fn decode_worker(inner: Arc<Inner>, rx: std_mpsc::Receiver<Vec<u8>>, counters: Arc<Counters>) {
    while let Ok(jpeg) = rx.recv() {
        deliver_frame(&inner, &counters, &jpeg);
    }
}

fn deliver_frame(inner: &Inner, counters: &Counters, jpeg: &[u8]) {
    let started = Instant::now();
    let valid = strandis_win32::looks_like_jpeg(jpeg)
        && strandis_win32::parse_sof_dimensions(jpeg).is_some();
    if valid {
        // Serialize the stop check and sink call with finish() so no frame leaks after finish returns.
        let stopped = match counters.stopped.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if *stopped {
            counters.frames_dropped.fetch_add(1, Ordering::Relaxed);
        } else if let Some(sink) = current_sink(inner) {
            let mut message = Vec::with_capacity(8 + jpeg.len());
            message.extend_from_slice(&crate::util::unix_micros_now().to_le_bytes());
            message.extend_from_slice(jpeg);
            sink(message);
        }
    } else {
        counters.frames_dropped.fetch_add(1, Ordering::Relaxed);
    }
    let elapsed = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    counters.record_decode(elapsed);
    counters.busy.store(false, Ordering::Release);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::CorePaths;
    use crate::platform::CoreConfig;
    use std::path::PathBuf;
    use std::sync::atomic::AtomicUsize;

    const MINIMAL_JPEG: &[u8] = &[
        0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x07, 0x08, 0x00, 0x02, 0x00, 0x02, 0xFF, 0xD9,
    ];

    fn test_inner(tag: &str) -> (Arc<Inner>, PathBuf) {
        let base = std::env::temp_dir()
            .join("opencode")
            .join("strandis-core-tests")
            .join(format!("{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let paths = CorePaths::new(base.join("data"), base.join("identity"));
        let inner = Inner::new(paths, CoreConfig::default()).expect("inner");
        (Arc::new(inner), base)
    }

    #[test]
    fn finish_sets_stopped_and_skips_late_frame() {
        assert!(strandis_win32::looks_like_jpeg(MINIMAL_JPEG));
        assert!(strandis_win32::parse_sof_dimensions(MINIMAL_JPEG).is_some());
        let (inner, root) = test_inner("client-video-finish");
        let delivered = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&delivered);
        {
            let mut slot = match inner.video_sink.lock() {
                Ok(guard) => guard,
                Err(poisoned) => poisoned.into_inner(),
            };
            *slot = Some(Arc::new(move |_message: Vec<u8>| {
                counter.fetch_add(1, Ordering::SeqCst);
            }));
        }
        let mut video = ClientVideo::new(Arc::clone(&inner));
        let live = Counters::new();
        deliver_frame(&inner, &live, MINIMAL_JPEG);
        assert_eq!(delivered.load(Ordering::SeqCst), 1);
        assert_eq!(live.frames_dropped.load(Ordering::Relaxed), 0);
        assert!(!live.busy.load(Ordering::Acquire));

        video.finish();
        assert!(*video.counters.stopped.lock().expect("stopped lock"));
        deliver_frame(&inner, &video.counters, MINIMAL_JPEG);
        assert_eq!(delivered.load(Ordering::SeqCst), 1);
        assert_eq!(video.counters.frames_dropped.load(Ordering::Relaxed), 1);
        assert!(!video.counters.busy.load(Ordering::Acquire));
        drop(video);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn finish_serializes_with_inflight_delivery() {
        let (inner, root) = test_inner("client-video-finish-race");
        let (started_tx, started_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let release = Arc::new(Mutex::new(release_rx));
        let delivered = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&delivered);
        {
            let mut slot = inner.video_sink.lock().expect("sink lock");
            let release = Arc::clone(&release);
            *slot = Some(Arc::new(move |_message: Vec<u8>| {
                let _ = started_tx.send(());
                let _ = release.lock().expect("release lock").recv();
                counter.fetch_add(1, Ordering::SeqCst);
            }));
        }
        let counters = Arc::new(Counters::new());
        let mut video = ClientVideo {
            counters: Arc::clone(&counters),
            sender: None,
            assembler: protocol::VideoChunkAssembler::new(),
            partial_open: false,
        };
        let worker_inner = Arc::clone(&inner);
        let worker_counters = Arc::clone(&counters);
        let delivery = std::thread::spawn(move || {
            deliver_frame(&worker_inner, &worker_counters, MINIMAL_JPEG);
        });
        started_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .expect("sink entered");
        let finisher = std::thread::spawn(move || video.finish());
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert!(
            !finisher.is_finished(),
            "finish must wait for in-flight delivery"
        );
        release_tx.send(()).expect("release sink");
        delivery.join().expect("delivery join");
        finisher.join().expect("finisher join");
        assert_eq!(delivered.load(Ordering::SeqCst), 1);
        deliver_frame(&inner, &counters, MINIMAL_JPEG);
        assert_eq!(delivered.load(Ordering::SeqCst), 1);
        assert_eq!(counters.frames_dropped.load(Ordering::Relaxed), 1);
        let _ = std::fs::remove_dir_all(root);
    }
}
