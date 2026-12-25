//! What Windows does for the program: list the drives, ask for administrator rights, show files.

use crate::scan::Drive;
use crate::text::t;
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows_sys::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
};
use windows_sys::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories};
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
use windows_sys::Win32::System::Threading::{ProcessImageLoadPolicy, SetProcessMitigationPolicy};
use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTimeEx};
use windows_sys::Win32::UI::Shell::{
    IsUserAnAdmin, SEE_MASK_INVOKEIDLIST, SHELLEXECUTEINFOW, ShellExecuteExW, ShellExecuteW,
};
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

/// `C:\` for a whole drive.
pub fn is_drive(path: &str) -> bool {
    let b = path.as_bytes();
    (b.len() == 2 || b.len() == 3 && b[2] == b'\\') && b[1] == b':' && b[0].is_ascii_alphabetic()
}

/// What was meant by a path as a person or another program gives it (`c:/`, or `C:"` for `"C:\"`), without asking a drive.
/// Whole, as the program may start again with it from another folder.
pub fn plain(path: &str) -> String {
    let path = path.trim().trim_matches('"').replace('/', "\\");
    if is_drive(&path) {
        return format!("{}:\\", path[..1].to_uppercase());
    }
    let whole = std::path::absolute(&path).ok().and_then(|p| p.to_str().map(str::to_string));
    whole.unwrap_or(path)
}

/// The same the way the rest of the program wants it: whole, without links and short names (`C:\PROGRA~1`), so that what
/// must not be deleted is recognized.
pub fn tidy(path: &str) -> String {
    let path = plain(path);
    if is_drive(&path) {
        return path;
    }
    let full = std::fs::canonicalize(&path).ok().and_then(|p| p.to_str()?.strip_prefix(r"\\?\").map(str::to_string));
    // what lies on the network keeps its letter
    let full = full.filter(|p| p.as_bytes().get(1) == Some(&b':'));
    full.unwrap_or_else(|| path.trim_end_matches('\\').into())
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

/// Year, month and day where this computer stands, from seconds since 1970.
pub fn local_date(seconds: u32) -> (i32, u32, u32) {
    let since_1601 = (seconds as u64 + 11_644_473_600) * 10_000_000;
    let at = FILETIME { dwLowDateTime: since_1601 as u32, dwHighDateTime: (since_1601 >> 32) as u32 };
    let (mut utc, mut here) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    // SAFETY: all four live through the calls; without a time zone it is that of this computer
    unsafe {
        FileTimeToSystemTime(&at, &mut utc);
        SystemTimeToTzSpecificLocalTimeEx(std::ptr::null(), &utc, &mut here);
    }
    (here.wYear.into(), here.wMonth.into(), here.wDay.into())
}

/// Total and free bytes of the drive a path lies on.
pub fn space(path: &str) -> Option<(u64, u64)> {
    let (mut total, mut free) = (0, 0);
    // SAFETY: the text ends with 0, the numbers live through the call
    let ok = unsafe { GetDiskFreeSpaceExW(wide(path).as_ptr(), std::ptr::null_mut(), &mut total, &mut free) };
    (ok != 0).then_some((total, free))
}

/// The kind of a network drive, as `GetDriveTypeW` calls it.
const NETWORK: u32 = 4;

/// What Windows says about the drive or share with this root, which ends with a backslash.
fn drive(path: String, root: &str) -> Option<Drive> {
    let (total, free) = space(root)?;
    let root = wide(root);
    let (mut label, mut system) = ([0u16; 261], [0u16; 64]);
    // SAFETY: all texts end with 0, all buffers have the lengths given
    let kind = unsafe {
        let none = std::ptr::null_mut();
        GetVolumeInformationW(root.as_ptr(), label.as_mut_ptr(), 261, none, none, none, system.as_mut_ptr(), 64);
        GetDriveTypeW(root.as_ptr())
    };
    let text = |b: &[u16]| String::from_utf16_lossy(b.split(|&c| c == 0).next().unwrap_or_default());
    (total > 0).then(|| Drive { path, label: text(&label), system: text(&system), total, free, local: kind != NETWORK })
}

/// The letters in use, one bit for each, and of these either those on the network or the others.
fn letters(network: bool) -> (u32, Vec<char>) {
    // SAFETY: takes nothing and returns one bit for each letter
    let bits = unsafe { GetLogicalDrives() };
    // SAFETY: the text ends with 0
    let far = |c: &char| unsafe { GetDriveTypeW(wide(format!("{c}:\\")).as_ptr()) } == NETWORK;
    let there = (0..26u8).filter(|i| bits >> i & 1 == 1).map(|i| (b'A' + i) as char);
    (bits, there.filter(|c| far(c) == network).collect())
}

/// The drives at this computer.
pub fn near_drives() -> Vec<Drive> {
    letters(false).1.into_iter().map(|c| format!("{c}:\\")).filter_map(|root| drive(root.clone(), &root)).collect()
}

/// The drives on the network by their letters, each with the question about it, which can take long.
pub fn far_drives() -> Vec<(String, impl FnOnce() -> Option<Drive> + Send + 'static)> {
    let (bits, there) = letters(true);
    let mut far: Vec<(char, String)> = there.into_iter().map(|c| (c, format!("{c}:\\"))).collect();
    // Windows keeps the letters of network drives for each logon, and administrator rights are a logon of their own
    if is_admin() {
        far.extend(saved_shares(bits));
        far.sort();
    }
    let ask = |letter: char, path: String| {
        let root = format!("{}\\", path.trim_end_matches('\\'));
        let mut d = drive(path, &root)?;
        if !is_drive(&d.path) {
            // the letter is what people know, but only the path works here
            d.label = format!("{letter}: {}", d.label).trim_end().into();
        }
        Some(d)
    };
    far.into_iter().map(|(letter, path)| (path.clone(), move || ask(letter, path))).collect()
}

/// The network drives this person has set up to come back at each logon, without the letters in `known`.
fn saved_shares(known: u32) -> Vec<(char, String)> {
    let one = |i: u32| {
        let letter = (b'A' + i as u8) as char;
        let mut path = [0u16; 1024];
        let mut len = size_of_val(&path) as u32;
        // SAFETY: the texts end with 0, the buffer has the length given
        let r = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                wide(format!("Network\\{letter}")).as_ptr(),
                wide("RemotePath").as_ptr(),
                RRF_RT_REG_SZ,
                std::ptr::null_mut(),
                path.as_mut_ptr().cast(),
                &mut len,
            )
        };
        let path = String::from_utf16_lossy(path.split(|&c| c == 0).next()?);
        (r == 0 && path.starts_with(r"\\")).then(|| (letter, path.trim_end_matches('\\').to_string()))
    };
    (0..26).filter(|i| known >> i & 1 == 0).filter_map(one).collect()
}

pub fn is_admin() -> bool {
    // SAFETY: takes nothing and only returns yes or no
    unsafe { IsUserAnAdmin() != 0 }
}

/// Starts this program once more with administrator rights; Windows asks the person first. False when they said no.
pub fn start_as_admin(path: Option<&str>) -> bool {
    // what comes after a quote would be an argument of its own
    if path.is_some_and(|p| p.contains('"')) {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else { return false };
    let args = path.map(|p| format!("--scan {}", quoted(p))).unwrap_or_default();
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
    fn the_system_drive_is_there() {
        let all = near_drives();
        // what is read goes by the path that `tidy` makes, and by that a drive must still be found among these
        assert!(all.iter().all(|d| d.local && tidy(&d.path) == d.path));
        let c = all.iter().find(|d| std::env::var("SystemDrive").is_ok_and(|s| d.path.starts_with(&s))).unwrap();
        assert!(c.local && c.total > c.free && !c.system.is_empty());
    }

    #[test]
    fn saved_shares_only_for_free_letters() {
        assert!(saved_shares(u32::MAX).is_empty());
        assert!(saved_shares(0).iter().all(|(_, p)| p.starts_with(r"\\") && !p.ends_with('\\')));
    }

    #[test]
    fn paths_from_outside() {
        assert!(is_drive("C:\\") && is_drive("d:") && !is_drive("C:\\Windows") && !is_drive("\\\\a") && !is_drive(""));
        assert_eq!([tidy("c:"), tidy(" \"D:/a b/\" "), tidy("d:\\")], ["C:\\", "D:\\a b", "D:\\"]);
        let windows = std::env::var("SystemRoot").unwrap();
        assert!(tidy(&format!(r"{windows}\System32\..")).eq_ignore_ascii_case(&windows));
        for path in [windows + r"\System32\..", r"\\nas\daten\".into(), r"C:\gibt es nicht\".into()] {
            let once = tidy(&path);
            assert_eq!(tidy(&once), once);
        }
    }

    #[test]
    fn paths_stay_one_argument() {
        assert_eq!((quoted("C:\\"), quoted("D:\\a b")), ("\"C:\\\\\"".into(), "\"D:\\a b\"".into()));
        assert!([show, open].iter().all(|f| f(Path::new("D:\\a\" /b")).is_err()));
    }
}
