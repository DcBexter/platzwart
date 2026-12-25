//! Updates and the window about the program come from rust-bausteine. Here is what this program tells it. The window
//! and the program for the terminal each update the other with them when it lies beside them.

use crate::text::german;
use rust_bausteine::update::{Program, Settings, TEXTS};

const ABOUT: &str = "Shows which files and folders take up the most space.";

const WINDOW: Program = Program {
    name: "Platzwart",
    about: ABOUT,
    repo: env!("CARGO_PKG_REPOSITORY"),
    version: env!("CARGO_PKG_VERSION"),
    licence: include_str!("../LICENSE"),
    exe: "Platzwart.exe",
    tar_gz: "Platzwart-Linux-x86_64.tar.gz",
    deb: "Platzwart-Linux-amd64.deb",
    rpm: "Platzwart-Linux-x86_64.rpm",
    licences: "LIZENZEN.txt",
    in_archive: "bin/platzwart",
    packaged: "/usr/bin/platzwart",
    companions: &[("platzwart-cli.exe", "bin/platzwart-cli")],
    // on Linux it would otherwise go on in the terminal it may have been started from
    start_args: &["--window"],
    terminal: false,
    special: || None,
    translate,
};

const TERMINAL: Program = Program {
    exe: "platzwart-cli.exe",
    in_archive: "bin/platzwart-cli",
    packaged: "/usr/bin/platzwart-cli",
    companions: &[("Platzwart.exe", "bin/platzwart")],
    start_args: &["--version"],
    terminal: true,
    ..WINDOW
};

/// This program: the window, or the one for the terminal.
pub const PROGRAM: Program = if env!("CARGO_BIN_NAME").len() == "platzwart".len() { WINDOW } else { TERMINAL };

fn translate(english: &'static str) -> &'static str {
    if !german() {
        return english;
    }
    if english == ABOUT {
        return "Zeigt, welche Dateien und Ordner am meisten Platz belegen.";
    }
    TEXTS.iter().find(|text| text.0 == english).map_or(english, |text| text.1)
}

/// Whether the look for updates at the start is switched off from outside, whatever the settings say.
pub fn is_off_by_variable() -> bool {
    std::env::var_os("PLATZWART_NO_UPDATE_CHECK").is_some_and(|v| !v.is_empty())
}

/// The settings for the start. They are a copy, so that the variable does not end up in the file.
pub fn at_start(set: &Settings, off_by_variable: bool) -> Settings {
    Settings { off: set.off || off_by_variable, ..set.clone() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_variable_only_switches_off() {
        let set = |off| Settings { off, last: 7, ..Default::default() };
        assert_eq!([at_start(&set(false), true), at_start(&set(false), false)], [set(true), set(false)]);
        assert_eq!([at_start(&set(true), true), at_start(&set(true), false)], [set(true), set(true)]);
    }
}
