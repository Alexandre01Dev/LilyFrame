//! A portable rasteriser of font files, for the systems whose own is not asked: TrueType outlines (`glyf`), the
//! PostScript ones (`cff`), colour glyphs in layers or in pictures (`color`). No hinting. A variable font is drawn at its
//! default axes, which are the outlines as they lie in the file.
//!
//! A page can bring its own font: every read is checked, and what a glyph may hold and cost is bounded.

use std::sync::Arc;

use lilyframe_truetype::{Fractional, MAX_FONT_FILE, TrueType};

use super::cff::Cff;
use super::raster::{self, Budget, MOST_PARTS, Part, Path, Place};
use super::sfnt::{Sfnt, i16_at, offset_at, u16_at};
use super::{Mask, MaskKind, color};

pub struct Face {
    pub(super) font: Sfnt,
    characters: TrueType<Fractional>,
    glyphs: u32,
    /// Font units an em.
    pub(super) units: f32,
    outlines: Outlines,
    /// A variable font: its glyphs' parts lie over each other.
    variable: bool,
}

enum Outlines {
    /// `long`: the glyphs' offsets are of 32 bits.
    TrueType {
        long: bool,
    },
    PostScript(Cff),
    None,
}

/// How deep a glyph's components may have their own, and how many a glyph may have in all.
const DEEPEST: u32 = 8;
const MOST_COMPONENTS: u32 = 512;

/// Whether a table of characters is one a font has: the reader of `lilyframe_truetype` lists each character of each segment
/// of a format 4 subtable, and thousands of segments that all are the whole plane would be gigabytes.
fn has_plain_characters(cmap: &[u8]) -> bool {
    const MOST_TABLES: usize = 256;
    const MOST_LISTED: usize = 1 << 18;
    let count = usize::from(u16_at(cmap, 2).unwrap_or(0));
    let listed = |at: usize| -> Option<usize> {
        if u16_at(cmap, at)? != 4 {
            return None;
        }
        let segments = usize::from(u16_at(cmap, at + 6)?) / 2;
        let (ends, starts) = (at + 14, at + 16 + 2 * segments);
        let length = |s: usize| Some(usize::from(u16_at(cmap, ends + 2 * s)?.saturating_sub(u16_at(cmap, starts + 2 * s)?)));
        Some((0..segments).map_while(length).sum())
    };
    count <= MOST_TABLES
        && (0..count).filter_map(|i| offset_at(cmap, 8 + 8 * i)).filter_map(listed).all(|listed| listed <= MOST_LISTED)
}

/// A font file's bytes; None for one that cannot be read or is larger than any font the pages' texts are measured with.
pub fn read_file(path: &str) -> Option<Arc<Vec<u8>>> {
    use std::io::Read;
    let file = std::fs::File::open(path).ok()?;
    let length = file.metadata().ok().filter(|m| m.is_file() && m.len() <= MAX_FONT_FILE)?.len();
    let mut data = Vec::with_capacity(usize::try_from(length).ok()?);
    file.take(MAX_FONT_FILE).read_to_end(&mut data).ok()?;
    Some(Arc::new(data))
}

impl Face {
    pub fn read(data: Arc<Vec<u8>>, index: usize) -> Option<Face> {
        let font = Sfnt::read(data, index)?;
        if !has_plain_characters(font.table(b"cmap")) {
            return None;
        }
        // (Its characters alone: the kerning tables would be read and kept for nothing.)
        let characters = TrueType::parse_face(&font.only(&[b"head", b"hhea", b"hmtx", b"cmap"]), 0)?;
        let units = f32::from(characters.units_per_em);
        let glyphs = u32::from(u16_at(font.table(b"maxp"), 4)?);
        let outlines = if !font.table(b"glyf").is_empty() {
            Outlines::TrueType { long: i16_at(font.table(b"head"), 50)? != 0 }
        } else if let Some(cff) = Cff::read(font.table(b"CFF2"), true).or_else(|| Cff::read(font.table(b"CFF "), false)) {
            Outlines::PostScript(cff)
        } else {
            Outlines::None
        };
        let variable = !font.table(b"fvar").is_empty();
        Some(Face { font, characters, glyphs, units, outlines, variable })
    }

    /// The glyph of a character, 0 where the font has none.
    pub fn glyph(&self, character: u32) -> u32 {
        self.characters.glyph(character).unwrap_or(0)
    }

    /// Glyph `glyph` at `size` pixels an em, `x` pixels right of the pen: in its colours when it has some, else its
    /// coverage, of the kind `kind`. None for a glyph the font does not have, or one too large.
    pub fn draw(&self, glyph: u32, size: f32, x: f32, kind: MaskKind) -> Option<Mask> {
        if glyph >= self.glyphs {
            return None;
        }
        let budget = &mut Budget::new();
        if let Some(colored) = color::draw(self, glyph, size, x, budget) {
            return Some(colored);
        }
        let place = Place { scale: size / self.units, x, y: 0.0 };
        let c = raster::fill(&self.path(glyph, budget)?, place, budget)?;
        Some(Mask { left: c.left, top: c.top, w: c.w, h: c.h, kind, px: c.px })
    }

    /// A glyph's outline, in font units from its pen; None for one the file has broken. What it is read from is paid for too:
    /// a glyph has a thousand layers of outlines that may be long and draw nothing.
    pub(super) fn path(&self, glyph: u32, budget: &mut Budget) -> Option<Path> {
        let mut path = match &self.outlines {
            Outlines::None => Path::default(),
            Outlines::PostScript(cff) => cff.path(self.font.table(cff.tag()), glyph, self.units, budget)?,
            Outlines::TrueType { long } => {
                let mut points = Vec::new();
                let shift = self.collect(*long, glyph, 0, &mut MOST_COMPONENTS.clone(), &mut points)?;
                budget.spend(points.len() as u64)?;
                contours(&points, shift)
            }
        };
        path.overlaps |= self.variable;
        Some(path)
    }

    /// How far right a glyph's outline goes: it starts where its metrics say, whatever the box in its header (FreeType's way,
    /// and what others do; CoreText leaves it where it is, and hardly any font has the two apart).
    fn shift(&self, glyph: u32, record: &[u8]) -> f32 {
        let low = i16_at(record, 2).unwrap_or(0);
        self.side(glyph).map_or(0.0, |side| f32::from(side) - f32::from(low))
    }

    /// A glyph's left side bearing.
    fn side(&self, glyph: u32) -> Option<i16> {
        let glyph = usize::try_from(glyph).ok()?;
        let full = usize::from(u16_at(self.font.table(b"hhea"), 34)?);
        let at = if glyph < full { 4 * glyph + 2 } else { 4 * full + 2 * (glyph - full) };
        i16_at(self.font.table(b"hmtx"), at)
    }

    /// A glyph's record in `glyf`, empty for a glyph that draws nothing.
    fn record(&self, long: bool, glyph: u32) -> Option<&[u8]> {
        let (loca, glyph) = (self.font.table(b"loca"), usize::try_from(glyph).ok()?);
        let at = |i: usize| if long { offset_at(loca, 4 * i) } else { Some(2 * usize::from(u16_at(loca, 2 * i)?)) };
        let glyf = self.font.table(b"glyf");
        let (from, to) = (at(glyph)?, at(glyph + 1).unwrap_or(glyf.len()).min(glyf.len()));
        if from >= to { Some(&[]) } else { glyf.get(from..to) }
    }

    /// Adds a glyph's points, its components' placed as it says; its `shift`, which is a component's where it has that one's
    /// metrics.
    fn collect(&self, long: bool, glyph: u32, depth: u32, left: &mut u32, points: &mut Vec<Point>) -> Option<f32> {
        let record = self.record(long, glyph)?;
        let mut shift = self.shift(glyph, record);
        if record.is_empty() {
            return Some(shift);
        }
        let contours = i16_at(record, 0)?;
        if let Ok(contours) = usize::try_from(contours) {
            simple(record, contours, points)?;
            return Some(shift);
        }
        if depth >= DEEPEST {
            return None;
        }
        let first = points.len();
        let mut at = 10;
        loop {
            *left = left.checked_sub(1)?;
            let (flags, component) = (u16_at(record, at)?, u16_at(record, at + 2)?);
            at += 4;
            let words = flags & 1 != 0;
            let place = if words {
                (u16_at(record, at)?, u16_at(record, at + 2)?)
            } else {
                let &[a, b] = record.get(at..at + 2)? else { return None };
                // (Signed when they are a place, not when they are points' numbers.)
                if flags & 2 != 0 {
                    (i16::from(a.cast_signed()).cast_unsigned(), i16::from(b.cast_signed()).cast_unsigned())
                } else {
                    (u16::from(a), u16::from(b))
                }
            };
            at += if words { 4 } else { 2 };
            let mut ratio = || {
                let v = i16_at(record, at);
                at += 2;
                v.map(|v| f32::from(v) / 16384.0)
            };
            let [a, b, c, d] = if flags & 8 != 0 {
                let s = ratio()?;
                [s, 0.0, 0.0, s]
            } else if flags & 0x40 != 0 {
                [ratio()?, 0.0, 0.0, ratio()?]
            } else if flags & 0x80 != 0 {
                [ratio()?, ratio()?, ratio()?, ratio()?]
            } else {
                [1.0, 0.0, 0.0, 1.0]
            };
            let own = points.len();
            let its = self.collect(long, u32::from(component), depth + 1, left, points)?;
            if flags & 0x200 != 0 {
                shift = its;
            }
            for p in points.get_mut(own..)? {
                (p.x, p.y) = (a * p.x + c * p.y, b * p.x + d * p.y);
            }
            let (mut dx, mut dy) = (0.0, 0.0);
            if flags & 2 != 0 {
                (dx, dy) = (f32::from(place.0.cast_signed()), f32::from(place.1.cast_signed()));
                // The place is in the component's own scale only where the font says so (Apple's way).
                if flags & 0x800 != 0 && flags & 0x1000 == 0 {
                    (dx, dy) = (dx * a.hypot(c), dy * b.hypot(d));
                }
            } else if let (Some(to), Some(from)) =
                (points.get(first + usize::from(place.0)), points.get(own + usize::from(place.1)))
            {
                (dx, dy) = (to.x - from.x, to.y - from.y);
            }
            for p in points.get_mut(own..)? {
                p.x += dx;
                p.y += dy;
            }
            if flags & 0x20 == 0 {
                return Some(shift);
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Point {
    x: f32,
    y: f32,
    on: bool,
    /// The last of its contour.
    last: bool,
    /// The glyph's contours lie over each other (OVERLAP_SIMPLE).
    overlaps: bool,
}

/// A glyph of its own contours.
fn simple(record: &[u8], contours: usize, points: &mut Vec<Point>) -> Option<()> {
    if contours == 0 {
        return Some(());
    }
    let first = points.len();
    let ends = record.get(10..10 + 2 * contours)?;
    let count = usize::from(u16_at(ends, 2 * contours - 2)?) + 1;
    if first + count > MOST_PARTS {
        return None;
    }
    let mut at = 10 + 2 * contours;
    at += 2 + usize::from(u16_at(record, at)?);
    let mut flags = Vec::with_capacity(count);
    while flags.len() < count {
        let flag = *record.get(at)?;
        at += 1;
        let mut times = 1;
        if flag & 8 != 0 {
            times += usize::from(*record.get(at)?);
            at += 1;
        }
        flags.extend(std::iter::repeat_n(flag, times.min(count - flags.len())));
    }
    // A coordinate: none (as the one before), a byte and its sign, or a word, added to the one before.
    let mut read = |short: u8, same: u8| -> Option<Vec<i32>> {
        let mut value = 0i32;
        let mut values = Vec::with_capacity(count);
        for flag in &flags {
            if flag & short != 0 {
                let step = i32::from(*record.get(at)?);
                at += 1;
                value = value.saturating_add(if flag & same != 0 { step } else { -step });
            } else if flag & same == 0 {
                value = value.saturating_add(i32::from(i16_at(record, at)?));
                at += 2;
            }
            values.push(value);
        }
        Some(values)
    };
    let (xs, ys) = (read(2, 16)?, read(4, 32)?);
    points.extend(flags.iter().zip(xs.iter().zip(&ys)).map(|(flag, (&x, &y))| Point {
        x: x as f32,
        y: y as f32,
        on: flag & 1 != 0,
        last: false,
        overlaps: flag & 0x40 != 0,
    }));
    for &end in ends.as_chunks().0 {
        if let Some(point) = points.get_mut(first + usize::from(u16::from_be_bytes(end))) {
            point.last = true;
        }
    }
    Some(())
}

/// The contours the points make: two points off the curve in a row have one on it between them.
fn contours(points: &[Point], shift: f32) -> Path {
    // (Of a font that is not variable, its first point says so.)
    let mut path = Path { overlaps: points.iter().any(|p| p.overlaps), ..Path::default() };
    let place = |p: &Point| [p.x + shift, p.y];
    let middle = |a: &Point, b: &Point| [(a.x + b.x) / 2.0 + shift, (a.y + b.y) / 2.0];
    for contour in points.split_inclusive(|p| p.last) {
        let (Some(head), Some(tail)) = (contour.first(), contour.last()) else { continue };
        if contour.len() < 2 || path.parts.len() + contour.len() + 2 > MOST_PARTS {
            continue;
        }
        let start = match (head.on, tail.on) {
            (true, _) => place(head),
            (false, true) => place(tail),
            (false, false) => middle(tail, head),
        };
        path.parts.push(Part::Move(start));
        let mut off: Option<&Point> = None;
        for p in contour.iter().skip(usize::from(head.on)) {
            match (off, p.on) {
                (None, true) => path.parts.push(Part::Line(place(p))),
                (None, false) => off = Some(p),
                (Some(c), true) => {
                    path.parts.push(Part::Quad(place(c), place(p)));
                    off = None;
                }
                (Some(c), false) => {
                    path.parts.push(Part::Quad(place(c), middle(c, p)));
                    off = Some(p);
                }
            }
        }
        if let Some(c) = off {
            path.parts.push(Part::Quad(place(c), start));
        }
    }
    path
}
