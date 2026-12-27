//! The code cache: what a JS engine compiled from a page's script or module, kept on disk so that the next world that
//! loads the same source (of the same site, for a page of the web; any host) skips parsing and compiling it. V8 keeps its code cache (taken some
//! seconds after the compile, with the functions the page has run meanwhile: v8world.rs); QuickJS its bytecode, in the
//! envelope sites' bytecode files have (lilyjs.c), read lazily from the mapped file.
//!
//! One file per source: `<engine>-<FNV-1a of the source>-<its length>-<m|s>.bin` (`<m|s>.<site>.bin` for what is one
//! site's: `Site`), in `<cache>/js`, where `<cache>` is
//! LILYFRAME_CACHE, else LilyFrame's in the local application data (Windows), else ~/.cache/lilyframe (as the site
//! fonts' and FrogLight's start-up snapshots). Only sources of `MIN_SOURCE` bytes or more (a small one compiles faster
//! than its file is read), and only those of a resource (`cacheable`): not an inline script, a timer's string or a
//! javascript: URL, which a page makes as it likes. LFJS_CODE_CACHE=0 turns it off, LFJS_CODE_CACHE=<folder> puts it
//! there; LFJS_CODE_CACHE_MB bounds it (256 by default); LFJS_TRACE_CODE_CACHE=1 says what it does on the error output.
//!
//! What an engine reads back is code it runs, and neither V8 nor QuickJS checks it as it would a hostile input; so:
//! - the folder is the user's own, checked as such and not believed (private_dir.rs: on Windows owned by the user, one
//!   protected entry granting the user, not a reparse point, held while used; 0700 and the user's elsewhere); one that
//!   is not is moved aside, and what was in it never read;
//! - each file is sealed with a key of this user's (32 random bytes from the system, `key` in the folder): on Windows
//!   kept under DPAPI (the user's scope), so that a key planted by another does not open and is made again; elsewhere a
//!   0600 file read relative to the checked folder. After the engine's bytes, a trailer naming the engine and its
//!   version, this bridge's build (its ABI, version, architecture and a fingerprint of its engine's sources and of how
//!   they were compiled: build.rs), the kind of source (script or module), the source's length and keyed digest, then a
//!   tag, SipHash-2-4 with a 128-bit output keyed by the key, over the bytes and the trailer. SipHash rather than
//!   HMAC-SHA-256: a QuickJS cache of 41 MB is checked at each start in about 25 ms (an audit measured CNG's HMAC at the
//!   same cost; the key's protection matters more than the MAC);
//! - a file whose tag, engine, build, kind or source differs (damaged, of another build, another source's copied over
//!   it, made with another key) is refused, removed, and written again from the source;
//! - the folder is bounded: past its quota, the files used longest ago go (a hit marks its file used); files of another
//!   version of the same engine unused for two days go, and temporary files left an hour.

use std::path::{Path, PathBuf};

/// The smallest source worth a cache file.
pub const MIN_SOURCE: usize = 16 * 1024;

/// The largest cache file read (a bigger one is refused).
const MAX_FILE: u64 = 512 << 20;

/// The cache's folder, or None when it is off or no folder can be named (read at each compile of a source big enough:
/// a test may set it).
pub fn dir() -> Option<PathBuf> {
    let variable = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    match variable("LFJS_CODE_CACHE") {
        Some(v) if v == "0" => return None,
        Some(v) if v != "1" => return Some(PathBuf::from(v)),
        _ => {}
    }
    let root = match (variable("LILYFRAME_CACHE"), variable("LOCALAPPDATA")) {
        (Some(root), _) => PathBuf::from(root),
        (None, Some(local)) => Path::new(&local).join("LilyFrame"),
        (None, None) => Path::new(&variable("HOME")?).join(".cache").join("lilyframe"),
    };
    Some(root.join("js"))
}

/// Whether a script named so is one worth caching: a resource's (a file, a URL), not a source a page makes up (an
/// inline script or module, a timer's string, a javascript: URL, data:, a blob: worker), whose files a page could
/// multiply and with them push out other sites' within the quota.
pub fn cacheable(name: &str) -> bool {
    !(name.is_empty()
        || name == "<script>"
        || name == "timer"
        || name.ends_with("(inline script)")
        || name.contains("#inline-module-")
        || name.starts_with("javascript:")
        || name.starts_with("data:")
        || name.starts_with("blob:"))
}

/// Whose entries a page's scripts read and write: a page of the web's its site's (an iframe's its own in the page around
/// it), so that a site cannot tell by how fast a script compiles that another one ran it; every other page the same ones.
pub type Site = [u8; 16];
pub const EVERY: Site = [0; 16];

/// The host's rule (`lfjs_keep_rule`): whether what the script `name`d so holds may be kept on the disk, by what its
/// answer said (a page's own script, inline, by no answer of its own), and whose the entries of the page running on this
/// thread are. Without one, everything may, as every page's.
pub type KeptRule = unsafe extern "C" fn(name: *const u8, length: usize) -> std::ffi::c_int;
pub type SiteRule = unsafe extern "C" fn(site: *mut u8) -> std::ffi::c_int;
static KEEP: std::sync::OnceLock<(KeptRule, SiteRule)> = std::sync::OnceLock::new();

pub fn set_keep_rule(kept: KeptRule, site: SiteRule) {
    let _ = KEEP.set((kept, site));
}

thread_local! {
    /// On a worker's thread, what `site` was where it was made: the host knows no page there.
    static MADE_BY: std::cell::Cell<Option<Option<Site>>> = const { std::cell::Cell::new(None) };
}

/// This thread is a worker's, made by a page whose entries are `site`'s.
pub fn made_by(site: Option<Site>) {
    MADE_BY.set(Some(site));
}

/// Whose entries the scripts that run on this thread have; None when they have none.
pub fn site() -> Option<Site> {
    MADE_BY.get().unwrap_or_else(|| {
        let mut site = EVERY;
        // SAFETY: the host's function, given 16 bytes.
        KEEP.get().is_none_or(|(_, of)| unsafe { of(site.as_mut_ptr()) } != 0).then_some(site)
    })
}

/// Whose entry what the script `name` holds is, when the host's rule has it kept; None: neither its code's cache read or
/// written nor its text mapped from the cache's folder.
pub fn may_keep(name: &str) -> Option<Site> {
    // SAFETY: the host's function, given `name`'s bytes.
    let kept = KEEP.get().is_none_or(|(kept, _)| unsafe { kept(name.as_ptr(), name.len()) } != 0);
    if kept { site() } else { None }
}

/// The file `path` of a source as `site`'s own.
fn of_site(path: PathBuf, site: Site) -> PathBuf {
    if site == EVERY { path } else { path.with_extension(format!("{:032x}.bin", u128::from_be_bytes(site))) }
}

/// Whether LFJS_TRACE_CODE_CACHE asks for a line on each hit, miss and write.
pub fn tracing() -> bool {
    static TRACE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *TRACE.get_or_init(|| std::env::var_os("LFJS_TRACE_CODE_CACHE").is_some())
}

/// FNV-1a, 64 bits (the bytecode envelopes' hash of a source; the cache files' names; not a check of anything).
pub fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// The cache file of a source in `dir` for this engine (`engine`: a name without a path separator), or None when the
/// source is too small to be worth one.
pub fn path_in(dir: &Path, engine: &str, source: &[u8], module: bool) -> Option<PathBuf> {
    (source.len() >= MIN_SOURCE).then(|| file_in(dir, engine, source, module))
}

/// The cache file of a source in `dir`, whatever its size.
fn file_in(dir: &Path, engine: &str, source: &[u8], module: bool) -> PathBuf {
    file_and_hash_in(dir, engine, source, module).0
}

/// The same name hash also identifies a candidate for mapped_source. Both the
/// source mapping and the sealed cache are still verified independently.
pub(crate) fn file_and_hash_in(dir: &Path, engine: &str, source: &[u8], module: bool) -> (PathBuf, u64) {
    let hash = fnv1a(source);
    (dir.join(format!("{engine}-{hash:016x}-{}-{}.bin", source.len(), if module { 'm' } else { 's' })), hash)
}

/// The cache file of a source for `site`, in the cache's folder; None when the cache is off or the source too small.
pub fn path(engine: &str, source: &[u8], module: bool, site: Site) -> Option<PathBuf> {
    if source.len() < MIN_SOURCE {
        return None;
    }
    Some(of_site(path_in(&dir()?, engine, source, module)?, site))
}

/// Removes a file the engine or the seal refused.
pub fn forget(path: &Path) {
    let _ = std::fs::remove_file(path);
}

/// One line on the error output when tracing.
pub fn trace(what: &str, path: &Path, bytes: usize) {
    if tracing() {
        eprintln!("lfjs code cache: {what} {} ({} KB)", path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default(), bytes / 1024);
    }
}

// ---- SipHash-2-4, 128-bit output (Aumasson and Bernstein's reference, siphash.c, CC0: its rounds and constants). ----

/// A keyed SipHash-2-4, fed in pieces (the parts of a sealed file): 128-bit output (`finish`), or 64-bit (`finish64`,
/// the tests' comparison with std's SipHasher).
struct Sip {
    v: [u64; 4],
    tail: [u8; 8],
    ntail: usize,
    length: u64,
}

impl Sip {
    fn with_output(key: &[u8; 16], wide: bool) -> Sip {
        let k0 = u64::from_le_bytes(key[..8].try_into().unwrap());
        let k1 = u64::from_le_bytes(key[8..].try_into().unwrap());
        let v1 = 0x646f_7261_6e64_6f6d ^ k1 ^ if wide { 0xee } else { 0 };
        let v = [0x736f_6d65_7073_6575 ^ k0, v1, 0x6c79_6765_6e65_7261 ^ k0, 0x7465_6462_7974_6573 ^ k1];
        Sip { v, tail: [0; 8], ntail: 0, length: 0 }
    }

    fn new(key: &[u8; 16]) -> Sip {
        Sip::with_output(key, true)
    }

    fn round(v: &mut [u64; 4]) {
        v[0] = v[0].wrapping_add(v[1]);
        v[1] = v[1].rotate_left(13) ^ v[0];
        v[0] = v[0].rotate_left(32);
        v[2] = v[2].wrapping_add(v[3]);
        v[3] = v[3].rotate_left(16) ^ v[2];
        v[0] = v[0].wrapping_add(v[3]);
        v[3] = v[3].rotate_left(21) ^ v[0];
        v[2] = v[2].wrapping_add(v[1]);
        v[1] = v[1].rotate_left(17) ^ v[2];
        v[2] = v[2].rotate_left(32);
    }

    fn block(&mut self, m: u64) {
        self.v[3] ^= m;
        Sip::round(&mut self.v);
        Sip::round(&mut self.v);
        self.v[0] ^= m;
    }

    fn write(&mut self, mut data: &[u8]) {
        self.length = self.length.wrapping_add(data.len() as u64);
        if self.ntail > 0 {
            let take = (8 - self.ntail).min(data.len());
            self.tail[self.ntail..self.ntail + take].copy_from_slice(&data[..take]);
            self.ntail += take;
            data = &data[take..];
            if self.ntail < 8 {
                return;
            }
            self.block(u64::from_le_bytes(self.tail));
            self.ntail = 0;
        }
        let mut chunks = data.chunks_exact(8);
        for c in &mut chunks {
            self.block(u64::from_le_bytes(c.try_into().unwrap()));
        }
        let rest = chunks.remainder();
        self.tail[..rest.len()].copy_from_slice(rest);
        self.ntail = rest.len();
    }

    fn last_block(&mut self) {
        let mut last = [0u8; 8];
        last[..self.ntail].copy_from_slice(&self.tail[..self.ntail]);
        let b = u64::from_le_bytes(last) | (self.length << 56);
        self.block(b);
    }

    fn finish(mut self) -> [u8; 16] {
        self.last_block();
        self.v[2] ^= 0xee;
        for _ in 0..4 {
            Sip::round(&mut self.v);
        }
        let a = self.v[0] ^ self.v[1] ^ self.v[2] ^ self.v[3];
        self.v[1] ^= 0xdd;
        for _ in 0..4 {
            Sip::round(&mut self.v);
        }
        let b = self.v[0] ^ self.v[1] ^ self.v[2] ^ self.v[3];
        let mut out = [0u8; 16];
        out[..8].copy_from_slice(&a.to_le_bytes());
        out[8..].copy_from_slice(&b.to_le_bytes());
        out
    }

    #[cfg(test)]
    fn finish64(mut self) -> u64 {
        self.last_block();
        self.v[2] ^= 0xff;
        for _ in 0..4 {
            Sip::round(&mut self.v);
        }
        self.v[0] ^ self.v[1] ^ self.v[2] ^ self.v[3]
    }
}

fn sip128(key: &[u8; 16], parts: &[&[u8]]) -> [u8; 16] {
    let mut s = Sip::new(key);
    for p in parts {
        s.write(p);
    }
    s.finish()
}

// ---- The folder and its key. ----

/// The system's random bytes.
fn random(out: &mut [u8]) -> bool {
    #[cfg(windows)]
    {
        #[link(name = "bcrypt")]
        unsafe extern "system" {
            fn BCryptGenRandom(algorithm: *mut std::ffi::c_void, buffer: *mut u8, length: u32, flags: u32) -> i32;
        }
        const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 2;
        // SAFETY: a buffer of `out.len()` bytes to fill.
        unsafe { BCryptGenRandom(std::ptr::null_mut(), out.as_mut_ptr(), out.len() as u32, BCRYPT_USE_SYSTEM_PREFERRED_RNG) == 0 }
    }
    #[cfg(not(windows))]
    {
        use std::io::Read;
        std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(out)).is_ok()
    }
}

/// The key as its file keeps it: under DPAPI for this user (Windows), as it is elsewhere (the file is 0600).
fn close_key(key: &[u8; 32]) -> Option<Vec<u8>> {
    #[cfg(windows)]
    {
        dpapi::protect(key)
    }
    #[cfg(not(windows))]
    {
        Some(key.to_vec())
    }
}

/// The key in a key file's bytes; None when they do not open (another's, damaged, of another length) or give the key
/// of all zeros (what a file cut by a crash may hold).
fn open_key(bytes: &[u8]) -> Option<[u8; 32]> {
    #[cfg(windows)]
    let plain = dpapi::unprotect(bytes)?;
    #[cfg(not(windows))]
    let plain = bytes.to_vec();
    let key = <[u8; 32]>::try_from(plain.as_slice()).ok()?;
    (key != [0u8; 32]).then_some(key)
}

#[cfg(windows)]
mod dpapi {
    use std::ffi::c_void;

    #[repr(C)]
    struct Blob {
        size: u32,
        data: *mut u8,
    }

    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CryptProtectData(input: *const Blob, description: *const u16, entropy: *const Blob, reserved: *mut c_void, prompt: *mut c_void, flags: u32, output: *mut Blob) -> i32;
        fn CryptUnprotectData(input: *const Blob, description: *mut *mut u16, entropy: *const Blob, reserved: *mut c_void, prompt: *mut c_void, flags: u32, output: *mut Blob) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(memory: *mut c_void) -> *mut c_void;
    }

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 1;
    /// What the blob is bound to besides the user: this use (another program's DPAPI blob does not open as a key).
    const ENTROPY: &[u8] = b"LilyFrame JS code cache key, 2026-11-25";

    fn call(input: &[u8], protect: bool) -> Option<Vec<u8>> {
        let blob = Blob { size: input.len() as u32, data: input.as_ptr() as *mut u8 };
        let entropy = Blob { size: ENTROPY.len() as u32, data: ENTROPY.as_ptr() as *mut u8 };
        let mut out = Blob { size: 0, data: std::ptr::null_mut() };
        // SAFETY: blobs over live slices (only read); the output freed with LocalFree.
        unsafe {
            let ok = if protect {
                CryptProtectData(&blob, std::ptr::null(), &entropy, std::ptr::null_mut(), std::ptr::null_mut(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
            } else {
                CryptUnprotectData(&blob, std::ptr::null_mut(), &entropy, std::ptr::null_mut(), std::ptr::null_mut(), CRYPTPROTECT_UI_FORBIDDEN, &mut out)
            };
            if ok == 0 || out.data.is_null() {
                return None;
            }
            let bytes = std::slice::from_raw_parts(out.data, out.size as usize).to_vec();
            if !protect {
                std::ptr::write_bytes(out.data, 0, out.size as usize);
            }
            LocalFree(out.data.cast());
            Some(bytes)
        }
    }

    pub fn protect(key: &[u8; 32]) -> Option<Vec<u8>> {
        call(key, true)
    }

    pub fn unprotect(bytes: &[u8]) -> Option<Vec<u8>> {
        call(bytes, false)
    }
}

/// This user's key for the folder: read from its `key` file, made there the first time, made again when the file does
/// not open as this user's key (planted, damaged, another's); None when the folder is not the user's own
/// (private_dir.rs) or no key can be had.
static KEYS: std::sync::Mutex<Vec<(PathBuf, [u8; 32])>> = std::sync::Mutex::new(Vec::new());

fn key_of(dir: &Path) -> Option<[u8; 32]> {
    let mut keys = KEYS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, k)) = keys.iter().find(|(d, _)| d == dir) {
        return Some(*k);
    }
    if !crate::private_dir::claim(dir) {
        return None;
    }
    use crate::private_dir::Read;
    for _ in 0..40 {
        match crate::private_dir::read(dir, "key", 4096) {
            Read::Data(bytes) => match open_key(&bytes) {
                Some(k) => {
                    keys.push((dir.to_path_buf(), k));
                    return Some(k);
                }
                None => {
                    trace("key refused, made again", &dir.join("key"), bytes.len());
                    crate::private_dir::remove(dir, "key");
                }
            },
            Read::Refused => {
                trace("key file refused, made again", &dir.join("key"), 0);
                crate::private_dir::remove(dir, "key");
            }
            // (Another process putting its key in place.)
            Read::Busy => std::thread::sleep(std::time::Duration::from_millis(5)),
            Read::Missing => {
                let mut k = [0u8; 32];
                if !random(&mut k) {
                    return None;
                }
                let bytes = close_key(&k)?;
                if crate::private_dir::create(dir, "key", &bytes) {
                    keys.push((dir.to_path_buf(), k));
                    return Some(k);
                }
                // (Another process made one meanwhile: that one is read.)
            }
        }
    }
    None
}

// ---- Sealing. ----

const MAGIC: &[u8; 8] = b"LFJSCC3\0";
const FORMAT: u32 = 3;
const TRAILER_FIXED: usize = 4 + 16 + 8 + 8 + 4 + 16 + 4 + 8;

/// What a file is sealed for besides its engine and source: this bridge's ABI and version, the architecture, and the
/// fingerprint build.rs takes of the engine's sources and of how they were compiled.
fn build_id() -> &'static str {
    static ID: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    ID.get_or_init(|| {
        let endian = if cfg!(target_endian = "little") { "le" } else { "be" };
        format!(
            "{}:{}:{}-{}-{endian}:{}",
            crate::LFJS_ABI_VERSION,
            env!("CARGO_PKG_VERSION"),
            std::env::consts::ARCH,
            usize::BITS,
            env!("LFJS_BUILD_FINGERPRINT")
        )
    })
}

/// A source as a cache file is sealed for: its length and its digest, keyed with the folder's key (16 bytes: what is
/// kept of the 15 MB of a source while V8's cache waits to be taken).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SourceId {
    digest: [u8; 16],
    length: usize,
}

/// A source's id for the cache file `path` (the key of that file's folder); None when the folder has no key.
pub fn source_id(path: &Path, source: &[u8]) -> Option<SourceId> {
    let key = key_of(path.parent()?)?;
    Some(id_with(&key, source))
}

fn id_with(key: &[u8; 32], source: &[u8]) -> SourceId {
    SourceId { digest: sip128(key[16..].try_into().unwrap(), &[source]), length: source.len() }
}

/// What the trailer names: the engine, the build, the kind of source.
fn named(engine: &str, build: &str, module: bool) -> String {
    format!("{engine}\n{build}\n{}", if module { "module" } else { "script" })
}

/// The trailer after a payload, its tag included: the engine, build and kind it is for, the source's length and keyed
/// digest, the payload's length, then SipHash-128 over the payload and all of that.
fn seal(key: &[u8; 32], what: &str, source: &SourceId, payload: &[u8]) -> Vec<u8> {
    let k1: &[u8; 16] = key[..16].try_into().unwrap();
    let mut t = Vec::with_capacity(what.len() + TRAILER_FIXED);
    t.extend_from_slice(what.as_bytes());
    t.extend_from_slice(&(what.len() as u32).to_le_bytes());
    t.extend_from_slice(&source.digest);
    t.extend_from_slice(&(source.length as u64).to_le_bytes());
    t.extend_from_slice(&(payload.len() as u64).to_le_bytes());
    t.extend_from_slice(&FORMAT.to_le_bytes());
    let tag = sip128(k1, &[payload, &t]);
    t.extend_from_slice(&tag);
    t.extend_from_slice(&((t.len() + 4 + 8) as u32).to_le_bytes());
    t.extend_from_slice(MAGIC);
    t
}

/// The length of a sealed file's payload when the file is for `what` (engine, build, kind) and this source and its tag
/// holds; None otherwise.
fn unseal(key: &[u8; 32], what: &str, source: &SourceId, file: &[u8]) -> Option<usize> {
    let k1: &[u8; 16] = key[..16].try_into().unwrap();
    let n = file.len();
    if n < TRAILER_FIXED || &file[n - 8..] != MAGIC {
        return None;
    }
    let trailer = u32::from_le_bytes(file[n - 12..n - 8].try_into().unwrap()) as usize;
    if trailer < TRAILER_FIXED || trailer > n {
        return None;
    }
    let t = &file[n - trailer..n - 12];
    let wl = u32::from_le_bytes(t.get(what.len()..what.len() + 4)?.try_into().ok()?) as usize;
    if wl != what.len() || &t[..wl] != what.as_bytes() {
        return None;
    }
    let rest = &t[wl + 4..];
    if rest.len() != 16 + 8 + 8 + 4 + 16 {
        return None;
    }
    let payload_len = u64::from_le_bytes(rest[24..32].try_into().unwrap()) as usize;
    if payload_len != n - trailer
        || rest[..16] != source.digest
        || u64::from_le_bytes(rest[16..24].try_into().unwrap()) != source.length as u64
        || u32::from_le_bytes(rest[32..36].try_into().unwrap()) != FORMAT
    {
        return None;
    }
    let tagged = &t[..t.len() - 16];
    (sip128(k1, &[&file[..payload_len], tagged]) == rest[36..52]).then_some(payload_len)
}

/// Writes a sealed cache file whole or not at all (a temporary name of its own, then renamed over it: a world reading
/// it meanwhile, in this process or another, sees the old file or the new one), then keeps the folder within its
/// bounds; false when it could not.
pub fn store(path: &Path, engine: &str, module: bool, source: &SourceId, payload: &[u8]) -> bool {
    let Some(dir) = path.parent() else { return false };
    let Some(key) = key_of(dir) else { return false };
    let trailer = seal(&key, &named(engine, build_id(), module), source, payload);
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let temporary = dir.join(crate::private_dir::temporary_name(&name));
    let written = std::fs::OpenOptions::new().write(true).create_new(true).open(&temporary).and_then(|mut f| {
        use std::io::Write;
        f.write_all(payload)?;
        f.write_all(&trailer)
    });
    if written.is_err() || std::fs::rename(&temporary, path).is_err() {
        let _ = std::fs::remove_file(&temporary);
        return false;
    }
    trace("written", path, payload.len());
    housekeep(dir, engine);
    true
}

/// The payload of a cache file sealed for this engine, build, kind and source; None (the file removed when it was
/// there) otherwise.
pub fn load(path: &Path, engine: &str, module: bool, source: &SourceId) -> Option<Vec<u8>> {
    // (The folder claimed, and its key had, before any of its files is read.)
    let key = key_of(path.parent()?)?;
    let size = std::fs::metadata(path).ok()?.len();
    if size > MAX_FILE {
        trace("refused (too big)", path, 0);
        forget(path);
        return None;
    }
    let mut file = std::fs::read(path).ok()?;
    match unseal(&key, &named(engine, build_id(), module), source, &file) {
        Some(n) => {
            file.truncate(n);
            mark_used(path);
            Some(file)
        }
        None => {
            trace("refused", path, file.len());
            forget(path);
            None
        }
    }
}

// ---- Sources mapped (V8's). ----

/// The smallest source worth mapping rather than copying into V8's heap. (Smaller on Windows, where the files are written
/// apart: a site's many scripts of 100 KB add up.)
pub const MIN_MAPPED: usize = if cfg!(windows) { 64 * 1024 } else { 256 * 1024 };

/// A big source's Latin-1 text mapped read-only from its file in the cache's folder (`latin1-<FNV-1a>-<length>-t.bin`),
/// the file written first when it is not there yet: V8 then reads the text from pages the system can drop and read back
/// from the file, which macOS's phys_footprint does not count, instead of from a copy in its heap, which it does
/// (VsCompiled's workbench bundle: 29.5 MB for as long as the page lives). The mapping is compared with the text byte for
/// byte before it is used, and the files are only ever replaced whole (renamed over), so one already mapped keeps the
/// text it had. None (the caller copies the text into the heap, as before) when the cache is off or its folder is not
/// the user's own, the text is smaller than `MIN_MAPPED`, LFJS_MAP_SOURCES=0, or the file could not be written or mapped.
/// The files count in the folder's quota as the cache's own do (a use marks one used). `kept`: whose file it is
/// (`may_keep`); a text that may not be kept is mapped from a file of its own whose name is taken away before it is
/// written (`nameless`).
#[cfg(all(unix, feature = "v8"))]
pub fn mapped_source(engine: &str, text: &[u8], name_hash: Option<u64>, kept: Option<Site>) -> Option<Mapped> {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if text.len() < MIN_MAPPED || !*ON.get_or_init(|| std::env::var("LFJS_MAP_SOURCES").map_or(true, |v| v != "0")) {
        return None;
    }
    let dir = dir()?;
    let Some(site) = kept else { return nameless(text) };
    if !crate::private_dir::claim(&dir) {
        return None;
    }
    let path = of_site(dir.join(format!("latin1-{:016x}-{}-t.bin", name_hash.unwrap_or_else(|| fnv1a(text)), text.len())), site);
    let name = path.file_name()?.to_string_lossy();
    if let Some(m) = Mapped::of(&path, text) {
        mark_used(&path);
        trace("source mapped", &path, text.len());
        return Some(m);
    }
    let temporary = dir.join(crate::private_dir::temporary_name(&name));
    let written = std::fs::OpenOptions::new().write(true).create_new(true).open(&temporary).and_then(|mut f| {
        use std::io::Write;
        f.write_all(text)
    });
    if written.is_err() || std::fs::rename(&temporary, &path).is_err() {
        let _ = std::fs::remove_file(&temporary);
        return None;
    }
    trace("source written", &path, text.len());
    housekeep(&dir, engine);
    Mapped::of(&path, text)
}

/// The same on Windows, where the file is written for the next page that has the text, on a thread of its own: this one has
/// it in its heap. (The system's antivirus reads a new file as it is closed, some 10 ms.) A text that may not be kept is
/// in the heap: a file has a name there.
#[cfg(all(windows, feature = "v8"))]
pub fn mapped_source(engine: &str, text: &[u8], name_hash: Option<u64>, kept: Option<Site>) -> Option<Mapped> {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if text.len() < MIN_MAPPED || !*ON.get_or_init(|| std::env::var("LFJS_MAP_SOURCES").map_or(true, |v| v != "0")) {
        return None;
    }
    let (dir, site) = (dir()?, kept?);
    if !crate::private_dir::claim(&dir) {
        return None;
    }
    let path = of_site(dir.join(format!("latin1-{:016x}-{}-t.bin", name_hash.unwrap_or_else(|| fnv1a(text)), text.len())), site);
    if let Some(m) = Mapped::of(&path, text) {
        mark_used(&path);
        trace("source mapped", &path, text.len());
        return Some(m);
    }
    let (text, engine) = (text.to_vec(), engine.to_owned());
    let _ = std::thread::Builder::new().name("lfjs-source".into()).stack_size(256 << 10).spawn(move || {
        let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else { return };
        let temporary = dir.join(crate::private_dir::temporary_name(&name));
        let written = std::fs::OpenOptions::new().write(true).create_new(true).open(&temporary).and_then(|mut f| {
            use std::io::Write;
            f.write_all(&text)
        });
        if written.is_err() || std::fs::rename(&temporary, &path).is_err() {
            let _ = std::fs::remove_file(&temporary);
            return;
        }
        trace("source written", &path, text.len());
        housekeep(&dir, &engine);
    });
    None
}

/// `text` mapped from a file of the temporary folder made for it alone, which has no name by the time it is written.
#[cfg(all(unix, feature = "v8"))]
fn nameless(text: &[u8]) -> Option<Mapped> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let path = std::env::temp_dir().join(crate::private_dir::temporary_name("lilyframe-source"));
    let mut file = std::fs::OpenOptions::new().read(true).write(true).create_new(true).mode(0o600).custom_flags(libc::O_CLOEXEC).open(&path).ok()?;
    std::fs::remove_file(&path).ok()?;
    file.write_all(text).ok()?;
    Mapped::over(&file, text)
}

/// A read-only mapping of a whole file, unmapped by `unmap` (V8's destructor of the external string it holds).
#[cfg(all(any(unix, windows), feature = "v8"))]
pub struct Mapped {
    pub address: *mut u8,
    pub length: usize,
}

#[cfg(all(unix, feature = "v8"))]
impl Mapped {
    /// The file mapped when it is a plain file of this user's holding exactly `text`.
    fn of(path: &Path, text: &[u8]) -> Option<Mapped> {
        use std::os::unix::fs::OpenOptionsExt;
        let file = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC).open(path).ok()?;
        Self::over(&file, text)
    }

    /// The same, of an open file.
    fn over(file: &std::fs::File, text: &[u8]) -> Option<Mapped> {
        use std::os::unix::fs::MetadataExt;
        use std::os::unix::io::AsRawFd;
        let m = file.metadata().ok()?;
        // SAFETY: geteuid has no preconditions.
        if !m.is_file() || m.len() != text.len() as u64 || m.uid() != unsafe { libc::geteuid() } {
            return None;
        }
        // SAFETY: a read-only private mapping of an open file's first `text.len()` bytes, which it has.
        let address = unsafe { libc::mmap(std::ptr::null_mut(), text.len(), libc::PROT_READ, libc::MAP_PRIVATE, file.as_raw_fd(), 0) };
        if address == libc::MAP_FAILED {
            return None;
        }
        let mapped = Mapped { address: address.cast(), length: text.len() };
        // SAFETY: the mapping is `text.len()` readable bytes.
        if unsafe { std::slice::from_raw_parts(mapped.address, mapped.length) } != text {
            // SAFETY: the mapping just made.
            unsafe { unmap(mapped.address.cast(), mapped.length) };
            return None;
        }
        Some(mapped)
    }
}

#[cfg(all(windows, feature = "v8"))]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateFileMappingW(file: *mut std::ffi::c_void, security: *const std::ffi::c_void, protect: u32, high: u32, low: u32, name: *const u16) -> *mut std::ffi::c_void;
    fn MapViewOfFile(mapping: *mut std::ffi::c_void, access: u32, high: u32, low: u32, bytes: usize) -> *mut std::ffi::c_void;
    fn UnmapViewOfFile(address: *const std::ffi::c_void) -> i32;
    fn CloseHandle(handle: *mut std::ffi::c_void) -> i32;
}

#[cfg(all(windows, feature = "v8"))]
impl Mapped {
    /// The file mapped when it is a plain file holding exactly `text` (its folder is this user's alone: `claim`).
    fn of(path: &Path, text: &[u8]) -> Option<Mapped> {
        use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
        use std::os::windows::io::AsRawHandle;
        const SHARED: u32 = 0x1 | 0x4; // FILE_SHARE_READ, FILE_SHARE_DELETE: written by nobody meanwhile
        const NO_LINK: u32 = 0x0020_0000; // FILE_FLAG_OPEN_REPARSE_POINT
        const REPARSE: u32 = 0x400; // FILE_ATTRIBUTE_REPARSE_POINT
        let file = std::fs::OpenOptions::new().read(true).share_mode(SHARED).custom_flags(NO_LINK).open(path).ok()?;
        let m = file.metadata().ok()?;
        if !m.is_file() || m.file_attributes() & REPARSE != 0 || m.len() != text.len() as u64 {
            return None;
        }
        // SAFETY: a read-only mapping (PAGE_READONLY, FILE_MAP_READ) of an open file of `text.len()` bytes; its handle is
        // closed once the view holds it.
        let address = unsafe {
            let mapping = CreateFileMappingW(file.as_raw_handle(), std::ptr::null(), 0x2, 0, 0, std::ptr::null());
            if mapping.is_null() {
                return None;
            }
            let address = MapViewOfFile(mapping, 0x4, 0, 0, text.len());
            CloseHandle(mapping);
            address
        };
        if address.is_null() {
            return None;
        }
        let mapped = Mapped { address: address.cast(), length: text.len() };
        // SAFETY: the view is `text.len()` readable bytes.
        if unsafe { std::slice::from_raw_parts(mapped.address, mapped.length) } != text {
            // SAFETY: the view just made.
            unsafe { unmap(mapped.address.cast(), mapped.length) };
            return None;
        }
        Some(mapped)
    }
}

/// `unmap` on Windows.
///
/// # Safety
/// `address` must be a `Mapped`'s, unmapped once.
#[cfg(all(windows, feature = "v8"))]
pub unsafe extern "C" fn unmap(address: *mut std::os::raw::c_char, _length: usize) {
    // SAFETY: a view `Mapped::of` made, per the caller.
    unsafe { UnmapViewOfFile(address.cast()) };
}

/// Unmaps a `Mapped` (an `extern "C"` function: V8 calls it as the external string's destructor).
///
/// # Safety
/// `address` and `length` must be a `Mapped`'s, unmapped once.
#[cfg(all(unix, feature = "v8"))]
pub unsafe extern "C" fn unmap(address: *mut std::os::raw::c_char, length: usize) {
    // SAFETY: a mapping of `length` bytes at `address`, per the caller.
    unsafe { libc::munmap(address.cast(), length) };
}

// ---- Bounds. ----

#[cfg(test)]
thread_local! {
    /// A test's quota, for the stores of its own thread.
    static TEST_QUOTA: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
}

/// The folder's quota in bytes: LFJS_CODE_CACHE_MB, else 256 MB.
fn quota() -> u64 {
    #[cfg(test)]
    if let Some(q) = TEST_QUOTA.with(|q| q.get()) {
        return q;
    }
    let mb = std::env::var("LFJS_CODE_CACHE_MB").ok().and_then(|v| v.parse::<u64>().ok()).unwrap_or(256);
    mb << 20
}

/// A file used now (a hit): its modification time set to now once an hour at most, the folder's order of use.
fn mark_used(path: &Path) {
    let Ok(m) = std::fs::metadata(path) else { return };
    if m.modified().ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age.as_secs() < 3600) {
        return;
    }
    #[cfg(windows)]
    let opened = {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_WRITE_ATTRIBUTES only, sharing everything: a world's mapping of it is not in the way.
        std::fs::OpenOptions::new().access_mode(0x100).share_mode(7).open(path)
    };
    #[cfg(not(windows))]
    let opened = std::fs::File::open(path);
    if let Ok(f) = opened {
        let _ = f.set_modified(std::time::SystemTime::now());
    }
}

/// An engine's family in a cache file's name (`v8-15.2.124.1-rusty-…` → v8, `qjs-0.18.0-…` → qjs), and the engine.
fn engine_of(name: &str) -> Option<&str> {
    let stem = name.strip_suffix(".bin")?;
    let mut parts = stem.rsplitn(4, '-');
    let (_kind, _length, _fnv) = (parts.next()?, parts.next()?, parts.next()?);
    parts.next()
}

/// After a write: temporary files left an hour removed, and files of another version of this engine unused for two
/// days (at most once a process per folder); then the files used longest ago, until the folder is within three
/// quarters of its quota, when it is over it.
fn housekeep(dir: &Path, engine: &str) {
    static SWEPT: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());
    let sweep = SWEPT.lock().map(|mut s| {
        let first = !s.iter().any(|d| d == dir);
        if first {
            s.push(dir.to_path_buf());
        }
        first
    })
    .unwrap_or(false);
    let family = engine.split('-').next().unwrap_or(engine);
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut files = Vec::new();
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Ok(m) = e.metadata() else { continue };
        if !m.is_file() {
            continue;
        }
        let modified = m.modified().unwrap_or(std::time::UNIX_EPOCH);
        let age = modified.elapsed().map(|a| a.as_secs()).unwrap_or(0);
        if sweep {
            if name.ends_with(".tmp") && age > 3600 {
                let _ = std::fs::remove_file(e.path());
                continue;
            }
            if let Some(other) = engine_of(&name)
                && other != engine
                && other.split('-').next() == Some(family)
                && age > 2 * 86400
            {
                trace("removed (another version, unused)", &e.path(), m.len() as usize);
                let _ = std::fs::remove_file(e.path());
                continue;
            }
        }
        if name.ends_with(".bin") {
            files.push((modified, m.len(), e.path()));
        }
    }
    let limit = quota();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    if total <= limit {
        return;
    }
    files.sort_by_key(|f| f.0);
    for (_, size, path) in files {
        if total <= limit / 4 * 3 {
            break;
        }
        trace("removed (over the quota)", &path, size as usize);
        if std::fs::remove_file(&path).is_ok() {
            total -= size;
        }
    }
}

// ---- QuickJS's side (lilyjs.c): its files named, checked and written here. ----

/// This QuickJS's name in the cache's files (its version: another build's bytecode is not read).
#[cfg(lfjs_quickjs)]
fn quickjs_tag() -> &'static str {
    static TAG: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    TAG.get_or_init(|| {
        // SAFETY: a static NUL-terminated string.
        let version = unsafe { std::ffi::CStr::from_ptr(crate::lfjs_engine_version()) }.to_string_lossy().into_owned();
        let tag: String = version.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' { c } else { '-' }).collect();
        format!("qjs-{tag}")
    })
}

/// QuickJS runs the DOM from an envelope shared with all frames. Keep that
/// private bootstrap separate from page-script entries, including ones whose
/// source happens to be identical. Debug builds retain source locations.
#[cfg(lfjs_quickjs)]
pub(crate) fn dom_key(strip: u32) -> Option<(PathBuf, String)> {
    let tag = format!("dom{strip}-{}", quickjs_tag());
    let source = &crate::DOM_SOURCE.as_bytes()[..crate::DOM_SOURCE.len() - 1];
    Some((path(&tag, source, false, EVERY)?, tag))
}

/// A cache file's path for lilyjs.c, UTF-8 and NUL-ended, in `path`: 0 when it does not fit or holds a NUL, else 1
/// when the file is there, 2 when it is to be written.
///
/// # Safety
/// `path` has room for `capacity` bytes.
#[cfg(lfjs_quickjs)]
unsafe fn give_path(p: &Path, path: *mut std::ffi::c_char, capacity: usize) -> std::ffi::c_int {
    let text = p.to_string_lossy();
    if text.len() + 1 > capacity || text.contains('\0') {
        return 0;
    }
    // SAFETY: `capacity` bytes are there, and the path and its NUL fit.
    unsafe {
        std::ptr::copy_nonoverlapping(text.as_ptr(), path.cast::<u8>(), text.len());
        *path.add(text.len()) = 0;
    }
    if p.is_file() { 1 } else { 2 }
}

/// A source's cache file for lilyjs.c: 0 when there is none to use or write (the cache off, a small source, a script
/// whose `name` is not `cacheable`, or that the host's rule does not have kept), 1 when the file is there, 2 when it is to be written; its UTF-8 path (NUL-ended)
/// in `path`.
///
/// # Safety
/// `code` has `length` bytes; `name` is NULL or NUL-terminated; `path` has room for `capacity` bytes.
#[cfg(lfjs_quickjs)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lilyjs_cache_file(code: *const std::ffi::c_char, length: usize, module: std::ffi::c_int, name: *const std::ffi::c_char, path: *mut std::ffi::c_char, capacity: usize) -> std::ffi::c_int {
    if name.is_null() {
        return 0;
    }
    // SAFETY: NUL-terminated, per the caller.
    let name = unsafe { std::ffi::CStr::from_ptr(name) }.to_string_lossy();
    if !cacheable(&name) {
        return 0;
    }
    let Some(site) = may_keep(&name) else { return 0 };
    let source = unsafe { std::slice::from_raw_parts(code.cast::<u8>(), length) };
    let Some(p) = self::path(quickjs_tag(), source, module != 0, site) else { return 0 };
    // The folder claimed (made the user's own, or set aside) before lilyjs.c maps any file of it.
    if p.parent().and_then(key_of).is_none() {
        return 0;
    }
    // SAFETY: forwarded: `path` has room for `capacity` bytes.
    unsafe { give_path(&p, path, capacity) }
}

/// For lilyjs.c, a cache file as it mapped it: the length of its envelope when its seal holds for this QuickJS, this
/// build, this kind and this source, 0 otherwise.
///
/// # Safety
/// `path` is NUL-terminated UTF-8; `code` has `length` bytes, `data` `size`.
#[cfg(lfjs_quickjs)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lilyjs_cache_check(path: *const std::ffi::c_char, code: *const std::ffi::c_char, length: usize, module: std::ffi::c_int, data: *const u8, size: usize) -> usize {
    let path = PathBuf::from(unsafe { std::ffi::CStr::from_ptr(path) }.to_string_lossy().into_owned());
    let source = unsafe { std::slice::from_raw_parts(code.cast::<u8>(), length) };
    let file = unsafe { std::slice::from_raw_parts(data, size) };
    let what = named(quickjs_tag(), build_id(), module != 0);
    match path.parent().and_then(key_of).and_then(|k| unseal(&k, &what, &id_with(&k, source), file)) {
        Some(n) => {
            trace("hit", &path, n);
            mark_used(&path);
            n
        }
        None => {
            trace("refused", &path, size);
            0
        }
    }
}

/// Writes a sealed cache file for lilyjs.c. Returns 1 on success.
///
/// # Safety
/// `path` is NUL-terminated UTF-8; `data` has `length` bytes, `code` `code_length`.
#[cfg(lfjs_quickjs)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lilyjs_cache_store(path: *const std::ffi::c_char, data: *const u8, length: usize, code: *const std::ffi::c_char, code_length: usize, module: std::ffi::c_int) -> std::ffi::c_int {
    let path = PathBuf::from(unsafe { std::ffi::CStr::from_ptr(path) }.to_string_lossy().into_owned());
    let payload = unsafe { std::slice::from_raw_parts(data, length) };
    let source = unsafe { std::slice::from_raw_parts(code.cast::<u8>(), code_length) };
    source_id(&path, source).is_some_and(|id| store(&path, quickjs_tag(), module != 0, &id, payload)) as std::ffi::c_int
}

/// For lilyjs.c, the cache file of a script a host's build gives (`lfjs_cache_script`, `lfjs_give_cached_script`): the
/// automatic cache's folder and names, whatever the script's size or name (the host chose it: its site's). 0 when there
/// is no cache (off, or its folder not the user's own: claimed first), 1 when the file is there, 2 when it is not; its
/// UTF-8 path (NUL-ended) in `path`.
///
/// # Safety
/// `code` has `length` bytes; `path` has room for `capacity` bytes.
#[cfg(lfjs_quickjs)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lilyjs_host_cache_file(code: *const std::ffi::c_char, length: usize, module: std::ffi::c_int, path: *mut std::ffi::c_char, capacity: usize) -> std::ffi::c_int {
    let source = unsafe { std::slice::from_raw_parts(code.cast::<u8>(), length) };
    let Some(dir) = dir() else { return 0 };
    if key_of(&dir).is_none() {
        return 0;
    }
    let p = file_in(&dir, quickjs_tag(), source, module != 0);
    // SAFETY: forwarded: `path` has room for `capacity` bytes.
    unsafe { give_path(&p, path, capacity) }
}

/// For lilyjs.c, a source's digest keyed with the cache folder's key (what the seals name a source by): an envelope
/// given from the host's cache is bound to it, so that another source with the same FNV-1a 64 is never given it. 1
/// with the digest in `out` (16 bytes), 0 when there is no key.
///
/// # Safety
/// `code` has `length` bytes; `out` has room for 16.
#[cfg(lfjs_quickjs)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lilyjs_source_digest(code: *const std::ffi::c_char, length: usize, out: *mut u8) -> std::ffi::c_int {
    let source = unsafe { std::slice::from_raw_parts(code.cast::<u8>(), length) };
    let Some(key) = dir().and_then(|d| key_of(&d)) else { return 0 };
    let id = id_with(&key, source);
    // SAFETY: 16 bytes are there.
    unsafe { std::ptr::copy_nonoverlapping(id.digest.as_ptr(), out, 16) };
    1
}

/// Forgets a cache file for lilyjs.c (its seal or its bytecode refused).
///
/// # Safety
/// `path` is NUL-terminated UTF-8.
#[cfg(lfjs_quickjs)]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lilyjs_cache_forget(path: *const std::ffi::c_char) {
    forget(Path::new(&*unsafe { std::ffi::CStr::from_ptr(path) }.to_string_lossy()));
}

/// For the tests (tests.rs): the key of a cache folder, a file sealed again with it (or with `other`) for this engine's
/// build, a file's payload when its seal holds.
#[cfg(test)]
pub mod testing {
    use super::*;

    /// The host cache file of a source (lilyjs_host_cache_file's).
    #[cfg(lfjs_quickjs)]
    pub fn host_file(source: &[u8], module: bool) -> PathBuf {
        file_in(&dir().expect("a cache folder"), quickjs_tag(), source, module)
    }

    pub fn key(dir: &Path) -> [u8; 32] {
        key_of(dir).expect("the cache folder's key")
    }

    pub fn reseal(path: &Path, engine: &str, module: bool, source: &[u8], payload: &[u8], key: &[u8; 32]) {
        let mut file = payload.to_vec();
        file.extend_from_slice(&seal(key, &named(engine, build_id(), module), &id_with(key, source), payload));
        std::fs::write(path, file).unwrap();
    }

    pub fn payload(path: &Path, engine: &str, module: bool, source: &[u8]) -> Option<Vec<u8>> {
        let file = std::fs::read(path).ok()?;
        let key = key_of(path.parent()?)?;
        let n = unseal(&key, &named(engine, build_id(), module), &id_with(&key, source), &file)?;
        Some(file[..n].to_vec())
    }

    #[cfg(lfjs_quickjs)]
    pub fn engine() -> &'static str {
        quickjs_tag()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn siphash_2_4_gives_the_reference_vectors_and_std_s_values() {
        // siphash.c's vectors_sip128: key 00..0f, messages 00, 00 01, ... (the first two).
        let key: [u8; 16] = std::array::from_fn(|i| i as u8);
        assert_eq!(sip128(&key, &[b""]), [0xa3, 0x81, 0x7f, 0x04, 0xba, 0x25, 0xa8, 0xe6, 0x6d, 0xf6, 0x72, 0x14, 0xc7, 0x55, 0x02, 0x93]);
        assert_eq!(sip128(&key, &[&[0u8]]), [0xda, 0x87, 0xc1, 0xd8, 0x6b, 0x99, 0xaf, 0x44, 0x34, 0x76, 0x59, 0x11, 0x9b, 0x22, 0xfc, 0x45]);
        // The same rounds, compression and tail ended in 64 bits give std's SipHasher (2-4) on every length up to 600,
        // whole and in pieces: what the 128-bit output adds is only its finalization.
        #[allow(deprecated)]
        let std_sip = |k: &[u8; 16], m: &[u8]| {
            use std::hash::Hasher;
            let mut h = std::hash::SipHasher::new_with_keys(u64::from_le_bytes(k[..8].try_into().unwrap()), u64::from_le_bytes(k[8..].try_into().unwrap()));
            h.write(m);
            h.finish()
        };
        let other: [u8; 16] = std::array::from_fn(|i| (i as u8).wrapping_mul(37) ^ 0xa5);
        let m: Vec<u8> = (0..600u32).map(|i| (i * 7 + 3) as u8).collect();
        for k in [&key, &other] {
            for n in 0..=600 {
                let mut whole = Sip::with_output(k, false);
                whole.write(&m[..n]);
                assert_eq!(whole.finish64(), std_sip(k, &m[..n]), "length {n}");
                let mut pieces = Sip::with_output(k, false);
                let cut = n / 3;
                pieces.write(&m[..cut]);
                pieces.write(&m[cut..cut + (n - cut) / 2]);
                pieces.write(&m[cut + (n - cut) / 2..n]);
                assert_eq!(pieces.finish64(), std_sip(k, &m[..n]), "length {n} in pieces");
            }
        }
        // Fed in pieces as in one (128 bits).
        assert_eq!(sip128(&key, &[&m[..5], &m[5..17], &m[17..63]]), sip128(&key, &[&m[..63]]));
    }

    #[test]
    fn a_source_has_one_cache_file_per_engine_and_kind_and_small_or_made_up_ones_none() {
        let dir = Path::new("cache");
        let big = vec![b'a'; MIN_SOURCE];
        let a = path_in(dir, "v8", &big, true).unwrap();
        assert_ne!(a, path_in(dir, "v8", &big, false).unwrap());
        assert_ne!(a, path_in(dir, "quickjs-ng", &big, true).unwrap());
        let mut other = big.clone();
        other[0] = b'b';
        assert_ne!(a, path_in(dir, "v8", &other, true).unwrap());
        assert!(path_in(dir, "v8", &big[..MIN_SOURCE - 1], true).is_none());
        assert_eq!(fnv1a(b""), 0xcbf2_9ce4_8422_2325);
        assert!(cacheable("file:///C:/site/out/workbench.js") && cacheable("https://site/a.js") && cacheable("test.js"));
        for made_up in [
            "file:///C:/site/index.html (inline script)",
            "file:///C:/site/index.html#inline-module-3",
            "blob:https://site/0b5c-41d2",
            "timer",
            "javascript: URL",
            "<script>",
            "",
            "data:text/javascript,1",
        ] {
            assert!(!cacheable(made_up), "{made_up}");
        }
        assert_eq!(engine_of("v8-15.2.124.1-rusty-4e3cc6c160d537da-15088691-m.bin"), Some("v8-15.2.124.1-rusty"));
        // (The ptrcomp build's files: a name of their own, the same family.)
        assert_eq!(engine_of("v8-15.2.124.1-rusty-ptrcomp-4e3cc6c160d537da-15088691-m.bin"), Some("v8-15.2.124.1-rusty-ptrcomp"));
        assert_eq!(engine_of("qjs-0.18.0-0011223344556677-20000-s.bin"), Some("qjs-0.18.0"));
        assert_eq!(engine_of("key"), None);
    }

    /// A folder of its own for each test (removed after: `done`).
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lfjs-cache-{name}-{}", std::process::id()));
        done(&dir);
        dir
    }

    fn done(dir: &Path) {
        crate::private_dir::release(dir);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_sealed_file_is_read_back_and_refused_damaged_resealed_or_of_another_engine_build_kind_source_or_key() {
        let dir = folder("seal");
        let source = vec![b'x'; MIN_SOURCE];
        let p = path_in(&dir, "eng-1", &source, true).unwrap();
        let id = source_id(&p, &source).unwrap();
        let key = key_of(&dir).unwrap();
        assert!(store(&p, "eng-1", true, &id, b"compiled code"));
        assert_eq!(load(&p, "eng-1", true, &id).as_deref(), Some(&b"compiled code"[..]));
        let good = std::fs::read(&p).unwrap();
        let what = named("eng-1", build_id(), true);
        assert_eq!(unseal(&key, &what, &id, &good), Some(13));
        // Damaged: one byte of the payload changed.
        let mut bytes = good.clone();
        bytes[3] ^= 1;
        std::fs::write(&p, &bytes).unwrap();
        assert!(load(&p, "eng-1", true, &id).is_none());
        assert!(!p.exists(), "a refused file is removed");
        // The payload whole, only the tag changed (an envelope that would open, a seal that does not hold).
        let mut bytes = good.clone();
        let tag_at = bytes.len() - 12 - 16;
        bytes[tag_at] ^= 0x80;
        assert!(unseal(&key, &what, &id, &bytes).is_none());
        // The same payload sealed again with another key (another user's, or a key planted).
        let mut foreign = [7u8; 32];
        foreign[0] = 1;
        let mut resealed = b"compiled code".to_vec();
        resealed.extend_from_slice(&seal(&foreign, &what, &id_with(&foreign, &source), b"compiled code"));
        assert!(unseal(&key, &what, &id, &resealed).is_none());
        assert!(unseal(&foreign, &what, &id_with(&foreign, &source), &resealed).is_some(), "(sealed right with its own key)");
        // Of another version of the engine, another build of this bridge, the other kind.
        assert!(unseal(&key, &named("eng-2", build_id(), true), &id, &good).is_none());
        assert!(unseal(&key, &named("eng-1", "1:0.1.0:x86_64-64-le:another", true), &id, &good).is_none());
        assert!(unseal(&key, &named("eng-1", build_id(), false), &id, &good).is_none());
        // Another source's file put in its place (the same engine and key).
        let other: Vec<u8> = vec![b'y'; MIN_SOURCE];
        let q = path_in(&dir, "eng-1", &other, true).unwrap();
        assert!(store(&q, "eng-1", true, &source_id(&q, &other).unwrap(), b"other code"));
        std::fs::copy(&q, &p).unwrap();
        assert!(load(&p, "eng-1", true, &id).is_none());
        // Its tail cut off.
        std::fs::write(&p, &good[..good.len() - 1]).unwrap();
        assert!(load(&p, "eng-1", true, &id).is_none());
        done(&dir);
    }

    #[test]
    fn the_key_is_made_once_kept_closed_and_made_again_when_damaged_or_null() {
        let dir = folder("key");
        let a = key_of(&dir).unwrap();
        let file = std::fs::read(dir.join("key")).unwrap();
        assert_ne!(a, [0u8; 32]);
        #[cfg(windows)]
        assert!(file.len() > 32 && !file.windows(32).any(|w| w == a), "the key is kept under DPAPI, not as it is");
        #[cfg(not(windows))]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(dir.join("key")).unwrap().permissions().mode() & 0o777, 0o600);
        }
        assert_eq!(open_key(&file), Some(a));
        // Damaged (cut to 31 bytes), or holding a key of zeros sealed as a key (what a crash may leave): not taken.
        assert_eq!(open_key(&file[..31]), None);
        assert_eq!(open_key(&close_key(&[0u8; 32]).unwrap()), None);
        // A planted key: random bytes, or a key closed with another program's DPAPI entropy.
        assert_eq!(open_key(&[0x5au8; 200]), None);
        // A key file damaged on disk: made again in its place (by a process that had not read it yet).
        std::fs::write(dir.join("key"), &file[..31]).unwrap();
        let b = key_of_fresh(&dir).unwrap();
        assert_ne!(b, a);
        assert_eq!(open_key(&std::fs::read(dir.join("key")).unwrap()), Some(b));
        done(&dir);
    }

    /// key_of as a new process sees it (the keys this one read forgotten, its folders let go).
    fn key_of_fresh(dir: &Path) -> Option<[u8; 32]> {
        KEYS.lock().unwrap().retain(|(d, _)| d != dir);
        crate::private_dir::release(dir);
        key_of(dir)
    }

    #[cfg(windows)]
    fn set_sddl(path: &Path, sddl: &str) {
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &format!("$a = Get-Acl -LiteralPath '{}'; $a.SetSecurityDescriptorSddlForm('{sddl}'); Set-Acl -LiteralPath '{}' -AclObject $a", path.display(), path.display())])
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    }

    #[test]
    fn a_folder_found_with_rights_for_others_is_set_aside_with_its_planted_key_and_files() {
        let dir = folder("planted");
        let source = vec![b'p'; MIN_SOURCE];
        // Another made the folder first, for everyone, with its own key and a file sealed with it.
        std::fs::create_dir_all(&dir).unwrap();
        #[cfg(windows)]
        set_sddl(&dir, "D:P(A;OICI;FA;;;WD)");
        #[cfg(not(windows))]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o777)).unwrap();
        }
        let planted = [0x42u8; 32];
        std::fs::write(dir.join("key"), close_key(&planted).unwrap()).unwrap();
        let p = path_in(&dir, "eng-1", &source, false).unwrap();
        let mut forged = b"FORGED BYTECODE".to_vec();
        forged.extend_from_slice(&seal(&planted, &named("eng-1", build_id(), false), &id_with(&planted, &source), b"FORGED BYTECODE"));
        std::fs::write(&p, &forged).unwrap();
        // The victim's next use: the folder is not taken, its key not read, the forged file not run.
        let id = source_id(&p, &source).unwrap();
        assert_ne!(key_of(&dir), Some(planted));
        assert_eq!(load(&p, "eng-1", false, &id), None);
        assert!(!p.exists(), "what was in the folder is gone");
        #[cfg(windows)]
        {
            let sid = crate::private_dir::user_sid().unwrap();
            let sddl = crate::private_dir::sddl_of_path(&dir).unwrap();
            assert!(crate::private_dir::is_own_folder_sddl(&sddl, sid), "{sddl}");
            assert!(sddl.starts_with(&format!("O:{sid}D:P")) && sddl.ends_with(&format!("(A;OICI;FA;;;{sid})")), "{sddl}");
        }
        #[cfg(not(windows))]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
        }
        // Nothing left beside it of the folder set aside.
        let parent = dir.parent().unwrap();
        let prefix = format!("{}.untrusted-", dir.file_name().unwrap().to_string_lossy());
        assert!(!std::fs::read_dir(parent).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with(&prefix)));
        done(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn a_junction_a_key_granting_another_or_with_two_links_is_not_taken() {
        let dir = folder("junction");
        let target = folder("junction-target");
        std::fs::create_dir_all(&target).unwrap();
        let out = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(&dir).arg(&target).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
        std::fs::write(target.join("key"), close_key(&[9u8; 32]).unwrap()).unwrap();
        // The junction is moved aside (the folder it names untouched) and a folder made in its place.
        let k = key_of(&dir).unwrap();
        assert_ne!(k, [9u8; 32]);
        assert!(std::fs::symlink_metadata(&dir).unwrap().is_dir() && !std::fs::symlink_metadata(&dir).unwrap().file_type().is_symlink());
        assert!(target.join("key").exists(), "the junction's target is not touched");
        let sid = crate::private_dir::user_sid().unwrap();
        assert!(crate::private_dir::is_own_folder_sddl(&crate::private_dir::sddl_of_path(&dir).unwrap(), sid));
        // A key file granting everyone: refused, made again.
        set_sddl(&dir.join("key"), &format!("D:(A;;FA;;;WD)(A;;FA;;;{sid})"));
        assert_eq!(crate::private_dir::read(&dir, "key", 4096), crate::private_dir::Read::Refused);
        let k2 = key_of_fresh(&dir).unwrap();
        assert_ne!(k2, k);
        // A key file with a second link: not read as a key.
        std::fs::hard_link(dir.join("key"), dir.join("key-link")).unwrap();
        assert_eq!(crate::private_dir::read(&dir, "key", 4096), crate::private_dir::Read::Busy);
        done(&dir);
        done(&target);
    }

    #[cfg(windows)]
    #[test]
    fn a_folder_or_key_below_medium_integrity_a_key_with_a_null_list_or_one_that_cannot_be_read_is_not_taken() {
        let sid = crate::private_dir::user_sid().unwrap();
        // The descriptors as read: a label below medium (low, untrusted), a null access list, an empty one.
        let own = format!("O:{sid}D:P(A;OICI;FA;;;{sid})");
        assert!(crate::private_dir::is_own_folder_sddl(&own, sid));
        assert!(crate::private_dir::is_own_folder_sddl(&format!("{own}S:(ML;OICI;NW;;;ME)"), sid));
        assert!(crate::private_dir::is_own_folder_sddl(&format!("{own}S:(ML;OICI;NW;;;HI)"), sid));
        assert!(!crate::private_dir::is_own_folder_sddl(&format!("{own}S:(ML;OICI;NW;;;LW)"), sid));
        assert!(!crate::private_dir::is_own_folder_sddl(&format!("{own}S:(ML;OICI;NW;;;S-1-16-0)"), sid));
        assert!(crate::private_dir::is_own_file_sddl(&format!("O:{sid}D:(A;ID;FA;;;{sid})"), sid));
        assert!(!crate::private_dir::is_own_file_sddl(&format!("O:{sid}D:(A;ID;FA;;;{sid})S:(ML;;NW;;;LW)"), sid));
        assert!(!crate::private_dir::is_own_file_sddl(&format!("O:{sid}D:NO_ACCESS_CONTROL"), sid));
        assert!(!crate::private_dir::is_own_file_sddl(&format!("O:{sid}D:PAI"), sid));
        // On disk: the user's own folder given a low label (what a low-integrity process makes) is set aside.
        let dir = folder("low");
        let k = key_of(&dir).unwrap();
        KEYS.lock().unwrap().retain(|(d, _)| d != &dir);
        crate::private_dir::release(&dir);
        let out = std::process::Command::new("icacls").arg(&dir).args(["/setintegritylevel", "(OI)(CI)low"]).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
        assert!(crate::private_dir::sddl_of_path(&dir).unwrap().contains(";LW)"));
        let k2 = key_of(&dir).unwrap();
        assert_ne!(k2, k, "the low folder's key was taken");
        assert!(!crate::private_dir::sddl_of_path(&dir).unwrap().contains(";LW)"), "the folder kept its low label");
        // A key nobody may read (an entry denying everyone): refused at once and made again, not waited for.
        set_sddl(&dir.join("key"), "D:P(D;;FA;;;WD)");
        let started = std::time::Instant::now();
        let k3 = key_of_fresh(&dir).unwrap();
        assert_ne!(k3, k2);
        assert!(started.elapsed() < std::time::Duration::from_millis(150), "waited {:?} for an unreadable key", started.elapsed());
        done(&dir);
    }

    #[test]
    fn the_folder_stays_within_its_quota_and_old_versions_and_temporary_files_go() {
        let dir = folder("quota");
        let key = key_of(&dir).unwrap();
        // Files of another version of the engine, one unused for three days, one used now; another engine's, unused
        // for three days; a temporary file of two hours.
        let old = dir.join("eng-0.9-0011223344556677-20000-s.bin");
        let recent = dir.join("eng-0.8-0011223344556677-20000-s.bin");
        let other_engine = dir.join("other-1-0011223344556677-20000-s.bin");
        let tmp = dir.join("x.bin.1-2-3.tmp");
        for f in [&old, &recent, &other_engine, &tmp] {
            std::fs::write(f, b"x").unwrap();
        }
        let ago = |s: u64| std::time::SystemTime::now() - std::time::Duration::from_secs(s);
        let set = |f: &Path, t| std::fs::OpenOptions::new().write(true).open(f).unwrap().set_modified(t).unwrap();
        set(&old, ago(3 * 86400));
        set(&other_engine, ago(3 * 86400));
        set(&tmp, ago(7200));
        TEST_QUOTA.with(|q| q.set(Some(1 << 20)));
        let payload = vec![0u8; 100 * 1024];
        let write = |i: u32| {
            let source: Vec<u8> = std::iter::repeat_n(i as u8, MIN_SOURCE).collect();
            let p = path_in(&dir, "eng-1.0", &source, false).unwrap();
            assert!(store(&p, "eng-1.0", false, &id_with(&key, &source), &payload));
            p
        };
        // The first write sweeps: the unused old version and the temporary file go, the rest stays.
        write(0);
        assert!(!old.exists() && !tmp.exists());
        assert!(recent.exists() && other_engine.exists());
        // Three megabytes written into a folder of one: the oldest go, the last written stays.
        let mut last = PathBuf::new();
        for i in 1..30u32 {
            last = write(i);
        }
        TEST_QUOTA.with(|q| q.set(None));
        let total: u64 = std::fs::read_dir(&dir).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".bin")).map(|e| e.metadata().unwrap().len()).sum();
        assert!(total <= 1 << 20, "{total} bytes in a folder of 1 MB");
        assert!(last.exists() && !other_engine.exists());
        done(&dir);
    }

    /// A text a page reads from its file can be deleted meanwhile (the site's data cleared, the folder over its quota):
    /// the page keeps its text, the name is free for another file.
    #[cfg(all(windows, feature = "v8"))]
    #[test]
    fn a_mapped_text_s_file_can_be_deleted_while_it_is_read() {
        let dir = folder("mapped");
        std::fs::create_dir_all(&dir).unwrap();
        let (path, text) = (dir.join("latin1-0-t.bin"), vec![b'm'; MIN_MAPPED]);
        std::fs::write(&path, &text).unwrap();
        assert!(Mapped::of(&path, &vec![b'n'; MIN_MAPPED]).is_none(), "another text of that length");
        assert!(Mapped::of(&path, &text[1..]).is_none(), "another length");
        let mapped = Mapped::of(&path, &text).expect("mapped");
        std::fs::remove_file(&path).expect("deleted while it is mapped");
        assert!(!path.exists());
        std::fs::write(&path, b"another").unwrap();
        // SAFETY: the view just made, of that length, unmapped after this.
        assert!(unsafe { std::slice::from_raw_parts(mapped.address, mapped.length) } == text);
        // SAFETY: unmapped once.
        unsafe { unmap(mapped.address.cast(), mapped.length) };
        done(&dir);
    }

    #[test]
    fn writes_of_one_file_at_once_leave_a_file_whose_seal_holds() {
        let dir = folder("race");
        let source = vec![b'r'; MIN_SOURCE];
        let p = path_in(&dir, "eng-1", &source, false).unwrap();
        let id = source_id(&p, &source).unwrap();
        std::thread::scope(|s| {
            for t in 0..8u8 {
                let p = &p;
                s.spawn(move || {
                    for _ in 0..20 {
                        store(p, "eng-1", false, &id, &[t; 4096]);
                    }
                });
            }
        });
        let back = load(&p, "eng-1", false, &id).expect("the file written last");
        assert!(back.len() == 4096 && back.iter().all(|&b| b == back[0]));
        assert!(!std::fs::read_dir(&dir).unwrap().flatten().any(|e| e.file_name().to_string_lossy().ends_with(".tmp")), "temporary files left");
        done(&dir);
    }
}
