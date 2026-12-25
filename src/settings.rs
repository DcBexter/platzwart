//! What the window and the program for the terminal remember, in one file for both.

use crate::sys;
use rust_bausteine::settings::{Problem, load, save};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    /// "", "de" or "en"
    pub language: String,
    /// "", "dark" or "light"
    pub theme: String,
    pub types: bool,
    pub map: bool,
    pub names: bool,
    pub free: bool,
    /// ask Windows for administrator rights before reading a whole NTFS drive
    pub ask_admin: bool,
    pub ask_bin: bool,
    /// the same as `update.off`, for the terminal and for versions before 0.4.0
    pub no_update_look: bool,
    #[serde(flatten)]
    pub update: rust_bausteine::update::Settings,
    /// smaller files are left out of the search for duplicates
    pub dup_least: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            language: String::new(),
            theme: String::new(),
            types: true,
            map: true,
            names: true,
            free: false,
            ask_admin: true,
            ask_bin: true,
            no_update_look: false,
            update: Default::default(),
            dup_least: 1 << 20,
        }
    }
}

impl Settings {
    pub fn is_german(&self) -> bool {
        match &*self.language {
            "de" => true,
            "en" => false,
            _ => sys::german(),
        }
    }
}

pub fn file() -> PathBuf {
    sys::settings_dir().join("settings.json")
}

/// For the window: a damaged file is put aside, and it says what was wrong.
pub fn open(file: &Path) -> (Settings, Option<Problem>) {
    match load::<Settings>(file) {
        Ok(found) => (found.unwrap_or_default(), None),
        Err(Problem::Damaged { kept }) => {
            let set = damaged(&std::fs::read(&kept).unwrap_or_default());
            if set.no_update_look {
                // the next start would find no file, and look again
                let _ = save(file, &set);
            }
            (set, Some(Problem::Damaged { kept }))
        }
        Err(problem) => (damaged(b""), Some(problem)),
    }
}

/// For the terminal, which leaves the file as it is.
pub fn read(file: &Path) -> Settings {
    match std::fs::read(file) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|_| damaged(&bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Settings::default(),
        Err(_) => damaged(b""),
    }
}

/// The defaults, but whoever switched off looking for updates must not find it on again. Where that cannot be told, it
/// is off too.
fn damaged(bytes: &[u8]) -> Settings {
    let all = serde_json::from_slice::<serde_json::Map<String, serde_json::Value>>(bytes);
    let no_update_look = all.map_or(true, |all| all.get("no_update_look").is_some_and(|off| *off != false));
    Settings { no_update_look, ..Default::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_missing_keeps_its_default() {
        // such a file is what the terminal writes when there was none
        let set: Settings = serde_json::from_str(r#"{"no_update_look": true, "of a later version": [1]}"#).unwrap();
        assert!(set.no_update_look && set.ask_bin && set.map && !set.update.off);
        assert_eq!(set.dup_least, 1 << 20);
    }

    #[test]
    fn looking_for_updates_stays_off_in_a_damaged_file() {
        let dir = std::env::temp_dir().join(format!("platzwart-einstellungen-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("settings.json");
        assert!(!read(&file).no_update_look && !open(&file).0.no_update_look);
        for (text, off) in [
            (r#"{"no_update_look":true,"theme":5}"#, true),
            (r#"{"no_update_look":false,"theme":5}"#, false),
            (r#"{"theme":5}"#, false),
            // here nobody can tell any more
            (r#"{"no_update_look":"true"}"#, true),
            (r#"{"no_update_look":fal"#, true),
            ("", true),
        ] {
            std::fs::write(&file, text).unwrap();
            assert_eq!(read(&file).no_update_look, off, "terminal {text}");
            let (set, problem) = open(&file);
            assert!(set.no_update_look == off && matches!(problem, Some(Problem::Damaged { .. })), "window {text}");
            // the damaged file is not there any more
            assert_eq!((open(&file).0.no_update_look, read(&file).no_update_look), (off, off), "next start {text}");
            let _ = std::fs::remove_file(&file);
        }
        // cannot be read at all
        std::fs::create_dir(&file).unwrap();
        assert!(read(&file).no_update_look && open(&file).0.no_update_look);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
