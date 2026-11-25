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

pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in text.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b'\r' | b'\n' | b' ' => continue,
            _ => return None,
        };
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
pub fn inside_site(root: &str, path: &str) -> Option<String> {
    let path = path.trim();
    if path.starts_with("\\\\") || path.starts_with("//") || path.is_empty() {
        return None;
    }
    let full = lilyframe_compiler::site::full_path(path);
    let root = lilyframe_compiler::site::full_path(root);
    let (f, r) = (full.to_lowercase(), root.trim_end_matches('\\').to_lowercase());
    (f.len() > r.len() && f.starts_with(&r) && f.as_bytes()[r.len()] == b'\\').then_some(full)
}

/// The site's file a page's address names (`file:///C:/site/x.json`, or a path), as `inside_site`: None for any
/// address outside the site `root`.
pub fn within_site(root: &str, address: &str) -> Option<String> {
    let rest = match address.trim().strip_prefix("file:") {
        // file:///C:/x and file:/C:/x are this machine's; file://server/share is a share.
        Some(rest) => rest.strip_prefix("//").map_or(Some(rest), |r| r.strip_prefix('/').map(|p| p))?.to_owned(),
        None if address.contains("://") => return None,
        None => address.to_owned(),
    };
    let rest = rest.split(['?', '#']).next().unwrap_or("");
    let path = lilyframe_compiler::site::unescape(rest);
    let path = path.strip_prefix('/').filter(|p| p.as_bytes().get(1) == Some(&b':')).unwrap_or(&path);
    inside_site(root, path)
}

pub fn path_of(text: &str) -> PathBuf {
    let text = text.trim();
    let Some(rest) = text.strip_prefix("file://") else { return PathBuf::from(text) };
    let rest = rest.split(['?', '#']).next().unwrap_or("");
    let decoded = percent_decode(rest);
    // file:///C:/x -> C:/x ; file://server/share -> \\server\share
    let path = match decoded.strip_prefix('/') {
        Some(p) if p.len() >= 2 && p.as_bytes()[1] == b':' => p.to_string(),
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
    let link = fs::symlink_metadata(path).map(|m| m.file_type().is_symlink()).unwrap_or(false);
    match fs::metadata(path) {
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

/// What a page's path names inside the granted folders `roots`, or why not (`EACCES`). The path is read as the system
/// would read it, then resolved:
/// - refused before anything touches the file system: a share or a device path (`\\server\share`, `//server`,
///   `\\?\`, `\\.\`: a `stat` alone would send the user's credentials to that server), a relative or drive-relative path,
///   an alternate data stream (`a.txt:stream`), a NUL, a name Windows would trim (ending with a dot or a space);
/// - `.` and `..` taken as the system takes them (by the path's text), then the deepest part that exists resolved
///   (`canonicalize`: links, junctions and short names), the rest appended;
/// - inside a root when its components start with the root's (compared without case on Windows), never by a prefix of
///   text (`C:\site-other` is not in `C:\site`).
///
/// `follow`: the operation reads or writes through a link (stat, read, write, readdir, copy): the link's target must be
/// inside too. An operation on the entry itself (delete, rename, mkdir) needs its folder inside. The path returned is
/// the resolved one, to operate on.
pub fn in_scope(roots: &[PathBuf], text: &str, follow: bool) -> Result<PathBuf, &'static str> {
    let raw = path_of(text);
    let s = raw.to_string_lossy().replace('\\', "/");
    if s.starts_with("//") || s.contains('\0') || roots.is_empty() {
        return Err("EACCES");
    }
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
    let mut full = PathBuf::from(&prefix);
    for p in &parts {
        full.push(p);
    }
    // The deepest folder that exists, resolved; the names below it appended as written.
    let resolve = |path: &Path| -> Option<PathBuf> {
        let mut existing = path.to_path_buf();
        let mut tail: Vec<std::ffi::OsString> = Vec::new();
        loop {
            if let Ok(c) = fs::canonicalize(&existing) {
                let mut out = c;
                for t in tail.iter().rev() {
                    out.push(t);
                }
                return Some(out);
            }
            tail.push(existing.file_name()?.to_os_string());
            existing = existing.parent()?.to_path_buf();
        }
    };
    let inside = |p: &Path| roots.iter().any(|r| within(r, p) || same(r, p));
    // The entry itself: its folder resolved, its own name kept (a link is the link, not what it names).
    let entry = match (full.parent(), full.file_name()) {
        (Some(parent), Some(name)) => {
            let mut e = resolve(parent).ok_or("EACCES")?;
            e.push(name);
            e
        }
        // A drive's or the file system's root.
        _ => resolve(&full).ok_or("EACCES")?,
    };
    // What it names once resolved (a link followed), when it exists.
    let target = fs::canonicalize(&full).ok();
    match target {
        Some(t) if follow => {
            if inside(&t) {
                Ok(t)
            } else {
                Err("EACCES")
            }
        }
        // The granted folder itself, named through what leads to it.
        Some(t) if roots.iter().any(|r| same(r, &t)) => Ok(t),
        // A link that names nothing (yet): written through, it could make a file anywhere.
        None if follow && fs::symlink_metadata(&entry).is_ok() => Err("EACCES"),
        _ if inside(&entry) => Ok(entry),
        _ => Err("EACCES"),
    }
}

/// Whether `path` is below `root` (both resolved), component by component.
fn within(root: &Path, path: &Path) -> bool {
    let (r, p): (Vec<_>, Vec<_>) = (root.components().collect(), path.components().collect());
    p.len() > r.len() && r.iter().zip(&p).all(|(a, b)| component_eq(a, b))
}

fn same(root: &Path, path: &Path) -> bool {
    let (r, p): (Vec<_>, Vec<_>) = (root.components().collect(), path.components().collect());
    p.len() == r.len() && r.iter().zip(&p).all(|(a, b)| component_eq(a, b))
}

fn component_eq(a: &std::path::Component, b: &std::path::Component) -> bool {
    if cfg!(windows) {
        a.as_os_str().to_string_lossy().to_lowercase() == b.as_os_str().to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

/// The answer of an operation refused for its path.
fn refused(code: &str) -> String {
    format!("{{\"e\":\"{code}\"}}")
}

/// A file operation (`fs.*`) in the granted folders `roots` (`in_scope`): its answer as JSON; a path outside them is
/// `{"e":"EACCES"}`, before anything touches it.
pub fn operate(roots: &[PathBuf], op: &str, arg: &str) -> Option<String> {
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
            let path = scoped!(text(&a, 0)?, true);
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
        "fs.mkdir" => done(fs::create_dir(scoped!(arg, false))),
        "fs.delete" => {
            // [path, recursive] (a granted folder itself is not deleted; a link is removed, never what it names:
            // remove_dir_all does not follow links)
            let a = args()?;
            let path = scoped!(text(&a, 0)?, false);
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
            let (from, to) = (scoped!(text(&a, 0)?, false), scoped!(text(&a, 1)?, false));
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
            let (from, to) = (scoped!(text(&a, 0)?, true), scoped!(text(&a, 1)?, true));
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
    let path = path_of(url);
    if path.to_string_lossy().replace('\\', "/").starts_with("//") {
        return Some("{\"status\":404,\"statusText\":\"Not Found\",\"headers\":{}}".into());
    }
    Some(match fs::read(&path) {
        Ok(bytes) => {
            let kind = match path.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref() {
                Some("json") => "application/json",
                Some("js" | "mjs") => "text/javascript",
                Some("css") => "text/css",
                Some("html" | "htm") => "text/html",
                Some("svg") => "image/svg+xml",
                Some("png") => "image/png",
                Some("wasm") => "application/wasm",
                _ => "application/octet-stream",
            };
            format!("{{\"status\":200,\"statusText\":\"OK\",\"headers\":{{\"content-type\":\"{kind}\"}},\"body64\":\"{}\"}}", base64_encode(&bytes))
        }
        Err(_) => "{\"status\":404,\"statusText\":\"Not Found\",\"headers\":{}}".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A page's address names one of its site's files, or none: never a file above the site, in a folder whose name only
    /// starts like it, on another drive or a share.
    #[test]
    fn a_pages_addresses_stay_in_its_site() {
        let root = r"C:\Users\me\site";
        let inside = |a: &str| within_site(root, a);
        assert_eq!(inside("file:///C:/Users/me/site/out/nls.json").as_deref(), Some(r"C:\Users\me\site\out\nls.json"));
        assert_eq!(inside("file:///c:/users/ME/site/a.js?x#y").as_deref(), Some(r"C:\users\ME\site\a.js"));
        assert_eq!(inside("file:///C:/Users/me/site/out/../a.js").as_deref(), Some(r"C:\Users\me\site\a.js"));
        for outside in [
            "file:///C:/Users/me/site/../secret.txt",
            "file:///C:/Users/me/site/out/../../secret.txt",
            "file:///C:/Users/me/site/%2e%2e/secret.txt",
            "file:///C:/Users/me/site/..%5Csecret.txt",
            "file:///C:/Users/me/site-other/a.js",
            "file:///C:/Users/me/sitex",
            "file:///C:/Users/me/site",
            "file:///D:/Users/me/site/a.js",
            "file:///C:/Windows/System32/drivers/etc/hosts",
            "file://server/share/site/a.js",
            "file:////server/share/a.js",
            "https://example.com/a.js",
            r"\\?\C:\Users\me\site\a.js",
            r"\\server\share\a.js",
            "a.js",
            "",
        ] {
            assert_eq!(inside(outside), None, "{outside}");
        }
    }

    #[test]
    fn base64_round_trip() {
        for s in ["", "a", "ab", "abc", "abcd", "hello world\u{e9}"] {
            assert_eq!(base64_decode(&base64_encode(s.as_bytes())).unwrap(), s.as_bytes());
        }
        assert_eq!(base64_encode(b"abc"), "YWJj");
    }

    #[test]
    fn file_urls() {
        assert_eq!(path_of("file:///c%3A/Users/x%20y/a.json"), PathBuf::from("c:/Users/x y/a.json"));
        assert_eq!(path_of("file:///C:/a"), PathBuf::from("C:/a"));
        assert_eq!(path_of("C:\\a\\b"), PathBuf::from("C:\\a\\b"));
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
        let url = |p: &Path| format!("file:///{}", s(p).replace('\\', "/"));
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
            format!("{}:stream", s(&scope.join("sub").join("in.txt"))),
            format!("{}.", s(&scope.join("sub").join("in.txt"))),
            String::new(),
        ];
        for path in &outside {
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
