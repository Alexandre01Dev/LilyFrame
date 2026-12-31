//! Single-page application bundles. A standard LFB picture is followed by a versioned application section.
//! Only the named native library, web resources and compiled UI inputs travel with it. Loading a bundle
//! never adds a capability. In particular Froglet still requires an explicit grant from the host.
use lilyframe_host::bundle::{self, Reader};
use lilyframe_host::prepared::{Cache, Part, Stage, Store};
use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

const MAGIC: &[u8; 4] = b"LFA1";
const MAX: usize = 256 << 20;
const MAX_COMPONENT: usize = 96 << 20;
const LIMIT: usize = 100_000;
const ASSET: u8 = 64;
const PICTURES: u8 = 65;
// A macOS packager can move the sole native image next to app.lfb before
// signing. Its key is the same site-relative path, its value the SHA-256.
#[cfg(target_os = "macos")]
const SIGNED_IMAGE: u8 = 66;
const END: &[u8] = b"END\0\0\0\0\0\0\0\0\0\0\0\0\0";

fn kind(p: Part) -> u8 {
    match p {
        Part::Html { xml, scripting } => (xml as u8) | ((scripting as u8) << 1),
        Part::Styling => 4,
        Part::Linked => 5,
        Part::Selectors => 6,
        Part::Inline => 7,
        Part::Render => 8,
        Part::Page => 9,
        Part::Metrics => 10,
    }
}

#[derive(Default)]
struct Table {
    parts: BTreeMap<u8, BTreeMap<Vec<u8>, Vec<u8>>>,
    count: usize,
    bytes: usize,
    failure: Option<String>,
}

impl Table {
    fn insert(&mut self, tag: u8, key: &[u8], data: &[u8]) -> Result<(), String> {
        self.put(tag, key, Cow::Borrowed(data))
    }

    fn put(&mut self, tag: u8, key: &[u8], data: Cow<'_, [u8]>) -> Result<(), String> {
        if key.len() > 16 << 20 || data.len() > MAX_COMPONENT || (data.is_empty() && tag != ASSET) {
            return Err(format!("invalid size of compiled component {tag}"));
        }
        let entries = self.parts.entry(tag).or_default();
        if let Some(old) = entries.get(key) {
            return if old.as_slice() == data.as_ref() { Ok(()) } else { Err(format!("conflicting compiled inputs for component {tag}")) };
        }
        if self.count >= LIMIT || self.bytes + key.len() + data.len() + 9 > MAX {
            return Err("application bundle exceeds its limits".into());
        }
        self.count += 1;
        self.bytes += 9 + key.len() + data.len();
        entries.insert(key.to_vec(), data.into_owned());
        Ok(())
    }

    fn get(&self, tag: u8, key: &[u8]) -> Option<&[u8]> {
        self.parts.get(&tag)?.get(key).map(Vec::as_slice)
    }
}

// An explicit trusted base is a read-through cache. Only entries requested
// by this build are copied to the result. Name-based entries (page, linked
// sheets, assets) must always be reconstructed from current site inputs.
pub struct Build {
    table: Mutex<Table>,
    previous: Option<Arc<Packed>>,
    reused: AtomicUsize,
    /// For FrogLight Lite, which shows the page from its picture alone: that picture, and whether the page is still; or why
    /// it has none. `None` where the page is not asked to be shown so.
    picture: Option<Mutex<Result<(Vec<u8>, bool), String>>>,
    /// The configuration files the command names (`--carry`).
    carry: Vec<String>,
}

impl Store for Build {
    fn stage(&self) -> Stage {
        Stage::Build
    }
    fn enabled(&self, _: Part) -> bool {
        true
    }
    fn load(&self, part: Part, key: &[u8]) -> Option<Vec<u8>> {
        let tag = kind(part);
        let mut current = self.table.lock().ok()?;
        if let Some(value) = current.get(tag, key) {
            return Some(value.to_vec());
        }
        // Exact source bytes for CSS. Render and metrics use their own
        // complete structural and font fingerprints.
        if !matches!(part, Part::Styling | Part::Selectors | Part::Inline | Part::Render | Part::Metrics) {
            return None;
        }
        let data = self.previous.as_ref()?.parts.get(tag, key)?;
        current.insert(tag, key, data).ok()?;
        self.reused.fetch_add(1, Ordering::Relaxed);
        Some(data.to_vec())
    }
    fn skipped(&self, part: Part) {
        self.table.lock().unwrap().failure = Some(format!("cannot prepare {part:?}"));
    }
    fn save(&self, part: Part, key: &[u8], data: &[u8]) {
        let mut table = self.table.lock().unwrap();
        if let Err(e) = table.insert(kind(part), key, data) {
            table.failure = Some(e);
        }
    }
    fn check(&self) -> Result<(), String> {
        self.table.lock().unwrap().failure.clone().map_or(Ok(()), Err)
    }
    fn wants_picture(&self) -> bool {
        self.picture.is_some()
    }
    fn picture(&self, made: Result<(Vec<u8>, bool), String>) {
        if let Some(picture) = &self.picture {
            *picture.lock().unwrap() = made;
        }
    }
}

fn blob(bytes: &mut Vec<u8>, data: &[u8]) {
    bytes.extend_from_slice(&(data.len() as u32).to_le_bytes());
    bytes.extend_from_slice(data);
}

fn take<'a>(r: &mut Reader<'a>) -> Result<&'a [u8], String> {
    let len = r.u32().ok_or("truncated length")? as usize;
    r.bytes(len).ok_or_else(|| "truncated application data".into())
}

fn clean(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 4096
        && name.split('/').count() <= 64
        && name.split('/').all(|c| {
            let head = c.split('.').next().unwrap_or("").trim_end().to_ascii_uppercase();
            !c.is_empty()
                && !c.ends_with(['.', ' '])
                && !c.contains(['\\', ':', '\0', '*', '?', '"', '<', '>', '|'])
                && !c.chars().any(|ch| ch.is_control())
                && !matches!(head.as_str(), "CON" | "NUL" | "PRN" | "AUX" | "CONIN$" | "CONOUT$")
                && !head.strip_prefix("COM").or_else(|| head.strip_prefix("LPT")).is_some_and(|s| {
                    matches!(s, "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³")
                })
        })
}

fn valid_page(page: &str) -> bool {
    clean(page) && !page.contains('#') && matches!(page.rsplit_once('.').map(|e| e.1), Some("html" | "htm" | "xhtml" | "xht"))
}

fn valid_size((w, h): (i32, i32)) -> bool {
    (1..=32768).contains(&w) && (1..=32768).contains(&h)
}

fn resource(name: &str) -> bool {
    if !clean(name) {
        return false;
    }
    if let Some(lib) = name.strip_prefix(".lily/froglet/") {
        return !lib.contains('/') && matches!(lib.rsplit_once('.').map(|x| x.1), Some("dylib" | "dll" | "so" | "fletbc"));
    }
    if name.split('/').any(|p| p.starts_with('.') || matches!(p, "node_modules" | "target" | "tests" | "test" | "obj")) {
        return false;
    }
    let lower = name.to_ascii_lowercase();
    // The project's own tools read these, never its page.
    let of_tools = matches!(lower.rsplit('/').next(), Some("package.json" | "package-lock.json" | "tsconfig.json" | "jsconfig.json"));
    !of_tools && !lower.contains(".test.") && !lower.contains(".spec.") && lower.rsplit_once('.').is_some_and(|(_, kind)| CARRIED.contains(&kind))
}

/// The kinds of files a page asks for while it runs, that a bundle carries: scripts, pictures, faces, sounds and films, then
/// what `fetch` reads and what a script adds (a style sheet, a fragment of HTML, the words of a film).
const CARRIED: &[&str] = &[
    "js", "mjs", "cjs", "wasm", "webmanifest", "svg", "ico", "png", "gif", "jpg", "jpeg", "webp", "avif", "bmp", "woff", "woff2", "ttf", "otf", "ttc",
    "wav", "ogg", "mp3", "m4a", "mp4", "webm", "json", "geojson", "txt", "csv", "tsv", "xml", "yaml", "yml", "toml", "md", "css", "html", "htm", "vtt",
    "pdf", "bin", "glb", "gltf", "hdr",
];

/// Of them, those a project more often keeps for its tools and for its authors, keys and notes among them, than for its page: in
/// a bundle when the page names them or the command does (`configuration_carried`).
const CONFIGURATION: &[&str] = &["yaml", "yml", "toml", "md"];

/// And those said as the bundle is made, for its author to see that none is private.
const DATA: &[&str] = &["json", "geojson", "txt", "csv", "tsv", "xml", "yaml", "yml", "toml", "md", "bin"];

fn is_of(name: &str, kinds: &[&str]) -> bool {
    name.rsplit_once('.').is_some_and(|(_, kind)| kinds.iter().any(|k| kind.eq_ignore_ascii_case(k)))
}

/// Whether a text of the page's names a file in quotes, as what it fetches: `'words.md'`, "/notes/words.md?2", `${base}/words.md`.
fn names(text: &[u8], file: &str) -> bool {
    let quote = |b: u8| matches!(b, b'"' | b'\'' | b'`');
    let last = file.rsplit('/').next().unwrap_or(file).as_bytes();
    let ends = text.windows(last.len()).enumerate().filter(|(_, w)| *w == last).map(|(at, _)| at + last.len());
    ends.into_iter().any(|end| {
        if !text.get(end).is_some_and(|&b| quote(b) || matches!(b, b'?' | b'#')) {
            return false;
        }
        let before = end - last.len();
        let from = before.saturating_sub(1024);
        let Some(start) = text[from..before].iter().rposition(|&b| quote(b) || b.is_ascii_whitespace()).filter(|&at| quote(text[from + at])) else { return false };
        let Ok(address) = std::str::from_utf8(&text[from + start + 1..end]) else { return false };
        if address.contains("://") || address.starts_with("//") {
            return false;
        }
        let path = address.rsplit(['}', '\\']).next().unwrap_or(address);
        let path = path.rsplit("./").next().unwrap_or(path).trim_start_matches('/');
        file == path || file.strip_suffix(path).is_some_and(|before| before.ends_with('/'))
    })
}

/// The configuration files that go in the bundle, of those the site has: the ones its pages and scripts name, and the ones the
/// command asks for (`words.md`, `notes/words.md`, `*.md`). An asked one that is not there is an error.
fn configuration_carried(found: &[String], asked: &[String], texts: &[&[u8]]) -> Result<Vec<String>, String> {
    let is_asked = |name: &str, ask: &str| ask.strip_prefix("*.").map_or(name == ask, |kind| is_of(name, &[kind]));
    if let Some(none) = asked.iter().find(|ask| !found.iter().any(|name| is_asked(name, ask))) {
        return Err(format!("--carry {none}: the site has no such {} file", CONFIGURATION.join(", ")));
    }
    let wanted = |name: &&String| asked.iter().any(|ask| is_asked(name, ask)) || texts.iter().any(|text| names(text, name));
    Ok(found.iter().filter(wanted).cloned().collect())
}

/// Names for a line of the build's report, the first `most` of them.
fn listed(names: &[String], most: usize) -> String {
    let more = names.len().saturating_sub(most);
    let shown = names[..names.len() - more].join(", ");
    if more > 0 { format!("{shown} and {more} more") } else { shown }
}

/// Check the complete set before creating the first file. A file cannot
/// also be a directory, even on a case-insensitive target filesystem.
fn check_assets<'a>(keys: impl Iterator<Item = &'a [u8]>) -> Result<(), String> {
    let mut names = HashSet::new();
    for key in keys {
        let name = std::str::from_utf8(key).map_err(|_| "invalid file name")?;
        if !resource(name) || !names.insert(name.to_lowercase()) {
            return Err("invalid or duplicate asset".into());
        }
    }
    for name in &names {
        if name.match_indices('/').any(|(i, _)| names.contains(&name[..i])) {
            return Err("asset used as a directory".into());
        }
    }
    Ok(())
}

fn asset(t: &mut Table, name: &str, path: &Path) -> Result<(), String> {
    if !resource(name) || !path.symlink_metadata().is_ok_and(|m| m.is_file() && m.len() <= MAX_COMPONENT as u64) {
        return Err(format!("invalid resource name {name}"));
    }
    let file = fs::File::open(path).map_err(|e| format!("{name}: {e}"))?;
    let mut bytes = Vec::new();
    file.take(MAX_COMPONENT as u64 + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    t.insert(ASSET, name.as_bytes(), &bytes)
}

/// Whether a file `resource` refuses is worth a word as the bundle is made: a hidden one is not.
fn left_out(name: &str) -> bool {
    clean(name) && !name.split('/').any(|p| p.starts_with('.'))
}

fn assets(root: &Path, table: &mut Table, dom: &lilyframe_host::scripts::Dom, asked: &[String]) -> Result<(), String> {
    let mut folders = vec![root.to_owned()];
    let (mut without, mut data, mut configuration) = (Vec::new(), Vec::new(), Vec::new());
    let mut scanned = 0;
    while let Some(dir) = folders.pop() {
        for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
            scanned += 1;
            if scanned > LIMIT {
                return Err("too many files in the distribution directory".into());
            }
            let entry = entry.map_err(|e| e.to_string())?;
            let ty = entry.file_type().map_err(|e| e.to_string())?;
            let path = entry.path();
            let relative = path.strip_prefix(root).map_err(|_| "asset outside distribution directory")?;
            let name = relative.to_str().ok_or("non-UTF8 asset path")?;
            // A backslash in a Unix filename is not a directory separator.
            if !cfg!(windows) && name.contains('\\') {
                return Err("non-portable asset path".into());
            }
            let name = name.replace('\\', "/");
            if ty.is_dir() {
                if resource(&format!("{name}/x.js")) {
                    folders.push(path);
                }
            } else if ty.is_file() && resource(&name) && is_of(&name, CONFIGURATION) {
                configuration.push(name);
            } else if ty.is_file() && resource(&name) {
                asset(table, &name, &path)?;
                if is_of(&name, DATA) {
                    data.push(name);
                }
            } else if ty.is_file() && left_out(&name) {
                without.push(name);
            }
        }
    }
    configuration.sort();
    let carried = {
        let pages = table.parts.get(&ASSET).into_iter().flatten().filter(|(name, _)| std::str::from_utf8(name).is_ok_and(|name| is_of(name, &["html", "htm", "js", "mjs", "cjs"])));
        configuration_carried(&configuration, asked, &pages.map(|(_, text)| text.as_slice()).collect::<Vec<_>>())?
    };
    for name in &carried {
        asset(table, name, &root.join(name))?;
    }
    configuration.retain(|name| !carried.contains(name));
    data.extend(carried);
    if !data.is_empty() {
        data.sort();
        eprintln!("froglight: data files in the bundle, which whoever has it can read: {}", listed(&data, 200));
    }
    if !configuration.is_empty() {
        eprintln!("froglight: not in the bundle, the page names none (--carry <name> takes one): {}", listed(&configuration, 12));
    }
    if !without.is_empty() {
        without.sort();
        eprintln!("froglight: not in the bundle: {}", listed(&without, 12));
    }
    if let Some(script) = lilyframe_host::froglet::script_of(&dom.document)? {
        let path = lilyframe_host::froglet::locate(root, &script)?;
        let name = path.file_name().and_then(|n| n.to_str()).ok_or("bad native library name")?;
        asset(table, &format!(".lily/froglet/{name}"), &path)?;
    }
    Ok(())
}

impl Build {
    /// `lite`: the page may be asked to be shown by FrogLight Lite.
    pub fn new(lite: bool, carry: Vec<String>) -> Arc<Self> {
        let previous = std::env::var_os("FROGLIGHT_BUILD_BASE").and_then(|path| {
            let file = fs::File::open(&path).ok()?;
            let meta = file.metadata().ok()?;
            if !meta.is_file() || meta.len() > MAX as u64 {
                return None;
            }
            let mut bytes = Vec::new();
            file.take(MAX as u64 + 1).read_to_end(&mut bytes).ok()?;
            let (app, _) = Application::parse(&bytes).ok()?;
            Some(app.data.clone())
        });
        let picture = lite.then(|| Mutex::new(Err("it was not compiled".into())));
        Arc::new(Self { table: Mutex::new(Table::default()), previous, reused: AtomicUsize::new(0), picture, carry })
    }

    /// The files of the application that hold scripts, by name, once it is written (`write`).
    pub fn code(&self) -> Vec<(String, String)> {
        let table = self.table.lock().unwrap();
        let files = table.parts.get(&ASSET).into_iter().flatten().filter_map(|(name, text)| Some((std::str::from_utf8(name).ok()?, text)));
        let holds = |name: &str| is_of(name, &["js", "mjs", "cjs", "html", "htm"]);
        files.filter(|(name, _)| holds(name)).map(|(name, text)| (name.to_owned(), String::from_utf8_lossy(text).into_owned())).collect()
    }

    /// Whether the page's compiled Froglet, once it is written with it, holds this word: the text of what it makes.
    pub fn froglet_holds(&self, word: &str) -> bool {
        let table = self.table.lock().unwrap();
        let mut files = table.parts.get(&ASSET).into_iter().flatten().filter(|(name, _)| name.starts_with(b".lily/froglet/"));
        files.any(|(_, library)| library.windows(word.len()).any(|w| w == word.as_bytes()))
    }

    /// Whether the compiler, DOM and node checks in live.rs found nothing in the page that changes by itself.
    pub fn static_eligible(&self) -> bool {
        self.picture.as_ref().is_some_and(|p| p.lock().unwrap().as_ref().is_ok_and(|p| p.1))
    }

    /// Only the page picture and the names of its fonts, without the live DOM or scripts; or why the page has none.
    pub fn static_page(&self) -> Result<Vec<u8>, String> {
        self.check()?;
        let picture = self.picture.as_ref().ok_or("missing precompiled nodes")?.lock().unwrap();
        picture.as_ref().map(|p| p.0.clone()).map_err(Clone::clone)
    }

    pub fn write(
        &self,
        output: &Path,
        site: &str,
        page: &str,
        app: bool,
        size: (i32, i32),
        opened: &lilyframe_host::Opened,
    ) -> Result<(), String> {
        self.check()?;
        if !valid_page(page) {
            return Err("build a relative HTML page without query or fragment".into());
        }
        if !valid_size(size) {
            return Err("invalid app dimensions".into());
        }
        let dom = opened.dom.as_ref().ok_or("the page lacks a DOM")?;
        let pictures = lilyframe_host::images::prepared::compile(site, &opened.view);
        self.check()?;
        if self.previous.is_some() {
            eprintln!("lfb: reused {} compiled components from the previous build", self.reused.load(Ordering::Relaxed));
        }
        let mut table = self.table.lock().unwrap();
        assets(Path::new(site), &mut table, dom, &self.carry)?;
        if let Some(files) = table.parts.get(&ASSET) {
            check_assets(files.keys().map(Vec::as_slice))?;
        }
        table.insert(PICTURES, &[], &pictures)?;
        let mut file = table.parts.get_mut(&kind(Part::Page)).and_then(|m| m.remove(&Vec::new())).ok_or("missing precompiled nodes")?;
        if !file.ends_with(END) || file.len() < 32 {
            return Err("malformed generated NODE bundle".into());
        }
        file[12..16].copy_from_slice(MAGIC);
        file.truncate(file.len() - END.len());
        let start = file.len();
        file.extend_from_slice(b"LAOT");
        file.extend_from_slice(&0u32.to_le_bytes());
        file.extend_from_slice(&0u64.to_le_bytes());
        blob(&mut file, page.as_bytes());
        file.push(app as u8);
        file.extend_from_slice(&size.0.to_le_bytes());
        file.extend_from_slice(&size.1.to_le_bytes());
        file.extend_from_slice(&((table.count - 1) as u32).to_le_bytes());
        for (&tag, items) in &table.parts {
            for (key, value) in items {
                file.push(tag);
                blob(&mut file, key);
                blob(&mut file, value);
            }
        }
        if file.len() > MAX - 24 {
            return Err("application bundle is too large".into());
        }
        let length = (file.len() - start - 16 + 8) as u64;
        file[start + 8..start + 16].copy_from_slice(&length.to_le_bytes());
        file.extend_from_slice(&lilyframe_host::bytecode::fnv1a64(&file).to_le_bytes());
        file.extend_from_slice(END);
        write_output(output, &file)?;
        let places = crate::own_places::OwnPlaces::of(site);
        for (&tag, items) in &table.parts {
            for (key, value) in items {
                let name = if tag == ASSET { String::from_utf8_lossy(key) } else { "the compiled page".into() };
                places.warn(&name, value);
            }
        }
        eprintln!(
            "froglight: built {} ({} bytes, {} assets, {} selectors, {} sheets, {} metric sets, {} raster bytes)",
            output.display(),
            file.len(),
            table.parts.get(&ASSET).map_or(0, BTreeMap::len),
            table.parts.get(&6).map_or(0, BTreeMap::len),
            table.parts.get(&4).map_or(0, BTreeMap::len) + table.parts.get(&5).map_or(0, BTreeMap::len),
            table.parts.get(&10).map_or(0, BTreeMap::len),
            pictures.len()
        );
        Ok(())
    }
}

fn write_output(path: &Path, data: &[u8]) -> Result<(), String> {
    if path.extension().and_then(|e| e.to_str()) != Some("lfb") {
        return Err("--build expects an output with extension .lfb".into());
    }
    if let Ok(meta) = path.symlink_metadata() {
        let mut prefix = [0; 16];
        if !meta.is_file()
            || fs::File::open(path).and_then(|mut f| f.read_exact(&mut prefix)).is_err()
            || &prefix[..8] != b"LFBUNDLE"
            || &prefix[12..] != MAGIC
        {
            return Err("output exists and is not an application bundle".into());
        }
    }
    let tmp = path.with_file_name(crate::private_dir::temporary_name("bundle"));
    let mut opts = fs::OpenOptions::new();
    opts.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(&tmp).map_err(|e| e.to_string())?;
    let result = f.write_all(data).and_then(|_| f.sync_all());
    drop(f);
    if let Err(e) = result.and_then(|_| fs::rename(&tmp, path)) {
        let _ = fs::remove_file(tmp);
        return Err(format!("{}: {e}", path.display()));
    }
    Ok(())
}

struct Packed {
    parts: Table,
    hits: [AtomicUsize; 11],
    failed: std::sync::atomic::AtomicBool,
    /// The folder its files were put in, once they are (`mount`).
    root: std::sync::OnceLock<String>,
}

impl Store for Packed {
    fn stage(&self) -> Stage {
        Stage::Packed
    }
    fn of_site(&self, root: &str) -> bool {
        self.root.get().is_none_or(|own| own == root)
    }
    fn enabled(&self, _: Part) -> bool {
        true
    }
    fn load(&self, part: Part, key: &[u8]) -> Option<Vec<u8>> {
        let k = kind(part);
        let value = self.parts.get(k, key)?;
        self.hits[k as usize].fetch_add(1, Ordering::Relaxed);
        Some(value.to_vec())
    }
    fn save(&self, part: Part, _: &[u8], _: &[u8]) {
        // Live code may introduce additional dynamic styles, selectors, fonts or drawing commands.
        if matches!(part, Part::Html { .. } | Part::Linked) {
            self.skipped(part);
        }
    }
    fn skipped(&self, part: Part) {
        if matches!(part, Part::Html { .. } | Part::Linked) {
            self.failed.store(true, Ordering::Relaxed);
        }
    }
    fn check(&self) -> Result<(), String> {
        if self.failed.load(Ordering::Relaxed) { Err("missing or invalid compiled page dependency".into()) } else { Ok(()) }
    }
}

pub struct Application {
    pub page: String,
    pub size: (i32, i32),
    pub app: bool,
    root: PathBuf,
    native: Option<(String, PathBuf)>,
    data: Arc<Packed>,
}

// These files are needed only until mount. Borrow the exact bytes that passed
// validation, including the native image, instead of making a second copy or
// reopening a path that might have changed since validation.
type Assets<'a> = BTreeMap<&'a [u8], &'a [u8]>;

/// Keep one stable pathname for the same Mach-O image. A temporary name forces
/// macOS to validate the image on every run. Only use this after a host grant.
/// The hash selects a directory. The complete library must match, even on a hit.
#[cfg(target_os = "macos")]
fn cached_site(name: &str, data: &[u8]) -> Option<(String, PathBuf)> {
    use crate::private_dir::{self, Comparison};
    let file = name.strip_prefix(".lily/froglet/")?;
    let root = crate::snapshot::cache_folder("native-sites-v1")?;
    if !private_dir::claim(&root) {
        return None;
    }
    let key = format!("{:016x}-{:016x}-{}", lilyframe_host::bytecode::fnv1a64(file.as_bytes()), lilyframe_host::bytecode::fnv1a64(data), data.len());
    let site = root.join(key);
    if !site.exists() {
        let mut total = data.len();
        for (index, entry) in fs::read_dir(&root).ok()?.enumerate() {
            if index >= 64 {
                return None;
            }
            let size = entry.ok()?.file_name().to_str()?.rsplit('-').next()?.parse::<usize>().ok()?;
            total = total.checked_add(size)?;
            if total > MAX {
                return None;
            }
        }
    }
    let base = site.join(".lily");
    let folder = base.join("froglet");
    if !private_dir::claim(&site) || !private_dir::claim(&base) || !private_dir::claim(&folder) {
        return None;
    }
    match private_dir::compare(&folder, file, data) {
        Comparison::Missing if private_dir::create(&folder, file, data) => {}
        Comparison::Equal => {}
        _ => return None,
    }
    Some((site.to_str()?.to_owned(), folder.join(file)))
}

// Do not extract and revalidate a new copy of the Mach-O on a cold profile.
// Only a resource of the running .app can use this path. Arbitrary .lfb
// inputs retain the embedded format and never resolve neighboring code.
#[cfg(target_os = "macos")]
fn signed_site(bundle: &Path, key: &[u8], digest: &[u8]) -> Result<(String, PathBuf), String> {
    let exe = std::env::current_exe().and_then(fs::canonicalize).map_err(|e| e.to_string())?;
    let mac = exe.parent().filter(|p| p.ends_with("Contents/MacOS")).ok_or("expected an app executable")?;
    let site = mac.parent().unwrap().join("Resources");
    if bundle.canonicalize().ok().as_deref() != Some(site.join("app.lfb").as_path()) {
        return Err("native image belongs to a different application".into());
    }
    verified_image(&site, key, digest)
}

#[cfg(target_os = "macos")]
fn verified_image(site: &Path, key: &[u8], digest: &[u8]) -> Result<(String, PathBuf), String> {
    let name = std::str::from_utf8(key).map_err(|_| "invalid native name")?;
    if !resource(name) || !name.starts_with(".lily/froglet/") || !name.ends_with(".dylib") {
        return Err("invalid native image path".into());
    }
    let file = site.join(name);
    if file.canonicalize().ok().as_ref() != Some(&file)
        || !file.symlink_metadata().is_ok_and(|m| m.is_file() && m.len() > 0 && m.len() <= MAX_COMPONENT as u64)
    {
        return Err("missing or redirected native image".into());
    }
    let bytes = fs::read(&file).map_err(|e| e.to_string())?;
    if lilyframe_host::froglet::unbound_runtime::sha256_hex(&bytes).as_bytes() != digest {
        return Err("native image does not match app.lfb".into());
    }
    Ok((site.to_str().ok_or("invalid site path")?.to_owned(), file))
}

impl Drop for Application {
    fn drop(&mut self) {
        if std::env::var_os("FROGLIGHT_TRACE_COMPILED").is_some() {
            let hits: Vec<_> = self.data.hits.iter().map(|n| n.load(Ordering::Relaxed)).collect();
            eprintln!(
                "lfb: DOM {} sheets {} selectors {} inline {} paint {} nodes {} metrics {}",
                hits[..4].iter().sum::<usize>(),
                hits[4] + hits[5],
                hits[6],
                hits[7],
                hits[8],
                hits[9],
                hits[10]
            );
        }
        if !self.root.as_os_str().is_empty() {
            crate::private_dir::release(&self.root);
            let _ = fs::remove_dir_all(&self.root);
        }
    }
}

/// The application prefix is exactly the picture emitted by write_page.
/// Check lengths before slicing and keep the original records opaque here.
fn picture_end(r: &mut Reader<'_>, end: usize) -> Result<usize, String> {
    for tag in [b"META", b"FACE", b"NODE", b"IMGS", b"LAOT"] {
        let pos = r.position();
        if r.bytes(4) != Some(tag.as_slice()) || r.u32() != Some(0) {
            return Err("invalid application section header".into());
        }
        let length = usize::try_from(r.u64().ok_or("truncated section length")?).map_err(|_| "invalid section length")?;
        if tag == b"LAOT" {
            // Its length includes the checksum immediately before END.
            if length != end.checked_sub(r.position()).ok_or("invalid application offset")? + 8 {
                return Err("invalid application size".into());
            }
            return Ok(pos);
        }
        if length > (MAX_COMPONENT - END.len()).saturating_sub(r.position()) {
            return Err("compiled picture exceeds its limit".into());
        }
        let mut section = Reader::new(r.bytes(length).ok_or("truncated picture")?);
        let count = section.u32().ok_or("missing picture count")? as usize;
        if count > length / 6 || (tag == b"NODE" && count == 0) {
            return Err("invalid picture count".into());
        }
        for i in 0..count {
            if tag == b"NODE" {
                let parent = section.i32().ok_or("missing node parent")?;
                if (i == 0 && parent != -1) || (i != 0 && !(0..i as i32).contains(&parent)) {
                    return Err("invalid node parent".into());
                }
                section.record().ok_or("invalid node record")?;
            } else {
                std::str::from_utf8(take(&mut section)?).map_err(|_| "invalid picture name")?;
                if tag == b"IMGS" {
                    section.bytes(8).ok_or("truncated image dimensions")?;
                }
                std::str::from_utf8(take(&mut section)?).map_err(|_| "invalid picture text")?;
                if tag == b"IMGS" {
                    take(&mut section)?;
                }
            }
        }
        if !section.done() {
            return Err("trailing bytes in picture section".into());
        }
    }
    Err("missing application section".into())
}

impl Application {
    pub fn native_site(&self, script: &lilyframe_host::froglet::Script) -> Option<&str> {
        let (site, file) = self.native.as_ref()?;
        // locate() may prefer an unprefixed library over lib*.dylib. Require
        // the exact image checked above. The normal host grant still applies.
        let found = lilyframe_host::froglet::locate(Path::new(site), script).ok()?;
        (found == file.canonicalize().ok()?).then_some(site.as_str())
    }

    pub fn site(&self) -> String {
        self.root.to_string_lossy().into_owned()
    }
    pub fn store(&self) -> Cache {
        self.data.clone()
    }

    pub fn attach(&self, opened: &mut lilyframe_host::Opened) -> Result<(), String> {
        self.data.check()?;
        if let Some(data) = self.data.parts.get(PICTURES, &[]) {
            let images = lilyframe_host::images::prepared::load(&self.site(), data).ok_or("invalid compiled images")?;
            opened.images.extend(images);
        }
        Ok(())
    }

    /// Validate the complete archive with this runtime, without mounting files,
    /// creating a window, granting permissions or executing any page code.
    pub fn check_shared(path: &Path) -> Result<(), String> {
        let file = fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut bytes = Vec::new();
        file.take(MAX as u64 + 1).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        let (app, _) = Self::parse(&bytes)?;
        println!("FrogLight LFA1 / LFB {}: {} ({}x{})", bundle::VERSION, app.page, app.size.0, app.size.1);
        Ok(())
    }

    pub fn open(path: &Path, native: bool) -> Result<Option<Self>, String> {
        let mut file = fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut head = [0; 16];
        if file.read_exact(&mut head).is_err() || &head[..8] != b"LFBUNDLE" || &head[12..] != MAGIC {
            return Ok(None);
        }
        // Keep one spare byte for the EOF probe. Size is only a reservation
        // hint: take and parse still bound the input if the file grows.
        let length = file.metadata().ok().filter(|m| m.is_file()).map_or(head.len() as u64, |m| m.len());
        if length > MAX as u64 {
            return Err("application bundle is too large".into());
        }
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(length as usize + 1).map_err(|e| e.to_string())?;
        bytes.extend_from_slice(&head);
        file.take((MAX - head.len() + 1) as u64).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
        let (mut instance, files) = Self::parse(&bytes)?;
        #[cfg(target_os = "macos")]
        if native && let Some(images) = instance.data.parts.parts.get(&SIGNED_IMAGE) {
            let (key, digest) = images.first_key_value().ok_or("missing native image")?;
            instance.native = Some(signed_site(path, key, digest)?);
        }
        instance.mount(files, native)?;
        Ok(Some(instance))
    }

    fn parse(bytes: &[u8]) -> Result<(Self, Assets<'_>), String> {
        if bytes.len() > MAX
            || bytes.len() < 64
            || !bytes.ends_with(END)
            || &bytes[..8] != b"LFBUNDLE"
            || &bytes[12..16] != MAGIC
            || bytes[8..12] != bundle::VERSION.to_le_bytes()
        {
            return Err("invalid compiled application header".into());
        }
        let end = bytes.len() - 24;
        if lilyframe_host::bytecode::fnv1a64(&bytes[..end]).to_le_bytes() != bytes[end..end + 8] {
            return Err("corrupt compiled application".into());
        }
        let mut r = Reader::new(&bytes[..end]);
        r.bytes(16).ok_or("truncated application header")?;
        let start = picture_end(&mut r, end)?;
        let page = std::str::from_utf8(take(&mut r)?).map_err(|_| "invalid page name")?;
        if !valid_page(page) {
            return Err("invalid page path".into());
        }
        let app = match r.bytes(1) {
            Some([0]) => false,
            Some([1]) => true,
            _ => return Err("invalid app mode".into()),
        };
        let size = (r.i32().ok_or("missing width")?, r.i32().ok_or("missing height")?);
        if !valid_size(size) {
            return Err("invalid app dimensions".into());
        }
        let count = r.u32().ok_or("missing entry count")? as usize;
        if count >= LIMIT || count > (end - r.position()) / 9 {
            return Err("too many records".into());
        }
        let mut parts = Table::default();
        let mut files = Assets::new();
        for _ in 0..count {
            let tag = r.bytes(1).ok_or("missing tag")?[0];
            let key = take(&mut r)?;
            let value = take(&mut r)?;
            match tag {
                ASSET if key.len() <= 4096 => {
                    if value.len() > MAX_COMPONENT || files.insert(key, value).is_some() {
                        return Err("oversized or duplicate asset".into());
                    }
                    continue;
                }
                #[cfg(target_os = "macos")]
                SIGNED_IMAGE if value.len() == 64 && value.iter().all(u8::is_ascii_hexdigit)
                    && key.starts_with(b".lily/froglet/") && key.ends_with(b".dylib")
                    && !parts.parts.contains_key(&SIGNED_IMAGE) => {
                    check_assets(std::iter::once(key))?;
                }
                PICTURES if key.is_empty() => {}
                9 if key.is_empty() => return Err("duplicate page picture".into()),
                0..=10 => {}
                _ => return Err("unknown application record".into()),
            }
            parts.insert(tag, key, value)?;
        }
        if r.position() != end || parts.count + files.len() != count {
            return Err("extra bytes or duplicate application records".into());
        }
        if !(0..=3).any(|tag| parts.get(tag, page.as_bytes()).is_some()) {
            return Err("missing application DOM".into());
        }
        check_assets(files.keys().copied())?;
        #[cfg(target_os = "macos")]
        if parts.parts.contains_key(&SIGNED_IMAGE) && files.keys().any(|k| k.starts_with(b".lily/froglet/")) {
            return Err("cannot mix embedded and signed native code".into());
        }
        let mut picture = Vec::with_capacity(start + END.len());
        picture.extend_from_slice(&bytes[..start]);
        picture[12..16].fill(0);
        picture.extend_from_slice(END);
        parts.put(kind(Part::Page), &[], Cow::Owned(picture))?;
        let data = Arc::new(Packed { parts, hits: Default::default(), failed: Default::default(), root: Default::default() });
        Ok((Self { page: page.to_owned(), app, size, data, root: PathBuf::new(), native: None }, files))
    }

    fn mount(&mut self, files: Assets<'_>, _native: bool) -> Result<(), String> {
        let dir = std::env::temp_dir().join(crate::private_dir::temporary_name("froglight-app"));
        if dir.symlink_metadata().is_ok() || !crate::private_dir::claim(&dir) {
            return Err("cannot create private site for bundle".into());
        }
        self.root = dir;
        let _ = self.data.root.set(lilyframe_host::full_path(&self.site()));
        for (name, data) in files {
            let name = std::str::from_utf8(name).map_err(|_| "invalid resource")?;
            let dest = self.root.join(name);
            fs::create_dir_all(dest.parent().ok_or("invalid asset path")?).map_err(|e| e.to_string())?;
            #[cfg(target_os = "macos")]
            if _native && self.native.is_none() && name.ends_with(".dylib")
                && let Some(site) = cached_site(name, data)
            {
                self.native = Some(site);
                continue;
            }
            let mut file = fs::OpenOptions::new().create_new(true).write(true).open(&dest).map_err(|e| e.to_string())?;
            file.write_all(data).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finish(bytes: &mut Vec<u8>) {
        let checksum = lilyframe_host::bytecode::fnv1a64(bytes);
        bytes.extend_from_slice(&checksum.to_le_bytes());
        bytes.extend_from_slice(END);
    }

    fn example(page: &str, records: &[(u8, &[u8], &[u8])]) -> Vec<u8> {
        let mut picture = bundle::Bundle::default();
        picture.meta.insert("viewport.width".into(), "800".into());
        picture.faces.push(("".into(), "".into()));
        picture.nodes.push((-1, vec![0, 0]));
        let mut file = picture.write_page();
        file[12..16].copy_from_slice(MAGIC);
        file.truncate(file.len() - END.len());
        let start = file.len();
        file.extend_from_slice(b"LAOT");
        file.extend_from_slice(&[0; 12]);
        blob(&mut file, page.as_bytes());
        file.push(1);
        file.extend_from_slice(&800i32.to_le_bytes());
        file.extend_from_slice(&600i32.to_le_bytes());
        file.extend_from_slice(&(records.len() as u32).to_le_bytes());
        for &(tag, key, value) in records {
            file.push(tag);
            blob(&mut file, key);
            blob(&mut file, value);
        }
        let length = (file.len() - start - 16 + 8) as u64;
        file[start + 8..start + 16].copy_from_slice(&length.to_le_bytes());
        finish(&mut file);
        file
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn external_native_image_is_unique_and_bound_to_the_app() {
        let key = b".lily/froglet/libdemo.dylib";
        let hash = lilyframe_host::froglet::unbound_runtime::sha256_hex(b"test");
        let entry = (SIGNED_IMAGE, key.as_slice(), hash.as_bytes());
        assert!(Application::parse(&example(PAGE, &[DOM, entry])).is_ok());
        for other in [entry, (ASSET, key.as_slice(), b"payload")] {
            assert!(Application::parse(&example(PAGE, &[DOM, entry, other])).is_err());
        }
        for bad in [b"../demo.dylib".as_slice(), b".lily/froglet/../libdemo.dylib", b".lily/froglet/demo.js"] {
            assert!(Application::parse(&example(PAGE, &[DOM, (SIGNED_IMAGE, bad, hash.as_bytes())])).is_err());
        }
        let site = std::env::temp_dir().canonicalize().unwrap().join(crate::private_dir::temporary_name("image-test"));
        fs::create_dir(&site).unwrap();
        let image = site.join(".lily/froglet/libdemo.dylib");
        fs::create_dir_all(image.parent().unwrap()).unwrap();
        fs::write(&image, b"test").unwrap();
        assert_eq!(verified_image(&site, key, hash.as_bytes()).unwrap().1, image);
        assert!(verified_image(&site, key, &[b'0'; 64]).is_err());
        std::os::unix::fs::symlink(&image, image.with_file_name("link.dylib")).unwrap();
        assert!(verified_image(&site, b".lily/froglet/link.dylib", hash.as_bytes()).is_err());
        let bundle = site.join("app.lfb");
        fs::write(&bundle, example(PAGE, &[DOM, entry])).unwrap();
        assert!(Application::open(&bundle, true).is_err());
        assert!(Application::open(&bundle, false).unwrap().unwrap().native.is_none());
        fs::remove_dir_all(site).unwrap();
    }

    #[test]
    fn incremental_build_keeps_only_referenced_content_keys() {
        let data = example(PAGE, &[DOM, (6, b".same", b"selector"), (4, b"old", b"style")]);
        let (source, _) = Application::parse(&data).unwrap();
        let build = Build { table: Mutex::new(Table::default()), previous: Some(source.data.clone()), reused: AtomicUsize::new(0), picture: None, carry: Vec::new() };
        assert!(build.load(Part::Html { xml: false, scripting: true }, PAGE.as_bytes()).is_none());
        assert!(build.load(Part::Styling, b"new").is_none());
        assert_eq!(build.load(Part::Selectors, b".same").unwrap(), b"selector");
        assert_eq!(build.load(Part::Selectors, b".same").unwrap(), b"selector");
        assert_eq!(build.reused.load(Ordering::Relaxed), 1);
        assert_eq!(build.table.lock().unwrap().count, 1);
    }

    const PAGE: &str = "docs/index.html";
    const DOM: (u8, &[u8], &[u8]) = (2, PAGE.as_bytes(), b"compiled DOM");

    #[test]
    fn application_keeps_the_picture_and_named_components() {
        let file = example(PAGE, &[DOM, (9, b"eligibility", b"inputs"), (ASSET, "docs/é.js".as_bytes(), b"")]);
        let (app, assets) = Application::parse(&file).unwrap();
        assert_eq!((app.page.as_str(), app.size, app.app), (PAGE, (800, 600), true));
        let picture = app.store().load(Part::Page, &[]).unwrap();
        assert_eq!(bundle::Bundle::parse(&picture).unwrap().nodes, vec![(-1, vec![0, 0])]);
        assert_eq!(app.data.parts.get(9, b"eligibility"), Some(b"inputs".as_slice()));
        assert_eq!(assets.get("docs/é.js".as_bytes()).copied(), Some(b"".as_slice()));
    }

    #[test]
    fn native_and_web_assets_borrow_the_verified_bundle_until_mounted() {
        let image = vec![0x51; 131_075];
        let name = ".lily/froglet/libdemo.dylib";
        let file = example(PAGE, &[DOM, (ASSET, name.as_bytes(), &image), (ASSET, b"demo.js", b"hello")]);
        let (mut app, assets) = Application::parse(&file).unwrap();
        assert!(!app.data.parts.parts.contains_key(&ASSET));
        for bytes in assets.values() {
            assert!(file.as_ptr_range().contains(&bytes.as_ptr()));
        }
        // Without a native grant, even a dylib follows the ordinary private
        // extraction path. The file is never executed by this test.
        app.mount(assets, false).unwrap();
        drop(file);
        assert!(app.native.is_none());
        assert_eq!(fs::read(app.root.join(name)).unwrap(), image);
        assert_eq!(fs::read(app.root.join("demo.js")).unwrap(), b"hello");
        let dir = app.root.clone();
        drop(app);
        assert!(!dir.exists());
    }

    #[test]
    fn application_rejects_malformed_headers_lengths_and_counts_without_mounting() {
        let file = example(PAGE, &[DOM]);
        for end in 0..file.len() {
            assert!(Application::parse(&file[..end]).is_err());
        }
        let pos = |tag: &[u8]| file.windows(4).position(|w| w == tag).unwrap();
        let body = pos(b"LAOT") + 16;
        let mode = body + 4 + PAGE.len();
        let invalid = |at: usize, n: usize| {
            let mut bad = file[..file.len() - 24].to_vec();
            bad[at..at + n].fill(0xff);
            // Exercise the field checks independently of the checksum.
            finish(&mut bad);
            assert!(Application::parse(&bad).is_err(), "offset {at}");
        };
        for at in [0, 8, 12, 16, 20, pos(b"NODE") + 16, body, mode + 1, mode + 5, mode + 9, mode + 14] {
            invalid(at, 4);
        }
        invalid(pos(b"NODE") + 8, 8);
        invalid(pos(b"LAOT") + 8, 8);
        invalid(mode, 1);
        let mut bad = file;
        bad[body] ^= 1;
        assert!(Application::parse(&bad).is_err());
    }

    #[test]
    fn a_bundle_carries_what_a_page_reads() {
        for name in ["data.json", "words.TXT", "tables/a.csv", "late.css", "part.html", "film.vtt", "app.js"] {
            assert!(resource(name), "{name}");
            assert!(Application::parse(&example(PAGE, &[DOM, (ASSET, name.as_bytes(), b"x")])).is_ok(), "{name}");
        }
    }

    /// A project's configuration and notes go in a bundle when its page names them in what it fetches, or the command asks.
    #[test]
    fn a_bundle_leaves_out_the_configuration_its_page_does_not_name() {
        for text in ["fetch('words.md')", "fetch(\"/notes/words.md?2\")", "fetch(`${base}/notes/words.md`)", "import('../../notes/words.md#a')", "['./words.md']"] {
            assert!(names(text.as_bytes(), "notes/words.md"), "{text}");
        }
        for text in ["// see words.md", "fetch('https://a.test/notes/words.md')", "fetch('//a.test/words.md')", "'other/words.md'", "'mywords.md'", "'words.mdx'", "words.md", "'see words.md'"] {
            assert!(!names(text.as_bytes(), "notes/words.md"), "{text}");
        }
        let found = ["README.md", "ci.yml", "deploy/keys.toml", "notes/words.md"].map(String::from);
        let carried = |asked: &[&str], text: &str| configuration_carried(&found, &asked.iter().map(|a| a.to_string()).collect::<Vec<_>>(), &[text.as_bytes()]);
        assert_eq!(carried(&[], "let a = 1;").unwrap(), [""; 0]);
        assert_eq!(carried(&[], "fetch('notes/words.md')").unwrap(), ["notes/words.md"]);
        assert_eq!(carried(&["ci.yml"], "fetch('notes/words.md')").unwrap(), ["ci.yml", "notes/words.md"]);
        assert_eq!(carried(&["*.md"], "").unwrap(), ["README.md", "notes/words.md"]);
        assert!(carried(&["keys.toml"], "").unwrap_err().contains("--carry keys.toml"), "its whole path, as nothing else of its name would be meant");
        let many: Vec<String> = (0..5).map(|n| format!("{n}.json")).collect();
        assert_eq!((listed(&many, 5), listed(&many, 2)), ("0.json, 1.json, 2.json, 3.json, 4.json".into(), "0.json, 1.json and 3 more".into()));
    }

    #[test]
    fn application_rejects_ambiguous_names_and_duplicate_inputs() {
        for name in [
            "../escape.js", "a/../b.js", "./x.js", "//server/x.js", "C:/x.js", "dir\\x.js",
            "dir//x.js", "dir./x.js", "a:b.js", "AUX.js", "COM¹.js", "conin$.js", ".other/x.js",
            ".lily/froglet/subdir/x.dll", "test/s.js", "secret.pem", "notes", "package.json", "web/tsconfig.json", "a\0b.js",
        ] {
            assert!(Application::parse(&example(PAGE, &[DOM, (ASSET, name.as_bytes(), b"x")])).is_err(), "{name}");
        }
        for page in ["../index.html", "/index.html", "file#section.html", "file?query.html", "main.js"] {
            assert!(Application::parse(&example(page, &[(2, page.as_bytes(), b"dom")])).is_err());
        }
        for second in ["img.png", "IMG.PNG", "img.png/x.js", "IMG.png/x.js"] {
            let records = [DOM, (ASSET, b"img.png".as_slice(), b"x".as_slice()), (ASSET, second.as_bytes(), b"x".as_slice())];
            assert!(Application::parse(&example(PAGE, &records)).is_err());
        }
        for entries in [vec![], vec![DOM, DOM], vec![DOM, (9, b"", b"shadow")], vec![DOM, (PICTURES, b"x", b"y")], vec![DOM, (255, b"", b"x")]] {
            assert!(Application::parse(&example(PAGE, &entries)).is_err());
        }
    }
}
