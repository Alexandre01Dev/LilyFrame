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
        "script.load" => match arg {
            "lib.js" => Some("var fromFile = 'loaded';".to_string()),
            "countUp.umd.js" => Some(include_str!("../tests/npm/countup.js-2.10.1/countUp.umd.js").to_string()),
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

#[test]
fn the_abi_is_versioned_and_the_dom_is_embedded() {
    assert_eq!(lfjs_abi_version(), LFJS_ABI_VERSION);
    let mut length = 0usize;
    let p = unsafe { lfjs_dom_source(&mut length) };
    assert!(!p.is_null() && length > 10_000);
    let version = unsafe { std::ffi::CStr::from_ptr(lfjs_engine_version()) };
    assert!(version.to_str().unwrap().starts_with("0.18"));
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
fn timers_run_on_the_hosts_clock_and_tree_changes_are_recorded() {
    let w = World::new();
    w.call("__lily_load", PAGE);
    w.call("__lily_run", "");
    w.call("__lily_mutations", "");
    w.eval("var ticks = 0; var id = setInterval(() => { if (++ticks === 3) clearInterval(id); }, 10);
            setTimeout(() => { const li = document.createElement('li'); li.className = 'new'; li.textContent = 'Item';
                               document.body.appendChild(li); li.setAttribute('data-x', '1'); }, 25);
            requestAnimationFrame(t => console.log('frame at', t));");
    assert_eq!(w.call("__lily_pump", "0"), "10");
    // The interval runs again 10 ms after it ran (at 16: 26); the timeout is due at 25.
    assert_eq!(w.call("__lily_pump", "16"), "25");
    // A late pump runs an interval once, then 10 ms later (no burst of the turns it missed).
    assert_eq!(w.call("__lily_pump", "100"), "110");
    assert_eq!(w.eval("ticks"), "2");
    assert_eq!(w.call("__lily_pump", "110"), "");
    assert_eq!(w.eval("ticks"), "3");
    assert!(w.host.console.iter().any(|m| m.contains("frame at 16")), "{:?}", w.host.console);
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
    assert_eq!(w.eval("p.getAttribute('class') + '|' + p.getAttribute('style')"), "b c|background-color: red");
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
