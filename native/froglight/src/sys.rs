//! The few system calls FrogLight makes itself: memory counters, the working set given back, waiting for input. Windows,
//! and macOS (the physical footprint, Activity Monitor's Memory column, in place of the private working set).
#![allow(non_snake_case, clippy::upper_case_acronyms)]

#[cfg(windows)]
mod win {
    use std::ffi::c_void;

    #[repr(C)]
    #[derive(Default)]
    pub struct ProcessMemoryCountersEx {
        pub cb: u32,
        pub page_fault_count: u32,
        pub peak_working_set_size: usize,
        pub working_set_size: usize,
        pub quota_peak_paged_pool_usage: usize,
        pub quota_paged_pool_usage: usize,
        pub quota_peak_non_paged_pool_usage: usize,
        pub quota_non_paged_pool_usage: usize,
        pub pagefile_usage: usize,
        pub peak_pagefile_usage: usize,
        pub private_usage: usize,
        /// PROCESS_MEMORY_COUNTERS_EX2 (Windows 10 1809 on): the private pages in RAM, Task Manager's Memory column.
        pub private_working_set_size: usize,
        pub shared_commit_usage: u64,
    }

    #[repr(C)]
    pub struct ModuleInfo {
        pub base: *mut c_void,
        pub size: u32,
        pub entry: *mut c_void,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        pub fn GetCurrentProcess() -> *mut c_void;
        pub fn K32GetProcessMemoryInfo(process: *mut c_void, counters: *mut ProcessMemoryCountersEx, cb: u32) -> i32;
        pub fn SetProcessWorkingSetSize(process: *mut c_void, min: usize, max: usize) -> i32;
        pub fn GetProcessHeap() -> *mut c_void;
        pub fn HeapCompact(heap: *mut c_void, flags: u32) -> usize;
        pub fn HeapSetInformation(heap: *mut c_void, class: u32, information: *const c_void, length: usize) -> i32;
        pub fn K32EnumProcessModules(process: *mut c_void, modules: *mut *mut c_void, cb: u32, needed: *mut u32) -> i32;
        pub fn K32GetModuleInformation(process: *mut c_void, module: *mut c_void, info: *mut ModuleInfo, cb: u32) -> i32;
        pub fn K32GetModuleBaseNameW(process: *mut c_void, module: *mut c_void, name: *mut u16, size: u32) -> u32;
        pub fn GetProcessTimes(process: *mut c_void, created: *mut u64, exited: *mut u64, kernel: *mut u64, user: *mut u64) -> i32;
        pub fn GetSystemTimePreciseAsFileTime(now: *mut u64);
        pub fn GetCurrentThread() -> *mut c_void;
        pub fn GetThreadTimes(thread: *mut c_void, created: *mut u64, exited: *mut u64, kernel: *mut u64, user: *mut u64) -> i32;
        pub fn QueryThreadCycleTime(thread: *mut c_void, cycles: *mut u64) -> i32;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        pub fn MsgWaitForMultipleObjectsEx(count: u32, handles: *const *mut c_void, ms: u32, wake: u32, flags: u32) -> u32;
        pub fn DisableProcessWindowsGhosting();
    }
}

/// Windows: the window kept as it is while the thread is in a long script (VS Code's start in QuickJS, several
/// seconds without reading a message), not replaced after five seconds by the system's whitened "not responding"
/// ghost of it: the start-up snapshot it shows stays shown.
pub fn keep_window_while_busy() {
    #[cfg(windows)]
    unsafe {
        win::DisableProcessWindowsGhosting();
    }
}

/// macOS: proc_pid_rusage(RUSAGE_INFO_V4), read for the resident size (at 64), the physical footprint (at 72) and the
/// footprint's lifetime peak (at 240).
#[cfg(target_os = "macos")]
mod mac {
    use std::ffi::c_void;
    unsafe extern "C" {
        fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut c_void) -> i32;
        fn getpid() -> i32;
        pub fn malloc_zone_pressure_relief(zone: *mut c_void, goal: usize) -> usize;
    }

    /// (resident size, physical footprint, lifetime peak footprint), zeros if the call fails.
    pub fn rusage() -> (usize, usize, usize) {
        let mut info = [0u64; 37]; // rusage_info_v4: 296 bytes
        let ok = unsafe { proc_pid_rusage(getpid(), 4, info.as_mut_ptr() as *mut c_void) } == 0;
        if !ok {
            return (0, 0, 0);
        }
        (info[64 / 8] as usize, info[72 / 8] as usize, info[240 / 8] as usize)
    }
}

/// Milliseconds since the system created this process (Windows; elsewhere since first asked): a start-up stage's time
/// counts the loader's work and the DLLs' before main, which an Instant taken in main misses.
pub fn since_process_start_ms() -> f64 {
    #[cfg(windows)]
    unsafe {
        let (mut created, mut x, mut k, mut u, mut now) = (0u64, 0u64, 0u64, 0u64, 0u64);
        if win::GetProcessTimes(win::GetCurrentProcess(), &mut created, &mut x, &mut k, &mut u) != 0 {
            win::GetSystemTimePreciseAsFileTime(&mut now);
            return now.saturating_sub(created) as f64 / 10_000.0;
        }
    }
    static FIRST: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    FIRST.get_or_init(std::time::Instant::now).elapsed().as_secs_f64() * 1000.0
}

/// The CPU time (user and kernel) this process and this thread have had, in milliseconds (0 on Linux): a
/// stage's own cost, which a machine busy with other work does not inflate as it does the wall clock's.
pub fn cpu_ms() -> (f64, f64) {
    #[cfg(windows)]
    unsafe {
        let (mut c, mut x, mut k, mut u) = (0u64, 0u64, 0u64, 0u64);
        let (mut tc, mut tx, mut tk, mut tu) = (0u64, 0u64, 0u64, 0u64);
        if win::GetProcessTimes(win::GetCurrentProcess(), &mut c, &mut x, &mut k, &mut u) != 0
            && win::GetThreadTimes(win::GetCurrentThread(), &mut tc, &mut tx, &mut tk, &mut tu) != 0
        {
            return ((k + u) as f64 / 10_000.0, (tk + tu) as f64 / 10_000.0);
        }
    }
    #[cfg(target_os = "macos")]
    {
        // <time.h>: CLOCK_PROCESS_CPUTIME_ID and CLOCK_THREAD_CPUTIME_ID, in nanoseconds.
        unsafe extern "C" {
            safe fn clock_gettime_nsec_np(clock: i32) -> u64;
        }
        return (clock_gettime_nsec_np(12) as f64 / 1e6, clock_gettime_nsec_np(16) as f64 / 1e6);
    }
    #[allow(unreachable_code)]
    (0.0, 0.0)
}

/// What the process has run since its start, for a trace: millions of instructions and of cycles, the share of these on
/// the fast cores (%), and thousands of pages it touched first (macOS; zeros elsewhere). A stage that takes more time for
/// the same instructions runs on a slow core, on a core still speeding up, or waits for memory.
pub fn work() -> (f64, f64, f64, f64) {
    #[cfg(target_os = "macos")]
    {
        // <libproc.h> and <sys/resource.h>: rusage_info_v6, a uuid then 64-bit numbers.
        unsafe extern "C" {
            fn proc_pid_rusage(pid: i32, flavor: i32, buffer: *mut u64) -> i32;
            fn getrusage(who: i32, usage: *mut i64) -> i32;
        }
        let (mut info, mut usage) = ([0u64; 64], [0i64; 32]);
        // SAFETY: both structures are smaller than what they are given.
        if unsafe { proc_pid_rusage(std::process::id() as i32, 6, info.as_mut_ptr()) } == 0 && unsafe { getrusage(0, usage.as_mut_ptr()) } == 0 {
            let at = |i: usize| info[2 + i] as f64;
            // (ru_minflt: after the two times and four sizes.)
            return (at(29) / 1e6, at(30) / 1e6, 100.0 * at(39) / at(30).max(1.0), usage[8] as f64 / 1e3);
        }
    }
    (0.0, 0.0, 0.0, 0.0)
}

/// The CPU cycles this thread has run, in millions (Windows; 0 elsewhere): precise where the thread's CPU time counts in
/// steps of 15.6 ms, and not inflated by the time the thread waited for a CPU on a busy machine.
pub fn thread_megacycles() -> f64 {
    #[cfg(windows)]
    unsafe {
        let mut cycles = 0u64;
        if win::QueryThreadCycleTime(win::GetCurrentThread(), &mut cycles) != 0 {
            return cycles as f64 / 1e6;
        }
    }
    0.0
}

/// The process's working set and private bytes (macOS: the resident size and the physical footprint).
pub fn memory() -> (usize, usize) {
    #[cfg(target_os = "macos")]
    {
        let (resident, footprint, _) = mac::rusage();
        (resident, footprint)
    }
    #[cfg(not(target_os = "macos"))]
    memory_counters()
}

#[cfg(not(target_os = "macos"))]
fn memory_counters() -> (usize, usize) {
    #[cfg(windows)]
    unsafe {
        let mut m = win::ProcessMemoryCountersEx { cb: size_of::<win::ProcessMemoryCountersEx>() as u32, ..Default::default() };
        if win::K32GetProcessMemoryInfo(win::GetCurrentProcess(), &mut m, m.cb) != 0 {
            return (m.working_set_size, m.private_usage);
        }
    }
    (0, 0)
}

/// The private working set (Task Manager's Memory column): the process's own pages in RAM; macOS: the physical
/// footprint (Activity Monitor's Memory column), GPU memory included; 0 where not reported.
pub fn private_working_set() -> usize {
    #[cfg(target_os = "macos")]
    {
        mac::rusage().1
    }
    #[cfg(not(target_os = "macos"))]
    private_counter()
}

#[cfg(not(target_os = "macos"))]
fn private_counter() -> usize {
    #[cfg(windows)]
    unsafe {
        let mut m = win::ProcessMemoryCountersEx { cb: size_of::<win::ProcessMemoryCountersEx>() as u32, ..Default::default() };
        if win::K32GetProcessMemoryInfo(win::GetCurrentProcess(), &mut m, m.cb) != 0 {
            return m.private_working_set_size;
        }
    }
    0
}

/// The peak working set and the peak private bytes of the process so far (macOS: 0, and the peak footprint).
pub fn peak_memory() -> (usize, usize) {
    #[cfg(target_os = "macos")]
    {
        (0, mac::rusage().2)
    }
    #[cfg(not(target_os = "macos"))]
    peak_counters()
}

#[cfg(not(target_os = "macos"))]
fn peak_counters() -> (usize, usize) {
    #[cfg(windows)]
    unsafe {
        let mut m = win::ProcessMemoryCountersEx { cb: size_of::<win::ProcessMemoryCountersEx>() as u32, ..Default::default() };
        if win::K32GetProcessMemoryInfo(win::GetCurrentProcess(), &mut m, m.cb) != 0 {
            return (m.peak_working_set_size, m.peak_pagefile_usage);
        }
    }
    (0, 0)
}

/// The graphics memory this process uses, asked of the system by the adapter it is on (Windows: `IDXGIAdapter3::
/// QueryVideoMemoryInfo`, a card's own memory and the computer's it takes). None where there is no such count: on macOS it is
/// in the footprint already.
#[derive(Debug)]
pub struct Graphics {
    #[cfg(windows)]
    adapters: Vec<dxgi::Adapter>,
}

impl Graphics {
    pub fn new() -> Option<Graphics> {
        #[cfg(windows)]
        {
            let adapters = dxgi::adapters();
            (!adapters.is_empty()).then_some(Graphics { adapters })
        }
        #[cfg(not(windows))]
        None
    }

    /// In bytes. (Of the adapter it uses the most: a virtual screen's adapter stands for the card that draws for it, and says
    /// the same use again; added up, three of them made 444 MB of 155.)
    pub fn used(&self) -> Option<u64> {
        #[cfg(windows)]
        {
            self.adapters.iter().filter_map(dxgi::Adapter::used).max()
        }
        #[cfg(not(windows))]
        None
    }
}

/// The three calls of DXGI that say it, by their places in its interfaces (dxgi.h, dxgi1_4.h): the library is there with
/// Direct3D, and is not linked.
#[cfg(windows)]
mod dxgi {
    use std::ffi::{c_char, c_void};

    #[repr(C)]
    struct Guid(u32, u16, u16, [u8; 8]);
    const FACTORY1: Guid = Guid(0x770a_ae78, 0xf26f, 0x4dba, [0xa8, 0x29, 0x25, 0x3c, 0x83, 0xd1, 0xb3, 0x87]);
    const ADAPTER3: Guid = Guid(0x6459_67a4, 0x1392, 0x4310, [0xa7, 0x98, 0x80, 0x53, 0xce, 0x3e, 0x93, 0xfd]);

    /// DXGI_QUERY_VIDEO_MEMORY_INFO.
    #[repr(C)]
    #[derive(Default)]
    struct Video {
        budget: u64,
        current: u64,
        available: u64,
        reserved: u64,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const c_char) -> *mut c_void;
    }

    /// An `IDXGIAdapter3`.
    #[derive(Debug)]
    pub struct Adapter(*mut c_void);

    /// The method at a place of a COM object's table.
    ///
    /// # Safety
    /// `object` is a live COM object whose interface has a method of the type `F` at `at`.
    unsafe fn method<F: Copy>(object: *mut c_void, at: usize) -> F {
        // SAFETY: a COM object starts with the address of its table, an array of functions.
        unsafe { std::mem::transmute_copy(&*(*object.cast::<*const *const c_void>()).add(at)) }
    }

    /// # Safety
    /// `object` is a live COM object, let go here.
    unsafe fn release(object: *mut c_void) {
        // SAFETY: IUnknown::Release is every interface's method 2.
        unsafe { method::<unsafe extern "system" fn(*mut c_void) -> u32>(object, 2)(object) };
    }

    impl Drop for Adapter {
        fn drop(&mut self) {
            // SAFETY: the reference QueryInterface gave, given back once.
            unsafe { release(self.0) };
        }
    }

    impl Adapter {
        pub fn used(&self) -> Option<u64> {
            type Query = unsafe extern "system" fn(*mut c_void, u32, u32, *mut Video) -> i32;
            // (The card's own memory, then the computer's that it takes.)
            [0u32, 1].into_iter().try_fold(0, |all, group| {
                let mut said = Video::default();
                // SAFETY: IDXGIAdapter3::QueryVideoMemoryInfo is method 14; it writes a `Video`.
                let ok = unsafe { method::<Query>(self.0, 14)(self.0, 0, group, &mut said) } >= 0;
                ok.then_some(all + said.current)
            })
        }
    }

    /// The machine's adapters; none when DXGI is not in the process (the CPU renderer) or is older than Windows 10's.
    pub fn adapters() -> Vec<Adapter> {
        type Create = unsafe extern "system" fn(*const Guid, *mut *mut c_void) -> i32;
        type Enum = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32;
        type Ask = unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32;
        let name: Vec<u16> = "dxgi.dll\0".encode_utf16().collect();
        let mut out = Vec::new();
        // SAFETY: CreateDXGIFactory1 by its name, of the type dxgi.h gives; IDXGIFactory::EnumAdapters is method 7 and
        // IUnknown::QueryInterface method 0. Each object is let go once, those kept by `Adapter`.
        unsafe {
            let module = GetModuleHandleW(name.as_ptr());
            if module.is_null() {
                return out;
            }
            let create = GetProcAddress(module, c"CreateDXGIFactory1".as_ptr());
            if create.is_null() {
                return out;
            }
            let mut factory = std::ptr::null_mut();
            if std::mem::transmute::<*mut c_void, Create>(create)(&FACTORY1, &mut factory) < 0 || factory.is_null() {
                return out;
            }
            for k in 0..8 {
                let mut adapter = std::ptr::null_mut();
                if method::<Enum>(factory, 7)(factory, k, &mut adapter) < 0 || adapter.is_null() {
                    break;
                }
                let mut newer = std::ptr::null_mut();
                if method::<Ask>(adapter, 0)(adapter, &ADAPTER3, &mut newer) >= 0 && !newer.is_null() {
                    out.push(Adapter(newer));
                }
                release(adapter);
            }
            release(factory);
        }
        out
    }
}

/// The modules mapped in the process, largest first (name, bytes).
pub fn modules() -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    #[cfg(windows)]
    unsafe {
        let process = win::GetCurrentProcess();
        let mut handles = vec![std::ptr::null_mut(); 1024];
        let mut needed = 0u32;
        if win::K32EnumProcessModules(process, handles.as_mut_ptr(), (handles.len() * size_of::<usize>()) as u32, &mut needed)
            == 0
        {
            return out;
        }
        let count = (needed as usize / size_of::<usize>()).min(handles.len());
        for &m in &handles[..count] {
            let mut info = win::ModuleInfo { base: std::ptr::null_mut(), size: 0, entry: std::ptr::null_mut() };
            let mut name = [0u16; 260];
            let n = win::K32GetModuleBaseNameW(process, m, name.as_mut_ptr(), 260) as usize;
            if win::K32GetModuleInformation(process, m, &mut info, size_of::<win::ModuleInfo>() as u32) != 0 {
                out.push((String::from_utf16_lossy(&name[..n]), info.size as usize));
            }
        }
    }
    out.sort_by(|a, b| b.1.cmp(&a.1));
    out
}

/// The name of the module mapped at `base` (its allocation base), if one is.
#[cfg(windows)]
pub fn module_name(base: usize) -> Option<String> {
    // SAFETY: a module handle is its base; a name buffer of 260 units.
    unsafe {
        let mut name = [0u16; 260];
        let n = win::K32GetModuleBaseNameW(win::GetCurrentProcess(), base as *mut std::ffi::c_void, name.as_mut_ptr(), 260) as usize;
        (n > 0).then(|| String::from_utf16_lossy(&name[..n]))
    }
}

/// Gives the pages the process does not touch back to the system (LilyMemory.Trim's working set), and the heap's
/// free blocks.
pub fn trim() {
    #[cfg(windows)]
    unsafe {
        win::HeapCompact(win::GetProcessHeap(), 0);
        // HeapOptimizeResources (3, HEAP_OPTIMIZE_RESOURCES_INFORMATION version 1): the process heap (the Rust
        // allocator's) gives back its free blocks' pages and its low-fragmentation caches, committed until now. Not
        // every heap (a null handle): the drivers' own may be made without serialisation and used by their threads.
        let optimize: [u32; 2] = [1, 0];
        win::HeapSetInformation(win::GetProcessHeap(), 3, optimize.as_ptr().cast(), 8);
        win::SetProcessWorkingSetSize(win::GetCurrentProcess(), usize::MAX, usize::MAX);
    }
    // macOS keeps no working set to give back; what the allocator holds free is: its free pages go back to the system.
    #[cfg(target_os = "macos")]
    unsafe {
        mac::malloc_zone_pressure_relief(std::ptr::null_mut(), 0);
    }
}

/// Whether something comes on the standard input within `wait` (its end is something).
#[cfg(unix)]
pub fn stdin_within(wait: std::time::Duration) -> bool {
    let until = std::time::Instant::now() + wait;
    loop {
        let left = until.saturating_duration_since(std::time::Instant::now()).as_millis() as i32;
        let mut input = libc::pollfd { fd: libc::STDIN_FILENO, events: libc::POLLIN, revents: 0 };
        // SAFETY: one descriptor, which lives through the call.
        let ready = unsafe { libc::poll(&mut input, 1, left) };
        // (Interrupted by a signal: waited for again, what is left of the time.)
        if ready >= 0 || std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted {
            return ready != 0;
        }
    }
}

/// The same: a pipe the main process holds the other end of, looked at now and then (Windows waits on no pipe's data).
#[cfg(windows)]
pub fn stdin_within(wait: std::time::Duration) -> bool {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetStdHandle(which: u32) -> *mut std::ffi::c_void;
        fn PeekNamedPipe(pipe: *mut std::ffi::c_void, buffer: *mut u8, size: u32, read: *mut u32, available: *mut u32, left: *mut u32) -> i32;
    }
    const STD_INPUT_HANDLE: u32 = -10i32 as u32;
    let until = std::time::Instant::now() + wait;
    loop {
        let mut available = 0u32;
        // SAFETY: the process's own standard input; null buffers of no size, one out value.
        let open = unsafe { PeekNamedPipe(GetStdHandle(STD_INPUT_HANDLE), std::ptr::null_mut(), 0, std::ptr::null_mut(), &mut available, std::ptr::null_mut()) } != 0;
        // (No pipe, or its other end gone: its end is something.)
        if !open || available > 0 {
            return true;
        }
        if std::time::Instant::now() >= until {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(3));
    }
}

/// Whether a window is minimized: nothing of it is seen.
#[cfg(windows)]
pub fn is_minimized(window: *mut std::ffi::c_void) -> bool {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn IsIconic(window: *mut std::ffi::c_void) -> i32;
    }
    // SAFETY: a window's handle, only asked about (0 for one that is none).
    unsafe { IsIconic(window) != 0 }
}

/// What the page's first texts and the window's first showing have the system load, loaded on a thread of its own while the
/// driver makes the graphics device, which the loop's thread waits for some 100 ms (AMD, 2026-12): DirectWrite with its
/// fonts, the text services a window that takes the focus calls.
#[cfg(windows)]
pub fn load_ahead() {
    use std::ffi::c_void;
    type Create = unsafe extern "system" fn(u32, *const [u8; 16], *mut *mut c_void) -> i32;
    type Fonts = unsafe extern "system" fn(*mut c_void, *mut *mut c_void, i32) -> i32;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryExW(name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
    }
    const FROM_SYSTEM32: u32 = 0x800;
    // SAFETY: NUL-terminated names, the system's own libraries.
    let load = |name: &str| unsafe { LoadLibraryExW(name.encode_utf16().chain(Some(0)).collect::<Vec<u16>>().as_ptr(), std::ptr::null_mut(), FROM_SYSTEM32) };
    let work = move || {
        let dwrite = load("dwrite.dll");
        if !dwrite.is_null() {
            // IDWriteFactory. (The process's shared one, which it keeps: whoever asks for it next is given this one.)
            const FACTORY: [u8; 16] = [0x5a, 0xee, 0x59, 0xb8, 0x38, 0xd8, 0x5b, 0x4b, 0xa2, 0xe8, 0x1a, 0xdc, 0x7d, 0x93, 0xdb, 0x48];
            // SAFETY: DWriteCreateFactory's own signature, then its factory's fourth method, GetSystemFontCollection; what
            // both give is kept for the process's life.
            unsafe {
                let create = GetProcAddress(dwrite, c"DWriteCreateFactory".as_ptr().cast());
                let (mut factory, mut fonts) = (std::ptr::null_mut(), std::ptr::null_mut());
                if !create.is_null() && std::mem::transmute::<*mut c_void, Create>(create)(0, &FACTORY, &mut factory) >= 0 && !factory.is_null() {
                    let methods = *factory.cast::<*const *mut c_void>();
                    std::mem::transmute::<*mut c_void, Fonts>(*methods.add(3))(factory, &mut fonts, 0);
                }
            }
        }
        for name in ["textinputframework.dll", "coreuicomponents.dll", "wintypes.dll", "dcomp.dll"] {
            load(name);
        }
    };
    let _ = std::thread::Builder::new().name("load ahead".into()).spawn(work);
}

/// `wait_for_input`, ended by `handle` too: whether it was (a wait that takes what it signals).
#[cfg(windows)]
pub fn wait_for_input_or(ms: u32, handle: *mut std::ffi::c_void) -> bool {
    const QS_ALLINPUT: u32 = 0x04FF;
    const MWMO_INPUTAVAILABLE: u32 = 0x0004;
    let mut handles = vec![handle];
    handles.extend(crate::resident::handles());
    // SAFETY: live handles, as many as said.
    unsafe { win::MsgWaitForMultipleObjectsEx(handles.len() as u32, handles.as_ptr(), ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE) == 0 }
}

/// Sleeps until a window message arrives for this thread or `ms` pass (or, resident, another FrogLight signals it).
pub fn wait_for_input(ms: u32) {
    #[cfg(windows)]
    unsafe {
        const QS_ALLINPUT: u32 = 0x04FF;
        const MWMO_INPUTAVAILABLE: u32 = 0x0004;
        let handles = crate::resident::handles();
        win::MsgWaitForMultipleObjectsEx(handles.len() as u32, handles.as_ptr(), ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
    }
    #[cfg(not(windows))]
    std::thread::sleep(std::time::Duration::from_millis(ms as u64));
}

pub fn mb(bytes: usize) -> String {
    format!("{:.1} MB", bytes as f64 / 1048576.0)
}

/// The window GLFW made for a title (its class is GLFW30), hidden or not: this process's own (another FrogLight may
/// show the same page).
pub fn find_window(title: &str) -> Option<usize> {
    #[cfg(windows)]
    {
        use std::ffi::c_void;
        #[link(name = "user32")]
        unsafe extern "system" {
            fn FindWindowExW(parent: *mut c_void, after: *mut c_void, class: *const u16, title: *const u16) -> *mut c_void;
            fn GetWindowThreadProcessId(window: *mut c_void, process: *mut u32) -> u32;
        }
        let class: Vec<u16> = "GLFW30".encode_utf16().chain(Some(0)).collect();
        let title: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
        let me = std::process::id();
        let mut after = std::ptr::null_mut();
        loop {
            // SAFETY: both strings are NUL-terminated; `after` is null or a window the previous call returned.
            let h = unsafe { FindWindowExW(std::ptr::null_mut(), after, class.as_ptr(), title.as_ptr()) };
            if h.is_null() {
                return None;
            }
            let mut process = 0u32;
            // SAFETY: a window handle, and a process id to fill.
            unsafe { GetWindowThreadProcessId(h, &mut process) };
            if process == me {
                return Some(h as usize);
            }
            after = h;
        }
    }
    #[cfg(not(windows))]
    None
}

/// Resizes a window so its client area is `width` by `height` (as the user dragging its border ends up; for
/// `--resize-window`).
pub fn set_client_size(window: usize, width: i32, height: i32) {
    #[cfg(windows)]
    {
        #[repr(C)]
        #[derive(Default)]
        struct Rect {
            left: i32,
            top: i32,
            right: i32,
            bottom: i32,
        }
        // (cpu.rs declares GetWindowRect too, its rectangle as four i32: the same layout.)
        #[allow(clashing_extern_declarations)]
        #[link(name = "user32")]
        unsafe extern "system" {
            fn GetWindowRect(window: *mut std::ffi::c_void, rect: *mut Rect) -> i32;
            fn GetClientRect(window: *mut std::ffi::c_void, rect: *mut Rect) -> i32;
            fn SetWindowPos(window: *mut std::ffi::c_void, after: *mut std::ffi::c_void, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
        }
        const SWP_NOMOVE: u32 = 0x2;
        const SWP_NOZORDER: u32 = 0x4;
        const SWP_NOACTIVATE: u32 = 0x10;
        // Posted to the window's thread when called from another (as --resize-window does).
        const SWP_ASYNCWINDOWPOS: u32 = 0x4000;
        let h = window as *mut std::ffi::c_void;
        let (mut outer, mut inner) = (Rect::default(), Rect::default());
        // SAFETY: a window handle FindWindowW returned, and rectangles to fill.
        unsafe {
            GetWindowRect(h, &mut outer);
            GetClientRect(h, &mut inner);
            let dx = (outer.right - outer.left) - (inner.right - inner.left);
            let dy = (outer.bottom - outer.top) - (inner.bottom - inner.top);
            SetWindowPos(h, std::ptr::null_mut(), 0, 0, width + dx, height + dy, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
        }
    }
}

/// Posts a window message, as the system would (for --self-test).
pub fn post(window: usize, message: u32, w: usize, l: isize) {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn PostMessageW(window: *mut std::ffi::c_void, message: u32, w: usize, l: isize) -> i32;
        }
        // SAFETY: a window handle FindWindowW returned.
        unsafe { PostMessageW(window as *mut std::ffi::c_void, message, w, l) };
    }
}

/// Asks the user a yes-or-no question in a dialog of the system's (an application's first start asking for
/// capabilities: lilyframe-host's `approvals`), No by default; false where there is no such dialog.
pub fn ask_user(title: &str, text: &str) -> bool {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn MessageBoxW(window: *mut std::ffi::c_void, text: *const u16, caption: *const u16, kind: u32) -> i32;
        }
        let wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() };
        const MB_YESNO: u32 = 0x4;
        const MB_ICONWARNING: u32 = 0x30;
        const MB_DEFBUTTON2: u32 = 0x100;
        const MB_SETFOREGROUND: u32 = 0x10000;
        const IDYES: i32 = 6;
        let (t, c) = (wide(text), wide(title));
        // SAFETY: two NUL-terminated strings alive through the call; no owner window.
        unsafe { MessageBoxW(std::ptr::null_mut(), t.as_ptr(), c.as_ptr(), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2 | MB_SETFOREGROUND) == IDYES }
    }
    #[cfg(not(windows))]
    {
        let _ = (title, text);
        false
    }
}

/// This thread's work waits for whatever the user waits for.
#[cfg(target_os = "macos")]
pub fn in_background() {
    unsafe extern "C" {
        fn pthread_set_qos_class_self_np(class: u32, relative: i32) -> i32;
    }
    const QOS_CLASS_UTILITY: u32 = 0x11;
    // SAFETY: this thread's own class.
    unsafe { pthread_set_qos_class_self_np(QOS_CLASS_UTILITY, 0) };
}

/// The modifier keys held now, as GLFW's bits (Shift 1, Control 2, Alt 4, the Windows key 8): the keyboard's own word. What
/// the last key event said may be late: a key let go while another window had the keys was never heard.
#[cfg(windows)]
pub fn modifiers() -> i32 {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetAsyncKeyState(key: i32) -> i16;
    }
    // SAFETY: a key's state asked by its number.
    let held = |key: i32| unsafe { GetAsyncKeyState(key) } < 0;
    i32::from(held(0x10)) | i32::from(held(0x11)) << 1 | i32::from(held(0x12)) << 2 | i32::from(held(0x5B) || held(0x5C)) << 3
}

/// Whether AltGr is held, which GLFW says as Control and Alt: what it writes with a letter (`€`) is no shortcut.
#[cfg(windows)]
pub fn alt_gr() -> bool {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetAsyncKeyState(key: i32) -> i16;
    }
    // SAFETY: the right Alt key's state asked.
    unsafe { GetAsyncKeyState(0xA5) < 0 }
}

/// This thread's work waits for whatever the user waits for.
#[cfg(windows)]
pub fn in_background() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThread() -> *mut std::ffi::c_void;
        fn SetThreadPriority(thread: *mut std::ffi::c_void, priority: i32) -> i32;
    }
    const THREAD_PRIORITY_LOWEST: i32 = -2;
    // SAFETY: this thread's own handle.
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST) };
}

/// Whether the standard input has something to read, or has ended: a host started before its page is told of it there.
#[cfg(target_os = "macos")]
pub fn input_ready() -> bool {
    #[repr(C)]
    struct PollFd {
        fd: i32,
        events: i16,
        revents: i16,
    }
    unsafe extern "C" {
        fn poll(fds: *mut PollFd, count: u32, timeout_ms: i32) -> i32;
    }
    const POLLIN: i16 = 1;
    let mut input = PollFd { fd: 0, events: POLLIN, revents: 0 };
    // SAFETY: one entry, ours, for the call; no wait.
    unsafe { poll(&mut input, 1, 0) > 0 }
}
