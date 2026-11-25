//! A database's file: a journal of committed transactions, replayed when the database is opened.
//!
//! `<folder>/<16 hex digits>.lfidb`, the digits FNV-1a (64 bits) of the database's name in UTF-16 (a name is never a
//! path: `../x`, `CON`, `a:b` are digits like any other), `-2`, `-3`... after them when another name has the same
//! digits. The file: "LFIDBJ01", then frames. A frame is one committed transaction: its payload's length (u32), its
//! CRC-32 (u32), the payload (the transaction's operations, `db::op`). The first frame starts with META (the name and
//! the version). A commit appends a frame (and syncs it to the disk when the transaction asked for strict durability).
//!
//! Recovery: a frame cut short or whose CRC does not match is the last write, interrupted (a crash, a power cut): the
//! file is truncated there and the database is as it was before that transaction, whole. Anything else malformed (a
//! bad frame followed by more frames, operations this store never writes) makes the database damaged: it does not
//! open (UnknownError), its file is left as it is, `deleteDatabase` removes it.
//!
//! Compaction: when the file holds much more than the live data, the database is written whole as one frame into
//! `<file>.tmp` (created new, never through an existing path), synced, then renamed over the file.
//!
//! Lock: `<file stem>.lock`, locked exclusively while a process has the database loaded: a second process (or host)
//! on the same folder cannot open it (UnknownError) instead of corrupting it.

use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use super::IdbError;
use super::db::{Data, op};
use super::wire::Reader;

pub const MAGIC: &[u8; 8] = b"LFIDBJ01";
/// A frame bigger than this is not one this store writes (a damaged length).
const MAX_FRAME: usize = 1 << 31;

static CRC_TABLE: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();

pub fn crc32(data: &[u8]) -> u32 {
    let table = CRC_TABLE.get_or_init(|| {
        let mut t = [0u32; 256];
        for (i, e) in t.iter_mut().enumerate() {
            let mut c = i as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB88320 ^ (c >> 1) } else { c >> 1 };
            }
            *e = c;
        }
        t
    });
    let mut c = !0u32;
    for &b in data {
        c = table[((c ^ b as u32) & 0xFF) as usize] ^ (c >> 8);
    }
    !c
}

pub fn fnv1a_units(units: &[u16]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for u in units {
        for b in u.to_le_bytes() {
            h = (h ^ b as u64).wrapping_mul(0x100000001b3);
        }
    }
    h
}

pub fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for &b in bytes {
        h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    }
    h
}

fn damaged() -> IdbError {
    IdbError::new("UnknownError", "the database's file is damaged")
}

fn io(e: std::io::Error) -> IdbError {
    // (the error's kind only: never a path, a name or the data)
    IdbError::new("UnknownError", &format!("the database's file could not be used ({:?})", e.kind()))
}

/// The candidate files of a database's name in `folder`: `<hash>.lfidb`, then `<hash>-2.lfidb`...
pub fn candidate(folder: &Path, name: &[u16], n: u32) -> PathBuf {
    let h = fnv1a_units(name);
    folder.join(if n == 0 { format!("{h:016x}.lfidb") } else { format!("{h:016x}-{}.lfidb", n + 1) })
}

pub const MAX_CANDIDATES: u32 = 64;

/// How a file's frames read.
pub struct Frames {
    pub payloads: Vec<(usize, usize)>,
    /// where the good frames end
    pub good: usize,
    /// whether what follows them is an interrupted last write (true) or damage (false)
    pub torn: bool,
}

/// Splits a file's bytes into frames (Err: not a journal at all).
pub fn frames(b: &[u8]) -> Result<Frames, IdbError> {
    if b.len() < MAGIC.len() || &b[..MAGIC.len()] != MAGIC {
        return Err(damaged());
    }
    let mut p = MAGIC.len();
    let mut payloads = Vec::new();
    loop {
        if p == b.len() {
            return Ok(Frames { payloads, good: p, torn: true });
        }
        let rest = &b[p..];
        if rest.len() < 8 {
            // a header cut short: the last write
            return Ok(Frames { payloads, good: p, torn: true });
        }
        let n = u32::from_le_bytes(rest[0..4].try_into().unwrap()) as usize;
        let crc = u32::from_le_bytes(rest[4..8].try_into().unwrap());
        if n == 0 {
            // zeros where a frame should be (a file extended but not written) end it; anything else there is damage
            return Ok(Frames { payloads, good: p, torn: rest.iter().all(|&x| x == 0) });
        }
        if n > MAX_FRAME || rest.len() < 8 + n {
            // a frame reaching past the end: the last write, cut short
            return Ok(Frames { payloads, good: p, torn: true });
        }
        if crc32(&rest[8..8 + n]) != crc {
            // a bad frame at the very end is the last write interrupted; one with frames after it is damage
            return Ok(Frames { payloads, good: p, torn: 8 + n == rest.len() });
        }
        payloads.push((p + 8, p + 8 + n));
        p += 8 + n;
    }
}

/// Reads a file's database (the bytes), replaying its frames. Ok((data, good length, torn tail)) or damaged.
pub fn read(b: &[u8]) -> Result<(Data, usize, bool), IdbError> {
    let f = frames(b)?;
    if f.payloads.is_empty() {
        return Err(damaged());
    }
    if f.good < b.len() && !f.torn {
        return Err(damaged());
    }
    let mut data = Data::default();
    for (i, &(s, e)) in f.payloads.iter().enumerate() {
        data.replay(&b[s..e], i == 0)?;
    }
    if !data.rebuild_indexes() {
        return Err(damaged());
    }
    Ok((data, f.good, f.good < b.len()))
}

/// The name and version a file says it holds (its first frame, and the versions after), without loading it.
pub fn peek(path: &Path) -> Option<(Vec<u16>, u64)> {
    let b = std::fs::read(path).ok()?;
    let f = frames(&b).ok()?;
    let (s, e) = *f.payloads.first()?;
    let mut r = Reader::new(&b[s..e]);
    if r.u8().ok()? != op::META {
        return None;
    }
    let name = r.units().ok()?;
    let mut version = r.f64().ok()?;
    // later upgrades: a VERSION operation leads its frame
    for &(s, e) in &f.payloads[1..] {
        let mut r = Reader::new(&b[s..e]);
        if r.u8().ok() == Some(op::VERSION) {
            version = r.f64().ok()?;
        }
    }
    (version.fract() == 0.0 && (0.0..9007199254740992.0).contains(&version)).then_some((name, version as u64))
}

/// A database's file, open for appending, and its lock.
pub struct Journal {
    pub path: PathBuf,
    file: Option<File>,
    pub len: u64,
    _lock: File,
}

pub fn lock_path(path: &Path) -> PathBuf {
    path.with_extension("lock")
}

/// Takes the database's lock (Err: another process has it).
pub fn lock(path: &Path) -> Result<File, IdbError> {
    let f = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(lock_path(path)).map_err(io)?;
    match f.try_lock() {
        Ok(()) => Ok(f),
        Err(std::fs::TryLockError::WouldBlock) => Err(IdbError::new("UnknownError", "the database is in use by another process")),
        Err(std::fs::TryLockError::Error(e)) => Err(io(e)),
    }
}

fn frame(payload: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(payload.len() + 8);
    v.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    v.extend_from_slice(&crc32(payload).to_le_bytes());
    v.extend_from_slice(payload);
    v
}

/// Writes `bytes` as the whole new content of `path`: a new temporary file beside it, synced, renamed over it.
fn replace(path: &Path, bytes: &[u8]) -> Result<(), IdbError> {
    let tmp = path.with_extension("lfidb.tmp");
    // A stale temporary file (a compaction interrupted) is removed; create_new never writes through an existing path
    // (a link planted there is not followed).
    let _ = std::fs::remove_file(&tmp);
    let mut f = OpenOptions::new().write(true).create_new(true).open(&tmp).map_err(io)?;
    let written = f.write_all(bytes).and_then(|_| f.sync_all());
    drop(f);
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp);
        return Err(io(e));
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(io(e));
    }
    #[cfg(unix)]
    if let Some(dir) = path.parent()
        && let Ok(d) = File::open(dir)
    {
        let _ = d.sync_all();
    }
    Ok(())
}

impl Journal {
    /// Opens an existing database's file (its lock taken): its contents, the file truncated after an interrupted write.
    pub fn open(path: &Path) -> Result<(Journal, Data), IdbError> {
        let lock = lock(path)?;
        let mut file = OpenOptions::new().read(true).write(true).open(path).map_err(io)?;
        let mut b = Vec::new();
        file.read_to_end(&mut b).map_err(io)?;
        let (data, good, torn) = read(&b)?;
        if torn {
            file.set_len(good as u64).map_err(io)?;
            let _ = file.sync_all();
        }
        file.seek(SeekFrom::End(0)).map_err(io)?;
        Ok((Journal { path: path.to_path_buf(), file: Some(file), len: good as u64, _lock: lock }, data))
    }

    /// A new database's file, its first frame written whole (`payload`: META and the first transaction's operations).
    pub fn create(path: &Path, lock: File, payload: &[u8]) -> Result<Journal, IdbError> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(io)?;
        }
        let mut bytes = MAGIC.to_vec();
        bytes.extend_from_slice(&frame(payload));
        replace(path, &bytes)?;
        let mut file = OpenOptions::new().read(true).write(true).open(path).map_err(io)?;
        file.seek(SeekFrom::End(0)).map_err(io)?;
        Ok(Journal { path: path.to_path_buf(), file: Some(file), len: bytes.len() as u64, _lock: lock })
    }

    /// Appends one transaction's frame; synced to the disk when `strict`.
    pub fn append(&mut self, payload: &[u8], strict: bool) -> Result<(), IdbError> {
        let file = self.file.as_mut().ok_or_else(|| IdbError::new("UnknownError", "the database's file is closed"))?;
        let bytes = frame(payload);
        let written = file.write_all(&bytes).and_then(|_| if strict { file.sync_data() } else { file.flush() });
        if let Err(e) = written {
            // nothing half-written stays: the file goes back to its last whole frame
            let _ = file.set_len(self.len);
            let _ = file.seek(SeekFrom::End(0));
            return Err(io(e));
        }
        self.len += bytes.len() as u64;
        Ok(())
    }

    /// Writes the database whole into a new file that replaces this one.
    pub fn compact(&mut self, data: &Data) -> Result<(), IdbError> {
        let mut w = super::wire::Writer::default();
        data.snapshot(&mut w);
        let mut bytes = MAGIC.to_vec();
        bytes.extend_from_slice(&frame(&w.b));
        // Windows renames over a file only once it is closed.
        self.file = None;
        let result = replace(&self.path, &bytes);
        let file = OpenOptions::new().read(true).write(true).open(&self.path).map_err(io)?;
        let mut file = file;
        let len = file.seek(SeekFrom::End(0)).map_err(io)?;
        self.file = Some(file);
        self.len = len;
        result
    }

    /// Closes the file, removes it and its lock (deleteDatabase).
    pub fn remove(mut self) -> Result<(), IdbError> {
        self.file = None;
        std::fs::remove_file(&self.path).map_err(io)?;
        let lock = lock_path(&self.path);
        drop(self);
        let _ = std::fs::remove_file(lock);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::idb::wire::Writer;

    fn units(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    fn sample() -> Vec<u8> {
        let mut first = Writer::default();
        first.u8(op::META).units(&units("db")).f64(1.0);
        first.u8(op::CREATE_STORE).u32(0).units(&units("s"));
        first.u8(1).units(&units("id"));
        first.u8(1);
        first.u8(op::CREATE_INDEX).u32(0).u32(0).units(&units("by")).u8(1).units(&units("n")).u8(1).u8(0);
        let mut bytes = MAGIC.to_vec();
        bytes.extend_from_slice(&frame(&first.b));
        for i in 0..5u32 {
            let mut t = Writer::default();
            let mut k = Vec::new();
            crate::idb::key::push_number(&mut k, crate::idb::key::NUMBER, i as f64);
            // { id: i, n: "v<i>" }
            let mut v = crate::idb::value::tests::W::new();
            v.tag(crate::idb::value::OBJECT).u32(2);
            v.str("id").tag(crate::idb::value::NUMBER).f64(i as f64);
            v.str("n").tag(crate::idb::value::STRING).str(&format!("v{i}"));
            t.u8(op::PUT).u32(0).bytes(&k).bytes(&v.0);
            t.u8(op::GENERATOR).u32(0).f64(i as f64 + 2.0);
            bytes.extend_from_slice(&frame(&t.b));
        }
        bytes
    }

    #[test]
    fn a_journal_replays_and_an_interrupted_last_write_is_dropped_whole() {
        let b = sample();
        let (data, good, torn) = read(&b).expect("reads");
        assert_eq!((good, torn), (b.len(), false));
        assert_eq!(data.stores[0].records.len(), 5);
        assert_eq!(data.stores[0].indexes[0].entries.len(), 5);
        // every cut inside the last frame: the four transactions before it, whole
        let last = frames(&b).unwrap().payloads.last().unwrap().0 - 8;
        for cut in last + 1..b.len() {
            let (data, good, torn) = read(&b[..cut]).expect("recovers");
            assert!(torn);
            assert_eq!(good, last);
            assert_eq!(data.stores[0].records.len(), 4);
        }
        // a flipped bit in the last frame: dropped; in an earlier one: damaged
        let mut x = b.clone();
        let n = x.len();
        x[n - 3] ^= 1;
        assert_eq!(read(&x).unwrap().0.stores[0].records.len(), 4);
        let mut y = b.clone();
        y[last - 5] ^= 1;
        assert!(read(&y).is_err());
        // zeros after the last frame (a file extended, not written): dropped
        let mut z = b.clone();
        z.extend_from_slice(&[0; 40]);
        let (_, good, torn) = read(&z).unwrap();
        assert!(torn && good == b.len());
    }

    /// Seeded fuzzing of the reader: whatever the bytes, it answers (a database, or damaged), never panics.
    #[test]
    fn damaged_files_never_panic() {
        let base = sample();
        let mut seed: u64 = 0xD1B54A32D192ED03;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let mut accepted = 0;
        for round in 0..30_000 {
            let mut b = base.clone();
            for _ in 0..1 + next() % 4 {
                let i = (next() as usize) % b.len();
                match next() % 5 {
                    0 => b[i] ^= 1 << (next() % 8),
                    1 => b[i] = next() as u8,
                    2 => b.truncate(i.max(1)),
                    3 => {
                        let extra: Vec<u8> = (0..next() % 64).map(|_| next() as u8).collect();
                        b.splice(i..i, extra);
                    }
                    _ => {
                        // a frame whose CRC matches its garbage: the operations themselves must be checked
                        let garbage: Vec<u8> = (0..1 + next() % 48).map(|_| (next() % 14) as u8).collect();
                        b.extend_from_slice(&frame(&garbage));
                    }
                }
            }
            if round % 7 == 0 {
                b = (0..next() % 200).map(|_| next() as u8).collect();
            }
            if read(&b).is_ok() {
                accepted += 1;
            }
        }
        assert!(accepted > 0);
    }
}
