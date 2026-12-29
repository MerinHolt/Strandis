//! Command handling for an active client connection task.

use crate::client_common::{
    client_name_for, encode_auth_frame, encode_post_frame, status_for_stage, wait_peer_close,
    ClientReadHalf, Stage,
};
use crate::client_run::{write_bytes, write_end, ClientWriteHalf, End, Session};
use crate::error::StrandisError;
use crate::platform::Timings;
use crate::state::ClientCommand;
use crate::types::{ClientStatus, HistoryResult, HostAuthMode, SavedHost, StreamConfig};
use strandis_protocol as protocol;
use strandis_protocol::ClientMessage;
use tokio::sync::oneshot;
use tokio::time::Instant;

/// Whether the command loop continues or the session ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CmdFlow {
    Continue,
    Ended,
}

struct TrustRequest {
    accept: bool,
    save_pin: bool,
    label: Option<String>,
    password: Option<String>,
    reply: oneshot::Sender<Result<ClientStatus, StrandisError>>,
}

/// Handles one API command delivered to the client task.
pub(crate) async fn handle_command(
    session: &mut Session,
    writer: &mut ClientWriteHalf,
    reader: &mut ClientReadHalf,
    command: ClientCommand,
    timings: &Timings,
) -> CmdFlow {
    match command {
        ClientCommand::ConfirmTrust {
            accept,
            save_pin,
            label,
            password,
            reply,
        } => {
            let request = TrustRequest {
                accept,
                save_pin,
                label,
                password,
                reply,
            };
            handle_confirm_trust(session, writer, request, timings).await
        }
        ClientCommand::SubmitAuth { password, reply } => {
            handle_submit_auth(session, writer, password, reply, timings).await
        }
        ClientCommand::ConfigureStream { config, reply } => {
            handle_configure(session, writer, config, reply, timings).await
        }
        ClientCommand::SendInput { events } => handle_input(session, writer, events, timings).await,
        ClientCommand::Disconnect { reply } => {
            let authenticated = session.authenticated;
            let end = if authenticated {
                End::Disconnect {
                    record: true,
                    bye: true,
                    release: true,
                }
            } else {
                End::Disconnect {
                    record: false,
                    bye: false,
                    release: false,
                }
            };
            let status = session.finish(writer, end).await;
            if authenticated {
                wait_peer_close(reader, timings.close_timeout).await;
            }
            let _ = reply.send(status);
            CmdFlow::Ended
        }
        ClientCommand::Cancel { reply } => {
            let authenticated = session.authenticated;
            let end = End::Disconnect {
                record: authenticated,
                bye: authenticated,
                release: authenticated,
            };
            let status = session.finish(writer, end).await;
            if authenticated {
                wait_peer_close(reader, timings.close_timeout).await;
            }
            let _ = reply.send(status);
            CmdFlow::Ended
        }
    }
}

async fn handle_confirm_trust(
    session: &mut Session,
    writer: &mut ClientWriteHalf,
    request: TrustRequest,
    timings: &Timings,
) -> CmdFlow {
    let TrustRequest {
        accept,
        save_pin,
        label,
        password,
        reply,
    } = request;
    if session.stage != Stage::AwaitingTrust || session.auth_sent || session.authenticated {
        let _ = reply.send(Err(StrandisError::invalid_state(
            "trust confirmation is not pending",
        )));
        return CmdFlow::Continue;
    }
    if !accept {
        let end = End::Disconnect {
            record: false,
            bye: false,
            release: false,
        };
        let status = session.finish(writer, end).await;
        let _ = reply.send(Ok(status));
        return CmdFlow::Ended;
    }
    if let Some(raw) = label {
        let cleaned: String = raw.chars().filter(|ch| !ch.is_control()).take(80).collect();
        let trimmed = cleaned.trim();
        if !trimmed.is_empty() {
            session.info.label = Some(trimmed.to_string());
            session.info.client_name = client_name_for(Some(trimmed));
        }
    }
    if let Some(secret) = password.as_deref() {
        if secret.len() > 256 {
            let _ = reply.send(Err(StrandisError::invalid(
                "password must be at most 256 UTF-8 bytes",
            )));
            return CmdFlow::Continue;
        }
    }
    if save_pin {
        let saved = SavedHost {
            id: session.info.saved_host_id.clone().unwrap_or_default(),
            label: session
                .info
                .label
                .clone()
                .unwrap_or_else(|| session.info.host.clone()),
            host: session.info.host.clone(),
            port: session.info.port,
            pin: session.info.pin_hex.clone(),
            safety_code: session.info.safety_code.clone(),
            last_connected_at: None,
        };
        match session.inner.hosts.upsert(saved) {
            Ok(list) => {
                session.info.saved_host_id = list
                    .iter()
                    .find(|entry| {
                        entry.host.eq_ignore_ascii_case(&session.info.host)
                            && entry.port == session.info.port
                    })
                    .map(|entry| entry.id.clone());
                session.info.trusted_pin = true;
            }
            Err(error) => {
                let end = End::Failed {
                    code: "internalError".to_string(),
                    message: error.message.clone(),
                    retry_after_ms: None,
                    history: HistoryResult::Error,
                    detail: Some(error.message),
                };
                let status = session.finish(writer, end).await;
                let _ = reply.send(Ok(status));
                return CmdFlow::Ended;
            }
        }
    }
    if session.info.auth_mode == HostAuthMode::Approval {
        let frame = match encode_auth_frame(&session.info, None) {
            Ok(frame) => frame,
            Err(error) => {
                let _ = reply.send(Err(error));
                return CmdFlow::Continue;
            }
        };
        if let Err(error) = write_bytes(writer, &frame, timings.write_timeout).await {
            let end = write_end(&error);
            let status = session.finish(writer, end).await;
            let _ = reply.send(Ok(status));
            return CmdFlow::Ended;
        }
        session.auth_sent = true;
        session.stage = Stage::AwaitingApproval;
        let status = status_for_stage(&session.info, Stage::AwaitingApproval);
        session.set_status(status.clone());
        let _ = reply.send(Ok(status));
        return CmdFlow::Continue;
    }
    let secret = password.filter(|value| !value.is_empty());
    if let Some(secret) = secret {
        let frame = match encode_auth_frame(&session.info, Some(&secret)) {
            Ok(frame) => frame,
            Err(error) => {
                let _ = reply.send(Err(error));
                return CmdFlow::Continue;
            }
        };
        if let Err(error) = write_bytes(writer, &frame, timings.write_timeout).await {
            let end = write_end(&error);
            let status = session.finish(writer, end).await;
            let _ = reply.send(Ok(status));
            return CmdFlow::Ended;
        }
        session.auth_sent = true;
        session.stage = Stage::Authenticating;
        let status = status_for_stage(&session.info, Stage::Authenticating);
        session.set_status(status.clone());
        let _ = reply.send(Ok(status));
    } else {
        session.stage = Stage::AwaitingPassword;
        let status = status_for_stage(&session.info, Stage::AwaitingPassword);
        session.set_status(status.clone());
        let _ = reply.send(Ok(status));
    }
    CmdFlow::Continue
}

async fn handle_submit_auth(
    session: &mut Session,
    writer: &mut ClientWriteHalf,
    password: String,
    reply: oneshot::Sender<Result<ClientStatus, StrandisError>>,
    timings: &Timings,
) -> CmdFlow {
    if session.stage != Stage::AwaitingPassword || session.auth_sent || session.authenticated {
        let _ = reply.send(Err(StrandisError::invalid_state(
            "password authentication is not pending",
        )));
        return CmdFlow::Continue;
    }
    if password.is_empty() || password.len() > 256 {
        let _ = reply.send(Err(StrandisError::invalid(
            "password must be 1..=256 UTF-8 bytes",
        )));
        return CmdFlow::Continue;
    }
    let secret = if password.is_empty() {
        None
    } else {
        Some(password.as_str())
    };
    let frame = match encode_auth_frame(&session.info, secret) {
        Ok(frame) => frame,
        Err(error) => {
            let _ = reply.send(Err(error));
            return CmdFlow::Continue;
        }
    };
    if let Err(error) = write_bytes(writer, &frame, timings.write_timeout).await {
        let end = write_end(&error);
        let status = session.finish(writer, end).await;
        let _ = reply.send(Ok(status));
        return CmdFlow::Ended;
    }
    session.auth_sent = true;
    session.stage = Stage::Authenticating;
    let status = status_for_stage(&session.info, Stage::Authenticating);
    session.set_status(status.clone());
    let _ = reply.send(Ok(status));
    CmdFlow::Continue
}

async fn handle_configure(
    session: &mut Session,
    writer: &mut ClientWriteHalf,
    config: StreamConfig,
    reply: oneshot::Sender<Result<(), StrandisError>>,
    timings: &Timings,
) -> CmdFlow {
    if let Err(detail) = config.validate() {
        let _ = reply.send(Err(StrandisError::invalid(detail)));
        return CmdFlow::Continue;
    }
    if !session.authenticated || session.stage != Stage::Active {
        let _ = reply.send(Err(StrandisError::invalid_state(
            "client session is not active",
        )));
        return CmdFlow::Continue;
    }
    let message = ClientMessage::ConfigureStream(config.to_protocol());
    let frame = match encode_post_frame(&message) {
        Ok(frame) => frame,
        Err(error) => {
            let _ = reply.send(Err(error));
            return CmdFlow::Continue;
        }
    };
    if let Err(error) = write_bytes(writer, &frame, timings.write_timeout).await {
        let end = write_end(&error);
        let _ = session.finish(writer, end).await;
        let _ = reply.send(Err(error));
        return CmdFlow::Ended;
    }
    session.update_status(|status| {
        status.stream = Some(config);
    });
    let _ = reply.send(Ok(()));
    CmdFlow::Continue
}

async fn handle_input(
    session: &mut Session,
    writer: &mut ClientWriteHalf,
    events: Vec<protocol::InputEvent>,
    timings: &Timings,
) -> CmdFlow {
    if !session.authenticated || !session.control {
        return CmdFlow::Continue;
    }
    let frames = session
        .input
        .push(events, Instant::now(), timings.pointer_move_interval);
    for frame in frames {
        if let Err(error) = write_bytes(writer, &frame, timings.write_timeout).await {
            let end = write_end(&error);
            let _ = session.finish(writer, end).await;
            return CmdFlow::Ended;
        }
    }
    CmdFlow::Continue
}
