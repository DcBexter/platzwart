//! All files and folders of a scan in flat arrays: one fixed-size record per entry, all names in one block.
//! That keeps millions of entries small and lets every step after the scan run in parallel.

use crate::dups::Group;
use crate::text::t;
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::path::PathBuf;

pub const NONE: u32 = u32::MAX;

pub const DIR: u8 = 1;
/// a further name of a file that is counted elsewhere already
pub const LINK: u8 = 2;
/// junction, symbolic link or mount point: never entered
pub const JUNCTION: u8 = 4;
/// deleted, or not reachable from the root
pub const GONE: u8 = 8;
/// hidden or system
pub const HIDDEN: u8 = 16;
/// the system did not let us look into this folder, or not to its end
pub const DENIED: u8 = 32;

#[derive(Clone, Copy, Default)]
pub struct Node {
    pub size: u64,
    /// what it takes up on the drive
    pub alloc: u64,
    pub(crate) name: u32,
    pub parent: u32,
    pub(crate) kids: u32,
    pub(crate) kid_count: u32,
    /// files and folders below, at every depth
    pub files: u32,
    pub dirs: u32,
    /// seconds since 1970; a folder has the newest time of what is in it
    pub mtime: u32,
    /// place in `Tree::exts`
    pub ext: u32,
    pub(crate) name_len: u16,
    pub flags: u8,
}

impl Node {
    pub fn is_dir(&self) -> bool {
        self.flags & DIR != 0
    }

    pub fn is(&self, flag: u8) -> bool {
        self.flags & flag != 0
    }
}

/// What names are made of in the system.
#[cfg(windows)]
pub type Unit = u16;
#[cfg(not(windows))]
pub type Unit = u8;

/// What a scanner collects. `parent` counts from the start of this part, or is whatever the scanner puts there itself.
#[derive(Default)]
pub struct Part {
    pub nodes: Vec<Node>,
    pub names: Vec<u8>,
}

impl Part {
    pub fn add(&mut self, name: &[Unit], node: Node) {
        let start = self.names.len();
        push_name(&mut self.names, name);
        self.nodes.push(Node { name: start as u32, name_len: (self.names.len() - start) as u16, ..node });
    }

    /// Moves the names of `nodes` behind those of other parts.
    pub fn shift(nodes: &mut [Node], by: usize) {
        for n in nodes {
            n.name += by as u32;
        }
    }

    #[cfg(windows)]
    pub fn set_name(&mut self, at: usize, name: &[u16]) {
        let start = self.names.len();
        push_name(&mut self.names, name);
        self.nodes[at].name = start as u32;
        self.nodes[at].name_len = (self.names.len() - start) as u16;
    }
}

/// Any bytes can be a name, and they are kept as they are.
#[cfg(not(windows))]
fn push_name(out: &mut Vec<u8>, name: &[u8]) {
    out.extend_from_slice(name);
}

/// Windows names can hold halves of characters no text may have. They are kept as three bytes (WTF-8), so that a path
/// always leads back to its file.
#[cfg(windows)]
fn push_name(out: &mut Vec<u8>, name: &[u16]) {
    if name.iter().all(|&c| c < 128) {
        return out.extend(name.iter().map(|&c| c as u8));
    }
    for c in char::decode_utf16(name.iter().copied()) {
        match c {
            Ok(c) => out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes()),
            Err(e) => {
                let u = e.unpaired_surrogate();
                out.extend([0xE0 | (u >> 12) as u8, 0x80 | (u >> 6 & 0x3F) as u8, 0x80 | (u & 0x3F) as u8]);
            }
        }
    }
}

#[cfg(windows)]
fn wide(name: &[u8], out: &mut Vec<u16>) {
    if let Ok(s) = std::str::from_utf8(name) {
        return out.extend(s.encode_utf16());
    }
    let mut i = 0;
    while i < name.len() {
        let len = match name[i] {
            0..0x80 => 1,
            0x80..0xE0 => 2,
            0xE0..0xF0 => 3,
            _ => 4,
        };
        let part = &name[i..(i + len).min(name.len())];
        match std::str::from_utf8(part) {
            Ok(s) => out.extend(s.encode_utf16()),
            Err(_) if part.len() == 3 => {
                out.push((part[0] as u16 & 0xF) << 12 | (part[1] as u16 & 0x3F) << 6 | (part[2] as u16 & 0x3F));
            }
            Err(_) => {}
        }
        i += len;
    }
}

#[derive(Clone, Default)]
pub struct Ext {
    /// lower case with its dot; empty for files without one
    pub name: String,
    pub size: u64,
    pub alloc: u64,
    pub files: u32,
}

#[derive(Default, Clone)]
pub struct Tree {
    pub nodes: Vec<Node>,
    names: Vec<u8>,
    kids: Vec<u32>,
    pub exts: Vec<Ext>,
    pub root: u32,
    /// the path of the root, e.g. `C:\` or `D:\Fotos`
    pub path: String,
    /// where that led when it was read, past all links; None where the system does not say
    pub real: Option<PathBuf>,
    /// files that are all the same, as the last search found them; None before the first one
    pub groups: Option<Vec<Group>>,
    /// groups that are not shown, but the last file of each must not go without a question
    pub(crate) unlisted: Vec<Group>,
}

/// What it takes to put deleted entries back into the tree. Holds only for the tree it comes from.
#[derive(Default)]
pub struct Taken {
    /// each entry with where the list of its folder began: it lies elsewhere once the folder was read again
    places: Vec<(u32, u32)>,
    /// the groups they or files in them were in, and whether these were shown
    groups: Vec<(Group, bool)>,
}

/// The files of one folder never lie in the array of another, so each thread may write its own.
pub struct Shared<T>(pub *mut T);
// SAFETY: it only gives away values, by `set`, whose callers must see to it that no two threads write to the same place
unsafe impl<T: Send> Sync for Shared<T> {}
impl<T> Shared<T> {
    /// # Safety
    /// No two threads may use the same `i`, and it must lie within the array.
    pub unsafe fn set(&self, i: usize, v: T) {
        // SAFETY: the caller promises that `i` lies within the array and belongs to this thread alone
        unsafe { self.0.add(i).write(v) }
    }
}

impl Tree {
    /// Links up what a scanner found: `parent` of every node is an index into `part.nodes`, or `NONE`.
    pub fn build(part: Part, root: u32, path: String) -> Tree {
        let Part { mut nodes, names } = part;
        // children side by side: count, sum up, fill in
        for n in &mut nodes {
            n.kid_count = 0;
            n.flags |= GONE;
        }
        for i in 0..nodes.len() {
            let p = nodes[i].parent;
            if p != NONE && i as u32 != root {
                nodes[p as usize].kid_count += 1;
            }
        }
        let mut sum = 0;
        for n in &mut nodes {
            n.kids = sum;
            sum += n.kid_count;
            n.kid_count = 0;
        }
        let mut kids = vec![0u32; sum as usize];
        for i in 0..nodes.len() {
            let p = nodes[i].parent;
            if p != NONE && i as u32 != root {
                let p = &mut nodes[p as usize];
                kids[(p.kids + p.kid_count) as usize] = i as u32;
                p.kid_count += 1;
            }
        }
        let mut t = Tree { nodes, names, kids, root, path, ..Default::default() };
        t.nodes[root as usize].parent = NONE;
        t.sum_up();
        t.sort_kids();
        t.find_exts();
        t
    }

    /// Adds up all folders from the bottom. Only what the root leads to counts, everything else stays `GONE`.
    fn sum_up(&mut self) {
        let mut order = Vec::with_capacity(self.nodes.len());
        order.push(self.root);
        self.nodes[self.root as usize].flags &= !GONE;
        let mut i = 0;
        while i < order.len() {
            let n = self.nodes[order[i] as usize];
            for &k in &self.kids[n.kids as usize..(n.kids + n.kid_count) as usize] {
                let kid = &mut self.nodes[k as usize];
                kid.flags &= !GONE;
                if kid.is_dir() && kid.kid_count > 0 {
                    order.push(k);
                }
            }
            i += 1;
        }
        // a folder is complete once all below it are: later in the order means deeper
        for &d in order.iter().rev() {
            let mut n = self.nodes[d as usize];
            for &k in &self.kids[n.kids as usize..(n.kids + n.kid_count) as usize] {
                let k = &self.nodes[k as usize];
                n.size += k.size;
                n.alloc += k.alloc;
                n.files += k.files + !k.is_dir() as u32;
                n.dirs += k.dirs + k.is_dir() as u32;
                n.mtime = n.mtime.max(k.mtime);
            }
            self.nodes[d as usize] = n;
        }
    }

    /// The largest first.
    fn sort_kids(&mut self) {
        let mut lists = Vec::new();
        let mut rest = &mut self.kids[..];
        for n in &self.nodes {
            let (own, tail) = rest.split_at_mut(n.kid_count as usize);
            rest = tail;
            if own.len() > 1 {
                lists.push(own);
            }
        }
        let nodes = &self.nodes;
        lists.into_par_iter().with_min_len(64).for_each(|l| {
            l.sort_unstable_by_key(|&k| {
                let n = &nodes[k as usize];
                (std::cmp::Reverse((n.alloc, n.size)), k)
            })
        });
    }

    fn find_exts(&mut self) {
        const STEP: usize = 1 << 16;
        // each piece numbers its own endings; afterwards the numbers are brought together
        let pieces: Vec<_> = self.nodes.par_chunks(STEP).map(|chunk| endings_of(chunk, &self.names)).collect();
        let mut all: HashMap<String, u32> = HashMap::new();
        let mut exts: Vec<Ext> = Vec::new();
        let maps: Vec<Vec<u32>> = pieces
            .iter()
            .map(|(list, _)| {
                let id = |e: &&[u8]| {
                    *all.entry(String::from_utf8_lossy(e).to_lowercase()).or_insert_with_key(|name| {
                        exts.push(Ext { name: name.clone(), ..Default::default() });
                        exts.len() as u32 - 1
                    })
                };
                list.iter().map(id).collect()
            })
            .collect();
        let sums: Vec<HashMap<u32, (u64, u64, u32)>> = self
            .nodes
            .par_chunks_mut(STEP)
            .zip(pieces.par_iter().map(|p| &p.1).zip(&maps))
            .map(|(chunk, (ids, map))| number_endings(chunk, ids, map))
            .collect();
        for (id, s) in sums.into_iter().flatten() {
            let e = &mut exts[id as usize];
            (e.size, e.alloc, e.files) = (e.size + s.0, e.alloc + s.1, e.files + s.2);
        }
        self.exts = exts;
    }

    pub fn node(&self, id: u32) -> &Node {
        &self.nodes[id as usize]
    }

    /// A folder with contents of its own. What a junction leads to is counted where it lies.
    pub fn can_go_in(&self, id: u32) -> bool {
        self.node(id).is_dir() && !self.node(id).is(JUNCTION)
    }

    /// The entries of a folder, the largest first.
    pub fn kids(&self, id: u32) -> &[u32] {
        let n = self.node(id);
        &self.kids[n.kids as usize..(n.kids + n.kid_count) as usize]
    }

    pub fn name_bytes(&self, id: u32) -> &[u8] {
        let n = self.node(id);
        &self.names[n.name as usize..][..n.name_len as usize]
    }

    pub fn name(&self, id: u32) -> std::borrow::Cow<'_, str> {
        if id == self.root { (&self.path).into() } else { String::from_utf8_lossy(self.name_bytes(id)) }
    }

    /// An entry and the folders it lies in, up to the root.
    pub fn up(&self, id: u32) -> impl Iterator<Item = u32> + '_ {
        std::iter::successors(Some(id), |&i| Some(self.node(i).parent).filter(|&p| p != NONE))
    }

    fn chain(&self, id: u32) -> Vec<u32> {
        let mut c: Vec<u32> = self.up(id).collect();
        c.reverse();
        c
    }

    /// The folders above an entry, the root first.
    pub fn above(&self, id: u32) -> Vec<u32> {
        let mut c = self.chain(id);
        c.pop();
        c
    }

    #[cfg(not(windows))]
    pub fn path_of(&self, id: u32) -> PathBuf {
        let mut path = self.path.clone().into_bytes();
        for &p in &self.chain(id)[1..] {
            if path.last() != Some(&b'/') {
                path.push(b'/');
            }
            path.extend_from_slice(self.name_bytes(p));
        }
        <OsString as std::os::unix::ffi::OsStringExt>::from_vec(path).into()
    }

    #[cfg(windows)]
    pub fn path_of(&self, id: u32) -> PathBuf {
        let mut w: Vec<u16> = self.path.encode_utf16().collect();
        for &p in &self.chain(id)[1..] {
            if w.last() != Some(&(b'\\' as u16)) {
                w.push(b'\\' as u16);
            }
            wide(self.name_bytes(p), &mut w);
        }
        <OsString as std::os::windows::ffi::OsStringExt>::from_wide(&w).into()
    }

    /// All files that can be reached, in no order.
    pub fn files(&self) -> impl ParallelIterator<Item = u32> + '_ {
        (0..self.nodes.len() as u32).into_par_iter().filter(|&i| self.node(i).flags & (DIR | GONE) == 0)
    }

    fn each_below(&mut self, id: u32, f: &mut impl FnMut(&mut Node, &mut Vec<Ext>)) {
        let mut stack = vec![id];
        while let Some(i) = stack.pop() {
            stack.extend_from_slice(self.kids(i));
            f(&mut self.nodes[i as usize], &mut self.exts);
        }
    }

    /// Takes entries with all below them out of the tree, after they were deleted. All at once: the lists of the folders
    /// above are put in order only a single time, however many entries went.
    pub fn remove(&mut self, ids: &[u32]) {
        let mut touched = HashSet::new();
        for &id in ids {
            if id == self.root || self.node(id).is(GONE) {
                continue;
            }
            self.each_below(id, &mut |n, exts| drop_node(n, exts));
            let n = *self.node(id);
            for a in self.above(id) {
                let p = &mut self.nodes[a as usize];
                p.size -= n.size;
                p.alloc -= n.alloc;
                p.files -= n.files + !n.is_dir() as u32;
                p.dirs -= n.dirs + n.is_dir() as u32;
                touched.insert(a);
            }
        }
        self.tidy_lists(touched);
        self.sort_groups();
    }

    /// To be asked before `remove`, for `bring_back`.
    pub fn taken(&self, ids: &[u32]) -> Taken {
        let going: HashSet<u32> = ids.iter().copied().collect();
        let touched = |g: &&Group| g.ids.iter().any(|&i| self.up(i).any(|a| going.contains(&a)));
        let shown = self.groups.iter().flatten().filter(touched).map(|g| (g.clone(), true));
        let groups = shown.chain(self.unlisted.iter().filter(touched).map(|g| (g.clone(), false))).collect();
        let places = ids.iter().filter(|&&i| i != self.root).map(|&i| (i, self.node(self.node(i).parent).kids));
        Taken { places: places.collect(), groups }
    }

    /// Puts entries back that `remove` took out, after they were restored. Returns the folders that were read again in the
    /// meantime: they have new lists without a place for the entries, and must be read once more.
    // ponytail: files in those are not in their groups again until the next search
    pub fn bring_back(&mut self, taken: &Taken, ids: &HashSet<u32>) -> Vec<u32> {
        let (mut touched, mut again) = (HashSet::new(), HashSet::new());
        for &(id, place) in taken.places.iter().filter(|p| ids.contains(&p.0)) {
            let folder = self.node(id).parent;
            if self.node(folder).is(GONE) || self.node(folder).kids != place {
                again.extend(self.up(id).find(|&a| !self.node(a).is(GONE)));
                continue;
            }
            self.each_below(id, &mut |n, exts| {
                if n.is(GONE) && n.ext != NONE {
                    let e = &mut exts[n.ext as usize];
                    (e.size, e.alloc, e.files) = (e.size + n.size, e.alloc + n.alloc, e.files + 1);
                }
                n.flags &= !GONE;
            });
            // the list became shorter when the entry went, so there is room behind it
            let list = &mut self.nodes[folder as usize];
            self.kids[(list.kids + list.kid_count) as usize] = id;
            list.kid_count += 1;
            let n = *self.node(id);
            for a in self.above(id) {
                let p = &mut self.nodes[a as usize];
                p.size += n.size;
                p.alloc += n.alloc;
                p.files += n.files + !n.is_dir() as u32;
                p.dirs += n.dirs + n.is_dir() as u32;
                touched.insert(a);
            }
        }
        self.tidy_lists(touched);
        self.rejoin_groups(&taken.groups);
        again.into_iter().collect()
    }

    /// Leaves out what is gone from the lists of these folders and puts the largest first again.
    fn tidy_lists(&mut self, folders: impl IntoIterator<Item = u32>) {
        for f in folders {
            let mut list: Vec<u32> = self.kids(f).iter().copied().filter(|&k| !self.node(k).is(GONE)).collect();
            list.sort_by_key(|&k| std::cmp::Reverse((self.node(k).alloc, self.node(k).size)));
            let n = &mut self.nodes[f as usize];
            n.kid_count = list.len() as u32;
            self.kids[n.kids as usize..][..list.len()].copy_from_slice(&list);
        }
    }

    /// Puts a fresh scan of folder `id` in the place of what was in it. The old records stay as `GONE`, and their names
    /// take up room until everything is read again: when there is none left, all stays as it was.
    pub fn replace(&mut self, id: u32, new: Tree) -> Result<(), &'static str> {
        let old = *self.node(id);
        // what a link leads to belongs elsewhere and may be counted there already
        if old.is(JUNCTION) {
            return Ok(());
        }
        let most = if cfg!(test) { 1 << 20 } else { MOST_NAMES };
        if self.names.len() + new.names.len() > most {
            return Err(t(
                "Kein Platz mehr für weitere Namen. Bitte alles neu einlesen.",
                "No room for more names. Please read everything again.",
            ));
        }
        for k in self.kids(id).to_vec() {
            self.each_below(k, &mut |n, exts| drop_node(n, exts));
        }
        let (first, names, kids) = (self.nodes.len() as u32, self.names.len() as u32, self.kids.len() as u32);
        let mut known: HashMap<String, u32> =
            self.exts.iter().enumerate().map(|(i, e)| (e.name.clone(), i as u32)).collect();
        let map: Vec<u32> = new
            .exts
            .into_iter()
            .map(|e| {
                let at = *known.entry(e.name.clone()).or_insert_with(|| {
                    self.exts.push(Ext { name: e.name.clone(), ..Default::default() });
                    self.exts.len() as u32 - 1
                });
                let have = &mut self.exts[at as usize];
                (have.size, have.alloc, have.files) = (have.size + e.size, have.alloc + e.alloc, have.files + e.files);
                at
            })
            .collect();
        self.names.extend_from_slice(&new.names);
        self.kids.extend(new.kids.iter().map(|k| k + first));
        self.nodes.extend(new.nodes.iter().map(|n| Node {
            name: n.name + names,
            kids: n.kids + kids,
            parent: match n.parent {
                NONE => NONE,
                p if p == new.root => id,
                p => p + first,
            },
            ext: if n.ext == NONE { NONE } else { map[n.ext as usize] },
            ..*n
        }));
        let root = self.nodes[(first + new.root) as usize];
        self.nodes[(first + new.root) as usize].flags |= GONE;
        let n = &mut self.nodes[id as usize];
        *n = Node { name: old.name, name_len: old.name_len, parent: old.parent, ext: old.ext, ..root };
        for a in self.above(id) {
            let p = &mut self.nodes[a as usize];
            p.size = p.size - old.size + root.size;
            p.alloc = p.alloc - old.alloc + root.alloc;
            p.files = p.files - old.files + root.files;
            p.dirs = p.dirs - old.dirs + root.dirs;
            p.mtime = p.mtime.max(root.mtime);
        }
        self.tidy_lists(self.chain(id));
        self.renumber_groups();
        Ok(())
    }
}

/// The endings in this piece, and for each node which of them it has.
fn endings_of<'a>(chunk: &[Node], names: &'a [u8]) -> (Vec<&'a [u8]>, Vec<u32>) {
    let mut known: HashMap<&[u8], u32> = HashMap::new();
    let (mut list, mut ids) = (Vec::new(), Vec::with_capacity(chunk.len()));
    for n in chunk {
        if n.is_dir() || n.is(GONE) {
            ids.push(NONE);
            continue;
        }
        let e = ending(&names[n.name as usize..][..n.name_len as usize]);
        ids.push(*known.entry(e).or_insert_with(|| {
            list.push(e);
            list.len() as u32 - 1
        }));
    }
    (list, ids)
}

/// Gives the nodes the final numbers of their endings and adds up size, allocated bytes and files of each.
fn number_endings(chunk: &mut [Node], ids: &[u32], map: &[u32]) -> HashMap<u32, (u64, u64, u32)> {
    let mut sums: HashMap<u32, (u64, u64, u32)> = HashMap::new();
    for (n, &id) in chunk.iter_mut().zip(ids) {
        n.ext = map.get(id as usize).copied().unwrap_or(NONE);
        if n.ext != NONE {
            let s = sums.entry(n.ext).or_default();
            *s = (s.0 + n.size, s.1 + n.alloc, s.2 + 1);
        }
    }
    sums
}

fn drop_node(n: &mut Node, exts: &mut [Ext]) {
    // it may have been deleted before the folder it lay in
    if !n.is(GONE) && n.ext != NONE {
        let e = &mut exts[n.ext as usize];
        (e.size, e.alloc, e.files) = (e.size - n.size, e.alloc - n.alloc, e.files - 1);
    }
    n.flags |= GONE;
}

/// The ending of a file name with its dot. `.gitignore` has none.
fn ending(name: &[u8]) -> &[u8] {
    match name.iter().rposition(|&b| b == b'.') {
        Some(at @ 1..) if at + 1 < name.len() => &name[at..],
        _ => &[],
    }
}

/// Bytes of all names. A node has 32 bits for the place of its name: beyond that, a path would lead to another file. The
/// scanners may add a few more after `gather`.
const MOST_NAMES: usize = u32::MAX as usize / 4 * 3;

/// The place in the whole, and where the nodes lie in their part.
pub type Block = (usize, std::ops::Range<usize>);

/// The walks number the folders as they come, so by which thread was faster. This numbers them from the top down, one
/// folder's entries after the other, or files alike would be listed differently each time. Returns the new place of each.
pub fn by_folder(total: usize, parts: &mut [(Vec<Block>, Part)]) -> Vec<u32> {
    // for a folder that is not empty, at first which of the blocks has its entries
    let mut place = vec![NONE; total];
    let mut all = Vec::new();
    for (blocks, part) in parts.iter() {
        for (first, range) in blocks {
            place[part.nodes[range.start].parent as usize] = all.len() as u32;
            all.push((*first, range.len()));
        }
    }
    let mut order = Vec::with_capacity(all.len());
    let (mut next, mut done) = (0, 0);
    let mut number = |place: &mut u32, order: &mut Vec<u32>| {
        let block = std::mem::replace(place, next);
        next += 1;
        if block != NONE {
            order.push(block);
        }
    };
    number(&mut place[0], &mut order);
    while let Some(&block) = order.get(done) {
        let (first, len) = all[block as usize];
        place[first..first + len].iter_mut().for_each(|p| number(p, &mut order));
        done += 1;
    }
    parts.par_iter_mut().for_each(|(blocks, part)| {
        blocks.iter_mut().for_each(|b| b.0 = place[b.0] as usize);
        part.nodes.iter_mut().for_each(|n| n.parent = place[n.parent as usize]);
    });
    place
}

/// Of several names of the same file only the first takes up something. `ids` has what is the same for all, and the place.
pub fn count_once(nodes: &mut [Node], mut ids: Vec<(impl Ord + Send, u32)>) {
    ids.par_sort_unstable();
    for (_, at) in ids.windows(2).filter(|w| w[0].0 == w[1].0).map(|w| &w[1]) {
        let n = &mut nodes[*at as usize];
        n.flags |= LINK;
        n.alloc = 0;
    }
}

/// Puts blocks of nodes, each with the place it belongs to, into one array. Only the blocks are left in `parts`.
pub fn gather(total: usize, parts: &mut [(Vec<Block>, Part)]) -> Result<Part, String> {
    let len = parts.iter().map(|p| p.1.names.len()).sum();
    if len > MOST_NAMES {
        return Err(t("Das sind zu viele Dateien für ein Mal.", "These are too many files at once.").into());
    }
    let mut names = Vec::with_capacity(len);
    let mut starts = Vec::new();
    for (_, p) in parts.iter_mut() {
        starts.push(names.len());
        // given back at once: here the most memory is in use
        names.extend_from_slice(&std::mem::take(&mut p.names));
    }
    let mut nodes = vec![Node { parent: NONE, ext: NONE, ..Default::default() }; total];
    let out = Shared(nodes.as_mut_ptr());
    parts.par_iter_mut().zip(starts).for_each(|((blocks, p), start)| {
        let out = &out;
        let mut nodes = std::mem::take(&mut p.nodes);
        Part::shift(&mut nodes, start);
        for (to, from) in blocks {
            assert!(*to + from.len() <= total);
            for (i, n) in nodes[from.clone()].iter().enumerate() {
                // SAFETY: checked against the length above, and every block has a range of its own
                unsafe { out.set(*to + i, *n) };
            }
        }
    });
    Ok(Part { nodes, names })
}

#[cfg(test)]
pub mod tests {
    use super::*;

    #[cfg(windows)]
    pub fn w(s: &str) -> Vec<Unit> {
        s.encode_utf16().collect()
    }
    #[cfg(not(windows))]
    pub fn w(s: &str) -> Vec<Unit> {
        s.into()
    }

    /// A whole drive.
    pub const TOP: &str = if cfg!(windows) { "C:\\" } else { "/" };

    /// `a/b` on it, as the system writes it.
    pub fn on_top(rest: &str) -> String {
        format!("{TOP}{}", rest.replace('/', std::path::MAIN_SEPARATOR_STR))
    }

    /// root ─ a (x.TXT 10, sub ─ y.txt 5), b.bin 20
    pub fn sample() -> Tree {
        let mut p = Part::default();
        let dir = |parent| Node { parent, flags: DIR, ..Default::default() };
        let file = |parent, size| Node { parent, size, alloc: size, mtime: size as u32, ..Default::default() };
        p.add(&w("."), dir(NONE));
        p.add(&w("a"), dir(0));
        p.add(&w("b.bin"), file(0, 20));
        p.add(&w("x.TXT"), file(1, 10));
        p.add(&w("sub"), dir(1));
        p.add(&w("y.txt"), file(4, 5));
        p.add(&w("lost"), file(NONE, 99));
        Tree::build(p, 0, TOP.into())
    }

    fn sums(t: &Tree, id: u32) -> (u64, u32, u32) {
        let n = t.node(id);
        (n.alloc, n.files, n.dirs)
    }

    #[test]
    fn sums_order_and_endings() {
        let t = sample();
        assert_eq!(sums(&t, 0), (35, 3, 2));
        assert_eq!(sums(&t, 1), (15, 2, 1));
        assert_eq!(t.node(0).mtime, 20);
        assert_eq!(t.kids(0), [2, 1]);
        assert_eq!(t.path_of(5), PathBuf::from(on_top("a/sub/y.txt")));
        let txt = t.exts.iter().find(|e| e.name == ".txt").unwrap();
        assert_eq!((txt.alloc, txt.files), (15, 2));
        assert_eq!(t.files().count(), 3);
        assert_eq!((ending(b".gitignore"), ending(b"a."), ending(b"a.b.c")), (&b""[..], &b""[..], &b".c"[..]));
    }

    #[test]
    fn deleting_updates_everything_above() {
        let mut t = sample();
        t.remove(&[4]);
        assert_eq!(sums(&t, 0), (30, 2, 1));
        assert_eq!(t.kids(1), [3]);
        t.remove(&[2, 2]);
        assert_eq!((sums(&t, 0), t.kids(0)), ((10, 1, 1), &[1][..]));
        t.remove(&[2]);
        assert_eq!(sums(&t, 0), (10, 1, 1));
        assert_eq!(t.exts.iter().map(|e| e.files).sum::<u32>(), 1);
        // a file, then the folder it lay in, and the other way round
        for ids in [[5, 1], [1, 5]] {
            let mut t = sample();
            t.remove(&ids);
            assert_eq!((sums(&t, 0), t.kids(0)), ((20, 1, 0), &[2][..]));
            assert_eq!(t.exts.iter().map(|e| e.files).sum::<u32>(), 1);
        }
    }

    #[test]
    fn what_was_deleted_can_come_back() {
        let state = |t: &Tree| {
            let exts: Vec<_> = t.exts.iter().map(|e| (e.size, e.alloc, e.files)).collect();
            let kids: Vec<_> = [0, 1, 4].iter().map(|&i| t.kids(i).to_vec()).collect();
            ([0, 1, 4].map(|i| sums(t, i)), exts, kids, format!("{:?}", t.groups), t.files().count())
        };
        let group = |ids: &[u32]| Group { size: 5, ids: ids.into() };
        for steps in [&[&[5u32][..]][..], &[&[3, 2]], &[&[5], &[4], &[1]], &[&[2], &[3], &[5]]] {
            let mut t = sample();
            t.groups = Some(vec![group(&[2, 3, 5])]);
            let before = state(&t);
            let mut taken = Vec::new();
            for ids in steps {
                taken.push(t.taken(ids));
                t.remove(ids);
                assert_ne!(state(&t), before);
            }
            for (taken, ids) in taken.iter().zip(steps.iter()).rev() {
                assert!(t.bring_back(taken, &ids.iter().copied().collect()).is_empty());
            }
            assert_eq!(state(&t), before, "{steps:?}");
            assert!(t.unlisted.is_empty());
        }
        // only one of two came back, and its folder was read again
        let mut t = sample();
        let taken = t.taken(&[3, 2]);
        t.remove(&[3, 2]);
        t.bring_back(&taken, &[2].into());
        assert_eq!((sums(&t, 0), t.kids(1)), ((25, 2, 2), &[4][..]));
        t.replace(1, sample()).unwrap();
        assert_eq!(t.bring_back(&taken, &[3].into()), [1]);
        t.remove(&[1]);
        assert_eq!(t.bring_back(&taken, &[3].into()), [0]);
    }

    #[test]
    fn a_folder_can_be_read_again() {
        let mut t = sample();
        let mut p = Part::default();
        p.add(&w("a"), Node { parent: NONE, flags: DIR, ..Default::default() });
        p.add(&w("new.bin"), Node { parent: 0, size: 100, alloc: 100, ..Default::default() });
        t.replace(1, Tree::build(p, 0, on_top("a"))).unwrap();
        assert_eq!(sums(&t, 0), (120, 2, 1));
        assert_eq!(t.kids(0), [1, 2]);
        assert_eq!(t.path_of(t.kids(1)[0]), PathBuf::from(on_top("a/new.bin")));
        assert_eq!(t.exts.iter().find(|e| e.name == ".bin").unwrap().alloc, 120);
        assert_eq!(t.files().count(), 2);
        // everything
        t.replace(t.root, sample()).unwrap();
        assert_eq!((sums(&t, 0), t.files().count()), ((35, 3, 2), 3));
        assert_eq!(t.path_of(t.kids(0)[0]), PathBuf::from(on_top("b.bin")));
        // no room for the names
        t.names.resize(1 << 20, 0);
        assert!(t.replace(1, sample()).is_err() && sums(&t, 0) == (35, 3, 2));
    }

    #[cfg(windows)]
    #[test]
    fn broken_names_lead_back_to_their_file() {
        let name = [b'a' as u16, 0xD800, 0xE9, 0xD83D, 0xDE00];
        let mut out = Vec::new();
        push_name(&mut out, &name);
        let mut back = Vec::new();
        wide(&out, &mut back);
        assert_eq!(back, name);
    }
}
