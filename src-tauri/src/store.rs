//! Keeps `library.json`, and matches its items to the files on disk.

use crate::scan::Scan;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs::{self, File},
    io::{self, ErrorKind, Write},
    path::{Path, PathBuf},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

const VERSION: u32 = 1;
const FILE: &str = "library.json";
const BACKUP: &str = "library.backup.json";
const KEEP_MISSING_SECONDS: u64 = 30 * 24 * 60 * 60;

#[derive(Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Store {
    version: u32,
    pub root: Option<PathBuf>,
    items: BTreeMap<String, Item>,
}

#[derive(Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    path: String,
    /// Replaces the title from the filename.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Tags added by hand. Folder tags come from the path.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    file_id: Option<String>,
    /// Seconds since 1970, UTC.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    missing_since: Option<u64>,
    #[serde(default)]
    pub uses: u32,
    /// Seconds since 1970, UTC.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_used: Option<u64>,
}

impl Default for Store {
    fn default() -> Self {
        Store {
            version: VERSION,
            root: None,
            items: BTreeMap::new(),
        }
    }
}

#[derive(Debug, PartialEq)]
pub enum LoadError {
    /// Neither the store nor its backup is usable.
    Corrupt,
    /// The files may be fine, so they must not be replaced.
    Unreadable(String),
}

/// Also says whether the backup had to be used.
pub fn load(dir: &Path) -> Result<(Store, bool), LoadError> {
    match read(&dir.join(FILE))? {
        Read::Valid(store) => return Ok((store, false)),
        Read::Corrupt => {}
        Read::Missing => {
            if let Read::Missing = read(&dir.join(BACKUP))? {
                return Ok((Store::default(), false));
            }
        }
    }
    match read(&dir.join(BACKUP))? {
        Read::Valid(store) => {
            set_aside(dir, FILE).map_err(|e| LoadError::Unreadable(e.to_string()))?;
            Ok((store, true))
        }
        _ => Err(LoadError::Corrupt),
    }
}

/// Keeps the damaged files under new names and starts again.
pub fn reset(dir: &Path) -> io::Result<Store> {
    set_aside(dir, FILE)?;
    set_aside(dir, BACKUP)?;
    Ok(Store::default())
}

enum Read {
    Valid(Store),
    Corrupt,
    Missing,
}

fn read(path: &Path) -> Result<Read, LoadError> {
    match retry(|| fs::read(path)) {
        Ok(bytes) => Ok(match serde_json::from_slice::<Store>(&bytes) {
            Ok(store) if store.version == VERSION => Read::Valid(store),
            _ => Read::Corrupt,
        }),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Read::Missing),
        Err(e) => Err(LoadError::Unreadable(e.to_string())),
    }
}

fn set_aside(dir: &Path, name: &str) -> io::Result<()> {
    let stem = name.trim_end_matches(".json");
    let kept = dir.join(format!("{stem}.damaged-{}.json", now()));
    match retry(|| fs::rename(dir.join(name), &kept)) {
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

/// Replaces the store and then its backup, so one of them is always complete.
pub fn save(dir: &Path, json: &str) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    for name in [FILE, BACKUP] {
        let temporary = dir.join(format!("{name}.tmp"));
        let mut file = File::create(&temporary)?;
        file.write_all(json.as_bytes())?;
        file.sync_all()?;
        drop(file);
        retry(|| fs::rename(&temporary, dir.join(name)))?;
    }
    Ok(())
}

/// Virus scanners and backup tools can hold a file for a moment.
fn retry<T>(action: impl Fn() -> io::Result<T>) -> io::Result<T> {
    for _ in 0..5 {
        match action() {
            Err(e) if e.kind() != ErrorKind::NotFound => {
                thread::sleep(Duration::from_millis(50));
            }
            result => return result,
        }
    }
    action()
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

impl Store {
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).expect("the store is plain data")
    }

    pub fn item(&self, id: &str) -> Option<&Item> {
        self.items.get(id)
    }

    /// Says whether the item exists.
    pub fn set_metadata(&mut self, id: &str, title: Option<String>, tags: Vec<String>) -> bool {
        let item = self.items.get_mut(id);
        item.map(|item| (item.title, item.tags) = (title, tags))
            .is_some()
    }

    pub fn record_use(&mut self, id: &str, now: u64) {
        if let Some(item) = self.items.get_mut(id) {
            item.uses = item.uses.saturating_add(1);
            item.last_used = Some(now);
        }
    }

    /// Scores each used item. Frequent use raises it, and it halves every 30
    /// days without use.
    pub fn usage(&self, now: u64) -> HashMap<String, f64> {
        let used = self.items.iter().filter_map(|(id, item)| {
            let days = now.saturating_sub(item.last_used?) as f64 / 86_400.0;
            let score = f64::from(item.uses).ln_1p() * 0.5_f64.powf(days / 30.0);
            Some((id.clone(), score))
        });
        used.collect()
    }

    /// Updates the items to match the disk and returns the ID of each file.
    pub fn reconcile(&mut self, scan: &Scan, now: u64) -> Vec<String> {
        let mut ids: Vec<Option<String>> = vec![None; scan.files.len()];

        // A file at a known path keeps its ID, even if an editor replaced it.
        let mut by_path: HashMap<String, &String> = self
            .items
            .iter()
            .map(|(id, item)| (item.path.to_lowercase(), id))
            .collect();
        for (id, file) in ids.iter_mut().zip(&scan.files) {
            *id = by_path.remove(&file.path.to_lowercase()).cloned();
        }

        // The rest may have moved. Hard links share a file ID, so require
        // exactly one lost item and one new file.
        let claimed: HashSet<String> = ids.iter().flatten().cloned().collect();
        let mut lost: HashMap<&str, Vec<&String>> = HashMap::new();
        for (id, item) in &self.items {
            if let Some(file_id) = item.file_id.as_deref()
                && !claimed.contains(id)
            {
                lost.entry(file_id).or_default().push(id);
            }
        }
        let mut new: HashMap<&str, Vec<usize>> = HashMap::new();
        for (index, file) in scan.files.iter().enumerate() {
            if let (None, Some(file_id)) = (&ids[index], file.file_id.as_deref()) {
                new.entry(file_id).or_default().push(index);
            }
        }
        for (file_id, indexes) in new {
            if let ([index], Some([id])) = (&indexes[..], lost.get(file_id).map(|l| &l[..])) {
                ids[*index] = Some((*id).clone());
            }
        }

        let ids: Vec<String> = ids
            .into_iter()
            .map(|id| id.unwrap_or_else(|| Uuid::new_v4().to_string()))
            .collect();
        for (id, file) in ids.iter().zip(&scan.files) {
            let item = self.items.entry(id.clone()).or_default();
            item.path.clone_from(&file.path);
            // A locked file has no ID this time. Keep the one from before.
            if file.file_id.is_some() {
                item.file_id.clone_from(&file.file_id);
            }
            item.missing_since = None;
        }

        let present: HashSet<&String> = ids.iter().collect();
        self.items.retain(|id, item| {
            if present.contains(id) || is_inside(&item.path, &scan.unreadable) {
                return true;
            }
            let since = *item.missing_since.get_or_insert(now);
            now.saturating_sub(since) < KEEP_MISSING_SECONDS
        });
        ids
    }
}

fn is_inside(path: &str, folders: &[String]) -> bool {
    let path = path.to_lowercase();
    folders.iter().any(|folder| {
        path.strip_prefix(&folder.to_lowercase())
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{files::Kind, scan::Found};

    fn disk(files: &[(&str, &str)]) -> Scan {
        let files = files.iter().map(|(path, file_id)| Found {
            path: path.to_string(),
            kind: Kind::Text,
            file_id: Some(file_id.to_string()),
            modified: 0,
        });
        Scan {
            files: files.collect(),
            ..Scan::default()
        }
    }

    #[test]
    fn known_path_keeps_its_id_when_the_file_is_replaced() {
        let mut store = Store::default();
        let before = store.reconcile(&disk(&[("Work/a.txt", "1")]), 0);
        let after = store.reconcile(&disk(&[("work/A.txt", "2")]), 0);
        assert_eq!(before, after);
        assert_eq!(store.items[&after[0]].path, "work/A.txt");
        assert_eq!(store.items[&after[0]].file_id.as_deref(), Some("2"));
    }

    #[test]
    fn moved_file_keeps_its_id() {
        let mut store = Store::default();
        let before = store.reconcile(&disk(&[("a", "1"), ("b", "2")]), 0);
        let after = store.reconcile(&disk(&[("x/b", "2"), ("x/a", "1")]), 0);
        assert_eq!(after, [before[1].clone(), before[0].clone()]);
        assert_eq!(store.items.len(), 2);
    }

    #[test]
    fn usage_fades_and_survives_a_move() {
        const DAY: u64 = 86_400;
        let mut store = Store::default();
        let ids = store.reconcile(&disk(&[("a", "1"), ("b", "2"), ("c", "3")]), 0);
        store.record_use(&ids[0], 0);
        store.record_use(&ids[0], 0);
        assert!(store.set_metadata(&ids[0], Some("A".into()), vec!["t".into()]));
        store.record_use(&ids[1], 30 * DAY);
        store.reconcile(&disk(&[("x", "1"), ("b", "2"), ("c", "3")]), 0);
        let item = store.item(&ids[0]).unwrap();
        assert_eq!(
            (item.title.as_deref(), &*item.tags),
            (Some("A"), &["t".into()][..])
        );
        let usage = store.usage(30 * DAY);
        assert!((usage[&ids[0]] - 3_f64.ln() / 2.0).abs() < 1e-9);
        assert!((usage[&ids[1]] - 2_f64.ln()).abs() < 1e-9);
        assert!(!usage.contains_key(&ids[2]));
    }

    #[test]
    fn ambiguous_moves_get_new_ids() {
        let mut store = Store::default();
        let before = store.reconcile(&disk(&[("a", "1")]), 0);
        let after = store.reconcile(&disk(&[("b", "1"), ("c", "1")]), 0);
        assert!(!after.contains(&before[0]));
        assert_ne!(after[0], after[1]);
    }

    #[test]
    fn missing_file_returns_within_30_days() {
        let mut store = Store::default();
        let before = store.reconcile(&disk(&[("a", "1")]), 100);
        store.reconcile(&disk(&[]), 200);
        store.reconcile(&disk(&[]), 300);
        assert_eq!(store.items[&before[0]].missing_since, Some(200));
        assert_eq!(store.reconcile(&disk(&[("a", "9")]), 400), before);
        assert_eq!(store.items[&before[0]].missing_since, None);

        store.reconcile(&disk(&[]), 500);
        store.reconcile(&disk(&[]), 500 + KEEP_MISSING_SECONDS - 1);
        assert_eq!(store.items.len(), 1);
        store.reconcile(&disk(&[]), 500 + KEEP_MISSING_SECONDS);
        assert!(store.items.is_empty());
    }

    #[test]
    fn unreadable_folder_does_not_lose_its_items() {
        let mut store = Store::default();
        let ids = store.reconcile(&disk(&[("Work/a", "1"), ("Workshop/b", "2")]), 0);
        let mut scan = disk(&[]);
        scan.unreadable.push("work".into());
        store.reconcile(&scan, 5);
        assert_eq!(store.items[&ids[0]].missing_since, None);
        assert_eq!(store.items[&ids[1]].missing_since, Some(5));
    }

    fn sample() -> Store {
        let mut store = Store {
            root: Some("C:\\Snippets".into()),
            ..Store::default()
        };
        store.reconcile(&disk(&[("a", "1")]), 0);
        store
    }

    #[test]
    fn saves_and_loads() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load(dir.path()), Ok((Store::default(), false)));
        save(dir.path(), "old").unwrap();
        save(dir.path(), &sample_json()).unwrap();
        let (store, restored) = load(dir.path()).unwrap();
        assert!(!restored);
        assert_eq!(store.root, sample().root);
        assert_eq!(store.items.len(), 1);
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    fn sample_json() -> String {
        sample().to_json()
    }

    #[test]
    fn damaged_or_missing_store_uses_the_backup() {
        for damage in [Some("{ nope"), Some(r#"{"version":99,"items":{}}"#), None] {
            let dir = tempfile::tempdir().unwrap();
            let file = dir.path().join(FILE);
            save(dir.path(), &sample_json()).unwrap();
            match damage {
                Some(text) => fs::write(&file, text).unwrap(),
                None => fs::remove_file(&file).unwrap(),
            }
            let (store, restored) = load(dir.path()).unwrap();
            assert!(restored);
            assert_eq!(store.items.len(), 1);
            let kept = fs::read_dir(dir.path())
                .unwrap()
                .filter_map(|entry| fs::read_to_string(entry.unwrap().path()).ok())
                .find(|text| Some(text.as_str()) == damage);
            assert_eq!(kept.as_deref(), damage);
        }
    }

    #[test]
    fn two_damaged_files_need_a_reset_that_keeps_them() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(FILE), "bad").unwrap();
        fs::write(dir.path().join(BACKUP), "worse").unwrap();
        assert_eq!(load(dir.path()), Err(LoadError::Corrupt));
        assert!(dir.path().join(FILE).exists());

        assert_eq!(reset(dir.path()).unwrap(), Store::default());
        assert_eq!(load(dir.path()), Ok((Store::default(), false)));
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }
}
