//! Host-side commands of the renderer IPC contract.

use std::sync::Arc;

use strandis_core::{Core, HostStatus, NetworkDiagnostics, StrandisError};
use tauri::State;

use crate::shell_state::ShellState;

#[tauri::command]
pub async fn host_get_status(core: State<'_, Arc<Core>>) -> Result<HostStatus, StrandisError> {
    core.host_get_status().await
}

#[tauri::command]
pub async fn host_start(
    core: State<'_, Arc<Core>>,
    shell: State<'_, Arc<ShellState>>,
) -> Result<HostStatus, StrandisError> {
    match core.host_start().await {
        Ok(status) => {
            shell.set_host_running(status.running);
            Ok(status)
        }
        Err(error) => {
            sync_host_running(&core, &shell).await;
            Err(error)
        }
    }
}

#[tauri::command]
pub async fn host_stop(
    core: State<'_, Arc<Core>>,
    shell: State<'_, Arc<ShellState>>,
) -> Result<HostStatus, StrandisError> {
    match core.host_stop().await {
        Ok(status) => {
            shell.set_host_running(status.running);
            Ok(status)
        }
        Err(error) => {
            sync_host_running(&core, &shell).await;
            Err(error)
        }
    }
}

/// Reconciles shell keep-awake state with the core's current host status.
async fn sync_host_running(core: &Core, shell: &ShellState) {
    match core.host_get_status().await {
        Ok(status) => shell.set_host_running(status.running),
        Err(error) => {
            eprintln!("[strandis] failed to read host status after command error: {error}");
        }
    }
}

#[tauri::command]
pub async fn host_set_control(
    core: State<'_, Arc<Core>>,
    control: bool,
) -> Result<HostStatus, StrandisError> {
    core.host_set_control(control).await
}

#[tauri::command]
pub async fn host_reset_limiter(core: State<'_, Arc<Core>>) -> Result<HostStatus, StrandisError> {
    core.host_reset_limiter().await
}

/// `request_id` maps to the renderer key `requestId` via Tauri's default
/// camelCase argument renaming.
#[tauri::command]
pub async fn host_approve(
    core: State<'_, Arc<Core>>,
    request_id: String,
    allow: bool,
) -> Result<HostStatus, StrandisError> {
    core.host_approve(request_id, allow).await
}

#[tauri::command]
pub async fn host_rotate_password(core: State<'_, Arc<Core>>) -> Result<HostStatus, StrandisError> {
    core.host_rotate_password().await
}

#[tauri::command]
pub async fn network_diagnostics(
    core: State<'_, Arc<Core>>,
) -> Result<NetworkDiagnostics, StrandisError> {
    core.network_diagnostics().await
}
