//! The lazy images of a page (`loading=lazy`), their pictures asked for as they come near the window: 1250 px above and
//! below it, half as far beside it (Chromium 152's distance on a fast link, by its own table: `frames::LAZY_PICTURE_DISTANCE`).
//! A box that scrolls, or that hides what is past its edges, is a window of its own to what it holds, grown by as much.
//!
//! What is near is looked for in an index of the images by place, made when the boxes move, and asked again only when
//! something scrolled: forty thousand images that wait cost a scroll no more than the few that come near by it. (Each looked
//! at, as Chromium's observers look at theirs, every scroll cost as much as the page has images.)

use super::View;
use crate::frames::{LAZY_PICTURE_BESIDE, LAZY_PICTURE_DISTANCE};
use lilyframe_compiler::html::ElementId;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// A box's edges: left, top, right, bottom.
type Edges = [f64; 4];

/// How many times longer than an index took to make the next one waits, while the boxes move at every frame (an animation).
const REST: u32 = 20;
/// The most entries at a leaf of an index.
const LEAF: usize = 8;

/// What is at a place of an index.
#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    Image(ElementId),
    /// A box that holds others (`Lane`), whose images are looked for when its own window is reached.
    Lane(usize),
}

/// A part of an index: what is under it is in `bounds`; the parts under it follow it, up to `end`.
#[derive(Debug)]
struct Part {
    bounds: Edges,
    /// What is still there under it.
    left: u32,
    end: u32,
    /// The places it holds itself (a leaf).
    first: u32,
    count: u32,
}

/// Places by where they are: a tree of boxes, each half of the one above it.
#[derive(Default, Debug)]
struct Index {
    parts: Vec<Part>,
    places: Vec<(Edges, What, bool)>,
}

fn joined(a: Edges, b: Edges) -> Edges {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

/// The part two boxes share; one whose right is before its left, or bottom before its top, for none.
fn shared(a: Edges, b: Edges) -> Edges {
    [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])]
}

/// Whether a place shows in a window: some of its area; of none, the place itself, on the window's edge too (Chromium:
/// an image 10 px wide that begins at the distance is not near, one of no size is).
fn shows(window: Edges, place: Edges) -> bool {
    let s = shared(window, place);
    if place[2] > place[0] && place[3] > place[1] { s[2] > s[0] && s[3] > s[1] } else { s[2] >= s[0] && s[3] >= s[1] }
}

impl Index {
    fn of(mut places: Vec<(Edges, What, bool)>) -> Index {
        let mut parts = Vec::with_capacity(places.len() / LEAF * 4 + 1);
        if !places.is_empty() {
            Index::part(&mut places, 0, &mut parts);
        }
        Index { parts, places }
    }

    /// (As deep as the places' count has bits: each part has half of the one above it.)
    fn part(places: &mut [(Edges, What, bool)], first: usize, parts: &mut Vec<Part>) {
        let bounds = places.iter().map(|p| p.0).reduce(joined).unwrap_or_default();
        let at = parts.len();
        let leaf = places.len() <= LEAF;
        let count = if leaf { places.len() as u32 } else { 0 };
        parts.push(Part { bounds, left: places.len() as u32, end: 0, first: first as u32, count });
        if !leaf {
            let wide = bounds[2] - bounds[0] > bounds[3] - bounds[1];
            let middle = |p: &(Edges, What, bool)| if wide { p.0[0] + p.0[2] } else { p.0[1] + p.0[3] };
            let half = places.len() / 2;
            places.select_nth_unstable_by(half, |a, b| middle(a).total_cmp(&middle(b)));
            let (before, after) = places.split_at_mut(half);
            Index::part(before, first, parts);
            Index::part(after, first + half, parts);
        }
        parts[at].end = parts.len() as u32;
    }

    /// What shows in `window`: the images taken out of the index, the boxes that hold others not. `steps`: how many parts
    /// and places were looked at.
    fn take(&mut self, window: Edges, steps: &mut u64, found: &mut Vec<What>) {
        if !self.parts.is_empty() {
            self.take_under(0, window, steps, found);
        }
    }

    fn take_under(&mut self, at: usize, window: Edges, steps: &mut u64, found: &mut Vec<What>) -> u32 {
        *steps += 1;
        let Part { bounds, left, end, first, count } = self.parts[at];
        let s = shared(window, bounds);
        if left == 0 || s[2] < s[0] || s[3] < s[1] {
            return 0;
        }
        let mut taken = 0;
        for place in &mut self.places[first as usize..(first + count) as usize] {
            *steps += 1;
            if !place.2 && shows(window, place.0) {
                found.push(place.1);
                if matches!(place.1, What::Image(_)) {
                    place.2 = true;
                    taken += 1;
                }
            }
        }
        if count == 0 {
            let second = self.parts[at + 1].end as usize;
            taken += self.take_under(at + 1, window, steps, found);
            if second < end as usize {
                taken += self.take_under(second, window, steps, found);
            }
        }
        self.parts[at].left -= taken;
        taken
    }
}

/// How the images of a lane move together.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Moves {
    /// With the page; with a box held by the window's scroll (`position: sticky`: `View::place_sticky`), its node.
    Page,
    Held(usize),
    /// With nothing: in a fixed box.
    Not,
    /// With what this box, in another lane, scrolls or clips.
    In(usize),
}

/// Images that move together, where they were when the index was made.
#[derive(Debug)]
struct Lane {
    moves: Moves,
    index: Index,
    /// A box's: its window onto them, grown; how far it had scrolled; what a pixel of its scroll moves on the screen.
    window: Edges,
    scrolled: (f64, f64),
    scale: (f64, f64),
}

/// The lazy images that wait, by place (`View::ask_near_pictures`).
#[derive(Default)]
pub(crate) struct LazyPictures {
    lanes: Vec<Lane>,
    /// The boxes' revision and the images' the lanes were made for; how the page was scrolled when they were last looked at.
    made_for: Option<(u64, u64)>,
    looked: Option<(Edges, Vec<(f64, f64)>)>,
    /// Not made again before then (`REST`); whether the boxes have moved since they were made.
    rests_until: Option<Instant>,
    behind: bool,
    /// The images found near, to ask for (`View::ask_near_pictures`).
    found: Vec<ElementId>,
    /// The images asked for that the page's scripts have not been told of (`Scripts::frame`).
    pub near: Vec<ElementId>,
    /// The pictures refused for want of room that they have not been told of: the node of an image, None for a background; its address.
    pub refused: Vec<(Option<usize>, String)>,
    /// How much was looked at, over the page's life.
    pub steps: u64,
}

impl LazyPictures {
    /// What is kept of them when the page is compiled again (`View::replace_page`), or has none that waits: nothing that is
    /// placed, nor what was found and not asked for yet, which still waits and is found again; what the scripts are to be
    /// told, by its element, which is the same.
    pub fn of_the_page_again(self) -> LazyPictures {
        LazyPictures { near: self.near, steps: self.steps, ..Default::default() }
    }

    /// Whether the next frames may ask for some, with nothing moving by then: a capture waits for them.
    pub fn unsettled(&self) -> bool {
        self.behind || !self.found.is_empty()
    }
}

impl View {
    /// Finds the lazy images that are near the window now that the page is laid out, and asks for their pictures; the next
    /// frame shows those had already (`ask_near_pictures`).
    pub(crate) fn find_near_pictures(&mut self) {
        let Some(waiting) = self.page.live().and_then(|l| l.waiting_images_revision()) else {
            if !self.lazy.lanes.is_empty() {
                self.lazy = std::mem::take(&mut self.lazy).of_the_page_again();
            }
            return;
        };
        let near = if self.sandboxed.scriptless {
            // (Nothing in it can put a picture off, HTML: it would tell its server how far its reader has gone.)
            self.page.live().map(|l| l.waiting_images().into_iter().map(|(e, _)| e).collect()).unwrap_or_default()
        } else {
            if !self.place_lazy_pictures(waiting) {
                return;
            }
            self.near_lazy_pictures()
        };
        if !near.is_empty() {
            // (Asked for by this frame, not by the next: at 24,000 px a second 1250 px are had in 52 ms.)
            let asker = self.asker.clone();
            let (asked, had) = crate::electron::asked_by(&asker, || self.page.live_mut().map(|l| l.ask_near_images(&near)).unwrap_or_default());
            self.lazy.near.extend(asked);
            self.lazy.found.extend(had);
            self.wake_now();
        }
    }

    /// Shows the lazy images found near the window whose pictures were had already (`find_near_pictures`), before the
    /// frame's layout.
    pub(crate) fn ask_near_pictures(&mut self) {
        if self.lazy.found.is_empty() {
            return;
        }
        // (One gone since, or that waits no more, is not.)
        let mut near = std::mem::take(&mut self.lazy.found);
        near.retain(|&e| self.page.live().is_some_and(|l| l.image_waits(e)));
        if near.is_empty() {
            return;
        }
        let asker = self.asker.clone();
        let shown = crate::electron::asked_by(&asker, || self.page.live_mut().map_or(Ok(None), |l| l.images_near(&near)));
        self.lazy.near.extend(near);
        // (The page's scripts are told at their next turn.)
        self.wake_now();
        self.show_pictures(shown);
    }

    /// A page laid out without being drawn (`lay_out_in_motion`), laid out again with the pictures of its lazy images that
    /// are near its window, as its frames would show them.
    pub(crate) fn lay_out_near_pictures(&mut self, w: f64, h: f64) -> Result<(), crate::document::CoreError> {
        // (A picture gives its image a size, which may move others near or away: a few times at most.)
        for _ in 0..4 {
            if self.page.live().is_none_or(|l| l.waiting_images_revision().is_none()) {
                break;
            }
            self.bounds = crate::draw::Rect::new(0.0, 0.0, w as f32, h as f32);
            self.lazy.rests_until = None;
            self.find_near_pictures();
            if self.lazy.found.is_empty() {
                break;
            }
            self.ask_near_pictures();
            self.lay_out_as_shown(w, h)?;
        }
        Ok(())
    }

    /// The images that wait put in their lanes, when the boxes moved since, or left where they were for a while (`REST`);
    /// false when they are in none yet.
    fn place_lazy_pictures(&mut self, waiting: u64) -> bool {
        let made_for = (self.doc.geometry_revision(), waiting);
        if self.lazy.made_for == Some(made_for) {
            return true;
        }
        let started = Instant::now();
        if let Some(until) = self.lazy.rests_until.filter(|&until| started < until) {
            self.wake = Some(self.wake.map_or(until, |w| w.min(until)));
            // (Looked for meanwhile where they were: a scroll goes on bringing some near. Each picture brought in lays the
            // page out, and in one scrolled fast every second frame found none.)
            self.lazy.behind = true;
            return !self.lazy.lanes.is_empty();
        }
        let images = self.page.live().map(|l| l.waiting_images()).unwrap_or_default();
        let mut lanes = Lanes { offsets: self.doc.scroll_offsets().map(|(n, x, y)| (n, (x, y))).collect(), ..Default::default() };
        let of: Vec<Option<usize>> = images.iter().map(|&(_, n)| self.lane_of(n, &mut lanes)).collect();
        let mut at = 0;
        self.doc.read_places(images.iter().map(|&(_, n)| Some(n)), |b| {
            if let (Some(b), Some(lane)) = (b, of[at]) {
                lanes.places[lane].push((drawn(b), What::Image(images[at].0), false));
            }
            at += 1;
        });
        self.lazy.steps += images.len() as u64 + lanes.looked;
        self.lazy.lanes = lanes.all.into_iter().zip(lanes.places).map(|(lane, places)| Lane { index: Index::of(places), ..lane }).collect();
        (self.lazy.made_for, self.lazy.looked, self.lazy.behind) = (Some(made_for), None, false);
        let took = started.elapsed();
        self.lazy.rests_until = (took > Duration::from_micros(200)).then(|| started + took * REST);
        true
    }

    /// The lane of what is at `n`: that of the nearest box around it that clips, is fixed or is held by the window's scroll;
    /// none under a box that shows nothing of what is past its edges (`overflow: clip`) and has none of it.
    fn lane_of(&self, n: usize, lanes: &mut Lanes) -> Option<usize> {
        let root = self.page.root();
        let mut path = Vec::new();
        let mut at = Some(n);
        // (Up to a box met before, from another image.)
        let mut lane = loop {
            let Some(p) = at.filter(|&p| p != root) else { break lanes.of(Moves::Page) };
            if let Some(&known) = lanes.around.get(&p) {
                break known;
            }
            path.push(p);
            at = self.page.nodes[p].parent;
        };
        lanes.looked += path.len() as u64;
        // (Then down: `around` a node is the lane it is in, `inside` it its own when it clips.)
        for &p in path.iter().rev() {
            if let Some(parent) = self.page.nodes[p].parent.filter(|&q| q != root)
                && let Some(&inside) = lanes.inside.get(&parent)
            {
                lane = inside;
            }
            let style = &self.page.nodes[p].style;
            if style.position() == crate::style::POSITION_FIXED && self.is_fixed(p) {
                lane = lanes.of(Moves::Not);
            } else if self.sticky_offsets.contains_key(&p) {
                lane = lanes.of(Moves::Held(p));
            } else if style.position() == crate::style::POSITION_ABSOLUTE {
                lane = self.lane_of_containing_block(p, lanes);
            }
            lanes.around.insert(p, lane);
            if style.clips() && p != n {
                let inside = self.lane_in(p, lane, lanes);
                lanes.inside.insert(p, inside);
            }
        }
        Some(lane)
    }

    /// The lane of an absolute box: that of the nearest box around it that is placed or transformed. The boxes in between
    /// clip nothing of it (an image put past a small box that hides what overflows is seen, and asked for).
    fn lane_of_containing_block(&self, n: usize, lanes: &mut Lanes) -> usize {
        let root = self.page.root();
        let mut at = self.page.nodes[n].parent;
        while let Some(p) = at.filter(|&p| p != root) {
            lanes.looked += 1;
            let style = &self.page.nodes[p].style;
            if style.position() != crate::style::POSITION_STATIC || style.transformed() {
                return lanes.inside.get(&p).or_else(|| lanes.around.get(&p)).copied().unwrap_or_else(|| lanes.of(Moves::Page));
            }
            at = self.page.nodes[p].parent;
        }
        lanes.of(Moves::Page)
    }

    /// The lane of what the box `n` holds, itself in the lane `around`.
    fn lane_in(&self, n: usize, around: usize, lanes: &mut Lanes) -> usize {
        let Some((b, _)) = self.doc.read_box(n) else { return around };
        let scale = |drawn: f64, laid: f64| if laid > 0.0 { drawn / laid } else { 1.0 };
        let (sx, sy) = (scale(b.drawn_width, b.width), scale(b.drawn_height, b.height));
        let (left, top) = (b.drawn_x + b.border[0] * sx, b.drawn_y + b.border[1] * sy);
        let style = &self.page.nodes[n].style;
        let grown = |overflow: u32, by: f32| if overflow == crate::style::OVERFLOW_CLIP || !self.told_of_the_distance() { 0.0 } else { by as f64 };
        let (x, y) = (grown(style.overflow(), LAZY_PICTURE_BESIDE), grown(style.overflow_y(), LAZY_PICTURE_DISTANCE));
        let window = [left - x, top - y, left + b.client_width * sx + x, top + b.client_height * sy + y];
        let lane = lanes.all.len();
        lanes.all.push(Lane { moves: Moves::In(n), index: Index::default(), window, scrolled: lanes.offsets.get(&n).copied().unwrap_or_default(), scale: (sx, sy) });
        lanes.places.push(Vec::new());
        lanes.places[around].push((window, What::Lane(lane), false));
        lane
    }

    /// The images that show in the windows, taken out of the lanes; nothing looked at when nothing scrolled.
    fn near_lazy_pictures(&mut self) -> Vec<ElementId> {
        let reach = self.reach(LAZY_PICTURE_BESIDE, LAZY_PICTURE_DISTANCE);
        let (x, y) = (self.bounds.x as f64, self.bounds.y as f64);
        let mut reach = [reach.x as f64 - x, reach.y as f64 - y, reach.right() as f64 - x, reach.bottom() as f64 - y];
        if self.top_view.is_some() {
            // (An iframe's own window clips what it holds, as a box that scrolls does.)
            let by = if self.told_of_the_distance() { (LAZY_PICTURE_BESIDE as f64, LAZY_PICTURE_DISTANCE as f64) } else { (0.0, 0.0) };
            reach = shared(reach, [-by.0, -by.1, self.bounds.w as f64 + by.0, self.bounds.h as f64 + by.1]);
        }
        let sideways = if self.holds_scroll() { self.scroll_x as f64 } else { 0.0 };
        // Where each lane is now: how much it moved from its place in the page.
        let offsets: HashMap<usize, (f64, f64)> = self.doc.scroll_offsets().map(|(n, x, y)| (n, (x, y))).collect();
        let moved: Vec<(f64, f64)> = self
            .lazy
            .lanes
            .iter()
            .map(|lane| match lane.moves {
                Moves::Page => (-sideways, if self.holds_scroll() { -(self.scroll_y + self.stretch) as f64 } else { 0.0 }),
                Moves::Held(n) => (-sideways, self.shift(Some(n)) as f64),
                Moves::Not => (0.0, 0.0),
                Moves::In(n) => {
                    let (x, y) = offsets.get(&n).copied().unwrap_or_default();
                    ((lane.scrolled.0 - x) * lane.scale.0, (lane.scrolled.1 - y) * lane.scale.1)
                }
            })
            .collect();
        if self.lazy.looked.as_ref().is_some_and(|(r, m)| *r == reach && *m == moved) {
            return Vec::new();
        }
        let (mut near, mut steps) = (Vec::new(), moved.len() as u64);
        let mut found = Vec::new();
        let mut windows: Vec<(usize, Edges)> =
            (0..moved.len()).filter(|&l| !matches!(self.lazy.lanes[l].moves, Moves::In(_))).map(|l| (l, reach)).collect();
        while let Some((l, window)) = windows.pop() {
            let (dx, dy) = moved[l];
            let here = [window[0] - dx, window[1] - dy, window[2] - dx, window[3] - dy];
            self.lazy.lanes[l].index.take(here, &mut steps, &mut found);
            for what in found.drain(..) {
                match what {
                    What::Image(e) => near.push(e),
                    What::Lane(inner) => windows.push((inner, shared(here, self.lazy.lanes[inner].window))),
                }
            }
        }
        self.lazy.steps += steps;
        self.lazy.looked = Some((reach, moved));
        near
    }
}

/// A box as it is drawn, in the page.
fn drawn(b: &crate::core::LayoutBox) -> Edges {
    [b.drawn_x, b.drawn_y, b.drawn_x + b.drawn_width, b.drawn_y + b.drawn_height]
}

/// The lanes while they are made (`View::lane_of`).
#[derive(Default)]
struct Lanes {
    all: Vec<Lane>,
    places: Vec<Vec<(Edges, What, bool)>>,
    known: HashMap<Moves, usize>,
    /// How far the boxes that scroll are from their start.
    offsets: HashMap<usize, (f64, f64)>,
    /// By node: the lane it is in; that of what it holds, when it clips.
    around: HashMap<usize, usize>,
    inside: HashMap<usize, usize>,
    looked: u64,
}

impl Lanes {
    fn of(&mut self, moves: Moves) -> usize {
        *self.known.entry(moves).or_insert_with(|| {
            self.all.push(Lane { moves, index: Index::default(), window: [0.0; 4], scrolled: (0.0, 0.0), scale: (1.0, 1.0) });
            self.places.push(Vec::new());
            self.all.len() - 1
        })
    }
}

/// Held to Chromium 152 (headless, 1000 by 700), its own settings set to its distances on a fast link
/// (`--blink-settings=lazyLoadingImageMarginPxUnknown=1250`): the images it asked a server for, page by page.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::Rect;
    use crate::test_host::FakeHost;
    use std::collections::BTreeSet;

    const BOX: &str = "width: 10px; height: 10px";

    /// A lazy image that shows a picture of the site, named by its id.
    fn image(id: impl std::fmt::Display, style: &str) -> String {
        format!("<img id='{id}' loading=lazy src='pic.svg?{id}' style='{BOX}; {style}'>")
    }

    /// One placed in the page, or in the placed box it is in.
    fn at(id: impl std::fmt::Display, x: i32, y: i32) -> String {
        image(id, &format!("position: absolute; left: {x}px; top: {y}px"))
    }

    fn opened(name: &str, body: &str) -> crate::Opened {
        let dir = std::env::temp_dir().join(format!("lf-lazy-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let page = format!("<!doctype html><html><head><style>body {{ margin: 0; font: 10px/20px monospace }}</style></head><body>{body}</body></html>");
        std::fs::write(dir.join("index.html"), page).unwrap();
        std::fs::write(dir.join("pic.svg"), "<svg xmlns='http://www.w3.org/2000/svg' width='40' height='30'><rect width='40' height='30' fill='red'/></svg>").unwrap();
        std::fs::write(dir.join("child.html"), "<!doctype html><p>child").unwrap();
        // (Its folder stays while it is open: a picture is looked for once it is near.)
        crate::open_site(&dir.to_string_lossy(), "index.html", 1000.0, 700.0, None).unwrap()
    }

    fn frames(view: &mut View, n: usize) {
        for _ in 0..n {
            view.frame(&mut FakeHost, &mut crate::draw::DrawList::new(), Rect::new(0.0, 0.0, 1000.0, 700.0), 1.0).unwrap();
            view.lazy.rests_until = None;
        }
    }

    /// The images that have their picture, by id.
    fn shown(view: &View) -> BTreeSet<String> {
        view.page.nodes.iter().filter(|n| n.image.is_some()).filter_map(|n| n.name.as_ref().map(|n| n.to_string())).collect()
    }

    fn set(ids: &str) -> BTreeSet<String> {
        ids.split_whitespace().map(str::to_owned).collect()
    }

    /// What a page's images show after its first frames.
    fn shown_first(name: &str, body: &str) -> BTreeSet<String> {
        let mut o = opened(name, body);
        frames(&mut o.view, 3);
        shown(&o.view)
    }

    /// 1250 px above and below the window, 625 beside it.
    #[test]
    fn a_lazy_image_is_asked_for_at_a_distance() {
        let below: String = [0, 1249, 1250, 1251].map(|d| at(format!("below{d}"), 0, 700 + d)).concat();
        let right: String = [0, 624, 625, 626].map(|d| at(format!("right{d}"), 1000 + d, 0)).concat();
        // (One of no size is near where one of some size is not yet: at the edge itself.)
        let none = |d: i32| format!("<img id=none{d} loading=lazy src='pic.svg?none{d}' style='position: absolute; top: {}px'>", 700 + d);
        assert_eq!(shown_first("distance", &(below + &right + &none(1250) + &none(1251))), set("below0 below1249 right0 right624 none1250"));

        let mut o = opened("scrolled", &format!("<div style='height: 20000px; width: 20000px'></div>{}", [
            at("above1249", 8000, 10000 - 1259), at("above1250", 8000, 10000 - 1260), at("left624", 8000 - 634, 10000), at("left625", 8000 - 635, 10000), at("far", 8000, 100),
        ].concat()));
        frames(&mut o.view, 3);
        assert_eq!(shown(&o.view), set(""));
        o.view.set_scroll_y(10000.0);
        o.view.set_scroll_x(8000.0);
        frames(&mut o.view, 3);
        assert_eq!(shown(&o.view), set("above1249 left624"));
        // (Out of what can be scrolled to, near all the same.)
        assert_eq!(shown_first("out", &(at("a100", 0, -110) + &at("a1300", 0, -1310) + &at("l100", -110, 0) + &at("l1300", -1310, 0))), set("a100 l100"));
    }

    /// The places of the images are read again a while after a layout that took long; meanwhile a scroll finds those it
    /// comes to where they were. (A page scrolled fast is laid out at each picture that comes: it found none at every
    /// second frame, and asked for them that much later.)
    #[test]
    fn a_page_just_laid_out_still_finds_what_it_scrolls_to() {
        let mut o = opened("resting", &format!("<div style='height: 20000px'></div>{}{}", at("far", 0, 10000), at("further", 0, 15000)));
        frames(&mut o.view, 3);
        assert_eq!(shown(&o.view), set(""));
        o.view.lazy.made_for = Some((u64::MAX, u64::MAX));
        o.view.lazy.rests_until = Some(Instant::now() + Duration::from_secs(3600));
        o.view.set_scroll_y(9500.0);
        for _ in 0..3 {
            o.view.frame(&mut FakeHost, &mut crate::draw::DrawList::new(), Rect::new(0.0, 0.0, 1000.0, 700.0), 1.0).unwrap();
        }
        assert_eq!(shown(&o.view), set("far"));
        assert_eq!(o.view.lazy.made_for, Some((u64::MAX, u64::MAX)), "not read again yet");
    }

    /// Fixed images do not follow the page; one in a box the window's scroll holds is where it is held.
    #[test]
    fn a_fixed_or_a_held_image_is_near_where_it_is_seen() {
        let mut o = opened("held", &format!(
            "<div style='position: fixed; top: 800px'>{}</div><div style='position: fixed; top: 2000px'>{}</div><div style='height: 9000px'></div>\
             <div style='height: 9000px'><div style='position: sticky; top: 0; height: 20px'>{}</div></div>",
            image("fixed100", ""), image("fixed1300", ""), image("sticky", "")));
        frames(&mut o.view, 3);
        assert_eq!(shown(&o.view), set("fixed100"));
        // (Straight past where it is without its hold: 5000 px above the window, and yet at its top.)
        o.view.set_scroll_y(14000.0);
        frames(&mut o.view, 3);
        assert_eq!(shown(&o.view), set("fixed100 sticky"));
    }

    /// A box that scrolls or hides what overflows is a window as large again; one that clips, only what it shows.
    #[test]
    fn a_box_that_scrolls_shows_what_is_near_it() {
        let in_box = |k: &str, overflow: &str| {
            let images: String = [0, 1000, 1249, 1251, 2000].map(|d| at(format!("{k}{d}"), 0, 100 + d)).concat();
            let beside: String = [0, 100, 624, 626].map(|d| at(format!("{k}x{d}"), 200 + d, 0)).concat();
            format!("<div id={k} style='position: relative; width: 200px; height: 100px; overflow: {overflow}'>{images}{beside}<div style='height: 5000px; width: 5000px'></div></div>")
        };
        assert_eq!(
            shown_first("boxes", &(in_box("auto", "auto") + &in_box("hidden", "hidden") + &in_box("clip", "clip"))),
            set("auto0 auto1000 auto1249 autox0 autox100 autox624 hidden0 hidden1000 hidden1249 hiddenx0 hiddenx100 hiddenx624")
        );
        // Far below the window: by its place there too.
        let far = |k: &str, top: i32| {
            let images: String = [0, 50, 100, 300, 1000].map(|d| at(format!("{k}-{d}"), 0, d)).concat();
            format!("<div style='position: absolute; top: {}px; width: 200px; height: 100px; overflow: auto'>{images}<div style='height: 5000px'></div></div>", 700 + top)
        };
        assert_eq!(shown_first("far", &(far("b1000", 1000) + &far("b1200", 1200) + &far("b1300", 1300))), set("b1000-0 b1000-50 b1000-100 b1200-0"));
        // Scrolled, the box is looked into again; the page around it stays.
        let mut o = opened("inner", &format!(
            "<div id=s style='position: relative; width: 200px; height: 100px; overflow: auto'>{}<div style='height: 9000px'></div></div>",
            [2000, 4000, 6000].map(|d| at(format!("in{d}"), 0, d)).concat()));
        frames(&mut o.view, 3);
        assert_eq!(shown(&o.view), set(""));
        let s = o.view.page.nodes.iter().position(|n| n.name.as_deref() == Some("s")).unwrap();
        o.view.doc.scroll(s, 0.0, 4000.0);
        frames(&mut o.view, 3);
        assert_eq!(shown(&o.view), set("in4000"));
    }

    /// The boxes around an image that clip it: those between an absolute one and the box it is placed in do not.
    #[test]
    fn an_image_is_clipped_by_what_holds_it() {
        const SMALL: &str = "width: 100px; height: 100px";
        let body = [
            format!("<div style='{SMALL}; overflow: hidden'>{}{}</div>", at("absolutepast", 3000, 300), at("absolutepastnear", 700, 300)),
            format!("<div style='{SMALL}; overflow: clip'><div style='height: 200px'></div>{}</div>", image("clipped", "")),
            format!("<div style='{SMALL}; overflow: clip'><div style='height: 200px'></div><span style='position: absolute'>{}</span></div>", image("absoluteunclipped", "")),
            format!("<div style='{SMALL}; overflow: auto'><div style='position: sticky; top: 0'>{}</div><div style='height: 3000px'></div></div>", image("sticky", "")),
            format!("<div style='{SMALL}; overflow: auto'><div style='height: 5000px'></div><div style='position: fixed; top: 0'>{}</div></div>", image("fixedin", "")),
        ];
        assert_eq!(shown_first("clips", &body.concat()), set("absolutepastnear absoluteunclipped fixedin sticky"));
    }

    /// An image that has no box is not near; one that is only not seen is.
    #[test]
    fn an_image_without_a_box_is_not_asked_for() {
        let body = [
            image("plain", ""),
            format!("<div style='display: none'>{}</div>", image("undernone", "")),
            image("none", "display: none"),
            image("invisible", "visibility: hidden"),
            image("clear", "opacity: 0"),
            format!("<details><summary>s</summary>{}</details><details open><summary>s</summary>{}</details>", image("details", ""), image("opendetails", "")),
            format!("<div style='content-visibility: hidden'>{}</div>", image("cvhidden", "")),
            format!("<div hidden>{}</div><dialog>{}</dialog><div popover>{}</div>", image("hiddenattr", ""), image("dialog", ""), image("popover", "")),
            image("contents", "display: contents"),
            format!("<div style='width: 0; height: 0; overflow: hidden'>{}</div>", image("inzero", "")),
            image("scaled0", "transform: scale(0)"),
            image("moved2000", "transform: translateY(2000px)"),
        ];
        assert_eq!(shown_first("hidden", &body.concat()), set("clear inzero invisible opendetails plain scaled0"));
    }

    /// Before its picture is asked for, an image is as its attributes and its style size it, or nothing: no broken mark, no
    /// text. One of an empty address is broken at once, however far.
    #[test]
    fn a_waiting_image_takes_the_size_it_is_given() {
        let shapes = [
            ("bare", "", [0.0, 0.0]), ("alt", "alt='some text'", [0.0, 0.0]), ("attrs", "width=100 height=50", [100.0, 50.0]), ("width", "width=100", [100.0, 0.0]),
            ("height", "height=50", [0.0, 50.0]), ("ratio", "style='aspect-ratio: 2/1; width: 80px'", [80.0, 40.0]),
            ("auto", "width=100 height=50 style='width: 300px; height: auto'", [300.0, 150.0]), ("block", "alt=text style='display: block'", [0.0, 0.0]),
            ("max", "width=2000 height=1000 style='max-width: 100%; height: auto'", [500.0, 250.0]), ("padded", "alt=x style='padding: 5px; border: 1px solid'", [12.0, 12.0]),
        ];
        let body: String = shapes.iter().map(|(id, a, _)| format!("<div style='position: absolute; top: 6000px; width: 500px'><img id={id} loading=lazy src='pic.svg?{id}' {a}></div>")).collect();
        let mut o = opened("sizes", &(body + "<div style='position: absolute; top: 6000px'><img id=empty loading=lazy src='' alt='some text' width=120 height=80></div>"));
        frames(&mut o.view, 3);
        let size = |view: &View, id: &str| {
            let n = view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap();
            view.doc.read_box(n).map(|(b, _)| [b.width, b.height]).unwrap()
        };
        for (id, _, want) in shapes {
            assert_eq!(size(&o.view, id), want, "{id}");
        }
        assert!(size(&o.view, "empty") != [120.0, 80.0], "its text, not a picture's place");
        // Near, each has its picture, and its size where none was given.
        o.view.set_scroll_y(5500.0);
        frames(&mut o.view, 4);
        assert_eq!(size(&o.view, "bare"), [40.0, 30.0]);
        assert_eq!(shown(&o.view).len(), shapes.len());
    }

    /// In a page of another origin than the window's, only what is in view: the page would know its place around it. And in
    /// one that runs no script, all of them at once.
    #[test]
    fn a_page_told_nothing_of_the_window_waits_for_the_view() {
        let body: String = [0, 100, 710, 1000, 1900, 2000].map(|y| at(format!("y{y}"), 0, y)).concat();
        for (told, scriptless, want) in [(true, false, "y0 y100 y710 y1000 y1900"), (false, false, "y0 y100"), (true, true, "y0 y100 y710 y1000 y1900 y2000")] {
            let mut o = opened("frame", &body);
            o.view.top_view = Some((Rect::new(0.0, 0.0, 1000.0, 700.0), told));
            o.view.sandboxed.scriptless = scriptless;
            frames(&mut o.view, 3);
            assert_eq!(shown(&o.view), set(want), "told {told}, scriptless {scriptless}");
        }
        // An iframe's page below the window (its box 100 px tall at 1000 px): by its own window, and by the real one.
        let mut o = opened("framefar", &body);
        o.view.top_view = Some((Rect::new(0.0, -1700.0, 1000.0, 700.0), true));
        frames(&mut o.view, 3);
        assert_eq!(shown(&o.view), set("y0 y100"));
    }

    /// A lazy iframe loads from twice as far, on every side; a video opens from as far as an image is asked for.
    #[test]
    fn a_lazy_iframe_loads_from_twice_as_far() {
        let frame = |id: &str, x: i32, y: i32| format!("<iframe id={id} loading=lazy src=child.html style='position: absolute; left: {x}px; top: {y}px; width: 10px; height: 10px; border: 0'></iframe>");
        let all = [("below", 0, 700 + 2490), ("belowfar", 0, 700 + 2510), ("right", 1000 + 2490, 0), ("rightfar", 1000 + 2510, 0), ("above", 0, -2490), ("abovefar", 0, -2530)];
        let mut o = opened("iframes", &all.map(|(id, x, y)| frame(id, x, y)).concat());
        let folder = std::env::temp_dir().join(format!("lf-lazy-iframes-{}", std::process::id())).to_string_lossy().into_owned();
        o.view.frame_site = Some(crate::frames::FrameSite { root: folder.clone(), directory: folder });
        frames(&mut o.view, 3);
        let loaded: BTreeSet<String> = all.iter().map(|a| a.0).filter(|id| {
            let n = o.view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap();
            o.view.iframe_view(n).is_some()
        }).map(str::to_owned).collect();
        assert_eq!(loaded, set("above below right"));
        assert_eq!((crate::video::OPEN_DISTANCE, LAZY_PICTURE_DISTANCE, LAZY_PICTURE_BESIDE), (1250.0, 1250.0, 625.0));
    }

    /// A page laid out without a frame (what the WPT runner reads) has them too, and a capture waits for them.
    #[test]
    fn a_page_laid_out_without_being_drawn_has_its_near_images() {
        let mut o = opened("undrawn", &format!("{}<img id=sized loading=lazy src=pic.svg style='position: absolute; top: 100px'>{}", at("near", 0, 1900), at("far", 0, 2000)));
        o.view.lay_out_in_motion(1000.0, 700.0).unwrap();
        assert_eq!(shown(&o.view), set("near sized"));
        let n = o.view.page.nodes.iter().position(|n| n.name.as_deref() == Some("sized")).unwrap();
        assert_eq!(o.view.doc.read_box(n).map(|(b, _)| [b.width, b.height]), Some([40.0, 30.0]));

        // (A fixed one: a page that scrolls is unsettled until its scroll bar has gone.)
        let mut o = opened("settling", &image("near", "position: fixed; top: 1900px"));
        let drawn: Vec<bool> = (0..3).map(|_| {
            frames(&mut o.view, 1);
            o.view.settling()
        }).collect();
        assert_eq!(drawn, [true, false, false]);
        assert_eq!(shown(&o.view), set("near"));
    }

    /// The page compiled again (its window sized past what it can be restyled in place): the images are placed anew, those
    /// that wait still do, and what its scripts were still to be told of is.
    #[test]
    fn a_page_compiled_again_keeps_what_it_asked_for() {
        let mut o = opened("again", &format!("{}{}<script>1</script>", at("near", 0, 100), at("far", 0, 9000)));
        frames(&mut o.view, 3);
        assert_eq!(o.view.lazy.near.len(), 1, "for its scripts");
        let (near, lanes) = (o.view.lazy.near.clone(), o.view.lazy.lanes.len());
        assert!(lanes > 0);
        let live = o.live.as_mut().expect("compiled in the process");
        crate::live::recompile_into(live, &mut o.view, &HashMap::new()).unwrap();
        assert!(o.view.lazy.lanes.is_empty() && o.view.lazy.made_for.is_none(), "none of the old page's places");
        assert_eq!(o.view.lazy.near, near);
        frames(&mut o.view, 3);
        assert_eq!((shown(&o.view), &o.view.lazy.near), (set("near"), &near), "asked for once");
        o.view.set_scroll_y(9000.0);
        frames(&mut o.view, 3);
        assert_eq!(shown(&o.view), set("near far"));
    }

    /// A picture the page shows already is another image's of the same address at once, however far.
    #[test]
    fn a_picture_the_page_has_is_shown_far_away_too() {
        let far = "style='position: absolute; top: 9000px'";
        let body = format!("<img id=near src=pic.svg><img id=same loading=lazy src=pic.svg {far}><img id=other loading=lazy src='pic.svg?2' {far}>");
        assert_eq!(shown_first("same", &body), set("near same"));
    }

    /// A page of ten thousand images scrolled: what is looked at is the way to what comes near, not every image that waits;
    /// nothing at all while nothing scrolls. They are placed again after a layout, which a picture that comes asks for, and
    /// then at rest (`REST`): once for the hundred scrolls here.
    #[test]
    fn a_scroll_looks_at_what_comes_near_only() {
        let images: String = (0..10_000).map(|i| format!("<div style='height: 100px'>{}</div>", image(i, ""))).collect();
        let mut o = opened("many", &format!("{images}<div style='height: 30000px'></div>"));
        frames(&mut o.view, 3);
        assert_eq!(shown(&o.view).len(), 20, "down to 1250 px below 700");
        let mut scrolled = |view: &mut View, from: f32, rests: bool| {
            let before = view.lazy.steps;
            for i in 0..=100 {
                view.set_scroll_y(from + 100.0 * i as f32);
                view.frame(&mut FakeHost, &mut crate::draw::DrawList::new(), Rect::new(0.0, 0.0, 1000.0, 700.0), 1.0).unwrap();
                view.lazy.rests_until = rests.then(|| Instant::now() + Duration::from_secs(3600));
            }
            view.lazy.steps - before
        };
        let still = o.view.lazy.steps;
        frames(&mut o.view, 10);
        assert_eq!(o.view.lazy.steps, still, "nothing scrolled");
        // Past the last of them, where none comes near.
        let steps = scrolled(&mut o.view, 1_005_000.0, false);
        assert!(steps < 101 * 100, "{steps} steps for 101 scrolls that find none");
        // Among them: found and asked for by the first, placed again once.
        let steps = scrolled(&mut o.view, 500_000.0, true);
        assert!(steps < 2 * 30_000 + 101 * 100, "{steps} steps for 101 scrolls that find some");
        assert!(o.view.lazy.behind && o.view.wake.is_some(), "looked for again once rested");
        frames(&mut o.view, 3);
        let near = shown(&o.view);
        assert!((5088..5120).all(|i| near.contains(&i.to_string())), "{near:?}");
    }

    /// Forty thousand images that come near together, of a picture had already: each is found once, and the one frame that
    /// finds them looks at no more than their places.
    #[test]
    fn many_images_come_near_together() {
        let images: String = (0..40_000)
            .map(|i| format!("<img loading=lazy src=pic.svg style='position: absolute; width: 4px; height: 2px; left: {}px; top: {}px'>", i % 200 * 5, 9000 + i / 200 * 3))
            .collect();
        let mut o = opened("together", &format!("{images}<div style='height: 30000px'></div>"));
        frames(&mut o.view, 3);
        assert!(o.view.lazy.found.is_empty() && o.view.lazy.near.is_empty());
        let before = o.view.lazy.steps;
        o.view.set_scroll_y(9000.0);
        o.view.frame(&mut FakeHost, &mut crate::draw::DrawList::new(), Rect::new(0.0, 0.0, 1000.0, 700.0), 1.0).unwrap();
        let (found, steps) = (o.view.lazy.found.iter().collect::<BTreeSet<_>>().len(), o.view.lazy.steps - before);
        assert_eq!((found, o.view.lazy.found.len(), o.view.lazy.near.len()), (40_000, 40_000, 0));
        assert!(steps < 3 * 40_000, "{steps} steps");
    }

    /// The index finds what a look at every place finds, each image once, wherever the window goes.
    #[test]
    fn the_index_finds_what_a_look_at_each_place_does() {
        let mut seed = 1u64;
        let mut random = |most: u64| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((seed >> 33) % most) as f64
        };
        for round in 0..200 {
            let count = 1 + random(300) as usize;
            let spread = [40, 4000][round % 2];
            let places: Vec<(Edges, What, bool)> = (0..count)
                .map(|i| {
                    let (x, y) = (random(spread), random(spread));
                    // (Some of no size; some on the same place.)
                    let (w, h) = (random(30) * (random(4) > 0.0) as u8 as f64, random(30) * (random(4) > 0.0) as u8 as f64);
                    ([x, y, x + w, y + h], What::Image(i as ElementId), false)
                })
                .collect();
            let mut index = Index::of(places.clone());
            let mut waiting: Vec<bool> = vec![true; count];
            for _ in 0..12 {
                let (x, y) = (random(spread) - 10.0, random(spread) - 10.0);
                let window = [x, y, x + random(spread), y + random(spread)];
                let want: BTreeSet<usize> = (0..count).filter(|&i| waiting[i] && shows(window, places[i].0)).collect();
                let (mut steps, mut found) = (0, Vec::new());
                index.take(window, &mut steps, &mut found);
                let got: Vec<usize> = found.iter().map(|w| if let What::Image(e) = w { *e as usize } else { unreachable!() }).collect();
                assert_eq!(got.len(), want.len(), "each once");
                assert_eq!(got.into_iter().collect::<BTreeSet<_>>(), want);
                want.iter().for_each(|&i| waiting[i] = false);
            }
        }
    }

    /// Forty thousand images: a window that moves by a hundred pixels costs the way to what it finds, wherever they are.
    #[test]
    fn an_index_of_forty_thousand_places_is_not_walked() {
        let rows = |i: usize| [0.0, 100.0 * i as f64, 10.0, 100.0 * i as f64 + 10.0];
        let same = |_: usize| [0.0, 5_000_000.0, 10.0, 5_000_010.0];
        let beside = |i: usize| [2000.0, i as f64, 2010.0, i as f64 + 10.0];
        let in_view = |i: usize| [100.0 * i as f64, 0.0, 100.0 * i as f64 + 10.0, 10.0];
        for (name, place) in [("a column", &rows as &dyn Fn(usize) -> Edges), ("all at one place", &same), ("a column beside the window", &beside), ("a row", &in_view)] {
            let mut index = Index::of((0..40_000).map(|i| (place(i), What::Image(i as ElementId), false)).collect());
            let (mut steps, mut found) = (0, Vec::new());
            for i in 0..400 {
                let y = 100.0 * i as f64;
                index.take([-625.0, y - 1250.0, 1625.0, y + 1950.0], &mut steps, &mut found);
            }
            let most = 400 * 120 + found.len() as u64 * 20;
            assert!(steps <= most, "{name}: {steps} steps for 400 scrolls that found {}", found.len());
        }
    }
}
