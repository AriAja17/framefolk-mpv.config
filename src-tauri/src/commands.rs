use crate::detect;
use crate::generator::{merge, validator, writer};
use crate::model::*;
use crate::rules::engine;
use chrono::Local;
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};

#[tauri::command]
pub fn detect_hardware() -> Result<HardwareProfile, String> {
    Ok(detect::detect())
}

/// Apply the user's display choice to the detected profile. Out-of-range and
/// stale indexes are ignored, so an old config always keeps working.
pub fn select_display(hw: HardwareProfile, index: Option<usize>) -> HardwareProfile {
    let mut hw = hw;
    if let Some(index) = index {
        if let Some(display) = hw.displays.get(index).cloned() {
            hw.display = display;
        }
    }
    hw
}

#[tauri::command]
pub fn preview_config(answers: WizardAnswers) -> Result<GeneratedConfig, String> {
    let hw = select_display(detect::detect(), answers.display_index);
    Ok(engine::build(&hw, &answers))
}

#[tauri::command]
pub fn apply_config(config: GeneratedConfig) -> Result<ValidationReport, String> {
    let dir = writer::config_dir();
    apply_to_dir(&dir, &config, &|p| validator::validate(p))
}

/// Core of `apply_config`, with `dir` and `validate` injected for testing.
///
/// Safety (transactional): snapshot current config -> write BOTH atomically ->
/// restore on ANY write error (abort, no partial) -> validate -> restore on
/// `ok=false`. Never leaves a broken generated config or reports false success.
pub fn apply_to_dir(
    dir: &Path,
    config: &GeneratedConfig,
    validate: &dyn Fn(&Path) -> ValidationReport,
) -> Result<ValidationReport, String> {
    let mpv_conf = dir.join("mpv.conf");
    let input_conf = dir.join("input.conf");

    // Snapshot current state for restoration.
    let mpv_bak = writer::backup_file(&mpv_conf);
    let input_bak = writer::backup_file(&input_conf);

    let restore = || {
        if let Some(b) = &mpv_bak {
            let _ = std::fs::copy(b, &mpv_conf);
        }
        if let Some(b) = &input_bak {
            let _ = std::fs::copy(b, &input_conf);
        }
    };

    // 1) Merge generated content into the user's existing config so their own
    //    profiles/options/bindings survive. Missing files read as empty.
    let existing_mpv = std::fs::read_to_string(&mpv_conf).unwrap_or_default();
    let existing_input = std::fs::read_to_string(&input_conf).unwrap_or_default();
    let merged_mpv = merge::merge_mpv_conf(&existing_mpv, &config.mpv_conf);
    let merged_input = merge::merge_input_conf(&existing_input, &config.input_conf);

    // 2) Write BOTH merged files atomically. On any write error, restore the
    //    original config and abort WITHOUT leaving partial output.
    if let Err(e) = writer::write_atomic(&mpv_conf, &merged_mpv) {
        restore();
        return Err(format!("write failed; original restored: {e}"));
    }
    if let Err(e) = writer::write_atomic(&input_conf, &merged_input) {
        restore();
        return Err(format!("write failed; original restored: {e}"));
    }

    // 3) Validate with mpv headless. On validation failure, roll back so a
    //    broken generated config is never left in place.
    let mut report = validate(&mpv_conf);
    if !report.ok {
        restore();
        report
            .messages
            .push("validation failed; original config restored".into());
    }
    Ok(report)
}

#[tauri::command]
pub fn rollback() -> Result<Vec<String>, String> {
    writer::rollback()
}

#[tauri::command]
pub fn validate_config() -> Result<ValidationReport, String> {
    let mpv_conf = writer::config_dir().join("mpv.conf");
    Ok(validator::validate(&mpv_conf))
}

/// Read the user's current config without modifying anything.
pub fn read_existing_in(dir: &Path) -> ExistingConfig {
    let mpv_conf_path = dir.join("mpv.conf");
    let input_conf_path = dir.join("input.conf");
    let mpv_conf = fs::read_to_string(&mpv_conf_path).unwrap_or_default();
    let input_conf = fs::read_to_string(&input_conf_path).unwrap_or_default();
    ExistingConfig {
        exists: mpv_conf_path.exists() || input_conf_path.exists(),
        mpv_conf,
        input_conf,
        mpv_conf_path: mpv_conf_path.to_string_lossy().to_string(),
        input_conf_path: input_conf_path.to_string_lossy().to_string(),
    }
}

#[tauri::command]
pub fn read_existing_config() -> Result<ExistingConfig, String> {
    Ok(read_existing_in(&writer::config_dir()))
}

/// The exact merged text `apply_config` would write, without writing it.
pub fn preview_merged_in(dir: &Path, config: &GeneratedConfig) -> MergedPreview {
    let existing = read_existing_in(dir);
    MergedPreview {
        mpv_conf: merge::merge_mpv_conf(&existing.mpv_conf, &config.mpv_conf),
        input_conf: merge::merge_input_conf(&existing.input_conf, &config.input_conf),
    }
}

#[tauri::command]
pub fn preview_merged(config: GeneratedConfig) -> Result<MergedPreview, String> {
    Ok(preview_merged_in(&writer::config_dir(), &config))
}

/// Downloads folder when it exists, otherwise the mpv config directory.
pub fn export_dir() -> PathBuf {
    if let Ok(profile) = std::env::var("USERPROFILE") {
        let downloads = PathBuf::from(profile).join("Downloads");
        if downloads.is_dir() {
            return downloads;
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let downloads = PathBuf::from(home).join("Downloads");
        if downloads.is_dir() {
            return downloads;
        }
    }
    writer::config_dir()
}

/// Write the merged preview into `out_dir`, leaving the mpv config untouched.
/// Existing config is read from `existing_dir` (normally the mpv config dir).
pub fn save_preview_to(
    existing_dir: &Path,
    out_dir: &Path,
    config: &GeneratedConfig,
) -> Result<Vec<PathBuf>, String> {
    let preview = preview_merged_in(existing_dir, config);
    let stamp = Local::now().format("%Y%m%d-%H%M%S").to_string();
    let mpv_path = out_dir.join(format!("framefolk-preview-{stamp}-mpv.conf"));
    let input_path = out_dir.join(format!("framefolk-preview-{stamp}-input.conf"));
    writer::write_atomic(&mpv_path, &preview.mpv_conf)?;
    writer::write_atomic(&input_path, &preview.input_conf)?;
    Ok(vec![mpv_path, input_path])
}

#[tauri::command]
pub fn save_preview(config: GeneratedConfig) -> Result<String, String> {
    let paths = save_preview_to(&writer::config_dir(), &export_dir(), &config)?;
    Ok(paths
        .iter()
        .map(|path| path.to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join("\n"))
}

/// Build the diagnostics JSON payload. Pure, so it is testable without I/O.
fn diagnostics_value(
    hw: &HardwareProfile,
    validation: &ValidationReport,
    backups: &[writer::BackupEntry],
    mpv_conf: &str,
    input_conf: &str,
) -> serde_json::Value {
    json!({
        "app": {
            "name": "Framefolk",
            "version": env!("CARGO_PKG_VERSION"),
        },
        "timestamp": Local::now().format("%Y-%m-%dT%H:%M:%S%:z").to_string(),
        "os": std::env::consts::OS,
        "hardware": hw,
        "mpv_version": hw.mpv.version,
        "config_dir": hw.mpv.config_dir,
        "mpv_conf": mpv_conf,
        "input_conf": input_conf,
        "backups": backups,
        "validation": validation,
        "detection_note": hw.note,
    })
}

/// Write the payload to a timestamped JSON file inside `dir`.
fn write_diagnostics(dir: &Path, value: &serde_json::Value) -> Result<PathBuf, String> {
    let stamp = Local::now().format("%Y%m%d-%H%M%S").to_string();
    let path = dir.join(format!("framefolk-diagnostics-{stamp}.json"));
    let text = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    writer::write_atomic(&path, &text)?;
    Ok(path)
}

/// Write a diagnostics report to `dir` and return its path.
pub fn export_diagnostics_to(dir: &Path) -> Result<String, String> {
    let hw = detect::detect();
    let config_dir = writer::config_dir();
    let mpv_conf_path = config_dir.join("mpv.conf");
    let mpv_conf = fs::read_to_string(&mpv_conf_path).unwrap_or_default();
    let input_conf = fs::read_to_string(config_dir.join("input.conf")).unwrap_or_default();
    let backups = writer::list_backups_in(&config_dir);
    let validation = validator::validate(&mpv_conf_path);
    let value = diagnostics_value(&hw, &validation, &backups, &mpv_conf, &input_conf);
    let path = write_diagnostics(dir, &value)?;
    Ok(path.to_string_lossy().to_string())
}

#[tauri::command]
pub fn export_diagnostics() -> Result<String, String> {
    export_diagnostics_to(&export_dir())
}

#[tauri::command]
pub fn list_backups() -> Result<Vec<writer::BackupEntry>, String> {
    Ok(writer::list_backups())
}

#[tauri::command]
pub fn restore_backup(file: String) -> Result<(), String> {
    writer::restore_backup(&file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("ff-apply-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn cfg(mpv: &str, input: &str) -> GeneratedConfig {
        GeneratedConfig {
            mpv_conf: mpv.into(),
            input_conf: input.into(),
            profiles: vec![],
            make_default: false,
        }
    }

    fn ok_report() -> ValidationReport {
        ValidationReport {
            ok: true,
            messages: vec![],
        }
    }

    #[test]
    fn no_restore_on_success() {
        let dir = temp_dir("ok");
        fs::write(dir.join("mpv.conf"), "ORIGINAL_MPV").unwrap();
        fs::write(dir.join("input.conf"), "ORIGINAL_INPUT").unwrap();

        let report = apply_to_dir(&dir, &cfg("NEW_MPV", "NEW_INPUT"), &|_| ok_report()).unwrap();

        assert!(report.ok);
        let mpv = fs::read_to_string(dir.join("mpv.conf")).unwrap();
        let input = fs::read_to_string(dir.join("input.conf")).unwrap();
        // Merged, not replaced: new content is present and the old content is kept.
        assert!(mpv.contains("NEW_MPV") && mpv.contains("ORIGINAL_MPV"));
        assert!(input.contains("NEW_INPUT") && input.contains("ORIGINAL_INPUT"));
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn restores_original_on_validation_failure() {
        let dir = temp_dir("invalid");
        fs::write(dir.join("mpv.conf"), "ORIGINAL_MPV").unwrap();
        fs::write(dir.join("input.conf"), "ORIGINAL_INPUT").unwrap();

        let report = apply_to_dir(&dir, &cfg("NEW_MPV", "NEW_INPUT"), &|_| ValidationReport {
            ok: false,
            messages: vec!["bad".into()],
        })
        .unwrap();

        assert!(!report.ok);
        assert!(report
            .messages
            .iter()
            .any(|m| m.contains("original config restored")));
        // restored byte-for-byte
        assert_eq!(
            fs::read_to_string(dir.join("mpv.conf")).unwrap(),
            "ORIGINAL_MPV"
        );
        assert_eq!(
            fs::read_to_string(dir.join("input.conf")).unwrap(),
            "ORIGINAL_INPUT"
        );
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn no_partial_and_err_on_write_failure() {
        let dir = temp_dir("werr");
        fs::write(dir.join("input.conf"), "ORIGINAL_INPUT").unwrap();
        fs::create_dir_all(dir.join("mpv.conf")).unwrap(); // target is a dir -> rename fails

        let res = apply_to_dir(&dir, &cfg("NEW_MPV", "NEW_INPUT"), &|_| ok_report());

        assert!(res.is_err());
        // input must NOT have been touched (no partial write)
        assert_eq!(
            fs::read_to_string(dir.join("input.conf")).unwrap(),
            "ORIGINAL_INPUT"
        );
        fs::remove_dir_all(&dir).ok();
    }

    fn display(width: u32, hdr: bool) -> DisplayInfo {
        DisplayInfo {
            width,
            height: 1080,
            hdr_capable: hdr,
            edid: format!("PANEL{width}"),
            id: Some(format!("DISPLAY{width}")),
            name: Some(format!("Monitor {width}")),
            primary: Some(width == 1920),
        }
    }

    fn hw_fixture() -> HardwareProfile {
        HardwareProfile {
            os: Os::Windows,
            gpu: GpuInfo {
                vendor: "Intel".into(),
                model: "UHD Graphics 620".into(),
            },
            display: display(1920, false),
            displays: vec![display(1920, false), display(3840, true)],
            audio: AudioInfo {
                kind: "headphones".into(),
            },
            mpv: MpvInfo {
                version: "mpv v0.38.0".into(),
                config_dir: "C:/mpv".into(),
            },
            confident: true,
            note: "EDID read".into(),
        }
    }

    #[test]
    fn display_index_selects_display_and_ignores_out_of_range() {
        let hw = select_display(hw_fixture(), Some(1));
        assert_eq!(hw.display.width, 3840);
        assert!(hw.display.hdr_capable);

        // Out-of-range keeps the detected/first display.
        let hw = select_display(hw_fixture(), Some(99));
        assert_eq!(hw.display.width, 1920);

        // No index keeps the detected display.
        let hw = select_display(hw_fixture(), None);
        assert_eq!(hw.display.width, 1920);
    }

    #[test]
    fn preview_merged_in_includes_old_and_new_without_writing() {
        let dir = temp_dir("merged");
        fs::write(dir.join("mpv.conf"), "volume=80\n").unwrap();
        fs::write(dir.join("input.conf"), "F8 cycle pause\n").unwrap();
        let before: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.file_name())
            .collect();

        let preview = preview_merged_in(
            &dir,
            &cfg(
                "[auto-intel-sdr]\nvo=gpu-next\n",
                "F6  apply-profile auto-intel-sdr\n",
            ),
        );

        assert!(preview.mpv_conf.contains("volume=80"));
        assert!(preview.mpv_conf.contains("[auto-intel-sdr]"));
        assert!(preview.input_conf.contains("F8 cycle pause"));
        assert!(preview.input_conf.contains("apply-profile auto-intel-sdr"));

        // Nothing on disk changed: same files, same content.
        assert_eq!(
            fs::read_to_string(dir.join("mpv.conf")).unwrap(),
            "volume=80\n"
        );
        assert_eq!(
            fs::read_to_string(dir.join("input.conf")).unwrap(),
            "F8 cycle pause\n"
        );
        let after: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.file_name())
            .collect();
        assert_eq!(before.len(), after.len());
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn save_preview_writes_named_files_only_in_the_export_directory() {
        let config_dir = temp_dir("savepreview-config");
        let out_dir = temp_dir("savepreview-out");
        fs::write(config_dir.join("mpv.conf"), "volume=80\n").unwrap();

        let paths = save_preview_to(
            &config_dir,
            &out_dir,
            &cfg(
                "[auto-intel-sdr]\nvo=gpu-next\n",
                "F6  apply-profile auto-intel-sdr\n",
            ),
        )
        .unwrap();

        assert_eq!(paths.len(), 2);
        for path in &paths {
            let name = path.file_name().unwrap().to_string_lossy();
            assert!(
                name.starts_with("framefolk-preview-"),
                "unexpected name {name}"
            );
            assert!(name.ends_with(".conf"));
            assert_eq!(path.parent().unwrap(), out_dir);
        }
        let mpv = fs::read_to_string(&paths[0]).unwrap();
        assert!(mpv.contains("volume=80"));
        assert!(mpv.contains("vo=gpu-next"));
        // The real config is untouched and the export directory holds only our files.
        assert_eq!(
            fs::read_to_string(config_dir.join("mpv.conf")).unwrap(),
            "volume=80\n"
        );
        let out_count = fs::read_dir(&out_dir).unwrap().count();
        assert_eq!(out_count, 2);
        fs::remove_dir_all(&config_dir).ok();
        fs::remove_dir_all(&out_dir).ok();
    }

    #[test]
    fn diagnostics_writes_valid_json_into_the_target_directory() {
        let dir = temp_dir("diag");
        let value = diagnostics_value(
            &hw_fixture(),
            &ValidationReport {
                ok: true,
                messages: vec!["mpv v0.38.0".into()],
            },
            &[],
            "vo=gpu\n",
            "F6  apply-profile auto-intel-sdr\n",
        );

        let path = write_diagnostics(&dir, &value).unwrap();

        let name = path.file_name().unwrap().to_string_lossy();
        assert!(name.starts_with("framefolk-diagnostics-"));
        assert!(name.ends_with(".json"));
        let parsed: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        for key in [
            "app",
            "timestamp",
            "os",
            "hardware",
            "mpv_version",
            "config_dir",
            "mpv_conf",
            "input_conf",
            "backups",
            "validation",
            "detection_note",
        ] {
            assert!(parsed.get(key).is_some(), "missing diagnostics key {key}");
        }
        // All displays are exported.
        assert_eq!(
            parsed["hardware"]["displays"].as_array().map(Vec::len),
            Some(2)
        );
        assert_eq!(parsed["app"]["version"], env!("CARGO_PKG_VERSION"));
        fs::remove_dir_all(&dir).ok();
    }
}
