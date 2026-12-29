//! Host stream control: effective settings, adaptation and latest-frame slot.

use crate::frames::encode_server_frame;
use crate::platform::CoreConfig;
use crate::types::{EffectiveStream, StreamConfig, StreamStateName};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use strandis_protocol as protocol;
use tokio::sync::Notify;

const MIN_WIDTH: u16 = 640;
const MAX_WIDTH: u16 = 2560;

/// One encoded frame waiting for the writer (queue depth is one).
#[derive(Debug, Clone)]
pub struct VideoFrame {
    pub frame_id: u32,
    pub jpeg: Vec<u8>,
}

/// Depth-one latest-frame slot with stale replacement.
pub struct VideoSlot {
    inner: Mutex<Option<VideoFrame>>,
    pub notify: Notify,
}

impl VideoSlot {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(None),
            notify: Notify::new(),
        }
    }

    /// Stores the newest frame; returns `true` when a stale pending frame was dropped.
    pub fn set(&self, frame: VideoFrame) -> bool {
        let mut guard = match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        let replaced = guard.replace(frame).is_some();
        drop(guard);
        self.notify.notify_one();
        replaced
    }

    pub fn take(&self) -> Option<VideoFrame> {
        self.clear()
    }

    /// Discards any pending frame so stale video is never written after a state change.
    pub fn clear(&self) -> Option<VideoFrame> {
        let mut guard = match self.inner.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.take()
    }
}

impl Default for VideoSlot {
    fn default() -> Self {
        Self::new()
    }
}

/// Effective stream state and adaptive controller state.
#[derive(Debug, Clone)]
pub struct StreamControl {
    pub requested: StreamConfig,
    pub effective: EffectiveStream,
    pub native_width: u32,
    pub native_height: u32,
    pub running: bool,
    pub state: StreamStateName,
    pub reason: Option<String>,
    pub last_degrade_at: Option<Instant>,
}

/// Computes effective dimensions/settings from a request and native monitor size.
pub fn compute_effective(
    requested: StreamConfig,
    native_width: u32,
    native_height: u32,
) -> EffectiveStream {
    let native_w = native_width.max(2);
    let native_h = native_height.max(2);
    let native_w_even = (native_w & !1).max(2);
    let capped = (requested.max_width as u32)
        .min(native_w)
        .min(MAX_WIDTH as u32);
    let width = ((capped & !1).max(2).min(native_w_even)) as u16;
    let height = aspect_height(width, native_w, native_h);
    EffectiveStream {
        width,
        height,
        fps: requested.max_fps.clamp(5, 24),
        quality: requested.quality.clamp(40, 85),
    }
}

fn aspect_height(width: u16, native_w: u32, native_h: u32) -> u16 {
    let raw = (u64::from(native_h) * u64::from(width) + u64::from(native_w) / 2)
        / u64::from(native_w.max(1));
    let even = (raw & !1).clamp(2, 8192);
    even as u16
}

/// Native primary-monitor dimensions for stream math.
pub fn native_size(config: &CoreConfig) -> (u32, u32) {
    match (config.monitor_rect)() {
        Ok(rect) if rect.width > 0 && rect.height > 0 => (rect.width as u32, rect.height as u32),
        _ => (1920, 1080),
    }
}

impl StreamControl {
    pub fn new(requested: StreamConfig, native_width: u32, native_height: u32) -> Self {
        let effective = compute_effective(requested, native_width, native_height);
        Self {
            requested,
            effective,
            native_width: native_width.max(2),
            native_height: native_height.max(2),
            running: true,
            state: StreamStateName::Running,
            reason: None,
            last_degrade_at: None,
        }
    }

    pub fn apply_request(&mut self, requested: StreamConfig) {
        let healthy = self.running
            && !matches!(
                self.state,
                StreamStateName::Error | StreamStateName::Stopped
            );
        if !healthy {
            return;
        }
        self.requested = requested;
        self.effective = compute_effective(requested, self.native_width, self.native_height);
        self.state = StreamStateName::Running;
        self.reason = None;
        self.last_degrade_at = None;
    }

    /// Minimum effective width that still stays within the native monitor.
    fn min_width(&self) -> u16 {
        let native_even = ((self.native_width.max(2)) & !1).max(2);
        MIN_WIDTH.min(native_even as u16)
    }

    /// Degrades one adaptive step; returns `true` when `effective` changed.
    pub fn degrade(&mut self, reason: &str) -> bool {
        let mut changed = false;
        let min_width = u32::from(self.min_width());
        if self.effective.quality > 40 {
            self.effective.quality = self.effective.quality.saturating_sub(10).max(40);
            changed = true;
        } else if self.effective.fps > 5 {
            let next = ((f32::from(self.effective.fps) * 0.7).floor() as u8).max(5);
            if next < self.effective.fps {
                self.effective.fps = next;
                changed = true;
            }
        } else if u32::from(self.effective.width) > min_width {
            let target = ((f32::from(self.effective.width) * 0.8).floor() as u32).max(min_width);
            let even = ((target & !1).max(min_width)) as u16;
            if even < self.effective.width {
                self.effective.width = even;
                self.effective.height = aspect_height(even, self.native_width, self.native_height);
                changed = true;
            }
        }
        if changed {
            self.reason = Some(reason.to_string());
            self.last_degrade_at = Some(Instant::now());
        }
        changed
    }

    /// Recovers one incremental step toward the requested settings.
    pub fn recover(&mut self) -> bool {
        let target = compute_effective(self.requested, self.native_width, self.native_height);
        let mut changed = false;
        if self.effective.quality < target.quality {
            self.effective.quality = (self.effective.quality + 10).min(target.quality);
            changed = true;
        } else if self.effective.fps < target.fps {
            self.effective.fps = (self.effective.fps + 1).min(target.fps);
            changed = true;
        } else if self.effective.width < target.width {
            let next =
                ((f32::from(self.effective.width) * 1.25).ceil() as u32).min(target.width as u32);
            let even = (next & !1).max(self.effective.width as u32) as u16;
            if even > self.effective.width {
                self.effective.width = even;
                self.effective.height = aspect_height(even, self.native_width, self.native_height);
                changed = true;
            }
        }
        if changed {
            self.reason = Some("Adaptive stream recovered".to_string());
        }
        changed
    }

    pub fn to_message(&self) -> protocol::ServerMessage {
        protocol::ServerMessage::StreamState(protocol::StreamState {
            state: match self.state {
                StreamStateName::Running => protocol::StreamStateKind::Running,
                StreamStateName::Paused => protocol::StreamStateKind::Paused,
                StreamStateName::Stopped => protocol::StreamStateKind::Stopped,
                StreamStateName::Error => protocol::StreamStateKind::Error,
            },
            requested: self.requested.to_protocol(),
            effective: self.effective.to_protocol(),
            reason: self.reason.clone(),
        })
    }
}

/// Degrades the shared stream once and returns the encoded `streamState` frame.
pub fn degrade_frame(control: &Arc<Mutex<StreamControl>>, reason: &str) -> Option<Vec<u8>> {
    let message = {
        let mut guard = match control.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if !guard.running || guard.state != StreamStateName::Running || !guard.degrade(reason) {
            return None;
        }
        guard.to_message()
    };
    encode_server_frame(protocol::Phase::PostAuth, &message).ok()
}

/// Advances one adaptive recovery step and returns the encoded `streamState` frame.
pub fn recover_frame(
    control: &Arc<Mutex<StreamControl>>,
    recover_after: Duration,
) -> Option<Vec<u8>> {
    let message = {
        let mut guard = match control.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if !guard.running || guard.state != StreamStateName::Running {
            return None;
        }
        let last = guard.last_degrade_at?;
        if last.elapsed() < recover_after || !guard.recover() {
            return None;
        }
        guard.last_degrade_at = Some(Instant::now());
        guard.to_message()
    };
    encode_server_frame(protocol::Phase::PostAuth, &message).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(max_width: u16, max_fps: u8, quality: u8) -> StreamConfig {
        StreamConfig {
            max_width,
            max_fps,
            quality,
        }
    }

    #[test]
    fn tiny_native_monitor_never_upscales() {
        let effective = compute_effective(request(1600, 15, 55), 320, 240);
        assert_eq!((effective.width, effective.height), (320, 240));
        let lower = compute_effective(request(640, 10, 50), 320, 240);
        assert_eq!((lower.width, lower.height), (320, 240));
    }

    #[test]
    fn odd_native_dimensions_round_to_even() {
        let effective = compute_effective(request(1600, 15, 55), 319, 201);
        assert_eq!(effective.width % 2, 0);
        assert_eq!(effective.height % 2, 0);
        assert!(effective.width <= 318);
        assert!(effective.height <= 200);
    }

    #[test]
    fn width_clamps_and_preserves_aspect() {
        let wide = compute_effective(request(3000, 24, 85), 3840, 2160);
        assert_eq!((wide.width, wide.height), (2560, 1440));
        assert_eq!((wide.fps, wide.quality), (24, 85));
        let hd = compute_effective(request(1280, 10, 50), 1920, 1080);
        assert_eq!((hd.width, hd.height), (1280, 720));
        let odd_request = compute_effective(request(1601, 15, 55), 1920, 1080);
        assert_eq!(odd_request.width, 1600);
        assert_eq!(odd_request.height, 900);
    }

    #[test]
    fn degrade_respects_small_native_floor() {
        let mut control = StreamControl::new(request(640, 5, 40), 320, 240);
        assert!(!control.degrade("no change"));
        assert_eq!(control.effective.width, 320);
        assert!(control.effective.height <= 240);
    }

    #[test]
    fn apply_request_does_not_revive_dead_stream() {
        let mut control = StreamControl::new(request(1600, 15, 55), 1920, 1080);
        control.running = false;
        control.state = StreamStateName::Error;
        control.reason = Some("capture failed".to_string());
        control.apply_request(request(1280, 10, 50));
        assert_eq!(control.requested, request(1600, 15, 55));
        assert_eq!(
            (control.effective.width, control.effective.height),
            (1600, 900)
        );
        assert_eq!(control.state, StreamStateName::Error);
        assert_eq!(control.reason.as_deref(), Some("capture failed"));
        let mut stopped = StreamControl::new(request(1600, 15, 55), 1920, 1080);
        stopped.state = StreamStateName::Stopped;
        stopped.apply_request(request(640, 5, 40));
        assert_eq!(stopped.state, StreamStateName::Stopped);
        assert_eq!(stopped.requested, request(1600, 15, 55));
        control.running = true;
        control.state = StreamStateName::Running;
        control.apply_request(request(640, 5, 40));
        assert_eq!(control.state, StreamStateName::Running);
        assert_eq!(control.requested, request(640, 5, 40));
        assert!(control.reason.is_none());
    }

    #[test]
    fn adaptation_helpers_ignore_non_running_stream() {
        let control = Arc::new(Mutex::new(StreamControl::new(
            request(1600, 15, 55),
            1920,
            1080,
        )));
        assert!(degrade_frame(&control, "backpressure").is_some());
        {
            let mut guard = control.lock().expect("control lock");
            guard.running = false;
            guard.state = StreamStateName::Error;
            guard.reason = Some("capture failed".to_string());
        }
        let before = {
            let guard = control.lock().expect("control lock");
            (guard.effective, guard.reason.clone())
        };
        assert!(recover_frame(&control, Duration::ZERO).is_none());
        assert!(degrade_frame(&control, "ignored").is_none());
        let guard = control.lock().expect("control lock");
        assert_eq!(guard.effective, before.0);
        assert_eq!(guard.reason, before.1);
    }
}
