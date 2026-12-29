//! Direct unit proofs for `PinVerifier` without network I/O.

mod common;

use std::time::Duration;

use common::generate_identity;
use rustls::client::danger::ServerCertVerifier;
use rustls::crypto::CryptoProvider;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::SignatureScheme;
use strandis_tls_spike::config::ring_provider;
use strandis_tls_spike::pinning::{parse_pin, PinVerifier};

fn provider() -> std::sync::Arc<CryptoProvider> {
    ring_provider()
}

#[test]
fn accepts_matching_pin_and_ignores_hostname() {
    let identity = generate_identity();
    let verifier = PinVerifier::new(identity.pin, provider());
    let cert = CertificateDer::from(identity.cert_der.clone());
    let server_name = ServerName::try_from("totally.unrelated.example".to_owned())
        .expect("valid DNS server name");
    let now = UnixTime::since_unix_epoch(Duration::from_secs(1_700_000_000));

    let verdict = verifier.verify_server_cert(&cert, &[], &server_name, &[], now);
    assert!(
        verdict.is_ok(),
        "matching pin must be accepted: {verdict:?}"
    );
}

#[test]
fn accepts_matching_pin_even_with_unrelated_intermediates() {
    let identity = generate_identity();
    let other = generate_identity();
    let verifier = PinVerifier::new(identity.pin, provider());
    let leaf = CertificateDer::from(identity.cert_der.clone());
    let intermediate = CertificateDer::from(other.cert_der.clone());
    let server_name =
        ServerName::try_from("strandis.invalid".to_owned()).expect("valid DNS server name");
    let now = UnixTime::since_unix_epoch(Duration::from_secs(1_700_000_000));

    let verdict = verifier.verify_server_cert(&leaf, &[intermediate], &server_name, &[], now);
    assert!(
        verdict.is_ok(),
        "WebPKI chain validation must not be consulted: {verdict:?}"
    );
}

#[test]
fn rejects_non_matching_pin() {
    let trusted = generate_identity();
    let presented = generate_identity();
    let verifier = PinVerifier::new(trusted.pin, provider());
    let cert = CertificateDer::from(presented.cert_der.clone());
    let server_name =
        ServerName::try_from("strandis.invalid".to_owned()).expect("valid DNS server name");
    let now = UnixTime::since_unix_epoch(Duration::from_secs(1_700_000_000));

    let error = verifier
        .verify_server_cert(&cert, &[], &server_name, &[], now)
        .expect_err("different leaf must be rejected");
    assert!(
        error.to_string().contains("pin mismatch"),
        "unexpected error: {error}"
    );
}

#[test]
fn verifier_from_hex_parses_pin() {
    let identity = generate_identity();
    let pin_hex = strandis_tls_spike::pinning::fingerprint_hex(&identity.pin).to_uppercase();
    let verifier = PinVerifier::from_hex(&pin_hex, provider()).expect("parse pin");
    assert_eq!(verifier.expected_pin(), &identity.pin);
    assert_eq!(parse_pin(&pin_hex).expect("parse pin"), identity.pin);
}

#[test]
fn supported_schemes_come_from_the_provider() {
    let verifier = PinVerifier::new([0u8; 32], provider());
    let schemes = verifier.supported_verify_schemes();
    let provider = provider();
    assert_eq!(
        schemes,
        provider
            .signature_verification_algorithms
            .supported_schemes()
    );
    assert!(schemes.contains(&SignatureScheme::ECDSA_NISTP256_SHA256));
    assert!(schemes.contains(&SignatureScheme::ED25519));
}
