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
        ])
        .run(tauri::generate_context!())
        .expect("error while running Framefolk");
}
