//! Reads the file table (MFT) of an NTFS drive straight from the volume. Every thread takes the next piece of the table,
//! reads it and decodes it at once, so decoding never waits for a single thread. Pieces without a single file in use are
//! left out: a table only ever grows, and after much deleting most of it is empty. Needs administrator rights.

use crate::scan::Progress;
use crate::tree::{DIR, HIDDEN, JUNCTION, LINK, NONE, Node, Part, Tree};
use crate::walk::{ioctl, seconds, spins};
use rayon::prelude::*;
use std::fs::{File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use windows_sys::Win32::Foundation::{ERROR_IO_PENDING, GetLastError};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_SYSTEM, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_NO_BUFFERING,
    FILE_FLAG_OVERLAPPED, FILE_READ_ATTRIBUTES, ReadFile,
};
use windows_sys::Win32::System::IO::{GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Ioctl::{
    FSCTL_GET_NTFS_VOLUME_DATA, FSCTL_GET_RETRIEVAL_POINTERS, NTFS_VOLUME_DATA_BUFFER, RETRIEVAL_POINTERS_BUFFER,
    RETRIEVAL_POINTERS_BUFFER_0, STARTING_VCN_INPUT_BUFFER,
};
use windows_sys::Win32::System::Threading::CreateEventW;

/// The record of the root folder.
const ROOT: u64 = 5;
const BAD_CLUSTERS: u64 = 8;
/// The content of a file.
const DATA: u32 = 0x80;
const PIECE: u64 = 4 << 20;
/// Measured on an NVMe and a SATA drive: more reads at once bring nothing (`read_speed`), and a handle for each of 32
/// threads was much slower than one for all.
const THREADS: usize = 8;
/// So many empty blocks of 64 records are read along rather than starting anew behind them.
const GAP: u64 = 2;

/// A run of the table on the drive: (first byte within the table, first byte on the volume, length)
type Run = (u64, u64, u64);

/// Something about a file that stands in a further record.
#[derive(Debug, PartialEq)]
enum More {
    Name { parent: u64, name: Vec<u16> },
    Size(u64),
    Alloc(u64),
}

#[derive(Default)]
struct Piece {
    part: Part,
    /// the record of each node
    records: Vec<u32>,
    more: Vec<(u32, More)>,
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    b.get(at..at + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]]))
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    b.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn u64_at(b: &[u8], at: usize) -> u64 {
    u32_at(b, at) as u64 | (u32_at(b, at + 4) as u64) << 32
}

/// The last two bytes of every sector were swapped for a check value when the record was written; puts them back.
/// False when a sector does not carry the value, as in a record that is being written right now.
fn repair(r: &mut [u8]) -> bool {
    let (at, count) = (u16_at(r, 4) as usize, u16_at(r, 6) as usize);
    if &r[..4] != b"FILE" || count < 2 || at + count * 2 > r.len() || (count - 1) * 512 > r.len() {
        return false;
    }
    let check = [r[at], r[at + 1]];
    for i in 1..count {
        let end = i * 512 - 2;
        if r[end..end + 2] != check {
            return false;
        }
        (r[end], r[end + 1]) = (r[at + i * 2], r[at + i * 2 + 1]);
    }
    true
}

/// The attributes of a record: (type, name, the attribute itself)
fn attributes(r: &[u8]) -> impl Iterator<Item = (u32, &[u8], &[u8])> {
    let end = (u32_at(r, 24) as usize).min(r.len());
    let mut at = u16_at(r, 20) as usize;
    std::iter::from_fn(move || {
        let kind = u32_at(&r[..end], at);
        let len = u32_at(&r[..end], at + 4) as usize;
        if kind == 0 || kind == u32::MAX || len < 24 || at + len > end {
            return None;
        }
        let a = &r[at..at + len];
        at += len;
        let name = a.get(u16_at(a, 10) as usize..).and_then(|n| n.get(..a[9] as usize * 2)).unwrap_or_default();
        Some((kind, name, a))
    })
}

/// The content of an attribute that is kept within the record.
fn content(a: &[u8]) -> &[u8] {
    a.get(u16_at(a, 20) as usize..).and_then(|c| c.get(..u32_at(a, 16) as usize)).unwrap_or_default()
}

/// Name and parent, unless it is only the short 8.3 name.
fn file_name(a: &[u8]) -> Option<(u64, Vec<u16>)> {
    let c = content(a);
    if c.len() < 66 || c[65] == 2 {
        return None;
    }
    let name = c.get(66..66 + c[64] as usize * 2)?;
    Some((u64_at(c, 0) & 0xFFFF_FFFF_FFFF, name.as_chunks().0.iter().map(|&b| u16::from_le_bytes(b)).collect()))
}

/// Size (only of the file's own content) and bytes on the drive (of all its streams).
fn data(name: &[u8], a: &[u8]) -> (Option<u64>, u64) {
    if a[8] == 0 {
        return (name.is_empty().then(|| u32_at(a, 16) as u64), 0);
    }
    // a stream over several records gives its sizes only in the first
    if u64_at(a, 16) != 0 {
        return (None, 0);
    }
    // compressed or sparse: what is really in use stands behind the other sizes
    let packed = u16_at(a, 12) & 0x80FF != 0 && u16_at(a, 32) >= 72;
    (name.is_empty().then(|| u64_at(a, 48)), u64_at(a, if packed { 64 } else { 40 }))
}

impl Piece {
    fn record(&mut self, r: &mut [u8], number: u64) {
        let flags = u16_at(r, 22);
        if flags & 1 == 0 || !repair(r) {
            return;
        }
        let r = &*r;
        let base = u64_at(r, 32) & 0xFFFF_FFFF_FFFF;
        let mut n = Node { parent: NONE, ext: NONE, flags: if flags & 2 != 0 { DIR } else { 0 }, ..Default::default() };
        let mut names = Vec::new();
        // whether the size of the file's own content stands here
        let mut own = false;
        for (kind, name, a) in attributes(r) {
            match kind {
                0x10 => {
                    let c = content(a);
                    n.mtime = seconds(u64_at(c, 8) as i64);
                    let attr = u32_at(c, 32);
                    if attr & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM) != 0 {
                        n.flags |= HIDDEN;
                    }
                }
                0x30 => names.extend(file_name(a)),
                // the list of broken sectors is as large as the drive, but takes up nothing
                DATA if number != BAD_CLUSTERS => {
                    let (size, alloc) = data(name, a);
                    n.alloc += alloc;
                    if let Some(s) = size {
                        n.size += s;
                        own = true;
                    }
                }
                // a reparse point that stands for another place
                0xC0 if u32_at(content(a), 0) & 0x2000_0000 != 0 => n.flags |= JUNCTION,
                _ => {}
            }
        }
        if base != 0 {
            let sums = [own.then_some(More::Size(n.size)), (n.alloc > 0).then_some(More::Alloc(n.alloc))];
            let names = names.into_iter().map(|(parent, name)| More::Name { parent, name });
            self.more.extend(sums.into_iter().flatten().chain(names).map(|m| (base as u32, m)));
            return;
        }
        let mut names = names.into_iter();
        let (parent, name) = names.next().unwrap_or((u64::MAX, Vec::new()));
        n.parent = parent as u32;
        self.add(number as u32, &name, n);
        for (parent, name) in names {
            self.add(number as u32, &name, Node { parent: parent as u32, alloc: 0, flags: n.flags | LINK, ..n });
        }
    }

    fn add(&mut self, record: u32, name: &[u16], n: Node) {
        self.part.add(name, n);
        self.records.push(record);
    }
}

/// Memory at an address the drive can write to directly.
struct Buffer(Vec<u8>, usize);

impl Buffer {
    fn new(len: usize) -> Buffer {
        let v = vec![0; len + 4096];
        let at = v.as_ptr().align_offset(4096);
        Buffer(v, at)
    }

    fn get(&mut self, len: usize) -> &mut [u8] {
        &mut self.0[self.1..self.1 + len]
    }
}

fn open_volume(letter: char) -> std::io::Result<File> {
    OpenOptions::new()
        .read(true)
        .custom_flags(FILE_FLAG_NO_BUFFERING | FILE_FLAG_OVERLAPPED)
        .open(format!(r"\\.\{letter}:"))
}

/// Reads from one handle that other threads read from at the same time.
struct Reader<'a> {
    file: &'a File,
    done: OwnedHandle,
}

impl<'a> Reader<'a> {
    fn new(file: &'a File) -> std::io::Result<Reader<'a>> {
        // SAFETY: takes no pointers that must live on; the handle is checked and owned from here on
        let h = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
        if h.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        // SAFETY: it was made just now, is not null, and nothing else closes it
        Ok(Reader { file, done: unsafe { OwnedHandle::from_raw_handle(h) } })
    }

    fn some(&self, b: &mut [u8], at: u64) -> std::io::Result<usize> {
        let mut o = OVERLAPPED { hEvent: self.done.as_raw_handle(), ..Default::default() };
        o.Anonymous.Anonymous.Offset = at as u32;
        o.Anonymous.Anonymous.OffsetHigh = (at >> 32) as u32;
        let (h, mut n) = (self.file.as_raw_handle(), 0);
        // SAFETY: `b` and `o` live until the read is over, because it is waited for in every case
        unsafe {
            if ReadFile(h, b.as_mut_ptr(), b.len() as u32, std::ptr::null_mut(), &mut o) == 0
                && GetLastError() != ERROR_IO_PENDING
            {
                return Err(std::io::Error::last_os_error());
            }
            if GetOverlappedResult(h, &o, &mut n, 1) == 0 {
                return Err(std::io::Error::last_os_error());
            }
        }
        Ok(n as usize)
    }

    /// At least `len` bytes; `b` may be longer, up to the end of a sector.
    fn read(&self, b: &mut [u8], len: usize, at: u64) -> Result<(), String> {
        let mut have = 0;
        while have < len {
            match self.some(&mut b[have..], at + have as u64) {
                Ok(0) => return Err("the volume ends too early".into()),
                Ok(n) => have += n,
                Err(e) => return Err(e.to_string()),
            }
        }
        Ok(())
    }

    /// The first `len` bytes of what lies in `runs`.
    fn whole(&self, runs: &[Run], len: u64) -> Option<Vec<u8>> {
        let mut out = Vec::new();
        for &(from, at, n) in runs {
            if from != out.len() as u64 {
                return None;
            }
            let n = n.min(len - from);
            let mut b = Buffer::new((n as usize).next_multiple_of(4096));
            let b = b.get((n as usize).next_multiple_of(4096));
            self.read(b, n as usize, at).ok()?;
            out.extend_from_slice(&b[..n as usize]);
            if out.len() as u64 == len {
                return Some(out);
            }
        }
        None
    }

    fn record(&self, runs: &[Run], number: u64, size: u64) -> Option<Vec<u8>> {
        let at = number * size;
        let &(from, disk, _) = runs.iter().find(|r| (r.0..r.0 + r.2).contains(&at))?;
        // whole sectors, which may be larger than a record
        let start = (disk + at - from) / 4096 * 4096;
        let skip = (disk + at - from - start) as usize;
        let mut b = Buffer::new(8192);
        let b = b.get(8192);
        self.read(b, skip + size as usize, start).ok()?;
        let mut r = b[skip..skip + size as usize].to_vec();
        repair(&mut r).then_some(r)
    }

    /// One bit for each record of the table: whether it is in use.
    fn bitmap(&self, runs: &[Run], records: u64, size: u64, cluster: u64) -> Option<Vec<u8>> {
        const BITMAP: u32 = 0xB0;
        let first = self.record(runs, 0, size)?;
        let mut own = runs_from_record(&first, BITMAP, cluster);
        // what does not fit into the first record stands in further ones, which a list names
        if let Some((_, _, a)) = attributes(&first).find(|a| a.0 == 0x20) {
            let list = if a[8] == 0 {
                content(a).to_vec()
            } else {
                // NTFS allows no more; a damaged number would ask for more memory than there is
                let len = Some(u64_at(a, 48)).filter(|&len| len <= 256 << 10)?;
                self.whole(&runs_from_record(&first, 0x20, cluster), len)?
            };
            let mut at = 0;
            while u16_at(&list, at + 4) >= 24 {
                let record = u64_at(&list, at + 16) & 0xFFFF_FFFF_FFFF;
                if u32_at(&list, at) == BITMAP && record != 0 {
                    own.extend(runs_from_record(&self.record(runs, record, size)?, BITMAP, cluster));
                }
                at += u16_at(&list, at + 4) as usize;
            }
        }
        own.sort_unstable();
        self.whole(&own, records.div_ceil(8))
    }
}

/// What is to be read: (place in the table, place on the volume, length). Without a bitmap that is all of it.
fn pieces(runs: &[Run], valid: u64, size: u64, used: Option<&[u8]>) -> Vec<Run> {
    let block = 64 * size;
    let mut parts: Vec<(u64, u64)> = Vec::new();
    match used {
        None => parts.push((0, valid)),
        Some(bits) => {
            for (i, _) in bits.chunks(8).enumerate().filter(|(_, b)| b.iter().any(|&b| b != 0)) {
                let i = i as u64;
                match parts.last_mut() {
                    Some(p) if i * block <= p.1 + GAP * block => p.1 = (i + 1) * block,
                    _ => parts.push((i * block, (i + 1) * block)),
                }
            }
        }
    }
    let mut todo = Vec::new();
    let mut parts = parts.into_iter().peekable();
    for &(from, disk, len) in runs {
        let end = (from + len).min(valid);
        // a part may go on in the next run
        while let Some(&(a, b)) = parts.peek().filter(|p| p.0 < end) {
            let (a, last) = (a.max(from), b.min(end));
            todo.extend((a..last.max(a)).step_by(PIECE as usize).map(|x| (x, disk + x - from, PIECE.min(last - x))));
            if b > end {
                break;
            }
            parts.next();
        }
    }
    todo
}

/// Where the table lies. Windows says it for the file `$MFT`.
fn runs_from_windows(letter: char, cluster: u64) -> Option<Vec<Run>> {
    #[repr(C)]
    struct Answer {
        head: RETRIEVAL_POINTERS_BUFFER,
        more: [RETRIEVAL_POINTERS_BUFFER_0; 4096],
    }
    let f = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(format!(r"{letter}:\$MFT"))
        .ok()?;
    let mut a = Box::new(Answer { head: Default::default(), more: [Default::default(); 4096] });
    // ponytail: 4097 runs in one go; a table in more pieces than that is read folder by folder
    ioctl(&f, FSCTL_GET_RETRIEVAL_POINTERS, &STARTING_VCN_INPUT_BUFFER { StartingVcn: 0 }, &mut *a).ok()?;
    let mut from = a.head.StartingVcn;
    let list = a.head.Extents.iter().chain(&a.more).take(a.head.ExtentCount as usize);
    let runs: Vec<Run> = list
        .map(|e| {
            let run = (from as u64 * cluster, e.Lcn as u64 * cluster, (e.NextVcn - from) as u64 * cluster);
            from = e.NextVcn;
            run
        })
        .collect();
    (!runs.is_empty()).then_some(runs)
}

/// Where an attribute lies whose content is outside of the record. The first record of the table describes the table itself.
fn runs_from_record(r: &[u8], kind: u32, cluster: u64) -> Vec<Run> {
    let mut runs = Vec::new();
    for (_, _, a) in attributes(r).filter(|(k, name, a)| *k == kind && name.is_empty() && a[8] == 1) {
        let (mut at, mut from, mut lcn) = (u16_at(a, 32) as usize, u64_at(a, 16).wrapping_mul(cluster), 0i64);
        while let Some(&head @ 1..) = a.get(at) {
            let (len, off) = ((head & 15) as usize, (head >> 4) as usize);
            let number =
                |at: usize, n: usize| a.get(at..at + n).map(|b| b.iter().rev().fold(0u64, |v, &b| v << 8 | b as u64));
            let (Some(count), Some(step)) = (number(at + 1, len), number(at + 1 + len, off)) else { break };
            if len > 8 || off == 0 || off > 8 {
                break;
            }
            let shift = 64 - 8 * off as u32;
            lcn = lcn.wrapping_add((step << shift) as i64 >> shift);
            let bytes = count.wrapping_mul(cluster);
            runs.push((from, (lcn as u64).wrapping_mul(cluster), bytes));
            from = from.wrapping_add(bytes);
            at += 1 + len + off;
        }
    }
    runs
}

/// The table of a drive, and what of it is to be read.
struct Table {
    volume: File,
    /// bytes of a record
    size: u64,
    /// so many the table has, in use or not
    records: u64,
    todo: Vec<Run>,
}

impl Table {
    fn open(letter: char) -> Result<Table, String> {
        let volume = open_volume(letter).map_err(|e| e.to_string())?;
        let mut v = NTFS_VOLUME_DATA_BUFFER::default();
        ioctl(&volume, FSCTL_GET_NTFS_VOLUME_DATA, &(), &mut v).map_err(|e| e.to_string())?;
        let (cluster, size) = (v.BytesPerCluster as u64, v.BytesPerFileRecordSegment as u64);
        // no NTFS has larger records, and `Reader::record` has room for just these
        if !(512..=4096).contains(&size) || cluster < size || !cluster.is_multiple_of(size) {
            return Err(format!("clusters of {cluster}, records of {size} bytes"));
        }
        let disk = Reader::new(&volume).map_err(|e| e.to_string())?;
        let runs = match runs_from_windows(letter, cluster) {
            Some(r) => r,
            None => {
                let start = [(0, v.MftStartLcn as u64 * cluster, cluster)];
                let first = disk.record(&start, 0, size).ok_or("the first record is damaged")?;
                runs_from_record(&first, DATA, cluster)
            }
        };
        let valid = v.MftValidDataLength as u64;
        if runs.iter().map(|r| r.2).sum::<u64>() < valid {
            return Err("the table is in too many pieces".into());
        }
        let records = valid / size;
        // ponytail: a file created this very second may be missing from the bitmap on the drive, as it may be from the table
        let bits = disk.bitmap(&runs, records, size, cluster);
        let todo = pieces(&runs, valid, size, bits.as_deref());
        drop(disk);
        Ok(Table { volume, size, records, todo })
    }
}

pub fn scan(letter: char, p: &Progress) -> Result<Tree, String> {
    whole(letter, &Table::open(letter)?, p)
}

fn whole(letter: char, t: &Table, p: &Progress) -> Result<Tree, String> {
    let slow = spins(&t.volume).then(|| Mutex::new(()));
    let found = read(&t.volume, &t.todo, t.size, slow.as_ref(), p)?;
    join(found, t.records as usize, format!("{letter}:\\"))
}

fn read(volume: &File, todo: &[Run], size: u64, slow: Option<&Mutex<()>>, p: &Progress) -> Result<Vec<Piece>, String> {
    let next = AtomicUsize::new(0);
    let work = || -> Result<Vec<(usize, Piece)>, String> {
        let disk = Reader::new(volume).map_err(|e| e.to_string())?;
        let mut buf = Buffer::new(PIECE as usize);
        let mut out = Vec::new();
        loop {
            // a drive with a moving head reads piece after piece, one at a time
            let turn = slow.map(|m| m.lock().unwrap_or_else(|e| e.into_inner()));
            let i = next.fetch_add(1, Relaxed);
            let Some(&(from, at, len)) = todo.get(i).filter(|_| !p.stop.load(Relaxed)) else { return Ok(out) };
            let b = buf.get((len as usize).next_multiple_of(4096));
            disk.read(b, len as usize, at)?;
            drop(turn);
            let mut piece = Piece::default();
            for (n, r) in b[..len as usize].chunks_exact_mut(size as usize).enumerate() {
                piece.record(r, from / size + n as u64);
            }
            let dirs = piece.part.nodes.iter().filter(|n| n.is_dir()).count() as u32;
            p.dirs.fetch_add(dirs, Relaxed);
            p.files.fetch_add(piece.part.nodes.len() as u32 - dirs, Relaxed);
            p.bytes.fetch_add(piece.part.nodes.iter().map(|n| n.alloc).sum(), Relaxed);
            p.done.fetch_max(((i + 1) * 1000 / todo.len()) as u32, Relaxed);
            out.push((i, piece));
        }
    };
    let results: Vec<_> = std::thread::scope(|s| {
        let all: Vec<_> = (0..THREADS).map(|_| s.spawn(work)).collect();
        all.into_iter().map(|t| t.join().unwrap_or_else(|_| Err("a thread failed".into()))).collect()
    });
    let mut pieces = Vec::with_capacity(todo.len());
    for r in results {
        pieces.extend(r?);
    }
    if p.stop.load(Relaxed) {
        return Err("stopped".into());
    }
    pieces.sort_unstable_by_key(|p| p.0);
    Ok(pieces.into_iter().map(|p| p.1).collect())
}

/// Brings the pieces together: record numbers become places in the tree.
fn join(mut pieces: Vec<Piece>, records: usize, path: String) -> Result<Tree, String> {
    let more: Vec<_> = pieces.iter_mut().flat_map(|p| std::mem::take(&mut p.more)).collect();
    let mut numbers: Vec<u32> = Vec::with_capacity(pieces.iter().map(|p| p.records.len()).sum());
    let mut parts = Vec::new();
    for p in pieces {
        parts.push((vec![(numbers.len(), 0..p.records.len())], p.part));
        numbers.extend(p.records);
    }
    let mut all = crate::tree::gather(numbers.len(), &mut parts)?;
    let mut place = vec![NONE; records];
    for (i, (&r, _)) in numbers.iter().zip(&all.nodes).enumerate().filter(|(_, (_, n))| !n.is(LINK)) {
        place[r as usize] = i as u32;
    }
    let at = |r: u64| place.get(r as usize).copied().unwrap_or(NONE);
    for (r, m) in more {
        let i = at(r as u64);
        if i != NONE && add_more(&mut all, i as usize, m) {
            numbers.push(r);
        }
    }
    // links know the size of their file only now, and parents are still record numbers
    let sizes: Vec<(usize, u64)> = (0..all.nodes.len())
        .into_par_iter()
        .filter(|&i| all.nodes[i].is(LINK))
        .map(|i| (i, all.nodes[at(numbers[i] as u64) as usize].size))
        .collect();
    for (i, size) in sizes {
        all.nodes[i].size = size;
    }
    let dirs: Vec<bool> = all.nodes.par_iter().map(|n| n.is_dir()).collect();
    all.nodes.par_iter_mut().for_each(|n| {
        let p = at(n.parent as u64);
        n.parent = if p != NONE && dirs[p as usize] { p } else { NONE };
        if n.is_dir() {
            // room of the folder's own index is not counted, as in the way over the folders
            (n.size, n.alloc) = (0, 0);
        }
    });
    match at(ROOT) {
        NONE => Err("no root folder in the table".into()),
        root => Ok(Tree::build(all, root, path)),
    }
}

/// Adds to a file what stands in a further record. True when that made a new node: a further name of the file.
fn add_more(all: &mut Part, i: usize, m: More) -> bool {
    let n = &mut all.nodes[i];
    match m {
        More::Size(s) => n.size = n.size.max(s),
        More::Alloc(a) => n.alloc += a,
        More::Name { parent, name } if n.parent == NONE => {
            n.parent = parent as u32;
            all.set_name(i, &name);
        }
        More::Name { parent, name } => {
            let link = Node { parent: parent as u32, alloc: 0, flags: n.flags | LINK, ..*n };
            all.add(&name, link);
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Rec(Vec<u8>);

    impl Rec {
        fn new(flags: u16, base: u64) -> Rec {
            let mut r = vec![0; 1024];
            r[..4].copy_from_slice(b"FILE");
            r[4] = 48;
            r[6] = 3;
            r[20] = 56;
            r[22..24].copy_from_slice(&flags.to_le_bytes());
            r[32..40].copy_from_slice(&base.to_le_bytes());
            r[24..28].copy_from_slice(&56u32.to_le_bytes());
            Rec(r)
        }

        fn attr(mut self, kind: u32, body: &[u8]) -> Rec {
            let at = u32_at(&self.0, 24) as usize;
            let len = (8 + body.len()).next_multiple_of(8);
            self.0[at..at + 4].copy_from_slice(&kind.to_le_bytes());
            self.0[at + 4..at + 8].copy_from_slice(&(len as u32).to_le_bytes());
            self.0[at + 8..at + 8 + body.len()].copy_from_slice(body);
            self.0[24..28].copy_from_slice(&((at + len) as u32).to_le_bytes());
            self
        }

        fn resident(self, kind: u32, c: &[u8]) -> Rec {
            let mut b = vec![0; 16];
            b[8..12].copy_from_slice(&(c.len() as u32).to_le_bytes());
            b[12] = 24;
            b.extend(c);
            self.attr(kind, &b)
        }

        fn name(self, parent: u64, name: &str, space: u8) -> Rec {
            let mut c = vec![0; 66];
            c[..8].copy_from_slice(&(parent | 7 << 48).to_le_bytes());
            c[64] = name.encode_utf16().count() as u8;
            c[65] = space;
            c.extend(name.encode_utf16().flat_map(|c| c.to_le_bytes()));
            self.resident(0x30, &c)
        }

        /// Content outside of the record: `stream` empty for the file itself, `packed` for what is really in use.
        fn data(self, stream: &str, size: u64, alloc: u64, packed: Option<u64>, runs: &[u8]) -> Rec {
            let head = if packed.is_some() { 72 } else { 64 };
            let mut b = vec![0; head - 8];
            b[0] = 1;
            b[1] = stream.len() as u8;
            b[2] = head as u8;
            b[4] = packed.is_some() as u8;
            b[24] = (head + stream.len() * 2) as u8;
            b[32..40].copy_from_slice(&alloc.to_le_bytes());
            b[40..48].copy_from_slice(&size.to_le_bytes());
            if let Some(p) = packed {
                b[56..64].copy_from_slice(&p.to_le_bytes());
            }
            b.extend(stream.encode_utf16().flat_map(|c| c.to_le_bytes()));
            b.extend(runs);
            self.attr(0x80, &b)
        }

        /// As it lies on the drive, with the check values in its sectors.
        fn done(mut self) -> Vec<u8> {
            let r = &mut self.0;
            (r[48], r[49]) = (0xAB, 0xCD);
            for i in 1..3 {
                (r[48 + i * 2], r[49 + i * 2]) = (r[i * 512 - 2], r[i * 512 - 1]);
                (r[i * 512 - 2], r[i * 512 - 1]) = (0xAB, 0xCD);
            }
            self.0
        }
    }

    fn table() -> Vec<Vec<u8>> {
        let mut t = vec![vec![0; 1024]; 5];
        t.push(Rec::new(3, 0).name(5, ".", 3).done());
        t.push(Rec::new(3, 0).name(5, "Ordner", 3).done());
        // long and short name are one file
        t.push(
            Rec::new(1, 0)
                .name(6, "GROSSE~1.TXT", 2)
                .name(6, "große datei.txt", 1)
                .data("", 5000, 8192, None, &[])
                .done(),
        );
        // deleted
        t.push(Rec::new(0, 0).name(5, "weg", 0).done());
        // two names, compressed, and a second stream; the rest of it stands in record 10
        t.push(
            Rec::new(1, 0)
                .name(5, "eins", 0)
                .name(6, "zwei", 0)
                .data("", 9000, 12288, Some(4096), &[])
                .data("extra", 1, 4096, None, &[])
                .done(),
        );
        t.push(Rec::new(1, 9 | 3 << 48).name(6, "drei", 0).data("", 9000, 12288, Some(100), &[]).done());
        t.push(Rec::new(1, 0).name(5, "winzig", 0).resident(0x80, b"hallo").done());
        // a record that is just being written
        let mut torn = Rec::new(1, 0).name(5, "halb", 0).done();
        torn[1023] = 0;
        t.push(torn);
        t
    }

    #[test]
    fn records_become_a_tree() {
        // on a real file, so that the reading is part of the test
        let file = std::env::temp_dir().join(format!("platzwart-mft-{}", std::process::id()));
        let t = table();
        let (a, b): (Vec<u8>, Vec<u8>) = (t[..7].concat(), t[7..].concat());
        let mut disk = vec![0; 32768];
        disk[8192..8192 + a.len()].copy_from_slice(&a);
        disk[20480..20480 + b.len()].copy_from_slice(&b);
        std::fs::write(&file, &disk).unwrap();
        let runs = [(0, 8192, a.len() as u64), (a.len() as u64, 20480, b.len() as u64)];
        // records 5 to 12, as the bitmap says; everything is read all the same, the table is so short
        for (slow, used) in [(None, None), (Some(Mutex::new(())), Some(&[0xE0, 0x1F][..]))] {
            let p = Progress::default();
            let n = t.len();
            let disk = File::open(&file).unwrap();
            let todo = pieces(&runs, n as u64 * 1024, 1024, used);
            let pieces = read(&disk, &todo, 1024, slow.as_ref(), &p).unwrap();
            assert_eq!(p.done.into_inner(), 1000);
            let tree = join(pieces, n, "C:\\".into()).unwrap();
            let root = tree.node(tree.root);
            assert_eq!((root.files, root.dirs), (5, 1));
            // große datei 8192 + eins (4096 + 4096 + 100), its other names count nothing
            assert_eq!(root.alloc, 8192 + 8292);
            let get = |name: &str| *tree.node(tree.files().find_any(|&f| tree.name(f) == name).unwrap());
            assert_eq!((get("große datei.txt").size, get("winzig").size, get("winzig").alloc), (5000, 5, 0));
            assert_eq!((get("eins").size, get("zwei").size, get("drei").size), (9000, 9000, 9000));
            assert!(get("zwei").is(LINK) && get("drei").is(LINK) && get("zwei").alloc == 0);
            let zwei = tree.files().find_any(|&f| tree.name(f) == "zwei").unwrap();
            assert_eq!(tree.path_of(zwei), std::path::PathBuf::from("C:\\Ordner\\zwei"));
        }
        std::fs::remove_file(&file).unwrap();
    }

    /// How the table lies on the drives in DRIVES (as in `CF`), and how fast it can be read with so many reads at once.
    #[test]
    #[ignore = "a measurement, needs administrator rights"]
    fn read_speed() {
        for letter in std::env::var("DRIVES").unwrap_or_default().chars() {
            let since = std::time::Instant::now();
            let volume = open_volume(letter).unwrap();
            println!("{letter}: opened in {:?}", since.elapsed());
            let mut v = NTFS_VOLUME_DATA_BUFFER::default();
            ioctl(&volume, FSCTL_GET_NTFS_VOLUME_DATA, &(), &mut v).unwrap();
            let (cluster, size, valid) =
                (v.BytesPerCluster as u64, v.BytesPerFileRecordSegment as u64, v.MftValidDataLength as u64);
            let runs = runs_from_windows(letter, cluster).unwrap();
            let used = Reader::new(&volume).unwrap().bitmap(&runs, valid / size, size, cluster);
            let bits = used.iter().flatten().map(|b| b.count_ones() as u64).sum::<u64>();
            let todo = pieces(&runs, valid, size, used.as_deref());
            let mb = |t: &[Run]| t.iter().map(|t| t.2).sum::<u64>() >> 20;
            println!(
                "{letter}: {} MB in {} runs, bitmap {}, {bits} records in use, to read: {} MB in {} pieces",
                valid >> 20,
                runs.len(),
                used.is_some(),
                mb(&todo),
                todo.len()
            );
            // each number gets pieces from all over the table, so that all have the same task and nothing comes from memory
            let ways = [1, 2, 4, 8, 16, 32];
            let skip = (mb(&todo) as usize / (ways.len() * 400)).max(1);
            for (n, threads) in ways.into_iter().enumerate() {
                let mine: Vec<Run> = todo.iter().skip(n).step_by(ways.len() * skip).copied().collect();
                let (next, since) = (AtomicUsize::new(0), std::time::Instant::now());
                let work = || {
                    let (r, mut b) = (Reader::new(&volume).unwrap(), Buffer::new(PIECE as usize));
                    while let Some(&(_, at, len)) = mine.get(next.fetch_add(1, Relaxed)) {
                        r.read(b.get((len as usize).next_multiple_of(4096)), len as usize, at).unwrap();
                    }
                };
                std::thread::scope(|s| (0..threads).for_each(|_| _ = s.spawn(work)));
                println!(
                    "{letter}: {threads} at once: {} MB in {} reads, {:.0} MB/s",
                    mb(&mine),
                    mine.len(),
                    mb(&mine) as f64 / since.elapsed().as_secs_f64()
                );
            }
        }
    }

    /// The table against the folders on the drives in DRIVES (as in `CF`). The table never comes from the memory of
    /// Windows, the folders do from the second time on: `cargo test --release table_or_folders -- --ignored --nocapture`
    #[test]
    #[ignore = "a measurement, needs administrator rights"]
    fn table_or_folders() {
        for letter in std::env::var("DRIVES").unwrap_or_default().chars() {
            let since = std::time::Instant::now();
            let t = Table::open(letter).unwrap();
            let (opened, p) = (since.elapsed().as_millis(), Progress::default());
            let tree = whole(letter, &t, &p).unwrap();
            let table = since.elapsed().as_millis();
            let found = |t: &Tree| (t.node(t.root).files, t.node(t.root).dirs, t.node(t.root).alloc >> 20);
            println!(
                "{letter}: spins {}, table {} MB, to read {} MB in {} pieces, opened {opened} ms",
                spins(&t.volume),
                (t.records * t.size) >> 20,
                t.todo.iter().map(|t| t.2).sum::<u64>() >> 20,
                t.todo.len()
            );
            println!("{letter}: table   {table} ms, (files, folders, MB) {:?}", found(&tree));
            drop(tree);
            for _ in 0..2 {
                let since = std::time::Instant::now();
                let tree = crate::scan::scan(&format!("{letter}:\\"), false, &Progress::default()).unwrap().0;
                println!(
                    "{letter}: folders {} ms, (files, folders, MB) {:?}",
                    since.elapsed().as_millis(),
                    found(&tree)
                );
            }
        }
    }

    #[test]
    fn empty_parts_of_the_table_are_left_out() {
        const K: u64 = 1024;
        // 64 blocks in two runs; in use: block 0, 2 (too near to leave out 1), 31 and 32 (across the runs), 60
        let runs = [(0, 1 << 30, 32 * 64 * K), (32 * 64 * K, 1 << 20, 32 * 64 * K)];
        let mut bits = vec![0u8; 64 * 8];
        for b in [0, 2, 31, 32, 60] {
            bits[b * 8 + 7] = 1;
        }
        let valid = 60 * 64 * K + 8 * K;
        let got = pieces(&runs, valid, K, Some(&bits));
        let block = 64 * K;
        assert_eq!(
            got,
            [
                (0, 1 << 30, 3 * block),
                (31 * block, (1 << 30) + 31 * block, block),
                (32 * block, 1 << 20, block),
                (60 * block, (1 << 20) + 28 * block, 8 * K)
            ]
        );
        assert_eq!(pieces(&runs, valid, K, None).iter().map(|p| p.2).sum::<u64>(), valid);
    }

    #[test]
    fn the_bitmap_is_found() {
        // the bitmap attribute (one cluster at cluster 3) stands in record 1, which the list in record 0 names
        let mut entry = vec![0; 32];
        entry[..4].copy_from_slice(&0xB0u32.to_le_bytes());
        entry[4] = 32;
        entry[16] = 1;
        let mut outside = vec![0; 56];
        (outside[0], outside[24]) = (1, 64);
        outside.extend([0x11, 1, 3, 0]);
        let mut disk =
            [Rec::new(1, 0).resident(0x20, &entry).done(), Rec::new(1, 0).attr(0xB0, &outside).done()].concat();
        disk.resize(16384, 0);
        disk[3 * 4096] = 0b11;
        let file = std::env::temp_dir().join(format!("platzwart-bits-{}", std::process::id()));
        std::fs::write(&file, &disk).unwrap();
        let f = File::open(&file).unwrap();
        let runs = [(0, 0, 8192)];
        assert_eq!(Reader::new(&f).unwrap().bitmap(&runs, 8, 1024, 4096), Some(vec![0b11]));
        // a list that claims to be larger than any memory: 0x7FFFFFFF clusters
        outside.truncate(56);
        outside[40..48].copy_from_slice(&(1u64 << 42).to_le_bytes());
        outside.extend([0x14, 0xFF, 0xFF, 0xFF, 0x7F, 3, 0]);
        disk[..1024].copy_from_slice(&Rec::new(1, 0).attr(0x20, &outside).done());
        std::fs::write(&file, &disk).unwrap();
        assert_eq!(Reader::new(&f).unwrap().bitmap(&runs, 8, 1024, 4096), None);
        drop(f);
        std::fs::remove_file(&file).unwrap();
    }

    /// How long the steps after reading take: `cargo test --release speed -- --ignored --nocapture`
    #[test]
    #[ignore = "a measurement"]
    fn speed() {
        const N: usize = 2_600_000;
        let mut t: Vec<Vec<u8>> = table()[..6].to_vec();
        t.resize(16, vec![0; 1024]);
        // every fifth is a folder; parents lie anywhere before, as on a drive in use
        t.par_extend((16..N).into_par_iter().map(|i| {
            let dice = (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 20;
            let parent = if i < 40 { 5 } else { 20 + dice % (i as u64 - 20) / 5 * 5 };
            let r = Rec::new(if i % 5 == 0 { 3 } else { 1 }, 0).name(
                parent,
                &format!("datei nummer {i}.e{}", dice % 300),
                3,
            );
            if i % 5 == 0 {
                r.done()
            } else {
                r.data("", dice % 100_000, (dice % 100_000).next_multiple_of(4096), None, &[]).done()
            }
        }));
        let since = std::time::Instant::now();
        let decode = |(p, c): (usize, &mut [Vec<u8>])| {
            let mut piece = Piece::default();
            c.iter_mut().enumerate().for_each(|(i, r)| piece.record(r, (p * 4096 + i) as u64));
            piece
        };
        let pieces: Vec<Piece> = t.par_chunks_mut(4096).enumerate().map(decode).collect();
        let decoded = since.elapsed();
        let tree = join(pieces, N, "C:\\".into()).unwrap();
        println!("decode {decoded:?}, join {:?}, {} files", since.elapsed() - decoded, tree.node(tree.root).files);
    }

    #[test]
    fn runs_of_the_table() {
        // 0x21: one byte length, two bytes offset; the second goes back by 16 clusters
        let mut r = Rec::new(1, 0).data("", 0, 0, None, &[0x21, 0x10, 0x00, 0x01, 0x11, 0x08, 0xF0, 0]).done();
        assert!(repair(&mut r));
        assert_eq!(
            runs_from_record(&r, DATA, 4096),
            [(0, 0x100 * 4096, 0x10 * 4096), (0x10 * 4096, 0xF0 * 4096, 8 * 4096)]
        );
    }

    #[test]
    fn damaged_records_do_no_harm() {
        let whole = Rec::new(1, 0).name(5, "a", 0).data("", 1, 1, None, &[]).done();
        for i in 0..200 {
            for v in [0, 1, 0x7F, 0xFF] {
                let mut r = whole.clone();
                r[i] = v;
                Piece::default().record(&mut r, 9);
                runs_from_record(&r, DATA, 4096);
            }
        }
    }
}
