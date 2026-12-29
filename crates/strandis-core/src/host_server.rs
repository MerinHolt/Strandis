//! Host server shared state: ownership claims, connection tracking and limits.

use crate::host_runtime::HostSessionCommand;
use crate::state::Inner;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tokio::sync::{watch, Notify, Semaphore};
use tokio_rustls::TlsAcceptor;

/// Controller ownership state machine from PROTOCOL.md §6.2.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ownership {
    Idle,
    Authenticating(u64),
    ApprovalPending(u64),
    Active { conn: u64, session_id: u32 },
    Closing(u64),
}

impl Ownership {
    fn owner(self) -> Option<u64> {
        match self {
            Ownership::Idle => None,
            Ownership::Authenticating(conn)
            | Ownership::ApprovalPending(conn)
            | Ownership::Closing(conn) => Some(conn),
            Ownership::Active { conn, .. } => Some(conn),
        }
    }
}

/// Shared host server state used by the accept loop and connection tasks.
pub struct HostServer {
    pub inner: Arc<Inner>,
    pub tls_acceptor: TlsAcceptor,
    pub stop_tx: watch::Sender<bool>,
    pub pre_auth: Arc<Semaphore>,
    ownership: Mutex<Ownership>,
    next_session_id: AtomicU32,
    conn_count: AtomicUsize,
    conn_done: Notify,
}

/// Decrements the live connection counter when a connection task ends.
pub struct ConnGuard {
    server: Arc<HostServer>,
}

impl Drop for ConnGuard {
    fn drop(&mut self) {
        self.server.conn_count.fetch_sub(1, Ordering::SeqCst);
        self.server.conn_done.notify_waiters();
    }
}

impl HostServer {
    pub fn new(inner: Arc<Inner>, tls_acceptor: TlsAcceptor) -> Self {
        let (stop_tx, _) = watch::channel(false);
        Self {
            inner,
            tls_acceptor,
            stop_tx,
            pre_auth: Arc::new(Semaphore::new(strandis_protocol::MAX_PRE_AUTH_CONNECTIONS)),
            ownership: Mutex::new(Ownership::Idle),
            next_session_id: AtomicU32::new(1),
            conn_count: AtomicUsize::new(0),
            conn_done: Notify::new(),
        }
    }

    /// Registers a live connection task for host-stop waits.
    pub fn track_conn(self: &Arc<Self>) -> ConnGuard {
        self.conn_count.fetch_add(1, Ordering::SeqCst);
        ConnGuard {
            server: Arc::clone(self),
        }
    }

    pub fn live_connections(&self) -> usize {
        self.conn_count.load(Ordering::SeqCst)
    }

    /// Waits until all tracked connection tasks exit or the budget expires.
    pub async fn wait_connections(&self, budget: std::time::Duration) {
        let deadline = tokio::time::Instant::now() + budget;
        loop {
            if self.live_connections() == 0 {
                return;
            }
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            if remaining.is_zero() {
                return;
            }
            let notify = self.conn_done.notified();
            if self.live_connections() == 0 {
                return;
            }
            let _ = tokio::time::timeout(remaining, notify).await;
        }
    }

    /// Atomically claims `Idle -> Authenticating` for `conn`.
    pub fn claim_authenticating(&self, conn: u64) -> bool {
        let mut guard = self.lock_ownership();
        if matches!(*guard, Ownership::Idle) {
            *guard = Ownership::Authenticating(conn);
            true
        } else {
            false
        }
    }

    /// Moves `Authenticating(conn) -> ApprovalPending(conn)`.
    pub fn to_approval_pending(&self, conn: u64) -> bool {
        let mut guard = self.lock_ownership();
        if matches!(*guard, Ownership::Authenticating(owner) if owner == conn) {
            *guard = Ownership::ApprovalPending(conn);
            true
        } else {
            false
        }
    }

    /// Moves any owned non-idle state to `Active` for `conn`.
    pub fn to_active(&self, conn: u64, session_id: u32) -> bool {
        let mut guard = self.lock_ownership();
        let owned = matches!(
            *guard,
            Ownership::Authenticating(owner) | Ownership::ApprovalPending(owner) if owner == conn
        );
        if owned {
            *guard = Ownership::Active { conn, session_id };
            true
        } else {
            false
        }
    }

    /// Moves an owned state to `Closing`.
    pub fn to_closing(&self, conn: u64) {
        let mut guard = self.lock_ownership();
        if guard.owner() == Some(conn) && !matches!(*guard, Ownership::Idle) {
            *guard = Ownership::Closing(conn);
        }
    }

    /// Releases ownership back to `Idle` if `conn` is the current owner.
    pub fn release(&self, conn: u64) {
        let mut guard = self.lock_ownership();
        if guard.owner() == Some(conn) {
            *guard = Ownership::Idle;
        }
    }

    pub fn next_session_id(&self) -> u32 {
        self.next_session_id.fetch_add(1, Ordering::SeqCst)
    }

    pub fn is_stopping(&self) -> bool {
        *self.stop_tx.borrow()
    }

    pub fn request_stop(&self) {
        let _ = self.stop_tx.send(true);
    }

    /// Stores the active session command sender when transitioning to Active.
    pub fn install_session_sender(
        &self,
        sender: tokio::sync::mpsc::UnboundedSender<HostSessionCommand>,
    ) {
        if let Ok(mut runtime) = self.inner.host.lock() {
            runtime.session_tx = Some(sender);
        }
    }

    fn lock_ownership(&self) -> std::sync::MutexGuard<'_, Ownership> {
        match self.ownership.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }
}
