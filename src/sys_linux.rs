//! What Linux does for the program: show files.

use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Whether the program can ask for administrator rights itself. A whole window with them is not wanted under Linux.
pub const CAN_ELEVATE: bool = false;

/// Where the settings of this program lie.
pub fn settings_dir() -> PathBuf {
    rust_bausteine::settings::folder("Platzwart", "platzwart").unwrap_or_default()
}

pub fn german() -> bool {
    let set = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|k| std::env::var(k).ok()).find(|v| !v.is_empty());
    set.is_some_and(|v| v.starts_with("de"))
}

pub fn start_as_admin(_: Option<&Path>) -> bool {
    false
}

/// `file:///…`; the comma separates several files in what `dbus-send` takes.
fn uri(path: &Path) -> String {
    let mut out = String::from("file://");
    for &b in path.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || b"/-._~".contains(&b) {
            out.push(b as char);
        } else {
            out += &format!("%{b:02X}");
        }
    }
    out
}

fn quiet(program: &str, args: &[&std::ffi::OsStr]) -> bool {
    let done =
        Command::new(program).args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status();
    done.is_ok_and(|s| s.success())
}

/// Asks the file manager of the desktop. One that does not know the question only gets the folder to open.
fn file_manager(what: &str, path: &Path) {
    let (method, path) = (format!("org.freedesktop.FileManager1.{what}"), path.to_path_buf());
    std::thread::spawn(move || {
        let list = format!("array:string:{}", uri(&path));
        let args = [
            "--session",
            "--print-reply",
            "--dest=org.freedesktop.FileManager1",
            "/org/freedesktop/FileManager1",
            &method,
            &list,
            "string:",
        ];
        if !quiet("dbus-send", &args.map(std::ffi::OsStr::new)) {
            quiet("xdg-open", &[path.parent().unwrap_or(&path).as_os_str()]);
        }
    });
}

/// Shows an entry in its folder.
pub fn show(path: &Path) -> std::io::Result<()> {
    file_manager("ShowItems", path);
    Ok(())
}

pub fn open(path: &Path) -> std::io::Result<()> {
    let mut open = Command::new("xdg-open");
    // what it has to say would stand in the middle of the view for the terminal
    let mut child = open.arg(path).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    // someone must take note of its end, or it stays in the list of processes
    std::thread::spawn(move || child.wait());
    Ok(())
}

pub fn properties(path: &Path) {
    file_manager("ShowItemProperties", path);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_for_the_file_manager() {
        assert_eq!(uri(Path::new("/a b/ü,1")), "file:///a%20b/%C3%BC%2C1");
    }
}
