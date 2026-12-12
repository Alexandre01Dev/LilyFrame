//! Slice 2: the process (include/capi/cef_app_capi.h, cef_task_capi.h, internal/cef_logging_internal.h).
//!
//! - `cef_execute_process`: a CEF app starts itself again for each of Chromium's sub-processes (`--type=renderer`,
//!   `gpu-process`...). Here FrogLight is the page's process, so a sub-process runs nothing and exits at once (0);
//!   the browser process gets -1 and goes on.
//! - `cef_initialize` keeps the app's `cef_app_t`, gives it the command line (`on_before_command_line_processing`),
//!   takes its browser process handler and calls `on_context_initialized` on the UI thread once the loop runs.
//! - The threads CEF names (`cef_thread_id_t`): the UI thread is the one that runs `cef_run_message_loop` (or its own
//!   thread with `multi_threaded_message_loop`); the file, launcher and IO threads are worker threads made on the first
//!   task. `cef_post_task` and `cef_post_delayed_task` queue an app's `cef_task_t`, run it on its thread and release it.
//! - The UI loop also dispatches the thread's window messages, so the windows the app makes on it stay alive.
//! - `cef_shutdown` stops the threads, releases the tasks never run, the handler and the app.

use crate::command_line::{self, Args, CefCommandLine};
use crate::refcount::{add_ref, has_member, release, CefBase};
use crate::strings::CefStringUtf16;
use std::cell::Cell;
use std::ffi::{c_char, c_void, CStr};
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Condvar, LazyLock, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

// ---- the app's structures ----

#[repr(C)]
pub struct CefTask {
    pub base: CefBase,
    pub execute: Option<unsafe extern "system" fn(*mut CefTask)>,
}

#[repr(C)]
pub struct CefApp {
    pub base: CefBase,
    pub on_before_command_line_processing: Option<unsafe extern "system" fn(*mut CefApp, *const CefStringUtf16, *mut CefCommandLine)>,
    pub on_register_custom_schemes: Option<unsafe extern "system" fn(*mut CefApp, *mut c_void)>,
    pub get_resource_bundle_handler: Option<unsafe extern "system" fn(*mut CefApp) -> *mut c_void>,
    pub get_browser_process_handler: Option<unsafe extern "system" fn(*mut CefApp) -> *mut CefBrowserProcessHandler>,
    pub get_render_process_handler: Option<unsafe extern "system" fn(*mut CefApp) -> *mut c_void>,
}

#[repr(C)]
pub struct CefBrowserProcessHandler {
    pub base: CefBase,
    pub on_register_custom_preferences: Option<unsafe extern "system" fn(*mut CefBrowserProcessHandler, i32, *mut c_void)>,
    pub on_context_initialized: Option<unsafe extern "system" fn(*mut CefBrowserProcessHandler)>,
    pub on_before_child_process_launch: Option<unsafe extern "system" fn(*mut CefBrowserProcessHandler, *mut CefCommandLine)>,
    pub on_already_running_app_relaunch: Option<unsafe extern "system" fn(*mut CefBrowserProcessHandler, *mut CefCommandLine, *const CefStringUtf16) -> i32>,
    pub on_schedule_message_pump_work: Option<unsafe extern "system" fn(*mut CefBrowserProcessHandler, i64)>,
    pub get_default_client: Option<unsafe extern "system" fn(*mut CefBrowserProcessHandler) -> *mut c_void>,
    pub get_default_request_context_handler: Option<unsafe extern "system" fn(*mut CefBrowserProcessHandler) -> *mut c_void>,
}

/// What this library reads of `cef_settings_t` (include/internal/cef_types.h). Its layout depends on whether the
/// app's headers had `chrome_runtime` (CEF 127 with the Alloy bootstrap, as OBS): the struct's `size` tells, 448 bytes
/// with it, 440 without, on 64-bit Windows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settings {
    pub multi_threaded_message_loop: bool,
    pub external_message_pump: bool,
    /// The whole user agent the app gives, or empty (Chromium's then, with `user_agent_product`).
    pub user_agent: String,
    /// The product the app puts in Chromium's user agent in place of `Chrome/<version>` (OBS: `Chrome/127.0.0.0 OBS/31.1.2`).
    pub user_agent_product: String,
    /// The app's locale (`fr-FR`), or empty.
    pub locale: String,
    pub log_file: String,
    /// The folder the app gives its profile (OBS: its plugin config folder), or empty.
    pub cache_path: String,
    /// The folder every profile's folder is in, or empty.
    pub root_cache_path: String,
}

impl Settings {
    /// Where the app's profile keeps what outlives a run (its cookies): its cache folder, else the root one. None for
    /// an app that gave neither: as CEF, its profile then lives in memory only.
    pub fn profile_folder(&self) -> Option<std::path::PathBuf> {
        [&self.cache_path, &self.root_cache_path].into_iter().find(|p| !p.is_empty()).map(std::path::PathBuf::from)
    }
}

pub const SETTINGS_SIZE_WITH_CHROME_RUNTIME: usize = 448;
pub const SETTINGS_SIZE_WITHOUT: usize = 440;

impl Settings {
    pub unsafe fn read(at: *const u8) -> Settings {
        unsafe {
            let Some(size) = (at as *const usize).as_ref().copied() else { return Settings::default() };
            // size, no_sandbox, three strings (24 bytes each): 88 bytes; then chrome_runtime or not.
            let shift = if size >= SETTINGS_SIZE_WITH_CHROME_RUNTIME { 4 } else { 0 };
            let int = |offset: usize| if offset + 4 <= size { (at.add(offset) as *const i32).read_unaligned() } else { 0 };
            // log_file: after the loop flags (16 bytes, padded to 24 with chrome_runtime), cache_path, root_cache_path,
            // the two persist flags, user_agent, user_agent_product and locale.
            let log_file_at = if shift == 4 { 240 } else { 232 };
            let string = |offset: usize| {
                if offset + 24 <= size { crate::strings::to_string(at.add(offset) as *const CefStringUtf16) } else { String::new() }
            };
            Settings {
                multi_threaded_message_loop: int(88 + shift) != 0,
                external_message_pump: int(92 + shift) != 0,
                user_agent: string(log_file_at - 72),
                user_agent_product: string(log_file_at - 48),
                locale: string(log_file_at - 24),
                log_file: string(log_file_at),
                cache_path: string(log_file_at - 128),
                root_cache_path: string(log_file_at - 104),
            }
        }
    }
}

// ---- the threads ----

/// cef_thread_id_t: TID_UI, TID_FILE_BACKGROUND, TID_FILE_USER_VISIBLE, TID_FILE_USER_BLOCKING, TID_PROCESS_LAUNCHER,
/// TID_IO, TID_RENDERER (only in a page's process: none here).
pub const TID_UI: i32 = 0;
/// The thread an app's scheme handlers are called on (schemes.rs), as CEF calls them.
pub const TID_IO: i32 = 5;
const THREADS: usize = 6;

enum Job {
    /// An app's task: run, then released.
    App(usize),
    /// This library's own work.
    Own(Box<dyn FnOnce() + Send>),
}

struct Pending {
    due: Instant,
    seq: u64,
    job: Job,
}

struct Queue {
    jobs: Mutex<Vec<Pending>>,
    wake: Condvar,
}

static QUEUES: LazyLock<Vec<Queue>> =
    LazyLock::new(|| (0..THREADS).map(|_| Queue { jobs: Mutex::new(Vec::new()), wake: Condvar::new() }).collect());
static SEQ: AtomicU64 = AtomicU64::new(0);
static QUIT: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);

thread_local! {
    static CURRENT: Cell<Option<i32>> = const { Cell::new(None) };
}

#[derive(Default)]
struct State {
    initialized: bool,
    app: usize,
    handler: usize,
    settings: Settings,
    global: Option<Args>,
    workers: Vec<Option<JoinHandle<()>>>,
    ui: Option<JoinHandle<()>>,
}

static STATE: LazyLock<Mutex<State>> = LazyLock::new(|| Mutex::new(State::default()));

/// The user agent a page of this process is given and its requests carry: the app's own, or Chromium's on Windows
/// with the app's product (`Chrome/127.0.0.0`, CEF 127's, when it gives none). A page of the web that reads another
/// (WinHTTP's own) takes the browser for an old one: YouTube's live chat answers "update your browser".
/// CEF runs: initialized, not shut down (its threads take this library's work).
pub fn running() -> bool {
    STATE.lock().unwrap_or_else(|e| e.into_inner()).initialized && !STOP.load(Ordering::Acquire)
}

/// The app is OBS (its user agent product says so): its pages get obs-browser's `window.obsstudio` (page_messages.rs).
pub fn app_is_obs() -> bool {
    let product = STATE.lock().unwrap_or_else(|e| e.into_inner()).settings.user_agent_product.clone();
    crate::page_messages::app_is_obs(&product)
}

pub fn user_agent() -> String {
    let settings = STATE.lock().unwrap_or_else(|e| e.into_inner()).settings.clone();
    user_agent_of(&settings)
}

pub fn user_agent_of(settings: &Settings) -> String {
    if !settings.user_agent.trim().is_empty() {
        return settings.user_agent.clone();
    }
    let product = match settings.user_agent_product.trim() {
        "" => "Chrome/127.0.0.0",
        given => given,
    };
    format!("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) {product} Safari/537.36")
}

/// The Accept-Language of the requests, as Chromium makes it from the app's locale (`fr-FR` gives
/// `fr-FR,fr;q=0.9,en-US;q=0.8,en;q=0.7`); `en-US,en;q=0.9` without one.
pub fn accept_language() -> String {
    let locale = STATE.lock().unwrap_or_else(|e| e.into_inner()).settings.locale.clone();
    accept_language_of(&locale)
}

pub fn accept_language_of(locale: &str) -> String {
    let locale = locale.trim().replace('_', "-");
    let language = locale.split('-').next().unwrap_or("").to_ascii_lowercase();
    if locale.is_empty() || language == "en" {
        return if locale.contains('-') && locale != "en-US" { format!("{locale},en;q=0.9") } else { "en-US,en;q=0.9".into() };
    }
    if locale.contains('-') {
        format!("{locale},{language};q=0.9,en-US;q=0.8,en;q=0.7")
    } else {
        format!("{language},en-US;q=0.9,en;q=0.8")
    }
}

/// The process's command line as CEF holds it after cef_initialize (what the app's callback made of it).
pub fn global_args() -> Option<Args> {
    STATE.lock().unwrap().global.clone()
}

fn post(tid: i32, job: Job, delay: Duration) -> bool {
    let Ok(at) = usize::try_from(tid) else { return false };
    if at >= THREADS {
        return false;
    }
    {
        let mut state = STATE.lock().unwrap();
        if !state.initialized || STOP.load(Ordering::Acquire) {
            return false;
        }
        if at != TID_UI as usize {
            if state.workers.len() < THREADS {
                state.workers.resize_with(THREADS, || None);
            }
            if state.workers[at].is_none() {
                let spawned = std::thread::Builder::new().name(format!("unbound-cef-{}", thread_name(tid))).spawn(move || worker(tid));
                match spawned {
                    Ok(handle) => state.workers[at] = Some(handle),
                    Err(_) => return false,
                }
            }
        }
    }
    let queue = &QUEUES[at];
    queue.jobs.lock().unwrap().push(Pending { due: Instant::now() + delay, seq: SEQ.fetch_add(1, Ordering::Relaxed), job });
    queue.wake.notify_all();
    true
}

/// Runs `f` on CEF's thread `tid` (this library's own work, as the app's tasks).
pub fn post_own(tid: i32, f: impl FnOnce() + Send + 'static) -> bool {
    post(tid, Job::Own(Box::new(f)), Duration::ZERO)
}

fn thread_name(tid: i32) -> &'static str {
    ["ui", "file-background", "file-user-visible", "file-user-blocking", "process-launcher", "io"].get(tid as usize).copied().unwrap_or("?")
}

/// Runs the jobs of `tid` that are due; tells how long until the next one.
fn run_due(tid: i32) -> Option<Duration> {
    let queue = &QUEUES[tid as usize];
    loop {
        let next = {
            let mut jobs = queue.jobs.lock().unwrap();
            let now = Instant::now();
            match jobs.iter().enumerate().filter(|(_, p)| p.due <= now).min_by_key(|(_, p)| (p.due, p.seq)).map(|(i, _)| i) {
                Some(i) => Some(jobs.swap_remove(i)),
                None => return jobs.iter().map(|p| p.due.saturating_duration_since(now)).min(),
            }
        };
        if let Some(pending) = next {
            run(pending.job);
        }
    }
}

fn run(job: Job) {
    match job {
        Job::App(task) => unsafe {
            let task = task as *mut CefTask;
            if let Some(execute) = task.as_ref().and_then(|t| t.execute) {
                execute(task);
            }
            release(task);
        },
        Job::Own(f) => f(),
    }
}

fn wait(tid: i32, longest: Duration) {
    let queue = &QUEUES[tid as usize];
    let jobs = queue.jobs.lock().unwrap();
    let now = Instant::now();
    if jobs.iter().any(|p| p.due <= now) {
        return;
    }
    let until = jobs.iter().map(|p| p.due.saturating_duration_since(now)).min().unwrap_or(longest).min(longest);
    let _ = queue.wake.wait_timeout(jobs, until);
}

fn worker(tid: i32) {
    CURRENT.with(|c| c.set(Some(tid)));
    while !STOP.load(Ordering::Acquire) {
        run_due(tid);
        wait(tid, Duration::from_millis(250));
    }
}

/// Window messages: dispatched on the UI thread between tasks, at most every few milliseconds.
const PUMP: Duration = Duration::from_millis(4);

/// Dispatches the thread's waiting window messages; true when WM_QUIT came.
fn pump_messages() -> bool {
    #[cfg(windows)]
    unsafe {
        #[repr(C)]
        struct Msg {
            hwnd: *mut c_void,
            message: u32,
            wparam: usize,
            lparam: isize,
            time: u32,
            pt: [i32; 2],
            private: u32,
        }
        #[link(name = "user32")]
        extern "system" {
            fn PeekMessageW(msg: *mut Msg, hwnd: *mut c_void, min: u32, max: u32, remove: u32) -> i32;
            fn TranslateMessage(msg: *const Msg) -> i32;
            fn DispatchMessageW(msg: *const Msg) -> isize;
        }
        const PM_REMOVE: u32 = 1;
        const WM_QUIT: u32 = 0x0012;
        let mut msg: Msg = std::mem::zeroed();
        while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
            if msg.message == WM_QUIT {
                return true;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    false
}

fn ui_loop() {
    CURRENT.with(|c| c.set(Some(TID_UI)));
    while !QUIT.load(Ordering::Acquire) {
        run_due(TID_UI);
        if pump_messages() {
            break;
        }
        if QUIT.load(Ordering::Acquire) {
            break;
        }
        wait(TID_UI, PUMP);
    }
    QUIT.store(false, Ordering::Release);
}

// ---- the log ----

static LOG: LazyLock<Mutex<Option<std::fs::File>>> = LazyLock::new(|| Mutex::new(None));

fn open_log(path: &str) {
    let path = std::env::var("UNBOUND_CEF_LOG").ok().filter(|p| !p.is_empty()).unwrap_or_else(|| path.to_owned());
    if path.is_empty() {
        return;
    }
    if let Ok(file) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        *LOG.lock().unwrap() = Some(file);
    }
}

/// A line in the log, when there is one (the app's `log_file`, or UNBOUND_CEF_LOG).
pub fn trace(line: &str) {
    if let Some(file) = LOG.lock().unwrap().as_mut() {
        let _ = writeln!(file, "[unbound-cef] {line}");
    }
}

/// cef_log: the app's own lines go to the same log, and errors also to stderr.
#[no_mangle]
pub unsafe extern "C" fn cef_log(file: *const c_char, line: i32, severity: i32, message: *const c_char) {
    let text = |p: *const c_char| if p.is_null() { String::new() } else { unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned() };
    let level = match severity {
        1 => "VERBOSE",
        2 => "INFO",
        3 => "WARNING",
        4 => "ERROR",
        5 => "FATAL",
        _ => "LOG",
    };
    let entry = format!("{}:{} {level} {}", text(file), line, text(message));
    if severity >= 4 {
        eprintln!("[unbound-cef] {entry}");
    }
    trace(&entry);
}

// ---- the functions ----

/// What cef_execute_process answers for a process run with `args`: 0 (exit at once) for a sub-process, -1 for the
/// browser process.
pub fn execute_answer(args: &Args) -> i32 {
    if args.value("type").is_some_and(|t| !t.is_empty()) {
        0
    } else {
        -1
    }
}

#[no_mangle]
pub unsafe extern "C" fn cef_execute_process(_args: *const c_void, application: *mut CefApp, _sandbox: *mut c_void) -> i32 {
    let answer = execute_answer(&command_line::of_process());
    unsafe { release(application) };
    answer
}

#[no_mangle]
pub unsafe extern "C" fn cef_initialize(_args: *const c_void, settings: *const c_void, application: *mut CefApp, _sandbox: *mut c_void) -> i32 {
    unsafe {
        let settings = Settings::read(settings as *const u8);
        {
            let mut state = STATE.lock().unwrap();
            if state.initialized {
                drop(state);
                release(application);
                return 0;
            }
            state.initialized = true;
            state.settings = settings.clone();
            state.app = application as usize;
        }
        QUIT.store(false, Ordering::Release);
        STOP.store(false, Ordering::Release);
        open_log(&settings.log_file);
        trace(&format!("cef_initialize: multi_threaded_message_loop={}, external_message_pump={}", settings.multi_threaded_message_loop, settings.external_message_pump));
        // The cookies the app's earlier runs kept, in its profile's folder.
        #[cfg(windows)]
        if let Some(folder) = settings.profile_folder() {
            crate::web::keep_cookies_in(&folder);
        }

        // The command line, as the app wants it.
        let mut args = command_line::of_process();
        if let Some(app) = application.as_ref() {
            if let Some(f) = app.on_before_command_line_processing {
                let line = command_line::create(args.clone(), false);
                let empty = CefStringUtf16 { str: std::ptr::null_mut(), length: 0, dtor: None };
                add_ref(line);
                f(application, &empty, line);
                args = command_line::args_of(line);
                release(line);
            }
        }
        trace(&format!("command line: {}", args.line()));
        STATE.lock().unwrap().global = Some(args);

        // The browser process handler, told once the UI thread runs.
        let handler = match application.as_ref().and_then(|a| a.get_browser_process_handler) {
            Some(get) if has_member(application, std::mem::offset_of!(CefApp, get_browser_process_handler), 8) => get(application),
            _ => std::ptr::null_mut(),
        };
        STATE.lock().unwrap().handler = handler as usize;
        if !handler.is_null() {
            let at = handler as usize;
            post(
                TID_UI,
                Job::Own(Box::new(move || {
                    let handler = at as *mut CefBrowserProcessHandler;
                    if let Some(f) = handler.as_ref().and_then(|h| h.on_context_initialized) {
                        trace("on_context_initialized");
                        f(handler);
                    }
                })),
                Duration::ZERO,
            );
        }

        if settings.multi_threaded_message_loop {
            let ui = std::thread::Builder::new().name("unbound-cef-ui".into()).spawn(ui_loop);
            STATE.lock().unwrap().ui = ui.ok();
        } else {
            // Without its own UI thread, CEF's UI thread is the one that initialized it.
            CURRENT.with(|c| c.set(Some(TID_UI)));
        }
        1
    }
}

#[no_mangle]
pub extern "C" fn cef_run_message_loop() {
    let (initialized, multi) = {
        let state = STATE.lock().unwrap();
        (state.initialized, state.settings.multi_threaded_message_loop)
    };
    if !initialized || multi {
        return;
    }
    trace("cef_run_message_loop");
    ui_loop();
    trace("cef_run_message_loop: quit");
}

#[no_mangle]
pub extern "C" fn cef_do_message_loop_work() {
    if !STATE.lock().unwrap().initialized {
        return;
    }
    let before = CURRENT.with(|c| c.replace(Some(TID_UI)));
    run_due(TID_UI);
    pump_messages();
    CURRENT.with(|c| c.set(before));
}

#[no_mangle]
pub extern "C" fn cef_quit_message_loop() {
    QUIT.store(true, Ordering::Release);
    QUEUES[TID_UI as usize].wake.notify_all();
}

#[no_mangle]
pub extern "C" fn cef_shutdown() {
    let (app, handler, ui, workers) = {
        let state = STATE.lock().unwrap();
        if !state.initialized {
            return;
        }
        drop(state);
        // The browsers still open are closed first, as CEF does: their handlers hear it.
        crate::browser::close_all();
        crate::cookies::with(|jar| jar.save());
        let mut state = STATE.lock().unwrap();
        STOP.store(true, Ordering::Release);
        (state.app, state.handler, state.ui.take(), std::mem::take(&mut state.workers))
    };
    trace("cef_shutdown");
    if let Some(ui) = ui {
        cef_quit_message_loop();
        let _ = ui.join();
    }
    for queue in QUEUES.iter() {
        queue.wake.notify_all();
    }
    for worker in workers.into_iter().flatten() {
        let _ = worker.join();
    }
    // Tasks never run are released, not run.
    for queue in QUEUES.iter() {
        for pending in std::mem::take(&mut *queue.jobs.lock().unwrap()) {
            if let Job::App(task) = pending.job {
                unsafe { release(task as *mut CefTask) };
            }
        }
    }
    unsafe {
        release(handler as *mut CefBrowserProcessHandler);
        release(app as *mut CefApp);
    }
    *STATE.lock().unwrap() = State::default();
    QUIT.store(false, Ordering::Release);
    STOP.store(false, Ordering::Release);
    *LOG.lock().unwrap() = None;
    CURRENT.with(|c| {
        if c.get() == Some(TID_UI) {
            c.set(None)
        }
    });
}

#[no_mangle]
pub extern "C" fn cef_get_exit_code() -> i32 {
    0
}

#[no_mangle]
pub extern "C" fn cef_currently_on(tid: i32) -> i32 {
    CURRENT.with(|c| c.get() == Some(tid)) as i32
}

#[no_mangle]
pub unsafe extern "C" fn cef_post_task(tid: i32, task: *mut CefTask) -> i32 {
    unsafe { cef_post_delayed_task(tid, task, 0) }
}

#[no_mangle]
pub unsafe extern "C" fn cef_post_delayed_task(tid: i32, task: *mut CefTask, delay_ms: i64) -> i32 {
    if task.is_null() {
        return 0;
    }
    let delay = Duration::from_millis(delay_ms.max(0) as u64);
    if post(tid, Job::App(task as usize), delay) {
        1
    } else {
        unsafe { release(task) };
        0
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::atomic::AtomicI32;
    use std::sync::mpsc;

    /// One test at a time: the runtime is the process's (and `cef_shutdown` closes every browser: browser.rs's tests
    /// take it too).
    pub(crate) static SERIAL: Mutex<()> = Mutex::new(());

    // An app's reference counted structure, counting its references in a static.
    macro_rules! counted {
        ($count:ident) => {{
            unsafe extern "system" fn add(_: *mut CefBase) {
                $count.fetch_add(1, Ordering::SeqCst);
            }
            unsafe extern "system" fn rel(_: *mut CefBase) -> i32 {
                ($count.fetch_sub(1, Ordering::SeqCst) == 1) as i32
            }
            unsafe extern "system" fn one(_: *mut CefBase) -> i32 {
                ($count.load(Ordering::SeqCst) == 1) as i32
            }
            $count.store(1, Ordering::SeqCst);
            (add as unsafe extern "system" fn(*mut CefBase), rel as unsafe extern "system" fn(*mut CefBase) -> i32, one as unsafe extern "system" fn(*mut CefBase) -> i32)
        }};
    }

    static APP_REFS: AtomicI32 = AtomicI32::new(0);
    static HANDLER_REFS: AtomicI32 = AtomicI32::new(0);
    static TASK_REFS: AtomicI32 = AtomicI32::new(0);
    static CONTEXT_ON_UI: AtomicI32 = AtomicI32::new(-1);
    static RAN: Mutex<Vec<String>> = Mutex::new(Vec::new());

    unsafe extern "system" fn on_cmdline(_: *mut CefApp, _: *const CefStringUtf16, line: *mut CefCommandLine) {
        unsafe {
            let mut name = CefStringUtf16 { str: std::ptr::null_mut(), length: 0, dtor: None };
            crate::strings::put16(&mut name, &"from-app".encode_utf16().collect::<Vec<u16>>());
            ((*line).append_switch)(line, &name);
            crate::strings::cef_string_utf16_clear(&mut name);
            release(line);
        }
    }
    unsafe extern "system" fn on_context(_: *mut CefBrowserProcessHandler) {
        CONTEXT_ON_UI.store(cef_currently_on(TID_UI), Ordering::SeqCst);
        RAN.lock().unwrap().push("context".into());
    }

    static mut HANDLER: Option<CefBrowserProcessHandler> = None;
    unsafe extern "system" fn get_handler(_: *mut CefApp) -> *mut CefBrowserProcessHandler {
        unsafe {
            let h = (*std::ptr::addr_of_mut!(HANDLER)).as_mut().unwrap();
            add_ref(h as *mut CefBrowserProcessHandler);
            h
        }
    }

    fn app() -> Box<CefApp> {
        let (add, rel, one) = counted!(APP_REFS);
        let (hadd, hrel, hone) = counted!(HANDLER_REFS);
        HANDLER_REFS.store(0, Ordering::SeqCst);
        unsafe {
            *std::ptr::addr_of_mut!(HANDLER) = Some(CefBrowserProcessHandler {
                base: CefBase { size: std::mem::size_of::<CefBrowserProcessHandler>(), add_ref: Some(hadd), release: Some(hrel), has_one_ref: Some(hone), has_at_least_one_ref: Some(hone) },
                on_register_custom_preferences: None,
                on_context_initialized: Some(on_context),
                on_before_child_process_launch: None,
                on_already_running_app_relaunch: None,
                on_schedule_message_pump_work: None,
                get_default_client: None,
                get_default_request_context_handler: None,
            });
        }
        Box::new(CefApp {
            base: CefBase { size: std::mem::size_of::<CefApp>(), add_ref: Some(add), release: Some(rel), has_one_ref: Some(one), has_at_least_one_ref: Some(one) },
            on_before_command_line_processing: Some(on_cmdline),
            on_register_custom_schemes: None,
            get_resource_bundle_handler: None,
            get_browser_process_handler: Some(get_handler),
            get_render_process_handler: None,
        })
    }

    /// A task that logs its name and which thread ran it; `quit` ends the UI loop after it.
    #[repr(C)]
    struct Named {
        c: CefTask,
        name: String,
        tid: i32,
        quit: bool,
    }
    unsafe extern "system" fn named_execute(t: *mut CefTask) {
        unsafe {
            let me = &*(t as *mut Named);
            let on = cef_currently_on(me.tid) == 1;
            RAN.lock().unwrap().push(format!("{}{}", me.name, if on { "" } else { " (wrong thread)" }));
            if me.quit {
                cef_quit_message_loop();
            }
        }
    }
    unsafe extern "system" fn named_add(_: *mut CefBase) {
        TASK_REFS.fetch_add(1, Ordering::SeqCst);
    }
    unsafe extern "system" fn named_release(b: *mut CefBase) -> i32 {
        TASK_REFS.fetch_sub(1, Ordering::SeqCst);
        unsafe { drop(Box::from_raw(b as *mut Named)) };
        1
    }
    unsafe extern "system" fn named_one(_: *mut CefBase) -> i32 {
        1
    }
    fn task(name: &str, tid: i32, quit: bool) -> *mut CefTask {
        TASK_REFS.fetch_add(1, Ordering::SeqCst);
        Box::into_raw(Box::new(Named {
            c: CefTask {
                base: CefBase { size: std::mem::size_of::<CefTask>(), add_ref: Some(named_add), release: Some(named_release), has_one_ref: Some(named_one), has_at_least_one_ref: Some(named_one) },
                execute: Some(named_execute),
            },
            name: name.into(),
            tid,
            quit,
        })) as *mut CefTask
    }

    fn settings(size: usize, multi: bool) -> Vec<u8> {
        let mut raw = vec![0u8; size];
        raw[..8].copy_from_slice(&size.to_le_bytes());
        let at = if size >= SETTINGS_SIZE_WITH_CHROME_RUNTIME { 92 } else { 88 };
        raw[at..at + 4].copy_from_slice(&(multi as i32).to_le_bytes());
        raw
    }

    #[test]
    fn sub_processes_exit_at_once() {
        assert_eq!(execute_answer(&Args::from_string("obs-browser-page.exe --type=renderer --lang=fr")), 0);
        assert_eq!(execute_answer(&Args::from_string("obs-browser-page.exe --type=gpu-process")), 0);
        assert_eq!(execute_answer(&Args::from_string("obs64.exe --portable")), -1);
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let app = Box::into_raw(app());
        // The test runner is no sub-process: -1, and the app's reference is released.
        assert_eq!(unsafe { cef_execute_process(std::ptr::null(), app, std::ptr::null_mut()) }, -1);
        assert_eq!(APP_REFS.load(Ordering::SeqCst), 0);
        unsafe { drop(Box::from_raw(app)) };
    }

    #[test]
    fn the_user_agent_is_chromium_s_with_the_app_s_product() {
        let mut s = Settings::default();
        assert_eq!(
            user_agent_of(&s),
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/127.0.0.0 Safari/537.36"
        );
        s.user_agent_product = "Chrome/127.0.6533.120 OBS/31.1.2".into();
        assert!(user_agent_of(&s).ends_with("(KHTML, like Gecko) Chrome/127.0.6533.120 OBS/31.1.2 Safari/537.36"));
        s.user_agent = "Mine/1.0".into();
        assert_eq!(user_agent_of(&s), "Mine/1.0");
        assert_eq!(accept_language_of("fr-FR"), "fr-FR,fr;q=0.9,en-US;q=0.8,en;q=0.7");
        assert_eq!(accept_language_of("fr"), "fr,en-US;q=0.9,en;q=0.8");
        assert_eq!(accept_language_of(""), "en-US,en;q=0.9");
        assert_eq!(accept_language_of("en-US"), "en-US,en;q=0.9");
        assert_eq!(accept_language_of("en-GB"), "en-GB,en;q=0.9");
    }

    #[test]
    fn settings_strings_are_read_at_their_place() {
        for size in [SETTINGS_SIZE_WITH_CHROME_RUNTIME, SETTINGS_SIZE_WITHOUT] {
            let mut raw = settings(size, false);
            let log_file_at = if size >= SETTINGS_SIZE_WITH_CHROME_RUNTIME { 240 } else { 232 };
            let texts: Vec<Vec<u16>> = ["agent", "product", "fr-FR", "log.txt"].iter().map(|t| t.encode_utf16().collect()).collect();
            let folders: Vec<Vec<u16>> = ["C:/obs/cache", "C:/obs"].iter().map(|t| t.encode_utf16().collect()).collect();
            let mut put = |at: usize, text: &Vec<u16>| {
                raw[at..at + 8].copy_from_slice(&(text.as_ptr() as usize).to_le_bytes());
                raw[at + 8..at + 16].copy_from_slice(&text.len().to_le_bytes());
            };
            for (i, text) in texts.iter().enumerate() {
                put(log_file_at - 72 + 24 * i, text);
            }
            // cache_path and root_cache_path, then the two persist flags (8 bytes) before user_agent.
            put(log_file_at - 128, &folders[0]);
            put(log_file_at - 104, &folders[1]);
            let read = unsafe { Settings::read(raw.as_ptr()) };
            assert_eq!((read.user_agent.as_str(), read.user_agent_product.as_str()), ("agent", "product"));
            assert_eq!((read.locale.as_str(), read.log_file.as_str()), ("fr-FR", "log.txt"));
            assert_eq!((read.cache_path.as_str(), read.root_cache_path.as_str()), ("C:/obs/cache", "C:/obs"));
        }
    }

    #[test]
    fn the_profile_is_kept_in_the_cache_folder_else_the_root_one_else_nowhere() {
        let mut s = Settings::default();
        assert_eq!(s.profile_folder(), None, "no folder: the profile lives in memory");
        s.root_cache_path = "C:/obs".into();
        assert_eq!(s.profile_folder(), Some("C:/obs".into()));
        s.cache_path = "C:/obs/cache".into();
        assert_eq!(s.profile_folder(), Some("C:/obs/cache".into()));
    }

    #[test]
    fn settings_layout_follows_its_size() {
        let s = settings(SETTINGS_SIZE_WITH_CHROME_RUNTIME, true);
        assert!(unsafe { Settings::read(s.as_ptr()) }.multi_threaded_message_loop);
        let s = settings(SETTINGS_SIZE_WITHOUT, true);
        assert!(unsafe { Settings::read(s.as_ptr()) }.multi_threaded_message_loop);
        let s = settings(SETTINGS_SIZE_WITHOUT, false);
        assert_eq!(unsafe { Settings::read(s.as_ptr()) }, Settings::default());
    }

    #[test]
    fn the_app_s_loop_on_its_own_thread() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        RAN.lock().unwrap().clear();
        CONTEXT_ON_UI.store(-1, Ordering::SeqCst);
        let app = Box::into_raw(app());
        let s = settings(SETTINGS_SIZE_WITH_CHROME_RUNTIME, false);
        unsafe {
            assert_eq!(cef_post_task(TID_UI, task("too early", TID_UI, false)), 0);
            assert_eq!(cef_initialize(std::ptr::null(), s.as_ptr() as _, app, std::ptr::null_mut()), 1);
            assert_eq!(cef_initialize(std::ptr::null(), s.as_ptr() as _, app, std::ptr::null_mut()), 0, "a second initialize is refused");
            APP_REFS.fetch_add(1, Ordering::SeqCst); // (the refused call released the reference its caller added)
            assert!(global_args().unwrap().value("from-app").is_some(), "the app's switch is in the global command line");

            // Tasks in delay order, from other threads too; the IO thread's task runs on the IO thread.
            assert_eq!(cef_post_delayed_task(TID_UI, task("ui later", TID_UI, false), 40), 1);
            assert_eq!(cef_post_task(TID_UI, task("ui now", TID_UI, false)), 1);
            let (tx, rx) = mpsc::channel();
            let io = task("io", 5, false);
            let io_at = io as usize;
            let quit = task("quit", TID_UI, true) as usize;
            let (quit_tx, quit_rx) = mpsc::channel();
            std::thread::spawn(move || {
                tx.send(cef_post_task(5, io_at as *mut CefTask)).unwrap();
                // (The loop quits once the IO thread has run its task, however busy the machine, and not before
                // "ui later" is due.)
                let deadline = std::time::Instant::now() + Duration::from_secs(10);
                while !RAN.lock().unwrap().iter().any(|r| r == "io") && std::time::Instant::now() < deadline {
                    std::thread::sleep(Duration::from_millis(5));
                }
                quit_tx.send(cef_post_delayed_task(TID_UI, quit as *mut CefTask, 120)).unwrap();
            });
            assert_eq!(rx.recv().unwrap(), 1);
            assert_eq!(cef_post_task(6, task("renderer", 6, false)), 0, "no renderer thread in this process");
            assert_eq!(cef_post_delayed_task(TID_UI, task("never", TID_UI, false), 60_000), 1);
            cef_run_message_loop();
            assert_eq!(quit_rx.recv().unwrap(), 1);
            assert_eq!(cef_currently_on(TID_UI), 1, "the thread that initialized CEF is its UI thread");
            cef_shutdown();
            assert_eq!(cef_currently_on(TID_UI), 0, "and no more after shutdown");
        }
        let ran = RAN.lock().unwrap().clone();
        let ui: Vec<&String> = ran.iter().filter(|r| !r.starts_with("io")).collect();
        assert_eq!(ui, ["context", "ui now", "ui later", "quit"], "{ran:?}");
        assert!(ran.contains(&"io".to_string()), "{ran:?}");
        assert_eq!(CONTEXT_ON_UI.load(Ordering::SeqCst), 1);
        assert_eq!(TASK_REFS.load(Ordering::SeqCst), 0, "every task released, run or not");
        assert_eq!(APP_REFS.load(Ordering::SeqCst), 0, "the app released at shutdown");
        assert_eq!(HANDLER_REFS.load(Ordering::SeqCst), 0, "the handler released at shutdown");
        unsafe { drop(Box::from_raw(app)) };
    }

    #[test]
    fn a_multi_threaded_loop_runs_without_the_app() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        RAN.lock().unwrap().clear();
        let app = Box::into_raw(app());
        let s = settings(SETTINGS_SIZE_WITHOUT, true);
        unsafe {
            assert_eq!(cef_initialize(std::ptr::null(), s.as_ptr() as _, app, std::ptr::null_mut()), 1);
            assert_eq!(cef_post_task(TID_UI, task("on the ui thread", TID_UI, false)), 1);
            let deadline = Instant::now() + Duration::from_secs(5);
            while RAN.lock().unwrap().len() < 2 && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(5));
            }
            assert_eq!(cef_currently_on(TID_UI), 0);
            cef_shutdown();
        }
        assert_eq!(*RAN.lock().unwrap(), ["context", "on the ui thread"]);
        assert_eq!(APP_REFS.load(Ordering::SeqCst), 0);
        unsafe { drop(Box::from_raw(app)) };
    }

    #[test]
    fn do_message_loop_work_runs_what_is_due() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        RAN.lock().unwrap().clear();
        let app = Box::into_raw(app());
        let s = settings(SETTINGS_SIZE_WITH_CHROME_RUNTIME, false);
        unsafe {
            cef_initialize(std::ptr::null(), s.as_ptr() as _, app, std::ptr::null_mut());
            cef_post_task(TID_UI, task("pumped", TID_UI, false));
            cef_do_message_loop_work();
            cef_shutdown();
        }
        assert_eq!(*RAN.lock().unwrap(), ["context", "pumped"]);
        unsafe { drop(Box::from_raw(app)) };
    }

    #[test]
    fn the_log_gets_the_app_s_lines() {
        let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let path = std::env::temp_dir().join(format!("unbound-cef-log-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&path);
        open_log(path.to_str().unwrap());
        unsafe { cef_log(c"browser_app.cpp".as_ptr(), 42, 3, c"a warning".as_ptr()) };
        *LOG.lock().unwrap() = None;
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("browser_app.cpp:42 WARNING a warning"), "{text}");
        let _ = std::fs::remove_file(&path);
    }
}
