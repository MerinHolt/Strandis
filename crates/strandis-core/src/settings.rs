//! Host settings persistence, validation and permanent-credential state.

use crate::credentials;
use crate::error::StrandisError;
use crate::storage::{self, JsonLoad};
use crate::types::{PasswordMode, Settings};
use crate::util::{validate_host_name, validate_port};
use serde::{Deserialize, Serialize};
use std::path::Path;

const SETTINGS_FILE: &str = "settings.json";
const DEFAULT_HOST_NAME: &str = "Strandis Host";
const DEFAULT_PORT: u16 = 7443;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredSettings {
    host_name: String,
    port: u16,
    password_mode: PasswordMode,
}

/// Default host display name.
pub fn default_host_name() -> String {
    DEFAULT_HOST_NAME.to_string()
}

/// Default TCP port.
pub fn default_port() -> u16 {
    DEFAULT_PORT
}

fn defaults() -> Settings {
    Settings {
        host_name: DEFAULT_HOST_NAME.to_string(),
        port: DEFAULT_PORT,
        password_mode: PasswordMode::Session,
        permanent_password_configured: false,
    }
}

/// Loads settings from disk, recovering from missing or corrupt files.
/// A permanent mode without a configured credential falls back to session
/// mode so the host never starts in an unusable state.
pub fn load_settings(data_dir: &Path) -> Settings {
    let path = data_dir.join(SETTINGS_FILE);
    let mut settings = match storage::read_json_file::<StoredSettings>(&path) {
        JsonLoad::Missing => defaults(),
        JsonLoad::Valid(file) => Settings {
            host_name: file.host_name,
            port: file.port,
            password_mode: file.password_mode,
            permanent_password_configured: false,
        },
        JsonLoad::Corrupt(_) => {
            storage::quarantine_corrupt(&path);
            defaults()
        }
    };
    if settings.password_mode == PasswordMode::Permanent
        && !credentials::has_permanent_password(data_dir)
    {
        settings.password_mode = PasswordMode::Session;
    }
    settings.permanent_password_configured = credentials::has_permanent_password(data_dir);
    settings
}

/// Validates the caller-supplied settings payload.
pub fn validate_settings(settings: &Settings) -> Result<(), StrandisError> {
    validate_host_name(&settings.host_name).map_err(StrandisError::invalid)?;
    validate_port(settings.port).map_err(StrandisError::invalid)?;
    Ok(())
}

/// Persists host settings after validation.
pub fn save_settings(data_dir: &Path, settings: &Settings) -> Result<Settings, StrandisError> {
    validate_settings(settings)?;
    let configured = credentials::has_permanent_password(data_dir);
    if settings.password_mode == PasswordMode::Permanent && !configured {
        return Err(StrandisError::invalid(
            "set a permanent password before selecting permanent mode",
        ));
    }
    let stored = StoredSettings {
        host_name: settings.host_name.clone(),
        port: settings.port,
        password_mode: settings.password_mode,
    };
    storage::write_json_atomic(&data_dir.join(SETTINGS_FILE), &stored)
        .map_err(|error| StrandisError::internal(format!("unable to save settings: {error}")))?;
    Ok(Settings {
        host_name: settings.host_name.clone(),
        port: settings.port,
        password_mode: settings.password_mode,
        permanent_password_configured: configured,
    })
}
