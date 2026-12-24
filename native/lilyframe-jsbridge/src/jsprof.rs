//! `LFJS_JS_PROFILE=<seconds>` (V8): a sampling profiler of a world's JavaScript, from that many seconds after the
//! first world is made (as the host starts) (0: from the start; a menu's profile leaves the start-up out). About every millisecond a thread of its own
//! asks V8 to interrupt the world's script (`request_interrupt`, thread-safe); the interrupt, on the world's thread
//! between two of its instructions, reads its stack (`StackTrace::current_stack_trace`) and counts each function there:
//! once for its own time (the innermost) and once per sample for its inclusive time. When the world ends, the functions
//! that took the most are printed on the error stream (name, script, line). Off by default; costs nothing when off.
//! Only JavaScript is seen: asked only while the host's entry into the world is in progress (`running`), a sample lands
//! at the script's next instruction; the time of a native call (the host's answer to `__lily_host`, a DOM primitive)
//! goes to the function that made it.

use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Default)]
pub struct Profile {
    counts: Mutex<Counts>,
    stop: AtomicBool,
    /// Whether the host's entry into the world is in progress: sampled only then (an interrupt asked meanwhile would wait
    /// for the next script and be counted there).
    running: AtomicBool,
}

impl Profile {
    pub fn running(&self, on: bool) {
        self.running.store(on, Ordering::SeqCst);
    }
}

#[derive(Default)]
struct Counts {
    samples: u64,
    own: HashMap<String, u64>,
    total: HashMap<String, u64>,
}

/// When sampling starts: the process's start plus LFJS_JS_PROFILE's seconds.
fn starts_at() -> std::time::Instant {
    static AT: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    *AT.get_or_init(|| {
        let delay = std::env::var("LFJS_JS_PROFILE").ok().and_then(|v| v.trim().parse::<f64>().ok()).unwrap_or(0.0).max(0.0);
        // (From the first world profiled, made as the host starts.)
        std::time::Instant::now() + Duration::from_secs_f64(delay)
    })
}

pub fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("LFJS_JS_PROFILE").is_ok_and(|v| !v.trim().is_empty() && v.trim() != "0"))
}

/// Starts sampling the isolate behind `handle`; the profile, to print when the world ends (`report`).
pub fn start(handle: v8::IsolateHandle) -> Arc<Profile> {
    let profile = Arc::new(Profile::default());
    // (Kept for the process: an interrupt may still be in flight when the world ends.)
    let data = Arc::into_raw(profile.clone()) as *mut c_void as usize;
    let p = profile.clone();
    let _ = std::thread::Builder::new().name("lfjs-js-profile".into()).spawn(move || {
        let at = starts_at();
        while !p.stop.load(Ordering::SeqCst) {
            if std::time::Instant::now() >= at && p.running.load(Ordering::SeqCst) && !handle.request_interrupt(sample, data as *mut c_void) {
                return;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    });
    profile
}

unsafe extern "C" fn sample(mut isolate: v8::UnsafeRawIsolatePtr, data: *mut c_void) {
    // SAFETY: the profile given to `start`, kept for the process.
    let profile = unsafe { &*(data as *const Profile) };
    if profile.stop.load(Ordering::SeqCst) {
        return;
    }
    // SAFETY: V8 runs the interrupt on the isolate's thread, inside its lock, between two instructions.
    let isolate = unsafe { v8::Isolate::ref_from_raw_isolate_ptr_mut(&mut isolate) };
    v8::scope!(let hs, isolate);
    // SAFETY: a handle scope with or without a context is the same object (its context type a marker); the script
    // interrupted runs in its context, which V8 knows, and reading the stack needs none.
    let scope: &v8::PinScope<'_, '_> = unsafe { &*(&*hs as *const v8::PinScope<'_, '_, ()> as *const v8::PinScope<'_, '_>) };
    let Some(trace) = v8::StackTrace::current_stack_trace(scope, 32) else { return };
    let mut frames = Vec::new();
    for i in 0..trace.get_frame_count() {
        let Some(f) = trace.get_frame(scope, i) else { continue };
        let name = f.get_function_name(scope).map(|s| s.to_rust_string_lossy(scope)).filter(|s| !s.is_empty()).unwrap_or_else(|| "(anonymous)".into());
        let script = f.get_script_name(scope).map(|s| s.to_rust_string_lossy(scope)).unwrap_or_default();
        let script = script.rsplit(['/', '\\']).next().unwrap_or("").chars().take(60).collect::<String>();
        frames.push(format!("{name} {script}:{}", f.get_line_number()));
    }
    if frames.is_empty() {
        return;
    }
    let mut c = profile.counts.lock().unwrap_or_else(|e| e.into_inner());
    c.samples += 1;
    *c.own.entry(frames[0].clone()).or_default() += 1;
    let mut seen = HashSet::new();
    for f in frames {
        if seen.insert(f.clone()) {
            *c.total.entry(f).or_default() += 1;
        }
    }
}

/// Stops sampling and prints what took the most (`what`: the world's name).
pub fn report(profile: &Profile, what: &str) {
    profile.stop.store(true, Ordering::SeqCst);
    let c = profile.counts.lock().unwrap_or_else(|e| e.into_inner());
    if c.samples == 0 {
        return;
    }
    let pct = |n: u64| 100.0 * n as f64 / c.samples as f64;
    let mut out = format!("lfjs js profile ({what}): {} samples (about one per millisecond of script)\n  own:\n", c.samples);
    let mut own: Vec<_> = c.own.iter().collect();
    own.sort_by(|a, b| b.1.cmp(a.1));
    for (name, n) in own.iter().take(40) {
        out.push_str(&format!("  {:>6.1}%  {name}\n", pct(**n)));
    }
    out.push_str("  inclusive:\n");
    let mut total: Vec<_> = c.total.iter().collect();
    total.sort_by(|a, b| b.1.cmp(a.1));
    for (name, n) in total.iter().take(60) {
        out.push_str(&format!("  {:>6.1}%  {name}\n", pct(**n)));
    }
    eprintln!("{}", out.trim_end());
}
