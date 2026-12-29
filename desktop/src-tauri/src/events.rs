//! Forwards `strandis-core` event envelopes to the renderer.

use std::sync::Arc;

use strandis_core::{Core, EventEnvelope};
use tauri::{AppHandle, Emitter};
use tokio::sync::broadcast::error::RecvError;

/// Event name the renderer subscribes to via `listen('strandis://event')`.
pub const EVENT_NAME: &str = "strandis://event";

/// What the event loop does with one broadcast receive result.
enum NextAction {
    Emit(EventEnvelope),
    Continue,
    Stop,
}

fn classify(result: Result<EventEnvelope, RecvError>) -> NextAction {
    match result {
        Ok(envelope) => NextAction::Emit(envelope),
        // A slow renderer lost intermediate envelopes; keep the subscription
        // alive and forward the next retained envelope.
        Err(RecvError::Lagged(_)) => NextAction::Continue,
        Err(RecvError::Closed) => NextAction::Stop,
    }
}

fn emit_envelope(app: &AppHandle, envelope: EventEnvelope) {
    if let Err(error) = app.emit(EVENT_NAME, envelope) {
        eprintln!("[strandis] failed to emit {EVENT_NAME}: {error}");
    }
}

/// Subscribes to the core event bus and emits every envelope to the renderer.
pub fn spawn_event_bridge(app: AppHandle, core: Arc<Core>) {
    let mut receiver = core.subscribe_events();
    tauri::async_runtime::spawn(async move {
        loop {
            match classify(receiver.recv().await) {
                NextAction::Emit(envelope) => emit_envelope(&app, envelope),
                NextAction::Continue => continue,
                NextAction::Stop => break,
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_envelope() -> EventEnvelope {
        EventEnvelope {
            v: 1,
            seq: 7,
            ts: 1_700_000_000,
            session_id: "session".to_string(),
            kind: "hostStatus".to_string(),
            payload: serde_json::json!({ "running": false }),
        }
    }

    #[test]
    fn event_name_matches_renderer_subscription() {
        assert_eq!(EVENT_NAME, "strandis://event");
    }

    #[test]
    fn envelope_is_emitted_when_received() {
        let envelope = sample_envelope();
        match classify(Ok(envelope)) {
            NextAction::Emit(envelope) => assert_eq!(envelope.seq, 7),
            _ => panic!("expected Emit action"),
        }
    }

    #[test]
    fn lagged_receiver_keeps_forwarding() {
        assert!(matches!(
            classify(Err(RecvError::Lagged(4))),
            NextAction::Continue
        ));
    }

    #[test]
    fn closed_receiver_stops_loop() {
        assert!(matches!(classify(Err(RecvError::Closed)), NextAction::Stop));
    }
}
