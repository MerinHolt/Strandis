//! Client TCP/TLS connection setup and `hello` negotiation.

use crate::client_target::ClientTarget;
use crate::frames::{read_frame, FrameReadError};
use crate::platform::Timings;
use crate::tls::{self, HandshakeError};
use crate::types::{HistoryResult, HostAuthMode};
use std::io;
use std::time::Duration;
use strandis_protocol as protocol;
use strandis_protocol::{FrameKind, Phase, ProtocolError, ServerMessage};
use tokio::net::TcpStream;
use tokio::time::timeout;
use tokio_rustls::client::TlsStream as ClientTlsStream;

/// One pre-session connection failure with its user-facing error code.
pub(crate) struct ConnectFailure {
    pub code: &'static str,
    pub message: String,
    pub history: HistoryResult,
    pub retry_after_ms: Option<u32>,
}

/// Completed transport setup: TLS stream, verified pin and host auth mode.
pub(crate) struct Established {
    pub stream: ClientTlsStream<TcpStream>,
    pub pin: [u8; 32],
    pub auth_mode: HostAuthMode,
}

fn clip(text: &str) -> String {
    text.chars().take(200).collect()
}

fn failure(
    code: &'static str,
    message: impl Into<String>,
    history: HistoryResult,
) -> ConnectFailure {
    ConnectFailure {
        code,
        message: clip(&message.into()),
        history,
        retry_after_ms: None,
    }
}

fn map_io_error(error: &io::Error) -> ConnectFailure {
    if let Some(raw) = error.raw_os_error() {
        match raw {
            10061 | 111 => {
                return failure(
                    "connectionRefused",
                    "connection refused",
                    HistoryResult::Error,
                );
            }
            10060 | 110 => {
                return failure("timeout", "connection timed out", HistoryResult::Error);
            }
            11001 | 11002 => {
                return failure(
                    "dnsError",
                    "host name could not be resolved",
                    HistoryResult::Error,
                );
            }
            _ => {}
        }
    }
    match error.kind() {
        io::ErrorKind::ConnectionRefused => failure(
            "connectionRefused",
            "connection refused",
            HistoryResult::Error,
        ),
        io::ErrorKind::TimedOut => failure("timeout", "connection timed out", HistoryResult::Error),
        io::ErrorKind::ConnectionReset => failure(
            "connectionReset",
            "connection was reset",
            HistoryResult::Error,
        ),
        _ => {
            let text = error.to_string();
            let lower = text.to_ascii_lowercase();
            if lower.contains("lookup") || lower.contains("resolve") || lower.contains("such host")
            {
                failure(
                    "dnsError",
                    "host name could not be resolved",
                    HistoryResult::Error,
                )
            } else {
                failure(
                    "networkError",
                    format!("connection failed: {text}"),
                    HistoryResult::Error,
                )
            }
        }
    }
}

async fn connect_tcp(
    target: &ClientTarget,
    timeout_duration: Duration,
) -> Result<TcpStream, ConnectFailure> {
    let connect = TcpStream::connect((target.host.as_str(), target.port));
    match timeout(timeout_duration, connect).await {
        Err(_) => Err(failure(
            "timeout",
            "connection timed out",
            HistoryResult::Error,
        )),
        Ok(Err(error)) => Err(map_io_error(&error)),
        Ok(Ok(stream)) => {
            let _ = stream.set_nodelay(true);
            Ok(stream)
        }
    }
}

async fn read_hello(
    stream: &mut ClientTlsStream<TcpStream>,
    timeout_duration: Duration,
) -> Result<protocol::Hello, ConnectFailure> {
    let read = timeout(timeout_duration, read_frame(stream, Phase::PreAuth)).await;
    let frame = match read {
        Err(_) => {
            return Err(failure(
                "timeout",
                "host did not send hello in time",
                HistoryResult::Error,
            ));
        }
        Ok(Err(FrameReadError::Eof)) => {
            return Err(failure(
                "connectionReset",
                "connection closed before hello",
                HistoryResult::Error,
            ));
        }
        Ok(Err(FrameReadError::Io(error))) => return Err(map_io_error(&error)),
        Ok(Err(FrameReadError::Protocol(error))) => {
            return Err(failure(
                "protocolError",
                error.to_string(),
                HistoryResult::Error,
            ));
        }
        Ok(Ok(frame)) => frame,
    };
    if frame.kind != FrameKind::Json {
        return Err(failure(
            "protocolError",
            "invalid pre-auth frame kind",
            HistoryResult::Error,
        ));
    }
    match protocol::parse_server_pre_auth(&frame.payload) {
        Ok(ServerMessage::Hello(hello)) => {
            if hello.protocol_version != protocol::PROTOCOL_VERSION {
                return Err(failure(
                    "unsupportedVersion",
                    "unsupported protocol version",
                    HistoryResult::AuthFailed,
                ));
            }
            Ok(hello)
        }
        Ok(_) => Err(failure(
            "protocolError",
            "unexpected pre-auth message before hello",
            HistoryResult::Error,
        )),
        Err(ProtocolError::UnsupportedVersion(_)) => Err(failure(
            "unsupportedVersion",
            "unsupported protocol version",
            HistoryResult::AuthFailed,
        )),
        Err(error) => Err(failure(
            "protocolError",
            error.to_string(),
            HistoryResult::Error,
        )),
    }
}

/// Connects TCP, completes pinned or capture TLS and validates `hello`.
pub(crate) async fn establish(
    target: &ClientTarget,
    timings: &Timings,
) -> Result<Established, ConnectFailure> {
    let tcp = connect_tcp(target, timings.connect_timeout).await?;
    let handshake = async {
        match target.known_pin {
            Some(pin) => tls::handshake_pinned(tcp, &target.host, pin)
                .await
                .map(|stream| (stream, pin)),
            None => tls::handshake_capture(tcp, &target.host).await,
        }
    };
    let (mut stream, pin) = match timeout(timings.tls_handshake, handshake).await {
        Err(_) => {
            return Err(failure(
                "timeout",
                "TLS handshake timed out",
                HistoryResult::Error,
            ));
        }
        Ok(Err(HandshakeError::PinMismatch)) => {
            return Err(failure(
                "pinMismatch",
                "certificate fingerprint does not match the saved pin",
                HistoryResult::Error,
            ));
        }
        Ok(Err(HandshakeError::InvalidServerName(detail))) => {
            return Err(failure(
                "tlsError",
                format!("invalid server name: {detail}"),
                HistoryResult::Error,
            ));
        }
        Ok(Err(HandshakeError::Tls(detail))) => {
            return Err(failure(
                "tlsError",
                format!("TLS handshake failed: {detail}"),
                HistoryResult::Error,
            ));
        }
        Ok(Ok(value)) => value,
    };
    let hello = read_hello(&mut stream, timings.auth_deadline).await?;
    Ok(Established {
        stream,
        pin,
        auth_mode: HostAuthMode::from_protocol(hello.auth_mode),
    })
}
