//! Serde data-transfer types shared with the Tauri shell (camelCase wire).

use serde::{Deserialize, Serialize};
use std::sync::Arc;
use strandis_protocol as protocol;

/// Callback receiving one `[8-byte LE u64 unix micros][JPEG]` video message.
pub type VideoSink = Arc<dyn Fn(Vec<u8>) + Send + Sync>;

/// Protocol-level auth mode announced in `hello`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HostAuthMode {
    Password,
    Approval,
}

impl HostAuthMode {
    pub fn as_str(self) -> &'static str {
        match self {
            HostAuthMode::Password => "password",
            HostAuthMode::Approval => "approval",
        }
    }

    pub fn to_protocol(self) -> protocol::AuthMode {
        match self {
            HostAuthMode::Password => protocol::AuthMode::Password,
            HostAuthMode::Approval => protocol::AuthMode::Approval,
        }
    }

    pub fn from_protocol(mode: protocol::AuthMode) -> Self {
        match mode {
            protocol::AuthMode::Password => HostAuthMode::Password,
            protocol::AuthMode::Approval => HostAuthMode::Approval,
        }
    }
}

/// Configured host password mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PasswordMode {
    Session,
    Permanent,
    Approval,
}

impl PasswordMode {
    pub fn auth_mode(self) -> HostAuthMode {
        match self {
            PasswordMode::Approval => HostAuthMode::Approval,
            PasswordMode::Session | PasswordMode::Permanent => HostAuthMode::Password,
        }
    }
}

/// Persisted host settings with the derived permanent-password flag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub host_name: String,
    pub port: u16,
    pub password_mode: PasswordMode,
    pub permanent_password_configured: bool,
    #[serde(default = "crate::settings::default_prevent_sleep")]
    pub prevent_sleep: bool,
}

/// Saved host entry with a pinned certificate fingerprint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SavedHost {
    pub id: String,
    pub label: String,
    pub host: String,
    pub port: u16,
    pub pin: String,
    pub safety_code: String,
    pub last_connected_at: Option<String>,
}

/// History entry direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HistoryDirection {
    Hosted,
    Controlled,
}

/// History entry result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HistoryResult {
    Connected,
    AuthFailed,
    Disconnected,
    Error,
}

/// One persisted connection history record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub id: String,
    pub timestamp: String,
    pub direction: HistoryDirection,
    pub peer: String,
    pub host: String,
    pub port: u16,
    pub result: HistoryResult,
    pub detail: Option<String>,
}

/// Limiter snapshot embedded in `HostStatus`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LimiterStatus {
    pub failures: u32,
    pub locked: bool,
    pub retry_after_ms: u32,
    pub persistent_error: Option<String>,
}

/// Pending approval prompt embedded in `HostStatus`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingApproval {
    pub request_id: String,
    pub client_name: String,
    pub remote_address: String,
}

/// Host status snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostStatus {
    pub running: bool,
    pub port: u16,
    pub host_name: String,
    pub auth_mode: HostAuthMode,
    pub addresses: Vec<String>,
    pub invite: Option<String>,
    pub pin: Option<String>,
    pub safety_code: Option<String>,
    pub session_password: Option<String>,
    pub control: bool,
    pub paused: bool,
    pub controller_name: Option<String>,
    pub session_id: Option<u32>,
    pub pending_approval: Option<PendingApproval>,
    pub limiter: LimiterStatus,
    pub error: Option<String>,
}

/// Network adapter summary for diagnostics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkAdapter {
    pub name: String,
    pub description: String,
    pub ipv4: Vec<String>,
    pub gateways: Vec<String>,
    pub is_up: bool,
    pub is_tun_like: bool,
}

/// Network diagnostics snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkDiagnostics {
    pub adapters: Vec<NetworkAdapter>,
    pub default_route_is_tun: bool,
    pub warning: Option<String>,
}

/// Client lifecycle phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ClientPhase {
    Disconnected,
    Connecting,
    AwaitingTrust,
    AwaitingPassword,
    Authenticating,
    AwaitingApproval,
    Active,
    Error,
}

impl ClientPhase {
    pub fn as_str(self) -> &'static str {
        match self {
            ClientPhase::Disconnected => "disconnected",
            ClientPhase::Connecting => "connecting",
            ClientPhase::AwaitingTrust => "awaitingTrust",
            ClientPhase::AwaitingPassword => "awaitingPassword",
            ClientPhase::Authenticating => "authenticating",
            ClientPhase::AwaitingApproval => "awaitingApproval",
            ClientPhase::Active => "active",
            ClientPhase::Error => "error",
        }
    }
}

/// Client permissions payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientPermissions {
    pub control: bool,
}

/// Stream request configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamConfig {
    pub max_width: u16,
    pub max_fps: u8,
    pub quality: u8,
}

impl Default for StreamConfig {
    fn default() -> Self {
        Self {
            max_width: 1600,
            max_fps: 15,
            quality: 55,
        }
    }
}

impl StreamConfig {
    /// Validates the `configureStream` request ranges.
    pub fn validate(&self) -> Result<(), String> {
        if !(640..=2560).contains(&self.max_width) || !self.max_width.is_multiple_of(2) {
            return Err("maxWidth must be an even integer in 640..=2560".to_string());
        }
        if !(5..=24).contains(&self.max_fps) {
            return Err("maxFps must be in 5..=24".to_string());
        }
        if !(40..=85).contains(&self.quality) {
            return Err("quality must be in 40..=85".to_string());
        }
        Ok(())
    }

    pub fn from_protocol(request: protocol::StreamRequest) -> Self {
        Self {
            max_width: request.max_width,
            max_fps: request.max_fps,
            quality: request.quality,
        }
    }

    pub fn to_protocol(self) -> protocol::StreamRequest {
        protocol::StreamRequest {
            max_width: self.max_width,
            max_fps: self.max_fps,
            quality: self.quality,
        }
    }
}

/// Effective stream settings reported by the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EffectiveStream {
    pub width: u16,
    pub height: u16,
    pub fps: u8,
    pub quality: u8,
}

impl EffectiveStream {
    pub fn from_protocol(effective: protocol::StreamEffective) -> Self {
        Self {
            width: effective.width,
            height: effective.height,
            fps: effective.fps,
            quality: effective.quality,
        }
    }

    pub fn to_protocol(self) -> protocol::StreamEffective {
        protocol::StreamEffective {
            width: self.width,
            height: self.height,
            fps: self.fps,
            quality: self.quality,
        }
    }
}

/// Client stream state name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StreamStateName {
    Running,
    Paused,
    Stopped,
    Error,
}

impl StreamStateName {
    pub fn as_str(self) -> &'static str {
        match self {
            StreamStateName::Running => "running",
            StreamStateName::Paused => "paused",
            StreamStateName::Stopped => "stopped",
            StreamStateName::Error => "error",
        }
    }

    pub fn from_protocol(kind: protocol::StreamStateKind) -> Self {
        match kind {
            protocol::StreamStateKind::Running => StreamStateName::Running,
            protocol::StreamStateKind::Paused => StreamStateName::Paused,
            protocol::StreamStateKind::Stopped => StreamStateName::Stopped,
            protocol::StreamStateKind::Error => StreamStateName::Error,
        }
    }
}

/// Client-side error payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientError {
    pub code: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_after_ms: Option<u32>,
}

/// Client status snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientStatus {
    pub phase: ClientPhase,
    pub host: Option<String>,
    pub port: Option<u16>,
    pub label: Option<String>,
    pub saved_host_id: Option<String>,
    pub auth_mode: Option<HostAuthMode>,
    pub pin: Option<String>,
    pub safety_code: Option<String>,
    pub destination: Option<String>,
    pub trusted_pin: bool,
    pub permissions: Option<ClientPermissions>,
    pub session_id: Option<u32>,
    pub stream: Option<StreamConfig>,
    pub effective: Option<EffectiveStream>,
    pub stream_state: Option<StreamStateName>,
    pub stream_reason: Option<String>,
    pub error: Option<ClientError>,
    pub approval_pending: bool,
}

impl Default for ClientStatus {
    fn default() -> Self {
        Self {
            phase: ClientPhase::Disconnected,
            host: None,
            port: None,
            label: None,
            saved_host_id: None,
            auth_mode: None,
            pin: None,
            safety_code: None,
            destination: None,
            trusted_pin: false,
            permissions: None,
            session_id: None,
            stream: None,
            effective: None,
            stream_state: None,
            stream_reason: None,
            error: None,
            approval_pending: false,
        }
    }
}

pub use crate::wire::{
    EventEnvelope, InputEvent, KeyActionKind, NotificationLevel, NotificationPayload,
    PointerButtonKind,
};
