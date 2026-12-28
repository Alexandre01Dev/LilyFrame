//! Where an address's answer is kept for its window, and which of the app's filters an address matches.
//!
//! A page and the files it names are kept as unbound-electron keeps a scheme's files: the app's bytes written to a
//! spool folder that mirrors the addresses (`http://tauri.localhost/assets/a.js` is
//! `<spool>/http/tauri.localhost/assets/a.js`), which the window maps back to its addresses (INIT's `schemeSite`).

use std::path::{Path, PathBuf};

/// A fresh mirror for each answer. The window already coalesces identical requests. Distinct
/// replies must never replace a file still being read, or claim a previous file as a directory.
/// The first component is removed by the window's scheme-site mapping, never sent to the handler.
pub fn answer_file(site: &Path, url: &url::Url) -> Option<PathBuf> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    file_of(&site.join(format!(".unbound-answer-{id}")), url)
}

/// The folder that stands for `url`'s origin in the spool (`<spool>/<scheme>/<host>`, `<host>+<port>` for an address
/// that names a port other than its scheme's), and the origin it stands for. Two servers of one host on two ports
/// are two origins: their files never share a folder (`localhost:8080/app.js` is not `localhost:3000/app.js`).
pub fn site_of(spool: &Path, url: &url::Url) -> Option<(PathBuf, String)> {
    let host = url.host_str().unwrap_or("");
    if !safe_name(url.scheme()) || !(host.is_empty() || safe_name(host)) {
        return None;
    }
    let mut root = spool.join(url.scheme());
    root.push(match (host.is_empty(), url.port()) {
        (true, _) => "_".to_owned(),
        (false, Some(p)) => format!("{host}+{p}"),
        (false, None) => host.to_owned(),
    });
    let base = match url.port() {
        Some(p) => format!("{}://{}:{p}", url.scheme(), host),
        None => format!("{}://{}", url.scheme(), host),
    };
    Some((root, base))
}

/// The file `url`'s answer is kept in under its site: its path's names, `index.html` for a folder's address. None
/// for a path that would leave the site (`..`, a drive, a separator inside a name).
pub fn file_of(site: &Path, url: &url::Url) -> Option<PathBuf> {
    let mut file = site.to_path_buf();
    let path = url.path();
    let names: Vec<&str> = path.split('/').filter(|n| !n.is_empty()).collect();
    for name in &names {
        let name = percent_decode(name)?;
        if name == "." || name == ".." || name.contains(['\\', '/', ':', '\0']) {
            return None;
        }
        file.push(name);
    }
    if names.is_empty() || path.ends_with('/') {
        file.push("index.html");
    }
    Some(file)
}

/// The address a spool's page is opened at: the page's file name within its site.
pub fn page_name(site: &Path, file: &Path) -> Option<String> {
    let rest = file.strip_prefix(site).ok()?;
    Some(rest.to_string_lossy().replace('\\', "/"))
}

/// WebView2's filter match: `*` stands for any run of characters, the rest is compared without case.
pub fn matches(pattern: &str, uri: &str) -> bool {
    let p: Vec<char> = pattern.to_lowercase().chars().collect();
    let s: Vec<char> = uri.to_lowercase().chars().collect();
    let (mut pi, mut si) = (0usize, 0usize);
    let mut star: Option<(usize, usize)> = None;
    while si < s.len() {
        if pi < p.len() && p[pi] == '*' {
            star = Some((pi, si));
            pi += 1;
        } else if pi < p.len() && p[pi] == s[si] {
            pi += 1;
            si += 1;
        } else if let Some((sp, ss)) = star {
            pi = sp + 1;
            si = ss + 1;
            star = Some((sp, ss + 1));
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

/// The file a virtual host mapping (`SetVirtualHostNameToFolderMapping`) gives `url`: an http or https address whose
/// host is one of `hosts` (compared without case), its path's names under that host's folder, `index.html` for a
/// folder's address. None for another address or a path that would leave the folder.
pub fn mapped_file(hosts: &[(String, PathBuf)], url: &url::Url) -> Option<PathBuf> {
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let host = url.host_str()?.to_ascii_lowercase();
    let (_, folder) = hosts.iter().find(|(h, _)| *h == host)?;
    file_of(folder, url)
}

/// The type a mapped file is served as, by its extension (what a browser would be told of the common ones).
pub fn content_type(file: &Path) -> &'static str {
    let ext = file.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "html" | "htm" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" | "map" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "wasm" => "application/wasm",
        "txt" => "text/plain; charset=utf-8",
        "xml" => "application/xml",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        _ => "application/octet-stream",
    }
}

fn safe_name(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'+')) && s != "." && s != ".."
}

fn percent_decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replies_never_overwrite_another_document_or_variant() {
        let root = std::env::temp_dir().join(format!("unbound-replies-{}", std::process::id()));
        let mut files = Vec::new();
        for path in ["catalogue", "catalogue/42", "style.css?v=1", "style.css?v=2", "catalogue"] {
            let url = url::Url::parse(&format!("https://example.test/{path}")).unwrap();
            let (site, base) = site_of(&root, &url).unwrap();
            assert_eq!(base, "https://example.test");
            let file = answer_file(&site, &url).unwrap();
            assert!(file.starts_with(&site));
            assert!(!files.contains(&file));
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, files.len().to_string()).unwrap();
            files.push(file);
        }
        for (i, file) in files.iter().enumerate() {
            assert_eq!(std::fs::read_to_string(file).unwrap(), i.to_string());
        }
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn virtual_hosts_map_to_their_folder_only() {
        let hosts = vec![("appassets.example".to_owned(), PathBuf::from("C:/app/assets"))];
        let at = |u: &str| mapped_file(&hosts, &url::Url::parse(u).unwrap());
        assert_eq!(at("https://AppAssets.example/js/a.js"), Some(PathBuf::from("C:/app/assets").join("js").join("a.js")));
        assert_eq!(at("http://appassets.example/"), Some(PathBuf::from("C:/app/assets").join("index.html")));
        assert_eq!(at("https://appassets.example/a%20b.png"), Some(PathBuf::from("C:/app/assets").join("a b.png")));
        assert_eq!(at("https://appassets.example/%2e%2e/secret"), Some(PathBuf::from("C:/app/assets").join("secret")), "never above the folder");
        assert_eq!(at("https://other.example/a.js"), None);
        assert_eq!(at("file:///C:/app/assets/a.js"), None);
        assert_eq!(content_type(Path::new("x/a.JS")), "text/javascript; charset=utf-8");
        assert_eq!(content_type(Path::new("x/a")), "application/octet-stream");
    }

    #[test]
    fn filters_match_as_webview2_does() {
        assert!(matches("http://tauri.localhost/*", "http://tauri.localhost/"));
        assert!(matches("http://tauri.localhost/*", "http://TAURI.localhost/assets/a.js"));
        assert!(!matches("http://tauri.localhost/*", "http://ipc.localhost/cmd"));
        assert!(matches("*", "https://example.com/"));
        assert!(matches("http://*.localhost/*", "http://ipc.localhost/plugin%3Aevent%7Clisten"));
        assert!(!matches("http://tauri.localhost/", "http://tauri.localhost/x"));
    }

    #[test]
    fn each_port_of_a_host_has_its_own_folder() {
        let spool = Path::new("spool");
        let at = |u: &str| site_of(spool, &url::Url::parse(u).unwrap()).unwrap();
        let (a, a_base) = at("http://localhost:8080/app.js");
        let (b, b_base) = at("http://localhost:3000/app.js");
        assert_ne!(a, b, "two ports, two origins");
        assert_eq!(a, spool.join("http").join("localhost+8080"));
        assert_eq!((a_base.as_str(), b_base.as_str()), ("http://localhost:8080", "http://localhost:3000"));
        // A scheme's own port is no port: the address keeps the folder it had.
        assert_eq!(at("https://www.twitch.tv:443/popout/").0, spool.join("https").join("www.twitch.tv"));
        assert_eq!(at("http://tauri.localhost/").0, spool.join("http").join("tauri.localhost"));
    }

    #[test]
    fn a_page_is_kept_in_its_site() {
        let spool = Path::new("spool");
        let url = url::Url::parse("http://tauri.localhost/").unwrap();
        let (site, base) = site_of(spool, &url).unwrap();
        assert_eq!(base, "http://tauri.localhost");
        let file = file_of(&site, &url).unwrap();
        assert_eq!(page_name(&site, &file).unwrap(), "index.html");
        // (The URL parser resolves dot segments, `%2e%2e` among them, as the WHATWG URL standard says: the path cannot
        // climb above its site.)
        let climbing = url::Url::parse("http://tauri.localhost/a/%2e%2e/%2e%2e/x").unwrap();
        assert_eq!(file_of(&site, &climbing).unwrap(), site.join("x"));
    }
}
