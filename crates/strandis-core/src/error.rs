//! Typed error surface returned by the public core API.

use serde::{Deserialize, Serialize};
use std::fmt;

/// Error returned by every fallible public operation of `strandis-core`.
///
/// `code` is a stable machine-readable identifier, `message` is diagnostic
/// text that never contains secrets, and `retry_after_ms` is present for
/// limiter rejections.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StrandisError {
    pub code: String,
    pub message: String,
    #[serde(rename = "retryAfterMs", skip_serializing_if = "Option::is_none")]
    pub retry_after_ms: Option<u32>,
}

impl StrandisError {
    /// Creates an error without a retry hint.
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            retry_after_ms: None,
        }
    }

    /// Creates an error with a millisecond retry hint.
    pub fn with_retry_after(
        code: impl Into<String>,
        message: impl Into<String>,
        retry_after_ms: u32,
    ) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            retry_after_ms: Some(retry_after_ms),
        }
    }

    /// Invalid caller-supplied argument.
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new("invalidInput", message)
    }

    /// Internal failure not caused by caller input.
    pub fn internal(message: impl Into<String>) -> Self {
        Self::new("internalError", message)
    }

    /// Operations that require a different lifecycle state.
    pub fn invalid_state(message: impl Into<String>) -> Self {
        Self::new("invalidState", message)
    }
}

impl fmt::Display for StrandisError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for StrandisError {}
