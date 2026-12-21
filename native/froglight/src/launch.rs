//! Per-site launch preferences. A mode controls the initial build and file watching only.
//! State changes, live DOM mutations and resizes must still be applied in every mode.

use lilyframe_host::json::{self, Json};
use lilyframe_host::prepared::{Cache, Part, Store};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const FILE: &str = "lilyframe.launch.json";
const PARTS: [&str; 3] = ["html", "styling", "render"];

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mode {
    #[default]
    Runtime,
    Compiled,
    Hot,
}

impl Mode {
    fn parse(value: &str) -> Result<Self, String> {
        match value {
            "runtime" => Ok(Self::Runtime),
            "compiled" => Ok(Self::Compiled),
            "hot" => Ok(Self::Hot),
            _ => Err(format!("unknown mode '{value}' (expected hot, compiled or runtime)")),
        }
    }
}

fn component(name: &str) -> Result<usize, String> {
    match name {
        "html" => Ok(0),
        "styling" | "css" => Ok(1),
        "render" => Ok(2),
        _ => Err(format!("unknown component '{name}' (expected html, styling or render)")),
    }
}

fn index(part: Part) -> usize {
    match part {
        Part::Html { .. } => 0,
        Part::Styling | Part::Selectors | Part::Linked | Part::Inline => 1,
        Part::Render | Part::Metrics | Part::Page => 2,
    }
}

#[derive(Default)]
pub struct Options {
    pub prepare: bool,
    overrides: [Option<Mode>; 3],
}

impl Options {
    pub fn overridden(&self) -> bool {
        self.overrides.iter().any(Option::is_some)
    }
    pub fn set(&mut self, names: &str, mode: Mode) -> Result<(), String> {
        for name in names.split(',').map(str::trim) {
            if name == "all" {
                self.overrides.fill(Some(mode));
            } else {
                self.overrides[component(name)?] = Some(mode);
            }
        }
        Ok(())
    }

    pub fn resolve(&self, site: Option<&str>, watch: bool) -> Result<Launch, String> {
        let explicit = self.overrides.iter().any(Option::is_some);
        let Some(site) = site else {
            if explicit || self.prepare {
                return Err("component modes need --site <folder>".into());
            }
            return Ok(Launch { modes: [Mode::Runtime; 3], watch_all: watch, prepare: false });
        };
        let path = Path::new(site).join(FILE);
        let config = match std::fs::symlink_metadata(&path) {
            Ok(m) if m.is_file() && m.len() <= 16_384 => {
                let name = path.to_string_lossy();
                let file = lilyframe_host::files::inside_site(site, &name).ok_or("preferences outside site")?;
                let data = lilyframe_host::live::read_site_file(site, &file).map_err(|e| format!("{FILE}: {e}"))?;
                Some(String::from_utf8(data).map_err(|_| format!("{FILE}: expected UTF-8"))?)
            }
            Ok(_) => return Err(format!("{FILE}: expected a regular file up to 16 KiB")),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(format!("{FILE}: {e}")),
        };
        let settings = self.settings(config.as_deref(), watch).map_err(|e| format!("{FILE}: {e}"))?;
        if config.is_some() || explicit || self.prepare {
            eprintln!("froglight: html={:?} styling={:?} render={:?}", settings.modes[0], settings.modes[1], settings.modes[2]);
        }
        Ok(settings)
    }

    fn settings(&self, config: Option<&str>, watch: bool) -> Result<Launch, String> {
        let mut modes = [Mode::Runtime; 3];
        if let Some(text) = config {
            let Some(Json::Object(fields)) = json::parse(text) else { return Err("expected a JSON object".into()) };
            for (name, value) in fields {
                let i = component(&name)?;
                if name != PARTS[i] {
                    return Err(format!("use '{}' in the preferences", PARTS[i]));
                }
                modes[i] = Mode::parse(value.str().ok_or("expected a mode name")?)?;
            }
        }
        // --prepare is a separate build, without scripts or a watcher. It does not edit the manifest.
        if self.prepare {
            if watch || self.overrides.contains(&Some(Mode::Hot)) {
                return Err("--prepare cannot run with a watcher".into());
            }
            modes.fill(Mode::Compiled);
        } else if watch {
            modes.fill(Mode::Hot);
        }
        for (m, override_mode) in modes.iter_mut().zip(self.overrides) {
            if let Some(v) = override_mode {
                *m = v;
            }
        }
        Ok(Launch { modes, watch_all: watch, prepare: self.prepare })
    }
}

#[derive(Clone, Copy)]
pub struct Launch {
    modes: [Mode; 3],
    watch_all: bool,
    prepare: bool,
}

impl Launch {
    pub fn fully_compiled(&self) -> bool {
        self.modes == [Mode::Compiled; 3]
    }
    pub fn watches(&self) -> bool {
        self.watch_all || self.modes.contains(&Mode::Hot)
    }

    pub fn includes(&self, file: &str) -> bool {
        let ext = file.rsplit_once('.').map_or(String::new(), |(_, e)| e.to_ascii_lowercase());
        match ext.as_str() {
            "html" | "htm" | "xhtml" => self.modes[0] == Mode::Hot,
            "css" => self.modes[1] == Mode::Hot,
            _ if is_image(file) => self.modes[2] == Mode::Hot,
            _ => self.watch_all,
        }
    }

    pub fn cache(&self) -> Option<Cache> {
        if !self.modes.contains(&Mode::Compiled) {
            return None;
        }
        let dir = crate::snapshot::cache_folder("compiled-v1")?;
        if !crate::private_dir::claim(&dir) {
            eprintln!("froglight: cannot use a private build cache, compiling from source");
            return None;
        }
        Some(Arc::new(Artifacts {
            launch: *self,
            dir,
            failed: AtomicBool::new(false),
            changed: AtomicBool::new(false),
            trace: std::env::var_os("FROGLIGHT_TRACE_COMPILED").is_some(),
        }))
    }
}

pub fn is_image(file: &str) -> bool {
    file.rsplit_once('.').is_some_and(|(_, ext)| {
        matches!(ext.to_ascii_lowercase().as_str(), "svg" | "png" | "webp" | "gif" | "avif" | "bmp" | "jpg" | "jpeg" | "ico")
    })
}

struct Artifacts {
    launch: Launch,
    dir: PathBuf,
    failed: AtomicBool,
    changed: AtomicBool,
    trace: bool,
}

// The file name is only an index. Compare the entire source, including parser flags, on every hit.
// Bump when HTML/CSS semantics, stacking rules or the envelope change.
const FORMAT: &[u8] = b"LFOPEN\x01";
const MAX_FILE: usize = 64 << 20;
const MAX_INPUT: usize = 16 << 20;
const MAX_TOTAL: u64 = 256 << 20;

fn fingerprint(input: &[u8]) -> u64 {
    use std::hash::{DefaultHasher, Hasher};
    let mut hash = DefaultHasher::new();
    hash.write(input);
    hash.finish()
}

fn tag(part: Part) -> u8 {
    match part {
        Part::Html { xml, scripting } => (xml as u8) | ((scripting as u8) << 1),
        Part::Styling => 4,
        Part::Render => 5,
        Part::Selectors => 6,
        Part::Inline => 7,
        Part::Page => 8,
        Part::Linked => 9,
        Part::Metrics => 10,
    }
}

fn name(part: Part, input: &[u8]) -> String {
    format!("{}-{:016x}.lfc", tag(part), fingerprint(input))
}

fn unpack<'a>(part: Part, input: &[u8], bytes: &'a [u8]) -> Option<&'a [u8]> {
    let bytes = bytes.strip_prefix(FORMAT)?.strip_prefix(&[tag(part)])?;
    let (len, rest) = bytes.split_at_checked(4)?;
    if u32::from_le_bytes(len.try_into().ok()?) as usize != input.len() {
        return None;
    }
    let (check, body) = rest.strip_prefix(input)?.split_at_checked(8)?;
    (!body.is_empty() && fingerprint(body) == u64::from_le_bytes(check.try_into().ok()?)).then_some(body)
}

impl Store for Artifacts {
    fn enabled(&self, part: Part) -> bool {
        matches!(part, Part::Html { .. } | Part::Styling | Part::Render) && self.launch.modes[index(part)] == Mode::Compiled
    }

    fn allowed(&self, size: usize) -> bool {
        size <= MAX_INPUT
    }

    fn skipped(&self, part: Part) {
        self.failed.store(true, Ordering::Relaxed);
        eprintln!("froglight: {} outside build cache limits, using runtime result", PARTS[index(part)]);
    }

    fn load(&self, part: Part, input: &[u8]) -> Option<Vec<u8>> {
        use crate::private_dir::{self, Read};
        if input.len() > MAX_INPUT {
            return None;
        }
        let file = name(part, input);
        let Read::Data(mut bytes) = private_dir::read(&self.dir, &file, MAX_FILE as u64) else { return None };
        let len = unpack(part, input, &bytes)?.len();
        if self.trace {
            eprintln!("compiled: {} hit", PARTS[index(part)]);
        }
        bytes.drain(..bytes.len() - len);
        Some(bytes)
    }

    fn save(&self, part: Part, input: &[u8], data: &[u8]) {
        if input.len() > MAX_INPUT || data.is_empty() || input.len() + data.len() + 20 > MAX_FILE {
            self.skipped(part);
            return;
        }
        let file = name(part, input);
        let mut bytes = Vec::with_capacity(input.len() + data.len() + 20);
        bytes.extend_from_slice(FORMAT);
        bytes.push(tag(part));
        bytes.extend_from_slice(&(input.len() as u32).to_le_bytes());
        bytes.extend_from_slice(input);
        bytes.extend_from_slice(&fingerprint(data).to_le_bytes());
        bytes.extend_from_slice(data);
        // A missing plan on the UI thread is usable immediately. Leave its disk write to a
        // worker (except in a reloadable DLL, whose code may be unloaded as the window closes).
        if part == Part::Render && !self.launch.prepare && !cfg!(feature = "hot-core") {
            let dir = self.dir.clone();
            let trace = self.trace;
            let _ = std::thread::Builder::new().name("froglight-plan".into()).spawn(move || {
                if persist(&dir, &file, &bytes) && trace {
                    eprintln!("compiled: render built");
                }
                prune(&dir);
            });
            self.changed.store(false, Ordering::Relaxed);
            return;
        }
        if !persist(&self.dir, &file, &bytes) {
            self.failed.store(true, Ordering::Relaxed);
            eprintln!("froglight: could not store {}", PARTS[index(part)]);
            return;
        }
        if self.trace {
            eprintln!("compiled: {} built", PARTS[index(part)]);
        }
        self.changed.store(true, Ordering::Relaxed);
    }

    fn check(&self) -> Result<(), String> {
        if self.failed.load(Ordering::Relaxed) { Err("some startup artifacts could not be prepared".into()) } else { Ok(()) }
    }
}

fn persist(dir: &Path, file: &str, bytes: &[u8]) -> bool {
    use crate::private_dir;
    // A corrupt entry or one from a different compiler may already be present.
    if !private_dir::create(dir, file, bytes) {
        if let private_dir::Read::Data(old) = private_dir::read(dir, file, MAX_FILE as u64) {
            if old == bytes {
                return true;
            }
            private_dir::remove(dir, file);
        }
        return private_dir::create(dir, file, bytes);
    }
    true
}

impl Drop for Artifacts {
    fn drop(&mut self) {
        if self.changed.load(Ordering::Relaxed) {
            prune(&self.dir);
        }
    }
}

fn prune(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    let mut files: Vec<_> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            if !name.ends_with(".lfc") || !e.file_type().ok()?.is_file() {
                return None;
            }
            let m = e.metadata().ok()?;
            Some((m.modified().ok()?, name, m.len()))
        })
        .collect();
    files.sort_unstable_by(|a, b| b.0.cmp(&a.0));
    let mut total = 0u64;
    for (i, (_, name, size)) in files.into_iter().enumerate() {
        total = total.saturating_add(size);
        if i >= 512 || total > MAX_TOTAL {
            crate::private_dir::remove(dir, &name);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_prefs_are_local_and_each_override_leaves_the_other_modes_alone() {
        let config = r#"{"html":"compiled","styling":"hot","render":"compiled"}"#;
        let mut options = Options::default();
        let launch = options.settings(Some(config), false).unwrap();
        assert_eq!(launch.modes, [Mode::Compiled, Mode::Hot, Mode::Compiled]);
        assert!(launch.includes("dark.CSS"));
        assert!(!launch.includes("a.html") && !launch.includes("a.js") && !launch.includes("icon.svg"));
        options.set("html,render", Mode::Hot).unwrap();
        options.set("css", Mode::Runtime).unwrap();
        let changed = options.settings(Some(config), false).unwrap();
        assert!(changed.includes("icon.svg") && changed.includes("a.xhtml") && !changed.includes("my.woff2"));
        assert!(!changed.includes("dark.css"));
        let other = Options::default().settings(None, false).unwrap();
        assert!(!other.watches() && other.cache().is_none());
        let all = Options::default().settings(Some(config), true).unwrap();
        assert!(all.includes("logic.fletbc") && all.includes("a.html") && all.includes("a.js"));
    }

    #[test]
    fn invalid_options_do_not_silently_change_startup() {
        let mut args = Options::default();
        for bad in ["", "html,", "scripting", "html+css"] {
            assert!(args.set(bad, Mode::Hot).is_err());
        }
        for bad in [r#"{"css":"hot"}"#, r#"{"html":"sometimes"}"#, "{}", "[]", "false", r#"{"render":true}"#] {
            assert_eq!(Options::default().settings(Some(bad), false).is_ok(), bad == "{}");
        }
        assert!(args.resolve(None, false).is_err());
        args.prepare = true;
        assert!(args.settings(None, true).is_err());
        assert!(args.settings(None, false).is_err());
    }

    #[test]
    fn prepared_files_require_identical_inputs_and_an_intact_payload() {
        let dir = std::env::temp_dir().join(crate::private_dir::temporary_name("lf-test-compiled"));
        let artifacts = Artifacts {
            dir: dir.clone(),
            launch: Options { prepare: true, ..Default::default() }.settings(None, false).unwrap(),
            failed: AtomicBool::new(false),
            changed: AtomicBool::new(false),
            trace: false,
        };
        let html = Part::Html { xml: false, scripting: true };
        let src = b"<noscript>one</noscript>";
        artifacts.save(html, src, b"one");
        assert_eq!(artifacts.load(html, src).unwrap(), b"one");
        assert!(artifacts.load(Part::Html { xml: true, scripting: true }, src).is_none());
        assert!(artifacts.load(Part::Html { xml: false, scripting: false }, src).is_none());
        let file = name(html, src);
        let mut bytes = std::fs::read(dir.join(&file)).unwrap();
        assert!(unpack(Part::Render, src, &bytes).is_none());
        assert!(unpack(html, b"<noscript>two</noscript>", &bytes).is_none());
        for len in 0..bytes.len() {
            assert!(unpack(html, src, &bytes[..len]).is_none());
        }
        *bytes.last_mut().unwrap() ^= 1;
        std::fs::write(dir.join(&file), bytes).unwrap();
        assert!(artifacts.load(html, src).is_none());
        artifacts.save(html, src, b"two");
        assert_eq!(artifacts.load(html, src).unwrap(), b"two");
        drop(artifacts);
        crate::private_dir::remove(&dir, &file);
        crate::private_dir::release(&dir);
        std::fs::remove_dir(dir).unwrap();
    }
}
