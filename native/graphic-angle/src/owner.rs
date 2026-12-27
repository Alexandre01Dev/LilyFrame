//! One ANGLE for a process, whatever the number of copies of this crate in it: a program and the libraries it loads each
//! link their own (LilyFrame's host and its JavaScript bridge; packages/graphic.angle and packages/lilyframe.webgl).
//! One copy is the owner: it holds whose turn it is, which context is current on each thread, and the display. The
//! others are handed its table before their first use (`owner` in the one, `adopt` in the other) and go through it.
//! Two copies that each held their own had two locks, two displays, and each its own idea of the current context: a
//! context of the one made current, the other's next calls went into it.
//!
//! The table is C (`Owner`, versioned): the copies may come from two builds.

use super::{Backend, Display, Error, Handle, Place};
use std::cell::{Cell, RefCell};
use std::ffi::{CStr, CString, c_char, c_void};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock, TryLockError};
use std::time::{Duration, Instant};

const VERSION: u32 = 1;

/// A context and what makes it current and flushes it: its own library's entry points, never the owner's (a context
/// may be another display's).
#[repr(C)]
#[derive(Clone, Copy)]
pub(super) struct Target {
    pub context: Handle,
    pub display: Handle,
    pub make: unsafe extern "C" fn(Handle, Handle, Handle, Handle) -> u32,
    pub flush: unsafe extern "C" fn(),
}

/// The owner's display, for a copy that adopts it. The texts are the owner's, NUL-terminated, never freed.
#[repr(C)]
struct Opened {
    display: Handle,
    config: Handle,
    platform: i32,
    device: i32,
    major: u32,
    egl: *const c_char,
    gles: *const c_char,
    version: *const c_char,
    /// Why there is none (the rest is then nothing); NULL when there is one.
    error: *const c_char,
}

#[repr(C)]
pub struct Owner {
    version: u32,
    /// The table's bytes, checked with the version: a longer one of a later build is taken as this one.
    size: u32,
    take_turn: unsafe extern "C" fn(microseconds: u64) -> u32,
    end_call: unsafe extern "C" fn(),
    release_turn: unsafe extern "C" fn(),
    current: unsafe extern "C" fn() -> Handle,
    make_current: unsafe extern "C" fn(*const Target) -> u32,
    let_go: unsafe extern "C" fn(Handle),
    display: unsafe extern "C" fn(path: *const u8, length: usize, out: *mut Opened),
    // (From here on, a table made before 2026-12-27 has nothing: `FIRST`, `whole`.)
    /// A context is about to be made: the display opened again if `rest` closed it. Its configuration, NULL without one.
    enter: unsafe extern "C" fn() -> Handle,
    /// One was let go of, or could not be made.
    leave: unsafe extern "C" fn(),
    /// The display closed when no context is left: 1.
    rest: unsafe extern "C" fn() -> u32,
    /// The display's handle now: another than at first when it was closed and opened again on another device.
    screen: unsafe extern "C" fn() -> Handle,
}

/// How long the first tables were.
const FIRST: usize = std::mem::offset_of!(Owner, enter);

static OWN: Owner = Owner {
    version: VERSION,
    size: size_of::<Owner>() as u32,
    take_turn: own_take_turn,
    end_call: own_end_call,
    release_turn: own_release_turn,
    current: own_current,
    make_current: own_make_current,
    let_go: own_let_go,
    display: own_display,
    enter: own_enter,
    leave: own_leave,
    rest: own_rest,
    screen: own_screen,
};

/// The table this copy goes by: its own from its first use, unless it was handed another before.
static OWNER: OnceLock<&'static Owner> = OnceLock::new();

pub(super) fn table() -> &'static Owner {
    OWNER.get_or_init(|| &OWN)
}

/// The table of the process's owner as this copy knows it (its own, or the one it adopted), to hand to another copy.
pub fn owner() -> *const c_void {
    std::ptr::from_ref(table()).cast()
}

/// Goes by another copy's table from now on (its `owner()`). False, nothing changed: a null pointer, another version,
/// or this copy was used before with another one (its contexts are of another display: they cannot move).
///
/// # Safety
/// `owner` is NULL or what `owner()` gave in a copy of this crate that is never unloaded.
pub unsafe fn adopt(owner: *const c_void) -> bool {
    let given = owner.cast::<Owner>();
    // SAFETY: as the caller says; the version and size come first in every version of the table.
    if given.is_null() || unsafe { (*given).version != VERSION || (*given).size < FIRST as u32 } {
        return false;
    }
    // SAFETY: as the caller says, alive for the process's life.
    let given: &'static Owner = unsafe { &*given };
    std::ptr::eq(*OWNER.get_or_init(|| given), given)
}

// What the rest of the crate calls. (SAFETY, for each: a table's functions are a copy of this crate's, below; what they
// are given is alive for the call.)

pub(super) fn take_turn(patience: Duration) -> bool {
    unsafe { (table().take_turn)(patience.as_micros().min(u64::MAX as u128) as u64) != 0 }
}
pub(super) fn end_call() {
    unsafe { (table().end_call)() }
}
pub(super) fn release_turn() {
    unsafe { (table().release_turn)() }
}
pub(super) fn current() -> Handle {
    unsafe { (table().current)() }
}
pub(super) fn make_current(target: &Target) -> bool {
    unsafe { (table().make_current)(target) != 0 }
}
pub(super) fn let_go(context: Handle) {
    unsafe { (table().let_go)(context) }
}

/// The table when it has what came after the first ones. (Read by its size, never by reference past it.)
fn whole() -> Option<&'static Owner> {
    let table = table();
    (table.size >= size_of::<Owner>() as u32).then_some(table)
}
pub(super) fn enter() -> Option<Handle> {
    let config = unsafe { (whole()?.enter)() };
    (!config.is_null()).then_some(config)
}
pub(super) fn screen() -> Option<Handle> {
    let display = unsafe { (whole()?.screen)() };
    (!display.is_null()).then_some(display)
}
pub(super) fn leave() {
    if let Some(table) = whole() {
        unsafe { (table.leave)() }
    }
}
pub(super) fn rest() -> bool {
    whole().is_some_and(|table| unsafe { (table.rest)() != 0 })
}

/// The process's display for this copy: the owner's own, or its library, display and configuration taken here with this
/// copy's entry points (the library is loaded once: the same path).
pub(super) fn shared(given: Option<&Path>) -> Result<&'static Display, &'static Error> {
    static SHARED: OnceLock<Result<Display, Error>> = OnceLock::new();
    SHARED
        .get_or_init(|| {
            let table = table();
            if !std::ptr::eq(table, &OWN) {
                return adopted(table, given);
            }
            let device = borrow();
            if !device.is_null() {
                match Display::open_lent(given, device) {
                    Ok(display) => return Ok(display),
                    Err(why) => eprintln!("graphic-angle: a device of its own, the one lent refused: {why}"),
                }
                give_back();
            }
            Display::open(given)
        })
        .as_ref()
}

fn adopted(table: &Owner, given: Option<&Path>) -> Result<Display, Error> {
    let path = given.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let nothing = std::ptr::null_mut();
    let text = std::ptr::null();
    let mut o = Opened { display: nothing, config: nothing, platform: 0, device: 0, major: 0, egl: text, gles: text, version: text, error: text };
    // SAFETY: the path's bytes and `o` are alive for the call; the texts are the owner's (`Opened`), read at once.
    unsafe {
        (table.display)(path.as_ptr(), path.len(), &mut o);
        let read = |p: *const c_char| if p.is_null() { String::new() } else { CStr::from_ptr(p).to_string_lossy().into_owned() };
        if !o.error.is_null() || o.display.is_null() {
            return Err(Error::Owner(read(o.error)));
        }
        let place = Place { egl: PathBuf::from(read(o.egl)), gles: PathBuf::from(read(o.gles)) };
        Display::of(&place, (o.display, o.config), read(o.version), Backend::of(o.platform, o.device), o.major.clamp(2, 3) as u8)
    }
}

// The owner's side.

/// The graphics device of the program's own engine, lent to ANGLE, whose contexts are then made on it and not on one of
/// ANGLE's (Windows: an ID3D11Device; the driver keeps some 80 MB of the process's memory for a second one).
#[derive(Clone, Copy)]
pub struct Lender {
    /// The device; NULL when there is none to lend now.
    pub lend: unsafe extern "C" fn() -> Handle,
    /// Before ANGLE uses it: 0 on the thread that called `set_lender`, the engine's (which takes it back by itself), 1 on
    /// another, the engine kept out until `leave(1)`.
    pub enter: unsafe extern "C" fn(i32),
    pub leave: unsafe extern "C" fn(i32),
    /// ANGLE has nothing on it any more.
    pub back: unsafe extern "C" fn(),
}

static LENDER: OnceLock<(Lender, std::thread::ThreadId)> = OnceLock::new();
/// The device the display is open on, null for one of ANGLE's own: written with the turn at ANGLE.
static LENT: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());

/// From the program that holds this table (`owner`), on its engine's thread, before the first context: ANGLE draws with
/// the device `lender` lends. False when there was one.
///
/// # Safety
/// The four functions are the engine's, never unloaded, and do what `Lender` says of them.
pub unsafe fn set_lender(lender: Lender) -> bool {
    LENDER.set((lender, std::thread::current().id())).is_ok()
}

/// Whether ANGLE's display is open on the device lent: its engine cannot let go of it.
pub fn is_lent() -> bool {
    !LENT.load(Ordering::Acquire).is_null()
}

/// With the turn: the device lent, in ANGLE's hands from now on; null when there is none.
fn borrow() -> Handle {
    let Some((lender, _)) = LENDER.get() else { return std::ptr::null_mut() };
    // SAFETY: as `set_lender`'s caller says.
    let device = unsafe { (lender.lend)() };
    LENT.store(device, Ordering::Release);
    to_guest();
    device
}

/// With the turn: nothing of ANGLE's is on the device lent any more.
fn give_back() {
    let Some((lender, _)) = LENDER.get().filter(|_| is_lent()) else { return };
    // SAFETY: as `set_lender`'s caller says.
    unsafe {
        (lender.leave)(i32::from(KEPT_OUT.replace(false)));
        (lender.back)();
    }
    LENT.store(std::ptr::null_mut(), Ordering::Release);
}

/// With the turn, before any call into ANGLE: the device lent in ANGLE's hands. (Between two calls the engine may have
/// drawn: asked each time, a call and a test when it did not.)
fn to_guest() {
    if !is_lent() {
        return;
    }
    let Some((lender, home)) = LENDER.get() else { return };
    // SAFETY: as `set_lender`'s caller says, on the thread it says.
    if AT_HOME.get().unwrap_or_else(|| {
        let at_home = std::thread::current().id() == *home;
        AT_HOME.set(Some(at_home));
        at_home
    }) {
        unsafe { (lender.enter)(0) };
    } else if !KEPT_OUT.replace(true) {
        unsafe { (lender.enter)(1) };
    }
}

/// ANGLE is used by one thread at a time in this process: Apple's build takes no lock of its own across threads, and its
/// Metal queue runs the command buffers of every context in the order they were begun, so a context's work left
/// unflushed on one thread holds back another thread's readback (two worlds drawing at once on two threads read back
/// zeros, or wait for ever: the jsbridge's page tests, run in parallel). A thread keeps its turn across calls (no lock
/// per call) and hands it over, its current context's work flushed, when another thread waits (`end_call`) or when it
/// lets ANGLE go (`release_turn`). One page thread per process, the usual case, never waits.
static TURN: Mutex<()> = Mutex::new(());
static WAITING: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    /// The context current on this thread (ANGLE's: another API's, CGL's for one, is never touched).
    static CURRENT: Cell<Option<Target>> = const { Cell::new(None) };
    /// This thread's turn at ANGLE (`take_turn`).
    static HELD: RefCell<Option<MutexGuard<'static, ()>>> = const { RefCell::new(None) };
    /// Whether this thread is the lender's, once asked; and whether it keeps the engine out of the device lent.
    static AT_HOME: Cell<Option<bool>> = const { Cell::new(None) };
    static KEPT_OUT: Cell<bool> = const { Cell::new(false) };
}

unsafe extern "C" fn own_take_turn(microseconds: u64) -> u32 {
    let taken = own_turn(microseconds);
    if taken {
        to_guest();
    }
    taken as u32
}

fn own_turn(microseconds: u64) -> bool {
    HELD.with(|h| {
        let mut h = h.borrow_mut();
        if h.is_some() {
            return true;
        }
        let first = match TURN.try_lock() {
            Ok(g) => Some(g),
            Err(TryLockError::Poisoned(e)) => Some(e.into_inner()),
            Err(TryLockError::WouldBlock) => None,
        };
        if first.is_some() {
            *h = first;
            return true;
        }
        WAITING.fetch_add(1, Ordering::SeqCst);
        let (start, patience) = (Instant::now(), Duration::from_micros(microseconds));
        let got = loop {
            match TURN.try_lock() {
                Ok(g) => break Some(g),
                Err(TryLockError::Poisoned(e)) => break Some(e.into_inner()),
                Err(TryLockError::WouldBlock) if start.elapsed() < patience => std::thread::sleep(Duration::from_micros(250)),
                Err(TryLockError::WouldBlock) => break None,
            }
        };
        WAITING.fetch_sub(1, Ordering::SeqCst);
        *h = got;
        h.is_some()
    })
}

/// One relaxed load when no one waits. (A thread that keeps the engine out of its device does so for a call only.)
unsafe extern "C" fn own_end_call() {
    if WAITING.load(Ordering::Relaxed) > 0 || KEPT_OUT.get() {
        // SAFETY: this copy's own.
        unsafe { own_release_turn() };
    }
}

unsafe extern "C" fn own_release_turn() {
    HELD.with(|h| {
        let mut h = h.borrow_mut();
        if h.is_some() {
            to_guest();
            flush_current();
            if KEPT_OUT.replace(false)
                && let Some((lender, _)) = LENDER.get()
            {
                // SAFETY: as `set_lender`'s caller says; the thread that entered.
                unsafe { (lender.leave)(1) };
            }
            *h = None;
        }
    })
}

/// The work of the context current on this thread sent to the GPU (not waited for).
fn flush_current() {
    if let Some(t) = CURRENT.get() {
        // SAFETY: the context is current on this thread, so its library's entry point may be called.
        unsafe { (t.flush)() };
    }
}

/// The contexts of the process, and whether the display is closed: read and written with the turn at ANGLE.
static CONTEXTS: AtomicUsize = AtomicUsize::new(0);
static CLOSED: AtomicBool = AtomicBool::new(false);
/// Whether a context was ever made.
static OPENED: AtomicBool = AtomicBool::new(false);

unsafe extern "C" fn own_enter() -> Handle {
    let Ok(display) = shared(None) else { return std::ptr::null_mut() };
    if CLOSED.load(Ordering::Acquire) {
        let device = borrow();
        if !display.reopen(device) {
            give_back();
            return std::ptr::null_mut();
        }
        CLOSED.store(false, Ordering::Release);
    }
    OPENED.store(true, Ordering::Release);
    CONTEXTS.fetch_add(1, Ordering::AcqRel);
    display.handles().1
}

unsafe extern "C" fn own_leave() {
    let _ = CONTEXTS.try_update(Ordering::AcqRel, Ordering::Acquire, |n| n.checked_sub(1));
}

unsafe extern "C" fn own_rest() -> u32 {
    // (Opened by no context: it is not opened to be closed.)
    if CONTEXTS.load(Ordering::Acquire) > 0 || CLOSED.load(Ordering::Acquire) || !OPENED.load(Ordering::Acquire) {
        return 0;
    }
    let Ok(display) = shared(None) else { return 0 };
    display.close();
    give_back();
    CLOSED.store(true, Ordering::Release);
    1
}

unsafe extern "C" fn own_screen() -> Handle {
    shared(None).map_or(std::ptr::null_mut(), |display| display.handles().0)
}

unsafe extern "C" fn own_current() -> Handle {
    CURRENT.get().map_or(std::ptr::null_mut(), |t| t.context)
}

unsafe extern "C" fn own_make_current(target: *const Target) -> u32 {
    // SAFETY: a target alive for the call.
    let t = unsafe { *target };
    if CURRENT.get().is_some_and(|c| c.context == t.context) {
        return 1;
    }
    // The context current before (another canvas's) flushed first: ANGLE's Metal queue runs the command buffers of
    // every context in the order they were begun, so work it left begun would hold back this one's readback for ever.
    flush_current();
    // SAFETY: a context of this display, surfaceless (EGL_KHR_surfaceless_context).
    let ok = unsafe { (t.make)(t.display, std::ptr::null_mut(), std::ptr::null_mut(), t.context) } != 0;
    CURRENT.set(ok.then_some(t));
    ok as u32
}

unsafe extern "C" fn own_let_go(context: Handle) {
    if let Some(t) = CURRENT.get().filter(|t| t.context == context) {
        // SAFETY: the display of the context current on this thread; no context instead.
        unsafe { (t.make)(t.display, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) };
        CURRENT.set(None);
    }
}

unsafe extern "C" fn own_display(path: *const u8, length: usize, out: *mut Opened) {
    struct Texts {
        egl: CString,
        gles: CString,
        version: CString,
        error: CString,
    }
    static TEXTS: OnceLock<Texts> = OnceLock::new();
    // SAFETY: as `adopted` calls it: `length` bytes at `path`, `out` to fill.
    let (given, out) = unsafe { (String::from_utf8_lossy(std::slice::from_raw_parts(path, length)).into_owned(), &mut *out) };
    let opened = shared((!given.is_empty()).then(|| Path::new(&given)));
    let texts = TEXTS.get_or_init(|| {
        let text = |s: String| CString::new(s.replace('\0', " ")).unwrap_or_default();
        match opened {
            Ok(d) => Texts {
                egl: text(d.place().egl.to_string_lossy().into_owned()),
                gles: text(d.place().gles.to_string_lossy().into_owned()),
                version: text(d.version().to_owned()),
                error: CString::default(),
            },
            Err(e) => Texts { egl: CString::default(), gles: CString::default(), version: CString::default(), error: text(e.to_string()) },
        }
    });
    match opened {
        Ok(d) => {
            let ((display, config), backend) = (d.handles(), d.backend());
            *out = Opened {
                display,
                config,
                platform: backend.platform,
                device: backend.device,
                major: d.max_major() as u32,
                egl: texts.egl.as_ptr(),
                gles: texts.gles.as_ptr(),
                version: texts.version.as_ptr(),
                error: std::ptr::null(),
            };
        }
        Err(_) => out.error = texts.error.as_ptr(),
    }
}
