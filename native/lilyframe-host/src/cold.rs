//! Bytes a page keeps but seldom reads once it is drawn (its pictures' files), out of the process's own memory while the
//! page rests: written to a file of no name (made for this process alone, its name taken away at once: gone with it),
//! and read from there through a mapping. Such pages are the file cache's, given back by the system when it needs them;
//! on the heap they were the page's for as long as it is open.
//!
//! What may not be written to a disk stays on the heap: all of it in a process told so (`never_on_disk`), else what an
//! answer that says `no-store` brought (`Cold::staying`).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Fewer bytes than this together stay on the heap.
#[cfg(unix)]
const WORTHWHILE: usize = 256 << 10;

static ON_DISK: AtomicBool = AtomicBool::new(true);

/// Nothing of this process is put away from now on: its page is a private window's, or its server said `no-store`.
pub fn never_on_disk() {
    ON_DISK.store(false, Ordering::Relaxed);
}

/// Takes the page's file `path` in, for its name to be taken away: its bytes are read from there on (a mapping: `held`).
/// Whether they are.
pub fn hold(path: &str) -> bool {
    let read = || {
        let file = std::fs::File::open(&*lilyframe_compiler::site::os_path(path)).ok()?;
        let is = file.metadata().ok().filter(|m| m.is_file())?;
        #[cfg(unix)]
        if let Some(map) = usize::try_from(is.len()).ok().filter(|&n| n > 0).and_then(|n| Map::over(&file, n)) {
            lilyframe_compiler::held::hold(path, Arc::new(map), is.modified().ok()?);
            return Some(());
        }
        lilyframe_compiler::held::hold(path, Arc::new(std::fs::read(&*lilyframe_compiler::site::os_path(path)).ok()?), is.modified().ok()?);
        Some(())
    };
    read().is_some()
}

pub struct Cold {
    /// The same for the same bytes, on the heap and in the file.
    id: u64,
    /// Never put away.
    stays: bool,
    place: Place,
}

enum Place {
    Heap(Box<[u8]>),
    #[cfg(unix)]
    File { map: Arc<Map>, from: usize, len: usize },
}

impl Cold {
    pub fn new(bytes: Vec<u8>) -> Arc<Cold> {
        Self::staying(bytes, false)
    }

    /// `new`, for bytes that may not be written to a disk when `stays`.
    pub fn staying(bytes: Vec<u8>, stays: bool) -> Arc<Cold> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Arc::new(Cold { id: NEXT.fetch_add(1, Ordering::Relaxed), stays, place: Place::Heap(bytes.into_boxed_slice()) })
    }

    /// Whether these are the bytes `other` was made of.
    pub fn same(&self, other: &Cold) -> bool {
        self.id == other.id
    }

    /// What `same` compares.
    pub fn id(&self) -> u64 {
        self.id
    }

    /// The bytes themselves, not copied when they are on the heap and nobody else has them.
    pub fn take(self: Arc<Cold>) -> Vec<u8> {
        match Arc::try_unwrap(self) {
            Ok(Cold { place: Place::Heap(bytes), .. }) => bytes.into_vec(),
            Ok(cold) => cold.to_vec(),
            Err(shared) => shared.to_vec(),
        }
    }

    pub fn stays(&self) -> bool {
        self.stays
    }

    pub fn on_heap(&self) -> bool {
        matches!(self.place, Place::Heap(_))
    }
}

impl std::ops::Deref for Cold {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        match &self.place {
            Place::Heap(bytes) => bytes,
            #[cfg(unix)]
            Place::File { map, from, len } => &map.bytes()[*from..*from + *len],
        }
    }
}

/// Those of `held` still on the heap put in one file, when it is worth one; how many bytes the heap has back. A disk
/// that takes none leaves them where they are.
#[cfg(unix)]
pub fn put_away<'a>(held: impl Iterator<Item = &'a mut Arc<Cold>>) -> usize {
    let mut held: Vec<&mut Arc<Cold>> = held.filter(|c| c.on_heap() && !c.stays && !c.is_empty()).collect();
    let total = held.iter().map(|c| c.len()).sum();
    if total < WORTHWHILE || !ON_DISK.load(Ordering::Relaxed) {
        return 0;
    }
    let parts: Vec<&[u8]> = held.iter().map(|c| &****c).collect();
    let Some(map) = Map::of(&parts, total).map(Arc::new) else { return 0 };
    drop(parts);
    let mut from = 0;
    for cold in &mut held {
        let len = cold.len();
        **cold = Arc::new(Cold { id: cold.id, stays: false, place: Place::File { map: map.clone(), from, len } });
        from += len;
    }
    total
}

#[cfg(not(unix))]
pub fn put_away<'a>(_: impl Iterator<Item = &'a mut Arc<Cold>>) -> usize {
    0
}

/// A file of this process alone, mapped to be read.
#[cfg(unix)]
struct Map {
    address: *const u8,
    len: usize,
}

// SAFETY: bytes nothing writes: the mapping is read-only, and its file has no name and no other holder.
#[cfg(unix)]
unsafe impl Send for Map {}
// SAFETY: as above.
#[cfg(unix)]
unsafe impl Sync for Map {}

#[cfg(unix)]
impl AsRef<[u8]> for Map {
    fn as_ref(&self) -> &[u8] {
        self.bytes()
    }
}

#[cfg(unix)]
impl Map {
    fn of(parts: &[&[u8]], total: usize) -> Option<Map> {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let path = std::env::temp_dir().join(format!("lilyframe-rest-{}-{number}-{time:x}", std::process::id()));
        // (A name that is there already, another's file or a link: nothing is written.)
        let mut file = std::fs::OpenOptions::new().read(true).write(true).create_new(true).mode(0o600).open(&path).ok()?;
        std::fs::remove_file(&path).ok()?;
        for part in parts {
            file.write_all(part).ok()?;
        }
        if file.metadata().ok()?.len() != total as u64 {
            return None;
        }
        Map::over(&file, total)
    }

    /// The `total` bytes of a file nothing writes any more.
    fn over(file: &std::fs::File, total: usize) -> Option<Map> {
        use std::os::fd::AsRawFd;
        // SAFETY: a new read-only mapping of the `total` bytes the file has.
        let address = unsafe { libc::mmap(std::ptr::null_mut(), total, libc::PROT_READ, libc::MAP_SHARED, file.as_raw_fd(), 0) };
        (address != libc::MAP_FAILED).then(|| Map { address: address.cast(), len: total })
    }

    fn bytes(&self) -> &[u8] {
        // SAFETY: `len` bytes mapped at `address` until the drop; nothing can shorten a file that has no name.
        unsafe { std::slice::from_raw_parts(self.address, self.len) }
    }
}

#[cfg(unix)]
impl Drop for Map {
    fn drop(&mut self) {
        // SAFETY: the mapping made in `of`, unmapped once.
        unsafe { libc::munmap(self.address as *mut libc::c_void, self.len) };
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn what_is_put_away_reads_the_same_and_is_still_itself() {
        let bytes = |n: usize, seed: usize| (0..n).map(|i| (i * 31 + seed) as u8).collect::<Vec<u8>>();
        let was = [bytes(200_000, 1), bytes(3, 2), Vec::new(), bytes(90_001, 3)];
        let mut held: Vec<Arc<Cold>> = was.iter().map(|b| Cold::new(b.clone())).collect();
        let before = held.clone();
        assert_eq!(put_away(held.iter_mut()), 290_004);
        for ((now, before), was) in held.iter().zip(&before).zip(&was) {
            assert!(***now == **was && now.same(before) && now.on_heap() == was.is_empty());
        }
        assert!(!held[0].same(&held[1]));
        // Once: nothing is left to put away. One kept past the others keeps its file.
        assert_eq!(put_away(held.iter_mut()), 0);
        let last = held.pop().unwrap();
        drop((held, before));
        assert!(**last == *was[3]);
    }

    #[test]
    fn what_may_not_be_written_stays_on_the_heap() {
        let mut held = [Cold::staying(vec![7; 300_000], true), Cold::staying(vec![8; 300_000], false)];
        assert_eq!(put_away(held.iter_mut()), 300_000);
        assert!(held[0].on_heap() && held[0].stays() && !held[1].on_heap());
    }

    #[test]
    fn a_few_bytes_stay_on_the_heap() {
        let mut small = Cold::new(vec![7; 1000]);
        assert_eq!(put_away(std::iter::once(&mut small)), 0);
        assert!(small.on_heap() && small.len() == 1000);
    }
}
