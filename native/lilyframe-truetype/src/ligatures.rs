//! The letters a font draws as one glyph wherever they follow each other: `ffi` in Roboto, and the whole of `search` or
//! `keyboard_arrow_down` in an icon font (Material Icons). They are read from GSUB's ligature substitutions (lookups of
//! type 4, or 7 around one) under the features every text has: `liga`, `clig` and `rlig`. What depends on the letters
//! around (`calt`) is not read. Apple's own faces (Times, Helvetica) say theirs in `morx`: for those the usual sequences
//! are proposed, and whoever shapes them says which ones the face joins.

use crate::{default_features, feature_lookups, u16_at, u32_at};

/// The sequences proposed of a font that joins its letters by `morx`, the longest first.
const USUAL: [&str; 5] = ["ffi", "ffl", "ff", "fi", "fl"];

#[derive(Default)]
pub(crate) struct Ligatures {
    /// In the order the font applies them; each one's first glyphs, sorted, and where their sets are in `sets`.
    lookups: Vec<Vec<(u16, u32)>>,
    /// Each set: how many ligatures it has, then of each its glyph, how many glyphs come after the first, and those.
    sets: Vec<u16>,
    /// It has no GSUB and a `morx`.
    usual: bool,
    /// The ASCII characters a ligature begins with (`TrueType::may_join`: most words have none).
    pub(crate) ascii: u128,
}

impl Ligatures {
    pub(crate) fn read(gsub: &[u8], morx: bool) -> Ligatures {
        if gsub.is_empty() {
            return Ligatures { usual: morx, ascii: if morx { 1 << b'f' } else { 0 }, ..Ligatures::default() };
        }
        let mut read = Ligatures::default();
        // (A malformed table joins nothing.)
        if read.read_gsub(gsub).is_none() {
            read = Ligatures::default();
        }
        read.lookups.shrink_to_fit();
        read.sets.shrink_to_fit();
        read
    }

    pub(crate) fn any(&self) -> bool {
        self.usual || !self.lookups.is_empty()
    }

    fn read_gsub(&mut self, gsub: &[u8]) -> Option<()> {
        let word = |at: usize| u16_at(gsub, at).map(|v| v as usize);
        let (scripts, features, lookups) = (word(4)?, word(6)?, word(8)?);
        let feature_count = word(features)?;
        let indices = default_features(gsub, scripts)?.unwrap_or_else(|| (0..feature_count).collect());
        let wanted = |tag: &[u8]| matches!(tag, b"liga" | b"clig" | b"rlig");
        let lookup_count = word(lookups)?;
        for index in feature_lookups(gsub, features, feature_count, indices, wanted)? {
            if index >= lookup_count {
                continue;
            }
            let lookup = lookups + word(lookups + 2 + 2 * index)?;
            let mut firsts = Vec::new();
            for s in 0..word(lookup + 4)? {
                let mut subtable = lookup + word(lookup + 6 + 2 * s)?;
                let mut kind = word(lookup)?;
                if kind == 7 {
                    kind = word(subtable + 2)?;
                    subtable += u32_at(gsub, subtable + 4)? as usize;
                }
                if kind == 4 && word(subtable)? == 1 {
                    self.read_subtable(gsub, subtable, &mut firsts)?;
                }
            }
            if !firsts.is_empty() {
                // (Stable: a first glyph of two subtables is looked for in the earlier one first.)
                firsts.sort_by_key(|&(glyph, _)| glyph);
                self.lookups.push(firsts);
            }
        }
        Some(())
    }

    fn read_subtable(&mut self, gsub: &[u8], subtable: usize, firsts: &mut Vec<(u16, u32)>) -> Option<()> {
        let word = |at: usize| u16_at(gsub, at).map(|v| v as usize);
        let coverage = subtable + word(subtable + 2)?;
        let set_count = word(subtable + 4)?;
        let (format, count) = (word(coverage)?, word(coverage + 2)?);
        let mut covered: Vec<(u16, usize)> = Vec::new();
        for i in 0..count {
            if format == 1 {
                covered.push((word(coverage + 4 + 2 * i)? as u16, i));
            } else {
                let range = coverage + 4 + 6 * i;
                let (first, last, index) = (word(range)?, word(range + 2)?, word(range + 4)?);
                // (A glyph past the last set has none: a hostile font's ranges are not walked through.)
                covered.extend((first..=last).zip(index..set_count).map(|(glyph, set)| (glyph as u16, set)));
            }
            // (Each first glyph has two bytes of the table to itself, unless its ranges overlap.)
            if covered.len() > gsub.len() {
                return None;
            }
        }
        for (glyph, index) in covered.into_iter().filter(|&(_, index)| index < set_count) {
            let set = subtable + word(subtable + 6 + 2 * index)?;
            let at = self.sets.len();
            let ligatures = word(set)?;
            self.sets.push(ligatures as u16);
            if self.sets.len() > gsub.len() {
                return None;
            }
            for k in 0..ligatures {
                let ligature = set + word(set + 2 + 2 * k)?;
                let after = word(ligature + 2)?.checked_sub(1)?;
                self.sets.extend([word(ligature)? as u16, after as u16]);
                for c in 0..after {
                    self.sets.push(word(ligature + 4 + 2 * c)? as u16);
                }
                // What a font says takes no more room here than in its table, unless its sets overlap (a small file whose
                // every set is the same long one).
                if self.sets.len() > gsub.len() {
                    return None;
                }
            }
            firsts.push((glyph, at as u32));
        }
        Some(())
    }

    /// Whether a ligature begins with this glyph.
    pub(crate) fn begins(&self, glyph: u16) -> bool {
        self.lookups.iter().any(|firsts| firsts.binary_search_by_key(&glyph, |f| f.0).is_ok())
    }

    /// The ligature of a lookup at `at` of the glyphs `run`: its glyph, and how many it takes.
    fn applied(&self, firsts: &[(u16, u32)], run: &[(u16, usize, usize)], at: usize) -> Option<(u16, usize)> {
        let first = run[at].0;
        let from = firsts.partition_point(|f| f.0 < first);
        for &(_, set) in firsts[from..].iter().take_while(|f| f.0 == first) {
            let mut place = set as usize + 1;
            for _ in 0..self.sets[set as usize] {
                let (glyph, after) = (self.sets[place], self.sets[place + 1] as usize);
                let rest = &self.sets[place + 2..place + 2 + after];
                if run.get(at + 1..at + 1 + after).is_some_and(|next| next.iter().map(|g| g.0).eq(rest.iter().copied())) {
                    return Some((glyph, after + 1));
                }
                place += 2 + after;
            }
        }
        None
    }

    /// The ligatures of a word, given its characters and their glyphs: where each begins, how many characters it takes, and
    /// its glyph (0 where `morx` says it).
    pub(crate) fn of_word(&self, word: &[char], glyph: impl Fn(char) -> u16) -> Vec<(usize, usize, u16)> {
        if self.usual {
            let mut found = Vec::new();
            let mut at = 0;
            while at < word.len() {
                let usual = USUAL.iter().find(|s| word[at..].starts_with(&s.chars().collect::<Vec<_>>()));
                if let Some(s) = usual {
                    found.push((at, s.len(), 0));
                }
                at += usual.map_or(1, |s| s.len());
            }
            return found;
        }
        // (A glyph, the character it begins at and how many it stands for.)
        let mut run: Vec<(u16, usize, usize)> = word.iter().enumerate().map(|(i, &c)| (glyph(c), i, 1)).collect();
        for firsts in &self.lookups {
            let (mut at, mut kept) = (0, 0);
            while at < run.len() {
                let (mut glyph, mut taken) = (run[at], 1);
                if let Some((ligature, count)) = self.applied(firsts, &run, at) {
                    glyph = (ligature, glyph.1, run[at..at + count].iter().map(|g| g.2).sum());
                    taken = count;
                }
                run[kept] = glyph;
                kept += 1;
                at += taken;
            }
            run.truncate(kept);
        }
        run.into_iter().filter(|g| g.2 > 1).map(|(glyph, at, characters)| (at, characters, glyph)).collect()
    }
}
