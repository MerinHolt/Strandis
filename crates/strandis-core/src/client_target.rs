//! Client connection target resolution, shared status builders and history helpers.

use crate::client_common::{
    client_name_for, push_client_history, status_for_stage, ClientInfo, Stage,
};
use crate::error::StrandisError;
use crate::history;
use crate::state::{lock_client, publish_client_status, push_history, Inner};
use crate::types::{
    ClientError, ClientPermissions, ClientPhase, ClientStatus, HistoryDirection, HistoryResult,
    HostAuthMode, SavedHost, StreamConfig,
};
use crate::util::{format_host_port, normalize_host_literal, validate_port};
use std::sync::Arc;
use strandis_protocol as protocol;

/// Validated connection destination and optional known pin.
#[derive(Debug, Clone)]
pub(crate) struct ClientTarget {
    pub host: String,
    pub port: u16,
    pub label: Option<String>,
    pub saved_host_id: Option<String>,
    pub destination: String,
    pub known_pin: Option<[u8; 32]>,
    pub known_pin_hex: Option<String>,
    pub known_safety_code: Option<String>,
    pub saved_pin: bool,
}

fn clean_label(raw: &str) -> Option<String> {
    let cleaned: String = raw.chars().filter(|ch| !ch.is_control()).take(80).collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn endpoint_matches(entry: &SavedHost, host: &str, port: u16) -> bool {
    entry.host.eq_ignore_ascii_case(host) && entry.port == port
}

impl ClientTarget {
    /// Validates connection arguments and resolves the effective pin.
    pub(crate) fn resolve(
        inner: &Inner,
        host_raw: &str,
        port: u16,
        pin: Option<String>,
        saved_host_id: Option<String>,
        label: Option<String>,
    ) -> Result<Self, StrandisError> {
        let host = normalize_host_literal(host_raw);
        if host.is_empty() {
            return Err(StrandisError::invalid("host must not be empty"));
        }
        if host.len() > 255 {
            return Err(StrandisError::invalid("host is too long"));
        }
        if host.chars().any(|ch| ch.is_control() || ch.is_whitespace()) {
            return Err(StrandisError::invalid(
                "host must not contain whitespace or control characters",
            ));
        }
        validate_port(port).map_err(StrandisError::invalid)?;

        let explicit_pin = match pin {
            Some(raw) => {
                let parsed = protocol::parse_pin_strict(raw.trim()).map_err(|_| {
                    StrandisError::invalid("pin must be 64 lowercase hex characters")
                })?;
                Some(parsed)
            }
            None => None,
        };

        let hosts = inner.hosts.list();
        let saved = saved_host_id
            .as_ref()
            .and_then(|id| {
                hosts
                    .iter()
                    .find(|entry| entry.id == *id && endpoint_matches(entry, &host, port))
            })
            .or_else(|| {
                hosts
                    .iter()
                    .find(|entry| endpoint_matches(entry, &host, port))
            });

        let mut resolved_label = label.as_deref().and_then(clean_label);
        if resolved_label.is_none() {
            if let Some(entry) = saved {
                resolved_label = clean_label(&entry.label);
            }
        }

        let stored_pin = saved.and_then(|entry| {
            let text = entry.pin.trim();
            if text.is_empty() {
                None
            } else {
                protocol::parse_pin_strict(text).ok()
            }
        });

        if let (Some(explicit), Some(stored)) = (explicit_pin, stored_pin) {
            if explicit != stored {
                return Err(StrandisError::new(
                    "pinMismatch",
                    "provided pin does not match the saved host pin",
                ));
            }
        }

        let saved_pin = stored_pin.is_some();
        let known_pin = explicit_pin.or(stored_pin);
        let destination = format_host_port(&host, port);
        let known_pin_hex = known_pin.as_ref().map(protocol::format_pin);
        let known_safety_code = known_pin.as_ref().map(protocol::safety_code);
        Ok(Self {
            host,
            port,
            label: resolved_label,
            saved_host_id: saved.map(|entry| entry.id.clone()),
            destination,
            known_pin,
            known_pin_hex,
            known_safety_code,
            saved_pin,
        })
    }

    /// Builds a status snapshot before `hello` has been received.
    pub(crate) fn base_status(&self, phase: ClientPhase) -> ClientStatus {
        ClientStatus {
            phase,
            host: Some(self.host.clone()),
            port: Some(self.port),
            label: self.label.clone(),
            saved_host_id: self.saved_host_id.clone(),
            auth_mode: None,
            pin: self.known_pin_hex.clone(),
            safety_code: self.known_safety_code.clone(),
            destination: Some(self.destination.clone()),
            trusted_pin: self.saved_pin,
            ..ClientStatus::default()
        }
    }

    /// Builds a terminal error snapshot before `hello` has been received.
    pub(crate) fn error_before_hello(&self, code: &str, message: &str) -> ClientStatus {
        let mut status = self.base_status(ClientPhase::Error);
        status.approval_pending = false;
        status.error = Some(ClientError {
            code: code.to_string(),
            message: message.to_string(),
            retry_after_ms: None,
        });
        status
    }

    /// Builds the full connection identity once the TLS pin and auth mode are known.
    pub(crate) fn info(
        &self,
        pin: [u8; 32],
        auth_mode: HostAuthMode,
        trusted_pin: bool,
    ) -> ClientInfo {
        ClientInfo {
            host: self.host.clone(),
            port: self.port,
            label: self.label.clone(),
            saved_host_id: self.saved_host_id.clone(),
            destination: self.destination.clone(),
            client_name: client_name_for(self.label.as_deref()),
            auth_mode,
            pin_hex: protocol::format_pin(&pin),
            safety_code: protocol::safety_code(&pin),
            trusted_pin,
        }
    }

    /// Appends a controlled-connection history entry for a pre-`hello` outcome.
    pub(crate) fn push_history(
        &self,
        inner: &Arc<Inner>,
        result: HistoryResult,
        detail: Option<String>,
    ) {
        push_target_history(
            inner,
            &self.destination,
            &self.host,
            self.port,
            result,
            detail,
        );
    }
}

/// Appends a controlled-connection history entry from raw target fields.
pub(crate) fn push_target_history(
    inner: &Arc<Inner>,
    destination: &str,
    host: &str,
    port: u16,
    result: HistoryResult,
    detail: Option<String>,
) {
    let entry = history::make_entry(
        HistoryDirection::Controlled,
        destination.to_string(),
        host.to_string(),
        port,
        result,
        detail.map(|text| text.chars().take(200).collect()),
    );
    push_history(inner, entry);
}

/// Publishes the Active status, marks the saved host connected and records history.
pub(crate) fn enter_active(
    inner: &Arc<Inner>,
    info: &ClientInfo,
    auth_ok: &protocol::AuthOk,
) -> ClientStatus {
    let mut status = status_for_stage(info, Stage::Active);
    status.permissions = Some(ClientPermissions {
        control: auth_ok.permissions.control,
    });
    status.session_id = Some(auth_ok.session_id);
    status.stream = Some(StreamConfig::from_protocol(auth_ok.stream));
    status.approval_pending = false;
    let status = publish_client_status(inner, status);
    inner.hosts.mark_connected(
        info.saved_host_id.as_deref(),
        &info.host,
        info.port,
        &crate::util::now_rfc3339(),
    );
    push_client_history(inner, info, HistoryResult::Connected, None);
    status
}

/// Removes the session handle when it belongs to `generation`.
pub(crate) fn clear_session(inner: &Arc<Inner>, generation: u64) {
    let mut state = lock_client(inner);
    if state
        .session
        .as_ref()
        .map(|handle| handle.generation == generation)
        == Some(true)
    {
        state.session = None;
    }
}

/// Returns a live session handle, dropping stale closed handles.
pub(crate) fn live_session(inner: &Arc<Inner>) -> Option<crate::state::ClientSessionHandle> {
    let mut state = lock_client(inner);
    if let Some(handle) = state.session.as_ref() {
        if handle.tx.is_closed() {
            state.session = None;
            return None;
        }
        return Some(handle.clone());
    }
    None
}
