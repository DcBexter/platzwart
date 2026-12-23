//! Reads a drive or folder. Whole NTFS drives come from their file table (`mft`), everything else folder by folder (`walk`).

pub use crate::sys::is_drive;
use crate::tree::Tree;
pub use crate::walk::{long_path, spinning};
#[cfg(windows)]
use std::sync::atomic::Ordering::Relaxed;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64};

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
    /// Whether its file table can be read, which is by far the fastest way but needs administrator rights.
    pub fn has_table(&self) -> bool {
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

pub fn scan(path: &str, table: bool, p: &Progress) -> Result<(Tree, Way), String> {
    #[cfg(windows)]
    if table && is_drive(path) {
        match crate::mft::scan(path.as_bytes()[0] as char, p) {
            Ok(t) if believable(t.node(t.root).alloc, crate::sys::space(path)) => return Ok((t, Way::Table)),
            // found too much or too little: then something was read wrongly
            Ok(_) => eprintln!("file table: does not match the used space"),
            Err(e) if p.stop.load(Relaxed) => return Err(e),
            // whatever the table does not give, the folders do
            Err(e) => eprintln!("file table: {e}"),
        }
    }
    #[cfg(not(windows))]
    let _ = table;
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
    use rayon::iter::ParallelIterator;

    #[cfg(windows)]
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
}
