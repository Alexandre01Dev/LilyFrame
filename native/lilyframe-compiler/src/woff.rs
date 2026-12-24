//! WOFF 1.0 fonts (W3C Recommendation, 13 December 2012) read back to the TrueType or OpenType file they pack, so
//! that the core's TrueType reader, the engine (FreeType, DirectWrite) and a bundle's `FACE` section only ever see an
//! sfnt: a site's `@font-face` WOFF is decoded once into a cache file named by the WOFF's bytes
//! ([`sfnt_file`]), and that file is the face's. The C# compiler (`LilyFrame.FrogEngine/Woff.cs`) does the same,
//! byte for byte and to the same path. A WOFF 2.0 file is decoded by `woff2.rs` into the same cache.

use crate::keep::Place;
use crate::site::combine;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// Whether `bytes` start as a WOFF 1.0 file does (`wOFF`).
pub fn is_woff(bytes: &[u8]) -> bool {
    bytes.len() >= 4 && &bytes[..4] == b"wOFF"
}

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([b[at], b[at + 1]])
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

const HEADER: usize = 44;
const ENTRY: usize = 20;

/// A table of the WOFF's directory.
#[derive(Clone, Copy)]
struct Table {
    tag: u32,
    offset: usize,
    compressed: usize,
    original: usize,
    checksum: u32,
}

/// The WOFF's flavor and tables, checked as the specification's conformance requirements ask (§3-§5): its length
/// field its size, the reserved field zero, every table inside the file, no table compressed to more than its size,
/// no tag twice; the sfnt they make no bigger than [`MAX_SFNT`].
fn read_directory(woff: &[u8]) -> Result<(u32, Vec<Table>), &'static str> {
    if woff.len() < HEADER || !is_woff(woff) {
        return Err("not a WOFF 1.0 file");
    }
    let flavor = u32_at(woff, 4);
    if u32_at(woff, 8) as usize != woff.len() {
        return Err("its length field is not its size");
    }
    let count = u16_at(woff, 12) as usize;
    if count == 0 {
        return Err("no tables");
    }
    if u16_at(woff, 14) != 0 {
        return Err("its reserved field is not zero");
    }
    if HEADER + count * ENTRY > woff.len() {
        return Err("its table directory runs past its end");
    }
    let mut tables = Vec::with_capacity(count);
    let mut size = 12 + 16 * count as u64;
    for i in 0..count {
        let table = read_table(woff, i, count)?;
        if tables.iter().any(|t: &Table| t.tag == table.tag) {
            return Err("a table twice");
        }
        size += (table.original as u64 + 3) & !3;
        if size > MAX_SFNT as u64 {
            return Err("too big a font");
        }
        tables.push(table);
    }
    Ok((flavor, tables))
}

/// The `i`-th of the directory's `count` entries: inside the file, past the directory, compressed to its size or less.
fn read_table(woff: &[u8], i: usize, count: usize) -> Result<Table, &'static str> {
    let at = HEADER + i * ENTRY;
    let table = Table {
        tag: u32_at(woff, at),
        offset: u32_at(woff, at + 4) as usize,
        compressed: u32_at(woff, at + 8) as usize,
        original: u32_at(woff, at + 12) as usize,
        checksum: u32_at(woff, at + 16),
    };
    if table.offset < HEADER + count * ENTRY || table.offset as u64 + table.compressed as u64 > woff.len() as u64 {
        return Err("a table runs outside the file");
    }
    if table.compressed > table.original {
        return Err("a table compressed to more than its size");
    }
    Ok(table)
}

/// The largest font a WOFF 1.0 or 2.0 file decodes to: the WOFF 2.0 converter's Chromium hands web fonts to (woff2's
/// kDefaultMaxSize, 30 MiB, with OTS's ratio below; neither is in the reference sources, the figures are theirs as
/// published). A WOFF2 of 463 bytes claimed 256 MiB and wrote them to the cache (audit of 2026-11-25, M11).
pub const MAX_SFNT: usize = 30 << 20;

/// How many times its file a font may decode to (OTS's kMaxPlausibleCompressionRatio, 100).
pub const MAX_RATIO: usize = 100;

/// The most a WOFF file of `file` bytes may decode to (`MAX_SFNT`, `MAX_RATIO`).
pub fn decoded_limit(file: usize) -> usize {
    MAX_SFNT.min(file.saturating_mul(MAX_RATIO))
}

/// The size of the sfnt a WOFF 1.0 file packs ([`to_sfnt`]'s length), from its directory alone; None for a file that
/// is not a well-formed WOFF 1.0.
pub fn sfnt_length(woff: &[u8]) -> Option<u64> {
    let (_, tables) = read_directory(woff).ok()?;
    Some(12 + 16 * tables.len() as u64 + tables.iter().map(|t| (t.original as u64 + 3) & !3).sum::<u64>())
}

/// The sfnt a WOFF 1.0 file packs (§6): its flavor and an offset table for its tables (search range, entry selector,
/// range shift), their records sorted by tag with their original checksums, then each table at a four-byte boundary
/// (zero padded) in the order the WOFF keeps them (the original font's): zlib-inflated when its compressed length is
/// below its original length, copied when they are equal. Err for a file that is not a well-formed WOFF 1.0 or a
/// table that does not inflate to its original length.
pub fn to_sfnt(woff: &[u8]) -> Result<Vec<u8>, &'static str> {
    let (flavor, tables) = read_directory(woff)?;
    if sfnt_length(woff).is_none_or(|l| l > decoded_limit(woff.len()) as u64) {
        return Err("too big a font");
    }
    let count = tables.len();
    let mut by_offset: Vec<usize> = (0..count).collect();
    by_offset.sort_by_key(|&i| tables[i].offset);
    let mut by_tag: Vec<usize> = (0..count).collect();
    by_tag.sort_by_key(|&i| tables[i].tag);
    let mut out = Vec::with_capacity(sfnt_length(woff).unwrap_or(0) as usize);
    let mut power = 1usize;
    let mut selector = 0u16;
    while power * 2 <= count {
        power *= 2;
        selector += 1;
    }
    out.extend_from_slice(&flavor.to_be_bytes());
    out.extend_from_slice(&(count as u16).to_be_bytes());
    out.extend_from_slice(&((power * 16) as u16).to_be_bytes());
    out.extend_from_slice(&selector.to_be_bytes());
    out.extend_from_slice(&((count * 16 - power * 16) as u16).to_be_bytes());
    out.resize(12 + 16 * count, 0);
    let mut offsets = vec![0usize; count];
    for &i in &by_offset {
        let table = tables[i];
        offsets[i] = out.len();
        let data = &woff[table.offset..table.offset + table.compressed];
        if table.compressed < table.original {
            let inflated = crate::zlib::zlib(data, table.original).map_err(|e| e.0)?;
            if inflated.len() != table.original {
                return Err("a table that does not inflate to its size");
            }
            out.extend_from_slice(&inflated);
        } else {
            out.extend_from_slice(data);
        }
        out.resize((out.len() + 3) & !3, 0);
    }
    for (n, &i) in by_tag.iter().enumerate() {
        let table = tables[i];
        let at = 12 + 16 * n;
        out[at..at + 4].copy_from_slice(&table.tag.to_be_bytes());
        out[at + 4..at + 8].copy_from_slice(&table.checksum.to_be_bytes());
        out[at + 8..at + 12].copy_from_slice(&(offsets[i] as u32).to_be_bytes());
        out[at + 12..at + 16].copy_from_slice(&(table.original as u32).to_be_bytes());
    }
    Ok(out)
}

/// FNV-1a (64 bits) of the WOFF's bytes: its cache file's name.
pub fn fnv1a(bytes: &[u8]) -> u64 {
    fnv1a_after(0xcbf2_9ce4_8422_2325, bytes)
}

/// `fnv1a` of what `hash` is of, followed by `bytes`: for what is read a piece at a time.
pub fn fnv1a_after(mut hash: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// The folder decoded fonts are kept in, `fonts` in LilyFrame's cache as FrogLight's start-up snapshots are kept in
/// its `startup` (froglight `snapshot.rs`): `LILYFRAME_CACHE` when it is set, else `%LOCALAPPDATA%\LilyFrame`, else
/// `~/.cache/lilyframe`. None without any of these variables.
pub fn cache_folder() -> Option<String> {
    let variable = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    let join = |a: &str, b: &str| if cfg!(windows) { combine(a, b) } else { std::path::Path::new(a).join(b).to_string_lossy().into_owned() };
    let root = match (variable("LILYFRAME_CACHE"), variable("LOCALAPPDATA")) {
        (Some(root), _) => root,
        (None, Some(local)) => join(&local, "LilyFrame"),
        (None, None) => join(&join(&variable("HOME")?, ".cache"), "lilyframe"),
    };
    // Not made absolute: Path.GetFullPath would expand short names (ALEXAN~1) where full_path does not.
    let folder = join(&root, "fonts");
    lilyframe_truetype::written_whole(&folder);
    Some(folder)
}

/// The cache file of a WOFF's sfnt: its FNV-1a in hexadecimal, `.otf` for CFF outlines (`OTTO`), `.ttf` otherwise.
pub fn cache_name(woff: &[u8]) -> String {
    let extension = if woff.len() >= 8 && &woff[4..8] == b"OTTO" { "otf" } else { "ttf" };
    format!("{:016x}.{extension}", fnv1a(woff))
}

/// The font file a site's `@font-face` source becomes: a WOFF 1.0 or WOFF 2.0 file's sfnt, decoded into the cache
/// ([`cache_folder`], [`cache_name`]) unless it is there already (a WOFF 1.0's of its size; a WOFF 2.0's, whose size
/// is known only once decoded, written whole or not at all), or in the folder of the page at `root` (keep.rs); a TrueType or OpenType face or collection itself;
/// anything else (an .eot, an SVG font) nothing. None too when the font does not decode or its sfnt cannot be written. Remembered per file, its size and its time of
/// change.
pub fn font_file(root: &str, file: &str) -> Option<String> {
    type Seen = HashMap<(Option<Place>, String), (u64, Option<std::time::SystemTime>, Option<String>)>;
    static SEEN: OnceLock<Mutex<Seen>> = OnceLock::new();
    let place = crate::keep::font_place(root, crate::keep::said_of_file(file));
    // (One held: the engine opens a font by its path, which it no longer has.)
    if let Some(held) = crate::held::held(file) {
        return font_in(held.as_ref(), &place?);
    }
    let meta = std::fs::metadata(file).ok()?;
    let stamp = (meta.len(), meta.modified().ok());
    let seen = SEEN.get_or_init(Default::default);
    let key = (place.clone(), file.to_string());
    if let Some((len, modified, result)) = seen.lock().unwrap().get(&key)
        && (*len, *modified) == stamp
    {
        return result.clone();
    }
    let result = decoded(file, place);
    seen.lock().unwrap().insert(key, (stamp.0, stamp.1, result.clone()));
    result
}

/// The most the font cache keeps (`trim_cache`): decoded fonts are tens of KB to a few MB, and a site's fonts could fill
/// a disk before (each WOFF2 of 463 bytes wrote 256 MiB, never taken out: audit of 2026-11-25, M11).
pub const CACHE_QUOTA: u64 = 256 << 20;

/// Marks a cached font used now, by its time of access, for `trim_cache` to take out those used longest ago first. Not by its
/// time of change, which DirectWrite reads when it is given a font's path and again when it opens it: a process that marked the
/// font in between made another lose it, its texts in Arial until it ended (5 in 100 of ten processes opening a page at once).
/// A font another process holds open may refuse: nothing is lost then.
fn touch(path: &str) {
    let mut how = std::fs::File::options();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Its attributes alone (FILE_WRITE_ATTRIBUTES), whoever has it open: a font in use was never marked used.
        how.access_mode(0x100).share_mode(7);
    }
    #[cfg(not(windows))]
    how.write(true);
    if let Ok(file) = how.open(path) {
        let _ = file.set_times(std::fs::FileTimes::new().set_accessed(std::time::SystemTime::now()));
    }
}

/// Brings the cache `folder` under `CACHE_QUOTA` once `kept` is written: its fonts (.ttf, .otf, and the .tmp a process
/// left) used longest ago taken out first, never `kept`; one that cannot be taken out (open: Windows keeps a font in use)
/// is left. The C# host's Woff.TrimCache: both write the same folder.
fn trim_cache(folder: &str, kept: &str) {
    trim_to(folder, kept, CACHE_QUOTA);
}

fn trim_to(folder: &str, kept: &str, quota: u64) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    let mut files: Vec<(std::time::SystemTime, u64, std::path::PathBuf)> = entries
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().and_then(|x| x.to_str()).is_some_and(|x| matches!(x, "ttf" | "otf" | "tmp")))
        .filter_map(|e| {
            let meta = e.metadata().ok()?;
            // (Written or used last, whichever is later: `touch`.)
            let used = meta.modified().into_iter().chain(meta.accessed()).max().unwrap_or(std::time::UNIX_EPOCH);
            meta.is_file().then(|| (used, meta.len(), e.path()))
        })
        .collect();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    if total <= quota {
        return;
    }
    // The oldest first; on a tie, by name, so that every host takes out the same.
    files.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.2.cmp(&b.2)));
    let kept = std::path::PathBuf::from(kept);
    for (_, length, path) in files {
        if total <= quota {
            break;
        }
        if path == kept {
            continue;
        }
        if std::fs::remove_file(&path).is_ok() {
            total -= length;
        }
    }
}

fn decoded(file: &str, place: Option<Place>) -> Option<String> {
    use std::io::Read;
    let mut magic = [0u8; 4];
    std::fs::File::open(file).ok()?.read_exact(&mut magic).ok()?;
    let version2 = &magic == b"wOF2";
    // A TrueType or OpenType face or collection as it is; anything else (an .eot, an SVG font, a page served in its
    // place) is not a font the host reads, and the engine must never be handed it (the C# host's Woff.Decoded).
    if !version2 && &magic != b"wOFF" {
        return is_sfnt(&magic).then(|| file.to_string());
    }
    cached(&std::fs::read(file).ok()?, &place?)
}

/// Whether a file that starts so is a TrueType or OpenType face, or a collection of them.
fn is_sfnt(magic: &[u8]) -> bool {
    magic == [0, 1, 0, 0] || magic == b"OTTO" || magic == b"true" || magic == b"ttcf"
}

/// The file of a font given by its bytes (a data: URL's), in `place` as a site's files are in the cache (`font_file`): a
/// WOFF's sfnt, a TrueType or OpenType face or collection as it is; None for anything else.
pub fn font_in(font: &[u8], place: &Place) -> Option<String> {
    let magic = font.get(..4)?;
    if magic == b"wOFF" || magic == b"wOF2" {
        return cached(font, place);
    }
    if !is_sfnt(magic) {
        return None;
    }
    let name = format!("{:016x}.{}", fnv1a(font), if magic == b"OTTO" { "otf" } else { "ttf" });
    let path = path_in(place, &name);
    if std::fs::metadata(&path).is_ok_and(|m| m.is_file() && m.len() == font.len() as u64) {
        touch(&path);
        return Some(path);
    }
    keep(&place.folder, path, font)
}

/// The path of the font `name` at a place.
fn path_in(place: &Place, name: &str) -> String {
    let (folder, name) = (&place.folder, &format!("{}{name}", place.site));
    if cfg!(windows) { combine(folder, name) } else { std::path::Path::new(folder).join(name).to_string_lossy().into_owned() }
}

/// A WOFF's sfnt at `place`, decoded unless it is there.
fn cached(woff: &[u8], place: &Place) -> Option<String> {
    let version2 = woff.starts_with(b"wOF2");
    // A WOFF 1.0's sfnt size is in its directory; a WOFF 2.0's (its glyf rebuilt) only in the file once written.
    let length = if version2 { None } else { Some(sfnt_length(woff)?) };
    let path = path_in(place, &cache_name(woff));
    if std::fs::metadata(&path).is_ok_and(|m| m.is_file() && length.map_or(m.len() > 0, |l| m.len() == l)) {
        touch(&path);
        return Some(path);
    }
    let sfnt = if version2 { crate::woff2::to_sfnt(woff).ok()? } else { to_sfnt(woff).ok()? };
    keep(&place.folder, path, &sfnt)
}

/// Writes a font in the cache, at `path`; None when it cannot be.
fn keep(folder: &str, path: String, sfnt: &[u8]) -> Option<String> {
    std::fs::create_dir_all(folder).ok()?;
    // Written aside then renamed: another process reading the cache never sees half a font.
    let temporary = format!("{path}.{}.tmp", std::process::id());
    std::fs::write(&temporary, sfnt).ok()?;
    if std::fs::rename(&temporary, &path).is_err() {
        let _ = std::fs::remove_file(&temporary);
        // Another process's copy, open (a font in use cannot be replaced on Windows): the same bytes.
        if !std::fs::metadata(&path).is_ok_and(|m| m.len() == sfnt.len() as u64) {
            return None;
        }
    }
    trim_cache(folder, &path);
    Some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `LilyFrame ` repeated to 64 bytes, zlib-compressed (Node's `zlib.deflateSync`, level 9): 21 bytes.
    const LILY_64_ZLIB: [u8; 21] = [
        0x78, 0xda, 0xf3, 0xc9, 0xcc, 0xa9, 0x74, 0x2b, 0x4a, 0xcc, 0x4d, 0x55, 0xf0, 0x21, 0x8b, 0x05, 0x00, 0xfb, 0xc2, 0x17, 0x79,
    ];

    fn lily_64() -> Vec<u8> {
        (0..64).map(|i| b"LilyFrame "[i % 10]).collect()
    }

    /// A WOFF of `tables` (tag, original checksum, original length, the bytes stored), stored in that order, its
    /// directory sorted by tag.
    fn woff(flavor: &[u8; 4], tables: &[(&[u8; 4], u32, usize, &[u8])]) -> Vec<u8> {
        let count = tables.len();
        let mut data = Vec::new();
        let mut entries = Vec::new();
        for (n, &(tag, checksum, original, stored)) in tables.iter().enumerate() {
            let offset = HEADER + count * ENTRY + data.len();
            entries.push((*tag, offset as u32, stored.len() as u32, original as u32, checksum));
            data.extend_from_slice(stored);
            // Each table at a four-byte boundary; the last one unpadded.
            if n + 1 < count {
                data.resize((data.len() + 3) & !3, 0);
            }
        }
        entries.sort_by_key(|e| e.0);
        let length = HEADER + count * ENTRY + data.len();
        let mut out = Vec::new();
        out.extend_from_slice(b"wOFF");
        out.extend_from_slice(flavor);
        out.extend_from_slice(&(length as u32).to_be_bytes());
        out.extend_from_slice(&(count as u16).to_be_bytes());
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(&0u32.to_be_bytes()); // totalSfntSize: not read
        out.extend_from_slice(&[0, 1, 0, 0]); // version 1.0
        out.extend_from_slice(&[0; 20]); // no metadata, no private data
        for (tag, offset, compressed, original, checksum) in entries {
            out.extend_from_slice(&tag);
            for v in [offset, compressed, original, checksum] {
                out.extend_from_slice(&v.to_be_bytes());
            }
        }
        out.extend_from_slice(&data);
        out
    }

    /// The test font: `head` stored as is (6 bytes, so padded), then `cmap` compressed; the directory has `cmap` first.
    fn sample() -> Vec<u8> {
        woff(b"\0\x01\0\0", &[(b"head", 0x1111_1111, 6, &[1, 2, 3, 4, 5, 6]), (b"cmap", 0x2222_2222, 64, &LILY_64_ZLIB)])
    }

    #[test]
    fn decodes_a_stored_and_a_compressed_table() {
        let sfnt = to_sfnt(&sample()).unwrap();
        let mut expected = vec![0, 1, 0, 0, 0, 2, 0, 32, 0, 1, 0, 0];
        expected.extend_from_slice(b"cmap");
        expected.extend_from_slice(&[0x22, 0x22, 0x22, 0x22, 0, 0, 0, 52, 0, 0, 0, 64]);
        expected.extend_from_slice(b"head");
        expected.extend_from_slice(&[0x11, 0x11, 0x11, 0x11, 0, 0, 0, 44, 0, 0, 0, 6]);
        expected.extend_from_slice(&[1, 2, 3, 4, 5, 6, 0, 0]);
        expected.extend_from_slice(&lily_64());
        assert_eq!(sfnt, expected);
        assert_eq!(sfnt_length(&sample()), Some(116));
    }

    #[test]
    fn offset_table_for_more_tables() {
        let tables: Vec<([u8; 4], Vec<u8>)> = (0..5u8).map(|i| ([b'a' + i, b'b', b'c', b'd'], vec![i; 4])).collect();
        let list: Vec<(&[u8; 4], u32, usize, &[u8])> = tables.iter().map(|(t, d)| (t, 0, 4, d.as_slice())).collect();
        let sfnt = to_sfnt(&woff(b"OTTO", &list)).unwrap();
        // 5 tables: search range 4 × 16, entry selector 2, range shift 5 × 16 − 64.
        assert_eq!(&sfnt[..12], &[b'O', b'T', b'T', b'O', 0, 5, 0, 64, 0, 2, 0, 16]);
        assert_eq!(sfnt.len(), 12 + 5 * 16 + 5 * 4);
    }

    #[test]
    fn refuses_what_is_not_a_well_formed_woff() {
        let good = sample();
        assert!(to_sfnt(&good[..good.len() - 1]).is_err(), "length field not the size");
        let mut reserved = good.clone();
        reserved[15] = 1;
        assert!(to_sfnt(&reserved).is_err(), "reserved field");
        let mut bigger = good.clone();
        // cmap's compressed length (21) above its original length (64 -> 20).
        bigger[HEADER + 12..HEADER + 16].copy_from_slice(&20u32.to_be_bytes());
        assert!(to_sfnt(&bigger).is_err(), "compressed above original");
        let mut corrupt = good.clone();
        let last = corrupt.len() - 1;
        corrupt[last] ^= 0xFF;
        assert!(to_sfnt(&corrupt).is_err(), "Adler-32");
        assert!(to_sfnt(b"wOF2\0\0\0\0").is_err());
        assert!(!is_woff(b"\0\x01\0\0"));
    }

    /// A font used again is marked so, and is not one changed: a program that has just been given its path would not open it.
    #[test]
    fn a_font_used_again_is_not_changed() {
        let dir = std::env::temp_dir().join(format!("lf-woff-used-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let day = |n: u64| std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000 + n * 86_400);
        let at = |name: &str| dir.join(name).to_string_lossy().into_owned();
        for (n, name) in ["a.ttf", "b.ttf", "c.ttf"].iter().enumerate() {
            std::fs::write(at(name), [0; 100]).unwrap();
            let times = std::fs::FileTimes::new().set_modified(day(n as u64)).set_accessed(day(n as u64));
            std::fs::File::options().write(true).open(at(name)).unwrap().set_times(times).unwrap();
        }
        touch(&at("a.ttf"));
        let told = std::fs::metadata(at("a.ttf")).unwrap();
        assert_eq!(told.modified().unwrap(), day(0));
        // (Written, not left to the system, which may keep no such times.)
        assert!(told.accessed().unwrap() > day(1000), "{:?}", told.accessed());
        // The oldest was used last: the next one goes.
        trim_to(&dir.to_string_lossy(), &at("c.ttf"), 200);
        let left = ["a.ttf", "b.ttf", "c.ttf"].map(|name| std::path::Path::new(&at(name)).exists());
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(left, [true, false, true]);
    }

    #[test]
    fn cache_name_by_bytes_and_flavor() {
        assert_eq!(fnv1a(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a(b"a"), 0xaf63_dc4c_8601_ec8c);
        // The C# test font is the same 113 bytes; WoffTests asserts the same name.
        assert_eq!(sample().len(), 113);
        assert_eq!(cache_name(&sample()), "8e1c8677fc196cb7.ttf");
        let otf = woff(b"OTTO", &[(b"CFF ", 0, 4, &[1, 2, 3, 4])]);
        assert!(cache_name(&otf).ends_with(".otf"));
    }

    #[test]
    fn font_file_decodes_into_the_cache() {
        let folder = std::env::temp_dir().join(format!("lilyframe-woff-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("a.woff");
        std::fs::write(&file, sample()).unwrap();
        let ttf = folder.join("b.ttf");
        std::fs::write(&ttf, [0, 1, 0, 0]).unwrap();
        let woff2 = folder.join("c.woff2");
        std::fs::write(&woff2, b"wOF2....").unwrap();
        let eot = folder.join("d.eot");
        std::fs::write(&eot, [0x10, 0x20, 0x00, 0x00, 0x01, 0x00, 0x02, 0x00]).unwrap();
        // SAFETY: the only test of this crate that reads or sets LILYFRAME_CACHE.
        unsafe { std::env::set_var("LILYFRAME_CACHE", folder.join("cache")) };
        let decoded = font_file("", &file.to_string_lossy()).expect("decoded");
        assert!(decoded.ends_with(&cache_name(&sample())), "{decoded}");
        assert!(std::path::Path::new(&decoded).starts_with(folder.join("cache").join("fonts")), "{decoded}");
        assert_eq!(std::fs::read(&decoded).unwrap(), to_sfnt(&sample()).unwrap());
        assert_eq!(font_file("", &ttf.to_string_lossy()).as_deref(), Some(&*ttf.to_string_lossy()));
        assert_eq!(font_file("", &woff2.to_string_lossy()), None, "a WOFF 2.0 that does not decode");
        assert_eq!(font_file("", &eot.to_string_lossy()), None, "not an sfnt (an .eot)");
        unsafe { std::env::remove_var("LILYFRAME_CACHE") };
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// VS Code's Seti icon font, when the test site is on this machine: its sfnt is read by the TrueType reader and
    /// has the icons (U+E001…).
    #[test]
    fn seti_when_present() {
        let path = r"C:\Users\Alexandre\RiderProjects\vscode-web-nochat\extensions\theme-seti\icons\seti.woff";
        let Ok(woff) = std::fs::read(path) else { return };
        let sfnt = to_sfnt(&woff).unwrap();
        assert_eq!(sfnt.len() as u64, sfnt_length(&woff).unwrap());
        let font = crate::truetype::TrueType::parse(&sfnt).expect("an sfnt the TrueType reader reads");
        assert!(font.has(0xE001) && font.advance(0xE001, 16.0).is_some());
    }
}
