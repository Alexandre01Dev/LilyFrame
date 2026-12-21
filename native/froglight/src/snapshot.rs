//! The start-up snapshot: a page with scripts (VS Code: 2.6 s of script before its first frame with V8, three times that
//! with QuickJS) shown at once as it last was, while its own page starts under it.
//!
//! The page's DOM as its scripts left it is compiled into a bundle (its picture only: `Bundle::write_page`) once it has
//! settled the first time and when the window closes, in a cache folder, one file per site, page (with its query) and
//! window size. At the next start of the same page in a window of the same size, FrogLight opens that bundle (no
//! scripts: a static page, a few milliseconds) and draws it in place of the page until the page has settled (nine
//! tenths of the snapshot's nodes and 300 ms without growing, or half and a second: `caught_up`), a key or a press,
//! the window resized, or 20 s gone. A capture never uses it. FROGLIGHT_STARTUP_SNAPSHOT=0 turns it off; LILYFRAME_CACHE sets the cache folder. The folder is the user's own,
//! checked as the JS code cache's is (private_dir.rs); one that is not is set aside unread, and when it cannot be,
//! no snapshot is taken or shown.

use std::path::{Path, PathBuf};

/// Whether snapshots are taken and shown (FROGLIGHT_STARTUP_SNAPSHOT=0: never).
pub fn enabled() -> bool {
    std::env::var("FROGLIGHT_STARTUP_SNAPSHOT").map_or(true, |v| v != "0" && !v.eq_ignore_ascii_case("off"))
}

/// The cache folder: LILYFRAME_CACHE, else LilyFrame's in the local application data (Windows), else ~/.cache/lilyframe.
fn folder() -> Option<PathBuf> {
    cache_folder("startup")
}

/// A folder of the cache (LILYFRAME_CACHE, else LilyFrame's in the local application data on Windows, else
/// ~/.cache/lilyframe).
pub(crate) fn cache_folder(name: &str) -> Option<PathBuf> {
    if let Ok(p) = std::env::var("LILYFRAME_CACHE")
        && !p.is_empty()
    {
        return Some(PathBuf::from(p).join(name));
    }
    if let Ok(p) = std::env::var("LOCALAPPDATA")
        && !p.is_empty()
    {
        return Some(PathBuf::from(p).join("LilyFrame").join(name));
    }
    let home = std::env::var("HOME").ok().filter(|p| !p.is_empty())?;
    Some(PathBuf::from(home).join(".cache").join("lilyframe").join(name))
}

/// The inspector's UI's folder (inspector.rs), in the cache, the user's own as the snapshots' is (its plugins run in
/// the inspector's page: no one else may write them); None when it cannot be made so.
pub fn inspector_folder() -> Option<PathBuf> {
    let dir = cache_folder("inspector")?;
    crate::private_dir::claim(&dir).then_some(dir)
}

/// The snapshot's file for this page of this site in a window of `width` by `height` (logical pixels): FNV-1a of the
/// site's full path, the page with its query (`workbench.html?folder=…`: each folder VS Code opens is its own page, and
/// one never opened has no snapshot rather than another folder's for 20 s), the size and the page file's modification
/// time (a page rebuilt is another). None when
/// the folder is not the user's own and cannot be made so (private_dir.rs: a snapshot holds the page as its scripts
/// left it, an editor's text and file names for VS Code, and what is opened from there is drawn: neither read nor
/// written in a folder another can read or write).
pub fn path(site: &str, page: &str, width: i32, height: i32) -> Option<PathBuf> {
    let dir = folder()?;
    if !crate::private_dir::claim(&dir) {
        return None;
    }
    let full = std::fs::canonicalize(site).unwrap_or_else(|_| PathBuf::from(site));
    let file = page.split(['?', '#']).next().unwrap_or(page);
    let modified = std::fs::metadata(Path::new(site).join(file))
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    Some(dir.join(format!("{:016x}.lfb", key(&full.to_string_lossy(), page, width, height, modified))))
}

/// The snapshot's key: the site, the page with its query (its fragment left out), the size and the page's time.
fn key(site: &str, page: &str, width: i32, height: i32, modified: u64) -> u64 {
    let page = page.split('#').next().unwrap_or(page);
    let key = format!("{}|{page}|{width}x{height}|{modified}", site.to_lowercase());
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in key.as_bytes() {
        hash = (hash ^ *b as u64).wrapping_mul(0x100000001b3);
    }
    hash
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
    // (A temporary name of its own, made new: two windows saving at once do not write into one file.)
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let partial = path.with_file_name(crate::private_dir::temporary_name(&name));
    let written = std::fs::OpenOptions::new().write(true).create_new(true).open(&partial).and_then(|mut f| {
        use std::io::Write;
        f.write_all(&bytes)
    });
    if let Err(e) = written.and_then(|_| std::fs::rename(&partial, path)) {
        let _ = std::fs::remove_file(&partial);
        return Err(format!("{}: {e}", path.display()));
    }
    if let Some(dir) = path.parent() {
        prune(dir, KEPT);
    }
    Ok((bytes.len(), started.elapsed().as_secs_f64() * 1000.0))
}

/// Whether the page, at `nodes` nodes, has caught up with the snapshot of `of` nodes drawn in its place, its most nodes
/// reached `still` ago: as complete and no longer growing for 300 ms, or at half of it and for a second (a snapshot taken
/// with more open, an editor, a list, than the page starts with must not stay over it: VS Code, 1331 nodes against 906,
/// the snapshot shown its whole 30 s). Growing, not changing: a live page (a clock, a spinner, a toast that comes and
/// goes) changes its structure every few hundred milliseconds; waited for to hold still, it stayed hidden under the last
/// run's picture the whole 20 s, its own already drawn and the presses on it dropped.
pub fn caught_up(nodes: usize, of: usize, still: std::time::Duration) -> bool {
    use std::time::Duration;
    (nodes * 10 >= of * 9 && still >= Duration::from_millis(300)) || (nodes * 2 >= of && still >= Duration::from_secs(1))
}

/// The snapshots kept: one per folder VS Code opened and window size, about a megabyte each.
const KEPT: usize = 32;

/// The oldest snapshots past the `kept` most recently written removed from `dir` (a temporary file being written is
/// not a snapshot: left alone).
fn prune(dir: &Path, kept: usize) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut snapshots: Vec<(std::time::SystemTime, PathBuf)> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "lfb"))
        .filter_map(|p| Some((std::fs::metadata(&p).and_then(|m| m.modified()).ok()?, p)))
        .collect();
    if snapshots.len() <= kept {
        return;
    }
    snapshots.sort_by(|a, b| b.0.cmp(&a.0));
    for (_, p) in snapshots.drain(kept..) {
        let _ = std::fs::remove_file(p);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_page_still_being_built_stays_under_the_snapshot_and_one_that_stopped_growing_does_not() {
        let ms = std::time::Duration::from_millis;
        let cases = [
            super::caught_up(49, 49, ms(0)),
            super::caught_up(49, 49, ms(300)),
            super::caught_up(30, 49, ms(900)),
            super::caught_up(30, 49, ms(1000)),
            super::caught_up(20, 49, ms(5000)),
        ];
        assert_eq!(cases, [false, true, false, true, false]);
    }

    #[test]
    fn each_query_of_a_page_has_its_own_snapshot_and_the_fragment_none() {
        let k = |page: &str| super::key("/site", page, 1300, 820, 7);
        let a = k("workbench.html?folder=file:///a");
        assert_ne!(a, k("workbench.html?folder=file:///b"), "another folder is another page");
        assert_ne!(a, k("workbench.html"));
        assert_eq!(a, k("workbench.html?folder=file:///a#x"), "the fragment does not make another page");
        assert_ne!(a, super::key("/site", "workbench.html?folder=file:///a", 1300, 821, 7), "nor another size");
    }

    #[test]
    fn past_the_snapshots_kept_the_oldest_are_removed() {
        let dir = std::env::temp_dir().join(format!("froglight-snapshot-prune-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        for i in 0..5 {
            let p = dir.join(format!("{i}.lfb"));
            std::fs::write(&p, b"x").unwrap();
            // 0 the oldest, 4 the newest.
            let f = std::fs::File::options().write(true).open(&p).unwrap();
            f.set_modified(old + std::time::Duration::from_secs(i * 60)).unwrap();
        }
        std::fs::write(dir.join("other.tmp"), b"being written").unwrap();
        super::prune(&dir, 3);
        let mut left: Vec<String> = std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, ["2.lfb", "3.lfb", "4.lfb", "other.tmp"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_snapshot_folder_another_can_read_or_write_is_set_aside_with_what_it_held() {
        let root = std::env::temp_dir().join(format!("froglight-snapshot-folder-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("startup");
        std::fs::create_dir_all(&dir).unwrap();
        // Made before, for everyone (as the rights a profile's folder hands down may be), with a snapshot planted.
        #[cfg(windows)]
        {
            let script = format!("$a = Get-Acl -LiteralPath '{0}'; $a.SetSecurityDescriptorSddlForm('D:P(A;OICI;FA;;;WD)'); Set-Acl -LiteralPath '{0}' -AclObject $a", dir.display());
            let out = std::process::Command::new("powershell").args(["-NoProfile", "-Command", &script]).output().unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o777)).unwrap();
        }
        std::fs::write(dir.join("planted.lfb"), b"not a snapshot of this user's").unwrap();
        // SAFETY: the only test of this crate that reads LILYFRAME_CACHE.
        unsafe { std::env::set_var("LILYFRAME_CACHE", &root) };
        let p = super::path(".", "Cargo.toml", 800, 600).expect("a snapshot's path in a folder of the user's own");
        unsafe { std::env::remove_var("LILYFRAME_CACHE") };
        assert_eq!(p.parent(), Some(dir.as_path()));
        assert!(!dir.join("planted.lfb").exists(), "what the folder held was kept");
        #[cfg(windows)]
        {
            let sid = crate::private_dir::user_sid().unwrap();
            let sddl = crate::private_dir::sddl_of_path(&dir).unwrap();
            assert!(crate::private_dir::is_own_folder_sddl(&sddl, sid), "{sddl}");
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
        }
        crate::private_dir::release(&dir);
        let _ = std::fs::remove_dir_all(&root);
    }
}
