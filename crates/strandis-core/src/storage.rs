//! Atomic JSON persistence with explicit corruption classification.

use serde::de::DeserializeOwned;
use serde::Serialize;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

/// Outcome of loading a JSON file.
pub enum JsonLoad<T> {
    Missing,
    Valid(T),
    Corrupt(String),
}

/// Reads and parses a JSON file, classifying missing and corrupt files.
pub fn read_json_file<T: DeserializeOwned>(path: &Path) -> JsonLoad<T> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return JsonLoad::Missing,
        Err(error) => return JsonLoad::Corrupt(error.to_string()),
    };
    match serde_json::from_slice::<T>(&bytes) {
        Ok(value) => JsonLoad::Valid(value),
        Err(error) => JsonLoad::Corrupt(error.to_string()),
    }
}

/// Moves a corrupt file aside as `<name>.corrupt` so a fresh file can be
/// written without losing diagnostic evidence.
pub fn quarantine_corrupt(path: &Path) {
    let backup = corrupt_backup_path(path);
    if backup.exists() {
        let _ = fs::remove_file(&backup);
    }
    let _ = fs::rename(path, &backup);
}

fn corrupt_backup_path(path: &Path) -> PathBuf {
    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string());
    path.with_file_name(format!("{file_name}.corrupt"))
}

/// Removes a file if it exists.
pub fn remove_file_if_exists(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.to_string()),
    }
}

/// Serialises `value` and atomically replaces `path` via a same-directory
/// temporary file followed by rename.
pub fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let bytes = serde_json::to_vec(value).map_err(|error| error.to_string())?;
    write_bytes_atomic(path, &bytes)
}

/// Writes raw bytes atomically into `path`.
pub fn write_bytes_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| "target path has no parent directory".to_string())?;
    fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    let temp = temporary_path(path);
    if let Err(error) = write_and_sync(&temp, bytes) {
        let _ = fs::remove_file(&temp);
        return Err(error);
    }
    if let Err(error) = replace_temp(&temp, path) {
        let _ = fs::remove_file(&temp);
        return Err(error);
    }
    Ok(())
}

/// Replaces `path` with the already-synced temporary file. When the direct
/// rename fails (for example because the destination exists and is locked by
/// another process), the existing destination is moved aside to a backup
/// instead of being deleted, then restored if the replacement rename fails.
fn replace_temp(temp: &Path, path: &Path) -> Result<(), String> {
    replace_with(temp, path, &|from, to| fs::rename(from, to))
}

fn replace_with<F>(temp: &Path, path: &Path, rename: &F) -> Result<(), String>
where
    F: Fn(&Path, &Path) -> std::io::Result<()>,
{
    let first_error = match rename(temp, path) {
        Ok(()) => return Ok(()),
        Err(error) => error,
    };
    let backup = backup_path(path);
    let moved_backup = match rename(path, &backup) {
        Ok(()) => true,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
        Err(error) => {
            return Err(format!(
                "replace failed: {first_error}; existing file could not be preserved: {error}"
            ));
        }
    };
    match rename(temp, path) {
        Ok(()) => {
            if moved_backup {
                let _ = fs::remove_file(&backup);
            }
            Ok(())
        }
        Err(second_error) => {
            if moved_backup {
                if let Err(restore_error) = rename(&backup, path) {
                    return Err(format!(
                        "replace failed: {first_error}; backup restore failed: {restore_error}; backup kept at {}",
                        backup.display()
                    ));
                }
            }
            Err(format!(
                "replace failed: {first_error}; retry failed: {second_error}"
            ))
        }
    }
}

fn temporary_path(path: &Path) -> PathBuf {
    path.with_file_name(format!(
        "{}.tmp-{}",
        file_stem_lossy(path),
        uuid::Uuid::new_v4()
    ))
}

fn backup_path(path: &Path) -> PathBuf {
    path.with_file_name(format!(
        "{}.bak-{}",
        file_stem_lossy(path),
        uuid::Uuid::new_v4()
    ))
}

fn file_stem_lossy(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string())
}

fn write_and_sync(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut file = File::create(path).map_err(|error| error.to_string())?;
    file.write_all(bytes).map_err(|error| error.to_string())?;
    file.sync_all().map_err(|error| error.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(tag: &str) -> Self {
            let path = std::env::temp_dir()
                .join(format!("strandis-storage-{tag}-{}", uuid::Uuid::new_v4()));
            fs::create_dir_all(&path).expect("create temp dir");
            Self { path }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    fn backup_entries(dir: &Path) -> Vec<String> {
        fs::read_dir(dir)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.contains(".bak-"))
            .collect()
    }

    #[test]
    fn write_bytes_atomic_replaces_and_cleans_temp_files() {
        let temp = TempDir::new("replace");
        let target = temp.path.join("state.json");
        write_bytes_atomic(&target, b"first").unwrap();
        write_bytes_atomic(&target, b"second").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"second");
        assert!(backup_entries(&temp.path).is_empty());
        let names: Vec<String> = fs::read_dir(&temp.path)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["state.json".to_string()]);
    }

    #[test]
    fn replace_falls_back_to_backup_and_removes_it_on_success() {
        let temp = TempDir::new("backup-success");
        let target = temp.path.join("state.json");
        let staged = temp.path.join("state.tmp");
        fs::write(&target, b"old").unwrap();
        fs::write(&staged, b"new").unwrap();
        let attempts = AtomicUsize::new(0);
        let result = replace_with(&staged, &target, &|from, to| {
            if from == staged.as_path() && attempts.fetch_add(1, Ordering::SeqCst) == 0 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::AlreadyExists,
                    "simulated first rename failure",
                ));
            }
            fs::rename(from, to)
        });
        assert!(result.is_ok(), "result: {result:?}");
        assert_eq!(fs::read(&target).unwrap(), b"new");
        assert!(!staged.exists());
        assert!(backup_entries(&temp.path).is_empty());
    }

    #[test]
    fn replace_restores_backup_when_second_rename_fails() {
        let temp = TempDir::new("restore");
        let target = temp.path.join("state.json");
        let staged = temp.path.join("state.tmp");
        fs::write(&target, b"old").unwrap();
        fs::write(&staged, b"new").unwrap();
        let result = replace_with(&staged, &target, &|from, to| {
            if from == staged.as_path() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "simulated rename failure",
                ));
            }
            fs::rename(from, to)
        });
        assert!(result.is_err());
        assert_eq!(fs::read(&target).unwrap(), b"old");
        assert_eq!(fs::read(&staged).unwrap(), b"new");
        assert!(backup_entries(&temp.path).is_empty());
    }

    #[test]
    fn replace_keeps_destination_when_backup_move_fails() {
        let temp = TempDir::new("preserve-fail");
        let target = temp.path.join("state.json");
        let staged = temp.path.join("state.tmp");
        fs::write(&target, b"old").unwrap();
        fs::write(&staged, b"new").unwrap();
        let result = replace_with(&staged, &target, &|from, to| {
            if from == staged.as_path() || from == target.as_path() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "simulated rename failure",
                ));
            }
            fs::rename(from, to)
        });
        assert!(result.is_err());
        assert_eq!(fs::read(&target).unwrap(), b"old");
        assert_eq!(fs::read(&staged).unwrap(), b"new");
        assert!(backup_entries(&temp.path).is_empty());
    }

    #[test]
    fn failed_restore_keeps_backup_file() {
        let temp = TempDir::new("restore-fail");
        let target = temp.path.join("state.json");
        let staged = temp.path.join("state.tmp");
        fs::write(&target, b"old").unwrap();
        fs::write(&staged, b"new").unwrap();
        let result = replace_with(&staged, &target, &|from, to| {
            if from == staged.as_path() {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "simulated rename failure",
                ));
            }
            if from
                .file_name()
                .is_some_and(|name| name.to_string_lossy().contains(".bak-"))
            {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "simulated restore failure",
                ));
            }
            fs::rename(from, to)
        });
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("backup kept at"));
        assert!(!target.exists());
        let backups = backup_entries(&temp.path);
        assert_eq!(backups.len(), 1);
        let backup_content = fs::read(temp.path.join(&backups[0])).unwrap();
        assert_eq!(backup_content, b"old");
    }
}
