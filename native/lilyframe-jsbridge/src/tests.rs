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
        "box" => Some("[10,20,30,40]".to_string()),
        "title" => {
            state.titles.push(arg.to_string());
            None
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

impl World {
    fn new() -> World {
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
}
