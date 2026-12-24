//! Updates and the window about the program come from rust-bausteine. Here is what this program tells it. The window
//! and the program for the terminal each update the other with them when it lies beside them.

use crate::text::german;
use rust_bausteine::update::{Program, TEXTS};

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
