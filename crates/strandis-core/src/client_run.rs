//! Active client connection task: frame loop, timers, teardown and history.

use crate::client_commands::{handle_command, CmdFlow};
use crate::client_common::{encode_post_frame, push_client_history, ClientInfo, Stage};
use crate::client_input::InputState;
use crate::client_target::clear_session;
use crate::client_video::ClientVideo;
use crate::frames::{Frame, FrameReadError, FrameReader};
use crate::platform::Timings;
use crate::state::{publish_client_status, ClientCommand, Inner};
use crate::types::{ClientStatus, HistoryResult};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;
use strandis_protocol as protocol;
use strandis_protocol::{ClientMessage, FrameKind, Phase};
use tokio::io::{AsyncWriteExt, WriteHalf};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::time::Instant;
use tokio_rustls::client::TlsStream as ClientTlsStream;

/// Write half of a connected client TLS stream.
pub(crate) type ClientWriteHalf = WriteHalf<ClientTlsStream<TcpStream>>;

/// Terminal outcome of a client session task.
pub(crate) enum End {
    Disconnect {
        record: bool,
        bye: bool,
        release: bool,
    },
    Failed {
        code: String,
        message: String,
        retry_after_ms: Option<u32>,
        history: HistoryResult,
        detail: Option<String>,
    },
}

/// Mutable state of one client connection task.
pub(crate) struct Session {
    pub(crate) inner: Arc<Inner>,
    pub(crate) info: ClientInfo,
    pub(crate) generation: u64,
    pub(crate) stage: Stage,
    pub(crate) auth_sent: bool,
    pub(crate) authenticated: bool,
    pub(crate) control: bool,
    pub(crate) stream_running: bool,
    pub(crate) status: ClientStatus,
    pub(crate) video: Option<ClientVideo>,
    pub(crate) input: InputState,
    pub(crate) last_rx: Instant,
    pub(crate) last_ping_at: Option<Instant>,
    pub(crate) pending_ping: Option<(u32, Instant)>,
    pub(crate) rtt_ms: u32,
    pub(crate) last_stats_at: Instant,
}

impl Session {
    /// Publishes a complete status snapshot and keeps the local copy in sync.
    pub(crate) fn set_status(&mut self, status: ClientStatus) {
        self.status = publish_client_status(&self.inner, status);
    }

    /// Applies a mutation to the current status snapshot and publishes it.
    pub(crate) fn update_status(&mut self, mutate: impl FnOnce(&mut ClientStatus)) {
        let mut status = self.status.clone();
        mutate(&mut status);
        self.status = publish_client_status(&self.inner, status);
    }

    fn on_frame(&mut self, result: Result<Frame, FrameReadError>) -> Option<End> {
        let frame = match result {
            Ok(frame) => frame,
            Err(FrameReadError::Eof) => {
                return Some(failed_end(
                    "connectionReset",
                    "connection closed by host",
                    HistoryResult::Error,
                ));
            }
            Err(FrameReadError::Io(error)) => {
                let text = error.to_string();
                let code = match error.kind() {
                    std::io::ErrorKind::ConnectionReset => "connectionReset",
                    std::io::ErrorKind::TimedOut => "timeout",
                    _ => "networkError",
                };
                return Some(failed_end(
                    code,
                    format!("connection error: {text}"),
                    HistoryResult::Error,
                ));
            }
            Err(FrameReadError::Protocol(error)) => return Some(protocol_error(error.to_string())),
        };
        if !self.authenticated {
            if frame.kind != FrameKind::Json {
                return Some(protocol_error("invalid pre-auth frame kind"));
            }
            let message = match protocol::parse_server_pre_auth(&frame.payload) {
                Ok(message) => message,
                Err(error) => return Some(protocol_error(error.to_string())),
            };
            return self.on_pre_auth(message);
        }
        match frame.kind {
            FrameKind::VideoChunk => {
                if self.stage != Stage::Active {
                    return Some(protocol_error("video outside active session"));
                }
                if !self.stream_running {
                    return Some(protocol_error("video while stream is not running"));
                }
                let result = match self.video.as_mut() {
                    Some(video) => video.on_chunk(&frame.payload),
                    None => Err(crate::error::StrandisError::new(
                        "protocolError",
                        "video pipeline is unavailable",
                    )),
                };
                if let Err(error) = result {
                    return Some(failed_end(
                        "protocolError",
                        error.message,
                        HistoryResult::Error,
                    ));
                }
                self.last_rx = Instant::now();
                None
            }
            FrameKind::Json => match protocol::parse_server_post_auth(&frame.payload) {
                Err(error) => Some(protocol_error(error.to_string())),
                Ok(None) => {
                    self.last_rx = Instant::now();
                    None
                }
                Ok(Some(message)) => {
                    self.last_rx = Instant::now();
                    self.on_post_auth(message)
                }
            },
        }
    }

    pub(crate) async fn on_tick(
        &mut self,
        writer: &mut ClientWriteHalf,
        timings: &Timings,
    ) -> Option<End> {
        if !self.authenticated {
            return None;
        }
        let now = Instant::now();
        if let Some(deadline) = self.input.next_move_deadline(timings.pointer_move_interval) {
            if now >= deadline {
                for frame in self.input.flush_due(now) {
                    if let Err(error) = write_bytes(writer, &frame, timings.write_timeout).await {
                        return Some(write_end(&error));
                    }
                }
            }
        }
        if now.duration_since(self.last_rx) > timings.idle_timeout {
            return Some(failed_end(
                "timeout",
                "connection idle timeout",
                HistoryResult::Error,
            ));
        }
        let ping_due = match self.last_ping_at {
            None => true,
            Some(at) => now.duration_since(at) >= timings.ping_interval,
        };
        if ping_due {
            let id = self.inner.next_client_ping.fetch_add(1, Ordering::SeqCst) as u32;
            let message = ClientMessage::Ping {
                id,
                client_time_ms: crate::util::unix_ms_now(),
            };
            let frame = match encode_post_frame(&message) {
                Ok(frame) => frame,
                Err(error) => {
                    return Some(failed_end(
                        "internalError",
                        error.message,
                        HistoryResult::Error,
                    ));
                }
            };
            match write_bytes(writer, &frame, timings.write_timeout).await {
                Ok(()) => {
                    self.last_ping_at = Some(now);
                    self.pending_ping = Some((id, now));
                }
                Err(error) => return Some(write_end(&error)),
            }
        }
        if now.duration_since(self.last_stats_at) >= timings.stats_interval {
            let snapshot = self
                .video
                .as_ref()
                .map(|video| video.stats_snapshot())
                .unwrap_or_default();
            let message = ClientMessage::StreamStats(protocol::StreamStats {
                frames_received: snapshot.frames_received,
                frames_dropped: snapshot.frames_dropped,
                bytes_received: snapshot.bytes_received,
                decode_ms_avg: snapshot.decode_ms_avg,
                rtt_ms: self.rtt_ms,
            });
            if let Ok(frame) = encode_post_frame(&message) {
                if let Err(error) = write_bytes(writer, &frame, timings.write_timeout).await {
                    return Some(write_end(&error));
                }
            }
            self.last_stats_at = now;
        }
        None
    }

    /// Tears down the connection, publishes the terminal status and history.
    pub(crate) async fn finish(&mut self, writer: &mut ClientWriteHalf, end: End) -> ClientStatus {
        let timings = self.inner.config.timings.clone();
        if self.authenticated {
            if let End::Disconnect { release, bye, .. } = &end {
                if *release {
                    for frame in self.input.release_all() {
                        let _ =
                            crate::frames::write_frame(writer, &frame, timings.close_timeout).await;
                    }
                }
                if *bye {
                    if let Ok(frame) = encode_post_frame(&ClientMessage::Bye) {
                        let _ =
                            crate::frames::write_frame(writer, &frame, timings.close_timeout).await;
                    }
                }
            }
        }
        if let Some(mut video) = self.video.take() {
            video.finish();
        }
        let _ = tokio::time::timeout(timings.close_timeout, writer.shutdown()).await;
        clear_session(&self.inner, self.generation);
        let status = match end {
            End::Disconnect { record, .. } => {
                if record {
                    push_client_history(&self.inner, &self.info, HistoryResult::Disconnected, None);
                }
                ClientStatus::default()
            }
            End::Failed {
                code,
                message,
                retry_after_ms,
                history,
                detail,
            } => {
                push_client_history(&self.inner, &self.info, history, detail.as_deref());
                self.info.error_status(&code, &message, retry_after_ms)
            }
        };
        self.status = publish_client_status(&self.inner, status.clone());
        status
    }
}

/// Initial session identity, stage and published status snapshot.
pub(crate) struct SessionStart {
    pub info: ClientInfo,
    pub generation: u64,
    pub stage: Stage,
    pub auth_sent: bool,
    pub status: ClientStatus,
}

/// Runs the connection task until terminal teardown.
pub(crate) async fn run_session(
    inner: Arc<Inner>,
    start: SessionStart,
    stream: ClientTlsStream<TcpStream>,
    mut rx: mpsc::UnboundedReceiver<ClientCommand>,
) {
    let SessionStart {
        info,
        generation,
        stage,
        auth_sent,
        status,
    } = start;
    let timings = inner.config.timings.clone();
    let (mut reader, mut writer) = tokio::io::split(stream);
    let mut frames = FrameReader::new();
    let tick_period = timings
        .loop_tick
        .min(timings.pointer_move_interval)
        .max(Duration::from_millis(1));
    let mut tick = tokio::time::interval(tick_period);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    tick.tick().await;
    let mut session = Session {
        inner,
        info,
        generation,
        stage,
        auth_sent,
        authenticated: false,
        control: false,
        stream_running: false,
        status,
        video: None,
        input: InputState::new(),
        last_rx: Instant::now(),
        last_ping_at: None,
        pending_ping: None,
        rtt_ms: 0,
        last_stats_at: Instant::now(),
    };
    loop {
        let phase = if session.authenticated {
            Phase::PostAuth
        } else {
            Phase::PreAuth
        };
        tokio::select! {
            command = rx.recv() => {
                let Some(command) = command else {
                    let end = End::Disconnect { record: false, bye: false, release: false };
                    session.finish(&mut writer, end).await;
                    return;
                };
                let flow =
                    handle_command(&mut session, &mut writer, &mut reader, command, &timings).await;
                if flow == CmdFlow::Ended {
                    return;
                }
            }
            frame = frames.next_frame(&mut reader, phase) => {
                if let Some(end) = session.on_frame(frame) {
                    session.finish(&mut writer, end).await;
                    return;
                }
            }
            _ = tick.tick() => {
                if let Some(end) = session.on_tick(&mut writer, &timings).await {
                    session.finish(&mut writer, end).await;
                    return;
                }
            }
        }
    }
}

/// Writes one complete frame with the write timeout.
pub(crate) async fn write_bytes(
    writer: &mut ClientWriteHalf,
    bytes: &[u8],
    timeout: Duration,
) -> Result<(), crate::error::StrandisError> {
    crate::frames::write_frame(writer, bytes, timeout)
        .await
        .map_err(crate::client_common::write_failure)
}

/// Maps a frame write failure to a terminal session outcome.
pub(crate) fn write_end(error: &crate::error::StrandisError) -> End {
    End::Failed {
        code: error.code.clone(),
        message: error.message.clone(),
        retry_after_ms: None,
        history: HistoryResult::Error,
        detail: Some(error.message.clone()),
    }
}

pub(crate) fn protocol_error(detail: impl Into<String>) -> End {
    failed_end("protocolError", detail, HistoryResult::Error)
}

pub(crate) fn failed_end(code: &str, message: impl Into<String>, history: HistoryResult) -> End {
    let message: String = message.into().chars().take(200).collect();
    End::Failed {
        code: code.to_string(),
        message: message.clone(),
        retry_after_ms: None,
        history,
        detail: Some(message),
    }
}
