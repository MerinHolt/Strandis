//! Host-wide consecutive-failure limiter persisted in `auth-limiter.json`.

use crate::storage::{self, JsonLoad};
use crate::types::LimiterStatus;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const MAX_DELAY_MS: u64 = 30_000;
/// Upper bound on persistence attempts while anchoring a failure timestamp.
const MAX_ANCHOR_WRITES: u8 = 3;
/// Persisted timestamp drift tolerated after a write completes.
const ANCHOR_TOLERANCE_MS: u64 = 25;
const FILE_NAME: &str = "auth-limiter.json";
const CORRUPT_MESSAGE: &str = "Limiter state file is corrupt; reset the limiter to continue.";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct LimiterFile {
    failures: u32,
    last_failure_at: Option<u64>,
}

struct LimiterState {
    failures: u32,
    last_failure_at: Option<u64>,
    persistent_error: Option<String>,
    corrupt: bool,
}

impl LimiterState {
    fn fresh() -> Self {
        Self {
            failures: 0,
            last_failure_at: None,
            persistent_error: None,
            corrupt: false,
        }
    }

    fn corrupt() -> Self {
        Self {
            failures: 0,
            last_failure_at: None,
            persistent_error: Some(CORRUPT_MESSAGE.to_string()),
            corrupt: true,
        }
    }
}

/// Rejects persisted states that cannot be produced by the limiter itself:
/// failures without a timestamp or a timestamp without failures. Both are
/// treated as corrupt so the limiter fails closed until an explicit reset.
fn validate_loaded(file: LimiterFile) -> Result<LimiterFile, ()> {
    match (file.failures, file.last_failure_at) {
        (0, None) => Ok(file),
        (0, Some(_)) => Err(()),
        (_, None) => Err(()),
        (_, Some(_)) => Ok(file),
    }
}

/// Thread-safe persisted limiter.
pub struct Limiter {
    path: PathBuf,
    state: Mutex<LimiterState>,
}

impl Limiter {
    /// Loads limiter state from `data_dir/auth-limiter.json`.
    pub fn load(data_dir: &Path) -> Self {
        let path = data_dir.join(FILE_NAME);
        let state = match storage::read_json_file::<LimiterFile>(&path) {
            JsonLoad::Missing => LimiterState::fresh(),
            JsonLoad::Valid(file) => match validate_loaded(file) {
                Ok(file) => LimiterState {
                    failures: file.failures,
                    last_failure_at: file.last_failure_at,
                    persistent_error: None,
                    corrupt: false,
                },
                Err(()) => LimiterState::corrupt(),
            },
            JsonLoad::Corrupt(_) => LimiterState::corrupt(),
        };
        Self {
            path,
            state: Mutex::new(state),
        }
    }

    /// Required lock delay for a failure count: 1,2,4,8,16,30,30... seconds.
    pub fn delay_for(failures: u32) -> u64 {
        match failures {
            0 => 0,
            1 => 1_000,
            2 => 2_000,
            3 => 4_000,
            4 => 8_000,
            5 => 16_000,
            _ => MAX_DELAY_MS,
        }
    }

    /// Checks whether the limiter allows an attempt at `now_ms`.
    ///
    /// Returns `Err(retry_after_ms)` in `1..=30000` when locked.
    pub fn check(&self, now_ms: u64) -> Result<(), u32> {
        let state = self.lock_state();
        if state.corrupt {
            return Err(MAX_DELAY_MS as u32);
        }
        match remaining_lock(&state, now_ms) {
            Some(remaining) => Err(remaining),
            None => Ok(()),
        }
    }

    /// Records a credential failure, persists it and returns the new state.
    ///
    /// `now_ms` is supplied by the caller so tests stay deterministic. The
    /// production path must use [`Limiter::record_failure_now`] instead.
    pub fn record_failure(&self, now_ms: u64) -> LimiterStatus {
        let mut state = self.lock_state();
        state.failures = state.failures.saturating_add(1);
        state.last_failure_at = Some(now_ms);
        if !state.corrupt {
            self.persist(&mut state);
        }
        status_from_state(&state, now_ms)
    }

    /// Records a credential failure anchored after durable persistence.
    ///
    /// The lock window must start only after persistence completes, so a slow
    /// disk write cannot consume the delay before this method returns. The
    /// failure is persisted with a provisional timestamp, then re-anchored to
    /// a fresh wall-clock reading after the write. When a write itself takes
    /// longer than [`ANCHOR_TOLERANCE_MS`], the new anchor is persisted again
    /// (bounded by [`MAX_ANCHOR_WRITES`]); the in-memory timestamp always
    /// reflects the completion of the last write.
    pub(crate) fn record_failure_now(&self) -> LimiterStatus {
        self.record_failure_anchored(crate::util::unix_ms_now, persist_file)
    }

    fn record_failure_anchored<C, P>(&self, mut now: C, mut persist: P) -> LimiterStatus
    where
        C: FnMut() -> u64,
        P: FnMut(&Path, &LimiterFile) -> Result<(), String>,
    {
        let mut state = self.lock_state();
        state.failures = state.failures.saturating_add(1);
        let mut stamp = now();
        state.last_failure_at = Some(stamp);
        if state.corrupt {
            return status_from_state(&state, stamp);
        }
        for attempt in 0..MAX_ANCHOR_WRITES {
            apply_persist(&self.path, &mut state, &mut persist);
            let finished = now().max(stamp);
            let drift = finished.saturating_sub(stamp);
            state.last_failure_at = Some(finished);
            stamp = finished;
            if drift <= ANCHOR_TOLERANCE_MS || attempt + 1 == MAX_ANCHOR_WRITES {
                break;
            }
        }
        status_from_state(&state, stamp)
    }

    /// True when the persisted limiter file was corrupt at load time.
    pub fn is_corrupt(&self) -> bool {
        self.lock_state().corrupt
    }

    /// Clears failures and lock state; rewrites a corrupt file.
    ///
    /// Fail-closed: the in-memory clear is committed only after the persisted
    /// reset succeeds. On persistence failure the previous failures, timestamp
    /// and corrupt flag remain in effect so the lock is still enforced.
    pub fn reset(&self, now_ms: u64) -> LimiterStatus {
        self.reset_with(now_ms, persist_file)
    }

    fn reset_with<F>(&self, now_ms: u64, persist: F) -> LimiterStatus
    where
        F: FnOnce(&Path, &LimiterFile) -> Result<(), String>,
    {
        let mut state = self.lock_state();
        let cleared = LimiterFile {
            failures: 0,
            last_failure_at: None,
        };
        match persist(&self.path, &cleared) {
            Ok(()) => {
                state.failures = 0;
                state.last_failure_at = None;
                state.corrupt = false;
                state.persistent_error = None;
            }
            Err(error) => {
                state.persistent_error = Some(format!("Failed to persist limiter state: {error}"));
            }
        }
        status_from_state(&state, now_ms)
    }

    /// Current limiter snapshot for `HostStatus`.
    pub fn status(&self, now_ms: u64) -> LimiterStatus {
        let state = self.lock_state();
        status_from_state(&state, now_ms)
    }

    fn persist(&self, state: &mut LimiterState) {
        apply_persist(&self.path, state, &mut |path, file| {
            persist_file(path, file)
        });
    }

    fn lock_state(&self) -> std::sync::MutexGuard<'_, LimiterState> {
        match self.state.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        }
    }
}

fn persist_file(path: &Path, file: &LimiterFile) -> Result<(), String> {
    storage::write_json_atomic(path, file)
}

fn apply_persist<P>(path: &Path, state: &mut LimiterState, persist: &mut P)
where
    P: FnMut(&Path, &LimiterFile) -> Result<(), String>,
{
    let file = LimiterFile {
        failures: state.failures,
        last_failure_at: state.last_failure_at,
    };
    match persist(path, &file) {
        Ok(()) => state.persistent_error = None,
        Err(error) => {
            state.persistent_error = Some(format!("Failed to persist limiter state: {error}"));
        }
    }
}

fn remaining_lock(state: &LimiterState, now_ms: u64) -> Option<u32> {
    if state.failures == 0 {
        return None;
    }
    let last = state.last_failure_at?;
    let delay = Limiter::delay_for(state.failures);
    let end = last.saturating_add(delay);
    if end <= now_ms {
        return None;
    }
    let remaining = end.saturating_sub(now_ms).clamp(1, MAX_DELAY_MS);
    Some(remaining as u32)
}

fn status_from_state(state: &LimiterState, now_ms: u64) -> LimiterStatus {
    if state.corrupt {
        return LimiterStatus {
            failures: state.failures,
            locked: true,
            retry_after_ms: MAX_DELAY_MS as u32,
            persistent_error: state.persistent_error.clone(),
        };
    }
    match remaining_lock(state, now_ms) {
        Some(remaining) => LimiterStatus {
            failures: state.failures,
            locked: true,
            retry_after_ms: remaining,
            persistent_error: state.persistent_error.clone(),
        },
        None => LimiterStatus {
            failures: state.failures,
            locked: false,
            retry_after_ms: 0,
            persistent_error: state.persistent_error.clone(),
        },
    }
}

#[cfg(test)]
#[path = "limiter_tests.rs"]
mod tests;
