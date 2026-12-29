//! Shared helpers for `strandis-core` integration tests.

#![allow(dead_code)]

pub mod fake_host;
pub mod raw;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use strandis_core::{
    ClientPhase, ClientStatus, Core, CoreConfig, CorePaths, EventEnvelope, FrameSource,
    FrameSourceFactory, HostStatus, InputSink, PasswordMode, PointerButtonKind, RawFrame,
    RectProvider, ScreenRect, Settings, StrandisError, Timings,
};
use tokio::sync::broadcast;
use tokio::time::Instant;

static NEXT_DIR: AtomicU64 = AtomicU64::new(1);

/// Isolated per-test directory under the approved temporary root.
pub struct TempDir {
    path: PathBuf,
}

impl TempDir {
    pub fn new(tag: &str) -> Self {
        let counter = NEXT_DIR.fetch_add(1, Ordering::SeqCst);
        let base = std::env::temp_dir()
            .join("opencode")
            .join("strandis-core-tests");
        let path = base.join(format!("{tag}-{}-{counter}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("create temp test directory");
        Self { path }
    }

    pub fn data_dir(&self) -> PathBuf {
        self.path.join("data")
    }

    pub fn paths(&self) -> CorePaths {
        CorePaths::new(self.path.join("data"), self.path.join("identity"))
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// One injected input action recorded by [`RecordingSink`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Recorded {
    Move {
        px: i32,
        py: i32,
    },
    Button {
        button: PointerButtonKind,
        pressed: bool,
    },
    Wheel {
        dx: i32,
        dy: i32,
    },
    Key {
        vk: u16,
        extended: bool,
        up: bool,
    },
    Text(String),
}

/// Injectable [`InputSink`] recording every host input call.
pub struct RecordingSink {
    events: Mutex<Vec<Recorded>>,
}

impl RecordingSink {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            events: Mutex::new(Vec::new()),
        })
    }

    pub fn snapshot(&self) -> Vec<Recorded> {
        match self.events.lock() {
            Ok(guard) => guard.clone(),
            Err(poisoned) => poisoned.into_inner().clone(),
        }
    }

    pub fn clear(&self) {
        match self.events.lock() {
            Ok(mut guard) => guard.clear(),
            Err(poisoned) => poisoned.into_inner().clear(),
        }
    }

    fn record(&self, event: Recorded) {
        match self.events.lock() {
            Ok(mut guard) => guard.push(event),
            Err(poisoned) => poisoned.into_inner().push(event),
        }
    }
}

impl InputSink for RecordingSink {
    fn pointer_move(&self, px: i32, py: i32, _rect: ScreenRect) -> Result<(), String> {
        self.record(Recorded::Move { px, py });
        Ok(())
    }

    fn pointer_button(&self, button: PointerButtonKind, pressed: bool) -> Result<(), String> {
        self.record(Recorded::Button { button, pressed });
        Ok(())
    }

    fn wheel(&self, dx: i32, dy: i32) -> Result<(), String> {
        self.record(Recorded::Wheel { dx, dy });
        Ok(())
    }

    fn key(&self, vk: u16, extended: bool, up: bool) -> Result<(), String> {
        self.record(Recorded::Key { vk, extended, up });
        Ok(())
    }

    fn text(&self, text: &str) -> Result<(), String> {
        self.record(Recorded::Text(text.to_string()));
        Ok(())
    }
}

/// Core plus its temporary directory; `core` drops before the directory.
pub struct TestNode {
    pub core: Core,
    pub dir: TempDir,
}

impl TestNode {
    pub fn new(tag: &str, config: CoreConfig) -> Self {
        let dir = TempDir::new(tag);
        let core = Core::new(dir.paths(), config).expect("open core");
        Self { core, dir }
    }

    pub fn reopen(&self, config: CoreConfig) -> Core {
        Core::new(self.dir.paths(), config).expect("reopen core")
    }
}

/// Returns a monitor rectangle provider for the synthetic 1920x1080 screen.
pub fn test_rect() -> RectProvider {
    Arc::new(|| {
        Ok(ScreenRect {
            left: 0,
            top: 0,
            width: 1920,
            height: 1080,
        })
    })
}

/// Core configuration with injected sink, rect and loopback addresses.
pub fn test_config(sink: Arc<RecordingSink>) -> CoreConfig {
    CoreConfig {
        timings: Timings::default(),
        input_sink: sink,
        frame_source: None,
        monitor_rect: test_rect(),
        local_addresses: Some(Arc::new(|| vec!["127.0.0.1".to_string()])),
    }
}

/// Short handshake/connect timings for failure-path tests.
pub fn fast_timings() -> Timings {
    Timings {
        tls_handshake: Duration::from_millis(300),
        connect_timeout: Duration::from_millis(400),
        auth_deadline: Duration::from_millis(400),
        ..Timings::default()
    }
}

/// Allocates a loopback port and immediately releases it.
pub async fn free_port() -> u16 {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .expect("bind ephemeral port");
    let port = listener.local_addr().expect("local addr").port();
    drop(listener);
    port
}

/// Persists valid host settings for the given port and mode.
pub async fn save_settings(
    core: &Core,
    host_name: &str,
    port: u16,
    mode: PasswordMode,
) -> Settings {
    core.settings_save(Settings {
        host_name: host_name.to_string(),
        port,
        password_mode: mode,
        permanent_password_configured: false,
        prevent_sleep: true,
    })
    .await
    .expect("save settings")
}

/// Waits until `client_get_status` satisfies `predicate`.
pub async fn wait_client(
    core: &Core,
    label: &str,
    predicate: impl Fn(&ClientStatus) -> bool,
) -> ClientStatus {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let status = core.client_get_status().await.expect("client status");
        if predicate(&status) {
            return status;
        }
        if Instant::now() >= deadline {
            panic!("timed out waiting for client {label}; last status: {status:?}");
        }
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
}

/// Waits until `host_get_status` satisfies `predicate`.
pub async fn wait_host(
    core: &Core,
    label: &str,
    predicate: impl Fn(&HostStatus) -> bool,
) -> HostStatus {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let status = core.host_get_status().await.expect("host status");
        if predicate(&status) {
            return status;
        }
        if Instant::now() >= deadline {
            panic!("timed out waiting for host {label}; last status: {status:?}");
        }
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
}

/// Waits until the recorded input events satisfy `predicate`.
pub async fn wait_sink(
    sink: &RecordingSink,
    label: &str,
    predicate: impl Fn(&[Recorded]) -> bool,
) -> Vec<Recorded> {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let events = sink.snapshot();
        if predicate(&events) {
            return events;
        }
        if Instant::now() >= deadline {
            panic!("timed out waiting for input {label}; recorded: {events:?}");
        }
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
}

/// Waits for the next event matching `predicate`, skipping unrelated events.
pub async fn wait_event(
    rx: &mut broadcast::Receiver<EventEnvelope>,
    label: &str,
    predicate: impl Fn(&EventEnvelope) -> bool,
) -> EventEnvelope {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            panic!("timed out waiting for event {label}");
        }
        match tokio::time::timeout(remaining, rx.recv()).await {
            Ok(Ok(event)) => {
                if predicate(&event) {
                    return event;
                }
            }
            Ok(Err(broadcast::error::RecvError::Lagged(_))) => continue,
            Ok(Err(broadcast::error::RecvError::Closed)) => {
                panic!("event channel closed while waiting for {label}")
            }
            Err(_) => panic!("timed out waiting for event {label}"),
        }
    }
}

/// Connects to loopback and confirms first trust, saving the pin.
pub async fn connect_first_trust(client: &Core, port: u16, label: &str) -> ClientStatus {
    client
        .client_connect(
            "127.0.0.1".to_string(),
            port,
            None,
            None,
            Some(label.to_string()),
        )
        .await
        .expect("client connect");
    wait_client(client, "awaitingTrust", |status| {
        status.phase == ClientPhase::AwaitingTrust
    })
    .await;
    client
        .client_confirm_trust(true, true, None, None)
        .await
        .expect("confirm trust")
}

/// Returns the error code of a failed public call.
pub fn expect_error<T: std::fmt::Debug>(result: Result<T, StrandisError>) -> StrandisError {
    match result {
        Ok(value) => panic!("expected an error, got {value:?}"),
        Err(error) => error,
    }
}

/// Blocking frame source emitting synthetic BGRA frames until shutdown.
struct SyntheticFrames {
    width: u32,
    height: u32,
    counter: u8,
    closed: Arc<AtomicBool>,
}

impl SyntheticFrames {
    fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            counter: 0,
            closed: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl FrameSource for SyntheticFrames {
    fn next_frame(&mut self, timeout: Duration) -> Result<Option<RawFrame>, String> {
        std::thread::sleep(timeout.min(Duration::from_millis(8)));
        if self.closed.load(Ordering::SeqCst) {
            return Ok(None);
        }
        self.counter = self.counter.wrapping_add(23);
        let row_len = self.width as usize * 4;
        let mut row = vec![0u8; row_len];
        for (x, chunk) in row.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let shade = self.counter.wrapping_add((x & 0xFF) as u8);
            chunk.copy_from_slice(&[shade, shade.wrapping_add(48), 160, 255]);
        }
        let mut pixels = vec![0u8; row_len * self.height as usize];
        for y in 0..self.height as usize {
            let start = y * row_len;
            pixels[start..start + row_len].copy_from_slice(&row);
        }
        Ok(Some(RawFrame {
            width: self.width,
            height: self.height,
            pixels,
        }))
    }

    fn shutdown(&mut self) {
        self.closed.store(true, Ordering::SeqCst);
    }
}

/// Factory producing [`SyntheticFrames`] for one hosted session.
pub fn synthetic_frame_source(width: u32, height: u32) -> FrameSourceFactory {
    Arc::new(move || Ok(Box::new(SyntheticFrames::new(width, height)) as Box<dyn FrameSource>))
}
