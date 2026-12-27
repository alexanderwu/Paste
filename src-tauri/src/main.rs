#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod clipboard;
mod settings;
mod snippets;

use settings::Settings;
use snippets::Snippet;
use tauri::{Manager, State, WebviewWindow};
use tauri_plugin_window_state::StateFlags;

/// Settings are read once at launch. A load error is kept so that copying can
/// report it instead of silently ignoring a privacy setting.
struct LoadedSettings(Result<Settings, String>);

#[tauri::command]
fn search(query: &str) -> Vec<Snippet> {
    snippets::search(query)
}

#[tauri::command]
fn activate(id: &str, settings: State<LoadedSettings>) -> Result<(), String> {
    let settings = settings.0.as_ref().map_err(Clone::clone)?;
    let content = snippets::content(id).ok_or("This snippet no longer exists.")?;
    clipboard::copy(content, settings.exclude_from_clipboard_history)
}

#[tauri::command]
fn set_pinned(pinned: bool, window: WebviewWindow) -> Result<(), String> {
    window
        .set_always_on_top(pinned)
        .map_err(|e| format!("Could not change the pin: {e}"))
}

fn main() {
    let window_state = tauri_plugin_window_state::Builder::new()
        .with_state_flags(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED)
        .build();
    tauri::Builder::default()
        .plugin(window_state)
        .setup(|app| {
            let path = app.path().app_config_dir()?.join("settings.json");
            app.manage(LoadedSettings(settings::load(&path)));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![search, activate, set_pinned])
        .run(tauri::generate_context!())
        .expect("failed to start Paste");
}
