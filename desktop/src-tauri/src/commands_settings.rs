//! Settings, saved-host and history commands of the renderer IPC contract.

use std::sync::Arc;

use strandis_core::{Core, HistoryEntry, SavedHost, Settings, StrandisError};
use tauri::State;

use crate::shell_state::ShellState;

#[tauri::command]
pub async fn settings_get(core: State<'_, Arc<Core>>) -> Result<Settings, StrandisError> {
    core.settings_get().await
}

#[tauri::command]
pub async fn settings_save(
    core: State<'_, Arc<Core>>,
    shell: State<'_, Arc<ShellState>>,
    settings: Settings,
) -> Result<Settings, StrandisError> {
    let saved = core.settings_save(settings).await?;
    shell.set_prevent_sleep(saved.prevent_sleep);
    Ok(saved)
}

#[tauri::command]
pub async fn settings_set_permanent_password(
    core: State<'_, Arc<Core>>,
    password: String,
) -> Result<Settings, StrandisError> {
    core.settings_set_permanent_password(password).await
}

#[tauri::command]
pub async fn settings_clear_permanent_password(
    core: State<'_, Arc<Core>>,
) -> Result<Settings, StrandisError> {
    core.settings_clear_permanent_password().await
}

#[tauri::command]
pub async fn hosts_list(core: State<'_, Arc<Core>>) -> Result<Vec<SavedHost>, StrandisError> {
    core.hosts_list().await
}

#[tauri::command]
pub async fn hosts_save(
    core: State<'_, Arc<Core>>,
    host: SavedHost,
) -> Result<Vec<SavedHost>, StrandisError> {
    core.hosts_save(host).await
}

#[tauri::command]
pub async fn hosts_remove(
    core: State<'_, Arc<Core>>,
    id: String,
) -> Result<Vec<SavedHost>, StrandisError> {
    core.hosts_remove(id).await
}

#[tauri::command]
pub async fn hosts_reset_trust(
    core: State<'_, Arc<Core>>,
    id: String,
) -> Result<Vec<SavedHost>, StrandisError> {
    core.hosts_reset_trust(id).await
}

#[tauri::command]
pub async fn history_list(core: State<'_, Arc<Core>>) -> Result<Vec<HistoryEntry>, StrandisError> {
    core.history_list().await
}

#[tauri::command]
pub async fn history_clear(core: State<'_, Arc<Core>>) -> Result<Vec<HistoryEntry>, StrandisError> {
    core.history_clear().await
}
