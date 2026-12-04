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
    let stamp = Local::now().format("%Y%m%d-%H%M%S").to_string();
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
    if path.exists() {
        fs::remove_file(path).map_err(|e| e.to_string())?;
    }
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
