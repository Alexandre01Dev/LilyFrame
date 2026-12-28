//! Pointer Lock 2.0, the host's half. A page's script locks the pointer to an element (`09-host.js`, which asks
//! `pointerLock` 1, then 0 when it lets go of it); a host that has a window then hides the system's pointer and holds it
//! still (FrogLight's `pointer_hold.rs`), and gives the page how far the hand went (`session::held_move`). The page alone
//! has the pointer meanwhile, wherever it was left: no iframe under it, no scrollbar, no selection.
//!
//! A sandboxed iframe's page never has the system's pointer held: its record does not say whether its sandbox has
//! `allow-pointer-lock`. Its script is told the movements of the pointer as it goes, as from any host without a window.

use crate::scripts::{JsWorld, Scripts};
use crate::view::View;

impl View {
    /// The page's script locks the pointer (`on`), or lets go of it.
    pub(crate) fn lock_pointer(&mut self, on: bool) {
        self.pointer_lock = on && self.sandboxed.kept == 0;
        if self.pointer_lock {
            // (Pressed in an iframe, then locked by the page around it: the release is that page's.)
            self.pointer_frame = None;
        }
    }

    /// Whether the page, or the page of one of its iframes, has the pointer locked: the system's is its host's to hold.
    pub fn holds_pointer(&self) -> bool {
        self.pointer_lock || self.iframes.values().filter_map(|f| f.view.as_deref()).any(View::holds_pointer)
    }

    /// Where the pointer last was, in the window's units.
    pub fn pointer_place(&self) -> (f32, f32) {
        self.window_pointer
    }

    /// A movement of the window's, in the page's units (its zoom, the pinch's magnifying).
    pub(crate) fn page_movement(&self, by: (f64, f64)) -> (f64, f64) {
        let (from, to) = (self.page_point(0.0, 0.0), self.page_point(by.0 as f32, by.1 as f32));
        ((to.0 - from.0) as f64, (to.1 - from.1) as f64)
    }
}

/// The pointer held at `at` went that far, `by`: heard by the page that locked it, `view`'s or an iframe's in it.
pub(crate) fn moved(w: &mut dyn JsWorld, s: &mut Scripts, view: &mut View, at: (f32, f32), by: (f64, f64), mods: i32) {
    if !view.pointer_lock {
        return view.frame_pointer_moved(at, by, mods);
    }
    let (at, by) = (view.page_point(at.0, at.1), view.page_movement(by));
    s.held_move(w, view, (at.0 - view.bounds.x, at.1 - view.bounds.y), by, mods);
}

/// The host takes the pointer back (Escape, another window): the page that locked it hears `pointerlockchange`, and needs
/// a new gesture to lock it again.
pub(crate) fn ended(w: &mut dyn JsWorld, s: &mut Scripts, view: &mut View) {
    if view.pointer_lock {
        s.end_pointer_lock(w, view);
        // (Whatever the bridge made of it: one older than this says nothing.)
        view.pointer_lock = false;
    }
    view.end_frame_pointer_lock();
}
