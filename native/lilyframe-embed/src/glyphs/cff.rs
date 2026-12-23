//! PostScript outlines (`CFF `, and `CFF2` at its default axes): the tables' dictionaries, and the charstrings of type 2
//! run as far as the lines and the curves they draw. Hints are skipped. Not read: a glyph made of two others by `endchar`
//! (deprecated, of Type 1 fonts converted long ago): such an accent is not drawn.

use std::ops::Range;

use super::raster::{Budget, MOST_PARTS, Part, Path};
use super::sfnt::{offset_at, u16_at, u32_at};

/// Places in the table: the face keeps the file, not this.
pub struct Cff {
    second: bool,
    glyphs: Index,
    global: Index,
    /// The font's own dictionaries (one but for a CID font or a `CFF2`), and which a glyph takes.
    fonts: Vec<Font>,
    select: usize,
    matrix: Option<[f32; 4]>,
    /// The regions of each of the variation store's data: how many values a `blend` has beside each default one.
    regions: Vec<usize>,
}

#[derive(Default, Clone)]
struct Font {
    local: Index,
    matrix: Option<[f32; 4]>,
    variation: usize,
}

/// An INDEX: `count` objects, their offsets of `size` bytes at `offsets`, their bytes after `data` (offsets start at 1).
#[derive(Default, Clone, Copy)]
struct Index {
    count: usize,
    size: usize,
    offsets: usize,
    data: usize,
}

impl Index {
    /// The one at `at`, and where it ends.
    fn read(d: &[u8], at: usize, second: bool) -> Option<(Index, usize)> {
        let (count, at) =
            if second { (offset_at(d, at)?, at.checked_add(4)?) } else { (usize::from(u16_at(d, at)?), at.checked_add(2)?) };
        if count == 0 {
            return Some((Index::default(), at));
        }
        let size = usize::from(*d.get(at)?);
        let offsets = at + 1;
        let data = count.checked_add(1)?.checked_mul(size)?.checked_add(offsets)?.checked_sub(1)?;
        if !(1..=4).contains(&size) || data >= d.len() {
            return None;
        }
        let index = Index { count, size, offsets, data };
        Some((index, data.checked_add(index.offset(d, count)?)?))
    }

    fn offset(&self, d: &[u8], i: usize) -> Option<usize> {
        let at = self.offsets + i * self.size;
        Some(d.get(at..at + self.size)?.iter().fold(0, |value, &byte| value << 8 | usize::from(byte)))
    }

    fn get(&self, d: &[u8], i: usize) -> Option<Range<usize>> {
        if i >= self.count {
            return None;
        }
        let (from, to) = (self.offset(d, i)?.checked_add(self.data)?, self.offset(d, i + 1)?.checked_add(self.data)?);
        (from <= to && to <= d.len()).then_some(from..to)
    }

    /// The object a charstring calls by `number`.
    fn called(&self, d: &[u8], number: f32) -> Option<Range<usize>> {
        let bias = match self.count {
            0..1240 => 107,
            1240..33900 => 1131,
            _ => 32768,
        };
        self.get(d, usize::try_from((number as i32).saturating_add(bias)).ok()?)
    }
}

/// What is read of a dictionary.
#[derive(Default)]
struct Dict {
    glyphs: usize,
    private: Option<(usize, usize)>,
    fonts: usize,
    select: usize,
    store: usize,
    local: usize,
    variation: usize,
    matrix: Option<[f32; 4]>,
}

impl Dict {
    fn read(d: &[u8]) -> Dict {
        let d = d.get(..MOST_DICT).unwrap_or(d);
        let mut dict = Dict::default();
        let mut stack: Vec<f64> = Vec::new();
        let mut at = 0;
        while let Some(&b) = d.get(at) {
            at += 1;
            let value = match b {
                28 => {
                    at += 2;
                    u16_at(d, at - 2).map(|v| f64::from(v.cast_signed()))
                }
                29 => {
                    at += 4;
                    u32_at(d, at - 4).map(|v| f64::from(v.cast_signed()))
                }
                30 => Some(real(d, &mut at)),
                32..=246 => Some(f64::from(b) - 139.0),
                247..=254 => {
                    at += 1;
                    let low = f64::from(d.get(at - 1).copied().unwrap_or(0));
                    let high = f64::from(b);
                    Some(if b < 251 { (high - 247.0) * 256.0 + low + 108.0 } else { (251.0 - high) * 256.0 - low - 108.0 })
                }
                _ => {
                    let last = stack.last().copied().unwrap_or(0.0);
                    // (A cast of a float is cut to what fits: a negative place is 0, one past the end reads nothing.)
                    match b {
                        17 => dict.glyphs = last as usize,
                        18 => dict.private = stack.first().map(|&size| (last as usize, size as usize)),
                        19 => dict.local = last as usize,
                        22 => dict.variation = last as usize,
                        24 => dict.store = last as usize,
                        // (A blend of a private dictionary's values: none of those read here is blended.)
                        23 => continue,
                        12 => {
                            at += 1;
                            match d.get(at - 1) {
                                Some(7) if stack.len() >= 4 => dict.matrix = Some([0, 1, 2, 3].map(|i| stack[i] as f32)),
                                Some(36) => dict.fonts = last as usize,
                                Some(37) => dict.select = last as usize,
                                _ => {}
                            }
                        }
                        _ => {}
                    }
                    stack.clear();
                    continue;
                }
            };
            if let Some(value) = value.filter(|_| stack.len() < 513) {
                stack.push(value);
            }
        }
        dict
    }
}

/// A real number of a dictionary, in decimal digits of four bits.
fn real(d: &[u8], at: &mut usize) -> f64 {
    let mut text = String::new();
    while let Some(&byte) = d.get(*at) {
        *at += 1;
        for digit in [byte >> 4, byte & 15] {
            match digit {
                0..=9 => text.push(char::from(b'0' + digit)),
                10 => text.push('.'),
                11 => text.push('e'),
                12 => text.push_str("e-"),
                14 => text.push('-'),
                15 => return text.parse().ok().filter(|v: &f64| v.is_finite()).unwrap_or(0.0),
                _ => {}
            }
        }
        if text.len() > 64 {
            break;
        }
    }
    0.0
}

/// How many dictionaries a CID font may have (its glyphs choose one by a byte; more in a `CFF2` are not known of).
const MOST_FONTS: usize = 256;
/// The most bytes read of a dictionary (they have some hundreds): each of the 256 could say it is the whole file.
const MOST_DICT: usize = 1 << 14;
const MOST_CALLS: usize = 10;
/// How many operators and numbers a glyph's charstrings may have.
const MOST_STEPS: u32 = 1 << 19;

impl Cff {
    pub fn read(d: &[u8], second: bool) -> Option<Cff> {
        let header = usize::from(*d.get(2)?);
        let (top, global_at) = if second {
            let length = usize::from(u16_at(d, 3)?);
            (Dict::read(d.get(header..header + length)?), header + length)
        } else {
            let (_, tops_at) = Index::read(d, header, false)?;
            let (tops, strings_at) = Index::read(d, tops_at, false)?;
            let (_, global_at) = Index::read(d, strings_at, false)?;
            (Dict::read(d.get(tops.get(d, 0)?)?), global_at)
        };
        let (global, _) = Index::read(d, global_at, second)?;
        let (glyphs, _) = Index::read(d, top.glyphs, second)?;
        let font = |dict: &Dict| {
            let mut font = Font { matrix: dict.matrix, ..Font::default() };
            if let Some((at, size)) = dict.private
                && let Some(bytes) = at.checked_add(size).and_then(|end| d.get(at..end))
            {
                let private = Dict::read(bytes);
                font.variation = private.variation;
                if private.local > 0
                    && let Some((local, _)) = at.checked_add(private.local).and_then(|at| Index::read(d, at, second))
                {
                    font.local = local;
                }
            }
            font
        };
        let fonts = if top.fonts > 0 {
            let (list, _) = Index::read(d, top.fonts, second)?;
            let dicts = (0..list.count.min(MOST_FONTS)).map(|i| list.get(d, i).and_then(|range| d.get(range)));
            dicts.map(|bytes| bytes.map(|bytes| font(&Dict::read(bytes))).unwrap_or_default()).collect()
        } else {
            vec![Font { matrix: None, ..font(&top) }]
        };
        let regions = if second && top.store > 0 { regions(d, top.store).unwrap_or_default() } else { Vec::new() };
        Some(Cff { second, glyphs, global, fonts, select: top.select, matrix: top.matrix, regions })
    }

    pub fn tag(&self) -> &'static [u8; 4] {
        if self.second { b"CFF2" } else { b"CFF " }
    }

    /// Glyph `glyph`'s outline from the table `d`, in units of `units` an em.
    pub fn path(&self, d: &[u8], glyph: u32, units: f32, budget: &mut Budget) -> Option<Path> {
        let charstring = self.glyphs.get(d, usize::try_from(glyph).ok()?)?;
        let font = self.fonts.get(self.font_of(d, glyph).unwrap_or(0))?;
        let mut run = Run {
            d,
            cff: self,
            font,
            stack: Vec::with_capacity(48),
            path: Path::default(),
            pen: [0.0; 2],
            open: false,
            hints: 0,
            width: self.second,
            variation: font.variation,
            kept: [0.0; 32],
            steps: MOST_STEPS,
        };
        run.charstring(charstring, 0)?;
        budget.spend(u64::from(MOST_STEPS - run.steps))?;
        let mut path = run.path;
        // The table's own scale, where it is not one of `units` an em.
        let matrix = match (self.matrix, font.matrix) {
            (Some(top), Some(own)) => multiply(own, top),
            (Some(one), None) | (None, Some(one)) => one,
            (None, None) => return Some(path),
        };
        let matrix = matrix.map(|v| v * units);
        let near = |v: f32, to: f32| (v - to).abs() < 1e-3;
        let plain = near(matrix[0], 1.0) && near(matrix[1], 0.0) && near(matrix[2], 0.0) && near(matrix[3], 1.0);
        if plain || !matrix.iter().all(|v| v.abs() < 64.0) {
            return Some(path);
        }
        let of = |p: [f32; 2]| [p[0] * matrix[0] + p[1] * matrix[2], p[0] * matrix[1] + p[1] * matrix[3]];
        for part in &mut path.parts {
            *part = match *part {
                Part::Move(p) => Part::Move(of(p)),
                Part::Line(p) => Part::Line(of(p)),
                Part::Quad(a, b) => Part::Quad(of(a), of(b)),
                Part::Cubic(a, b, c) => Part::Cubic(of(a), of(b), of(c)),
            };
        }
        Some(path)
    }

    /// Which of the dictionaries a glyph takes (FDSelect).
    fn font_of(&self, d: &[u8], glyph: u32) -> Option<usize> {
        if self.select == 0 {
            return Some(0);
        }
        let glyph = usize::try_from(glyph).ok()?;
        // Ranges: each its first glyph and its font, in as many bytes; the first glyph past the last ends them.
        let (count, at, wide) = match d.get(self.select)? {
            0 => return d.get(self.select.checked_add(1)?.checked_add(glyph)?).map(|&font| usize::from(font)),
            3 => (usize::from(u16_at(d, self.select + 1)?), self.select + 3, false),
            4 => (offset_at(d, self.select + 1)?, self.select + 5, true),
            _ => return None,
        };
        let record = if wide { 6 } else { 3 };
        let count = count.min(d.len() / record);
        let first = |i: usize| if wide { offset_at(d, at + i * record) } else { u16_at(d, at + i * record).map(usize::from) };
        let (mut low, mut high) = (0, count);
        while low < high {
            let middle = low + (high - low) / 2;
            if first(middle)? <= glyph { low = middle + 1 } else { high = middle }
        }
        let own = at + low.checked_sub(1)? * record;
        if wide { u16_at(d, own + 4).map(usize::from) } else { d.get(own + 2).map(|&font| usize::from(font)) }
    }
}

/// `a` then `b`, both of a font's units.
fn multiply(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [a[0] * b[0] + a[1] * b[2], a[0] * b[1] + a[1] * b[3], a[2] * b[0] + a[3] * b[2], a[2] * b[1] + a[3] * b[3]]
}

/// How many regions each of a variation store's data has (the store at `at`, after its length).
fn regions(d: &[u8], at: usize) -> Option<Vec<usize>> {
    let store = at.checked_add(2)?;
    let count = usize::from(u16_at(d, store.checked_add(6)?)?);
    (0..count)
        .map(|i| {
            let data = store.checked_add(offset_at(d, store + 8 + 4 * i)?)?;
            Some(usize::from(u16_at(d, data.checked_add(4)?)?))
        })
        .collect()
}

/// A charstring being run.
struct Run<'a> {
    d: &'a [u8],
    cff: &'a Cff,
    font: &'a Font,
    stack: Vec<f32>,
    path: Path,
    pen: [f32; 2],
    open: bool,
    hints: usize,
    /// Whether the glyph's width, which may come before its first operator's operands, was looked for.
    width: bool,
    variation: usize,
    kept: [f32; 32],
    steps: u32,
}

impl Run<'_> {
    /// Runs one; Some(true) once the glyph is done. None: broken, or longer than any.
    fn charstring(&mut self, range: Range<usize>, depth: usize) -> Option<bool> {
        let code = self.d.get(range)?;
        let mut at = 0;
        while let Some(&op) = code.get(at) {
            at += 1;
            self.steps = self.steps.checked_sub(1)?;
            let number = match op {
                28 => {
                    at += 2;
                    f32::from(u16_at(code, at - 2)?.cast_signed())
                }
                32..=246 => f32::from(op) - 139.0,
                247..=250 => {
                    at += 1;
                    (f32::from(op) - 247.0) * 256.0 + f32::from(*code.get(at - 1)?) + 108.0
                }
                251..=254 => {
                    at += 1;
                    (251.0 - f32::from(op)) * 256.0 - f32::from(*code.get(at - 1)?) - 108.0
                }
                255 => {
                    at += 4;
                    (f64::from(u32_at(code, at - 4)?.cast_signed()) / 65536.0) as f32
                }
                _ => {
                    match op {
                        // The hints' stems: counted, for the length of the masks.
                        1 | 3 | 18 | 23 => self.stems(),
                        19 | 20 => {
                            self.stems();
                            at += self.hints.div_ceil(8);
                        }
                        10 | 29 => {
                            let number = self.stack.pop()?;
                            let index = if op == 10 { self.font.local } else { self.cff.global };
                            if depth >= MOST_CALLS {
                                return None;
                            }
                            if self.charstring(index.called(self.d, number)?, depth + 1)? {
                                return Some(true);
                            }
                        }
                        11 => return Some(false),
                        14 => return Some(true),
                        12 => {
                            at += 1;
                            self.escaped(*code.get(at - 1)?)?;
                        }
                        15 if self.cff.second => self.variation = self.stack.pop()? as usize,
                        16 if self.cff.second => {
                            // The default values, then each one's differences by region: these are left out.
                            let values = self.stack.pop()? as usize;
                            let regions = self.cff.regions.get(self.variation).copied().unwrap_or(0);
                            let more = values.checked_mul(regions)?;
                            self.stack.truncate(self.stack.len().checked_sub(more)?);
                        }
                        _ => self.draw(op)?,
                    }
                    continue;
                }
            };
            if self.stack.len() >= 513 {
                return None;
            }
            self.stack.push(number);
        }
        Some(false)
    }

    /// Takes the width out of the operands when there is one more than the operator has.
    fn take_width(&mut self, more: bool) {
        if !self.width && more && !self.stack.is_empty() {
            self.stack.remove(0);
        }
        self.width = true;
    }

    fn stems(&mut self) {
        self.take_width(self.stack.len() % 2 == 1);
        self.hints += self.stack.len() / 2;
        self.stack.clear();
    }

    fn part(&mut self, part: Part) -> Option<()> {
        self.path.parts.push(part);
        (self.path.parts.len() <= MOST_PARTS).then_some(())
    }

    fn move_by(&mut self, dx: f32, dy: f32) -> Option<()> {
        self.pen = [self.pen[0] + dx, self.pen[1] + dy];
        self.open = true;
        self.part(Part::Move(self.pen))
    }

    fn line_by(&mut self, dx: f32, dy: f32) -> Option<()> {
        if !self.open {
            self.move_by(0.0, 0.0)?;
        }
        self.pen = [self.pen[0] + dx, self.pen[1] + dy];
        self.part(Part::Line(self.pen))
    }

    fn curve_by(&mut self, d: [f32; 6]) -> Option<()> {
        if !self.open {
            self.move_by(0.0, 0.0)?;
        }
        let a = [self.pen[0] + d[0], self.pen[1] + d[1]];
        let b = [a[0] + d[2], a[1] + d[3]];
        self.pen = [b[0] + d[4], b[1] + d[5]];
        self.part(Part::Cubic(a, b, self.pen))
    }

    /// An operator that draws, with the whole stack for its operands.
    fn draw(&mut self, op: u8) -> Option<()> {
        match op {
            21 => self.take_width(self.stack.len() > 2),
            22 | 4 => self.take_width(self.stack.len() > 1),
            _ => {}
        }
        let stack = std::mem::take(&mut self.stack);
        let v = &stack[..];
        match op {
            21 => self.move_by(*v.first()?, *v.get(1)?)?,
            22 => self.move_by(*v.first()?, 0.0)?,
            4 => self.move_by(0.0, *v.first()?)?,
            5 => v.as_chunks().0.iter().try_for_each(|&[x, y]| self.line_by(x, y))?,
            6 | 7 => v.iter().enumerate().try_for_each(|(i, &d)| {
                let across = (i % 2 == 0) == (op == 6);
                if across { self.line_by(d, 0.0) } else { self.line_by(0.0, d) }
            })?,
            8 => self.curves(v)?,
            // Curves then a line, lines then a curve.
            24 => {
                let (curves, line) = v.split_at_checked(v.len().checked_sub(2)?)?;
                self.curves(curves)?;
                self.line_by(line[0], line[1])?;
            }
            25 => {
                let (lines, curve) = v.split_at_checked(v.len().checked_sub(6)?)?;
                lines.as_chunks().0.iter().try_for_each(|&[x, y]| self.line_by(x, y))?;
                self.curves(curve)?;
            }
            // Curves that start and end upright (26) or level (27), the first one's other way given when it has one.
            26 | 27 => {
                let (mut other, v) = if v.len() % 4 == 1 { (v[0], &v[1..]) } else { (0.0, v) };
                for c in v.as_chunks::<4>().0 {
                    let first = std::mem::take(&mut other);
                    self.curve_by(if op == 26 {
                        [first, c[0], c[1], c[2], 0.0, c[3]]
                    } else {
                        [c[0], first, c[1], c[2], c[3], 0.0]
                    })?;
                }
            }
            // Curves by turns level then upright; the last one's end may go both ways.
            30 | 31 => {
                let count = v.len() / 4;
                for (i, c) in v.as_chunks::<4>().0.iter().enumerate() {
                    let last = if i + 1 == count && v.len() % 4 == 1 { v[v.len() - 1] } else { 0.0 };
                    self.curve_by(if (i % 2 == 0) == (op == 31) {
                        [c[0], 0.0, c[1], c[2], last, c[3]]
                    } else {
                        [0.0, c[0], c[1], c[2], c[3], last]
                    })?;
                }
            }
            _ => {}
        }
        self.stack = stack;
        self.stack.clear();
        Some(())
    }

    fn curves(&mut self, v: &[f32]) -> Option<()> {
        v.as_chunks().0.iter().try_for_each(|&curve| self.curve_by(curve))
    }

    /// The operators of two bytes: the flexes, and arithmetic.
    fn escaped(&mut self, op: u8) -> Option<()> {
        if let 34..=37 = op {
            let stack = std::mem::take(&mut self.stack);
            let v = |i: usize| stack.get(i).copied();
            let (a, b) = match op {
                34 => ([v(0)?, 0.0, v(1)?, v(2)?, v(3)?, 0.0], [v(4)?, 0.0, v(5)?, -v(2)?, v(6)?, 0.0]),
                35 => ([v(0)?, v(1)?, v(2)?, v(3)?, v(4)?, v(5)?], [v(6)?, v(7)?, v(8)?, v(9)?, v(10)?, v(11)?]),
                36 => {
                    let back = -(v(1)? + v(3)? + v(7)?);
                    ([v(0)?, v(1)?, v(2)?, v(3)?, v(4)?, 0.0], [v(5)?, 0.0, v(6)?, v(7)?, v(8)?, back])
                }
                _ => {
                    let dx = v(0)? + v(2)? + v(4)? + v(6)? + v(8)?;
                    let dy = v(1)? + v(3)? + v(5)? + v(7)? + v(9)?;
                    let (x, y) = if dx.abs() > dy.abs() { (v(10)?, -dy) } else { (-dx, v(10)?) };
                    ([v(0)?, v(1)?, v(2)?, v(3)?, v(4)?, v(5)?], [v(6)?, v(7)?, v(8)?, v(9)?, x, y])
                }
            };
            self.curve_by(a)?;
            return self.curve_by(b);
        }
        let mut pop = || self.stack.pop();
        let truth = |b: bool| if b { 1.0 } else { 0.0 };
        let value = match op {
            3 => truth((pop()? != 0.0) & (pop()? != 0.0)),
            4 => truth((pop()? != 0.0) | (pop()? != 0.0)),
            5 => truth(pop()? == 0.0),
            9 => pop()?.abs(),
            10 => pop()? + pop()?,
            11 => -pop()? + pop()?,
            12 => {
                let by = pop()?;
                pop()? / by
            }
            14 => -pop()?,
            15 => truth(pop()? == pop()?),
            18 => {
                pop()?;
                return Some(());
            }
            20 => {
                let (at, value) = (pop()? as usize, pop()?);
                *self.kept.get_mut(at)? = value;
                return Some(());
            }
            21 => {
                let at = pop()? as usize;
                *self.kept.get(at)?
            }
            22 => {
                let (b, a, no, yes) = (pop()?, pop()?, pop()?, pop()?);
                if a <= b { yes } else { no }
            }
            // (A random number: the same each time, a glyph is drawn once.)
            23 => 0.5,
            24 => pop()? * pop()?,
            26 => pop()?.max(0.0).sqrt(),
            27 => *self.stack.last()?,
            28 => {
                let (b, a) = (pop()?, pop()?);
                self.stack.push(b);
                a
            }
            29 => {
                let back = pop()?.max(0.0) as usize;
                *self.stack.get(self.stack.len().checked_sub(back.checked_add(1)?)?)?
            }
            30 => {
                let (by, count) = (pop()? as i32, pop()? as usize);
                let from = self.stack.len().checked_sub(count)?;
                if count > 0 {
                    self.stack[from..].rotate_right(by.rem_euclid(i32::try_from(count).ok()?) as usize);
                }
                return Some(());
            }
            _ => {
                self.stack.clear();
                return Some(());
            }
        };
        self.stack.push(value);
        (self.stack.len() <= 513).then_some(())
    }
}
