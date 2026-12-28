//! When what a context drew is whole, told to another Metal queue: a shared event of the process (`MTLSharedEvent`), which
//! ANGLE's queue raises once it has drawn (EGL_ANGLE_metal_shared_event_sync) and the other waits for. Two queues have no
//! order of their own: without it the other one shows an older picture, or half of one.

use super::{Context, Handle, dl};
use std::ffi::{CStr, c_char};
use std::path::Path;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::thread::Thread;
use std::time::Duration;

#[link(name = "objc")]
unsafe extern "C" {
    fn sel_registerName(name: *const c_char) -> Handle;
    fn objc_msgSend();
    fn objc_autoreleasePoolPush() -> Handle;
    fn objc_autoreleasePoolPop(pool: Handle);
}

/// `eglCreateSync` and `eglDestroySync`.
pub(super) type Syncs = (unsafe extern "C" fn(Handle, u32, *const isize) -> Handle, unsafe extern "C" fn(Handle, Handle) -> u32);

/// How long a picture may take before those who wait for it are let go on without it.
const PATIENCE: u64 = 2_000;

/// The event's value once what was drawn is whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drawn {
    event: usize,
    value: u64,
}

impl Drawn {
    /// The event, an `id<MTLSharedEvent>` that lives as long as the process.
    pub fn event(&self) -> u64 {
        self.event as u64
    }
    pub fn value(&self) -> u64 {
        self.value
    }
    /// Waits for it, `milliseconds` at most: whether it is drawn.
    pub fn wait(&self, milliseconds: u64) -> bool {
        // SAFETY: an event of `EVENT`, never released.
        unsafe { wait(self.event as Handle, self.value, milliseconds) }
    }
}

struct Event {
    object: usize,
    given: AtomicU64,
    /// The thread that lets go of those who wait for nothing, and whether it is awake.
    guard: Thread,
    awake: AtomicBool,
}

/// None where Metal gives none.
static EVENT: OnceLock<Option<Event>> = OnceLock::new();

/// # Safety
/// `event` is an `id<MTLSharedEvent>`.
unsafe fn wait(event: Handle, value: u64, milliseconds: u64) -> bool {
    // SAFETY: the method's own signature (macOS 12 on); what it leaves behind goes with the pool.
    unsafe {
        let pool = objc_autoreleasePoolPush();
        let send: unsafe extern "C" fn(Handle, Handle, u64, u64) -> i8 =
            std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        let reached = send(event, sel_registerName(c"waitUntilSignaledValue:timeoutMS:".as_ptr()), value, milliseconds) != 0;
        objc_autoreleasePoolPop(pool);
        reached
    }
}

fn make() -> Option<Event> {
    let metal = dl::Lib::open(Path::new("/System/Library/Frameworks/Metal.framework/Metal"))?;
    let device = metal.sym(b"MTLCreateSystemDefaultDevice\0");
    if device.is_null() {
        return None;
    }
    // SAFETY: Metal's function and methods by their signatures; each object made is ours to release, the event is kept.
    let object = unsafe {
        let device = std::mem::transmute::<Handle, unsafe extern "C" fn() -> Handle>(device)();
        if device.is_null() {
            return None;
        }
        let send: unsafe extern "C" fn(Handle, Handle) -> Handle = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        let event = send(device, sel_registerName(c"newSharedEvent".as_ptr()));
        send(device, sel_registerName(c"release".as_ptr()));
        event as usize
    };
    if object == 0 {
        return None;
    }
    let guard = std::thread::Builder::new().name("webgl-drawn".into()).spawn(guard).ok()?.thread().clone();
    Some(Event { object, given: AtomicU64::new(0), guard, awake: AtomicBool::new(false) })
}

/// A picture that never ends (its graphics device lost, a shader without an end) would hold the other queue for good, and
/// with it the thread that draws the window: said drawn after `PATIENCE`. Looks once a second, and only while some are given.
fn guard() {
    let Some(event) = EVENT.wait() else { return };
    let mut seen = 0;
    loop {
        let given = event.given.load(SeqCst);
        if given == seen {
            event.awake.store(false, SeqCst);
            if event.given.load(SeqCst) == seen {
                std::thread::park();
            }
            event.awake.store(true, SeqCst);
            continue;
        }
        // SAFETY: the process's event; its value only goes up (a lower one set is nothing to it).
        unsafe {
            if !wait(event.object as Handle, given, PATIENCE) {
                let send: unsafe extern "C" fn(Handle, Handle, u64) = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
                send(event.object as Handle, sel_registerName(c"setSignaledValue:".as_ptr()), given);
            }
        }
        seen = given;
        std::thread::sleep(Duration::from_secs(1));
    }
}

impl Context<'_> {
    /// What this context (current) drew so far sent to the GPU, not waited for; `Drawn` says when it is whole. None where
    /// this ANGLE or this system cannot tell: nothing was sent then.
    pub fn send(&self) -> Option<Drawn> {
        let d = self.d;
        let (create, destroy) = (*d.syncs.get_or_init(|| {
            // SAFETY: an initialized display's string, read at once.
            let offered = unsafe {
                let p = (d.egl.QueryString)(d.handles().0, 0x3055); // EGL_EXTENSIONS
                !p.is_null() && CStr::from_ptr(p).to_string_lossy().split(' ').any(|e| e == "EGL_ANGLE_metal_shared_event_sync")
            };
            if !offered {
                return None;
            }
            let find = |own: &[u8], usual: &[u8]| d.optional(own).or_else(|| d.optional(usual));
            let (create, destroy) =
                (find(b"EGL_CreateSync\0", b"eglCreateSync\0")?, find(b"EGL_DestroySync\0", b"eglDestroySync\0")?);
            // SAFETY: EGL 1.5's functions of these names, by their signatures.
            unsafe { Some((std::mem::transmute::<Handle, _>(create), std::mem::transmute::<Handle, _>(destroy))) }
        }))?;
        let event = EVENT.get_or_init(make).as_ref()?;
        // (One thread at a time draws with ANGLE: `take_turn`. The values are raised in the order they are given.)
        let value = event.given.load(SeqCst) + 1;
        // EGL_SYNC_METAL_SHARED_EVENT_OBJECT_ANGLE, _SIGNAL_VALUE_LO_ANGLE, _SIGNAL_VALUE_HI_ANGLE.
        let attrs =
            [0x34D9, event.object as isize, 0x34DA, (value & 0xFFFF_FFFF) as isize, 0x34DB, (value >> 32) as isize, 0x3038];
        // SAFETY: the context is current; the list ends with EGL_NONE; the event lives on, and ANGLE's own commands keep what
        // they use past the sync's end.
        unsafe {
            let sync = create(d.handles().0, 0x34D8, attrs.as_ptr()); // EGL_SYNC_METAL_SHARED_EVENT_ANGLE
            if sync.is_null() {
                return None;
            }
            (d.gl.Flush)();
            destroy(d.handles().0, sync);
        }
        event.given.store(value, SeqCst);
        if !event.awake.load(SeqCst) {
            event.guard.unpark();
        }
        Some(Drawn { event: event.object, value })
    }
}
