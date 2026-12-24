//! A panic in a native function a script called: an error of that script's, where it ended the process.
//!
//! What the engines' glue calls (the native DOM's `lfdom_*`, the canvases', the images') is `extern "C"`, and a panic that
//! reaches the edge of such a function aborts. Each is caught inside instead (`kept`): it answers nothing (an id of 0, no
//! text, no list), the glue goes on, frees what it holds, and throws in place of the answer (`told` in dombind.c,
//! `caught` for V8, JavaScriptCore and Hermes, whose glue is Rust). The error says "internal error" and no more: a
//! panic's text may hold a path, or a piece of another page. That text goes where every panic's does, to the process's
//! hook (stderr, FrogLight's report).
//!
//! What a panic leaves: borrows and locks are given back as the stack unwinds. Of the locks taken under a script's call,
//! IndexedDB's, Web Crypto's, the ports', the workers' and the code cache's keys are taken even poisoned; the network's
//! are held over moves alone, where nothing panics. The tree is linked one node at a time and a record is pushed whole:
//! what a stopped function changed stays, the counts it had raised are put back (`Dom::settle`).

use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

/// All the script is told.
pub(crate) const MESSAGE: &str = "internal error";

/// How many panics `kept` caught in this process: what a call pays is this read, and past 0 only `lfjs_panicked`'s.
#[allow(non_upper_case_globals)]
#[unsafe(no_mangle)]
pub static lfjs_panics: AtomicU32 = AtomicU32::new(0);

thread_local! {
    /// A function under the call being answered panicked: its glue has yet to throw.
    static UNTOLD: Cell<bool> = const { Cell::new(false) };
}

/// Whether a function under the call being answered panicked, asked once (dombind.c, when `lfjs_panics` is not 0).
#[unsafe(no_mangle)]
pub extern "C" fn lfjs_panicked() -> u32 {
    UNTOLD.take() as u32
}

/// What a function that panicked answers its glue.
pub(crate) trait Nothing {
    const NOTHING: Self;
}

macro_rules! nothing {
    ($($t:ty => $v:expr),*) => {
        $(impl Nothing for $t {
            const NOTHING: Self = $v;
        })*
    };
}
nothing!(() => (), u32 => 0, i64 => 0, f64 => 0.0);

impl<T> Nothing for *const T {
    const NOTHING: Self = std::ptr::null();
}

fn run<T>(name: &'static str, f: impl FnOnce() -> T) -> Option<T> {
    let done = catch_unwind(AssertUnwindSafe(|| {
        #[cfg(test)]
        trip(name);
        f()
    }));
    if done.is_err() {
        say(name);
    }
    done.ok()
}

/// The function's name after the panic's own line (an output that is gone takes nothing).
fn say(name: &str) {
    use std::io::Write;
    let _ = writeln!(std::io::stderr(), "lilyframe_jsbridge: {name} panicked: its script gets an error");
}

/// `f`, the body of a function C calls: nothing when it panics, after `settle`, and the glue is to throw.
pub(crate) fn kept<T: Nothing>(name: &'static str, f: impl FnOnce() -> T, settle: impl FnOnce()) -> T {
    run(name, f).unwrap_or_else(|| {
        settle();
        UNTOLD.set(true);
        lfjs_panics.fetch_add(1, Relaxed);
        T::NOTHING
    })
}

/// `f`, a function a script calls: None when it panicked, or one under it did (its answer is made of nothing then).
pub(crate) fn caught<T>(name: &'static str, f: impl FnOnce() -> T) -> Option<T> {
    let done = run(name, f);
    let under = lfjs_panics.load(Relaxed) != 0 && UNTOLD.take();
    done.filter(|_| !under)
}

#[cfg(test)]
thread_local! {
    /// The function whose next call panics, on this thread.
    pub(crate) static TRIP: Cell<&'static str> = const { Cell::new("") };
}

#[cfg(test)]
pub(crate) fn trip(name: &'static str) {
    if TRIP.get() == name {
        TRIP.set("");
        panic!("/a/path/of/the/machine: {name}");
    }
}
