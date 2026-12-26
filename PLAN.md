# Paste — MVP implementation plan

Paste is a working name for a local desktop snippet library. Choose one folder, type to find a file, then click or press Enter. Text and images go to the clipboard. Other files are revealed in the file manager. Return focus to the form and press Ctrl+V. Pinning keeps the library visible while the form has focus.

**Release targets** are Windows 10/11 and Linux in a Wayland session with XWayland available. Confirm the intended Linux desktop and compositor in M0. Native Wayland pinning is outside the initial support promise.

**Scope** includes live folder updates, editable titles and tags, usage ranking, and customizable shortcuts while focused. Files remain authoritative. Use an external editor for content changes. Defer multiple roots, cloud sync, body search, rich text, placeholders, import, clipboard capture, global hotkeys, automatic paste, compact mode and macOS.

## 1. Prove platform support first

B-PLAN.md reports successful pinning and clipboard tests on Ubuntu 24.04 with X11 and Mutter. Those results cover one setup. Windows and a real Wayland session still need direct checks. Treat dependency source observations as hypotheses until verified with the locked build.

- **Linux** — Prefer X11 within GTK before Tauri starts, for example via `gdk::set_allowed_backends("x11,*")`. Verify the actual backend. Avoid exporting a forced backend to launched editors. With native Wayland fallback, disable pinning and explain why. Record any required compositor rule. Check clipboard retention after exit and document limitations. For blank WebKitGTK windows test `WEBKIT_DISABLE_DMABUF_RENDERER=1` as a troubleshooting option.
- **Windows** — Test a native build on Windows 10 and 11. Bootstrap WebView2 when absent. Check PNG transparency and the clipboard formats actually offered to browsers and Word. WSLg cannot establish native window behavior.
- **Pass condition** — Toggle pin on and off over a focused browser. Verify the window stays above it when pinned and can be covered when unpinned. Paste multiline text into a form and a transparent PNG into an image-capable editor in the browser. On Linux use a native Wayland browser. Record OS, compositor, backend, browser, versions and outcomes. If the required desktop fails, resolve the workaround or explicitly revise support before M1. Disabling the pin provides a fallback. The release check still requires working pinning.

## 2. Files and actions

Scan recursively at launch and on root changes. Skip hidden entries, editor backups and temporary files (`*~`, `~$*`, `*.swp`, `*.tmp`, `Thumbs.db`), the app's own store and recovery files, symlinks and junctions. Only index regular files. Report unreadable locations without treating their contents as deleted.

The following limits and copy preferences are proposed defaults. Apply the rules in order.

| Kind | Identification | Click or Enter |
|---|---|---|
| Image | Case-insensitive PNG, JPG, JPEG, GIF or WebP extension, at most 20 MiB, successful bounded decode | Copy RGBA pixels from the first frame |
| Text | Any remaining non-image candidate up to 1 MiB, valid UTF-8 throughout and no NUL bytes, including extensionless files | Copy plain text after removing a leading UTF-8 BOM |
| Other | Includes invalid or oversized images, invalid text even with a .txt extension, and all other unsupported files | Reveal in the file manager |

- Enforce a separate decoded image budget (proposed 64 MiB of RGBA) and decoder allocation limits before large allocations. Limit concurrent decoding. Use bounded thumbnails and text previews.
- Preserve whitespace by default. Offer an option to strip exactly one final line break for form fields. Treat CRLF as one break. Preserve interior breaks and all other whitespace.
- On activation, resolve the ID against the current root, recheck containment and type, and read current bytes within limits. If the file vanished, changed kind or cannot be read, show an error and refresh the row. Never silently substitute a different action.
- Show brief feedback for a successful copy or reveal. Count each successful primary activation once. Menu commands equivalent to the primary action count too. Failed actions, browsing, editing and copying paths do not affect ranking.

## 3. Find and manage snippets

**Titles and tags.** Use a nonblank override or the filename without its final extension. Derive tags from each parent below the root. Trim and lowercase tags, preserve internal spaces and deduplicate the union of folder and manual tags. Removing a manual tag cannot hide a derived tag.

**Search.** Combine exact tag filters with AND. For example, `#"work history" #personal cvr ltr` requires both tags and matches the title “Cover letter” by ordered characters. Chips insert or remove quoted filters as needed. Match remaining terms case-insensitively against the title using nucleo-matcher. Test gaps explicitly. Arbitrary spelling correction is outside the MVP.

**Ranking.** Start with the proposed usage score, `ln(1 + uses) × 0.5^(days_since_last_use / 30)`, zero for unused items. For empty and tag-only queries sort by descending usage. For title queries sort by descending fuzzy score, then usage for equal scores. Break remaining ties by title and relative path. Test whether exact ties give usage enough influence before widening the tie range. Freeze usage-driven ordering until the query or filters change. Keep selection by ID across live refreshes and discard late search responses.

**Window.** Keep search, a pin toggle and tag chips above the list. Show selection, title, type, tags and a thumbnail for images. Distinguish duplicate titles by folder. Label reveal-only rows clearly. Offer the first few lines of text on hover or keyboard request. Restore the saved pin preference when supported. Keep dialogs above the main window.

**Context menu.** Offer Copy contents for text and images, Copy path (native absolute path), Open location, Properties and, for text only, Open in external editor. Properties edits title and manual tags and shows derived tags, relative and absolute paths, kind, size, modification time, uses and last use.

**Focused shortcuts.** Typing on the main list focuses search. Respect text fields and modal dialogs. Settings supports rebinding, conflict detection and reset. Suppress webview defaults for handled keys, including Print.

| Action | Proposed default |
|---|---|
| Focus search | Ctrl+F |
| Move selection | Up / Down, Page Up / Page Down |
| Activate | Enter |
| Copy path | Ctrl+Shift+C |
| Reveal | Ctrl+Shift+O |
| Edit externally | Ctrl+E |
| Properties | Alt+Enter |
| Pin | Ctrl+P |
| Settings | Ctrl+, |
| Close active dialog first, otherwise clear search | Esc |

On first run offer a folder picker. Distinguish an empty library from no matches, with actions to open the folder or clear filters respectively. For an unavailable root, offer Retry or Choose folder. Surface copy, editor, watcher and save failures with actionable messages.

## 4. Architecture and storage

Use Tauri v2 with Rust and a proposed Svelte 5, TypeScript and Vite frontend. Verify toolchain minimums and package licenses against pinned dependencies in M0.

- Rust owns scanning, search, file access, clipboard, settings and process launch. Use notify with notify-debouncer-full, BLAKE3, image, nucleo-matcher and serde_json. Use Tauri plugins for single instance, folder selection, clipboard and reveal.
- Give the webview no filesystem or shell permissions. Use a restrictive content security policy, local assets and no runtime network requests. Render snippets as plain text. Keep contents out of logs.
- Expose search(query), activate(id), get_properties(id), set_metadata(id, title, tags), copy_path(id), reveal(id), open_in_editor(id), set_pinned(bool), choose_root() and validated settings commands. Use native pickers for root and editor selection. Reject arbitrary paths and command strings from the frontend. Emit library-changed and library-status events.
- Launch a trusted text editor directly with the validated absolute path as a separate argument. Default to Notepad on Windows and a verified text editor on Linux. If unavailable, prompt for one. Never invoke a shell or dispatch the file by association, even for text such as .bat or .js.

### One versioned library.json in Tauri's app_config_dir

| Stored data | Fields |
|---|---|
| Top level | version, root, settings, items keyed by stable UUID |
| Settings | pin preference, shortcuts, editor, trimFinalLineBreak |
| Item | relative path, optional title, manual tags, optional BLAKE3 hash, size, uses, lastUsed, missingSince |

Store UTC timestamps and slash-separated relative paths. Keep a path-to-ID index, preserving display spelling and handling Windows case-only changes. Derive folder tags, kind and previews from disk. Hash eligible copyable files in background workers. Invalidate stale hashes on change. Files without a reliable hash rely on path or verified rename evidence.

Allow one writer. Serialize saves, debounce usage writes by about 500 ms and flush pending changes on exit. Write a same-directory temporary file and atomically replace the store. Keep a last-known-good backup. Validate versions and migrations before saving. Preserve a corrupt original, offer backup recovery and report failures. If neither copy loads, require explicit reset before writing.

When changing roots, ask whether the library moved or is new. Preserve IDs for a move. Archive the old store before starting a new library. Stop the old watcher and discard late events and results from that root.

## 5. Reconcile against disk

Start watching before the initial scan and replay queued changes. Reconcile debounced batches against the final filesystem state. Rescan on startup, watcher overflow, errors and reconnection. Keep search usable during background work.

1. If the root is unavailable, suspend missing-file updates and pruning. Exclude unreadable subtrees from deletion decisions. Retry and reconcile after recovery.
2. Preserve IDs and metadata for paths still present, including editor replacements. Refresh changed contents and derived fields.
3. Apply paired renames only when the old path disappeared and the new path is eligible and unclaimed. Expand directory moves to descendants and recalculate folder tags.
4. Include newly absent paths and previously missing records in the same comparison. Transfer metadata by nonempty content hash only for a unique one-to-one match between missing and new paths. Leave ambiguous matches separate. Hash equality is a heuristic and can mistake an identical replacement for a move.
5. Assign fresh IDs to unmatched additions. Hide absent items, record missingSince once and prune after 30 days of confirmed absence, excluding root outages. Publish the reconciled batch.

A file moved and edited while closed may appear as new. Retaining the old record during the grace period limits immediate loss. Same-path replacements intentionally inherit metadata.

## 6. Delivery and acceptance

Run automated checks in Windows and Linux CI from M0. Record desktop checks separately on each target. Performance figures are proposed budgets pending a measured baseline.

| Stage | Deliverable and exit checks |
|---|---|
| M0 — Platform proof | Scaffold, lock dependencies, build on both runners and pass section 1 with fixed pin, text and PNG buttons. Confirm desktop, app identifier and frontend. |
| M1 — Library | Picker, store, scan, watcher and status. Pass the file and recovery tests below. |
| M2 — Find and copy | Search, chips, list, keyboard navigation, actions and usage. Verify the example query, stable ordering after copy, live edits and performance budgets. |
| M3 — Manage | Properties, context menu, editor, pin persistence and Settings. Verify conflict handling, reset, dialog focus, error states and safe editor launch. |
| M4 — Release | Produce Windows NSIS, Linux .deb and AppImage builds in CI. Install on clean targets, repeat platform checks, test high DPI and keyboard-only use, and complete a sample application form with synthetic data. |

### Regression checklist

- [ ] Check BOM, CRLF, optional trimming, invalid UTF-8, late NUL, exact size boundaries, corrupt images, large decoded images, transparency and animated first frames.
- [ ] Check temp-file replacement and backup save (`a → a~` followed by a new `a`). The original path keeps its ID, title, tags and usage.
- [ ] Check direct, split-event, offline, directory and case-only renames, move outside root, duplicate hashes, empty files, inaccessible subtrees, overflow and pruning with a simulated clock.
- [ ] Check config round-trip, migration, interrupted writes, corrupt primary and backup, second launch, root changes and unavailable-root recovery.
- [ ] Check quoted tags, AND filters, title overrides, deterministic ties and decay with a fixed clock. Verify failed copies leave usage unchanged.
- [ ] Check stale IDs, links outside the root, paths with spaces and harmless .bat and .js fixtures. Verify editor display without execution.
- [ ] Paste into Firefox and a Chromium browser on both targets, plus Edge and Word on Windows. Check pinning over a focused form and clipboard behavior after exit.

### Performance protocol

Use a documented 5,000-file fixture with mixed text, images and other files. Record hardware, storage, build and cache state. Measure Rust search separately from keystroke-to-visible-results. Target p95 below 5 ms for Rust as a stretch goal and below 50 ms end to end. Target a searchable list within 1.5 seconds on warm startup. Report cold startup separately. Verify background hashing and thumbnail generation do not block interaction.

## 7. Decisions to validate

Confirm the target Wayland compositor and acceptable window rules first. Before release, review the proposed file limits, optional newline trimming, ranking behavior and performance budgets against representative workflows. Finalize the name, identifier and icon before distributing installers.
