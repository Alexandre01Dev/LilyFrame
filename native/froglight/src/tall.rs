//! A page host's picture while its page is scrolled: taller than its view, for the window to move at once (lilyframe-host's
//! lead.rs says why, held.rs how what goes and what stays are parted).

use lilyframe_host::draw::DrawList;
use lilyframe_host::held::HeldPicture;
use lilyframe_host::lead::{Ask, MOST_ASKS, Moves};
use lilyframe_host::scripts::Refusers;
use lilyframe_host::view::View;
use lilyframe_host::view_link::MOST_PIXELS;

use crate::view_out::ViewOut;

/// How much of the view's height the picture has past it, the way the scroll goes and the other way: fast fingers go half a
/// window in a tenth of a second.
const AHEAD: f32 = 0.5;
const BEHIND: f32 = 0.2;
/// How far the page is held past its window, the way the scroll goes and the other way: its picture is drawn again from
/// there while its scripts run.
const HELD_AHEAD: f32 = 1.5;
const HELD_BEHIND: f32 = 0.5;

/// How much of a view `high` is held above it and below it, the scroll going `down` or up.
pub fn around(high: f32, down: bool) -> (f32, f32) {
    if down { (HELD_BEHIND * high, HELD_AHEAD * high) } else { (HELD_AHEAD * high, HELD_BEHIND * high) }
}
/// The surface's rows go by this many: what stays of the page is not always as high.
const STEP: i32 = 64;

/// What of a scrolled page its host keeps from one picture to the next.
#[derive(Default)]
pub struct Tall {
    /// The surface's rows, the same all along a scroll: another size is another surface.
    height: i32,
    /// Where the page is asked first, and at what scroll that was.
    asks: Vec<Ask>,
    asked_at: f32,
    /// The scroll the last picture was drawn at, while the window has one to move.
    pub shown_at: Option<f32>,
    /// The page as it was drawn there, to be moved further while its scripts run (`held_page`).
    pub held: Option<HeldPicture>,
    /// Why the last page could not be one, as last said (FROGLIGHT_TRACE_HELD=1).
    why: &'static str,
}

/// A picture to draw: its list, the surface's rows, how many of the last have nothing behind them, what its window is told.
pub struct Drawn {
    pub list: DrawList,
    pub height: i32,
    pub nothing_below: i32,
    pub moves: Moves,
}

impl Tall {
    /// The scroll is over: the page is drawn at its view's size again.
    pub fn over(&mut self) {
        *self = Tall { why: self.why, ..Tall::default() };
    }

    /// The page scrolled to `at` is drawn as ever, for this reason (FROGLIGHT_TRACE_HELD=1 says it, once for each in a row).
    pub fn refused(&mut self, why: &'static str, at: f32) {
        if std::mem::replace(&mut self.why, why) != why && std::env::var_os("FROGLIGHT_TRACE_HELD").is_some() {
            eprintln!("tall: at {at:.0}, the page is not its window's to move: {why}");
        }
    }

    /// Where the page is asked first, as its last frame laid it out in a view of this size.
    pub fn ask(&mut self, view: &mut View, refusers: &Refusers, (w, h): (i32, i32), scale: f32) {
        self.asked_at = view.scroll_y();
        let nodes: &[usize] = match refusers {
            Refusers::Everywhere => &[],
            Refusers::On(nodes) => nodes,
        };
        let boxes = view.wheel_boxes(nodes);
        let everywhere = *refusers == Refusers::Everywhere || boxes.len() > MOST_ASKS;
        self.asks.clear();
        if everywhere {
            self.asks.push(Ask { x: 0, y: 0, w, h, moves: false });
            return;
        }
        let pixels = |v: f64| (v * f64::from(scale)).clamp(-1e8, 1e8);
        self.asks.extend(boxes.into_iter().filter(|([_, _, w, h], _)| *w > 0.0 && *h > 0.0).map(|([x, y, w, h], moves)| {
            let (left, top) = (pixels(x).floor() as i32, pixels(y).floor() as i32);
            Ask { x: left, y: top, w: pixels(x + w).ceil() as i32 - left, h: pixels(y + h).ceil() as i32 - top, moves }
        }));
    }

    /// `picture`, for a window to move, in a view `w` by `h` pixels whose colour is `behind`. None where it cannot be: the page is drawn as ever.
    pub fn draw(&mut self, picture: &HeldPicture, down: bool, (w, h): (i32, i32), scale: f32, behind: u32, heard: u64, latched: bool) -> Option<Drawn> {
        let high = h as f32 / scale;
        let (above, below) = if down { (BEHIND, AHEAD) } else { (AHEAD, BEHIND) };
        let tall = match picture.tall((above * high).floor(), (below * high).floor(), down, w, behind) {
            Ok(tall) => tall,
            Err(why) => {
                self.refused(why, picture.at());
                return None;
            }
        };
        let most = h + ((AHEAD + BEHIND) * h as f32).ceil() as i32;
        let height = (most.max(tall.moves.rows) + (tall.height - tall.moves.rows) + STEP - 1) / STEP * STEP;
        // (No higher than a surface can be: `HeldPicture::tall` gives none that is.)
        self.height = self.height.max(height.min(MOST_PIXELS)).max(tall.height);
        let moved = ((picture.at() - self.asked_at) * scale).round() as i32;
        let asks = self.asks.iter().map(|a| if a.moves { Ask { y: a.y.saturating_sub(moved), ..*a } } else { *a }).collect();
        self.shown_at = Some(picture.at());
        Some(Drawn { nothing_below: self.height - tall.moves.rows, height: self.height, list: tall.list, moves: Moves { heard, latched, asks, ..tall.moves } })
    }
}

/// Whether a page host's pages are given to their windows to move (FROGLIGHT_LEAD=0: never, to compare).
pub fn wanted(out: Option<&ViewOut>) -> bool {
    cfg!(target_os = "macos") && out.is_some() && std::env::var_os("FROGLIGHT_LEAD").is_none_or(|v| v != "0")
}
