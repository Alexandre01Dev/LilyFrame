//! What a window does while its loop sleeps in AppKit's wait (macOS). On macOS 27 that wait gives a wake posted by another
//! thread on the screen's next tick alone: the picture of a page in a view, whole 4 ms after the event it answers, lay there
//! for as long again and was seen a refresh later. A block of the main queue runs in the middle of the same wait. (A page
//! host, which has no event to hear, waits otherwise: page_wait.rs.)

use std::cell::Cell;
use std::ffi::c_void;
use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicBool, Ordering::AcqRel, Ordering::Release};

#[link(name = "System", kind = "dylib")]
unsafe extern "C" {
    static _dispatch_main_q: c_void;
    fn dispatch_async_f(queue: *const c_void, context: *mut c_void, work: extern "C" fn(*mut c_void));
}

thread_local! {
    static WORK: Cell<Option<*mut (dyn FnMut() + 'static)>> = const { Cell::new(None) };
}

/// Whether a block is on its way.
static ASKED: AtomicBool = AtomicBool::new(false);

/// Something came for the window, on any thread: `work` is done now if the loop sleeps (`sleep`). (Awake, it finds it at its
/// next turn, for which it is woken as ever.)
pub fn came() {
    if !ASKED.swap(true, AcqRel) {
        // SAFETY: the system's main queue; a function that takes nothing.
        unsafe { dispatch_async_f(&raw const _dispatch_main_q, std::ptr::null_mut(), run) };
    }
}

extern "C" fn run(_: *mut c_void) {
    ASKED.store(false, Release);
    // (Taken out while it works: what it calls may turn the run loop.)
    if let Some(work) = WORK.with(Cell::take) {
        // SAFETY: set by `sleep` on this thread, which holds the borrow until it has taken the pointer back.
        let done = std::panic::catch_unwind(AssertUnwindSafe(|| unsafe { (*work)() }));
        if done.is_ok() {
            WORK.with(|w| w.set(Some(work)));
        }
    }
}

/// `wait`, the main thread's, with `work` done in the middle of it each time something comes.
pub fn sleep(work: &mut dyn FnMut(), wait: impl FnOnce()) {
    struct Over;
    impl Drop for Over {
        fn drop(&mut self) {
            WORK.with(|w| w.set(None));
        }
    }
    // SAFETY: only the lifetime is changed: the pointer is forgotten when this returns (`Over`), the borrow still held.
    let work = unsafe { std::mem::transmute::<*mut (dyn FnMut() + '_), *mut (dyn FnMut() + 'static)>(work) };
    WORK.with(|w| w.set(Some(work)));
    let _over = Over;
    wait();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_comes_is_worked_on_in_a_sleep_alone_and_once_for_many() {
        let mut times = 0;
        // (Awake: nothing to do it.)
        run(std::ptr::null_mut());
        sleep(&mut || times += 1, || {
            run(std::ptr::null_mut());
            run(std::ptr::null_mut());
        });
        run(std::ptr::null_mut());
        assert_eq!(times, 2);
        came();
        came();
        assert!(ASKED.load(std::sync::atomic::Ordering::Acquire), "one block for both");
    }

    #[test]
    fn a_work_that_turns_the_loop_is_not_begun_again_in_itself() {
        let mut times = 0;
        sleep(
            &mut || {
                times += 1;
                run(std::ptr::null_mut());
            },
            || run(std::ptr::null_mut()),
        );
        assert_eq!(times, 1);
    }
}
