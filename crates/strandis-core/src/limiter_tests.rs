//! Unit tests for the persisted host authentication limiter.

use super::*;
use std::fs;

struct TempData {
    dir: PathBuf,
}

impl TempData {
    fn new(tag: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("strandis-limiter-{tag}-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("create temp dir");
        Self { dir }
    }
}

impl Drop for TempData {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn failed_reset_persistence_keeps_limiter_locked() {
    let temp = TempData::new("reset-fail");
    let limiter = Limiter::load(&temp.dir);
    let failed = limiter.record_failure(10_000);
    assert!(failed.locked);
    assert_eq!(failed.failures, 1);
    assert_eq!(limiter.check(10_500), Err(500));

    let status = limiter.reset_with(10_500, |_, _| Err("disk full".to_string()));
    assert_eq!(status.failures, 1);
    assert!(status.locked);
    assert_eq!(status.retry_after_ms, 500);
    assert!(status
        .persistent_error
        .as_deref()
        .is_some_and(|message| message.contains("disk full")));
    assert_eq!(limiter.check(10_500), Err(500));
    assert!(!limiter.is_corrupt());

    let on_disk = Limiter::load(&temp.dir);
    assert_eq!(on_disk.status(10_500).failures, 1);
    assert!(on_disk.status(10_500).locked);

    let cleared = limiter.reset(20_000);
    assert!(!cleared.locked);
    assert_eq!(cleared.failures, 0);
    assert!(cleared.persistent_error.is_none());
    assert_eq!(Limiter::load(&temp.dir).status(20_000).failures, 0);
}

#[test]
fn corrupt_reset_failure_stays_locked_until_persisted() {
    let temp = TempData::new("corrupt-fail");
    fs::write(temp.dir.join(FILE_NAME), b"not-json").unwrap();
    let limiter = Limiter::load(&temp.dir);
    assert!(limiter.is_corrupt());

    let status = limiter.reset_with(10_000, |_, _| Err("write denied".to_string()));
    assert!(status.locked);
    assert_eq!(status.retry_after_ms, MAX_DELAY_MS as u32);
    assert!(status.persistent_error.is_some());
    assert!(limiter.is_corrupt());
    assert_eq!(limiter.check(10_000), Err(MAX_DELAY_MS as u32));

    let cleared = limiter.reset(10_000);
    assert!(!limiter.is_corrupt());
    assert!(!cleared.locked);
    assert!(cleared.persistent_error.is_none());
}

#[test]
fn inconsistent_limiter_files_are_corrupt_until_reset() {
    for content in [
        r#"{"failures":3}"#,
        r#"{"failures":3,"lastFailureAt":null}"#,
        r#"{"failures":0,"lastFailureAt":1700000000000}"#,
    ] {
        let temp = TempData::new("inconsistent");
        fs::write(temp.dir.join(FILE_NAME), content).unwrap();
        let limiter = Limiter::load(&temp.dir);
        assert!(limiter.is_corrupt(), "content: {content}");
        let status = limiter.status(5_000);
        assert!(status.locked, "content: {content}");
        assert_eq!(status.retry_after_ms, MAX_DELAY_MS as u32);
        assert!(status.persistent_error.is_some());
        assert_eq!(limiter.check(5_000), Err(MAX_DELAY_MS as u32));

        let recorded = limiter.record_failure(5_000);
        assert!(recorded.locked);
        assert!(limiter.is_corrupt());
        assert_eq!(
            fs::read_to_string(temp.dir.join(FILE_NAME)).unwrap(),
            content
        );

        let reset = limiter.reset(5_000);
        assert!(!reset.locked);
        assert_eq!(reset.failures, 0);
        assert!(reset.persistent_error.is_none());
        let reloaded = Limiter::load(&temp.dir);
        assert!(!reloaded.is_corrupt());
        assert_eq!(reloaded.status(5_000).failures, 0);
        assert!(reloaded.check(5_000).is_ok());
    }
}

#[test]
fn fresh_and_consistent_files_load_clean() {
    let temp = TempData::new("fresh");
    let fresh = Limiter::load(&temp.dir);
    assert!(!fresh.is_corrupt());
    assert!(fresh.check(0).is_ok());

    fs::write(
        temp.dir.join(FILE_NAME),
        br#"{"failures":0,"lastFailureAt":null}"#,
    )
    .unwrap();
    let zero = Limiter::load(&temp.dir);
    assert!(!zero.is_corrupt());
    assert!(zero.check(0).is_ok());

    fs::write(
        temp.dir.join(FILE_NAME),
        br#"{"failures":2,"lastFailureAt":1000}"#,
    )
    .unwrap();
    let consistent = Limiter::load(&temp.dir);
    assert!(!consistent.is_corrupt());
    assert_eq!(consistent.status(2_500).retry_after_ms, 500);
    assert_eq!(consistent.status(2_999).retry_after_ms, 1);
    assert!(!consistent.status(3_000).locked);
}

#[test]
fn slow_persistence_does_not_shorten_lock_window() {
    let temp = TempData::new("anchor");
    let limiter = Limiter::load(&temp.dir);
    let clock = std::cell::Cell::new(5_000u64);
    let delays = [1_250u64, 1_000, 0];
    let mut write_index = 0usize;
    let status = limiter.record_failure_anchored(
        || clock.get(),
        |path, file| {
            let delay = delays.get(write_index).copied().unwrap_or(0);
            write_index += 1;
            clock.set(clock.get() + delay);
            persist_file(path, file)
        },
    );
    assert_eq!(write_index, 3);
    assert_eq!(status.failures, 1);
    assert!(status.locked);
    assert_eq!(status.retry_after_ms, 1_000);
    assert_eq!(limiter.check(7_250), Err(1_000));
    assert_eq!(limiter.check(7_750), Err(500));
    assert!(limiter.check(8_250).is_ok());
    let reloaded = Limiter::load(&temp.dir);
    assert_eq!(reloaded.status(7_250).retry_after_ms, 1_000);
    assert!(reloaded.status(8_249).locked);
    assert!(!reloaded.status(8_250).locked);
}

#[test]
fn fast_persistence_anchors_after_single_write() {
    let temp = TempData::new("anchor-fast");
    let limiter = Limiter::load(&temp.dir);
    let clock = std::cell::Cell::new(10_000u64);
    let mut writes = 0u32;
    let status = limiter.record_failure_anchored(
        || clock.get(),
        |path, file| {
            writes += 1;
            clock.set(clock.get() + 5);
            persist_file(path, file)
        },
    );
    assert_eq!(writes, 1);
    assert_eq!(status.failures, 1);
    assert!(status.locked);
    assert_eq!(status.retry_after_ms, 1_000);
    assert_eq!(limiter.check(10_005), Err(1_000));
    assert_eq!(limiter.check(11_004), Err(1));
    assert!(limiter.check(11_005).is_ok());
    let reloaded = Limiter::load(&temp.dir);
    assert!(reloaded.status(10_005).locked);
    assert_eq!(reloaded.status(10_005).retry_after_ms, 995);
}

#[test]
fn slow_final_persistence_still_anchors_returned_status() {
    let temp = TempData::new("anchor-final-slow");
    let limiter = Limiter::load(&temp.dir);
    let clock = std::cell::Cell::new(5_000u64);
    let delays = [1_250u64, 1_000, 500];
    let mut write_index = 0usize;
    let status = limiter.record_failure_anchored(
        || clock.get(),
        |path, file| {
            let delay = delays[write_index];
            write_index += 1;
            clock.set(clock.get() + delay);
            persist_file(path, file)
        },
    );
    assert_eq!(write_index, 3);
    assert!(status.locked);
    assert_eq!(status.retry_after_ms, 1_000);
    assert_eq!(limiter.check(7_750), Err(1_000));
    assert_eq!(limiter.check(8_749), Err(1));
    assert!(limiter.check(8_750).is_ok());
    // The last allowed write was slow, so the file predates completion; the
    // in-memory status still enforces the full delay from when it returned.
    let reloaded = Limiter::load(&temp.dir);
    assert_eq!(reloaded.status(7_750).retry_after_ms, 500);
}

#[test]
fn anchored_failure_preserves_corrupt_state_without_writing() {
    let temp = TempData::new("anchor-corrupt");
    fs::write(temp.dir.join(FILE_NAME), b"not-json").unwrap();
    let limiter = Limiter::load(&temp.dir);
    let mut persisted = false;
    let status = limiter.record_failure_anchored(
        || 9_000,
        |_, _| {
            persisted = true;
            Ok(())
        },
    );
    assert!(!persisted);
    assert!(status.locked);
    assert_eq!(status.retry_after_ms, MAX_DELAY_MS as u32);
    assert!(limiter.is_corrupt());
    assert_eq!(
        fs::read_to_string(temp.dir.join(FILE_NAME)).unwrap(),
        "not-json"
    );
}
