//! rustls provider setup, TLS 1.2/1.3 builders and the pinned client connector.
//!
//! The provider is always the `ring` backend. Protocol versions are pinned to
//! TLS 1.3 and TLS 1.2, ALPN is `strandis/1`, and the client connector refuses
//! to return a stream unless the negotiated ALPN and version are the expected
//! ones (so no application data can be written after a mismatch).

use std::fmt;
use std::io;
use std::net::SocketAddr;
use std::sync::Arc;

use rustls::crypto::CryptoProvider;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName};
use rustls::server::ResolvesServerCert;
use rustls::{ClientConfig, ProtocolVersion, ServerConfig, SupportedProtocolVersion};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::client::TlsStream as ClientTlsStream;
use tokio_rustls::server::TlsStream as ServerTlsStream;
use tokio_rustls::{TlsAcceptor, TlsConnector};

use crate::pinning::{Pin, PinError, PinVerifier};

/// Application protocol negotiated on every Strandis TLS connection.
pub const ALPN_PROTOCOL: &[u8] = b"strandis/1";

/// Text form of [`ALPN_PROTOCOL`].
pub const ALPN_PROTOCOL_NAME: &str = "strandis/1";

/// Protocol versions accepted by the standalone spike crate: TLS 1.3 + TLS 1.2.
pub const ALLOWED_VERSIONS: &[&SupportedProtocolVersion] =
    &[&rustls::version::TLS13, &rustls::version::TLS12];

/// Client-only override used by the TLS 1.2 compatibility proof.
pub const TLS13_ONLY: &[&SupportedProtocolVersion] = &[&rustls::version::TLS13];

/// Client-only override used by the TLS 1.2 compatibility proof.
pub const TLS12_ONLY: &[&SupportedProtocolVersion] = &[&rustls::version::TLS12];

/// Errors returned by the TLS configuration and connection helpers.
#[derive(Debug)]
pub enum TlsError {
    /// Underlying TCP or TLS stream I/O error (rustls alerts arrive here).
    Io(io::Error),
    /// rustls configuration or handshake error.
    Rustls(rustls::Error),
    /// Pin hex parsing failure.
    Pin(PinError),
    /// Server name could not be converted for the rustls API.
    InvalidServerName(String),
    /// Negotiated ALPN did not equal `strandis/1`.
    AlpnMismatch { negotiated: Option<Vec<u8>> },
    /// Negotiated TLS version was not TLS 1.2 or TLS 1.3.
    UnsupportedVersion(Option<ProtocolVersion>),
}

impl fmt::Display for TlsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TlsError::Io(error) => write!(f, "tls io error: {error}"),
            TlsError::Rustls(error) => write!(f, "rustls error: {error}"),
            TlsError::Pin(error) => write!(f, "pin error: {error}"),
            TlsError::InvalidServerName(message) => {
                write!(f, "invalid server name: {message}")
            }
            TlsError::AlpnMismatch { negotiated } => write!(
                f,
                "expected ALPN {ALPN_PROTOCOL_NAME}, negotiated {:?}",
                negotiated
                    .as_ref()
                    .map(|value| String::from_utf8_lossy(value).into_owned())
            ),
            TlsError::UnsupportedVersion(version) => {
                write!(f, "unsupported negotiated TLS version: {version:?}")
            }
        }
    }
}

impl std::error::Error for TlsError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            TlsError::Io(error) => Some(error),
            TlsError::Rustls(error) => Some(error),
            TlsError::Pin(error) => Some(error),
            TlsError::InvalidServerName(_)
            | TlsError::AlpnMismatch { .. }
            | TlsError::UnsupportedVersion(_) => None,
        }
    }
}

impl From<io::Error> for TlsError {
    fn from(error: io::Error) -> Self {
        TlsError::Io(error)
    }
}

impl From<rustls::Error> for TlsError {
    fn from(error: rustls::Error) -> Self {
        TlsError::Rustls(error)
    }
}

impl From<PinError> for TlsError {
    fn from(error: PinError) -> Self {
        TlsError::Pin(error)
    }
}

/// Returns the `ring`-backed rustls [`CryptoProvider`].
///
/// This is the only provider configured anywhere in the spike, so no aws-lc
/// code can be selected at runtime. rustls 0.23.48+ marks the ring default
/// provider as deprecated because it lacks post-quantum key exchange; the
/// approved Strandis stack deliberately uses ring and excludes aws-lc, so the
/// deprecation is acknowledged here rather than switching providers.
#[allow(deprecated)]
pub fn ring_provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// Builds a rustls server config for the leaf certificate and PKCS#8 key.
pub fn server_config(cert_der: Vec<u8>, key_pkcs8_der: Vec<u8>) -> Result<ServerConfig, TlsError> {
    let certificate = CertificateDer::from(cert_der);
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key_pkcs8_der));
    let mut config = ServerConfig::builder_with_provider(ring_provider())
        .with_protocol_versions(ALLOWED_VERSIONS)?
        .with_no_client_auth()
        .with_single_cert(vec![certificate], key)?;
    config.alpn_protocols = vec![ALPN_PROTOCOL.to_vec()];
    Ok(config)
}

/// Builds a rustls server config backed by a custom certificate resolver.
///
/// Used by the negative proof where the resolver presents a pin-matched
/// certificate with a signing key that corrupts handshake signatures.
pub fn server_config_with_resolver(
    resolver: Arc<dyn ResolvesServerCert>,
) -> Result<ServerConfig, TlsError> {
    let mut config = ServerConfig::builder_with_provider(ring_provider())
        .with_protocol_versions(ALLOWED_VERSIONS)?
        .with_no_client_auth()
        .with_cert_resolver(resolver);
    config.alpn_protocols = vec![ALPN_PROTOCOL.to_vec()];
    Ok(config)
}

/// Builds a rustls client config anchored on `pin` with the given versions
/// and ALPN protocol list.
pub fn client_config(
    pin: Pin,
    versions: &[&'static SupportedProtocolVersion],
    alpn: &[&[u8]],
) -> Result<ClientConfig, TlsError> {
    let provider = ring_provider();
    let verifier = Arc::new(PinVerifier::new(pin, provider.clone()));
    let mut config = ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(versions)?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    config.alpn_protocols = alpn.iter().map(|protocol| protocol.to_vec()).collect();
    Ok(config)
}

/// Builds a client config from a hex pin with the standard `strandis/1` ALPN.
pub fn pinned_client_config(
    pin_hex: &str,
    versions: &[&'static SupportedProtocolVersion],
) -> Result<ClientConfig, TlsError> {
    let pin = crate::pinning::parse_pin(pin_hex)?;
    client_config(pin, versions, &[ALPN_PROTOCOL])
}

/// Converts a server config into a Tokio acceptor.
pub fn acceptor(config: ServerConfig) -> TlsAcceptor {
    TlsAcceptor::from(Arc::new(config))
}

/// Accepts one TCP connection and completes the server-side TLS handshake.
pub async fn accept_one(
    acceptor: &TlsAcceptor,
    listener: &TcpListener,
) -> Result<ServerTlsStream<TcpStream>, TlsError> {
    let (tcp, _peer) = listener.accept().await?;
    Ok(acceptor.accept(tcp).await?)
}

/// Connects to `addr`, performs the pinned TLS handshake, and verifies that
/// the negotiated ALPN is `strandis/1` and the version is TLS 1.2 or 1.3.
///
/// Any ALPN or version mismatch is returned as an error before the caller can
/// write application data.
pub async fn connect_pinned(
    addr: SocketAddr,
    server_name: &str,
    pin: Pin,
    versions: &[&'static SupportedProtocolVersion],
    alpn: &[&[u8]],
) -> Result<ClientTlsStream<TcpStream>, TlsError> {
    let config = client_config(pin, versions, alpn)?;
    let connector = TlsConnector::from(Arc::new(config));
    let tcp = TcpStream::connect(addr).await?;
    let server_name = ServerName::try_from(server_name.to_owned())
        .map_err(|error| TlsError::InvalidServerName(format!("{server_name}: {error}")))?;
    let stream = connector.connect(server_name, tcp).await?;
    let (_, connection) = stream.get_ref();
    let negotiated_alpn = connection.alpn_protocol().map(|value| value.to_vec());
    if negotiated_alpn.as_deref() != Some(ALPN_PROTOCOL) {
        return Err(TlsError::AlpnMismatch {
            negotiated: negotiated_alpn,
        });
    }
    match connection.protocol_version() {
        Some(ProtocolVersion::TLSv1_2 | ProtocolVersion::TLSv1_3) => {}
        other => return Err(TlsError::UnsupportedVersion(other)),
    }
    Ok(stream)
}
