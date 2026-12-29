//! Session passwords, Argon2id permanent credentials and credential storage.

use crate::error::StrandisError;
use crate::storage::{self, JsonLoad};
use crate::util::random_bytes;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use zeroize::Zeroizing;

const SESSION_ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const SESSION_LEN: usize = 12;
const PERMANENT_FILE: &str = "permanent-password.json";
const ARGON2_MEMORY_KIB: u32 = 65_536;
const ARGON2_ITERATIONS: u32 = 3;
const ARGON2_PARALLELISM: u32 = 1;
const ARGON2_OUTPUT_LEN: usize = 32;

static ARGON2_GATE: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PermanentFile {
    phc: String,
}

/// Generates a 12-character session password from Crockford Base32.
pub fn generate_session_password() -> Result<String, StrandisError> {
    let mut random = [0u8; SESSION_LEN];
    random_bytes(&mut random).map_err(|error| {
        StrandisError::internal(format!("session password generation: {error}"))
    })?;
    let mut raw = String::with_capacity(SESSION_LEN);
    for byte in random {
        raw.push(SESSION_ALPHABET[(byte & 0x1F) as usize] as char);
    }
    Ok(raw)
}

/// Formats a raw 12-character password as `XXXX-XXXX-XXXX`.
pub fn format_session_password(raw: &str) -> String {
    if raw.len() == SESSION_LEN {
        format!("{}-{}-{}", &raw[0..4], &raw[4..8], &raw[8..12])
    } else {
        raw.to_string()
    }
}

/// Normalises user input: strips spaces and hyphens, uppercases ASCII and
/// verifies the Crockford alphabet and length.
pub fn normalize_session_password(input: &str) -> Option<String> {
    let mut out = String::with_capacity(SESSION_LEN);
    for ch in input.chars() {
        if ch == ' ' || ch == '-' {
            continue;
        }
        if !ch.is_ascii() {
            return None;
        }
        let upper = ch.to_ascii_uppercase() as u8;
        if !SESSION_ALPHABET.contains(&upper) {
            return None;
        }
        out.push(upper as char);
        if out.len() > SESSION_LEN {
            return None;
        }
    }
    if out.len() == SESSION_LEN {
        Some(out)
    } else {
        None
    }
}

/// Constant-time comparison of two equal-length byte slices.
pub fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in left.iter().zip(right.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}

/// Compares raw session password `expected` against user input.
pub fn session_password_matches(expected_raw: &str, input: &str) -> bool {
    match normalize_session_password(input) {
        Some(normalized) => constant_time_eq(expected_raw.as_bytes(), normalized.as_bytes()),
        None => false,
    }
}

/// Validates a permanent password: 12..=256 UTF-8 bytes.
pub fn validate_permanent_password(password: &str) -> Result<(), StrandisError> {
    let len = password.len();
    if !(12..=256).contains(&len) {
        return Err(StrandisError::invalid(
            "permanent password must be 12..=256 UTF-8 bytes",
        ));
    }
    Ok(())
}

fn argon2_instance() -> Result<Argon2<'static>, StrandisError> {
    let params = Params::new(
        ARGON2_MEMORY_KIB,
        ARGON2_ITERATIONS,
        ARGON2_PARALLELISM,
        Some(ARGON2_OUTPUT_LEN),
    )
    .map_err(|error| StrandisError::internal(format!("argon2 parameters: {error}")))?;
    Ok(Argon2::new(Algorithm::Argon2id, Version::V0x13, params))
}

/// Hashes a permanent password into an Argon2id v19 PHC string.
pub async fn hash_password(password: String) -> Result<String, StrandisError> {
    let permit = ARGON2_GATE
        .acquire()
        .await
        .map_err(|_| StrandisError::internal("argon2 semaphore closed"))?;
    let instance = argon2_instance()?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let secret = Zeroizing::new(password.into_bytes());
        let mut salt_bytes = [0u8; 16];
        random_bytes(&mut salt_bytes)
            .map_err(|error| StrandisError::internal(format!("salt generation: {error}")))?;
        let salt = SaltString::encode_b64(&salt_bytes)
            .map_err(|error| StrandisError::internal(format!("salt encoding: {error}")))?;
        instance
            .hash_password(secret.as_slice(), &salt)
            .map(|hash| hash.to_string())
            .map_err(|error| StrandisError::internal(format!("password hashing failed: {error}")))
    })
    .await
    .map_err(|error| StrandisError::internal(format!("password hashing task: {error}")))?
}

/// Verifies a password against a stored PHC string.
pub async fn verify_password(phc: String, password: String) -> Result<bool, StrandisError> {
    let permit = ARGON2_GATE
        .acquire()
        .await
        .map_err(|_| StrandisError::internal("argon2 semaphore closed"))?;
    let instance = argon2_instance()?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let parsed = PasswordHash::new(&phc).map_err(|error| {
            StrandisError::internal(format!("stored credential invalid: {error}"))
        })?;
        let secret = Zeroizing::new(password.into_bytes());
        match instance.verify_password(secret.as_slice(), &parsed) {
            Ok(()) => Ok(true),
            Err(argon2::password_hash::Error::Password) => Ok(false),
            Err(error) => Err(StrandisError::internal(format!(
                "password verification failed: {error}"
            ))),
        }
    })
    .await
    .map_err(|error| StrandisError::internal(format!("password verification task: {error}")))?
}

fn permanent_path(data_dir: &Path) -> PathBuf {
    data_dir.join(PERMANENT_FILE)
}

/// Reads the stored PHC string. Corrupt files are an error (fail closed).
pub fn read_permanent_phc(data_dir: &Path) -> Result<Option<String>, String> {
    match storage::read_json_file::<PermanentFile>(&permanent_path(data_dir)) {
        JsonLoad::Missing => Ok(None),
        JsonLoad::Valid(file) => {
            if file.phc.is_empty() {
                return Err("permanent credential file contains an empty hash".to_string());
            }
            Ok(Some(file.phc))
        }
        JsonLoad::Corrupt(detail) => Err(format!("permanent credential file is corrupt: {detail}")),
    }
}

/// Returns whether a syntactically valid permanent credential is configured.
pub fn has_permanent_password(data_dir: &Path) -> bool {
    match read_permanent_phc(data_dir) {
        Ok(Some(phc)) => PasswordHash::new(&phc).is_ok(),
        _ => false,
    }
}

/// Persists a PHC string atomically.
pub fn write_permanent_phc(data_dir: &Path, phc: String) -> Result<(), StrandisError> {
    storage::write_json_atomic(&permanent_path(data_dir), &PermanentFile { phc })
        .map_err(|error| StrandisError::internal(format!("unable to store credential: {error}")))
}

/// Removes the stored permanent credential if present.
pub fn clear_permanent_phc(data_dir: &Path) -> Result<(), StrandisError> {
    storage::remove_file_if_exists(&permanent_path(data_dir))
        .map_err(|error| StrandisError::internal(format!("unable to clear credential: {error}")))
}
