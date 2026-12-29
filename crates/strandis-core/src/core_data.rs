//! Settings, saved hosts, history and network diagnostics API methods.

use crate::credentials;
use crate::error::StrandisError;
use crate::network;
use crate::settings;
use crate::types::{HistoryEntry, NetworkDiagnostics, SavedHost, Settings};
use crate::Core;

impl Core {
    /// Returns OS adapter diagnostics and the TUN route warning.
    pub async fn network_diagnostics(&self) -> Result<NetworkDiagnostics, StrandisError> {
        network::diagnostics(&self.inner.config)
    }

    /// Loads persisted host settings with derived credential state.
    pub async fn settings_get(&self) -> Result<Settings, StrandisError> {
        Ok(settings::load_settings(&self.inner.paths.data_dir))
    }

    /// Validates and persists host settings.
    pub async fn settings_save(&self, settings: Settings) -> Result<Settings, StrandisError> {
        settings::save_settings(&self.inner.paths.data_dir, &settings)
    }

    /// Hashes and stores a permanent password, returning refreshed settings.
    pub async fn settings_set_permanent_password(
        &self,
        password: String,
    ) -> Result<Settings, StrandisError> {
        credentials::validate_permanent_password(&password)?;
        let phc = credentials::hash_password(password).await?;
        credentials::write_permanent_phc(&self.inner.paths.data_dir, phc)?;
        Ok(settings::load_settings(&self.inner.paths.data_dir))
    }

    /// Clears the permanent password and persists approval-mode fallback.
    pub async fn settings_clear_permanent_password(&self) -> Result<Settings, StrandisError> {
        credentials::clear_permanent_phc(&self.inner.paths.data_dir)?;
        let settings = settings::load_settings(&self.inner.paths.data_dir);
        settings::save_settings(&self.inner.paths.data_dir, &settings)
    }

    /// Lists saved hosts.
    pub async fn hosts_list(&self) -> Result<Vec<SavedHost>, StrandisError> {
        Ok(self.inner.hosts.list())
    }

    /// Inserts or updates a saved host, normalizing trust fields.
    pub async fn hosts_save(&self, host: SavedHost) -> Result<Vec<SavedHost>, StrandisError> {
        self.inner.hosts.upsert(host)
    }

    /// Removes a saved host by identifier.
    pub async fn hosts_remove(&self, id: String) -> Result<Vec<SavedHost>, StrandisError> {
        self.inner.hosts.remove(&id)
    }

    /// Clears the pinned certificate data of a saved host without replacing it.
    pub async fn hosts_reset_trust(&self, id: String) -> Result<Vec<SavedHost>, StrandisError> {
        self.inner.hosts.reset_trust(&id)
    }

    /// Lists connection history, newest first.
    pub async fn history_list(&self) -> Result<Vec<HistoryEntry>, StrandisError> {
        Ok(self.inner.history.list())
    }

    /// Clears persisted history and emits the empty snapshot.
    pub async fn history_clear(&self) -> Result<Vec<HistoryEntry>, StrandisError> {
        let entries = self.inner.history.clear()?;
        self.inner.events.publish("history", &entries);
        Ok(entries)
    }
}
