//! Glyphs in colours of their own (emoji): layers of outlines, each in a colour of the font's palette (`COLR` version 0 and
//! `CPAL`), and pictures at a few sizes (`sbix`, `CBDT`). Not read: `COLR` version 1 (gradients) and `SVG `.

use lilyframe_host::decode;

use super::outline::Face;
use super::raster::{self, Budget, Coverage, Place};
use super::sfnt::{i16_at, offset_at, u16_at, u32_at};
use super::{Mask, MaskKind, png};

/// The most layers a glyph may have.
const MOST_LAYERS: usize = 1024;

/// The glyph in its colours, None for one that has none (or is broken: its outline is drawn then).
pub fn draw(face: &Face, glyph: u32, size: f32, x: f32, budget: &mut Budget) -> Option<Mask> {
    layers(face, glyph, size, x, budget).or_else(|| picture(face, glyph, size, x))
}

/// The layers of a glyph: each one's glyph and its straight RGBA. The text's own colour, which a layer may ask for, is
/// black: a mask in colours is the same whatever its text's.
fn layers_of(colr: &[u8], cpal: &[u8], glyph: u32) -> Option<Vec<(u32, [u8; 4])>> {
    let glyph = u16::try_from(glyph).ok()?;
    let (count, bases, records) = (usize::from(u16_at(colr, 2)?), offset_at(colr, 4)?, offset_at(colr, 8)?);
    let base = |i: usize| u16_at(colr, bases.checked_add(6 * i)?);
    let (mut low, mut high) = (0, count);
    while low < high {
        let middle = low + (high - low) / 2;
        if base(middle)? < glyph { low = middle + 1 } else { high = middle }
    }
    if low >= count || base(low)? != glyph {
        return None;
    }
    let own = bases.checked_add(6 * low)?;
    let (first, count) = (usize::from(u16_at(colr, own + 2)?), usize::from(u16_at(colr, own + 4)?));
    // The first palette: where its colours start in the records, each blue, green, red and alpha.
    let (colors, start) = (offset_at(cpal, 8)?, usize::from(u16_at(cpal, 12)?));
    (0..count.min(MOST_LAYERS))
        .map(|i| {
            let at = records.checked_add(4 * (first + i))?;
            let (glyph, entry) = (u16_at(colr, at)?, u16_at(colr, at.checked_add(2)?)?);
            if entry == 0xFFFF {
                return Some((u32::from(glyph), [0, 0, 0, 255]));
            }
            let at = colors.checked_add(4 * (start + usize::from(entry)))?;
            let &[b, g, r, a] = cpal.get(at..at.checked_add(4)?)? else { return None };
            Some((u32::from(glyph), [r, g, b, a]))
        })
        .collect()
}

fn layers(face: &Face, glyph: u32, size: f32, x: f32, budget: &mut Budget) -> Option<Mask> {
    let layers = layers_of(face.font.table(b"COLR"), face.font.table(b"CPAL"), glyph)?;
    let place = Place { scale: size / face.units, x, y: 0.0 };
    let mut drawn: Vec<(Coverage, [u8; 4])> = Vec::with_capacity(layers.len());
    // (Kept for as long as the glyph is drawn: no more of them at once than one picture as large as any.)
    let mut held = 0usize;
    for (glyph, color) in layers {
        let coverage = raster::fill(&face.path(glyph, budget)?, place, budget)?;
        held += coverage.px.len();
        if held > (raster::MOST_SIDE * raster::MOST_SIDE) as usize {
            return None;
        }
        if coverage.w > 0 {
            drawn.push((coverage, color));
        }
    }
    let Some(left) = drawn.iter().map(|(c, _)| c.left).min() else { return Some(Mask::empty(MaskKind::Color)) };
    let top = drawn.iter().map(|(c, _)| c.top).max()?;
    let right = drawn.iter().map(|(c, _)| c.left + c.w as i32).max()?;
    let bottom = drawn.iter().map(|(c, _)| c.top - c.h as i32).min()?;
    let (w, h) = (right - left, top - bottom);
    if w > raster::MOST_SIDE || h > raster::MOST_SIDE {
        return None;
    }
    let (w, h) = (w as usize, h as usize);
    // Premultiplied while the layers are laid over each other, in floats (of one row: sixteen bytes a pixel); straight after.
    let mut line = vec![[0.0f32; 4]; w];
    let mut px = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        line.fill([0.0; 4]);
        for (coverage, [r, g, b, a]) in &drawn {
            let (dx, dy, width) = ((coverage.left - left) as usize, (top - coverage.top) as usize, coverage.w as usize);
            let Some(row) = y.checked_sub(dy).and_then(|y| coverage.px.get(y * width..(y + 1) * width)) else { continue };
            for (&c, under) in row.iter().zip(line.iter_mut().skip(dx)) {
                let own = f32::from(c) * f32::from(*a) / (255.0 * 255.0);
                for (v, over) in under.iter_mut().zip([f32::from(*r), f32::from(*g), f32::from(*b), 255.0]) {
                    *v = over * own + *v * (1.0 - own);
                }
            }
        }
        straight(&line, &mut px);
    }
    Some(Mask { left, top, w: w as u32, h: h as u32, kind: MaskKind::Color, px })
}

/// Adds premultiplied colours (0 to 255) as straight bytes.
fn straight(pixels: &[[f32; 4]], px: &mut Vec<u8>) {
    let byte = |v: f32| (v + 0.5).clamp(0.0, 255.0) as u8;
    px.extend(pixels.iter().flat_map(|&[r, g, b, a]| {
        let over = if a > 0.0 { 255.0 / a } else { 0.0 };
        [byte(r * over), byte(g * over), byte(b * over), byte(a)]
    }));
}

/// A picture of a glyph: its file, where its top left corner is from the pen (x right, y up) and how many of its pixels an em
/// has.
struct Strike<'a> {
    file: &'a [u8],
    left: f32,
    top: f32,
    em: f32,
}

fn picture(face: &Face, glyph: u32, size: f32, x: f32) -> Option<Mask> {
    let strike = sbix(face.font.table(b"sbix"), glyph, size, 0)
        .or_else(|| cbdt(face.font.table(b"CBLC"), face.font.table(b"CBDT"), glyph, size))?;
    if decode::format(strike.file) != Some(decode::Format::Png)
        || decode::size(strike.file).is_none_or(|(w, h)| w.max(h) > png::MOST_SIDE)
    {
        return None;
    }
    // (The system's decoder where there is one: it reads the interlaced ones too. Windows' wants a thread of its own.)
    let system = if cfg!(windows) { decode::decode(strike.file) } else { decode::decode_here(strike.file) };
    let (w, h, rgba) = system.or_else(|| png::decode(strike.file))?;
    if rgba.len() != w as usize * h as usize * 4 {
        return None;
    }
    scaled(&rgba, w as usize, h as usize, size / strike.em, strike.left, strike.top, x)
}

/// The strike to draw `size` from among sizes: the smallest of at least that, else the largest.
fn nearest(sizes: impl Iterator<Item = (f32, usize)>, size: f32) -> Option<(f32, usize)> {
    sizes.filter(|(em, _)| *em > 0.0).reduce(|best, one| {
        let better = if best.0 < size { one.0 > best.0 } else { one.0 >= size && one.0 < best.0 };
        if better { one } else { best }
    })
}

fn sbix(d: &[u8], glyph: u32, size: f32, depth: u32) -> Option<Strike<'_>> {
    let count = offset_at(d, 4)?.min(256);
    let strikes = (0..count).filter_map(|i| offset_at(d, 8 + 4 * i));
    let (em, strike) = nearest(strikes.filter_map(|at| Some((f32::from(u16_at(d, at)?), at))), size)?;
    let own = strike.checked_add(4 + 4 * usize::try_from(glyph).ok()?)?;
    let (from, to) = (strike.checked_add(offset_at(d, own)?)?, strike.checked_add(offset_at(d, own + 4)?)?);
    let record = d.get(from..to)?;
    let file = record.get(8..)?;
    match record.get(4..8)? {
        // The same picture as another glyph's.
        b"dupe" if depth < 4 => sbix(d, u32::from(u16_at(file, 0)?), size, depth + 1),
        b"png " => {
            let height = decode::size(file)?.1 as f32;
            Some(Strike { file, left: f32::from(i16_at(record, 0)?), top: f32::from(i16_at(record, 2)?) + height, em })
        }
        _ => None,
    }
}

fn cbdt<'a>(cblc: &[u8], cbdt: &'a [u8], glyph: u32, size: f32) -> Option<Strike<'a>> {
    let glyph = u16::try_from(glyph).ok()?;
    let count = offset_at(cblc, 4)?.min(256);
    let holds = |at: usize| Some(u16_at(cblc, at + 40)? <= glyph && glyph <= u16_at(cblc, at + 42)?);
    let sizes = (0..count).map(|i| 8 + 48 * i).filter(|&at| holds(at) == Some(true));
    let (em, strike) = nearest(sizes.filter_map(|at| Some((f32::from(*cblc.get(at + 45)?), at))), size)?;
    let (array, tables) = (offset_at(cblc, strike)?, offset_at(cblc, strike + 8)?.min(1 << 16));
    let (table, first) = (0..tables).map_while(|i| array.checked_add(8 * i)).find_map(|at| {
        let first = u16_at(cblc, at)?;
        let within = first <= glyph && glyph <= u16_at(cblc, at.checked_add(2)?)?;
        within.then(|| Some((array.checked_add(offset_at(cblc, at.checked_add(4)?)?)?, first)))?
    })?;
    let head = cblc.get(table..)?;
    let (format, image, data) = (u16_at(head, 0)?, u16_at(head, 2)?, offset_at(head, 4)?);
    let nth = usize::from(glyph - first);
    // Where the glyph's record is in the data, and its metrics when the index has them.
    let (from, metrics) = match format {
        1 => (offset_at(head, 8 + 4 * nth)?, None),
        3 => (usize::from(u16_at(head, 8 + 2 * nth)?), None),
        2 => (offset_at(head, 8)?.checked_mul(nth)?, head.get(12..20)),
        4 => {
            let count = offset_at(head, 8)?.min(1 << 16);
            let own = (0..count).map(|i| 12 + 4 * i).find(|&at| u16_at(head, at) == Some(glyph))?;
            (usize::from(u16_at(head, own + 2)?), None)
        }
        5 => {
            let count = offset_at(head, 20)?.min(1 << 16);
            let own = (0..count).find(|i| u16_at(head, 24 + 2 * i) == Some(glyph))?;
            (offset_at(head, 8)?.checked_mul(own)?, head.get(12..20))
        }
        _ => return None,
    };
    let record = cbdt.get(data.checked_add(from)?..)?;
    // (Height, width, then where the left side and the top are from the pen.)
    let (metrics, length_at) = match image {
        17 => (record, 5),
        18 => (record, 8),
        19 => (metrics?, 0),
        _ => return None,
    };
    let &[_, _, left, top] = metrics.get(..4)? else { return None };
    let length = usize::try_from(u32_at(record, length_at)?).ok()?;
    let file = record.get(length_at + 4..length.checked_add(length_at + 4)?)?;
    Some(Strike { file, left: f32::from(left.cast_signed()), top: f32::from(top.cast_signed()), em })
}

/// A picture drawn `ratio` times its size, its top left corner at (`left`, `top`) of its own pixels from the pen: each
/// pixel the average of those under it, of the four nearest where it is drawn larger.
fn scaled(rgba: &[u8], w: usize, h: usize, ratio: f32, left: f32, top: f32, x: f32) -> Option<Mask> {
    if !(ratio.is_finite() && ratio > 0.0) {
        return None;
    }
    let (x0, y0) = (left * ratio + x, -top * ratio);
    let (x1, y1) = (x0 + w as f32 * ratio, y0 + h as f32 * ratio);
    let whole = |v: f32| v.clamp(-1e6, 1e6) as i32;
    let (from_x, from_y) = (whole(x0.floor()), whole(y0.floor()));
    let (to_x, to_y) = (whole(x1.ceil()), whole(y1.ceil()));
    let (width, height) = (to_x - from_x, to_y - from_y);
    if width <= 0 || height <= 0 || width > raster::MOST_SIDE || height > raster::MOST_SIDE {
        return None;
    }
    let (columns, rows) = (weights(from_x, width, x0, ratio, w), weights(from_y, height, y0, ratio, h));
    // Across first, premultiplied, then down.
    let width = width as usize;
    let mut across = vec![[0.0f32; 4]; width * h];
    for (line, out) in rgba.chunks_exact(w * 4).zip(across.chunks_exact_mut(width)) {
        for (pixel, (first, shares)) in out.iter_mut().zip(&columns) {
            for (from, share) in line.as_chunks::<4>().0.iter().skip(*first).zip(shares) {
                let alpha = f32::from(from[3]) / 255.0 * share;
                for (v, color) in pixel.iter_mut().zip([from[0], from[1], from[2], 255]) {
                    *v += f32::from(color) * alpha;
                }
            }
        }
    }
    let mut out = vec![[0.0f32; 4]; width];
    let mut px = Vec::with_capacity(width * rows.len() * 4);
    for (first, shares) in &rows {
        out.fill([0.0; 4]);
        for (line, share) in across.chunks_exact(width).skip(*first).zip(shares) {
            for (pixel, from) in out.iter_mut().zip(line) {
                for (v, value) in pixel.iter_mut().zip(from) {
                    *v += value * share;
                }
            }
        }
        straight(&out, &mut px);
    }
    Some(Mask { left: from_x, top: -from_y, w: width as u32, h: rows.len() as u32, kind: MaskKind::Color, px })
}

/// For each of `count` pixels from `from`, the first of the picture's `length` it takes and the share of each: the picture
/// starts at `start` and has `ratio` pixels for each of its own.
fn weights(from: i32, count: i32, start: f32, ratio: f32, length: usize) -> Vec<(usize, Vec<f32>)> {
    let span = (1.0 / ratio).max(1.0);
    (0..count)
        .map(|i| {
            let middle = ((from + i) as f32 + 0.5 - start) / ratio;
            let (a, b) = (middle - span / 2.0, middle + span / 2.0);
            let first = a.floor().clamp(0.0, length as f32) as usize;
            let last = b.ceil().clamp(0.0, length as f32) as usize;
            let share = |k: usize| ((k as f32 + 1.0).min(b) - (k as f32).max(a)).max(0.0) / span;
            (first, (first..last).map(share).collect())
        })
        .collect()
}
