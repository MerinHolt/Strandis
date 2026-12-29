//! Real loopback TLS handshake proofs for the Strandis pinning design.

mod common;

use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use common::{forged_certified_key, generate_identity, StaticCertResolver, TestIdentity};
use rustls::{ProtocolVersion, ServerConfig, SupportedProtocolVersion};
use strandis_tls_spike::config::{
    connect_pinned, ring_provider, server_config, server_config_with_resolver, TlsError,
    ALLOWED_VERSIONS, ALPN_PROTOCOL, TLS12_ONLY, TLS13_ONLY,
};
use strandis_tls_spike::pinning::{fingerprint_hex, parse_pin, Pin};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;
use tokio::time::timeout;
use tokio_rustls::server::TlsStream as ServerTlsStream;
use tokio_rustls::TlsAcceptor;

const TIMEOUT: Duration = Duration::from_secs(10);
const SERVER_NAME: &str = "strandis.invalid";

#[derive(Debug)]
struct ServerOutcome {
    handshake_ok: bool,
    version: Option<ProtocolVersion>,
    alpn: Option<Vec<u8>>,
    received: Vec<u8>,
    error: Option<String>,
}

async fn run_echo_server(acceptor: TlsAcceptor, listener: TcpListener) -> ServerOutcome {
    let accepted = match listener.accept().await {
        Ok((tcp, _peer)) => acceptor.accept(tcp).await,
        Err(error) => {
            return ServerOutcome {
                handshake_ok: false,
                version: None,
                alpn: None,
                received: Vec::new(),
                error: Some(error.to_string()),
            };
        }
    };
    let mut stream: ServerTlsStream<TcpStream> = match accepted {
        Ok(stream) => stream,
        Err(error) => {
            return ServerOutcome {
                handshake_ok: false,
                version: None,
                alpn: None,
                received: Vec::new(),
                error: Some(error.to_string()),
            };
        }
    };
    let (_, connection) = stream.get_ref();
    let version = connection.protocol_version();
    let alpn = connection.alpn_protocol().map(|value| value.to_vec());
    let mut buffer = [0u8; 256];
    let received = match stream.read(&mut buffer).await {
        Ok(count) => buffer[..count].to_vec(),
        Err(_) => Vec::new(),
    };
    if !received.is_empty() {
        let _ = stream.write_all(&received).await;
        let _ = stream.flush().await;
        let _ = stream.shutdown().await;
    }
    ServerOutcome {
        handshake_ok: true,
        version,
        alpn,
        received,
        error: None,
    }
}

async fn spawn_echo_server(config: ServerConfig) -> (SocketAddr, JoinHandle<ServerOutcome>) {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .expect("bind loopback listener");
    let addr = listener.local_addr().expect("listener address");
    let acceptor = TlsAcceptor::from(Arc::new(config));
    (addr, tokio::spawn(run_echo_server(acceptor, listener)))
}

fn genuine_server_config(identity: &TestIdentity) -> ServerConfig {
    server_config(identity.cert_der.clone(), identity.key_pkcs8_der.clone())
        .expect("build genuine server config")
}

fn forged_server_config(identity: &TestIdentity) -> ServerConfig {
    let resolver = Arc::new(StaticCertResolver::new(forged_certified_key(identity)));
    server_config_with_resolver(resolver).expect("build forged server config")
}

async fn handshake_only(
    config: ServerConfig,
    pin: Pin,
    versions: &'static [&'static SupportedProtocolVersion],
    alpn: &'static [&'static [u8]],
) -> (Result<(), TlsError>, ServerOutcome) {
    let (addr, server) = spawn_echo_server(config).await;
    let (client_result, outcome) = timeout(TIMEOUT, async move {
        let result = connect_pinned(addr, SERVER_NAME, pin, versions, alpn)
            .await
            .map(|stream| {
                drop(stream);
            });
        let outcome = server.await.expect("server task");
        (result, outcome)
    })
    .await
    .expect("negative handshake timed out");
    (client_result, outcome)
}

async fn round_trip(
    config: ServerConfig,
    pin: Pin,
    versions: &'static [&'static SupportedProtocolVersion],
    expected_version: ProtocolVersion,
) {
    let (addr, server) = spawn_echo_server(config).await;
    let payload = b"hello strandis";
    let outcome = timeout(TIMEOUT, async move {
        let mut stream = connect_pinned(addr, SERVER_NAME, pin, versions, &[ALPN_PROTOCOL])
            .await
            .expect("pinned handshake");
        {
            let (_, connection) = stream.get_ref();
            assert_eq!(connection.protocol_version(), Some(expected_version));
            assert_eq!(connection.alpn_protocol(), Some(ALPN_PROTOCOL));
        }
        stream.write_all(payload).await.expect("write payload");
        stream.flush().await.expect("flush payload");
        let mut echoed = vec![0u8; payload.len()];
        stream.read_exact(&mut echoed).await.expect("read echo");
        assert_eq!(echoed.as_slice(), payload.as_slice());
        let _ = stream.shutdown().await;
        server.await.expect("server task")
    })
    .await
    .expect("round-trip timed out");

    assert!(
        outcome.handshake_ok,
        "server handshake failed: {:?}",
        outcome.error
    );
    assert_eq!(outcome.version, Some(expected_version));
    assert_eq!(outcome.alpn.as_deref(), Some(ALPN_PROTOCOL));
    assert_eq!(outcome.received, payload);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tls13_pinned_handshake_round_trips_data() {
    let identity = generate_identity();
    round_trip(
        genuine_server_config(&identity),
        identity.pin,
        ALLOWED_VERSIONS,
        ProtocolVersion::TLSv1_3,
    )
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tls12_forced_client_handshake_round_trips_data() {
    let identity = generate_identity();
    // Client restricts itself to TLS 1.2 while the server still allows both.
    round_trip(
        genuine_server_config(&identity),
        identity.pin,
        TLS12_ONLY,
        ProtocolVersion::TLSv1_2,
    )
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tls13_only_client_completes_tls13() {
    let identity = generate_identity();
    let (result, outcome) = handshake_only(
        genuine_server_config(&identity),
        identity.pin,
        TLS13_ONLY,
        &[ALPN_PROTOCOL],
    )
    .await;
    assert!(
        result.is_ok(),
        "TLS 1.3-only client should complete a TLS 1.3 handshake: {result:?}"
    );
    assert!(outcome.handshake_ok, "server handshake failed: {outcome:?}");
    assert_eq!(outcome.version, Some(ProtocolVersion::TLSv1_3));
    assert_eq!(outcome.alpn.as_deref(), Some(ALPN_PROTOCOL));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn wrong_alpn_is_rejected_before_app_data() {
    let identity = generate_identity();
    let (result, outcome) = handshake_only(
        genuine_server_config(&identity),
        identity.pin,
        ALLOWED_VERSIONS,
        &[b"strandis/2"],
    )
    .await;
    let error = result.expect_err("client must reject wrong ALPN");
    let message = error.to_string();
    assert!(
        message.contains("NoApplicationProtocol") || message.contains("expected ALPN"),
        "expected ALPN rejection, got: {message}"
    );
    assert!(
        outcome.received.is_empty(),
        "no application data may reach the server: {outcome:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn absent_alpn_is_rejected_before_app_data() {
    let identity = generate_identity();
    let (result, outcome) = handshake_only(
        genuine_server_config(&identity),
        identity.pin,
        ALLOWED_VERSIONS,
        &[],
    )
    .await;
    let error = result.expect_err("client must reject missing ALPN");
    assert!(
        matches!(error, TlsError::AlpnMismatch { .. }),
        "expected ALPN mismatch error, got: {error}"
    );
    assert!(
        error.to_string().contains("negotiated None"),
        "unexpected ALPN error: {error}"
    );
    assert!(
        outcome.received.is_empty(),
        "no application data may reach the server: {outcome:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn wrong_pin_with_one_flipped_hex_char_is_rejected() {
    let identity = generate_identity();
    let pin_hex = fingerprint_hex(&identity.pin);
    let mut chars: Vec<char> = pin_hex.chars().collect();
    chars[0] = if chars[0] == '0' { '1' } else { '0' };
    let wrong_pin = parse_pin(&chars.into_iter().collect::<String>()).expect("parse wrong pin");
    assert_ne!(wrong_pin, identity.pin);

    let (result, outcome) = handshake_only(
        genuine_server_config(&identity),
        wrong_pin,
        ALLOWED_VERSIONS,
        &[ALPN_PROTOCOL],
    )
    .await;
    let error = result.expect_err("wrong pin must fail the handshake");
    assert!(
        error.to_string().contains("certificate pin mismatch"),
        "expected pin mismatch error, got: {error}"
    );
    assert!(
        outcome.received.is_empty(),
        "no application data may reach the server: {outcome:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pin_for_other_certificate_is_rejected() {
    let pinned_identity = generate_identity();
    let other_identity = generate_identity();
    assert_ne!(pinned_identity.pin, other_identity.pin);

    let (result, outcome) = handshake_only(
        genuine_server_config(&other_identity),
        pinned_identity.pin,
        ALLOWED_VERSIONS,
        &[ALPN_PROTOCOL],
    )
    .await;
    let error = result.expect_err("pin mismatch on a different cert must fail");
    assert!(
        error.to_string().contains("certificate pin mismatch"),
        "expected pin mismatch error, got: {error}"
    );
    assert!(
        outcome.received.is_empty(),
        "no application data may reach the server: {outcome:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn forged_tls13_signature_with_matching_pin_is_rejected() {
    let identity = generate_identity();
    assert_eq!(
        identity.pin,
        strandis_tls_spike::pinning::fingerprint(&identity.cert_der)
    );

    let (result, outcome) = handshake_only(
        forged_server_config(&identity),
        identity.pin,
        ALLOWED_VERSIONS,
        &[ALPN_PROTOCOL],
    )
    .await;
    let error = result
        .expect_err("forged TLS 1.3 handshake signature must fail even when the leaf pin matches");
    let message = error.to_string();
    assert!(
        message.contains("BadSignature"),
        "expected BadSignature rejection, got: {message}"
    );
    assert!(
        !message.contains("pin mismatch"),
        "failure must come from signature verification, not the pin: {message}"
    );
    assert!(
        outcome.received.is_empty(),
        "no application data may reach the server: {outcome:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn forged_tls12_signature_with_matching_pin_is_rejected() {
    let identity = generate_identity();
    assert_eq!(
        identity.pin,
        strandis_tls_spike::pinning::fingerprint(&identity.cert_der)
    );
    let (result, outcome) = handshake_only(
        forged_server_config(&identity),
        identity.pin,
        TLS12_ONLY,
        &[ALPN_PROTOCOL],
    )
    .await;
    let error = result
        .expect_err("forged TLS 1.2 handshake signature must fail even when the leaf pin matches");
    let message = error.to_string();
    assert!(
        message.contains("BadSignature"),
        "expected BadSignature rejection, got: {message}"
    );
    assert!(
        !message.contains("pin mismatch"),
        "failure must come from signature verification, not the pin: {message}"
    );
    assert!(
        outcome.received.is_empty(),
        "no application data may reach the server: {outcome:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn provider_fingerprint_is_stable_across_calls() {
    let provider = ring_provider();
    assert_eq!(
        provider
            .signature_verification_algorithms
            .supported_schemes(),
        ring_provider()
            .signature_verification_algorithms
            .supported_schemes()
    );
}
