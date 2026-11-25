//! The local files a page's scripts may use through the DOM's `lilyframe.fs` (an application such as VsCompiled opens
//! and edits the user's folders with it) and `fetch` of `file:` URLs. Only a site compiled from a folder on this
//! computer is given them (`HostData::site_root`), as an application, not a page from the web.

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

/// A file operation (`fs.*`): its answer as JSON.
pub fn operate(op: &str, arg: &str) -> Option<String> {
    let args = || crate::json::parse(arg);
    let text = |j: &crate::json::Json, i: usize| j.array().get(i).and_then(|v| v.str()).map(str::to_owned);
    let flag = |j: &crate::json::Json, i: usize| j.array().get(i).and_then(|v| v.boolean()).unwrap_or(false);
    let done = |r: std::io::Result<()>| Some(r.map(|_| "{}".to_string()).unwrap_or_else(error));
    match op {
        "fs.available" => Some("1".into()),
        // The user's own folder (LILYFRAME_HOME in its place: a test's, a portable install's).
        "fs.home" => ["LILYFRAME_HOME", "USERPROFILE", "HOME"].iter().find_map(|v| std::env::var(v).ok().filter(|p| !p.is_empty())),
        "fs.stat" => Some(stat(&path_of(arg))),
        "fs.readdir" => Some(readdir(&path_of(arg))),
        "fs.read" => Some(match fs::read(path_of(arg)) {
            Ok(bytes) => format!("{{\"b\":\"{}\"}}", base64_encode(&bytes)),
            Err(e) => error(e),
        }),
        "fs.write" => {
            // [path, base64, create, overwrite]
            let a = args()?;
            let path = path_of(&text(&a, 0)?);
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
        "fs.mkdir" => done(fs::create_dir(path_of(arg))),
        "fs.delete" => {
            // [path, recursive]
            let a = args()?;
            let path = path_of(&text(&a, 0)?);
            if path.is_dir() {
                done(if flag(&a, 1) { fs::remove_dir_all(&path) } else { fs::remove_dir(&path) })
            } else {
                done(fs::remove_file(&path))
            }
        }
        "fs.rename" => {
            // [from, to, overwrite]
            let a = args()?;
            let (from, to) = (path_of(&text(&a, 0)?), path_of(&text(&a, 1)?));
            if to.exists() && !flag(&a, 2) && !from.as_os_str().eq_ignore_ascii_case(to.as_os_str()) {
                return Some("{\"e\":\"EEXIST\"}".into());
            }
            done(fs::rename(&from, &to))
        }
        "fs.copy" => {
            // [from, to, overwrite] (a file)
            let a = args()?;
            let (from, to) = (path_of(&text(&a, 0)?), path_of(&text(&a, 1)?));
            if to.exists() && !flag(&a, 2) {
                return Some("{\"e\":\"EEXIST\"}".into());
            }
            done(fs::copy(&from, &to).map(|_| ()))
        }
        _ => None,
    }
}

/// `fetch` of a `file:` URL: {"status", "headers", "body64"} (404 when it is not there); None for another scheme.
pub fn fetch(url: &str) -> Option<String> {
    if !url.starts_with("file:") {
        return None;
    }
    Some(fetch_path(&path_of(url).to_string_lossy()))
}

/// A fetch's answer for the file at `path` (its status, its type, its body in base64): a regular file's only (a
/// folder, a device or a pipe is not found).
pub fn fetch_path(path: &str) -> String {
    let path = Path::new(path);
    if !fs::metadata(path).is_ok_and(|m| m.is_file()) {
        return "{\"status\":404,\"statusText\":\"Not Found\",\"headers\":{}}".into();
    }
    match fs::read(path) {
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
    }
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
}
