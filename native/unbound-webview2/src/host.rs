//! The FrogLight windows behind the web views: one process per web view, linked to this one (the app's) by the
//! frames unbound-electron speaks, and set inside the app's window as a child of the controller's parent window.

use std::collections::HashMap;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde_json::Value;
use windows::core::BOOL;
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, RECT};
use windows::Win32::System::Threading::AttachThreadInput;
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation, SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindowLongPtrW, GetWindowThreadProcessId, SetParent, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE,
    GWL_STYLE, SWP_ASYNCWINDOWPOS, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOZORDER, WS_CAPTION, WS_CHILD, WS_CLIPSIBLINGS,
    WS_EX_APPWINDOW, WS_EX_DLGMODALFRAME, WS_EX_WINDOWEDGE, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_THICKFRAME,
};

use crate::link::{self, Link};
use crate::ui::{self, Dispatcher};

/// What the link's threads and the UI thread share of a web view.
pub struct Window {
    pub id: u32,
    pub ui: Dispatcher,
    /// The controller's parent window (an HWND as a number).
    pub parent: isize,
    pub bounds: RECT,
    pub visible: bool,
    pub link: Option<Arc<Link>>,
    /// Frames for the window before it connected.
    pub queue: Vec<(u8, Vec<u8>)>,
    pub init: Option<String>,
    /// Whether the INIT went over the link (frames wait for it: it is the first a window reads).
    pub inited: bool,
    pub child: Option<Arc<Mutex<Child>>>,
    /// FrogLight's own window, once found (an HWND as a number).
    pub frog: isize,
    pub closed: bool,
    /// Which FrogLight of the window this is: a navigation to another page starts another (`restart`), and what the
    /// one before leaves behind (its link's end, its window found late) is then not taken for the new one's.
    pub generation: u32,
}

impl Window {
    /// A frame for the window: sent now when it is linked, else when it connects.
    pub fn frame(&mut self, kind: u8, body: &[u8]) {
        match self.link.as_ref().filter(|_| self.inited) {
            Some(link) => {
                link.send(kind, body);
            }
            None => self.queue.push((kind, body.to_vec())),
        }
    }

    pub fn command(&mut self, value: &Value) {
        self.frame(link::COMMAND, value.to_string().as_bytes());
    }

    /// FrogLight's window placed where the controller is (its showing is FrogLight's: `show` waits for a frame).
    pub fn place(&self) {
        if self.frog == 0 {
            return;
        }
        let h = HWND(self.frog as *mut _);
        let r = self.bounds;
        unsafe {
            let _ = SetWindowPos(h, None, r.left, r.top, (r.right - r.left).max(0), (r.bottom - r.top).max(0), SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS);
        }
    }

    /// Shown or hidden as the controller is.
    pub fn show(&mut self, visible: bool) {
        self.visible = visible;
        if self.frog != 0 {
            self.command(&serde_json::json!({ "op": if visible { "showInactive" } else { "hide" } }));
        }
    }

    /// The window's FrogLight ended for another page: the window stays, its next FrogLight is started anew.
    pub fn restart(&mut self) {
        if let Some(link) = self.link.take() {
            link.send(link::COMMAND, br#"{"op":"destroy"}"#);
            link.close();
        }
        if let Some(child) = self.child.take() {
            let _ = child.lock().unwrap_or_else(|e| e.into_inner()).kill();
        }
        self.generation += 1;
        (self.inited, self.init, self.frog) = (false, None, 0);
        self.queue.clear();
    }

    pub fn end(&mut self) {
        self.closed = true;
        if let Some(link) = self.link.take() {
            link.send(link::COMMAND, br#"{"op":"destroy"}"#);
            link.close();
        }
        if let Some(child) = self.child.take() {
            let _ = child.lock().unwrap_or_else(|e| e.into_inner()).kill();
        }
    }
}

pub struct Host {
    pub endpoint: String,
    pub token: String,
    pub spool: PathBuf,
    job: isize,
    windows: Mutex<HashMap<u32, Arc<Mutex<Window>>>>,
    next: AtomicU32,
}

/// The process's host: its link server listening, made the first time.
pub fn host() -> Result<&'static Host, String> {
    static HOST: OnceLock<Result<Host, String>> = OnceLock::new();
    HOST.get_or_init(|| {
        let server = link::Server::bind().map_err(|e| format!("unbound-webview2: no link server: {e}"))?;
        let spool = std::env::temp_dir().join(format!("unbound-webview2-{}", std::process::id()));
        // (The windows end with the app: a job that kills them when its last handle, this process's, closes.)
        let job = unsafe {
            let job = CreateJobObjectW(None, None).map_err(|e| format!("unbound-webview2: no job object: {e}"))?;
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let _ = SetInformationJobObject(job, JobObjectExtendedLimitInformation, &info as *const _ as *const _, std::mem::size_of_val(&info) as u32);
            job.0 as isize
        };
        let host = Host { endpoint: server.endpoint.clone(), token: server.token.clone(), spool, job, windows: Mutex::new(HashMap::new()), next: AtomicU32::new(1) };
        let listener = server.listener;
        std::thread::Builder::new()
            .name("unbound-webview2 link".into())
            .spawn(move || {
                for stream in listener.incoming().flatten() {
                    let _ = std::thread::Builder::new().name("unbound-webview2 window".into()).spawn(move || serve(stream));
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(host)
    })
    .as_ref()
    .map_err(Clone::clone)
}

impl Host {
    pub fn add(&self, ui: Dispatcher, parent: isize) -> Arc<Mutex<Window>> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let win = Arc::new(Mutex::new(Window {
            id,
            ui,
            parent,
            bounds: RECT::default(),
            visible: true,
            link: None,
            queue: Vec::new(),
            init: None,
            inited: false,
            child: None,
            frog: 0,
            closed: false,
            generation: 0,
        }));
        self.windows.lock().unwrap_or_else(|e| e.into_inner()).insert(id, win.clone());
        win
    }

    pub fn get(&self, id: u32) -> Option<Arc<Mutex<Window>>> {
        self.windows.lock().unwrap_or_else(|e| e.into_inner()).get(&id).cloned()
    }

    pub fn remove(&self, id: u32) {
        let gone = self.windows.lock().unwrap_or_else(|e| e.into_inner()).remove(&id);
        if let Some(win) = gone {
            win.lock().unwrap_or_else(|e| e.into_inner()).end();
        }
    }

    /// The window's FrogLight started on its page, kept in the spool at `site`/`page`: given its INIT when FrogLight was
    /// started with the web view (`spawn`), else started now.
    pub fn start(&self, win: &Arc<Mutex<Window>>, init: String, site: &Path, page: &str) -> Result<(), String> {
        let started = win.lock().unwrap_or_else(|e| e.into_inner()).child.is_some();
        if started {
            give_init(win, init);
            return Ok(());
        }
        win.lock().unwrap_or_else(|e| e.into_inner()).init = Some(init);
        self.launch(win, site, page)
    }

    /// FrogLight started with the web view, before the app has answered its first page: its process, its engine and
    /// its graphics device made while the app serves the page; the INIT then names the page (FrogLight reads `site`
    /// and `page` from it). UNBOUND_WEBVIEW2_LATE_START=1 starts it with the page instead, to compare.
    pub fn spawn(&self, win: &Arc<Mutex<Window>>) -> Result<(), String> {
        if std::env::var_os("UNBOUND_WEBVIEW2_LATE_START").is_some_and(|v| v != "0") {
            return Ok(());
        }
        std::fs::create_dir_all(&self.spool).map_err(|e| format!("{}: {e}", self.spool.display()))?;
        let spool = self.spool.clone();
        self.launch(win, &spool, "index.html")
    }

    fn launch(&self, win: &Arc<Mutex<Window>>, site: &Path, page: &str) -> Result<(), String> {
        let exe = froglight_path().ok_or("FrogLight was not found (UNBOUND_WEBVIEW2_FROGLIGHT, or froglight.exe beside the runtime's folder)")?;
        let (id, size) = {
            let w = win.lock().unwrap_or_else(|e| e.into_inner());
            (w.id, (w.bounds.right - w.bounds.left, w.bounds.bottom - w.bounds.top))
        };
        let mut args: Vec<String> = vec![
            "--site".into(),
            site.to_string_lossy().into_owned(),
            "--page".into(),
            page.into(),
            "--electron".into(),
            self.endpoint.clone(),
            "--electron-window".into(),
            id.to_string(),
            // (A web view's requests of the web come to this process, which raises WebResourceRequested for them.)
            "--net".into(),
            "site".into(),
        ];
        if size.0 > 0 && size.1 > 0 {
            args.push("--size".into());
            args.push(format!("{}x{}", size.0, size.1));
        }
        if let Ok(extra) = std::env::var("UNBOUND_WEBVIEW2_FROGLIGHT_ARGS") {
            args.extend(extra.split(' ').filter(|s| !s.is_empty()).map(str::to_owned));
        }
        let mut command = Command::new(&exe);
        command.args(&args).env("UNBOUND_ELECTRON_TOKEN", &self.token);
        for (name, value) in [("LFJS_MEMORY_MB", "0"), ("LFJS_BUDGET_MS", "0")] {
            if std::env::var_os(name).is_none() {
                command.env(name, value);
            }
        }
        let child = command.spawn().map_err(|e| format!("{}: {e}", exe.display()))?;
        unsafe {
            let _ = AssignProcessToJobObject(HANDLE(self.job as *mut _), HANDLE(child.as_raw_handle()));
        }
        let pid = child.id();
        win.lock().unwrap_or_else(|e| e.into_inner()).child = Some(Arc::new(Mutex::new(child)));
        let generation = win.lock().unwrap_or_else(|e| e.into_inner()).generation;
        attach(win.clone(), pid, generation);
        Ok(())
    }
}

/// FrogLight: UNBOUND_WEBVIEW2_FROGLIGHT, else froglight.exe in the runtime's folder (the one
/// WEBVIEW2_BROWSER_EXECUTABLE_FOLDER names), else beside the app.
fn froglight_path() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(p) = std::env::var_os("UNBOUND_WEBVIEW2_FROGLIGHT") {
        candidates.push(PathBuf::from(p));
    }
    if let Some(p) = std::env::var_os("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER") {
        candidates.push(PathBuf::from(p).join("froglight.exe"));
    }
    if let Some(dir) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) {
        candidates.push(dir.join("froglight.exe"));
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// FrogLight's window found (it opens hidden), made a child of the controller's parent and placed.
fn attach(win: Arc<Mutex<Window>>, pid: u32, generation: u32) {
    let _ = std::thread::Builder::new().name("unbound-webview2 attach".into()).spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            {
                let w = win.lock().unwrap_or_else(|e| e.into_inner());
                if w.closed || w.generation != generation {
                    return;
                }
            }
            if std::env::var_os("UNBOUND_WEBVIEW2_NO_PARENT").is_some() {
                return;
            }
            if let Some(frog) = find_window(pid) {
                // (The window's lock is not held over these calls: each waits for FrogLight's thread to answer the
                // messages it sends, and that thread may itself be waiting for an answer of the UI thread, which takes
                // the lock: held, both waited until FrogLight's request gave up, 30 s.)
                let (id, parent, r) = {
                    let w = win.lock().unwrap_or_else(|e| e.into_inner());
                    (w.id, w.parent, w.bounds)
                };
                unsafe {
                    let style = GetWindowLongPtrW(frog, GWL_STYLE);
                    let off = (WS_POPUP | WS_CAPTION | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX).0 as isize;
                    SetWindowLongPtrW(frog, GWL_STYLE, (style & !off) | (WS_CHILD | WS_CLIPSIBLINGS).0 as isize);
                    let ex = GetWindowLongPtrW(frog, GWL_EXSTYLE);
                    SetWindowLongPtrW(frog, GWL_EXSTYLE, ex & !((WS_EX_APPWINDOW | WS_EX_WINDOWEDGE | WS_EX_DLGMODALFRAME).0 as isize));
                    let _ = SetParent(frog, Some(HWND(parent as *mut _)));
                    // (A child window of another process joins its input queue to the parent's thread: each message
                    // one of them waits on stalls the other, ~300 ms an IPC answer was measured. The queues are kept
                    // apart: UNBOUND_WEBVIEW2_ATTACHED_INPUT=1 leaves them joined, to compare.)
                    if std::env::var_os("UNBOUND_WEBVIEW2_ATTACHED_INPUT").is_none() {
                        let frog_thread = GetWindowThreadProcessId(frog, None);
                        let app_thread = GetWindowThreadProcessId(HWND(parent as *mut _), None);
                        if frog_thread != 0 && app_thread != 0 {
                            let detached = AttachThreadInput(frog_thread, app_thread, false).as_bool();
                            crate::com::trace(|| format!("web view {id}: input queues apart: {detached}"));
                        }
                    }
                    let _ = SetWindowPos(frog, None, r.left, r.top, (r.right - r.left).max(0), (r.bottom - r.top).max(0), SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
                }
                let mut w = win.lock().unwrap_or_else(|e| e.into_inner());
                if w.closed || w.generation != generation {
                    return;
                }
                w.frog = frog.0 as isize;
                crate::com::trace(|| format!("web view {id}: FrogLight's window {:?} set in {parent:#x}", frog.0));
                // (Bounds changed meanwhile: placed again.)
                if w.bounds != r {
                    w.place();
                }
                let visible = w.visible;
                w.show(visible);
                return;
            }
            if Instant::now() > deadline {
                eprintln!("unbound-webview2: FrogLight's window (process {pid}) was not found");
                return;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
    });
}

fn find_window(pid: u32) -> Option<HWND> {
    struct Find {
        pid: u32,
        found: Option<HWND>,
    }
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let find = &mut *(l.0 as *mut Find);
        let mut p = 0u32;
        GetWindowThreadProcessId(h, Some(&mut p));
        if p == find.pid {
            let mut class = [0u16; 64];
            let n = GetClassNameW(h, &mut class) as usize;
            if String::from_utf16_lossy(&class[..n]).starts_with("GLFW") {
                find.found = Some(h);
                return BOOL(0);
            }
        }
        BOOL(1)
    }
    let mut find = Find { pid, found: None };
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut find as *mut Find as isize));
    }
    find.found
}

/// The INIT, then the frames that waited for it.
fn send_init(w: &mut Window, link: &Link, init: String) {
    link.send(link::INIT, init.as_bytes());
    for (kind, body) in w.queue.drain(..) {
        link.send(kind, &body);
    }
    w.inited = true;
}

/// The page's INIT for a FrogLight already started: sent now if it is linked, else when it links.
fn give_init(win: &Arc<Mutex<Window>>, init: String) {
    let mut w = win.lock().unwrap_or_else(|e| e.into_inner());
    match w.link.clone() {
        Some(link) if !w.inited => send_init(&mut w, &link, init),
        Some(_) => {}
        None => w.init = Some(init),
    }
}

/// A window's link: its HELLO, its INIT and what waited, then its frames, each handed to the UI thread.
fn serve(stream: std::net::TcpStream) {
    let Ok(host) = host() else { return };
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(link::HELLO_TIMEOUT));
    let Ok(mut reader) = stream.try_clone() else { return };
    let hello = match link::read_frame(&mut reader) {
        Ok(Some((link::HELLO, body))) => serde_json::from_slice::<Value>(&body).ok(),
        _ => None,
    };
    let Some(hello) = hello else { return };
    let token_ok = hello.get("token").and_then(Value::as_str).is_some_and(|t| link::same_token(t, &host.token));
    let win = hello.get("window").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok()).and_then(|id| host.get(id));
    let (true, Some(win)) = (token_ok, win) else {
        let _ = stream.shutdown(std::net::Shutdown::Both);
        return;
    };
    let _ = stream.set_read_timeout(None);
    crate::com::trace(|| format!("web view {}: FrogLight linked", hello.get("window").and_then(Value::as_u64).unwrap_or(0)));
    let link = Arc::new(Link::new(stream));
    let (id, ui, generation) = {
        let mut w = win.lock().unwrap_or_else(|e| e.into_inner());
        w.link = Some(link.clone());
        if let Some(init) = w.init.take() {
            send_init(&mut w, &link, init);
        }
        (w.id, w.ui, w.generation)
    };
    loop {
        let (kind, body) = match link::read_frame(&mut reader) {
            Ok(Some(f)) => f,
            end => {
                crate::com::trace(|| format!("web view {id}: link ended ({})", match end { Err(e) => e.to_string(), _ => "closed by FrogLight".into() }));
                break;
            }
        };
        crate::com::trace(|| format!("web view {id}: frame {kind} {}", String::from_utf8_lossy(&body[..body.len().min(160)])));
        let task: ui::Task = match kind {
            link::FROM_PAGE => Box::new(move || crate::com::from_page(id, &body)),
            link::EVENT => match serde_json::from_slice::<Value>(&body) {
                Ok(ev) => Box::new(move || crate::com::event(id, ev)),
                Err(_) => continue,
            },
            link::REQUEST if body.len() >= 8 => {
                let request_id = u64::from_le_bytes(body[..8].try_into().unwrap_or_default());
                let msg = serde_json::from_slice::<Value>(&body[8..]).unwrap_or(Value::Null);
                let link = link.clone();
                Box::new(move || crate::com::request(id, link, request_id, msg))
            }
            _ => continue,
        };
        if !ui::post(ui, task) {
            crate::com::trace(|| format!("web view {id}: its UI thread is gone"));
            break;
        }
    }
    ui::post(ui, Box::new(move || crate::com::gone(id, generation)));
}
