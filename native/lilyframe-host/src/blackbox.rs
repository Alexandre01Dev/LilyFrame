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
use std::sync::atomic::{AtomicBool, Ordering};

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
/// `frog_trace_configure` (phase 2 engines only): the application's own settings.
pub type ConfigureFn = unsafe extern "C" fn(i32, f64) -> i32;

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
static CONFIGURE: OnceLock<ConfigureFn> = OnceLock::new();
/// Turned off by the project after it was installed ([`configure`]): off for good, as in the engine.
static OFF: AtomicBool = AtomicBool::new(false);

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
    if OFF.load(Ordering::Relaxed) {
        return None;
    }
    API.get()
}

/// `frog_trace_configure`, from an engine that has it (an older one has none: the project's line then changes nothing).
pub fn install_configure(configure: ConfigureFn) {
    let _ = CONFIGURE.set(configure);
}

/// What the project's `blackbox` line asks ([`crate::project::blackbox`]): `enabled` Some(false) turns the black box
/// off for the process, None changes nothing; `hitch_ms` > 0 is the slow frame's threshold. FROG_TRACE and
/// FROG_TRACE_HITCH_MS win (the engine decides). True when it still records.
pub fn configure(enabled: Option<bool>, hitch_ms: f64) -> bool {
    let (Some(_), Some(f)) = (api(), CONFIGURE.get()) else { return self::enabled() };
    let enabled = match enabled {
        None => -1,
        Some(true) => 1,
        Some(false) => 0,
    };
    let hitch_ms = if hitch_ms.is_finite() && hitch_ms > 0.0 { hitch_ms } else { 0.0 };
    // SAFETY: the engine's export, given plain numbers.
    let on = unsafe { f(enabled, hitch_ms) } != 0;
    if !on {
        OFF.store(true, Ordering::Relaxed);
    }
    on
}

/// The slow frame's threshold where nobody asked for one (`by_default`): the engine's longest, ten minutes.
const NO_SLOW_FRAME_MS: f64 = 600_000.0;

/// What `configure` is asked for a page whose project has no `blackbox` line. For one of an Electron application (`electron`), no
/// frame is a slow one: its report is its maker's to read, and stayed on the user's disk, a few MB every ten seconds of a page that
/// moves, with the lines of the last thirty seconds. A crash and a panic have theirs still, and whoever sets
/// FROG_TRACE_HITCH_MS. (A packaged application of FrogLight's has none at all: froglight's main.rs.)
pub fn by_default(electron: bool) -> (Option<bool>, f64) {
    (None, if electron { NO_SLOW_FRAME_MS } else { 0.0 })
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

/// "froglet": what a page's Froglet logic marks and measures (`trace.mark`, `trace.measure`), as the C# host's scripts.
pub fn froglet() -> i32 {
    static CAT: OnceLock<i32> = OnceLock::new();
    cached(&CAT, c"froglet")
}

/// "scripts": what the page's scripts did inside a frame (timers, tasks, handlers).
pub fn scripts() -> i32 {
    static CAT: OnceLock<i32> = OnceLock::new();
    cached(&CAT, c"scripts")
}

/// A span on this thread until the guard is dropped (an early return or a panic ends it too).
pub struct Span(Option<i32>);

impl Span {
    /// A span that records nothing (a page's `trace.measure` past its budget, kept so that its end still pairs).
    pub fn none() -> Span {
        Span(None)
    }
}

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

/// A marker named at run time (a page's `trace.mark`): its name cut to [`MAX_NAME`] bytes, made only when it records.
pub fn mark(cat: i32, name: &str, detail: Option<&str>) {
    if api().is_some() {
        instant(cat, &c_string(cut(name, MAX_NAME)), detail.map(|d| cut(d, MAX_DETAIL)));
    }
}

/// The longest name and detail a page gives a marker, a phase or a report, in bytes (cut at a character).
pub const MAX_NAME: usize = 120;
pub const MAX_DETAIL: usize = 1000;

/// `s` cut to `max` bytes at most, at a character's boundary.
pub fn cut(s: &str, max: usize) -> &str {
    if s.len() <= max {
        return s;
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

/// The most reports pages may ask in one process, and the time between two.
pub const PAGE_REPORTS: u32 = 5;
pub const PAGE_REPORT_EVERY_S: u64 = 60;

/// The pages' reports so far: when the last was asked, and how many.
type PageReports = (Option<std::time::Instant>, u32);

/// Whether a page's report asked at `now` is due (and then counts it): fewer than [`PAGE_REPORTS`] so far, and
/// [`PAGE_REPORT_EVERY_S`] seconds or more since the last.
fn page_report_due(last: &mut PageReports, now: std::time::Instant) -> bool {
    let due = last.1 < PAGE_REPORTS
        && last.0.is_none_or(|t| now.saturating_duration_since(t).as_secs() >= PAGE_REPORT_EVERY_S);
    if due {
        *last = (Some(now), last.1 + 1);
    }
    due
}

/// A report a page asks (`trace.report`): one per [`PAGE_REPORT_EVERY_S`] seconds and [`PAGE_REPORTS`] in all for
/// the process, asked without waiting (the engine ranks a page's reason below the host's own), its reason
/// `page: "<reason>"`: the page's words quoted, without quotes or backticks of their own, as data for whoever reads
/// resume.md. True when asked.
pub fn report_for_page(reason: &str) -> bool {
    if api().is_none() {
        return false;
    }
    static LAST: std::sync::Mutex<PageReports> = std::sync::Mutex::new((None, 0));
    let due = LAST.lock().map(|mut last| page_report_due(&mut last, std::time::Instant::now()));
    let quoted: String = cut(reason, MAX_NAME).chars().map(|c| if matches!(c, '"' | '`') { '\'' } else { c }).collect();
    due.unwrap_or(false) && report(&format!("page: \"{quoted}\""), 0)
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

/// A line without what follows the path of its addresses of the web, nor a name and a password in them: a report stays on the
/// disk, and these may be the user's (what they looked for, a code to sign in with).
fn without_queries(text: &str) -> std::borrow::Cow<'_, str> {
    let (mut out, mut rest) = (String::new(), text);
    while let Some(at) = ["https://", "http://"].iter().filter_map(|scheme| Some(rest.find(scheme)? + scheme.len())).min() {
        let (before, address) = rest.split_at(at);
        let end = address.find(|c: char| c.is_whitespace() || matches!(c, '"' | '<' | '>')).unwrap_or(address.len());
        let path = address[..end].split(['?', '#']).next().unwrap_or_default();
        let host = path.split('/').next().unwrap_or_default();
        out.push_str(before);
        out.push_str(&path[host.rfind('@').map_or(0, |name| name + 1)..]);
        rest = &address[end..];
    }
    if out.is_empty() {
        return text.into();
    }
    out.push_str(rest);
    out.into()
}

/// A line printed by the crate's `eprintln!`/`println!`, kept: its level guessed from its words.
pub fn printed(text: &str) {
    if api().is_none() {
        return;
    }
    let text = &*without_queries(text);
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

/// A line written to one of the process's outputs; one that is gone takes nothing. (`std::eprintln!` panics there. A page
/// whose browser has ended writes to a closed pipe: its console's line became an error in its script, told by another line,
/// without end, and it never came to see that its browser was gone. A core each, for ever.)
pub fn write_line(mut to: impl std::io::Write, line: &str) {
    let _ = to.write_all(format!("{line}\n").as_bytes());
}

/// The crate's `eprintln!`: printed to the error output and kept by the black box.
#[macro_export]
macro_rules! lf_eprintln {
    () => { ::std::eprintln!() };
    ($($arg:tt)*) => {{
        let line = ::std::format!($($arg)*);
        $crate::blackbox::printed(&line);
        $crate::blackbox::write_line(::std::io::stderr(), &line);
    }};
}

/// The crate's `println!`: printed to the output as `std::println!` does, and kept by the black box.
#[macro_export]
macro_rules! lf_println {
    () => { ::std::println!() };
    ($($arg:tt)*) => {{
        let line = ::std::format!($($arg)*);
        $crate::blackbox::printed(&line);
        $crate::blackbox::write_line(::std::io::stdout(), &line);
    }};
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_no_one_can_read_is_dropped() {
        struct Gone;
        impl std::io::Write for Gone {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                Err(std::io::ErrorKind::BrokenPipe.into())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Err(std::io::ErrorKind::BrokenPipe.into())
            }
        }
        write_line(Gone, "a page whose browser has ended");
        let mut kept = Vec::new();
        write_line(&mut kept, "one line");
        assert_eq!(kept, b"one line\n");
    }

    #[test]
    fn a_line_is_kept_without_what_its_addresses_ask() {
        for (line, kept) in [
            ("froglight: 3 nodes, opened in 12 ms", "froglight: 3 nodes, opened in 12 ms"),
            ("navigate: https://a.test/dir/x?q=mine#there: not a page", "navigate: https://a.test/dir/x not a page"),
            ("console.log: \"http://me:secret@a.test/?code=1\" then https://b.test#c", "console.log: \"http://a.test/\" then https://b.test"),
            ("https://a.test/x@y/z?u=me@b.test", "https://a.test/x@y/z"),
            ("https:// ?mine é https://é.test/?é", "https:// ?mine é https://é.test/"),
        ] {
            assert_eq!(without_queries(line), kept);
        }
    }

    #[test]
    fn an_electron_applications_page_writes_no_report_of_a_slow_frame() {
        assert_eq!((by_default(false), by_default(true)), ((None, 0.0), (None, *crate::project::BLACKBOX_HITCH_MS.end())));
    }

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

    #[test]
    fn a_name_is_cut_at_a_character() {
        assert_eq!(cut("abc", 5), "abc");
        assert_eq!(cut("abcdef", 3), "abc");
        assert_eq!(cut("aé", 2), "a"); // é is two bytes: not cut in the middle
        assert_eq!(cut("🐸🐸", 5), "🐸");
        assert_eq!(cut("", 0), "");
    }

    #[test]
    fn without_the_engine_the_settings_and_a_pages_calls_do_nothing() {
        assert!(!configure(Some(false), 10.0));
        mark(froglet(), "m", Some("d"));
        assert!(!report_for_page("r"));
    }

    #[test]
    fn pages_ask_five_reports_at_most_a_minute_apart() {
        let start = std::time::Instant::now();
        let at = |s: u64| start + std::time::Duration::from_secs(s);
        let mut last: PageReports = (None, 0);
        assert!(page_report_due(&mut last, at(0)));
        assert!(!page_report_due(&mut last, at(PAGE_REPORT_EVERY_S - 1)), "a minute apart");
        for k in 1..PAGE_REPORTS as u64 {
            assert!(page_report_due(&mut last, at(k * PAGE_REPORT_EVERY_S)), "report {}", k + 1);
        }
        assert_eq!(last.1, PAGE_REPORTS);
        assert!(!page_report_due(&mut last, at(100 * PAGE_REPORT_EVERY_S)), "five in all");
        assert_eq!(last.1, PAGE_REPORTS);
    }
}
