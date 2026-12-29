//! GDI `BitBlt` capture backend for one monitor rectangle.
//!
//! Each frame is one `BitBlt` (plus optional cursor composition) straight
//! into the persistent top-down DIB memory; no `GetDIBits` runs in the
//! per-frame path.

use crate::capture::even_capture_size;
use crate::error::CaptureError;
use crate::monitor::{primary_monitor_rect, Rect};
use crate::surface::{cursor_render_state, DibSurface, ScreenDc};
use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::Graphics::Gdi::{BitBlt, CAPTUREBLT, SRCCOPY};

/// GDI capture state for one monitor rectangle. Thread-affine (owns GDI DCs).
pub(crate) struct GdiCapture {
    rect: Rect,
    width: u32,
    height: u32,
    surface: DibSurface,
}

impl GdiCapture {
    /// Create a GDI capture for an explicit virtual-screen rectangle.
    pub(crate) fn new(rect: Rect) -> Result<Self, CaptureError> {
        let (width, height) = even_capture_size(rect)?;
        let surface = DibSurface::create(width, height)?;
        Ok(Self {
            rect,
            width,
            height,
            surface,
        })
    }

    /// Re-query the primary monitor geometry and rebuild the DIB if the
    /// rectangle changed (resolution change, monitor swap). Returns `true`
    /// when the backing DIB was recreated.
    pub(crate) fn sync_geometry(&mut self) -> Result<bool, CaptureError> {
        let current = primary_monitor_rect()?;
        if current == self.rect {
            return Ok(false);
        }
        let (width, height) = even_capture_size(current)?;
        let surface = DibSurface::create(width, height)?;
        self.surface = surface;
        self.rect = current;
        self.width = width;
        self.height = height;
        Ok(true)
    }

    /// Borrow the packed DIB pixels (top-down BGRA).
    pub(crate) fn pixels(&self) -> &[u8] {
        self.surface.pixels()
    }

    /// Copy the screen pixels into the DIB and optionally composite the
    /// visible cursor. Returns whether a cursor was drawn into this frame.
    pub(crate) fn capture(&mut self, composite_cursor: bool) -> Result<bool, CaptureError> {
        self.sync_geometry()?;
        let screen = ScreenDc::acquire()?;
        let copied = unsafe {
            BitBlt(
                self.surface.mem_dc(),
                0,
                0,
                self.width as i32,
                self.height as i32,
                screen.0,
                self.rect.left,
                self.rect.top,
                SRCCOPY | CAPTUREBLT,
            )
        };
        if copied == 0 {
            return Err(CaptureError::BitBlt {
                width: self.width,
                height: self.height,
                code: unsafe { GetLastError() },
            });
        }

        let cursor_composited = if composite_cursor {
            let state = cursor_render_state(self.rect)?;
            self.surface.draw_cursor(self.rect, state)?
        } else {
            false
        };
        self.surface.flush()?;
        drop(screen);
        Ok(cursor_composited)
    }
}
