//! A static site compiled as LilyFrameDesktop compiles one (the C# `StaticSite`, `PlatformFonts` and the parts of
//! `LilyImages` it reads with): its page, its style sheets with their `url()`s made relative to the site, its images'
//! addresses and natural sizes, the platform's fonts (Windows' registry) for faces, metrics and text widths.

use crate::casing::InvariantCase;
use crate::compiler::{compile, CompileOptions, CompiledPage, Platform};
use crate::truetype::TrueType;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::{Mutex, OnceLock};

#[path = "site_checked.rs"]
mod checked;
pub use checked::checking;
use checked::Place;

/// `Path.GetFullPath` on Windows for an absolute path: separators as `\`, `.` and `..` resolved, repeats collapsed.
pub fn full_path(path: &str) -> String {
    let p = path.replace('/', "\\");
    let (prefix, rest) = if p.len() >= 2 && p.as_bytes()[1] == b':' { (p[..2].to_uppercase(), &p[2..]) } else { (String::new(), p.as_str()) };
    let mut parts: Vec<&str> = Vec::new();
    for segment in rest.split('\\') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    let trailing = rest.ends_with('\\') && !parts.is_empty();
    let mut out = format!("{prefix}\\{}", parts.join("\\"));
    if trailing {
        out.push('\\');
    }
    out
}

/// A path this module builds (Windows' form: `\` separators, as `full_path` gives it) as this platform opens it: as it is
/// on Windows; elsewhere its separators as `/` (`\Users\a\site\x.svg` is `/Users/a/site/x.svg` on macOS, where a
/// backslash names no folder). Addresses keep their Windows form (bundles stay byte for byte the C# host's); only the
/// file system sees this one.
pub fn os_path(path: &str) -> std::borrow::Cow<'_, str> {
    if cfg!(windows) { std::borrow::Cow::Borrowed(path) } else { std::borrow::Cow::Owned(path.replace('\\', "/")) }
}

/// `Path.Combine(a, b)`: `b` when it is rooted, else the two joined by one separator.
pub fn combine(a: &str, b: &str) -> String {
    let rooted = b.starts_with('\\') || b.starts_with('/') || (b.len() >= 2 && b.as_bytes()[1] == b':');
    if rooted || a.is_empty() {
        return b.to_string();
    }
    if a.ends_with('\\') || a.ends_with('/') {
        format!("{a}{b}")
    } else {
        format!("{a}\\{b}")
    }
}

fn directory_of(path: &str) -> String {
    match path.rfind(['\\', '/']) {
        Some(i) => path[..i].to_string(),
        None => String::new(),
    }
}

fn starts_with_ignore_case(a: &str, prefix: &str) -> bool {
    a.len() >= prefix.len() && a.is_char_boundary(prefix.len()) && a[..prefix.len()].lower_invariant() == prefix.lower_invariant()
}

/// `^[a-zA-Z][a-zA-Z0-9+.-]*:`.
fn has_scheme(s: &str) -> bool {
    let b = s.as_bytes();
    if b.is_empty() || !b[0].is_ascii_alphabetic() {
        return false;
    }
    let mut i = 1;
    while i < b.len() && (b[i].is_ascii_alphanumeric() || matches!(b[i], b'+' | b'.' | b'-')) {
        i += 1;
    }
    i < b.len() && b[i] == b':'
}

/// `Uri.UnescapeDataString`: `%XX` sequences decoded as UTF-8; what does not decode is kept.
pub fn unescape(s: &str) -> String {
    String::from_utf8(unescaped(s)).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

/// The bytes a percent-encoded text says.
fn unescaped(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() && b[i + 1].is_ascii_hexdigit() && b[i + 2].is_ascii_hexdigit() {
            out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap());
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    out
}

// ---- Confinement: the one rule every reader of the site's files and of the folders a host grants follows (the
// compiler's addresses here, the host's script.load, fetch, manifest, files and video: lilyframe-host's `files`). The
// security audits of 2026-11-25 found a prefix of text compared (`C:\site-secret` passed for `C:\site`) and links not
// resolved. ----

/// Whether `full` (a path as `full_path` gives it: Windows' form, `..` taken out) is the folder `root` or below it, by
/// component: a folder whose name only starts like the root's is not in it (`C:\site-secret`, `C:\site.` are not in
/// `C:\site`), compared without case as Windows' file systems do. Lexical: links are `within_root`'s.
pub fn lexically_within(root: &str, full: &str) -> bool {
    let r = full_path(root);
    let r = r.trim_end_matches('\\');
    let f = full.trim_end_matches('\\');
    starts_with_ignore_case(f, r) && (f.len() == r.len() || f.as_bytes().get(r.len()) == Some(&b'\\'))
}

/// Whether two resolved paths are the same or `path` is below `root`, component by component (without case on Windows).
pub fn components_within(root: &std::path::Path, path: &std::path::Path) -> bool {
    let (r, p): (Vec<_>, Vec<_>) = (root.components().collect(), path.components().collect());
    let eq = |a: &std::path::Component, b: &std::path::Component| {
        if cfg!(windows) { a.as_os_str().to_string_lossy().lower_invariant() == b.as_os_str().to_string_lossy().lower_invariant() } else { a == b }
    };
    p.len() >= r.len() && r.iter().zip(&p).all(|(a, b)| eq(a, b))
}

/// Whether `path` is one of the folders `refused`, which nothing may reach, or in one, whichever way each is written: with
/// Windows' `\\?\` before a drive or a share, `/` for `\`, `.` and `..`, in a case of its own, with a final dot or space or a
/// stream's name (what the system leaves out of a folder's). For a list of what is refused, where `components_within`, which
/// takes `C:` and `\\?\C:` for two drives, would let through what it does not know. True for a path that says nothing by
/// itself (a relative one, a device's, a `..` elsewhere than on Windows, which a link may lead anywhere), and for a folder of
/// the list that does. Nothing is resolved here: links and short names are the caller's (`confine`, `resolve_deepest`).
pub fn refused_within<'a>(refused: impl IntoIterator<Item = &'a std::path::PathBuf>, path: &std::path::Path) -> bool {
    let Some(path) = plain_names(path) else { return true };
    refused.into_iter().any(|folder| plain_names(folder).is_none_or(|folder| path.starts_with(&folder)))
}

/// An absolute path's names as `refused_within` compares them, its drive (`c:`), its volume or its share (`\\host\share`)
/// first; None for any other path.
fn plain_names(path: &std::path::Path) -> Option<Vec<String>> {
    let text = path.to_string_lossy();
    if !cfg!(windows) {
        let names = text.strip_prefix('/')?.split('/').filter(|n| !matches!(*n, "" | "."));
        return names.map(|n| (n != "..").then(|| n.to_owned())).collect();
    }
    let text = text.replace('/', "\\").lower_invariant();
    let verbatim = text.strip_prefix(r"\\?\").or_else(|| text.strip_prefix(r"\??\"));
    let share = match verbatim {
        Some(v) => v.strip_prefix(r"unc\"),
        None => text.strip_prefix(r"\\"),
    };
    let (root, rest) = if let Some(share) = share {
        // (`\\.\x` is a device's.)
        let (host, rest) = share.split_once('\\').filter(|(host, _)| !matches!(*host, "" | "." | "?"))?;
        let (name, rest) = rest.split_once('\\').unwrap_or((rest, ""));
        (format!(r"\\{host}\{name}"), rest)
    } else {
        let whole = verbatim.unwrap_or(&text);
        let (drive, rest) = whole.split_once('\\')?;
        let letter = drive.len() == 2 && drive.as_bytes()[0].is_ascii_alphabetic() && drive.ends_with(':');
        if !letter && !(verbatim.is_some() && drive.starts_with("volume{")) {
            return None;
        }
        (drive.to_owned(), rest)
    };
    let mut names = vec![root];
    for name in rest.split('\\') {
        if name == ".." {
            names.truncate((names.len() - 1).max(1));
            continue;
        }
        // (`x:stream` and `x::$INDEX_ALLOCATION` are the folder `x`'s; `.` is nothing.)
        let plain = name.split(':').next().unwrap_or("").trim_end_matches(['.', ' ']);
        if !plain.is_empty() {
            names.push(plain.to_owned());
        }
    }
    Some(names)
}

/// The most links a path may go through (Windows' and Linux's own limit).
const MAX_LINKS: usize = 40;

/// The links on a path (symbolic links, junctions), each read without being followed, from its first component: none
/// may lead off the drive's files (a share, a device, a volume by its name), so that the system is never made to open a
/// share (SMB, the user's NTLM hash; an address that does not answer holds the caller 21 s) before a gate refuses it.
/// A local link's target is walked in its turn the same way (a link to a link to a share), `MAX_LINKS` links at most.
/// The walk stops at the first name that is not there. lilyframe-host's `playable` (N4-bis of the video audit) walks
/// so; `within_root` and `confine` do too.
pub fn no_link_off_the_drive(path: &std::path::Path) -> Result<(), &'static str> {
    let mut links = 0;
    walk_links(path, 0, &mut links)
}

/// `walk_links`, its first `skip` components not read (`confine`: those of a granted folder already walked,
/// `resolved_root`).
fn walk_links(path: &std::path::Path, skip: usize, links: &mut usize) -> Result<(), &'static str> {
    use std::path::{Component, PathBuf};
    let mut here = PathBuf::new();
    for (i, part) in path.components().enumerate() {
        here.push(part);
        if i == 0 || i < skip || matches!(part, Component::RootDir) {
            continue;
        }
        // (A junction is a link here too: Rust's file type says so of every name surrogate; a cloud file's placeholder,
        // a reparse point of another kind, is not.)
        let Ok(meta) = std::fs::symlink_metadata(&here) else { return Ok(()) };
        if !meta.file_type().is_symlink() {
            continue;
        }
        *links += 1;
        if *links > MAX_LINKS {
            return Err("too many links");
        }
        let target = std::fs::read_link(&here).map_err(|_| "a link that cannot be read")?;
        if leaves_the_drive(&target) {
            return Err("a link to a share or a device");
        }
        let next = link_target(&here, &target)?;
        if on_a_network_drive(&next) {
            return Err("a link to a network drive");
        }
        walk_links(&next, 0, links)?;
    }
    Ok(())
}

/// Where a link at `here` leads, as the system resolves its target (never opened here): a path with a drive or a
/// volume's name as it is (`\??\` written `\\?\`); one from the root without a drive (`\folder\x`, what `mklink /D link
/// \folder\x` writes) on the LINK's drive, not the process's current one (N1 of within-root-unc's check: a process
/// started from D: walked `D:\folder\x`, found nothing, and the system then followed the real link to its share, 21 s a
/// gate); a relative one from the link's folder. A target relative to a drive's current folder (`C:x`) is refused: what
/// it names depends on the process.
pub(crate) fn link_target(here: &std::path::Path, target: &std::path::Path) -> Result<std::path::PathBuf, &'static str> {
    use std::path::PathBuf;
    if !cfg!(windows) {
        return Ok(if target.is_absolute() { target.to_path_buf() } else { here.parent().map_or(target.to_path_buf(), |p| p.join(target)) });
    }
    let text = target.to_string_lossy().replace('/', "\\");
    let text = match text.strip_prefix(r"\??\") {
        Some(rest) => format!(r"\\?\{rest}"),
        None => text,
    };
    if text.starts_with(r"\\") {
        return Ok(PathBuf::from(text));
    }
    let b = text.as_bytes();
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        return if b.get(2) == Some(&b'\\') { Ok(PathBuf::from(text)) } else { Err("a link to a drive's current folder") };
    }
    if text.starts_with('\\') {
        let drive = match here.components().next() {
            Some(std::path::Component::Prefix(p)) => p.as_os_str().to_string_lossy().into_owned(),
            _ => return Err("a link from the root of no drive"),
        };
        return Ok(PathBuf::from(format!("{drive}{text}")));
    }
    Ok(here.parent().map_or(PathBuf::from(&text), |p| p.join(&text)))
}

/// Whether a path is on a drive letter the user connected to a share (`net use`, `DRIVE_REMOTE`): asked of the system's
/// table of drives, the share never contacted (F2 of the same check: a link to a drive whose share is dead held the
/// walk 17 to 21 s). False elsewhere than on Windows, and for a path with no drive letter.
fn on_a_network_drive(path: &std::path::Path) -> bool {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetDriveTypeW(root: *const u16) -> u32;
        }
        const DRIVE_REMOTE: u32 = 4;
        let text = path.to_string_lossy();
        let text = text.strip_prefix(r"\\?\").unwrap_or(&text);
        let b = text.as_bytes();
        if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
            let root = [u16::from(b[0]), u16::from(b':'), u16::from(b'\\'), 0];
            // SAFETY: a NUL-terminated root path of four UTF-16 units, read by the call only.
            return unsafe { GetDriveTypeW(root.as_ptr()) } == DRIVE_REMOTE;
        }
    }
    let _ = path;
    false
}

/// Whether a link's target is off the machine's own disks: a share (`\\host\…`, `//host/…`, `\\?\UNC\…`, `\??\UNC\…`),
/// a device (`\\.\…`, `\\?\GLOBALROOT\…`, `\\?\pipe\…`), or a path of the kernel's namespace (`\Device\…`,
/// `\DosDevices\…`, `\GLOBAL??\…`: `\Device\Mup\host\share` is a share; F1 of within-root-unc's check). A drive's path,
/// with or without `\\?\`, a volume by its name (`\\?\Volume{…}\`: a volume mounted in a folder is a local disk, and a
/// site under one is read; N2 of the same check, where every such site was refused), and a relative one are on them.
pub fn leaves_the_drive(target: &std::path::Path) -> bool {
    let s = target.to_string_lossy().replace('/', "\\");
    let starts = |text: &str, prefix: &str| text.len() >= prefix.len() && text.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes());
    let rest = s.strip_prefix(r"\\?\").or_else(|| s.strip_prefix(r"\??\"));
    match rest {
        Some(r) => !(r.len() >= 2 && r.as_bytes()[0].is_ascii_alphabetic() && r.as_bytes()[1] == b':' || starts(r, "Volume{")),
        None => s.starts_with(r"\\") || [r"\Device\", r"\DosDevices\", r"\GLOBAL??\"].iter().any(|p| starts(&s, p)),
    }
}

/// `lexically_within`, and once the system resolves it (links, junctions, short names): a link inside the site that
/// leads out of it is out. A path that is not there yet is judged by its deepest folder that is. On Windows its names
/// below the root are plain ones: no alternate data stream (a colon), no name the system would trim (a final dot or
/// space), as `confine` has them (the counter-checks of 2026-11-25). A hard link is the file itself under another name:
/// one in the site is the site's (making one needs the site's folder writable, and the file, since Windows' hard-link
/// mitigation). The links on the path are read before the system resolves any (`no_link_off_the_drive`): one that leads
/// to a share or a device puts the path out, the share never contacted; and a name that is there but does not resolve
/// (a link to nothing, to what cannot be reached) is out, not judged by its folder (M1 of image-file-urls' short check:
/// a site's link to `\\192.0.2.1\share` made the system wait 21 s on that address, then passed for the site's).
pub fn within_root(root: &str, full: &str) -> bool {
    if !lexically_within(root, full) {
        return false;
    }
    if cfg!(windows) {
        let below = full.trim_end_matches('\\').get(full_path(root).trim_end_matches('\\').len()..).unwrap_or("");
        if below.split(['\\', '/']).any(|p| p.contains(':') || (p.ends_with('.') && !p.trim_matches('.').is_empty()) || p.ends_with(' ')) {
            return false;
        }
    }
    resolved_within(std::path::Path::new(&*os_path(&full_path(root))), std::path::Path::new(&*os_path(full)))
}

/// `within_root` for native paths (`std::path`, as the system gives them: `canonicalize`'s, a player's file), on every
/// system. On Windows the same check: a native path is in Windows' form already (a drive's, without `\\?\`).
/// Elsewhere by component, as the system resolves the path: no `\` read as a separator (a Unix name may hold one:
/// `/tmp/a\..\site/x` is no file of `/tmp/site`), no `..` part at all (`/tmp/site/missing/../../x` would be judged by
/// `/tmp/site`), both paths absolute; then `within_root`'s walk (links read before the system follows them; a name that
/// is there and does not resolve is out) and its comparison by component, with case where the system has it
/// (`components_within`).
pub fn native_within_root(root: &std::path::Path, path: &std::path::Path) -> bool {
    use std::path::Component;
    if cfg!(windows) {
        return within_root(&root.to_string_lossy(), &path.to_string_lossy());
    }
    if !root.is_absolute() || !path.is_absolute() || path.components().any(|c| matches!(c, Component::ParentDir)) {
        return false;
    }
    resolved_within(root, path)
}

/// The part of `within_root` that asks the system, on native paths: no link on `full` leading off the drive's files,
/// the root resolved, `full` (or its nearest folder that is there, when it is not) resolved below it by component.
fn resolved_within(root: &std::path::Path, full: &std::path::Path) -> bool {
    checked::once(root, full, || beside_another(root, full).unwrap_or_else(|| resolved_within_now(root, full))) != Place::Outside
}

/// While a page is compiled or drawn, whether `full` is an entry of a folder already found inside `root`: one that is no
/// link is in that folder, one that is not there is judged by it (`resolved_within_now`'s rule). The folders on the way
/// are then asked of the system once, not for each of a page's icons (react.dev's: 12 names of a path read and two paths
/// resolved for each). None: not told, the whole check says.
fn beside_another(root: &std::path::Path, full: &std::path::Path) -> Option<Place> {
    // (By its name in its folder: a path ending with `/` would be read through the link it names.)
    let (folder, name) = (full.parent()?, full.file_name()?);
    if !checked::remembers() || full == root {
        return None;
    }
    match checked::once(root, folder, || resolved_within_now(root, folder)) {
        Place::Outside => None,
        missing @ Place::Missing(_) => Some(missing),
        Place::Inside => {
            let full = folder.join(name);
            match std::fs::symlink_metadata(&full) {
                Ok(meta) => (!meta.file_type().is_symlink()).then_some(Place::Inside),
                Err(e) => (e.kind() == std::io::ErrorKind::NotFound).then_some(Place::Missing(full)),
            }
        }
    }
}

fn resolved_within_now(root: &std::path::Path, full: &std::path::Path) -> Place {
    #[cfg(test)]
    checked::ASKED.set(checked::ASKED.get() + 1);
    if no_link_off_the_drive(full).is_err() {
        return Place::Outside;
    }
    // A root the system does not resolve (not there, not reachable) holds nothing: it answered "inside" (R5).
    let Ok(r) = std::fs::canonicalize(root) else { return Place::Outside };
    let mut at = full.to_path_buf();
    let mut missing = None;
    loop {
        if let Ok(c) = std::fs::canonicalize(&at) {
            let inside = || missing.map_or(Place::Inside, Place::Missing);
            return if components_within(&r, &c) { inside() } else { Place::Outside };
        }
        // Only a name that is not there at all is judged by its folder: one that is there and does not resolve is a
        // link whose target is missing or out of reach.
        if std::fs::symlink_metadata(&at).is_ok() {
            return Place::Outside;
        }
        missing = Some(at.clone());
        if !at.pop() {
            return Place::Outside;
        }
    }
}

/// What a path names inside the folders `roots` (each resolved by the system: `std::fs::canonicalize`), or why not
/// (`EACCES`): the rule of the folders a host grants a page (lilyframe-host's `fs` capability).
/// - Refused before anything touches the file system: a share or a device path (`\\server\share`, `//server`, `\\?\`,
///   `\\.\`: a `stat` alone would send the user's credentials to that server), a relative or drive-relative path, an
///   alternate data stream (`a.txt:stream`), a NUL, a name Windows would trim (ending with a dot or a space).
/// - `.` and `..` taken as the system takes them (by the path's text), then the deepest part that exists resolved
///   (links, junctions, short names), the rest appended; inside a root by component, never by a prefix of text.
/// - `follow`: the operation reads or writes through a link (stat, read, write, readdir, copy): the link's target must be
///   inside too (a link that names nothing yet is refused). An operation on the entry itself (delete, rename, mkdir)
///   needs its folder inside. The path returned is the resolved one, to operate on.
pub fn confine(roots: &[std::path::PathBuf], path: &str, follow: bool) -> Result<std::path::PathBuf, &'static str> {
    use std::path::Path;
    let s = path.replace('\\', "/");
    if s.starts_with("//") || s.contains('\0') || roots.is_empty() {
        return Err("EACCES");
    }
    let full = lexical_path(&s)?;
    // No link on the way may lead off the drive (a share, a device): read, never followed, before the system resolves
    // anything (M1 of image-file-urls' short check: a link to `\\192.0.2.1\share` held the caller 21 s on that address).
    // The folder's links refuse at once; the entry's own only an operation that follows it (one on the link itself, a
    // delete or a rename, does not open what it names, and is not made to). The names of a granted folder found
    // resolved (`resolved_root`) are not read again: only those below it, about 30 µs each on Windows, 25 of them a
    // call before (a page's start-up asks thousands).
    let walked = roots.iter().filter_map(|r| within_resolved_root(r, &full)).max().unwrap_or(0);
    if let Some(parent) = full.parent() {
        let mut links = 0;
        walk_links(parent, walked, &mut links).map_err(|_| "EACCES")?;
    }
    // (The entry's own name: walked from the drive as before only when it is a link; any other adds nothing to its
    // folder's walk.)
    let off_the_drive = std::fs::symlink_metadata(&full).is_ok_and(|m| m.file_type().is_symlink()) && no_link_off_the_drive(&full).is_err();
    if off_the_drive && follow {
        return Err("EACCES");
    }
    let inside = |p: &Path| roots.iter().any(|r| components_within(r, p));
    let same = |p: &Path| roots.iter().any(|r| components_within(r, p) && r.components().count() == p.components().count());
    // The entry itself: its folder resolved, its own name kept (a link is the link, not what it names). Resolved only
    // when what the path names does not decide alone (a second resolution of each call before).
    let entry = || -> Result<std::path::PathBuf, &'static str> {
        match (full.parent(), full.file_name()) {
            (Some(parent), Some(name)) => {
                let mut e = resolve_deepest(parent).ok_or("EACCES")?;
                e.push(name);
                Ok(e)
            }
            // A drive's or the file system's root.
            _ => resolve_deepest(&full).ok_or("EACCES"),
        }
    };
    // What it names once resolved (a link followed), when it exists (never through a link off the drive).
    match if off_the_drive { None } else { std::fs::canonicalize(&full).ok() } {
        Some(t) if follow => {
            if inside(&t) {
                Ok(t)
            } else {
                Err("EACCES")
            }
        }
        // A granted folder itself, named through what leads to it.
        Some(t) if same(&t) => Ok(t),
        target => {
            let entry = entry()?;
            // A link that names nothing (yet): written through, it could make a file anywhere.
            if target.is_none() && follow && std::fs::symlink_metadata(&entry).is_ok() {
                Err("EACCES")
            } else if inside(&entry) {
                Ok(entry)
            } else {
                Err("EACCES")
            }
        }
    }
}

/// `confine`'s path (its separators `/`) as the system takes it by its text: absolute (below a drive on Windows, `/`
/// elsewhere), `.` and `..` applied; refused (`EACCES`) when relative, drive-relative, or, on Windows, with an alternate
/// data stream or a name Windows would trim (ending with a dot or a space).
fn lexical_path(s: &str) -> Result<std::path::PathBuf, &'static str> {
    let (prefix, rest) = if cfg!(windows) {
        let b = s.as_bytes();
        if b.len() < 3 || !b[0].is_ascii_alphabetic() || b[1] != b':' || b[2] != b'/' {
            return Err("EACCES");
        }
        (format!("{}:\\", (b[0] as char).to_ascii_uppercase()), &s[3..])
    } else {
        match s.strip_prefix('/') {
            Some(r) => ("/".to_string(), r),
            None => return Err("EACCES"),
        }
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in rest.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => {
                if cfg!(windows) && (p.contains(':') || p.ends_with('.') || p.ends_with(' ')) {
                    return Err("EACCES");
                }
                parts.push(p);
            }
        }
    }
    let mut full = std::path::PathBuf::from(&prefix);
    for p in &parts {
        full.push(p);
    }
    Ok(full)
}

/// How many of `path`'s first components are a granted folder's (`root`'s, a drive written `C:` or `\\?\C:` alike) when
/// that folder is resolved (`resolved_root`); None otherwise.
fn within_resolved_root(root: &std::path::Path, path: &std::path::Path) -> Option<usize> {
    (written_within(root, path) && resolved_root(root)).then(|| root.components().count())
}

/// Whether `path`, as written, begins with `root`'s components: a drive written `C:` or `\\?\C:` alike, names
/// compared as Windows compares them there. Nothing is resolved: `..` and links are the caller's.
pub fn written_within(root: &std::path::Path, path: &std::path::Path) -> bool {
    use std::path::{Component, Prefix};
    let disk = |c: &Component| match c {
        Component::Prefix(p) => match p.kind() {
            Prefix::Disk(d) | Prefix::VerbatimDisk(d) => Some(d.to_ascii_uppercase()),
            _ => None,
        },
        _ => None,
    };
    let same = |a: &Component, b: &Component| match (disk(a), disk(b)) {
        (Some(x), Some(y)) => x == y,
        _ if cfg!(windows) => a.as_os_str().to_string_lossy().lower_invariant() == b.as_os_str().to_string_lossy().lower_invariant(),
        _ => a == b,
    };
    let (r, p): (Vec<_>, Vec<_>) = (root.components().collect(), path.components().collect());
    p.len() >= r.len() && r.iter().zip(&p).all(|(a, b)| same(a, b))
}

/// Whether a granted folder has no link on its way (`no_link_off_the_drive`) and is named as the system resolves it
/// (`canonicalize` gives it back as it is): its own names need no walk again. Found once a process for each folder
/// (what a host grants is resolved when granted: `\\?\C:\...` on Windows).
fn resolved_root(root: &std::path::Path) -> bool {
    static FOUND: OnceLock<Mutex<HashMap<std::path::PathBuf, bool>>> = OnceLock::new();
    let found = FOUND.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(known) = found.lock().ok().and_then(|f| f.get(root).copied()) {
        return known;
    }
    let resolved = no_link_off_the_drive(root).is_ok() && std::fs::canonicalize(root).is_ok_and(|c| c == root);
    if let Ok(mut f) = found.lock() {
        f.insert(root.to_path_buf(), resolved);
    }
    resolved
}

/// The deepest folder of `path` that exists, resolved by the system; the names below it appended as written. None
/// when a name that is there does not resolve (a link to nothing, or out of reach): what is made through it would be
/// made where it leads.
pub fn resolve_deepest(path: &std::path::Path) -> Option<std::path::PathBuf> {
    let mut existing = path.to_path_buf();
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    loop {
        if let Ok(c) = std::fs::canonicalize(&existing) {
            let mut out = c;
            for t in tail.iter().rev() {
                out.push(t);
            }
            return Some(out);
        }
        if std::fs::symlink_metadata(&existing).is_ok() {
            return None;
        }
        tail.push(existing.file_name()?.to_os_string());
        existing = existing.parent()?.to_path_buf();
    }
}

/// A site's folder as the root its files are confined to, whole (`full_path`): an absolute folder below a drive
/// (`C:\\site`; elsewhere, below `/`). None for anything else: a relative folder (`.`, which `full_path` makes the
/// drive's root: a bundle opened by its file name alone had the whole drive as its site, the host-live audit's R1), a
/// folder without its drive (`\\site`), a drive alone or its root (`C:`, `C:\\`), a share or a device path. What
/// every function that takes a site's root asks first (`resolve` here; the host's `files` and `live`).
pub fn site_root(root: &str) -> Option<String> {
    let r = root.trim();
    if r.is_empty() || r.contains('\0') || r.starts_with("\\\\") || r.starts_with("//") {
        return None;
    }
    let b = r.as_bytes();
    let rooted = if cfg!(windows) {
        b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/')
    } else {
        // Elsewhere a path below `/` is rooted in either form: its own, and this module's (`full_path`, `\` separators),
        // which is what every caller hands this function (lilyframe-host's `read_site_file` takes `full_path(folder)`).
        // Without the second, no site opened at all on macOS or Linux: every page was "not a file of the site".
        b[0] == b'/' || b[0] == b'\\' || (b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/'))
    };
    if !rooted {
        return None;
    }
    let full = full_path(r);
    // (A drive's root, or the root itself: no site.)
    let below = full.trim_end_matches('\\');
    let folder = below.rsplit_once('\\').map_or(below, |p| p.1);
    (!folder.is_empty() && !folder.ends_with(':')).then_some(full)
}

/// An application's own URL schemes (an Electron app's `vscode-file://vscode-app/…`): the file each address names, as
/// the one authority on them says (unbound-electron's main process, over the host's link to it). Installed once, by that
/// host; anywhere else no scheme names a file.
static SCHEME_FILES: std::sync::OnceLock<fn(&str) -> Option<String>> = std::sync::OnceLock::new();

/// Installs the authority on an application's own schemes (`scheme_file`); a second one is ignored.
pub fn set_scheme_files(files: fn(&str) -> Option<String>) {
    let _ = SCHEME_FILES.set(files);
}

/// The same authority asked now for a file its answer will be taken for later (`scheme_file`, which then waits only
/// for what has not come): the host of an Electron app's window, whose main process fetches them at the same time.
static SCHEME_AHEAD: std::sync::OnceLock<fn(&str)> = std::sync::OnceLock::new();

/// Installs the way to ask the authority ahead (`resolve_ahead`); a second one is ignored.
pub fn set_scheme_files_ahead(ahead: fn(&str)) {
    let _ = SCHEME_AHEAD.set(ahead);
}

/// Whether an authority on addresses fetches ahead (`resolve_ahead`): a page's files are then asked for together.
pub fn asks_ahead() -> bool {
    SCHEME_AHEAD.get().is_some()
}

thread_local! {
    /// What the request this thread makes says for itself (`saying`).
    static SAYS: std::cell::Cell<Option<u8>> = const { std::cell::Cell::new(None) };
}

/// Runs `ask`, what it asks the authority for saying of its page what `policy` lets it (`node::REFERRER_POLICIES`, from 1, or
/// `node::ANSWERS_POLICY`): an element's own word, or its page's where the element is. None: as the page says once it is asked.
/// (Beside the names, which are the same whatever a request says: one that is asked for twice has its first asker's word, as
/// Chromium's.)
pub fn saying<R>(policy: Option<u8>, ask: impl FnOnce() -> R) -> R {
    struct Restore(Option<u8>);
    impl Drop for Restore {
        fn drop(&mut self) {
            SAYS.with(|s| s.set(self.0));
        }
    }
    let _restore = Restore(SAYS.with(|s| s.replace(policy)));
    ask()
}

/// What the request this thread makes says for itself (`saying`).
pub fn said() -> Option<u8> {
    SAYS.with(std::cell::Cell::get)
}

/// What a file is asked for as: its request says so (what it is for, what it accepts, whether CORS lets it be read), by what
/// asks for it and never by how its address ends: a sheet at `/css?family=…`, a script at `/collect.png`. A picture's name
/// says it already (`IMAGE`), and a module's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AskedAs {
    Style,
    Script,
    Worker,
    /// A script that a worker takes in (`importScripts`), which is one by its type alone.
    Imported,
    Font,
    Video,
    Audio,
}

impl AskedAs {
    /// Fetch's name for it (its destination), as the main process is told.
    pub fn word(self) -> &'static str {
        match self {
            AskedAs::Style => "style",
            AskedAs::Script => "script",
            AskedAs::Worker => "worker",
            AskedAs::Imported => "imported",
            AskedAs::Font => "font",
            AskedAs::Video => "video",
            AskedAs::Audio => "audio",
        }
    }
}

thread_local! {
    /// What the files this thread asks for are for (`asking`).
    static ASKED_AS: std::cell::Cell<Option<AskedAs>> = const { std::cell::Cell::new(None) };
}

/// Runs `ask`, what it asks the authority for being `what`, whoever asks around it. (Beside the names, as `saying`: a file
/// asked for as two things is asked for once, as the first.)
pub fn asking<R>(what: AskedAs, ask: impl FnOnce() -> R) -> R {
    struct Restore(Option<AskedAs>);
    impl Drop for Restore {
        fn drop(&mut self) {
            ASKED_AS.with(|a| a.set(self.0));
        }
    }
    let _restore = Restore(ASKED_AS.with(|a| a.replace(Some(what))));
    ask()
}

/// What the file this thread asks for is for (`asking`); None where nobody said.
pub fn asked_as() -> Option<AskedAs> {
    ASKED_AS.with(std::cell::Cell::get)
}

/// Who is told what a page says of itself to all it asks for (`page_says`).
static PAGE_SAYS: std::sync::OnceLock<fn(u8)> = std::sync::OnceLock::new();

/// Installs who is told of a page's `<meta name=referrer>` as it is read; a second one is ignored.
pub fn set_page_says(says: fn(u8)) {
    let _ = PAGE_SAYS.set(says);
}

/// The page being read says `policy` of itself (`node::REFERRER_POLICIES`, from 1) with all it asks for from now on.
pub(crate) fn page_says(policy: u8) {
    if let Some(says) = PAGE_SAYS.get() {
        says(policy);
    }
}

/// Asks the authority now for the file `href` names, when `resolve` would ask it (an address of an application's
/// scheme, a page from the web's), its answer taken when `resolve` asks: the page's files it will read one after the
/// other (its @font-face fonts) fetched at the same time, as a browser fetches them. Before, each waited for the one
/// before it: Claude's sign-in page read its 38 fonts one at a time, its window white meanwhile. Nothing for a file of
/// this disk, and without such an authority.
pub fn resolve_ahead(root: &str, directory: &str, href: &str, what: AskedAs) {
    asking(what, || name_ahead(root, directory, href, ""));
}

/// `resolve_ahead` for a script: `mark` goes before its address, the words its page's world asks for a module with
/// (09-host.js's `asModule`); empty for a classic one. Asked for otherwise than it is taken, a module was fetched twice, once
/// as a classic script, with the user's cookies for another site.
pub fn script_ahead(root: &str, directory: &str, href: &str, mark: &str) {
    asking(AskedAs::Script, || name_ahead(root, directory, href, mark));
}

/// Asks ahead for the file `href` names, `mark` before its address.
fn name_ahead(root: &str, directory: &str, href: &str, mark: &str) {
    let Some(ahead) = SCHEME_AHEAD.get() else { return };
    if is_data(href) || file_url_path(href).is_some() {
        return;
    }
    if let Some(Resolved::Address(address)) = resolve_to(root, directory, href) {
        ahead(&format!("{mark}{}", address.trim()));
    }
}

/// Before the address of a picture, what the authority is asked for: a picture whatever its address ends with, as an img and
/// a style's `url()` ask (no CORS, with the user's cookies); or as an img with a `crossorigin` attribute asks, under CORS,
/// its cookies only for `use-credentials`. The three are never the same answer: what CORS let a page read is not what it was
/// only let show.
pub const IMAGE: &str = "image\n";
pub const IMAGE_CORS: &str = "image cors\n";
pub const IMAGE_COOKIES: &str = "image cors+\n";

/// How a picture's source is asked for (`IMAGE` for one that does not say), and the source.
pub fn image_asked(source: &str) -> (&'static str, &str) {
    let marked = [IMAGE, IMAGE_CORS, IMAGE_COOKIES].into_iter().find_map(|mark| Some((mark, source.strip_prefix(mark)?)));
    marked.unwrap_or((IMAGE, source))
}

/// An img's source, and the mark its `crossorigin` attribute asks it with; as it is for one without, and for the bytes
/// an address holds itself.
pub(crate) fn image_with_cors(source: String, crossorigin: Option<&str>) -> String {
    let local = |s: &str| ["data:", "blob:"].iter().any(|l| s.trim_start().get(..5).is_some_and(|s| s.eq_ignore_ascii_case(l)));
    match crossorigin {
        Some(c) if !source.trim().is_empty() && !local(&source) => format!("{}{source}", if c.eq_ignore_ascii_case("use-credentials") { IMAGE_COOKIES } else { IMAGE_CORS }),
        _ => source,
    }
}

/// `resolve_ahead` for a picture, asked for as it will be taken.
pub(crate) fn image_ahead(root: &str, directory: &str, source: &str) {
    let (mark, source) = image_asked(source);
    name_ahead(root, directory, source, mark);
}

/// What the authority on addresses says of a picture's address now (`set_scheme_pictures`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PictureAnswer {
    /// The file it is, None for none (not found, refused).
    Known(Option<String>),
    /// Asked, its answer not come yet.
    Coming,
}

/// The way to ask the authority for a picture without waiting for its answer, when the host installs one.
static SCHEME_PICTURES: std::sync::OnceLock<fn(&str) -> PictureAnswer> = std::sync::OnceLock::new();

/// Installs the way to ask the authority for a picture without waiting (`LatePictures`); a second one is ignored.
pub fn set_scheme_pictures(pictures: fn(&str) -> PictureAnswer) {
    let _ = SCHEME_PICTURES.set(pictures);
}

thread_local! {
    /// The addresses of the pictures asked while a page is built whose answers are to come (`LatePictures`); None
    /// outside a build that can take them later, where a picture is waited for.
    static COMING: std::cell::RefCell<Option<Vec<String>>> = const { std::cell::RefCell::new(None) };
    /// Whether the last picture asked is to come (`picture_coming`).
    static LAST_COMING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// While it lives, a page built on this thread does not wait for its pictures: one whose answer is to come is none for
/// now, its address noted (`take_coming`) for the elements it is in to be built again once it has come
/// (`CompiledPage::pictures_come`), as a browser shows a page before its pictures. Before, the first layout waited for
/// the last of them: Wikipedia's page on frogs stayed white for 5.7 s, 97 % of it waiting.
pub struct LatePictures(Option<Vec<String>>);

impl LatePictures {
    /// (With `take_later` false, a page nothing brings its pictures to later: each is waited for.)
    pub fn during(take_later: bool) -> LatePictures {
        LatePictures(COMING.with(|c| c.replace(take_later.then(Vec::new))))
    }
}

impl Drop for LatePictures {
    fn drop(&mut self) {
        COMING.with(|c| c.replace(self.0.take()));
    }
}

/// The addresses noted since the last call (`LatePictures`).
pub(crate) fn take_coming() -> Vec<String> {
    COMING.with(|c| c.borrow_mut().as_mut().map(std::mem::take).unwrap_or_default())
}

/// What `ask` gives, and the addresses it alone noted, told apart from those noted before.
pub(crate) fn coming_in<T>(ask: impl FnOnce() -> T) -> (T, Vec<String>) {
    let before = take_coming();
    let out = ask();
    let asked = COMING.with(|c| c.borrow_mut().as_mut().map(|list| std::mem::replace(list, before)).unwrap_or_default());
    (out, asked)
}

/// Whether the last picture this thread asked for (`image_address`) is to come: none for now, not a broken one.
pub fn picture_coming() -> bool {
    LAST_COMING.with(std::cell::Cell::get)
}

/// The file a picture's address is (`scheme_file`), asked for with `mark`, not waited for while a page is built
/// (`LatePictures`).
fn scheme_picture(mark: &str, address: &str) -> Option<String> {
    let address = address.trim();
    if !has_scheme(address) {
        return None;
    }
    let address = &format!("{mark}{address}");
    let late = COMING.with(|c| c.borrow().is_some());
    let Some(pictures) = SCHEME_PICTURES.get().filter(|_| late) else { return scheme_file(address) };
    match pictures(address) {
        PictureAnswer::Known(file) => file.map(|f| answered(&f)),
        PictureAnswer::Coming => {
            LAST_COMING.with(|l| l.set(true));
            note_coming(address);
            None
        }
    }
}

/// The fonts a page was built without that are to come (`font_there`), and since when the first was awaited.
static LATE_FONTS: Mutex<(Vec<String>, Option<std::time::Instant>)> = Mutex::new((Vec::new(), None));
/// Whether texts are shown in another font while theirs is to come (`show_late_texts`).
static LATE_TEXTS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// How long a page being opened still waits for its fonts, all together, in microseconds: those kept from a visit before
/// are there in less, and its first picture has its texts.
/// What a step of a page's opening done is said to: a host that traces its start (`lilyframe_host::trace::set_mark`).
static MARK: std::sync::OnceLock<fn(&str)> = std::sync::OnceLock::new();

pub fn set_mark(says: fn(&str)) {
    let _ = MARK.set(says);
}

pub(crate) fn mark(step: impl FnOnce() -> String) {
    if let Some(says) = MARK.get() {
        says(&step());
    }
}

/// How long the page being opened has waited for its fonts, in microseconds.
pub(crate) fn fonts_waited() -> u32 {
    PATIENCE - FONT_PATIENCE.load(std::sync::atomic::Ordering::Relaxed).min(PATIENCE)
}

static FONT_PATIENCE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
const PATIENCE: u32 = 40_000;

thread_local! {
    /// Of the fonts asked on this thread since `with_lateness` began: whether one is to come, and whether the texts set in
    /// it are not to be seen meanwhile.
    static LATENESS: std::cell::Cell<(bool, bool)> = const { std::cell::Cell::new((false, false)) };
}

/// Runs `ask`, and says whether a font it asked for is to come, and hides its texts meanwhile.
pub(crate) fn with_lateness<T>(ask: impl FnOnce() -> T) -> (T, bool, bool) {
    let before = LATENESS.replace((false, false));
    let out = ask();
    let (late, hides) = LATENESS.get();
    LATENESS.set((before.0 | late, before.1 | hides));
    (out, late, hides)
}

thread_local! {
    /// Whether a font that is not there is not asked for either (`without_asking`).
    static UNASKED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The fonts' addresses asked for since the page was opened (`font_there`).
static FONTS_ASKED: Mutex<Option<HashSet<String>>> = Mutex::new(None);

/// Runs `look`; if `unasked`, a font it needs that nothing asked for yet is not asked for: it is one to come, taken if
/// something else brings it.
pub(crate) fn without_asking<T>(unasked: bool, look: impl FnOnce() -> T) -> T {
    struct Before(bool);
    impl Drop for Before {
        fn drop(&mut self) {
            UNASKED.set(self.0);
        }
    }
    let _before = Before(UNASKED.replace(unasked || UNASKED.get()));
    look()
}

/// Whether a font asked since `with_lateness` began is to come: what comes after it in a list is not to be taken for it.
pub(crate) fn font_is_late() -> bool {
    LATENESS.get().0
}

/// A page is opened: its fonts are waited for a little (`FONT_PATIENCE`).
pub(crate) fn wait_for_fonts_a_little() {
    FONT_PATIENCE.store(PATIENCE, std::sync::atomic::Ordering::Relaxed);
    *FONTS_ASKED.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Whether a font's source is there (or is not waited for by this thread's build); None for one that is not, the next of
/// its rule to be looked at. One to come is false: noted for the elements that ask for it to be built again
/// (`take_coming`), as a browser lays out a page before its fonts. Before, the first picture waited for the last of them:
/// apple.com's eight, two thirds of the time its page took to open.
pub(crate) fn font_there(root: &str, directory: &str, address: &str, hides: bool) -> Option<bool> {
    if COMING.with(|c| c.borrow().is_none()) || is_data(address) {
        return Some(true);
    }
    if let Some(name) = address.strip_prefix("local(").and_then(|n| n.strip_suffix(')')) {
        return local_face(name).map(|_| true);
    }
    let (Some(pictures), Some(Resolved::Address(address))) = (SCHEME_PICTURES.get(), resolve_to(root, directory, address)) else { return Some(true) };
    let address = address.trim();
    {
        let mut asked = FONTS_ASKED.lock().unwrap_or_else(|e| e.into_inner());
        let asked = asked.get_or_insert_default();
        if !asked.contains(address) {
            if UNASKED.get() {
                note_coming(address);
                LATENESS.set((true, LATENESS.get().1));
                return Some(false);
            }
            asked.insert(address.to_string());
        }
    }
    loop {
        match asking(AskedAs::Font, || pictures(address)) {
            PictureAnswer::Known(file) => return file.map(|_| true),
            PictureAnswer::Coming => {}
        }
        const LOOK: u32 = 1000;
        let left = FONT_PATIENCE.load(std::sync::atomic::Ordering::Relaxed);
        if left < LOOK {
            break;
        }
        let looked = std::time::Instant::now();
        std::thread::sleep(std::time::Duration::from_micros(LOOK.into()));
        let took = (looked.elapsed().as_micros() as u32).min(left);
        let _ = FONT_PATIENCE.fetch_update(std::sync::atomic::Ordering::Relaxed, std::sync::atomic::Ordering::Relaxed, |l| Some(l.saturating_sub(took)));
    }
    note_coming(address);
    {
        let mut late = LATE_FONTS.lock().unwrap_or_else(|e| e.into_inner());
        if !late.0.iter().any(|a| a == address) {
            late.0.push(address.to_string());
        }
        late.1.get_or_insert_with(std::time::Instant::now);
    }
    LATENESS.set((true, LATENESS.get().1 | (hides && !LATE_TEXTS.load(std::sync::atomic::Ordering::Relaxed))));
    Some(false)
}

/// The address of a style sheet a script added, asked for and still to come: the page goes on without it meanwhile
/// (`CompiledPage::sheet_come`), as a browser's does. None for one that is there. (Before, the page stood still, its
/// timers and its input with it, until the sheet's server had answered.)
pub(crate) fn sheet_coming(site: Option<&(String, String)>, href: &str) -> Option<String> {
    let (root, directory) = site?;
    let pictures = SCHEME_PICTURES.get()?;
    let Some(Resolved::Address(address)) = resolve_to(root, directory, href) else { return None };
    let address = address.trim();
    (asking(AskedAs::Style, || pictures(address)) == PictureAnswer::Coming).then(|| address.to_string())
}

/// Notes an address the element being built is to be built again for (`take_coming`).
fn note_coming(address: &str) {
    COMING.with(|c| {
        if let Some(list) = c.borrow_mut().as_mut()
            && list.last().is_none_or(|last| last != address)
        {
            list.push(address.to_string());
        }
    });
}

/// The fonts the page is shown without, and since when; None when it has them all.
pub fn late_fonts() -> Option<(Vec<String>, std::time::Instant)> {
    let late = LATE_FONTS.lock().unwrap_or_else(|e| e.into_inner());
    late.1.filter(|_| !late.0.is_empty()).map(|since| (late.0.clone(), since))
}

/// The late fonts `come` holds of are no longer (the elements set in them are about to be built again).
pub fn fonts_came(come: &dyn Fn(&str) -> bool) {
    let mut late = LATE_FONTS.lock().unwrap_or_else(|e| e.into_inner());
    late.0.retain(|a| !come(a));
    if late.0.is_empty() {
        late.1 = None;
    }
}

/// Shows from now on the texts whose font is late, in the next of their list. False when they were already.
pub fn show_late_texts() -> bool {
    !LATE_TEXTS.swap(true, std::sync::atomic::Ordering::Relaxed)
}

/// The file an address of an application's own scheme names, as `full_path` (its authority's answer: it may be outside
/// the site, as an Electron app's protocol handler may serve any file); None for an address without a scheme, one the
/// authority does not serve, and when none was installed (`set_scheme_files`).
pub fn scheme_file(address: &str) -> Option<String> {
    let files = SCHEME_FILES.get()?;
    let address = address.trim();
    if !has_scheme(image_asked(address).1) {
        return None;
    }
    Some(answered(&files(address)?))
}

/// A file the authority named, as `full_path`, kept among those it named (`scheme_answer`).
fn answered(file: &str) -> String {
    let file = full_path(file);
    let mut answers = SCHEME_ANSWERS.lock().unwrap_or_else(|e| e.into_inner());
    if answers.len() >= 65536 {
        answers.clear();
    }
    answers.insert(file.clone());
    file
}

/// The files the authority on addresses named (`scheme_file`'s answers, as `full_path`): its own to give a page, as
/// Chromium's network service gives a renderer the bytes of any origin. A page's images are read from its site's folder
/// only, so a page from the web's image of another origin (kept by an Electron app's main process in that origin's
/// folder, not the page's) was never drawn: Claude's sign-in challenge showed blank pictures.
static SCHEME_ANSWERS: Mutex<std::collections::BTreeSet<String>> = Mutex::new(std::collections::BTreeSet::new());

/// Whether the file `full` (as `full_path`) is one the authority on addresses named for an address (`scheme_file`).
pub fn scheme_answer(full: &str) -> bool {
    SCHEME_ANSWERS.lock().unwrap_or_else(|e| e.into_inner()).contains(full)
}

/// The folders that stand for an application's scheme, each with the address it is (`<spool>\\fluxer-app\\app` for
/// `fluxer-app://app`): an Electron app's protocol handler answered a page with bytes, which its main process wrote
/// there at the page's place. A file of such a folder is the scheme's address it stands for (`scheme_site_address`),
/// and the file the authority answers for that address (`resolve`): a page's relative addresses are its scheme's, each
/// asked as it is needed, as Electron asks the handler. Set by the host of that app's window (its INIT's `schemeSite`).
static SCHEME_SITES: Mutex<Vec<(String, String, bool)>> = Mutex::new(Vec::new());

/// Makes the folder `root` stand for the scheme address `base` (`fluxer-app://app`); the folder's earlier one replaced.
pub fn set_scheme_site(root: &str, base: &str) {
    register_site(root, base, false);
}

/// Unbound stores each reply under a distinct first component of the mirror.
pub fn set_answer_site(root: &str, base: &str) {
    register_site(root, base, true);
}

fn register_site(root: &str, base: &str, answer_folders: bool) {
    let Some(root) = site_root(root) else { return };
    let root = root.trim_end_matches('\\').to_string();
    let base = base.trim().trim_end_matches('/').to_string();
    let mut sites = SCHEME_SITES.lock().unwrap_or_else(|e| e.into_inner());
    sites.retain(|(r, _, _)| *r != root);
    sites.push((root, base, answer_folders));
}

/// The scheme address the file `full` (as `full_path`) stands for, its names escaped (`<root>\\assets\\a b.js` is
/// `fluxer-app://app/assets/a%20b.js`); None for a file of no folder set by `set_scheme_site`.
pub fn scheme_site_address(full: &str) -> Option<String> {
    let sites = SCHEME_SITES.lock().unwrap_or_else(|e| e.into_inner());
    sites.iter().find_map(|(root, base, answer_folders)| {
        let rest = if full == root { "" } else { full.strip_prefix(root.as_str())?.strip_prefix('\\')? };
        let rest = if *answer_folders {
            let (folder, path) = rest.split_once('\\').unwrap_or((rest, ""));
            match folder.strip_prefix(".unbound-answer-") {
                Some(id) if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) => path,
                _ => rest,
            }
        } else {
            rest
        };
        let names: Vec<String> = rest.split('\\').map(|name| escape_url_name(&address_name(name))).collect();
        Some(format!("{base}/{}", names.join("/")))
    })
}

/// The address a page asks for as `href`, from `directory`, a folder that stands for a scheme's site (`set_scheme_site`: a page
/// from the web's own, or the one its answers are kept in), as `resolve` asks it but without its fragment; None from any
/// other folder, and for a `data:` or a `blob:` address, which ask for nothing.
pub fn asked_address(directory: &str, href: &str) -> Option<String> {
    let directory = full_path(directory);
    let root = {
        let sites = SCHEME_SITES.lock().unwrap_or_else(|e| e.into_inner());
        sites.iter().map(|(root, _, _)| root).find(|root| directory.strip_prefix(root.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with('\\')))?.clone()
    };
    if is_data(href) || href.trim_start().get(..5).is_some_and(|s| s.eq_ignore_ascii_case("blob:")) {
        return None;
    }
    match resolve_to(&root, &directory, href)? {
        Resolved::Address(address) => Some(address.split('#').next().unwrap_or("").to_string()),
        Resolved::File(_) => None,
    }
}

/// Whether the file `full` (as `full_path`) is in a folder set by `set_scheme_site`.
fn in_scheme_site(full: &str) -> bool {
    let sites = SCHEME_SITES.lock().unwrap_or_else(|e| e.into_inner());
    sites.iter().any(|(root, _, _)| full.strip_prefix(root.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with('\\')))
}

/// A name of an address as a file's: a `:` and a `\` on every system (`full_path` takes `a:` for a drive, `\` for what parts
/// two names: the page at `/a:b/` closed its window); on Windows, which takes none of `< > : " | ? *`, no control character,
/// and drops a last dot or space, those too. Each is at its place in U+F000 to U+F07F, as Cygwin and WSL write them, and as
/// unbound-electron writes a page's files (protocol.cjs's `fileName`). `.` and `..` are themselves.
fn file_name(name: &str) -> std::borrow::Cow<'_, str> {
    let refused = |c: char| matches!(c, ':' | '\\') || cfg!(windows) && matches!(c, '<' | '>' | '"' | '|' | '?' | '*' | '\x01'..='\x1f');
    let ends = |c: char| cfg!(windows) && matches!(c, '.' | ' ');
    if name == "." || name == ".." || !name.contains(refused) && !name.ends_with(ends) {
        return name.into();
    }
    let last = name.chars().count() - 1;
    let place = |(i, c): (usize, char)| if refused(c) || i == last && ends(c) { char::from_u32(0xF000 + c as u32).unwrap_or(c) } else { c };
    name.chars().enumerate().map(place).collect::<String>().into()
}

/// The name of an address that `file_name` or unbound-electron wrote: a `:`, a `\`, a `?` and a `#` on every system (a page
/// is named with its query and its fragment after it), the others on Windows.
fn address_name(name: &str) -> std::borrow::Cow<'_, str> {
    let ours = |c: char| matches!(c, '\u{F023}' | '\u{F03A}' | '\u{F03F}' | '\u{F05C}') || cfg!(windows) && matches!(c, '\u{F001}'..='\u{F01F}' | '\u{F020}' | '\u{F022}' | '\u{F02A}' | '\u{F02E}' | '\u{F03C}' | '\u{F03E}' | '\u{F07C}');
    if !name.contains(ours) {
        return name.into();
    }
    name.chars().map(|c| if ours(c) { char::from_u32(c as u32 - 0xF000).unwrap_or(c) } else { c }).collect::<String>().into()
}

/// A name of a path as a segment of a URL's path: what is not unreserved, a sub-delimiter, `:` or `@` percent-escaped.
fn escape_url_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~!$&'()*+,;=:@".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// The file `href` names in the site (a path from the site's root, or from the page's folder); None for an address
/// on the web or outside the site (`within_root`: by component, links resolved), and for a root that is no site's
/// folder (`site_root`: `.`, a drive's root; nothing is a file of such a site). In a folder that stands for an
/// application's scheme (`set_scheme_site`), the file its authority answers for the scheme's address.
pub fn resolve(root: &str, directory: &str, href: &str) -> Option<String> {
    match resolve_to(root, directory, href)? {
        Resolved::Address(address) => scheme_file(&address),
        Resolved::File(file) => Some(file),
    }
}

/// What an iframe's `src` names in the site: its file, or its address when the web's answer is kept at another site's place
/// (its server sent the request on there). That page is the other site's, and its host loads it from its address as it does
/// one written so (taken for a file of the page's, it was outside its site and the iframe stayed empty).
pub fn frame_page(root: &str, directory: &str, href: &str) -> (Option<String>, Option<String>) {
    let there = |path: &String| crate::held::is_file(path);
    let web = |a: &str| ["http:", "https:"].iter().any(|s| a.get(..s.len()).is_some_and(|start| start.eq_ignore_ascii_case(s)));
    let origin = |a: &str| a.split('/').take(3).collect::<Vec<_>>().join("/");
    match resolve_to(root, directory, href) {
        // (A page from the web: its iframe's document is asked for as one, by its address as written, by who shows it. Asked
        // here for its file, it was fetched twice, the first time as a file of the page around it, the second at the name
        // that file had been given, `/embed~5f3a…?v=1`; and an address answered 404 showed nothing.)
        Some(Resolved::Address(address)) if asks_ahead() && web(&address) => {
            let fragment = href.trim().find('#').map_or("", |i| &href.trim()[i..]);
            let whole = if address.contains('#') { address } else { format!("{address}{fragment}") };
            (None, Some(whole))
        }
        Some(Resolved::Address(address)) => match scheme_file(&address).filter(there) {
            Some(file) if web(&address) && scheme_site_address(&full_path(&file)).map(|at| origin(&at)) != Some(origin(&address)) => (None, Some(address)),
            file => (file, None),
        },
        Some(Resolved::File(file)) => (Some(file).filter(there), None),
        None => (None, None),
    }
}

/// What `href` names for `resolve`: an address its authority answers, or a file of the site.
enum Resolved {
    Address(String),
    File(String),
}

fn resolve_to(root: &str, directory: &str, href: &str) -> Option<Resolved> {
    let root = &site_root(root)?;
    let path = href.trim().split(['?', '#']).next().unwrap_or("");
    if path.starts_with("//") {
        // (A scheme-relative address, `//cdn.example.com/a.css`, of a page whose folder stands for a scheme (a page
        // from the web, `https://…`): that scheme's address, which its authority answers.)
        let scheme = scheme_site_address(&full_path(directory)).and_then(|a| a.split_once(':').map(|(s, _)| s.to_string()));
        return scheme.map(|s| Resolved::Address(format!("{s}:{}", href.trim())));
    }
    if path.is_empty() {
        return None;
    }
    if let Some(file) = file_url_path(href) {
        // (A `file:` URL into the site, as a script makes one from the page's own address: Vite's preload helper links
        // a chunk's style sheet by `new URL(import.meta.resolve(dep))`, Claude desktop's window page; read as nothing,
        // the sheet was empty and the page drawn without its styles. Outside the site, or on another host, none: as an
        // image's (`image_address`) and a font's (`font_source`).)
        let full = full_path(&file);
        return within_root(root, &full).then_some(Resolved::File(full));
    }
    if has_scheme(path) {
        // (An application's own scheme, `vscode-file://…`, when its authority was installed: `scheme_file`.)
        return Some(Resolved::Address(href.to_string()));
    }
    // (In a folder that stands for a scheme, a name the system or this module takes for no file's is the address's all the
    // same. There a `\` parts two names, one that is escaped is a name's own.)
    let named = (cfg!(windows) || path.contains([':', '\\', '%'])) && in_scheme_site(&full_path(directory));
    let mut path = if named { unescape(&path.replace('\\', "/")) } else { unescape(path) };
    if named {
        path = path.split('/').map(file_name).collect::<Vec<_>>().join("/");
    }
    let full = full_path(&if let Some(rest) = path.strip_prefix('/') {
        combine(root, rest.trim_start_matches('/'))
    } else {
        combine(directory, &path)
    });
    if !within_root(root, &full) {
        return None;
    }
    // (A page of an application's scheme, served from the folder that stands for it: the address, its query kept, is
    // the scheme's, and the file the one its authority answers.)
    if let Some(address) = scheme_site_address(&full) {
        let before_fragment = href.trim().split('#').next().unwrap_or("");
        let query = before_fragment.find('?').map_or("", |i| &before_fragment[i..]);
        return Some(Resolved::Address(format!("{address}{query}")));
    }
    Some(Resolved::File(full))
}

/// The path a `file:` URL names on this machine (`file:///C:/a/b%20c.woff`, VS Code's `file:///c:/…`): unescaped as
/// `Uri.UnescapeDataString` does, its query and fragment cut; None for another address or a file on another host.
pub fn file_url_path(address: &str) -> Option<String> {
    let address = address.trim();
    if !address.get(..7).is_some_and(|s| s.eq_ignore_ascii_case("file://")) {
        return None;
    }
    let rest = address[7..].split(['?', '#']).next().unwrap_or("");
    let rest = if rest.get(..9).is_some_and(|s| s.eq_ignore_ascii_case("localhost")) { &rest[9..] } else { rest };
    let path = unescape(rest.strip_prefix('/')?);
    let drive = path.len() >= 2 && path.as_bytes()[0].is_ascii_alphabetic() && path.as_bytes()[1] == b':';
    // The drive in upper case (VS Code writes file:///c:/…): Path.GetFullPath keeps its case, full_path does not.
    Some(if drive { format!("{}{}", path[..1].to_ascii_uppercase(), &path[1..]) } else { format!("/{path}") })
}

/// The font file an `@font-face` source names in the site (a path from its root or the page's folder, or a `file:`
/// URL into it), as the host reads it (`woff::font_file`: a WOFF 1.0 decoded to its sfnt in the cache); a data: URL's
/// font, written in that cache (`woff::font_in`); None for a source outside the site, missing, or that the host cannot
/// read.
pub fn font_source(root: &str, directory: &str, address: &str) -> Option<String> {
    if is_data(address) {
        return data_font(root, address);
    }
    if let Some(name) = address.strip_prefix("local(").and_then(|n| n.strip_suffix(')')) {
        return local_face(name);
    }
    let file = match file_url_path(address) {
        Some(path) => Some(full_path(&path)).filter(|f| within_root(root, f)),
        None => asking(AskedAs::Font, || resolve(root, directory, address)),
    }?;
    // Opened in the platform's form: on macOS `\Users\…\codicon.ttf` names no file, `/Users/…/codicon.ttf` does (the
    // face's file is then that path, as the engine and the host open it).
    let file = os_path(&file);
    if !crate::held::is_file(&file) {
        return None;
    }
    crate::woff::font_file(root, &file)
}

/// The file of a face of the machine by its full or its PostScript name ("Arial Bold", "Arial-BoldMT", "Roboto-Regular"),
/// as `src: local()` names it.
fn local_face(name: &str) -> Option<String> {
    let name = name.trim().to_ascii_lowercase();
    let faces = platform_faces();
    // (The faces are named "arial", "arial bold": a PostScript name says the style after a hyphen, Monotype's an MT.)
    let plain = name.replace('-', " ").replace("bolditalic", "bold italic");
    let plain = plain.strip_suffix("mt").unwrap_or(&plain).trim();
    let regular = plain.strip_suffix(" regular").unwrap_or(plain);
    [name.as_str(), plain, regular].iter().find_map(|n| faces.get(*n)).map(|file| os_path(file).into_owned())
}

/// Whether an address is a data: URL.
fn is_data(address: &str) -> bool {
    is_data_url(address.trim_start())
}

/// The same with nothing before it. (A name may be of any script: its fifth byte may be inside a character.)
pub(crate) fn is_data_url(address: &str) -> bool {
    address.get(..5).is_some_and(|scheme| scheme.eq_ignore_ascii_case("data:"))
}

/// The font a data: URL of the page at `root` holds, as a file (`woff::font_in`), decoded once an address (kept by its
/// length and hash: an address is the whole font) and a place.
fn data_font(root: &str, address: &str) -> Option<String> {
    type Seen = std::collections::HashMap<(crate::keep::Place, crate::keep::AddressId), Option<String>>;
    static SEEN: std::sync::OnceLock<std::sync::Mutex<Seen>> = std::sync::OnceLock::new();
    let address = address.trim();
    let address_id = crate::keep::address_id(address);
    let place = crate::keep::font_place(root, crate::keep::font_said(address_id))?;
    let id = (place.clone(), address_id);
    let seen = SEEN.get_or_init(Default::default);
    let known = seen.lock().unwrap_or_else(|e| e.into_inner()).get(&id).cloned();
    if let Some(file) = known
        && file.as_ref().is_none_or(|f| std::path::Path::new(f).is_file())
    {
        return file;
    }
    let file = read_image(address).and_then(|bytes| crate::woff::font_in(&bytes, &place));
    seen.lock().unwrap_or_else(|e| e.into_inner()).insert(id, file.clone());
    file
}

/// An image's address: a data: URL as it is, a file of the site (by a path, or by a `file:` URL into it, as a script
/// names it: VS Code's extensions' icons, `file:///d:/…/extensions/ipynb/media/icon.png`); for the web, the file the
/// authority on addresses answers (`scheme_file`: an Electron app's main process, for a page from the web), else None
/// (offline, or to come: `picture_coming`).
pub fn image_address(root: &str, directory: &str, src: &str) -> Option<String> {
    LAST_COMING.with(|l| l.set(false));
    let (mark, src) = image_asked(src);
    let mut address = src.trim().to_string();
    if is_data_url(&address) {
        return Some(address);
    }
    if let Some(path) = file_url_path(&address) {
        let full = full_path(&path);
        return within_root(root, &full).then_some(full);
    }
    if address.starts_with("//") {
        address = format!("https:{address}");
    }
    let lower = address.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return scheme_picture(mark, &address);
    }
    match resolve_to(root, directory, &address)? {
        Resolved::Address(address) => scheme_picture(mark, &address),
        Resolved::File(file) => Some(file),
    }
}

/// What an `<audio>` or a `<video>` plays: a file of the site (`resolve`), or, in a page built without waiting for the
/// web (`LatePictures`), the address itself (true): the host asks for it when the element is to show or play it. Before,
/// it was read whole before the page's first layout, one after the other, `preload="none"` too: an article with three
/// sounds and two videos stayed white while they were downloaded.
pub fn media_address(root: &str, directory: &str, src: &str) -> Option<(String, bool)> {
    match resolve_to(root, directory, src)? {
        Resolved::File(file) => Some((file, false)),
        Resolved::Address(address) => {
            let address = address.trim();
            let lower = address.get(..8).unwrap_or(address).to_ascii_lowercase();
            let late = SCHEME_PICTURES.get().is_some() && COMING.with(|c| c.borrow().is_some());
            if late && (lower.starts_with("http://") || lower.starts_with("https://")) {
                return Some((address.to_string(), true));
            }
            Some((scheme_file(address)?, false))
        }
    }
}

/// The address `relative` names from the address `base` (a style sheet's `url()` from the sheet's own address): a
/// scheme-relative one (`//h/x`) takes `base`'s scheme, a path from the root (`/x`) its origin, any other relative one
/// its folder, `.` and `..` removed; an address with a scheme, a fragment alone and a data: URL as they are.
pub fn join_address(base: &str, relative: &str) -> String {
    let relative = relative.trim();
    if relative.is_empty() || relative.starts_with('#') || has_scheme(relative) {
        return relative.to_string();
    }
    let Some((scheme, rest)) = base.split_once("://") else { return relative.to_string() };
    if relative.starts_with("//") {
        return format!("{scheme}:{relative}");
    }
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, path) = rest.split_at(authority_end);
    let path = path.split(['?', '#']).next().unwrap_or("");
    let (relative_path, tail) = match relative.find(['?', '#']) {
        Some(i) => relative.split_at(i),
        None => (relative, ""),
    };
    let joined = if relative_path.starts_with('/') {
        relative_path.to_string()
    } else if relative_path.is_empty() {
        path.to_string()
    } else {
        let folder = &path[..path.rfind('/').map_or(0, |i| i + 1)];
        format!("{}{relative_path}", if folder.is_empty() { "/" } else { folder })
    };
    format!("{scheme}://{authority}{}{tail}", without_dot_names(&joined))
}

/// An address's path with its `.` and `..` names applied (a last one leaving the folder's slash), starting with `/`.
fn without_dot_names(joined: &str) -> String {
    let mut names: Vec<&str> = Vec::new();
    let parts: Vec<&str> = joined.split('/').collect();
    let last = parts.len() - 1;
    for (i, name) in parts.iter().enumerate() {
        match *name {
            "." if i == last => names.push(""),
            "." => {}
            ".." => {
                if names.len() > 1 {
                    names.pop();
                }
                if i == last {
                    names.push("");
                }
            }
            n => names.push(n),
        }
    }
    let mut joined = names.join("/");
    if !joined.starts_with('/') {
        joined.insert(0, '/');
    }
    joined
}

/// A style sheet's relative `url()`s and `@import`s made addresses of their own, read from the sheet's address
/// (`join_address`): a sheet from another origin than its page's, whose relative names are its own origin's.
pub fn rebase_urls_to_address(css: &str, sheet_address: &str) -> String {
    rewrite_urls(css, &|address: &str| -> String {
        let trimmed = address.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || has_scheme(trimmed) {
            return address.to_string();
        }
        join_address(sheet_address, trimmed)
    })
}

/// A style sheet's relative `url()`s and `@import`s made relative to the site's root (`/…`).
pub fn rebase_urls(css: &str, sheet_directory: &str, root: &str) -> String {
    rewrite_urls(css, &|address: &str| -> String {
        let trimmed = address.trim();
        if trimmed.is_empty() || trimmed.starts_with('/') || trimmed.starts_with('#') || has_scheme(trimmed) {
            return address.to_string();
        }
        let cut = trimmed.find(['?', '#']);
        let (path, rest) = match cut {
            Some(c) => (&trimmed[..c], &trimmed[c..]),
            None => (trimmed, ""),
        };
        let full = full_path(&combine(sheet_directory, &unescape(path)));
        if !lexically_within(root, &full) {
            return address.to_string();
        }
        let relative = full[root.len()..].trim_start_matches('\\').replace('\\', "/");
        format!("/{relative}{rest}")
    })
}

/// A style sheet with each address of its `url()`s and `@import`s replaced by what `rebase` makes of it.
fn rewrite_urls(css: &str, rebase: &dyn Fn(&str) -> String) -> String {
    rewrite_imports(rewrite_url_functions(css, rebase), rebase)
}

/// The index of the first character from `j` that is not white space.
fn skip_css_white(css: &str, mut j: usize) -> usize {
    while let Some(c) = css.get(j..).and_then(|r| r.chars().next()).filter(|c| c.is_whitespace()) {
        j += c.len_utf8();
    }
    j
}

/// The `data:` addresses of a text's `url()`s, as they are written.
pub fn data_addresses(css: &str) -> Vec<String> {
    let found = std::cell::RefCell::new(Vec::new());
    rewrite_url_functions(css, &|address: &str| {
        if is_data(address) {
            found.borrow_mut().push(address.to_string());
        }
        String::new()
    });
    found.into_inner()
}

/// `url\(\s*(['"]?)([^'")]*)\1\s*\)`: each address rebased.
fn rewrite_url_functions(css: &str, rebase: &dyn Fn(&str) -> String) -> String {
    let b = css.as_bytes();
    let mut out = String::with_capacity(css.len());
    let mut copied = 0;
    let mut from = 0;
    // (From one `(` to the next: a sheet has few, the search for one byte passes over the rest quickly.)
    while let Some(at) = css[from..].find('(').map(|p| p + from) {
        let i = at.wrapping_sub(3);
        from = at + 1;
        if at < copied + 3 || !b[i..at].eq_ignore_ascii_case(b"url") {
            continue;
        }
        let start = skip_css_white(css, at + 1);
        let found = url_argument(css, start, Some(b'\'')).or_else(|| url_argument(css, start, Some(b'"'))).or_else(|| url_argument(css, start, None));
        if let Some((address, end, q)) = found {
            out.push_str(&css[copied..i]);
            out.push_str(&format!("url({q}{}{q})", rebase(&address)));
            copied = end;
            from = end;
        }
    }
    out.push_str(&css[copied..]);
    out
}

/// A url()'s argument from `start` written with `quote` (or none): its address, the index past the `)`, and the quote
/// as written. A quoted one is a CSS string, to its own quote (a backslash escaping the next character): the other
/// quote and `)` are its text (an SVG data URL's `filter='url(%23n)'`); an unquoted one ends at `)` and holds no quote.
fn url_argument(css: &str, start: usize, quote: Option<u8>) -> Option<(String, usize, String)> {
    let b = css.as_bytes();
    let mut j = start;
    if let Some(q) = quote {
        if b.get(j) != Some(&q) {
            return None;
        }
        j += 1;
    }
    let from = j;
    match quote {
        Some(q) => {
            while j < b.len() && b[j] != q && b[j] != b'\n' {
                j += if b[j] == b'\\' { 2 } else { 1 };
            }
            j = j.min(b.len());
        }
        None => {
            while j < b.len() && !matches!(b[j], b'\'' | b'"' | b')') {
                j += 1;
            }
        }
    }
    let address = css[from..j].to_string();
    if let Some(q) = quote {
        if b.get(j) != Some(&q) {
            return None;
        }
        j += 1;
    }
    let k = skip_css_white(css, j);
    (b.get(k) == Some(&b')')).then(|| (address, k + 1, quote.map(|q| (q as char).to_string()).unwrap_or_default()))
}

/// `@import\s+(['"])([^'"]+)\1`: each address rebased.
fn rewrite_imports(sheet: String, rebase: &dyn Fn(&str) -> String) -> String {
    let css = sheet.as_str();
    let b = css.as_bytes();
    let mut out = String::new();
    let mut copied = 0;
    let mut next = 0;
    while let Some(i) = css[next..].find('@').map(|p| p + next) {
        next = i + 1;
        if !b[next..].get(..6).is_some_and(|name| name.eq_ignore_ascii_case(b"import")) {
            continue;
        }
        let Some((q, from, k)) = import_address(css, i + 7) else { continue };
        out.push_str(&css[copied..i]);
        out.push_str(&format!("@import {}{}{}", q as char, rebase(&css[from..k]), q as char));
        copied = k + 1;
        next = copied;
    }
    if copied == 0 {
        return sheet;
    }
    out.push_str(&css[copied..]);
    out
}

/// An @import's quoted address after its keyword (`j` just past it, white space first): its quote, where the address
/// starts and where it ends (its closing quote).
fn import_address(css: &str, j: usize) -> Option<(u8, usize, usize)> {
    let b = css.as_bytes();
    let ws_start = j;
    let j = skip_css_white(css, j);
    if j == ws_start || j >= b.len() || !matches!(b[j], b'\'' | b'"') {
        return None;
    }
    let q = b[j];
    let from = j + 1;
    let mut k = from;
    while k < b.len() && !matches!(b[k], b'\'' | b'"') {
        k += 1;
    }
    if k == from || k >= b.len() || b[k] != q {
        return None;
    }
    Some((q, from, k))
}

/// Standard base64 (as .NET's `Convert.FromBase64String` takes it once white space is gone).
fn base64(text: &str) -> Option<Vec<u8>> {
    let b = text.as_bytes();
    if b.len() % 4 != 0 {
        return None;
    }
    let value = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => (c - b'A') as u32,
            b'a'..=b'z' => (c - b'a' + 26) as u32,
            b'0'..=b'9' => (c - b'0' + 52) as u32,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        })
    };
    let mut out = Vec::with_capacity(b.len() / 4 * 3);
    for (n, chunk) in b.chunks(4).enumerate() {
        let last = n == b.len() / 4 - 1;
        let pad = chunk.iter().rev().take_while(|&&c| c == b'=').count();
        if pad > 2 || (pad > 0 && !last) {
            return None;
        }
        let mut v = 0u32;
        for &c in &chunk[..4 - pad] {
            v = v << 6 | value(c)?;
        }
        v <<= 6 * pad as u32;
        out.push((v >> 16) as u8);
        if pad < 2 {
            out.push((v >> 8) as u8);
        }
        if pad < 1 {
            out.push(v as u8);
        }
    }
    Some(out)
}

/// A data: URL's bytes (base64, or percent-encoded text), or a file's.
pub fn read_image(address: &str) -> Option<Vec<u8>> {
    if is_data_url(address) {
        let comma = address.find(',')?;
        let header = &address[5..comma];
        let data = &address[comma + 1..];
        return if header.to_ascii_lowercase().ends_with(";base64") {
            // (Its fragment is none of it: `…ggg==#2` was no base64, and no picture.)
            let data = data.split_once('#').map_or(data, |(before, _)| before);
            base64(&unescape(data).replace([' ', '\n', '\r'], ""))
        } else {
            // (A drawing is written with a bare `#` in its colours, and still shows: what follows its last `>` is the fragment.)
            let end = [">", "%3E", "%3e"].into_iter().filter_map(|end| data.rfind(end)).max();
            let fragment = end.and_then(|end| data[end..].find('#').map(|at| end + at));
            Some(unescaped(&data[..fragment.unwrap_or(data.len())]))
        };
    }
    // 32 MB at most, and no more than that read (M3 of site-images' audit: the whole file was read before its length
    // was looked at; one larger than memory ended the process).
    use std::io::Read;
    let file = crate::held::open(address).ok()?;
    if file.length().ok()? > MAX_IMAGE_BYTES {
        return None;
    }
    let mut bytes = Vec::new();
    file.take(MAX_IMAGE_BYTES + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= MAX_IMAGE_BYTES).then_some(bytes)
}

/// The largest image file read.
pub const MAX_IMAGE_BYTES: u64 = 32 * 1024 * 1024;

/// The first `count` bytes of an image (`image_head`: fewer when they are enough) and its whole length: enough to read its header
/// without reading the file (a data: URL is its bytes already: all of them). None for a file that is not there or past `MAX_IMAGE_BYTES`.
pub fn read_image_head(address: &str, count: usize) -> Option<(Vec<u8>, u64)> {
    if is_data_url(address) {
        let bytes = read_image(address)?;
        let length = bytes.len() as u64;
        return Some((bytes, length));
    }
    // (Asked three times of each picture a page shows, by its script, its boxes and its drawing: opening its file took a seventh of
    // the page's thread while a page showed one after the other.)
    static READ: Mutex<VecDeque<(String, (u64, std::time::SystemTime), Vec<u8>)>> = Mutex::new(VecDeque::new());
    const KEPT: usize = 64;
    let (length, modified) = crate::held::stamp(address)?;
    if length > MAX_IMAGE_BYTES {
        return None;
    }
    let of_now = modified.map(|m| (length, m));
    if let Some((_, _, head)) = READ.lock().unwrap_or_else(|e| e.into_inner()).iter().rev().find(|(a, s, _)| Some(*s) == of_now && a == address) {
        return Some((head[..head.len().min(count)].to_vec(), length));
    }
    let mut file = crate::held::open(address).ok()?;
    let length = file.length().ok()?;
    if length > MAX_IMAGE_BYTES {
        return None;
    }
    let head = image_head(&mut file, count).ok()?;
    // (Those that are enough for anyone, 4 KB each at most.)
    if let Some(stamp) = of_now.filter(|s| s.0 == length)
        && count >= FIRST
        && (head.len() == FIRST && says_its_frame(&head) || head.len() < FIRST && head.len() as u64 == length)
    {
        let mut read = READ.lock().unwrap_or_else(|e| e.into_inner());
        read.retain(|(a, _, _)| a != address);
        if read.len() >= KEPT {
            read.pop_front();
        }
        read.push_back((address.to_owned(), stamp, head.clone()));
    }
    Some((head, length))
}

/// The first `count` bytes of an image's file, or the first 4 KB alone when they say what those would of its size and of how it is
/// turned: a JPEG's do, whose Exif is before its frame header, and its frame header before its tables' end. (Most of a page's
/// photographs; each was read by 64 KB, three times, on the thread that runs the page.)
pub fn image_head(file: &mut impl std::io::Read, count: usize) -> std::io::Result<Vec<u8>> {
    use std::io::Read;
    let mut head = Vec::with_capacity(FIRST);
    file.by_ref().take(count.min(FIRST) as u64).read_to_end(&mut head)?;
    if head.len() == FIRST && count > FIRST && !says_its_frame(&head) {
        file.take((count - FIRST) as u64).read_to_end(&mut head)?;
    }
    Ok(head)
}

const FIRST: usize = 4096;

/// Whether these first bytes of a file are a JPEG's with its frame header whole among them.
fn says_its_frame(d: &[u8]) -> bool {
    if !d.starts_with(&[0xFF, 0xD8]) {
        return false;
    }
    let mut i = 2;
    while let Some(&[0xFF, marker, high, low]) = d.get(i..i + 4) {
        if marker == 0xFF {
            i += 1;
            continue;
        }
        let end = i + 2 + usize::from(u16::from_be_bytes([high, low]));
        if (0xC0..=0xCF).contains(&marker) && !matches!(marker, 0xC4 | 0xC8 | 0xCC) {
            return end <= d.len();
        }
        i = end;
    }
    false
}

/// `count` bytes of an image from `at` (fewer at its end), `MAX_IMAGE_BYTES` at most: a part of it `read_image_head` did
/// not give.
pub fn read_image_part(address: &str, at: u64, count: usize) -> Option<Vec<u8>> {
    let count = count.min(MAX_IMAGE_BYTES as usize);
    if is_data_url(address) {
        let bytes = read_image(address)?;
        let from = usize::try_from(at).ok().filter(|&f| f <= bytes.len())?;
        return Some(bytes[from..bytes.len().min(from.saturating_add(count))].to_vec());
    }
    use std::io::{Read, Seek, SeekFrom};
    let mut file = crate::held::open(address).ok()?;
    if file.length().ok()? > MAX_IMAGE_BYTES {
        return None;
    }
    file.seek(SeekFrom::Start(at)).ok()?;
    let mut part = Vec::new();
    file.take(count as u64).read_to_end(&mut part).ok()?;
    Some(part)
}

/// An image's natural size: a PNG's, GIF's, JPEG's, WebP's, AVIF's or SVG's.
///
/// Read from the file's first bytes, the whole of it only when they do not tell (a JPEG with a long profile before its
/// frame, an SVG with a long comment before its root): a page asks each of its pictures' sizes, some of megabytes. A
/// file's is kept while the file is the same (its length and its date): a page changed by its scripts asks its pictures'
/// again each time, and opening the files took a tenth of what lemonde.fr's changes did.
pub fn image_size(address: &str) -> Option<(f64, f64)> {
    type Stamp = (u64, std::time::SystemTime);
    // (A `data:` picture's by its text's length and hash: read again for each box it is in, a sprite in a style sheet took
    // most of what its thousand boxes did.)
    if is_data_url(address) {
        type Known = BTreeMap<(usize, u64), Option<(f64, f64)>>;
        static KNOWN: Mutex<Known> = Mutex::new(BTreeMap::new());
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hasher = DefaultHasher::new();
        address.hash(&mut hasher);
        let key = (address.len(), hasher.finish());
        if let Some(size) = KNOWN.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
            return *size;
        }
        let size = image_size_read(address);
        let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
        if known.len() >= 4096 {
            known.clear();
        }
        known.insert(key, size);
        return size;
    }
    static SIZES: Mutex<BTreeMap<String, (Stamp, Option<(f64, f64)>)>> = Mutex::new(BTreeMap::new());
    let (length, modified) = crate::held::stamp(address)?;
    let Some(modified) = modified else { return image_size_read(address) };
    let stamp = (length, modified);
    if let Some((_, size)) = SIZES.lock().unwrap_or_else(|e| e.into_inner()).get(address).filter(|(was, _)| *was == stamp) {
        return *size;
    }
    let size = image_size_read(address);
    let mut sizes = SIZES.lock().unwrap_or_else(|e| e.into_inner());
    if sizes.len() >= 4096 {
        sizes.clear();
    }
    sizes.insert(address.to_string(), (stamp, size));
    size
}

fn image_size_read(address: &str) -> Option<(f64, f64)> {
    const HEAD: usize = 32 * 1024;
    let (head, length) = read_image_head(address, HEAD)?;
    let size = image_size_of(&head);
    if size.is_some() || length <= head.len() as u64 {
        return size;
    }
    image_size_of(&read_image(address)?)
}

/// The natural size a picture's bytes tell, whole or their beginning.
fn image_size_of(data: &[u8]) -> Option<(f64, f64)> {
    // (Its first byte but the blanks: a photograph's 32 KB were read as text, twice, to find that they are no markup.)
    if !begins_with_markup(data) {
        return raster_size(data).map(|(w, h)| if (5..=8).contains(&crate::exif::orientation(data)) { (h, w) } else { (w, h) });
    }
    let head_bytes = &data[..data.len().min(512)];
    let head = String::from_utf8_lossy(head_bytes);
    let head = head.trim_start_matches(['\u{FEFF}', ' ', '\t', '\r', '\n']).to_string();
    let lower = head.lower_invariant();
    let svg = lower.starts_with("<svg") || (lower.starts_with("<?xml") && lower.contains("<svg"));
    if svg || is_svg(data) {
        return svg_size(&String::from_utf8_lossy(data));
    }
    raster_size(data).map(|(w, h)| if (5..=8).contains(&crate::exif::orientation(data)) { (h, w) } else { (w, h) })
}

/// Whether some bytes begin with `<`, blanks and a byte order mark apart.
fn begins_with_markup(data: &[u8]) -> bool {
    let data = data.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(data);
    data.iter().find(|b| !matches!(b, b' ' | b'\t' | b'\r' | b'\n')) == Some(&b'<')
}

/// Whether an image's bytes (its beginning) are an SVG's: markup whose first element is an svg.
fn is_svg(data: &[u8]) -> bool {
    if !begins_with_markup(data) {
        return false;
    }
    let text = String::from_utf8_lossy(&data[..data.len().min(32 * 1024)]);
    let mut rest = text.trim_start_matches(['\u{FEFF}', ' ', '\t', '\r', '\n']);
    loop {
        // A comment, the XML declaration, a processing instruction, a document type (its internal subset with it).
        let end = if rest.starts_with("<!--") {
            rest.find("-->").map(|e| e + 3)
        } else if rest.starts_with("<?") {
            rest.find("?>").map(|e| e + 2)
        } else if rest.starts_with("<!") {
            let close = rest.find('>');
            match rest.find('[') {
                Some(open) if close.is_some_and(|c| open < c) => rest.find("]>").map(|e| e + 2),
                _ => close.map(|c| c + 1),
            }
        } else {
            let name = rest.strip_prefix('<').unwrap_or("").split(|c: char| c.is_whitespace() || c == '>' || c == '/').next().unwrap_or("");
            return name.eq_ignore_ascii_case("svg") || name.ends_with(":svg");
        };
        let Some(end) = end else { return false };
        rest = rest[end..].trim_start();
    }
}

/// What an image is whose natural size is not known (`image_size`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unsized {
    /// Not there, empty, or not an image: a browser shows it broken.
    Broken,
    /// An SVG that gives no size (CSS Images 3 §5.1): it takes the default object size.
    Svg,
    /// An image whose header is not read here, or one that is not a file of this machine.
    Unread,
}

/// What the image at an address is when `image_size` does not tell its size.
pub fn unsized_image(address: &str) -> Unsized {
    let data = is_data_url(address);
    // (A drive's letter is no scheme.)
    if !data && address.find(':').is_some_and(|c| c > 1) && has_scheme(address) {
        return Unsized::Unread;
    }
    let Some((head, _)) = read_image_head(address, 32 * 1024) else { return Unsized::Broken };
    if is_svg(&head) {
        return Unsized::Svg;
    }
    let known = head.starts_with(b"\x89PNG")
        || head.starts_with(b"GIF8")
        || head.starts_with(&[0xFF, 0xD8])
        || head.starts_with(b"RIFF")
        || head.starts_with(b"BM")
        || head.starts_with(&[0, 0, 1, 0])
        || head.starts_with(&[0, 0, 2, 0])
        || crate::avif::named(&head);
    if known { Unsized::Unread } else { Unsized::Broken }
}

/// The EXIF orientation of the image at an address (`exif::orientation`); of 5 to 8, `image_size` swapped its sides.
pub fn image_orientation(address: &str) -> u8 {
    read_image_head(address, 32 * 1024).map_or(1, |(head, _)| crate::exif::orientation(&head))
}

/// The end of the address of a picture drawn as its file has it, its orientation left out (`image-orientation: none`).
pub const AS_IN_FILE: &str = "|unturned";

fn be32(d: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]])
}
fn be16(d: &[u8], at: usize) -> u32 {
    u16::from_be_bytes([d[at], d[at + 1]]) as u32
}
fn le16(d: &[u8], at: usize) -> u32 {
    u16::from_le_bytes([d[at], d[at + 1]]) as u32
}
fn le32(d: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]])
}

/// A JPEG's size, from its first start-of-frame segment.
fn jpeg_size(d: &[u8]) -> Option<(f64, f64)> {
    let mut i = 2;
    while i + 9 < d.len() {
        if d[i] != 0xFF {
            i += 1;
            continue;
        }
        let marker = d[i + 1];
        if marker == 0xD8 || marker == 0x01 || (0xD0..=0xD7).contains(&marker) || marker == 0xFF {
            i += if marker == 0xFF { 1 } else { 2 };
            continue;
        }
        let length = be16(d, i + 2) as usize;
        if (0xC0..=0xCF).contains(&marker) && !matches!(marker, 0xC4 | 0xC8 | 0xCC) {
            return Some((be16(d, i + 7) as f64, be16(d, i + 5) as f64));
        }
        i += 2 + length;
    }
    None
}

fn raster_size(d: &[u8]) -> Option<(f64, f64)> {
    if d.len() >= 24 && d[0] == 0x89 && &d[1..4] == b"PNG" {
        return Some((be32(d, 16) as f64, be32(d, 20) as f64));
    }
    if d.len() >= 10 && &d[0..3] == b"GIF" {
        return Some((le16(d, 6) as f64, le16(d, 8) as f64));
    }
    if d.len() >= 4 && d[0] == 0xFF && d[1] == 0xD8 {
        return jpeg_size(d);
    }
    if d.len() >= 30 && &d[0..4] == b"RIFF" && d[8] == b'W' && d[9] == b'E' {
        return match &d[12..16] {
            b"VP8 " => Some(((le16(d, 26) & 0x3FFF) as f64, (le16(d, 28) & 0x3FFF) as f64)),
            b"VP8L" => Some((((le32(d, 21) & 0x3FFF) + 1) as f64, (((le32(d, 21) >> 14) & 0x3FFF) + 1) as f64)),
            b"VP8X" => Some((
                ((d[24] as u32 | (d[25] as u32) << 8 | (d[26] as u32) << 16) + 1) as f64,
                ((d[27] as u32 | (d[28] as u32) << 8 | (d[29] as u32) << 16) + 1) as f64,
            )),
            _ => None,
        };
    }
    if d.len() >= 26 && &d[0..2] == b"BM" {
        // (Windows' header: a negative height is an image from its top down. OS/2's: two 16-bit numbers.)
        return Some(if le32(d, 14) == 12 {
            (le16(d, 18) as f64, le16(d, 20) as f64)
        } else {
            (le32(d, 18) as i32 as f64, (le32(d, 22) as i32).unsigned_abs() as f64)
        })
        .filter(|&(w, h)| w > 0.0 && h > 0.0);
    }
    if d.len() >= 22 && (d.starts_with(&[0, 0, 1, 0]) || d.starts_with(&[0, 0, 2, 0])) {
        // An icon: its largest picture (0 is 256).
        let count = le16(d, 4) as usize;
        let side = |v: u8| if v == 0 { 256.0 } else { f64::from(v) };
        return (0..count)
            .map_while(|i| d.get(6 + 16 * i..8 + 16 * i))
            .map(|e| (side(e[0]), side(e[1])))
            .max_by(|a, b| (a.0 * a.1).total_cmp(&(b.0 * b.1)));
    }
    if crate::avif::named(d) {
        return crate::avif::size(d).filter(|&(w, h)| w > 0 && h > 0).map(|(w, h)| (f64::from(w), f64::from(h)));
    }
    None
}

/// An attribute of the svg root: `\s{name}\s*=\s*["']…["']`, its value.
fn svg_attribute<'a>(attributes: &'a str, name: &str) -> Option<&'a str> {
    let b = attributes.as_bytes();
    let mut from = 0;
    while let Some(p) = attributes[from..].find(name) {
        let at = from + p;
        from = at + 1;
        if at == 0 || !(b[at - 1] as char).is_whitespace() {
            continue;
        }
        let mut j = at + name.len();
        while j < b.len() && (b[j] as char).is_whitespace() {
            j += 1;
        }
        if b.get(j) != Some(&b'=') {
            continue;
        }
        j += 1;
        while j < b.len() && (b[j] as char).is_whitespace() {
            j += 1;
        }
        if !matches!(b.get(j), Some(b'"') | Some(b'\'')) {
            continue;
        }
        let start = j + 1;
        let end = attributes[start..].find(['"', '\'']).map(|e| start + e)?;
        return Some(&attributes[start..end]);
    }
    None
}

/// The attributes of an SVG's first `<svg>` tag, `<svg\b([^>]*)>` ignoring case.
fn svg_root_attributes(svg: &str) -> Option<&str> {
    let lower = svg.to_ascii_lowercase();
    let mut from = 0;
    loop {
        let p = lower[from..].find("<svg")? + from;
        let after = p + 4;
        let boundary = svg[after..].chars().next().is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
        if boundary {
            let end = svg[after..].find('>')? + after;
            return Some(&svg[after..end]);
        }
        from = p + 1;
    }
}

/// A viewBox's width over its height; None unless it has four numbers and an area.
fn view_box_ratio(view_box: &str) -> Option<f64> {
    let v: Vec<f64> = view_box.split([' ', ',']).filter(|p| !p.is_empty()).map(|p| crate::number::parse_double(p).unwrap_or(0.0)).collect();
    (v.len() == 4 && v[2] > 0.0 && v[3] > 0.0).then(|| v[2] / v[3])
}

/// The natural sides and the natural ratio an SVG gives, each where it does.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SvgSides {
    pub width: Option<f64>,
    pub height: Option<f64>,
    /// Its sides', or its view box's.
    pub ratio: Option<f64>,
    /// `preserveAspectRatio="none"`: a picture of it that does not say both its sides has the default object size and no
    /// ratio (Chromium 152, WPT CSS2 `replaced-elements-all-auto`); an object that shows it keeps what it says.
    pub stretched: bool,
}

/// The natural sides of the SVG at an address (an object's or an embed's document); None for another kind of file.
pub fn svg_sides(address: &str) -> Option<SvgSides> {
    let (head, length) = read_image_head(address, 32 * 1024)?;
    if !is_svg(&head) {
        return None;
    }
    let data = if length > head.len() as u64 && svg_root_attributes(&String::from_utf8_lossy(&head)).is_none() { read_image(address)? } else { head };
    sides_of(&String::from_utf8_lossy(&data))
}

/// What an SVG's root says of its size: its width and height when they are lengths (a percentage is none), and its view
/// box's ratio (Blink's SVGSVGElement, `IntrinsicSizingInfo`).
fn sides_of(svg: &str) -> Option<SvgSides> {
    // <svg\b([^>]*)>, ignoring case.
    let attributes = svg_root_attributes(svg)?;
    let length = |name: &str| -> Option<f64> {
        let v = svg_attribute(attributes, name)?.trim();
        let end = v.bytes().take_while(|&c| c.is_ascii_digit() || c == b'.').count();
        if end == 0 {
            return None;
        }
        // (Its fonts are its own document's: em and rem are the initial 16 px.)
        let unit = match v[end..].trim().to_ascii_lowercase().as_str() {
            "" | "px" => 1.0,
            "pt" => 96.0 / 72.0,
            "pc" | "em" | "rem" => 16.0,
            "in" => 96.0,
            "cm" => 96.0 / 2.54,
            "mm" => 96.0 / 25.4,
            "q" => 96.0 / 101.6,
            _ => return None,
        };
        crate::number::parse_double(&v[..end]).map(|n| n * unit)
    };
    let stretched = svg_attribute(attributes, "preserveAspectRatio").is_some_and(|p| p.trim().starts_with("none"));
    let (width, height) = (length("width"), length("height"));
    let ratio = match (width, height) {
        (Some(w), Some(h)) if w > 0.0 && h > 0.0 => Some(w / h),
        _ => svg_attribute(attributes, "viewBox").and_then(view_box_ratio),
    };
    Some(SvgSides { width, height, ratio, stretched })
}

/// An SVG image's natural size; None for one that gives neither both its sides nor a ratio (`Unsized::Svg`).
fn svg_size(svg: &str) -> Option<(f64, f64)> {
    let SvgSides { width, height, ratio, stretched } = sides_of(svg)?;
    if let (Some(w), Some(h)) = (width, height) {
        return Some((w, h));
    }
    let r = ratio.filter(|_| !stretched)?;
    if let Some(w) = width {
        return Some((w, w / r));
    }
    if let Some(h) = height {
        return Some((h * r, h));
    }
    Some(if r >= 2.0 { (300.0, 300.0 / r) } else { (150.0 * r, 150.0) })
}

/// The platform's fonts: each face (lower case, as Windows' registry names it) and its file.
pub fn platform_faces() -> &'static HashMap<String, String> {
    static FACES: OnceLock<HashMap<String, String>> = OnceLock::new();
    FACES.get_or_init(read_faces)
}

/// The sites' own faces (@font-face with a local TrueType or OpenType file), by name as the platform's are: they come
/// before the platform's (a site's "codicon" is its own).
fn site_face_table() -> &'static Mutex<ByPage<FaceFile>> {
    static SITE_FACES: OnceLock<Mutex<ByPage<FaceFile>>> = OnceLock::new();
    SITE_FACES.get_or_init(Mutex::default)
}

/// A site's face's file, found the first time a text needs it: a page names its fonts for every weight, slant and
/// script it may ever have, and a browser reads those its texts are set in. Before, all of them were fetched and
/// decoded before the page was laid out: Discord's sign-in page waited for its 48 fonts, four of which it draws with.
pub struct FaceFile {
    found: OnceLock<Option<String>>,
    find: Box<dyn Fn() -> Option<String> + Send + Sync>,
    /// The face is there only if its file is: a weight its font may not have.
    maybe: bool,
}

impl FaceFile {
    /// The file: None for a font no source gives, or whose is to come (asked again then: `font_there`). (Not under the
    /// table's lock: the web's may be waited for.)
    fn get(&self) -> Option<&String> {
        if let Some(found) = self.found.get() {
            return found.as_ref();
        }
        let (file, late, _) = with_lateness(|| (self.find)());
        if file.is_none() && late {
            return None;
        }
        self.found.get_or_init(|| file).as_ref()
    }
}

/// Registers a site's face (its file's full path).
pub fn register_site_face(face: &str, file: &str) {
    let known = FaceFile { found: OnceLock::from(Some(file.to_string())), find: Box::new(|| None), maybe: false };
    site_face_table().lock().unwrap().insert(face, std::sync::Arc::new(known));
}

/// Registers a site's face whose file `find` finds, asked the first time the face is drawn or measured. `maybe`: when
/// it finds none, the page has no such face (`face_is_there`).
pub fn register_site_face_later(face: &str, maybe: bool, find: impl Fn() -> Option<String> + Send + Sync + 'static) {
    let later = FaceFile { found: OnceLock::new(), find: Box::new(find), maybe };
    site_face_table().lock().unwrap().insert(face, std::sync::Arc::new(later));
}

/// What a site's face is registered as.
fn site_face_entry(face: &str) -> Option<std::sync::Arc<FaceFile>> {
    site_face_table().lock().unwrap().get(face)
}

/// Whether a face the host is told of is one: not a weight a site's font turns out not to have.
pub fn face_is_there(face: &str) -> bool {
    site_face_entry(face).is_none_or(|f| !f.maybe || f.get().is_some()) || platform_faces().contains_key(face)
}

/// Whether a face the host is told of can be drawn: not a site's whose font no source gives, nor the platform's of its
/// name. (Its file is then found: asked of a face a text is about to be set in.)
pub fn face_reads(face: &str) -> bool {
    site_face_entry(face).is_none_or(|f| f.get().is_some()) || platform_faces().contains_key(face)
}

thread_local! {
    /// The page this thread's calls are for, of the several one process may hold (`set_page`); 0 for its first.
    static PAGE: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// This thread's calls are for page `id` from now on (lilyframe-host's `electron::with_page`); the page they were for.
pub fn set_page(id: u64) -> u64 {
    PAGE.with(|p| p.replace(id))
}

/// Whether each page has its own fonts (`own_page_faces`).
static OWN_FACES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Each page has its own fonts by their names; off, the last registered by any (lilyframe-host's `switches`, to compare).
pub fn own_page_faces(on: bool) {
    OWN_FACES.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// What the pages of one process register by a font's name, each its own: two of them give one name to two fonts (a font's
/// file is in its page's folder, which goes with the page). `last`: by whichever page registered it last, for a thread that
/// works for no page it knows.
struct ByPage<T> {
    last: HashMap<String, std::sync::Arc<T>>,
    pages: HashMap<u64, HashMap<String, std::sync::Arc<T>>>,
}

impl<T> Default for ByPage<T> {
    fn default() -> Self {
        ByPage { last: HashMap::new(), pages: HashMap::new() }
    }
}

impl<T> ByPage<T> {
    fn insert(&mut self, name: &str, of: std::sync::Arc<T>) {
        self.pages.entry(PAGE.with(std::cell::Cell::get)).or_default().insert(name.to_string(), of.clone());
        self.last.insert(name.to_string(), of);
    }

    /// The page's own, else the last registered.
    fn get(&self, name: &str) -> Option<std::sync::Arc<T>> {
        let page = OWN_FACES.load(std::sync::atomic::Ordering::Relaxed).then(|| PAGE.with(std::cell::Cell::get));
        let own = page.and_then(|page| self.pages.get(&page)).and_then(|own| own.get(name));
        own.or_else(|| self.last.get(name)).cloned()
    }

    fn remove(&mut self, name: &str) {
        let own = self.pages.get_mut(&PAGE.with(std::cell::Cell::get)).and_then(|own| own.remove(name));
        self.unlast(name, own);
    }

    /// `gone` is no page's any more: the last registered under its name is another page's, if it was that one.
    fn unlast(&mut self, name: &str, gone: Option<std::sync::Arc<T>>) {
        if gone.is_none_or(|gone| self.last.get(name).is_some_and(|last| std::sync::Arc::ptr_eq(last, &gone))) {
            match self.pages.values().find_map(|own| own.get(name)).cloned() {
                Some(other) => _ = self.last.insert(name.to_string(), other),
                None => _ = self.last.remove(name),
            }
        }
    }

    fn forget(&mut self, page: u64) {
        for (name, gone) in self.pages.remove(&page).unwrap_or_default() {
            self.unlast(&name, Some(gone));
        }
    }

    fn clear(&mut self) {
        self.last.clear();
        self.pages.clear();
    }
}

/// Page `id` is gone, or about to be another: its fonts' names are its no more. (Another page's text set in one of them
/// looked for the file in the folder that went with it, and was set in Times.)
pub fn forget_page_faces(id: u64) {
    site_face_table().lock().unwrap_or_else(|e| e.into_inner()).forget(id);
    face_segment_table().lock().unwrap_or_else(|e| e.into_inner()).forget(id);
}

/// Forgets the sites' faces: a process that compiles unrelated pages one after another (the WPT bench) starts each
/// without the `@font-face` fonts of those before it.
pub fn forget_site_faces() {
    site_face_table().lock().unwrap_or_else(|e| e.into_inner()).clear();
    face_segment_table().lock().unwrap_or_else(|e| e.into_inner()).clear();
    site_family_table().lock().unwrap_or_else(|e| e.into_inner()).clear();
    crate::var_instance::forget_faces();
}

/// The family of a site's face named for its weight (a variable font's instance, "inter semibold"), which the name
/// alone does not tell.
fn site_family_table() -> &'static Mutex<HashMap<String, String>> {
    static FAMILIES: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();
    FAMILIES.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Registers the family of a site's face named for its weight.
pub fn register_site_family(face: &str, family: &str) {
    site_family_table().lock().unwrap().insert(face.to_string(), family.to_string());
}

/// The family of a site's face named for its weight; None for another face.
pub fn site_family(face: &str) -> Option<String> {
    site_family_table().lock().unwrap().get(face).cloned()
}

/// What sets a unicode-range subset's face name apart from its face's (`subset_face`).
const SUBSET_MARK: &str = " ~subset ";

/// The name of a face's `index`th @font-face rule when the face has several (unicode-range subsets): a face of its own,
/// registered with its file, which no family names (`is_subset_face`).
pub fn subset_face(face: &str, index: usize) -> String {
    format!("{face}{SUBSET_MARK}{index}")
}

/// Whether a face is a unicode-range subset of another (`subset_face`): not a family a page can name.
pub fn is_subset_face(face: &str) -> bool {
    face.contains(SUBSET_MARK)
}

/// The sites' faces made of several @font-face rules, each with the faces of its rules and their unicode-ranges in the
/// order a character's face is looked for (`face_segments`).
fn face_segment_table() -> &'static Mutex<ByPage<Vec<FaceSegment>>> {
    static SEGMENTS: OnceLock<Mutex<ByPage<Vec<FaceSegment>>>> = OnceLock::new();
    SEGMENTS.get_or_init(Mutex::default)
}

/// One @font-face rule of a face of several: its face's name, its unicode-range (empty: every character), and its font,
/// read the first time a character of its range is looked for (a subset no text uses is never read, as in Chromium).
pub struct FaceSegment {
    pub face: String,
    pub ranges: Vec<(u32, u32)>,
    font: OnceLock<Option<std::sync::Arc<TrueType>>>,
}

impl FaceSegment {
    /// The segment's font, read once.
    pub fn font(&self) -> Option<&std::sync::Arc<TrueType>> {
        if let Some(font) = self.font.get() {
            return font.as_ref();
        }
        // (One to come is looked for again.)
        let (font, late, _) = with_lateness(|| site_face_font(&self.face));
        if font.is_none() && late {
            return None;
        }
        self.font.get_or_init(|| font).as_ref()
    }
}

/// Registers a face's segments (`compiler::register_segmented_face`), their faces registered already; none: a face of
/// one rule for every character.
pub fn register_face_segments(face: &str, segments: Vec<(String, Vec<(u32, u32)>)>) {
    let segments: Vec<FaceSegment> =
        segments.into_iter().map(|(name, ranges)| FaceSegment { face: name, ranges, font: OnceLock::new() }).collect();
    let mut table = face_segment_table().lock().unwrap();
    if segments.is_empty() {
        table.remove(face);
    } else {
        table.insert(face, std::sync::Arc::new(segments));
    }
}

/// A site face's segments in the order a character's face is looked for, the face's own among them; None for a face
/// of one rule (or not a site's).
pub fn face_segments(face: &str) -> Option<std::sync::Arc<Vec<FaceSegment>>> {
    face_segment_table().lock().unwrap().get(face)
}

/// Whether a site's face (an @font-face font) has a glyph for a character in its file; None for a face that is not a
/// site's, or whose file does not read.
pub fn site_face_has(face: &str, c: u32) -> Option<bool> {
    Some(site_face_font(face)?.has(c))
}

/// A site's face's font, read once (`site_face_has` for many characters).
pub fn site_face_font(face: &str) -> Option<std::sync::Arc<TrueType>> {
    loaded_font(&site_face_file(face)?)
}

/// The sites' faces registered so far, by name: their files may not be found yet (`FaceFile`).
pub fn site_faces() -> Vec<String> {
    site_face_table().lock().unwrap().last.keys().cloned().collect()
}

/// Whether a site has faces of its own.
pub fn has_site_faces() -> bool {
    !site_face_table().lock().unwrap().last.is_empty()
}

/// The file of a site's own face.
pub fn site_face_file(face: &str) -> Option<String> {
    site_face_entry(face)?.get().cloned()
}

/// The file of a face: a site's own, else the platform's.
pub fn face_file(face: &str) -> Option<String> {
    if face == crate::fallback::EMOJI_FACE && let Some(file) = crate::fallback::emoji_file() {
        return Some(file.to_owned());
    }
    site_face_file(face).or_else(|| platform_faces().get(face).cloned())
}

/// The families of the platform's faces (" bold", " italic" taken off). Those another family stands in for
/// (`add_stand_ins`) are not among them for a page of the web: its author wrote the next name of the list for a machine
/// without them (python.org's code is in Courier New on a Mac, after Consolas), and a browser takes it.
pub fn platform_families() -> HashSet<String> {
    let faces = platform_faces();
    let mut families: HashSet<String> = faces.keys().map(|f| f.replace(" bold italic", "").replace(" bold", "").replace(" italic", "")).collect();
    if !stand_ins_wanted() {
        for (family, stand_ins) in [("segoe ui", &["system-ui", "arial"]), ("consolas", &["menlo", "courier new"])] {
            if faces.get(family).is_some_and(|file| stand_ins.iter().any(|s| faces.get(*s) == Some(file))) {
                families.remove(family);
            }
        }
    }
    families
}

/// Whether this process's page is one of the web (`web_page`).
static WEB_PAGE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// This process's page comes from the web: it is given the machine's own fonts alone (`platform_families`).
pub fn web_page() {
    WEB_PAGE.store(true, std::sync::atomic::Ordering::Release);
}

/// Whether it does (`web_page`).
pub fn is_web_page() -> bool {
    WEB_PAGE.load(std::sync::atomic::Ordering::Acquire)
}

/// Whether Windows' faces that macOS lacks are stood in for: not for a page of the web, nor with
/// `LILYFRAME_STAND_IN_FONTS=0` (a copy of one, packaged as an application).
fn stand_ins_wanted() -> bool {
    static OFF: OnceLock<bool> = OnceLock::new();
    !is_web_page()
        && !*OFF.get_or_init(|| std::env::var("LILYFRAME_STAND_IN_FONTS").is_ok_and(|v| v == "0"))
}

pub(crate) fn loaded_font(path: &str) -> Option<std::sync::Arc<TrueType>> {
    static FONTS: OnceLock<Mutex<HashMap<String, Option<std::sync::Arc<TrueType>>>>> = OnceLock::new();
    let fonts = FONTS.get_or_init(|| Mutex::new(HashMap::new()));
    // (Poisoned by a font whose reading panicked: the fonts read before it are whole.)
    let mut map = fonts.lock().unwrap_or_else(|e| e.into_inner());
    map.entry(path.to_string()).or_insert_with(|| TrueType::load(path).map(std::sync::Arc::new)).clone()
}

/// A face's font, with the line metrics of the font it stands in for (`fallback::stand_in_lines`).
pub(crate) fn face_font(face: &str) -> Option<std::sync::Arc<TrueType>> {
    let file = face_file(face)?;
    let Some((ascent, descent, gap, em)) = crate::fallback::stand_in_lines(face) else { return loaded_font(&file) };
    static STAND_INS: OnceLock<Mutex<HashMap<String, Option<std::sync::Arc<TrueType>>>>> = OnceLock::new();
    let mut fonts = STAND_INS.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    fonts.entry(file).or_insert_with_key(|file| TrueType::load(file).map(|f| std::sync::Arc::new(f.with_lines(ascent, descent, gap, em)))).clone()
}

/// The width of `0` and the normal line height of a face at a size.
pub fn font_metrics(face: &str, size: f64) -> Option<(f64, f64)> {
    let font = face_font(face)?;
    let (ascent, descent, gap) = font.line_metrics(size);
    Some((font.advance('0' as u32, size).unwrap_or(size / 2.0), ascent + descent + gap))
}

/// The ascent and the descent (positive) of a face at a size, as its lines have them.
pub fn content_area(face: &str, size: f64) -> Option<(f64, f64)> {
    let (ascent, descent, _) = face_font(face)?.line_metrics(size);
    Some((ascent, descent))
}

/// The box of the outlines of a text in a face at a size, from its start on its baseline: left, bottom, right, top (None:
/// not known).
pub fn ink(face: &str, text: &str, size: f64) -> Option<[f64; 4]> {
    face_font(face)?.ink(&face_file(face)?, text, size)
}

/// The x-height of a face, in ems: None for a face the host does not have or whose file does not say it.
pub fn x_height(face: &str) -> Option<f64> {
    let font = face_font(face)?;
    (font.x_height > 0).then(|| f64::from(font.x_height) / font.em)
}

/// The height of a face's capitals, in ems: its ascent where its file does not say it (CSS Values 4 §6.1.1). None for a
/// face the host does not have.
pub fn cap_height(face: &str) -> Option<f64> {
    let font = face_font(face)?;
    let em = font.em;
    Some(if font.cap_height > 0 { f64::from(font.cap_height) / em } else { font.line_metrics(em).0 / em })
}

/// How thick a face says an underline is, in ems (`text-decoration-thickness: from-font`); None where it says nothing.
pub fn underline_thickness(face: &str) -> Option<f64> {
    let font = face_font(face)?;
    (font.underline > 0).then(|| f64::from(font.underline) / font.em)
}

/// The advance of 水 (U+6C34) in a face, in ems (the `ic` unit, CSS Values 4 §6.1.1); None for a face without the
/// glyph, whose `ic` is an em.
pub fn water_advance(face: &str) -> Option<f64> {
    let font = face_font(face)?;
    let em = font.em;
    font.has('水' as u32).then(|| font.advance('水' as u32, em)).flatten().map(|advance| advance / em)
}

/// A face's ascent and descent at a size, and how much of its em is above the baseline.
pub fn em_box(face: &str, size: f64) -> Option<(f64, f64, f64)> {
    let font = face_font(face)?;
    let (ascent, descent, _) = font.line_metrics(size);
    Some((ascent, descent, font.em_ascent(size)))
}

/// On a vertical line, how far a character of a face that stands upright takes it on at a size, and how far down its baseline
/// is there.
pub fn upright(face: &str, size: f64) -> Option<(f64, f64)> {
    Some(face_font(face)?.upright(size))
}

/// A menu caption's intrinsic block size excludes the font's external leading.
pub(crate) fn caption_height(face: &str, size: f64) -> Option<f64> {
    let font = face_font(face)?;
    let (ascent, descent, gap) = font.line_metrics(size);
    (gap > 0.0).then_some(ascent + descent)
}

/// The platform's interface language, two letters (.NET's CultureInfo.CurrentUICulture.TwoLetterISOLanguageName): on
/// Windows the user's UI language (GetUserDefaultUILanguage's primary language), elsewhere LANG's first two letters.
pub fn ui_language() -> &'static str {
    static LANGUAGE: OnceLock<&'static str> = OnceLock::new();
    LANGUAGE.get_or_init(|| {
        #[cfg(windows)]
        {
            #[link(name = "kernel32")]
            unsafe extern "system" {
                fn GetUserDefaultUILanguage() -> u16;
            }
            // SAFETY: no arguments, a language identifier back.
            let primary = unsafe { GetUserDefaultUILanguage() } & 0x3FF;
            match primary {
                0x0C => "fr",
                0x07 => "de",
                0x0A => "es",
                0x09 => "en",
                _ => "",
            }
        }
        #[cfg(not(windows))]
        {
            let lang = std::env::var("LANG").unwrap_or_default().to_ascii_lowercase();
            match lang.get(..2) {
                Some("fr") => "fr",
                Some("de") => "de",
                Some("es") => "es",
                _ => "en",
            }
        }
    })
}

/// The MATH table of a platform face (what `CompileOptions::math_font` takes): None for a face without one.
pub fn platform_math_font(face: &str) -> Option<std::sync::Arc<crate::math_font::MathFont>> {
    platform_faces().get(face).and_then(|path| crate::math_font::MathFont::load(path))
}

/// A face's ascent at a size, read from its file (what `CompileOptions::font_ascent` takes).
/// The width of the box every glyph of a face fits in at a size (its head table's xMax - xMin), unrounded.
pub fn font_box_width(face: &str, size: f64) -> Option<f64> {
    let font = face_font(face)?;
    Some(font.box_width as f64 * size / font.em)
}

pub fn font_ascent(face: &str, size: f64) -> Option<f64> {
    let font = face_font(face)?;
    Some(font.line_metrics(size).0)
}

/// A text's width in a face at a size: its characters' advances (by code point: an emoji or a Han character of plane 2
/// is one glyph) and kerning.
pub fn text_width(face: &str, size: f64, text: &str) -> Option<f64> {
    let font = face_font(face)?;
    let units: Vec<u32> = text.encode_utf16().map(u32::from).collect();
    let mut width = 0.0;
    // By code point: an emoji, a Han character of plane 2 or a mathematical italic letter is one glyph, and a glyph
    // code point (U+100000 + n, a MathML glyph variant) names its glyph.
    for c in text.chars() {
        width += font.advance(c as u32, size).or_else(|| font.box_advance(c as u32, size)).unwrap_or(0.0);
    }
    if units.len() > 1 {
        let kerning: HashMap<(u32, u32), f64> = font.kerning_pairs(&units, size).into_iter().map(|(l, r, a)| ((l, r), a)).collect();
        for i in 1..units.len() {
            width += kerning.get(&(units[i - 1], units[i])).copied().unwrap_or(0.0);
        }
    }
    Some(width)
}

/// The faces of a font collection (.ttc, .otc: 'ttcf'), each named by its full name (the name table's name 4, the Windows
/// English record, else the Macintosh one) in lower case, a closing " regular" dropped, with its index in the file (what
/// "path#index" names: msgothic.ttc holds MS Gothic, MS UI Gothic and MS PGothic). Empty for a file that is not one.
pub fn collection_faces(path: &str) -> Vec<(String, usize)> {
    sfnt_faces(path).into_iter().filter_map(|face| Some((face.name, face.index?))).collect()
}

/// Whether the machine's face `face` is a family's by itself, as its font says, though its name reads as another's in a
/// weight: "Arial Black" on a Mac is none of Arial's faces.
pub fn names_a_family(face: &str) -> bool {
    static KNOWN: OnceLock<Mutex<HashMap<String, bool>>> = OnceLock::new();
    let Some(file) = platform_faces().get(face) else { return false };
    let mut known = KNOWN.get_or_init(Default::default).lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(&is) = known.get(face) {
        return is;
    }
    let path = file.rsplit_once('#').filter(|(_, index)| index.bytes().all(|b| b.is_ascii_digit())).map_or(file.as_str(), |(path, _)| path);
    let is = sfnt_faces(path).iter().any(|read| read.family && read.name == face);
    known.insert(face.to_string(), is);
    is
}

/// A face read from a font file: its name ([`collection_faces`]), its place in a collection, what else macOS lets a page
/// call it, and whether its name is its whole family's.
struct SfntFace {
    name: String,
    index: Option<usize>,
    others: Vec<String>,
    family: bool,
}

/// The full name of the face whose table directory starts at `start` in a font file of `length` bytes (`read` gives
/// its bytes); None for another format, no name table, or one past the file.
fn sfnt_face(read: &mut dyn FnMut(u64, usize) -> Option<Vec<u8>>, start: u64, length: u64) -> Option<SfntFace> {
    let be32 = |b: &[u8], i: usize| u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let be16 = |b: &[u8], i: usize| u16::from_be_bytes([b[i], b[i + 1]]) as usize;
    let head = read(start, 12)?;
    if !matches!(be32(&head, 0), 0x0001_0000 | 0x7472_7565 | 0x4F54_544F) {
        return None;
    }
    let tables = be16(&head, 4);
    let directory = read(start + 12, tables * 16)?;
    for t in 0..tables {
        let entry = &directory[t * 16..t * 16 + 16];
        if be32(entry, 0) != 0x6E61_6D65 {
            continue;
        }
        let offset = be32(entry, 8) as u64;
        let size = be32(entry, 12).min(1 << 20) as usize;
        if size < 6 || offset + size as u64 > length {
            return None;
        }
        let table = read(offset, size)?;
        let (name, windows) = full_name(&table)?;
        let mut others = if cfg!(target_os = "macos") { local_names(&table, &name) } else { Vec::new() };
        others.extend(windows.filter(|windows| *windows != name));
        let family = families(&table).iter().any(|(language, _, family)| *language == 0x409 && *family == name);
        return Some(SfntFace { name, index: None, others, family });
    }
    None
}

/// The faces of a font file, each named as [`collection_faces`] names them: a collection's with their index in it, a
/// single TrueType or OpenType face's with None. Empty for a file that is neither.
fn sfnt_faces(path: &str) -> Vec<SfntFace> {
    use std::io::{Read, Seek, SeekFrom};
    let mut faces = Vec::new();
    let Ok(mut file) = std::fs::File::open(&*os_path(path)) else { return faces };
    let length = file.metadata().map(|m| m.len()).unwrap_or(0);
    let mut read = |at: u64, n: usize| -> Option<Vec<u8>> {
        file.seek(SeekFrom::Start(at)).ok()?;
        let mut buffer = vec![0u8; n];
        file.read_exact(&mut buffer).ok()?;
        Some(buffer)
    };
    let be32 = |b: &[u8], i: usize| u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let Some(header) = read(0, 12) else { return faces };
    // A collection's faces start where its offsets say; a single face's at the file's start.
    let starts: Vec<(u64, Option<usize>)> = if be32(&header, 0) == 0x7474_6366 {
        let count = be32(&header, 8).min(64) as usize;
        let Some(offsets) = read(12, count * 4) else { return faces };
        (0..count).map(|i| (be32(&offsets, i * 4) as u64, Some(i))).collect()
    } else {
        vec![(0, None)]
    };
    for (start, index) in starts {
        if let Some(face) = sfnt_face(&mut read, start, length) {
            faces.push(SfntFace { index, ..face });
        }
    }
    faces
}

/// A name table's full name (name 4) as a face's name: the Windows English record, else the Macintosh one; lower case,
/// a closing " regular" dropped; None when empty or hidden (a leading dot). And the Windows record's when it is not the one.
fn full_name(table: &[u8]) -> Option<(String, Option<String>)> {
    let be16 = |i: usize| u16::from_be_bytes([table[i], table[i + 1]]) as usize;
    let (count, storage) = (be16(2), be16(4));
    let mut macintosh: Option<String> = None;
    let (mut full, mut postscript): (Option<String>, Option<String>) = (None, None);
    for i in 0..count {
        let record = 6 + i * 12;
        if record + 12 > table.len() {
            break;
        }
        let (platform, encoding, language, id) = (be16(record), be16(record + 2), be16(record + 4), be16(record + 6));
        let (size, start) = (be16(record + 8), storage + be16(record + 10));
        if !matches!(id, 4 | 6) || start + size > table.len() {
            continue;
        }
        let text = &table[start..start + size];
        if platform == 3 && (encoding == 0 || encoding == 1) && language == 0x409 {
            let wide: Vec<u16> = text.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
            let of = if id == 4 { &mut full } else { &mut postscript };
            of.get_or_insert_with(|| String::from_utf16_lossy(&wide));
            continue;
        }
        if id != 4 {
            continue;
        }
        if platform == 1 && encoding == 0 && language == 0 && macintosh.is_none() {
            macintosh = Some(text.iter().map(|&b| b as char).collect());
        }
    }
    let full_key = full.as_deref().and_then(face_key);
    match macintosh.as_deref().and_then(face_key) {
        // (A full name that is the PostScript one, "HiraMinProN-W3", says no family: the Macintosh one does. The engine
        // names the font it finds for a letter by the first.)
        Some(macintosh) if full.is_none() || full == postscript => Some((macintosh, full_key)),
        _ => full_key.map(|name| (name, None)),
    }
}

/// Each language's family in a name table, in lower case, with the name it is from: its typographic one (name 16), else the
/// plain one (name 1).
fn families(table: &[u8]) -> Vec<(usize, usize, String)> {
    let be16 = |i: usize| u16::from_be_bytes([table[i], table[i + 1]]) as usize;
    let (count, storage) = (be16(2), be16(4));
    let mut families: Vec<(usize, usize, String)> = Vec::new();
    for record in (0..count).map(|i| 6 + i * 12).take_while(|record| record + 12 <= table.len()) {
        let (platform, encoding, language, id) = (be16(record), be16(record + 2), be16(record + 4), be16(record + 6));
        let (size, start) = (be16(record + 8), storage + be16(record + 10));
        if platform != 3 || encoding != 1 || !matches!(id, 1 | 16) || start + size > table.len() {
            continue;
        }
        let wide: Vec<u16> = table[start..start + size].chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
        let family = crate::compiler::lower_invariant(String::from_utf16_lossy(&wide).trim());
        match families.iter_mut().find(|f| f.0 == language) {
            Some(known) if known.1 < id => (known.1, known.2) = (id, family),
            Some(_) => {}
            None => families.push((language, id, family)),
        }
    }
    families
}

/// What else macOS lets a page call the face named `face`: its family's names in other languages ("ヒラギノ角ゴ ProN"), each
/// followed by the style the face's own name ends with.
fn local_names(table: &[u8], face: &str) -> Vec<String> {
    let families = families(table);
    let Some(own) = families.iter().find(|f| f.0 == 0x409).map(|f| f.2.clone()) else { return Vec::new() };
    let Some(style) = face.strip_prefix(&own).filter(|style| style.is_empty() || style.starts_with(' ')) else { return Vec::new() };
    let mut names: Vec<String> = families
        .into_iter()
        .filter(|(language, _, family)| *language != 0x409 && !family.is_empty() && !family.starts_with('.') && *family != own)
        .map(|(_, _, family)| format!("{family}{style}"))
        .collect();
    names.sort();
    names.dedup();
    names
}

/// A face's full name as the faces are looked up: lower case, without " regular"; None when empty or hidden (a name
/// starting with a dot, the system's own).
fn face_key(full: &str) -> Option<String> {
    let mut face = crate::compiler::lower_invariant(full.trim());
    if face.ends_with(" regular") {
        face.truncate(face.len() - " regular".len());
    }
    if face.is_empty() || face.starts_with('.') { None } else { Some(face) }
}

#[cfg(windows)]
fn read_faces() -> HashMap<String, String> {
    read_faces_checking(false)
}

/// The registry's faces; `per_file`: each file's presence asked of the file itself (what the listing replaces: the tests
/// compare the two tables).
#[cfg(windows)]
fn read_faces_checking(per_file: bool) -> HashMap<String, String> {
    use std::ffi::c_void;
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegOpenKeyExW(key: isize, sub: *const u16, options: u32, sam: u32, result: *mut isize) -> i32;
        fn RegEnumValueW(key: isize, index: u32, name: *mut u16, name_len: *mut u32, reserved: *mut u32, ty: *mut u32, data: *mut u8, data_len: *mut u32) -> i32;
        fn RegCloseKey(key: isize) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn ExpandEnvironmentStringsW(src: *const u16, dst: *mut u16, size: u32) -> u32;
    }
    let _ = std::ptr::null::<c_void>();
    let windows = std::env::var("WINDIR").or_else(|_| std::env::var("SystemRoot")).unwrap_or_else(|_| "C:\\Windows".into());
    let system = format!("{windows}\\Fonts");
    let sub: Vec<u16> = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\Fonts\0".encode_utf16().collect();
    let mut faces = HashMap::new();
    // The buffers made once (a value's name, its data, an expanded path), not zeroed again for each of the hundreds of
    // values: 96 KB a value made most of the table's 75 to 115 ms here.
    let mut name = vec![0u16; 16384];
    let mut data = vec![0u8; 65536];
    let mut dst = vec![0u16; 32768];
    // Whether a font file is there, from one listing of its folder (lower case: Windows' names ignore case) rather
    // than a query of each file: 373 of them took 32 to 40 ms here, a folder's listing a few. A folder that cannot be
    // listed asks for the file itself.
    let mut listed: HashMap<String, Option<std::collections::HashSet<String>>> = HashMap::new();
    let mut is_there = |path: &str| -> bool {
        if per_file {
            return std::path::Path::new(path).exists();
        }
        let Some(cut) = path.rfind(['\\', '/']) else { return std::path::Path::new(path).exists() };
        let (folder, file) = (crate::compiler::lower_invariant(&path[..cut]), crate::compiler::lower_invariant(&path[cut + 1..]));
        let names = listed.entry(folder).or_insert_with_key(|folder| {
            std::fs::read_dir(&*os_path(folder)).ok().map(|entries| {
                entries.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_file())).map(|e| crate::compiler::lower_invariant(&e.file_name().to_string_lossy())).collect()
            })
        });
        match names {
            Some(names) => names.contains(&file),
            None => std::path::Path::new(path).exists(),
        }
    };
    for hive in [0x80000002u32 as i32 as isize, 0x80000001u32 as i32 as isize] {
        let mut key: isize = 0;
        // SAFETY: plain Win32 registry calls on buffers this function owns.
        unsafe {
            if RegOpenKeyExW(hive, sub.as_ptr(), 0, 0x20019, &mut key) != 0 {
                continue;
            }
            let mut index = 0;
            loop {
                let mut name_len = name.len() as u32;
                let mut ty = 0u32;
                let mut data_len = data.len() as u32;
                let r = RegEnumValueW(key, index, name.as_mut_ptr(), &mut name_len, std::ptr::null_mut(), &mut ty, data.as_mut_ptr(), &mut data_len);
                if r != 0 {
                    break;
                }
                index += 1;
                if ty != 1 && ty != 2 {
                    continue;
                }
                let name = String::from_utf16_lossy(&name[..name_len as usize]);
                let wide: Vec<u16> = data[..data_len as usize].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
                let end = wide.iter().position(|&c| c == 0).unwrap_or(wide.len());
                let mut file = String::from_utf16_lossy(&wide[..end]);
                if ty == 2 {
                    let src: Vec<u16> = file.encode_utf16().chain(std::iter::once(0)).collect();
                    let n = ExpandEnvironmentStringsW(src.as_ptr(), dst.as_mut_ptr(), dst.len() as u32);
                    if n > 0 {
                        file = String::from_utf16_lossy(&dst[..(n as usize - 1).min(dst.len())]);
                    }
                }
                let extension = file.rfind('.').map(|i| file[i..].lower_invariant()).unwrap_or_default();
                let rooted = file.starts_with('\\') || (file.len() >= 2 && file.as_bytes()[1] == b':');
                let path = if rooted { file.clone() } else { format!("{system}\\{file}") };
                // A collection (msyh.ttc, msgothic.ttc, cambria.ttc: the CJK fonts Edge falls back to, Cambria Math):
                // each face as its file names it, as "path#index" (the engine's and TrueType's way of naming a face in
                // one).
                if extension == ".ttc" || extension == ".otc" {
                    for (collected, index) in collection_faces(&path) {
                        faces.entry(collected).or_insert(format!("{path}#{index}"));
                    }
                    continue;
                }
                if name.contains('&') || (extension != ".ttf" && extension != ".otf") {
                    continue;
                }
                let face = strip_font_kind(&name).trim().to_string();
                let face = crate::compiler::lower_invariant(&face);
                if is_there(&path) {
                    faces.entry(face).or_insert(path);
                }
            }
            RegCloseKey(key);
        }
    }
    faces
}

#[cfg(not(windows))]
fn read_faces() -> HashMap<String, String> {
    let home = std::env::var("HOME").ok().filter(|h| !h.is_empty());
    let mut folders: Vec<String> = Vec::new();
    if cfg!(target_os = "macos") {
        // The user's first: Font Book has the user's face win over the machine's and the system's.
        folders.extend(home.iter().map(|h| format!("{h}/Library/Fonts")));
        folders.extend(["/Library/Fonts", "/System/Library/Fonts/Supplemental", "/System/Library/Fonts"].map(String::from));
    } else if cfg!(target_os = "android") {
        // Android keeps every face in one folder (Roboto, Noto, Droid Sans), and an app may bring its own in its files.
        folders.extend(home.iter().map(|h| format!("{h}/fonts")));
        folders.push("/system/fonts".to_string());
        folders.push("/product/fonts".to_string());
    } else {
        folders.extend(home.iter().flat_map(|h| [format!("{h}/.local/share/fonts"), format!("{h}/.fonts")]));
        folders.extend(["/usr/local/share/fonts", "/usr/share/fonts"].map(String::from));
    }
    let mut faces = HashMap::new();
    for folder in folders {
        read_font_folder(&folder, &mut faces, 0);
    }
    add_stand_ins(&mut faces);
    #[cfg(target_os = "macos")]
    {
        crate::fallback::add_pingfang(&mut faces);
        crate::fallback::add_hiragino(&mut faces);
    }
    faces
}

/// The faces macOS lacks that pages ask for, each taken from a family it has (the C# `PlatformFonts.MacStandIns`, the
/// system font first): Segoe UI from San Francisco, Consolas from Menlo; San Francisco itself from Helvetica Neue on a
/// macOS without SFNS.ttf. A face the machine has keeps its own file.
#[cfg(not(windows))]
pub fn add_stand_ins(faces: &mut HashMap<String, String>) {
    #[cfg(target_os = "android")]
    add_android_stand_ins(faces);
    if cfg!(not(any(target_os = "macos", target_os = "android"))) {
        add_linux_stand_ins(faces);
    }
    for (family, stand_ins) in [
        ("system-ui", &["helvetica neue", "helvetica", "arial"][..]),
        ("-apple-system", &["system-ui"][..]),
        ("blinkmacsystemfont", &["system-ui"][..]),
        ("segoe ui", &["system-ui", "arial"][..]),
        ("consolas", &["menlo", "courier new"][..]),
    ] {
        if faces.contains_key(family) {
            continue;
        }
        let Some(stand_in) = stand_ins.iter().find(|s| faces.contains_key(**s)) else { continue };
        for style in ["", " bold", " italic", " bold italic"] {
            if let Some(file) = faces.get(&format!("{stand_in}{style}")).cloned() {
                faces.entry(format!("{family}{style}")).or_insert(file);
            }
        }
    }
}

/// The faces a Linux machine lacks that pages (and the generic families, named after Windows' fonts in
/// `fallback::generic`) ask for, as fontconfig answers them to Chromium: a font of the same widths first (Liberation's,
/// Google's, URW's), then what the distributions and a small device have. Of one family for its four styles, and none for
/// the families a browser takes the next name of the list for (Verdana, Menlo). A face the machine has keeps its own.
#[cfg(not(windows))]
pub fn add_linux_stand_ins(faces: &mut HashMap<String, String>) {
    const SANS: &[&str] = &[
        "liberation sans", "arimo", "nimbus sans", "dejavu sans", "noto sans", "open sans", "roboto", "ubuntu", "cantarell", "inter", "freesans",
    ];
    const SERIF: &[&str] = &["liberation serif", "tinos", "nimbus roman", "dejavu serif", "noto serif", "freeserif"];
    const MONO: &[&str] = &[
        "liberation mono", "cousine", "nimbus mono ps", "dejavu sans mono", "noto sans mono", "ubuntu mono", "roboto mono", "freemono",
    ];
    const SYSTEM: &[&str] = &["cantarell", "ubuntu", "noto sans", "dejavu sans"];
    // (A machine with one font has it for every page: a serif text in it rather than no page.)
    for (family, first, then) in [
        ("arial", SANS, SERIF),
        ("helvetica", SANS, SERIF),
        ("times new roman", SERIF, SANS),
        ("times", SERIF, SANS),
        ("courier new", MONO, SANS),
        ("courier", MONO, SANS),
        ("consolas", MONO, SANS),
        ("system-ui", SYSTEM, SANS),
        ("calibri", &["carlito"][..], &[][..]),
        ("cambria", &["caladea"][..], &[][..]),
        ("georgia", &["gelasio"][..], &[][..]),
    ] {
        if faces.contains_key(family) {
            continue;
        }
        let Some(stand_in) = first.iter().chain(then).find(|s| faces.contains_key(**s)) else { continue };
        for style in ["", " bold", " italic", " bold italic"] {
            if let Some(file) = faces.get(&format!("{stand_in}{style}")).cloned() {
                faces.entry(format!("{family}{style}")).or_insert(file);
            }
        }
    }
}

/// The file of the font a page's texts are set in when nothing names one: the machine's Times New Roman, or what stands
/// in for it. On a machine without it (a device that holds an application and nothing else), the page's own first font
/// (@font-face), then any of the machine's: always the same one. None: no font at all.
pub fn default_font_file() -> Option<String> {
    let faces = platform_faces();
    if let Some(file) = faces.get("times new roman") {
        return Some(file.clone());
    }
    let mut own: Vec<String> = site_faces().into_iter().filter(|face| !is_subset_face(face)).collect();
    // (The plain one of a family before its bold and its italic, which are named after it.)
    own.sort();
    own.iter().find_map(|face| site_face_file(face)).or_else(|| faces.iter().min().map(|(_, file)| file.clone()))
}

/// The faces Android lacks that pages (and the generic families, named after Windows' fonts in `fallback::generic`)
/// ask for, each style taken from the first stand-in that has it, as Android's own fonts.xml aliases them: the sans
/// faces from Roboto (whose one file is variable: its default instance is the regular weight) and Droid Sans for the
/// bold Roboto has no static file for, the serif faces from Noto Serif, the monospace ones from Droid Sans Mono, Comic
/// Sans from Coming Soon, and the East Asian ones from Noto Sans CJK's collection. A face the device has keeps its own.
#[cfg(target_os = "android")]
fn add_android_stand_ins(faces: &mut HashMap<String, String>) {
    const SANS: &[&str] = &["roboto", "roboto static", "droid sans", "source sans pro"];
    const SERIF: &[&str] = &["noto serif"];
    const MONO: &[&str] = &["droid sans mono", "cutive mono"];
    for (family, stand_ins) in [
        ("arial", SANS),
        ("helvetica", SANS),
        ("helvetica neue", SANS),
        ("segoe ui", SANS),
        ("system-ui", SANS),
        ("-apple-system", SANS),
        ("blinkmacsystemfont", SANS),
        ("verdana", SANS),
        ("tahoma", SANS),
        ("calibri", SANS),
        ("times new roman", SERIF),
        ("times", SERIF),
        ("georgia", SERIF),
        ("cambria", SERIF),
        ("cambria math", SERIF),
        ("consolas", MONO),
        ("courier new", MONO),
        ("courier", MONO),
        ("menlo", MONO),
        ("monaco", MONO),
        ("comic sans ms", &["coming soon"][..]),
        ("impact", SANS),
        ("yu gothic", &["noto sans cjk jp"][..]),
        ("ms gothic", &["noto sans cjk jp"][..]),
        ("microsoft yahei", &["noto sans cjk sc"][..]),
        ("simsun", &["noto serif cjk sc", "noto sans cjk sc"][..]),
        ("nsimsun", &["noto sans cjk sc"][..]),
        ("microsoft jhenghei", &["noto sans cjk tc"][..]),
        ("malgun gothic", &["noto sans cjk kr"][..]),
    ] {
        for style in ["", " bold", " italic", " bold italic"] {
            let key = format!("{family}{style}");
            if faces.contains_key(&key) {
                continue;
            }
            if let Some(file) = stand_ins.iter().find_map(|s| faces.get(&format!("{s}{style}"))).cloned() {
                faces.insert(key, file);
            }
        }
    }
}

/// The faces of the font files in `folder` (and, on Linux, its sub-folders: /usr/share/fonts/truetype/…), added to
/// `faces` unless a folder read before has them; see [`add_font_file`].
#[cfg(not(windows))]
pub fn read_font_folder(folder: &str, faces: &mut HashMap<String, String>, depth: u32) {
    let Ok(entries) = std::fs::read_dir(folder) else { return };
    let mut paths: Vec<std::path::PathBuf> = entries.flatten().map(|e| e.path()).collect();
    // In a fixed order, whatever order the file system lists them in: the same faces win on every run.
    paths.sort();
    for path in paths {
        if path.is_dir() {
            if depth < 4 && !cfg!(target_os = "macos") {
                read_font_folder(&path.to_string_lossy(), faces, depth + 1);
            }
            continue;
        }
        add_font_file(&path.to_string_lossy(), faces);
    }
}

/// The faces of one font file (.ttf, .otf, a collection's .ttc and .otc), named as the Windows registry names faces
/// (their full name in lower case, a closing " regular" dropped: "arial bold italic"), a collection's as "path#index";
/// a face named already keeps its file. A face macOS names otherwise than the compiler asks for is also added under the
/// compiler's name: "oblique" is "italic" ("helvetica bold oblique"), and Times' "times roman" is "times". The system
/// font (San Francisco, SFNS.ttf) is what `-apple-system`, `BlinkMacSystemFont` and `system-ui` name, as in Chromium.
#[cfg(not(windows))]
pub fn add_font_file(path: &str, faces: &mut HashMap<String, String>) {
    let name = path.rsplit('/').next().unwrap_or(path);
    let extension = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    if !matches!(extension.as_str(), "ttf" | "otf" | "ttc" | "otc") {
        return;
    }
    // San Francisco: its faces' names start with a dot or say "System Font", which no page names.
    let system = match name {
        "SFNS.ttf" => Some(""),
        "SFNSItalic.ttf" => Some(" italic"),
        _ => None,
    };
    if let Some(style) = system {
        for family in ["-apple-system", "blinkmacsystemfont", "system-ui"] {
            faces.entry(format!("{family}{style}")).or_insert_with(|| path.to_string());
        }
        return;
    }
    for SfntFace { name: face, index, others, .. } in sfnt_faces(path) {
        let file = match index {
            Some(i) => format!("{path}#{i}"),
            None => path.to_string(),
        };
        let mut names = others;
        names.push(face.clone());
        if face.contains(" oblique") {
            names.push(face.replace(" oblique", " italic"));
        }
        if let Some(rest) = face.strip_prefix("times roman") {
            names.push(format!("times{rest}"));
        }
        for name in names {
            faces.entry(name).or_insert_with(|| file.clone());
        }
    }
}

/// `\s*\((TrueType|OpenType)\)\s*$` taken off a registry name.
#[cfg(windows)]
fn strip_font_kind(name: &str) -> &str {
    let t = name.trim_end();
    for kind in ["(TrueType)", "(OpenType)"] {
        if let Some(rest) = t.strip_suffix(kind) {
            return rest.trim_end();
        }
    }
    name
}

/// The options a page of the site in `folder` is compiled with (its style sheets, images, fonts found in the site),
/// and the page's file.
pub fn site_options(folder: &str, page: &str, options: CompileOptions) -> (CompileOptions, String) {
    let root = full_path(folder);
    let file = full_path(&combine(&root, page));
    let directory = directory_of(&file);
    // An .xht or .xhtml page is read as XML (the C# StaticSite.Compile, a7577b4c).
    let options = CompileOptions { xhtml: options.xhtml || is_xhtml(&file), ..options };
    (page_options(&root, &directory, options), file)
}

/// Whether a file of a site is an XHTML page: an `.xht` or `.xhtml` file, which a web server serves as
/// `application/xhtml+xml` and a browser reads as XML (the C# `StaticSite.IsXhtml`).
pub fn is_xhtml(file: &str) -> bool {
    let name = file.rsplit(['/', '\\']).next().unwrap_or(file);
    name.rsplit_once('.').is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("xht") || ext.eq_ignore_ascii_case("xhtml"))
}

/// The options a page in `directory` of the site in `root` (both full paths) is compiled with: its style sheets,
/// images and fonts found in the site from that folder (`StaticSite.Options`; an iframe's `srcdoc` page is in its
/// parent page's folder).
pub fn page_options(root: &str, directory: &str, options: CompileOptions) -> CompileOptions {
    let (root, directory) = (root.to_string(), directory.to_string());
    let (r1, d1) = (root.clone(), directory.clone());
    let (r2, d2) = (root.clone(), directory.clone());
    let (r3, d3) = (root.clone(), directory.clone());
    CompileOptions {
        load_stylesheet: Some(Rc::new(move |href: &str| {
            crate::prepared::linked(&r1, d1.strip_prefix(&r1).unwrap_or(&d1), href, || Some(match asking(AskedAs::Style, || resolve(&r1, &d1, href)) {
                Some(css) => match read_as_said(&r1, &d1, href, &css).map(|b| decode_text(&b)).inspect(|text| crate::keep::fonts_of(&css, text)) {
                    // (A sheet kept outside the page's folder: one of another origin (a page from the web's CDN), and every
                    // sheet of a document that has a folder of its own, its other files being in the mirror all share. Its
                    // relative names are its own address's, made whole.)
                    Ok(text) => match (!lexically_within(&r1, &css)).then(|| sheet_address(&r1, &d1, href, &css)).flatten() {
                        Some(address) => rebase_urls_to_address(&text, &address),
                        None => rebase_urls(&text, &directory_of(&css), &r1),
                    },
                    Err(_) => String::new(),
                },
                None => String::new(),
            }))
        })),
        image_size: Some(Rc::new(move |src: &str| image_address(&r2, &d2, src).and_then(|a| image_size(&a)))),
        font_metrics: options.font_metrics.clone().or_else(|| Some(Rc::new(font_metrics))),
        text_width: options.text_width.clone().or_else(|| Some(Rc::new(text_width))),
        font_ascent: options.font_ascent.clone().or_else(|| Some(Rc::new(font_ascent))),
        // MathML boxes read their distances from the math face's OpenType MATH table (Cambria Math on Windows).
        math_font: options.math_font.clone().or_else(|| Some(Rc::new(platform_math_font))),
        resolve_image: Some(Rc::new(move |src: &str| image_address(&r3, &d3, src))),
        site: Some((root, directory)),
        ..options
    }
}

/// The address of the style sheet a page names `href`, whose answer is kept in `file`: the one the file stands for (where
/// a redirect inside its site ended), else the one it was asked by. None for a file no address names.
///
/// Only an address written whole was read here before, when a page's own sheets were in its folder. Since each document has
/// a folder of its own (`06c43213`), `/static/a.css` was in neither: its `url()`s and `@import`s were left as written, and
/// read from the page's address (archlinux.org without its logo nor its navigation's border).
fn sheet_address(root: &str, directory: &str, href: &str, file: &str) -> Option<String> {
    let Resolved::Address(asked) = resolve_to(root, directory, href)? else { return None };
    Some(scheme_site_address(&full_path(file)).filter(|kept| !kept.contains("/.other/")).unwrap_or(asked))
}

/// A style sheet's bytes; none of one that is not what its element says (`integrity`).
fn read_as_said(root: &str, directory: &str, href: &str, file: &str) -> std::io::Result<Vec<u8>> {
    let bytes = crate::held::read(file)?;
    if !crate::integrity::asks() {
        return Ok(bytes);
    }
    let origin = |address: &str| address.split_once("://").map(|(scheme, rest)| format!("{scheme}://{}", rest.split(['/', '?', '#']).next().unwrap_or("")).to_ascii_lowercase());
    let address = sheet_address(root, directory, href, file);
    // (A page of a folder that stands for no address has its own files alone.)
    let other = scheme_site_address(&full_path(directory)).is_some_and(|page| address.as_deref().is_some_and(|a| origin(a) != origin(&page)));
    if crate::integrity::holds(address.as_deref().unwrap_or(href), other, &bytes) {
        return Ok(bytes);
    }
    // (Its link's `error` event says it in the page's console: resource.exists, lilyframe-host's scripts.rs.)
    if let Some(why) = crate::integrity::why() {
        eprintln!("lilyframe: {why}");
    }
    Err(std::io::Error::other("not the file its element says"))
}

/// Compiles the page `page` of the site in `folder` with `options` (as `StaticSite.Compile`, offline).
pub fn compile_site(folder: &str, page: &str, options: CompileOptions) -> std::io::Result<CompiledPage> {
    let (options, file) = site_options(folder, page, options);
    let html = decode_text(&std::fs::read(&*os_path(&file))?);
    Ok(compile(&html, options))
}

/// The colour scheme a host chose for the process (FrogLight's --color-scheme, as LilyFrameDesktop's): 0 the platform's,
/// 1 light, 2 dark.
static COLOR_SCHEME: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// Answers `prefers-color-scheme` with light (`Some(false)`), dark (`Some(true)`) or the platform's (`None`) from now on,
/// for every page the process compiles or restyles.
pub fn set_color_scheme(dark: Option<bool>) {
    COLOR_SCHEME.store(match dark {
        None => 0,
        Some(false) => 1,
        Some(true) => 2,
    }, std::sync::atomic::Ordering::Relaxed);
}

/// Whether the pages the process compiles are shown as with their scripts running (`set_scripting`).
static SCRIPTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Whether a host runs the pages' scripts (FrogLight's --scripts off: false), for every page the process opens from now
/// on: without them a noscript is read and shown, its style sheets with the others, and `(scripting: none)` holds, as in
/// Chromium with JavaScript off. A page was compiled as if its scripts ran: what it has for a reader without them, text
/// and styles, never showed.
pub fn set_scripting(on: bool) {
    SCRIPTING.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// The options LilyFrameDesktop compiles a site with on this machine (Windows 11: its 15 px scrollbar, 10 px thin).
/// The platform's colour scheme as Edge reads it (or the one `set_color_scheme` chose): the apps' theme on Windows
/// (`HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize\AppsUseLightTheme`, 0 for dark), the user's
/// appearance on macOS; light when unknown. Android follows the activity's night mode.
pub fn platform_dark() -> bool {
    match COLOR_SCHEME.load(std::sync::atomic::Ordering::Relaxed) {
        1 => return false,
        2 => return true,
        _ => {}
    }
    match PLATFORM_DARK.load(std::sync::atomic::Ordering::Relaxed) {
        1 => false,
        2 => true,
        _ => platform_dark_now(),
    }
}

/// The platform's colour scheme as last read (0 not yet, 1 light, 2 dark).
static PLATFORM_DARK: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// `platform_dark` read again from the system now (a host following the system's theme while a page runs, as Edge
/// does), and kept for the pages compiled from then on.
pub fn platform_dark_now() -> bool {
    match COLOR_SCHEME.load(std::sync::atomic::Ordering::Relaxed) {
        1 => return false,
        2 => return true,
        _ => {}
    }
    let dark = read_platform_dark();
    PLATFORM_DARK.store(if dark { 2 } else { 1 }, std::sync::atomic::Ordering::Relaxed);
    dark
}

fn read_platform_dark() -> bool {
    {
        #[cfg(windows)]
        {
            #[link(name = "advapi32")]
            unsafe extern "system" {
                fn RegGetValueW(key: isize, sub_key: *const u16, value: *const u16, flags: u32, kind: *mut u32, data: *mut std::ffi::c_void, length: *mut u32) -> i32;
            }
            const HKEY_CURRENT_USER: isize = 0x8000_0001u32 as i32 as isize;
            const RRF_RT_REG_DWORD: u32 = 0x10;
            let sub: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize".encode_utf16().chain(Some(0)).collect();
            let name: Vec<u16> = "AppsUseLightTheme".encode_utf16().chain(Some(0)).collect();
            let (mut value, mut length) = (1u32, 4u32);
            // SAFETY: NUL-terminated names, a DWORD and its length to fill.
            let status = unsafe {
                RegGetValueW(HKEY_CURRENT_USER, sub.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), &mut value as *mut u32 as *mut std::ffi::c_void, &mut length)
            };
            status == 0 && value == 0
        }
        #[cfg(target_os = "android")]
        {
            crate::device::ANDROID_NIGHT.load(std::sync::atomic::Ordering::Relaxed)
        }
        #[cfg(target_os = "macos")]
        {
            macos_dark()
        }
        #[cfg(not(any(windows, target_os = "android", target_os = "macos")))]
        false
    }
}

/// macOS's appearance as an app that follows it reads it: the user's `AppleInterfaceStyle`, `Dark` while it is dark
/// (chosen, or by the hour when the user lets the system choose) and absent while it is light.
#[cfg(target_os = "macos")]
fn macos_dark() -> bool {
    use std::ffi::{c_char, c_void};
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFPreferencesAnyApplication: *const c_void;
        fn CFStringCreateWithCString(allocator: *const c_void, text: *const c_char, encoding: u32) -> *const c_void;
        fn CFPreferencesAppSynchronize(application: *const c_void) -> u8;
        fn CFPreferencesCopyAppValue(key: *const c_void, application: *const c_void) -> *const c_void;
        fn CFEqual(a: *const c_void, b: *const c_void) -> u8;
        fn CFRelease(object: *const c_void);
    }
    const UTF8: u32 = 0x0800_0100;
    // SAFETY: NUL-terminated names; what is created or copied here is released here, the value compared only when there
    // is one (CFEqual takes objects of any kind).
    unsafe {
        let key = CFStringCreateWithCString(std::ptr::null(), c"AppleInterfaceStyle".as_ptr(), UTF8);
        let dark = CFStringCreateWithCString(std::ptr::null(), c"Dark".as_ptr(), UTF8);
        CFPreferencesAppSynchronize(kCFPreferencesAnyApplication);
        let value = CFPreferencesCopyAppValue(key, kCFPreferencesAnyApplication);
        let is_dark = !value.is_null() && CFEqual(value, dark) != 0;
        for object in [key, dark, value] {
            if !object.is_null() {
                CFRelease(object);
            }
        }
        is_dark
    }
}

/// The platforms a desktop page is compiled for (MOSS's `@windows`, `@windows11`, `@macos`, `@linux` blocks): the
/// machine's own.
pub fn desktop_platforms() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(windows) {
        "windows windows11"
    } else {
        "linux"
    }
}

pub fn desktop_options(width: f64, height: f64) -> CompileOptions {
    CompileOptions {
        viewport_width: width,
        viewport_height: height,
        scrollbar_width: 15.0,
        thin_scrollbar_width: 10.0,
        platform: Some(Platform { platforms: desktop_platforms().into(), target: "native".into() }),
        font_faces: Some(platform_faces().keys().cloned().collect()),
        installed_families: Some(platform_families()),
        // Characters a face lacks drawn from the fonts Edge falls back to (the engine picks them, as Chromium does).
        font_fallback: crate::fallback::platform(),
        best_effort: true,
        states: true,
        scripting: SCRIPTING.load(std::sync::atomic::Ordering::Relaxed),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The size of a `data:` picture is read once, whatever the number of boxes it is in: a picture of 300 KB asked for by
    /// 500 boxes is not decoded for each.
    #[test]
    fn a_data_pictures_size_is_read_once() {
        // (A PNG's header, then what a large one has.)
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x07\0\0\0\x05\x08\x06\0\0\0".to_vec();
        png.resize(225_000, 1);
        let digits = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut address = "data:image/png;base64,".to_string();
        for three in png.chunks(3) {
            let bits = three.iter().fold(0u32, |bits, b| bits << 8 | u32::from(*b));
            (0..4).rev().for_each(|i| address.push(digits[(bits >> (6 * i) & 63) as usize] as char));
        }
        const BOXES: u32 = 500;
        let timed = |size: &dyn Fn() -> Option<(f64, f64)>| {
            let started = std::time::Instant::now();
            (0..BOXES).for_each(|_| assert_eq!(size(), Some((7.0, 5.0))));
            started.elapsed()
        };
        let (each, once) = (timed(&|| image_size_read(&address)), timed(&|| image_size(&address)));
        println!("the size of a picture of 300 KB in {BOXES} boxes: {each:?} read each time, {once:?} kept");
        assert!(once < each, "{once:?} against {each:?}");
    }

    /// Two pages of one process name two fonts alike: each has its own, and when one goes, no other is sent to its file.
    #[test]
    fn each_page_of_a_process_has_its_own_fonts() {
        const FACE: &str = "each page's own sans";
        let on = |page: u64, f: &dyn Fn()| {
            let before = set_page(page);
            f();
            set_page(before);
        };
        let is = |file: Option<&str>| assert_eq!(site_face_file(FACE).as_deref(), file);
        on(9101, &|| register_site_face(FACE, "C:/first/sans.ttf"));
        on(9102, &|| register_site_face(FACE, "C:/second/sans.ttf"));
        on(9101, &|| is(Some("C:/first/sans.ttf")));
        on(9102, &|| is(Some("C:/second/sans.ttf")));
        on(9103, &|| is(Some("C:/second/sans.ttf")));
        forget_page_faces(9102);
        on(9101, &|| is(Some("C:/first/sans.ttf")));
        on(9103, &|| is(Some("C:/first/sans.ttf")));
        forget_page_faces(9101);
        on(9101, &|| is(None));
    }

    #[test]
    fn paths_and_urls() {
        assert_eq!(full_path("C:/a/b/../c/./d.css"), "C:\\a\\c\\d.css");
        // (A site's folder is one that is there: a root the system does not resolve holds nothing.)
        let site = std::env::temp_dir().join(format!("lf-site-paths-{}", std::process::id()));
        std::fs::create_dir_all(site.join("css")).unwrap();
        let root = full_path(&site.to_string_lossy());
        assert_eq!(resolve(&root, &format!("{root}\\css"), "../img/a%20b.png?x"), Some(format!("{root}\\img\\a b.png")));
        assert_eq!(resolve(&root, &root, "https://x/y"), None);
        assert_eq!(resolve("C:\\no-such-site-folder", "C:\\no-such-site-folder\\css", "../img/a.png"), None);
        let _ = std::fs::remove_dir_all(&site);
        assert_eq!(rebase_urls("a{b:url(\"../img/x.png\") url(data:x) url( y.png )}", "C:\\site\\css", "C:\\site"), "a{b:url(\"/img/x.png\") url(data:x) url(/css/y.png)}");
        assert_eq!(base64("aGVsbG8="), Some(b"hello".to_vec()));
        assert_eq!(read_image("data:image/png;base64,aGVsbG8=#2"), Some(b"hello".to_vec()));
        assert_eq!(read_image("data:text/plain,a#b"), Some(b"a#b".to_vec()));
        for end in ["%3E", "%3e", ">"] {
            assert_eq!(read_image(&format!("data:image/svg+xml,<svg fill='#f00'/{end}#a#b")), Some(b"<svg fill='#f00'/>".to_vec()));
            assert_eq!(read_image(&format!("data:image/svg+xml,<svg fill='#f00'/{end}")), Some(b"<svg fill='#f00'/>".to_vec()));
        }
    }

    /// A quoted url() is a CSS string: it ends at its own quote, the other quote and `)` inside it (an SVG data URL's
    /// `filter='url(%23n)'`, Kassina's noise) are its text, and nothing in it is rebased. Read up to the first `'` or
    /// `)` instead, the sheet's scan went on inside it and made `url(%23n)` `url(/css/%23n)`: the SVG lost its filter
    /// and its rect was drawn opaque black (parite-web, Kassina's glass bars black in a linked sheet only).
    #[test]
    fn a_quoted_url_is_one_string() {
        let noise = "a{b:url(\"data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg'%3E%3Cfilter id='n'/%3E%3Crect filter='url(%23n)'/%3E%3C/svg%3E\")}";
        assert_eq!(rebase_urls(noise, "C:\\site\\css", "C:\\site"), noise);
        let single = "a{b:url('data:image/svg+xml,<svg><rect fill=\"url(%23g)\"/></svg>') url('x(1).png')}";
        assert_eq!(rebase_urls(single, "C:\\site\\css", "C:\\site"), "a{b:url('data:image/svg+xml,<svg><rect fill=\"url(%23g)\"/></svg>') url('/css/x(1).png')}");
        // An escaped quote is the string's text; the next url() is still rebased.
        assert_eq!(rebase_urls("a{b:url(\"data:,a\\\")b\") url(c.png)}", "C:\\site\\css", "C:\\site"), "a{b:url(\"data:,a\\\")b\") url(/css/c.png)}");
        assert_eq!(rebase_urls_to_address(noise, "https://h/css/s.css"), noise);
    }

    /// An application's own scheme (`vscode-file://…`) names the file its authority says, once one is installed (the
    /// host of an Electron app's window does): outside the site too, its query cut by the authority. A web address
    /// and a path are still the site's rules'.
    /// The authority the tests install (one a process: `set_scheme_files` keeps the first): `app-y://h/…` is
    /// /srv/…, and `app-z://site/…` the address itself in /spooled/, its query kept.
    fn test_authority(address: &str) -> Option<String> {
        let address = image_asked(address).1;
        if let Some(rest) = address.strip_prefix("app-z://site/") {
            return Some(format!("/spooled/{rest}"));
        }
        // (And the web's `https://cdn.test/…`, as a page from the web's main process answers it, in /web/.)
        if let Some(rest) = address.strip_prefix("https://cdn.test/") {
            return Some(format!("/web/{}", rest.split(['?', '#']).next().unwrap_or("")));
        }
        // (And `https://app.test/…`'s, an address its server sends on kept at the other site's place.)
        if let Some(rest) = address.strip_prefix("https://app.test/") {
            // (The mirror every page shares; what `moved/` names is sent on to `now/`.)
            if rest.starts_with("shared/") {
                let rest = rest.replace("moved/", "now/deep/");
                let file = std::env::temp_dir().join(format!("lf-site-shared-{}", std::process::id())).join("https").join("app.test");
                return Some(file.join(rest.split('?').next().unwrap_or("")).to_string_lossy().into_owned());
            }
            let site = if rest.starts_with("sent-on") { "other.test" } else { "app.test" };
            let file = std::env::temp_dir().join(format!("lf-site-frames-{}", std::process::id())).join("https").join(site).join(rest);
            return Some(file.to_string_lossy().into_owned());
        }
        let rest = address.strip_prefix("app-y://h/")?;
        Some(format!("/srv/{}", rest.split(['?', '#']).next().unwrap_or("")))
    }

    #[test]
    fn an_apps_own_scheme_is_its_authoritys() {
        set_scheme_files(test_authority);
        let site = std::env::temp_dir().join(format!("lf-site-scheme-{}", std::process::id()));
        std::fs::create_dir_all(&site).unwrap();
        let root = full_path(&site.to_string_lossy());
        assert_eq!(resolve(&root, &root, "app-y://h/a/b.css?v=2"), Some(full_path("/srv/a/b.css")));
        assert_eq!(scheme_file(" app-y://h/x.js "), Some(full_path("/srv/x.js")));
        assert_eq!(resolve(&root, &root, "app-y://other/x.css"), None);
        assert_eq!(resolve(&root, &root, "https://x/y.css"), None);
        assert_eq!(scheme_file("/a/b.js"), None);
        assert_eq!(resolve(&root, &root, "c.css"), Some(format!("{root}\\c.css")));
        let _ = std::fs::remove_dir_all(&site);
    }

    #[test]
    fn reply_paths_keep_the_original_origin_and_directory() {
        let folder = std::env::temp_dir().join(format!("lf-reply-map-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let root = full_path(&folder.to_string_lossy());
        let file = format!("{root}\\.unbound-answer-42\\css\\layout.css");
        set_answer_site(&root, "https://example.test");
        assert_eq!(scheme_site_address(&file).as_deref(), Some("https://example.test/css/layout.css"));
        set_scheme_site(&root, "https://example.test");
        assert_eq!(scheme_site_address(&file).as_deref(), Some("https://example.test/.unbound-answer-42/css/layout.css"));
        std::fs::remove_dir(folder).unwrap();
    }

    /// A folder that stands for an application's scheme (`set_scheme_site`): every relative address of a page there,
    /// from the root or from a folder, is the scheme's address and the file its authority answers, its query kept and
    /// its names escaped; outside the site nothing changes, and another site is still read from its folder.
    #[test]
    fn a_folder_that_stands_for_a_scheme_asks_its_authority() {
        set_scheme_files(test_authority);
        let dir = std::env::temp_dir().join(format!("lf-site-scheme-site-{}", std::process::id()));
        let spool = dir.join("app-z").join("site");
        std::fs::create_dir_all(spool.join("channels")).unwrap();
        std::fs::create_dir_all(dir.join("plain")).unwrap();
        let root = full_path(&spool.to_string_lossy());
        set_scheme_site(&root, "app-z://site/");
        assert_eq!(scheme_site_address(&format!("{root}\\assets\\a b.js")).as_deref(), Some("app-z://site/assets/a%20b.js"));
        assert_eq!(scheme_site_address(&root).as_deref(), Some("app-z://site/"));
        assert_eq!(resolve(&root, &format!("{root}\\channels"), "/assets/index.js?v=3#x"), Some(full_path("/spooled/assets/index.js?v=3")));
        assert_eq!(resolve(&root, &format!("{root}\\channels"), "../assets/a%20b.css"), Some(full_path("/spooled/assets/a%20b.css")));
        assert_eq!(resolve(&root, &format!("{root}\\channels"), "./x.png"), Some(full_path("/spooled/channels/x.png")));
        assert_eq!(resolve(&root, &root, "../../outside.js"), None, "out of the site: not the scheme's either");
        let plain = full_path(&dir.join("plain").to_string_lossy());
        assert_eq!(resolve(&plain, &plain, "a.js"), Some(format!("{plain}\\a.js")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The names of an address that the system or `full_path` takes for no file's: written so that it does, and read back
    /// as they were.
    #[test]
    fn a_scheme_s_names_are_files_on_every_system() {
        for name in ["File:a.png", "Spécial:Recherche", "a:b", "a\\b", "..\\..", "a|b*c\"<d>?", "fin.", "espace ", "a.b", ".", "..", "..."] {
            let file = file_name(name);
            assert_eq!(address_name(&file), name, "{file:?}");
            assert!(!file.contains([':', '\\']), "{file:?}");
            if cfg!(windows) {
                assert!(name.starts_with('.') || !file.contains(['<', '>', '"', '|', '?', '*']) && !file.ends_with(['.', ' ']), "{file:?}");
            }
        }
        assert_eq!(file_name("a.b"), "a.b");
        set_scheme_files(test_authority);
        let dir = std::env::temp_dir().join(format!("lf-site-names-{}", std::process::id()));
        let spool = dir.join("https").join("names.test");
        std::fs::create_dir_all(spool.join("wiki")).unwrap();
        let root = full_path(&spool.to_string_lossy());
        set_scheme_site(&root, "https://names.test");
        let asked = |href: &str| match resolve_to(&root, &format!("{root}\\wiki"), href) {
            Some(Resolved::Address(a)) => a,
            _ => String::new(),
        };
        assert_eq!(asked("/s/a:b.css?v=1"), "https://names.test/s/a:b.css?v=1");
        assert_eq!(asked("/a:b/c:d/e.css"), "https://names.test/a:b/c:d/e.css");
        assert_eq!(asked("/a%5Cb"), "https://names.test/a%5Cb", "a name's own backslash");
        assert_eq!(asked("/a\\b"), "https://names.test/a/b", "one of the address parts two names");
        assert_eq!(asked("..%5C..%5Cx.css"), "https://names.test/wiki/..%5C..%5Cx.css", "a name, not a way out");
        assert_eq!(asked("..\\..\\x.css"), "", "a way out");
        assert_eq!(asked("./File:a%7Cb.png"), "https://names.test/wiki/File:a%7Cb.png");
        assert_eq!(asked("fin."), "https://names.test/wiki/fin.");
        assert_eq!(asked("../../../outside:a"), "", "out of the site");
        // A page's own file, as unbound-electron writes it.
        let name = if cfg!(windows) { "File\u{F03A}a.png" } else { "File:a.png" };
        assert_eq!(scheme_site_address(&format!("{root}\\wiki\\{name}")).as_deref(), Some("https://names.test/wiki/File:a.png"));
        // A `?` and a `#` of a page's name, on every system.
        assert_eq!(scheme_site_address(&format!("{root}\\a\u{F023}b\u{F03F}c")).as_deref(), Some("https://names.test/a%23b%3Fc"));
        std::fs::write(spool.join("wiki").join(name), "<p>").unwrap();
        assert!(within_root(&root, &format!("{root}\\wiki\\{name}")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A page from the web (its folder stands for `https://…`): an image of the web, a scheme-relative address and a
    /// style sheet of another origin are the authority's (an Electron app's main process, its network); the sheet's
    /// relative names are made whole from its own address. Without an authority answering, the web is offline.
    #[test]
    fn a_page_from_the_web_asks_its_authority_for_the_web() {
        set_scheme_files(test_authority);
        let dir = std::env::temp_dir().join(format!("lf-site-web-{}", std::process::id()));
        let spool = dir.join("https").join("app.test");
        std::fs::create_dir_all(spool.join("docs")).unwrap();
        let root = full_path(&spool.to_string_lossy());
        set_scheme_site(&root, "https://app.test");
        let docs = format!("{root}\\docs");
        assert_eq!(image_address(&root, &docs, "https://cdn.test/img/a.png"), Some(full_path("/web/img/a.png")));
        assert_eq!(image_address(&root, &docs, "//cdn.test/img/b.png"), Some(full_path("/web/img/b.png")));
        assert_eq!(image_address(&root, &docs, "https://elsewhere.test/a.png"), None, "what the authority does not answer");
        assert_eq!(resolve(&root, &docs, "//cdn.test/a.css?v=1"), Some(full_path("/web/a.css")));
        assert_eq!(sheet_address(&root, &docs, "//cdn.test/a.css", "/web/a.css").as_deref(), Some("https://cdn.test/a.css"));
        // One in a folder whose name has a `:`, a `#` or a `?` of its own (kept under other characters on Windows): its address
        // still, so that what it names beside it is asked for there.
        if cfg!(windows) {
            set_scheme_site(&root, "https://cdn.test");
            let kept = format!("{root}\\wiki\\Aide\u{F03A}a\u{F023}b\u{F03F}c\\x.css");
            let address = "https://cdn.test/wiki/Aide:a%23b%3Fc/x.css";
            assert_eq!(sheet_address(&root, &docs, "//cdn.test/a.css", &kept).as_deref(), Some(address));
            assert_eq!(rebase_urls_to_address("a{b:url(c.png)}", address), "a{b:url(https://cdn.test/wiki/Aide:a%23b%3Fc/c.png)}");
        }
        let plain = full_path(&dir.to_string_lossy());
        assert_eq!(resolve(&plain, &plain, "//cdn.test/a.css"), None, "a folder that stands for no scheme: no scheme to take");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A document that has a folder of its own, its site's other files in the mirror every page shares: its style sheets'
    /// relative names are their own addresses', whatever way the page names the sheet. (They were read from the page's
    /// address: a sheet in another folder than its page lost its pictures, its fonts and the sheets it imports.)
    #[test]
    fn a_sheet_kept_outside_its_documents_folder_keeps_its_own_address() {
        set_scheme_files(test_authority);
        let dir = std::env::temp_dir().join(format!("lf-site-shared-{}", std::process::id()));
        let shared = dir.join("https").join("app.test");
        let own = dir.join("document").join("https").join("app.test");
        for folder in ["shared/css", "shared/now/deep"] {
            std::fs::create_dir_all(shared.join(folder)).unwrap();
            std::fs::write(shared.join(folder).join("a.css"), "@import \"b.css\";a{b:url(../c.png) url(/d.png) url(#e)}").unwrap();
        }
        std::fs::create_dir_all(own.join("docs")).unwrap();
        let root = full_path(&own.to_string_lossy());
        set_scheme_site(&root, "https://app.test");
        set_scheme_site(&full_path(&shared.to_string_lossy()), "https://app.test");
        let options = page_options(&root, &format!("{root}\\docs"), CompileOptions::default());
        let load = options.load_stylesheet.as_ref().unwrap();
        let read = "@import \"https://app.test/shared/css/b.css\";a{b:url(https://app.test/shared/c.png) url(https://app.test/d.png) url(#e)}";
        for href in ["/shared/css/a.css", "../shared/css/a.css?v=2", "https://app.test/shared/css/a.css", "//app.test/shared/css/a.css"] {
            assert_eq!(load(href).as_deref(), Some(read), "{href}");
        }
        let moved = "@import \"https://app.test/shared/now/deep/b.css\";a{b:url(https://app.test/shared/now/c.png) url(https://app.test/d.png) url(#e)}";
        assert_eq!(load("/shared/moved/a.css").as_deref(), Some(moved), "where its server sent it on");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What a page from the web asks for, as its panel lists it: from the page's folder and from the one its answers are kept in.
    #[test]
    fn a_page_from_the_web_asks_for_addresses() {
        let dir = std::env::temp_dir().join(format!("lf-site-asked-{}", std::process::id()));
        let at = |rest: &str| full_path(&dir.join(rest).to_string_lossy());
        for folder in ["https/asked.test/fr", "https/asked.test-2", ".files/https/asked.test/_nuxt"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        set_scheme_site(&at("https/asked.test"), "https://asked.test");
        set_scheme_site(&at(".files/https/asked.test"), "https://asked.test");
        let asked = |from: &str, href: &str| asked_address(&at(from), href);
        assert_eq!(asked("https/asked.test/fr", "/_nuxt/a.js?v=1#x").as_deref(), Some("https://asked.test/_nuxt/a.js?v=1"));
        assert_eq!(asked("https/asked.test/fr", "b.png").as_deref(), Some("https://asked.test/fr/b.png"));
        assert_eq!(asked(".files/https/asked.test/_nuxt", "../f.woff2").as_deref(), Some("https://asked.test/f.woff2"));
        assert_eq!(asked("https/asked.test", "https://cdn.test/c.css").as_deref(), Some("https://cdn.test/c.css"));
        assert_eq!(asked("https/asked.test", "//cdn.test/c.css").as_deref(), Some("https://cdn.test/c.css"));
        assert_eq!(asked("https/asked.test", "data:image/png;base64,AA"), None);
        assert_eq!(asked("https/asked.test", "blob:https://asked.test/1"), None);
        assert_eq!(asked("https/asked.test-2", "/a.js"), None, "a folder of the disk");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What a page of the web says is read from its `<base href>` (Edge 159): its sheets, a `<style>`'s and its pictures', the
    /// base itself from the page's own address; a page of the disk stays as it was. (A page kept with the address it
    /// came from as its base had none of its sheets.)
    #[test]
    fn a_page_reads_its_addresses_from_its_base() {
        use crate::compiler::{CompileOptions, compile};
        let dir = std::env::temp_dir().join(format!("lf-site-base-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("web").join("a")).unwrap();
        let (web, disk) = (full_path(&dir.join("web").to_string_lossy()), full_path(&dir.join("disk").to_string_lossy()));
        set_scheme_site(&web, "https://app.test");
        let asked = |root: &str, base: &str| {
            let said = Rc::new(std::cell::RefCell::new(Vec::new()));
            let (sheets, pictures) = (said.clone(), said.clone());
            let options = CompileOptions {
                load_stylesheet: Some(Rc::new(move |href: &str| {
                    sheets.borrow_mut().push(href.to_string());
                    Some(String::new())
                })),
                resolve_image: Some(Rc::new(move |src: &str| {
                    pictures.borrow_mut().push(src.to_string());
                    None
                })),
                site: Some((root.to_string(), format!("{root}\\a"))),
                best_effort: true,
                ..CompileOptions::default()
            };
            compile(
                &format!(
                    "<!doctype html><head>{base}<link rel=stylesheet href=/s.css><link rel=stylesheet href=t.css><link rel=stylesheet href=//c.test/u.css>\
                     <style>p {{ background: url(p.png) }}</style></head><body><p>x</p><img src=../i.png width=1 height=1></body>"
                ),
                options,
            );
            let mut said = said.take();
            said.sort();
            said.dedup();
            said
        };
        let own = ["../i.png", "//c.test/u.css", "/s.css", "p.png", "t.css"];
        assert_eq!(asked(&web, ""), own);
        assert_eq!(asked(&web, "<base target=_blank>"), own);
        assert_eq!(asked(&disk, "<base href=/x/>"), own);
        let of = |base: &str| ["i.png", "s.css", "x/p.png", "x/t.css"].map(|name| format!("{base}/{name}")).to_vec();
        let with = |mut of: Vec<String>| {
            of.push("https://c.test/u.css".into());
            of.sort();
            of
        };
        assert_eq!(asked(&web, "<base href=/x/>"), with(of("https://app.test")));
        assert_eq!(asked(&web, "<base href=../x/y.html><base href=/z/>"), with(of("https://app.test")));
        assert_eq!(asked(&web, "<base href=https://other.test/x/>"), with(of("https://other.test")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An iframe's own address its server sent on to another site is asked for as a frame's, whatever the page has of that
    /// site; one of its site is its file.
    #[test]
    fn an_iframe_sent_on_to_another_site_is_that_sites() {
        set_scheme_files(test_authority);
        let dir = std::env::temp_dir().join(format!("lf-site-frames-{}", std::process::id()));
        let (spool, other) = (dir.join("https").join("app.test"), dir.join("https").join("other.test"));
        for (folder, name) in [(&spool, "own.html"), (&other, "sent-on.html")] {
            std::fs::create_dir_all(folder).unwrap();
            std::fs::write(folder.join(name), "<p>").unwrap();
        }
        let root = full_path(&spool.to_string_lossy());
        set_scheme_site(&root, "https://app.test");
        assert_eq!(frame_page(&root, &root, "/own.html"), (Some(format!("{root}\\own.html")), None));
        assert_eq!(frame_page(&root, &root, "sent-on.html"), (None, Some("https://app.test/sent-on.html".into())));
        set_scheme_site(&full_path(&other.to_string_lossy()), "https://other.test");
        assert_eq!(frame_page(&root, &root, "sent-on.html"), (None, Some("https://app.test/sent-on.html".into())));
        assert_eq!(frame_page(&root, &root, "missing.html"), (None, None));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_address_joined_to_a_style_sheets_address() {
        let sheet = "https://cdn.test/css/main.css?v=2";
        assert_eq!(join_address(sheet, "../fonts/a.woff2"), "https://cdn.test/fonts/a.woff2");
        assert_eq!(join_address(sheet, "img/x.png?y#z"), "https://cdn.test/css/img/x.png?y#z");
        assert_eq!(join_address(sheet, "./b.css"), "https://cdn.test/css/b.css");
        assert_eq!(join_address(sheet, "/root.png"), "https://cdn.test/root.png");
        assert_eq!(join_address(sheet, "//other.test/x.png"), "https://other.test/x.png");
        assert_eq!(join_address(sheet, "../../../../up.png"), "https://cdn.test/up.png");
        assert_eq!(join_address(sheet, "data:image/png;base64,AA"), "data:image/png;base64,AA");
        assert_eq!(join_address(sheet, "#frag"), "#frag");
        assert_eq!(join_address("https://cdn.test:8443", "a.png"), "https://cdn.test:8443/a.png");
        assert_eq!(
            rebase_urls_to_address("@font-face{src:url('../f/a.woff2')}@import \"b.css\";a{b:url(data:x) url(#m) url( c.png )}", sheet),
            "@font-face{src:url('https://cdn.test/f/a.woff2')}@import \"https://cdn.test/css/b.css\";a{b:url(data:x) url(#m) url(https://cdn.test/css/c.png)}"
        );
    }

    /// A site's folder reaches `site_root` in this module's own form (`full_path`: `\` separators), and below `/` that
    /// form is rooted too: without it no site opened on macOS or Linux, every page being "not a file of the site".
    #[test]
    fn a_site_root_below_the_root_is_read_in_either_form() {
        let dir = std::env::temp_dir().join(format!("lf-site-root-forms-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let folder = dir.to_string_lossy().to_string();
        let full = full_path(&folder);
        assert_eq!(site_root(&full), Some(full.clone()), "the form every caller hands it");
        if !cfg!(windows) {
            assert_eq!(site_root(&folder), Some(full.clone()));
            // Still no site, in either form: a relative folder, the root itself, a share.
            for no in [".", "site", "/", "\\", "//x/y", "\\\\x\\y"] {
                assert_eq!(site_root(no), None, "{no}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_images_size_is_read_past_its_first_bytes_when_they_do_not_tell() {
        let dir = std::env::temp_dir().join(format!("lf-site-image-size-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let size = |name: &str, bytes: &[u8]| {
            let file = dir.join(name);
            std::fs::write(&file, bytes).unwrap();
            image_size(&file.to_string_lossy())
        };
        // A JPEG of 300 by 200 whose frame comes at once, then after an application segment of `long` bytes (an ICC
        // profile, a thumbnail), followed by the picture's data.
        let jpeg = |long: u16| {
            let mut b = vec![0xFF, 0xD8, 0xFF, 0xE2];
            b.extend(long.to_be_bytes());
            b.resize(b.len() + long as usize - 2, 7);
            b.extend([0xFF, 0xC0, 0, 17, 8, 0, 200, 1, 44, 3]);
            b.resize(b.len() + 100_000, 9);
            b
        };
        assert_eq!(size("near.jpg", &jpeg(20)), Some((300.0, 200.0)));
        assert_eq!(size("far.jpg", &jpeg(60_000)), Some((300.0, 200.0)));
        assert_eq!(size("cut.jpg", &jpeg(60_000)[..50_000]), None);
        let svg = |comment: usize| format!("<?xml version='1.0'?><!--{}<svg--><svg width='12' height='7'/>{}", " ".repeat(comment), " ".repeat(50_000));
        assert_eq!(size("near.svg", svg(3).as_bytes()), image_size_of(svg(3).as_bytes()));
        let plain = format!("<svg{}width='12' height='7'></svg>", " ".repeat(40_000));
        assert_eq!(size("far.svg", plain.as_bytes()), Some((12.0, 7.0)));
        assert_eq!(size("empty.png", b""), None);
        // Asked again, then of a file changed or gone.
        assert_eq!(size("far.svg", plain.as_bytes()), Some((12.0, 7.0)));
        assert_eq!(size("far.svg", plain.replace("'7'", "'77'").as_bytes()), Some((12.0, 77.0)));
        std::fs::remove_file(dir.join("far.svg")).unwrap();
        assert_eq!(image_size(&dir.join("far.svg").to_string_lossy()), None);
        assert_eq!(image_size("data:image/svg+xml,<svg width='3' height='4'/>"), Some((3.0, 4.0)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// M3 of site-images' audit: an image file past 32 MB is not read at all (it was read whole, then refused); one of
    /// 32 MB is.
    #[test]
    fn an_image_file_past_32_mb_is_not_read() {
        let dir = std::env::temp_dir().join(format!("lf-site-read-image-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("large.png");
        // (Its length set, not written: nothing of it is on the disk.)
        std::fs::File::create(&file).unwrap().set_len(MAX_IMAGE_BYTES + 1).unwrap();
        let started = std::time::Instant::now();
        assert!(read_image(&file.to_string_lossy()).is_none(), "32 MB and a byte");
        assert!(started.elapsed() < std::time::Duration::from_millis(50), "refused by its length, not read: {:?}", started.elapsed());
        std::fs::File::create(&file).unwrap().set_len(MAX_IMAGE_BYTES).unwrap();
        assert_eq!(read_image(&file.to_string_lossy()).map(|b| b.len() as u64), Some(MAX_IMAGE_BYTES));
        std::fs::write(&file, b"small").unwrap();
        assert_eq!(read_image(&file.to_string_lossy()).as_deref(), Some(&b"small"[..]));
        assert!(read_image(&dir.join("none.png").to_string_lossy()).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A picture's bytes percent-encoded, which are no text (the GIFs of one pixel pages wrote so).
    #[test]
    fn a_data_url_may_percent_encode_any_byte() {
        let gif = "data:image/gif,GIF89a%C8%00%02%00%80%FF%00%ff";
        assert_eq!(read_image(gif).as_deref(), Some(&b"GIF89a\xc8\x00\x02\x00\x80\xff\x00\xff"[..]));
        assert_eq!(image_size(gif), Some((200.0, 2.0)));
        assert_eq!((unescape("a%20%C3%A9%zz%4"), unescape("%FF")), ("a é%zz%4".to_string(), "\u{fffd}".to_string()));
    }

    /// Pictures whose names are of any script, whose first characters end at any byte.
    #[test]
    fn a_picture_s_name_may_be_of_any_script() {
        let dir = std::env::temp_dir().join(format!("lf-site-any-script-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let root = full_path(&dir.to_string_lossy());
        // (The head of a GIF, 7 by 2.)
        for name in ["é", "ééé.gif", "画像.gif", "a画像.gif", "ab画.gif", "abc画.gif", "abcd画.gif", "data画.gif", "😀.gif"] {
            std::fs::write(dir.join(name), b"GIF89a\x07\x00\x02\x00\x00\x00\x00").unwrap();
            let address = image_address(&root, &root, name).unwrap_or_else(|| panic!("{name}"));
            assert_eq!(image_size(&address), Some((7.0, 2.0)), "{name}");
            assert!(matches!(unsized_image(name), Unsized::Broken), "{name}");
            assert!(read_image(name).is_none() && read_image_head(name, 9).is_none() && read_image_part(name, 0, 9).is_none(), "{name}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A site's own sheet held to a hash (`integrity`), wherever the site is: read when its bytes have it, none when they have another.
    #[test]
    fn a_style_sheet_of_a_folder_is_the_one_its_link_says() {
        let dir = std::env::temp_dir().join(format!("lf-site-integrity-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // (With a mark at its beginning, which is of its bytes and not of its text.)
        let text = "\u{feff}p { width: 123px }";
        std::fs::write(dir.join("a.css"), text).unwrap();
        let root = full_path(&dir.to_string_lossy());
        let options = page_options(&root, &root, CompileOptions::default());
        let load = options.load_stylesheet.as_ref().unwrap();
        // (A refusal says what the hash is.)
        let hash = |bytes: &[u8]| crate::integrity::refusal("sha256-AAAA", "", bytes).unwrap().split("integrity '").nth(1).unwrap().split('\'').next().unwrap().to_owned();
        let (right, wrong) = (hash(text.as_bytes()), hash(b"another"));
        let read = |says: &str| crate::integrity::held_to(Some(says), false, || load("a.css"));
        for says in [String::new(), "nonsense".into(), format!("sha256-{right}"), format!("sha256-{wrong} sha256-{right}")] {
            assert_eq!(read(&says).as_deref(), Some("p { width: 123px }"), "{says}");
        }
        assert_eq!(read(&format!("sha256-{wrong}")).as_deref(), Some(""));
        assert_eq!(load("a.css").as_deref(), Some("p { width: 123px }"), "held to nothing any more");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A style sheet linked by a `file:` URL into the site (Vite's preload helper makes its links' addresses whole from
    /// `import.meta.resolve`: Claude desktop's window page) is the site's file, read as the page's other sheets are;
    /// before, `resolve` took the URL for an application's scheme and the sheet loaded empty (the page drawn unstyled).
    /// A `file:` URL out of the site is still none.
    #[test]
    fn a_style_sheet_named_by_a_file_url_into_the_site_is_read() {
        let base = std::env::temp_dir().join(format!("lf-site-file-url-sheet-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let site = base.join("site");
        std::fs::create_dir_all(site.join("assets")).unwrap();
        std::fs::write(site.join("assets").join("a b.css"), ".big { color: rgb(200, 0, 0) }").unwrap();
        std::fs::write(base.join("secret.css"), ".secret { color: red }").unwrap();
        let root = full_path(&site.to_string_lossy());
        let url = format!("file:///{}", base.to_string_lossy().replace('\\', "/").trim_start_matches('/'));
        let sheet = format!("{url}/site/assets/a%20b.css?v=2");
        assert_eq!(resolve(&root, &root, &sheet), Some(full_path(&site.join("assets").join("a b.css").to_string_lossy())));
        let options = page_options(&root, &root, CompileOptions::default());
        let load = options.load_stylesheet.as_ref().unwrap();
        assert_eq!(load(&sheet).as_deref(), Some(".big { color: rgb(200, 0, 0) }"));
        for outside in [format!("{url}/secret.css"), format!("{url}/site/../secret.css"), "file://server/share/a.css".to_owned()] {
            assert_eq!(resolve(&root, &root, &outside), None, "{outside}");
            assert_eq!(load(&outside).as_deref(), Some(""), "{outside}");
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    /// A folder refused is refused however it is named: with and without Windows' verbatim prefix, on a drive or a share,
    /// in capitals, through `..`, and when the path says nothing.
    #[test]
    fn what_is_refused_is_refused_however_it_is_written() {
        use super::refused_within;
        use std::path::{Path, PathBuf};
        let refused = |folder: &str, path: &str| refused_within(&[PathBuf::from(folder)], Path::new(path));
        if cfg!(windows) {
            let ways = [
                r"C:\Users\me\LilyFrame",
                r"\\?\C:\Users\me\LilyFrame",
                r"\\?\c:\USERS\ME\LILYFRAME",
                r"\??\C:\Users\me\LilyFrame",
                "C:/Users/me/LilyFrame/",
                "//?/C:/Users/me/LilyFrame",
                r"C:\Users\me\other\..\LilyFrame",
                r"C:\..\Users\.\me\\LilyFrame",
                r"C:\Users\me\LilyFrame.",
                r"C:\Users\me\LilyFrame ",
                r"C:\Users\me\LilyFrame::$INDEX_ALLOCATION",
            ];
            for folder in ways {
                for path in ways {
                    assert!(refused(folder, path), "{path} in {folder}");
                    assert!(refused(folder, &format!(r"{path}\js\key")), "in {path}, of {folder}");
                }
                for out in [r"C:\Users\me\LilyFrame2", r"\\?\C:\Users\me", r"D:\Users\me\LilyFrame", r"C:\Users\me\LilyFrame\..\x", r"\\C\Users\me\LilyFrame"] {
                    assert!(!refused(folder, out), "{out} not in {folder}");
                }
            }
            let shares = [r"\\host\share\LilyFrame", r"\\?\UNC\host\share\LilyFrame", r"\\?\unc\HOST\Share\lilyframe", "//host/share/x/../LilyFrame", r"\\host\share\..\LilyFrame"];
            for folder in shares {
                for path in shares {
                    assert!(refused(folder, path), "{path} in {folder}");
                }
                assert!(!refused(folder, r"\\host\other\LilyFrame") && !refused(folder, r"\\other\share\LilyFrame") && !refused(folder, r"C:\share\LilyFrame"));
            }
            assert!(refused(r"\\?\Volume{1}\x", r"\\?\volume{1}\X\y") && !refused(r"\\?\Volume{1}\x", r"\\?\Volume{2}\x"));
            for nothing in ["", "x", r"..\x", r"C:x", r"\x", r"\\.\C:\x", r"\\?\GLOBALROOT\Device\x", r"\\", r"\\host"] {
                assert!(refused(r"C:\y", nothing), "{nothing:?} says nothing");
                assert!(refused(nothing, r"C:\y"), "{nothing:?} in the list says nothing");
            }
        } else {
            for path in ["/home/me/lilyframe", "/home/me/lilyframe/js/key", "/home//me/./lilyframe/", "/home/me/x/../lilyframe", "", "x", "../x"] {
                assert!(refused("/home/me/lilyframe", path), "{path:?}");
            }
            for out in ["/home/me/lilyframe2", "/home/me", "/home/me/LilyFrame"] {
                assert!(!refused("/home/me/lilyframe", out), "{out}");
            }
        }
        assert!(!refused_within(&[], Path::new(if cfg!(windows) { r"C:\x" } else { "/x" })));
    }

    /// M2 and the video audit (2026-11-25): an address of the site stays in the site, by component: `site-secret` and
    /// `site.` are not `site`; the case of a Windows path does not matter; a junction or a link in the site that leads out
    /// is out.
    #[test]
    fn a_sites_addresses_stay_in_its_folder_by_component_and_once_resolved() {
        let base = std::env::temp_dir().join(format!("lf-site-confine-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let site = base.join("site");
        std::fs::create_dir_all(site.join("img")).unwrap();
        std::fs::create_dir_all(base.join("site-secret")).unwrap();
        std::fs::write(base.join("site-secret").join("key.txt"), "SECRET").unwrap();
        std::fs::write(site.join("img").join("a.png"), "x").unwrap();
        let root = full_path(&site.to_string_lossy());
        let dir = full_path(&site.join("img").to_string_lossy());
        assert!(resolve(&root, &dir, "a.png").is_some());
        assert!(resolve(&root, &dir, "/img/a.png").is_some());
        for outside in ["../../site-secret/key.txt", "/../site-secret/key.txt", "%2e%2e/%2e%2e/site-secret/key.txt", "../../site./img/a.png", "../../SITE-SECRET/key.txt"] {
            assert_eq!(resolve(&root, &dir, outside), None, "{outside}");
        }
        assert!(!lexically_within("C:\\site", "C:\\site-secret\\key.txt"));
        assert!(!lexically_within("C:\\site", "C:\\site.\\key.txt"));
        assert!(lexically_within("C:\\site", "C:\\site\\key.txt") && lexically_within("C:\\Site\\", "c:\\SITE\\Key.txt"));
        // A stream of a file of the site, a name Windows trims: not plain names, refused as `confine` refuses them.
        #[cfg(windows)]
        for odd in ["a.png:hidden", "a.png::$DATA", "a.png.", "a.png%20", "%2e%2e%5c%2e%2e%5csite-secret%5ckey.txt"] {
            assert_eq!(resolve(&root, &dir, odd), None, "{odd}");
        }
        assert_eq!(font_source(&root, &dir, &format!("file:///{}/site-secret/key.txt", base.to_string_lossy().replace('\\', "/"))), None);
        // An image named by a file: URL (VS Code's extensions' icons): the site's file, its drive in either case, escapes
        // undone; outside the site, by .. or on another host, none.
        let url = format!("file:///{}", base.to_string_lossy().replace('\\', "/"));
        let a_png = full_path(&site.join("img").join("a.png").to_string_lossy());
        assert_eq!(image_address(&root, &dir, &format!("{url}/site/img/a.png")).as_deref(), Some(&*a_png));
        let lower = format!("{}{}", &url[..8], url[8..].to_string().replacen(&url[8..9], &url[8..9].to_ascii_lowercase(), 1));
        assert_eq!(image_address(&root, &dir, &format!("{lower}/site/img/a.png")).as_deref(), Some(&*a_png), "its drive in lower case");
        assert_eq!(image_address(&root, &dir, &format!("{url}/site/img/%61.png?v=1")).as_deref(), Some(&*a_png), "escapes and query");
        for outside in [
            format!("{url}/site-secret/key.txt"),
            format!("{url}/site/../site-secret/key.txt"),
            format!("{url}/site/%2e%2e/site-secret/key.txt"),
            format!("{url}/site/img%5c..%5c..%5csite-secret%5ckey.txt"),
            format!("{url}/SITE-SECRET/key.txt"),
            format!("{url}/site./img/a.png"),
            "file://server/share/a.png".to_owned(),
            "file:////server/share/a.png".to_owned(),
            "file:///%5c%5cserver%5cshare%5ca.png".to_owned(),
            "file:///%5c%5c%3f%5cC:%5ca.png".to_owned(),
            "file:///img/a.png".to_owned(),
        ] {
            assert_eq!(image_address(&root, &dir, &outside), None, "{outside}");
        }
        // A stream of the site's file, a name Windows trims: refused as by a path.
        #[cfg(windows)]
        for odd in ["a.png:hidden", "a.png::$DATA", "a.png.", "a.png%20"] {
            assert_eq!(image_address(&root, &dir, &format!("{url}/site/img/{odd}")), None, "{odd}");
        }
        // Through a junction (no privilege needed) or a link (when the system lets this process make one).
        #[cfg(windows)]
        {
            let made = std::process::Command::new("cmd")
                .args(["/c", "mklink", "/J", &site.join("out").to_string_lossy(), &base.join("site-secret").to_string_lossy()])
                .output()
                .is_ok_and(|o| o.status.success());
            if made {
                assert_eq!(resolve(&root, &root, "out/key.txt"), None, "through a junction");
                assert_eq!(image_address(&root, &root, &format!("{url}/site/out/key.txt")), None, "a file: URL through a junction");
                assert!(!within_root(&root, &full_path(&site.join("out").join("new.txt").to_string_lossy())), "a file to be made through it");
            }
            if std::os::windows::fs::symlink_file(base.join("site-secret").join("key.txt"), site.join("link.txt")).is_ok() {
                assert_eq!(resolve(&root, &root, "link.txt"), None, "through a symbolic link");
                assert_eq!(image_address(&root, &root, &format!("{url}/site/link.txt")), None, "a file: URL through a symbolic link");
            }
        }
        // The folders a host grants: the same rule, refusing shares and device paths before any access.
        let roots = vec![std::fs::canonicalize(&site).unwrap()];
        assert!(confine(&roots, &site.join("img").join("a.png").to_string_lossy(), true).is_ok());
        for p in [r"\\attacker.example\share\x", "//attacker.example/share/x", r"\\?\C:\x", r"\\.\pipe\x", "img/a.png"] {
            assert_eq!(confine(&roots, p, true), Err("EACCES"), "{p}");
        }
        assert_eq!(confine(&roots, &base.join("site-secret").join("key.txt").to_string_lossy(), true), Err("EACCES"));
        let _ = std::fs::remove_dir_all(&base);
    }

    /// `confine` walks only below a granted folder found resolved: its names as the system gives them back, a drive
    /// written `C:` or `\\?\C:` alike. A folder written otherwise (a `..` on its way, a name not there) is walked whole
    /// as before, and a path outside it is not its.
    #[test]
    fn only_a_resolved_granted_folder_is_not_walked_again() {
        let base = std::env::temp_dir().join(format!("lf-site-resolved-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("site").join("a")).unwrap();
        let root = std::fs::canonicalize(base.join("site")).unwrap();
        let written = |p: &std::path::Path| {
            let t = p.to_string_lossy().replace('\\', "/");
            lexical_path(t.strip_prefix("//?/").unwrap_or(&t)).unwrap()
        };
        let inside = written(&root.join("a").join("b.txt"));
        assert_eq!(within_resolved_root(&root, &inside), Some(root.components().count()));
        assert_eq!(within_resolved_root(&root, &written(&base.join("elsewhere.txt"))), None);
        let roundabout = base.join("site").join("a").join("..");
        assert_eq!(within_resolved_root(&roundabout, &inside), None);
        if cfg!(windows) {
            // The same folder by other names: its drive without `\\?\`, its own name in capitals.
            assert_eq!(within_resolved_root(&written(&root), &inside), None);
            let capitals = root.parent().unwrap().join("SITE");
            assert_eq!(within_resolved_root(&capitals, &inside), None);
        }
        let missing = base.join("missing");
        assert_eq!(within_resolved_root(&missing, &written(&missing.join("x.txt"))), None);
        // What `confine` answers is the same either way.
        assert!(confine(std::slice::from_ref(&root), &inside.to_string_lossy(), false).is_ok());
        assert_eq!(confine(std::slice::from_ref(&root), &written(&base.join("elsewhere.txt")).to_string_lossy(), false), Err("EACCES"));
        let _ = std::fs::remove_dir_all(&base);
    }

    /// M1 of image-file-urls' short check: a link of the site to a share (TEST-NET-1, which never answers: a contact
    /// waits 21 s) is refused by reading the link, the share never contacted: each gate answers in well under the 10 ms a
    /// contact could not, for a symbolic link to a folder, one to a file, a junction that leads to one, a chain of
    /// links. A link to nothing is out too, not judged by its folder; a file not made yet in a plain folder still is the
    /// site's; a loop of links ends.
    #[cfg(windows)]
    #[test]
    fn a_sites_link_to_a_share_is_refused_without_contacting_it() {
        use std::os::windows::fs::{symlink_dir, symlink_file};
        use std::time::{Duration, Instant};
        for off in [
            r"\\host\share",
            "//host/share",
            r"\\?\UNC\host\share",
            r"\??\UNC\host\share",
            r"\\.\C:",
            r"\\.\pipe\x",
            r"\\?\GLOBALROOT\Device\Mup\host\share",
            r"\\?\pipe\x",
            r"\Device\Mup\host\share",
            r"\device\mup\host\share",
            r"\DosDevices\UNC\host\share",
            r"\GLOBAL??\UNC\host\share",
        ] {
            assert!(leaves_the_drive(std::path::Path::new(off)), "{off}");
        }
        // A volume by its name is a local disk (one mounted in a folder: a site under it was refused whole).
        for on in [r"C:\x", r"\\?\C:\x", r"\??\D:\x", "x", r"..\x", r"\x\y", r"\\?\Volume{1}\x", r"\??\Volume{ba9a94dc-0000-0000-0000-100000000000}\", r"\Devices\x"] {
            assert!(!leaves_the_drive(std::path::Path::new(on)), "{on}");
        }
        // Where a link leads: from the root without a drive, on the LINK's drive whatever the process's current one; a
        // drive's current folder refused; `\??\` as `\\?\`; a relative one from the link's folder.
        let at = |here: &str, target: &str| link_target(std::path::Path::new(here), std::path::Path::new(target)).map(|p| p.to_string_lossy().into_owned());
        assert_eq!(at(r"Q:\site\link", r"\folder\x").as_deref(), Ok(r"Q:\folder\x"));
        assert_eq!(at(r"Q:\site\link", "/folder/x").as_deref(), Ok(r"Q:\folder\x"));
        assert_eq!(at(r"\\?\Q:\site\link", r"\folder\x").as_deref(), Ok(r"\\?\Q:\folder\x"));
        assert_eq!(at(r"Q:\site\link", r"R:\folder\x").as_deref(), Ok(r"R:\folder\x"));
        assert_eq!(at(r"Q:\site\link", r"\??\R:\folder\x").as_deref(), Ok(r"\\?\R:\folder\x"));
        assert_eq!(at(r"Q:\site\link", r"..\x").as_deref(), Ok(r"Q:\site\..\x"));
        assert_eq!(at(r"Q:\site\link", "R:x"), Err("a link to a drive's current folder"));
        assert_eq!(at(r"Q:\site\link", "R:"), Err("a link to a drive's current folder"));
        // A root the system does not resolve holds nothing.
        assert!(!within_root(r"Q:\no-such-drive-or-folder\site", r"Q:\no-such-drive-or-folder\site\a.png"));
        let base = std::env::temp_dir().join(format!("lf-site-unc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let site = base.join("site");
        std::fs::create_dir_all(site.join("img")).unwrap();
        std::fs::write(site.join("img").join("a.png"), "x").unwrap();
        let root = full_path(&site.to_string_lossy());
        let roots = vec![std::fs::canonicalize(&site).unwrap()];
        let share = r"\\192.0.2.1\x";
        if symlink_dir(share, site.join("share")).is_err() {
            eprintln!("no symbolic link on this machine (developer mode off): skipped");
            let _ = std::fs::remove_dir_all(&base);
            return;
        }
        assert!(symlink_file(format!(r"{share}\a.png"), site.join("far.png")).is_ok());
        // A chain: a relative link to the link; a junction (made without privilege) to a folder whose link leads there.
        assert!(symlink_dir("share", site.join("again")).is_ok());
        std::fs::create_dir_all(base.join("hop")).unwrap();
        assert!(symlink_dir(share, base.join("hop").join("out")).is_ok());
        let junction = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J", &site.join("junction").to_string_lossy(), &base.join("hop").to_string_lossy()])
            .output()
            .is_ok_and(|o| o.status.success());
        assert!(junction, "a junction is made without privilege");
        // A link whose target starts at the root without a drive (what `mklink /D link \folder\x` writes), to the folder
        // whose link leads to the share; and the site itself named through a link to the share (a link above it).
        let rootless = base.join("hop").to_string_lossy().into_owned();
        let rootless = &rootless[rootless.find('\\').unwrap()..];
        assert!(symlink_dir(rootless, site.join("rooted")).is_ok(), "{rootless}");
        assert!(symlink_dir(share, base.join("up")).is_ok());
        let above = full_path(&base.join("up").join("site").to_string_lossy());
        let url = format!("file:///{}", root.replace('\\', "/"));
        let mut worst = Duration::ZERO;
        // The first call must not wait (a contact holds it 21 s, after which Windows remembers the dead share for a
        // while and answers fast); the best of three is under 10 ms (one alone may be slowed by the tests beside it).
        let mut timed = |what: &str, refused: &dyn Fn() -> bool| {
            let started = Instant::now();
            let ok = refused();
            let first = started.elapsed();
            assert!(ok, "{what}: not refused");
            assert!(first < Duration::from_secs(1), "{what}: {first:?}, a share was waited on");
            let best = (0..2).fold(first, |best, _| {
                let started = Instant::now();
                assert!(refused(), "{what}: not refused again");
                best.min(started.elapsed())
            });
            worst = worst.max(best);
            assert!(best < Duration::from_millis(10), "{what}: {best:?}, a share was waited on");
        };
        for through in ["share/a.png", "far.png", "again/a.png", "junction/out/a.png", "share", "share/deep/er/a.png", "rooted/out/a.png"] {
            let full = full_path(&combine(&root, through));
            timed(&format!("within_root {through}"), &|| !within_root(&root, &full));
            timed(&format!("resolve {through}"), &|| resolve(&root, &root, through).is_none());
            timed(&format!("image_address {through}"), &|| image_address(&root, &root, through).is_none());
            // (An image by a file: URL takes the same gate once lily/image-file-urls is there: not timed here, where
            // image_address refuses every scheme before any gate.)
            timed(&format!("font_source {through}"), &|| font_source(&root, &root, &format!("{url}/{through}")).is_none());
            timed(&format!("confine {through}"), &|| confine(&roots, &full, true) == Err("EACCES"));
            timed(&format!("no_link_off_the_drive {through}"), &|| no_link_off_the_drive(std::path::Path::new(&full)) == Err("a link to a share or a device"));
        }
        // Something made below such a link (the entry itself, not followed): refused by its folder's link.
        for below in ["share/new.txt", "junction/out/new.txt", "again/new.txt"] {
            let full = full_path(&combine(&root, below));
            timed(&format!("confine entry {below}"), &|| confine(&roots, &full, false) == Err("EACCES"));
        }
        // The link itself may be removed or renamed (nothing is opened through it): its folder is the site's.
        let link = full_path(&combine(&root, "share"));
        timed("confine the link itself", &|| confine(&roots, &link, false).is_ok());
        // The site named through a link that leads to the share: nothing under it is the site's, at once.
        timed("within_root, a link above the site", &|| !within_root(&above, &format!(r"{above}\a.png")));
        timed("resolve, a link above the site", &|| resolve(&above, &above, "a.png").is_none());
        // The same with the link as near the drive's root as this user may make one (the walk looks at every component
        // from the first under the drive: one that skipped the first few missed a link there). Removed at once.
        struct Removed(std::path::PathBuf);
        impl Drop for Removed {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir(&self.0);
            }
        }
        let ancestors: Vec<std::path::PathBuf> = base.ancestors().map(std::path::Path::to_path_buf).collect();
        let name = format!("lf-site-unc-up-{}", std::process::id());
        let high = ancestors.iter().rev().map(|a| a.join(&name)).find(|link| symlink_dir(share, link).is_ok()).map(Removed);
        if let Some(high) = &high {
            let depth = high.0.components().count() - 2;
            let high_site = full_path(&high.0.join("site").to_string_lossy());
            timed(&format!("within_root, a link {depth} names under the drive"), &|| !within_root(&high_site, &format!(r"{high_site}\a.png")));
            assert!(depth <= 4, "a link no deeper than the fourth name under the drive could be made: {}", high.0.display());
        }
        drop(high);
        eprintln!("the slowest refusal: {worst:?}");
        // The site named through a junction whose target is a volume by its name (as a volume mounted in a folder is):
        // read as before.
        let drive = &root[..2];
        let volume = std::process::Command::new("mountvol").args([&format!(r"{drive}\"), "/L"]).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
        match volume.filter(|v| v.starts_with(r"\\?\Volume{")) {
            Some(volume) => {
                let target = format!("{volume}{}", &root[3..]);
                let made = std::process::Command::new("cmd")
                    .args(["/c", "mklink", "/J", &base.join("byvolume").to_string_lossy(), &target])
                    .output()
                    .is_ok_and(|o| o.status.success());
                assert!(made, "a junction to {target}");
                let through = full_path(&base.join("byvolume").to_string_lossy());
                assert!(within_root(&through, &format!(r"{through}\img\a.png")), "a site under a volume named by its GUID");
                assert!(resolve(&through, &through, "img/a.png").is_some());
                assert!(confine(&[std::fs::canonicalize(&site).unwrap()], &format!(r"{through}\img\a.png"), true).is_ok());
            }
            None => eprintln!("no volume name for {drive}: the volume case skipped"),
        }
        // A link to nothing: there, but resolving to nothing: out (it was judged by its folder, the site).
        assert!(symlink_dir(base.join("nowhere"), site.join("dangling")).is_ok());
        assert!(!within_root(&root, &full_path(&combine(&root, "dangling/a.png"))), "below a link to nothing");
        assert!(!within_root(&root, &full_path(&combine(&root, "dangling"))), "a link to nothing");
        assert_eq!(confine(&roots, &full_path(&combine(&root, "dangling/new.txt")), false), Err("EACCES"));
        // A file not made yet in a plain folder is the site's, as before.
        assert!(within_root(&root, &full_path(&combine(&root, "img/new.png"))));
        assert!(within_root(&root, &full_path(&combine(&root, "new/deep/new.png"))));
        assert!(confine(&roots, &full_path(&combine(&root, "img/new.png")), false).is_ok());
        assert!(resolve(&root, &root, "img/a.png").is_some());
        // A local link inside the site stays the site's.
        assert!(symlink_dir("img", site.join("pictures")).is_ok());
        assert!(resolve(&root, &root, "pictures/a.png").is_some(), "a link to the site's own folder");
        // A loop of links ends.
        assert!(symlink_dir("loop2", site.join("loop1")).is_ok() && symlink_dir("loop1", site.join("loop2")).is_ok());
        assert_eq!(no_link_off_the_drive(&site.join("loop1").join("x")), Err("too many links"));
        assert!(!within_root(&root, &full_path(&combine(&root, "loop1/x"))));
        // The links removed one by one (each the link, never what it names), then the folder.
        for l in ["share", "again", "junction", "dangling", "pictures", "loop1", "loop2", "rooted"] {
            let _ = std::fs::remove_dir(site.join(l));
        }
        let _ = std::fs::remove_dir(base.join("up"));
        let _ = std::fs::remove_dir(base.join("byvolume"));
        let _ = std::fs::remove_file(site.join("far.png"));
        let _ = std::fs::remove_dir(base.join("hop").join("out"));
        let _ = std::fs::remove_dir_all(&base);
    }
}

/// Canvas (CSS Color 4 §6.2) in a dark colour scheme, as Chromium's: a window's page of a dark used scheme that paints
/// no background of its own shows on it instead of white.
pub const CANVAS_DARK: u32 = 0x1212_12FF;

/// The window LilyFrameDesktop shows the page in: the page's viewport as a box around its root (its overflow, its
/// scrollbar's width, its canvas, white when the page leaves it transparent).
pub fn viewport_root(page: &mut CompiledPage) -> Option<crate::node::NodeId> {
    viewport_root_in(page, 0xFFFFFFFF, false)
}

/// The box a compiled page fills (`LilyIframePages.Viewport`): its root in a box of the window's size that scrolls as
/// the page says (not at all with `no_scrolling`, an iframe's `scrolling="no"`), its canvas the page's background, or
/// `canvas` when it has none (white for a window, `CANVAS_DARK` when the page's scheme is dark, transparent, 0, for an
/// iframe: its parent shows through). The page keeps `canvas` (`CompiledViewport::host_canvas`): a script's change of
/// its canvas paints this node again as it is painted here (`CompiledPage::restructure`).
pub fn viewport_root_in(page: &mut CompiledPage, canvas: u32, no_scrolling: bool) -> Option<crate::node::NodeId> {
    use crate::ui::{UiDisplay, UiOverflow, UiStyle};
    let root = page.root?;
    if let Some(v) = page.viewport.as_mut() {
        (v.host_canvas, v.no_scrolling) = (canvas, no_scrolling);
    }
    let viewport = page.viewport.clone().unwrap_or_else(|| crate::compiler::CompiledViewport { host_canvas: canvas, ..Default::default() });
    let mut node = crate::node::Node::new(UiStyle {
        display: UiDisplay::Block,
        overflow: if no_scrolling { UiOverflow::Hidden } else { viewport.shown_overflow() },
        writing_mode: viewport.writing_mode,
        text_direction: viewport.text_direction,
        scrollbar_width: if no_scrolling { 0.0 } else { viewport.scrollbar_width },
        rgba: viewport.shown_canvas(),
        ..UiStyle::initial()
    });
    node.name = Some("#viewport".into());
    // One more place, not twice as many (a page kept for its states has a tree no larger than its nodes).
    page.tree.nodes.reserve_exact(1);
    let id = page.tree.add_node(node);
    page.tree.add(id, &[root]);
    Some(id)
}

/// A text file's bytes as .NET's `File.ReadAllText` reads them: its byte order mark's encoding (UTF-8, UTF-16 or
/// UTF-32, either order), UTF-8 without one; what does not decode replaced by U+FFFD.
pub fn decode_text(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        String::from_utf8_lossy(&bytes[3..]).into_owned()
    } else if bytes.starts_with(&[0xFF, 0xFE, 0, 0]) {
        utf32_text(&bytes[4..], false)
    } else if bytes.starts_with(&[0, 0, 0xFE, 0xFF]) {
        utf32_text(&bytes[4..], true)
    } else if bytes.starts_with(&[0xFF, 0xFE]) {
        utf16_text(&bytes[2..], false)
    } else if bytes.starts_with(&[0xFE, 0xFF]) {
        utf16_text(&bytes[2..], true)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

/// UTF-16 text (`big`: big-endian), an odd byte at its end a replacement character.
fn utf16_text(b: &[u8], big: bool) -> String {
    let units: Vec<u16> = b.chunks(2).map(|c| if c.len() < 2 { 0xFFFD } else if big { u16::from_be_bytes([c[0], c[1]]) } else { u16::from_le_bytes([c[0], c[1]]) }).collect();
    String::from_utf16_lossy(&units)
}

/// UTF-32 text (`big`: big-endian), an invalid code point or a cut one at its end a replacement character.
fn utf32_text(b: &[u8], big: bool) -> String {
    b.chunks(4)
        .map(|c| {
            if c.len() < 4 {
                return '\u{FFFD}';
            }
            let v = if big { u32::from_be_bytes([c[0], c[1], c[2], c[3]]) } else { u32::from_le_bytes([c[0], c[1], c[2], c[3]]) };
            char::from_u32(v).unwrap_or('\u{FFFD}')
        })
        .collect()
}

#[cfg(all(test, windows))]
mod system_faces {
    #[test]
    fn the_system_faces_found_from_their_folders_listings_are_those_found_file_by_file() {
        let listed = super::read_faces();
        let by_file = super::read_faces_checking(true);
        assert!(listed.len() > 20, "{} faces", listed.len());
        assert_eq!(listed, by_file);
        // (The time each takes, for the record: `cargo test system_faces -- --nocapture`.)
        let t = std::time::Instant::now();
        super::read_faces();
        let a = t.elapsed();
        let t = std::time::Instant::now();
        super::read_faces_checking(true);
        eprintln!("system faces: {} in {:.1} ms from listings, {:.1} ms file by file", listed.len(), a.as_secs_f64() * 1e3, t.elapsed().as_secs_f64() * 1e3);
    }
}

#[cfg(test)]
mod native_within_tests {
    use super::native_within_root;
    use std::path::{Path, PathBuf};

    /// A folder of its own for a test: `site` (with `img/a.png`), `site2` and `secret` beside it, all resolved.
    fn base(tag: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!("lf-native-within-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        for dir in ["site/img", "site2", "secret"] {
            std::fs::create_dir_all(base.join(dir)).unwrap();
        }
        std::fs::write(base.join("site").join("img").join("a.png"), "x").unwrap();
        std::fs::write(base.join("site2").join("a.png"), "SECRET").unwrap();
        std::fs::write(base.join("secret").join("key.txt"), "SECRET").unwrap();
        // Resolved, and on Windows without `\\?\` (as `video::playable` gives its paths, and `within_root` reads them).
        let base = std::fs::canonicalize(&base).unwrap();
        let shown = base.to_string_lossy();
        PathBuf::from(shown.strip_prefix(r"\\?\").unwrap_or(&shown))
    }

    /// A link to a folder: a junction on Windows (no privilege needed), a symbolic link elsewhere.
    fn folder_link(link: &Path, target: &Path) -> bool {
        #[cfg(windows)]
        {
            std::process::Command::new("cmd")
                .args(["/c", "mklink", "/J", &link.to_string_lossy(), &target.to_string_lossy()])
                .output()
                .is_ok_and(|o| o.status.success())
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(target, link).is_ok()
        }
    }

    /// A native path is inside its root by component, as the system resolves it, on every system: a file and a name to
    /// be made below it are; the root's prefix (`site2`), its parent by `..`, a link leading out, a link to nothing, a
    /// missing root are not.
    #[test]
    fn a_native_path_is_inside_its_root_by_component_on_every_system() {
        inside_by_component();
        // The same while a page is compiled or drawn, its folders asked for once.
        let _drawn = super::checking();
        inside_by_component();
    }

    /// Lazy images that come near together ask the system for the folder of their pictures once, forty thousand of them
    /// too, and keep nothing of it past the asking. (Asked for again for each, they took four times what their page took to
    /// compile.)
    #[test]
    fn lazy_images_near_together_ask_for_their_folder_once() {
        use crate::compiler::{CompileOptions, compile_dom};
        let base = base("lazy");
        let images = "<img loading=lazy src=img/a.png>".repeat(40_000);
        let page = format!("<!doctype html><html><body>{images}</body></html>");
        let options = CompileOptions {
            best_effort: true,
            states: true,
            keep_compilation: true,
            lazy_images: Some(Default::default()),
            ..super::desktop_options(800.0, 600.0)
        };
        let (options, _) = super::site_options(&base.join("site").to_string_lossy(), "index.html", options);
        let mut page = compile_dom(crate::html::parse_with(&page, false, true), options);
        let near: Vec<_> = page.dom.descendants_and_self(crate::html::DOCUMENT).into_iter().filter(|&e| page.dom[e].tag == "img").collect();
        super::checked::ASKED.set(0);
        assert_eq!(page.ask_near_images(&near), (vec![], near.clone()), "their pictures are there");
        assert!((1..=4).contains(&super::checked::ASKED.get()), "asked {} times", super::checked::ASKED.get());
        assert!(!super::checked::remembers(), "kept past the asking");
        super::checked::ASKED.set(0);
        assert_eq!(page.images_near(&near).attributes.len(), 40_000);
        assert!((1..=4).contains(&super::checked::ASKED.get()), "asked {} times to show them", super::checked::ASKED.get());
        assert!(!super::checked::remembers());
    }

    /// A change compiled in place asks the system for a file's folder once, not for each element that shows the file, and
    /// for the next change again.
    #[test]
    fn a_change_asks_for_the_folder_of_a_file_once() {
        use crate::compiler::{CompileOptions, DomChanges, compile_dom};
        let base = base("change");
        let site = base.join("site");
        let boxes: String = (0..40).map(|i| format!("<div id=b{i}>x</div>")).collect();
        let page = format!("<!doctype html><html><head><style>.on {{ background: url(img/a.png) }}</style></head><body>{boxes}</body></html>");
        let options = CompileOptions { best_effort: true, states: true, keep_compilation: true, ..super::desktop_options(800.0, 600.0) };
        let (options, _) = super::site_options(&site.to_string_lossy(), "index.html", options);
        let mut page = compile_dom(crate::html::parse_with(&page, false, true), options);
        let all: Vec<_> = page.dom.descendants_and_self(crate::html::DOCUMENT).into_iter().filter(|&e| page.dom[e].tag == "div").collect();
        assert_eq!(all.len(), 40);
        for class in ["on", "on again"] {
            let mut changes = DomChanges::default();
            for &e in &all {
                let before = page.dom[e].class_names().map(str::to_string);
                page.dom[e].attributes.retain(|(name, _)| name != "class");
                page.dom[e].attributes.push(("class".into(), class.into()));
                changes.attributes.insert(e);
                changes.note_previous(e, "class", before.as_deref());
            }
            super::checked::ASKED.set(0);
            page.restructure(&changes).expect("in place");
            assert!((1..=4).contains(&super::checked::ASKED.get()), "asked {} times", super::checked::ASKED.get());
            assert!(!super::checked::remembers(), "kept past the change");
        }
        // One that cannot be compiled in place (its root element gone) keeps nothing either.
        let root = page.dom.find(crate::html::DOCUMENT, "html").unwrap();
        page.dom.detach(root);
        let gone = DomChanges { parents: [crate::html::DOCUMENT].into_iter().collect(), ..Default::default() };
        assert!(page.restructure(&gone).is_err() && !super::checked::remembers());
        std::fs::remove_dir_all(&base).ok();
    }

    /// What is remembered while a page is compiled is that a path is inside its own site, nothing else: one that was not
    /// there is looked at again, there now as a link that leads out it is out; one of a site is not another's.
    #[test]
    fn what_is_remembered_of_a_path_lets_no_other_in() {
        let base = base("remembered");
        let (site, other) = (base.join("site"), base.join("site2"));
        let _page = super::checking();
        let (file, folder) = (site.join("img").join("late.png"), site.join("late").join("deep").join("a.png"));
        for _ in 0..2 {
            assert!(native_within_root(&site, &file) && native_within_root(&site, &folder), "to be made");
            assert!(native_within_root(&site, &site.join("img").join("a.png")));
        }
        assert!(!native_within_root(&other, &site.join("img").join("a.png")), "another site's");
        // A `..` part: refused before it is looked for, but on Windows, where the path is resolved as text first, then by the
        // system: one that comes back into the site is the site's file, one that leaves it is out.
        let back = site.join("img").join("..").join("img").join("a.png");
        assert_eq!(native_within_root(&site, &back), cfg!(windows), "back in");
        if cfg!(windows) {
            let read = std::fs::canonicalize(&back).unwrap();
            assert_eq!(read, std::fs::canonicalize(site.join("img").join("a.png")).unwrap(), "the site's file");
        }
        for (folder, file) in [("secret", "key.txt"), ("site2", "a.png")] {
            let out = site.join("img").join("..").join("..").join(folder).join(file);
            assert!(out.exists() && !native_within_root(&site, &out), "{folder} by `..`");
        }
        assert!(!native_within_root(&site, &base.join("secret").join("key.txt")), "outside");
        if folder_link(&site.join("late"), &base.join("secret")) {
            assert!(!native_within_root(&site, &folder), "its folder is a link leading out now");
            assert!(!native_within_root(&site, &site.join("late").join("key.txt")));
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(base.join("secret").join("key.txt"), &file).unwrap();
            assert!(!native_within_root(&site, &file), "it is a link leading out now");
        }
        std::fs::remove_dir_all(&base).ok();
    }

    fn inside_by_component() {
        let base = base("every");
        let site = base.join("site");
        assert!(native_within_root(&site, &site.join("img").join("a.png")));
        assert!(native_within_root(&site, &site.join("img").join("new.png")), "a file to be made");
        assert!(native_within_root(&site, &site.join("new").join("deep").join("new.png")), "below a folder to be made");
        assert!(native_within_root(&site, &site), "the root itself (a caller refuses it as a file)");
        assert!(!native_within_root(&site, &base.join("site2").join("a.png")), "the root's name as a prefix");
        assert!(!native_within_root(&site, &base.join("site2")), "the root's name as a prefix, a folder");
        assert!(!native_within_root(&site, &site.join("..").join("secret").join("key.txt")), "out by ..");
        assert!(!native_within_root(&site, &site.join("..").join("site2").join("a.png")), "out by .. to the prefix's folder");
        assert!(!native_within_root(&site, &base.join("secret").join("key.txt")), "another folder");
        assert!(!native_within_root(&base.join("missing"), &base.join("missing").join("a.png")), "a root that is not there");
        if folder_link(&site.join("out"), &base.join("secret")) {
            assert!(!native_within_root(&site, &site.join("out").join("key.txt")), "through a link leading out");
            assert!(!native_within_root(&site, &site.join("out").join("new.txt")), "a file to be made through it");
            assert!(!native_within_root(&site, &site.join("out")), "the link itself");
        }
        if folder_link(&site.join("dangling"), &base.join("no-such-folder")) {
            assert!(!native_within_root(&site, &site.join("dangling").join("a.png")), "below a link to nothing");
        }
        #[cfg(unix)]
        {
            let (out, slash) = (site.join("img").join("key.png"), site.join("img").join("key.png/"));
            std::os::unix::fs::symlink(base.join("secret").join("key.txt"), &out).unwrap();
            assert!(!native_within_root(&site, &out) && !native_within_root(&site, &slash), "a file that is a link leading out");
            std::os::unix::fs::symlink(site.join("img").join("a.png"), site.join("img").join("b.png")).unwrap();
            assert!(native_within_root(&site, &site.join("img").join("b.png")), "one that is a link to a file of the site");
            let folder = site.join("img").join("folder.png");
            std::os::unix::fs::symlink(base.join("secret"), &folder).unwrap();
            assert!(!native_within_root(&site, &site.join("img").join("folder.png/")), "a folder's link leading out, named with a /");
        }
        // A link inside the site to the site's own folder: still the site's.
        if folder_link(&site.join("again"), &site.join("img")) {
            assert!(native_within_root(&site, &site.join("again").join("a.png")), "a link that stays inside");
        }
        std::fs::remove_dir_all(&base).ok();
    }

    /// Off Windows: no `\` is a separator (a name may hold one), no `..` at all, even one that stays inside (judged
    /// by the folder before it, `site/missing/../../x` was the site's), no relative path, and case is the file's own.
    #[cfg(unix)]
    #[test]
    fn off_windows_a_native_path_is_read_as_the_system_reads_it() {
        read_as_the_system_reads_it();
        let _drawn = super::checking();
        read_as_the_system_reads_it();
    }

    #[cfg(unix)]
    fn read_as_the_system_reads_it() {
        let base = base("unix");
        let site = base.join("site");
        // `base/x\..\site/a.png` is a folder of `base` named `x\..\site`: read with `\` as a separator, it was the site's.
        let odd = base.join(r"x\..\site");
        std::fs::create_dir_all(&odd).unwrap();
        std::fs::write(odd.join("a.png"), "SECRET").unwrap();
        std::fs::write(site.join("a.png"), "x").unwrap();
        assert!(!native_within_root(&site, &odd.join("a.png")), "a name holding backslashes");
        let odd_name = site.join(r"..\..\secret").join("key.txt");
        assert!(native_within_root(&site, &odd_name), r"a name holding ..\ is a name of the site");
        assert!(!native_within_root(&site, &site.join("img").join("..").join("a.png")), "a .. that stays inside");
        let after_missing = site.join("missing").join("..").join("..").join("secret").join("key.txt");
        assert!(!native_within_root(&site, &after_missing), "a .. after a missing name");
        assert!(!native_within_root(&site, Path::new("img/a.png")), "a relative path");
        assert!(!native_within_root(Path::new("site"), &site.join("img").join("a.png")), "a relative root");
        let here = std::env::current_dir().unwrap();
        assert!(!native_within_root(Path::new("."), &here.join("Cargo.toml")), "a relative root, though it resolves");
        // Another case: another folder on Linux (on macOS, by default, the same one).
        if cfg!(target_os = "linux") {
            std::fs::create_dir_all(base.join("Site").join("img")).unwrap();
            std::fs::write(base.join("Site").join("img").join("a.png"), "SECRET").unwrap();
            assert!(!native_within_root(&site, &base.join("Site").join("img").join("a.png")), "Site beside site");
            assert!(!native_within_root(&site, &base.join("Site").join("img").join("new.png")), "a file to be made in Site");
        }
        std::fs::remove_dir_all(&base).ok();
    }

    #[test]
    fn a_pictures_head_is_read_again_once_its_file_changed() {
        let path = std::env::temp_dir().join(format!("lilyframe-head-{}.jpg", std::process::id()));
        let at = path.to_str().unwrap();
        let of = |last: u8, more: usize| [&[0xFF, 0xD8, 0xFF, 0xC0, 0, 17][..], &[last; 15], &vec![last; more]].concat();
        for (last, more) in [(1, 9000), (1, 9000), (2, 9001), (3, 20), (4, 21)] {
            std::fs::write(&path, of(last, more)).unwrap();
            for _ in 0..2 {
                let (head, length) = super::read_image_head(at, 65536).unwrap();
                assert!(length as usize == 21 + more && head.len() == (21 + more).min(4096) && head.ends_with(&[last]), "{last}");
                assert_eq!(super::read_image_head(at, 10).unwrap().0, head[..10]);
            }
        }
        std::fs::remove_file(&path).unwrap();
        assert!(super::read_image_head(at, 65536).is_none());
    }

    #[test]
    fn a_jpegs_first_bytes_are_enough_when_they_say_its_frame() {
        let segment = |marker: u8, body: usize| [&[0xFF, marker][..], &(body as u16 + 2).to_be_bytes(), &vec![0; body]].concat();
        let file = |exif: usize| [vec![0xFF, 0xD8], segment(0xE1, exif), segment(0xC0, 15), vec![7; 200_000]].concat();
        // (Its frame header whole in them, cut by their end, past them: read as far as was asked.)
        for (exif, read) in [(100, 4096), (4096 - 2 - 4 - 19, 4096), (4096 - 2 - 4 - 18, 65536), (30_000, 65536)] {
            let bytes = file(exif);
            let head = super::image_head(&mut &bytes[..], 65536).unwrap();
            assert!(head.len() == read && bytes.starts_with(&head), "{exif}: {}", head.len());
        }
        assert_eq!(super::image_head(&mut &file(100)[..50], 65536).unwrap().len(), 50);
        assert_eq!(super::image_head(&mut &file(30_000)[..], 20_000).unwrap().len(), 20_000);
        assert_eq!(super::image_head(&mut &[b"\x89PNG\r\n\x1a\n".as_slice(), &[0; 9000]].concat()[..], 65536).unwrap().len(), 9008);
    }

    /// On Windows a native path is in Windows' form already: case folded, as the system folds it.
    #[cfg(windows)]
    #[test]
    fn on_windows_case_is_folded() {
        let base = base("windows");
        let site = base.join("site");
        let upper = PathBuf::from(site.to_string_lossy().to_uppercase()).join("IMG").join("A.PNG");
        assert!(native_within_root(&site, &upper));
        assert!(!native_within_root(&site, &PathBuf::from(format!("{}2", site.to_string_lossy().to_uppercase())).join("a.png")));
        std::fs::remove_dir_all(&base).ok();
    }
}
