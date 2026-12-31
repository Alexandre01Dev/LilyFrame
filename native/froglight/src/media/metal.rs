//! A decoder's picture on Metal without its pixels passing through the CPU: the planes of its IOSurface opened as textures,
//! and one pass of the graphics card that makes RGB of them in a surface of ours, which the engine shows as it shows a
//! WebGL canvas's (canvas_surfaces.rs). The arithmetic is `Picture::rgba`'s, in whole numbers: the same pixels to the bit,
//! whichever makes them. (Copied, each picture of 1280 x 720 held the window's thread for 6 ms, one of 3840 x 2160 for
//! nine times that. OpenGL has gl.rs.)
//!
//! The pass goes on a queue of ours: the engine's waits for it by a shared event before it reads the surface.

use crate::mac_text::{block, Block};
use crate::view_surface::objc::{autoreleased, msg, Id};
use crate::view_surface::Surface;
use lilyframe_host::media::player::Picture;
use lilyframe_host::view::SharedTexture;
use std::collections::{HashMap, VecDeque};
use std::ffi::{c_void, CString};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::Arc;

#[link(name = "Metal", kind = "framework")]
unsafe extern "C" {
    fn MTLCreateSystemDefaultDevice() -> Id;
}

#[link(name = "IOSurface", kind = "framework")]
unsafe extern "C" {
    fn IOSurfaceGetPlaneCount(s: *mut c_void) -> usize;
    fn IOSurfaceGetWidthOfPlane(s: *mut c_void, plane: usize) -> usize;
    fn IOSurfaceGetHeightOfPlane(s: *mut c_void, plane: usize) -> usize;
    fn IOSurfaceGetBytesPerElementOfPlane(s: *mut c_void, plane: usize) -> usize;
}

/// `Picture::rgba`, a pixel at a time: 16.16 fixed point, each chroma sample for its four pixels.
const SHADER: &str = "#include <metal_stdlib>
using namespace metal;
struct How { int4 rows[3]; int veiled; };
kernel void rgb(texture2d<uint, access::read> luma [[texture(0)]], texture2d<uint, access::read> chroma [[texture(1)]],
                texture2d<uint, access::read> veil [[texture(2)]], texture2d<float, access::write> out [[texture(3)]],
                constant How& how [[buffer(0)]], uint2 at [[thread_position_in_grid]]) {
    if (at.x >= out.get_width() || at.y >= out.get_height()) return;
    int l = int(luma.read(at).r);
    int2 c = int2(chroma.read(at / 2).rg);
    int3 v;
    for (int i = 0; i < 3; i++) v[i] = clamp((how.rows[i].x * l + how.rows[i].y * c.x + how.rows[i].z * c.y + how.rows[i].w) >> 16, 0, 255);
    int a = how.veiled == 0 ? 255 : int(veil.read(at).r);
    if (how.veiled == 2) v = a == 0 ? int3(0) : min((v * 255 + a / 2) / a, 255);
    out.write(float4(float3(v), float(a)) / 255.0, at);
}
";

/// What the shader is given: `How`.
#[repr(C)]
struct How {
    rows: [[i32; 4]; 3],
    veiled: i32,
    _to_sixteen: [i32; 3],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Size {
    width: usize,
    height: usize,
    depth: usize,
}

/// MTLPixelFormat's.
const R8_UINT: usize = 13;
const RG8_UINT: usize = 33;
const BGRA8: usize = 80;
/// MTLTextureUsage's.
const READ: usize = 1;
const WRITE: usize = 2;
/// MTLCommandBufferStatusCompleted.
const COMPLETED: usize = 4;
/// The pixels of a side a group of the pass works on.
const GROUP: usize = 16;
/// The most surfaces a film has: the one shown, those of the frames on their way, the next.
const MOST: usize = 6;

/// The shared event the engine waits for, and the last value promised (one a process: a host's, on the window's thread).
static EVENT: AtomicUsize = AtomicUsize::new(0);
static GIVEN: AtomicU64 = AtomicU64::new(0);
static ON_DONE: Block = block(done as *const c_void);

/// A pass over, on a thread of Metal's. One that failed raised no event (the graphics card was lost, another program's fault
/// stopped it): raised here, or the engine's queue, and the window with it, would wait for good.
unsafe extern "C" fn done(_: *const Block, buffer: Id) {
    let event = EVENT.load(SeqCst) as Id;
    if msg![usize; buffer, "status"] != COMPLETED && !event.is_null() {
        msg![(); event, "setSignaledValue:", GIVEN.load(SeqCst) => u64];
    }
}

/// A surface's memory, kept by whoever shows it.
struct Memory(Surface);
// SAFETY: an IOSurface is retained and released from any thread; it is only read through its own calls, which take a lock.
unsafe impl Send for Memory {}
unsafe impl Sync for Memory {}

struct Ours {
    memory: Arc<Memory>,
    /// The surface as a texture the pass writes in (retained).
    texture: Id,
    name: u64,
}

impl Drop for Ours {
    fn drop(&mut self) {
        msg![(); self.texture, "release"];
    }
}

#[derive(Default)]
struct Film {
    size: (u32, u32),
    surfaces: Vec<Ours>,
    /// The decoder's pictures still read, each until the event has its value: it draws the next in what is let go of.
    read: VecDeque<(u64, Arc<dyn Picture>)>,
}

/// The pass and its queue, of the window's thread.
pub struct Films {
    device: Id,
    queue: Id,
    pipeline: Id,
    event: Id,
    films: HashMap<String, Film>,
    names: u64,
}

// SAFETY: Metal's devices, queues, pipelines and events are used from any thread; made by one, then the window's alone.
unsafe impl Send for Films {}

static MADE: std::sync::OnceLock<std::sync::Mutex<Option<Option<Films>>>> = std::sync::OnceLock::new();

fn string(text: &str) -> Id {
    let text = CString::new(text).unwrap_or_default();
    msg![Id; crate::view_surface::objc::class(c"NSString"), "stringWithUTF8String:", text.as_ptr() => *const std::ffi::c_char]
}

impl Films {
    /// Those made ahead, by a thread of their own, from the first call on (`start`); None while they are not there, for the
    /// caller to copy the pixels meanwhile, and where Metal gives none. (The system compiles the shader the first time ever
    /// this program asks for it: 0.29 s of a window that stood still.)
    pub fn take() -> Option<Option<Films>> {
        MADE.get()?.lock().unwrap_or_else(|e| e.into_inner()).take()
    }

    /// Makes them ahead: as a film is opened, before its first picture.
    pub fn start() {
        static ASKED: std::sync::Once = std::sync::Once::new();
        ASKED.call_once(|| {
            let make = || drop(MADE.set(std::sync::Mutex::new(Some(Films::new()))));
            // (No thread: its pictures are copied.)
            let _ = std::thread::Builder::new().name("lilyframe-films".into()).spawn(make);
        });
    }

    /// None where Metal gives none of it.
    pub fn new() -> Option<Films> {
        autoreleased(|| {
            // SAFETY: Metal's own function; what it makes is ours to release.
            let device = unsafe { MTLCreateSystemDefaultDevice() };
            if device.is_null() {
                return None;
            }
            let none = std::ptr::null_mut::<Id>();
            let mut films = Films { device, queue: std::ptr::null_mut(), pipeline: std::ptr::null_mut(), event: std::ptr::null_mut(), films: HashMap::new(), names: 0 };
            let library = msg![Id; device, "newLibraryWithSource:options:error:", string(SHADER) => Id, std::ptr::null_mut() => Id, none => *mut Id];
            if library.is_null() {
                return None;
            }
            let function = msg![Id; library, "newFunctionWithName:", string("rgb") => Id];
            if !function.is_null() {
                films.pipeline = msg![Id; device, "newComputePipelineStateWithFunction:error:", function => Id, none => *mut Id];
                msg![(); function, "release"];
            }
            msg![(); library, "release"];
            films.queue = msg![Id; device, "newCommandQueue"];
            films.event = msg![Id; device, "newSharedEvent"];
            if films.pipeline.is_null() || films.queue.is_null() || films.event.is_null() {
                return None;
            }
            msg![(); films.event, "setSignaledValue:", GIVEN.load(SeqCst) => u64];
            // (Kept for good: a pass may end after its host.)
            EVENT.store(msg![Id; films.event, "retain"] as usize, SeqCst);
            Some(films)
        })
    }

    /// The film `key` is gone.
    pub fn forget(&mut self, key: &str) {
        self.films.remove(key);
    }

    /// A plane of a surface as a texture (autoreleased).
    fn plane(&self, surface: *mut c_void, plane: usize, size: (usize, usize), format: usize, usage: usize) -> Option<Id> {
        let descriptor = msg![Id; crate::view_surface::objc::class(c"MTLTextureDescriptor"), "texture2DDescriptorWithPixelFormat:width:height:mipmapped:",
            format => usize, size.0 => usize, size.1 => usize, false => bool];
        msg![(); descriptor, "setUsage:", usage => usize];
        let texture = msg![Id; self.device, "newTextureWithDescriptor:iosurface:plane:", descriptor => Id, surface => *mut c_void, plane => usize];
        (!texture.is_null()).then(|| msg![Id; texture, "autorelease"])
    }

    /// The picture's pixels in a surface no frame shows, and what to wait for before it is read. None when its own surface
    /// is not of planes of 8 bits, or a step was refused: its pixels are then copied.
    pub fn draw(&mut self, key: &str, picture: &Arc<dyn Picture>) -> Option<SharedTexture> {
        autoreleased(|| self.drawn(key, picture))
    }

    fn drawn(&mut self, key: &str, picture: &Arc<dyn Picture>) -> Option<SharedTexture> {
        let (surface, size) = (picture.surface(), picture.size());
        let (w, h) = (size.0 as usize, size.1 as usize);
        // SAFETY: the surface lives as long as the picture, which is kept while it is read.
        if surface.is_null() || w == 0 || h == 0 || !(2..=3).contains(&unsafe { IOSurfaceGetPlaneCount(surface) }) {
            return None;
        }
        // (A plane large enough for the picture, `bytes` a sample: its whole size.)
        let plane = |of: *mut c_void, plane: usize, bytes: usize, (w, h): (usize, usize)| {
            // SAFETY: a surface alive, a plane it has.
            unsafe {
                if plane >= IOSurfaceGetPlaneCount(of) || IOSurfaceGetBytesPerElementOfPlane(of, plane) != bytes {
                    return None;
                }
                let whole = (IOSurfaceGetWidthOfPlane(of, plane), IOSurfaceGetHeightOfPlane(of, plane));
                (whole.0 >= w && whole.1 >= h).then_some(whole)
            }
        };
        let luma = self.plane(surface, 0, plane(surface, 0, 1, (w, h))?, R8_UINT, READ)?;
        let chroma = self.plane(surface, 1, plane(surface, 1, 2, (w.div_ceil(2), h.div_ceil(2)))?, RG8_UINT, READ)?;
        let (veil, veiled) = match picture.veil() {
            None => (luma, 0),
            Some(v) if v.surface.is_null() => return None,
            Some(v) => (self.plane(v.surface, v.plane as usize, plane(v.surface, v.plane as usize, 1, (w, h))?, R8_UINT, READ)?, 1 + i32::from(v.premultiplied)),
        };
        // (Its size changed: a stream that goes to another definition.)
        if self.films.get(key).is_some_and(|f| f.size != size) {
            self.films.remove(key);
        }
        let free = self.films.get(key).and_then(|f| f.surfaces.iter().position(|s| !s.memory.0.in_use()));
        let at = match free {
            Some(at) => at,
            None => {
                let made = self.films.get(key).map_or(0, |f| f.surfaces.len());
                if made >= MOST {
                    return None;
                }
                let memory = Surface::new(size.0 as i32, size.1 as i32)?;
                let texture = msg![Id; self.plane(memory.raw(), 0, (w, h), BGRA8, WRITE)?, "retain"];
                self.names += 1;
                let film = self.films.entry(key.to_owned()).or_default();
                film.size = size;
                film.surfaces.push(Ours { memory: Arc::new(Memory(memory)), texture, name: self.names });
                made
            }
        };
        let how = How { rows: picture.colour().rows().map(|r| [r[0], r[1], r[2], r[3] * 255.0 + 0.5].map(|v| (v * 65536.0) as i32)), veiled, _to_sixteen: [0; 3] };
        let film = self.films.get_mut(key)?;
        let ours = &film.surfaces[at];
        let buffer = msg![Id; self.queue, "commandBuffer"];
        let pass = msg![Id; buffer, "computeCommandEncoder"];
        if buffer.is_null() || pass.is_null() {
            return None;
        }
        msg![(); pass, "setComputePipelineState:", self.pipeline => Id];
        for (i, texture) in [luma, chroma, veil, ours.texture].into_iter().enumerate() {
            msg![(); pass, "setTexture:atIndex:", texture => Id, i => usize];
        }
        msg![(); pass, "setBytes:length:atIndex:", (&raw const how).cast() => *const c_void, std::mem::size_of::<How>() => usize, 0 => usize];
        let groups = Size { width: w.div_ceil(GROUP), height: h.div_ceil(GROUP), depth: 1 };
        msg![(); pass, "dispatchThreadgroups:threadsPerThreadgroup:", groups => Size, Size { width: GROUP, height: GROUP, depth: 1 } => Size];
        msg![(); pass, "endEncoding"];
        let value = GIVEN.fetch_add(1, SeqCst) + 1;
        msg![(); buffer, "encodeSignalEvent:value:", self.event => Id, value => u64];
        msg![(); buffer, "addCompletedHandler:", &raw const ON_DONE => *const Block];
        msg![(); buffer, "commit"];
        film.read.push_back((value, picture.clone()));
        let over = msg![u64; self.event, "signaledValue"];
        while film.read.front().is_some_and(|(value, _)| *value <= over) {
            film.read.pop_front();
        }
        Some(SharedTexture { handle: ours.memory.0.raw() as u64, name: ours.name, ready: (self.event as u64, value), kept: Some(ours.memory.clone()) })
    }

    /// Waits for what was given: whether it is drawn (a test's).
    #[cfg(test)]
    pub fn wait(&self) -> bool {
        msg![bool; self.event, "waitUntilSignaledValue:timeoutMS:", GIVEN.load(SeqCst) => u64, 2_000 => u64]
    }

    /// The pixels last drawn for `key`, straight RGBA (a test's).
    #[cfg(test)]
    pub fn pixels(&self, key: &str, drawn: &SharedTexture) -> Option<Vec<u8>> {
        let film = self.films.get(key)?;
        let ours = film.surfaces.iter().find(|s| s.name == drawn.name)?;
        let (w, h) = (film.size.0 as usize, film.size.1 as usize);
        ours.memory.0.read(|bytes, stride| (0..h).flat_map(|y| bytes[y * stride..][..w * 4].as_chunks::<4>().0.iter().flat_map(|&[b, g, r, a]| [r, g, b, a])).collect())
    }
}

impl Drop for Films {
    fn drop(&mut self) {
        self.films.clear();
        for object in [self.pipeline, self.queue, self.event, self.device] {
            if !object.is_null() {
                msg![(); object, "release"];
            }
        }
    }
}
