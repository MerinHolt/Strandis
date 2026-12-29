//! Broadcast event bus with monotonic sequence numbers and v1 envelopes.

use crate::types::EventEnvelope;
use serde::Serialize;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::broadcast;

const CHANNEL_CAPACITY: usize = 256;

/// Fans core events out to local subscribers.
pub struct EventBus {
    sender: broadcast::Sender<EventEnvelope>,
    sequence: AtomicU64,
    session_id: String,
}

impl EventBus {
    /// Creates a bus with a fresh per-process session identifier.
    pub fn new() -> Self {
        let (sender, _receiver) = broadcast::channel(CHANNEL_CAPACITY);
        Self {
            sender,
            sequence: AtomicU64::new(0),
            session_id: uuid::Uuid::new_v4().to_string(),
        }
    }

    /// Creates a new subscription to subsequent events.
    pub fn subscribe(&self) -> broadcast::Receiver<EventEnvelope> {
        self.sender.subscribe()
    }

    /// Publishes a serialisable payload under `kind`.
    pub fn publish<T: Serialize>(&self, kind: &str, payload: &T) {
        let value = match serde_json::to_value(payload) {
            Ok(value) => value,
            Err(_) => serde_json::Value::Null,
        };
        self.publish_value(kind, value);
    }

    /// Publishes an already-serialised payload under `kind`.
    pub fn publish_value(&self, kind: &str, payload: serde_json::Value) {
        let seq = self.sequence.fetch_add(1, Ordering::SeqCst) + 1;
        let envelope = EventEnvelope {
            v: 1,
            seq,
            ts: crate::util::unix_ms_now(),
            session_id: self.session_id.clone(),
            kind: kind.to_string(),
            payload,
        };
        let _ = self.sender.send(envelope);
    }
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new()
    }
}
