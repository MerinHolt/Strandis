//! Host start/stop, TCP accept loop and pre-auth connection handling.

use crate::credentials;
use crate::error::StrandisError;
use crate::frames::{read_frame, FrameReadError};
use crate::host_auth::{self, AuthResult};
use crate::host_server::HostServer;
use crate::host_session;
use crate::settings;
use crate::state::{emit_host_status, ensure_identity, host_status, lock_host, Inner};
use crate::tls;
use crate::types::{HostAuthMode, PasswordMode};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use strandis_protocol as protocol;
use strandis_protocol::{AuthErrCode, ClientMessage, FrameKind, ProtocolError, ServerMessage};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::OwnedSemaphorePermit;
use tokio::time::timeout;

/// Starts hosting: binds, loads identity and spawns the accept loop.
pub async fn start_host(inner: Arc<Inner>) -> Result<crate::types::HostStatus, StrandisError> {
    let _ops = inner.host_ops.lock().await;
    if lock_host(&inner).running {
        return Ok(host_status(&inner));
    }
    let settings = settings::load_settings(&inner.paths.data_dir);
    let settings = settings::save_settings(&inner.paths.data_dir, &settings)?;
    let identity = ensure_identity(&inner)?;
    let acceptor = tls::server_acceptor(&identity.cert_der, &identity.key_der)
        .map_err(StrandisError::internal)?;
    let listener = match TcpListener::bind(("0.0.0.0", settings.port)).await {
        Ok(listener) => listener,
        Err(error) => {
            let message = format!("unable to bind port {}: {error}", settings.port);
            {
                let mut runtime = lock_host(&inner);
                runtime.error = Some(message.clone());
            }
            emit_host_status(&inner);
            return Err(StrandisError::internal(message));
        }
    };
    let session_password = if settings.password_mode == PasswordMode::Session {
        let raw = credentials::generate_session_password()?;
        Some(credentials::format_session_password(&raw))
    } else {
        None
    };
    let server = Arc::new(HostServer::new(Arc::clone(&inner), acceptor));
    {
        let mut runtime = lock_host(&inner);
        runtime.running = true;
        runtime.error = None;
        runtime.control = true;
        runtime.paused = false;
        runtime.controller_name = None;
        runtime.session_id = None;
        runtime.pending_approval = None;
        runtime.approval_decision = None;
        runtime.session_password = session_password;
        runtime.port = settings.port;
        runtime.host_name = settings.host_name.clone();
        runtime.auth_mode = settings.password_mode.auth_mode();
        runtime.stop_tx = Some(server.stop_tx.clone());
        runtime.server = Some(Arc::clone(&server));
    }
    let task_server = Arc::clone(&server);
    let task = tokio::spawn(async move { accept_loop(task_server, listener).await });
    {
        let mut runtime = lock_host(&inner);
        runtime.listener_task = Some(task);
    }
    emit_host_status(&inner);
    Ok(host_status(&inner))
}

/// Stops hosting, tears down the active session and waits for closure.
pub async fn stop_host(inner: Arc<Inner>) -> Result<crate::types::HostStatus, StrandisError> {
    let _ops = inner.host_ops.lock().await;
    let (server, task) = {
        let mut runtime = lock_host(&inner);
        if !runtime.running {
            return Ok(host_status(&inner));
        }
        (runtime.server.clone(), runtime.listener_task.take())
    };
    if let Some(server) = &server {
        server.request_stop();
    }
    if let Some(mut task) = task {
        if timeout(Duration::from_millis(1200), &mut task)
            .await
            .is_err()
        {
            task.abort();
        }
    }
    let budget = inner.config.timings.close_timeout + Duration::from_millis(500);
    if let Some(server) = &server {
        server.wait_connections(budget).await;
    }
    {
        let mut runtime = lock_host(&inner);
        runtime.running = false;
        runtime.control = true;
        runtime.paused = false;
        runtime.controller_name = None;
        runtime.session_id = None;
        runtime.pending_approval = None;
        runtime.approval_decision = None;
        runtime.session_password = None;
        runtime.stop_tx = None;
        runtime.server = None;
        runtime.session_tx = None;
        runtime.listener_task = None;
    }
    emit_host_status(&inner);
    Ok(host_status(&inner))
}

async fn accept_loop(server: Arc<HostServer>, listener: TcpListener) {
    let mut stop_rx = server.stop_tx.subscribe();
    loop {
        if server.is_stopping() {
            break;
        }
        tokio::select! {
            changed = stop_rx.changed() => {
                let _ = changed;
                if *stop_rx.borrow() {
                    break;
                }
            }
            accepted = listener.accept() => {
                match accepted {
                    Ok((stream, peer)) => {
                        let Ok(permit) = Arc::clone(&server.pre_auth).try_acquire_owned() else {
                            drop(stream);
                            continue;
                        };
                        let task_server = Arc::clone(&server);
                        let guard = Arc::clone(&server).track_conn();
                        tokio::spawn(async move {
                            let _guard = guard;
                            handle_connection(task_server, stream, peer, permit).await;
                        });
                    }
                    Err(_) => {
                        tokio::time::sleep(Duration::from_millis(10)).await;
                    }
                }
            }
        }
    }
}

async fn handle_connection(
    server: Arc<HostServer>,
    tcp: TcpStream,
    peer: SocketAddr,
    permit: OwnedSemaphorePermit,
) {
    let inner = Arc::clone(&server.inner);
    let timings = inner.config.timings.clone();
    let mut stop_rx = server.stop_tx.subscribe();
    if *stop_rx.borrow() {
        return;
    }
    let tls_result = tokio::select! {
        changed = stop_rx.changed() => {
            let _ = changed;
            return;
        }
        result = timeout(timings.tls_handshake, server.tls_acceptor.accept(tcp)) => result,
    };
    let mut stream = match tls_result {
        Ok(Ok(stream)) => stream,
        _ => return,
    };
    if !host_auth::alpn_valid(&stream) {
        return;
    }
    let (host_name, auth_mode) = {
        let runtime = lock_host(&inner);
        (runtime.host_name.clone(), runtime.auth_mode)
    };
    let hello = ServerMessage::Hello(protocol::Hello {
        protocol_version: protocol::PROTOCOL_VERSION,
        host_name,
        auth_mode: auth_mode.to_protocol(),
    });
    if host_auth::write_pre(&mut stream, &hello, timings.write_timeout)
        .await
        .is_err()
    {
        return;
    }
    let deadline = tokio::time::Instant::now() + timings.auth_deadline;
    let auth = loop {
        if *stop_rx.borrow() {
            return;
        }
        let read =
            tokio::time::timeout_at(deadline, read_frame(&mut stream, protocol::Phase::PreAuth));
        tokio::select! {
            changed = stop_rx.changed() => {
                let _ = changed;
                if *stop_rx.borrow() {
                    return;
                }
            }
            result = read => match result {
                Err(_) => {
                    host_auth::send_auth_err(
                        &mut stream,
                        timings.write_timeout,
                        AuthErrCode::Timeout,
                        "authentication timed out",
                        None,
                    )
                    .await;
                    host_auth::close_tls(&mut stream, timings.close_timeout).await;
                    return;
                }
                Ok(Err(FrameReadError::Protocol(error))) => {
                    host_auth::send_auth_err(
                        &mut stream,
                        timings.write_timeout,
                        AuthErrCode::ProtocolError,
                        &error.to_string(),
                        None,
                    )
                    .await;
                    host_auth::close_tls(&mut stream, timings.close_timeout).await;
                    return;
                }
                Ok(Err(_)) => return,
                Ok(Ok(frame)) => {
                    if frame.kind != FrameKind::Json {
                        host_auth::send_auth_err(
                            &mut stream,
                            timings.write_timeout,
                            AuthErrCode::ProtocolError,
                            "invalid pre-auth frame kind",
                            None,
                        )
                        .await;
                        host_auth::close_tls(&mut stream, timings.close_timeout).await;
                        return;
                    }
                    match protocol::parse_client_pre_auth(&frame.payload) {
                        Ok(ClientMessage::Auth(auth)) => break auth,
                        Ok(_) => {
                            host_auth::send_auth_err(
                                &mut stream,
                                timings.write_timeout,
                                AuthErrCode::ProtocolError,
                                "invalid pre-auth message",
                                None,
                            )
                            .await;
                            host_auth::close_tls(&mut stream, timings.close_timeout).await;
                            return;
                        }
                        Err(ProtocolError::UnsupportedVersion(_)) => {
                            host_auth::send_auth_err(
                                &mut stream,
                                timings.write_timeout,
                                AuthErrCode::UnsupportedVersion,
                                "unsupported protocol version",
                                None,
                            )
                            .await;
                            host_auth::close_tls(&mut stream, timings.close_timeout).await;
                            return;
                        }
                        Err(error) => {
                            host_auth::send_auth_err(
                                &mut stream,
                                timings.write_timeout,
                                AuthErrCode::ProtocolError,
                                &error.to_string(),
                                None,
                            )
                            .await;
                            host_auth::close_tls(&mut stream, timings.close_timeout).await;
                            return;
                        }
                    }
                }
            },
        }
    };
    let (cmd_tx, cmd_rx) = tokio::sync::mpsc::unbounded_channel();
    let conn_id = inner.next_conn_id();
    let remote = peer.ip().to_string();
    let result = if auth_mode == HostAuthMode::Password {
        let deadline = tokio::time::Instant::now() + timings.auth_deadline;
        match tokio::time::timeout_at(
            deadline,
            host_auth::authenticate(
                &server,
                conn_id,
                &auth,
                auth_mode,
                &remote,
                &mut stream,
                cmd_tx,
            ),
        )
        .await
        {
            Ok(result) => result,
            Err(_) => {
                host_auth::send_auth_err(
                    &mut stream,
                    timings.write_timeout,
                    AuthErrCode::Timeout,
                    "authentication timed out",
                    None,
                )
                .await;
                AuthResult::Rejected
            }
        }
    } else {
        host_auth::authenticate(
            &server,
            conn_id,
            &auth,
            auth_mode,
            &remote,
            &mut stream,
            cmd_tx,
        )
        .await
    };
    drop(permit);
    match result {
        AuthResult::Active {
            session_id,
            client_name,
        } => {
            host_session::run_active(
                inner,
                Arc::clone(&server),
                conn_id,
                session_id,
                client_name,
                stream,
                cmd_rx,
            )
            .await;
        }
        AuthResult::Rejected => {
            host_auth::close_tls(&mut stream, timings.close_timeout).await;
            server.release(conn_id);
        }
    }
}
