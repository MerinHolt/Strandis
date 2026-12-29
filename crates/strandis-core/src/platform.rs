//! Platform seams with production Windows implementations and test overrides.

use crate::wire::PointerButtonKind;
use std::sync::Arc;
use std::time::Duration;

/// Physical pixel rectangle of the primary monitor (`width`/`height` > 0).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenRect {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

/// Input injection boundary; production calls `SendInput`, tests record.
pub trait InputSink: Send + Sync {
    fn pointer_move(&self, px: i32, py: i32, rect: ScreenRect) -> Result<(), String>;
    fn pointer_button(&self, button: PointerButtonKind, pressed: bool) -> Result<(), String>;
    fn wheel(&self, delta_x: i32, delta_y: i32) -> Result<(), String>;
    fn key(&self, vk: u16, extended: bool, up: bool) -> Result<(), String>;
    fn text(&self, text: &str) -> Result<(), String>;
}

/// One raw BGRA frame returned by a [`FrameSource`].
#[derive(Debug, Clone)]
pub struct RawFrame {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Capture boundary; production wraps `CaptureWorker`, tests synthesize frames.
pub trait FrameSource: Send {
    fn next_frame(&mut self, timeout: Duration) -> Result<Option<RawFrame>, String>;
    fn shutdown(&mut self);
}

/// Factory producing a fresh frame source per active session.
pub type FrameSourceFactory = Arc<dyn Fn() -> Result<Box<dyn FrameSource>, String> + Send + Sync>;

/// Provider for the primary monitor rectangle at event time.
pub type RectProvider = Arc<dyn Fn() -> Result<ScreenRect, String> + Send + Sync>;

/// Provider for host advertising addresses (`IPv4` literals).
pub type AddressProvider = Arc<dyn Fn() -> Vec<String> + Send + Sync>;

/// Tunable protocol timers. Production uses the defaults from PROTOCOL.md.
#[derive(Debug, Clone)]
pub struct Timings {
    pub tls_handshake: Duration,
    pub auth_deadline: Duration,
    pub idle_timeout: Duration,
    pub write_timeout: Duration,
    pub close_timeout: Duration,
    pub ping_interval: Duration,
    pub stats_interval: Duration,
    pub pointer_move_interval: Duration,
    pub connect_timeout: Duration,
    pub loop_tick: Duration,
    pub aimd_sample_interval: Duration,
    pub aimd_recover_after: Duration,
}

impl Default for Timings {
    fn default() -> Self {
        Self {
            tls_handshake: Duration::from_secs(5),
            auth_deadline: Duration::from_secs(5),
            idle_timeout: Duration::from_secs(15),
            write_timeout: Duration::from_secs(10),
            close_timeout: Duration::from_secs(1),
            ping_interval: Duration::from_secs(5),
            stats_interval: Duration::from_millis(500),
            pointer_move_interval: Duration::from_millis(16),
            connect_timeout: Duration::from_secs(5),
            loop_tick: Duration::from_millis(100),
            aimd_sample_interval: Duration::from_millis(500),
            aimd_recover_after: Duration::from_secs(2),
        }
    }
}

/// Core construction options including injectable platform seams.
#[derive(Clone)]
pub struct CoreConfig {
    pub timings: Timings,
    pub input_sink: Arc<dyn InputSink>,
    /// `None` disables video capture (tests without a synthetic source).
    pub frame_source: Option<FrameSourceFactory>,
    pub monitor_rect: RectProvider,
    /// When set, overrides OS adapter discovery for host addresses/diagnostics.
    pub local_addresses: Option<AddressProvider>,
}

impl Default for CoreConfig {
    fn default() -> Self {
        Self {
            timings: Timings::default(),
            input_sink: Arc::new(Win32InputSink),
            frame_source: Some(win32_frame_source_factory()),
            monitor_rect: Arc::new(win32_monitor_rect),
            local_addresses: None,
        }
    }
}

/// Production `SendInput` implementation.
pub struct Win32InputSink;

impl InputSink for Win32InputSink {
    fn pointer_move(&self, px: i32, py: i32, rect: ScreenRect) -> Result<(), String> {
        strandis_win32::send_mouse_move_absolute(
            px,
            py,
            rect.left,
            rect.top,
            rect.width,
            rect.height,
        )
        .map_err(|error| format!("pointer move failed: {error}"))
    }

    fn pointer_button(&self, button: PointerButtonKind, pressed: bool) -> Result<(), String> {
        let mapped = match button {
            PointerButtonKind::Left => strandis_win32::MouseButton::Left,
            PointerButtonKind::Right => strandis_win32::MouseButton::Right,
            PointerButtonKind::Middle => strandis_win32::MouseButton::Middle,
        };
        strandis_win32::send_mouse_button(mapped, pressed)
            .map_err(|error| format!("pointer button failed: {error}"))
    }

    fn wheel(&self, delta_x: i32, delta_y: i32) -> Result<(), String> {
        strandis_win32::send_wheel(delta_x, delta_y)
            .map_err(|error| format!("wheel failed: {error}"))
    }

    fn key(&self, vk: u16, extended: bool, up: bool) -> Result<(), String> {
        strandis_win32::inject_key(vk, extended, up)
            .map_err(|error| format!("key injection failed: {error}"))
    }

    fn text(&self, text: &str) -> Result<(), String> {
        strandis_win32::inject_unicode_text(text)
            .map_err(|error| format!("text injection failed: {error}"))
    }
}

struct WorkerFrameSource {
    worker: Option<strandis_win32::CaptureWorker>,
}

impl FrameSource for WorkerFrameSource {
    fn next_frame(&mut self, timeout: Duration) -> Result<Option<RawFrame>, String> {
        let worker = match self.worker.as_ref() {
            Some(worker) => worker,
            None => return Ok(None),
        };
        match worker.recv_timeout(timeout) {
            Ok(Some(frame)) => {
                let width = frame.width;
                let height = frame.height;
                let mut frame = frame;
                let pixels = std::mem::take(&mut frame.pixels);
                worker.recycle(frame);
                Ok(Some(RawFrame {
                    width,
                    height,
                    pixels,
                }))
            }
            Ok(None) => Ok(None),
            Err(error) => Err(error.to_string()),
        }
    }

    fn shutdown(&mut self) {
        if let Some(worker) = self.worker.take() {
            let _ = worker.shutdown();
        }
    }
}

/// Production frame source backed by the primary-monitor capture worker.
pub fn win32_frame_source_factory() -> FrameSourceFactory {
    Arc::new(|| {
        let worker =
            strandis_win32::CaptureWorker::spawn(strandis_win32::CaptureWorkerConfig::default())
                .map_err(|error| error.to_string())?;
        Ok(Box::new(WorkerFrameSource {
            worker: Some(worker),
        }) as Box<dyn FrameSource>)
    })
}

/// Production primary-monitor rectangle provider.
pub fn win32_monitor_rect() -> Result<ScreenRect, String> {
    let rect = strandis_win32::primary_monitor_rect().map_err(|error| error.to_string())?;
    Ok(ScreenRect {
        left: rect.left,
        top: rect.top,
        width: rect.width(),
        height: rect.height(),
    })
}

/// Production adapter address list.
pub fn win32_local_addresses() -> Vec<String> {
    match strandis_win32::local_ipv4_addresses() {
        Ok(list) => list
            .into_iter()
            .map(|address| address.to_string())
            .collect(),
        Err(_) => Vec::new(),
    }
}
