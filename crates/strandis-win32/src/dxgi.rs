//! DXGI Desktop Duplication capture state and frame/cursor handling.
//!
//! Acquires frames from the primary output's duplication, copies desktop
//! pixels through the staging texture into the persistent DIB and composites
//! the visible cursor with GDI. A static desktop is served from the cached
//! last frame; cursor movement re-composites the saved desktop image.

use crate::dxgi_session::{dxgi_error, is_lost, DxgiSession};
use crate::error::CaptureError;
use crate::monitor::Rect;
use crate::surface::{cursor_render_state, CursorRenderState, DibSurface};
use windows::core::Interface;
use windows::Win32::Graphics::Direct3D11::{ID3D11Resource, ID3D11Texture2D};
use windows::Win32::Graphics::Dxgi::{
    IDXGIResource, DXGI_ERROR_WAIT_TIMEOUT, DXGI_OUTDUPL_FRAME_INFO,
};

const MAX_REINIT_ROUNDS: u32 = 3;
const MAX_REOPEN_ATTEMPTS: u32 = 3;

/// DXGI Desktop Duplication capture state for the primary monitor rectangle.
pub(crate) struct DxgiCapture {
    rect: Rect,
    width: u32,
    height: u32,
    wait_ms: u32,
    session: DxgiSession,
    surface: DibSurface,
    last_desktop_ready: bool,
    last_cursor: Option<CursorRenderState>,
}

impl DxgiCapture {
    pub(crate) fn new(
        rect: Rect,
        width: u32,
        height: u32,
        wait_ms: u32,
    ) -> Result<Self, CaptureError> {
        let session = DxgiSession::open(rect, width, height)?;
        let surface = DibSurface::create(width, height)?;
        Ok(Self {
            rect,
            width,
            height,
            wait_ms,
            session,
            surface,
            last_desktop_ready: false,
            last_cursor: None,
        })
    }

    /// Borrow the packed DIB pixels (top-down BGRA).
    pub(crate) fn pixels(&self) -> &[u8] {
        self.surface.pixels()
    }

    pub(crate) fn capture(&mut self, composite_cursor: bool) -> Result<bool, CaptureError> {
        let mut reinit_rounds = 0u32;
        loop {
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut resource: Option<IDXGIResource> = None;
            match unsafe {
                self.session
                    .duplication
                    .AcquireNextFrame(self.wait_ms, &mut info, &mut resource)
            } {
                Ok(()) => {
                    let handled = self.handle_new_frame(resource, composite_cursor);
                    let released = unsafe { self.session.duplication.ReleaseFrame() };
                    match handled {
                        Ok(drawn) => {
                            if let Err(error) = released {
                                return Err(dxgi_error("ReleaseFrame", error));
                            }
                            return Ok(drawn);
                        }
                        Err(CaptureError::DxgiUnavailable(reason))
                            if reinit_rounds < MAX_REINIT_ROUNDS =>
                        {
                            reinit_rounds += 1;
                            self.reopen(&format!("readback failed: {reason}"))?;
                            continue;
                        }
                        Err(error) => return Err(error),
                    }
                }
                Err(error) => {
                    let code = error.code();
                    if code == DXGI_ERROR_WAIT_TIMEOUT {
                        return self.handle_timeout(composite_cursor);
                    }
                    if is_lost(code) {
                        reinit_rounds += 1;
                        if reinit_rounds > MAX_REINIT_ROUNDS {
                            return Err(CaptureError::DxgiUnavailable(format!(
                                "desktop duplication lost repeatedly (hresult 0x{:08X})",
                                code.0 as u32
                            )));
                        }
                        self.reopen(&format!("AcquireNextFrame hresult 0x{:08X}", code.0 as u32))?;
                        continue;
                    }
                    return Err(CaptureError::Dxgi(format!(
                        "AcquireNextFrame failed (hresult 0x{:08X})",
                        code.0 as u32
                    )));
                }
            }
        }
    }

    fn handle_new_frame(
        &mut self,
        resource: Option<IDXGIResource>,
        composite_cursor: bool,
    ) -> Result<bool, CaptureError> {
        let dxgi_resource = resource.ok_or_else(|| {
            CaptureError::Dxgi("AcquireNextFrame returned no desktop resource".to_string())
        })?;
        let texture: ID3D11Texture2D = dxgi_resource
            .cast()
            .map_err(|error| dxgi_error("IDXGIResource as ID3D11Texture2D", error))?;
        let desktop: ID3D11Resource = texture
            .cast()
            .map_err(|error| dxgi_error("ID3D11Texture2D as ID3D11Resource", error))?;
        self.session
            .copy_into(&desktop, &mut self.surface, self.width, self.height)?;
        self.session.backup_from(&desktop);
        self.last_desktop_ready = true;
        if !composite_cursor {
            self.last_cursor = None;
            return Ok(false);
        }
        let state = cursor_render_state(self.rect)?;
        if !state.visible_inside {
            self.last_cursor = None;
            return Ok(false);
        }
        let drawn = self.surface.draw_cursor(self.rect, state)?;
        if drawn {
            self.surface.flush()?;
            self.last_cursor = Some(state);
        } else {
            self.last_cursor = None;
        }
        Ok(drawn)
    }

    fn handle_timeout(&mut self, composite_cursor: bool) -> Result<bool, CaptureError> {
        if !self.last_desktop_ready {
            return Err(CaptureError::FrameTimeout);
        }
        let desired = if composite_cursor {
            let state = cursor_render_state(self.rect)?;
            state.visible_inside.then_some(state)
        } else {
            None
        };
        if desired == self.last_cursor {
            return Ok(desired.is_some());
        }
        self.session
            .restore_backup(&mut self.surface, self.width, self.height)?;
        let drawn = match desired {
            Some(state) => {
                let drawn = self.surface.draw_cursor(self.rect, state)?;
                if drawn {
                    self.surface.flush()?;
                }
                drawn
            }
            None => false,
        };
        self.last_cursor = if drawn { desired } else { None };
        Ok(drawn)
    }

    fn reopen(&mut self, context: &str) -> Result<(), CaptureError> {
        let mut last_error = String::new();
        for _ in 0..MAX_REOPEN_ATTEMPTS {
            match DxgiSession::open(self.rect, self.width, self.height) {
                Ok(session) => {
                    self.session = session;
                    self.last_desktop_ready = false;
                    self.last_cursor = None;
                    return Ok(());
                }
                Err(error) => last_error = error.to_string(),
            }
        }
        Err(CaptureError::DxgiUnavailable(format!(
            "{context}; reinit failed: {last_error}"
        )))
    }
}
