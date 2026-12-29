//! Unit tests for the GitHub Releases update commands.

use super::*;

#[test]
fn endpoint_matches_github_latest_manifest() {
    let url = endpoint_for_repository("MerinHolt/Strandis").expect("valid repository");
    assert_eq!(
        url.as_str(),
        "https://github.com/MerinHolt/Strandis/releases/latest/download/latest.json"
    );
}

#[test]
fn endpoint_trims_surrounding_whitespace() {
    let url = endpoint_for_repository("  MerinHolt/Strandis  ").expect("trimmed");
    assert_eq!(
        url.as_str(),
        "https://github.com/MerinHolt/Strandis/releases/latest/download/latest.json"
    );
}

#[test]
fn invalid_repositories_are_rejected() {
    for candidate in [
        "",
        "   ",
        "MerinHolt",
        "MerinHolt/Strandis/extra",
        "MerinHolt/Strand is",
        "MerinHolt/../secret",
        "../Strandis",
        "MerinHolt/",
        "/Strandis",
    ] {
        let error = endpoint_for_repository(candidate).expect_err(candidate);
        assert_eq!(error.code, CODE_CHECK_FAILED);
        assert!(error
            .message
            .starts_with("Could not check GitHub releases for updates: "));
    }
}

#[test]
fn error_codes_match_frontend_contract() {
    let check = check_error("network down");
    assert_eq!(check.code, "updateCheckFailed");
    assert_eq!(
        check.message,
        "Could not check GitHub releases for updates: network down"
    );

    let install = install_error("bad signature");
    assert_eq!(install.code, "updateInstallFailed");
    assert!(install.message.contains("bad signature"));

    let missing = no_update_error();
    assert_eq!(missing.code, "updateInstallFailed");
    assert_eq!(missing.message, "No update is available.");
}

#[test]
fn error_detail_is_bounded_and_single_line() {
    let long = format!("line one\nline two {}", "x".repeat(500));
    let detail = error_detail(&long);
    assert!(!detail.contains('\n'));
    assert!(detail.ends_with("..."));
    assert_eq!(detail.chars().count(), MAX_DETAIL_CHARS + 3);
    assert_eq!(error_detail("   \n\t "), "unknown error");
}

#[test]
fn update_info_serializes_camel_case() {
    let info = build_info("0.1.0".to_string(), "MerinHolt/Strandis".to_string(), None);
    let value = serde_json::to_value(&info).expect("serialize info");
    assert_eq!(value["currentVersion"], "0.1.0");
    assert_eq!(value["latestVersion"], "0.1.0");
    assert_eq!(value["available"], false);
    assert!(value["notes"].is_null());
    assert!(value["publishedAt"].is_null());
    assert_eq!(value["repository"], "MerinHolt/Strandis");
}

#[test]
fn progress_payload_serializes_camel_case() {
    let payload = UpdateProgress {
        downloaded_bytes: 2048,
        total_bytes: None,
    };
    let value = serde_json::to_value(&payload).expect("serialize progress");
    assert_eq!(value["downloadedBytes"], 2048);
    assert!(value["totalBytes"].is_null());
}

#[test]
fn progress_event_name_matches_renderer_contract() {
    assert_eq!(PROGRESS_EVENT, "strandis://update-progress");
}
