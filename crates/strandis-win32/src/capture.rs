//! Primary-monitor capture facade selecting DXGI Desktop Duplication or GDI.
//!
//! `CaptureBackendPreference::Auto` tries DXGI first and falls back to GDI
//! when DXGI is unavailable, recording the reason in diagnostics. Explicit
//! `Dxgi` propagates initialization errors; `Gdi` skips DXGI entirely.

use crate::backend::{
    CaptureBackend, CaptureBackendPreference, CaptureDiagnostics, MonitorCaptureConfig,
};
use crate::dxgi::DxgiCapture;
use crate::error::CaptureError;
use crate::gdi::GdiCapture;
use crate::monitor::{primary_monitor_rect, Rect};

/// Borrowed view of the most recent frame. Pixels are top-down BGRA with no
/// row padding (`stride == width * 4`) and stay valid until the next call that
/// mutates the capture.
#[derive(Debug, Clone, Copy)]
pub struct CapturedFrame<'a> {
    pub width: u32,
    pub height: u32,
    /// Top-down BGRA pixels, `width * height * 4` bytes.
    pub pixels: &'a [u8],
    /// True when a visible cursor was drawn into this frame.
    pub cursor_composited: bool,
}

impl CapturedFrame<'_> {
    pub fn stride(&self) -> usize {
        self.width as usize * 4
    }
}

enum ActiveBackend {
    Dxgi(DxgiCapture),
    Gdi(GdiCapture),
}

/// Captures one monitor using DXGI Desktop Duplication or GDI `BitBlt`.
///
/// Instances are thread-affine: create and use them on the same thread
/// (the capture worker thread does this).
pub struct MonitorCapture {
    rect: Rect,
    width: u32,
    height: u32,
    config: MonitorCaptureConfig,
    diagnostics: CaptureDiagnostics,
    backend: ActiveBackend,
}

impl MonitorCapture {
    /// Create a capture targeting the current primary monitor.
    pub fn for_primary() -> Result<Self, CaptureError> {
        Self::for_primary_with(MonitorCaptureConfig::default())
    }

    /// Create a primary-monitor capture with explicit backend configuration.
    pub fn for_primary_with(config: MonitorCaptureConfig) -> Result<Self, CaptureError> {
        let rect = primary_monitor_rect()?;
        Self::new_with_config(rect, config)
    }

    /// Create a capture for an explicit rectangle in virtual-screen space.
    pub fn new(rect: Rect) -> Result<Self, CaptureError> {
        Self::new_with_config(rect, MonitorCaptureConfig::default())
    }

    /// Create a capture for `rect` with an explicit backend preference.
    pub fn new_with_backend(
        rect: Rect,
        backend: CaptureBackendPreference,
    ) -> Result<Self, CaptureError> {
        Self::new_with_config(
            rect,
            MonitorCaptureConfig {
                backend,
                ..MonitorCaptureConfig::default()
            },
        )
    }

    /// Create a capture for `rect` with explicit backend and wait settings.
    pub fn new_with_config(rect: Rect, config: MonitorCaptureConfig) -> Result<Self, CaptureError> {
        let (width, height) = even_capture_size(rect)?;
        let (backend, diagnostics) = build_capture(rect, width, height, config)?;
        Ok(Self {
            rect,
            width,
            height,
            config,
            diagnostics,
            backend,
        })
    }

    pub fn rect(&self) -> Rect {
        self.rect
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// Backend currently driving frame capture.
    pub fn backend(&self) -> CaptureBackend {
        self.diagnostics.active
    }

    /// Snapshot of requested/active backend and any fallback reason.
    pub fn diagnostics(&self) -> CaptureDiagnostics {
        self.diagnostics.clone()
    }

    /// Re-query the primary monitor geometry and rebuild the backend when the
    /// rectangle changed (resolution change, monitor swap). Returns `true`
    /// when capture resources were recreated.
    pub fn sync_geometry(&mut self) -> Result<bool, CaptureError> {
        let current = primary_monitor_rect()?;
        if current == self.rect {
            return Ok(false);
        }
        let (width, height) = even_capture_size(current)?;
        self.rebuild_current(current, width, height)?;
        Ok(true)
    }

    fn rebuild_current(&mut self, rect: Rect, width: u32, height: u32) -> Result<(), CaptureError> {
        let (backend, diagnostics) = match self.diagnostics.active {
            CaptureBackend::Gdi => {
                let gdi = GdiCapture::new(rect)?;
                let diagnostics = CaptureDiagnostics::new(
                    self.config.backend,
                    CaptureBackend::Gdi,
                    self.diagnostics.fallback_reason.clone(),
                );
                (ActiveBackend::Gdi(gdi), diagnostics)
            }
            CaptureBackend::Dxgi => match build_dxgi(rect, width, height, self.config) {
                Ok(dxgi) => (
                    ActiveBackend::Dxgi(dxgi),
                    CaptureDiagnostics::new(self.config.backend, CaptureBackend::Dxgi, None),
                ),
                Err(error) if self.config.backend == CaptureBackendPreference::Auto => {
                    let gdi = GdiCapture::new(rect)?;
                    (
                        ActiveBackend::Gdi(gdi),
                        CaptureDiagnostics::new(
                            self.config.backend,
                            CaptureBackend::Gdi,
                            Some(error.to_string()),
                        ),
                    )
                }
                Err(error) => return Err(error),
            },
        };
        self.backend = backend;
        self.diagnostics = diagnostics;
        self.rect = rect;
        self.width = width;
        self.height = height;
        Ok(())
    }

    /// Copy the current screen pixels and optionally composite the visible
    /// cursor. No `GetDIBits` call happens here.
    pub fn capture_frame(
        &mut self,
        composite_cursor: bool,
    ) -> Result<CapturedFrame<'_>, CaptureError> {
        self.sync_geometry()?;
        let (width, height) = (self.width, self.height);
        let outcome = match &mut self.backend {
            ActiveBackend::Gdi(gdi) => gdi.capture(composite_cursor),
            ActiveBackend::Dxgi(dxgi) => dxgi.capture(composite_cursor),
        };
        let cursor_composited = match outcome {
            Ok(drawn) => drawn,
            Err(CaptureError::DxgiUnavailable(reason))
                if self.config.backend == CaptureBackendPreference::Auto =>
            {
                let gdi = GdiCapture::new(self.rect)?;
                self.backend = ActiveBackend::Gdi(gdi);
                self.diagnostics = CaptureDiagnostics::new(
                    self.config.backend,
                    CaptureBackend::Gdi,
                    Some(format!("DXGI unavailable at runtime: {reason}")),
                );
                let ActiveBackend::Gdi(gdi) = &mut self.backend else {
                    return Err(CaptureError::DxgiUnavailable(reason));
                };
                gdi.capture(composite_cursor)?
            }
            Err(error) => return Err(error),
        };
        let pixels = match &self.backend {
            ActiveBackend::Gdi(gdi) => gdi.pixels(),
            ActiveBackend::Dxgi(dxgi) => dxgi.pixels(),
        };
        Ok(CapturedFrame {
            width,
            height,
            pixels,
            cursor_composited,
        })
    }
}

fn build_dxgi(
    rect: Rect,
    width: u32,
    height: u32,
    config: MonitorCaptureConfig,
) -> Result<DxgiCapture, CaptureError> {
    DxgiCapture::new(rect, width, height, config.clamped_wait_ms())
}

fn build_capture(
    rect: Rect,
    width: u32,
    height: u32,
    config: MonitorCaptureConfig,
) -> Result<(ActiveBackend, CaptureDiagnostics), CaptureError> {
    let (backend, fallback_reason) = match config.backend {
        CaptureBackendPreference::Gdi => (ActiveBackend::Gdi(GdiCapture::new(rect)?), None),
        CaptureBackendPreference::Dxgi => (
            ActiveBackend::Dxgi(build_dxgi(rect, width, height, config)?),
            None,
        ),
        CaptureBackendPreference::Auto => match build_dxgi(rect, width, height, config) {
            Ok(dxgi) => (ActiveBackend::Dxgi(dxgi), None),
            Err(error @ CaptureError::Dxgi(_)) | Err(error @ CaptureError::DxgiUnavailable(_)) => (
                ActiveBackend::Gdi(GdiCapture::new(rect)?),
                Some(error.to_string()),
            ),
            Err(error) => return Err(error),
        },
    };
    let active = match backend {
        ActiveBackend::Dxgi(_) => CaptureBackend::Dxgi,
        ActiveBackend::Gdi(_) => CaptureBackend::Gdi,
    };
    Ok((
        backend,
        CaptureDiagnostics::new(config.backend, active, fallback_reason),
    ))
}

/// Validate the rectangle and normalize it to even dimensions so JPEG chroma
/// subsampling and the DIB stride stay aligned.
pub(crate) fn even_capture_size(rect: Rect) -> Result<(u32, u32), CaptureError> {
    let width = rect.width();
    let height = rect.height();
    if width <= 0 || height <= 0 {
        return Err(CaptureError::InvalidSize {
            width: width.max(0) as u32,
            height: height.max(0) as u32,
        });
    }
    let even_width = (width as u32) & !1;
    let even_height = (height as u32) & !1;
    if even_width == 0 || even_height == 0 {
        return Err(CaptureError::InvalidSize {
            width: width as u32,
            height: height as u32,
        });
    }
    Ok((even_width, even_height))
}

#[cfg(test)]
#[path = "capture_tests.rs"]
mod tests;
