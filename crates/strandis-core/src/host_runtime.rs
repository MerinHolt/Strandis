//! Mutable host runtime state and session control commands.

use crate::host_server::HostServer;
use crate::types::{HostAuthMode, PendingApproval};
use std::sync::Arc;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::JoinHandle;

/// Control commands delivered from the API layer to the active session.
#[derive(Debug)]
pub enum HostSessionCommand {
    SetControl {
        control: bool,
        ack: oneshot::Sender<()>,
    },
}

/// Live host state shared between API calls and connection tasks.
pub struct HostRuntime {
    pub running: bool,
    pub error: Option<String>,
    pub control: bool,
    pub paused: bool,
    pub controller_name: Option<String>,
    pub session_id: Option<u32>,
    pub pending_approval: Option<PendingApproval>,
    pub approval_decision: Option<oneshot::Sender<bool>>,
    /// Raw 12-character session password (only in session mode while running).
    pub session_password: Option<String>,
    pub port: u16,
    pub host_name: String,
    pub auth_mode: HostAuthMode,
    pub stop_tx: Option<watch::Sender<bool>>,
    pub listener_task: Option<JoinHandle<()>>,
    pub session_tx: Option<mpsc::UnboundedSender<HostSessionCommand>>,
    pub server: Option<Arc<HostServer>>,
    pub last_host_status: Option<crate::types::HostStatus>,
}

impl HostRuntime {
    /// Creates stopped host state with default control enabled.
    pub fn new() -> Self {
        Self {
            running: false,
            error: None,
            control: true,
            paused: false,
            controller_name: None,
            session_id: None,
            pending_approval: None,
            approval_decision: None,
            session_password: None,
            port: crate::settings::default_port(),
            host_name: crate::settings::default_host_name(),
            auth_mode: HostAuthMode::Password,
            stop_tx: None,
            listener_task: None,
            session_tx: None,
            server: None,
            last_host_status: None,
        }
    }
}

impl Default for HostRuntime {
    fn default() -> Self {
        Self::new()
    }
}
