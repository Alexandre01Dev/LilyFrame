//! macOS: the frames of a WebContentsView's page drawn in a page host of its own, shared with its window's process and
//! shown there (docs/electron-compat.md, "Windows").
//!
//! Each view's page runs in a FrogLight page host for its webContents' whole life (`--view-out`, view_out.rs), as
//! Chromium keeps a renderer per webContents: it draws with OpenGL into an `IOSurface` (a GL texture bound to it with
//! `CGLTexImageIOSurface2D`, the framebuffer FrogLight's renderer draws into), and the window shows that surface as the
//! contents of a Core Animation layer over its own page, at the view's bounds within its clip, in the views' paint
//! order (`Compositor`). Nothing is copied: both processes see the same memory.
//!
//! How a surface crosses: the window's process checks in a bootstrap service of its own (`Rendezvous`,
//! `org.lilyframe.views.<pid>`, Chromium's MachPortRendezvousServer's way); a page host looks it up and sends each
//! surface's mach port once per window (`SurfaceSender`), before the first frame that uses it. The window keeps a
//! surface only from the process at the other end of that view's link (the message's audit trailer against the link's
//! LOCAL_PEERPID). A global surface id (`kIOSurfaceIsGlobal`, `IOSurfaceLookup`) also works on Darwin 27 but is
//! deprecated: it is not used.
//!
//! How frames are kept whole: a page host has up to three surfaces (`Pool`). It draws into one the window does not
//! show and the system does not use (`IOSurfaceIsInUse`), waits for the GPU (`glFinish`), then says FRAME on the link.
//! The window shows the latest FRAME of each view, and gives back (RELEASE) the one it showed before and any it skipped:
//! a surface is never drawn into while it is on screen, and what is on screen is always a finished frame.

use std::collections::HashMap;
use std::ffi::{CString, c_char, c_void};

use lilyframe_host::draw::Rect;
use lilyframe_host::view_link::Frame;
use lilyframe_host::view_pages::{RemoteNews, ViewPages};

pub type Id = *mut c_void;
type Sel = *mut c_void;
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
    fn IOSurfaceGetBaseAddress(surface: IOSurfaceRef) -> *mut c_void;
    fn IOSurfaceLock(surface: IOSurfaceRef, options: u32, seed: *mut u32) -> i32;
    fn IOSurfaceUnlock(surface: IOSurfaceRef, options: u32, seed: *mut u32) -> i32;
    fn IOSurfaceIsInUse(surface: IOSurfaceRef) -> u8;
}

const LOCK_READ_ONLY: u32 = 1;
/// kCFNumberSInt32Type.
const CF_SINT32: isize = 3;

/// An IOSurface of ours (released when dropped): 32-bit BGRA, premultiplied, as Core Animation shows it.
pub struct Surface(IOSurfaceRef);

impl Surface {
    /// A new surface `w` by `h` pixels.
    pub fn new(w: i32, h: i32) -> Option<Surface> {
        let (w, h, bytes, format) = (w.max(1), h.max(1), 4i32, i32::from_be_bytes(*b"BGRA"));
        // SAFETY: CoreFoundation objects made and released here; IOSurfaceCreate copies the properties.
        unsafe {
            let dict = CFDictionaryCreateMutable(std::ptr::null(), 0, &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks);
            if dict.is_null() {
                return None;
            }
            for (key, value) in [(kIOSurfaceWidth, w), (kIOSurfaceHeight, h), (kIOSurfaceBytesPerElement, bytes), (kIOSurfacePixelFormat, format)] {
                let n = CFNumberCreate(std::ptr::null(), CF_SINT32, (&value as *const i32).cast());
                CFDictionarySetValue(dict, key, n);
                CFRelease(n);
            }
            let s = IOSurfaceCreate(dict);
            CFRelease(dict);
            (!s.is_null()).then_some(Surface(s))
        }
    }

    /// The surface a mach port names (the port's right stays the caller's).
    fn from_port(port: MachPort) -> Option<Surface> {
        // SAFETY: a port right of this task; the lookup retains what it answers.
        let s = unsafe { IOSurfaceLookupFromMachPort(port) };
        (!s.is_null()).then_some(Surface(s))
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

    /// Its pixels, locked for writing (a test's).
    #[cfg(test)]
    fn write(&self, f: impl FnOnce(&mut [u8], usize)) {
        unsafe {
            assert_eq!(IOSurfaceLock(self.0, 0, std::ptr::null_mut()), 0);
            let stride = IOSurfaceGetBytesPerRow(self.0);
            let base = IOSurfaceGetBaseAddress(self.0) as *mut u8;
            f(std::slice::from_raw_parts_mut(base, stride * self.height() as usize), stride);
            IOSurfaceUnlock(self.0, 0, std::ptr::null_mut());
        }
    }
}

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

// ---- OpenGL: a page host draws into its surfaces ----

#[link(name = "OpenGL", kind = "framework")]
unsafe extern "C" {
    fn CGLGetCurrentContext() -> *mut c_void;
    fn CGLTexImageIOSurface2D(ctx: *mut c_void, target: u32, internal: u32, w: i32, h: i32, format: u32, kind: u32, surface: IOSurfaceRef, plane: u32) -> i32;
    fn glGenTextures(n: i32, out: *mut u32);
    fn glDeleteTextures(n: i32, ids: *const u32);
    fn glBindTexture(target: u32, id: u32);
    fn glGenFramebuffers(n: i32, out: *mut u32);
    fn glDeleteFramebuffers(n: i32, ids: *const u32);
    fn glBindFramebuffer(target: u32, id: u32);
    fn glFramebufferTexture2D(target: u32, attachment: u32, textarget: u32, tex: u32, level: i32);
    fn glCheckFramebufferStatus(target: u32) -> u32;
    fn glGenRenderbuffers(n: i32, out: *mut u32);
    fn glDeleteRenderbuffers(n: i32, ids: *const u32);
    fn glBindRenderbuffer(target: u32, id: u32);
    fn glRenderbufferStorage(target: u32, format: u32, w: i32, h: i32);
    fn glFramebufferRenderbuffer(target: u32, attachment: u32, rbtarget: u32, rb: u32);
    fn glGetIntegerv(name: u32, out: *mut i32);
    fn glFinish();
}

const GL_TEXTURE_RECTANGLE: u32 = 0x84F5;
const GL_TEXTURE_BINDING_RECTANGLE: u32 = 0x84F6;
const GL_RGBA: u32 = 0x1908;
const GL_BGRA: u32 = 0x80E1;
const GL_UNSIGNED_INT_8_8_8_8_REV: u32 = 0x8367;
const GL_FRAMEBUFFER: u32 = 0x8D40;
const GL_FRAMEBUFFER_BINDING: u32 = 0x8CA6;
const GL_COLOR_ATTACHMENT0: u32 = 0x8CE0;
const GL_RENDERBUFFER: u32 = 0x8D41;
const GL_RENDERBUFFER_BINDING: u32 = 0x8CA7;
const GL_DEPTH24_STENCIL8: u32 = 0x88F0;
const GL_DEPTH_STENCIL_ATTACHMENT: u32 = 0x821A;
const GL_FRAMEBUFFER_COMPLETE: u32 = 0x8CD5;

/// Whether this thread draws with OpenGL (a page host draws its surfaces so; Metal would want a texture of its own).
pub fn gl_current() -> bool {
    // SAFETY: no argument.
    unsafe { !CGLGetCurrentContext().is_null() }
}

/// Waits for the GPU to finish what was asked of it: the frame drawn is whole in its surface.
pub fn finish() {
    // SAFETY: the current context's.
    unsafe { glFinish() };
}

/// One of a page host's surfaces, and the framebuffer that draws into it.
struct Slot {
    id: u32,
    io: Surface,
    tex: u32,
    fbo: u32,
    rbo: u32,
    w: i32,
    h: i32,
    /// Sent to the window, not given back yet.
    out: bool,
    /// Its port sent to the window this page host is linked to now.
    announced: bool,
}

impl Slot {
    fn make(id: u32, w: i32, h: i32) -> Result<Slot, String> {
        let io = Surface::new(w, h).ok_or("IOSurfaceCreate failed")?;
        let (mut tex, mut fbo, mut rbo) = (0u32, 0u32, 0u32);
        let (mut was_fbo, mut was_tex, mut was_rbo) = (0i32, 0i32, 0i32);
        // SAFETY: the current context's objects, made and bound here; the bindings put back as they were.
        unsafe {
            let ctx = CGLGetCurrentContext();
            if ctx.is_null() {
                return Err("no OpenGL context".into());
            }
            glGetIntegerv(GL_FRAMEBUFFER_BINDING, &mut was_fbo);
            glGetIntegerv(GL_TEXTURE_BINDING_RECTANGLE, &mut was_tex);
            glGetIntegerv(GL_RENDERBUFFER_BINDING, &mut was_rbo);
            glGenTextures(1, &mut tex);
            glBindTexture(GL_TEXTURE_RECTANGLE, tex);
            let bound = CGLTexImageIOSurface2D(ctx, GL_TEXTURE_RECTANGLE, GL_RGBA, w, h, GL_BGRA, GL_UNSIGNED_INT_8_8_8_8_REV, io.raw(), 0);
            glGenRenderbuffers(1, &mut rbo);
            glBindRenderbuffer(GL_RENDERBUFFER, rbo);
            // (A depth buffer is not optional: the engine tests depth, engine_render_target.cpp.)
            glRenderbufferStorage(GL_RENDERBUFFER, GL_DEPTH24_STENCIL8, w, h);
            glGenFramebuffers(1, &mut fbo);
            glBindFramebuffer(GL_FRAMEBUFFER, fbo);
            glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_RECTANGLE, tex, 0);
            glFramebufferRenderbuffer(GL_FRAMEBUFFER, GL_DEPTH_STENCIL_ATTACHMENT, GL_RENDERBUFFER, rbo);
            let status = glCheckFramebufferStatus(GL_FRAMEBUFFER);
            glBindFramebuffer(GL_FRAMEBUFFER, was_fbo as u32);
            glBindTexture(GL_TEXTURE_RECTANGLE, was_tex as u32);
            glBindRenderbuffer(GL_RENDERBUFFER, was_rbo as u32);
            if bound != 0 || status != GL_FRAMEBUFFER_COMPLETE {
                glDeleteFramebuffers(1, &fbo);
                glDeleteRenderbuffers(1, &rbo);
                glDeleteTextures(1, &tex);
                return Err(format!("a framebuffer on the surface: CGLTexImageIOSurface2D {bound}, status {status:#x}"));
            }
        }
        Ok(Slot { id, io, tex, fbo, rbo, w, h, out: false, announced: false })
    }

    fn free(&self) -> bool {
        !self.out && !self.io.in_use()
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        // SAFETY: our objects, deleted once; the context is current on the loop's thread.
        unsafe {
            glDeleteFramebuffers(1, &self.fbo);
            glDeleteRenderbuffers(1, &self.rbo);
            glDeleteTextures(1, &self.tex);
        }
    }
}

/// A page host's surfaces: up to three (one on screen, one on its way, one drawn into).
#[derive(Default)]
pub struct Pool {
    slots: Vec<Slot>,
    next: u32,
    /// Surfaces destroyed since the last frame (another size): the window lets go of them.
    dropped: Vec<u32>,
    drawing: Option<usize>,
}

pub const MAX_SURFACES: usize = 3;

impl Pool {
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
        if let Some(i) = self.slots.iter().position(|s| (s.w, s.h) == (w, h) && s.free()) {
            self.drawing = Some(i);
            return Ok(Some(self.slots[i].fbo));
        }
        if self.slots.len() >= MAX_SURFACES {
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

    /// The frame drawn into the surface acquired: whole (the GPU waited for), then on its way to the window. Its id and
    /// size, whether its port is still to be sent, and the surfaces dropped since the last frame.
    pub fn finish(&mut self) -> Option<(u32, i32, i32, bool, Vec<u32>)> {
        let i = self.drawing.take()?;
        finish();
        let dropped = std::mem::take(&mut self.dropped);
        let s = &mut self.slots[i];
        s.out = true;
        Some((s.id, s.w, s.h, !s.announced, dropped))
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

// ---- Core Animation: the window shows its views' surfaces ----

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
struct CGRect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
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
    fn sel_registerName(name: *const c_char) -> Sel;
    fn objc_msgSend();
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
        let f: unsafe extern "C" fn(Id, Sel $(, $t)*) -> $ret =
            unsafe { std::mem::transmute(objc_msgSend as unsafe extern "C" fn()) };
        #[allow(unused_unsafe)]
        let r = unsafe { f($obj, sel_registerName(concat!($sel, "\0").as_ptr().cast()) $(, $arg)*) };
        r
    }};
}

fn class(name: &std::ffi::CStr) -> Id {
    // SAFETY: a class name.
    unsafe { objc_getClass(name.as_ptr()) }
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
    content: Id,
}

impl Entry {
    fn new(container: Id) -> Entry {
        let clip = new_layer();
        msg![(); clip, "setMasksToBounds:", true => bool];
        let content = new_layer();
        if ROWS_GO_UP {
            let mut t = CATransform3D { m: [0.0; 16] };
            (t.m[0], t.m[5], t.m[10], t.m[15]) = (1.0, -1.0, 1.0, 1.0);
            msg![(); content, "setTransform:", t => CATransform3D];
        }
        msg![(); clip, "addSublayer:", content => Id];
        msg![(); container, "addSublayer:", clip => Id];
        Entry { clip, content }
    }

    fn remove(self) {
        msg![(); self.clip, "removeFromSuperlayer"];
        msg![(); self.content, "release"];
        msg![(); self.clip, "release"];
    }
}

/// What a view shows: its place, its colour, its frame (the surface's key and size).
#[derive(Clone, Debug, PartialEq)]
struct Shown {
    id: u64,
    bounds: Rect,
    clip: Rect,
    background: u32,
    surface: Option<(u32, i32, i32)>,
}

/// The window's compositor: its views' pages' frames over its own page, as Core Animation layers on its content
/// view's (sublayers draw over the layer's own contents: the window's page).
pub struct Compositor {
    container: Id,
    entries: Vec<Entry>,
    /// The surfaces each view's page host sent, by view and surface.
    surfaces: HashMap<(u64, u32), Surface>,
    /// The surface each view shows.
    showing: HashMap<u64, u32>,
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
            if let Some(before) = self.showing.insert(id, frame.surface)
                && before != frame.surface
            {
                give_back.push((id, before));
            }
            if self.trace && frame.input > 0 {
                let ms = lilyframe_host::view_link::now_us().saturating_sub(frame.input) as f64 / 1000.0;
                eprintln!("views: view {id} frame {} on screen {ms:.2} ms after the input it answers", frame.seq);
            }
        }
        let want: Vec<Shown> = pages
            .layers()
            .into_iter()
            .map(|l| {
                let surface = (l.id != 0)
                    .then(|| self.showing.get(&l.id).and_then(|s| self.surfaces.get(&(l.id, *s)).map(|io| (*s, io.width(), io.height()))))
                    .flatten();
                Shown { id: l.id, bounds: l.bounds, clip: l.clip, background: l.background, surface }
            })
            .collect();
        let changed = want != self.applied || size != self.size || scale != self.scale;
        if changed {
            self.apply(&want, size, scale);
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

    fn apply(&mut self, want: &[Shown], size: (f32, f32), scale: f32) {
        let ca = class(c"CATransaction");
        msg![(); ca, "begin"];
        msg![(); ca, "setDisableActions:", true => bool];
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
            msg![(); e.clip, "setFrame:", frame => CGRect];
            set_color(e.clip, s.background);
            match s.surface.and_then(|(key, _, _)| self.surfaces.get(&(s.id, key))) {
                Some(io) => {
                    let (w, h) = (io.width() as f64 / scale as f64, io.height() as f64 / scale as f64);
                    let at = CGRect { x: (s.bounds.x - shown.x) as f64, y: (s.bounds.y - shown.y) as f64, w, h };
                    msg![(); e.content, "setBounds:", CGRect { x: 0.0, y: 0.0, w, h } => CGRect];
                    msg![(); e.content, "setPosition:", CGPoint { x: at.x + w / 2.0, y: at.y + h / 2.0 } => CGPoint];
                    msg![(); e.content, "setContentsScale:", scale as f64 => f64];
                    msg![(); e.content, "setContents:", io.raw() => Id];
                    msg![(); e.content, "setHidden:", false => bool];
                }
                None => {
                    msg![(); e.content, "setContents:", std::ptr::null_mut() => Id];
                    msg![(); e.content, "setHidden:", true => bool];
                }
            }
        }
        msg![(); ca, "commit"];
        msg![(); ca, "flush"];
    }

    /// Each view's surface on screen, by view (for a capture).
    pub fn shown(&self) -> Vec<(Rect, Rect, u32, Option<&Surface>)> {
        self.applied
            .iter()
            .map(|s| (s.bounds, s.clip, s.background, s.surface.and_then(|(key, _, _)| self.surfaces.get(&(s.id, key)))))
            .collect()
    }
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

/// Draws `layers` (bottom to top: bounds, clip, colour, frame; window points) over the window's page captured in the
/// BMP at `path` (`scale` its pixels per point): the picture the screen shows, Core Animation's composition done on the
/// CPU. A BMP of 24 or 32 bits a pixel, its rows up or down.
pub fn composite_into_bmp(path: &str, scale: f32, layers: &[(Rect, Rect, u32, Option<&Surface>)]) -> Result<(), String> {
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
    for (bounds, clip, background, surface) in layers {
        let shown = bounds.intersect(clip);
        let (x0, y0) = ((shown.x * scale).round() as i32, (shown.y * scale).round() as i32);
        let (x1, y1) = (((shown.x + shown.w) * scale).round() as i32, ((shown.y + shown.h) * scale).round() as i32);
        let a = background & 0xFF;
        if a != 0 {
            let pre = |shift: u32| (((background >> shift) & 0xFF) * a / 255) as u8;
            let p = [pre(8), pre(16), pre(24), a as u8];
            for y in y0..y1 {
                for x in x0..x1 {
                    blend(x, y, p);
                }
            }
        }
        let Some(io) = surface else { continue };
        let (ox, oy) = ((bounds.x * scale).round() as i32, (bounds.y * scale).round() as i32);
        let (sw, sh) = (io.width(), io.height());
        io.read(|pixels, s_stride| {
            for y in y0.max(oy)..y1.min(oy + sh) {
                let sy = y - oy;
                let src_row = if ROWS_GO_UP { sh - 1 - sy } else { sy } as usize;
                for x in x0.max(ox)..x1.min(ox + sw) {
                    let at = src_row * s_stride + (x - ox) as usize * 4;
                    blend(x, y, [pixels[at], pixels[at + 1], pixels[at + 2], pixels[at + 3]]);
                }
            }
        });
    }
    std::fs::write(path, bmp).map_err(|e| format!("{path}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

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

    /// A view's page host linked again (the window told `viewRemote` once more) sends its surfaces anew at once: those
    /// that arrive in the turn its earlier link ends are its new link's, kept. (Before, the surfaces were taken first and
    /// the earlier link's forgotten after: its frames named surfaces the window no longer had.)
    #[test]
    fn a_page_host_linked_again_keeps_the_surfaces_it_sends_at_once() {
        let name = format!("org.lilyframe.views.test.{}.{}", std::process::id(), line!());
        let mut c = Compositor {
            container: new_layer(),
            entries: Vec::new(),
            surfaces: HashMap::new(),
            showing: HashMap::new(),
            applied: Vec::new(),
            size: (0.0, 0.0),
            scale: 0.0,
            rendezvous: Rendezvous::check_in_as(&name).unwrap(),
            trace: false,
        };
        let me = std::process::id() as i32;
        let sent = |surface: u32| Arrived { pid: me, view: 5, surface, io: Surface::new(4, 4).unwrap() };
        c.take(&[], vec![sent(1)], |_| Some(me));
        c.showing.insert(5, 1);
        c.take(&[5], vec![sent(1), sent(2)], |_| Some(me));
        assert!(c.surfaces.contains_key(&(5, 1)) && c.surfaces.contains_key(&(5, 2)), "the new link's");
        assert!(!c.showing.contains_key(&5), "nothing of the earlier link's shown");
        c.take(&[], vec![Arrived { pid: me + 1, ..sent(3) }], |_| Some(me));
        assert!(!c.surfaces.contains_key(&(5, 3)), "not from its page host");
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
        let layers = [(Rect::new(2.0, 0.0, 4.0, 4.0), Rect::new(0.0, 0.0, 5.0, 4.0), 0x00FF_00FF, Some(&io))];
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
        std::fs::remove_dir_all(&dir).ok();
    }
}
