//! Shell-wide host and power state shared between commands, events and tray.
//!
//! Keep-awake is enabled only while the host is running and the persisted
//! `preventSleep` setting is true. Host lifecycle changes arrive from the host
//! commands, the settings command, tray actions and `hostStatus` events; all of
//! them converge on [`ShellState::refresh`].

use std::sync::atomic::{AtomicBool, Ordering};

use strandis_core::EventEnvelope;
use strandis_win32::KeepAwake;

/// Whether keep-awake should be active for the given host and settings flags.
pub fn desired_awake(host_running: bool, prevent_sleep: bool) -> bool {
    host_running && prevent_sleep
}

/// Extracts the `running` flag from a `hostStatus` event envelope.
pub fn host_running_from_envelope(envelope: &EventEnvelope) -> Option<bool> {
    if envelope.kind != "hostStatus" {
        return None;
    }
    envelope
        .payload
        .get("running")
        .and_then(|value| value.as_bool())
}

/// Result of one keep-awake application pass.
enum ApplyOutcome {
    /// The applied state matches the desired state at the end of the pass.
    Settled,
    /// Applying is not possible or failed; stop until the next state update.
    Stop,
}

/// Shared shell state that owns the keep-awake handle and its desired state.
pub struct ShellState {
    keep_awake: Option<KeepAwake>,
    prevent_sleep: AtomicBool,
    host_running: AtomicBool,
    awake_applied: AtomicBool,
    applying: AtomicBool,
}

impl ShellState {
    /// Creates the state with `preventSleep` enabled and the host stopped.
    pub fn new(keep_awake: Option<KeepAwake>) -> Self {
        Self {
            keep_awake,
            prevent_sleep: AtomicBool::new(true),
            host_running: AtomicBool::new(false),
            awake_applied: AtomicBool::new(false),
            applying: AtomicBool::new(false),
        }
    }

    /// Updates whether the host is running and re-evaluates keep-awake.
    pub fn set_host_running(&self, running: bool) {
        self.host_running.store(running, Ordering::SeqCst);
        self.refresh();
    }

    /// Updates the persisted `preventSleep` preference and re-evaluates keep-awake.
    pub fn set_prevent_sleep(&self, enabled: bool) {
        self.prevent_sleep.store(enabled, Ordering::SeqCst);
        self.refresh();
    }

    /// Applies the desired keep-awake state when it differs from the applied one.
    ///
    /// Only one caller applies at a time; `set_enabled` may block up to about a
    /// second on the keep-awake worker, so no lock is held while it runs.
    /// Concurrent state updates that arrive during an application pass are
    /// picked up by the outer re-check loop.
    pub fn refresh(&self) {
        loop {
            if self
                .applying
                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                .is_err()
            {
                return;
            }
            let outcome = self.apply_desired();
            self.applying.store(false, Ordering::SeqCst);
            match outcome {
                ApplyOutcome::Stop => return,
                ApplyOutcome::Settled => {
                    if self.desired() == self.awake_applied.load(Ordering::SeqCst) {
                        return;
                    }
                }
            }
        }
    }

    fn desired(&self) -> bool {
        desired_awake(
            self.host_running.load(Ordering::SeqCst),
            self.prevent_sleep.load(Ordering::SeqCst),
        )
    }

    fn apply_desired(&self) -> ApplyOutcome {
        loop {
            let desired = self.desired();
            if desired == self.awake_applied.load(Ordering::SeqCst) {
                return ApplyOutcome::Settled;
            }
            let Some(keep_awake) = self.keep_awake.as_ref() else {
                return ApplyOutcome::Stop;
            };
            match keep_awake.set_enabled(desired) {
                Ok(()) => self.awake_applied.store(desired, Ordering::SeqCst),
                Err(error) => {
                    eprintln!("[strandis] failed to set keep-awake to {desired}: {error}");
                    return ApplyOutcome::Stop;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn envelope(kind: &str, payload: serde_json::Value) -> EventEnvelope {
        EventEnvelope {
            v: 1,
            seq: 3,
            ts: 1_700_000_000,
            session_id: "session".to_string(),
            kind: kind.to_string(),
            payload,
        }
    }

    #[test]
    fn keep_awake_requires_running_host_and_prevent_sleep() {
        assert!(desired_awake(true, true));
        assert!(!desired_awake(true, false));
        assert!(!desired_awake(false, true));
        assert!(!desired_awake(false, false));
    }

    #[test]
    fn host_status_envelope_reports_running_flag() {
        let running = envelope("hostStatus", serde_json::json!({ "running": true }));
        let stopped = envelope("hostStatus", serde_json::json!({ "running": false }));
        assert_eq!(host_running_from_envelope(&running), Some(true));
        assert_eq!(host_running_from_envelope(&stopped), Some(false));
    }

    #[test]
    fn unrelated_or_malformed_envelope_is_ignored() {
        let other = envelope("clientStatus", serde_json::json!({ "running": true }));
        let missing = envelope("hostStatus", serde_json::json!({}));
        let wrong_type = envelope("hostStatus", serde_json::json!({ "running": "yes" }));
        assert_eq!(host_running_from_envelope(&other), None);
        assert_eq!(host_running_from_envelope(&missing), None);
        assert_eq!(host_running_from_envelope(&wrong_type), None);
    }

    #[test]
    fn state_without_keep_awake_handle_is_inert() {
        let state = ShellState::new(None);
        state.set_host_running(true);
        state.set_prevent_sleep(false);
        state.set_prevent_sleep(true);
        state.set_host_running(false);
        assert!(!state.awake_applied.load(Ordering::SeqCst));
    }
}
