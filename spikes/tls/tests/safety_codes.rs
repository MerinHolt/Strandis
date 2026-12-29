//! Safety-code formatting vectors, including the shared protocol golden file.

mod common;

use std::path::PathBuf;

use common::generate_identity;
use strandis_tls_spike::pinning::{
    fingerprint, fingerprint_hex, parse_pin, safety_code, safety_code_from_fingerprint,
};

#[test]
fn synthetic_vectors_with_leading_zero_bytes() {
    let cases: [([u8; 32], &str, &str); 4] = [
        (
            [0x00; 32],
            "0000000000000000000000000000000000000000000000000000000000000000",
            "0000-0000-0000-0000",
        ),
        (
            [
                0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d,
                0x0e, 0x0f, 0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b,
                0x1c, 0x1d, 0x1e, 0x1f,
            ],
            "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f",
            "0001-0203-0405-0607",
        ),
        (
            [
                0xde, 0xad, 0xbe, 0xef, 0xca, 0xfe, 0xba, 0xbe, 0x01, 0x23, 0x45, 0x67, 0x89, 0xab,
                0xcd, 0xef, 0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb,
                0xcc, 0xdd, 0xee, 0xff,
            ],
            "deadbeefcafebabe0123456789abcdef00112233445566778899aabbccddeeff",
            "DEAD-BEEF-CAFE-BABE",
        ),
        (
            [
                0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0x01, 0x23, 0x45, 0x67, 0x89, 0xab,
                0xcd, 0xef, 0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef, 0x01, 0x23, 0x45, 0x67,
                0x89, 0xab, 0xcd, 0xef,
            ],
            "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            "0123-4567-89AB-CDEF",
        ),
    ];

    for (bytes, expected_fingerprint, expected_code) in cases {
        assert_eq!(fingerprint_hex(&bytes), expected_fingerprint);
        assert_eq!(
            safety_code_from_fingerprint(&bytes),
            expected_code,
            "fingerprint {expected_fingerprint}"
        );
    }
}

#[test]
fn golden_file_vectors_match_implementation() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("protocol")
        .join("golden")
        .join("safety_codes.json");
    let raw = std::fs::read_to_string(&path).expect("read shared golden safety codes");
    let document: serde_json::Value =
        serde_json::from_str(&raw).expect("parse shared golden safety codes");
    let vectors = document["vectors"]
        .as_array()
        .expect("golden file must contain vectors");
    assert!(!vectors.is_empty(), "golden vectors must not be empty");

    for vector in vectors {
        let name = vector["name"].as_str().expect("vector name");
        let expected_fingerprint = vector["fingerprint"].as_str().expect("fingerprint");
        let expected_code = vector["safetyCode"].as_str().expect("safetyCode");
        assert_eq!(expected_fingerprint.len(), 64, "{name}");
        assert_eq!(
            expected_fingerprint,
            expected_fingerprint.to_lowercase(),
            "{name}: fingerprint must be lowercase"
        );

        let pin = parse_pin(expected_fingerprint).expect("parse golden fingerprint");
        assert_eq!(fingerprint_hex(&pin), expected_fingerprint, "{name}");
        assert_eq!(
            safety_code_from_fingerprint(&pin),
            expected_code,
            "{name}: safety code mismatch"
        );
    }
}

#[test]
fn generated_certificate_pin_and_safety_code_are_derived_from_der() {
    let identity = generate_identity();
    let digests = <sha2::Sha256 as sha2::Digest>::digest(&identity.cert_der);
    let mut expected = [0u8; 32];
    expected.copy_from_slice(&digests);
    assert_eq!(identity.pin, expected);
    assert_eq!(fingerprint(&identity.cert_der), expected);

    let code = safety_code(&identity.cert_der);
    assert_eq!(code, safety_code_from_fingerprint(&expected));
    assert_eq!(code.len(), 19);
    for (index, character) in code.chars().enumerate() {
        match index {
            4 | 9 | 14 => assert_eq!(character, '-', "separator at {index}"),
            _ => assert!(
                character.is_ascii_digit() || ('A'..='F').contains(&character),
                "unexpected character {character:?} at {index}"
            ),
        }
    }
    assert_eq!(
        fingerprint_hex(&identity.pin),
        expected
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>()
    );
}
