//! Injectable filesystem locations for data and host identity.

use crate::error::StrandisError;
use std::fs;
use std::path::{Path, PathBuf};

/// Directories used by the core. Tests inject isolated temporary paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorePaths {
    /// `%APPDATA%\Strandis`: settings, saved hosts, history and limiter.
    pub data_dir: PathBuf,
    /// `%LOCALAPPDATA%\Strandis\identity`: certificate, key and pin.
    pub identity_dir: PathBuf,
}

impl CorePaths {
    /// Builds paths from explicit directories.
    pub fn new(data_dir: impl Into<PathBuf>, identity_dir: impl Into<PathBuf>) -> Self {
        Self {
            data_dir: data_dir.into(),
            identity_dir: identity_dir.into(),
        }
    }

    /// Resolves the default per-user application directories.
    pub fn default_app() -> Result<Self, StrandisError> {
        let data_root = strandis_win32::known_folder_roaming_app_data().map_err(|error| {
            StrandisError::internal(format!("data folder unavailable: {error}"))
        })?;
        let identity_root = strandis_win32::known_folder_local_app_data().map_err(|error| {
            StrandisError::internal(format!("identity folder unavailable: {error}"))
        })?;
        Ok(Self {
            data_dir: data_root.join("Strandis"),
            identity_dir: identity_root.join("Strandis").join("identity"),
        })
    }

    /// Creates both directories; the identity directory receives a user-only
    /// ACL before any key material is written.
    pub fn ensure_directories(&self) -> Result<(), StrandisError> {
        create_directory(&self.data_dir).map_err(|error| {
            StrandisError::internal(format!("unable to create data directory: {error}"))
        })?;
        create_identity_directory(&self.identity_dir).map_err(|error| {
            StrandisError::internal(format!("unable to create identity directory: {error}"))
        })?;
        Ok(())
    }
}

fn create_directory(path: &Path) -> Result<(), String> {
    fs::create_dir_all(path).map_err(|error| error.to_string())
}

fn create_identity_directory(path: &Path) -> Result<(), String> {
    fs::create_dir_all(path).map_err(|error| error.to_string())?;
    strandis_win32::ensure_user_only_directory(path)
        .map_err(|error| format!("failed to restrict identity directory: {error}"))
}
