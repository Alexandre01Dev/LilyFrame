//! Shells on pseudo-terminals for a page's scripts (the DOM's `lilyframe.pty`): an application such as VsCompiled runs
//! its integrated terminal on them, xterm.js drawing what the shell writes. Only a world the host granted the `pty`
//! capability (`grants.rs`: `--grant pty`, an approved application) is given them, never because of where its page came
//! from: whoever has them runs any program as the user.
//!
//! Windows: a ConPTY (Windows 10 1809 and later). A thread per shell reads what it writes, another writes what it is
//! sent (a paste larger than the pipe would otherwise stop the window), a third waits for it to end; what they read
//! is kept until the host takes it (`take_events`, at its next frame), and the host's thread is woken for it (a message
//! posted to it, which ends its wait for input). macOS and Linux: a pty pair (`openpty`), the shell a session leader on
//! it, the same three threads, the host's wake given by `set_wake`.
//!
//! The operations, as `host_op` passes them:
//! - `pty.available` → `{"available":true,"build":26200,"systemRoot":"C:\\WINDOWS"}` or `{"available":false}`;
//! - `pty.spawn` `{"file","args":[],"cwd","cols","rows","env":{}|null}` → `{"id","pid"}` or `{"e":"message"}`;
//! - `pty.write` `"<id> <base64 bytes>"`, `pty.resize` `"<id> <cols> <rows>"`, `pty.kill` `"<id>"`;
//! - `pty.env` → the host process's environment as a JSON object.
//!
//! `LF_TRACE_PTY=1` prints each read of a shell's output and each batch given to the page.

use crate::files::{base64_decode, base64_encode};
use crate::json;
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// What a shell's threads leave for the host.
#[derive(Default)]
struct Shared {
    output: Vec<u8>,
    /// The exit code, once the shell has ended.
    exit: Option<i32>,
    /// The reading thread has seen the end of the output.
    drained: bool,
    exited_at: Option<std::time::Instant>,
}

struct Session {
    shared: std::sync::Arc<Mutex<Shared>>,
    os: os::Pty,
}

static SESSIONS: Mutex<Option<HashMap<u32, Session>>> = Mutex::new(None);
static NEXT_ID: AtomicU32 = AtomicU32::new(1);

/// How another thread wakes the host's loop (its wait for input), given by the host: a shell's threads outside Windows
/// (on Windows they post to the thread that started the shell), and on every platform what `wake_host_loop` serves (a
/// plugin's or the Electron main process's news, a program's output).
static WAKE: std::sync::OnceLock<fn()> = std::sync::OnceLock::new();

/// The host's wake of its loop from any thread (FrogLight: a message posted to its loop's thread on Windows, the
/// engine's `window_post_empty_event` elsewhere). Without it, that news waits for the loop's next turn: up to its
/// longest sleep (FrogLight: 5 s once it has given its memory back at rest).
pub fn set_wake(f: fn()) {
    let _ = WAKE.set(f);
}

/// Wakes the host's loop from any thread, when the host gave its wake (`set_wake`).
pub(crate) fn wake_host_loop() {
    if let Some(f) = WAKE.get() {
        f();
    }
}

/// Once set (`record_spawns`), for the rest of the process `pty.spawn` starts nothing: it notes what it was asked.
static RECORD_ONLY: AtomicBool = AtomicBool::new(false);
thread_local! {
    static RECORDED: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// For tests (a host never calls it): from now on in this process, `pty.spawn` starts no program, whatever asks and
/// whatever a change to the checks lets through; it notes the request (`spawns_recorded`, on the thread that asked)
/// and answers `{"id":0,"pid":0}`. The trust model's tests ask for programs and must never start one (the counter-check
/// of 2026-11-25: under a mutation of the checks, a test had ConPTY run `cmd.exe /c echo pwned`).
pub fn record_spawns() {
    RECORD_ONLY.store(true, Ordering::SeqCst);
}

/// The `pty.spawn` requests this thread made since `record_spawns` (their JSON), taken.
pub fn spawns_recorded() -> Vec<String> {
    RECORDED.with(|r| std::mem::take(&mut *r.borrow_mut()))
}

fn with_sessions<T>(f: impl FnOnce(&mut HashMap<u32, Session>) -> T) -> T {
    let mut guard = SESSIONS.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(HashMap::new))
}

/// A host operation `pty.*`; None for one it does not know.
pub fn operate(op: &str, arg: &str) -> Option<String> {
    match op {
        "pty.available" => Some(os::info()),
        "pty.env" => {
            let mut out = String::from("{");
            for (i, (k, v)) in std::env::vars_os().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&format!("{}:{}", json::quote(&k.to_string_lossy()), json::quote(&v.to_string_lossy())));
            }
            out.push('}');
            Some(out)
        }
        "pty.spawn" => Some(spawn(arg).unwrap_or_else(|e| format!("{{\"e\":{}}}", json::quote(&e)))),
        "pty.write" => {
            let (id, data) = arg.split_once(' ')?;
            let bytes = base64_decode(data)?;
            with_sessions(|s| s.get(&id.parse().ok()?).map(|session| session.os.write(bytes)));
            Some("1".into())
        }
        "pty.resize" => {
            let mut parts = arg.split(' ').map(|p| p.parse::<i64>().ok());
            let (id, cols, rows) = (parts.next()??, parts.next()??, parts.next()??);
            if std::env::var_os("LF_TRACE_PTY").is_some() {
                eprintln!("pty: resize {id} to {cols}x{rows}");
            }
            with_sessions(|s| s.get(&(id as u32)).map(|session| session.os.resize(cols.clamp(1, 4096) as i16, rows.clamp(1, 4096) as i16)));
            Some("1".into())
        }
        "pty.kill" => {
            let id: u32 = arg.trim().parse().ok()?;
            with_sessions(|s| s.get(&id).map(|session| session.os.kill()));
            Some("1".into())
        }
        _ => None,
    }
}

fn spawn(arg: &str) -> Result<String, String> {
    if RECORD_ONLY.load(Ordering::SeqCst) {
        RECORDED.with(|r| r.borrow_mut().push(arg.to_string()));
        return Ok("{\"id\":0,\"pid\":0}".into());
    }
    let a = json::parse(arg).ok_or("bad arguments")?;
    let file = a.get("file").and_then(|v| v.str()).ok_or("no file")?.to_owned();
    let args: Vec<String> = a.get("args").map(|v| v.array().iter().filter_map(|x| x.str().map(str::to_owned)).collect()).unwrap_or_default();
    let cwd = a.get("cwd").and_then(|v| v.str()).filter(|c| !c.is_empty()).map(|c| crate::files::path_of(c).to_string_lossy().into_owned());
    let cols = a.get("cols").and_then(|v| v.int()).unwrap_or(80).clamp(1, 4096) as i16;
    let rows = a.get("rows").and_then(|v| v.int()).unwrap_or(24).clamp(1, 4096) as i16;
    let env: Option<Vec<(String, String)>> = match a.get("env") {
        Some(json::Json::Object(m)) => Some(m.iter().filter_map(|(k, v)| Some((k.clone(), v.str()?.to_owned()))).collect()),
        _ => None,
    };
    if std::env::var_os("LF_TRACE_PTY").is_some() {
        eprintln!("pty: spawn {file} {args:?} in {cwd:?} at {cols}x{rows}");
    }
    let shared = std::sync::Arc::new(Mutex::new(Shared::default()));
    let (pty, pid) = os::Pty::spawn(&file, &args, cwd.as_deref(), env.as_deref(), cols, rows, shared.clone())?;
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    with_sessions(|s| s.insert(id, Session { shared, os: pty }));
    Ok(format!("{{\"id\":{id},\"pid\":{pid}}}"))
}

/// Whether a shell has something for the page (output, or its end): the host takes it at its next frame.
pub fn pending() -> bool {
    with_sessions(|s| {
        s.values().any(|session| {
            let sh = session.shared.lock().unwrap_or_else(|e| e.into_inner());
            !sh.output.is_empty() || ended(&sh)
        })
    })
}

/// A shell's end, told once what it wrote is all read (or a second after it ended, its output never closing).
fn ended(sh: &Shared) -> bool {
    sh.exit.is_some() && sh.output.is_empty() && (sh.drained || sh.exited_at.is_some_and(|t| t.elapsed().as_secs_f64() > 1.0))
}

/// What the shells wrote since the last call, and those that ended (dropped then), as the page's `__lily_pty` reads it:
/// `[[id,"base64",exit|null],…]`; None when there is nothing.
pub fn take_events() -> Option<String> {
    let mut out = Vec::new();
    with_sessions(|s| {
        let mut gone = Vec::new();
        for (id, session) in s.iter() {
            let mut sh = session.shared.lock().unwrap_or_else(|e| e.into_inner());
            let data = std::mem::take(&mut sh.output);
            let exit = if ended(&sh) { sh.exit } else { None };
            if !data.is_empty() || exit.is_some() {
                out.push(format!(
                    "[{id},\"{}\",{}]",
                    base64_encode(&data),
                    exit.map(|c| c.to_string()).unwrap_or_else(|| "null".into())
                ));
            }
            if exit.is_some() {
                gone.push(*id);
            }
        }
        for id in gone {
            s.remove(&id);
        }
    });
    if std::env::var_os("LF_TRACE_PTY").is_some() && !out.is_empty() {
        eprintln!("pty: {} events for the page", out.len());
    }
    if out.is_empty() { None } else { Some(format!("[{}]", out.join(","))) }
}

#[cfg(windows)]
mod os {
    use super::Shared;
    use std::ffi::c_void;
    use std::sync::mpsc::{Sender, channel};
    use std::sync::{Arc, Mutex};

    type Handle = *mut c_void;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Coord {
        x: i16,
        y: i16,
    }
    #[repr(C)]
    struct StartupInfoW {
        cb: u32,
        reserved: *mut u16,
        desktop: *mut u16,
        title: *mut u16,
        x: u32,
        y: u32,
        x_size: u32,
        y_size: u32,
        x_count_chars: u32,
        y_count_chars: u32,
        fill_attribute: u32,
        flags: u32,
        show_window: u16,
        reserved2_size: u16,
        reserved2: *mut u8,
        std_input: Handle,
        std_output: Handle,
        std_error: Handle,
    }
    #[repr(C)]
    struct StartupInfoExW {
        startup_info: StartupInfoW,
        attribute_list: *mut c_void,
    }
    #[repr(C)]
    struct ProcessInformation {
        process: Handle,
        thread: Handle,
        process_id: u32,
        thread_id: u32,
    }
    #[repr(C)]
    struct OsVersionInfoW {
        size: u32,
        major: u32,
        minor: u32,
        build: u32,
        platform: u32,
        csd: [u16; 128],
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreatePipe(read: *mut Handle, write: *mut Handle, attributes: *const c_void, size: u32) -> i32;
        fn CreatePseudoConsole(size: Coord, input: Handle, output: Handle, flags: u32, console: *mut Handle) -> i32;
        fn ResizePseudoConsole(console: Handle, size: Coord) -> i32;
        fn ClosePseudoConsole(console: Handle);
        fn InitializeProcThreadAttributeList(list: *mut c_void, count: u32, flags: u32, size: *mut usize) -> i32;
        fn UpdateProcThreadAttribute(
            list: *mut c_void,
            flags: u32,
            attribute: usize,
            value: *const c_void,
            size: usize,
            previous: *mut c_void,
            returned: *mut usize,
        ) -> i32;
        fn DeleteProcThreadAttributeList(list: *mut c_void);
        fn CreateProcessW(
            application: *const u16,
            command_line: *mut u16,
            process_attributes: *const c_void,
            thread_attributes: *const c_void,
            inherit_handles: i32,
            flags: u32,
            environment: *const c_void,
            directory: *const u16,
            startup: *const StartupInfoW,
            information: *mut ProcessInformation,
        ) -> i32;
        fn ReadFile(file: Handle, buffer: *mut u8, size: u32, read: *mut u32, overlapped: *mut c_void) -> i32;
        fn WriteFile(file: Handle, buffer: *const u8, size: u32, written: *mut u32, overlapped: *mut c_void) -> i32;
        fn CloseHandle(handle: Handle) -> i32;
        fn WaitForSingleObject(handle: Handle, ms: u32) -> u32;
        fn GetExitCodeProcess(process: Handle, code: *mut u32) -> i32;
        fn TerminateProcess(process: Handle, code: u32) -> i32;
        fn GetCurrentThreadId() -> u32;
        fn GetLastError() -> u32;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn PostThreadMessageW(thread: u32, message: u32, w: usize, l: isize) -> i32;
    }
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn RtlGetVersion(info: *mut OsVersionInfoW) -> i32;
    }

    const PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE: usize = 0x0002_0016;
    const EXTENDED_STARTUPINFO_PRESENT: u32 = 0x0008_0000;
    const CREATE_UNICODE_ENVIRONMENT: u32 = 0x0000_0400;
    const STARTF_USESTDHANDLES: u32 = 0x0000_0100;
    const INVALID_HANDLE_VALUE: Handle = -1isize as Handle;
    const INFINITE: u32 = 0xFFFF_FFFF;
    const WM_NULL: u32 = 0;

    /// A handle moved to a thread (the threads own what they are given).
    struct Owned(Handle);
    unsafe impl Send for Owned {}

    pub struct Pty {
        console: Arc<Mutex<Option<Owned>>>,
        process: Arc<Mutex<Option<Owned>>>,
        input: Sender<Vec<u8>>,
    }
    // (The handles are used under their mutexes; the sender is Send.)
    unsafe impl Send for Pty {}

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// One argument quoted as CommandLineToArgvW reads it back.
    fn quote(arg: &str, out: &mut String) {
        if !arg.is_empty() && !arg.contains([' ', '\t', '\n', '\x0b', '"']) {
            out.push_str(arg);
            return;
        }
        out.push('"');
        let mut backslashes = 0;
        for c in arg.chars() {
            match c {
                '\\' => backslashes += 1,
                '"' => {
                    out.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                    out.push('"');
                    backslashes = 0;
                }
                _ => {
                    out.extend(std::iter::repeat_n('\\', backslashes));
                    out.push(c);
                    backslashes = 0;
                }
            }
        }
        out.extend(std::iter::repeat_n('\\', backslashes * 2));
        out.push('"');
    }

    /// The environment block: this process's, with the page's entries over it (names compared as Windows does),
    /// sorted as CreateProcess wants it.
    fn environment(extra: &[(String, String)]) -> Vec<u16> {
        let mut all: Vec<(String, String)> = std::env::vars_os()
            .map(|(k, v)| (k.to_string_lossy().into_owned(), v.to_string_lossy().into_owned()))
            .filter(|(k, _)| !k.is_empty() && !k.starts_with('='))
            .collect();
        for (k, v) in extra {
            if k.is_empty() || k.contains('=') {
                continue;
            }
            all.retain(|(name, _)| !name.eq_ignore_ascii_case(k));
            all.push((k.clone(), v.clone()));
        }
        all.sort_by_key(|(k, _)| k.to_uppercase());
        let mut block = Vec::new();
        for (k, v) in all {
            block.extend(format!("{k}={v}").encode_utf16());
            block.push(0);
        }
        block.push(0);
        block
    }

    fn wake(thread: u32) {
        // SAFETY: posting an empty message to a thread id; a thread that is gone makes it fail, which is harmless.
        unsafe { PostThreadMessageW(thread, WM_NULL, 0, 0) };
    }

    pub fn info() -> String {
        let mut v = OsVersionInfoW { size: std::mem::size_of::<OsVersionInfoW>() as u32, major: 0, minor: 0, build: 0, platform: 0, csd: [0; 128] };
        // SAFETY: the structure is sized as RtlGetVersion reads it.
        unsafe { RtlGetVersion(&mut v) };
        // ConPTY came with Windows 10 1809 (build 17763).
        let available = v.major > 10 || (v.major == 10 && v.build >= 17763);
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
        // The shells found here, for a page granted `pty` but not the whole disk (it cannot look for them itself: its
        // `fs` stays in its folders).
        let windows_powershell = format!("{root}\\System32\\WindowsPowerShell\\v1.0\\powershell.exe");
        let pwsh = ["C:\\Program Files\\PowerShell\\7\\pwsh.exe", "C:\\Program Files\\PowerShell\\7-preview\\pwsh.exe"]
            .into_iter()
            .find(|p| std::path::Path::new(p).is_file());
        let mut shells: Vec<String> = Vec::new();
        let shell = |name: &str, path: &str, args: &str| format!("{{\"name\":{},\"path\":{},\"args\":[{args}]}}", crate::json::quote(name), crate::json::quote(path));
        if let Some(p) = pwsh {
            shells.push(shell("PowerShell", p, ""));
            shells.push(shell("Windows PowerShell", &windows_powershell, ""));
        } else {
            shells.push(shell("PowerShell", &windows_powershell, ""));
        }
        shells.push(shell("Command Prompt", &format!("{root}\\System32\\cmd.exe"), ""));
        if let Some(b) = ["C:\\Program Files\\Git\\bin\\bash.exe", "C:\\Program Files (x86)\\Git\\bin\\bash.exe"].into_iter().find(|p| std::path::Path::new(p).is_file()) {
            shells.push(shell("Git Bash", b, "\"--login\",\"-i\""));
        }
        format!("{{\"available\":{available},\"build\":{},\"systemRoot\":{},\"shells\":[{}]}}", v.build, crate::json::quote(&root), shells.join(","))
    }

    impl Pty {
        pub fn spawn(
            file: &str,
            args: &[String],
            cwd: Option<&str>,
            env: Option<&[(String, String)]>,
            cols: i16,
            rows: i16,
            shared: Arc<Mutex<Shared>>,
        ) -> Result<(Pty, u32), String> {
            let host_thread = unsafe { GetCurrentThreadId() };
            let (mut in_read, mut in_write, mut out_read, mut out_write) =
                (std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
            // SAFETY: plain Win32 calls on handles made here; each failure path closes what was made.
            unsafe {
                if CreatePipe(&mut in_read, &mut in_write, std::ptr::null(), 0) == 0 {
                    return Err(format!("CreatePipe failed ({})", GetLastError()));
                }
                if CreatePipe(&mut out_read, &mut out_write, std::ptr::null(), 0) == 0 {
                    CloseHandle(in_read);
                    CloseHandle(in_write);
                    return Err(format!("CreatePipe failed ({})", GetLastError()));
                }
                let mut console: Handle = std::ptr::null_mut();
                let hr = CreatePseudoConsole(Coord { x: cols, y: rows }, in_read, out_write, 0, &mut console);
                // The pseudo console has its own copies of its ends.
                CloseHandle(in_read);
                CloseHandle(out_write);
                if hr < 0 {
                    CloseHandle(in_write);
                    CloseHandle(out_read);
                    return Err(format!("CreatePseudoConsole failed (0x{hr:08x})"));
                }
                let mut size = 0usize;
                InitializeProcThreadAttributeList(std::ptr::null_mut(), 1, 0, &mut size);
                let mut list = vec![0u8; size.max(64)];
                let list_ptr = list.as_mut_ptr() as *mut c_void;
                let fail = |what: &str| {
                    let e = format!("{what} failed ({})", GetLastError());
                    ClosePseudoConsole(console);
                    CloseHandle(in_write);
                    CloseHandle(out_read);
                    e
                };
                if InitializeProcThreadAttributeList(list_ptr, 1, 0, &mut size) == 0 {
                    return Err(fail("InitializeProcThreadAttributeList"));
                }
                if UpdateProcThreadAttribute(
                    list_ptr,
                    0,
                    PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE,
                    console as *const c_void,
                    std::mem::size_of::<Handle>(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                ) == 0
                {
                    DeleteProcThreadAttributeList(list_ptr);
                    return Err(fail("UpdateProcThreadAttribute"));
                }
                let mut si: StartupInfoExW = std::mem::zeroed();
                si.startup_info.cb = std::mem::size_of::<StartupInfoExW>() as u32;
                // Its standard handles the pseudo console's, never this process's (redirected when FrogLight's own
                // output goes to a file).
                si.startup_info.flags = STARTF_USESTDHANDLES;
                si.startup_info.std_input = INVALID_HANDLE_VALUE;
                si.startup_info.std_output = INVALID_HANDLE_VALUE;
                si.startup_info.std_error = INVALID_HANDLE_VALUE;
                si.attribute_list = list_ptr;
                let mut command = String::new();
                quote(file, &mut command);
                for a in args {
                    command.push(' ');
                    quote(a, &mut command);
                }
                let mut command = wide(&command);
                let directory = cwd.map(wide);
                let block = environment(env.unwrap_or(&[]));
                let mut pi: ProcessInformation = std::mem::zeroed();
                let ok = CreateProcessW(
                    std::ptr::null(),
                    command.as_mut_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    0,
                    EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT,
                    block.as_ptr() as *const c_void,
                    directory.as_ref().map_or(std::ptr::null(), |d| d.as_ptr()),
                    &si.startup_info,
                    &mut pi,
                );
                DeleteProcThreadAttributeList(list_ptr);
                if ok == 0 {
                    return Err(fail(&format!("CreateProcess of {file}")));
                }
                CloseHandle(pi.thread);

                let console = Arc::new(Mutex::new(Some(Owned(console))));
                let process = Arc::new(Mutex::new(Some(Owned(pi.process))));
                // Reading: what the shell writes, kept for the host, its thread woken.
                {
                    let shared = shared.clone();
                    let out = Owned(out_read);
                    std::thread::Builder::new()
                        .name("pty-read".into())
                        .spawn(move || {
                            let out = out;
                            let mut buffer = vec![0u8; 64 * 1024];
                            loop {
                                let mut read = 0u32;
                                let ok = ReadFile(out.0, buffer.as_mut_ptr(), buffer.len() as u32, &mut read, std::ptr::null_mut());
                                if std::env::var_os("LF_TRACE_PTY").is_some() {
                                    eprintln!("pty: read ok={ok} {read} bytes (error {})", if ok == 0 { GetLastError() } else { 0 });
                                }
                                if ok == 0 || read == 0 {
                                    break;
                                }
                                shared.lock().unwrap_or_else(|e| e.into_inner()).output.extend_from_slice(&buffer[..read as usize]);
                                wake(host_thread);
                            }
                            CloseHandle(out.0);
                            shared.lock().unwrap_or_else(|e| e.into_inner()).drained = true;
                            wake(host_thread);
                        })
                        .map_err(|e| e.to_string())?;
                }
                // Writing: what the page sends, in order, without holding the window up.
                let (input, inputs) = channel::<Vec<u8>>();
                {
                    let pipe = Owned(in_write);
                    std::thread::Builder::new()
                        .name("pty-write".into())
                        .spawn(move || {
                            let pipe = pipe;
                            while let Ok(bytes) = inputs.recv() {
                                let mut at = 0;
                                while at < bytes.len() {
                                    let mut written = 0u32;
                                    let ok = WriteFile(pipe.0, bytes[at..].as_ptr(), (bytes.len() - at) as u32, &mut written, std::ptr::null_mut());
                                    if ok == 0 || written == 0 {
                                        break;
                                    }
                                    at += written as usize;
                                }
                            }
                            CloseHandle(pipe.0);
                        })
                        .map_err(|e| e.to_string())?;
                }
                // Waiting: the shell's end, then the pseudo console closed (which ends its other programs and closes
                // the output, once read).
                {
                    let (console, process, shared) = (console.clone(), process.clone(), shared.clone());
                    let waited = Owned(pi.process);
                    std::thread::Builder::new()
                        .name("pty-wait".into())
                        .spawn(move || {
                            let waited = waited;
                            WaitForSingleObject(waited.0, INFINITE);
                            let mut code = 0u32;
                            GetExitCodeProcess(waited.0, &mut code);
                            if let Some(p) = process.lock().unwrap_or_else(|e| e.into_inner()).take() {
                                CloseHandle(p.0);
                            }
                            {
                                let mut sh = shared.lock().unwrap_or_else(|e| e.into_inner());
                                sh.exit = Some(code as i32);
                                sh.exited_at = Some(std::time::Instant::now());
                            }
                            wake(host_thread);
                            if let Some(c) = console.lock().unwrap_or_else(|e| e.into_inner()).take() {
                                ClosePseudoConsole(c.0);
                            }
                            wake(host_thread);
                        })
                        .map_err(|e| e.to_string())?;
                }
                Ok((Pty { console, process, input }, pi.process_id))
            }
        }

        pub fn write(&self, bytes: Vec<u8>) {
            let _ = self.input.send(bytes);
        }

        pub fn resize(&self, cols: i16, rows: i16) {
            if let Some(c) = self.console.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
                // SAFETY: the pseudo console is open while it is in the mutex.
                unsafe { ResizePseudoConsole(c.0, Coord { x: cols, y: rows }) };
            }
        }

        pub fn kill(&self) {
            if let Some(p) = self.process.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
                // SAFETY: the process handle is open while it is in the mutex (the waiting thread takes it out first).
                unsafe { TerminateProcess(p.0, 1) };
            }
        }
    }
}

#[cfg(unix)]
mod os {
    //! macOS and Linux: a pseudo-terminal pair (`openpty`), the shell started on its slave side as the leader of a
    //! session of its own (`setsid`, the slave its controlling terminal), as Terminal.app does. A thread reads what
    //! it writes, another writes what it is sent, a third waits for its end.
    use super::{Shared, wake_host_loop as wake_host};
    use std::ffi::{c_char, c_int, c_ulong, c_void};
    use std::fs::File;
    use std::io::{Read, Write};
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::os::unix::process::{CommandExt, ExitStatusExt};
    use std::process::{Command, Stdio};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{Sender, channel};
    use std::sync::{Arc, Mutex};

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct WinSize {
        rows: u16,
        cols: u16,
        x: u16,
        y: u16,
    }

    #[cfg(target_os = "macos")]
    #[repr(C)]
    struct Termios {
        iflag: c_ulong,
        oflag: c_ulong,
        cflag: c_ulong,
        lflag: c_ulong,
        cc: [u8; 20],
        ispeed: c_ulong,
        ospeed: c_ulong,
    }

    unsafe extern "C" {
        fn openpty(master: *mut c_int, slave: *mut c_int, name: *mut c_char, termios: *const c_void, win: *const WinSize) -> c_int;
        fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
        fn setsid() -> c_int;
        fn kill(pid: i32, signal: c_int) -> c_int;
        #[cfg(target_os = "macos")]
        fn tcgetattr(fd: c_int, t: *mut Termios) -> c_int;
        #[cfg(target_os = "macos")]
        fn tcsetattr(fd: c_int, when: c_int, t: *const Termios) -> c_int;
    }

    #[cfg(target_os = "macos")]
    const TIOCSWINSZ: c_ulong = 0x8008_7467;
    #[cfg(target_os = "macos")]
    const TIOCSCTTY: c_ulong = 0x2000_7461;
    #[cfg(not(target_os = "macos"))]
    const TIOCSWINSZ: c_ulong = 0x5414;
    #[cfg(not(target_os = "macos"))]
    const TIOCSCTTY: c_ulong = 0x540E;
    const SIGHUP: c_int = 1;
    const SIGKILL: c_int = 9;

    pub struct Pty {
        master: Arc<File>,
        pid: i32,
        done: Arc<AtomicBool>,
        input: Sender<Vec<u8>>,
    }

    /// The shells found on this computer: the user's own first, then the system's and the usual package managers'.
    pub fn info() -> String {
        let mut paths: Vec<String> = Vec::new();
        if let Ok(own) = std::env::var("SHELL") {
            paths.push(own);
        }
        for p in ["/bin/zsh", "/bin/bash", "/opt/homebrew/bin/fish", "/usr/local/bin/fish", "/opt/homebrew/bin/bash", "/bin/sh"] {
            paths.push(p.to_string());
        }
        let mut seen: Vec<String> = Vec::new();
        let mut shells: Vec<String> = Vec::new();
        for p in paths {
            if !p.starts_with('/') || seen.contains(&p) || !std::path::Path::new(&p).is_file() {
                continue;
            }
            let name = std::path::Path::new(&p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.clone());
            shells.push(format!(
                "{{\"name\":{},\"path\":{},\"args\":[{}]}}",
                crate::json::quote(&name),
                crate::json::quote(&p),
                crate::json::quote(login_flag(&name))
            ));
            seen.push(p);
        }
        format!("{{\"available\":{},\"build\":0,\"systemRoot\":\"/\",\"posix\":true,\"shells\":[{}]}}", !shells.is_empty(), shells.join(","))
    }

    /// How a shell is asked to be a login shell (it reads the user's profile, as Terminal.app's does): zsh and bash as
    /// VS Code spells it on macOS (`--login`, `terminalProfileResolverService`: a terminal it revives before the shells
    /// are listed asks for `/bin/zsh --login`, which a page checking the shells it starts against this list took for an
    /// unknown program), the others `-l` (dash, a Linux's /bin/sh, refuses `--login`).
    pub(crate) fn login_flag(name: &str) -> &'static str {
        if matches!(name, "zsh" | "bash") { "--login" } else { "-l" }
    }

    impl Pty {
        pub fn spawn(
            file: &str,
            args: &[String],
            cwd: Option<&str>,
            env: Option<&[(String, String)]>,
            cols: i16,
            rows: i16,
            shared: Arc<Mutex<Shared>>,
        ) -> Result<(Pty, u32), String> {
            let size = WinSize { rows: rows.max(1) as u16, cols: cols.max(1) as u16, x: 0, y: 0 };
            let (mut m, mut s) = (-1 as c_int, -1 as c_int);
            // SAFETY: out pointers to two ints, no name, default modes, the size by pointer.
            if unsafe { openpty(&mut m, &mut s, std::ptr::null_mut(), std::ptr::null(), &size) } != 0 {
                return Err(format!("openpty failed ({})", std::io::Error::last_os_error()));
            }
            // SAFETY: both descriptors were just made here and are owned from now on.
            let (master, slave) = unsafe { (OwnedFd::from_raw_fd(m), OwnedFd::from_raw_fd(s)) };
            // Its input as UTF-8 (the line editor's backspace over a multi-byte character).
            #[cfg(target_os = "macos")]
            // SAFETY: a termios of the size the system reads and writes.
            unsafe {
                let mut t: Termios = std::mem::zeroed();
                if tcgetattr(master.as_raw_fd(), &mut t) == 0 {
                    t.iflag |= 0x4000; // IUTF8
                    tcsetattr(master.as_raw_fd(), 0, &t);
                }
            }
            let mut command = Command::new(file);
            command.args(args);
            if let Some(dir) = cwd {
                command.current_dir(dir);
            }
            let page_sets_term = env.is_some_and(|e| e.iter().any(|(k, _)| k == "TERM"));
            if !page_sets_term {
                command.env("TERM", "xterm-256color");
            }
            if !env.is_some_and(|e| e.iter().any(|(k, _)| k == "COLORTERM")) {
                command.env("COLORTERM", "truecolor");
            }
            for (k, v) in env.unwrap_or(&[]) {
                if !k.is_empty() && !k.contains(['=', '\0']) && !v.contains('\0') {
                    command.env(k, v);
                }
            }
            let to_slave = |fd: &OwnedFd| fd.try_clone().map(Stdio::from).map_err(|e| e.to_string());
            command.stdin(to_slave(&slave)?).stdout(to_slave(&slave)?).stderr(to_slave(&slave)?);
            // SAFETY: only async-signal-safe calls between the fork and the exec: a session of its own, the slave (its
            // stdin, already duplicated by the Command) its controlling terminal.
            unsafe {
                command.pre_exec(|| {
                    setsid();
                    ioctl(0, TIOCSCTTY, 0);
                    Ok(())
                });
            }
            let mut child = command.spawn().map_err(|e| format!("{file}: {e}"))?;
            drop(command);
            drop(slave);
            let pid = child.id();
            let master: Arc<File> = Arc::new(File::from(master));
            let done = Arc::new(AtomicBool::new(false));
            // Reading.
            {
                let (shared, mut out) = (shared.clone(), master.try_clone().map_err(|e| e.to_string())?);
                std::thread::Builder::new()
                    .name("pty-read".into())
                    .spawn(move || {
                        let mut buffer = vec![0u8; 64 * 1024];
                        loop {
                            match out.read(&mut buffer) {
                                Ok(0) | Err(_) => break,
                                Ok(n) => {
                                    if std::env::var_os("LF_TRACE_PTY").is_some() {
                                        eprintln!("pty: read {n} bytes");
                                    }
                                    shared.lock().unwrap_or_else(|e| e.into_inner()).output.extend_from_slice(&buffer[..n]);
                                    wake_host();
                                }
                            }
                        }
                        shared.lock().unwrap_or_else(|e| e.into_inner()).drained = true;
                        wake_host();
                    })
                    .map_err(|e| e.to_string())?;
            }
            // Writing: in order, without holding the window up.
            let (input, inputs) = channel::<Vec<u8>>();
            {
                let mut pipe = master.try_clone().map_err(|e| e.to_string())?;
                std::thread::Builder::new()
                    .name("pty-write".into())
                    .spawn(move || {
                        while let Ok(bytes) = inputs.recv() {
                            if pipe.write_all(&bytes).is_err() {
                                break;
                            }
                        }
                    })
                    .map_err(|e| e.to_string())?;
            }
            // Waiting: the shell's end (a signal's: 128 and it, as shells say it).
            {
                let (shared, done) = (shared.clone(), done.clone());
                std::thread::Builder::new()
                    .name("pty-wait".into())
                    .spawn(move || {
                        let code = match child.wait() {
                            Ok(status) => status.code().or_else(|| status.signal().map(|s| 128 + s)).unwrap_or(1),
                            Err(_) => 1,
                        };
                        done.store(true, Ordering::SeqCst);
                        {
                            let mut sh = shared.lock().unwrap_or_else(|e| e.into_inner());
                            sh.exit = Some(code);
                            sh.exited_at = Some(std::time::Instant::now());
                        }
                        wake_host();
                    })
                    .map_err(|e| e.to_string())?;
            }
            Ok((Pty { master, pid: pid as i32, done, input }, pid))
        }

        pub fn write(&self, bytes: Vec<u8>) {
            let _ = self.input.send(bytes);
        }

        pub fn resize(&self, cols: i16, rows: i16) {
            let size = WinSize { rows: rows.max(1) as u16, cols: cols.max(1) as u16, x: 0, y: 0 };
            // SAFETY: the master is open while the Pty is; the size is read by the call only.
            unsafe { ioctl(self.master.as_raw_fd(), TIOCSWINSZ, &size) };
        }

        /// Hangs the shell up (its programs with it: its process group), then kills what is still there two seconds on.
        pub fn kill(&self) {
            if self.done.load(Ordering::SeqCst) || self.pid <= 1 {
                return;
            }
            let (pid, done) = (self.pid, self.done.clone());
            // SAFETY: signals to the shell's own process group (it is the leader of a session of its own).
            unsafe { kill(-pid, SIGHUP) };
            let _ = std::thread::Builder::new().name("pty-kill".into()).spawn(move || {
                std::thread::sleep(std::time::Duration::from_secs(2));
                if !done.load(Ordering::SeqCst) {
                    // SAFETY: as above.
                    unsafe { kill(-pid, SIGKILL) };
                }
            });
        }
    }
}

#[cfg(not(any(windows, unix)))]
mod os {
    use super::Shared;
    use std::sync::{Arc, Mutex};

    pub struct Pty;

    pub fn info() -> String {
        "{\"available\":false}".into()
    }

    impl Pty {
        pub fn spawn(
            _file: &str,
            _args: &[String],
            _cwd: Option<&str>,
            _env: Option<&[(String, String)]>,
            _cols: i16,
            _rows: i16,
            _shared: Arc<Mutex<Shared>>,
        ) -> Result<(Pty, u32), String> {
            Err("no pseudo-terminal on this system yet".into())
        }
        pub fn write(&self, _bytes: Vec<u8>) {}
        pub fn resize(&self, _cols: i16, _rows: i16) {}
        pub fn kill(&self) {}
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn a_shell_writes_through_the_pseudo_console_and_its_end_is_told_once() {
        let info = json::parse(&operate("pty.available", "").unwrap()).unwrap();
        assert_eq!(info.get("available").and_then(|v| v.boolean()), Some(true));
        let root = info.get("systemRoot").and_then(|v| v.str()).unwrap().to_owned();
        let arg = format!(
            "{{\"file\":{},\"args\":[\"/c\",\"echo pty-ok %LF_PTY_TEST%\"],\"cwd\":\"\",\"cols\":100,\"rows\":20,\"env\":{{\"LF_PTY_TEST\":\"from-env\"}}}}",
            json::quote(&format!(r"{root}\System32\cmd.exe"))
        );
        let spawned = json::parse(&operate("pty.spawn", &arg).unwrap()).unwrap();
        let id = spawned.get("id").and_then(|v| v.int()).expect("an id");
        let (mut text, mut exit) = (Vec::new(), None);
        let started = std::time::Instant::now();
        while exit.is_none() && started.elapsed().as_secs() < 10 {
            if let Some(events) = take_events() {
                for e in json::parse(&events).unwrap().array() {
                    let e = e.array();
                    if e[0].int() != Some(id) {
                        continue;
                    }
                    text.extend(base64_decode(e[1].str().unwrap()).unwrap());
                    if let Some(code) = e[2].int() {
                        exit = Some(code);
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let text = String::from_utf8_lossy(&text);
        assert!(text.contains("pty-ok from-env"), "{text:?}");
        assert_eq!(exit, Some(0));
        // Told once: the session is gone.
        assert!(with_sessions(|s| !s.contains_key(&(id as u32))));
    }
}

#[cfg(all(test, unix))]
mod unix_tests {
    use super::*;

    /// zsh and bash are listed as login shells the way VS Code asks for them on macOS (`--login`): a terminal it revives
    /// asks for `/bin/zsh --login`, and a page that starts only the shells listed, with their own arguments, without
    /// asking the user took it for an unknown program ("Start zsh?" at every start). The others keep `-l`.
    #[test]
    fn zsh_and_bash_are_listed_with_the_login_flag_vs_code_asks_for() {
        assert_eq!(os::login_flag("zsh"), "--login");
        assert_eq!(os::login_flag("bash"), "--login");
        assert_eq!(os::login_flag("sh"), "-l");
        assert_eq!(os::login_flag("fish"), "-l");
        let info = json::parse(&operate("pty.available", "").unwrap()).unwrap();
        let shells = info.get("shells").map(|v| v.array()).unwrap_or_default();
        for shell in shells {
            let path = shell.get("path").and_then(|v| v.str()).unwrap().to_owned();
            let args: Vec<String> = shell.get("args").map(|v| v.array()).unwrap_or_default().iter().filter_map(|a| a.str().map(str::to_owned)).collect();
            let name = path.rsplit('/').next().unwrap();
            assert_eq!(args, [os::login_flag(name)], "{path}");
            if name == "zsh" {
                assert_eq!(args, ["--login"]);
            }
        }
    }

    #[test]
    fn a_shell_writes_through_the_pty_takes_input_and_its_end_is_told_once() {
        let info = json::parse(&operate("pty.available", "").unwrap()).unwrap();
        assert_eq!(info.get("available").and_then(|v| v.boolean()), Some(true));
        let arg = "{\"file\":\"/bin/sh\",\"args\":[\"-c\",\"echo pty-ok $LF_PTY_TEST; read line; echo got:$line; stty size\"],\"cwd\":\"/tmp\",\"cols\":100,\"rows\":20,\"env\":{\"LF_PTY_TEST\":\"from-env\"}}";
        let spawned = json::parse(&operate("pty.spawn", arg).unwrap()).unwrap();
        let id = spawned.get("id").and_then(|v| v.int()).expect("an id");
        operate("pty.write", &format!("{id} {}", base64_encode(b"hello\n")));
        let (mut text, mut exit) = (Vec::new(), None);
        let started = std::time::Instant::now();
        while exit.is_none() && started.elapsed().as_secs() < 10 {
            if let Some(events) = take_events() {
                for e in json::parse(&events).unwrap().array() {
                    let e = e.array();
                    if e[0].int() != Some(id) {
                        continue;
                    }
                    text.extend(base64_decode(e[1].str().unwrap()).unwrap());
                    if let Some(code) = e[2].int() {
                        exit = Some(code);
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let text = String::from_utf8_lossy(&text);
        assert!(text.contains("pty-ok from-env"), "{text:?}");
        assert!(text.contains("got:hello"), "{text:?}");
        assert!(text.contains("20 100"), "{text:?}");
        assert_eq!(exit, Some(0));
        assert!(with_sessions(|s| !s.contains_key(&(id as u32))));
    }
}
