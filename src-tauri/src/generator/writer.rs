use chrono::Local;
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
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension(format!("tmp-{}", Local::now().timestamp()));
    {
        let mut file = fs::File::create(&tmp).map_err(|e| e.to_string())?;
        file.write_all(content.as_bytes())
            .map_err(|e| e.to_string())?;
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
}
