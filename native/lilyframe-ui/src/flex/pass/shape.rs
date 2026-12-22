//! The area a float's `shape-outside` gives it (CSS Shapes 1 §3): lines beside the float come up to the shape, other
//! floats and the boxes that avoid floats keep to its margin box.
//!
//! The compiler writes the shape as a text of numbers (`shape_text` of lilyframe-compiler's `clip_path.rs`), kept with
//! the box's grid strings ([`crate::retained::grid_part::SHAPE`]): `<box> <margin> <kind> <numbers>`, all of them
//! separated by one space, a length being two numbers, its pixels and a percentage of its basis.
//!
//! - `<box>`, what the shape is measured in: `m` the margin box, `b` the border box, `p` the padding box, `c` the
//!   content box. `<margin>`: `shape-margin`, a length of the containing block's width.
//! - `k`, the box itself with the border's corners: their radii, horizontal then vertical, from the top left clockwise.
//! - `i`, inset(): its four edges, then its radii in the same way.
//! - `o`, circle(): its radius, its centre. `e`, ellipse(): its two radii, its centre. A radius of -1 % is
//!   closest-side, one of -2 % farthest-side.
//! - `p`, polygon(): its points.
//! - `r`, an image: for each of its rows of equal height, from the top, where its shape starts and ends, two parts of
//!   the box's width from 0 to 1 (a row without any starts after it ends).
//!
//! A text that is none of these is no shape. What a line is given is Blink's (152: `box_shape.cc`, `ellipse_shape.cc`,
//! `polygon_shape.cc`, `raster_shape.cc`): the ends, over the line's height, of the shape grown by its margin.

use super::frame::Frame;
use crate::flex::Edges;

/// The most points a shape has: past them it is none (a page's text is not trusted with the time of every line).
const MOST_POINTS: usize = 4096;
/// The furthest a number goes: what a style's lengths are held to.
const FURTHEST: f64 = 1e9;

/// A float's shape once it is placed, from its margin box's start and top, in the frame its container is laid out in.
#[derive(Clone, Copy, Debug)]
pub(super) enum Placed {
    /// A rectangle (left, top, right, bottom), its corners' radii from the top left clockwise.
    Rounded { rect: [f64; 4], radii: [[f64; 2]; 4] },
    Ellipse { centre: [f64; 2], radii: [f64; 2] },
    /// Points of `Shapes::points`, closed, and how far around them the shape goes.
    Polygon { start: usize, count: usize, margin: f64 },
    /// Rows of `Shapes::points` (where each starts and ends) of `height` each, from `top`.
    Rows { start: usize, count: usize, top: f64, height: f64, margin: f64 },
}

/// The shapes of the floats placed so far.
#[derive(Debug, Default)]
pub(super) struct Shapes {
    pub placed: Vec<Placed>,
    pub points: Vec<[f64; 2]>,
}

/// A float's boxes, physical: its border box's size and the edges around and in it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Boxes {
    pub width: f64,
    pub height: f64,
    pub margin: Edges,
    pub border: Edges,
    pub padding: Edges,
}

/// The numbers of a shape's text, in order.
struct Numbers<'a>(std::str::Split<'a, char>);

impl Numbers<'_> {
    fn next(&mut self) -> Option<f64> {
        let number: f64 = self.0.next()?.parse().ok()?;
        number.is_finite().then(|| number.clamp(-FURTHEST, FURTHEST))
    }

    /// A length: pixels and a percentage of `basis`.
    fn length(&mut self, basis: f64) -> Option<f64> {
        let (pixels, percent) = (self.next()?, self.next()?);
        Some((pixels + percent / 100.0 * basis).clamp(-FURTHEST, FURTHEST))
    }

    /// Eight radii of a box: the horizontal ones then the vertical ones, never negative.
    fn radii(&mut self, width: f64, height: f64) -> Option<[[f64; 2]; 4]> {
        let mut radii = [[0.0; 2]; 4];
        for (axis, basis) in [width, height].into_iter().enumerate() {
            for corner in &mut radii {
                corner[axis] = self.length(basis)?.max(0.0);
            }
        }
        Some(radii)
    }
}

/// Radii that fit their box: all made smaller together when two of a side are longer than it (CSS Backgrounds 3 §5.5).
fn fitted(mut radii: [[f64; 2]; 4], width: f64, height: f64) -> [[f64; 2]; 4] {
    let sides = [
        (radii[0][0] + radii[1][0], width),
        (radii[3][0] + radii[2][0], width),
        (radii[0][1] + radii[3][1], height),
        (radii[1][1] + radii[2][1], height),
    ];
    let part = sides
        .iter()
        .filter(|(sum, _)| *sum > 0.0)
        .fold(1.0f64, |part, (sum, side)| part.min(side / sum));
    if part < 1.0 {
        radii.iter_mut().flatten().for_each(|radius| *radius *= part);
    }
    radii
}

/// A corner's radius `out` further from the box it was given for: a box within it has less of it; around it, a small one
/// grows less than its box does, so that a square corner stays one (CSS Shapes 1 §3.1.1, CSS Backgrounds 3 §4.2).
fn moved(radius: f64, out: f64) -> f64 {
    if out <= 0.0 || radius >= out {
        return (radius + out).max(0.0);
    }
    radius + out * (1.0 + (radius / out - 1.0).powi(3))
}

impl Shapes {
    pub fn clear(&mut self) {
        self.placed.clear();
        self.points.clear();
    }

    /// Forget the shapes from the `count`th on.
    pub fn truncate(&mut self, count: usize) {
        if let Some(first) = self.placed.get(count..).and_then(|gone| {
            gone.iter().find_map(|shape| match shape {
                Placed::Polygon { start, .. } | Placed::Rows { start, .. } => Some(*start),
                _ => None,
            })
        }) {
            self.points.truncate(first);
        }
        self.placed.truncate(count);
    }

    /// Place the shape `text` describes for a float of these boxes, its containing block `basis` wide: its number, `None`
    /// for no shape. `Err` without memory.
    pub fn place(&mut self, text: &str, boxes: &Boxes, basis: f64, frame: Frame) -> Result<Option<u32>, ()> {
        let points = self.points.len();
        let Some(shape) = self.read(text, boxes, basis)? else {
            self.points.truncate(points);
            return Ok(None);
        };
        let whole = [
            (boxes.width + boxes.margin.left + boxes.margin.right).max(0.0),
            (boxes.height + boxes.margin.top + boxes.margin.bottom).max(0.0),
        ];
        let shape = self.turned(shape, whole, frame);
        self.placed.try_reserve(1).map_err(|_| ())?;
        self.placed.push(shape);
        Ok(u32::try_from(self.placed.len() - 1).ok())
    }

    /// The shape in physical terms, from the margin box's top left.
    fn read(&mut self, text: &str, boxes: &Boxes, basis: f64) -> Result<Option<Placed>, ()> {
        let mut words = text.split(' ');
        let inside = match words.next() {
            Some("m") => None,
            Some("b") => Some([Edges::default(); 2]),
            Some("p") => Some([boxes.border, Edges::default()]),
            Some("c") => Some([boxes.border, boxes.padding]),
            _ => return Ok(None),
        };
        // The box the shape is measured in.
        let (x, y, width, height) = match inside {
            None => (
                0.0,
                0.0,
                boxes.width + boxes.margin.left + boxes.margin.right,
                boxes.height + boxes.margin.top + boxes.margin.bottom,
            ),
            Some([first, second]) => (
                boxes.margin.left + first.left + second.left,
                boxes.margin.top + first.top + second.top,
                boxes.width - first.left - first.right - second.left - second.right,
                boxes.height - first.top - first.bottom - second.top - second.bottom,
            ),
        };
        let (width, height) = (width.max(0.0), height.max(0.0));
        let mut numbers = Numbers(words);
        let Some(margin) = numbers.length(basis).map(|margin| margin.max(0.0)) else {
            return Ok(None);
        };
        let kind = numbers.0.next();
        let start = self.points.len();
        // A shape of no area: the lines have all the room beside its float (Chromium 152, `Shape::IsEmpty`).
        let nothing = Placed::Rows { start, count: 0, top: 0.0, height: 1.0, margin: 0.0 };
        let rounded = |rect: [f64; 4], radii: [[f64; 2]; 4]| {
            let grown = [rect[0] - margin, rect[1] - margin, rect[2] + margin, rect[3] + margin];
            if grown[2] <= grown[0] || grown[3] <= grown[1] {
                return nothing;
            }
            Placed::Rounded {
                rect: grown,
                radii: fitted(radii, rect[2] - rect[0], rect[3] - rect[1])
                    .map(|radius| radius.map(|radius| radius + margin)),
            }
        };
        let shape = match kind {
            // (The corners are the border box's, their percentages of it, and turn with the box within or around it.)
            Some("k") => numbers.radii(boxes.width, boxes.height).map(|radii| {
                let radii = fitted(radii, boxes.width, boxes.height);
                let edges = [x, y, x + width, y + height];
                let border = [boxes.margin.left, boxes.margin.top, boxes.margin.left + boxes.width, boxes.margin.top + boxes.height];
                // How far each side is outside the border box's: the left, the top, the right, the bottom.
                let out = [border[0] - edges[0], border[1] - edges[1], edges[2] - border[2], edges[3] - border[3]];
                let sides = [[0, 1], [2, 1], [2, 3], [0, 3]];
                let radii = std::array::from_fn(|corner| std::array::from_fn(|axis| moved(radii[corner][axis], out[sides[corner][axis]])));
                rounded(edges, radii)
            }),
            Some("i") => (|| {
                let top = numbers.length(height)?;
                let right = numbers.length(width)?;
                let bottom = numbers.length(height)?;
                let left = numbers.length(width)?;
                let (w, h) = ((width - left - right).max(0.0), (height - top - bottom).max(0.0));
                let radii = numbers.radii(width, height)?;
                Some(rounded([x + left, y + top, x + left + w, y + top + h], radii))
            })(),
            Some(kind @ ("o" | "e")) => (|| {
                // (The centre comes after the radii, which it says the lengths of.)
                let words: Vec<f64> = std::iter::from_fn(|| numbers.next()).take(9).collect();
                let radii = if kind == "o" { 1 } else { 2 };
                if words.len() != 2 * radii + 4 {
                    return None;
                }
                let at = |index: usize, basis: f64| words[index] + words[index + 1] / 100.0 * basis;
                let (cx, cy) = (at(2 * radii, width), at(2 * radii + 2, height));
                let sides = [(cx.abs(), (width - cx).abs()), (cy.abs(), (height - cy).abs())];
                let near = sides.map(|(a, b)| a.min(b));
                let far = sides.map(|(a, b)| a.max(b));
                let radius = |index: usize, basis: f64, near: f64, far: f64| match words[index + 1] {
                    -1.0 => near,
                    -2.0 => far,
                    _ => at(index, basis).max(0.0),
                };
                let [rx, ry] = if kind == "o" {
                    let basis = (width * width + height * height).sqrt() / std::f64::consts::SQRT_2;
                    [radius(0, basis, near[0].min(near[1]), far[0].max(far[1])); 2]
                } else {
                    [radius(0, width, near[0], far[0]), radius(2, height, near[1], far[1])]
                };
                let radii = [rx + margin, ry + margin];
                Some(if radii[0] > 0.0 && radii[1] > 0.0 { Placed::Ellipse { centre: [x + cx, y + cy], radii } } else { nothing })
            })(),
            Some("p") => {
                while let (Some(px), Some(py)) = (numbers.length(width), numbers.length(height)) {
                    if self.points.len() - start == MOST_POINTS {
                        return Ok(None);
                    }
                    self.points.try_reserve(1).map_err(|_| ())?;
                    self.points.push([x + px, y + py]);
                }
                let count = self.points.len() - start;
                let wide = |axis: usize| self.points[start..].iter().any(|at| at[axis] != self.points[start][axis]);
                if count >= 3 && wide(0) && wide(1) {
                    Some(Placed::Polygon { start, count, margin })
                } else {
                    self.points.truncate(start);
                    Some(nothing)
                }
            }
            // (An image's: as large as the box, or of its own size from the box's top left, within the margin box.)
            Some(kind @ ("r" | "n")) => {
                let size = if kind == "r" { Some((width, height)) } else { numbers.next().zip(numbers.next()) };
                let Some((across, down)) = size.filter(|size| size.0 > 0.0 && size.1 > 0.0) else {
                    return Ok(None);
                };
                while let (Some(from), Some(to)) = (numbers.next(), numbers.next()) {
                    if self.points.len() - start == MOST_POINTS {
                        return Ok(None);
                    }
                    self.points.try_reserve(1).map_err(|_| ())?;
                    self.points.push([x + from * across, x + to * across]);
                }
                let count = self.points.len() - start;
                let step = down / count.max(1) as f64;
                let below = boxes.height + boxes.margin.top + boxes.margin.bottom - y;
                let count = count.min((below / step).ceil().max(0.0) as usize);
                (count > 0).then_some(Placed::Rows { start, count, top: y, height: step, margin })
            }
            _ => None,
        };
        // (Read to its end: a text with more in it is not one of ours.)
        Ok(shape.filter(|_| numbers.0.next().is_none()))
    }

    /// The shape in `frame`'s terms: its axes crossed in a vertical one, each turned round where the frame's starts at the
    /// other end of the margin box (`whole`, physical).
    fn turned(&mut self, shape: Placed, whole: [f64; 2], frame: Frame) -> Placed {
        if frame == Frame::HORIZONTAL {
            return shape;
        }
        let vertical = frame.is_vertical();
        let (across, down) = if vertical { (whole[1], whole[0]) } else { (whole[0], whole[1]) };
        let point = |[x, y]: [f64; 2]| {
            let (x, y) = if vertical { (y, x) } else { (x, y) };
            [
                if frame.inline_reversed() { across - x } else { x },
                if frame.block_reversed() { down - y } else { y },
            ]
        };
        match shape {
            Placed::Ellipse { centre, radii: [rx, ry] } => Placed::Ellipse {
                centre: point(centre),
                radii: if vertical { [ry, rx] } else { [rx, ry] },
            },
            Placed::Rounded { rect, radii } => {
                // Each corner goes where its point goes.
                let corners = [[rect[0], rect[1]], [rect[2], rect[1]], [rect[2], rect[3]], [rect[0], rect[3]]].map(point);
                let least = |axis: usize| corners.iter().map(|corner| corner[axis]).fold(f64::INFINITY, f64::min);
                let most = |axis: usize| corners.iter().map(|corner| corner[axis]).fold(f64::NEG_INFINITY, f64::max);
                let rect = [least(0), least(1), most(0), most(1)];
                let mut turned = [[0.0; 2]; 4];
                for (corner, radii) in corners.iter().zip(radii) {
                    let index = match (corner[0] > rect[0], corner[1] > rect[1]) {
                        (false, false) => 0,
                        (true, false) => 1,
                        (true, true) => 2,
                        (false, true) => 3,
                    };
                    turned[index] = if vertical { [radii[1], radii[0]] } else { radii };
                }
                Placed::Rounded { rect, radii: turned }
            }
            Placed::Polygon { start, count, margin } => {
                self.points[start..start + count].iter_mut().for_each(|at| *at = point(*at));
                Placed::Polygon { start, count, margin }
            }
            // An image's rows are along the lines or across them: across, each becomes a box of a polygon's room only.
            Placed::Rows { start, count, top, height, margin } if !vertical => {
                self.points[start..start + count].iter_mut().for_each(|span| {
                    if frame.inline_reversed() && span[0] <= span[1] {
                        *span = [across - span[1], across - span[0]];
                    }
                });
                Placed::Rows { start, count, top, height, margin }
            }
            Placed::Rows { start, count, top, height, margin } => self.columns(start, count, top, height, margin, point),
        }
    }

    /// An image's rows seen from lines that cross them: as many rows the other way, each from the first to the last of
    /// the image's rows that reach it.
    fn columns(&mut self, start: usize, count: usize, top: f64, height: f64, margin: f64, point: impl Fn([f64; 2]) -> [f64; 2]) -> Placed {
        let rows = &self.points[start..start + count];
        let filled = || rows.iter().filter(|span| span[0] <= span[1]);
        let least = filled().map(|span| span[0]).fold(f64::INFINITY, f64::min);
        let most = filled().map(|span| span[1]).fold(f64::NEG_INFINITY, f64::max);
        if least >= most {
            return Placed::Rows { start, count: 0, top, height, margin };
        }
        let step = (most - least) / count as f64;
        let mut turned = vec![[f64::INFINITY, f64::NEG_INFINITY]; count];
        for (index, span) in rows.iter().enumerate().filter(|(_, span)| span[0] <= span[1]) {
            let (y0, y1) = (top + index as f64 * height, top + (index + 1) as f64 * height);
            let (first, last) = (((span[0] - least) / step) as usize, ((span[1] - least) / step).ceil() as usize);
            for column in &mut turned[first.min(count)..last.min(count)] {
                *column = [column[0].min(y0), column[1].max(y1)];
            }
        }
        // (Each of its ends where the frame puts it.)
        let (first, last) = (point([least, 0.0])[1], point([most, 0.0])[1]);
        if first > last {
            turned.reverse();
        }
        for (to, span) in self.points[start..start + count].iter_mut().zip(turned) {
            *to = if span[0] <= span[1] {
                let (a, b) = (point([0.0, span[0]])[0], point([0.0, span[1]])[0]);
                [a.min(b), a.max(b)]
            } else {
                [1.0, 0.0]
            };
        }
        Placed::Rows { start, count, top: first.min(last), height: step, margin }
    }

    /// Where the shape `number` starts and ends over a band of lines (from the margin box's start and top), `None` where
    /// it is not beside it.
    pub fn reach(&self, number: u32, top: f64, bottom: f64) -> Option<(f64, f64)> {
        let mut ends: Option<(f64, f64)> = None;
        let mut add = |from: f64, to: f64| {
            ends = Some(ends.map_or((from, to), |(least, most)| (least.min(from), most.max(to))));
        };
        match *self.placed.get(number as usize)? {
            Placed::Rounded { rect: [left, y0, right, y1], radii } => {
                if !(top < y1 && bottom > y0 || top == bottom && top == y0) {
                    return None;
                }
                // The ends at a height: a corner's curve comes in from its side.
                let side = |y: f64, above: [f64; 2], below: [f64; 2]| {
                    let curve = |[rx, ry]: [f64; 2], from: f64| rx - rx * (1.0 - (from / ry).powi(2)).max(0.0).sqrt();
                    if above[1] > 0.0 && y < y0 + above[1] {
                        curve(above, y0 + above[1] - y)
                    } else if below[1] > 0.0 && y > y1 - below[1] {
                        curve(below, y - (y1 - below[1]))
                    } else {
                        0.0
                    }
                };
                // Widest between its corners: at the band's nearest place to there.
                for (sign, end, above, below) in [(1.0, left, radii[0], radii[3]), (-1.0, right, radii[1], radii[2])] {
                    let (from, to) = (y0 + above[1], (y1 - below[1]).max(y0 + above[1]));
                    let y = if bottom < from { bottom } else if top > to { top } else { from.max(top).min(to) };
                    let x = end + sign * side(y.clamp(y0, y1), above, below);
                    add(x, x);
                }
            }
            Placed::Ellipse { centre: [cx, cy], radii: [rx, ry] } => {
                if !(top < cy + ry && bottom > cy - ry || top == bottom && top == cy - ry) {
                    return None;
                }
                let y = if top > cy { top } else if bottom < cy { bottom } else { cy };
                let x = rx * (1.0 - ((y - cy) / ry).powi(2)).max(0.0).sqrt();
                add(cx - x, cx + x);
            }
            Placed::Polygon { start, count, margin } => {
                let points = &self.points[start..start + count];
                let (y0, y1) = points
                    .iter()
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(y0, y1), at| (y0.min(at[1]), y1.max(at[1])));
                if !(top < y1 + margin && bottom > y0 - margin || top == bottom && top == y0 - margin) {
                    return None;
                }
                for (index, &a) in points.iter().enumerate() {
                    let b = points[(index + 1) % count];
                    // (An edge along the lines says nothing: those it joins end where it does.)
                    if a[1] == b[1] {
                        continue;
                    }
                    if margin == 0.0 {
                        if let Some((from, to)) = clipped(a, b, top, bottom) {
                            add(from, to);
                        }
                        continue;
                    }
                    let long = (b[0] - a[0]).hypot(b[1] - a[1]);
                    if long > 0.0 {
                        let out = [(b[1] - a[1]) / long * margin, (a[0] - b[0]) / long * margin];
                        for sign in [1.0, -1.0] {
                            let off = |at: [f64; 2]| [at[0] + sign * out[0], at[1] + sign * out[1]];
                            if let Some((from, to)) = clipped(off(a), off(b), top, bottom) {
                                add(from, to);
                            }
                        }
                    }
                    if let Some(x) = around(a[1], margin, top, bottom) {
                        add(a[0] - x, a[0] + x);
                    }
                }
            }
            Placed::Rows { start, count, top: first, height, margin } => {
                let row = |y: f64| ((y - first) / height).clamp(0.0, count as f64);
                let from = row(top - margin).floor() as usize;
                let to = (row(bottom + margin).ceil() as usize).max(from + 1).min(count);
                for (index, span) in self.points[start..start + count].iter().enumerate().take(to).skip(from) {
                    let (y0, y1) = (first + index as f64 * height, first + (index + 1) as f64 * height);
                    if span[0] > span[1] || top >= y1 + margin || bottom <= y0 - margin {
                        continue;
                    }
                    // (As far across as its nearest height to the band leaves of the margin.)
                    let away = (y0 - bottom).max(top - y1).max(0.0);
                    let x = (margin * margin - away * away).max(0.0).sqrt();
                    add(span[0] - x, span[1] + x);
                }
            }
        }
        ends
    }
}

/// The ends of a segment's part within a band, `None` outside it or where it only touches it.
fn clipped(a: [f64; 2], b: [f64; 2], top: f64, bottom: f64) -> Option<(f64, f64)> {
    let (a, b) = if a[1] <= b[1] { (a, b) } else { (b, a) };
    if b[1] <= top || a[1] > bottom || a[1] == bottom && bottom > top {
        return None;
    }
    let at = |y: f64| {
        let part = ((y - a[1]) / (b[1] - a[1])).clamp(0.0, 1.0);
        a[0] + part * (b[0] - a[0])
    };
    let (from, to) = (at(top), at(bottom));
    Some((from.min(to), from.max(to)))
}

/// Half the width of a circle of radius `radius` at height `y` within a band, `None` outside it.
fn around(y: f64, radius: f64, top: f64, bottom: f64) -> Option<f64> {
    let away = (top - y).max(y - bottom).max(0.0);
    (away <= radius).then(|| (radius * radius - away * away).max(0.0).sqrt())
}

#[cfg(test)]
mod tests {
    use super::super::frame::Frame;
    use super::*;
    use crate::flex::WritingMode;

    /// A float of 100 by 60 with a margin of 10, a border of 5 and a padding of 5.
    fn boxes() -> Boxes {
        Boxes { width: 100.0, height: 60.0, margin: Edges::all(10.0), border: Edges::all(5.0), padding: Edges::all(5.0) }
    }

    fn ends(text: &str, frame: Frame, top: f64, bottom: f64) -> Option<(f64, f64)> {
        let mut shapes = Shapes::default();
        let shape = shapes.place(text, &boxes(), 200.0, frame).unwrap()?;
        shapes.reach(shape, top, bottom).map(|(from, to)| ((from * 1000.0).round() / 1000.0, (to * 1000.0).round() / 1000.0))
    }

    /// Each box is where it is in the margin box, without corners as with some.
    #[test]
    fn a_box_is_a_shape() {
        let square = "0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0";
        let at = |within: &str, top, bottom| ends(&format!("{within} 0 0 k {square}"), Frame::HORIZONTAL, top, bottom);
        assert_eq!(at("m", 0.0, 1.0), Some((0.0, 120.0)));
        assert_eq!(at("b", 20.0, 30.0), Some((10.0, 110.0)));
        assert_eq!(at("p", 20.0, 30.0), Some((15.0, 105.0)));
        assert_eq!(at("c", 20.0, 30.0), Some((20.0, 100.0)));
        assert_eq!((at("c", 0.0, 20.0), at("c", 60.0, 80.0)), (None, None), "above it and below it, a line has all the room");
        // Corners of 20: a line at the top comes 20 in, one that reaches where they end none.
        let round = "b 0 0 k 20 0 20 0 20 0 20 0 20 0 20 0 20 0 20 0";
        assert_eq!(ends(round, Frame::HORIZONTAL, 10.0, 10.0), Some((30.0, 90.0)));
        assert_eq!(ends(round, Frame::HORIZONTAL, 0.0, 18.0), Some((14.0, 106.0)), "20 - √(20² - 12²)");
        assert_eq!(ends(round, Frame::HORIZONTAL, 0.0, 40.0), Some((10.0, 110.0)));
        // The corners of the boxes within it are its own less what is between them, around it they grow.
        let round = "0 0 k 20 0 20 0 20 0 20 0 20 0 20 0 20 0 20 0";
        assert_eq!(ends(&format!("c {round}"), Frame::HORIZONTAL, 20.0, 20.0), Some((30.0, 90.0)));
        assert_eq!(ends(&format!("m {round}"), Frame::HORIZONTAL, 0.0, 0.0), Some((30.0, 90.0)));
        assert_eq!((moved(0.0, 10.0), moved(5.0, 10.0), moved(5.0, -10.0)), (0.0, 13.75, 0.0));
        // Its margin goes around it, its corners with it, and stays a length of the containing block.
        assert_eq!(ends(&format!("b 0 5 k {square}"), Frame::HORIZONTAL, 40.0, 41.0), Some((0.0, 120.0)));
    }

    #[test]
    fn a_circle_an_ellipse_and_an_inset() {
        // circle(20px at 50% 50%) of the border box: its centre at 60, 40 in the margin box.
        let circle = "b 0 0 o 20 0 0 50 0 50";
        assert_eq!(ends(circle, Frame::HORIZONTAL, 30.0, 50.0), Some((40.0, 80.0)));
        assert_eq!(ends(circle, Frame::HORIZONTAL, 0.0, 28.0), Some((44.0, 76.0)));
        assert_eq!(ends(circle, Frame::HORIZONTAL, 52.0, 90.0), Some((44.0, 76.0)));
        assert_eq!(ends(circle, Frame::HORIZONTAL, 60.0, 90.0), None);
        assert_eq!(ends("b 0 0 o 0 -1 0 50 0 50", Frame::HORIZONTAL, 40.0, 40.0), Some((30.0, 90.0)), "closest-side");
        assert_eq!(ends("b 0 0 o 0 0 0 50 0 50", Frame::HORIZONTAL, 40.0, 40.0), None, "nothing");
        assert_eq!(ends("b 0 0 e 0 -2 10 0 0 50 0 50", Frame::HORIZONTAL, 40.0, 40.0), Some((10.0, 110.0)));
        let inset = "b 0 0 i 0 10 0 10 0 10 0 10 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0";
        assert_eq!(ends(inset, Frame::HORIZONTAL, 0.0, 90.0), Some((20.0, 100.0)));
        assert_eq!(ends(inset, Frame::HORIZONTAL, 0.0, 16.0), None);
    }

    /// A triangle: its slope at a line's far edge; with a margin, the circle around its point.
    #[test]
    fn a_polygon_is_its_ends_over_the_line() {
        let triangle = "p 0 0 0 0 100 0 0 0 0 0 0 100";
        let at = |margin: &str, top, bottom| ends(&format!("b {margin} 0 {triangle}"), Frame::HORIZONTAL, top, bottom);
        assert_eq!(at("0", 10.0, 20.0), Some((10.0, 110.0)));
        assert_eq!(at("0", 40.0, 50.0), Some((10.0, 60.0)));
        assert_eq!(at("0", 70.0, 90.0), None);
        assert_eq!(at("5", 0.0, 5.0), None, "it touches the line's bottom only");
        let (from, to) = at("5", 40.0, 40.0).unwrap();
        assert!(from == 5.0 && to > 60.0 + 5.0, "{from} {to}");
        assert_eq!(ends("b 0 0 p 0 0 0 0", Frame::HORIZONTAL, 10.0, 20.0), None, "a point is no shape");
    }

    /// An image's rows: those the line is beside, their margin round them.
    #[test]
    fn an_image_is_its_rows() {
        // Three rows of 20 in the border box: the left half, nothing, the right half.
        let rows = |margin: &str| format!("b {margin} 0 r 0 0.5 1 0 0.5 1");
        assert_eq!(ends(&rows("0"), Frame::HORIZONTAL, 10.0, 30.0), Some((10.0, 60.0)));
        assert_eq!(ends(&rows("0"), Frame::HORIZONTAL, 30.0, 50.0), None);
        assert_eq!(ends(&rows("0"), Frame::HORIZONTAL, 0.0, 90.0), Some((10.0, 110.0)));
        assert_eq!(ends(&rows("5"), Frame::HORIZONTAL, 33.0, 44.0), Some((6.0, 64.0)), "3 below the first row: 4 of the 5");
        // Of its own size, 40 by 30, from the content box's top left; cut where the margin box ends.
        let sized = "c 0 0 n 40 30 0 0.5 1 0 0.5 1";
        assert_eq!(ends(sized, Frame::HORIZONTAL, 0.0, 25.0), Some((20.0, 40.0)));
        assert_eq!(ends(sized, Frame::HORIZONTAL, 40.0, 60.0), Some((40.0, 60.0)));
        assert_eq!(ends(sized, Frame::HORIZONTAL, 50.0, 60.0), None);
        assert_eq!(ends("c 0 0 n 40 300 0 1 0 1 0 1", Frame::HORIZONTAL, 70.0, 80.0), Some((20.0, 60.0)));
        assert_eq!(ends("c 0 0 n 40 300 1 0 0 1 0 1", Frame::HORIZONTAL, 0.0, 80.0), None);
        for text in ["c 0 0 n 0 30 0 1", "c 0 0 n 40", "c 0 0 n 40 30", "c 0 0 n 40 30 0"] {
            assert_eq!(ends(text, Frame::HORIZONTAL, 0.0, 80.0), None, "{text}");
        }
    }

    /// In a frame that starts at another corner, the shape is where its float shows it.
    #[test]
    fn a_shape_turns_with_the_lines() {
        let rtl = Frame { rtl: true, ..Frame::HORIZONTAL };
        // A quarter of the border box, its left and top.
        let corner = "b 0 0 p 0 0 0 0 0 50 0 0 0 50 0 50 0 0 0 50";
        assert_eq!(ends(corner, Frame::HORIZONTAL, 10.0, 40.0), Some((10.0, 60.0)));
        assert_eq!(ends(corner, rtl, 10.0, 40.0), Some((60.0, 110.0)));
        let vertical = |mode| Frame { mode, rtl: false };
        // Lines from top to bottom, the first at the left, then at the right.
        assert_eq!(ends(corner, vertical(WritingMode::VerticalLr), 10.0, 60.0), Some((10.0, 40.0)));
        assert_eq!(ends(corner, vertical(WritingMode::VerticalLr), 60.0, 110.0), None);
        assert_eq!(ends(corner, vertical(WritingMode::VerticalRl), 60.0, 110.0), Some((10.0, 40.0)));
        assert_eq!(ends(corner, vertical(WritingMode::VerticalRl), 10.0, 60.0), None);
        // An image's rows are columns there: the left half is in the first row only.
        let rows = "b 0 0 r 0 0.5 0 0 0.5 1";
        assert_eq!(ends(rows, vertical(WritingMode::VerticalLr), 20.0, 40.0), Some((10.0, 30.0)));
        assert_eq!(ends(rows, vertical(WritingMode::VerticalRl), 20.0, 40.0), Some((50.0, 70.0)));
    }

    /// What is not a shape's text is no shape, and leaves nothing behind.
    #[test]
    fn a_text_that_is_no_shape() {
        let mut shapes = Shapes::default();
        let many = format!("b 0 0 p{}", " 1 0 2 0".repeat(MOST_POINTS + 1));
        for text in ["", "x 0 0 k", "b", "b 0 0", "b 0 0 q 1", "b 0 0 k 1 2", "b 0 0 o 1 0", "b 0 0 o 1 0 0 50 0 50 9", "b nan 0 o 1 0 0 50 0 50", many.as_str()] {
            assert_eq!(shapes.place(text, &boxes(), 200.0, Frame::HORIZONTAL), Ok(None), "{:.20}", text);
            assert!(shapes.points.is_empty() && shapes.placed.is_empty(), "{:.20}", text);
        }
        let first = shapes.place("b 0 0 p 0 0 0 0 5 0 0 0 0 0 5 0", &boxes(), 200.0, Frame::HORIZONTAL).unwrap();
        assert_eq!((first, shapes.points.len()), (Some(0), 3));
        shapes.place("b 0 0 o 9 0 0 50 0 50", &boxes(), 200.0, Frame::HORIZONTAL).unwrap();
        shapes.place("b 0 0 p 0 0 0 0 5 0 0 0 0 0 5 0", &boxes(), 200.0, Frame::HORIZONTAL).unwrap();
        shapes.truncate(1);
        assert_eq!((shapes.placed.len(), shapes.points.len()), (1, 3));
    }
}
