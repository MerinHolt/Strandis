//! Certificate pinning primitives for Strandis direct-TLS.
//!
//! Trust is anchored on the SHA-256 digest of the leaf certificate DER
//! (32-byte "pin"). The user-visible safety code is the first 8 bytes of that
//! digest rendered as uppercase hex in four groups of four characters.
//!
//! The [`PinVerifier`] replaces WebPKI validation and hostname matching: a
//! certificate chain is accepted only when the leaf DER digest matches the
//! configured pin, while handshake signatures are still verified through the
//! rustls [`CryptoProvider`] so a forged signature is rejected even when the
//! leaf pin matches.

use std::fmt;
use std::sync::Arc;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{verify_tls12_signature, verify_tls13_signature, CryptoProvider};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{DigitallySignedStruct, Error as RustlsError, SignatureScheme};
use sha2::{Digest, Sha256};

/// Size of a certificate pin in bytes (SHA-256 digest).
pub const PIN_LEN: usize = 32;

/// Number of fingerprint bytes rendered in the safety code.
pub const SAFETY_CODE_BYTES: usize = 8;

/// Errors produced while parsing or checking certificate pins.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PinError {
    /// Hex input did not decode to exactly [`PIN_LEN`] bytes.
    InvalidLength { hex_chars: usize },
    /// Hex input contained a non-hex character at the given byte offset.
    InvalidHexCharacter { index: usize },
    /// Parsed pin did not match the expected pin.
    Mismatch,
}

impl fmt::Display for PinError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PinError::InvalidLength { hex_chars } => write!(
                f,
                "pin must be {} hex characters, got {hex_chars}",
                PIN_LEN * 2
            ),
            PinError::InvalidHexCharacter { index } => {
                write!(f, "pin contains a non-hex character at offset {index}")
            }
            PinError::Mismatch => write!(f, "certificate pin mismatch"),
        }
    }
}

impl std::error::Error for PinError {}

/// A 32-byte SHA-256 certificate pin.
pub type Pin = [u8; PIN_LEN];

/// Computes the pin (SHA-256 digest) of a leaf certificate DER encoding.
pub fn fingerprint(cert_der: &[u8]) -> Pin {
    Sha256::digest(cert_der).into()
}

/// Renders a pin as 64 lowercase hex characters (protocol wire format).
pub fn fingerprint_hex(pin: &Pin) -> String {
    hex::encode(pin)
}

/// Formats the first 8 bytes of a fingerprint as the safety code
/// `XXXX-XXXX-XXXX-XXXX` in uppercase hex.
pub fn safety_code_from_fingerprint(pin: &Pin) -> String {
    let mut out = String::with_capacity(19);
    for (index, byte) in pin[..SAFETY_CODE_BYTES].iter().enumerate() {
        if index > 0 && index % 2 == 0 {
            out.push('-');
        }
        out.push(hex_upper(*byte >> 4));
        out.push(hex_upper(*byte & 0x0F));
    }
    out
}

/// Computes the safety code of a leaf certificate DER encoding.
pub fn safety_code(cert_der: &[u8]) -> String {
    safety_code_from_fingerprint(&fingerprint(cert_der))
}

/// Parses a 64-character hex pin string (case-insensitive).
pub fn parse_pin(pin_hex: &str) -> Result<Pin, PinError> {
    let trimmed = pin_hex.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() != PIN_LEN * 2 {
        return Err(PinError::InvalidLength {
            hex_chars: bytes.len(),
        });
    }
    let mut pin = [0u8; PIN_LEN];
    // The length check above guarantees exactly PIN_LEN two-byte pairs with
    // no remainder.
    let (pairs, _remainder) = bytes.as_chunks::<2>();
    for (byte_index, pair) in pairs.iter().enumerate() {
        let high = hex_nibble(pair[0]).ok_or(PinError::InvalidHexCharacter {
            index: byte_index * 2,
        })?;
        let low = hex_nibble(pair[1]).ok_or(PinError::InvalidHexCharacter {
            index: byte_index * 2 + 1,
        })?;
        pin[byte_index] = (high << 4) | low;
    }
    Ok(pin)
}

/// Constant-time pin comparison for equal-length 32-byte pins.
///
/// The loop accumulates every byte difference without early exit so the
/// runtime does not depend on the position of the first mismatching byte.
pub fn pins_equal(left: &Pin, right: &Pin) -> bool {
    let mut difference = 0u8;
    let mut index = 0;
    while index < PIN_LEN {
        difference |= left[index] ^ right[index];
        index += 1;
    }
    difference == 0
}

fn hex_upper(nibble: u8) -> char {
    match nibble & 0x0F {
        0..=9 => (b'0' + (nibble & 0x0F)) as char,
        10..=15 => (b'A' + (nibble & 0x0F) - 10) as char,
        _ => unreachable!(),
    }
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Custom rustls server certificate verifier anchored on a leaf pin.
///
/// It deliberately ignores WebPKI roots, certificate chains (beyond the leaf
/// digest), hostnames and OCSP responses. Handshake signature checks are
/// delegated to the configured [`CryptoProvider`].
#[derive(Debug)]
pub struct PinVerifier {
    expected_pin: Pin,
    provider: Arc<CryptoProvider>,
}

impl PinVerifier {
    /// Creates a verifier that accepts only the leaf matching `expected_pin`.
    pub fn new(expected_pin: Pin, provider: Arc<CryptoProvider>) -> Self {
        Self {
            expected_pin,
            provider,
        }
    }

    /// Creates a verifier from a 64-character hex pin string.
    pub fn from_hex(pin_hex: &str, provider: Arc<CryptoProvider>) -> Result<Self, PinError> {
        Ok(Self::new(parse_pin(pin_hex)?, provider))
    }

    /// Returns the configured expected pin.
    pub fn expected_pin(&self) -> &Pin {
        &self.expected_pin
    }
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
        if pins_equal(&self.expected_pin, &actual) {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(RustlsError::General(format!(
                "certificate pin mismatch: expected {}, received {}",
                fingerprint_hex(&self.expected_pin),
                fingerprint_hex(&actual)
            )))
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

#[cfg(test)]
mod tests {
    use super::*;

    fn pin_from_hex(hex_text: &str) -> Pin {
        parse_pin(hex_text).expect("fixture pin must parse")
    }

    #[test]
    fn safety_code_matches_golden_vectors() {
        let cases = [
            (
                "all_zero_bytes_leading_zero",
                "0000000000000000000000000000000000000000000000000000000000000000",
                "0000-0000-0000-0000",
            ),
            (
                "sequential_bytes",
                "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f",
                "0001-0203-0405-0607",
            ),
            (
                "deadbeef_cafebabe_uppercase",
                "deadbeefcafebabe0123456789abcdef00112233445566778899aabbccddeeff",
                "DEAD-BEEF-CAFE-BABE",
            ),
            (
                "all_hex_digits",
                "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
                "0123-4567-89AB-CDEF",
            ),
        ];
        for (name, fingerprint_text, expected_code) in cases {
            let pin = pin_from_hex(fingerprint_text);
            assert_eq!(safety_code_from_fingerprint(&pin), expected_code, "{name}");
            assert_eq!(fingerprint_hex(&pin), fingerprint_text, "{name}");
        }
    }

    #[test]
    fn parse_pin_accepts_upper_and_lower_hex() {
        let lower = "deadbeefcafebabe0123456789abcdef00112233445566778899aabbccddeeff";
        let upper = lower.to_uppercase();
        assert_eq!(parse_pin(lower).unwrap(), parse_pin(&upper).unwrap());
    }

    #[test]
    fn parse_pin_rejects_bad_length_and_characters() {
        assert_eq!(
            parse_pin("abcd"),
            Err(PinError::InvalidLength { hex_chars: 4 })
        );
        let mut bad = "00".repeat(PIN_LEN);
        bad.replace_range(10..11, "g");
        assert_eq!(
            parse_pin(&bad),
            Err(PinError::InvalidHexCharacter { index: 10 })
        );
    }

    #[test]
    fn pins_equal_is_exact() {
        let mut left = [0u8; PIN_LEN];
        let mut right = [0u8; PIN_LEN];
        assert!(pins_equal(&left, &right));
        right[PIN_LEN - 1] = 1;
        assert!(!pins_equal(&left, &right));
        left[PIN_LEN - 1] = 1;
        assert!(pins_equal(&left, &right));
        let mut flipped =
            pin_from_hex("deadbeefcafebabe0123456789abcdef00112233445566778899aabbccddeeff");
        flipped[0] ^= 0x10;
        assert!(!pins_equal(
            &pin_from_hex("deadbeefcafebabe0123456789abcdef00112233445566778899aabbccddeeff"),
            &flipped
        ));
    }

    #[test]
    fn safety_code_is_derived_from_certificate_digest() {
        let cert_der = b"synthetic leaf certificate bytes";
        let pin = fingerprint(cert_der);
        let expected = Sha256::digest(cert_der);
        assert_eq!(pin[..], expected[..]);
        assert_eq!(safety_code(cert_der), safety_code_from_fingerprint(&pin));
        let code = safety_code(cert_der);
        assert_eq!(code.len(), 19);
    }
}
