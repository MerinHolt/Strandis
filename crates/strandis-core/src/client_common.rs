//! Shared client connection metadata, status builders and error helpers.

use crate::error::StrandisError;
use crate::history;
use crate::state::{push_history, Inner};
use crate::types::{
    ClientError, ClientPhase, ClientStatus, HistoryDirection, HistoryResult, HostAuthMode,
};
use std::sync::Arc;
use std::time::Duration;
use strandis_protocol as protocol;
use strandis_protocol::{AuthErrCode, ClientMessage, ErrorCode, Phase};
use tokio::io::ReadHalf;
use tokio::net::TcpStream;
use tokio_rustls::client::TlsStream as ClientTlsStream;

/// Read half of the connected client TLS stream.
pub(crate) type ClientReadHalf = ReadHalf<ClientTlsStream<TcpStream>>;

/// Boundedly drains the peer stream until EOF after a graceful `bye`.
pub(crate) async fn wait_peer_close(reader: &mut ClientReadHalf, close_timeout: Duration) {
    use tokio::io::AsyncReadExt;
    let budget = close_timeout + Duration::from_millis(250);
    let drain = async {
        let mut buf = [0u8; 64];
        loop {
            match reader.read(&mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
        }
    };
    let _ = tokio::time::timeout(budget, drain).await;
}

/// Connection attempt identity shared by the API layer and the session task.
#[derive(Debug, Clone)]
pub(crate) struct ClientInfo {
    pub host: String,
    pub port: u16,
    pub label: Option<String>,
    pub saved_host_id: Option<String>,
    pub destination: String,
    pub client_name: String,
    pub auth_mode: HostAuthMode,
    pub pin_hex: String,
    pub safety_code: String,
    pub trusted_pin: bool,
}

/// Current protocol stage of one client connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stage {
    AwaitingTrust,
    AwaitingPassword,
    AwaitingApproval,
    Authenticating,
    Active,
}

impl ClientInfo {
    /// Builds a status snapshot with the connection identity fields filled in.
    pub fn base_status(&self, phase: ClientPhase) -> ClientStatus {
        ClientStatus {
            phase,
            host: Some(self.host.clone()),
            port: Some(self.port),
            label: self.label.clone(),
            saved_host_id: self.saved_host_id.clone(),
            auth_mode: Some(self.auth_mode),
            pin: Some(self.pin_hex.clone()),
            safety_code: Some(self.safety_code.clone()),
            destination: Some(self.destination.clone()),
            trusted_pin: self.trusted_pin,
            ..ClientStatus::default()
        }
    }

    /// Builds a terminal error snapshot.
    pub fn error_status(
        &self,
        code: &str,
        message: &str,
        retry_after_ms: Option<u32>,
    ) -> ClientStatus {
        let mut status = self.base_status(ClientPhase::Error);
        status.approval_pending = false;
        status.error = Some(ClientError {
            code: code.to_string(),
            message: message.to_string(),
            retry_after_ms,
        });
        status
    }
}

/// Initial status for a freshly spawned connection task.
pub(crate) fn status_for_stage(info: &ClientInfo, stage: Stage) -> ClientStatus {
    match stage {
        Stage::AwaitingTrust => info.base_status(ClientPhase::AwaitingTrust),
        Stage::AwaitingPassword => info.base_status(ClientPhase::AwaitingPassword),
        Stage::AwaitingApproval => {
            let mut status = info.base_status(ClientPhase::AwaitingApproval);
            status.approval_pending = true;
            status
        }
        Stage::Authenticating => info.base_status(ClientPhase::Authenticating),
        Stage::Active => info.base_status(ClientPhase::Active),
    }
}

/// Builds a sanitized client name for `auth` from the optional label.
pub(crate) fn client_name_for(label: Option<&str>) -> String {
    let raw = label.unwrap_or("Strandis Client");
    let cleaned: String = raw.chars().filter(|ch| !ch.is_control()).take(64).collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "Strandis Client".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Encodes the pre-auth `auth` frame.
pub(crate) fn encode_auth_frame(
    info: &ClientInfo,
    password: Option<&str>,
) -> Result<Vec<u8>, StrandisError> {
    let auth = protocol::AuthMessage {
        protocol_version: protocol::PROTOCOL_VERSION,
        client_name: info.client_name.clone(),
        password: password.map(str::to_string),
    };
    let payload = protocol::encode_client_message(&ClientMessage::Auth(auth))
        .map_err(|error| StrandisError::internal(error.to_string()))?;
    protocol::encode_json_frame(Phase::PreAuth, &payload)
        .map_err(|error| StrandisError::internal(error.to_string()))
}

/// Encodes any post-auth client frame.
pub(crate) fn encode_post_frame(message: &ClientMessage) -> Result<Vec<u8>, StrandisError> {
    crate::frames::encode_client_frame(message)
        .map_err(|error| StrandisError::internal(error.to_string()))
}

/// Maps a frame write failure to a typed client error.
pub(crate) fn write_failure(error: crate::frames::FrameWriteError) -> StrandisError {
    match error {
        crate::frames::FrameWriteError::Timeout => StrandisError::new("timeout", "write timed out"),
        crate::frames::FrameWriteError::Io(detail) => {
            StrandisError::new("networkError", format!("write failed: {detail}"))
        }
    }
}

/// Protocol error code string for an `authErr`.
pub(crate) fn auth_err_code_text(code: AuthErrCode) -> &'static str {
    match code {
        AuthErrCode::UnsupportedVersion => "unsupportedVersion",
        AuthErrCode::Busy => "busy",
        AuthErrCode::Locked => "locked",
        AuthErrCode::InvalidCredentials => "invalidCredentials",
        AuthErrCode::ApprovalDenied => "approvalDenied",
        AuthErrCode::ProtocolError => "protocolError",
        AuthErrCode::InternalError => "internalError",
        AuthErrCode::Timeout => "timeout",
    }
}

/// Default diagnostic text when the host omits an `authErr.message`.
pub(crate) fn auth_err_default_message(code: AuthErrCode) -> &'static str {
    match code {
        AuthErrCode::UnsupportedVersion => "unsupported protocol version",
        AuthErrCode::Busy => "host is busy",
        AuthErrCode::Locked => "too many failed attempts",
        AuthErrCode::InvalidCredentials => "invalid credentials",
        AuthErrCode::ApprovalDenied => "approval denied",
        AuthErrCode::ProtocolError => "protocol error",
        AuthErrCode::InternalError => "host internal error",
        AuthErrCode::Timeout => "authentication timed out",
    }
}

/// History result recorded for a rejected authentication attempt.
pub(crate) fn auth_err_history_result(code: AuthErrCode) -> HistoryResult {
    match code {
        AuthErrCode::InvalidCredentials | AuthErrCode::Locked | AuthErrCode::ApprovalDenied => {
            HistoryResult::AuthFailed
        }
        _ => HistoryResult::Error,
    }
}

/// Protocol error code string for a post-auth `error` message.
pub(crate) fn server_error_code_text(code: ErrorCode) -> &'static str {
    match code {
        ErrorCode::ProtocolError => "protocolError",
        ErrorCode::PermissionDenied => "permissionDenied",
        ErrorCode::InternalError => "internalError",
    }
}

/// Appends one controlled-connection history entry and emits the snapshot.
pub(crate) fn push_client_history(
    inner: &Arc<Inner>,
    info: &ClientInfo,
    result: HistoryResult,
    detail: Option<&str>,
) {
    let entry = history::make_entry(
        HistoryDirection::Controlled,
        info.destination.clone(),
        info.host.clone(),
        info.port,
        result,
        detail.map(|text| text.chars().take(200).collect()),
    );
    push_history(inner, entry);
}
