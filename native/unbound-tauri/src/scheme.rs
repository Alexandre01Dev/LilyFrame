//! Which of the app's protocols answers an address, and where its answer is kept for the window.
//!
//! Tauri registers its protocols by name (`tauri`, `ipc`, `asset`…). A webview addresses them as `<name>://localhost/…`
//! on macOS and Linux, and as `http://<name>.localhost/…` (`https` with `use_https_scheme`) on Windows and Android,
//! where WebView2 serves custom schemes badly: Tauri's own code and scripts pick the form by platform. Both forms are
//! the same protocol here.
//!
//! A page and the files it names are answered as unbound-electron answers a scheme's files: the handler's bytes written
//! to a spool folder that mirrors the addresses (`tauri://localhost/assets/a.js` is `<spool>/tauri/localhost/assets/a.js`),
//! so that the window reads relative addresses from the same place and asks for each one as it needs it (the window
//! maps the folder back to its addresses: INIT's `schemeSite`).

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

/// The protocol of `names` that answers `url`, if any.
pub fn protocol_of<'a>(url: &url::Url, names: impl IntoIterator<Item = &'a String>) -> Option<&'a String> {
    let scheme = url.scheme();
    let host = url.host_str().unwrap_or("");
    let web = scheme == "http" || scheme == "https";
    names.into_iter().find(|name| {
        if web {
            host.strip_suffix(".localhost").is_some_and(|n| n.eq_ignore_ascii_case(name))
        } else {
            scheme.eq_ignore_ascii_case(name)
        }
    })
}

/// The address the protocol's handler is given: `<name>://localhost/…` whichever form the page used, as wry gives it
/// (Tauri's handlers strip `tauri://localhost` from it; given `http://tauri.localhost/main.js`, its asset handler
/// answered `index.html`).
pub fn handler_uri(url: &url::Url, name: &str) -> String {
    if matches!(url.scheme(), "http" | "https") {
        let query = url.query().map(|q| format!("?{q}")).unwrap_or_default();
        format!("{name}://localhost{}{query}", url.path())
    } else {
        url.as_str().to_owned()
    }
}

/// The folder that stands for `url`'s origin in the spool (`<spool>/<scheme>/<host>`), and the origin it stands for.
pub fn site_of(spool: &Path, url: &url::Url) -> Option<(PathBuf, String)> {
    let host = url.host_str().unwrap_or("");
    if !safe_name(url.scheme()) || !(host.is_empty() || safe_name(host)) {
        return None;
    }
    let mut root = spool.join(url.scheme());
    root.push(if host.is_empty() { "_" } else { host });
    let base = match url.port() {
        Some(p) => format!("{}://{}:{p}", url.scheme(), host),
        None => format!("{}://{}", url.scheme(), host),
    };
    Some((root, base))
}

/// The file `url`'s answer is kept in under its site (`site_of`): its path's names, `index.html` for a folder's
/// address. None for a path that would leave the site (`..`, a drive, a separator inside a name).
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

    fn u(s: &str) -> url::Url {
        url::Url::parse(s).unwrap()
    }

    #[test]
    fn both_forms_of_a_protocol_are_its() {
        let names = vec!["tauri".to_string(), "ipc".to_string()];
        assert_eq!(protocol_of(&u("tauri://localhost/index.html"), &names).map(String::as_str), Some("tauri"));
        assert_eq!(protocol_of(&u("http://tauri.localhost/index.html"), &names).map(String::as_str), Some("tauri"));
        assert_eq!(protocol_of(&u("https://ipc.localhost/greet"), &names).map(String::as_str), Some("ipc"));
        assert_eq!(protocol_of(&u("http://example.com/"), &names), None);
        assert_eq!(protocol_of(&u("http://localhost/"), &names), None);
        assert_eq!(protocol_of(&u("asset://localhost/x"), &names), None);
    }

    #[test]
    fn handlers_are_given_the_custom_form() {
        assert_eq!(handler_uri(&u("http://tauri.localhost/main.js?v=2"), "tauri"), "tauri://localhost/main.js?v=2");
        assert_eq!(handler_uri(&u("https://ipc.localhost/greet"), "ipc"), "ipc://localhost/greet");
        assert_eq!(handler_uri(&u("tauri://localhost/"), "tauri"), "tauri://localhost/");
    }

    #[test]
    fn files_mirror_addresses_and_stay_in_their_site() {
        let spool = Path::new("spool");
        let (site, base) = site_of(spool, &u("http://tauri.localhost/a/b.js?x=1")).unwrap();
        assert_eq!(site, Path::new("spool").join("http").join("tauri.localhost"));
        assert_eq!(base, "http://tauri.localhost");
        assert_eq!(file_of(&site, &u("http://tauri.localhost/")).unwrap(), site.join("index.html"));
        assert_eq!(file_of(&site, &u("http://tauri.localhost/assets/a%20b.js")).unwrap(), site.join("assets").join("a b.js"));
        assert_eq!(file_of(&site, &u("http://tauri.localhost/docs/")).unwrap(), site.join("docs").join("index.html"));
        // (The URL parser resolves `%2e%2e` itself: what is left inside a name is refused.)
        assert_eq!(file_of(&site, &u("http://tauri.localhost/a/%2e%2e/%2e%2e/x")).unwrap(), site.join("x"));
        assert!(file_of(&site, &u("http://tauri.localhost/a%2F..%2F..%2Fx")).is_none());
        assert!(file_of(&site, &u("http://tauri.localhost/a%5cb")).is_none());
        assert_eq!(page_name(&site, &site.join("assets").join("i.html")).unwrap(), "assets/i.html");
        let (site, base) = site_of(spool, &u("tauri://localhost/")).unwrap();
        assert_eq!(site, Path::new("spool").join("tauri").join("localhost"));
        assert_eq!(base, "tauri://localhost");
    }
}
