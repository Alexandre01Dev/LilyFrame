//! A page that failed: a panic in the work on its content (its opening, its scripts' changes compiled, its styles, its
//! layout, its drawing) ends that page, not the program. Its view, half changed perhaps, is dropped with its scripts and
//! their world and never shown again; a page that says so is shown in its place, until the host loads one.
//!
//! A host that shows pages to someone asks for it once (`keep_going`), opens a page through `opening`, gives it its turns
//! through `during`, replaces the page of a turn that failed (`replace`) before it asks anything else of it, and tells
//! its program (`View::just_failed`, `tell`). One that captures, tests or measures a page does not ask to go on: a panic
//! there ends the run, as before.
//!
//! The panic's own line and its black box report come from the process's hook (blackbox.rs), before anything here. No
//! page is loaded again by itself. If the page shown instead fails too, nothing is shown (`View::failed` 2); a third
//! failure is no page's, and goes on as a panic does.

use std::any::Any;
use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use crate::Opened;
use crate::view::{View, ViewOptions};

/// Whether the program outlives its pages (`keep_going`).
static GOES_ON: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// The innermost stage a panic went through since it was last asked (`during`).
    static STOPPED: Cell<Option<&'static str>> = const { Cell::new(None) };
}

/// From now on a page's panic ends the page (`during`), in the whole process.
pub fn keep_going() {
    GOES_ON.store(true, Relaxed);
}

/// A stage of the work that changes a page, from `stage` to its drop.
pub(crate) struct Stage(&'static str);

/// The work called `name` begins: a panic that goes through it leaves the page half changed, wherever it is caught. A
/// script's question to its page is answered under the bridge, which lets no panic through: the script gets an error
/// and goes on, and the turn it ran in is the page's last (`during`).
pub(crate) fn stage(name: &'static str) -> Stage {
    let stage = Stage(name);
    #[cfg(debug_assertions)]
    fault::at(name);
    stage
}

impl Drop for Stage {
    fn drop(&mut self) {
        if std::thread::panicking() {
            let _ = STOPPED.try_with(|s| s.set(s.get().or(Some(self.0))));
        }
    }
}

/// A turn that failed: the panic that ended it, or None when one was caught within it; the stage it stopped.
pub struct Broken(Option<Box<dyn Any + Send>>, &'static str);

/// What `turn`, some of a page's work, gives; `Broken` when a panic stopped it, or stopped a stage of it. (A host that did
/// not ask to go on: the panic goes on.)
pub fn during<R>(turn: impl FnOnce() -> R) -> Result<R, Broken> {
    if !GOES_ON.load(Relaxed) {
        return Ok(turn());
    }
    attempt(turn).map_err(|broken| {
        say(format_args!("lilyframe: a panic in the page's {}: the page is shown no more", broken.1));
        broken
    })
}

/// `during` for a host that catches in any case (the C ABI's calls, ffi.rs).
pub(crate) fn attempt<R>(turn: impl FnOnce() -> R) -> Result<R, Broken> {
    // (A turn of a view's page may be within one of its window's: each its own.)
    let (around, call) = (STOPPED.take(), crate::scripts::call_under_way());
    let done = catch_unwind(AssertUnwindSafe(turn));
    let stopped = STOPPED.replace(around);
    let panic = match (done, stopped) {
        (Ok(done), None) => return Ok(done),
        (Ok(_), Some(_)) => None,
        (Err(panic), _) => Some(panic),
    };
    lilyframe_compiler::after_panic();
    crate::scripts::back_to_call(call);
    Err(Broken(panic, stopped.unwrap_or("turn")))
}

/// (An output that is gone takes nothing.)
fn say(line: std::fmt::Arguments) {
    use std::io::Write;
    let _ = writeln!(std::io::stderr(), "{line}");
}

/// The page of a turn that failed gone: `view` is that of the page that says so, its scripts and then their world let go
/// after the view they were of. The window's title, its title bar, its screen and its zoom stay.
pub fn replace<S, W>(view: &mut View, scripts: &mut S, no_scripts: S, world: &mut Option<W>, broken: Broken) {
    if view.failed >= 2 {
        resume_unwind(broken.0.unwrap_or_else(|| Box::new("the page fails again and again")));
    }
    let size = (f64::from(view.bounds.w), f64::from(view.bounds.h));
    let mut next = page(Some(view.options.clone()), size);
    // (What it was said of its page stands: the page that says so fails unheard.)
    (next.failed, next.failure_told) = (view.failed + 1, view.failed > 0 && view.failure_told);
    next.page_serial = view.page_serial + 1;
    (next.app_window, next.document_title, next.screen) = (view.app_window.take(), view.document_title.take(), view.screen);
    next.motion_virtual_clock = view.motion_virtual_clock;
    next.set_zoom(view.zoom());
    let_go(std::mem::replace(view, next));
    let_go(std::mem::replace(scripts, no_scripts));
    let_go(world.take());
}

/// Dropped, whatever state a panic left it in.
fn let_go<T>(of_the_page: T) {
    let _ = catch_unwind(AssertUnwindSafe(|| drop(of_the_page)));
}

/// What `open` opens; when it panics, the page that says so.
pub fn opening(options: Option<ViewOptions>, size: (f64, f64), open: impl FnOnce() -> Result<Opened, String>) -> Result<Opened, String> {
    let opened = during(|| {
        let _stage = stage("opening");
        open()
    });
    opened.unwrap_or_else(|_| {
        let mut view = page(options, size);
        view.failed = 1;
        let (images, meta) = Default::default();
        Ok(Opened { view, images, meta, viewport: size, scripts: Vec::new(), dom: None, live: None, site: None })
    })
}

/// The page's main process told that it failed, as Electron's `render-process-gone` (the page of this thread's link:
/// `electron::with_page`). 101 is what a panic ends a process with.
pub fn tell() {
    crate::electron::send_event("{\"ev\":\"render-process-gone\",\"reason\":\"crashed\",\"exitCode\":101}");
}

/// What is shown for a page that failed. (Its whole window can be dragged where the page drew the title bar.)
const PAGE: &str = "<!doctype html><html lang=en><head><style>\
    :root { color-scheme: light dark; background: Canvas; color: CanvasText; font: 14px/20px system-ui, sans-serif }\
    body { margin: 0; min-height: 100vh; display: flex; align-items: center; justify-content: center; -webkit-app-region: drag }\
    p { margin: 24px; text-align: center }\
    </style></head><body><p>This page has stopped working.</p></body></html>";

fn page(options: Option<ViewOptions>, (width, height): (f64, f64)) -> View {
    let (width, height) = if width > 0.0 && height > 0.0 { (width, height) } else { (800.0, 600.0) };
    let mut site = crate::live::LiveSite::open_data_frame(".", ".", PAGE, false, "about:blank", false, width, height, None);
    site.compile().and_then(|bundle| crate::open_bundle(bundle, options)).map(|opened| opened.view).expect("the page shown for one that failed")
}

/// A panic a test asks for, at the start of a stage: this crate's own, or one that runs a program made of it
/// (LILYFRAME_FAULT). No release build has it.
#[cfg(debug_assertions)]
pub mod fault {
    use std::cell::RefCell;

    thread_local! {
        /// The stage, how many more times it is let go by, then how many times it panics.
        static ARMED: RefCell<Option<(String, u32, u32)>> = const { RefCell::new(None) };
    }

    /// This thread's stage `name` panics `times` times, after it went by `after` times.
    pub fn arm(name: &str, after: u32, times: u32) {
        ARMED.set(Some((name.to_owned(), after, times)));
    }

    /// `arm`, on any thread, as LILYFRAME_FAULT says: `<stage> <after> <times>`, once for the process.
    fn asked(name: &str) -> bool {
        static LEFT: std::sync::OnceLock<Option<std::sync::Mutex<(String, u32, u32)>>> = std::sync::OnceLock::new();
        let left = LEFT.get_or_init(|| {
            let text = std::env::var("LILYFRAME_FAULT").ok()?;
            let mut words = text.split(' ');
            let mut next = || words.next().map(str::to_owned);
            Some(std::sync::Mutex::new((next()?, next()?.parse().ok()?, next()?.parse().ok()?)))
        });
        left.as_ref().is_some_and(|left| due(&mut left.lock().unwrap_or_else(|e| e.into_inner()), name))
    }

    fn due(armed: &mut (String, u32, u32), name: &str) -> bool {
        let (stage, after, times) = armed;
        if stage != name || *times == 0 {
            return false;
        }
        if *after > 0 {
            *after -= 1;
            return false;
        }
        *times -= 1;
        true
    }

    pub(super) fn at(name: &str) {
        if ARMED.with_borrow_mut(|armed| armed.as_mut().is_some_and(|armed| due(armed, name))) || asked(name) {
            panic!("a fault a test asked for, in {name}");
        }
    }
}

#[cfg(test)]
#[path = "failed_tests.rs"]
mod tests;
