//! Dedicated capture thread that owns a `MonitorCapture` and publishes the
//! freshest frame through a one-slot channel. Stale frames are dropped.

use crate::backend::{
    CaptureBackend, CaptureBackendPreference, CaptureDiagnostics, MonitorCaptureConfig,
};
use crate::capture::MonitorCapture;
use crate::error::CaptureError;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{
    channel, sync_channel, Receiver, RecvTimeoutError, Sender, SyncSender, TrySendError,
};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// Configuration for [`CaptureWorker`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CaptureWorkerConfig {
    /// Composite the visible cursor into each captured frame.
    pub composite_cursor: bool,
    /// Number of frame buffers kept for reuse (at least one is always used).
    pub buffer_pool_size: usize,
    /// Backend preference passed to [`MonitorCapture`] (`Auto` by default).
    pub backend: CaptureBackendPreference,
}

impl Default for CaptureWorkerConfig {
    fn default() -> Self {
        Self {
            composite_cursor: true,
            buffer_pool_size: 4,
            backend: CaptureBackendPreference::Auto,
        }
    }
}

/// One captured frame copied out of the DIB, ready to be encoded.
#[derive(Debug)]
pub struct CapturedFrameData {
    pub width: u32,
    pub height: u32,
    /// Top-down BGRA pixels, `width * height * 4` bytes.
    pub pixels: Vec<u8>,
    /// Time spent inside `capture_frame` alone (excludes buffer copy).
    pub capture_duration: Duration,
    pub cursor_composited: bool,
}

/// Lock-free counters shared between the capture thread and its owner.
#[derive(Debug, Default)]
pub struct WorkerCounters {
    attempts: AtomicU64,
    dropped: AtomicU64,
    errors: AtomicU64,
    timeouts: AtomicU64,
}

impl WorkerCounters {
    /// Capture iterations started on the worker thread.
    pub fn capture_attempts(&self) -> u64 {
        self.attempts.load(Ordering::Relaxed)
    }

    /// Frames discarded because the one-slot channel already held a newer one.
    pub fn dropped_frames(&self) -> u64 {
        self.dropped.load(Ordering::Relaxed)
    }

    /// Capture errors observed on the worker thread.
    pub fn capture_errors(&self) -> u64 {
        self.errors.load(Ordering::Relaxed)
    }

    /// Capture waits that timed out without a new frame or cursor change.
    pub fn frame_timeouts(&self) -> u64 {
        self.timeouts.load(Ordering::Relaxed)
    }
}

/// Owner handle for the capture thread.
pub struct CaptureWorker {
    receiver: Receiver<CapturedFrameData>,
    stop: Arc<AtomicBool>,
    counters: Arc<WorkerCounters>,
    diagnostics: Arc<Mutex<CaptureDiagnostics>>,
    recycle_tx: Sender<Vec<u8>>,
    handle: Option<JoinHandle<Result<(), CaptureError>>>,
}

impl CaptureWorker {
    /// Spawn the capture thread and wait until its `MonitorCapture` is ready.
    /// The capture resources are created on the worker thread itself because
    /// GDI DCs are thread-affine.
    pub fn spawn(mut config: CaptureWorkerConfig) -> Result<Self, CaptureError> {
        config.buffer_pool_size = config.buffer_pool_size.max(1);
        let (tx, receiver) = sync_channel::<CapturedFrameData>(1);
        let (recycle_tx, recycle_rx) = channel::<Vec<u8>>();
        let (ready_tx, ready_rx) = sync_channel::<Result<CaptureDiagnostics, CaptureError>>(1);
        let stop = Arc::new(AtomicBool::new(false));
        let counters = Arc::new(WorkerCounters::default());
        let diagnostics = Arc::new(Mutex::new(CaptureDiagnostics::new(
            config.backend,
            match config.backend {
                CaptureBackendPreference::Dxgi => CaptureBackend::Dxgi,
                CaptureBackendPreference::Auto | CaptureBackendPreference::Gdi => {
                    CaptureBackend::Gdi
                }
            },
            None,
        )));
        let thread_stop = Arc::clone(&stop);
        let thread_counters = Arc::clone(&counters);
        let thread_diagnostics = Arc::clone(&diagnostics);
        let capture_config = MonitorCaptureConfig {
            backend: config.backend,
            ..MonitorCaptureConfig::default()
        };

        let handle = thread::Builder::new()
            .name("strandis-capture".to_string())
            .spawn(move || {
                let capture = match MonitorCapture::for_primary_with(capture_config) {
                    Ok(capture) => {
                        let snapshot = capture.diagnostics();
                        store_diagnostics(&thread_diagnostics, &snapshot);
                        let _ = ready_tx.send(Ok(snapshot));
                        capture
                    }
                    Err(error) => {
                        let _ = ready_tx.send(Err(error.clone()));
                        return Err(error);
                    }
                };
                run_capture_loop(
                    capture,
                    config,
                    tx,
                    recycle_rx,
                    thread_stop,
                    thread_counters,
                    thread_diagnostics,
                )
            })
            .map_err(|error| CaptureError::ThreadSpawn(error.to_string()))?;

        match ready_rx.recv() {
            Ok(Ok(snapshot)) => {
                store_diagnostics(&diagnostics, &snapshot);
                Ok(Self {
                    receiver,
                    stop,
                    counters,
                    diagnostics,
                    recycle_tx,
                    handle: Some(handle),
                })
            }
            Ok(Err(error)) => {
                let _ = handle.join();
                Err(error)
            }
            Err(_) => {
                let _ = handle.join();
                Err(CaptureError::WorkerStopped)
            }
        }
    }

    /// Block until the next frame arrives. Returns `WorkerStopped` once the
    /// worker thread has exited.
    pub fn recv(&self) -> Result<CapturedFrameData, CaptureError> {
        self.receiver
            .recv()
            .map_err(|_| CaptureError::WorkerStopped)
    }

    /// Wait up to `timeout` for a frame. `Ok(None)` means the timeout elapsed
    /// without a new frame.
    pub fn recv_timeout(
        &self,
        timeout: Duration,
    ) -> Result<Option<CapturedFrameData>, CaptureError> {
        match self.receiver.recv_timeout(timeout) {
            Ok(frame) => Ok(Some(frame)),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) => Err(CaptureError::WorkerStopped),
        }
    }

    /// Non-blocking poll for the latest frame.
    pub fn try_recv(&self) -> Option<CapturedFrameData> {
        self.receiver.try_recv().ok()
    }

    /// Return a consumed frame's buffer to the worker's pool.
    pub fn recycle(&self, frame: CapturedFrameData) {
        let _ = self.recycle_tx.send(frame.pixels);
    }

    pub fn counters(&self) -> &WorkerCounters {
        &self.counters
    }

    /// Backend currently driving the worker's capture.
    pub fn backend(&self) -> CaptureBackend {
        self.diagnostics().active
    }

    /// Latest backend diagnostics (updated if `Auto` falls back at runtime).
    pub fn diagnostics(&self) -> CaptureDiagnostics {
        lock_diagnostics(&self.diagnostics).clone()
    }

    /// Signal the worker to stop and join it, propagating any capture error.
    pub fn shutdown(mut self) -> Result<(), CaptureError> {
        self.stop.store(true, Ordering::Release);
        match self.handle.take() {
            Some(handle) => match handle.join() {
                Ok(result) => result,
                Err(_) => Err(CaptureError::WorkerPanicked),
            },
            None => Ok(()),
        }
    }
}

impl Drop for CaptureWorker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn lock_diagnostics(
    diagnostics: &Mutex<CaptureDiagnostics>,
) -> std::sync::MutexGuard<'_, CaptureDiagnostics> {
    diagnostics
        .lock()
        .unwrap_or_else(|error| error.into_inner())
}

fn store_diagnostics(diagnostics: &Mutex<CaptureDiagnostics>, value: &CaptureDiagnostics) {
    *lock_diagnostics(diagnostics) = value.clone();
}

fn publish_diagnostics(capture: &MonitorCapture, diagnostics: &Mutex<CaptureDiagnostics>) {
    let current = capture.diagnostics();
    let mut guard = lock_diagnostics(diagnostics);
    if *guard != current {
        *guard = current;
    }
}

fn run_capture_loop(
    mut capture: MonitorCapture,
    config: CaptureWorkerConfig,
    tx: SyncSender<CapturedFrameData>,
    recycle_rx: Receiver<Vec<u8>>,
    stop: Arc<AtomicBool>,
    counters: Arc<WorkerCounters>,
    diagnostics: Arc<Mutex<CaptureDiagnostics>>,
) -> Result<(), CaptureError> {
    let mut pool: Vec<Vec<u8>> = Vec::with_capacity(config.buffer_pool_size);
    while !stop.load(Ordering::Acquire) {
        while let Ok(buffer) = recycle_rx.try_recv() {
            if pool.len() < config.buffer_pool_size {
                pool.push(buffer);
            }
        }
        counters.attempts.fetch_add(1, Ordering::Relaxed);
        let started = Instant::now();
        let result = capture.capture_frame(config.composite_cursor);
        let capture_duration = started.elapsed();
        let frame = match result {
            Ok(frame) => frame,
            Err(CaptureError::FrameTimeout) => {
                counters.timeouts.fetch_add(1, Ordering::Relaxed);
                publish_diagnostics(&capture, &diagnostics);
                continue;
            }
            Err(error) => {
                counters.errors.fetch_add(1, Ordering::Relaxed);
                publish_diagnostics(&capture, &diagnostics);
                return Err(error);
            }
        };
        let mut pixels = pool.pop().unwrap_or_default();
        pixels.clear();
        pixels.extend_from_slice(frame.pixels);
        let width = frame.width;
        let height = frame.height;
        let cursor_composited = frame.cursor_composited;
        publish_diagnostics(&capture, &diagnostics);
        let packet = CapturedFrameData {
            width,
            height,
            pixels,
            capture_duration,
            cursor_composited,
        };
        match tx.try_send(packet) {
            Ok(()) => {}
            Err(TrySendError::Full(packet)) => {
                counters.dropped.fetch_add(1, Ordering::Relaxed);
                if pool.len() < config.buffer_pool_size {
                    pool.push(packet.pixels);
                }
                thread::yield_now();
            }
            Err(TrySendError::Disconnected(_)) => break,
        }
    }
    Ok(())
}
