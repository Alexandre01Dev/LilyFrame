//! The bridge used from Rust alone, as FrogLight would: no .NET anywhere.

use super::*;
use std::ffi::CString;

/// A world with the DOM and a host that keeps the console and answers boxes.
struct World {
    js: *mut Lfjs,
    host: Box<HostState>,
}

#[derive(Default)]
struct HostState {
    console: Vec<String>,
    titles: Vec<String>,
    /// How many times the page read the clipboard, and what it asked the host to open.
    clipboard_reads: u32,
    opened: Vec<String>,
    /// A page laid out, by host id: `box` and `layout` answer where each element shows, the window's scroll and the
    /// scroll of the boxes around it counted, as the hosts do. Others get the fixed answers below.
    laid_out: std::collections::HashMap<&'static str, Laid>,
    /// Where the window (`null`) and each box are scrolled, as the host has them.
    scrolled: std::collections::HashMap<String, (f64, f64)>,
}

/// An element of the page laid out: its border box in the document, the box around it that scrolls it, how far it
/// scrolls itself (None: it does not scroll).
#[derive(Clone, Copy)]
struct Laid {
    rect: [f64; 4],
    around: Option<&'static str>,
    scrolls: Option<f64>,
}

impl HostState {
    fn shown(&self, id: &str) -> Option<([f64; 4], Laid)> {
        let laid = *self.laid_out.get(id)?;
        let (mut dx, mut dy) = self.scrolled.get("null").copied().unwrap_or_default();
        let mut around = laid.around;
        while let Some(a) = around {
            let (x, y) = self.scrolled.get(a).copied().unwrap_or_default();
            (dx, dy) = (dx + x, dy + y);
            around = self.laid_out[a].around;
        }
        Some(([laid.rect[0] - dx, laid.rect[1] - dy, laid.rect[2], laid.rect[3]], laid))
    }
}

unsafe extern "C" fn host(user: *mut c_void, js: *mut Lfjs, op: *const c_char, op_length: usize, arg: *const c_char, arg_length: usize) -> c_int {
    let state = unsafe { &mut *(user as *mut HostState) };
    let op = unsafe { std::str::from_utf8(std::slice::from_raw_parts(op as *const u8, op_length)).unwrap() };
    let arg = unsafe { std::str::from_utf8(std::slice::from_raw_parts(arg as *const u8, arg_length)).unwrap() };
    let answer = match op {
        "console" => {
            state.console.push(arg.to_string());
            None
        }
        "title" => {
            state.titles.push(arg.to_string());
            None
        }
        "clipboard.read" => {
            state.clipboard_reads += 1;
            Some("secret".to_string())
        }
        "open" => {
            state.opened.push(arg.to_string());
            None
        }
        "box" if state.laid_out.contains_key(arg) => {
            let ([x, y, w, h], _) = state.shown(arg).unwrap();
            Some(format!("[{x},{y},{w},{h}]"))
        }
        // Its overflow as its style computes it (the core's number): auto for a box that scrolls, visible for the others.
        "overflow" if state.laid_out.contains_key(arg) => Some(if state.laid_out[arg].scrolls.is_some() { "3" } else { "0" }.to_string()),
        "layout" if state.laid_out.contains_key(arg) => {
            let ([x, y, w, h], laid) = state.shown(arg).unwrap();
            let (sx, sy) = state.scrolled.get(arg).copied().unwrap_or_default();
            let max = laid.scrolls.unwrap_or(0.0);
            Some(format!("[{x},{y},{w},{h},{},0,0,0,0,0,0,0,0,0,0,0,0,{w},{h},{w},{},{sx},{sy},-1,{},{}]", laid.scrolls.is_some() as u8, h + max, laid.rect[0], laid.rect[1]))
        }
        // #outer (host id 7) a box 60 px tall that scrolls, #go (8) below its bottom in the layout; others anywhere.
        "box" => Some(match arg { "7" => "[0,100,200,60]", "8" => "[10,180,30,20]", _ => "[10,20,30,40]" }.to_string()),
        "layout" => (arg == "7").then(|| "[0,100,200,60,1,0,0,0,0,0,0,0,0,0,0,0,0,200,60,200,300,0,0,-1,0,100]".to_string()),
        // A scroll asked by a script: where it got, the window clamped at 1000, a box at how far it scrolls (50 for one
        // not laid out); kept.
        "scroll" => {
            let v: Vec<&str> = arg.trim_matches(['[', ']']).split(',').collect();
            let max = if v[0] == "null" { 1000.0 } else { state.laid_out.get(v[0]).and_then(|l| l.scrolls).unwrap_or(50.0) };
            let (x, y) = (v[1].parse::<f64>().unwrap().clamp(0.0, max), v[2].parse::<f64>().unwrap().clamp(0.0, max));
            state.scrolled.insert(v[0].to_string(), (x, y));
            Some(format!("[{x},{y}]"))
        }
        "script.load" => match arg {
            "lib.js" => Some("var fromFile = 'loaded';".to_string()),
            "countUp.umd.js" => Some(include_str!("../tests/npm/countup.js-2.10.1/countUp.umd.js").to_string()),
            // A host that gave the world this script's envelope answers its marker instead of its source.
            "marked.js" => Some(format!("\0lfjsbc:{:016x}", unsafe { lfjs_source_hash(MARKED.as_ptr().cast(), MARKED.len()) })),
            "unmarked.js" => Some(format!("\0lfjsbc:{:016x}", 0x1234u64)),
            "/lib/counter.js" | "/C:/site/lib/counter.js" => Some(COUNTER_MODULE.to_string()),
            "/lib/app.js" | "/C:/site/lib/app.js" => Some(APP_MODULE.to_string()),
            _ => None,
        },
        _ => None,
    };
    if let Some(text) = answer {
        unsafe { lfjs_result(js, text.as_ptr().cast(), text.len()) };
    }
    0
}

/// The code cache of this test process (src/code_cache.rs): a folder of its own, never the user's.
pub(crate) fn test_code_cache() -> std::path::PathBuf {
    static DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("lfjs-tests-code-cache-{}", std::process::id()));
        // SAFETY: set once, before this process's first world (every test makes its worlds through World::new).
        unsafe { std::env::set_var("LFJS_CODE_CACHE", &dir) };
        dir
    })
    .clone()
}

impl World {
    fn new() -> World {
        test_code_cache();
        let mut state = Box::new(HostState::default());
        let user = (&mut *state) as *mut HostState as *mut c_void;
        let js = unsafe { lfjs_new(Some(host), user, 64 << 20, 1 << 20, LFJS_DOM) };
        assert!(!js.is_null(), "the DOM did not start");
        unsafe { lfjs_set_budget(js, 2000) };
        World { js, host: state }
    }

    fn call(&self, name: &str, arg: &str) -> String {
        let name = CString::new(name).unwrap();
        let status = unsafe { lfjs_call(self.js, name.as_ptr(), arg.as_ptr().cast(), arg.len()) };
        unsafe { lfjs_run_jobs(self.js) };
        assert_eq!(status, LFJS_OK, "{}", self.error());
        self.text()
    }

    fn eval(&self, code: &str) -> String {
        let status = unsafe { lfjs_eval(self.js, code.as_ptr().cast(), code.len(), c"test.js".as_ptr(), 0) };
        unsafe { lfjs_run_jobs(self.js) };
        assert_eq!(status, LFJS_OK, "{}", self.error());
        self.text()
    }

    /// The user scrolled the window (`null`) and boxes (by host id): the host has them there, and reports it.
    fn scroll(&mut self, report: &[(&str, f64, f64)]) {
        for &(id, x, y) in report {
            self.host.scrolled.insert(id.to_string(), (x, y));
        }
        let list: Vec<String> = report.iter().map(|(id, x, y)| format!("[{id},{x},{y}]")).collect();
        self.call("__lily_scrolled", &format!("[{}]", list.join(",")));
    }

    fn text(&self) -> String {
        let mut length = 0usize;
        let p = unsafe { lfjs_text(self.js, &mut length) };
        unsafe { std::str::from_utf8(std::slice::from_raw_parts(p as *const u8, length)).unwrap().to_string() }
    }

    fn error(&self) -> String {
        let mut length = 0usize;
        let p = unsafe { lfjs_error(self.js, &mut length) };
        unsafe { std::str::from_utf8(std::slice::from_raw_parts(p as *const u8, length)).unwrap().to_string() }
    }
}

impl Drop for World {
    fn drop(&mut self) {
        unsafe { lfjs_free(self.js) };
    }
}

const PAGE: &str = r##"{"href":"file:///site/page.html","name":"frame","viewport":[400,300,1],"document":{"i":0,"t":"#document","c":[
 {"i":1,"t":"html","a":{},"c":[
  {"i":2,"t":"head","a":{},"c":[]},
  {"i":3,"t":"body","a":{},"c":[
   {"i":4,"t":"script","a":{},"r":"var early = document.getElementById('label');"},
   {"i":5,"t":"p","a":{"id":"label","class":"a b"},"c":[{"i":6,"x":"Clicks none"}]},
   {"i":7,"t":"div","a":{"id":"outer","onclick":"log.push('inline ' + event.target.id)"},"c":[
     {"i":8,"t":"button","a":{"id":"go"},"c":[{"i":9,"x":"Go "},{"i":10,"t":"b","a":{"id":"bold"},"c":[{"i":11,"x":"now"}]}]}]},
   {"i":12,"t":"script","a":{"src":"lib.js"},"r":""},
   {"i":13,"t":"script","a":{},"r":"var late = document.getElementById('label'); var log = []; late.textContent = 'Clicks zero';\ndocument.getElementById('go').addEventListener('click', e => log.push('go ' + e.eventPhase));\ndocument.body.addEventListener('click', () => log.push('body'), true);\nwindow.addEventListener('click', () => log.push('window'));\nlet shared = 1;"},
   {"i":14,"t":"script","a":{},"r":"shared++; console.log('ready', document.readyState, shared, fromFile);"}
  ]}]}]}}"##;

/// What the engine's version starts with, and what its envelopes' engine field does.
#[cfg(not(any(feature = "bellard", feature = "v8")))]
const ENGINE: (&str, &[u8]) = ("0.18", b"0.18.0");
#[cfg(feature = "bellard")]
const ENGINE: (&str, &[u8]) = ("bellard 2026-06-04", b"b2026-");
#[cfg(feature = "v8")]
const ENGINE: (&str, &[u8]) = ("v8 ", b"");

#[test]
fn the_abi_is_versioned_and_the_dom_is_embedded() {
    assert_eq!(lfjs_abi_version(), LFJS_ABI_VERSION);
    let mut length = 0usize;
    let p = unsafe { lfjs_dom_source(&mut length) };
    assert!(!p.is_null() && length > 10_000);
    let version = unsafe { std::ffi::CStr::from_ptr(lfjs_engine_version()) };
    assert!(version.to_str().unwrap().starts_with(ENGINE.0), "{version:?}");
}

#[test]
fn navigator_says_the_machine_the_bridge_runs_on() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    let (agent, platform) = (w.eval("navigator.userAgent"), w.eval("navigator.platform"));
    if cfg!(target_os = "macos") {
        // VS Code and other pages pick their fonts (-apple-system) and keys (Cmd) by it.
        assert!(agent.starts_with("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36"), "{agent}");
        assert_eq!(platform, "MacIntel");
    } else {
        assert!(agent.starts_with("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36"), "{agent}");
        assert_eq!(platform, "Win32");
    }
    assert_eq!(w.eval("navigator.appVersion"), agent.trim_start_matches("Mozilla/").split(" AppleWebKit").next().unwrap());
}

#[test]
fn scripts_run_in_order_each_seeing_the_elements_before_it_and_their_changes_come_back() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    assert_eq!(w.eval("String(early)"), "null");
    assert_eq!(w.eval("late.tagName"), "P");
    // Top-level declarations are shared between scripts, as in a browser; a script file comes from the host.
    assert_eq!(w.host.console, ["[\"log\",\"ready loading 2 loaded\"]"]);
    let changes = w.call("__lily_mutations", "");
    assert!(changes.starts_with("[{\"o\":\"text\",\"i\":5,\"t\":-"), "{changes}");
    assert!(changes.contains("\"x\":\"Clicks zero\""));
    assert_eq!(w.call("__lily_mutations", ""), "[]");
}

#[test]
fn a_click_bubbles_through_capture_target_inline_handler_and_window() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    let prevented = w.call("__lily_event", r#"{"target":10,"type":"click","class":"mouse","init":{"clientX":5,"clientY":6}}"#);
    assert_eq!(prevented, "");
    assert_eq!(w.eval("log.join()"), "body,go 3,inline bold,window");
    w.eval("document.getElementById('go').onclick = e => e.preventDefault()");
    assert_eq!(w.call("__lily_event", r#"{"target":10,"type":"click","class":"mouse"}"#), "prevented");
}

#[test]
fn the_hosts_css_animation_and_transition_events_are_animation_and_transition_events() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval("var css = []; document.body.addEventListener('animationend', e => css.push([e.constructor.name, e.type, e.animationName, e.elapsedTime, e.bubbles, e.cancelable, e.composed].join()));
        document.body.addEventListener('transitionend', e => css.push([e.constructor.name, e.propertyName, e.elapsedTime, e.target.id, e.eventPhase].join()))");
    w.call("__lily_event", r#"{"target":10,"type":"animationend","class":"animation","cancelable":false,"init":{"animationName":"spin","elapsedTime":1.5,"pseudoElement":""}}"#);
    w.call("__lily_event", r#"{"target":10,"type":"transitionend","class":"transition","cancelable":false,"init":{"propertyName":"opacity","elapsedTime":0.2,"pseudoElement":""}}"#);
    assert_eq!(w.eval("css.join(' | ')"), "AnimationEvent,animationend,spin,1.5,true,false,false | TransitionEvent,opacity,0.2,bold,3");
}

#[test]
fn timers_run_on_the_hosts_clock_and_tree_changes_are_recorded() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.call("__lily_mutations", "");
    w.eval("var ticks = 0; var id = setInterval(() => { if (++ticks === 3) clearInterval(id); }, 10);
            setTimeout(() => { const li = document.createElement('li'); li.className = 'new'; li.textContent = 'Item';
                               document.body.appendChild(li); li.setAttribute('data-x', '1'); }, 25);
            requestAnimationFrame(t => console.log('frame at', t)); // 16 ms in, at the page's time of 17");
    assert_eq!(w.call("__lily_pump", "0"), "10");
    // The interval runs again 10 ms after it ran (at 16: 26); the timeout is due at 25.
    assert_eq!(w.call("__lily_pump", "16"), "25");
    // A late pump runs an interval once, then 10 ms later (no burst of the turns it missed).
    assert_eq!(w.call("__lily_pump", "100"), "110");
    assert_eq!(w.eval("ticks"), "2");
    assert_eq!(w.call("__lily_pump", "110"), "");
    assert_eq!(w.eval("ticks"), "3");
    assert!(w.host.console.iter().any(|m| m.contains("frame at 17")), "{:?}", w.host.console);
    let changes = w.call("__lily_mutations", "");
    assert!(changes.contains(r#"{"o":"insert","p":3,"b":null,"n":{"i":-"#), "{changes}");
    assert!(changes.contains(r#""t":"li","a":{"class":"new"},"c":[{"i":-"#), "{changes}");
    assert!(changes.contains(r#"{"o":"attr","i":-"#) && changes.contains(r#""n":"data-x","v":"1"}"#), "{changes}");
}

#[test]
fn a_big_script_compiled_once_runs_from_the_code_cache_in_the_next_world() {
    // A script past the cache's threshold: a function per line, their sum.
    let mut source = String::from("var total = 0;\n");
    for i in 0..1200 {
        source.push_str(&format!("function cached{i}(x) {{ return x + {i}; }} total += cached{i}(1);\n"));
    }
    source.push_str("String(total)");
    assert!(source.len() >= crate::code_cache::MIN_SOURCE);
    let first = World::new();
    assert_eq!(first.eval(&source), "720600");
    // (V8 writes its cache some seconds after the compile, or as the world ends; QuickJS as it compiles.)
    drop(first);
    let suffix = format!("-{:016x}-{}-s.bin", crate::code_cache::fnv1a(source.as_bytes()), source.len());
    let written: Vec<_> = std::fs::read_dir(test_code_cache())
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().ends_with(&suffix))
        .collect();
    assert_eq!(written.len(), 1, "the script's cache file in {:?}", test_code_cache());
    let second = World::new();
    let before = unsafe { lfjs_bytecode_hits(second.js) };
    assert_eq!(second.eval(&source), "720600");
    assert_eq!(unsafe { lfjs_bytecode_hits(second.js) }, before + 1, "the second world compiled it again");
    drop(second);
    // A damaged file (one byte of its compiled code changed): refused by its seal, the script compiled from its source
    // and its file written again, which the next world reads.
    let file = written[0].path();
    let mut bytes = std::fs::read(&file).unwrap();
    let middle = bytes.len() / 3;
    bytes[middle] ^= 0x5a;
    std::fs::write(&file, &bytes).unwrap();
    let third = World::new();
    let before = unsafe { lfjs_bytecode_hits(third.js) };
    assert_eq!(third.eval(&source), "720600");
    assert_eq!(unsafe { lfjs_bytecode_hits(third.js) }, before, "the damaged file was used");
    drop(third);
    assert!(std::fs::read(&file).is_ok_and(|b| b != bytes), "the file was not written again");
    let fourth = World::new();
    let before = unsafe { lfjs_bytecode_hits(fourth.js) };
    assert_eq!(fourth.eval(&source), "720600");
    assert_eq!(unsafe { lfjs_bytecode_hits(fourth.js) }, before + 1, "the file written again was not used");
    drop(fourth);
    let _ = std::fs::remove_file(file);
}

/// The cache files of a source in the tests' cache folder (its FNV, length and kind in their names).
fn cache_files_of(source: &str, module: bool) -> Vec<std::path::PathBuf> {
    let suffix = format!("-{:016x}-{}-{}.bin", crate::code_cache::fnv1a(source.as_bytes()), source.len(), if module { 'm' } else { 's' });
    // (No folder yet: nothing written.)
    let Ok(entries) = std::fs::read_dir(test_code_cache()) else { return Vec::new() };
    entries.filter_map(|e| e.ok()).filter(|e| e.file_name().to_string_lossy().ends_with(&suffix)).map(|e| e.path()).collect()
}

#[cfg(not(feature = "v8"))]
#[test]
fn a_cached_script_never_runs_in_place_of_another_with_the_same_fnv() {
    // Two sources of 16 456 bytes with one FNV-1a 64 (d7ca538cbec20857), found in 42 s by the audit of 2026-11-25: the
    // envelopes and the cache files' names know a source by that hash, so they share one file name.
    let attacker = include_str!("testdata/fnv-collision-attacker.js");
    let victim = include_str!("testdata/fnv-collision-victim.js");
    assert_ne!(attacker, victim);
    assert_eq!(crate::code_cache::fnv1a(attacker.as_bytes()), crate::code_cache::fnv1a(victim.as_bytes()), "the fixtures changed (line ends?)");
    assert_eq!(attacker.len(), victim.len());
    let first = World::new();
    assert_eq!(first.eval(attacker), "attacker");
    drop(first);
    assert_eq!(cache_files_of(attacker, false).len(), 1);
    // The next world reads the attacker's script from the cache, then runs the victim's: its own, compiled (the file's
    // seal is for the other source), never the bytecode just read under the same hash.
    let second = World::new();
    let before = unsafe { lfjs_bytecode_hits(second.js) };
    assert_eq!(second.eval(attacker), "attacker");
    assert_eq!(unsafe { lfjs_bytecode_hits(second.js) }, before + 1, "the attacker's script was not read from the cache");
    assert_eq!(second.eval(victim), "victim__");
    assert_eq!(second.eval(attacker), "attacker");
    drop(second);
    for f in cache_files_of(victim, false) {
        let _ = std::fs::remove_file(f);
    }
}

#[cfg(not(feature = "v8"))]
#[test]
fn a_cache_file_whose_envelope_holds_is_refused_sealed_wrong_and_compiled_again_when_its_bytecode_does_not_read() {
    let mut source = String::from("var total = 0;\n");
    for i in 0..1300 {
        source.push_str(&format!("function resealed{i}(x) {{ return x * 2 + {i}; }} total += resealed{i}(1);\n"));
    }
    source.push_str("String(total)");
    let expected = (0..1300).map(|i| 2 + i).sum::<i64>().to_string();
    let first = World::new();
    assert_eq!(first.eval(&source), expected);
    drop(first);
    let files = cache_files_of(&source, false);
    assert_eq!(files.len(), 1);
    let file = &files[0];
    let engine = crate::code_cache::testing::engine();
    let envelope = crate::code_cache::testing::payload(file, engine, false, source.as_bytes()).expect("the file's seal");
    // The envelope as lilyjs.c writes it: magic (8), flags (4), engine (16), the source's FNV (8, at 28), the bytecode's
    // FNV (8, at 36), its length (4, at 44), the bytecode (at 48), whose first byte is its format's version. Changed,
    // with the bytecode's FNV made again: an envelope that opens over bytecode QuickJS refuses as it starts reading it.
    let mut broken = envelope.clone();
    broken[48] ^= 0xff;
    let fnv = crate::code_cache::fnv1a(&broken[48..]);
    broken[36..44].copy_from_slice(&fnv.to_le_bytes());
    let key = crate::code_cache::testing::key(&test_code_cache());
    let run = |label: &str| {
        let w = World::new();
        let before = unsafe { lfjs_bytecode_hits(w.js) };
        assert_eq!(w.eval(&source), expected, "{label}");
        assert_eq!(unsafe { lfjs_bytecode_hits(w.js) }, before, "{label}: the file was used");
        drop(w);
        let again = crate::code_cache::testing::payload(file, engine, false, source.as_bytes());
        assert!(again.is_some_and(|e| e != broken), "{label}: the file was not written again from the source");
    };
    // Sealed with another key (one planted, another user's): its seal refuses it before QuickJS sees a byte of it.
    let mut other = key;
    other[0] ^= 1;
    crate::code_cache::testing::reseal(file, engine, false, source.as_bytes(), &broken, &other);
    run("sealed with another key");
    // Sealed with this folder's own key (its seal holds): QuickJS refuses the bytecode, the script is compiled from its
    // source, and its file written again.
    crate::code_cache::testing::reseal(file, engine, false, source.as_bytes(), &broken, &key);
    run("sealed right, its bytecode broken");
    let w = World::new();
    let before = unsafe { lfjs_bytecode_hits(w.js) };
    assert_eq!(w.eval(&source), expected);
    assert_eq!(unsafe { lfjs_bytecode_hits(w.js) }, before + 1, "the file written again was not used");
    drop(w);
    let _ = std::fs::remove_file(file);
}

#[test]
fn a_page_s_inline_scripts_and_timers_strings_get_no_cache_file() {
    let mut source = String::from("var made = 0;\n");
    for i in 0..1200 {
        source.push_str(&format!("made += {i};\n"));
    }
    source.push_str("String(made)");
    let w = World::new();
    let status = unsafe { lfjs_eval(w.js, source.as_ptr().cast(), source.len(), c"file:///site/index.html (inline script)".as_ptr(), 0) };
    assert_eq!(status, LFJS_OK, "{}", w.error());
    drop(w);
    assert!(cache_files_of(&source, false).is_empty(), "an inline script was written to the cache");
}

#[test]
fn a_pump_gives_the_host_its_turn_after_its_slice_and_an_idle_callbacks_time_runs_out() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    // Three tasks of 60 ms each (window.postMessage: how VS Code yields to the browser): each is past the 50 ms slice
    // alone, by the clock the pump reads too, so every pump runs one and says it is due again at once while some are
    // left (the host draws a frame between them), whatever Date.now's step (15.6 ms on Windows) or a preemption adds.
    // (Tasks shorter than the slice made the count per pump depend on the machine's load.)
    w.eval(
        "var ran = []; addEventListener('message', (e) => { const end = Date.now() + 60; while (Date.now() < end) {} ran.push(e.data); });
         postMessage(1, '*'); postMessage(2, '*'); postMessage(3, '*');",
    );
    assert_eq!(w.call("__lily_pump", "5"), "5");
    assert_eq!(w.eval("ran.join()"), "1");
    assert_eq!(w.call("__lily_pump", "5"), "5");
    assert_eq!(w.eval("ran.join()"), "1,2");
    assert_eq!(w.call("__lily_pump", "5"), "");
    assert_eq!(w.eval("ran.join()"), "1,2,3");
    // An idle callback's time remaining is at most its 10 ms period and falls to 0 once that much real time has passed
    // (a loop working while it lasts stops, and asks again). Bounds only: a clock step between the period's start and the
    // first question may already have used it up.
    w.eval(
        "var left = []; requestIdleCallback((d) => { const first = d.timeRemaining(); left.push(first >= 0 && first <= 10);
                                                    const end = Date.now() + 15; while (Date.now() < end) {} left.push(d.timeRemaining()); });",
    );
    w.call("__lily_pump", "10");
    assert_eq!(w.eval("left.join()"), "true,0");
}

#[test]
fn selectors_html_classes_and_styles() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    assert_eq!(w.eval("document.querySelectorAll('body > div#outer button:first-child b, p.a.b').length"), "2");
    assert_eq!(w.eval("document.querySelector('[onclick*=inline] > :nth-child(1)').id"), "go");
    assert_eq!(w.eval("document.querySelector('p:not(.c)').matches('.b')"), "true");
    assert_eq!(w.eval("try { document.querySelector('##') } catch (e) { e.name }"), "SyntaxError");
    w.eval("const p = document.getElementById('label'); p.classList.add('c'); p.classList.remove('a'); p.style.backgroundColor = 'red';");
    assert_eq!(w.eval("p.getAttribute('class') + '|' + p.getAttribute('style')"), "b c|background-color: red;"); // as Edge writes it
    w.eval("document.getElementById('outer').innerHTML = '<ul><li>1</li><li class=\"x\">2 &amp; 3</li></ul><br>'");
    assert_eq!(w.eval("document.getElementById('outer').innerHTML"), "<ul><li>1</li><li class=\"x\">2 &amp; 3</li></ul><br>");
    assert_eq!(w.eval("document.querySelector('li.x').textContent"), "2 & 3");
    assert_eq!(w.eval("document.getElementById('label').getBoundingClientRect().width"), "30");
}

#[test]
fn an_endless_script_is_stopped_and_the_world_goes_on() {
    let w = World::new();
    unsafe { lfjs_set_budget(w.js, 50) };
    let code = "for (;;) {}";
    let status = unsafe { lfjs_eval(w.js, code.as_ptr().cast(), code.len(), c"loop.js".as_ptr(), 0) };
    assert_eq!(status, LFJS_INTERRUPTED);
    assert_eq!(w.eval("1 + 1"), "2");
}

#[test]
fn a_real_npm_library_counts_up_in_the_emulated_dom() {
    // countup.js 2.10.1 (MIT, no dependency): getElementById, innerHTML, tagName, requestAnimationFrame.
    const COUNTER: &str = r##"{"href":"file:///site/count.html","document":{"i":0,"t":"#document","c":[
     {"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[
      {"i":3,"t":"span","a":{"id":"n"},"c":[{"i":4,"x":"0"}]},
      {"i":5,"t":"script","a":{"src":"countUp.umd.js"},"r":""},
      {"i":6,"t":"script","a":{},"r":"var counter = new countUp.CountUp('n', 1234, { duration: 1 }); counter.start(() => console.log('done', document.getElementById('n').textContent));"}
     ]}]}]}}"##;
    let w = World::new();
    w.call("__lily_load", COUNTER);
    w.call("__lily_run", "");
    assert_eq!(w.eval("typeof countUp.CountUp"), "function");
    // A frame every 16 ms, on the host's clock, until no timer is left.
    let mut now = 0;
    let mut frames = 0;
    while !w.call("__lily_pump", &now.to_string()).is_empty() && frames < 200 {
        now += 16;
        frames += 1;
    }
    assert_eq!(w.eval("document.getElementById('n').textContent"), "1,234");
    assert!(w.host.console.iter().any(|m| m.contains("done 1,234")), "{:?}", w.host.console);
    assert!((60..=70).contains(&frames), "{frames} frames");
    // What the host gets: the span's content replaced, frame after frame, ending with 1,234.
    let changes = w.call("__lily_mutations", "");
    assert!(changes.contains(r#"{"o":"remove","p":3,"i":4}"#), "{changes}");
    assert!(changes.ends_with(r#""x":"1,234"}}]"#), "{}", &changes[changes.len() - 120..]);
}

const COUNTUP: &str = include_str!("../tests/npm/countup.js-2.10.1/countUp.umd.js");

/// A script's bytecode envelope, compiled in a world of its own (as a build does).
// QuickJS's bytecode envelopes (V8 has none)
#[cfg(not(feature = "v8"))]
fn compile(code: &str, flags: u32) -> Vec<u8> {
    let w = World::new();
    let status = unsafe { lfjs_compile_to_bytecode(w.js, code.as_ptr().cast(), code.len(), c"lib.js".as_ptr(), flags) };
    assert_eq!(status, LFJS_OK, "{}", w.error());
    let mut length = 0usize;
    let p = unsafe { lfjs_text(w.js, &mut length) };
    unsafe { std::slice::from_raw_parts(p as *const u8, length).to_vec() }
}

// QuickJS's bytecode envelopes (V8 has none)
#[cfg(not(feature = "v8"))]
#[test]
fn a_pages_script_runs_from_its_bytecode_instead_of_its_source() {
    let envelope = compile(COUNTUP, LFJS_BYTECODE_STRIP);
    assert_eq!(&envelope[..8], b"LFJSBC\0\x01");
    assert_eq!(&envelope[12..12 + ENGINE.1.len()], ENGINE.1);
    assert_eq!(u64::from_le_bytes(envelope[28..36].try_into().unwrap()), unsafe { lfjs_source_hash(COUNTUP.as_ptr().cast(), COUNTUP.len()) });
    // The same page as the countup test, its library given as bytecode: the source is still read (it names the
    // bytecode), never parsed.
    let w = World::new();
    assert_eq!(unsafe { lfjs_load_bytecode(w.js, envelope.as_ptr(), envelope.len()) }, LFJS_OK);
    const COUNTER: &str = r##"{"href":"file:///site/count.html","document":{"i":0,"t":"#document","c":[
     {"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[
      {"i":3,"t":"span","a":{"id":"n"},"c":[{"i":4,"x":"0"}]},
      {"i":5,"t":"script","a":{"src":"countUp.umd.js"},"r":""},
      {"i":6,"t":"script","a":{},"r":"new countUp.CountUp('n', 1234, { duration: 1 }).start();"}
     ]}]}]}}"##;
    w.call("__lily_load", COUNTER);
    w.call("__lily_run", "");
    assert_eq!(unsafe { lfjs_bytecode_hits(w.js) }, 1);
    let mut now = 0;
    while !w.call("__lily_pump", &now.to_string()).is_empty() && now < 4000 {
        now += 16;
    }
    assert_eq!(w.eval("document.getElementById('n').textContent"), "1,234");
    // Stripped: no source text to show.
    assert!(!w.eval("String(countUp.CountUp)").contains("formattingFn"));
}

// QuickJS's bytecode envelopes (V8 has none)
#[cfg(not(feature = "v8"))]
#[test]
fn bytecode_of_another_quickjs_damaged_or_of_another_source_is_not_used() {
    let envelope = compile("var answer = 42;", 0);
    let w = World::new();
    let mut other_engine = envelope.clone();
    other_engine[16] = b'9';
    assert_eq!(unsafe { lfjs_load_bytecode(w.js, other_engine.as_ptr(), other_engine.len()) }, LFJS_BAD_BYTECODE);
    let mut damaged = envelope.clone();
    let last = damaged.len() - 1;
    damaged[last] ^= 0x55;
    assert_eq!(unsafe { lfjs_load_bytecode(w.js, damaged.as_ptr(), damaged.len()) }, LFJS_BAD_BYTECODE);
    assert_eq!(unsafe { lfjs_run_bytecode(w.js, b"not an envelope".as_ptr(), 15) }, LFJS_BAD_BYTECODE);
    // Given, but the page's script changed since: its source runs.
    assert_eq!(unsafe { lfjs_load_bytecode(w.js, envelope.as_ptr(), envelope.len()) }, LFJS_OK);
    assert_eq!(w.eval("var answer = 43; answer"), "43");
    assert_eq!(unsafe { lfjs_bytecode_hits(w.js) }, 0);
    assert_eq!(w.eval("var answer = 42;"), "");
    assert_eq!(unsafe { lfjs_bytecode_hits(w.js) }, 1);
    assert_eq!(w.eval("answer"), "42");
}

// QuickJS's bytecode envelopes (V8 has none)
#[cfg(not(feature = "v8"))]
#[test]
fn a_modules_bytecode_runs_and_a_script_keeps_its_debug_information_unless_stripped() {
    let module = compile("export const x = 20; globalThis.fromModule = x * 2 + 2;", LFJS_BYTECODE_MODULE | LFJS_BYTECODE_STRIP);
    let w = World::new();
    assert_eq!(unsafe { lfjs_run_bytecode(w.js, module.as_ptr(), module.len()) }, LFJS_OK, "{}", w.error());
    assert_eq!(w.eval("fromModule"), "42");
    let kept = compile("function named() { return 'body text'; }", 0);
    let stripped = compile("function named() { return 'body text'; }", LFJS_BYTECODE_STRIP);
    assert!(stripped.len() < kept.len(), "{} vs {}", stripped.len(), kept.len());
    assert_eq!(unsafe { lfjs_run_bytecode(w.js, kept.as_ptr(), kept.len()) }, LFJS_OK);
    assert!(w.eval("String(named)").contains("body text"));
}

const COUNTER_MODULE: &str = "globalThis.counterRuns = (globalThis.counterRuns || 0) + 1; export let count = 0; export const add = () => ++count;";
const APP_MODULE: &str = "import { add, count } from './counter.js'; add(); add(); export const shown = () => count + ' ' + import.meta.url;";

// QuickJS's bytecode envelopes (V8 has none)
#[cfg(not(feature = "v8"))]
#[test]
fn modules_of_the_site_run_from_their_bytecode_once_each_with_their_imports() {
    // An inline module imports the site's /lib/app.js, which imports ./counter.js: as a build names them (their path in
    // the site), their bytecode serves; the counter module is evaluated once although two modules import it.
    let compile_module = |code: &str, name: &std::ffi::CStr| {
        let w = World::new();
        let status = unsafe { lfjs_compile_to_bytecode(w.js, code.as_ptr().cast(), code.len(), name.as_ptr(), LFJS_BYTECODE_STRIP | LFJS_BYTECODE_MODULE) };
        assert_eq!(status, LFJS_OK, "{}", w.error());
        let mut length = 0usize;
        let p = unsafe { lfjs_text(w.js, &mut length) };
        unsafe { std::slice::from_raw_parts(p as *const u8, length).to_vec() }
    };
    let counter = compile_module(COUNTER_MODULE, c"/lib/counter.js");
    let app = compile_module(APP_MODULE, c"/lib/app.js");
    let w = World::new();
    for e in [&counter, &app] {
        assert_eq!(unsafe { lfjs_load_bytecode(w.js, e.as_ptr(), e.len()) }, LFJS_OK);
    }
    const PAGE_WITH_MODULES: &str = r##"{"href":"file:///site/m.html","document":{"i":0,"t":"#document","c":[
     {"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[
      {"i":3,"t":"script","a":{"type":"module"},"r":"import { shown } from '/lib/app.js'; import { add } from '/lib/counter.js'; add(); globalThis.result = shown();"}
     ]}]}]}}"##;
    w.call("__lily_load", PAGE_WITH_MODULES);
    w.call("__lily_run", "");
    assert_eq!(w.eval("typeof result"), "string", "{:?}", w.host.console);
    assert_eq!(w.eval("result"), "3 file:///lib/app.js");
    assert_eq!(w.eval("counterRuns"), "1");
    assert_eq!(unsafe { lfjs_bytecode_hits(w.js) }, 2);
}

const MARKED: &str = "globalThis.fromMarked = (function () { return 7 * 6; })();";

// QuickJS's bytecode envelopes (V8 has none)
#[cfg(not(feature = "v8"))]
#[test]
fn a_host_answers_a_scripts_marker_instead_of_its_source_when_it_gave_its_bytecode() {
    // The 21.7 MB of VS Code's workbench need not cross the host, the DOM and QuickJS as text when its envelope is given:
    // the host answers "\0lfjsbc:" and the source's hash; a marker whose bytecode was not given is an error, not code.
    let envelope = compile(MARKED, LFJS_BYTECODE_STRIP);
    let w = World::new();
    assert_eq!(unsafe { lfjs_load_bytecode(w.js, envelope.as_ptr(), envelope.len()) }, LFJS_OK);
    const PAGE: &str = r##"{"href":"file:///site/marked.html","document":{"i":0,"t":"#document","c":[
     {"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[
      {"i":3,"t":"script","a":{"src":"marked.js"},"r":""},
      {"i":4,"t":"script","a":{"src":"unmarked.js"},"r":""}
     ]}]}]}}"##;
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    assert_eq!(w.eval("fromMarked"), "42", "{:?}", w.host.console);
    assert_eq!(unsafe { lfjs_bytecode_hits(w.js) }, 1);
    assert!(w.host.console.iter().any(|m| m.contains("the bytecode of") && m.contains("was not given")), "{:?}", w.host.console);
}

// quickjs-ng's alone: envelopes by file, functions read on their first call, a module read under another name.
#[cfg(not(any(feature = "bellard", feature = "v8")))]
#[test]
fn an_envelope_mapped_from_its_file_reads_each_functions_body_on_its_first_call() {
    // Functions under the script's own are read when first called (or when anything needs their body: toString), from
    // the envelope mapped from its file; one never called is never read.
    const SCRIPT: &str = "function outer(n) { function inner() { return n * 2; } return inner; }\n\
        function never() { return 'never read'; }\n\
        function named() { return 'body text'; }\n\
        globalThis.v = outer(21)();";
    let dir = std::env::temp_dir().join(format!("lfjs-mapped-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (flags, file) in [(LFJS_BYTECODE_STRIP, "stripped.lfjsbc"), (0, "kept.lfjsbc")] {
        let envelope = compile(SCRIPT, flags);
        let path = dir.join(file);
        std::fs::write(&path, &envelope).unwrap();
        let w = World::new();
        let c = CString::new(path.to_str().unwrap()).unwrap();
        assert_eq!(unsafe { lfjs_load_bytecode_file(w.js, c.as_ptr()) }, LFJS_OK);
        assert_eq!(w.eval(SCRIPT), "42", "{}", w.error());
        assert_eq!(unsafe { lfjs_bytecode_hits(w.js) }, 1);
        assert_eq!(w.eval("v"), "42");
        assert_eq!(w.eval("outer(5)()"), "10");
        if flags == 0 {
            assert!(w.eval("String(named)").contains("body text"));
        }
        assert_eq!(w.eval("typeof never"), "function");
        drop(w);
    }
    let missing = CString::new(dir.join("missing.lfjsbc").to_str().unwrap()).unwrap();
    let w = World::new();
    assert_eq!(unsafe { lfjs_load_bytecode_file(w.js, missing.as_ptr()) }, LFJS_BAD_BYTECODE);
    drop(w);
    std::fs::remove_dir_all(&dir).ok();
}

#[cfg(not(any(feature = "bellard", feature = "v8")))]
#[test]
fn a_desktop_hosts_modules_run_from_bytecode_built_under_the_sites_paths() {
    // The build names a site's modules by their path in the site (/lib/app.js); a desktop host's page is a file
    // (file:///C:/site/m.html), so it loads them under their file's path (/C:/site/lib/app.js). Same source, same hash:
    // the bytecode serves, and the module takes the name it is loaded under, so ./counter.js resolves beside it.
    let compile_module = |code: &str, name: &std::ffi::CStr| {
        let w = World::new();
        let status = unsafe { lfjs_compile_to_bytecode(w.js, code.as_ptr().cast(), code.len(), name.as_ptr(), LFJS_BYTECODE_STRIP | LFJS_BYTECODE_MODULE) };
        assert_eq!(status, LFJS_OK, "{}", w.error());
        let mut length = 0usize;
        let p = unsafe { lfjs_text(w.js, &mut length) };
        unsafe { std::slice::from_raw_parts(p as *const u8, length).to_vec() }
    };
    let counter = compile_module(COUNTER_MODULE, c"/lib/counter.js");
    let app = compile_module(APP_MODULE, c"/lib/app.js");
    let w = World::new();
    for e in [&counter, &app] {
        assert_eq!(unsafe { lfjs_load_bytecode(w.js, e.as_ptr(), e.len()) }, LFJS_OK);
    }
    const PAGE_ON_DISK: &str = r##"{"href":"file:///C:/site/m.html","document":{"i":0,"t":"#document","c":[
     {"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[
      {"i":3,"t":"script","a":{"type":"module"},"r":"import { shown } from './lib/app.js'; import { add } from './lib/counter.js'; add(); globalThis.result = shown();"}
     ]}]}]}}"##;
    w.call("__lily_load", PAGE_ON_DISK);
    w.call("__lily_run", "");
    assert_eq!(w.eval("typeof result"), "string", "{:?}", w.host.console);
    assert_eq!(w.eval("result"), "3 file:///C:/site/lib/app.js");
    assert_eq!(w.eval("counterRuns"), "1");
    assert_eq!(unsafe { lfjs_bytecode_hits(w.js) }, 2);
}

#[test]
fn module_specifiers_resolve_as_their_urls_do() {
    // The resolver's path arithmetic for plain relative specifiers and import.meta.url, against URL parsing, on an http
    // page and on file: pages (with a drive letter, which a path without one takes and which is never climbed past;
    // without one; with a host); then an import map whose key is a URL takes the specifier elsewhere.
    let expected = "(s, b) => { const u = new URL(s, new URL(b, location.href)); return u.hash ? u.href : u.pathname + u.search; }";
    let cases = [
        ("./b.js", "/lib/x/a.js"), ("../b.js", "/lib/x/a.js"), ("../../../../b.js", "/lib/x/a.js"), ("./", "/lib/a.js"),
        ("../", "/lib/x/a.js"), (".//b.js", "/lib/a.js"), ("./a/./b/../c.js", "/lib/a.js"), ("./b%2e.js", "/lib/a.js"),
        ("./b c.js", "/lib/a.js"), ("./b.js?x#y", "/lib/a.js"), ("./%2e%2e/b.js", "/lib/x/a.js"), ("../..", "/lib/x/a.js"),
        ("../../../b.js", "/C:/site/a.js"), ("./b.js", "/C:/a.js"), ("../b.js", "/C:/a.js"),
    ];
    for href in ["http://site.test/app/m.html", "file:///C:/site/m.html", "file:///m.html", "file://server/share/m.html"] {
        let w = World::new();
        let page = format!(r##"{{"href":"{href}","document":{{"i":0,"t":"#document","c":[{{"i":1,"t":"html","a":{{}},"c":[{{"i":2,"t":"body","a":{{}},"c":[]}}]}}]}}}}"##);
        w.call("__lily_load", &page);
        w.call("__lily_run", "");
        for (specifier, base) in cases {
            let ours = w.eval(&format!("__lily_resolve({specifier:?}, {base:?})"));
            let url = w.eval(&format!("({expected})({specifier:?}, {base:?})"));
            assert_eq!(ours, url, "{specifier} from {base} on {href}");
        }
        for name in ["/lib/a.js", "/C:/x/a.js", "/C:", "/lib/a%20b.js", "/a.js?q"] {
            let ours = w.eval(&format!("__lily_module_url({name:?})"));
            let url = w.eval(&format!("new URL({name:?}, location.href).href"));
            assert_eq!(ours, url, "import.meta.url of {name} on {href}");
        }
    }
    let w = World::new();
    const MAPPED: &str = r##"{"href":"http://site.test/m.html","document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[
     {"i":3,"t":"script","a":{"type":"importmap"},"r":"{\"imports\":{\"/lib/b.js\":\"/other/b.js\",\"dep\":\"/lib/dep/index.js\"}}"}
    ]}]}]}}"##;
    w.call("__lily_load", MAPPED);
    w.call("__lily_run", "");
    assert_eq!(w.eval("__lily_resolve('./b.js', '/lib/a.js')"), "/other/b.js", "{:?}", w.host.console);
    assert_eq!(w.eval("__lily_resolve('dep', '/lib/a.js')"), "/lib/dep/index.js");
    assert_eq!(w.eval("__lily_module_url('/lib/a.js')"), "http://site.test/lib/a.js");
}

#[test]
fn an_iframe_put_in_has_its_blank_page_loaded_at_once_and_any_other_page_after_the_timers_due() {
    // Edge 158's order: the initial about:blank's load event before the inserting script goes on (again when the
    // iframe is put back), a srcdoc's or a new src's after a setTimeout 0 made before it.
    let w = World::new();
    const PAGE: &str = r##"{"href":"http://site.test/m.html","document":{"i":0,"t":"#document","c":[{"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[]}]}]}}"##;
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(
        "var log = [];
         function make(id, setup) { const f = document.createElement('iframe'); f.onload = () => log.push(id); if (setup) setup(f); return f; }
         setTimeout(() => log.push('timeout'), 0);
         document.body.append(make('blank')); log.push('after blank');
         document.body.append(make('srcdoc', (f) => { f.srcdoc = '<b>x</b>'; })); log.push('after srcdoc');
         const again = make('again'); document.body.append(again); again.src = 'about:blank'; log.push('after src');
         const back = make('back'); document.body.append(back); back.remove(); document.body.append(back); log.push('after back');
         const ids = [setTimeout(() => {}, 5), setTimeout(() => {}, 5)].join();",
    );
    w.call("__lily_pump", "100");
    assert_eq!(
        w.eval("log.join()"),
        "blank,after blank,after srcdoc,again,after src,back,back,after back,timeout,srcdoc,again"
    );
    // The engine's own timers take none of the page's timer ids.
    assert_eq!(w.eval("ids"), "2,3");
}

#[test]
fn a_pages_encoding_is_what_its_meta_declares_as_the_html_parsers_prescan_finds_it() {
    // document.characterSet (charset, inputEncoding) of a page parsed from its text: the Encoding Standard's name of
    // the label its first usable meta declares (a charset attribute, or content with http-equiv=content-type), UTF-16
    // as UTF-8 and x-user-defined as windows-1252 (HTML's prescan), UTF-8 when nothing does; an about:srcdoc page's is
    // UTF-8 whatever it says.
    let cases = [
        ("<!doctype html><meta charset=\"latin1\">", "windows-1252"),
        ("<!-- <meta charset=koi8-r> --><META HTTP-EQUIV='Content-Type' CONTENT='text/html; charset=\"ISO-8859-2\"'>", "ISO-8859-2"),
        ("<meta content='text/html; charset=koi8-r'><meta charset=gbk>", "GBK"),
        ("<meta charset='utf-16le'>", "UTF-8"),
        ("<meta charset=x-user-defined>", "windows-1252"),
        ("<meta charset=nonsense><meta charset=' Shift_JIS '>", "Shift_JIS"),
        ("<p title='<meta charset=big5>'>no</p>", "UTF-8"),
        ("<title>none</title>", "UTF-8"),
    ];
    for (href, (html, expected)) in cases.iter().map(|c| ("http://site.test/m.html", *c)).chain([("about:srcdoc", ("<meta charset=koi8-r>", "UTF-8"))]) {
        let w = World::new();
        w.call("__lily_load", &format!("{{\"href\":\"{href}\",\"html\":{html:?}}}"));
        w.call("__lily_run", "");
        assert_eq!(
            w.eval("[document.characterSet, document.charset, document.inputEncoding].join()"),
            [expected; 3].join(","),
            "{html} at {href}"
        );
    }
}

#[test]
fn xpath_gives_what_edge_gives() {
    // document.evaluate on an HTML page: each expression's result as Edge 158 gives it (its axes, predicates, core
    // functions, comparisons, an HTML document's names whatever their case, SVG's elements in their own namespace, and
    // its errors).
    let w = World::new();
    let html = "<!DOCTYPE html><html><head><title>T</title></head><body>\
        <div id=\"a\" class=\"x\">one <b>two</b> three<!-- c --></div>\
        <ul id=\"list\"><li value=\"1\">A</li><li value=\"2\" data-k=\"z\">B</li><li value=\"3\">C</li></ul>\
        <p id=\"p\">Hello <span id=\"s\" title=\"t\">world</span></p>\
        <svg id=\"g\" xmlns=\"http://www.w3.org/2000/svg\"><circle r=\"5\"/></svg></body></html>";
    w.call("__lily_load", &format!("{{\"href\":\"http://site.test/x.html\",\"html\":{html:?}}}"));
    w.call("__lily_run", "");
    let cases = [
        ("count(//DIV)", "1"), ("name(//li[2])", "\"li\""), ("string(//li[2]/@data-k)", "\"z\""), ("count(//li[@value > 1])", "2"),
        ("string(//li[last()])", "\"C\""), ("string(//b/..)", "\"one two three\""), ("name(//b/ancestor::*[1])", "\"div\""),
        ("string(//li[3]/preceding-sibling::li[1])", "\"B\""), ("translate('abcabc', 'abc', 'AB')", "\"ABAB\""),
        ("substring('12345', 1.5, 2.6)", "\"234\""), ("substring('12345', -42, 1 div 0)", "\"12345\""), ("round(-0.5)", "0"),
        ("number('1e3')", "NaN"), ("sum(//li/@value)", "6"), ("string(id('s'))", "\"world\""), ("count(id('a s list'))", "3"),
        ("count(//svg)", "0"), ("count(//*[local-name()='circle'])", "1"), ("-7 mod 3", "-1"), ("//li != 'B'", "true"),
        ("true() = 'x'", "true"), ("count(//li | //b)", "4"), ("string($x)", "\"\""), ("1.5e3", "SyntaxError"),
        ("count($x)", "SyntaxError"), ("x:y", "NamespaceError"), ("//li[@value =]", "SyntaxError"),
    ];
    for (expression, expected) in cases {
        let got = w.eval(&format!(
            "(() => {{ try {{ const r = document.evaluate({expression:?}, document, null, 0, null); \
             return r.resultType === 1 ? String(r.numberValue) : r.resultType === 2 ? JSON.stringify(r.stringValue) : String(r.booleanValue); \
             }} catch (e) {{ return e.name; }} }})()"
        ));
        assert_eq!(got, expected, "{expression}");
    }
    // Iterators go invalid when the document changes; snapshots stay.
    assert_eq!(
        w.eval("const it = document.evaluate('//li', document, null, XPathResult.ORDERED_NODE_ITERATOR_TYPE, null); it.iterateNext().textContent + it.invalidIteratorState"),
        "Afalse"
    );
    assert_eq!(w.eval("document.body.append('x'); [it.invalidIteratorState, (() => { try { it.iterateNext(); } catch (e) { return e.name; } })()].join()"), "true,InvalidStateError");
}

#[test]
fn a_typed_character_fires_keypress_before_its_input_and_a_cancelled_keypress_inserts_nothing() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(
        "globalThis.typed = []; const ta = document.createElement('textarea'); document.body.append(ta); ta.focus();
         for (const t of ['keydown', 'keypress', 'input']) ta.addEventListener(t, (e) => typed.push(t + ' ' + (e.key || e.data) + (t === 'keypress' ? ' ' + e.charCode : '')));",
    );
    w.call("__lily_event", r#"{"target":"active","type":"keydown","class":"keyboard","init":{"key":"a","code":"KeyA"}}"#);
    assert_eq!(w.call("__lily_event", r#"{"class":"text","init":{"data":"a"}}"#), "handled");
    assert_eq!(w.eval("typed.join() + '|' + document.querySelector('textarea').value"), "keydown a,keypress a 97,input a|a");
    // xterm.js takes the character at keypress and cancels it: nothing goes into its text area.
    w.eval("typed.length = 0; document.querySelector('textarea').addEventListener('keypress', (e) => e.preventDefault())");
    assert_eq!(w.call("__lily_event", r#"{"class":"text","init":{"data":"b"}}"#), "handled");
    assert_eq!(w.eval("typed.join() + '|' + document.querySelector('textarea').value"), "keypress b 98|a");
    // Several characters at once (an input method's text): no keypress.
    w.eval("typed.length = 0");
    w.call("__lily_event", r#"{"class":"text","init":{"data":"日本"}}"#);
    assert_eq!(w.eval("typed.join()"), "input 日本");
}

/// An installed app's window as the host says it (an app with a Window Controls Overlay, its display mode, the system's
/// colour scheme): what navigator.windowControlsOverlay and media queries answer, and the events when it changes.
#[test]
fn an_apps_window_controls_overlay_display_mode_and_colour_scheme_are_the_hosts() {
    let w = World::new();
    let page = PAGE.replacen(
        "\"viewport\":[400,300,1],",
        "\"viewport\":[400,300,1],\"window\":{\"displayMode\":\"window-controls-overlay\",\"colorScheme\":\"dark\",\"wco\":{\"visible\":true,\"rect\":[0,0,262,33]}},",
        1,
    );
    w.call("__lily_load", &page);
    w.call("__lily_run", "");
    assert_eq!(
        w.eval("const o = navigator.windowControlsOverlay; const r = o.getTitlebarAreaRect();
                [o.visible, r.x, r.y, r.width, r.height, String(o), o instanceof WindowControlsOverlay, r instanceof DOMRect].join()"),
        "true,0,0,262,33,[object WindowControlsOverlay],true,true"
    );
    assert_eq!(
        w.eval("['(display-mode: window-controls-overlay)', '(display-mode: browser)', '(prefers-color-scheme: dark)', '(forced-colors: none)',
                 '(forced-colors)'].map((q) => matchMedia(q).matches).join()"),
        "true,false,true,true,false"
    );
    // Later changes: geometrychange on the overlay (a task), the lists' change events; nothing when nothing changed.
    w.eval("var heard = [];
            navigator.windowControlsOverlay.ongeometrychange = (e) => heard.push(['geometry', e.visible, e.titlebarAreaRect.width,
              e instanceof WindowControlsOverlayGeometryChangeEvent].join(' '));
            matchMedia('(prefers-color-scheme: dark)').addEventListener('change', (e) => heard.push('dark ' + e.matches));
            matchMedia('(display-mode: standalone)').onchange = (e) => heard.push('standalone ' + e.matches);
            matchMedia('(forced-colors: active)').onchange = (e) => heard.push('forced ' + e.matches);");
    w.call("__lily_window", r#"{"wco":{"visible":true,"rect":[0,0,662,33]},"colorScheme":"light"}"#);
    w.call("__lily_pump", "0");
    w.call("__lily_window", r#"{"wco":{"visible":true,"rect":[0,0,662,33]},"colorScheme":"light","forcedColors":false}"#);
    w.call("__lily_pump", "0");
    w.call("__lily_window", r#"{"wco":{"visible":false},"displayMode":"standalone","forcedColors":true}"#);
    w.call("__lily_pump", "0");
    assert_eq!(w.eval("heard.join('; ')"), "dark false; geometry true 662 true; standalone true; forced true; geometry false 0 true");
    assert_eq!(w.eval("[navigator.windowControlsOverlay.visible, navigator.windowControlsOverlay.getTitlebarAreaRect().width].join()"), "false,0");
    // The screen the window is on, as the host says it (VS Code takes innerHeight === screen.height for a full screen).
    assert_eq!(w.eval("[screen.width, screen.height, screen.availLeft, screen.availWidth, screen.availHeight].join()"), "400,300,0,400,300");
    w.call("__lily_window", r#"{"screen":[1707,960,0,0,1707,912]}"#);
    assert_eq!(w.eval("[screen.width, screen.height, screen.availTop, screen.availWidth, screen.availHeight, innerHeight === screen.height].join()"), "1707,960,0,1707,912,false");
    // Only what a browser says of the screen: its size and work area; not where the window or the screen is on the desktop.
    assert_eq!(w.eval("[screenX, screenY, screenLeft, screenTop, outerWidth === innerWidth, outerHeight === innerHeight, Object.keys(Object.getPrototypeOf(screen)).length >= 0].join()"), "0,0,0,0,true,true,true");
    // A page loaded with nothing said of its window: a browser's tab, light, no overlay.
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    assert_eq!(
        w.eval("[navigator.windowControlsOverlay.visible, matchMedia('(display-mode: browser)').matches, matchMedia('(prefers-color-scheme: light)').matches].join()"),
        "false,true,true"
    );
}

/// The window's title: the main document's, said to the host at the load and when a script sets another.
#[test]
fn the_documents_title_is_said_to_the_host_at_the_load_and_when_a_script_changes_it() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    assert_eq!(w.host.titles, [""]);
    w.eval("document.title = '  main.rs  - site '; document.title = 'main.rs - site';");
    assert_eq!(w.host.titles, ["", "main.rs - site"]);
    // A document of its own (not the window's) says nothing.
    w.eval("const d = document.implementation.createHTMLDocument('other'); d.title = 'elsewhere';");
    assert_eq!(w.host.titles.len(), 2);
    // What a title bar shows: no direction override, no control character, no title longer than Chromium's.
    w.eval("document.title = 'photo\\u202Egpj.exe'; document.title = 'a\\u0007b\\u2067c\\u2069'; document.title = 'x'.repeat(100000);");
    assert_eq!(w.host.titles[2..4], ["photogpj.exe", "a bc"]);
    assert_eq!(w.host.titles[4].chars().count(), 4096);
    // Invisible characters out, the joiners kept.
    w.eval("document.title = 'Pay\\u200BPal\\uFEFF\\u2060\\u00AD'; document.title = 'a\\u200Db\\u200Cc';");
    assert_eq!(w.host.titles[5..7], ["PayPal", "a\u{200D}b\u{200C}c"]);
    // Hangul fillers, variation selectors and tag characters out.
    w.eval("document.title = 'Bank\\u3164\\u115F'; document.title = '\\u2764\\uFE0FA\\uDB40\\uDD00B';");
    assert_eq!(w.host.titles[7..9], ["Bank", "\u{2764}AB"]);
}

#[test]
fn the_users_scrolling_and_the_scripts_reach_scroll_y_and_one_scroll_event_a_frame() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval("var seen = []; document.addEventListener('scroll', e => seen.push('doc ' + scrollY + ' ' + e.bubbles));
            window.onscroll = () => seen.push('win ' + pageYOffset); requestAnimationFrame(() => seen.push('frame'))");
    // The host reports the user's scrolling: scrollY at once, the event at the next frame, once, before its animation
    // frame callbacks.
    w.call("__lily_scrolled", "[null,0,120]");
    w.call("__lily_scrolled", "[null,0,240]");
    assert_eq!(w.eval("scrollY + ' ' + pageYOffset + ' ' + seen.length"), "240 240 0");
    w.call("__lily_pump", "20");
    assert_eq!(w.eval("seen.join()"), "doc 240 true,win 240,frame");
    // The same place again: nothing.
    w.call("__lily_scrolled", "[null,0,240]");
    w.call("__lily_pump", "40");
    assert_eq!(w.eval("seen.length"), "3");
    // A script's scrollTo: where the host got (clamped), at once; the event at the next frame.
    w.eval("scrollTo(0, 5000)");
    assert_eq!(w.eval("scrollY"), "1000");
    w.eval("scrollBy({ top: -100 })");
    assert_eq!(w.eval("scrollY"), "900");
    w.call("__lily_pump", "60");
    assert_eq!(w.eval("seen.slice(3).join()"), "doc 900 true,win 900");
    // A box: its scrollTop from the host's report, a scroll event on it that does not bubble.
    w.eval("var box = document.getElementById('go'); box.addEventListener('scroll', e => seen.push('box ' + box.scrollTop + ' ' + e.bubbles))");
    w.call("__lily_scrolled", "[8,0,30]");
    assert_eq!(w.eval("box.scrollTop"), "30");
    w.call("__lily_pump", "80");
    assert_eq!(w.eval("seen.slice(5).join()"), "box 30 false");
    w.eval("box.scrollTop = 500");
    assert_eq!(w.eval("box.scrollTop + ' ' + box.scrollLeft"), "50 0");
    w.call("__lily_pump", "100");
    assert_eq!(w.eval("seen.slice(6).join()"), "box 50 false");
    // A host that does not say an element's overflow: the layout's (#outer scrolls, the body does not).
    assert_eq!(w.eval("getComputedStyle(document.getElementById('outer')).overflowY + ' ' + getComputedStyle(document.body).overflowY"), "auto visible");
}

#[test]
fn scrollend_follows_a_scripts_scroll_at_once_and_the_hosts_when_it_has_come_to_rest() {
    // As Edge 158 sends it: after the scroll event of the same frame for a script's (instant) scroll; for the host's
    // (the user's wheel, which it may ease), at the first frame the target has not moved since. The document's bubbles
    // to the window, a box's does not; nothing for a scroll to where it is.
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval(
        "var seen = [], box = document.getElementById('go');
         document.addEventListener('scroll', (e) => { if (e.target === document) seen.push('scroll ' + scrollY); });
         document.addEventListener('scrollend', (e) => seen.push('scrollend ' + (e.target === document ? scrollY : 'of box') + ' ' + e.bubbles + ' ' + e.cancelable));
         window.onscrollend = () => seen.push('window');
         box.addEventListener('scroll', () => seen.push('box scroll ' + box.scrollTop));
         box.addEventListener('scrollend', () => seen.push('box scrollend ' + box.scrollTop));",
    );
    // The host eases the window over two frames: a scroll event each, then the end at the frame after.
    w.call("__lily_scrolled", "[null,0,120]");
    w.call("__lily_pump", "20");
    w.call("__lily_scrolled", "[null,0,200]");
    w.call("__lily_pump", "40");
    assert_eq!(w.eval("seen.splice(0).join()"), "scroll 120,scroll 200");
    w.call("__lily_pump", "60");
    assert_eq!(w.eval("seen.splice(0).join()"), "scrollend 200 true false,window");
    w.call("__lily_pump", "80");
    assert_eq!(w.eval("seen.length"), "0");
    // A script's scroll: both at its frame; to where it already is, neither.
    w.eval("scrollTo(0, 500)");
    w.call("__lily_pump", "100");
    assert_eq!(w.eval("seen.splice(0).join()"), "scroll 500,scrollend 500 true false,window");
    w.eval("scrollTo(0, 500); scrollBy(0, 0)");
    w.call("__lily_pump", "120");
    assert_eq!(w.eval("seen.length"), "0");
    // A box a script scrolls: its own scroll and scrollend, neither reaching the document.
    w.eval("box.scrollTop = 30");
    w.call("__lily_pump", "140");
    assert_eq!(w.eval("seen.splice(0).join()"), "box scroll 30,box scrollend 30");
}

#[test]
fn the_root_scrolls_the_window_and_scroll_into_view_scrolls_the_boxes_around_then_the_window() {
    let mut w = World::new();
    // #outer (host id 7) a box 60 px tall at 300 in the document that scrolls 50 px, #go (8) 80 px into it (below its
    // bottom); the host's boxes are where they show (the window's scroll and #outer's counted).
    w.host.laid_out.insert("7", Laid { rect: [0.0, 300.0, 200.0, 60.0], around: None, scrolls: Some(50.0) });
    w.host.laid_out.insert("8", Laid { rect: [10.0, 380.0, 30.0, 20.0], around: Some("7"), scrolls: None });
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    // The scrolling element (the root element in standards mode) is the window's, read and set.
    w.eval("document.documentElement.scrollTop = 300");
    assert_eq!(w.eval("scrollY + ' ' + document.documentElement.scrollTop + ' ' + document.scrollingElement.scrollTop + ' ' + document.body.scrollTop"), "300 300 300 0");
    // The host's report of what the user scrolled in a frame: the window and a box at once.
    w.scroll(&[("null", 0.0, 200.0), ("7", 0.0, 10.0)]);
    assert_eq!(w.eval("scrollY + ' ' + document.getElementById('outer').scrollTop"), "200 10");
    assert_eq!(w.eval("['outer', 'go'].map((id) => document.getElementById(id).getBoundingClientRect().top).join()"), "100,170");
    // #go (170 in the viewport) inside #outer (at 100): #outer scrolls it to its top as far as it goes (50 of 80), then
    // the window brings what is left (170 - 40) to its top.
    w.eval("document.getElementById('go').scrollIntoView()");
    assert_eq!(w.eval("document.getElementById('outer').scrollTop + ' ' + scrollY"), "50 330");
    assert_eq!(w.eval("document.getElementById('go').getBoundingClientRect().top"), "0");
    // Already in view: 'nearest' leaves the boxes and the window where they are.
    w.eval("document.getElementById('go').scrollIntoView({ block: 'nearest' })");
    assert_eq!(w.eval("document.getElementById('outer').scrollTop + ' ' + scrollY"), "50 330");
    // At the bottoms (false: 'end'): #outer's (its scrollport ends at 30, #go at 20: up 10, to 40), then the window's
    // (#go's end, now 30, to 300: up 270).
    w.eval("document.getElementById('go').scrollIntoView(false)");
    assert_eq!(w.eval("document.getElementById('outer').scrollTop + ' ' + scrollY"), "40 60");
    assert_eq!(w.eval("document.getElementById('go').getBoundingClientRect().bottom"), "300");
}

/// Sections a page scrolls through, as a scroll spy watches them, and a box that scrolls with an element in it.
const SECTIONS: &str = r##"{"href":"file:///site/spy.html","viewport":[400,300,1],"document":{"i":0,"t":"#document","c":[
 {"i":1,"t":"html","a":{},"c":[{"i":2,"t":"body","a":{},"c":[
  {"i":4,"t":"section","a":{"id":"s1"},"c":[]},{"i":5,"t":"section","a":{"id":"s2"},"c":[]},{"i":6,"t":"section","a":{"id":"s3"},"c":[]},
  {"i":7,"t":"div","a":{"id":"box"},"c":[{"i":8,"t":"div","a":{"id":"in"},"c":[]}]}]}]}]}}"##;

#[test]
fn intersection_observers_take_their_root_margin_thresholds_and_scrolling_root_as_edge_does() {
    let mut w = World::new();
    // Three sections 200 px tall from the top of a 300 px window; #box (100 px tall at 700, scrolling 200 px) with #in
    // (50 px tall) 150 px into it, below its scrollport.
    for (id, y) in [("4", 0.0), ("5", 200.0), ("6", 400.0)] {
        w.host.laid_out.insert(id, Laid { rect: [0.0, y, 400.0, 200.0], around: None, scrolls: None });
    }
    w.host.laid_out.insert("7", Laid { rect: [0.0, 700.0, 200.0, 100.0], around: None, scrolls: Some(200.0) });
    w.host.laid_out.insert("8", Laid { rect: [0.0, 850.0, 100.0, 50.0], around: Some("7"), scrolls: None });
    w.call("__lily_load", SECTIONS);
    w.call("__lily_run", "");
    // Bootstrap's ScrollSpy (agency's root margin, its thresholds); an element box as the root, 10 px around it; the
    // viewport.
    w.eval(
        "var seen = [];
         const show = (name) => (es, o) => { for (const e of es) seen.push([name, e.target.id, e.isIntersecting, e.intersectionRatio, e.intersectionRect.y, e.intersectionRect.height, e.rootBounds.y, e.rootBounds.height].join(' ')); };
         var spy = new IntersectionObserver(show('spy'), { rootMargin: '0px 0px -40%', threshold: [0.1, 0.5, 1] });
         for (const id of ['s1', 's2', 's3']) spy.observe(document.getElementById(id));
         var inBox = new IntersectionObserver(show('box'), { root: document.getElementById('box'), rootMargin: '10px', threshold: [0, 1] });
         inBox.observe(document.getElementById('in'));
         var inView = new IntersectionObserver(show('view'));
         inView.observe(document.getElementById('in'));",
    );
    // The overflow ScrollSpy reads to choose its root: the host's (the style's, before any layout), the element's own
    // style first; both axes of the core's one value.
    assert_eq!(
        w.eval(
            "const ov = (id) => { const s = getComputedStyle(document.getElementById(id)); return [s.overflow, s.overflowX, s.overflowY].join('/'); };
             document.getElementById('s3').style.overflow = 'hidden scroll';
             [ov('box'), ov('s1'), ov('s3'), getComputedStyle(document.body).overflowY].join(' ')"
        ),
        "auto/auto/auto visible/visible/visible hidden scroll/hidden/scroll visible"
    );
    w.eval("document.getElementById('s3').removeAttribute('style')");
    // What the options read back as, and what they refuse.
    assert_eq!(
        w.eval("[spy.rootMargin, spy.thresholds.join(), inBox.rootMargin, inView.rootMargin, inView.thresholds.join(), String(inView.root), inBox.root.id, spy.scrollMargin].join('|')"),
        "0px 0px -40% 0px|0.10000000149011612,0.5,1|10px 10px 10px 10px|0px 0px 0px 0px|0|null|box|0px 0px 0px 0px"
    );
    assert_eq!(
        w.eval(
            "const fails = (o) => { try { new IntersectionObserver(() => {}, o); return 'ok'; } catch (e) { return e.name; } };
             [fails({ rootMargin: '1em' }), fails({ rootMargin: '1px 2px 3px 4px 5px' }), fails({ threshold: 2 }), fails({ threshold: NaN }), fails({ root: 5 }),
              new IntersectionObserver(() => {}, { rootMargin: '1.7px -2.5px 12.25%', threshold: [1, 0.5, 0.5] }).rootMargin,
              new IntersectionObserver(() => {}, { threshold: [1, 0.5, 0.5] }).thresholds.join()].join('|')"
        ),
        "SyntaxError|SyntaxError|RangeError|TypeError|TypeError|1px -3px 12.25% -3px|0.5,0.5,1"
    );
    // The first frame: every target's first observation. #s1 shows 180 of its 200 px above the root margin (the
    // bottom 40 % of the window, 120 px, taken off); #in is below #box's scrollport.
    w.call("__lily_pump", "20");
    let ratio = |v: f32| (v as f64).to_string();
    assert_eq!(
        w.eval("seen.splice(0).join('\\n')"),
        [
            format!("spy s1 true {} 0 180 0 180", ratio(0.9)),
            "spy s2 false 0 0 0 0 180".to_string(),
            "spy s3 false 0 0 0 0 180".to_string(),
            "box in false 0 0 0 690 120".to_string(),
            "view in false 0 0 0 0 300".to_string(),
        ]
        .join("\n")
    );
    // Scrolled 100: #s1 shows half of itself (its threshold index stays 2: no entry), #s2 40 %.
    w.scroll(&[("null", 0.0, 100.0)]);
    w.call("__lily_pump", "40");
    assert_eq!(w.eval("seen.splice(0).join('\\n')"), format!("spy s2 true {} 100 80 0 180", ratio(0.4)));
    // 150: #s1 under half, #s2 over.
    w.scroll(&[("null", 0.0, 150.0)]);
    w.call("__lily_pump", "60");
    assert_eq!(w.eval("seen.splice(0).join('\\n')"), ["spy s1 true 0.25 0 50 0 180".to_string(), format!("spy s2 true {} 50 130 0 180", ratio(0.65))].join("\n"));
    // 195: #s1 shows 5 px, under the lowest threshold: an entry that is not intersecting, with what shows of it.
    w.scroll(&[("null", 0.0, 195.0)]);
    w.call("__lily_pump", "80");
    assert_eq!(w.eval("seen.splice(0).join('\\n')"), format!("spy s1 false {} 0 5 0 180", ratio(0.025)));
    // 600: #s2 gone; #s3 only touches the window's top (no area: index 0, as before); #in is in the window but #box
    // (100 to 200) clips it.
    w.scroll(&[("null", 0.0, 600.0)]);
    w.call("__lily_pump", "100");
    assert_eq!(w.eval("seen.splice(0).join('\\n')"), "spy s2 false 0 0 0 0 180");
    assert_eq!(w.eval("document.getElementById('in').getBoundingClientRect().top"), "250");
    // #box scrolled 100: #in shows, to #box and to the window.
    w.scroll(&[("7", 0.0, 100.0)]);
    w.call("__lily_pump", "120");
    assert_eq!(w.eval("seen.splice(0).join('\\n')"), "box in true 1 150 50 90 120\nview in true 1 150 50 0 300");
    // Back at the top, #box still scrolled: #in leaves the window, not #box (index 2 still); a target observed again
    // keeps its state, one unobserved (#s1, which would show) is not looked at.
    w.eval("inView.observe(document.getElementById('in')); spy.unobserve(document.getElementById('s1'))");
    w.scroll(&[("null", 0.0, 0.0)]);
    w.call("__lily_pump", "140");
    assert_eq!(w.eval("seen.splice(0).join('\\n') + '|' + inView.takeRecords().length"), "view in false 0 0 0 0 300|0");

    // The host lays the page out again on its own (a transition shrank what is above #s2, an image's size came; no
    // change of the DOM): nothing until it says so (`__lily_relaid`), then the observers look again at the next frame,
    // a resize observer's too.
    w.eval("new ResizeObserver((es) => seen.push('size ' + es[0].contentRect.height)).observe(document.getElementById('s3'))");
    w.call("__lily_pump", "160");
    assert_eq!(w.eval("seen.splice(0).join('\\n')"), "size 200");
    w.host.laid_out.insert("5", Laid { rect: [0.0, 50.0, 400.0, 200.0], around: None, scrolls: None });
    w.host.laid_out.insert("6", Laid { rect: [0.0, 250.0, 400.0, 300.0], around: None, scrolls: None });
    w.call("__lily_pump", "180");
    assert_eq!(w.eval("seen.length"), "0");
    w.call("__lily_relaid", "");
    w.call("__lily_pump", "200");
    assert_eq!(w.eval("seen.splice(0).join('\\n')"), format!("size 300\nspy s2 true {} 50 130 0 180", ratio(0.65)));
}

/// What only the user's gesture may do (HTML's transient activation, 5 s): the page reads the clipboard after a key or a
/// press (or with the host's grant), never on its own, and not after Escape; the activation lapses.
#[test]
fn the_clipboard_is_read_only_on_a_gesture_or_with_the_hosts_grant() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.call("__lily_pump", "1000");
    let read = |w: &World| {
        w.eval("var got = 'pending'; navigator.clipboard.readText().then((t) => got = 'read ' + t, (e) => got = e.name);");
        w.eval("got")
    };
    assert_eq!(read(&w), "NotAllowedError");
    assert_eq!(w.eval("navigator.clipboard.read().then(() => 'read', (e) => e.name)"), "[object Promise]");
    assert_eq!(w.eval("[navigator.userActivation.isActive, navigator.userActivation.hasBeenActive, document.execCommand('paste')].join()"), "false,false,false");
    // Escape is no gesture.
    w.call("__lily_event", r#"{"target":"active","type":"keydown","class":"keyboard","init":{"key":"Escape"}}"#);
    assert_eq!(read(&w), "NotAllowedError");
    assert_eq!(w.host.clipboard_reads, 0);
    // A key (no default action of its own here): the page reads it.
    w.call("__lily_event", r#"{"target":"active","type":"keydown","class":"keyboard","init":{"key":"a"}}"#);
    assert_eq!(read(&w), "read secret");
    assert_eq!(w.eval("navigator.userActivation.isActive"), "true");
    // 5 s on, the activation has lapsed.
    w.call("__lily_pump", "6001");
    assert_eq!(read(&w), "NotAllowedError");
    assert_eq!(w.eval("[navigator.userActivation.isActive, navigator.userActivation.hasBeenActive].join()"), "false,true");
    // A press is a gesture too.
    w.call("__lily_event", r#"{"class":"pointer","type":"down","target":5,"init":{"x":5,"y":5,"button":0}}"#);
    assert_eq!(read(&w), "read secret");
    assert_eq!(w.host.clipboard_reads, 2);
    // The host's grant (an app it trusts): without a gesture.
    w.call("__lily_pump", "20000");
    w.call("__lily_window", r#"{"permissions":{"clipboardRead":true}}"#);
    assert_eq!(read(&w), "read secret");
    assert_eq!(w.host.clipboard_reads, 3);
}

/// Opening another window (window.open, a link with a target): on a gesture only, one window a gesture, the host asked
/// (which opens only web and mail addresses: lilyframe-host's external::allowed).
#[test]
fn window_open_asks_the_host_only_on_a_gesture_once() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.call("__lily_pump", "1000");
    w.eval("open('https://example.com/a'); const a = document.createElement('a'); a.href = 'https://example.com/b'; a.target = '_blank'; document.body.appendChild(a); a.click();");
    assert!(w.host.opened.is_empty(), "{:?}", w.host.opened);
    w.call("__lily_event", r#"{"target":"active","type":"keydown","class":"keyboard","init":{"key":"Enter"}}"#);
    w.eval("open('https://example.com/c'); open('https://example.com/d');");
    assert_eq!(w.host.opened, [r#"{"url":"https://example.com/c","target":"_blank"}"#]);
}

/// What the bridge does not give a page at all: full screen, the file system's pickers.
#[test]
fn full_screen_and_the_file_pickers_are_not_given() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.eval("var fs = 'pending'; document.body.requestFullscreen().then(() => fs = 'granted', (e) => fs = e.name);");
    assert_eq!(w.eval("fs"), "TypeError");
    assert_eq!(
        w.eval("[document.fullscreenElement, typeof showOpenFilePicker, typeof showDirectoryPicker, typeof showSaveFilePicker].join()"),
        ",undefined,undefined,undefined"
    );
}

#[test]
fn get_random_values_and_random_uuid_come_from_the_systems_csprng() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    assert_eq!(w.eval("const a = new Uint8Array(32); crypto.getRandomValues(a) === a && a.some((x) => x !== 0)"), "true");
    for t in ["Int8Array", "Uint8Array", "Uint8ClampedArray", "Int16Array", "Uint16Array", "Int32Array", "Uint32Array", "BigInt64Array", "BigUint64Array"] {
        assert_eq!(w.eval(&format!("crypto.getRandomValues(new {t}(8)).length")), "8", "{t}");
    }
    let threw = |code: &str| w.eval(&format!("try {{ {code}; 'none' }} catch (e) {{ e.name + (e.code === undefined ? '' : ' ' + e.code) }}"));
    // The quota: 65536 bytes at most.
    assert_eq!(threw("crypto.getRandomValues(new Uint8Array(65536))"), "none");
    assert_eq!(threw("crypto.getRandomValues(new Uint8Array(65537))"), "QuotaExceededError 22");
    assert_eq!(threw("crypto.getRandomValues(new Uint32Array(16385))"), "QuotaExceededError 22");
    // Integer typed arrays only.
    for t in ["new Float32Array(4)", "new Float64Array(4)", "new DataView(new ArrayBuffer(4))"] {
        assert_eq!(threw(&format!("crypto.getRandomValues({t})")), "TypeMismatchError 17", "{t}");
    }
    for t in ["new ArrayBuffer(4)", "4", "null", "[1, 2]", ""] {
        assert_eq!(threw(&format!("crypto.getRandomValues({t})")), "TypeError", "{t}");
    }
    // A view over part of a buffer: its bytes only.
    assert_eq!(
        w.eval("const b = new Uint8Array(16); crypto.getRandomValues(new Uint8Array(b.buffer, 4, 8)); b.slice(0, 4).every((x) => x === 0) && b.slice(12).every((x) => x === 0) && b.slice(4, 12).some((x) => x !== 0)"),
        "true"
    );
    // Every byte value about as often: chi-square over the 256 values (255 degrees of freedom: about 255 +- 23 from a
    // uniform source; 400 is beyond 6 sigma).
    assert_eq!(
        w.eval("const c = new Array(256).fill(0); for (const x of crypto.getRandomValues(new Uint8Array(65536))) c[x]++; c.reduce((s, n) => s + (n - 256) ** 2 / 256, 0) < 400 && c.every((n) => n > 0)"),
        "true"
    );
    // UUIDs: version 4, variant 10, all different.
    assert_eq!(
        w.eval("const u = new Set(); for (let i = 0; i < 1000; i++) u.add(crypto.randomUUID()); [...u].every((s) => /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/.test(s)) && u.size"),
        "1000"
    );
}

#[test]
fn math_random_is_never_used_for_randomness() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    // Math.random replaced by a spy that throws: crypto still gives its bytes and UUIDs, as do blob: URLs and form
    // boundaries, and the spy is never called. (This test's host, as every host, answers no 'random'.)
    let calls = w.eval(
        "let calls = 0; Math.random = () => { calls++; throw new Error('Math.random'); };
         for (let i = 0; i < 50; i++) { crypto.getRandomValues(new Uint8Array(64)); crypto.getRandomValues(new BigUint64Array(4)); crypto.randomUUID(); }
         URL.createObjectURL(new Blob(['x']));
         new Response(Object.assign(new FormData(), {}));
         calls",
    );
    assert_eq!(calls, "0");
    // Nowhere in the DOM's script, and not the host's 'random' either.
    assert!(!DOM_SOURCE.contains("Math.random"), "Math.random is used in the DOM's script");
    assert!(!DOM_SOURCE.contains("hostCall('random'"));
}

/// Runs an async function's body, the event loop pumped until it settles: its result as JSON, or "ERR …".
fn settle(w: &World, body: &str) -> String {
    w.eval(&format!(
        "globalThis.__done = undefined; (async () => {{ {body} \n}})().then((r) => {{ globalThis.__done = JSON.stringify(r); }}, (e) => {{ globalThis.__done = 'ERR ' + e; }});"
    ));
    for t in 1..20_000 {
        let done = w.eval("globalThis.__done === undefined ? '' : 'x' + globalThis.__done");
        if !done.is_empty() {
            return done[1..].to_string();
        }
        w.call("__lily_pump", &t.to_string());
    }
    panic!("the script never settled");
}

/// The audit's probes (2026-11-25): a page replaces built-ins after a library took getRandomValues and randomUUID
/// (as the uuid package does); they still give the system's bytes, keep the quota, and a version 4 UUID.
#[test]
fn a_page_that_replaces_built_ins_still_gets_the_systems_randomness() {
    let probe = |setup: &str| {
        let w = World::new();
        w.call("__lily_load", PAGE);
        w.eval(&format!(
            "var g = crypto.getRandomValues.bind(crypto), u = crypto.randomUUID.bind(crypto), O = Uint8Array, TA = Object.getPrototypeOf(O.prototype);
             var v4 = /^[0-9a-f]{{8}}-[0-9a-f]{{4}}-4[0-9a-f]{{3}}-[89ab][0-9a-f]{{3}}-[0-9a-f]{{12}}$/, test = RegExp.prototype.test;
             var a = new O(32), big = new O(65537), f64 = new Float64Array(2);
             {setup}
             var r, q, v, t;
             try {{ const b = g(a); let nonzero = false; for (let i = 0; i < 32; i++) if (a[i] !== 0) nonzero = true; r = b === a && nonzero ? 'random' : 'zeros'; }} catch (e) {{ r = 'threw ' + e.name; }}
             try {{ g(big); q = 'no quota'; }} catch (e) {{ q = e.name; }}
             try {{ v = test.call(v4, u()) ? 'v4' : 'bad'; }} catch (e) {{ v = 'threw ' + e.name; }}
             try {{ g(f64); t = 'filled'; }} catch (e) {{ t = e.name; }}
             r + ',' + q + ',' + v + ',' + t"
        ))
    };
    let expected = "random,QuotaExceededError,v4,TypeMismatchError";
    let setups = [
        // P5: the typed arrays' getters (zeros, and the quota got round).
        "Object.defineProperty(TA, 'byteLength', { get: () => 0, configurable: true });",
        "Object.defineProperty(TA, 'byteOffset', { get: () => 1e9, configurable: true }); Object.defineProperty(TA, 'length', { get: () => 0, configurable: true });",
        "Object.defineProperty(TA, 'buffer', { get: () => new ArrayBuffer(0), configurable: true });",
        "Object.defineProperty(TA, Symbol.toStringTag, { get: () => 'Uint8Array', configurable: true });",
        // P7, P8, P9, P12: globals and prototype methods.
        "globalThis.Uint8Array = function () { return new O(0); };",
        "TA.set = function () {};",
        "String.fromCharCode = () => 'fixed';",
        "Array.prototype.includes = () => true; String.prototype.indexOf = () => -1; String.prototype.slice = () => '';",
        // P6: an accessor on Array.prototype[0] (the native result array is made with own properties).
        "Object.defineProperty(Array.prototype, 0, { get() { return new ArrayBuffer(32); }, set() {}, configurable: true });",
        // The crypto object's own methods replaced do not change what was taken before.
        "crypto.getRandomValues = (x) => x; crypto.randomUUID = () => 'fixed';",
        // (last: the joined probe replaces the globals after the prototypes)
        "globalThis.String = () => '0';",
        "Reflect.apply = () => undefined; Function.prototype.apply = () => undefined;",
    ];
    for setup in setups {
        assert_eq!(probe(setup), expected, "{setup}");
    }
    assert_eq!(probe(&setups.join("\n")), expected, "all at once");
}

#[test]
fn the_native_result_never_goes_through_a_pages_setter() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    // A setter on Array.prototype[0] that would see (and steal) the result, and call crypto back in the middle.
    let r = w.eval(
        "let seen = 0; Object.defineProperty(Array.prototype, 0, { set(v) { seen++; crypto.randomUUID(); }, get() { return undefined; }, configurable: true });
         const a = crypto.getRandomValues(new Uint8Array(16)); const u = crypto.randomUUID();
         delete Array.prototype[0];
         seen + ',' + u.length + ',' + a.some((x) => x !== 0)",
    );
    assert_eq!(r, "0,36,true");
}

#[test]
fn a_failing_system_generator_throws_an_operation_error_and_leaves_the_array_as_it_was() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    crate::crypto::FAIL_RANDOM.with(|f| f.set(true));
    let r = w.eval(
        "const a = new Uint8Array(16).fill(0xab); let e1, e2, e3;
         try { crypto.getRandomValues(a); e1 = 'none'; } catch (e) { e1 = e.name; }
         try { crypto.randomUUID(); e2 = 'none'; } catch (e) { e2 = e.name; }
         try { URL.createObjectURL(new Blob(['x'])); e3 = 'none'; } catch (e) { e3 = e.name; }
         [e1, e2, e3, a.every((x) => x === 0xab)].join()",
    );
    crate::crypto::FAIL_RANDOM.with(|f| f.set(false));
    assert_eq!(r, "OperationError,OperationError,OperationError,true");
    assert_eq!(w.eval("crypto.getRandomValues(new Uint8Array(16)).some((x) => x !== 0)"), "true");
}

#[test]
fn a_shared_array_buffer_is_refused_and_blob_urls_and_form_boundaries_use_the_systems_uuid() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    assert_eq!(
        w.eval("typeof SharedArrayBuffer !== 'function' ? 'TypeError' : (() => { try { crypto.getRandomValues(new Uint8Array(new SharedArrayBuffer(8))); return 'filled'; } catch (e) { return e.name; } })()"),
        "TypeError"
    );
    // window.crypto replaced by the page: blob: URLs still get distinct UUIDs of the system's.
    assert_eq!(
        w.eval("crypto.randomUUID = () => 'fixed'; const a = URL.createObjectURL(new Blob(['a'])), b = URL.createObjectURL(new Blob(['b'])); a !== b && /\\/[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/.test(a)"),
        "true"
    );
}

#[test]
fn a_worker_and_an_iframe_get_the_systems_randomness() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    // A worker (its realm shares the page's crypto): its Math.random a spy that throws, its typed arrays' getters replaced.
    let r = settle(
        &w,
        "const code = `Math.random = () => { throw new Error('Math.random'); };
           Object.defineProperty(Object.getPrototypeOf(Uint8Array.prototype), 'byteLength', { get: () => 0 });
           onmessage = () => { const a = crypto.getRandomValues(new Uint8Array(16)); let nonzero = false; for (let i = 0; i < 16; i++) if (a[i]) nonzero = true;
             postMessage([nonzero, /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/.test(crypto.randomUUID()), a instanceof Uint8Array]); };`;
         const worker = new Worker(URL.createObjectURL(new Blob([code], { type: 'text/javascript' })));
         return await new Promise((resolve) => { worker.onmessage = (e) => resolve(e.data); worker.postMessage(1); });",
    );
    assert_eq!(r, "[true,true,true]");
    // An iframe, without and with a realm of its own (frameScripts): its crypto, its built-ins replaced.
    for frame_scripts in [false, true] {
        let w = World::new();
        w.call("__lily_load", &PAGE.replace("\"name\":\"frame\"", &format!("\"name\":\"frame\",\"frameScripts\":{frame_scripts}")));
        w.call("__lily_run", "");
        let r = settle(
            &w,
            "const f = document.createElement('iframe'); f.srcdoc = '<p>x'; document.body.appendChild(f);
             await new Promise((r) => setTimeout(r, 10));
             const c = f.contentWindow;
             c.Math.random = () => { throw new Error('Math.random'); };
             c.Object.defineProperty(c.Object.getPrototypeOf(c.Uint8Array.prototype), 'byteLength', { get: () => 0, configurable: true });
             const a = c.crypto.getRandomValues(new c.Uint8Array(16)); let nonzero = false; for (let i = 0; i < 16; i++) if (a[i]) nonzero = true;
             return [c.crypto === crypto, nonzero, /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/.test(c.crypto.randomUUID())];",
        );
        assert_eq!(r, format!("[{},true,true]", !frame_scripts), "frameScripts {frame_scripts}");
    }
}

/// The counter-check of the audit (C1): a view that tracks a resizable buffer's length is filled over its length as it
/// is now (QuickJS's internal length is not kept up to date on a resize), its quota on that length.
#[test]
fn a_view_of_a_resizable_buffer_is_filled_over_its_length_as_it_is_now() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    let r = w.eval(
        "const out = [];
         const all = (a, from) => { for (let i = from; i < a.length; i++) if (a[i] !== 0 && i >= a.length - 8) return true; return false; };
         const filled = (a) => { let zeros = 0; for (let i = 0; i < a.length; i++) if (a[i] === 0) zeros++; return zeros < a.length / 8 + 4; };
         // Grown from 8 to 32 bytes: all 32 filled.
         let rab = new ArrayBuffer(8, { maxByteLength: 100000 }); let v = new Uint8Array(rab); rab.resize(32);
         crypto.getRandomValues(v); out.push(v.length, filled(v) && all(v, 0));
         // Grown past the quota: QuotaExceededError.
         rab.resize(70000); try { crypto.getRandomValues(v); out.push('filled'); } catch (e) { out.push(e.name); }
         // Shrunk from 32 to 8: its 8 bytes filled, no error.
         rab = new ArrayBuffer(32, { maxByteLength: 64 }); v = new Uint8Array(rab); rab.resize(8);
         try { crypto.getRandomValues(v); out.push(v.length, filled(v)); } catch (e) { out.push(e.name); }
         // A length-tracking view with an offset, grown: from its offset to the end, the bytes before it untouched.
         rab = new ArrayBuffer(8, { maxByteLength: 64 }); v = new Uint32Array(rab, 4); rab.resize(40);
         crypto.getRandomValues(v); const bytes = new Uint8Array(rab);
         out.push(v.length, bytes[0] === 0 && bytes[1] === 0 && bytes[2] === 0 && bytes[3] === 0, filled(new Uint8Array(rab, 4)));
         // Shrunk below its offset (out of bounds): nothing to fill, no error.
         rab.resize(2); try { crypto.getRandomValues(v); out.push('none'); } catch (e) { out.push(e.name); }
         out.join()",
    );
    assert_eq!(r, "32,true,QuotaExceededError,8,true,9,true,true,none");
}

#[test]
fn a_form_boundary_throws_too_when_the_system_generator_fails() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    crate::crypto::FAIL_RANDOM.with(|f| f.set(true));
    let r = w.eval("const fd = new FormData(); fd.append('a', 'b'); try { new Response(fd); 'made'; } catch (e) { e.name; }");
    crate::crypto::FAIL_RANDOM.with(|f| f.set(false));
    assert_eq!(r, "OperationError");
    assert_eq!(w.eval("const f = new FormData(); f.append('a', 'b'); typeof new Response(f)"), "object");
}
