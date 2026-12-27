#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod clipboard;
mod files;
mod library;
mod scan;
mod settings;
mod store;

use files::Content;
use library::{Library, Snippet, Status};
use settings::Settings;
use std::sync::Mutex;
use tauri::{Manager, State, WebviewWindow};
use tauri_plugin_window_state::StateFlags;

/// Settings are read once at launch. A load error is kept so that copying can
/// report it instead of silently ignoring a privacy setting.
struct LoadedSettings(Result<Settings, String>);

#[tauri::command]
fn status(library: State<Library>) -> Status {
    library.status()
}

#[tauri::command(async)]
fn search(query: &str, library: State<Library>) -> Vec<Snippet> {
    library.search(query)
}

/// Copies text and images, and reveals anything else in File Explorer.
#[tauri::command(async)]
fn activate(
    id: &str,
    library: State<Library>,
    settings: State<LoadedSettings>,
) -> Result<(), String> {
    // One at a time, so that repeated clicks cannot decode many large images.
    static BUSY: Mutex<()> = Mutex::new(());
    let _busy = BUSY.lock();
    let (path, content) = library.read(id)?;
    let settings = settings.0.as_ref().map_err(Clone::clone);
    match content {
        Content::Text(text) => {
            clipboard::copy_text(&text, settings?.exclude_from_clipboard_history)
        }
        Content::Image(image) => {
            clipboard::copy_image(&image, settings?.exclude_from_clipboard_history)
        }
        Content::Other => tauri_plugin_opener::reveal_item_in_dir(path)
            .map_err(|e| format!("Could not open File Explorer: {e}")),
    }
}

/// Shows the folder picker. Cancelling it changes nothing.
#[tauri::command(async)]
fn choose_root(window: WebviewWindow, library: State<Library>) -> Result<(), String> {
    let dialog = rfd::FileDialog::new()
        .set_title("Choose your snippet folder")
        .set_parent(&window);
    match dialog.pick_folder() {
        Some(root) => library.set_root(root),
        None => Ok(()),
    }
}

#[tauri::command(async)]
fn open_root(library: State<Library>) -> Result<(), String> {
    let root = library.root().ok_or("No folder is chosen.")?;
    tauri_plugin_opener::open_path(root, None::<&str>)
        .map_err(|e| format!("Could not open the folder: {e}"))
}

#[tauri::command]
fn retry(library: State<Library>) {
    library.rescan();
}

#[tauri::command(async)]
fn reset_library(library: State<Library>) -> Result<(), String> {
    library.reset()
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
        // Two instances would overwrite each other's library file.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(window_state)
        .setup(|app| {
            let dir = app.path().app_config_dir()?;
            app.manage(LoadedSettings(settings::load(&dir.join("settings.json"))));
            library::start(app.handle(), dir);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            status,
            search,
            activate,
            choose_root,
            open_root,
            retry,
            reset_library,
            set_pinned
        ])
        .run(tauri::generate_context!())
        .expect("failed to start Paste");
}
