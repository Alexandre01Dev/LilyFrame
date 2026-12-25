//! Boxes seen in depth (CSS Transforms 2; `LF_UI_EXTRA_DEPTH`, document ABI 52): a perspective, and the boxes of one 3D
//! rendering context, which `Style::transform`'s flat map cannot say.
//!
//! What a host says of a box is a string beside its slot (`UiDocument::depths`), numbers apart by spaces: flags (`PRESERVES`,
//! `HIDES_BACK`, `EYE`, `THROUGH`); with `EYE` the distance of its `perspective` and its origin (points and a fraction of
//! the border box's width, then of its height); then its transformation when it leaves its plane, `FACTOR` numbers for each
//! map of a product, the last applied first: sixteen of a 4 by 4 map row by row, and what a unit of the box's width, then
//! of its height, adds to its translation (x, y, z). The box's flat transformation still says where it lies alone.
//!
//! A *plane* is a box drawn by such a map: one in a context, seen by an eye, or with a perspective of its own. The boxes
//! in a plane are flat on it. A document without a plane finds none (`UiDocument::space`) and its walks are as they were.
#![forbid(unsafe_code)]

use std::cell::{Cell, RefCell};

use super::{Rect, UiDocument};
use crate::flex::Display;
use crate::layout::MAX_DEPTH;

/// It keeps the depth of the boxes in it (`transform-style: preserve-3d` as used).
const PRESERVES: u32 = 1;
/// It shows nothing of itself seen from behind (`backface-visibility: hidden`).
const HIDES_BACK: u32 = 2;
/// It has a `perspective`.
const EYE: u32 = 4;
/// A box no element made: `PRESERVES` and `EYE` of the box it is in reach the boxes in it (CSS Transforms 2 §4: a parent
/// element's).
const THROUGH: u32 = 8;
const FLAGS: u32 = PRESERVES | HIDES_BACK | EYE | THROUGH;
/// The numbers of one map.
const FACTOR: usize = 22;
/// The most maps a box's transformation is a product of: a percentage before a perspective starts a new one.
const MAX_FACTORS: usize = 256;

/// A point, in some boxes' layout coordinates.
pub(super) type Point = (f64, f64);

/// A map of points (x, y, z, 1), row by row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Map4(pub [[f64; 4]; 4]);

impl Map4 {
    pub(super) const IDENTITY: Map4 =
        Map4([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]]);

    pub(super) fn moved(x: f64, y: f64) -> Map4 {
        let mut map = Map4::IDENTITY;
        (map.0[0][3], map.0[1][3]) = (x, y);
        map
    }

    /// The flat map `[a, b, c, d, e, f]` (`Transform::absolute`).
    fn flat([a, b, c, d, e, f]: [f64; 6]) -> Map4 {
        Map4([[a, c, 0.0, e], [b, d, 0.0, f], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]])
    }

    /// `next` applied first, then this.
    pub(super) fn after(&self, next: &Map4) -> Map4 {
        Map4(std::array::from_fn(|r| std::array::from_fn(|c| (0..4).map(|k| self.0[r][k] * next.0[k][c]).sum())))
    }

    /// This about the point (`x`, `y`) instead of the origin.
    fn about(&self, x: f64, y: f64) -> Map4 {
        Map4::moved(x, y).after(self).after(&Map4::moved(-x, -y))
    }

    /// The determinant of the map less row `row` and column `column`.
    fn minor(&self, row: usize, column: usize) -> f64 {
        let at = |r: usize, c: usize| self.0[r + usize::from(r >= row)][c + usize::from(c >= column)];
        at(0, 0) * (at(1, 1) * at(2, 2) - at(1, 2) * at(2, 1)) - at(0, 1) * (at(1, 0) * at(2, 2) - at(1, 2) * at(2, 0))
            + at(0, 2) * (at(1, 0) * at(2, 1) - at(1, 1) * at(2, 0))
    }

    /// What it makes of a point (x, y, 1) of the plane z = 0: its x, y, z and w.
    pub(super) fn rows(&self) -> [[f64; 3]; 4] {
        self.0.map(|row| [row[0], row[1], row[3]])
    }

    /// Whether what it draws of the plane z = 0 is seen from behind: the sign of its normal's depth (`gfx::Transform::
    /// IsBackFaceVisible`). A map that flattens space shows no back.
    pub(super) fn faces_away(&self) -> bool {
        let det: f64 = (0..4).map(|c| if c % 2 == 0 { 1.0 } else { -1.0 } * self.0[0][c] * self.minor(0, c)).sum();
        self.minor(2, 2) * det < 0.0
    }

    /// Where it draws the point (`x`, `y`) of the plane z = 0: divided by its distance whatever its sign (as Chromium's
    /// boxes are; the drawing alone cuts what is behind the eye), as it is at none.
    pub(super) fn draws(&self, (x, y): Point) -> Point {
        let at = |row: usize| self.0[row][0] * x + self.0[row][1] * y + self.0[row][3];
        let w = at(3);
        if w == 0.0 { (at(0), at(1)) } else { (at(0) / w, at(1) / w) }
    }

    /// The point of the plane z = 0 drawn at `at`, and how near it is (greater is nearer); none when the plane is seen
    /// from its edge, or when the point is behind the eye.
    pub(super) fn drawn_at(&self, at: Point) -> Option<(Point, f64)> {
        let row = |row: usize| [self.0[row][0], self.0[row][1], self.0[row][3]];
        let cross = |a: [f64; 3], b: [f64; 3]| {
            [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
        };
        let (x, y, z, w) = (row(0), row(1), row(2), row(3));
        // The columns of its inverse, times its determinant.
        let (cx, cy, cw) = (cross(y, w), cross(w, x), cross(x, y));
        let det = x[0] * cx[0] + x[1] * cx[1] + x[2] * cx[2];
        if det == 0.0 || !det.is_finite() {
            return None;
        }
        let back = |i: usize| cx[i] * at.0 + cy[i] * at.1 + cw[i];
        let scale = back(2);
        let point = (back(0) / scale, back(1) / scale);
        let on = |row: [f64; 3]| row[0] * point.0 + row[1] * point.1 + row[2];
        let (distance, depth) = (on(w), on(z));
        let near = depth / distance;
        (distance > 0.0 && point.0.is_finite() && point.1.is_finite() && near.is_finite()).then_some((point, near))
    }
}

/// A `perspective`: how far the eye is, and the point of the border box it is over.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Eye {
    distance: f64,
    origin: [f64; 4],
}

/// What a host says of one box, and what its place makes of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Seen {
    preserves: bool,
    hides_back: bool,
    through: bool,
    eye: Option<Eye>,
    factors: Vec<[f64; FACTOR]>,
    /// The product of `factors` for the last size asked.
    product: Cell<Option<([f64; 2], Map4)>>,
    plane: bool,
    inside: bool,
    holds: bool,
}

impl Seen {
    /// Drawn in the 3D rendering context of the box it is in.
    pub(super) fn inside(&self) -> bool {
        self.inside
    }

    /// The first box of a 3D rendering context that has planes in it: they are sorted with its own content.
    pub(super) fn starts(&self) -> bool {
        self.holds && !self.inside
    }

    /// Planes of the context it is in are in it.
    pub(super) fn holds(&self) -> bool {
        self.holds
    }

    /// The string of a slot; none when it is malformed.
    fn read(source: &str) -> Option<Seen> {
        let mut numbers = source.split(' ').map(|word| word.parse::<f64>().ok().filter(|value| value.is_finite()));
        let mut next = || numbers.next().flatten();
        let flags = next()?;
        if !(0.0..=f64::from(FLAGS)).contains(&flags) || flags.fract() != 0.0 {
            return None;
        }
        let flags = flags as u32;
        let eye = if flags & EYE != 0 {
            let distance = next().filter(|distance| *distance >= 0.0)?;
            Some(Eye { distance: distance.max(1.0), origin: [next()?, next()?, next()?, next()?] })
        } else {
            None
        };
        let mut factors = Vec::new();
        loop {
            let first = match numbers.next() {
                None => break,
                Some(value) => value?,
            };
            if factors.len() == MAX_FACTORS {
                return None;
            }
            let mut factor = [first; FACTOR];
            for number in &mut factor[1..] {
                *number = numbers.next().flatten()?;
            }
            factors.push(factor);
        }
        Some(Seen {
            preserves: flags & PRESERVES != 0,
            hides_back: flags & HIDES_BACK != 0,
            through: flags & THROUGH != 0,
            eye,
            factors,
            ..Seen::default()
        })
    }

    /// Its transformation has a perspective of its own.
    fn projective(&self) -> bool {
        self.factors.iter().any(|factor| factor[12..16] != [0.0, 0.0, 0.0, 1.0])
    }

    /// The map of its own transformation, about its border box's corner.
    fn map(&self, width: f64, height: f64) -> Map4 {
        if let Some((_, known)) = self.product.get().filter(|(size, _)| *size == [width, height]) {
            return known;
        }
        let mut map = Map4::IDENTITY;
        for factor in &self.factors {
            let mut next = Map4(std::array::from_fn(|r| std::array::from_fn(|c| factor[4 * r + c])));
            for (r, row) in next.0.iter_mut().take(3).enumerate() {
                row[3] += factor[16 + r] * width + factor[19 + r] * height;
            }
            map = map.after(&next);
        }
        self.product.set(Some(([width, height], map)));
        map
    }
}

/// Where what each box of a 3D rendering context holds is drawn, by its place in `Space::boxes`: found once a paint or a
/// hit test, however many planes are in it.
#[derive(Default)]
pub(super) struct Around(RefCell<Vec<Option<Map4>>>);

/// Whether what a host says of a box in `source` turns or scales it, or draws it in perspective.
pub(super) fn turns(source: &str) -> bool {
    let moves = |factor: &[f64; FACTOR]| (0..16).all(|at| at % 4 == 3 && at != 15 || factor[at] == f64::from(u8::from(at % 5 == 0)));
    !source.is_empty() && Seen::read(source).is_some_and(|seen| !seen.factors.iter().all(moves))
}

/// Whether `source` is what a host may say of a box.
pub(super) fn valid(source: &str) -> bool {
    Seen::read(source).is_some()
}

/// Where `style`'s transformation, and what a host says of its box in `source` (empty for nothing), draw that box and what is
/// in it (`flex::pass::anchor`); none when they draw them as laid out. As `UiDocument::drawn_in_depth` finds it, from above.
pub(super) fn drawing(style: &super::Style, source: &str, root: bool, width: f64, height: f64) -> Option<crate::flex::pass::anchor::Drawing> {
    let layout = &style.layout;
    let seen = if source.is_empty() { None } else { Seen::read(source) };
    if seen.is_none() && style.transform.is_none() || layout.inline && layout.display == Display::Block {
        return None;
    }
    let own = match (seen.as_ref().filter(|seen| !seen.factors.is_empty()), style.transform) {
        (Some(seen), _) => seen.map(width, height),
        (None, Some(transform)) => Map4::flat(transform.absolute(0.0, 0.0, width, height)),
        (None, None) => Map4::IDENTITY,
    };
    // (What a box no element made is in reaches what is in it: `THROUGH`.)
    let through = seen.as_ref().is_some_and(|seen| seen.through);
    let preserves = seen.as_ref().is_some_and(|seen| seen.preserves) && (style.transform.is_some() || style.stacking_context || root);
    let mut content = own;
    if !(through || preserves) {
        content.0.iter_mut().for_each(|row| row[2] = 0.0);
    }
    if let Some(eye) = seen.as_ref().and_then(|seen| seen.eye.as_ref()).filter(|_| !through) {
        // (Its own flat, the eye sees the depth of what is in it: the eye first, then that depth gone.)
        let map = UiDocument::eye_map(eye, Rect { x: 0.0, y: 0.0, width, height });
        content = content.after(&map);
    }
    Some(crate::flex::pass::anchor::Drawing { own: own.0, content: content.0 })
}

/// The boxes a document says something of, by slot, and the planes of each context in paint order.
#[derive(Debug, Default)]
pub(super) struct Space {
    boxes: Vec<(u32, Seen)>,
    planes: Vec<u32>,
    /// Each context's first box, and where its planes are in `planes`, itself first.
    contexts: Vec<(u32, std::ops::Range<usize>)>,
}

impl Space {
    fn at(&self, slot: u32) -> Option<usize> {
        self.boxes.binary_search_by_key(&slot, |entry| entry.0).ok()
    }

    fn seen(&self, slot: u32) -> Option<&Seen> {
        self.at(slot).map(|at| &self.boxes[at].1)
    }

    /// `slot` when it is a plane.
    pub(super) fn plane(&self, slot: u32) -> Option<&Seen> {
        self.seen(slot).filter(|seen| seen.plane)
    }

    /// The planes of the context `first` starts, in paint order, itself first.
    pub(super) fn context(&self, first: u32) -> &[u32] {
        let at = self.contexts.binary_search_by_key(&first, |context| context.0);
        at.map_or(&[], |at| &self.planes[self.contexts[at].1.clone()])
    }

    /// The planes of the context `slot` is in that are in `slot` and in no other of them, in tree order.
    pub(super) fn planes_of(&self, document: &UiDocument, slot: u32) -> Vec<u32> {
        let mut inner = Vec::new();
        self.push_children(document, slot, 0, &mut inner);
        inner
    }

    /// The box whose `transform-style` and `perspective` reach `slot`: the nearest above it an element made.
    fn parent(&self, document: &UiDocument, slot: u32) -> Option<u32> {
        let mut at = slot;
        for _ in 0..MAX_DEPTH {
            at = document.slots[at as usize].node.as_ref()?.parent?;
            if !self.passed(document, at) {
                return Some(at);
            }
        }
        None
    }

    /// A box between an element's and those of the elements in it.
    fn passed(&self, document: &UiDocument, slot: u32) -> bool {
        document.styles[slot as usize].layout.display == Display::Contents || self.seen(slot).is_some_and(|seen| seen.through)
    }

    /// What the document's strings make; none when no box is a plane.
    fn of(document: &UiDocument) -> Option<Box<Space>> {
        let mut space = Space::default();
        for slot in document.depths.slots() {
            let style = &document.styles[slot as usize].layout;
            let alive = document.slots[slot as usize].node.is_some();
            let boxed = !matches!(style.display, Display::None | Display::Contents) && !(style.inline && style.display == Display::Block);
            if let Some(mut seen) = Seen::read(&document.depths[slot as usize]).filter(|seen| alive && (boxed || seen.through)) {
                // What a context's boxes are drawn in is a stacking context.
                seen.preserves &= document.stacks(slot);
                space.boxes.push((slot, seen));
            }
        }
        let parents: Vec<Option<usize>> =
            space.boxes.iter().map(|&(slot, _)| space.parent(document, slot).and_then(|parent| space.at(parent))).collect();
        let mut planes = false;
        for at in 0..space.boxes.len() {
            let above = parents[at].map(|parent| &space.boxes[parent].1);
            let inside = above.is_some_and(|above| above.preserves);
            let eyed = above.is_some_and(|above| above.eye.is_some());
            let seen = &mut space.boxes[at].1;
            let own = !seen.factors.is_empty();
            if seen.through || !(own && (inside || eyed || seen.hides_back || seen.projective()) || inside && seen.hides_back) {
                continue;
            }
            (seen.plane, seen.inside, planes) = (true, inside, true);
            // The boxes it is in up to the context's first are planes of it too.
            let mut next = parents[at].filter(|_| inside);
            while let Some(above) = next {
                let inside = parents[above].is_some_and(|parent| space.boxes[parent].1.preserves);
                let seen = &mut space.boxes[above].1;
                if std::mem::replace(&mut seen.holds, true) {
                    break;
                }
                (seen.plane, seen.inside) = (true, inside);
                next = parents[above].filter(|_| inside);
            }
        }
        if !planes {
            return None;
        }
        for at in 0..space.boxes.len() {
            let (slot, seen) = &space.boxes[at];
            if seen.starts() {
                let (slot, from) = (*slot, space.planes.len());
                space.push_context(document, slot, 0);
                space.contexts.push((slot, from..space.planes.len()));
            }
        }
        Some(Box::new(space))
    }

    /// Adds `slot` and the planes in it to `planes`: those of a box by `z-index`, then in tree order.
    fn push_context(&mut self, document: &UiDocument, slot: u32, depth: u32) {
        self.planes.push(slot);
        if depth >= MAX_DEPTH || !self.seen(slot).is_some_and(|seen| seen.holds) {
            return;
        }
        let mut inner = self.planes_of(document, slot);
        inner.sort_by_key(|&slot| document.styles[slot as usize].z_index.unwrap_or(0));
        for slot in inner {
            self.push_context(document, slot, depth + 1);
        }
    }

    fn push_children(&self, document: &UiDocument, slot: u32, depth: u32, into: &mut Vec<u32>) {
        let mut child = document.slots[slot as usize].node.as_ref().and_then(|node| node.first_child);
        while let Some(at) = child {
            if self.passed(document, at) {
                if depth < MAX_DEPTH {
                    self.push_children(document, at, depth + 1, into);
                }
            } else if self.plane(at).is_some_and(|seen| seen.inside) {
                into.push(at);
            }
            child = document.slots[at as usize].node.as_ref().and_then(|node| node.next_sibling);
        }
    }
}

impl UiDocument {
    /// The planes of the committed document; none, and nothing asked of its boxes, when it has none.
    pub(super) fn space(&self) -> Option<&Space> {
        if self.depths.is_empty() {
            return None;
        }
        self.space.get_or_init(|| Space::of(self)).as_deref()
    }

    /// A stacking context by its style alone (`Self::layer`).
    fn stacks(&self, slot: u32) -> bool {
        let style = &self.styles[slot as usize];
        style.transform.is_some() || style.stacking_context || Some(slot) == self.root
    }

    /// The map of `slot`'s own transformation, its border box `rect` as laid out.
    fn own_map(&self, space: &Space, slot: u32, rect: Rect) -> Map4 {
        match (space.seen(slot).filter(|seen| !seen.factors.is_empty()), self.styles[slot as usize].transform) {
            (Some(seen), _) => seen.map(rect.width, rect.height).about(rect.x, rect.y),
            (None, Some(transform)) => Map4::flat(transform.absolute(rect.x, rect.y, rect.width, rect.height)),
            (None, None) => Map4::IDENTITY,
        }
    }

    pub(super) fn rect_of(&self, slot: u32) -> Rect {
        self.slots[slot as usize].node.as_ref().and_then(|node| node.rect).unwrap_or(Rect::EMPTY)
    }

    /// The map of a perspective of `slot`'s, whose border box is at `rect`.
    fn eye_map(eye: &Eye, rect: Rect) -> Map4 {
        let mut map = Map4::IDENTITY;
        map.0[3][2] = -1.0 / eye.distance;
        let [x, across, y, down] = eye.origin;
        map.about(rect.x + x + across * rect.width, rect.y + y + down * rect.height)
    }

    /// Where the plane `slot` draws its points as laid out (its border box at `rect`): where the box its context starts with
    /// lies among its siblings, seen by the eye of the box they are in.
    pub(super) fn plane_map(&self, space: &Space, slot: u32, rect: Rect, around: &Around) -> Map4 {
        let own = self.own_map(space, slot, rect);
        match space.parent(self, slot).and_then(|parent| space.at(parent)) {
            Some(parent) => self.content_map(space, parent, around).after(&own),
            None => own,
        }
    }

    /// Where the box at `place` of `space` draws the points of what it holds, as laid out: `plane_map`, for the planes in it.
    fn content_map(&self, space: &Space, place: usize, around: &Around) -> Map4 {
        let mut known = around.0.borrow_mut();
        known.resize(space.boxes.len(), None);
        // The boxes from it up to one known, or to the last its context's planes are seen through.
        let (mut way, mut map) = (Vec::new(), Map4::IDENTITY);
        let mut next = Some(place);
        while let Some(at) = next.filter(|_| way.len() < MAX_DEPTH as usize) {
            if let Some(found) = known[at] {
                map = found;
                break;
            }
            way.push(at);
            let (slot, seen) = &space.boxes[at];
            next = if seen.preserves { space.parent(self, *slot).and_then(|parent| space.at(parent)) } else { None };
        }
        for &at in way.iter().rev() {
            let (slot, seen) = &space.boxes[at];
            let (dx, dy) = self.scroll_of(*slot);
            let rect = self.rect_of(*slot);
            if seen.preserves {
                map = map.after(&self.own_map(space, *slot, rect)).after(&Map4::moved(-dx, -dy));
            }
            // (Its scroll moves what is in it under its eye.)
            if let Some(eye) = &seen.eye {
                map = map.after(&UiDocument::eye_map(eye, Rect { x: rect.x + dx, y: rect.y + dy, ..rect }));
            }
            known[at] = Some(map);
        }
        map
    }

    /// Whether `slot`, a plane drawn by `map`, is seen from behind and shows nothing so: alone by its own transformation,
    /// in a context by where it is drawn.
    pub(super) fn turned_away(&self, space: &Space, slot: u32, rect: Rect, map: &Map4) -> bool {
        space.seen(slot).is_some_and(|seen| {
            seen.hides_back && if seen.inside { map.faces_away() } else { self.own_map(space, slot, rect).faces_away() }
        })
    }

    /// Where `slot`'s border box `rect` is drawn, through each plane it is on: `UiDocument::drawn_box`'s walk with the depth
    /// of a box kept as far as the boxes around it keep it. None when it is on none.
    pub(super) fn drawn_in_depth(&self, slot: u32, rect: Rect) -> Option<[Point; 4]> {
        let space = self.space()?;
        let mut deep = space.plane(slot).is_some();
        let mut map = self.own_map(space, slot, rect);
        // The last box on the way an element made, and the way.
        let (mut child, mut current, mut out) = (slot, slot, false);
        for _ in 0..MAX_DEPTH {
            let fixed = self.styles[current as usize].layout.position == crate::flex::Position::Fixed;
            let parent = if fixed {
                self.fixed_in(current)
            } else {
                self.slots[current as usize].node.as_ref().and_then(|node| node.parent)
            };
            let Some(parent) = parent else {
                break;
            };
            out = !fixed && self.passes_by(current, parent, out);
            current = parent;
            if out {
                continue;
            }
            let (dx, dy) = self.scroll_of(parent);
            map = Map4::moved(-dx, -dy).after(&map);
            if space.passed(self, parent) {
                continue;
            }
            // Between two elements neither is the other's parent: flat.
            let seen = space.seen(parent);
            let near = space.parent(self, child) == Some(parent);
            let rect = self.rect_of(parent);
            if !near {
                map.0[2] = [0.0; 4];
            }
            if let Some(eye) = seen.and_then(|seen| seen.eye.as_ref()) {
                map = UiDocument::eye_map(eye, rect).after(&map);
            }
            if !seen.is_some_and(|seen| seen.preserves) {
                map.0[2] = [0.0; 4];
            }
            map = self.own_map(space, parent, rect).after(&map);
            deep |= seen.is_some_and(|seen| seen.plane);
            child = parent;
        }
        let (right, bottom) = (rect.x + rect.width, rect.y + rect.height);
        deep.then(|| [(rect.x, rect.y), (right, rect.y), (rect.x, bottom), (right, bottom)].map(|corner| map.draws(corner)))
    }
}

#[cfg(test)]
mod tests {
    use super::super::test_documents::insert;
    use super::super::test_styles::style;
    use super::super::{DisplayList, Label, Mutation, NodeId, NodeRef, PaintCommand, Style, StylePatch, Transform, UiDocument};
    use super::{Map4, Seen, turns, valid};
    use crate::flex::{Display, EdgeLengths, Length, Overflow, Position};

    fn turned_y(degrees: f64) -> Map4 {
        let (sin, cos) = degrees.to_radians().sin_cos();
        Map4([[cos, 0.0, sin, 0.0], [0.0, 1.0, 0.0, 0.0], [-sin, 0.0, cos, 0.0], [0.0, 0.0, 0.0, 1.0]])
    }

    fn turned_x(degrees: f64) -> Map4 {
        let (sin, cos) = degrees.to_radians().sin_cos();
        Map4([[1.0, 0.0, 0.0, 0.0], [0.0, cos, -sin, 0.0], [0.0, sin, cos, 0.0], [0.0, 0.0, 0.0, 1.0]])
    }

    fn moved(x: f64, y: f64, z: f64) -> Map4 {
        let mut map = Map4::moved(x, y);
        map.0[2][3] = z;
        map
    }

    /// `flags`, an eye over the middle of the box when it is at a distance, and the maps' numbers.
    fn seen(flags: u32, eye: f64, map: Option<Map4>) -> String {
        let mut out = format!("{}", flags | if eye > 0.0 { 4 } else { 0 });
        if eye > 0.0 {
            out += &format!(" {eye} 0 0.5 0 0.5");
        }
        for number in map.iter().flat_map(|map| map.0.iter().flatten()) {
            out += &format!(" {number}");
        }
        if map.is_some() {
            out += &" 0".repeat(6);
        }
        out
    }

    /// A box at (`x`, `y`) of the box it is in.
    fn placed(x: f64, y: f64, width: f64, height: f64) -> Style {
        let mut placed = Style::from(style(width, height));
        placed.layout.position = Position::Absolute;
        placed.layout.inset = EdgeLengths { left: Length::Points(x), top: Length::Points(y), right: Length::Auto, bottom: Length::Auto };
        placed
    }

    fn context(style: Style) -> Style {
        Style { stacking_context: true, ..style }
    }

    /// A box's style as a host sends it: with a transformation, the flat map that it is where the box lies alone.
    fn sent(style: &Style, seen: &str) -> Style {
        let Some(seen) = Seen::read(seen).filter(|seen| !seen.factors.is_empty()) else { return *style };
        let [x, y, ..] = seen.map(0.0, 0.0).0;
        Style { transform: Some(Transform { a: x[0], b: y[0], c: x[1], d: y[1], e: x[3], f: y[3], ..Transform::IDENTITY }), ..*style }
    }

    /// The document of these boxes: each the box it is in, its style and what it is to depth.
    fn build(boxes: &[(Option<usize>, Style, String)]) -> (UiDocument, Vec<NodeId>) {
        let mut document = UiDocument::new().unwrap();
        let (mut text, mut depths) = (String::new(), Vec::new());
        let operations: Vec<Mutation> = boxes.iter().map(|(parent, style, seen)| insert(*parent, sent(style, seen))).collect();
        for (at, (_, _, seen)) in boxes.iter().enumerate().filter(|(_, (_, _, seen))| !seen.is_empty()) {
            depths.push((at as u32, Label { start: text.len() as u32, length: seen.len() as u32 }));
            text += seen;
        }
        document.stage_batch_text(0, &operations, &text, &depths, None).unwrap();
        document.commit_staged();
        let ids = document.last_inserted().iter().map(|id| id.unwrap()).collect();
        (document, ids)
    }

    /// Sets what `node` is to depth.
    fn set(document: &mut UiDocument, node: NodeId, seen: &str) {
        let patch = Mutation::Patch { target: NodeRef::Existing(node), fields: StylePatch::default() };
        let depths = [(0, Label { start: 0, length: seen.len() as u32 })];
        let revision = document.document_revision();
        document.stage_batch_text(revision, &[patch], seen, &depths, None).unwrap();
        document.commit_staged();
    }

    fn drawn(document: &UiDocument, node: NodeId) -> [f64; 4] {
        let drawn = document.node_boxes(node).unwrap().drawn_box;
        [drawn.x, drawn.y, drawn.width, drawn.height].map(|value| (value * 1000.0).round() / 1000.0)
    }

    fn root() -> (Option<usize>, Style, String) {
        (None, Style::from(style(800.0, 600.0)), String::new())
    }

    #[test]
    fn what_is_said_of_a_box_is_read_whole_or_refused() {
        let factor = " 1 0 0 0 0 1 0 0 0 0 1 5 0 0 0 1 0 0 0 0 0 0";
        for good in ["1", "15 100 0 0.5 0 0.5", "4 0 -3 0 1e3 0", &format!("0{factor}"), &format!("6 1 0 0 0 0{factor}{factor}")] {
            assert!(valid(good), "{good}");
        }
        for bad in ["", " ", "16", "-1", "0.5", "x", "4", "4 100 0 0.5 0", "4 -1 0 0 0 0", "1 2", "0 1 0 0", "1 ", "4 inf 0 0 0 0", &format!("0{factor} 1"), &format!("0{}", factor.replace('5', "NaN"))] {
            assert!(!valid(bad), "{bad:?}");
        }
        assert!(valid(&format!("0{}", factor.repeat(256))) && !valid(&format!("0{}", factor.repeat(257))));
    }

    /// What columns keep whole is turned, scaled or drawn in perspective, not moved, in depth either: `translateZ(0)` is on
    /// many a card for its layer alone.
    #[test]
    fn a_box_moved_in_depth_is_not_turned() {
        let perspective = Map4([[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, -0.005, 1.0]]);
        for (map, turned) in [
            (None, false),
            (Some(moved(0.0, 0.0, 0.0)), false),
            (Some(moved(5.0, 6.0, 40.0)), false),
            (Some(turned_y(30.0)), true),
            (Some(turned_x(180.0)), true),
            (Some(perspective), true),
        ] {
            assert_eq!(turns(&seen(1, 200.0, map)), turned, "{map:?}");
        }
        assert!(!turns(""));
    }

    #[test]
    fn a_box_partly_behind_the_eye_has_the_bounds_chromium_gives_it() {
        // WPT css-transforms/perspective-split-by-zero-w, Chromium 152.
        let map = moved(-570.0, -495.0, 500.0).after(&turned_y(64.24)).after(&moved(0.0, 23.0, 0.0)).after(&turned_x(90.0)).about(570.0, 495.0);
        let (document, ids) = build(&[
            (None, Style::from(style(800.0, 600.0)), "4 500 400 0 299 0".into()),
            (Some(0), placed(400.0, 299.5, 1140.0, 990.0), seen(1, 0.0, Some(map))),
        ]);
        let got = drawn(&document, ids[1]);
        for (got, expected) in got.iter().zip([264.043, 259.6, 1298.716, 78.799]) {
            assert!((got - expected).abs() < 0.002, "{got} {expected}");
        }
    }

    #[test]
    fn a_perspective_reaches_the_boxes_of_its_own_children_only() {
        let near = || seen(0, 0.0, Some(moved(0.0, 0.0, 100.0)));
        let eye = || seen(0, 200.0, None);
        let at = |x, y, size| placed(x, y, size, size);
        // Its child, 100 px nearer of 200: twice as large about the middle of the eye's box.
        let (document, ids) = build(&[root(), (Some(0), at(100.0, 100.0, 200.0), eye()), (Some(1), at(50.0, 50.0, 100.0), near())]);
        assert_eq!(drawn(&document, ids[2]), [100.0, 100.0, 200.0, 200.0]);
        // Through a box no element made, and one without a box; not through one an element made, nor in another.
        for (between, expected) in [
            ((at(0.0, 0.0, 200.0), "8".to_string()), [100.0, 100.0, 200.0, 200.0]),
            ((Style { layout: crate::flex::Style { display: Display::Contents, ..Default::default() }, ..Style::default() }, String::new()), [100.0, 100.0, 200.0, 200.0]),
            ((at(0.0, 0.0, 200.0), String::new()), [150.0, 150.0, 100.0, 100.0]),
        ] {
            let mut inner = at(50.0, 50.0, 100.0);
            inner.transform = Some(Transform::IDENTITY);
            let (document, ids) = build(&[root(), (Some(0), at(100.0, 100.0, 200.0), eye()), (Some(1), between.0, between.1), (Some(2), inner, near())]);
            assert_eq!(drawn(&document, ids[3]), expected);
        }
        // Scrolled, what is in it moves under its eye.
        let mut scroller = at(100.0, 100.0, 200.0);
        (scroller.layout.overflow, scroller.layout.overflow_y) = (Overflow::Scroll, None);
        let (mut document, ids) = build(&[root(), (Some(0), scroller, eye()), (Some(1), at(50.0, 100.0, 100.0), near()), (Some(1), at(0.0, 0.0, 1000.0), String::new())]);
        document.set_scroll(ids[1], 0.0, 50.0).unwrap();
        assert_eq!(drawn(&document, ids[2]), [100.0, 100.0, 200.0, 200.0]);
    }

    #[test]
    fn the_depth_of_a_context_adds_up_until_a_flat_box() {
        let turned = |flags| seen(flags, 0.0, Some(turned_y(45.0).about(50.0, 50.0)));
        let boxes = |flags| {
            build(&[root(), (Some(0), context(placed(100.0, 100.0, 100.0, 100.0)), turned(flags)), (Some(1), placed(0.0, 0.0, 100.0, 100.0), turned(0)), (Some(2), placed(0.0, 0.0, 100.0, 50.0), String::new())])
        };
        let (document, ids) = boxes(1);
        assert_eq!(drawn(&document, ids[2]), [150.0, 100.0, 0.0, 100.0]);
        assert_eq!(drawn(&document, ids[3]), [150.0, 100.0, 0.0, 50.0]);
        let (document, ids) = boxes(0);
        assert_eq!(drawn(&document, ids[2]), [125.0, 100.0, 50.0, 100.0]);
        assert_eq!(drawn(&document, ids[3]), [125.0, 100.0, 50.0, 50.0]);
    }

    /// A card in a scene seen from 1000 px, its front and its back turned half round, both hiding their backs.
    fn card(degrees: f64) -> (UiDocument, Vec<NodeId>) {
        let half = |degrees: f64| turned_y(degrees).about(100.0, 50.0);
        build(&[
            root(),
            (Some(0), placed(100.0, 100.0, 200.0, 100.0), seen(0, 1000.0, None)),
            (Some(1), context(placed(0.0, 0.0, 200.0, 100.0)), seen(1, 0.0, Some(half(degrees)))),
            (Some(2), placed(0.0, 0.0, 200.0, 100.0), seen(2, 0.0, None)),
            (Some(2), placed(0.0, 0.0, 200.0, 100.0), seen(2, 0.0, Some(half(180.0)))),
            (Some(4), placed(0.0, 0.0, 50.0, 100.0), String::new()),
        ])
    }

    #[test]
    fn a_point_meets_the_side_of_a_card_that_is_seen() {
        let (document, ids) = card(0.0);
        assert_eq!(document.hit_test(120.0, 150.0), Some(ids[3]));
        let (document, ids) = card(180.0);
        // The back's left edge is on the left again.
        assert_eq!(document.hit_test(120.0, 150.0), Some(ids[5]));
        assert_eq!(document.hit_test(280.0, 150.0), Some(ids[4]));
        assert_eq!(document.hit_test(99.0, 150.0), Some(ids[0]));
        // From its edge none of it is there, the scene behind it is.
        let (document, ids) = card(90.0);
        assert_eq!(document.hit_test(200.0, 150.0), Some(ids[1]));
        // Partly turned, the nearer edge is taller than the box: a point above the box's top meets it.
        let (document, ids) = card(-60.0);
        let edge = drawn(&document, ids[3]);
        assert!(edge[1] < 100.0 && edge[3] > 100.0, "{edge:?}");
        let near = if document.hit_test(edge[0] + 1.0, edge[1] + 2.0) == Some(ids[3]) { edge[0] + 1.0 } else { edge[0] + edge[2] - 1.0 };
        assert_eq!(document.hit_test(near, edge[1] + 2.0), Some(ids[3]));
    }

    #[test]
    fn a_point_meets_the_nearest_box_of_a_context() {
        let at = |z: f64| seen(0, 0.0, Some(moved(0.0, 0.0, z)));
        let whole = || placed(0.0, 0.0, 100.0, 100.0);
        let hit = |first: f64, second: f64, preserves: u32| {
            let (document, ids) = build(&[root(), (Some(0), context(whole()), seen(preserves, 0.0, None)), (Some(1), whole(), at(first)), (Some(1), whole(), at(second))]);
            let hit = document.hit_test(50.0, 50.0).unwrap();
            ids.iter().position(|&id| id == hit).unwrap()
        };
        assert_eq!((hit(10.0, 5.0, 1), hit(5.0, 10.0, 1), hit(5.0, 5.0, 1)), (2, 3, 3));
        // Behind the box they are in, that one.
        assert_eq!((hit(-5.0, -10.0, 1), hit(-5.0, 1.0, 1)), (1, 3));
        // Flat, the last painted.
        assert_eq!((hit(10.0, 5.0, 0), hit(-10.0, -5.0, 0)), (3, 3));
    }

    /// Three rows of a map of points (x, y, 1): x, y and w.
    type Flat = [[f64; 3]; 3];

    fn after(a: Flat, b: Flat) -> Flat {
        std::array::from_fn(|r| std::array::from_fn(|c| (0..3).map(|k| a[r][k] * b[k][c]).sum()))
    }

    /// Each box filled, with where the display list draws its corners, as a host reads it, and the planes it is on.
    fn filled(document: &UiDocument) -> Vec<(NodeId, [f64; 4], usize)> {
        const HERE: Flat = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        // The map in force, that around the context's first plane, and how many planes are open.
        let (mut now, mut open, mut out) = ((HERE, HERE, 0), Vec::new(), Vec::new());
        for command in document.display_list().commands {
            match command {
                PaintCommand::PushTransform { matrix: [a, b, c, d, e, f], .. } => {
                    open.push(now);
                    now.0 = after(now.0, [[a, c, e], [b, d, f], [0.0, 0.0, 1.0]]);
                }
                PaintCommand::PushPlane { map: [x, y, _, w], from, inside, .. } => {
                    open.push(now);
                    let around = if inside { now.1 } else { now.0 };
                    let map = after([x, y, w], [[1.0, 0.0, -from.0], [0.0, 1.0, -from.1], [0.0, 0.0, 1.0]]);
                    now = (after(around, map), around, now.2 + 1);
                }
                PaintCommand::PopTransform { .. } => now = open.pop().unwrap(),
                PaintCommand::Fill { node, rect, .. } => {
                    let at = |x: f64, y: f64| {
                        let [x, y, w] = now.0.map(|row| row[0] * x + row[1] * y + row[2]);
                        (x / w, y / w)
                    };
                    let (right, bottom) = (rect.x + rect.width, rect.y + rect.height);
                    let corners = [at(rect.x, rect.y), at(right, rect.y), at(rect.x, bottom), at(right, bottom)];
                    let least = |of: fn(&(f64, f64)) -> f64| corners.iter().map(of).fold(f64::INFINITY, f64::min);
                    let most = |of: fn(&(f64, f64)) -> f64| corners.iter().map(of).fold(f64::NEG_INFINITY, f64::max);
                    let (left, top) = (least(|c| c.0), least(|c| c.1));
                    out.push((node, [left, top, most(|c| c.0) - left, most(|c| c.1) - top], now.2));
                }
                _ => {}
            }
        }
        assert!(open.is_empty());
        out
    }

    fn shown(document: &UiDocument, ids: &[NodeId]) -> Vec<(usize, usize)> {
        filled(document).iter().map(|&(node, _, planes)| (ids.iter().position(|&id| id == node).unwrap(), planes)).collect()
    }

    #[test]
    fn the_display_list_pushes_the_planes_that_are_seen() {
        // The side that is seen, on its plane in the card's; the other none of it, whatever is on it.
        let painted = |degrees: f64| {
            let (mut document, ids) = card(degrees);
            document.verify_commits = true;
            let list = document.display_list().commands;
            let planes = list.iter().filter_map(|command| match command {
                PaintCommand::PushPlane { node, inside, .. } => Some((ids.iter().position(|id| id == node).unwrap(), *inside)),
                _ => None,
            });
            (planes.collect::<Vec<_>>(), shown(&document, &ids))
        };
        assert_eq!(painted(0.0), (vec![(2, false), (3, true)], vec![(0, 0), (1, 0), (2, 1), (3, 2)]));
        assert_eq!(painted(180.0), (vec![(2, false), (4, true)], vec![(0, 0), (1, 0), (2, 1), (4, 2), (5, 2)]));
        // A box that hides its back and keeps the depth of those in it: they show without it.
        let half = |flags| seen(flags, 0.0, Some(turned_y(180.0).about(50.0, 50.0)));
        let whole = || placed(0.0, 0.0, 100.0, 100.0);
        let (document, ids) = build(&[root(), (Some(0), context(whole()), half(3)), (Some(1), whole(), half(2)), (Some(1), whole(), half(0)), (Some(1), whole(), String::new()), (Some(1), whole(), seen(2, 0.0, None))]);
        assert_eq!(shown(&document, &ids), [(0, 0), (2, 2), (3, 2)]);
        assert_eq!(document.hit_test(50.0, 50.0), Some(ids[3]));
    }

    /// Boxes at random in one another, some seen in depth, scrolled, or turned in their plane: the display list draws each
    /// where its box is said to be.
    #[test]
    fn boxes_are_painted_where_they_are_said_to_be() {
        let mut state = 0x5eed_u64;
        let mut random = move |below: u64| {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (state >> 33) % below
        };
        let mut deep = 0;
        for _ in 0..400 {
            let mut boxes = vec![root()];
            let mut scrollers = Vec::new();
            for at in 1..12 {
                let parent = at - 1 - random(at.min(3) as u64) as usize;
                let (width, height) = (50.0 + random(200) as f64, 50.0 + random(200) as f64);
                let mut style = placed(random(60) as f64, random(60) as f64, width, height);
                let angle = random(360) as f64;
                let map = match random(4) {
                    0 => turned_x(angle),
                    1 => turned_y(angle),
                    2 => moved(random(50) as f64, random(50) as f64, random(200) as f64 - 100.0),
                    _ => turned_x(angle).after(&moved(5.0, 7.0, random(100) as f64)).after(&turned_y(angle / 3.0)),
                };
                let mut said = String::new();
                match random(6) {
                    0 => {
                        style = context(style);
                        said = seen(1, 0.0, None);
                    }
                    1 => {
                        style = context(style);
                        said = seen(1, 0.0, Some(map.about(width / 2.0, height / 2.0)));
                    }
                    2 => said = seen(0, 300.0 + random(500) as f64, None),
                    3 => {
                        said = seen(0, 0.0, Some(map.about(width / 2.0, height / 2.0)));
                        style.transform = Some(Transform::IDENTITY);
                    }
                    4 => style.transform = Some(Transform { a: 0.8, b: 0.6, c: -0.6, d: 0.8, e: 3.0, f: 4.0, ..Transform::IDENTITY }),
                    _ => {
                        (style.layout.overflow, style.layout.overflow_y) = (Overflow::Scroll, None);
                        style.transform = (random(2) == 0).then_some(Transform { a: 1.5, d: 0.5, e: 9.0, ..Transform::IDENTITY });
                        scrollers.push(at);
                    }
                }
                if random(4) == 0 {
                    style.z_index = Some(random(3) as i32 - 1);
                }
                boxes.push((Some(parent), style, said));
            }
            let (mut document, ids) = build(&boxes);
            for at in scrollers {
                let _ = document.set_scroll(ids[at], random(40) as f64, random(40) as f64);
            }
            for (node, drawn, planes) in filled(&document) {
                let said = document.node_boxes(node).unwrap().drawn_box;
                deep += planes;
                for (drawn, said) in drawn.iter().zip([said.x, said.y, said.width, said.height]) {
                    let far = said.abs().max(1.0);
                    assert!((drawn - said).abs() / far < 1e-6 || far > 1e7, "{drawn} {said} in {boxes:?}");
                }
            }
        }
        assert!(deep > 1000, "{deep}");
    }

    /// Many planes under many boxes of many maps: what is around them is found once a paint, and once a hit test.
    #[test]
    fn many_planes_under_many_boxes_are_drawn_in_time() {
        // (Laid out by the main thread in a program: a test's thread has a quarter of its stack, and a build that is not
        // optimised takes 20 KB a level of it.)
        std::thread::Builder::new().stack_size(8 << 20).spawn(many_planes_under_many_boxes).unwrap().join().unwrap();
    }

    fn many_planes_under_many_boxes() {
        const LEVELS: usize = 100;
        const PLANES: usize = 9_000;
        let factor = " 1 0 0 0 0 1 0 0 0 0 1 0.001 0 0 0 1 0 0 0 0 0 0".repeat(250);
        let deep = |flags: u32| format!("{flags}{factor}");
        // (One map each: a batch's text is 16 MiB at most, its operations 10,000.)
        let near = format!("0{}", &factor[..factor.len() / 250]);
        let mut boxes = vec![root(), (Some(0), placed(0.0, 0.0, 400.0, 400.0), seen(0, 800.0, None))];
        boxes.extend((0..LEVELS).map(|level| (Some(level + 1), context(placed(0.0, 0.0, 400.0, 400.0)), deep(1))));
        boxes.extend((0..PLANES).map(|_| (Some(LEVELS + 1), placed(0.0, 0.0, 10.0, 10.0), near.clone())));
        let (document, ids) = build(&boxes);
        let started = std::time::Instant::now();
        let mut list = DisplayList::default();
        document.paint(&mut list);
        let planes: Vec<_> = list.commands.iter().filter_map(|c| if let PaintCommand::PushPlane { map, .. } = c { Some(map) } else { None }).collect();
        assert_eq!(planes.len(), LEVELS + PLANES);
        // (100 boxes of a quarter pixel nearer each, then a thousandth: 25.001 of the eye's 800.)
        let w = planes.last().unwrap()[3][2];
        assert!((w - (1.0 - 25.001 / 800.0)).abs() < 1e-9, "{w}");
        assert_eq!(document.hit_test(1.0, 1.0), ids.last().copied());
        assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
    }

    #[test]
    fn a_document_without_a_box_out_of_its_plane_has_no_planes() {
        // Asked to keep depth, seen by an eye, its back hidden: all in one plane.
        let mut flat = placed(10.0, 10.0, 100.0, 100.0);
        flat.transform = Some(Transform::IDENTITY);
        let (document, ids) = build(&[root(), (Some(0), context(flat), seen(1, 500.0, None)), (Some(1), flat, String::new())]);
        assert!(document.space().is_none());
        assert_eq!(drawn(&document, ids[2]), [20.0, 20.0, 100.0, 100.0]);
        let (document, _) = build(&[root(), (Some(0), flat, String::new())]);
        assert!(document.depths.is_empty() && document.space().is_none());
    }

    #[test]
    fn a_batch_sets_what_a_box_is_to_depth_and_a_refused_one_leaves_it() {
        let near = seen(0, 0.0, Some(moved(0.0, 0.0, 100.0)));
        let (mut document, ids) = build(&[root(), (Some(0), placed(100.0, 100.0, 200.0, 200.0), seen(0, 200.0, None)), (Some(1), placed(50.0, 50.0, 100.0, 100.0), String::new())]);
        document.verify_commits = true;
        assert_eq!(drawn(&document, ids[2]), [150.0, 150.0, 100.0, 100.0]);
        let revision = document.document_revision();
        set(&mut document, ids[2], &near);
        assert_eq!(document.document_revision(), revision + 1);
        assert_eq!(drawn(&document, ids[2]), [100.0, 100.0, 200.0, 200.0]);
        // Out of its parent's box, a point still finds it.
        assert_eq!(document.hit_test(105.0, 105.0), Some(ids[2]));
        set(&mut document, ids[2], &near);
        assert_eq!(document.document_revision(), revision + 1);
        let patch = Mutation::Patch { target: NodeRef::Existing(ids[2]), fields: StylePatch::default() };
        for (text, range) in [("1 2", (0, 3)), ("1", (0, 2)), ("1", (5, 1))] {
            let depths = [(0, Label { start: range.0, length: range.1 })];
            assert!(document.stage_batch_text(revision + 1, &[patch], text, &depths, None).is_err());
        }
        assert_eq!(drawn(&document, ids[2]), [100.0, 100.0, 200.0, 200.0]);
        set(&mut document, ids[2], "");
        assert_eq!(drawn(&document, ids[2]), [150.0, 150.0, 100.0, 100.0]);
        set(&mut document, ids[1], "");
        assert!(document.depths.is_empty());
    }
}
