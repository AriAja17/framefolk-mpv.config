use crate::model::ValidationReport;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Executable name differs per OS.
fn mpv_exe_name() -> &'static str {
    if cfg!(windows) {
        "mpv.exe"
    } else {
        "mpv"
    }
}

/// Locate `exe` by scanning a `PATH`-style string. `std::env::split_paths`
/// splits on `;` (Windows) or `:` (Unix) automatically. Pure + testable.
pub fn find_in_path(exe: &str, path_var: &str) -> Option<PathBuf> {
    for part in std::env::split_paths(path_var) {
        if part.as_os_str().is_empty() {
            continue;
        }
        let candidate = part.join(exe);
        if candidate.exists() {
            return Some(candidate);
        }
    }
    None
}

/// Find the mpv executable. Checks OS-specific standard locations, then PATH.
pub fn find_mpv() -> Result<PathBuf, String> {
    let exe = mpv_exe_name();
    let mut candidates: Vec<PathBuf> = Vec::new();

    #[cfg(windows)]
    {
        candidates.push(PathBuf::from(r"C:\Program Files\mpv\mpv.exe"));
        candidates.push(PathBuf::from(r"C:\Program Files (x86)\mpv\mpv.exe"));
    }
    #[cfg(target_os = "macos")]
    {
        candidates.push(PathBuf::from("/usr/local/bin/mpv"));
        candidates.push(PathBuf::from("/opt/homebrew/bin/mpv"));
        candidates.push(PathBuf::from("/opt/local/bin/mpv"));
    }
    #[cfg(target_os = "linux")]
    {
        candidates.push(PathBuf::from("/usr/bin/mpv"));
        candidates.push(PathBuf::from("/usr/local/bin/mpv"));
        candidates.push(PathBuf::from("/snap/bin/mpv"));
    }

    for c in &candidates {
        if c.exists() {
            return Ok(c.clone());
        }
    }

    if let Ok(path_var) = std::env::var("PATH") {
        if let Some(found) = find_in_path(exe, &path_var) {
            return Ok(found);
        }
    }

    Err(format!("{exe} not found"))
}

/// Parse option keys out of an mpv.conf text.
///
/// Skips blank lines, comment lines, and `[section]` headers. For a line with
/// `=`, the trimmed text before the first `=` is the key.
pub fn option_keys(mpv_conf: &str) -> Vec<String> {
    let mut keys = Vec::new();
    for line in mpv_conf.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('[') {
            continue;
        }
        if let Some((key, _)) = trimmed.split_once('=') {
            let key = key.trim();
            if !key.is_empty() {
                keys.push(key.to_string());
            }
        }
    }
    keys
}

/// Keys from `mpv_conf` that are not present in `available`, deduplicated and
/// sorted. Reporting only: callers decide what to do with this.
///
/// mpv.conf meta directives are not reported by `mpv --list-options`, so they
/// are always treated as supported and never flagged.
pub fn unsupported_options(mpv_conf: &str, available: &[String]) -> Vec<String> {
    const META_DIRECTIVES: [&str; 5] = [
        "profile",
        "profile-desc",
        "profile-restore",
        "profile-cond",
        "include",
    ];
    let known: HashSet<&str> = available.iter().map(String::as_str).collect();
    let mut unsupported: Vec<String> = option_keys(mpv_conf)
        .into_iter()
        .filter(|key| !META_DIRECTIVES.contains(&key.as_str()) && !known.contains(key.as_str()))
        .collect();
    unsupported.sort_unstable();
    unsupported.dedup();
    unsupported
}

/// Parse option names from `mpv --list-options` output.
///
/// Observed format: a header (`Options:`), then one option per line with the
/// name as the first whitespace-delimited token prefixed with `--`, e.g.
/// ` --vo                             Object settings list (default: )`.
fn parse_available_options(text: &str) -> Vec<String> {
    let mut available = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        let Some(rest) = trimmed.strip_prefix("--") else {
            continue;
        };
        let name = rest.split_whitespace().next().unwrap_or("");
        if !name.is_empty() {
            available.push(name.to_string());
        }
    }
    available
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

    // Success requires BOTH a working mpv and a config that mpv accepts.
    // A passing --version alone must never be reported as success.
    let mut version_ok = false;
    match Command::new(&mpv).arg("--version").output() {
        Ok(o) if o.status.success() => {
            let first = String::from_utf8_lossy(&o.stdout)
                .lines()
                .next()
                .unwrap_or("mpv version unknown")
                .to_string();
            messages.push(first);
            version_ok = true;
        }
        Ok(_) => messages.push("mpv --version failed".into()),
        Err(e) => messages.push(format!("mpv --version error: {}", e)),
    }

    let config_dir = config_path
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_default();
    let mut profile_ok = false;
    match Command::new(&mpv)
        .arg(format!("--config-dir={}", config_dir.display()))
        .arg("--profile=help")
        .output()
    {
        Ok(o) if o.status.success() => {
            messages.push("config profiles accepted".into());
            profile_ok = true;
        }
        Ok(o) => messages.push(format!(
            "config check returned {}: {}",
            o.status,
            String::from_utf8_lossy(&o.stderr).trim()
        )),
        Err(e) => messages.push(format!("config check error: {}", e)),
    }

    // ADR-007: report options the installed mpv does not know. This is
    // informational only and does not affect `ok`.
    match Command::new(&mpv).arg("--list-options").output() {
        Ok(o) if o.status.success() => {
            let available = parse_available_options(&String::from_utf8_lossy(&o.stdout));
            if let Ok(conf) = std::fs::read_to_string(config_path) {
                let unsupported = unsupported_options(&conf, &available);
                if !unsupported.is_empty() {
                    messages.push(format!("unsupported options: {}", unsupported.join(", ")));
                }
            }
        }
        Ok(_) => messages.push("mpv --list-options failed (options not checked)".into()),
        Err(e) => messages.push(format!("mpv --list-options error: {}", e)),
    }

    let ok = version_ok && profile_ok;
    ValidationReport { ok, messages }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn exe_name_matches_os() {
        if cfg!(windows) {
            assert_eq!(mpv_exe_name(), "mpv.exe");
        } else {
            assert_eq!(mpv_exe_name(), "mpv");
        }
    }

    #[test]
    fn find_in_path_finds_existing() {
        let dir = std::env::temp_dir().join(format!("ff-path-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let exe = mpv_exe_name();
        let target = dir.join(exe);
        fs::write(&target, b"").unwrap();

        let path_var = dir.to_string_lossy().to_string();
        assert_eq!(find_in_path(exe, &path_var), Some(target));

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn find_in_path_none_when_absent() {
        assert!(find_in_path(mpv_exe_name(), "/definitely/not/here").is_none());
    }

    #[test]
    fn option_keys_skips_sections_comments_and_blanks() {
        let conf = "\
# AUTO-GENERATED by Framefolk. Do not edit manually.

[auto-intel-sdr]
profile-desc=\"Intel GPU\"
vo=gpu-next
tone-mapping = bt.2446a
sub-file=C:/media/movie.ass
";
        let keys = option_keys(conf);
        assert_eq!(keys, vec!["profile-desc", "vo", "tone-mapping", "sub-file"]);
    }

    #[test]
    fn unsupported_options_filters_dedups_and_sorts() {
        let conf = "\
vo=gpu-next
made-up-option=1
zzz=2
made-up-option=3
hdr-compute-peak=auto
";
        let available = vec![
            "vo".to_string(),
            "hdr-compute-peak".to_string(),
            "ao".to_string(),
        ];

        let unsupported = unsupported_options(conf, &available);

        assert_eq!(unsupported, vec!["made-up-option", "zzz"]);
    }

    #[test]
    fn unsupported_options_ignores_mpv_conf_meta_directives() {
        let conf = "\
profile=auto-intel-sdr

[auto-intel-sdr]
profile-desc=\"x\"
profile-restore=copy-equal
no-such-opt=1
";
        let available: Vec<String> = Vec::new();

        let unsupported = unsupported_options(conf, &available);

        assert_eq!(unsupported, vec!["no-such-opt"]);
        for meta in ["profile", "profile-desc", "profile-restore"] {
            assert!(
                !unsupported.iter().any(|k| k == meta),
                "{meta} must never be reported as unsupported"
            );
        }
    }

    #[test]
    fn parse_available_options_reads_list_options_format() {
        // Matches the real `mpv --list-options` layout: a header, then one
        // option per line, name is the first token prefixed with `--`.
        let text = "\
Options:

 --vo                             Object settings list (default: )
 --tone-mapping                   Choices: auto clip (default: auto)
    --af-add

Total: 1288 options
";
        let available = parse_available_options(text);
        assert!(available.contains(&"vo".to_string()));
        assert!(available.contains(&"tone-mapping".to_string()));
        assert!(available.contains(&"af-add".to_string()));
        assert!(!available.contains(&"Options:".to_string()));
        assert!(!available.contains(&"Total:".to_string()));
    }
}
