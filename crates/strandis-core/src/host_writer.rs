//! Priority writer task for the active host session (control > video).

use crate::frames::write_frame;
use crate::host_stream::{StreamControl, VideoFrame, VideoSlot};
use crate::types::StreamStateName;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use strandis_protocol as protocol;
use tokio::io::AsyncWrite;
use tokio::sync::mpsc::error::TrySendError;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

const CONTROL_QUEUE_CAPACITY: usize = 64;

pub enum WriterEvent {
    Failed(String),
}

pub struct WriterHandle {
    pub ctl_tx: mpsc::Sender<Vec<u8>>,
    pub failed_rx: mpsc::UnboundedReceiver<WriterEvent>,
    shutdown_tx: watch::Sender<bool>,
    join: Option<JoinHandle<()>>,
}

impl WriterHandle {
    pub fn spawn<W>(
        mut writer: W,
        slot: Arc<VideoSlot>,
        control: Arc<Mutex<StreamControl>>,
        write_timeout: Duration,
        close_timeout: Duration,
    ) -> Self
    where
        W: AsyncWrite + Unpin + Send + 'static,
    {
        let (ctl_tx, mut ctl_rx) = mpsc::channel::<Vec<u8>>(CONTROL_QUEUE_CAPACITY);
        let (failed_tx, failed_rx) = mpsc::unbounded_channel::<WriterEvent>();
        let (shutdown_tx, mut shutdown_rx) = watch::channel(false);
        let join = tokio::spawn(async move {
            loop {
                tokio::select! {
                    biased;
                    changed = shutdown_rx.changed() => {
                        if changed.is_err() || *shutdown_rx.borrow() {
                            let close_budget = close_timeout / 2;
                            drain_control(&mut writer, &mut ctl_rx, close_budget).await;
                            let _ = tokio::time::timeout(close_budget, shutdown_writer(&mut writer)).await;
                            break;
                        }
                    }
                    Some(frame) = ctl_rx.recv() => {
                        if let Err(error) = write_frame(&mut writer, &frame, write_timeout).await {
                            let _ = failed_tx.send(WriterEvent::Failed(describe(error)));
                            break;
                        }
                    }
                    _ = slot.notify.notified() => {
                        if stream_running(&control) {
                            if let Some(video) = slot.take() {
                                if let Err(error) =
                                    write_video(&mut writer, &video, write_timeout, &control).await
                                {
                                    let _ = failed_tx.send(WriterEvent::Failed(describe(error)));
                                    break;
                                }
                            }
                        } else {
                            let _ = slot.take();
                        }
                    }
                }
            }
        });
        Self {
            ctl_tx,
            failed_rx,
            shutdown_tx,
            join: Some(join),
        }
    }

    /// Signals shutdown, drains pending control frames best-effort and closes TLS.
    pub async fn finish(mut self, budget: Duration) {
        let _ = self.shutdown_tx.send(true);
        if let Some(mut join) = self.join.take() {
            if tokio::time::timeout(budget, &mut join).await.is_err() {
                join.abort();
            }
        }
    }
}

fn stream_running(control: &Arc<Mutex<StreamControl>>) -> bool {
    let guard = match control.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    guard.running && guard.state == StreamStateName::Running
}

fn describe(error: crate::frames::FrameWriteError) -> String {
    match error {
        crate::frames::FrameWriteError::Timeout => "write timeout".to_string(),
        crate::frames::FrameWriteError::Io(detail) => format!("write failed: {detail}"),
    }
}

async fn shutdown_writer<W: AsyncWrite + Unpin>(writer: &mut W) -> std::io::Result<()> {
    use tokio::io::AsyncWriteExt;
    writer.shutdown().await
}

async fn drain_control<W: AsyncWrite + Unpin>(
    writer: &mut W,
    ctl_rx: &mut mpsc::Receiver<Vec<u8>>,
    budget: Duration,
) {
    let deadline = tokio::time::Instant::now() + budget;
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            break;
        }
        let Ok(frame) = ctl_rx.try_recv() else {
            break;
        };
        if write_frame(writer, &frame, remaining).await.is_err() {
            break;
        }
    }
}

async fn write_video<W: AsyncWrite + Unpin>(
    writer: &mut W,
    video: &VideoFrame,
    timeout: Duration,
    control: &Arc<Mutex<StreamControl>>,
) -> Result<(), crate::frames::FrameWriteError> {
    let chunks = protocol::chunk_video_frame(video.frame_id, &video.jpeg)
        .map_err(|error| crate::frames::FrameWriteError::Io(error.to_string()))?;
    for chunk in chunks {
        if !stream_running(control) {
            break;
        }
        let frame = protocol::encode_video_chunk_frame(&chunk)
            .map_err(|error| crate::frames::FrameWriteError::Io(error.to_string()))?;
        write_frame(writer, &frame, timeout).await?;
    }
    Ok(())
}

/// Queues a JSON control frame, dropping it when the bounded queue is full.
pub fn queue_server(
    ctl_tx: &mpsc::Sender<Vec<u8>>,
    phase: protocol::Phase,
    message: &protocol::ServerMessage,
) -> bool {
    match crate::frames::encode_server_frame(phase, message) {
        Ok(frame) => ctl_tx.try_send(frame).is_ok(),
        Err(_) => false,
    }
}

/// Enqueues a mandatory control frame, waiting at most `budget` for capacity.
pub async fn send_control(
    ctl_tx: &mpsc::Sender<Vec<u8>>,
    frame: Vec<u8>,
    budget: Duration,
) -> bool {
    matches!(
        tokio::time::timeout(budget, ctl_tx.send(frame)).await,
        Ok(Ok(()))
    )
}

/// Encodes and enqueues a mandatory JSON control frame within `budget`.
pub async fn send_server(
    ctl_tx: &mpsc::Sender<Vec<u8>>,
    phase: protocol::Phase,
    message: &protocol::ServerMessage,
    budget: Duration,
) -> bool {
    match crate::frames::encode_server_frame(phase, message) {
        Ok(frame) => send_control(ctl_tx, frame, budget).await,
        Err(_) => false,
    }
}

/// Queues a critical control frame from a blocking worker, waiting for capacity.
pub fn queue_blocking(ctl_tx: &mpsc::Sender<Vec<u8>>, frame: Vec<u8>) {
    match ctl_tx.try_send(frame) {
        Ok(()) => {}
        Err(TrySendError::Full(frame)) => {
            let _ = ctl_tx.blocking_send(frame);
        }
        Err(TrySendError::Closed(_)) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::StreamConfig;
    use tokio::io::AsyncReadExt;

    #[test]
    fn bounded_control_queue_reports_full() {
        let (tx, _rx) = mpsc::channel(1);
        let pong = protocol::ServerMessage::Pong {
            id: 1,
            client_time_ms: 2,
        };
        assert!(queue_server(&tx, protocol::Phase::PostAuth, &pong));
        assert!(!queue_server(&tx, protocol::Phase::PostAuth, &pong));
    }

    #[tokio::test]
    async fn mandatory_send_waits_then_times_out_when_full() {
        let (tx, mut rx) = mpsc::channel(1);
        assert!(send_control(&tx, vec![1], Duration::from_millis(50)).await);
        assert!(!send_control(&tx, vec![2], Duration::from_millis(20)).await);
        assert_eq!(rx.recv().await, Some(vec![1]));
        let sender = tokio::spawn({
            let tx = tx.clone();
            async move { send_control(&tx, vec![3], Duration::from_millis(200)).await }
        });
        tokio::time::sleep(Duration::from_millis(10)).await;
        assert_eq!(rx.recv().await, Some(vec![3]));
        assert!(sender.await.expect("join"));
    }

    #[tokio::test]
    async fn errored_stream_skips_stale_slot_frame() {
        let (mut peer, write_half) = tokio::io::duplex(8192);
        let slot = Arc::new(VideoSlot::new());
        let control = Arc::new(Mutex::new(StreamControl::new(
            StreamConfig::default(),
            1920,
            1080,
        )));
        {
            let mut guard = control.lock().expect("control lock");
            guard.running = false;
            guard.state = StreamStateName::Error;
        }
        let writer = WriterHandle::spawn(
            write_half,
            Arc::clone(&slot),
            Arc::clone(&control),
            Duration::from_secs(1),
            Duration::from_millis(200),
        );
        slot.set(VideoFrame {
            frame_id: 1,
            jpeg: vec![0xFF, 0xD8, 0xFF, 0xD9],
        });
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(slot.take().is_none(), "stale slot frame must be cleared");
        let mut buf = [0u8; 1];
        let read = tokio::time::timeout(Duration::from_millis(50), peer.read(&mut buf)).await;
        assert!(read.is_err(), "video chunk emitted while stream errored");
        writer.finish(Duration::from_millis(200)).await;
    }
}
