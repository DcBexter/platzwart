//! What Windows does for the program: list the drives, ask for administrator rights, show files.

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use windows_sys::Win32::Storage::FileSystem::{
    GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
};
use windows_sys::Win32::UI::Shell::{
    IsUserAnAdmin, SEE_MASK_INVOKEIDLIST, SHELLEXECUTEINFOW, ShellExecuteExW, ShellExecuteW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

#[derive(Clone, Debug, PartialEq)]
pub struct Drive {
    /// `C:\`
    pub path: String,
    pub label: String,
    pub system: String,
    pub total: u64,
    pub free: u64,
    /// in or at this computer, not on the network
    pub local: bool,
}

impl Drive {
    /// Whether its file table can be read, which is by far the fastest way but needs administrator rights.
    pub fn has_table(&self) -> bool {
        self.local && self.system == "NTFS"
    }
}

fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}

/// Total and free bytes of the drive a path lies on.
pub fn space(path: &str) -> Option<(u64, u64)> {
    let (mut total, mut free) = (0, 0);
    // SAFETY: the text ends with 0, the numbers live through the call
    let ok = unsafe { GetDiskFreeSpaceExW(wide(path).as_ptr(), std::ptr::null_mut(), &mut total, &mut free) };
    (ok != 0).then_some((total, free))
}

/// Can take seconds when a network drive does not answer.
pub fn drives() -> Vec<Drive> {
    // SAFETY: takes nothing and returns one bit for each letter
    let bits = unsafe { GetLogicalDrives() };
    let one = |i: u32| {
        let path = format!("{}:\\", (b'A' + i as u8) as char);
        let (total, free) = space(&path)?;
        let root = wide(&path);
        let (mut label, mut system) = ([0u16; 261], [0u16; 64]);
        // SAFETY: all texts end with 0, all buffers have the lengths given
        let kind = unsafe {
            let none = std::ptr::null_mut();
            GetVolumeInformationW(root.as_ptr(), label.as_mut_ptr(), 261, none, none, none, system.as_mut_ptr(), 64);
            GetDriveTypeW(root.as_ptr())
        };
        let text = |b: &[u16]| String::from_utf16_lossy(b.split(|&c| c == 0).next().unwrap_or_default());
        // 4: a network drive
        (total > 0).then(|| Drive { path, label: text(&label), system: text(&system), total, free, local: kind != 4 })
    };
    (0..26).filter(|i| bits >> i & 1 == 1).filter_map(one).collect()
}

pub fn is_admin() -> bool {
    // SAFETY: takes nothing and only returns yes or no
    unsafe { IsUserAnAdmin() != 0 }
}

/// Starts this program once more with administrator rights; Windows asks the person first. False when they said no.
pub fn start_as_admin(path: Option<&str>) -> bool {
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

fn explorer(arg: String) -> std::io::Result<()> {
    Command::new("explorer.exe").raw_arg(arg).spawn().map(drop)
}

/// Shows an entry in its folder.
pub fn show(path: &Path) -> std::io::Result<()> {
    explorer(format!("/select,\"{}\"", path.display()))
}

/// Opens an entry by way of the desktop: what it starts does not inherit administrator rights.
pub fn open(path: &Path) -> std::io::Result<()> {
    explorer(format!("\"{}\"", path.display()))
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
        let all = drives();
        let c = all.iter().find(|d| std::env::var("SystemDrive").is_ok_and(|s| d.path.starts_with(&s))).unwrap();
        assert!(c.local && c.total > c.free && !c.system.is_empty());
    }

    #[test]
    fn paths_stay_one_argument() {
        assert_eq!((quoted("C:\\"), quoted("D:\\a b")), ("\"C:\\\\\"".into(), "\"D:\\a b\"".into()));
    }
}
