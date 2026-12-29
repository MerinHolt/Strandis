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
const DEFAULT_PASSWORD_MODE: PasswordMode = PasswordMode::Approval;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct StoredSettings {
    host_name: String,
    port: u16,
    password_mode: PasswordMode,
    prevent_sleep: bool,
}

impl Default for StoredSettings {
    fn default() -> Self {
        Self {
            host_name: DEFAULT_HOST_NAME.to_string(),
            port: DEFAULT_PORT,
            password_mode: DEFAULT_PASSWORD_MODE,
            prevent_sleep: default_prevent_sleep(),
        }
    }
}

/// Default for the sleep-prevention setting, also used for legacy IPC payloads.
pub(crate) fn default_prevent_sleep() -> bool {
    true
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
        password_mode: DEFAULT_PASSWORD_MODE,
        permanent_password_configured: false,
        prevent_sleep: default_prevent_sleep(),
    }
}

/// Loads settings from disk, recovering from missing or corrupt files.
/// Missing fields deserialize with the defaults, so legacy files that store
/// an explicit `"session"` mode keep it. A permanent mode without a configured
/// credential falls back to approval mode so the host never starts in an
/// unusable state.
pub fn load_settings(data_dir: &Path) -> Settings {
    let path = data_dir.join(SETTINGS_FILE);
    let mut settings = match storage::read_json_file::<StoredSettings>(&path) {
        JsonLoad::Missing => defaults(),
        JsonLoad::Valid(file) => Settings {
            host_name: file.host_name,
            port: file.port,
            password_mode: file.password_mode,
            permanent_password_configured: false,
            prevent_sleep: file.prevent_sleep,
        },
        JsonLoad::Corrupt(_) => {
            storage::quarantine_corrupt(&path);
            defaults()
        }
    };
    if settings.password_mode == PasswordMode::Permanent
        && !credentials::has_permanent_password(data_dir)
    {
        settings.password_mode = DEFAULT_PASSWORD_MODE;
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
        prevent_sleep: settings.prevent_sleep,
    };
    storage::write_json_atomic(&data_dir.join(SETTINGS_FILE), &stored)
        .map_err(|error| StrandisError::internal(format!("unable to save settings: {error}")))?;
    Ok(Settings {
        host_name: settings.host_name.clone(),
        port: settings.port,
        password_mode: settings.password_mode,
        permanent_password_configured: configured,
        prevent_sleep: settings.prevent_sleep,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    struct TempData {
        path: PathBuf,
    }

    impl TempData {
        fn new(tag: &str) -> Self {
            let path = std::env::temp_dir()
                .join(format!("strandis-settings-{tag}-{}", uuid::Uuid::new_v4()));
            fs::create_dir_all(&path).expect("create temp data dir");
            Self { path }
        }
    }

    impl Drop for TempData {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn fresh_install_defaults_to_approval_mode() {
        let temp = TempData::new("fresh");
        let settings = load_settings(&temp.path);
        assert_eq!(settings.host_name, DEFAULT_HOST_NAME);
        assert_eq!(settings.port, DEFAULT_PORT);
        assert_eq!(settings.password_mode, PasswordMode::Approval);
        assert!(!settings.permanent_password_configured);
        assert!(settings.prevent_sleep);
    }

    #[test]
    fn legacy_explicit_session_mode_is_preserved() {
        let temp = TempData::new("legacy-session");
        fs::write(
            temp.path.join(SETTINGS_FILE),
            br#"{"hostName":"Desk","port":8123,"passwordMode":"session"}"#,
        )
        .unwrap();
        let settings = load_settings(&temp.path);
        assert_eq!(settings.host_name, "Desk");
        assert_eq!(settings.port, 8123);
        assert_eq!(settings.password_mode, PasswordMode::Session);
        assert!(settings.prevent_sleep);
    }

    #[test]
    fn missing_fields_deserialize_with_defaults() {
        let temp = TempData::new("missing-fields");
        fs::write(temp.path.join(SETTINGS_FILE), br#"{"hostName":"Desk"}"#).unwrap();
        let settings = load_settings(&temp.path);
        assert_eq!(settings.host_name, "Desk");
        assert_eq!(settings.port, DEFAULT_PORT);
        assert_eq!(settings.password_mode, PasswordMode::Approval);
        assert!(settings.prevent_sleep);
        assert!(temp.path.join(SETTINGS_FILE).exists());
    }

    #[test]
    fn prevent_sleep_false_round_trips() {
        let temp = TempData::new("prevent-sleep-false");
        let saved = save_settings(
            &temp.path,
            &Settings {
                host_name: "Desk".to_string(),
                port: 8123,
                password_mode: PasswordMode::Approval,
                permanent_password_configured: false,
                prevent_sleep: false,
            },
        )
        .expect("save settings");
        assert!(!saved.prevent_sleep);
        let stored = fs::read_to_string(temp.path.join(SETTINGS_FILE)).unwrap();
        assert!(stored.contains("\"preventSleep\":false"));
        let loaded = load_settings(&temp.path);
        assert!(!loaded.prevent_sleep);
        assert_eq!(loaded.port, 8123);
    }

    #[test]
    fn ipc_settings_payload_defaults_prevent_sleep() {
        let legacy: Settings = serde_json::from_str(
            r#"{"hostName":"Desk","port":8123,"passwordMode":"session","permanentPasswordConfigured":false}"#,
        )
        .expect("legacy payload deserializes");
        assert_eq!(legacy.host_name, "Desk");
        assert_eq!(legacy.port, 8123);
        assert_eq!(legacy.password_mode, PasswordMode::Session);
        assert!(legacy.prevent_sleep);

        let explicit: Settings = serde_json::from_str(
            r#"{"hostName":"Desk","port":8123,"passwordMode":"session","permanentPasswordConfigured":false,"preventSleep":false}"#,
        )
        .expect("explicit payload deserializes");
        assert!(!explicit.prevent_sleep);
    }

    #[test]
    fn unconfigured_permanent_mode_falls_back_to_approval() {
        let temp = TempData::new("permanent-fallback");
        fs::write(
            temp.path.join(SETTINGS_FILE),
            br#"{"hostName":"Desk","port":8123,"passwordMode":"permanent"}"#,
        )
        .unwrap();
        let settings = load_settings(&temp.path);
        assert_eq!(settings.password_mode, PasswordMode::Approval);
        assert!(!settings.permanent_password_configured);
    }
}
