//! Pre-auth and post-auth server message handling for a client session.

use crate::client_common::{
    auth_err_code_text, auth_err_default_message, auth_err_history_result, status_for_stage, Stage,
};
use crate::client_input::InputState;
use crate::client_run::{failed_end, protocol_error, End, Session};
use crate::client_target::enter_active;
use crate::client_video::ClientVideo;
use crate::state::emit_permission;
use crate::types::{
    ClientPermissions, EffectiveStream, HistoryResult, HostAuthMode, StreamConfig, StreamStateName,
};
use std::sync::Arc;
use strandis_protocol::{ErrorCode, ServerMessage, StreamStateKind};
use tokio::time::Instant;

impl Session {
    pub(crate) fn on_pre_auth(&mut self, message: ServerMessage) -> Option<End> {
        match message {
            ServerMessage::Hello(_) => Some(protocol_error("duplicate hello")),
            ServerMessage::ApprovalPending => {
                let valid = self.auth_sent
                    && !self.authenticated
                    && self.info.auth_mode == HostAuthMode::Approval
                    && self.stage == Stage::AwaitingApproval;
                if valid {
                    let status = status_for_stage(&self.info, Stage::AwaitingApproval);
                    self.set_status(status);
                    // Mark the approval notice as seen so a duplicate becomes a protocol error.
                    self.stage = Stage::Authenticating;
                    None
                } else {
                    Some(protocol_error("approvalPending without approval auth"))
                }
            }
            ServerMessage::AuthErr(error) => {
                let code = auth_err_code_text(error.code).to_string();
                let raw = error
                    .message
                    .unwrap_or_else(|| auth_err_default_message(error.code).to_string());
                let message: String = raw.chars().take(200).collect();
                Some(End::Failed {
                    code,
                    message: message.clone(),
                    retry_after_ms: error.retry_after_ms,
                    history: auth_err_history_result(error.code),
                    detail: Some(message),
                })
            }
            ServerMessage::AuthOk(ok) => {
                if !self.auth_sent || self.authenticated || self.stage == Stage::AwaitingTrust {
                    return Some(protocol_error("authOk before auth"));
                }
                self.authenticated = true;
                self.stage = Stage::Active;
                self.control = ok.permissions.control;
                self.stream_running = false;
                self.video = Some(ClientVideo::new(Arc::clone(&self.inner)));
                self.input = InputState::new();
                let now = Instant::now();
                self.last_rx = now;
                self.last_stats_at = now;
                self.last_ping_at = None;
                self.pending_ping = None;
                self.rtt_ms = 0;
                self.status = enter_active(&self.inner, &self.info, &ok);
                None
            }
            _ => Some(protocol_error("unexpected pre-auth message")),
        }
    }

    pub(crate) fn on_post_auth(&mut self, message: ServerMessage) -> Option<End> {
        match message {
            ServerMessage::StreamState(state) => {
                self.stream_running = state.state == StreamStateKind::Running;
                if !self.stream_running {
                    if let Some(video) = self.video.as_mut() {
                        video.discard_partial();
                    }
                }
                let requested = StreamConfig::from_protocol(state.requested);
                let effective = EffectiveStream::from_protocol(state.effective);
                let name = StreamStateName::from_protocol(state.state);
                let reason = state.reason;
                self.update_status(|status| {
                    status.stream = Some(requested);
                    status.effective = Some(effective);
                    status.stream_state = Some(name);
                    status.stream_reason = reason;
                });
                None
            }
            ServerMessage::PermissionUpdate(permissions) => {
                self.control = permissions.control;
                if !self.control {
                    self.input.stop_view_only();
                }
                emit_permission(&self.inner, permissions.control);
                let control = permissions.control;
                self.update_status(|status| {
                    status.permissions = Some(ClientPermissions { control });
                });
                None
            }
            ServerMessage::Pong {
                id,
                client_time_ms: _,
            } => {
                if let Some((pending_id, sent_at)) = self.pending_ping {
                    if pending_id == id {
                        let elapsed = sent_at.elapsed().as_millis();
                        self.rtt_ms = u32::try_from(elapsed).unwrap_or(u32::MAX);
                        self.pending_ping = None;
                    }
                }
                None
            }
            ServerMessage::Error(error) => {
                if error.code == ErrorCode::PermissionDenied {
                    return None;
                }
                let code = crate::client_common::server_error_code_text(error.code);
                let default_text = match error.code {
                    ErrorCode::ProtocolError => "protocol error",
                    _ => "host internal error",
                };
                let message = error.message.unwrap_or_else(|| default_text.to_string());
                Some(failed_end(code, message, HistoryResult::Error))
            }
            _ => Some(protocol_error("unexpected post-auth message")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client_common::ClientInfo;
    use crate::client_input::InputState;
    use crate::client_run::{End, Session};
    use crate::paths::CorePaths;
    use crate::platform::CoreConfig;
    use crate::state::Inner;
    use crate::types::ClientPhase;
    use std::path::PathBuf;

    fn test_inner(tag: &str) -> (Arc<Inner>, PathBuf) {
        let base = std::env::temp_dir()
            .join("opencode")
            .join("strandis-core-tests")
            .join(format!("{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let paths = CorePaths::new(base.join("data"), base.join("identity"));
        let inner = Inner::new(paths, CoreConfig::default()).expect("inner");
        (Arc::new(inner), base)
    }

    fn approval_session(inner: Arc<Inner>) -> Session {
        let info = ClientInfo {
            host: "127.0.0.1".to_string(),
            port: 1,
            label: None,
            saved_host_id: None,
            destination: "127.0.0.1:1".to_string(),
            client_name: "Guest".to_string(),
            auth_mode: HostAuthMode::Approval,
            pin_hex: "00".repeat(32),
            safety_code: "00000".to_string(),
            trusted_pin: true,
        };
        let status = status_for_stage(&info, Stage::AwaitingApproval);
        let now = Instant::now();
        Session {
            inner,
            info,
            generation: 1,
            stage: Stage::AwaitingApproval,
            auth_sent: true,
            authenticated: false,
            control: false,
            stream_running: false,
            status,
            video: None,
            input: InputState::new(),
            last_rx: now,
            last_ping_at: None,
            pending_ping: None,
            rtt_ms: 0,
            last_stats_at: now,
        }
    }

    #[test]
    fn duplicate_approval_pending_is_protocol_error() {
        let (inner, root) = test_inner("client-session-approval-dup");
        let mut session = approval_session(inner);
        assert!(session
            .on_pre_auth(ServerMessage::ApprovalPending)
            .is_none());
        assert_eq!(session.status.phase, ClientPhase::AwaitingApproval);
        assert!(session.status.approval_pending);
        assert_eq!(session.stage, Stage::Authenticating);
        match session.on_pre_auth(ServerMessage::ApprovalPending) {
            Some(End::Failed { code, .. }) => assert_eq!(code, "protocolError"),
            _ => panic!("duplicate approvalPending must end with protocolError"),
        }
        let _ = std::fs::remove_dir_all(root);
    }
}
