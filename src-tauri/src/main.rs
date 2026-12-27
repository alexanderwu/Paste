#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod clipboard;
mod files;
mod library;
mod scan;
mod search;
mod settings;
mod store;
mod thumbnails;

use files::Content;
use library::{Library, Status};
use search::Results;
use settings::Settings;
use std::{path::Path, sync::Mutex};
use tauri::{Manager, RunEvent, State, WebviewWindow};
use tauri_plugin_window_state::StateFlags;
use thumbnails::Thumbnails;

/// Settings are read once at launch. A load error is kept so that copying can
/// report it instead of silently ignoring a privacy setting.
struct LoadedSettings(Result<Settings, String>);

impl LoadedSettings {
    fn get(&self) -> Result<&Settings, String> {
        self.0.as_ref().map_err(Clone::clone)
    }
}

#[tauri::command]
fn status(library: State<Library>) -> Status {
    library.status()
}

#[tauri::command(async)]
fn search(query: &str, rerank: bool, library: State<Library>) -> Results {
    library.search(query, rerank)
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
    match content {
        Content::Text(text) => {
            let settings = settings.get()?;
            let text = match settings.trim_final_line_break {
                true => clipboard::trim_final_line_break(&text),
                false => &text,
            };
            clipboard::copy_text(text, settings.exclude_from_clipboard_history)?;
        }
        Content::Image(image) => {
            clipboard::copy_image(&image, settings.get()?.exclude_from_clipboard_history)?;
        }
        Content::Other => show_in_explorer(&path)?,
    }
    library.record_use(id);
    Ok(())
}

#[tauri::command(async)]
fn copy_path(
    id: &str,
    library: State<Library>,
    settings: State<LoadedSettings>,
) -> Result<(), String> {
    let path = library.path(id)?;
    let exclude = settings.get()?.exclude_from_clipboard_history;
    clipboard::copy_text(&path.to_string_lossy(), exclude)
}

#[tauri::command(async)]
fn reveal(id: &str, library: State<Library>) -> Result<(), String> {
    show_in_explorer(&library.path(id)?)
}

fn show_in_explorer(path: &Path) -> Result<(), String> {
    tauri_plugin_opener::reveal_item_in_dir(path)
        .map_err(|e| format!("Could not open File Explorer: {e}"))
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
        .manage(Thumbnails::default())
        .register_asynchronous_uri_scheme_protocol("thumb", |context, request, responder| {
            let app = context.app_handle().clone();
            tauri::async_runtime::spawn_blocking(move || {
                let key = request
                    .uri()
                    .path_and_query()
                    .map_or("", |key| key.as_str());
                let key = key.trim_start_matches('/');
                let thumbnails = app.state::<Thumbnails>();
                responder.respond(thumbnails.respond(&app.state::<Library>(), key));
            });
        })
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
            copy_path,
            reveal,
            choose_root,
            open_root,
            retry,
            reset_library,
            set_pinned
        ])
        .build(tauri::generate_context!())
        .expect("failed to start Paste")
        .run(|app, event| {
            if let RunEvent::Exit = event {
                // Usage from the last moments may not be saved yet.
                let _ = app.state::<Library>().save();
            }
        });
}
