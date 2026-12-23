//! The GPOS a face's pairs are looked up in, kept as long as the face is (San Francisco's is 400 KB for each of its weights
//! and sizes): the file's own bytes, mapped, where nothing shortens the file (`lasting`), else a copy that the faces with
//! the same share.

use std::ops::{Deref, Range};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, OnceLock};

use crate::GposCache;

pub(crate) enum Kept {
    Copy(Arc<Vec<u8>>),
    File(Arc<Map>, Range<usize>),
}

impl Default for Kept {
    fn default() -> Kept {
        Kept::Copy(Arc::default())
    }
}

impl Deref for Kept {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        match self {
            Kept::Copy(bytes) => bytes,
            // (In it: `of` made the range of a slice of the map.)
            Kept::File(map, range) => &map.bytes()[range.clone()],
        }
    }
}

impl Kept {
    /// `table`, a part of `map` when the font is read from one.
    pub(crate) fn of(table: &[u8], map: Option<&Arc<Map>>) -> Kept {
        static TABLES: GposCache = GposCache::new();
        let part = map.and_then(|map| {
            let from = (table.as_ptr() as usize).checked_sub(map.bytes().as_ptr() as usize)?;
            let range = from..from.checked_add(table.len())?;
            (!table.is_empty() && range.end <= map.bytes().len()).then(|| Kept::File(map.clone(), range))
        });
        part.unwrap_or_else(|| Kept::Copy(TABLES.share(table)))
    }
}

static WRITTEN_WHOLE: OnceLock<PathBuf> = OnceLock::new();

/// The files of `folder` (the first one said) are written under another name and renamed once whole, and never written
/// again: the fonts in it may be read from their files for as long as they are used.
pub fn written_whole(folder: &str) {
    if WRITTEN_WHOLE.get().is_none() {
        let _ = WRITTEN_WHOLE.set(folder.into());
    }
}

/// Whether nothing shortens the file at `path` while it is used (a page of a mapping past a file's end ends the process):
/// one of the system's, or of the folder above. A page's own font files are not.
pub(crate) fn lasting(path: &str) -> bool {
    let path = Path::new(path);
    let plain = path.is_absolute() && !path.components().any(|part| part == Component::ParentDir);
    plain && (path.starts_with("/System/Library") || WRITTEN_WHOLE.get().is_some_and(|folder| path.starts_with(folder)))
}

/// A file mapped, read only.
pub(crate) struct Map {
    address: *const u8,
    len: usize,
}

// SAFETY: the bytes are never written while they are mapped (`lasting`), and the mapping goes with the last that has it.
unsafe impl Send for Map {}
unsafe impl Sync for Map {}

#[cfg(target_os = "macos")]
mod system {
    use std::ffi::{c_int, c_void};
    unsafe extern "C" {
        pub fn mmap(address: *mut c_void, length: usize, protection: c_int, flags: c_int, file: c_int, offset: i64) -> *mut c_void;
        pub fn munmap(address: *mut c_void, length: usize) -> c_int;
    }
    pub const PROT_READ: c_int = 1;
    pub const MAP_PRIVATE: c_int = 2;
}

impl Map {
    /// The `length` bytes of a file that is `lasting`; None where it cannot be mapped.
    #[cfg(target_os = "macos")]
    pub(crate) fn over(file: &std::fs::File, length: u64) -> Option<Map> {
        use std::os::fd::AsRawFd;
        let len = usize::try_from(length).ok().filter(|&len| len > 0)?;
        // SAFETY: a new read-only mapping of the bytes the file has.
        let address = unsafe { system::mmap(std::ptr::null_mut(), len, system::PROT_READ, system::MAP_PRIVATE, file.as_raw_fd(), 0) };
        (address as isize != -1).then(|| Map { address: address.cast(), len })
    }

    #[cfg(not(target_os = "macos"))]
    pub(crate) fn over(_: &std::fs::File, _: u64) -> Option<Map> {
        None
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        // SAFETY: `len` bytes mapped at `address` until the drop.
        unsafe { std::slice::from_raw_parts(self.address, self.len) }
    }
}

#[cfg(target_os = "macos")]
impl Drop for Map {
    fn drop(&mut self) {
        // SAFETY: the mapping made in `over`, unmapped once.
        unsafe { system::munmap(self.address as *mut std::ffi::c_void, self.len) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_files_nothing_shortens_are_read_where_they_are() {
        assert!(lasting("/System/Library/Fonts/SFNS.ttf"));
        for path in ["/System/Library/../../Users/a/f.ttf", "/System/Volumes/Data/f.ttf", "/System/LibraryOther/f.ttf", "/Library/Fonts/f.ttf", "System/Library/f.ttf", ""] {
            assert!(!lasting(path), "{path}");
        }
        written_whole("/a/fonts");
        written_whole("/b/fonts");
        assert!(lasting("/a/fonts/f.ttf") && !lasting("/a/fonts2/f.ttf") && !lasting("/b/fonts/f.ttf"));
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn a_table_of_a_mapped_file_is_the_files_own_bytes() {
        let path = std::env::temp_dir().join(format!("lilyframe-kept-{}", std::process::id()));
        let bytes: Vec<u8> = (0..70_000u32).map(|n| (n * 7) as u8).collect();
        std::fs::write(&path, &bytes).unwrap();
        let file = std::fs::File::open(&path).unwrap();
        let map = Arc::new(Map::over(&file, bytes.len() as u64).unwrap());
        assert!(Map::over(&file, 0).is_none());
        std::fs::remove_file(&path).unwrap();
        let table = Kept::of(&map.bytes()[100..60_000], Some(&map));
        assert!(matches!(table, Kept::File(..)) && table[..] == bytes[100..60_000]);
        // (A table that is not of the map, or that has nothing: copied.)
        assert!(matches!(Kept::of(&bytes[100..60_000], Some(&map)), Kept::Copy(..)));
        assert!(matches!(Kept::of(&map.bytes()[5..5], Some(&map)), Kept::Copy(..)));
        // (It stays for as long as the table is kept, its file and its name gone.)
        drop((map, file));
        assert!(table[..] == bytes[100..60_000]);
    }

    /// A font of the system read from its file says what its copy does.
    #[test]
    #[cfg(target_os = "macos")]
    fn a_mapped_font_measures_as_its_copy_does() {
        for path in ["/System/Library/Fonts/SFNS.ttf", "/System/Library/Fonts/Helvetica.ttc", "/System/Library/Fonts/Times.ttc"] {
            let Ok(bytes) = std::fs::read(path) else { continue };
            let mapped = crate::TrueType::<crate::Fractional>::load(path).unwrap();
            let copied = crate::TrueType::<crate::Fractional>::parse(&bytes).unwrap();
            assert_eq!(matches!(mapped.kerning.gpos, Kept::File(..)), !copied.kerning.gpos.is_empty(), "{path}");
            assert_eq!((mapped.kerning.fingerprint, mapped.x_height), (copied.kerning.fingerprint, copied.x_height), "{path}");
            let glyphs: Vec<u32> = ('!'..='~').filter_map(|c| copied.glyphs.get(c as u32)).collect();
            for &a in &glyphs {
                for &b in &glyphs {
                    assert_eq!(mapped.kerning.pair(a, b), copied.kerning.pair(a, b), "{path} {a} {b}");
                }
            }
        }
    }
}
