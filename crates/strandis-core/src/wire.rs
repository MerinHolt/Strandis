//! Renderer-facing input, notification and event envelope types.

use serde::{Deserialize, Serialize};
use strandis_protocol as protocol;

/// Pointer button names accepted by the renderer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PointerButtonKind {
    Left,
    Right,
    Middle,
}

impl PointerButtonKind {
    pub fn to_protocol(self) -> protocol::PointerButton {
        match self {
            PointerButtonKind::Left => protocol::PointerButton::Left,
            PointerButtonKind::Right => protocol::PointerButton::Right,
            PointerButtonKind::Middle => protocol::PointerButton::Middle,
        }
    }
}

/// Key action names accepted by the renderer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum KeyActionKind {
    Down,
    Up,
}

impl KeyActionKind {
    pub fn to_protocol(self) -> protocol::KeyAction {
        match self {
            KeyActionKind::Down => protocol::KeyAction::Down,
            KeyActionKind::Up => protocol::KeyAction::Up,
        }
    }
}

/// Input event DTO matching the renderer's tagged JSON shape.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event")]
pub enum InputEvent {
    #[serde(rename = "pointerMove")]
    PointerMove { x: u16, y: u16 },
    #[serde(rename = "pointerButton")]
    PointerButton {
        x: u16,
        y: u16,
        button: PointerButtonKind,
        pressed: bool,
    },
    #[serde(rename = "wheel")]
    Wheel {
        x: u16,
        y: u16,
        #[serde(rename = "deltaX")]
        delta_x: i16,
        #[serde(rename = "deltaY")]
        delta_y: i16,
    },
    #[serde(rename = "key")]
    Key { code: String, action: KeyActionKind },
    #[serde(rename = "text")]
    Text { text: String },
}

/// Notification severity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NotificationLevel {
    Info,
    Warn,
    Error,
}

/// Notification event payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationPayload {
    pub level: NotificationLevel,
    pub message: String,
}

/// Event envelope emitted on the core event broadcast channel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EventEnvelope {
    pub v: u8,
    pub seq: u64,
    pub ts: u64,
    #[serde(rename = "sessionId")]
    pub session_id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub payload: serde_json::Value,
}
