//! Bounded persistent connection history (newest first, at most 200 entries).

use crate::error::StrandisError;
use crate::storage::{self, JsonLoad};
use crate::types::{HistoryDirection, HistoryEntry, HistoryResult};
use crate::util::now_rfc3339;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const HISTORY_FILE: &str = "history.json";
/// Maximum number of persisted history entries.
pub const HISTORY_LIMIT: usize = 200;

/// Persistent bounded history list.
pub struct HistoryStore {
    path: PathBuf,
    entries: Mutex<Vec<HistoryEntry>>,
}

impl HistoryStore {
    /// Loads history, quarantining corrupt files and starting empty.
    pub fn load(data_dir: &Path) -> Self {
        let path = data_dir.join(HISTORY_FILE);
        let entries = match storage::read_json_file::<Vec<HistoryEntry>>(&path) {
            JsonLoad::Missing => Vec::new(),
            JsonLoad::Valid(mut list) => {
                list.truncate(HISTORY_LIMIT);
                list
            }
            JsonLoad::Corrupt(_) => {
                storage::quarantine_corrupt(&path);
                Vec::new()
            }
        };
        Self {
            path,
            entries: Mutex::new(entries),
        }
    }

    /// Returns a copy of all entries, newest first.
    pub fn list(&self) -> Vec<HistoryEntry> {
        self.lock().clone()
    }

    /// Removes all entries and persists the empty list.
    pub fn clear(&self) -> Result<Vec<HistoryEntry>, StrandisError> {
        let mut guard = self.lock();
        guard.clear();
        self.persist(&guard)?;
        Ok(Vec::new())
    }

    /// Inserts a new entry at the front, trims to [`HISTORY_LIMIT`] and persists.
    pub fn push(&self, entry: HistoryEntry) -> Result<Vec<HistoryEntry>, StrandisError> {
        let mut guard = self.lock();
        guard.insert(0, entry);
        guard.truncate(HISTORY_LIMIT);
        self.persist(&guard)?;
        Ok(guard.clone())
    }

    fn persist(&self, entries: &[HistoryEntry]) -> Result<(), StrandisError> {
        storage::write_json_atomic(&self.path, &entries)
            .map_err(|error| StrandisError::internal(format!("unable to save history: {error}")))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<HistoryEntry>> {
        match self.entries.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }
}

/// Builds a history entry with a fresh identifier and UTC timestamp.
pub fn make_entry(
    direction: HistoryDirection,
    peer: impl Into<String>,
    host: impl Into<String>,
    port: u16,
    result: HistoryResult,
    detail: Option<String>,
) -> HistoryEntry {
    HistoryEntry {
        id: uuid::Uuid::new_v4().to_string(),
        timestamp: now_rfc3339(),
        direction,
        peer: peer.into(),
        host: host.into(),
        port,
        result,
        detail,
    }
}
