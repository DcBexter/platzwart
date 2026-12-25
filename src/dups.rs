//! Finds files with the same content: first by size, then by their beginning, at last by all of it.

use crate::scan::long_path;
use crate::tree::{GONE, JUNCTION, LINK, Tree};
use crate::walk::spinning;
use rayon::prelude::*;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, mpsc};

const HEAD: u64 = 64 << 10;

thread_local! {
    // a new one for each file took a fifth of the whole search when the files are small
    static BUF: RefCell<Vec<u8>> = RefCell::new(vec![0; HEAD as usize]);
}

#[derive(Default)]
pub struct Progress {
    pub read: AtomicU64,
    pub total: AtomicU64,
    pub stop: AtomicBool,
}

/// Files that are all the same.
#[derive(Clone, Debug)]
pub struct Group {
    pub size: u64,
    pub ids: Vec<u32>,
}

impl Group {
    /// What deleting all but one would bring.
    pub fn spare(&self) -> u64 {
        self.size * (self.ids.len() as u64).saturating_sub(1)
    }

    /// The files that can go when the newest one stays.
    pub fn all_but_newest(&self, tree: &Tree) -> impl Iterator<Item = u32> + '_ {
        let keep = self.ids.iter().copied().max_by_key(|&i| (tree.node(i).mtime, std::cmp::Reverse(i)));
        self.ids.iter().copied().filter(move |&i| Some(i) != keep)
    }
}

/// Of how many groups no file would be left. Files also go with a folder they lie in.
pub fn lost(tree: &Tree, groups: &[Group], going: &[u32]) -> usize {
    let going: HashSet<u32> = going.iter().copied().collect();
    let goes = |&i: &u32| tree.up(i).any(|a| going.contains(&a));
    groups.iter().filter(|g| g.ids.iter().all(goes)).count()
}

/// Takes out what was deleted. A file that is left alone is no duplicate any more; gives back all of these.
pub fn without_gone(tree: &Tree, groups: &mut Vec<Group>) -> Vec<u32> {
    let alone = groups.extract_if(.., |g| {
        g.ids.retain(|&i| !tree.node(i).is(GONE));
        g.ids.len() < 2
    });
    alone.flat_map(|g| g.ids).collect()
}

pub struct Job {
    pub p: Arc<Progress>,
    pub rx: mpsc::Receiver<Vec<Group>>,
}

type File = (u32, PathBuf);

/// Threads of its own: the window sorts and draws with those all share, and would stand still until the search is over.
pub fn start(tree: Arc<Tree>, at_least: u64, wake: impl Fn() + Send + 'static) -> Job {
    let p = Arc::new(Progress::default());
    let (tx, rx) = mpsc::channel();
    let job = Job { p: p.clone(), rx };
    std::thread::spawn(move || {
        // a drive with a moving head reads one file after the other
        let threads = if spinning(&tree.path) { 1 } else { 0 };
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build();
        let work = || {
            let todo = same_size(&tree, at_least);
            // deleting in the meantime would have to copy the tree
            drop(tree);
            find(todo, &p)
        };
        let _ = tx.send(pool.map_or_else(|_| Vec::new(), |pool| pool.install(work)));
        wake();
    });
    job
}

fn same_size(tree: &Tree, at_least: u64) -> Vec<(u64, Vec<File>)> {
    // further names of the same file take up nothing, a link is not the file it leads to, and files of which nothing lies here would have to be downloaded
    let mut list: Vec<u32> = tree
        .files()
        .filter(|&i| {
            let n = tree.node(i);
            n.size >= at_least.max(1) && !n.is(LINK | JUNCTION) && (n.alloc > 0 || n.size < 4096)
        })
        .collect();
    list.par_sort_unstable_by_key(|&i| (tree.node(i).size, i));
    let same = list.chunk_by(|&a, &b| tree.node(a).size == tree.node(b).size).filter(|g| g.len() > 1);
    same.map(|g| (tree.node(g[0]).size, g.iter().map(|&i| (i, tree.path_of(i))).collect())).collect()
}

fn find(todo: Vec<(u64, Vec<File>)>, p: &Progress) -> Vec<Group> {
    let sum = |v: &[(u64, Vec<File>)], most: u64| v.iter().map(|(s, f)| s.min(&most) * f.len() as u64).sum::<u64>();
    p.total.store(sum(&todo, HEAD), Relaxed);
    let mut close = split(todo, HEAD, p);
    let (done, open): (Vec<_>, Vec<_>) = close.drain(..).partition(|g| g.0 <= HEAD);
    p.total.fetch_add(sum(&open, u64::MAX), Relaxed);
    let all = done.into_iter().chain(split(open, u64::MAX, p));
    let mut all: Vec<Group> = all.map(|(size, f)| Group { size, ids: f.into_iter().map(|f| f.0).collect() }).collect();
    all.sort_by_key(|g| (std::cmp::Reverse(g.spare()), g.ids[0]));
    all
}

/// Divides each group by the first `most` bytes of its files. Files that cannot be read drop out.
fn split(todo: Vec<(u64, Vec<File>)>, most: u64, p: &Progress) -> Vec<(u64, Vec<File>)> {
    todo.into_par_iter()
        .flat_map_iter(|(size, files)| {
            let sums: Vec<_> = files.par_iter().map(|f| sum_of(&f.1, most, p)).collect();
            let mut by: HashMap<[u8; 32], Vec<File>> = HashMap::new();
            for (f, s) in files.into_iter().zip(sums) {
                if let Some((s, len)) = s
                    && len == size.min(most)
                {
                    by.entry(s).or_default().push(f);
                }
            }
            by.into_values().filter(|v| v.len() > 1).map(move |v| (size, v))
        })
        .collect()
}

fn sum_of(path: &std::path::Path, most: u64, p: &Progress) -> Option<([u8; 32], u64)> {
    if p.stop.load(Relaxed) {
        return None;
    }
    let mut f = std::fs::File::open(long_path(path)).ok()?.take(most);
    let mut h = blake3::Hasher::new();
    let mut len = 0;
    BUF.with_borrow_mut(|buf| {
        loop {
            let n = f.read(buf).ok()?;
            if n == 0 {
                return Some((*h.finalize().as_bytes(), len));
            }
            if p.stop.load(Relaxed) {
                return None;
            }
            h.update(&buf[..n]);
            len += n as u64;
            p.read.fetch_add(n as u64, Relaxed);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_same_content_counts() {
        let dir = std::env::temp_dir().join(format!("platzwart-dups-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("b")).unwrap();
        let big = vec![7u8; 200_000];
        let mut other = big.clone();
        other[199_999] = 8;
        for (name, data) in [("eins", &big), ("b/zwei", &big), ("anders", &other), ("b/drei", &big)] {
            std::fs::write(dir.join(name), data).unwrap();
        }
        std::fs::write(dir.join("k1"), "gleich").unwrap();
        std::fs::write(dir.join("k2"), "gleich").unwrap();
        // the same file by another name is no copy: deleting it frees nothing
        std::fs::hard_link(dir.join("k1"), dir.join("b/k1")).unwrap();
        std::fs::hard_link(dir.join("eins"), dir.join("b/eins")).unwrap();
        let (t, _) = crate::scan::scan(dir.to_str().unwrap(), false, &Default::default()).unwrap();
        let t = Arc::new(t);
        // the threads all share are busy, and the search does not need them
        let hold = Arc::new(std::sync::Mutex::new(()));
        let held = hold.lock().unwrap();
        for _ in 0..rayon::current_num_threads() {
            let hold = hold.clone();
            rayon::spawn(move || drop(hold.lock()));
        }
        let job = start(t.clone(), 1, || {});
        let found = job.rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
        drop(held);
        assert_eq!(found.iter().map(|g| (g.size, g.ids.len())).collect::<Vec<_>>(), [(200_000, 3), (6, 2)]);
        assert_eq!(found[0].spare(), 400_000);
        assert_eq!(job.p.read.load(Relaxed), job.p.total.load(Relaxed));
        assert_eq!(start(t, 1000, || {}).rx.recv().unwrap().len(), 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn groups_alike_keep_their_order() {
        let dir = std::env::temp_dir().join(format!("platzwart-reihe-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for i in 0..20u8 {
            std::fs::write(dir.join(format!("{i:02}")), [i % 10; 9]).unwrap();
        }
        let (t, _) = crate::scan::scan(dir.to_str().unwrap(), false, &Default::default()).unwrap();
        let found = start(Arc::new(t), 1, || {}).rx.recv().unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(found.len() == 10 && found.is_sorted_by_key(|g| g.ids[0]), "{found:?}");
    }
}
