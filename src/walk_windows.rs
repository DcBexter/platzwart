//! Reads folder by folder under Windows, with several threads.

use crate::scan::Progress;
use crate::text::reason;
use crate::tree::{self, DENIED, DIR, HIDDEN, JUNCTION, Node, Part, Tree};
use std::cell::RefCell;
use std::fs::{File, OpenOptions};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use windows_sys::Wdk::Foundation::OBJECT_ATTRIBUTES;
use windows_sys::Wdk::Storage::FileSystem::{
    FILE_COMPRESSION_INFORMATION, FILE_DIRECTORY_FILE, FILE_ID_FULL_DIR_INFORMATION, FILE_OPEN,
    FILE_OPEN_FOR_BACKUP_INTENT, FILE_OPEN_REPARSE_POINT, FILE_SYNCHRONOUS_IO_NONALERT, FileCompressionInformation,
    FileIdFullDirectoryInformation, NtCreateFile, NtQueryDirectoryFile, NtQueryInformationFile,
};
use windows_sys::Win32::Foundation::{
    ERROR_IO_PENDING, GetLastError, STATUS_NO_MORE_FILES, STATUS_NO_SUCH_FILE, STATUS_SUCCESS, UNICODE_STRING,
};
use windows_sys::Win32::Security::{
    AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_BACKUP_NAME, SE_PRIVILEGE_ENABLED,
    TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES,
};
use windows_sys::Win32::Storage::FileSystem::{
    BusTypeNvme, FILE_ATTRIBUTE_COMPRESSED, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_HIDDEN,
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_ATTRIBUTE_SPARSE_FILE, FILE_ATTRIBUTE_SYSTEM, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, GetDiskFreeSpaceW,
    GetDriveTypeW, GetVolumeInformationW, SYNCHRONIZE,
};
use windows_sys::Win32::System::IO::{DeviceIoControl, GetOverlappedResult, IO_STATUS_BLOCK, OVERLAPPED};
use windows_sys::Win32::System::Ioctl::{
    DEVICE_SEEK_PENALTY_DESCRIPTOR, IOCTL_STORAGE_QUERY_PROPERTY, PropertyStandardQuery, STORAGE_DEVICE_DESCRIPTOR,
    STORAGE_PROPERTY_QUERY, StorageDeviceProperty, StorageDeviceSeekPenaltyProperty,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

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

/// The drive a path lies on, open only for questions about it, which takes no rights.
fn drive_of(path: &str) -> Option<File> {
    OpenOptions::new().access_mode(0).open(format!(r"\\.\{}", path.get(..2)?)).ok()
}

/// The same for the drive a path lies on.
pub fn spinning(path: &str) -> bool {
    drive_of(path).is_some_and(|v| spins(&v))
}

/// Whether the drive a path lies on is an NVMe SSD, which reads several GB per second.
pub fn nvme(path: &str) -> bool {
    let q = STORAGE_PROPERTY_QUERY {
        PropertyId: StorageDeviceProperty,
        QueryType: PropertyStandardQuery,
        ..Default::default()
    };
    let mut d = STORAGE_DEVICE_DESCRIPTOR::default();
    drive_of(path).is_some_and(|v| ioctl(&v, IOCTL_STORAGE_QUERY_PROPERTY, &q, &mut d).is_ok())
        && d.BusType == BusTypeNvme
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

/// Of the volume a path lies on: whether it is NTFS, whether it is that and in or at this computer, bytes per cluster.
fn volume_of(path: &str) -> (bool, bool, u64) {
    let root: Vec<u16> = match path.get(..2) {
        Some(d) if d.ends_with(':') => format!("{d}\\"),
        _ => return (false, false, 4096),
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
        let ntfs = ok != 0 && name.starts_with(&"NTFS\0".encode_utf16().collect::<Vec<_>>());
        // 4: a network drive
        (ntfs, ntfs && GetDriveTypeW(root.as_ptr()) != 4, cluster.max(512))
    }
}

/// Lets the program list folders that are locked even for administrators, as programs for backups do. Without
/// administrator rights nothing changes.
pub fn unlock() {
    let mut token = std::ptr::null_mut();
    let mut p = TOKEN_PRIVILEGES {
        PrivilegeCount: 1,
        Privileges: [LUID_AND_ATTRIBUTES { Luid: Default::default(), Attributes: SE_PRIVILEGE_ENABLED }],
    };
    // SAFETY: the name is a constant of Windows, everything else lives through the calls; the handle is owned
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES, &mut token) == 0 {
            return;
        }
        let token = OwnedHandle::from_raw_handle(token);
        if LookupPrivilegeValueW(std::ptr::null(), SE_BACKUP_NAME, &mut p.Privileges[0].Luid) != 0 {
            AdjustTokenPrivileges(token.as_raw_handle(), 0, &p, 0, std::ptr::null_mut(), std::ptr::null_mut());
        }
    }
}

/// What one thread has collected.
#[derive(Default)]
struct Local {
    part: Part,
    /// what Windows calls the file of each node; several names of one file share it
    ids: Vec<i64>,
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

pub fn folders(path: &str, p: &Progress) -> Result<Tree, String> {
    let root = long_path(Path::new(path));
    // a file can be opened like a folder and would look like one that is locked
    let what = root.metadata().map_err(|e| reason(&e))?;
    if what.is_file() {
        return Err(reason(&std::io::ErrorKind::NotADirectory.into()));
    }
    let open = OpenOptions::new()
        .access_mode(FILE_LIST_DIRECTORY | SYNCHRONIZE)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(root)
        .map_err(|e| reason(&e))?;
    let (ntfs, own, cluster) = volume_of(path);
    let cpus = std::thread::available_parallelism().map_or(8, |n| n.get());
    // Measured with 32: from 12 on they only wait for each other within Windows. What is far away or no NTFS was not
    // measured, and an answer over the network takes longer than any such waiting.
    let most = if own { 12 } else { 64 };
    let threads = if spinning(path) { 4 } else { cpus.clamp(4, most) };
    let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().map_err(|e| e.to_string())?;
    let w =
        Walk { p, next: AtomicU32::new(1), locals: (0..threads).map(|_| Default::default()).collect(), ntfs, cluster };
    pool.scope(|s| s.spawn(|s| w.list(s, OwnedHandle::from(open), 0)));
    drop(pool);
    if p.stop.load(Relaxed) {
        return Err("stopped".into());
    }
    let (mut parts, mut denied, mut ids) = (Vec::new(), Vec::new(), Vec::new());
    for l in w.locals {
        let l = l.into_inner().unwrap_or_else(|e| e.into_inner());
        denied.extend(l.denied);
        ids.push(l.ids);
        parts.push((l.blocks, l.part));
    }
    let total = w.next.into_inner() as usize;
    let place = tree::by_folder(total, &mut parts);
    let mut all = tree::gather(total, &mut parts)?;
    all.nodes[0].flags = DIR;
    // Windows hides the top of each drive, which says nothing
    if Path::new(path).parent().is_some()
        && what.file_attributes() & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM) != 0
    {
        all.nodes[0].flags |= HIDDEN;
    }
    for d in denied {
        all.nodes[place[d as usize] as usize].flags |= DENIED;
    }
    // a share can lead to several drives of the other computer, whose numbers mean nothing to each other
    if own {
        count_links_once(&mut all.nodes, parts.into_iter().map(|p| p.0).zip(ids));
    }
    // Windows lists the file table nowhere, but tells its size, often several GB
    let table = (own && crate::sys::is_drive(path)).then(|| std::fs::metadata(format!("{}\\$MFT", &path[..2])));
    if let Some(Ok(m)) = table {
        let name: Vec<u16> = "$MFT".encode_utf16().collect();
        all.add(&name, Node { parent: 0, size: m.len(), alloc: m.len(), flags: HIDDEN, ..Default::default() });
    }
    Ok(Tree::build(all, 0, path.into()))
}

/// Of each thread, where its entries lie in the whole, and what Windows calls the file of each.
fn count_links_once(nodes: &mut [Node], found: impl Iterator<Item = (Vec<tree::Block>, Vec<i64>)>) {
    let mut files = Vec::with_capacity(nodes.len());
    for (blocks, ids) in found {
        for (first, range) in blocks {
            files.extend(ids[range].iter().copied().zip(first as u32..));
        }
    }
    tree::count_once(nodes, files);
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
                l.ids.push(e.FileId);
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
    fn is_packed(&self, e: &FILE_ID_FULL_DIR_INFORMATION) -> bool {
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
    fn node(&self, e: &FILE_ID_FULL_DIR_INFORMATION, parent: u32) -> Node {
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

/// False when the folder cannot be read, or not to its end.
fn each_entry(dir: &OwnedHandle, buf: &mut [u64], mut f: impl FnMut(&FILE_ID_FULL_DIR_INFORMATION, &[u16])) -> bool {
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
                FileIdFullDirectoryInformation,
                false,
                std::ptr::null(),
                false,
            )
        };
        if r != STATUS_SUCCESS || io.Information == 0 {
            return r == STATUS_NO_MORE_FILES || r == STATUS_NO_SUCH_FILE || r == STATUS_SUCCESS && !first;
        }
        first = false;
        let base = buf.as_ptr().cast::<u8>();
        let mut at = 0;
        loop {
            // SAFETY: Windows filled `io.Information` bytes with a chain of such entries, each followed by its name
            let (e, name) = unsafe {
                let e = &*base.add(at).cast::<FILE_ID_FULL_DIR_INFORMATION>();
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
    use crate::tree::LINK;

    #[test]
    fn links_count_once() {
        let dir = std::env::temp_dir().join(format!("platzwart-links-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("a")).unwrap();
        std::fs::write(dir.join("a/eins"), vec![1; 100_000]).unwrap();
        std::fs::write(dir.join("a/anders"), vec![1; 100_000]).unwrap();
        std::fs::hard_link(dir.join("a/eins"), dir.join("zwei")).unwrap();
        let t = folders(dir.to_str().unwrap(), &Default::default()).unwrap();
        let (root, links) = (t.node(t.root), t.nodes.iter().filter(|n| n.is(LINK)).count());
        assert_eq!((root.files, root.size, links), (3, 300_000, 1));
        assert!((200_000..300_000).contains(&root.alloc), "{}", root.alloc);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn breaking_off_in_the_middle_is_not_the_end() {
        let dir = std::env::temp_dir().join(format!("platzwart-mitten-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a"), "").unwrap();
        std::fs::write(dir.join("b".repeat(200)), "").unwrap();
        let read = |bytes: usize| {
            let open = OpenOptions::new().read(true).custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(&dir).unwrap();
            let mut count = 0;
            // Windows leaves out `.` or `..` at times, but never what lies in the folder
            let whole = each_entry(&open.into(), &mut vec![0; bytes / 8], |_, name| count += (name[0] != 46) as u32);
            (whole, count)
        };
        // in the second case there is no room for the long name
        assert_eq!((read(BUFFER), read(256)), ((true, 2), (false, 1)));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_folder_that_breaks_off_has_the_mark() {
        let access = OpenOptions::new().access_mode(FILE_READ_ATTRIBUTES | SYNCHRONIZE).clone();
        // it can be opened, but its list cannot be read
        let open = access.clone().custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(std::env::temp_dir()).unwrap();
        let p = Progress::default();
        let w = Walk { p: &p, next: AtomicU32::new(1), locals: vec![Default::default()], ntfs: true, cluster: 4096 };
        let pool = rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap();
        pool.scope(|s| s.spawn(|s| w.list(s, open.into(), 7)));
        assert_eq!(w.locals[0].lock().unwrap().denied, [7]);
    }

    #[test]
    fn only_folders() {
        let not = |path: &str| folders(path, &Progress::default()).err().unwrap();
        assert_eq!(not(&std::env::current_exe().unwrap().display().to_string()), "Das ist kein Ordner.");
        assert_eq!(not(r"C:\gibt es nicht"), "Das gibt es nicht (mehr).");
    }

    #[test]
    fn long_paths() {
        assert_eq!(long_path(Path::new(r"\\nas\x")), Path::new(r"\\?\UNC\nas\x"));
    }
}
