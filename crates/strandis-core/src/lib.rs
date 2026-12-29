//! Strandis core runtime: host hosting, client controller, persistence and events.
//!
//! The crate exposes [`Core`], a runtime-agnostic command surface matching the
//! desktop IPC contract, plus injectable platform seams for integration tests.

pub mod credentials;
pub mod error;
pub mod events;
pub mod history;
pub mod hosts_store;
pub mod limiter;
pub mod network;
pub mod paths;
pub mod platform;
pub mod settings;
pub mod types;
pub mod wire;

mod client_commands;
mod client_common;
mod client_controller;
mod client_handshake;
mod client_input;
mod client_run;
mod client_session;
mod client_target;
mod client_video;
mod core_data;
mod core_host;
mod frames;
mod host_auth;
mod host_input;
mod host_listener;
mod host_runtime;
mod host_server;
mod host_session;
mod host_stream;
mod host_video;
mod host_writer;
mod identity;
mod state;
mod storage;
mod tls;
mod util;

use crate::state::Inner;
use std::sync::Arc;
use tokio::sync::broadcast;

pub use crate::error::StrandisError;
pub use crate::paths::CorePaths;
pub use crate::platform::{
    AddressProvider, CoreConfig, FrameSource, FrameSourceFactory, InputSink, RawFrame,
    RectProvider, ScreenRect, Timings, Win32InputSink,
};
pub use crate::types::*;

/// Core runtime handle shared by all API commands.
#[derive(Clone)]
pub struct Core {
    inner: Arc<Inner>,
}

impl Core {
    /// Opens the core with explicit paths and injectable configuration.
    pub fn new(paths: CorePaths, config: CoreConfig) -> Result<Self, StrandisError> {
        let inner = Arc::new(Inner::new(paths, config)?);
        Ok(Self { inner })
    }

    /// Explicit-path constructor alias for [`Core::new`].
    pub fn new_with(paths: CorePaths, config: CoreConfig) -> Result<Self, StrandisError> {
        Self::new(paths, config)
    }

    /// Opens the core using the per-user application directories.
    pub fn with_default_paths(config: CoreConfig) -> Result<Self, StrandisError> {
        Self::new(CorePaths::default_app()?, config)
    }

    /// Subscribes to the broadcast stream of core event envelopes.
    pub fn subscribe_events(&self) -> broadcast::Receiver<EventEnvelope> {
        self.inner.events.subscribe()
    }

    /// Gracefully disconnects the client session and stops hosting.
    pub async fn shutdown(&self) -> Result<(), StrandisError> {
        let connected = crate::state::lock_client(&self.inner).session.is_some();
        if connected {
            self.client_disconnect().await?;
        }
        let hosting = crate::state::lock_host(&self.inner).running;
        if hosting {
            self.host_stop().await?;
        }
        Ok(())
    }
}
