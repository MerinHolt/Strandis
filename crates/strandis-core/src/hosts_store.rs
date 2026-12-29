//! Persisted saved hosts with dedupe by id or host+port and trust reset.

use crate::error::StrandisError;
use crate::storage::{self, JsonLoad};
use crate::types::SavedHost;
use crate::util::{normalize_host_literal, validate_port};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const HOSTS_FILE: &str = "hosts.json";
const MAX_LABEL_CHARS: usize = 80;

/// Persistent saved-host list.
pub struct HostsStore {
    path: PathBuf,
    hosts: Mutex<Vec<SavedHost>>,
}

impl HostsStore {
    /// Loads saved hosts, quarantining corrupt files and starting empty.
    pub fn load(data_dir: &Path) -> Self {
        let path = data_dir.join(HOSTS_FILE);
        let hosts = match storage::read_json_file::<Vec<SavedHost>>(&path) {
            JsonLoad::Missing => Vec::new(),
            JsonLoad::Valid(list) => list,
            JsonLoad::Corrupt(_) => {
                storage::quarantine_corrupt(&path);
                Vec::new()
            }
        };
        Self {
            path,
            hosts: Mutex::new(hosts),
        }
    }

    /// Returns all saved hosts.
    pub fn list(&self) -> Vec<SavedHost> {
        self.lock().clone()
    }

    /// Inserts or updates a saved host and returns the new list.
    pub fn upsert(&self, input: SavedHost) -> Result<Vec<SavedHost>, StrandisError> {
        let mut host = input;
        host.host = normalize_host_literal(&host.host);
        if host.host.is_empty() {
            return Err(StrandisError::invalid("host must not be empty"));
        }
        validate_port(host.port).map_err(StrandisError::invalid)?;
        if host.label.chars().count() > MAX_LABEL_CHARS {
            return Err(StrandisError::invalid("label is too long"));
        }
        normalize_trust_fields(&mut host);
        let mut guard = self.lock();
        let existing_index = guard.iter().position(|entry| {
            (!host.id.is_empty() && entry.id == host.id)
                || (entry.host.eq_ignore_ascii_case(&host.host) && entry.port == host.port)
        });
        match existing_index {
            Some(index) => {
                let existing = guard[index].clone();
                if host.id.is_empty() {
                    host.id = existing.id.clone();
                }
                if host.last_connected_at.is_none() && host.id == existing.id {
                    host.last_connected_at = existing.last_connected_at;
                }
                guard[index] = host;
            }
            None => {
                if host.id.is_empty() {
                    host.id = uuid::Uuid::new_v4().to_string();
                }
                guard.push(host);
            }
        }
        self.persist(&guard)?;
        Ok(guard.clone())
    }

    /// Removes a saved host by identifier.
    pub fn remove(&self, id: &str) -> Result<Vec<SavedHost>, StrandisError> {
        let mut guard = self.lock();
        guard.retain(|entry| entry.id != id);
        self.persist(&guard)?;
        Ok(guard.clone())
    }

    /// Invalidates the pinned trust data of a saved host.
    pub fn reset_trust(&self, id: &str) -> Result<Vec<SavedHost>, StrandisError> {
        let mut guard = self.lock();
        for entry in guard.iter_mut() {
            if entry.id == id {
                entry.pin.clear();
                entry.safety_code.clear();
            }
        }
        self.persist(&guard)?;
        Ok(guard.clone())
    }

    /// Updates `lastConnectedAt` for a matching id or host+port pair.
    pub fn mark_connected(&self, id: Option<&str>, host: &str, port: u16, timestamp: &str) {
        let mut guard = self.lock();
        let mut changed = false;
        for entry in guard.iter_mut() {
            let id_matches = id.map(|value| entry.id == value).unwrap_or(false);
            let endpoint_matches = entry.host.eq_ignore_ascii_case(host) && entry.port == port;
            if id_matches || endpoint_matches {
                entry.last_connected_at = Some(timestamp.to_string());
                changed = true;
                break;
            }
        }
        if changed {
            let _ = self.persist(&guard);
        }
    }

    fn persist(&self, hosts: &[SavedHost]) -> Result<(), StrandisError> {
        storage::write_json_atomic(&self.path, &hosts)
            .map_err(|error| StrandisError::internal(format!("unable to save hosts: {error}")))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<SavedHost>> {
        match self.hosts.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }
}

/// Replaces a valid pin's safety code with the derived value.
pub fn normalize_trust_fields(host: &mut SavedHost) {
    if let Ok(pin) = strandis_protocol::parse_pin_strict(&host.pin) {
        host.pin = strandis_protocol::format_pin(&pin);
        host.safety_code = strandis_protocol::safety_code(&pin);
    }
}
