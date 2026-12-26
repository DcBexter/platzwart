//! What the window and the program for the terminal remember, in one file for both.

use crate::sys;
use rust_bausteine::settings::{Problem, load, save};
use serde::{Deserialize, Serialize};
use std::io::{Error, ErrorKind};
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    /// "", "de" or "en"
    pub language: String,
    /// "", "dark" or "light"
    pub theme: String,
    /// what is switched in the lists
    #[serde(flatten)]
    pub view: rust_bausteine::space_window::Settings,
    /// ask Windows for administrator rights before reading a whole NTFS drive
    pub ask_admin: bool,
    /// the same as `update.off`, for the terminal and for versions before 0.4.0
    pub no_update_look: bool,
    #[serde(flatten)]
    pub update: rust_bausteine::update::Settings,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            language: String::new(),
            theme: String::new(),
            view: Default::default(),
            ask_admin: true,
            no_update_look: false,
            update: Default::default(),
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

/// For the window: a damaged file is put aside, and it says what was wrong, at last with writing a new one.
pub fn open(file: &Path) -> (Settings, Option<Problem>, Result<(), Error>) {
    match load::<Settings>(file) {
        Ok(found) => (found.unwrap_or_default(), None, Ok(())),
        Err(Problem::Damaged { kept }) => {
            let set = damaged(&std::fs::read(&kept).unwrap_or_default());
            // the next start would find no file, and look again
            let saved = if set.no_update_look { save(file, &set) } else { Ok(()) };
            (set, Some(Problem::Damaged { kept }), saved)
        }
        Err(problem) => (damaged(b""), Some(problem), Ok(())),
    }
}

/// For the terminal, which leaves the file as it is. It says what was wrong.
pub fn read(file: &Path) -> (Settings, Result<(), Error>) {
    let bytes = match std::fs::read(file) {
        Err(e) if e.kind() == ErrorKind::NotFound => return (Settings::default(), Ok(())),
        Err(e) => return (damaged(b""), Err(e)),
        Ok(bytes) => bytes,
    };
    serde_json::from_slice(&bytes).map_or_else(|e| (damaged(&bytes), Err(e.into())), |set| (set, Ok(())))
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
        assert!(set.no_update_look && set.ask_admin && !set.update.off);
        assert_eq!(set.view, Default::default());
    }

    /// What an earlier version has written means the same.
    #[test]
    fn all_in_one_file() {
        let old = r#"{"language":"en","theme":"dark","types":false,"map":true,"names":false,"free":true,"ask_admin":false,
            "ask_bin":false,"no_update_look":true,"update_off":true,"update_last":7,"update_found":"","update_notes":"","dup_least":5}"#;
        let set: Settings = serde_json::from_str(old).unwrap();
        let view = &set.view;
        assert_eq!((view.types, view.map, view.names, view.free, view.ask_bin), (false, true, false, true, false));
        assert!(view.dup_least == 5 && !set.ask_admin && set.update.last == 7 && set.theme == "dark");
        let (before, now): (serde_json::Value, _) =
            (serde_json::from_str(old).unwrap(), serde_json::to_value(&set).unwrap());
        assert!(before.as_object().unwrap().iter().all(|(key, value)| now[key] == *value), "{now}");
    }

    #[test]
    fn looking_for_updates_stays_off_in_a_damaged_file() {
        let dir = std::env::temp_dir().join(format!("platzwart-einstellungen-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("settings.json");
        assert!(!read(&file).0.no_update_look && read(&file).1.is_ok() && !open(&file).0.no_update_look);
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
            let (set, read_it) = read(&file);
            assert!(set.no_update_look == off && read_it.is_err(), "terminal {text}");
            let (set, problem, saved) = open(&file);
            assert!(set.no_update_look == off && matches!(problem, Some(Problem::Damaged { .. })), "window {text}");
            assert!(saved.is_ok());
            // the damaged file is not there any more
            assert_eq!((open(&file).0.no_update_look, read(&file).0.no_update_look), (off, off), "next start {text}");
            let _ = std::fs::remove_file(&file);
        }
        // cannot be read at all
        std::fs::create_dir(&file).unwrap();
        assert!(read(&file).0.no_update_look && read(&file).1.is_err() && open(&file).0.no_update_look);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
