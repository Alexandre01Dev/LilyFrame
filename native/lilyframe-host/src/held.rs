//! The page scrolled while its thread is busy: a script that runs for half a second (YouTube adding twenty comments),
//! or its changes being compiled.
//!
//! A page's scripts, its styles and its frames share one thread, so a page scrolled while a script ran stood still until
//! the script ended, however fast the frames around it were. Chromium's compositor has the page's picture and moves it on
//! a thread of its own. Here the page's thread does it, in the script's breaks (V8's interrupts) and between two steps of
//! the host's own work:
//!
//! - before the first change the script makes, or at its first break, the page is drawn into a list a window longer than
//!   what shows, each item noted with what moves it (`HeldPicture`): from there on nothing of the page is read;
//! - while the user goes on scrolling, a thread (`Pacer`) asks for a break at each frame of the screen, and the list is
//!   moved to where the scroll is by then and drawn (`Keeper::turn`);
//! - the scroll events stay queued. The page is given them after its script, as before: it sees its scroll move only then,
//!   and ends where the picture was.
//!
//! As in Chromium, only a scroll its page let through goes on alone: one begun before the script, over the window (not
//! over a box or an iframe), which no script cancelled.

use std::cell::Cell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::draw::{ClipRound, DrawList, ItemKind, Rect};
use crate::scroll::{ScrollAnimation, ScrollBehavior};
use crate::view::{Host, View};
use crate::view_link::{Input, now_us};

/// What an item of a held picture moves with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Part {
    /// The window: what is fixed in it, its bars.
    Still,
    /// The page's scroll.
    Page,
    /// A sticky box (its place in the picture's `sticky`), which follows the page's scroll until its edge holds it.
    Sticky(u32),
}

/// From this item, clip, matrix and shape of the list on, `part`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Mark {
    items: usize,
    clips: usize,
    matrices: usize,
    shapes: usize,
    part: Part,
}

/// A page being drawn to be held (`View::hold`).
#[derive(Default)]
pub(crate) struct Holding {
    /// How far above and below the window it is drawn.
    pub above: f32,
    pub below: f32,
    pub marks: Vec<Mark>,
    /// The window's bar: its items, and among them its thumb's.
    pub bar: (usize, usize),
}

impl Holding {
    pub fn mark(&mut self, list: &DrawList, part: Part) {
        if self.marks.last().is_none_or(|m| m.part != part) {
            self.marks.push(Mark {
                items: list.items.len(),
                clips: list.clips.len(),
                matrices: list.matrices.len(),
                shapes: list.shapes.len(),
                part,
            });
        }
    }
}

/// A sticky box as the core placed it (as at a scroll of 0) and what holds it.
#[derive(Debug, Clone, Copy)]
pub(crate) struct StickyBox {
    pub node: usize,
    /// Its top in the page where the flow puts it, nothing around it stuck, and where the core drew it.
    pub y: f32,
    pub scene_y: f32,
    pub height: f32,
    pub top: Option<f32>,
    pub bottom: Option<f32>,
    /// How far its margin box is from its containing block's top and bottom there (below 0: past it), which it does not
    /// leave.
    pub before: f32,
    pub after: f32,
    /// The sticky boxes it and its containing block are in, by their places in the list (before its own): they move with
    /// those. (A cell of a sticky row is in the row, and its containing block, the table, is not.)
    pub outer: Option<usize>,
    pub block_outer: Option<usize>,
}

impl StickyBox {
    /// From where the core drew each of `boxes` to where it belongs in a window `height` high scrolled to `scroll_y`.
    pub fn offsets(boxes: &[StickyBox], scroll_y: f32, height: f32) -> Vec<f32> {
        // How far each is moved from where the flow puts it, those it is in with it.
        let mut moved: Vec<f32> = Vec::with_capacity(boxes.len());
        for b in boxes {
            let of = |outer: Option<usize>| outer.map_or(0.0, |outer| moved[outer]);
            let (with, block) = (of(b.outer), of(b.block_outer));
            // (As the core at a scroll of 0, `sticky_axis_shift`: its bottom inset, then its top one, which wins.)
            let (view_top, mut own) = (b.y + with - scroll_y, 0.0f32);
            if let Some(bottom) = b.bottom {
                own -= (view_top + b.height - (height - bottom)).max(0.0).min((b.before + with - block).max(0.0));
            }
            if let Some(top) = b.top {
                own += (top - (view_top + own)).max(0.0).min((b.after - with + block - own).max(0.0));
            }
            moved.push(with + own);
        }
        boxes.iter().zip(moved).map(|(b, moved)| b.y - b.scene_y + moved).collect()
    }
}

/// The page's picture, longer than its window, to be drawn at another scroll than the one it was made at.
pub struct HeldPicture {
    pub list: DrawList,
    marks: Vec<Mark>,
    sticky: Vec<StickyBox>,
    /// Whether a clip's rounded corners are its own (else those of the clip it is in).
    own_round: Vec<bool>,
    /// The shapes drawn through a matrix, which moves them.
    in_matrix: Vec<bool>,
    /// The window's bar's thumb: its items, how far it goes for each unit scrolled.
    thumb: Vec<usize>,
    thumb_step: f32,
    window_height: f32,
    /// Device pixels a unit of the page: all moves by whole ones, as when it is drawn again.
    pixels: f32,
    /// The scroll it is moved to now, and those it can show.
    at: f32,
    first: f32,
    last: f32,
}

impl HeldPicture {
    /// The scroll it shows.
    pub fn at(&self) -> f32 {
        self.at
    }

    /// Moved to a scroll of `y` (the nearest it can show); whether it moved.
    pub fn move_to(&mut self, y: f32) -> bool {
        let y = y.clamp(self.first, self.last);
        if y == self.at {
            return false;
        }
        let device = |v: f32| (v * self.pixels).round() / self.pixels;
        let (at, height) = (self.at, self.window_height);
        let [from, to] = [at, y].map(|scroll| StickyBox::offsets(&self.sticky, scroll, height));
        let by = |part: Part| match part {
            Part::Still => 0.0,
            Part::Page => device(at) - device(y),
            Part::Sticky(i) => device(to[i as usize] - y) - device(from[i as usize] - at),
        };
        let (page, moved) = (y - at, self.marks.iter().map(|m| by(m.part)).collect::<Vec<f32>>());
        let list = &mut self.list;
        let raw = list.raw_clips.as_mut().expect("a held picture keeps its clips as they were pushed");
        let end = Mark { items: list.items.len(), clips: raw.len(), matrices: list.matrices.len(), shapes: list.shapes.len(), part: Part::Still };
        for (k, (m, &d)) in self.marks.iter().zip(&moved).enumerate().filter(|(_, (_, d))| **d != 0.0) {
            let to = self.marks.get(k + 1).unwrap_or(&end);
            // (What is drawn through a matrix is moved by it; a layer's bounds without a place have none.)
            for item in list.items[m.items..to.items].iter_mut().filter(|i| i.matrix == 0 && (i.rect.w, i.rect.h) != (0.0, 0.0)) {
                item.rect.y += d;
            }
            crate::draw::move_matrices(&mut list.matrices, &mut list.tilts, m.matrices..to.matrices, (0.0, d));
            for (shape, _) in list.shapes[m.shapes..to.shapes].iter_mut().zip(&self.in_matrix[m.shapes..to.shapes]).filter(|(_, in_matrix)| !**in_matrix) {
                if shape.cut != [0.0; 4] {
                    shape.cut[1] += d;
                }
                if !shape.image_rect.is_empty() {
                    shape.image_rect.y += d;
                }
                if !shape.part.is_empty() {
                    shape.part.y += d;
                }
            }
            for i in m.clips..to.clips {
                raw[i].0.y += d;
                if self.own_round[i] {
                    list.clip_rounds[i].rect.y += d;
                }
            }
        }
        // The clips cut again by those around them, which may not have moved as they did.
        for (i, &(rect, around)) in raw.iter().enumerate() {
            let around = usize::try_from(around).ok();
            list.clips[i] = around.map_or(rect, |a| rect.intersect(&list.clips[a]));
            if !self.own_round[i] {
                list.clip_rounds[i] = around.map_or(ClipRound::default(), |a| list.clip_rounds[a]);
            }
        }
        for &i in &self.thumb {
            list.items[i].rect.y += page * self.thumb_step;
        }
        self.at = y;
        true
    }
}

impl View {
    /// What moves `n` when the page scrolls (`shift`).
    pub(crate) fn part_of(&self, n: Option<usize>) -> Part {
        match n {
            Some(n) if self.holds_scroll() && n != self.page.root() && !self.is_fixed(n) => self
                .sticky_of
                .get(&n)
                .and_then(|of| self.sticky_boxes.iter().position(|b| b.node == *of))
                .map_or(Part::Page, |i| Part::Sticky(i as u32)),
            _ => Part::Still,
        }
    }

    /// The page as its last frame drew it, `above` and `below` its window too, to be moved while its thread is busy.
    /// None where the page has changed since (nothing of what it holds could be drawn as it was), or moves otherwise
    /// than up and down.
    pub fn hold_picture(&mut self, host: &mut dyn Host, above: f32, below: f32) -> Option<HeldPicture> {
        let plain = !self.nested
            && self.scrolls()
            && !self.pinch.magnified()
            && (self.scroll_x, self.stretch) == (0.0, 0.0)
            // (Nor up from its first line: what it is held by counts down.)
            && !self.page_goes_back()[1]
            && self.bounce.is_none()
            && !self.selecting
            && self.date_picker.is_none()
            && self.fixed.get().is_some()
            && self.frames > 0;
        let current = self.doc.paint_is_current() && self.plan.as_ref().is_some_and(|p| p.valid && p.revision == self.doc.paint_read());
        if !plain || !current {
            return None;
        }
        let mut list = DrawList::new();
        list.round_shapes = host.round_shapes();
        list.cut_shapes = list.round_shapes && host.cut_shapes();
        list.fine_shapes = list.round_shapes && host.fine_shapes();
        list.round_clips = host.round_clips();
        list.pixel_scale = self.pixel_ratio;
        list.raw_clips = Some(Vec::new());
        // (The page scrolled since its last frame, by the fingers or for the one being made: its sticky boxes, placed for
        // that one, were drawn as far from their place as it went.)
        self.place_sticky();
        self.hold = Some(Holding { above, below, ..Holding::default() });
        self.paint_page(host, &mut list, self.bounds, self.pixel_ratio);
        let hold = self.hold.take()?;
        let raw = list.raw_clips.as_ref()?;
        let own_round = (0..raw.len())
            .map(|i| list.clip_rounds[i].is_round() && usize::try_from(raw[i].1).map_or(true, |a| list.clip_rounds[a] != list.clip_rounds[i]))
            .collect();
        let mut in_matrix = vec![false; list.shapes.len()];
        for item in list.items.iter().filter(|i| i.kind == ItemKind::Shape && i.matrix != 0) {
            if let Some(shape) = (item.texture as usize).checked_sub(1).and_then(|s| in_matrix.get_mut(s)) {
                *shape = true;
            }
        }
        // The thumb, and how far it goes from one end of the page to the other.
        let (at, max) = (self.scroll_y, self.max_scroll_y());
        let now = self.bar_geometry().thumb;
        let mut thumb_at = |y: f32| {
            self.scroll_y = y;
            self.bar_geometry().thumb.y
        };
        let (first, last) = (thumb_at(0.0), thumb_at(max));
        self.scroll_y = at;
        // (No further than the core painted the page: `follow_paint_window`.)
        let (top, bottom) = self.doc.paint_window().map_or((0.0, f32::MAX), |(top, bottom)| (top as f32, bottom as f32));
        let holds = |r: &Rect| r.h <= now.h + 1.0 && r.y >= now.y - 1.0 && r.y + r.h <= now.y + now.h + 1.0;
        let thumb = (hold.bar.0..hold.bar.1).filter(|&i| holds(&list.items[i].rect)).collect();
        Some(HeldPicture {
            marks: hold.marks,
            sticky: self.sticky_boxes.clone(),
            own_round,
            in_matrix,
            thumb,
            thumb_step: if max > 0.0 { (last - first) / max } else { 0.0 },
            window_height: self.bounds.h,
            pixels: self.pixel_ratio.max(1.0),
            at,
            first: (at - above).max(top).clamp(0.0, at),
            last: (at + below).min(bottom - self.bounds.h).min(max).max(at),
            list,
        })
    }

    /// The window's scroll as it goes on without the page (`Scroll`); None when the last scroll was not the window's
    /// (a box's, an iframe's), was cancelled by a script, or is over.
    pub fn scroll_going_on(&self) -> Option<Scroll> {
        let recent = self.window_scrolled.is_some_and(|at| at.elapsed() < STILL_SCROLLING);
        let plain = !self.nested && self.scrolls() && !self.pinch.magnified() && (self.scroll_x, self.stretch) == (0.0, 0.0) && !self.page_goes_back()[1] && self.bounce.is_none();
        (plain && (recent || self.motion.running) && self.max_scroll_y() > 0.0).then(|| Scroll {
            started: self.scroll_y,
            down: self.scrolled_down,
            y: self.scroll_y,
            max: self.max_scroll_y(),
            height: self.bounds.h,
            units: self.zoom,
            motion: self.motion.clone(),
            axis: self.axis_lock,
            behavior: self.options.behavior.clone(),
            taken: 0,
            stopped: false,
        })
    }

    /// The scroll events a held picture was moved by, now given to the page: the wheel's easing goes on from where the
    /// picture was, not from where the page stood.
    pub fn carry_scroll(&mut self, went: &Scroll) {
        if self.motion.running && (self.motion.target() - went.motion.target()).abs() < 1.0 {
            self.motion = went.motion.clone();
            self.motion.running = true;
        }
    }

    /// The page shown where its scroll went on to (`Scroll`), until the events that take it there are given it: where it
    /// is, to go back to first (`restore_scroll`).
    pub fn lead_scroll(&mut self, went: &mut Scroll) -> ScrollBase {
        let base = ScrollBase { y: self.scroll_y, motion: self.motion.clone() };
        let y = went.now();
        self.motion = went.motion.clone();
        self.scroll_y = y;
        base
    }

    pub fn restore_scroll(&mut self, base: &ScrollBase) {
        self.scroll_y = base.y;
        self.motion = base.motion.clone();
    }

    /// The last scroll was taken by the page, not by its window.
    pub fn scroll_was_taken(&mut self) {
        self.window_scrolled = None;
    }
}

/// How long after the window's last scroll event the next one is still the same scroll's (Chromium's wheel latching).
const STILL_SCROLLING: Duration = Duration::from_millis(500);

/// Where a page shown ahead of its scroll is (`View::lead_scroll`).
#[derive(Clone, Debug)]
pub struct ScrollBase {
    y: f32,
    motion: ScrollAnimation,
}

/// Where the window's scroll goes while its page's thread is busy, from the events not yet given to the page.
#[derive(Clone, Debug)]
pub struct Scroll {
    started: f32,
    /// Whether it goes down, by the last event that moved it.
    down: bool,
    y: f32,
    max: f32,
    height: f32,
    /// The page's zoom.
    units: f32,
    motion: ScrollAnimation,
    axis: Option<u8>,
    behavior: ScrollBehavior,
    /// How many of the events waiting were taken in.
    taken: usize,
    stopped: bool,
}

impl Scroll {
    /// Takes in the events waiting that it has not yet (`waiting`: all of them, in order): the scroll's, up to the first
    /// that may be something else for the page (a press, a key, another gesture, a wheel with a key held).
    pub fn take(&mut self, waiting: &[Input]) {
        use crate::input::scroll_phase::{BEGAN, MAY_BEGIN};
        for input in waiting.iter().skip(self.taken) {
            if self.stopped {
                return;
            }
            match *input {
                Input::Move { .. } => {}
                Input::Scroll { dy, mods: 0, .. } => {
                    let delta = self.behavior.wheel_delta(-dy, self.height as f64);
                    self.down = if delta != 0.0 { delta > 0.0 } else { self.down };
                    let from = if self.motion.running { self.motion.target() } else { self.y as f64 };
                    if crate::scroll::precise_notches(-dy) || !self.behavior.smooth_wheel {
                        self.motion.stop();
                        self.y = (self.y as f64 + delta).clamp(0.0, self.max as f64) as f32;
                    } else if delta != 0.0 {
                        let target = (from + delta).clamp(0.0, self.max as f64);
                        // (From where it is by now, as `View::scroll_by`.)
                        let here = if self.motion.running { self.motion.position() } else { self.y as f64 };
                        self.motion.start(here, target, self.behavior.wheel_duration(target - here));
                    }
                }
                Input::Precise { dx, dy, phase, momentum, mods: 0 } if momentum != 0 || (phase != BEGAN && phase != MAY_BEGIN) => {
                    let (dx, dy) = (dx as f32 / self.units, dy as f32 / self.units);
                    if self.axis.is_none() && (dx != 0.0 || dy != 0.0) {
                        self.axis = Some(if dx.abs() > 2.0 * dy.abs() { 1 } else if dy.abs() > 2.0 * dx.abs() { 2 } else { 0 });
                    }
                    if dy != 0.0 && self.axis != Some(1) {
                        self.motion.stop();
                        (self.y, self.down) = ((self.y + dy).clamp(0.0, self.max), dy > 0.0);
                    }
                }
                _ => {
                    self.stopped = true;
                    return;
                }
            }
            self.taken += 1;
        }
    }

    /// Where the page's own scroll is.
    pub fn started_at(&self) -> f32 {
        self.started
    }

    /// Where it went from, where it is and how far it can go, for a trace.
    pub fn told(&self) -> String {
        format!("scroll {:.0} to {:.0} of {:.0}{}", self.started, self.y, self.max, if self.stopped { ", stopped" } else { "" })
    }

    pub fn goes_down(&self) -> bool {
        self.down
    }

    /// Where the scroll is now.
    pub fn now(&mut self) -> f32 {
        if self.motion.running {
            self.y = self.motion.position().clamp(0.0, self.max as f64) as f32;
        }
        self.y
    }
}

/// Who draws the page while its thread is busy: the window's host.
pub trait Keeper {
    /// The page is about to change, or its script goes on for long: its picture is made now, if it was not.
    fn keep(&mut self, view: &mut View);
    /// A frame's time went by with the page's thread still busy: the picture is drawn where the scroll is now.
    fn turn(&mut self);
}

/// Whether the page's scripts are worth a picture as they take their turn while the user scrolls: not once several turns
/// in a row were short. It is made before what they change, whether they then last or not, and a page animated by its
/// scripts changes at every frame: animejs.com scrolled at 20 frames a second, a fifth of each for a picture never drawn.
#[derive(Debug, Default)]
pub struct Worth {
    short: u8,
}

impl Worth {
    /// A turn this long would have stopped the scroll: two frames at 60 Hz.
    const LONG: Duration = Duration::from_millis(33);
    /// How many short ones in a row say that the next will be.
    const SHORT_ENOUGH: u8 = 4;

    pub fn it(&self) -> bool {
        self.short < Self::SHORT_ENOUGH
    }

    /// A turn is over: how long the scripts took, the picture's own time left out.
    pub fn took(&mut self, scripts: Duration) {
        self.short = if scripts >= Self::LONG { 0 } else { self.short.saturating_add(1) };
    }
}

/// How a script is asked for a break from another thread (`lfjs_ask_turn` and its world).
#[derive(Clone, Copy)]
pub struct Asker(pub unsafe extern "C" fn(*mut c_void), pub *mut c_void);

// SAFETY: the world is asked only between `with_keeper`'s start and its end, under the pacer's lock.
unsafe impl Send for Asker {}

/// How long the page's thread is busy before the scroll goes on without it: a turn shorter than that costs no picture.
const BUSY: Duration = Duration::from_millis(10);

thread_local! {
    static KEEPER: Cell<Option<*mut (dyn Keeper + 'static)>> = const { Cell::new(None) };
}

/// Whether a turn was asked and not taken yet.
static ASKED: AtomicBool = AtomicBool::new(false);
/// When the last scroll event came (`now_us`).
static SCROLLED: AtomicU64 = AtomicU64::new(0);

struct Busy {
    since: Instant,
    step: Duration,
    asker: Option<Asker>,
    asked_at: Option<Instant>,
}

struct Pacer {
    busy: Mutex<Option<Busy>>,
    wake: Condvar,
}

fn pacer() -> &'static Pacer {
    static PACER: OnceLock<&'static Pacer> = OnceLock::new();
    PACER.get_or_init(|| {
        lilyframe_compiler::breaks::on_break(host_turn);
        lilyframe_ui::breaks::on_break(host_turn);
        let pacer: &'static Pacer = Box::leak(Box::new(Pacer { busy: Mutex::new(None), wake: Condvar::new() }));
        let _ = std::thread::Builder::new().name("scroll pacer".into()).spawn(move || {
            let mut busy = pacer.busy.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                let Some(b) = busy.as_mut() else {
                    busy = pacer.wake.wait(busy).unwrap_or_else(|e| e.into_inner());
                    continue;
                };
                let now = Instant::now();
                let due = b.asked_at.map_or(b.since + BUSY, |at| at + b.step);
                if now < due {
                    busy = pacer.wake.wait_timeout(busy, due - now).unwrap_or_else(|e| e.into_inner()).0;
                    continue;
                }
                b.asked_at = Some(now);
                if !ASKED.swap(true, Relaxed)
                    && let Some(Asker(ask, world)) = b.asker
                {
                    // SAFETY: the world lives: its call ends only once `with_keeper` has this lock.
                    unsafe { ask(world) };
                }
            }
        });
        pacer
    })
}

/// A scroll event came for the page (on any thread, as it is received).
pub fn scroll_came() {
    SCROLLED.store(now_us(), Relaxed);
}

/// Whether the user is scrolling, or was a moment ago.
pub fn scrolling() -> bool {
    now_us().saturating_sub(SCROLLED.load(Relaxed)) < STILL_SCROLLING.as_micros() as u64
}

/// Runs `f`, which gives the page's scripts their turn; if it lasts, `keeper` draws the page each `step` meanwhile.
pub fn with_keeper<R>(keeper: &mut dyn Keeper, asker: Option<Asker>, step: Duration, f: impl FnOnce() -> R) -> R {
    struct Done;
    impl Drop for Done {
        fn drop(&mut self) {
            *pacer().busy.lock().unwrap_or_else(|e| e.into_inner()) = None;
            ASKED.store(false, Relaxed);
            KEEPER.with(|k| k.set(None));
        }
    }
    // SAFETY: only the lifetime is changed: the pointer is forgotten when this returns (`Done`), the borrow it is of
    // still held.
    let keeper = unsafe { std::mem::transmute::<*mut (dyn Keeper + '_), *mut (dyn Keeper + 'static)>(keeper) };
    KEEPER.with(|k| k.set(Some(keeper)));
    let _done = Done;
    let pacer = pacer();
    *pacer.busy.lock().unwrap_or_else(|e| e.into_inner()) = Some(Busy { since: Instant::now(), step, asker, asked_at: None });
    pacer.wake.notify_one();
    f()
}

/// The keeper called with nothing else of it in progress.
fn keeper(f: impl FnOnce(&mut dyn Keeper)) {
    if let Some(k) = KEEPER.with(Cell::take) {
        // SAFETY: set by `with_keeper` for as long as it runs, on this thread; taken out meanwhile, so that it is
        // borrowed once.
        f(unsafe { &mut *k });
        KEEPER.with(|slot| slot.set(Some(k)));
    }
}

/// The page is about to change by its scripts.
pub(crate) fn before_change(view: &mut View) {
    keeper(|k| k.keep(view));
}

/// A script's break (the bridge's `held.turn`).
pub(crate) fn script_turn(view: &mut View) {
    if ASKED.swap(false, Relaxed) {
        keeper(|k| {
            k.keep(view);
            k.turn();
        });
    }
}

/// Between two steps of the host's own work on the page: a turn, if one is due. Nothing of the page is read.
pub(crate) fn host_turn() {
    // (A thread that helps, or the keeper at work: not this one's to take.)
    if ASKED.load(Relaxed) && KEEPER.get().is_some() && ASKED.swap(false, Relaxed) {
        keeper(|k| k.turn());
    }
}
