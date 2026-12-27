//! Holds the current library and keeps it up to date on a background thread.

use crate::{
    files::{self, Content, Kind},
    scan::{self, Cache, Scan},
    store::{self, LoadError, Store},
};
use file_id::{FileId, get_file_id};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use serde::Serialize;
use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager};

/// Changes usually come in bursts, so wait for a pause before scanning.
const PAUSE: Duration = Duration::from_millis(300);
const LONGEST_WAIT: Duration = Duration::from_secs(2);
/// How often to check whether the root was removed, replaced or came back.
const HEARTBEAT: Duration = Duration::from_secs(5);

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Snippet {
    id: String,
    title: String,
    path: String,
    kind: Kind,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Status {
    state: State,
    message: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
enum State {
    Scanning,
    Ready,
    NoRoot,
    Unavailable,
    Corrupt,
    Error,
}

pub struct Library {
    dir: PathBuf,
    inner: Mutex<Inner>,
    wake: Sender<()>,
}

struct Inner {
    store: Result<Store, LoadError>,
    restored: bool,
    snippets: Vec<Snippet>,
    status: Status,
}

/// Loads the store from `dir`, then scans and watches in the background.
pub fn start(app: &AppHandle, dir: PathBuf) {
    let (store, restored) = match store::load(&dir) {
        Ok((store, restored)) => (Ok(store), restored),
        Err(e) => (Err(e), false),
    };
    let (wake, woken) = mpsc::channel();
    app.manage(Library {
        dir,
        inner: Mutex::new(Inner {
            store,
            restored,
            snippets: Vec::new(),
            status: Status {
                state: State::Scanning,
                message: String::new(),
            },
        }),
        wake,
    });
    let app = app.clone();
    thread::spawn(move || Worker::new(app).run(&woken));
}

impl Library {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().expect("the library lock is not poisoned")
    }

    pub fn status(&self) -> Status {
        self.lock().status.clone()
    }

    /// Case-insensitive substring match. Fuzzy matching arrives in M2.
    pub fn search(&self, query: &str) -> Vec<Snippet> {
        let query = query.trim().to_lowercase();
        let inner = self.lock();
        let matches = |s: &&Snippet| s.title.to_lowercase().contains(&query);
        inner.snippets.iter().filter(matches).cloned().collect()
    }

    pub fn root(&self) -> Option<PathBuf> {
        self.lock().store.as_ref().ok()?.root.clone()
    }

    pub fn set_root(&self, root: PathBuf) -> Result<(), String> {
        let mut inner = self.lock();
        let store = inner.store.as_mut();
        store.map_err(|_| "The library could not be loaded.")?.root = Some(root);
        inner.snippets.clear();
        drop(inner);
        self.rescan();
        Ok(())
    }

    pub fn rescan(&self) {
        // The worker only stops with the app.
        let _ = self.wake.send(());
    }

    pub fn reset(&self) -> Result<(), String> {
        let mut inner = self.lock();
        if inner.store != Err(LoadError::Corrupt) {
            return Err("The library does not need a reset.".into());
        }
        let store = store::reset(&self.dir);
        inner.store = Ok(store.map_err(|e| format!("Could not reset the library: {e}"))?);
        drop(inner);
        self.rescan();
        Ok(())
    }

    /// Reads the current content, and refuses if the file is not what is listed.
    pub fn read(&self, id: &str) -> Result<(PathBuf, Content), String> {
        let snippet = self.lock().snippets.iter().find(|s| s.id == id).cloned();
        let (Some(snippet), Some(root)) = (snippet, self.root()) else {
            return Err("This snippet no longer exists.".into());
        };
        let path = scan::absolute(&root, &snippet.path);
        let result = read_inside(&root, &path);
        match result {
            Ok(content) if content.kind() == snippet.kind => Ok((path, content)),
            Ok(_) => {
                self.rescan();
                Err("This file has changed. The list will refresh.".into())
            }
            Err(e) => {
                self.rescan();
                Err(format!("Could not read “{}”: {e}", snippet.title))
            }
        }
    }
}

fn read_inside(root: &Path, path: &Path) -> io::Result<Content> {
    if !fs::canonicalize(path)?.starts_with(fs::canonicalize(root)?) {
        return Err(io::Error::other("it is outside the snippet folder"));
    }
    files::read(path)
}

struct Worker {
    app: AppHandle,
    cache: Cache,
    /// The watched folder. A new folder at the same path has another ID.
    watched: Option<(PathBuf, FileId, RecommendedWatcher)>,
    watch_failed: Arc<AtomicBool>,
    saved: String,
}

/// What the worker saw, to tell when it should look again without a change.
#[derive(Default)]
struct Seen {
    root: Option<PathBuf>,
    id: Option<FileId>,
    try_again: bool,
}

impl Worker {
    fn new(app: AppHandle) -> Self {
        Worker {
            app,
            cache: Cache::default(),
            watched: None,
            watch_failed: Arc::default(),
            saved: String::new(),
        }
    }

    fn run(mut self, woken: &Receiver<()>) {
        loop {
            let seen = self.update();
            loop {
                match woken.recv_timeout(HEARTBEAT) {
                    Ok(()) => {
                        let start = Instant::now();
                        while start.elapsed() < LONGEST_WAIT && woken.recv_timeout(PAUSE).is_ok() {}
                        break;
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        let id = seen.root.as_ref().and_then(|root| get_file_id(root).ok());
                        if seen.try_again || id != seen.id {
                            break;
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        }
    }

    fn update(&mut self) -> Seen {
        let app = self.app.clone();
        let library = app.state::<Library>();
        let problem = match &library.lock().store {
            Ok(Store { root: Some(_), .. }) => None,
            Ok(_) => Some((State::NoRoot, String::new())),
            Err(LoadError::Corrupt) => Some((
                State::Corrupt,
                "The library file and its backup are damaged.".into(),
            )),
            Err(LoadError::Unreadable(e)) => Some((
                State::Error,
                format!("Could not read the library file: {e}. Restart Paste to try again."),
            )),
        };
        if let Some((state, message)) = problem {
            self.publish(&library, state, message, Vec::new());
            return Seen::default();
        }
        let Some(root) = library.root() else {
            return Seen::default();
        };

        // Watch before scanning, so that no change falls in between.
        let mut seen = Seen {
            root: Some(root.clone()),
            id: get_file_id(&root).ok(),
            try_again: false,
        };
        let mut warnings = Vec::new();
        if let Err(e) = self.watch(&root, seen.id) {
            // Scanning again on every heartbeat stands in for the watcher.
            seen.try_again = true;
            warnings.push(format!("Live updates are not working: {e}"));
        }

        let scan = scan::scan(&root, &library.dir, &mut self.cache);
        let mut inner = library.lock();
        let restored = inner.restored;
        let Ok(store) = &mut inner.store else {
            return Seen::default();
        };
        if store.root.as_ref() != Some(&root) {
            return Seen::default(); // Another root was chosen. A wake is waiting.
        }
        let result = scan.map(|scan| {
            let ids = store.reconcile(&scan, store::now());
            (snippets(&scan, ids), scan)
        });
        let json = store.to_json();
        drop(inner);

        if json != self.saved {
            match store::save(&library.dir, &json) {
                Ok(()) => self.saved = json,
                Err(e) => {
                    seen.try_again = true;
                    warnings.push(format!("Could not save the library: {e}"));
                }
            }
        }
        match result {
            Ok((snippets, scan)) => {
                seen.try_again |= scan.busy;
                match &scan.unreadable[..] {
                    [] => {}
                    [path] => warnings.push(format!("Could not read “{path}”")),
                    paths => warnings.push(format!("Could not read {} locations", paths.len())),
                }
                if restored {
                    warnings.push(
                        "The library file was damaged or missing, so its backup was used".into(),
                    );
                }
                self.publish(&library, State::Ready, warnings.join(". "), snippets);
            }
            Err(e) => {
                let message = format!("{} is unavailable: {e}", root.display());
                self.publish(&library, State::Unavailable, message, Vec::new());
            }
        }
        seen
    }

    fn watch(&mut self, root: &Path, id: Option<FileId>) -> notify::Result<()> {
        let failed = self.watch_failed.swap(false, Ordering::Relaxed);
        let current = self
            .watched
            .as_ref()
            .map(|(path, id, _)| (path.as_path(), *id));
        if !failed && current.is_some() && current == id.map(|id| (root, id)) {
            return Ok(());
        }
        self.watched = None;
        let Some(id) = id else {
            return Ok(()); // The scan reports that the root is unavailable.
        };
        let app = self.app.clone();
        let watch_failed = self.watch_failed.clone();
        let mut watcher = notify::recommended_watcher(move |event: notify::Result<_>| {
            if event.is_err() {
                watch_failed.store(true, Ordering::Relaxed);
            }
            app.state::<Library>().rescan();
        })?;
        watcher.watch(root, RecursiveMode::Recursive)?;
        self.watched = Some((root.to_owned(), id, watcher));
        Ok(())
    }

    fn publish(&self, library: &Library, state: State, message: String, snippets: Vec<Snippet>) {
        let status = Status { state, message };
        let mut inner = library.lock();
        let list_changed = inner.snippets != snippets;
        let status_changed = inner.status != status;
        inner.snippets = snippets;
        inner.status = status.clone();
        drop(inner);
        // The window may already be closing.
        if list_changed {
            let _ = self.app.emit("library-changed", ());
        }
        if status_changed {
            let _ = self.app.emit("library-status", status);
        }
    }
}

fn snippets(scan: &Scan, ids: Vec<String>) -> Vec<Snippet> {
    let mut snippets: Vec<_> = scan
        .files
        .iter()
        .zip(ids)
        .map(|(file, id)| Snippet {
            id,
            title: title(&file.path),
            path: file.path.clone(),
            kind: file.kind,
        })
        .collect();
    snippets.sort_by_cached_key(|s| (s.title.to_lowercase(), s.path.to_lowercase()));
    snippets
}

fn title(path: &str) -> String {
    let stem = Path::new(path).file_stem().unwrap_or_default();
    stem.to_string_lossy().into_owned()
}
