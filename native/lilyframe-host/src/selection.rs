//! Text selected as in a browser (the C# host's LilyTextSelection): the text lines the core drew, each character's
//! place on its line (spaces, which the core draws no glyph for, placed from the font's advances), a selection
//! between two places, words, a whole text, everything, and the copied text with its line breaks as innerText puts them.

use std::collections::HashMap;
use std::ops::Range;

use crate::core;
use crate::document::Document;
use crate::page::Page;
use crate::style::{
    DISPLAY_INLINE, DISPLAY_INLINE_BLOCK, DISPLAY_INLINE_FLEX, DISPLAY_INLINE_GRID, DISPLAY_INLINE_TABLE, DISPLAY_NONE,
    DISPLAY_TABLE_CELL,
};

/// How selected text looks and how it is selected.
#[derive(Debug, Clone, PartialEq)]
pub struct SelectionStyle {
    pub select_trailing_whitespace: bool,
    pub background: u32,
    pub text: u32,
    pub hold_selects_word: bool,
    pub hold_delay: f64,
    pub enabled: bool,
}

impl SelectionStyle {
    pub fn windows() -> Self {
        Self {
            background: 0x3367D1FF,
            text: 0xFFFFFFFF,
            select_trailing_whitespace: true,
            hold_selects_word: false,
            hold_delay: 0.5,
            enabled: true,
        }
    }
    pub fn macos() -> Self {
        Self { background: seen_through(0xB3D7FFFF), text: 0, select_trailing_whitespace: false, ..Self::windows() }
    }
    pub fn linux() -> Self {
        Self { background: 0x3584E4FF, text: 0xFFFFFFFF, select_trailing_whitespace: false, ..Self::windows() }
    }
    pub fn platform() -> Self {
        if cfg!(target_os = "macos") {
            Self::macos()
        } else if cfg!(target_os = "linux") {
            Self::linux()
        } else {
            Self::windows()
        }
    }
}

/// The system's selection colour as Chromium paints it: an opaque one is made translucent, the same on white, so that
/// what is selected on a dark page keeps its light text readable (Blink's `Color::BlendWithWhite`: the least opaque of
/// four alphas that can give it). A page's own `::selection` is painted as it wrote it.
pub(crate) fn seen_through(rgba: u32) -> u32 {
    if rgba & 0xFF != 0xFF {
        return rgba;
    }
    let mut out = rgba;
    for alpha in [153i32, 170, 187, 204] {
        let parts = [24, 16, 8].map(|shift| ((((rgba >> shift) & 0xFF) as i32 - (255 - alpha)) as f32 / (alpha as f32 / 255.0)) as i32);
        out = parts.iter().fold(0, |v, &c| v << 8 | c.clamp(0, 255) as u32) << 8 | alpha as u32;
        if parts.iter().all(|&c| c >= 0) {
            break;
        }
    }
    out
}

/// A place in a text leaf: the leaf and a character offset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub leaf: usize,
    pub offset: usize,
}

/// One line of a text leaf, as drawn, in window coordinates.
#[derive(Debug, Clone)]
pub struct Line {
    pub leaf: usize,
    pub order: usize,
    pub start: usize,
    pub characters: Vec<char>,
    pub starts: Vec<f32>,
    pub end: f32,
    pub top: f32,
    pub bottom: f32,
    pub baseline: f32,
    /// For each glyph drawn, the index of its character on the line.
    pub glyphs: Vec<usize>,
    /// The leaf's shift its top, bottom and baseline have (the scroll, for what is not fixed).
    pub shift: f32,
}

impl Line {
    pub fn left(&self) -> f32 {
        self.starts.first().copied().unwrap_or(self.end)
    }
}

#[derive(Default)]
pub struct TextSelection {
    pub lines: Vec<Line>,
    by_command: HashMap<usize, usize>,
    order: Option<HashMap<usize, usize>>,
    /// The display list's revision and the origin the lines were read at.
    measured: Option<(u64, (f32, f32))>,
    /// When only one edited field's leaf was measured (`measure_leaf`): `(revision, origin, leaf)`.
    measured_leaf: Option<(u64, (f32, f32), usize)>,
    pub anchor: Option<Place>,
    pub focus: Option<Place>,
}

pub fn is_word_character(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '\'' | '\u{2019}' | '_')
}

/// What a pass over the text's lines has asked the fonts of each letter: a page's letters are the same few, thousands of
/// times, and each asking named its face's file, found it and read its table again.
#[derive(Default)]
struct Letters {
    styles: Vec<LettersOf>,
    at: usize,
}

struct LettersOf {
    face: String,
    /// Its size, its letters' spacing, its words'.
    set: [u64; 3],
    /// How far each letter advances, and whether it only goes on with the one before (`Document::continues`).
    known: HashMap<char, (f64, bool)>,
}

impl Letters {
    /// The letters asked for next are of this style.
    fn of(&mut self, style: &crate::page::TextStyle, word_spacing: f64) {
        let set = [style.font_size, style.letter_spacing, word_spacing].map(f64::to_bits);
        self.at = self.styles.iter().position(|s| s.set == set && s.face == style.face).unwrap_or_else(|| {
            self.styles.push(LettersOf { face: style.face.clone(), set, known: HashMap::new() });
            self.styles.len() - 1
        });
    }

    fn letter(&mut self, document: &mut Document, style: &crate::page::TextStyle, word_spacing: f64, c: char) -> (f64, bool) {
        *self.styles[self.at].known.entry(c).or_insert_with(|| (document.advance(style, word_spacing, c), document.continues(style, c)))
    }
}

impl TextSelection {
    pub fn is_empty(&self) -> bool {
        match (self.anchor, self.focus) {
            (Some(a), Some(f)) => a == f,
            _ => true,
        }
    }

    /// Resets the selection and its measured lines on rebase while keeping heap capacities for the next frame.
    pub fn reset(&mut self) {
        self.lines.clear();
        self.by_command.clear();
        self.order = None;
        self.measured = None;
        self.measured_leaf = None;
        self.anchor = None;
        self.focus = None;
    }

    /// Reads the lines of every text leaf from the display list (window coordinates: origin, and each leaf's shift).
    pub fn measure(&mut self, page: &Page, document: &mut Document, origin: (f32, f32), shift: &dyn Fn(usize) -> f32) {
        // The same display list at the same origin: only the shifts may have changed (a scroll), each line moved by its own.
        if self.measured == Some((document.paint_read(), origin)) {
            for line in &mut self.lines {
                let dy = shift(line.leaf);
                if dy != line.shift {
                    let by = dy - line.shift;
                    (line.top, line.bottom, line.baseline, line.shift) = (line.top + by, line.bottom + by, line.baseline + by, dy);
                }
            }
            return;
        }
        self.measured = Some((document.paint_read(), origin));
        self.measured_leaf = None;
        self.measure_filtered(page, document, origin, shift, None);
    }

    /// Reads only the lines of the leaves among `nodes` (an editing host's), for a question asked once.
    pub(crate) fn measure_nodes(&mut self, page: &Page, document: &mut Document, origin: (f32, f32), shift: &dyn Fn(usize) -> f32, nodes: Range<usize>) {
        (self.measured, self.measured_leaf) = (None, None);
        self.measure_filtered(page, document, origin, shift, Some(nodes));
    }

    /// Reads only the lines of `target_leaf` (for an active input/textarea caret when no page text selection is active).
    pub fn measure_leaf(&mut self, page: &Page, document: &mut Document, origin: (f32, f32), target_leaf: usize, dy: f32) {
        let rev = document.paint_read();
        if self.measured == Some((rev, origin)) || self.measured_leaf == Some((rev, origin, target_leaf)) {
            for line in &mut self.lines {
                if line.leaf == target_leaf && dy != line.shift {
                    let by = dy - line.shift;
                    (line.top, line.bottom, line.baseline, line.shift) = (line.top + by, line.bottom + by, line.baseline + by, dy);
                }
            }
            return;
        }
        self.measured = None;
        self.measured_leaf = Some((rev, origin, target_leaf));
        self.measure_filtered(page, document, origin, &|_| dy, Some(target_leaf..target_leaf + 1));
    }

    fn measure_filtered(
        &mut self,
        page: &Page,
        document: &mut Document,
        origin: (f32, f32),
        shift: &dyn Fn(usize) -> f32,
        only: Option<Range<usize>>,
    ) {
        if only.is_none() && self.order.is_none() {
            let mut order = HashMap::new();
            for (i, n) in (0..page.nodes.len()).filter(|&n| page.nodes[n].text.is_some()).enumerate() {
                order.insert(n, i);
            }
            self.order = Some(order);
        }
        self.lines.clear();
        self.by_command.clear();
        let mut cursors: HashMap<usize, usize> = HashMap::new();
        let (mut shown_leaf, mut shown): (Option<usize>, Vec<char>) = (None, Vec::new());
        let mut letters = Letters::default();
        let commands = std::mem::take(&mut document.paint);
        for (i, command) in commands.iter().enumerate() {
            if command.kind != core::PAINT_TEXT {
                continue;
            }
            let Some(drawn) = document.node_of(command.node) else { continue };
            let leaf = page.stands_for(drawn).unwrap_or(drawn);
            if only.as_ref().is_some_and(|nodes| !nodes.contains(&leaf)) {
                continue;
            }
            let Some(full) = page.nodes[leaf].text.as_ref() else { continue };
            let full: Vec<char> = full.chars().collect();
            // The text as the core has it: as many characters, some standing for several drawn as one glyph (`clusters`).
            // (Read once for a leaf's lines, which follow each other.)
            if shown_leaf != Some(drawn) {
                shown = document.core_text(page, drawn).unwrap_or_default().chars().collect();
                if shown.len() != full.len() {
                    shown.clone_from(&full);
                }
                shown_leaf = Some(drawn);
            }
            let style = page.nodes[drawn].text_style.clone();
            let word_spacing = page.nodes[drawn].style.word_spacing();
            let dy = shift(leaf);
            let start = *cursors.get(&leaf).unwrap_or(&0);
            let mut cursor = start;
            let mut characters = Vec::new();
            let mut starts = Vec::new();
            let mut glyphs = Vec::new();
            let mut end: Option<f32> = None;
            let left = origin.0 + command.rect.x;
            letters.of(&style, word_spacing);
            let spaces = |at: f32,
                          cursor: &mut usize,
                          characters: &mut Vec<char>,
                          starts: &mut Vec<f32>,
                          end: &mut Option<f32>,
                          document: &mut Document,
                          letters: &mut Letters| {
                let mut at = at;
                while *cursor < full.len() && full[*cursor].is_whitespace() {
                    let space = full[*cursor];
                    characters.push(space);
                    starts.push(at);
                    if space != '\n' && space != '\r' {
                        at += letters.letter(document, &style, word_spacing, space).0 as f32;
                    }
                    *end = Some(at);
                    *cursor += 1;
                    if space == '\n' || space == '\r' && (*cursor >= full.len() || full[*cursor] != '\n') {
                        break;
                    }
                }
            };
            let placed: Vec<core::PaintGlyph> = document.glyphs_of(command).to_vec();
            for glyph in placed {
                let Some(ch) = glyph.character() else { continue };
                let x = origin.0 + glyph.x;
                if !characters.is_empty() && letters.letter(document, &style, word_spacing, ch).1 {
                    // The letters after a ligature's first came with it.
                    glyphs.push(characters.len() - 1);
                    continue;
                }
                if ch.is_whitespace() && cursor < full.len() && full[cursor].is_whitespace() {
                    // A space the core draws as a glyph (a no-break space): this character, where its glyph is.
                    glyphs.push(characters.len());
                    characters.push(full[cursor]);
                    starts.push(x);
                    cursor += 1;
                    end = Some(x + letters.letter(document, &style, word_spacing, ch).0 as f32);
                    continue;
                }
                spaces(end.unwrap_or(left), &mut cursor, &mut characters, &mut starts, &mut end, document, &mut letters);
                let window = (full.len() - cursor.min(full.len())).min(4);
                let found = shown[cursor..cursor + window].iter().position(|&c| c == ch).map(|p| p + cursor);
                if let Some(found) = found {
                    while cursor < found {
                        characters.push(full[cursor]);
                        starts.push(x);
                        cursor += 1;
                    }
                }
                glyphs.push(characters.len());
                let advance = letters.letter(document, &style, word_spacing, ch).0 as f32;
                end = Some(x + advance);
                // Letters drawn as one glyph: the text's own, each with an equal part of it, as Blink places a caret in a
                // ligature.
                let joined = found.filter(|&at| shown[at] != full[at]).map_or(1, |at| {
                    1 + shown[at + 1..].iter().take_while(|&&c| letters.letter(document, &style, word_spacing, c).1).count()
                });
                for part in 0..joined {
                    characters.push(found.map_or(ch, |at| full[at + part]));
                    starts.push(x + advance * part as f32 / joined as f32);
                }
                if found.is_some() {
                    cursor += joined;
                }
            }
            spaces(end.unwrap_or(left), &mut cursor, &mut characters, &mut starts, &mut end, document, &mut letters);
            cursors.insert(leaf, cursor);
            let right = (origin.0 + command.rect.x + command.rect.width).max(end.unwrap_or(left));
            let order = self.order.as_ref().and_then(|o| o.get(&leaf).copied()).unwrap_or(0);
            self.by_command.insert(i, self.lines.len());
            self.lines.push(Line {
                leaf,
                order,
                start,
                characters,
                starts,
                end: right,
                top: origin.1 + command.rect.y + dy,
                bottom: origin.1 + command.rect.y + command.rect.height + dy,
                baseline: origin.1 + command.baseline + dy,
                glyphs,
                shift: dy,
            });
        }
        document.paint = commands;
    }

    /// Whether the lines were read from this display list at this origin (their shifts may be a scroll behind).
    pub fn is_current(&self, revision: u64, origin: (f32, f32)) -> bool {
        self.measured == Some((revision, origin))
    }

    /// Whether `command` was measured at `(revision, origin)` (either as part of the full page or the edited field's leaf).
    pub fn is_command_current(&self, command: usize, revision: u64, origin: (f32, f32)) -> bool {
        self.measured == Some((revision, origin))
            || (self.measured_leaf.is_some_and(|(r, o, _)| r == revision && o == origin) && self.by_command.contains_key(&command))
    }

    pub fn lines_of(&self, leaf: usize) -> Vec<&Line> {
        let mut v: Vec<&Line> = self.lines.iter().filter(|l| l.leaf == leaf).collect();
        v.sort_by_key(|l| l.start);
        v
    }

    pub fn line_of(&self, command: usize) -> Option<&Line> {
        self.by_command.get(&command).map(|&i| &self.lines[i])
    }

    /// The lines drawn over a point (of the window, without its sideways scroll).
    pub fn lines_at(&self, p: (f32, f32)) -> impl Iterator<Item = &Line> {
        self.lines.iter().filter(move |l| p.1 >= l.top && p.1 < l.bottom && p.0 >= l.left() && p.0 < l.end)
    }

    /// Whether what is selected is drawn over that point.
    pub fn covers(&self, page: &Page, p: (f32, f32)) -> bool {
        self.lines_at(p).any(|l| {
            self.range(page, l).is_some_and(|(from, to)| {
                let end = l.starts.get(to).copied().unwrap_or(l.end);
                p.0 >= l.starts[from] && p.0 < end
            })
        })
    }

    /// The character boundary nearest `x` on a line.
    pub fn index_at(line: &Line, x: f32) -> usize {
        for i in 0..line.starts.len() {
            let end = if i + 1 < line.starts.len() { line.starts[i + 1] } else { line.end };
            if x < (line.starts[i] + end) / 2.0 {
                return i;
            }
        }
        line.starts.len()
    }

    pub fn clear(&mut self) {
        self.anchor = None;
        self.focus = None;
    }

    pub fn set(&mut self, place: Option<Place>, extend: bool) {
        match place {
            None => {
                if !extend {
                    self.clear();
                }
            }
            Some(p) => {
                if !extend || self.anchor.is_none() {
                    self.anchor = Some(p);
                }
                self.focus = Some(p);
            }
        }
    }

    fn line_at(&self, place: Place) -> Option<&Line> {
        self.lines
            .iter()
            .find(|l| l.leaf == place.leaf && place.offset >= l.start && place.offset <= l.start + l.characters.len())
    }

    pub fn select_word(&mut self, place: Place, trailing_whitespace: bool) {
        let Some(line) = self.line_at(place) else { return };
        if line.characters.is_empty() {
            return;
        }
        let i = place.offset.saturating_sub(line.start).min(line.characters.len() - 1);
        let (from, mut to) = word_range(&line.characters, i);
        if trailing_whitespace && is_word_character(line.characters[from]) {
            while to < line.characters.len() && line.characters[to].is_whitespace() {
                to += 1;
            }
        }
        let (leaf, start) = (line.leaf, line.start);
        self.anchor = Some(Place { leaf, offset: start + from });
        self.focus = Some(Place { leaf, offset: start + to });
    }

    /// Its two ends, the one it began at first.
    pub fn ends(&self) -> Option<(Place, Place)> {
        self.anchor.zip(self.focus)
    }

    /// What a double or a triple press selected (`held`), extended to a place by whole words, or by whole texts, whichever way.
    pub fn extend_whole(&mut self, held: (Place, Place), place: Place, words: bool) {
        if words { self.select_word(place, false) } else { self.select_text(place) }
        let Some((from, to)) = self.ends() else { return };
        let at = |p: Place| (self.order_of(p.leaf), p.offset);
        let ends = if at(from) < at(held.0) { (held.1, from) } else { (held.0, if at(to) > at(held.1) { to } else { held.1 }) };
        (self.anchor, self.focus) = (Some(ends.0), Some(ends.1));
    }

    fn texts(&self, page: &Page) -> Vec<usize> {
        let mut v: Vec<usize> = self.lines.iter().filter(|l| page.nodes[l.leaf].selectable).map(|l| l.leaf).collect();
        v.sort_by_key(|&n| self.order_of(n));
        v.dedup();
        v
    }

    fn length_of(&self, leaf: usize) -> usize {
        self.lines.iter().filter(|l| l.leaf == leaf).map(|l| l.start + l.characters.len()).max().unwrap_or(0)
    }

    pub fn select_break(&mut self, page: &Page, place: Place) {
        let texts = self.texts(page);
        let at = texts.iter().position(|&t| t == place.leaf);
        let length = self.length_of(place.leaf);
        match at {
            Some(a) if place.offset >= length && a + 1 < texts.len() => {
                self.anchor = Some(place);
                self.focus = Some(Place { leaf: texts[a + 1], offset: 0 });
            }
            Some(a) if place.offset == 0 && a > 0 => {
                self.anchor = Some(Place { leaf: texts[a - 1], offset: self.length_of(texts[a - 1]) });
                self.focus = Some(place);
            }
            _ => {
                self.anchor = Some(place);
                self.focus = Some(place);
            }
        }
    }

    pub fn select_text(&mut self, place: Place) {
        let length: usize = self.lines.iter().filter(|l| l.leaf == place.leaf).map(|l| l.characters.len()).sum();
        self.anchor = Some(Place { leaf: place.leaf, offset: 0 });
        self.focus = Some(Place { leaf: place.leaf, offset: length });
    }

    pub fn select_all(&mut self, page: &Page) {
        let selectable: Vec<&Line> = self.lines.iter().filter(|l| page.nodes[l.leaf].selectable).collect();
        let (Some(first), Some(last)) =
            (selectable.iter().min_by_key(|l| (l.order, l.start)), selectable.iter().max_by_key(|l| (l.order, l.start)))
        else {
            return;
        };
        self.anchor = Some(Place { leaf: first.leaf, offset: 0 });
        self.focus = Some(Place { leaf: last.leaf, offset: last.start + last.characters.len() });
    }

    fn order_of(&self, leaf: usize) -> usize {
        self.order.as_ref().and_then(|o| o.get(&leaf).copied()).unwrap_or(0)
    }

    fn ordered(&self) -> (Place, Place) {
        let (a, f) = (self.anchor.unwrap(), self.focus.unwrap());
        if (self.order_of(a.leaf), a.offset) <= (self.order_of(f.leaf), f.offset) { (a, f) } else { (f, a) }
    }

    /// The part of a line selected (character indices on the line), if any.
    pub fn range(&self, page: &Page, line: &Line) -> Option<(usize, usize)> {
        if self.is_empty() || !page.nodes[line.leaf].selectable {
            return None;
        }
        let (from, to) = self.ordered();
        let (fo, to_o) = (self.order_of(from.leaf), self.order_of(to.leaf));
        if line.order < fo || line.order > to_o {
            return None;
        }
        let start = if line.order == fo { from.offset.saturating_sub(line.start) } else { 0 };
        let end = if line.order == to_o {
            (to.offset as isize - line.start as isize).clamp(0, line.characters.len() as isize) as usize
        } else {
            line.characters.len()
        };
        (end > start).then_some((start, end))
    }

    /// The selected text: a text's lines joined by spaces, texts by the line breaks between them.
    pub fn text(&self, page: &Page) -> String {
        if self.is_empty() {
            return String::new();
        }
        let (from, to) = self.ordered();
        let mut text = String::new();
        let mut previous = (from.offset > 0 && from.offset >= self.length_of(from.leaf)).then_some(from.leaf);
        let mut lines: Vec<&Line> = self.lines.iter().collect();
        lines.sort_by_key(|l| (l.order, l.start));
        for line in lines {
            let range = self.range(page, line);
            let ends_here = range.is_none() && previous.is_some() && line.leaf == to.leaf && to.offset == 0 && line.start == 0;
            if range.is_none() && !ends_here {
                continue;
            }
            match previous {
                Some(p) if p != line.leaf => text.push_str(&breaks(page, p, line.leaf)),
                Some(p) if p == line.leaf && !text.is_empty() && !text.ends_with(char::is_whitespace) => text.push(' '),
                _ => {}
            }
            if let Some((a, b)) = range {
                text.extend(&line.characters[a..b]);
            }
            previous = Some(line.leaf);
            if ends_here {
                break;
            }
        }
        if !text.is_empty() && text.chars().all(|c| c == '\n' || c == '\t') {
            return "\n".into();
        }
        text
    }

    /// Whether the point of the window is over selectable text, `across` how far to the left of its line each leaf shows.
    pub fn over(&self, page: &Page, (x, y): (f32, f32), across: impl Fn(usize) -> f32) -> bool {
        self.lines.iter().any(|l| page.nodes[l.leaf].selectable && y >= l.top && y < l.bottom && (l.left()..l.end).contains(&(x + across(l.leaf))))
    }
}

fn word_range(characters: &[char], i: usize) -> (usize, usize) {
    let kind = |c: char| -> u8 {
        if is_word_character(c) {
            0
        } else if c.is_whitespace() {
            1
        } else {
            2
        }
    };
    let k = kind(characters[i]);
    let (mut from, mut to) = (i, i + 1);
    while from > 0 && kind(characters[from - 1]) == k {
        from -= 1;
    }
    while to < characters.len() && kind(characters[to]) == k {
        to += 1;
    }
    (from, to)
}

/// What separates two texts in copied text: the most a box edge between them asks for, and a line break per br.
fn breaks(page: &Page, a: usize, b: usize) -> String {
    let (mut lines, mut tab) = (0usize, false);
    let edge = |n: usize, lines: &mut usize, tab: &mut bool| {
        let node = &page.nodes[n];
        if node.tag.as_deref() == Some("p") {
            *lines = (*lines).max(2);
        } else if node.style.display() == DISPLAY_TABLE_CELL {
            *tab = true;
        } else if !matches!(
            node.style.display(),
            DISPLAY_INLINE
                | DISPLAY_INLINE_BLOCK
                | DISPLAY_INLINE_FLEX
                | DISPLAY_INLINE_GRID
                | DISPLAY_INLINE_TABLE
                | DISPLAY_NONE
        ) {
            *lines = (*lines).max(1);
        }
    };
    let mut n = page.nodes[a].parent;
    while let Some(p) = n {
        if page.is_within(b, p) {
            break;
        }
        edge(p, &mut lines, &mut tab);
        n = page.nodes[p].parent;
    }
    let mut n = page.nodes[b].parent;
    while let Some(p) = n {
        if page.is_within(a, p) {
            break;
        }
        edge(p, &mut lines, &mut tab);
        n = page.nodes[p].parent;
    }
    let between = (a + 1..b).filter(|&i| page.nodes[i].line_break).count();
    if lines == 0 && between == 0 {
        return if tab { "\t".into() } else { String::new() };
    }
    "\n".repeat(lines.max(between))
}
