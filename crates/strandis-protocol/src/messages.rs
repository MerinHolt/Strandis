//! Wire message data types for Strandis protocol v1.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientMessage {
    Auth(AuthMessage),
    ConfigureStream(StreamRequest),
    StreamStats(StreamStats),
    Input(Vec<InputEvent>),
    Ping { id: u32, client_time_ms: u64 },
    Bye,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ServerMessage {
    Hello(Hello),
    ApprovalPending,
    AuthOk(AuthOk),
    AuthErr(AuthErr),
    StreamState(StreamState),
    PermissionUpdate(Permissions),
    Pong { id: u32, client_time_ms: u64 },
    Error(ErrorMessage),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hello {
    pub protocol_version: u32,
    pub host_name: String,
    pub auth_mode: AuthMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthMode {
    Password,
    Approval,
}

impl AuthMode {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            AuthMode::Password => "password",
            AuthMode::Approval => "approval",
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        match text {
            "password" => Some(AuthMode::Password),
            "approval" => Some(AuthMode::Approval),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthMessage {
    pub protocol_version: u32,
    pub client_name: String,
    pub password: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthOk {
    pub protocol_version: u32,
    pub session_id: u32,
    pub permissions: Permissions,
    pub stream: StreamRequest,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthErr {
    pub code: AuthErrCode,
    pub message: Option<String>,
    pub retry_after_ms: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthErrCode {
    UnsupportedVersion,
    Busy,
    Locked,
    InvalidCredentials,
    ApprovalDenied,
    ProtocolError,
    InternalError,
    Timeout,
}

impl AuthErrCode {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            AuthErrCode::UnsupportedVersion => "unsupportedVersion",
            AuthErrCode::Busy => "busy",
            AuthErrCode::Locked => "locked",
            AuthErrCode::InvalidCredentials => "invalidCredentials",
            AuthErrCode::ApprovalDenied => "approvalDenied",
            AuthErrCode::ProtocolError => "protocolError",
            AuthErrCode::InternalError => "internalError",
            AuthErrCode::Timeout => "timeout",
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "unsupportedVersion" => AuthErrCode::UnsupportedVersion,
            "busy" => AuthErrCode::Busy,
            "locked" => AuthErrCode::Locked,
            "invalidCredentials" => AuthErrCode::InvalidCredentials,
            "approvalDenied" => AuthErrCode::ApprovalDenied,
            "protocolError" => AuthErrCode::ProtocolError,
            "internalError" => AuthErrCode::InternalError,
            "timeout" => AuthErrCode::Timeout,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Permissions {
    pub control: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamRequest {
    pub max_width: u16,
    pub max_fps: u8,
    pub quality: u8,
}

impl Default for StreamRequest {
    fn default() -> Self {
        Self {
            max_width: 1600,
            max_fps: 15,
            quality: 55,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamEffective {
    pub width: u16,
    pub height: u16,
    pub fps: u8,
    pub quality: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamStateKind {
    Running,
    Paused,
    Stopped,
    Error,
}

impl StreamStateKind {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            StreamStateKind::Running => "running",
            StreamStateKind::Paused => "paused",
            StreamStateKind::Stopped => "stopped",
            StreamStateKind::Error => "error",
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "running" => StreamStateKind::Running,
            "paused" => StreamStateKind::Paused,
            "stopped" => StreamStateKind::Stopped,
            "error" => StreamStateKind::Error,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamState {
    pub state: StreamStateKind,
    pub requested: StreamRequest,
    pub effective: StreamEffective,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamStats {
    pub frames_received: u64,
    pub frames_dropped: u64,
    pub bytes_received: u64,
    pub decode_ms_avg: u32,
    pub rtt_ms: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorMessage {
    pub code: ErrorCode,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    ProtocolError,
    PermissionDenied,
    InternalError,
}

impl ErrorCode {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            ErrorCode::ProtocolError => "protocolError",
            ErrorCode::PermissionDenied => "permissionDenied",
            ErrorCode::InternalError => "internalError",
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "protocolError" => ErrorCode::ProtocolError,
            "permissionDenied" => ErrorCode::PermissionDenied,
            "internalError" => ErrorCode::InternalError,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputEvent {
    PointerMove {
        x: u16,
        y: u16,
    },
    PointerButton {
        x: u16,
        y: u16,
        button: PointerButton,
        pressed: bool,
    },
    Wheel {
        x: u16,
        y: u16,
        delta_x: i16,
        delta_y: i16,
    },
    Key {
        code: String,
        action: KeyAction,
    },
    Text {
        text: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerButton {
    Left,
    Right,
    Middle,
}

impl PointerButton {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            PointerButton::Left => "left",
            PointerButton::Right => "right",
            PointerButton::Middle => "middle",
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "left" => PointerButton::Left,
            "right" => PointerButton::Right,
            "middle" => PointerButton::Middle,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyAction {
    Down,
    Up,
}

impl KeyAction {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            KeyAction::Down => "down",
            KeyAction::Up => "up",
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "down" => KeyAction::Down,
            "up" => KeyAction::Up,
            _ => return None,
        })
    }
}

/// Message `type` strings defined by v1 (both directions).
pub(crate) const KNOWN_MESSAGE_TYPES: [&str; 14] = [
    "auth",
    "configureStream",
    "streamStats",
    "input",
    "ping",
    "bye",
    "hello",
    "approvalPending",
    "authOk",
    "authErr",
    "streamState",
    "permissionUpdate",
    "pong",
    "error",
];

pub(crate) fn is_known_message_type(name: &str) -> bool {
    KNOWN_MESSAGE_TYPES.contains(&name)
}
