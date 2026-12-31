//! The pictures of page hosts: surfaces in memory they share with this process (IOSurface), and the copies a view shows.
//!
//! A surface comes by a mach message, to one service for the process under a name nobody can guess; it counts only from the
//! number of a page host that is listened to, as the kernel says it (the message's audit trailer). What is in it, and all
//! that is said of it, is a site's word: every number is checked before a byte is read, a row is copied once, and what is
//! compared or shown is our copy. The mach part is after native/froglight/src/view_surface.rs, a program that cannot be linked.

use std::collections::VecDeque;
use std::ffi::{CString, c_char, c_void};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use super::host::lock;
use crate::picture::{MAX_DIRTY, Pixels, Rect, fewer};

type Port = u32;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(cf: *const c_void);
}

#[link(name = "IOSurface", kind = "framework")]
unsafe extern "C" {
    fn IOSurfaceLookupFromMachPort(port: Port) -> *mut c_void;
    fn IOSurfaceGetWidth(surface: *mut c_void) -> usize;
    fn IOSurfaceGetHeight(surface: *mut c_void) -> usize;
    fn IOSurfaceGetBytesPerRow(surface: *mut c_void) -> usize;
    fn IOSurfaceGetBytesPerElement(surface: *mut c_void) -> usize;
    fn IOSurfaceGetElementWidth(surface: *mut c_void) -> usize;
    fn IOSurfaceGetElementHeight(surface: *mut c_void) -> usize;
    fn IOSurfaceGetPlaneCount(surface: *mut c_void) -> usize;
    fn IOSurfaceGetPixelFormat(surface: *mut c_void) -> u32;
    fn IOSurfaceGetAllocSize(surface: *mut c_void) -> usize;
    fn IOSurfaceGetBaseAddress(surface: *mut c_void) -> *mut c_void;
    fn IOSurfaceLock(surface: *mut c_void, options: u32, seed: *mut u32) -> i32;
    fn IOSurfaceUnlock(surface: *mut c_void, options: u32, seed: *mut u32) -> i32;
    fn IOSurfaceGetUseCount(surface: *mut c_void) -> i32;
}

const LOCK_READ_ONLY: u32 = 1;
const BGRA: u32 = u32::from_be_bytes(*b"BGRA");
/// The most bytes in a surface.
const MOST_BYTES: usize = 256 << 20;
/// The longest side of a texture, on every Mac.
const MOST_SIDE: usize = 16_384;
/// The surfaces kept of a page host: its pool has four, twice while it is resized.
const KEPT: usize = 8;

/// A picture, 0xAARRGGBB premultiplied, its first row first, its size `page::pixels`'s.
pub struct Picture {
    pub canvas: Arc<Pixels>,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    /// Where it is not the last one taken; the whole for a document's first.
    pub dirty: Vec<Rect>,
}

/// A surface a page host sent.
pub struct Surface(*mut c_void);

// SAFETY: an IOSurface is used from any thread; this reference is its own.
unsafe impl Send for Surface {}
// SAFETY: as above; its pixels are read under its lock.
unsafe impl Sync for Surface {}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: our reference, given back once.
        unsafe { CFRelease(self.0) };
    }
}

/// A picture in the page host's own surface, for a program that draws from it: nothing is copied. The page host may write in it
/// meanwhile, and spoil its own picture. It has the surface back when this goes, which is when no frame that is still drawn has
/// it (`in_use`).
pub struct Given {
    pub surface: Arc<Surface>,
    /// Its whole size: its rows are the last first, as OpenGL draws them.
    pub whole: (u32, u32),
    /// What of it is the page's, from its first row and column.
    pub size: (u32, u32),
    _lease: Lease,
}

/// Said to the page host as it goes: the surface is its own again.
struct Lease(Box<dyn Fn() + Send + Sync>);

impl Drop for Lease {
    fn drop(&mut self) {
        (self.0)();
    }
}

impl Given {
    pub fn new(surface: Arc<Surface>, whole: (u32, u32), size: (u32, u32), back: Box<dyn Fn() + Send + Sync>) -> Given {
        Given { surface, whole, size, _lease: Lease(back) }
    }

    /// Whether a frame of this process may still be drawn from it (`IOSurfaceIncrementUseCount`).
    pub fn in_use(&self) -> bool {
        // SAFETY: a live surface; the count is this process's own.
        unsafe { IOSurfaceGetUseCount(self.surface.0) > 0 }
    }
}

impl Surface {
    /// The IOSurface, alive for as long as this is.
    pub fn raw(&self) -> *mut c_void {
        self.0
    }

    /// Whether it is what a page host makes, of that size: how many bytes are in its rows.
    pub fn check(&self, (width, height): (u32, u32)) -> Result<usize, String> {
        let (width, height) = (width as usize, height as usize);
        // SAFETY: a live surface; what these say of it was settled when it was made and does not change.
        unsafe {
            let is = (IOSurfaceGetWidth(self.0), IOSurfaceGetHeight(self.0));
            if is != (width, height) {
                return Err(format!("a surface of {} by {}, said to be {width} by {height}", is.0, is.1));
            }
            // (The kernel looks that the rows fit behind the surface's offset, but counts rows of elements: with elements
            // of 4 by 4 pixels, or planes, `height` rows pass the end of the memory though each number looks right.)
            let one = (IOSurfaceGetElementWidth(self.0), IOSurfaceGetElementHeight(self.0)) == (1, 1);
            let plain = IOSurfaceGetPlaneCount(self.0) == 0 && one && IOSurfaceGetBytesPerElement(self.0) == 4;
            if !plain || IOSurfaceGetPixelFormat(self.0) != BGRA {
                return Err("a surface of another kind".to_owned());
            }
            // (Metal does not refuse these three, it ends the process that makes a texture of them: ours.)
            let (stride, bytes) = (IOSurfaceGetBytesPerRow(self.0), IOSurfaceGetAllocSize(self.0));
            let drawn = width.max(height) <= MOST_SIDE && stride % 16 == 0 && IOSurfaceGetBaseAddress(self.0) as usize % 16 == 0;
            if !drawn {
                return Err(format!("a surface no graphics card takes: {width} by {height}, {stride} bytes a row"));
            }
            let fits = stride >= width * 4 && stride.checked_mul(height).is_some_and(|all| all <= bytes);
            if !fits || bytes > MOST_BYTES {
                return Err(format!("a surface of {bytes} bytes, {stride} a row"));
            }
            Ok(stride)
        }
    }

    /// The first `high` rows of the page and their first `wide` pixels, in `into`. The surface must be the one that was
    /// said, `said` large; its rows are the last first, as OpenGL draws them.
    pub fn copy(&self, said: (u32, u32), into: &mut [u32], (wide, high): (u32, u32)) -> Result<(), String> {
        let (width, height) = (said.0 as usize, said.1 as usize);
        let (wide, high) = (wide as usize, high as usize);
        if wide > width || high > height || wide == 0 || into.len() != wide * high {
            return Err(format!("a picture of {wide} by {high} is not in one of {width} by {height}"));
        }
        let stride = self.check(said)?;
        // SAFETY: locked while it is read; `height` rows of `stride` bytes are behind its address (above), of which `wide`
        // pixels are read, and `into` has as many. Its owner may write in it meanwhile, or empty it: the bytes are then
        // others, never missing. They are only copied here.
        unsafe {
            if IOSurfaceLock(self.0, LOCK_READ_ONLY, std::ptr::null_mut()) != 0 {
                return Err("a surface that cannot be locked".to_owned());
            }
            let base = IOSurfaceGetBaseAddress(self.0).cast::<u8>().cast_const();
            if !base.is_null() {
                for (y, row) in into.chunks_exact_mut(wide).enumerate() {
                    std::ptr::copy_nonoverlapping(base.add((height - 1 - y) * stride), row.as_mut_ptr().cast(), wide * 4);
                }
            }
            IOSurfaceUnlock(self.0, LOCK_READ_ONLY, std::ptr::null_mut());
            if base.is_null() { Err("a surface without memory".to_owned()) } else { Ok(()) }
        }
    }
}

/// The canvases of one view's page host: the last picture and one to draw the next in, a third while the application holds one.
#[derive(Default)]
pub struct Canvases {
    last: Option<(Arc<Pixels>, (u32, u32), f32)>,
    other: Option<Arc<Pixels>>,
}

impl Canvases {
    /// The picture in a surface `said` large, `size` of it; None: it is the last one again.
    pub fn draw(&mut self, surface: &Surface, said: (u32, u32), size: (u32, u32), scale: f32) -> Result<Option<Picture>, String> {
        let pixels = size.0 as usize * size.1 as usize;
        let mut canvas = self.other.take().filter(|c| c.len() == pixels).unwrap_or_default();
        if canvas.len() != pixels || Arc::get_mut(&mut canvas).is_none() {
            canvas = Arc::new(Pixels::room(pixels));
        }
        let drawn = Arc::get_mut(&mut canvas).ok_or("a canvas held twice")?;
        if let Err(why) = surface.copy(said, drawn, size) {
            self.other = Some(canvas);
            return Err(why);
        }
        let dirty = match &self.last {
            Some((last, was, at)) if (*was, *at) == (size, scale) => changes(last, drawn, size.0 as usize),
            _ => vec![Rect::whole(size.0, size.1)],
        };
        if dirty.is_empty() {
            self.other = Some(canvas);
            return Ok(None);
        }
        let picture = Picture { canvas: canvas.clone(), width: size.0, height: size.1, scale, dirty };
        self.other = self.last.replace((canvas, size, scale)).map(|(was, ..)| was);
        Ok(Some(picture))
    }
}

/// Where two pictures of one size, `wide` pixels a row, are not the same: bands of rows, each as wide as what changed in it.
fn changes(before: &[u32], after: &[u32], wide: usize) -> Vec<Rect> {
    /// Rows that did not change between two that did, still one band.
    const GAP: usize = 16;
    // Top, bottom, left, right; the ends are past the last.
    let mut bands: Vec<[usize; 4]> = Vec::new();
    for (y, (was, is)) in before.chunks_exact(wide).zip(after.chunks_exact(wide)).enumerate() {
        if was == is {
            continue;
        }
        let differs = |x: &usize| was[*x] != is[*x];
        match bands.last_mut().filter(|b| y - b[1] <= GAP) {
            // (Only what is outside the band so far is looked at: a page that changes everywhere costs no more.)
            Some(band) => {
                band[1] = y + 1;
                band[2] = (0..band[2]).find(differs).unwrap_or(band[2]);
                band[3] = (band[3]..wide).rev().find(differs).map_or(band[3], |x| x + 1);
            }
            None => {
                let (left, right) = ((0..wide).find(differs).unwrap_or(0), (0..wide).rev().find(differs).unwrap_or(wide - 1));
                bands.push([y, y + 1, left, right + 1]);
            }
        }
    }
    let rect = |[top, bottom, left, right]: [usize; 4]| Rect {
        x: left as u32,
        y: top as u32,
        width: (right - left) as u32,
        height: (bottom - top) as u32,
    };
    fewer(bands.into_iter().map(rect).collect(), MAX_DIRTY)
}

// ---- Mach: how a surface comes ----

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct MachHeader {
    bits: u32,
    size: u32,
    remote: Port,
    local: Port,
    voucher: Port,
    id: i32,
}

#[repr(C, packed(4))]
#[derive(Clone, Copy, Default)]
struct PortDescriptor {
    name: Port,
    pad1: u32,
    pad2: u16,
    disposition: u8,
    kind: u8,
}

/// froglight's: a surface's port, which of its surfaces it is, and which view's (one for each page host here: not read).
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

const MESSAGE_BYTES: usize = std::mem::size_of::<SurfaceMessage>();

/// A message received: room for the trailer the kernel puts after it.
#[repr(C, align(8))]
struct Received {
    message: SurfaceMessage,
    trailer: [u32; 40],
}

unsafe extern "C" {
    static bootstrap_port: Port;
    static mach_task_self_: Port;
    fn bootstrap_check_in(bootstrap: Port, service: *const c_char, out: *mut Port) -> i32;
    fn mach_msg(m: *mut MachHeader, option: i32, sent: u32, room: u32, port: Port, timeout: u32, notify: Port) -> i32;
    fn mach_msg_destroy(message: *mut MachHeader);
    fn mach_port_set_attributes(task: Port, name: Port, flavor: i32, info: *mut u32, count: u32) -> i32;
    fn arc4random_buf(into: *mut c_void, bytes: usize);
}

/// MACH_RCV_MSG, with the sender's audit token after the message: MACH_RCV_TRAILER_ELEMENTS(MACH_RCV_TRAILER_AUDIT).
const RECEIVE: i32 = 0x2 | 3 << 24;
const RCV_TOO_LARGE: i32 = 0x1000_4004;
const RCV_INTERRUPTED: i32 = 0x1000_4005;
const BITS_COMPLEX: u32 = 0x8000_0000;
const PORT_LIMITS: i32 = 1;
/// MACH_MSG_TYPE_PORT_SEND: a right to send, the only kind that names a surface.
const RIGHT_TO_SEND: u8 = 17;
/// 'LFVS': a view's surface.
const MESSAGE_ID: i32 = 0x4C46_5653;
/// The audit trailer's size, and where the sender's number is in it, in words: type, size, seqno, the security token's two,
/// then the audit token's eight, of which it is the sixth.
const TRAILER_BYTES: u32 = 52;
const TRAILER_PID: usize = 10;

/// `N` bytes nobody can guess, in hexadecimal.
pub fn secret<const N: usize>() -> String {
    let mut bytes = [0u8; N];
    // SAFETY: a buffer of `N` bytes; the call cannot fail.
    unsafe { arc4random_buf(bytes.as_mut_ptr().cast(), N) };
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The service of this process, to which every page host sends its surfaces.
pub struct Service {
    port: Port,
    name: String,
    listened: Mutex<Vec<Listened>>,
    came: Condvar,
}

/// A page host listened to, and the surfaces it sent, the oldest first.
struct Listened {
    pid: i32,
    serial: u64,
    surfaces: VecDeque<(u32, Arc<Surface>)>,
}

/// (Not a OnceLock: what the system refused once is asked again for the next page.)
static SERVICE: Mutex<Option<&'static Service>> = Mutex::new(None);

impl Service {
    pub fn the() -> Result<&'static Service, String> {
        let mut there = lock(&SERVICE);
        if let Some(service) = *there {
            return Ok(service);
        }
        // Not our number, which anybody can look a name up by: 128 random bits.
        let name = format!("org.lilyframe.embed.{}", secret::<16>());
        let asked = CString::new(name.as_str()).map_err(|e| e.to_string())?;
        let mut port = 0;
        // SAFETY: this task's bootstrap port, a text that ends with a zero, an out port.
        let refused = unsafe { bootstrap_check_in(bootstrap_port, asked.as_ptr(), &mut port) };
        if refused != 0 {
            return Err(format!("the system gives no way to share pictures with a page of the web ({refused:#x})"));
        }
        // (Room for the surfaces of many page hosts at once: a sender does not wait.)
        let mut limit = 256u32;
        // SAFETY: our right to receive; the port's limits are one number.
        unsafe { mach_port_set_attributes(mach_task_self_, port, PORT_LIMITS, &mut limit, 1) };
        // Never given back: it lives as long as the process, as its thread does.
        let service: &'static Service =
            Box::leak(Box::new(Service { port, name, listened: Mutex::new(Vec::new()), came: Condvar::new() }));
        std::thread::Builder::new()
            .name("lilyframe web surfaces".into())
            .stack_size(256 << 10)
            .spawn(|| {
                service.receive();
                // (The port is dead: the next page makes another service.)
                *lock(&SERVICE) = None;
            })
            .map_err(|e| format!("a thread for the pictures of the web: {e}"))?;
        *there = Some(service);
        Ok(service)
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// Takes the surfaces of the process `pid`, which nobody has waited for: its number is still its own.
    pub fn listen(&'static self, pid: i32) -> Arrivals {
        static SERIAL: AtomicU64 = AtomicU64::new(1);
        let serial = SERIAL.fetch_add(1, Ordering::Relaxed);
        lock(&self.listened).push(Listened { pid, serial, surfaces: VecDeque::new() });
        Arrivals { service: self, serial }
    }

    /// Empties the port for as long as it lives.
    fn receive(&self) {
        loop {
            let mut got = Received { message: SurfaceMessage::default(), trailer: [0; 40] };
            let room = std::mem::size_of::<Received>() as u32;
            // SAFETY: a buffer of `room` bytes, and our right to receive.
            let failed = unsafe { mach_msg(&raw mut got.message.header, RECEIVE, 0, room, self.port, 0, 0) };
            match failed {
                0 => {}
                // (A message that is not ours, which the kernel destroyed; a signal of the application's.)
                RCV_TOO_LARGE | RCV_INTERRUPTED => continue,
                _ => return,
            }
            if let Some((pid, surface, port)) = read(&got)
                && lock(&self.listened).iter().any(|l| l.pid == pid)
            {
                // SAFETY: a right to send of this task's, by the message; the lookup retains what it gives.
                let found = unsafe { IOSurfaceLookupFromMachPort(port) };
                if !found.is_null() {
                    self.keep(pid, surface, Surface(found));
                }
            }
            // Every right the message brought is given back, whatever it is and however it was called: a sender that puts
            // others in it would otherwise fill this process with ports.
            // SAFETY: the message received in our buffer, destroyed once; nothing of it is used after.
            unsafe { mach_msg_destroy(&raw mut got.message.header) };
        }
    }

    fn keep(&self, pid: i32, id: u32, surface: Surface) {
        let mut let_go = Vec::new();
        let mut listened = lock(&self.listened);
        if let Some(of) = listened.iter_mut().find(|l| l.pid == pid) {
            if let Some(at) = of.surfaces.iter().position(|(i, _)| *i == id) {
                let_go.extend(of.surfaces.remove(at));
            }
            if of.surfaces.len() == KEPT {
                let_go.extend(of.surfaces.pop_front());
            }
            of.surfaces.push_back((id, Arc::new(surface)));
        }
        drop(listened);
        self.came.notify_all();
        // (Released here, out of the lock.)
        drop(let_go);
    }
}

/// Who sent a message, which of its surfaces it says it is, and the port; None: it is not one of froglight's.
fn read(got: &Received) -> Option<(i32, u32, Port)> {
    let m = got.message;
    let (bits, size, id, descriptors) = (m.header.bits, m.header.size, m.header.id, m.descriptors);
    let ours = bits & BITS_COMPLEX != 0 && size as usize == MESSAGE_BYTES && id == MESSAGE_ID && descriptors == 1;
    // (A port's descriptor is of kind 0. With a right to receive in it, giving it back as a right to send would leave it.)
    let port = m.port.kind == 0 && m.port.disposition == RIGHT_TO_SEND;
    let audited = got.trailer[1] >= TRAILER_BYTES;
    (ours && port && audited).then(|| (got.trailer[TRAILER_PID] as i32, m.surface, m.port.name))
}

/// What one page host sent.
pub struct Arrivals {
    service: &'static Service,
    serial: u64,
}

impl Arrivals {
    /// The surface it calls `surface`; None: it did not come within `most`, or the page host is over.
    pub fn wait(&self, surface: u32, most: Duration) -> Option<Arc<Surface>> {
        let until = Instant::now() + most;
        let mut listened = lock(&self.service.listened);
        loop {
            let of = listened.iter().find(|l| l.serial == self.serial)?;
            if let Some((_, found)) = of.surfaces.iter().find(|(id, _)| *id == surface) {
                return Some(found.clone());
            }
            let left = until.checked_duration_since(Instant::now()).filter(|left| !left.is_zero())?;
            let waited = self.service.came.wait_timeout(listened, left);
            listened = waited.unwrap_or_else(std::sync::PoisonError::into_inner).0;
        }
    }

    /// The page host let go of these.
    pub fn forget(&self, surfaces: &[u32]) {
        if surfaces.is_empty() {
            return;
        }
        let mut let_go = VecDeque::new();
        if let Some(of) = lock(&self.service.listened).iter_mut().find(|l| l.serial == self.serial) {
            (let_go, of.surfaces) = std::mem::take(&mut of.surfaces).into_iter().partition(|(id, _)| surfaces.contains(id));
        }
        // (Released here, out of the lock.)
        drop(let_go);
    }

    /// Its number is not listened to any more: said before the system may use it again. Whoever waits stops.
    pub fn end(&self) {
        let mut listened = lock(&self.service.listened);
        let gone = listened.iter().position(|l| l.serial == self.serial).map(|at| listened.swap_remove(at));
        drop(listened);
        self.service.came.notify_all();
        drop(gone);
    }
}

impl Drop for Arrivals {
    fn drop(&mut self) {
        self.end();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: u32, y: u32, width: u32, height: u32) -> Rect {
        Rect { x, y, width, height }
    }

    #[test]
    fn what_changed_is_found_and_all_of_it() {
        let (wide, high) = (50usize, 100usize);
        let before = vec![1u32; wide * high];
        assert_eq!(changes(&before, &before, wide), vec![]);
        let with = |points: &[(usize, usize)]| {
            let mut after = before.clone();
            points.iter().for_each(|(x, y)| after[y * wide + x] = 2);
            changes(&before, &after, wide)
        };
        assert_eq!(with(&[(7, 5)]), vec![rect(7, 5, 1, 1)]);
        assert_eq!(with(&[(0, 0), (49, 99)]).len(), 2);
        assert_eq!(with(&[(7, 5), (3, 6), (20, 8)]), vec![rect(3, 5, 18, 4)]);
        assert_eq!(changes(&before, &vec![2; wide * high], wide), vec![rect(0, 0, 50, 100)]);
        // Every point that changed is in what is said, however many bands there are.
        let points: Vec<(usize, usize)> = (0..40).map(|i| (i * 37 % wide, i * 61 % high)).collect();
        let said = with(&points);
        assert!(said.len() <= MAX_DIRTY);
        for (x, y) in points.iter().map(|&(x, y)| (x as u32, y as u32)) {
            assert!(said.iter().any(|r| x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height), "{x} {y} in {said:?}");
        }
    }

    #[test]
    fn a_secret_is_long_and_another_each_time() {
        let (a, b) = (secret::<32>(), secret::<32>());
        assert!(a.len() == 64 && a != b && a.bytes().all(|c| c.is_ascii_hexdigit()), "{a}");
    }
}
