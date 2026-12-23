//! Reads a drive or folder. Whole NTFS drives come from their file table (`mft`), everything else folder by folder,
//! with as many threads as the processor has.

use crate::mft;
use crate::tree::{self, DENIED, DIR, HIDDEN, JUNCTION, Node, Part, Tree};
use std::cell::RefCell;
use std::fs::{File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use windows_sys::Wdk::Foundation::OBJECT_ATTRIBUTES;
use windows_sys::Wdk::Storage::FileSystem::{
    FILE_COMPRESSION_INFORMATION, FILE_DIRECTORY_FILE, FILE_FULL_DIR_INFORMATION, FILE_OPEN,
    FILE_OPEN_FOR_BACKUP_INTENT, FILE_OPEN_REPARSE_POINT, FILE_SYNCHRONOUS_IO_NONALERT, FileCompressionInformation,
    FileFullDirectoryInformation, NtCreateFile, NtQueryDirectoryFile, NtQueryInformationFile,
};
use windows_sys::Win32::Foundation::{
    ERROR_IO_PENDING, GetLastError, STATUS_NO_MORE_FILES, STATUS_NO_SUCH_FILE, STATUS_SUCCESS, UNICODE_STRING,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_COMPRESSED, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_REPARSE_POINT,
    FILE_ATTRIBUTE_SPARSE_FILE, FILE_ATTRIBUTE_SYSTEM, FILE_FLAG_BACKUP_SEMANTICS, FILE_LIST_DIRECTORY,
    FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, GetDiskFreeSpaceW,
    GetVolumeInformationW, SYNCHRONIZE,
};
use windows_sys::Win32::System::IO::{DeviceIoControl, GetOverlappedResult, IO_STATUS_BLOCK, OVERLAPPED};
use windows_sys::Win32::System::Ioctl::{
    DEVICE_SEEK_PENALTY_DESCRIPTOR, IOCTL_STORAGE_QUERY_PROPERTY, PropertyStandardQuery, STORAGE_PROPERTY_QUERY,
    StorageDeviceSeekPenaltyProperty,
};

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
    Table,
    Folders,
}

/// `C:\` for a whole drive.
pub fn is_drive(path: &str) -> bool {
    let b = path.as_bytes();
    (b.len() == 2 || b.len() == 3 && b[2] == b'\\') && b[1] == b':' && b[0].is_ascii_alphabetic()
}

/// The path as Windows takes it without its limit of 260 characters.
pub fn long_path(path: &Path) -> std::path::PathBuf {
    let s = path.as_os_str().to_string_lossy();
    if s.starts_with(r"\\?\") {
        path.into()
    } else if let Some(share) = s.strip_prefix(r"\\") {
        format!(r"\\?\UNC\{share}").into()
    } else {
        let mut p = std::ffi::OsString::from(r"\\?\");
        p.push(path);
        p.into()
    }
}

pub fn scan(path: &str, table: bool, p: &Progress) -> Result<(Tree, Way), String> {
    if table && is_drive(path) {
        match mft::scan(path.as_bytes()[0] as char, p) {
            Ok(t) if believable(t.node(t.root).alloc, crate::sys::space(path)) => return Ok((t, Way::Table)),
            // found too much or too little: then something was read wrongly
            Ok(_) => eprintln!("file table: does not match the used space"),
            Err(e) if p.stop.load(Relaxed) => return Err(e),
            // whatever the table does not give, the folders do
            Err(e) => eprintln!("file table: {e}"),
        }
    }
    folders(path, p).map(|t| (t, Way::Folders))
}

/// Whether what was found fits what Windows says is used. A tenth and 2 GB are left for what no file names.
fn believable(found: u64, space: Option<(u64, u64)>) -> bool {
    space.is_none_or(|(total, free)| {
        let used = total.saturating_sub(free);
        found.abs_diff(used) <= used / 10 + (2 << 30)
    })
}

/// From the time of Windows (100 ns since 1601) to seconds since 1970.
pub fn seconds(filetime: i64) -> u32 {
    (filetime / 10_000_000 - 11_644_473_600).clamp(0, u32::MAX as i64) as u32
}

/// Whether the drive has a head that must move: there, parallel reading only makes it slower.
pub fn spins(volume: &File) -> bool {
    let q = STORAGE_PROPERTY_QUERY {
        PropertyId: StorageDeviceSeekPenaltyProperty,
        QueryType: PropertyStandardQuery,
        ..Default::default()
    };
    let mut d = DEVICE_SEEK_PENALTY_DESCRIPTOR::default();
    ioctl(volume, IOCTL_STORAGE_QUERY_PROPERTY, &q, &mut d).is_ok() && d.IncursSeekPenalty
}

/// `f` may be opened for overlapped reading, but nothing else may be going on with it.
pub fn ioctl<I, O>(f: &File, code: u32, input: &I, output: &mut O) -> std::io::Result<u32> {
    let (mut n, mut o) = (0, OVERLAPPED::default());
    // SAFETY: the pointers come from references, with the sizes of what they point to, and the end is waited for
    let ok = unsafe {
        let ok = DeviceIoControl(
            f.as_raw_handle(),
            code,
            (input as *const I).cast(),
            size_of::<I>() as u32,
            (output as *mut O).cast(),
            size_of::<O>() as u32,
            &mut n,
            &mut o,
        );
        if ok == 0 && GetLastError() == ERROR_IO_PENDING {
            GetOverlappedResult(f.as_raw_handle(), &o, &mut n, 1)
        } else {
            ok
        }
    };
    if ok == 0 { Err(std::io::Error::last_os_error()) } else { Ok(n) }
}

/// File system and bytes per cluster of the volume a path lies on.
fn volume_of(path: &str) -> (bool, u64) {
    let root: Vec<u16> = match path.get(..2) {
        Some(d) if d.ends_with(':') => format!("{d}\\"),
        _ => return (false, 4096),
    }
    .encode_utf16()
    .chain([0])
    .collect();
    let mut name = [0u16; 32];
    let (mut a, mut b, mut c, mut d) = (0, 0, 0, 0);
    // SAFETY: the texts end with 0, all buffers live through the calls
    unsafe {
        let none = std::ptr::null_mut();
        let ok = GetVolumeInformationW(
            root.as_ptr(),
            std::ptr::null_mut(),
            0,
            none,
            none,
            none,
            name.as_mut_ptr(),
            name.len() as u32,
        );
        let cluster = if GetDiskFreeSpaceW(root.as_ptr(), &mut a, &mut b, &mut c, &mut d) != 0 {
            a as u64 * b as u64
        } else {
            4096
        };
        (ok != 0 && name.starts_with(&"NTFS\0".encode_utf16().collect::<Vec<_>>()), cluster.max(512))
    }
}

/// What one thread has collected.
#[derive(Default)]
struct Local {
    part: Part,
    /// (place in the whole, place in `part`)
    blocks: Vec<tree::Block>,
    denied: Vec<u32>,
}

struct Walk<'a> {
    p: &'a Progress,
    next: AtomicU32,
    locals: Vec<Mutex<Local>>,
    ntfs: bool,
    cluster: u64,
}

const BUFFER: usize = 64 << 10;

thread_local! {
    // u64: the entries want to be aligned to eight bytes
    static BUF: RefCell<Vec<u64>> = RefCell::new(vec![0; BUFFER / 8]);
}

fn folders(path: &str, p: &Progress) -> Result<Tree, String> {
    let open = OpenOptions::new()
        .access_mode(FILE_LIST_DIRECTORY | SYNCHRONIZE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(long_path(Path::new(path)))
        .map_err(|e| e.to_string())?;
    let (ntfs, cluster) = volume_of(path);
    let spinning = path
        .get(..2)
        .is_some_and(|d| OpenOptions::new().access_mode(0).open(format!(r"\\.\{d}")).is_ok_and(|v| spins(&v)));
    let cpus = std::thread::available_parallelism().map_or(8, |n| n.get());
    let threads = if spinning { 4 } else { cpus.clamp(4, 64) };
    let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().map_err(|e| e.to_string())?;
    let w =
        Walk { p, next: AtomicU32::new(1), locals: (0..threads).map(|_| Default::default()).collect(), ntfs, cluster };
    pool.scope(|s| s.spawn(|s| w.list(s, OwnedHandle::from(open), 0)));
    drop(pool);
    if p.stop.load(Relaxed) {
        return Err("stopped".into());
    }
    let mut parts = Vec::new();
    let mut denied = Vec::new();
    for l in w.locals {
        let l = l.into_inner().unwrap_or_else(|e| e.into_inner());
        denied.extend(l.denied);
        parts.push((l.blocks, l.part));
    }
    let mut all = tree::gather(w.next.into_inner() as usize, parts);
    all.nodes[0].flags = DIR;
    for d in denied {
        all.nodes[d as usize].flags |= DENIED;
    }
    Ok(Tree::build(all, 0, path.into()))
}

impl<'a> Walk<'a> {
    fn list<'s>(&'s self, s: &rayon::Scope<'s>, dir: OwnedHandle, id: u32) {
        if self.p.stop.load(Relaxed) {
            return;
        }
        let me = rayon::current_thread_index().unwrap_or(0);
        let mut l = self.locals[me].lock().unwrap_or_else(|e| e.into_inner());
        let start = l.part.nodes.len();
        let mut below: Vec<(u32, Vec<u16>)> = Vec::new();
        let mut packed: Vec<(usize, Vec<u16>)> = Vec::new();
        let mut bytes = 0;
        let read = BUF.with_borrow_mut(|buf| {
            each_entry(&dir, buf, |e, name| {
                if matches!(name, [46] | [46, 46]) {
                    return;
                }
                let n = self.node(e, id);
                if n.is_dir() && !n.is(JUNCTION) {
                    below.push(((l.part.nodes.len() - start) as u32, name.to_vec()));
                }
                if self.is_packed(e) {
                    packed.push((l.part.nodes.len(), name.to_vec()));
                }
                bytes += n.alloc;
                l.part.add(name, n);
            })
        });
        for (at, name) in packed {
            let n = &mut l.part.nodes[at];
            let real =
                open_below(&dir, &name, FILE_READ_ATTRIBUTES, 0).and_then(|f| packed_size(&f)).unwrap_or(n.alloc);
            bytes = bytes - n.alloc + real;
            n.alloc = real;
        }
        l.denied.extend((!read).then_some(id));
        let count = l.part.nodes.len() - start;
        if count == 0 {
            return;
        }
        let first = self.next.fetch_add(count as u32, Relaxed);
        l.blocks.push((first as usize, start..start + count));
        drop(l);
        self.p.files.fetch_add((count - below.len()) as u32, Relaxed);
        self.p.dirs.fetch_add(below.len() as u32, Relaxed);
        self.p.bytes.fetch_add(bytes, Relaxed);
        if below.is_empty() {
            return;
        }
        let dir = Arc::new(dir);
        for (at, name) in below {
            let dir = dir.clone();
            s.spawn(move |s| self.enter(s, dir, &name, first + at));
        }
    }

    /// A file for which the list does not say what it really takes up.
    fn is_packed(&self, e: &FILE_FULL_DIR_INFORMATION) -> bool {
        let kind =
            e.FileAttributes & (FILE_ATTRIBUTE_DIRECTORY | FILE_ATTRIBUTE_COMPRESSED | FILE_ATTRIBUTE_SPARSE_FILE);
        self.ntfs && kind != 0 && kind & FILE_ATTRIBUTE_DIRECTORY == 0
    }

    fn enter<'s>(&'s self, s: &rayon::Scope<'s>, dir: Arc<OwnedHandle>, name: &[u16], id: u32) {
        if self.p.stop.load(Relaxed) {
            return;
        }
        // opened from its parent, Windows need not follow the whole path each time
        let sub = open_below(
            &dir,
            name,
            FILE_LIST_DIRECTORY | SYNCHRONIZE,
            FILE_DIRECTORY_FILE | FILE_SYNCHRONOUS_IO_NONALERT,
        );
        drop(dir);
        if let Some(sub) = sub {
            return self.list(s, sub, id);
        }
        let me = rayon::current_thread_index().unwrap_or(0);
        self.locals[me].lock().unwrap_or_else(|e| e.into_inner()).denied.push(id);
    }

    /// What Windows says about an entry of the folder `parent`.
    fn node(&self, e: &FILE_FULL_DIR_INFORMATION, parent: u32) -> Node {
        let mut n = Node { parent, mtime: seconds(e.LastWriteTime), ..Default::default() };
        if e.FileAttributes & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM) != 0 {
            n.flags |= HIDDEN;
        }
        // EaSize holds the kind of a reparse point; bit 29 says that it stands for another place
        if e.FileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 && e.EaSize & 0x2000_0000 != 0 {
            n.flags |= JUNCTION;
        }
        if e.FileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0 {
            n.flags |= DIR;
            return n;
        }
        (n.size, n.alloc) = (e.EndOfFile.max(0) as u64, e.AllocationSize.max(0) as u64);
        // tiny files lie within the file table and take up nothing of their own
        if self.ntfs && n.alloc < 4096 && !n.alloc.is_multiple_of(self.cluster) {
            n.alloc = 0;
        }
        n
    }
}

fn open_below(dir: &OwnedHandle, name: &[u16], access: u32, options: u32) -> Option<OwnedHandle> {
    let len = (name.len() * 2) as u16;
    let text = UNICODE_STRING { Length: len, MaximumLength: len, Buffer: name.as_ptr().cast_mut() };
    let what = OBJECT_ATTRIBUTES {
        Length: size_of::<OBJECT_ATTRIBUTES>() as u32,
        RootDirectory: dir.as_raw_handle(),
        ObjectName: &text,
        // names that differ only in case are possible: take exactly the one that was listed
        Attributes: 0,
        SecurityDescriptor: std::ptr::null(),
        SecurityQualityOfService: std::ptr::null(),
    };
    let (mut h, mut io) = (std::ptr::null_mut(), IO_STATUS_BLOCK::default());
    // SAFETY: everything pointed to lives until the call returns; the handle is owned from here on
    unsafe {
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
        let options = options | FILE_OPEN_FOR_BACKUP_INTENT | FILE_OPEN_REPARSE_POINT;
        let r = NtCreateFile(
            &mut h,
            access,
            &what,
            &mut io,
            std::ptr::null(),
            0,
            share,
            FILE_OPEN,
            options,
            std::ptr::null(),
            0,
        );
        (r >= 0).then(|| OwnedHandle::from_raw_handle(h))
    }
}

/// What a compressed or sparse file really takes up.
fn packed_size(f: &OwnedHandle) -> Option<u64> {
    let (mut c, mut io) = (FILE_COMPRESSION_INFORMATION::default(), IO_STATUS_BLOCK::default());
    // SAFETY: the buffer has the size given
    let r = unsafe {
        let len = size_of::<FILE_COMPRESSION_INFORMATION>() as u32;
        NtQueryInformationFile(f.as_raw_handle(), &mut io, (&raw mut c).cast(), len, FileCompressionInformation)
    };
    (r >= 0).then_some(c.CompressedFileSize.max(0) as u64)
}

/// False when the folder cannot be read.
fn each_entry(dir: &OwnedHandle, buf: &mut [u64], mut f: impl FnMut(&FILE_FULL_DIR_INFORMATION, &[u16])) -> bool {
    let len = size_of_val(buf);
    let mut first = true;
    loop {
        let mut io = IO_STATUS_BLOCK::default();
        // SAFETY: `buf` is aligned to 8 bytes and `len` long
        let r = unsafe {
            NtQueryDirectoryFile(
                dir.as_raw_handle(),
                std::ptr::null_mut(),
                None,
                std::ptr::null(),
                &mut io,
                buf.as_mut_ptr().cast(),
                len as u32,
                FileFullDirectoryInformation,
                false,
                std::ptr::null(),
                false,
            )
        };
        if r != STATUS_SUCCESS || io.Information == 0 {
            return !first || r == STATUS_NO_MORE_FILES || r == STATUS_NO_SUCH_FILE;
        }
        first = false;
        let base = buf.as_ptr().cast::<u8>();
        let mut at = 0;
        loop {
            // SAFETY: Windows filled `io.Information` bytes with a chain of such entries, each followed by its name
            let (e, name) = unsafe {
                let e = &*base.add(at).cast::<FILE_FULL_DIR_INFORMATION>();
                (e, std::slice::from_raw_parts((&raw const e.FileName).cast::<u16>(), e.FileNameLength as usize / 2))
            };
            f(e, name);
            if e.NextEntryOffset == 0 {
                break;
            }
            at += e.NextEntryOffset as usize;
        }
        // Asked until Windows says that there is no more: a buffer that is not full does not mean the end.
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rayon::iter::ParallelIterator;

    #[test]
    fn only_believable_sums() {
        const T: u64 = 1 << 40;
        assert!(believable(T / 2, Some((T, T / 2))) && believable(1, None) && believable(0, Some((1 << 30, 1 << 29))));
        assert!(!believable(T / 4, Some((T, T / 2))) && !believable(T, Some((T, T / 2))));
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

    #[test]
    fn drives() {
        assert!(is_drive("C:\\") && is_drive("d:") && !is_drive("C:\\Windows") && !is_drive("\\\\a") && !is_drive(""));
        assert_eq!(long_path(Path::new(r"\\nas\x")), Path::new(r"\\?\UNC\nas\x"));
    }
}
