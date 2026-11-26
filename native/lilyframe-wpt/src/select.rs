//! Which files of a web-platform-tests checkout are test pages, which domain each belongs to, and which of them the
//! bench tries (the others are counted, with why they are not tried: a rate is never over the tried pages alone).

use std::path::Path;

/// A page of the checkout: its path from the root (forward slashes), its domain, and why it is not tried (None: tried).
pub struct TestPage {
    pub path: String,
    pub domain: String,
    pub skipped: Option<&'static str>,
    /// A reftest (`rel=match`): its reference's address as written.
    pub reference: Option<String>,
}

/// Folders that hold no test of their own (what tests load).
const SUPPORT: &[&str] = &["support", "resources", "reference", "references", "tools", "fonts", "images", "vendor-imports", "work-in-progress"];
/// Folders whose tests check no layout (the C# bench leaves them out too).
const NOT_LAYOUT: &[&str] = &["interactive", "parsing", "getcomputedstyle", "animation", "animations", "inheritance", "idlharness"];

/// The domain of a page: `css/css-flexbox`, `css/CSS2/floats`, else its first folder (`mathml`, `svg`).
pub fn domain_of(path: &str) -> String {
    let parts: Vec<&str> = path.split('/').collect();
    let n = match parts.as_slice() {
        ["css", "CSS2", _, _, ..] => 3,
        ["css", _, _, ..] => 2,
        _ => 1,
    };
    parts[..n.min(parts.len().saturating_sub(1)).max(1)].join("/")
}

fn walk(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        let name = e.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') {
            continue;
        }
        if p.is_dir() {
            walk(&p, out);
        } else {
            out.push(p);
        }
    }
}

fn attr_value<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find(name) {
        let at = from + i;
        from = at + name.len();
        if at > 0 && !lower.as_bytes()[at - 1].is_ascii_whitespace() {
            continue;
        }
        let rest = tag[at + name.len()..].trim_start();
        let Some(rest) = rest.strip_prefix('=') else { continue };
        let rest = rest.trim_start();
        return Some(match rest.chars().next() {
            Some(q @ ('"' | '\'')) => rest[1..].split(q).next().unwrap_or(""),
            _ => rest.split(|c: char| c.is_ascii_whitespace() || c == '>').next().unwrap_or(""),
        });
    }
    None
}

/// The reference a reftest names (`<link rel="match" href>`), and whether it has a `rel=mismatch`.
fn reftest_links(html: &str) -> (Option<String>, bool) {
    let lower = html.to_ascii_lowercase();
    let (mut reference, mut mismatch) = (None, false);
    let mut from = 0;
    while let Some(i) = lower[from..].find("<link") {
        let start = from + i;
        let end = lower[start..].find('>').map_or(lower.len(), |e| start + e);
        let tag = &html[start..end];
        match attr_value(tag, "rel").map(|r| r.trim().to_ascii_lowercase()).as_deref() {
            Some("match") if reference.is_none() => reference = attr_value(tag, "href").map(str::to_string),
            Some("mismatch") => mismatch = true,
            _ => {}
        }
        from = end;
    }
    (reference, mismatch)
}

/// Every test page under `folders` of the checkout `root` (paths from the root), sorted by path.
pub fn pages(root: &Path, folders: &[String]) -> Vec<TestPage> {
    let mut files = Vec::new();
    for folder in folders {
        walk(&root.join(folder), &mut files);
    }
    files.sort();
    files.dedup();
    let mut out = Vec::new();
    for file in files {
        let Ok(relative) = file.strip_prefix(root) else { continue };
        let path = relative.to_string_lossy().replace('\\', "/");
        let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
        if !matches!(ext.as_str(), "html" | "htm" | "xht" | "xhtml" | "svg") {
            continue;
        }
        let segments: Vec<&str> = path.split('/').collect();
        let folders = &segments[..segments.len() - 1];
        let stem = segments[segments.len() - 1].rsplit_once('.').map_or("", |s| s.0);
        // What tests load, and references: not pages of the domain.
        if folders.iter().any(|d| SUPPORT.contains(d))
            || stem.starts_with("ref-")
            || stem.contains("-ref")
            || stem.ends_with("-notref")
            || stem.ends_with("_ref")
            || stem.contains("-expected")
        {
            continue;
        }
        let domain = domain_of(&path);
        let mut page = TestPage { path: path.clone(), domain, skipped: None, reference: None };
        if ext == "svg" {
            // An SVG document has no body whose elements have boxes: only a picture judges it.
            page.skipped = Some("an SVG document (no element boxes; a picture judges it)");
        } else if folders.contains(&"crashtests") || stem.ends_with("-crash") {
            page.skipped = Some("a crash test");
        } else if stem.contains("-manual") {
            page.skipped = Some("a manual test");
        } else if folders.iter().any(|d| NOT_LAYOUT.contains(d)) {
            page.skipped = Some("a folder of tests that check no layout (parsing, computed style, animation, interaction)");
        } else {
            let html = String::from_utf8_lossy(&std::fs::read(&file).unwrap_or_default()).into_owned();
            let (reference, mismatch) = reftest_links(&html);
            let reftest = reference.is_some() || mismatch;
            if !reftest && html.contains("testharness.js") && !html.contains("check-layout") && !html.contains("data-expected") {
                page.skipped = Some("a script-only test (testharness without layout expectations)");
            }
            page.reference = reference;
        }
        out.push(page);
    }
    out
}

/// `*` and `?` wildcards over the whole path when the pattern has one, else a substring; ASCII case ignored.
pub fn matches(pattern: &str, path: &str) -> bool {
    let (p, s) = (pattern.to_ascii_lowercase(), path.to_ascii_lowercase());
    if !p.contains(['*', '?']) {
        return s.contains(&p);
    }
    let (p, s): (Vec<char>, Vec<char>) = (p.chars().collect(), s.chars().collect());
    let (mut pi, mut si, mut star, mut mark) = (0, 0, None, 0);
    while si < s.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == s[si]) {
            pi += 1;
            si += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = si;
            pi += 1;
        } else if let Some(st) = star {
            pi = st + 1;
            mark += 1;
            si = mark;
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|&c| c == '*')
}

/// The folders of the checkout that hold tests the bench knows how to try: every folder of `css/` and, beside it,
/// `mathml` and `svg`.
pub fn default_folders(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(root.join("css")) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if e.path().is_dir() && !SUPPORT.contains(&name.as_str()) {
                out.push(format!("css/{name}"));
            }
        }
    }
    for top in ["mathml", "svg"] {
        if root.join(top).is_dir() {
            out.push(top.to_string());
        }
    }
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domains_and_patterns() {
        assert_eq!(domain_of("css/css-flexbox/abspos/a.html"), "css/css-flexbox");
        assert_eq!(domain_of("css/CSS2/floats/a.xht"), "css/CSS2/floats");
        assert_eq!(domain_of("css/CSS2/a.xht"), "css/CSS2");
        assert_eq!(domain_of("mathml/relations/a.html"), "mathml");
        assert!(matches("flex-basis", "css/css-flexbox/flex-basis-001.html"));
        assert!(matches("css/*/align-*.html", "css/css-flexbox/align-items-001.html"));
        assert!(!matches("css/*/align-*.xht", "css/css-flexbox/align-items-001.html"));
        assert_eq!(reftest_links("<link rel='match' href=\"a-ref.html\">").0.as_deref(), Some("a-ref.html"));
        assert_eq!(reftest_links("<LINK REL=match HREF=reference/b.html >").0.as_deref(), Some("reference/b.html"));
    }
}
