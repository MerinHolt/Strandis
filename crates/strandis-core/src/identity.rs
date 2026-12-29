//! Persistent self-signed ECDSA P-256 host identity and certificate pin.

use crate::error::StrandisError;
use crate::storage;
use crate::tls;
use rcgen::{CertificateParams, DnType, KeyPair, PKCS_ECDSA_P256_SHA256};
use rustls::pki_types::PrivatePkcs8KeyDer;
use std::fs;
use std::path::Path;

const CERT_FILE: &str = "cert.der";
const KEY_FILE: &str = "key.der";
const PIN_FILE: &str = "pin.hex";

/// Loaded host identity: certificate DER, PKCS#8 private key DER and pin.
#[derive(Debug, Clone)]
pub struct Identity {
    pub cert_der: Vec<u8>,
    pub key_der: Vec<u8>,
    pub pin: [u8; 32],
    pub pin_hex: String,
    pub safety_code: String,
}

impl Identity {
    /// Loads the identity from `identity_dir`, or generates and persists one
    /// when no identity files exist. Any partial or corrupt identity fails
    /// closed instead of regenerating key material.
    pub fn load_or_create(identity_dir: &Path) -> Result<Self, StrandisError> {
        let cert_path = identity_dir.join(CERT_FILE);
        let key_path = identity_dir.join(KEY_FILE);
        let pin_path = identity_dir.join(PIN_FILE);
        let present = [cert_path.exists(), key_path.exists(), pin_path.exists()];
        if present.iter().all(|value| !value) {
            return generate_and_store(identity_dir, &cert_path, &key_path, &pin_path);
        }
        if !present.iter().all(|value| *value) {
            return Err(StrandisError::new(
                "identityCorrupt",
                "host identity is incomplete and cannot be used",
            ));
        }
        let cert_der = fs::read(&cert_path)
            .map_err(|error| identity_error(format!("cannot read certificate: {error}")))?;
        let key_der = fs::read(&key_path)
            .map_err(|error| identity_error(format!("cannot read private key: {error}")))?;
        let pin_text = fs::read_to_string(&pin_path)
            .map_err(|error| identity_error(format!("cannot read pin: {error}")))?;
        let pin = strandis_protocol::parse_pin_strict(pin_text.trim())
            .map_err(|_| identity_error("stored pin is malformed"))?;
        validate_identity(&cert_der, &key_der, &pin)?;
        let pin_hex = strandis_protocol::format_pin(&pin);
        let safety_code = strandis_protocol::safety_code(&pin);
        Ok(Self {
            cert_der,
            key_der,
            pin,
            pin_hex,
            safety_code,
        })
    }
}

fn identity_error(detail: impl Into<String>) -> StrandisError {
    StrandisError::new("identityCorrupt", detail.into())
}

fn validate_identity(cert_der: &[u8], key_der: &[u8], pin: &[u8; 32]) -> Result<(), StrandisError> {
    if cert_der.is_empty() || cert_der[0] != 0x30 {
        return Err(identity_error("stored certificate is not valid DER"));
    }
    let key_der = key_der.to_vec();
    KeyPair::from_pkcs8_der_and_sign_algo(
        &PrivatePkcs8KeyDer::from(key_der),
        &PKCS_ECDSA_P256_SHA256,
    )
    .map_err(|_| identity_error("stored private key is invalid"))?;
    let actual = tls::fingerprint(cert_der);
    if actual != *pin {
        return Err(identity_error("stored pin does not match certificate"));
    }
    Ok(())
}

fn generate_and_store(
    identity_dir: &Path,
    cert_path: &Path,
    key_path: &Path,
    pin_path: &Path,
) -> Result<Identity, StrandisError> {
    let key_pair = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256)
        .map_err(|error| StrandisError::internal(format!("key generation failed: {error}")))?;
    let mut params = CertificateParams::new(Vec::<String>::new())
        .map_err(|error| StrandisError::internal(format!("certificate parameters: {error}")))?;
    params
        .distinguished_name
        .push(DnType::CommonName, "Strandis Host");
    let certificate = params
        .self_signed(&key_pair)
        .map_err(|error| StrandisError::internal(format!("certificate creation: {error}")))?;
    let cert_der = certificate.der().to_vec();
    let key_der = key_pair.serialize_der();
    let pin = tls::fingerprint(&cert_der);
    let pin_hex = strandis_protocol::format_pin(&pin);
    let safety_code = strandis_protocol::safety_code(&pin);
    storage::write_bytes_atomic(key_path, &key_der)
        .map_err(|error| StrandisError::internal(format!("unable to store key: {error}")))?;
    storage::write_bytes_atomic(cert_path, &cert_der)
        .map_err(|error| StrandisError::internal(format!("unable to store cert: {error}")))?;
    let pin_text = format!("{pin_hex}\n");
    storage::write_bytes_atomic(pin_path, pin_text.as_bytes())
        .map_err(|error| StrandisError::internal(format!("unable to store pin: {error}")))?;
    let _ = identity_dir;
    Ok(Identity {
        cert_der,
        key_der,
        pin,
        pin_hex,
        safety_code,
    })
}
