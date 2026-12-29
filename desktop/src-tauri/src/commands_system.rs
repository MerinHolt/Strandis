//! Windows system integration commands: per-user autostart registration.

use strandis_core::StrandisError;

/// Reads whether Strandis is registered to start at sign-in.
#[tauri::command]
pub async fn autostart_get() -> Result<bool, StrandisError> {
    strandis_win32::autostart_enabled().map_err(StrandisError::internal)
}

/// Enables or disables per-user autostart and returns the resulting state.
#[tauri::command]
pub async fn autostart_set(enabled: bool) -> Result<bool, StrandisError> {
    strandis_win32::set_autostart(enabled).map_err(StrandisError::internal)
}
