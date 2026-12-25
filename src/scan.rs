//! Reads a drive or folder. Folder by folder (`walk`), only whole NTFS drives with NVMe or a moving head come from their file table (`mft`).

use crate::sys;
pub use crate::sys::is_drive;
use crate::tree::Tree;
pub use crate::walk::long_path;
#[cfg(windows)]
use std::sync::atomic::Ordering::Relaxed;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq)]
pub struct Drive {
    /// `C:\`, or the folder where it is mounted
    pub path: String,
    pub label: String,
    /// the file system
    pub system: String,
    pub total: u64,
    pub free: u64,
    /// in or at this computer, not on the network
    pub local: bool,
}

impl Drive {
    /// Whether administrator rights help: they open folders that are locked otherwise, and the file table.
    pub fn wants_admin(&self) -> bool {
        cfg!(windows) && self.local && self.system == "NTFS"
    }
}

/// Seen by the window while the scan runs.
#[derive(Default)]
pub struct Progress {
    pub files: AtomicU32,
    pub dirs: AtomicU32,
    pub bytes: AtomicU64,
    /// 0..=1000, only known when reading the file table
    pub done: AtomicU32,
    pub stop: AtomicBool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Way {
    #[cfg_attr(not(windows), allow(dead_code))]
    Table,
    Folders,
}

/// What a scan ends with, and how long it took.
pub type Read = (Result<(Tree, Way), String>, Duration);

/// A scan in a thread of its own.
pub struct Job {
    pub path: String,
    pub p: Arc<Progress>,
    pub since: Instant,
    pub rx: mpsc::Receiver<Read>,
    /// only this folder of the tree is read again
    pub into: Option<u32>,
}

pub fn start(path: String, into: Option<u32>, wake: impl Fn() + Send + 'static) -> Job {
    let (p, since) = (Arc::new(Progress::default()), Instant::now());
    let (tx, rx) = mpsc::channel();
    let job = Job { path: path.clone(), p: p.clone(), since, rx, into };
    std::thread::spawn(move || {
        // here and not before: a network drive that is gone answers only after a long time
        let path = if into.is_none() { sys::tidy(&path) } else { path };
        let r = scan(&path, into.is_none() && sys::is_admin(), &p);
        let _ = tx.send((r, since.elapsed()));
        wake();
    });
    job
}

/// Lists the drives in a thread of its own: at once those at this computer, then again with each on the network that
/// answers. Of those `known` before none vanishes while its answer can still come.
pub fn drives(known: &[Drive], wake: impl Fn() + Send + 'static) -> mpsc::Receiver<Vec<Drive>> {
    let (tx, rx) = mpsc::channel();
    let known = known.to_vec();
    std::thread::spawn(move || {
        add_far(sys::near_drives(), sys::far_drives(), &known, Duration::from_secs(10), |all| {
            let _ = tx.send(all);
            wake();
        });
    });
    rx
}

/// `far` gives for each drive on the network its path and the question about it. They come last, always in this order.
fn add_far<F: FnOnce() -> Option<Drive> + Send + 'static>(
    near: Vec<Drive>,
    far: Vec<(String, F)>,
    known: &[Drive],
    limit: Duration,
    show: impl Fn(Vec<Drive>),
) {
    let (paths, questions): (Vec<String>, Vec<F>) = far.into_iter().unzip();
    let mut there: Vec<Option<Drive>> = vec![None; paths.len()];
    let list = |there: &[Option<Drive>], known: &[Drive]| {
        let far = there.iter().zip(&paths);
        let far = far.filter_map(|(d, path)| d.as_ref().or_else(|| known.iter().find(|k| k.path == *path)));
        near.iter().chain(far).cloned().collect()
    };
    show(list(&there, known));
    for (at, d) in answers(questions, limit) {
        there[at] = Some(d);
        show(list(&there, known));
    }
    show(list(&there, &[]));
}

/// Asks everything at once and gives the answers as they come, each with its place. A server that is gone holds a question
/// forever, but only its thread.
pub fn answers<T: Send + 'static>(
    questions: Vec<impl FnOnce() -> Option<T> + Send + 'static>,
    limit: Duration,
) -> impl Iterator<Item = (usize, T)> {
    let (tx, rx) = mpsc::channel();
    for (at, ask) in questions.into_iter().enumerate() {
        let tx = tx.clone();
        std::thread::spawn(move || ask().map(|answer| tx.send((at, answer))));
    }
    let end = Instant::now() + limit;
    std::iter::from_fn(move || rx.recv_timeout(end.saturating_duration_since(Instant::now())).ok())
}

/// Whether the file table is the better way. Measured with administrator rights on a quiet computer, in seconds
/// (`table_or_folders` in `mft`):
///
/// | drive               | files, folders     | table      | folders, first time | folders, again |
/// |---------------------|--------------------|------------|---------------------|----------------|
/// | SATA, table 1.6 GB  | 620,000, 44,000    | 2.8 to 3.7 | 0.9                 | 0.2            |
/// | SATA, table 20 GB   | 3.2 million, 0.5 m | 17 to 20   | 7                   | 5              |
/// | NVMe, table 3.9 GB  | 2.2 million, 0.7 m | 2.6 to 5.6 | 7                   | 5 to 6.5       |
///
/// NVMe reads the long table fast enough, SATA does not. SSDs on USB count as SATA.
///
/// The first time was measured only once on a quiet computer, with the memory of Windows emptied before; earlier runs
/// took 2.2 and 17 seconds on the SATA drives. How full the table is does not decide it: that of the first drive has
/// hardly any gaps where it is read. Both ways find the same, up to 0.1 % of the space.
// ponytail: not measured with a moving head, but there one long read should beat jumping from folder to folder
#[cfg(windows)]
fn by_table(admin: bool, drive: bool, nvme: bool, spins: bool) -> bool {
    admin && drive && (nvme || spins)
}

/// `admin`: whether the program has administrator rights and the whole of `path` is wanted.
pub fn scan(path: &str, admin: bool, p: &Progress) -> Result<(Tree, Way), String> {
    #[cfg(windows)]
    crate::walk::unlock();
    // before reading: a folder exchanged meanwhile must not look as if it had always led there
    let real = std::fs::canonicalize(path).ok();
    let (mut tree, way) = read(path, admin, p)?;
    tree.real = real;
    Ok((tree, way))
}

fn read(path: &str, admin: bool, p: &Progress) -> Result<(Tree, Way), String> {
    #[cfg(windows)]
    if by_table(admin, is_drive(path), crate::walk::nvme(path), crate::walk::spinning(path)) {
        match crate::mft::scan(path.as_bytes()[0] as char, p) {
            Ok(t) if believable(t.node(t.root).alloc, sys::space(path)) => return Ok((t, Way::Table)),
            // found too much or too little: then something was read wrongly
            Ok(_) => eprintln!("file table: does not match the used space"),
            Err(e) if p.stop.load(Relaxed) => return Err(e),
            // whatever the table does not give, the folders do
            Err(e) => eprintln!("file table: {e}"),
        }
    }
    #[cfg(not(windows))]
    let _ = admin;
    crate::walk::folders(path, p).map(|t| (t, Way::Folders))
}

/// Whether what was found fits what Windows says is used. A tenth and 2 GB are left for what no file names.
#[cfg(windows)]
fn believable(found: u64, space: Option<(u64, u64)>) -> bool {
    space.is_none_or(|(total, free)| {
        let used = total.saturating_sub(free);
        found.abs_diff(used) <= used / 10 + (2 << 30)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::{HIDDEN, JUNCTION};
    use rayon::iter::ParallelIterator;

    #[cfg(windows)]
    #[test]
    fn only_believable_sums() {
        const T: u64 = 1 << 40;
        assert!(believable(T / 2, Some((T, T / 2))) && believable(1, None) && believable(0, Some((1 << 30, 1 << 29))));
        assert!(!believable(T / 4, Some((T, T / 2))) && !believable(T, Some((T, T / 2))));
    }

    #[cfg(windows)]
    #[test]
    fn the_kind_of_drive_decides() {
        assert!(by_table(true, true, true, false), "NVMe");
        assert!(by_table(true, true, false, true), "moving head");
        assert!(!by_table(true, true, false, false), "SATA SSD");
        assert!(!by_table(false, true, true, false) && !by_table(true, false, true, false));
    }

    #[test]
    fn drives_on_the_network_come_one_by_one() {
        let drive = |path: &str, free| Drive {
            path: path.into(),
            label: String::new(),
            system: String::new(),
            total: 9,
            free,
            local: path == "C",
        };
        let list = |all: Vec<Drive>| {
            let all: Vec<String> = all.iter().map(|d| format!("{}{}", d.path, d.free)).collect();
            all.join(" ")
        };
        let look = |known: &[Drive]| {
            // each list that is shown lets the next one answer: first Z, then Y, and X has nothing to say
            let (go, turns): (Vec<_>, Vec<_>) = (0..3).map(|_| mpsc::channel()).unzip();
            let far = ["X", "Y", "Z"].into_iter().zip(turns.into_iter().rev()).map(|(path, turn)| {
                let answer = drive(path, 2);
                (path.to_string(), move || turn.recv().ok().filter(|_| answer.path != "X").map(|()| answer))
            });
            let shown = std::cell::RefCell::new(Vec::new());
            add_far(vec![drive("C", 2)], far.collect(), known, Duration::from_secs(60), |all| {
                if let Some(next) = go.get(shown.borrow().len()) {
                    next.send(()).unwrap();
                }
                shown.borrow_mut().push(list(all));
            });
            shown.into_inner()
        };
        assert_eq!(look(&[]), ["C2", "C2 Z2", "C2 Y2 Z2", "C2 Y2 Z2"]);
        // this computer is up to date at once, the others stay until they have answered or the time is over
        let known = [drive("C", 1), drive("X", 1), drive("Y", 1), drive("Z", 1), drive("W", 1)];
        assert_eq!(look(&known), ["C2 X1 Y1 Z1", "C2 X1 Y1 Z2", "C2 X1 Y2 Z2", "C2 Y2 Z2"]);
        // one that does not answer at all is given up after the time
        let silent = || {
            std::thread::sleep(Duration::from_secs(600));
            None
        };
        let shown = std::cell::RefCell::new(Vec::new());
        add_far(vec![drive("C", 2)], vec![("X".into(), silent)], &known, Duration::from_millis(50), |all| {
            shown.borrow_mut().push(list(all));
        });
        assert_eq!(shown.into_inner(), ["C2 X1", "C2"]);
    }

    /// What marks a folder must not get lost when it alone is read again.
    #[test]
    fn reading_again_keeps_the_marks() {
        let dir = std::env::temp_dir().join(format!("platzwart-marken-{}", std::process::id()));
        let (hidden, link) = (dir.join(".versteckt"), dir.join("zeiger"));
        std::fs::create_dir_all(&hidden).unwrap();
        std::fs::create_dir_all(dir.join("ziel")).unwrap();
        std::fs::write(dir.join("ziel").join("x"), vec![1; 10_000]).unwrap();
        crate::clean::tests::link(&link, &dir.join("ziel"));
        #[cfg(windows)]
        assert!(std::process::Command::new("attrib").arg("+h").arg(&hidden).status().unwrap().success());
        let read = |path: &std::path::Path| scan(path.to_str().unwrap(), false, &Progress::default()).unwrap().0;
        // a symbolic link is a file as long as the path in it, a junction is a folder without a length
        let own = if cfg!(windows) { (0, 0) } else { (link.symlink_metadata().unwrap().len(), 1) };
        let whole = (10_000 + own.0, 1 + own.1);
        let mut t = read(&dir);
        assert_eq!((t.node(t.root).size, t.node(t.root).files), whole);
        for (path, mark) in [(hidden, HIDDEN), (link, JUNCTION)] {
            let id = t.kids(t.root).iter().copied().find(|&k| t.path_of(k) == path).unwrap();
            t.replace(id, read(&path)).unwrap();
            assert!(t.node(id).is(mark), "{path:?}");
            assert_eq!((t.node(t.root).size, t.node(t.root).files), whole, "{path:?}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn lock(folder: &std::path::Path, on: bool) {
        #[cfg(windows)]
        {
            let args = if on { ["/deny", "*S-1-1-0:F"] } else { ["/remove:d", "*S-1-1-0"] };
            assert!(std::process::Command::new("icacls").arg(folder).args(args).output().unwrap().status.success());
        }
        #[cfg(not(windows))]
        {
            let rights = std::os::unix::fs::PermissionsExt::from_mode(if on { 0 } else { 0o755 });
            std::fs::set_permissions(folder, rights).unwrap();
        }
    }

    /// The folders get new numbers after the walk, and the mark must go along.
    #[test]
    fn the_folder_that_is_locked_has_the_mark() {
        // nothing is locked for an administrator
        if sys::is_admin() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("platzwart-zu-{}", std::process::id()));
        for i in 0..40 {
            std::fs::create_dir_all(dir.join(format!("{i}")).join("innen").join("tief")).unwrap();
        }
        let locked = dir.join("20").join("innen");
        lock(&locked, true);
        let read = || {
            let t = scan(dir.to_str().unwrap(), false, &Progress::default()).unwrap().0;
            let marked = (0..t.nodes.len() as u32).filter(|&i| t.node(i).is(crate::tree::DENIED));
            marked.map(|i| t.path_of(i)).collect::<Vec<_>>()
        };
        let found: Vec<_> = (0..10).map(|_| read()).collect();
        lock(&locked, false);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(found.iter().all(|marked| *marked == [locked.clone()]), "{found:?}");
    }

    /// Whichever thread is faster: files alike keep their order, and the same name of a file is the one that counts.
    #[test]
    fn finds_the_same_each_time() {
        let dir = std::env::temp_dir().join(format!("platzwart-gleich-{}", std::process::id()));
        for d in 0..40 {
            let sub = dir.join(format!("{}", d % 7)).join(format!("{d}"));
            std::fs::create_dir_all(&sub).unwrap();
            std::fs::write(sub.join("x"), [1; 5000]).unwrap();
            if d > 0 {
                std::fs::hard_link(dir.join("0").join("0").join("x"), sub.join("y")).unwrap();
            }
        }
        std::fs::hard_link(dir.join("0").join("0").join("x"), dir.join("oben")).unwrap();
        let read = || {
            let t = scan(dir.to_str().unwrap(), false, &Progress::default()).unwrap().0;
            let mut all = vec![t.root];
            let mut at = 0;
            while let Some(&i) = all.get(at) {
                all.extend(t.kids(i));
                at += 1;
            }
            all.sort();
            all.into_iter().map(|i| (t.path_of(i), t.node(i).alloc, t.node(i).flags)).collect::<Vec<_>>()
        };
        let first = read();
        let counted = |name: &str| first.iter().any(|(path, alloc, _)| *path == dir.join(name) && *alloc > 0);
        assert!(counted("oben") && counted("0"));
        for _ in 0..20 {
            assert_eq!(read(), first);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn finds_what_the_standard_library_finds() {
        let dir = std::env::temp_dir().join(format!("platzwart-scan-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("viele")).unwrap();
        // more than one buffer holds
        for i in 0..2000 {
            std::fs::write(dir.join("viele").join(format!("{i:0>60}.txt")), "").unwrap();
        }
        std::fs::create_dir_all(dir.join("ä").join("tief")).unwrap();
        std::fs::write(dir.join("ä").join("tief").join("groß.BIN"), vec![1; 10_000]).unwrap();
        std::fs::write(dir.join("klein"), "hallo").unwrap();
        let path = dir.to_str().unwrap();
        let p = Progress::default();
        let (t, way) = scan(path, false, &p).unwrap();
        let root = t.node(t.root);
        assert_eq!((way, root.files, root.dirs, root.size), (Way::Folders, 2002, 3, 10_005));
        assert_eq!(root.alloc % 4096, 0);
        assert_eq!((p.files.into_inner(), p.dirs.into_inner()), (2002, 3));
        let big = t.files().find_any(|&f| t.name(f) == "groß.BIN").unwrap();
        assert_eq!(std::fs::metadata(t.path_of(big)).unwrap().len(), 10_000);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(scan(path, false, &Progress::default()).is_err());
    }
}
