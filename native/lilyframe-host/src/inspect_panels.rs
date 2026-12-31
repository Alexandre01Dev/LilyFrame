//! The inspector's panels beyond the elements and the console (docs/inspector.md): Network (what the page asked of the
//! network, and the resources its document loads), Application (its storage) and Sources (its site's files).
//!
//! What the page's scripts do is seen from inside its world: the helpers of `inspector/page-world/panels.js` wrap its
//! `fetch`, `XMLHttpRequest` and `WebSocket` and read its storage. The host installs them when a request needs them, or
//! before the page's scripts when the inspector opens with the page (`panels`, FrogLight's `--inspect`), so that the
//! requests of its loading are seen too. What the document itself loads (its stylesheets, scripts, images, fonts) is
//! read from its DOM and the site's files here.

use super::*;
use std::collections::HashSet;
use std::path::Path;

/// The helpers in the inspected page's world: `__lilyInspectNet` (the requests) and `__lilyInspectApp` (the storage).
pub fn panels() -> &'static str {
    super::ui_file("page-world/panels.js")
}
/// The name they are evaluated under (what a stack shows of them).
pub const PANELS_FILE: &str = "lilyframe-inspector-panels.js";

/// The host keeps the last thousand requests; past that the oldest tenth goes, and the UI is told to read them all again.
const MAX_LOG: usize = 1000;
/// The document's resources listed at most.
const MAX_RESOURCES: usize = 500;
/// A file the Sources panel shows, at most; a body read from the site for the Network panel, at most.
const MAX_SOURCE: u64 = 2 << 20;
const MAX_BODY: u64 = 1 << 20;
/// The site's files listed at most, and how deep.
const MAX_FILES: usize = 3000;
const MAX_DEPTH: usize = 12;

/// The requests seen so far, in the order they began, each with the `seq` of its last change: the UI asks for what
/// changed since the last `seq` it read (`network.list`), and reads them all again when the `epoch` moved (cleared).
#[derive(Default)]
pub struct NetLog {
    records: Vec<Json>,
    index: HashMap<String, usize>,
    seq: u64,
    epoch: u64,
    /// The document's resources listed already: not listed again after a clear (they were not loaded again).
    seen: HashSet<String>,
    /// The DOM the resources were last read from (its size), not read again while it stays.
    resources_key: Option<(usize, usize)>,
    /// Whether the page's world records its requests (its helpers answered, and recording is on).
    pub recording: bool,
}

impl NetLog {
    /// A request, new or changed.
    pub fn merge(&mut self, mut record: Json) {
        let Some(id) = record.get("id").and_then(Json::str).map(str::to_string) else { return };
        self.seq += 1;
        if let Json::Object(m) = &mut record {
            m.insert("seq".into(), n(self.seq as f64));
        }
        if let Some(&i) = self.index.get(&id) {
            self.records[i] = record;
            return;
        }
        if self.records.len() >= MAX_LOG {
            self.records.drain(..MAX_LOG / 10);
            self.index = self.records.iter().enumerate().filter_map(|(i, r)| Some((r.get("id")?.str()?.to_string(), i))).collect();
            self.epoch += 1;
        }
        self.index.insert(id, self.records.len());
        self.records.push(record);
    }

    pub fn clear(&mut self) {
        self.records.clear();
        self.index.clear();
        self.epoch += 1;
    }

    pub fn len(&self) -> usize {
        self.records.len()
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    pub fn get(&self, id: &str) -> Option<&Json> {
        self.index.get(id).map(|&i| &self.records[i])
    }

    /// The records changed after `since` (all of them when `epoch` is not the log's: it was cleared or trimmed since).
    pub fn changed_since(&self, epoch: Option<u64>, since: u64) -> (bool, Vec<Json>) {
        let since = if epoch == Some(self.epoch) { since } else { 0 };
        let seq = |r: &Json| r.get("seq").and_then(Json::num).unwrap_or(0.0) as u64;
        (since == 0, self.records.iter().filter(|r| seq(r) > since).cloned().collect())
    }
}

/// What kind of resource an element loads, by its tag and attributes, and the address it names (as written).
pub fn document_resources(dom: &Dom) -> Vec<(&'static str, String, String)> {
    fn walk(dom: &Dom, e: ElementId, out: &mut Vec<(&'static str, String, String)>, depth: usize) {
        if depth > 256 || out.len() >= MAX_RESOURCES {
            return;
        }
        let el = &dom[e];
        if el.is_text() {
            return;
        }
        let tag = el.local_name();
        let mut add = |kind: &'static str, value: Option<&str>| {
            if let Some(v) = value.map(str::trim).filter(|v| !v.is_empty()) {
                out.push((kind, v.to_string(), format!("<{tag}>")));
            }
        };
        match tag {
            "link" => {
                let rel = el.attr("rel").unwrap_or("").to_ascii_lowercase();
                let rels: Vec<&str> = rel.split_ascii_whitespace().collect();
                let kind = if rels.contains(&"stylesheet") {
                    Some("stylesheet")
                } else if rels.iter().any(|r| r.contains("icon")) {
                    Some("image")
                } else if rels.contains(&"manifest") {
                    Some("manifest")
                } else if rels.contains(&"modulepreload") {
                    Some("script")
                } else if rels.contains(&"preload") {
                    Some(match el.attr("as").unwrap_or("") {
                        "style" => "stylesheet",
                        "script" => "script",
                        "font" => "font",
                        "image" => "image",
                        "fetch" => "fetch",
                        _ => "other",
                    })
                } else {
                    None
                };
                if let Some(kind) = kind {
                    add(kind, el.attr("href"));
                }
            }
            "script" => add("script", el.attr("src")),
            "img" => add("image", el.attr("src")),
            "input" if el.attr("type").is_some_and(|t| t.eq_ignore_ascii_case("image")) => add("image", el.attr("src")),
            "video" => {
                add("media", el.attr("src"));
                add("image", el.attr("poster"));
            }
            "audio" | "source" | "track" => add("media", el.attr("src")),
            "iframe" | "frame" => add("document", el.attr("src")),
            "embed" => add("other", el.attr("src")),
            "object" => add("other", el.attr("data")),
            _ => {}
        }
        for &c in &el.children {
            walk(dom, c, out, depth + 1);
        }
    }
    let mut out = Vec::new();
    walk(dom, DOCUMENT, &mut out, 0);
    out
}

/// The addresses a stylesheet's text names: its `url(…)`s and `@import`s, with the kind each loads.
pub fn css_references(css: &str) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    let lower = css.to_ascii_lowercase();
    let mut at = 0;
    while let Some(i) = lower[at..].find("url(") {
        let start = at + i + 4;
        let Some(end) = css[start..].find(')') else { break };
        let raw = css[start..start + end].trim().trim_matches(|c| c == '"' || c == '\'').trim();
        at = start + end;
        if raw.is_empty() || raw.starts_with('#') {
            continue;
        }
        // `@import url(…)`: a stylesheet.
        let before = lower[..start - 4].trim_end();
        let kind = if before.ends_with("@import") { "stylesheet" } else { kind_of_extension(raw) };
        out.push((kind, raw.to_string()));
    }
    let mut at = 0;
    while let Some(i) = lower[at..].find("@import") {
        let rest = css[at + i + 7..].trim_start();
        at += i + 7;
        if let Some(q) = rest.chars().next().filter(|c| *c == '"' || *c == '\'')
            && let Some(end) = rest[1..].find(q)
        {
            out.push(("stylesheet", rest[1..1 + end].to_string()));
        }
    }
    out.truncate(MAX_RESOURCES);
    out
}

/// A font or an image, by the address's extension (what a stylesheet's `url()` loads).
fn kind_of_extension(url: &str) -> &'static str {
    match extension(url).as_str() {
        "woff" | "woff2" | "ttf" | "otf" | "eot" => "font",
        "css" => "stylesheet",
        _ => "image",
    }
}

fn extension(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or("");
    let name = path.rsplit('/').next().unwrap_or("");
    name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()
}

/// A file's media type, by its extension.
pub fn mime_of(path: &str) -> &'static str {
    match extension(path).as_str() {
        "html" | "htm" => "text/html",
        "css" => "text/css",
        "js" | "mjs" | "cjs" => "text/javascript",
        "json" | "map" => "application/json",
        "webmanifest" => "application/manifest+json",
        "xml" => "application/xml",
        "txt" | "md" => "text/plain",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "ico" => "image/x-icon",
        "bmp" => "image/bmp",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "wav" => "audio/wav",
        "wasm" => "application/wasm",
        "flet" | "moss" | "rs" | "ts" | "tsx" | "jsx" | "py" | "cs" | "toml" | "yaml" | "yml" | "sh" => "text/plain",
        _ => "application/octet-stream",
    }
}

/// Whether a media type is text, shown as such.
pub fn is_text_mime(mime: &str) -> bool {
    mime.starts_with("text/") || mime.ends_with("json") || mime.ends_with("xml") || mime == "image/svg+xml"
}

fn percent_decode(text: &str) -> String {
    let b = text.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
        if b[i] == b'%'
            && i + 2 < b.len()
            && let (Some(hi), Some(lo)) = (hex(b[i + 1]), hex(b[i + 2]))
        {
            out.push(hi * 16 + lo);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Where an address of the page leads: another origin (or nothing the host reads), a `data:` address, or a file of
/// the site (outside it: refused, as the compiler refuses it).
#[derive(Debug, PartialEq)]
pub enum Place {
    Remote,
    Data { bytes: usize, mime: String },
    File(String),
    Outside,
}

/// An address the page names (`href`, from `directory`), resolved against the site in `root`: its address as the page
/// sees it, and where it leads.
pub fn resolve(href: &str, directory: &str, root: &str) -> (String, Place) {
    let href = href.trim();
    if let Some(rest) = href.strip_prefix("data:") {
        let (head, data) = rest.split_once(',').unwrap_or((rest, ""));
        let base64 = head.ends_with(";base64");
        let mime = head.split(';').next().unwrap_or("").to_string();
        let bytes = if base64 { data.trim_end_matches('=').len() * 3 / 4 } else { percent_decode(data).len() };
        let shown: String = href.chars().take(96).collect();
        return (if shown.len() < href.len() { format!("{shown}…") } else { shown }, Place::Data { bytes, mime: if mime.is_empty() { "text/plain".into() } else { mime } });
    }
    if href.starts_with("//") {
        return (format!("https:{href}"), Place::Remote);
    }
    let scheme = href.split_once(':').map(|(s, _)| s).filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'-' || b == b'.'));
    let path = match scheme {
        Some(s) if s.eq_ignore_ascii_case("file") => crate::files::path_of(href).to_string_lossy().into_owned(),
        // (A Windows path, `C:\site\a.png`, has a one-letter "scheme".)
        Some(s) if s.len() > 1 => return (href.to_string(), Place::Remote),
        _ => {
            let bare = percent_decode(href.split(['?', '#']).next().unwrap_or(""));
            if bare.is_empty() {
                return (href.to_string(), Place::Outside);
            }
            if let Some(rest) = bare.strip_prefix('/') {
                format!("{}/{rest}", root.trim_end_matches(['/', '\\']))
            } else if scheme.is_some() {
                bare
            } else {
                format!("{}/{bare}", directory.trim_end_matches(['/', '\\']))
            }
        }
    };
    match crate::files::inside_site(root, &path) {
        Some(full) => {
            let full = lilyframe_compiler::site::os_path(&full).into_owned();
            (file_url(&full), Place::File(full))
        }
        None => {
            // `a/../b` read as the browser would, so the list shows where the file really is.
            let plain = lilyframe_compiler::site::os_path(&lilyframe_compiler::site::full_path(&path)).into_owned();
            (file_url(&plain), Place::Outside)
        }
    }
}

/// A resource's record, as a request's (docs/inspector.md, "Network"): loaded by the host with the document, so with
/// no timings of its own.
fn resource_record(kind: &str, href: &str, initiator: &str, directory: &str, root: &str) -> (String, Json, Option<String>) {
    // (A page from the web: its folder stands for its site, and what it names was asked of the browser, whose answers are
    // kept in another folder. Looked for beside the page, each was said 404.)
    if let Some(url) = lilyframe_compiler::site::asked_address(directory, href) {
        return asked_record(kind, url, initiator, |url| crate::electron::file_answered(url));
    }
    let (url, place) = resolve(href, directory, root);
    let mut mime = mime_of(&url).to_string();
    let mut file = None;
    let (state, status, status_text, size, error) = match place {
        Place::Remote => ("done", 0.0, "(another origin)", 0.0, ""),
        Place::Data { bytes, mime: m } => {
            mime = m;
            ("done", 200.0, "data", bytes as f64, "")
        }
        Place::File(full) => match lilyframe_compiler::held::stamp(&full) {
            Some((length, _)) => {
                file = Some(full);
                ("done", 200.0, "OK", length as f64, "")
            }
            None => ("failed", 404.0, "Not Found", 0.0, "net::ERR_FILE_NOT_FOUND"),
        },
        Place::Outside => ("failed", 0.0, "(blocked)", 0.0, "outside the site: not loaded"),
    };
    let id = format!("d:{url}");
    let record = obj(vec![
        ("id", s(id.clone())),
        ("kind", s(kind)),
        ("method", s("GET")),
        ("url", s(url)),
        ("state", s(state)),
        ("status", n(status)),
        ("statusText", s(status_text)),
        ("mime", s(mime)),
        ("size", n(size)),
        ("initiator", s(initiator)),
        ("start", n(0.0)),
        ("end", n(0.0)),
        ("document", Json::Bool(true)),
        ("error", s(error)),
    ]);
    (id, record, file)
}

/// The record of what a page from the web asked the browser for (`url`), by what it was answered: a file, none, or nothing
/// yet (a script linked ahead that nothing ran, a picture not shown).
fn asked_record(kind: &str, url: String, initiator: &str, answered: impl Fn(&str) -> Option<Option<String>>) -> (String, Json, Option<String>) {
    let file = answered(&url);
    let (state, status, status_text, size, error) = match &file {
        Some(Some(full)) => ("done", 200.0, "OK", lilyframe_compiler::held::stamp(full).map_or(0.0, |(length, _)| length as f64), ""),
        Some(None) => ("failed", 0.0, "(no answer)", 0.0, "not found, refused, or the network failed"),
        None => ("done", 0.0, "(not asked for)", 0.0, ""),
    };
    let id = format!("d:{url}");
    let record = obj(vec![
        ("id", s(id.clone())),
        ("kind", s(kind)),
        ("method", s("GET")),
        ("url", s(url.clone())),
        ("state", s(state)),
        ("status", n(status)),
        ("statusText", s(status_text)),
        ("mime", s(mime_of(&url).to_string())),
        ("size", n(size)),
        ("initiator", s(initiator)),
        ("start", n(0.0)),
        ("end", n(0.0)),
        ("document", Json::Bool(true)),
        ("web", Json::Bool(true)),
        ("error", s(error)),
    ]);
    (id, record, file.flatten())
}

/// The site's files, below `root`, in name order (folders first), skipping what no page loads: hidden folders,
/// `node_modules`, `target`, `bin`, `obj`. `(path relative to root, bytes)`, and whether the list was cut.
pub fn site_files(root: &Path) -> (Vec<(String, u64)>, bool) {
    fn walk(dir: &Path, rel: &str, depth: usize, out: &mut Vec<(String, u64)>, cut: &mut bool) {
        if depth > MAX_DEPTH {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(|e| (!e.file_type().is_ok_and(|t| t.is_dir()), e.file_name().to_ascii_lowercase()));
        for e in entries {
            if out.len() >= MAX_FILES {
                *cut = true;
                return;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let path = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
            // (A link is not followed: the site's files are the ones in its folder.)
            let Ok(kind) = e.file_type() else { continue };
            if kind.is_dir() {
                if !matches!(name.as_str(), "node_modules" | "target" | "bin" | "obj") {
                    walk(&e.path(), &path, depth + 1, out, cut);
                }
            } else if kind.is_file() {
                out.push((path, e.metadata().map(|m| m.len()).unwrap_or(0)));
            }
        }
    }
    let mut out = Vec::new();
    let mut cut = false;
    walk(root, "", 0, &mut out, &mut cut);
    (out, cut)
}

/// A file of the site as the Sources and Network panels show it: its text (at most `max` bytes of it), or, for an
/// image, its bytes in base64; for anything else only its size.
pub fn file_json(full: &str, max: u64) -> Result<Json, String> {
    let missing = || if Path::new(full).exists() { "not a file" } else { "no such file" };
    let (size, _) = lilyframe_compiler::held::stamp(full).ok_or_else(missing)?;
    let mime = mime_of(full);
    let mut fields = vec![("mime", s(mime)), ("size", n(size as f64))];
    let read = |limit: u64| -> Result<Vec<u8>, String> {
        use std::io::Read;
        let mut bytes = Vec::new();
        lilyframe_compiler::held::open(full).and_then(|f| f.take(limit).read_to_end(&mut bytes)).map_err(|e| e.to_string())?;
        Ok(bytes)
    };
    let looks_text = |b: &[u8]| !b.iter().take(4096).any(|&c| c == 0);
    if is_text_mime(mime) || (!mime.starts_with("image/") && !mime.starts_with("font/") && !mime.starts_with("audio/") && !mime.starts_with("video/")) {
        let bytes = read(max)?;
        if is_text_mime(mime) || looks_text(&bytes) {
            fields.push(("text", s(String::from_utf8_lossy(&bytes).into_owned())));
            fields.push(("truncated", Json::Bool(size > max)));
            return Ok(obj(fields));
        }
    }
    if mime.starts_with("image/") && size <= max {
        fields.push(("base64", s(crate::files::base64_encode(&read(max)?))));
    } else {
        fields.push(("binary", Json::Bool(true)));
    }
    Ok(obj(fields))
}

/// A file's address as the browser writes it: `file_href`, with what an address cannot hold as such (a space, `%`, `#`,
/// `?`, quotes, angle brackets, bytes above ASCII) escaped. `files::path_of` reads it back.
fn file_url(file: &str) -> String {
    let mut out = String::new();
    for &b in crate::live::file_href(file).as_bytes() {
        match b {
            b' ' | b'%' | b'#' | b'?' | b'"' | b'<' | b'>' | b'`' | 0..=0x1f | 0x7f..=0xff => out.push_str(&format!("%{b:02X}")),
            _ => out.push(b as char),
        }
    }
    out
}

/// A `style` or `script` element's text: the parser keeps it raw on the element itself; text children otherwise (an
/// element a script filled).
fn inline_text(dom: &Dom, e: ElementId) -> String {
    match &dom[e].text {
        Some(raw) => raw.clone(),
        None => dom[e].children.iter().filter(|&&c| dom[c].is_text()).filter_map(|&c| dom[c].text.as_deref()).collect(),
    }
}

impl Inspector {
    /// The page's site: its folder and the folder of its page, from the site the page was compiled from (a bundle has
    /// none); else from the address the host gave, when it is a file.
    pub(super) fn site_of(t: &Target) -> Option<(String, String)> {
        // (In this platform's form: the site's paths are kept in Windows' form, `site::full_path`.)
        let os = |p: &str| lilyframe_compiler::site::os_path(p).into_owned();
        if let Some((s, _)) = &t.scripts
            && let Some(l) = s.live.as_ref()
        {
            return Some((os(l.root()), os(l.directory())));
        }
        if let Some(l) = &t.live {
            return Some((os(l.root()), os(l.directory())));
        }
        let page = crate::files::path_of(&t.info.url);
        let folder = page.parent().filter(|_| page.is_file())?.to_string_lossy().into_owned();
        Some((folder.clone(), folder))
    }

    /// Calls one of the panels' helpers in the page's world, installing them first. A world that does not answer is
    /// given them again once (the page's world was made again since).
    pub(super) fn call_page(&mut self, t: &mut Target, function: &str, message: Json) -> Result<Json, String> {
        let Some((scripts, world)) = t.scripts.as_mut() else { return Err("the page runs no scripts".into()) };
        for attempt in 0..2 {
            if !self.panels {
                world.eval(panels(), PANELS_FILE)?;
                self.panels = true;
            }
            let answer = scripts.call_function(*world, t.view, function, &json::stringify(&message));
            let Some(parsed) = json::parse(&answer) else {
                if attempt == 0 {
                    self.panels = false;
                    continue;
                }
                return Err(format!("the page answered {answer:?}"));
            };
            return if parsed.get("ok").and_then(Json::boolean) == Some(true) {
                Ok(parsed)
            } else {
                Err(parsed.get("error").and_then(Json::str).unwrap_or("the page's helper failed").to_string())
            };
        }
        Err("the page's helpers could not be installed".into())
    }

    /// The document's resources not listed yet (its DOM read again only when it changed size, or when `all`).
    fn list_resources(&mut self, t: &Target, all: bool) {
        let Some(dom) = dom_of(&t.scripts, &t.live, t.view) else { return };
        let key = (dom.nodes.len(), t.view.page.nodes.len());
        if !all && self.net.resources_key == Some(key) {
            return;
        }
        self.net.resources_key = Some(key);
        let Some((root, directory)) = Self::site_of(t) else { return };
        let mut found: Vec<(String, Json, Option<String>, &'static str)> = Vec::new();
        // The page itself first.
        let page = crate::files::path_of(&t.info.url);
        if lilyframe_compiler::held::is_file(&page.to_string_lossy())
            && let Some(name) = page.file_name()
        {
            let full = page.to_string_lossy().into_owned();
            let (id, record, file) = match lilyframe_compiler::site::scheme_site_address(&lilyframe_compiler::site::full_path(&full)) {
                Some(url) => asked_record("document", url, "", |_| Some(Some(full.clone()))),
                None => resource_record("document", &name.to_string_lossy(), "", &directory, &root),
            };
            found.push((id, record, file, "document"));
        }
        for (kind, href, initiator) in document_resources(dom) {
            let (id, record, file) = resource_record(kind, &href, &initiator, &directory, &root);
            found.push((id, record, file, kind));
        }
        // What a stylesheet loads (its fonts, its images, the sheets it imports), from its folder; and what the
        // document's own `<style>`s load.
        let mut sheets: Vec<(String, String, String)> = found
            .iter()
            .filter(|f| f.3 == "stylesheet")
            .filter_map(|f| {
                let file = f.2.as_ref()?;
                let text = lilyframe_compiler::held::read(file).ok().filter(|b| b.len() as u64 <= MAX_SOURCE)?;
                let folder = Path::new(file).parent()?.to_string_lossy().into_owned();
                let name = Path::new(file).file_name()?.to_string_lossy().into_owned();
                Some((String::from_utf8_lossy(&text).into_owned(), folder, name))
            })
            .collect();
        for e in 0..dom.nodes.len() {
            if dom[e].local_name() == "style" && dom[e].parent.is_some() {
                sheets.push((inline_text(dom, e), directory.clone(), "<style>".into()));
            }
        }
        for (css, folder, name) in sheets {
            for (kind, href) in css_references(&css) {
                let (id, record, file) = resource_record(kind, &href, &name, &folder, &root);
                found.push((id, record, file, kind));
            }
        }
        for (id, record, _, _) in found.into_iter().take(MAX_RESOURCES) {
            if self.net.seen.insert(id) {
                self.net.merge(record);
            }
        }
    }

    /// `network.list {since, epoch}`: the requests and resources changed since `since` (all of them, `full`, when the
    /// log was cleared since `epoch`). `{epoch, seq, full, records, recording, scripts}`.
    pub(super) fn network_list(&mut self, t: &mut Target, r: &Json) -> Result<Json, String> {
        let epoch = r.get("epoch").and_then(Json::num).map(|e| e as u64);
        let since = r.get("since").and_then(Json::num).unwrap_or(0.0).max(0.0) as u64;
        self.list_resources(t, since == 0);
        if t.scripts.is_some() {
            let answer = self.call_page(t, "__lilyInspectNet", obj(vec![("op", s("drain"))]))?;
            self.net.recording = answer.get("recording").and_then(Json::boolean).unwrap_or(false);
            for record in answer.get("records").map(Json::array).unwrap_or_default() {
                self.net.merge(record.clone());
            }
        }
        let (full, records) = self.net.changed_since(epoch, since);
        Ok(obj(vec![
            ("epoch", n(self.net.epoch as f64)),
            ("seq", n(self.net.seq as f64)),
            ("full", Json::Bool(full)),
            ("records", Json::Array(records)),
            ("recording", Json::Bool(t.scripts.is_some() && self.net.recording)),
            ("scripts", Json::Bool(t.scripts.is_some())),
        ]))
    }

    /// `network.body {request}` (a record's `id`): what a request answered (`text`, or `base64` for an image), or a
    /// socket's last messages (`frames`). A resource of the document is read from the site.
    pub(super) fn network_body(&mut self, t: &mut Target, r: &Json) -> Result<Json, String> {
        let id = r.get("request").and_then(Json::str).ok_or("no request")?.to_string();
        if let Some(url) = id.strip_prefix("d:") {
            let (root, directory) = Self::site_of(t).ok_or("the page has no site")?;
            if lilyframe_compiler::site::asked_address(&directory, url).is_some_and(|asked| asked == url) {
                let page = crate::files::path_of(&t.info.url).to_string_lossy().into_owned();
                let its = lilyframe_compiler::site::scheme_site_address(&lilyframe_compiler::site::full_path(&page)).is_some_and(|a| a == url);
                let file = if its { Some(page) } else { crate::electron::file_answered(url).flatten() };
                return file_json(&file.ok_or("the page was given no file for this address")?, MAX_BODY);
            }
            let path = crate::files::path_of(url).to_string_lossy().into_owned();
            let full = crate::files::inside_site(&root, &path).ok_or("the resource is not a file of the site")?;
            return file_json(&lilyframe_compiler::site::os_path(&full), MAX_BODY);
        }
        let mut answer = self.call_page(t, "__lilyInspectNet", obj(vec![("op", s("body")), ("id", s(id))]))?;
        if let Json::Object(m) = &mut answer {
            m.remove("ok");
        }
        Ok(answer)
    }

    /// `network.clear`: the log emptied, in the page's world too.
    pub(super) fn network_clear(&mut self, t: &mut Target) -> Result<Json, String> {
        if t.scripts.is_some() {
            self.call_page(t, "__lilyInspectNet", obj(vec![("op", s("clear"))]))?;
        }
        self.net.clear();
        Ok(obj(vec![("epoch", n(self.net.epoch as f64))]))
    }

    /// `network.record {on}`: the page's world records its requests or stops.
    pub(super) fn network_record(&mut self, t: &mut Target, r: &Json) -> Result<Json, String> {
        let on = r.get("on").and_then(Json::boolean).unwrap_or(true);
        let answer = self.call_page(t, "__lilyInspectNet", obj(vec![("op", s("record")), ("on", Json::Bool(on))]))?;
        self.net.recording = answer.get("recording").and_then(Json::boolean).unwrap_or(on);
        Ok(obj(vec![("recording", Json::Bool(self.net.recording))]))
    }

    /// The Application panel's requests (`storage.*`, `idb.*`), answered by the page's world: its storage is there.
    pub(super) fn storage(&mut self, t: &mut Target, op: &str, r: &Json) -> Result<Json, String> {
        if t.scripts.is_none() {
            return Err("the page runs no scripts: it keeps no storage".into());
        }
        let kind = r.get("kind").and_then(Json::str).unwrap_or("local");
        if op.starts_with("storage.") && op != "storage.usage" && !matches!(kind, "local" | "session" | "cookies") {
            return Err(format!("no storage {kind}: local, session or cookies"));
        }
        let mut message = match r {
            Json::Object(m) => m.clone(),
            _ => BTreeMap::new(),
        };
        message.remove("id");
        let helper_op = match op {
            "storage.list" => "list",
            "storage.usage" => "usage",
            "storage.set" => "set",
            "storage.remove" => "remove",
            "storage.clear" => "clear",
            "idb.start" => "idb",
            "idb.result" => "idbResult",
            _ => return Err(format!("unknown request {op}")),
        };
        message.insert("op".into(), s(helper_op));
        let mut answer = self.call_page(t, "__lilyInspectApp", Json::Object(message))?;
        if let Json::Object(m) = &mut answer {
            m.remove("ok");
        }
        Ok(answer)
    }

    /// `sources.list`: the site's files, and the page's inline scripts and styles.
    pub(super) fn sources_list(&mut self, t: &mut Target) -> Result<Json, String> {
        let mut inline = Vec::new();
        if let Some(dom) = dom_of(&t.scripts, &t.live, t.view) {
            let (mut scripts, mut styles) = (0, 0);
            fn walk(dom: &Dom, e: ElementId, out: &mut Vec<(ElementId, bool)>, depth: usize) {
                if depth > 256 {
                    return;
                }
                let el = &dom[e];
                match el.local_name() {
                    "script" if el.attr("src").is_none() => out.push((e, true)),
                    "style" => out.push((e, false)),
                    _ => {}
                }
                for &c in &el.children {
                    walk(dom, c, out, depth + 1);
                }
            }
            let mut found = Vec::new();
            walk(dom, DOCUMENT, &mut found, 0);
            for (e, script) in found {
                let text = inline_text(dom, e);
                if text.trim().is_empty() {
                    continue;
                }
                let label = if script {
                    scripts += 1;
                    format!("(inline script {scripts})")
                } else {
                    styles += 1;
                    format!("(inline style {styles})")
                };
                inline.push(obj(vec![
                    ("node", s(NodeRef::Element(e).name())),
                    ("label", s(label)),
                    ("mime", s(if script { "text/javascript" } else { "text/css" })),
                    ("size", n(text.len() as f64)),
                ]));
            }
        }
        let Some((root, directory)) = Self::site_of(t) else {
            return Ok(obj(vec![("root", Json::Null), ("files", Json::Array(Vec::new())), ("inline", Json::Array(inline))]));
        };
        let (files, cut) = site_files(Path::new(&root));
        // Compared as the file system names them: the site may have been given by a roundabout path (`../site`, a
        // link such as macOS's /var for /private/var) and the page's address by its real one.
        let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let site = real(Path::new(&root));
        let relative = |p: &Path| real(p).strip_prefix(&site).ok().map(|p| p.to_string_lossy().replace('\\', "/"));
        let page = relative(&crate::files::path_of(&t.info.url));
        let directory = relative(Path::new(&directory));
        Ok(obj(vec![
            ("root", s(Path::new(&root).file_name().map_or_else(|| root.clone(), |n| n.to_string_lossy().into_owned()))),
            ("page", page.map_or(Json::Null, s)),
            ("directory", directory.map_or(Json::Null, s)),
            ("files", Json::Array(files.into_iter().map(|(p, size)| obj(vec![("mime", s(mime_of(&p))), ("path", s(p)), ("size", n(size as f64))])).collect())),
            ("truncated", Json::Bool(cut)),
            ("inline", Json::Array(inline)),
        ]))
    }

    /// `sources.read {path}` (relative to the site's folder) or `{node}` (an inline script or style): its text.
    pub(super) fn sources_read(&mut self, t: &mut Target, r: &Json) -> Result<Json, String> {
        if let Some(NodeRef::Element(e)) = r.get("node").and_then(Json::str).and_then(NodeRef::parse) {
            let dom = dom_of(&t.scripts, &t.live, t.view).ok_or("the page has no DOM")?;
            if e >= dom.nodes.len() || !matches!(dom[e].local_name(), "script" | "style") {
                return Err("not an inline script or style".into());
            }
            let text = inline_text(dom, e);
            let mime = if dom[e].local_name() == "script" { "text/javascript" } else { "text/css" };
            return Ok(obj(vec![("mime", s(mime)), ("size", n(text.len() as f64)), ("text", s(text)), ("truncated", Json::Bool(false))]));
        }
        let rel = r.get("path").and_then(Json::str).ok_or("no path")?;
        let (root, _) = Self::site_of(t).ok_or("the page has no site")?;
        let full = crate::files::inside_site(&root, &format!("{}/{}", root.trim_end_matches(['/', '\\']), rel.trim_start_matches('/')))
            .ok_or("not a file of the site")?;
        file_json(&lilyframe_compiler::site::os_path(&full), MAX_SOURCE)
    }
}

#[cfg(test)]
#[path = "inspect_panels_tests.rs"]
mod tests;
