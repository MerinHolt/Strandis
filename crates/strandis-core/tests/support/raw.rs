//! Raw TLS protocol client used by protocol-level integration tests.

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{verify_tls12_signature, verify_tls13_signature, CryptoProvider};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, Error as RustlsError, SignatureScheme};
use serde_json::Value;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_rustls::client::TlsStream;

#[derive(Debug)]
struct AcceptAnyCert {
    provider: Arc<CryptoProvider>,
}

impl ServerCertVerifier for AcceptAnyCert {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, RustlsError> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, RustlsError> {
        verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, RustlsError> {
        verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

#[allow(deprecated)]
fn client_config() -> ClientConfig {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let verifier = Arc::new(AcceptAnyCert {
        provider: Arc::clone(&provider),
    });
    let versions = &[&rustls::version::TLS13, &rustls::version::TLS12];
    let mut config = ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(versions)
        .expect("protocol versions")
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    config.alpn_protocols = vec![b"strandis/1".to_vec()];
    config
}

/// Minimal protocol client speaking raw frames over TLS.
pub struct RawClient {
    stream: TlsStream<TcpStream>,
}

impl RawClient {
    pub async fn connect(port: u16) -> Self {
        let tcp = TcpStream::connect(("127.0.0.1", port))
            .await
            .expect("raw tcp connect");
        let connector = tokio_rustls::TlsConnector::from(Arc::new(client_config()));
        let name = ServerName::try_from("localhost".to_string()).expect("server name");
        let stream = connector
            .connect(name, tcp)
            .await
            .expect("raw tls handshake");
        Self { stream }
    }

    pub async fn write_header(&mut self, kind: u8, length: u32) {
        let mut header = [0u8; 5];
        header[0] = kind;
        header[1..5].copy_from_slice(&length.to_be_bytes());
        self.stream.write_all(&header).await.expect("write header");
        self.stream.flush().await.expect("flush header");
    }

    pub async fn write_frame(&mut self, kind: u8, payload: &[u8]) {
        self.write_header(kind, payload.len() as u32).await;
        self.stream.write_all(payload).await.expect("write payload");
        self.stream.flush().await.expect("flush payload");
    }

    pub async fn write_json(&mut self, value: &Value) {
        let payload = serde_json::to_vec(value).expect("encode json");
        self.write_frame(1, &payload).await;
    }

    pub async fn read_frame(&mut self) -> Option<(u8, Vec<u8>)> {
        let mut header = [0u8; 5];
        self.stream.read_exact(&mut header).await.ok()?;
        let kind = header[0];
        let length = u32::from_be_bytes([header[1], header[2], header[3], header[4]]) as usize;
        let mut payload = vec![0u8; length];
        self.stream.read_exact(&mut payload).await.ok()?;
        Some((kind, payload))
    }

    pub async fn read_json(&mut self) -> Option<Value> {
        loop {
            let (kind, payload) = self.read_frame().await?;
            if kind == 1 {
                return serde_json::from_slice(&payload).ok();
            }
        }
    }

    pub async fn read_json_until(&mut self, message_type: &str) -> Value {
        loop {
            match self.read_json().await {
                Some(value) => {
                    if value.get("type").and_then(Value::as_str) == Some(message_type) {
                        return value;
                    }
                }
                None => panic!("connection closed before `{message_type}`"),
            }
        }
    }
}
