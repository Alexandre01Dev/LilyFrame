//! A page in a view scrolled by its window (docs: view_link.rs, `Frame::moves`).
//!
//! The page is drawn by a process of its own, whose one thread runs its scripts too: scrolled, it was seen to move once
//! that thread had come to the event, run what the page does of it and drawn it again, 95 ms after the fingers on a page
//! whose scripts work at each frame. The window has the page's last picture: while the page is scrolled, that picture is
//! taller than the view, what stays in place is drawn beside it, and the window moves the one under the other by what the
//! fingers did since (`Lead`). The page is told of each event as before, and its next picture is where the window has
//! brought this one.
//!
//! Nothing here knows of the views nor of what shows them: any window that shows a page host's pictures may use it.

use std::collections::VecDeque;

use crate::input::scroll_phase;
use crate::json::Json;

/// A piece of a surface shown over the picture that moves: where it is in the view, its size, and where it is drawn in the
/// surface, in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Piece {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub u: i32,
    pub v: i32,
}

/// A box of the view, in pixels, over which the page is asked before anything moves: a listener there may refuse the wheel,
/// or it scrolls by itself. `moves`: it goes with the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ask {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub moves: bool,
}

/// What a page's picture says for its window to move it, in the pixels of its surface.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Moves {
    /// The surface's first rows: the picture that moves.
    pub rows: i32,
    /// The row at the view's top, where the page's own scroll is.
    pub at: i32,
    /// How far it may be moved from there, to show what is above and below: within the picture, the page's scroll, and what
    /// its sticky boxes allow.
    pub up: i32,
    pub down: i32,
    /// The page's own scroll there.
    pub scroll: i32,
    /// When the last event the page has taken was sent (`now_us`): what came after is the window's to add.
    pub heard: u64,
    /// The gesture under way scrolls the page: what the page's listeners answer to its next events changes nothing.
    pub latched: bool,
    pub still: Vec<Piece>,
    pub asks: Vec<Ask>,
}

/// The most pieces and boxes taken from a page's word: past them the picture is not moved.
const MOST_STILL: usize = 8;
pub const MOST_ASKS: usize = 256;

impl Moves {
    pub fn to_json(&self) -> String {
        let still: Vec<String> = self.still.iter().map(|p| format!("[{},{},{},{},{},{}]", p.x, p.y, p.w, p.h, p.u, p.v)).collect();
        let asks: Vec<String> = self.asks.iter().map(|a| format!("[{},{},{},{},{}]", a.x, a.y, a.w, a.h, a.moves as i32)).collect();
        format!(
            "{{\"rows\":{},\"at\":{},\"up\":{},\"down\":{},\"scroll\":{},\"heard\":{},\"latched\":{},\"still\":[{}],\"asks\":[{}]}}",
            self.rows,
            self.at,
            self.up,
            self.down,
            self.scroll,
            self.heard,
            self.latched as i32,
            still.join(","),
            asks.join(",")
        )
    }

    /// What a page's process says, for a surface of this size whose view shows `view` rows: None when it does not hold
    /// together, and the picture then stays where the page drew it.
    pub fn parse(j: &Json, (width, height): (i32, i32), view: i32) -> Option<Moves> {
        let n = |k: &str| j.get(k).and_then(Json::num).filter(|v| v.is_finite() && *v >= 0.0);
        let rows_of = |k: &str| -> Option<Vec<Vec<i32>>> {
            j.get(k).map(Json::array).unwrap_or_default().iter().map(|a| a.array().iter().map(|v| v.num().filter(|v| v.is_finite()).map(|v| v as i32)).collect()).collect()
        };
        let (rows, at, up, down) = (n("rows")? as i32, n("at")? as i32, n("up")? as i32, n("down")? as i32);
        let holds = view > 0 && rows <= height && up <= at && at.checked_add(view).and_then(|end| end.checked_add(down)).is_some_and(|end| end <= rows);
        let (still, asks) = (rows_of("still")?, rows_of("asks")?);
        if !holds || still.len() > MOST_STILL || asks.len() > MOST_ASKS {
            return None;
        }
        let within = |at: i32, long: i32, most: i32| at >= 0 && long > 0 && at.checked_add(long).is_some_and(|end| end <= most);
        let still = still
            .iter()
            .map(|p| match p[..] {
                [x, y, w, h, u, v] if within(u, w, width) && within(v, h, height) && within(x, w, width) && within(y, h, view) => Some(Piece { x, y, w, h, u, v }),
                _ => None,
            })
            .collect::<Option<Vec<Piece>>>()?;
        let asks = asks
            .iter()
            .map(|a| match a[..] {
                [x, y, w, h, moves] if w >= 0 && h >= 0 => Some(Ask { x, y, w, h, moves: moves != 0 }),
                _ => None,
            })
            .collect::<Option<Vec<Ask>>>()?;
        Some(Moves { rows, at, up, down, scroll: n("scroll").unwrap_or(0.0) as i32, heard: n("heard").unwrap_or(0.0) as u64, latched: n("latched").unwrap_or(0.0) != 0.0, still, asks })
    }

    /// Whether the page is asked first at `at`, in the view's pixels, with row `row` of the picture at its top.
    fn asked_at(&self, at: (f32, f32), row: i32) -> bool {
        self.asks.iter().any(|a| {
            let y = a.y - if a.moves { row - self.at } else { 0 };
            at.0 >= a.x as f32 && at.0 < a.x.saturating_add(a.w) as f32 && at.1 >= y as f32 && at.1 < y.saturating_add(a.h) as f32
        })
    }
}

/// How far a trackpad's gestures have brought a page that its process has not heard of yet.
#[derive(Clone, Debug, Default)]
pub struct Lead {
    /// Each event's own scroll, in the view's points, down positive, by when it was sent, and whether the window moves the
    /// page for it: it goes on doing so for the last gesture's while the page is asked about a new one.
    sent: VecDeque<(u64, f32, bool)>,
    /// The way a nearly straight gesture is locked to, as the page locks it (`View::precise_scroll`).
    axis: Option<u8>,
    /// When the gesture began, and whether the window may move the page for it.
    began: u64,
    free: bool,
    /// When the last event was sent.
    last: u64,
    /// Since when the picture shown is kept for one that would step back (`keeps`).
    kept: Option<u64>,
}

/// How long after another a step of no gesture begins one of its own.
const APART: u64 = 500_000;

/// How long a picture is kept, at most, for one that would step back.
const KEPT_FOR: u64 = 60_000;

/// The events kept: more than half a minute of them. (A page that hears nothing for longer is at an end of its picture.)
const KEPT: usize = 4096;

impl Lead {
    /// A trackpad's event as it is sent to the page, the pointer at `at` in the view's points; `moves` and `scale` (its
    /// pixels a point): its last picture's.
    #[allow(clippy::too_many_arguments)]
    pub fn precise(&mut self, picture: Option<(&Moves, f32)>, at: (f32, f32), (dx, dy): (f64, f64), phase: u8, momentum: u8, mods: i32, sent: u64) {
        // (The steps of a wheel that gives pixels are of no gesture: those that follow each other are one here.)
        let apart = sent.saturating_sub(std::mem::replace(&mut self.last, sent)) > APART;
        let begins = matches!(phase, scroll_phase::MAY_BEGIN | scroll_phase::BEGAN) || phase == scroll_phase::NONE && apart;
        if momentum == scroll_phase::NONE && begins {
            (self.axis, self.began, self.free) = (None, sent, false);
        }
        if mods != 0 {
            // (A zoom, or what the page makes of it.)
            self.free = false;
            return;
        }
        if !self.free
            && let Some((m, scale)) = picture
        {
            // (As in Chromium: asked for where a gesture begins, and no more once it scrolls the page.)
            self.free = m.latched && m.heard >= self.began || !m.asked_at((at.0 * scale, at.1 * scale), self.row(m, scale));
            if self.free {
                self.sent.iter_mut().rev().take_while(|(sent, ..)| *sent >= self.began).for_each(|(_, _, led)| *led = true);
            }
        }
        if self.axis.is_none() && (dx != 0.0 || dy != 0.0) {
            self.axis = Some(if dx.abs() > 2.0 * dy.abs() { 1 } else if dy.abs() > 2.0 * dx.abs() { 2 } else { 0 });
        }
        if dy != 0.0 && self.axis != Some(1) {
            if self.sent.len() >= KEPT {
                self.sent.pop_front();
            }
            self.sent.push_back((sent, dy as f32, self.free));
        }
    }

    /// Whether the picture shown, which said `old`, stays rather than its page's next one: the fingers have brought it further
    /// than the next can be moved (what sticks to the window's edge changes there), and that one would be seen to step back.
    /// The page has events yet to hear, and draws another for them. Not for long: a page that goes back by itself does.
    pub fn keeps(&mut self, old: &Moves, next: &Moves, scale: f32, now: u64) -> bool {
        let back = self.sent.back().filter(|(sent, _, led)| *led && *sent > next.heard).is_some_and(|&(_, way, _)| {
            let shown = old.scroll + self.row(old, scale) - old.at;
            if way > 0.0 { shown > next.scroll + next.down + 1 } else { shown < next.scroll - next.up - 1 }
        });
        if !back {
            self.kept = None;
            return false;
        }
        now.saturating_sub(*self.kept.get_or_insert(now)) < KEPT_FOR
    }

    /// The row of the picture at the view's top now.
    pub fn row(&self, m: &Moves, scale: f32) -> i32 {
        let by = self.sent.iter().rev().take_while(|(sent, ..)| *sent > m.heard).filter(|(_, _, led)| *led).map(|(_, dy, _)| dy).sum::<f32>();
        (m.at as f32 + by * scale).round().clamp((m.at - m.up) as f32, (m.at + m.down) as f32) as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json;
    use scroll_phase::{BEGAN, CHANGED, MAY_BEGIN, NONE};

    fn picture() -> Moves {
        Moves { rows: 1600, at: 400, up: 400, down: 400, scroll: 0, heard: 100, latched: false, still: vec![Piece { x: 0, y: 0, w: 1000, h: 80, u: 0, v: 1600 }], asks: Vec::new() }
    }

    #[test]
    fn a_picture_says_how_it_moves_and_a_word_that_does_not_hold_is_not_taken() {
        let m = Moves { asks: vec![Ask { x: 10, y: -20, w: 30, h: 40, moves: true }], latched: true, ..picture() };
        let read = |m: &Moves, height, view| Moves::parse(&json::parse(&m.to_json()).unwrap(), (1000, height), view);
        assert_eq!(read(&m, 1680, 800), Some(m.clone()));
        // The surface is shorter than what it says, the view taller, or it would be moved past what is drawn.
        assert_eq!(read(&m, 1599, 800), None);
        assert_eq!(read(&m, 1680, 801), None);
        assert_eq!(read(&Moves { up: 401, ..m.clone() }, 1680, 800), None);
        assert_eq!(read(&Moves { down: i32::MAX, ..m.clone() }, 1680, 800), None);
        // A piece out of its surface.
        assert_eq!(read(&Moves { still: vec![Piece { v: 1601, ..m.still[0] }], ..m.clone() }, 1680, 800), None);
        assert_eq!(read(&Moves { asks: vec![Ask::default(); MOST_ASKS + 1], ..m }, 1680, 800), None);
    }

    #[test]
    fn the_window_adds_what_the_page_has_not_heard() {
        let (mut lead, m) = (Lead::default(), picture());
        let event = |lead: &mut Lead, m: &Moves, dy: f64, phase, sent| lead.precise(Some((m, 2.0)), (50.0, 50.0), (0.0, dy), phase, NONE, 0, sent);
        event(&mut lead, &m, 0.0, MAY_BEGIN, 90);
        event(&mut lead, &m, 10.0, BEGAN, 95);
        // (Heard at 100: in the picture already.)
        assert_eq!(lead.row(&m, 2.0), 400);
        event(&mut lead, &m, 10.0, CHANGED, 110);
        event(&mut lead, &m, 5.0, CHANGED, 120);
        assert_eq!(lead.row(&m, 2.0), 430);
        // The page's next picture, drawn there: nothing jumps.
        let next = Moves { at: 420, up: 420, down: 380, heard: 110, ..m.clone() };
        assert_eq!(lead.row(&next, 2.0), 430);
        // Never past what is drawn.
        event(&mut lead, &m, 5000.0, CHANGED, 130);
        assert_eq!(lead.row(&m, 2.0), 800);
        event(&mut lead, &m, -9000.0, CHANGED, 140);
        assert_eq!(lead.row(&m, 2.0), 0);
    }

    #[test]
    fn a_page_that_may_refuse_is_asked_until_the_gesture_is_its_scroll() {
        let m = Moves { asks: vec![Ask { x: 0, y: 0, w: 200, h: 200, moves: true }], ..picture() };
        let mut lead = Lead::default();
        lead.precise(Some((&m, 2.0)), (50.0, 50.0), (0.0, 10.0), BEGAN, NONE, 0, 110);
        assert_eq!(lead.row(&m, 2.0), 400, "the page is asked");
        // An older gesture's word is not this one's.
        let older = Moves { latched: true, heard: 105, ..m.clone() };
        lead.precise(Some((&older, 2.0)), (50.0, 50.0), (0.0, 10.0), CHANGED, NONE, 0, 120);
        assert_eq!(lead.row(&older, 2.0), 400);
        let latched = Moves { latched: true, heard: 110, ..m.clone() };
        lead.precise(Some((&latched, 2.0)), (50.0, 50.0), (0.0, 10.0), CHANGED, NONE, 0, 130);
        assert_eq!(lead.row(&latched, 2.0), 440);
        // Beside the box: at once.
        lead.precise(Some((&m, 2.0)), (150.0, 50.0), (0.0, 10.0), BEGAN, NONE, 0, 140);
        assert_eq!(lead.row(&Moves { heard: 135, ..m.clone() }, 2.0), 420);
    }

    #[test]
    fn steps_of_no_gesture_ask_anew_after_a_rest() {
        let m = Moves { asks: vec![Ask { x: 0, y: 0, w: 200, h: 200, moves: false }], ..picture() };
        let mut lead = Lead::default();
        // Beside the box: led; over it, right after, still the same scroll; and after a rest, asked.
        lead.precise(Some((&m, 1.0)), (300.0, 50.0), (0.0, 10.0), NONE, NONE, 0, 1_000_000);
        assert_eq!(lead.row(&m, 1.0), 410);
        lead.precise(Some((&m, 1.0)), (50.0, 50.0), (0.0, 10.0), NONE, NONE, 0, 1_010_000);
        assert_eq!(lead.row(&m, 1.0), 420);
        lead.precise(Some((&m, 1.0)), (50.0, 50.0), (0.0, 10.0), NONE, NONE, 0, 1_600_000);
        assert_eq!(lead.row(&m, 1.0), 420);
    }

    #[test]
    fn a_new_gesture_takes_nothing_back_of_the_one_before() {
        let m = Moves { asks: vec![Ask { x: 0, y: 0, w: 1000, h: 800, moves: false }], latched: true, heard: 110, ..picture() };
        let mut lead = Lead::default();
        lead.precise(Some((&m, 1.0)), (5.0, 5.0), (0.0, 10.0), BEGAN, NONE, 0, 105);
        lead.precise(Some((&m, 1.0)), (5.0, 5.0), (0.0, 30.0), CHANGED, NONE, 0, 120);
        assert_eq!(lead.row(&m, 1.0), 430);
        // The next begins, the page still where it was: asked, it moves nothing yet, and what the last one did stays.
        lead.precise(Some((&m, 1.0)), (5.0, 5.0), (0.0, 0.0), MAY_BEGIN, NONE, 0, 130);
        lead.precise(Some((&m, 1.0)), (5.0, 5.0), (0.0, 7.0), BEGAN, NONE, 0, 140);
        assert_eq!(lead.row(&m, 1.0), 430);
        // The page has heard its beginning, and lets it scroll: all of it counts from there.
        let next = Moves { at: 437, up: 437, down: 363, heard: 140, ..m };
        lead.precise(Some((&next, 1.0)), (5.0, 5.0), (0.0, 5.0), CHANGED, NONE, 0, 150);
        assert_eq!(lead.row(&next, 1.0), 442);
    }

    #[test]
    fn a_picture_that_would_step_back_waits_for_the_next_but_not_for_long() {
        let mut lead = Lead::default();
        let old = Moves { scroll: 1000, latched: true, heard: 110, ..picture() };
        lead.precise(Some((&old, 1.0)), (5.0, 5.0), (0.0, 10.0), BEGAN, NONE, 0, 105);
        for k in 1..=10u64 {
            lead.precise(Some((&old, 1.0)), (5.0, 5.0), (0.0, 30.0), CHANGED, NONE, 0, 110 + k * 8_000);
        }
        // Shown at 1300. One drawn at 1100 that goes to 1200 at most would be seen 100 pixels back; one that goes to 1500, not.
        let short = Moves { scroll: 1100, down: 100, heard: 24_110, ..old.clone() };
        assert!(lead.keeps(&old, &short, 1.0, 90_000));
        assert!(lead.keeps(&old, &short, 1.0, 140_000));
        assert!(!lead.keeps(&old, &short, 1.0, 151_000), "the page goes back by itself");
        assert!(!lead.keeps(&old, &Moves { down: 400, ..short.clone() }, 1.0, 152_000));
        // The page has heard everything: it is where it says.
        assert!(!lead.keeps(&old, &Moves { heard: 80_110, ..short }, 1.0, 153_000));
    }

    #[test]
    fn a_sideways_gesture_or_one_with_a_key_moves_nothing_here() {
        let (mut lead, m) = (Lead::default(), picture());
        lead.precise(Some((&m, 1.0)), (5.0, 5.0), (30.0, 4.0), BEGAN, NONE, 0, 110);
        lead.precise(Some((&m, 1.0)), (5.0, 5.0), (3.0, 20.0), CHANGED, NONE, 0, 120);
        assert_eq!(lead.row(&m, 1.0), 400);
        lead.precise(Some((&m, 1.0)), (5.0, 5.0), (0.0, 20.0), BEGAN, NONE, 2, 130);
        assert_eq!(lead.row(&m, 1.0), 400);
    }
}
