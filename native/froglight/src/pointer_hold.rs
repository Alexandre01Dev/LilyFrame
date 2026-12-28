//! The system's pointer, held for a page whose script locked it (Pointer Lock 2.0; lilyframe-host's pointer_lock.rs has the
//! page's side): hidden, still, and its movement alone given to the page, without end, where the pointer let go stops at
//! the screen's edge. It is given back when the page lets go of it, on Escape (whatever has the keys) and as soon as
//! the window is not the user's any more.
//!
//! The engine does the holding (`glfw_set_cursor_captured`, GLFW_CURSOR_DISABLED: macOS, Windows, Linux): while it does,
//! the window's pointer callback gives places without bounds, which go on with the hand. An engine without that export
//! holds nothing: the page is told the movements of the pointer as it goes, as before.

use std::time::{Duration, Instant};

use crate::engine::Engine;

/// A click that brings the window forward may be heard before the window has the focus: how long it is waited for.
const FOCUS_COMES: Duration = Duration::from_millis(700);

/// What holding asks of a window.
pub trait Window {
    /// Whether the user is on it.
    fn focused(&self) -> bool;
    /// Hides the system's pointer and holds it still, or gives it back where it was.
    fn capture(&mut self, on: bool);
    /// Where the window's pointer is, as its next move will count from.
    fn place(&self) -> (f64, f64);
}

/// What a turn of the loop did of the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    Same,
    Took,
    GaveBack,
    /// The window is not the user's (any more): the pointer is theirs, and the page is to be told so.
    Lost,
}

#[derive(Default)]
pub struct PointerHold {
    held: bool,
    /// Since when a page waits for its window to have the focus.
    waits: Option<Instant>,
    last: (f64, f64),
    by: (f64, f64),
}

impl PointerHold {
    pub fn held(&self) -> bool {
        self.held
    }

    /// Before the window's events are read: the pointer held if a page has it locked (`asked`), given back if none has.
    pub fn turn(&mut self, asked: bool, now: Instant, window: &mut impl Window) -> Turn {
        if !asked {
            self.waits = None;
            if !std::mem::take(&mut self.held) {
                return Turn::Same;
            }
            window.capture(false);
            return Turn::GaveBack;
        }
        if window.focused() {
            self.waits = None;
            if self.held {
                return Turn::Same;
            }
            window.capture(true);
            (self.held, self.last, self.by) = (true, window.place(), (0.0, 0.0));
            return Turn::Took;
        }
        if !self.held && now.duration_since(*self.waits.get_or_insert(now)) < FOCUS_COMES {
            return Turn::Same;
        }
        self.waits = None;
        if std::mem::take(&mut self.held) {
            window.capture(false);
        }
        Turn::Lost
    }

    /// The window's pointer callback, while held: a place without bounds.
    pub fn moved_to(&mut self, x: f64, y: f64) {
        self.by = (self.by.0 + x - self.last.0, self.by.1 + y - self.last.1);
        self.last = (x, y);
    }

    /// How far the hand went since this was last asked; None when it did not move.
    pub fn take(&mut self) -> Option<(f64, f64)> {
        Some(std::mem::take(&mut self.by)).filter(|by| *by != (0.0, 0.0))
    }
}

/// FrogLight's window.
pub struct EngineWindow<'a> {
    e: &'a Engine,
    window: i32,
    /// Where a hidden window's pointer is: nobody's hand is on it, its moves are scripted (`--move`). The system's
    /// pointer is then left alone.
    scripted: Option<(f32, f32)>,
}

impl<'a> EngineWindow<'a> {
    /// None when the engine cannot hold a pointer.
    pub fn of(e: &'a Engine, window: i32, scripted: Option<(f32, f32)>) -> Option<EngineWindow<'a>> {
        (scripted.is_some() || e.optional.glfw_set_cursor_captured.is_some()).then_some(EngineWindow { e, window, scripted })
    }
}

impl Window for EngineWindow<'_> {
    fn focused(&self) -> bool {
        // SAFETY: a live window, on its thread.
        self.scripted.is_some() || unsafe { (self.e.window_is_focused)(self.window) } != 0
    }

    fn capture(&mut self, on: bool) {
        let Some(capture) = self.e.optional.glfw_set_cursor_captured.filter(|_| self.scripted.is_none()) else { return };
        // SAFETY: a live window, on its thread.
        unsafe { capture(self.window, on as i32) };
        // (GLFW gives it back to a window that has the focus, else once it has it again: the hand moves it at once.)
        #[cfg(target_os = "macos")]
        if !on && !self.focused() {
            #[link(name = "CoreGraphics", kind = "framework")]
            unsafe extern "C" {
                fn CGAssociateMouseAndMouseCursorPosition(connected: u32) -> i32;
            }
            // SAFETY: a plain CoreGraphics call.
            unsafe { CGAssociateMouseAndMouseCursorPosition(1) };
        }
    }

    fn place(&self) -> (f64, f64) {
        if let Some((x, y)) = self.scripted {
            return (f64::from(x), f64::from(y));
        }
        let (mut x, mut y) = (0.0, 0.0);
        // SAFETY: a live window, on its thread, and two doubles to write.
        unsafe { (self.e.glfw_get_cursor_pos)(self.window, &mut x, &mut y) };
        (x, y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Desk {
        focused: bool,
        captured: bool,
        at: (f64, f64),
        asked: Vec<bool>,
    }

    impl Window for Desk {
        fn focused(&self) -> bool {
            self.focused
        }
        fn capture(&mut self, on: bool) {
            self.captured = on;
            self.asked.push(on);
        }
        fn place(&self) -> (f64, f64) {
            self.at
        }
    }

    fn desk() -> Desk {
        Desk { focused: true, at: (300.0, 200.0), ..Desk::default() }
    }

    #[test]
    fn the_pointer_is_held_while_a_page_has_it_locked_and_given_back_once() {
        let (mut hold, mut desk, now) = (PointerHold::default(), desk(), Instant::now());
        assert_eq!(hold.turn(false, now, &mut desk), Turn::Same);
        assert_eq!(hold.turn(true, now, &mut desk), Turn::Took);
        assert!(hold.held() && desk.captured);
        assert_eq!(hold.turn(true, now, &mut desk), Turn::Same);
        assert_eq!(hold.turn(false, now, &mut desk), Turn::GaveBack);
        assert_eq!(hold.turn(false, now, &mut desk), Turn::Same);
        assert!(!hold.held());
        assert_eq!(desk.asked, [true, false]);
    }

    #[test]
    fn the_movement_goes_on_past_every_edge_and_is_told_once() {
        let (mut hold, mut desk) = (PointerHold::default(), desk());
        hold.turn(true, Instant::now(), &mut desk);
        assert_eq!(hold.take(), None, "taking it is no movement");
        for n in 1..=100 {
            hold.moved_to(300.0 + 100.0 * n as f64, 200.0 - 30.0 * n as f64);
        }
        assert_eq!(hold.take(), Some((10_000.0, -3_000.0)));
        assert_eq!(hold.take(), None);
        hold.moved_to(10_290.0, -2_800.0);
        assert_eq!(hold.take(), Some((-10.0, 0.0)));
    }

    #[test]
    fn what_was_left_of_a_movement_is_not_the_next_lock_s() {
        let (mut hold, mut desk, now) = (PointerHold::default(), desk(), Instant::now());
        hold.turn(true, now, &mut desk);
        hold.moved_to(900.0, 200.0);
        hold.turn(false, now, &mut desk);
        desk.at = (310.0, 205.0);
        hold.turn(true, now, &mut desk);
        assert_eq!(hold.take(), None);
        hold.moved_to(311.0, 205.0);
        assert_eq!(hold.take(), Some((1.0, 0.0)));
    }

    #[test]
    fn another_window_takes_the_pointer_back_at_once() {
        let (mut hold, mut desk, now) = (PointerHold::default(), desk(), Instant::now());
        hold.turn(true, now, &mut desk);
        desk.focused = false;
        assert_eq!(hold.turn(true, now, &mut desk), Turn::Lost);
        assert!(!hold.held() && !desk.captured);
    }

    #[test]
    fn a_window_brought_forward_by_the_click_has_a_moment_to_get_the_focus() {
        let (mut hold, mut desk, now) = (PointerHold::default(), Desk::default(), Instant::now());
        assert_eq!(hold.turn(true, now, &mut desk), Turn::Same);
        desk.focused = true;
        assert_eq!(hold.turn(true, now + FOCUS_COMES / 2, &mut desk), Turn::Took);
        let (mut hold, mut desk) = (PointerHold::default(), Desk::default());
        assert_eq!(hold.turn(true, now, &mut desk), Turn::Same);
        assert_eq!(hold.turn(true, now + FOCUS_COMES, &mut desk), Turn::Lost);
        assert!(desk.asked.is_empty(), "never held");
    }
}
