//! A view as every thread sees it: what the application asks of the page (commands), what the page tells (events), its
//! pictures, the wake, and who runs it: the application's own thread (`update`) or one of the library's (`LFE_VIEW_THREADED`).
//!
//! The page itself lives in a `Runner` (page.rs) that never leaves its thread. Everything here is under one lock, held for
//! the time of a copy at most: a call of the application never waits for a page's scripts or layout.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, RwLock, TryLockError, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::bound::Bound;
use crate::describe::Description;
use crate::error::{Answer, Failure, Status, panic_text};
use crate::own::{Kind, Own};
use crate::page::{Next, Runner};
use crate::picture::{Format, Gallery};

/// The most views at once, commands and bytes of them waiting for a page, events and bytes of them for the application.
pub const MAX_VIEWS: usize = 256;
const MAX_COMMANDS: usize = 4096;
const MAX_COMMAND_BYTES: usize = 128 << 20;
const MAX_EVENTS: usize = 4096;
const MAX_EVENT_BYTES: usize = 32 << 20;
/// The stack of a page's own thread: what the engine asks for its deepest pages (lilyframe_host.h).
const PAGE_STACK: usize = 64 << 20;
/// The least stack left for a page the application runs: what the deepest page the engine takes needs, and some (a thread of
/// 1 MiB has as much).
const LEAST_STACK: usize = 832 << 10;
/// The same with scripts that are not the application's: they may use half of it, then ask for a layout (a thread of 2 MiB).
const LEAST_STACK_SCRIPTS: usize = 1792 << 10;
/// How long an update waits for another view's page: a frame of the application's is not kept longer.
const PATIENCE: Duration = Duration::from_millis(2);

pub const GRANT_NETWORK: u32 = 1;
pub const GRANT_CLIPBOARD_WRITE: u32 = 2;
pub const GRANT_STORAGE: u32 = 4;
pub const GRANT_NATIVE_LOGIC: u32 = 8;
pub const GRANTS: u32 = GRANT_NETWORK | GRANT_CLIPBOARD_WRITE | GRANT_STORAGE | GRANT_NATIVE_LOGIC;

#[derive(Debug, Clone)]
pub struct Options {
    pub threaded: bool,
    pub transparent: bool,
    pub scripts: bool,
    pub dark: bool,
    pub format: Format,
    pub grants: u32,
    pub max_fps: u32,
    pub draw_threads: usize,
    /// The files of a page of the application's own are watched, and the page loaded again when they change.
    pub watch: bool,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    Folder {
        folder: String,
        page: String,
    },
    Html(String),
    /// A page of the application's own, bound to it: built first when it is Froglet's and its files changed.
    Own(Arc<Own>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerAt {
    Move,
    Down,
    Up,
    Leave,
}

/// What the application asks of the page, in order.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// `epoch`: which load it is (`Bound::epoch`).
    Load {
        source: Source,
        epoch: u64,
    },
    /// A value of the page's, in JSON.
    Set {
        name: String,
        value: String,
    },
    /// A message to the page's bridge: its channel, and its payload in JSON.
    Tell(&'static str, String),
    Resize {
        width: u32,
        height: u32,
        scale: f32,
    },
    Focus(bool),
    Visible(bool),
    Dark(bool),
    Pointer {
        at: PointerAt,
        x: f32,
        y: f32,
        button: u32,
        mods: i32,
    },
    /// `dx`, `dy`: positive towards the page's right and end, in notches or in CSS pixels.
    Wheel {
        x: f32,
        y: f32,
        dx: f32,
        dy: f32,
        pixels: bool,
        mods: i32,
    },
    Key {
        action: i32,
        key: i32,
        mods: i32,
        text: String,
    },
    Text(String),
    /// `from`, `count`: the selection in it, in UTF-16 units.
    Compose {
        text: String,
        from: u32,
        count: u32,
    },
    Clipboard(String),
    Post(String),
}

impl Command {
    fn opens_a_page(&self) -> bool {
        matches!(self, Command::Load { source, .. } if !matches!(source, Source::Own(own) if own.kind == Kind::Script))
    }

    fn bytes(&self) -> usize {
        match self {
            Command::Load { source: Source::Folder { folder, page }, .. } => folder.len() + page.len(),
            Command::Load { source: Source::Html(t), .. }
            | Command::Text(t)
            | Command::Clipboard(t)
            | Command::Post(t)
            | Command::Tell(_, t) => t.len(),
            Command::Set { name, value } => name.len() + value.len(),
            Command::Key { text, .. } | Command::Compose { text, .. } => text.len(),
            _ => 0,
        }
    }

    /// Takes the next command into this one, the last waiting: a pointer's moves, a wheel's turns and a window's sizes
    /// come faster than a page draws.
    fn takes(&mut self, next: &Command) -> bool {
        match (self, next) {
            (
                Command::Pointer { at: PointerAt::Move, x, y, mods, .. },
                Command::Pointer { at: PointerAt::Move, x: x2, y: y2, mods: m2, .. },
            ) if *mods == *m2 => {
                (*x, *y) = (*x2, *y2);
                true
            }
            (
                Command::Wheel { x, y, dx, dy, pixels: true, mods },
                Command::Wheel { x: x2, y: y2, dx: dx2, dy: dy2, pixels: true, mods: m2 },
            ) if (*x, *y, *mods) == (*x2, *y2, *m2) => {
                *dx += dx2;
                *dy += dy2;
                true
            }
            (Command::Resize { width, height, scale }, Command::Resize { width: w2, height: h2, scale: s2 }) => {
                (*width, *height, *scale) = (*w2, *h2, *s2);
                true
            }
            _ => false,
        }
    }
}

/// The header's LFE_EVENT_*.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum EventKind {
    Frame = 1,
    Loaded = 2,
    LoadFailed = 3,
    Title = 4,
    Cursor = 5,
    Message = 6,
    Navigate = 7,
    Open = 8,
    Clipboard = 9,
    Caret = 10,
    Console = 11,
    Dead = 12,
    Value = 13,
    Called = 14,
    Returned = 15,
    Diagnostic = 16,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub kind: EventKind,
    pub value: i32,
    /// x, y, width, height.
    pub place: [f32; 4],
    pub text: String,
}

impl Event {
    pub fn text(kind: EventKind, text: impl Into<String>) -> Event {
        Event { kind, value: 0, place: [0.0; 4], text: text.into() }
    }

    pub fn value(kind: EventKind, value: i32) -> Event {
        Event { kind, value, place: [0.0; 4], text: String::new() }
    }
}

/// How far the page is with what was asked of it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Progress {
    /// How many loads the application asked for, and how many of them are answered.
    pub asked: u64,
    pub answered: u64,
    /// All commands applied, a picture drawn, and nothing about to change it.
    pub idle: bool,
}

pub struct State {
    commands: VecDeque<Command>,
    command_bytes: usize,
    events: VecDeque<Event>,
    event_bytes: usize,
    events_lost: bool,
    pub gallery: Gallery,
    /// The page draws in a picture of its own (`Shared::lend`).
    apart: bool,
    pub progress: Progress,
    /// Why the last load failed; None when it did not.
    pub failed: Option<String>,
    /// Why the page ended for good.
    pub dead: Option<String>,
    /// News for the page from a thread of the engine's (a worker's message).
    news: bool,
    quit: bool,
    /// What is asked waits for a page being built.
    holding: bool,
    /// How many threads stand waiting for the answer of a call.
    answers: usize,
    /// Files of the page's changed (watch.rs).
    pub edited: bool,
    /// Pages that are not the application's own run their scripts here.
    pub others: bool,
    /// Messages the page's thread has taken and its scripts have not.
    pub kept: usize,
    pub bound: Bound,
}

impl State {
    pub fn queue(&mut self, command: Command) -> Answer {
        if let Some(why) = &self.dead {
            return Err(Failure::new(Status::Panic, format!("the page has ended: {why}")));
        }
        let bytes = command.bytes();
        if self.commands.len() + self.kept >= MAX_COMMANDS || self.command_bytes + bytes > MAX_COMMAND_BYTES {
            return Err(Failure::new(
                Status::TooMany,
                "too much is waiting for the page: it is not updated, or it does not answer",
            ));
        }
        self.progress.idle = false;
        if let Command::Set { name, value } = &command {
            // (Among the values set since anything else was asked, one of each name goes.)
            let mut last = self
                .commands
                .iter_mut()
                .rev()
                .map_while(|c| if let Command::Set { name, value } = c { Some((name, value)) } else { None });
            if let Some((_, waiting)) = last.find(|(n, _)| *n == name) {
                let before = std::mem::replace(waiting, value.clone()).len();
                self.command_bytes = self.command_bytes + value.len() - before;
                return Ok(());
            }
        }
        if !self.commands.back_mut().is_some_and(|last| last.takes(&command)) {
            self.command_bytes += bytes;
            self.commands.push_back(command);
        }
        Ok(())
    }

    /// Whether something is asked of the page.
    pub fn asked(&self) -> bool {
        !self.commands.is_empty()
    }

    /// Whether the application set the value `name` and the page does not have it yet.
    pub fn sets(&self, name: &str) -> bool {
        self.commands.iter().any(|c| matches!(c, Command::Set { name: n, .. } if n == name))
    }

    /// Takes away the events that say nothing any more.
    pub fn forget(&mut self, gone: impl Fn(&Event) -> bool) {
        let bytes = &mut self.event_bytes;
        self.events.retain(|e| {
            let stays = !gone(e);
            if !stays {
                *bytes -= e.text.len();
            }
            stays
        });
    }

    /// Tells the application, in order; what would only repeat is told once, by its last value.
    pub fn tell(&mut self, event: Event) {
        let latest_only = matches!(event.kind, EventKind::Frame | EventKind::Title | EventKind::Cursor | EventKind::Caret);
        if latest_only && let Some(at) = self.events.iter().position(|e| e.kind == event.kind) {
            if event.kind == EventKind::Frame {
                self.events[at] = event;
                return;
            }
            self.event_bytes -= self.events[at].text.len();
            self.events.remove(at);
        }
        if event.kind == EventKind::Value {
            // (A value told and not taken yet is told by its last one.)
            let name = event.text.split('=').next().unwrap_or_default().to_owned() + "=";
            self.forget(|e| e.kind == EventKind::Value && e.text.starts_with(&name));
        }
        let full = self.events.len() >= MAX_EVENTS || self.event_bytes + event.text.len() > MAX_EVENT_BYTES;
        // (An application that never polls: the page's own chatter is lost, not what happened to it.)
        if full
            && matches!(
                event.kind,
                EventKind::Message
                    | EventKind::Console
                    | EventKind::Open
                    | EventKind::Navigate
                    | EventKind::Called
                    | EventKind::Value
            )
        {
            if !std::mem::replace(&mut self.events_lost, true) {
                let said = Event {
                    value: 2,
                    ..Event::text(EventKind::Console, "lilyframe: events are lost, the application does not take them")
                };
                self.event_bytes += said.text.len();
                self.events.push_back(said);
            }
            return;
        }
        self.event_bytes += event.text.len();
        self.events.push_back(event);
    }

    /// Whether the application has something to take.
    fn has_news(&self) -> bool {
        !self.events.is_empty()
    }
}

// ---- The wake. ----

pub type WakeFn = unsafe extern "C" fn(*mut c_void, u64);

/// The front picture while its page draws in it. Dropped by a fault in the drawing, the picture is lost.
pub struct Lent<'v>(&'v Shared);

impl Lent<'_> {
    pub fn back(self, canvas: Arc<Vec<u32>>, size: (u32, u32), scale: f32, dirty: &[crate::picture::Rect]) {
        self.0.state().gallery.take_back(canvas, size, scale, dirty);
    }
}

impl Drop for Lent<'_> {
    fn drop(&mut self) {
        let mut s = self.0.state();
        if s.gallery.is_lent() {
            s.gallery.lose();
        }
        drop(s);
        self.0.changed.notify_all();
    }
}

struct Wake {
    call: Option<WakeFn>,
    context: usize,
    /// Called, and nothing taken since.
    told: AtomicBool,
    /// Asked for again from inside itself.
    again: AtomicBool,
    /// Held while it runs; true once the view has ended.
    gate: Mutex<bool>,
}

thread_local! {
    /// The views whose wake is running on this thread.
    static RINGING: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
    /// Dropped with the thread.
    static ALIVE: Arc<()> = Arc::new(());
    /// The thread's number (nothing to drop: read also while the thread ends, where `std::thread::current` panics).
    static ME: Cell<u64> = const { Cell::new(0) };
}

fn this_thread() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    ME.with(|me| {
        if me.get() == 0 {
            me.set(NEXT.fetch_add(1, Ordering::Relaxed));
        }
        me.get()
    })
}

/// What may not be done from inside a wake: it would wait for itself.
pub fn not_from_wake() -> Answer {
    if crate::bound::inside_a_call() {
        return Err(Failure::new(Status::Busy, "called from inside a function a page is calling: the page's turn is not over"));
    }
    // (A thread whose own values are gone, at its end or the program's, is in no wake.)
    if RINGING.try_with(|r| r.borrow().is_empty()).unwrap_or(true) {
        return Ok(());
    }
    Err(Failure::new(Status::Busy, "called from inside a wake callback: it may only tell the application's own loop"))
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What Apple's objects leave to the thread's pool while this is there goes with it, on any thread.
struct Pool {
    #[cfg(target_os = "macos")]
    _pool: crate::surface::Drain,
}

impl Pool {
    fn new() -> Pool {
        Pool {
            #[cfg(target_os = "macos")]
            _pool: crate::surface::Drain::new(),
        }
    }
}

// ---- The view. ----

pub struct Shared {
    pub id: u64,
    pub options: Options,
    state: Mutex<State>,
    /// Commands, news or the end, for the page's own thread; progress, for `wait`.
    changed: Condvar,
    wake: Wake,
    driven: Mutex<Driven>,
    thread: Mutex<Option<JoinHandle<()>>>,
    /// The view is being destroyed: its page's scripts are not called any more.
    pub ending: Arc<AtomicBool>,
    /// Held while a function of the application's runs, called by the page.
    pub calling: Mutex<()>,
}

/// What an update did.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Updated {
    /// There is a new picture.
    pub drawn: bool,
    /// How long until the page wants its next turn; None when only a command or a wake gives it one.
    pub wait: Option<Duration>,
}

/// A page the application runs: it belongs to the thread of its first update.
#[derive(Default)]
struct Driven {
    /// That thread, and whether it is there still.
    home: Option<(u64, Weak<()>)>,
    runner: Option<Box<Runner>>,
}

impl Driven {
    /// Whether this is the page's thread, with all it had.
    fn is_home(&self) -> bool {
        self.home.as_ref().is_none_or(|(t, alive)| *t == this_thread() && alive.strong_count() > 0)
    }
}

// SAFETY: a runner is used and dropped on its home thread alone (`Shared::at_home` checks it at each entry), and forgotten,
// never dropped, by any other.
unsafe impl Send for Driven {}

impl Drop for Driven {
    fn drop(&mut self) {
        if !self.is_home() {
            std::mem::forget(self.runner.take());
        }
    }
}

static VIEWS: RwLock<Option<HashMap<u64, Arc<Shared>>>> = RwLock::new(None);
static NEXT_VIEW: AtomicU64 = AtomicU64::new(1);

pub fn find(id: u64) -> Answer<Arc<Shared>> {
    let views = VIEWS.read().unwrap_or_else(PoisonError::into_inner);
    views
        .as_ref()
        .and_then(|v| v.get(&id))
        .cloned()
        .ok_or_else(|| Failure::new(Status::InvalidView, format!("no view has the number {id}")))
}

pub fn count() -> usize {
    VIEWS.read().unwrap_or_else(PoisonError::into_inner).as_ref().map_or(0, HashMap::len)
}

/// News for the pages from a thread of the engine's own (a worker's message, a program's output): each view runs a turn.
pub fn wake_all() {
    let views: Vec<Arc<Shared>> = {
        let views = VIEWS.read().unwrap_or_else(PoisonError::into_inner);
        views.iter().flat_map(|v| v.values().cloned()).collect()
    };
    for v in views {
        v.news();
    }
}

pub fn create(options: Options, call: Option<WakeFn>, context: *mut c_void) -> Answer<u64> {
    let mut views = VIEWS.write().unwrap_or_else(PoisonError::into_inner);
    let views = views.get_or_insert_default();
    if views.len() >= MAX_VIEWS {
        return Err(Failure::new(Status::TooMany, format!("{MAX_VIEWS} views are open already")));
    }
    let id = NEXT_VIEW.fetch_add(1, Ordering::Relaxed);
    let shared = Arc::new(Shared {
        id,
        state: Mutex::new(State {
            commands: VecDeque::new(),
            command_bytes: 0,
            events: VecDeque::new(),
            event_bytes: 0,
            events_lost: false,
            gallery: Gallery::new(options.format),
            apart: false,
            progress: Progress { idle: true, ..Progress::default() },
            failed: None,
            dead: None,
            news: false,
            quit: false,
            holding: false,
            answers: 0,
            edited: false,
            others: false,
            kept: 0,
            bound: Bound::default(),
        }),
        changed: Condvar::new(),
        wake: Wake {
            call,
            context: context as usize,
            told: AtomicBool::new(false),
            again: AtomicBool::new(false),
            gate: Mutex::new(false),
        },
        driven: Mutex::new(Driven::default()),
        thread: Mutex::new(None),
        ending: Arc::default(),
        calling: Mutex::new(()),
        options,
    });
    if shared.options.threaded {
        let own = shared.clone();
        let thread =
            std::thread::Builder::new().name(format!("lilyframe page {id}")).stack_size(PAGE_STACK).spawn(move || own.live());
        match thread {
            Ok(t) => *lock(&shared.thread) = Some(t),
            Err(e) => return Err(Failure::new(Status::TooMany, format!("no thread for the page: {e}"))),
        }
    }
    views.insert(id, shared);
    Ok(id)
}

/// Ends a view: its page, its pictures (but those held), its wake.
pub fn destroy(id: u64) -> Answer {
    not_from_wake()?;
    let shared = find(id)?;
    let _pool = Pool::new();
    if shared.options.threaded {
        remove(id)?;
        shared.ending.store(true, Ordering::Relaxed);
        lock(&shared.state).quit = true;
        shared.changed.notify_all();
        let thread = lock(&shared.thread).take();
        if let Some(t) = thread {
            // (The page's thread caught its own faults.)
            let _ = t.join();
        }
    } else {
        let mut driven = shared.at_home(true)?;
        remove(id)?;
        if let Some(runner) = driven.runner.take() {
            if !driven.is_home() {
                // (Its thread is gone, or going, with what the page kept there: nothing of it may be touched from here.)
                std::mem::forget(runner);
                crate::library::remove_folders(id);
                crate::watch::set(id, Vec::new());
            } else {
                let _ = catch_unwind(AssertUnwindSafe(|| runner.end()));
            }
        }
    }
    // Once the gate is passed, the wake is not running, and it finds the view ended from then on.
    *lock(&shared.wake.gate) = true;
    Ok(())
}

fn remove(id: u64) -> Answer {
    let gone = VIEWS.write().unwrap_or_else(PoisonError::into_inner).as_mut().and_then(|v| v.remove(&id));
    gone.map(|_| ()).ok_or_else(|| Failure::new(Status::InvalidView, format!("no view has the number {id}")))
}

impl Shared {
    pub fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.state)
    }

    /// Tells the application that there is something for it: once until it takes something. Never under a lock of ours.
    pub fn ring(&self) {
        let Some(call) = self.wake.call else { return };
        if self.wake.told.swap(true, Ordering::SeqCst) {
            return;
        }
        if RINGING.try_with(|r| r.borrow().contains(&self.id)).unwrap_or(false) {
            self.wake.again.store(true, Ordering::SeqCst);
            return;
        }
        let _ = RINGING.try_with(|r| r.borrow_mut().push(self.id));
        loop {
            let ended = lock(&self.wake.gate);
            if !*ended {
                // SAFETY: the application's function and its context, which it keeps until the view is destroyed; the gate
                // held here is what `destroy` waits for.
                unsafe { call(self.wake.context as *mut c_void, self.id) };
            }
            drop(ended);
            if !self.wake.again.swap(false, Ordering::SeqCst) {
                break;
            }
        }
        let _ = RINGING.try_with(|r| r.borrow_mut().pop());
    }

    /// The application is here to take what there is: the next news rings again.
    pub fn heard(&self) {
        self.wake.told.store(false, Ordering::SeqCst);
    }

    /// Asks something of the page, for its next turn.
    pub fn send(&self, command: Command) -> Answer {
        self.state().queue(command)?;
        self.nudge();
        Ok(())
    }

    /// The page has something to do: its thread, or the application that runs it, is told. Never under a lock of ours.
    pub fn nudge(&self) {
        if self.options.threaded {
            self.changed.notify_all();
        } else {
            self.ring();
        }
    }

    /// Asks for a page, in the place of the one there: what was shared with that one is forgotten from now on.
    /// `description`: what it is known to give, when it is known already.
    pub fn load(&self, source: Source, description: Option<Arc<Description>>) -> Answer {
        {
            let mut s = self.state();
            let epoch = s.progress.asked + 1;
            let others = self.options.scripts && !matches!(source, Source::Own(_));
            let froglet = matches!(&source, Source::Own(own) if own.kind != Kind::Html);
            s.queue(Command::Load { source, epoch })?;
            s.others |= others;
            s.progress.asked = epoch;
            s.bound.renew(epoch, froglet, description);
        }
        self.nudge();
        Ok(())
    }

    /// News for the page from another thread: it runs a turn.
    pub fn news(&self) {
        self.state().news = true;
        self.nudge();
    }

    /// Whether something is asked of the page (nothing is while it `waits` for another to be built), and whether that takes
    /// the engine: a page to open, now when a `script` is there, which has what comes before.
    pub fn asks(&self, waits: bool, script: bool) -> (bool, bool) {
        let s = self.state();
        let page = !waits && s.commands.iter().take(if script { 1 } else { usize::MAX }).any(Command::opens_a_page);
        (!waits && !s.commands.is_empty() || s.edited, page)
    }

    /// The state, for who reads a picture: where the page draws in the front one, once it is whole. That happens once: an
    /// application that reads on one thread while it updates on another has its page draw apart from then on.
    pub fn pictures(&self) -> MutexGuard<'_, State> {
        let mut s = self.state();
        while s.gallery.is_lent() {
            s.apart = true;
            s = self.changed.wait(s).unwrap_or_else(PoisonError::into_inner);
        }
        s
    }

    /// The front picture, for the page to draw in: not where another thread reads (`pictures`), as with LFE_VIEW_THREADED.
    /// There the page draws apart and what it changed is copied: the application's thread does not wait for a drawing.
    pub fn lend(&self) -> Option<Lent<'_>> {
        let mut s = self.state();
        if self.options.threaded || s.apart || !s.gallery.takes_canvas() {
            return None;
        }
        s.gallery.lend();
        Some(Lent(self))
    }

    /// A turn begins: it looks for what there is, whoever told of it.
    pub fn look(&self) {
        self.state().news = false;
    }

    /// The page's turn: what was asked since the last one, and whether files of the page's changed. Nothing is taken while
    /// the page `waits`, and only what comes before a page when the engine is not at hand (`alone`).
    pub fn take_commands(&self, waits: bool, alone: bool) -> (VecDeque<Command>, bool) {
        let mut s = self.state();
        s.news = false;
        let edited = std::mem::take(&mut s.edited);
        if waits {
            return (VecDeque::new(), edited);
        }
        s.holding = false;
        let count = if alone { s.commands.iter().position(Command::opens_a_page) } else { None };
        let rest = count.map(|at| s.commands.split_off(at)).unwrap_or_default();
        let taken = std::mem::replace(&mut s.commands, rest);
        s.command_bytes = s.commands.iter().map(Command::bytes).sum();
        if !taken.is_empty() {
            s.progress.idle = false;
        }
        (taken, edited)
    }

    /// Gives back what is left of the commands taken, first in the line again. `holding`: until a page is built.
    pub fn give_back(&self, mut commands: VecDeque<Command>, holding: bool) {
        let mut s = self.state();
        s.command_bytes += commands.iter().map(Command::bytes).sum::<usize>();
        commands.append(&mut s.commands);
        s.commands = commands;
        s.holding = holding;
    }

    /// The oldest event, given to `f`, and gone when `f` takes it.
    pub fn poll<R>(&self, f: impl FnOnce(&Event) -> (R, bool)) -> Answer<R> {
        self.heard();
        let mut s = self.state();
        let Some(event) = s.events.front() else { return Err(Failure::nothing()) };
        let (answer, taken) = f(event);
        if taken {
            let gone = s.events.pop_front().expect("the event just seen");
            s.event_bytes -= gone.text.len();
            s.events_lost = false;
        }
        Ok(answer)
    }

    fn die(&self, why: String) {
        let mut s = self.state();
        s.tell(Event::text(EventKind::Dead, why.clone()));
        s.dead = Some(why);
        s.progress.idle = false;
    }

    /// Runs one turn, its fault kept from going further. None: the page has ended.
    fn turn(&self, runner: &mut Option<Box<Runner>>) -> Option<Next> {
        if self.state().dead.is_some() {
            return None;
        }
        let _pool = Pool::new();
        let patience = if self.options.threaded { None } else { Some(PATIENCE) };
        let turn =
            catch_unwind(AssertUnwindSafe(|| runner.get_or_insert_with(|| Box::new(Runner::new(self))).turn(self, patience)));
        match turn {
            Ok(next) => Some(next),
            Err(payload) => {
                self.die(panic_text(&*payload));
                if let Some(r) = runner.take() {
                    // (What the fault left behind is dropped once, whatever it says.)
                    let _ = catch_unwind(AssertUnwindSafe(|| r.end()));
                }
                None
            }
        }
    }

    // ---- A page the application runs. ----

    /// The page, on its own thread. `to_end`: also when that thread is gone.
    fn at_home(&self, to_end: bool) -> Answer<MutexGuard<'_, Driven>> {
        let mut driven = match self.driven.try_lock() {
            Ok(d) => d,
            Err(TryLockError::Poisoned(p)) => p.into_inner(),
            Err(TryLockError::WouldBlock) => return Err(Failure::new(Status::Busy, "the page is running already")),
        };
        match &driven.home {
            Some((_, alive)) if !driven.is_home() => {
                if !(to_end && alive.strong_count() == 0) {
                    return Err(Failure::new(
                        Status::WrongThread,
                        "the page belongs to the thread of its first lfe_view_update, and this is another",
                    ));
                }
            }
            Some(_) => {}
            None if to_end => {}
            None => {
                let alive = ALIVE
                    .try_with(Arc::downgrade)
                    .map_err(|_| Failure::new(Status::WrongThread, "this thread is ending: no page can live on it"))?;
                driven.home = Some((this_thread(), alive));
            }
        }
        Ok(driven)
    }

    /// The page's turn, on the application's thread.
    pub fn update(&self) -> Answer<Updated> {
        if self.options.threaded {
            return Err(Failure::new(Status::Unsupported, "this view runs on a thread of the library's own (LFE_VIEW_THREADED)"));
        }
        not_from_wake()?;
        let (least, asks) = if self.state().others { (LEAST_STACK_SCRIPTS, 2) } else { (LEAST_STACK, 1) };
        if let Some(left) = crate::stack::left().filter(|&l| l < least) {
            let why = format!(
                "{} KiB of this thread's stack are left; this page needs a thread of {asks} MiB, or LFE_VIEW_THREADED",
                left >> 10
            );
            return Err(Failure::new(Status::Unsupported, why));
        }
        let mut driven = self.at_home(false)?;
        self.heard();
        let before = self.state().gallery.number();
        let Some(next) = self.turn(&mut driven.runner) else {
            let why = self.state().dead.clone().unwrap_or_default();
            return Err(Failure::new(Status::Panic, format!("the page has ended: {why}")));
        };
        let drawn = self.state().gallery.number() != before;
        Ok(Updated { drawn, wait: next.wait(Instant::now()) })
    }

    /// Waits until the page is `loaded` (the loads asked for before are answered, a picture drawn) or idle.
    pub fn wait(&self, idle: bool, time: Duration) -> Answer {
        not_from_wake()?;
        let until = Instant::now() + time;
        let asked = self.state().progress.asked;
        let there = |s: &State| -> Option<Answer> {
            if s.progress.answered < asked || !s.commands.is_empty() && idle {
                return None;
            }
            if let Some(why) = &s.failed {
                return Some(Err(Failure::new(Status::LoadFailed, why.clone())));
            }
            (!idle || s.progress.idle).then_some(Ok(()))
        };
        self.until(until, "the page did not get there in the time given", |s| there(s))
    }

    /// Runs the page, or lets it run, until `there` answers.
    pub fn until<R>(
        &self,
        until: Instant,
        late: &'static str,
        mut there: impl FnMut(&mut State) -> Option<Answer<R>>,
    ) -> Answer<R> {
        not_from_wake()?;
        loop {
            let mut left = until.saturating_duration_since(Instant::now());
            if !self.options.threaded {
                let wait = self.update()?.wait.unwrap_or(Duration::from_millis(5));
                left = left.min(wait.clamp(Duration::from_micros(200), Duration::from_millis(5)));
            }
            let mut s = self.state();
            if let Some(answer) = there(&mut s) {
                return answer;
            }
            if s.quit {
                return Err(Failure::new(Status::InvalidView, "the view was destroyed meanwhile"));
            }
            if let Some(why) = &s.dead {
                return Err(Failure::new(Status::Panic, format!("the page has ended: {why}")));
            }
            if Instant::now() >= until {
                return Err(Failure::new(Status::Timeout, late));
            }
            // (Woken by the page's thread, or by news for a page run here.)
            drop(self.changed.wait_timeout(s, left).unwrap_or_else(PoisonError::into_inner));
        }
    }

    /// As `until`, for the answer of a call: a page on its own thread does not keep the call for its next picture.
    pub fn answered<R>(
        &self,
        until: Instant,
        late: &'static str,
        there: impl FnMut(&mut State) -> Option<Answer<R>>,
    ) -> Answer<R> {
        self.state().answers += 1;
        self.changed.notify_all();
        let answer = self.until(until, late, there);
        self.state().answers -= 1;
        answer
    }

    // ---- A page on its own thread. ----

    fn live(&self) {
        let mut runner = None;
        let shortest = Duration::from_secs_f64(1.0 / f64::from(self.options.max_fps));
        let mut next = Next::Never;
        let mut last = Instant::now() - shortest;
        loop {
            {
                let mut s = self.state();
                loop {
                    if s.quit {
                        break;
                    }
                    let now = Instant::now();
                    let asked = !s.commands.is_empty() && !s.holding;
                    let ready = s.dead.is_none() && (asked || s.news);
                    let wait = if ready { Some(Duration::ZERO) } else { next.wait(now) };
                    // (Not oftener than asked, whatever comes: moves and sizes wait for the next picture together. A call that
                    // somebody stands waiting for does not.)
                    let shortest = if asked && s.answers > 0 { Duration::ZERO } else { shortest };
                    let wait = wait.map(|w| w.max((last + shortest).saturating_duration_since(now)));
                    match wait {
                        Some(w) if w.is_zero() => break,
                        Some(w) => s = self.changed.wait_timeout(s, w).unwrap_or_else(PoisonError::into_inner).0,
                        None => s = self.changed.wait(s).unwrap_or_else(PoisonError::into_inner),
                    }
                }
                if s.quit {
                    break;
                }
            }
            last = Instant::now();
            next = self.turn(&mut runner).unwrap_or(Next::Never);
            self.changed.notify_all();
            if self.state().has_news() {
                self.ring();
            }
        }
        if let Some(r) = runner {
            let _ = catch_unwind(AssertUnwindSafe(|| r.end()));
        }
    }
}
