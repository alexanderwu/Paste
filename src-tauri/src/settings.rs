use serde::Deserialize;
use std::{fs, io::ErrorKind, path::Path};

#[derive(Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub exclude_from_clipboard_history: bool,
    pub trim_final_line_break: bool,
}

/// A missing file means defaults. Creating the file is part of M3.
pub fn load(path: &Path) -> Result<Settings, String> {
    match fs::read_to_string(path) {
        Ok(json) => parse(&json).map_err(|e| format!("settings.json is invalid: {e}")),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Settings::default()),
        Err(e) => Err(format!("Could not read settings.json: {e}")),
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
    }

    #[test]
    fn missing_file_uses_defaults_and_invalid_json_is_an_error() {
        assert_eq!(
            load(Path::new("does-not-exist.json")),
            Ok(Settings::default())
        );
        assert!(parse("{ nope").is_err());
    }
}
