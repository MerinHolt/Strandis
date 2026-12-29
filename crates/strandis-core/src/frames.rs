//! Async frame reading/writing with header validation and write timeouts.

use std::io;
use std::time::Duration;
use strandis_protocol as protocol;
use strandis_protocol::{validate_frame_header, FrameKind, Phase, ProtocolError};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// One complete wire frame after header validation.
#[derive(Debug, Clone)]
pub struct Frame {
    pub kind: FrameKind,
    pub payload: Vec<u8>,
}

/// Failure while reading one complete frame.
#[derive(Debug)]
pub enum FrameReadError {
    Eof,
    Io(io::Error),
    Protocol(ProtocolError),
}

/// Failure while writing one complete frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrameWriteError {
    Timeout,
    Io(String),
}

/// Persistent, cancel-safe frame decoder.
///
/// Partial header and body progress is kept across cancelled `next_frame`
/// calls so polling it inside `tokio::select!` never corrupts framing.
pub struct FrameReader {
    header: [u8; 5],
    header_pos: usize,
    parsed: Option<(FrameKind, usize)>,
    body: Vec<u8>,
    body_pos: usize,
}

impl FrameReader {
    pub fn new() -> Self {
        Self {
            header: [0u8; 5],
            header_pos: 0,
            parsed: None,
            body: Vec::new(),
            body_pos: 0,
        }
    }

    /// Reads one complete frame, resuming partial progress after cancellation.
    pub async fn next_frame<R: AsyncRead + Unpin>(
        &mut self,
        reader: &mut R,
        phase: Phase,
    ) -> Result<Frame, FrameReadError> {
        if self.parsed.is_none() {
            read_progress(reader, &mut self.header, &mut self.header_pos).await?;
            let length = u32::from_be_bytes([
                self.header[1],
                self.header[2],
                self.header[3],
                self.header[4],
            ]);
            let kind = match validate_frame_header(self.header[0], length, phase) {
                Ok(kind) => kind,
                Err(error) => {
                    self.reset();
                    return Err(FrameReadError::Protocol(error));
                }
            };
            self.body = vec![0u8; length as usize];
            self.body_pos = 0;
            self.parsed = Some((kind, length as usize));
        }
        read_progress(reader, &mut self.body, &mut self.body_pos).await?;
        let (kind, _) = match self.parsed {
            Some(value) => value,
            None => return Err(FrameReadError::Protocol(ProtocolError::InvalidFrameHeader)),
        };
        let payload = std::mem::take(&mut self.body);
        self.reset();
        Ok(Frame { kind, payload })
    }

    fn reset(&mut self) {
        self.header_pos = 0;
        self.parsed = None;
        self.body.clear();
        self.body_pos = 0;
    }
}

impl Default for FrameReader {
    fn default() -> Self {
        Self::new()
    }
}

async fn read_progress<R: AsyncRead + Unpin>(
    reader: &mut R,
    buffer: &mut [u8],
    position: &mut usize,
) -> Result<(), FrameReadError> {
    while *position < buffer.len() {
        match reader.read(&mut buffer[*position..]).await {
            Ok(0) => return Err(FrameReadError::Eof),
            Ok(count) => *position += count,
            Err(error) if error.kind() == io::ErrorKind::UnexpectedEof => {
                return Err(FrameReadError::Eof)
            }
            Err(error) => return Err(FrameReadError::Io(error)),
        }
    }
    Ok(())
}

/// Reads one complete frame with a fresh decoder.
pub async fn read_frame<R: AsyncRead + Unpin>(
    reader: &mut R,
    phase: Phase,
) -> Result<Frame, FrameReadError> {
    FrameReader::new().next_frame(reader, phase).await
}

/// Writes one complete frame with an overall `write_all` + `flush` timeout.
pub async fn write_frame<W: AsyncWrite + Unpin>(
    writer: &mut W,
    bytes: &[u8],
    timeout: Duration,
) -> Result<(), FrameWriteError> {
    let result = tokio::time::timeout(timeout, async {
        writer.write_all(bytes).await?;
        writer.flush().await
    })
    .await;
    match result {
        Ok(Ok(())) => Ok(()),
        Ok(Err(error)) => Err(FrameWriteError::Io(error.to_string())),
        Err(_) => Err(FrameWriteError::Timeout),
    }
}

/// Encodes a server message as a JSON frame for the given phase.
pub fn encode_server_frame(
    phase: Phase,
    message: &protocol::ServerMessage,
) -> Result<Vec<u8>, ProtocolError> {
    let payload = protocol::encode_server_message(message)?;
    protocol::encode_json_frame(phase, &payload)
}

/// Encodes a client message as a JSON frame.
pub fn encode_client_frame(message: &protocol::ClientMessage) -> Result<Vec<u8>, ProtocolError> {
    let payload = protocol::encode_client_message(message)?;
    protocol::encode_json_frame(Phase::PostAuth, &payload)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncWriteExt;
    use tokio::time::{interval, Duration};

    #[tokio::test]
    async fn persistent_reader_survives_select_cancellation() {
        let payload = vec![b'k'; 64];
        let frame = strandis_protocol::encode_json_frame(Phase::PreAuth, &payload).expect("frame");
        let (mut writer, mut reader) = tokio::io::duplex(16);
        let producer = tokio::spawn(async move {
            for chunk in frame.chunks(5) {
                writer.write_all(chunk).await.expect("write chunk");
                writer.flush().await.expect("flush chunk");
                tokio::time::sleep(Duration::from_millis(8)).await;
            }
        });
        let (commands_tx, mut commands_rx) = tokio::sync::mpsc::unbounded_channel::<()>();
        for _ in 0..8 {
            let _ = commands_tx.send(());
        }
        let mut decoder = FrameReader::new();
        let mut tick = interval(Duration::from_millis(2));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        tick.tick().await;
        let mut cancellations = 0usize;
        let result = loop {
            tokio::select! {
                frame = decoder.next_frame(&mut reader, Phase::PreAuth) => break frame,
                _ = tick.tick() => {
                    cancellations += 1;
                }
                Some(()) = commands_rx.recv() => {
                    cancellations += 1;
                }
            }
        };
        producer.await.expect("producer");
        let frame = result.expect("complete frame after cancellations");
        assert_eq!(frame.kind, FrameKind::Json);
        assert_eq!(frame.payload, payload);
        assert!(cancellations > 0);
    }
}
