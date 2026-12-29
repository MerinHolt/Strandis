//! GitHub Releases auto-update commands.
//!
//! The renderer never talks to the updater plugin directly: the plugin's own
//! IPC commands are not exposed in `capabilities/default.json`, and the two
//! commands below take no caller-supplied parameters. The update endpoint is
//! derived exclusively from the repository slug compiled by `build.rs`.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

use serde::Serialize;
use strandis_core::StrandisError;
use tauri::{AppHandle, Emitter};
use tauri_plugin_updater::{Update, UpdaterExt};
use time::format_description::well_known::Rfc3339;

/// Event emitted while the update installer is downloading.
pub const PROGRESS_EVENT: &str = "strandis://update-progress";

/// Minimum delay between two progress events while downloading.
const PROGRESS_THROTTLE_MS: u64 = 150;

/// Repository slug compiled by `build.rs` (overridable with
/// `STRANDIS_GITHUB_REPO` at build time).
const COMPILED_REPOSITORY: &str = env!("STRANDIS_GITHUB_REPO");

/// Maximum number of characters kept from an underlying error detail.
const MAX_DETAIL_CHARS: usize = 240;

const CODE_CHECK_FAILED: &str = "updateCheckFailed";
const CODE_INSTALL_FAILED: &str = "updateInstallFailed";

/// Update availability reported to the renderer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    /// Version of the currently running application.
    pub current_version: String,
    /// Version available on GitHub Releases, or the current version when up to date.
    pub latest_version: Option<String>,
    /// Whether an update newer than `current_version` is available.
    pub available: bool,
    /// Release notes from the update manifest.
    pub notes: Option<String>,
    /// Release publication date in RFC 3339 format when provided.
    pub published_at: Option<String>,
    /// GitHub repository slug used to resolve the update endpoint.
    pub repository: String,
}

/// Download progress payload emitted on [`PROGRESS_EVENT`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
struct UpdateProgress {
    downloaded_bytes: u64,
    total_bytes: Option<u64>,
}

/// Releases the in-flight install guard if an install errors or is cancelled.
struct InstallGuard;

impl InstallGuard {
    fn acquire() -> Result<Self, StrandisError> {
        if INSTALL_IN_FLIGHT
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
        {
            Ok(Self)
        } else {
            Err(install_error(
                "An update installation is already in progress.",
            ))
        }
    }
}

impl Drop for InstallGuard {
    fn drop(&mut self) {
        INSTALL_IN_FLIGHT.store(false, Ordering::SeqCst);
    }
}

static INSTALL_IN_FLIGHT: AtomicBool = AtomicBool::new(false);

/// Builds the update info from an optional plugin update.
fn build_info(current_version: String, repository: String, update: Option<Update>) -> UpdateInfo {
    match update {
        Some(update) => UpdateInfo {
            latest_version: Some(update.version.clone()),
            available: true,
            notes: update.body.clone(),
            published_at: published_at(&update),
            current_version,
            repository,
        },
        None => UpdateInfo {
            latest_version: Some(current_version.clone()),
            available: false,
            notes: None,
            published_at: None,
            current_version,
            repository,
        },
    }
}

fn published_at(update: &Update) -> Option<String> {
    if let Some(date) = update.date.as_ref() {
        if let Ok(formatted) = date.format(&Rfc3339) {
            return Some(formatted);
        }
    }
    update
        .raw_json
        .get("pub_date")
        .and_then(|value| value.as_str())
        .map(str::to_string)
}

/// Checks GitHub Releases for a published update.
#[tauri::command]
pub async fn update_check(app: AppHandle) -> Result<UpdateInfo, StrandisError> {
    let repository = validate_repository(COMPILED_REPOSITORY)?.to_string();
    let current_version = app.package_info().version.to_string();
    let update = check_for_update(&app).await?;
    Ok(build_info(current_version, repository, update))
}

/// Downloads, verifies, installs the pending update and restarts the app.
///
/// On Windows the updater plugin launches the NSIS installer and exits the
/// current process inside `download_and_install`; on other targets this
/// command requests a restart before returning `Ok(())`.
#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<(), StrandisError> {
    let _guard = InstallGuard::acquire()?;
    let update = check_for_update(&app).await?.ok_or_else(no_update_error)?;

    let tracker = Arc::new(ProgressTracker::new());
    let chunk_app = app.clone();
    let chunk_tracker = Arc::clone(&tracker);
    let finish_app = app.clone();
    let finish_tracker = Arc::clone(&tracker);

    let result = update
        .download_and_install(
            move |chunk_length, content_length| {
                chunk_tracker.record_chunk(&chunk_app, chunk_length, content_length);
            },
            move || {
                finish_tracker.emit_final(&finish_app);
            },
        )
        .await;

    if let Err(error) = result {
        return Err(install_error(&error.to_string()));
    }

    app.request_restart();
    Ok(())
}

async fn check_for_update(app: &AppHandle) -> Result<Option<Update>, StrandisError> {
    let endpoint = endpoint_for_repository(COMPILED_REPOSITORY)?;
    let builder = app
        .updater_builder()
        .endpoints(vec![endpoint])
        .map_err(|error| check_error(&error.to_string()))?;
    let updater = builder
        .build()
        .map_err(|error| check_error(&error.to_string()))?;
    updater
        .check()
        .await
        .map_err(|error| check_error(&error.to_string()))
}

/// Validates a `owner/repository` slug and returns it trimmed.
fn validate_repository(raw: &str) -> Result<&str, StrandisError> {
    let trimmed = raw.trim();
    let mut parts = trimmed.split('/');
    let valid = match (parts.next(), parts.next(), parts.next()) {
        (Some(owner), Some(repo), None) => {
            valid_repository_segment(owner) && valid_repository_segment(repo)
        }
        _ => false,
    };
    if !valid {
        return Err(check_error(&format!(
            "invalid repository slug {trimmed:?}; expected owner/repository"
        )));
    }
    Ok(trimmed)
}

fn valid_repository_segment(segment: &str) -> bool {
    !segment.is_empty()
        && segment.len() <= 100
        && !segment.starts_with('.')
        && !segment.ends_with('.')
        && segment
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Builds the GitHub Releases latest-manifest endpoint for a repository slug.
fn endpoint_for_repository(raw: &str) -> Result<tauri::Url, StrandisError> {
    let repository = validate_repository(raw)?;
    let raw_url = format!("https://github.com/{repository}/releases/latest/download/latest.json");
    tauri::Url::parse(&raw_url)
        .map_err(|error| check_error(&format!("could not build the update endpoint URL: {error}")))
}

fn check_error(detail: &str) -> StrandisError {
    StrandisError::new(
        CODE_CHECK_FAILED,
        format!(
            "Could not check GitHub releases for updates: {}",
            error_detail(detail)
        ),
    )
}

fn install_error(detail: &str) -> StrandisError {
    StrandisError::new(
        CODE_INSTALL_FAILED,
        format!(
            "Could not download or install the update: {}",
            error_detail(detail)
        ),
    )
}

fn no_update_error() -> StrandisError {
    StrandisError::new(CODE_INSTALL_FAILED, "No update is available.")
}

/// Collapses whitespace and bounds the length of error details.
fn error_detail(raw: &str) -> String {
    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = collapsed.chars();
    let prefix: String = chars.by_ref().take(MAX_DETAIL_CHARS).collect();
    if prefix.is_empty() {
        "unknown error".to_string()
    } else if chars.next().is_some() {
        format!("{prefix}...")
    } else {
        prefix
    }
}

/// Tracks download bytes and rate-limits progress events to the renderer.
struct ProgressTracker {
    started: Instant,
    downloaded: AtomicU64,
    total: AtomicU64,
    last_emit_ms: AtomicU64,
    emitted: AtomicBool,
}

impl ProgressTracker {
    const UNKNOWN_TOTAL: u64 = u64::MAX;

    fn new() -> Self {
        Self {
            started: Instant::now(),
            downloaded: AtomicU64::new(0),
            total: AtomicU64::new(Self::UNKNOWN_TOTAL),
            last_emit_ms: AtomicU64::new(0),
            emitted: AtomicBool::new(false),
        }
    }

    fn record_chunk(&self, app: &AppHandle, chunk_length: usize, content_length: Option<u64>) {
        self.downloaded
            .fetch_add(chunk_length as u64, Ordering::Relaxed);
        if let Some(total) = content_length {
            self.total.store(total, Ordering::Relaxed);
        }
        let elapsed_ms = self.elapsed_ms();
        let first = !self.emitted.load(Ordering::Relaxed);
        let last = self.last_emit_ms.load(Ordering::Relaxed);
        if first || elapsed_ms.saturating_sub(last) >= PROGRESS_THROTTLE_MS {
            self.emitted.store(true, Ordering::Relaxed);
            self.last_emit_ms.store(elapsed_ms, Ordering::Relaxed);
            self.emit(app);
        }
    }

    fn emit_final(&self, app: &AppHandle) {
        self.emit(app);
    }

    fn elapsed_ms(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn emit(&self, app: &AppHandle) {
        let downloaded_bytes = self.downloaded.load(Ordering::Relaxed);
        let total_bytes = match self.total.load(Ordering::Relaxed) {
            Self::UNKNOWN_TOTAL => None,
            total => Some(total),
        };
        let payload = UpdateProgress {
            downloaded_bytes,
            total_bytes,
        };
        if let Err(error) = app.emit(PROGRESS_EVENT, payload) {
            eprintln!("[strandis] failed to emit {PROGRESS_EVENT}: {error}");
        }
    }
}

#[cfg(test)]
#[path = "commands_update_tests.rs"]
mod tests;
