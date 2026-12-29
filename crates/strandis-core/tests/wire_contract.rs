//! IPC JSON contract tests mirroring the shapes declared in `desktop/src/api.ts`.

use serde_json::{json, Value};
use strandis_core::{EventEnvelope, InputEvent};
use strandis_core::{KeyActionKind, NotificationLevel, NotificationPayload, PointerButtonKind};

fn sorted_keys(value: &Value) -> Vec<String> {
    let object = value.as_object().expect("JSON object");
    let mut keys: Vec<String> = object.keys().cloned().collect();
    keys.sort();
    keys
}

#[test]
fn event_envelope_uses_camel_case_session_id_and_type() {
    let envelope = EventEnvelope {
        v: 1,
        seq: 7,
        ts: 1_700_000_000_123,
        session_id: "session-1".to_string(),
        kind: "hostStatus".to_string(),
        payload: json!({ "running": true }),
    };
    let value = serde_json::to_value(&envelope).expect("serialize envelope");
    assert_eq!(
        sorted_keys(&value),
        vec!["payload", "seq", "sessionId", "ts", "type", "v"]
    );
    assert_eq!(value["v"], json!(1));
    assert_eq!(value["seq"], json!(7));
    assert_eq!(value["ts"], json!(1_700_000_000_123_u64));
    assert_eq!(value["sessionId"], json!("session-1"));
    assert_eq!(value["type"], json!("hostStatus"));
    assert_eq!(value["payload"], json!({ "running": true }));
    assert!(value.get("session_id").is_none());
    assert!(value.get("kind").is_none());

    let round_trip: EventEnvelope = serde_json::from_value(value).expect("deserialize envelope");
    assert_eq!(round_trip, envelope);
}

#[test]
fn input_event_json_matches_renderer_shapes() {
    let cases = [
        (
            InputEvent::PointerMove { x: 10, y: 20 },
            json!({ "event": "pointerMove", "x": 10, "y": 20 }),
        ),
        (
            InputEvent::PointerButton {
                x: 100,
                y: 200,
                button: PointerButtonKind::Left,
                pressed: true,
            },
            json!({
                "event": "pointerButton",
                "x": 100,
                "y": 200,
                "button": "left",
                "pressed": true
            }),
        ),
        (
            InputEvent::PointerButton {
                x: 100,
                y: 200,
                button: PointerButtonKind::Right,
                pressed: false,
            },
            json!({
                "event": "pointerButton",
                "x": 100,
                "y": 200,
                "button": "right",
                "pressed": false
            }),
        ),
        (
            InputEvent::PointerButton {
                x: 100,
                y: 200,
                button: PointerButtonKind::Middle,
                pressed: true,
            },
            json!({
                "event": "pointerButton",
                "x": 100,
                "y": 200,
                "button": "middle",
                "pressed": true
            }),
        ),
        (
            InputEvent::Wheel {
                x: 1,
                y: 2,
                delta_x: 120,
                delta_y: -240,
            },
            json!({
                "event": "wheel",
                "x": 1,
                "y": 2,
                "deltaX": 120,
                "deltaY": -240
            }),
        ),
        (
            InputEvent::Key {
                code: "KeyA".to_string(),
                action: KeyActionKind::Down,
            },
            json!({ "event": "key", "code": "KeyA", "action": "down" }),
        ),
        (
            InputEvent::Key {
                code: "KeyA".to_string(),
                action: KeyActionKind::Up,
            },
            json!({ "event": "key", "code": "KeyA", "action": "up" }),
        ),
        (
            InputEvent::Text {
                text: "Hello".to_string(),
            },
            json!({ "event": "text", "text": "Hello" }),
        ),
    ];

    for (event, expected) in cases {
        let value = serde_json::to_value(&event).expect("serialize input event");
        assert_eq!(value, expected);
        let parsed: InputEvent = serde_json::from_value(expected).expect("deserialize input event");
        assert_eq!(parsed, event);
    }
}

#[test]
fn notification_payload_serde_keys() {
    let payload = NotificationPayload {
        level: NotificationLevel::Warn,
        message: "VPN detected".to_string(),
    };
    let value = serde_json::to_value(&payload).expect("serialize notification");
    assert_eq!(value, json!({ "level": "warn", "message": "VPN detected" }));
}
