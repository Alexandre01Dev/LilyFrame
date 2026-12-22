//! A page host's wait for news (macOS). Its window is never shown: its input, its answers and its commands come by its
//! link, from other threads. AppKit's wait, the engine's, gave such a wake only on a beat of 8 ms once the engine had its
//! window (posted 0.3 ms into a wait, seen 7.9 ms later, measured on macOS 27): a page that asked for twenty answers in
//! turn paid it twenty times. The run loop itself, woken by a source of its own, sees it in 0.03 ms; the loop's next turn
//! pumps AppKit's events as always.

use std::ffi::c_void;
use std::sync::OnceLock;
use std::time::Duration;

#[repr(C)]
struct SourceContext {
    version: isize,
    info: *mut c_void,
    // (retain, release, copyDescription, equal, hash, schedule, cancel.)
    unused: [*const c_void; 7],
    perform: extern "C" fn(*mut c_void),
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFRunLoopDefaultMode: *const c_void;
    fn CFRunLoopGetCurrent() -> *mut c_void;
    fn CFRunLoopRunInMode(mode: *const c_void, seconds: f64, after_one_source: u8) -> i32;
    fn CFRunLoopWakeUp(run_loop: *mut c_void);
    fn CFRunLoopAddSource(run_loop: *mut c_void, source: *mut c_void, mode: *const c_void);
    fn CFRunLoopSourceCreate(allocator: *const c_void, order: isize, context: *mut SourceContext) -> *mut c_void;
    fn CFRunLoopSourceSignal(source: *mut c_void);
}

/// A thread's run loop and the source that wakes it, both for the rest of the process.
struct Wait {
    run_loop: *mut c_void,
    source: *mut c_void,
}

// SAFETY: a source is signalled and a run loop woken from any thread (their documentation); nothing else is done with
// them from another than theirs.
unsafe impl Send for Wait {}
unsafe impl Sync for Wait {}

extern "C" fn nothing(_: *mut c_void) {}

impl Wait {
    /// This thread's.
    fn new() -> Option<Wait> {
        let mut context = SourceContext { version: 0, info: std::ptr::null_mut(), unused: [std::ptr::null(); 7], perform: nothing };
        // SAFETY: the context is copied; the thread's run loop is its own and keeps the source.
        unsafe {
            let run_loop = CFRunLoopGetCurrent();
            let source = CFRunLoopSourceCreate(std::ptr::null(), 0, &mut context);
            if run_loop.is_null() || source.is_null() {
                return None;
            }
            CFRunLoopAddSource(run_loop, source, kCFRunLoopDefaultMode);
            Some(Wait { run_loop, source })
        }
    }

    /// Until a wake (one that came just before counts), an event of the system's, or `time` passes. On its thread.
    fn wait(&self, time: Duration) {
        // SAFETY: this thread's run loop, in a mode of the system's; what it autoreleases goes with the pool.
        crate::view_surface::objc::autoreleased(|| unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode, time.as_secs_f64(), 1) });
    }

    fn wake(&self) {
        // SAFETY: both live as long as the process.
        unsafe {
            CFRunLoopSourceSignal(self.source);
            CFRunLoopWakeUp(self.run_loop);
        }
    }
}

static PAGE: OnceLock<Wait> = OnceLock::new();

/// The page host's loop, this thread's, waits so from now on.
pub fn start() {
    if PAGE.get().is_none()
        && let Some(wait) = Wait::new() {
        let _ = PAGE.set(wait);
    }
}

/// Waits so, when this process's loop does (`start`): false otherwise, nothing waited.
pub fn wait(time: Duration) -> bool {
    PAGE.get().is_some_and(|p| {
        p.wait(time);
        true
    })
}

/// The run loop's turn without a wait: what the system's frameworks have for this thread (a film's frames, a dispatch to
/// the main queue). What the engine's event pump does, for a process with no event to pump (`no_window`).
pub fn turn() {
    // SAFETY: as `wait`.
    crate::view_surface::objc::autoreleased(|| unsafe { CFRunLoopRunInMode(kCFRunLoopDefaultMode, 0.0, 0) });
}

/// Wakes that wait, from any thread: false when there is none.
pub fn wake() -> bool {
    PAGE.get().is_some_and(|p| {
        p.wake();
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    const LONG: Duration = Duration::from_secs(20);

    #[test]
    fn a_wake_ends_the_wait_from_another_thread_or_just_before_it() {
        let wait = std::sync::Arc::new(Wait::new().unwrap());
        let begun = Instant::now();
        // (Posted before the wait: not slept through.)
        wait.wake();
        wait.wait(LONG);
        for after in [0, 1, 5] {
            let other = wait.clone();
            let thread = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(after));
                other.wake();
            });
            wait.wait(LONG);
            thread.join().unwrap();
        }
        assert!(begun.elapsed() < LONG, "a wait lasted its whole time: {:?}", begun.elapsed());
    }

    #[test]
    fn nothing_said_it_lasts_its_time() {
        let wait = Wait::new().unwrap();
        let begun = Instant::now();
        wait.wait(Duration::from_millis(30));
        assert!(begun.elapsed() >= Duration::from_millis(29), "{:?}", begun.elapsed());
    }
}
