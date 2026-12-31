//! A page host: froglight in a process of its own, behind the wall (`page-host.sb`), for one document of the web. Finds it,
//! starts it, ends it, and gives the view what comes of it.
//!
//! Its threads: `link` reads the main link, `view` reads the view link and copies the pictures, a third writes what the view
//! says, a fourth waits for the end of the process; `surface` has one for all page hosts. None is the application's, which
//! never waits here: it leaves what it says in `out` and takes what there is from `news`. No two locks are held at once, and
//! none while the application is woken or the document's answers are called; only `main` is held during a write.

use std::ffi::{CString, c_char, c_void};
use std::io::{ErrorKind, Read};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixDatagram, UnixListener};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI32, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use lilyframe_host::electron::{REPLY, REPLY_BYTES};
use lilyframe_host::view_link::{Input, now_us};

use super::link::{Main, Socket, WRITTEN};
use super::meet::{Document, Place, Sends, Wake};
pub use super::surface::Picture;
use super::surface::{Arrivals, Service, secret};
use super::surface::Given;
use super::view::{News, Out, View, scheme};
pub use super::view::{Seen, Window};

/// What is locked here is whole at each moment: a thread that panicked leaves it as it is.
pub fn lock<T>(what: &Mutex<T>) -> MutexGuard<'_, T> {
    what.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The number of the page host's one window, on both links.
pub const WINDOW: u32 = 1;
/// The system's program that puts a process in its sandbox and becomes it.
pub const SANDBOX: &str = "/usr/bin/sandbox-exec";
const WALL: &str = include_str!("page-host.sb");

/// froglight and its engine, and the scripts' library: checked, absolute, every link followed.
#[derive(Debug, Clone, PartialEq)]
pub struct Kit {
    /// What the page host may read of it: froglight's folder, or its file alone (`Kit::of`).
    pub read: PathBuf,
    pub program: PathBuf,
    /// None: it is linked into froglight.
    pub engine: Option<PathBuf>,
    pub bridge: PathBuf,
}

impl Kit {
    /// `told`: lfe_library_options.page_host. `library`: this library's own file, `web` is looked for beside it.
    pub fn find(told: Option<&Path>, library: Option<&Path>, bridge: &Path) -> Result<Kit, String> {
        // (While developing only: whoever sets it would run a program of theirs as the application's child.)
        let named = if cfg!(debug_assertions) { std::env::var_os("LILYFRAME_PAGE_HOST").map(PathBuf::from) } else { None };
        let beside = || library.and_then(Path::parent).map(|folder| folder.join("web"));
        let folder = told.map(Path::to_owned).or(named).or_else(beside).ok_or("the folder of the page host is not known")?;
        // (Every link followed: the wall compares names, and lets nothing be read under another.)
        let real = |path: &Path| path.canonicalize().map_err(|e| format!("pages of the web need {}: {e}", path.display()));
        let folder = real(&folder).map_err(|why| format!("{why} (bindings/web.sh makes this folder, beside the library)"))?;
        let program = real(&folder.join("froglight"))?;
        let runs = program.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
        if !runs || program.parent() != Some(&folder) {
            return Err(format!("{} is not a program in its own folder", program.display()));
        }
        let (engine, bridge) = (real(&folder.join("Engine.dylib"))?, real(bridge)?);
        // (Asked here and not found out by the page: froglight goes on without the scripts' library, and says nothing.)
        if let Some(file) = [&engine, &bridge].into_iter().find(|file| !loads(file)) {
            return Err(format!("{} is not a library this system loads", file.display()));
        }
        Ok(Kit { read: folder, program, engine: Some(engine), bridge })
    }

    /// A program that is a froglight itself, wherever its files are: the page host reads them and nothing beside them.
    pub fn of(program: &Path, engine: Option<&Path>, bridge: &Path) -> Result<Kit, String> {
        let real = |path: &Path| path.canonicalize().map_err(|e| format!("pages of the web need {}: {e}", path.display()));
        let (program, bridge) = (real(program)?, real(bridge)?);
        let engine = engine.map(real).transpose()?;
        if let Some(file) = engine.iter().chain([&bridge]).find(|file| !loads(file)) {
            return Err(format!("{} is not a library this system loads", file.display()));
        }
        Ok(Kit { read: program.clone(), program, engine, bridge })
    }
}

/// Whether the system would load a library, and those it wants: nothing of it is run.
fn loads(library: &Path) -> bool {
    // SAFETY: a text that ends with a zero.
    CString::new(library.as_os_str().as_bytes()).is_ok_and(|name| unsafe { dlopen_preflight(name.as_ptr()) })
}

/// Why a page host is ended.
pub enum End {
    /// The view shows it no more: nothing is told.
    Dropped,
    /// It ended, or closed one of its links.
    Closed,
    /// It broke a rule, or a thing it needs failed: this is told.
    Rule(String),
}

struct Process {
    pid: i32,
    /// It ended: its number may be another's soon, and is given to nobody any more.
    over: bool,
    end: Option<End>,
    /// The links, shut at the end, which frees whoever waits on them.
    links: Vec<Arc<Socket>>,
}

/// What the threads of a page host share.
pub struct Shared {
    process: Mutex<Process>,
    pub out: Mutex<Out>,
    pub more: Condvar,
    /// The writing end of the main link: a message is written whole before another.
    main: Mutex<Option<Arc<Socket>>>,
    /// None: the view is gone, and nothing is told any more.
    news: Mutex<Option<News>>,
    wake: Wake,
}

impl Shared {
    /// Ends the page host, once; the first reason counts.
    pub fn end(&self, how: End) {
        let links = {
            let mut process = lock(&self.process);
            if process.end.is_some() {
                return;
            }
            process.end = Some(how);
            if !process.over {
                // SAFETY: a child nobody has waited for yet (`over`, under this lock): the number is its own.
                unsafe { kill(process.pid, SIGKILL) };
            }
            std::mem::take(&mut process.links)
        };
        links.iter().for_each(|link| link.shut());
        lock(&self.out).over = true;
        self.more.notify_all();
    }

    pub fn is_over(&self) -> bool {
        lock(&self.process).end.is_some()
    }

    /// The link is shut at the end; false: that was already.
    pub fn shuts(&self, link: &Arc<Socket>) -> bool {
        let mut process = lock(&self.process);
        if process.end.is_none() {
            process.links.push(link.clone());
        }
        process.end.is_none()
    }

    /// The main link is there: `send` writes to it. False: the page host is over.
    pub fn takes(&self, link: &Arc<Socket>) -> bool {
        *lock(&self.main) = Some(link.clone());
        !self.is_over()
    }

    /// A message to the page host by the main link, whole within ten seconds, or the page host is ended. False: it is over.
    pub fn send(&self, kind: u8, parts: &[&[u8]]) -> bool {
        if self.is_over() {
            return false;
        }
        // (Ended meanwhile: the link is shut, and the writing fails at once.)
        let Some(written) = lock(&self.main).as_ref().map(|link| link.write(kind, parts, Some(Instant::now() + WRITTEN))) else {
            return false;
        };
        match written {
            Ok(()) => return true,
            Err(e) if e.kind() == ErrorKind::TimedOut => {
                self.end(End::Rule("the page's process does not take the answers it asked for".to_owned()));
            }
            Err(_) => self.end(End::Closed),
        }
        false
    }

    /// Something for the application, which is woken when there was nothing.
    pub fn tell(&self, what: impl FnOnce(&mut News)) {
        let woken = {
            let mut there = lock(&self.news);
            let Some(news) = there.as_mut().filter(|news| !news.closed) else { return };
            let nothing = news.is_empty();
            what(news);
            nothing && !news.is_empty()
        };
        if woken {
            (self.wake)();
        }
    }

    /// Something for the thread that writes the view link.
    pub fn say(&self, what: impl FnOnce(&mut Out)) {
        let full = {
            let mut out = lock(&self.out);
            if out.over {
                return;
            }
            what(&mut out);
            out.is_full()
        };
        self.more.notify_one();
        if full {
            self.end(End::Rule("the page's process does not take what it is sent".to_owned()));
        }
    }

    /// Runs `body` on a thread; a panic in it ends the page host, and nothing else.
    pub fn thread(ours: &Arc<Shared>, name: &str, stack: usize, body: impl FnOnce() + Send + 'static) -> Result<(), String> {
        let shared = ours.clone();
        let run = move || {
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(body)).is_err() {
                shared.end(End::Rule("a fault in LilyFrame, not in the page".to_owned()));
            }
        };
        let started = std::thread::Builder::new().name(name.to_owned()).stack_size(stack).spawn(run);
        started.map(|_| ()).map_err(|e| format!("a thread for a page of the web: {e}"))
    }
}

impl Sends for Shared {
    fn reply(&self, id: u64, text: &str) {
        self.send(REPLY, &[&id.to_le_bytes(), text.as_bytes()]);
    }

    fn reply_bytes(&self, id: u64, head: &str, body: &[u8]) {
        let long = head.len() as u32;
        self.send(REPLY_BYTES, &[&id.to_le_bytes(), &long.to_le_bytes(), head.as_bytes(), body]);
    }

    fn end(&self, why: &str) {
        Shared::end(self, End::Rule(why.to_owned()));
    }
}

/// One page host, for one document. Dropped: it is ended, and nothing of it waits.
pub struct Host {
    shared: Arc<Shared>,
    /// The application's role with the system's scheduler, as the page host has it (`stands_as_the_application`).
    role: AtomicI32,
    /// When the user last pressed a button or a key here (`now_us`), 0 when that was taken.
    pressed: AtomicU64,
}

impl Host {
    /// Starts it: a few milliseconds, no answer of its is waited for.
    pub fn start(kit: &Kit, document: Document, window: Window, wake: Wake) -> Result<Host, String> {
        let answers = document.answers.clone();
        let started = begin(kit, document, window, wake);
        // (The thread that says it otherwise was not started.)
        started.inspect_err(|_| answers.over())
    }

    /// How the view is now.
    pub fn window(&self, window: Window) {
        self.stands_as_the_application();
        self.shared.say(|out| {
            out.window(&window);
        });
    }

    /// What the user did: the wheel already turned to GLFW's sign, a move before a button.
    pub fn input(&self, input: Input) {
        const PRESS: i32 = 1;
        const ESCAPE: i32 = 256;
        // (GLFW's Shift to the right Super: held for another key, or for nothing. Escape says no, as in browsers.)
        const HELD: std::ops::RangeInclusive<i32> = 340..=347;
        let pressed = match input {
            Input::Button { action, .. } => action == PRESS,
            Input::Key { key, action, .. } => action == PRESS && key != ESCAPE && !HELD.contains(&key),
            _ => false,
        };
        if pressed {
            self.pressed.store(now_us().max(1), Ordering::Relaxed);
        }
        self.stands_as_the_application();
        self.shared.say(|out| out.input(input));
    }

    /// A word of the application's to the page: one JSON value.
    pub fn word(&self, text: String) {
        self.shared.say(|out| out.word(text));
    }

    /// Whether the user pressed a button or a key less than a second ago, for which nothing was allowed yet: takes it.
    pub fn gesture(&self) -> bool {
        const LASTS: u64 = 1_000_000;
        let at = self.pressed.swap(0, Ordering::Relaxed);
        at != 0 && now_us().saturating_sub(at) < LASTS
    }

    /// The page is part of the application, and the system does not know it: the threads of the application in front go before
    /// those of the programs that work behind it, and a child's do not. On a Mac that builds something meanwhile, the page
    /// took what the user did up to a second late. So the page host has the role its application has, whenever that changes.
    /// (The system's own numbers, of its `sys/resource_private.h`: where they are refused, nothing is different.)
    fn stands_as_the_application(&self) {
        // SAFETY: no pointer; 0 is this process.
        let role = unsafe { getpriority(PRIO_DARWIN_ROLE, 0) };
        if role >= 0 && self.role.swap(role, Ordering::Relaxed) != role {
            let process = lock(&self.shared.process);
            if !process.over {
                // SAFETY: a child nobody has waited for yet (`over`, under this lock).
                unsafe { setpriority(PRIO_DARWIN_ROLE, process.pid as u32, role) };
            }
        }
    }

    /// The newest picture, if it was not taken.
    pub fn picture(&self) -> Option<Picture> {
        lock(&self.shared.news).as_mut()?.picture.take()
    }

    /// The page host's own surface with its last picture, where they are handed over (`Window::surfaces`).
    pub fn given(&self) -> Option<Given> {
        lock(&self.shared.news).as_mut().and_then(|news| news.given.take())
    }

    /// What else came.
    pub fn seen(&self) -> Vec<Seen> {
        lock(&self.shared.news).as_mut().map(News::take).unwrap_or_default()
    }
}

#[cfg(test)]
impl Host {
    /// Without a process: what is said to its page stays, for `take_words`.
    pub fn of_nobody(window: Window) -> Host {
        let shared = Shared {
            process: Mutex::new(Process { pid: 0, over: true, end: None, links: Vec::new() }),
            out: Mutex::new(Out::new(&window)),
            more: Condvar::new(),
            main: Mutex::new(None),
            news: Mutex::new(None),
            wake: Arc::new(|| {}),
        };
        Host { shared: Arc::new(shared), role: AtomicI32::new(0), pressed: AtomicU64::new(0) }
    }

    pub fn take_words(&self) -> Vec<String> {
        lock(&self.shared.out).take_words()
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        // (First: from here on nothing is told, and the picture is let go, whoever still holds the rest.)
        let news = lock(&self.shared.news).take();
        drop(news);
        self.shared.end(End::Dropped);
    }
}

fn begin(kit: &Kit, document: Document, window: Window, wake: Wake) -> Result<Host, String> {
    let Document { place, root, init, answers, kept, .. } = document;
    let failed = |what: &'static str| move |e: std::io::Error| format!("a page of the web could not be started: {what}: {e}");
    let service = Service::the()?;
    let secret = secret::<32>();
    let listener_file = place.main_socket();
    let listener = UnixListener::bind(&listener_file).map_err(failed("its socket"))?;
    listener.set_nonblocking(true).map_err(failed("its socket"))?;
    let opened = UnixDatagram::bind(place.opened_socket()).map_err(failed("its socket"))?;
    opened.set_nonblocking(true).map_err(failed("its socket"))?;
    let (errors, pid) = spawn(kit, &place, (&root, kept.as_deref()), &window, &secret, service.name())?;
    // Before anything is said to it: its number is its own until `watch` has waited for it.
    let arrivals = Arc::new(service.listen(pid));
    let shared = Arc::new(Shared {
        process: Mutex::new(Process { pid, over: false, end: None, links: Vec::new() }),
        out: Mutex::new(Out::new(&window)),
        more: Condvar::new(),
        main: Mutex::new(None),
        news: Mutex::new(Some(News::default())),
        wake,
    });
    let view = View {
        shared: shared.clone(),
        arrivals: arrivals.clone(),
        file: place.view_socket(),
        surfaces: window.surfaces,
        child: pid,
        secret: secret.clone(),
        rendezvous: service.name().to_owned(),
        until: Instant::now(),
    };
    let watched = shared.clone();
    let watch = move || watch(&watched, pid, errors, &arrivals, place);
    if let Err(why) = Shared::thread(&shared, "lilyframe web end", 256 << 10, watch) {
        // (Nobody else will wait for it.)
        shared.end(End::Dropped);
        wait_for(pid);
        return Err(why);
    }
    let init = init_text(&window, &init);
    let main = Main { shared: shared.clone(), answers, listener, listener_file, opened, child: pid, secret, init };
    let read = move || {
        let (shared, answers) = (main.shared.clone(), main.answers.clone());
        let linked = move |until| {
            Shared::thread(&view.shared.clone(), "lilyframe web view", 1 << 20, move || View { until, ..view }.run())
        };
        // (Said even when the reading panics, which ends the page host first: the document's requests end with it.)
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| main.run(linked))).is_err() {
            shared.end(End::Rule("a fault in LilyFrame, not in the page".to_owned()));
        }
        answers.over();
    };
    if let Err(why) = Shared::thread(&shared, "lilyframe web link", 1 << 20, read) {
        shared.end(End::Dropped);
        return Err(why);
    }
    let host = Host { shared, role: AtomicI32::new(0), pressed: AtomicU64::new(0) };
    host.stands_as_the_application();
    Ok(host)
}

/// INIT, one object: what is the view's, then what is the document's.
fn init_text(window: &Window, document: &str) -> String {
    let (width, height, scheme) = (window.width, window.height, scheme(window.dark));
    let ours = format!(
        "\"width\":{width},\"height\":{height},\"x\":0,\"y\":0,\"colorScheme\":\"{scheme}\",\"show\":false,\"title\":\"\",\
         \"zoomFactor\":1,\"appName\":\"LilyFrame\""
    );
    let comma = if document.trim().is_empty() { "" } else { "," };
    format!("{{{ours}{comma}{document}}}")
}

// ---- The process ----

#[repr(C)]
struct KEvent {
    ident: usize,
    filter: i16,
    flags: u16,
    fflags: u32,
    data: isize,
    udata: *mut c_void,
}

unsafe extern "C" {
    fn dlopen_preflight(path: *const c_char) -> bool;
    fn kill(pid: i32, signal: i32) -> i32;
    fn getpriority(which: i32, who: u32) -> i32;
    fn setpriority(which: i32, who: u32, priority: i32) -> i32;
    fn waitpid(pid: i32, status: *mut i32, options: i32) -> i32;
    fn waitid(kind: u32, id: u32, info: *mut SigInfo, options: i32) -> i32;
    fn kqueue() -> i32;
    fn proc_pid_rusage(pid: i32, kind: i32, said: *mut c_void) -> i32;
    fn kevent(queue: i32, changes: *const KEvent, n: i32, events: *mut KEvent, room: i32, timeout: *const c_void) -> i32;
    fn fcntl(fd: i32, command: i32, ...) -> i32;
    fn posix_spawn(
        pid: *mut i32,
        path: *const c_char,
        actions: *const *mut c_void,
        attributes: *const *mut c_void,
        argv: *const *const c_char,
        envp: *const *const c_char,
    ) -> i32;
    fn posix_spawnattr_init(attributes: *mut *mut c_void) -> i32;
    fn posix_spawnattr_destroy(attributes: *mut *mut c_void) -> i32;
    fn posix_spawnattr_setflags(attributes: *mut *mut c_void, flags: i16) -> i32;
    fn posix_spawnattr_setsigdefault(attributes: *mut *mut c_void, signals: *const u32) -> i32;
    fn posix_spawnattr_setsigmask(attributes: *mut *mut c_void, signals: *const u32) -> i32;
    fn posix_spawn_file_actions_init(actions: *mut *mut c_void) -> i32;
    fn posix_spawn_file_actions_destroy(actions: *mut *mut c_void) -> i32;
    fn posix_spawn_file_actions_adddup2(actions: *mut *mut c_void, from: i32, to: i32) -> i32;
    fn posix_spawn_file_actions_addopen(a: *mut *mut c_void, fd: i32, path: *const c_char, flags: i32, mode: u16) -> i32;
}

const SIGKILL: i32 = 9;
const PRIO_DARWIN_ROLE: i32 = 6;
const P_PID: u32 = 1;
const WEXITED: i32 = 4;
const WNOWAIT: i32 = 0x20;
/// siginfo_t, 104 bytes of which nothing is read here.
#[repr(C, align(8))]
struct SigInfo([u8; 104]);

fn bytes(path: &Path) -> Vec<u8> {
    path.as_os_str().as_bytes().to_vec()
}

/// What starts froglight behind the wall, without its own arguments.
fn walled(kit: &Kit, place: &Place, service: &str) -> Vec<Vec<u8>> {
    let real = place.real();
    let mut args: Vec<Vec<u8>> = vec![SANDBOX.into()];
    // (Names are given to the wall apart from its text: whatever is in them, they are names.)
    let mut define = |name: &str, value: &[u8]| {
        args.push(b"-D".to_vec());
        args.push([name.as_bytes(), b"=", value].concat());
    };
    define("KIT", &bytes(&kit.read));
    define("PROGRAM", &bytes(&kit.program));
    define("ENGINE", &bytes(kit.engine.as_ref().unwrap_or(&kit.program)));
    define("BRIDGE", &bytes(&kit.bridge));
    define("READ", &bytes(&place.given()));
    define("OWN", &bytes(&place.own()));
    define("FONTS", &bytes(&place.made_fonts()));
    define("MAIN", &bytes(&real.join("m")));
    define("OPENED", &bytes(&real.join("p")));
    define("SERVICE", service.as_bytes());
    args.extend([b"-p".to_vec(), WALL.into(), bytes(&kit.program)]);
    args
}

/// Starts froglight in its wall: its number, and what it says on its error pipe.
fn spawn(
    kit: &Kit,
    place: &Place,
    (root, kept): (&Path, Option<&str>),
    window: &Window,
    secret: &str,
    service: &str,
) -> Result<(std::io::PipeReader, i32), String> {
    let own = place.own();
    // (No `--page`: the command line is anybody's to read, on this Mac, and an address may hold a code to sign in with, in the
    // name of its file too. INIT says it.)
    let mut args = walled(kit, place, service);
    args.extend([b"--site".to_vec(), bytes(root)]);
    args.extend([b"--electron".to_vec(), [b"unix:", &bytes(&place.main_socket())[..]].concat()]);
    args.extend([b"--electron-window".to_vec(), WINDOW.to_string().into()]);
    args.extend([b"--size".to_vec(), format!("{}x{}", window.width.max(1), window.height.max(1)).into()]);
    // (Its requests are asked of us: with the network in its own hands, they would go past the cookies and the rules.)
    args.extend([b"--view-out".to_vec(), bytes(&place.view_socket()), b"--net".to_vec(), b"site".to_vec()]);
    args.extend(kept.into_iter().flat_map(|kept| [b"--keep-compiled".to_vec(), kept.into()]));

    // Written from nothing: what the application has in its own is none of a site's business.
    let set = |name: &str, value: &[u8]| [name.as_bytes(), b"=", value].concat();
    let mut env = vec![
        set("UNBOUND_ELECTRON_TOKEN", secret.as_bytes()),
        set("FROG_JSBRIDGE", &bytes(&kit.bridge)),
        // (Without it froglight opens the user's browser by itself.)
        set("FROGLIGHT_OPEN_SOCKET", &bytes(&place.opened_socket())),
        // (It cannot make this folder, and does without.)
        set("LILYFRAME_CACHE", &bytes(&own.join("cache"))),
        set("TMPDIR", &bytes(&own)),
        set("HOME", &bytes(&own)),
        set("PATH", b""),
        set("LANG", b"en_US.UTF-8"),
        set("MallocSpaceEfficient", b"1"),
        set("LFJS_MEMORY_MB", b"0"),
        // (A script that never ends is cut, and the page goes on without it: nobody is there to be asked, as in a browser. The
        // time is the clock's, and a site that starts in five seconds takes more on a Mac that works at something else.)
        set("LFJS_BUDGET_MS", b"30000"),
        set("FROGLIGHT_STARTUP_SNAPSHOT", b"0"),
        set("FROG_TRACE", b"0"),
    ];
    if let Some(engine) = &kit.engine {
        env.push(set("FROG_ENGINE", &bytes(engine)));
    }
    if window.transparent {
        env.push(set("FROG_WINDOW_EFFECT", b"transparent"));
    }
    // (Its own look at its memory, closer than ours, which does not count on it: `Weight`.)
    env.push(set("FROGLIGHT_PAGE_MEMORY_MB", (Weight::MOST >> 20).to_string().as_bytes()));
    let texts = |all: Vec<Vec<u8>>| all.into_iter().map(CString::new).collect::<Result<Vec<CString>, _>>();
    let zero = |_| "a page of the web could not be started: a zero in a name".to_owned();
    let (args, env) = (texts(args).map_err(zero)?, texts(env).map_err(zero)?);
    let list = |all: &[CString]| all.iter().map(|t| t.as_ptr()).chain([std::ptr::null()]).collect::<Vec<_>>();
    let (argv, envp) = (list(&args), list(&env));

    let (errors, theirs) = std::io::pipe().map_err(|e| format!("a page of the web could not be started: {e}"))?;
    const SETPGROUP: i16 = 0x02;
    const SETSIGDEF: i16 = 0x04;
    const SETSIGMASK: i16 = 0x08;
    // (Apple's: every descriptor closed but those named below. A file the application has open would be the page host's
    // too, whatever the wall says of its name.)
    const CLOEXEC_DEFAULT: i16 = 0x4000;
    const READ: i32 = 0;
    const WRITE: i32 = 1;
    let (mut attributes, mut actions, mut pid) = (std::ptr::null_mut(), std::ptr::null_mut(), 0);
    let (every, none) = (!0u32, 0u32);
    // SAFETY: the attributes and the actions are made, used and given back here; the lists end with a null and their texts
    // live until the end of the call.
    let failed = unsafe {
        let mut bad = posix_spawnattr_init(&mut attributes) | posix_spawn_file_actions_init(&mut actions);
        // A group of its own: a Control-C in the terminal of the application is the application's.
        bad |= posix_spawnattr_setflags(&mut attributes, SETPGROUP | SETSIGDEF | SETSIGMASK | CLOEXEC_DEFAULT);
        bad |= posix_spawnattr_setsigdefault(&mut attributes, &every) | posix_spawnattr_setsigmask(&mut attributes, &none);
        // (The pipe first: in an application without the first three, it may have the number of one of them.)
        bad |= posix_spawn_file_actions_adddup2(&mut actions, theirs.as_raw_fd(), 2);
        bad |= posix_spawn_file_actions_addopen(&mut actions, 0, c"/dev/null".as_ptr(), READ, 0);
        bad |= posix_spawn_file_actions_addopen(&mut actions, 1, c"/dev/null".as_ptr(), WRITE, 0);
        if bad == 0 {
            bad = posix_spawn(&mut pid, argv[0], &actions, &attributes, argv.as_ptr(), envp.as_ptr());
        }
        posix_spawn_file_actions_destroy(&mut actions);
        posix_spawnattr_destroy(&mut attributes);
        bad
    };
    if failed != 0 {
        return Err(format!("a page of the web could not be started: {}", std::io::Error::from_raw_os_error(failed)));
    }
    Ok((errors, pid))
}

/// Waits for the end of the process, on a thread of its own, and tells it.
fn watch(shared: &Shared, pid: i32, mut errors: std::io::PipeReader, arrivals: &Arrivals, place: Arc<Place>) {
    let words = last_words(pid, &mut errors, &mut Fonts::of(&place), |why| shared.end(End::Rule(why)));
    // Looked at without taking its number back: until `over` is said, whoever ends it or takes its pictures has the right one.
    let mut info = SigInfo([0; 104]);
    // SAFETY: an out value of the size of the system's.
    while unsafe { waitid(P_PID, pid as u32, &mut info, WEXITED | WNOWAIT) } != 0 {
        if std::io::Error::last_os_error().kind() != ErrorKind::Interrupted {
            break; // (The application waits for all children itself, or for none: this one is over all the same.)
        }
    }
    lock(&shared.process).over = true;
    arrivals.end();
    let status = wait_for(pid);
    shared.end(End::Closed);
    // The document's folder goes with this, unless something still writes in it.
    drop(place);
    let why = match &lock(&shared.process).end {
        Some(End::Rule(why)) => why.clone(),
        Some(End::Dropped) | None => return,
        Some(End::Closed) => ended(status, &words),
    };
    shared.tell(|news| news.end(why));
}

/// The status of a child that is over, which is then no more; None: it was waited for by another.
fn wait_for(pid: i32) -> Option<i32> {
    let mut status = 0;
    loop {
        // SAFETY: an out value.
        let got = unsafe { waitpid(pid, &mut status, 0) };
        if got == pid {
            return Some(status);
        }
        if std::io::Error::last_os_error().kind() != ErrorKind::Interrupted {
            return None;
        }
    }
}

/// How a page host that ended by itself is told: its status, and the last lines it wrote for whoever develops.
fn ended(status: Option<i32>, words: &[u8]) -> String {
    let how = match status {
        // (Its links close before it is over: the signal is ours as often as another's, and what it wrote has no part in it.)
        Some(s) if s & 0x7F == SIGKILL => return "the page's process was killed, or closed its link".to_owned(),
        Some(s) if s & 0x7F != 0 => format!("signal {}", s & 0x7F),
        Some(s) => format!("code {}", (s >> 8) & 0xFF),
        None => "nobody knows how".to_owned(),
    };
    let text = String::from_utf8_lossy(words);
    // (What a site makes froglight write is a site's text: one line of it here, without what a terminal obeys.)
    let clean = |line: &str| line.chars().filter(|c| !c.is_control()).take(300).collect::<String>();
    let lines: Vec<String> = text.lines().map(clean).filter(|l| !l.trim().is_empty()).collect();
    let last = lines[lines.len().saturating_sub(3)..].join(" | ");
    let said = if last.is_empty() { last } else { format!(": {last}") };
    format!("the page's process ended ({how}){said}")
}

/// The one place where the page host may write files (page-host.sb, FONTS). Its engine takes none of them back: a page that
/// moves the weight of a variable font makes one at each picture, and the disk would be full of them.
struct Fonts {
    folder: PathBuf,
    /// The folder, open: the system tells when a name comes or goes in it.
    open: Option<std::fs::File>,
    held: u64,
    /// Until it is looked at again; None: nothing is there.
    next: Option<Duration>,
}

impl Fonts {
    /// As much as the engine lets its own cache of fonts have.
    const MOST: u64 = 256 << 20;
    const MOST_FILES: u64 = 4096;
    const SOON: Duration = Duration::from_millis(100);
    const LATE: Duration = Duration::from_secs(1);

    fn of(place: &Place) -> Fonts {
        let folder = place.made_fonts();
        Fonts { open: std::fs::File::open(&folder).ok(), folder, held: 0, next: None }
    }

    /// Looks at what is there. Why the page host is to be ended, if it wrote too much.
    fn look(&mut self) -> Option<String> {
        let (mut held, mut files) = (0u64, 0u64);
        // (What the files are is not looked at, and a link would not be followed.)
        for file in std::fs::read_dir(&self.folder).into_iter().flatten().flatten().take(Self::MOST_FILES as usize + 1) {
            files += 1;
            held += file.metadata().map_or(0, |m| m.len().max(m.blocks().saturating_mul(512)));
        }
        // (A file that grows says nothing: as long as there is one, it is looked at again.)
        let late = self.next.map_or(Self::SOON, |next| (next * 2).min(Self::LATE));
        self.next = (files > 0).then_some(if held == self.held { late } else { Self::SOON });
        self.held = held;
        (held > Self::MOST || files > Self::MOST_FILES)
            .then(|| format!("the page made more fonts than it may have: {} MB in {files} files", held >> 20))
    }
}

/// How much memory the process of a page takes, looked at from outside: the system holds a process to no limit of ours, and
/// what a page makes its own process count is a page's word. Often while it works, twice a second while it rests.
struct Weight {
    pid: i32,
    /// The processor's time it had taken at the last look, and when that was.
    worked: u64,
    at: Instant,
    next: Duration,
}

impl Weight {
    /// (froglet.run, a page of ours, reaches 1.3 GB.)
    const MOST: u64 = if cfg!(test) { 64 << 20 } else { 2 << 30 };
    /// (Its fonts and its kept compilation: `Fonts` counts those that are there, and not one whose name is taken away while it
    /// is written.)
    const MOST_WRITTEN: u64 = 1 << 30;
    const SOON: Duration = Duration::from_millis(50);
    const LATE: Duration = Duration::from_millis(500);

    fn of(pid: i32) -> Weight {
        Weight { pid, worked: 0, at: Instant::now(), next: Weight::SOON }
    }

    /// Its processor time (in the clock's own ticks), the memory it holds and the bytes it has written, as the system counts them.
    fn read(pid: i32) -> Option<(u64, u64, u64)> {
        // (rusage_info_v2: a name of 16 bytes, then eighteen numbers, of which its user and system times are the first two, its
        // footprint the eighth, and what it wrote on the disk the last.)
        let mut said = [0u64; 20];
        // SAFETY: room for the 160 bytes of that kind, 2.
        (unsafe { proc_pid_rusage(pid, 2, said.as_mut_ptr().cast()) } == 0).then(|| (said[2] + said[3], said[9], said[19]))
    }

    /// Why the process is to be ended, if it holds too much.
    fn look(&mut self) -> Option<String> {
        if self.at.elapsed() < self.next {
            return None;
        }
        let (worked, held, written) = Weight::read(self.pid)?;
        // (Any work at all: a page that takes memory works for it.)
        self.next = if worked > self.worked { Self::SOON } else { (self.next * 2).min(Self::LATE) };
        (self.worked, self.at) = (worked, Instant::now());
        if held > Self::MOST {
            return Some(format!("the page took more memory than it may have: {} MB", held >> 20));
        }
        (written > Self::MOST_WRITTEN).then(|| format!("the page wrote more than it may: {} MB", written >> 20))
    }
}

/// Reads the error pipe until the process ends: its last bytes. Not until the pipe is closed: a program the application
/// starts on another thread at the wrong moment may have it open for as long as it lives. Meanwhile it has an eye on the
/// fonts and on the memory, and gives `end` the reason to end the process.
fn last_words(pid: i32, errors: &mut std::io::PipeReader, fonts: &mut Fonts, end: impl Fn(String)) -> Vec<u8> {
    const KEPT: usize = 4 << 10;
    const F_SETFL: i32 = 4;
    const O_NONBLOCK: i32 = 4;
    const READ: i16 = -1;
    const VNODE: i16 = -4;
    const PROCESS: i16 = -5;
    const ADD: u16 = 1;
    const DELETE: u16 = 2;
    const CLEAR: u16 = 0x20;
    const EXIT: u32 = 0x8000_0000;
    const WRITTEN: u32 = 2;
    let mut words = Vec::new();
    // What there is now; false: the pipe is closed.
    let mut take = |errors: &mut std::io::PipeReader| {
        let mut bytes = [0u8; KEPT];
        for _ in 0..32 {
            match errors.read(&mut bytes) {
                Ok(0) => return false,
                Ok(n) => {
                    words.extend_from_slice(&bytes[..n]);
                    words.drain(..words.len().saturating_sub(KEPT));
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => return true,
            }
        }
        true
    };
    let fd = errors.as_raw_fd();
    // SAFETY: our descriptor; no argument but the flags.
    let queue = unsafe {
        fcntl(fd, F_SETFL, O_NONBLOCK);
        kqueue()
    };
    // (None: the application has as many descriptors as it may.)
    // SAFETY: a queue made here, closed once.
    let _closed = (queue >= 0).then(|| unsafe { <std::os::fd::OwnedFd as std::os::fd::FromRawFd>::from_raw_fd(queue) });
    let change = |ident: usize, filter: i16, flags: u16, fflags: u32| {
        let change = KEvent { ident, filter, flags, fflags, data: 0, udata: std::ptr::null_mut() };
        // SAFETY: one change, no event asked for.
        unsafe { kevent(queue, &change, 1, std::ptr::null_mut(), 0, std::ptr::null()) == 0 }
    };
    // (Refused for a process that is over already, or without a queue: `waitid` waits then, and nobody reads meanwhile.)
    if change(pid as usize, PROCESS, ADD, EXIT) && change(fd as usize, READ, ADD, 0) {
        if let Some(folder) = &fonts.open {
            change(folder.as_raw_fd() as usize, VNODE, ADD | CLEAR, WRITTEN);
        }
        let mut weight = Weight::of(pid);
        loop {
            let mut event = KEvent { ident: 0, filter: 0, flags: 0, fflags: 0, data: 0, udata: std::ptr::null_mut() };
            // (A timespec: seconds and nanoseconds.)
            let next = fonts.next.map_or(weight.next, |next| next.min(weight.next));
            let limit = [next.as_secs() as i64, i64::from(next.subsec_nanos())];
            let limit = limit.as_ptr().cast();
            // SAFETY: room for one event; the limit lives until the end of the call.
            let got = unsafe { kevent(queue, std::ptr::null(), 0, &mut event, 1, limit) };
            if got < 0 && std::io::Error::last_os_error().kind() == ErrorKind::Interrupted {
                continue;
            }
            if got < 0 || event.filter == PROCESS {
                break;
            }
            if let Some(why) = weight.look() {
                end(why);
            }
            if event.filter == VNODE || got == 0 && fonts.next.is_some() {
                if let Some(why) = fonts.look() {
                    end(why);
                }
            } else if event.filter == READ && !take(errors) {
                change(fd as usize, READ, DELETE, 0);
            }
        }
    }
    take(errors);
    words
}

#[cfg(test)]
mod tests {
    use lilyframe_host::json::{self, Json};

    use super::*;

    #[test]
    fn a_kit_is_whole_or_says_what_it_lacks() {
        let folder = std::env::temp_dir().join(format!("lilyframe-kit-{}", std::process::id()));
        let (web, bridge) = (folder.join("web"), folder.join("bridge.dylib"));
        std::fs::create_dir_all(&web).unwrap();
        let find = || Kit::find(None, Some(&folder.join("library.dylib")), &bridge);
        assert!(find().unwrap_err().contains("froglight"));
        std::fs::write(web.join("froglight"), "").unwrap();
        assert!(find().unwrap_err().contains("not a program"));
        std::fs::set_permissions(web.join("froglight"), std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(find().unwrap_err().contains("Engine.dylib"));
        std::fs::write(web.join("Engine.dylib"), "").unwrap();
        assert!(find().unwrap_err().contains("bridge.dylib"));
        std::fs::write(&bridge, "").unwrap();
        assert!(find().unwrap_err().contains("Engine.dylib is not a library"));
        // (The folder named goes before the one beside the library.)
        assert!(
            Kit::find(Some(&folder.join("none")), Some(&folder.join("library.dylib")), &bridge).unwrap_err().contains("none")
        );
        // froglight as a link out of the folder: the wall lets one name be started, and that is not it.
        std::fs::rename(web.join("froglight"), folder.join("elsewhere")).unwrap();
        std::os::unix::fs::symlink(folder.join("elsewhere"), web.join("froglight")).unwrap();
        assert!(find().unwrap_err().contains("in its own folder"));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// A folder that goes with its place, and a kit whose froglight is this program.
    fn a_place_and_a_kit(name: &str) -> (Place, Kit) {
        struct Gone(PathBuf);
        impl Drop for Gone {
            fn drop(&mut self) {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
        let folder = std::env::temp_dir().join(format!("lilyframe-{name}-{}", std::process::id()));
        std::fs::create_dir(&folder).unwrap();
        let place = Place::new(&folder, Box::new(Gone(folder.clone()))).unwrap();
        let read = place.real().join("kit");
        std::fs::create_dir(&read).unwrap();
        let kit = Kit { program: read.join("froglight"), read, engine: None, bridge: place.real().join("bridge") };
        (place, kit)
    }

    #[test]
    fn the_wall_lets_the_engine_make_fonts_and_nothing_else() {
        let (place, kit) = a_place_and_a_kit("wall");
        std::fs::copy(std::env::current_exe().unwrap(), &kit.program).unwrap();
        std::fs::write(place.given().join("page"), "given").unwrap();
        std::fs::write(place.real().join("private"), "").unwrap();
        let there = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let args = walled(&kit, &place, "com.example.none");
        let run = std::process::Command::new(SANDBOX)
            .args(args[1..].iter().map(|a| std::ffi::OsStr::from_bytes(a)))
            .args(["--exact", "--ignored", "--nocapture", "web::host::tests::behind_the_wall"])
            .env("LILYFRAME_WALL_TEST", place.real())
            .env("LILYFRAME_WALL_PORT", there.local_addr().unwrap().port().to_string())
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&run.stdout);
        assert!(run.status.success() && said.contains("as the wall says"), "{said}{}", String::from_utf8_lossy(&run.stderr));
        assert_eq!(std::fs::read(place.made_fonts().join("made.ttf")).unwrap(), b"a font");
        assert_eq!(std::fs::read_dir(place.made_fonts()).unwrap().count(), 1);
    }

    #[test]
    #[ignore = "started by the test above, behind the wall"]
    fn behind_the_wall() {
        use std::os::unix::fs::symlink;
        let Some(place) = std::env::var_os("LILYFRAME_WALL_TEST").map(PathBuf::from) else { return };
        let refused = |what: &str, done: std::io::Result<()>| {
            assert_eq!(done.expect_err(what).kind(), ErrorKind::PermissionDenied, "{what}");
        };
        let (fonts, given, kit) = (place.join("f/.fonts"), place.join("r"), place.join("kit"));
        // As the engine does it: beside, then in its place.
        std::fs::create_dir_all(&fonts).unwrap();
        std::fs::write(fonts.join("made.tmp"), "a font").unwrap();
        std::fs::rename(fonts.join("made.tmp"), fonts.join("made.ttf")).unwrap();
        assert_eq!(std::fs::read(fonts.join("made.ttf")).unwrap(), b"a font");
        std::fs::write(fonts.join("gone"), "").unwrap();
        std::fs::remove_file(fonts.join("gone")).unwrap();
        // No folder there, and nothing that leads out: a link to a program of the kit would let it be written.
        refused("a folder", std::fs::create_dir(fonts.join("d")));
        refused("a link", symlink("/etc", fonts.join("l")));
        refused("a second name", std::fs::hard_link(kit.join("froglight"), fonts.join("h")));
        refused("a socket", UnixListener::bind(fonts.join("s")).map(|_| ()));
        refused("room of the disk without a byte written", reserve(&fonts.join("made.ttf"), 1 << 20));
        refused("a file taken away", std::fs::rename(given.join("page"), fonts.join("page")));
        refused("a file put elsewhere", std::fs::rename(fonts.join("made.ttf"), given.join("made.ttf")));
        for elsewhere in [&place, &place.join("f"), &place.join("o"), &given, &kit, &std::env::temp_dir(), Path::new("/tmp")] {
            refused(&elsewhere.display().to_string(), std::fs::write(elsewhere.join("lilyframe-wall-test"), ""));
        }
        assert_eq!(std::fs::read(given.join("page")).unwrap(), b"given");
        refused("a file of the user's", std::fs::read(place.join("private")).map(|_| ()));
        refused("the user's folder", std::fs::read_dir(std::env::var_os("HOME").unwrap()).map(|_| ()));
        refused("a program", std::process::Command::new("/bin/echo").status().map(|_| ()));
        let port = std::env::var("LILYFRAME_WALL_PORT").unwrap().parse::<u16>().unwrap();
        refused("this machine", std::net::TcpStream::connect(("127.0.0.1", port)).map(|_| ()));
        refused("a server", std::net::TcpListener::bind("127.0.0.1:0").map(|_| ()));
        println!("as the wall says");
    }

    /// Room on the disk after a file's end, which its length does not say.
    fn reserve(file: &Path, bytes: i64) -> std::io::Result<()> {
        const F_PREALLOCATE: i32 = 42;
        /// Its flags (all of it), from where (its end), an offset, a length, and what was given.
        #[repr(C)]
        struct Store(u32, i32, i64, i64, i64);
        let mut store = Store(4, 3, 0, bytes, 0);
        let file = std::fs::OpenOptions::new().write(true).open(file)?;
        // SAFETY: our descriptor, and what this request reads and writes, whole.
        let done = unsafe { fcntl(file.as_raw_fd(), F_PREALLOCATE, &raw mut store) };
        if done == 0 { Ok(()) } else { Err(std::io::Error::last_os_error()) }
    }

    #[test]
    fn a_process_that_takes_too_much_memory_is_seen() {
        let me = std::process::id() as i32;
        let (worked, held, _) = Weight::read(me).unwrap();
        assert!(worked > 0 && held > 1 << 20, "{worked} {held}");
        let mut weight = Weight { next: Duration::ZERO, ..Weight::of(me) };
        let more = vec![1u8; Weight::MOST as usize + (16 << 20)];
        assert!(weight.look().is_some_and(|why| why.contains("more memory")), "{}", more.len());
        // Not looked at again at once; and nothing is said of a process that is over.
        assert!(weight.look().is_none() && weight.next == Weight::SOON);
        assert!(Weight { next: Duration::ZERO, ..Weight::of(i32::MAX) }.look().is_none());
    }

    #[test]
    fn too_many_fonts_are_seen() {
        let (place, _) = a_place_and_a_kit("fonts");
        let mut fonts = Fonts::of(&place);
        assert_eq!((fonts.look(), fonts.next), (None, None));
        // (Of a size and no blocks: nothing is written.)
        let sized = |name: &str, size| std::fs::File::create(place.made_fonts().join(name)).unwrap().set_len(size).unwrap();
        sized("a", 1 << 20);
        assert_eq!((fonts.look(), fonts.next), (None, Some(Fonts::SOON)));
        for _ in 0..8 {
            assert_eq!(fonts.look(), None);
        }
        assert_eq!(fonts.next, Some(Fonts::LATE));
        sized("a", Fonts::MOST + 1);
        assert!(fonts.look().unwrap().contains("256 MB in 1 files"));
        assert_eq!(fonts.next, Some(Fonts::SOON));
        std::fs::remove_file(place.made_fonts().join("a")).unwrap();
        assert_eq!((fonts.look(), fonts.next), (None, None));
        // Room taken that the file's length does not say.
        sized("b", 0);
        reserve(&place.made_fonts().join("b"), 1 << 20).unwrap();
        fonts.look();
        assert!(fonts.held >= 1 << 20);
        std::fs::remove_file(place.made_fonts().join("b")).unwrap();
        for i in 0..=Fonts::MOST_FILES {
            sized(&i.to_string(), 0);
        }
        assert!(fonts.look().unwrap().contains("0 MB in 4097 files"));
    }

    #[test]
    fn how_a_process_ended_is_said_in_one_line() {
        assert_eq!(ended(Some(0x0100), b""), "the page's process ended (code 1)");
        assert_eq!(ended(Some(11), b"a\n\nb\x1b[31m\nc\nd\n"), "the page's process ended (signal 11): b[31m | c | d");
        assert_eq!(ended(Some(9), b"noise"), "the page's process was killed, or closed its link");
        assert!(ended(None, &[b'x'; 5000]).len() < 400);
    }

    #[test]
    fn init_is_one_object() {
        let window =
            Window { width: 3, height: 2, scale: 1.0, visible: true, focused: true, dark: true, transparent: false, hz: 60.0, surfaces: false };
        for (document, network) in [("", false), ("\"network\":true,\"url\":\"https://a.example/\"", true)] {
            let init = json::parse(&init_text(&window, document)).expect("JSON");
            assert_eq!(init.get("network").and_then(Json::boolean).unwrap_or(false), network);
            assert_eq!(init.get("colorScheme").and_then(Json::str), Some("dark"));
        }
    }
}
