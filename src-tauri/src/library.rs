//! Holds the current library and keeps it up to date on a background thread.

use crate::{
    files::{self, Content, Kind},
    scan::{self, Cache, Found, Scan},
    search::{self, Results, Snippet},
    store::{self, LoadError, Store},
};
use file_id::{FileId, get_file_id};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use serde::Serialize;
use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread,
    time::{Duration, Instant, UNIX_EPOCH},
};
use tauri::{AppHandle, Emitter, Manager};

/// Changes usually come in bursts, so wait for a pause before scanning.
const PAUSE: Duration = Duration::from_millis(300);
const LONGEST_WAIT: Duration = Duration::from_secs(2);
/// How often to check whether the root was removed, replaced or came back.
const HEARTBEAT: Duration = Duration::from_secs(5);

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

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Properties {
    title: String,
    file_title: String,
    tags: Vec<String>,
    folder_tags: Vec<String>,
    path: PathBuf,
    kind: Kind,
    size: u64,
    /// Seconds since 1970, UTC.
    modified: Option<u64>,
    uses: u32,
    last_used: Option<u64>,
}

pub struct Library {
    dir: PathBuf,
    inner: Mutex<Inner>,
    wake: Sender<()>,
    saved: Mutex<String>,
}

struct Inner {
    store: Result<Store, LoadError>,
    restored: bool,
    snippets: Vec<Snippet>,
    /// Usage scores from the last time the list was ranked.
    usage: HashMap<String, f64>,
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
            usage: HashMap::new(),
            status: Status {
                state: State::Scanning,
                message: String::new(),
            },
        }),
        wake,
        saved: Mutex::default(),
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

    /// The order only follows new usage when asked to `rerank`, so that rows do
    /// not move while someone is using the list.
    pub fn search(&self, query: &str, rerank: bool) -> Results {
        let mut inner = self.lock();
        if rerank && let Ok(store) = &inner.store {
            inner.usage = store.usage(store::now());
        }
        search::search(&inner.snippets, &inner.usage, query)
    }

    pub fn record_use(&self, id: &str) {
        if let Ok(store) = &mut self.lock().store {
            store.record_use(id, store::now());
        }
        self.rescan(); // Saves it after a pause.
    }

    /// Writes the store if it differs from the last save.
    pub fn save(&self) -> io::Result<()> {
        // Held while writing, so that an older state cannot land last.
        let mut saved = self.saved.lock().expect("the save lock is not poisoned");
        let json = match &self.lock().store {
            Ok(store) => store.to_json(),
            Err(_) => return Ok(()),
        };
        if json != *saved {
            store::save(&self.dir, &json)?;
            *saved = json;
        }
        Ok(())
    }

    pub fn root(&self) -> Option<PathBuf> {
        self.lock().store.as_ref().ok()?.root.clone()
    }

    pub fn set_root(&self, root: PathBuf) -> Result<(), String> {
        let mut inner = self.lock();
        let store = inner.store.as_mut();
        store.map_err(|_| "The library could not be loaded.")?.root = Some(root);
        inner.snippets.clear();
        inner.status = Status {
            state: State::Scanning,
            message: String::new(),
        };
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

    fn find(&self, id: &str) -> Result<(Snippet, PathBuf, PathBuf), String> {
        let snippet = self.lock().snippets.iter().find(|s| s.id == id).cloned();
        let (Some(snippet), Some(root)) = (snippet, self.root()) else {
            return Err("This snippet no longer exists.".into());
        };
        let path = scan::absolute(&root, &snippet.path);
        Ok((snippet, root, path))
    }

    /// The path of a file that still exists inside the root.
    pub fn path(&self, id: &str) -> Result<PathBuf, String> {
        let (snippet, root, path) = self.find(id)?;
        check_inside(&root, &path).map_err(|e| self.unreadable(&snippet, &e))?;
        Ok(path)
    }

    /// Reads the current content, and refuses if the file is not what is listed.
    pub fn read(&self, id: &str) -> Result<(PathBuf, Content), String> {
        let (snippet, root, path) = self.find(id)?;
        match check_inside(&root, &path).and_then(|()| files::read(&path)) {
            Ok(content) if content.kind() == snippet.kind => Ok((path, content)),
            Ok(_) => {
                self.rescan();
                Err("This file has changed. The list will refresh.".into())
            }
            Err(e) => Err(self.unreadable(&snippet, &e)),
        }
    }

    /// The first lines of a text file.
    pub fn preview(&self, id: &str) -> Result<Option<String>, String> {
        const LINES: usize = 4;
        const LINE_LENGTH: usize = 200;
        let Content::Text(text) = self.read(id)?.1 else {
            return Ok(None);
        };
        let lines = text.lines().take(LINES);
        let short: Vec<String> = lines
            .map(|l| l.chars().take(LINE_LENGTH).collect())
            .collect();
        Ok(Some(short.join("\n")))
    }

    pub fn properties(&self, id: &str) -> Result<Properties, String> {
        let (snippet, root, path) = self.find(id)?;
        let meta = check_inside(&root, &path)
            .and_then(|()| fs::metadata(&path))
            .map_err(|e| self.unreadable(&snippet, &e))?;
        let inner = self.lock();
        let store = inner.store.as_ref().ok();
        let item = store.and_then(|store| store.item(id));
        let item = item.ok_or("This snippet no longer exists.")?;
        let modified = meta.modified().ok();
        let modified = modified.and_then(|time| time.duration_since(UNIX_EPOCH).ok());
        Ok(Properties {
            title: item.title.clone().unwrap_or_default(),
            file_title: title(&snippet.path),
            tags: item.tags.clone(),
            folder_tags: search::folder_tags(&snippet.path),
            path,
            kind: snippet.kind,
            size: meta.len(),
            modified: modified.map(|time| time.as_secs()),
            uses: item.uses,
            last_used: item.last_used,
        })
    }

    /// A blank title brings back the one from the filename.
    pub fn set_metadata(&self, id: &str, new_title: &str, tags: &[String]) -> Result<(), String> {
        let (snippet, _, _) = self.find(id)?;
        let new_title = new_title.trim();
        let new_title = (!new_title.is_empty() && new_title != title(&snippet.path))
            .then(|| new_title.to_owned());
        let tags = search::manual_tags(tags, &search::folder_tags(&snippet.path));
        let known = match &mut self.lock().store {
            Ok(store) => store.set_metadata(id, new_title, tags),
            Err(_) => false,
        };
        if !known {
            return Err("This snippet no longer exists.".into());
        }
        self.rescan();
        self.save()
            .map_err(|e| format!("Could not save the library: {e}"))
    }

    fn unreadable(&self, snippet: &Snippet, error: &io::Error) -> String {
        self.rescan();
        format!("Could not read “{}”: {error}", snippet.title)
    }
}

fn check_inside(root: &Path, path: &Path) -> io::Result<()> {
    match fs::canonicalize(path)?.starts_with(fs::canonicalize(root)?) {
        true => Ok(()),
        false => Err(io::Error::other("it is outside the snippet folder")),
    }
}

struct Worker {
    app: AppHandle,
    /// What the last scan read, and the root it belongs to.
    cache: (PathBuf, Cache),
    /// The watched folder. A new folder at the same path has another ID.
    watched: Option<(PathBuf, FileId, RecommendedWatcher)>,
    watch_failed: Arc<AtomicBool>,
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
            cache: Default::default(),
            watched: None,
            watch_failed: Arc::default(),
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

        if self.cache.0 != root {
            self.cache = (root.clone(), Cache::default());
        }
        let scan = scan::scan(&root, &library.dir, &mut self.cache.1);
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
            (snippets(store, &scan, ids), scan)
        });
        drop(inner);

        if let Err(e) = library.save() {
            seen.try_again = true;
            warnings.push(format!("Could not save the library: {e}"));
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

fn snippets(store: &Store, scan: &Scan, ids: Vec<String>) -> Vec<Snippet> {
    let snippet = |(file, id): (&Found, String)| {
        let mut snippet = Snippet {
            title: title(&file.path),
            path: file.path.clone(),
            kind: file.kind,
            tags: search::folder_tags(&file.path),
            folder: None,
            modified: file.modified.to_string(),
            id,
        };
        if let Some(item) = store.item(&snippet.id) {
            if let Some(title) = &item.title {
                snippet.title.clone_from(title);
            }
            let manual = search::manual_tags(&item.tags, &snippet.tags);
            snippet.tags.extend(manual);
        }
        snippet
    };
    let mut snippets: Vec<_> = scan.files.iter().zip(ids).map(snippet).collect();

    let mut titles: HashMap<String, usize> = HashMap::new();
    for snippet in &snippets {
        *titles.entry(snippet.title.to_lowercase()).or_default() += 1;
    }
    for snippet in &mut snippets {
        if titles[&snippet.title.to_lowercase()] > 1 {
            let folder = snippet
                .path
                .rsplit_once('/')
                .map_or("", |(folder, _)| folder);
            snippet.folder = Some(folder.to_owned());
        }
    }
    snippets.sort_by_cached_key(|s| (search::sort_key(&s.title), search::sort_key(&s.path)));
    snippets
}

fn title(path: &str) -> String {
    let stem = Path::new(path).file_stem().unwrap_or_default();
    stem.to_string_lossy().into_owned()
}
