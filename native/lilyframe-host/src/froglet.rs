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
//! | `handleEvent(kind, action, target, detail: String): String` | as `handle`, with the event's detail (below); called in its place when the library exports it |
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
//! | `html <id> <markup>` | the element's children replaced by the markup's nodes (`innerHTML`), read by the host's HTML compiler |
//! | `insert <parent> <before> <markup>` | the markup's nodes put in `parent` before its child `before` (at its end when "") |
//! | `remove <id>` | the element taken out of the page |
//! | `move <id> <parent> <before>` | the element moved into `parent` before its child `before` (at its end when "") |
//! | `prevent` | the event being handled does not take its default action (the view's own: typing, scrolling, focus) |
//! | `focus <id>` | the element given the focus (once the page is laid out with the batch) |
//! | `reveal <id>` | the element scrolled into sight in the box that scrolls around it (once laid out) |
//! | `scroll <id> <x> <y>` | a box scrolled to a place (once laid out) |
//! | `title <text>` | the window's title |
//!
//! Elements are named by their `id` attribute. A batch that breaks the format, or goes past its bounds (`MAX_EFFECT_BYTES`,
//! `MAX_EFFECTS`, `MAX_TIMERS`, `MAX_MARKUP_NODES`, `MAX_MARKUP_DEPTH`), is refused whole: nothing of it is applied
//! (budgets fail closed). Markup is checked as attributes are, and more (`parse_markup`): no element of
//! `REFUSED_ELEMENTS` (scripts, frames, plug-ins, style sheets, SVG's animations), no `on…` or `srcdoc` attribute, no
//! script address in a URL attribute, nothing the HTML compiler would put outside the body; markup is never put in an
//! element of `REFUSED_PARENTS`.
//!
//! The events: `click`, `dblclick` (two clicks on one element within 500 ms), `pointerdown`, `pointerup`,
//! `pointermove`, `wheel`, `pointerleave` (detail `x\ty\tbutton\tmods`, the wheel's with `\tdx\tdy` after; mods the
//! letters `s`, `c`, `a`, `m` held), `keydown` and `keyup` (on what has the focus, else the body, as a browser's
//! `document.activeElement`; detail `key\tmods`; Enter or Space on a button, Enter on a link are then a `click` there), `text` (typed text, on what has the focus; `prevent` keeps the view
//! from typing it), `change` (a control's value) and `resize` (on the body, so the body's handler or the html
//! element's hears it; detail `width\theight` in CSS pixels, given once after `start` and at each resize). A release
//! off the page goes to the body, so that a drag the logic follows ends.
//!
//! # Trust
//!
//! The library is native code: it runs with the user's rights, outside any sandbox. It is loaded only when the host
//! grants `froglet-native` (`grants.rs`: FrogLight's `--grant froglet-native`, or an application's manifest the user
//! approved), never because it sits beside the content; without the grant the page's logic does not run at all (the
//! host says so). Untrusted Froglet is the C# side's to run on its VM (or WASM), never here (plan, part H).

pub mod dom;
/// A turn's subtrees built again matched to the ones they replaced, for the host to hear only what differs.
mod reconcile;
/// std.system's host: what a page granted `system` reads of the machine (Scalpel).
pub mod process;
pub mod process_files;
#[cfg(windows)]
pub mod process_windows;
/// std.project's host: frog's project window runs the frog that opened it (a fixed list of its commands).
pub mod project;
/// std.unbound's host: Scalpel starts an Electron app's code on unbound-electron (the one launcher it was given).
pub mod unbound;
pub mod unbound_runtime;

use crate::json::{self, Json};
use crate::record::{Node as SentNode, NodeKind, Record};
use crate::scripts::JsWorld;
use std::collections::{HashMap, VecDeque};
use std::ffi::{CStr, c_char, c_void};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// The `type` of the script element that names a page's Froglet logic.
pub const SCRIPT_TYPE: &str = "application/froglet";
/// Froglet's C ABI this host speaks (`<prefix>_abi_version`): 2, which adds a page script's exports (`dom`); a library of
/// ABI 1 (effects only) is taken too, its exports being the same.
pub const ABI_VERSION: i32 = 2;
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

/// A page's message to another page's world, as the frames carry it between worlds (`frame.post`, `frame.up`): the
/// bridge's structured clone text (lilyframe-jsbridge's 0865-workers.js, `frameMessage`: its native header, its head,
/// its empty body) of `{froglet: kind, channel, payload}`, the object the web build's runtime posts (froglet-page.js:
/// `send` from an iframe's page, `message` to it). A JS page around or inside reads it as that object.
pub fn frame_message(kind: &str, channel: &str, payload: &str) -> String {
    format!(
        "{{\"transfer\":[],\"tainted\":false,\"modules\":[]}}\n{{\"v\":{{\"t\":\"O\",\"i\":0,\"p\":[[\"froglet\",{}],[\"channel\",{}],[\"payload\",{}]]}},\"b\":[]}}\n",
        json::quote(kind),
        json::quote(channel),
        json::quote(payload)
    )
}

/// The address a page's native logic asks to be opened outside, in the user's own browser: `{"do":"open","url":"https://…"}`
/// on the channel `window`, `{"do":"star",…}` on `sites`. A native page has no other way: a press on its links goes to its
/// logic alone. Of the web alone (a mail, a file, another program's address: None).
fn opens_outside(channel: &str, payload: &str) -> Option<String> {
    let asks = match channel {
        "window" => "open",
        "sites" => "star",
        _ => return None,
    };
    let said = payload.starts_with('{').then(|| json::parse(payload))??;
    let url = said.get("url")?.str()?;
    let web = ["https://", "http://"].iter().any(|scheme| url.get(..scheme.len()).is_some_and(|s| s.eq_ignore_ascii_case(scheme)));
    (web && said.get("do")?.str()? == asks).then(|| url.to_owned())
}

/// The channel and payload of a message of `kind` that `frame_message` wrote (or a JS page posted as
/// `{froglet: kind, channel, payload}`, both texts), its sender's origin line taken off; None for any other message.
pub fn read_frame_message(kind: &str, text: &str) -> Option<(String, String)> {
    let mut lines = text.splitn(3, '\n');
    let _native = lines.next()?;
    let head = json::parse(lines.next()?)?;
    let value = head.get("v")?;
    if value.get("t").and_then(Json::str) != Some("O") {
        return None;
    }
    let (mut froglet, mut channel, mut payload) = (None, None, None);
    for pair in value.get("p")?.array() {
        let (Some(key), Some(field)) = (pair.array().first().and_then(Json::str), pair.array().get(1)) else { continue };
        match key {
            "froglet" => froglet = field.str(),
            "channel" => channel = field.str(),
            "payload" => payload = field.str(),
            _ => {}
        }
    }
    if froglet != Some(kind) {
        return None;
    }
    Some((channel?.to_string(), payload?.to_string()))
}

/// The worlds of the iframes' pages whose logic is Froglet, for a host the user granted native Froglet logic
/// (`View::froglet_worlds`; FrogLight's `froglet-native`): each page's library from its own site's `.lily/froglet`
/// (`locate`, as the window's page), its sends routed as its script names them (`data-route-<channel>="post"`: to the
/// page around it). What keeps one from running is said on the standard error, as for the window's page.
pub fn frame_worlds() -> crate::frames::FrogletWorlds {
    std::rc::Rc::new(|dom: &crate::scripts::Dom, site: &str| {
        let script = match script_of(&dom.document) {
            Ok(Some(script)) => script,
            Ok(None) => return None,
            Err(why) => {
                eprintln!("{why}");
                return None;
            }
        };
        let page = crate::froglet_fetch::page_channels(&dom.document);
        let (channels, notes) = crate::froglet_fetch::Channels::resolve(&page, None, None);
        for note in notes {
            eprintln!("{note}");
        }
        // (The frame's site is written in Windows' form, which names no folder elsewhere.)
        let site = lilyframe_compiler::site::os_path(site);
        let path = locate(Path::new(&*site), &script).map_err(|why| eprintln!("{why}")).ok()?;
        match FrogletWorld::open(&path, &script.prefix) {
            Ok(mut world) => {
                world.set_channels(channels);
                Some(Box::new(world) as Box<dyn JsWorld>)
            }
            Err(why) => {
                eprintln!("{why}");
                None
            }
        }
    })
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
            // (A component file, app.fletx, names its library as a .flet file does: `frog build` writes such pages.)
            let prefix = file.strip_suffix(".flet").or_else(|| file.strip_suffix(".fletx")).unwrap_or("");
            if !is_prefix(prefix) {
                return Err(format!(
                    "froglet: the page's logic must be a .flet or .fletx file whose name is a C identifier in lower case (logic.flet), not '{src}'"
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

/// Where a site's build put the library of `script`: `<site>/.lily/froglet/<prefix>.dll` (`.dylib`, `.so`); on macOS
/// and Linux `lib<prefix>.dylib` / `lib<prefix>.so` when only that one is there (`frog build --lib --shared` names a
/// library as those systems' C compilers do).
pub fn library_path(site: &Path, script: &Script) -> PathBuf {
    let ext = if cfg!(windows) {
        "dll"
    } else if cfg!(target_os = "macos") {
        "dylib"
    } else {
        "so"
    };
    let folder = site.join(LIBRARY_DIR);
    let plain = folder.join(format!("{}.{ext}", script.prefix));
    if cfg!(windows) || std::fs::symlink_metadata(&plain).is_ok() {
        return plain;
    }
    let prefixed = folder.join(format!("lib{}.{ext}", script.prefix));
    if std::fs::symlink_metadata(&prefixed).is_ok() { prefixed } else { plain }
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
    locate_file(site, script, library_path, "--lib")
}

/// Where a site's build put the logic of `script` as Froglet bytecode: `<site>/.lily/froglet/<prefix>.fletbc`
/// (`frog build --bytecode`), which a host runs on FletVm in development (`FrogletWorld::open_bytecode`).
pub fn bytecode_path(site: &Path, script: &Script) -> PathBuf {
    site.join(LIBRARY_DIR).join(format!("{}.fletbc", script.prefix))
}

/// The bytecode of `script` that a host may run for a page of the site `site`: `bytecode_path` as it is on this disk, or
/// why none, refused as `locate` refuses a library (FletVm runs it as the page's logic, with the library's powers).
pub fn locate_bytecode(site: &Path, script: &Script) -> Result<PathBuf, String> {
    locate_file(site, script, bytecode_path, "--bytecode")
}

/// Whether a page's logic as bytecode is a page script (std.dom, ABI 2): its bytecode names each std.dom native it calls
/// as a plain string, `"std.dom." + the member's flat name` (`std.dom.document`, `std.dom.$Element.textContent=`).
pub fn uses_std_dom(bytecode: &[u8]) -> bool {
    bytecode.windows(8).any(|w| w == b"std.dom.")
}

/// FletVm's std.dom runner beside its page runner `page_runner` (`--fletvm`): `fletvm_dom.<dll|so|dylib>` in the same
/// folder (`libfletvm_dom.<so|dylib>` when only that is there, as the C compilers of those systems name a library).
pub fn dom_runner_beside(page_runner: &Path) -> PathBuf {
    let platform = if cfg!(windows) {
        "dll"
    } else if cfg!(target_os = "macos") {
        "dylib"
    } else {
        "so"
    };
    let ext = page_runner.extension().and_then(|e| e.to_str()).unwrap_or(platform);
    let folder = page_runner.parent().unwrap_or(Path::new(""));
    let plain = folder.join(format!("{FLETVM_DOM_RUNNER}.{ext}"));
    let prefixed = folder.join(format!("lib{FLETVM_DOM_RUNNER}.{ext}"));
    if !plain.is_file() && prefixed.is_file() { prefixed } else { plain }
}

/// The FletVm runner that runs the bytecode at `bytecode`, with its exports' prefix: the page runner `page_runner`
/// (`FLETVM_RUNNER`, a page logic's contract, ABI 1), or for a page script's bytecode (`uses_std_dom`) the std.dom
/// runner beside it (`FLETVM_DOM_RUNNER`, ABI 2), or why neither runs it (the bytecode unreadable, the std.dom runner
/// not built).
pub fn fletvm_runner(page_runner: &Path, bytecode: &Path) -> Result<(PathBuf, &'static str), String> {
    let bytes = std::fs::read(bytecode).map_err(|e| format!("froglet: cannot read {}: {e}", bytecode.display()))?;
    if !uses_std_dom(&bytes) {
        return Ok((page_runner.to_path_buf(), FLETVM_RUNNER));
    }
    let dom = dom_runner_beside(page_runner);
    if !dom.is_file() {
        return Err(format!(
            "froglet: {} is a std.dom page's logic and FletVm's std.dom runner is not at {} (build it: frog build --lib \
             Tools/FletVm/PageDom.flet --name {FLETVM_DOM_RUNNER})",
            bytecode.display(),
            dom.display()
        ));
    }
    Ok((dom, FLETVM_DOM_RUNNER))
}

fn locate_file(site: &Path, script: &Script, file: fn(&Path, &Script) -> PathBuf, build: &str) -> Result<PathBuf, String> {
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
    let path = file(&real_site, script);
    let shown = file(site, script);
    let (what, output) = if build == "--lib" { ("library", format!(" -o {LIBRARY_DIR}")) } else { ("bytecode", String::new()) };
    let missing = || format!("froglet: no {what} at {} (build it: frog build {build} {}.flet{output})", shown.display(), script.prefix);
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

/// Of a view's page drawn in its window's process beside others (`electron::with_page`), its own link says it, whatever the
/// pages around it are; one without a link is refused.
fn is_network_page() -> bool {
    if crate::electron::current_page() != 0 {
        return crate::electron::known_network_page().unwrap_or(true);
    }
    #[cfg(not(test))]
    return NETWORK_PAGE.load(Ordering::Acquire);
    #[cfg(test)]
    return NETWORK_PAGE_OF_THREAD.with(|n| n.load(Ordering::Acquire));
}

/// A canonical path without Windows's `\\?\` prefix when it names a drive's path (`\\?\C:\a` is `C:\a`).
pub(crate) fn plain(path: &Path) -> PathBuf {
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
type HandleEventFn =
    unsafe extern "C" fn(*mut c_void, *const u8, usize, *const u8, usize, *const u8, usize, *const u8, usize, *mut FletString) -> i32;
type TimerFn = unsafe extern "C" fn(*mut c_void, i64, *mut FletString) -> i32;
type MessageFn = unsafe extern "C" fn(*mut c_void, *const u8, usize, *const u8, usize, *mut FletString) -> i32;
type LiveCellsFn = unsafe extern "C" fn() -> u64;
type CollectFn = unsafe extern "C" fn(*mut c_void, u64) -> u64;
/// A FletVm runner's `open(path)` (Froglet's Tools/FletVm/PageLogic.flet, PageDom.flet): "" when the bytecode runs, else
/// why not.
type OpenFn = unsafe extern "C" fn(*mut c_void, *const u8, usize, *mut FletString) -> i32;

/// The prefix of the library FletVm's page runner is built as (`frog build --lib Tools/FletVm/PageLogic.flet --name
/// fletvm_page`): the contract's exports, and `open`, which reads a page's bytecode in place of its native code.
pub const FLETVM_RUNNER: &str = "fletvm_page";

/// The prefix of FletVm's std.dom runner (`frog build --lib Tools/FletVm/PageDom.flet --name fletvm_dom`): a page
/// script's exports (ABI 2, std.dom), and `open`, which reads a page script's bytecode (`uses_std_dom`) in place of its
/// native code; its std.dom calls go to the page as a native page script's do.
pub const FLETVM_DOM_RUNNER: &str = "fletvm_dom";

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
    handle_event: Option<HandleEventFn>,
    timer: Option<TimerFn>,
    message: Option<MessageFn>,
    /// A page script's exports (std.dom, ABI 2): its page attached, a listener called, a message given; its start
    /// returns no effects.
    dom_attach: Option<dom::AttachFn>,
    dom_dispatch: Option<dom::DispatchFn>,
    dom_message: Option<dom::DomMessageFn>,
    /// `<prefix>_dom_forget`: a listener index the host no longer names let go (older libraries have none: their
    /// listeners stay until the runtime ends).
    dom_forget: Option<dom::ForgetFn>,
    start_void: Option<dom::StartVoidFn>,
    /// `<prefix>_debug_live_cells`: the Froglet cells alive in its runtime, in a library built with
    /// -DFROGLET_TRACK_ALLOCATIONS only (for the tests that bound a page script's memory).
    debug_live_cells: Option<LiveCellsFn>,
    /// `<prefix>_memory_collect`: the cycles its calls left, freed now (0: all of them).
    memory_collect: Option<CollectFn>,
    /// `<prefix>_open`: a FletVm runner's (`FLETVM_RUNNER`, `FLETVM_DOM_RUNNER`), a page's bytecode opened in its runtime.
    open_bytecode: Option<OpenFn>,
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

/// Copies of libraries that ran a page when another asked for them, each with the path it is a copy of.
static COPIES: Mutex<Vec<(PathBuf, String, &'static Library)>> = Mutex::new(Vec::new());
/// The folders of those copies, in the system's temporary one: this, the process's number and a count.
const COPY_FOLDER: &str = "lilyframe-logic-";

/// The library at `path`, or a copy of it where it runs a page already (Froglet's ABI has one runtime at a time in a library
/// as it is loaded): one made before that runs none, else a new one. `path` is one `locate` gave.
fn load_free(path: &Path, prefix: &str) -> Result<&'static Library, String> {
    let lib = load(path, prefix)?;
    if !lib.in_use.load(Ordering::Acquire) {
        return Ok(lib);
    }
    let mut copies = COPIES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, _, copy)) = copies.iter().find(|(p, x, copy)| p == path && x == prefix && !copy.in_use.load(Ordering::Acquire)) {
        return Ok(copy);
    }
    let file = copied(path).map_err(|e| format!("froglet: {} runs a page, and no copy of it could be made for another: {e}", path.display()))?;
    let copy = &*Box::leak(Box::new(open(&file, prefix)?));
    copies.push((path.to_path_buf(), prefix.to_string(), copy));
    Ok(copy)
}

/// A copy of the library `path`, with the libraries beside it (its own dependencies), in a new folder. Those of processes
/// that ended are taken away: Windows deletes no library a process has loaded.
fn copied(path: &Path) -> std::io::Result<PathBuf> {
    let (name, beside) = path.file_name().zip(path.parent()).ok_or(std::io::ErrorKind::InvalidInput)?;
    let temporary = std::env::temp_dir();
    let old = |e: &std::fs::DirEntry| e.metadata().and_then(|m| m.modified()).is_ok_and(|m| m.elapsed().is_ok_and(|t| t > Duration::from_secs(60)));
    for e in std::fs::read_dir(&temporary)?.flatten().filter(|e| e.file_name().to_string_lossy().starts_with(COPY_FOLDER) && old(e)) {
        let _ = std::fs::remove_dir_all(e.path());
    }
    let folder = (0..64)
        .map(|n| temporary.join(format!("{COPY_FOLDER}{}-{n}", std::process::id())))
        .find(|folder| std::fs::create_dir(folder).is_ok())
        .ok_or(std::io::ErrorKind::AlreadyExists)?;
    let kind = path.extension();
    for e in std::fs::read_dir(beside)?.flatten().filter(|e| e.path().extension() == kind) {
        std::fs::copy(e.path(), folder.join(e.file_name()))?;
    }
    Ok(folder.join(name))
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
        if version != ABI_VERSION && version != 1 {
            return Err(format!("froglet: {} speaks Froglet's C ABI {version}, this host {ABI_VERSION} (and 1)", path.display()));
        }
        let dom_attach = if version >= 2 { sym("dom_attach").map(|p| std::mem::transmute::<*mut c_void, dom::AttachFn>(p)) } else { None };
        let page = dom_attach.is_some();
        Ok(Library {
            path: path.to_path_buf(),
            create: std::mem::transmute::<*mut c_void, CreateFn>(need("runtime_create")?),
            destroy: std::mem::transmute::<*mut c_void, DestroyFn>(need("runtime_destroy")?),
            error_code: std::mem::transmute::<*mut c_void, ErrorFn>(need("error_code")?),
            error_message: std::mem::transmute::<*mut c_void, ErrorFn>(need("error_message")?),
            free: std::mem::transmute::<*mut c_void, FreeFn>(need("string_free")?),
            start: std::mem::transmute::<*mut c_void, StartFn>(need("start")?),
            handle: sym("handle").map(|p| std::mem::transmute::<*mut c_void, HandleFn>(p)),
            handle_event: sym("handleEvent").map(|p| std::mem::transmute::<*mut c_void, HandleEventFn>(p)),
            timer: sym("timer").map(|p| std::mem::transmute::<*mut c_void, TimerFn>(p)),
            message: sym("message").map(|p| std::mem::transmute::<*mut c_void, MessageFn>(p)),
            dom_attach,
            dom_dispatch: if page { Some(std::mem::transmute::<*mut c_void, dom::DispatchFn>(need("dom_dispatch")?)) } else { None },
            dom_message: if page { Some(std::mem::transmute::<*mut c_void, dom::DomMessageFn>(need("dom_message")?)) } else { None },
            dom_forget: if page { sym("dom_forget").map(|p| std::mem::transmute::<*mut c_void, dom::ForgetFn>(p)) } else { None },
            start_void: if page { Some(std::mem::transmute::<*mut c_void, dom::StartVoidFn>(need("start")?)) } else { None },
            debug_live_cells: sym("debug_live_cells").map(|p| std::mem::transmute::<*mut c_void, LiveCellsFn>(p)),
            memory_collect: sym("memory_collect").map(|p| std::mem::transmute::<*mut c_void, CollectFn>(p)),
            open_bytecode: if prefix == FLETVM_RUNNER || prefix == FLETVM_DOM_RUNNER { sym("open").map(|p| std::mem::transmute::<*mut c_void, OpenFn>(p)) } else { None },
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
    /// The element's children replaced by the markup's nodes (`html <id> <markup>`).
    Html { id: String, nodes: Vec<Frag> },
    /// The markup's nodes put in `parent`, before its child `before` ("" at its end) (`insert <parent> <before> <markup>`).
    Insert { parent: String, before: String, nodes: Vec<Frag> },
    /// The element taken out of the page (`remove <id>`).
    Remove(String),
    /// The element moved into `parent`, before its child `before` ("" at its end) (`move <id> <parent> <before>`).
    Move { id: String, parent: String, before: String },
    /// The event being handled does not take its default action (`prevent`: preventDefault).
    Prevent,
    /// The element given the focus once the page has it (`focus <id>`).
    Focus(String),
    /// The window's title (`title <text>`: document.title).
    Title(String),
    /// The element scrolled into sight in the box that scrolls around it, once the page has it (`reveal <id>`).
    Reveal(String),
    /// A box scrolled to a place, once the page has it (`scroll <id> <x> <y>`).
    Scroll { id: String, x: i64, y: i64 },
}

/// A node of an effect's markup, as the host's HTML compiler read it: an element (its tag, attributes, a script's or a
/// style's raw text, which the checks refuse, and its children) or a text.
#[derive(Clone, Debug, PartialEq)]
pub enum Frag {
    Element { tag: String, attrs: Vec<(String, String)>, children: Vec<Frag> },
    Text(String),
}

/// The most nodes the markup of one call's effects may make, all effects together.
pub const MAX_MARKUP_NODES: usize = 50_000;
/// The deepest the markup of one effect may nest (and a subtree `move` sends): its record, two levels of JSON a node,
/// stays under the host's JSON reader's 512 (`json::MAX_DEPTH`), past which the whole batch of records would be lost.
pub const MAX_MARKUP_DEPTH: usize = 200;

/// The elements an effect's markup may not hold: a script (the logic is the page's only code: no JS world runs here, a
/// later one would run it), a document with scripts of its own or a plug-in (frames, objects), what changes how the
/// page is read or fetched (base, meta's refresh, a link to a sheet or an import), a style sheet (the page's styles are
/// its own files: a sheet in markup could fetch, or hide what the user must see), and SVG's animations, which set an
/// attribute (`href` to `javascript:`) past the checks; and a title, which is the window's (the `title` effect).
const REFUSED_ELEMENTS: &[&str] = &[
    "script", "iframe", "frame", "frameset", "object", "embed", "applet", "portal", "fencedframe", "base", "meta", "link",
    "style", "set", "animate", "animatemotion", "animatetransform", "discard", "handler", "listener", "title",
];

/// The elements an effect may not put markup in: a script's or a style's text, a frame's or a plug-in's content.
const REFUSED_PARENTS: &[&str] = &["script", "style", "iframe", "frame", "object", "embed", "template", "noscript", "textarea", "title"];

/// Markup as the host's HTML compiler reads a body's content, its nodes checked: every element's tag (none of
/// `REFUSED_ELEMENTS`), every attribute's name and value (`attribute_name`, `attribute_value`: no `on…`, no `srcdoc`, no
/// script address), at most `MAX_MARKUP_DEPTH` deep, and `nodes` counting them against `MAX_MARKUP_NODES`. Refused when
/// the compiler would put any of it elsewhere than in the body (a `<title>`, a `<head>`): what is applied is what was
/// checked, nothing dropped quietly.
fn parse_markup(markup: &str, nodes: &mut usize) -> Result<Vec<Frag>, String> {
    use lilyframe_compiler::html::{DOCUMENT, Dom, ElementId};
    let dom = lilyframe_compiler::html::parse(&format!("<!DOCTYPE html><html><head></head><body>{markup}</body></html>"), false);
    let html = dom[DOCUMENT].children.iter().copied().filter(|&c| !dom[c].is_text() && dom[c].tag == "html").collect::<Vec<_>>();
    let [html] = html.as_slice() else { return Err("markup that leaves the body".into()) };
    let parts: Vec<ElementId> = dom[*html].children.clone();
    let head = parts.iter().copied().find(|&c| dom[c].tag == "head");
    let body = parts.iter().copied().find(|&c| dom[c].tag == "body");
    let (Some(head), Some(body)) = (head, body) else { return Err("markup that leaves the body".into()) };
    let blank = |c: ElementId| dom[c].is_text() && dom[c].text.as_deref().is_some_and(|t| t.trim().is_empty());
    if !dom[head].children.is_empty()
        || parts.iter().any(|&c| c != head && c != body && !blank(c))
        || dom[DOCUMENT].children.iter().any(|&c| c != *html && !blank(c))
    {
        return Err("markup that leaves the body (a head's element, or something after it)".into());
    }
    // (A `<body onload>` or `<html …>` in the markup gives its attributes to the document's own: never applied, but
    // refused rather than dropped.)
    if [*html, head, body].iter().any(|&e| !dom[e].attributes.is_empty()) {
        return Err("markup that sets the document's own element's attributes".into());
    }
    fn frag(dom: &Dom, e: ElementId, depth: usize, nodes: &mut usize) -> Result<Frag, String> {
        *nodes += 1;
        if *nodes > MAX_MARKUP_NODES {
            return Err(format!("more than {MAX_MARKUP_NODES} nodes of markup"));
        }
        if depth > MAX_MARKUP_DEPTH {
            return Err(format!("markup deeper than {MAX_MARKUP_DEPTH}"));
        }
        let el = &dom[e];
        if el.is_text() {
            return Ok(Frag::Text(el.text.clone().unwrap_or_default()));
        }
        let local = el.local_name().to_ascii_lowercase();
        if el.is_foreign() || REFUSED_ELEMENTS.contains(&local.as_str()) || el.tag.starts_with('#') {
            return Err(format!("markup may not hold a <{}> element", short(&el.tag)));
        }
        for (name, value) in &el.attributes {
            attribute_name(name)?;
            attribute_value(name, value)?;
        }
        // (A template's contents, which the parser keeps apart from its children, are checked as they are: a frog's
        // document has them under it, `in_template`.)
        let mut children = Vec::with_capacity(el.children.len());
        for c in el.held() {
            children.push(frag(dom, c, depth + 1, nodes)?);
        }
        Ok(Frag::Element { tag: el.tag.clone(), attrs: el.attributes.clone(), children })
    }
    dom[body].children.iter().map(|&c| frag(&dom, c, 1, nodes)).collect()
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
    let mut markup_nodes = 0usize;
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
            "html" => {
                count(3)?;
                let nodes = parse_markup(&field(2)?, &mut markup_nodes).map_err(at)?;
                Effect::Html { id: field(1)?, nodes }
            }
            "insert" => {
                count(4)?;
                let nodes = parse_markup(&field(3)?, &mut markup_nodes).map_err(at)?;
                Effect::Insert { parent: field(1)?, before: field(2)?, nodes }
            }
            "remove" => {
                count(2)?;
                Effect::Remove(field(1)?)
            }
            "move" => {
                count(4)?;
                Effect::Move { id: field(1)?, parent: field(2)?, before: field(3)? }
            }
            "prevent" => {
                count(1)?;
                Effect::Prevent
            }
            "focus" => {
                count(2)?;
                Effect::Focus(field(1)?)
            }
            "title" => {
                count(2)?;
                Effect::Title(field(1)?)
            }
            "reveal" => {
                count(2)?;
                Effect::Reveal(field(1)?)
            }
            "scroll" => {
                count(4)?;
                Effect::Scroll { id: field(1)?, x: int(2)?.clamp(0, 1 << 24), y: int(3)?.clamp(0, 1 << 24) }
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

/// A node of the page as the world keeps it: what the effects that change the page's structure need to know of it
/// (where it is, what it holds, its id and handlers), and what a node moved elsewhere is sent as (the host's `insert`
/// record of a node it has rewrites it to exactly what is sent).
#[derive(Clone, Debug, Default)]
struct Node {
    /// The element's tag; None for a text node.
    tag: Option<String>,
    attrs: Vec<(String, String)>,
    /// A text node's text, or a script's or a style's raw text.
    text: Option<String>,
    children: Vec<i32>,
    parent: Option<i32>,
    /// The id the host knows it by (`FrogletWorld::host_id`).
    alias: Alias,
}

/// The id the host knows a node by: its own, until a subtree the logic built again took the ids of the one it replaced
/// (`FrogletWorld::settle`), so that the host keeps its elements and hears only what differs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Alias {
    /// Its own id, never sent to the host.
    #[default]
    Fresh,
    /// Its own id, sent (in an `insert` record, or the page's own node).
    Own,
    /// Another id: the one of the node whose place it took.
    Took(i32),
    /// None: its id went to the node that took its place. Put in the page again, it is sent with a new one.
    Gave,
}

pub(crate) use crate::number_map::{IdMap, IdSet};

/// What a key does to what has the focus (`FrogletWorld::key_does`).
enum KeyDoes {
    Nothing,
    /// Clicks it; `alone`: and the view does nothing with the key.
    Click { alone: bool },
    /// Holds the button down: the page does not scroll.
    Hold,
}

/// What the logic asked of the page that needs the page laid out with its last changes: done at the next pump, once
/// the host has applied them.
#[derive(Clone, Debug, PartialEq)]
enum Later {
    /// What has the focus loses it (`element.blur()`).
    Blur,
    Focus(i32),
    Reveal(i32),
    Scroll(i32, i64, i64),
    ScrollAxis { element: i32, horizontal: bool, value: i64 },
    /// history.back() moved a step: popstate on the window, with that step's state.
    PopState(Option<String>),
}

/// Two clicks on the same element within this many milliseconds make a double click.
const DOUBLE_CLICK_MS: f64 = 500.0;

/// How long the logic is not called before the page rests, in milliseconds.
const REST_MS: f64 = 100.0;

/// A page's Froglet logic as the host's scripts see a JS world.
pub struct FrogletWorld {
    lib: &'static Library,
    rt: *mut c_void,
    /// The page's nodes (elements and texts) by the host's ids, as the effects left them. Boxed: the table holds a
    /// pointer by slot, not the node (a page of 57,000 nodes had a table of 131,072 slots of 112 bytes, half empty).
    nodes: IdMap<i32, Box<Node>>,
    /// The document's element (`<html>`); its body (`body()`) is where keys, text and resizes go when nothing has the focus.
    root: Option<i32>,
    /// The DOM's elements by their `id` attribute (the first one, as getElementById), each one's `id`, its handlers
    /// (`data-on-<type>` → action).
    by_html_id: HashMap<String, i32>,
    html_id: IdMap<i32, String>,
    handlers: IdMap<i32, Vec<(String, String)>>,
    /// The id of the next node made (above the DOM's).
    next_node: i32,
    /// The nodes known to the host by another node's id (`Alias::Took`): that id → the node.
    took: IdMap<i32, i32>,
    /// What the turn changed of the page's structure (`settle`).
    batch: reconcile::Batch,
    /// The DOM's changes not yet taken (`JsWorld::take_records`, or as JSON `__lily_mutations`).
    records: Vec<Record>,
    /// How many of `records` were counted, and their size as JSON would have them (`records_bytes`).
    records_counted: std::cell::Cell<(usize, usize)>,
    /// Time spent writing the subtrees of `insert` records, for `LF_TRACE_LIVE`.
    pub(crate) writing: std::time::Duration,
    timers: Vec<Timer>,
    /// What waits for the next pump (`focus`, `reveal`, `scroll`).
    later: Vec<Later>,
    /// The page's clock at the last pump, and when that was.
    clock: (f64, Instant),
    /// The logic's calls that `rest` knows of, and when the page will have rested since the last one.
    rests: (u64, Option<f64>),
    /// The element a press began on (its click goes to what it and the release's share).
    pressed: Option<i32>,
    /// The last click's element and time (a second one there soon after is a double click).
    last_click: Option<(i32, f64)>,
    /// The button Space is held on: its release there clicks it.
    held_by_space: Option<i32>,
    /// While what lost the focus hears of it (`blur`, `focusout`): nothing has it yet, as in a browser.
    focus_leaves: bool,
    /// Whether the event being handled was cancelled (`prevent`).
    prevented: bool,
    /// Whether the logic's `start` ran, and the viewport's size the host gave before it did (sent to it once it has).
    started: bool,
    viewport: Option<(f64, f64)>,
    /// The messages sent to the host (`send`), the last 256: for tests and the standard output.
    sent: Vec<(String, String)>,
    /// What the logic wrote on the console and sent, in order (`log: …`, `error: …`, `warn: …`, `send: channel payload`),
    /// the last 1,024 lines: for the differential tests against the web build.
    transcript: VecDeque<String>,
    /// A page script's state (std.dom), when the library is one.
    dom: Option<dom::DomState>,
    /// The transports of the page's channels (`set_channels`): a `fetch:` one's answers are given at each pump.
    channels: Option<crate::froglet_fetch::Channels>,
    stats: Stats,
    /// std.system, when the host granted the page `system` (`grant_system`): what it reads of the machine.
    system: Option<std::sync::Arc<std::sync::Mutex<process::SystemAccess>>>,
    /// std.system's verbs asked `later` (read on a thread of the host's, answered at a pump as a message).
    system_later: process::Later,
    /// std.project, when the host granted the page `project` (`grant_project`): the frog it may run.
    project: Option<project::ProjectAccess>,
    /// std.unbound, when the host granted the page `unbound` (`grant_unbound`): the launcher it may start.
    unbound: Option<unbound::UnboundAccess>,
}

impl FrogletWorld {
    /// Grants the page std.project (FrogLight's `--app --grant project --project-frog …`): its logic has the frog
    /// given run with a fixed list of its commands (`froglet/project.rs`). Never granted by default.
    pub fn grant_project(&mut self, access: project::ProjectAccess) {
        self.project = Some(access);
    }

    /// Whether std.project was granted.
    pub fn project_granted(&self) -> bool {
        self.project.is_some()
    }

    /// Grants the page std.unbound (FrogLight's `--app --grant unbound --unbound-launcher …`): its logic starts Electron
    /// apps' code on unbound-electron through the launcher given (`froglet/unbound.rs`). Never granted by default.
    pub fn grant_unbound(&mut self, access: unbound::UnboundAccess) {
        self.unbound = Some(access);
    }

    /// Whether std.unbound was granted.
    pub fn unbound_granted(&self) -> bool {
        self.unbound.is_some()
    }

    /// Whether the page asked std.project to close its window.
    pub fn project_close_requested(&self) -> bool {
        self.project.as_ref().is_some_and(|p| p.close_requested())
    }

    /// Grants the page std.system (FrogLight's `--grant system`): its logic reads the machine's processes and their
    /// memory, read-only (`froglet/process.rs`), and keeps its settings in LilyFrame's data folder, under the library's
    /// name and its site's key. Never granted by default.
    pub fn grant_system(&mut self, library: &str, site: &std::path::Path) {
        self.system = Some(std::sync::Arc::new(std::sync::Mutex::new(process::SystemAccess::for_site(library, site))));
        // Windows' counters cost a third of a second the first time a process asks for one: paid from now on a thread
        // of its own, not by the page's first read on the thread that draws.
        #[cfg(windows)]
        process_windows::warm();
    }

    /// Grants std.system with the access given (a test's settings folder and copy of /proc).
    pub fn grant_system_with(&mut self, access: process::SystemAccess) {
        self.system = Some(std::sync::Arc::new(std::sync::Mutex::new(access)));
    }

    /// Whether std.system was granted.
    pub fn system_granted(&self) -> bool {
        self.system.is_some()
    }

    /// The page's world on the library at `path` (prefix `prefix`): loaded, its runtime made (its top-level code run).
    pub fn open(path: &Path, prefix: &str) -> Result<FrogletWorld, String> {
        Self::on(load(path, prefix)?)
    }

    /// `open`, on a copy of the library where another page of this process runs it (a view's page beside its window's, of one
    /// site: a browser's menu over its page).
    pub fn open_beside(path: &Path, prefix: &str) -> Result<FrogletWorld, String> {
        Self::on(load_free(path, prefix)?)
    }

    fn on(lib: &'static Library) -> Result<FrogletWorld, String> {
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
        Ok(FrogletWorld::from_parts(lib, rt, create))
    }

    /// The page's world on its logic's bytecode `bytecode` (`frog build --bytecode`, `locate_bytecode`), run by FletVm:
    /// its page runner, the library at `runner` (`FLETVM_RUNNER`), or for a page script (std.dom, `uses_std_dom`) the
    /// std.dom runner beside it (`FLETVM_DOM_RUNNER`, `fletvm_runner`). For development: a new build of the logic is a
    /// new world that opens the new bytecode, with no native code compiled and no host started again (FrogLight's
    /// --watch).
    pub fn open_bytecode(runner: &Path, bytecode: &Path) -> Result<FrogletWorld, String> {
        let (runner, prefix) = fletvm_runner(runner, bytecode)?;
        let mut world = FrogletWorld::open(&runner, prefix)?;
        let open = world
            .lib
            .open_bytecode
            .ok_or_else(|| format!("froglet: {} is no FletVm runner (it has no {prefix}_open)", runner.display()))?;
        let path = bytecode.to_string_lossy().into_owned();
        let rt = world.rt;
        let started = Instant::now();
        // SAFETY: the runtime this world holds; a UTF-8 text with its length; where to write the result.
        let why = world.call_text(|out| unsafe { open(rt, path.as_ptr(), path.len(), out) })?;
        // (Opening is the logic's top-level code: counted as its creation, not as a call.)
        world.stats.create += started.elapsed();
        (world.stats.calls, world.stats.time) = (0, Duration::ZERO);
        if !why.is_empty() {
            return Err(format!("froglet: the page's bytecode did not run on FletVm: {why}"));
        }
        Ok(world)
    }

    /// A world on a library's runtime already made.
    fn from_parts(lib: &'static Library, rt: *mut c_void, create: Duration) -> FrogletWorld {
        FrogletWorld {
            lib,
            rt,
            nodes: IdMap::default(),
            root: None,
            by_html_id: HashMap::new(),
            html_id: IdMap::default(),
            handlers: IdMap::default(),
            next_node: 1 << 24,
            took: IdMap::default(),
            batch: reconcile::Batch::default(),
            records: Vec::new(),
            records_counted: std::cell::Cell::new((0, 0)),
            writing: std::time::Duration::ZERO,
            timers: Vec::new(),
            later: Vec::new(),
            clock: (0.0, Instant::now()),
            rests: (0, None),
            pressed: None,
            last_click: None,
            held_by_space: None,
            focus_leaves: false,
            prevented: false,
            started: false,
            viewport: None,
            sent: Vec::new(),
            transcript: VecDeque::new(),
            dom: lib.dom_attach.map(|_| dom::DomState::default()),
            channels: None,
            stats: Stats { load: lib.load_time, create, ..Stats::default() },
            system: None,
            system_later: process::Later::default(),
            project: None,
            unbound: None,
        }
    }

    pub fn stats(&self) -> Stats {
        self.stats
    }

    /// Where the logic's sends go, channel by channel (froglet_fetch.rs): the transports its page's script names
    /// (`page_channels`), resolved with the host's own (`Channels::resolve`). Without, all go to the host's default.
    pub fn set_channels(&mut self, channels: crate::froglet_fetch::Channels) {
        self.channels = Some(channels);
    }

    /// The messages the logic sent the host (`send`) when no app's main process took them, the last 256.
    pub fn sent(&self) -> &[(String, String)] {
        &self.sent
    }

    /// What the logic wrote on the console and sent, in order, the last 1,024 lines (`log: …`, `send: channel payload`).
    pub fn transcript(&self) -> Vec<String> {
        self.transcript.iter().cloned().collect()
    }

    /// The Froglet cells alive in the library's runtime now, when it was built with -DFROGLET_TRACK_ALLOCATIONS (its
    /// counter is the calling thread's: ask from the thread that runs the page).
    #[doc(hidden)]
    pub fn debug_timers(&self) -> String {
        let timers: Vec<String> = self.timers.iter().map(|t| format!("{} due {:?} every {:?}", t.id, t.due, t.every)).collect();
        format!("clock {:?}, later {}, timers {timers:?}", self.clock.0, self.later.len())
    }

    #[doc(hidden)]
    pub fn debug_live_cells(&self) -> Option<u64> {
        // SAFETY: the library's export of that name, which takes nothing and reads a counter.
        self.lib.debug_live_cells.map(|f| unsafe { f() })
    }

    /// Whether the library is a page script (std.dom) rather than a logic returning effects.
    pub fn is_page_script(&self) -> bool {
        self.dom.is_some()
    }

    /// Whether the logic runs from its bytecode on FletVm's page runner (`open_bytecode`), not as native code.
    pub fn on_fletvm(&self) -> bool {
        self.lib.open_bytecode.is_some()
    }

    fn note(&mut self, line: String) {
        if self.transcript.len() == 1024 {
            self.transcript.pop_front();
        }
        self.transcript.push_back(line);
    }

    /// The page's clock now, as the last pump gave it plus the time since.
    fn now(&self) -> f64 {
        self.clock.0 + self.clock.1.elapsed().as_secs_f64() * 1000.0
    }

    fn load_dom(&mut self, arg: &str) -> Result<(), String> {
        let load = json::parse(arg).ok_or("froglet: the page's DOM is not readable")?;
        let doc = load.get("document").ok_or("froglet: the load has no document")?;
        if let Some(v) = load.get("viewport")
            && let (Some(w), Some(h)) = (v.array().first().and_then(Json::num), v.array().get(1).and_then(Json::num))
        {
            self.viewport = Some((w, h));
        }
        self.page_opened(load.get("href").and_then(Json::str).unwrap_or(""));
        let mut highest = 0i32;
        let mut stack: Vec<(&Json, Option<i32>)> = vec![(doc, None)];
        while let Some((n, up)) = stack.pop() {
            let Some(id) = n.get("i").and_then(Json::int).map(|v| v as i32) else { continue };
            highest = highest.max(id);
            let tag = n.get("t").and_then(Json::str);
            if id >= 0 {
                let mut node = Node {
                    tag: tag.map(str::to_string),
                    text: n.get("x").or_else(|| n.get("r")).and_then(Json::str).map(str::to_string),
                    parent: up,
                    alias: Alias::Own,
                    ..Node::default()
                };
                if let Some(Json::Object(attrs)) = n.get("a") {
                    node.attrs = attrs.iter().filter_map(|(k, v)| Some((k.clone(), v.str()?.to_string()))).collect();
                }
                if let Some(p) = up
                    && let Some(parent) = self.nodes.get_mut(&p)
                {
                    parent.children.push(id);
                }
                if tag == Some("html") && self.root.is_none() {
                    self.root = Some(id);
                }
                self.media_made(id, tag);
                self.nodes.insert(id, Box::new(node));
                self.index_one(id);
            }
            if tag.is_none() {
                continue;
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
        // what it says when nothing was set on a desktop. Kept on the root's node too, so that the DOM host reads it.
        if let Some(root) = self.root {
            let device = lilyframe_compiler::device::get();
            for (name, value) in [("data-platform", device.platform), ("data-form-factor", device.form_factor)] {
                if let Some(node) = self.nodes.get_mut(&root) {
                    node.attrs.retain(|(k, _)| k != name);
                    node.attrs.push((name.to_string(), value.to_string()));
                }
                self.record(Record::Attr { i: root, n: name.to_string(), v: Some(value.to_string()) });
            }
        }
        Ok(())
    }

    /// A node's `id` and handlers noted (not its children's).
    fn index_one(&mut self, e: i32) {
        let Some(node) = self.nodes.get(&e) else { return };
        let mut handlers = Vec::new();
        let mut html_id = None;
        for (k, v) in &node.attrs {
            if k == "id" {
                html_id = Some(v.clone());
            } else if let Some(kind) = k.strip_prefix("data-on-") {
                handlers.push((kind.to_string(), v.clone()));
            }
        }
        if let Some(v) = html_id {
            self.note_id(e, &v);
            // (A template's contents are inert: a page's `byId` finds the copy it made of them, never the original.)
            if !self.in_template(e) {
                self.by_html_id.entry(v.clone()).or_insert(e);
            }
            self.html_id.insert(e, v);
        }
        if !handlers.is_empty() {
            self.handlers.insert(e, handlers);
        }
    }

    /// The nodes at and under `e`, `e` first (in the tree's order).
    fn subtree(&self, e: i32) -> Vec<i32> {
        let mut out = Vec::new();
        let mut stack = vec![e];
        while let Some(n) = stack.pop() {
            out.push(n);
            if let Some(node) = self.nodes.get(&n) {
                stack.extend(node.children.iter().rev().copied());
            }
        }
        out
    }

    /// How many levels the subtree at `e` has (1 for a leaf).
    fn depth(&self, e: i32) -> usize {
        let mut deepest = 0;
        let mut stack = vec![(e, 1usize)];
        while let Some((n, d)) = stack.pop() {
            deepest = deepest.max(d);
            if let Some(node) = self.nodes.get(&n) {
                stack.extend(node.children.iter().map(|&c| (c, d + 1)));
            }
        }
        deepest
    }

    /// The nodes at and under `e` forgotten: they left the page (`remove`, children replaced).
    fn forget(&mut self, e: i32) {
        for n in self.subtree(e) {
            self.nodes.remove(&n);
            self.handlers.remove(&n);
            if let Some(v) = self.html_id.remove(&n)
                && self.by_html_id.get(&v) == Some(&n)
            {
                self.by_html_id.remove(&v);
                // (Another element of that id, as getElementById finds it: the first in the tree's order.)
                if let Some(root) = self.root
                    && let Some(other) =
                        self.subtree(root).into_iter().find(|o| self.html_id.get(o) == Some(&v) && !self.in_template(*o))
                {
                    self.by_html_id.insert(v, other);
                }
            }
        }
    }

    /// `e` taken out of its parent's children (in the world's tree only).
    fn detach(&mut self, e: i32) {
        let parent = self.nodes.get_mut(&e).and_then(|n| n.parent.take());
        if let Some(p) = parent
            && let Some(node) = self.nodes.get_mut(&p)
        {
            node.children.retain(|&c| c != e);
        }
    }

    /// `e` put in `parent`, before its child `before` (at its end without one), in the world's tree.
    fn attach(&mut self, e: i32, parent: i32, before: Option<i32>) {
        if let Some(node) = self.nodes.get_mut(&e) {
            node.parent = Some(parent);
        }
        if let Some(p) = self.nodes.get_mut(&parent) {
            let at = before.and_then(|b| p.children.iter().position(|&c| c == b)).unwrap_or(p.children.len());
            p.children.insert(at, e);
        }
    }

    /// A node as the host's `insert` record has it (its subtree, as the world has it), each node by the id the host is
    /// to know it by from now on: its own, the one it took, or a new one when it gave its own away.
    fn sent_node(&mut self, e: i32) -> SentNode {
        let id = self.sent_id(e);
        let Some(node) = self.nodes.get(&e) else { return SentNode { id, kind: NodeKind::Text(String::new()) } };
        let Some(tag) = &node.tag else {
            return SentNode { id, kind: NodeKind::Text(node.text.clone().unwrap_or_default()) };
        };
        let raw = (tag == "script" || tag == "style").then(|| node.text.clone().unwrap_or_default());
        let (tag, attrs) = (tag.clone(), node.attrs.clone());
        let children = if raw.is_some() { Vec::new() } else { node.children.clone().into_iter().map(|c| self.sent_node(c)).collect() };
        SentNode { id, kind: NodeKind::Element { tag, attrs, raw, children, tree: 0, shadow: None } }
    }

    /// The id the host is to know `e` by as it is sent: noted as sent, and a new one when it gave its own away.
    fn sent_id(&mut self, e: i32) -> i32 {
        let Some(node) = self.nodes.get_mut(&e) else { return e };
        match node.alias {
            Alias::Fresh | Alias::Own => {
                node.alias = Alias::Own;
                e
            }
            Alias::Took(h) => h,
            Alias::Gave => {
                let h = self.next_node;
                self.next_node = self.next_node.saturating_add(1);
                node.alias = Alias::Took(h);
                self.took.insert(h, e);
                h
            }
        }
    }

    /// The id the host knows `e` by (its own for a node it was never sent).
    pub(crate) fn host_id(&self, e: i32) -> i32 {
        match self.nodes.get(&e).map(|n| n.alias) {
            Some(Alias::Took(h)) => h,
            _ => e,
        }
    }

    /// The node the host's id `h` names, if any.
    pub(crate) fn world_id(&self, h: i32) -> Option<i32> {
        if let Some(&e) = self.took.get(&h) {
            return Some(e);
        }
        self.nodes.get(&h).filter(|n| matches!(n.alias, Alias::Fresh | Alias::Own)).map(|_| h)
    }

    /// The markup's node made in the world (fresh ids), put in `parent`, and as the host's `insert` record has it.
    fn make(&mut self, f: &Frag, parent: i32, before: Option<i32>) -> SentNode {
        let id = self.next_node;
        self.next_node = self.next_node.saturating_add(1);
        match f {
            Frag::Text(text) => {
                self.nodes.insert(id, Box::new(Node { text: Some(text.clone()), alias: Alias::Own, ..Node::default() }));
                self.attach(id, parent, before);
                SentNode { id, kind: NodeKind::Text(text.clone()) }
            }
            Frag::Element { tag, attrs, children } => {
                self.nodes.insert(id, Box::new(Node { tag: Some(tag.clone()), attrs: attrs.clone(), alias: Alias::Own, ..Node::default() }));
                self.attach(id, parent, before);
                self.index_one(id);
                let children = children.iter().map(|c| self.make(c, id, None)).collect();
                SentNode { id, kind: NodeKind::Element { tag: tag.clone(), attrs: attrs.clone(), raw: None, children, tree: 0, shadow: None } }
            }
        }
    }

    /// The markup's nodes put in `parent` before `before` (at its end without one): made, and recorded for the host.
    fn insert_nodes(&mut self, parent: i32, before: Option<i32>, nodes: &[Frag]) {
        for f in nodes {
            let at = std::time::Instant::now();
            let n = self.make(f, parent, before);
            self.writing += at.elapsed();
            self.record(Record::Insert { p: parent, b: before, n });
        }
    }

    /// The element of the id the logic named, or a warning (the effect skipped, as a script's getElementById(...) null).
    fn element(&mut self, id: &str) -> Option<i32> {
        let e = self.by_html_id.get(id).copied();
        if e.is_none() {
            self.console("warn", &format!("froglet: no element with the id '{}'", short(id)));
        }
        e
    }

    fn tag(&self, e: i32) -> &str {
        self.nodes.get(&e).and_then(|n| n.tag.as_deref()).unwrap_or("")
    }

    /// Whether `e` is inside a `<template>`: its contents are inert (a browser keeps them in the template's `content`
    /// fragment, out of the document), so `document.getElementById` and this world's `byId` never find them — the copy
    /// the page made of the content is the one it means, and the only one drawn.
    fn in_template(&self, e: i32) -> bool {
        let mut up = self.nodes.get(&e).and_then(|n| n.parent);
        while let Some(p) = up {
            if self.tag(p) == "template" {
                return true;
            }
            up = self.nodes.get(&p).and_then(|n| n.parent);
        }
        false
    }

    /// Whether markup may be put in `e`: an element of the page, none of `REFUSED_PARENTS`.
    fn takes_markup(&mut self, e: i32, what: &str) -> bool {
        let tag = self.tag(e).to_ascii_lowercase();
        if tag.is_empty() || REFUSED_PARENTS.contains(&tag.as_str()) || REFUSED_ELEMENTS.contains(&tag.as_str()) {
            self.console("warn", &format!("froglet: {what}: nothing is put in a <{}>", short(&tag)));
            return false;
        }
        true
    }

    /// The child `before` names in `parent` ("" for none: at its end); Err when it names none of its children.
    fn before(&mut self, parent: i32, before: &str, what: &str) -> Result<Option<i32>, ()> {
        if before.is_empty() {
            return Ok(None);
        }
        let Some(b) = self.element(before) else { return Err(()) };
        if self.nodes.get(&b).and_then(|n| n.parent) != Some(parent) {
            self.console("warn", &format!("froglet: {what}: '{}' is not a child of its parent", short(before)));
            return Err(());
        }
        Ok(Some(b))
    }

    /// Whether `e` is one of the document's own parts (its element, head or body), which stay where they are.
    fn is_frame(&self, e: i32) -> bool {
        Some(e) == self.root || self.nodes.get(&e).and_then(|n| n.parent).is_none() || matches!(self.tag(e), "head" | "body")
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
            at = self.nodes.get(&e).and_then(|n| n.parent);
        }
        None
    }

    fn ancestors(&self, e: i32) -> Vec<i32> {
        let mut out = vec![e];
        let mut at = e;
        while let Some(p) = self.nodes.get(&at).and_then(|n| n.parent) {
            if out.len() > 4096 {
                break;
            }
            out.push(p);
            at = p;
        }
        out
    }

    /// An event of `kind` on `target`: the logic's `handleEvent` (with `detail`), or its `handle`, called when an element
    /// on the way up names a handler; whether there was one.
    fn dispatch(&mut self, target: i32, kind: &str, detail: &str) -> Result<bool, String> {
        let Some((element, action)) = self.handler_for(target, kind) else {
            self.stats.skipped += 1;
            return Ok(false);
        };
        let id = self.html_id.get(&element).cloned().unwrap_or_default();
        let rt = self.rt;
        if let Some(handle) = self.lib.handle_event {
            self.invoke(|out| unsafe {
                // SAFETY: the runtime this world holds; UTF-8 texts with their lengths; where to write the result.
                handle(rt, kind.as_ptr(), kind.len(), action.as_ptr(), action.len(), id.as_ptr(), id.len(), detail.as_ptr(), detail.len(), out)
            })?;
            return Ok(true);
        }
        let Some(handle) = self.lib.handle else { return Ok(false) };
        self.invoke(|out| unsafe {
            // SAFETY: the runtime this world holds; UTF-8 texts with their lengths; where to write the result.
            handle(rt, kind.as_ptr(), kind.len(), action.as_ptr(), action.len(), id.as_ptr(), id.len(), out)
        })?;
        Ok(true)
    }

    /// What a key the logic left does to `t`, which has the focus, as a browser: Enter clicks a button as it goes down (again
    /// as it repeats) and a link (once), Space a button as it comes up where it went down; Command makes it another key.
    fn key_does(&mut self, t: i32, kind: &str, key: &str, repeat: bool, command: bool) -> KeyDoes {
        let held = if kind == "keyup" { self.held_by_space.take() } else { None };
        let Some(node) = self.nodes.get(&t) else { return KeyDoes::Nothing };
        let attr = |name: &str| node.attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str());
        let (button, link) = match node.tag.as_deref() {
            Some("button") => (true, false),
            Some("input") => (["button", "submit", "reset", "image"].iter().any(|b| attr("type").is_some_and(|t| t.eq_ignore_ascii_case(b))), false),
            Some("a" | "area") => (false, attr("href").is_some()),
            _ => (false, false),
        };
        if !(button || link) || command || self.is_disabled(t) {
            return KeyDoes::Nothing;
        }
        match (kind, key) {
            ("keydown", "Enter") if button => KeyDoes::Click { alone: true },
            ("keydown", "Enter") if !repeat => KeyDoes::Click { alone: false },
            ("keydown", " ") if button => {
                self.held_by_space = Some(t);
                KeyDoes::Hold
            }
            ("keyup", " ") if button && held == Some(t) => KeyDoes::Click { alone: true },
            _ => KeyDoes::Nothing,
        }
    }

    /// Whether `e` is a disabled form control, or in one: by its own attribute, or a fieldset's around it (not in its legend).
    /// Nothing clicks it.
    fn is_disabled(&self, e: i32) -> bool {
        let tag = |e: i32| self.nodes.get(&e).and_then(|n| n.tag.as_deref()).unwrap_or("");
        let off = |e: i32| self.nodes.get(&e).is_some_and(|n| n.attrs.iter().any(|(k, _)| k == "disabled"));
        let path = self.ancestors(e);
        let Some(at) = path.iter().position(|&e| matches!(tag(e), "button" | "input" | "select" | "textarea")) else { return false };
        off(path[at])
            || (at + 1..path.len()).any(|i| {
                let first_legend = || self.nodes[&path[i]].children.iter().copied().find(|&c| tag(c) == "legend");
                tag(path[i]) == "fieldset" && off(path[i]) && first_legend() != Some(path[i - 1])
            })
    }

    /// The node that has the window's focus.
    fn active(&self) -> Option<i32> {
        if self.focus_leaves {
            return None;
        }
        crate::scripts::host_op("active", "").and_then(|a| a.trim().parse::<i32>().ok()).and_then(|h| self.world_id(h))
    }

    /// What has the focus in the page, or its body when nothing has (a browser's `document.activeElement`), so that a
    /// key reaches a `data-on-keydown` on the body.
    fn focused(&self) -> Option<i32> {
        self.active()
            .filter(|e| self.nodes.get(e).is_some_and(|n| n.tag.as_deref().is_some_and(|t| t != "html" && !t.starts_with('#'))))
            .or_else(|| self.body())
    }

    /// The page's body (the html element's body child), else its html element.
    fn body(&self) -> Option<i32> {
        let root = self.root?;
        let children = &self.nodes.get(&root)?.children;
        children.iter().copied().find(|c| self.nodes.get(c).is_some_and(|n| n.tag.as_deref() == Some("body"))).or(Some(root))
    }

    fn event(&mut self, arg: &str) -> Result<String, String> {
        let Some(m) = json::parse(arg) else { return Ok(String::new()) };
        self.prevented = false;
        let kind = m.get("type").and_then(Json::str).unwrap_or("");
        let target = m.get("target").and_then(Json::int).map(|t| t as i32).map(|t| self.world_id(t).unwrap_or(t));
        let init = m.get("init");
        let num = |k: &str| init.and_then(|i| i.get(k)).and_then(Json::num).unwrap_or(0.0);
        let flag = |k: &str| init.and_then(|i| i.get(k)).is_some_and(|v| matches!(v, Json::Bool(true)));
        let mods: String = [("shiftKey", 's'), ("ctrlKey", 'c'), ("altKey", 'a'), ("metaKey", 'm')].iter().filter(|(k, _)| flag(k)).map(|(_, c)| *c).collect();
        match m.get("class").and_then(Json::str) {
            // The host's pointer input: a press, then a release; a click on what both share (button 0), as a browser's.
            Some("pointer") => {
                let button = num("button") as i64;
                let at = format!("{}\t{}\t{button}\t{mods}", num("x").round() as i64, num("y").round() as i64);
                match kind {
                    "down" => {
                        self.pressed = target;
                        if let Some(t) = target {
                            self.dispatch(t, "pointerdown", &at)?;
                        }
                    }
                    "up" => {
                        let pressed = self.pressed.take();
                        // (Released off the page: its element has it, so that a drag the logic follows ends.)
                        if let Some(t) = target.or_else(|| self.body()) {
                            self.dispatch(t, "pointerup", &at)?;
                        }
                        if let Some(t) = target
                            && button == 0
                            && let Some(p) = pressed
                        {
                            let from = self.ancestors(p);
                            if let Some(&shared) = self.ancestors(t).iter().find(|e| from.contains(e)).filter(|&&e| !self.is_disabled(e)) {
                                self.dispatch(shared, "click", &at)?;
                                let now = self.now();
                                match self.last_click {
                                    Some((e, when)) if e == shared && now - when <= DOUBLE_CLICK_MS => {
                                        self.last_click = None;
                                        self.dispatch(shared, "dblclick", &at)?;
                                    }
                                    _ => self.last_click = Some((shared, now)),
                                }
                            }
                        }
                    }
                    // (Only to an element that asks for it, the page's element while the logic follows a drag: no call
                    // for each move otherwise.)
                    "move" => {
                        if let Some(t) = target.or_else(|| self.body()) {
                            self.dispatch(t, "pointermove", &at)?;
                        }
                    }
                    "wheel" | "pinch" => {
                        if let Some(t) = target {
                            let detail = format!("{at}\t{}\t{}", num("deltaX").round() as i64, num("deltaY").round() as i64);
                            self.dispatch(t, "wheel", &detail)?;
                        }
                    }
                    "leave" => {
                        if let Some(r) = self.body() {
                            self.dispatch(r, "pointerleave", &at)?;
                        }
                    }
                    _ => {}
                }
                return Ok(if self.prevented { "prevented".into() } else { String::new() });
            }
            // A key, on what has the focus (the page's element when nothing has).
            Some("keyboard") => {
                if let Some(t) = self.focused() {
                    let key = init.and_then(|i| i.get("key")).and_then(Json::str).unwrap_or("");
                    self.dispatch(t, kind, &format!("{key}\t{mods}"))?;
                    if !self.prevented {
                        match self.key_does(t, kind, key, flag("repeat"), flag("metaKey")) {
                            KeyDoes::Click { alone } => {
                                self.dispatch(t, "click", &format!("0\t0\t0\t{mods}"))?;
                                self.prevented |= alone;
                            }
                            KeyDoes::Hold => self.prevented = true,
                            KeyDoes::Nothing => {}
                        }
                    }
                }
                return Ok(if self.prevented { "prevented".into() } else { String::new() });
            }
            // Text typed, for what has the focus: "handled" when the logic took it (the view types nothing).
            Some("text") => {
                if let Some(t) = self.focused() {
                    let data = init.and_then(|i| i.get("data")).and_then(Json::str).unwrap_or("");
                    self.dispatch(t, "text", data)?;
                }
                return Ok(if self.prevented { "handled".into() } else { String::new() });
            }
            // The focus moved (`Scripts::tell_focus`): these events have none for it.
            Some("focus") => {
                self.held_by_space = None;
                return Ok(String::new());
            }
            _ => {}
        }
        if let Some(t) = target
            && !kind.is_empty()
        {
            let value = init.and_then(|i| i.get("value")).and_then(Json::str).unwrap_or("");
            self.dispatch(t, kind, value)?;
        }
        Ok(if self.prevented { "prevented".into() } else { String::new() })
    }

    /// The viewport's size, for the logic's `resize` handler (on the page's element); kept until `start` ran.
    fn resized(&mut self, arg: &str) -> Result<(), String> {
        let Some(v) = json::parse(arg) else { return Ok(()) };
        let size = v.array();
        let (Some(w), Some(h)) = (size.first().and_then(Json::num), size.get(1).and_then(Json::num)) else { return Ok(()) };
        if self.viewport == Some((w, h)) && self.started {
            return Ok(());
        }
        self.viewport = Some((w, h));
        // (A page script hears it on the window, as a browser's resize.)
        if self.dom.is_some() {
            if self.started {
                self.fire(None, dom::Ev { kind: "resize".into(), ..dom::Ev::default() }, false);
            }
            return Ok(());
        }
        if self.started
            && let Some(r) = self.body()
        {
            self.dispatch(r, "resize", &format!("{}\t{}", w.round() as i64, h.round() as i64))?;
        }
        Ok(())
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
        // The ids new nodes take end before i32::MAX, as the page DOM's (dom.rs, new_node): past it the call is refused
        // whole. Before, the id saturated: every new node took i32::MAX, each replacing the one before, and a child
        // made its own parent, so that a walk up the tree never ended.
        fn made(nodes: &[Frag]) -> i64 {
            nodes.iter().map(|f| 1 + if let Frag::Element { children, .. } = f { made(children) } else { 0 }).sum()
        }
        let new_nodes: i64 = effects
            .iter()
            .map(|e| match e {
                Effect::Text { .. } => 1,
                Effect::Html { nodes, .. } | Effect::Insert { nodes, .. } => made(nodes),
                _ => 0,
            })
            .sum();
        if self.next_node as i64 + new_nodes > i32::MAX as i64 {
            return Err("froglet: the logic's effects were refused, none applied: the page made all the nodes it may".into());
        }
        for e in effects {
            match e {
                Effect::Text { id, text } => {
                    let Some(element) = self.element(&id) else { continue };
                    let node = self.next_node;
                    self.next_node = self.next_node.saturating_add(1);
                    for c in self.nodes.get_mut(&element).map(|n| std::mem::take(&mut n.children)).unwrap_or_default() {
                        self.forget(c);
                    }
                    self.nodes.insert(node, Box::new(Node { text: Some(text.clone()), alias: Alias::Own, ..Node::default() }));
                    self.attach(node, element, None);
                    self.record(Record::Text { i: element, x: text.clone(), t: Some(node) });
                }
                Effect::Attr { id, name, value } => {
                    let Some(element) = self.element(&id) else { continue };
                    self.record(Record::Attr { i: element, n: name.clone(), v: value.clone() });
                    if let Some(node) = self.nodes.get_mut(&element) {
                        match (&value, node.attrs.iter().position(|(k, _)| *k == name)) {
                            (Some(v), Some(i)) => node.attrs[i].1 = v.clone(),
                            (Some(v), None) => node.attrs.push((name.clone(), v.clone())),
                            (None, Some(i)) => {
                                node.attrs.remove(i);
                            }
                            (None, None) => {}
                        }
                    }
                    if name == "id" {
                        if self.by_html_id.get(&id) == Some(&element) {
                            self.by_html_id.remove(&id);
                        }
                        self.html_id.remove(&element);
                        if let Some(new) = value.clone() {
                            self.note_id(element, &new);
                            if !self.in_template(element) {
                                self.by_html_id.entry(new.clone()).or_insert(element);
                            }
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
                Effect::Html { id, nodes } => {
                    let Some(element) = self.element(&id) else { continue };
                    if !self.takes_markup(element, "html") {
                        continue;
                    }
                    for c in self.nodes.get_mut(&element).map(|n| std::mem::take(&mut n.children)).unwrap_or_default() {
                        self.forget(c);
                    }
                    // (A text record without a text node: the children taken out.)
                    self.record(Record::Text { i: element, x: String::new(), t: None });
                    self.insert_nodes(element, None, &nodes);
                }
                Effect::Insert { parent, before, nodes } => {
                    let Some(p) = self.element(&parent) else { continue };
                    if !self.takes_markup(p, "insert") {
                        continue;
                    }
                    let Ok(b) = self.before(p, &before, "insert") else { continue };
                    self.insert_nodes(p, b, &nodes);
                }
                Effect::Remove(id) => {
                    let Some(e) = self.element(&id) else { continue };
                    if self.is_frame(e) {
                        self.console("warn", &format!("froglet: remove: '{}' is one of the document's own parts", short(&id)));
                        continue;
                    }
                    let p = self.nodes.get(&e).and_then(|n| n.parent).unwrap_or(-1);
                    self.record(Record::Remove { p, i: e });
                    self.detach(e);
                    self.forget(e);
                }
                Effect::Move { id, parent, before } => {
                    let (Some(e), Some(p)) = (self.element(&id), self.element(&parent)) else { continue };
                    if self.is_frame(e) || REFUSED_ELEMENTS.contains(&self.tag(e).to_ascii_lowercase().as_str()) {
                        self.console("warn", &format!("froglet: move: '{}' stays where it is", short(&id)));
                        continue;
                    }
                    if !self.takes_markup(p, "move") {
                        continue;
                    }
                    if self.ancestors(p).contains(&e) {
                        self.console("warn", &format!("froglet: move: '{}' would go into itself", short(&id)));
                        continue;
                    }
                    // (The record sends the whole subtree: no deeper than markup may be.)
                    if self.depth(e) > MAX_MARKUP_DEPTH {
                        self.console("warn", &format!("froglet: move: '{}' is deeper than {MAX_MARKUP_DEPTH}", short(&id)));
                        continue;
                    }
                    let Ok(b) = self.before(p, &before, "move") else { continue };
                    if b == Some(e) {
                        continue;
                    }
                    self.detach(e);
                    self.attach(e, p, b);
                    let n = self.sent_node(e);
                    self.record(Record::Insert { p, b, n });
                }
                Effect::Prevent => self.prevented = true,
                Effect::Focus(id) => {
                    if let Some(e) = self.element(&id) {
                        self.later.push(Later::Focus(e));
                    }
                }
                Effect::Reveal(id) => {
                    if let Some(e) = self.element(&id) {
                        self.later.push(Later::Reveal(e));
                    }
                }
                Effect::Scroll { id, x, y } => {
                    if let Some(e) = self.element(&id) {
                        self.later.push(Later::Scroll(e, x, y));
                    }
                }
                Effect::Title(text) => {
                    crate::scripts::host_op("title", &text);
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

    /// What waited for the page to be laid out with the logic's changes (`focus`, `reveal`, `scroll`), done.
    fn do_later(&mut self) {
        for op in std::mem::take(&mut self.later) {
            match op {
                Later::Focus(e) => {
                    crate::scripts::host_op("focus", &self.host_id(e).to_string());
                }
                Later::Blur => {
                    crate::scripts::host_op("blur", "");
                }
                Later::Scroll(e, x, y) => {
                    crate::scripts::host_op("scroll", &format!("[{},{x},{y}]", self.host_id(e)));
                }
                Later::ScrollAxis { element, horizontal, value } => {
                    // Resolve the other axis after layout, including any scroll
                    // queued just before this one in the same event handler.
                    let id = self.host_id(element);
                    let other = crate::scripts::host_op("layout", &id.to_string())
                        .and_then(|l| json::parse(&l))
                        .and_then(|l| l.array().get(if horizontal { 22 } else { 21 })?.num())
                        .unwrap_or(0.0);
                    let (x, y) = if horizontal { (value as f64, other) } else { (other, value as f64) };
                    crate::scripts::host_op("scroll", &format!("[{id},{x},{y}]"));
                }
                Later::Reveal(e) => self.reveal(e),
                Later::PopState(state) => {
                    if self.dom.is_some() {
                        self.fire(None, dom::Ev { kind: "popstate".to_string(), state, ..dom::Ev::default() }, false);
                    }
                }
            }
        }
    }

    /// `e` scrolled into sight in the nearest box around it that scrolls (as `scrollIntoView({block: "nearest"})`).
    fn reveal(&mut self, e: i32) {
        let layout = |id: i32| -> Vec<f64> {
            crate::scripts::host_op("layout", &self.host_id(id).to_string())
                .and_then(|l| json::parse(&l))
                .map(|l| l.array().iter().map(|v| v.num().unwrap_or(0.0)).collect())
                .unwrap_or_default()
        };
        let element = layout(e);
        if element.len() < 4 {
            return;
        }
        for box_id in self.ancestors(e).into_iter().skip(1) {
            let b = layout(box_id);
            // [x, y, w, h, flags, margin ×4, border ×4, padding ×4, client w, h, scroll w, h, scroll x, y, ...]
            if b.len() < 23 || (b[4] as i64) & 1 == 0 {
                continue;
            }
            let top = b[1] + b[10];
            let bottom = top + b[18];
            let (y, h) = (element[1], element[3]);
            let scroll = b[22];
            let to = if y < top {
                scroll - (top - y)
            } else if y + h > bottom {
                scroll + (y + h - bottom).min(y - top)
            } else {
                return;
            };
            crate::scripts::host_op("scroll", &format!("[{},{},{}]", self.host_id(box_id), b[21], to.max(0.0).round()));
            return;
        }
    }

    /// A change for the host, its nodes named by the ids the host knows them by (`host_id`); an `insert` record's node
    /// is sent so already (`sent_node`).
    fn record(&mut self, record: Record) {
        let record = if self.took.is_empty() {
            record
        } else {
            let h = |e: i32| self.host_id(e);
            match record {
                Record::Attr { i, n, v } => Record::Attr { i: h(i), n, v },
                Record::Prop { i, n, v } => Record::Prop { i: h(i), n, v },
                Record::Text { i, x, t } => Record::Text { i: h(i), x, t: t.map(h) },
                Record::Data { i, x } => Record::Data { i: h(i), x },
                Record::Raw { i, x } => Record::Raw { i: h(i), x },
                Record::Insert { p, b, n } => Record::Insert { p: h(p), b: b.map(h), n },
                Record::Remove { p, i } => Record::Remove { p: h(p), i: h(i) },
                Record::Img { i } => Record::Img { i: h(i) },
                Record::Sel { i, s, e } => Record::Sel { i: h(i), s, e },
                other => other,
            }
        };
        self.records.push(record);
    }

    /// The size of the records not yet taken, about as JSON has them (`MAX_RECORD_BYTES` bounds them): those added since
    /// it was last asked counted, all of them again once some were taken.
    pub(crate) fn records_bytes(&self) -> usize {
        let (counted, bytes) = self.records_counted.get();
        let (from, bytes) = if counted <= self.records.len() { (counted, bytes) } else { (0, 0) };
        let bytes = bytes + self.records[from..].iter().map(Record::size).sum::<usize>();
        self.records_counted.set((self.records.len(), bytes));
        bytes + self.batch.deferred_bytes
    }

    /// The records not yet taken, as JSON without the array's brackets (the tests compare them so).
    #[cfg(test)]
    fn records_text(&mut self) -> String {
        self.settle();
        let list = crate::record::to_json_list(&self.records);
        list[1..list.len() - 1].to_string()
    }

    fn console(&mut self, level: &str, text: &str) {
        self.note(format!("{level}: {text}"));
        let arg = format!("[{},{}]", json::quote(level), json::quote(text));
        // (Outside a call of the host's scripts there is no console: the standard error has it.)
        if crate::scripts::host_op("console", &arg).is_none() && !crate::scripts::in_call() {
            eprintln!("console.{level}: {text}");
        }
    }

    fn send(&mut self, channel: String, payload: String) {
        use crate::froglet_fetch::Transport;
        self.note(format!("send: {channel} {payload}"));
        let transport = self.channels.as_ref().map(|c| c.transport(&channel).clone()).unwrap_or(Transport::Default);
        if transport == Transport::Drop {
            return;
        }
        // `post`: to the page around this page's iframe, as the web's `parent.postMessage` to the page's own origin;
        // a page in no iframe (the host answers nothing) sends to the host's default.
        let posted = transport == Transport::Post
            && crate::scripts::host_op("frame.up", &format!("/\n{}", frame_message("send", &channel, &payload))).is_some();
        if let Transport::Fetch(url) = &transport {
            let queued = self.channels.as_ref().map(|c| c.fetch(url, &channel, &payload));
            if let Some(Err(why)) = queued {
                self.console("error", &why);
            }
        } else if let Transport::Frame(id) = &transport {
            // `frame:<id>`: to the page of this page's iframe of that id, of this page's origin, as the web's
            // `contentWindow.postMessage` (kept for it until its page starts).
            let element = self
                .by_html_id
                .get(id.as_str())
                .copied()
                .filter(|e| self.nodes.get(e).is_some_and(|n| n.tag.as_deref() == Some("iframe")));
            let taken = element.and_then(|e| {
                crate::scripts::host_op("frame.post", &format!("{}\n/\n{}", self.host_id(e), frame_message("message", &channel, &payload)))
            });
            if taken.as_deref() != Some("1") {
                self.console("error", &format!("froglet: no iframe '{id}' of this page's origin took the message on {channel}"));
            }
        } else if posted {
        } else if crate::electron::active() {
            let message = format!("{{\"t\":\"send\",\"ch\":{},\"a\":[{}]}}", json::quote(&channel), json::quote(&payload));
            crate::electron::send_from_page(&message);
        } else if let Some(url) = opens_outside(&channel, &payload) {
            // (As a script's window.open: on the user's press, one for each: scripts.rs's `open`.)
            crate::scripts::host_op("open", &format!("{{\"url\":{}}}", json::quote(&url)));
        } else if channel == "window" && crate::app_window::ask(&payload) {
        } else if channel == "sites" && crate::web_sites::ask(&payload) {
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

    /// A message posted to this page by another page, as the frames carry them (`frame_message`): from the page of one
    /// of its iframes (`__lily_frame_message`: the iframe element's id, the page's origin, the message), what that page
    /// sent by `post`; from the page around this page's iframe (`__lily_message`: its origin, the message), what it sent
    /// by `frame:<id>`. Its channel and payload go to the logic's `message`. Any other `__lily_message` (the host's)
    /// goes there on the channel `message`, as before; any other frame message is not the logic's.
    fn posted(&mut self, name: &str, arg: &str) -> Result<(), String> {
        let framed = if name == "__lily_frame_message" {
            arg.split_once('\n').and_then(|(_, rest)| rest.split_once('\n')).and_then(|(_, m)| read_frame_message("send", m))
        } else {
            arg.split_once('\n').and_then(|(_, m)| read_frame_message("message", m))
        };
        match framed {
            Some((channel, payload)) => self.message(&channel, &payload),
            None if name == "__lily_message" => self.message("message", arg),
            None => Ok(()),
        }
    }

    fn message(&mut self, channel: &str, payload: &str) -> Result<(), String> {
        if self.dom.is_some() {
            self.dom_message(channel, payload);
            return Ok(());
        }
        let Some(message) = self.lib.message else { return Ok(()) };
        let rt = self.rt;
        self.invoke(|out| unsafe {
            // SAFETY: the runtime this world holds; UTF-8 texts with their lengths; where to write the result.
            message(rt, channel.as_ptr(), channel.len(), payload.as_ptr(), payload.len(), out)
        })
    }

    /// What waited for the page's layout first, then the timers due by `now` (those set before this pump: one a timer
    /// sets now waits for the next), in their order.
    fn pump(&mut self, now: f64) -> Result<String, String> {
        if now.is_finite() {
            self.clock = (now, Instant::now());
        }
        self.do_later();
        let mut first_error = None;
        // std.system's answers read on the host's thread (`later`), each a message on the channel std.system listens to.
        for (ticket, answer) in self.system_later.take() {
            let payload = match answer {
                Ok(text) => format!("{ticket}\n1\n{text}"),
                Err(why) => format!("{ticket}\n0\n{why}"),
            };
            if let Err(e) = self.message(process::LATER_CHANNEL, &payload) {
                first_error.get_or_insert(e);
            }
        }
        // What the fetch transports brought back (their threads woke the host for it), in the order it came.
        let arrivals = self.channels.as_ref().map(crate::froglet_fetch::Channels::take).unwrap_or_default();
        for arrival in arrivals {
            match arrival {
                crate::froglet_fetch::Arrival::Message(channel, payload) => {
                    if let Err(e) = self.message(&channel, &payload) {
                        first_error.get_or_insert(e);
                    }
                }
                crate::froglet_fetch::Arrival::Error(why) => self.console("error", &why),
            }
        }
        let mut due: Vec<(f64, i64)> = self.timers.iter().filter(|t| t.due <= now).map(|t| (t.due, t.id)).collect();
        due.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (at, id) in due {
            // (Cancelled or set again by a timer before it: not this one any more.)
            let Some(i) = self.timers.iter().position(|t| t.id == id && t.due == at) else { continue };
            let repeats = self.timers[i].every.is_some();
            match self.timers[i].every {
                // (A late repeat goes on from now: no burst to catch up.)
                Some(every) => self.timers[i].due = if at + every > now { at + every } else { now + every },
                None => {
                    self.timers.remove(i);
                }
            }
            if self.dom.is_some() {
                self.dom_timer(id, repeats);
            } else if let Some(timer) = self.lib.timer {
                let rt = self.rt;
                // SAFETY: the runtime this world holds; where to write the result.
                if let Err(e) = self.invoke(|out| unsafe { timer(rt, id, out) }) {
                    first_error.get_or_insert(e);
                }
            }
        }
        self.web_pump();
        self.rest();
        match first_error {
            Some(e) => Err(e),
            None => Ok(self.next()),
        }
    }

    /// Once the logic was not called for `REST_MS`, the cycles its last calls left are freed: a library that keeps much
    /// does not look for them as each call returns (Froglet's c-abi.md, "Memory"). A page drawn all the time never
    /// rests, and the library frees them then as they grow.
    fn rest(&mut self) {
        let Some(collect) = self.lib.memory_collect else { return };
        let now = self.now();
        if self.rests.0 != self.stats.calls {
            self.rests = (self.stats.calls, Some(now + REST_MS));
        } else if self.rests.1.is_some_and(|at| at <= now) {
            self.rests.1 = None;
            // SAFETY: the runtime this world holds, on its thread, in none of its calls; 0 is "all of them".
            unsafe { collect(self.rt, 0) };
        }
    }

    /// When the next pump is due: now while something waits for the layout, else the next timer's or the page's rest.
    fn next(&self) -> String {
        if !self.later.is_empty() || self.web_waits() {
            return format!("{:.3}", self.clock.0);
        }
        // (Rounded up: a pump at the time written must find the timer due, or a host pumping at each `next` would wait
        // forever for a timer a fraction of a microsecond later. Read back, as the host will: 224736.94700000001, one
        // ulp past what "224736.947" reads as, made 224736947 by the product's rounding, written .947 and never reached.)
        let due = self.timers.iter().map(|t| t.due).chain(self.rests.1).min_by(f64::total_cmp);
        due.map(due_text).unwrap_or_default()
    }
}

/// A timer's due time (ms) written to the microsecond, rounded up so that it reads back no earlier than `due`.
/// Past 2^53 microseconds (about 9e12 ms, a clock the host gives) a microsecond added no longer changes the sum, and
/// the loop went round forever: there `due` itself is written, which reads back exactly.
fn due_text(due: f64) -> String {
    let mut us = (due * 1000.0).ceil();
    loop {
        let written = format!("{:.3}", us / 1000.0);
        if !written.parse::<f64>().is_ok_and(|w| w < due) {
            return written;
        }
        let next = us + 1.0;
        if next == us {
            return format!("{due}");
        }
        us = next;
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
            "__lily_run" if self.dom.is_some() => {
                let started = self.dom_start();
                self.media_turn();
                self.web_shows(false);
                self.collect();
                started.map(|_| String::new())
            }
            "__lily_event" | "__lily_viewport" | "__lily_scrolled" | "__lily_pump" | "__lily_message" | "__lily_frame_message"
            | "__lily_plugin"
                if self.dom.is_some() =>
            {
                self.web_told(name, arg);
                let out = match name {
                    "__lily_event" => self.dom_event(arg),
                    "__lily_scrolled" => {
                        self.dom_scrolled(arg);
                        Ok(String::new())
                    }
                    "__lily_viewport" => self.resized(arg).map(|_| String::new()),
                    "__lily_pump" => self.pump(arg.trim().parse().unwrap_or(f64::NAN)),
                    "__lily_message" | "__lily_frame_message" => self.posted(name, arg).map(|_| String::new()),
                    _ => self.plugin(arg).map(|_| String::new()),
                };
                self.media_turn();
                self.web_shows(name == "__lily_pump");
                self.collect();
                out
            }
            "__lily_relaid" | "__lily_frame_step" if self.dom.is_some() => {
                self.web_told(name, arg);
                Ok(String::new())
            }
            "__lily_run" => {
                let (start, rt) = (self.lib.start, self.rt);
                // SAFETY: the runtime this world holds; where to write the result.
                self.invoke(|out| unsafe { start(rt, out) })?;
                self.started = true;
                // (The viewport the host gave before the logic ran: its size now, for the logic's layout.)
                if let (Some((w, h)), Some(r)) = (self.viewport, self.body()) {
                    self.dispatch(r, "resize", &format!("{}\t{}", w.round() as i64, h.round() as i64))?;
                }
                Ok(String::new())
            }
            "__lily_viewport" => self.resized(arg).map(|_| String::new()),
            "__lily_event" => self.event(arg),
            "__lily_mutations" => {
                self.settle();
                let records = std::mem::take(&mut self.records);
                Ok(crate::record::to_json_list(&records))
            }
            "__lily_next" => {
                self.rest();
                Ok(self.next())
            }
            "__lily_pump" => self.pump(arg.trim().parse().unwrap_or(f64::NAN)),
            "__lily_message" | "__lily_frame_message" => self.posted(name, arg).map(|_| String::new()),
            "__lily_plugin" => self.plugin(arg).map(|_| String::new()),
            _ => Ok(String::new()),
        }
    }

    fn run_jobs(&mut self) -> Result<(), String> {
        Ok(())
    }

    /// The records as they are made: no JSON written for the host to read back (a page building 60,000 rows again
    /// wrote 3.6 MB of it at each hover).
    fn take_records(&mut self) -> Option<Vec<Record>> {
        self.settle();
        let writing = std::mem::take(&mut self.writing);
        if self.records.len() > 1000 && std::env::var_os("LF_TRACE_LIVE").is_some() {
            eprintln!("trace: live: {} records, the inserted subtrees made in {:.2} ms", self.records.len(), writing.as_secs_f64() * 1000.0);
        }
        // Consecutive style writes on one element each carry the entire
        // declaration. Keep the last snapshot after reconciliation so indices
        // and mutation accounting remain valid. A layout read drains the batch.
        self.records.dedup_by(|later, earlier| {
            if let (Record::Attr { i, n, v }, Record::Attr { i: j, n: m, v: prev }) = (later, earlier)
                && i == j && n == "style" && m == "style"
            {
                *prev = v.take();
                return true;
            }
            false
        });
        self.records_counted.set((0, 0));
        Some(std::mem::take(&mut self.records))
    }

    fn take_scroll_axes(&mut self) -> Vec<(i32, bool, f64)> {
        // Mixed batches stay ordered with reveal, focus and navigation.
        if self.later.is_empty() || self.later.iter().any(|op| !matches!(op, Later::ScrollAxis { .. })) {
            return Vec::new();
        }
        std::mem::take(&mut self.later).into_iter().map(|op| {
            let Later::ScrollAxis { element, horizontal, value } = op else { unreachable!() };
            (self.host_id(element), horizontal, value as f64)
        }).collect()
    }

    fn can_defer_resize_layout(&self) -> bool {
        true
    }

    /// No bytecode: the logic is the library.
    fn load_bytecode(&mut self, _envelope: &[u8]) -> bool {
        false
    }

    /// Native code cannot be stopped mid-call: a budget is not kept (the grant is the user's trust in it).
    fn set_budget(&mut self, _ms: u32) {}

    /// No JS: an Electron preload has nothing to run in (the page's `send` reaches the main process itself).
    fn runs_host_scripts(&self) -> bool {
        false
    }

    /// Answers of a `fetch:` transport waiting in the inbox, or a request of one still on the wire: the frame's pump
    /// must run for them even when a timer is the next thing due (the pump is what takes the answers), and a capture
    /// waits for them as it waits for a timer.
    fn pending(&self) -> bool {
        self.channels.as_ref().is_some_and(|c| c.has_arrivals() || c.in_flight()) || self.system_later.pending()
    }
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

    /// When the next timer is due, as written for the host: never earlier than due once read back, and written at all
    /// for a clock past 2^53 microseconds (about 9e12 ms), where a microsecond added no longer changes the sum and the
    /// rounding loop never ended.
    #[test]
    fn the_next_pump_is_written_no_earlier_than_due_on_any_clock() {
        let ulp_past = "224736.947".parse::<f64>().unwrap().next_up();
        // (9.5e12 + 0.125 and the others after it: the product in microseconds rounds down to an even number, so the
        // time written reads back before due, and a microsecond added changes nothing there.)
        let cases = [
            0.0, 16.0, 1.5e-4, ulp_past, 4.5e12 + 0.0007, 9.007e12, 9.5e12, 9.5e12 + 0.25, 1.0e15, 1.0e17, -3.25,
            9.1e12 + 0.125, 9.5e12 + 0.125, 1.2e13 + 0.125, 4.0e13 + 0.5,
        ];
        for due in cases {
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || tx.send(due_text(due)).unwrap());
            let written = rx.recv_timeout(Duration::from_secs(10)).unwrap_or_else(|_| panic!("no answer for {due}"));
            let back: f64 = written.parse().unwrap_or_else(|_| panic!("{written:?} for {due}"));
            assert!(back >= due, "{written} reads back before {due}");
        }
        assert_eq!(due_text(ulp_past), "224736.948");
        assert_eq!(due_text(16.0), "16.000");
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
        // (A component file names its library as a .flet file does; a name that is no C identifier is refused all the same.)
        let fletx = doc.replace("logic.flet", "scalpel.fletx");
        assert_eq!(script_of(&fletx).unwrap(), Some(Script { src: "scalpel.fletx".into(), prefix: "scalpel".into() }));
        for src in ["", "Logic.flet", "lo-gic.flet", "logic.js", "../x/9logic.flet", "Logic.fletx", "logic.fletxx", ".fletx", "a.b.fletx"] {
            let doc = doc.replace("logic.flet", src);
            assert!(script_of(&doc).is_err(), "{src:?} was taken");
        }
        let two = doc.replace(r#""r":""}"#, r#""r":""},{"i":3,"t":"script","a":{"type":"application/froglet","src":"b.flet"},"r":""}"#);
        assert!(script_of(&two).is_err());
    }

    #[test]
    fn a_library_named_as_the_system_names_it_is_found_beside_none_other() {
        let site = scratch("lib-prefix");
        let folder = site.join(LIBRARY_DIR);
        std::fs::create_dir_all(&folder).unwrap();
        let script = Script { src: "logic.flet".into(), prefix: "logic".into() };
        let ext = library_path(Path::new(""), &script).extension().unwrap().to_string_lossy().into_owned();
        // (Neither there: the plain name, which the message says.)
        assert_eq!(library_path(&site, &script), folder.join(format!("logic.{ext}")));
        std::fs::write(folder.join(format!("liblogic.{ext}")), b"x").unwrap();
        if cfg!(windows) {
            assert_eq!(library_path(&site, &script), folder.join(format!("logic.{ext}")), "Windows has no lib prefix");
        } else {
            assert_eq!(library_path(&site, &script), folder.join(format!("liblogic.{ext}")));
            // (The plain name wins when both are there; another prefix is never taken.)
            std::fs::write(folder.join(format!("logic.{ext}")), b"x").unwrap();
            assert_eq!(library_path(&site, &script), folder.join(format!("logic.{ext}")));
            let other = Script { src: "gic.flet".into(), prefix: "gic".into() };
            assert_eq!(library_path(&site, &other), folder.join(format!("gic.{ext}")));
        }
        let _ = std::fs::remove_dir_all(&site);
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

    /// The logic's bytecode sits where its library does, and is refused as the library is (`locate_bytecode`).
    #[test]
    fn a_page_s_bytecode_sits_beside_its_library_and_is_refused_alike() {
        let site = scratch("bytecode");
        assert!(locate_bytecode(&site, &logic()).unwrap_err().contains("frog build --bytecode logic.flet"));
        std::fs::create_dir_all(site.join(LIBRARY_DIR)).unwrap();
        std::fs::write(bytecode_path(&site, &logic()), b"x").unwrap();
        assert!(locate_bytecode(&site, &logic()).unwrap().ends_with("logic.fletbc"));
        // (The library is not the bytecode: either is looked for under its own name.)
        assert!(locate(&site, &logic()).unwrap_err().contains("no library"));
        let upper = Script { src: "Logic.flet".into(), prefix: "Logic".into() };
        assert!(locate_bytecode(&site, &upper).is_err());
        let _ = std::fs::remove_dir_all(&site);
    }

    /// FletVm's page runner (FLETVM_PAGE: `frog build --lib Tools/FletVm/PageLogic.flet --name fletvm_page`) runs the
    /// counter page's bytecode (FLETVM_COUNTER: `frog build --bytecode` of Froglet's Tests/Froglet.Js.Tests/Web/counter/
    /// logic.flet) as its native library would, and a second world, made once the first is let go, opens the bytecode
    /// as it is then: how FrogLight reloads a page's logic (--fletvm --watch). Skipped without both.
    #[test]
    fn fletvm_runs_a_page_s_bytecode_and_a_new_world_opens_its_new_build() {
        let (Some(runner), Some(counter)) = (std::env::var_os("FLETVM_PAGE"), std::env::var_os("FLETVM_COUNTER")) else {
            eprintln!("FLETVM_PAGE and FLETVM_COUNTER not set: skipped");
            return;
        };
        let (runner, counter) = (PathBuf::from(runner), PathBuf::from(counter));
        let missing = FrogletWorld::open_bytecode(&runner, &counter.with_extension("missing")).err().unwrap();
        assert!(missing.contains("cannot read"), "{missing}");
        let mut world = FrogletWorld::open_bytecode(&runner, &counter).unwrap();
        assert!(world.on_fletvm());
        assert!(world.call_raw("start", &[]).unwrap().contains("text\tcount\tCount: 0\n"));
        world.call_raw("handle", &["click", "increment", "increment"]).unwrap();
        let two = world.call_raw("handle", &["click", "increment", "increment"]).unwrap();
        assert!(two.contains("Count: 2"), "{two}");
        assert_eq!(world.stats().calls, 3);
        // One runtime at a time: the next world once this one is let go.
        assert!(FrogletWorld::open_bytecode(&runner, &counter).err().unwrap().contains("one runtime at a time"));
        drop(world);
        let mut again = FrogletWorld::open_bytecode(&runner, &counter).unwrap();
        assert!(again.call_raw("start", &[]).unwrap().contains("Count: 0"), "a new world starts the page again");
    }

    /// A page script's bytecode (it names std.dom natives) goes to FletVm's std.dom runner beside the page runner, a page
    /// logic's to the page runner itself; without the std.dom runner, the failure says how to build it.
    #[test]
    fn a_page_script_s_bytecode_goes_to_the_std_dom_runner_beside_the_page_runner() {
        let dir = std::env::temp_dir().join(format!("lfh-froglet-dom-runner-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let ext = if cfg!(windows) { "dll" } else if cfg!(target_os = "macos") { "dylib" } else { "so" };
        let page_runner = dir.join(format!("{FLETVM_RUNNER}.{ext}"));
        let (logic, script) = (dir.join("logic.fletbc"), dir.join("script.fletbc"));
        std::fs::write(&logic, b"FLETBC\0std.print\0").unwrap();
        std::fs::write(&script, b"FLETBC\0std.dom.$Element.textContent=\0").unwrap();
        assert!(!uses_std_dom(&std::fs::read(&logic).unwrap()) && uses_std_dom(&std::fs::read(&script).unwrap()));

        assert_eq!(fletvm_runner(&page_runner, &logic).unwrap(), (page_runner.clone(), FLETVM_RUNNER));
        let missing = fletvm_runner(&page_runner, &script).unwrap_err();
        assert!(missing.contains("frog build --lib Tools/FletVm/PageDom.flet --name fletvm_dom"), "{missing}");
        let dom = dir.join(format!("{FLETVM_DOM_RUNNER}.{ext}"));
        std::fs::write(&dom, b"").unwrap();
        assert_eq!(fletvm_runner(&page_runner, &script).unwrap(), (dom, FLETVM_DOM_RUNNER));
        assert!(fletvm_runner(&page_runner, &dir.join("gone.fletbc")).unwrap_err().contains("cannot read"));
        let _ = std::fs::remove_dir_all(&dir);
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

    /// Takes away a link `folder_link` made: a junction is a folder to Windows, a symbolic link a file to Unix.
    fn remove_folder_link(link: &Path) -> std::io::Result<()> {
        if cfg!(windows) { std::fs::remove_dir(link) } else { std::fs::remove_file(link) }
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
            Effect::Html { id, nodes } => format!("html\t{}\t{}\n", f(id), f(&markup(nodes))),
            Effect::Insert { parent, before, nodes } => format!("insert\t{}\t{}\t{}\n", f(parent), f(before), f(&markup(nodes))),
            Effect::Remove(id) => format!("remove\t{}\n", f(id)),
            Effect::Move { id, parent, before } => format!("move\t{}\t{}\t{}\n", f(id), f(parent), f(before)),
            Effect::Prevent => "prevent\n".into(),
            Effect::Focus(id) => format!("focus\t{}\n", f(id)),
            Effect::Title(t) => format!("title\t{}\n", f(t)),
            Effect::Reveal(id) => format!("reveal\t{}\n", f(id)),
            Effect::Scroll { id, x, y } => format!("scroll\t{}\t{x}\t{y}\n", f(id)),
        }
    }

    /// Nodes as HTML (text and attribute values escaped), as a logic writes its markup.
    fn markup(nodes: &[Frag]) -> String {
        let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
        let mut out = String::new();
        for n in nodes {
            match n {
                Frag::Text(t) => out.push_str(&esc(t)),
                Frag::Element { tag, attrs, children } => {
                    out.push('<');
                    out.push_str(tag);
                    for (k, v) in attrs {
                        out.push_str(&format!(" {k}=\"{}\"", esc(v)));
                    }
                    out.push('>');
                    out.push_str(&markup(children));
                    out.push_str(&format!("</{tag}>"));
                }
            }
        }
        out
    }

    /// Nodes the HTML compiler reads back as they are: elements that close nothing implicitly, no two texts side by
    /// side, no empty text.
    fn random_frags(rng: &mut Rng, depth: usize) -> Vec<Frag> {
        const TAGS: &[&str] = &["div", "span", "b", "em", "section", "small", "strong", "code", "article", "aside"];
        const ATTRS: &[&str] = &["class", "id", "title", "data-on-click", "aria-label", "data-x", "style", "href", "tabindex"];
        const TEXTS: &[&str] = &["a", "é", "1 < 2", "x & y", "\"q\"", "'", " ", "😀", "\\", "\t", "a\nb", "&amp;", "<b>"];
        let mut out = Vec::new();
        let mut last_text = false;
        for _ in 0..rng.below(4) {
            if !last_text && rng.below(3) == 0 {
                out.push(Frag::Text((0..1 + rng.below(3)).map(|_| rng.pick(TEXTS)).collect::<String>().replace('\r', "")));
                last_text = true;
                continue;
            }
            let mut attrs: Vec<(String, String)> = Vec::new();
            for _ in 0..rng.below(3) {
                let k = rng.pick(ATTRS).to_string();
                if !attrs.iter().any(|(a, _)| *a == k) {
                    let v = (0..rng.below(3)).map(|_| rng.pick(TEXTS)).collect::<String>().replace(['\r', '\t', '\n'], " ");
                    attrs.push((k, v));
                }
            }
            let children = if depth < 5 { random_frags(rng, depth + 1) } else { Vec::new() };
            out.push(Frag::Element { tag: rng.pick(TAGS).into(), attrs, children });
            last_text = false;
        }
        out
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
                effects.push(match rng.below(16) {
                    7 => Effect::Html { id: text(&mut rng), nodes: random_frags(&mut rng, 0) },
                    8 => Effect::Insert { parent: text(&mut rng), before: text(&mut rng), nodes: random_frags(&mut rng, 0) },
                    9 => Effect::Remove(text(&mut rng)),
                    10 => Effect::Move { id: text(&mut rng), parent: text(&mut rng), before: text(&mut rng) },
                    11 => Effect::Prevent,
                    12 => Effect::Focus(text(&mut rng)),
                    13 => Effect::Title(text(&mut rng)),
                    14 => Effect::Reveal(text(&mut rng)),
                    15 => Effect::Scroll { id: text(&mut rng), x: rng.below(1 << 20) as i64, y: rng.below(1 << 20) as i64 },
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

    /// Markup a logic could be led to write (a process's command line, a file's name put in it unescaped), each of which
    /// would run script, load a document or a plug-in, fetch, or leave the body: every one refused, the whole batch with it.
    const HOSTILE_MARKUP: &[&str] = &[
        "<script>alert(1)</script>",
        "<SCRIPT SRC=x.js></SCRIPT>",
        "<div><p><script>alert(1)</script></p></div>",
        "<img src=x onerror=alert(1)>",
        "<img src=x ONERROR=alert(1)>",
        "<div onclick=\"alert(1)\">x</div>",
        "<body onload=alert(1)>",
        "<svg onload=alert(1)></svg>",
        "<a href=\"javascript:alert(1)\">x</a>",
        "<a href=\" JaVaScRiPt:alert(1)\">x</a>",
        "<a href=\"java&#x09;script:alert(1)\">x</a>",
        "<a href=\"java&Tab;script:alert(1)\">x</a>",
        "<a href=\"&#x20;javascript:alert(1)\">x</a>",
        "<a href=\"vbscript:msgbox(1)\">x</a>",
        "<a href=\"data:text/html,<script>alert(1)</script>\">x</a>",
        "<img src=\"data:image/svg+xml,<svg onload=alert(1)>\">",
        "<form action=\"javascript:alert(1)\"><button>x</button></form>",
        "<button formaction=\"javascript:alert(1)\">x</button>",
        "<svg><a xlink:href=\"javascript:alert(1)\"><text>x</text></a></svg>",
        "<svg><use href=\"data:text/html,x\"></use></svg>",
        "<svg><animate attributeName=\"href\" to=\"javascript:alert(1)\"></animate></svg>",
        "<svg><set attributeName=\"href\" to=\"javascript:alert(1)\"></set></svg>",
        "<svg><animateTransform></animateTransform></svg>",
        "<svg><animateMotion></animateMotion></svg>",
        "<svg><discard></discard></svg>",
        "<svg><handler>alert(1)</handler></svg>",
        "<math><mi xlink:href=\"javascript:alert(1)\">x</mi></math>",
        "<iframe src=\"https://example.com\"></iframe>",
        "<iframe srcdoc=\"<script>alert(1)</script>\"></iframe>",
        "<div srcdoc=\"x\"></div>",
        "<object data=\"x.swf\"></object>",
        "<embed src=\"x.swf\">",
        "<applet code=x></applet>",
        "<portal src=x></portal>",
        "<fencedframe></fencedframe>",
        "<base href=\"https://example.com/\">",
        "<meta http-equiv=\"refresh\" content=\"0;url=javascript:alert(1)\">",
        "<link rel=\"stylesheet\" href=\"https://example.com/x.css\">",
        "<link rel=\"import\" href=\"x.html\">",
        "<style>body{background:url(https://example.com/x)}</style>",
        "<noscript><script>alert(1)</script></noscript>",
        "<template><script>alert(1)</script></template>",
        "<template><template><p onclick=alert(1)>x</p></template></template>",
        "<table><tr><td><script>alert(1)</script></td></tr></table>",
        "<select><script>alert(1)</script></select>",
        "<title>x</title>",
        "</body><script>alert(1)</script>",
        "</html><script>alert(1)</script>",
        "</body></html><div>after</div><script>alert(1)</script>",
        "<div \"onclick=alert(1)>x</div>",
        "<div on=x>x</div>",
        "<video poster=\"javascript:alert(1)\"></video>",
        "<blockquote cite=\"javascript:alert(1)\">x</blockquote>",
        "<a ping=\"javascript:alert(1)\">x</a>",
    ];

    #[test]
    fn hostile_markup_is_refused_whole() {
        let mut taken = Vec::new();
        for m in HOSTILE_MARKUP {
            for line in [format!("html\troot\t{m}"), format!("insert\troot\t\t{m}")] {
                let batch = format!("text\tcount\t1\n{line}\nlog\tafter\n");
                taken.extend(parse_effects(&batch).ok().map(|e| format!("{m:?} -> {e:?}")));
            }
        }
        assert!(taken.is_empty(), "taken:\n{}", taken.join("\n"));
        // (What is harmless in a template is given with it.)
        let e = parse_effects("html\troot\t<template><p>a</p></template>").unwrap();
        let Effect::Html { nodes, .. } = &e[0] else { panic!() };
        let p = Frag::Element { tag: "p".into(), attrs: vec![], children: vec![Frag::Text("a".into())] };
        assert_eq!(nodes, &vec![Frag::Element { tag: "template".into(), attrs: vec![], children: vec![p] }]);
        // (A frameset or a frame in a body is no element: the parser passes them over, as Chromium does, and what is taken
        // has nothing of them.)
        for m in ["<frameset><frame src=x></frameset>", "<frame src=x>", "<div>a</div><frameset><frame src=x></frameset><frame src=x>"] {
            let e = parse_effects(&format!("html\troot\t{m}")).unwrap_or_else(|e| panic!("{m:?}: {e}"));
            let Effect::Html { nodes, .. } = &e[0] else { panic!() };
            let div = Frag::Element { tag: "div".into(), attrs: vec![], children: vec![Frag::Text("a".into())] };
            assert_eq!(nodes, &if m.starts_with("<div>") { vec![div] } else { vec![] }, "{m:?}");
        }
        // The same markup made harmless (escaped as text) is taken, as text.
        for m in HOSTILE_MARKUP {
            let escaped = m.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
            let e = parse_effects(&format!("html\troot\t{escaped}")).unwrap_or_else(|e| panic!("{m:?}: {e}"));
            let Effect::Html { nodes, .. } = &e[0] else { panic!() };
            assert_eq!(nodes, &vec![Frag::Text(m.to_string())], "{m:?}");
        }
    }

    #[test]
    fn plain_markup_is_read_as_the_html_compiler_reads_it() {
        let e = parse_effects("html\tlist\t<li class=\"row\" data-on-click=\"pick\" id=\"r1\">a &amp; b</li><li>c</li>").unwrap();
        let Effect::Html { id, nodes } = &e[0] else { panic!() };
        assert_eq!(id, "list");
        assert_eq!(
            nodes,
            &vec![
                Frag::Element {
                    tag: "li".into(),
                    attrs: vec![("class".into(), "row".into()), ("data-on-click".into(), "pick".into()), ("id".into(), "r1".into())],
                    children: vec![Frag::Text("a & b".into())],
                },
                Frag::Element { tag: "li".into(), attrs: vec![], children: vec![Frag::Text("c".into())] },
            ]
        );
        // A raster image's data: address, an ordinary link, SVG drawn: taken.
        for ok in [
            "<img src=\"data:image/png;base64,iVBOR\">",
            "<a href=\"https://example.com/\">x</a>",
            "<svg viewBox=\"0 0 1 1\"><path d=\"M0 0L1 1\"></path></svg>",
            "<table><tbody><tr><td>1</td></tr></tbody></table>",
            "<input type=\"text\" value=\"x\"><textarea>y</textarea>",
            "",
        ] {
            assert!(parse_effects(&format!("insert\tp\t\t{ok}")).is_ok(), "{ok}: {:?}", parse_effects(&format!("insert\tp\t\t{ok}")));
        }
    }

    #[test]
    fn markup_past_its_bounds_is_refused() {
        let deep = |n: usize| format!("html\tx\t{}{}", "<div>".repeat(n), "</div>".repeat(n));
        assert!(parse_effects(&deep(MAX_MARKUP_DEPTH)).is_ok());
        assert!(parse_effects(&deep(MAX_MARKUP_DEPTH + 1)).is_err());
        // The nodes of all the batch's markup together.
        let half = format!("insert\tx\t\t{}\n", "<b></b>".repeat(MAX_MARKUP_NODES / 2));
        assert!(parse_effects(&half).is_ok());
        assert!(parse_effects(&format!("{half}{half}")).is_ok());
        assert!(parse_effects(&format!("{half}{half}insert\tx\t\t<i></i>\n")).is_err());
        assert!(parse_effects(&format!("insert\tx\t\t{}", "<b></b>".repeat(MAX_MARKUP_NODES + 1))).is_err());
        // Fields: the markup's effect has its count of them.
        for bad in ["html\tx", "html\tx\t<b></b>\textra", "insert\tx\t<b></b>", "remove", "remove\ta\tb", "move\ta\tb", "prevent\tx", "focus", "scroll\tx\t1", "scroll\tx\ta\t1", "title"] {
            assert!(parse_effects(bad).is_err(), "{bad}");
        }
    }

    // A world on a library of no code: what the effects do to the page, without a logic.
    unsafe extern "C" fn stub_create(rt: *mut *mut c_void) -> i32 {
        unsafe { *rt = std::ptr::dangling_mut::<u8>() as *mut c_void };
        0
    }
    unsafe extern "C" fn stub_destroy(_: *mut c_void) {}
    unsafe extern "C" fn stub_error(_: *const c_void) -> *const c_char {
        c"".as_ptr()
    }
    unsafe extern "C" fn stub_free(_: *mut FletString) {}
    unsafe extern "C" fn stub_start(_: *mut c_void, _: *mut FletString) -> i32 {
        0
    }

    fn stub_world() -> FrogletWorld {
        stub_world_with(None)
    }

    fn stub_world_with(memory_collect: Option<CollectFn>) -> FrogletWorld {
        let lib: &'static Library = Box::leak(Box::new(Library {
            path: PathBuf::from("stub"),
            create: stub_create,
            destroy: stub_destroy,
            error_code: stub_error,
            error_message: stub_error,
            free: stub_free,
            start: stub_start,
            handle: None,
            handle_event: None,
            timer: None,
            message: None,
            dom_attach: None,
            dom_dispatch: None,
            dom_message: None,
            dom_forget: None,
            start_void: None,
            debug_live_cells: None,
            memory_collect,
            open_bytecode: None,
            in_use: AtomicBool::new(false),
            load_time: Duration::ZERO,
        }));
        let mut w = FrogletWorld::from_parts(lib, std::ptr::null_mut(), Duration::ZERO);
        let load = r##"{"viewport":[800,600,1],"document":{"i":0,"t":"#document","a":{},"c":[{"i":1,"t":"html","a":{},"c":[
            {"i":2,"t":"head","a":{},"c":[{"i":3,"t":"style","a":{"id":"sheet"},"r":"b{}"}]},
            {"i":4,"t":"body","a":{"id":"body"},"c":[
              {"i":5,"t":"main","a":{"id":"root","data-on-click":"main"},"c":[{"i":6,"x":"hi"}]},
              {"i":7,"t":"ul","a":{"id":"list"},"c":[]},
              {"i":8,"t":"textarea","a":{"id":"field"},"c":[]}]}]}]}}"##;
        w.load_dom(load).unwrap();
        // (The root's data-platform and data-form-factor, written at each load since main's cf08ef09: the tests look at
        // what the effects record after it.)
        w.records.clear();
        w
    }

    static COLLECTED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    unsafe extern "C" fn stub_collect(_: *mut c_void, budget: u64) -> u64 {
        assert_eq!(budget, 0);
        COLLECTED.fetch_add(1, Ordering::Relaxed);
        0
    }

    /// The host wakes a page `REST_MS` after the last call of its logic, collects once, and sleeps then.
    #[test]
    fn a_page_that_rests_is_collected_once() {
        let collected = || COLLECTED.load(Ordering::Relaxed);
        let mut w = stub_world_with(Some(stub_collect));
        assert_eq!(w.call("__lily_pump", "10").unwrap(), "", "a page whose logic was not called has nothing to wake for");
        w.call("__lily_run", "").unwrap();
        let due = |text: &str| text.parse::<f64>().expect("a time to wake at");
        let at = due(&w.call("__lily_next", "").unwrap());
        assert!((110.0..1_000.0).contains(&at), "{at}");
        // Called again before that (each picture of a page that draws): it rests later, and nothing is collected.
        for picture in 1..=20 {
            let now = 10.0 + 16.0 * f64::from(picture);
            w.call("__lily_run", "").unwrap();
            assert!(due(&w.call("__lily_pump", &now.to_string()).unwrap()) >= now + REST_MS);
        }
        assert_eq!(collected(), 0);
        let at = due(&w.call("__lily_next", "").unwrap());
        assert_eq!(w.call("__lily_pump", &at.to_string()).unwrap(), "", "nothing more to wake for");
        assert_eq!(collected(), 1);
        w.call("__lily_pump", &(at + 5_000.0).to_string()).unwrap();
        assert_eq!((collected(), w.call("__lily_next", "").unwrap()), (1, String::new()));
        // A library that has no such export is not woken for it.
        let mut old = stub_world();
        old.call("__lily_run", "").unwrap();
        assert_eq!(old.call("__lily_next", "").unwrap(), "");
    }

    /// The page as the host has it once the records are applied, kept as live.rs applies them (`text` empties then
    /// adds its text node, `insert` makes or moves, a node sent again rewritten to what is sent, `remove`, `attr`).
    #[derive(Default)]
    struct HostDom {
        nodes: HashMap<i32, (Option<String>, std::collections::BTreeMap<String, String>, Option<String>, Vec<i32>, Option<i32>)>,
    }
    impl HostDom {
        fn from(w: &FrogletWorld) -> HostDom {
            let mut h = HostDom::default();
            for (&id, n) in &w.nodes {
                h.nodes.insert(id, (n.tag.clone(), n.attrs.iter().cloned().collect(), n.text.clone(), n.children.clone(), n.parent));
            }
            h
        }
        fn take(&mut self, child: i32) {
            if let Some(p) = self.nodes.get_mut(&child).and_then(|n| n.4.take())
                && let Some(parent) = self.nodes.get_mut(&p)
            {
                parent.3.retain(|&c| c != child);
            }
        }
        fn put(&mut self, child: i32, parent: i32, before: Option<i32>) {
            self.take(child);
            self.nodes.get_mut(&child).unwrap().4 = Some(parent);
            let kids = &mut self.nodes.get_mut(&parent).expect("a parent the host has").3;
            let at = before.and_then(|b| kids.iter().position(|&c| c == b)).unwrap_or(kids.len());
            kids.insert(at, child);
        }
        fn materialize(&mut self, n: &Json) -> i32 {
            let id = n.get("i").and_then(Json::int).unwrap() as i32;
            let tag = n.get("t").and_then(Json::str).map(str::to_string);
            let attrs = match n.get("a") {
                Some(Json::Object(a)) => a.iter().map(|(k, v)| (k.clone(), v.str().unwrap().to_string())).collect(),
                _ => Default::default(),
            };
            let text = n.get("x").or_else(|| n.get("r")).and_then(Json::str).map(str::to_string);
            let kids: Vec<i32> = n.get("c").map(Json::array).unwrap_or(&[]).iter().map(|c| self.materialize(c)).collect();
            if let Some(old) = self.nodes.get(&id).map(|n| n.3.clone()) {
                for c in old {
                    self.take(c);
                }
            }
            let parent = self.nodes.get(&id).and_then(|n| n.4);
            self.nodes.insert(id, (tag, attrs, text, Vec::new(), parent));
            for k in kids {
                self.put(k, id, None);
            }
            id
        }
        fn apply(&mut self, records: &str) {
            let list = json::parse(records).expect("the records are JSON the host reads");
            for m in list.array() {
                let id = |k: &str| m.get(k).and_then(Json::int).map(|v| v as i32);
                match m.get("o").and_then(Json::str).unwrap() {
                    "text" => {
                        let e = id("i").unwrap();
                        for c in self.nodes[&e].3.clone() {
                            self.take(c);
                        }
                        if let Some(t) = id("t") {
                            let x = m.get("x").and_then(Json::str).unwrap().to_string();
                            self.nodes.insert(t, (None, Default::default(), Some(x), Vec::new(), None));
                            self.put(t, e, None);
                        }
                    }
                    "attr" => {
                        let (e, n) = (id("i").unwrap(), m.get("n").and_then(Json::str).unwrap().to_string());
                        let attrs = &mut self.nodes.get_mut(&e).unwrap().1;
                        match m.get("v").and_then(Json::str) {
                            Some(v) => attrs.insert(n, v.to_string()),
                            None => attrs.remove(&n),
                        };
                    }
                    "insert" => {
                        let p = id("p").unwrap();
                        assert!(self.nodes.contains_key(&p), "an insert into a node the host has not");
                        let b = id("b");
                        if let Some(b) = b {
                            assert_eq!(self.nodes[&b].4, Some(p), "an insert before a node that is not its parent's");
                        }
                        let node = self.materialize(m.get("n").unwrap());
                        self.put(node, p, b);
                    }
                    "remove" => {
                        let (p, e) = (id("p").unwrap(), id("i").unwrap());
                        assert_eq!(self.nodes[&e].4, Some(p), "a remove from a node that is not its parent");
                        self.take(e);
                    }
                    o => panic!("record {o}"),
                }
            }
        }
        /// The tree under `e` as text, to compare.
        fn dump(&self, e: i32, out: &mut String) {
            let (tag, attrs, text, kids, _) = &self.nodes[&e];
            out.push_str(&format!("[{e} {tag:?} {attrs:?} {text:?}"));
            for &k in kids {
                assert_eq!(self.nodes[&k].4, Some(e), "{k}'s parent");
                self.dump(k, out);
            }
            out.push(']');
        }
    }

    /// Random structure effects on a page, applied by a world: what the host makes of its records is what the world
    /// keeps (the same tree), the world's ids and handlers name only nodes in the page, no record names a node the host
    /// does not have, and the document's own parts stay.
    #[test]
    fn random_structure_effects_keep_the_host_and_the_world_alike() {
        let mut rng = Rng(0x57A0_C7E5_2026_1201);
        const IDS: &[&str] = &["root", "list", "body", "field", "a", "b", "c", "d", "e", "nope", ""];
        let piece = |rng: &mut Rng| -> String {
            let id = rng.pick(&["a", "b", "c", "d", "e"]);
            match rng.below(5) {
                0 => format!("<li id=\"{id}\" data-on-click=\"x\">t</li>"),
                1 => format!("<div id=\"{id}\"><span>s</span>u</div>"),
                2 => "plain".to_string(),
                3 => format!("<p id=\"{id}\"><b id=\"{}\">b</b></p>", rng.pick(&["a", "b", "c", "d", "e"])),
                _ => String::new(),
            }
        };
        for round in 0..400 {
            let mut w = stub_world();
            let mut host = HostDom::from(&w);
            for _ in 0..40 {
                let mut batch = String::new();
                for _ in 0..1 + rng.below(4) {
                    let (x, y, z) = (rng.pick(IDS), rng.pick(IDS), rng.pick(IDS));
                    batch.push_str(&match rng.below(9) {
                        0 => format!("html\t{x}\t{}{}\n", piece(&mut rng), piece(&mut rng)),
                        1 | 2 => format!("insert\t{x}\t{y}\t{}\n", piece(&mut rng)),
                        3 => format!("remove\t{x}\n"),
                        4 | 5 => format!("move\t{x}\t{y}\t{z}\n"),
                        6 => format!("text\t{x}\tw{round}\n"),
                        7 => format!("attr\t{x}\tdata-on-click\tk\n"),
                        _ => format!("attr\t{x}\tid\t{z}\n"),
                    });
                }
                let effects = parse_effects(&batch).unwrap_or_else(|e| panic!("{batch:?}: {e}"));
                w.apply(effects).unwrap();
                let records = crate::record::to_json_list(&std::mem::take(&mut w.records));
                host.apply(&records);
                // The same tree from the document down.
                let (mut a, mut b) = (String::new(), String::new());
                host.dump(0, &mut a);
                HostDom::from(&w).dump(0, &mut b);
                assert_eq!(a, b, "after {batch:?}");
                // Ids and handlers name nodes of the page only; the page's own parts stay.
                let reachable: std::collections::HashSet<i32> = w.subtree(0).into_iter().collect();
                assert_eq!(reachable.len(), w.nodes.len(), "nodes kept that left the page");
                assert!(w.by_html_id.values().all(|e| reachable.contains(e)));
                assert!(w.html_id.keys().all(|e| reachable.contains(e)));
                assert!(w.handlers.keys().all(|e| reachable.contains(e)));
                for (id, &e) in &w.by_html_id {
                    assert_eq!(w.html_id.get(&e), Some(id));
                }
                for (e, tag) in [(1, "html"), (2, "head"), (3, "style"), (4, "body")] {
                    assert_eq!(w.tag(e), tag);
                }
                assert!(w.nodes[&3].children.is_empty() && w.nodes.get(&8).is_none_or(|f| f.children.iter().all(|c| w.nodes[c].tag.is_none())));
            }
        }
    }

    /// The ids the effects give new nodes end before i32::MAX, as the page DOM's do: a call whose nodes would go past
    /// it is refused whole, nothing applied or recorded. Before, every node past it took i32::MAX: the text replaced
    /// its own element and became its own parent and child.
    #[test]
    fn effects_refuse_nodes_past_the_last_id() {
        let mut w = stub_world();
        w.next_node = i32::MAX - 3;
        w.apply(parse_effects("html\tlist\t<li>a</li>").unwrap()).unwrap();
        assert_eq!(w.nodes[&7].children, vec![i32::MAX - 3]);
        assert_eq!(w.nodes[&(i32::MAX - 3)].children, vec![i32::MAX - 2]);
        w.records.clear();
        let refuse = |w: &mut FrogletWorld, effects: &str| {
            let held = w.nodes.len();
            let e = w.apply(parse_effects(effects).unwrap()).unwrap_err();
            assert!(e.contains("none applied") && e.contains("all the nodes"), "{effects:?}: {e}");
            assert_eq!(w.nodes.len(), held, "{effects:?}");
            assert!(w.records.is_empty(), "{effects:?}");
        };
        // One id is left (i32::MAX - 1): an element and its text, two texts, refused whole.
        for two in ["insert\troot\t\t<b>x</b>", "html\troot\t<i></i><i></i>", "text\troot\ty\ntext\troot\tz", "log\tfine\ninsert\troot\t\t<b>x</b>"] {
            refuse(&mut w, two);
        }
        w.apply(parse_effects("insert\troot\t\t<br>").unwrap()).unwrap();
        assert!(w.nodes.contains_key(&(i32::MAX - 1)) && !w.nodes.contains_key(&i32::MAX));
        w.records.clear();
        // None left.
        refuse(&mut w, "text\troot\ty");
        // What makes no node still goes through.
        w.apply(parse_effects("attr\troot\tdata-x\t1\nremove\tlist").unwrap()).unwrap();
        assert!(!w.nodes.contains_key(&(i32::MAX - 2)));
    }

    #[test]
    fn structure_effects_record_what_the_host_applies() {
        let mut w = stub_world();
        w.apply(parse_effects("html\tlist\t<li id=\"r1\" data-on-click=\"pick\">one</li><li id=\"r2\">two</li>").unwrap()).unwrap();
        let first = 1 << 24;
        assert_eq!(
            w.records_text(),
            format!(
                "{{\"o\":\"text\",\"i\":7,\"x\":\"\"}},{{\"o\":\"insert\",\"p\":7,\"n\":{{\"i\":{first},\"t\":\"li\",\"a\":{{\"id\":\"r1\",\"data-on-click\":\"pick\"}},\"c\":[{{\"i\":{},\"x\":\"one\"}}]}}}},{{\"o\":\"insert\",\"p\":7,\"n\":{{\"i\":{},\"t\":\"li\",\"a\":{{\"id\":\"r2\"}},\"c\":[{{\"i\":{},\"x\":\"two\"}}]}}}}",
                first + 1,
                first + 2,
                first + 3
            )
        );
        assert_eq!(w.handler_for(first + 1, "click"), Some((first, "pick".into())));
        w.records.clear();
        // Moved before its sibling: the whole node sent again, before it.
        w.apply(parse_effects("move\tr2\tlist\tr1").unwrap()).unwrap();
        assert_eq!(w.records_text(), format!("{{\"o\":\"insert\",\"p\":7,\"b\":{first},\"n\":{{\"i\":{},\"t\":\"li\",\"a\":{{\"id\":\"r2\"}},\"c\":[{{\"i\":{},\"x\":\"two\"}}]}}}}", first + 2, first + 3));
        assert_eq!(w.nodes[&7].children, vec![first + 2, first]);
        w.records.clear();
        w.apply(parse_effects("remove\tr1").unwrap()).unwrap();
        assert_eq!(w.records_text(), format!("{{\"o\":\"remove\",\"p\":7,\"i\":{first}}}"));
        assert!(!w.by_html_id.contains_key("r1") && !w.handlers.contains_key(&first) && !w.nodes.contains_key(&(first + 1)));
        w.records.clear();
        // Skipped (a warning each): an unknown id, a child not of that parent, the document's parts, into itself, markup
        // into a textarea or a style, a move of the head.
        for skipped in [
            "html\tnope\t<b></b>",
            "insert\tlist\troot\t<b></b>",
            "remove\tbody",
            "move\tbody\troot\t",
            "move\troot\troot\t",
            "move\tlist\tr2\t",
            "html\tfield\t<b></b>",
            "insert\tfield\t\tx",
            "move\tr2\tfield\t",
            "move\tsheet\troot\t",
        ] {
            w.apply(parse_effects(skipped).unwrap()).unwrap();
            assert_eq!(w.records_text(), "", "{skipped}");
        }
        // A subtree grown deeper than markup may be, by two inserts: not moved (its record would be past the host's
        // JSON depth, the whole batch of records lost); its deepest part is.
        let nest = |id: &str, n: usize| {
            format!("<div id=\"{id}\">{}{}</div>", "<div>".repeat(n - 2), "</div>".repeat(n - 2)).replacen("<div></div>", &format!("<div id=\"{id}-in\"></div>"), 1)
        };
        w.apply(parse_effects(&format!("insert\tlist\t\t{}\ninsert\tdeep-in\t\t{}", nest("deep", 150), nest("deeper", 150))).unwrap()).unwrap();
        w.records.clear();
        w.apply(parse_effects("move\tdeep\troot\t").unwrap()).unwrap();
        assert_eq!(w.records_text(), "");
        w.apply(parse_effects("move\tdeeper\troot\t").unwrap()).unwrap();
        assert!(w.records_text().starts_with("{\"o\":\"insert\",\"p\":5,"), "{}", &w.records_text()[..80.min(w.records_text().len())]);
    }

    #[test]
    fn events_carry_their_detail_and_prevent_says_so() {
        let mut w = stub_world();
        // No handler: no call, nothing prevented.
        assert_eq!(w.event(r#"{"class":"pointer","type":"down","target":6,"init":{"x":10.4,"y":20,"button":0,"shiftKey":true}}"#), Ok(String::new()));
        assert_eq!(w.event(r#"{"class":"text","init":{"data":"a"}}"#), Ok(String::new()));
        assert_eq!(w.stats.skipped, 2);
        w.apply(vec![Effect::Prevent]).unwrap();
        assert!(w.prevented);
        // Each event starts unprevented.
        assert_eq!(w.event(r#"{"class":"keyboard","type":"keydown","target":"active","init":{"key":"a"}}"#), Ok(String::new()));
        assert!(!w.prevented);
        // Nothing focused (no host here to ask): a key goes to the body, as document.activeElement is then, not to the
        // html element above it; the body's handler takes it.
        assert_eq!(w.focused(), Some(4));
        let skipped = w.stats.skipped;
        w.apply(parse_effects("attr\tbody\tdata-on-keydown\tkeys").unwrap()).unwrap();
        assert_eq!(w.handler_for(w.focused().unwrap(), "keydown"), Some((4, "keys".into())));
        let _ = w.event(r#"{"class":"keyboard","type":"keydown","target":"active","init":{"key":"ArrowDown"}}"#);
        assert_eq!(w.stats.skipped, skipped, "the key found the body's handler");
        // A resize, and a release off the page, go to the body too: its handler hears them.
        w.apply(parse_effects("attr\tbody\tdata-on-resize\tsize\nattr\tbody\tdata-on-pointerup\tup").unwrap()).unwrap();
        w.started = true;
        w.resized("[640,480]").unwrap();
        let _ = w.event(r#"{"class":"pointer","type":"up","init":{"x":-5,"y":3,"button":0}}"#);
        assert_eq!(w.stats.skipped, skipped, "the resize and the release found the body's handlers");
    }

    #[test]
    fn focus_reveal_and_scroll_wait_for_the_next_pump() {
        let mut w = stub_world();
        assert_eq!(w.next(), "");
        w.apply(parse_effects("focus\tfield\nreveal\troot\nscroll\tlist\t0\t40\nfocus\tnope").unwrap()).unwrap();
        assert_eq!(w.later, vec![Later::Focus(8), Later::Reveal(5), Later::Scroll(7, 0, 40)]);
        // Due now: the host pumps at its next frame, the batch applied and laid out by then.
        assert_eq!(w.next(), "0.000");
        w.pump(16.0).unwrap();
        assert!(w.later.is_empty());
        assert_eq!(w.next(), "");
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
        remove_folder_link(&link).unwrap();
        std::fs::create_dir_all(site.join("build").join("froglet")).unwrap();
        std::fs::write(site.join("build").join("froglet").join("logic").with_extension(&ext), b"inside").unwrap();
        std::fs::create_dir_all(&link).unwrap();
        let inner = link.join("froglet");
        if folder_link(&inner, &site.join("build").join("froglet")) {
            let e = locate(&site, &logic()).unwrap_err();
            assert!(e.contains("outside the site's .lily/froglet"), "{e}");
            remove_folder_link(&inner).unwrap();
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

    /// A view's page drawn in the window's process is judged by its own link, not by the pages beside it: one without a link
    /// runs no native logic, though the window's own page may.
    #[test]
    fn a_view_s_page_without_a_link_runs_no_logic() {
        let site = scratch("view-page");
        std::fs::create_dir_all(site.join(".lily").join("froglet")).unwrap();
        std::fs::write(library_path(&site, &logic()), b"x").unwrap();
        assert!(locate(&site, &logic()).is_ok(), "the window's own page");
        assert!(crate::electron::with_page(987_654, || locate(&site, &logic())).unwrap_err().contains("web"));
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
