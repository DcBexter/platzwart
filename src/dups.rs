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

    /// The files to mark. One always stays.
    pub fn marked(&self, tree: &Tree, how: Mark) -> Vec<u32> {
        match how {
            Mark::ButNewest => self.all_but_newest(tree).collect(),
            Mark::ButOldest => {
                let keep = self.ids.iter().copied().min_by_key(|&i| (tree.node(i).mtime, i));
                self.ids.iter().copied().filter(|&i| Some(i) != keep).collect()
            }
            Mark::In(folder) => {
                let mut inside = self.ids.clone();
                inside.retain(|&i| tree.up(i).any(|a| a == folder));
                if inside.len() < self.ids.len() { inside } else { Vec::new() }
            }
        }
    }
}

/// Which files of a group are to be marked.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mark {
    ButNewest,
    ButOldest,
    /// those in this folder, when there is a copy outside of it
    In(u32),
}

/// A folder with duplicates that have a copy outside of it.
#[derive(Clone, PartialEq, Debug)]
pub struct Spare {
    pub folder: u32,
    pub files: u64,
    pub size: u64,
}

/// What is known about files that are all the same lies in the tree and goes along with every change to it: there is no way
/// to change the tree and forget that a file is the last of its kind.
impl Tree {
    /// All that was ever found in this tree. No file is in two groups, and in some only one is left.
    pub fn known(&self) -> impl Iterator<Item = &Group> {
        self.groups.iter().flatten().chain(&self.unlisted)
    }

    /// Of how many groups no file would be left. Files also go with a folder they lie in.
    pub fn lost(&self, going: &[u32]) -> usize {
        let going: HashSet<u32> = going.iter().copied().collect();
        self.known().filter(|g| g.ids.iter().all(|&i| self.up(i).any(|a| going.contains(&a)))).count()
    }

    /// Takes in what a search found, also when entries went or were read again since it began. Of files it does not name,
    /// as they are smaller than it was told to look for or could not be read, it says nothing: what was known stays.
    pub fn found(&mut self, mut new: Vec<Group>) {
        follow(self, &mut new);
        let named: HashSet<u32> = new.iter().flat_map(|g| g.ids.iter().copied()).collect();
        self.unlisted.extend(self.groups.replace(new).into_iter().flatten());
        self.unlisted.iter_mut().for_each(|g| g.ids.retain(|i| !named.contains(i)));
        self.sort_groups();
    }

    /// The folders where `Mark::In` finds something, the most bytes first.
    pub fn spare_folders(&self) -> Vec<Spare> {
        let mut sums: HashMap<u32, (u64, u64)> = HashMap::new();
        for g in self.groups.iter().flatten() {
            let mut inside: HashMap<u32, u64> = HashMap::new();
            for a in g.ids.iter().flat_map(|&i| self.up(i).skip(1)) {
                *inside.entry(a).or_default() += 1;
            }
            for (a, n) in inside.into_iter().filter(|&(_, n)| n < g.ids.len() as u64) {
                let sum = sums.entry(a).or_default();
                *sum = (sum.0 + n, sum.1 + n * g.size);
            }
        }
        // a folder that has them all in a single one of its own would only be there twice
        let twice: HashSet<u32> = sums
            .iter()
            .map(|(&a, sum)| (self.node(a).parent, sum))
            .filter(|(p, sum)| sums.get(p) == Some(sum))
            .map(|x| x.0)
            .collect();
        let all = sums.into_iter().filter(|(a, _)| !twice.contains(a));
        let mut all: Vec<Spare> = all.map(|(folder, (files, size))| Spare { folder, files, size }).collect();
        all.sort_by_key(|s| (std::cmp::Reverse(s.size), s.folder));
        all
    }

    /// To be called when entries came back: `before` are the groups they were in, and whether these were shown.
    pub fn rejoin_groups(&mut self, before: &[(Group, bool)]) {
        let known: HashSet<u32> = self.known().flat_map(|g| g.ids.iter().copied()).collect();
        let is_back = |i: &u32| !self.node(*i).is(GONE) && !known.contains(i);
        let mut back: Vec<Vec<u32>> =
            before.iter().map(|(g, _)| g.ids.iter().copied().filter(is_back).collect()).collect();
        let was_in: HashMap<u32, usize> =
            before.iter().enumerate().flat_map(|(at, (g, _))| g.ids.iter().map(move |&i| (i, at))).collect();
        let searched = self.groups.is_some();
        let shown = self.groups.take().into_iter().flatten().map(|g| (g, true));
        let mut all: Vec<(Group, bool)> =
            shown.chain(std::mem::take(&mut self.unlisted).into_iter().map(|g| (g, false))).collect();
        // to those that stayed
        for (g, shown) in &mut all {
            if let Some(&at) = g.ids.iter().find_map(|i| was_in.get(i))
                && !back[at].is_empty()
            {
                g.ids.append(&mut back[at]);
                g.ids.sort_unstable();
                *shown |= before[at].1;
            }
        }
        // or, when none stayed, among themselves
        let alone = before.iter().zip(back).filter(|(_, ids)| !ids.is_empty());
        all.extend(alone.map(|((g, shown), ids)| (Group { size: g.size, ids }, *shown)));
        let (shown, unlisted): (Vec<_>, Vec<_>) =
            all.into_iter().partition(|(g, shown)| *shown && searched && g.ids.len() > 1);
        let mut shown: Vec<Group> = shown.into_iter().map(|g| g.0).collect();
        in_order(&mut shown);
        self.groups = searched.then_some(shown);
        self.unlisted = unlisted.into_iter().map(|g| g.0).collect();
    }

    /// To be called when entries were read again.
    pub fn renumber_groups(&mut self) {
        let (mut groups, mut unlisted) = (self.groups.take(), std::mem::take(&mut self.unlisted));
        groups.iter_mut().chain([&mut unlisted]).for_each(|groups| follow(self, groups));
        (self.groups, self.unlisted) = (groups, unlisted);
        self.sort_groups();
    }

    /// To be called when entries went.
    pub fn sort_groups(&mut self) {
        let (mut groups, mut unlisted) = (self.groups.take(), std::mem::take(&mut self.unlisted));
        for g in groups.iter_mut().flatten().chain(&mut unlisted) {
            g.ids.retain(|&i| !self.node(i).is(GONE));
        }
        // a file that is left alone is no duplicate any more, but the last one
        unlisted.extend(groups.iter_mut().flat_map(|groups| groups.extract_if(.., |g| g.ids.len() < 2)));
        unlisted.retain(|g| !g.ids.is_empty());
        (self.groups, self.unlisted) = (groups, unlisted);
    }
}

/// What brings the most first.
pub fn in_order(groups: &mut [Group]) {
    groups.sort_by_key(|g| (std::cmp::Reverse(g.spare()), g.ids[0]));
}

/// Files of a folder that was read again have new numbers. Those that went or are different by now drop out.
fn follow(tree: &Tree, groups: &mut [Group]) {
    let went = |i: &u32| tree.node(*i).is(GONE);
    let sizes: HashSet<u64> = groups.iter().filter(|g| g.ids.iter().any(went)).map(|g| g.size).collect();
    if sizes.is_empty() {
        return;
    }
    let same_size = tree.files().filter(|&i| sizes.contains(&tree.node(i).size));
    let now: HashMap<PathBuf, u32> = same_size.map(|i| (tree.path_of(i), i)).collect();
    let as_before = |i: u32, new: u32| {
        let (a, b) = (tree.node(i), tree.node(new));
        (a.size, a.mtime) == (b.size, b.mtime)
    };
    for g in groups {
        let new =
            |i| if went(&i) { now.get(&tree.path_of(i)).copied().filter(|&new| as_before(i, new)) } else { Some(i) };
        g.ids = g.ids.iter().copied().filter_map(new).collect();
    }
}

pub struct Job {
    /// the folder that is searched
    pub within: u32,
    pub p: Arc<Progress>,
    pub rx: mpsc::Receiver<Vec<Group>>,
}

type File = (u32, PathBuf);

/// Compares the files in the folder `within` and below it. Threads of its own: the window sorts and draws with those all share, and would stand still until the search is over.
pub fn start(tree: Arc<Tree>, within: u32, at_least: u64, wake: impl Fn() + Send + 'static) -> Job {
    let p = Arc::new(Progress::default());
    let (tx, rx) = mpsc::channel();
    let job = Job { within, p: p.clone(), rx };
    std::thread::spawn(move || {
        // a drive with a moving head reads one file after the other
        let threads = if spinning(&tree.path) { 1 } else { 0 };
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build();
        let work = || {
            let todo = same_size(&tree, within, at_least);
            // deleting in the meantime would have to copy the tree
            drop(tree);
            find(todo, &p)
        };
        let _ = tx.send(pool.map_or_else(|_| Vec::new(), |pool| pool.install(work)));
        wake();
    });
    job
}

fn same_size(tree: &Tree, within: u32, at_least: u64) -> Vec<(u64, Vec<File>)> {
    // further names of the same file take up nothing, a link is not the file it leads to, and files of which nothing lies here would have to be downloaded
    let mut list: Vec<u32> = tree
        .files()
        .filter(|&i| {
            let n = tree.node(i);
            n.size >= at_least.max(1)
                && !n.is(LINK | JUNCTION)
                && (n.alloc > 0 || n.size < 4096)
                && (within == tree.root || tree.up(i).any(|a| a == within))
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
    in_order(&mut all);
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
        let job = start(t.clone(), t.root, 1, || {});
        let found = job.rx.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
        drop(held);
        assert_eq!(found.iter().map(|g| (g.size, g.ids.len())).collect::<Vec<_>>(), [(200_000, 3), (6, 2)]);
        assert_eq!(found[0].spare(), 400_000);
        assert_eq!(job.p.read.load(Relaxed), job.p.total.load(Relaxed));
        assert_eq!(start(t.clone(), t.root, 1000, || {}).rx.recv().unwrap().len(), 1);
        // in a folder only what lies in it is compared: of the small files there is just one
        let b = t.kids(t.root).iter().copied().find(|&i| t.name(i) == "b").unwrap();
        let found = start(t.clone(), b, 1, || {}).rx.recv().unwrap();
        assert_eq!(found.iter().map(|g| (g.size, g.ids.len())).collect::<Vec<_>>(), [(200_000, 2)]);
        assert!(found[0].ids.iter().all(|&i| t.node(i).parent == b));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Desktop ─ Noten (alt, neu), Noten-pdfs ─ Klassik (alt, neu), and one file twice in Noten-pdfs only.
    #[test]
    fn marking_by_folder_leaves_a_copy_elsewhere() {
        use crate::tree::{DIR, NONE, Node, Part, tests::w};
        let mut part = Part::default();
        let dir = |parent| Node { parent, flags: DIR, ..Default::default() };
        let file = |parent, mtime| Node { parent, size: 5, mtime, ..Default::default() };
        for (name, node) in [
            ("Desktop", dir(NONE)),
            ("Noten", dir(0)),
            ("Noten-pdfs", dir(0)),
            ("Klassik", dir(2)),
            ("a", file(1, 1)),
            ("a", file(3, 2)),
            ("b", file(1, 7)),
            ("b", file(3, 7)),
            ("c", file(3, 1)),
            ("c", file(3, 2)),
        ] {
            part.add(&w(name), node);
        }
        let mut tree = Tree::build(part, 0, "x".into());
        tree.groups = Some([[4, 5], [6, 7], [8, 9]].map(|ids| Group { size: 5, ids: ids.into() }).into());
        let marked = |how| -> Vec<u32> { tree.groups.iter().flatten().flat_map(|g| g.marked(&tree, how)).collect() };
        assert_eq!(marked(Mark::ButNewest), [4, 7, 8]);
        assert_eq!(marked(Mark::ButOldest), [5, 7, 9]);
        assert_eq!([1, 2, 3].map(|folder| marked(Mark::In(folder))), [[4, 6], [5, 7], [5, 7]]);
        assert!(marked(Mark::In(0)).is_empty());
        // neither the one with all copies in it nor the same files twice
        let folders = tree.spare_folders();
        assert_eq!(folders, [1, 3].map(|folder| Spare { folder, files: 2, size: 10 }));
    }

    #[test]
    fn groups_alike_keep_their_order() {
        let dir = std::env::temp_dir().join(format!("platzwart-reihe-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for i in 0..20u8 {
            std::fs::write(dir.join(format!("{i:02}")), [i % 10; 9]).unwrap();
        }
        let (t, _) = crate::scan::scan(dir.to_str().unwrap(), false, &Default::default()).unwrap();
        let found = start(Arc::new(t), 0, 1, || {}).rx.recv().unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(found.len() == 10 && found.is_sorted_by_key(|g| g.ids[0]), "{found:?}");
    }

    /// Of a newer search counts what it says, and of the files it does not name what was known before.
    #[test]
    fn what_was_found_adds_up() {
        use crate::tree::{DIR, NONE, Node, Part, tests::w};
        let mut part = Part::default();
        part.add(&w("."), Node { parent: NONE, flags: DIR, ..Default::default() });
        for name in ["a", "b", "c", "d"] {
            part.add(&w(name), Node { parent: 0, size: 5, mtime: 1, ..Default::default() });
        }
        let mut tree = Tree::build(part, 0, "x".into());
        let group = |ids: &[u32]| vec![Group { size: 5, ids: ids.into() }];
        let lost = |tree: &Tree| [&[1][..], &[1, 2], &[1, 2, 3], &[3, 4]].map(|going| tree.lost(going));
        assert_eq!(lost(&tree), [0; 4]);
        tree.found(group(&[1, 2, 3]));
        assert_eq!(lost(&tree), [0, 0, 1, 0]);
        // the first one could not be read this time
        tree.found(group(&[2, 3]));
        assert_eq!(lost(&tree), [1, 1, 2, 0]);
        tree.found(Vec::new());
        assert_eq!(lost(&tree), [1, 1, 2, 0]);
        // the third one is another file by now
        tree.found(group(&[3, 4]));
        assert_eq!(lost(&tree), [1, 2, 2, 1]);
        tree.found(group(&[1, 2, 3, 4]));
        assert_eq!(lost(&tree), [0; 4]);
        // of what went while the search ran one is left, and it is no duplicate
        tree.remove(&[2, 3]);
        tree.found(group(&[1, 2, 3]));
        assert_eq!(lost(&tree), [1, 1, 1, 1]);
        assert!(tree.groups.as_ref().is_some_and(Vec::is_empty));
        // read again: the one that is as before is still known by its new number, the other is a different file
        let mut part = Part::default();
        part.add(&w("."), Node { parent: NONE, flags: DIR, ..Default::default() });
        for (name, mtime) in [("d", 2), ("a", 1)] {
            part.add(&w(name), Node { parent: 0, size: 5, mtime, ..Default::default() });
        }
        tree.replace(0, Tree::build(part, 0, "x".into())).unwrap();
        let [a, d] = ["a", "d"].map(|name| tree.kids(0).iter().copied().find(|&i| tree.name(i) == name).unwrap());
        assert_eq!([tree.lost(&[a]), tree.lost(&[d])], [1, 0]);
    }
}
