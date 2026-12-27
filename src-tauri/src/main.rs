#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod clipboard;
mod editor;
mod files;
mod library;
mod menu;
mod scan;
mod search;
mod settings;
mod store;
mod thumbnails;

use files::Content;
use library::{Library, Properties, Status};
use search::Results;
use settings::SettingsFile;
use std::{path::Path, sync::Mutex};
use tauri::{Manager, RunEvent, State, WebviewWindow};
use tauri_plugin_window_state::StateFlags;
use thumbnails::Thumbnails;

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
    settings: State<SettingsFile>,
) -> Result<(), String> {
    // One at a time, so that repeated clicks cannot decode many large images.
    static BUSY: Mutex<()> = Mutex::new(());
    let _busy = BUSY.lock();
    let (path, content) = library.read(id)?;
    match content {
        Content::Text(text) => {
            let settings = settings.load()?;
            let text = match settings.trim_final_line_break {
                true => clipboard::trim_final_line_break(&text),
                false => &text,
            };
            clipboard::copy_text(text, settings.exclude_from_clipboard_history)?;
        }
        Content::Image(image) => {
            clipboard::copy_image(&image, settings.load()?.exclude_from_clipboard_history)?;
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
    settings: State<SettingsFile>,
) -> Result<(), String> {
    let path = library.path(id)?;
    let exclude = settings.load()?.exclude_from_clipboard_history;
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

#[tauri::command(async)]
fn preview(id: &str, library: State<Library>) -> Result<Option<String>, String> {
    library.preview(id)
}

#[tauri::command(async)]
fn get_properties(id: &str, library: State<Library>) -> Result<Properties, String> {
    library.properties(id)
}

#[tauri::command(async)]
fn set_metadata(
    id: &str,
    title: &str,
    tags: Vec<String>,
    library: State<Library>,
) -> Result<(), String> {
    library.set_metadata(id, title, &tags)
}

#[tauri::command(async)]
fn open_in_editor(
    id: &str,
    library: State<Library>,
    settings: State<SettingsFile>,
) -> Result<(), String> {
    match library.read(id)? {
        (path, Content::Text(_)) => editor::open(&path, settings.load()?.editor.as_deref()),
        _ => Err("Only text files can be edited.".into()),
    }
}

/// Still works when the settings are what needs fixing.
#[tauri::command(async)]
fn open_settings(settings: State<SettingsFile>) -> Result<(), String> {
    let file = settings.create()?;
    let chosen = settings.load().ok().and_then(|settings| settings.editor);
    editor::open(file, chosen.as_deref()).or_else(|_| editor::open(file, None))
}

#[tauri::command(async)]
fn show_snippet_menu(window: WebviewWindow, text: bool, x: f64, y: f64) -> Result<(), String> {
    menu::show_for_snippet(&window, text, x, y).map_err(|e| format!("Could not open the menu: {e}"))
}

#[tauri::command(async)]
fn show_app_menu(window: WebviewWindow, x: f64, y: f64) -> Result<(), String> {
    menu::show_for_app(&window, x, y).map_err(|e| format!("Could not open the menu: {e}"))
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
        .on_menu_event(menu::chosen)
        .setup(|app| {
            let dir = app.path().app_config_dir()?;
            app.manage(SettingsFile(dir.join("settings.json")));
            library::start(app.handle(), dir);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            status,
            search,
            activate,
            copy_path,
            reveal,
            preview,
            get_properties,
            set_metadata,
            open_in_editor,
            open_settings,
            show_snippet_menu,
            show_app_menu,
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
