//! The black box with an engine (a fake one that writes down what it is given): what a page's `trace.*` calls and the
//! project's `blackbox` line reach the engine with. Its own test binary: installing the exports is for the process.

use lilyframe_host::blackbox as bb;
use std::ffi::{CStr, c_char};
use std::sync::Mutex;

static CALLS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static ON: Mutex<bool> = Mutex::new(true);

fn note(s: String) {
    CALLS.lock().unwrap().push(s);
}

fn text(p: *const c_char) -> String {
    if p.is_null() {
        return "<null>".into();
    }
    // SAFETY: a NUL-terminated string the host passed for the call.
    unsafe { CStr::from_ptr(p) }.to_str().expect("UTF-8").to_string()
}

unsafe extern "C" fn enabled() -> i32 {
    *ON.lock().unwrap() as i32
}
unsafe extern "C" fn category(name: *const c_char) -> i32 {
    if text(name) == "froglet" { 40 } else { 41 }
}
unsafe extern "C" fn begin(cat: i32, name: *const c_char) {
    note(format!("begin {cat} {}", text(name)));
}
unsafe extern "C" fn end(cat: i32) {
    note(format!("end {cat}"));
}
unsafe extern "C" fn complete(_: i32, _: *const c_char, _: f64) {}
unsafe extern "C" fn instant(cat: i32, name: *const c_char, detail: *const c_char) {
    note(format!("instant {cat} {} | {}", text(name), text(detail)));
}
unsafe extern "C" fn counter(_: i32, _: *const c_char, _: f64) {}
unsafe extern "C" fn log(_: i32, _: i32, _: *const c_char, _: usize) {}
unsafe extern "C" fn set_meta(_: *const c_char, _: *const c_char) {}
unsafe extern "C" fn set_thread_name(_: *const c_char) {}
unsafe extern "C" fn report(reason: *const c_char, wait: i32) -> i32 {
    note(format!("report {} {wait}", text(reason)));
    1
}
unsafe extern "C" fn configure(on: i32, hitch: f64) -> i32 {
    note(format!("configure {on} {hitch}"));
    if on == 0 {
        *ON.lock().unwrap() = false;
    }
    *ON.lock().unwrap() as i32
}

fn take() -> Vec<String> {
    std::mem::take(&mut *CALLS.lock().unwrap())
}

#[test]
fn a_pages_trace_calls_and_the_projects_line_reach_the_engine_bounded() {
    // Before the exports: nothing.
    assert!(!bb::configure(Some(false), 80.0));
    assert!(take().is_empty());

    assert!(bb::install(bb::Exports {
        enabled,
        category,
        begin,
        end,
        complete,
        instant,
        counter,
        log,
        set_meta,
        set_thread_name,
        report,
    }));
    // An engine without frog_trace_configure: the line changes nothing, the black box still records.
    assert!(bb::configure(Some(false), 80.0));
    assert!(take().is_empty());
    bb::install_configure(configure);

    // trace.mark: its name cut to 120 bytes at a character, its detail to 1,000, a NUL ends them.
    let cat = bb::froglet();
    assert_eq!(cat, 40);
    bb::mark(cat, &"é".repeat(100), Some(&"d".repeat(5000)));
    bb::mark(cat, "a\0b", None);
    let calls = take();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0], format!("instant 40 {} | {}", "é".repeat(60), "d".repeat(1000)));
    assert_eq!(calls[1], "instant 40 a | <null>");

    // trace.measure: a phase begun and ended in the page's category.
    {
        let _phase = bb::span_named(cat, || bb::cut("cart prices", bb::MAX_NAME).to_string());
    }
    assert_eq!(take(), ["begin 40 cart prices", "end 40"]);

    // trace.report: asked without waiting, the page's words quoted (its own quotes and backticks made plain), once a
    // minute and five times a process at most.
    assert!(bb::report_for_page(&format!("the \"button\" `{}", "x".repeat(500))));
    assert!(!bb::report_for_page("again at once"));
    let calls = take();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0], format!("report page: \"the 'button' '{}\" 0", "x".repeat(120 - "the \"button\" `".len())));
    assert_eq!((bb::PAGE_REPORTS, bb::PAGE_REPORT_EVERY_S), (5, 60));

    // The project's line: the hitch given as it is (a bad one as none), on left on.
    assert!(bb::configure(Some(true), 120.0));
    assert!(bb::configure(None, f64::NAN));
    assert!(bb::configure(None, -3.0));
    assert_eq!(take(), ["configure 1 120", "configure -1 0", "configure -1 0"]);

    // Off: for good, and the host stops calling the engine at all.
    assert!(!bb::configure(Some(false), 0.0));
    assert_eq!(take(), ["configure 0 0"]);
    assert!(!bb::enabled());
    bb::mark(cat, "after", None);
    {
        let _phase = bb::span(cat, c"after");
    }
    assert!(!bb::report_for_page("after"));
    assert!(!bb::configure(Some(true), 0.0));
    assert!(take().is_empty(), "nothing after it was turned off");
}
