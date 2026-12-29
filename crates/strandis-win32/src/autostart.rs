//! Per-user autostart registration under the Windows `Run` registry key.

use std::io::ErrorKind;
use std::path::Path;
use winreg::enums::{HKEY_CURRENT_USER, KEY_SET_VALUE, REG_SZ};
use winreg::RegKey;

const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "Strandis";

/// Quotes an executable path for the `Run` registry command line.
pub fn format_autostart_command(exe_path: &Path) -> Result<String, String> {
    let text = exe_path
        .to_str()
        .ok_or_else(|| "autostart executable path is not valid UTF-8".to_string())?;
    if text.trim().is_empty() {
        return Err("autostart executable path is empty".to_string());
    }
    if text.contains('"') {
        return Err("autostart executable path contains a double quote".to_string());
    }
    Ok(format!("\"{text}\""))
}

/// Reads whether the `Strandis` autostart value points to the current executable.
///
/// The stored REG_SZ command must match the quoted path of
/// `std::env::current_exe()`. Comparison is case-insensitive because Windows
/// paths are case-insensitive; any other path or value type yields `Ok(false)`.
pub fn autostart_enabled() -> Result<bool, String> {
    let exe_path = std::env::current_exe()
        .map_err(|error| format!("unable to resolve current executable path: {error}"))?;
    let expected = format_autostart_command(&exe_path)?;
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = match hkcu.open_subkey(RUN_SUBKEY) {
        Ok(key) => key,
        Err(error) if is_missing(&error) => return Ok(false),
        Err(error) => return Err(format!("unable to open autostart registry key: {error}")),
    };
    let raw = match key.get_raw_value(VALUE_NAME) {
        Ok(raw) => raw,
        Err(error) if is_missing(&error) => return Ok(false),
        Err(error) => return Err(format!("unable to read autostart registry value: {error}")),
    };
    if raw.vtype != REG_SZ {
        return Ok(false);
    }
    let Some(stored) = decode_reg_sz(&raw.bytes) else {
        return Ok(false);
    };
    Ok(stored_value_matches(&stored, &expected))
}

/// Compares a stored autostart command with the expected one, ignoring case.
///
/// Whitespace and path differences are not normalized: trailing spaces or a
/// different executable path are mismatches. Empty values never match.
fn stored_value_matches(stored: &str, expected: &str) -> bool {
    if stored.is_empty() || expected.is_empty() {
        return false;
    }
    stored.to_lowercase() == expected.to_lowercase()
}

fn decode_reg_sz(bytes: &[u8]) -> Option<String> {
    if !bytes.len().is_multiple_of(2) {
        return None;
    }
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    let text = String::from_utf16_lossy(&units);
    Some(text.trim_end_matches('\0').to_string())
}

/// Enables or disables per-user autostart for the current executable.
///
/// Enabling writes the quoted executable path to the `Run` value and returns
/// `Ok(true)`. Disabling removes the value when present and returns `Ok(false)`.
pub fn set_autostart(enabled: bool) -> Result<bool, String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    if enabled {
        let exe_path = std::env::current_exe()
            .map_err(|error| format!("unable to resolve current executable path: {error}"))?;
        let command = format_autostart_command(&exe_path)?;
        let (key, _) = hkcu.create_subkey(RUN_SUBKEY).map_err(|error| {
            format!("unable to open autostart registry key for writing: {error}")
        })?;
        key.set_value(VALUE_NAME, &command)
            .map_err(|error| format!("unable to write autostart registry value: {error}"))?;
        return Ok(true);
    }
    let key = match hkcu.open_subkey_with_flags(RUN_SUBKEY, KEY_SET_VALUE) {
        Ok(key) => key,
        Err(error) if is_missing(&error) => return Ok(false),
        Err(error) => {
            return Err(format!(
                "unable to open autostart registry key for removal: {error}"
            ))
        }
    };
    match key.delete_value(VALUE_NAME) {
        Ok(()) => Ok(false),
        Err(error) if is_missing(&error) => Ok(false),
        Err(error) => Err(format!(
            "unable to delete autostart registry value: {error}"
        )),
    }
}

fn is_missing(error: &std::io::Error) -> bool {
    error.kind() == ErrorKind::NotFound || error.raw_os_error() == Some(2)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn command_quotes_path_with_spaces() {
        let path = PathBuf::from(r"C:\Program Files\Strandis\Strandis.exe");
        let command = format_autostart_command(&path).expect("format command");
        assert_eq!(command, r#""C:\Program Files\Strandis\Strandis.exe""#);
    }

    #[test]
    fn command_rejects_empty_path() {
        let error = format_autostart_command(Path::new("")).expect_err("empty path rejected");
        assert!(error.contains("empty"));
        let blank = format_autostart_command(Path::new("   ")).expect_err("blank path rejected");
        assert!(blank.contains("empty"));
    }

    #[test]
    fn command_rejects_embedded_quote() {
        let error = format_autostart_command(Path::new(r#"C:\Bad"Path\Strandis.exe"#))
            .expect_err("quote rejected");
        assert!(error.contains("quote"));
    }

    #[test]
    fn stored_value_matches_exact_and_case_insensitive_paths() {
        let expected = r#""C:\Program Files\Strandis\Strandis.exe""#;
        assert!(stored_value_matches(expected, expected));
        assert!(stored_value_matches(
            r#""c:\program files\strandis\strandis.EXE""#,
            expected
        ));
    }

    #[test]
    fn stored_value_rejects_different_paths_trailing_spaces_and_missing() {
        let expected = r#""C:\Program Files\Strandis\Strandis.exe""#;
        assert!(!stored_value_matches(
            r#""C:\Other\Strandis.exe""#,
            expected
        ));
        assert!(!stored_value_matches(&format!("{expected} "), expected));
        assert!(!stored_value_matches(&format!(" {expected}"), expected));
        assert!(!stored_value_matches("", expected));
        assert!(!stored_value_matches(expected, ""));
    }

    #[test]
    fn decode_reg_sz_trims_nul_terminator() {
        let mut bytes = Vec::new();
        for unit in r#""C:\Strandis.exe""#.encode_utf16() {
            bytes.extend_from_slice(&unit.to_le_bytes());
        }
        bytes.extend_from_slice(&[0, 0]);
        let decoded = decode_reg_sz(&bytes).expect("decode REG_SZ");
        assert_eq!(decoded, r#""C:\Strandis.exe""#);
        assert!(decode_reg_sz(&[1, 2, 3]).is_none());
    }
}
