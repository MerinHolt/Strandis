//! Shared core runtime state, cached identity and event/status emitters.

use crate::error::StrandisError;
use crate::events::EventBus;
use crate::history::HistoryStore;
use crate::host_runtime::HostRuntime;
use crate::hosts_store::HostsStore;
use crate::identity::Identity;
use crate::limiter::Limiter;
use crate::network;
use crate::paths::CorePaths;
use crate::platform::CoreConfig;
use crate::types::{ClientStatus, HistoryEntry, HostStatus, PendingApproval, VideoSink};
use serde_json::json;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::{mpsc, oneshot};

/// Commands delivered to the active client connection task.
pub enum ClientCommand {
    ConfirmTrust {
        accept: bool,
        save_pin: bool,
        label: Option<String>,
        password: Option<String>,
        reply: oneshot::Sender<Result<ClientStatus, StrandisError>>,
    },
    SubmitAuth {
        password: String,
        reply: oneshot::Sender<Result<ClientStatus, StrandisError>>,
    },
    ConfigureStream {
        config: crate::types::StreamConfig,
        reply: oneshot::Sender<Result<(), StrandisError>>,
    },
    SendInput {
        events: Vec<strandis_protocol::InputEvent>,
    },
    Disconnect {
        reply: oneshot::Sender<ClientStatus>,
    },
    Cancel {
        reply: oneshot::Sender<ClientStatus>,
    },
}

/// Live client connection handle stored alongside the status snapshot.
#[derive(Clone)]
pub struct ClientSessionHandle {
    pub generation: u64,
    pub tx: mpsc::UnboundedSender<ClientCommand>,
    pub abort: tokio::task::AbortHandle,
}

/// Shared client state: latest status snapshot and current connection handle.
pub struct ClientState {
    pub status: ClientStatus,
    pub session: Option<ClientSessionHandle>,
}

impl ClientState {
    pub fn new() -> Self {
        Self {
            status: ClientStatus::default(),
            session: None,
        }
    }
}

impl Default for ClientState {
    fn default() -> Self {
        Self::new()
    }
}

/// Host connection generation counter and shared reference bundle.
pub struct Inner {
    pub paths: CorePaths,
    pub config: CoreConfig,
    pub events: EventBus,
    pub limiter: Limiter,
    pub hosts: HostsStore,
    pub history: HistoryStore,
    pub host: Mutex<HostRuntime>,
    pub host_ops: tokio::sync::Mutex<()>,
    pub client_ops: tokio::sync::Mutex<()>,
    pub identity: Mutex<Option<Identity>>,
    pub client: Mutex<ClientState>,
    pub video_sink: Mutex<Option<VideoSink>>,
    pub next_conn: AtomicU64,
    pub next_generation: AtomicU64,
    pub next_client_ping: AtomicU64,
}

impl Inner {
    pub fn new(paths: CorePaths, config: CoreConfig) -> Result<Self, StrandisError> {
        paths.ensure_directories()?;
        let limiter = Limiter::load(&paths.data_dir);
        let hosts = HostsStore::load(&paths.data_dir);
        let history = HistoryStore::load(&paths.data_dir);
        Ok(Self {
            paths,
            config,
            events: EventBus::new(),
            limiter,
            hosts,
            history,
            host: Mutex::new(HostRuntime::new()),
            host_ops: tokio::sync::Mutex::new(()),
            client_ops: tokio::sync::Mutex::new(()),
            identity: Mutex::new(None),
            client: Mutex::new(ClientState::new()),
            video_sink: Mutex::new(None),
            next_conn: AtomicU64::new(1),
            next_generation: AtomicU64::new(1),
            next_client_ping: AtomicU64::new(1),
        })
    }

    pub fn next_conn_id(&self) -> u64 {
        self.next_conn.fetch_add(1, Ordering::SeqCst)
    }

    pub fn next_generation(&self) -> u64 {
        self.next_generation.fetch_add(1, Ordering::SeqCst)
    }
}

pub fn lock_host(inner: &Inner) -> std::sync::MutexGuard<'_, HostRuntime> {
    match inner.host.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

pub fn lock_client(inner: &Inner) -> std::sync::MutexGuard<'_, ClientState> {
    match inner.client.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// Loads and caches the persistent host identity.
pub fn ensure_identity(inner: &Arc<Inner>) -> Result<Identity, StrandisError> {
    if let Ok(guard) = inner.identity.lock() {
        if let Some(identity) = guard.as_ref() {
            return Ok(identity.clone());
        }
    }
    let identity = Identity::load_or_create(&inner.paths.identity_dir)?;
    let mut guard = match inner.identity.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    *guard = Some(identity.clone());
    Ok(identity)
}

fn cached_identity(inner: &Inner) -> Option<Identity> {
    if let Ok(guard) = inner.identity.lock() {
        if let Some(identity) = guard.as_ref() {
            return Some(identity.clone());
        }
    }
    let identity = Identity::load_or_create(&inner.paths.identity_dir).ok()?;
    let mut guard = match inner.identity.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    *guard = Some(identity.clone());
    Some(identity)
}

/// Builds the exact `HostStatus` snapshot from runtime state.
pub fn host_status(inner: &Arc<Inner>) -> HostStatus {
    let runtime = lock_host(inner);
    let addresses = network::host_addresses(&inner.config);
    let limiter = inner.limiter.status(crate::util::unix_ms_now());
    let identity = cached_identity(inner);
    let pin = identity.as_ref().map(|id| id.pin_hex.clone());
    let safety_code = identity.as_ref().map(|id| id.safety_code.clone());
    let invite = match (&identity, network::pick_primary_address(&addresses)) {
        (Some(id), Some(primary)) => {
            strandis_protocol::format_invite(&primary, runtime.port, &id.pin).ok()
        }
        _ => None,
    };
    HostStatus {
        running: runtime.running,
        port: runtime.port,
        host_name: runtime.host_name.clone(),
        auth_mode: runtime.auth_mode,
        addresses,
        invite,
        pin,
        safety_code,
        session_password: runtime.session_password.clone(),
        control: runtime.control,
        paused: runtime.paused,
        controller_name: runtime.controller_name.clone(),
        session_id: runtime.session_id,
        pending_approval: runtime.pending_approval.clone(),
        limiter,
        error: runtime.error.clone(),
    }
}

pub fn emit_host_status(inner: &Arc<Inner>) {
    let status = host_status(inner);
    let changed = {
        let mut runtime = lock_host(inner);
        if runtime.last_host_status.as_ref() == Some(&status) {
            false
        } else {
            runtime.last_host_status = Some(status.clone());
            true
        }
    };
    if changed {
        inner.events.publish("hostStatus", &status);
    }
}

/// Stores the latest client status and emits `clientStatus` when it changed.
pub fn publish_client_status(inner: &Arc<Inner>, status: ClientStatus) -> ClientStatus {
    let changed = {
        let mut state = lock_client(inner);
        if state.status == status {
            false
        } else {
            state.status = status.clone();
            true
        }
    };
    if changed {
        inner.events.publish("clientStatus", &status);
    }
    status
}

/// Persists a history entry and emits the updated history snapshot.
pub fn push_history(inner: &Arc<Inner>, entry: HistoryEntry) -> Vec<HistoryEntry> {
    let entries = match inner.history.push(entry) {
        Ok(entries) => entries,
        Err(_) => inner.history.list(),
    };
    inner.events.publish("history", &entries);
    entries
}

pub fn emit_permission(inner: &Arc<Inner>, control: bool) {
    inner
        .events
        .publish("permissionUpdate", &json!({ "control": control }));
}

/// Clears the runtime approval prompt fields.
pub fn clear_pending_approval(inner: &Arc<Inner>) {
    let mut runtime = lock_host(inner);
    runtime.pending_approval = None;
    runtime.approval_decision = None;
}

/// Publishes an approval prompt for the host operator.
pub fn set_pending_approval(
    inner: &Arc<Inner>,
    request_id: String,
    client_name: String,
    remote_address: String,
) -> PendingApproval {
    let prompt = PendingApproval {
        request_id,
        client_name,
        remote_address,
    };
    {
        let mut runtime = lock_host(inner);
        runtime.pending_approval = Some(prompt.clone());
    }
    emit_host_status(inner);
    prompt
}
