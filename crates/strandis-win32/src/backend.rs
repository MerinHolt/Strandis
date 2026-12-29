//! Capture backend selection types, monitor capture configuration and
//! diagnostics shared by `MonitorCapture`, the worker and the benchmark.

use std::fmt;
use std::str::FromStr;

/// Active frame-capture backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureBackend {
    /// DXGI Desktop Duplication of the primary monitor.
    Dxgi,
    /// GDI `BitBlt` into a top-down DIB section (fallback path).
    Gdi,
}

impl CaptureBackend {
    /// Stable lowercase label used in diagnostics and benchmark output.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Dxgi => "dxgi",
            Self::Gdi => "gdi",
        }
    }
}

impl fmt::Display for CaptureBackend {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// Requested backend preference. `Auto` tries DXGI for the primary monitor
/// and falls back to GDI when DXGI is unavailable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CaptureBackendPreference {
    /// Try DXGI Desktop Duplication first, fall back to GDI.
    #[default]
    Auto,
    /// Require DXGI Desktop Duplication; init failure is an error.
    Dxgi,
    /// Force the GDI `BitBlt` backend.
    Gdi,
}

impl CaptureBackendPreference {
    /// Stable lowercase label used in diagnostics and CLI flags.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Dxgi => "dxgi",
            Self::Gdi => "gdi",
        }
    }
}

impl fmt::Display for CaptureBackendPreference {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

impl FromStr for CaptureBackendPreference {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value.to_ascii_lowercase().as_str() {
            "auto" => Ok(Self::Auto),
            "dxgi" => Ok(Self::Dxgi),
            "gdi" => Ok(Self::Gdi),
            other => Err(format!(
                "invalid backend '{other}' (expected auto, dxgi or gdi)"
            )),
        }
    }
}

/// Backend diagnostics exposed by `MonitorCapture` and `CaptureWorker`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureDiagnostics {
    /// Backend preference the caller supplied.
    pub requested: CaptureBackendPreference,
    /// Backend actually driving frame capture.
    pub active: CaptureBackend,
    /// Why `Auto` fell back to GDI, or why DXGI was replaced at runtime.
    pub fallback_reason: Option<String>,
}

impl CaptureDiagnostics {
    pub(crate) fn new(
        requested: CaptureBackendPreference,
        active: CaptureBackend,
        fallback_reason: Option<String>,
    ) -> Self {
        Self {
            requested,
            active,
            fallback_reason,
        }
    }
}

/// Configuration for [`crate::MonitorCapture`] backend selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonitorCaptureConfig {
    /// Backend preference (`Auto` by default).
    pub backend: CaptureBackendPreference,
    /// DXGI `AcquireNextFrame` wait in milliseconds, clamped to `1..=100`.
    pub frame_wait_ms: u32,
}

impl MonitorCaptureConfig {
    /// Default DXGI wait: one 60 Hz frame interval (rounded to milliseconds).
    pub const DEFAULT_FRAME_WAIT_MS: u32 = 30;
    /// Smallest accepted DXGI wait.
    pub const MIN_FRAME_WAIT_MS: u32 = 1;
    /// Largest accepted DXGI wait.
    pub const MAX_FRAME_WAIT_MS: u32 = 100;

    /// Clamp the configured wait into the supported short-wait range.
    pub const fn clamped_wait_ms(self) -> u32 {
        if self.frame_wait_ms < Self::MIN_FRAME_WAIT_MS {
            Self::MIN_FRAME_WAIT_MS
        } else if self.frame_wait_ms > Self::MAX_FRAME_WAIT_MS {
            Self::MAX_FRAME_WAIT_MS
        } else {
            self.frame_wait_ms
        }
    }
}

impl Default for MonitorCaptureConfig {
    fn default() -> Self {
        Self {
            backend: CaptureBackendPreference::Auto,
            frame_wait_ms: Self::DEFAULT_FRAME_WAIT_MS,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preference_parsing_is_case_insensitive() {
        assert_eq!("auto".parse(), Ok(CaptureBackendPreference::Auto));
        assert_eq!("DXGI".parse(), Ok(CaptureBackendPreference::Dxgi));
        assert_eq!("Gdi".parse(), Ok(CaptureBackendPreference::Gdi));
        assert!("gpu".parse::<CaptureBackendPreference>().is_err());
        assert_eq!(CaptureBackendPreference::default().label(), "auto");
        assert_eq!(CaptureBackend::Dxgi.label(), "dxgi");
        assert_eq!(CaptureBackend::Gdi.label(), "gdi");
    }

    #[test]
    fn wait_is_clamped_to_short_range() {
        let mut config = MonitorCaptureConfig::default();
        assert_eq!(config.clamped_wait_ms(), 30);
        config.frame_wait_ms = 0;
        assert_eq!(config.clamped_wait_ms(), 1);
        config.frame_wait_ms = 16;
        assert_eq!(config.clamped_wait_ms(), 16);
        config.frame_wait_ms = 500;
        assert_eq!(config.clamped_wait_ms(), 100);
    }
}
