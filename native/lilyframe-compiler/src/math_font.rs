//! A font's OpenType MATH table (MathML Core §5), with what MathML layout reads of its glyphs: their character map,
//! their outlines' boxes (TrueType `glyf`), advances, italic corrections and top accent attachments, ported from the
//! C# `LilyMathFont`. Values are in font units (`units_per_em`). Read once per file (a collection's face as
//! `path#index`); None for a face without a MATH table.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// The OpenType MATH table's constants, in their order (MathConstants; the C# `MathConstant`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum MathConstant {
    ScriptPercentScaleDown,
    ScriptScriptPercentScaleDown,
    DelimitedSubFormulaMinHeight,
    DisplayOperatorMinHeight,
    MathLeading,
    AxisHeight,
    AccentBaseHeight,
    FlattenedAccentBaseHeight,
    SubscriptShiftDown,
    SubscriptTopMax,
    SubscriptBaselineDropMin,
    SuperscriptShiftUp,
    SuperscriptShiftUpCramped,
    SuperscriptBottomMin,
    SuperscriptBaselineDropMax,
    SubSuperscriptGapMin,
    SuperscriptBottomMaxWithSubscript,
    SpaceAfterScript,
    UpperLimitGapMin,
    UpperLimitBaselineRiseMin,
    LowerLimitGapMin,
    LowerLimitBaselineDropMin,
    StackTopShiftUp,
    StackTopDisplayStyleShiftUp,
    StackBottomShiftDown,
    StackBottomDisplayStyleShiftDown,
    StackGapMin,
    StackDisplayStyleGapMin,
    StretchStackTopShiftUp,
    StretchStackBottomShiftDown,
    StretchStackGapAboveMin,
    StretchStackGapBelowMin,
    FractionNumeratorShiftUp,
    FractionNumeratorDisplayStyleShiftUp,
    FractionDenominatorShiftDown,
    FractionDenominatorDisplayStyleShiftDown,
    FractionNumeratorGapMin,
    FractionNumDisplayStyleGapMin,
    FractionRuleThickness,
    FractionDenominatorGapMin,
    FractionDenomDisplayStyleGapMin,
    SkewedFractionHorizontalGap,
    SkewedFractionVerticalGap,
    OverbarVerticalGap,
    OverbarRuleThickness,
    OverbarExtraAscender,
    UnderbarVerticalGap,
    UnderbarRuleThickness,
    UnderbarExtraDescender,
    RadicalVerticalGap,
    RadicalDisplayStyleVerticalGap,
    RadicalRuleThickness,
    RadicalExtraAscender,
    RadicalKernBeforeDegree,
    RadicalKernAfterDegree,
    RadicalDegreeBottomRaisePercent,
}

/// How many constants the table has (`MathConstant.Count`).
pub const MATH_CONSTANT_COUNT: usize = 56;

/// A glyph's outline box in font units (y up): its x and y minimums and maximums.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GlyphBox {
    pub x_min: i16,
    pub y_min: i16,
    pub x_max: i16,
    pub y_max: i16,
}

/// A part of a glyph assembly (GlyphPartRecord), in font units: its glyph, its start and end connectors' lengths, its
/// full advance in the stretch axis, and whether it is an extender (repeated as needed).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GlyphPart {
    pub glyph: u32,
    pub start: i32,
    pub end: i32,
    pub full: i32,
    pub extender: bool,
}

/// A glyph's assembly (GlyphAssembly): its italic correction (font units) and its parts, bottom to top or left to right.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GlyphAssembly {
    pub italic: i16,
    pub parts: Vec<GlyphPart>,
}

/// One variant of a stretchy glyph: its glyph, its ink's extent in the construction's axis (font units, 0 without an
/// outline), and the largest such extent of it and the variants before it (what a search for the first variant
/// reaching a size bisects).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StretchVariant {
    pub glyph: u32,
    pub extent: i32,
    pub reach: i32,
}

/// What stretching a glyph in an axis reads of the MATH table, read once per glyph and axis (security audit F1: a
/// forged construction of 65,535 variants was read again, and each variant's outline box, for every operator).
#[derive(Debug, PartialEq, Eq)]
pub struct Stretchy {
    /// `construction`'s variants, smallest first.
    pub variants: Vec<StretchVariant>,
    /// `assembly`.
    pub assembly: Option<GlyphAssembly>,
    /// The largest advance of the glyph, its variants and its construction's parts (`preferred_width` in the block axis).
    pub widest: i32,
}

/// The cached constructions of a font and how many variants and parts they hold together.
#[derive(Default)]
struct StretchyCache {
    glyphs: HashMap<(u32, bool), Arc<Stretchy>>,
    held: usize,
}

/// At most that many variants and parts cached per font (12 to 20 bytes each): a forged table can give thousands of
/// glyphs constructions of 65,535 variants (overlapping records); past it a construction is read each time, as before.
const STRETCHY_CACHE_LIMIT: usize = 1 << 20;

/// A face's MATH table and the glyph data MathML layout reads (the C# `LilyMathFont`).
pub struct MathFont {
    stretchy: Mutex<StretchyCache>,
    strikes: Vec<Strike>,
    data: Vec<u8>,
    loca: usize,
    glyf: usize,
    hmtx: usize,
    number_of_h_metrics: i64,
    glyph_count: i64,
    long_loca: bool,
    cmap12: usize,
    cmap4: usize,
    italics: usize,
    top_accents: usize,
    variants: usize,
    constants: [i16; MATH_CONSTANT_COUNT],
    pub units_per_em: i32,
    /// The x-height (OS/2 `sxHeight`, version 2 and later; 0 without), in font units: what `ex` is.
    pub x_height: i32,
}

/// Bytes read big-endian; None out of the data (the C# throws, and its readers give up).
struct Reader<'a>(&'a [u8]);

/// A sparse, square bitmap strike. The glyph offsets and the image data
/// stay in their own table bounds even for a malformed embedded font.
struct Strike {
    size: u8,
    entries: std::ops::Range<usize>,
    images: std::ops::Range<usize>,
}

impl Strike {
    /// OpenType EBLC index format 4 and EBDT small glyph metrics (formats 1
    /// and 2). Other encodings and fractional sizes keep the outline metrics.
    fn read(data: &[u8], index: std::ops::Range<usize>, images: std::ops::Range<usize>) -> Vec<Self> {
        let r = Reader(&data[index.clone()]);
        let Some(count @ 1..=1024) = r.u32(4) else { return Vec::new() };
        if r.u32(0) != Some(0x0002_0000) {
            return Vec::new();
        }
        let mut strikes: Vec<_> = (0..count as usize).filter_map(|i| {
            let record = 8 + 48 * i;
            let &size = r.0.get(record + 44)?;
            // Only a single, sparse subtable per strike is supported here.
            if size == 0 || *r.0.get(record + 45)? != size || r.u32(record + 8)? != 1 {
                return None;
            }
            let array = offset(r.u32(record)?)?;
            let table = array.checked_add(offset(r.u32(array.checked_add(4)?)?)?)?;
            let sub = Reader(r.0.get(table..)?);
            if sub.u16(0)? != 4 || !matches!(sub.u16(2)?, 1 | 2) {
                return None;
            }
            let image = images.start.checked_add(offset(sub.u32(4)?)?)?;
            let n = sub.u32(8)? as usize;
            if n > 65536 || image >= images.end || sub.0.len() < 12 + 4 * (n + 1) {
                return None;
            }
            let entries = index.start + table + 12;
            Some(Self { size, entries: entries..entries + 4 * (n + 1), images: image..images.end })
        }).collect();
        strikes.sort_unstable_by_key(|s| s.size);
        strikes
    }

    fn ink(&self, data: &[u8], glyph: u32) -> Option<(f64, f64)> {
        let entries = Reader(data.get(self.entries.clone())?);
        let (mut low, mut high) = (0, entries.0.len() / 4 - 1);
        while low < high {
            let i = (low + high) / 2;
            match (entries.u16(i * 4)? as u32).cmp(&glyph) {
                std::cmp::Ordering::Less => low = i + 1,
                std::cmp::Ordering::Greater => high = i,
                std::cmp::Ordering::Equal => {
                    let start = entries.u16(i * 4 + 2)? as usize;
                    let end = entries.u16(i * 4 + 6)? as usize;
                    let image = data.get(self.images.clone())?.get(start..end)?;
                    let &[height, _, _, top, _, ..] = image else { return None };
                    let ascent = f64::from(top as i8);
                    return Some((ascent, f64::from(height) - ascent));
                }
            }
        }
        None
    }
}

impl Reader<'_> {
    fn u16(&self, at: usize) -> Option<i64> {
        Some(u16::from_be_bytes(self.0.get(at..at.checked_add(2)?)?.try_into().ok()?) as i64)
    }
    fn i16(&self, at: usize) -> Option<i16> {
        Some(i16::from_be_bytes(self.0.get(at..at.checked_add(2)?)?.try_into().ok()?))
    }
    fn u32(&self, at: usize) -> Option<u32> {
        Some(u32::from_be_bytes(self.0.get(at..at.checked_add(4)?)?.try_into().ok()?))
    }
    fn tag(&self, at: usize) -> Option<[u8; 4]> {
        self.0.get(at..at.checked_add(4)?)?.try_into().ok()
    }
}

/// An offset as the C# keeps it, `(int)U32(...)`: one past `i32::MAX` is negative there and reads nothing.
fn offset(v: u32) -> Option<usize> {
    (v <= i32::MAX as u32).then_some(v as usize)
}

/// The cmap's Windows Unicode subtables: the last full-repertoire format 12 one and the last BMP format 4 one (0 for
/// none).
fn unicode_subtables(r: &Reader, cmap: usize) -> Option<(usize, usize)> {
    let (mut cmap12, mut cmap4) = (0, 0);
    for i in 0..r.u16(cmap + 2)? as usize {
        let record = cmap + 4 + 8 * i;
        let subtable = cmap + offset(r.u32(record + 4)?)?;
        let (platform, encoding, format) = (r.u16(record)?, r.u16(record + 2)?, r.u16(subtable)?);
        if platform == 3 && encoding == 10 && format == 12 {
            cmap12 = subtable;
        } else if platform == 3 && encoding == 1 && format == 4 {
            cmap4 = subtable;
        }
    }
    Some((cmap12, cmap4))
}

impl MathFont {
    fn parse(data: Vec<u8>, face: usize) -> Option<MathFont> {
        let r = Reader(&data);
        let base = if &r.tag(0)? == b"ttcf" { offset(r.u32(12 + 4 * face)?)? } else { 0 };
        let count = r.u16(base + 4)? as usize;
        let mut tables: HashMap<[u8; 4], usize> = HashMap::new();
        let (mut bitmap_index, mut bitmap_data) = (None, None);
        for i in 0..count {
            let record = base + 12 + 16 * i;
            let tag = r.tag(record)?;
            let start = offset(r.u32(record + 8)?)?;
            if matches!(&tag, b"EBLC" | b"EBDT") {
                let end = r.u32(record + 12).and_then(|len| start.checked_add(len as usize));
                let span = end.filter(|&end| end <= data.len()).map(|end| start..end);
                if &tag == b"EBLC" { bitmap_index = span } else { bitmap_data = span }
            }
            tables.insert(tag, start);
        }
        let strikes = bitmap_index.zip(bitmap_data).map_or_else(Vec::new, |(a, b)| Strike::read(&data, a, b));
        let table = |tag: &[u8; 4]| tables.get(tag).copied();
        let head = table(b"head")?;
        let math = table(b"MATH")?;
        let units_per_em = r.u16(head + 18)? as i32;
        // No scale from font units (security audit F2): not a math font.
        if units_per_em == 0 {
            return None;
        }
        let mut x_height = 0;
        if let Some(os2) = table(b"OS/2")
            && r.u16(os2)? >= 2
        {
            x_height = r.i16(os2 + 86)? as i32;
        }
        let long_loca = r.i16(head + 50)? != 0;
        let glyph_count = r.u16(table(b"maxp")? + 4)?;
        let number_of_h_metrics = r.u16(table(b"hhea")? + 34)?;
        let (loca, glyf, hmtx) = (table(b"loca")?, table(b"glyf")?, table(b"hmtx")?);
        let (cmap12, cmap4) = unicode_subtables(&r, table(b"cmap")?)?;
        // MATH: its constants (four integers, then value records, then the degree's raise), its glyph info.
        let constants_at = math + r.u16(math + 4)? as usize;
        let glyph_info = math + r.u16(math + 6)? as usize;
        let mut constants = [0i16; MATH_CONSTANT_COUNT];
        constants[MathConstant::ScriptPercentScaleDown as usize] = r.i16(constants_at)?;
        constants[MathConstant::ScriptScriptPercentScaleDown as usize] = r.i16(constants_at + 2)?;
        constants[MathConstant::DelimitedSubFormulaMinHeight as usize] = r.u16(constants_at + 4)? as u16 as i16;
        constants[MathConstant::DisplayOperatorMinHeight as usize] = r.u16(constants_at + 6)? as u16 as i16;
        let leading = MathConstant::MathLeading as usize;
        let raise = MathConstant::RadicalDegreeBottomRaisePercent as usize;
        for (i, constant) in constants.iter_mut().enumerate().take(raise).skip(leading) {
            *constant = r.i16(constants_at + 8 + 4 * (i - leading))?;
        }
        constants[raise] = r.i16(constants_at + 8 + 4 * (raise - leading))?;
        let italics = if r.u16(glyph_info)? == 0 { 0 } else { glyph_info + r.u16(glyph_info)? as usize };
        let top_accents = if r.u16(glyph_info + 2)? == 0 { 0 } else { glyph_info + r.u16(glyph_info + 2)? as usize };
        let variants = if r.u16(math + 8)? == 0 { 0 } else { math + r.u16(math + 8)? as usize };
        Some(MathFont {
            strikes,
            stretchy: Mutex::new(StretchyCache::default()),
            data,
            loca,
            glyf,
            hmtx,
            number_of_h_metrics,
            glyph_count,
            long_loca,
            cmap12,
            cmap4,
            italics,
            top_accents,
            variants,
            constants,
            units_per_em,
            x_height,
        })
    }

    fn r(&self) -> Reader<'_> {
        Reader(&self.data)
    }

    /// The MATH font of a file (`path#index` for a collection's face), read once; None without one (the C#
    /// `LilyMathFont.Load`, its cache keyed ignoring case).
    pub fn load(path: &str) -> Option<Arc<MathFont>> {
        static CACHE: OnceLock<Mutex<HashMap<String, Option<Arc<MathFont>>>>> = OnceLock::new();
        let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
        let key = crate::compiler::lower_invariant(path);
        if let Some(found) = cache.lock().unwrap().get(&key) {
            return found.clone();
        }
        let (mut file, mut face) = (path, 0usize);
        if let Some(hash) = path.rfind('#').filter(|&h| h > 0) {
            let digits = &path[hash + 1..];
            // int.TryParse with NumberStyles.None: digits only, within an int.
            if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
                && let Ok(index) = digits.parse::<i32>()
            {
                (file, face) = (&path[..hash], index as usize);
            }
        }
        let font = std::fs::read(file).ok().and_then(|data| MathFont::parse(data, face)).map(Arc::new);
        cache.lock().unwrap().entry(key).or_insert(font).clone()
    }

    /// A font's MATH table from its bytes (a collection's face `face`), not cached; None without one or for data it
    /// cannot read (the C# `LilyMathFont.FromData`).
    pub fn from_data(data: Vec<u8>, face: usize) -> Option<Arc<MathFont>> {
        MathFont::parse(data, face).map(Arc::new)
    }

    /// A MATH constant, in font units (the two percentages and the degree's raise as percents).
    pub fn get(&self, constant: MathConstant) -> i16 {
        self.constants[constant as usize]
    }

    /// At a bitmap size, use the glyph's strike metrics when present and
    /// pixel-align an outline otherwise. At other sizes keep fractional ink.
    pub(crate) fn strike_ink(&self, size: f64, glyph: u32, ink: (f64, f64)) -> Option<(f64, f64)> {
        if size.fract() != 0.0 || !(1.0..=255.0).contains(&size) {
            return None;
        }
        let index = self.strikes.binary_search_by_key(&(size as u8), |s| s.size).ok()?;
        Some(self.strikes[index].ink(&self.data, glyph).unwrap_or((ink.0.round(), ink.1.round())))
    }

    /// The glyph of a code point (0 when the font has none).
    pub fn glyph(&self, codepoint: u32) -> u32 {
        self.glyph_of(codepoint as i64).unwrap_or(0)
    }

    fn glyph_of(&self, codepoint: i64) -> Option<u32> {
        if self.cmap12 != 0 {
            return self.cmap12_glyph(codepoint);
        }
        if self.cmap4 != 0 && codepoint <= 0xFFFF {
            return self.cmap4_glyph(codepoint);
        }
        Some(0)
    }

    /// The glyph of a code point in the format 12 subtable: its group found by halving.
    fn cmap12_glyph(&self, codepoint: i64) -> Option<u32> {
        let r = self.r();
        let groups = r.u32(self.cmap12 + 12)? as i64;
        let (mut low, mut high) = (0i64, groups - 1);
        while low <= high {
            let middle = (low + high) / 2;
            let group = self.cmap12 + 16 + 12 * middle as usize;
            let (start, end) = (r.u32(group)? as i64, r.u32(group + 4)? as i64);
            if codepoint < start {
                high = middle - 1;
            } else if codepoint > end {
                low = middle + 1;
            } else {
                return Some((r.u32(group + 8)? as i64 + codepoint - start) as u32);
            }
        }
        Some(0)
    }

    /// The glyph of a code point of the BMP in the format 4 subtable: the first segment that ends at or after it.
    fn cmap4_glyph(&self, codepoint: i64) -> Option<u32> {
        let r = self.r();
        let segments = (r.u16(self.cmap4 + 6)? / 2) as usize;
        let ends = self.cmap4 + 14;
        let starts = ends + 2 * segments + 2;
        let deltas = starts + 2 * segments;
        let ranges = deltas + 2 * segments;
        for i in 0..segments {
            if codepoint > r.u16(ends + 2 * i)? {
                continue;
            }
            let start = r.u16(starts + 2 * i)?;
            if codepoint < start {
                return Some(0);
            }
            let range = r.u16(ranges + 2 * i)? as usize;
            let delta = r.i16(deltas + 2 * i)? as i64;
            if range == 0 {
                return Some(((codepoint + delta) & 0xFFFF) as u32);
            }
            let glyph = r.u16(ranges + 2 * i + range + 2 * (codepoint - start) as usize)?;
            return Some(if glyph == 0 { 0 } else { ((glyph + delta) & 0xFFFF) as u32 });
        }
        Some(0)
    }

    /// A glyph's outline box (font units: y up), None for an empty glyph.
    pub fn bounds(&self, glyph: u32) -> Option<GlyphBox> {
        let g = glyph as i64;
        if g >= self.glyph_count {
            return None;
        }
        let r = self.r();
        let g = glyph as usize;
        let (start, end) = if self.long_loca {
            (offset(r.u32(self.loca + 4 * g)?)?, offset(r.u32(self.loca + 4 * g + 4)?)?)
        } else {
            (2 * r.u16(self.loca + 2 * g)? as usize, 2 * r.u16(self.loca + 2 * g + 2)? as usize)
        };
        if end <= start {
            return None;
        }
        let at = self.glyf + start;
        Some(GlyphBox { x_min: r.i16(at + 2)?, y_min: r.i16(at + 4)?, x_max: r.i16(at + 6)?, y_max: r.i16(at + 8)? })
    }

    /// A glyph's advance width (font units).
    pub fn advance(&self, glyph: u32) -> i32 {
        let g = glyph as i64;
        if g >= self.glyph_count {
            return 0;
        }
        let index = g.min(self.number_of_h_metrics - 1);
        if index < 0 {
            return 0;
        }
        self.r().u16(self.hmtx + 4 * index as usize).unwrap_or(0) as i32
    }

    /// A glyph's italic correction (MathItalicsCorrectionInfo), None without one.
    pub fn italic_correction(&self, glyph: u32) -> Option<i16> {
        self.glyph_value(self.italics, glyph)
    }

    /// A glyph's top accent attachment (MathTopAccentAttachment), None without one.
    pub fn top_accent_attachment(&self, glyph: u32) -> Option<i16> {
        self.glyph_value(self.top_accents, glyph)
    }

    fn glyph_value(&self, table: usize, glyph: u32) -> Option<i16> {
        if table == 0 {
            return None;
        }
        let r = self.r();
        let index = self.coverage_index(table + r.u16(table)? as usize, glyph)?;
        if index < 0 || index >= r.u16(table + 2)? {
            return None;
        }
        r.i16(table + 4 + 4 * index as usize)
    }

    /// A glyph's index in a coverage table, -1 when it is not covered (None for a table out of the data).
    fn coverage_index(&self, coverage: usize, glyph: u32) -> Option<i64> {
        let r = self.r();
        let glyph = glyph as i64;
        let count = r.u16(coverage + 2)?;
        if r.u16(coverage)? == 1 {
            let (mut low, mut high) = (0i64, count - 1);
            while low <= high {
                let middle = (low + high) / 2;
                let value = r.u16(coverage + 4 + 2 * middle as usize)?;
                if glyph < value {
                    high = middle - 1;
                } else if glyph > value {
                    low = middle + 1;
                } else {
                    return Some(middle);
                }
            }
            return Some(-1);
        }
        for i in 0..count as usize {
            let record = coverage + 4 + 6 * i;
            let (start, end) = (r.u16(record)?, r.u16(record + 2)?);
            if glyph >= start && glyph <= end {
                return Some(r.u16(record + 4)? + glyph - start);
            }
        }
        Some(-1)
    }

    /// A glyph's stretchy construction (MathVariants, in the block axis or the inline one): its variants, smallest
    /// first (glyph, advance in that axis), and the parts of its assembly (none without one). Empty for a glyph that
    /// does not stretch.
    pub fn construction(&self, glyph: u32, inline: bool) -> (Vec<(u32, i32)>, Vec<u32>) {
        self.construction_of(glyph, inline).unwrap_or_default()
    }

    fn construction_of(&self, glyph: u32, inline: bool) -> Option<(Vec<(u32, i32)>, Vec<u32>)> {
        let (mut variants, mut parts) = (Vec::new(), Vec::new());
        if self.variants == 0 {
            return Some((variants, parts));
        }
        let r = self.r();
        let at = self.variants;
        let (vertical, horizontal) = (r.u16(at + 6)?, r.u16(at + 8)?);
        let coverage_offset = r.u16(at + if inline { 4 } else { 2 })?;
        let coverage = at + coverage_offset as usize;
        if coverage_offset == 0 {
            return Some((variants, parts));
        }
        let index = self.coverage_index(coverage, glyph)?;
        if index < 0 || index >= if inline { horizontal } else { vertical } {
            return Some((variants, parts));
        }
        let construction = at + r.u16(at + 10 + 2 * ((if inline { vertical } else { 0 }) + index) as usize)? as usize;
        let (assembly, count) = (r.u16(construction)?, r.u16(construction + 2)?);
        for i in 0..count as usize {
            variants.push((r.u16(construction + 4 + 4 * i)? as u32, r.u16(construction + 6 + 4 * i)? as i32));
        }
        if assembly != 0 {
            let at = construction + assembly as usize;
            let part_count = r.u16(at + 4)?;
            for i in 0..part_count as usize {
                parts.push(r.u16(at + 6 + 10 * i)? as u32);
            }
        }
        Some((variants, parts))
    }

    /// MathVariants' minConnectorOverlap: how much two parts of an assembly overlap at least (font units; 0 without
    /// MathVariants).
    pub fn min_connector_overlap(&self) -> i32 {
        if self.variants == 0 { 0 } else { self.r().u16(self.variants).unwrap_or(0) as i32 }
    }

    /// A glyph's assembly in the block axis or the inline one (GlyphAssembly): its italic correction and its parts,
    /// bottom to top or left to right; None for a glyph without one.
    pub fn assembly(&self, glyph: u32, inline: bool) -> Option<GlyphAssembly> {
        if self.variants == 0 {
            return None;
        }
        let r = self.r();
        let at = self.variants;
        let (vertical, horizontal) = (r.u16(at + 6)?, r.u16(at + 8)?);
        let coverage_offset = r.u16(at + if inline { 4 } else { 2 })?;
        if coverage_offset == 0 {
            return None;
        }
        let index = self.coverage_index(at + coverage_offset as usize, glyph)?;
        if index < 0 || index >= if inline { horizontal } else { vertical } {
            return None;
        }
        let construction = at + r.u16(at + 10 + 2 * ((if inline { vertical } else { 0 }) + index) as usize)? as usize;
        let assembly = r.u16(construction)?;
        if assembly == 0 {
            return None;
        }
        let at = construction + assembly as usize;
        let italic = r.i16(at)?;
        let mut parts = Vec::new();
        for i in 0..r.u16(at + 4)? as usize {
            let part = at + 6 + 10 * i;
            parts.push(GlyphPart {
                glyph: r.u16(part)? as u32,
                start: r.u16(part + 2)? as i32,
                end: r.u16(part + 4)? as i32,
                full: r.u16(part + 6)? as i32,
                extender: r.u16(part + 8)? & 1 != 0,
            });
        }
        Some(GlyphAssembly { italic, parts })
    }

    /// A block-stretchy glyph's preferred inline size (MathML Core §5.3.1): the largest advance of its variants and
    /// its assembly's parts (and its own), in font units; its own advance when it does not stretch.
    pub fn preferred_width(&self, glyph: u32) -> i32 {
        self.stretchy(glyph, false).widest
    }

    /// What stretching a glyph in the block axis or the inline one reads (its variants with their ink, its assembly, its
    /// widest advance), read once and kept (within `STRETCHY_CACHE_LIMIT`).
    pub fn stretchy(&self, glyph: u32, inline: bool) -> Arc<Stretchy> {
        if let Some(found) = self.stretchy.lock().unwrap_or_else(|e| e.into_inner()).glyphs.get(&(glyph, inline)) {
            return found.clone();
        }
        let (construction, parts) = self.construction(glyph, inline);
        let mut widest = self.advance(glyph);
        let mut reach = i32::MIN;
        let mut variants = Vec::with_capacity(construction.len());
        for (variant, _) in construction {
            let extent = self
                .bounds(variant)
                .map_or(0, |b| if inline { b.x_max as i32 - b.x_min as i32 } else { b.y_max as i32 - b.y_min as i32 });
            reach = reach.max(extent);
            widest = widest.max(self.advance(variant));
            variants.push(StretchVariant { glyph: variant, extent, reach });
        }
        for &part in &parts {
            widest = widest.max(self.advance(part));
        }
        let assembly = self.assembly(glyph, inline);
        let size = variants.len() + parts.len() + assembly.as_ref().map_or(0, |a| a.parts.len()) + 1;
        let stretchy = Arc::new(Stretchy { variants, assembly, widest });
        let mut cache = self.stretchy.lock().unwrap_or_else(|e| e.into_inner());
        if cache.held + size <= STRETCHY_CACHE_LIMIT {
            cache.held += size;
            cache.glyphs.insert((glyph, inline), stretchy.clone());
        }
        stretchy
    }

    /// How many variants and parts the font's constructions cache holds (tests).
    pub fn stretchy_cached(&self) -> usize {
        self.stretchy.lock().unwrap_or_else(|e| e.into_inner()).held
    }
}

impl Stretchy {
    /// The first variant whose ink, at `k` pixels a font unit, reaches `target` (its index), None when none does: the
    /// variants' running maximum bisected, as the scan of each variant in turn would find (an extent times a positive
    /// `k` rises with the extent); scanned for any other `k`.
    pub fn first_reaching(&self, k: f64, target: f64) -> Option<usize> {
        let reaches = |extent: i32| extent as f64 * k >= target;
        if k > 0.0 && k.is_finite() {
            let at = self.variants.partition_point(|v| !reaches(v.reach));
            (at < self.variants.len()).then_some(at)
        } else {
            self.variants.iter().position(|v| reaches(v.extent))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Strike;

    #[test]
    fn sparse_strike_reads_only_complete_glyph_metrics_inside_both_tables() {
        let mut bytes = vec![0u8; 90];
        bytes[1] = 2;  // EBLC 2.0
        bytes[7] = 1;  // one strike
        bytes[11] = 56;
        bytes[19] = 1; // one subtable
        bytes[52..54].copy_from_slice(&[16, 16]);
        bytes[63] = 8; // subtable at 56 + 8
        bytes[65] = 4;
        bytes[67] = 1;
        bytes[75] = 1; // one entry and a sentinel
        bytes[76..84].copy_from_slice(&[0, 7, 0, 0, 255, 255, 0, 6]);
        bytes[84..90].copy_from_slice(&[10, 7, 1, 9, 8, 0]);
        let strike = Strike::read(&bytes, 0..84, 84..90);
        assert_eq!(strike.len(), 1);
        assert_eq!(strike[0].ink(&bytes, 7), Some((9.0, 1.0)));
        assert_eq!(strike[0].ink(&bytes, 6), None);
        assert_eq!(strike[0].ink(&bytes, 65535), None);
        assert!(Strike::read(&bytes, 0..83, 84..90).is_empty());
        let short = Strike::read(&bytes, 0..84, 84..88);
        assert_eq!(short[0].ink(&bytes, 7), None);
        bytes[8..12].fill(255);
        assert!(Strike::read(&bytes, 0..84, 84..90).is_empty());
        bytes[8..12].copy_from_slice(&56_u32.to_be_bytes());
        bytes[72..76].fill(255);
        assert!(Strike::read(&bytes, 0..84, 84..90).is_empty());
    }
}
