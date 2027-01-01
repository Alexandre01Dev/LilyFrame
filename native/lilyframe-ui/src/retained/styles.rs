//! The arena's styles, one per slot, each distinct value kept once.
//!
//! A page's nodes share few styles: the Wikipedia article of the corpus has 26,913 nodes and 1,707 distinct styles, so
//! a style per slot (840 B) held 22.6 MB where the distinct ones and an index per slot hold 1.5 MB. Read by index as
//! the slice of styles it replaces; written whole (`push`, `set`), never in place.
//!
//! A style's last slot moving away does not free it at once: it stays findable until the batch ends (`settle`), so a
//! rollback finds every style it puts back and allocates nothing. Every id has room reserved in the release and free
//! lists when it is made, so a steady state (styles going and coming back) allocates nothing either.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use super::{Corners, GridText, Label, RetainedError, Strut, Style, Text, Transform};
use crate::flex;
use crate::text::{LineHeight, TextIndent, TextStyle, TextWrap};

const NONE: u32 = u32::MAX;

/// The key of a style in no chain (`StyleTable::set`): no slot but its own finds it.
const LOOSE: u64 = 0;

/// The fewest distinct styles a table holds before `compact` renumbers them.
const COMPACT_MIN: usize = 1024;

#[derive(Clone, Debug, Default)]
pub(crate) struct StyleTable {
    /// Each slot's style: an index into `unique`.
    ids: Vec<u32>,
    unique: Vec<Style>,
    /// Slots using each distinct style.
    counts: Vec<u32>,
    /// The next distinct style of the same key, or `NONE`.
    next: Vec<u32>,
    /// The first distinct style of each key (a fingerprint; equal keys are told apart by `==`).
    heads: Keys,
    /// Each distinct style's key, as its chain has it, or `LOOSE`.
    keys: Vec<u64>,
    /// Styles no slot uses, out of their chains, to be made again.
    free: Vec<u32>,
    /// Styles whose last slot left during this batch: still findable until `settle`. Each id once, however often it is
    /// released in the batch (`queued`).
    released: Vec<u32>,
    /// Whether each distinct style waits in `released`. A style released, taken again and released again in one batch
    /// (A, B, A, B on one slot) was pushed there twice, and `settle` freed it twice: two new styles then shared its id,
    /// and a node read another's style (audit of 2026-11-25, E2).
    queued: Vec<bool>,
}

fn failed<E>(_: E) -> RetainedError {
    RetainedError::AllocationFailed
}

thread_local! {
    /// The steps this thread's tables walked along their chains (`find`, `unlink`): the work a batch's styles cost
    /// beyond their number, held to a count instead of a clock.
    static CHAIN_STEPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn stepped() {
    CHAIN_STEPS.with(|steps| steps.set(steps.get().wrapping_add(1)));
}

/// The steps this thread's style tables walked along their chains since the thread started (for measures and tests).
pub fn chain_steps() -> u64 {
    CHAIN_STEPS.with(|steps| steps.get())
}

/// A style's fingerprint: every field `==` compares goes into it, so that styles of one fingerprint are equal (or
/// their hashes collide). Styles of equal fingerprints share a chain, compared whole one after the other.
///
/// It was "the fields that tell most styles apart" (the colours, the content, the sizes, the margins and the padding):
/// the styles that differed only elsewhere made one chain, and every style a batch set walked all of it. 5,000 boxes
/// whose radii or border widths an animation moves: 62 million steps a frame, 3 to 5 s (audit of 2026-11-26, H1); the
/// same for their insets, transformations, gaps, least and greatest heights, line heights and letter spacings, and
/// for a page of as many boxes placed each at its own `left` and `top`, or each on its own grid lines, when it is
/// built.
///
/// The structures are taken apart field by field, without `..`: a field added to one of them does not compile until
/// it is given here.
fn key(style: &Style) -> u64 {
    let mut print = Fingerprint::new();
    print.style(style);
    print.finish().max(LOOSE + 1)
}

/// A style's fields as words, two of them mixed at a time by one multiplication, its two halves folded together (as
/// wyhash does): a page is built with a style for each of its nodes, and the standard library's hasher took a tenth of a
/// long article's first layout. Not a hasher that resists a page that looks for equal keys: such a page makes its own
/// styles slow to find, and `find` compares them whole.
struct Fingerprint {
    state: u64,
    /// The first word of a pair whose second has not come.
    half: Option<u64>,
}

/// A key is spread already: the table of keys takes it as it is.
#[derive(Clone, Copy, Default)]
struct KeyHasher(u64);

impl Hasher for KeyHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = self.0.rotate_left(8) ^ u64::from(byte);
        }
    }

    fn write_u64(&mut self, key: u64) {
        self.0 = key;
    }
}

type Keys = HashMap<u64, u32, std::hash::BuildHasherDefault<KeyHasher>>;

/// The number a discriminant hashes as.
struct Tag(u64);

impl Hasher for Tag {
    fn finish(&self) -> u64 {
        self.0
    }

    // (A variant comes as one number, a dozen a style: taken whole, not a byte at a time.)
    fn write_isize(&mut self, variant: isize) {
        self.0 = self.0.rotate_left(8) ^ variant as u64;
    }

    fn write_u64(&mut self, variant: u64) {
        self.0 = self.0.rotate_left(8) ^ variant;
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = self.0.rotate_left(8) ^ u64::from(byte);
        }
    }
}

impl Fingerprint {
    fn new() -> Self {
        Fingerprint { state: 0x9e37_79b9_7f4a_7c15, half: None }
    }

    /// Two words mixed in: each moved off zero by an odd constant, which a product would keep.
    fn mix(&mut self, first: u64, second: u64) {
        let product = u128::from(self.state ^ first ^ 0xa076_1d64_78bd_642f)
            * u128::from(self.state.rotate_left(32) ^ second ^ 0xe703_7ed1_a0b4_28db);
        self.state = (product as u64) ^ (product >> 64) as u64;
    }

    fn finish(mut self) -> u64 {
        let last = self.half.take();
        self.mix(last.unwrap_or(0), u64::from(last.is_some()));
        self.state
    }

    fn word(&mut self, value: u64) {
        match self.half.take() {
            Some(first) => self.mix(first, value),
            None => self.half = Some(value),
        }
    }

    /// A number as `==` takes it: the two zeros are one.
    fn number(&mut self, value: f64) {
        self.word((value + 0.0).to_bits());
    }

    /// Which variant of its enum a value is.
    fn variant<T>(&mut self, value: &T) {
        let mut tag = Tag(0);
        std::mem::discriminant(value).hash(&mut tag);
        self.word(tag.0);
    }

    fn optional<T>(&mut self, value: &Option<T>, some: impl FnOnce(&mut Self, &T)) {
        self.word(u64::from(value.is_some()));
        if let Some(value) = value {
            some(self, value);
        }
    }

    fn length(&mut self, length: &flex::Length) {
        use flex::Length::{Auto, Bounded, Calc, CalcSize, FitContent, MaxContent, MinContent, Percent, Points, Stretch};
        self.variant(length);
        match *length {
            Points(value) | Percent(value) => self.number(value),
            Calc { px, percent, nonnegative } => {
                self.number(px.into());
                self.number(percent.into());
                self.word(nonnegative.into());
            }
            Bounded { bound, px, percent, limit, nonnegative } => {
                self.variant(&bound);
                self.number(px.into());
                self.number(percent.into());
                self.number(limit.into());
                self.word(nonnegative.into());
            }
            CalcSize { basis, bound, times, px, percent } => {
                self.word(basis as u64 | (bound as u64) << 8);
                self.number(times.into());
                self.number(px.into());
                self.number(percent.into());
            }
            Auto | MinContent | MaxContent | FitContent | Stretch => {}
        }
    }

    fn edges(&mut self, edges: &flex::EdgeLengths) {
        let flex::EdgeLengths { left, top, right, bottom } = edges;
        for length in [left, top, right, bottom] {
            self.length(length);
        }
    }

    fn label(&mut self, label: &Label) {
        let Label { start, length } = *label;
        self.word(u64::from(start) << 32 | u64::from(length));
    }

    fn grid_line(&mut self, line: &flex::GridLine) {
        use flex::GridLine::{Auto, Line, Span};
        self.variant(line);
        match *line {
            Auto => {}
            Line { number, named } => self.word((i64::from(number) as u64) << 1 | u64::from(named)),
            Span { count, named } => self.word(u64::from(count) << 1 | u64::from(named)),
        }
    }

    fn text(&mut self, style: &TextStyle) {
        let TextStyle { font_size, line_height, letter_spacing, word_spacing, white_space, align, align_last, justify, indent, kerning, wrap, bidi, orientation, combine_upright, autospace, hollow, fit, hyphen } = style;
        self.number(*font_size);
        self.variant(line_height);
        match *line_height {
            LineHeight::Normal => {}
            LineHeight::Number(value) | LineHeight::Length(value) => self.number(value),
        }
        self.number(*letter_spacing);
        self.number(*word_spacing);
        self.variant(white_space);
        self.variant(align);
        self.variant(align_last);
        self.variant(justify);
        let TextIndent { px, percent, hanging, each_line } = *indent;
        self.number(px);
        self.number(percent);
        self.word(u64::from(hanging) | u64::from(each_line) << 1);
        self.variant(kerning);
        let TextWrap { overflow, word_break, style, line_break, tab } = wrap;
        self.variant(overflow);
        self.variant(word_break);
        self.variant(style);
        let (pixels, tab) = match *tab {
            crate::text::TabSize::Spaces(spaces) => (0u64, spaces),
            crate::text::TabSize::Pixels(pixels) => (1, pixels),
        };
        self.word((*line_break as u64) << 33 | pixels << 32 | u64::from(tab.to_bits()));
        self.variant(bidi);
        self.variant(orientation);
        let crate::text::TextFit { scale, lines, limit, letters, words } = *fit;
        self.word(
            u64::from(*combine_upright)
                | u64::from(*autospace) << 1
                | u64::from(*hollow) << 2
                | u64::from(letters) << 3
                | u64::from(words) << 4
                | (scale as u64) << 5
                | (lines as u64) << 7
                | u64::from(hyphen.number()) << 16
                | u64::from(limit.to_bits()) << 32,
        );
    }

    fn layout(&mut self, layout: &flex::Style) {
        let flex::Style {
            display,
            direction,
            wrap,
            justify_content,
            align_items,
            align_self,
            align_content,
            justify_items,
            justify_self,
            grow,
            shrink,
            basis,
            width,
            height,
            min_width,
            min_height,
            max_width,
            max_height,
            padding,
            border,
            margin,
            row_gap,
            column_gap,
            box_sizing,
            aspect_ratio,
            content_ratio,
            position,
            float,
            clear,
            inset,
            overflow,
            scrollbar_width,
            order,
            inline,
            vertical_align,
            table,
            grid,
            margin_trim,
            text_box,
            writing_mode,
            text_direction,
            contain,
            contain_intrinsic_width,
            contain_intrinsic_height,
            line_clamp,
            replaced,
            compressible,
            anonymous,
            settles,
            orphans,
            widows,
            inline_baseline,
            align_items_safe,
            align_self_safe,
            align_self_unsafe,
            justify_self_unsafe,
            align_content_safe,
            align_content_unsafe,
            justify_content_safe,
            flex_line_count,
            initial_letter,
            overflow_y,
            scrollbar_gutter,
            overflow_clip_margin,
        } = layout;
        self.variant(display);
        self.variant(direction);
        self.variant(wrap);
        self.variant(justify_content);
        self.variant(align_items);
        self.variant(align_self);
        self.variant(align_content);
        self.variant(justify_items);
        self.variant(justify_self);
        self.number(*grow);
        self.number(*shrink);
        for length in [basis, width, height, min_width, max_width] {
            self.length(length);
        }
        self.length(min_height);
        self.length(max_height);
        self.length(row_gap);
        self.length(column_gap);
        self.edges(padding);
        let flex::Edges { left, top, right, bottom } = *border;
        for width in [left, top, right, bottom] {
            self.number(width);
        }
        self.edges(margin);
        self.variant(box_sizing);
        self.optional(aspect_ratio, |print, ratio| print.number(if *content_ratio { -*ratio } else { *ratio }));
        self.variant(position);
        self.variant(float);
        self.variant(clear);
        self.edges(inset);
        self.variant(overflow);
        self.number(*scrollbar_width);
        self.word(i64::from(*order) as u64);
        self.word(
            u64::from(*inline)
                | u64::from(*replaced) << 1
                | u64::from(*compressible) << 2
                | u64::from(*anonymous) << 3
                | u64::from(*settles) << 4
                | u64::from(*margin_trim) << 8
                | u64::from(*contain) << 16
                | u64::from(*text_box) << 56,
        );
        self.variant(vertical_align);
        match *vertical_align {
            flex::VerticalAlign::Length(value) | flex::VerticalAlign::Percent(value) => self.number(value),
            flex::VerticalAlign::Baseline
            | flex::VerticalAlign::Sub
            | flex::VerticalAlign::Super
            | flex::VerticalAlign::TextTop
            | flex::VerticalAlign::TextBottom
            | flex::VerticalAlign::Middle
            | flex::VerticalAlign::Top
            | flex::VerticalAlign::Bottom => {}
        }
        let flex::TableStyle { fixed, collapse, spacing_x, spacing_y, caption_bottom, track_collapsed, hidden_borders, column_span, row_span } = *table;
        self.word(
            u64::from(fixed)
                | u64::from(collapse) << 1
                | u64::from(caption_bottom) << 2
                | u64::from(track_collapsed) << 3
                | u64::from(hidden_borders) << 8,
        );
        self.number(spacing_x);
        self.number(spacing_y);
        self.word(u64::from(column_span) << 32 | u64::from(row_span));
        let flex::GridStyle { flow_column, dense, row_start, row_end, column_start, column_end } = grid;
        self.word(u64::from(*flow_column) | u64::from(*dense) << 1);
        for line in [row_start, row_end, column_start, column_end] {
            self.grid_line(line);
        }
        self.variant(writing_mode);
        self.variant(text_direction);
        self.length(contain_intrinsic_width);
        self.length(contain_intrinsic_height);
        self.word((*line_clamp).into());
        self.word(u64::from(*orphans) | u64::from(*widows) << 16);
        let flex::InlineBaseline { ignores_overflow, edge, source } = inline_baseline;
        self.word(u64::from(*ignores_overflow) | (*source as u64) << 1);
        self.variant(edge);
        // Lot 48 (document ABI 48).
        self.word(
            u64::from(*align_items_safe)
                | u64::from(*align_self_safe) << 1
                | u64::from(*align_content_safe) << 2
                | u64::from(*justify_content_safe) << 3
                | u64::from(*align_self_unsafe) << 4
                | u64::from(*justify_self_unsafe) << 5
                | u64::from(*align_content_unsafe) << 6
                | u64::from(*flex_line_count) << 16,
        );
        self.optional(initial_letter, |print, letter| {
            print.word(u64::from(letter.size_64ths) << 8 | u64::from(letter.sink));
        });
        self.optional(overflow_y, |print, axis| print.variant(axis));
        // Document ABI 50.
        let flex::ScrollbarGutter { stable, both_edges, on_right } = *scrollbar_gutter;
        let flex::OverflowClipMargin { edge, length_64ths } = *overflow_clip_margin;
        self.word(u64::from(stable) | u64::from(both_edges) << 1 | u64::from(on_right) << 2 | u64::from(length_64ths) << 16);
        self.variant(&edge);
    }

    fn style(&mut self, style: &Style) {
        let Style {
            layout,
            rgba,
            content,
            border_rgba,
            text_rgba,
            radii,
            z_index,
            text,
            focus,
            role,
            access,
            label,
            strut,
            line_break,
            grid,
            cursor,
            cursor_image,
            user_select,
            pointer,
            transform,
            outline,
            math,
            multicol,
            radii_y,
            stacking_context,
        } = style;
        self.layout(layout);
        self.word(u64::from(*rgba) << 32 | u64::from(*border_rgba));
        self.word(u64::from(*text_rgba) << 32 | u64::from(*access));
        self.optional(content, |print, content| print.word(*content));
        let Corners { top_left, top_right, bottom_right, bottom_left } = *radii;
        for radius in [top_left, top_right, bottom_right, bottom_left] {
            self.number(radius);
        }
        let Corners { top_left, top_right, bottom_right, bottom_left } = *radii_y;
        for radius in [top_left, top_right, bottom_right, bottom_left] {
            self.number(radius);
        }
        self.word(u64::from(*stacking_context));
        self.optional(z_index, |print, z| print.word(i64::from(*z) as u64));
        self.optional(text, |print, text| {
            let Text { font, style, start, length } = text;
            print.word((*font).into());
            print.text(style);
            print.word(u64::from(*start) << 32 | u64::from(*length));
        });
        self.optional(focus, |print, index| print.word(i64::from(*index) as u64));
        self.variant(role);
        self.optional(label, Self::label);
        self.optional(strut, |print, strut| {
        let Strut { font, style } = strut;
        print.word((*font).into());
        print.text(style);
        });
        self.word(u64::from(*line_break) | u64::from(*outline) << 1 | u64::from(*cursor) << 8 | u64::from(*user_select) << 16);
        self.optional(grid, |print, grid| {
            let GridText { parts } = grid;
            for part in parts {
                print.label(part);
            }
        });
        self.word(u64::from(*cursor_image) << 32 | u64::from(*pointer));
        self.optional(transform, |print, transform| {
            let Transform { a, b, c, d, e, f, ew, fw, eh, fh } = *transform;
            for number in [a, b, c, d, e, f, ew, fw, eh, fh] {
                print.number(number);
            }
        });
        self.optional(math, |print, math| {
            let flex::MathStyle { kind, flags, params } = math;
            print.variant(kind);
            print.word((*flags).into());
            for param in params {
                print.number((*param).into());
            }
        });
        self.optional(multicol, |print, multicol| {
            let flex::Multicol { count, width, flags, rule_width, rule_rgba, rule_style, height } = *multicol;
            print.word(u64::from(count) << 32 | u64::from(flags));
            print.number(width);
            print.number(rule_width);
            print.number(height);
            print.word(u64::from(rule_rgba) << 32 | u64::from(rule_style));
        });
    }
}

impl StyleTable {
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.ids.len()
    }

    pub(crate) fn get(&self, index: usize) -> Option<&Style> {
        self.ids.get(index).map(|&id| &self.unique[id as usize])
    }

    /// Every slot's style, in slot order.
    #[cfg(test)]
    pub(crate) fn iter(&self) -> impl Iterator<Item = &Style> {
        self.iter_from(0)
    }

    /// The styles of the slots from `start` on.
    pub(crate) fn iter_from(&self, start: usize) -> impl Iterator<Item = &Style> {
        self.ids[start.min(self.ids.len())..]
            .iter()
            .map(|&id| &self.unique[id as usize])
    }

    /// Room for `additional` more slots.
    pub(crate) fn try_reserve(&mut self, additional: usize) -> Result<(), RetainedError> {
        self.ids.try_reserve(additional).map_err(failed)
    }

    /// Gives back what the slots' growth by doubling left unused, as the arena's other stores do.
    pub(crate) fn spare(&mut self, reserved: usize) {
        super::spare(&mut self.ids, reserved);
    }

    /// At rest: the room its lists doubled to given back (a style is some 900 bytes), but for a sixteenth. The release
    /// and free lists keep a place for every style, as they must.
    pub(crate) fn trim_idle(&mut self) {
        super::give_back(&mut self.ids);
        super::give_back(&mut self.unique);
        super::give_back(&mut self.counts);
        super::give_back(&mut self.next);
        super::give_back(&mut self.keys);
        super::give_back(&mut self.queued);
        let room = self.unique.capacity();
        self.free.shrink_to(room);
        self.released.shrink_to(room);
    }

    pub(crate) fn push(&mut self, style: Style) -> Result<(), RetainedError> {
        self.ids.try_reserve(1).map_err(failed)?;
        let id = self.intern(style)?;
        self.ids.push(id);
        Ok(())
    }

    /// The slot's style replaced (a restyle). One no other slot has that changes its transformation alone (an animated
    /// box's, at each frame) is written over, and is in no chain from then on: finding it a place among the others each time,
    /// and taking it out again, was a quarter of the frame of a hundred boxes that turn.
    pub(crate) fn set(&mut self, index: usize, style: Style) -> Result<(), RetainedError> {
        let old = self.ids[index];
        let at = old as usize;
        if self.unique[at] == style {
            return Ok(());
        }
        if self.counts[at] == 1 && !self.queued[at] && style.transform.is_some() && self.unique[at].transform.is_some() {
            let before = self.unique[at];
            if (Style { transform: before.transform, ..style }) == before {
                self.unlink(old);
                self.keys[at] = LOOSE;
                self.unique[at] = style;
                return Ok(());
            }
        }
        let id = self.intern(style)?;
        self.ids[index] = id;
        self.release(old);
        Ok(())
    }

    /// A rollback's `set`: the style it puts back was released this batch at the latest, so it is found, and nothing
    /// allocates.
    pub(crate) fn restore(&mut self, index: usize, style: Style) {
        let old = self.ids[index];
        if self.unique[old as usize] == style {
            return;
        }
        let id = match self.find(&style, key(&style)) {
            Some(id) => {
                self.counts[id as usize] += 1;
                id
            }
            // Not expected (see the module); a rollback must still complete.
            None => self
                .intern(style)
                .expect("a rolled-back style must still be in the table"),
        };
        self.ids[index] = id;
        self.release(old);
    }

    /// A slot whose node was taken out given `default` (a committed batch's: nothing rolls it back), its style let go:
    /// a slot taken out kept its style counted until it was reused (51,000 nodes of a page put to sleep kept 22,000
    /// distinct styles of 840 bytes). Returns the style it had, None when it had `default` already, or when `default`
    /// is not held and cannot be made (the slot then keeps its style).
    pub(crate) fn release_slot(&mut self, index: usize, default: Style) -> Option<Style> {
        let old = self.ids[index];
        let style = self.unique[old as usize];
        if style == default {
            return None;
        }
        let id = self.intern(default).ok()?;
        self.ids[index] = id;
        self.release(old);
        Some(style)
    }

    /// Once most distinct styles are free, those still used numbered again from 0 and the room of the others given
    /// back (between batches, `settle` done: nothing waits in `released`, and a batch's journal holds styles, not ids).
    /// Whether it did.
    pub(crate) fn compact(&mut self) -> bool {
        let len = self.unique.len();
        if !self.released.is_empty() || len < COMPACT_MIN || self.free.len() * 4 < len * 3 {
            return false;
        }
        let kept = len - self.free.len();
        let mut map = vec![NONE; len];
        let (mut unique, mut counts) = (Vec::with_capacity(kept), Vec::with_capacity(kept));
        for id in 0..len {
            if self.counts[id] > 0 {
                map[id] = unique.len() as u32;
                unique.push(self.unique[id]);
                counts.push(self.counts[id]);
            }
        }
        for id in &mut self.ids {
            if *id != NONE {
                *id = map[*id as usize];
            }
        }
        let kept = unique.len();
        let mut next = vec![NONE; kept];
        let mut heads = Keys::with_capacity_and_hasher(kept, Default::default());
        let mut keys = Vec::with_capacity(kept);
        for id in 0..kept {
            let k = key(&unique[id]);
            next[id] = heads.get(&k).copied().unwrap_or(NONE);
            heads.insert(k, id as u32);
            keys.push(k);
        }
        self.keys = keys;
        (self.unique, self.counts, self.next, self.heads) = (unique, counts, next, heads);
        self.queued = vec![false; kept];
        // (Room for every id in the release and free lists, as `intern` keeps: releasing allocates nothing.)
        self.free = Vec::with_capacity(kept);
        self.released = Vec::with_capacity(kept);
        true
    }

    /// The slots from `len` on removed.
    pub(crate) fn truncate(&mut self, len: usize) {
        while self.ids.len() > len {
            let id = self.ids.pop().unwrap_or(NONE);
            if id != NONE {
                self.release(id);
            }
        }
    }

    /// The batch is over (committed or rolled back): the styles no slot uses any more leave their chains for reuse.
    pub(crate) fn settle(&mut self) {
        while let Some(id) = self.released.pop() {
            self.queued[id as usize] = false;
            if self.counts[id as usize] != 0 {
                continue;
            }
            self.unlink(id);
            self.free.push(id);
        }
    }

    /// Bytes it holds (a memory audit).
    pub(crate) fn heap_bytes(&self) -> usize {
        fn vec<T>(vec: &Vec<T>) -> usize {
            vec.capacity() * std::mem::size_of::<T>()
        }
        vec(&self.ids)
            + vec(&self.unique)
            + vec(&self.counts)
            + vec(&self.next)
            + vec(&self.keys)
            + vec(&self.free)
            + vec(&self.released)
            + vec(&self.queued)
            + self.heads.capacity() * (std::mem::size_of::<(u64, u32)>() + 1)
    }

    /// Distinct styles held (a memory audit).
    #[cfg(test)]
    pub(crate) fn distinct(&self) -> usize {
        self.unique.len() - self.free.len()
    }

    fn find(&self, style: &Style, key: u64) -> Option<u32> {
        let mut id = *self.heads.get(&key)?;
        while id != NONE {
            stepped();
            if self.unique[id as usize] == *style {
                return Some(id);
            }
            id = self.next[id as usize];
        }
        None
    }

    fn intern(&mut self, style: Style) -> Result<u32, RetainedError> {
        let k = key(&style);
        if let Some(id) = self.find(&style, k) {
            self.counts[id as usize] += 1;
            return Ok(id);
        }
        self.heads.try_reserve(1).map_err(failed)?;
        let id = match self.free.pop() {
            Some(id) => {
                self.unique[id as usize] = style;
                self.counts[id as usize] = 1;
                self.keys[id as usize] = k;
                id
            }
            None => {
                // Room for this id in the release and free lists too: releasing it later allocates nothing.
                self.unique.try_reserve(1).map_err(failed)?;
                self.counts.try_reserve(1).map_err(failed)?;
                self.next.try_reserve(1).map_err(failed)?;
                self.keys.try_reserve(1).map_err(failed)?;
                self.queued.try_reserve(1).map_err(failed)?;
                self.released
                    .try_reserve(self.unique.len() + 1 - self.released.len())
                    .map_err(failed)?;
                self.free
                    .try_reserve(self.unique.len() + 1 - self.free.len())
                    .map_err(failed)?;
                let id = u32::try_from(self.unique.len()).map_err(failed)?;
                self.unique.push(style);
                self.counts.push(1);
                self.next.push(NONE);
                self.keys.push(k);
                self.queued.push(false);
                id
            }
        };
        self.next[id as usize] = self.heads.get(&k).copied().unwrap_or(NONE);
        self.heads.insert(k, id);
        Ok(id)
    }

    fn release(&mut self, id: u32) {
        let count = &mut self.counts[id as usize];
        // Never released more often than taken (`verify` recounts): the count cannot wrap whatever happens.
        debug_assert!(*count > 0, "style {id} released more often than it was taken");
        *count = count.saturating_sub(1);
        if *count == 0 && !self.queued[id as usize] {
            self.queued[id as usize] = true;
            self.released.push(id);
        }
    }

    /// Checks the table against its slots (tests, after each commit and rollback): every count is the number of slots
    /// using that style; a free style has none, is free once and is in no chain; a live one is the one its key finds;
    /// nothing waits in `released` between batches.
    #[cfg(test)]
    pub(crate) fn verify(&self) {
        let mut counts = vec![0u32; self.unique.len()];
        for &id in &self.ids {
            counts[id as usize] += 1;
        }
        assert_eq!(counts, self.counts, "style counts");
        assert!(self.released.is_empty(), "styles left in released");
        assert!(self.queued.iter().all(|&queued| !queued), "styles left queued");
        let mut free = vec![false; self.unique.len()];
        for &id in &self.free {
            assert!(!free[id as usize], "style {id} free twice");
            free[id as usize] = true;
            assert_eq!(self.counts[id as usize], 0, "free style {id} in use");
        }
        for (id, style) in self.unique.iter().enumerate() {
            let found = self.find(style, key(style));
            if free[id] {
                assert_ne!(found, Some(id as u32), "free style {id} still in its chain");
            } else if self.keys[id] == LOOSE {
                assert_eq!(self.counts[id], 1, "loose style {id} shared");
                assert_ne!(found, Some(id as u32), "loose style {id} in a chain");
            } else if self.counts[id] > 0 {
                assert_eq!(self.keys[id], key(style), "the key of style {id}");
                assert_eq!(found, Some(id as u32), "live style {id} not found by its key");
            }
        }
    }

    /// Takes a distinct style out of its key's chain.
    fn unlink(&mut self, id: u32) {
        let k = self.keys[id as usize];
        if k == LOOSE {
            return;
        }
        let Some(&head) = self.heads.get(&k) else {
            return;
        };
        let after = self.next[id as usize];
        if head == id {
            if after == NONE {
                self.heads.remove(&k);
            } else {
                self.heads.insert(k, after);
            }
        } else {
            let mut at = head;
            while at != NONE {
                stepped();
                let n = self.next[at as usize];
                if n == id {
                    self.next[at as usize] = after;
                    break;
                }
                at = n;
            }
        }
        self.next[id as usize] = NONE;
    }
}

impl std::ops::Index<usize> for StyleTable {
    type Output = Style;

    fn index(&self, index: usize) -> &Style {
        &self.unique[self.ids[index] as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn colored(rgba: u32) -> Style {
        Style { rgba, ..Style::default() }
    }

    /// A slot whose style goes A, B, A, B in one batch releases A twice: freed once, two new styles then get two ids
    /// (before the fix both got A's, and the first slot read the second's style; audit of 2026-11-25, E2).
    #[test]
    fn a_style_released_twice_in_a_batch_is_freed_once() {
        let mut table = StyleTable::default();
        table.push(colored(1)).unwrap();
        table.settle();
        table.set(0, colored(2)).unwrap();
        table.set(0, colored(1)).unwrap();
        table.set(0, colored(2)).unwrap();
        table.settle();
        table.verify();
        table.push(colored(3)).unwrap();
        table.push(colored(4)).unwrap();
        table.settle();
        table.verify();
        let rgba = |table: &StyleTable, index: usize| table.get(index).map(|style| style.rgba);
        assert_eq!((rgba(&table, 0), rgba(&table, 1), rgba(&table, 2)), (Some(2), Some(3), Some(4)));
        // A rollback's restore that brings the same style back and forth stays counted too.
        table.restore(1, colored(1));
        table.restore(1, colored(3));
        table.restore(1, colored(1));
        table.settle();
        table.verify();
        table.push(colored(5)).unwrap();
        table.push(colored(6)).unwrap();
        table.settle();
        table.verify();
        assert_eq!((rgba(&table, 1), rgba(&table, 3), rgba(&table, 4)), (Some(1), Some(5), Some(6)));
    }

    /// A style of one slot whose transformation alone changes stays where it is, found by no other; any other change of it, a
    /// rollback, and a second slot that comes to the same style, share and free as ever.
    #[test]
    fn a_moving_box_s_style_is_written_over() {
        let moved = |rgba: u32, x: f64| Style { transform: Some(Transform { e: x, ..Transform::IDENTITY }), ..colored(rgba) };
        let mut table = StyleTable::default();
        table.push(moved(1, 1.0)).unwrap();
        table.push(moved(1, 1.0)).unwrap();
        table.settle();
        // Shared: found a place of its own first.
        table.set(0, moved(1, 2.0)).unwrap();
        table.settle();
        table.verify();
        assert_eq!(table.distinct(), 2);
        for step in 3..9 {
            table.set(0, moved(1, step.into())).unwrap();
            table.settle();
            table.verify();
        }
        assert_eq!((table.distinct(), table.get(0).unwrap().transform.unwrap().e), (2, 8.0));
        // The other comes to the same style: not shared with the loose one, both read right.
        table.set(1, moved(1, 8.0)).unwrap();
        table.settle();
        table.verify();
        assert_eq!(table.get(0), table.get(1));
        // Put back as before the batch, then restyled otherwise, then let go.
        table.restore(0, moved(1, 7.0));
        table.settle();
        table.verify();
        table.set(0, moved(2, 7.0)).unwrap();
        table.settle();
        table.verify();
        assert!(table.release_slot(0, Style::default()).is_some());
        table.settle();
        table.verify();
        assert_eq!(table.distinct(), 2);
    }

    /// The slots taken out let their styles go (`release_slot`); once most distinct styles are free, `compact` numbers
    /// the others again from 0, each slot still reads its own style, and the table gives the room back.
    #[test]
    fn styles_of_slots_taken_out_are_let_go_and_the_table_compacts() {
        let mut table = StyleTable::default();
        let count = 4 * COMPACT_MIN;
        for i in 0..count {
            table.push(colored(i as u32 + 1)).unwrap();
        }
        table.settle();
        table.verify();
        assert!(!table.compact(), "nothing is free yet");
        // Every slot but one in eight taken out.
        for i in 0..count {
            if i % 8 != 0 {
                assert_eq!(table.release_slot(i, Style::default()).map(|s| s.rgba), Some(i as u32 + 1));
                assert!(table.release_slot(i, Style::default()).is_none(), "released once");
            }
        }
        table.settle();
        table.verify();
        let held = table.heap_bytes();
        assert!(table.compact());
        table.verify();
        assert_eq!(table.distinct(), count / 8 + 1);
        assert!(table.heap_bytes() * 4 < held, "{} bytes after, {held} before", table.heap_bytes());
        for i in 0..count {
            let expected = if i % 8 == 0 { i as u32 + 1 } else { Style::default().rgba };
            assert_eq!(table.get(i).map(|style| style.rgba), Some(expected), "slot {i}");
        }
        // Styles found again by their key, new ones interned, freed ones reused.
        table.set(1, colored(1)).unwrap();
        table.push(colored(u32::MAX)).unwrap();
        table.set(0, colored(7)).unwrap();
        table.settle();
        table.verify();
        assert_eq!(table.get(1).map(|s| s.rgba), Some(1));
        assert_eq!(table.get(count).map(|s| s.rgba), Some(u32::MAX));
        assert_eq!(table.get(0).map(|s| s.rgba), Some(7));
    }
}
