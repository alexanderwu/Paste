# Paste — MVP plan

A local desktop snippet library for personal use on one Windows 11 x64 PC. Choose a folder, type to find a file, then click or press Enter. Text and images go to the clipboard; other files are revealed in File Explorer. Pinning keeps the window above the form you are filling in, where you paste with Ctrl+V.

**In scope:** live folder updates, editable titles and tags, usage ranking, keyboard control while focused. Files are the source of truth and are edited in an external editor.

**Deferred:** Settings screen, shortcut rebinding, formal benchmarks, multiple roots, OneDrive or network folders, body search, rich text, placeholders, import, clipboard capture, global hotkeys, automatic paste, compact mode, code signing, other platforms.

## 1. Stack

- **App:** Tauri v2 and Rust, with Svelte 5, TypeScript and Vite. Use plain Svelte, not SvelteKit, for the single window.
- **Bun** is the package manager and script runner. It is build-time only and does not ship in the app. Pin it with `packageManager` and commit `bun.lock`. Add `@tauri-apps/cli` as a dev dependency.
- **Rust crates:** notify, file-id, image, nucleo-matcher, serde_json, clipboard-win, and rfd for the folder picker. Use Tauri plugins for single instance, window state and reveal. Use clipboard-win rather than arboard, which ignores the clipboard history exclusion for images (checked in 3.7.0).
- **Checks:** `bun run check` runs svelte-check, clippy and Rust tests. There is no CI because the repository has no remote.

Checked on this PC on 2026-12-26: Rust 1.92.0 (MSVC), Visual Studio 18 C++ tools, WebView2 159 and Bun 1.3.14. A sample Tauri and Svelte app built with Bun. Develop natively, not in WSL.

Git has `core.autocrlf=true`, so mark test fixtures `-text` in `.gitattributes` before committing any.

## 2. Files and actions

Scan recursively. Index regular files only. Skip:

- symlinks and junctions
- dot-prefixed names and files with the Hidden or System attribute
- `*~`, `~$*`, `*.swp`, `*.tmp`, `Thumbs.db`, `desktop.ini` and the app's own files

Report unreadable locations without treating their contents as deleted. Apply these rules in order:

| Kind | Identification | Click or Enter |
|---|---|---|
| Image | PNG, JPG, JPEG, GIF or WebP extension (any case), at most 20 MiB, header gives a size within 64 MiB of RGBA | Copy first frame as RGBA |
| Text | Any remaining non-image file up to 1 MiB, valid UTF-8, no NUL bytes, any or no extension | Copy as plain text without a leading BOM |
| Other | Everything else, including invalid or oversized images | Reveal in File Explorer |

- Scans read only image headers. Damage further in shows an error when copying. Apply the orientation tag.
- Set decoder limits before allocating. Limit concurrent decoding and bound thumbnails and previews.
- Preserve whitespace. If `trimFinalLineBreak` is on, remove exactly one final line break, counting CRLF as one.
- On activation, resolve the ID, recheck that the file is inside the root and its kind is unchanged, then read current bytes. If anything changed, show an error and refresh the row. Never substitute another action.
- Retry briefly when another process holds the clipboard, then report failure.
- Show feedback on success. Count each successful primary action, or its menu equivalent, once. Nothing else affects ranking.

## 3. Interface

**Titles and tags.** The title is a nonblank override or the filename without its final extension. Tags combine each parent folder below the root with manual tags, trimmed, lowercased and deduplicated. Folder tags cannot be removed.

**Search.** Tag filters are exact and combined with AND. Remaining terms fuzzy-match the title, ignoring case. For example, `#"work history" #personal cvr ltr` needs both tags and matches “Cover letter”. Clicking a tag chip adds or removes its `#tag` in the search box. One row of chips shows active filters, then the most common tags in the results. Show the best 200 matches and the total. No spelling correction.

**Ranking.** Usage score is `ln(1 + uses) × 0.5^(days_since_last_use / 30)`, or zero if unused. Without title terms, sort by usage. With them, sort by fuzzy score, then usage. Break ties by title, then path, with numbers sorted by value. Keep the order fixed until the query changes or the window loses focus, so rows never move under the pointer. Select the best match when the query changes, keep selection by ID across refreshes and discard late search responses.

**Window.** Thumbnails come from the `thumb` protocol, are made for rows near the visible area and are kept only in memory. A custom title bar holds a right-aligned opacity slider (20–100%), pin toggle, minimize, maximize and close. Show search and tag chips above the list. Rows show title, type, tags and image thumbnail, plus the folder for duplicate titles and a label for reveal-only files. A panel below the list previews the first four lines of the hovered or selected text file. A menu at the left of the title bar offers Change folder, Open folder and Open settings file. Restore pin, opacity and window size and position on launch. Keep dialogs above the main window.

**Context menu.** Native, by right-click or the Menu key. Copy contents, Copy path (backslashes, no `\\?\` prefix), Open location, Edit externally (text only) and Properties. Properties edits title and manual tags, and shows folder tags, paths, kind, size, modified time, uses and last use.

**Shortcuts** are fixed. Typing in the list focuses search. Respect text fields and dialogs. Disable WebView2 accelerator keys so these reach the app, while keeping text editing keys.

| Action | Key |
|---|---|
| Focus search | Ctrl+F |
| Move selection | Up / Down, Page Up / Page Down |
| Activate | Enter |
| Copy path | Ctrl+Shift+C |
| Reveal | Ctrl+Shift+O |
| Edit externally | Ctrl+E |
| Properties | Alt+Enter |
| Pin | Ctrl+P |
| Open settings file | Ctrl+, |
| Close dialog, otherwise clear search | Esc |

**States.** Offer a folder picker on first run. An empty library offers to open the folder; no matches offers to clear filters; an unavailable root offers Retry or Choose folder. Show actionable copy, editor, watcher and save errors.

## 4. Architecture and safety

- Rust owns scanning, search, files, clipboard, storage and process launch. The webview gets no filesystem or shell permission, a restrictive CSP, local assets only and no network access. Render snippets as plain text and never log their contents.
- Commands: `search(query, rerank)`, `activate(id)`, `get_properties(id)`, `set_metadata(id, title, tags)`, `preview(id)`, `copy_path(id)`, `reveal(id)`, `open_in_editor(id)`, `set_pinned(bool)`, `choose_root()`, `open_settings()`. Events: `library-changed`, `library-status`. Never accept paths or command strings from the frontend.
- **Editor:** launch the `editor` setting if present. Otherwise use the `.exe` that Windows associates with `.txt`, found with `AssocQueryStringW` (currently Sublime Text), and fall back to `%SystemRoot%\System32\notepad.exe`. Accept only `.exe` editors. Pass the file path as a separate argument. Never use a shell or open the file by its own association, since that would run a `.bat` or `.js` snippet. Rely on the watcher, not editor exit, to detect edits.

## 5. Storage

Both files live in `%APPDATA%\<identifier>`. They are separate so that the app never overwrites manual edits. Pin and opacity are kept in the webview's local storage, and window size and position by the Tauri window-state plugin; losing them is harmless.

**`settings.json`** is edited by hand and read on each use, so edits apply without a restart. Opening it from the app creates it with defaults if absent. The app never rewrites it. If it is invalid, copying fails with the error until it is fixed, so a privacy setting is never silently ignored. Unknown names count as invalid.

| Setting | Default | Effect |
|---|---|---|
| `excludeFromClipboardHistory` | `false` | When `true`, keeps copied text, images and paths out of Win+V history |
| `trimFinalLineBreak` | `false` | Removes one final line break when copying text |
| `editor` | `null` | Full path to an `.exe`; `null` uses the `.txt` default |

**`library.json`** is written only by the app.

| Level | Fields |
|---|---|
| Top | version, root, items keyed by UUID |
| Item | relative path, optional title, manual tags, Windows file ID, uses, lastUsed, missingSince. Fields without a value are left out |

- Store UTC times and slash-separated relative paths. Compare paths case-insensitively but keep their spelling. Derive folder tags, kind and previews from disk.
- Serialize saves. Debounce usage writes by about 500 ms and flush on exit. Write a temporary file beside the store and replace atomically, retrying briefly on sharing violations.
- Write a backup after each save and validate the version on load. If the store is damaged or missing, keep the damaged file, use the backup and say so. If neither loads, require an explicit reset before writing.
- Changing the root keeps one library. Items match the new folder by path, then by Windows file ID. Items not found there count as missing and are pruned after 30 days. A different file at the same path inherits the old metadata.

## 6. Reconcile with disk

Start watching before the initial scan. Any change, after a 300 ms pause, triggers a full rescan that compares the disk with the store. The same path covers startup, watcher overflow, errors, Retry and reconnection. Unchanged files are not read again. Every 5 seconds, check only whether the root was removed, replaced or came back. On 5,000 local files the first scan took 0.27 s and a rescan 7 ms (release build, 2026-12-26).

1. If the root is unavailable, pause missing-file updates and pruning. Never infer deletion from unreadable folders.
2. Paths still present keep their ID and metadata, even if an editor replaced the file. Refresh contents and derived fields.
3. Compare missing records with new paths. Transfer the ID only when a Windows file ID matches exactly one of each. This covers renames and moves on one drive, including edited files and moves made while the app is closed.
4. Give other new files fresh IDs. Hide missing items, record `missingSince` once and prune after 30 days, excluding root outages.

A file deleted and recreated under another path, or moved to another drive and back under a new name, appears as new. A different file placed at the same path inherits the old metadata. Both are accepted.

## 7. Milestones

| Stage | Done when |
|---|---|
| M0 — Platform proof | Scaffold builds in debug and release. Fixed pin, text and PNG buttons pass the desktop check. App identifier chosen. |
| M1 — Library | Picker, storage, scan, watcher and status work. File and recovery tests pass. |
| M2 — Find and copy | Search, chips, list, keyboard, actions and usage work. Order stays stable after a copy. Search feels instant with 5,000 files and background work does not block it. |
| M3 — Manage | Text previews, properties, context menu, editor, root change and settings file work, including dialog focus and error states. |
| M4 — Install | Per-user NSIS installer installs, upgrades without losing data and uninstalls. Desktop check repeated on the installed app, plus 150% scaling and keyboard-only use. |

**Installer.** `bun run tauri build` writes it to `src-tauri/target/release/bundle/nsis`. The version comes from `src-tauri/Cargo.toml`; raise it for each release and run the new installer over the old one. It assumes WebView2 is present. Uninstalling keeps the library unless “Delete the application data” is ticked, and never touches the snippet folder.

**Desktop check.** Pin and unpin over a normal and a maximized browser: the window stays on top only when pinned. Paste multiline text and a transparent PNG into Chrome, Firefox, Edge and Word. Confirm clipboard contents survive app exit, and that Win+V respects `excludeFromClipboardHistory`. Fix any M0 failure before M1. Pinning over exclusive fullscreen or elevated windows is not supported.

### Regression tests

- [ ] **Content:** BOM, CRLF, trimming, invalid UTF-8, late NUL, exact size limits, corrupt and oversized images, transparency, animated first frame.
- [ ] **Editor saves:** temporary-file replacement and backup save (`a → a~`, then a new `a`) keep ID, title, tags and usage.
- [ ] **Moves:** direct, split-event, offline, folder and case-only renames, moves outside the root, duplicate hashes, empty files.
- [ ] **Disk:** unreadable folders, locked files, paths over 260 characters, watcher overflow, pruning with a simulated clock.
- [ ] **Storage:** round trip, interrupted write, corrupt store and backup, invalid settings, second launch, root change and outage.
- [ ] **Search:** quoted tags, AND filters, title overrides, stable ties, decay with a fixed clock, failed copies not counted.
- [ ] **Safety:** stale IDs, junctions leading outside the root, paths with spaces, harmless `.bat` and `.js` files open in the editor without running.
