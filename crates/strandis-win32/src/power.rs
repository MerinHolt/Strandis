//! Keep-awake power request executed on a dedicated worker thread.

use std::sync::mpsc::{self, Receiver, Sender, SyncSender};
use std::sync::{Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::System::Power::{
    SetThreadExecutionState, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
};

const WORKER_THREAD_NAME: &str = "strandis-keep-awake";
const REPLY_TIMEOUT: Duration = Duration::from_secs(1);

enum Command {
    Set {
        enabled: bool,
        reply: SyncSender<Result<(), String>>,
    },
    Shutdown {
        reply: SyncSender<()>,
    },
}

/// Keeps the system and display awake while enabled.
///
/// `SetThreadExecutionState` applies to the calling thread, so all calls run on
/// a dedicated worker thread that lives for the handle's lifetime.
pub struct KeepAwake {
    sender: Mutex<Sender<Command>>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl KeepAwake {
    /// Starts the dedicated keep-awake worker thread.
    pub fn start() -> Result<Self, String> {
        let (sender, receiver) = mpsc::channel::<Command>();
        let worker = thread::Builder::new()
            .name(WORKER_THREAD_NAME.to_string())
            .spawn(move || run_worker(&receiver))
            .map_err(|error| format!("unable to start keep-awake thread: {error}"))?;
        Ok(Self {
            sender: Mutex::new(sender),
            worker: Mutex::new(Some(worker)),
        })
    }

    /// Enables or disables the keep-awake request; repeated calls are idempotent.
    pub fn set_enabled(&self, enabled: bool) -> Result<(), String> {
        let sender = lock_unpoisoned(&self.sender);
        let (reply_sender, reply_receiver) = mpsc::sync_channel(1);
        sender
            .send(Command::Set {
                enabled,
                reply: reply_sender,
            })
            .map_err(|_| "keep-awake worker is not running".to_string())?;
        match reply_receiver.recv_timeout(REPLY_TIMEOUT) {
            Ok(result) => result,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                Err("timed out waiting for the keep-awake worker".to_string())
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                Err("keep-awake worker stopped unexpectedly".to_string())
            }
        }
    }
}

impl Drop for KeepAwake {
    fn drop(&mut self) {
        let (done_sender, done_receiver) = mpsc::sync_channel(1);
        let acknowledged = {
            let sender = lock_unpoisoned(&self.sender);
            match sender.send(Command::Shutdown { reply: done_sender }) {
                Ok(()) => matches!(done_receiver.recv_timeout(REPLY_TIMEOUT), Ok(())),
                Err(_) => true,
            }
        };
        let worker = lock_unpoisoned(&self.worker).take();
        if let Some(worker) = worker {
            if acknowledged {
                let _ = worker.join();
            }
            // When the worker did not acknowledge within the timeout it is
            // detached so Drop never blocks; closing the channel still makes
            // it clear `ES_CONTINUOUS` before exiting.
        }
    }
}

fn lock_unpoisoned<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn run_worker(receiver: &Receiver<Command>) {
    while let Ok(command) = receiver.recv() {
        match command {
            Command::Set { enabled, reply } => {
                let _ = reply.send(apply_state(enabled));
            }
            Command::Shutdown { reply } => {
                let _ = apply_state(false);
                let _ = reply.send(());
                return;
            }
        }
    }
    let _ = apply_state(false);
}

fn apply_state(enabled: bool) -> Result<(), String> {
    let flags = if enabled {
        ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED
    } else {
        ES_CONTINUOUS
    };
    let previous = unsafe { SetThreadExecutionState(flags) };
    if previous == 0 {
        let code = unsafe { GetLastError() };
        return Err(format!(
            "SetThreadExecutionState failed with error code {code}"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_send_sync<T: Send + Sync>() {}

    #[test]
    fn keep_awake_is_send_and_sync() {
        assert_send_sync::<KeepAwake>();
    }

    #[test]
    fn keep_awake_toggles_and_drops_cleanly() {
        let keep_awake = KeepAwake::start().expect("start keep-awake");
        keep_awake.set_enabled(true).expect("enable keep-awake");
        keep_awake
            .set_enabled(true)
            .expect("enable keep-awake twice");
        keep_awake.set_enabled(false).expect("disable keep-awake");
        keep_awake
            .set_enabled(false)
            .expect("disable keep-awake twice");
        drop(keep_awake);
    }
}
