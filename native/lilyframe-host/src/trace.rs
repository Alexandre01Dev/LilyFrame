//! `FROG_TRACE_COMPILES=1`: each time scripts' changes reach the page, what it cost (milliseconds by phase, the
//! process's private bytes), on stderr.

use std::sync::OnceLock;

/// Whether the trace is on.
pub fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("FROG_TRACE_COMPILES").is_some())
}

/// Whether `FROG_TRACE_LAYOUT` is set: each question of a script about the layout that takes over 2 ms, on stderr. Read
/// once: a script asks thousands of them at a time.
pub fn layout() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("FROG_TRACE_LAYOUT").is_some())
}

/// Whether `LF_TRACE_LIVE` is set: what each change of a live page's DOM cost on its way to the view (its places, the
/// view's rebase, the element places synced), on stderr. Read once: the per-change paths ask it at every batch.
pub fn live() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LF_TRACE_LIVE").is_some())
}

static MARK: OnceLock<fn(&str)> = OnceLock::new();

/// What `mark` calls: a host that traces its start (FrogLight's `FROGLIGHT_TRACE_START`).
pub fn set_mark(says: fn(&str)) {
    let _ = MARK.set(says);
    lilyframe_compiler::site::set_mark(says);
}

/// A step of a page's first frame done, said to the host that traces its start.
pub fn mark(step: &str) {
    if let Some(says) = MARK.get() {
        says(step);
    }
}

/// The process's private bytes (committed), in MB; 0 where not reported.
pub fn private_mb() -> f64 {
    #[cfg(windows)]
    {
        #[repr(C)]
        #[derive(Default)]
        struct Counters {
            cb: u32,
            page_faults: u32,
            peak_working_set: usize,
            working_set: usize,
            quota_peak_paged: usize,
            quota_paged: usize,
            quota_peak_non_paged: usize,
            quota_non_paged: usize,
            pagefile: usize,
            peak_pagefile: usize,
            private_usage: usize,
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetCurrentProcess() -> *mut core::ffi::c_void;
            fn K32GetProcessMemoryInfo(process: *mut core::ffi::c_void, counters: *mut Counters, cb: u32) -> i32;
        }
        let mut c = Counters { cb: size_of::<Counters>() as u32, ..Default::default() };
        // SAFETY: the counters are sized by cb, the process handle is the pseudo-handle.
        if unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) } != 0 {
            return c.private_usage as f64 / 1048576.0;
        }
    }
    0.0
}
