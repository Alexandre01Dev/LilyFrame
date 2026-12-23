//! The order a frame's items are drawn in. The renderer draws a run of items with one call as long as their texture,
//! clip and matrix are the same; a list of rows (a shape, some text, a picture, some text) broke at each of them, and a
//! chat spent a third of its scrolling in the driver. An item goes back to an earlier run instead, when nothing drawn
//! since covers a pixel of its own: the picture is the same. A clip that cuts nothing of an item (a line of text in its
//! box) is left out for it.

use lilyframe_host::draw::{DrawList, Item, ItemKind, Rect};

/// How many runs back an item may go.
const BACK: usize = 32;
/// How many rectangles a run remembers its pixels by: past it, the last one grows.
const PLACES: usize = 12;

/// Device pixels an item may touch: left, top, right, bottom.
type Pixels = [i32; 4];
const NONE: Pixels = [i32::MAX, i32::MAX, i32::MIN, i32::MIN];

fn meet(a: &Pixels, b: &Pixels) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

fn both(a: &Pixels, b: &Pixels) -> Pixels {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}

fn area(p: &Pixels) -> i64 {
    i64::from(p[2].saturating_sub(p[0]).max(0)) * i64::from(p[3].saturating_sub(p[1]).max(0))
}

fn pixels(x0: f32, y0: f32, x1: f32, y1: f32) -> Pixels {
    // (Not a number: everywhere, so that it stays in its place.)
    if !(x0 + y0 + x1 + y1).is_finite() {
        return [i32::MIN, i32::MIN, i32::MAX, i32::MAX];
    }
    [x0.floor() as i32, y0.floor() as i32, x1.ceil() as i32, y1.ceil() as i32]
}

struct Run {
    texture: u32,
    clip: i32,
    matrix: u32,
    /// Its items, linked by `Order::next`.
    first: u32,
    last: u32,
    all: Pixels,
    places: [Pixels; PLACES],
    used: usize,
}

impl Run {
    fn covers(&self, p: &Pixels) -> bool {
        meet(&self.all, p) && self.places[..self.used].iter().any(|q| meet(q, p))
    }

    fn cover(&mut self, p: &Pixels) {
        self.all = both(&self.all, p);
        if let Some(last) = self.used.checked_sub(1).map(|i| &mut self.places[i]) {
            let one = both(last, p);
            // (A line's glyphs: one rectangle, not one each.)
            if self.used == PLACES || area(&one) <= (area(last) + area(p)) * 5 / 4 {
                *last = one;
                return;
            }
        }
        self.places[self.used] = *p;
        self.used += 1;
    }
}

#[derive(Default)]
pub struct Order {
    /// Each item in the order they are drawn, and the clip it is drawn with.
    order: Vec<(u32, i32)>,
    clips: Vec<i32>,
    next: Vec<u32>,
    runs: Vec<Run>,
}

const END: u32 = u32::MAX;

/// The texture an item is drawn with (0: none, any run's will do).
fn texture_of(item: &Item, list: &DrawList) -> u32 {
    match item.kind {
        ItemKind::Shape => (item.texture as usize).checked_sub(1).and_then(|s| list.shapes.get(s)).map_or(0, |s| s.image),
        _ => item.texture,
    }
}

/// The clip an item is drawn with (-1: its own cuts nothing of it) and the pixels it may touch, within that clip when it
/// is cut from it (`cuts`: a filtered layer draws its items whole and cuts their picture).
fn place_of(item: &Item, list: &DrawList, scale: f32, cuts: bool) -> (i32, Pixels) {
    let Rect { x, y, w, h } = item.rect;
    let p = match (item.matrix as usize).checked_sub(1).and_then(|m| list.matrices.get(m)) {
        None => pixels(x * scale, y * scale, (x + w) * scale, (y + h) * scale),
        Some(m) => {
            // (Its margin for the edges antialiased past it: `write_quad`'s, `write_feathered`'s.)
            let (x0, y0, x1, y1) = (x - 2.0, y - 2.0, x + w + 2.0, y + h + 2.0);
            if list.tilt(item.matrix).is_some() {
                let r = list.drawn_bounds(item.matrix, Rect::new(x0, y0, x1 - x0, y1 - y0));
                return within_clip(item, list, scale, cuts, pixels(r.x * scale - 1.0, r.y * scale - 1.0, r.right() * scale + 1.0, r.bottom() * scale + 1.0));
            }
            let at = |x: f32, y: f32| (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]);
            let corners = [at(x0, y0), at(x1, y0), at(x0, y1), at(x1, y1)];
            let low = corners.iter().fold((f32::MAX, f32::MAX), |a, c| (a.0.min(c.0), a.1.min(c.1)));
            let high = corners.iter().fold((f32::MIN, f32::MIN), |a, c| (a.0.max(c.0), a.1.max(c.1)));
            if corners.iter().any(|c| !(c.0 + c.1).is_finite()) {
                [i32::MIN, i32::MIN, i32::MAX, i32::MAX]
            } else {
                pixels(low.0 * scale - 1.0, low.1 * scale - 1.0, high.0 * scale + 1.0, high.1 * scale + 1.0)
            }
        }
    };
    within_clip(item, list, scale, cuts, p)
}

/// `place_of` for an item that may touch the pixels `p`.
fn within_clip(item: &Item, list: &DrawList, scale: f32, cuts: bool, p: Pixels) -> (i32, Pixels) {
    let Some((at, c)) = usize::try_from(item.clip).ok().and_then(|c| Some((c, list.clips.get(c)?))) else { return (item.clip, p) };
    // (Within the whole pixels of the clip: however the scissor rounds it.)
    let (x0, y0, x1, y1) = (c.x * scale, c.y * scale, (c.x + c.w) * scale, (c.y + c.h) * scale);
    let holds = p[0] as f32 >= x0 && p[1] as f32 >= y0 && p[2] as f32 <= x1 && p[3] as f32 <= y1;
    let curves = list.clip_rounds.get(at).filter(|r| r.is_round());
    if holds && curves.is_none_or(|r| item.matrix == 0 && r.holds(&item.rect, scale)) {
        return (-1, p);
    }
    let c = pixels(x0, y0, x1, y1);
    (item.clip, if cuts { [p[0].max(c[0]), p[1].max(c[1]), p[2].min(c[2]), p[3].min(c[3])] } else { p })
}

impl Order {
    /// The list's first `count` items in the order to draw them, each by its index with the clip to draw it with. Marks (a layer's, a mask's, a backdrop)
    /// stay where they are, and nothing passes one.
    pub fn of(&mut self, list: &DrawList, count: usize, scale: f32) -> &[(u32, i32)] {
        self.order.clear();
        self.clips.clear();
        self.next.clear();
        self.next.resize(count, END);
        for (i, item) in list.items[..count].iter().enumerate() {
            if item.kind.is_layer_mark() || item.kind == ItemKind::Backdrop {
                self.flush();
                self.order.push((i as u32, item.clip));
                self.clips.push(item.clip);
                continue;
            }
            let (texture, matrix) = (texture_of(item, list), item.matrix);
            let (clip, place) = place_of(item, list, scale, !list.has_layers);
            self.clips.push(clip);
            let mut found = None;
            for (at, run) in self.runs.iter().enumerate().rev().take(BACK) {
                if run.clip == clip && run.matrix == matrix && (texture == 0 || run.texture == 0 || run.texture == texture) {
                    found = Some(at);
                    // (A plain shape goes as far back as it can: a row's background in a later run would keep the row's
                    // own pictures from going back past it.)
                    if texture != 0 {
                        break;
                    }
                }
                if run.covers(&place) {
                    break;
                }
            }
            match found {
                Some(at) => {
                    let run = &mut self.runs[at];
                    if run.texture == 0 {
                        run.texture = texture;
                    }
                    self.next[run.last as usize] = i as u32;
                    run.last = i as u32;
                    run.cover(&place);
                }
                None => {
                    let mut run = Run { texture, clip, matrix, first: i as u32, last: i as u32, all: NONE, places: [NONE; PLACES], used: 0 };
                    run.cover(&place);
                    self.runs.push(run);
                }
            }
        }
        self.flush();
        &self.order
    }

    fn flush(&mut self) {
        for run in self.runs.drain(..) {
            let mut i = run.first;
            while i != END {
                self.order.push((i, self.clips[i as usize]));
                i = self.next[i as usize];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: ItemKind, texture: u32, clip: i32, rect: (f32, f32, f32, f32)) -> Item {
        let uv = Rect { x: 0.0, y: 0.0, w: 1.0, h: 1.0 };
        let rect = Rect { x: rect.0, y: rect.1, w: rect.2, h: rect.3 };
        Item { kind, rgba: u32::MAX, rect, uv, radius: 0.0, bottom_radius: 0.0, thickness: 0.0, texture, clip, matrix: 0 }
    }

    /// The calls a list takes in an order: `Renderer::draw`'s breaks.
    fn calls(list: &DrawList, order: &[(u32, i32)]) -> usize {
        let (mut calls, mut texture, mut last) = (1, 0, None);
        for &(i, clip) in order {
            let (it, t) = (&list.items[i as usize], texture_of(&list.items[i as usize], list));
            if last.is_some_and(|l| l != (clip, it.matrix)) || t != 0 && texture != 0 && t != texture {
                calls += 1;
                texture = 0;
            }
            if t != 0 {
                texture = t;
            }
            last = Some((clip, it.matrix));
        }
        calls
    }

    fn straight(list: &DrawList) -> Vec<(u32, i32)> {
        list.items.iter().enumerate().map(|(i, item)| (i as u32, item.clip)).collect()
    }

    #[test]
    fn rows_of_a_chat_are_drawn_together() {
        let mut list = DrawList::default();
        list.clips.push(Rect { x: 0.0, y: 10.0, w: 500.0, h: 1150.0 });
        for row in 0..30 {
            let y = row as f32 * 40.0;
            // (Each name in a box of its own, which hides what does not fit.)
            let name = list.clips.len() as i32;
            list.clips.push(Rect { x: 60.0, y: y + 8.0, w: 200.0, h: 20.0 });
            list.items.push(item(ItemKind::Rect, 0, 0, (0.0, y, 500.0, 40.0)));
            list.items.push(item(ItemKind::Image, 100 + row, 0, (8.0, y + 4.0, 32.0, 32.0)));
            for g in 0..12 {
                list.items.push(item(ItemKind::Glyph, 1, name, (60.0 + g as f32 * 9.0, y + 10.0, 8.0, 12.0)));
            }
            list.items.push(item(ItemKind::Image, 2, 0, (400.0, y + 10.0, 20.0, 20.0)));
        }
        assert_eq!(calls(&list, &straight(&list)), 90);
        let mut order = Order::default();
        // (Thirty pictures of their own, the text, the icons; the first and the last rows cut by the list's edges.)
        let together = calls(&list, order.of(&list, list.items.len(), 2.0));
        assert!(together <= 38, "{together}");
    }

    #[test]
    fn what_covers_a_pixel_stays_after_what_it_covers() {
        let mut seed = 11u32;
        let mut random = move |n: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) % n
        };
        let mut order = Order::default();
        let (mut before, mut after) = (0, 0);
        for round in 0..300 {
            let mut list = DrawList::default();
            for c in 0..3 {
                list.clips.push(Rect { x: 0.0, y: c as f32 * 60.0, w: 300.0, h: 120.0 });
            }
            list.matrices.push([0.7, 0.7, -0.7, 0.7, 50.0, 10.0]);
            list.matrices.push([1.0, 0.0, 0.0, 1.0, 0.0, 37.25]);
            for _ in 0..200 {
                let kind = [ItemKind::Rect, ItemKind::Image, ItemKind::Glyph, ItemKind::Ring][random(4) as usize];
                let texture = if matches!(kind, ItemKind::Rect | ItemKind::Ring) { 0 } else { 1 + random(6) };
                let rect = (random(3000) as f32 / 10.0, random(2400) as f32 / 10.0, random(400) as f32 / 10.0, random(300) as f32 / 10.0);
                let mut it = item(kind, texture, random(4) as i32 - 1, rect);
                it.matrix = if random(5) == 0 { 1 + random(2) } else { 0 };
                if random(60) == 0 {
                    it.kind = ItemKind::Backdrop;
                }
                list.items.push(it);
            }
            let scale = [1.0, 1.5, 2.0][round % 3];
            let got = order.of(&list, list.items.len(), scale).to_vec();
            let mut at = vec![usize::MAX; got.len()];
            for (n, &(i, clip)) in got.iter().enumerate() {
                // (Its clip, or none where it is whole within it.)
                let (item, whole) = (&list.items[i as usize], place_of(&Item { clip: -1, ..list.items[i as usize] }, &list, scale, true).1);
                assert!(clip == item.clip || clip == -1 && place_of(item, &list, scale, true).1 == whole);
                assert_eq!(std::mem::replace(&mut at[i as usize], n), usize::MAX, "drawn once");
            }
            let mark = |i: usize| list.items[i].kind == ItemKind::Backdrop;
            for a in 0..got.len() {
                for b in a + 1..got.len() {
                    if mark(a) || mark(b) || meet(&place_of(&list.items[a], &list, scale, true).1, &place_of(&list.items[b], &list, scale, true).1) {
                        assert!(at[a] < at[b], "{a} then {b}");
                    }
                }
            }
            before += calls(&list, &straight(&list));
            after += calls(&list, &got);
        }
        assert!(after < before, "{before} calls, then {after}");
    }
}
