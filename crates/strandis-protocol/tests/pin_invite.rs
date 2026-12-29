mod common;

use common::{array, bytes_to_hex, fingerprint_from_hex, fixture, text, u64_of};
use strandis_protocol::{
    format_invite, format_pin, parse_invite, parse_pin_strict, safety_code, InviteError,
    ProtocolError,
};

const FP: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

#[test]
fn golden_safety_codes_match_fingerprint_prefix() {
    let fixture_value = fixture("safety_codes.json");
    let vectors = array(&fixture_value, "vectors");
    assert_eq!(vectors.len(), 4);
    for vector in vectors {
        let name = text(vector, "name");
        let fingerprint = fingerprint_from_hex(text(vector, "fingerprint"));
        assert_eq!(
            safety_code(&fingerprint),
            text(vector, "safetyCode"),
            "{name}"
        );
    }
    let mut deadbeef = [0u8; 32];
    deadbeef[..8].copy_from_slice(&[0xde, 0xad, 0xbe, 0xef, 0xca, 0xfe, 0xba, 0xbe]);
    assert_eq!(safety_code(&deadbeef), "DEAD-BEEF-CAFE-BABE");
}

#[test]
fn pins_are_strict_lowercase_hex_only() {
    let bytes = fingerprint_from_hex(FP);
    assert_eq!(format_pin(&bytes), FP);
    assert_eq!(parse_pin_strict(FP).unwrap(), bytes);
    for bad in [
        format!("{} ", FP),
        format!(" {}", FP),
        format!("\n{FP}"),
        FP.to_ascii_uppercase(),
        FP[..63].to_string(),
        format!("{FP}0"),
        FP.replace("0", "g"),
        format!("{}-{}", &FP[..32], &FP[32..]),
        String::new(),
    ] {
        assert_eq!(parse_pin_strict(&bad), Err(ProtocolError::InvalidPin));
    }
    for upper in [
        FP.to_ascii_uppercase(),
        FP[..63].to_string(),
        FP.replace("a", "A"),
    ] {
        assert_eq!(parse_pin_strict(&upper), Err(ProtocolError::InvalidPin));
    }
}

#[test]
fn golden_valid_invites_parse_normalize_and_roundtrip() {
    let fixture_value = fixture("invites.json");
    let valid = array(&fixture_value, "valid");
    assert_eq!(valid.len(), 9);
    for entry in valid {
        let name = text(entry, "name");
        let invite_text = text(entry, "invite");
        let expected = &entry["expected"];
        let parsed = parse_invite(invite_text).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(parsed.host, text(expected, "host"), "{name}");
        assert_eq!(u64::from(parsed.port), u64_of(expected, "port"), "{name}");
        assert_eq!(bytes_to_hex(&parsed.fp), text(expected, "fp"), "{name}");
        let fp = fingerprint_from_hex(text(expected, "fp"));
        let formatted = format_invite(&parsed.host, parsed.port, &fp)
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(
            format_invite(&parsed.host, parsed.port, &parsed.fp).unwrap(),
            formatted,
            "{name}"
        );
        assert_eq!(parse_invite(&formatted).unwrap(), parsed, "{name}");
        assert_eq!(format_pin(&parsed.fp), text(expected, "fp"), "{name}");
    }
}

#[test]
fn golden_invalid_invites_report_fixture_reason() {
    let fixture_value = fixture("invites.json");
    let invalid = array(&fixture_value, "invalid");
    assert_eq!(invalid.len(), 39);
    for entry in invalid {
        let name = text(entry, "name");
        let input = text(entry, "invite");
        let reason = text(entry, "reason");
        let error = parse_invite(input).expect_err(&format!("invalid invite accepted: {name}"));
        assert_eq!(error.as_str(), reason, "{name}");
        assert_eq!(error.to_string(), reason, "{name}");
        let wrapped: ProtocolError = error.into();
        assert_eq!(
            wrapped.to_string(),
            format!("invalid invite: {reason}"),
            "{name}"
        );
    }
}

#[test]
fn invite_error_precedence_and_query_rules_hold() {
    let long_bad = format!("{}\n", "x".repeat(513));
    assert_eq!(parse_invite(&long_bad), Err(InviteError::TooLong));
    assert_eq!(parse_invite(&"x".repeat(513)), Err(InviteError::TooLong));
    assert_eq!(
        parse_invite("http://bad\n"),
        Err(InviteError::InvalidCharacter)
    );
    assert_eq!(
        parse_invite("ftp://host:1?x#y"),
        Err(InviteError::WrongScheme)
    );
    assert_eq!(
        parse_invite("strandis://host:7443?fp=#frag"),
        Err(InviteError::Fragment)
    );
    assert_eq!(
        parse_invite(&format!("strandis://-bad:7443/path?fp={FP}")),
        Err(InviteError::InvalidPath)
    );
    assert_eq!(
        parse_invite(&format!("strandis://a@b@c:7443?fp={FP}")),
        Err(InviteError::UserInfo)
    );
    assert_eq!(
        parse_invite(&format!("strandis://host:0?fp={FP}")),
        Err(InviteError::InvalidPort)
    );

    let fp = fingerprint_from_hex(FP);
    assert_eq!(
        format_invite("::1", 7443, &fp).unwrap(),
        format!("strandis://[::1]:7443?fp={FP}")
    );
    assert_eq!(
        format_invite("[::1]", 7443, &fp).unwrap(),
        format!("strandis://[::1]:7443?fp={FP}")
    );
    assert_eq!(
        format_invite("2001:DB8::1", 7443, &fp).unwrap(),
        format!("strandis://[2001:db8::1]:7443?fp={FP}")
    );
    assert_eq!(
        format_invite("Desktop.LAN", 7443, &fp).unwrap(),
        format!("strandis://desktop.lan:7443?fp={FP}")
    );
    assert_eq!(format_invite("host", 0, &fp), Err(InviteError::InvalidPort));
    assert_eq!(format_invite("", 7443, &fp), Err(InviteError::InvalidHost));
    assert_eq!(
        format_invite("-host", 7443, &fp),
        Err(InviteError::InvalidHost)
    );
    assert_eq!(
        format_invite("host_name", 7443, &fp),
        Err(InviteError::InvalidHost)
    );
    assert_eq!(
        format_invite("192.168.001.20", 7443, &fp),
        Err(InviteError::InvalidHost)
    );
    assert_eq!(
        format_invite("host name", 7443, &fp),
        Err(InviteError::InvalidCharacter)
    );
    assert_eq!(
        format_invite("host", 7443, &fp).map(|s| parse_invite(&s).unwrap()),
        Ok(strandis_protocol::Invite {
            host: "host".to_string(),
            port: 7443,
            fp
        })
    );
}
