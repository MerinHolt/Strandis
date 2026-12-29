//! rustls ring configuration, certificate pin verification and handshakes.
//!
//! Protocol versions are limited to TLS 1.3 and TLS 1.2, ALPN is always
//! `strandis/1`, and the client verifies the leaf SHA-256 pin. First-trust
//! connections accept the leaf while recording its fingerprint so the user
//! can confirm the safety code before any `auth` message is sent.

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{verify_tls12_signature, verify_tls13_signature, CryptoProvider};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::{
    ClientConfig, DigitallySignedStruct, Error as RustlsError, ProtocolVersion, ServerConfig,
    SignatureScheme, SupportedProtocolVersion,
};
use sha2::{Digest, Sha256};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tokio::net::TcpStream;
use tokio_rustls::client::TlsStream as ClientTlsStream;
use tokio_rustls::{TlsAcceptor, TlsConnector};
use x509_parser::prelude::{FromDer, X509Certificate};

use crate::credentials::constant_time_eq;

/// Application protocol negotiated on every Strandis connection.
pub const ALPN_PROTOCOL: &[u8] = b"strandis/1";
/// Protocol versions accepted by Strandis v1.
pub const ALLOWED_VERSIONS: &[&SupportedProtocolVersion] =
    &[&rustls::version::TLS13, &rustls::version::TLS12];

/// Computes the SHA-256 pin of a leaf certificate DER encoding.
pub fn fingerprint(cert_der: &[u8]) -> [u8; 32] {
    Sha256::digest(cert_der).into()
}

/// Returns the `ring` crypto provider (the only provider used).
#[allow(deprecated)]
pub fn ring_provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// Builds the host TLS acceptor from the persisted certificate and key.
pub fn server_acceptor(cert_der: &[u8], key_der: &[u8]) -> Result<TlsAcceptor, String> {
    let certificate = CertificateDer::from(cert_der.to_vec());
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key_der.to_vec()));
    let mut config = ServerConfig::builder_with_provider(ring_provider())
        .with_protocol_versions(ALLOWED_VERSIONS)
        .map_err(|error| error.to_string())?
        .with_no_client_auth()
        .with_single_cert(vec![certificate], key)
        .map_err(|error| error.to_string())?;
    config.alpn_protocols = vec![ALPN_PROTOCOL.to_vec()];
    Ok(TlsAcceptor::from(Arc::new(config)))
}

#[derive(Debug)]
struct PinVerifier {
    expected: [u8; 32],
    provider: Arc<CryptoProvider>,
    mismatch: Arc<AtomicBool>,
}

impl ServerCertVerifier for PinVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, RustlsError> {
        let actual = fingerprint(end_entity.as_ref());
        if constant_time_eq(&self.expected, &actual) {
            Ok(ServerCertVerified::assertion())
        } else {
            self.mismatch.store(true, Ordering::SeqCst);
            Err(RustlsError::General("certificate pin mismatch".to_string()))
        }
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

#[derive(Debug)]
struct CaptureVerifier {
    provider: Arc<CryptoProvider>,
    captured: Arc<Mutex<Option<[u8; 32]>>>,
}

impl ServerCertVerifier for CaptureVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, RustlsError> {
        let der = end_entity.as_ref();
        let (_, certificate) = X509Certificate::from_der(der).map_err(|error| {
            RustlsError::General(format!("server certificate is not valid X.509: {error}"))
        })?;
        certificate.verify_signature(None).map_err(|error| {
            RustlsError::General(format!(
                "server certificate self-signature verification failed: {error}"
            ))
        })?;
        let digest = fingerprint(der);
        match self.captured.lock() {
            Ok(mut slot) => *slot = Some(digest),
            Err(poisoned) => *poisoned.into_inner() = Some(digest),
        }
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

/// TLS handshake failure classification without leaking sensitive material.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HandshakeError {
    PinMismatch,
    InvalidServerName(String),
    Tls(String),
}

fn client_config(verifier: Arc<dyn ServerCertVerifier>) -> Result<ClientConfig, HandshakeError> {
    let provider = ring_provider();
    let mut config = ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(ALLOWED_VERSIONS)
        .map_err(|error| HandshakeError::Tls(error.to_string()))?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    config.alpn_protocols = vec![ALPN_PROTOCOL.to_vec()];
    Ok(config)
}

fn server_name(host: &str) -> Result<ServerName<'static>, HandshakeError> {
    ServerName::try_from(host.to_string())
        .map_err(|error| HandshakeError::InvalidServerName(error.to_string()))
}

fn check_negotiated(stream: &ClientTlsStream<TcpStream>) -> Result<(), HandshakeError> {
    let (_, connection) = stream.get_ref();
    if connection.alpn_protocol() != Some(ALPN_PROTOCOL) {
        return Err(HandshakeError::Tls(
            "negotiated ALPN is not strandis/1".to_string(),
        ));
    }
    match connection.protocol_version() {
        Some(ProtocolVersion::TLSv1_2 | ProtocolVersion::TLSv1_3) => Ok(()),
        _ => Err(HandshakeError::Tls(
            "unsupported negotiated TLS version".to_string(),
        )),
    }
}

/// Completes a TLS handshake against a known pin.
pub async fn handshake_pinned(
    stream: TcpStream,
    host: &str,
    pin: [u8; 32],
) -> Result<ClientTlsStream<TcpStream>, HandshakeError> {
    let provider = ring_provider();
    let mismatch = Arc::new(AtomicBool::new(false));
    let verifier = Arc::new(PinVerifier {
        expected: pin,
        provider,
        mismatch: Arc::clone(&mismatch),
    });
    let config = client_config(verifier)?;
    let connector = TlsConnector::from(Arc::new(config));
    let name = server_name(host)?;
    let result = connector.connect(name, stream).await;
    match result {
        Ok(stream) => {
            check_negotiated(&stream)?;
            Ok(stream)
        }
        Err(error) => {
            if mismatch.load(Ordering::SeqCst) {
                Err(HandshakeError::PinMismatch)
            } else {
                Err(HandshakeError::Tls(error.to_string()))
            }
        }
    }
}

/// Validates the ALPN protocol and TLS version on an accepted server stream.
pub fn server_alpn_ok(stream: &tokio_rustls::server::TlsStream<TcpStream>) -> bool {
    let (_, connection) = stream.get_ref();
    connection.alpn_protocol() == Some(ALPN_PROTOCOL)
        && matches!(
            connection.protocol_version(),
            Some(ProtocolVersion::TLSv1_2 | ProtocolVersion::TLSv1_3)
        )
}

/// Completes a first-trust TLS handshake, capturing the leaf fingerprint.
pub async fn handshake_capture(
    stream: TcpStream,
    host: &str,
) -> Result<(ClientTlsStream<TcpStream>, [u8; 32]), HandshakeError> {
    let captured = Arc::new(Mutex::new(None));
    let verifier = Arc::new(CaptureVerifier {
        provider: ring_provider(),
        captured: Arc::clone(&captured),
    });
    let config = client_config(verifier)?;
    let connector = TlsConnector::from(Arc::new(config));
    let name = server_name(host)?;
    let stream = connector
        .connect(name, stream)
        .await
        .map_err(|error| HandshakeError::Tls(error.to_string()))?;
    check_negotiated(&stream)?;
    let digest = match captured.lock() {
        Ok(slot) => *slot,
        Err(poisoned) => *poisoned.into_inner(),
    };
    match digest {
        Some(value) => Ok((stream, value)),
        None => Err(HandshakeError::Tls(
            "server presented no certificate".to_string(),
        )),
    }
}
