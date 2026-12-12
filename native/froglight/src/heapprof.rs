//! FROG_HEAP_PROFILE=1: a sampling profiler of this process's Rust heap (the compiler, the host, the core, FrogLight),
//! to see where a page's memory goes. Every 64 KB allocated, the allocation being made has its call stack taken
//! (RtlCaptureStackBackTrace); at the end the samples still alive are summed by the first frame outside the allocator
//! and the standard library (names from the PDB through dbghelp: build with CARGO_PROFILE_RELEASE_DEBUG=1). Off by
//! default; when off it costs one load per allocation. No crate, Windows only.

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicIsize, AtomicU8, AtomicUsize, Ordering::Relaxed};

pub struct Profiler;

const SAMPLE: isize = 64 * 1024;
const FRAMES: usize = 24;
/// 0 not checked yet, 1 off, 2 on, 3 counting only (FROG_MEMORY_MAP: the live and peak bytes, no samples).
static STATE: AtomicU8 = AtomicU8::new(0);
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
static COUNTDOWN: AtomicIsize = AtomicIsize::new(SAMPLE);

struct Sample {
    size: usize,
    frames: [usize; FRAMES],
}

static SAMPLES: Mutex<Option<HashMap<usize, Sample>>> = Mutex::new(None);
/// Every sample taken since the last report, freed or not: where the memory went that a click or a frame allocated
/// and gave back (a transient peak the live samples no longer show). Bounded; past it, the oldest are kept.
static CHURN: Mutex<Vec<Sample>> = Mutex::new(Vec::new());
const CHURN_KEPT: usize = 1 << 16;
/// The samples alive when the live bytes last reached a new peak (taken again each time the peak grows by
/// `PEAK_STEP`): what holds the memory at the peak, which the samples alive at the end no longer show.
static AT_PEAK: Mutex<Vec<(usize, [usize; FRAMES])>> = Mutex::new(Vec::new());
static AT_PEAK_LIVE: AtomicUsize = AtomicUsize::new(0);
const PEAK_STEP: usize = 4 << 20;

thread_local! {
    static INSIDE: Cell<bool> = const { Cell::new(false) };
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetEnvironmentVariableA(name: *const u8, buffer: *mut u8, size: u32) -> u32;
    fn RtlCaptureStackBackTrace(skip: u32, count: u32, frames: *mut *mut c_void, hash: *mut u32) -> u16;
    fn GetCurrentProcess() -> *mut c_void;
}

fn env_on(name: &core::ffi::CStr) -> bool {
    let mut b = [0u8; 4];
    // SAFETY: a NUL-terminated name and a 4-byte buffer; allocates nothing.
    let n = unsafe { GetEnvironmentVariableA(name.as_ptr().cast(), b.as_mut_ptr(), 4) };
    n > 0 && b[0] != b'0'
}

fn state() -> u8 {
    match STATE.load(Relaxed) {
        0 => {
            let s = if env_on(c"FROG_HEAP_PROFILE") {
                2
            } else if env_on(c"FROG_MEMORY_MAP") {
                3
            } else {
                1
            };
            STATE.store(s, Relaxed);
            s
        }
        s => s,
    }
}

pub fn on() -> bool {
    state() == 2
}

/// The Rust heap's live bytes now and at their peak (FROG_HEAP_PROFILE or FROG_MEMORY_MAP; 0 otherwise).
pub fn live() -> usize {
    LIVE.load(Relaxed)
}

pub fn peak() -> usize {
    PEAK.load(Relaxed)
}

fn count(ptr: *mut u8, size: usize) {
    if !ptr.is_null() {
        let live = LIVE.fetch_add(size, Relaxed) + size;
        PEAK.fetch_max(live, Relaxed);
    }
}

fn record(ptr: *mut u8, size: usize) {
    if ptr.is_null() {
        return;
    }
    let live = LIVE.fetch_add(size, Relaxed) + size;
    PEAK.fetch_max(live, Relaxed);
    if live >= AT_PEAK_LIVE.load(Relaxed) + PEAK_STEP {
        snapshot_peak(live);
    }
    if COUNTDOWN.fetch_sub(size as isize, Relaxed) - (size as isize) > 0 {
        return;
    }
    COUNTDOWN.store(SAMPLE, Relaxed);
    INSIDE.with(|inside| {
        if inside.get() {
            return;
        }
        inside.set(true);
        let mut frames = [std::ptr::null_mut::<c_void>(); FRAMES];
        // SAFETY: a buffer of FRAMES pointers.
        unsafe { RtlCaptureStackBackTrace(2, FRAMES as u32, frames.as_mut_ptr(), std::ptr::null_mut()) };
        let mut sample = Sample { size, frames: [0; FRAMES] };
        for (i, f) in frames.iter().enumerate() {
            sample.frames[i] = *f as usize;
        }
        if let Ok(mut churn) = CHURN.lock()
            && churn.len() < CHURN_KEPT
        {
            churn.push(Sample { size: sample.size, frames: sample.frames });
        }
        if let Ok(mut map) = SAMPLES.lock() {
            map.get_or_insert_with(HashMap::new).insert(ptr as usize, sample);
        }
        inside.set(false);
    });
}

/// The samples alive now, kept as those of the peak (`AT_PEAK`).
fn snapshot_peak(live: usize) {
    INSIDE.with(|inside| {
        if inside.get() {
            return;
        }
        inside.set(true);
        AT_PEAK_LIVE.store(live, Relaxed);
        if let (Ok(map), Ok(mut at)) = (SAMPLES.lock(), AT_PEAK.lock()) {
            at.clear();
            if let Some(m) = map.as_ref() {
                at.extend(m.values().map(|s| (s.size, s.frames)));
            }
        }
        inside.set(false);
    });
}

fn forget(ptr: *mut u8, size: usize) {
    LIVE.fetch_sub(size, Relaxed);
    INSIDE.with(|inside| {
        if inside.get() {
            return;
        }
        inside.set(true);
        if let Ok(mut map) = SAMPLES.lock() {
            if let Some(m) = map.as_mut() {
                m.remove(&(ptr as usize));
            }
        }
        inside.set(false);
    });
}

unsafe impl GlobalAlloc for Profiler {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(layout) };
        match state() {
            2 => record(p, layout.size()),
            3 => count(p, layout.size()),
            _ => {}
        }
        p
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(layout) };
        match state() {
            2 => record(p, layout.size()),
            3 => count(p, layout.size()),
            _ => {}
        }
        p
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        match state() {
            2 => forget(ptr, layout.size()),
            3 => {
                LIVE.fetch_sub(layout.size(), Relaxed);
            }
            _ => {}
        }
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let s = state();
        if s == 2 {
            forget(ptr, layout.size());
        }
        let p = unsafe { System.realloc(ptr, layout, new_size) };
        if s == 2 {
            record(if p.is_null() { ptr } else { p }, if p.is_null() { layout.size() } else { new_size });
        } else if s == 3 && !p.is_null() {
            LIVE.fetch_sub(layout.size(), Relaxed);
            count(p, new_size);
        }
        p
    }
}

#[repr(C)]
struct SymbolInfo {
    size_of_struct: u32,
    type_index: u32,
    reserved: [u64; 2],
    index: u32,
    size: u32,
    mod_base: u64,
    flags: u32,
    value: u64,
    address: u64,
    register: u32,
    scope: u32,
    tag: u32,
    name_len: u32,
    max_name_len: u32,
    name: [u8; 512],
}

#[link(name = "dbghelp")]
unsafe extern "system" {
    fn SymInitialize(process: *mut c_void, search: *const u8, invade: i32) -> i32;
    fn SymFromAddr(process: *mut c_void, address: u64, displacement: *mut u64, symbol: *mut SymbolInfo) -> i32;
    fn SymSetOptions(options: u32) -> u32;
}

pub(crate) fn name_of(process: *mut c_void, address: usize) -> String {
    let mut info: SymbolInfo = unsafe { std::mem::zeroed() };
    info.size_of_struct = 88; // sizeof(SYMBOL_INFO), its Name[1] included
    info.max_name_len = 511;
    let mut displacement = 0u64;
    // SAFETY: a zeroed SYMBOL_INFO with room for its name.
    if unsafe { SymFromAddr(process, address as u64, &mut displacement, &mut info) } != 0 {
        let n = (info.name_len as usize).min(511);
        String::from_utf8_lossy(&info.name[..n]).into_owned()
    } else {
        format!("{address:#x}")
    }
}

/// Frames that say nothing of who wanted the memory.
fn plumbing(name: &str) -> bool {
    name.starts_with("alloc::")
        || name.starts_with("core::")
        || name.starts_with("std::")
        || name.starts_with("hashbrown::")
        || name.starts_with("froglight::heapprof")
        || name.contains("__rust")
        || name.starts_with("<alloc::")
        || name.starts_with("<core::")
        || name.starts_with("<std::")
        || name.starts_with("<hashbrown::")
        || name.contains("RawVec")
        || name.contains("Vec<")
        || name.contains("String")
        || name.starts_with("0x")
}

/// The samples still alive, summed by who asked for them (the first frame outside the plumbing, and its caller). What
/// it allocates itself is not sampled; the thread samples and forgets again after it (FROG_MEMORY_MAP_AT reports while
/// the page runs on: left inside, the main thread's later frees would leave their samples behind, and its later
/// allocations would go unsampled).
pub fn report() {
    if !on() {
        return;
    }
    INSIDE.with(|inside| inside.set(true));
    report_inside();
    INSIDE.with(|inside| inside.set(false));
}

fn report_inside() {
    let samples: Vec<(usize, [usize; FRAMES])> = match SAMPLES.lock() {
        Ok(map) => map.as_ref().map(|m| m.values().map(|s| (s.size, s.frames)).collect()).unwrap_or_default(),
        Err(_) => return,
    };
    // SAFETY: the current process; symbols from the PDB beside the executable.
    let process = unsafe { GetCurrentProcess() };
    // dbghelp looks in the working directory and _NT_SYMBOL_PATH: give it the executable's folder (its PDB).
    let search = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_string_lossy().into_owned()))
        .unwrap_or_default();
    let search = std::ffi::CString::new(search).unwrap_or_default();
    unsafe {
        SymSetOptions(0x2 | 0x4); // SYMOPT_UNDNAME | SYMOPT_DEFERRED_LOADS
        SymInitialize(process, search.as_ptr().cast(), 1);
    }
    let mut names: HashMap<usize, String> = HashMap::new();
    let mb = |b: usize| b as f64 / 1048576.0;
    println!(
        "heap profile: {:.1} MB live in Rust allocations (peak {:.1}), {} samples alive (one per 64 KB allocated)",
        mb(LIVE.load(Relaxed)),
        mb(PEAK.load(Relaxed)),
        samples.len()
    );
    by_sites(process, &mut names, &samples, 40, true);
    let at_peak: Vec<(usize, [usize; FRAMES])> = AT_PEAK.lock().map(|a| a.clone()).unwrap_or_default();
    if !at_peak.is_empty() {
        println!(
            "heap profile: {:.1} MB live at the peak (within {} MB of it), {} samples alive then",
            mb(AT_PEAK_LIVE.load(Relaxed)),
            PEAK_STEP >> 20,
            at_peak.len()
        );
        by_sites(process, &mut names, &at_peak, 40, false);
    }
    let churn: Vec<(usize, [usize; FRAMES])> = match CHURN.lock() {
        Ok(mut c) => c.drain(..).map(|s| (s.size, s.frames)).collect(),
        Err(_) => return,
    };
    println!(
        "heap profile: {:.1} MB allocated since the last report, freed or not ({} samples{})",
        mb(churn.iter().map(|s| s.0.max(SAMPLE as usize)).sum()),
        churn.len(),
        if churn.len() >= CHURN_KEPT { ", the first ones only" } else { "" }
    );
    by_sites(process, &mut names, &churn, 25, false);
}

/// Samples summed by crate and by site (the first two frames outside the plumbing), the largest first; and the blocks
/// of 256 KB and more, when `large` is asked.
fn by_sites(process: *mut c_void, names: &mut HashMap<usize, String>, samples: &[(usize, [usize; FRAMES])], top: usize, large_too: bool) {
    let mut by_site: HashMap<String, usize> = HashMap::new();
    let mut by_crate: HashMap<String, usize> = HashMap::new();
    let mut large: Vec<(usize, String)> = Vec::new();
    for (size, frames) in samples {
        let weight = (*size).max(SAMPLE as usize);
        let mut chosen: Vec<String> = Vec::new();
        for &f in frames.iter().filter(|&&f| f != 0) {
            let name = names.entry(f).or_insert_with(|| name_of(process, f)).clone();
            if plumbing(&name) {
                continue;
            }
            chosen.push(name);
            if chosen.len() == 2 {
                break;
            }
        }
        if large_too && *size >= 256 * 1024 {
            large.push((*size, chosen.join("  <-  ")));
        }
        let first = chosen.first().cloned().unwrap_or_else(|| "(unknown)".into());
        let krate = first.split("::").next().unwrap_or("?").trim_start_matches('<').to_owned();
        *by_crate.entry(krate).or_default() += weight;
        *by_site.entry(chosen.join("  <-  ")).or_default() += weight;
    }
    let mb = |b: usize| b as f64 / 1048576.0;
    let mut crates: Vec<_> = by_crate.into_iter().collect();
    crates.sort_by(|a, b| b.1.cmp(&a.1));
    for (k, b) in crates.iter().take(10) {
        println!("  {:>7.1} MB  {k}", mb(*b));
    }
    let mut sites: Vec<_> = by_site.into_iter().collect();
    sites.sort_by(|a, b| b.1.cmp(&a.1));
    for (s, b) in sites.iter().take(top) {
        println!("  {:>7.1} MB  {}", mb(*b), s.chars().take(220).collect::<String>());
    }
    large.sort_by(|a, b| b.0.cmp(&a.0));
    for (size, s) in &large {
        println!("  one block of {} KB: {}", size / 1024, s.chars().take(220).collect::<String>());
    }
}
