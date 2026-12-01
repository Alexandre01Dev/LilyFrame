//! A page's logic written in Froglet, run by the host in place of JavaScript (docs/froglet-page-logic.md).
//!
//! A page names its logic with `<script type="application/froglet" src="logic.flet">`. The site's build makes it a
//! native library with Froglet's C ABI (`frog build --lib logic.flet -o .lily/froglet`, the C# repository's
//! Docs/froglet/c-abi.md, ABI 1), which the host loads from `<site>/.lily/froglet/` and calls through a `JsWorld`: the
//! rest of the host (events found under the pointer, timers pumped at each frame, the DOM's changes compiled into the
//! page) is the same as for a page's JavaScript.
//!
//! # The contract
//!
//! The library exports four functions, its prefix the script's file name (`logic_start`, ...), each returning the
//! effects of the call as one text:
//!
//! | Export | Called when |
//! |---|---|
//! | `start(): String` | the page is loaded (required) |
//! | `handle(kind, action, target: String): String` | an event of type `kind` reached an element with `data-on-<kind>="<action>"` (the element itself or its nearest ancestor with one); `target` is that element's `id` ("" when it has none) |
//! | `timer(id: Int): String` | a timer the logic set is due |
//! | `message(channel, payload: String): String` | the host sent the page a message (an unbound-electron app's main process, `webContents.send`) |
//!
//! `handle`, `timer` and `message` are optional. An event that reaches no element naming a handler costs no call into
//! the library (H4.7: no call per element, a batch per call).
//!
//! The effects are lines (`\n`), each one effect whose fields are separated by tabs; in a field a backslash, a tab and
//! a line break are written `\\`, `\t` and `\n`:
//!
//! | Effect | Does |
//! |---|---|
//! | `text <id> <text>` | the element's children replaced by that text (`textContent`) |
//! | `attr <id> <name> <value>` | an attribute set (`on…` refused: no script of the page's runs here) |
//! | `rmattr <id> <name>` | an attribute removed |
//! | `log <text>` | a line in the page's console |
//! | `timer <n> <ms> <0/1>` | `timer(n)` called in `ms`, and every `ms` after when 1 (the same `n` replaces it) |
//! | `cancel <n>` | the timer `n` cancelled |
//! | `send <channel> <payload>` | a message to the host: the main process's `ipcMain` in an unbound-electron app, else the standard output |
//!
//! Elements are named by their `id` attribute. A batch that breaks the format, or goes past its bounds (`MAX_EFFECT_BYTES`,
//! `MAX_EFFECTS`, `MAX_TIMERS`), is refused whole: nothing of it is applied (budgets fail closed).
//!
//! # Trust
//!
//! The library is native code: it runs with the user's rights, outside any sandbox. It is loaded only when the host
//! grants `froglet-native` (`grants.rs`: FrogLight's `--grant froglet-native`, or an application's manifest the user
//! approved), never because it sits beside the content; without the grant the page's logic does not run at all (the
//! host says so). Untrusted Froglet is the C# side's to run on its VM (or WASM), never here (plan, part H).

use crate::json::{self, Json};
use crate::scripts::JsWorld;
use std::collections::HashMap;
use std::ffi::{CStr, c_char, c_void};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// The `type` of the script element that names a page's Froglet logic.
pub const SCRIPT_TYPE: &str = "application/froglet";
/// Froglet's C ABI this host speaks (`<prefix>_abi_version`).
pub const ABI_VERSION: i32 = 1;
/// The most effects text one call may return.
pub const MAX_EFFECT_BYTES: usize = 1 << 20;
/// The most effects one call may return.
pub const MAX_EFFECTS: usize = 10_000;
/// The most timers set at once.
pub const MAX_TIMERS: usize = 1024;
/// The shortest interval of a repeating timer (HTML's clamp of nested timers), so that one cannot spin the host.
pub const MIN_INTERVAL_MS: f64 = 4.0;
/// The folder of a site the libraries are in.
pub const LIBRARY_DIR: &str = ".lily/froglet";

/// The page's Froglet script: its `src` as written and the library's prefix (its file name without `.flet`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Script {
    pub src: String,
    pub prefix: String,
}

/// The page's Froglet script, when it has one: Ok(None) without; Err when it has one the host cannot name a library
/// for (no `src`, a name that is no C identifier, several).
pub fn script_of(document: &str) -> Result<Option<Script>, String> {
    if !document.contains(SCRIPT_TYPE) {
        return Ok(None);
    }
    let tree = json::parse(document).ok_or("froglet: the page's DOM is not readable")?;
    let mut found: Vec<String> = Vec::new();
    let mut stack = vec![&tree];
    while let Some(n) = stack.pop() {
        if n.get("t").and_then(Json::str) == Some("script")
            && let Some(a) = n.get("a")
            && a.get("type").and_then(Json::str).is_some_and(|t| t.trim().eq_ignore_ascii_case(SCRIPT_TYPE))
        {
            found.push(a.get("src").and_then(Json::str).unwrap_or("").to_string());
        }
        if let Some(c) = n.get("c") {
            stack.extend(c.array().iter().rev());
        }
    }
    match found.as_slice() {
        [] => Ok(None),
        [src] => {
            let file = src.rsplit(['/', '\\']).next().unwrap_or("");
            let prefix = file.strip_suffix(".flet").unwrap_or("");
            let identifier = prefix.chars().next().is_some_and(|c| c.is_ascii_lowercase() || c == '_')
                && prefix.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
            if !identifier {
                return Err(format!(
                    "froglet: the page's logic must be a .flet file whose name is a C identifier in lower case (logic.flet), not '{src}'"
                ));
            }
            Ok(Some(Script { src: src.clone(), prefix: prefix.to_string() }))
        }
        _ => Err(format!("froglet: the page names {} Froglet scripts; one page has one logic", found.len())),
    }
}

/// Where a site's build put the library of `script`: `<site>/.lily/froglet/<prefix>.dll` (`.dylib`, `.so`).
pub fn library_path(site: &Path, script: &Script) -> PathBuf {
    let ext = if cfg!(windows) {
        "dll"
    } else if cfg!(target_os = "macos") {
        "dylib"
    } else {
        "so"
    };
    site.join(LIBRARY_DIR).join(format!("{}.{ext}", script.prefix))
}

#[repr(C)]
struct FletString {
    utf8: *mut c_char,
    length: usize,
}

type CreateFn = unsafe extern "C" fn(*mut *mut c_void) -> i32;
type DestroyFn = unsafe extern "C" fn(*mut c_void);
type ErrorFn = unsafe extern "C" fn(*const c_void) -> *const c_char;
type FreeFn = unsafe extern "C" fn(*mut FletString);
type AbiFn = unsafe extern "C" fn() -> i32;
type StartFn = unsafe extern "C" fn(*mut c_void, *mut FletString) -> i32;
type HandleFn = unsafe extern "C" fn(*mut c_void, *const u8, usize, *const u8, usize, *const u8, usize, *mut FletString) -> i32;
type TimerFn = unsafe extern "C" fn(*mut c_void, i64, *mut FletString) -> i32;
type MessageFn = unsafe extern "C" fn(*mut c_void, *const u8, usize, *const u8, usize, *mut FletString) -> i32;

/// A Froglet library's entry points, loaded for the process (never freed).
pub struct Library {
    path: PathBuf,
    create: CreateFn,
    destroy: DestroyFn,
    error_code: ErrorFn,
    error_message: ErrorFn,
    free: FreeFn,
    start: StartFn,
    handle: Option<HandleFn>,
    timer: Option<TimerFn>,
    message: Option<MessageFn>,
    /// Whether a world holds its runtime (Froglet's ABI: one runtime at a time).
    in_use: AtomicBool,
    /// How long loading it took.
    pub load_time: Duration,
}

static LOADED: OnceLock<Mutex<Vec<(PathBuf, String, Result<&'static Library, String>)>>> = OnceLock::new();

/// The library at `path` with exports prefixed `prefix`: loaded the first time, its ABI checked.
pub fn load(path: &Path, prefix: &str) -> Result<&'static Library, String> {
    let loaded = LOADED.get_or_init(|| Mutex::new(Vec::new()));
    let mut loaded = loaded.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, _, lib)) = loaded.iter().find(|(p, x, _)| p == path && x == prefix) {
        return lib.clone();
    }
    let lib = open(path, prefix).map(|lib| &*Box::leak(Box::new(lib)));
    loaded.push((path.to_path_buf(), prefix.to_string(), lib.clone()));
    lib
}

fn open(path: &Path, prefix: &str) -> Result<Library, String> {
    if !path.is_file() {
        return Err(format!(
            "froglet: no library at {} (build it: frog build --lib {prefix}.flet -o {LIBRARY_DIR})",
            path.display()
        ));
    }
    let started = Instant::now();
    let module = crate::jsbridge::os::open(path)?;
    let sym = |name: &str| {
        let mut c = format!("{prefix}_{name}").into_bytes();
        c.push(0);
        crate::jsbridge::os::symbol(module, &c)
    };
    let need = |name: &str| sym(name).ok_or_else(|| format!("froglet: {} has no {prefix}_{name}", path.display()));
    // SAFETY: the exports of a library built by `frog build --lib` with this prefix, of the C ABI's types (ABI 1,
    // checked first).
    unsafe {
        let abi: AbiFn = std::mem::transmute::<*mut c_void, AbiFn>(need("abi_version")?);
        let version = abi();
        if version != ABI_VERSION {
            return Err(format!("froglet: {} speaks Froglet's C ABI {version}, this host {ABI_VERSION}", path.display()));
        }
        Ok(Library {
            path: path.to_path_buf(),
            create: std::mem::transmute::<*mut c_void, CreateFn>(need("runtime_create")?),
            destroy: std::mem::transmute::<*mut c_void, DestroyFn>(need("runtime_destroy")?),
            error_code: std::mem::transmute::<*mut c_void, ErrorFn>(need("error_code")?),
            error_message: std::mem::transmute::<*mut c_void, ErrorFn>(need("error_message")?),
            free: std::mem::transmute::<*mut c_void, FreeFn>(need("string_free")?),
            start: std::mem::transmute::<*mut c_void, StartFn>(need("start")?),
            handle: sym("handle").map(|p| std::mem::transmute::<*mut c_void, HandleFn>(p)),
            timer: sym("timer").map(|p| std::mem::transmute::<*mut c_void, TimerFn>(p)),
            message: sym("message").map(|p| std::mem::transmute::<*mut c_void, MessageFn>(p)),
            in_use: AtomicBool::new(false),
            load_time: started.elapsed(),
        })
    }
}

/// One effect of a call, decoded.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Text { id: String, text: String },
    Attr { id: String, name: String, value: Option<String> },
    Log(String),
    Timer { id: i64, ms: f64, repeat: bool },
    Cancel(i64),
    Send { channel: String, payload: String },
}

fn unescape(field: &str) -> Result<String, String> {
    let mut out = String::with_capacity(field.len());
    let mut chars = field.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('\\') => out.push('\\'),
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some(other) => return Err(format!("an unknown escape \\{other}")),
            None => return Err("a field ending in a lone backslash".into()),
        }
    }
    Ok(out)
}

/// A name of an attribute the logic may set: letters, digits, `-`, `_`, `:`, `.`, not an `on…` handler (no script of the
/// page's runs here: such an attribute would be inert, or run by a later world).
fn attribute_name(name: &str) -> Result<(), String> {
    let valid = !name.is_empty()
        && name.len() <= 256
        && name.chars().next().is_some_and(|c| c.is_ascii_alphabetic())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':' | '.'));
    if !valid {
        return Err(format!("'{name}' is no attribute's name"));
    }
    if name.len() >= 2 && name[..2].eq_ignore_ascii_case("on") {
        return Err(format!("the logic may not set the handler attribute '{name}'"));
    }
    Ok(())
}

/// The effects of a call: all of them, or the reason none is taken (a line that breaks the format, a bound passed).
pub fn parse_effects(text: &str) -> Result<Vec<Effect>, String> {
    if text.len() > MAX_EFFECT_BYTES {
        return Err(format!("{} bytes of effects (at most {MAX_EFFECT_BYTES})", text.len()));
    }
    let mut out = Vec::new();
    for (n, line) in text.split('\n').enumerate() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        if line.is_empty() {
            continue;
        }
        if out.len() == MAX_EFFECTS {
            return Err(format!("more than {MAX_EFFECTS} effects"));
        }
        let fields: Vec<&str> = line.split('\t').collect();
        let at = |e: String| format!("effect {} ({}): {e}", n + 1, fields[0]);
        let field = |i: usize| unescape(fields[i]).map_err(at);
        let count = |want: usize| if fields.len() == want { Ok(()) } else { Err(at(format!("{} fields, not {want}", fields.len()))) };
        let int = |i: usize| fields[i].parse::<i64>().map_err(|_| at(format!("'{}' is no integer", fields[i])));
        let effect = match fields[0] {
            "text" => {
                count(3)?;
                Effect::Text { id: field(1)?, text: field(2)? }
            }
            "attr" => {
                count(4)?;
                let name = field(2)?;
                attribute_name(&name).map_err(at)?;
                Effect::Attr { id: field(1)?, name, value: Some(field(3)?) }
            }
            "rmattr" => {
                count(3)?;
                let name = field(2)?;
                attribute_name(&name).map_err(at)?;
                Effect::Attr { id: field(1)?, name, value: None }
            }
            "log" => {
                count(2)?;
                Effect::Log(field(1)?)
            }
            "timer" => {
                count(4)?;
                let repeat = match fields[3] {
                    "0" => false,
                    "1" => true,
                    other => return Err(at(format!("'{other}' is neither 0 nor 1"))),
                };
                let ms = int(2)?.clamp(0, crate::scripts::MAX_TIMER_DELAY_MS as i64) as f64;
                Effect::Timer { id: int(1)?, ms, repeat }
            }
            "cancel" => {
                count(2)?;
                Effect::Cancel(int(1)?)
            }
            "send" => {
                count(3)?;
                Effect::Send { channel: field(1)?, payload: field(2)? }
            }
            other => return Err(format!("effect {}: no effect '{}'", n + 1, other.chars().take(40).collect::<String>())),
        };
        out.push(effect);
    }
    Ok(out)
}

#[derive(Clone, Debug)]
struct Timer {
    id: i64,
    due: f64,
    every: Option<f64>,
}

/// What the calls into the library cost (FFI and Froglet together): for measurements.
#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    /// The library's load (once a process) and the runtime's creation (its top-level code run).
    pub load: Duration,
    pub create: Duration,
    /// Calls into the library, and their time.
    pub calls: u64,
    pub time: Duration,
    /// Events that reached no handler (no call).
    pub skipped: u64,
}

/// A page's Froglet logic as the host's scripts see a JS world.
pub struct FrogletWorld {
    lib: &'static Library,
    rt: *mut c_void,
    /// The DOM's elements: by their `id` attribute (the first one, as getElementById), each one's `id`, its parent, its
    /// handlers (`data-on-<type>` → action).
    by_html_id: HashMap<String, i32>,
    html_id: HashMap<i32, String>,
    parent: HashMap<i32, i32>,
    handlers: HashMap<i32, Vec<(String, String)>>,
    /// The id of the next text node made (above the DOM's).
    next_node: i32,
    /// The DOM's changes not yet taken (`__lily_mutations`): JSON records, comma-separated.
    records: String,
    timers: Vec<Timer>,
    /// The page's clock at the last pump, and when that was.
    clock: (f64, Instant),
    /// The element a press began on (its click goes to what it and the release's share).
    pressed: Option<i32>,
    /// The messages sent to the host (`send`), the last 256: for tests and the standard output.
    sent: Vec<(String, String)>,
    stats: Stats,
}

impl FrogletWorld {
    /// The page's world on the library at `path` (prefix `prefix`): loaded, its runtime made (its top-level code run).
    pub fn open(path: &Path, prefix: &str) -> Result<FrogletWorld, String> {
        let lib = load(path, prefix)?;
        if lib.in_use.swap(true, Ordering::AcqRel) {
            return Err(format!("froglet: {} already runs a page (one runtime at a time)", lib.path.display()));
        }
        let started = Instant::now();
        let mut rt: *mut c_void = std::ptr::null_mut();
        // SAFETY: the library's create, given where to write its runtime.
        let status = unsafe { (lib.create)(&mut rt) };
        let create = started.elapsed();
        if status != 0 {
            let why = if rt.is_null() { "out of memory".to_string() } else { error_of(lib, rt) };
            // SAFETY: a runtime the create returned (NULL is ignored).
            unsafe { (lib.destroy)(rt) };
            lib.in_use.store(false, Ordering::Release);
            return Err(format!("froglet: the logic's top-level code failed: {why}"));
        }
        Ok(FrogletWorld {
            lib,
            rt,
            by_html_id: HashMap::new(),
            html_id: HashMap::new(),
            parent: HashMap::new(),
            handlers: HashMap::new(),
            next_node: 1 << 24,
            records: String::new(),
            timers: Vec::new(),
            clock: (0.0, Instant::now()),
            pressed: None,
            sent: Vec::new(),
            stats: Stats { load: lib.load_time, create, ..Stats::default() },
        })
    }

    pub fn stats(&self) -> Stats {
        self.stats
    }

    /// The messages the logic sent the host (`send`) when no app's main process took them, the last 256.
    pub fn sent(&self) -> &[(String, String)] {
        &self.sent
    }

    /// The page's clock now, as the last pump gave it plus the time since.
    fn now(&self) -> f64 {
        self.clock.0 + self.clock.1.elapsed().as_secs_f64() * 1000.0
    }

    fn load_dom(&mut self, arg: &str) -> Result<(), String> {
        let load = json::parse(arg).ok_or("froglet: the page's DOM is not readable")?;
        let doc = load.get("document").ok_or("froglet: the load has no document")?;
        let mut highest = 0i32;
        let mut stack: Vec<(&Json, Option<i32>)> = vec![(doc, None)];
        while let Some((n, up)) = stack.pop() {
            let Some(id) = n.get("i").and_then(Json::int).map(|v| v as i32) else { continue };
            highest = highest.max(id);
            if n.get("t").is_none() {
                continue;
            }
            if id >= 0 {
                if let Some(p) = up {
                    self.parent.insert(id, p);
                }
                if let Some(a) = n.get("a")
                    && let Json::Object(attrs) = a
                {
                    for (k, v) in attrs {
                        let Some(v) = v.str() else { continue };
                        if k == "id" {
                            self.by_html_id.entry(v.to_string()).or_insert(id);
                            self.html_id.insert(id, v.to_string());
                        } else if let Some(kind) = k.strip_prefix("data-on-") {
                            self.handlers.entry(id).or_default().push((kind.to_string(), v.to_string()));
                        }
                    }
                }
            }
            if let Some(c) = n.get("c") {
                for child in c.array().iter().rev() {
                    stack.push((child, (id >= 0).then_some(id)));
                }
            }
        }
        self.next_node = self.next_node.max(highest.saturating_add(1));
        Ok(())
    }

    /// The element nearest `target` (itself first) that names a handler for `kind`, and that handler.
    fn handler_for(&self, target: i32, kind: &str) -> Option<(i32, String)> {
        let mut at = Some(target);
        let mut steps = 0;
        while let Some(e) = at {
            if let Some(list) = self.handlers.get(&e)
                && let Some((_, action)) = list.iter().find(|(k, _)| k == kind)
            {
                return Some((e, action.clone()));
            }
            steps += 1;
            if steps > 4096 {
                return None;
            }
            at = self.parent.get(&e).copied();
        }
        None
    }

    fn ancestors(&self, e: i32) -> Vec<i32> {
        let mut out = vec![e];
        let mut at = e;
        while let Some(&p) = self.parent.get(&at) {
            if out.len() > 4096 {
                break;
            }
            out.push(p);
            at = p;
        }
        out
    }

    /// An event of `kind` on `target`: the logic's `handle` called when an element on the way up names a handler.
    fn dispatch(&mut self, target: i32, kind: &str) -> Result<(), String> {
        let Some((element, action)) = self.handler_for(target, kind) else {
            self.stats.skipped += 1;
            return Ok(());
        };
        let Some(handle) = self.lib.handle else { return Ok(()) };
        let id = self.html_id.get(&element).cloned().unwrap_or_default();
        let rt = self.rt;
        self.invoke(|out| unsafe {
            // SAFETY: the runtime this world holds; UTF-8 texts with their lengths; where to write the result.
            handle(rt, kind.as_ptr(), kind.len(), action.as_ptr(), action.len(), id.as_ptr(), id.len(), out)
        })
    }

    fn event(&mut self, arg: &str) -> Result<String, String> {
        let Some(m) = json::parse(arg) else { return Ok(String::new()) };
        let kind = m.get("type").and_then(Json::str).unwrap_or("");
        let target = m.get("target").and_then(Json::int).map(|t| t as i32);
        if m.get("class").and_then(Json::str) == Some("pointer") {
            // The host's pointer input: a press, then a release; a click on what both share (button 0), as a browser's.
            let button = m.get("init").and_then(|i| i.get("button")).and_then(Json::int).unwrap_or(0);
            match kind {
                "down" => {
                    self.pressed = target;
                    if let Some(t) = target {
                        self.dispatch(t, "pointerdown")?;
                    }
                }
                "up" => {
                    let pressed = self.pressed.take();
                    if let Some(t) = target {
                        self.dispatch(t, "pointerup")?;
                        if button == 0
                            && let Some(p) = pressed
                        {
                            let from = self.ancestors(p);
                            if let Some(&shared) = self.ancestors(t).iter().find(|e| from.contains(e)) {
                                self.dispatch(shared, "click")?;
                            }
                        }
                    }
                }
                _ => {}
            }
            return Ok(String::new());
        }
        if let Some(t) = target
            && !kind.is_empty()
        {
            self.dispatch(t, kind)?;
        }
        Ok(String::new())
    }

    /// A call into the library: its effects applied, or why not.
    fn invoke(&mut self, call: impl FnOnce(*mut FletString) -> i32) -> Result<(), String> {
        let mut out = FletString { utf8: std::ptr::null_mut(), length: 0 };
        let started = Instant::now();
        let status = call(&mut out);
        self.stats.time += started.elapsed();
        self.stats.calls += 1;
        let text = if out.utf8.is_null() || out.length == 0 {
            String::new()
        } else if out.length > MAX_EFFECT_BYTES {
            // SAFETY: a string the library made, freed by it.
            unsafe { (self.lib.free)(&mut out) };
            return Err(format!("froglet: {} bytes of effects (at most {MAX_EFFECT_BYTES}): none applied", out.length));
        } else {
            // SAFETY: `length` bytes the library wrote at `utf8`.
            let bytes = unsafe { std::slice::from_raw_parts(out.utf8 as *const u8, out.length) };
            String::from_utf8_lossy(bytes).into_owned()
        };
        // SAFETY: as above; NULL and empty are ignored.
        unsafe { (self.lib.free)(&mut out) };
        if status != 0 {
            return Err(format!("froglet: {}", error_of(self.lib, self.rt)));
        }
        let effects = parse_effects(&text).map_err(|e| format!("froglet: the logic's effects were refused, none applied: {e}"))?;
        self.apply(effects)
    }

    fn apply(&mut self, effects: Vec<Effect>) -> Result<(), String> {
        let timers_after = {
            let mut ids: Vec<i64> = self.timers.iter().map(|t| t.id).collect();
            for e in &effects {
                match e {
                    Effect::Timer { id, .. } if !ids.contains(id) => ids.push(*id),
                    Effect::Cancel(id) => ids.retain(|i| i != id),
                    _ => {}
                }
            }
            ids.len()
        };
        if timers_after > MAX_TIMERS {
            return Err(format!("froglet: the logic's effects were refused, none applied: {timers_after} timers (at most {MAX_TIMERS})"));
        }
        for e in effects {
            match e {
                Effect::Text { id, text } => {
                    let Some(&element) = self.by_html_id.get(&id) else {
                        self.console("warn", &format!("froglet: no element with the id '{id}'"));
                        continue;
                    };
                    let node = self.next_node;
                    self.next_node = self.next_node.saturating_add(1);
                    self.record(&format!("{{\"o\":\"text\",\"i\":{element},\"x\":{},\"t\":{node}}}", json::quote(&text)));
                }
                Effect::Attr { id, name, value } => {
                    let Some(&element) = self.by_html_id.get(&id) else {
                        self.console("warn", &format!("froglet: no element with the id '{id}'"));
                        continue;
                    };
                    let v = value.as_deref().map_or_else(|| "null".to_string(), json::quote);
                    self.record(&format!("{{\"o\":\"attr\",\"i\":{element},\"n\":{},\"v\":{v}}}", json::quote(&name)));
                    if name == "id" {
                        if self.by_html_id.get(&id) == Some(&element) {
                            self.by_html_id.remove(&id);
                        }
                        self.html_id.remove(&element);
                        if let Some(new) = value.clone() {
                            self.by_html_id.entry(new.clone()).or_insert(element);
                            self.html_id.insert(element, new);
                        }
                    } else if let Some(kind) = name.strip_prefix("data-on-") {
                        let list = self.handlers.entry(element).or_default();
                        list.retain(|(k, _)| k != kind);
                        if let Some(action) = value {
                            list.push((kind.to_string(), action));
                        }
                    }
                }
                Effect::Log(text) => self.console("log", &text),
                Effect::Timer { id, ms, repeat } => {
                    self.timers.retain(|t| t.id != id);
                    let every = repeat.then_some(ms.max(MIN_INTERVAL_MS));
                    self.timers.push(Timer { id, due: self.now() + ms, every });
                }
                Effect::Cancel(id) => self.timers.retain(|t| t.id != id),
                Effect::Send { channel, payload } => self.send(channel, payload),
            }
        }
        Ok(())
    }

    fn record(&mut self, json: &str) {
        if !self.records.is_empty() {
            self.records.push(',');
        }
        self.records.push_str(json);
    }

    fn console(&mut self, level: &str, text: &str) {
        let arg = format!("[{},{}]", json::quote(level), json::quote(text));
        // (Outside a call of the host's scripts there is no console: the standard error has it.)
        if crate::scripts::host_op("console", &arg).is_none() && !crate::scripts::in_call() {
            eprintln!("console.{level}: {text}");
        }
    }

    fn send(&mut self, channel: String, payload: String) {
        if crate::electron::active() {
            let message = format!("{{\"t\":\"send\",\"ch\":{},\"a\":[{}]}}", json::quote(&channel), json::quote(&payload));
            crate::electron::send_from_page(&message);
        } else {
            println!("froglet: message {} {}", channel, payload.replace('\n', "\\n"));
        }
        if self.sent.len() == 256 {
            self.sent.remove(0);
        }
        self.sent.push((channel, payload));
    }

    /// Messages from the host's plugins (`__lily_plugin`: `[[name, [message…]]…]`): the electron plugin's sends
    /// (`{"t":"send","ch","a"}`) go to `message(channel, payload)`, the payload the first argument when it is a text,
    /// else the arguments' JSON.
    fn plugin(&mut self, arg: &str) -> Result<(), String> {
        let Some(list) = json::parse(arg) else { return Ok(()) };
        for batch in list.array() {
            let parts = batch.array();
            if parts.first().and_then(Json::str) != Some("electron") {
                continue;
            }
            for m in parts.get(1).map(Json::array).unwrap_or(&[]) {
                if m.get("t").and_then(Json::str) != Some("send") {
                    continue;
                }
                let channel = m.get("ch").and_then(Json::str).unwrap_or("").to_string();
                let args = m.get("a");
                let payload = match args.map(Json::array).and_then(|a| a.first()) {
                    Some(Json::String(s)) if args.map(Json::array).map_or(0, <[Json]>::len) == 1 => s.clone(),
                    _ => args.map(json::stringify).unwrap_or_default(),
                };
                self.message(&channel, &payload)?;
            }
        }
        Ok(())
    }

    fn message(&mut self, channel: &str, payload: &str) -> Result<(), String> {
        let Some(message) = self.lib.message else { return Ok(()) };
        let rt = self.rt;
        self.invoke(|out| unsafe {
            // SAFETY: the runtime this world holds; UTF-8 texts with their lengths; where to write the result.
            message(rt, channel.as_ptr(), channel.len(), payload.as_ptr(), payload.len(), out)
        })
    }

    /// The timers due by `now` (those set before this pump: one a timer sets now waits for the next), in their order.
    fn pump(&mut self, now: f64) -> Result<String, String> {
        if now.is_finite() {
            self.clock = (now, Instant::now());
        }
        let mut due: Vec<(f64, i64)> = self.timers.iter().filter(|t| t.due <= now).map(|t| (t.due, t.id)).collect();
        due.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut first_error = None;
        for (at, id) in due {
            // (Cancelled or set again by a timer before it: not this one any more.)
            let Some(i) = self.timers.iter().position(|t| t.id == id && t.due == at) else { continue };
            match self.timers[i].every {
                // (A late repeat goes on from now: no burst to catch up.)
                Some(every) => self.timers[i].due = if at + every > now { at + every } else { now + every },
                None => {
                    self.timers.remove(i);
                }
            }
            if let Some(timer) = self.lib.timer {
                let rt = self.rt;
                // SAFETY: the runtime this world holds; where to write the result.
                if let Err(e) = self.invoke(|out| unsafe { timer(rt, id, out) }) {
                    first_error.get_or_insert(e);
                }
            }
        }
        match first_error {
            Some(e) => Err(e),
            None => Ok(self.next()),
        }
    }

    fn next(&self) -> String {
        self.timers.iter().map(|t| t.due).min_by(f64::total_cmp).map(|d| format!("{d:.3}")).unwrap_or_default()
    }
}

fn error_of(lib: &Library, rt: *mut c_void) -> String {
    let text = |p: *const c_char| {
        if p.is_null() {
            String::new()
        } else {
            // SAFETY: a NUL-terminated text the library keeps until its next call.
            unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
        }
    };
    // SAFETY: the runtime the library made.
    let (code, message) = unsafe { (text((lib.error_code)(rt)), text((lib.error_message)(rt))) };
    if code.is_empty() { message } else { format!("{code}: {message}") }
}

impl Drop for FrogletWorld {
    fn drop(&mut self) {
        // SAFETY: the runtime this world made, released once.
        unsafe { (self.lib.destroy)(self.rt) };
        self.lib.in_use.store(false, Ordering::Release);
    }
}

impl JsWorld for FrogletWorld {
    fn call(&mut self, name: &str, arg: &str) -> Result<String, String> {
        match name {
            // (The page's clock starts with its scripts, right before the load: a timer the start sets is due on the
            // clock the pumps give, not on one started when the world was opened, earlier by the window's creation.)
            "__lily_load" => {
                self.clock = (0.0, Instant::now());
                self.load_dom(arg).map(|_| String::new())
            }
            "__lily_run" => {
                let (start, rt) = (self.lib.start, self.rt);
                // SAFETY: the runtime this world holds; where to write the result.
                self.invoke(|out| unsafe { start(rt, out) }).map(|_| String::new())
            }
            "__lily_event" => self.event(arg),
            "__lily_mutations" => {
                let records = std::mem::take(&mut self.records);
                Ok(format!("[{records}]"))
            }
            "__lily_next" => Ok(self.next()),
            "__lily_pump" => self.pump(arg.trim().parse().unwrap_or(f64::NAN)),
            "__lily_message" => self.message("message", arg).map(|_| String::new()),
            "__lily_plugin" => self.plugin(arg).map(|_| String::new()),
            _ => Ok(String::new()),
        }
    }

    fn run_jobs(&mut self) -> Result<(), String> {
        Ok(())
    }

    /// No bytecode: the logic is the library.
    fn load_bytecode(&mut self, _envelope: &[u8]) -> bool {
        false
    }

    /// Native code cannot be stopped mid-call: a budget is not kept (the grant is the user's trust in it).
    fn set_budget(&mut self, _ms: u32) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effects_decode_their_fields_and_escapes() {
        let text = "text\tcount\tCount: 1\nattr\treset\tdisabled\t\nrmattr\treset\tdisabled\nlog\ta\\tb\\\\c\\nd\n\
                    timer\t1\t1000\t1\ncancel\t1\nsend\tready\tcounter\n";
        let effects = parse_effects(text).unwrap();
        assert_eq!(
            effects,
            vec![
                Effect::Text { id: "count".into(), text: "Count: 1".into() },
                Effect::Attr { id: "reset".into(), name: "disabled".into(), value: Some(String::new()) },
                Effect::Attr { id: "reset".into(), name: "disabled".into(), value: None },
                Effect::Log("a\tb\\c\nd".into()),
                Effect::Timer { id: 1, ms: 1000.0, repeat: true },
                Effect::Cancel(1),
                Effect::Send { channel: "ready".into(), payload: "counter".into() },
            ]
        );
        assert_eq!(parse_effects("").unwrap(), vec![]);
    }

    #[test]
    fn a_batch_that_breaks_the_format_is_refused_whole() {
        for bad in [
            "text\tcount\n",
            "text\tcount\ta\tb\n",
            "log\tbad \\x escape\n",
            "log\tends in \\\n",
            "timer\t1\tsoon\t0\n",
            "timer\t1\t10\t2\n",
            "cancel\tone\n",
            "eval\tsomething\n",
            "attr\tx\tonclick\talert(1)\n",
            "attr\tx\tONLOAD\tx\n",
            "attr\tx\tbad name\tx\n",
            "rmattr\tx\t\n",
        ] {
            let text = format!("log\tfirst\n{bad}");
            assert!(parse_effects(&text).is_err(), "{bad:?} was taken");
        }
    }

    #[test]
    fn effects_past_their_bounds_are_refused() {
        let many = "cancel\t1\n".repeat(MAX_EFFECTS + 1);
        assert!(parse_effects(&many).unwrap_err().contains("more than"));
        let big = format!("log\t{}\n", "x".repeat(MAX_EFFECT_BYTES));
        assert!(parse_effects(&big).unwrap_err().contains("bytes"));
        // Delays outside an i64 or below zero: refused, clamped.
        assert!(parse_effects("timer\t1\t99999999999999999999\t0").is_err());
        assert_eq!(parse_effects("timer\t1\t-5\t0").unwrap(), vec![Effect::Timer { id: 1, ms: 0.0, repeat: false }]);
    }

    #[test]
    fn the_script_names_its_library() {
        let doc = r#"{"i":0,"t":"root","a":{},"c":[{"i":1,"t":"html","a":{},"c":[{"i":2,"t":"script","a":{"type":"application/froglet","src":"logic.flet"},"r":""}]}]}"#;
        assert_eq!(script_of(doc).unwrap(), Some(Script { src: "logic.flet".into(), prefix: "logic".into() }));
        let site = Path::new("site");
        let path = library_path(site, &script_of(doc).unwrap().unwrap());
        assert!(path.starts_with(site.join(".lily").join("froglet")), "{}", path.display());
        assert_eq!(script_of(r#"{"i":0,"t":"root","a":{},"c":[]}"#).unwrap(), None);
        for src in ["", "Logic.flet", "lo-gic.flet", "logic.js", "../x/9logic.flet"] {
            let doc = doc.replace("logic.flet", src);
            assert!(script_of(&doc).is_err(), "{src:?} was taken");
        }
        let two = doc.replace(r#""r":""}"#, r#""r":""},{"i":3,"t":"script","a":{"type":"application/froglet","src":"b.flet"},"r":""}"#);
        assert!(script_of(&two).is_err());
    }

    #[test]
    fn a_missing_library_is_said() {
        let e = FrogletWorld::open(Path::new("no/such/logic.dll"), "logic").err().unwrap();
        assert!(e.contains("no library") && e.contains("frog build --lib"), "{e}");
    }
}
