//! Lists the files below the root.

use crate::files::{self, Kind};
use std::{
    collections::HashMap,
    fs::{self, DirEntry, Metadata},
    io::{self, ErrorKind},
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    /// Relative to the root and separated by slashes.
    pub path: String,
    pub kind: Kind,
    /// Windows keeps this when a file is renamed or moved on the same drive.
    pub file_id: Option<String>,
    pub modified: u64,
}

#[derive(Debug, Default)]
pub struct Scan {
    pub files: Vec<Found>,
    /// Folders and files that could not be read. Nothing inside them may be
    /// treated as deleted.
    pub unreadable: Vec<String>,
    /// Another program had a file open, so scanning again soon may help.
    pub busy: bool,
}

/// Remembers what was read from each file, until its size or times change.
#[derive(Default)]
pub struct Cache(HashMap<String, (Stamp, Found)>);

#[derive(PartialEq)]
struct Stamp(u64, u64, u64);

impl Stamp {
    fn new(meta: &Metadata) -> Self {
        Stamp(meta.len(), meta.last_write_time(), meta.creation_time())
    }
}

/// Fails only if the root itself is unavailable.
pub fn scan(root: &Path, skip: &Path, cache: &mut Cache) -> io::Result<Scan> {
    let mut old = std::mem::take(&mut cache.0);
    let mut scan = Scan::default();
    let mut folders = vec![String::new()];
    while let Some(folder) = folders.pop() {
        let entries = match fs::read_dir(absolute(root, &folder)) {
            Ok(entries) => entries,
            Err(e) if folder.is_empty() => return Err(e),
            Err(e) => {
                scan.failed(folder, &e);
                continue;
            }
        };
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(e) if folder.is_empty() => return Err(e),
                Err(e) => {
                    scan.failed(folder.clone(), &e);
                    break;
                }
            };
            let name = entry.file_name();
            let path = match folder.as_str() {
                "" => name.to_string_lossy().into_owned(),
                _ => format!("{folder}/{}", name.to_string_lossy()),
            };
            if name.to_str().is_none() {
                scan.unreadable.push(path);
                continue;
            }
            match classify(&entry, skip) {
                Ok(Entry::Skipped) => {}
                Ok(Entry::Folder) => folders.push(path),
                Ok(Entry::File(meta)) => {
                    let stamp = Stamp::new(&meta);
                    let found = match old.remove(&path) {
                        Some((old_stamp, found)) if old_stamp == stamp => found,
                        _ => match read(&entry.path(), &path, &meta) {
                            Ok(found) => found,
                            Err(e) if e.kind() == ErrorKind::NotFound => continue,
                            Err(e) => {
                                scan.failed(path.clone(), &e);
                                // It exists, so list it, but do not cache this.
                                scan.files.push(Found {
                                    path,
                                    kind: Kind::Other,
                                    file_id: None,
                                    modified: meta.last_write_time(),
                                });
                                continue;
                            }
                        },
                    };
                    cache.0.insert(path, (stamp, found.clone()));
                    scan.files.push(found);
                }
                Err(e) => scan.failed(path, &e),
            }
        }
    }
    // If the root went away part way through, its folders only look empty.
    fs::read_dir(root)?;
    Ok(scan)
}

pub fn absolute(root: &Path, path: &str) -> PathBuf {
    root.join(path.replace('/', "\\"))
}

impl Scan {
    fn failed(&mut self, path: String, error: &io::Error) {
        const ERROR_SHARING_VIOLATION: i32 = 32;
        const ERROR_LOCK_VIOLATION: i32 = 33;
        if error.kind() == ErrorKind::NotFound {
            return; // Deleted while scanning.
        }
        self.busy |= matches!(
            error.raw_os_error(),
            Some(ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION)
        );
        self.unreadable.push(path);
    }
}

fn read(absolute: &Path, path: &str, meta: &Metadata) -> io::Result<Found> {
    Ok(Found {
        path: path.to_owned(),
        kind: files::kind(absolute)?,
        file_id: Some(format!("{:?}", file_id::get_file_id(absolute)?)),
        modified: meta.last_write_time(),
    })
}

enum Entry {
    Skipped,
    Folder,
    File(Metadata),
}

fn classify(entry: &DirEntry, skip: &Path) -> io::Result<Entry> {
    const HIDDEN_OR_SYSTEM: u32 = 0x2 | 0x4;
    let name = entry.file_name().to_string_lossy().to_lowercase();
    let file_type = entry.file_type()?;
    let meta = entry.metadata()?;
    // Windows junctions count as symlinks here.
    if file_type.is_symlink()
        || name.starts_with('.')
        || meta.file_attributes() & HIDDEN_OR_SYSTEM != 0
    {
        return Ok(Entry::Skipped);
    }
    if file_type.is_dir() {
        return Ok(match entry.path() == skip {
            true => Entry::Skipped,
            false => Entry::Folder,
        });
    }
    let temporary = name.ends_with('~')
        || name.starts_with("~$")
        || name.ends_with(".swp")
        || name.ends_with(".tmp")
        || name == "thumbs.db"
        || name == "desktop.ini";
    Ok(match temporary || !file_type.is_file() {
        true => Entry::Skipped,
        false => Entry::File(meta),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{os::windows::fs::OpenOptionsExt, process::Command};

    fn names(scan: &Scan) -> Vec<&str> {
        let mut names: Vec<_> = scan.files.iter().map(|f| f.path.as_str()).collect();
        names.sort();
        names
    }

    fn run(root: &Path) -> Scan {
        scan(root, Path::new(""), &mut Cache::default()).unwrap()
    }

    #[test]
    fn skips_hidden_temporary_and_linked_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir_all(root.join("Work/Deep")).unwrap();
        fs::create_dir(root.join(".git")).unwrap();
        for name in [
            "a.txt",
            "Work/Deep/b",
            ".env",
            ".git/config",
            "a.txt~",
            "~$a.docx",
            "a.SWP",
            "a.tmp",
            "Thumbs.db",
            "Desktop.ini",
            "hidden.txt",
        ] {
            fs::write(root.join(name), "x").unwrap();
        }
        let hide = Command::new("attrib")
            .arg("+h")
            .arg(root.join("hidden.txt"))
            .status();
        assert!(hide.unwrap().success());
        let junction = Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .args([root.join("loop"), root.join("Work")])
            .output();
        assert!(junction.unwrap().status.success());

        assert_eq!(names(&run(root)), ["Work/Deep/b", "a.txt"]);
    }

    #[test]
    fn missing_root_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let gone = dir.path().join("gone");
        assert!(scan(&gone, Path::new(""), &mut Cache::default()).is_err());
    }

    #[test]
    fn locked_file_is_listed_and_reported() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.txt");
        fs::write(&path, "x").unwrap();
        let lock = fs::File::options()
            .read(true)
            .share_mode(0)
            .open(&path)
            .unwrap();
        let mut cache = Cache::default();
        let result = scan(dir.path(), Path::new(""), &mut cache).unwrap();
        assert!(result.busy);
        assert_eq!(result.unreadable, ["a.txt"]);
        assert_eq!(result.files[0].kind, Kind::Other);

        drop(lock);
        let result = scan(dir.path(), Path::new(""), &mut cache).unwrap();
        assert!(!result.busy);
        assert_eq!(result.files[0].kind, Kind::Text);
    }

    #[test]
    fn file_id_survives_a_move_and_an_edit() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("sub")).unwrap();
        fs::write(root.join("a.txt"), "x").unwrap();
        let before = run(root).files.remove(0);
        fs::rename(root.join("a.txt"), root.join("sub/b.txt")).unwrap();
        fs::write(root.join("sub/b.txt"), "changed").unwrap();
        let after = run(root).files.remove(0);
        assert_eq!(after.path, "sub/b.txt");
        assert_eq!(after.file_id, before.file_id);
    }

    #[test]
    fn cache_notices_changed_content() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a");
        let mut cache = Cache::default();
        fs::write(&path, "text").unwrap();
        let mut kind = || scan(dir.path(), Path::new(""), &mut cache).unwrap().files[0].kind;
        assert_eq!(kind(), Kind::Text);
        fs::write(&path, b"nul \0").unwrap();
        assert_eq!(kind(), Kind::Other);
    }

    /// Run with `cargo test --release -- --ignored --nocapture`.
    #[test]
    #[ignore = "measures speed"]
    fn scan_5000_files() {
        let dir = tempfile::tempdir().unwrap();
        for i in 0..5000 {
            let folder = dir.path().join(format!("folder {}", i % 100));
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join(format!("snippet {i}.txt")), format!("Text {i}")).unwrap();
        }
        let mut cache = Cache::default();
        for name in ["first scan", "rescan"] {
            let start = std::time::Instant::now();
            let found = scan(dir.path(), Path::new(""), &mut cache).unwrap();
            println!(
                "{name}: {} files in {:?}",
                found.files.len(),
                start.elapsed()
            );
        }
    }
}
