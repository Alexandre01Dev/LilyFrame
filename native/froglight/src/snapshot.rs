//! The start-up snapshot: a page with scripts (VS Code: 2.6 s of script before its first frame with V8, three times that
//! with QuickJS) shown at once as it last was, while its own page starts under it.
//!
//! The page's DOM as its scripts left it is compiled into a bundle (its picture only: `Bundle::write_page`) once it has
//! settled the first time and when the window closes, in a cache folder, one file per site, page and window size. At
//! the next start of the same page in a window of the same size, FrogLight opens that bundle (no scripts: a static
//! page, a few milliseconds) and draws it in place of the page until the page has settled (nine tenths of the
//! snapshot's nodes and 300 ms without a structural change, or half and a second), a key or a press, the window
//! resized, or 20 s gone. A capture never uses
//! it. FROGLIGHT_STARTUP_SNAPSHOT=0 turns it off; LILYFRAME_CACHE sets the cache folder.

use std::path::{Path, PathBuf};

/// Whether snapshots are taken and shown (FROGLIGHT_STARTUP_SNAPSHOT=0: never).
pub fn enabled() -> bool {
    std::env::var("FROGLIGHT_STARTUP_SNAPSHOT").map_or(true, |v| v != "0" && !v.eq_ignore_ascii_case("off"))
}

/// The cache folder: LILYFRAME_CACHE, else LilyFrame's in the local application data (Windows), else ~/.cache/lilyframe.
fn folder() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("LILYFRAME_CACHE")
        && !p.is_empty()
    {
        return Some(PathBuf::from(p).join("startup"));
    }
    if let Ok(p) = std::env::var("LOCALAPPDATA")
        && !p.is_empty()
    {
        return Some(PathBuf::from(p).join("LilyFrame").join("startup"));
    }
    let home = std::env::var("HOME").ok().filter(|p| !p.is_empty())?;
    Some(PathBuf::from(home).join(".cache").join("lilyframe").join("startup"))
}

/// The snapshot's file for this page of this site in a window of `width` by `height` (logical pixels): FNV-1a of the
/// site's full path, the page, the size and the page file's modification time (a page rebuilt is another).
pub fn path(site: &str, page: &str, width: i32, height: i32) -> Option<PathBuf> {
    let full = std::fs::canonicalize(site).unwrap_or_else(|_| PathBuf::from(site));
    let modified = std::fs::metadata(Path::new(site).join(page))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    let key = format!("{}|{page}|{width}x{height}|{modified}", full.to_string_lossy().to_lowercase());
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in key.as_bytes() {
        hash = (hash ^ *b as u64).wrapping_mul(0x100000001b3);
    }
    Some(folder()?.join(format!("{hash:016x}.lfb")))
}

/// The page's DOM as it is now, compiled and written to `path` (through a temporary file, so that a start never reads
/// half a snapshot): its size in bytes and the time it took.
pub fn save(live: &mut lilyframe_host::live::LiveSite, path: &Path) -> Result<(usize, f64), String> {
    let started = std::time::Instant::now();
    let bundle = live.compile()?;
    let bytes = bundle.write_page();
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let partial = path.with_extension("lfb.partial");
    std::fs::write(&partial, &bytes).map_err(|e| format!("{}: {e}", partial.display()))?;
    std::fs::rename(&partial, path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok((bytes.len(), started.elapsed().as_secs_f64() * 1000.0))
}
