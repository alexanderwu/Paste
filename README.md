# Paste

A small Windows app for the text and images you paste over and over: email signatures, addresses, cover letter paragraphs, code fragments and logos. Your snippets are ordinary files in a folder you choose. Type a few letters to find one, press Enter, and it's on your clipboard.

![Paste showing a library of snippets with tag chips, an image thumbnail and a text preview](docs/screenshot.png)

## Features

- **Files are your snippets.** Point Paste at any folder. Subfolders become tags, and changes on disk show up straight away. Edit snippets in your own editor (Ctrl+E).
- **Fast fuzzy search.** `cvr ltr` finds "Cover letter". Filter by tag with `#work`, or `#"job search"` for tags with spaces. Click a tag chip to add or remove it.
- **Copy with one key.** Text is copied as plain text. PNG, JPG, GIF and WebP images are copied as images, with transparency kept. Other files, such as PDFs, are shown in File Explorer.
- **Learns what you use.** Snippets you copy often and recently rise to the top.
- **Stays beside your work.** Pin the window above a form and set its opacity, then paste with Ctrl+V wherever you need it.
- **Your own titles and tags.** Rename a snippet or add tags in Properties (Alt+Enter) without touching the file.
- **Private by design.** Everything stays on your PC. The app makes no network requests, and you can keep copies out of the Win+V clipboard history.

## Keyboard

| Action | Key |
|---|---|
| Focus search | Ctrl+F |
| Move selection | Up / Down, Page Up / Page Down |
| Copy the snippet, or show the file | Enter |
| Copy path | Ctrl+Shift+C |
| Show in File Explorer | Ctrl+Shift+O |
| Edit in external editor | Ctrl+E |
| Properties | Alt+Enter |
| Pin above other windows | Ctrl+P |
| Open settings file | Ctrl+, |
| Close dialog, otherwise clear search | Esc |

Right-click a snippet, or press the Menu key, for the same actions.

## Settings

Open the settings file from the menu at the top left, or with Ctrl+,. Changes apply as soon as you save it.

| Setting | Default | Effect |
|---|---|---|
| `excludeFromClipboardHistory` | `false` | Keeps copied snippets out of the Win+V history |
| `trimFinalLineBreak` | `false` | Removes one final line break when copying text |
| `editor` | `null` | Full path to the `.exe` used for Ctrl+E. If `null`, Paste uses your default `.txt` editor, then Notepad |

Settings and the library (titles, tags and usage) are stored in `%APPDATA%\dev.alex.paste`. Paste never changes your snippet files.

## Build from source

Paste is made for and tested on Windows 11 x64. It needs the WebView2 runtime, which Windows 11 includes. To build it you need [Rust](https://rustup.rs), [Bun](https://bun.sh) and the Visual Studio C++ build tools.

```sh
bun install
bun run tauri dev      # run in development
bun run check          # svelte-check, clippy and Rust tests
bun run tauri build    # build the installer
```

`tauri build` writes a per-user installer to `src-tauri/target/release/bundle/nsis/`. Uninstalling keeps your library unless you choose to delete the app data, and never touches your snippet folder.

Paste is built with [Tauri 2](https://tauri.app), Rust and Svelte 5. [PLAN.md](PLAN.md) describes how it works in detail.
