//! Shared test fixtures: self-signed identities, a forged signing key wrapper
//! and a tiny echo server harness.

#![allow(dead_code)]

use std::fmt;
use std::sync::Arc;

use rcgen::{CertificateParams, DnType, KeyPair, PKCS_ECDSA_P256_SHA256};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use rustls::server::{ClientHello, ResolvesServerCert};
use rustls::sign::{CertifiedKey, Signer, SigningKey};
use rustls::{Error as RustlsError, SignatureAlgorithm, SignatureScheme};
use strandis_tls_spike::config::ring_provider;
use strandis_tls_spike::pinning::{fingerprint, Pin};

/// A generated P-256 self-signed identity used by the handshake tests.
pub struct TestIdentity {
    pub cert_der: Vec<u8>,
    pub key_pkcs8_der: Vec<u8>,
    pub pin: Pin,
}

impl fmt::Debug for TestIdentity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TestIdentity")
            .field("cert_der_len", &self.cert_der.len())
            .field("key_len", &self.key_pkcs8_der.len())
            .finish()
    }
}

/// Generates a self-signed ECDSA P-256 certificate and its PKCS#8 key.
pub fn generate_identity() -> TestIdentity {
    let key_pair = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).expect("generate P-256 key");
    let mut params = CertificateParams::new(Vec::<String>::new()).expect("certificate params");
    params
        .distinguished_name
        .push(DnType::CommonName, "Strandis Spike Leaf");
    let cert = params
        .self_signed(&key_pair)
        .expect("build self-signed certificate");
    let cert_der = cert.der().to_vec();
    let pin = fingerprint(&cert_der);
    TestIdentity {
        cert_der,
        key_pkcs8_der: key_pair.serialize_der(),
        pin,
    }
}

/// Wraps a real signing key and corrupts every produced handshake signature.
struct ForgedSigningKey {
    inner: Arc<dyn SigningKey>,
}

impl fmt::Debug for ForgedSigningKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ForgedSigningKey").finish()
    }
}

impl SigningKey for ForgedSigningKey {
    fn choose_scheme(&self, offered: &[SignatureScheme]) -> Option<Box<dyn Signer>> {
        self.inner
            .choose_scheme(offered)
            .map(|inner| Box::new(ForgedSigner { inner }) as Box<dyn Signer>)
    }

    fn algorithm(&self) -> SignatureAlgorithm {
        self.inner.algorithm()
    }
}

/// Signer that delegates to the real key, then flips one bit in the signature.
struct ForgedSigner {
    inner: Box<dyn Signer>,
}

impl fmt::Debug for ForgedSigner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ForgedSigner").finish()
    }
}

impl Signer for ForgedSigner {
    fn sign(&self, message: &[u8]) -> Result<Vec<u8>, RustlsError> {
        let mut signature = self.inner.sign(message)?;
        if let Some(last) = signature.last_mut() {
            *last ^= 0x01;
        }
        Ok(signature)
    }

    fn scheme(&self) -> SignatureScheme {
        self.inner.scheme()
    }
}

/// Certified key whose leaf certificate and pin are genuine but whose
/// handshake signatures are forged.
pub fn forged_certified_key(identity: &TestIdentity) -> Arc<CertifiedKey> {
    let provider = ring_provider();
    let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(identity.key_pkcs8_der.clone()));
    let inner = provider
        .key_provider
        .load_private_key(key)
        .expect("load P-256 signing key");
    let forged: Arc<dyn SigningKey> = Arc::new(ForgedSigningKey { inner });
    Arc::new(CertifiedKey::new(
        vec![CertificateDer::from(identity.cert_der.clone())],
        forged,
    ))
}

/// Certificate resolver that always returns the configured certified key.
pub struct StaticCertResolver {
    certified_key: Arc<CertifiedKey>,
}

impl StaticCertResolver {
    pub fn new(certified_key: Arc<CertifiedKey>) -> Self {
        Self { certified_key }
    }
}

impl fmt::Debug for StaticCertResolver {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StaticCertResolver").finish()
    }
}

impl ResolvesServerCert for StaticCertResolver {
    fn resolve(&self, _client_hello: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        Some(self.certified_key.clone())
    }
}
