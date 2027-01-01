//! The last resort against a page's script that passed one of its limits (its time, its memory), that V8 was told to stop, and that runs
//! still two seconds of a processor after: V8 leaves its check out of some of the loops that it unrolls. Nothing but the end of its
//! process stops it. (failed.rs: a page that fails in a process that goes on.)
//!
//! Only where the process is the page's own, which its program says once, before the bridge is loaded (`mine`): a window of FrogLight's,
//! of an Electron application's, a page of the web in a process of its own. A library in somebody's program never says it.
//!
//! What happened is written first, on the errors' output; then the process ends with a code of its own (`TIME`, `MEMORY`), which who
//! started it reads. A window that nobody holds is opened again by its program (`after`), on a page that says what happened
//! (`stopped_before`): nothing of the application runs in it until the user asks for it, so that it never ends again and again.

use std::ffi::c_void;
use std::sync::OnceLock;

/// What a process ended so leaves with, beside a panic's 101.
pub const TIME: i32 = 102;
pub const MEMORY: i32 = 103;

/// What the process that ended tells the one that takes its place.
const STOPPED: &str = "FROGLIGHT_PAGE_STOPPED";

struct Mine {
    /// What the page is, for whoever reads the line.
    page: String,
    after: Option<fn(&str)>,
}

static MINE: OnceLock<Mine> = OnceLock::new();

/// This process is its page's own, and may be ended for it. `page`: what it shows. `after`: what its program does with what happened,
/// once it is written, before the process ends; None: who started it is told by its end.
pub fn mine(page: &str, after: Option<fn(&str)>) {
    // (Where a program is one process, whatever it shows, nobody would open it again.)
    if cfg!(any(windows, target_os = "macos", target_os = "linux")) {
        let _ = MINE.set(Mine { page: page.chars().filter(|c| !c.is_control()).take(200).collect(), after });
    }
}

/// The bridge told of it, before its first world (jsbridge.rs); an older one has nothing to tell.
pub(crate) fn tell(set: unsafe extern "C" fn(unsafe extern "C" fn(*mut c_void, i32, u64), *mut c_void)) {
    if MINE.get().is_some() {
        // SAFETY: the bridge's own export; `end` takes nothing, and may be called from any thread.
        unsafe { set(end, std::ptr::null_mut()) };
    }
}

/// What happened, in words: `why` and `amount` as `lfjs_set_last_resort` gives them.
fn words(why: i32, amount: u64) -> (i32, String) {
    match why {
        2 if amount == 0 => (MEMORY, "its scripts took all the memory there was for them".to_owned()),
        2 => (MEMORY, format!("its scripts took more than {} MB of memory, the most they may have", amount >> 20)),
        3 => (TIME, format!("{amount} of its workers were still running after they were told to end")),
        _ => (TIME, format!("one of its scripts was still running after {} seconds, the most one may take", amount as f64 / 1000.0)),
    }
}

/// (On a thread of the bridge's, the page's own in its script: nothing here waits for it, nor for what it may hold.)
unsafe extern "C" fn end(_: *mut c_void, why: i32, amount: u64) {
    let Some(mine) = MINE.get() else { return };
    let (code, what) = words(why, amount);
    write(&format!("froglight: {}: {what}, and V8 could not stop it: its process is ended\n", if mine.page.is_empty() { "the page" } else { &mine.page }));
    if let Some(after) = mine.after {
        after(&what);
    }
    leave(code)
}

#[cfg(unix)]
fn write(line: &str) {
    // SAFETY: a text and its length. (Not by `std::io::stderr`, whose lock the page's thread may have.)
    unsafe { libc::write(2, line.as_ptr().cast(), line.len()) };
}

#[cfg(windows)]
fn write(line: &str) {
    use std::io::Write;
    let _ = std::io::stderr().write_all(line.as_bytes());
}

/// The process ended at once, and nothing of it run (what `exit` runs may wait for the page's thread).
fn leave(code: i32) -> ! {
    #[cfg(unix)]
    // SAFETY: nothing of the process goes on.
    unsafe {
        libc::_exit(code)
    }
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentProcess() -> *mut c_void;
            fn TerminateProcess(process: *mut c_void, code: u32) -> i32;
        }
        // SAFETY: as above.
        unsafe { TerminateProcess(GetCurrentProcess(), code as u32) };
        std::process::abort()
    }
}

/// `command` started in the place of this process, told what happened to its page (`stopped_before`).
pub fn told(command: &mut std::process::Command, what: &str) {
    command.env(STOPPED, what);
}

/// What happened to the page of the process this one takes the place of: asked once, as the program starts and has one thread. It is
/// taken out of the variables, which what this one starts would have too.
pub fn stopped_before() -> Option<String> {
    let what = std::env::var(STOPPED).ok()?;
    // SAFETY: the program has no other thread yet.
    unsafe { std::env::remove_var(STOPPED) };
    Some(what.chars().filter(|c| !c.is_control()).take(300).collect())
}

/// The page shown in the place of one that was ended: what happened to it, and a link that asks for it again. (No script: none runs in
/// it until the link is followed. Its whole window can be dragged, as a page's that failed.)
pub fn page(what: &str) -> String {
    let mut said = String::new();
    for (i, c) in what.chars().enumerate() {
        match c {
            '&' => said.push_str("&amp;"),
            '<' => said.push_str("&lt;"),
            _ if i == 0 => said.extend(c.to_uppercase()),
            _ => said.push(c),
        }
    }
    format!(
        "<!doctype html><html lang=en><head><meta charset=utf-8><title>This page was stopped</title><style>\
        :root {{ color-scheme: light dark; background: Canvas; color: CanvasText; font: 14px/20px system-ui, sans-serif }}\
        body {{ margin: 0; min-height: 100vh; display: flex; align-items: center; justify-content: center; -webkit-app-region: drag }}\
        main {{ max-width: 380px; margin: 24px; text-align: center }} h1 {{ margin: 0 0 8px; font-size: 17px; line-height: 24px }} p {{ margin: 0 0 20px }}\
        a {{ display: inline-block; padding: 7px 18px; border: 1px solid; border-radius: 8px; color: inherit; text-decoration: none; -webkit-app-region: no-drag }}\
        a:hover {{ background: color-mix(in srgb, CanvasText 10%, Canvas) }} a:focus-visible {{ outline: 2px solid; outline-offset: 2px }}\
        </style></head><body><main><h1>This page was stopped</h1><p>{said}.</p><a href=\"index.html?again\" autofocus>Reload</a></main></body></html>"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_happened_is_told_with_its_limit_and_a_code_of_its_own() {
        assert_eq!(words(1, 20_000), (TIME, "one of its scripts was still running after 20 seconds, the most one may take".to_owned()));
        assert_eq!(words(2, 256 << 20), (MEMORY, "its scripts took more than 256 MB of memory, the most they may have".to_owned()));
        assert_eq!(words(2, 0).0, MEMORY);
        let page = page("its <b>scripts</b> & more");
        assert!(page.contains("<p>Its &lt;b>scripts&lt;/b> &amp; more.</p>") && !page.contains("<script"), "{page}");
    }
}
