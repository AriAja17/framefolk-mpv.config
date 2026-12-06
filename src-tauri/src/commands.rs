use crate::detect;
use crate::generator::{merge, validator, writer};
use crate::model::*;
use crate::rules::engine;
use std::path::Path;

#[tauri::command]
pub fn detect_hardware() -> Result<HardwareProfile, String> {
    Ok(detect::detect())
}

#[tauri::command]
pub fn preview_config(answers: WizardAnswers) -> Result<GeneratedConfig, String> {
    let hw = detect::detect();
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
}
