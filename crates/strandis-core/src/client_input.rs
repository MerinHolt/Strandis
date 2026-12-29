//! Client input state: pointer coalescing, dedupe, text splitting and batching.

use crate::error::StrandisError;
use crate::wire::PointerButtonKind;
use std::collections::HashSet;
use std::time::Duration;
use strandis_protocol as protocol;
use strandis_protocol::{ClientMessage, InputEvent, KeyAction, PointerButton};
use tokio::time::Instant;

const MAX_TEXT_BYTES: usize = 1024;
const MAX_INPUT_EVENTS: usize = protocol::MAX_INPUT_EVENTS;
const WHEEL_LIMIT: i16 = 1200;
const MODIFIER_CODES: [&str; 6] = [
    "ControlLeft",
    "ControlRight",
    "AltLeft",
    "AltRight",
    "MetaLeft",
    "MetaRight",
];

/// Per-connection outbound input state.
pub(crate) struct InputState {
    held_keys: HashSet<String>,
    held_buttons: Vec<PointerButton>,
    pending_move: Option<(u16, u16)>,
    last_move_sent: Option<Instant>,
    last_pos: (u16, u16),
}

impl InputState {
    pub(crate) fn new() -> Self {
        Self {
            held_keys: HashSet::new(),
            held_buttons: Vec::new(),
            pending_move: None,
            last_move_sent: None,
            last_pos: (0, 0),
        }
    }

    /// Drops held tracking and pending moves (view-only transition).
    pub(crate) fn stop_view_only(&mut self) {
        self.held_keys.clear();
        self.held_buttons.clear();
        self.pending_move = None;
        self.last_move_sent = None;
    }

    /// Deadline at which the pending coalesced pointer move must be flushed.
    pub(crate) fn next_move_deadline(&self, interval: Duration) -> Option<Instant> {
        self.pending_move?;
        match self.last_move_sent {
            Some(sent) => Some(sent + interval),
            None => Some(Instant::now()),
        }
    }

    /// Processes caller events and returns encoded post-auth input frames.
    pub(crate) fn push(
        &mut self,
        events: Vec<InputEvent>,
        now: Instant,
        interval: Duration,
    ) -> Vec<Vec<u8>> {
        let mut out: Vec<InputEvent> = Vec::new();
        for event in events {
            match event {
                InputEvent::PointerMove { x, y } => {
                    self.last_pos = (x, y);
                    self.pending_move = Some((x, y));
                    if self.move_due(now, interval) {
                        self.flush_pending_move(now, &mut out);
                    }
                }
                InputEvent::PointerButton {
                    x,
                    y,
                    button,
                    pressed,
                } => {
                    self.last_pos = (x, y);
                    self.flush_pending_move(now, &mut out);
                    if self.apply_button(button, pressed) {
                        out.push(InputEvent::PointerButton {
                            x,
                            y,
                            button,
                            pressed,
                        });
                    }
                }
                InputEvent::Wheel {
                    x,
                    y,
                    delta_x,
                    delta_y,
                } => {
                    if delta_x == 0 && delta_y == 0 {
                        continue;
                    }
                    if !(-WHEEL_LIMIT..=WHEEL_LIMIT).contains(&delta_x)
                        || !(-WHEEL_LIMIT..=WHEEL_LIMIT).contains(&delta_y)
                    {
                        continue;
                    }
                    self.last_pos = (x, y);
                    self.flush_pending_move(now, &mut out);
                    out.push(InputEvent::Wheel {
                        x,
                        y,
                        delta_x,
                        delta_y,
                    });
                }
                InputEvent::Key { code, action } => {
                    self.flush_pending_move(now, &mut out);
                    if self.apply_key(&code, action) {
                        out.push(InputEvent::Key { code, action });
                    }
                }
                InputEvent::Text { text } => {
                    self.flush_pending_move(now, &mut out);
                    if self.shortcut_modifier_held() || text.is_empty() {
                        continue;
                    }
                    for chunk in split_text(&text) {
                        out.push(InputEvent::Text { text: chunk });
                    }
                }
            }
        }
        encode_events(out)
    }

    /// Flushes the pending coalesced pointer move when its timer expires.
    pub(crate) fn flush_due(&mut self, now: Instant) -> Vec<Vec<u8>> {
        if self.pending_move.is_none() {
            return Vec::new();
        }
        let mut out = Vec::new();
        self.flush_pending_move(now, &mut out);
        encode_events(out)
    }

    /// Builds release frames for every held key/button and clears state.
    pub(crate) fn release_all(&mut self) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        let mut keys: Vec<String> = self.held_keys.drain().collect();
        keys.sort();
        for code in keys {
            out.push(InputEvent::Key {
                code,
                action: KeyAction::Up,
            });
        }
        let (x, y) = self.last_pos;
        for button in self.held_buttons.drain(..) {
            out.push(InputEvent::PointerButton {
                x,
                y,
                button,
                pressed: false,
            });
        }
        self.pending_move = None;
        self.last_move_sent = None;
        encode_events(out)
    }

    fn move_due(&self, now: Instant, interval: Duration) -> bool {
        match self.last_move_sent {
            Some(sent) => now.duration_since(sent) >= interval,
            None => true,
        }
    }

    fn flush_pending_move(&mut self, now: Instant, out: &mut Vec<InputEvent>) {
        if let Some((x, y)) = self.pending_move.take() {
            self.last_move_sent = Some(now);
            out.push(InputEvent::PointerMove { x, y });
        }
    }

    fn apply_button(&mut self, button: PointerButton, pressed: bool) -> bool {
        let held = self.held_buttons.contains(&button);
        if pressed {
            if held {
                return false;
            }
            self.held_buttons.push(button);
            true
        } else {
            if !held {
                return false;
            }
            self.held_buttons.retain(|entry| *entry != button);
            true
        }
    }

    fn apply_key(&mut self, code: &str, action: KeyAction) -> bool {
        match action {
            KeyAction::Down => {
                if self.held_keys.contains(code) {
                    return false;
                }
                self.held_keys.insert(code.to_string());
                true
            }
            KeyAction::Up => {
                if !self.held_keys.remove(code) {
                    return false;
                }
                true
            }
        }
    }

    fn shortcut_modifier_held(&self) -> bool {
        MODIFIER_CODES
            .iter()
            .any(|code| self.held_keys.contains(*code))
    }
}

impl Default for InputState {
    fn default() -> Self {
        Self::new()
    }
}

/// Validates and maps a renderer input event into a protocol event.
pub(crate) fn convert_input_event(
    event: crate::wire::InputEvent,
) -> Result<InputEvent, StrandisError> {
    use crate::wire::InputEvent as Dto;
    match event {
        Dto::PointerMove { x, y } => Ok(InputEvent::PointerMove { x, y }),
        Dto::PointerButton {
            x,
            y,
            button,
            pressed,
        } => {
            let button: PointerButtonKind = button;
            Ok(InputEvent::PointerButton {
                x,
                y,
                button: button.to_protocol(),
                pressed,
            })
        }
        Dto::Wheel {
            x,
            y,
            delta_x,
            delta_y,
        } => {
            if !(-WHEEL_LIMIT..=WHEEL_LIMIT).contains(&delta_x)
                || !(-WHEEL_LIMIT..=WHEEL_LIMIT).contains(&delta_y)
            {
                return Err(StrandisError::invalid(
                    "wheel deltaX/deltaY must be in -1200..=1200",
                ));
            }
            Ok(InputEvent::Wheel {
                x,
                y,
                delta_x,
                delta_y,
            })
        }
        Dto::Key { code, action } => {
            if !crate::util::is_valid_key_code(&code) {
                return Err(StrandisError::invalid(
                    "key code must be 1..=32 ASCII alphanumerics",
                ));
            }
            Ok(InputEvent::Key {
                code,
                action: action.to_protocol(),
            })
        }
        Dto::Text { text } => {
            if text.is_empty() {
                return Err(StrandisError::invalid("text must not be empty"));
            }
            Ok(InputEvent::Text { text })
        }
    }
}

fn single_text_fits(text: &str) -> bool {
    protocol::encode_client_message(&ClientMessage::Input(vec![InputEvent::Text {
        text: text.to_string(),
    }]))
    .is_ok()
}

fn split_text(text: &str) -> Vec<String> {
    let mut byte_chunks: Vec<String> = Vec::new();
    let mut current = String::new();
    let mut current_bytes = 0usize;
    for ch in text.chars() {
        let len = ch.len_utf8();
        if current_bytes + len > MAX_TEXT_BYTES && !current.is_empty() {
            byte_chunks.push(std::mem::take(&mut current));
            current_bytes = 0;
        }
        current.push(ch);
        current_bytes += len;
    }
    if !current.is_empty() {
        byte_chunks.push(current);
    }
    let mut out = Vec::new();
    for chunk in byte_chunks {
        let mut rest = chunk.as_str();
        while !rest.is_empty() {
            let take = fit_prefix(rest);
            out.push(rest[..take].to_string());
            rest = &rest[take..];
        }
    }
    out
}

fn fit_prefix(text: &str) -> usize {
    if single_text_fits(text) {
        return text.len();
    }
    let ends: Vec<usize> = text
        .char_indices()
        .skip(1)
        .map(|(index, _)| index)
        .chain(std::iter::once(text.len()))
        .collect();
    let mut lo = 0usize;
    let mut hi = ends.len() - 1;
    let mut best = 0usize;
    while lo <= hi {
        let mid = (lo + hi) / 2;
        if single_text_fits(&text[..ends[mid]]) {
            best = ends[mid];
            lo = mid + 1;
        } else {
            if mid == 0 {
                break;
            }
            hi = mid - 1;
        }
    }
    best
}

fn push_batch(frames: &mut Vec<Vec<u8>>, batch: Vec<InputEvent>) {
    if let Ok(frame) = crate::frames::encode_client_frame(&ClientMessage::Input(batch)) {
        frames.push(frame);
    }
}

fn encode_events(events: Vec<InputEvent>) -> Vec<Vec<u8>> {
    let mut frames = Vec::new();
    let mut batch: Vec<InputEvent> = Vec::new();
    for event in events {
        if batch.len() >= MAX_INPUT_EVENTS {
            push_batch(&mut frames, std::mem::take(&mut batch));
        }
        batch.push(event);
        if protocol::encode_client_message(&ClientMessage::Input(batch.clone())).is_err() {
            let rejected = match batch.pop() {
                Some(value) => value,
                None => continue,
            };
            if !batch.is_empty() {
                push_batch(&mut frames, std::mem::take(&mut batch));
            }
            batch.push(rejected);
            if protocol::encode_client_message(&ClientMessage::Input(batch.clone())).is_err() {
                batch.clear();
            }
        }
    }
    if !batch.is_empty() {
        push_batch(&mut frames, batch);
    }
    frames
}
