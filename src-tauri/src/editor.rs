//! Opens text files in an editor.
//!
//! The editor is always started directly. Opening a file by its own
//! association would run a `.bat` or `.js` snippet.

use std::{
    env, io,
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    process::Command,
    ptr,
};
use windows_sys::{
    Win32::UI::Shell::{ASSOCF_NONE, ASSOCSTR_EXECUTABLE, AssocQueryStringW},
    w,
};

pub fn open(file: &Path, editor: Option<&Path>) -> Result<(), String> {
    let editor = match editor {
        Some(editor) if is_exe(editor) => editor.to_owned(),
        Some(_) => return Err("The editor in settings.json must be the path of an .exe.".into()),
        None => default_editor(),
    };
    start(&editor, file).map_err(|e| format!("Could not start {}: {e}", editor.display()))
}

fn start(editor: &Path, file: &Path) -> io::Result<()> {
    Command::new(editor).arg(file).spawn().map(drop)
}

/// The program for `.txt` files, or Notepad if that is not a plain `.exe`.
fn default_editor() -> PathBuf {
    associated_with_txt()
        .filter(|editor| is_exe(editor))
        .unwrap_or_else(|| {
            let windows = env::var_os("SystemRoot").unwrap_or("C:\\Windows".into());
            PathBuf::from(windows).join("System32\\notepad.exe")
        })
}

fn is_exe(path: &Path) -> bool {
    path.is_absolute()
        && path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
        && path.is_file()
}

fn associated_with_txt() -> Option<PathBuf> {
    let mut buffer = [0u16; 1024];
    let mut length = buffer.len() as u32;
    // SAFETY: the strings end in NUL, and `length` is the size of `buffer`.
    let result = unsafe {
        AssocQueryStringW(
            ASSOCF_NONE,
            ASSOCSTR_EXECUTABLE,
            w!(".txt"),
            ptr::null(),
            buffer.as_mut_ptr(),
            &mut length,
        )
    };
    let end = buffer.iter().position(|&c| c == 0)?;
    (result == 0).then(|| std::ffi::OsString::from_wide(&buffer[..end]).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_editor_is_an_existing_exe() {
        assert!(is_exe(&default_editor()));
    }

    #[test]
    fn refuses_editors_that_are_not_an_exe() {
        for editor in [
            "notepad.exe",
            "C:\\missing\\editor.exe",
            "C:\\Windows\\win.ini",
        ] {
            assert!(open(Path::new("a.txt"), Some(Path::new(editor))).is_err());
        }
    }
}
