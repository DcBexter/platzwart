//! Removing files and folders: into the recycle bin or for good, never what the system needs to run.

use crate::scan::long_path;
use crate::text::t;
#[cfg(windows)]
use crate::tree::HIDDEN;
use crate::tree::Tree;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, mpsc};

/// Why an entry must stay, or None when it may go.
pub fn protected(tree: &Tree, id: u32) -> Option<&'static str> {
    let path = tree.path_of(id);
    if id == tree.root && path.parent().is_none() {
        return Some(t("Ein ganzes Laufwerk lässt sich hier nicht löschen.", "A whole drive cannot be deleted here."));
    }
    stays(tree, id, &path)
}

#[cfg(windows)]
fn stays(tree: &Tree, id: u32, path: &Path) -> Option<&'static str> {
    let name = tree.name(id).to_lowercase();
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
    let needed = |p: &Path| needed_by_windows(p, |k| std::env::var_os(k).map(PathBuf::from));
    needed(path).then(|| {
        t(
            "Windows oder installierte Programme brauchen diesen Ordner.",
            "Windows or installed programs need this folder.",
        )
    })
}

#[cfg(not(windows))]
fn stays(_: &Tree, _: u32, path: &Path) -> Option<&'static str> {
    // deleting goes into everything that is mounted below
    if crate::sys::mounts().iter().any(|m| m.dir.starts_with(path)) {
        return Some(t("Darin ist ein Laufwerk eingehängt.", "A drive is mounted in it."));
    }
    needed_by_linux(path, std::env::var_os("HOME").map(PathBuf::from))
        .then(|| t("Linux oder installierte Programme brauchen das.", "Linux or installed programs need this."))
}

#[cfg(not(windows))]
fn needed_by_linux(path: &Path, home: Option<PathBuf>) -> bool {
    // these with all that is in them
    let whole = ["/bin", "/boot", "/dev", "/efi", "/etc", "/lib", "/lib32", "/lib64", "/proc", "/run", "/sbin", "/sys"];
    let whole = whole.iter().chain(&["/usr", "/var/lib/dpkg", "/var/lib/rpm", "/var/lib/pacman"]);
    if whole.into_iter().any(|w| path.starts_with(w))
        && !(path.starts_with("/usr/local") || path.starts_with("/run/media"))
    {
        return true;
    }
    // these themselves and everything above them, but not what is in them
    let own = ["/home", "/mnt", "/media", "/opt", "/root", "/run/media", "/srv", "/tmp", "/usr/local", "/var/cache"];
    let own = own.iter().chain(&["/var/lib/dpkg", "/var/log", "/var/tmp"]).map(PathBuf::from);
    let of_home = home.iter().flat_map(|h| [".config", ".local/share", ".local/bin"].map(|d| h.join(d)));
    own.chain(of_home).any(|p| p.starts_with(path))
}

/// `var` gives the folders of the system by the names of their environment variables.
#[cfg(windows)]
fn needed_by_windows(path: &Path, var: impl Fn(&str) -> Option<PathBuf>) -> bool {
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
    let own =
        ["SystemRoot", "ProgramFiles", "ProgramFiles(x86)", "ProgramData", "USERPROFILE", "APPDATA", "LOCALAPPDATA"];
    own.iter().filter_map(|k| var(k)).any(|p| low(&p).starts_with(&path))
}

pub struct Done {
    pub id: u32,
    pub path: PathBuf,
    pub error: Option<String>,
    /// nothing of it is left
    pub gone: bool,
}

pub struct Job {
    pub rx: mpsc::Receiver<Vec<Done>>,
    pub at: Arc<AtomicUsize>,
    /// what has not been begun stays
    pub stop: Arc<AtomicBool>,
    pub count: usize,
    pub for_good: bool,
}

/// Works through the list in a thread of its own.
pub fn start(list: Vec<(u32, PathBuf)>, for_good: bool, wake: impl Fn() + Send + 'static) -> Job {
    let (tx, rx) = mpsc::channel();
    let at = Arc::new(AtomicUsize::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let job = Job { rx, at: at.clone(), stop: stop.clone(), count: list.len(), for_good };
    std::thread::spawn(move || {
        let one = |(id, path): (u32, PathBuf)| {
            let r = if for_good { remove(&path) } else { trash::delete(&path).map_err(|e| e.to_string()) };
            at.fetch_add(1, Relaxed);
            wake();
            Done {
                id,
                gone: long_path(&path).symlink_metadata().is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound),
                path,
                error: r.err(),
            }
        };
        let done = list.into_iter().take_while(|_| !stop.load(Relaxed)).map(one).collect();
        let _ = tx.send(done);
        wake();
    });
    job
}

fn remove(path: &Path) -> Result<(), String> {
    let p = long_path(path);
    let kind = p.symlink_metadata().map_err(|e| e.to_string())?.file_type();
    // the standard library never follows a junction or link out of the folder
    let r = if kind.is_dir() {
        std::fs::remove_dir_all(&p)
    } else {
        std::fs::remove_file(&p).or_else(|e| if kind.is_symlink() { std::fs::remove_dir(&p) } else { Err(e) })
    };
    r.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(windows))]
    #[test]
    fn linux_stays() {
        let needed = |p: &str| needed_by_linux(Path::new(p), Some("/home/ich".into()));
        for p in [
            "/",
            "/usr",
            "/usr/bin/env",
            "/etc/fstab",
            "/home",
            "/home/ich",
            "/home/ich/.config",
            "/var",
            "/var/lib",
            "/usr/local",
        ] {
            assert!(needed(p), "{p}");
        }
        for p in [
            "/home/ich/Downloads",
            "/home/ich/.cache",
            "/home/ich/.config/x",
            "/opt/spiel",
            "/var/log/alt.gz",
            "/usr/local/x",
            "/usrx",
        ] {
            assert!(!needed(p), "{p}");
        }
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
            assert!(needed_by_windows(Path::new(p), var), "{p}");
        }
        for p in [
            r"C:\Windows\Temp\x",
            r"C:\Windows.old",
            r"C:\Users\ich\Downloads",
            r"C:\Program Files\Spiel",
            r"D:\Windows",
        ] {
            assert!(!needed_by_windows(Path::new(p), var), "{p}");
        }
    }

    #[test]
    fn removes_for_good_but_not_through_junctions() {
        let dir = std::env::temp_dir().join(format!("platzwart-clean-{}", std::process::id()));
        let (keep, go) = (dir.join("bleibt"), dir.join("weg"));
        std::fs::create_dir_all(&keep).unwrap();
        std::fs::create_dir_all(go.join("tief")).unwrap();
        std::fs::write(keep.join("wichtig"), "x").unwrap();
        let locked = go.join("tief").join("schreibgeschützt");
        std::fs::write(&locked, "x").unwrap();
        let mut rights = locked.metadata().unwrap().permissions();
        rights.set_readonly(true);
        std::fs::set_permissions(&locked, rights).unwrap();
        #[cfg(windows)]
        {
            let made = std::process::Command::new("cmd")
                .args(["/c", "mklink", "/J"])
                .arg(go.join("link"))
                .arg(&keep)
                .output()
                .unwrap();
            assert!(made.status.success());
        }
        #[cfg(not(windows))]
        std::os::unix::fs::symlink(&keep, go.join("link")).unwrap();
        let done = start(vec![(7, go.clone()), (8, dir.join("fehlt"))], true, || {}).rx.recv().unwrap();
        assert!(done[0].gone && done[0].error.is_none() && done[0].id == 7 && !go.exists());
        assert!(done[1].gone && done[1].error.is_some());
        assert!(keep.join("wichtig").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_bin_can_give_it_back() {
        let name = format!("platzwart_papierkorb_{}", std::process::id());
        let dir = std::env::temp_dir().join(&name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "a").unwrap();
        let done = start(vec![(1, dir.clone())], false, || {}).rx.recv().unwrap();
        assert!(done[0].gone && !dir.exists(), "{:?}", done[0].error);
        let mine: Vec<_> = trash::os_limited::list().unwrap().into_iter().filter(|i| i.name == *name).collect();
        assert_eq!(mine.len(), 1);
        trash::os_limited::restore_all(mine).unwrap();
        assert!(dir.join("a.txt").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
