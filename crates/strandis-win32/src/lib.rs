//! Windows capture, input, network and path primitives for Strandis v1.
//!
//! This crate is the only place in the repository allowed to contain `unsafe`.
//! All Win32 calls are confined to the platform modules here: monitor capture
//! (DXGI Desktop Duplication with GDI fallback), `SendInput` injection,
//! adapter/TUN diagnostics, known folders and user-only directory ACLs.

#[cfg(not(windows))]
compile_error!("strandis-win32 targets Windows only");

mod dxgi;
mod dxgi_session;
mod gdi;
mod surface;

pub mod autostart;
pub mod backend;
pub mod capture;
pub mod codec;
pub mod error;
pub mod input;
pub mod monitor;
pub mod network;
pub mod paths;
pub mod power;
pub mod security;
pub mod worker;

pub use autostart::{autostart_enabled, format_autostart_command, set_autostart};
pub use backend::{
    CaptureBackend, CaptureBackendPreference, CaptureDiagnostics, MonitorCaptureConfig,
};
pub use capture::{CapturedFrame, MonitorCapture};
pub use codec::{
    encode_bgra_to_jpeg, even_dimensions, looks_like_jpeg, parse_sof_dimensions, EncodeQuality,
    EncodedJpeg,
};
pub use error::CaptureError;
pub use input::{
    inject_key, inject_unicode_text, input_desktop_size, normalize_to_pixel, send_mouse_button,
    send_mouse_move_absolute, send_wheel, virtual_screen_rect, MouseButton,
};
pub use monitor::{
    cursor_snapshot, enable_per_monitor_dpi_awareness, enumerate_monitors, primary_monitor,
    primary_monitor_rect, CursorSnapshot, DpiAwareness, DpiStatus, MonitorInfo, Rect,
};
pub use network::{default_route_is_tun, list_adapters, local_ipv4_addresses, AdapterInfo};
pub use paths::{known_folder_local_app_data, known_folder_roaming_app_data};
pub use power::KeepAwake;
pub use security::ensure_user_only_directory;
pub use worker::{CaptureWorker, CaptureWorkerConfig, CapturedFrameData, WorkerCounters};
