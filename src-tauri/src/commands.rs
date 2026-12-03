use crate::detect;
use crate::generator::{validator, writer};
use crate::model::*;
use crate::rules::engine;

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
    let mpv_conf = dir.join("mpv.conf");
    let input_conf = dir.join("input.conf");

    writer::backup_file(&mpv_conf);
    writer::backup_file(&input_conf);
    writer::write_atomic(&mpv_conf, &config.mpv_conf)?;
    writer::write_atomic(&input_conf, &config.input_conf)?;

    Ok(validator::validate(&mpv_conf))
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
