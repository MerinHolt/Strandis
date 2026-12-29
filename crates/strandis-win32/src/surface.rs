//! Shared GDI DIB surface, cursor composition state and row-packing helper.
//!
//! `DibSurface` owns a memory DC with a top-down 32-bpp `BI_RGB` DIB section.
//! GDI capture `BitBlt`s into it; DXGI capture copies packed desktop pixels
//! into it. Both then composite the cursor through the same `DrawIconEx`
//! path and read pixels straight from the DIB memory.

use crate::error::CaptureError;
use crate::monitor::Rect;
use std::mem::size_of;
use std::ptr;
use std::slice;
use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GdiFlush, GetDC, ReleaseDC,
    SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP, HDC, HGDIOBJ,
    RGBQUAD,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DrawIconEx, GetCursorInfo, GetIconInfo, CURSORINFO, CURSOR_SHOWING, DI_NORMAL, HICON, ICONINFO,
};

/// Screen DC guard so every early return releases the DC.
pub(crate) struct ScreenDc(pub(crate) HDC);

impl ScreenDc {
    pub(crate) fn acquire() -> Result<Self, CaptureError> {
        let hdc = unsafe { GetDC(ptr::null_mut()) };
        if hdc.is_null() {
            Err(CaptureError::ScreenDc(unsafe { GetLastError() }))
        } else {
            Ok(Self(hdc))
        }
    }
}

impl Drop for ScreenDc {
    fn drop(&mut self) {
        unsafe {
            ReleaseDC(ptr::null_mut(), self.0);
        }
    }
}

/// Temporary GDI bitmaps created by `GetIconInfo`; caller must delete them.
struct IconBitmaps {
    mask: HBITMAP,
    color: HBITMAP,
}

impl Drop for IconBitmaps {
    fn drop(&mut self) {
        unsafe {
            if !self.mask.is_null() {
                DeleteObject(self.mask);
            }
            if !self.color.is_null() {
                DeleteObject(self.color);
            }
        }
    }
}

/// Top-down 32-bpp DIB section selected into a memory DC.
pub(crate) struct DibSurface {
    mem_dc: HDC,
    bitmap: HBITMAP,
    old_bitmap: HGDIOBJ,
    bits: *mut u8,
    len: usize,
}

impl DibSurface {
    pub(crate) fn create(width: u32, height: u32) -> Result<Self, CaptureError> {
        let screen = ScreenDc::acquire()?;
        let mem_dc = unsafe { CreateCompatibleDC(screen.0) };
        if mem_dc.is_null() {
            return Err(CaptureError::MemoryDc(unsafe { GetLastError() }));
        }
        drop(screen);

        let header = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            biSizeImage: 0,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };
        let info = BITMAPINFO {
            bmiHeader: header,
            bmiColors: [RGBQUAD {
                rgbBlue: 0,
                rgbGreen: 0,
                rgbRed: 0,
                rgbReserved: 0,
            }],
        };
        let mut raw_bits: *mut core::ffi::c_void = ptr::null_mut();
        let bitmap = unsafe {
            CreateDIBSection(
                mem_dc,
                &info,
                DIB_RGB_COLORS,
                &mut raw_bits,
                ptr::null_mut(),
                0,
            )
        };
        if bitmap.is_null() || raw_bits.is_null() {
            let code = unsafe { GetLastError() };
            unsafe {
                if !bitmap.is_null() {
                    DeleteObject(bitmap);
                }
                DeleteDC(mem_dc);
            }
            return Err(CaptureError::DibSection(code));
        }

        let old_bitmap = unsafe { SelectObject(mem_dc, bitmap) };
        if old_bitmap.is_null() || old_bitmap as isize == -1 {
            let code = unsafe { GetLastError() };
            unsafe {
                DeleteObject(bitmap);
                DeleteDC(mem_dc);
            }
            return Err(CaptureError::SelectBitmap(code));
        }

        Ok(Self {
            mem_dc,
            bitmap,
            old_bitmap,
            bits: raw_bits.cast::<u8>(),
            len: width as usize * height as usize * 4,
        })
    }

    pub(crate) fn mem_dc(&self) -> HDC {
        self.mem_dc
    }

    /// Borrow the DIB pixels. Call [`Self::flush`] after GDI drawing first.
    pub(crate) fn pixels(&self) -> &[u8] {
        unsafe { slice::from_raw_parts(self.bits, self.len) }
    }

    /// Mutable view of the DIB pixels for direct row copies.
    pub(crate) fn pixels_mut(&mut self) -> &mut [u8] {
        unsafe { slice::from_raw_parts_mut(self.bits, self.len) }
    }

    /// Flush pending GDI drawing before reading the DIB memory.
    pub(crate) fn flush(&self) -> Result<(), CaptureError> {
        if unsafe { GdiFlush() } == 0 {
            Err(CaptureError::GdiFlush(unsafe { GetLastError() }))
        } else {
            Ok(())
        }
    }

    /// Draw the cursor described by `state` into the DIB. Returns `true`
    /// when the cursor lies inside `rect` and was drawn.
    pub(crate) fn draw_cursor(
        &mut self,
        rect: Rect,
        state: CursorRenderState,
    ) -> Result<bool, CaptureError> {
        if !state.visible_inside {
            return Ok(false);
        }
        let mut icon_info = ICONINFO::default();
        if unsafe { GetIconInfo(state.handle as HICON, &mut icon_info) } == 0 {
            return Err(CaptureError::GetIconInfo(unsafe { GetLastError() }));
        }
        let bitmaps = IconBitmaps {
            mask: icon_info.hbmMask,
            color: icon_info.hbmColor,
        };
        let draw_x = state.x - rect.left - icon_info.xHotspot as i32;
        let draw_y = state.y - rect.top - icon_info.yHotspot as i32;
        let drawn = unsafe {
            DrawIconEx(
                self.mem_dc,
                draw_x,
                draw_y,
                state.handle as HICON,
                0,
                0,
                0,
                ptr::null_mut(),
                DI_NORMAL,
            )
        };
        drop(bitmaps);
        if drawn == 0 {
            return Err(CaptureError::DrawIconEx(unsafe { GetLastError() }));
        }
        Ok(true)
    }
}

impl Drop for DibSurface {
    fn drop(&mut self) {
        unsafe {
            if !self.mem_dc.is_null() {
                if !self.old_bitmap.is_null() && self.old_bitmap as isize != -1 {
                    SelectObject(self.mem_dc, self.old_bitmap);
                }
                if !self.bitmap.is_null() {
                    DeleteObject(self.bitmap);
                }
                DeleteDC(self.mem_dc);
            }
        }
        self.mem_dc = ptr::null_mut();
        self.bitmap = ptr::null_mut();
        self.old_bitmap = ptr::null_mut();
        self.bits = ptr::null_mut();
        self.len = 0;
    }
}

/// Comparable description of the visible cursor relative to a monitor rect.
/// Used by DXGI capture to detect cursor-only changes while the desktop is
/// static (no new `AcquireNextFrame` result).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct CursorRenderState {
    pub visible_inside: bool,
    pub x: i32,
    pub y: i32,
    pub handle: isize,
}

/// Query `GetCursorInfo` and project it onto `rect`.
pub(crate) fn cursor_render_state(rect: Rect) -> Result<CursorRenderState, CaptureError> {
    let mut info = CURSORINFO {
        cbSize: size_of::<CURSORINFO>() as u32,
        ..CURSORINFO::default()
    };
    if unsafe { GetCursorInfo(&mut info) } == 0 {
        return Err(CaptureError::GetCursorInfo(unsafe { GetLastError() }));
    }
    if (info.flags & CURSOR_SHOWING) == 0 || info.hCursor.is_null() {
        return Ok(CursorRenderState::default());
    }
    let x = info.ptScreenPos.x;
    let y = info.ptScreenPos.y;
    if !rect.contains(x, y) {
        return Ok(CursorRenderState::default());
    }
    Ok(CursorRenderState {
        visible_inside: true,
        x,
        y,
        handle: info.hCursor as isize,
    })
}

/// Copy `height` rows of `width * 4` bytes from a source with arbitrary
/// `row_pitch` into a tight top-down BGRA buffer. Extra source pitch bytes
/// (alignment padding, or columns cropped to even width) are skipped.
pub(crate) fn copy_packed_rows(
    src: &[u8],
    row_pitch: usize,
    dst: &mut [u8],
    width: u32,
    height: u32,
) -> Result<(), CaptureError> {
    if width == 0 || height == 0 {
        return Err(CaptureError::InvalidSize { width, height });
    }
    let row_bytes = width as usize * 4;
    if row_pitch < row_bytes {
        return Err(CaptureError::InvalidPitch {
            row_pitch,
            row_bytes,
        });
    }
    let height = height as usize;
    let needed_src = row_pitch
        .checked_mul(height - 1)
        .and_then(|value| value.checked_add(row_bytes))
        .ok_or(CaptureError::InvalidPitch {
            row_pitch,
            row_bytes,
        })?;
    if src.len() < needed_src {
        return Err(CaptureError::BufferTooSmall {
            expected: needed_src,
            actual: src.len(),
        });
    }
    let needed_dst = row_bytes
        .checked_mul(height)
        .ok_or(CaptureError::InvalidSize {
            width,
            height: height as u32,
        })?;
    if dst.len() < needed_dst {
        return Err(CaptureError::BufferTooSmall {
            expected: needed_dst,
            actual: dst.len(),
        });
    }
    for row in 0..height {
        let src_start = row * row_pitch;
        let dst_start = row * row_bytes;
        dst[dst_start..dst_start + row_bytes]
            .copy_from_slice(&src[src_start..src_start + row_bytes]);
    }
    Ok(())
}

#[cfg(test)]
#[path = "surface_tests.rs"]
mod tests;
