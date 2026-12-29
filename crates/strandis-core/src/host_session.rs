//! Active hosted session: reader loop, control commands, adaptation and teardown.
use crate::frames::{FrameReadError, FrameReader};
use crate::history;
use crate::host_input::{spawn_input_worker, InputMessage};
use crate::host_runtime::HostSessionCommand;
use crate::host_server::HostServer;
use crate::host_stream::{degrade_frame, native_size, recover_frame, StreamControl, VideoSlot};
use crate::host_video::{create_video_source, spawn_video_worker};
use crate::host_writer::{queue_server, send_control, send_server, WriterEvent, WriterHandle};
use crate::state::{emit_host_status, lock_host, push_history, Inner};
use crate::types::{HistoryDirection, HistoryResult, StreamConfig, StreamStateName};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use strandis_protocol as protocol;
use strandis_protocol::{
    ClientMessage, ErrorCode, ErrorMessage, FrameKind, Permissions, ServerMessage,
};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio_rustls::server::TlsStream;
enum Outcome {
    Disconnected,
    Error(Option<String>),
}
fn lock_control(control: &Arc<Mutex<StreamControl>>) -> std::sync::MutexGuard<'_, StreamControl> {
    match control.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}
fn set_control_status(inner: &Arc<Inner>, flag: &AtomicBool, control: bool) {
    flag.store(control, Ordering::SeqCst);
    lock_host(inner).control = control;
    emit_host_status(inner);
}
async fn send_state(
    ctl_tx: &mpsc::Sender<Vec<u8>>,
    frame: Option<Vec<u8>>,
    budget: Duration,
) -> bool {
    match frame {
        Some(frame) => send_control(ctl_tx, frame, budget).await,
        None => true,
    }
}
fn queue_error(ctl_tx: &mpsc::Sender<Vec<u8>>, code: ErrorCode, message: &str) {
    let truncated: String = message.chars().take(256).collect();
    let msg = ServerMessage::Error(ErrorMessage {
        code,
        message: Some(truncated),
    });
    let _ = queue_server(ctl_tx, protocol::Phase::PostAuth, &msg);
}
fn fail_with(ctl_tx: &mpsc::Sender<Vec<u8>>, detail: &str) -> Outcome {
    queue_error(ctl_tx, ErrorCode::InternalError, detail);
    Outcome::Error(Some(detail.to_string()))
}
/// Runs one Active session until teardown and updates runtime/history.
pub async fn run_active(
    inner: Arc<Inner>,
    server: Arc<HostServer>,
    conn_id: u64,
    session_id: u32,
    client_name: String,
    stream: TlsStream<TcpStream>,
    mut cmd_rx: mpsc::UnboundedReceiver<HostSessionCommand>,
) {
    let (host_name, port) = {
        let runtime = lock_host(&inner);
        (runtime.host_name.clone(), runtime.port)
    };
    let connected = history::make_entry(
        HistoryDirection::Hosted,
        client_name.clone(),
        host_name.clone(),
        port,
        HistoryResult::Connected,
        None,
    );
    push_history(&inner, connected);
    let timings = inner.config.timings.clone();
    let (mut read_half, write_half) = tokio::io::split(stream);
    let slot = Arc::new(VideoSlot::new());
    let native = native_size(&inner.config);
    let control = Arc::new(Mutex::new(StreamControl::new(
        StreamConfig::default(),
        native.0,
        native.1,
    )));
    let mut writer = WriterHandle::spawn(
        write_half,
        Arc::clone(&slot),
        Arc::clone(&control),
        timings.write_timeout,
        timings.close_timeout,
    );
    let ctl_tx = writer.ctl_tx.clone();
    let source = create_video_source(&inner.config);
    let mut failure: Option<String> = source.as_ref().err().cloned();
    let mut video = match source {
        Ok(source) => {
            let worker = spawn_video_worker(
                Arc::clone(&control),
                Arc::clone(&slot),
                ctl_tx.clone(),
                source,
            );
            if worker.is_none() {
                failure = Some("video worker unavailable".to_string());
            }
            worker
        }
        Err(_) => None,
    };
    let initial_message = {
        let mut guard = lock_control(&control);
        if let Some(reason) = &failure {
            guard.running = false;
            guard.state = StreamStateName::Error;
            guard.reason = Some(reason.chars().take(128).collect());
        }
        guard.to_message()
    };
    let initial_sent = send_server(
        &ctl_tx,
        protocol::Phase::PostAuth,
        &initial_message,
        timings.close_timeout,
    )
    .await;
    if initial_sent {
        if let Some(worker) = video.as_mut() {
            worker.start();
        }
    }
    let control_flag = Arc::new(AtomicBool::new(true));
    let input = spawn_input_worker(
        inner.config.input_sink.clone(),
        inner.config.monitor_rect.clone(),
        Arc::clone(&control_flag),
    );
    let mut stop_rx = server.stop_tx.subscribe();
    let mut frames = FrameReader::new();
    let mut last_rx = tokio::time::Instant::now();
    let mut last_stats_drops: u64 = 0;
    let mut last_permission_error: Option<tokio::time::Instant> = None;
    let mut cmd_closed = false;
    let outcome = loop {
        if !initial_sent {
            break Outcome::Error(Some("stream state send timeout".to_string()));
        }
        if *stop_rx.borrow() {
            break fail_with(&ctl_tx, "host stopping");
        }
        let idle_deadline = last_rx + timings.idle_timeout;
        tokio::select! {
            biased;
            command = cmd_rx.recv(), if !cmd_closed => {
                match command {
                    Some(HostSessionCommand::SetControl { control: enabled, ack }) => {
                        if !enabled {
                            set_control_status(&inner, &control_flag, false);
                        }
                        let (ack_tx, ack_rx) = tokio::sync::oneshot::channel();
                        let queued =
                            input.send(InputMessage::SetControl { control: enabled, ack: ack_tx });
                        if !queued {
                            set_control_status(&inner, &control_flag, false);
                            break fail_with(&ctl_tx, "input queue overflow");
                        }
                        let confirmed = matches!(
                            tokio::time::timeout(Duration::from_secs(1), ack_rx).await,
                            Ok(Ok(()))
                        );
                        if !confirmed {
                            set_control_status(&inner, &control_flag, false);
                            let detail = if enabled {
                                "control update timeout"
                            } else {
                                "control release timeout"
                            };
                            break fail_with(&ctl_tx, detail);
                        }
                        set_control_status(&inner, &control_flag, enabled);
                        let update =
                            ServerMessage::PermissionUpdate(Permissions { control: enabled });
                        let sent = send_server(
                            &ctl_tx,
                            protocol::Phase::PostAuth,
                            &update,
                            timings.close_timeout,
                        )
                        .await;
                        if !sent {
                            break fail_with(&ctl_tx, "permission update send timeout");
                        }
                        let _ = ack.send(());
                    }
                    None => {
                        cmd_closed = true;
                    }
                }
            }
            changed = stop_rx.changed() => {
                if changed.is_err() {
                    break Outcome::Disconnected;
                }
                if *stop_rx.borrow() {
                    break fail_with(&ctl_tx, "host stopping");
                }
            }
            failed = writer.failed_rx.recv() => {
                let detail = match failed {
                    Some(WriterEvent::Failed(detail)) => detail,
                    None => "writer closed".to_string(),
                };
                break Outcome::Error(Some(detail));
            }
            read = tokio::time::timeout_at(
                idle_deadline,
                frames.next_frame(&mut read_half, protocol::Phase::PostAuth),
            ) => {
                match read {
                    Err(_) => break Outcome::Error(Some("idle timeout".to_string())),
                    Ok(Err(FrameReadError::Eof)) => break Outcome::Disconnected,
                    Ok(Err(FrameReadError::Io(_))) => {
                        break Outcome::Error(Some("transport error".to_string()));
                    }
                    Ok(Err(FrameReadError::Protocol(error))) => {
                        queue_error(&ctl_tx, ErrorCode::ProtocolError, &error.to_string());
                        break Outcome::Error(Some(format!("protocol error: {error}")));
                    }
                    Ok(Ok(frame)) => {
                        if frame.kind == FrameKind::VideoChunk {
                            queue_error(&ctl_tx, ErrorCode::ProtocolError, "client video chunk");
                            break Outcome::Error(Some("protocol error: client video chunk".to_string()));
                        }
                        match protocol::parse_client_post_auth(&frame.payload) {
                            Err(error) => {
                                queue_error(&ctl_tx, ErrorCode::ProtocolError, &error.to_string());
                                break Outcome::Error(Some(format!("protocol error: {error}")));
                            }
                            Ok(None) => {
                                last_rx = tokio::time::Instant::now();
                            }
                            Ok(Some(message)) => {
                                last_rx = tokio::time::Instant::now();
                                match message {
                                    ClientMessage::ConfigureStream(request) => {
                                        let config = StreamConfig::from_protocol(request);
                                        if let Err(detail) = config.validate() {
                                            queue_error(&ctl_tx, ErrorCode::ProtocolError, &detail);
                                            break Outcome::Error(Some(detail));
                                        }
                                        let stream_message = {
                                            let mut guard = lock_control(&control);
                                            guard.apply_request(config);
                                            guard.to_message()
                                        };
                                        let sent = send_server(
                                            &ctl_tx,
                                            protocol::Phase::PostAuth,
                                            &stream_message,
                                            timings.close_timeout,
                                        )
                                        .await;
                                        if !sent {
                                            break Outcome::Error(Some(
                                                "stream state send timeout".to_string(),
                                            ));
                                        }
                                    }
                                    ClientMessage::StreamStats(stats) => {
                                        let dropped_now = stats.frames_dropped > last_stats_drops;
                                        last_stats_drops = stats.frames_dropped;
                                        let frame = if dropped_now {
                                            degrade_frame(
                                                &control,
                                                "client reported frame drops",
                                            )
                                        } else {
                                            recover_frame(&control, timings.aimd_recover_after)
                                        };
                                        if !send_state(
                                            &ctl_tx,
                                            frame,
                                            timings.close_timeout,
                                        )
                                        .await
                                        {
                                            break Outcome::Error(Some(
                                                "stream state send timeout".to_string(),
                                            ));
                                        }
                                    }
                                    ClientMessage::Input(events) => {
                                        if control_flag.load(Ordering::SeqCst) {
                                            if !input.send(InputMessage::Events(events)) {
                                                queue_error(
                                                    &ctl_tx,
                                                    ErrorCode::InternalError,
                                                    "input queue overflow",
                                                );
                                                break Outcome::Error(Some(
                                                    "input queue overflow".to_string(),
                                                ));
                                            }
                                        } else {
                                            let now = tokio::time::Instant::now();
                                            let allowed = last_permission_error
                                                .map(|at| now.duration_since(at) >= Duration::from_secs(1))
                                                .unwrap_or(true);
                                            if allowed {
                                                last_permission_error = Some(now);
                                                queue_error(
                                                    &ctl_tx,
                                                    ErrorCode::PermissionDenied,
                                                    "control permission is disabled",
                                                );
                                            }
                                        }
                                    }
                                    ClientMessage::Ping { id, client_time_ms } => {
                                        let pong = ServerMessage::Pong { id, client_time_ms };
                                        let _ = queue_server(&ctl_tx, protocol::Phase::PostAuth, &pong);
                                    }
                                    ClientMessage::Bye => break Outcome::Disconnected,
                                    _ => {}
                                }
                            }
                        }
                    }
                }
            }
        }
    };
    control_flag.store(false, Ordering::SeqCst);
    {
        let mut guard = lock_control(&control);
        guard.running = false;
    }
    let _ = slot.take();
    let close_budget = timings.close_timeout;
    let video_task = video.map(|video| {
        let control_join = Arc::clone(&control);
        tokio::task::spawn_blocking(move || video.stop_and_join(&control_join))
    });
    let input_active = input.active_flag();
    let input_task = tokio::task::spawn_blocking(move || input.shutdown());
    let video_wait = async {
        if let Some(task) = video_task {
            let _ = tokio::time::timeout(close_budget, task).await;
        }
    };
    let input_wait = async {
        if tokio::time::timeout(close_budget, input_task)
            .await
            .is_err()
        {
            input_active.store(false, Ordering::SeqCst);
        }
    };
    tokio::join!(video_wait, input_wait);
    let _ = slot.take();
    // Record terminal history before releasing runtime so cleared sessions show finished history.
    let (result, detail) = match outcome {
        Outcome::Disconnected => (HistoryResult::Disconnected, None),
        Outcome::Error(detail) => (
            HistoryResult::Error,
            detail.map(|text| text.chars().take(200).collect()),
        ),
    };
    let entry = history::make_entry(
        HistoryDirection::Hosted,
        client_name,
        host_name,
        port,
        result,
        detail,
    );
    push_history(&inner, entry);
    {
        let mut runtime = lock_host(&inner);
        if runtime.session_id == Some(session_id) {
            runtime.session_id = None;
            runtime.controller_name = None;
            runtime.control = true;
            runtime.paused = false;
            runtime.pending_approval = None;
            runtime.approval_decision = None;
            runtime.session_tx = None;
        }
    }
    server.to_closing(conn_id);
    server.release(conn_id);
    emit_host_status(&inner);
    // Release ownership before the writer closes the socket so a reconnect sees Idle.
    writer.finish(close_budget).await;
}
