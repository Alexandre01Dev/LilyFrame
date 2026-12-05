//! A font file read as a browser lays text out with it (the C# host's TrueTypeMetrics and TrueTypeKerning): unhinted
//! fractional advances from `hmtx`, line metrics rounded as Chromium rounds them (`OS/2` win metrics unless
//! USE_TYPO_METRICS, `hhea` otherwise), the Unicode `cmap` (formats 12 and 4), and kerning from GPOS PairPos (the
//! `kern` feature of the Latin or default script), or the old `kern` table.

use std::collections::HashMap;

pub struct TrueType {
    pub units_per_em: u16,
    advances: Vec<u16>,
    glyphs: CharacterMap,
    vertical: Vertical,
    kerning: Kerning,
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

/// A glyph code point's glyph: U+100000 + n names glyph n (MathML's glyph variants, which no code point maps to: the
/// engine draws them so); None for any other code point (the C# `TrueTypeMetrics.GlyphCodePoint`).
pub fn glyph_code_point(c: u32) -> Option<u32> {
    (0x100000..=0x10FFFD).contains(&c).then(|| c - 0x100000)
}

impl TrueType {
    /// A font file, or a collection's face named "path#index" (msyh.ttc#1: the C# host's TrueTypeMetrics.Load).
    pub fn load(path: &str) -> Option<TrueType> {
        let (file, face) = split_face(path);
        Self::parse_face(&std::fs::read(&*crate::site::os_path(&file)).ok()?, face)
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
        Some(TrueType { units_per_em, advances, glyphs: character_map(table(b"cmap")?)?, vertical, kerning })
    }

    /// Whether the font maps `c` to a glyph (glyph 0, "missing", does not count); a glyph code point names one.
    pub fn has(&self, c: u32) -> bool {
        glyph_code_point(c).is_some() || self.glyphs.get(c).is_some_and(|g| g != 0)
    }

    /// The glyph the character map gives `c` (not a glyph code point's: kerning reads characters).
    pub fn glyph(&self, c: u32) -> Option<u32> {
        self.glyphs.get(c).filter(|&g| g != 0)
    }

    /// The advance of `c` at `size` pixels, `None` when the font has no glyph for it; a glyph code point's glyph's.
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
        Some(advance as f64 * size / self.units_per_em as f64)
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
        let Some(arial) = TrueType::load("C:/Windows/Fonts/arial.ttf") else { return };
        assert_eq!(arial.units_per_em, 2048);
        // Arial's 'A' is 1366 units: 10.671875 px at 16 px.
        assert!((arial.advance('A' as u32, 16.0).unwrap() - 1366.0 * 16.0 / 2048.0).abs() < 1e-9);
        assert_eq!(arial.line_metrics(16.0), (14.0, 3.0, 1.0));
        assert!(arial.kerns());
        let pairs = arial.kerning_pairs(&['A' as u32, 'V' as u32], 16.0);
        assert!(pairs.iter().any(|&(l, r, a)| l == 'A' as u32 && r == 'V' as u32 && a < 0.0));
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
