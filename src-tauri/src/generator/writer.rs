use chrono::Local;
use serde::Serialize;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

pub fn config_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Ok(appdata) = std::env::var("APPDATA") {
            return PathBuf::from(appdata).join("mpv");
        }
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    PathBuf::from(home).join(".config").join("mpv")
}

pub fn backup_file(path: &Path) -> Option<PathBuf> {
    if !path.exists() {
        return None;
    }
    let stamp = Local::now().format("%Y%m%d-%H%M%S-%3f").to_string();
    let name = path.file_name()?.to_string_lossy().to_string();
    let backup = path.with_file_name(format!("{}.bak-{}", name, stamp));
    fs::copy(path, &backup).ok()?;
    Some(backup)
}

pub fn write_atomic(path: &Path, content: &str) -> Result<(), String> {
    write_atomic_bytes(path, content.as_bytes())
}

pub fn write_atomic_bytes(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension(format!("tmp-{}", Local::now().timestamp()));
    {
        let mut file = fs::File::create(&tmp).map_err(|e| e.to_string())?;
        file.write_all(bytes).map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
    }
    // Atomically replace `path` with `tmp`. We deliberately do NOT remove the
    // original first: rename must replace it in one step, so a failure never
    // leaves the user with a missing/corrupt file. (Rust's fs::rename replaces
    // an existing destination atomically on Windows and Unix.)
    fs::rename(&tmp, path).map_err(|e| e.to_string())?;
    Ok(())
}

fn latest_backup(path: &Path) -> Option<PathBuf> {
    let dir = path.parent()?;
    let stem = path.file_name()?.to_string_lossy().to_string();
    let mut candidates: Vec<PathBuf> = fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.starts_with(&format!("{}.bak-", stem)))
                .unwrap_or(false)
        })
        .collect();
    candidates.sort();
    candidates.pop()
}

pub fn rollback() -> Result<Vec<String>, String> {
    let dir = config_dir();
    let mut restored = Vec::new();
    for name in ["mpv.conf", "input.conf"] {
        let target = dir.join(name);
        if let Some(backup) = latest_backup(&target) {
            fs::copy(&backup, &target).map_err(|e| e.to_string())?;
            restored.push(format!("restored {} from {}", name, backup.display()));
        }
    }
    Ok(restored)
}

/// A backup file shown in the UI's backup manager.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct BackupEntry {
    pub file: String,
    /// `mpv` or `input`.
    pub kind: String,
    /// Human-readable local timestamp taken from the file name.
    pub timestamp: String,
    /// Size in bytes.
    pub size: u64,
}

/// Return `(kind, raw stamp)` for a valid backup file name, else `None`.
fn parse_backup_name(name: &str) -> Option<(&'static str, &str)> {
    let (kind, stamp) = if let Some(stamp) = name.strip_prefix("mpv.conf.bak-") {
        ("mpv", stamp)
    } else if let Some(stamp) = name.strip_prefix("input.conf.bak-") {
        ("input", stamp)
    } else {
        return None;
    };
    // YYYYMMDD-HHMMSS-mmm
    let bytes = stamp.as_bytes();
    let is_stamp = bytes.len() == 19
        && bytes[8] == b'-'
        && bytes[15] == b'-'
        && bytes
            .iter()
            .enumerate()
            .all(|(i, b)| i == 8 || i == 15 || b.is_ascii_digit());
    if is_stamp {
        Some((kind, stamp))
    } else {
        None
    }
}

/// A plain file name is required: no separators, no `..`, no drive prefix.
fn is_plain_file_name(file: &str) -> bool {
    !file.is_empty()
        && !file.contains(['\\', '/'])
        && !file.contains("..")
        && Path::new(file)
            .file_name()
            .and_then(|name| name.to_str())
            .map(|name| name == file)
            .unwrap_or(false)
}

fn pretty_timestamp(stamp: &str) -> String {
    chrono::NaiveDateTime::parse_from_str(&stamp[..15], "%Y%m%d-%H%M%S")
        .map(|dt| dt.format("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_else(|_| stamp.to_string())
}

/// List backups in `dir`, newest first.
pub fn list_backups_in(dir: &Path) -> Vec<BackupEntry> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut backups: Vec<(String, BackupEntry)> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().to_string();
            let (kind, stamp) = parse_backup_name(&name)?;
            let size = entry.metadata().ok().map(|m| m.len()).unwrap_or(0);
            let entry = BackupEntry {
                file: name.clone(),
                kind: kind.to_string(),
                timestamp: pretty_timestamp(stamp),
                size,
            };
            Some((stamp.to_string(), entry))
        })
        .collect();
    // Newest first: the stamp sorts lexicographically, then the name breaks ties.
    backups.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.file.cmp(&a.1.file)));
    backups.into_iter().map(|(_, entry)| entry).collect()
}

/// List backups for the real mpv config directory.
pub fn list_backups() -> Vec<BackupEntry> {
    list_backups_in(&config_dir())
}

/// Restore a single backup by file name. The current target is backed up first,
/// then replaced atomically.
pub fn restore_backup_in(dir: &Path, file: &str) -> Result<(), String> {
    let (kind, _) = parse_backup_name(file)
        .filter(|_| is_plain_file_name(file))
        .ok_or_else(|| format!("not a Framefolk backup file: {file}"))?;
    let source = dir.join(file);
    if !source.is_file() {
        return Err(format!("backup not found: {file}"));
    }
    let target_name = match kind {
        "mpv" => "mpv.conf",
        _ => "input.conf",
    };
    let target = dir.join(target_name);
    let content = fs::read(&source).map_err(|e| e.to_string())?;

    // Never lose the current config: back it up before replacing it.
    // If the safety copy cannot be made, abort without touching the target.
    if target.exists() {
        backup_file(&target).ok_or_else(|| {
            format!(
                "could not create a safety backup of {}; restore aborted",
                target.display()
            )
        })?;
    }
    write_atomic_bytes(&target, &content)
}

/// Restore a single backup from the real mpv config directory.
pub fn restore_backup(file: &str) -> Result<(), String> {
    restore_backup_in(&config_dir(), file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    // Build a unique temp directory per test run to avoid collisions.
    fn temp_dir(tag: &str) -> PathBuf {
        let stamp = Local::now().format("%Y%m%d-%H%M%S-%f");
        let dir = std::env::temp_dir().join(format!("framefolk-test-{}-{}", tag, stamp));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn write_atomic_creates_parent_and_content() {
        let dir = temp_dir("atomic");
        let path = dir.join("nested").join("mpv.conf");

        write_atomic(&path, "hello\n").unwrap();

        assert_eq!(fs::read_to_string(&path).unwrap(), "hello\n");
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn write_atomic_overwrites_existing() {
        let dir = temp_dir("overwrite");
        let path = dir.join("mpv.conf");
        fs::write(&path, "old").unwrap();

        write_atomic(&path, "new").unwrap();

        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn backup_file_creates_timestamped_copy() {
        let dir = temp_dir("backup");
        let path = dir.join("mpv.conf");
        fs::write(&path, "original").unwrap();

        let backup = backup_file(&path).expect("backup should be created");

        assert!(backup.exists());
        assert_eq!(fs::read_to_string(&backup).unwrap(), "original");
        let name = backup.file_name().unwrap().to_string_lossy();
        assert!(name.starts_with("mpv.conf.bak-"));
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn backup_file_returns_none_when_missing() {
        let dir = temp_dir("nobackup");
        let path = dir.join("does-not-exist.conf");
        assert!(backup_file(&path).is_none());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn latest_backup_picks_newest() {
        let dir = temp_dir("latest");
        let target = dir.join("mpv.conf");
        fs::write(&target, "current").unwrap();
        // Two backups with different (sortable) timestamp suffixes.
        fs::write(dir.join("mpv.conf.bak-20260101-000000"), "older").unwrap();
        fs::write(dir.join("mpv.conf.bak-20260102-000000"), "newer").unwrap();

        let picked = latest_backup(&target).expect("a backup should be found");
        assert_eq!(fs::read_to_string(&picked).unwrap(), "newer");
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn list_backups_sorts_newest_first_and_detects_kind() {
        let dir = temp_dir("list");
        fs::write(dir.join("mpv.conf.bak-20260101-000000-001"), "m1").unwrap();
        fs::write(dir.join("mpv.conf.bak-20260103-000000-002"), "m3").unwrap();
        fs::write(dir.join("input.conf.bak-20260102-000000-003"), "i2").unwrap();
        fs::write(dir.join("notes.txt"), "ignore me").unwrap();

        let list = list_backups_in(&dir);

        assert_eq!(list.len(), 3);
        assert_eq!(list[0].timestamp, "2026-01-03 00:00:00");
        assert_eq!(list[1].timestamp, "2026-01-02 00:00:00");
        assert_eq!(list[2].timestamp, "2026-01-01 00:00:00");
        assert_eq!(list[0].kind, "mpv");
        assert_eq!(list[1].kind, "input");
        assert_eq!(list[0].size, 2);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn restore_backup_restores_file_and_backs_up_current() {
        let dir = temp_dir("restore");
        fs::write(dir.join("mpv.conf"), "current").unwrap();
        fs::write(dir.join("mpv.conf.bak-20260101-000000-001"), "older").unwrap();

        restore_backup_in(&dir, "mpv.conf.bak-20260101-000000-001").unwrap();

        assert_eq!(fs::read_to_string(dir.join("mpv.conf")).unwrap(), "older");
        // The replaced config was backed up before being overwritten.
        let list = list_backups_in(&dir);
        assert_eq!(list.len(), 2);
        assert!(list
            .iter()
            .any(|b| b.file != "mpv.conf.bak-20260101-000000-001"));
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn restore_backup_fails_and_leaves_target_untouched_when_backup_cannot_be_made() {
        let dir = temp_dir("restore-no-backup");
        // The current target exists but cannot be copied: `mpv.conf` is a
        // directory, so making the timestamped safety copy fails.
        let target = dir.join("mpv.conf");
        fs::create_dir_all(&target).unwrap();
        fs::write(target.join("sentinel.txt"), "keep me").unwrap();
        fs::write(dir.join("mpv.conf.bak-20260101-000000-001"), "older").unwrap();

        let result = restore_backup_in(&dir, "mpv.conf.bak-20260101-000000-001");

        // The failure must come from the safety backup step, not from the later
        // rename (which would fail on a directory anyway): assert the exact
        // message `restore_backup_in` returns in that case.
        let err = result.expect_err("restore must fail when backup fails");
        assert!(
            err.contains("could not create a safety backup") && err.contains("restore aborted"),
            "unexpected error: {err}"
        );
        // The target was not overwritten or replaced.
        assert!(target.is_dir(), "target must still exist, untouched");
        assert_eq!(
            fs::read_to_string(target.join("sentinel.txt")).unwrap(),
            "keep me"
        );
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn restore_backup_rejects_unsafe_or_non_backup_names() {
        let dir = temp_dir("reject");
        for name in [
            "..\\evil",
            "C:\\x",
            "mpv.conf",
            "../mpv.conf.bak-20260101-000000-001",
        ] {
            let result = restore_backup_in(&dir, name);
            assert!(result.is_err(), "{name} must be rejected");
        }
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn restore_backup_rejects_missing_file() {
        let dir = temp_dir("missingrestore");
        let result = restore_backup_in(&dir, "input.conf.bak-20260101-000000-001");
        assert!(result.is_err());
        fs::remove_dir_all(&dir).ok();
    }
}
