//! macOS: the frames of a WebContentsView's page drawn in a page host of its own, shared with its window's process and
//! shown there (docs/electron-compat.md, "Windows").
//!
//! Each view's page runs in a FrogLight page host for its webContents' whole life (`--view-out`, view_out.rs), as
//! Chromium keeps a renderer per webContents: it draws into an `IOSurface` with Metal (`Metal`: a target of the engine's
//! whose colour is the surface), or with OpenGL (a GL texture bound to it with `CGLTexImageIOSurface2D`), the framebuffer
//! FrogLight's renderer draws into, and the window shows that surface as the contents of a Core Animation layer over its
//! own page, at the view's bounds within its clip, in the views' paint order (`Compositor`). Nothing is copied: both
//! processes see the same memory.
//!
//! How a surface crosses: the window's process checks in a bootstrap service of its own (`Rendezvous`,
//! `org.lilyframe.views.<pid>`, Chromium's MachPortRendezvousServer's way); a page host looks it up and sends each
//! surface's mach port once per window (`SurfaceSender`), before the first frame that uses it. The window keeps a
//! surface only from the process at the other end of that view's link (the message's audit trailer against the link's
//! LOCAL_PEERPID). A global surface id (`kIOSurfaceIsGlobal`, `IOSurfaceLookup`) also works on Darwin 27 but is
//! deprecated: it is not used.
//!
//! How frames are kept whole: a page host has up to four surfaces (`Pool`). It draws into one the window does not
//! show and the system does not use (`IOSurfaceIsInUse`), a thread waits for the GPU to have drawn it (`GpuWaiter`), then
//! says FRAME on the link.
//! The window shows the latest FRAME of each view, and gives back (RELEASE) the one it showed before and any it skipped:
//! a surface is never drawn into while it is on screen, and what is on screen is always a finished frame.

use std::collections::HashMap;
use std::ffi::{CString, c_char, c_void};
use std::sync::Arc;
use std::time::{Duration, Instant};

use lilyframe_host::draw::Rect;
use lilyframe_host::view_link::Frame;
use lilyframe_host::view_pages::{Layer, Part, RemoteNews, Turn, ViewPages};

pub type Id = *mut c_void;
pub(crate) type Sel = *mut c_void;
type IOSurfaceRef = *mut c_void;
type MachPort = u32;

#[repr(C)]
struct CFDictionaryKeyCallBacks {
    version: isize,
    retain: *const c_void,
    release: *const c_void,
    copy_description: *const c_void,
    equal: *const c_void,
    hash: *const c_void,
}

#[repr(C)]
struct CFDictionaryValueCallBacks {
    version: isize,
    retain: *const c_void,
    release: *const c_void,
    copy_description: *const c_void,
    equal: *const c_void,
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFTypeDictionaryKeyCallBacks: CFDictionaryKeyCallBacks;
    static kCFTypeDictionaryValueCallBacks: CFDictionaryValueCallBacks;
    fn CFDictionaryCreateMutable(
        alloc: *const c_void,
        capacity: isize,
        keys: *const CFDictionaryKeyCallBacks,
        values: *const CFDictionaryValueCallBacks,
    ) -> *mut c_void;
    fn CFDictionarySetValue(dict: *mut c_void, key: *const c_void, value: *const c_void);
    fn CFNumberCreate(alloc: *const c_void, kind: isize, value: *const c_void) -> *const c_void;
    fn CFRelease(cf: *const c_void);
    fn CFRetain(cf: *const c_void) -> *const c_void;
}

#[link(name = "IOSurface", kind = "framework")]
unsafe extern "C" {
    static kIOSurfaceWidth: *const c_void;
    static kIOSurfaceHeight: *const c_void;
    static kIOSurfaceBytesPerElement: *const c_void;
    static kIOSurfacePixelFormat: *const c_void;
    fn IOSurfaceCreate(properties: *const c_void) -> IOSurfaceRef;
    fn IOSurfaceCreateMachPort(surface: IOSurfaceRef) -> MachPort;
    fn IOSurfaceLookupFromMachPort(port: MachPort) -> IOSurfaceRef;
    fn IOSurfaceGetWidth(surface: IOSurfaceRef) -> usize;
    fn IOSurfaceGetHeight(surface: IOSurfaceRef) -> usize;
    fn IOSurfaceGetBytesPerRow(surface: IOSurfaceRef) -> usize;
    fn IOSurfaceGetBytesPerElement(surface: IOSurfaceRef) -> usize;
    fn IOSurfaceGetPixelFormat(surface: IOSurfaceRef) -> u32;
    fn IOSurfaceGetPlaneCount(surface: IOSurfaceRef) -> usize;
    fn IOSurfaceGetAllocSize(surface: IOSurfaceRef) -> usize;
    fn IOSurfaceGetBaseAddress(surface: IOSurfaceRef) -> *mut c_void;
    fn IOSurfaceLock(surface: IOSurfaceRef, options: u32, seed: *mut u32) -> i32;
    fn IOSurfaceUnlock(surface: IOSurfaceRef, options: u32, seed: *mut u32) -> i32;
    fn IOSurfaceIsInUse(surface: IOSurfaceRef) -> u8;
    fn IOSurfaceSetPurgeable(surface: IOSurfaceRef, state: u32, before: *mut u32) -> i32;
}

// (kIOSurfacePurgeableNonVolatile, kIOSurfacePurgeableVolatile, kIOSurfacePurgeableEmpty.)
const NON_VOLATILE: u32 = 0;
const VOLATILE: u32 = 1;
const EMPTY: u32 = 2;

const LOCK_READ_ONLY: u32 = 1;
/// kCFNumberSInt32Type.
const CF_SINT32: isize = 3;

/// The pixels of every surface here.
const BGRA: u32 = u32::from_be_bytes(*b"BGRA");

/// An IOSurface of ours (released when dropped): 32-bit BGRA, premultiplied, as Core Animation shows it.
pub struct Surface(IOSurfaceRef);

impl Surface {
    /// A new surface `w` by `h` pixels.
    pub fn new(w: i32, h: i32) -> Option<Surface> {
        Surface::of(w.max(1), h.max(1), 4, BGRA)
    }

    fn of(w: i32, h: i32, bytes: i32, format: u32) -> Option<Surface> {
        // SAFETY: CoreFoundation objects made and released here; IOSurfaceCreate copies the properties.
        unsafe {
            let dict = CFDictionaryCreateMutable(std::ptr::null(), 0, &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks);
            if dict.is_null() {
                return None;
            }
            for (key, value) in [(kIOSurfaceWidth, w), (kIOSurfaceHeight, h), (kIOSurfaceBytesPerElement, bytes), (kIOSurfacePixelFormat, format as i32)] {
                let n = CFNumberCreate(std::ptr::null(), CF_SINT32, (&value as *const i32).cast());
                CFDictionarySetValue(dict, key, n);
                CFRelease(n);
            }
            let s = IOSurfaceCreate(dict);
            CFRelease(dict);
            (!s.is_null()).then_some(Surface(s))
        }
    }

    /// The surface a mach port names (the port's right stays the caller's). Another process made it, and its pixels are read
    /// here: taken only when they are as in ours, all of its rows in its memory and each as long as its pixels.
    fn from_port(port: MachPort) -> Option<Surface> {
        // SAFETY: a port right of this task; the lookup retains what it answers.
        let s = unsafe { IOSurfaceLookupFromMachPort(port) };
        if s.is_null() {
            return None;
        }
        let io = Surface(s);
        // SAFETY: a live surface.
        let (pixels, planes, row, all) = unsafe {
            ((IOSurfaceGetPixelFormat(s), IOSurfaceGetBytesPerElement(s)), IOSurfaceGetPlaneCount(s), IOSurfaceGetBytesPerRow(s), IOSurfaceGetAllocSize(s))
        };
        let (w, h) = (usize::try_from(io.width()).ok()?, usize::try_from(io.height()).ok()?);
        (pixels == (BGRA, 4) && planes == 0 && row >= w.checked_mul(4)? && all >= row.checked_mul(h)?).then_some(io)
    }

    pub fn width(&self) -> i32 {
        // SAFETY: a live surface.
        unsafe { IOSurfaceGetWidth(self.0) as i32 }
    }

    pub fn height(&self) -> i32 {
        // SAFETY: a live surface.
        unsafe { IOSurfaceGetHeight(self.0) as i32 }
    }

    /// Whether a process uses it (the window server showing it, a GPU reading it): not to be drawn into.
    pub fn in_use(&self) -> bool {
        // SAFETY: a live surface.
        unsafe { IOSurfaceIsInUse(self.0) != 0 }
    }

    /// Its pixels the system's to take when it lacks memory (`volatile`: they count in no process's footprint then), or
    /// ours again. False: they are gone, taken meanwhile, or the system says no.
    fn lend(&self, volatile: bool) -> bool {
        let mut before = NON_VOLATILE;
        // SAFETY: a live surface, an out-parameter.
        let said = unsafe { IOSurfaceSetPurgeable(self.0, if volatile { VOLATILE } else { NON_VOLATILE }, &mut before) };
        said == 0 && before != EMPTY
    }

    pub fn raw(&self) -> IOSurfaceRef {
        self.0
    }

    /// Its pixels, locked for reading: the rows from the first in memory, each `stride` bytes.
    pub fn read<R>(&self, f: impl FnOnce(&[u8], usize) -> R) -> Option<R> {
        // SAFETY: locked while the slice lives; its length is the surface's rows times their stride.
        unsafe {
            if IOSurfaceLock(self.0, LOCK_READ_ONLY, std::ptr::null_mut()) != 0 {
                return None;
            }
            let stride = IOSurfaceGetBytesPerRow(self.0);
            let base = IOSurfaceGetBaseAddress(self.0) as *const u8;
            let r = (!base.is_null()).then(|| f(std::slice::from_raw_parts(base, stride * self.height() as usize), stride));
            IOSurfaceUnlock(self.0, LOCK_READ_ONLY, std::ptr::null_mut());
            r
        }
    }

    /// Its pixels, locked for writing: none of the GPU's work is under way on them.
    pub fn write<R>(&self, f: impl FnOnce(&mut [u8], usize) -> R) -> Option<R> {
        // SAFETY: locked while the slice lives; its length is the surface's rows times their stride.
        unsafe {
            if IOSurfaceLock(self.0, 0, std::ptr::null_mut()) != 0 {
                return None;
            }
            let stride = IOSurfaceGetBytesPerRow(self.0);
            let base = IOSurfaceGetBaseAddress(self.0) as *mut u8;
            let r = (!base.is_null()).then(|| f(std::slice::from_raw_parts_mut(base, stride * self.height() as usize), stride));
            IOSurfaceUnlock(self.0, 0, std::ptr::null_mut());
            r
        }
    }
}

/// The surface the last frame was drawn into, for another thread to read: nothing else is drawn there until it goes.
pub struct Shot {
    pub io: Surface,
    _read: Arc<()>,
}

// SAFETY: an IOSurface is used from any thread; this reference is the shot's own.
unsafe impl Send for Shot {}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: our reference, given back once.
        unsafe { CFRelease(self.0) };
    }
}

// ---- Mach: the window's rendezvous, a page host's surfaces sent to it ----

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct MachHeader {
    bits: u32,
    size: u32,
    remote: MachPort,
    local: MachPort,
    voucher: MachPort,
    id: i32,
}

#[repr(C, packed(4))]
#[derive(Clone, Copy, Default)]
struct PortDescriptor {
    name: MachPort,
    pad1: u32,
    pad2: u16,
    disposition: u8,
    kind: u8,
}

/// A surface's port, which page host's view and which of its surfaces it is.
#[repr(C, packed(4))]
#[derive(Clone, Copy, Default)]
struct SurfaceMessage {
    header: MachHeader,
    descriptors: u32,
    port: PortDescriptor,
    surface: u32,
    view_low: u32,
    view_high: u32,
}

/// A received message: room for the audit trailer the kernel appends.
#[repr(C, align(8))]
struct Received {
    message: SurfaceMessage,
    trailer: [u32; 40],
}

unsafe extern "C" {
    static bootstrap_port: MachPort;
    static mach_task_self_: MachPort;
    fn bootstrap_check_in(bp: MachPort, service: *const c_char, out: *mut MachPort) -> i32;
    fn bootstrap_look_up(bp: MachPort, service: *const c_char, out: *mut MachPort) -> i32;
    fn mach_msg(msg: *mut MachHeader, option: i32, send_size: u32, rcv_size: u32, rcv_name: MachPort, timeout: u32, notify: MachPort) -> i32;
    fn mach_msg_destroy(msg: *mut MachHeader);
    fn mach_port_deallocate(task: MachPort, name: MachPort) -> i32;
    fn mach_port_set_attributes(task: MachPort, name: MachPort, flavor: i32, info: *mut u32, count: u32) -> i32;
}

const MACH_SEND_MSG: i32 = 0x1;
const MACH_RCV_MSG: i32 = 0x2;
const MACH_SEND_TIMEOUT: i32 = 0x10;
const MACH_RCV_TIMEOUT: i32 = 0x100;
/// MACH_RCV_TRAILER_ELEMENTS(MACH_RCV_TRAILER_AUDIT): the sender's audit token (its pid) after the message.
const MACH_RCV_TRAILER_AUDIT: i32 = 3 << 24;
const MACH_MSG_TYPE_MOVE_SEND: u8 = 17;
const MACH_MSG_TYPE_COPY_SEND: u32 = 19;
const MACH_MSGH_BITS_COMPLEX: u32 = 0x8000_0000;
const MACH_MSG_PORT_DESCRIPTOR: u8 = 0;
const MACH_PORT_LIMITS_INFO: i32 = 1;
/// 'LFVS': a view's surface.
const MESSAGE_ID: i32 = 0x4C46_5653;
/// The audit trailer's size, and where the sender's pid is in it (in 32-bit words: type, size, seqno, the security
/// token's two, then the audit token's eight, its sixth the pid).
const AUDIT_TRAILER_SIZE: u32 = 52;
const AUDIT_PID_WORD: usize = 10;

fn task() -> MachPort {
    // SAFETY: the task's own port name, set before main.
    unsafe { mach_task_self_ }
}

/// A surface a page host sent: from which process, for which view, which of its surfaces.
pub struct Arrived {
    pub pid: i32,
    pub view: u64,
    pub surface: u32,
    pub io: Surface,
}

/// The window's side: a bootstrap service of its own its views' page hosts send their surfaces to.
pub struct Rendezvous {
    port: MachPort,
    pub name: String,
}

impl Rendezvous {
    /// The window process's service, `org.lilyframe.views.<pid>`.
    pub fn check_in() -> Result<Rendezvous, String> {
        Self::check_in_as(&format!("org.lilyframe.views.{}", std::process::id()))
    }

    pub(crate) fn check_in_as(name: &str) -> Result<Rendezvous, String> {
        let c = CString::new(name).map_err(|_| "a service name with a NUL".to_string())?;
        let mut port = 0;
        // SAFETY: the bootstrap port of this task; an out port.
        let kr = unsafe { bootstrap_check_in(bootstrap_port, c.as_ptr(), &mut port) };
        if kr != 0 {
            return Err(format!("bootstrap_check_in({name}): {kr:#x}"));
        }
        // (Room for every view's surfaces sent at once: a page host's three, several page hosts connecting together.)
        let mut limit = 64u32;
        // SAFETY: our receive right; mach_port_limits is one natural_t.
        unsafe { mach_port_set_attributes(task(), port, MACH_PORT_LIMITS_INFO, &mut limit, 1) };
        Ok(Rendezvous { port, name: name.to_owned() })
    }

    /// The surfaces sent since the last call, never waiting.
    pub fn drain(&self) -> Vec<Arrived> {
        let mut out = Vec::new();
        loop {
            let mut got = Received { message: SurfaceMessage::default(), trailer: [0; 40] };
            let size = std::mem::size_of::<Received>() as u32;
            // SAFETY: a buffer of `size` bytes for the message and its trailer; our receive right; no wait.
            let kr = unsafe {
                mach_msg(&mut got.message.header, MACH_RCV_MSG | MACH_RCV_TIMEOUT | MACH_RCV_TRAILER_AUDIT, 0, size, self.port, 0, 0)
            };
            if kr != 0 {
                // (MACH_RCV_TOO_LARGE: a message not ours, which the kernel destroyed: the next one. MACH_RCV_TIMED_OUT:
                // none left; another error: none to take.)
                if kr == 0x1000_4004 {
                    continue;
                }
                break;
            }
            let m = got.message;
            let (bits, msg_size, id, descriptors, kind) = (m.header.bits, m.header.size, m.header.id, m.descriptors, m.port.kind);
            let valid = bits & MACH_MSGH_BITS_COMPLEX != 0
                && msg_size as usize == std::mem::size_of::<SurfaceMessage>()
                && id == MESSAGE_ID
                && descriptors == 1
                && kind == MACH_MSG_PORT_DESCRIPTOR;
            let audited = trailer_word(msg_size, &got.trailer, 1).is_some_and(|s| s >= AUDIT_TRAILER_SIZE);
            let pid = trailer_word(msg_size, &got.trailer, AUDIT_PID_WORD).filter(|_| valid && audited);
            let Some(pid) = pid else {
                // SAFETY: a message received into our buffer: the rights it carries given back.
                unsafe { mach_msg_destroy(&mut got.message.header) };
                continue;
            };
            let pid = pid as i32;
            let port = m.port.name;
            let io = Surface::from_port(port);
            // SAFETY: the send right the message gave us, not needed once the surface is looked up.
            unsafe { mach_port_deallocate(task(), port) };
            if let Some(io) = io {
                out.push(Arrived { pid, view: m.view_low as u64 | (m.view_high as u64) << 32, surface: m.surface, io });
            }
        }
        out
    }
}

/// Word `word` of the trailer the kernel put after a message of `msg_size` bytes (`trailer`: the words after our message's
/// room); None for a message shorter than ours (its trailer is not there) or a word past the buffer.
fn trailer_word(msg_size: u32, trailer: &[u32], word: usize) -> Option<u32> {
    let at = (msg_size as usize).div_ceil(4).checked_sub(std::mem::size_of::<SurfaceMessage>() / 4)?;
    trailer.get(at.checked_add(word)?).copied()
}

/// A page host's side: the rendezvous of the window its view is in, its surfaces sent there.
pub struct SurfaceSender {
    server: MachPort,
}

impl SurfaceSender {
    pub fn look_up(name: &str) -> Result<SurfaceSender, String> {
        let c = CString::new(name).map_err(|_| "a service name with a NUL".to_string())?;
        let mut server = 0;
        // SAFETY: the bootstrap port of this task; an out port.
        let kr = unsafe { bootstrap_look_up(bootstrap_port, c.as_ptr(), &mut server) };
        if kr != 0 {
            return Err(format!("bootstrap_look_up({name}): {kr:#x}"));
        }
        Ok(SurfaceSender { server })
    }

    /// Sends `io`'s port as view `view`'s surface `surface`; false when it could not be sent within 100 ms (the window
    /// not taking its messages).
    pub fn send(&self, view: u64, surface: u32, io: &Surface) -> bool {
        // SAFETY: a live surface; the port made is a send right of ours, moved by the message (given back if not sent).
        let port = unsafe { IOSurfaceCreateMachPort(io.raw()) };
        if port == 0 {
            return false;
        }
        let mut m = SurfaceMessage {
            header: MachHeader {
                bits: MACH_MSG_TYPE_COPY_SEND | MACH_MSGH_BITS_COMPLEX,
                size: std::mem::size_of::<SurfaceMessage>() as u32,
                remote: self.server,
                local: 0,
                voucher: 0,
                id: MESSAGE_ID,
            },
            descriptors: 1,
            port: PortDescriptor { name: port, pad1: 0, pad2: 0, disposition: MACH_MSG_TYPE_MOVE_SEND, kind: MACH_MSG_PORT_DESCRIPTOR },
            surface,
            view_low: view as u32,
            view_high: (view >> 32) as u32,
        };
        let size = m.header.size;
        // SAFETY: a message of `size` bytes to the window's service.
        let kr = unsafe { mach_msg(&mut m.header, MACH_SEND_MSG | MACH_SEND_TIMEOUT, size, 0, 0, 100, 0) };
        if kr != 0 {
            // SAFETY: the right was not moved.
            unsafe { mach_port_deallocate(task(), port) };
            eprintln!("view out: the surface could not be sent to the window: {kr:#x}");
        }
        kr == 0
    }
}

impl Drop for SurfaceSender {
    fn drop(&mut self) {
        // SAFETY: our send right to the window's service.
        unsafe { mach_port_deallocate(task(), self.server) };
    }
}

// ---- Metal: a page host draws into its surfaces ----

/// The engine's exports by which a page is drawn on Metal without a window (engine.h says what each does).
#[derive(Clone, Copy)]
pub struct Metal {
    target: unsafe extern "C" fn(*mut c_void, i32, i32, *mut u32, *mut u32) -> i32,
    destroy: unsafe extern "C" fn(u32, u32, u32),
    copy: unsafe extern "C" fn(u32, i32, i32, u32, i32, i32, i32, i32) -> i32,
    submit: unsafe extern "C" fn(*mut u64) -> i32,
    wait: unsafe extern "C" fn(u64, u32) -> i32,
}

static METAL: std::sync::OnceLock<Metal> = std::sync::OnceLock::new();

/// How long a frame is waited for: a GPU stuck longer is not.
const STUCK_MS: u32 = 1000;

impl Metal {
    fn of(e: &crate::engine::Engine) -> Option<Metal> {
        use crate::engine::symbol;
        let destroy = e.optional.engine_destroy_render_target_ex?;
        let (target, copy) = (symbol(b"engine_create_surface_target\0")?, symbol(b"engine_copy_target_part\0")?);
        let (submit, wait) = (symbol(b"engine_submit_frame\0")?, symbol(b"engine_wait_frame\0")?);
        // SAFETY: the engine's exports by their names, of these signatures (engine.h); the engine is never unloaded.
        unsafe {
            Some(Metal {
                target: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut c_void, i32, i32, *mut u32, *mut u32) -> i32>(target),
                destroy,
                copy: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(u32, i32, i32, u32, i32, i32, i32, i32) -> i32>(copy),
                submit: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(*mut u64) -> i32>(submit),
                wait: std::mem::transmute::<*mut c_void, unsafe extern "C" fn(u64, u32) -> i32>(wait),
            })
        }
    }

    /// Whether this engine draws into surfaces so.
    pub fn has(e: &crate::engine::Engine) -> bool {
        Metal::of(e).is_some()
    }

    /// The engine draws on Metal, without a window: its surfaces' frames are drawn and waited for by it from now on.
    pub fn take(e: &crate::engine::Engine) {
        if let Some(metal) = Metal::of(e) {
            let _ = METAL.set(metal);
        }
    }

    #[cfg(not(test))]
    fn here() -> Option<Metal> {
        METAL.get().copied()
    }

    /// (A test's thread that took it: the others go on with OpenGL.)
    #[cfg(test)]
    fn here() -> Option<Metal> {
        tests::ON_METAL.with(|on| on.get()).then(|| METAL.get().copied()).flatten()
    }

    /// What was drawn so far sent to the GPU: the number `drawn` waits for.
    fn send(&self) -> Option<u64> {
        let mut value = 0;
        // SAFETY: the engine's export on the thread that draws; an out value.
        (unsafe { (self.submit)(&mut value) } == 0).then_some(value)
    }

    /// Waits until the GPU has drawn that much (`STUCK_MS` at most), on any thread: whether it has.
    fn drawn(&self, value: u64) -> bool {
        // SAFETY: the engine's export, made to be called beside the thread that draws.
        unsafe { (self.wait)(value, STUCK_MS) == 0 }
    }
}

/// Whether this process draws into surfaces its window shows.
pub fn can_draw() -> bool {
    Metal::here().is_some() || gl_current()
}

// ---- OpenGL: the same, where Metal cannot be had or is not wanted ----

#[link(name = "OpenGL", kind = "framework")]
unsafe extern "C" {
    fn CGLGetCurrentContext() -> *mut c_void;
    fn CGLTexImageIOSurface2D(ctx: *mut c_void, target: u32, internal: u32, w: i32, h: i32, format: u32, kind: u32, surface: IOSurfaceRef, plane: u32) -> i32;
    fn glGenTextures(n: i32, out: *mut u32);
    fn glDeleteTextures(n: i32, ids: *const u32);
    fn glBindTexture(target: u32, id: u32);
    fn glGenFramebuffers(n: i32, out: *mut u32);
    fn glDeleteFramebuffers(n: i32, ids: *const u32);
    fn glGenRenderbuffers(n: i32, out: *mut u32);
    fn glDeleteRenderbuffers(n: i32, ids: *const u32);
    fn glBindRenderbuffer(target: u32, id: u32);
    fn glRenderbufferStorage(target: u32, internal: u32, w: i32, h: i32);
    fn glFramebufferRenderbuffer(target: u32, attachment: u32, kind: u32, id: u32);
    fn glClear(mask: u32);
    fn glIsEnabled(what: u32) -> u8;
    fn glEnable(what: u32);
    fn glDisable(what: u32);
    fn glBindFramebuffer(target: u32, id: u32);
    fn glFramebufferTexture2D(target: u32, attachment: u32, textarget: u32, tex: u32, level: i32);
    fn glCheckFramebufferStatus(target: u32) -> u32;
    fn glGetIntegerv(name: u32, out: *mut i32);
    fn glBlitFramebuffer(x0: i32, y0: i32, x1: i32, y1: i32, to_x0: i32, to_y0: i32, to_x1: i32, to_y1: i32, mask: u32, filter: u32);
    fn glFinish();
    fn glFlush();
    fn glFenceSync(condition: u32, flags: u32) -> *mut c_void;
    fn glClientWaitSync(sync: *mut c_void, flags: u32, nanoseconds: u64) -> u32;
    fn glDeleteSync(sync: *mut c_void);
    fn CGLGetPixelFormat(ctx: *mut c_void) -> *mut c_void;
    fn CGLCreateContext(format: *mut c_void, share: *mut c_void, out: *mut *mut c_void) -> i32;
    fn CGLSetCurrentContext(ctx: *mut c_void) -> i32;
    fn CGLReleaseContext(ctx: *mut c_void);
}

const GL_TEXTURE_RECTANGLE: u32 = 0x84F5;
const GL_TEXTURE_BINDING_RECTANGLE: u32 = 0x84F6;
const GL_RGBA: u32 = 0x1908;
const GL_BGRA: u32 = 0x80E1;
const GL_UNSIGNED_INT_8_8_8_8_REV: u32 = 0x8367;
const GL_FRAMEBUFFER: u32 = 0x8D40;
const GL_FRAMEBUFFER_BINDING: u32 = 0x8CA6;
const GL_READ_FRAMEBUFFER: u32 = 0x8CA8;
const GL_DRAW_FRAMEBUFFER: u32 = 0x8CA9;
const GL_READ_FRAMEBUFFER_BINDING: u32 = 0x8CAA;
const GL_RENDERBUFFER: u32 = 0x8D41;
const GL_RENDERBUFFER_BINDING: u32 = 0x8CA7;
const GL_RGBA8: u32 = 0x8058;
const GL_SCISSOR_TEST: u32 = 0x0C11;
const GL_COLOR_BUFFER_BIT: u32 = 0x4000;
const GL_NEAREST: u32 = 0x2600;
const GL_COLOR_ATTACHMENT0: u32 = 0x8CE0;
const GL_FRAMEBUFFER_COMPLETE: u32 = 0x8CD5;

/// Whether this thread draws with OpenGL.
pub fn gl_current() -> bool {
    // SAFETY: no argument.
    unsafe { !CGLGetCurrentContext().is_null() }
}

const GL_SYNC_GPU_COMMANDS_COMPLETE: u32 = 0x9117;
const GL_TIMEOUT_EXPIRED: u32 = 0x911B;
const GL_WAIT_FAILED: u32 = 0x911D;

/// A GL object given to the waiting thread: a fence, or the context it waits in.
struct Handle(*mut c_void);

/// What the waiting thread waits for: a fence of OpenGL's, or a number of the engine's on Metal.
enum Fence {
    Gl(Handle),
    Metal(u64),
}

// SAFETY: a fence is the share group's, waited for in any of its contexts; the context given is current nowhere else.
unsafe impl Send for Handle {}

/// Told whether the GPU has drawn it: false when it is stuck, or gone, and the picture not whole.
type Done = Box<dyn FnOnce(bool) + Send>;

/// Waits for the GPU on a thread of its own: the page's next frame is prepared meanwhile. (Waited for by the loop itself,
/// `glFinish`, a page that moves lost the GPU's share of each of its frames, 5 ms of 20.)
pub struct GpuWaiter {
    frames: std::sync::mpsc::Sender<(Fence, Done)>,
}

impl GpuWaiter {
    /// For what the calling thread's context draws; None when that context cannot be shared with a thread.
    pub fn start() -> Option<GpuWaiter> {
        let (frames, given) = std::sync::mpsc::channel::<(Fence, Done)>();
        if let Some(metal) = Metal::here() {
            let started = std::thread::Builder::new().name("view gpu".into()).spawn(move || {
                for (fence, done) in given {
                    done(matches!(fence, Fence::Metal(value) if metal.drawn(value)));
                }
            });
            return started.ok().map(|_| GpuWaiter { frames });
        }
        let mut own = std::ptr::null_mut();
        // SAFETY: the current context and its pixel format; an out pointer.
        let made = unsafe {
            let ctx = CGLGetCurrentContext();
            !ctx.is_null() && CGLCreateContext(CGLGetPixelFormat(ctx), ctx, &mut own) == 0
        };
        if !made || own.is_null() {
            return None;
        }
        let own = Handle(own);
        let started = std::thread::Builder::new().name("view gpu".into()).spawn(move || {
            let own = own;
            // SAFETY: the context made for this thread, released when the last frame was waited for.
            unsafe { CGLSetCurrentContext(own.0) };
            for (fence, done) in given {
                let Fence::Gl(fence) = fence else { continue };
                // Asked, then slept a little: given a time to wait, macOS's OpenGL spins until the fence is passed (3 ms a
                // frame: 8 % of a core for a film of 30 pictures a second).
                let since = Instant::now();
                // SAFETY: a fence of the share group, deleted once.
                let drawn = unsafe {
                    let mut said = glClientWaitSync(fence.0, 0, 0);
                    while said == GL_TIMEOUT_EXPIRED && since.elapsed() < Duration::from_millis(STUCK_MS.into()) {
                        std::thread::sleep(Duration::from_micros(300));
                        said = glClientWaitSync(fence.0, 0, 0);
                    }
                    glDeleteSync(fence.0);
                    said != GL_TIMEOUT_EXPIRED && said != GL_WAIT_FAILED
                };
                done(drawn);
            }
            // SAFETY: the same.
            unsafe {
                CGLSetCurrentContext(std::ptr::null_mut());
                CGLReleaseContext(own.0);
            }
        });
        started.ok().map(|_| GpuWaiter { frames })
    }

    /// Calls `done` on the waiting thread after the calls asked for before it, nothing more asked of the GPU (Metal).
    pub fn in_turn(&self, done: Done) {
        // (0: what the GPU has drawn from the start.)
        if let Err(back) = self.frames.send((Fence::Metal(0), done)) {
            (back.0.1)(true);
        }
    }

    /// Calls `done` on the waiting thread once the GPU has drawn what the current context asked of it so far; the calls in
    /// the order they were asked for.
    pub fn after(&self, done: Done) {
        if let Some(metal) = Metal::here() {
            let Some(value) = metal.send() else { return done(false) };
            if let Err(back) = self.frames.send((Fence::Metal(value), done)) {
                (back.0.1)(metal.drawn(value));
            }
            return;
        }
        // SAFETY: the current context's fence; flushed, or a thread waiting for it could wait for ever.
        let fence = unsafe {
            let fence = glFenceSync(GL_SYNC_GPU_COMMANDS_COMPLETE, 0);
            glFlush();
            fence
        };
        if fence.is_null() {
            finish();
            return done(true);
        }
        if let Err(back) = self.frames.send((Fence::Gl(Handle(fence)), done)) {
            finish();
            // SAFETY: the fence never given.
            unsafe { glDeleteSync(fence) };
            (back.0.1)(true);
        }
    }
}

/// A box of a framebuffer's colour copied into another, texel for texel: each framebuffer with the box's left and bottom
/// edges in it, then its size. The framebuffers bound stay bound.
pub fn copy_colour((from, x, y): (u32, i32, i32), (into, to_x, to_y): (u32, i32, i32), (w, h): (i32, i32)) {
    if let Some(metal) = Metal::here() {
        // SAFETY: the engine's export on the thread that draws, two of its targets.
        unsafe { (metal.copy)(from, x, y, into, to_x, to_y, w, h) };
        return;
    }
    let (mut read, mut draw) = (0i32, 0i32);
    // SAFETY: the current context's framebuffers; the bindings put back as they were.
    unsafe {
        glGetIntegerv(GL_READ_FRAMEBUFFER_BINDING, &mut read);
        glGetIntegerv(GL_FRAMEBUFFER_BINDING, &mut draw);
        glBindFramebuffer(GL_READ_FRAMEBUFFER, from);
        glBindFramebuffer(GL_DRAW_FRAMEBUFFER, into);
        glBlitFramebuffer(x, y, x + w, y + h, to_x, to_y, to_x + w, to_y + h, GL_COLOR_BUFFER_BIT, GL_NEAREST);
        glBindFramebuffer(GL_READ_FRAMEBUFFER, read as u32);
        glBindFramebuffer(GL_DRAW_FRAMEBUFFER, draw as u32);
    }
}

/// Waits for the GPU to finish what was asked of it: the frame drawn is whole in its surface.
pub fn finish() {
    if let Some(metal) = Metal::here() {
        if let Some(value) = metal.send() {
            metal.drawn(value);
        }
        return;
    }
    // SAFETY: the current context's.
    unsafe { glFinish() };
}

/// One of a page host's surfaces, and the framebuffer that draws into it: its colour alone. A page is drawn in the order
/// of its display list, depth tests off and no stencil (renderer.rs, as its layers' targets): a depth and stencil buffer
/// weighed 20 MB for a window of 1280 by 776 on a Retina screen, for nothing.
struct Slot {
    id: u32,
    io: Surface,
    tex: u32,
    fbo: u32,
    w: i32,
    h: i32,
    /// Sent to the window, not given back yet.
    out: bool,
    /// Its port sent to the window this page host is linked to now.
    announced: bool,
    /// When a frame was last drawn into it.
    used: Instant,
    /// Held by who reads it (`Shot`) too.
    read: Arc<()>,
}

impl Slot {
    fn make(id: u32, w: i32, h: i32) -> Result<Slot, String> {
        let io = Surface::new(w, h).ok_or("IOSurfaceCreate failed")?;
        let (mut tex, mut fbo) = (0u32, 0u32);
        if let Some(metal) = Metal::here() {
            // SAFETY: the engine's export on the thread that draws; a live surface of that size, which the target keeps.
            if unsafe { (metal.target)(io.raw(), w, h, &mut fbo, &mut tex) } != 0 {
                return Err("no Metal target on the surface".into());
            }
            return Ok(Slot { id, io, tex, fbo, w, h, out: false, announced: false, used: Instant::now(), read: Arc::default() });
        }
        let (mut was_fbo, mut was_tex) = (0i32, 0i32);
        // SAFETY: the current context's objects, made and bound here; the bindings put back as they were.
        unsafe {
            let ctx = CGLGetCurrentContext();
            if ctx.is_null() {
                return Err("no OpenGL context".into());
            }
            glGetIntegerv(GL_FRAMEBUFFER_BINDING, &mut was_fbo);
            glGetIntegerv(GL_TEXTURE_BINDING_RECTANGLE, &mut was_tex);
            glGenTextures(1, &mut tex);
            glBindTexture(GL_TEXTURE_RECTANGLE, tex);
            let bound = CGLTexImageIOSurface2D(ctx, GL_TEXTURE_RECTANGLE, GL_RGBA, w, h, GL_BGRA, GL_UNSIGNED_INT_8_8_8_8_REV, io.raw(), 0);
            glGenFramebuffers(1, &mut fbo);
            glBindFramebuffer(GL_FRAMEBUFFER, fbo);
            glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_RECTANGLE, tex, 0);
            let status = glCheckFramebufferStatus(GL_FRAMEBUFFER);
            glBindFramebuffer(GL_FRAMEBUFFER, was_fbo as u32);
            glBindTexture(GL_TEXTURE_RECTANGLE, was_tex as u32);
            if bound != 0 || status != GL_FRAMEBUFFER_COMPLETE {
                glDeleteFramebuffers(1, &fbo);
                glDeleteTextures(1, &tex);
                return Err(format!("a framebuffer on the surface: CGLTexImageIOSurface2D {bound}, status {status:#x}"));
            }
        }
        Ok(Slot { id, io, tex, fbo, w, h, out: false, announced: false, used: Instant::now(), read: Arc::default() })
    }

    fn free(&self) -> bool {
        !self.out && Arc::strong_count(&self.read) == 1 && !self.io.in_use()
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        if let Some(metal) = Metal::here() {
            // SAFETY: the target made above, let go of once, on the loop's thread. (The engine keeps it while the GPU draws.)
            return unsafe { (metal.destroy)(self.fbo, self.tex, 0) };
        }
        // SAFETY: our objects, deleted once; the context is current on the loop's thread.
        unsafe {
            glDeleteFramebuffers(1, &self.fbo);
            glDeleteTextures(1, &self.tex);
        }
    }
}

/// A pixel of its own cleared: macOS's OpenGL keeps the last framebuffer drawn into, with its surface, deleted or not,
/// until something is drawn into another.
fn draw_elsewhere() {
    if Metal::here().is_some() {
        return;
    }
    let (mut was_fbo, mut was_buffer) = (0i32, 0i32);
    let (mut buffer, mut fbo) = (0u32, 0u32);
    // SAFETY: the current context's objects, made and deleted here; its bindings and its scissor put back as they were.
    unsafe {
        glGetIntegerv(GL_FRAMEBUFFER_BINDING, &mut was_fbo);
        glGetIntegerv(GL_RENDERBUFFER_BINDING, &mut was_buffer);
        let scissor = glIsEnabled(GL_SCISSOR_TEST) != 0;
        glGenRenderbuffers(1, &mut buffer);
        glBindRenderbuffer(GL_RENDERBUFFER, buffer);
        glRenderbufferStorage(GL_RENDERBUFFER, GL_RGBA8, 1, 1);
        glGenFramebuffers(1, &mut fbo);
        glBindFramebuffer(GL_DRAW_FRAMEBUFFER, fbo);
        glFramebufferRenderbuffer(GL_DRAW_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_RENDERBUFFER, buffer);
        glDisable(GL_SCISSOR_TEST);
        glClear(GL_COLOR_BUFFER_BIT);
        glFlush();
        if scissor {
            glEnable(GL_SCISSOR_TEST);
        }
        glBindFramebuffer(GL_DRAW_FRAMEBUFFER, was_fbo as u32);
        glBindRenderbuffer(GL_RENDERBUFFER, was_buffer as u32);
        glDeleteFramebuffers(1, &fbo);
        glDeleteRenderbuffers(1, &buffer);
    }
}

/// A page host's surfaces: up to four (one on screen, one the window shows next, one the GPU draws, one the window gave
/// back that the system still holds).
#[derive(Default)]
pub struct Pool {
    slots: Vec<Slot>,
    next: u32,
    /// Surfaces destroyed since the last frame (another size): the window lets go of them.
    dropped: Vec<u32>,
    drawing: Option<usize>,
    /// How many there may be (0: `MAX_SURFACES`).
    most: usize,
}

/// (The system holds a surface for one or two refreshes more after the window gave it back. With three, a page that
/// answers each event of a wheel found none free for every other frame. The fourth, 16 MB of a common window, is made
/// only when the others are taken, and goes a second after the last frame that needed it: `Pool::rest`.)
pub const MAX_SURFACES: usize = 4;

impl Pool {
    /// One of up to `most` surfaces (give_frames.rs).
    pub fn of(most: usize) -> Pool {
        let mut pool = Pool::default();
        pool.most = most;
        pool
    }

    fn most(&self) -> usize {
        if self.most == 0 { MAX_SURFACES } else { self.most }
    }

    /// A framebuffer `w` by `h` to draw the next frame into (None: every surface is on screen or on its way).
    pub fn acquire(&mut self, w: i32, h: i32) -> Result<Option<u32>, String> {
        // (Surfaces of another size, free: gone, the window told.)
        let mut i = 0;
        while i < self.slots.len() {
            let s = &self.slots[i];
            if (s.w, s.h) != (w, h) && s.free() {
                self.dropped.push(s.id);
                self.slots.remove(i);
            } else {
                i += 1;
            }
        }
        // (The one drawn last of those free: a page that needs fewer now leaves the others unused, given back by `rest`.)
        let free = self.slots.iter().enumerate().filter(|(_, s)| (s.w, s.h) == (w, h) && s.free());
        if let Some(i) = free.max_by_key(|(_, s)| s.used).map(|(i, _)| i) {
            self.slots[i].used = Instant::now();
            self.drawing = Some(i);
            return Ok(Some(self.slots[i].fbo));
        }
        if self.slots.len() >= self.most() {
            self.drawing = None;
            return Ok(None);
        }
        self.next += 1;
        let slot = Slot::make(self.next, w, h)?;
        let fbo = slot.fbo;
        self.slots.push(slot);
        self.drawing = Some(self.slots.len() - 1);
        Ok(Some(fbo))
    }

    /// What holds each surface: the window not done with it (`out`), or what shows it (a trace's line).
    pub fn held_by(&self) -> String {
        self.slots.iter().map(|s| format!(" {}:{}{}", s.id, if s.out { "out" } else { "" }, if s.free() { "free" } else { "" })).collect()
    }

    /// Whether every surface is on screen or on its way: a frame would have none to be drawn into.
    pub fn full(&self) -> bool {
        self.slots.len() >= self.most() && !self.slots.iter().any(Slot::free)
    }

    /// The surface acquired, filled by `f` rather than drawn into (its bytes, and those of a row).
    pub fn fill<R>(&self, f: impl FnOnce(&mut [u8], usize) -> R) -> Option<R> {
        self.slots.get(self.drawing?)?.io.write(f)
    }

    /// The surface acquired let go of: nothing was drawn into it that is worth showing.
    pub fn abandon(&mut self) {
        self.drawing = None;
    }

    /// The surface drawn last (`Shot`).
    pub fn last(&self) -> Option<Shot> {
        let slot = self.slots.iter().max_by_key(|s| s.used)?;
        // SAFETY: a live surface, a reference of it taken for the shot, which gives it back.
        let io = unsafe { Surface(CFRetain(slot.io.raw()) as IOSurfaceRef) };
        Some(Shot { io, _read: slot.read.clone() })
    }

    /// The frame asked of the GPU into the surface acquired: on its way to the window, which is told once it is whole
    /// (`GpuWaiter`). Its id and size, whether its port is still to be sent, and the surfaces dropped since the last frame.
    pub fn finish(&mut self) -> Option<(u32, i32, i32, bool, Vec<u32>)> {
        let i = self.drawing.take()?;
        let dropped = std::mem::take(&mut self.dropped);
        let s = &mut self.slots[i];
        s.out = true;
        Some((s.id, s.w, s.h, !s.announced, dropped))
    }

    /// A page at rest: the surfaces the window does not show go (made again by the next frames), and all of them while
    /// nobody sees the page (`hidden`: the next frame is drawn as soon as it is seen again). The surfaces the window
    /// must let go of too, their memory given back only then.
    pub fn trim(&mut self, hidden: bool) -> Vec<u32> {
        let dropped = &mut self.dropped;
        self.slots.retain(|s| {
            let goes = hidden || s.free();
            if goes {
                dropped.push(s.id);
            }
            !goes
        });
        self.drawing = None;
        if self.slots.is_empty() && !dropped.is_empty() {
            draw_elsewhere();
        }
        std::mem::take(dropped)
    }

    /// The surfaces no frame needed for a second, one kept beside the one shown: a page that draws now and then (a
    /// clock, a caret) or slower than it did keeps no more than its frames take. Those the window must let go of too.
    pub fn rest(&mut self, now: Instant) -> Vec<u32> {
        let old = |s: &Slot| now.saturating_duration_since(s.used) >= Duration::from_secs(1);
        while self.drawing.is_none() && self.slots.len() > 2 {
            let Some(i) = self.slots.iter().position(|s| old(s) && s.free()) else { break };
            self.dropped.push(self.slots.remove(i).id);
        }
        std::mem::take(&mut self.dropped)
    }

    /// Surface `id`.
    pub fn surface(&self, id: u32) -> Option<&Surface> {
        self.slots.iter().find(|s| s.id == id).map(|s| &s.io)
    }

    /// Surface `id`'s port sent to the window (or not: it is not shown, and free again).
    pub fn announced(&mut self, id: u32, sent: bool) {
        if let Some(s) = self.slots.iter_mut().find(|s| s.id == id) {
            s.announced |= sent;
            s.out &= sent;
        }
    }

    /// The window shows surface `id` no more.
    pub fn release(&mut self, id: u32) {
        if let Some(s) = self.slots.iter_mut().find(|s| s.id == id) {
            s.out = false;
        }
    }

    /// Another window (or none): none of the surfaces is its, none announced to it (one the last window still shows
    /// is in use until it lets go of it).
    pub fn new_window(&mut self) {
        for s in &mut self.slots {
            s.out = false;
            s.announced = false;
        }
        self.dropped.clear();
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        if !self.slots.is_empty() {
            self.slots.clear();
            draw_elsewhere();
        }
    }
}

// ---- Core Animation: the window shows its views' surfaces ----

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CGRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CGPoint {
    x: f64,
    y: f64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct CATransform3D {
    m: [f64; 16],
}

#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> Id;
    pub(crate) fn sel_registerName(name: *const c_char) -> Sel;
    pub(crate) fn objc_msgSend();
}

#[link(name = "QuartzCore", kind = "framework")]
unsafe extern "C" {}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGColorCreateSRGB(r: f64, g: f64, b: f64, a: f64) -> *mut c_void;
    fn CGColorRelease(c: *mut c_void);
}

/// `[obj sel args…]`, objc_msgSend called as the method's own type (arm64 has no variadic call for it).
macro_rules! msg {
    ($ret:ty; $obj:expr, $sel:literal $(, $arg:expr => $t:ty)*) => {{
        #[allow(unused_unsafe)]
        let f: unsafe extern "C" fn($crate::view_surface::Id, $crate::view_surface::Sel $(, $t)*) -> $ret =
            unsafe { std::mem::transmute($crate::view_surface::objc_msgSend as unsafe extern "C" fn()) };
        #[allow(unused_unsafe)]
        let r = unsafe { f($obj, $crate::view_surface::sel_registerName(concat!($sel, "\0").as_ptr().cast()) $(, $arg)*) };
        r
    }};
}
pub(crate) use msg;

pub(crate) fn class(name: &std::ffi::CStr) -> Id {
    // SAFETY: a class name.
    unsafe { objc_getClass(name.as_ptr()) }
}

/// The calls by hand to Objective-C, for the window's own layer (window_rest.rs).
pub(crate) mod objc {
    pub(crate) use super::{class, msg, objc_msgSend, sel_registerName, CGRect, Id, Sel};

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub(crate) struct CGSize {
        pub w: f64,
        pub h: f64,
    }

    unsafe extern "C" {
        fn objc_autoreleasePoolPush() -> *mut std::ffi::c_void;
        fn objc_autoreleasePoolPop(pool: *mut std::ffi::c_void);
        #[cfg(target_arch = "x86_64")]
        fn objc_msgSend_stret();
    }

    /// `work`, what it made autoreleased let go after it.
    pub(crate) fn autoreleased<T>(work: impl FnOnce() -> T) -> T {
        // SAFETY: a pool pushed and popped on this thread, around the call.
        unsafe {
            let pool = objc_autoreleasePoolPush();
            let result = work();
            objc_autoreleasePoolPop(pool);
            result
        }
    }

    /// A layer's frame, in its superlayer's points.
    pub(crate) fn layer_frame(layer: Id) -> CGRect {
        #[cfg(target_arch = "x86_64")]
        let send = objc_msgSend_stret as unsafe extern "C" fn();
        #[cfg(not(target_arch = "x86_64"))]
        let send = objc_msgSend as unsafe extern "C" fn();
        // SAFETY: `-[CALayer frame]`, a rectangle returned as the architecture returns one that large.
        unsafe { std::mem::transmute::<unsafe extern "C" fn(), unsafe extern "C" fn(Id, Sel) -> CGRect>(send)(layer, sel_registerName(c"frame".as_ptr())) }
    }
}

/// Said to the system while a page host's page is seen. It has no window of its own (its frames are another process's
/// layers): for macOS it is an app nobody looks at, which App Nap puts at the priority of background work half a minute
/// after its start, a few frames a second. The napping comes back once this is dropped: a page nobody sees may nap.
pub struct Awake(Id);

impl Awake {
    pub fn start() -> Awake {
        // NSActivityUserInitiatedAllowingIdleSystemSleep | NSActivityLatencyCritical
        const OPTIONS: u64 = 0x00EF_FFFF | 0xFF_0000_0000;
        let info = msg![Id; class(c"NSProcessInfo"), "processInfo"];
        let reason = msg![Id; class(c"NSString"), "stringWithUTF8String:", c"A page on screen".as_ptr() => *const c_char];
        let activity = msg![Id; info, "beginActivityWithOptions:reason:", OPTIONS => u64, reason => Id];
        Awake(msg![Id; activity, "retain"])
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        let info = msg![Id; class(c"NSProcessInfo"), "processInfo"];
        msg![(); info, "endActivity:", self.0 => Id];
        msg![(); self.0, "release"];
    }
}

/// A new CALayer, ours (+1).
fn new_layer() -> Id {
    let layer = msg![Id; class(c"CALayer"), "alloc"];
    msg![Id; layer, "init"]
}

fn set_color(layer: Id, rgba: u32) {
    let c = |shift: u32| ((rgba >> shift) & 0xFF) as f64 / 255.0;
    // SAFETY: a colour made, given to the layer (which retains it), released.
    unsafe {
        let color = CGColorCreateSRGB(c(24), c(16), c(8), c(0));
        msg![(); layer, "setBackgroundColor:", color => *mut c_void];
        CGColorRelease(color);
    }
}

/// Whether a surface's first row in memory is the bottom of its picture (OpenGL's framebuffer rows go up): Core
/// Animation shows the first row at the top, so such a surface is shown flipped. Checked by the live views fixture's
/// capture (test/fixtures/views-alive): a page's top is at its view's top.
pub const ROWS_GO_UP: bool = true;

/// One view's layers: its clip (with its colour under the page) and the page's frame in it.
struct Entry {
    clip: Id,
    /// The part of the frame it shows, which cuts the rest.
    part: Id,
    content: Id,
}

impl Entry {
    fn new(container: Id) -> Entry {
        let clip = new_layer();
        msg![(); clip, "setMasksToBounds:", true => bool];
        let part = new_layer();
        let content = new_layer();
        if ROWS_GO_UP {
            let mut t = CATransform3D { m: [0.0; 16] };
            (t.m[0], t.m[5], t.m[10], t.m[15]) = (1.0, -1.0, 1.0, 1.0);
            msg![(); content, "setTransform:", t => CATransform3D];
        }
        msg![(); part, "addSublayer:", content => Id];
        msg![(); clip, "addSublayer:", part => Id];
        msg![(); container, "addSublayer:", clip => Id];
        Entry { clip, part, content }
    }

    fn remove(self) {
        msg![(); self.clip, "removeFromSuperlayer"];
        msg![(); self.content, "release"];
        msg![(); self.part, "release"];
        msg![(); self.clip, "release"];
    }
}

/// What a view shows: its place, its colour, its frame (the surface's key and size).
#[derive(Clone, Debug, PartialEq)]
struct Shown {
    id: u64,
    bounds: Rect,
    clip: Rect,
    radius: f32,
    transform: Option<Turn>,
    opacity: f32,
    background: u32,
    /// Whose frame (its own but for a mirror), and how bright.
    of: u64,
    light: f32,
    surface: Option<(u32, i32, i32)>,
    /// What of its frame it shows (`view_pages::Layer::part`).
    part: Part,
    inset: (i32, i32),
}

impl Shown {
    /// Its corners' radius as it is shown: none once it is cut by what is around it (they are its bounds').
    fn round(&self) -> f32 {
        round(&self.bounds, &self.clip, self.radius)
    }
}

fn round(bounds: &Rect, clip: &Rect, radius: f32) -> f32 {
    if bounds.intersect(clip) == *bounds { radius.min(bounds.w / 2.0).min(bounds.h / 2.0).max(0.0) } else { 0.0 }
}

/// A view on screen, for a capture: as `Shown` (window points), its frame at hand.
pub struct OnScreen<'a> {
    pub bounds: Rect,
    pub clip: Rect,
    pub radius: f32,
    pub transform: Option<Turn>,
    pub opacity: f32,
    pub background: u32,
    pub light: f32,
    pub surface: Option<&'a Surface>,
    pub part: Part,
}

/// How long the picture of the tab one leaves stays in the place of a page seen again that has not drawn yet: longer
/// than most take (15 to 50 ms for a Wikipedia page), short enough not to be read as that page.
const STANDS_FOR: Duration = Duration::from_millis(150);

/// The window's compositor: its views' pages' frames over its own page, as Core Animation layers on its content
/// view's (sublayers draw over the layer's own contents: the window's page).
pub struct Compositor {
    container: Id,
    entries: Vec<Entry>,
    /// The surfaces each view's page host sent, by view and surface.
    surfaces: HashMap<(u64, u32), Surface>,
    /// The surface each view shows.
    showing: HashMap<u64, u32>,
    /// Those of `showing` that their page host let go of while their view was in its place (nobody saw the window): the
    /// page's last picture, there when the window is seen again, until its next frame. Whether it is lent to the system
    /// (`Surface::lend`), as it is for as long as nobody sees the window.
    kept: HashMap<u64, (u32, bool)>,
    /// The colour of the corner of a page whose last frame its page host let go of (hidden), RRGGBBAA: under the view
    /// until its next frame comes, a frame or two after it is seen again.
    colors: HashMap<u64, u32>,
    /// The views seen again that have no frame yet: since when, and whether another's picture stands in for it now.
    waiting: HashMap<u64, (Instant, bool)>,
    applied: Vec<Shown>,
    size: (f32, f32),
    scale: f32,
    pub rendezvous: Rendezvous,
    /// FROGLIGHT_TRACE_VIEWS: each frame's latency from the input it answered (its page host's loop and back).
    trace: bool,
}

impl Compositor {
    /// The window's compositor, over the layer of its content view (None: the view has no layer, as OpenGL's NSView:
    /// the views' pages are then drawn in the window's process).
    pub fn new(glfw: *mut c_void, rendezvous: Rendezvous) -> Option<Compositor> {
        let window = crate::window_motion::mac::ns_window(glfw)?;
        let view = msg![Id; window, "contentView"];
        if view.is_null() {
            return None;
        }
        let root = msg![Id; view, "layer"];
        if root.is_null() {
            return None;
        }
        let container = new_layer();
        // (Top-left origin, as the views' bounds; the window's size followed while it is resized.)
        msg![(); container, "setGeometryFlipped:", true => bool];
        msg![(); container, "setAutoresizingMask:", 18u32 => u32];
        msg![(); container, "setZPosition:", 1.0f64 => f64];
        msg![(); root, "addSublayer:", container => Id];
        Some(Compositor {
            container,
            entries: Vec::new(),
            surfaces: HashMap::new(),
            showing: HashMap::new(),
            kept: HashMap::new(),
            colors: HashMap::new(),
            waiting: HashMap::new(),
            applied: Vec::new(),
            size: (0.0, 0.0),
            scale: 0.0,
            rendezvous,
            trace: std::env::var_os("FROGLIGHT_TRACE_VIEWS").is_some(),
        })
    }

    /// What the page hosts sent since the last turn shown: their surfaces taken (from the right processes), each
    /// view's latest frame shown and the others given back, the layers placed as the views are (`size`: the window's
    /// in points, `scale` its pixels per point). Whether what is shown changed.
    pub fn update(&mut self, pages: &mut ViewPages, news: RemoteNews, size: (f32, f32), scale: f32) -> bool {
        let arrived = self.rendezvous.drain();
        self.take(&news.gone, arrived, |view| pages.remote(view).and_then(|r| r.peer_pid()));
        let mut latest: Vec<(u64, Frame)> = Vec::new();
        for (id, frame) in news.frames {
            for d in &frame.dropped {
                self.surfaces.remove(&(id, *d));
            }
            match latest.iter_mut().find(|(v, _)| *v == id) {
                // (A frame skipped: the page host may draw into it again.)
                Some((_, before)) => pages.release(id, std::mem::replace(before, frame).surface),
                None => latest.push((id, frame)),
            }
        }
        let mut give_back = Vec::new();
        for (id, frame) in latest {
            if !self.surfaces.contains_key(&(id, frame.surface)) {
                eprintln!("electron: view {id}'s frame {} names surface {} it never sent: not shown", frame.seq, frame.surface);
                pages.release(id, frame.surface);
                continue;
            }
            give_back.extend(self.show(id, frame.surface).map(|before| (id, before)));
            if self.trace && frame.input > 0 {
                let ms = lilyframe_host::view_link::now_us().saturating_sub(frame.input) as f64 / 1000.0;
                eprintln!("views: view {id} frame {} on screen {ms:.2} ms after the input it answers", frame.seq);
            }
        }
        for (id, surface) in news.dropped {
            self.let_go(id, surface, pages.in_place(id));
        }
        self.leave(|id| pages.in_place(id));
        self.lend(pages.covered());
        let (want, waiting) = self.wanted(pages.layers(), Instant::now(), |a, b| pages.same_session(a, b));
        pages.set_standing(waiting.iter().filter(|(_, (_, stands))| *stands).map(|(id, _)| *id).collect());
        self.waiting = waiting;
        let changed = want != self.applied || size != self.size || scale != self.scale;
        let over = pages.take_motion();
        if changed {
            self.apply(&want, size, scale, over);
            self.applied = want;
            (self.size, self.scale) = (size, scale);
        }
        // (Given back once the one after it is on screen: Core Animation holds it until then, IOSurfaceIsInUse.)
        for (id, surface) in give_back {
            pages.release(id, surface);
        }
        changed
    }

    /// The surfaces the page hosts sent kept, by view, each from its view's page host (`peer`): once those of the views
    /// whose page host is gone, or linked again, are forgotten (a page host linked again sends its surfaces anew, at
    /// once: those are its new link's).
    fn take(&mut self, gone: &[u64], arrived: Vec<Arrived>, peer: impl Fn(u64) -> Option<i32>) {
        for id in gone {
            self.surfaces.retain(|(view, _), _| view != id);
            self.showing.remove(id);
            self.kept.remove(id);
            self.colors.remove(id);
        }
        for a in arrived {
            let from = peer(a.view);
            if from == Some(a.pid) {
                self.surfaces.insert((a.view, a.surface), a.io);
            } else {
                eprintln!("electron: a surface for view {} from process {}, not its page host's ({from:?}): not shown", a.view, a.pid);
            }
        }
    }

    /// What each view shows now, bottom to top, and the views that wait for their first frame (`waiting`). `alike`:
    /// whether two views' pages are of one session, without which neither's picture is shown for the other's.
    fn wanted(&self, layers: Vec<Layer>, now: Instant, alike: impl Fn(u64, u64) -> bool) -> (Vec<Shown>, HashMap<u64, (Instant, bool)>) {
        let mut waiting = HashMap::new();
        let want = layers
            .into_iter()
            .map(|l| {
                let surface = (l.of != 0).then(|| self.frame_of(l.of)).flatten();
                // (Under a picture kept, its colour: the system may take the picture before anyone sees the window again.)
                let whole = surface.is_some() && !self.kept.contains_key(&l.id);
                let background = if whole { l.background } else { self.colors.get(&l.id).copied().unwrap_or(l.background) };
                let own = Shown { id: l.id, bounds: l.bounds, clip: l.clip, radius: l.radius, transform: l.transform, opacity: l.opacity, background, of: l.of, light: l.light, surface, part: l.part, inset: l.inset };
                if own.surface.is_some() || own.of != own.id || !self.colors.contains_key(&own.id) {
                    return own;
                }
                let since = self.waiting.get(&own.id).map_or(now, |(since, _)| *since);
                let other = self.stand_in(&own, now.saturating_duration_since(since), &alike);
                waiting.insert(own.id, (since, other.is_some()));
                other.map_or(own.clone(), |s| Shown { of: s.of, surface: s.surface, part: s.part, light: s.light, ..own })
            })
            .collect();
        (want, waiting)
    }

    /// The surface view `id` shows and its size.
    fn frame_of(&self, id: u64) -> Option<(u32, i32, i32)> {
        let key = *self.showing.get(&id)?;
        self.surfaces.get(&(id, key)).map(|io| (key, io.width(), io.height()))
    }

    /// What view `own` shows until the first frame of its page, seen again `for_now` (its surfaces were let go of): what
    /// was on screen in its very place, the tab one leaves; `STANDS_FOR` at most. Never the page of another profile, nor
    /// a private one's (`alike`).
    fn stand_in(&self, own: &Shown, for_now: Duration, alike: impl Fn(u64, u64) -> bool) -> Option<&Shown> {
        let place = |s: &Shown| (s.bounds, s.clip, s.transform);
        let there = self.applied.iter().find(|s| s.surface.is_some() && place(s) == place(own) && self.frame_of(s.of) == s.surface);
        there.filter(|s| for_now < STANDS_FOR && alike(s.of, own.id))
    }

    /// When a picture that stands in for a page's goes, its page not drawn yet.
    pub fn wake_at(&self) -> Option<Instant> {
        self.waiting.values().filter(|(_, stands)| *stands).map(|(since, _)| *since + STANDS_FOR).min()
    }

    /// View `id` shows `surface` from now on: the one it showed, to give back (one its page host let go of is only gone).
    fn show(&mut self, id: u64, surface: u32) -> Option<u32> {
        let before = self.showing.insert(id, surface).filter(|b| *b != surface)?;
        if self.kept.remove(&id).is_some() {
            self.surfaces.remove(&(id, before));
            return None;
        }
        Some(before)
    }

    /// The last pictures kept of views no longer in their place (another tab chosen): gone.
    fn leave(&mut self, in_place: impl Fn(u64) -> bool) {
        let left: Vec<u64> = self.kept.keys().copied().filter(|id| !in_place(*id)).collect();
        left.into_iter().for_each(|id| self.forget(id));
    }

    /// The last pictures kept lent to the system while nobody sees the window (`covered`), ours again once it is seen:
    /// one taken meanwhile is gone, its page's colour there until its next frame.
    fn lend(&mut self, covered: bool) {
        let mut taken = Vec::new();
        for (id, (surface, lent)) in &mut self.kept {
            if *lent != covered {
                *lent = covered;
                if !self.surfaces.get(&(*id, *surface)).is_some_and(|io| io.lend(covered)) {
                    taken.push(*id);
                }
            }
        }
        taken.into_iter().for_each(|id| self.forget(id));
    }

    /// The last picture kept of view `id`, gone.
    fn forget(&mut self, id: u64) {
        if let Some((surface, _)) = self.kept.remove(&id) {
            self.surfaces.remove(&(id, surface));
            self.showing.remove(&id);
        }
    }

    /// Surface `surface` of view `id`, which its page host let go of: its memory goes once nothing here has it. The one
    /// shown stays while its view is `in_place`.
    fn let_go(&mut self, id: u64, surface: u32, in_place: bool) {
        let shown = self.showing.get(&id) == Some(&surface);
        let Some(io) = self.surfaces.get(&(id, surface)) else { return };
        if shown {
            // (OpenGL's last row is the page's top.)
            let corner = io.read(|p, stride| p.len().checked_sub(stride).and_then(|at| p.get(at..at + 4)).map(|c| [c[0], c[1], c[2], c[3]]));
            if let Some([b, g, r, 0xFF]) = corner.flatten() {
                self.colors.insert(id, u32::from_be_bytes([r, g, b, 0xFF]));
            }
        }
        if shown && in_place {
            self.kept.insert(id, (surface, false));
            return;
        }
        self.surfaces.remove(&(id, surface));
        if shown {
            self.showing.remove(&id);
        }
    }

    /// `over`: the seconds the views take to get where they are wanted (0: at once). Core Animation moves them then, at the
    /// screen's own rate and with nothing to do here, each page's frames going on in it.
    fn apply(&mut self, want: &[Shown], size: (f32, f32), scale: f32, over: f64) {
        let ca = class(c"CATransaction");
        let moves = over > 0.0 && want.len() == self.entries.len();
        msg![(); ca, "begin"];
        msg![(); ca, "setDisableActions:", !moves => bool];
        if moves {
            msg![(); ca, "setAnimationDuration:", over => f64];
            let name = msg![Id; class(c"NSString"), "stringWithUTF8String:", c"easeInEaseOut".as_ptr() => *const c_char];
            let ease = msg![Id; class(c"CAMediaTimingFunction"), "functionWithName:", name => Id];
            msg![(); ca, "setAnimationTimingFunction:", ease => Id];
        }
        msg![(); self.container, "setFrame:", CGRect { x: 0.0, y: 0.0, w: size.0 as f64, h: size.1 as f64 } => CGRect];
        while self.entries.len() > want.len() {
            self.entries.pop().unwrap().remove();
        }
        while self.entries.len() < want.len() {
            self.entries.push(Entry::new(self.container));
        }
        for (e, s) in self.entries.iter().zip(want) {
            let shown = s.bounds.intersect(&s.clip);
            let frame = CGRect { x: shown.x as f64, y: shown.y as f64, w: shown.w.max(0.0) as f64, h: shown.h.max(0.0) as f64 };
            // (Not its frame, which a turned layer has none of: its size, and where its centre is, which it turns about.)
            msg![(); e.clip, "setBounds:", CGRect { x: 0.0, y: 0.0, ..frame } => CGRect];
            msg![(); e.clip, "setPosition:", CGPoint { x: frame.x + frame.w / 2.0, y: frame.y + frame.h / 2.0 } => CGPoint];
            msg![(); e.clip, "setTransform:", matrix(s.transform) => CATransform3D];
            // (A turned view's edges cross the pixels: smoothed. A flat one's are the pixels', left sharp.)
            msg![(); e.clip, "setAllowsEdgeAntialiasing:", s.transform.is_some() => bool];
            msg![(); e.clip, "setOpacity:", s.opacity => f32];
            // (The clip cuts the page's frame, `masksToBounds`: its corners go with it.)
            msg![(); e.clip, "setCornerRadius:", s.round() as f64 => f64];
            set_color(e.clip, s.background);
            // (The page's frame in it is where it is at once: a new one is never faded in.)
            msg![(); ca, "begin"];
            msg![(); ca, "setDisableActions:", true => bool];
            match s.surface.and_then(|(key, _, _)| self.surfaces.get(&(s.of, key))) {
                Some(io) => {
                    let scale = lilyframe_host::view_link::density(s.bounds.w, s.bounds.h, scale);
                    let (w, h) = (io.width() as f64 / scale as f64, io.height() as f64 / scale as f64);
                    // (What of the frame is not the part shown, the sheet under a page or the rest of it, is cut.)
                    let points = |pixels: i32| pixels as f64 / scale as f64;
                    let (px, py, pw, ph) = (points(s.part.0), points(s.part.1), points(s.part.2), points(s.part.3));
                    let within = CGRect { x: (s.bounds.x - shown.x) as f64 + points(s.inset.0), y: (s.bounds.y - shown.y) as f64 + points(s.inset.1), w: pw, h: ph };
                    msg![(); e.part, "setFrame:", within => CGRect];
                    msg![(); e.part, "setMasksToBounds:", (s.part.2, s.part.3) != (io.width(), io.height()) => bool];
                    let at = CGPoint { x: -px, y: -py };
                    msg![(); e.content, "setBounds:", CGRect { x: 0.0, y: 0.0, w, h } => CGRect];
                    msg![(); e.content, "setPosition:", CGPoint { x: at.x + w / 2.0, y: at.y + h / 2.0 } => CGPoint];
                    msg![(); e.content, "setContentsScale:", scale as f64 => f64];
                    msg![(); e.content, "setContents:", io.raw() => Id];
                    msg![(); e.content, "setOpacity:", s.light => f32];
                    msg![(); e.content, "setHidden:", false => bool];
                }
                None => {
                    msg![(); e.content, "setContents:", std::ptr::null_mut() => Id];
                    msg![(); e.content, "setHidden:", true => bool];
                }
            }
            msg![(); ca, "commit"];
        }
        msg![(); ca, "commit"];
        msg![(); ca, "flush"];
    }

    /// How much of the window's height, from its top, its own page shows when its views cover all the rest, whole and
    /// opaque (a browser's bar over its tab): in points. None: they do not.
    pub fn uncovered_top(&self) -> Option<f32> {
        uncovered_top(&self.applied, self.size)
    }

    /// Each view's surface on screen, by view (for a capture).
    pub fn shown(&self) -> Vec<OnScreen<'_>> {
        self.applied
            .iter()
            .map(|s| OnScreen {
                bounds: if s.inset == (0, 0) {
                    s.bounds
                } else {
                    let points = |pixels: i32| pixels as f32 / lilyframe_host::view_link::density(s.bounds.w, s.bounds.h, self.scale);
                    Rect::new(s.bounds.x + points(s.inset.0), s.bounds.y + points(s.inset.1), points(s.part.2), points(s.part.3))
                },
                clip: s.clip.intersect(&s.bounds),
                radius: s.radius,
                transform: s.transform,
                opacity: s.opacity,
                background: s.background,
                light: s.light,
                part: s.part,
                // (Not the picture that stands in for its own.)
                surface: s.surface.filter(|_| s.id == 0 || s.of == s.id).and_then(|(key, _, _)| self.surfaces.get(&(s.of, key))),
            })
            .collect()
    }
}

/// A turn as Core Animation takes it: its numbers are in the same order as a CSS matrix3d's.
fn matrix(turn: Option<Turn>) -> CATransform3D {
    let mut m = [0.0; 16];
    match turn {
        Some(t) => m.iter_mut().zip(t).for_each(|(to, from)| *to = from as f64),
        None => (m[0], m[5], m[10], m[15]) = (1.0, 1.0, 1.0, 1.0),
    }
    CATransform3D { m }
}

/// `Compositor::uncovered_top`: the views that span the window's width to its bottom, the highest top of a stack of
/// them without a gap.
fn uncovered_top(shown: &[Shown], size: (f32, f32)) -> Option<f32> {
    let (w, h) = size;
    let mut bands: Vec<(f32, f32)> = shown
        .iter()
        .filter(|s| s.background & 0xFF == 0xFF && s.round() == 0.0 && s.transform.is_none() && s.opacity >= 1.0)
        .map(|s| s.bounds.intersect(&s.clip))
        .filter(|r| r.x <= 0.0 && r.x + r.w >= w)
        .map(|r| (r.y, r.y + r.h))
        .collect();
    bands.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut top = h;
    for (from, to) in bands {
        if to >= top {
            top = top.min(from);
        }
    }
    (h > 0.0 && top < h).then_some(top.max(0.0))
}

impl Drop for Compositor {
    fn drop(&mut self) {
        for e in self.entries.drain(..) {
            e.remove();
        }
        msg![(); self.container, "removeFromSuperlayer"];
        msg![(); self.container, "release"];
    }
}

// ---- A capture: the views' frames over the window's page, as the screen shows them ----

/// A turned view's plane, for a capture: from a point of the window back to the view's own as it is flat, in pixels (what
/// of a matrix3d a box without depth shows is a plane seen in perspective: nine numbers, undone).
struct Plane {
    back: [f32; 9],
    there: [f32; 9],
    centre: (f32, f32),
}

impl Plane {
    fn of(t: &Turn, scale: f32, centre: (f32, f32)) -> Plane {
        // x' = (m11 x + m21 y + m41) / w, y' = (m12 x + m22 y + m42) / w, w = m14 x + m24 y + m44; lengths in pixels.
        let there = [t[0], t[4], t[12] * scale, t[1], t[5], t[13] * scale, t[3] / scale, t[7] / scale, t[15]];
        let [a, b, c, d, e, f, g, h, i] = there;
        let det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
        let k = if det.abs() > 1e-9 { 1.0 / det } else { 0.0 };
        let back = [e * i - f * h, c * h - b * i, b * f - c * e, f * g - d * i, a * i - c * g, c * d - a * f, d * h - e * g, b * g - a * h, a * e - b * d].map(|v| v * k);
        Plane { back, there, centre }
    }
    fn through(m: &[f32; 9], x: f32, y: f32) -> Option<(f32, f32)> {
        let w = m[6] * x + m[7] * y + m[8];
        (w > 1e-6).then(|| ((m[0] * x + m[1] * y + m[2]) / w, (m[3] * x + m[4] * y + m[5]) / w))
    }
    /// The point of the flat view seen at this one of the window; None behind the eye, or on a view seen edge on.
    fn flat(&self, x: f32, y: f32) -> Option<(f32, f32)> {
        let (cx, cy) = self.centre;
        Self::through(&self.back, x - cx, y - cy).map(|(u, v)| (u + cx, v + cy))
    }
    /// The window's pixels the view may be seen at: its corners' box, all of the window when one is behind the eye.
    fn reach(&self, (x0, y0, x1, y1): (i32, i32, i32, i32), (w, h): (i32, i32)) -> (i32, i32, i32, i32) {
        let (cx, cy) = self.centre;
        let mut box_ = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for (x, y) in [(x0, y0), (x1, y0), (x0, y1), (x1, y1)] {
            let Some((u, v)) = Self::through(&self.there, x as f32 - cx, y as f32 - cy) else { return (0, 0, w, h) };
            box_ = (box_.0.min(u + cx), box_.1.min(v + cy), box_.2.max(u + cx), box_.3.max(v + cy));
        }
        ((box_.0.floor() as i32).max(0), (box_.1.floor() as i32).max(0), (box_.2.ceil() as i32).min(w), (box_.3.ceil() as i32).min(h))
    }
}

/// A turned view in a capture: each pixel is seen at so many places across, and down.
const FINER: i32 = 3;

/// How much of the pixel at (`x`, `y`) a box shows whose corners are rounded by `r`, 0 to 255 (its curve antialiased): `x0`
/// to `x1`, `y0` to `y1`, all in pixels.
fn cover(x: i32, y: i32, (x0, y0, x1, y1): (i32, i32, i32, i32), r: f32) -> u32 {
    if r <= 0.0 {
        return 255;
    }
    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
    let dx = (x0 as f32 + r - px).max(px - (x1 as f32 - r)).max(0.0);
    let dy = (y0 as f32 + r - py).max(py - (y1 as f32 - r)).max(0.0);
    if dx == 0.0 || dy == 0.0 {
        return 255;
    }
    ((r - dx.hypot(dy) + 0.5).clamp(0.0, 1.0) * 255.0).round() as u32
}

/// Draws `layers` (bottom to top; `OnScreen`) over the window's page captured in the
/// BMP at `path` (`scale` its pixels per point): the picture the screen shows, Core Animation's composition done on the
/// CPU. A BMP of 24 or 32 bits a pixel, its rows up or down.
pub fn composite_into_bmp(path: &str, scale: f32, layers: &[OnScreen<'_>]) -> Result<(), String> {
    if layers.is_empty() {
        return Ok(());
    }
    let mut bmp = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let u32_at = |b: &[u8], at: usize| u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]);
    if bmp.len() < 54 || &bmp[0..2] != b"BM" {
        return Err(format!("{path}: not a BMP"));
    }
    let offset = u32_at(&bmp, 10) as usize;
    let width = u32_at(&bmp, 18) as i32;
    let height = u32_at(&bmp, 22) as i32;
    let bpp = u16::from_le_bytes([bmp[28], bmp[29]]) as usize;
    if bpp != 24 && bpp != 32 {
        return Err(format!("{path}: {bpp} bits a pixel"));
    }
    let (rows, up) = (height.unsigned_abs() as i32, height > 0);
    let stride = (width as usize * bpp / 8).div_ceil(4) * 4;
    if bmp.len() < offset + stride * rows as usize {
        return Err(format!("{path}: shorter than its pixels"));
    }
    let px = bpp / 8;
    // Over the pixel at (x, y) from the top-left: `b g r a`, premultiplied.
    let mut blend = |x: i32, y: i32, p: [u8; 4]| {
        if x < 0 || y < 0 || x >= width || y >= rows {
            return;
        }
        let row = if up { rows - 1 - y } else { y } as usize;
        let at = offset + row * stride + x as usize * px;
        let a = p[3] as u32;
        for c in 0..3 {
            bmp[at + c] = (p[c] as u32 + bmp[at + c] as u32 * (255 - a) / 255).min(255) as u8;
        }
        if px == 4 {
            bmp[at + 3] = (a + bmp[at + 3] as u32 * (255 - a) / 255).min(255) as u8;
        }
    };
    for OnScreen { bounds, clip, radius, transform, opacity, background, light, surface, part } in layers {
        let shown = bounds.intersect(clip);
        let (x0, y0) = ((shown.x * scale).round() as i32, (shown.y * scale).round() as i32);
        let (x1, y1) = (((shown.x + shown.w) * scale).round() as i32, ((shown.y + shown.h) * scale).round() as i32);
        let r = round(bounds, clip, *radius) * scale;
        let a = background & 0xFF;
        let pre = |shift: u32| (((background >> shift) & 0xFF) * a / 255) as u8;
        let ground = [pre(8), pre(16), pre(24), a as u8];
        let (ox, oy) = ((bounds.x * scale).round() as i32, (bounds.y * scale).round() as i32);
        // (A view longer than a surface has fewer pixels than the window: `density`.)
        let finer = lilyframe_host::view_link::density(bounds.w, bounds.h, scale) / scale;
        let its = |v: i32| if finer == 1.0 { v } else { ((v as f32 + 0.5) * finer).floor() as i32 };
        // Where each pixel of the window falls in the view as it is flat, and the window's pixels it may reach.
        let turn = transform.map(|t| Plane::of(&t, scale, ((x0 + x1) as f32 / 2.0, (y0 + y1) as f32 / 2.0)));
        let (fx0, fy0, fx1, fy1) = match &turn {
            Some(p) => p.reach((x0, y0, x1, y1), (width, rows)),
            None => (x0, y0, x1, y1),
        };
        let mut lay = |pixels: Option<(&[u8], usize, i32, i32)>| {
            // What the view shows at a pixel of its own, premultiplied: nothing outside it.
            let seen = |px: i32, py: i32| -> [u32; 4] {
                if px < x0 || py < y0 || px >= x1 || py >= y1 {
                    return [0; 4];
                }
                let mut p = if a != 0 { ground } else { [0; 4] };
                if let Some((all, s_stride, sw, sh)) = pixels {
                    let (sx, sy) = (its(px - ox) + part.0, its(py - oy) + part.1);
                    if sx >= part.0 && sy >= part.1 && sx < sw.min(part.0 + part.2) && sy < sh.min(part.1 + part.3) {
                        let src_row = if ROWS_GO_UP { sh - 1 - sy } else { sy } as usize;
                        let at = src_row * s_stride + sx as usize * 4;
                        let of = |c: usize| (all[at + c] as f32 * light) as u32;
                        let under = 255 - of(3);
                        p = std::array::from_fn(|c| (of(c) + p[c] as u32 * under / 255).min(255) as u8);
                    }
                }
                let c = (cover(px, py, (x0, y0, x1, y1), r) as f32 * opacity).round() as u32;
                p.map(|v| v as u32 * c / 255)
            };
            for y in fy0..fy1 {
                for x in fx0..fx1 {
                    let p = match &turn {
                        // (A turned view's pixels are not the window's: the mean of what falls in each of these, its
                        // edges with it, as Core Animation smooths them.)
                        Some(plane) => {
                            let mut sum = [0u32; 4];
                            for n in 0..FINER * FINER {
                                let part = |n: i32| (n as f32 + 0.5) / FINER as f32;
                                let Some((u, v)) = plane.flat(x as f32 + part(n % FINER), y as f32 + part(n / FINER)) else { continue };
                                let one = seen(u.floor() as i32, v.floor() as i32);
                                sum.iter_mut().zip(one).for_each(|(all, v)| *all += v);
                            }
                            sum.map(|v| (v / (FINER * FINER) as u32) as u8)
                        }
                        None => seen(x, y).map(|v| v as u8),
                    };
                    if p != [0; 4] {
                        blend(x, y, p);
                    }
                }
            }
        };
        match surface {
            Some(io) => {
                let (sw, sh) = (io.width(), io.height());
                io.read(|pixels, s_stride| lay(Some((pixels, s_stride, sw, sh))));
            }
            None => lay(None),
        }
    }
    std::fs::write(path, bmp).map_err(|e| format!("{path}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A view turned about its vertical axis, seen from 400 points away: the side that comes nearer is larger, the other
    /// smaller, and each point of the window goes back to the view's own.
    #[test]
    fn a_turned_view_is_a_plane_in_perspective() {
        let angle = 0.6f32;
        let (sin, cos) = angle.sin_cos();
        // perspective(400px) rotateY(0.6rad), as CSS multiplies them.
        let t: Turn = [cos, 0.0, -sin, sin / 400.0, 0.0, 1.0, 0.0, 0.0, sin, 0.0, cos, -cos / 400.0, 0.0, 0.0, 0.0, 1.0];
        let p = Plane::of(&t, 1.0, (100.0, 50.0));
        let there = |x: f32, y: f32| Plane::through(&p.there, x - 100.0, y - 50.0).map(|(u, v)| (u + 100.0, v + 50.0)).unwrap();
        for (x, y) in [(0.0, 0.0), (100.0, 50.0), (200.0, 100.0), (30.0, 80.0)] {
            let (u, v) = there(x, y);
            let (bx, by) = p.flat(u, v).unwrap();
            assert!((bx - x).abs() < 0.01 && (by - y).abs() < 0.01, "({x}, {y}) comes back as ({bx}, {by})");
        }
        let (left, right) = (there(0.0, 100.0).1 - there(0.0, 0.0).1, there(200.0, 100.0).1 - there(200.0, 0.0).1);
        assert!((left - right).abs() > 10.0, "one side is nearer: {left} and {right} high");
        let (x0, y0, x1, y1) = p.reach((0, 0, 200, 100), (1000, 1000));
        assert!(x0 > 0 && x1 < 200 && y0 == 0 && y1 > 100, "{x0} {y0} {x1} {y1}");
    }

    /// A view's corners are rounded while it is seen whole, by half its smaller side at most; a rounded view does not
    /// cover the window behind it.
    #[test]
    fn a_view_s_corners_are_its_bounds() {
        let all = Rect::new(0.0, 0.0, 100.0, 80.0);
        assert_eq!(round(&all, &all, 12.0), 12.0);
        assert_eq!(round(&all, &all, 90.0), 40.0);
        assert_eq!(round(&all, &Rect::new(0.0, 0.0, 100.0, 40.0), 12.0), 0.0, "cut: square");
        let shown = |radius| Shown { id: 1, bounds: all, clip: all, radius, transform: None, opacity: 1.0, background: 0xFFFF_FFFF, of: 1, light: 1.0, surface: None, part: (0, 0, 0, 0), inset: (0, 0) };
        assert_eq!(uncovered_top(&[shown(0.0)], (100.0, 80.0)), Some(0.0));
        assert_eq!(uncovered_top(&[shown(12.0)], (100.0, 80.0)), None);
        let turned = Shown { transform: Some(matrix(None).m.map(|v| v as f32)), ..shown(0.0) };
        assert_eq!(uncovered_top(&[turned], (100.0, 80.0)), None, "turned, it does not cover the window");
        let square = |x, y| cover(x, y, (0, 0, 100, 80), 12.0);
        assert_eq!((square(0, 0), square(50, 0), square(0, 40), square(12, 12)), (0, 255, 255, 255));
        assert!((1..255).contains(&square(3, 3)), "its curve is antialiased: {}", square(3, 3));
    }

    /// A surface's port crosses the window's rendezvous with the view and surface it is, and who sent it; the surface
    /// looked up from it is the one sent (its pixels).
    #[test]
    fn a_surface_crosses_the_rendezvous_with_who_sent_it() {
        let name = format!("org.lilyframe.views.test.{}.{}", std::process::id(), line!());
        let rendezvous = Rendezvous::check_in_as(&name).expect("check in");
        let io = Surface::new(64, 32).unwrap();
        io.write(|p, _| p[..4].copy_from_slice(&[1, 2, 3, 4]));
        let sender = SurfaceSender::look_up(&name).unwrap();
        let started = std::time::Instant::now();
        assert!(sender.send(0x1_0000_0007, 3, &io));
        let got = rendezvous.drain();
        let took = started.elapsed();
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].pid, got[0].view, got[0].surface), (std::process::id() as i32, 0x1_0000_0007, 3));
        assert_eq!((got[0].io.width(), got[0].io.height()), (64, 32));
        assert_eq!(got[0].io.read(|p, _| p[..4].to_vec()).unwrap(), vec![1, 2, 3, 4], "the same memory");
        // (One of a byte a pixel, whose rows are shorter than what is read of a frame's: not taken.)
        assert!(sender.send(7, 4, &Surface::of(64, 32, 1, u32::from_be_bytes(*b"L008")).unwrap()));
        assert!(sender.send(7, 5, &Surface::new(8, 8).unwrap()));
        assert_eq!(rendezvous.drain().iter().map(|a| a.surface).collect::<Vec<_>>(), vec![5]);
        println!("view surface: a surface's port across in {:.3} ms", took.as_secs_f64() * 1000.0);
        assert!(rendezvous.drain().is_empty(), "taken once");
        assert!(SurfaceSender::look_up("org.lilyframe.views.nobody").is_err());
    }

    /// A message shorter than ours has no trailer where ours has it: none read. (Before, its place was found by a
    /// subtraction that went below zero, which a debug build panics at.)
    #[test]
    fn a_short_message_s_trailer_is_not_read() {
        let mut trailer = [0u32; 40];
        trailer[1] = AUDIT_TRAILER_SIZE;
        trailer[AUDIT_PID_WORD] = 77;
        let ours = std::mem::size_of::<SurfaceMessage>() as u32;
        assert_eq!(trailer_word(ours, &trailer, AUDIT_PID_WORD), Some(77));
        assert_eq!(trailer_word(ours + 4, &trailer, AUDIT_PID_WORD), Some(0), "a word further for a longer message");
        assert_eq!(trailer_word(24, &trailer, 1), None);
        assert_eq!(trailer_word(0, &trailer, 1), None);
        assert_eq!(trailer_word(u32::MAX, &trailer, 1), None, "past the buffer");
    }

    /// An OpenGL context that shows nowhere, current on this thread; None when the system has none.
    fn context() -> Option<*mut c_void> {
        #[link(name = "OpenGL", kind = "framework")]
        unsafe extern "C" {
            fn CGLChoosePixelFormat(attributes: *const i32, format: *mut *mut c_void, screens: *mut i32) -> i32;
        }
        // (kCGLPFAAccelerated, kCGLPFAOpenGLProfile: 3.2 Core, as the page hosts' own.)
        let wanted = [73, 99, 0x3200, 0];
        let (mut format, mut screens, mut made) = (std::ptr::null_mut(), 0, std::ptr::null_mut());
        // SAFETY: a list ended by 0, and out-parameters; the context lives as long as the test's thread.
        unsafe {
            if CGLChoosePixelFormat(wanted.as_ptr(), &mut format, &mut screens) != 0 || format.is_null() {
                return None;
            }
            (CGLCreateContext(format, std::ptr::null_mut(), &mut made) == 0 && CGLSetCurrentContext(made) == 0).then_some(made)
        }
    }

    thread_local! {
        /// This thread's surfaces are drawn into with Metal (`Metal::here`).
        pub(super) static ON_METAL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// The engine of FROG_ENGINE on Metal without a window, on this thread alone; None when it names none, or it cannot.
    fn on_metal() -> Option<crate::engine::Engine> {
        let e = crate::engine::Engine::load(std::path::Path::new(&std::env::var_os("FROG_ENGINE")?)).ok()?;
        // SAFETY: the engine's exports, on the one thread that draws with it.
        let started = unsafe {
            (e.engine_set_threading_mode)(1);
            Metal::has(&e) && crate::no_window::start(b"engine_init_headless_metal\0")
        };
        started.then(|| {
            Metal::take(&e);
            ON_METAL.with(|on| on.set(true));
            e
        })
    }

    /// The same three on Metal (the engine is one a process: in one test): two surfaces at rest, none once nobody sees the
    /// page, its memory given back, and each frame whole in its surface when the waiting thread says so.
    #[test]
    fn a_page_s_surfaces_on_metal() {
        unsafe extern "C" {
            fn IOSurfaceGetID(surface: IOSurfaceRef) -> u32;
            fn IOSurfaceLookup(id: u32) -> IOSurfaceRef;
        }
        let Some(e) = on_metal() else {
            eprintln!("no Metal engine named by FROG_ENGINE: not tested");
            return;
        };
        let clear = |fbo: u32, (w, h): (i32, i32), [r, g, b]: [u8; 3]| {
            let of = |c: u8| f32::from(c) / 255.0;
            // SAFETY: the engine's exports on the thread that draws, a target of that size.
            unsafe {
                (e.engine_bind_render_target)(fbo, w, h);
                (e.set_clear_color_rt)(of(r), of(g), of(b), 1.0);
                (e.clear_rt)();
            }
        };
        let mut pool = Pool::default();
        for n in 1..=4 {
            assert!(pool.acquire(4, 4).unwrap().is_some(), "surface {n}");
            assert_eq!(pool.finish().unwrap().0, n);
        }
        assert_eq!(pool.acquire(4, 4), Ok(None), "all four on their way");
        (1..=3).for_each(|given_back| pool.release(given_back));
        assert_eq!(pool.rest(Instant::now() + Duration::from_secs(2)), vec![1, 2]);

        const SIZE: (i32, i32) = (71, 73);
        let lives = |id: u32| {
            // SAFETY: a surface's number; the reference taken is given back.
            let io = unsafe { IOSurfaceLookup(id) };
            (!io.is_null()).then(|| Surface(io)).is_some_and(|io| (io.width(), io.height()) == SIZE)
        };
        for hidden in [true, false] {
            let mut pool = Pool::default();
            let fbo = pool.acquire(SIZE.0, SIZE.1).unwrap().unwrap();
            clear(fbo, SIZE, [9, 9, 9]);
            // SAFETY: a live surface.
            let id = unsafe { IOSurfaceGetID(pool.slots[0].io.raw()) };
            finish();
            assert!(lives(id));
            if hidden {
                pool.finish();
                assert_eq!(pool.trim(true), vec![1]);
            } else {
                drop(pool);
            }
            // (What the loop asks of the engine as the page rests.)
            // SAFETY: the engine's export between two frames.
            unsafe { (e.optional.engine_trim_working_set.unwrap())() };
            // (A finished command buffer is let go of on a thread of the system's, a moment later.)
            let asked = Instant::now();
            while lives(id) {
                assert!(asked.elapsed() < Duration::from_secs(1), "hidden {hidden}");
                std::thread::yield_now();
            }
        }

        let (gpu, mut pool) = (GpuWaiter::start().unwrap(), Pool::default());
        let (told, frames) = std::sync::mpsc::channel::<(u32, bool)>();
        let size = (1600, 1000);
        for n in 0..240u32 {
            let since = Instant::now();
            let fbo = loop {
                while let Ok((id, whole)) = frames.try_recv() {
                    assert!(whole, "surface {id} before frame {n}");
                    pool.release(id);
                }
                if let Some(fbo) = pool.acquire(size.0, size.1).unwrap() {
                    break fbo;
                }
                assert!(since.elapsed() < Duration::from_secs(5), "no surface is given back");
                std::thread::yield_now();
            };
            let colour = [(n * 7 % 251) as u8, (n * 13 % 251) as u8, (n * 29 % 251) as u8];
            clear(fbo, size, colour);
            // SAFETY: a live surface, looked up by its number on the thread that waits, as another process does.
            let number = unsafe { IOSurfaceGetID(pool.last().unwrap().io.raw()) };
            let id = pool.finish().unwrap().0;
            let told = told.clone();
            gpu.after(Box::new(move |drawn| {
                // SAFETY: the number of a surface its pool keeps; the reference taken is given back.
                let io = Surface(unsafe { IOSurfaceLookup(number) });
                let whole = io.read(|pixels, stride| {
                    let is = |x: usize, y: usize| pixels[y * stride + x * 4..][..4] == [colour[2], colour[1], colour[0], 255];
                    is(0, 0) && is(1599, 0) && is(800, 500) && is(0, 999) && is(1599, 999)
                });
                let _ = told.send((id, drawn && whole == Some(true)));
            }));
        }
        assert!(pool.slots.len() <= MAX_SURFACES);
        drop((gpu, told));
        assert!(frames.iter().all(|(_, whole)| whole));
    }

    /// A page that moves has a fourth surface when the three others are taken, no fifth; a second after the last frame
    /// that needed them, two stay: the one shown and one to draw into.
    #[test]
    fn a_page_at_rest_goes_back_to_two_surfaces() {
        if context().is_none() {
            eprintln!("no OpenGL here: not tested");
            return;
        }
        let mut pool = Pool::default();
        for n in 1..=4 {
            assert!(pool.acquire(4, 4).unwrap().is_some(), "surface {n}");
            assert_eq!(pool.finish().unwrap().0, n);
        }
        assert_eq!(pool.acquire(4, 4), Ok(None), "all four on their way");
        assert!(pool.full());
        for given_back in 1..=3 {
            pool.release(given_back);
        }
        assert!(pool.rest(Instant::now()).is_empty(), "still moving");
        assert_eq!(pool.rest(Instant::now() + Duration::from_secs(2)), vec![1, 2]);
        assert_eq!(pool.slots.iter().map(|s| s.id).collect::<Vec<_>>(), vec![3, 4]);
        assert!(pool.rest(Instant::now() + Duration::from_secs(9)).is_empty(), "two stay");
    }

    /// A window that stands still (its process put aside by the system) gives nothing back: a page that goes on moving
    /// costs its four surfaces, and the three a rest had just given up that the window has not let go of; no more,
    /// however long that lasts.
    #[test]
    fn a_window_that_stands_still_keeps_a_page_to_its_surfaces() {
        if context().is_none() {
            eprintln!("no OpenGL here: not tested");
            return;
        }
        let mut pool = Pool::default();
        for n in 1..=4 {
            pool.acquire(4, 4).unwrap().unwrap();
            assert_eq!(pool.finish().unwrap().0, n);
        }
        (1..=3).for_each(|given_back| pool.release(given_back));
        assert_eq!(pool.trim(false), vec![1, 2, 3]);
        for second in 0..60 {
            while pool.acquire(4, 4).unwrap().is_some() {
                pool.finish();
            }
            assert!(pool.rest(Instant::now() + Duration::from_secs(second)).is_empty() && pool.trim(false).is_empty());
        }
        assert_eq!((pool.slots.len(), pool.next), (MAX_SURFACES, 7), "one shown and six made, the three given up among them");
    }

    /// A page nobody sees, and a page host done with its warm page, leave no surface to OpenGL. (Before, the last one drawn
    /// into stayed whole, deleted, until the next frame.)
    #[test]
    fn a_page_nobody_sees_keeps_no_surface() {
        unsafe extern "C" {
            fn IOSurfaceGetID(surface: IOSurfaceRef) -> u32;
            fn IOSurfaceLookup(id: u32) -> IOSurfaceRef;
        }
        if context().is_none() {
            eprintln!("no OpenGL here: not tested");
            return;
        }
        // (A number is given again to the next surface made, another test's beside this one: told apart by its size.)
        const SIZE: (i32, i32) = (61, 67);
        let lives = |id: u32| {
            // SAFETY: a surface's number; the reference taken is given back.
            let io = unsafe { IOSurfaceLookup(id) };
            (!io.is_null()).then(|| Surface(io)).is_some_and(|io| (io.width(), io.height()) == SIZE)
        };
        for hidden in [true, false] {
            let mut pool = Pool::default();
            let fbo = pool.acquire(SIZE.0, SIZE.1).unwrap().unwrap();
            // SAFETY: a live surface; the framebuffer over it, the context current here.
            let id = unsafe {
                glBindFramebuffer(GL_FRAMEBUFFER, fbo);
                glClear(GL_COLOR_BUFFER_BIT);
                IOSurfaceGetID(pool.slots[0].io.raw())
            };
            finish();
            assert!(lives(id));
            if hidden {
                pool.finish();
                assert_eq!(pool.trim(true), vec![1]);
            } else {
                drop(pool);
            }
            assert!(!lives(id), "hidden {hidden}");
        }
    }

    /// A compositor on no window.
    fn compositor(line: u32) -> Compositor {
        let name = format!("org.lilyframe.views.test.{}.{line}", std::process::id());
        Compositor {
            container: new_layer(),
            entries: Vec::new(),
            surfaces: HashMap::new(),
            showing: HashMap::new(),
            kept: HashMap::new(),
            colors: HashMap::new(),
            waiting: HashMap::new(),
            applied: Vec::new(),
            size: (0.0, 0.0),
            scale: 0.0,
            rendezvous: Rendezvous::check_in_as(&name).unwrap(),
            trace: false,
        }
    }

    /// A view's page host linked again (the window told `viewRemote` once more) sends its surfaces anew at once: those
    /// that arrive in the turn its earlier link ends are its new link's, kept. (Before, the surfaces were taken first and
    /// the earlier link's forgotten after: its frames named surfaces the window no longer had.)
    #[test]
    fn a_page_host_linked_again_keeps_the_surfaces_it_sends_at_once() {
        let mut c = compositor(line!());
        let me = std::process::id() as i32;
        let sent = |surface: u32| Arrived { pid: me, view: 5, surface, io: Surface::new(4, 4).unwrap() };
        c.take(&[], vec![sent(1)], |_| Some(me));
        c.showing.insert(5, 1);
        c.take(&[5], vec![sent(1), sent(2)], |_| Some(me));
        assert!(c.surfaces.contains_key(&(5, 1)) && c.surfaces.contains_key(&(5, 2)), "the new link's");
        assert!(!c.showing.contains_key(&5), "nothing of the earlier link's shown");
        c.take(&[], vec![Arrived { pid: me + 1, ..sent(3) }], |_| Some(me));
        assert!(!c.surfaces.contains_key(&(5, 3)), "not from its page host");
        // A page at rest lets go of a surface with no frame to say it in, then of the one shown once it is hidden: none
        // kept, the page's colour (its top left corner) known until its next frame. (Before, the window kept them all,
        // 15 MB each for a Retina window, counted as the page's.)
        c.let_go(5, 2, true);
        assert!(!c.surfaces.contains_key(&(5, 2)) && c.colors.is_empty());
        c.surfaces[&(5, 1)].write(|p, stride| {
            p.fill(0xFF);
            p[3 * stride..3 * stride + 4].copy_from_slice(&[0x30, 0x20, 0x10, 0xFF]);
        });
        c.showing.insert(5, 1);
        c.let_go(5, 1, false);
        assert!(c.surfaces.is_empty() && c.showing.is_empty());
        assert_eq!(c.colors.get(&5), Some(&0x1020_30FF));
        // Nobody saw the window, but the view is in its place: its last picture is there when the window is seen again,
        // until its next frame, and not given back to a page host that no longer has it. (Before, the window came back
        // with that colour alone, for the 15 to 140 ms a Wikipedia page took to draw again.)
        c.take(&[], vec![sent(3), sent(4), sent(5)], |_| Some(me));
        assert_eq!(c.show(5, 3), None);
        c.let_go(5, 3, true);
        c.leave(|_| true);
        assert!(c.showing.get(&5) == Some(&3) && c.surfaces.contains_key(&(5, 3)), "the last picture");
        // (Nobody sees the window: the system may take it. Seen again before it did: ours, whole.)
        let first = |c: &Compositor| c.surfaces[&(5, 3)].read(|p, _| p[0]);
        c.surfaces[&(5, 3)].write(|p, _| p.fill(0x5A));
        c.lend(true);
        assert_eq!(c.kept.get(&5), Some(&(3, true)));
        c.lend(false);
        assert_eq!((c.kept.get(&5), first(&c)), (Some(&(3, false)), Some(0x5A)));
        assert_eq!(c.show(5, 4), None, "let go of before");
        assert!(!c.surfaces.contains_key(&(5, 3)) && c.kept.is_empty(), "gone with the next frame");
        assert_eq!(c.show(5, 5), Some(4), "given back as ever");
        // Another tab chosen while nobody looks: nothing of the first one's stays.
        c.let_go(5, 5, true);
        c.let_go(5, 4, true);
        c.leave(|_| false);
        assert!(c.surfaces.is_empty() && c.showing.is_empty() && c.kept.is_empty());
        // Taken by the system meanwhile: not shown, the page's colour in its place.
        c.take(&[], vec![sent(6)], |_| Some(me));
        c.surfaces[&(5, 6)].write(|p, _| p.fill(0xFF));
        c.show(5, 6);
        c.let_go(5, 6, true);
        c.lend(true);
        // SAFETY: a live surface; the state before not asked for.
        assert_eq!(unsafe { IOSurfaceSetPurgeable(c.surfaces[&(5, 6)].0, EMPTY, std::ptr::null_mut()) }, 0);
        c.lend(false);
        assert!(c.surfaces.is_empty() && c.showing.is_empty() && c.kept.is_empty());
        assert_eq!(c.colors.get(&5), Some(&0xFFFF_FFFF));
    }

    /// Another tab chosen, whose page let go of its surfaces: the picture of the one left stays in its place until its
    /// first frame, 150 ms at most, and is in no capture. (Before, the page's colour alone was there for that time.)
    #[test]
    fn the_tab_one_leaves_stands_in_for_the_one_chosen() {
        let mut c = compositor(line!());
        let me = std::process::id() as i32;
        let layer = |id: u64| Layer { id, bounds: Rect::new(0.0, 40.0, 300.0, 200.0), clip: Rect::new(0.0, 40.0, 300.0, 200.0), radius: 0.0, transform: None, opacity: 1.0, background: 0xFFFF_FFFF, of: id, light: 1.0, surface: None, part: (0, 0, 4, 4), inset: (0, 0) };
        c.take(&[], vec![Arrived { pid: me, view: 6, surface: 1, io: Surface::new(4, 4).unwrap() }], |_| Some(me));
        c.show(6, 1);
        c.colors.insert(5, 0x1020_30FF);
        let began = Instant::now();
        let mut turn = |c: &mut Compositor, id: u64, ms: u64| {
            (c.applied, c.waiting) = c.wanted(vec![layer(id)], began + Duration::from_millis(ms), |a, b| (a < 8) == (b < 8));
            let s = &c.applied[0];
            (s.of, s.surface.is_some(), c.shown()[0].surface.is_some(), c.wake_at())
        };
        assert_eq!(turn(&mut c, 6, 0), (6, true, true, None));
        let ends = Some(began + STANDS_FOR);
        assert_eq!(turn(&mut c, 5, 0), (6, true, false, ends), "the other tab's picture, not the page's own");
        assert_eq!(turn(&mut c, 5, 149), (6, true, false, ends));
        assert_eq!(turn(&mut c, 5, 150), (5, false, false, None), "its colour from then on");
        assert_eq!(c.applied[0].background, 0x1020_30FF);
        assert_eq!(turn(&mut c, 5, 160), (5, false, false, None), "for good");
        c.take(&[], vec![Arrived { pid: me, view: 5, surface: 9, io: Surface::new(4, 4).unwrap() }], |_| Some(me));
        c.show(5, 9);
        assert_eq!(turn(&mut c, 5, 170), (5, true, true, None), "its first frame");
        assert!(c.waiting.is_empty());
        // A page never drawn here has no picture to wait for, and one elsewhere takes no other's.
        assert_eq!(turn(&mut c, 7, 180), (7, false, false, None));
        assert_eq!(turn(&mut c, 6, 190), (6, true, true, None));
        let apart = Shown { bounds: Rect::new(0.0, 40.0, 100.0, 200.0), id: 5, of: 5, surface: None, ..c.applied[0].clone() };
        assert!(c.stand_in(&apart, Duration::ZERO, |_, _| true).is_none());
        // Nor is one shown for a page of another session (8: a private one).
        c.colors.insert(8, 0x1020_30FF);
        assert_eq!(turn(&mut c, 6, 200), (6, true, true, None));
        assert_eq!(turn(&mut c, 8, 210), (8, false, false, None));
    }

    /// A view longer than a surface can be: its frame has fewer pixels, and still fills its bounds, in the window as in a
    /// capture. (Before, it had no surface, and showed nothing new.)
    #[test]
    fn a_view_longer_than_a_surface_fills_its_bounds() {
        const LONG: f32 = 20_000.0;
        let layout = lilyframe_host::view_link::Layout {
            width: 8.0,
            height: LONG,
            scale: lilyframe_host::view_link::density(8.0, LONG, 1.0),
            visible: true,
            focused: true,
            background: 0xFFFF_FFFF,
            hz: 60.0,
            origin: (0.0, 0.0),
        };
        let (w, h) = layout.pixels();
        assert_eq!((w, h), (7, 16384));
        // Its lower half blue, its upper half red (its rows go up).
        let io = Surface::new(w, h).unwrap();
        io.write(|p, stride| {
            for (row, line) in p.chunks_mut(stride).enumerate() {
                line.chunks_mut(4).for_each(|px| px.copy_from_slice(if row < h as usize / 2 { &[255, 0, 0, 255] } else { &[0, 0, 255, 255] }));
            }
        });
        let all = Rect::new(0.0, 0.0, 8.0, LONG);
        let dir = std::env::temp_dir().join(format!("froglight-long-view-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("shot.bmp");
        let (wide, stride) = (8usize, 32usize);
        let mut bmp = vec![0u8; 54 + stride * LONG as usize];
        bmp[..2].copy_from_slice(b"BM");
        bmp[10] = 54;
        bmp[14] = 40;
        bmp[18..22].copy_from_slice(&(wide as i32).to_le_bytes());
        bmp[22..26].copy_from_slice(&(LONG as i32).to_le_bytes());
        (bmp[26], bmp[28]) = (1, 32);
        std::fs::write(&path, &bmp).unwrap();
        let shown = OnScreen { bounds: all, clip: all, radius: 0.0, transform: None, opacity: 1.0, background: 0x00FF_00FF, light: 1.0, surface: Some(&io), part: (0, 0, w, h) };
        composite_into_bmp(&path.to_string_lossy(), 1.0, &[shown]).unwrap();
        let out = std::fs::read(&path).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        let pixel = |x: usize, y: usize| <[u8; 3]>::try_from(&out[54 + (LONG as usize - 1 - y) * stride + x * 4..][..3]).unwrap();
        for x in [0, 4, 7] {
            assert_eq!([0, 9_990, 10_010, 19_999].map(|y| pixel(x, y)), [[0, 0, 255], [0, 0, 255], [255, 0, 0], [255, 0, 0]], "at {x}");
        }
        // (Another processor answers a rectangle by another call.)
        #[cfg(target_arch = "aarch64")]
        {
            let mut c = compositor(line!());
            let me = std::process::id() as i32;
            c.take(&[], vec![Arrived { pid: me, view: 5, surface: 1, io }], |_| Some(me));
            c.show(5, 1);
            let layer = Layer { id: 5, bounds: all, clip: Rect::new(0.0, 0.0, 8.0, 600.0), radius: 0.0, transform: None, opacity: 1.0, background: 0xFFFF_FFFF, of: 5, light: 1.0, surface: None, part: (0, 0, w, h), inset: (0, 0) };
            let want = c.wanted(vec![layer], Instant::now(), |_, _| false).0;
            c.apply(&want, (8.0, 600.0), 1.0, 0.0);
            let laid = msg![CGRect; c.entries[0].content, "bounds"];
            assert!((laid.h - LONG as f64).abs() < 1.0 && laid.w >= 8.0 && laid.w < 9.0, "{} by {}", laid.w, laid.h);
        }
    }

    /// A capture shows each view's frame at its bounds within its clip, on its colour, over the window's page, its
    /// rows as OpenGL drew them (from the bottom).
    #[test]
    fn a_capture_has_the_views_frames_at_their_bounds() {
        let dir = std::env::temp_dir().join(format!("froglight-view-surface-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("shot.bmp");
        // A 8x4 window page, black, 24 bits a pixel, rows from the bottom (as the engine writes them).
        let (w, h) = (8usize, 4usize);
        let stride = (w * 3).div_ceil(4) * 4;
        let mut bmp = Vec::new();
        bmp.extend_from_slice(b"BM");
        bmp.extend_from_slice(&((54 + stride * h) as u32).to_le_bytes());
        bmp.extend_from_slice(&[0; 4]);
        bmp.extend_from_slice(&54u32.to_le_bytes());
        bmp.extend_from_slice(&40u32.to_le_bytes());
        bmp.extend_from_slice(&(w as i32).to_le_bytes());
        bmp.extend_from_slice(&(h as i32).to_le_bytes());
        bmp.extend_from_slice(&1u16.to_le_bytes());
        bmp.extend_from_slice(&24u16.to_le_bytes());
        bmp.extend_from_slice(&[0; 24]);
        bmp.resize(54 + stride * h, 0);
        std::fs::write(&path, &bmp).unwrap();
        // A view at (2, 0) 4x4 points, clipped to x < 5, scale 1: its frame 4x4, its top row red, the rest blue.
        let io = Surface::new(4, 4).unwrap();
        io.write(|p, stride| {
            for row in 0..4 {
                // (OpenGL's first row is the bottom: the top is the last.)
                let color = if row == 3 { [0, 0, 255, 255] } else { [255, 0, 0, 255] };
                for x in 0..4 {
                    p[row * stride + x * 4..row * stride + x * 4 + 4].copy_from_slice(&color);
                }
            }
        });
        let on = |bounds, clip, radius, background| OnScreen { bounds, clip, radius, transform: None, opacity: 1.0, background, light: 1.0, surface: Some(&io), part: (0, 0, 4, 4) };
        let layers = [on(Rect::new(2.0, 0.0, 4.0, 4.0), Rect::new(0.0, 0.0, 5.0, 4.0), 2.0, 0x00FF_00FF)];
        composite_into_bmp(&path.to_string_lossy(), 1.0, &layers).unwrap();
        let out = std::fs::read(&path).unwrap();
        let pixel = |x: usize, y: usize| {
            let at = 54 + (h - 1 - y) * stride + x * 3;
            [out[at], out[at + 1], out[at + 2]]
        };
        assert_eq!(pixel(1, 0), [0, 0, 0], "the window's page left of the view");
        assert_eq!(pixel(2, 0), [0, 0, 255], "the frame's top at the view's top (red)");
        assert_eq!(pixel(4, 0), [0, 0, 255]);
        assert_eq!(pixel(2, 1), [255, 0, 0], "blue under it");
        assert_eq!(pixel(5, 0), [0, 0, 0], "clipped at x 5");
        // (Cut above, its corners are not its bounds': square.) Whole, they are round: the window's page shows there.
        std::fs::write(&path, &bmp).unwrap();
        composite_into_bmp(&path.to_string_lossy(), 1.0, &[on(Rect::new(2.0, 0.0, 4.0, 4.0), Rect::new(0.0, 0.0, 8.0, 4.0), 2.0, 0x0000_00FF)]).unwrap();
        let out = std::fs::read(&path).unwrap();
        let red = |x: usize, y: usize| out[54 + (h - 1 - y) * stride + x * 3 + 2];
        assert!(red(2, 0) < 160 && red(3, 0) > red(2, 0), "its corner is rounded: {} then {}", red(2, 0), red(3, 0));
        assert_eq!(pixel(4, 0), [0, 0, 255]);
        // Leaned to the side (a shear: x' = x + y / 4), its edge crosses the pixels: some of them are part view, part window.
        std::fs::write(&path, &bmp).unwrap();
        let mut lean: Turn = [0.0; 16];
        (lean[0], lean[4], lean[5], lean[10], lean[15]) = (1.0, 0.25, 1.0, 1.0, 1.0);
        let whole = Rect::new(2.0, 0.0, 4.0, 4.0);
        composite_into_bmp(&path.to_string_lossy(), 1.0, &[OnScreen { transform: Some(lean), ..on(whole, whole, 0.0, 0x0000_00FF) }]).unwrap();
        let out = std::fs::read(&path).unwrap();
        let blue = |x: usize, y: usize| out[54 + (h - 1 - y) * stride + x * 3];
        let edge: Vec<u8> = (1..4).map(|y| blue(2, y)).collect();
        assert!(edge.iter().any(|&v| v > 20 && v < 235), "its edge is smooth: {edge:?}");
        assert_eq!((blue(4, 2), blue(0, 2)), (255, 0));
        // A mirror: the same frame, darkened by the black under it.
        std::fs::write(&path, &bmp).unwrap();
        let all = Rect::new(2.0, 0.0, 4.0, 4.0);
        composite_into_bmp(&path.to_string_lossy(), 1.0, &[OnScreen { light: 0.5, ..on(all, all, 0.0, 0x0000_00FF) }]).unwrap();
        let out = std::fs::read(&path).unwrap();
        let dark = out[54 + (h - 1) * stride + 4 * 3 + 2];
        assert!((126..=128).contains(&dark), "half as bright: {dark}");
        // A thing of it given apart: the pixels from there alone, nothing behind them (the frame's second row on, blue).
        std::fs::write(&path, &bmp).unwrap();
        let place = Rect::new(0.0, 0.0, 4.0, 4.0);
        composite_into_bmp(&path.to_string_lossy(), 1.0, &[OnScreen { part: (1, 1, 2, 2), ..on(place, place, 0.0, 0) }]).unwrap();
        let out = std::fs::read(&path).unwrap();
        let at = |x: usize, y: usize| out[54 + (h - 1 - y) * stride + x * 3..][..3].to_vec();
        assert_eq!((at(0, 0), at(1, 1), at(2, 0), at(0, 2)), (vec![255, 0, 0], vec![255, 0, 0], vec![0, 0, 0], vec![0, 0, 0]));
        std::fs::remove_dir_all(&dir).ok();
    }
}
