//! Host lifecycle, session control and approval API methods.

use crate::credentials;
use crate::error::StrandisError;
use crate::host_listener;
use crate::host_runtime::HostSessionCommand;
use crate::state::{emit_host_status, host_status, lock_host};
use crate::types::HostStatus;
use crate::util::unix_ms_now;
use crate::Core;
use std::time::Duration;
use tokio::sync::oneshot;

impl Core {
    /// Returns the current host status snapshot.
    pub async fn host_get_status(&self) -> Result<HostStatus, StrandisError> {
        Ok(host_status(&self.inner))
    }

    /// Starts hosting on the configured port.
    pub async fn host_start(&self) -> Result<HostStatus, StrandisError> {
        host_listener::start_host(self.inner.clone()).await
    }

    /// Stops hosting and tears down the active session.
    pub async fn host_stop(&self) -> Result<HostStatus, StrandisError> {
        host_listener::stop_host(self.inner.clone()).await
    }

    /// Enables or disables control permission for the active controller.
    pub async fn host_set_control(&self, control: bool) -> Result<HostStatus, StrandisError> {
        let sender = lock_host(&self.inner).session_tx.clone();
        if let Some(tx) = sender {
            let (ack_tx, ack_rx) = oneshot::channel();
            if tx
                .send(HostSessionCommand::SetControl {
                    control,
                    ack: ack_tx,
                })
                .is_ok()
            {
                let wait = Duration::from_secs(1)
                    + self.inner.config.timings.close_timeout * 2
                    + Duration::from_millis(500);
                let _ = tokio::time::timeout(wait, ack_rx).await;
                return Ok(host_status(&self.inner));
            }
        }
        {
            let mut runtime = lock_host(&self.inner);
            runtime.control = control;
        }
        emit_host_status(&self.inner);
        Ok(host_status(&self.inner))
    }

    /// Resets the host-wide authentication limiter.
    pub async fn host_reset_limiter(&self) -> Result<HostStatus, StrandisError> {
        let _ = self.inner.limiter.reset(unix_ms_now());
        emit_host_status(&self.inner);
        Ok(host_status(&self.inner))
    }

    /// Answers a pending approval prompt by request identifier.
    pub async fn host_approve(
        &self,
        request_id: String,
        allow: bool,
    ) -> Result<HostStatus, StrandisError> {
        let decision = {
            let mut runtime = lock_host(&self.inner);
            let matches = runtime
                .pending_approval
                .as_ref()
                .map(|pending| pending.request_id == request_id)
                .unwrap_or(false);
            if !matches {
                return Err(StrandisError::invalid_state(
                    "approval request is not pending",
                ));
            }
            match runtime.approval_decision.take() {
                Some(decision) => decision,
                None => {
                    return Err(StrandisError::invalid_state(
                        "approval request is not pending",
                    ))
                }
            }
        };
        let _ = decision.send(allow);
        let deadline = tokio::time::Instant::now() + Duration::from_secs(2);
        loop {
            let status = host_status(&self.inner);
            if status.pending_approval.is_none() || tokio::time::Instant::now() >= deadline {
                return Ok(status);
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    /// Rotates the session password while hosting in session mode.
    pub async fn host_rotate_password(&self) -> Result<HostStatus, StrandisError> {
        {
            let mut runtime = lock_host(&self.inner);
            if !runtime.running || runtime.session_password.is_none() {
                return Err(StrandisError::invalid_state(
                    "session password is only available while hosting in session mode",
                ));
            }
            let raw = credentials::generate_session_password()?;
            runtime.session_password = Some(credentials::format_session_password(&raw));
        }
        emit_host_status(&self.inner);
        Ok(host_status(&self.inner))
    }
}
