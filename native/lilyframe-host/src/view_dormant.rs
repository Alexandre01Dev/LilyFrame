//! Offscreen dormancy (`FROG_DORMANT=1`): the elements of a long page far from the screen put to sleep, each an empty
//! box as tall as it was in its place (`LiveStates::sleep`, `lilyframe_compiler::compiler::ASLEEP`): what was under them
//! has no node in the compilation's tree, nor in the page, nor in the core's document. Woken before they come near the
//! screen again (`wake_near`, at each frame), when the width they were laid out at changes, and when a script touches
//! them or what was under them (`LiveStates::follow`).
//!
//! Only what nothing else depends on sleeps: a block-level box in a block container's flow, in no float nor positioned
//! box, nothing under it positioned, floating, focusable, a field, a link, a media, a frame, a canvas or animated, its
//! margins not collapsing with what is under it, none of it hovered, pressed, focused or edited, and no `:has()`, counter
//! or `:empty` rule of the page reading it (`CompiledPage::may_sleep`).

use super::View;
use crate::page::Control;
use crate::style::{
    Length, DISPLAY_BLOCK, DISPLAY_FLEX, DISPLAY_GRID, DISPLAY_INLINE, DISPLAY_INLINE_BLOCK, DISPLAY_INLINE_FLEX,
    DISPLAY_INLINE_GRID, DISPLAY_INLINE_TABLE, FLOAT_NONE, POSITION_RELATIVE,
};

/// `UiPosition::Static` and `UiDisplay::FlowRoot`, which the host's style names no constant for.
const POSITION_STATIC: u32 = 2;
const DISPLAY_FLOW_ROOT: u32 = 3;

/// The fewest nodes a page has for anything of it to sleep.
const MIN_NODES: usize = 4000;
/// How far from the screen an element sleeps, in screen heights above or below it; it wakes nearer than `WAKE_SCREENS`.
const SLEEP_SCREENS: f64 = 2.0;
const WAKE_SCREENS: f64 = 1.0;

/// Whether long pages put what is far from the screen to sleep (`FROG_DORMANT=1`).
pub(crate) fn enabled() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("FROG_DORMANT").is_ok_and(|v| v == "1"))
}

/// `LF_TRACE_DORMANT=1`: each element woken and why, and each one asleep laid out at another height than it slept at.
fn traced() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("LF_TRACE_DORMANT").is_some())
}

impl View {
    /// Each node's vertical shift on screen from where it is laid out: the window's scroll and those of the boxes around
    /// it that scroll (`Document::scroll_offsets`). Places are in pre-order: a parent's is before its children's.
    fn screen_shifts(&self) -> Vec<f64> {
        let count = self.page.nodes.len();
        let offsets: std::collections::HashMap<usize, f64> = self.doc.scroll_offsets().map(|(n, _, y)| (n, y)).collect();
        let mut within = vec![0.0f64; count];
        if !offsets.is_empty() {
            for n in 0..count {
                if let Some(p) = self.page.nodes[n].parent
                    && p < n
                {
                    within[n] = within[p] + offsets.get(&p).copied().unwrap_or(0.0);
                }
            }
        }
        (0..count).map(|n| self.shift(Some(n)) as f64 - within[n]).collect()
    }

    /// Whether a box laid out from `y` to `y + height` is within `screens` screen heights of the screen (`shift`: its
    /// shift on screen).
    fn near_screen(&self, y: f64, height: f64, shift: f64, screens: f64) -> bool {
        let screen = (self.bounds.h as f64).max(1.0);
        let top = y + shift;
        top + height > -screens * screen && top < screen + screens * screen
    }

    /// Whether a node keeps what is around it awake: something positioned, floating, focusable, edited, playing,
    /// animated, or under the pointer.
    fn holds_awake(&self, n: usize, focused: Option<usize>) -> bool {
        use crate::style::{POSITION_ABSOLUTE, POSITION_FIXED, POSITION_STICKY};
        let node = &self.page.nodes[n];
        let s = &node.style;
        matches!(s.position(), POSITION_ABSOLUTE | POSITION_FIXED | POSITION_STICKY)
            || s.float() != FLOAT_NONE
            || s.user_scrolls()
            || node.fixed
            || node.field.is_some()
            || node.media.is_some()
            || node.iframe.is_some()
            || node.control != Control::None
            || node.tab_index.is_some()
            || node.href.is_some()
            || node.motion.is_some()
            || node.anchor.is_some()
            || self.canvas_at.contains_key(&n)
            || [self.hovered, self.pressed, self.editing, focused].contains(&Some(n))
    }

    /// Whether a block box's margins may collapse with a child's (CSS 2 §8.3.1): in a block's flow, no border or padding
    /// on that side, a block-level child.
    fn collapses_with_children(&self, n: usize) -> bool {
        let node = &self.page.nodes[n];
        let s = &node.style;
        if s.display() != DISPLAY_BLOCK || s.clips() {
            return false;
        }
        let blocks = node.children.iter().any(|&c| {
            let child = &self.page.nodes[c];
            child.text.is_none()
                && !matches!(
                    child.style.display(),
                    DISPLAY_INLINE | DISPLAY_INLINE_BLOCK | DISPLAY_INLINE_FLEX | DISPLAY_INLINE_GRID | DISPLAY_INLINE_TABLE
                )
        });
        if !blocks {
            return false;
        }
        let (padding, border) = (s.padding(), s.border());
        let edge = |i: usize| border[i] > 0.0 || matches!(padding[i], Length::Points(v) | Length::Percent(v) if v > 0.0);
        // (Left, top, right, bottom.)
        !edge(1) || !edge(3)
    }

    /// The page's elements far from the screen put to sleep (`FROG_DORMANT`), once it rests; whether any went to sleep
    /// (the page is then laid out again: nothing on screen moves).
    pub fn sleep_offscreen(&mut self) -> bool {
        if !enabled() || !self.page.is_live() || self.page.nodes.len() < MIN_NODES || self.bounds.h <= 0.0 {
            return false;
        }
        if !self.selection.is_empty() || self.selecting || self.editing.is_some() || self.field_selecting {
            return false;
        }
        let key = (self.doc.geometry_revision(), self.scroll_y.to_bits(), self.doc.scroll_serial(), self.page.nodes.len());
        if self.dormant_key == Some(key) {
            return false;
        }
        self.dormant_key = Some(key);
        if self.doc.refresh_scene().is_err() {
            return false;
        }
        let count = self.page.nodes.len();
        let focused = self.doc.focused().0;
        // What each node's subtree holds that keeps it awake, and how many places it spans.
        let mut held = vec![false; count];
        let mut span = vec![1usize; count];
        for n in (0..count).rev() {
            held[n] |= self.holds_awake(n, focused);
            if let Some(p) = self.page.nodes[n].parent
                && p < n
            {
                held[p] |= held[n];
                span[p] += span[n];
            }
        }
        let shifts = self.screen_shifts();
        let mut plan: Vec<(usize, f64, f64)> = Vec::new();
        let mut n = 0;
        while n < count {
            let node = &self.page.nodes[n];
            let s = &node.style;
            let fits = !held[n]
                && !node.children.is_empty()
                && node.parent.is_some_and(|p| matches!(self.page.nodes[p].style.display(), DISPLAY_BLOCK | DISPLAY_FLOW_ROOT))
                && matches!(s.display(), DISPLAY_BLOCK | DISPLAY_FLOW_ROOT | DISPLAY_FLEX | DISPLAY_GRID)
                && matches!(s.position(), POSITION_RELATIVE | POSITION_STATIC)
                && !self.collapses_with_children(n);
            if fits
                && let Some(b) = self.doc.box_of(n)
                && b.height > 0.0
                && !self.near_screen(b.y, b.height, shifts[n], SLEEP_SCREENS)
            {
                plan.push((n, b.height, b.width));
                n += span[n];
                continue;
            }
            n += 1;
        }
        if plan.is_empty() {
            return false;
        }
        let Some(live) = self.page.live_mut() else { return false };
        let plan: Vec<(lilyframe_compiler::html::ElementId, f64, f64)> =
            plan.into_iter().filter_map(|(n, h, w)| live.sleeper_at(n).map(|e| (e, h, w))).collect();
        let started = std::time::Instant::now();
        let change = live.sleep(&plan);
        let before: Vec<(usize, f64, f64)> = self.doc.scroll_offsets().collect();
        let slept = self.take_dormant_change(change);
        if slept && crate::trace::enabled() {
            let asleep = self.page.live().map_or(0, |l| l.asleep_count());
            eprintln!(
                "trace: dormant: {} elements put to sleep in {:.1} ms ({asleep} asleep, {} nodes left, {:.1} MB; scrolls {before:?} then {:?})",
                plan.len(),
                started.elapsed().as_secs_f64() * 1000.0,
                self.page.nodes.len(),
                crate::trace::private_mb(),
                self.doc.scroll_offsets().collect::<Vec<_>>()
            );
        }
        slept
    }

    /// The elements asleep near the screen, or laid out at another width than they slept at, woken (before the frame is
    /// drawn); whether any was (the page is then laid out again).
    pub(crate) fn wake_near(&mut self) -> bool {
        let Some(live) = self.page.live() else { return false };
        if live.asleep_count() == 0 {
            return false;
        }
        let asleep = live.asleep_places();
        let shifts = self.screen_shifts();
        let wake: Vec<lilyframe_compiler::html::ElementId> = asleep
            .into_iter()
            .filter(|&(place, _, width, height)| match place.and_then(|p| self.doc.box_of(p).map(|b| (p, b))) {
                Some((p, b)) => {
                    let wake = (b.width - width).abs() > 0.5 || self.near_screen(b.y, b.height, shifts[p], WAKE_SCREENS);
                    if (b.height - height).abs() > 0.5 && traced() {
                        eprintln!("trace: dormant: place {p} asleep {:.1} tall, slept at {height:.1}", b.height);
                    }
                    if wake && traced() {
                        eprintln!(
                            "trace: dormant: wake place {p} y {:.1} h {:.1} w {:.1} (slept at {width:.1}) shift {:.1} scroll_y {:.1} offsets {:?}",
                            b.y,
                            b.height,
                            b.width,
                            shifts[p],
                            self.scroll_y,
                            self.doc.scroll_offsets().collect::<Vec<_>>()
                        );
                    }
                    wake
                }
                // (Out of the page, or no box: built again as it is.)
                None => place.is_some(),
            })
            .map(|(_, e, _, _)| e)
            .collect();
        if wake.is_empty() {
            return false;
        }
        let started = std::time::Instant::now();
        let change = self.page.live_mut().map(|l| l.wake(Some(&wake)));
        let woke = change.is_some_and(|c| self.take_dormant_change(c));
        if woke && crate::trace::enabled() {
            eprintln!("trace: dormant: {} elements woken in {:.1} ms ({} nodes)", wake.len(), started.elapsed().as_secs_f64() * 1000.0, self.page.nodes.len());
        }
        woke
    }

    /// The scroll containers' offsets as they were before elements slept or woke (`take_dormant_change`), put back now
    /// that the page is laid out again.
    pub(crate) fn restore_dormant_scrolls(&mut self) {
        for (n, x, y) in std::mem::take(&mut self.dormant_scrolls) {
            let now = self.doc.scroll_offsets().find(|o| o.0 == n).map_or((0.0, 0.0), |o| (o.1, o.2));
            if now != (x, y) {
                self.doc.scroll(n, x, y);
            }
        }
    }

    /// Every element asleep woken (what reads the whole page: a search, a selection of all of it, a capture); whether
    /// any was.
    pub fn wake_all_asleep(&mut self) -> bool {
        if self.page.live().is_none_or(|l| l.asleep_count() == 0) {
            return false;
        }
        let change = self.page.live_mut().map(|l| l.wake(None));
        change.is_some_and(|c| self.take_dormant_change(c))
    }

    /// The elements a large change held out of the page (`LiveStates::hold_back`) brought in a part at a time once that
    /// change is shown: the page laid out, what is far from the screen put to sleep (`sleep_offscreen`), then the next
    /// part built and shown (`LiveStates::release_held`), until all of it is in; all the rest at once when nothing
    /// slept (or the window has no size yet). Err: the view is left half changed, and the page must be compiled again.
    pub(crate) fn bring_in_held(&mut self) -> Result<(), String> {
        let started = std::time::Instant::now();
        let (mut parts, mut slept_parts, mut laid_out) = (0usize, 0usize, 0.0f64);
        while self.page.live().is_some_and(crate::live::LiveStates::holds_back) {
            let (w, h) = (self.bounds.w as f64, self.bounds.h as f64);
            let mut slept = false;
            if w > 0.0 && h > 0.0 {
                let t = std::time::Instant::now();
                self.doc.layout(&self.page, w, h).map_err(|e| e.0)?;
                laid_out += t.elapsed().as_secs_f64() * 1000.0;
                self.dormant_key = None;
                slept = self.sleep_offscreen();
                if self.recompile_wanted {
                    return Err("what is far from the screen could not sleep".into());
                }
                // (A scroll container's offset the core may have clamped put back once laid out again: none to put back
                // when they are all at 0, as at a page's first build.)
                if slept {
                    if self.dormant_scrolls.iter().any(|&(_, x, y)| x != 0.0 || y != 0.0) {
                        self.doc.layout(&self.page, w, h).map_err(|e| e.0)?;
                        self.restore_dormant_scrolls();
                    } else {
                        self.dormant_scrolls.clear();
                    }
                }
            }
            let budget = if slept { crate::live::HOLD_PART } else { usize::MAX };
            let Some(live) = self.page.live_mut() else { break };
            match live.release_held(budget) {
                Ok(Some(change)) => self.rebase(&change)?,
                Ok(None) => break,
                Err(why) => return Err(why.to_string()),
            }
            parts += 1;
            slept_parts += usize::from(slept);
        }
        // (What it rests at is new: looked at again once it rests.)
        self.dormant_key = None;
        if crate::trace::enabled() {
            eprintln!(
                "trace: dormant: held elements brought in {parts} parts ({slept_parts} after a sleep) in {:.1} ms, {laid_out:.1} of it laid out ({} asleep, {} nodes, {:.1} MB)",
                started.elapsed().as_secs_f64() * 1000.0,
                self.page.live().map_or(0, |l| l.asleep_count()),
                self.page.nodes.len(),
                crate::trace::private_mb()
            );
        }
        Ok(())
    }

    /// The window went to a screen of another scale (`lilyframe_host::set_screen_scale`): the page's lines are measured for
    /// it, the document made afresh at its next layout, as a browser lays a page out again when its devicePixelRatio
    /// changes.
    pub(crate) fn fit_screen(&mut self) {
        if self.doc.for_another_screen() {
            self.doc_afresh();
        }
    }

    /// The core's document made afresh (`Document::start_afresh`) once most of the page is dormant: what it kept for
    /// the nodes put aside given back, the focus put back after its next layout (`refocus`).
    pub(crate) fn doc_afresh(&mut self) {
        let started = std::time::Instant::now();
        let (focused, visible) = self.doc.focused();
        if let Err(e) = self.doc.start_afresh() {
            eprintln!("froglight: the page's document cannot be made afresh ({}): kept as it is", e.0);
            return;
        }
        if self.refocus.is_none() {
            self.refocus = focused.map(|n| (n, visible));
        }
        if crate::trace::enabled() {
            eprintln!(
                "trace: dormant: document made afresh in {:.1} ms ({} nodes, {:.1} MB)",
                started.elapsed().as_secs_f64() * 1000.0,
                self.page.nodes.len(),
                crate::trace::private_mb()
            );
        }
    }

    /// A tree changed by sleeping or waking shown (`rebase`); the page compiled again when that cannot be done. The
    /// scroll containers' offsets are put back once it is laid out (`restore_dormant_scrolls`): the core clamps them
    /// after each batch to what its boxes as last laid out reach, which the elements taken out of the asleep ones no
    /// longer do (a list scrolled to 70,000 px came back at 66,616).
    fn take_dormant_change(&mut self, change: Result<Option<crate::live::TreeChange>, &'static str>) -> bool {
        match change {
            Ok(Some(change)) => {
                let before: Vec<(usize, f64, f64)> = self.doc.scroll_offsets().collect();
                self.dormant_scrolls = before.into_iter().filter_map(|(n, x, y)| change.place(n).map(|m| (m, x, y))).collect();
                if let Err(e) = self.rebase(&change) {
                    eprintln!("froglight: the page's elements far from the screen cannot sleep or wake in place ({e}): compiled again");
                    self.recompile_wanted = true;
                } else if self.doc.wants_afresh() {
                    self.doc_afresh();
                }
                // (What it rested at is new: looked at again once it rests.)
                self.dormant_key = None;
                true
            }
            Ok(None) => false,
            Err(why) => {
                eprintln!("froglight: the page's elements far from the screen cannot sleep or wake ({why}): compiled again");
                self.recompile_wanted = true;
                true
            }
        }
    }
}
