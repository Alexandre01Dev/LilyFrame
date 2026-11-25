//! The code cache: what a JS engine compiled from a page's script or module, kept on disk so that the next world that
//! loads the same source (any site, any host) skips parsing and compiling it. V8 keeps its code cache (taken some
//! seconds after the compile, with the functions the page has run meanwhile: v8world.rs); QuickJS its bytecode, in the
//! envelope sites' bytecode files have (lilyjs.c), read lazily from the mapped file.
//!
//! One file per source: `<engine>-<FNV-1a of the source>-<its length>-<m|s>.bin`, in `<cache>/js`, where `<cache>` is
//! LILYFRAME_CACHE, else LilyFrame's in the local application data (Windows), else ~/.cache/lilyframe (as the site
//! fonts' and FrogLight's start-up snapshots). Only sources of `MIN_SOURCE` bytes or more: a small one compiles faster
//! than its file is read. LFJS_CODE_CACHE=0 turns it off, LFJS_CODE_CACHE=<folder> puts it there;
//! LFJS_TRACE_CODE_CACHE=1 says what it does on the error output.
//!
//! What an engine reads back is code it runs, and neither V8 nor QuickJS checks it as it would a hostile input; so:
//! - the folder is the user's own: made with a protected access list that grants only its owner (Windows; 0700
//!   elsewhere), and given that list again if it was made without;
//! - each file is sealed with a key of this user's (32 random bytes from the system, `key` in the folder, made once):
//!   after the engine's bytes, a trailer naming the engine and its version, this bridge's version and ABI, the source's
//!   length and digest (keyed), then a tag, SipHash-2-4 with a 128-bit output keyed by the key, over the bytes and the
//!   trailer. SipHash rather than HMAC-SHA-256: a QuickJS cache of 41 MB is checked at each start, in about 25 ms here
//!   against 100 to 150 ms;
//! - a file whose tag, engine, version or source differs (damaged, of another build, another source's copied over it,
//!   made with another key) is refused, removed, and written again from the source.

use std::path::{Path, PathBuf};

/// The smallest source worth a cache file.
pub const MIN_SOURCE: usize = 16 * 1024;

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

/// Whether LFJS_TRACE_CODE_CACHE asks for a line on each hit, miss and write.
pub fn tracing() -> bool {
    static TRACE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *TRACE.get_or_init(|| std::env::var_os("LFJS_TRACE_CODE_CACHE").is_some())
}

/// FNV-1a, 64 bits (the bytecode envelopes' hash of a source; the cache files' names).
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
    (source.len() >= MIN_SOURCE).then(|| dir.join(format!("{engine}-{:016x}-{}-{}.bin", fnv1a(source), source.len(), if module { 'm' } else { 's' })))
}

/// The cache file of a source, in the cache's folder; None when the cache is off or the source too small.
pub fn path(engine: &str, source: &[u8], module: bool) -> Option<PathBuf> {
    if source.len() < MIN_SOURCE {
        return None;
    }
    path_in(&dir()?, engine, source, module)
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

/// A keyed SipHash-2-4 with a 128-bit output, fed in pieces (the parts of a sealed file).
struct Sip {
    v: [u64; 4],
    tail: [u8; 8],
    ntail: usize,
    length: u64,
}

impl Sip {
    fn new(key: &[u8; 16]) -> Sip {
        let k0 = u64::from_le_bytes(key[..8].try_into().unwrap());
        let k1 = u64::from_le_bytes(key[8..].try_into().unwrap());
        let v = [0x736f_6d65_7073_6575 ^ k0, 0x646f_7261_6e64_6f6d ^ k1 ^ 0xee, 0x6c79_6765_6e65_7261 ^ k0, 0x7465_6462_7974_6573 ^ k1];
        Sip { v, tail: [0; 8], ntail: 0, length: 0 }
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

    fn finish(mut self) -> [u8; 16] {
        let mut last = [0u8; 8];
        last[..self.ntail].copy_from_slice(&self.tail[..self.ntail]);
        let b = u64::from_le_bytes(last) | (self.length << 56);
        self.block(b);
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

/// Makes `dir` this user's own: created with (or given again) an access list that grants only its owner, protected
/// from its parents' (Windows), or mode 0700. False when it cannot be made.
fn own_folder(dir: &Path) -> bool {
    if let Some(parent) = dir.parent()
        && std::fs::create_dir_all(parent).is_err()
    {
        return false;
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        #[repr(C)]
        struct SecurityAttributes {
            length: u32,
            descriptor: *mut std::ffi::c_void,
            inherit: i32,
        }
        #[link(name = "advapi32")]
        unsafe extern "system" {
            fn ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl: *const u16, revision: u32, descriptor: *mut *mut std::ffi::c_void, size: *mut u32) -> i32;
            fn SetFileSecurityW(path: *const u16, information: u32, descriptor: *mut std::ffi::c_void) -> i32;
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn CreateDirectoryW(path: *const u16, attributes: *const SecurityAttributes) -> i32;
            fn LocalFree(memory: *mut std::ffi::c_void) -> *mut std::ffi::c_void;
        }
        // Protected (no rights inherited from the parents); full access to the folder's owner and what is made in it
        // (OW: owner rights), nobody else.
        let sddl: Vec<u16> = "D:P(A;OICI;FA;;;OW)".encode_utf16().chain(Some(0)).collect();
        let wide: Vec<u16> = dir.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut descriptor = std::ptr::null_mut();
        // SAFETY: NUL-terminated strings; the descriptor is freed with LocalFree.
        unsafe {
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), 1, &mut descriptor, std::ptr::null_mut()) == 0 {
                return false;
            }
            let attributes = SecurityAttributes { length: std::mem::size_of::<SecurityAttributes>() as u32, descriptor, inherit: 0 };
            let made = CreateDirectoryW(wide.as_ptr(), &attributes) != 0;
            // (There already: given that list again, protected by the descriptor's own control bit, "D:P".)
            const DACL_SECURITY_INFORMATION: u32 = 4;
            let ok = made || (dir.is_dir() && SetFileSecurityW(wide.as_ptr(), DACL_SECURITY_INFORMATION, descriptor) != 0);
            LocalFree(descriptor);
            ok
        }
    }
    #[cfg(not(windows))]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
        let _ = std::fs::DirBuilder::new().mode(0o700).create(dir);
        dir.is_dir() && std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).is_ok()
    }
}

/// This user's key for the folder: read from its `key` file, made there (in a folder made the user's own) the first
/// time; None when neither can be.
fn key_of(dir: &Path) -> Option<[u8; 32]> {
    static KEYS: std::sync::Mutex<Vec<(PathBuf, [u8; 32])>> = std::sync::Mutex::new(Vec::new());
    let mut keys = KEYS.lock().ok()?;
    if let Some((_, k)) = keys.iter().find(|(d, _)| d == dir) {
        return Some(*k);
    }
    if !own_folder(dir) {
        return None;
    }
    let file = dir.join("key");
    let read = |f: &Path| std::fs::read(f).ok().and_then(|b| <[u8; 32]>::try_from(b.as_slice()).ok());
    let key = match read(&file) {
        Some(k) => k,
        None => {
            let mut k = [0u8; 32];
            if !random(&mut k) {
                return None;
            }
            // Written whole under a name of its own, then put in place unless another process made one meanwhile (its
            // key is then the one: files sealed with this one would be refused and made again).
            let temporary = dir.join(format!("key.{}.tmp", std::process::id()));
            if std::fs::write(&temporary, k).is_err() {
                return None;
            }
            if std::fs::hard_link(&temporary, &file).is_err() && !file.exists() {
                let _ = std::fs::remove_file(&temporary);
                return None;
            }
            let _ = std::fs::remove_file(&temporary);
            read(&file)?
        }
    };
    keys.push((dir.to_path_buf(), key));
    Some(key)
}

// ---- Sealing. ----

const MAGIC: &[u8; 8] = b"LFJSCC2\0";
const TRAILER_FIXED: usize = 4 + 16 + 8 + 8 + 4 + 16 + 4 + 8;

/// What a file is sealed for besides its source: the format, this bridge's ABI and version.
fn build_id() -> String {
    format!("{}:{}", crate::LFJS_ABI_VERSION, env!("CARGO_PKG_VERSION"))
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

/// The trailer after a payload, its tag included: the engine (and the build) it is for, the source's length and keyed
/// digest, the payload's length, then SipHash-128 over the payload and all of that.
fn seal(key: &[u8; 32], engine: &str, source: &SourceId, payload: &[u8]) -> Vec<u8> {
    let k1: &[u8; 16] = key[..16].try_into().unwrap();
    let what = format!("{engine}\n{}", build_id());
    let mut t = Vec::with_capacity(what.len() + TRAILER_FIXED);
    t.extend_from_slice(what.as_bytes());
    t.extend_from_slice(&(what.len() as u32).to_le_bytes());
    t.extend_from_slice(&source.digest);
    t.extend_from_slice(&(source.length as u64).to_le_bytes());
    t.extend_from_slice(&(payload.len() as u64).to_le_bytes());
    t.extend_from_slice(&2u32.to_le_bytes());
    let tag = sip128(k1, &[payload, &t]);
    t.extend_from_slice(&tag);
    t.extend_from_slice(&((t.len() + 4 + 8) as u32).to_le_bytes());
    t.extend_from_slice(MAGIC);
    t
}

/// The length of a sealed file's payload when the file is for this engine, build and source and its tag holds; None
/// otherwise.
fn unseal(key: &[u8; 32], engine: &str, source: &SourceId, file: &[u8]) -> Option<usize> {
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
    let what = format!("{engine}\n{}", build_id());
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
        || u32::from_le_bytes(rest[32..36].try_into().unwrap()) != 2
    {
        return None;
    }
    let tagged = &t[..t.len() - 16];
    (sip128(k1, &[&file[..payload_len], tagged]) == rest[36..52]).then_some(payload_len)
}

/// Writes a sealed cache file whole or not at all (a temporary name, then renamed over it: a world reading it
/// meanwhile, in this process or another, sees the old file or the new one); false when it could not.
pub fn store(path: &Path, engine: &str, source: &SourceId, payload: &[u8]) -> bool {
    let Some(dir) = path.parent() else { return false };
    let Some(key) = key_of(dir) else { return false };
    let trailer = seal(&key, engine, source, payload);
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    let written = std::fs::File::create(&temporary).and_then(|mut f| {
        use std::io::Write;
        f.write_all(payload)?;
        f.write_all(&trailer)
    });
    if written.is_err() || std::fs::rename(&temporary, path).is_err() {
        let _ = std::fs::remove_file(&temporary);
        return false;
    }
    trace("written", path, payload.len());
    true
}

/// The payload of a cache file sealed for this engine, build and source; None (the file removed when it was there)
/// otherwise.
pub fn load(path: &Path, engine: &str, source: &SourceId) -> Option<Vec<u8>> {
    let mut file = std::fs::read(path).ok()?;
    let key = key_of(path.parent()?)?;
    match unseal(&key, engine, source, &file) {
        Some(n) => {
            file.truncate(n);
            Some(file)
        }
        None => {
            trace("refused", path, file.len());
            forget(path);
            None
        }
    }
}

// ---- QuickJS's side (lilyjs.c): its files named, checked and written here. ----

/// This QuickJS's name in the cache's files (its version: another build's bytecode is not read).
#[cfg(not(feature = "v8"))]
fn quickjs_tag() -> &'static str {
    static TAG: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    TAG.get_or_init(|| {
        // SAFETY: a static NUL-terminated string.
        let version = unsafe { std::ffi::CStr::from_ptr(crate::lfjs_engine_version()) }.to_string_lossy().into_owned();
        let tag: String = version.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' { c } else { '-' }).collect();
        format!("qjs-{tag}")
    })
}

/// A source's cache file for lilyjs.c: 0 when there is none to use or write, 1 when the file is there, 2 when it is to
/// be written; its UTF-8 path (NUL-ended) in `path`.
///
/// # Safety
/// `code` has `length` bytes; `path` has room for `capacity` bytes.
#[cfg(not(feature = "v8"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lilyjs_cache_file(code: *const std::ffi::c_char, length: usize, module: std::ffi::c_int, path: *mut std::ffi::c_char, capacity: usize) -> std::ffi::c_int {
    let source = unsafe { std::slice::from_raw_parts(code.cast::<u8>(), length) };
    let Some(p) = self::path(quickjs_tag(), source, module != 0) else { return 0 };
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

/// For lilyjs.c, a cache file as it mapped it: the length of its envelope when its seal holds for this QuickJS and this
/// source, 0 otherwise (the file then removed).
///
/// # Safety
/// `path` is NUL-terminated UTF-8; `code` has `length` bytes, `data` `size`.
#[cfg(not(feature = "v8"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lilyjs_cache_check(path: *const std::ffi::c_char, code: *const std::ffi::c_char, length: usize, data: *const u8, size: usize) -> usize {
    let path = PathBuf::from(unsafe { std::ffi::CStr::from_ptr(path) }.to_string_lossy().into_owned());
    let source = unsafe { std::slice::from_raw_parts(code.cast::<u8>(), length) };
    let file = unsafe { std::slice::from_raw_parts(data, size) };
    match path.parent().and_then(key_of).and_then(|k| unseal(&k, quickjs_tag(), &id_with(&k, source), file)) {
        Some(n) => {
            trace("hit", &path, n);
            n
        }
        None => {
            trace("refused", &path, size);
            0
        }
    }
}

/// Writes a sealed cache file for lilyjs.c.
///
/// # Safety
/// `path` is NUL-terminated UTF-8; `data` has `length` bytes, `code` `code_length`.
#[cfg(not(feature = "v8"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lilyjs_cache_store(path: *const std::ffi::c_char, data: *const u8, length: usize, code: *const std::ffi::c_char, code_length: usize) {
    let path = PathBuf::from(unsafe { std::ffi::CStr::from_ptr(path) }.to_string_lossy().into_owned());
    let payload = unsafe { std::slice::from_raw_parts(data, length) };
    let source = unsafe { std::slice::from_raw_parts(code.cast::<u8>(), code_length) };
    if let Some(id) = source_id(&path, source) {
        store(&path, quickjs_tag(), &id, payload);
    }
}

/// Forgets a cache file for lilyjs.c (its seal or its bytecode refused).
///
/// # Safety
/// `path` is NUL-terminated UTF-8.
#[cfg(not(feature = "v8"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lilyjs_cache_forget(path: *const std::ffi::c_char) {
    forget(Path::new(&*unsafe { std::ffi::CStr::from_ptr(path) }.to_string_lossy()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn siphash_2_4_128_gives_the_reference_vectors() {
        // siphash.c's vectors_sip128: key 00..0f, messages 00, 00 01, ... (the first two).
        let key: [u8; 16] = std::array::from_fn(|i| i as u8);
        assert_eq!(sip128(&key, &[b""]), [0xa3, 0x81, 0x7f, 0x04, 0xba, 0x25, 0xa8, 0xe6, 0x6d, 0xf6, 0x72, 0x14, 0xc7, 0x55, 0x02, 0x93]);
        assert_eq!(sip128(&key, &[&[0u8]]), [0xda, 0x87, 0xc1, 0xd8, 0x6b, 0x99, 0xaf, 0x44, 0x34, 0x76, 0x59, 0x11, 0x9b, 0x22, 0xfc, 0x45]);
        // Fed in pieces as in one.
        let m: Vec<u8> = (0..63u8).collect();
        assert_eq!(sip128(&key, &[&m[..5], &m[5..17], &m[17..]]), sip128(&key, &[&m]));
    }

    #[test]
    fn a_source_has_one_cache_file_per_engine_and_kind_and_small_ones_none() {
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
    }

    /// A folder of its own for each test (removed after).
    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lfjs-cache-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn a_sealed_file_is_read_back_and_refused_damaged_of_another_engine_or_source_or_key() {
        let dir = folder("seal");
        let source = vec![b'x'; MIN_SOURCE];
        let p = path_in(&dir, "eng-1", &source, true).unwrap();
        let id = source_id(&p, &source).unwrap();
        assert!(store(&p, "eng-1", &id, b"compiled code"));
        assert_eq!(load(&p, "eng-1", &id).as_deref(), Some(&b"compiled code"[..]));
        // Damaged: one byte of the payload changed.
        let mut bytes = std::fs::read(&p).unwrap();
        bytes[3] ^= 1;
        std::fs::write(&p, &bytes).unwrap();
        assert!(load(&p, "eng-1", &id).is_none());
        assert!(!p.exists(), "a refused file is removed");
        // Of another version of the engine.
        assert!(store(&p, "eng-1", &id, b"compiled code"));
        assert!(load(&p, "eng-2", &id).is_none());
        // Another source's file put in its place (the same engine and key).
        let other: Vec<u8> = vec![b'y'; MIN_SOURCE];
        let q = path_in(&dir, "eng-1", &other, true).unwrap();
        assert!(store(&q, "eng-1", &source_id(&q, &other).unwrap(), b"other code"));
        std::fs::copy(&q, &p).unwrap();
        assert!(load(&p, "eng-1", &id).is_none());
        // Made with another key (another user's, or the key made again).
        assert!(store(&p, "eng-1", &id, b"compiled code"));
        let mut foreign = [7u8; 32];
        foreign[0] = 1;
        let file = std::fs::read(&p).unwrap();
        assert!(unseal(&foreign, "eng-1", &id_with(&foreign, &source), &file).is_none());
        // Its tail cut off.
        std::fs::write(&p, &file[..file.len() - 1]).unwrap();
        assert!(load(&p, "eng-1", &id).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_folder_is_the_users_own_and_its_key_made_once() {
        let dir = folder("key");
        // Made before, as any folder (its rights inherited): given the user's own list.
        std::fs::create_dir_all(&dir).unwrap();
        let a = key_of(&dir).unwrap();
        assert_eq!(std::fs::read(dir.join("key")).unwrap(), a);
        assert_ne!(a, [0u8; 32]);
        #[cfg(windows)]
        {
            // Its access list protected, granting only its owner.
            let out = std::process::Command::new("icacls").arg(&dir).output().unwrap();
            let text = String::from_utf8_lossy(&out.stdout).to_lowercase();
            assert!(!text.contains("(i)"), "nothing inherited: {text}");
            assert!(!text.contains("everyone") && !text.contains("users:") && !text.contains("tout le monde"), "{text}");
        }
        #[cfg(not(windows))]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
