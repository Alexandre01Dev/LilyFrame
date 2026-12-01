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

/// What the page's root element's `data-platform` says natively: the operating system, named as Froglet's
/// std.platform `name()` names it (LILYFRAME_MOBILE_PLAN.md §9). The web build's runtime says `web` (froglet-page.js),
/// so that one page's CSS serves every target ([data-platform=web], [data-platform=macos]).
pub const PLATFORM: &str = if cfg!(target_os = "windows") {
    "windows"
} else if cfg!(target_os = "android") {
    "android"
} else if cfg!(target_os = "ios") {
    "ios"
} else if cfg!(target_os = "macos") {
    "macos"
} else if cfg!(target_os = "linux") {
    "linux"
} else {
    "unknown"
};

/// What the page's root element's `data-form-factor` says natively: `desktop`, FrogLight's only form today. The web
/// build's runtime says `mobile`, `tablet` or `desktop`, from media queries.
pub const FORM_FACTOR: &str = "desktop";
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
            if !is_prefix(prefix) {
                return Err(format!(
                    "froglet: the page's logic must be a .flet file whose name is a C identifier in lower case (logic.flet), not '{src}'"
                ));
            }
            Ok(Some(Script { src: src.clone(), prefix: prefix.to_string() }))
        }
        _ => Err(format!("froglet: the page names {} Froglet scripts; one page has one logic", found.len())),
    }
}

/// Whether `prefix` may name a library: a C identifier in lower case (no path, no dot, no drive, no device name's
/// punctuation), at most 64 characters.
fn is_prefix(prefix: &str) -> bool {
    prefix.len() <= 64
        && prefix.chars().next().is_some_and(|c| c.is_ascii_lowercase() || c == '_')
        && prefix.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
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

/// The library of `script` that a host may load for a page of the site `site`: `library_path` as it is on this disk,
/// or why none. Refused (audit 2026-12-01):
/// - a site that stands for addresses of the web or of an app's scheme (`lilyframe_compiler::site::set_scheme_site`:
///   an unbound-electron window's page from the network, or bytes a protocol handler answered, kept in the main
///   process's spool). Every file of such a folder is bytes a server or a handler sent: a page of the web that names
///   `.lily/froglet/logic.dll` as an image has it written there, and its next load would run it as native code in a
///   window granted `froglet-native` (UNBOUND_ELECTRON_FROGLIGHT_ARGS applies to every window of the app);
/// - a library whose real place (links and junctions resolved) is not in the site's own `.lily/froglet` folder: a link
///   in a site's tree (a cloned repository, an unpacked archive) naming a library elsewhere on the disk;
/// - a prefix that is no lower-case C identifier (`script_of` gives only such ones; a `Script` made by hand may not).
pub fn locate(site: &Path, script: &Script) -> Result<PathBuf, String> {
    if !is_prefix(&script.prefix) {
        return Err(format!("froglet: '{}' is no library's name (a C identifier in lower case)", script.prefix));
    }
    let real_site = std::fs::canonicalize(site).map_err(|e| format!("froglet: the site {} is not readable: {e}", site.display()))?;
    if is_network_page() {
        return Err("froglet: the page came from the web (an Electron app's window): its logic does not run as native code".into());
    }
    let mirrors = MIRRORS.lock().unwrap_or_else(|e| e.into_inner());
    let in_mirror = mirrors.iter().any(|m| real_site.starts_with(m));
    drop(mirrors);
    for spelling in [site.to_path_buf(), std::path::absolute(site).unwrap_or_else(|_| site.to_path_buf()), plain(&real_site)] {
        if in_mirror
            || lilyframe_compiler::site::site_root(&spelling.to_string_lossy())
                .is_some_and(|root| lilyframe_compiler::site::scheme_site_address(root.trim_end_matches('\\')).is_some())
        {
            return Err(format!(
                "froglet: the page's logic does not run from {}: that folder holds what a server or an app's protocol \
                 handler answered, not a site of this disk",
                site.display()
            ));
        }
    }
    let path = library_path(&real_site, script);
    let shown = library_path(site, script);
    let missing = || format!("froglet: no library at {} (build it: frog build --lib {}.flet -o {LIBRARY_DIR})", shown.display(), script.prefix);
    if std::fs::symlink_metadata(&path).is_err() {
        return Err(missing());
    }
    let real = std::fs::canonicalize(&path).map_err(|_| missing())?;
    if !real.starts_with(real_site.join(LIBRARY_DIR)) {
        return Err(format!(
            "froglet: {} leads outside the site's {LIBRARY_DIR} folder ({}): not loaded",
            shown.display(),
            plain(&real).display()
        ));
    }
    if !real.is_file() {
        return Err(missing());
    }
    Ok(plain(&real))
}

/// The folders, as they are on disk (links resolved), that hold what a server or an app's protocol handler answered
/// (`mark_mirror`): no logic runs from them nor from a folder inside them.
static MIRRORS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

/// Marks `root` as a folder whose files a server or an app's protocol handler wrote (an unbound-electron window's
/// `schemeSite`, electron.rs): `locate` refuses a site in it, by any spelling of it.
pub fn mark_mirror(root: &Path) {
    let real = std::fs::canonicalize(root).unwrap_or_else(|_| std::path::absolute(root).unwrap_or_else(|_| root.to_path_buf()));
    let mut mirrors = MIRRORS.lock().unwrap_or_else(|e| e.into_inner());
    if !mirrors.contains(&real) {
        mirrors.push(real);
    }
}

#[cfg(test)]
pub(crate) fn is_marked_mirror(root: &Path) -> bool {
    let real = std::fs::canonicalize(root).unwrap_or_else(|_| std::path::absolute(root).unwrap_or_else(|_| root.to_path_buf()));
    MIRRORS.lock().unwrap_or_else(|e| e.into_inner()).contains(&real)
}

/// Whether this process's page came from the web (an unbound-electron window's INIT says `network`): set once, for
/// the process (a window's page is its process's). In the tests, one per thread: electron.rs's tests connect pages of
/// the web while other tests locate libraries.
#[cfg(not(test))]
static NETWORK_PAGE: AtomicBool = AtomicBool::new(false);
#[cfg(test)]
thread_local! {
    static NETWORK_PAGE_OF_THREAD: AtomicBool = const { AtomicBool::new(false) };
}

/// Marks this process's page as one from the web: `locate` then refuses every site.
pub fn mark_network_page() {
    #[cfg(not(test))]
    NETWORK_PAGE.store(true, Ordering::Release);
    #[cfg(test)]
    NETWORK_PAGE_OF_THREAD.with(|n| n.store(true, Ordering::Release));
}

fn is_network_page() -> bool {
    #[cfg(not(test))]
    return NETWORK_PAGE.load(Ordering::Acquire);
    #[cfg(test)]
    return NETWORK_PAGE_OF_THREAD.with(|n| n.load(Ordering::Acquire));
}

/// A canonical path without Windows's `\\?\` prefix when it names a drive's path (`\\?\C:\a` is `C:\a`).
fn plain(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => path.to_path_buf(),
    }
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
    let module = loader::open(path)?;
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

/// How a Froglet library is loaded. On Windows, its own dependencies are looked for beside it and in System32 only
/// (`LoadLibraryExW` with LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32), never in the current
/// folder, the executable's folder or PATH as `LoadLibraryW`'s default order has it (audit 2026-12-01: a DLL of the
/// name a library imports, put in the folder FrogLight was started from or in a folder of PATH, ran in its place).
/// Elsewhere, dlopen as the JS bridge's.
mod loader {
    use std::ffi::c_void;
    use std::path::Path;

    #[cfg(windows)]
    pub fn open(path: &Path) -> Result<*mut c_void, String> {
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn LoadLibraryExW(name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
        }
        const LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR: u32 = 0x0000_0100;
        const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x0000_0800;
        // (LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR needs a full path.)
        let full = std::path::absolute(path).map_err(|e| format!("cannot load {}: {e}", path.display()))?;
        let wide: Vec<u16> = full.as_os_str().encode_wide().chain(Some(0)).collect();
        // SAFETY: a NUL-terminated full path; no file handle; documented flags.
        let module = unsafe {
            LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32)
        };
        if module.is_null() {
            Err(format!(
                "cannot load {}: {} (its own dependencies are looked for beside it and in System32 only)",
                full.display(),
                std::io::Error::last_os_error()
            ))
        } else {
            Ok(module)
        }
    }

    #[cfg(not(windows))]
    pub fn open(path: &Path) -> Result<*mut c_void, String> {
        crate::jsbridge::os::open(path)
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
        return Err(format!("'{}' is no attribute's name", short(name)));
    }
    if name.len() >= 2 && name[..2].eq_ignore_ascii_case("on") {
        return Err(format!("the logic may not set the handler attribute '{name}'"));
    }
    // (An iframe's srcdoc is a document, its scripts a JS world's: script by another name.)
    if name.eq_ignore_ascii_case("srcdoc") {
        return Err(format!("the logic may not set '{name}' (a document with its own scripts)"));
    }
    Ok(())
}

/// The attributes whose value is a URL a click, a form or a frame follows (the local name: `xlink:href` is `href`).
const URL_ATTRIBUTES: &[&str] = &[
    "href", "src", "action", "formaction", "data", "poster", "background", "cite", "codebase", "longdesc", "lowsrc",
    "dynsrc", "ping", "manifest", "icon", "archive", "classid", "profile", "usemap",
];

/// A value the logic may give the attribute `name`: in a URL attribute, no `javascript:` or `vbscript:` address (script
/// by another name, as `on…`), nor a `data:` one other than a raster image's (a frame's `data:text/html` is a document
/// with scripts). The scheme read as the URL parser reads it: leading spaces and controls skipped, tabs and line
/// breaks anywhere removed, letters in any case.
fn attribute_value(name: &str, value: &str) -> Result<(), String> {
    let local = name.rsplit(':').next().unwrap_or(name);
    if !URL_ATTRIBUTES.iter().any(|u| u.eq_ignore_ascii_case(local)) {
        return Ok(());
    }
    let url: String = value.trim_start_matches(|c: char| c <= ' ').chars().filter(|c| !matches!(c, '\t' | '\n' | '\r')).take(64).collect();
    let lower = url.to_ascii_lowercase();
    let Some((scheme, rest)) = lower.split_once(':') else { return Ok(()) };
    let refused = match scheme {
        "javascript" | "vbscript" => true,
        "data" => !rest.trim_start().starts_with("image/") || rest.trim_start().starts_with("image/svg"),
        _ => false,
    };
    if refused {
        return Err(format!("the logic may not give '{name}' a {scheme}: address"));
    }
    Ok(())
}

/// A text as an error message shows it: its first 64 characters.
fn short(text: &str) -> String {
    let mut out: String = text.chars().take(64).collect();
    if out.len() < text.len() {
        out.push('…');
    }
    out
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
        let int = |i: usize| fields[i].parse::<i64>().map_err(|_| at(format!("'{}' is no integer", short(fields[i]))));
        let effect = match fields[0] {
            "text" => {
                count(3)?;
                Effect::Text { id: field(1)?, text: field(2)? }
            }
            "attr" => {
                count(4)?;
                let name = field(2)?;
                attribute_name(&name).map_err(at)?;
                let value = field(3)?;
                attribute_value(&name, &value).map_err(at)?;
                Effect::Attr { id: field(1)?, name, value: Some(value) }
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
                    other => return Err(at(format!("'{}' is neither 0 nor 1", short(other)))),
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
        let mut root: Option<i32> = None;
        let mut stack: Vec<(&Json, Option<i32>)> = vec![(doc, None)];
        while let Some((n, up)) = stack.pop() {
            let Some(id) = n.get("i").and_then(Json::int).map(|v| v as i32) else { continue };
            highest = highest.max(id);
            if n.get("t").is_none() {
                continue;
            }
            if id >= 0 {
                if root.is_none() && n.get("t").and_then(Json::str) == Some("html") {
                    root = Some(id);
                }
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
        // Where the page runs, as the web build's froglet-page.js says it (`web`; `mobile`, `tablet`, `desktop`): one
        // page's CSS serves every target with [data-platform=...] and [data-form-factor=...] (FROGLET_SPEC.md §15.3).
        // The device the host says (lilyframe_compiler::device: a phone's `mobile` or `tablet`, the platform FrogLight
        // was told with --platform), the same values the compiler marks the root with; PLATFORM and FORM_FACTOR are
        // what it says when nothing was set on a desktop.
        if let Some(root) = root {
            let device = lilyframe_compiler::device::get();
            let (platform, form) = (device.platform, device.form_factor);
            self.record(&format!("{{\"o\":\"attr\",\"i\":{root},\"n\":\"data-platform\",\"v\":\"{platform}\"}}"));
            self.record(&format!("{{\"o\":\"attr\",\"i\":{root},\"n\":\"data-form-factor\",\"v\":\"{form}\"}}"));
        }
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
        let text = self.call_text(call)?;
        let effects = parse_effects(&text).map_err(|e| format!("froglet: the logic's effects were refused, none applied: {e}"))?;
        self.apply(effects)
    }

    /// A call into the library: the effects it returned, as their text, or its error.
    fn call_text(&mut self, call: impl FnOnce(*mut FletString) -> i32) -> Result<String, String> {
        let mut out = FletString { utf8: std::ptr::null_mut(), length: 0 };
        let started = Instant::now();
        let status = call(&mut out);
        self.stats.time += started.elapsed();
        self.stats.calls += 1;
        let text = if out.utf8.is_null() || out.length == 0 {
            String::new()
        } else if out.length > MAX_EFFECT_BYTES {
            // (Read before the free, which zeroes it.)
            let length = out.length;
            // SAFETY: a string the library made, freed by it.
            unsafe { (self.lib.free)(&mut out) };
            return Err(format!("froglet: {length} bytes of effects (at most {MAX_EFFECT_BYTES}): none applied"));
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
        Ok(text)
    }

    /// One of the logic's entry points called as the page would call it (`start`, `handle(kind, action, target)`,
    /// `timer(id)`, `message(channel, payload)`), its effects returned as their text and not applied: what a test
    /// compares with another build of the same logic (the web build, docs/froglet-page-logic.md).
    pub fn call_raw(&mut self, function: &str, args: &[&str]) -> Result<String, String> {
        let rt = self.rt;
        let arity = |n: usize| if args.len() == n { Ok(()) } else { Err(format!("froglet: {function} takes {n} arguments")) };
        match function {
            "start" => {
                arity(0)?;
                let start = self.lib.start;
                // SAFETY: the runtime this world holds; where to write the result.
                self.call_text(|out| unsafe { start(rt, out) })
            }
            "handle" => {
                arity(3)?;
                let handle = self.lib.handle.ok_or("froglet: the logic exports no handle")?;
                let (k, a, t) = (args[0], args[1], args[2]);
                // SAFETY: as above; UTF-8 texts with their lengths.
                self.call_text(|out| unsafe { handle(rt, k.as_ptr(), k.len(), a.as_ptr(), a.len(), t.as_ptr(), t.len(), out) })
            }
            "timer" => {
                arity(1)?;
                let timer = self.lib.timer.ok_or("froglet: the logic exports no timer")?;
                let id: i64 = args[0].parse().map_err(|_| format!("froglet: '{}' is no timer id", args[0]))?;
                // SAFETY: as above.
                self.call_text(|out| unsafe { timer(rt, id, out) })
            }
            "message" => {
                arity(2)?;
                let message = self.lib.message.ok_or("froglet: the logic exports no message")?;
                let (c, p) = (args[0], args[1]);
                // SAFETY: as above.
                self.call_text(|out| unsafe { message(rt, c.as_ptr(), c.len(), p.as_ptr(), p.len(), out) })
            }
            _ => Err(format!("froglet: no entry point '{function}'")),
        }
    }

    fn apply(&mut self, effects: Vec<Effect>) -> Result<(), String> {
        let timers_after = {
            // (A set: a batch of 10,000 timers and cancels against 1,024 set ones costs no quadratic scan.)
            let mut ids: std::collections::HashSet<i64> = self.timers.iter().map(|t| t.id).collect();
            for e in &effects {
                match e {
                    Effect::Timer { id, .. } => {
                        ids.insert(*id);
                    }
                    Effect::Cancel(id) => {
                        ids.remove(id);
                    }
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
        // Above the longest delay a timer takes (as setTimeout's): that delay.
        let longest = crate::scripts::MAX_TIMER_DELAY_MS as f64;
        assert_eq!(parse_effects(&format!("timer\t1\t{}\t1", i64::MAX)).unwrap(), vec![Effect::Timer { id: 1, ms: longest, repeat: true }]);
        // Lines ending in CR LF: the CR is the line's end, not its last field's.
        assert_eq!(
            parse_effects("log\ta\r\ntext\tx\tb\r\n").unwrap(),
            vec![Effect::Log("a".into()), Effect::Text { id: "x".into(), text: "b".into() }]
        );
    }

    /// An attribute's name is a plain one: a letter first, then letters, digits, `-_:.`, at most 256 characters.
    #[test]
    fn attribute_names_are_plain_names() {
        for name in ["1x", "-x", "_x", ":x", ".x", "x y", "x\"", "x=", "x>"] {
            assert!(parse_effects(&format!("attr\tx\t{name}\tv")).unwrap_err().contains("no attribute's name"), "{name:?}");
            assert!(parse_effects(&format!("rmattr\tx\t{name}")).is_err(), "{name:?}");
        }
        let longest = format!("a{}", "b".repeat(255));
        assert!(parse_effects(&format!("attr\tx\t{longest}\tv")).is_ok());
        assert!(parse_effects(&format!("attr\tx\t{longest}b\tv")).unwrap_err().contains("no attribute's name"));
        assert!(parse_effects("rmattr\tx\tonclick").is_err() && parse_effects("rmattr\tx\tdata-x").is_ok());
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

    // ---- Audit 2026-12-01 (sec/froglet-page-logic-audit) ----

    /// A folder of its own under the temporary folder, emptied first.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lfh-froglet-audit-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn logic() -> Script {
        Script { src: "logic.flet".into(), prefix: "logic".into() }
    }

    /// A link at `link` to the folder `target`: a junction on Windows (no privilege needed), a symbolic link elsewhere.
    fn folder_link(link: &Path, target: &Path) -> bool {
        #[cfg(windows)]
        {
            std::process::Command::new("cmd")
                .arg("/C")
                .arg("mklink")
                .arg("/J")
                .arg(link)
                .arg(target)
                .stdout(std::process::Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(target, link).is_ok()
        }
    }

    #[test]
    fn a_url_attribute_takes_no_script_address() {
        for bad in [
            "attr\tx\thref\tjavascript:alert(1)",
            "attr\tx\tHREF\tJaVaScRiPt:alert(1)",
            "attr\tx\thref\t \\tjava\\tscript:alert(1)",
            "attr\tx\thref\t\u{1}javascript:alert(1)",
            "attr\tx\tsrc\tvbscript:msgbox(1)",
            "attr\tx\tsrc\tdata:text/html,<script>alert(1)</script>",
            "attr\tx\tsrc\tdata:image/svg+xml,<svg onload=alert(1)>",
            "attr\tx\taction\tjavascript:alert(1)",
            "attr\tx\tformaction\tjavascript:alert(1)",
            "attr\tx\txlink:href\tjavascript:alert(1)",
            "attr\tx\tdata\tjavascript:alert(1)",
            "attr\tx\tsrcdoc\t<script>alert(1)</script>",
            "attr\tx\tSrcDoc\tx",
            "rmattr\tx\tonclick",
        ] {
            assert!(parse_effects(&format!("log\tfirst\n{bad}\n")).is_err(), "{bad:?} was taken");
        }
        for good in [
            "attr\tx\thref\tpage2.html",
            "attr\tx\thref\thttps://example.com/javascript:x",
            "attr\tx\ttitle\tjavascript: the language",
            "attr\tx\tdata-note\tjavascript:x",
            "attr\tx\tsrc\tdata:image/png;base64,AAAA",
            "attr\tx\thref\t#top",
            "rmattr\tx\tsrcset",
        ] {
            assert_eq!(parse_effects(good).map(|e| e.len()), Ok(1), "{good:?} was refused");
        }
    }

    #[test]
    fn errors_quote_at_most_a_short_piece_of_the_batch() {
        let long = "9".repeat(100_000);
        for text in [format!("timer\t{long}\t1\t0"), format!("timer\t1\t1\t{long}"), format!("attr\tx\t{long}!\tv")] {
            let e = parse_effects(&text).unwrap_err();
            assert!(e.len() < 400, "{} bytes of error", e.len());
        }
    }

    /// A seeded generator (xorshift64*): the same batches at every run.
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
        }
        fn below(&mut self, n: usize) -> usize {
            (self.next() % n as u64) as usize
        }
        fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
            from[self.below(from.len())]
        }
    }

    const KINDS: &[&str] = &["text", "attr", "rmattr", "log", "timer", "cancel", "send", "eval", "", "TEXT", "attr "];
    const PIECES: &[&str] = &[
        "\t", "\\", "\\t", "\\n", "\\\\", "\\r", "\r", "\n", "\r\n", "a", "id", "0", "1", "-1", "4", "2147483648",
        "99999999999999999999", "on", "ON", "onclick", "href", "src", "srcdoc", "javascript:", "data:", "x:y", "data-on-click",
        "é", "\u{0}", "\u{FEFF}", " ", ".", "-", "_",
    ];

    /// A batch of effects, well formed or not.
    fn random_batch(rng: &mut Rng) -> String {
        let mut text = String::new();
        for _ in 0..rng.below(12) {
            text.push_str(rng.pick(KINDS));
            for _ in 0..rng.below(6) {
                if rng.below(3) == 0 {
                    text.push('\t');
                }
                text.push_str(rng.pick(PIECES));
            }
            text.push_str(rng.pick(&["\n", "\r\n", "", "\n\n"]));
        }
        text
    }

    #[test]
    fn random_batches_are_taken_whole_line_by_line_or_refused() {
        let mut rng = Rng(0x5EED_F00D_2026_1201);
        let (mut taken, mut refused) = (0, 0);
        for _ in 0..200_000 {
            let text = random_batch(&mut rng);
            let whole = parse_effects(&text);
            assert_eq!(whole, parse_effects(&text), "the same batch decoded twice differently: {text:?}");
            // A batch is its lines: taken when each line is, each line's effect in its place; refused when one is not.
            let mut lines = Vec::new();
            let mut each_ok = true;
            for line in text.split('\n') {
                match parse_effects(line) {
                    Ok(e) => {
                        assert!(e.len() <= 1, "one line, {} effects: {line:?}", e.len());
                        lines.extend(e);
                    }
                    Err(_) => each_ok = false,
                }
            }
            match &whole {
                Ok(effects) => {
                    taken += 1;
                    assert!(each_ok, "a batch was taken with a line that alone is refused: {text:?}");
                    assert_eq!(effects, &lines, "{text:?}");
                    for e in effects {
                        match e {
                            Effect::Attr { name, value, .. } => {
                                assert!(attribute_name(name).is_ok() && !name.to_ascii_lowercase().starts_with("on"), "{name:?}");
                                if let Some(v) = value {
                                    assert!(attribute_value(name, v).is_ok());
                                }
                            }
                            Effect::Timer { ms, .. } => assert!((0.0..=crate::scripts::MAX_TIMER_DELAY_MS).contains(ms), "{ms}"),
                            _ => {}
                        }
                    }
                }
                Err(_) => {
                    refused += 1;
                    assert!(!each_ok, "a batch was refused whose every line alone is taken: {text:?}");
                }
            }
        }
        // (Both sides reached: the generator is not all noise, nor all well formed.)
        assert!(taken > 10_000 && refused > 10_000, "taken {taken}, refused {refused}");
    }

    /// An effect as a library writes it: its fields escaped (`\\`, `\t`, `\n`), tab-separated, a line.
    fn encode(e: &Effect) -> String {
        let f = |s: &str| s.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n");
        match e {
            Effect::Text { id, text } => format!("text\t{}\t{}\n", f(id), f(text)),
            Effect::Attr { id, name, value: Some(v) } => format!("attr\t{}\t{}\t{}\n", f(id), f(name), f(v)),
            Effect::Attr { id, name, value: None } => format!("rmattr\t{}\t{}\n", f(id), f(name)),
            Effect::Log(t) => format!("log\t{}\n", f(t)),
            Effect::Timer { id, ms, repeat } => format!("timer\t{id}\t{}\t{}\n", *ms as i64, u8::from(*repeat)),
            Effect::Cancel(id) => format!("cancel\t{id}\n"),
            Effect::Send { channel, payload } => format!("send\t{}\t{}\n", f(channel), f(payload)),
        }
    }

    #[test]
    fn encoded_effects_decode_to_themselves() {
        let mut rng = Rng(0xF206_1E7A_0D17_2026);
        // (No `\r`: a field's last one at the end of its line is taken for a CRLF's and dropped; reported, not changed.)
        let texts: &[&str] = &["", "a", "\\", "\t", "\n", "\\t", "\\\\n", "é ü", "\u{0}", "Count: 1", "x\ty\nz", "😀"];
        let text = |rng: &mut Rng| (0..rng.below(4)).map(|_| rng.pick(texts)).collect::<String>();
        for _ in 0..50_000 {
            let mut effects = Vec::new();
            for _ in 0..rng.below(8) {
                effects.push(match rng.below(7) {
                    0 => Effect::Text { id: text(&mut rng), text: text(&mut rng) },
                    1 => Effect::Attr { id: text(&mut rng), name: rng.pick(&["class", "disabled", "data-on-click", "aria-label"]).into(), value: Some(text(&mut rng)) },
                    2 => Effect::Attr { id: text(&mut rng), name: "hidden".into(), value: None },
                    3 => Effect::Log(text(&mut rng)),
                    4 => Effect::Timer { id: rng.next() as i64, ms: rng.below(1 << 20) as f64, repeat: rng.below(2) == 1 },
                    5 => Effect::Cancel(rng.next() as i64),
                    _ => Effect::Send { channel: text(&mut rng), payload: text(&mut rng) },
                });
            }
            let batch: String = effects.iter().map(encode).collect();
            assert_eq!(parse_effects(&batch).as_ref(), Ok(&effects), "{batch:?}");
        }
    }

    #[test]
    fn the_largest_batches_decode_in_linear_time() {
        // 1 MiB of the costliest lines: many fields, escapes everywhere, the most effects.
        let escapes = format!("log\t{}\n", "\\\\".repeat(MAX_EFFECT_BYTES / 2 - 8));
        let fields = format!("text\t{}\n", "\t".repeat(MAX_EFFECT_BYTES - 8));
        let most = "cancel\t1\n".repeat(MAX_EFFECTS);
        let started = Instant::now();
        assert!(parse_effects(&escapes).is_ok());
        assert!(parse_effects(&fields).is_err());
        assert_eq!(parse_effects(&most).map(|e| e.len()), Ok(MAX_EFFECTS));
        assert!(started.elapsed() < Duration::from_secs(2), "{:?}", started.elapsed());
    }

    #[test]
    fn a_library_is_located_in_its_site_only() {
        let root = scratch("locate");
        let site = root.join("site");
        let lib_dir = site.join(".lily").join("froglet");
        std::fs::create_dir_all(&lib_dir).unwrap();
        // None built yet: said, not loaded.
        assert!(locate(&site, &logic()).unwrap_err().contains("no library"));
        // Built: found where the site's build put it, whatever the page's src said of its folder.
        let ext = library_path(Path::new(""), &logic()).extension().unwrap().to_owned();
        std::fs::write(lib_dir.join("logic").with_extension(&ext), b"not a library").unwrap();
        let found = locate(&site, &logic()).unwrap();
        assert!(found.starts_with(plain(&std::fs::canonicalize(&lib_dir).unwrap())), "{}", found.display());
        assert!(!found.to_string_lossy().starts_with(r"\\?\"), "{}", found.display());
        let far = Script { src: "../../../elsewhere/logic.flet".into(), prefix: "logic".into() };
        assert_eq!(locate(&site, &far).unwrap(), found);
        // A prefix that is no lower-case identifier, made by hand: never a path.
        let long = "a".repeat(65);
        for prefix in
            ["", "..", "../logic", "..\\logic", "Logic", "LOGIC", "lOgic", "logiC", "lo-gic", "lo.gic", "9logic", "c:logic", "logic ", "logic\0", &long]
        {
            let script = Script { src: format!("{prefix}.flet"), prefix: prefix.into() };
            let e = locate(&site, &script).unwrap_err();
            assert!(e.contains("no library's name"), "{prefix:?}: {e}");
        }
        // Lower-case identifiers up to 64 characters are names (none of these was built).
        for prefix in ["_logic", "logic_2", &"a".repeat(64)] {
            let script = Script { src: format!("{prefix}.flet"), prefix: prefix.into() };
            assert!(locate(&site, &script).unwrap_err().contains("no library at"), "{prefix:?}");
        }
        // A folder where the library should be is no library.
        let dir_script = Script { src: "folder.flet".into(), prefix: "folder".into() };
        std::fs::create_dir_all(lib_dir.join("folder").with_extension(&ext)).unwrap();
        assert!(locate(&site, &dir_script).unwrap_err().contains("no library at"));
        // A site that is not there.
        assert!(locate(&root.join("missing"), &logic()).is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_link_out_of_the_site_is_not_followed() {
        let root = scratch("links");
        let outside = root.join("outside");
        std::fs::create_dir_all(outside.join("froglet")).unwrap();
        let ext = library_path(Path::new(""), &logic()).extension().unwrap().to_owned();
        std::fs::write(outside.join("froglet").join("logic").with_extension(&ext), b"elsewhere").unwrap();
        let site = root.join("site");
        std::fs::create_dir_all(&site).unwrap();
        // `.lily` a link to a folder outside the site, whose froglet/logic.dll would be loaded.
        let link = site.join(".lily");
        if !folder_link(&link, &outside) {
            eprintln!("no folder link could be made: skipped");
            return;
        }
        assert!(library_path(&site, &logic()).is_file(), "the link leads to the outside library");
        let e = locate(&site, &logic()).unwrap_err();
        assert!(e.contains("outside the site"), "{e}");
        // `.lily/froglet` a link inside the site: still the site's own.
        std::fs::remove_dir(&link).unwrap();
        std::fs::create_dir_all(site.join("build").join("froglet")).unwrap();
        std::fs::write(site.join("build").join("froglet").join("logic").with_extension(&ext), b"inside").unwrap();
        std::fs::create_dir_all(&link).unwrap();
        let inner = link.join("froglet");
        if folder_link(&inner, &site.join("build").join("froglet")) {
            let e = locate(&site, &logic()).unwrap_err();
            assert!(e.contains("outside the site's .lily/froglet"), "{e}");
            std::fs::remove_dir(&inner).unwrap();
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_folder_that_mirrors_the_web_runs_no_logic() {
        let root = scratch("mirror");
        // (As unbound-electron's spool keeps a page of the web: <spool>/https/<host>, its files what the server sent.)
        let site = root.join("https").join("evil.test");
        let lib_dir = site.join(".lily").join("froglet");
        std::fs::create_dir_all(&lib_dir).unwrap();
        let ext = library_path(Path::new(""), &logic()).extension().unwrap().to_owned();
        std::fs::write(lib_dir.join("logic").with_extension(&ext), b"the server's").unwrap();
        assert!(locate(&site, &logic()).is_ok(), "a plain folder of the disk");
        // As the compiler's site module knows it (set_scheme_site), by the spelling the window was given.
        lilyframe_compiler::site::set_scheme_site(&site.to_string_lossy(), "https://evil.test");
        let e = locate(&site, &logic()).unwrap_err();
        assert!(e.contains("server"), "{e}");
        assert!(locate(Path::new(&format!("{}{}", site.display(), std::path::MAIN_SEPARATOR)), &logic()).is_err());
        // As electron.rs marks it too (mark_mirror): by any spelling (links resolved, 8.3 names, the extended
        // prefix), and a folder inside it.
        let other = root.join("https").join("other.test");
        std::fs::create_dir_all(other.join("sub").join(".lily").join("froglet")).unwrap();
        std::fs::write(other.join("sub").join(".lily").join("froglet").join("logic").with_extension(&ext), b"x").unwrap();
        assert!(locate(&other.join("sub"), &logic()).is_ok());
        mark_mirror(&other);
        assert!(is_marked_mirror(&other) && !is_marked_mirror(&site));
        let real = std::fs::canonicalize(other.join("sub")).unwrap();
        for spelling in [other.join("sub"), real.clone(), plain(&real)] {
            assert!(locate(&spelling, &logic()).unwrap_err().contains("server"), "{}", spelling.display());
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// electron.rs's INIT marks the folder of a page of the web as a mirror (`schemeSite`): its connect, on a link
    /// whose other end is a stand-in for unbound-electron's main process.
    #[test]
    fn an_electron_window_s_scheme_site_is_marked_a_mirror() {
        let src = include_str!("electron.rs");
        let at = src.find("set_scheme_site(root, base);").expect("electron.rs sets the scheme site");
        assert!(src[at..at + 300].contains("crate::froglet::mark_mirror("), "the scheme site is not marked a mirror");
        let at = src.find(r#"let network = json.get("network")"#).expect("electron.rs reads network");
        assert!(src[at..at + 300].contains("crate::froglet::mark_network_page()"), "a page of the web is not marked");
    }

    /// A page of the web (INIT's `network`) runs no native logic, whatever folder its site is.
    #[test]
    fn a_page_of_the_web_runs_no_logic() {
        let site = scratch("network");
        let lib_dir = site.join(".lily").join("froglet");
        std::fs::create_dir_all(&lib_dir).unwrap();
        std::fs::write(library_path(&site, &logic()), b"x").unwrap();
        assert!(locate(&site, &logic()).is_ok());
        mark_network_page();
        assert!(locate(&site, &logic()).unwrap_err().contains("web"));
        let _ = std::fs::remove_dir_all(&site);
    }

    /// Windows: a library's dependencies come from beside it and System32, never from PATH or the current folder.
    /// Two DLLs built with the C compiler on PATH (`gcc`, MinGW's): `dep_<n>.dll` and `logic.dll`, which imports it.
    #[cfg(windows)]
    #[test]
    fn a_library_s_dependencies_come_from_beside_it_only() {
        let gcc = std::env::var("FROG_CC").unwrap_or_else(|_| "gcc".into());
        if std::process::Command::new(&gcc).arg("--version").output().is_err() {
            eprintln!("no {gcc}: skipped");
            return;
        }
        let root = scratch("deps");
        let dep = format!("lfh_audit_dep_{}", std::process::id());
        std::fs::write(root.join("dep.c"), "__declspec(dllexport) int dep_value(void) { return 7; }\r\n").unwrap();
        std::fs::write(root.join("logic.c"), "__declspec(dllimport) int dep_value(void);\r\n__declspec(dllexport) int logic_other(void) { return dep_value(); }\r\n").unwrap();
        let cc = |args: &[&std::ffi::OsStr]| {
            let out = std::process::Command::new(&gcc).current_dir(&root).args(args).output().unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        };
        let dep_dll = format!("{dep}.dll");
        cc(&["-shared".as_ref(), "-o".as_ref(), dep_dll.as_ref(), "dep.c".as_ref()]);
        cc(&["-shared".as_ref(), "-o".as_ref(), "logic.dll".as_ref(), "logic.c".as_ref(), dep_dll.as_ref()]);
        // The dependency in a folder of PATH (as a planted one would be), not beside the library.
        let planted = root.join("planted");
        let site = root.join("site");
        let lib_dir = site.join(".lily").join("froglet");
        std::fs::create_dir_all(&planted).unwrap();
        std::fs::create_dir_all(&lib_dir).unwrap();
        std::fs::rename(root.join(&dep_dll), planted.join(&dep_dll)).unwrap();
        std::fs::copy(root.join("logic.dll"), lib_dir.join("logic.dll")).unwrap();
        let path = std::env::var_os("PATH").unwrap_or_default();
        let mut with_planted = std::ffi::OsString::from(planted.as_os_str());
        with_planted.push(";");
        with_planted.push(&path);
        // SAFETY: this test alone reads PATH for a load (its DLL names are its own).
        unsafe { std::env::set_var("PATH", &with_planted) };
        let from_path = loader::open(&lib_dir.join("logic.dll"));
        unsafe { std::env::set_var("PATH", &path) };
        assert!(from_path.is_err(), "the library's dependency was taken from PATH");
        // Beside it: loaded.
        std::fs::copy(planted.join(&dep_dll), lib_dir.join(&dep_dll)).unwrap();
        let beside = loader::open(&lib_dir.join("logic.dll"));
        assert!(beside.is_ok(), "{beside:?}");
        // (Loaded for the process: its folder stays.)
    }
}
