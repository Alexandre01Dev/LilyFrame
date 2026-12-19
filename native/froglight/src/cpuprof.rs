//! FROG_CPU_PROFILE=<seconds>: a sampling profiler of the main thread's time, with call stacks, from that many seconds
//! after the start (the page's start-up left out) to the end of a capture or `--exit-after`. About every millisecond a
//! thread of its own suspends the main thread, unwinds its stack (RtlLookupFunctionEntry, RtlVirtualUnwind: the
//! unwind tables every x64 function has) and resumes it; at the end the frames are named through dbghelp (the PDBs
//! beside the executable and the DLLs) and summed, each function once per sample (its inclusive time) and the
//! innermost (its own time). Off by default; costs nothing when off. No crate, Windows x64 only.

use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

const FRAMES: usize = 48;
/// The x64 CONTEXT: 1232 bytes, 16-byte aligned; the fields read here by offset.
const CONTEXT_SIZE: usize = 1232;
const FLAGS_AT: usize = 0x30;
const RSP_AT: usize = 0x98;
const RIP_AT: usize = 0xF8;
/// CONTEXT_AMD64 | CONTROL | INTEGER | FLOATING_POINT: what unwinding restores.
const CONTEXT_FULL: u32 = 0x10000B;

#[repr(C, align(16))]
struct Context([u8; CONTEXT_SIZE]);

impl Context {
    fn get(&self, at: usize) -> u64 {
        u64::from_le_bytes(self.0[at..at + 8].try_into().unwrap())
    }
    fn set(&mut self, at: usize, v: u64) {
        self.0[at..at + 8].copy_from_slice(&v.to_le_bytes());
    }
}

static SAMPLES: Mutex<Vec<[usize; FRAMES]>> = Mutex::new(Vec::new());
static STOP: AtomicBool = AtomicBool::new(false);

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> *mut c_void;
    fn GetCurrentThread() -> *mut c_void;
    fn DuplicateHandle(sp: *mut c_void, s: *mut c_void, tp: *mut c_void, t: *mut *mut c_void, access: u32, inherit: i32, options: u32) -> i32;
    fn SuspendThread(thread: *mut c_void) -> u32;
    fn ResumeThread(thread: *mut c_void) -> u32;
    fn GetThreadContext(thread: *mut c_void, context: *mut Context) -> i32;
    fn RtlLookupFunctionEntry(pc: u64, image_base: *mut u64, history: *mut c_void) -> *mut c_void;
    fn RtlVirtualUnwind(
        kind: u32,
        image_base: u64,
        pc: u64,
        entry: *mut c_void,
        context: *mut Context,
        handler_data: *mut *mut c_void,
        establisher: *mut u64,
        pointers: *mut c_void,
    ) -> *mut c_void;
    fn Sleep(ms: u32);
    fn GetCurrentThreadStackLimits(low: *mut usize, high: *mut usize);
}

fn delay() -> Option<f64> {
    std::env::var("FROG_CPU_PROFILE").ok().and_then(|v| v.trim().parse::<f64>().ok())
}

/// Starts the sampler on the calling thread (the main one) when FROG_CPU_PROFILE is set.
pub fn start() {
    let Some(after) = delay() else { return };
    let mut main: *mut c_void = std::ptr::null_mut();
    // SAFETY: the pseudo-handles of this process and thread, duplicated into a real handle (DUPLICATE_SAME_ACCESS).
    if unsafe { DuplicateHandle(GetCurrentProcess(), GetCurrentThread(), GetCurrentProcess(), &mut main, 0, 0, 2) } == 0 {
        return;
    }
    let main = main as usize;
    // The main thread's stack: every read of the suspended thread's stack stays in it.
    let (mut low, mut high) = (0usize, 0usize);
    // SAFETY: two out values, the calling (main) thread's stack limits.
    unsafe { GetCurrentThreadStackLimits(&mut low, &mut high) };
    let stack = low..high;
    std::thread::spawn(move || {
        let main = main as *mut c_void;
        // SAFETY: a plain wait.
        unsafe { Sleep((after * 1000.0) as u32) };
        let mut context = Box::new(Context([0; CONTEXT_SIZE]));
        let mut local: Vec<[usize; FRAMES]> = Vec::with_capacity(4096);
        while !STOP.load(Relaxed) {
            let mut frames = [0usize; FRAMES];
            // While the main thread is suspended nothing here allocates or locks (it may hold the heap's lock).
            // SAFETY: a handle to this process's main thread; its stack is read while it is suspended.
            unsafe {
                if SuspendThread(main) == u32::MAX {
                    break;
                }
                context.0[FLAGS_AT..FLAGS_AT + 4].copy_from_slice(&CONTEXT_FULL.to_le_bytes());
                if GetThreadContext(main, &mut *context) != 0 {
                    unwind(&mut context, &mut frames, &stack);
                }
                ResumeThread(main);
            }
            if frames[0] != 0 {
                local.push(frames);
                if local.len() >= 4096 {
                    SAMPLES.lock().unwrap().append(&mut local);
                }
            }
            // SAFETY: a plain wait.
            unsafe { Sleep(1) };
        }
        SAMPLES.lock().unwrap().append(&mut local);
    });
}

/// The suspended thread's return addresses, innermost first. Its stack is read only inside `stack` (the main thread's),
/// and only where the frames say: a function without unwind data is a leaf only innermost (it calls nothing); further
/// out it is code generated without any (a JIT's), whose top of stack is no return address, and the walk stops there.
/// Before, such a frame's guess sent the walk to an address read off the stack, and RtlVirtualUnwind or the next read
/// faulted (0xC0000005 in ntdll at a page's start under V8).
unsafe fn unwind(context: &mut Context, frames: &mut [usize; FRAMES], stack: &std::ops::Range<usize>) {
    let inside = |rsp: u64| rsp % 8 == 0 && stack.contains(&(rsp as usize)) && stack.contains(&(rsp as usize + 8));
    for (i, slot) in frames.iter_mut().enumerate() {
        let (pc, rsp) = (context.get(RIP_AT), context.get(RSP_AT));
        if pc == 0 || !inside(rsp) {
            break;
        }
        *slot = pc as usize;
        let mut image_base = 0u64;
        // SAFETY: the unwind tables of the loaded images; the stack read is the suspended thread's, inside its limits.
        unsafe {
            let entry = RtlLookupFunctionEntry(pc, &mut image_base, std::ptr::null_mut());
            if entry.is_null() {
                if i > 0 {
                    break;
                }
                // A leaf function: its return address is at the top of the stack.
                context.set(RIP_AT, *(rsp as *const u64));
                context.set(RSP_AT, rsp + 8);
            } else {
                let mut handler: *mut c_void = std::ptr::null_mut();
                let mut establisher = 0u64;
                RtlVirtualUnwind(0, image_base, pc, entry, context, &mut handler, &mut establisher, std::ptr::null_mut());
            }
        }
        // Each frame is further out on the stack than the one it called.
        if context.get(RSP_AT) <= rsp {
            break;
        }
    }
}

#[link(name = "dbghelp")]
unsafe extern "system" {
    fn SymInitialize(process: *mut c_void, search: *const u8, invade: i32) -> i32;
    fn SymSetOptions(options: u32) -> u32;
    fn SymGetLineFromAddrW64(process: *mut c_void, address: u64, displacement: *mut u32, line: *mut LineW64) -> i32;
}

/// dbghelp's IMAGEHLP_LINEW64.
#[repr(C)]
struct LineW64 {
    size: u32,
    key: *mut c_void,
    line: u32,
    file: *const u16,
    address: u64,
}

/// The source line an address is on (a build with line tables: CARGO_PROFILE_RELEASE_DEBUG=line-tables-only), as
/// `file.rs:line` with the file's path from `native/` on; None where the image has none.
fn line_of(process: *mut c_void, address: usize, lines: &mut HashMap<usize, Option<String>>) -> Option<String> {
    lines
        .entry(address)
        .or_insert_with(|| {
            let mut l = LineW64 { size: std::mem::size_of::<LineW64>() as u32, key: std::ptr::null_mut(), line: 0, file: std::ptr::null(), address: 0 };
            let mut displacement = 0u32;
            // SAFETY: a valid process handle (SymInitialize'd) and an out structure of the size it says.
            if unsafe { SymGetLineFromAddrW64(process, address as u64, &mut displacement, &mut l) } == 0 || l.file.is_null() {
                return None;
            }
            // SAFETY: dbghelp's NUL-terminated path, valid until the next call.
            let mut n = 0;
            while unsafe { *l.file.add(n) } != 0 {
                n += 1;
            }
            let path = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(l.file, n) }).replace('\\', "/");
            let short = path.find("native/").map_or(path.as_str(), |i| &path[i + 7..]).to_string();
            Some(format!("{short}:{}", l.line))
        })
        .clone()
}

/// A Rust v0 symbol's identifiers joined by `::` (dbghelp leaves them mangled): `_RNvMNtCs…_18lilyframe_compiler7cascade
/// NtB2_7Cascade7cascade` reads `lilyframe_compiler::cascade::Cascade::cascade`.
fn readable(name: &str) -> String {
    let body = name.strip_prefix("_R").or_else(|| name.strip_prefix('R'));
    let Some(body) = body.filter(|b| b.starts_with('N') || b.starts_with('I') || b.starts_with('M') || b.starts_with('X')) else {
        return name.to_string();
    };
    let b = body.as_bytes();
    let mut parts: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            // An identifier: its decimal length (and `_` when it starts with a digit or `_`), then its bytes.
            b'0'..=b'9' => {
                let mut j = i;
                while j < b.len() && b[j].is_ascii_digit() {
                    j += 1;
                }
                let n: usize = body[i..j].parse().unwrap_or(0);
                let start = if j < b.len() && b[j] == b'_' { j + 1 } else { j };
                if n == 0 || start + n > b.len() || !body.is_char_boundary(start + n) {
                    break;
                }
                parts.push(&body[start..start + n]);
                i = start + n;
            }
            // A disambiguator (`s` base-62 `_`, a crate's hash among them) or a back-reference (`B` base-62 `_`).
            b's' | b'B' => match body[i..].find('_') {
                Some(end) => i += end + 1,
                None => break,
            },
            _ => i += 1,
        }
    }
    if parts.is_empty() { name.to_string() } else { parts.join("::") }
}

fn name_of(process: *mut c_void, address: usize, names: &mut HashMap<usize, String>) -> String {
    names.entry(address).or_insert_with(|| readable(&crate::heapprof::name_of(process, address))).clone()
}

/// Prints the samples taken (inclusive and own time by function, and the callers of the costliest), then stops.
pub fn report() {
    if delay().is_none() {
        return;
    }
    STOP.store(true, Relaxed);
    // SAFETY: a plain wait (the sampler's last batch).
    unsafe { Sleep(20) };
    let samples = std::mem::take(&mut *SAMPLES.lock().unwrap());
    if samples.is_empty() {
        println!("cpu profile: no samples");
        return;
    }
    let process = unsafe { GetCurrentProcess() };
    // dbghelp looks for the PDBs in these folders and where each image says its PDB is.
    let mut folders: Vec<String> = Vec::new();
    for p in [std::env::current_exe().ok(), std::env::var_os("FROG_JSBRIDGE").map(Into::into), std::env::var_os("FROG_ENGINE").map(Into::into)]
        .into_iter()
        .flatten()
    {
        if let Some(d) = p.parent() {
            folders.push(d.to_string_lossy().into_owned());
        }
    }
    let search = std::ffi::CString::new(folders.join(";")).unwrap_or_default();
    unsafe {
        SymSetOptions(0x2 | 0x4 | 0x10); // SYMOPT_UNDNAME | SYMOPT_DEFERRED_LOADS | SYMOPT_LOAD_LINES
        SymInitialize(process, search.as_ptr().cast(), 1);
    }
    let mut names: HashMap<usize, String> = HashMap::new();
    let mut inclusive: HashMap<String, usize> = HashMap::new();
    let mut own: HashMap<String, usize> = HashMap::new();
    let mut stacks: Vec<Vec<String>> = Vec::with_capacity(samples.len());
    for frames in &samples {
        let mut stack: Vec<String> = Vec::new();
        for &f in frames.iter().take_while(|&&f| f != 0) {
            // A return address points after its call: one byte back is inside the caller's call instruction.
            let at = if stack.is_empty() { f } else { f - 1 };
            stack.push(name_of(process, at, &mut names));
        }
        if let Some(first) = stack.first() {
            *own.entry(first.clone()).or_default() += 1;
        }
        let mut seen = HashSet::new();
        for n in &stack {
            if seen.insert(n.as_str()) {
                *inclusive.entry(n.clone()).or_default() += 1;
            }
        }
        stacks.push(stack);
    }
    let total = samples.len() as f64;
    let pct = |n: usize| 100.0 * n as f64 / total;
    let short = |s: &str| s.chars().take(150).collect::<String>();
    println!("cpu profile: {} samples (about one per millisecond) of the main thread", samples.len());
    let mut by: Vec<_> = inclusive.iter().collect();
    by.sort_by(|a, b| b.1.cmp(a.1));
    println!("  inclusive:");
    for (name, n) in by.iter().take(60) {
        println!("  {:>6.1}%  {}", pct(**n), short(name));
    }
    let mut by: Vec<_> = own.iter().collect();
    by.sort_by(|a, b| b.1.cmp(a.1));
    println!("  own:");
    for (name, n) in by.iter().take(30) {
        println!("  {:>6.1}%  {}", pct(**n), short(name));
    }
    // FROG_CPU_PROFILE_LINES=1 (a build with line tables): own time by source line, where inlining leaves a function its
    // callees' code; and by line of LilyFrame's own code anywhere in the stack (the line that called what cost).
    if std::env::var_os("FROG_CPU_PROFILE_LINES").is_some() {
        let mut lines: HashMap<usize, Option<String>> = HashMap::new();
        let mut own_lines: HashMap<String, usize> = HashMap::new();
        let mut ours: HashMap<String, usize> = HashMap::new();
        for frames in &samples {
            let mut seen: HashSet<String> = HashSet::new();
            for (i, &f) in frames.iter().take_while(|&&f| f != 0).enumerate() {
                let at = if i == 0 { f } else { f - 1 };
                let Some(line) = line_of(process, at, &mut lines) else { continue };
                if i == 0 {
                    *own_lines.entry(line.clone()).or_default() += 1;
                }
                if line.starts_with("lilyframe") && seen.insert(line.clone()) {
                    *ours.entry(line).or_default() += 1;
                }
            }
        }
        let mut by: Vec<_> = own_lines.iter().collect();
        by.sort_by(|a, b| b.1.cmp(a.1));
        println!("  own, by line:");
        for (line, n) in by.iter().take(40) {
            println!("  {:>6.1}%  {line}", pct(**n));
        }
        let mut by: Vec<_> = ours.iter().collect();
        by.sort_by(|a, b| b.1.cmp(a.1));
        println!("  LilyFrame's lines in the stack:");
        for (line, n) in by.iter().take(60) {
            println!("  {:>6.1}%  {line}", pct(**n));
        }
    }
    // FROG_CPU_PROFILE_CALLERS=name: who calls the functions whose name holds it (their nearest caller outside them).
    if let Ok(needle) = std::env::var("FROG_CPU_PROFILE_CALLERS") {
        for needle in needle.split(',').filter(|n| !n.is_empty()) {
            let mut callers: HashMap<String, usize> = HashMap::new();
            for stack in &stacks {
                if let Some(at) = stack.iter().position(|n| n.contains(needle)) {
                    let caller = stack[at + 1..].iter().find(|n| !n.contains(needle)).cloned().unwrap_or_default();
                    *callers.entry(caller).or_default() += 1;
                }
            }
            let mut by: Vec<_> = callers.into_iter().collect();
            by.sort_by(|a, b| b.1.cmp(&a.1));
            println!("  callers of {needle}:");
            for (name, n) in by.iter().take(15) {
                println!("  {:>6.1}%  {}", pct(*n), short(name));
            }
        }
    }
    // FROG_CPU_PROFILE_UNDER=name: what the functions whose name holds it spend their time in (the samples inside them:
    // each function under them once per sample, and the innermost), in percent of all samples.
    if let Ok(needle) = std::env::var("FROG_CPU_PROFILE_UNDER") {
        for needle in needle.split(',').filter(|n| !n.is_empty()) {
            let (mut under, mut innermost, mut inside) = (HashMap::<&str, usize>::new(), HashMap::<&str, usize>::new(), 0);
            for stack in &stacks {
                // (The outermost frame of that name: what is under it, recursion included.)
                let Some(at) = stack.iter().rposition(|n| n.contains(needle)) else { continue };
                inside += 1;
                let mut seen = HashSet::new();
                for n in &stack[..at] {
                    if seen.insert(n.as_str()) {
                        *under.entry(n).or_default() += 1;
                    }
                }
                *innermost.entry(stack[0].as_str()).or_default() += 1;
            }
            println!("  under {needle} ({:.1}%):", pct(inside));
            let mut by: Vec<_> = under.into_iter().collect();
            by.sort_by(|a, b| b.1.cmp(&a.1));
            for (name, n) in by.iter().take(40) {
                println!("  {:>6.1}%  {}", pct(*n), short(name));
            }
            println!("  under {needle}, own:");
            let mut by: Vec<_> = innermost.into_iter().collect();
            by.sort_by(|a, b| b.1.cmp(&a.1));
            for (name, n) in by.iter().take(25) {
                println!("  {:>6.1}%  {}", pct(*n), short(name));
            }
        }
    }
}
