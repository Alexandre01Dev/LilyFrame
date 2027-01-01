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

use std::collections::HashMap;

use crate::draw::{ClipRound, DrawList, Item, ItemKind, Rect};
use crate::lead::{Moves, Piece};
use crate::scroll::{ScrollAnimation, ScrollBehavior};
use crate::view::{Host, View};
use crate::view_link::{Input, now_us};

/// What an item of a held picture moves with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Part {
    /// The window: what is fixed in it.
    Still,
    /// Its scroll bar.
    Bar,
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
#[derive(Clone)]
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

    /// What each mark's part covers of the list: from it to the next one that says anything.
    fn ends(&self) -> Vec<Mark> {
        let (list, raw) = (&self.list, self.list.raw_clips.as_ref().map_or(0, Vec::len));
        let end = Mark { items: list.items.len(), clips: raw, matrices: list.matrices.len(), shapes: list.shapes.len(), part: Part::Still };
        self.marks.iter().skip(1).copied().chain([end]).collect()
    }

    /// Each mark's part moved down by that much; the clips as they were pushed, not yet cut by one another.
    fn shift(&mut self, moved: &[f32]) {
        let ends = self.ends();
        let list = &mut self.list;
        let raw = list.raw_clips.as_mut().expect("a held picture keeps its clips as they were pushed");
        for ((m, to), &d) in self.marks.iter().zip(&ends).zip(moved).filter(|(_, d)| **d != 0.0) {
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
            Part::Still | Part::Bar => 0.0,
            Part::Page => device(at) - device(y),
            Part::Sticky(i) => device(to[i as usize] - y) - device(from[i as usize] - at),
        };
        let (page, moved) = (y - at, self.marks.iter().map(|m| by(m.part)).collect::<Vec<f32>>());
        self.shift(&moved);
        let list = &mut self.list;
        let raw = list.raw_clips.as_ref().expect("a held picture keeps its clips as they were pushed");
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

/// A held picture as one surface holds it for a window that moves it (`lead`): what goes with the page first, further than
/// the window shows, then the pieces that stay where they are, on nothing.
pub struct Tall {
    pub list: DrawList,
    /// (What the page has heard, and where it is asked first, are its host's to say.)
    pub moves: Moves,
    /// The surface's rows, the pieces' under the picture's.
    pub height: i32,
}

/// What a mark's items do while the window moves the picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Goes {
    Along,
    Stays,
    Bar,
}

impl HeldPicture {
    /// The picture with `above` and `below` its window, for one `width` pixels wide to move, the scroll going `down` or up;
    /// `behind`: the colour behind the page.
    /// Why not, where what stays and what moves cannot be parted: the page then moves when it is drawn again, as ever.
    pub fn tall(&self, above: f32, below: f32, down: bool, width: i32, behind: u32) -> Result<Tall, &'static str> {
        let (px, at, height) = (self.pixels, self.at, self.window_height);
        let (wide, view) = (width as f32 / px, (height * px).round() as i32);
        let (mut first, mut last) = ((at - above).clamp(self.first.min(at), at), (at + below).clamp(at, self.last.max(at)));
        let (list, ends, raw) = (&self.list, self.ends(), self.list.raw_clips.as_ref().ok_or("no clips as they were pushed")?);
        // (What was drawn before anything was noted.)
        if self.marks.first().is_none_or(|m| m.items > 0 || m.clips > 0) {
            return Err("something is drawn before anything is noted");
        }
        let mut goes: Vec<Goes> = Vec::with_capacity(self.marks.len());
        for (m, to) in self.marks.iter().zip(&ends) {
            goes.push(match m.part {
                Part::Still => Goes::Stays,
                Part::Bar => Goes::Bar,
                Part::Page => Goes::Along,
                Part::Sticky(_) if to.items == m.items && to.clips == m.clips => Goes::Along,
                Part::Sticky(i) => self.sticky_goes(i as usize, down, (&mut first, &mut last)),
            });
        }
        let rows_to = |scroll: f32| ((scroll - at).abs() * px + 0.01).floor() as i32;
        let (up, below) = (rows_to(first), rows_to(last));
        let rows = up + view + below;
        let (up_by, down_by) = (up as f32 / px, below as f32 / px);
        let window = Rect::new(0.0, 0.0, wide, height);
        let covers = |r: &Rect| r.x <= 0.5 && r.y <= 0.5 && r.right() >= wide - 0.5 && r.bottom() >= height - 0.5;
        // Where an item is drawn in the window, as it is seen there.
        let shown = |i: &Item| -> Option<Rect> {
            if matches!(i.kind, ItemKind::LayerBegin | ItemKind::LayerEnd | ItemKind::LayerMask) {
                return None;
            }
            let r = match (i.matrix as usize).checked_sub(1).and_then(|m| list.matrices.get(m)) {
                None => i.rect,
                Some(m) => {
                    let corners = [(i.rect.x, i.rect.y), (i.rect.right(), i.rect.y), (i.rect.x, i.rect.bottom()), (i.rect.right(), i.rect.bottom())];
                    let corners = corners.map(|(x, y)| (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]));
                    let least = |of: fn(&(f32, f32)) -> f32| corners.iter().map(of).fold(f32::MAX, f32::min);
                    let most = |of: fn(&(f32, f32)) -> f32| corners.iter().map(of).fold(f32::MIN, f32::max);
                    let (x, y) = (least(|c| c.0), least(|c| c.1));
                    Rect::new(x, y, most(|c| c.0) - x, most(|c| c.1) - y)
                }
            };
            let r = usize::try_from(i.clip).ok().map_or(r, |c| r.intersect(&list.clips[c]));
            (!r.is_empty()).then_some(r)
        };
        let of = |k: usize| self.marks[k].items..ends[k].items;
        // What is behind the whole page and stays, one colour: as well under the picture that moves, all along it.
        let begins = (0..goes.len()).find(|&k| goes[k] == Goes::Along && !of(k).is_empty()).unwrap_or(goes.len());
        let mut grounds: Vec<usize> = Vec::new();
        for k in 0..begins {
            if goes[k] != Goes::Stays || of(k).is_empty() {
                continue;
            }
            let plain = |i: &Item| {
                i.kind == ItemKind::Rect && (i.radius, i.bottom_radius, i.matrix) == (0.0, 0.0, 0) && covers(&i.rect) && usize::try_from(i.clip).map_or(true, |c| covers(&list.clips[c]))
            };
            // (Its colour alone: a clip of the window's, noted with it, stays.)
            if list.items[of(k)].iter().all(plain) {
                grounds.push(k);
            }
        }
        let goes_of = |k: usize| if grounds.contains(&k) { Goes::Along } else { goes[k] };
        // A layer is one picture: it goes, or it stays.
        let mut open = 0i32;
        let mut before: Option<Goes> = None;
        for k in (0..goes.len()).filter(|&k| !of(k).is_empty()) {
            if open != 0 && before.is_some_and(|b| b != goes_of(k)) {
                return Err("a layer both goes and stays");
            }
            before = Some(goes_of(k));
            for i in &list.items[of(k)] {
                open += match i.kind {
                    ItemKind::LayerBegin => 1,
                    ItemKind::LayerEnd => -1,
                    _ => 0,
                };
            }
        }
        // How far a blur or a shadow goes past what it is of.
        let reach = list.filters.iter().map(|f| f.reach(1.0) as f32).fold(0.0, f32::max);
        // The box of each piece that stays; under nothing that moves and is painted over it.
        let mut boxes: HashMap<Goes, Rect> = HashMap::new();
        for k in (0..goes.len()).filter(|&k| goes_of(k) != Goes::Along) {
            let items = &list.items[of(k)];
            let grown = if items.iter().any(|i| i.kind == ItemKind::LayerBegin && i.texture != 0) { reach } else { 0.0 };
            let around = |a: Rect, b: Rect| {
                let (x, y) = (a.x.min(b.x), a.y.min(b.y));
                Rect::new(x, y, a.right().max(b.right()) - x, a.bottom().max(b.bottom()) - y)
            };
            let Some(own) = items.iter().filter_map(shown).reduce(around) else { continue };
            let own = Rect::new(own.x - grown, own.y - grown, own.w + 2.0 * grown, own.h + 2.0 * grown).intersect(&window);
            if own.is_empty() {
                continue;
            }
            let over = (k + 1..goes.len()).filter(|&j| goes[j] == Goes::Along).flat_map(of).filter_map(|i| shown(&list.items[i]));
            for r in over {
                let swept = Rect::new(r.x - reach, r.y - down_by - reach, r.w + 2.0 * reach, r.h + up_by + down_by + 2.0 * reach);
                if !swept.intersect(&own).is_empty() {
                    return Err("something that goes is painted over what stays");
                }
            }
            boxes.entry(goes[k]).and_modify(|b| *b = around(*b, own)).or_insert(own);
        }
        // Each piece's place under the picture.
        let mut still = Vec::new();
        let mut tall = rows;
        let mut shift: HashMap<Goes, f32> = HashMap::from([(Goes::Along, up_by)]);
        let mut room: HashMap<Goes, Rect> = HashMap::from([(Goes::Along, Rect::new(0.0, 0.0, wide, rows as f32 / px))]);
        for piece in [Goes::Stays, Goes::Bar] {
            let Some(b) = boxes.get(&piece) else {
                // (Nothing of it is seen: out of every row.)
                shift.insert(piece, 0.0);
                room.insert(piece, Rect::default());
                continue;
            };
            let (x, y) = ((b.x * px).floor().max(0.0) as i32, (b.y * px).floor().max(0.0) as i32);
            let (w, h) = (((b.right() * px).ceil() as i32).min(width) - x, ((b.bottom() * px).ceil() as i32).min(view) - y);
            if w <= 0 || h <= 0 {
                return Err("a piece without a size");
            }
            still.push(Piece { x, y, w, h, u: x, v: tall });
            shift.insert(piece, (tall - y) as f32 / px);
            room.insert(piece, Rect::new(x as f32 / px, tall as f32 / px, w as f32 / px, h as f32 / px));
            tall += h;
        }
        if tall > crate::view_link::MOST_PIXELS {
            return Err("too tall for a surface");
        }
        let mut moved = self.clone();
        moved.shift(&goes.iter().map(|g| shift[g]).collect::<Vec<f32>>());
        // The clips, each as what it cuts goes: one that stays about what moves cuts it at its sides alone, where it is as
        // high as the window, and so does one that moves about what stays, where it is never less high than it.
        let clip_goes: Vec<Goes> = {
            let mut out = Vec::with_capacity(raw.len());
            for (k, g) in goes.iter().enumerate() {
                out.resize(ends[k].clips.max(out.len()), *g);
            }
            out
        };
        let put = moved.list.raw_clips.take().unwrap_or_default();
        let cut = |clip: i32, with: Goes| -> Option<(Rect, ClipRound)> {
            let (mut rect, mut round) = (room[&with], None);
            let mut c = usize::try_from(clip).ok();
            while let Some(i) = c {
                let (own, around) = (raw[i].0, raw[i].1);
                if clip_goes[i] == with {
                    rect = rect.intersect(&put[i].0);
                    if self.own_round[i] {
                        round.get_or_insert(moved.list.clip_rounds[i]);
                    }
                } else {
                    let holds = match (with, clip_goes[i]) {
                        (Goes::Along, _) => own.y <= 0.5 && own.bottom() >= height - 0.5,
                        (_, Goes::Along) => boxes.get(&with).is_none_or(|b| own.y + up_by <= b.y + 0.5 && own.bottom() - down_by >= b.bottom() - 0.5),
                        _ => own.y <= 0.5 && own.bottom() >= height - 0.5,
                    };
                    if !holds || self.own_round[i] {
                        return None;
                    }
                    rect = rect.intersect(&Rect::new(own.x, rect.y, own.w, rect.h));
                }
                c = usize::try_from(around).ok();
            }
            Some((rect, round.unwrap_or_default()))
        };
        let (mut clips, mut rounds, mut known) = (Vec::new(), Vec::new(), HashMap::new());
        let mut of_item = Vec::with_capacity(list.items.len());
        for k in 0..goes.len() {
            let with = goes_of(k);
            for i in of(k) {
                let clip = if grounds.contains(&k) { -1 } else { list.items[i].clip };
                let place = match known.get(&(clip, with)) {
                    Some(&place) => place,
                    None => {
                        let (rect, round) = cut(clip, with).ok_or("a clip goes otherwise than what it cuts")?;
                        clips.push(rect);
                        rounds.push(round);
                        known.insert((clip, with), clips.len() as i32 - 1);
                        clips.len() as i32 - 1
                    }
                };
                of_item.push(place);
            }
        }
        let mut list = moved.list;
        for (item, clip) in list.items.iter_mut().zip(of_item) {
            item.clip = clip;
        }
        for i in grounds.iter().flat_map(|&k| of(k)) {
            list.items[i].rect = Rect::new(0.0, 0.0, wide, rows as f32 / px);
        }
        (list.clips, list.clip_rounds) = (clips, rounds);
        let along: Vec<bool> = (0..goes.len()).flat_map(|k| of(k).map(move |_| k)).map(|k| goes_of(k) == Goes::Along).collect();
        self.draw_under_backdrops(&mut list, &along, shift[&Goes::Stays], behind);
        Ok(Tall { list, moves: Moves { rows, at: up, up, down: below, scroll: (at * px).round() as i32, still, ..Moves::default() }, height: tall })
    }

    /// A backdrop of a piece that stays shows what the page has behind it, blurred: the page as it is there now is drawn again
    /// under the piece, `by` further down in `list` (while its window moves the page, what the bar shows of it is as late as
    /// the page is). `along`: the items that go with the page.
    fn draw_under_backdrops(&self, list: &mut DrawList, along: &[bool], by: f32, behind: u32) {
        let page = &self.list;
        let cut = |i: &Item, r: Rect| usize::try_from(i.clip).map_or(r, |c| r.intersect(&page.clips[c]));
        let read = page.items.iter().enumerate().filter(|(i, item)| !along[*i] && item.kind == ItemKind::Backdrop && item.matrix == 0);
        let read: Vec<Rect> = read.map(|(_, item)| cut(item, item.rect)).filter(|r| !r.is_empty()).collect();
        let Some(first) = along.iter().position(|goes| !goes).filter(|_| !read.is_empty()) else { return };
        let reach = page.filters.iter().map(|f| f.reach(1.0) as f32).fold(0.0, f32::max);
        let mut under: Vec<Item> = Vec::new();
        for b in read {
            let (mut clips, mut matrices) = (HashMap::new(), HashMap::new());
            let mut clip_of = |list: &mut DrawList, clip: i32| {
                *clips.entry(clip).or_insert_with(|| {
                    let (rect, mut round) = usize::try_from(clip).map_or((b, ClipRound::default()), |c| (page.clips[c].intersect(&b), page.clip_rounds[c]));
                    round.rect.y += by;
                    list.clips.push(Rect::new(rect.x, rect.y + by, rect.w, rect.h));
                    list.clip_rounds.push(round);
                    list.clips.len() as i32 - 1
                })
            };
            let whole = Rect::new(b.x, b.y + by, b.w, b.h);
            under.push(Item { kind: ItemKind::Rect, rgba: behind, rect: whole, uv: Rect::new(0.0, 0.0, 1.0, 1.0), radius: 0.0, bottom_radius: 0.0, thickness: 0.0, texture: 0, clip: clip_of(list, -1), matrix: 0 });
            let near = |item: &Item| {
                let r = match (item.matrix as usize).checked_sub(1).and_then(|m| page.matrices.get(m)) {
                    // (Its box through a matrix: around its middle, as far as its corners go.)
                    Some(m) => {
                        let (x, y) = (item.rect.x + item.rect.w / 2.0, item.rect.y + item.rect.h / 2.0);
                        let (w, h) = (m[0].abs() * item.rect.w + m[2].abs() * item.rect.h, m[1].abs() * item.rect.w + m[3].abs() * item.rect.h);
                        Rect::new(m[0] * x + m[2] * y + m[4] - w / 2.0, m[1] * x + m[3] * y + m[5] - h / 2.0, w, h)
                    }
                    None => item.rect,
                };
                !Rect::new(r.x - reach, r.y - reach, r.w + 2.0 * reach, r.h + 2.0 * reach).intersect(&b).is_empty()
            };
            // Whole layers, or a thing by itself; those that are seen there.
            let mut i = 0;
            while i < first {
                let (from, mut open) = (i, 0);
                loop {
                    open += match page.items[i].kind {
                        ItemKind::LayerBegin => 1,
                        ItemKind::LayerEnd => -1,
                        _ => 0,
                    };
                    i += 1;
                    if open <= 0 || i >= first {
                        break;
                    }
                }
                let quad = |item: &&Item| !matches!(item.kind, ItemKind::LayerBegin | ItemKind::LayerEnd | ItemKind::LayerMask);
                if !page.items[from..i].iter().filter(quad).any(near) {
                    continue;
                }
                for item in &page.items[from..i] {
                    let mut item = *item;
                    item.clip = clip_of(list, item.clip);
                    if item.kind == ItemKind::Shape
                        && let Some(shape) = (item.texture as usize).checked_sub(1).and_then(|s| page.shapes.get(s))
                    {
                        let mut shape = *shape;
                        if item.matrix == 0 {
                            shape.cut[1] += if shape.cut != [0.0; 4] { by } else { 0.0 };
                            shape.image_rect.y += if shape.image_rect.is_empty() { 0.0 } else { by };
                            shape.part.y += if shape.part.is_empty() { 0.0 } else { by };
                        }
                        list.shapes.push(shape);
                        item.texture = list.shapes.len() as u32;
                    }
                    if item.matrix == 0 {
                        item.rect.y += if (item.rect.w, item.rect.h) != (0.0, 0.0) { by } else { 0.0 };
                    } else {
                        item.matrix = *matrices.entry(item.matrix).or_insert_with(|| {
                            let own = item.matrix as usize - 1;
                            list.matrices.push(page.matrices[own]);
                            let n = list.matrices.len();
                            list.tilts.extend(page.tilts.iter().find(|t| t.0 as usize == own + 1).map(|t| (n as u32, t.1)));
                            crate::draw::move_matrices(&mut list.matrices, &mut list.tilts, n - 1..n, (0.0, by));
                            n as u32
                        });
                    }
                    under.push(item);
                }
            }
        }
        list.items.splice(first..first, under);
    }

    /// What sticky box `i` does as the page is scrolled from where it is, and how far it goes on doing it.
    fn sticky_goes(&self, i: usize, down: bool, (first, last): (&mut f32, &mut f32)) -> Goes {
        let on_screen = |y: f32| StickyBox::offsets(&self.sticky, y, self.window_height)[i] - y;
        let (at, here) = (self.at, on_screen(self.at));
        // (Within a tenth of a point: its places are rounded as it is drawn.)
        let as_said = |y: f32, stays: bool| (on_screen(y) - here - if stays { 0.0 } else { at - y }).abs() < 0.1;
        let does = |y: f32| [true, false].into_iter().find(|&stays| as_said(y, stays));
        let (over, under) = (does((at - 1.0).max(*first)).filter(|_| *first < at), does((at + 1.0).min(*last)).filter(|_| *last > at));
        let stays = if down { under.or(over) } else { over.or(under) }.unwrap_or(true);
        // The furthest scroll, towards `end`, up to which it does the same.
        let furthest = |end: f32| {
            if as_said(end, stays) {
                return end;
            }
            let (mut good, mut bad) = (at, end);
            while (good - bad).abs() > 0.25 {
                let middle = (good + bad) / 2.0;
                if as_said(middle, stays) { good = middle } else { bad = middle }
            }
            good
        };
        (*first, *last) = (furthest(*first), furthest(*last));
        if stays { Goes::Stays } else { Goes::Along }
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

    /// Why `hold_picture` holds nothing now, for a trace.
    pub fn why_not_held(&self) -> &'static str {
        let moves = [
            (self.nested || !self.scrolls(), "it does not scroll"),
            (self.pinch.magnified(), "it is magnified"),
            (self.scroll_x != 0.0, "it is scrolled sideways"),
            (self.stretch != 0.0 || self.bounce.is_some(), "it is past an end"),
            (self.page_goes_back()[1], "it goes up from its first line"),
            (self.selecting || self.date_picker.is_some(), "something of it is being chosen"),
            (self.fixed.get().is_none() || self.frames == 0, "it was not drawn since it was built"),
            (!self.doc.paint_is_current(), "it has changed since its last frame"),
        ];
        moves.iter().find(|(so, _)| *so).map_or("its drawing's order is another one", |(_, why)| why)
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
        list.turned_cuts = list.cut_shapes && host.turned_cuts();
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

    /// Whether the window's scroll went down last.
    pub fn goes_down(&self) -> bool {
        self.scrolled_down
    }

    /// Whether the gesture under way scrolls the window's page, momentum included (`precise_scroll`).
    pub fn latched_to_window(&self) -> bool {
        self.scroll_latch == Some(crate::input::ScrollLatch::Window)
    }

    /// The boxes of the window over which a wheel is not at once the page's own scroll (`lead`), in its page's units: `refusers`,
    /// whose listeners may refuse it, the boxes that scroll up and down, the frames; and whether each goes with the page.
    pub fn wheel_boxes(&mut self, refusers: &[usize]) -> Vec<([f64; 4], bool)> {
        let scrolls = |v: &View, n: usize| {
            v.user_scrolls(n)
                && matches!(v.page.nodes[n].style.overflow_y(), crate::style::OVERFLOW_AUTO | crate::style::OVERFLOW_SCROLL)
                && v.doc.scroll_state(n).is_some_and(|s| s.moves(false))
        };
        let mut nodes: Vec<usize> = refusers.iter().copied().filter(|&n| n < self.page.nodes.len()).collect();
        nodes.extend(self.scrollports.keys().copied().filter(|&n| n < self.page.nodes.len() && scrolls(self, n)));
        nodes.extend(self.iframes.keys().copied().filter(|&n| n < self.page.nodes.len()));
        nodes.sort_unstable();
        nodes.dedup();
        let mut out = Vec::new();
        for n in nodes {
            let Some(b) = self.box_shown(n) else { continue };
            // (A sticky one: where it is now, and where the page would take it.)
            match self.part_of(Some(n)) {
                Part::Page => out.push((b, true)),
                Part::Still | Part::Bar => out.push((b, false)),
                Part::Sticky(_) => out.extend([(b, true), (b, false)]),
            }
        }
        out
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

    /// How many of the events waiting it has taken in.
    pub fn taken(&self) -> usize {
        self.taken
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
