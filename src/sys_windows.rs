//! What Windows does for the program: ask for administrator rights, show files.

use rust_bausteine::space::text::t;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use windows_sys::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories};
use windows_sys::Win32::System::Threading::{ProcessImageLoadPolicy, SetProcessMitigationPolicy};
use windows_sys::Win32::UI::Shell::{SEE_MASK_INVOKEIDLIST, SHELLEXECUTEINFOW, ShellExecuteExW, ShellExecuteW};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// Whether the program can ask for administrator rights itself.
pub const CAN_ELEVATE: bool = true;

/// Takes libraries only from Windows itself. Otherwise one that lies beside the program, as in the folder for downloads,
/// would run along with administrator rights. `build.rs` does the same for those loaded before `main`.
pub fn only_system_libraries() {
    // PreferSystem32Images, also for the libraries that other libraries bring along
    let prefer = 4u32;
    // SAFETY: one takes only a number, the other a number with its size
    unsafe {
        SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
        SetProcessMitigationPolicy(ProcessImageLoadPolicy, (&raw const prefer).cast(), size_of_val(&prefer));
    }
}

/// Where the settings of this program lie.
pub fn settings_dir() -> std::path::PathBuf {
    rust_bausteine::settings::folder("Platzwart", "platzwart").unwrap_or_default()
}

pub fn german() -> bool {
    use windows_sys::Win32::Globalization::{GetUserDefaultLangID, GetUserDefaultUILanguage};
    // an English Windows with German dates and numbers belongs to someone who reads German
    // SAFETY: both take nothing and only return a number; the lower ten bits are the language, 7 is German
    unsafe { [GetUserDefaultUILanguage(), GetUserDefaultLangID()].iter().any(|l| l & 0x3FF == 7) }
}

fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}

/// Starts this program once more with administrator rights; Windows asks the person first. False when they said no.
pub fn start_as_admin(path: Option<&Path>) -> bool {
    let path = path.map(|p| p.display().to_string());
    // what comes after a quote would be an argument of its own
    if path.as_ref().is_some_and(|p| p.contains('"')) {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else { return false };
    let args = path.map(|p| format!("--scan {}", quoted(&p))).unwrap_or_default();
    // SAFETY: all texts end with 0
    let r = unsafe {
        let none = std::ptr::null();
        ShellExecuteW(
            std::ptr::null_mut(),
            wide("runas").as_ptr(),
            wide(exe).as_ptr(),
            wide(args).as_ptr(),
            none,
            SW_SHOWNORMAL,
        )
    };
    r as usize > 32
}

/// A backslash before the closing quote would otherwise take it away: `"C:\"`.
fn quoted(path: &str) -> String {
    let end = path.len() - path.trim_end_matches('\\').len();
    format!("\"{path}{}\"", "\\".repeat(end))
}

fn explorer(before: &str, path: &Path) -> std::io::Result<()> {
    let path = path.display().to_string();
    // Windows allows no quotes in names, but another system may have written one to the drive. It would end the argument.
    if path.contains('"') {
        return Err(std::io::Error::other(t(
            "Mit einem Anführungszeichen im Namen geht das unter Windows nicht.",
            "Windows cannot do this with a quotation mark in the name.",
        )));
    }
    // with its whole path, or one beside the program would come first
    let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
    Command::new(Path::new(&windows).join("explorer.exe")).raw_arg(format!("{before}\"{path}\"")).spawn().map(drop)
}

/// Shows an entry in its folder.
pub fn show(path: &Path) -> std::io::Result<()> {
    explorer("/select,", path)
}

/// Opens an entry by way of the desktop: what it starts does not inherit administrator rights.
pub fn open(path: &Path) -> std::io::Result<()> {
    explorer("", path)
}

pub fn properties(path: &Path) {
    let (verb, file) = (wide("properties"), wide(path));
    let mut i = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_INVOKEIDLIST,
        lpVerb: verb.as_ptr(),
        lpFile: file.as_ptr(),
        nShow: SW_SHOWNORMAL,
        ..Default::default()
    };
    // SAFETY: the texts live through the call and end with 0
    unsafe { ShellExecuteExW(&mut i) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_stay_one_argument() {
        assert_eq!((quoted("C:\\"), quoted("D:\\a b")), ("\"C:\\\\\"".into(), "\"D:\\a b\"".into()));
        assert!([show, open].iter().all(|f| f(Path::new("D:\\a\" /b")).is_err()));
    }
}
