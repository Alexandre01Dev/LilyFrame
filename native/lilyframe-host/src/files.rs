//! The local files a page's scripts may use through the DOM's `lilyframe.fs` (an application such as VsCompiled opens
//! and edits the user's folders with it) and `fetch` of `file:` URLs. Only a world the host granted the `fs` capability
//! (`grants.rs`: `--grant fs=<folder>`, an approved application's manifest) is given them, and only in the folders
//! granted (`in_scope`): never because the page was compiled from a folder of this computer.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (chunk[0] as u32) << 16 | (*chunk.get(1).unwrap_or(&0) as u32) << 8 | *chunk.get(2).unwrap_or(&0) as u32;
        out.push(ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(ALPHABET[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { ALPHABET[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { ALPHABET[n as usize & 63] as char } else { '=' });
    }
    out
}

/// What each character of base64 stands for, of the addresses' alphabet too; 0xFF for any other.
const SIXTETS: [u8; 256] = {
    let (mut table, mut i) = ([0xFF; 256], 0);
    while i < 64 {
        table[ALPHABET[i] as usize] = i as u8;
        i += 1;
    }
    table[b'-' as usize] = 62;
    table[b'_' as usize] = 63;
    table
};

pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3 + 3);
    let (mut acc, mut bits) = (0u32, 0u32);
    let mut rest = text.as_bytes();
    loop {
        // (Between two groups of four: as many whole ones as follow, at once.)
        while bits == 0
            && let Some((four, after)) = rest.split_first_chunk::<4>()
        {
            let v = four.map(|c| SIXTETS[c as usize]);
            if (v[0] | v[1] | v[2] | v[3]) > 63 {
                break;
            }
            out.extend_from_slice(&[v[0] << 2 | v[1] >> 4, v[1] << 4 | v[2] >> 2, v[2] << 6 | v[3]]);
            rest = after;
        }
        let Some((&c, after)) = rest.split_first() else { break };
        rest = after;
        let v = match c {
            b'=' | b'\r' | b'\n' | b' ' => continue,
            _ => SIXTETS[c as usize],
        };
        if v > 63 {
            return None;
        }
        acc = acc << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

/// A path from a page: a `file:` URL or a path of this computer's.
/// The file `path` names when it is in the site `root`'s folder or below: its `..` taken as written (the site's own
/// links trusted, as its author laid them out), compared without case; None for any other (another folder, a folder
/// whose name only starts like the site's, another drive, a share, a device path). Windows' form, as `full_path`.
/// (The compiler's one rule of confinement, `site::within_root`: by component, and once links and junctions are resolved.)
pub fn inside_site(root: &str, path: &str) -> Option<String> {
    inside_site_granted(root, path, &[])
}

/// As `inside_site`, a link or a junction of the site that leads out of it followed only into a folder the host granted
/// (`fs`, the user's decision: a site laid out with junctions, as VsCompiled's `extensions`), never elsewhere.
pub fn inside_site_granted(root: &str, path: &str, granted: &[PathBuf]) -> Option<String> {
    let path = path.trim();
    if path.starts_with("\\\\") || path.starts_with("//") || path.is_empty() {
        return None;
    }
    let full = lilyframe_compiler::site::full_path(path);
    // (A root that is no site's folder holds nothing: `.`, empty or `\\` was the drive's root to what follows. The
    // host-live check's N1: `within_site`, `site_page` and `page_of_site` come through here.)
    let root = site_root(root)?;
    let below = full.trim_end_matches('\\').len() > root.trim_end_matches('\\').len();
    if !below || !lilyframe_compiler::site::lexically_within(&root, &full) {
        return None;
    }
    let resolved_inside = lilyframe_compiler::site::within_root(&root, &full)
        || (!granted.is_empty() && lilyframe_compiler::site::confine(granted, &full, true).is_ok_and(|p| !protected(&p)));
    resolved_inside.then_some(full)
}

/// Whether a font file a bundle names (`C:\Windows\Fonts\cambria.ttc#0`; elsewhere `/System/Library/Fonts/x.ttc#0`) may
/// be read on this machine: an absolute path on a local disk, closed by default. On Windows only a drive letter, a
/// colon and a separator, then no other colon (an alternate stream), on a drive the system says is a fixed, removable,
/// optical or RAM disk (a network drive mapped to a letter is a share: `GetDriveTypeW`, which reads the local table of
/// drives and contacts no server). Elsewhere one `/` first, not two. Refused: a share (`\\server\share`, `//server`),
/// the NT and device prefixes in every spelling (`\??\`, `\\?\`, `\\.\`, `\??\UNC\`, with `/` or `\`), a relative or
/// drive-relative path (`fonts\x.ttf`, `C:x.ttf`), a NUL, a `..` part, an empty name. The audit of cambria-collection's
/// B4: the filter refused only what began with `//`, and `\??\C:\Windows\win.ini` was read by `std::fs::read`; a
/// `\??\UNC\server\share\x.ttf` from a bundle reached the network, as N1 of the video's counter-check meant to prevent.
pub fn local_font_file(name: &str) -> bool {
    // (Its face's index, "#0", is no part of the file.)
    let path = name.rsplit_once('#').filter(|(_, i)| !i.is_empty() && i.bytes().all(|b| b.is_ascii_digit())).map_or(name, |(p, _)| p);
    if path.is_empty() || path.contains('\0') || path.split(['\\', '/']).any(|part| part == "..") {
        return false;
    }
    let b = path.as_bytes();
    let drive = b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'\\' || b[2] == b'/') && !path[2..].contains(':');
    if cfg!(windows) {
        drive && local_drive(b[0])
    } else {
        b[0] == b'/' && b.get(1) != Some(&b'/') && !path.contains('\\')
    }
}

/// Whether a drive letter is a local disk (fixed, removable, optical, RAM), as the system's table of drives says.
#[cfg(windows)]
pub fn local_drive(letter: u8) -> bool {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDriveTypeW(root: *const u16) -> u32;
    }
    let root = [u16::from(letter.to_ascii_uppercase()), u16::from(b':'), u16::from(b'\\'), 0];
    // SAFETY: a NUL-terminated root name, read for the call only.
    local_drive_type(unsafe { GetDriveTypeW(root.as_ptr()) })
}

#[cfg(not(windows))]
pub fn local_drive(_: u8) -> bool {
    false
}

/// Whether a drive of this type (`GetDriveTypeW`'s answer) is a local disk: 2 removable, 3 fixed, 5 optical, 6 RAM.
/// Refused: 0 unknown, 1 no such root, 4 remote (a network drive mapped to a letter is a share), anything else.
pub fn local_drive_type(kind: u32) -> bool {
    matches!(kind, 2 | 3 | 5 | 6)
}

/// A name a page or a bundle gave, as said on the host's stderr: its control characters (a line break that would forge
/// a line, a terminal's escape sequence) escaped, and no longer than 300 characters. The audit of cambria-collection's
/// B2: a face named `a.ttc#1`, a line break, `ESC[2J` and a forged line came out as they were.
pub fn printable(name: &str) -> String {
    let mut out: String = name.chars().take(300).flat_map(|c| if c.is_control() { c.escape_debug().collect::<Vec<_>>() } else { vec![c] }).collect();
    if name.chars().nth(300).is_some() {
        out.push('…');
    }
    out
}

/// A site's folder as the root its files are confined to, whole (`full_path`): an absolute folder below a drive
/// (`C:\\site`; elsewhere, below `/`). None for anything else: a relative folder (`.`, which `full_path` makes the
/// drive's root: a bundle opened by its file name alone had the whole drive as its site, the host-live audit's R1), a
/// folder without its drive (`\\site`), a drive alone or its root (`C:`, `C:\\`), a share or a device path.
pub fn site_root(root: &str) -> Option<String> {
    lilyframe_compiler::site::site_root(root)
}

/// Whether `page`, as a host names a site's page to open (`index.html`, `docs/a.html?x#y`), is a file of the site in
/// `folder`: relative, without `..`, without a colon in a name (a drive, an alternate data stream), and inside the
/// folder once links and junctions are resolved (`inside_site`). What `lfh_view_open_site` opens (the host-live audit's
/// M1: `../x.html`, an absolute page, a stream or a junction of the site leading out of it opened what they named).
pub fn page_of_site(folder: &str, page: &str) -> bool {
    let path = page.split(['?', '#']).next().unwrap_or("");
    if path.is_empty() || path.starts_with(['/', '\\']) || path.split(['/', '\\']).any(|p| p == ".." || p.contains(':')) {
        return false;
    }
    let full = format!("{}/{}", folder.trim_end_matches(['/', '\\']), path);
    inside_site(folder, &full).is_some()
}

/// The site's file a page's address names (`file:///C:/site/x.json`, or a path), as `inside_site`: None for any
/// address outside the site `root`.
pub fn within_site(root: &str, address: &str) -> Option<String> {
    within_site_granted(root, address, &[])
}

/// As `within_site`, its links followed into the granted folders only (`inside_site_granted`).
pub fn within_site_granted(root: &str, address: &str, granted: &[PathBuf]) -> Option<String> {
    let rest = match address.trim().strip_prefix("file:") {
        // file:///C:/x and file:/C:/x are this machine's; file://server/share is a share. Off Windows file:///tmp/x is
        // the absolute /tmp/x (its `/` given back), as file:/tmp/x and file:////tmp/x (what `file:///` and a Unix path
        // make) are.
        Some(rest) => {
            let local = rest.strip_prefix("//").map_or(Some(rest), |r| r.strip_prefix('/'))?;
            if cfg!(windows) || local.starts_with('/') || !rest.starts_with("//") {
                local.to_owned()
            } else {
                format!("/{local}")
            }
        }
        // (An application's own scheme, when the window is an Electron app's: its main process says which file.)
        None if address.contains("://") => return lilyframe_compiler::site::scheme_file(address),
        None => address.to_owned(),
    };
    let rest = rest.split(['?', '#']).next().unwrap_or("");
    let path = lilyframe_compiler::site::unescape(rest);
    let path = path.strip_prefix('/').filter(|p| p.as_bytes().get(1) == Some(&b':')).unwrap_or(&path);
    // Off Windows an absolute path only (`/tmp/x`, or the compiler's `\tmp\x`): `full_path` would root a relative one
    // (`tmp/site/x` as `\tmp\site\x`). On Windows one without its drive is outside every site already.
    if !cfg!(windows) && !path.starts_with(['/', '\\']) {
        return None;
    }
    inside_site_granted(root, path, granted).or_else(|| from_site_root(root, path))
}

/// The site's file a path from the root names (`/assets/a.js`, which a page's address makes `file:///assets/a.js`, on Windows
/// `file:///C:/assets/a.js`): the site's folder is its root, as it is for a page's style sheets and scripts
/// (`site::resolve`). A file that is there only, and confined as any other.
pub fn from_site_root(root: &str, path: &str) -> Option<String> {
    let path = if path.as_bytes().get(1) == Some(&b':') { &path[2..] } else { path };
    let below = path.strip_prefix(['/', '\\']).filter(|p| !p.starts_with(['/', '\\']))?;
    let full = inside_site(root, &format!("{}/{below}", site_root(root)?.trim_end_matches('\\')))?;
    Path::new(&*lilyframe_compiler::site::os_path(&full)).is_file().then_some(full)
}

/// The page of the site `root` an address names (`file:///C:/site/sub/b.html`), as a host opens a page of it: relative
/// to its folder (`sub/b.html`), when it is the site's by `within_site` (`..` however it is written, a junction leading
/// out, an alternate stream: refused); None for any other. Where a page navigates to (FrogLight opens it in its place):
/// the audit of 2026-11-25 found `..%2f` and a junction passing a prefix of text there.
pub fn site_page(root: &str, address: &str) -> Option<String> {
    let file = within_site(root, address)?;
    let root = lilyframe_compiler::site::full_path(root);
    // (A file outside the site, as an application's own scheme may name, is no page of it.)
    let page = file.strip_prefix(root.trim_end_matches('\\'))?;
    if !page.is_empty() && !page.starts_with('\\') {
        return None;
    }
    let page = page.trim_start_matches('\\');
    (!page.is_empty()).then(|| page.replace('\\', "/"))
}

pub fn path_of(text: &str) -> PathBuf {
    let text = text.trim();
    let Some(rest) = text.strip_prefix("file://") else { return PathBuf::from(text) };
    let rest = rest.split(['?', '#']).next().unwrap_or("");
    let decoded = percent_decode(rest);
    // file:///C:/x -> C:/x ; file://server/share -> \\server\share
    let path = match decoded.strip_prefix('/') {
        Some(p) if p.len() >= 2 && p.as_bytes()[1] == b':' => p.to_string(),
        // (Off Windows, file:////tmp/x is `file:///` before a Unix path: /tmp/x, as `within_site_granted` has it.)
        Some(p) if !cfg!(windows) && p.starts_with('/') => p.to_string(),
        Some(p) => format!("/{p}"),
        None => format!("//{decoded}"),
    };
    PathBuf::from(path)
}

fn percent_decode(text: &str) -> String {
    let b = text.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Some(v) = text.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The error a page sees, as Node names them (what VS Code's file service maps).
fn code(e: &std::io::Error) -> &'static str {
    use std::io::ErrorKind::*;
    match e.kind() {
        NotFound => "ENOENT",
        AlreadyExists => "EEXIST",
        PermissionDenied => "EACCES",
        DirectoryNotEmpty => "ENOTEMPTY",
        IsADirectory => "EISDIR",
        NotADirectory => "ENOTDIR",
        _ => "EIO",
    }
}

fn error(e: std::io::Error) -> String {
    format!("{{\"e\":\"{}\"}}", code(&e))
}

fn millis(t: std::io::Result<std::time::SystemTime>) -> u128 {
    t.ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis())
}

/// `fs.stat`: {"type": 1 file, 2 folder (64 more for a link), "size", "mtime", "ctime"} or {"e": code}.
fn stat(path: &Path) -> String {
    let own = fs::symlink_metadata(path);
    let link = own.as_ref().is_ok_and(|m| m.file_type().is_symlink());
    // (A name that is no reparse point at all is what it names: its own metadata, without the system's second look.)
    let named = match own {
        Ok(m) if no_reparse_point(&m) => Ok(m),
        _ => fs::metadata(path),
    };
    match named {
        Ok(m) => format!(
            "{{\"type\":{},\"size\":{},\"mtime\":{},\"ctime\":{}}}",
            (if m.is_dir() { 2 } else { 1 }) | if link { 64 } else { 0 },
            m.len(),
            millis(m.modified()),
            millis(m.created())
        ),
        Err(e) => error(e),
    }
}

/// Whether a name's own metadata is no link nor any other reparse point (a cloud file's placeholder, a mount point).
fn no_reparse_point(m: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
    }
    #[cfg(not(windows))]
    {
        !m.file_type().is_symlink()
    }
}

/// A folder as the system names it, kept for the process: `protected_folders` and `program_folders` are asked at every
/// `fs.*` call, and resolved again each time they took half a millisecond of it. One that is there: `canonicalize`'s;
/// one not there yet: its deepest folder that is, resolved, and the names below it as written (`resolve_deepest`: what
/// makes it later makes it there). As written, and asked again next time, when neither resolves.
pub fn resolved_folder(path: &Path) -> PathBuf {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static FOUND: OnceLock<Mutex<HashMap<PathBuf, PathBuf>>> = OnceLock::new();
    let found = FOUND.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(known) = found.lock().ok().and_then(|f| f.get(path).cloned()) {
        return known;
    }
    match fs::canonicalize(path).ok().or_else(|| lilyframe_compiler::site::resolve_deepest(path)) {
        Some(resolved) => {
            if let Ok(mut f) = found.lock() {
                f.insert(path.to_path_buf(), resolved.clone());
            }
            resolved
        }
        None => path.to_path_buf(),
    }
}

/// `fs.readdir`: [[name, type], ...] or {"e": code}.
fn readdir(path: &Path) -> String {
    match fs::read_dir(path) {
        Ok(entries) => {
            let mut out = Vec::new();
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                let kind = match entry.file_type() {
                    Ok(t) if t.is_dir() => 2,
                    Ok(t) if t.is_symlink() => {
                        64 | if fs::metadata(entry.path()).map(|m| m.is_dir()).unwrap_or(false) { 2 } else { 1 }
                    }
                    _ => 1,
                };
                out.push(format!("[{},{kind}]", crate::json::quote(&name)));
            }
            format!("[{}]", out.join(","))
        }
        Err(e) => error(e),
    }
}

/// What a page's path (a `file:` URL or a path) names inside the granted folders `roots`, or why not (`EACCES`): the
/// compiler's one rule of confinement (`site::confine`, shared with the site's own addresses): shares and device paths
/// refused before any access, `..` taken as the system takes it, links, junctions and short names resolved, compared
/// by component. `follow`: the operation reads or writes through a link (its target must be inside too).
/// Never inside a folder that is LilyFrame's own (`protected_folders`), whatever was granted around it.
pub fn in_scope(roots: &[PathBuf], text: &str, follow: bool) -> Result<PathBuf, &'static str> {
    let path = lilyframe_compiler::site::confine(roots, &path_of(text).to_string_lossy(), follow)?;
    if protected(&path) {
        return Err("EACCES");
    }
    Ok(path)
}

/// The folders of LilyFrame's own on this computer, which no grant reaches (a grant of the user's whole folder
/// included): the JS bridge's private folder (its code cache and the key that seals it, FrogLight's start-up snapshots:
/// the bridge's `private_dir.rs`, `code_cache::dir`'s rule, `LFJS_CODE_CACHE` and `LILYFRAME_CACHE` in its place) and
/// the user's decisions on what applications may do (`approvals.rs`) and the folders they chose in an app's dialogs
/// (`remembered.rs`). A page that could write there would run code of its own at the next start, or grant itself
/// capabilities or folders. LilyFrame's usual folders are protected whatever
/// `LILYFRAME_CACHE` says (the counter-check 2 of 2026-11-25, R3-bis: with it set, the user's decisions, which stay in
/// `%LOCALAPPDATA%\LilyFrame` or `~/.local/share/lilyframe`, were in reach), and so is the folder of the decisions' file
/// as `approvals.rs` finds it.
pub fn protected_folders() -> Vec<PathBuf> {
    let variable = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    let mut out = Vec::new();
    if let Some(root) = variable("LILYFRAME_CACHE") {
        out.push(PathBuf::from(root));
    }
    if let Some(local) = variable("LOCALAPPDATA") {
        out.push(Path::new(&local).join("LilyFrame"));
    }
    if let Some(home) = variable("HOME").or_else(|| variable("USERPROFILE")) {
        out.push(Path::new(&home).join(".cache").join("lilyframe"));
        out.push(Path::new(&home).join(".local").join("share").join("lilyframe"));
    }
    if let Some(dir) = crate::approvals::file().and_then(|f| f.parent().map(Path::to_path_buf)) {
        out.push(dir);
    }
    if let Some(v) = variable("LFJS_CODE_CACHE").filter(|v| v != "0" && v != "1") {
        out.push(PathBuf::from(v));
    }
    if let Some(p) = variable("LILYFRAME_APPROVALS")
        && let Some(dir) = Path::new(&p).parent()
    {
        out.push(dir.to_path_buf());
    }
    // (The folders the user chose, granted again at the app's next start: a page writing there would grant itself any.)
    if let Some(dir) = crate::remembered::file().and_then(|f| f.parent().map(Path::to_path_buf)) {
        out.push(dir);
    }
    if let Some(data) = variable("XDG_DATA_HOME") {
        out.push(Path::new(&data).join("lilyframe"));
    }
    // As the system names them (links resolved), resolved once a process (`resolved_folder`).
    out.iter().map(|p| resolved_folder(p)).collect()
}

/// Whether a resolved path is in one of LilyFrame's own folders (or is one), however either is written
/// (`site::refused_within`).
pub fn protected(path: &Path) -> bool {
    lilyframe_compiler::site::refused_within(&protected_folders(), path)
}

/// Whether `path` is one of the granted folders itself.
fn same(root: &Path, path: &Path) -> bool {
    lilyframe_compiler::site::components_within(root, path) && root.components().count() == path.components().count()
}


/// The answer of an operation refused for its path.
fn refused(code: &str) -> String {
    format!("{{\"e\":\"{code}\"}}")
}

/// The folders FrogLight runs from and loads its libraries from (its executable's, `FROG_JSBRIDGE`'s and
/// `FROG_WEBVIEW`'s), as the system names them: what a page changing them would run at the next start.
pub fn program_folders() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        out.push(dir);
    }
    for v in ["FROG_JSBRIDGE", "FROG_WEBVIEW"] {
        if let Some(dir) = std::env::var_os(v).filter(|p| !p.is_empty()).and_then(|p| Path::new(&p).parent().map(Path::to_path_buf)) {
            out.push(dir);
        }
    }
    out.extend(crate::plugins::folders());
    out.iter().map(|p| resolved_folder(p)).collect()
}

/// Whether a resolved path is loaded as code the next time the application starts, which no `fs` grant changes (the
/// counter-check of 2026-11-25, R2 and R3: a page granted files only rewrote what would then run with more): the
/// folders `code` (the application's site), FrogLight's own (`program_folders`), a project's packages (a `.frog`
/// folder) and its manifest (`froglet.fletproj`), and any native library (`.dll`, `.so`, `.dylib`).
pub fn loaded_as_code(path: &Path, code: &[PathBuf]) -> bool {
    let lower = |s: &std::ffi::OsStr| s.to_string_lossy().to_ascii_lowercase();
    if path.components().any(|c| lower(c.as_os_str()) == ".frog") {
        return true;
    }
    if let Some(name) = path.file_name().map(lower) {
        let library = [".dll", ".so", ".dylib"].iter().any(|e| name.ends_with(e)) || name.contains(".so.");
        if library || name == "froglet.fletproj" {
            return true;
        }
    }
    lilyframe_compiler::site::refused_within(code.iter().chain(program_folders().iter()), path)
}

/// Where `fs.*` goes: the folders it reads (all those granted), those it changes (`fs`'s, not `fs-read`'s), and the
/// folders of the application's code (`loaded_as_code`), read but never changed.
pub struct FsScope<'a> {
    pub read: &'a [PathBuf],
    pub write: &'a [PathBuf],
    pub code: &'a [PathBuf],
}

impl FsScope<'_> {
    /// Whether a resolved path in the folders granted for changes may change: not in one granted read-only (one inside
    /// a folder granted for changes stays read-only), not loaded as code.
    fn may_change(&self, path: &Path) -> bool {
        let read_only = self.read.iter().filter(|r| !self.write.iter().any(|w| same(w, r)));
        !lilyframe_compiler::site::refused_within(read_only, path) && !loaded_as_code(path, self.code)
    }
}

/// A file operation (`fs.*`) in the granted folders `roots` (`in_scope`), all of them read and changed: its answer as
/// JSON; a path outside them is `{"e":"EACCES"}`, before anything touches it.
pub fn operate(roots: &[PathBuf], op: &str, arg: &str) -> Option<String> {
    operate_in(&FsScope { read: roots, write: roots, code: &[] }, op, arg)
}

/// How long an answer about a folder the page may only read is kept (`kept_answer`).
const KEPT_FOR: std::time::Duration = std::time::Duration::from_secs(5);
/// The most the kept answers hold, their text's bytes; and the most one of them may.
const KEPT_BYTES: usize = 32 << 20;
const KEPT_ONE: usize = 4 << 20;

/// The answers kept: (the scope's mark, the operation, its argument) -> (the answer, when it was found).
struct Kept {
    answers: std::collections::HashMap<(u64, String, String), (Option<String>, std::time::Instant)>,
    bytes: usize,
}

/// The kept answers, the process's (each test thread its own: a test that changes files would forget another's).
fn with_kept<R>(f: impl FnOnce(&mut Kept) -> R) -> R {
    #[cfg(not(test))]
    {
        static KEPT: std::sync::LazyLock<std::sync::Mutex<Kept>> =
            std::sync::LazyLock::new(|| std::sync::Mutex::new(Kept { answers: std::collections::HashMap::new(), bytes: 0 }));
        f(&mut KEPT.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
    }
    #[cfg(test)]
    {
        thread_local! {
            static KEPT: std::cell::RefCell<Kept> = std::cell::RefCell::new(Kept { answers: std::collections::HashMap::new(), bytes: 0 });
        }
        KEPT.with_borrow_mut(f)
    }
}

/// What marks a scope among the kept answers: its folders, so that one page's answers never reach a page granted less.
fn scope_mark(scope: &FsScope) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (scope.read, scope.write, scope.code).hash(&mut h);
    h.finish()
}

/// Whether the answer to `arg` may be kept: a path written inside a folder the page may only read (granted `fs-read`
/// and not `fs`, or its own code), with no `.` nor `..` on its way. The page changes nothing there, so it never reads
/// back an answer older than its own change; another program's change is seen within `KEPT_FOR`.
fn keepable(scope: &FsScope, arg: &str) -> bool {
    use std::path::Component;
    let path = path_of(arg);
    if path.components().any(|c| matches!(c, Component::CurDir | Component::ParentDir)) {
        return false;
    }
    let read_only = scope.read.iter().filter(|r| !scope.write.iter().any(|w| same(w, r)));
    read_only.chain(scope.code.iter()).any(|r| lilyframe_compiler::site::written_within(r, &path))
}

/// Every kept answer forgotten: anything the page changes, anywhere (a folder it may change can hold one it may only
/// read, or be where a link in it leads).
pub fn forget_answers() {
    with_kept(|k| {
        k.answers.clear();
        k.bytes = 0;
    });
}

/// A file operation (`fs.*`) in `scope`: what it reads in `scope.read`, what it changes in `scope.write` and never in a
/// folder read-only or loaded as code (`EACCES`, before anything touches it). `fs.stat`, `fs.read` and `fs.readdir` of a
/// folder the page may only read are answered from what was found there in the last `KEPT_FOR` (`keepable`): a page's
/// start asks the same files again and again (VS Code's workbench, its 80 builtin extensions' manifests eight times),
/// each answer checked and read from the disk again, a millisecond each.
pub fn operate_in(scope: &FsScope, op: &str, arg: &str) -> Option<String> {
    if !matches!(op, "fs.stat" | "fs.read" | "fs.readdir") {
        let answer = answer_in(scope, op, arg);
        if !matches!(op, "fs.available" | "fs.home") {
            forget_answers();
        }
        return answer;
    }
    if !keepable(scope, arg) {
        return answer_in(scope, op, arg);
    }
    let key = (scope_mark(scope), op.to_owned(), arg.to_owned());
    let known = with_kept(|k| k.answers.get(&key).filter(|(_, at)| at.elapsed() < KEPT_FOR).map(|(answer, _)| answer.clone()));
    if let Some(answer) = known {
        return answer;
    }
    let answer = answer_in(scope, op, arg);
    let size = answer.as_ref().map_or(0, String::len) + arg.len();
    if size <= KEPT_ONE {
        with_kept(|k| {
            if k.bytes + size > KEPT_BYTES {
                k.answers.retain(|_, (_, at)| at.elapsed() < KEPT_FOR);
                k.bytes = k.answers.iter().map(|((_, _, a), (v, _))| a.len() + v.as_ref().map_or(0, String::len)).sum();
            }
            if k.bytes + size <= KEPT_BYTES {
                if let Some((old, _)) = k.answers.insert(key, (answer.clone(), std::time::Instant::now())) {
                    k.bytes -= old.map_or(0, |o| o.len()) + arg.len();
                }
                k.bytes += size;
            }
        });
    }
    answer
}

/// `operate_in`'s answer, found now.
fn answer_in(scope: &FsScope, op: &str, arg: &str) -> Option<String> {
    let roots = scope.read;
    let args = || crate::json::parse(arg);
    let text = |j: &crate::json::Json, i: usize| j.array().get(i).and_then(|v| v.str()).map(str::to_owned);
    let flag = |j: &crate::json::Json, i: usize| j.array().get(i).and_then(|v| v.boolean()).unwrap_or(false);
    let done = |r: std::io::Result<()>| Some(r.map(|_| "{}".to_string()).unwrap_or_else(error));
    macro_rules! scoped {
        ($text:expr, $follow:expr) => {
            match in_scope(roots, &$text, $follow) {
                Ok(p) => p,
                Err(code) => return Some(refused(code)),
            }
        };
    }
    // A path the operation changes.
    macro_rules! changed {
        ($text:expr, $follow:expr) => {
            match in_scope(scope.write, &$text, $follow) {
                Ok(p) if scope.may_change(&p) => p,
                Ok(_) => return Some(refused("EACCES")),
                Err(code) => return Some(refused(code)),
            }
        };
    }
    match op {
        "fs.available" => Some("1".into()),
        // The user's own folder (LILYFRAME_HOME in its place: a test's, a portable install's).
        "fs.home" => ["LILYFRAME_HOME", "USERPROFILE", "HOME"].iter().find_map(|v| std::env::var(v).ok().filter(|p| !p.is_empty())),
        "fs.stat" => {
            // A link inside whose target is outside: told as the link, its target's size and times not.
            match in_scope(roots, arg, true) {
                Ok(path) => Some(stat(&path)),
                Err(_) => {
                    let path = scoped!(arg, false);
                    Some(if fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink()) {
                        "{\"type\":65,\"size\":0,\"mtime\":0,\"ctime\":0}".into()
                    } else {
                        stat(&path)
                    })
                }
            }
        }
        "fs.readdir" => Some(readdir(&scoped!(arg, true))),
        "fs.read" => Some(match fs::read(scoped!(arg, true)) {
            Ok(bytes) => format!("{{\"b\":\"{}\"}}", base64_encode(&bytes)),
            Err(e) => error(e),
        }),
        "fs.write" => {
            // [path, base64, create, overwrite]
            let a = args()?;
            let path = changed!(text(&a, 0)?, true);
            let bytes = base64_decode(&text(&a, 1)?)?;
            let (create, overwrite) = (flag(&a, 2), flag(&a, 3));
            let exists = path.exists();
            if !exists && !create {
                return Some("{\"e\":\"ENOENT\"}".into());
            }
            if exists && !overwrite {
                return Some("{\"e\":\"EEXIST\"}".into());
            }
            if path.is_dir() {
                return Some("{\"e\":\"EISDIR\"}".into());
            }
            done(fs::write(&path, bytes))
        }
        "fs.mkdir" => done(fs::create_dir(changed!(arg, false))),
        "fs.delete" => {
            // [path, recursive] (a granted folder itself is not deleted; a link is removed, never what it names:
            // remove_dir_all does not follow links)
            let a = args()?;
            let path = changed!(text(&a, 0)?, false);
            if roots.iter().any(|r| same(r, &path)) {
                return Some(refused("EACCES"));
            }
            let link = fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink());
            if path.is_dir() && !link {
                done(if flag(&a, 1) { fs::remove_dir_all(&path) } else { fs::remove_dir(&path) })
            } else if link && path.is_dir() {
                done(fs::remove_dir(&path).or_else(|_| fs::remove_file(&path)))
            } else {
                done(fs::remove_file(&path))
            }
        }
        "fs.rename" => {
            // [from, to, overwrite]
            let a = args()?;
            let (from, to) = (changed!(text(&a, 0)?, false), changed!(text(&a, 1)?, false));
            if roots.iter().any(|r| same(r, &from)) {
                return Some(refused("EACCES"));
            }
            if to.exists() && !flag(&a, 2) && !from.as_os_str().eq_ignore_ascii_case(to.as_os_str()) {
                return Some("{\"e\":\"EEXIST\"}".into());
            }
            done(fs::rename(&from, &to))
        }
        "fs.copy" => {
            // [from, to, overwrite] (a file)
            let a = args()?;
            let (from, to) = (scoped!(text(&a, 0)?, true), changed!(text(&a, 1)?, true));
            if to.exists() && !flag(&a, 2) {
                return Some("{\"e\":\"EEXIST\"}".into());
            }
            done(fs::copy(&from, &to).map(|_| ()))
        }
        _ => None,
    }
}

/// `fetch` of a `file:` URL: {"status", "headers", "body64"} (404 when it is not there); None for another scheme.
/// The caller has checked the address is the site's (`within_site`) or in the granted folders (`in_scope`).
pub fn fetch(url: &str) -> Option<String> {
    if !url.starts_with("file:") {
        return None;
    }
    Some(fetch_path(&path_of(url).to_string_lossy()))
}

/// A fetch's answer for the file at `path` (its status, its type, its body in base64): a regular file's only (a
/// folder, a device or a pipe is not found), never a share's (a read of it would send the user's credentials).
pub fn fetch_path(path: &str) -> String {
    if path.replace('\\', "/").starts_with("//") {
        return "{\"status\":404,\"statusText\":\"Not Found\",\"headers\":{}}".into();
    }
    if !lilyframe_compiler::held::is_file(path) {
        return "{\"status\":404,\"statusText\":\"Not Found\",\"headers\":{}}".into();
    }
    match lilyframe_compiler::held::read(path) {
        Ok(bytes) => {
            let kind = match Path::new(path).extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref() {
                Some("json") => "application/json",
                Some("js" | "mjs") => "text/javascript",
                Some("css") => "text/css",
                Some("html" | "htm") => "text/html",
                Some("svg") => "image/svg+xml",
                Some("png") => "image/png",
                // (The image types Chromium's file: and net::GetWellKnownMimeTypeFromExtension give: a blob of a
                // fetched JPEG is image/jpeg, not octet-stream.)
                Some("jpg" | "jpeg" | "jfif" | "pjpeg" | "pjp") => "image/jpeg",
                Some("gif") => "image/gif",
                Some("webp") => "image/webp",
                Some("bmp") => "image/bmp",
                Some("ico") => "image/x-icon",
                Some("avif") => "image/avif",
                Some("wasm") => "application/wasm",
                _ => "application/octet-stream",
            };
            format!("{{\"status\":200,\"statusText\":\"OK\",\"headers\":{{\"content-type\":\"{kind}\"}},\"body64\":\"{}\"}}", base64_encode(&bytes))
        }
        Err(_) => "{\"status\":404,\"statusText\":\"Not Found\",\"headers\":{}}".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page's address names one of its site's files, or none: never a file above the site, in a folder whose name only
    /// starts like it, on another drive or a share.
    #[test]
    #[cfg_attr(
        not(windows),
        ignore = "Windows' paths: drives, their case, shares, backslashes (off Windows: a_pages_addresses_stay_in_its_site_off_windows)"
    )]
    fn a_pages_addresses_stay_in_its_site() {
        // A site's folder is one that is there (a root the system does not resolve holds nothing: within-root-unc, R5).
        let base = std::env::temp_dir().join(format!("lf-files-site-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("site").join("out")).unwrap();
        let root = lilyframe_compiler::site::full_path(&base.join("site").to_string_lossy());
        let url = format!("file:///{}", root.replace('\\', "/"));
        let inside = |a: &str| within_site(&root, a);
        assert_eq!(inside(&format!("{url}/out/nls.json")), Some(format!(r"{root}\out\nls.json")));
        // Its drive in the other case, its folder's too; a query and a fragment cut.
        let swapped = format!("file:///{}{}", root[..1].to_ascii_lowercase(), root[1..].replace('\\', "/").to_ascii_uppercase());
        assert!(inside(&format!("{swapped}/a.js?x#y")).is_some_and(|p| p.to_ascii_lowercase() == format!(r"{root}\a.js").to_ascii_lowercase()));
        assert_eq!(inside(&format!("{url}/out/../a.js")), Some(format!(r"{root}\a.js")));
        let other_drive = if root.starts_with('C') { "D" } else { "C" };
        for outside in [
            format!("{url}/../secret.txt"),
            format!("{url}/out/../../secret.txt"),
            format!("{url}/%2e%2e/secret.txt"),
            format!("{url}/..%5Csecret.txt"),
            format!("{url}-other/a.js"),
            format!("{url}x"),
            url.clone(),
            format!("file:///{other_drive}{}/a.js", &url[9..]),
            "file:///C:/Windows/System32/drivers/etc/hosts".to_string(),
            "file://server/share/site/a.js".to_string(),
            "file:////server/share/a.js".to_string(),
            "https://example.com/a.js".to_string(),
            format!(r"\\?\{root}\a.js"),
            r"\\server\share\a.js".to_string(),
            "a.js".to_string(),
            String::new(),
        ] {
            assert_eq!(inside(&outside), None, "{outside}");
        }
        // A site that is not there holds nothing.
        assert_eq!(within_site(r"C:\Users\no-such-user\site", "file:///C:/Users/no-such-user/site/a.js"), None);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Off Windows: a page's address (`file:///tmp/site/x`, or the path) names one of its site's files, or none: never a
    /// file above the site by `..` however written, in a folder whose name only starts like it, through a link leading
    /// out, on a share, in another case (Linux), nor the site's folder itself.
    #[cfg(unix)]
    #[test]
    fn a_pages_addresses_stay_in_its_site_off_windows() {
        let base = std::env::temp_dir().join(format!("lf-files-site-unix-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        for dir in ["site/out", "site-other", "secret"] {
            std::fs::create_dir_all(base.join(dir)).unwrap();
        }
        std::fs::write(base.join("secret").join("key.txt"), b"SECRET").unwrap();
        let base = std::fs::canonicalize(&base).unwrap();
        let site = base.join("site").to_string_lossy().into_owned();
        let full = |p: &str| Some(lilyframe_compiler::site::full_path(p));
        let url = format!("file://{site}");
        assert!(url.starts_with("file:///"));
        let inside = |a: &str| within_site(&site, a);
        assert_eq!(inside(&format!("{url}/out/nls.json")), full(&format!("{site}/out/nls.json")), "file:///tmp/x is absolute");
        assert_eq!(inside(&format!("file:{site}/out/nls.json")), full(&format!("{site}/out/nls.json")), "file:/tmp/x too");
        let four = format!("file:///{site}/out/nls.json");
        assert_eq!(inside(&four), full(&format!("{site}/out/nls.json")), "file:////tmp/x too (file:/// and a Unix path)");
        assert_eq!(inside(&format!("{url}/a.js?x#y")), full(&format!("{site}/a.js")), "a query and a fragment cut");
        assert_eq!(inside(&format!("{url}/out/../a.js")), full(&format!("{site}/a.js")), "a .. that stays inside");
        assert_eq!(inside(&format!("{site}/a.js")), full(&format!("{site}/a.js")), "the path itself");
        let mut outside = vec![
            format!("{url}/../secret/key.txt"),
            format!("{url}/out/../../secret/key.txt"),
            format!("{url}/%2e%2e/secret/key.txt"),
            format!("{url}/..%2Fsecret/key.txt"),
            format!("{url}/..%5Csecret%5Ckey.txt"),
            format!("{url}-other/a.js"),
            format!("{url}x"),
            url.clone(),
            format!("{url}/"),
            format!("{site}/../secret/key.txt"),
            "file:///etc/hosts".to_string(),
            "/etc/hosts".to_string(),
            "file://server/share/site/a.js".to_string(),
            "file:////server/share/a.js".to_string(),
            "//server/share/a.js".to_string(),
            "https://example.com/a.js".to_string(),
            "a.js".to_string(),
            format!("{}/a.js", &site[1..]),
            format!("file:{}/a.js", &site[1..]),
            String::new(),
        ];
        // Another case: another folder on Linux (on macOS, by default, the same one).
        if cfg!(target_os = "linux") {
            std::fs::create_dir_all(base.join("Site")).unwrap();
            std::fs::write(base.join("Site").join("a.js"), b"SECRET").unwrap();
            outside.push(format!("{}/Site/a.js", base.to_string_lossy()));
            outside.push(format!("file://{}/Site/a.js", base.to_string_lossy()));
        }
        // A link of the site leading out of it: not followed; one that stays inside: the site's.
        if std::os::unix::fs::symlink(base.join("secret"), base.join("site").join("link")).is_ok() {
            outside.push(format!("{url}/link/key.txt"));
            outside.push(format!("{url}/link/new.txt"));
        }
        if std::os::unix::fs::symlink(base.join("site").join("out"), base.join("site").join("again")).is_ok() {
            let again = format!("{site}/again/nls.json");
            assert_eq!(inside(&format!("file://{again}")), full(&again), "a link that stays inside");
        }
        for address in &outside {
            assert_eq!(inside(address), None, "{address}");
        }
        // A path from the root is from the site's folder, when a file is there: never one above it nor through a link out.
        std::fs::write(base.join("site").join("out").join("chunk 1.js"), b"").unwrap();
        for rooted in ["file:///out/chunk%201.js", "/out/chunk%201.js?v=1", "file:///out/../out/chunk%201.js"] {
            assert_eq!(inside(rooted), full(&format!("{site}/out/chunk 1.js")), "{rooted}");
        }
        for not_there in ["/out", "/out/other.js", "/../secret/key.txt", "/%2e%2e/secret/key.txt", "/link/key.txt", "//out/chunk%201.js"] {
            assert_eq!(inside(not_there), None, "{not_there}");
        }
        // A site that is not there holds nothing.
        let missing = base.join("missing").to_string_lossy().into_owned();
        assert_eq!(within_site(&missing, &format!("file://{missing}/a.js")), None);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn base64_round_trip() {
        for s in ["", "a", "ab", "abc", "abcd", "hello world\u{e9}"] {
            assert_eq!(base64_decode(&base64_encode(s.as_bytes())).unwrap(), s.as_bytes());
        }
        assert_eq!(base64_encode(b"abc"), "YWJj");
        // Every byte; the addresses' alphabet; lines cut anywhere; what is no base64.
        let all: Vec<u8> = (0..=255).cycle().take(1000).collect();
        let text = base64_encode(&all);
        assert_eq!(base64_decode(&text).as_deref(), Some(&all[..]));
        assert_eq!(base64_decode(&text.replace('+', "-").replace('/', "_")).as_deref(), Some(&all[..]));
        for every in [1, 3, 4, 5, 76] {
            let lines: Vec<&str> = text.as_bytes().chunks(every).map(|l| std::str::from_utf8(l).unwrap()).collect();
            assert_eq!(base64_decode(&lines.join("\r\n")).as_deref(), Some(&all[..]), "cut every {every}");
        }
        for bad in ["YWJj*", "*WJj", "YWJjYW\u{e9}j", "YW\tJj"] {
            assert_eq!(base64_decode(bad), None, "{bad}");
        }
    }

    #[test]
    fn file_urls() {
        assert_eq!(path_of("file:///c%3A/Users/x%20y/a.json"), PathBuf::from("c:/Users/x y/a.json"));
        assert_eq!(path_of("file:///C:/a"), PathBuf::from("C:/a"));
        assert_eq!(path_of("C:\\a\\b"), PathBuf::from("C:\\a\\b"));
        assert_eq!(path_of("file:///tmp/a"), PathBuf::from("/tmp/a"));
        // A Unix path after `file:///`; on Windows, a share.
        assert_eq!(path_of("file:////tmp/a"), PathBuf::from(if cfg!(windows) { "//tmp/a" } else { "/tmp/a" }));
    }

    /// `operate_in` keeps the answers about a folder the page may only read: the same answer again, until the page
    /// changes anything (then all are found again); never for a folder it may change, nor across scopes.
    #[test]
    fn answers_of_a_read_only_folder_are_kept_until_the_page_changes_anything() {
        let base = std::env::temp_dir().join(format!("lf-kept-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("code")).unwrap();
        fs::create_dir_all(base.join("work")).unwrap();
        fs::write(base.join("code").join("a.json"), "1").unwrap();
        fs::write(base.join("work").join("b.json"), "1").unwrap();
        let (code, work) = (fs::canonicalize(base.join("code")).unwrap(), fs::canonicalize(base.join("work")).unwrap());
        let read = vec![code.clone(), work.clone()];
        let write = vec![work.clone()];
        let scope = FsScope { read: &read, write: &write, code: &[] };
        // (As a page names them: their long names, as resolved; the temporary folder's own may be 8.3 ones, ALEXAN~1,
        // which name no granted folder as written, and are then never kept.)
        let plain = |p: PathBuf| p.to_string_lossy().trim_start_matches(r"\\?\").to_owned();
        let a = plain(code.join("a.json"));
        let b = plain(work.join("b.json"));
        let before = (operate_in(&scope, "fs.read", &a), operate_in(&scope, "fs.stat", &a), operate_in(&scope, "fs.read", &b));
        fs::write(base.join("code").join("a.json"), "22").unwrap();
        fs::write(base.join("work").join("b.json"), "22").unwrap();
        // Read-only: the answer kept. A folder it may change: found again.
        assert_eq!(operate_in(&scope, "fs.read", &a), before.0);
        assert_eq!(operate_in(&scope, "fs.stat", &a), before.1);
        assert_ne!(operate_in(&scope, "fs.read", &b), before.2);
        // Another scope (the code folder alone, read-only too) does not get this one's answers.
        let only = vec![code.clone()];
        let other = FsScope { read: &only, write: &[], code: &[] };
        assert_ne!(operate_in(&other, "fs.read", &a), before.0);
        // The page changes something anywhere: every answer found again.
        assert_eq!(operate_in(&scope, "fs.mkdir", &base.join("work").join("new").to_string_lossy()).as_deref(), Some("{}"));
        assert_ne!(operate_in(&scope, "fs.read", &a), before.0);
        assert_ne!(operate_in(&scope, "fs.stat", &a), before.1);
        // A path with `..` on its way is never kept.
        assert!(!keepable(&scope, &format!("{}{}..{}code{}a.json", base.join("code").display(), std::path::MAIN_SEPARATOR, std::path::MAIN_SEPARATOR, std::path::MAIN_SEPARATOR)));
        let _ = fs::remove_dir_all(&base);
    }

    /// `resolved_folder`: a folder there as `canonicalize` names it, one not there yet below its deepest folder that is
    /// (as `confine` names what is made there), each kept; `fs.stat` answers a file and a folder as before.
    #[test]
    fn folders_are_resolved_once_and_stat_is_unchanged() {
        let base = std::env::temp_dir().join(format!("lf-resolved-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("there")).unwrap();
        fs::write(base.join("there").join("f.txt"), "four").unwrap();
        let real = fs::canonicalize(&base).unwrap();
        assert_eq!(resolved_folder(&base.join("there")), real.join("there"));
        assert_eq!(resolved_folder(&base.join("later").join("deeper")), real.join("later").join("deeper"));
        fs::create_dir_all(base.join("later").join("deeper")).unwrap();
        assert_eq!(resolved_folder(&base.join("later").join("deeper")), fs::canonicalize(base.join("later").join("deeper")).unwrap());
        let roots = vec![real.clone()];
        let file = operate(&roots, "fs.stat", &base.join("there").join("f.txt").to_string_lossy()).unwrap();
        assert!(file.starts_with("{\"type\":1,\"size\":4,"), "{file}");
        let folder = operate(&roots, "fs.stat", &base.join("there").to_string_lossy()).unwrap();
        assert!(folder.starts_with("{\"type\":2,"), "{folder}");
        assert_eq!(operate(&roots, "fs.stat", &base.join("none").to_string_lossy()).unwrap(), "{\"e\":\"ENOENT\"}");
        let _ = fs::remove_dir_all(&base);
    }

    /// C1 (audit 2026-11-25): with `fs` granted for one folder, every operation stays in it, whatever the path says:
    /// `..`, a folder whose name only starts like it, a junction or a link leading out, a share (no network touched), a
    /// device path, a relative path, a stream, a name Windows trims.
    #[test]
    fn granted_files_stay_in_their_folders() {
        let base = std::env::temp_dir().join(format!("lf-scope-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let scope = base.join("scope");
        fs::create_dir_all(scope.join("sub")).unwrap();
        fs::create_dir_all(base.join("scope-other")).unwrap();
        fs::write(scope.join("sub").join("in.txt"), b"inside").unwrap();
        fs::write(base.join("secret.txt"), b"SECRET").unwrap();
        fs::write(base.join("scope-other").join("x.txt"), b"SECRET").unwrap();
        let roots = vec![fs::canonicalize(&scope).unwrap()];
        let s = |p: &Path| p.to_string_lossy().into_owned();
        // file:///C:/x on Windows, file:///tmp/x elsewhere (not file:////tmp/x).
        let url = |p: &Path| format!("file:///{}", s(p).replace('\\', "/").trim_start_matches('/'));
        let op = |o: &str, a: &str| operate(&roots, o, a).unwrap();

        // Inside: read, write, list, rename, copy, delete.
        assert!(op("fs.read", &s(&scope.join("sub").join("in.txt"))).contains("\"b\""));
        assert!(op("fs.read", &url(&scope.join("sub").join("in.txt"))).contains("\"b\""));
        let new = s(&scope.join("new.txt"));
        assert_eq!(op("fs.write", &format!("[{},\"aGk=\",true,true]", crate::json::quote(&new))), "{}");
        assert!(op("fs.readdir", &s(&scope)).contains("new.txt"));
        assert!(op("fs.stat", &s(&scope)).contains("\"type\":2"));

        // Out of it, every way.
        let outside = [
            s(&base.join("secret.txt")),
            url(&base.join("secret.txt")),
            format!("{}/../secret.txt", s(&scope)),
            format!("{}\\sub\\..\\..\\secret.txt", s(&scope)),
            s(&base.join("scope-other").join("x.txt")),
            "C:/Windows/win.ini".to_string(),
            "file:///C:/Windows/win.ini".to_string(),
            "file://attacker.example/share/x.txt".to_string(),
            r"\\attacker.example\share\x.txt".to_string(),
            "//attacker.example/share/x.txt".to_string(),
            format!(r"\\?\{}", s(&scope.join("sub").join("in.txt"))),
            r"\\.\pipe\x".to_string(),
            "sub/in.txt".to_string(),
            "C:sub\\in.txt".to_string(),
            String::new(),
        ];
        // A file's stream and a name Windows trims: Windows' ways to another file; elsewhere plain names in the folder.
        let file = s(&scope.join("sub").join("in.txt"));
        let windows_names = [format!("{file}:stream"), format!("{file}.")];
        for path in outside.iter().chain(windows_names.iter().filter(|_| cfg!(windows))) {
            assert_eq!(op("fs.read", path), "{\"e\":\"EACCES\"}", "read {path}");
            assert_eq!(op("fs.stat", path), "{\"e\":\"EACCES\"}", "stat {path}");
        }
        let into = |to: &str| format!("[{},{},true]", crate::json::quote(&new), crate::json::quote(to));
        assert_eq!(op("fs.copy", &into(&s(&base.join("copied.txt")))), "{\"e\":\"EACCES\"}");
        assert_eq!(op("fs.rename", &into(&s(&base.join("moved.txt")))), "{\"e\":\"EACCES\"}");
        assert_eq!(op("fs.write", &format!("[{},\"aGk=\",true,true]", crate::json::quote(&s(&base.join("w.txt"))))), "{\"e\":\"EACCES\"}");
        assert_eq!(op("fs.delete", &format!("[{},true]", crate::json::quote(&s(&scope)))), "{\"e\":\"EACCES\"}", "the granted folder itself");
        assert!(!base.join("copied.txt").exists() && !base.join("moved.txt").exists() && !base.join("w.txt").exists());
        assert_eq!(operate(&[], "fs.read", &s(&scope.join("sub").join("in.txt"))).unwrap(), "{\"e\":\"EACCES\"}", "no folder granted");

        // A junction inside leading out (made without privileges on Windows): reading through it is refused, deleting it
        // removes the junction and not what it names.
        #[cfg(windows)]
        {
            let junction = scope.join("out");
            let made = std::process::Command::new("cmd")
                .args(["/c", "mklink", "/J", &s(&junction), &s(&base)])
                .output()
                .is_ok_and(|o| o.status.success());
            if made {
                assert_eq!(op("fs.read", &s(&junction.join("secret.txt"))), "{\"e\":\"EACCES\"}");
                assert_eq!(op("fs.readdir", &s(&junction)), "{\"e\":\"EACCES\"}");
                assert_eq!(op("fs.write", &format!("[{},\"aGk=\",true,true]", crate::json::quote(&s(&junction.join("planted.txt"))))), "{\"e\":\"EACCES\"}");
                // A page's own site with that junction: its files through it are not the site's, unless the user granted
                // the folder it leads to (a site laid out with junctions, as VsCompiled's).
                let through = url(&junction.join("secret.txt"));
                assert_eq!(within_site(&s(&scope), &through), None);
                assert!(within_site_granted(&s(&scope), &through, &[fs::canonicalize(&base).unwrap()]).is_some());
                assert_eq!(within_site_granted(&s(&scope), &through, &roots), None, "a grant elsewhere does not open it");
                assert_eq!(op("fs.delete", &format!("[{},true]", crate::json::quote(&s(&junction)))), "{}");
                assert!(base.join("secret.txt").exists(), "the junction's target is left");
                assert!(!base.join("planted.txt").exists());
            } else {
                eprintln!("(no junction made: that case not run)");
            }
        }
        assert_eq!(op("fs.delete", &format!("[{},false]", crate::json::quote(&new))), "{}");
        let _ = fs::remove_dir_all(&base);
    }
}

#[cfg(test)]
mod protected_tests {
    use super::*;

    /// The code cache's folder (its key), the start-up snapshots and the user's decisions are never in a grant, even the
    /// grant of a folder around them (a page that wrote there would run code of its own at the next start).
    #[test]
    fn lilyframes_own_folders_are_never_granted() {
        let home = std::env::temp_dir().join(format!("lf-protected-{}", std::process::id()));
        let cache = home.join("AppData").join("Local").join("LilyFrame");
        fs::create_dir_all(cache.join("js")).unwrap();
        fs::write(cache.join("js").join("key"), b"0123456789abcdef0123456789abcdef").unwrap();
        fs::write(home.join("notes.txt"), b"mine").unwrap();
        // SAFETY (edition 2024): only this test reads LILYFRAME_CACHE.
        unsafe { std::env::set_var("LILYFRAME_CACHE", &cache) };
        let roots = vec![fs::canonicalize(&home).unwrap()];
        let s = |p: &Path| p.to_string_lossy().into_owned();
        assert!(operate(&roots, "fs.read", &s(&home.join("notes.txt"))).unwrap().contains("\"b\""));
        assert_eq!(operate(&roots, "fs.read", &s(&cache.join("js").join("key"))).unwrap(), "{\"e\":\"EACCES\"}");
        assert_eq!(operate(&roots, "fs.write", &format!("[{},\"aGk=\",true,true]", crate::json::quote(&s(&cache.join("js").join("planted"))))).unwrap(), "{\"e\":\"EACCES\"}");
        assert_eq!(operate(&roots, "fs.delete", &format!("[{},true]", crate::json::quote(&s(&cache)))).unwrap(), "{\"e\":\"EACCES\"}");
        assert!(crate::grants::Grants::parse_option(&format!("fs={}", cache.display())).is_err(), "not grantable itself");
        // Whichever way it is named: in capitals, through `..`, with a prefix or as a share, through a junction; and by a path
        // the host itself did not resolve.
        let key = s(&cache.join("js").join("key"));
        let mut ways = vec![s(&home.join("x").join("..").join("AppData").join("Local").join("LilyFrame").join("js").join("key"))];
        if cfg!(windows) {
            ways.extend([key.to_uppercase(), key.replace('\\', "/"), format!(r"\\?\{key}"), format!(r"\\localhost\{}", key.replacen(':', "$", 1))]);
            let junction = home.join("way in");
            let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J", &s(&junction), &s(&cache)]).output();
            if made.is_ok_and(|o| o.status.success()) {
                ways.push(s(&junction.join("js").join("key")));
            } else {
                eprintln!("(no junction made: that case not run)");
            }
            assert!(protected(Path::new(&key)) && protected(Path::new(&format!(r"\\?\{key}"))) && protected(Path::new(&key.to_uppercase())));
        }
        for way in &ways {
            assert_eq!(operate(&roots, "fs.read", way).unwrap(), "{\"e\":\"EACCES\"}", "{way}");
        }
        assert!(protected(Path::new("LilyFrame")), "a path that says nothing");
        assert!(!protected(&roots[0].join("notes.txt")));
        // R3-bis (the counter-check 2): with LILYFRAME_CACHE elsewhere, the user's decisions, in LilyFrame's usual
        // folder, stay out of reach of a grant of the folder around them.
        let elsewhere = home.join("portable-cache");
        fs::create_dir_all(&elsewhere).unwrap();
        let local = home.join("Local");
        let decisions = local.join("LilyFrame");
        fs::create_dir_all(&decisions).unwrap();
        fs::write(decisions.join("approvals.txt"), b"").unwrap();
        let local_before = std::env::var_os("LOCALAPPDATA");
        // SAFETY (edition 2024): only this test changes these variables.
        unsafe {
            std::env::set_var("LILYFRAME_CACHE", &elsewhere);
            std::env::set_var("LOCALAPPDATA", &local);
        }
        let planted = format!("[{},\"MDEyMzQ1Njc4OWFiY2RlZiBhbGxvdyBDOlxccHJvamVjdAo=\",true,true]", crate::json::quote(&s(&decisions.join("approvals.txt"))));
        let refused = operate(&roots, "fs.write", &planted);
        unsafe {
            std::env::remove_var("LILYFRAME_CACHE");
            match local_before {
                Some(v) => std::env::set_var("LOCALAPPDATA", v),
                None => std::env::remove_var("LOCALAPPDATA"),
            }
        }
        assert_eq!(refused.unwrap(), "{\"e\":\"EACCES\"}", "the user's decisions, LILYFRAME_CACHE elsewhere");
        assert_eq!(fs::read(decisions.join("approvals.txt")).unwrap(), b"");
        let _ = fs::remove_dir_all(&home);
    }
}

#[cfg(test)]
mod page_tests {
    use super::*;

    /// The host-live audit's M1: the page a host opens (`lfh_view_open_site`) or a page's navigation names
    /// (`page_in_site`) is a file of the site's folder, whatever its name says: never by its parents, an absolute path, a
    /// drive, a stream, or a junction of the site leading out of it.
    #[test]
    fn a_sites_page_is_in_its_folder() {
        let base = std::env::temp_dir().join(format!("lf-page-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let site = base.join("site");
        fs::create_dir_all(site.join("docs")).unwrap();
        fs::create_dir_all(base.join("outside")).unwrap();
        fs::write(site.join("index.html"), b"<p>in").unwrap();
        fs::write(site.join("docs").join("a.html"), b"<p>in").unwrap();
        fs::write(base.join("outside").join("secret.html"), b"<title>OUTSIDE-PAGE-RAN</title>").unwrap();
        let s = |p: &Path| p.to_string_lossy().into_owned();
        let root = s(&site);
        for page in ["index.html", "docs/a.html", "docs\\a.html", "docs/a.html?x=../../y#z", "missing.html"] {
            assert!(page_of_site(&root, page), "{page}");
        }
        let absolute = s(&base.join("outside").join("secret.html"));
        for page in [
            // A parent named at all, even one that stays inside: refused as written, before any path is made of it.
            "docs/../index.html",
            "../outside/secret.html",
            "docs/../../outside/secret.html",
            "docs\\..\\..\\outside\\secret.html",
            absolute.as_str(),
            "/outside/secret.html",
            "\\outside\\secret.html",
            "C:secret.html",
            "index.html:stream",
            "index.html::$DATA",
            "",
            "?x",
            "#y",
        ] {
            assert!(!page_of_site(&root, page), "{page}");
        }
        // A navigation inside: its page, its query kept; outside by its parents: none.
        // file:///C:/x on Windows, file:///tmp/x elsewhere (not file:////tmp/x).
        let url = |p: &Path| format!("file:///{}", s(p).replace('\\', "/").trim_start_matches('/'));
        let inside = format!("{}?q=1", url(&site.join("docs").join("a.html")));
        assert_eq!(crate::session::page_in_site(&inside, &root).as_deref(), Some("docs/a.html?q=1"));
        assert_eq!(crate::session::page_in_site(&url(&base.join("outside").join("secret.html")), &root), None);
        // A junction of the site leading out of it (made without privileges): neither opened nor navigated to.
        #[cfg(windows)]
        {
            let junction = site.join("link");
            let made = std::process::Command::new("cmd")
                .args(["/c", "mklink", "/J", &s(&junction), &s(&base.join("outside"))])
                .output()
                .is_ok_and(|o| o.status.success());
            if made {
                assert!(fs::read(junction.join("secret.html")).is_ok(), "the junction leads out");
                assert!(!page_of_site(&root, "link/secret.html"));
                assert_eq!(crate::session::page_in_site(&url(&junction.join("secret.html")), &root), None);
                // The junction itself removed, not what it names.
                fs::remove_dir(&junction).unwrap();
                assert!(base.join("outside").join("secret.html").exists());
            } else {
                eprintln!("(no junction made: that case not run)");
            }
        }
        let _ = fs::remove_dir_all(&base);
    }
}
