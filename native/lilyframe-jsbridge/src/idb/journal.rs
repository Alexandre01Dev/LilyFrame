//! A database's file: a journal of committed transactions, replayed when the database is opened.
//!
//! `<folder>/<32 hex digits>.lfidb`, the digits the first 128 bits of SHA-256 of the database's name in UTF-16LE (a
//! name is never a path: `../x`, `CON`, `a:b` are digits like any other), `-2`, `-3`... after them when another name
//! has the same digits (the name is in the file and checked). The file: "LFIDBJ02", then frames. A frame is one
//! committed transaction: its payload's length (u32), the CRC-32 of those four bytes (u32), the payload's CRC-32 (u32),
//! the payload (the transaction's operations, `db::op`). The first frame starts with META (the name and the version).
//! A commit appends a frame (and syncs it to the disk when the transaction asked for strict durability).
//!
//! Recovery: a frame whose header or payload reaches past the end of the file, or whose payload's CRC fails at the
//! very end of the file, is the last write, interrupted (a crash, a power cut): the bytes cut are kept beside the file
//! (`<file>.damaged`), the file is truncated there, and the database is as it was before that transaction, whole.
//! Anything else malformed (a header whose CRC fails, a bad frame followed by more, operations this store never
//! writes) makes the database damaged: it does not open (UnknownError), its file is left as it is, `deleteDatabase`
//! removes it.
//!
//! Compaction: when the file holds much more than the live data, the database is written whole as one frame into
//! `<file>.tmp` (created new, never through an existing path), synced, then renamed over the file.
//!
//! Lock: `<file stem>.lock`, locked exclusively while a process has the database loaded: a second process (or host)
//! on the same folder cannot open it (UnknownError) instead of corrupting it. Lock files are never removed (removing
//! one another process may be about to lock would let two processes each believe they hold it).
//!
//! On Unix, folders are made 0700 and files 0600.

use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use super::IdbError;
use super::db::{Data, op};
use super::wire::Reader;

pub const MAGIC: &[u8; 8] = b"LFIDBJ02";
pub const HEADER: usize = 12;
/// A frame bigger than this is not one this store writes; a transaction or a compaction that would make one fails.
pub const MAX_FRAME: usize = (1 << 31) - 1;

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

fn damaged() -> IdbError {
    IdbError::new("UnknownError", "the database's file is damaged")
}

pub fn io(e: std::io::Error) -> IdbError {
    // (the error's kind only: never a path, a name or the data)
    IdbError::new("UnknownError", &format!("the database's file could not be used ({:?})", e.kind()))
}

/// Options for a file of the store (0600 on Unix).
pub fn options() -> OpenOptions {
    #[allow(unused_mut)]
    let mut o = OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    o
}

/// Makes a folder of the store and the folders above it (0700 on Unix).
pub fn make_dir(dir: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        return std::fs::DirBuilder::new().recursive(true).mode(0o700).create(dir);
    }
    #[cfg(not(unix))]
    std::fs::create_dir_all(dir)
}

/// The candidate files of a database's name in `folder`: `<hash>.lfidb`, then `<hash>-2.lfidb`...
pub fn candidate(folder: &Path, name: &[u16], n: u32) -> PathBuf {
    let bytes: Vec<u8> = name.iter().flat_map(|u| u.to_le_bytes()).collect();
    let h = super::sha256::name_hash(&bytes);
    folder.join(if n == 0 { format!("{h}.lfidb") } else { format!("{h}-{}.lfidb", n + 1) })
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

/// One frame's header at `p` (None: fewer than HEADER bytes left): its length, whether its own CRC holds, its
/// payload's CRC.
fn header(b: &[u8], p: usize) -> Option<(usize, bool, u32)> {
    let h = b.get(p..p + HEADER)?;
    let n = u32::from_le_bytes(h[0..4].try_into().unwrap());
    let hcrc = u32::from_le_bytes(h[4..8].try_into().unwrap());
    let pcrc = u32::from_le_bytes(h[8..12].try_into().unwrap());
    Some((n as usize, crc32(&h[0..4]) == hcrc, pcrc))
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
            return Ok(Frames { payloads, good: p, torn: false });
        }
        let rest = &b[p..];
        let Some((n, header_ok, pcrc)) = header(b, p) else {
            // a header cut short: the last write
            return Ok(Frames { payloads, good: p, torn: true });
        };
        if !header_ok {
            // zeros where a frame should be (a file extended but not written) end it; a header that lies is damage
            return Ok(Frames { payloads, good: p, torn: rest.iter().all(|&x| x == 0) });
        }
        if n == 0 || n > MAX_FRAME {
            return Ok(Frames { payloads, good: p, torn: false });
        }
        if rest.len() < HEADER + n {
            // a frame (its header whole and true) reaching past the end: the last write, cut short
            return Ok(Frames { payloads, good: p, torn: true });
        }
        if crc32(&rest[HEADER..HEADER + n]) != pcrc {
            // a bad payload at the very end is the last write interrupted; one with frames after it is damage
            return Ok(Frames { payloads, good: p, torn: HEADER + n == rest.len() });
        }
        payloads.push((p + HEADER, p + HEADER + n));
        p += HEADER + n;
    }
}

/// Reads a file's database (the bytes), replaying its frames, the whole within `budget` bytes of the quota.
/// Ok((data, good length, torn tail)), or damaged, or larger than its quota.
pub fn read(b: &[u8], budget: u64) -> Result<(Data, usize, bool), IdbError> {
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
    data.rebuild_indexes(budget).map_err(|why| IdbError::new("UnknownError", why))?;
    Ok((data, f.good, f.good < b.len()))
}

/// The name and version a file says it holds, reading its frames' headers only (and the first bytes of each payload,
/// where an upgrade's VERSION is), without loading it.
pub fn peek(path: &Path) -> Option<(Vec<u16>, u64)> {
    let mut f = File::open(path).ok()?;
    let len = f.metadata().ok()?.len();
    let mut magic = [0u8; 8];
    f.read_exact(&mut magic).ok()?;
    if &magic != MAGIC {
        return None;
    }
    let mut at = MAGIC.len() as u64;
    let mut name = None;
    let mut version = 0.0f64;
    while at + HEADER as u64 <= len {
        let mut h = [0u8; HEADER];
        f.read_exact(&mut h).ok()?;
        let (n, ok, pcrc) = header(&h, 0)?;
        if !ok || n == 0 || n > MAX_FRAME || at + (HEADER + n) as u64 > len {
            break;
        }
        if name.is_none() {
            // the first frame, read whole (META: the name), its CRC checked
            let mut payload = vec![0u8; n];
            f.read_exact(&mut payload).ok()?;
            if crc32(&payload) != pcrc {
                return None;
            }
            let mut r = Reader::new(&payload);
            if r.u8().ok()? != op::META {
                return None;
            }
            name = Some(r.units().ok()?);
            version = r.f64().ok()?;
        } else {
            // later upgrades: a VERSION operation leads its frame
            let mut lead = [0u8; 9];
            let take = n.min(9);
            f.read_exact(&mut lead[..take]).ok()?;
            if take == 9 && lead[0] == op::VERSION {
                version = f64::from_le_bytes(lead[1..9].try_into().unwrap());
            }
            f.seek(SeekFrom::Current((n - take) as i64)).ok()?;
        }
        at += (HEADER + n) as u64;
    }
    let name = name?;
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
    let f = options().read(true).write(true).create(true).truncate(false).open(lock_path(path)).map_err(io)?;
    match f.try_lock() {
        Ok(()) => Ok(f),
        Err(std::fs::TryLockError::WouldBlock) => Err(IdbError::new("UnknownError", "the database is in use by another process")),
        Err(std::fs::TryLockError::Error(e)) => Err(io(e)),
    }
}

/// The header of a frame of `payload`, written before it (Err: bigger than a frame may be).
pub fn frame_header(payload: &[u8]) -> Result<[u8; HEADER], IdbError> {
    if payload.len() > MAX_FRAME {
        return Err(IdbError::new("UnknownError", "the transaction is too large to be written"));
    }
    let n = (payload.len() as u32).to_le_bytes();
    let mut h = [0u8; HEADER];
    h[..4].copy_from_slice(&n);
    h[4..8].copy_from_slice(&crc32(&n).to_le_bytes());
    h[8..].copy_from_slice(&crc32(payload).to_le_bytes());
    Ok(h)
}

/// A frame of `payload`, whole (the tests' files; the journal writes the header, then the payload, never a copy of both).
#[cfg(test)]
pub fn frame(payload: &[u8]) -> Result<Vec<u8>, IdbError> {
    let mut v = frame_header(payload)?.to_vec();
    v.extend_from_slice(payload);
    Ok(v)
}

/// Writes `parts`, one after the other, as the whole new content of `path`: a new temporary file beside it, synced,
/// renamed over it.
fn replace(path: &Path, parts: &[&[u8]]) -> Result<(), IdbError> {
    let tmp = path.with_extension("lfidb.tmp");
    // A stale temporary file (a compaction interrupted) is removed; create_new never writes through an existing path
    // (a link planted there is not followed).
    let _ = std::fs::remove_file(&tmp);
    let mut f = options().write(true).create_new(true).open(&tmp).map_err(io)?;
    let written = parts.iter().try_for_each(|p| f.write_all(p)).and_then(|_| f.sync_all());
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

/// How many cut tails a file keeps beside it.
const MAX_DAMAGED: usize = 64;

/// The `n`th file a recovery keeps beside `path` (`<file>.damaged`, then `-2`...).
fn damaged_path(path: &Path, n: usize) -> PathBuf {
    if n == 0 { path.with_extension("lfidb.damaged") } else { path.with_extension(format!("lfidb.damaged-{}", n + 1)) }
}

/// Removes what recoveries cut off `path` (deleteDatabase: nothing of a deleted database stays on the disk, audit F-a).
pub fn remove_damaged(path: &Path) {
    for n in 0..MAX_DAMAGED {
        let _ = std::fs::remove_file(damaged_path(path, n));
    }
}

/// Keeps what a recovery cuts off a file (`<file>.damaged`, or `-2`...): nothing is lost for good.
fn keep_cut(path: &Path, tail: &[u8]) -> Result<(), IdbError> {
    for n in 0..MAX_DAMAGED {
        let p = damaged_path(path, n);
        match options().write(true).create_new(true).open(&p) {
            Ok(mut f) => return f.write_all(tail).and_then(|_| f.sync_all()).map_err(io),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(io(e)),
        }
    }
    Err(IdbError::new("UnknownError", "the database's file has been cut too often"))
}

impl Journal {
    /// Opens an existing database's file (its lock taken), the whole within `budget` bytes of the quota: its contents,
    /// the file truncated after an interrupted write (the cut bytes kept beside it). A file far bigger than the budget
    /// is not read at all.
    pub fn open(path: &Path, budget: u64) -> Result<(Journal, Data), IdbError> {
        let lock = lock(path)?;
        let mut file = options().read(true).write(true).open(path).map_err(io)?;
        let len = file.metadata().map_err(io)?.len();
        // (a file may hold up to about twice its live data before it is compacted)
        if len > budget.saturating_mul(2).saturating_add(2 << 20) {
            return Err(IdbError::new("UnknownError", "the database is larger than its quota"));
        }
        let mut b = Vec::with_capacity(len as usize);
        file.read_to_end(&mut b).map_err(io)?;
        let (data, good, torn) = read(&b, budget)?;
        if torn {
            keep_cut(path, &b[good..])?;
            file.set_len(good as u64).map_err(io)?;
            let _ = file.sync_all();
        }
        file.seek(SeekFrom::End(0)).map_err(io)?;
        Ok((Journal { path: path.to_path_buf(), file: Some(file), len: good as u64, _lock: lock }, data))
    }

    /// A new database's file, its first frame written whole (`payload`: META and the first transaction's operations).
    pub fn create(path: &Path, lock: File, payload: &[u8]) -> Result<Journal, IdbError> {
        if let Some(dir) = path.parent() {
            make_dir(dir).map_err(io)?;
        }
        let h = frame_header(payload)?;
        replace(path, &[MAGIC, &h, payload])?;
        let mut file = options().read(true).write(true).open(path).map_err(io)?;
        file.seek(SeekFrom::End(0)).map_err(io)?;
        Ok(Journal { path: path.to_path_buf(), file: Some(file), len: (MAGIC.len() + HEADER + payload.len()) as u64, _lock: lock })
    }

    /// Appends one transaction's frame; synced to the disk when `strict`.
    pub fn append(&mut self, payload: &[u8], strict: bool) -> Result<(), IdbError> {
        let h = frame_header(payload)?;
        let file = self.file.as_mut().ok_or_else(|| IdbError::new("UnknownError", "the database's file is closed"))?;
        // (the header, then the payload: a write cut between them is a torn last frame, dropped at the next opening)
        let written = file.write_all(&h).and_then(|_| file.write_all(payload)).and_then(|_| if strict { file.sync_data() } else { file.flush() });
        if let Err(e) = written {
            // nothing half-written stays: the file goes back to its last whole frame
            let _ = file.set_len(self.len);
            let _ = file.seek(SeekFrom::End(0));
            return Err(io(e));
        }
        self.len += (HEADER + payload.len()) as u64;
        Ok(())
    }

    /// Writes the database whole into a new file that replaces this one.
    pub fn compact(&mut self, data: &Data) -> Result<(), IdbError> {
        let mut w = super::wire::Writer::default();
        data.snapshot(&mut w);
        let h = frame_header(&w.b)?;
        // Windows renames over a file only once it is closed.
        self.file = None;
        let result = replace(&self.path, &[MAGIC, &h, &w.b]);
        drop(w);
        let file = options().read(true).write(true).open(&self.path).map_err(io)?;
        let mut file = file;
        let len = file.seek(SeekFrom::End(0)).map_err(io)?;
        self.file = Some(file);
        self.len = len;
        result
    }

    /// Closes the file and removes it (deleteDatabase), with the tails its recoveries kept; its lock file stays.
    pub fn remove(mut self) -> Result<(), IdbError> {
        self.file = None;
        std::fs::remove_file(&self.path).map_err(io)?;
        remove_damaged(&self.path);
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
        bytes.extend_from_slice(&frame(&first.b).unwrap());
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
            bytes.extend_from_slice(&frame(&t.b).unwrap());
        }
        bytes
    }

    #[test]
    fn a_journal_replays_and_an_interrupted_last_write_is_dropped_whole() {
        let b = sample();
        let (data, good, torn) = read(&b, u64::MAX).expect("reads");
        assert_eq!((good, torn), (b.len(), false));
        assert_eq!(data.stores[0].records.len(), 5);
        assert_eq!(data.stores[0].indexes[0].entries.len(), 5);
        // every cut inside the last frame: the four transactions before it, whole
        let last = frames(&b).unwrap().payloads.last().unwrap().0 - HEADER;
        for cut in last + 1..b.len() {
            let (data, good, torn) = read(&b[..cut], u64::MAX).expect("recovers");
            assert!(torn);
            assert_eq!(good, last);
            assert_eq!(data.stores[0].records.len(), 4);
        }
        // a flipped bit in the last frame: dropped; in an earlier one: damaged
        let mut x = b.clone();
        let n = x.len();
        x[n - 3] ^= 1;
        assert_eq!(read(&x, u64::MAX).unwrap().0.stores[0].records.len(), 4);
        let mut y = b.clone();
        y[last - 5] ^= 1;
        assert!(read(&y, u64::MAX).is_err());
        // zeros after the last frame (a file extended, not written): dropped
        let mut z = b.clone();
        z.extend_from_slice(&[0; 40]);
        let (_, good, torn) = read(&z, u64::MAX).unwrap();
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
                        b.extend_from_slice(&frame(&garbage).unwrap());
                    }
                }
            }
            if round % 7 == 0 {
                b = (0..next() % 200).map(|_| next() as u8).collect();
            }
            if read(&b, u64::MAX).is_ok() {
                accepted += 1;
            }
        }
        assert!(accepted > 0);
    }

    /// The audit's probe I: a length that lies in the middle of the file (its header's CRC fails) is damage, not an
    /// interrupted write: nothing after it is cut.
    #[test]
    fn a_lying_length_in_the_middle_is_damage() {
        let b = sample();
        let f = frames(&b).unwrap();
        for lie in [0x7FFF_FFF0u32, 0, 1, (b.len() * 4) as u32] {
            let mut x = b.clone();
            let second = f.payloads[1].0 - HEADER;
            x[second..second + 4].copy_from_slice(&lie.to_le_bytes());
            let g = frames(&x).unwrap();
            assert!(!g.torn && g.good == second, "{lie:#x}");
            assert!(read(&x, u64::MAX).is_err(), "{lie:#x}");
        }
        // the same lie in the last frame's header: damage too (only a header cut short, or a true header whose payload
        // is cut or garbled at the very end, is an interrupted write)
        let mut x = b.clone();
        let last = f.payloads.last().unwrap().0 - HEADER;
        x[last..last + 4].copy_from_slice(&0x7FFF_FFF0u32.to_le_bytes());
        assert!(read(&x, u64::MAX).is_err());
    }

    /// A small file whose indexes would be far bigger than the quota is refused before they are made.
    #[test]
    fn indexes_are_rebuilt_within_a_budget() {
        let b = sample();
        let (data, _, _) = read(&b, u64::MAX).unwrap();
        assert_eq!(data.live, data.recount());
        assert!(read(&b, data.live).is_ok());
        assert!(read(&b, data.live - 1).is_err());
        assert!(read(&b, 100).is_err());
    }
}
