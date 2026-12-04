use crate::model::ValidationReport;
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn find_mpv() -> Result<PathBuf, String> {
    let candidates = [
        r"C:\Program Files\mpv\mpv.exe",
        r"C:\Program Files (x86)\mpv\mpv.exe",
    ];
    for c in candidates {
        let p = PathBuf::from(c);
        if p.exists() {
            return Ok(p);
        }
    }
    if let Ok(path_var) = std::env::var("PATH") {
        for part in path_var.split(';') {
            let p = Path::new(part).join("mpv.exe");
            if p.exists() {
                return Ok(p);
            }
        }
    }
    Err("mpv.exe not found".into())
}

pub fn validate(config_path: &Path) -> ValidationReport {
    let mut messages = Vec::new();
    let mpv = match find_mpv() {
        Ok(p) => p,
        Err(e) => {
            messages.push(format!("mpv: {} (validation skipped)", e));
            return ValidationReport {
                ok: false,
                messages,
            };
        }
    };

    match Command::new(&mpv).arg("--version").output() {
        Ok(o) if o.status.success() => {
            let first = String::from_utf8_lossy(&o.stdout)
                .lines()
                .next()
                .unwrap_or("mpv version unknown")
                .to_string();
            messages.push(first);
        }
        Ok(_) => messages.push("mpv --version failed".into()),
        Err(e) => messages.push(format!("mpv --version error: {}", e)),
    }

    let config_dir = config_path
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_default();
    match Command::new(&mpv)
        .arg(format!("--config-dir={}", config_dir.display()))
        .arg("--profile=help")
        .output()
    {
        Ok(o) if o.status.success() => messages.push("config profiles accepted".into()),
        Ok(o) => messages.push(format!(
            "config check returned {}: {}",
            o.status,
            String::from_utf8_lossy(&o.stderr).trim()
        )),
        Err(e) => messages.push(format!("config check error: {}", e)),
    }

    let ok = messages
        .iter()
        .any(|m| m.starts_with("mpv ") || m.contains("mpv "));
    ValidationReport { ok, messages }
}
