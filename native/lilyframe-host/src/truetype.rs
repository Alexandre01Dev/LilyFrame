//! A font file read as a browser lays text out with it (the C# host's TrueTypeMetrics and TrueTypeKerning): unhinted
//! fractional advances from `hmtx` (whole pixels at the sizes the font has embedded bitmaps for, as Edge measures them:
//! `gdi_classic`), line metrics rounded as Chromium rounds them (`OS/2` win metrics unless
//! USE_TYPO_METRICS, `hhea` otherwise), the Unicode `cmap` (formats 12 and 4), and kerning from GPOS PairPos (the
//! `kern` feature of the Latin or default script), or the old `kern` table.

use std::collections::HashMap;

pub struct TrueType {
    pub units_per_em: u16,
    advances: Vec<u16>,
    glyphs: CharacterMap,
    vertical: Vertical,
    kerning: Kerning,
    /// The sizes (pixels per em) of its embedded bitmap strikes (`EBLC`), and its `gasp` ranges (each one's last size
    /// and flags, in order): what `gdi_classic` reads.
    strikes: Vec<u8>,
    gasp: Vec<(u16, u16)>,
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

/// A font's family name (`name` table, name 1): the Windows Unicode record in English when there is one, else the
/// first Windows or Macintosh Roman record.
fn family_name(name: &[u8]) -> Option<String> {
    let (count, strings) = (u16_at(name, 2)? as usize, u16_at(name, 4)? as usize);
    let mut found: Option<(u32, String)> = None;
    for i in 0..count.min(4096) {
        let at = 6 + 12 * i;
        let (platform, language, id) = (u16_at(name, at)?, u16_at(name, at + 4)?, u16_at(name, at + 6)?);
        if id != 1 || !matches!(platform, 1 | 3) {
            continue;
        }
        let (length, offset) = (u16_at(name, at + 8)? as usize, u16_at(name, at + 10)? as usize);
        let Some(bytes) = name.get(strings + offset..strings + offset + length) else { continue };
        let text = if platform == 3 {
            String::from_utf16_lossy(&bytes.chunks_exact(2).map(|pair| u16::from_be_bytes([pair[0], pair[1]])).collect::<Vec<_>>())
        } else {
            bytes.iter().map(|&byte| byte as char).collect()
        };
        // Windows, English (United States) first; then any Windows record; then Macintosh.
        let rank = match (platform, language) {
            (3, 0x0409) => 0,
            (3, _) => 1,
            _ => 2,
        };
        if found.as_ref().is_none_or(|&(best, _)| rank < best) {
            found = Some((rank, text));
        }
    }
    found.map(|(_, text)| text)
}

/// A font's `gasp` ranges: each one's last size and its flags.
fn gasp_ranges(gasp: &[u8]) -> Vec<(u16, u16)> {
    let (Some(0 | 1), Some(count)) = (u16_at(gasp, 0), u16_at(gasp, 2)) else { return Vec::new() };
    (0..count as usize)
        .map_while(|i| Some((u16_at(gasp, 4 + 4 * i)? as u16, u16_at(gasp, 6 + 4 * i)? as u16)))
        .collect()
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

impl TrueType {
    /// A font file, or a collection's face named "path#index" (msyh.ttc#1: the C# host's TrueTypeMetrics.Load).
    pub fn load(path: &str) -> Option<TrueType> {
        let (file, face) = split_face(path);
        Self::parse_face(&std::fs::read(&*lilyframe_compiler::site::os_path(&file)).ok()?, face)
    }

    pub fn parse(font: &[u8]) -> Option<TrueType> {
        Self::parse_face(font, 0)
    }

    /// A single font, or face `face` of a collection ('ttcf': its tables at the face's offset).
    pub fn parse_face(font: &[u8], face: usize) -> Option<TrueType> {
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
        let kerning = Kerning::read(table(b"GPOS").unwrap_or(&[]), table(b"kern").unwrap_or(&[]));
        // Blink asks no embedded bitmaps of these two families (`bitmap_glyphs_block_list.cc`, Chromium 158, BSD:
        // "Calibri is the only font we encountered which has embedded bitmaps and vector outlines for Latin glyphs"):
        // they keep their fractional advances at every size.
        let blocked = table(b"name").and_then(family_name).is_some_and(|family| family == "Calibri" || family == "Courier New");
        let strikes = if blocked { Vec::new() } else { table(b"EBLC").map(bitmap_strikes).unwrap_or_default() };
        let gasp = table(b"gasp").map(gasp_ranges).unwrap_or_default();
        Some(TrueType { units_per_em, advances, glyphs: character_map(table(b"cmap")?)?, vertical, kerning, strikes, gasp })
    }

    pub fn has(&self, c: u32) -> bool {
        glyph_code_point(c).is_some() || self.glyphs.get(c).is_some_and(|g| g != 0)
    }

    pub fn glyph(&self, c: u32) -> Option<u32> {
        glyph_code_point(c).or_else(|| self.glyphs.get(c).filter(|&g| g != 0))
    }

    /// Whether Edge measures the font at `size` pixels as GDI did, each advance a whole number of pixels: Skia's
    /// DirectWrite scaler takes `DWRITE_MEASURING_MODE_GDI_CLASSIC` when embedded bitmaps are wanted (Blink asks for
    /// them) and the font has a bitmap strike at that size, or anywhere in its `gasp` range when that range is
    /// grid-fitted only (`SkScalerContext_win_dw.cpp`, `SkScalerContext_DW`'s constructor and `has_bitmap_strike`, Skia
    /// m158, BSD; read and reimplemented). Cambria has strikes at 12, 13, 15, 16, 17 and 19: Edge 158 sets "season" 42
    /// px wide in Cambria at 15 px, its `hmtx` advances add up to 43.86 (and a line of a justified column 270 px wide
    /// took a word less than Edge's: corpus layout-multicol). Calibri has the same strikes, and Blink asks none of it
    /// (`TrueType::load`): its advances stay fractional.
    pub fn gdi_classic(&self, size: f64) -> bool {
        if self.strikes.is_empty() || !(size > 0.0) {
            return false;
        }
        // The size Skia asks GDI-compatible metrics for, rounded to 1/64, then truncated to pixels per em.
        let ppem = ((size * 64.0).round() / 64.0).trunc();
        if !(1.0..=255.0).contains(&ppem) {
            return false;
        }
        let ppem = ppem as u16;
        let (mut from, mut to) = (ppem, ppem);
        let mut first = 0u16;
        for &(last, flags) in &self.gasp {
            if ppem <= last {
                // Grid-fitted only (GASP_GRIDFIT alone): the whole range counts.
                if flags == 1 {
                    (from, to) = (first, last);
                }
                break;
            }
            first = last.saturating_add(1);
        }
        self.strikes.iter().any(|&strike| (from..=to).contains(&u16::from(strike)))
    }

    /// The advance of `c` at `size` pixels, `None` when the font has no glyph for it: a whole number of pixels where
    /// Edge measures the font as GDI did (`gdi_classic`), the advance at the size rounded to whole pixels per em, rounded
    /// (Edge's widths for Cambria at 15 px, nine strings probed; at 12.5 and 12.9 px its widths at 13, at 15.5 those at
    /// 16, at 13.5 and 19.5 whole pixels of 14 and 20, sizes it has no strike for).
    pub fn advance(&self, c: u32, size: f64) -> Option<f64> {
        let glyph = self.glyph(c)? as usize;
        // A default ignorable takes no room whatever the font gives it, as HarfBuzz hides it (Segoe UI Emoji's VS16 is
        // 21.97 px wide at 16 px; a ❤️ is one heart wide in Edge): the C# TrueTypeMetrics.Advance.
        if default_ignorable(c) {
            return Some(0.0);
        }
        let advance = self.advances[glyph.min(self.advances.len() - 1)];
        let advance = advance as f64 / self.units_per_em as f64;
        Some(if self.gdi_classic(size) { (advance * size.round()).round() } else { advance * size })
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
        let groups = u32_at(cmap, at + 12)? as usize;
        let mut list = Vec::with_capacity(groups.min(cmap.len() / 12));
        for g in 0..groups {
            let group = at + 16 + 12 * g;
            list.push((u32_at(cmap, group)?, u32_at(cmap, group + 4)?, u32_at(cmap, group + 8)?));
        }
        let sorted = list.iter().all(|g| g.0 <= g.1) && list.windows(2).all(|w| w[0].1 < w[1].0);
        return Some(CharacterMap::Groups(list, sorted));
    }
    let mut glyphs = HashMap::new();
    let at = format4?;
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
                glyphs.insert(c, glyph);
            }
            c += 1;
        }
    }
    Some(CharacterMap::Points(glyphs))
}

/// A font's Unicode `cmap`: format 12's groups as they are, looked up by halving (a group can span a million code points:
/// expanding them one by one, a font of 1.4 KB took 17 s, audit of 2026-11-25 M11), or format 4's code points.
pub(crate) enum CharacterMap {
    /// (first, last, glyph of the first) in the table's order, and whether they rise without overlapping (else the last
    /// group holding a code point wins, as when they were expanded in order).
    Groups(Vec<(u32, u32, u32)>, bool),
    Points(HashMap<u32, u32>),
}

impl CharacterMap {
    /// The glyph of `c` (0 for .notdef), None when the table has none.
    pub(crate) fn get(&self, c: u32) -> Option<u32> {
        match self {
            CharacterMap::Points(points) => points.get(&c).copied(),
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
        if !k.lookups.is_empty() || kern.is_empty() {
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
        let mut feature_indices: Option<Vec<usize>> = None;
        for script in [b"latn", b"DFLT"] {
            let count = self.u16(scripts)?;
            for i in 0..count {
                if feature_indices.is_some() {
                    break;
                }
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
                feature_indices = Some((0..n).map(|k| self.u16(lang_sys + 6 + 2 * k)).collect::<Option<Vec<_>>>()?);
            }
            if feature_indices.is_some() {
                break;
            }
        }
        let feature_count = self.u16(features)?;
        let feature_indices = feature_indices.unwrap_or_else(|| (0..feature_count).collect());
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
        let lookup_count = self.u16(lookups)?;
        for index in lookup_indices {
            if index >= lookup_count {
                continue;
            }
            let lookup = lookups + self.u16(lookups + 2 + 2 * index)?;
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
            if !subtables.is_empty() {
                self.lookups.push(subtables);
            }
        }
        Some(())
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

    #[test]
    fn arial_reads_as_a_browser_reads_it() {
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
    }

    /// Cambria has embedded bitmaps at 12, 13, 15, 16, 17 and 19 px: Edge 158 measures it there with whole-pixel
    /// advances (probed 2026-11-25, `font: 15px Cambria`, `font-kerning: none`: these widths), and with its fractional
    /// ones elsewhere.
    #[test]
    fn a_font_with_bitmap_strikes_is_measured_in_whole_pixels_at_their_sizes() {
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
    }

    /// Security (rule 6b): the tables read for the rule come from a page's own fonts too. Truncated, empty and hostile
    /// `EBLC`, `gasp` and `name` tables (counts past the table, offsets past its end, every byte 0xFF, seeded noise)
    /// are read without a panic, give no strike past what the bytes hold and at most the counts the readers cap.
    #[test]
    fn hostile_bitmap_gasp_and_name_tables_are_read_within_their_bytes() {
        // A valid EBLC of one strike at 15 px, glyphs 4 to 100.
        let mut eblc = vec![0u8; 8 + 48];
        eblc[..4].copy_from_slice(&0x0002_0000u32.to_be_bytes());
        eblc[4..8].copy_from_slice(&1u32.to_be_bytes());
        eblc[8 + 40..8 + 42].copy_from_slice(&4u16.to_be_bytes());
        eblc[8 + 42..8 + 44].copy_from_slice(&100u16.to_be_bytes());
        (eblc[8 + 44], eblc[8 + 45]) = (15, 15);
        assert_eq!(bitmap_strikes(&eblc), [15]);
        // Its count says 1 000 strikes, then 2^32 - 1: only what the bytes hold, or nothing past the cap.
        eblc[4..8].copy_from_slice(&1000u32.to_be_bytes());
        assert_eq!(bitmap_strikes(&eblc), [15]);
        eblc[4..8].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(bitmap_strikes(&eblc).is_empty());
        for cut in 0..eblc.len() {
            assert!(bitmap_strikes(&eblc[..cut]).len() <= 1);
        }
        // gasp: a count past the table gives the ranges that are there.
        let gasp = [0u8, 1, 0xFF, 0xFF, 0, 8, 0, 1, 0xFF, 0xFF, 0, 15];
        assert_eq!(gasp_ranges(&gasp), [(8, 1), (0xFFFF, 15)]);
        assert!(gasp_ranges(&gasp[..5]).is_empty() && gasp_ranges(&[]).is_empty());
        // name: a record whose string lies past the table is skipped.
        let mut name = vec![0u8; 6 + 12];
        name[2..4].copy_from_slice(&1u16.to_be_bytes());
        name[4..6].copy_from_slice(&18u16.to_be_bytes());
        name[6..8].copy_from_slice(&3u16.to_be_bytes());
        name[12..14].copy_from_slice(&1u16.to_be_bytes());
        name[14..16].copy_from_slice(&0xFFFFu16.to_be_bytes());
        name[16..18].copy_from_slice(&0xFFFFu16.to_be_bytes());
        assert_eq!(family_name(&name), None);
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
                assert!(gasp_ranges(&bytes).len() <= length / 4);
                let _ = family_name(&bytes);
            }
        }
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
