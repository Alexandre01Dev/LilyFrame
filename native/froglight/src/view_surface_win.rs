//! Windows: a page host's frames, shared with its view's window on the GPU (view_out.rs; macOS's are IOSurfaces,
//! view_surface.rs). The page is drawn into a target of the page host's own; each frame whole there is copied into a
//! texture shared under a name both processes make from their link (`view_link::surface_name`), guarded by a keyed mutex
//! (the engine's `engine_share_framebuffer`), and the window takes a copy of its own (`engine_take_shared_texture`,
//! view_pages.rs) and says so: the next frame then has the texture again. Neither waits for the other.

use std::sync::OnceLock;
use std::time::Instant;

use crate::engine::{Engine, c};

/// The engine, for the loop's thread alone, which every call here is made on.
struct Draws(&'static Engine);

// SAFETY: set once, and only called on the loop's thread (a page host's surfaces are its loop's).
unsafe impl Send for Draws {}
// SAFETY: as above.
unsafe impl Sync for Draws {}

static ENGINE: OnceLock<Draws> = OnceLock::new();

/// Whether a page host can share its frames through this engine and the graphics API it runs on: kept for the pool then.
pub fn use_engine(e: &'static Engine) -> bool {
    let o = &e.optional;
    // SAFETY: the engine's export, the engine started; a static string.
    let api = unsafe { std::ffi::CStr::from_ptr((e.render_api_version)()) }.to_string_lossy().into_owned();
    let can = o.engine_share_framebuffer.is_some() && o.engine_create_render_target_ex.is_some() && api.starts_with("Direct3D 11");
    if can {
        let _ = ENGINE.set(Draws(e));
    }
    can
}

/// Whether this thread draws frames another process shows.
pub fn gl_current() -> bool {
    ENGINE.get().is_some()
}

/// Whether this process draws into surfaces its window shows.
pub fn can_draw() -> bool {
    gl_current()
}

/// What tells the window a page host's surfaces came from it: here they are found by their link's own name.
pub struct SurfaceSender;

/// A frame's pixels read back: four bytes each, premultiplied, the bottom row first.
pub struct Surface {
    pixels: Vec<u8>,
    stride: usize,
}

impl Surface {
    /// Its pixels, and the bytes of a row.
    pub fn read<R>(&self, f: impl FnOnce(&[u8], usize) -> R) -> Option<R> {
        Some(f(&self.pixels, self.stride))
    }
}

/// The last frame's pixels, for another thread.
pub struct Shot {
    pub io: Surface,
}

impl SurfaceSender {
    pub fn look_up(_: &str) -> Result<SurfaceSender, String> {
        Ok(SurfaceSender)
    }

    pub fn send(&self, _: u64, _: u32, _: &Surface) -> bool {
        true
    }
}

type Done = Box<dyn FnOnce(bool) + Send>;

/// Nothing is waited for: the keyed mutex has the window's copy made after the frame's, whatever the GPU still has to do.
pub struct GpuWaiter;

impl GpuWaiter {
    pub fn start() -> Option<GpuWaiter> {
        Some(GpuWaiter)
    }

    pub fn after(&self, done: Done) {
        done(true);
    }
}

pub fn finish() {}

/// (Windows keeps no process from working for being out of sight.)
pub struct Awake;

impl Awake {
    pub fn start() -> Awake {
        Awake
    }
}

/// The target the page is drawn into, and the texture its frames are shared in: one of each. The window takes a frame as
/// soon as it hears of it, long before the next one is due.
#[derive(Default)]
pub struct Pool {
    /// What its link's surfaces are named from.
    link: String,
    target: Option<Target>,
    id: u32,
    /// Shared, not taken by the window yet.
    out: bool,
    drawing: bool,
    dropped: Vec<u32>,
}

struct Target {
    fbo: u32,
    color: u32,
    depth: u32,
    w: i32,
    h: i32,
}

impl Target {
    fn make(w: i32, h: i32) -> Result<Target, String> {
        let e = ENGINE.get().ok_or("no engine that shares frames")?.0;
        let create = e.optional.engine_create_render_target_ex.ok_or("the engine makes no target")?;
        let (mut fbo, mut color, mut depth) = (0u32, 0u32, 0u32);
        // SAFETY: the engine's export on the loop's thread; three out values.
        if unsafe { create(w, h, 1, 0, 1, &mut fbo, &mut color, &mut depth) } != 0 || fbo == 0 {
            return Err(format!("the engine made no target of {w} by {h}"));
        }
        Ok(Target { fbo, color, depth, w, h })
    }
}

impl Drop for Target {
    fn drop(&mut self) {
        if let Some(destroy) = ENGINE.get().and_then(|e| e.0.optional.engine_destroy_render_target_ex) {
            // SAFETY: a target of ours, destroyed once, on the loop's thread.
            unsafe { destroy(self.fbo, self.color, self.depth) };
        }
    }
}

impl Pool {
    pub fn of_link(link: String) -> Pool {
        Pool { link, ..Pool::default() }
    }

    /// A framebuffer `w` by `h` to draw the next frame into (None: the window has not taken the last one yet).
    pub fn acquire(&mut self, w: i32, h: i32) -> Result<Option<u32>, String> {
        self.drawing = false;
        if self.out {
            return Ok(None);
        }
        if self.target.as_ref().is_some_and(|t| (t.w, t.h) != (w, h)) {
            self.dropped.push(self.id);
            self.target = None;
        }
        if self.target.is_none() {
            self.target = Some(Target::make(w, h)?);
            self.id += 1;
        }
        self.drawing = true;
        Ok(self.target.as_ref().map(|t| t.fbo))
    }

    pub fn held_by(&self) -> String {
        format!(" {}{}", self.id, if self.out { "out" } else { "free" })
    }

    /// Whether the window has the last frame still to take.
    pub fn full(&self) -> bool {
        self.out
    }

    /// The frame drawn into the target shared: its surface's id and size, no word of it to be sent apart, and the surfaces
    /// dropped since the last frame. None when it could not be.
    pub fn finish(&mut self) -> Option<(u32, i32, i32, bool, Vec<u32>)> {
        if !std::mem::take(&mut self.drawing) {
            return None;
        }
        let e = ENGINE.get()?.0;
        let share = e.optional.engine_share_framebuffer?;
        let t = self.target.as_ref()?;
        // SAFETY: the engine's exports on the loop's thread; the name lives through the call.
        let shared = |id: u32| unsafe {
            (e.engine_bind_framebuffer_no_clear)(t.fbo);
            share(c(&lilyframe_host::view_link::surface_name(&self.link, id)).as_ptr(), t.w, t.h)
        };
        // (Never taken: by a window that is gone. A texture of another name then, for the one there is now.)
        let mut answer = shared(self.id);
        if answer == 1 {
            self.dropped.push(self.id);
            self.id += 1;
            answer = shared(self.id);
        }
        if answer != 0 {
            return None;
        }
        self.out = true;
        Some((self.id, t.w, t.h, false, std::mem::take(&mut self.dropped)))
    }

    /// A page at rest nobody sees has nothing of its frames: the next one is drawn as soon as it is seen again.
    pub fn trim(&mut self, hidden: bool) -> Vec<u32> {
        if hidden && self.target.is_some() {
            self.dropped.push(self.id);
            self.target = None;
            (self.out, self.drawing) = (false, false);
            if let Some(share) = ENGINE.get().and_then(|e| e.0.optional.engine_share_framebuffer) {
                // SAFETY: the engine's export on the loop's thread: an empty name lets go of what is shared.
                unsafe { share(c"".as_ptr(), 0, 0) };
            }
        }
        std::mem::take(&mut self.dropped)
    }

    pub fn rest(&mut self, _: Instant) -> Vec<u32> {
        std::mem::take(&mut self.dropped)
    }

    /// (Found by its name: none is sent, `finish`.)
    pub fn surface(&self, _: u32) -> Option<&Surface> {
        None
    }

    /// The frame drawn last, read back from the GPU: a few milliseconds.
    pub fn last(&self) -> Option<Shot> {
        let e = ENGINE.get()?.0;
        let read = e.optional.engine_read_framebuffer?;
        let t = self.target.as_ref()?;
        let stride = t.w.max(0) as usize * 4;
        let mut pixels = vec![0u8; stride * t.h.max(0) as usize];
        // SAFETY: the engine's exports on the loop's thread; room for every pixel of the target.
        let done = unsafe {
            (e.engine_bind_framebuffer_no_clear)(t.fbo);
            read(pixels.as_mut_ptr(), t.w, t.h)
        };
        (done == 0).then_some(Shot { io: Surface { pixels, stride } })
    }

    pub fn announced(&mut self, _: u32, sent: bool) {
        self.out &= sent;
    }

    /// The window has taken the frame in surface `id`.
    pub fn release(&mut self, id: u32) {
        if id == self.id {
            self.out = false;
        }
    }

    /// Another window (or none): what the last one had not taken is nobody's.
    pub fn new_window(&mut self) {
        self.out = false;
        self.dropped.clear();
    }
}

