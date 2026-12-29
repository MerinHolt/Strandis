//! Public client connection orchestration and command dispatch.

use crate::client_common::{
    encode_auth_frame, push_client_history, status_for_stage, write_failure, ClientInfo, Stage,
};
use crate::client_handshake::{establish, ConnectFailure};
use crate::client_input::convert_input_event;
use crate::client_run::{run_session, SessionStart};
use crate::client_target::{clear_session, live_session, ClientTarget};
use crate::error::StrandisError;
use crate::platform::Timings;
use crate::state::{lock_client, publish_client_status, ClientCommand, ClientSessionHandle, Inner};
use crate::types::{
    ClientPhase, ClientStatus, HistoryResult, HostAuthMode, StreamConfig, VideoSink,
};
use crate::Core;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpStream;
use tokio::sync::{mpsc, oneshot};
use tokio_rustls::client::TlsStream as ClientTlsStream;

/// Sends a command that returns a fresh status snapshot and awaits its reply.
async fn command_status(
    inner: &Arc<Inner>,
    build: impl FnOnce(oneshot::Sender<Result<ClientStatus, StrandisError>>) -> ClientCommand,
) -> Result<ClientStatus, StrandisError> {
    let handle = live_session(inner)
        .ok_or_else(|| StrandisError::invalid_state("no client connection is active"))?;
    let (reply_tx, reply_rx) = oneshot::channel();
    handle
        .tx
        .send(build(reply_tx))
        .map_err(|_| StrandisError::invalid_state("client connection has ended"))?;
    match reply_rx.await {
        Ok(result) => result,
        Err(_) => Err(StrandisError::invalid_state("client connection has ended")),
    }
}

/// Cancels or disconnects the live session, resetting a stale error snapshot.
async fn stop_session(inner: &Arc<Inner>, cancel: bool) -> Result<ClientStatus, StrandisError> {
    if let Some(handle) = live_session(inner) {
        let (reply_tx, reply_rx) = oneshot::channel();
        let command = if cancel {
            ClientCommand::Cancel { reply: reply_tx }
        } else {
            ClientCommand::Disconnect { reply: reply_tx }
        };
        if handle.tx.send(command).is_ok() {
            if let Ok(status) = reply_rx.await {
                return Ok(status);
            }
        }
        let _ = live_session(inner);
        return Ok(lock_client(inner).status.clone());
    }
    Ok(publish_client_status(inner, ClientStatus::default()))
}

/// Cancels a previous live session before a fresh connect attempt.
async fn cancel_existing(inner: &Arc<Inner>) {
    let Some(handle) = live_session(inner) else {
        return;
    };
    let (reply_tx, reply_rx) = oneshot::channel();
    if handle
        .tx
        .send(ClientCommand::Cancel { reply: reply_tx })
        .is_ok()
    {
        if tokio::time::timeout(Duration::from_secs(2), reply_rx)
            .await
            .is_err()
        {
            handle.abort.abort();
        }
    } else {
        handle.abort.abort();
    }
    clear_session(inner, handle.generation);
}

fn fail_target(
    inner: &Arc<Inner>,
    target: &ClientTarget,
    generation: u64,
    failure: &ConnectFailure,
) {
    target.push_history(inner, failure.history, Some(failure.message.clone()));
    clear_session(inner, generation);
    let mut status = target.error_before_hello(failure.code, &failure.message);
    if let Some(retry) = failure.retry_after_ms {
        if let Some(error) = status.error.as_mut() {
            error.retry_after_ms = Some(retry);
        }
    }
    publish_client_status(inner, status);
}

fn fail_session(inner: &Arc<Inner>, info: &ClientInfo, generation: u64, code: &str, message: &str) {
    push_client_history(inner, info, HistoryResult::Error, Some(message));
    clear_session(inner, generation);
    publish_client_status(inner, info.error_status(code, message, None));
}

async fn write_initial_auth(
    stream: &mut ClientTlsStream<TcpStream>,
    info: &ClientInfo,
    timings: &Timings,
) -> Result<(), StrandisError> {
    let frame = encode_auth_frame(info, None)?;
    crate::frames::write_frame(stream, &frame, timings.write_timeout)
        .await
        .map_err(write_failure)
}

/// Runs the TCP/TLS/hello setup followed by the session loop.
async fn connect_task(
    inner: Arc<Inner>,
    target: ClientTarget,
    generation: u64,
    mut rx: mpsc::UnboundedReceiver<ClientCommand>,
) {
    let timings = inner.config.timings.clone();
    let outcome = {
        let connect = establish(&target, &timings);
        tokio::pin!(connect);
        loop {
            tokio::select! {
                result = &mut connect => break result,
                command = rx.recv() => match command {
                    Some(ClientCommand::Cancel { reply })
                    | Some(ClientCommand::Disconnect { reply }) => {
                        clear_session(&inner, generation);
                        let status = publish_client_status(&inner, ClientStatus::default());
                        let _ = reply.send(status);
                        return;
                    }
                    Some(ClientCommand::ConfirmTrust { reply, .. })
                    | Some(ClientCommand::SubmitAuth { reply, .. }) => {
                        let _ = reply.send(Err(StrandisError::invalid_state(
                            "connection is not ready for authentication",
                        )));
                    }
                    Some(ClientCommand::ConfigureStream { reply, .. }) => {
                        let _ = reply.send(Err(StrandisError::invalid_state(
                            "client session is not active",
                        )));
                    }
                    Some(ClientCommand::SendInput { .. }) => {}
                    None => {
                        clear_session(&inner, generation);
                        return;
                    }
                }
            }
        }
    };
    let established = match outcome {
        Ok(established) => established,
        Err(failure) => {
            fail_target(&inner, &target, generation, &failure);
            return;
        }
    };
    let info = target.info(established.pin, established.auth_mode, target.saved_pin);
    let mut stream = established.stream;
    let (stage, auth_sent) = if !target.saved_pin {
        (Stage::AwaitingTrust, false)
    } else if info.auth_mode == HostAuthMode::Approval {
        if let Err(error) = write_initial_auth(&mut stream, &info, &timings).await {
            fail_session(&inner, &info, generation, &error.code, &error.message);
            return;
        }
        (Stage::AwaitingApproval, true)
    } else {
        (Stage::AwaitingPassword, false)
    };
    let status = publish_client_status(&inner, status_for_stage(&info, stage));
    let start = SessionStart {
        info,
        generation,
        stage,
        auth_sent,
        status,
    };
    run_session(inner, start, stream, rx).await;
}

impl Core {
    /// Returns the latest client status snapshot.
    pub async fn client_get_status(&self) -> Result<ClientStatus, StrandisError> {
        let _ = live_session(&self.inner);
        Ok(lock_client(&self.inner).status.clone())
    }

    /// Validates the target, cancels any prior session and starts connecting.
    pub async fn client_connect(
        &self,
        host: String,
        port: u16,
        pin: Option<String>,
        saved_host_id: Option<String>,
        label: Option<String>,
    ) -> Result<ClientStatus, StrandisError> {
        let _ops = self.inner.client_ops.lock().await;
        let target = ClientTarget::resolve(&self.inner, &host, port, pin, saved_host_id, label)?;
        cancel_existing(&self.inner).await;
        let generation = self.inner.next_generation();
        let (tx, rx) = mpsc::unbounded_channel();
        let (start_tx, start_rx) = oneshot::channel::<()>();
        let task_inner = Arc::clone(&self.inner);
        let task_target = target.clone();
        let join = tokio::spawn(async move {
            if start_rx.await.is_err() {
                clear_session(&task_inner, generation);
                return;
            }
            connect_task(task_inner, task_target, generation, rx).await;
        });
        let abort = join.abort_handle();
        {
            let mut state = lock_client(&self.inner);
            state.session = Some(ClientSessionHandle {
                generation,
                tx,
                abort,
            });
        }
        let connecting =
            publish_client_status(&self.inner, target.base_status(ClientPhase::Connecting));
        let _ = start_tx.send(());
        Ok(connecting)
    }

    /// Confirms or declines first-trust and optionally saves the pinned host.
    pub async fn client_confirm_trust(
        &self,
        accept: bool,
        save_pin: bool,
        label: Option<String>,
        password: Option<String>,
    ) -> Result<ClientStatus, StrandisError> {
        command_status(&self.inner, |reply| ClientCommand::ConfirmTrust {
            accept,
            save_pin,
            label,
            password,
            reply,
        })
        .await
    }

    /// Submits the password for a trusted password-mode host.
    pub async fn client_submit_auth(
        &self,
        password: String,
    ) -> Result<ClientStatus, StrandisError> {
        command_status(&self.inner, |reply| ClientCommand::SubmitAuth {
            password,
            reply,
        })
        .await
    }

    /// Cancels a pending connect or authentication flow.
    pub async fn client_cancel_connect(&self) -> Result<ClientStatus, StrandisError> {
        stop_session(&self.inner, true).await
    }

    /// Gracefully disconnects the active session (or clears a terminal state).
    pub async fn client_disconnect(&self) -> Result<ClientStatus, StrandisError> {
        stop_session(&self.inner, false).await
    }

    /// Converts and queues renderer input events for the active session.
    pub async fn client_send_input(
        &self,
        events: Vec<crate::wire::InputEvent>,
    ) -> Result<(), StrandisError> {
        let mut converted = Vec::with_capacity(events.len());
        for event in events {
            converted.push(convert_input_event(event)?);
        }
        if converted.is_empty() {
            return Ok(());
        }
        let handle = live_session(&self.inner)
            .ok_or_else(|| StrandisError::invalid_state("client session is not active"))?;
        let snapshot = lock_client(&self.inner).status.clone();
        if snapshot.phase != ClientPhase::Active {
            return Err(StrandisError::invalid_state("client session is not active"));
        }
        if !snapshot
            .permissions
            .map(|permissions| permissions.control)
            .unwrap_or(false)
        {
            return Ok(());
        }
        handle
            .tx
            .send(ClientCommand::SendInput { events: converted })
            .map_err(|_| StrandisError::invalid_state("client connection has ended"))?;
        Ok(())
    }

    /// Sends a validated `configureStream` request to the host.
    pub async fn client_configure_stream(&self, config: StreamConfig) -> Result<(), StrandisError> {
        if let Err(detail) = config.validate() {
            return Err(StrandisError::invalid(detail));
        }
        let handle = live_session(&self.inner)
            .ok_or_else(|| StrandisError::invalid_state("client session is not active"))?;
        let (reply_tx, reply_rx) = oneshot::channel();
        handle
            .tx
            .send(ClientCommand::ConfigureStream {
                config,
                reply: reply_tx,
            })
            .map_err(|_| StrandisError::invalid_state("client connection has ended"))?;
        match reply_rx.await {
            Ok(result) => result,
            Err(_) => Err(StrandisError::invalid_state("client connection has ended")),
        }
    }

    /// Registers the sink receiving `[sendUnixMicros][JPEG]` messages.
    pub async fn client_subscribe_video(&self, sink: VideoSink) -> Result<(), StrandisError> {
        let mut guard = match self.inner.video_sink.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        *guard = Some(sink);
        Ok(())
    }
}
