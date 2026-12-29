//! Monitor enumeration, signed monitor rectangles and DPI awareness.

use crate::error::CaptureError;
use std::mem::size_of;
use std::ptr;
use windows_sys::Win32::Foundation::{GetLastError, LPARAM, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, MonitorFromWindow, HDC, HMONITOR, MONITORINFO,
    MONITORINFOEXW, MONITOR_DEFAULTTOPRIMARY,
};
use windows_sys::Win32::UI::HiDpi::{
    GetAwarenessFromDpiAwarenessContext, GetThreadDpiAwarenessContext,
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    DPI_AWARENESS_PER_MONITOR_AWARE, DPI_AWARENESS_SYSTEM_AWARE, DPI_AWARENESS_UNAWARE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorInfo, CURSORINFO, CURSOR_SHOWING, MONITORINFOF_PRIMARY,
};

/// Signed screen-space rectangle in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub const fn width(self) -> i32 {
        self.right - self.left
    }

    pub const fn height(self) -> i32 {
        self.bottom - self.top
    }

    pub const fn contains(self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }

    fn from_win32(rect: RECT) -> Self {
        Self {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        }
    }
}

/// One monitor as reported by `EnumDisplayMonitors` + `GetMonitorInfoW`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonitorInfo {
    /// Device name such as `\\.\DISPLAY1`.
    pub device: String,
    /// Full monitor bounds in virtual-screen coordinates.
    pub rect: Rect,
    /// Work area (monitor bounds minus taskbar and appbars).
    pub work: Rect,
    /// True when the monitor carries `MONITORINFOF_PRIMARY`.
    pub is_primary: bool,
}

impl MonitorInfo {
    pub fn width(&self) -> i32 {
        self.rect.width()
    }

    pub fn height(&self) -> i32 {
        self.rect.height()
    }
}

/// Effective DPI awareness reported by the OS for the calling thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DpiAwareness {
    Unaware,
    SystemAware,
    PerMonitorAware,
    Invalid(i32),
}

impl DpiAwareness {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Unaware => "unaware",
            Self::SystemAware => "system-aware",
            Self::PerMonitorAware => "per-monitor-aware",
            Self::Invalid(_) => "invalid",
        }
    }
}

/// Result of requesting per-monitor-v2 DPI awareness for the process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DpiStatus {
    /// Whether `SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2)` succeeded.
    pub set_call_succeeded: bool,
    /// `GetLastError` from the failed call, or 0 on success.
    pub set_call_error: u32,
    /// Awareness actually in effect for the calling thread after the call.
    pub effective: DpiAwareness,
}

/// Request per-monitor-v2 DPI awareness for the process.
///
/// Safe to call more than once: a repeat call fails with `ERROR_ACCESS_DENIED`
/// (5) when awareness was already set, and `effective` still reports the
/// awareness that took effect. Call this before enumerating monitors or
/// capturing, on the thread that will enumerate the monitors.
pub fn enable_per_monitor_dpi_awareness() -> DpiStatus {
    let set_call_succeeded =
        unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) } != 0;
    let set_call_error = if set_call_succeeded {
        0
    } else {
        unsafe { GetLastError() }
    };
    let context = unsafe { GetThreadDpiAwarenessContext() };
    let raw_awareness = if context.is_null() {
        -1
    } else {
        unsafe { GetAwarenessFromDpiAwarenessContext(context) }
    };
    let effective = match raw_awareness {
        DPI_AWARENESS_UNAWARE => DpiAwareness::Unaware,
        DPI_AWARENESS_SYSTEM_AWARE => DpiAwareness::SystemAware,
        DPI_AWARENESS_PER_MONITOR_AWARE => DpiAwareness::PerMonitorAware,
        other => DpiAwareness::Invalid(other),
    };
    DpiStatus {
        set_call_succeeded,
        set_call_error,
        effective,
    }
}

struct EnumContext {
    monitors: Vec<MonitorInfo>,
    failure: Option<(usize, u32)>,
    visits: usize,
}

unsafe extern "system" fn enum_monitor_proc(
    hmonitor: HMONITOR,
    _hdc: HDC,
    _clip: *mut RECT,
    lparam: LPARAM,
) -> i32 {
    let context = unsafe { &mut *(lparam as *mut EnumContext) };
    let visit_index = context.visits;
    context.visits += 1;

    let mut info = MONITORINFOEXW {
        monitorInfo: MONITORINFO {
            cbSize: size_of::<MONITORINFOEXW>() as u32,
            rcMonitor: RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            rcWork: RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            dwFlags: 0,
        },
        szDevice: [0u16; 32],
    };

    let ok = unsafe {
        GetMonitorInfoW(
            hmonitor,
            (&mut info as *mut MONITORINFOEXW).cast::<MONITORINFO>(),
        )
    };
    if ok == 0 {
        let code = unsafe { GetLastError() };
        context.failure = Some((visit_index, code));
        return 0;
    }

    let name_len = info
        .szDevice
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(info.szDevice.len());
    let device = String::from_utf16_lossy(&info.szDevice[..name_len]);
    context.monitors.push(MonitorInfo {
        device,
        rect: Rect::from_win32(info.monitorInfo.rcMonitor),
        work: Rect::from_win32(info.monitorInfo.rcWork),
        is_primary: (info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0,
    });
    1
}

/// Enumerate all monitors. Order is normalized: primary first, then by
/// `(left, top, right, bottom, device)` so callers get deterministic output.
///
/// Call [`enable_per_monitor_dpi_awareness`] before enumerating on the thread
/// that will use the rectangles.
pub fn enumerate_monitors() -> Result<Vec<MonitorInfo>, CaptureError> {
    let mut context = EnumContext {
        monitors: Vec::new(),
        failure: None,
        visits: 0,
    };
    let context_ptr: *mut EnumContext = &mut context;
    let ok = unsafe {
        EnumDisplayMonitors(
            ptr::null_mut(),
            ptr::null(),
            Some(enum_monitor_proc),
            context_ptr as LPARAM,
        )
    };
    if let Some((device_index, code)) = context.failure {
        return Err(CaptureError::MonitorInfo { device_index, code });
    }
    if ok == 0 {
        return Err(CaptureError::EnumMonitors(unsafe { GetLastError() }));
    }
    if context.monitors.is_empty() {
        return Err(CaptureError::NoPrimaryMonitor);
    }
    context.monitors.sort_by(|a, b| {
        b.is_primary
            .cmp(&a.is_primary)
            .then_with(|| a.rect.left.cmp(&b.rect.left))
            .then_with(|| a.rect.top.cmp(&b.rect.top))
            .then_with(|| a.rect.right.cmp(&b.rect.right))
            .then_with(|| a.rect.bottom.cmp(&b.rect.bottom))
            .then_with(|| a.device.cmp(&b.device))
    });
    Ok(context.monitors)
}

/// Return the primary monitor's descriptor.
pub fn primary_monitor() -> Result<MonitorInfo, CaptureError> {
    enumerate_monitors()?
        .into_iter()
        .find(|monitor| monitor.is_primary)
        .ok_or(CaptureError::NoPrimaryMonitor)
}

/// Current cursor position and visibility from `GetCursorInfo`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CursorSnapshot {
    pub x: i32,
    pub y: i32,
    pub visible: bool,
}

/// Snapshot the cursor for diagnostics (is it visible, and on which monitor).
pub fn cursor_snapshot() -> Result<CursorSnapshot, CaptureError> {
    let mut info = CURSORINFO {
        cbSize: size_of::<CURSORINFO>() as u32,
        ..CURSORINFO::default()
    };
    if unsafe { GetCursorInfo(&mut info) } == 0 {
        return Err(CaptureError::GetCursorInfo(unsafe { GetLastError() }));
    }
    Ok(CursorSnapshot {
        x: info.ptScreenPos.x,
        y: info.ptScreenPos.y,
        visible: (info.flags & CURSOR_SHOWING) != 0 && !info.hCursor.is_null(),
    })
}

/// Fast primary-monitor rectangle lookup used to detect resolution or layout
/// changes between frames. Uses `MonitorFromWindow(NULL, MONITOR_DEFAULTTOPRIMARY)`
/// so it always resolves the primary monitor regardless of the cursor position.
pub fn primary_monitor_rect() -> Result<Rect, CaptureError> {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        rcMonitor: RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        },
        rcWork: RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        },
        dwFlags: 0,
    };
    let monitor = unsafe { MonitorFromWindow(ptr::null_mut(), MONITOR_DEFAULTTOPRIMARY) };
    if monitor.is_null() {
        return Err(CaptureError::MonitorQuery(unsafe { GetLastError() }));
    }
    if unsafe { GetMonitorInfoW(monitor, &mut info) } == 0 {
        return Err(CaptureError::MonitorQuery(unsafe { GetLastError() }));
    }
    Ok(Rect::from_win32(info.rcMonitor))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_math_handles_negative_origins() {
        let rect = Rect {
            left: -1920,
            top: -200,
            right: 0,
            bottom: 880,
        };
        assert_eq!(rect.width(), 1920);
        assert_eq!(rect.height(), 1080);
        assert!(rect.contains(-1, 0));
        assert!(!rect.contains(0, 0));
        assert!(rect.contains(-1920, -200));
        assert!(!rect.contains(-1921, 0));
    }

    #[test]
    fn default_sort_places_primary_first() {
        let mut monitors = [
            MonitorInfo {
                device: "\\\\.\\DISPLAY2".into(),
                rect: Rect {
                    left: -1920,
                    top: 0,
                    right: 0,
                    bottom: 1080,
                },
                work: Rect {
                    left: -1920,
                    top: 0,
                    right: 0,
                    bottom: 1040,
                },
                is_primary: false,
            },
            MonitorInfo {
                device: "\\\\.\\DISPLAY1".into(),
                rect: Rect {
                    left: 0,
                    top: 0,
                    right: 2560,
                    bottom: 1440,
                },
                work: Rect {
                    left: 0,
                    top: 0,
                    right: 2560,
                    bottom: 1400,
                },
                is_primary: true,
            },
        ];
        monitors.sort_by(|a, b| {
            b.is_primary
                .cmp(&a.is_primary)
                .then_with(|| a.rect.left.cmp(&b.rect.left))
                .then_with(|| a.rect.top.cmp(&b.rect.top))
                .then_with(|| a.rect.right.cmp(&b.rect.right))
                .then_with(|| a.rect.bottom.cmp(&b.rect.bottom))
                .then_with(|| a.device.cmp(&b.device))
        });
        assert!(monitors[0].is_primary);
        assert_eq!(monitors[0].device, "\\\\.\\DISPLAY1");
        assert_eq!(monitors[1].device, "\\\\.\\DISPLAY2");
    }
}
