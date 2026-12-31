//! The surfaces a page's WebGL is handed over in (macOS): IOSurfaces of this process that ANGLE draws in, on a Metal queue of
//! its own, and that the engine opens as textures. A canvas has a few, taken in turn: one that a frame may still be drawn
//! from says so (`IOSurfaceIncrementUseCount`), and ANGLE takes another (lilyframe-webgl's `turn`).

use std::ffi::c_void;

use lilyframe_host::view::SharedTexture;

use crate::engine::Engine;

#[link(name = "IOSurface", kind = "framework")]
unsafe extern "C" {
    fn IOSurfaceIncrementUseCount(surface: *mut c_void);
    fn IOSurfaceDecrementUseCount(surface: *mut c_void);
}

/// The frames the engine's Metal backend sends before it waits for the first of them (its `kMaxFramesInFlight`).
const IN_FLIGHT: u64 = 3;
/// How many frames a texture that is shown no more is kept for: its surface comes back a few frames later.
const KEPT_FOR: u64 = 60;

struct Opened {
    key: String,
    /// The surface, kept alive with it.
    of: SharedTexture,
    size: (u32, u32),
    texture: u32,
    /// The canvas's picture now; otherwise `left` is how many frames were sent when it stopped being, and `until` the
    /// graphics card's number for the last of them (`Progress`).
    shown: bool,
    left: u64,
    until: u64,
    /// Said to be in use.
    held: bool,
    /// Its canvas is gone, or shows pixels again.
    gone: bool,
}

/// How far the graphics card is (`engine_frame_progress`): the number of the last work sent, and of the last it is done with.
#[derive(Clone, Copy, Debug, Default)]
pub struct Progress {
    pub sent: u64,
    pub finished: u64,
}

impl Progress {
    /// None where the engine does not say.
    pub fn now(e: &Engine) -> Option<Progress> {
        let ask = e.optional.engine_frame_progress?;
        let mut p = Progress::default();
        // SAFETY: the engine's export on its thread; two out values.
        (unsafe { ask(&mut p.sent, &mut p.finished) } == 0).then_some(p)
    }
}

#[derive(Default)]
pub struct Surfaces {
    opened: Vec<Opened>,
    sent: u64,
    /// The graphics card's number for the last frame sent, where it is known.
    last: Option<u64>,
}

/// The engine's texture of `surface` (an IOSurfaceRef, alive), or None where it opens none.
pub fn open(e: &Engine, surface: u64, size: (u32, u32)) -> Option<u32> {
    let open = e.optional.engine_open_shared_texture?;
    let mut texture = 0;
    // SAFETY: the engine's export on its thread; the surface is alive; one out value.
    let opened = unsafe { open(surface, size.0 as i32, size.1 as i32, &mut texture) } == 0;
    (opened && texture != 0).then_some(texture)
}

/// Whether the engine shows such surfaces: it has both functions, and opens one of a pixel (its OpenGL does not).
pub fn opens(e: &Engine, window: i32) -> bool {
    if e.optional.engine_wait_shared_event.is_none() {
        return false;
    }
    let Some(surface) = crate::view_surface::Surface::new(1, 1) else { return false };
    let Some(texture) = open(e, surface.raw() as u64, (1, 1)) else { return false };
    // SAFETY: the texture just made, drawn by no frame.
    unsafe { (e.texture_delete)(texture, window) };
    true
}

impl Surfaces {
    /// The texture of `given`, the picture of the canvas `key` from now on, made by `open` when it has none. None where the
    /// engine does not open it.
    pub fn show(
        &mut self,
        key: &str,
        size: (u32, u32),
        given: &SharedTexture,
        open: impl FnOnce() -> Option<u32>,
    ) -> Option<u32> {
        let known = self.opened.iter().position(|o| o.of.name == given.name && !o.gone && o.key == key && o.size == size);
        if let Some(at) = known
            && self.opened[at].shown
        {
            return Some(self.opened[at].texture);
        }
        let at = match known {
            Some(at) => at,
            None => {
                let texture = open()?;
                self.opened.push(Opened {
                    key: key.to_owned(),
                    of: given.clone(),
                    size,
                    texture,
                    shown: false,
                    left: 0,
                    until: u64::MAX,
                    held: false,
                    gone: false,
                });
                self.opened.len() - 1
            }
        };
        self.leave(key, false);
        let it = &mut self.opened[at];
        it.shown = true;
        if !std::mem::replace(&mut it.held, true) {
            // SAFETY: alive: `of` keeps it.
            unsafe { IOSurfaceIncrementUseCount(it.of.handle as *mut c_void) };
        }
        Some(it.texture)
    }

    /// The canvas `key` shows none of its surfaces from the next frame on; `gone`: nor later.
    pub fn leave(&mut self, key: &str, gone: bool) {
        for o in self.opened.iter_mut().filter(|o| o.key == key) {
            if std::mem::take(&mut o.shown) {
                (o.left, o.until) = (self.sent, self.last.unwrap_or(u64::MAX));
            }
            o.gone |= gone;
        }
    }

    /// Whether one is held that no frame to come draws.
    pub fn waiting(&self) -> bool {
        self.opened.iter().any(|o| o.held && !o.shown)
    }

    /// Those the graphics card is done with are let go of, before the page draws its next picture: it draws in one of them
    /// rather than in one more. (Counted in frames alone, three were held behind the one shown, of the window's size each.)
    pub fn finished(&mut self, now: Progress) {
        for o in self.opened.iter_mut().filter(|o| !o.shown && o.until <= now.finished) {
            o.release();
        }
    }

    /// A frame was given to the graphics card: those it can no longer be drawing are let go of. The textures to delete.
    pub fn frame_sent(&mut self, now: Option<Progress>) -> Vec<u32> {
        self.sent += 1;
        self.last = now.map(|p| p.sent);
        if let Some(now) = now {
            self.finished(now);
        }
        let (sent, mut none) = (self.sent, Vec::new());
        self.opened.retain_mut(|o| {
            if o.shown || o.left + IN_FLIGHT > sent {
                return true;
            }
            o.release();
            let kept = !o.gone && o.left + KEPT_FOR > sent;
            if !kept {
                none.push(o.texture);
            }
            kept
        });
        none
    }

    /// The graphics device went, and the textures with it.
    pub fn forget(&mut self) {
        self.opened.iter_mut().for_each(Opened::release);
        self.opened.clear();
    }
}

impl Drop for Surfaces {
    fn drop(&mut self) {
        self.forget();
    }
}

impl Opened {
    fn release(&mut self) {
        if std::mem::take(&mut self.held) {
            // SAFETY: alive: `of` keeps it.
            unsafe { IOSurfaceDecrementUseCount(self.of.handle as *mut c_void) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view_surface::Surface;

    /// A surface shown says so until no frame sent can be drawing it, then may be drawn into; its texture is kept a while
    /// for its next turn, and goes with its canvas.
    #[test]
    fn a_surface_is_in_use_until_no_frame_can_draw_it() {
        let made: Vec<Surface> = (0..3).map(|_| Surface::new(4, 4).unwrap()).collect();
        let given = |n: usize| SharedTexture { handle: made[n].raw() as u64, name: n as u64, ready: (0, 0), kept: None };
        let mut all = Surfaces::default();
        let mut opened = 0;
        let mut show = |all: &mut Surfaces, n: usize| {
            all.show("canvas:1", (4, 4), &given(n), || {
                opened += 1;
                Some(opened)
            })
        };
        assert_eq!(show(&mut all, 0), Some(1));
        assert!(made[0].in_use());
        // (A still picture: as many frames as one likes.)
        for _ in 0..200 {
            assert_eq!(show(&mut all, 0), Some(1));
            assert!(all.frame_sent(None).is_empty() && made[0].in_use());
        }
        // Another takes its place in the 201st frame: the 200th may still be drawn until the 203rd was given.
        assert_eq!(show(&mut all, 1), Some(2));
        for _ in 201..203 {
            assert!(all.frame_sent(None).is_empty());
            assert!(made[0].in_use() && made[1].in_use());
        }
        assert!(all.frame_sent(None).is_empty());
        assert!(!made[0].in_use() && made[1].in_use());
        // Its turn again: the same texture.
        assert_eq!(show(&mut all, 0), Some(1));
        assert!(made[0].in_use());
        // Not opened: the canvas keeps what it has.
        assert_eq!(all.show("canvas:1", (4, 4), &given(2), || None), None);
        assert!(!made[2].in_use());
        // The other one is not shown any more: its texture goes after a while.
        let gone: Vec<u32> = (0..KEPT_FOR).flat_map(|_| all.frame_sent(None)).collect();
        assert_eq!(gone, [2]);
        assert!(!made[1].in_use() && made[0].in_use());
        // The canvas gone, once its last frame is drawn.
        all.leave("canvas:1", true);
        let gone: Vec<Vec<u32>> = (0..4).map(|_| all.frame_sent(None)).collect();
        assert_eq!(gone, [vec![], vec![], vec![1], vec![]]);
        assert!(!made[0].in_use());
        // A host that goes lets go of all.
        // Where the graphics card says how far it is: as soon as it is done with the last frame that showed it.
        let at = |sent, finished| Some(Progress { sent, finished });
        all.show("canvas:3", (4, 4), &given(0), || Some(7));
        assert!(all.frame_sent(at(40, 38)).is_empty());
        all.show("canvas:3", (4, 4), &given(1), || Some(8));
        assert!(all.frame_sent(at(41, 39)).is_empty());
        assert!(made[0].in_use() && made[1].in_use() && all.waiting(), "the frame that showed it is being drawn");
        all.finished(at(41, 40).unwrap());
        assert!(!made[0].in_use() && made[1].in_use() && !all.waiting(), "drawn");
        all.show("canvas:2", (4, 4), &given(2), || Some(9));
        assert!(made[2].in_use());
        drop(all);
        assert!(!made[2].in_use());
    }
}
