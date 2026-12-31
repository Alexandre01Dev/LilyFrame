//! A picture of plain shapes, in the parts a graphics card draws at once: the squares of it that are one colour, and the
//! pixels of those a shape's edge crosses.
//!
//! A veil that crosses the window, a wave behind a page: a few paths in opaque colours, as large as the window, moved by a
//! script at each frame. Drawn whole, four million pixels were filled, looked at for their edges and sent again for each
//! picture, 16 to 28 ms, though all of it but its outline is flat. A square of `SIDE` pixels no edge comes near is inside a
//! shape or out of it, whole: told once. The others are drawn here as `Raster::rows` and `Canvas::paint` draw them, with the
//! same samples, the same sums and the same mixing: the same pixels to the bit, for a picture shown pixel for pixel.

use std::ops::Range;

use super::{bands, blend, conditions_hold, get, ids, is_container, is_unrendered, load, number, placed, properties, round_even, rules, shape, solid, v2, Context, Element, Paint, M, SAMPLES, V2};

/// The pixels of a square's side, and of a small one's.
pub const SIDE: usize = 64;
const SMALL: usize = 16;
/// The pixels side by side in `Parts::pixels`.
const WIDTH: usize = 1024;
/// The least pixels of a picture worth parting.
const LEAST: u64 = 512 * 512;
/// The most shapes, points of their outlines, and shapes' samples of a row.
const SHAPES: usize = 64;
const POINTS: usize = 1 << 16;

/// A picture in parts (`parts`).
pub struct Parts {
    /// One colour each (RGBA, opaque): where they are in the picture, `[x, y, width, height]`.
    pub flat: Vec<([u32; 4], u32)>,
    /// The squares crossed by an edge: where they are in the picture, and in `pixels` (its left and its top).
    pub crossed: Vec<([u32; 4], [u32; 2])>,
    /// Their pixels, straight RGBA, `width` by `height`.
    pub pixels: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// One fill: its outline in the picture's pixels.
struct Plain {
    contours: Vec<Vec<V2>>,
    even_odd: bool,
    rgba: u32,
}

/// A square: the colour under what is still to be drawn on it, the first shape that is, and whether one is.
#[derive(Clone, Copy, Default)]
struct Square {
    under: Option<u32>,
    from: usize,
    crossed: bool,
}

/// The parts of `svg` drawn `width` by `height` pixels in a viewport (`render_in`), when it is made of plain shapes and
/// nothing else, and is mostly flat; None otherwise: it is drawn whole.
pub fn parts(svg: &str, width: u32, height: u32, viewport_width: f64, viewport_height: f64) -> Option<Parts> {
    if u64::from(width) * u64::from(height) < LEAST || width > 8192 || height > 8192 {
        return None;
    }
    // (Told by its text: most pictures name one of these.)
    if ["url(", "<text", "<use", "<image", "<foreignObject", "filter", "mask", "<switch"].iter().any(|word| svg.contains(word)) {
        return None;
    }
    let drawing = bands::Drawing { root: load(svg)?, width, height, viewport_width, viewport_height, area: None, serial: bands::serial() };
    let shapes = shapes(&drawing)?;
    parted(&shapes, width as usize, height as usize)
}

/// The plain shapes of a drawing, in their order; None when it holds anything else.
fn shapes(drawing: &bands::Drawing) -> Option<Vec<Plain>> {
    let root = &*drawing.root;
    // (Form controls' and dates' icons have a raster of their own.)
    if root.attr("data-lily-msaa").is_some() || root.attr("data-lily-stroke").is_some() || std::env::var("LF_SVG_MSAA").is_ok_and(|v| v == "0") {
        return None;
    }
    let (view, units) = placed(drawing)?;
    let (rules, ids) = (rules(root), ids(root));
    let size = (drawing.width as usize, drawing.height as usize);
    let context = Context::new(root, &rules, &ids, size, 0..size.1, drawing.serial);
    let (mut all, mut points) = (Vec::new(), 0);
    collect(&context, root, &Paint::initial(), &view, v2(units.0 as f32, units.1 as f32), 0, &mut all, &mut points).then_some(all)
}

/// The shapes of `e` and of what it holds added to `out`, as `Context::draw` comes to them; false when one is not plain.
#[allow(clippy::too_many_arguments)]
fn collect(context: &Context, e: &Element, inherited: &Paint, transform: &M, viewport: V2, depth: u32, out: &mut Vec<Plain>, points: &mut usize) -> bool {
    let name = e.name.as_str();
    if is_unrendered(name) {
        return true;
    }
    let root = std::ptr::eq(e, context.root);
    if depth > 16 || name == "switch" || name == "svg" && !root || !conditions_hold(e) {
        return false;
    }
    let p = properties(e, context.rules);
    if get(&p, "display") == Some("none") {
        return true;
    }
    if ["clip-path", "mask", "filter", "mix-blend-mode"].iter().any(|name| get(&p, name).is_some_and(|v| !matches!(v.trim(), "none" | "normal"))) {
        return false;
    }
    let paint = inherited.with(&p);
    let mut boxed = false;
    let own = context.own_transform(e, &p, paint.font_size, viewport, || {
        boxed = true;
        None
    });
    if boxed || number(get(&p, "opacity")).unwrap_or(1.0) != 1.0 {
        return false;
    }
    let local = own.map_or(*transform, |own| own.then(transform));
    if is_container(name) {
        return e.children.iter().all(|child| collect(context, child, &paint, &local, viewport, depth + 1, out, points));
    }
    // (A rect, a circle and an ellipse have a coverage of their own, `Canvas::analytic`.)
    if !matches!(name, "path" | "polygon" | "polyline") {
        return false;
    }
    if !paint.visible {
        return true;
    }
    let strokes = paint.stroke_width > 0.0 && !matches!(paint.stroke.trim(), "none" | "transparent" | "");
    if strokes || paint.markers.iter().any(Option::is_some) || paint.fill.trim().starts_with("context-") {
        return false;
    }
    let Some(rgba) = solid(&paint.fill, &paint.color) else { return true };
    if rgba & 0xFF != 0xFF || paint.fill_opacity != 1.0 || paint.opacity != 1.0 {
        return false;
    }
    let Some(shape) = shape(e, &p, viewport, local.stretch()) else { return true };
    let contours: Vec<Vec<V2>> = shape.iter().map(|(points, _)| points.iter().map(|&p| local.apply(p)).collect::<Vec<V2>>()).filter(|c| c.len() >= 3).collect();
    if contours.is_empty() {
        return true;
    }
    *points += contours.iter().map(Vec::len).sum::<usize>();
    if out.len() >= SHAPES || *points > POINTS || contours.iter().flatten().any(|p| !p.x.is_finite() || !p.y.is_finite()) {
        return false;
    }
    out.push(Plain { contours, even_odd: paint.even_odd, rgba });
    true
}

/// Each side of a shape, in its direction.
fn sides(shape: &Plain) -> impl Iterator<Item = (V2, V2)> + '_ {
    shape.contours.iter().flat_map(|c| c.iter().zip(c.iter().skip(1).chain(c.first()))).map(|(a, b)| (*a, *b))
}

/// Those a line across may cross: a level one is crossed by none, though the shape ends there too.
fn edges(shape: &Plain) -> impl Iterator<Item = (V2, V2)> + '_ {
    sides(shape).filter(|(a, b)| a.y != b.y)
}

/// Where a shape's edges cross the line `y`, left to right, with their direction (`Raster::rows`).
fn cross(near: &[(V2, V2)], y: f32, crossings: &mut Vec<(f32, i32)>) {
    crossings.clear();
    for (a, c) in near {
        let direction = if a.y <= y && c.y > y {
            1
        } else if c.y <= y && a.y > y {
            -1
        } else {
            0
        };
        if direction != 0 {
            crossings.push((a.x + (c.x - a.x) * (y - a.y) / (c.y - a.y), direction));
        }
    }
    crossings.sort_by(|p, q| p.0.total_cmp(&q.0));
}

/// The spans of `crossings` inside the shape.
fn inside(crossings: &[(f32, i32)], even_odd: bool) -> impl Iterator<Item = (f32, f32)> + '_ {
    let mut winding = 0;
    crossings.windows(2).enumerate().filter_map(move |(i, pair)| {
        winding += pair[0].1;
        (if even_odd { (i + 1) % 2 == 1 } else { winding != 0 }).then_some((pair[0].0, pair[1].0))
    })
}

/// The squares of a picture, `side` pixels a side.
struct Grid {
    side: usize,
    across: usize,
    down: usize,
    squares: Vec<Square>,
    /// Those each shape's edges come within a pixel of.
    touched: Vec<Vec<bool>>,
    crossed: usize,
}

impl Grid {
    fn new(shapes: &[Plain], width: usize, height: usize, side: usize) -> Grid {
        let (across, down) = (width.div_ceil(side), height.div_ceil(side));
        let mut squares = vec![Square::default(); across * down];
        let mut touched = vec![vec![false; across * down]; shapes.len()];
        let (mut near, mut crossings, mut spans) = (Vec::new(), Vec::new(), Vec::new());
        for (s, shape) in shapes.iter().enumerate() {
            let touched = &mut touched[s];
            for (a, c) in sides(shape) {
                let (top, bottom) = (a.y.min(c.y) - 1.0, a.y.max(c.y) + 1.0);
                if bottom < 0.0 || top >= height as f32 {
                    continue;
                }
                let rows = top.max(0.0) as usize / side..=(bottom as usize).min(height - 1) / side;
                for row in rows {
                    // The part of the edge beside this row of squares.
                    let (y0, y1) = ((row * side) as f32 - 1.0, ((row + 1) * side) as f32 + 1.0);
                    let at = |y: f32| a.x + (c.x - a.x) * ((y - a.y) / (c.y - a.y)).clamp(0.0, 1.0);
                    let (p, q) = if a.y == c.y { (a.x, c.x) } else { (at(y0), at(y1)) };
                    let (left, right) = (p.min(q) - 1.0, p.max(q) + 1.0);
                    if right < 0.0 || left >= width as f32 {
                        continue;
                    }
                    let columns = left.max(0.0) as usize / side..=(right as usize).min(width - 1) / side;
                    touched[row * across + columns.start()..=row * across + columns.end()].fill(true);
                }
            }
            for row in 0..down {
                // (Any line across the row tells of the squares no edge comes near.)
                let y = ((row * side + (side / 2).min((height - row * side) / 2)) as f32) + 0.5;
                near.clear();
                near.extend(edges(shape).filter(|(a, c)| a.y.min(c.y) <= y && a.y.max(c.y) > y));
                cross(&near, y, &mut crossings);
                spans.clear();
                spans.extend(inside(&crossings, shape.even_odd));
                let mut span = 0;
                for column in 0..across {
                    let at = row * across + column;
                    if touched[at] {
                        squares[at].crossed = true;
                        continue;
                    }
                    let x = (column * side + (side / 2).min((width - column * side) / 2)) as f32 + 0.5;
                    while spans.get(span).is_some_and(|&(_, x1)| x1 <= x) {
                        span += 1;
                    }
                    if spans.get(span).is_some_and(|&(x0, _)| x0 <= x) {
                        squares[at] = Square { under: Some(shape.rgba), from: s + 1, crossed: false };
                    }
                }
            }
        }
        let crossed = squares.iter().filter(|square| square.crossed).count();
        Grid { side, across, down, squares, touched, crossed }
    }
}

fn parted(shapes: &[Plain], width: usize, height: usize) -> Option<Parts> {
    let mut grid = Grid::new(shapes, width, height, SIDE);
    // (Mostly outline, a texture as large as the picture would be made of it: less of it is in small squares. Only then: to
    // find sixteen times as many costs a wave more than the pixels it saves.)
    if grid.crossed * 2 > grid.squares.len() {
        grid = Grid::new(shapes, width, height, SMALL);
        if grid.crossed * 2 > grid.squares.len() {
            return None;
        }
    }
    let Grid { side, across, down, ref squares, ref touched, .. } = grid;
    let crossed: Vec<usize> = (0..squares.len()).filter(|&i| squares[i].crossed).collect();
    let place = |i: usize| {
        let (x, y) = (i % across * side, i / across * side);
        [x, y, side.min(width - x), side.min(height - y)].map(|v| v as u32)
    };
    let abreast = WIDTH / side;
    let rows = crossed.len().div_ceil(abreast);
    let mut pixels = vec![0u8; WIDTH * rows * side * 4];
    // The pixels of a row of the `n`th crossed square.
    let line = |n: usize, y: usize, w: usize| {
        let start = (n / abreast * side + y) * WIDTH + n % abreast * side;
        start..start + w
    };
    // Where a square's pixels are, by its place.
    let mut cell = vec![usize::MAX; squares.len()];
    for (n, &i) in crossed.iter().enumerate() {
        cell[i] = n;
        if let Some(rgba) = squares[i].under {
            let [r, g, b, _] = rgba.to_be_bytes();
            let [_, _, w, h] = place(i);
            for y in 0..h as usize {
                pixels.as_chunks_mut::<4>().0[line(n, y, w as usize)].fill([r, g, b, 255]);
            }
        }
    }
    let (mut near, mut before, mut crossings) = (Vec::new(), Vec::new(), Vec::new());
    // The samples of a row's pixels the shape covers, in the squares it is drawn in.
    let mut covered = vec![0u8; width];
    let mut here = vec![false; across];
    for (s, shape) in shapes.iter().enumerate() {
        let all: Vec<(V2, V2)> = edges(shape).collect();
        for row in 0..down {
            let mine: Vec<usize> = (row * across..(row + 1) * across).filter(|&i| squares[i].crossed && squares[i].from <= s && touched[s][i]).collect();
            // (A square an earlier shape's edge crosses and this one covers whole has this one's colour under it.)
            if mine.is_empty() {
                continue;
            }
            here.fill(false);
            mine.iter().for_each(|&i| here[i % across] = true);
            let (top, bottom) = (row * side, ((row + 1) * side).min(height));
            let reaches = |(a, c): &(V2, V2)| a.y.max(c.y).floor() >= top as f32 && a.y.min(c.y).floor().max(0.0) < bottom as f32;
            let beside: Vec<(V2, V2)> = all.iter().filter(|e| reaches(e)).copied().collect();
            // Whether the row before was between the same upright sides, whole: this one is as covered as it was.
            let mut upright = false;
            for y in top..bottom {
                std::mem::swap(&mut near, &mut before);
                near.clear();
                near.extend(beside.iter().filter(|(a, c)| a.y.min(c.y).floor() <= y as f32 && a.y.max(c.y).floor() >= y as f32));
                let was = std::mem::replace(&mut upright, near.iter().all(|(a, c)| a.x == c.x && a.y.min(c.y) <= y as f32 && a.y.max(c.y) >= (y + 1) as f32));
                let again = upright && was && near.len() == before.len() && near.iter().zip(&before).all(|(n, b)| n.0.x == b.0.x && n.0.y == b.0.y && n.1.y == b.1.y);
                if !again {
                    mine.iter().for_each(|&i| covered[place(i)[0] as usize..][..place(i)[2] as usize].fill(0));
                }
                for sample in SAMPLES.iter().filter(|_| !again) {
                    cross(&near, y as f32 + 0.5 + sample.1, &mut crossings);
                    let offset = 0.5 + sample.0;
                    let pixel = |x: f32| ((x - offset).ceil() as i64).clamp(0, width as i64) as usize;
                    for (x0, x1) in inside(&crossings, shape.even_odd) {
                        let (from, to) = (pixel(x0), pixel(x1));
                        if from >= to {
                            continue;
                        }
                        for column in (from / side..=(to - 1) / side).filter(|&c| here[c]) {
                            let within = from.max(column * side)..to.min((column + 1) * side);
                            covered[within].iter_mut().for_each(|c| *c += 1);
                        }
                    }
                }
                for &i in &mine {
                    let [left, _, w, _] = place(i).map(|v| v as usize);
                    paint(&mut pixels.as_chunks_mut::<4>().0[line(cell[i], y - top, w)], &covered[left..left + w], shape.rgba);
                }
            }
            mine.iter().for_each(|&i| covered[place(i)[0] as usize..][..place(i)[2] as usize].fill(0));
        }
    }
    let flat = flats(squares, across, &place);
    // (Neighbours in the picture that are neighbours in the texture are one.)
    let mut joined: Vec<([u32; 4], [u32; 2])> = Vec::with_capacity(crossed.len());
    for (n, &i) in crossed.iter().enumerate() {
        let ([x, y, w, h], from) = (place(i), [(n % abreast * side) as u32, (n / abreast * side) as u32]);
        match joined.last_mut() {
            Some((last, start)) if last[1] == y && last[0] + last[2] == x && start[1] == from[1] => last[2] += w,
            _ => joined.push(([x, y, w, h], from)),
        }
    }
    Some(Parts { flat, crossed: joined, pixels, width: WIDTH as u32, height: (rows * side) as u32 })
}

/// A colour over a row's pixels, each covered by so many of the four samples (`Canvas::paint`).
fn paint(pixels: &mut [[u8; 4]], covered: &[u8], rgba: u32) {
    let [r, g, b, _] = rgba.to_be_bytes();
    for (px, &samples) in pixels.iter_mut().zip(covered) {
        match samples {
            0 => {}
            4.. => *px = [r, g, b, 255],
            _ => {
                let source = f64::from(samples) * 0.25;
                if px[3] == 0 {
                    *px = [r, g, b, round_even(source * 255.0) as u8];
                } else {
                    blend(px, f64::from(r), f64::from(g), f64::from(b), source);
                }
            }
        }
    }
}

/// The squares of one colour, joined: along a row, then with the same of the row above.
fn flats(squares: &[Square], across: usize, place: &dyn Fn(usize) -> [u32; 4]) -> Vec<([u32; 4], u32)> {
    let mut out: Vec<([u32; 4], u32)> = Vec::new();
    // (Those of the row above, which may grow.)
    let mut above = 0..0;
    for row in 0..squares.len() / across {
        let first = out.len();
        let mut column = 0;
        while column < across {
            let square = |c: usize| Some(&squares[row * across + c]).filter(|s| !s.crossed).and_then(|s| s.under);
            let Some(rgba) = square(column) else {
                column += 1;
                continue;
            };
            let end = (column + 1..across).find(|&c| square(c) != Some(rgba)).unwrap_or(across);
            let ([x, y, _, h], [last, _, w, _]) = (place(row * across + column), place(row * across + end - 1));
            out.push(([x, y, last + w - x, h], rgba));
            column = end;
        }
        for i in (first..out.len()).rev() {
            let ([x, _, w, h], rgba) = out[i];
            if let Some(over) = above.clone().find(|&k| out[k].0[0] == x && out[k].0[2] == w && out[k].1 == rgba) {
                out[over].0[3] += h;
                // (It is a part of the row below too, from now on.)
                let grown = out[over];
                out[i] = grown;
                out[over].0[3] = 0;
            }
        }
        above = first..out.len();
    }
    out.retain(|(r, _)| r[3] > 0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render_in;

    /// The picture its parts make.
    fn whole(parts: &Parts, width: usize, height: usize) -> Vec<u8> {
        let mut out = vec![0u8; width * height * 4];
        let mut told = vec![false; width * height];
        for &([x, y, w, h], rgba) in &parts.flat {
            for (px, row) in (y..y + h).flat_map(|row| (x..x + w).map(move |px| (px as usize, row as usize))) {
                assert!(!std::mem::replace(&mut told[row * width + px], true), "{px}, {row} twice");
                out[(row * width + px) * 4..][..4].copy_from_slice(&rgba.to_be_bytes());
            }
        }
        for &([x, y, w, h], [left, top]) in &parts.crossed {
            for (dx, dy) in (0..h).flat_map(|dy| (0..w).map(move |dx| (dx, dy))) {
                let (to, from) = (((y + dy) as usize * width + (x + dx) as usize), ((top + dy) * parts.width + left + dx) as usize);
                assert!(!std::mem::replace(&mut told[to], true), "{}, {} twice", x + dx, y + dy);
                out[to * 4..][..4].copy_from_slice(&parts.pixels[from * 4..][..4]);
            }
        }
        out
    }

    fn same(svg: &str, width: u32, height: u32) -> Option<usize> {
        let (vw, vh) = (f64::from(width) / 2.0, f64::from(height) / 2.0);
        let parts = parts(svg, width, height, vw, vh)?;
        let (ours, theirs) = (whole(&parts, width as usize, height as usize), render_in(svg, width, height, vw, vh).unwrap());
        // (A clear pixel has no colour to compare: `bleed` gives it its neighbours'.)
        let far = ours.chunks_exact(4).zip(theirs.chunks_exact(4)).position(|(a, b)| a[3] != b[3] || a[3] != 0 && a != b);
        if let Some(at) = far {
            let (x, y) = (at % width as usize, at / width as usize);
            panic!("{x}, {y}: {:?}, not {:?} in {svg}", &ours[at * 4..][..4], &theirs[at * 4..][..4]);
        }
        Some(parts.crossed.len())
    }

    fn svg(inner: &str) -> String {
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg">{inner}</svg>"#)
    }

    /// A disc that grows, a page that opens, blinds, blocks and a wave, one sheet over another: each as the whole raster has
    /// it, pixel for pixel, at sizes that end in the middle of a square.
    #[test]
    fn the_parts_make_the_picture_drawn_whole() {
        let mut parted = 0;
        for (width, height) in [(1280u32, 800u32), (1001, 643), (2560, 1600)] {
            let (w, h) = (f64::from(width) / 2.0, f64::from(height) / 2.0);
            for step in 0..7 {
                let k = f64::from(step) / 6.0;
                let r = 9.0 + (w + h) * k * k;
                let disc = format!("M{:.1},{:.1}a{r:.1},{r:.1} 0 1 0 {:.1},0a{r:.1},{r:.1} 0 1 0 {:.1},0Z", w * 0.4 - r, h * 0.3, 2.0 * r, -2.0 * r);
                let sheet = |late: f64| {
                    let top = h * (1.12 - 1.24 * k) + late;
                    let edge: String = (0..13).map(|i| format!("L{:.1},{:.1}", w * f64::from(i) / 12.0, top + h * 0.055 * (f64::from(i) * 0.43 + k * 5.0 + late).sin())).collect();
                    format!("M0,{top:.1}{edge}L{w:.1},{:.1}L0,{:.1}Z", h * 1.2, h * 1.2)
                };
                let blinds: String = (0..6).map(|j| format!("M{:.1},{:.1}h{:.1}v{:.1}h{:.1}Z", w * f64::from(j) / 6.0 - 1.0, h * k * 0.4 - 1.0, w / 6.0 + 2.0, h * k * 0.5 + 2.0, -(w / 6.0 + 2.0))).collect();
                let tile = w / 14.0;
                let blocks: String = (0..14 * (h / tile) as u32 + 14)
                    .filter(|n| f64::from(n * 31 % 17) < 17.5 * k)
                    .map(|n| format!("M{:.1},{:.1}h{:.1}v{:.1}h{:.1}Z", f64::from(n % 14) * tile - 0.5, f64::from(n / 14) * tile - 0.5, tile + 1.0, tile + 1.0, -tile - 1.0))
                    .collect();
                for inner in [
                    format!(r##"<path d="{blocks}" fill="#86C440"/><path d="{disc}" fill="#0E2618"/>"##),
                    format!(r##"<path d="{disc}" fill="#FFCF5C"/><path d="" fill="#07161B"/>"##),
                    format!(r##"<path d="{}" fill="#F78BB6"/><path d="{}" fill="rgb(43, 179, 160)"/>"##, sheet(0.0), sheet(60.0)),
                    format!(r##"<g transform="translate(3.3 -2.7) rotate(4)"><path d="{blinds}" fill="#FF7A6B"/></g><path d="{disc}" fill="#07161B"/>"##),
                    format!(r##"<style>.a{{fill:#0E2618;fill-rule:evenodd}}</style><path class="a" d="{disc}{blinds}"/><polygon points="0,0 {w},{h} 0,{h}" fill="red"/>"##),
                ] {
                    parted += usize::from(same(&svg(&inner), width, height).is_some());
                }
            }
        }
        assert!(parted > 90, "{parted} of 105 in parts");
    }

    #[test]
    fn a_picture_of_anything_else_is_drawn_whole() {
        let (width, height) = (1280, 800);
        for inner in [
            r#"<path d="M0,0H600V300Z" fill="red" opacity=".5"/>"#,
            r#"<path d="M0,0H600V300Z" fill="rgba(0,0,0,.5)"/>"#,
            r#"<path d="M0,0H600V300Z" stroke="red"/>"#,
            r#"<rect width="600" height="300"/>"#,
            r#"<defs><linearGradient id="a"/></defs><path d="M0,0H600V300Z" fill="url(#a)"/>"#,
            r#"<path d="M0,0H600V300Z"/><text y="20">a</text>"#,
            r#"<g style="mix-blend-mode:multiply"><path d="M0,0H600V300Z"/></g>"#,
            r#"<svg width="50" height="50"><path d="M0,0H600V300Z"/></svg>"#,
        ] {
            assert!(parts(&svg(inner), width, height, 640.0, 400.0).is_none(), "{inner}");
        }
        assert!(parts(&svg(r#"<path d="M0,0H600V300Z"/>"#), 400, 300, 200.0, 150.0).is_none(), "small");
        assert!(parts("<svg", width, height, 640.0, 400.0).is_none());
        // Nothing drawn, or hidden: no part.
        for inner in ["", r#"<path d="M0,0H600V300Z" display="none"/>"#, r#"<path d="M0,0H600V300Z" fill="none"/>"#] {
            let parts = parts(&svg(inner), width, height, 640.0, 400.0).unwrap();
            assert!(parts.flat.is_empty() && parts.crossed.is_empty(), "{inner}");
        }
    }
}
