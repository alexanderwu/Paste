//! Reads `settings.json`, which only the user edits.

use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{ErrorKind, Write},
    path::{Path, PathBuf},
};

#[derive(Debug, Deserialize, PartialEq, Serialize)]
// A misspelled name must not leave a privacy setting off unnoticed.
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct Settings {
    pub exclude_from_clipboard_history: bool,
    pub trim_final_line_break: bool,
    pub editor: Option<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            exclude_from_clipboard_history: false,
            trim_final_line_break: true,
            editor: None,
        }
    }
}

/// Read on every use, so that edits apply at once.
pub struct SettingsFile(pub PathBuf);

impl SettingsFile {
    /// A missing file means defaults. An invalid one is an error, so that a
    /// privacy setting is never silently ignored.
    pub fn load(&self) -> Result<Settings, String> {
        match fs::read_to_string(&self.0) {
            Ok(json) => parse(&json).map_err(|e| format!("settings.json is invalid: {e}")),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Settings::default()),
            Err(e) => Err(format!("Could not read settings.json: {e}")),
        }
    }

    /// Writes the defaults if there is no file yet.
    pub fn create(&self) -> Result<&Path, String> {
        let write = || {
            fs::create_dir_all(self.0.parent().unwrap_or(Path::new("")))?;
            let json = serde_json::to_string_pretty(&Settings::default())?;
            File::create_new(&self.0)?.write_all(json.as_bytes())
        };
        match write() {
            Err(e) if e.kind() != ErrorKind::AlreadyExists => {
                Err(format!("Could not create settings.json: {e}"))
            }
            _ => Ok(&self.0),
        }
    }
}

fn parse(json: &str) -> serde_json::Result<Settings> {
    // Some Windows editors save UTF-8 with a byte order mark.
    serde_json::from_str(json.trim_start_matches('\u{feff}'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_exclusion_is_opt_in() {
        assert!(!parse("{}").unwrap().exclude_from_clipboard_history);
        let on = parse("\u{feff}{\"excludeFromClipboardHistory\": true}").unwrap();
        assert!(on.exclude_from_clipboard_history);
        assert!(parse("{\"excludeFromClipboardHistry\": true}").is_err());
    }

    #[test]
    fn final_line_break_is_trimmed_unless_turned_off() {
        assert!(parse("{}").unwrap().trim_final_line_break);
        assert!(
            !parse("{\"trimFinalLineBreak\": false}")
                .unwrap()
                .trim_final_line_break
        );
    }

    #[test]
    fn creating_never_replaces_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let file = SettingsFile(dir.path().join("new/settings.json"));
        assert_eq!(file.load(), Ok(Settings::default()));
        file.create().unwrap();
        assert_eq!(file.load(), Ok(Settings::default()));

        fs::write(&file.0, "{ nope").unwrap();
        file.create().unwrap();
        assert!(file.load().is_err());
    }
}
