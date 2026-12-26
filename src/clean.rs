//! Removing files and folders: into the recycle bin or for good, never what the system needs to run.

use rust_bausteine::space::dups::Group;
use rust_bausteine::space::scan::long_path;
#[cfg(not(windows))]
use rust_bausteine::space::scan::{Mount, mounts};
use rust_bausteine::space::text::{reason, t};
#[cfg(windows)]
use rust_bausteine::space::tree::HIDDEN;
use rust_bausteine::space::tree::Tree;
use rust_bausteine::space::{Left, Outcome, Session, Way};
use std::collections::HashMap;
use std::io::{Error, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex, mpsc};

/// Says for each of these entries why it must stay, or `None` when it may go.
pub fn stays(tree: &Tree, ids: &[u32]) -> Vec<Option<String>> {
    let protected = protected(tree);
    ids.iter().map(|&i| protected(i).map(String::from)).collect()
}

/// Says why an entry must stay, or None when it may go.
fn protected(tree: &Tree) -> impl Fn(u32) -> Option<&'static str> {
    // asked for once: with thousands of entries the list would otherwise be read as often
    #[cfg(not(windows))]
    let mounts = mounts();
    move |id| {
        let path = tree.path_of(id);
        let real = really(tree, &path);
        std::iter::once(path).chain(real).find_map(|path| {
            if id == tree.root && path.parent().is_none() {
                return Some(t(
                    "Ein ganzes Laufwerk lässt sich hier nicht löschen.",
                    "A whole drive cannot be deleted here.",
                ));
            }
            #[cfg(not(windows))]
            if let Some(why) = mounted_in(&path, mounts.as_deref()) {
                return Some(why);
            }
            is_needed(tree, id, &path)
        })
    }
}

/// The place an entry was read from, by the letter of its drive: `subst` gives letters to folders, and `C:` can also be
/// reached over the network, as `\\localhost\c$` or with yet another letter; the folder of Windows also as `\\localhost\ADMIN$`.
/// Those of another computer count the same.
// ponytail: what this computer shares by other names, like `\\localhost\Users`, is not recognized; only Windows could tell
fn really(tree: &Tree, path: &Path) -> Option<PathBuf> {
    let real = tree.real.as_ref()?.join(path.strip_prefix(&tree.path).ok()?);
    let text = real.to_string_lossy();
    let Some(share) = text.strip_prefix(r"\\?\UNC\") else {
        return Some(text.strip_prefix(r"\\?\").map_or_else(|| real.clone(), PathBuf::from));
    };
    let (drive, below) = share.split_once('\\')?.1.split_once('$')?;
    let below = below.trim_start_matches('\\');
    if drive.eq_ignore_ascii_case("admin") {
        return Some(PathBuf::from(std::env::var_os("SystemRoot")?).join(below));
    }
    (drive.len() == 1).then(|| format!(r"{drive}:\{below}").into())
}

/// Deleting goes into everything that is mounted below. When that is not known, nothing is safe.
#[cfg(not(windows))]
fn mounted_in(path: &Path, mounts: Option<&[Mount]>) -> Option<&'static str> {
    let Some(mounts) = mounts else {
        return Some(t(
            "Es lässt sich nicht feststellen, ob darin ein Laufwerk eingehängt ist.",
            "It cannot be found out whether a drive is mounted in it.",
        ));
    };
    let inside = mounts.iter().any(|m| m.dir.starts_with(path));
    inside.then(|| t("Darin ist ein Laufwerk eingehängt.", "A drive is mounted in it."))
}

#[cfg(windows)]
fn is_needed(tree: &Tree, id: u32, path: &Path) -> Option<&'static str> {
    // that of the folder that was read is its whole path
    let name = if id == tree.root { path.file_name().unwrap_or_default().to_string_lossy() } else { tree.name(id) };
    let name = name.to_lowercase();
    let on_top = path.parent().is_some_and(|p| p.parent().is_none());
    if on_top && tree.node(id).is(HIDDEN) {
        if name.starts_with("$mft")
            || ["$logfile", "$volume", "$attrdef", "$bitmap", "$boot", "$badclus", "$secure", "$upcase", "$extend", "."]
                .contains(&&*name)
        {
            return Some(t("Das gehört zum Dateisystem.", "This belongs to the file system."));
        }
        if ["pagefile.sys", "swapfile.sys", "hiberfil.sys", "system volume information", "bootmgr", "boot"]
            .contains(&&*name)
        {
            return Some(t(
                "Das verwaltet Windows selbst. Ruhezustand und Auslagerungsdatei lassen sich in den Windows-Einstellungen abschalten.",
                "Windows manages this itself. Hibernation and the page file can be switched off in the Windows settings.",
            ));
        }
    }
    let var = |k: &str| std::env::var_os(k).map(PathBuf::from);
    needed_by_windows(path, tree.node(id).is_dir(), var).then(|| {
        t(
            "Windows oder installierte Programme brauchen diesen Ordner.",
            "Windows or installed programs need this folder.",
        )
    })
}

#[cfg(not(windows))]
fn is_needed(tree: &Tree, id: u32, path: &Path) -> Option<&'static str> {
    needed_by_linux(path, tree.node(id).is_dir(), std::env::var_os("HOME").map(PathBuf::from))
        .then(|| t("Linux oder installierte Programme brauchen das.", "Linux or installed programs need this."))
}

#[cfg(not(windows))]
fn needed_by_linux(path: &Path, is_dir: bool, home: Option<PathBuf>) -> bool {
    // these with all that is in them
    let whole = ["/bin", "/boot", "/dev", "/efi", "/etc", "/lib", "/lib32", "/lib64", "/proc", "/run", "/sbin", "/sys"];
    let whole = whole.iter().chain(&["/usr", "/var/lib/dpkg", "/var/lib/rpm", "/var/lib/pacman"]);
    // systems that lie in one piece, and programs that come with all they need: only their own tools may take them away
    let whole = whole.chain(&["/nix", "/ostree", "/sysroot", "/snap", "/var/lib/flatpak", "/var/lib/snapd"]);
    if whole.into_iter().any(|w| path.starts_with(w))
        && !(path.starts_with("/usr/local") || path.starts_with("/run/media"))
    {
        return true;
    }
    // these themselves and everything above them, but not what is in them
    let own = ["/home", "/mnt", "/media", "/opt", "/root", "/run/media", "/srv", "/tmp", "/usr/local", "/var/cache"];
    let own = own.iter().chain(&["/var/home", "/var/lib/dpkg", "/var/log", "/var/tmp"]).map(PathBuf::from);
    // with `sudo` HOME is that of the administrator, so every folder where homes lie counts as one, on Fedora Atomic too
    let of_others = ["/home", "/var/home"].iter().filter(|_| is_dir).filter_map(|all| {
        let name = path.strip_prefix(all).ok()?.components().next()?;
        Some(Path::new(all).join(name))
    });
    let homes = home.into_iter().chain(of_others);
    let of_home = homes.flat_map(|h| [".config", ".local/share", ".local/bin"].map(|d| h.join(d)));
    own.chain(of_home).any(|p| p.starts_with(path))
}

/// `var` gives the folders of the system by the names of their environment variables.
#[cfg(windows)]
fn needed_by_windows(path: &Path, is_dir: bool, var: impl Fn(&str) -> Option<PathBuf>) -> bool {
    let low = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    let path = low(path);
    let windows = var("SystemRoot").map(|p| low(&p));
    // these with all that is in them
    let whole = windows.iter().flat_map(|w| {
        [
            "system32",
            "syswow64",
            "winsxs",
            "servicing",
            "boot",
            "fonts",
            "systemapps",
            "installer",
            "inf",
            "assembly",
            "microsoft.net",
            "explorer.exe",
        ]
        .map(|d| w.join(d))
    });
    if whole.into_iter().any(|w| path.starts_with(w)) {
        return true;
    }
    // these themselves and everything above them, but not what is in them
    let own = [
        "SystemRoot",
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramData",
        "PUBLIC",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
    ];
    // when another account confirmed the question of Windows, USERPROFILE is that of the administrator, so every folder
    // beside it or beside the public one counts as one
    let of_others = ["USERPROFILE", "PUBLIC"].iter().filter(|_| is_dir).filter_map(|k| {
        // one that lies right on a drive says nothing about the folders beside it
        let all = low(var(k)?.parent().filter(|all| all.parent().is_some())?);
        let name = path.strip_prefix(&all).ok()?.components().next()?;
        Some(all.join(name).join("appdata"))
    });
    let of_others = of_others.flat_map(|data| ["local", "roaming"].map(|d| data.join(d)));
    own.iter().filter_map(|k| var(k)).map(|p| low(&p)).chain(of_others).any(|p| p.starts_with(&path))
}

struct Done {
    path: PathBuf,
    error: Option<String>,
    /// for certain nothing of it was deleted
    whole: bool,
    /// more rights could have helped
    denied: bool,
    /// nothing of it is left
    gone: bool,
}

pub struct Job {
    rx: mpsc::Receiver<Vec<Done>>,
    at: Arc<AtomicUsize>,
    /// what has not been begun stays
    pub stop: Arc<AtomicBool>,
}

impl Job {
    /// Tells the session how far it is, and at the end what became of each entry. True when that is said. `hint` says what
    /// may help where rights are missing.
    pub fn tell(&self, session: &mut Session, hint: &str) -> bool {
        session.deleted_so_far(self.at.load(Relaxed));
        let done = match self.rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return false,
            done => done.unwrap_or_default(),
        };
        let outcome = |d: Done| Outcome {
            path: d.path,
            left: match (d.gone, d.whole) {
                (true, _) => Left::Nothing,
                (_, true) => Left::All,
                _ => Left::Some,
            },
            why: d
                .error
                .filter(|_| !d.gone)
                .map(|why| if d.denied && !hint.is_empty() { format!("{why} {hint}") } else { why }),
        };
        session.deleted(done.into_iter().map(outcome).collect());
        true
    }
}

/// Does what `Action::Delete` of this session asks for, in a thread of its own.
pub fn begin(session: &Session, paths: &[PathBuf], way: Way, wake: impl Fn() + Send + 'static) -> Option<Job> {
    let ids: HashMap<&Path, u32> = session.going().collect();
    let list: Vec<u32> = paths.iter().filter_map(|path| ids.get(&**path).copied()).collect();
    Some(start(session.tree()?, session.known(), &list, way == Way::ForGood, wake))
}

/// A file as it was when it was read.
struct Seen {
    path: PathBuf,
    size: u64,
    mtime: u32,
}

impl Seen {
    fn new(tree: &Tree, id: u32) -> Seen {
        let n = tree.node(id);
        Seen { path: tree.path_of(id), size: n.size, mtime: n.mtime }
    }

    fn is_same(&self) -> Result<bool, Error> {
        let now = long_path(&self.path).symlink_metadata()?;
        let since_1970 = now.modified()?.duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
        Ok((now.len(), since_1970.min(u32::MAX.into())) == (self.size, self.mtime.into()))
    }
}

/// An entry that is to go.
struct Going {
    path: PathBuf,
    /// what is known to have copies, itself or in it, each file with the copies that stay
    copies: Vec<(Seen, Arc<[Seen]>)>,
}

/// Deletes the entries in a thread of its own. Of some files it is known that there are others like them, and the question
/// before said whether one stays: they, or the folder they lie in, only go while that is still so. Everything else goes,
/// also when it was written to since.
fn start<'a>(
    tree: &Tree,
    known: impl Iterator<Item = &'a Group>,
    list: &[u32],
    for_good: bool,
    wake: impl Fn() + Send + 'static,
) -> Job {
    let mut copies: HashMap<u32, Vec<_>> = list.iter().map(|&i| (i, Vec::new())).collect();
    for g in known {
        let (go, stay): (Vec<u32>, Vec<u32>) =
            g.ids.iter().partition(|&&i| tree.up(i).any(|a| copies.contains_key(&a)));
        if go.is_empty() {
            continue;
        }
        let stay: Arc<[Seen]> = stay.into_iter().map(|i| Seen::new(tree, i)).collect();
        for i in go {
            for with in tree.up(i) {
                if let Some(copies) = copies.get_mut(&with) {
                    copies.push((Seen::new(tree, i), stay.clone()));
                }
            }
        }
    }
    let going = |&id: &u32| Going { path: tree.path_of(id), copies: copies.remove(&id).unwrap_or_default() };
    work(tree.path.clone(), tree.real.clone(), list.iter().map(going).collect(), for_good, wake)
}

/// The entries lie in the folder `root`, which led to `real` when it was read.
fn work(
    root: PathBuf,
    real: Option<PathBuf>,
    list: Vec<Going>,
    for_good: bool,
    wake: impl Fn() + Send + 'static,
) -> Job {
    let (tx, rx) = mpsc::channel();
    let at = Arc::new(AtomicUsize::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let job = Job { rx, at: at.clone(), stop: stop.clone() };
    std::thread::spawn(move || {
        let one = |Going { path, copies }: Going| {
            let checked = still_there(&root, real.as_deref(), &path);
            let mut copies = copies.iter().take_while(|_| !stop.load(Relaxed));
            let checked = checked.and_then(|()| copies.try_for_each(|(file, stay)| still_a_copy(file, stay)));
            // comparing many files takes a while, and until here nothing of this entry has gone
            if stop.load(Relaxed) {
                return None;
            }
            let refused = checked.is_err();
            let r = checked.and_then(|()| if for_good { remove(&path) } else { recycle(&path) });
            at.fetch_add(1, Relaxed);
            wake();
            Some(Done {
                // `NotFound` would also be a network that is off
                gone: !refused
                    && long_path(&path).symlink_metadata().is_err_and(|e| matches!(e.raw_os_error(), Some(2 | 3))),
                // the last is what `kept` makes of it, not the system
                whole: refused
                    || r.as_ref().is_err_and(|e| e.kind() == ErrorKind::Unsupported && e.raw_os_error().is_none()),
                path,
                error: r.as_ref().err().map(reason),
                denied: r.is_err_and(|e| e.kind() == ErrorKind::PermissionDenied),
            })
        };
        let done = list.into_iter().map_while(one).collect();
        let _ = tx.send(done);
        wake();
    });
    job
}

/// Refuses when the way to this entry leads somewhere else by now. When it was read, there was no link below `root`, so
/// someone put one there since, and deleting would hit another place, with administrator rights any at all.
// ponytail: an exchange in the instant between this and the deletion stays possible; only deleting by handle would rule it
// out. Nor does a path tell drives apart: another one with the same letter goes unnoticed, and one that was mounted on the way
// since, under Windows only one without a letter
fn still_there(root: &Path, real: Option<&Path>, path: &Path) -> Result<(), Error> {
    // one question for the whole way, as there can be thousands of entries
    let straight = || {
        let dir = path.parent()?;
        Some(long_path(dir).canonicalize().ok()? == real?.join(dir.strip_prefix(root).ok()?))
    };
    let step_by_step = || {
        let mut below = path.ancestors().skip(1).take_while(|p| *p != root && p.starts_with(root));
        // some drives never say where a folder really lies, there it is None both times
        root.canonicalize().ok().as_deref() == real && !below.any(|p| long_path(p).is_symlink())
    };
    if straight() == Some(true) || step_by_step() {
        // a drive may have been mounted since the question
        #[cfg(not(windows))]
        if let Some(why) = mounted_in(path, mounts().as_deref()) {
            return Err(Error::other(why));
        }
        return Ok(());
    }
    // the folder may be gone, or the network off
    long_path(root).metadata()?;
    Err(Error::other(t("Der Ordner führt inzwischen woandershin.", "The folder leads somewhere else by now.")))
}

/// Refuses when this may be the last file with its content by now. `stay` is empty when none was meant to be left.
fn still_a_copy(file: &Seen, stay: &[Seen]) -> Result<(), Error> {
    let changed = match file.is_same() {
        Ok(true) => stay.iter().all(|s| !s.is_same().unwrap_or(false)) && !stay.is_empty(),
        Ok(false) => true,
        // deleting says so itself
        Err(e) if e.kind() == ErrorKind::NotFound => false,
        Err(e) => return Err(e),
    };
    if changed {
        return Err(Error::other(t(
            "Eine Datei oder die Kopie, die bleiben soll, hat sich geändert. Bitte alles neu einlesen.",
            "A file or the copy that should stay has changed. Please read everything again.",
        )));
    }
    Ok(())
}

fn remove(path: &Path) -> Result<(), Error> {
    let p = long_path(path);
    let kind = p.symlink_metadata()?.file_type();
    // the standard library never follows a junction or link out of the folder
    if kind.is_dir() {
        return std::fs::remove_dir_all(&p);
    }
    std::fs::remove_file(&p).or_else(|e| if kind.is_symlink() { std::fs::remove_dir(&p) } else { Err(e) })
}

fn recycle(path: &Path) -> Result<(), Error> {
    // where there is no recycle bin yet, two at once both want to make it, and Windows refuses one of them
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    // without this, Windows takes `folder.` on the way for `folder`, and what lies there would go
    trash::delete(long_path(path)).map_err(kept)
}

/// Brings back what went to the recycle bin from these places. For each it says why that did not work, if so.
pub fn restore(paths: &[PathBuf]) -> Vec<Result<(), String>> {
    // reading the recycle bin takes a while when it is full, so only once
    let mut bin = trash::os_limited::list().map_err(|e| reason(&kept(e)));
    let mut one = |path: &PathBuf| {
        let items = bin.as_mut().map_err(|e| e.clone())?;
        let place = as_the_bin_says(path);
        let same = (0..items.len()).filter(|&i| items[i].original_path() == place);
        // the same place may have been emptied several times. Linux does not say when, but its note about it does
        let written = |i: usize| Path::new(&items[i].id).metadata().and_then(|m| m.modified()).ok();
        let Some(last) = same.max_by_key(|&i| (items[i].time_deleted, written(i))) else {
            return Err(t("Das liegt nicht mehr im Papierkorb.", "This is no longer in the recycle bin.").into());
        };
        trash::os_limited::restore_all([items.swap_remove(last)]).map_err(|e| match e {
            trash::Error::RestoreCollision { .. } => t(
                "Dort liegt inzwischen etwas anderes mit diesem Namen. Es ist noch im Papierkorb.",
                "Something else with this name is there by now. It is still in the recycle bin.",
            )
            .into(),
            e => reason(&kept(e)),
        })
    };
    paths.iter().map(&mut one).collect()
}

/// The recycle bin knows the place where something really lay, past all links, and names it the usual way.
fn as_the_bin_says(path: &Path) -> PathBuf {
    let real = path.parent().and_then(|dir| long_path(dir).canonicalize().ok()).zip(path.file_name());
    let Some((dir, name)) = real else { return path.into() };
    let real = dir.join(name);
    match real.to_str().and_then(|p| p.strip_prefix(r"\\?\")) {
        Some(plain) if cfg!(windows) => plain.into(),
        _ => real,
    }
}

/// Why something did not go to the recycle bin, where possible in the numbers `reason` knows.
fn kept(e: trash::Error) -> Error {
    let no_bin = || {
        let text = t(
            "Hier geht es nicht in den Papierkorb. Endgültig löschen: Umschalt+Entf.",
            "The Recycle Bin does not work here. Delete for good: Shift+Del.",
        );
        Error::new(ErrorKind::Unsupported, text)
    };
    match e {
        #[cfg(windows)]
        trash::Error::Os { code, description } => match code as u32 {
            // the recycle bin has its own: no rights, in use, not there, network gone
            0x8027_0002 | 0x8027_0021 | 0x8027_0022 => Error::from_raw_os_error(5),
            0x8027_0027 | 0x8027_0028 => Error::from_raw_os_error(32),
            0x8027_0023 | 0x8027_0024 => Error::from_raw_os_error(2),
            0x8027_0025 | 0x8027_0026 => Error::from_raw_os_error(53),
            // unknown, none on this drive, too large, too deep, not found, and names like `con` or with a dot at the end
            0x8027_0035..=0x8027_0038 | 0x8027_003A | 0x8007_007B => no_bin(),
            // one of the system
            c if c >> 16 == 0x8007 => Error::from_raw_os_error((c & 0xFFFF) as i32),
            _ => Error::other(description),
        },
        #[cfg(not(windows))]
        trash::Error::Os { description, .. } => Error::other(description),
        #[cfg(not(windows))]
        trash::Error::FileSystem { source, .. } => source,
        trash::Error::Unknown { description } => Error::other(description),
        // no rights, or a drive that does not say where a folder really lies
        trash::Error::CanonicalizePath { original } => {
            original.canonicalize().err().filter(|e| e.kind() == ErrorKind::PermissionDenied).unwrap_or_else(no_bin)
        }
        e => Error::other(e.to_string()),
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use rust_bausteine::space::scan::{scan, tidy};

    #[cfg(not(windows))]
    #[test]
    fn linux_stays() {
        let needed = |p: &str| needed_by_linux(Path::new(p), true, Some("/home/ich".into()));
        for p in [
            "/",
            "/usr",
            "/usr/bin/env",
            "/etc/fstab",
            "/home",
            "/home/ich",
            "/home/ich/.config",
            "/home/du",
            "/home/du/.config",
            "/home/du/.local",
            "/var/home",
            "/var/home/du/.local/share",
            "/var",
            "/var/lib",
            "/usr/local",
            "/nix/store/abc-glibc",
            "/ostree/repo",
            "/sysroot/ostree",
            "/snap/core/1",
            "/var/lib/flatpak/app",
            "/var/lib/snapd/snaps/core_1.snap",
        ] {
            assert!(needed(p), "{p}");
        }
        // with `sudo`
        let needed_with_sudo = |p: &str, is_dir| needed_by_linux(Path::new(p), is_dir, Some("/root".into()));
        assert!(needed_with_sudo("/home/ich/.config", true) && needed_with_sudo("/home/ich", true));
        assert!(!needed_with_sudo("/home/backup.tar.gz", false));
        for p in [
            "/home/ich/Downloads",
            "/home/ich/.cache",
            "/home/ich/.config/x",
            "/home/du/Downloads",
            "/home/du/.config/x",
            "/opt/spiel",
            "/var/log/alt.gz",
            "/usr/local/x",
            "/usrx",
            "/nixos",
            "/var/lib/docker",
        ] {
            assert!(!needed(p), "{p}");
        }
    }

    #[cfg(not(windows))]
    #[test]
    fn what_holds_a_drive_stays() {
        let mount = Mount { dir: "/a/b/c".into(), source: String::new(), system: String::new() };
        let stays = |path: &str| mounted_in(Path::new(path), Some(std::slice::from_ref(&mount))).is_some();
        assert!(stays("/a/b") && stays("/a/b/c") && !stays("/a/b/c/d") && !stays("/a/x"));
        assert!(mounted_in(Path::new("/a/x"), None).is_some());
    }

    #[cfg(windows)]
    #[test]
    fn windows_stays() {
        let var = |k: &str| {
            Some(PathBuf::from(match k {
                "SystemRoot" => r"C:\WINDOWS",
                "ProgramFiles" => r"C:\Program Files",
                "USERPROFILE" => r"C:\Users\ich",
                "LOCALAPPDATA" => r"C:\Users\ich\AppData\Local",
                _ => return None,
            }))
        };
        // another account confirmed the question for administrator rights
        let of_admin = |k: &str| match k {
            "USERPROFILE" => Some(r"E:\Konten\Admin".into()),
            "PUBLIC" => Some(r"D:\Public".into()),
            _ => var(k),
        };
        let needed = |p: &str, is_dir| needed_by_windows(Path::new(p), is_dir, of_admin);
        for p in ["", r"\ich", r"\ICH\AppData", r"\ich\AppData\Local", r"\ich\AppData\Roaming"] {
            assert!(needed(&format!(r"E:\Konten{p}"), true), "{p}");
        }
        for p in [r"E:\Konten\ich\Downloads", r"E:\Konten\ich\AppData\Local\Temp", r"E:\Spiele", r"D:\Spiele"] {
            assert!(!needed(p, true), "{p}");
        }
        assert!(!needed(r"E:\Konten\sicherung.zip", false));
        // the own folder lies on another drive than those of the others
        let apart = |k: &str| if k == "PUBLIC" { Some(r"D:\Leute\Public".into()) } else { var(k) };
        for (p, stays) in [("", true), (r"\Public", true), (r"\anna", true), (r"\anna\Bilder", false)] {
            assert_eq!(needed_by_windows(Path::new(&format!(r"D:\Leute{p}")), true, apart), stays, "{p}");
        }
        for p in [
            r"C:\Windows",
            r"c:\windows\System32\drivers",
            r"C:\Windows\Installer\1a2b.msi",
            r"C:\Windows\explorer.exe",
            r"C:\Users",
            r"C:\Users\Ich",
            r"C:\Users\ich\AppData",
            r"C:\Program Files",
            r"C:\",
        ] {
            assert!(needed_by_windows(Path::new(p), true, var), "{p}");
        }
        for p in [
            r"C:\Windows\Temp\x",
            r"C:\Windows.old",
            r"C:\Users\ich\Downloads",
            r"C:\Program Files\Spiel",
            r"D:\Windows",
        ] {
            assert!(!needed_by_windows(Path::new(p), true, var), "{p}");
        }
    }

    /// Which of the entries `names` of a folder must stay, and at last whether that folder itself must. All are hidden.
    #[cfg(windows)]
    fn kept_in(path: &str, real: Option<&str>, names: &[&str]) -> Vec<bool> {
        use rust_bausteine::space::tree::{Builder, Kind};
        let mut b = Builder::new(path);
        let all = [0].into_iter().chain(names.iter().map(|name| b.add(0, name, Kind::Folder, 0)).collect::<Vec<_>>());
        all.for_each(|id| b.flag(id, HIDDEN));
        let mut tree = b.build();
        tree.real = real.map(PathBuf::from);
        let protected = protected(&tree);
        (1..=names.len() as u32).chain([0]).map(|id| protected(id).is_some()).collect()
    }

    #[cfg(windows)]
    #[test]
    fn what_windows_manages_stays() {
        let names = ["Boot", "System Volume Information", "pagefile.sys", "$MFT", "Spiele"];
        assert_eq!(kept_in(r"Q:\", None, &names), [true, true, true, true, false, true]);
        // the same names further down belong to someone else
        assert_eq!(kept_in(r"Q:\Spiele", None, &names), [false; 6]);
        // the folder itself was read
        for name in &names[..4] {
            assert_eq!(kept_in(&format!(r"Q:\{name}"), None, &[]), [true], "{name}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn what_windows_needs_stays_on_every_way_there() {
        let windows = std::env::var("SystemRoot").unwrap();
        let (drive, name) = windows.split_once(":\\").unwrap();
        let share = format!(r"\\?\UNC\localhost\{drive}$\");
        let ways = [
            (format!(r"{drive}:\"), None),
            // a letter for the drive, made with `subst`
            (r"Q:\".into(), Some(format!(r"\\?\{drive}:\"))),
            // the drive over the network, without and with a letter
            (format!(r"\\localhost\{drive}$"), Some(share.clone())),
            (r"Q:\".into(), Some(share)),
        ];
        // the folder of Windows has a share of its own
        let admin = Some(r"\\?\UNC\localhost\ADMIN$\");
        for (path, real) in [(r"\\localhost\ADMIN$", admin), (r"Q:\", admin), (r"Q:\", Some(r"\\?\UNC\ich\admin$"))] {
            assert_eq!(kept_in(path, real, &["System32", "Temp"]), [true, false, true], "{path} {real:?}");
        }
        for (path, real) in ways {
            assert_eq!(kept_in(&path, real.as_deref(), &[name, "Spiele"]), [true, false, true], "{path} {real:?}");
        }
        // a letter for a folder in it
        assert_eq!(kept_in(r"Q:\", Some(&format!(r"\\?\{windows}")), &["System32", "Temp"]), [true, false, true]);
        assert_eq!(kept_in(r"Q:\", Some(r"\\?\UNC\nas\daten\"), &[name, "Spiele"]), [false, false, true]);
        // a drive in a folder of another one
        assert_eq!(kept_in(r"Q:\Laufwerk", Some(&format!(r"\\?\{drive}:\")), &[]), [true]);
    }

    /// A new folder, by the name the program would read it with.
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("{name}{}", std::process::id()));
        // an earlier run may have broken off
        let _ = std::fs::remove_dir_all(long_path(&dir));
        std::fs::create_dir_all(&dir).unwrap();
        tidy(&text(&dir))
    }

    fn text(path: &Path) -> String {
        path.to_str().unwrap().into()
    }

    /// A junction, for which Windows needs no rights, or a symbolic link.
    pub fn link(from: &Path, to: &Path) {
        #[cfg(windows)]
        {
            let made =
                std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(from).arg(to).output().unwrap();
            assert!(made.status.success());
        }
        #[cfg(not(windows))]
        std::os::unix::fs::symlink(to, from).unwrap();
    }

    fn led_to(root: &Path) -> Option<PathBuf> {
        root.canonicalize().ok()
    }

    fn going(path: &Path) -> Going {
        Going { path: path.into(), copies: Vec::new() }
    }

    fn delete(root: &Path, real: Option<PathBuf>, path: &Path, for_good: bool) -> Done {
        let job = work(root.into(), real, vec![going(path)], for_good, || {});
        job.rx.recv().unwrap().pop().unwrap()
    }

    #[cfg(windows)]
    const NO_BIN: Option<&str> = Some("Hier geht es nicht in den Papierkorb. Endgültig löschen: Umschalt+Entf.");
    const ELSEWHERE: Option<&str> = Some("Der Ordner führt inzwischen woandershin.");

    #[test]
    fn a_folder_exchanged_for_a_link_is_left_alone() {
        let dir = folder("platzwart-tausch-");
        let keep = dir.join("bleibt").join("tief");
        std::fs::create_dir_all(&keep).unwrap();
        std::fs::write(keep.join("wichtig"), "x").unwrap();
        let was = dir.join("war_ordner");
        std::fs::create_dir_all(was.join("tief")).unwrap();
        // below the folder that was read, that folder itself, and above it
        let roots = [dir.clone(), was.clone(), was.join("tief")].map(|root| (led_to(&root), root));
        std::fs::remove_dir_all(&was).unwrap();
        link(&was, &dir.join("bleibt"));
        for (real, root) in &roots {
            for for_good in [true, false] {
                for name in ["wichtig", "fehlt"] {
                    let done = delete(root, real.clone(), &was.join("tief").join(name), for_good);
                    assert_eq!(done.error.as_deref(), ELSEWHERE);
                    assert!(!done.gone && done.whole && keep.join("wichtig").exists());
                }
            }
        }
        // when the folder that was read is gone altogether, that is what is said
        let gone = dir.join("weg");
        let done = delete(&gone, roots[1].0.clone(), &gone.join("x"), true);
        assert!(!done.gone && done.error.as_deref() == Some("Das gibt es nicht (mehr)."));
        // a link that was there from the start is no hindrance
        let root = was.join("tief");
        assert!(delete(&root, led_to(&root), &root.join("wichtig"), true).gone);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The way over the network and drives without a letter, where this computer has them.
    #[cfg(windows)]
    #[test]
    fn exchanged_where_windows_says_less() {
        let dir = folder("platzwart-weit-");
        let far = text(&dir).replacen("C:", r"\\localhost\c$", 1);
        if far.starts_with(r"\\") && Path::new(&far).is_dir() {
            let was = Path::new(&far).join("war_ordner");
            std::fs::create_dir_all(dir.join("bleibt")).unwrap();
            std::fs::write(dir.join("bleibt").join("wichtig"), "x").unwrap();
            std::fs::create_dir(&was).unwrap();
            std::fs::write(was.join("weg"), "x").unwrap();
            let real = led_to(&was);
            // there is no recycle bin on the network
            let done = delete(&was, real.clone(), &was.join("weg"), false);
            assert!(done.error.as_deref() == NO_BIN && done.whole && !done.gone, "{:?}", done.error);
            assert!(delete(&was, real.clone(), &was.join("weg"), true).gone);
            std::fs::remove_dir(&was).unwrap();
            link(&dir.join("war_ordner"), &dir.join("bleibt"));
            assert_eq!(delete(&was, real, &was.join("wichtig"), true).error.as_deref(), ELSEWHERE);
            assert!(dir.join("bleibt").join("wichtig").exists());
            std::fs::remove_dir(&was).unwrap();
        }
        let volumes =
            String::from_utf8_lossy(&std::process::Command::new("mountvol").output().unwrap().stdout).into_owned();
        let volumes = volumes.lines().map(str::trim).filter(|l| l.starts_with(r"\\?\Volume{"));
        for volume in volumes.map(Path::new).filter(|v| v.is_dir()) {
            let was = dir.join("war_laufwerk");
            std::fs::create_dir(&was).unwrap();
            let real = led_to(&was);
            std::fs::remove_dir(&was).unwrap();
            link(&was, volume);
            // nothing has this name, should it be tried after all
            let nothing = was.join("platzwart gibt es hier nicht");
            assert_eq!(delete(&was, real, &nothing, true).error.as_deref(), ELSEWHERE, "{volume:?}");
            // but read like this, it can be tried
            assert!(delete(&was, led_to(&was), &nothing, true).gone);
            std::fs::remove_dir(&was).unwrap();
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn removes_for_good_but_not_through_junctions() {
        let dir = folder("platzwart-clean-");
        let (keep, go) = (dir.join("bleibt"), dir.join("weg"));
        std::fs::create_dir_all(&keep).unwrap();
        std::fs::create_dir_all(go.join("tief")).unwrap();
        std::fs::write(keep.join("wichtig"), "x").unwrap();
        let locked = go.join("tief").join("schreibgeschützt");
        std::fs::write(&locked, "x").unwrap();
        let mut rights = locked.metadata().unwrap().permissions();
        rights.set_readonly(true);
        std::fs::set_permissions(&locked, rights).unwrap();
        link(&go.join("link"), &keep);
        let list = vec![going(&go), going(&dir.join("fehlt"))];
        let done = work(dir.clone(), led_to(&dir), list, true, || {}).rx.recv().unwrap();
        assert!(done[0].gone && done[0].error.is_none() && done[0].path == go && !go.exists());
        assert!(done[1].gone && done[1].error.is_some());
        assert!(keep.join("wichtig").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Three files with the same content, one of them in the folder o. Those in `chosen` are to go after `change`. Says
    /// which are left.
    fn copies_left(chosen: &[&str], searched: bool, change: impl Fn(&Path)) -> (String, Vec<Done>) {
        let dir = folder("platzwart-kopien-");
        std::fs::create_dir(dir.join("o")).unwrap();
        for name in ["o/a", "b", "c"] {
            std::fs::write(dir.join(name), "gleicher Inhalt").unwrap();
        }
        let tree = Arc::new(scan(&dir, false, &Default::default()).unwrap().tree);
        let mut known = Vec::new();
        if searched {
            known = rust_bausteine::space::dups::start(tree.clone(), 1, || {}).rx.recv().unwrap();
            assert_eq!(known[0].ids.len(), 3);
        }
        change(&dir);
        let list: Vec<u32> = (1..tree.len() as u32).filter(|&i| chosen.contains(&&*tree.name(i))).collect();
        let done = start(&tree, known.iter(), &list, true, || {}).rx.recv().unwrap();
        let left = ["o/a", "b", "c"].into_iter().filter(|name| dir.join(name).exists());
        let left = left.map(|name| name.trim_start_matches("o/")).collect();
        std::fs::remove_dir_all(&dir).unwrap();
        (left, done)
    }

    #[test]
    fn after_a_stop_nothing_more_goes() {
        let dir = folder("platzwart-abbruch-");
        let files = ["a", "b", "c"].map(|name| dir.join(name));
        for file in &files {
            std::fs::write(file, "x").unwrap();
        }
        let (told, first) = mpsc::channel();
        let (go_on, wait) = mpsc::channel::<()>();
        // stands still after the first one until it was told to stop
        let wake = move || {
            let _ = told.send(());
            let _ = wait.recv();
        };
        let job = work(dir.clone(), led_to(&dir), files.iter().map(|f| going(f)).collect(), true, wake);
        first.recv().unwrap();
        job.stop.store(true, Relaxed);
        drop(go_on);
        let done = job.rx.recv().unwrap();
        assert!(done.len() == 1 && done[0].gone && job.at.load(Relaxed) == 1);
        assert_eq!(files.each_ref().map(|f| f.exists()), [false, true, true]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Comparing all files of a large folder takes a while, and until it is over nothing of the folder has gone.
    #[test]
    fn a_stop_counts_while_copies_are_compared() {
        let dir = folder("platzwart-vergleich-");
        for name in ["zuerst", "weg", "bleibt"] {
            std::fs::write(dir.join(name), "x").unwrap();
        }
        let tree = scan(&dir, false, &Default::default()).unwrap().tree;
        let seen = |name: &str| Seen::new(&tree, (1..4).find(|&i| tree.name(i) == name).unwrap());
        let stay: Arc<[Seen]> = [seen("bleibt")].into();
        let mut large = going(&dir.join("weg"));
        large.copies = (0..10_000).map(|_| (seen("weg"), stay.clone())).collect();
        let (told, first) = mpsc::channel();
        let list = vec![going(&dir.join("zuerst")), large];
        let job = work(dir.clone(), led_to(&dir), list, true, move || _ = told.send(()));
        first.recv().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        job.stop.store(true, Relaxed);
        let done = job.rx.recv().unwrap();
        assert!(done.len() == 1 && done[0].gone && dir.join("weg").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_what_is_still_a_copy_goes() {
        let write = |name: &'static str| move |dir: &Path| std::fs::write(dir.join(name), "neu").unwrap();
        // changed, but as long as before
        let touch = |name: &'static str| {
            move |dir: &Path| {
                let file = std::fs::File::options().write(true).open(dir.join(name)).unwrap();
                file.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(9)).unwrap();
            }
        };
        let gone = |name: &'static str| move |dir: &Path| std::fs::remove_file(dir.join(name)).unwrap();
        // the file itself, the folder it lies in, and both at once
        for a in [&["a", "b"][..], &["o", "b"], &["o", "a", "b"]] {
            assert_eq!(copies_left(a, true, |_| ()).0, "c", "{a:?}");
            for (left, done) in [copies_left(a, true, write("o/a")), copies_left(a, true, touch("o/a"))] {
                assert_eq!(left, "ac", "{a:?}");
                for refused in done.iter().filter(|d| !d.path.ends_with("b")) {
                    assert!(refused.whole && !refused.gone);
                    assert!(refused.error.as_ref().unwrap().contains("hat sich geändert"));
                }
            }
            // the one that should stay
            assert_eq!(copies_left(a, true, write("c")).0, "abc", "{a:?}");
            assert_eq!(copies_left(a, true, gone("c")).0, "ab", "{a:?}");
            // none was meant to stay
            assert_eq!(copies_left(&[a, &["c"]].concat(), true, |_| ()).0, "", "{a:?}");
            // gone already is not changed
            assert_eq!(copies_left(a, true, gone("o/a")).0, "c", "{a:?}");
            // chosen by its name, not as a copy
            assert_eq!(copies_left(a, false, write("o/a")).0, "c", "{a:?}");
        }
        // one that stays is enough
        assert_eq!(copies_left(&["o"], true, write("c")).0, "bc");
    }

    #[cfg(windows)]
    #[test]
    fn what_another_program_uses_stays() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = folder("platzwart-benutzt-");
        let file = dir.join("offen");
        std::fs::write(&file, "x").unwrap();
        let open = std::fs::OpenOptions::new().read(true).share_mode(0).open(&file).unwrap();
        for for_good in [true, false] {
            // the file itself, and the folder it lies in
            for d in [&file, &dir].map(|path| delete(&dir, led_to(&dir), path, for_good)) {
                assert_eq!(d.error.as_deref(), Some("Ein anderes Programm benutzt es gerade."));
                assert!(!d.gone && !d.denied);
            }
        }
        drop(open);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn what_the_bin_says() {
        let say = |code: u32| reason(&kept(trash::Error::Os { code: code as i32, description: "raw".into() }));
        assert_eq!([0x8027_0021, 0x8007_0005].map(say), ["Der Zugriff ist gesperrt."; 2]);
        for code in [0x8027_0036, 0x8027_0037, 0x8027_0038, 0x8027_003A, 0x8007_007B] {
            assert_eq!(Some(&*say(code)), NO_BIN, "{code:x}");
        }
        assert_eq!([0x8027_0034, 0x8027_0039].map(say), ["raw"; 2]);
    }

    #[cfg(windows)]
    #[test]
    fn names_the_bin_does_not_take() {
        let dir = folder("platzwart-namen-");
        for name in ["ordner.", "ordner"] {
            std::fs::create_dir(long_path(&dir.join(name))).unwrap();
            std::fs::write(long_path(&dir.join(name).join("a.txt")), "a").unwrap();
        }
        for name in ["punkt.", "con", "leer "] {
            std::fs::write(long_path(&dir.join(name)), "x").unwrap();
        }
        for name in [r"ordner.\a.txt", "punkt.", "con", "leer "] {
            let done = delete(&dir, led_to(&dir), &dir.join(name), false);
            assert!(dir.join("ordner").join("a.txt").exists(), "Windows takes one folder for the other");
            assert!(done.error.as_deref() == NO_BIN && done.whole && !done.gone, "{name}: {:?}", done.error);
            assert!(delete(&dir, led_to(&dir), &dir.join(name), true).gone);
        }
        std::fs::remove_dir_all(long_path(&dir)).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn a_locked_folder_is_no_missing_bin() {
        let dir = folder("platzwart-gesperrt-");
        let deep = dir.join("zu").join("tief");
        std::fs::create_dir_all(&deep).unwrap();
        let rights = |args: &[&str]| {
            let done = std::process::Command::new("icacls").arg(dir.join("zu")).args(args).output().unwrap();
            assert!(done.status.success());
        };
        rights(&["/deny", "*S-1-1-0:(OI)(CI)F"]);
        let done = delete(&dir, led_to(&dir), &deep.join("fehlt"), false);
        // an administrator may get in all the same
        let open = led_to(&deep).is_some();
        rights(&["/remove:d", "*S-1-1-0"]);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(open || done.denied && done.error.as_deref() == Some("Der Zugriff ist gesperrt."), "{:?}", done.error);
    }

    #[test]
    fn the_bin_can_give_it_back() {
        let dir = folder("platzwart_papierkorb_");
        std::fs::write(dir.join("a.txt"), "a").unwrap();
        let done = delete(&dir, led_to(&dir), &dir, false);
        assert!(done.gone && !dir.exists(), "{:?}", done.error);
        assert_eq!(restore(std::slice::from_ref(&dir)), [Ok(())]);
        assert_eq!(std::fs::read(dir.join("a.txt")).unwrap(), b"a");
        // of several from the same place the last one, and never over something else
        let file = dir.join("a.txt");
        for text in ["b", "c"] {
            // the recycle bin counts in seconds
            std::thread::sleep(std::time::Duration::from_millis(1100));
            std::fs::write(&file, text).unwrap();
            assert!(delete(&dir, led_to(&dir), &file, false).gone);
        }
        let back = || restore(std::slice::from_ref(&file)).pop().unwrap();
        assert_eq!((back(), std::fs::read(&file).unwrap()), (Ok(()), b"c".to_vec()));
        assert!(back().unwrap_err().contains("etwas anderes") && std::fs::read(&file).unwrap() == b"c");
        std::fs::remove_file(&file).unwrap();
        assert_eq!((back(), std::fs::read(&file).unwrap()), (Ok(()), b"b".to_vec()));
        std::fs::remove_file(&file).unwrap();
        assert!(back().unwrap_err().contains("nicht mehr im Papierkorb"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
