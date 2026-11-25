//! The code cache: what a JS engine compiled from a page's script or module, kept on disk so that the next world that
//! loads the same source (any site, any host) skips parsing and compiling it. V8 keeps its code cache (taken some
//! seconds after the compile, with the functions the page has run meanwhile: v8world.rs); QuickJS its bytecode, in the
//! envelope sites' bytecode files have (lilyjs.c), read lazily from the mapped file.
//!
//! One file per source: `<engine>-<FNV-1a of the source>-<its length>-<m|s>.bin`, in `<cache>/js`, where `<cache>` is
//! LILYFRAME_CACHE, else LilyFrame's in the local application data (Windows), else ~/.cache/lilyframe (as the site
//! fonts' and FrogLight's start-up snapshots). Only sources of `MIN_SOURCE` bytes or more: a small one compiles faster
//! than its file is read. A file the engine refuses (another build of it, damaged) is written again.
//! LFJS_CODE_CACHE=0 turns it off, LFJS_CODE_CACHE=<folder> puts it there; LFJS_TRACE_CODE_CACHE=1 says what it does
//! on the error output.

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

/// FNV-1a, 64 bits (the bytecode envelopes' hash of a source).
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

// ---- QuickJS's side (lilyjs.c): its files named and written here. ----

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

/// Writes a cache file for lilyjs.c.
///
/// # Safety
/// `path` is NUL-terminated UTF-8; `data` has `length` bytes.
#[cfg(not(feature = "v8"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lilyjs_cache_store(path: *const std::ffi::c_char, data: *const u8, length: usize) {
    let path = PathBuf::from(unsafe { std::ffi::CStr::from_ptr(path) }.to_string_lossy().into_owned());
    let bytes = unsafe { std::slice::from_raw_parts(data, length) };
    if write(&path, bytes) {
        trace("written", &path, length);
    }
}

/// Forgets a cache file for lilyjs.c (its bytecode refused).
///
/// # Safety
/// `path` is NUL-terminated UTF-8.
#[cfg(not(feature = "v8"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lilyjs_cache_forget(path: *const std::ffi::c_char) {
    forget(Path::new(&*unsafe { std::ffi::CStr::from_ptr(path) }.to_string_lossy()));
}

/// A trace line for lilyjs.c (LFJS_TRACE_CODE_CACHE).
///
/// # Safety
/// `what` and `path` are NUL-terminated UTF-8.
#[cfg(not(feature = "v8"))]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lilyjs_cache_trace(what: *const std::ffi::c_char, path: *const std::ffi::c_char, bytes: usize) {
    if tracing() {
        let what = unsafe { std::ffi::CStr::from_ptr(what) }.to_string_lossy();
        trace(&what, Path::new(&*unsafe { std::ffi::CStr::from_ptr(path) }.to_string_lossy()), bytes);
    }
}

/// A file's bytes, or None.
pub fn read(path: &Path) -> Option<Vec<u8>> {
    std::fs::read(path).ok().filter(|b| !b.is_empty())
}

/// Writes a cache file whole or not at all (to a temporary name, then renamed over it: a world reading it meanwhile, in
/// this process or another, sees the old file or the new one); false when it could not.
pub fn write(path: &Path, bytes: &[u8]) -> bool {
    let Some(parent) = path.parent() else { return false };
    if std::fs::create_dir_all(parent).is_err() {
        return false;
    }
    let temporary = path.with_extension(format!("{}.tmp", std::process::id()));
    if std::fs::write(&temporary, bytes).is_err() {
        let _ = std::fs::remove_file(&temporary);
        return false;
    }
    if std::fs::rename(&temporary, path).is_err() {
        let _ = std::fs::remove_file(&temporary);
        return false;
    }
    true
}

/// Removes a file the engine refused.
pub fn forget(path: &Path) {
    let _ = std::fs::remove_file(path);
}

/// One line on the error output when tracing.
pub fn trace(what: &str, path: &Path, bytes: usize) {
    if tracing() {
        eprintln!("lfjs code cache: {what} {} ({} KB)", path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default(), bytes / 1024);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn a_cache_file_is_written_whole_and_read_back() {
        let dir = std::env::temp_dir().join(format!("lfjs-cache-test-{}", std::process::id()));
        let p = dir.join("x.bin");
        assert!(write(&p, b"code"));
        assert_eq!(read(&p).as_deref(), Some(&b"code"[..]));
        assert!(write(&p, b"other"));
        assert_eq!(read(&p).as_deref(), Some(&b"other"[..]));
        forget(&p);
        assert!(read(&p).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
