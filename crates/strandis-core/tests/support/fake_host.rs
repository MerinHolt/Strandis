//! Minimal fake TLS host helpers for timeout and ping cadence tests.

use rcgen::{CertificateParams, KeyPair, PKCS_ECDSA_P256_SHA256};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::{ServerConfig, SupportedProtocolVersion};
use serde_json::Value;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_rustls::server::TlsStream;
use tokio_rustls::TlsAcceptor;

/// Builds a self-signed server acceptor that speaks ALPN `strandis/1`.
#[allow(deprecated)]
pub fn test_acceptor() -> TlsAcceptor {
    let key_pair = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).expect("key pair");
    let params = CertificateParams::new(Vec::<String>::new()).expect("certificate params");
    let certificate = params
        .self_signed(&key_pair)
        .expect("self-signed certificate");
    let cert_der = CertificateDer::from(certificate.der().to_vec());
    let key_der = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key_pair.serialize_der()));
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let versions: &[&SupportedProtocolVersion] =
        &[&rustls::version::TLS13, &rustls::version::TLS12];
    let mut config = ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(versions)
        .expect("protocol versions")
        .with_no_client_auth()
        .with_single_cert(vec![cert_der], key_der)
        .expect("server certificate");
    config.alpn_protocols = vec![b"strandis/1".to_vec()];
    TlsAcceptor::from(Arc::new(config))
}

/// Writes one kind-1 JSON frame over a server-side TLS stream.
pub async fn write_json(stream: &mut TlsStream<TcpStream>, value: &Value) {
    let payload = serde_json::to_vec(value).expect("encode json");
    let mut frame = Vec::with_capacity(5 + payload.len());
    frame.push(1);
    frame.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    frame.extend_from_slice(&payload);
    stream.write_all(&frame).await.expect("write frame");
    stream.flush().await.expect("flush frame");
}

/// Reads one frame from a server-side TLS stream, or `None` on EOF/error.
pub async fn read_frame(stream: &mut TlsStream<TcpStream>) -> Option<(u8, Vec<u8>)> {
    let mut header = [0u8; 5];
    stream.read_exact(&mut header).await.ok()?;
    let length = u32::from_be_bytes([header[1], header[2], header[3], header[4]]) as usize;
    let mut payload = vec![0u8; length];
    stream.read_exact(&mut payload).await.ok()?;
    Some((header[0], payload))
}

/// Reads the next kind-1 JSON frame, skipping other frame kinds.
pub async fn read_json(stream: &mut TlsStream<TcpStream>) -> Option<Value> {
    loop {
        let (kind, payload) = read_frame(stream).await?;
        if kind == 1 {
            return serde_json::from_slice(&payload).ok();
        }
    }
}
