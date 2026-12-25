//! What the window and the program for the terminal remember, in one file for both.

use crate::sys;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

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

#[cfg(test)]
#[test]
fn what_is_missing_keeps_its_default() {
    // such a file is what the terminal writes when there was none
    let set: Settings = serde_json::from_str(r#"{"no_update_look": true, "of a later version": [1]}"#).unwrap();
    assert!(set.no_update_look && set.ask_bin && set.map && !set.update.off);
    assert_eq!(set.dup_least, 1 << 20);
}
