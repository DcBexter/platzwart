//! What Linux does for the program: list the drives, show files.

use crate::scan::Drive;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, mpsc};
use std::time::Duration;

/// Whether the program can ask for administrator rights itself. A whole window with them is not wanted under Linux.
pub const CAN_ELEVATE: bool = false;

/// Where drives are mounted, as `drives` has seen it last.
static ROOTS: Mutex<Vec<String>> = Mutex::new(Vec::new());

const NETWORK: [&str; 8] = ["nfs", "nfs4", "cifs", "smb3", "fuse.sshfs", "fuse.rclone", "9p", "davfs"];
/// What lies on a device, but is a part of the system or of a program.
const SYSTEM: [&str; 6] = ["/boot", "/efi", "/snap", "/var", "/usr", "/etc"];

#[derive(Clone, Debug, PartialEq)]
pub struct Mount {
    pub dir: PathBuf,
    /// the device, or what stands for it
    pub source: String,
    pub system: String,
}

/// The kernel writes blanks, tabs, line ends and backslashes as `\040`.
fn unescape(s: &str) -> Vec<u8> {
    let (b, mut out, mut i) = (s.as_bytes(), Vec::new(), 0);
    while i < b.len() {
        let code = b.get(i + 1..i + 4).filter(|d| b[i] == b'\\' && d.iter().all(|c| (b'0'..=b'7').contains(c)));
        out.push(code.map_or(b[i], |d| d.iter().fold(0, |v: u8, c| v.wrapping_mul(8).wrapping_add(c - b'0'))));
        i += if code.is_some() { 4 } else { 1 };
    }
    out
}

fn parse(mountinfo: &str) -> Vec<Mount> {
    let mut out: Vec<Mount> = Vec::new();
    for line in mountinfo.lines() {
        // id parent major:minor root folder options [more] - system source options
        let Some((head, tail)) = line.split_once(" - ") else { continue };
        let mut tail = tail.split(' ');
        let (Some(dir), Some(system), Some(source)) = (head.split(' ').nth(4), tail.next(), tail.next()) else {
            continue;
        };
        let dir = PathBuf::from(std::ffi::OsString::from_vec(unescape(dir)));
        // a later one on the same folder hides the first
        out.retain(|m| m.dir != dir);
        let source = String::from_utf8_lossy(&unescape(source)).into_owned();
        out.push(Mount { dir, source, system: system.into() });
    }
    out
}

pub fn mounts() -> Vec<Mount> {
    parse(&std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default())
}

/// The mounts that are drives for a person, each device once.
fn for_people(all: Vec<Mount>) -> Vec<Mount> {
    let mut out: Vec<Mount> = Vec::new();
    for m in all {
        let device = m.source.starts_with("/dev/") && m.system != "squashfs" || m.system == "zfs";
        let hidden = SYSTEM.iter().any(|s| m.dir.starts_with(s))
            || m.dir.starts_with("/run") && !m.dir.starts_with("/run/media")
            || m.dir.starts_with("/mnt/wslg");
        let wanted = m.dir == Path::new("/") || (device || NETWORK.contains(&&*m.system)) && !hidden;
        if wanted {
            match out.iter_mut().find(|o| o.source == m.source && device) {
                // the same device a second time: the shorter way is the drive itself
                Some(o) if m.dir.as_os_str().len() < o.dir.as_os_str().len() => *o = m,
                Some(_) => {}
                None => out.push(m),
            }
        }
    }
    out.sort_by(|a, b| a.dir.cmp(&b.dir));
    out
}

/// Total and free bytes of the drive a path lies on.
pub fn space(path: &str) -> Option<(u64, u64)> {
    let path = std::ffi::CString::new(path).ok()?;
    // SAFETY: zeros are a valid value of this struct of numbers
    let mut v: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: the text ends with 0, the struct lives through the call
    if unsafe { libc::statvfs(path.as_ptr(), &mut v) } != 0 {
        return None;
    }
    let free = v.f_bavail * v.f_frsize;
    // what is kept for the administrator counts neither as used nor as free, as in `df`
    Some(((v.f_blocks - v.f_bfree) * v.f_frsize + free, free))
}

/// The name a person gave the file system on a device.
fn label(source: &str) -> Option<String> {
    let device = std::fs::canonicalize(source).ok()?;
    let mut all = std::fs::read_dir("/dev/disk/by-label").ok()?.flatten();
    let hit = all.find(|e| std::fs::canonicalize(e.path()).is_ok_and(|d| d == device))?;
    // blanks are written as `\x20`
    Some(hit.file_name().to_string_lossy().replace("\\x20", " "))
}

/// Can take seconds when a network drive does not answer.
pub fn drives() -> Vec<Drive> {
    let one = |m: Mount| {
        let path = m.dir.to_str()?.to_string();
        let (tx, rx) = mpsc::channel();
        let from = path.clone();
        // a server that is gone holds the question forever, but only this thread
        std::thread::spawn(move || tx.send(space(&from)));
        let (total, free) = rx.recv_timeout(Duration::from_secs(3)).ok()??;
        let local = !NETWORK.contains(&&*m.system);
        let label = label(&m.source).unwrap_or_else(|| if path == "/" { "System".into() } else { String::new() });
        (total > 0).then_some(Drive { path, label, system: m.system, total, free, local })
    };
    let all: Vec<Drive> = for_people(mounts()).into_iter().filter_map(one).collect();
    *ROOTS.lock().unwrap_or_else(|e| e.into_inner()) = all.iter().map(|d| d.path.clone()).collect();
    all
}

/// The folder of a whole drive.
pub fn is_drive(path: &str) -> bool {
    path == "/" || ROOTS.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|r| r == path)
}

/// A path as a person or another program gives it, the way the rest of the program wants it: whole and without links,
/// so that what must not be deleted is recognized.
pub fn tidy(path: &str) -> String {
    let full = std::fs::canonicalize(path).ok().and_then(|p| p.to_str().map(str::to_string));
    full.unwrap_or_else(|| path.into())
}

/// Where the settings of this program lie.
pub fn settings_dir() -> PathBuf {
    let own = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
    own.unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")).join("platzwart")
}

pub fn german() -> bool {
    let set = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|k| std::env::var(k).ok()).find(|v| !v.is_empty());
    set.is_some_and(|v| v.starts_with("de"))
}

/// The font of the desktop, and the signs the program brings along.
pub fn font(family: &str) -> Option<Vec<u8>> {
    let wanted = match family {
        "text" => "sans-serif:fontformat=TrueType:variable=false",
        "bold" => "sans-serif:bold:fontformat=TrueType:variable=false",
        _ => return Some(include_bytes!("../packaging/symbole.ttf").to_vec()),
    };
    let out = Command::new("fc-match").args(["-f", "%{file}", wanted]).output().ok()?;
    let file = Path::new(std::ffi::OsStr::from_bytes(&out.stdout));
    // a collection holds several fonts, and the first may be the wrong one
    file.extension().filter(|e| e.eq_ignore_ascii_case("ttf"))?;
    std::fs::read(file).ok()
}

pub fn is_admin() -> bool {
    // SAFETY: takes nothing and only returns a number
    unsafe { libc::geteuid() == 0 }
}

pub fn start_as_admin(_: Option<&str>) -> bool {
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
    let mut child = Command::new("xdg-open").arg(path).stdin(Stdio::null()).spawn()?;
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
    fn the_system_drive_is_there() {
        let all = drives();
        let root = all.iter().find(|d| d.path == "/").unwrap();
        assert!(root.total >= root.free && !root.system.is_empty() && is_drive("/") && !is_drive("/usr"));
    }

    #[test]
    fn drives_for_people() {
        let text = r"22 1 8:2 /@ / rw shared:1 - btrfs /dev/sda2 rw
23 22 8:2 /@home /home rw shared:2 - btrfs /dev/sda2 rw
24 22 0:5 / /proc rw - proc proc rw
25 22 8:1 / /boot/efi rw - vfat /dev/sda1 rw
26 22 7:0 / /snap/core/1 ro - squashfs /dev/loop0 ro
27 22 8:17 / /run/media/ich/Alte\040Fotos rw - ext4 /dev/sdb1 rw
28 22 0:50 / /mnt/nas rw - nfs4 nas:/daten rw
29 22 0:51 / /run/user/1000 rw - tmpfs tmpfs rw";
        let found: Vec<_> = for_people(parse(text)).into_iter().map(|m| m.dir).collect();
        assert_eq!(found, ["/", "/mnt/nas", "/run/media/ich/Alte Fotos"].map(PathBuf::from));
        assert_eq!(uri(Path::new("/a b/ü,1")), "file:///a%20b/%C3%BC%2C1");
    }
}
