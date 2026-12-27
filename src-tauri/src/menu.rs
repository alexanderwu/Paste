//! Native menus. The webview carries out the chosen action, because it also
//! handles the same actions from the keyboard.

use tauri::{
    AppHandle, Emitter, LogicalPosition, WebviewWindow, Wry,
    menu::{ContextMenu, Menu, MenuBuilder, MenuEvent, MenuItem},
};

pub fn show_for_snippet(window: &WebviewWindow, text: bool, x: f64, y: f64) -> tauri::Result<()> {
    let item = |id, label, enabled, keys| MenuItem::with_id(window, id, label, enabled, Some(keys));
    let menu = MenuBuilder::new(window)
        .item(&item("activate", "Copy contents", true, "Enter")?)
        .item(&item("copy-path", "Copy path", true, "Ctrl+Shift+C")?)
        .separator()
        .item(&item("reveal", "Open location", true, "Ctrl+Shift+O")?)
        .item(&item("edit", "Edit externally", text, "Ctrl+E")?)
        .separator()
        .item(&item("properties", "Properties", true, "Alt+Enter")?)
        .build()?;
    show(&menu, window, x, y)
}

pub fn show_for_app(window: &WebviewWindow, x: f64, y: f64) -> tauri::Result<()> {
    let settings = MenuItem::with_id(
        window,
        "settings",
        "Open settings file",
        true,
        Some("Ctrl+,"),
    );
    let menu = MenuBuilder::new(window)
        .text("choose-root", "Change folder…")
        .text("open-root", "Open folder")
        .separator()
        .item(&settings?)
        .build()?;
    show(&menu, window, x, y)
}

fn show(menu: &Menu<Wry>, window: &WebviewWindow, x: f64, y: f64) -> tauri::Result<()> {
    menu.popup_at(window.as_ref().window(), LogicalPosition::new(x, y))
}

pub fn chosen(app: &AppHandle, event: MenuEvent) {
    // The window may already be closing.
    let _ = app.emit("menu-action", event.id().as_ref());
}
