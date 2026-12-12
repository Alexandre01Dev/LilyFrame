//! `froglight --hot <froglight_core.dll> …`: FrogLight's own code reloaded in the running process after each build, for
//! the fidelity work (docs/froglight.md, "Engine hot reload"). The DLL is the whole of FrogLight built as a library
//! (native/froglight-core: these very sources, `cargo build --profile hot`, incremental, no LTO): the HTML/CSS compiler,
//! the core's layout, the host's draw list and the renderer's paint. The process, Engine.dll and its window stay; what the
//! DLL wants to find again after a reload it keeps here as bytes (`keep`/`kept`: compiled bundles, the batch's place, the
//! window's ids), never as its own structs, which the next build may lay out differently.
//!
//! The executable (`launch`) copies the DLL aside (the build can then write the next one), loads it and calls its
//! `froglight_hot_main`, which runs FrogLight as `main` would with the same arguments. The DLL asks `newer()` at its safe
//! points (between two shots of a batch, once a loop turn in a window): once a newer build is on disk, loaded and found to
//! export the entry, it lets go of what it holds (its documents dropped by its own code) and returns `RELOAD`; the
//! executable calls the new DLL's entry, which adopts the engine and the window (`kept`) instead of starting them, opens the
//! page again with the new code and says so on stdout:
//!
//!   HOTCORE {"event":"reloaded","generation":2,"loadMs":31.2,"dll":"…"}   (the executable, once the new DLL is called)
//!   HOTRELOAD {"event":"reloaded","kind":"engine",…,"captured":true}     (a window under --watch, once drawn again)
//!
//! An old DLL is never unloaded: a thread it started may still be in its code, and the engine may hold one of its
//! callbacks until the new DLL sets its own (a few MB of code a reload, for a process that lives for a session of work).

use std::ffi::{CStr, CString, c_char, c_void};
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU64, Ordering};

/// The handshake's version: an executable and a DLL that disagree refuse each other.
pub const ABI: u32 = 1;
/// What `froglight_hot_main` returns to be called again from a newer build (any other value is the exit code).
pub const RELOAD: i32 = 0x464C_4852;

/// What the executable gives the DLL: a store of bytes that outlives each DLL, and the question "is a newer build ready".
#[repr(C)]
pub struct HotHost {
    pub size: u32,
    pub abi: u32,
    /// 1 for the first DLL, then one more a reload.
    pub generation: u32,
    pub ctx: *mut c_void,
    /// Keeps `len` bytes under the key (a C string) until the process ends, in place of what was there; `len` 0 forgets.
    pub keep: unsafe extern "C" fn(ctx: *mut c_void, key: *const c_char, data: *const u8, len: usize),
    /// What is kept under the key: 1 and the bytes (valid until the next `keep` of that key), or 0.
    pub kept: unsafe extern "C" fn(ctx: *mut c_void, key: *const c_char, data: *mut *const u8, len: *mut usize) -> i32,
    /// 1 when a newer build is loaded and ready to take over.
    pub newer: unsafe extern "C" fn(ctx: *mut c_void) -> i32,
    /// The DLL's path as built (not the copy loaded), a C string.
    pub dll: *const c_char,
}

static HOST: AtomicPtr<HotHost> = AtomicPtr::new(std::ptr::null_mut());
static RELOADING: AtomicBool = AtomicBool::new(false);
/// When `newer` last asked the executable (ms since the process started): at most every `ASK_EVERY_MS`.
static ASKED_AT: AtomicU64 = AtomicU64::new(0);
const ASK_EVERY_MS: u64 = 150;

fn host() -> Option<&'static HotHost> {
    // SAFETY: set once by froglight_hot_main to the executable's HotHost, which lives as long as the process.
    unsafe { HOST.load(Ordering::Acquire).as_ref() }
}

/// Running as the DLL of `froglight --hot`.
pub fn on() -> bool {
    host().is_some()
}

/// Which build this is: 0 outside `--hot`, 1 for the first DLL, 2 after the first reload…
pub fn generation() -> u32 {
    host().map_or(0, |h| h.generation)
}

/// The DLL's path as the build writes it (outside `--hot`: none).
pub fn dll() -> Option<String> {
    let h = host()?;
    // SAFETY: the executable's C string, kept for the process.
    (!h.dll.is_null()).then(|| unsafe { CStr::from_ptr(h.dll) }.to_string_lossy().into_owned())
}

/// A newer build ready to take over (asked of the executable at most every 150 ms; false outside `--hot`).
pub fn newer() -> bool {
    let Some(h) = host() else { return false };
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let now = START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64 + ASK_EVERY_MS;
    if now.saturating_sub(ASKED_AT.load(Ordering::Relaxed)) < ASK_EVERY_MS {
        return false;
    }
    ASKED_AT.store(now, Ordering::Relaxed);
    // SAFETY: the executable's function, given its own context.
    unsafe { (h.newer)(h.ctx) != 0 }
}

/// Under `--hot`, a thread that watches the DLL as built and calls `wake` (the window's loop: js::wake) every 250 ms from
/// its change until this DLL lets go, so that a loop waiting on a hidden window (up to 5 s) asks `newer` in time.
pub fn wake_on_build(wake: fn()) {
    let Some(dll) = dll() else { return };
    let stamp = move || std::fs::metadata(&dll).ok().map(|m| (m.len(), m.modified().ok()));
    let _ = std::thread::Builder::new().name("froglight-hot".into()).spawn(move || {
        // (A build the executable refused, not loadable: 5 s of wakes, then it is the one this thread compares with.)
        let (mut first, mut woken) = (stamp(), 0);
        while !reloading() {
            std::thread::sleep(std::time::Duration::from_millis(250));
            let now = stamp();
            if now != first {
                wake();
                woken += 1;
                if woken >= 20 {
                    (first, woken) = (now, 0);
                }
            }
        }
    });
}

/// This DLL ends to let the newer one run: what called `froglight_main` returns RELOAD instead of an exit code.
pub fn reload() {
    RELOADING.store(true, Ordering::Release);
}

pub fn reloading() -> bool {
    RELOADING.load(Ordering::Acquire)
}

/// Keeps bytes for the next DLL (nothing outside `--hot`).
pub fn keep(key: &str, data: &[u8]) {
    let Some(h) = host() else { return };
    let Ok(key) = CString::new(key) else { return };
    // SAFETY: the executable's function; it copies the bytes.
    unsafe { (h.keep)(h.ctx, key.as_ptr(), data.as_ptr(), data.len()) };
}

/// The bytes a DLL before this one kept under `key`, copied.
pub fn kept(key: &str) -> Option<Vec<u8>> {
    let h = host()?;
    let key = CString::new(key).ok()?;
    let (mut data, mut len) = (std::ptr::null::<u8>(), 0usize);
    // SAFETY: the executable's function; the bytes stay valid until the next keep of this key, and are copied at once.
    let found = unsafe { (h.kept)(h.ctx, key.as_ptr(), &mut data, &mut len) } != 0;
    (found && !data.is_null()).then(|| unsafe { std::slice::from_raw_parts(data, len) }.to_vec())
}

/// Numbers kept as little-endian i64s (a window's id, a render target's, sizes).
pub fn keep_numbers(key: &str, numbers: &[i64]) {
    keep(key, &numbers.iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<u8>>());
}

pub fn kept_numbers(key: &str) -> Option<Vec<i64>> {
    let bytes = kept(key)?;
    (bytes.len() % 8 == 0).then(|| bytes.chunks_exact(8).map(|c| i64::from_le_bytes(c.try_into().unwrap())).collect())
}

/// The DLL's entry: FrogLight's `main` with the process's arguments (`--hot <dll>` left out), under the executable's
/// HotHost. Returns RELOAD when it let go for a newer build, else the exit code (most ways out end the process before).
#[cfg(feature = "hot-core")]
#[unsafe(no_mangle)]
pub unsafe extern "C" fn froglight_hot_main(host: *const HotHost) -> i32 {
    if host.is_null() {
        return 70;
    }
    // SAFETY: the executable's HotHost, the size read first.
    let size = unsafe { std::ptr::addr_of!((*host).size).read_unaligned() };
    if (size as usize) < size_of::<HotHost>() || unsafe { (*host).abi } != ABI {
        eprintln!("froglight --hot: this froglight_core was built for another froglight (handshake {ABI}): build both again");
        return 70;
    }
    HOST.store(host as *mut HotHost, Ordering::Release);
    let code = match std::panic::catch_unwind(crate::main) {
        Ok(()) if reloading() => RELOAD,
        Ok(()) => 0,
        Err(_) => 101,
    };
    use std::io::Write;
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();
    code
}

/// The executable's side: runs FrogLight from `dll`, then from each newer build of it, in this process. Never returns.
pub fn launch(dll: &str) -> ! {
    let dll = std::path::absolute(dll).unwrap_or_else(|_| dll.into());
    let mut state = Box::new(launcher::State::new(dll));
    let mut generation = 0u32;
    let mut core = match state.load_now() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("froglight --hot: {e}");
            std::process::exit(70);
        }
    };
    let dll_c = CString::new(state.dll.to_string_lossy().into_owned()).unwrap_or_default();
    loop {
        generation += 1;
        let ctx = &mut *state as *mut launcher::State as *mut c_void;
        // (Kept for the process: an old DLL's threads may still read theirs after it let go.)
        let host: &'static HotHost = Box::leak(Box::new(HotHost {
            size: size_of::<HotHost>() as u32,
            abi: ABI,
            generation,
            ctx,
            keep: launcher::keep,
            kept: launcher::kept,
            newer: launcher::newer,
            dll: dll_c.as_ptr(),
        }));
        if generation > 1 {
            println!(
                "HOTCORE {{\"event\":\"reloaded\",\"generation\":{generation},\"loadMs\":{:.1},\"dll\":{}}}",
                core.load_ms,
                json(&state.dll.to_string_lossy())
            );
        }
        // SAFETY: the DLL's froglight_hot_main, checked present by load; the HotHost and the state outlive the call.
        let code = unsafe { (core.entry)(host) };
        if code != RELOAD {
            std::process::exit(code);
        }
        // The newer build newer() found ready (loaded then), else (a DLL that asked by itself) whatever is on disk now.
        core = match state.ready.take().map(Ok).unwrap_or_else(|| state.load_now()) {
            Ok(c) => c,
            Err(e) => {
                eprintln!("froglight --hot: {e}");
                std::process::exit(70);
            }
        };
    }
}

fn json(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

mod launcher {
    use std::collections::HashMap;
    use std::ffi::{CStr, c_char, c_void};
    use std::path::PathBuf;
    use std::time::{Duration, Instant, SystemTime};

    use super::HotHost;
    use crate::engine::os::Library;

    /// A build seen this long unchanged is taken: the linker and cargo's copy are done with it.
    const SETTLED: Duration = Duration::from_millis(400);

    pub struct Core {
        pub entry: unsafe extern "C" fn(*const HotHost) -> i32,
        pub load_ms: f64,
    }

    pub struct State {
        pub dll: PathBuf,
        store: HashMap<Vec<u8>, Vec<u8>>,
        /// The build loaded last: its size and time, as the file was when copied.
        loaded: Option<(u64, SystemTime)>,
        /// A build seen but not settled yet, and since when.
        seen: Option<((u64, SystemTime), Instant)>,
        /// A build that failed to load (kept to not try it again until it changes).
        refused: Option<(u64, SystemTime)>,
        pub ready: Option<Core>,
        copies: u32,
    }

    fn stamp(path: &std::path::Path) -> Option<(u64, SystemTime)> {
        let m = std::fs::metadata(path).ok()?;
        Some((m.len(), m.modified().ok()?))
    }

    impl State {
        pub fn new(dll: PathBuf) -> State {
            State { dll, store: HashMap::new(), loaded: None, seen: None, refused: None, ready: None, copies: 0 }
        }

        /// The DLL as it is on disk, copied aside and loaded.
        pub fn load_now(&mut self) -> Result<Core, String> {
            let stamp = stamp(&self.dll).ok_or_else(|| {
                format!(
                    "{} not found: build it (cargo build --profile hot --manifest-path native/froglight-core/Cargo.toml)",
                    self.dll.display()
                )
            })?;
            self.load(stamp)
        }

        fn load(&mut self, stamp: (u64, SystemTime)) -> Result<Core, String> {
            let started = Instant::now();
            // A folder of copies for this process (the build overwrites the DLL it wrote; a loaded one cannot be): the
            // folders of processes gone are emptied on the way (a loaded DLL refuses to go: its process still runs).
            let root = std::env::temp_dir().join("froglight-hot");
            let folder = root.join(std::process::id().to_string());
            if self.copies == 0
                && let Ok(entries) = std::fs::read_dir(&root)
            {
                for e in entries.flatten().filter(|e| e.path() != folder) {
                    let _ = std::fs::remove_dir_all(e.path());
                }
            }
            std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
            self.copies += 1;
            let stem = self.dll.file_stem().map_or("froglight_core".into(), |s| s.to_string_lossy().into_owned());
            let ext = self.dll.extension().map_or("dll".into(), |s| s.to_string_lossy().into_owned());
            let copy = folder.join(format!("{stem}-{}.{ext}", self.copies));
            std::fs::copy(&self.dll, &copy).map_err(|e| format!("{} copied to {}: {e}", self.dll.display(), copy.display()))?;
            let library = Library::open(&copy)?;
            let entry = library
                .symbol(b"froglight_hot_main\0")
                .ok_or_else(|| format!("{}: no froglight_hot_main (not a froglight_core build?)", self.dll.display()))?;
            // (The library is never closed: see the module's comment.)
            std::mem::forget(library);
            self.loaded = Some(stamp);
            // SAFETY: froglight_hot_main's signature, as hot.rs exports it.
            let entry: unsafe extern "C" fn(*const HotHost) -> i32 = unsafe { std::mem::transmute(entry) };
            Ok(Core { entry, load_ms: started.elapsed().as_secs_f64() * 1000.0 })
        }

        /// A newer build settled on disk, loaded now (once): ready to take over.
        fn check(&mut self) -> bool {
            if self.ready.is_some() {
                return true;
            }
            let Some(now) = stamp(&self.dll) else { return false };
            if Some(now) == self.loaded || Some(now) == self.refused {
                self.seen = None;
                return false;
            }
            match self.seen {
                Some((s, since)) if s == now && since.elapsed() >= SETTLED => {}
                Some((s, _)) if s == now => return false,
                _ => {
                    self.seen = Some((now, Instant::now()));
                    return false;
                }
            }
            self.seen = None;
            match self.load(now) {
                Ok(core) => {
                    self.ready = Some(core);
                    true
                }
                Err(e) => {
                    eprintln!("froglight --hot: the new build is not taken: {e}");
                    println!("HOTCORE {{\"event\":\"failed\",\"error\":{}}}", super::json(&e));
                    self.refused = Some(now);
                    false
                }
            }
        }
    }

    fn state<'a>(ctx: *mut c_void) -> &'a mut State {
        // SAFETY: the context launch gives with its HotHost: its boxed State, on the thread that called the DLL.
        unsafe { &mut *(ctx as *mut State) }
    }

    fn key<'a>(key: *const c_char) -> &'a [u8] {
        // SAFETY: the DLL's C string.
        unsafe { CStr::from_ptr(key) }.to_bytes()
    }

    pub unsafe extern "C" fn keep(ctx: *mut c_void, k: *const c_char, data: *const u8, len: usize) {
        if k.is_null() {
            return;
        }
        let s = state(ctx);
        if len == 0 || data.is_null() {
            s.store.remove(key(k));
        } else {
            // SAFETY: the DLL's bytes, copied here.
            s.store.insert(key(k).to_vec(), unsafe { std::slice::from_raw_parts(data, len) }.to_vec());
        }
    }

    pub unsafe extern "C" fn kept(ctx: *mut c_void, k: *const c_char, data: *mut *const u8, len: *mut usize) -> i32 {
        if k.is_null() || data.is_null() || len.is_null() {
            return 0;
        }
        match state(ctx).store.get(key(k)) {
            Some(v) => {
                // SAFETY: checked non-null; the DLL copies the bytes before the next keep.
                unsafe {
                    data.write(v.as_ptr());
                    len.write(v.len());
                }
                1
            }
            None => 0,
        }
    }

    pub unsafe extern "C" fn newer(ctx: *mut c_void) -> i32 {
        i32::from(state(ctx).check())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn scratch(name: &str) -> PathBuf {
            let dir = std::env::temp_dir().join(format!("froglight-hot-test-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            dir.join(name)
        }

        #[test]
        fn bytes_kept_by_one_build_are_found_by_the_next_and_forgotten() {
            let mut s = State::new(scratch("none.dll"));
            let ctx = &mut s as *mut State as *mut c_void;
            let get = |key: &CStr| {
                let (mut data, mut len) = (std::ptr::null::<u8>(), 0usize);
                let found = unsafe { kept(ctx, key.as_ptr(), &mut data, &mut len) } != 0;
                found.then(|| unsafe { std::slice::from_raw_parts(data, len) }.to_vec())
            };
            unsafe { keep(ctx, c"batch.window".as_ptr(), [1u8, 2, 3].as_ptr(), 3) };
            assert_eq!(get(c"batch.window"), Some(vec![1, 2, 3]));
            unsafe { keep(ctx, c"batch.window".as_ptr(), [9u8].as_ptr(), 1) };
            assert_eq!(get(c"batch.window"), Some(vec![9]));
            unsafe { keep(ctx, c"batch.window".as_ptr(), std::ptr::null(), 0) };
            assert_eq!(get(c"batch.window"), None);
            assert_eq!(get(c"run.scroll"), None);
        }

        #[test]
        fn a_build_is_taken_once_settled_and_one_that_does_not_load_is_refused_until_it_changes() {
            let path = scratch("froglight_core.dll");
            std::fs::write(&path, b"not a library").unwrap();
            let mut s = State::new(path.clone());
            let settled = || std::thread::sleep(SETTLED + Duration::from_millis(100));
            // Seen, not settled yet: not taken.
            assert!(!s.check());
            assert!(!s.check());
            settled();
            // Settled, but it does not load: refused, and not tried again while it stays as it is.
            assert!(!s.check());
            assert!(s.refused.is_some() && s.ready.is_none());
            settled();
            assert!(!s.check());
            assert!(s.seen.is_none());
            // Changed: seen again.
            std::fs::write(&path, b"still not a library, longer").unwrap();
            assert!(!s.check());
            assert!(s.seen.is_some());
        }
    }
}
