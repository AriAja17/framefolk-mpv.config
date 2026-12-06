#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod detect;
mod generator;
mod model;
mod rules;

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            commands::detect_hardware,
            commands::preview_config,
            commands::apply_config,
            commands::rollback,
            commands::validate_config,
            commands::read_existing_config,
            commands::preview_merged,
            commands::save_preview,
            commands::export_diagnostics,
            commands::list_backups,
            commands::restore_backup,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Framefolk");
}
