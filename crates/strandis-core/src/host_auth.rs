//! Host pre-auth processing: claims, approval prompt, limiter and credentials.

use crate::credentials;
use crate::frames::{encode_server_frame, write_frame};
use crate::host_runtime::HostSessionCommand;
use crate::host_server::HostServer;
use crate::state::{clear_pending_approval, emit_host_status, lock_host, set_pending_approval};
use crate::tls;
use crate::types::HostAuthMode;
use std::sync::Arc;
use std::time::Duration;
use strandis_protocol as protocol;
use strandis_protocol::{AuthErr, AuthErrCode, ServerMessage};
use tokio::io::AsyncReadExt;
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio_rustls::server::TlsStream;

pub enum AuthResult {
    Active {
        session_id: u32,
        client_name: String,
    },
    Rejected,
}

/// Sends a pre-auth server frame with the configured write timeout.
pub async fn write_pre(
    stream: &mut TlsStream<TcpStream>,
    message: &ServerMessage,
    timeout: Duration,
) -> Result<(), String> {
    let frame =
        encode_server_frame(protocol::Phase::PreAuth, message).map_err(|e| e.to_string())?;
    write_frame(stream, &frame, timeout)
        .await
        .map_err(|error| format!("{error:?}"))
}

/// Sends `authErr` best-effort without leaking credentials.
pub async fn send_auth_err(
    stream: &mut TlsStream<TcpStream>,
    timeout: Duration,
    code: AuthErrCode,
    message: &str,
    retry_after_ms: Option<u32>,
) {
    let err = AuthErr {
        code,
        message: Some(message.chars().take(256).collect()),
        retry_after_ms,
    };
    let _ = write_pre(stream, &ServerMessage::AuthErr(err), timeout).await;
}

/// Best-effort TLS `close_notify` bounded by the close timeout.
pub async fn close_tls(stream: &mut TlsStream<TcpStream>, timeout: Duration) {
    use tokio::io::AsyncWriteExt;
    let _ = tokio::time::timeout(timeout, stream.shutdown()).await;
}

/// Applies the §7.3 authentication order for a parsed `auth` message.
pub async fn authenticate(
    server: &Arc<HostServer>,
    conn_id: u64,
    auth: &protocol::AuthMessage,
    auth_mode: HostAuthMode,
    remote_address: &str,
    stream: &mut TlsStream<TcpStream>,
    cmd_tx: mpsc::UnboundedSender<HostSessionCommand>,
) -> AuthResult {
    let timeout = server.inner.config.timings.write_timeout;
    if !server.claim_authenticating(conn_id) {
        send_auth_err(stream, timeout, AuthErrCode::Busy, "host is busy", None).await;
        return AuthResult::Rejected;
    }
    match auth_mode {
        HostAuthMode::Approval => {
            authenticate_approval(server, conn_id, auth, remote_address, stream, cmd_tx).await
        }
        HostAuthMode::Password => {
            authenticate_password(server, conn_id, auth, stream, cmd_tx).await
        }
    }
}

async fn authenticate_approval(
    server: &Arc<HostServer>,
    conn_id: u64,
    auth: &protocol::AuthMessage,
    remote_address: &str,
    stream: &mut TlsStream<TcpStream>,
    cmd_tx: mpsc::UnboundedSender<HostSessionCommand>,
) -> AuthResult {
    let timeout = server.inner.config.timings.write_timeout;
    if !server.to_approval_pending(conn_id) {
        send_auth_err(stream, timeout, AuthErrCode::Busy, "host is busy", None).await;
        return AuthResult::Rejected;
    }
    let (decision_tx, mut decision_rx) = tokio::sync::oneshot::channel::<bool>();
    {
        let mut runtime = lock_host(&server.inner);
        runtime.approval_decision = Some(decision_tx);
    }
    let request_id = uuid::Uuid::new_v4().to_string();
    set_pending_approval(
        &server.inner,
        request_id,
        auth.client_name.clone(),
        remote_address.to_string(),
    );
    let pending = ServerMessage::ApprovalPending;
    if write_pre(stream, &pending, timeout).await.is_err() {
        clear_pending_approval(&server.inner);
        emit_host_status(&server.inner);
        return AuthResult::Rejected;
    }
    let mut stop_rx = server.stop_tx.subscribe();
    let mut buf = [0u8; 1];
    let wait = loop {
        if *stop_rx.borrow() {
            break ApprovalWait::Aborted;
        }
        tokio::select! {
            result = &mut decision_rx => {
                break match result {
                    Ok(allow) => ApprovalWait::Decision(allow),
                    Err(_) => ApprovalWait::Aborted,
                };
            }
            changed = stop_rx.changed() => {
                let _ = changed;
                if *stop_rx.borrow() {
                    break ApprovalWait::Aborted;
                }
            }
            read = stream.read(&mut buf) => {
                match read {
                    Ok(0) | Err(_) => break ApprovalWait::Aborted,
                    Ok(_) => break ApprovalWait::Violation,
                }
            }
        }
    };
    clear_pending_approval(&server.inner);
    emit_host_status(&server.inner);
    match wait {
        ApprovalWait::Decision(true) => {
            // Corrupt limiter files are cleared only by explicit Reset limiter.
            // A failed persisted reset keeps the in-memory lock (fail closed).
            if !server.inner.limiter.is_corrupt() {
                let _ = server.inner.limiter.reset(crate::util::unix_ms_now());
            }
            activate(server, conn_id, &auth.client_name, stream, cmd_tx).await
        }
        ApprovalWait::Decision(false) => {
            send_auth_err(
                stream,
                timeout,
                AuthErrCode::ApprovalDenied,
                "approval denied",
                None,
            )
            .await;
            AuthResult::Rejected
        }
        ApprovalWait::Aborted => {
            if *stop_rx.borrow() {
                send_auth_err(
                    stream,
                    timeout,
                    AuthErrCode::InternalError,
                    "host stopping",
                    None,
                )
                .await;
            }
            AuthResult::Rejected
        }
        ApprovalWait::Violation => {
            send_auth_err(
                stream,
                timeout,
                AuthErrCode::ProtocolError,
                "unexpected pre-auth data while awaiting approval",
                None,
            )
            .await;
            AuthResult::Rejected
        }
    }
}

enum ApprovalWait {
    Decision(bool),
    Aborted,
    Violation,
}

async fn authenticate_password(
    server: &Arc<HostServer>,
    conn_id: u64,
    auth: &protocol::AuthMessage,
    stream: &mut TlsStream<TcpStream>,
    cmd_tx: mpsc::UnboundedSender<HostSessionCommand>,
) -> AuthResult {
    let timeout = server.inner.config.timings.write_timeout;
    let now = crate::util::unix_ms_now();
    if let Err(retry_after_ms) = server.inner.limiter.check(now) {
        send_auth_err(
            stream,
            timeout,
            AuthErrCode::Locked,
            "too many failed attempts",
            Some(retry_after_ms),
        )
        .await;
        return AuthResult::Rejected;
    }
    let session_password = lock_host(&server.inner).session_password.clone();
    let verified = match session_password {
        Some(display) => {
            let raw = credentials::normalize_session_password(&display).unwrap_or(display);
            let matched = match auth.password.as_deref() {
                Some(input) if !input.is_empty() => {
                    credentials::session_password_matches(&raw, input)
                }
                _ => false,
            };
            if matched {
                VerifyOutcome::Ok
            } else {
                VerifyOutcome::Failed
            }
        }
        None => verify_permanent(server, auth.password.as_deref(), stream, timeout).await,
    };
    match verified {
        VerifyOutcome::Ok => {
            let _ = server.inner.limiter.reset(crate::util::unix_ms_now());
            activate(server, conn_id, &auth.client_name, stream, cmd_tx).await
        }
        VerifyOutcome::Failed => {
            let _ = server.inner.limiter.record_failure_now();
            emit_host_status(&server.inner);
            send_auth_err(
                stream,
                timeout,
                AuthErrCode::InvalidCredentials,
                "invalid credentials",
                None,
            )
            .await;
            AuthResult::Rejected
        }
        VerifyOutcome::Aborted => AuthResult::Rejected,
    }
}

enum VerifyOutcome {
    Ok,
    Failed,
    Aborted,
}

async fn verify_permanent(
    server: &Arc<HostServer>,
    password: Option<&str>,
    stream: &mut TlsStream<TcpStream>,
    timeout: Duration,
) -> VerifyOutcome {
    let phc = match credentials::read_permanent_phc(&server.inner.paths.data_dir) {
        Ok(Some(phc)) => phc,
        Ok(None) | Err(_) => {
            // Missing, corrupt or unreadable server-side credential storage is a
            // host configuration fault, not a wrong client credential: fail closed
            // as internalError without counting a limiter failure (PROTOCOL 7.3/7.6).
            send_auth_err(
                stream,
                timeout,
                AuthErrCode::InternalError,
                "credential storage unavailable",
                None,
            )
            .await;
            return VerifyOutcome::Aborted;
        }
    };
    let Some(input) = password else {
        return VerifyOutcome::Failed;
    };
    if input.len() < 12 || input.len() > 256 {
        return VerifyOutcome::Failed;
    }
    let deadline = server.inner.config.timings.auth_deadline;
    let verify = credentials::verify_password(phc, input.to_string());
    match tokio::time::timeout(deadline, verify).await {
        Ok(Ok(true)) => VerifyOutcome::Ok,
        Ok(Ok(false)) => VerifyOutcome::Failed,
        Ok(Err(_)) => {
            send_auth_err(
                stream,
                timeout,
                AuthErrCode::InternalError,
                "credential verification failed",
                None,
            )
            .await;
            VerifyOutcome::Aborted
        }
        Err(_) => {
            send_auth_err(
                stream,
                timeout,
                AuthErrCode::Timeout,
                "authentication timed out",
                None,
            )
            .await;
            VerifyOutcome::Aborted
        }
    }
}

async fn activate(
    server: &Arc<HostServer>,
    conn_id: u64,
    client_name: &str,
    stream: &mut TlsStream<TcpStream>,
    cmd_tx: mpsc::UnboundedSender<HostSessionCommand>,
) -> AuthResult {
    let session_id = server.next_session_id();
    if !server.to_active(conn_id, session_id) {
        let timeout = server.inner.config.timings.write_timeout;
        send_auth_err(stream, timeout, AuthErrCode::Busy, "host is busy", None).await;
        return AuthResult::Rejected;
    }
    let auth_ok = protocol::AuthOk {
        protocol_version: protocol::PROTOCOL_VERSION,
        session_id,
        permissions: protocol::Permissions { control: true },
        stream: protocol::StreamRequest::default(),
    };
    let timeout = server.inner.config.timings.write_timeout;
    if write_pre(stream, &ServerMessage::AuthOk(auth_ok), timeout)
        .await
        .is_err()
    {
        server.release(conn_id);
        return AuthResult::Rejected;
    }
    server.install_session_sender(cmd_tx);
    {
        let mut runtime = lock_host(&server.inner);
        runtime.session_id = Some(session_id);
        runtime.controller_name = Some(client_name.to_string());
        runtime.control = true;
        runtime.paused = false;
        runtime.pending_approval = None;
        runtime.approval_decision = None;
        runtime.error = None;
    }
    emit_host_status(&server.inner);
    AuthResult::Active {
        session_id,
        client_name: client_name.to_string(),
    }
}

/// Verifies that a server stream negotiated ALPN `strandis/1`.
pub fn alpn_valid(stream: &TlsStream<TcpStream>) -> bool {
    tls::server_alpn_ok(stream)
}
