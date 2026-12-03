//! The engine's black box (FrogEngine-CPP `engine_trace.cpp`, the `frog_trace_*` exports): one timeline for the engine
//! and the host, every thread, the last 30 seconds in memory, and a report folder (`trace.json` for Perfetto,
//! `logs.txt`, `resume.md`) written by the engine on a slow frame, a crash or a panic, and Ctrl+Alt+F12.
//!
//! FrogLight installs the exports from its Engine.dll ([`install`]). Without them (another host, an older engine,
//! `FROG_TRACE=0`) every function here is a test of one pointer and does nothing.
//!
//! The crate's `eprintln!` and `println!` are this module's ([`crate::eprintln`]): what a diagnostic switch prints
//! (`FROG_TRACE_*`, `FROGLIGHT_TRACE_*`, the profilers' reports) is printed as before and kept in the black box.

use std::ffi::{CStr, c_char};
use std::sync::OnceLock;

pub type EnabledFn = unsafe extern "C" fn() -> i32;
pub type CategoryFn = unsafe extern "C" fn(*const c_char) -> i32;
pub type BeginFn = unsafe extern "C" fn(i32, *const c_char);
pub type EndFn = unsafe extern "C" fn(i32);
pub type CompleteFn = unsafe extern "C" fn(i32, *const c_char, f64);
pub type InstantFn = unsafe extern "C" fn(i32, *const c_char, *const c_char);
pub type CounterFn = unsafe extern "C" fn(i32, *const c_char, f64);
pub type LogFn = unsafe extern "C" fn(i32, i32, *const c_char, usize);
pub type MetaFn = unsafe extern "C" fn(*const c_char, *const c_char);
pub type ThreadNameFn = unsafe extern "C" fn(*const c_char);
pub type ReportFn = unsafe extern "C" fn(*const c_char, i32) -> i32;

/// The engine's exports, all of them or none.
#[derive(Clone, Copy)]
pub struct Exports {
    pub enabled: EnabledFn,
    pub category: CategoryFn,
    pub begin: BeginFn,
    pub end: EndFn,
    pub complete: CompleteFn,
    pub instant: InstantFn,
    pub counter: CounterFn,
    pub log: LogFn,
    pub set_meta: MetaFn,
    pub set_thread_name: ThreadNameFn,
    pub report: ReportFn,
}

static API: OnceLock<Exports> = OnceLock::new();

/// The engine's exports (FrogLight, when it loads its Engine.dll), kept only when the black box records; the first
/// call counts. True when it records.
pub fn install(exports: Exports) -> bool {
    if unsafe { (exports.enabled)() } == 0 {
        return false;
    }
    API.set(exports).is_ok()
}

#[inline]
fn api() -> Option<&'static Exports> {
    API.get()
}

/// Whether the black box records.
#[inline]
pub fn enabled() -> bool {
    api().is_some()
}

/// The engine's categories by number (frog_trace_category gives the same numbers to the same names).
pub const FRAME: i32 = 1;
pub const RESIZE: i32 = 4;
pub const DRAG: i32 = 5;
pub const PAGE: i32 = 12;
pub const INPUT: i32 = 14;

/// The host's own categories, made once.
pub fn category(name: &CStr) -> i32 {
    api().map_or(0, |a| unsafe { (a.category)(name.as_ptr()) })
}

/// A category made once, and only once the black box records (asked before [`install`], it is 0 and asked again).
fn cached(cell: &OnceLock<i32>, name: &CStr) -> i32 {
    if api().is_none() {
        return 0;
    }
    *cell.get_or_init(|| category(name))
}

/// "froglight": the frame's phases.
pub fn host() -> i32 {
    static CAT: OnceLock<i32> = OnceLock::new();
    cached(&CAT, c"froglight")
}

/// "memory": the memory budget's crossings, releases and the system's pressure (`memory`).
pub fn memory() -> i32 {
    static CAT: OnceLock<i32> = OnceLock::new();
    cached(&CAT, c"memory")
}

/// "scripts": what the page's scripts did inside a frame (timers, tasks, handlers).
pub fn scripts() -> i32 {
    static CAT: OnceLock<i32> = OnceLock::new();
    cached(&CAT, c"scripts")
}

/// A span on this thread until the guard is dropped (an early return or a panic ends it too).
pub struct Span(Option<i32>);

impl Drop for Span {
    fn drop(&mut self) {
        if let (Some(cat), Some(a)) = (self.0, api()) {
            unsafe { (a.end)(cat) };
        }
    }
}

#[inline]
pub fn span(cat: i32, name: &CStr) -> Span {
    match api() {
        Some(a) => {
            unsafe { (a.begin)(cat, name.as_ptr()) };
            Span(Some(cat))
        }
        None => Span(None),
    }
}

/// A span named at run time (a handler's event type, a page): made only when the black box records.
pub fn span_named(cat: i32, name: impl FnOnce() -> String) -> Span {
    match api() {
        Some(a) => {
            let name = c_string(&name());
            unsafe { (a.begin)(cat, name.as_ptr()) };
            Span(Some(cat))
        }
        None => Span(None),
    }
}

/// A phase that ends now and lasted `ms` (a complete span of [`FRAME`] is a frame).
#[inline]
pub fn complete(cat: i32, name: &CStr, ms: f64) {
    if let Some(a) = api() {
        unsafe { (a.complete)(cat, name.as_ptr(), ms) };
    }
}

/// A marker at this instant.
pub fn instant(cat: i32, name: &CStr, detail: Option<&str>) {
    if let Some(a) = api() {
        let detail = detail.map(c_string);
        unsafe { (a.instant)(cat, name.as_ptr(), detail.as_ref().map_or(std::ptr::null(), |d| d.as_ptr())) };
    }
}

/// A counter's value at this instant.
#[inline]
pub fn counter(cat: i32, name: &CStr, value: f64) {
    if let Some(a) = api() {
        unsafe { (a.counter)(cat, name.as_ptr(), value) };
    }
}

/// A log line (0 debug, 1 info, 2 warn, 3 error), not printed.
pub fn log(level: i32, text: &str) {
    if let Some(a) = api() {
        unsafe { (a.log)(level, host(), text.as_ptr().cast(), text.len()) };
    }
}

/// A line printed by the crate's `eprintln!`/`println!`, kept: its level guessed from its words.
pub fn printed(text: &str) {
    if api().is_none() {
        return;
    }
    let lower = text.get(..text.len().min(160)).unwrap_or(text).to_ascii_lowercase();
    let level = if ["error", "erreur", "panic", "failed", "échec", "cannot", "could not"].iter().any(|w| lower.contains(w)) {
        3
    } else if ["warn", "attention", "refused", "refusé", "dropped", "skipped"].iter().any(|w| lower.contains(w)) {
        2
    } else {
        1
    };
    log(level, text);
}

/// A fact for the report's header ("app", "page", "lilyframe.commit").
pub fn set_meta(key: &CStr, value: &str) {
    if let Some(a) = api() {
        let value = c_string(value);
        unsafe { (a.set_meta)(key.as_ptr(), value.as_ptr()) };
    }
}

/// This thread's name in trace.json.
pub fn set_thread_name(name: &CStr) {
    if let Some(a) = api() {
        unsafe { (a.set_thread_name)(name.as_ptr()) };
    }
}

/// Asks for a report; `wait_ms` > 0 waits for it. True when asked.
pub fn report(reason: &str, wait_ms: i32) -> bool {
    api().is_some_and(|a| {
        let reason = c_string(reason);
        unsafe { (a.report)(reason.as_ptr(), wait_ms) != 0 }
    })
}

/// Waits (`wait_ms` at most) for the reports already asked to be written: a process about to end after a panic.
pub fn flush(wait_ms: i32) {
    if let Some(a) = api() {
        unsafe { (a.report)(std::ptr::null(), wait_ms) };
    }
}

/// Runs `main` and, when a panic ends it, waits for the panic's report (3 s at most) before the panic goes on: the
/// hook only asks for it, as a panic caught further down (`catch_unwind` around a DOM call) must not wait.
pub fn guard_main(main: impl FnOnce()) {
    if let Err(panic) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(main)) {
        flush(3000);
        std::panic::resume_unwind(panic);
    }
}

/// The panic hook: the panic's message and place as an error line, a report asked (written by the engine's thread; a
/// panic that ends the process waits for it in [`guard_main`]), then the hook that was there before (which prints
/// it). Installed once.
pub fn install_panic_hook() {
    static DONE: OnceLock<()> = OnceLock::new();
    if !enabled() || DONE.set(()).is_err() {
        return;
    }
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let what = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "?".into());
        let place = info.location().map(|l| format!(" at {}:{}", l.file(), l.line())).unwrap_or_default();
        let thread = std::thread::current().name().unwrap_or("?").to_string();
        let line = format!("panic in thread {thread}{place}: {what}");
        log(3, &line);
        // A report for the first panic of ten seconds (a panic caught again and again makes one), asked without waiting.
        static LAST: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
        let due = LAST.lock().map(|mut last| {
            let due = last.is_none_or(|t| t.elapsed().as_secs() >= 10);
            if due {
                *last = Some(std::time::Instant::now());
            }
            due
        });
        if due.unwrap_or(false) {
            report(&format!("panic{place}"), 0);
        }
        previous(info);
    }));
}

/// A string as C wants it: up to its first NUL (a C string ends there anyway).
fn c_string(s: &str) -> std::ffi::CString {
    let s = s.split('\0').next().unwrap_or("");
    std::ffi::CString::new(s).unwrap_or_default()
}

/// The crate's `eprintln!`: printed to the error output as `std::eprintln!` does, and kept by the black box.
#[macro_export]
macro_rules! lf_eprintln {
    () => { ::std::eprintln!() };
    ($($arg:tt)*) => {{
        let line = ::std::format!($($arg)*);
        $crate::blackbox::printed(&line);
        ::std::eprintln!("{}", line);
    }};
}

/// The crate's `println!`: printed to the output as `std::println!` does, and kept by the black box.
#[macro_export]
macro_rules! lf_println {
    () => { ::std::println!() };
    ($($arg:tt)*) => {{
        let line = ::std::format!($($arg)*);
        $crate::blackbox::printed(&line);
        ::std::println!("{}", line);
    }};
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_the_engine_everything_is_quiet() {
        assert!(!enabled());
        let _s = span(host(), c"phase");
        complete(FRAME, c"frame", 80.0);
        instant(PAGE, c"page", Some("a\0b"));
        counter(host(), c"n", 1.0);
        log(2, "w");
        printed("error: x");
        set_meta(c"app", "x");
        assert!(!report("r", 0));
        assert_eq!(category(c"x"), 0);
    }

    #[test]
    fn guard_main_runs_main_and_lets_its_panic_go_on() {
        let mut ran = false;
        guard_main(|| ran = true);
        assert!(ran);
        let caught = std::panic::catch_unwind(|| guard_main(|| panic!("the panic")));
        let payload = caught.expect_err("the panic goes on");
        assert_eq!(payload.downcast_ref::<&str>(), Some(&"the panic"));
        flush(10);
    }

    #[test]
    fn a_c_string_stops_at_its_first_nul() {
        assert_eq!(c_string("ab\0cd").as_bytes(), b"ab");
        assert_eq!(c_string("").as_bytes(), b"");
    }
}
