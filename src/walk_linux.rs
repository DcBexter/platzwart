//! Reads folder by folder under Linux, with as many threads as the processor has.

use crate::scan::Progress;
use crate::sys::{Mount, mounts};
use crate::text::reason;
use crate::tree::{self, DENIED, DIR, HIDDEN, JUNCTION, Node, Part, Tree};
use std::collections::HashSet;
use std::fs::{DirEntry, Metadata};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

/// Linux has no limit that must be got around, as Windows does.
pub fn long_path(path: &Path) -> PathBuf {
    path.into()
}

/// Whether the drive has a head that must move: there, much parallel reading only makes it slower.
fn spins(dev: u64) -> bool {
    let at = format!("/sys/dev/block/{}:{}", libc::major(dev), libc::minor(dev));
    // a partition has no queue of its own, but the drive above it
    ["queue", "../queue"].iter().any(|q| std::fs::read(format!("{at}/{q}/rotational")).is_ok_and(|b| b == b"1\n"))
}

/// The same for the drive a path lies on.
pub fn spinning(path: &str) -> bool {
    Path::new(path).metadata().is_ok_and(|m| spins(m.dev()))
}

/// Folders on another file system that belong to this drive all the same: the subvolumes of btrfs, each of which is
/// mounted by itself. Snapshots do not, they show the same files again.
fn same_drive(all: Vec<Mount>, root: &Path) -> HashSet<PathBuf> {
    let deepest = all.iter().filter(|m| root.starts_with(&m.dir)).max_by_key(|m| m.dir.as_os_str().len());
    let Some(source) = deepest.filter(|m| m.system == "btrfs").map(|m| m.source.clone()) else {
        return HashSet::new();
    };
    all.into_iter().filter(|m| m.source == source && !m.dir.ends_with(".snapshots")).map(|m| m.dir).collect()
}

/// What one thread has collected.
#[derive(Default)]
struct Local {
    part: Part,
    /// (place in the whole, place in `part`)
    blocks: Vec<tree::Block>,
    denied: Vec<u32>,
    /// files with several names: (drive, number), place in the whole
    links: Vec<((u64, u64), u32)>,
}

struct Walk<'a> {
    p: &'a Progress,
    next: AtomicU32,
    locals: Vec<Mutex<Local>>,
    /// every folder on which something is mounted
    mounts: HashSet<PathBuf>,
    same: HashSet<PathBuf>,
}

pub fn folders(path: &str, p: &Progress) -> Result<Tree, String> {
    let root = PathBuf::from(path);
    let dev = root.metadata().map_err(|e| reason(&e))?.dev();
    std::fs::read_dir(&root).map_err(|e| reason(&e))?;
    let cpus = std::thread::available_parallelism().map_or(8, |n| n.get());
    let threads = if spinning(path) { 4 } else { cpus.clamp(4, 64) };
    let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().map_err(|e| e.to_string())?;
    let all = mounts().unwrap_or_default();
    let w = Walk {
        p,
        next: AtomicU32::new(1),
        locals: (0..threads).map(|_| Default::default()).collect(),
        mounts: all.iter().map(|m| m.dir.clone()).collect(),
        same: same_drive(all, &root),
    };
    pool.scope(|s| s.spawn(|s| w.list(s, root, 0, dev)));
    drop(pool);
    if p.stop.load(Relaxed) {
        return Err("stopped".into());
    }
    let (mut parts, mut denied, mut links) = (Vec::new(), Vec::new(), Vec::new());
    for l in w.locals {
        let l = l.into_inner().unwrap_or_else(|e| e.into_inner());
        denied.extend(l.denied);
        links.extend(l.links);
        parts.push((l.blocks, l.part));
    }
    let total = w.next.into_inner() as usize;
    let place = tree::by_folder(total, &mut parts);
    let mut all = tree::gather(total, &mut parts)?;
    all.nodes[0].flags = DIR;
    if Path::new(path).file_name().is_some_and(|name| name.as_bytes().starts_with(b".")) {
        all.nodes[0].flags |= HIDDEN;
    }
    for d in denied {
        all.nodes[place[d as usize] as usize].flags |= DENIED;
    }
    links.iter_mut().for_each(|l| l.1 = place[l.1 as usize]);
    tree::count_once(&mut all.nodes, links);
    Ok(Tree::build(all, 0, path.into()))
}

impl<'a> Walk<'a> {
    /// `dev` is the file system of the folder: what is mounted in it belongs to another drive.
    fn list<'s>(&'s self, s: &rayon::Scope<'s>, dir: PathBuf, id: u32, dev: u64) {
        if self.p.stop.load(Relaxed) {
            return;
        }
        let read = std::fs::read_dir(&dir);
        let me = rayon::current_thread_index().unwrap_or(0);
        let mut l = self.locals[me].lock().unwrap_or_else(|e| e.into_inner());
        let start = l.part.nodes.len();
        let (mut below, mut links) = (Vec::new(), Vec::new());
        let (mut bytes, mut whole) = (0, read.is_ok());
        if let Ok(entries) = read {
            for e in entries {
                // broken off in the middle: what was found counts, but it is not all
                let Ok(e) = e else {
                    whole = false;
                    break;
                };
                let m = match e.metadata() {
                    Ok(m) => m,
                    Err(e) => {
                        // what vanishes while it is being read is left out
                        whole &= e.kind() == std::io::ErrorKind::NotFound;
                        continue;
                    }
                };
                let n = self.node(&e, &m, id, dev);
                let at = (l.part.nodes.len() - start) as u32;
                if n.is_dir() && !n.is(JUNCTION) {
                    below.push((at, e.path(), m.dev()));
                } else if !n.is_dir() && m.nlink() > 1 {
                    links.push(((m.dev(), m.ino()), at));
                }
                bytes += n.alloc;
                l.part.add(e.file_name().as_bytes(), n);
            }
        }
        l.denied.extend((!whole).then_some(id));
        let count = l.part.nodes.len() - start;
        if count == 0 {
            return;
        }
        let first = self.next.fetch_add(count as u32, Relaxed);
        l.blocks.push((first as usize, start..start + count));
        l.links.extend(links.into_iter().map(|(file, at)| (file, first + at)));
        drop(l);
        let dirs = below.len() as u32;
        self.p.files.fetch_add(count as u32 - dirs, Relaxed);
        self.p.dirs.fetch_add(dirs, Relaxed);
        self.p.bytes.fetch_add(bytes, Relaxed);
        for (at, path, dev) in below {
            s.spawn(move |s| self.list(s, path, first + at, dev));
        }
    }

    fn node(&self, e: &DirEntry, m: &Metadata, parent: u32, dev: u64) -> Node {
        let mut n = Node { parent, mtime: m.mtime().clamp(0, u32::MAX as i64) as u32, ..Default::default() };
        if e.file_name().as_bytes().starts_with(b".") {
            n.flags |= HIDDEN;
        }
        if m.is_dir() {
            // room of the folder's own index is not counted, as under Windows
            n.flags |= DIR;
            // the same file system can be mounted a second time: then only the list of mounts tells
            if (m.dev() != dev || self.mounts.contains(&e.path())) && !self.same.contains(&e.path()) {
                n.flags |= JUNCTION;
            }
            return n;
        }
        if m.is_symlink() {
            n.flags |= JUNCTION;
        }
        (n.size, n.alloc) = (m.len(), m.blocks() * 512);
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::LINK;
    use rayon::iter::ParallelIterator;

    #[test]
    fn links_count_once_and_are_not_followed() {
        let dir = std::env::temp_dir().join(format!("platzwart-links-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("a")).unwrap();
        std::fs::write(dir.join("a/eins"), vec![1; 100_000]).unwrap();
        std::fs::hard_link(dir.join("a/eins"), dir.join("zwei")).unwrap();
        std::os::unix::fs::symlink(dir.join("a"), dir.join("zeiger")).unwrap();
        // a name that is no text
        let odd = dir.join(std::ffi::OsStr::from_bytes(b"\xff\xfe.bin"));
        std::fs::write(&odd, "x").unwrap();
        let t = folders(dir.to_str().unwrap(), &Default::default()).unwrap();
        let root = t.node(t.root);
        assert_eq!((root.files, root.dirs), (4, 1));
        assert!((100_000..200_000).contains(&root.alloc), "{}", root.alloc);
        assert_eq!(t.files().filter(|&i| t.node(i).is(LINK)).count(), 1);
        assert_eq!(t.files().filter(|&i| t.path_of(i) == odd).count(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Its list can be read, but not what lies in it.
    #[test]
    fn a_folder_that_tells_only_names_has_the_mark() {
        if crate::sys::is_admin() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("platzwart-namen-{}", std::process::id()));
        let half = dir.join("halb");
        std::fs::create_dir_all(&half).unwrap();
        std::fs::write(half.join("x"), "x").unwrap();
        let rights = |mode| {
            std::fs::set_permissions(&half, std::os::unix::fs::PermissionsExt::from_mode(mode)).unwrap();
        };
        rights(0o400);
        let t = folders(dir.to_str().unwrap(), &Default::default());
        rights(0o700);
        std::fs::remove_dir_all(&dir).unwrap();
        let t = t.unwrap();
        assert!(t.node(t.kids(0)[0]).is(DENIED) && !t.node(0).is(DENIED));
    }

    #[test]
    fn subvolumes_belong_to_the_drive() {
        let m = |dir: &str, source: &str, system: &str| Mount {
            dir: dir.into(),
            source: source.into(),
            system: system.into(),
        };
        let all = || {
            vec![
                m("/", "/dev/sda2", "btrfs"),
                m("/home", "/dev/sda2", "btrfs"),
                m("/.snapshots", "/dev/sda2", "btrfs"),
                m("/daten", "/dev/sdb1", "ext4"),
            ]
        };
        assert_eq!(same_drive(all(), Path::new("/")), ["/", "/home"].map(PathBuf::from).into());
        assert!(same_drive(all(), Path::new("/daten/x")).is_empty());
    }
}
