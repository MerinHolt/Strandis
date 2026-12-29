//! Typed error surface for monitor enumeration, capture, cursor composition,
//! JPEG encoding, input injection, network diagnostics and app directories.
//! Every Win32 failure carries the `GetLastError` / `HRESULT` / `WIN32_ERROR`
//! code captured immediately after the failing call.

use std::fmt;

/// Errors returned by `strandis-win32`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaptureError {
    /// `EnumDisplayMonitors` returned zero without a callback failure.
    EnumMonitors(u32),
    /// `GetMonitorInfoW` failed for the monitor at the given visit index.
    MonitorInfo { device_index: usize, code: u32 },
    /// Enumeration succeeded but no monitor reported `MONITORINFOF_PRIMARY`.
    NoPrimaryMonitor,
    /// Fast primary-monitor lookup (`MonitorFromWindow`/`GetMonitorInfoW`) failed.
    MonitorQuery(u32),
    /// `GetDC(NULL)` returned a null handle.
    ScreenDc(u32),
    /// `CreateCompatibleDC` returned a null handle.
    MemoryDc(u32),
    /// `CreateDIBSection` returned a null handle or null pixel pointer.
    DibSection(u32),
    /// `SelectObject` failed to select the DIB into the memory DC.
    SelectBitmap(u32),
    /// `BitBlt` failed for a frame of the given size.
    BitBlt { width: u32, height: u32, code: u32 },
    /// `GdiFlush` failed before reading the DIB pixels.
    GdiFlush(u32),
    /// `GetCursorInfo` failed.
    GetCursorInfo(u32),
    /// `GetIconInfo` failed for the current cursor handle.
    GetIconInfo(u32),
    /// `DrawIconEx` failed while compositing the cursor.
    DrawIconEx(u32),
    /// Monitor rectangle has a zero or negative extent, or exceeds JPEG limits.
    InvalidSize { width: u32, height: u32 },
    /// Source BGRA buffer is smaller than `width * height * 4` bytes.
    BufferTooSmall { expected: usize, actual: usize },
    /// A source row pitch is smaller than the packed row byte width.
    InvalidPitch { row_pitch: usize, row_bytes: usize },
    /// JPEG quality lies outside the supported 40..=85 range.
    InvalidQuality(u8),
    /// `jpeg-encoder` rejected the frame.
    Encode(String),
    /// The capture worker thread could not be spawned.
    ThreadSpawn(String),
    /// The capture worker thread panicked.
    WorkerPanicked,
    /// The capture worker stopped or disconnected before delivering a frame.
    WorkerStopped,
    /// DXGI Desktop Duplication failed at runtime (message includes context).
    Dxgi(String),
    /// DXGI Desktop Duplication is unsupported for the output or session.
    DxgiUnavailable(String),
    /// No new desktop frame or cursor change arrived within the capture wait.
    FrameTimeout,
    /// `SendInput` injected fewer events than requested.
    SendInput {
        injected: u32,
        expected: u32,
        code: u32,
    },
    /// Input desktop metrics were invalid or unavailable.
    Input(String),
    /// `GetAdaptersAddresses` failed with the given Win32 error code.
    Network(u32),
    /// `SHGetKnownFolderPath` failed for the named known folder.
    KnownFolder { folder: &'static str, code: u32 },
    /// Local filesystem operation failed while preparing an app directory.
    Io(String),
    /// Win32 security API failed while applying the user-only ACL.
    Security { stage: &'static str, code: u32 },
}

impl fmt::Display for CaptureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EnumMonitors(code) => {
                write!(f, "EnumDisplayMonitors failed (win32 error {code})")
            }
            Self::MonitorInfo { device_index, code } => write!(
                f,
                "GetMonitorInfoW failed for monitor #{device_index} (win32 error {code})"
            ),
            Self::NoPrimaryMonitor => {
                write!(f, "no primary monitor reported by EnumDisplayMonitors")
            }
            Self::MonitorQuery(code) => {
                write!(f, "primary monitor query failed (win32 error {code})")
            }
            Self::ScreenDc(code) => write!(f, "GetDC(NULL) failed (win32 error {code})"),
            Self::MemoryDc(code) => {
                write!(f, "CreateCompatibleDC failed (win32 error {code})")
            }
            Self::DibSection(code) => {
                write!(f, "CreateDIBSection failed (win32 error {code})")
            }
            Self::SelectBitmap(code) => {
                write!(f, "SelectObject(DIB) failed (win32 error {code})")
            }
            Self::BitBlt {
                width,
                height,
                code,
            } => {
                write!(f, "BitBlt {width}x{height} failed (win32 error {code})")
            }
            Self::GdiFlush(code) => write!(f, "GdiFlush failed (win32 error {code})"),
            Self::GetCursorInfo(code) => {
                write!(f, "GetCursorInfo failed (win32 error {code})")
            }
            Self::GetIconInfo(code) => write!(f, "GetIconInfo failed (win32 error {code})"),
            Self::DrawIconEx(code) => write!(f, "DrawIconEx failed (win32 error {code})"),
            Self::InvalidSize { width, height } => {
                write!(f, "invalid image size {width}x{height}")
            }
            Self::BufferTooSmall { expected, actual } => write!(
                f,
                "BGRA buffer too small: expected at least {expected} bytes, got {actual}"
            ),
            Self::InvalidPitch {
                row_pitch,
                row_bytes,
            } => write!(
                f,
                "row pitch {row_pitch} is smaller than packed row width {row_bytes}"
            ),
            Self::InvalidQuality(value) => {
                write!(f, "JPEG quality {value} outside supported range 40..=85")
            }
            Self::Encode(message) => write!(f, "JPEG encoding failed: {message}"),
            Self::ThreadSpawn(message) => {
                write!(f, "failed to spawn capture thread: {message}")
            }
            Self::WorkerPanicked => write!(f, "capture worker thread panicked"),
            Self::WorkerStopped => {
                write!(f, "capture worker stopped before delivering a frame")
            }
            Self::Dxgi(message) => write!(f, "DXGI capture failed: {message}"),
            Self::DxgiUnavailable(message) => {
                write!(f, "DXGI desktop duplication unavailable: {message}")
            }
            Self::FrameTimeout => write!(f, "no new frame or cursor change within capture wait"),
            Self::SendInput {
                injected,
                expected,
                code,
            } => write!(
                f,
                "SendInput injected {injected} of {expected} events (win32 error {code})"
            ),
            Self::Input(message) => write!(f, "input error: {message}"),
            Self::Network(code) => write!(f, "GetAdaptersAddresses failed (win32 error {code})"),
            Self::KnownFolder { folder, code } => write!(
                f,
                "SHGetKnownFolderPath({folder}) failed (hresult 0x{code:08X})"
            ),
            Self::Io(message) => write!(f, "filesystem error: {message}"),
            Self::Security { stage, code } => {
                write!(f, "security setup failed at {stage} (win32 error {code})")
            }
        }
    }
}

impl std::error::Error for CaptureError {}
