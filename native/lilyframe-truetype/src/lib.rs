//! A font file read as a browser lays text out with it (the C# host's TrueTypeMetrics and TrueTypeKerning): unhinted
//! fractional advances from `hmtx` (whole pixels at the sizes the font has embedded bitmaps for, as Edge measures them:
//! `gdi_classic`), line metrics rounded as Chromium rounds them (`OS/2` win metrics unless
//! USE_TYPO_METRICS, `hhea` otherwise), the Unicode `cmap` (formats 12 and 4), and kerning from GPOS PairPos (the
//! `kern` feature of the Latin or default script), or the old `kern` table.
//!
//! One reader for the three crates that set text: the HTML/CSS compiler, the host and the SVG engine (each names it in
//! its own `truetype` module, with the `Measure` it measures by), so that a font from a page is parsed by one code
//! whichever crate reads it. No dependency.

use std::collections::HashMap;
use std::marker::PhantomData;

/// What the crates that read fonts measure differently, a type of each: `Fractional` (the compiler, the SVG engine) and
/// `Edge` (the host).
pub trait Measure {
    /// Whether `TrueType::glyph`, and the kerning pairs through it, give a glyph code point's glyph
    /// (`glyph_code_point`) before the character map's. `has` and `advance` take glyph code points either way.
    const NAMED_GLYPHS: bool = false;
    /// Whether an advance is a whole number of pixels at the sizes Edge measures the font as GDI did
    /// (`TrueType::gdi_classic`); without, the bitmap strikes, `gasp` and `name` tables are not read at all and
    /// `gdi_classic` is false at every size.
    const GDI_CLASSIC: bool = false;
    /// The largest font file `TrueType::load` reads, its length asked first; None for no bound.
    const MAX_FILE: Option<u64> = None;
}

/// The HTML/CSS compiler's measure and the SVG engine's: unhinted fractional advances; a glyph code point is measured
/// but not kerned; no bound on a file's length.
pub enum Fractional {}

impl Measure for Fractional {}

/// The host's measure, as Edge sets text: whole pixels at the sizes of a font's bitmap strikes, glyph code points
/// kerned as characters, files of at most `MAX_FONT_FILE`.
pub enum Edge {}

impl Measure for Edge {
    const NAMED_GLYPHS: bool = true;
    const GDI_CLASSIC: bool = true;
    const MAX_FILE: Option<u64> = Some(MAX_FONT_FILE);
}

pub struct TrueType<M: Measure> {
    pub units_per_em: u16,
    /// The width of the box every glyph fits in (head's xMax - xMin), in font units: Chromium's maximum character width
    /// on Windows, which sizes a text field (`size`).
    pub box_width: u32,
    /// OS/2's sxHeight (version 2 and later), in font units: what CSS's `ex` is. 0 where the font does not say it.
    pub x_height: i16,
    advances: Vec<u16>,
    glyphs: CharacterMap,
    vertical: Vertical,
    kerning: Kerning,
    /// The sizes (1 to 255 pixels per em, a bit each) Edge measures it at in whole pixels (`gdi_sizes`), found once
    /// when the font is read: `gdi_classic` reads a bit.
    gdi: [u64; 4],
    measure: PhantomData<M>,
}

/// The sizes of a font's embedded bitmap strikes as Skia counts them (`has_bitmap_strike`): square ones of more than
/// three glyphs.
fn bitmap_strikes(eblc: &[u8]) -> Vec<u8> {
    let mut strikes = Vec::new();
    let (Some(0x0002_0000), Some(count)) = (u32_at(eblc, 0), u32_at(eblc, 4)) else { return strikes };
    if count > 1024 {
        return strikes;
    }
    for i in 0..count as usize {
        let at = 8 + 48 * i;
        let (Some(first), Some(last), Some(&[x, y])) = (u16_at(eblc, at + 40), u16_at(eblc, at + 42), eblc.get(at + 44..at + 46))
        else {
            break;
        };
        if x == y && last >= first + 3 {
            strikes.push(x);
        }
    }
    strikes
}

/// Whether a font's family (`name` table, name 1: the Windows Unicode record in English when there is one, else the
/// first Windows record, else the first Macintosh one) is one Blink asks no embedded bitmaps of
/// (`bitmap_glyphs_block_list.cc`, Chromium 158, BSD: Calibri and Courier New). The record is chosen by its rank
/// before any of its string is read, and the string compared where it lies: nothing is decoded nor allocated (the
/// audit of lily/edge-line-fit, M2: 4 096 records naming the same 64 KB took 0.9 s a font).
fn blocked_family(name: &[u8]) -> bool {
    let (Some(count), Some(strings)) = (u16_at(name, 2), u16_at(name, 4)) else { return false };
    // (rank, platform, the string's bytes)
    let mut found: Option<(u32, u32, &[u8])> = None;
    for i in 0..(count as usize).min(MAX_NAMES) {
        let at = 6 + 12 * i;
        let (Some(platform), Some(language), Some(id)) = (u16_at(name, at), u16_at(name, at + 4), u16_at(name, at + 6))
        else {
            break;
        };
        if id != 1 || !matches!(platform, 1 | 3) {
            continue;
        }
        // Windows, English (United States) first; then any Windows record; then Macintosh.
        let rank = match (platform, language) {
            (3, 0x0409) => 0,
            (3, _) => 1,
            _ => 2,
        };
        if found.is_some_and(|(best, ..)| rank >= best) {
            continue;
        }
        let (Some(length), Some(offset)) = (u16_at(name, at + 8), u16_at(name, at + 10)) else { break };
        let start = strings as usize + offset as usize;
        if let Some(bytes) = name.get(start..start + length as usize) {
            found = Some((rank, platform, bytes));
        }
    }
    let Some((_, platform, bytes)) = found else { return false };
    ["Calibri", "Courier New"].iter().any(|family| {
        if platform == 3 {
            // UTF-16, big-endian.
            bytes.len() == 2 * family.len()
                && bytes.chunks_exact(2).zip(family.bytes()).all(|(pair, letter)| pair[0] == 0 && pair[1] == letter)
        } else {
            bytes == family.as_bytes()
        }
    })
}

/// The most `name` records looked at for the family.
const MAX_NAMES: usize = 4096;

/// The sizes (pixels per em, 1 to 255: bit `ppem` of the four words) at which Skia measures a font as GDI did, from
/// its bitmap strikes and its `gasp` table (versions 0 and 1): a strike at that size, or anywhere in the size's
/// `gasp` range when that range is grid-fitted only (`GASP_GRIDFIT` alone; a range is from the one before's last size
/// plus one to its own last size, the first range a size is not past). One pass over the ranges, whatever their
/// number (the audit of lily/edge-line-fit, M1: 65 535 ranges were walked again for each advance, 100 µs each).
fn gdi_sizes(strikes: &[u8], gasp: &[u8]) -> [u64; 4] {
    let mut has = [0u64; 4];
    for &strike in strikes {
        has[usize::from(strike) / 64] |= 1 << (strike % 64);
    }
    let strike_in = |from: u32, to: u32| (from.max(1)..=to.min(255)).any(|ppem| has[ppem as usize / 64] >> (ppem % 64) & 1 != 0);
    let count = match (u16_at(gasp, 0), u16_at(gasp, 2)) {
        (Some(0 | 1), Some(count)) => count as usize,
        _ => 0,
    };
    let range = |index: usize| (index < count).then(|| (u16_at(gasp, 4 + 4 * index), u16_at(gasp, 6 + 4 * index))).and_then(|(last, flags)| Some((last?, flags?)));
    let mut sizes = [0u64; 4];
    // The first range a size is not past is not before the one of a smaller size: the ranges are walked once.
    let (mut index, mut first) = (0usize, 0u32);
    // Whether a strike lies in the current range, found once for it.
    let mut in_range: Option<bool> = None;
    for ppem in 1u32..=255 {
        let mut current = range(index);
        while let Some((last, _)) = current
            && ppem > last
        {
            first = last.saturating_add(1);
            index += 1;
            in_range = None;
            current = range(index);
        }
        let classic = match current {
            // Grid-fitted only: the whole range counts.
            Some((last, 1)) => *in_range.get_or_insert_with(|| strike_in(first, last)),
            _ => strike_in(ppem, ppem),
        };
        if classic {
            sizes[ppem as usize / 64] |= 1 << (ppem % 64);
        }
    }
    sizes
}

#[derive(Debug, Clone, Copy, Default)]
struct Vertical {
    hhea_ascender: i32,
    hhea_descender: i32,
    hhea_line_gap: i32,
    win_ascent: i32,
    win_descent: i32,
    typo_ascender: i32,
    typo_descender: i32,
    typo_line_gap: i32,
    use_typo: bool,
}

fn u16_at(d: &[u8], at: usize) -> Option<u32> {
    Some(u16::from_be_bytes(d.get(at..at + 2)?.try_into().ok()?) as u32)
}

fn i16_at(d: &[u8], at: usize) -> Option<i32> {
    Some(i16::from_be_bytes(d.get(at..at + 2)?.try_into().ok()?) as i32)
}

fn u32_at(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(d.get(at..at + 4)?.try_into().ok()?))
}

/// A code point of Supplementary Private Use Area-B from U+100000 that names a glyph: U+100000 + n is glyph n (MathML's
/// glyph variants, which no code point maps to; the engine draws them so, the C# TrueTypeMetrics measures them so).
pub fn glyph_code_point(c: u32) -> Option<u32> {
    (0x10_0000..=0x10_FFFD).contains(&c).then(|| c - 0x10_0000)
}

/// The largest font file read (256 MB, as lilyframe-svg's `MAX_IN_MEMORY`): a larger one is not loaded. The check of
/// main after the merge of 26/11, F-1: `load` read a file whole without a bound, so a page whose font named a file of
/// several GB held all of it in memory, once a face it named (`#0`, `#1`...).
pub const MAX_FONT_FILE: u64 = 256 << 20;

/// A font path as this platform opens it: as it is on Windows; elsewhere its separators as `/` (the compiler's
/// `site::os_path`, which names the files fonts are loaded from).
fn os_path(path: &str) -> std::borrow::Cow<'_, str> {
    if cfg!(windows) { std::borrow::Cow::Borrowed(path) } else { std::borrow::Cow::Owned(path.replace('\\', "/")) }
}

impl<M: Measure> TrueType<M> {
    /// A font file, or a collection's face named "path#index" (msyh.ttc#1: the C# host's TrueTypeMetrics.Load). None for
    /// a file larger than the measure's `MAX_FILE` (its length asked first: nothing of it is read).
    pub fn load(path: &str) -> Option<Self> {
        let (file, face) = split_face(path);
        let file = os_path(&file);
        if let Some(max) = M::MAX_FILE
            && std::fs::metadata(&*file).ok()?.len() > max
        {
            return None;
        }
        Self::parse_face(&std::fs::read(&*file).ok()?, face)
    }

    pub fn parse(font: &[u8]) -> Option<Self> {
        Self::parse_face(font, 0)
    }

    /// A single font, or face `face` of a collection ('ttcf': its tables at the face's offset).
    pub fn parse_face(font: &[u8], face: usize) -> Option<Self> {
        let at = if u32_at(font, 0)? == 0x7474_6366 {
            if face >= u32_at(font, 8)? as usize {
                return None;
            }
            u32_at(font, 12 + 4 * face)? as usize
        } else {
            0
        };
        let version = u32_at(font, at)?;
        if !matches!(version, 0x0001_0000 | 0x7472_7565 | 0x4F54_544F) {
            return None;
        }
        let count = u16_at(font, at + 4)? as usize;
        let mut tables: HashMap<[u8; 4], (usize, usize)> = HashMap::new();
        for i in 0..count {
            let record = at + 12 + 16 * i;
            let tag: [u8; 4] = font.get(record..record + 4)?.try_into().ok()?;
            tables.insert(tag, (u32_at(font, record + 8)? as usize, u32_at(font, record + 12)? as usize));
        }
        let table = |tag: &[u8; 4]| -> Option<&[u8]> {
            let &(offset, len) = tables.get(tag)?;
            font.get(offset..offset.checked_add(len)?)
        };
        let head = table(b"head")?;
        let units_per_em = u16_at(head, 18)? as u16;
        if !(16..=16384).contains(&units_per_em) {
            return None;
        }
        let box_width = (i16_at(head, 40).unwrap_or(0) as i32 - i16_at(head, 36).unwrap_or(0) as i32).max(0) as u32;
        let hhea = table(b"hhea")?;
        let metric_count = u16_at(hhea, 34)? as usize;
        let hmtx = table(b"hmtx")?;
        if metric_count == 0 || hmtx.len() < metric_count * 4 {
            return None;
        }
        let advances: Vec<u16> = (0..metric_count).map(|i| u16_at(hmtx, 4 * i).unwrap_or(0) as u16).collect();
        let mut vertical = Vertical {
            hhea_ascender: i16_at(hhea, 4)?,
            hhea_descender: i16_at(hhea, 6)?,
            hhea_line_gap: i16_at(hhea, 8)?,
            ..Vertical::default()
        };
        if let Some(os2) = table(b"OS/2").filter(|t| t.len() >= 78) {
            vertical.use_typo = u16_at(os2, 62)? & 0x80 != 0;
            vertical.typo_ascender = i16_at(os2, 68)?;
            vertical.typo_descender = i16_at(os2, 70)?;
            vertical.typo_line_gap = i16_at(os2, 72)?;
            vertical.win_ascent = u16_at(os2, 74)? as i32;
            vertical.win_descent = u16_at(os2, 76)? as i32;
        }
        // (sxHeight: in version 2 of the table and later.)
        let x_height = table(b"OS/2").filter(|t| t.len() >= 88 && u16_at(t, 0).is_some_and(|v| v >= 2)).and_then(|t| i16_at(t, 86)).unwrap_or(0) as i16;
        let kerning = Kerning::read(table(b"GPOS").unwrap_or(&[]), table(b"kern").unwrap_or(&[]));
        let gdi = if M::GDI_CLASSIC {
            // Blink asks no embedded bitmaps of two families (`blocked_family`): they keep their fractional advances at
            // every size.
            let blocked = table(b"name").is_some_and(blocked_family);
            let strikes = if blocked { Vec::new() } else { table(b"EBLC").map(bitmap_strikes).unwrap_or_default() };
            gdi_sizes(&strikes, table(b"gasp").unwrap_or(&[]))
        } else {
            [0; 4]
        };
        let glyphs = character_map(table(b"cmap")?)?;
        Some(TrueType { units_per_em, box_width, x_height, advances, glyphs, vertical, kerning, gdi, measure: PhantomData })
    }

    /// Whether the font maps `c` to a glyph (glyph 0, "missing", does not count); a glyph code point names one.
    pub fn has(&self, c: u32) -> bool {
        glyph_code_point(c).is_some() || self.glyphs.get(c).is_some_and(|g| g != 0)
    }

    /// The glyph the character map gives `c`; with the measure's `NAMED_GLYPHS`, a glyph code point's glyph first
    /// (kerning reads characters through it).
    pub fn glyph(&self, c: u32) -> Option<u32> {
        let named = if M::NAMED_GLYPHS { glyph_code_point(c) } else { None };
        named.or_else(|| self.glyphs.get(c).filter(|&g| g != 0))
    }

    /// Whether Edge measures the font at `size` pixels as GDI did (always false for a measure without `GDI_CLASSIC`), each advance a whole number of pixels: Skia's
    /// DirectWrite scaler takes `DWRITE_MEASURING_MODE_GDI_CLASSIC` when embedded bitmaps are wanted (Blink asks for
    /// them) and the font has a bitmap strike at that size, or anywhere in its `gasp` range when that range is
    /// grid-fitted only (`SkScalerContext_win_dw.cpp`, `SkScalerContext_DW`'s constructor and `has_bitmap_strike`, Skia
    /// m158, BSD; read and reimplemented). Cambria has strikes at 12, 13, 15, 16, 17 and 19: Edge 158 sets "season" 42
    /// px wide in Cambria at 15 px, its `hmtx` advances add up to 43.86 (and a line of a justified column 270 px wide
    /// took a word less than Edge's: corpus layout-multicol). Calibri has the same strikes, and Blink asks none of it
    /// (`TrueType::load`): its advances stay fractional.
    pub fn gdi_classic(&self, size: f64) -> bool {
        // The size Skia asks GDI-compatible metrics for, rounded to 1/64, then truncated to pixels per em (NaN, 0 and
        // what is past a strike's size are no size of the set).
        let ppem = ((size * 64.0).round() / 64.0).trunc();
        if !(1.0..=255.0).contains(&ppem) {
            return false;
        }
        let ppem = ppem as usize;
        self.gdi[ppem / 64] >> (ppem % 64) & 1 != 0
    }

    /// The advance of `c` at `size` pixels, `None` when the font has no glyph for it: a whole number of pixels where
    /// Edge measures the font as GDI did (`gdi_classic`), the advance at the size rounded to whole pixels per em, rounded
    /// (Edge's widths for Cambria at 15 px, nine strings probed; at 12.5 and 12.9 px its widths at 13, at 15.5 those at
    /// 16, at 13.5 and 19.5 whole pixels of 14 and 20, sizes it has no strike for), for a measure of `GDI_CLASSIC`;
    /// a glyph code point's glyph's.
    pub fn advance(&self, c: u32, size: f64) -> Option<f64> {
        let glyph = match glyph_code_point(c) {
            Some(named) => named,
            None => self.glyph(c)?,
        } as usize;
        // A default ignorable takes no room whatever the font gives it, as HarfBuzz hides it (Segoe UI Emoji's VS16 is
        // 21.97 px wide at 16 px; a ❤️ is one heart wide in Edge): the C# TrueTypeMetrics.Advance.
        if default_ignorable(c) {
            return Some(0.0);
        }
        let advance = self.advances[glyph.min(self.advances.len() - 1)];
        if !M::GDI_CLASSIC {
            return Some(advance as f64 * size / self.units_per_em as f64);
        }
        let advance = advance as f64 / self.units_per_em as f64;
        Some(if self.gdi_classic(size) { (advance * size.round()).round() } else { advance * size })
    }

    /// The advance of glyph `glyph` at `size` pixels (the SVG engine's text, set by glyph).
    pub fn glyph_advance(&self, glyph: u32, size: f64) -> f64 {
        let advance = self.advances[(glyph as usize).min(self.advances.len() - 1)];
        advance as f64 * size / self.units_per_em as f64
    }

    /// The kerning between two glyphs at `size` pixels (0 for none, or a malformed table).
    pub fn glyph_kerning(&self, first: u32, second: u32, size: f64) -> f64 {
        if !self.kerning.any() {
            return 0.0;
        }
        self.kerning.pair(first, second).unwrap_or(0) as f64 * size / self.units_per_em as f64
    }

    /// Ascent and descent (positive) at `size`, unrounded, from the metrics `line_metrics` reads.
    pub fn ascent_descent(&self, size: f64) -> (f64, f64) {
        let v = self.vertical;
        let scale = size / self.units_per_em as f64;
        let (ascent, descent) = if v.use_typo {
            (v.typo_ascender, -v.typo_descender)
        } else if v.win_ascent + v.win_descent == 0 {
            (v.hhea_ascender, -v.hhea_descender)
        } else {
            (v.win_ascent, v.win_descent)
        };
        (ascent as f64 * scale, descent as f64 * scale)
    }

    /// Ascent, descent (positive) and line gap at `size`, rounded half away from zero as Chromium rounds them.
    pub fn line_metrics(&self, size: f64) -> (f64, f64, f64) {
        let v = self.vertical;
        let scale = size / self.units_per_em as f64;
        let (ascent, descent, gap) = if v.use_typo || v.win_ascent + v.win_descent == 0 {
            if v.use_typo {
                (v.typo_ascender, -v.typo_descender, v.typo_line_gap)
            } else {
                (v.hhea_ascender, -v.hhea_descender, v.hhea_line_gap)
            }
        } else {
            (
                v.win_ascent,
                v.win_descent,
                (v.hhea_ascender - v.hhea_descender + v.hhea_line_gap - (v.win_ascent + v.win_descent)).max(0),
            )
        };
        ((ascent as f64 * scale).round(), (descent as f64 * scale).round(), (gap as f64 * scale).round())
    }

    pub fn kerns(&self) -> bool {
        self.kerning.any()
    }

    /// The kerning pairs among `characters` at `size` (sorted by left then right, in pixels).
    pub fn kerning_pairs(&self, characters: &[u32], size: f64) -> Vec<(u32, u32, f64)> {
        if !self.kerning.any() {
            return Vec::new();
        }
        let mut mapped: Vec<(u32, u32)> = characters.iter().filter_map(|&c| self.glyph(c).map(|g| (c, g))).collect();
        mapped.sort_unstable();
        mapped.dedup();
        let scale = size / self.units_per_em as f64;
        let mut pairs = Vec::new();
        for &(left, first) in &mapped {
            for &(right, second) in &mapped {
                match self.kerning.pair(first, second) {
                    Some(0) => {}
                    Some(units) => pairs.push((left, right, units as f64 * scale)),
                    None => return Vec::new(),
                }
            }
        }
        pairs
    }
}

fn character_map(cmap: &[u8]) -> Option<CharacterMap> {
    let count = u16_at(cmap, 2)? as usize;
    let (mut format4, mut format12) = (None, None);
    for i in 0..count {
        let record = 4 + 8 * i;
        let platform = u16_at(cmap, record)?;
        let encoding = u16_at(cmap, record + 2)?;
        let offset = u32_at(cmap, record + 4)? as usize;
        if offset >= cmap.len() {
            continue;
        }
        let format = u16_at(cmap, offset)?;
        if format == 12 && (platform == 3 && encoding == 10 || platform == 0) {
            format12 = Some(offset);
        } else if format == 4 && (platform == 3 && (encoding == 1 || encoding == 0) || platform == 0) && format4.is_none() {
            format4 = Some(offset);
        }
    }
    if let Some(at) = format12 {
        return format12_groups(cmap, at);
    }
    format4_points(cmap, format4?)
}

/// A format 12 subtable's groups at `at`, and whether they rise without overlapping.
fn format12_groups(cmap: &[u8], at: usize) -> Option<CharacterMap> {
    let groups = u32_at(cmap, at + 12)? as usize;
    let mut list = Vec::with_capacity(groups.min(cmap.len() / 12));
    for g in 0..groups {
        let group = at + 16 + 12 * g;
        list.push((u32_at(cmap, group)?, u32_at(cmap, group + 4)?, u32_at(cmap, group + 8)?));
    }
    let sorted = list.iter().all(|g| g.0 <= g.1) && list.windows(2).all(|w| w[0].1 < w[1].0);
    Some(CharacterMap::Groups(list, sorted))
}

/// A format 4 subtable's code points at `at`, segment by segment (those whose glyph is 0 or out of the table left out),
/// kept as runs of code points whose glyphs follow each other (format 12's groups): a font's map took 0.5 MB as a hash
/// map of its code points, a few KB as runs.
fn format4_points(cmap: &[u8], at: usize) -> Option<CharacterMap> {
    let mut glyphs: Vec<(u32, u32)> = Vec::new();
    let segments = u16_at(cmap, at + 6)? as usize / 2;
    let ends = at + 14;
    let starts = ends + 2 * segments + 2;
    let deltas = starts + 2 * segments;
    let ranges = deltas + 2 * segments;
    for s in 0..segments {
        let end = u16_at(cmap, ends + 2 * s)?;
        let start = u16_at(cmap, starts + 2 * s)?;
        let delta = i16_at(cmap, deltas + 2 * s)?;
        let range_offset = u16_at(cmap, ranges + 2 * s)? as usize;
        let mut c = start;
        while c <= end && c != 0xFFFF {
            let glyph = if range_offset == 0 {
                ((c as i32 + delta) & 0xFFFF) as u32
            } else {
                let at = ranges + 2 * s + range_offset + 2 * (c - start) as usize;
                match u16_at(cmap, at) {
                    Some(0) => 0,
                    Some(g) => ((g as i32 + delta) & 0xFFFF) as u32,
                    None => {
                        c += 1;
                        continue;
                    }
                }
            };
            if glyph != 0 {
                glyphs.push((c as u32, glyph));
            }
            c += 1;
        }
    }
    Some(CharacterMap::Groups(runs(glyphs), true))
}

/// Code points and their glyphs as rising runs (first, last, glyph of the first); a code point given twice keeps its
/// last glyph (as a later segment's did when they were a map's).
fn runs(mut glyphs: Vec<(u32, u32)>) -> Vec<(u32, u32, u32)> {
    // Stable: of a code point given twice, the later one stays after the earlier.
    glyphs.sort_by_key(|&(c, _)| c);
    let mut out: Vec<(u32, u32, u32)> = Vec::new();
    for (i, &(c, glyph)) in glyphs.iter().enumerate() {
        if glyphs.get(i + 1).is_some_and(|&(next, _)| next == c) {
            continue;
        }
        match out.last_mut() {
            Some((first, last, start)) if *last + 1 == c && start.wrapping_add(c - *first) == glyph => *last = c,
            _ => out.push((c, c, glyph)),
        }
    }
    out.shrink_to_fit();
    out
}

/// A font's Unicode `cmap`: format 12's groups as they are, looked up by halving (a group can span a million code points:
/// expanding them one by one, a font of 1.4 KB took 17 s, audit of 2026-11-25 M11), or format 4's code points.
pub(crate) enum CharacterMap {
    /// (first, last, glyph of the first) in the table's order, and whether they rise without overlapping (else the last
    /// group holding a code point wins, as when they were expanded in order).
    Groups(Vec<(u32, u32, u32)>, bool),
}

impl CharacterMap {
    /// The glyph of `c` (0 for .notdef), None when the table has none.
    pub(crate) fn get(&self, c: u32) -> Option<u32> {
        match self {
            CharacterMap::Groups(groups, sorted) => {
                let hit = |&(first, last, glyph): &(u32, u32, u32)| (first <= c && c <= last && c <= 0x10FFFF).then(|| glyph.wrapping_add(c - first));
                if *sorted {
                    let at = groups.partition_point(|&(first, _, _)| first <= c);
                    at.checked_sub(1).and_then(|i| hit(&groups[i]))
                } else {
                    groups.iter().rev().find_map(hit)
                }
            }
        }
    }
}


struct Kerning {
    gpos: Vec<u8>,
    lookups: Vec<Vec<usize>>,
    legacy: Option<HashMap<(u32, u32), i32>>,
}

impl Kerning {
    fn any(&self) -> bool {
        !self.lookups.is_empty() || self.legacy.as_ref().is_some_and(|l| !l.is_empty())
    }

    fn read(gpos: &[u8], kern: &[u8]) -> Kerning {
        let mut k = Kerning { gpos: gpos.to_vec(), lookups: Vec::new(), legacy: None };
        if k.read_gpos().is_none() {
            k.lookups.clear();
        }
        if !k.lookups.is_empty() {
            return k;
        }
        // No kerning lookup in it: the table is not read again, and not kept (a GPOS of mark positioning alone can be a
        // font's largest table, and every face read held a copy).
        k.gpos = Vec::new();
        if kern.is_empty() {
            return k;
        }
        if let Some(legacy) = legacy(kern) {
            k.legacy = Some(legacy);
        }
        k
    }

    fn u16(&self, at: usize) -> Option<usize> {
        u16_at(&self.gpos, at).map(|v| v as usize)
    }

    fn tag(&self, at: usize) -> Option<&[u8]> {
        self.gpos.get(at..at + 4)
    }

    fn read_gpos(&mut self) -> Option<()> {
        if self.gpos.len() < 10 {
            return Some(());
        }
        let (scripts, features, lookups) = (self.u16(4)?, self.u16(6)?, self.u16(8)?);
        let feature_indices = self.default_features(scripts)?;
        let feature_count = self.u16(features)?;
        let feature_indices = feature_indices.unwrap_or_else(|| (0..feature_count).collect());
        let lookup_indices = self.kern_lookups(features, feature_count, feature_indices)?;
        let lookup_count = self.u16(lookups)?;
        for index in lookup_indices {
            if index >= lookup_count {
                continue;
            }
            let lookup = lookups + self.u16(lookups + 2 + 2 * index)?;
            let subtables = self.pair_subtables(lookup)?;
            if !subtables.is_empty() {
                self.lookups.push(subtables);
            }
        }
        Some(())
    }

    /// The feature indices of the default language system of the first script of latn and DFLT that has one; Some(None)
    /// when neither has.
    fn default_features(&self, scripts: usize) -> Option<Option<Vec<usize>>> {
        for script in [b"latn", b"DFLT"] {
            let count = self.u16(scripts)?;
            for i in 0..count {
                let record = scripts + 2 + 6 * i;
                if self.tag(record)? != script {
                    continue;
                }
                let table = scripts + self.u16(record + 4)?;
                let default_language = self.u16(table)?;
                if default_language == 0 {
                    continue;
                }
                let lang_sys = table + default_language;
                let n = self.u16(lang_sys + 4)?;
                return Some(Some((0..n).map(|k| self.u16(lang_sys + 6 + 2 * k)).collect::<Option<Vec<_>>>()?));
            }
        }
        Some(None)
    }

    /// The lookups of the `kern` features among `feature_indices`, in index order.
    fn kern_lookups(&self, features: usize, feature_count: usize, feature_indices: Vec<usize>) -> Option<std::collections::BTreeSet<usize>> {
        let mut lookup_indices = std::collections::BTreeSet::new();
        for index in feature_indices {
            if index >= feature_count {
                continue;
            }
            let record = features + 2 + 6 * index;
            if self.tag(record)? != b"kern" {
                continue;
            }
            let feature = features + self.u16(record + 4)?;
            for k in 0..self.u16(feature + 2)? {
                lookup_indices.insert(self.u16(feature + 4 + 2 * k)?);
            }
        }
        Some(lookup_indices)
    }

    /// A lookup's pair adjustment subtables (formats 1 and 2), through extension subtables (type 9).
    fn pair_subtables(&self, lookup: usize) -> Option<Vec<usize>> {
        let kind = self.u16(lookup)?;
        let mut subtables = Vec::new();
        for s in 0..self.u16(lookup + 4)? {
            let mut subtable = lookup + self.u16(lookup + 6 + 2 * s)?;
            let mut actual = kind;
            if kind == 9 {
                actual = self.u16(subtable + 2)?;
                subtable += u32_at(&self.gpos, subtable + 4)? as usize;
            }
            if actual == 2 && matches!(self.u16(subtable)?, 1 | 2) {
                subtables.push(subtable);
            }
        }
        Some(subtables)
    }

    /// The pair's adjustment in font units; `None` for a malformed table (the caller then kerns nothing).
    fn pair(&self, first: u32, second: u32) -> Option<i32> {
        if let Some(legacy) = &self.legacy {
            return Some(legacy.get(&(first, second)).copied().unwrap_or(0));
        }
        let mut total = 0;
        for subtables in &self.lookups {
            for &subtable in subtables {
                if let Some(value) = self.pair_pos(subtable, first as usize, second as usize)? {
                    total += value;
                    break;
                }
            }
        }
        Some(total)
    }

    fn pair_pos(&self, subtable: usize, first: usize, second: usize) -> Option<Option<i32>> {
        let format = self.u16(subtable)?;
        let coverage = self.coverage_index(subtable + self.u16(subtable + 2)?, first)?;
        let Some(coverage) = coverage else { return Some(None) };
        let (format1, format2) = (self.u16(subtable + 4)?, self.u16(subtable + 6)?);
        let size1 = 2 * (format1 & 0xFF).count_ones() as usize;
        let size2 = 2 * (format2 & 0xFF).count_ones() as usize;
        if format == 1 {
            if coverage >= self.u16(subtable + 8)? {
                return Some(None);
            }
            let set = subtable + self.u16(subtable + 10 + 2 * coverage)?;
            let record = 2 + size1 + size2;
            let (mut low, mut high) = (0i64, self.u16(set)? as i64 - 1);
            while low <= high {
                let middle = ((low + high) / 2) as usize;
                let at = set + 2 + middle * record;
                let glyph = self.u16(at)?;
                if glyph == second {
                    return Some(Some(self.x_advance(at + 2, format1)?));
                }
                if glyph < second {
                    low = middle as i64 + 1;
                } else {
                    high = middle as i64 - 1;
                }
            }
            return Some(None);
        }
        let class1 = self.class_of(subtable + self.u16(subtable + 8)?, first)?;
        let class2 = self.class_of(subtable + self.u16(subtable + 10)?, second)?;
        let (count1, count2) = (self.u16(subtable + 12)?, self.u16(subtable + 14)?);
        if class1 >= count1 || class2 >= count2 {
            return Some(None);
        }
        let at = subtable + 16 + (class1 * count2 + class2) * (size1 + size2);
        Some(Some(self.x_advance(at, format1)?))
    }

    fn x_advance(&self, record: usize, value_format: usize) -> Option<i32> {
        if value_format & 0x4 == 0 {
            return Some(0);
        }
        let skip = if value_format & 1 != 0 { 2 } else { 0 } + if value_format & 2 != 0 { 2 } else { 0 };
        i16_at(&self.gpos, record + skip)
    }

    fn coverage_index(&self, coverage: usize, glyph: usize) -> Option<Option<usize>> {
        let (format, count) = (self.u16(coverage)?, self.u16(coverage + 2)?);
        let (mut low, mut high) = (0i64, count as i64 - 1);
        while low <= high {
            let middle = ((low + high) / 2) as usize;
            if format == 1 {
                let at = self.u16(coverage + 4 + 2 * middle)?;
                if at == glyph {
                    return Some(Some(middle));
                }
                if at < glyph {
                    low = middle as i64 + 1;
                } else {
                    high = middle as i64 - 1;
                }
            } else {
                let range = coverage + 4 + 6 * middle;
                let (start, end) = (self.u16(range)?, self.u16(range + 2)?);
                if glyph < start {
                    high = middle as i64 - 1;
                } else if glyph > end {
                    low = middle as i64 + 1;
                } else {
                    return Some(Some(self.u16(range + 4)? + glyph - start));
                }
            }
        }
        Some(None)
    }

    fn class_of(&self, class_def: usize, glyph: usize) -> Option<usize> {
        let format = self.u16(class_def)?;
        if format == 1 {
            let (start, count) = (self.u16(class_def + 2)?, self.u16(class_def + 4)?);
            return if glyph >= start && glyph < start + count { self.u16(class_def + 6 + 2 * (glyph - start)) } else { Some(0) };
        }
        let (mut low, mut high) = (0i64, self.u16(class_def + 2)? as i64 - 1);
        while low <= high {
            let middle = ((low + high) / 2) as usize;
            let range = class_def + 4 + 6 * middle;
            if glyph < self.u16(range)? {
                high = middle as i64 - 1;
            } else if glyph > self.u16(range + 2)? {
                low = middle as i64 + 1;
            } else {
                return self.u16(range + 4);
            }
        }
        Some(0)
    }
}

fn legacy(kern: &[u8]) -> Option<HashMap<(u32, u32), i32>> {
    let mut pairs = HashMap::new();
    if u16_at(kern, 0)? != 0 {
        return Some(pairs);
    }
    let mut at = 4usize;
    let count = u16_at(kern, 2)?;
    for _ in 0..count {
        if at + 6 > kern.len() {
            break;
        }
        let length = u16_at(kern, at + 2)? as usize;
        let coverage = u16_at(kern, at + 4)?;
        if coverage >> 8 == 0 && coverage & 0x7 == 0x1 {
            let n = u16_at(kern, at + 6)? as usize;
            for p in 0..n {
                let pair = at + 14 + 6 * p;
                let key = (u16_at(kern, pair)?, u16_at(kern, pair + 2)?);
                *pairs.entry(key).or_insert(0) += i16_at(kern, pair + 4)?;
            }
        }
        at += length.max(6);
    }
    Some(pairs)
}

/// What the C# host's FrogFontMetrics.CommonCharacters lists: ASCII, Latin-1, a few punctuation marks and the euro.
pub fn common_characters() -> Vec<u32> {
    let mut v: Vec<u32> = (0x20..=0x7E).collect();
    v.extend(0x20..=0xFF);
    v.extend([0x152, 0x153, 0x178]);
    v.extend(0x2010..=0x2027);
    v.push(0x20AC);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The host's reader, which the tests below read with unless they name another measure.
    type TrueType = super::TrueType<Edge>;

    /// Runs `test` on a thread of its own and fails it when it has not ended within a minute, instead of hanging the
    /// suite: a walk of the `gasp` ranges that stops moving on loops for ever (the audit of lily/edge-line-fit, mutant
    /// N12, `index` not advanced), and a suite that never ends shows no failure. Each test that reads a font of
    /// several ranges runs so (the fonts of the machine have `gasp` tables too). A minute is far past the
    /// milliseconds they take, even on a busy machine.
    fn within_seconds(test: impl FnOnce() + Send + 'static) {
        const LIMIT: std::time::Duration = std::time::Duration::from_secs(60);
        let (sender, ended) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            test();
            let _ = sender.send(());
        });
        match ended.recv_timeout(LIMIT) {
            Ok(()) => worker.join().expect("the test's thread"),
            // The test panicked (its sender dropped): its panic, as it was.
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                if let Err(panic) = worker.join() {
                    std::panic::resume_unwind(panic);
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => panic!("not ended after {LIMIT:?}: a loop that does not end"),
        }
    }

    /// A GPOS of one pair adjustment (glyph 5 then glyph 7: -80 units) under `feature`, no script (every feature counts).
    fn gpos_of_one_pair(feature: &[u8; 4]) -> Vec<u8> {
        let mut t = Vec::new();
        let put = |t: &mut Vec<u8>, values: &[u16]| values.iter().for_each(|v| t.extend(v.to_be_bytes()));
        put(&mut t, &[1, 0, 10, 12, 26]); // version 1.0, the script, feature and lookup lists
        put(&mut t, &[0]); // 10: no script
        put(&mut t, &[1]); // 12: one feature, its table at 20
        t.extend(feature);
        put(&mut t, &[8]);
        put(&mut t, &[0, 1, 0]); // 20: lookup 0
        put(&mut t, &[1, 4]); // 26: one lookup, at 30
        put(&mut t, &[2, 0, 1, 8]); // 30: pair adjustment, one subtable at 38
        put(&mut t, &[1, 12, 4, 0, 1, 18]); // 38: format 1, coverage at 50, the first glyph's x advance, a pair set at 56
        put(&mut t, &[1, 1, 5]); // 50: glyph 5
        put(&mut t, &[1, 7, (-80i16) as u16]); // 56: then glyph 7, -80
        t
    }

    /// A `kern` table (version 0, format 0) of one pair: glyph 5 then glyph 7, -30 units.
    fn kern_of_one_pair() -> Vec<u8> {
        [0u16, 1, 0, 20, 1, 1, 6, 0, 0, 5, 7, (-30i16) as u16].iter().flat_map(|v| v.to_be_bytes()).collect()
    }

    #[test]
    fn a_format_4_map_is_kept_as_runs_its_lookups_unchanged() {
        // 'A'..'C' to glyphs 10..12 (one run), 'E' alone, 'a' given twice (the later glyph wins), as segments gave them.
        let points = vec![(0x41, 10), (0x42, 11), (0x43, 12), (0x45, 20), (0x61, 30), (0x61, 31)];
        let groups = runs(points);
        assert_eq!(groups, vec![(0x41, 0x43, 10), (0x45, 0x45, 20), (0x61, 0x61, 31)]);
        let map = CharacterMap::Groups(groups, true);
        assert_eq!((map.get(0x41), map.get(0x43), map.get(0x44), map.get(0x45), map.get(0x61)), (Some(10), Some(12), None, Some(20), Some(31)));
    }

    #[test]
    fn a_gpos_without_kerning_lookups_is_not_kept() {
        // Kerning in GPOS: its lookups read, the table kept for them, the `kern` table not asked.
        let k = Kerning::read(&gpos_of_one_pair(b"kern"), &kern_of_one_pair());
        assert!(k.any() && !k.gpos.is_empty() && k.legacy.is_none());
        assert_eq!(k.pair(5, 7), Some(-80));
        assert_eq!(k.pair(7, 5), Some(0));
        // A GPOS of other features alone (mark positioning): not kept; the `kern` table kerns.
        let k = Kerning::read(&gpos_of_one_pair(b"mark"), &kern_of_one_pair());
        assert!(k.any() && k.gpos.is_empty());
        assert_eq!(k.pair(5, 7), Some(-30));
        // Neither: nothing kerns, nothing kept.
        let k = Kerning::read(&gpos_of_one_pair(b"mark"), &[]);
        assert!(!k.any() && k.gpos.is_empty());
        assert_eq!(k.pair(5, 7), Some(0));
    }

    #[test]
    fn arial_reads_as_a_browser_reads_it() {
        within_seconds(|| {
            let Some(arial) = TrueType::load("C:/Windows/Fonts/arial.ttf") else { return };
            assert_eq!(arial.units_per_em, 2048);
            // Arial's 'A' is 1366 units: 10.671875 px at 16 px.
            assert!((arial.advance('A' as u32, 16.0).unwrap() - 1366.0 * 16.0 / 2048.0).abs() < 1e-9);
            assert_eq!(arial.line_metrics(16.0), (14.0, 3.0, 1.0));
            assert!(arial.kerns());
            let pairs = arial.kerning_pairs(&['A' as u32, 'V' as u32], 16.0);
            assert!(pairs.iter().any(|&(l, r, a)| l == 'A' as u32 && r == 'V' as u32 && a < 0.0));
            // No embedded bitmaps: never measured as GDI did.
            assert!((9..40).all(|size| !arial.gdi_classic(f64::from(size))));
        });
    }

    /// Cambria has embedded bitmaps at 12, 13, 15, 16, 17 and 19 px: Edge 158 measures it there with whole-pixel
    /// advances (probed 2026-11-25, `font: 15px Cambria`, `font-kerning: none`: these widths), and with its fractional
    /// ones elsewhere.
    #[test]
    fn a_font_with_bitmap_strikes_is_measured_in_whole_pixels_at_their_sizes() {
        within_seconds(|| {
            let Some(cambria) = TrueType::load("C:/Windows/Fonts/cambria.ttc") else { return };
            let sizes: Vec<u32> = (9..=24).filter(|&size| cambria.gdi_classic(f64::from(size))).collect();
            assert_eq!(sizes, [12, 13, 15, 16, 17, 19]);
            // The size is truncated to pixels per em: 15.9 is 15, 14.99 (rounded to 1/64: 14.984375) is 14.
            assert!(cambria.gdi_classic(15.9) && !cambria.gdi_classic(14.99) && !cambria.gdi_classic(0.0));
            assert!(!cambria.gdi_classic(f64::NAN) && !cambria.gdi_classic(1e9));
            let width = |text: &str, size: f64| -> f64 { text.chars().map(|c| cambria.advance(c as u32, size).unwrap()).sum() };
            for (text, edge) in [
                ("season", 42.0),
                ("opens,", 40.0),
                ("ferries", 41.0),
                ("and when", 61.0),
                ("icefishing", 60.0),
                ("a a", 17.0),
                ("when ferries", 79.0),
                ("icefishing season opens, and when ferries", 256.0),
                ("ice-fishing season opens, and when ferries", 261.0),
            ] {
                assert_eq!(width(text, 15.0), edge, "{text}");
            }
            // At 14 px, its own advances.
            assert!((width("season", 14.0) - 43.86 * 14.0 / 15.0).abs() < 0.01);
            // A fractional size: the whole pixels of the size rounded (Edge: 12.5 and 12.9 as 13, 15.5 as 16, 13.5 as 14).
            let text = "School of Environmental Data";
            assert_eq!(width(text, 12.5), width(text, 13.0));
            assert_eq!(width(text, 12.9), width(text, 13.0));
            assert_eq!(width(text, 15.5), width(text, 16.0));
            assert_eq!(width(text, 13.5).fract(), 0.0);
            assert!(width(text, 13.5) != width(text, 14.0) && width(text, 14.0).fract() != 0.0);
            // Calibri has the same strikes, and Blink asks no bitmaps of it: fractional at every size (Edge 158: 143.97
            // px at 12 px, 155.97 at 13, 12 px a pixel of size, kerned).
            let Some(calibri) = TrueType::load("C:/Windows/Fonts/calibri.ttf") else { return };
            assert!((9..40).all(|size| !calibri.gdi_classic(f64::from(size))));
            let calibri_width: f64 = text.chars().map(|c| calibri.advance(c as u32, 12.0).unwrap()).sum();
            assert!((calibri_width - 144.87).abs() < 0.01, "{calibri_width}");
        });
    }

    /// A font of the tables given, in the order given, as `TrueType::parse` reads it.
    fn font_of(tables: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
        let mut font = vec![0, 1, 0, 0, 0, tables.len() as u8, 0, 0, 0, 0, 0, 0];
        let mut offset = 12 + 16 * tables.len();
        for (tag, data) in tables {
            font.extend_from_slice(*tag);
            font.extend_from_slice(&[0; 4]);
            font.extend_from_slice(&(offset as u32).to_be_bytes());
            font.extend_from_slice(&(data.len() as u32).to_be_bytes());
            offset += data.len();
        }
        for (_, data) in tables {
            font.extend_from_slice(data);
        }
        font
    }

    /// A font of one glyph with these vertical metrics: units per em, `hhea` (ascender, descender, line gap) and
    /// `OS/2` (USE_TYPO_METRICS, typo ascender, descender and line gap, win ascent and descent).
    fn vertical_font(units: u16, hhea: (i16, i16, i16), os2: (bool, i16, i16, i16, u16, u16)) -> TrueType {
        let mut head = vec![0u8; 54];
        head[18..20].copy_from_slice(&units.to_be_bytes());
        let mut table = vec![0u8; 36];
        for (at, value) in [(4, hhea.0), (6, hhea.1), (8, hhea.2)] {
            table[at..at + 2].copy_from_slice(&value.to_be_bytes());
        }
        table[34..36].copy_from_slice(&1u16.to_be_bytes());
        let mut os = vec![0u8; 78];
        os[62..64].copy_from_slice(&(if os2.0 { 0x80u16 } else { 0x40 }).to_be_bytes());
        for (at, value) in [(68, os2.1), (70, os2.2), (72, os2.3)] {
            os[at..at + 2].copy_from_slice(&value.to_be_bytes());
        }
        os[74..76].copy_from_slice(&os2.4.to_be_bytes());
        os[76..78].copy_from_slice(&os2.5.to_be_bytes());
        let mut cmap = vec![0, 0, 0, 1, 0, 3, 0, 10, 0, 0, 0, 12, 0, 12, 0, 0];
        for value in [28u32, 0, 1, 'a' as u32, 'a' as u32, 1] {
            cmap.extend_from_slice(&value.to_be_bytes());
        }
        let tables: Vec<(&[u8; 4], Vec<u8>)> =
            vec![(b"head", head), (b"hhea", table), (b"hmtx", vec![0, 0, 0, 0]), (b"cmap", cmap), (b"OS/2", os)];
        TrueType::parse(&font_of(&tables)).expect("the font")
    }

    /// CSS `line-height: normal` as Edge 158 on Windows lays it out: the ascent, descent and line gap DirectWrite
    /// reports (OS/2 typo metrics when USE_TYPO_METRICS is set; else OS/2 win ascent and descent, the line gap being
    /// what hhea's line spacing has beyond them), each rounded half away from zero at the size (Blink's
    /// `SimpleFontData::PlatformInit`: SkScalarRoundToScalar of ascent and descent, `lroundf` of the three in the line
    /// spacing), then summed. Rounding the sum instead would give IBM Plex Mono 26 px at 20 px, not Edge's 27.
    ///
    /// The heights were measured in msedge.exe 158.0.4370.61 headless (Playwright, `executablePath`) on 2026-12-10:
    /// one line of `<div style="font: <size>px <face>; line-height: normal">` per face and size, its
    /// `getBoundingClientRect().height` (whole pixels; the same at weights 400 and 600). Inter is Kassina's and the
    /// studio's (Google Fonts' variable Inter, latin subset: studio/src/polices/UcC73FwrK3iLTeHuS_nVMrMxCp50SjIa1ZL7.woff2),
    /// IBM Plex Mono @fontsource's latin 400 and 600 woff2, the others the installed C:\Windows\Fonts files. Their
    /// tables (read with fontTools) are written out here; the Windows ones are also read from their files when present.
    #[test]
    fn a_normal_line_height_is_edges_on_windows() {
        type Os2 = (bool, i16, i16, i16, u16, u16);
        let cases: [(&str, u16, (i16, i16, i16), Os2, Option<&str>, &[(f64, f64)]); 7] = [
            (
                "Inter",
                2048,
                (1984, -494, 0),
                (true, 1984, -494, 0, 2269, 660),
                None,
                &[(10.0, 12.0), (11.0, 14.0), (12.0, 15.0), (12.5, 15.0), (13.0, 16.0), (14.0, 17.0), (15.0, 19.0), (16.0, 20.0), (18.0, 21.0), (20.0, 24.0), (24.0, 29.0), (32.0, 39.0)],
            ),
            (
                "IBM Plex Mono",
                1000,
                (1025, -275, 0),
                (true, 1025, -275, 0, 1025, 275),
                None,
                &[(10.0, 13.0), (11.0, 14.0), (12.0, 15.0), (12.5, 16.0), (13.0, 17.0), (14.0, 18.0), (15.0, 19.0), (16.0, 20.0), (18.0, 23.0), (20.0, 27.0), (24.0, 32.0), (32.0, 42.0)],
            ),
            // No USE_TYPO_METRICS: win metrics, and hhea's spacing beyond them as the gap (67 units).
            ("Arial", 2048, (1854, -434, 67), (false, 1491, -431, 307, 1854, 434), Some("arial.ttf"), &[(11.0, 12.0), (13.0, 15.0), (16.0, 18.0), (20.0, 23.0), (24.0, 28.0)]),
            ("Times New Roman", 2048, (1825, -443, 87), (false, 1420, -442, 307, 1825, 443), Some("times.ttf"), &[(11.0, 12.0), (13.0, 16.0), (16.0, 18.0), (20.0, 23.0), (24.0, 27.0)]),
            // hhea's ascender and gap differ from win's, the same spacing: win's, no gap (hhea would give 16 at 13 px).
            ("Calibri", 2048, (1536, -512, 452), (false, 1536, -512, 452, 1950, 550), Some("calibri.ttf"), &[(11.0, 13.0), (13.0, 15.0), (16.0, 19.0), (20.0, 24.0), (24.0, 29.0)]),
            ("Consolas", 2048, (1521, -527, 350), (false, 1521, -527, 350, 1884, 514), Some("consola.ttf"), &[(11.0, 13.0), (13.0, 15.0), (16.0, 19.0), (20.0, 23.0), (24.0, 28.0)]),
            ("Segoe UI", 2048, (2210, -514, 0), (false, 1491, -431, 269, 2210, 514), Some("segoeui.ttf"), &[(11.0, 15.0), (13.0, 17.0), (16.0, 21.0), (20.0, 27.0), (24.0, 32.0)]),
        ];
        for (name, units, hhea, os2, file, heights) in cases {
            let mut fonts = vec![vertical_font(units, hhea, os2)];
            if let Some(file) = file {
                fonts.extend(TrueType::load(&format!("C:/Windows/Fonts/{file}")));
            }
            for font in &fonts {
                for &(size, edge) in heights {
                    let (ascent, descent, gap) = font.line_metrics(size);
                    assert!((ascent + descent + gap - edge).abs() < 0.01, "{name} at {size}px: {ascent} + {descent} + {gap}, Edge {edge}");
                }
            }
        }
    }

    /// An `EBLC` of strikes (ppem x, ppem y, first glyph, last glyph).
    fn eblc_of(version: u32, strikes: &[(u8, u8, u16, u16)]) -> Vec<u8> {
        let mut table = version.to_be_bytes().to_vec();
        table.extend_from_slice(&(strikes.len() as u32).to_be_bytes());
        for &(x, y, first, last) in strikes {
            let mut strike = [0u8; 48];
            strike[40..42].copy_from_slice(&first.to_be_bytes());
            strike[42..44].copy_from_slice(&last.to_be_bytes());
            (strike[44], strike[45]) = (x, y);
            table.extend_from_slice(&strike);
        }
        table
    }

    /// A `gasp` of ranges (last size, flags).
    fn gasp_of(version: u16, ranges: &[(u16, u16)]) -> Vec<u8> {
        let mut table = version.to_be_bytes().to_vec();
        table.extend_from_slice(&(ranges.len() as u16).to_be_bytes());
        for &(last, flags) in ranges {
            table.extend_from_slice(&last.to_be_bytes());
            table.extend_from_slice(&flags.to_be_bytes());
        }
        table
    }

    /// A `name` of records (platform, language, name id, string): Windows strings in UTF-16.
    fn name_of(records: &[(u16, u16, u16, &str)]) -> Vec<u8> {
        let mut table = vec![0, 0];
        table.extend_from_slice(&(records.len() as u16).to_be_bytes());
        table.extend_from_slice(&((6 + 12 * records.len()) as u16).to_be_bytes());
        let mut strings = Vec::new();
        for &(platform, language, id, text) in records {
            let bytes: Vec<u8> =
                if platform == 3 { text.encode_utf16().flat_map(u16::to_be_bytes).collect() } else { text.bytes().collect() };
            for value in [platform, 1, language, id, bytes.len() as u16, strings.len() as u16] {
                table.extend_from_slice(&value.to_be_bytes());
            }
            strings.extend(bytes);
        }
        table.extend(strings);
        table
    }

    /// A whole font of one glyph for the letters a to z, 1 100 units of 2 048 wide, with these tables besides.
    fn letters_font(more: Vec<(&'static [u8; 4], Vec<u8>)>) -> TrueType {
        letters_font_by(more)
    }

    /// `letters_font`, read with measure `M`.
    fn letters_font_by<M: Measure>(more: Vec<(&'static [u8; 4], Vec<u8>)>) -> super::TrueType<M> {
        super::TrueType::<M>::parse(&letters_bytes(more)).expect("the font")
    }

    /// The bytes of `letters_font`.
    fn letters_bytes(more: Vec<(&'static [u8; 4], Vec<u8>)>) -> Vec<u8> {
        let mut head = vec![0u8; 54];
        head[18..20].copy_from_slice(&2048u16.to_be_bytes());
        let mut hhea = vec![0u8; 36];
        hhea[34..36].copy_from_slice(&2u16.to_be_bytes());
        let hmtx = [0u16, 0, 1100, 0].iter().flat_map(|value| value.to_be_bytes()).collect();
        // A format 12 map: a to z are glyph 1.
        let mut cmap = vec![0, 0, 0, 1, 0, 3, 0, 10, 0, 0, 0, 12, 0, 12, 0, 0];
        for value in [28u32, 0, 1, 'a' as u32, 'a' as u32, 1] {
            cmap.extend_from_slice(&value.to_be_bytes());
        }
        // (One group a letter would be the same: every letter is asked for by itself below.)
        let mut tables: Vec<(&[u8; 4], Vec<u8>)> = vec![(b"head", head), (b"hhea", hhea), (b"hmtx", hmtx), (b"cmap", cmap)];
        tables.extend(more);
        font_of(&tables)
    }

    /// The compiler's and the SVG engine's measure on the font the host measures in whole pixels at 15 px: fractional
    /// at every size, its unhinted advance, and the tables of the rule not read.
    #[test]
    fn the_fractional_measure_keeps_fractional_advances_at_every_size() {
        let strike = eblc_of(0x0002_0000, &[(15, 15, 4, 100)]);
        let edge = letters_font(vec![(b"EBLC", strike.clone())]);
        let fractional = letters_font_by::<Fractional>(vec![(b"EBLC", strike)]);
        assert_eq!(edge.advance('a' as u32, 15.0), Some(8.0));
        assert_eq!(fractional.advance('a' as u32, 15.0), Some(1100.0 * 15.0 / 2048.0));
        assert!((1..=40).all(|size| !fractional.gdi_classic(f64::from(size))));
        // The glyph's own advance and the font's metrics read the same with either measure.
        assert_eq!(fractional.glyph_advance(1, 15.0), edge.glyph_advance(1, 15.0));
        assert_eq!(fractional.glyph_advance(1, 16.0), 1100.0 * 16.0 / 2048.0);
        assert_eq!(fractional.glyph_advance(9, 16.0), 1100.0 * 16.0 / 2048.0, "past the metrics: the last one's");
        assert_eq!(fractional.line_metrics(16.0), edge.line_metrics(16.0));
    }

    /// A glyph code point (U+100000 + n names glyph n) is a glyph and is measured with either measure; only the host's
    /// gives it as the character's glyph, and so kerns it.
    #[test]
    fn glyph_code_points_are_kerned_by_the_host_measure_only() {
        let kern = [0u16, 1, 0, 20, 1, 1, 6, 0, 0, 1, 1, (-30i16) as u16].iter().flat_map(|v| v.to_be_bytes()).collect();
        let edge = letters_font(vec![(b"kern", kern)]);
        let kern = [0u16, 1, 0, 20, 1, 1, 6, 0, 0, 1, 1, (-30i16) as u16].iter().flat_map(|v| v.to_be_bytes()).collect();
        let fractional = letters_font_by::<Fractional>(vec![(b"kern", kern)]);
        let named = 0x10_0001;
        assert!(edge.has(named) && fractional.has(named) && !fractional.has(0x10_FFFE));
        assert_eq!(edge.glyph(named), Some(1));
        assert_eq!(fractional.glyph(named), None);
        assert_eq!(edge.advance(named, 16.0), fractional.advance(named, 16.0));
        assert_eq!(fractional.advance(named, 16.0), Some(1100.0 * 16.0 / 2048.0));
        assert_eq!(fractional.advance(0x200D, 16.0), None, "no glyph for it");
        // Glyph 1 kerns with itself: 'a' then the glyph code point of glyph 1 for the host, 'a' then 'a' for both.
        let pairs = |list: &[(u32, u32, f64)]| list.iter().map(|&(l, r, _)| (l, r)).collect::<Vec<_>>();
        let a = 'a' as u32;
        assert_eq!(pairs(&edge.kerning_pairs(&[a, named], 16.0)), [(a, a), (a, named), (named, a), (named, named)]);
        assert_eq!(pairs(&fractional.kerning_pairs(&[a, named], 16.0)), [(a, a)]);
        assert_eq!(fractional.glyph_kerning(1, 1, 16.0), -30.0 * 16.0 / 2048.0);
        assert_eq!(fractional.glyph_kerning(1, 2, 16.0), 0.0);
    }

    /// A collection's faces ('ttcf'), each at its offset: face 0 and 1 read, face 2 is none.
    #[test]
    fn a_collection_face_is_read_at_its_offset() {
        let mut os2 = vec![0u8; 78];
        os2[74..76].copy_from_slice(&1800u16.to_be_bytes());
        os2[76..78].copy_from_slice(&400u16.to_be_bytes());
        let single = letters_bytes(vec![(b"OS/2", os2)]);
        let tables = single[5] as usize;
        // Two faces, the same tables (their offsets are from the file's start: moved by the header's 20 bytes).
        let mut collection = b"ttcf".to_vec();
        for value in [0x0001_0000u32, 2, 20, 20] {
            collection.extend_from_slice(&value.to_be_bytes());
        }
        let mut moved = single.clone();
        for record in 0..tables {
            let at = 12 + 16 * record + 8;
            let offset = u32::from_be_bytes(moved[at..at + 4].try_into().unwrap()) + 20;
            moved[at..at + 4].copy_from_slice(&offset.to_be_bytes());
        }
        collection.extend(moved);
        for face in [0, 1] {
            let font = super::TrueType::<Fractional>::parse_face(&collection, face).expect("a face");
            assert_eq!(font.ascent_descent(16.0), (1800.0 * 16.0 / 2048.0, 400.0 * 16.0 / 2048.0));
        }
        assert!(TrueType::parse_face(&collection, 2).is_none());
        assert!(TrueType::parse(&collection).is_some());
        assert!(TrueType::parse(&single).is_some_and(|font| font.units_per_em == 2048));
    }

    /// A measure whose files are at most 100 bytes.
    enum Small {}

    impl Measure for Small {
        const MAX_FILE: Option<u64> = Some(100);
    }

    /// `load` asks a file's length before reading it: a file past the measure's `MAX_FILE` is not loaded (the host's
    /// 256 MB, its own test on Windows), the same file is with no cap, and a collection's face is named by its index.
    #[test]
    fn a_file_past_the_measures_cap_is_not_loaded() {
        let bytes = letters_bytes(Vec::new());
        assert!(bytes.len() > 100);
        let dir = std::env::temp_dir().join(format!("lilyframe-truetype-cap-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("letters.ttf");
        std::fs::write(&file, &bytes).unwrap();
        let name = file.to_string_lossy().into_owned();
        let capped = (super::TrueType::<Small>::load(&name).is_none(), super::TrueType::<Small>::load(&format!("{name}#0")).is_none());
        let loaded = super::TrueType::<Fractional>::load(&name).is_some();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(capped, (true, true), "a file past the cap loaded");
        assert!(loaded, "the same file without a cap");
    }

    /// The sizes of 1 to 40 px a font of these tables is measured at in whole pixels.
    fn classic_sizes(more: Vec<(&'static [u8; 4], Vec<u8>)>) -> Vec<u32> {
        let font = letters_font(more);
        (1..=40).filter(|&size| font.gdi_classic(f64::from(size))).collect()
    }

    /// The rule on fonts made here, whatever fonts the machine has (the audit of lily/edge-line-fit, F1 and F2): the
    /// strikes that count are square and of more than three glyphs, in an `EBLC` of version 2.0; a size is measured
    /// in whole pixels with a strike at it, or anywhere in its `gasp` range when that range is grid-fitted only; and
    /// there an advance is the advance at the size rounded, rounded.
    #[test]
    fn whole_pixel_sizes_follow_the_strikes_and_the_gasp_ranges() {
        within_seconds(|| {
            let strike = |ppem: u8| (ppem, ppem, 4u16, 100u16);
            assert_eq!(classic_sizes(vec![]), [] as [u32; 0]);
            assert_eq!(classic_sizes(vec![(b"EBLC", eblc_of(0x0002_0000, &[strike(12), strike(15)]))]), [12, 15]);
            // Another version of the table, a strike that is not square, one of three glyphs (four count).
            assert_eq!(classic_sizes(vec![(b"EBLC", eblc_of(0x0003_0000, &[strike(12)]))]), [] as [u32; 0]);
            assert_eq!(
                classic_sizes(vec![(b"EBLC", eblc_of(0x0002_0000, &[(12, 13, 4, 100), (15, 15, 4, 6), (17, 17, 4, 7)]))]),
                [17]
            );
            // 1 024 strikes are read, 1 025 are none.
            let many = |count: usize| eblc_of(0x0002_0000, &vec![strike(9); count]);
            assert_eq!(classic_sizes(vec![(b"EBLC", many(1024))]), [9]);
            assert_eq!(classic_sizes(vec![(b"EBLC", many(1025))]), [] as [u32; 0]);
            // gasp: sizes to 8 grid-fitted only, 9 to 20 grid-fitted only, past them smoothed. A strike at 15: its whole
            // range, 9 to 20, and no size of the range before nor after.
            let eblc = || eblc_of(0x0002_0000, &[strike(15)]);
            let ranges = [(8u16, 1u16), (20, 1), (0xFFFF, 15)];
            assert_eq!(classic_sizes(vec![(b"EBLC", eblc()), (b"gasp", gasp_of(1, &ranges))]), (9..=20).collect::<Vec<u32>>());
            assert_eq!(classic_sizes(vec![(b"EBLC", eblc()), (b"gasp", gasp_of(0, &ranges))]), (9..=20).collect::<Vec<u32>>());
            // A gasp of another version is none: the strike's size alone.
            assert_eq!(classic_sizes(vec![(b"EBLC", eblc()), (b"gasp", gasp_of(2, &ranges))]), [15]);
            // A range that is not grid-fitted only (smoothed too) gives its strike's size alone, and ends the search: the
            // sizes to 10 are not of the grid-fitted range after it.
            let mixed = [(10u16, 3u16), (20, 1)];
            assert_eq!(classic_sizes(vec![(b"EBLC", eblc()), (b"gasp", gasp_of(1, &mixed))]), (11..=20).collect::<Vec<u32>>());
            let smoothed = [(20u16, 3u16)];
            assert_eq!(classic_sizes(vec![(b"EBLC", eblc()), (b"gasp", gasp_of(1, &smoothed))]), [15]);
            // A range starts after the one before it: a strike at 5, in a smoothed range to 10, is not of the grid-fitted
            // range from 11 to 20 after it.
            let early = eblc_of(0x0002_0000, &[strike(5)]);
            assert_eq!(classic_sizes(vec![(b"EBLC", early), (b"gasp", gasp_of(1, &mixed))]), [5]);
            // Grid-fitted only up to 0xFFFF: every size to 255 px, none past it (1e9 px, NaN, 0 and negative sizes neither).
            let all = letters_font(vec![(b"EBLC", eblc()), (b"gasp", gasp_of(1, &[(0xFFFF, 1)]))]);
            assert!(all.gdi_classic(1.0) && all.gdi_classic(255.9));
            for size in [256.0, 1e9, f64::INFINITY, f64::NAN, 0.0, 0.99, -15.0] {
                assert!(!all.gdi_classic(size), "{size}");
            }
            // The advance: 1 100 units of 2 048 are 8.056640625 px at 15 px; in whole pixels 8, at 15.5 px (as 16) 9.
            let font = letters_font(vec![(b"EBLC", eblc())]);
            assert_eq!(font.advance('a' as u32, 15.0), Some(8.0));
            assert_eq!(font.advance('a' as u32, 15.5), Some(9.0));
            assert_eq!(font.advance('a' as u32, 15.9), Some(9.0));
            assert_eq!(font.advance('a' as u32, 14.0), Some(1100.0 * 14.0 / 2048.0));
            assert_eq!(font.advance('a' as u32, 16.0), Some(1100.0 * 16.0 / 2048.0));
        });
    }

    /// The sizes are four words of 64 bits: a strike, a size of a range and the size asked for each in its own word,
    /// from 64 px on too (the audit of lily/edge-line-fit, mutants N07, a strike's bit set in the first word, and N16,
    /// `gdi_classic` reading the first word whatever the size).
    #[test]
    fn strikes_and_sizes_from_64_px_are_in_their_own_words() {
        within_seconds(|| {
            let strikes = [1u8, 63, 64, 100, 127, 128, 200, 255];
            // 1 and 63 in the first word; 64, 100 and 127 in the second (bits 0, 36, 63); 128 in the third (bit 0);
            // 200 and 255 in the fourth (bits 8, 63).
            let words: [u64; 4] = [1 << 1 | 1 << 63, 1 | 1 << 36 | 1 << 63, 1, 1 << 8 | 1 << 63];
            assert_eq!(gdi_sizes(&strikes, &[]), words);
            let eblc = || eblc_of(0x0002_0000, &strikes.map(|ppem| (ppem, ppem, 4u16, 100u16)));
            let font = letters_font(vec![(b"EBLC", eblc())]);
            let sizes: Vec<u32> = (1..=300).filter(|&size| font.gdi_classic(f64::from(size))).collect();
            assert_eq!(sizes, strikes.map(u32::from));
            // A size of another word with the same bit as a strike's: 36 and 164 (bit 36 of the first and third words),
            // 8 (bit 8 of the first) are none; 100.5 and 200.9 are 100 and 200.
            assert!(!font.gdi_classic(36.0) && !font.gdi_classic(164.0) && !font.gdi_classic(8.0));
            assert!(font.gdi_classic(100.5) && font.gdi_classic(200.9));
            // A strike at 100 alone, in a grid-fitted range from 65 to 130: the whole range, across the second and
            // third words, and nothing before nor after it.
            let ranges = [(64u16, 2u16), (130, 1), (0xFFFF, 2)];
            let strike = eblc_of(0x0002_0000, &[(100, 100, 4, 100)]);
            let ranged = letters_font(vec![(b"EBLC", strike), (b"gasp", gasp_of(1, &ranges))]);
            let sizes: Vec<u32> = (1..=300).filter(|&size| ranged.gdi_classic(f64::from(size))).collect();
            assert_eq!(sizes, (65..=130).collect::<Vec<u32>>());
        });
    }

    /// Blink asks no embedded bitmaps of Calibri and Courier New: a font of those families keeps its fractional
    /// advances. The family is the Windows English name 1 when there is one, whatever comes before it; else the
    /// first Windows one; else the first Macintosh one.
    #[test]
    fn the_blocked_families_keep_fractional_advances() {
        let eblc = || eblc_of(0x0002_0000, &[(15, 15, 4, 100)]);
        let sizes = |records: &[(u16, u16, u16, &str)]| classic_sizes(vec![(b"EBLC", eblc()), (b"name", name_of(records))]);
        assert_eq!(sizes(&[(3, 0x0409, 1, "Cambria")]), [15]);
        for family in ["Calibri", "Courier New"] {
            assert_eq!(sizes(&[(3, 0x0409, 1, family)]), [] as [u32; 0], "{family}");
            assert_eq!(sizes(&[(1, 0, 1, family)]), [] as [u32; 0], "{family}, Macintosh");
        }
        // Another name's identifier, a longer or a shorter family: not blocked.
        assert_eq!(sizes(&[(3, 0x0409, 4, "Calibri")]), [15]);
        assert_eq!(sizes(&[(3, 0x0409, 1, "Calibri Light")]), [15]);
        assert_eq!(sizes(&[(3, 0x0409, 1, "Calibr")]), [15]);
        // A Macintosh family is the whole string too, not its start (the audit, mutant N05).
        assert_eq!(sizes(&[(1, 0, 1, "Calibri Light")]), [15]);
        assert_eq!(sizes(&[(1, 0, 1, "Courier New Baltic")]), [15]);
        // A Windows family is compared by its UTF-16 code units, both bytes of each (the audit, mutant N04): letters
        // past U+00FF whose low byte is a letter of the family are not it ("Calibr" then U+0169, "Courier" U+0120 "New",
        // each letter of "Calibri" moved up by 0x100).
        let moved: String = "Calibri".chars().map(|c| char::from_u32(c as u32 + 0x100).unwrap()).collect();
        for family in ["Calibr\u{169}", "Courier\u{120}New", moved.as_str()] {
            assert_eq!(sizes(&[(3, 0x0409, 1, family)]), [15], "{family}");
        }
        // The English Windows record wins wherever it is; among records of a rank, the first.
        assert_eq!(sizes(&[(3, 0x040C, 1, "Calibri"), (3, 0x0409, 1, "Cambria")]), [15]);
        assert_eq!(sizes(&[(1, 0, 1, "Cambria"), (3, 0x040C, 1, "Calibri")]), [] as [u32; 0]);
        assert_eq!(sizes(&[(3, 0x0409, 1, "Calibri"), (3, 0x0409, 1, "Cambria")]), [] as [u32; 0]);
        assert_eq!(sizes(&[(3, 0x0409, 1, "Cambria"), (3, 0x0409, 1, "Calibri")]), [15]);
        assert_eq!(sizes(&[(3, 0x040C, 1, "Cambria"), (3, 0x0407, 1, "Calibri")]), [15]);
        // 4 096 records are looked at: the family in the 4 096th is found, in the 4 097th not.
        let mut records = vec![(3u16, 0x0409u16, 2u16, "Regular"); MAX_NAMES - 1];
        records.push((3, 0x0409, 1, "Calibri"));
        assert_eq!(sizes(&records), [] as [u32; 0]);
        records.insert(0, (3, 0x0409, 2, "Regular"));
        assert_eq!(sizes(&records), [15]);
    }

    /// Security (rule 6b): the tables read for the rule come from a page's own fonts too. Truncated, empty and hostile
    /// `EBLC`, `gasp` and `name` tables (counts past the table, offsets past its end, every byte 0xFF, seeded noise)
    /// are read without a panic and within their bytes; the audit's two shapes among them: a `gasp` of 65 535 ranges
    /// (walked once when the font is read; an advance then reads a bit) and 4 096 names of 64 KB each (compared where
    /// they lie, not decoded).
    #[test]
    fn hostile_bitmap_gasp_and_name_tables_are_read_within_their_bytes() {
        within_seconds(|| {
            let mut eblc = eblc_of(0x0002_0000, &[(15, 15, 4, 100)]);
            assert_eq!(bitmap_strikes(&eblc), [15]);
            // Its count says 1 000 strikes, then 2^32 - 1: only what the bytes hold, or nothing past the cap.
            eblc[4..8].copy_from_slice(&1000u32.to_be_bytes());
            assert_eq!(bitmap_strikes(&eblc), [15]);
            eblc[4..8].copy_from_slice(&u32::MAX.to_be_bytes());
            assert!(bitmap_strikes(&eblc).is_empty());
            for cut in 0..eblc.len() {
                assert!(bitmap_strikes(&eblc[..cut]).len() <= 1);
            }
            // gasp: 65 535 ranges below the size, then the same with the last at 0xFFFF grid-fitted only: the sizes are
            // found (none, then every size from 1: the strike is in the last range, which starts at 1), and the table
            // truncated anywhere is read within its bytes.
            let below = gasp_of(1, &vec![(0u16, 1u16); 65_535]);
            assert_eq!(gdi_sizes(&[15], &below), {
                let mut only = [0u64; 4];
                only[0] = 1 << 15;
                only
            });
            let mut last = vec![(0u16, 1u16); 65_534];
            last.push((0xFFFF, 1));
            let sizes = gdi_sizes(&[15], &gasp_of(1, &last));
            assert_eq!(sizes, [u64::MAX - 1, u64::MAX, u64::MAX, u64::MAX]);
            // A grid-fitted range to 0xFFFF with no strike in it: its strikes are looked for at 1 to 255 px only (the
            // four words hold no more), not up to its last size (the audit, mutant N09: an index past the words). With
            // no strike at all, a strike before the range, and one at 255, the last size there is.
            assert_eq!(gdi_sizes(&[], &gasp_of(1, &[(0xFFFF, 1)])), [0; 4]);
            assert_eq!(gdi_sizes(&[5], &gasp_of(1, &[(10, 2), (0xFFFF, 1)])), [1 << 5, 0, 0, 0]);
            assert_eq!(gdi_sizes(&[255], &gasp_of(1, &[(10, 2), (0xFFFF, 1)])), [u64::MAX << 11, u64::MAX, u64::MAX, u64::MAX]);
            let bare = letters_font(vec![(b"gasp", gasp_of(1, &[(0xFFFF, 1)]))]);
            assert!((1..=300).all(|size| !bare.gdi_classic(f64::from(size))));
            for cut in [0, 1, 3, 4, 7, 8, 100, 262_143] {
                let _ = gdi_sizes(&[15], &below[..cut.min(below.len())]);
            }
            // name: a record whose string lies past the table is skipped; 4 096 records naming 64 KB each are compared,
            // not decoded (no family is that long).
            let mut name = vec![0u8; 6 + 12];
            name[2..4].copy_from_slice(&1u16.to_be_bytes());
            name[4..6].copy_from_slice(&18u16.to_be_bytes());
            name[6..8].copy_from_slice(&3u16.to_be_bytes());
            name[12..14].copy_from_slice(&1u16.to_be_bytes());
            name[14..16].copy_from_slice(&0xFFFFu16.to_be_bytes());
            name[16..18].copy_from_slice(&0xFFFFu16.to_be_bytes());
            assert!(!blocked_family(&name));
            let mut heavy = vec![0, 0];
            heavy.extend_from_slice(&4096u16.to_be_bytes());
            heavy.extend_from_slice(&((6 + 12 * 4096) as u16).to_be_bytes());
            for _ in 0..4096 {
                for value in [3u16, 1, 0x0409, 1, 0xFFFE, 0] {
                    heavy.extend_from_slice(&value.to_be_bytes());
                }
            }
            heavy.extend(vec![0x41u8; 0xFFFE]);
            assert!(!blocked_family(&heavy));
            // Noise, and every byte set, at every length up to 300.
            let mut state = 0x2545_f491_4f6c_dd1du64;
            for length in 0..300usize {
                let noise: Vec<u8> = (0..length)
                    .map(|_| {
                        state ^= state << 13;
                        state ^= state >> 7;
                        state ^= state << 17;
                        state as u8
                    })
                    .collect();
                for bytes in [noise, vec![0xFF; length]] {
                    assert!(bitmap_strikes(&bytes).len() <= 1024);
                    let _ = gdi_sizes(&bitmap_strikes(&bytes), &bytes);
                    let _ = blocked_family(&bytes);
                }
            }
        });
    }
}

/// A font file and the face in it: "path#index" (1 to 4 digits) is a collection's face, a plain path face 0.
pub fn split_face(path: &str) -> (String, usize) {
    if let Some(hash) = path.rfind('#') {
        let digits = &path[hash + 1..];
        if (1..=4).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit()) {
            return (path[..hash].to_string(), digits.parse().unwrap_or(0));
        }
    }
    (path.to_string(), 0)
}

/// Whether `c` is drawn as nothing and takes no room (Unicode's Default_Ignorable_Code_Point, as HarfBuzz hides them:
/// joiners, variation selectors, marks of direction, tags; the soft hyphen and the Hangul fillers left out): the C#
/// `TrueTypeMetrics.DefaultIgnorable` and the engine's `frog_font_default_ignorable`, the same list.
pub fn default_ignorable(c: u32) -> bool {
    matches!(
        c,
        0x034F
            | 0x061C
            | 0x17B4..=0x17B5
            | 0x180B..=0x180F
            | 0x200B..=0x200F
            | 0x202A..=0x202E
            | 0x2060..=0x206F
            | 0xFE00..=0xFE0F
            | 0xFEFF
            | 0xFFF0..=0xFFF8
            | 0x1BCA0..=0x1BCA3
            | 0x1D173..=0x1D17A
            | 0xE0000..=0xE0FFF
    )
}
