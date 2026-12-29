//! Dedicated ordered blocking input worker for the hosted session.
use crate::platform::{InputSink, RectProvider, ScreenRect};
use crate::wire::PointerButtonKind;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::Arc;
use std::thread::JoinHandle;
use strandis_protocol as protocol;
const INPUT_QUEUE_CAPACITY: usize = 16;
pub enum InputMessage {
    Events(Vec<protocol::InputEvent>),
    SetControl {
        control: bool,
        ack: tokio::sync::oneshot::Sender<()>,
    },
    Shutdown,
}
pub struct InputHandle {
    tx: SyncSender<InputMessage>,
    join: Option<JoinHandle<()>>,
    active: Arc<AtomicBool>,
}
impl InputHandle {
    /// Enqueues one input message without blocking; returns `false` when full or closed.
    pub fn send(&self, message: InputMessage) -> bool {
        self.tx.try_send(message).is_ok()
    }
    /// Session-scoped sink guard. Normal shutdown keeps it active until the worker joins so
    /// release-all reaches the sink; clearing it after a teardown timeout suppresses stale workers.
    pub fn active_flag(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.active)
    }
    /// Sends shutdown best-effort, closes the queue, and joins bounded by the caller's timeout.
    pub fn shutdown(self) {
        let InputHandle { tx, join, .. } = self;
        let _ = tx.try_send(InputMessage::Shutdown);
        drop(tx);
        if let Some(join) = join {
            let _ = join.join();
        }
    }
}
struct GuardedSink {
    inner: Arc<dyn InputSink>,
    active: Arc<AtomicBool>,
}
macro_rules! forward_sink {
    ($name:ident($($arg:ident: $ty:ty),*)) => {
        fn $name(&self, $($arg: $ty),*) -> Result<(), String> {
            if self.active.load(Ordering::SeqCst) {
                self.inner.$name($($arg),*)
            } else {
                Ok(())
            }
        }
    };
}
impl InputSink for GuardedSink {
    forward_sink!(pointer_move(px: i32, py: i32, rect: ScreenRect));
    forward_sink!(pointer_button(button: PointerButtonKind, pressed: bool));
    forward_sink!(wheel(delta_x: i32, delta_y: i32));
    forward_sink!(key(vk: u16, extended: bool, up: bool));
    forward_sink!(text(text: &str));
}
struct Worker {
    sink: Arc<dyn InputSink>,
    rect: RectProvider,
    control: Arc<AtomicBool>,
    held_buttons: [bool; 3],
    held_keys: HashMap<u16, bool>,
}
pub fn spawn_input_worker(
    sink: Arc<dyn InputSink>,
    rect: RectProvider,
    control: Arc<AtomicBool>,
) -> InputHandle {
    let active = Arc::new(AtomicBool::new(true));
    let guarded: Arc<dyn InputSink> = Arc::new(GuardedSink {
        inner: sink,
        active: Arc::clone(&active),
    });
    let (tx, rx) = mpsc::sync_channel::<InputMessage>(INPUT_QUEUE_CAPACITY);
    let join = std::thread::Builder::new()
        .name("strandis-input".to_string())
        .spawn(move || {
            let mut worker = Worker {
                sink: guarded,
                rect,
                control,
                held_buttons: [false; 3],
                held_keys: HashMap::new(),
            };
            worker.run(rx);
        })
        .ok();
    InputHandle { tx, join, active }
}
impl Worker {
    fn run(&mut self, rx: Receiver<InputMessage>) {
        while let Ok(message) = rx.recv() {
            match message {
                InputMessage::Events(events) => {
                    for event in events {
                        if !self.control.load(Ordering::SeqCst) {
                            break;
                        }
                        self.apply(&event);
                    }
                }
                InputMessage::SetControl { control, ack } => {
                    if !control {
                        self.release_all();
                    }
                    let _ = ack.send(());
                }
                InputMessage::Shutdown => {
                    self.release_all();
                    break;
                }
            }
        }
        self.release_all();
    }
    fn current_rect(&self) -> Option<ScreenRect> {
        (self.rect)().ok()
    }
    fn move_pointer(&self, x: u16, y: u16) {
        let Some(rect) = self.current_rect() else {
            return;
        };
        let px = strandis_win32::normalize_to_pixel(x, rect.left, rect.width);
        let py = strandis_win32::normalize_to_pixel(y, rect.top, rect.height);
        let _ = self.sink.pointer_move(px, py, rect);
    }
    fn apply(&mut self, event: &protocol::InputEvent) {
        match event {
            protocol::InputEvent::PointerMove { x, y } => self.move_pointer(*x, *y),
            protocol::InputEvent::PointerButton {
                x,
                y,
                button,
                pressed,
            } => {
                let index = button_index(*button);
                if self.held_buttons[index] == *pressed {
                    return;
                }
                self.move_pointer(*x, *y);
                let kind = match button {
                    protocol::PointerButton::Left => PointerButtonKind::Left,
                    protocol::PointerButton::Right => PointerButtonKind::Right,
                    protocol::PointerButton::Middle => PointerButtonKind::Middle,
                };
                if self.sink.pointer_button(kind, *pressed).is_ok() {
                    self.held_buttons[index] = *pressed;
                }
            }
            protocol::InputEvent::Wheel {
                x,
                y,
                delta_x,
                delta_y,
            } => {
                if *delta_x == 0 && *delta_y == 0 {
                    return;
                }
                self.move_pointer(*x, *y);
                let _ = self.sink.wheel(i32::from(*delta_x), i32::from(*delta_y));
            }
            protocol::InputEvent::Key { code, action } => {
                let Some(key) = protocol::key_to_vk(code) else {
                    return;
                };
                let down = matches!(action, protocol::KeyAction::Down);
                let is_held = self.held_keys.contains_key(&key.vk);
                if down {
                    if is_held {
                        return;
                    }
                    if self.sink.key(key.vk, key.extended, false).is_ok() {
                        self.held_keys.insert(key.vk, key.extended);
                    }
                } else if let Some(extended) = self.held_keys.remove(&key.vk) {
                    let _ = self.sink.key(key.vk, extended, true);
                }
            }
            protocol::InputEvent::Text { text } => {
                let _ = self.sink.text(text);
            }
        }
    }
    fn release_all(&mut self) {
        for (index, held) in self.held_buttons.iter_mut().enumerate() {
            if *held {
                let kind = match index {
                    0 => PointerButtonKind::Left,
                    1 => PointerButtonKind::Right,
                    _ => PointerButtonKind::Middle,
                };
                let _ = self.sink.pointer_button(kind, false);
                *held = false;
            }
        }
        for (vk, extended) in self.held_keys.drain() {
            let _ = self.sink.key(vk, extended, true);
        }
    }
}
fn button_index(button: protocol::PointerButton) -> usize {
    match button {
        protocol::PointerButton::Left => 0,
        protocol::PointerButton::Right => 1,
        protocol::PointerButton::Middle => 2,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    struct Block {
        started: mpsc::Sender<()>,
        release: Mutex<mpsc::Receiver<()>>,
        used: AtomicBool,
    }
    #[derive(Default)]
    struct TestSink {
        calls: Mutex<Vec<String>>,
        revoke: Option<Arc<AtomicBool>>,
        block: Option<Block>,
    }
    impl TestSink {
        fn record(&self, value: impl Into<String>) {
            if let Some(block) = &self.block {
                if !block.used.swap(true, Ordering::SeqCst) {
                    let _ = block.started.send(());
                    let _ = block.release.lock().expect("release lock").recv();
                }
            }
            self.calls.lock().expect("calls lock").push(value.into());
        }
        fn snapshot(&self) -> Vec<String> {
            self.calls.lock().expect("calls lock").clone()
        }
    }
    impl InputSink for TestSink {
        fn pointer_move(&self, _: i32, _: i32, _: ScreenRect) -> Result<(), String> {
            self.record("move");
            if let Some(flag) = &self.revoke {
                flag.store(false, Ordering::SeqCst);
            }
            Ok(())
        }
        fn pointer_button(&self, button: PointerButtonKind, pressed: bool) -> Result<(), String> {
            self.record(format!("button:{button:?}:{pressed}"));
            Ok(())
        }
        fn wheel(&self, _: i32, _: i32) -> Result<(), String> {
            self.record("wheel");
            Ok(())
        }
        fn key(&self, _: u16, _: bool, _: bool) -> Result<(), String> {
            self.record("key");
            Ok(())
        }
        fn text(&self, _: &str) -> Result<(), String> {
            self.record("text");
            Ok(())
        }
    }
    fn rect() -> RectProvider {
        Arc::new(|| {
            Ok(ScreenRect {
                left: 0,
                top: 0,
                width: 100,
                height: 100,
            })
        })
    }
    fn worker(sink: Arc<TestSink>, control: Arc<AtomicBool>) -> Worker {
        Worker {
            sink,
            rect: rect(),
            control,
            held_buttons: [false; 3],
            held_keys: HashMap::new(),
        }
    }
    #[test]
    fn duplicate_pointer_button_does_not_move_pointer() {
        let sink = Arc::new(TestSink::default());
        let mut input = worker(Arc::clone(&sink), Arc::new(AtomicBool::new(true)));
        input.held_buttons[0] = true;
        input.apply(&protocol::InputEvent::PointerButton {
            x: 100,
            y: 100,
            button: protocol::PointerButton::Left,
            pressed: true,
        });
        assert!(sink.snapshot().is_empty());
        input.apply(&protocol::InputEvent::PointerButton {
            x: 200,
            y: 200,
            button: protocol::PointerButton::Left,
            pressed: false,
        });
        let calls = sink.snapshot();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0], "move");
        assert!(calls[1].starts_with("button:Left:false"));
    }
    #[test]
    fn input_queue_rejects_when_full_without_blocking() {
        let (tx, rx) = mpsc::sync_channel::<InputMessage>(1);
        let handle = InputHandle {
            tx,
            join: None,
            active: Arc::new(AtomicBool::new(true)),
        };
        assert!(handle.send(InputMessage::Shutdown));
        assert!(!handle.send(InputMessage::Shutdown));
        drop(rx);
    }
    #[test]
    fn control_revocation_stops_remaining_batch_events() {
        let control = Arc::new(AtomicBool::new(true));
        let sink = Arc::new(TestSink {
            revoke: Some(Arc::clone(&control)),
            ..TestSink::default()
        });
        let mut input = worker(Arc::clone(&sink), Arc::clone(&control));
        input.held_buttons[0] = true;
        let (off_tx, _) = tokio::sync::oneshot::channel::<()>();
        let (on_tx, on_rx) = tokio::sync::oneshot::channel();
        let (tx, rx) = mpsc::sync_channel::<InputMessage>(5);
        let _ = tx.send(InputMessage::Events(vec![
            protocol::InputEvent::PointerMove { x: 10, y: 10 },
            protocol::InputEvent::Text {
                text: "x".to_string(),
            },
        ]));
        let _ = tx.send(InputMessage::SetControl {
            control: false,
            ack: off_tx,
        });
        let _ = tx.send(InputMessage::SetControl {
            control: true,
            ack: on_tx,
        });
        let later = protocol::InputEvent::PointerMove { x: 5, y: 5 };
        let _ = tx.send(InputMessage::Events(vec![later]));
        let _ = tx.send(InputMessage::Shutdown);
        input.run(rx);
        assert!(!control.load(Ordering::SeqCst));
        assert_eq!(sink.snapshot(), vec!["move", "button:Left:false"]);
        assert!(on_rx.blocking_recv().is_ok());
    }
    #[tokio::test]
    async fn stale_worker_calls_are_suppressed_after_teardown_timeout() {
        let (started_tx, started_rx) = mpsc::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let sink = Arc::new(TestSink {
            block: Some(Block {
                started: started_tx,
                release: Mutex::new(release_rx),
                used: AtomicBool::new(false),
            }),
            ..TestSink::default()
        });
        let handle = spawn_input_worker(
            Arc::clone(&sink) as Arc<dyn InputSink>,
            rect(),
            Arc::new(AtomicBool::new(true)),
        );
        let active = handle.active_flag();
        assert!(handle.send(InputMessage::Events(vec![
            protocol::InputEvent::PointerButton {
                x: 10,
                y: 10,
                button: protocol::PointerButton::Left,
                pressed: true,
            },
            protocol::InputEvent::PointerMove { x: 20, y: 20 },
        ])));
        started_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .expect("blocked sink");
        let mut join = tokio::task::spawn_blocking(move || handle.shutdown());
        let timed = tokio::time::timeout(std::time::Duration::from_millis(50), &mut join).await;
        assert!(timed.is_err(), "teardown must time out on blocked sink");
        active.store(false, Ordering::SeqCst);
        release_tx.send(()).expect("release sink");
        let _ = tokio::time::timeout(std::time::Duration::from_secs(2), join)
            .await
            .expect("stale worker exits");
        assert_eq!(sink.snapshot(), vec!["move".to_string()]);
    }
}
