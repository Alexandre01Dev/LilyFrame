//! Inline formatting contexts in block containers: each run of consecutive inline-level children is laid out in
//! line boxes ([`crate::inline`]), as CSS's anonymous block boxes. Text runs and inline boxes get the box that bounds
//! what they put on the lines (a text run's content area on each line it is on; an inline box's fragments, its own
//! font's content area within its padding and borders, and its content); atomic inlines are laid out at their
//! shrink-to-fit width and placed where the line puts them.

use super::*;
use crate::flex::{InlineContent, Strut};
use crate::inline::{self, Breaker, Em, Item, Run};
use crate::text::{LineMetrics, TextAlign};

#[cfg(test)]
thread_local! {
    /// Tests only: the blocks and the floats of inline boxes looked at while the records of runs were made, for the test of
    /// their cost.
    pub(crate) static LOOKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// What an inline-level node is in its run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InlineKind {
    /// A text run or a forced break (the measurer's inline content).
    Text,
    /// An inline box: its children are in the run (an empty one with horizontal margins, borders or padding too).
    Box,
    /// One unbreakable box: an `inline-block`, an `inline-flex`, measured content.
    Atomic,
    /// A block-level box inside an inline box: a line of its own.
    Block,
    /// Not on the lines: out of flow, not displayed, an empty inline box.
    Other,
    /// On the first line only (`contain::FIRST_LINE`): a text set there in place of the one before it, a box around its
    /// runs, or what gives the box it is in, or the break before it, the style they have there.
    First,
}

/// What a node of a run is, for the layout and for the painter: its style, whether it holds boxes, whether it is a text or a
/// forced break, and whether its content is measured.
pub(crate) fn kind_of(style: &Style, holds: impl FnOnce() -> bool, text: impl FnOnce() -> bool, measured: impl FnOnce() -> bool) -> InlineKind {
    // A float is not on the lines: the container places it (`float.rs`).
    if style.display == Display::None || style.position.out_of_flow() || style.float != crate::flex::Float::None {
        return InlineKind::Other;
    }
    if !style.inline {
        // A block-level box in an inline box takes a line of its own, a table too (Chromium 152, WPT css-display
        // `run-in-contains-table-inside-inline-001`); table parts stay one box on the line (the anonymous
        // `inline-table` around a cell in an inline box, CSS Tables 3 §3.9).
        return match style.display {
            Display::Block | Display::FlowRoot | Display::Flex | Display::Grid | Display::Table => InlineKind::Block,
            _ => InlineKind::Atomic,
        };
    }
    if style.display != Display::Block {
        return InlineKind::Atomic;
    }
    if holds() {
        return InlineKind::Box;
    }
    if text() {
        return InlineKind::Text;
    }
    if measured() {
        // Measured content (a replaced element): one unbreakable box.
        InlineKind::Atomic
    } else {
        // An empty inline box: its edges, where the line puts it. `width`, `height` and `aspect-ratio` do not
        // apply to it (CSS 2.1 §10.2, §10.5: not to non-replaced inline elements; Chromium 158 sizes an inline
        // box from its font alone, `inline/inline_box_state.cc` `InlineBoxState::ComputeTextMetrics`; Edge 158,
        // WPT CSS2 `width-applies-to-008`: an empty `display: inline` div with a width and a height of 1in
        // leaves no box).
        InlineKind::Box
    }
}

/// How a frame's lines hold what is on them (CSS Writing Modes 3 §4.2, §4.3), as Chromium does:
/// - `central`: in `vertical-rl` and `vertical-lr` the dominant baseline is the central one, half the content area
///   on each side and the odd pixel over it (`ComputedStyle::GetFontBaseline`, `FontMetrics::IntAscentInternal`); a
///   box without a baseline is aligned by its middle (`LogicalBoxFragment::BaselineMetrics`). `sideways-rl` and
///   `sideways-lr` keep the alphabetic baseline, as does `text-orientation: sideways`.
/// - `flipped`: in `vertical-lr` the line-over side is the block end (`IsFlippedLinesWritingMode`). The lines are
///   broken and aligned over side first, as in every other mode, then each is turned over (`flip_lines`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct LineMode {
    central: bool,
    flipped: bool,
}

impl LineMode {
    pub(crate) fn of(frame: frame::Frame, sideways: bool) -> LineMode {
        use crate::flex::WritingMode;
        LineMode {
            central: !sideways && matches!(frame.mode, WritingMode::VerticalRl | WritingMode::VerticalLr),
            flipped: frame.mode == WritingMode::VerticalLr,
        }
    }

    /// A font's content area (over its alphabetic baseline, under it) about the lines' baseline.
    pub(crate) fn area(self, (ascent, descent): (f64, f64)) -> (f64, f64) {
        if !self.central {
            return (ascent, descent);
        }
        let height = ascent + descent;
        let under = (height / 2.0).floor();
        if under.is_finite() { (height - under, under) } else { (ascent, descent) }
    }

    /// Whether the line-over side is the block end.
    pub(crate) fn turned(self) -> bool {
        self.flipped
    }

    /// Whether the lines' baseline is the central one.
    pub(crate) fn central(self) -> bool {
        self.central
    }

    /// A font's line box about the lines' baseline; `area` is its content area about the alphabetic one.
    pub(crate) fn metrics(self, metrics: LineMetrics, area: (f64, f64)) -> LineMetrics {
        LineMetrics {
            baseline: metrics.baseline + self.area(area).0 - area.0,
            ..metrics
        }
    }

    /// Where a box `size` tall with no baseline of its own has it, from its over edge: its under edge, or its middle
    /// (Chromium's `SynthesizeMetrics`: `size - size / 2` over, in its layout unit of 1/64 px).
    pub(super) fn synthesized(self, size: f64) -> f64 {
        if !self.central {
            return size;
        }
        let under = crate::flex::of_units((crate::flex::in_units(size) / 2.0).trunc());
        if under.is_finite() { size - under } else { size }
    }

    /// Where an atomic inline sits on the line, from its margin box's over side: `own` its own baseline, `height` its border
    /// box's, `insets` its border and padding over and under, in its container's frame as `style` and `margins` are; `bar` its
    /// horizontal scrollbar's height.
    pub(crate) fn atomic_baseline(self, style: &Style, own: Option<f64>, height: f64, margins: Edges, insets: (f64, f64), bar: f64) -> f64 {
        if !self.central && !self.flipped {
            // In a horizontal line, as its style says (document ABI 45's `InlineBaseline`: a button's baseline whatever its
            // overflow, synthesized from the edge it names).
            return style.inline_baseline.baseline(
                own,
                style.baseline_overflow(style.overflow_y()),
                height,
                (margins.top, margins.bottom),
                (insets.0, insets.1 + bar),
            );
        }
        // In a vertical line, its middle when it has none; where the line-over side is the block end, its own is that far
        // from its other edge (Chromium's `LogicalBoxFragment::BaselineMetrics`).
        match own {
            Some(baseline) if !style.baseline_overflow(style.overflow).scrollable() => {
                if self.flipped { margins.bottom + height - baseline } else { margins.top + baseline }
            }
            _ if self.central => self.synthesized(height + margins.vertical()),
            // (The edge its style names, from its other side.)
            _ => style.inline_baseline.baseline(None, Overflow::Visible, height, (margins.bottom, margins.top), (insets.1, insets.0)),
        }
    }
}

/// A node of a run, in tree order.
#[derive(Clone, Copy, Debug)]
pub(super) struct InlineEntry {
    node: u32,
    /// Its inline box's entry, or `NONE` for a child of the container.
    parent: u32,
    /// The entry after its subtree.
    end: u32,
    kind: InlineKind,
    /// An atomic inline's record (not placed yet) and margins, and its margin box's size and baseline. Until it has its
    /// own, a first line's: the entry of the text or the break before it (`NONE` for the box it is in). The width and
    /// height of a text set there: how much higher and deeper its content area is than that text's.
    record: u32,
    margins: Edges,
    width: f64,
    height: f64,
    /// A block's: its first baseline from its margin box's top, and its last (`last_baseline`), NaN without.
    baseline: f64,
    last_baseline: f64,
    /// An inline box's borders and padding (its margins are `margins`), its own font's line box, content area,
    /// size and x-height (an atomic inline's line box too, for a percentage `vertical-align`).
    inset: Edges,
    strut: Option<LineMetrics>,
    area: (f64, f64),
    size: f64,
    x_height: f64,
    /// An inline box or a line break that gives its line nothing without a text of its own (`TextStyle::hollow`); a block
    /// whose margins adjoin one another (`collapsed_margins`: its top one is all of them).
    hollow: bool,
    /// An inline box that holds a block (CSS 2.1 §9.2.1.1), at any depth through inline boxes: split by it.
    split: bool,
    /// An inline box's `unicode-bidi` and whether it is right to left, when it opens something for the bidi
    /// algorithm.
    embedding: Option<(crate::text::UnicodeBidi, bool)>,
    /// Its `vertical-align` is not `baseline`: its baseline on a line is not its parent's.
    shifted: bool,
}

/// Where the lines put a node, in the run's coordinates (from the container's content box's left and the run's top).
#[derive(Clone, Copy, Debug)]
pub(super) struct InlineExtent {
    placed: bool,
    left: f64,
    right: f64,
    /// A text run's first, lowest and highest baselines; an atomic inline's margin box's top.
    first: f64,
    low: f64,
    high: f64,
    /// The last line it is on, and from where to where there (for the floats after it: `float.rs`).
    line: u32,
    line_from: f64,
    line_end: f64,
    /// The first line it is on (an inline box's: where it opens).
    first_line: u32,
    /// An inline box's first and last lines where it holds something that takes room (a word, an atomic inline, an
    /// edge with a margin, a border or padding), and where its start and end edges are (NaN before them).
    solid_first: u32,
    solid_last: u32,
    open: f64,
    close: f64,
    /// An absolute box's: its end edge is where it is placed, not its start edge (`LinePlace`; `high` is the height of
    /// the line it is on).
    end_placed: bool,
    /// A line break's: of no height, on its baseline (`inline::Sink::line_break`). An inline box's: on a line of nothing, over
    /// a block (`RunSink::over_block`).
    flat: bool,
    /// A ruby column's: where its line has the edge of its annotation that faces its base, from its margin box's over side
    /// (`inline::RubyLine`; NaN otherwise).
    annotation: f64,
}

/// Where an absolute box is among the pieces of its line (`inline::Sink::place`).
#[derive(Clone, Copy, Debug)]
pub(super) struct PlacedOut {
    node: u32,
    line: u32,
    x: f64,
    right_to_left: Option<bool>,
}

impl InlineExtent {
    const EMPTY: InlineExtent = InlineExtent {
        placed: false,
        left: INFINITY,
        right: -INFINITY,
        first: 0.0,
        low: INFINITY,
        high: -INFINITY,
        line: NONE,
        line_from: 0.0,
        line_end: 0.0,
        first_line: NONE,
        solid_first: NONE,
        solid_last: NONE,
        open: f64::NAN,
        close: f64::NAN,
        end_placed: false,
        flat: false,
        annotation: f64::NAN,
    };

    /// An inline box's pieces that are not empty: the first one's baseline, the lowest and highest baselines and the
    /// sides they span, from its edges. The box has a piece on each line from the one it opens on to the one it closes
    /// on; one on a line where it holds nothing that takes room is empty, and the box's bounds leave it out as long as
    /// another is not (Chromium gives an inline box a fragment a line, `inline/inline_box_state.cc`
    /// `InlineLayoutStateStack::AddBoxData`, and bounds it by those that are not empty; Edge 158, WPT CSS2
    /// `iframe-in-wrapped-span`: `<span><br><iframe></iframe></span>` is the 17 high piece on the iframe's line).
    /// The box's baseline is as far from its line's on each line (`baselines`), but for a box aligned to its line's
    /// top or bottom, taken as such here. `under`: how much deeper it is on its last solid line (`first_line_reach`).
    fn solid_pieces(&self, baselines: &[f64], under: f64) -> (f64, f64, f64, f64, f64) {
        let whole = (self.first, self.low, self.high, self.left.min(self.right), self.left.max(self.right));
        let at = |line: u32| baselines.get(line as usize).copied();
        let (Some(opened), Some(first), Some(last)) = (at(self.first_line), at(self.solid_first), at(self.solid_last))
        else {
            return whole;
        };
        let (starts, ends) = (self.solid_first > self.first_line, self.solid_last < self.line);
        if !starts && !ends {
            return whole;
        }
        let shift = self.first - opened;
        let (first, low) = if starts { (first + shift, first + shift) } else { (self.first, self.low) };
        let high = if ends { last + shift + under } else { self.high };
        // The edges on the lines that are left: none is no side at all (what the box holds bounds it).
        let sides = [(starts, self.open), (ends, self.close)];
        let kept = sides.iter().filter(|(dropped, side)| !dropped && !side.is_nan()).map(|&(_, side)| side);
        let from = kept.clone().fold(INFINITY, f64::min);
        let to = kept.fold(-INFINITY, f64::max);
        (first, low, high, from, to)
    }

    /// From where to where the left or the `right` edge of the inline box `entry` is on its line, its margin with it, when it
    /// takes room there.
    fn edge_room(&self, entry: &InlineEntry, right: bool) -> Option<(f64, f64)> {
        let (margins, inset) = (entry.margins, entry.inset);
        let (from, to) = if right {
            (self.close - inset.right, self.close + margins.right)
        } else {
            (self.open - margins.left, self.open + inset.left)
        };
        // (NaN, an edge not placed, is none.)
        (entry.kind == InlineKind::Box && self.placed && self.line != NONE && to > from).then_some((from, to))
    }

    /// On line `line`, it is from `from` to `end`.
    fn reach(&mut self, line: u32, from: f64, end: f64) {
        if self.first_line == NONE {
            self.first_line = line;
        }
        if self.line != line {
            (self.line, self.line_from, self.line_end) = (line, from, end);
        } else {
            (self.line_from, self.line_end) = (self.line_from.min(from), self.line_end.max(end));
        }
    }
}

/// The content before a float on the last line it is on, from where to where.
#[derive(Clone, Copy)]
struct Reached {
    line: u32,
    from: f64,
    to: f64,
}

impl Reached {
    /// With what is on `line` from `from` to `to`.
    fn with(before: Option<Reached>, line: u32, from: f64, to: f64) -> Option<Reached> {
        match before {
            Some(before) if before.line > line => Some(before),
            Some(before) if before.line == line => Some(Reached { line, from: before.from.min(from), to: before.to.max(to) }),
            _ => Some(Reached { line, from, to }),
        }
    }
}

/// What gives the inline box `index` its edges and its font on the first line.
fn dressing(entries: &[InlineEntry], index: usize) -> Option<&InlineEntry> {
    entries
        .get(index + 1)
        .filter(|first| first.kind == InlineKind::First && first.record == NONE && first.parent as usize == index)
}

/// What is on the first line in place of the text, or the break, `index`.
fn stand_in(entries: &[InlineEntry], index: usize) -> Option<&InlineEntry> {
    let entry = entries.get(index)?;
    entries.get(entry.end as usize).filter(|first| first.kind == InlineKind::First && first.record as usize == index)
}

/// How much higher and deeper the inline box, or the break, `index` is about its baseline on the first line.
#[inline(never)]
fn first_line_reach(entries: &[InlineEntry], index: usize) -> (f64, f64) {
    let Some(entry) = entries.get(index) else { return (0.0, 0.0) };
    let first = if entry.kind == InlineKind::Box { dressing(entries, index) } else { stand_in(entries, index) };
    first.map_or((0.0, 0.0), |first| {
        (
            first.area.0 + first.inset.top - entry.area.0 - entry.inset.top,
            first.area.1 + first.inset.bottom - entry.area.1 - entry.inset.bottom,
        )
    })
}

/// An inline box as the line breaker reads it.
fn inline_box(entry: &InlineEntry) -> Item<'static> {
    Item::Inline {
        start: inline::edge([entry.margins.left, entry.inset.left, 0.0]),
        end: inline::edge([entry.inset.right, entry.margins.right, 0.0]),
        strut: entry.strut,
        em: entry.strut.map(|_| Em {
            size: entry.size,
            x_height: entry.x_height,
            ascent: entry.area.0,
            descent: entry.area.1,
            // (What aligns to it does not read it.)
            em_ascent: 0.0,
        }),
    }
}

/// A run's nodes as the line breaker reads them.
struct RunSource<'a, S: LayoutSource> {
    source: &'a S,
    measurer: Option<&'a dyn ContentMeasurer>,
    entries: &'a [InlineEntry],
    slot: &'a [u32],
    mode: LineMode,
    lettered: bool,
    /// The container's line box and font on its first line, when it is the run's and has a style of its own.
    first: Option<(Option<LineMetrics>, Em)>,
    /// It holds annotations (`Pass::annotated_run`).
    annotated: bool,
    later_indents: [f64; 2],
    /// An inline box of it has its edges on each of its lines (`Pass::cloned_run`).
    clones: bool,
    /// The blocks in its inline boxes are laid out among floats, their clearance with them (`float::RunFlow`).
    around: bool,
    /// The container's lines take nothing of its font where they hold none of its text.
    hollow: bool,
    /// The container sets its text right to left whatever its characters.
    overrides: bool,
    /// The block container whose lines they are, by its source.
    owner: u32,
    /// The container is right to left.
    rtl: bool,
    /// Its container is in a ruby column.
    columned: bool,
    /// Its absolute boxes are given their places (not when it is only measured).
    places: bool,
}

impl<S: LayoutSource> RunSource<'_, S> {
    /// What is on no line: an inline-level absolute box has a place among them, when they are set.
    fn place_of(&self, node: u32) -> Item<'_> {
        if self.places {
            let style = self.source.style(node);
            if style.inline && style.position.out_of_flow() && style.display != Display::None {
                return Item::Place;
            }
        }
        Item::Skip
    }
}

impl<S: LayoutSource> inline::Source for RunSource<'_, S> {
    fn lettered(&self) -> bool {
        self.lettered
    }

    fn first_line(&self) -> Option<(Option<LineMetrics>, Em)> {
        self.first
    }

    fn first_item(&self, node: u32) -> Item<'_> {
        let Some(&index) = self.slot.get(node as usize).filter(|&&index| index != NONE) else {
            return Item::Skip;
        };
        let index = index as usize;
        let entry = &self.entries[index];
        let content = || self.measurer.and_then(|measurer| measurer.inline_content(NodeId(node)));
        match entry.kind {
            InlineKind::First if entry.record == NONE => Item::Skip,
            InlineKind::First => match content() {
                Some(InlineContent::Text { font, text, style }) => Item::Text { font, text, style },
                Some(InlineContent::Break) => Item::Skip,
                // The box around the text's runs.
                None => Item::Inline { start: 0.0, end: 0.0, strut: None, em: None },
            },
            InlineKind::Text | InlineKind::Box => match (stand_in(self.entries, index), dressing(self.entries, index)) {
                (Some(first), _) => match content() {
                    Some(InlineContent::Break) => Item::Break { strut: first.strut },
                    _ => Item::Skip,
                },
                (None, Some(first)) if entry.kind == InlineKind::Box => inline_box(first),
                _ => self.item(node),
            },
            _ => self.item(node),
        }
    }

    fn first_vertical_align(&self, node: u32) -> crate::flex::VerticalAlign {
        let first = self.slot.get(node as usize).filter(|&&index| index != NONE).and_then(|&index| {
            let index = index as usize;
            stand_in(self.entries, index).or_else(|| dressing(self.entries, index))
        });
        self.vertical_align(first.map_or(node, |first| first.node))
    }

    fn text_area(&self, font: &crate::text::Font, style: &crate::text::TextStyle) -> (f64, f64) {
        self.mode.area(crate::text::content_area(font, style))
    }

    fn fitted(&self, node: u32, fit: f64) -> (Option<LineMetrics>, Option<Em>) {
        let strut = self.measurer.and_then(|measurer| measurer.fitted_strut(NodeId(node), fit));
        let metrics = strut.and_then(|strut| Some(self.mode.metrics(strut.metrics?, strut.area)));
        let mut em = em_of(strut);
        (em.ascent, em.descent) = self.mode.area((em.ascent, em.descent));
        (metrics, metrics.map(|_| em))
    }

    fn annotated(&self) -> bool {
        self.annotated
    }

    fn later_indents(&self) -> [f64; 2] {
        self.later_indents
    }

    fn clones(&self) -> bool {
        self.clones
    }

    fn unwrapped(&self, node: u32) -> bool {
        self.measurer.is_some_and(|measurer| measurer.unwrapped(NodeId(node)))
    }

    fn cloned(&self, node: u32) -> bool {
        self.source.multicol(node).is_some_and(crate::flex::Multicol::clones)
    }

    fn columned(&self) -> bool {
        self.columned
    }

    fn annotations(&self, node: u32) -> Option<inline::Annotations> {
        let &index = self.slot.get(node as usize).filter(|&&index| index != NONE)?;
        let margins = self.entries.get(index as usize)?.margins;
        let strut = self.measurer.and_then(|measurer| measurer.strut(NodeId(node)));
        if self.source.style(node).contain & crate::flex::contain::RUBY_COLUMN == 0 {
            let (over, under) = strut?.marks;
            return (over > 0.0 || under > 0.0).then_some(inline::Annotations { over, under, base: None, ruby: None });
        }
        let mut base = em_of(strut);
        (base.ascent, base.descent) = self.mode.area((base.ascent, base.descent));
        // (The margins are the blocks', over and under the lines'.)
        let sides = if self.mode.flipped { (margins.bottom, margins.top) } else { (margins.top, margins.bottom) };
        let style = self.source.style(node);
        Some(inline::Annotations::of(sides, base, &style.inset, style.basis))
    }

    fn combined(&self, node: u32) -> Option<(&str, (crate::text::TextWrap, bool))> {
        if !self.mode.central {
            return None;
        }
        let measurer = self.measurer?;
        inline::combined_text(node, |at| self.source.first_child(at), |at| match measurer.inline_content(NodeId(at)) {
            Some(InlineContent::Text { text, style, .. }) => Some((text, style)),
            _ => None,
        })
    }

    fn central(&self) -> bool {
        self.mode.central
    }

    fn turned_over(&self) -> bool {
        self.mode.flipped
    }

    fn text_metrics(&self, font: &crate::text::Font, style: &crate::text::TextStyle) -> LineMetrics {
        let metrics = crate::text::line_metrics(font, style);
        if self.mode.central {
            self.mode.metrics(metrics, crate::text::content_area(font, style))
        } else {
            metrics
        }
    }

    fn spaced(&self, node: u32) -> bool {
        self.source.style(node).contain & crate::flex::contain::SPACED != 0
    }

    fn embedding(&self, node: u32) -> Option<(crate::text::UnicodeBidi, bool)> {
        let &index = self.slot.get(node as usize).filter(|&&index| index != NONE)?;
        self.entries.get(index as usize)?.embedding
    }

    fn item(&self, node: u32) -> Item<'_> {
        let Some(&index) = self.slot.get(node as usize).filter(|&&index| index != NONE) else {
            return self.place_of(node);
        };
        let entry = &self.entries[index as usize];
        match entry.kind {
            InlineKind::Text => match self
                .measurer
                .and_then(|measurer| measurer.inline_content(NodeId(node)))
            {
                Some(InlineContent::Text { font, text, style }) => Item::Text { font, text, style },
                Some(InlineContent::Break) => Item::Break { strut: entry.strut },
                None => Item::Skip,
            },
            InlineKind::Box => inline_box(entry),
            InlineKind::Atomic => Item::Atomic {
                width: entry.width,
                height: entry.height,
                baseline: entry.baseline,
                line_height: match entry.strut {
                    Some(strut) => strut.height,
                    // A box given no font of its own (replaced content) and a percentage `vertical-align`, which
                    // refers to its own line height (Chromium: `inline/inline_box_state.cc`,
                    // `InlineLayoutStateStack::ApplyBaselineShift`, `kLength`): `line-height` is inherited, so its
                    // parent's (Edge 158, WPT CSS2 `vertical-align-boxes-001`: an image at 50% in 60 px lines is 30 up).
                    None if matches!(
                        self.source.style(node).vertical_align,
                        crate::flex::VerticalAlign::Percent(_)
                    ) =>
                    {
                        let parent = match self.entries.get(entry.parent as usize) {
                            Some(parent) => parent.strut,
                            None => self
                                .source
                                .parent(node)
                                .and_then(|parent| self.measurer?.strut(NodeId(parent)))
                                .and_then(|strut| strut.metrics),
                        };
                        parent.map_or(0.0, |strut| strut.height)
                    }
                    None => 0.0,
                },
            },
            InlineKind::Block => Item::Block {
                width: entry.width,
                height: entry.height,
                margins: [entry.margins.top, entry.margins.bottom],
                baselines: [entry.baseline, entry.last_baseline],
                through: entry.hollow,
            },
            InlineKind::Other => self.place_of(node),
            InlineKind::First => Item::Skip,
        }
    }

    fn stops(&self, _container: u32) -> Option<crate::text::Stops> {
        self.measurer?.stops(NodeId(self.owner))
    }

    fn overrides(&self, _container: u32) -> bool {
        self.overrides
    }

    fn right_to_left(&self, _container: u32) -> bool {
        self.rtl
    }

    fn parts(&self, node: u32) -> bool {
        let style = self.source.style(node);
        style.display != Display::None && (style.position.out_of_flow() || style.float != crate::flex::Float::None)
    }

    fn floating(&self, node: u32) -> bool {
        let style = self.source.style(node);
        style.display != Display::None && !style.position.out_of_flow() && style.float != crate::flex::Float::None
    }

    fn hollow(&self, node: u32) -> bool {
        match self.slot.get(node as usize).filter(|&&index| index != NONE).and_then(|&index| self.entries.get(index as usize)) {
            Some(entry) => entry.hollow,
            // (What has no entry is the container.)
            None => self.hollow,
        }
    }

    fn edged(&self, node: u32, end: bool) -> bool {
        let Some(&index) = self.slot.get(node as usize).filter(|&&index| index != NONE) else { return false };
        self.entries.get(index as usize).is_some_and(|entry| if end { entry.inset.right != 0.0 } else { entry.inset.left != 0.0 })
    }

    fn first_child(&self, node: u32) -> Option<u32> {
        self.source.first_child(node)
    }

    fn next_sibling(&self, node: u32) -> Option<u32> {
        self.source.next_sibling(node)
    }

    fn parent(&self, node: u32) -> Option<u32> {
        self.source.parent(node)
    }

    fn vertical_align(&self, node: u32) -> crate::flex::VerticalAlign {
        self.source.style(node).vertical_align
    }

    fn clear(&self, node: u32) -> crate::flex::Clear {
        // (A block has its clearance in its place among the floats.)
        if self.around
            && let Some(&index) = self.slot.get(node as usize)
            && self.entries.get(index as usize).is_some_and(|entry| entry.kind == InlineKind::Block)
        {
            return crate::flex::Clear::None;
        }
        self.source.style(node).clear
    }
}

/// What the line that ends a line clamp depends on beside its lines: whether the clamp's box has its last line trimmed,
/// whether something is in the clamp's flow after the box being laid out, and whether that box is in an inline box.
#[derive(Clone, Copy, Default)]
pub(super) struct ClampEnd {
    pub(super) trims: bool,
    pub(super) followed: bool,
    pub(super) in_line: bool,
}

impl ClampEnd {
    /// Its bits in the key of a layout in the clamp.
    pub(super) fn bits(self) -> u8 {
        let of = |on: bool, bit: u8| if on { bit } else { 0 };
        of(self.trims, text_box::CLAMPED) | of(self.followed, text_box::FOLLOWED) | of(self.trims && self.in_line, text_box::IN_LINE)
    }

    /// Whether the clamp's last line is trimmed: when more follows it, or in an inline box (Chromium 152, WPT css-inline
    /// `text-box-trim-line-clamp-001` and `-002`).
    pub(super) fn trimmed(self, more: bool) -> bool {
        self.trims && (more || self.followed || self.in_line)
    }
}

/// A block in an inline box under a line clamp: how many lines it was given, how many it took, how many the clamp has left
/// where it is, its line, and whether it was laid out as one that more follows.
pub(super) struct ClampedBlock {
    node: u32,
    given: u32,
    taken: u32,
    left: u32,
    line: u32,
    followed: bool,
}

impl ClampedBlock {
    /// Whether the clamp's last line is one of its own.
    pub(super) fn ends_clamp(&self) -> bool {
        self.left > 0 && self.taken >= self.left
    }
}

/// Collects where the lines put each node, and each line's top and height (`lines`).
struct RunSink<'a> {
    slot: &'a [u32],
    entries: &'a [InlineEntry],
    extents: &'a mut [InlineExtent],
    line: u32,
    /// Whether it is the container's first line and has a style of its own.
    first: bool,
    /// Where the current line's content starts (its first piece, after its alignment's offset).
    line_start: f64,
    lines: &'a mut Vec<[f64; 3]>,
    baselines: &'a mut Vec<f64>,
    places: &'a mut Vec<PlacedOut>,
    /// Whether the current line holds an atomic inline inside a split inline box: a piece of the box there, on the
    /// line's baseline once the line ends.
    split_atomics: bool,
    source: &'a dyn inline::Source,
    /// The current line's (`inline::Run::fit`).
    fit: f64,
    /// The current line's ruby columns, and their entries.
    ruby: inline::RubyLine,
    columns: Vec<u32>,
    /// The lines a line clamp has left for the run (0: no clamp, or none), the blocks on the run's lines that may take
    /// several, and the run's line that takes the last.
    clamp: u32,
    blocks: &'a mut [ClampedBlock],
    next_block: usize,
    taken: u32,
    clamped: u32,
    /// With a clamp, the last baseline of the block on the current line, and of the lines up to the clamp's last (NaN: none).
    block_last: Option<f64>,
    clamped_last: f64,
}

impl RunSink<'_> {
    /// The ruby columns of the line that ends: their annotations on the baselines they share.
    #[inline(never)]
    fn place_annotations(&mut self) {
        let ruby = std::mem::replace(&mut self.ruby, inline::RubyLine::EMPTY);
        for index in self.columns.drain(..) {
            let (Some(entry), Some(extent)) = (self.entries.get(index as usize), self.extents.get_mut(index as usize)) else { continue };
            if let Some(edge) = self.source.annotations(entry.node).and_then(|annotations| annotations.ruby)
                && let Some((baseline, _)) = ruby.side(edge.under)
            {
                extent.annotation = edge.facing(baseline) - extent.first;
            }
        }
    }

    fn extent(&mut self, node: u32) -> Option<&mut InlineExtent> {
        let index = *self.slot.get(node as usize)?;
        self.extents.get_mut(index as usize)
    }

    /// How much more of a line than its own font's content area a text or an inline box has over and under the baseline, on
    /// a line that is fitted (`text-fit`).
    #[inline(always)]
    fn reach(&self, node: u32) -> (f64, f64) {
        if self.fit == 1.0 { (0.0, 0.0) } else { self.fitted_reach(node) }
    }

    /// The same of the inline box `node`, the entry `index`: with the font it has on the first line, which may be smaller than
    /// its own, and fitted there too.
    fn box_reach(&self, index: u32, node: u32) -> (f64, f64) {
        if !self.first {
            return self.reach(node);
        }
        let (over, under) = first_line_reach(self.entries, index as usize);
        match dressing(self.entries, index as usize) {
            _ if self.fit == 1.0 => (over, under),
            Some(first) if first.size != self.entries[index as usize].size => {
                let more = |area: f64| (area * self.fit).round() - area;
                (over + more(first.area.0), under + more(first.area.1))
            }
            _ => {
                let fitted = self.reach(node);
                (over + fitted.0, under + fitted.1)
            }
        }
    }

    #[cold]
    #[inline(never)]
    fn fitted_reach(&self, node: u32) -> (f64, f64) {
        let (own, fitted) = match self.source.item(node) {
            inline::Item::Text { font, style, .. } => {
                (self.source.text_area(font, style), self.source.text_area(font, &style.fitted(self.fit)))
            }
            _ => {
                let area = |fit| self.source.fitted(node, fit).1.map_or((0.0, 0.0), |em| (em.ascent, em.descent));
                (area(1.0), area(self.fit))
            }
        };
        (fitted.0 - own.0, fitted.1 - own.1)
    }

    /// An inline box's edge on a line: its border box's `side` there, on `baseline`.
    fn edge(&mut self, node: u32, side: f64, baseline: f64) {
        self.line_start = self.line_start.min(side);
        let line = self.line;
        let (over, under) = if self.first { self.first_reach(node) } else { self.reach(node) };
        if let Some(extent) = self.extent(node) {
            if !extent.placed {
                extent.first = baseline;
            }
            extent.placed = true;
            extent.left = extent.left.min(side);
            extent.right = extent.right.max(side);
            extent.low = extent.low.min(baseline - over);
            extent.high = extent.high.max(baseline + under);
            extent.reach(line, side, side);
        }
    }

    /// An inline box with both its edges placed, on two lines: on each it holds its edge's border and padding, be there
    /// nothing else of it (Chromium 152, probed: `ab <s style="padding-left: 10px"> cd</s>`, ten wide after `ab`).
    fn parted(&mut self, node: u32, entry: &InlineEntry) {
        let line = self.line;
        if let Some(extent) = self.extent(node)
            && extent.first_line != line
        {
            // (NaN, a side not placed yet, is no bound.)
            extent.right = extent.right.max(extent.open + entry.inset.left);
            extent.left = extent.left.min(extent.close - entry.inset.right);
        }
    }

    fn entry(&self, node: u32) -> Option<&InlineEntry> {
        self.entries.get(*self.slot.get(node as usize)? as usize)
    }

    /// An inline box's entry, with the edges it has on the line.
    fn boxed(&self, node: u32) -> Option<InlineEntry> {
        let entry = *self.entry(node)?;
        if !self.first {
            return Some(entry);
        }
        let first = dressing(self.entries, self.slot[node as usize] as usize);
        Some(first.map_or(entry, |first| InlineEntry { margins: first.margins, inset: first.inset, ..entry }))
    }

    fn first_reach(&self, node: u32) -> (f64, f64) {
        self.slot.get(node as usize).map_or((0.0, 0.0), |&index| first_line_reach(self.entries, index as usize))
    }

    /// A word of the first line, of a text that is there in place of another: that one's box holds it, as far from the
    /// baseline as the font it has there reaches.
    #[inline(never)]
    fn in_place(&mut self, node: u32, x: f64, right: f64, baseline: f64) {
        let Some(&entry) = self.entry(node) else { return };
        let of = match entry.kind {
            InlineKind::First => entry.record,
            _ => self
                .entries
                .get(entry.parent as usize)
                .filter(|outer| outer.kind == InlineKind::First)
                .map_or(NONE, |outer| outer.record),
        };
        let Some(text) = self.entries.get(of as usize) else { return };
        // (Its first run's.)
        let at = of as usize + usize::from(text.kind == InlineKind::Box);
        let line = self.line;
        if let Some(extent) = self.extents.get_mut(at) {
            if !extent.placed {
                extent.first = baseline;
            }
            extent.placed = true;
            extent.left = extent.left.min(x);
            extent.right = extent.right.max(right);
            extent.low = extent.low.min(baseline - entry.width);
            extent.high = extent.high.max(baseline + entry.height);
            extent.reach(line, x, right);
        }
    }

    /// The inline boxes from the entry `parent` up hold something that takes room on the current line (those above
    /// one that already does are marked).
    fn solid(&mut self, mut parent: u32) {
        let line = self.line;
        while let (Some(entry), Some(extent)) =
            (self.entries.get(parent as usize), self.extents.get_mut(parent as usize))
        {
            if extent.solid_last == line {
                break;
            }
            if extent.solid_first == NONE {
                extent.solid_first = line;
            }
            extent.solid_last = line;
            parent = entry.parent;
        }
    }

    /// An edge of a split inline box that takes no room: no piece of the box there (Chromium gives a box that a block
    /// splits no fragment on a line where it holds nothing and has no inline edge; Edge 158 reports
    /// `ab<span><div></div></span>` as the block's line alone), but the line still reaches it.
    fn bare_edge(&mut self, node: u32, side: f64) {
        self.line_start = self.line_start.min(side);
        let line = self.line;
        if let Some(extent) = self.extent(node) {
            extent.reach(line, side, side);
        }
    }

    /// The inline boxes before the block `node` on its line hold nothing: Chromium 152 has them on a line of their own over
    /// it, of no height (WPT css-inline `empty-span-scroll`: empty boxes between two blocks of 3000 are where the second one
    /// starts, not at its last baseline).
    #[inline(never)]
    fn over_block(&mut self, node: u32, top: f64) {
        let Some(&at) = self.slot.get(node as usize) else { return };
        let before = (at as usize).min(self.entries.len()).min(self.extents.len());
        for index in (0..before).rev() {
            let extent = &mut self.extents[index];
            if self.entries[index].kind == InlineKind::Box && self.entries[index].end > at {
                continue;
            }
            if extent.placed && extent.line < self.line {
                break;
            }
            if self.entries[index].kind == InlineKind::Box && extent.placed && extent.first_line == self.line {
                (extent.first, extent.low, extent.high, extent.flat) = (top, top, top, true);
            }
        }
    }

    /// Whether `entry` is inside a split inline box.
    fn in_a_split_box(&self, entry: InlineEntry) -> bool {
        let mut parent = entry.parent;
        while let Some(box_entry) = self.entries.get(parent as usize) {
            if box_entry.split {
                return true;
            }
            parent = box_entry.parent;
        }
        false
    }

    /// The atomic inlines of the line ending on `baseline` inside split boxes: a piece of each split box they are in
    /// (Edge 158 gives a span that a block splits its line after the block when a table cell is there, WPT CSS2
    /// `table-in-inline-001`).
    #[inline(never)]
    fn atomics_in_split_boxes(&mut self, baseline: f64) {
        for index in 0..self.entries.len().min(self.extents.len()) {
            let entry = self.entries[index];
            let extent = self.extents[index];
            if entry.kind == InlineKind::Atomic && extent.placed && extent.line == self.line {
                self.in_split_boxes(entry, extent.left, extent.left + entry.width, baseline);
            }
        }
    }

    /// A word of `entry`'s on `baseline`: the inline boxes it is in that have opened reach that line, whether or not
    /// an edge of theirs is on it. A box's end edge after the run's last forced break is on no line (the breaker
    /// makes none of edges alone), and the box still has a fragment on each line it holds text on (Chromium 158,
    /// `inline/inline_box_state.cc`, `InlineLayoutStateStack::OnBeginPlaceItems`: every box still open when a line
    /// begins gets a fragment on it; Edge 158, WPT css-overflow `line-clamp/line-clamp-with-abspos-017`: `Line 3
    /// <span>hidden<br>fdg<br> </span>` is two lines tall). Up through the boxes on the same baseline only: one
    /// that `vertical-align` moves has its own.
    #[inline(never)]
    fn in_open_boxes(&mut self, entry: InlineEntry, baseline: f64) {
        let mut parent = entry.parent;
        while let Some(&box_entry) = self.entries.get(parent as usize) {
            let (over, under) = self.box_reach(parent, box_entry.node);
            if let Some(extent) = self.extents.get_mut(parent as usize)
                && extent.placed
                && !box_entry.split
            {
                extent.low = extent.low.min(baseline - over);
                extent.high = extent.high.max(baseline + under);
            }
            if box_entry.shifted {
                break;
            }
            parent = box_entry.parent;
        }
    }

    /// A word of `entry`'s from `x` to `right` on `baseline`: a piece of each split box it is in.
    #[inline(never)]
    fn in_split_boxes(&mut self, entry: InlineEntry, x: f64, right: f64, baseline: f64) {
        let mut parent = entry.parent;
        while let Some(&box_entry) = self.entries.get(parent as usize) {
            if box_entry.split
                && let (over, under) = self.box_reach(parent, box_entry.node)
                && let Some(extent) = self.extents.get_mut(parent as usize)
            {
                if !extent.placed {
                    extent.first = baseline;
                }
                extent.placed = true;
                extent.left = extent.left.min(x);
                extent.right = extent.right.max(right);
                extent.low = extent.low.min(baseline - over);
                extent.high = extent.high.max(baseline + under);
            }
            parent = box_entry.parent;
        }
    }
}

impl inline::Sink for RunSink<'_> {
    fn fit(&mut self, fit: f64) {
        self.fit = fit;
    }

    fn word_between(&mut self, node: u32, text: &str, x: f64, width: f64, baseline: f64, (before, after): (f64, f64)) {
        self.word(node, text, x - before, width + before - after, baseline);
    }

    fn word(&mut self, node: u32, _text: &str, x: f64, width: f64, baseline: f64) {
        self.line_start = self.line_start.min(x);
        let line = self.line;
        let (over, under) = self.reach(node);
        if let Some(extent) = self.extent(node) {
            if !extent.placed {
                extent.first = baseline;
            }
            extent.placed = true;
            extent.left = extent.left.min(x);
            extent.right = extent.right.max(x + width);
            extent.low = extent.low.min(baseline - over);
            extent.high = extent.high.max(baseline + under);
            extent.reach(line, x, x + width);
        }
        if let Some(&entry) = self.entry(node)
            && entry.parent != NONE
        {
            if width > 0.0 {
                self.solid(entry.parent);
            }
            self.in_split_boxes(entry, x, x + width, baseline);
            self.in_open_boxes(entry, baseline);
        }
        if self.first {
            self.in_place(node, x, x + width, baseline);
        }
    }

    fn hang(&mut self, node: u32, x: f64, width: f64, baseline: f64) {
        self.word(node, "", x, width, baseline);
    }

    fn atomic(&mut self, node: u32, x: f64, top: f64) {
        self.line_start = self.line_start.min(x);
        let width = self.entry(node).map_or(0.0, |entry| entry.width);
        let line = self.line;
        if let Some(extent) = self.extent(node) {
            extent.placed = true;
            extent.left = x;
            extent.first = top;
            extent.reach(line, x, x + width);
        }
        if width > 0.0
            && let Some(parent) = self.entry(node).map(|entry| entry.parent)
        {
            self.solid(parent);
        }
        if let Some(&entry) = self.entry(node)
            && entry.kind == InlineKind::Atomic
            && self.in_a_split_box(entry)
        {
            self.split_atomics = true;
        }
        if self.source.annotated()
            && let Some(edge) = self.source.annotations(node).and_then(|annotations| annotations.ruby)
            && let (Some(&index), Some(&entry)) = (self.slot.get(node as usize), self.entry(node))
            && self.columns.try_reserve(1).is_ok()
        {
            self.ruby.hold(&edge, top + entry.baseline, top, top + entry.height);
            self.columns.push(index);
        }
    }

    fn block(&mut self, node: u32, x: f64, top: f64) {
        self.over_block(node, top);
        self.atomic(node, x, top);
        // (In their order: from the one after the last.)
        if let Some(blocks) = self.blocks.get_mut(self.next_block..)
            && let Some(at) = blocks.iter().position(|block| block.node == node)
        {
            (blocks[at].left, blocks[at].line) = (self.clamp, self.line);
            self.taken = blocks[at].taken;
            self.next_block += at + 1;
        }
        if self.clamp > 0 {
            self.block_last = self.entry(node).map(|entry| top + entry.last_baseline);
        }
    }

    fn line(&mut self, top: f64, height: f64, baseline: f64) {
        if self.split_atomics {
            self.split_atomics = false;
            self.atomics_in_split_boxes(baseline);
        }
        if !self.columns.is_empty() {
            self.place_annotations();
        }
        if self.lines.try_reserve(1).is_ok() {
            self.lines.push([top, height, self.line_start]);
        }
        if self.baselines.try_reserve(1).is_ok() {
            self.baselines.push(baseline);
        }
        if self.clamp > 0 {
            let last = self.block_last.take().unwrap_or(baseline);
            if !last.is_nan() {
                self.clamped_last = last;
            }
            self.clamp = self.clamp.saturating_sub(self.taken);
            self.taken = 1;
            if self.clamp == 0 {
                self.clamped = self.line;
            }
        }
        self.line += 1;
        self.first = false;
        self.line_start = INFINITY;
    }

    fn line_break(&mut self, node: u32, x: f64, baseline: f64, flat: bool) {
        self.edge(node, x, baseline);
        if flat && let Some(extent) = self.extent(node) {
            extent.flat = true;
        }
    }

    fn place(&mut self, node: u32, x: f64, right_to_left: Option<bool>) {
        if self.places.try_reserve(1).is_ok() {
            self.places.push(PlacedOut { node, line: self.line, x, right_to_left });
        }
    }

    fn below(&mut self, node: u32, x: f64, right_to_left: Option<bool>) {
        // (`line` is the one after the last.)
        self.place(node, x, right_to_left);
    }

    fn open(&mut self, node: u32, x: f64, baseline: f64) {
        let Some(entry) = self.boxed(node) else {
            return;
        };
        let margin = entry.margins.left;
        // (The line starts before that margin.)
        self.line_start = self.line_start.min(x);
        if entry.split && margin == 0.0 && entry.inset.left == 0.0 {
            self.bare_edge(node, x + margin);
            if let Some(extent) = self.extent(node) {
                extent.open = x;
            }
            return;
        }
        self.edge(node, x + margin, baseline);
        if let Some(extent) = self.extent(node) {
            extent.open = x + margin;
        }
        if margin != 0.0 || entry.inset.left != 0.0 {
            self.solid(self.slot.get(node as usize).copied().unwrap_or(NONE));
        }
        // A split box's piece on a line where it holds nothing is its edge's borders and padding (Edge 158: 10 wide
        // for `padding-left: 10px`).
        if entry.split
            && let Some(extent) = self.extent(node)
        {
            extent.right = extent.right.max(x + margin + entry.inset.left);
        }
        self.parted(node, &entry);
    }

    fn close(&mut self, node: u32, x: f64, baseline: f64) {
        let Some(entry) = self.boxed(node) else {
            return;
        };
        let inset = entry.inset.right;
        if entry.split && inset == 0.0 && entry.margins.right == 0.0 {
            self.bare_edge(node, x + inset);
            if let Some(extent) = self.extent(node) {
                extent.close = x;
            }
            return;
        }
        self.edge(node, x + inset, baseline);
        if let Some(extent) = self.extent(node) {
            extent.close = x + inset;
        }
        if inset != 0.0 || entry.margins.right != 0.0 {
            self.solid(self.slot.get(node as usize).copied().unwrap_or(NONE));
        }
        if entry.split
            && let Some(extent) = self.extent(node)
        {
            extent.left = extent.left.min(x);
        }
        self.parted(node, &entry);
    }

    fn again(&mut self, node: u32, x: f64, baseline: f64, width: f64, end: bool) {
        let Some(entry) = self.boxed(node) else {
            return;
        };
        self.edge(node, if end { x + entry.inset.right } else { x + entry.margins.left }, baseline);
        if width != 0.0 {
            self.solid(self.slot.get(node as usize).copied().unwrap_or(NONE));
        }
    }
}

/// How a run's atomic inlines are sized.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Sizing {
    /// Laid out at their shrink-to-fit width in the container's content box; where the run's top is in the container, unless it
    /// is only measured.
    Layout(Option<f64>),
    /// Their min-content (`true`) or max-content inline size only.
    Intrinsic(bool),
}

impl<S: LayoutSource> Pass<'_, '_, '_, S> {
    /// A ruby column's record, the edge of its annotation that faces its base at `annotation` from its margin box's over
    /// side: laid out before its line, it had it on its base.
    #[inline(never)]
    fn annotated_column(&mut self, entry: InlineEntry, annotation: f64) -> Result<u32, PassError> {
        let column = self.ws.records[entry.record as usize];
        if column.child_count != 2 {
            return Ok(entry.record);
        }
        let children = [0, 1].map(|at| self.ws.record_children[(column.children + at) as usize]);
        // The base has the column's baseline: an annotation after it says it has none.
        let after = self.own_style(self.ws.records[children[1] as usize].node).contain & crate::flex::contain::NO_BASELINE != 0;
        let mut moved = self.ws.records[children[usize::from(after)] as usize];
        let facing = if self.line_mode(column.node).flipped {
            column.height + entry.margins.bottom - annotation
        } else {
            annotation - entry.margins.top
        };
        let y = if after { facing } else { facing - moved.height };
        if (y - moved.y).abs() < 1.0 / 128.0 {
            return Ok(entry.record);
        }
        moved.y = y;
        let moved = self.push_record(moved)?;
        let base = self.ws.results.len();
        for (at, &child) in children.iter().enumerate() {
            push(&mut self.ws.results, if at == usize::from(after) { moved } else { child })?;
        }
        let record = self.with_children(column, base, children.len())?;
        self.ws.results.truncate(base);
        Ok(record)
    }

    /// Whether the run that starts at `first` holds its container's first line: the container's first child that is
    /// shown, in flow and not a float is the run's first that is not a float (`text-indent` indents that line only).
    /// And whether an `initial-letter` comes before it, which was indented for it; and what gives the container its style
    /// on that line, if anything does.
    pub(super) fn starts_content(&self, container: u32, first: u32) -> (bool, bool, Option<u32>) {
        let mut lettered = false;
        let mut dressed = None;
        let real = |pass: &Self, child: u32| {
            let style = pass.own_style(child);
            style.display != Display::None
                && !style.position.out_of_flow()
                && style.float == crate::flex::Float::None
        };
        let mut child = self.source.first_child(self.source_of(container));
        let mut budget = self.source.capacity();
        while let Some(current) = child {
            budget = budget.saturating_sub(1);
            if real(self, current) || budget == 0 {
                break;
            }
            lettered |= self.own_style(current).initial_letter.is_some();
            if self.first_line_node(current) {
                dressed = Some(current);
            }
            child = self.source.next_sibling(current);
        }
        let mut run = Some(first);
        while let Some(current) = run {
            budget = budget.saturating_sub(1);
            if real(self, current) || budget == 0 {
                break;
            }
            run = self.source.next_sibling(current);
        }
        let starts = child.is_some() && child == run;
        (starts, lettered, dressed.filter(|_| starts))
    }

    /// Whether a child is on its container's first line only, in place of another (`contain::FIRST_LINE`).
    pub(super) fn first_line_node(&self, node: u32) -> bool {
        let style = self.own_style(node);
        style.display == Display::None && style.contain & crate::flex::contain::FIRST_LINE != 0
    }

    /// The font a block's lines have, or its first one, for `text-box-trim`, in a line scaled `fit` times (`text-fit`).
    pub(super) fn line_strut(&self, container: u32, first: bool, fit: f64) -> Option<Strut> {
        let measurer = self.measurer.as_deref()?;
        let strut = |node: u32| match NodeId(self.source_of(node)) {
            node if fit == 1.0 => measurer.strut(node),
            node => measurer.fitted_strut(node, fit),
        };
        let mut child = if first { self.source.first_child(self.source_of(container)) } else { None };
        let mut budget = self.source.capacity();
        while let Some(current) = child.filter(|&current| budget > 0 && !self.in_flow(current)) {
            if self.first_line_node(current) {
                return strut(current);
            }
            budget -= 1;
            child = self.source.next_sibling(current);
        }
        strut(container)
    }

    /// Where the lines of the run have the absolute box `node`, and the top of the one it is on: after the word before it,
    /// or after the space there if the line goes on (Blink's `InlineLayoutAlgorithm::PlaceOutOfFlowObjects`, at the item's
    /// own offset; WPT CSS2 `positioning/abspos-inline-001`: after "The test has " where "FAILED" starts). In the lines'
    /// frame, its start edge is there in a run of their direction. None on no line, or alone on one.
    fn on_a_line(&self, node: u32) -> Option<(super::LinePlace, f64)> {
        let node = self.source_of(node);
        let places = &self.ws.run_places;
        let placed = places[places.binary_search_by_key(&node, |placed| placed.node).ok()?];
        let lines = &self.ws.run_lines;
        // On an empty line under the last one ([`inline::Sink::below`]), or on its line.
        let [top, height] = match lines.get(placed.line as usize) {
            Some(&[top, height, _]) => [top, height],
            None => lines.last().map(|&[top, height, _]| [top + height, 0.0])?,
        };
        Some((super::LinePlace { x: placed.x, end: placed.right_to_left.is_some_and(|rtl| rtl != self.frame.rtl), height }, top))
    }

    /// Whether a block container's child is laid out in line boxes.
    pub(super) fn inline_level(&self, node: u32) -> bool {
        let style = self.own_style(node);
        style.inline
            && !style.position.out_of_flow()
            && style.display != Display::None
            && style.float == crate::flex::Float::None
    }

    /// Whether `node` is a forced break, a `<br>` (the measurer's `InlineContent::Break`).
    pub(super) fn is_forced_break(&self, node: u32) -> bool {
        node & VARIANT == 0
            && self
                .measurer
                .as_deref()
                .is_some_and(|measurer| matches!(measurer.inline_content(NodeId(node)), Some(InlineContent::Break)))
    }

    /// Whether the text node `node` ends its line: a `<br>`, or a text that ends with a newline its `white-space`
    /// keeps (`pre`, `pre-wrap`, `pre-line`, `break-spaces`). What follows it, a float or an absolute box's static
    /// position, is on the next line (Chromium 158, `inline/line_breaker.cc`, `LineBreaker::HandleForcedLineBreak`: either
    /// is a line feed that ends the line, before what follows is looked at; Edge 158, WPT css-overflow
    /// `line-clamp/line-clamp-with-floats-003`: a float after "Line 4\n" of a `pre` block is at the fifth line's
    /// top).
    fn ends_in_forced_break(&self, node: u32) -> bool {
        self.measurer.as_deref().is_some_and(|measurer| {
            match measurer.inline_content(NodeId(node)) {
                Some(InlineContent::Break) => true,
                Some(InlineContent::Text { text, style, .. }) => {
                    style.white_space.keeps_newlines() && text.ends_with(['\n', '\r'])
                }
                None => false,
            }
        })
    }

    pub(super) fn inline_kind(&self, node: u32) -> InlineKind {
        let style = self.own_style(node);
        if self.first_line_node(node) {
            return InlineKind::First;
        }
        kind_of(
            style,
            || self.source.first_child(node).is_some(),
            || self.measurer.as_deref().is_some_and(|measurer| measurer.inline_content(NodeId(node)).is_some()),
            || self.source.is_measured(node),
        )
    }

    /// Add `node` and, for an inline box, what is inside it to the run's entries.
    fn collect_inline(&mut self, node: u32, parent: u32, depth: usize) -> Result<(), PassError> {
        if depth > MAX_FLEX_DEPTH {
            return Err(self.fail(node, FlexError::DepthLimit));
        }
        let index = self.ws.inline_entries.len();
        if index >= NONE as usize {
            return Err(allocation_failed());
        }
        let kind = self.inline_kind(node);
        let shifted = self.own_style(node).vertical_align != crate::flex::VerticalAlign::Baseline;
        push(
            &mut self.ws.inline_entries,
            InlineEntry {
                node,
                parent,
                end: 0,
                kind,
                record: NONE,
                margins: Edges::default(),
                width: 0.0,
                height: 0.0,
                baseline: 0.0,
                last_baseline: f64::NAN,
                inset: Edges::default(),
                strut: None,
                area: (0.0, 0.0),
                size: 0.0,
                x_height: 0.0,
                hollow: false,
                split: false,
                embedding: None,
                shifted,
            },
        )?;
        if kind == InlineKind::First {
            self.ws.inline_entries[index].record = self.entry_before(index, parent);
        }
        if matches!(kind, InlineKind::Box | InlineKind::First) {
            let mut child = self.source.first_child(node);
            let mut budget = self.source.capacity();
            while let Some(current) = child {
                if budget == 0 {
                    return Err(self.fail(node, FlexError::InvalidTree));
                }
                budget -= 1;
                self.collect_inline(current, index as u32, depth + 1)?;
                child = self.source.next_sibling(current);
            }
        }
        let end = self.ws.inline_entries.len() as u32;
        self.ws.inline_entries[index].end = end;
        Ok(())
    }

    /// The entry of the sibling before the entry `index`, a child of `parent`; `NONE` when it is the first.
    fn entry_before(&self, index: usize, parent: u32) -> u32 {
        let mut at = (index as u32).checked_sub(1).unwrap_or(NONE);
        while at != parent && at != NONE {
            let up = self.ws.inline_entries[at as usize].parent;
            if up == parent {
                return at;
            }
            at = up;
        }
        NONE
    }

    /// How much higher and deeper than the text it replaces on the first line each text of the entry `index` reaches.
    #[inline(never)]
    fn measure_stand_in(&mut self, index: usize, mode: LineMode) {
        let of = self.ws.inline_entries[index].record as usize;
        let Some(text) = self.ws.inline_entries.get(of) else { return };
        let text = self.ws.inline_entries.get(of + usize::from(text.kind == InlineKind::Box)).map_or(NONE, |text| text.node);
        let own = mode.area(self.content_area(text));
        for at in index..self.ws.inline_entries[index].end as usize {
            let area = mode.area(self.content_area(self.ws.inline_entries[at].node));
            let entry = &mut self.ws.inline_entries[at];
            (entry.width, entry.height) = (area.0 - own.0, area.1 - own.1);
        }
    }

    /// Whether a container's text lies on its side in vertical lines (`text-orientation: sideways`).
    pub(super) fn sideways(&self, container: u32) -> bool {
        self.frame.is_vertical()
            && self
                .measurer
                .as_deref()
                .and_then(|measurer| measurer.strut(NodeId(self.source_of(container))))
                .is_some_and(|strut| strut.sideways)
    }

    pub(super) fn line_mode(&self, container: u32) -> LineMode {
        LineMode::of(self.frame, self.sideways(container))
    }

    /// Where a box with no baseline of its own has it in the block axis of its container `container`, as a part of its
    /// size (Chromium's `LogicalBoxFragment::SynthesizedBaseline`): its end for the alphabetic one, its start where
    /// lines are flipped, its middle for the central one.
    pub(super) fn synthesized_part(&self, container: u32) -> f64 {
        use crate::flex::WritingMode;
        match self.frame.mode {
            WritingMode::VerticalRl | WritingMode::VerticalLr if !self.sideways(container) => 0.5,
            WritingMode::VerticalLr => 0.0,
            _ => 1.0,
        }
    }

    /// Collect the run of `container`'s children `children[base + first..base + end]` and size its atomic inlines;
    /// returns the entries' start and the run.
    fn prepare_run(
        &mut self,
        container: u32,
        depth: usize,
        (base, first, end): (usize, usize, usize),
        (inner_width, inner_height): (Option<f64>, Option<f64>),
        sizing: Sizing,
    ) -> Result<(usize, Run), PassError> {
        let start = self.ws.inline_entries.len();
        let mode = self.line_mode(container);
        for index in first..end {
            let child = self.ws.children[base + index];
            if self.inline_level(child) || self.first_line_node(child) {
                self.collect_inline(child, NONE, depth + 1)?;
            }
        }
        let capacity = self.source.capacity();
        if self.ws.inline_slot.len() < capacity {
            self.ws
                .inline_slot
                .try_reserve(capacity - self.ws.inline_slot.len())
                .map_err(|_| allocation_failed())?;
            self.ws.inline_slot.resize(capacity, NONE);
        }
        let len = self.ws.inline_entries.len();
        if self.ws.inline_extents.len() < len {
            self.ws
                .inline_extents
                .try_reserve(len - self.ws.inline_extents.len())
                .map_err(|_| allocation_failed())?;
            self.ws.inline_extents.resize(len, InlineExtent::EMPTY);
        }
        if self.ws.inline_rects.len() < len {
            self.ws
                .inline_rects
                .try_reserve(len - self.ws.inline_rects.len())
                .map_err(|_| allocation_failed())?;
            self.ws.inline_rects.resize(len, Rect4::at(0.0, 0.0));
        }
        // The inline boxes a block splits: its ancestors in the run.
        let mut split = false;
        for index in start..len {
            if self.ws.inline_entries[index].kind != InlineKind::Block {
                continue;
            }
            split = true;
            let mut parent = self.ws.inline_entries[index].parent;
            while parent != NONE && !self.ws.inline_entries[parent as usize].split {
                self.ws.inline_entries[parent as usize].split = true;
                parent = self.ws.inline_entries[parent as usize].parent;
            }
        }
        if let Sizing::Layout(Some(top)) = sizing
            && self.run_flow.around.is_none()
        {
            self.run_flow.around = Some(split && self.flows_around(start, (base, first, end), top));
        }
        let among_floats = matches!(sizing, Sizing::Layout(Some(_))) && self.run_flow.around == Some(true);
        let (mut annotated, mut clones) = (false, false);
        // The next of the blocks laid out among the container's floats, those of the start of the run.
        let mut flowed = if self.run_flow.around == Some(true) { self.run_flow.base } else { usize::MAX };
        // The next of the blocks that share the clamp's lines.
        let mut shared = self.clamp_run;
        for index in start..len {
            let entry = self.ws.inline_entries[index];
            self.ws.inline_slot[entry.node as usize] = index as u32;
            self.ws.inline_extents[index] = InlineExtent::EMPTY;
            if matches!(entry.kind, InlineKind::Box | InlineKind::First) {
                // Its edges (auto margins are 0; percentages of the container's width) and its own font.
                let style = self.style(entry.node);
                let padding = style.padding.resolve(inner_width);
                let border = style.border;
                clones |= self.source.multicol(self.source_of(entry.node)).is_some_and(crate::flex::Multicol::clones);
                let strut = self
                    .measurer
                    .as_deref()
                    .and_then(|measurer| measurer.strut(NodeId(entry.node)));
                let entry = &mut self.ws.inline_entries[index];
                entry.margins = style.margin.resolve(inner_width);
                entry.inset = Edges {
                    left: border.left + padding.left,
                    top: border.top + padding.top,
                    right: border.right + padding.right,
                    bottom: border.bottom + padding.bottom,
                };
                entry.strut = strut
                    .and_then(|strut| Some(mode.metrics(strut.metrics?, strut.area)));
                entry.area = strut.map_or((0.0, 0.0), |strut| mode.area(strut.area));
                entry.size = strut.map_or(0.0, |strut| strut.size);
                entry.x_height = strut.map_or(0.0, |strut| strut.x_height);
                entry.hollow = strut.is_some_and(|strut| strut.hollow);
                entry.embedding = strut
                    .map(|strut| strut.bidi)
                    .filter(|bidi| *bidi != crate::text::UnicodeBidi::Normal)
                    .map(|bidi| (bidi, style.text_direction == crate::flex::Direction::Rtl));
                if entry.kind == InlineKind::First && entry.record != NONE {
                    self.measure_stand_in(index, mode);
                }
                continue;
            }
            if entry.kind == InlineKind::Text {
                // A break's font: its line box and content area.
                let strut = self.measurer.as_deref().and_then(|measurer| match measurer.inline_content(NodeId(entry.node))? {
                    InlineContent::Break => measurer.strut(NodeId(entry.node)),
                    InlineContent::Text { font, .. } => {
                        annotated |= font.has_marks();
                        None
                    }
                });
                let entry = &mut self.ws.inline_entries[index];
                entry.strut = strut
                    .and_then(|strut| Some(mode.metrics(strut.metrics?, strut.area)));
                entry.area = strut.map_or((0.0, 0.0), |strut| mode.area(strut.area));
                entry.hollow = strut.is_some_and(|strut| strut.hollow);
                continue;
            }
            if !matches!(entry.kind, InlineKind::Atomic | InlineKind::Block) {
                continue;
            }
            let block = entry.kind == InlineKind::Block;
            if block && let Some(&(node, record)) = self.ws.line_blocks.get(flowed) && node == entry.node {
                flowed += 1;
                let laid = self.ws.records[record as usize];
                let margins = self.collapsed_margins(&laid, Edges::default());
                let from_top = |baseline: Option<f64>| baseline.map_or(f64::NAN, |baseline| margins.top + baseline);
                let (first, last) = (from_top(laid.first_baseline()), from_top(self.ws.last_baseline(&laid)));
                let through = self.collapse_of(&laid).through;
                let entry = &mut self.ws.inline_entries[index];
                entry.hollow = through;
                (entry.margins, entry.width, entry.height) = (margins, inner_width.unwrap_or(laid.width), laid.height + margins.vertical());
                (entry.baseline, entry.last_baseline, entry.record) = (first, last, record);
                continue;
            }
            // Laid out among the floats once its line is placed: only measured here (`Pass::measuring_blocks`).
            let measures = block && among_floats;
            if measures && self.measuring_blocks.0 && self.avoids_floats(entry.node) {
                self.measuring_blocks.1 = true;
                let margins = self.style(entry.node).margin.resolve(inner_width);
                let (width, base) = (inner_width.unwrap_or(0.0), self.ws.results.len());
                let record = self.new_box(entry.node, Size { width, height: 1.0 }, Edges::default(), margins, base, 0)?;
                let entry = &mut self.ws.inline_entries[index];
                (entry.margins, entry.width, entry.height) = (margins, width, 1.0 + margins.vertical());
                (entry.baseline, entry.last_baseline, entry.record, entry.hollow) = (f64::NAN, f64::NAN, record, false);
                continue;
            }
            // Its own line height, for a percentage `vertical-align`.
            let strut = self
                .measurer
                .as_deref()
                .and_then(|measurer| measurer.strut(NodeId(entry.node)));
            self.ws.inline_entries[index].strut = strut.and_then(|strut| strut.metrics);
            let style = self.style(entry.node);
            annotated |= style.contain & crate::flex::contain::RUBY_COLUMN != 0 || !block && strut.is_some_and(|strut| strut.marks != (0.0, 0.0));
            // Auto margins of an inline-level box are 0.
            let mut margins = style.margin.resolve(inner_width);
            let (width, height, baseline, record) = match sizing {
                Sizing::Intrinsic(minimum) => {
                    let size = self.intrinsic(
                        entry.node,
                        depth + 1,
                        true,
                        minimum,
                        inner_width,
                        inner_height,
                    )?;
                    (size + margins.horizontal(), 0.0, 0.0, NONE)
                }
                Sizing::Layout(_) => {
                    let line = inner_width.map(|width| (width - margins.horizontal()).max(0.0));
                    // A block in an inline box fills the line, as in its container's flow (`Pass::block`): not a
                    // replaced one, as wide as its content is (CSS 2.1 §10.3.4: an image with `display: block` in a
                    // `<picture>` or a link was as wide as the line, and as much taller), nor a table, a box whose
                    // width its ratio gives, or an orthogonal one.
                    let ratio_width = style.aspect_ratio.is_some()
                        && (dimension(style.height, inner_height, extra_of(&style, false, inner_width), &style).is_some()
                            || style.height == Length::Stretch && inner_height.is_some());
                    let fill = line.filter(|_| {
                        block
                            && (style.width.is_auto() && !style.replaced || style.width == Length::Stretch)
                            && style.display != Display::Table
                            && !ratio_width
                            && !self.orthogonal(entry.node)
                    });
                    // What is on a line spans no columns (`Pass::span_width`: a block in an inline box is not the columns' to
                    // split, the short check of the nested spanners, R3).
                    let outer_span = self.span_width.take();
                    let clamp = self.clamp;
                    let shares = block && clamp.is_some_and(|left| left > 0);
                    let clamp_end = self.clamp_end;
                    if shares {
                        let (given, followed) = self.clamp_given(shared, entry.node)?;
                        self.clamp = Some(given);
                        self.clamp_end = ClampEnd { followed, in_line: true, ..clamp_end };
                    }
                    // The run's first or last line is this block's (`text-box-trim`).
                    let [on_first, on_last] = self.line_trims.map(|trimmed| block && trimmed == entry.node);
                    if (on_first || on_last) && style.display.is_block() {
                        let of = |on: bool, bit: u8| if on { bit } else { 0 };
                        self.trims = (entry.node, of(on_first, text_box::START) | of(on_last, text_box::END));
                    }
                    let outer = self.measuring_blocks;
                    self.measuring_blocks = (measures || outer.0, false);
                    let record = self.compute(
                        entry.node,
                        depth + 1,
                        inner_width,
                        inner_height,
                        fill,
                        None,
                        line,
                        None,
                        // A block's children's margins collapse through its top and bottom, as in its anonymous
                        // block's flow.
                        block,
                        false,
                    );
                    // (What it leaves out is no part of a box that is not measured itself.)
                    self.measuring_blocks = (outer.0, outer.1 || self.measuring_blocks.1 && outer.0);
                    let record = record?;
                    self.span_width = outer_span;
                    self.clamp_end = clamp_end;
                    if shares {
                        let left = std::mem::replace(&mut self.clamp, clamp).unwrap_or(0);
                        if let Some(of) = self.ws.clamped_blocks.get_mut(shared) {
                            of.taken = of.given - left.min(of.given);
                        }
                        shared += 1;
                    }
                    let laid = self.ws.records[record as usize];
                    if block {
                        margins = self.collapsed_margins(&laid, margins);
                        // (Clearance is over its margins: CSS 2.1 §8.3.1.)
                        self.ws.inline_entries[index].hollow = style.clear == crate::flex::Clear::None && self.collapse_of(&laid).through;
                        // Its automatic margins take the room it leaves on its line, as in its container's flow.
                        let auto = auto_count(&style.margin, true);
                        let free = inner_width.map_or(0.0, |width| width - laid.width - margins.horizontal());
                        if auto > 0 && free > 0.0 {
                            margins = auto_margins(margins, &style.margin, true, unit_div(free, auto));
                        }
                    }
                    let height = laid.height + margins.vertical();
                    // An inline-block's last line box's baseline (CSS 2.1 §10.8.1), an inline-flex's or inline-table's
                    // first baseline; its bottom margin edge when it has none or, an inline-block, clips its content,
                    // unless its style says otherwise (a button's, `InlineBaseline`).
                    let own = if style.on_first_baseline() {
                        laid.first_baseline()
                    } else {
                        self.ws.last_baseline(&laid)
                    };
                    let bar = if laid.flags & HORIZONTAL_BAR != 0 { style.scrollbar_width } else { 0.0 };
                    let insets = (style.border.top + laid.padding.top, style.border.bottom + laid.padding.bottom);
                    let baseline = mode.atomic_baseline(&style, own, laid.height, margins, insets, bar);
                    // A block's line is the whole line, as tall as its margin box.
                    let width = if block {
                        inner_width.unwrap_or(laid.width + margins.horizontal())
                    } else {
                        laid.width + margins.horizontal()
                    };
                    if block {
                        let from_top = |baseline: Option<f64>| baseline.map_or(f64::NAN, |baseline| margins.top + baseline);
                        self.ws.inline_entries[index].last_baseline = from_top(self.ws.last_baseline(&laid));
                        (width, height, from_top(laid.first_baseline()), record)
                    } else {
                        (width, height, baseline, record)
                    }
                }
            };
            let entry = &mut self.ws.inline_entries[index];
            entry.margins = margins;
            entry.width = width;
            entry.height = height;
            entry.baseline = baseline;
            entry.record = record;
        }
        let first_child = (first..end)
            .map(|index| self.ws.children[base + index])
            .find(|&child| self.inline_level(child))
            .unwrap_or(NONE);
        let after = (end < self.ws.children.len() - base).then(|| self.ws.children[base + end]);
        let run = Run {
            container: self.source_of(container),
            first: first_child,
            end: after,
            fit: 1.0,
        };
        (self.annotated_run, self.cloned_run, self.split_run) = (annotated || self.annotated, clones, split);
        Ok((start, run))
    }

    /// Lay the run out in lines `width` wide, its extents in `ws.inline_extents`; when it only `measures` them, nothing is
    /// put there.
    /// `floats`: the run's top and content box's left in the current block formatting context, to break its lines
    /// around the context's floats.
    fn break_run(
        &mut self,
        container: u32,
        run: Run,
        width: f64,
        floats: Option<(f64, f64)>,
        measures: bool,
    ) -> inline::Lines {
        let base = self.floats.base;
        let owner = self.source_of(container);
        let first = self.source_of(run.first);
        let rooms_at = self.ws.float_rooms.len();
        let measurer = self.measurer.as_deref();
        let strut: Option<Strut> =
            measurer.and_then(|measurer| measurer.strut(NodeId(owner)));
        let mode = self.line_mode(container);
        let (metrics, align): (Option<LineMetrics>, TextAlign) = strut
            .map_or((None, TextAlign::Start), |strut| {
                (
                    strut.metrics.map(|metrics| mode.metrics(metrics, strut.area)),
                    strut.align,
                )
            });
        let align_last = strut.map_or(Default::default(), |strut| strut.align_last);
        let justify = strut.map_or(Default::default(), |strut| strut.justify);
        let wrap_style = strut.map_or(Default::default(), |strut| strut.wrap_style);
        let mut em = em_of(strut);
        (em.ascent, em.descent) = mode.area((em.ascent, em.descent));
        // `text-indent`: the container's first line's, so only for the run its content starts with.
        let (starts, lettered, dressed) =
            if strut.is_some() { self.starts_content(container, run.first) } else { (false, false, None) };
        let lettered = starts && lettered;
        let indent = match strut {
            // (An initial letter before it was indented in its place, with room for the line's own indent; not in a max-content
            // size, which counts both.)
            Some(strut) if lettered && width == INFINITY => 2.0 * strut.indent.resolve(width),
            Some(strut) if starts && !lettered => strut.indent.lines(width)[0],
            // (Not the container's first line: as one no forced break is before.)
            Some(strut) if !starts => strut.indent.lines(width)[2],
            _ => 0.0,
        };
        let later_indents = strut.map_or([0.0; 2], |strut| {
            let [_, forced, soft] = strut.indent.lines(width);
            [forced, soft]
        });
        let rtl = self.style(container).text_direction == crate::flex::Direction::Rtl;
        let first_line = dressed.map(|node| self.first_line_font(node, mode));
        let ws = &mut *self.ws;
        let source = RunSource {
            source: self.source,
            measurer,
            entries: &ws.inline_entries,
            slot: &ws.inline_slot,
            mode,
            annotated: self.annotated_run,
            later_indents,
            clones: self.cloned_run,
            around: floats.is_some() && self.run_flow.around == Some(true),
            hollow: strut.is_some_and(|strut| strut.hollow),
            overrides: rtl && strut.is_some_and(|strut| strut.bidi.overrides()),
            owner,
            rtl,
            columned: self
                .source
                .parent(run.container)
                .is_some_and(|column| self.source.style(column).contain & crate::flex::contain::RUBY_COLUMN != 0),
            places: true,
            lettered,
            first: first_line,
        };
        let shape = floats.map(|(left, top)| super::float::RecordingShape {
            inner: super::float::FloatShape {
                exclusions: ws.exclusions.from(base),
                shapes: &ws.shapes,
                left,
                top,
                width,
            },
            rooms: std::cell::RefCell::new(&mut ws.float_rooms),
            failed: std::cell::Cell::new(false),
        });
        let breaker = Breaker {
            source: &source,
            run,
            width,
            shape: shape.as_ref().map(|shape| shape as &dyn inline::Shape),
            strut: metrics,
            align,
            align_last,
            justify,
            wrap_style,
            em,
            indent,
            rtl,
            bidi: strut.map_or(Default::default(), |strut| strut.bidi),
            fit: strut.map_or(Default::default(), |strut| strut.fit),
        };
        if measures {
            return breaker.measure();
        }
        let len = ws.inline_entries.len();
        ws.run_lines.clear();
        ws.run_baselines.clear();
        ws.run_places.clear();
        let mut sink = RunSink {
            slot: &ws.inline_slot,
            entries: &ws.inline_entries,
            extents: &mut ws.inline_extents[..len],
            line: 0,
            first: first_line.is_some(),
            line_start: INFINITY,
            lines: &mut ws.run_lines,
            baselines: &mut ws.run_baselines,
            places: &mut ws.run_places,
            split_atomics: false,
            source: &source,
            fit: 1.0,
            ruby: inline::RubyLine::EMPTY,
            columns: Vec::new(),
            clamp: self.clamp.unwrap_or(0),
            blocks: ws.clamped_blocks.get_mut(self.clamp_run..).unwrap_or_default(),
            next_block: 0,
            taken: 1,
            clamped: NONE,
            block_last: None,
            clamped_last: f64::NAN,
        };
        let mut lines = breaker.lay_out(&mut sink);
        // The lines past the clamp's last give no baseline (Chromium 152, WPT css-flexbox
        // `alignment/flex-align-baseline-line-clamp-001`).
        if sink.clamped != NONE {
            lines.last_baseline = (!sink.clamped_last.is_nan()).then_some(sink.clamped_last);
        }
        // The line the clamp ends with an ellipsis: more follows it, in the run or after it (Chromium 152, probed: an empty
        // block does, a float does not).
        let more = lines.count > (sink.clamped as usize).saturating_add(1) || self.clamp_end.followed;
        let clamped = if sink.clamped != NONE && more { sink.clamped + 1 } else { 0 };
        let left = sink.clamp;
        let last = sink.clamped;
        ws.run_clamp = (left, last);
        // It is as high as its lines to the clamp's last one, past the clamp as its first: what comes after it overlaps
        // the others (Chromium 152, WPT css-overflow `line-clamp/webkit-line-clamp-050`: `<div>Line5<br>Line6</div>` is one
        // line high).
        let ends = if self.clamp == Some(0) && width.is_finite() { 0 } else { last as usize };
        if lines.count > ends.saturating_add(1)
            && let Some(&[top, height, _]) = ws.run_lines.get(ends)
        {
            (lines.height, lines.last_bottom, lines.under) = (top + height, top + height, 0.0);
        }
        ws.run_places.sort_unstable_by_key(|placed| placed.node);
        // The rooms the lines got, and the line of the ellipsis, go with the container, for the painter; none at all when
        // one could not be kept.
        let complete = shape.map(|shape| !shape.failed.get());
        if complete.is_some() || clamped > 0 {
            let count = ws.float_rooms.len() - rooms_at;
            if complete != Some(false) && ws.float_lines.try_reserve(1).is_ok() {
                ws.float_lines.push(super::float::FloatLines {
                    children: NONE,
                    first,
                    start: rooms_at as u32,
                    count: count as u32,
                    clamped,
                });
            } else {
                ws.float_rooms.truncate(rooms_at);
            }
        }
        lines
    }

    /// The forced break that ends the last line a clamp (`-webkit-line-clamp`) shows of a run is as wide as the ellipsis
    /// drawn there, in the font of the line's own box, when there is room for it before `edge` (Chromium 152, probed; WPT
    /// css-overflow `line-clamp/webkit-line-clamp-051`): the inline boxes around it are too, but for one with borders or
    /// padding, whose own edges bound it.
    #[inline(never)]
    fn widen_clamped_break(&mut self, container: u32, start: usize, line: u32, edge: f64, area: Option<(f64, f64)>) {
        let ends = |this: &Self, index: usize| {
            let extent = &this.ws.inline_extents[index];
            this.ws.inline_entries[index].kind == InlineKind::Text
                && extent.placed
                && extent.line == line
                && this.is_forced_break(this.ws.inline_entries[index].node)
        };
        let Some(index) = (start..self.ws.inline_entries.len()).find(|&index| ends(self, index)) else {
            return;
        };
        let source = NodeId(self.source_of(container));
        let width = self.measurer.as_deref().map_or(0.0, |measurer| measurer.ellipsis(source));
        let from = self.ws.inline_rects[index].x;
        if width <= 0.0 || from + width > edge + 1e-6 {
            return;
        }
        let rect = &mut self.ws.inline_rects[index];
        rect.width = width;
        // (As high as the ellipsis, in that font.)
        if let Some((ascent, descent)) = area.filter(|_| rect.baseline.is_finite()) {
            rect.y += rect.baseline - ascent;
            (rect.height, rect.baseline) = (ascent + descent, ascent);
        }
        let mut around = self.ws.inline_entries[index].parent;
        while around != NONE {
            let entry = self.ws.inline_entries[around as usize];
            if entry.inset.left != 0.0 || entry.inset.right != 0.0 {
                return;
            }
            let rect = &mut self.ws.inline_rects[around as usize];
            rect.width = rect.width.max(from + width - rect.x);
            around = entry.parent;
        }
    }

    /// The line box and the font a container has on its first line, from what gives it its style there.
    #[inline(never)]
    fn first_line_font(&self, node: u32, mode: LineMode) -> (Option<LineMetrics>, Em) {
        let strut = self.measurer.as_deref().and_then(|measurer| measurer.strut(NodeId(self.source_of(node))));
        let mut em = em_of(strut);
        (em.ascent, em.descent) = mode.area((em.ascent, em.descent));
        (strut.and_then(|strut| Some(mode.metrics(strut.metrics?, strut.area))), em)
    }

    /// The lines a line clamp gives a block in an inline box, `Workspace::clamped_blocks[at]`, and whether more follows it:
    /// as many as it has, and what follows its container, until the lines around it are known.
    #[inline(never)]
    fn clamp_given(&mut self, at: usize, node: u32) -> Result<(u32, bool), PassError> {
        if let Some(block) = self.ws.clamped_blocks.get(at).filter(|block| block.node == node) {
            return Ok((block.given, block.followed));
        }
        self.ws.clamped_blocks.truncate(at);
        let followed = self.clamp_end.followed;
        push(&mut self.ws.clamped_blocks, ClampedBlock { node, given: u32::MAX, taken: 0, left: u32::MAX, line: 0, followed })?;
        Ok((u32::MAX, followed))
    }

    /// Gives each block in the inline boxes of the run just laid out (`Workspace::clamped_blocks` from `start`) the lines
    /// the clamp has left where it is, and what follows it in the run's `count` lines: whether one of them has to be laid out
    /// again.
    #[inline(never)]
    pub(super) fn share_clamp(&mut self, start: usize, count: usize) -> bool {
        let mut again = false;
        for block in &mut self.ws.clamped_blocks[start..] {
            if block.ends_clamp() && !block.followed && count > block.line as usize + 1 {
                block.followed = true;
                again = true;
            }
            if block.given != block.left && (block.taken >= block.left || block.left == 0) {
                block.given = block.left;
                again = true;
            }
        }
        again
    }

    /// Forget the run's entries from `start`.
    fn end_run(&mut self, start: usize) {
        for index in start..self.ws.inline_entries.len() {
            let node = self.ws.inline_entries[index].node;
            self.ws.inline_slot[node as usize] = NONE;
        }
        self.ws.inline_entries.truncate(start);
    }

    /// A run's min-content (`minimum`) or max-content inline size.
    pub(super) fn run_inline_size(
        &mut self,
        container: u32,
        depth: usize,
        children: (usize, usize, usize),
        sizes: (Option<f64>, Option<f64>),
        minimum: bool,
    ) -> Result<f64, PassError> {
        // (Its blocks are not those of the run it is measured in.)
        let blocks = self.ws.clamped_blocks.len();
        let outer_blocks = std::mem::replace(&mut self.clamp_run, blocks);
        let (start, run) = self.prepare_run(
            container,
            depth,
            children,
            sizes,
            Sizing::Intrinsic(minimum),
        )?;
        let size = if run.first == NONE {
            0.0
        } else if minimum {
            // A percentage indent of an indefinite width is nothing.
            let measurer = self.measurer.as_deref();
            let mode = self.line_mode(container);
            let (indent, first) = match measurer.and_then(|measurer| measurer.strut(NodeId(self.source_of(container)))) {
                Some(strut) if let (true, _, dressed) = self.starts_content(container, run.first) => {
                    (strut.indent.lines(f64::INFINITY)[0], dressed.map(|node| self.first_line_font(node, mode)))
                }
                _ => (0.0, None),
            };
            let ws = &*self.ws;
            let source = RunSource {
                source: self.source,
                measurer,
                entries: &ws.inline_entries,
                slot: &ws.inline_slot,
                mode,
                // (Their widths need nothing of it.)
                annotated: false,
                later_indents: [0.0; 2],
                clones: self.cloned_run,
                around: false,
                hollow: false,
                rtl: self.style(container).text_direction == crate::flex::Direction::Rtl,
                overrides: self.style(container).text_direction == crate::flex::Direction::Rtl
                    && measurer
                        .and_then(|measurer| measurer.strut(NodeId(self.source_of(container))))
                        .is_some_and(|strut| strut.bidi.overrides()),
                owner: self.source_of(container),
                columned: false,
                places: false,
                lettered: false,
                first,
            };
            Breaker {
                source: &source,
                run,
                width: 0.0,
                shape: None,
                strut: None,
                align: TextAlign::Start,
                align_last: Default::default(),
                justify: Default::default(),
                wrap_style: Default::default(),
                em: Em::default(),
                indent,
                rtl: false,
                bidi: Default::default(),
                fit: Default::default(),
            }
            .widest_segment()
        } else {
            self.break_run(container, run, INFINITY, None, true).widest
        };
        self.end_run(start);
        self.ws.clamped_blocks.truncate(blocks);
        self.clamp_run = outer_blocks;
        Ok(size)
    }

    /// The box of an inline box that a block splits, once what it holds is placed, as Chromium bounds it (Edge 158, 20
    /// probes): the union of its pieces that are not empty, else no size where the first is.
    /// - On a line: its own font's content area within its padding and borders, where it holds a word or has an inline
    ///   edge that takes room (the sink gives it no piece where it has neither).
    /// - On a block's line: the whole line, as tall as the block's border box (`<span><div style="width: 100px;
    ///   height: 20px"></div></span>` is 1000 wide in 1000); nothing for an empty block.
    /// - What it holds otherwise: a split box and text both ways, an atomic inline across only (as an inline box that is
    ///   not split).
    #[inline(never)]
    fn split_box_rect(
        &self,
        index: usize,
        entry: InlineEntry,
        extent: InlineExtent,
        (left, top): (f64, f64),
        inner_width: Option<f64>,
    ) -> Rect4 {
        let solid = |rect: &Rect4| rect.width > 0.0 && rect.height > 0.0;
        let mut bounds: Option<Rect4> = None;
        let mut first: Option<(f64, f64)> = None;
        let mut take = |rect: Rect4, bounds: &mut Option<Rect4>| {
            if first.is_none() {
                first = Some((rect.x, rect.y));
            }
            if solid(&rect) {
                *bounds = Some(bounds.map_or(rect, |outer| outer.union(rect)));
            }
        };
        if extent.placed {
            let (ascent, descent) = entry.area;
            let y = top + extent.low - ascent - entry.inset.top;
            let bottom = top + extent.high + descent + entry.inset.bottom;
            let (from, to) = (extent.left.min(extent.right), extent.left.max(extent.right));
            let own = Rect4 {
                x: left + from,
                y,
                width: to - from,
                height: bottom - y,
                baseline: top + extent.first - y,
                placed: true,
            };
            take(own, &mut bounds);
        }
        let mut across: Option<(f64, f64)> = None;
        let mut child = index + 1;
        while child < entry.end as usize {
            let inner = self.ws.inline_rects[child];
            let kind = self.ws.inline_entries[child].kind;
            if inner.placed {
                match kind {
                    InlineKind::Block => take(
                        Rect4 {
                            x: left,
                            width: inner_width.unwrap_or(inner.width),
                            ..inner
                        },
                        &mut bounds,
                    ),
                    InlineKind::Atomic => {
                        let (from, to) = across.unwrap_or((inner.x, inner.x + inner.width));
                        across = Some((from.min(inner.x), to.max(inner.x + inner.width)));
                    }
                    _ => take(inner, &mut bounds),
                }
            }
            child = self.ws.inline_entries[child].end as usize;
        }
        match (bounds, across) {
            (Some(rect), Some((from, to))) => {
                let x = rect.x.min(from);
                let right = (rect.x + rect.width).max(to);
                Rect4 {
                    x,
                    width: right - x,
                    ..rect
                }
            }
            (Some(rect), None) => rect,
            (None, Some((from, to))) => Rect4 {
                x: from,
                width: to - from,
                placed: true,
                ..Rect4::at(from, first.map_or(top, |(_, y)| y))
            },
            (None, None) => {
                let (x, y) = first.unwrap_or((left, top));
                Rect4 { placed: true, ..Rect4::at(x, y) }
            }
        }
    }

    /// Lay a run out in `width` from `(left, top)` in its container's box: fill `results` for its inline-level
    /// children and return its lines. `own_height` is the container's content height when it is its own, which a
    /// relatively positioned inline box's `top` and `bottom` are of (the painter goes by `super::DEFINITE`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn lay_out_run(
        &mut self,
        container: u32,
        depth: usize,
        children: (usize, usize, usize),
        result_base: usize,
        (inner_width, inner_height, own_height): (Option<f64>, Option<f64>, Option<f64>),
        (left, top): (f64, f64),
        place: bool,
    ) -> Result<inline::Lines, PassError> {
        // (A run only measured is not the one whose blocks are laid out among floats.)
        let flow = self.run_flow;
        if !place {
            self.run_flow = super::float::RunFlow::default();
        }
        let (start, run) = self.prepare_run(
            container,
            depth,
            children,
            (inner_width, inner_height),
            Sizing::Layout(place.then_some(top)),
        )?;
        if !place {
            self.run_flow = flow;
        }
        let around = place && self.run_flow.around == Some(true);
        // What the runs laid out inside its atomic inlines left is not this run's.
        self.ws.run_block_margins = [None, None];
        self.ws.run_end_blocks = [None, None];
        self.ws.run_through = None;
        let anchors_at_entry = self.ws.float_anchors.len();
        if run.first == NONE {
            self.end_run(start);
            return Ok(inline::Lines::default());
        }
        // A run laid out in a block formatting context with floats is broken around them.
        let floats =
            (place && self.has_floats()).then_some((self.floats.x + left, self.floats.y + top));
        let mut lines = self.break_run(container, run, inner_width.unwrap_or(INFINITY), floats, false);
        if place && self.split_run {
            self.settle_empty_blocks(start, inner_width);
        }
        let mode = self.line_mode(container);
        if mode.flipped {
            self.flip_lines(start, &mut lines);
        }
        if !place {
            self.end_run(start);
            return Ok(lines);
        }
        // A content area in the block's terms: over a baseline is above it, but where the lines are turned over.
        let across = |(over, under): (f64, f64)| if mode.flipped { (under, over) } else { (over, under) };
        // Where an empty line would start (its alignment's offset): an empty inline box on no line is there.
        let align = self
            .measurer
            .as_deref()
            .and_then(|measurer| measurer.strut(NodeId(self.source_of(container))))
            .map_or(TextAlign::Start, |strut| strut.align_last.of_line(strut.align, true));
        // Beside floats, in the room they leave at the run's top (Chromium 158 gives a line, an empty one too, its
        // layout opportunity's offset, `inline/inline_layout_algorithm.cc`; Edge 158, WPT CSS2
        // `new-fc-separates-from-float-4`: an empty `<span>` beside a 200 wide left float is 200 in).
        let empty_line = match (floats, inner_width) {
            (Some(at), Some(width)) => self.empty_line_start(at, width, align),
            _ => match align {
                TextAlign::Start | TextAlign::Justify => 0.0,
                TextAlign::End => inner_width.unwrap_or(0.0),
                TextAlign::Center => inner_width.unwrap_or(0.0) / 2.0,
            },
        };
        // How much of its last line is trimmed: the empty line after a break that ends it is below what is left (Chromium 152,
        // WPT css-inline `text-box-trim-end-empty-line-001`).
        let trimmed = if self.ends_trimmed == container && lines.count > 0 { self.trimmed_end(container, &lines, top) } else { 0.0 };
        // Each node's box in the container's coordinates, from the last entry up (an inline box after what is
        // inside it): x, y, width, height and its first baseline from its top.
        let len = self.ws.inline_entries.len();
        for index in (start..len).rev() {
            let entry = self.ws.inline_entries[index];
            let extent = self.ws.inline_extents[index];
            let rect = match entry.kind {
                InlineKind::Text | InlineKind::First if extent.placed => {
                    let (ascent, descent) =
                        if extent.flat { (0.0, 0.0) } else { across(mode.area(self.content_area(entry.node))) };
                    let y = top + extent.low - ascent;
                    Rect4 {
                        x: left + extent.left,
                        y,
                        width: extent.right - extent.left,
                        height: top + extent.high + descent - y,
                        baseline: top + extent.first - y,
                        placed: true,
                    }
                }
                InlineKind::Atomic | InlineKind::Block if extent.placed => {
                    let laid = self.ws.records[entry.record as usize];
                    Rect4 {
                        x: left + extent.left + entry.margins.left,
                        y: top + extent.first + entry.margins.top,
                        width: laid.width,
                        height: laid.height,
                        baseline: f64::NAN,
                        placed: true,
                    }
                }
                InlineKind::Box if entry.split => {
                    let entry = InlineEntry { area: across(entry.area), ..entry };
                    self.split_box_rect(index, entry, extent, (left, top), inner_width)
                }
                InlineKind::Box => {
                    // Its fragments: its own font's content area within its padding and borders, between its edges,
                    // across what it holds; its first baseline is its first fragment's. As Chromium's bounding box of
                    // an inline box, what it holds widens it but does not make it taller (an image in a link); without
                    // a font of its own, what it holds bounds it both ways.
                    let own: Option<Rect4> = extent.placed.then(|| {
                        let (ascent, descent) = if extent.flat { (0.0, 0.0) } else { across(entry.area) };
                        let under = if extent.solid_last == 0 { first_line_reach(&self.ws.inline_entries, index).1 } else { 0.0 };
                        let (first, low, high, from, to) = extent.solid_pieces(&self.ws.run_baselines, under);
                        let y = top + low - ascent - entry.inset.top;
                        let bottom = top + high + descent + entry.inset.bottom;
                        Rect4 {
                            x: left + from,
                            y,
                            width: to - from,
                            height: bottom - y,
                            baseline: top + first - y,
                            placed: true,
                        }
                    });
                    let mut content: Option<Rect4> = None;
                    // A line break or a text of no width has no side to widen the box to, unless it holds nothing else: the
                    // bidi algorithm may have it at the other end of its line, a piece of the box of its own there that
                    // is empty (Chromium 152: `XXX<span>XX<br>XXXX</span>` right to left).
                    let mut narrow: Option<Rect4> = None;
                    // What it holds goes back on the line, by a negative margin: a piece of the box is from where the line is at
                    // its start to where it is at its end, whatever reaches out of them (Blink's `InlineLayoutStateStack::
                    // ComputeInlinePositions`; Chromium 152, WPT CSS2 `containing-block-017`, `negative-margin-inline-005`).
                    let mut back = false;
                    let mut child = index + 1;
                    while child < entry.end as usize {
                        let mut inner = self.ws.inline_rects[child];
                        if inner.placed && inner.width == 0.0 && self.ws.inline_entries[child].kind == InlineKind::Text {
                            narrow = Some(narrow.map_or(inner, |outer| outer.union(inner)));
                        } else if inner.placed {
                            // (Of a ruby column, the room it takes: its annotation may reach over what is beside the ruby.)
                            let (within, margins) = (self.ws.inline_extents[child], self.ws.inline_entries[child].margins);
                            let returns = (margins.left < 0.0 || margins.right < 0.0)
                                && match self.ws.inline_entries[child].kind {
                                    InlineKind::Atomic => true,
                                    InlineKind::Box => within.first_line == within.line,
                                    _ => false,
                                };
                            back |= returns;
                            if returns || !within.annotation.is_nan() {
                                inner.x -= margins.left;
                                inner.width += margins.left + margins.right;
                            }
                            content = Some(match content {
                                None => inner,
                                Some(outer) => outer.union(inner),
                            });
                        }
                        child = self.ws.inline_entries[child].end as usize;
                    }
                    let content = content.or(narrow);
                    // Without an edge on a line where it holds something: across what it holds.
                    let own = own.map(|own| match content {
                        _ if own.width.is_finite() => own,
                        Some(content) => Rect4 { x: content.x, width: content.width, ..own },
                        None => Rect4 { x: left + empty_line, width: 0.0, ..own },
                    });
                    match (own, content) {
                        // (Both its edges on one line.)
                        (Some(own), Some(_)) if back && extent.first_line == extent.line && !extent.open.is_nan() && !extent.close.is_nan() && entry.strut.is_some() => {
                            let turned = entry.embedding.is_some() || self.style(container).text_direction == crate::flex::Direction::Rtl;
                            if turned { own } else { Rect4 { x: left + extent.open, width: (extent.close - extent.open).max(0.0), ..own } }
                        }
                        (Some(own), Some(content)) if entry.strut.is_some() => {
                            let x = own.x.min(content.x);
                            let right = (own.x + own.width).max(content.x + content.width);
                            Rect4 {
                                x,
                                width: right - x,
                                ..own
                            }
                        }
                        (Some(own), Some(content)) => own.union(content),
                        (Some(bounds), None) | (None, Some(bounds)) => bounds,
                        // On no line: where an empty line would start, with no size (as Chromium reports it).
                        // After the run's lines when it has some: only what follows the last forced break is on
                        // none, and the empty line it would be on is below them (Edge 158, WPT css-overflow
                        // `line-clamp/line-clamp-037`: `Line 5 <br><span></span>` at 160 under five lines of 32).
                        // Beside the floats there.
                        (None, None) if lines.count > 0 => {
                            let below = lines.height - trimmed;
                            let start = match (floats, inner_width) {
                                (Some((x, y)), Some(width)) => self.empty_line_start((x, y + below), width, align),
                                _ => empty_line,
                            };
                            Rect4::at(left + start, top + below)
                        }
                        (None, None) => Rect4::at(left + empty_line, top),
                    }
                }
                _ => Rect4::at(left, top),
            };
            self.ws.inline_rects[index] = rect;
        }
        if self.clamp.is_some_and(|left| left > 0)
            && let last = self.ws.run_clamp.1
            && last != NONE
        {
            if (self.clamp_end.followed || lines.count > last as usize + 1) && let Some(width) = inner_width {
                // (Its line's own offset is room too, but where the text starts.)
                let offset = match (align, self.ws.run_lines.get(last as usize)) {
                    (TextAlign::End | TextAlign::Center, Some(&[.., offset])) if offset.is_finite() => offset.max(0.0),
                    _ => 0.0,
                };
                let area = self.measurer.as_deref().and_then(|measurer| measurer.strut(NodeId(self.source_of(container)))).map(|strut| strut.area);
                let area = area.map(|area| across(mode.area(area)));
                self.widen_clamped_break(container, start, last, left + width + offset, area);
            }
        }
        // An absolute box inside an inline box has its static position where the content before it ends: there on
        // that line when it is inline-level, at the start of the next line when it is block-level or after a forced
        // break, at the first line's start before any content (as Chromium; Edge 158, WPT css-position
        // `static-position/htb-ltr-ltr`: an inline one after "XXX" and "XX" 80 in, a block-level one before a break
        // on the line below).
        {
            let mut before: Option<(u32, f64, bool)> = None;
            for index in start..len {
                let entry = self.ws.inline_entries[index];
                let extent = self.ws.inline_extents[index];
                match entry.kind {
                    InlineKind::Text | InlineKind::Atomic | InlineKind::Block
                        if extent.placed && extent.line != NONE =>
                    {
                        // (A block in an inline box ends its line as a break does.)
                        let forced = entry.kind == InlineKind::Block
                            || entry.kind == InlineKind::Text && self.ends_in_forced_break(entry.node);
                        before = Some((extent.line, extent.line_end, forced));
                    }
                    InlineKind::Other
                        if self.own_style(entry.node).position.out_of_flow()
                            && self.own_style(entry.node).display != Display::None =>
                    {
                        let block_level = !self.own_style(entry.node).inline;
                        let line = |line: u32| self.ws.run_lines.get(line as usize).copied();
                        let placed = if block_level { None } else { self.on_a_line(entry.node) };
                        let (x, y, height) = match before {
                            _ if let Some((place, at)) = placed => (place.x, at, place.height),
                            None => line(0).map_or((0.0, 0.0, f64::NAN), |[line_top, height, start]| {
                                (if block_level { 0.0 } else { start }, line_top, height)
                            }),
                            Some((at, reach, forced)) => {
                                let [line_top, height, _] = line(at).unwrap_or([0.0; 3]);
                                if forced || block_level {
                                    let start = if block_level {
                                        0.0
                                    } else {
                                        line(at + 1).map_or(0.0, |[_, _, start]| start)
                                    };
                                    let next = line(at + 1);
                                    let below = next.map_or(line_top + height - trimmed, |[next, ..]| next);
                                    // (After a break it is on the next line, which holds nothing else when there is none.)
                                    (start, below, if forced { next.map_or(0.0, |[_, height, _]| height) } else { height })
                                } else {
                                    (reach, line_top, height)
                                }
                            }
                        };
                        self.ws.inline_rects[index] = Rect4::at(left + x, top + y);
                        self.ws.inline_extents[index].end_placed = placed.is_some_and(|(place, _)| place.end);
                        self.ws.inline_extents[index].high = height;
                    }
                    _ => {}
                }
            }
        }
        // Records, relative to the parent's box, from the last entry up; an inline box's after its children's. A float
        // or an absolute box among them is laid out here, its own lines in place of the run's: these are kept aside
        // for the floats' anchors below and the columns (`keep_lines`).
        let run_lines = std::mem::take(&mut self.ws.run_lines);
        let run_baselines = std::mem::take(&mut self.ws.run_baselines);
        let run_places = std::mem::take(&mut self.ws.run_places);
        let run_clamp = self.ws.run_clamp;
        let records = self.run_records((start, len), (inner_width, inner_height), own_height, depth, (left, top), &run_baselines);
        self.ws.run_lines = run_lines;
        self.ws.run_baselines = run_baselines;
        self.ws.run_places = run_places;
        self.ws.run_clamp = run_clamp;
        records?;
        // The container's inline-level children take their records; each float among them is anchored where the
        // content before it ends: that line's top and bottom and how far its content reaches (none before any).
        let (base, first, end) = children;
        let mut entry = start;
        let mut anchor: Option<Reached> = None;
        // The same, of text, atomic inlines and edges that take room only (for the floats).
        let mut leaves: Option<Reached> = None;
        let turned = self.style(container).text_direction == crate::flex::Direction::Rtl;
        // The line a forced break ended, and what it clears: a float after it goes on the next line.
        let mut broken: Option<(u32, crate::flex::Clear)> = None;
        for index in first..end {
            let child = self.ws.children[base + index];
            if !self.inline_level(child) {
                if self.floating(child) {
                    let (at, cleared) = match broken {
                        Some((line, clear)) => (self.under_break(line, clear, trimmed), clear),
                        // The content before it on that line, however the line is aligned. (Not an empty inline box.)
                        None => (
                            leaves.and_then(|before| self.beside(before, turned)),
                            crate::flex::Clear::None,
                        ),
                    };
                    push(&mut self.ws.float_anchors, (index as u32, at, cleared))?;
                    // The break clears for the first float after it; the next ones stay on its line, no higher.
                    if let Some((line, _)) = broken {
                        broken = Some((line, crate::flex::Clear::None));
                    }
                } else if self.own_style(child).position.out_of_flow()
                    && self.own_style(child).display != Display::None
                {
                    // An absolute box among the lines has its static position on the line the content before it
                    // ends: at its top, below it when the box is block-level, and after a forced break on the next
                    // line (as Chromium; Edge 158 puts a block-level one after "Line 4" of a pre-formatted block
                    // at the top of the fifth line, WPT css-overflow `line-clamp-with-abspos-018`).
                    // An inline-level one at the end of that content.
                    let block_level = !self.own_style(child).inline;
                    let line = |line: u32| self.ws.run_lines.get(line as usize).copied();
                    let bottom = |at: u32| line(at).map(|[top, height, _]| top + height);
                    let next_start = |at: u32| line(at + 1).map_or(0.0, |[_, _, start]| start);
                    let high = |at: u32| line(at).map_or(0.0, |[_, height, _]| height);
                    let (y, x) = match (broken, anchor) {
                        // (Under the last line less what is `trimmed` of it, as a float.)
                        (Some((at, _)), _) if line(at + 1).is_none() => (bottom(at).map(|y| y - trimmed), 0.0),
                        (Some((at, _)), _) => (bottom(at), if block_level { 0.0 } else { next_start(at) }),
                        (None, Some(before)) if block_level => (bottom(before.line), 0.0),
                        (None, Some(before)) => (line(before.line).map(|[top, ..]| top), before.to),
                        // No content before it: at the start of the first line, or of an empty one beside
                        // the floats when the run has none (its white space gone; WPT css-position
                        // `static-position/inline-level-absolute-in-block-level-context-001`: after a 50 wide
                        // float, at 50).
                        (None, None) => (
                            Some(0.0),
                            match line(0) {
                                _ if block_level => 0.0,
                                Some([_, _, start]) => start,
                                None => self.empty_line_start(
                                    (self.floats.x + left, self.floats.y + top),
                                    inner_width.unwrap_or(0.0),
                                    align,
                                ),
                            },
                        ),
                    };
                    // Right to left too: the run is laid out in its container's frame, where `x` runs from the
                    // inline start, and the box's own inline-start edge goes there (CSS 2.1 §10.3.7: `right` is set
                    // to the static position; Chromium `fragment_builder.cc`, `AddOutOfFlowInlineChildCandidate`
                    // swaps the static position's inline edge in a right-to-left container).
                    let placed = if block_level { None } else { self.on_a_line(child) };
                    let height = match (broken, anchor) {
                        (Some((at, _)), _) => high(at + 1),
                        (None, Some(before)) => high(before.line),
                        (None, None) => line(0).map_or(f64::NAN, |[_, height, _]| height),
                    };
                    let (y, x) = match placed {
                        Some((place, y)) => (y, Some(place)),
                        None if block_level && height.is_nan() => (y.unwrap_or(0.0), None),
                        None => (y.unwrap_or(0.0), Some(super::LinePlace { x, end: false, height })),
                    };
                    push(&mut self.ws.run_statics, (index as u32, y, x))?;
                } else if self.first_line_node(child) {
                    self.ws.results[result_base + index] = self.ws.inline_entries[entry].record;
                    entry = self.ws.inline_entries[entry].end as usize;
                }
                continue;
            }
            let forced = self.ws.inline_entries[entry].kind == InlineKind::Text
                && self.ends_in_forced_break(child);
            self.ws.results[result_base + index] = self.ws.inline_entries[entry].record;
            let stop = self.ws.inline_entries[entry].end as usize;
            let mut on_a_line = false;
            // (Of what is in an inline box, the same.)
            let mut broken_in = broken;
            let mut breaks = false;
            for at in entry..stop {
                let inner = self.ws.inline_entries[at];
                let floating = inner.kind == InlineKind::Other && self.floating(inner.node);
                if floating && let Some((line, clear)) = broken_in {
                    let under = self.under_break(line, clear, trimmed);
                    push(&mut self.ws.float_anchors, (super::float::NESTED_FLOAT | inner.node, under, clear))?;
                    broken_in = Some((line, crate::flex::Clear::None));
                } else if floating {
                    // Inside an inline box that opens on a later line than the content before it: the lines broke
                    // before that box, and the float, not right at the break, goes with it. It is placed before
                    // that line, which avoids it (Chromium rewinds a float unless it comes right at the break:
                    // Edge 158, WPT CSS2 `float-nowrap-4`, a float at the start of a nowrap span that does not
                    // fit after "Some" is on the span's line, which goes below it): right under the line before, as wide
                    // as it is (WPT CSS2 `float-wider-than-line-inside-inline-with-block`).
                    let opened = self
                        .ws
                        .inline_extents
                        .get(inner.parent as usize)
                        .filter(|extent| extent.placed)
                        .map(|extent| extent.first_line);
                    let at_anchor = match (leaves, opened) {
                        (Some(Reached { line, .. }), Some(opened)) if opened != NONE && opened > line => {
                            self.ws
                                .run_lines
                                .get(opened as usize - 1)
                                .map(|&[top, height, _]| [top + height, top + height, 0.0])
                        }
                        _ => leaves.and_then(|before| self.beside(before, turned)),
                    };
                    push(
                        &mut self.ws.float_anchors,
                        (
                            super::float::NESTED_FLOAT | inner.node,
                            at_anchor,
                            crate::flex::Clear::None,
                        ),
                    )?;
                }
                let extent = self.ws.inline_extents[at];
                if extent.placed && extent.line != NONE && matches!(inner.kind, InlineKind::Text | InlineKind::Atomic | InlineKind::Block) {
                    // (A block ends its line as a break does, that line of no height too.)
                    let block = inner.kind == InlineKind::Block;
                    breaks = block || inner.kind == InlineKind::Text && self.ends_in_forced_break(inner.node);
                    broken_in = breaks.then(|| (extent.line, if block { crate::flex::Clear::None } else { self.style(inner.node).clear }));
                }
                if around && inner.kind == InlineKind::Block {
                    let place = (extent.placed && extent.line != NONE).then_some([extent.first, inner.height, inner.margins.top]);
                    push(&mut self.ws.float_anchors, (super::float::LINE_BLOCK | inner.node, place, crate::flex::Clear::None))?;
                }
                if inner.kind != InlineKind::Box && !floating
                    && extent.placed
                    && extent.line != NONE
                {
                    leaves = Reached::with(leaves, extent.line, extent.line_from, extent.line_end);
                }
                // An inline box's edge that takes room is before a float too, as a word is (Chromium 152, WPT CSS2
                // `floats-149`: of two floats of half the line in a box with a margin of 40, the second is under the line).
                // (The first edge of a box that goes against its container's lines is its right one there.)
                let against = |pass: &Self, node: u32| (pass.own_style(node).text_direction == crate::flex::Direction::Rtl) != pass.frame.rtl;
                if inner.kind == InlineKind::Box
                    && let Some((from, to)) = extent.edge_room(&inner, against(self, inner.node))
                {
                    leaves = Reached::with(leaves, extent.first_line, from, to);
                }
                let mut closed = at;
                loop {
                    let (of, extent) = (self.ws.inline_entries[closed], self.ws.inline_extents[closed]);
                    if of.end as usize != at + 1 {
                        break;
                    }
                    if of.kind == InlineKind::Box
                        && let Some((from, to)) = extent.edge_room(&of, !against(self, of.node))
                    {
                        leaves = Reached::with(leaves, extent.line, from, to);
                    }
                    if closed == entry {
                        break;
                    }
                    closed = of.parent as usize;
                }
            }
            for extent in &self.ws.inline_extents[entry..stop] {
                on_a_line |= extent.placed && extent.line != NONE;
                if extent.placed && extent.line != NONE {
                    anchor = Reached::with(anchor, extent.line, extent.line_from, extent.line_end);
                }
            }
            // Collapsed spaces after the break keep it the last thing on its line.
            broken = match (forced, anchor) {
                (true, Some(Reached { line, .. })) => Some((line, self.style(child).clear)),
                _ if breaks => broken_in,
                _ if on_a_line => None,
                _ => broken,
            };
            entry = stop;
        }
        let floats = self.ws.float_anchors[anchors_at_entry..].iter().any(|anchor| super::float::line_block(anchor.0).is_none());
        self.note_block_margins(start, lines.count, floats);
        self.end_run(start);
        Ok(lines)
    }

    /// The line of the content `before` a float: its top and bottom, and how much of it that content takes. (`turned`: the lines
    /// go right to left, that content is not at their left.)
    fn beside(&self, before: Reached, turned: bool) -> Option<[f64; 3]> {
        let [top, height, start] = *self.ws.run_lines.get(before.line as usize)?;
        let from = if turned { before.from } else { start.min(before.to) };
        Some([top, top + height, (before.to - from).max(0.0)])
    }

    /// Where a float after the forced break that ends line `line` goes: the next line's top, bottom and start, or under the
    /// last line less what is `trimmed` of it (WPT css-inline `text-box-trim/out-of-flow-002`).
    fn under_break(&self, line: u32, clear: crate::flex::Clear, trimmed: f64) -> Option<[f64; 3]> {
        let ended = self.ws.run_lines.get(line as usize).map(|&[top, height, _]| top + height);
        match self.ws.run_lines.get(line as usize + 1) {
            // Where the next line would start, not where a float too wide for it (this one, laid out before) has sent it:
            // right below the line the break ended, with no height, so that a float too wide for any line stays there as at
            // the start of an empty line (Edge 158, WPT css-overflow `line-clamp/line-clamp-auto-015`, `-016`: a 300 wide
            // float after "Line 4\n" in 200 is at the fifth line's place, the line below it).
            Some(&[top, height, _]) if clear != crate::flex::Clear::None => Some([top, top + height, 0.0]),
            Some(_) => ended.map(|bottom| [bottom, bottom, 0.0]),
            None => ended.map(|bottom| [bottom - trimmed, bottom - trimmed, 0.0]),
        }
    }

    /// The record of the absolute box at entry `index`, a descendant of an inline box of the run laid out from
    /// `(left, top)`: its static position is `rect`'s corner, `(x, y)` from its parent's box.
    ///
    /// When an inline box between it and the container is positioned, that box is its containing block (CSS 2.1
    /// §10.1): from the padding edge of the box's first fragment to the padding edge of its last one, a negative
    /// size taken as zero (Chromium 158, `out_of_flow_layout_part.cc`,
    /// `OutOfFlowLayoutPart::AddInlineContainingBlockInfo`: the start fragment's start offset plus the borders, the
    /// end fragment's end offset less the borders, `ClampNegativeToZero`), and it is laid out here (Edge 158:
    /// `top: 5px; left: 3px` in a relative span that opens 49.33 into the second line is 52.33 in, 5 below that
    /// fragment's top). Otherwise it is left [`PENDING`](super::PENDING) at its static
    /// position: the containing block, an ancestor, lays it out with its insets (`resolve_below`; Edge 158, WPT
    /// css-overflow `line-clamp/line-clamp-with-abspos-024`: `top: 0; left: 0` in a static span is at its relative
    /// block's corner).
    #[inline(never)]
    fn absolute_in_inline_box(
        &mut self,
        index: usize,
        depth: usize,
        (left, top): (f64, f64),
        (x, y): (f64, f64),
        rect: Rect4,
        (inner_width, baselines): (Option<f64>, &[f64]),
    ) -> Result<u32, PassError> {
        let entry = self.ws.inline_entries[index];
        let (end, height) = (self.ws.inline_extents[index].end_placed, self.ws.inline_extents[index].high);
        let geometry = self.inline_containing_block(index).map(|at| {
            let (start, end) = self.inline_padding_box(at, (left, top), inner_width, baselines);
            (self.ws.inline_entries[at].node, start, end)
        });
        let place = super::LinePlace { x, end, height };
        let Some((outer, start, end)) = geometry else {
            let children = self.ws.record_children.len() as u32;
            return self.push_record(BoxRecord {
                node: entry.node,
                children,
                child_count: 0,
                x,
                y,
                width: 0.0,
                height: 0.0,
                padding: Edges::default(),
                margins: Edges::default(),
                baseline: height,
                last: NONE,
                collapse: NONE,
                flags: super::PENDING | place.flags(),
                columns: 0,
                marks: 0,
            });
        };
        let frame = super::StaticFrame {
            x: rect.x - start.0,
            y: rect.y - start.1,
            width: 0.0,
            height: 0.0,
            block_y: Some(rect.y - start.1),
            inline_x: Some(super::LinePlace { x: rect.x - start.0, ..place }),
            rooms: None,
        };
        let outer_style = self.style(outer);
        let (record, box_x, box_y, margins) = self.absolute_box(
            entry.node,
            depth,
            (end.0 - start.0).max(0.0),
            (end.1 - start.1).max(0.0),
            &outer_style,
            frame,
        )?;
        let laid = self.ws.records[record as usize];
        self.push_record(BoxRecord {
            x: start.0 + box_x - (rect.x - x),
            y: start.1 + box_y - (rect.y - y),
            margins,
            ..laid
        })
    }

    /// The record of the block, the atomic inline or the float at entry `index`, its border box at `(x, y)`, its absolute
    /// descendants that a positioned inline box of the run around it is the containing block of laid out in that box, as
    /// its own children are (`absolute_in_inline_box`; Chromium 152, probed: `width: 80%` in a block in a relative span is
    /// of the span, not of the block around; WPT css-position `position-absolute-dynamic-relayout-005`, of a float CSS2
    /// `abspos-float-with-inline-container`).
    #[inline(never)]
    fn held_by_inline_box(
        &mut self,
        index: usize,
        record: u32,
        (x, y): (f64, f64),
        depth: usize,
        corner: (f64, f64),
        (inner_width, baselines): (Option<f64>, &[f64]),
    ) -> Result<u32, PassError> {
        if record == NONE || self.ws.records[record as usize].flags & super::ESCAPING == 0 {
            return Ok(record);
        }
        let Some(at) = self.inline_containing_block(index) else {
            return Ok(record);
        };
        let (start, end) = self.inline_padding_box(at, corner, inner_width, baselines);
        let cb = super::ContainingBlock {
            width: (end.0 - start.0).max(0.0),
            height: (end.1 - start.1).max(0.0),
            left: start.0,
            top: start.1,
            root: self.contains_fixed(self.ws.inline_entries[at].node),
            // (Its anchors are the host's to resolve, as for the inline box's own children: `absolute_in_inline_box`.)
            scope: (NONE, 0, 0),
            child: 0,
            padding: Edges::default(),
            size: (0.0, 0.0),
        };
        self.resolve_below(record, depth, cb, x, y, None, None)
    }

    /// The padding box of the inline box at entry `at` as a containing block, in the container's box, the run laid out
    /// from `(left, top)`: its corners. Of a box on no line (an empty one, or among collapsed white space), of no size where
    /// an empty line would start (Chromium 152, probed: `right: 3px` in `<span style="position: relative"><b></b></span>`
    /// alone is 3 before the start of the line; WPT CSS2 `toogle-abspos-on-relpos-inline-child`).
    fn inline_padding_box(&mut self, at: usize, (left, top): (f64, f64), inner_width: Option<f64>, baselines: &[f64]) -> ((f64, f64), (f64, f64)) {
        match self.known_box_bounds(at, top, inner_width, baselines) {
            Some((start, end)) => ((left + start.0, top + start.1), (left + end.0, top + end.1)),
            None => {
                let rect = self.ws.inline_rects[at];
                ((rect.x, rect.y), (rect.x, rect.y))
            }
        }
    }

    /// The inline box (an entry) that is the containing block of the absolute box at entry `index`, if one is between
    /// it and the container: a positioned one (CSS 2.1 §10.1; not for a fixed box), or one with a filter.
    fn inline_containing_block(&self, index: usize) -> Option<usize> {
        let entry = self.ws.inline_entries[index];
        let fixed = self.own_style(entry.node).position == crate::flex::Position::Fixed;
        let holds = if fixed { crate::flex::contain::HOLDS_FIXED } else { crate::flex::contain::HOLDS_ABSOLUTES };
        // Up the inline boxes it is in: each step is an earlier entry, so the walk ends.
        let mut at = entry.parent as usize;
        let mut below = index;
        while at < below
            && let Some(&outer) = self.ws.inline_entries.get(at)
        {
            let style = self.own_style(outer.node);
            if style.contain & holds != 0 || (!fixed && style.position != crate::flex::Position::Static) {
                return Some(at);
            }
            below = at;
            at = outer.parent as usize;
        }
        None
    }

    /// `inline_box_bounds`, looked for once in a run for a box a block splits, however many absolute boxes it contains:
    /// it goes through the box's entries. (`run_records` forgets them: they are of its lines.)
    fn known_box_bounds(&mut self, at: usize, top: f64, inner_width: Option<f64>, baselines: &[f64]) -> Option<((f64, f64), (f64, f64))> {
        if !self.ws.inline_entries[at].split {
            return self.inline_box_bounds(at, top, inner_width, baselines);
        }
        // (Those known are of the boxes around the entry the records are at: as many as they are nested.)
        if let Some(&(_, bounds)) = self.ws.split_bounds.iter().rev().find(|known| known.0 == at) {
            return bounds;
        }
        let bounds = self.inline_box_bounds(at, top, inner_width, baselines);
        // (Without room for it, it is only looked for again.)
        _ = push(&mut self.ws.split_bounds, (at, bounds));
        bounds
    }

    /// Forgets what `known_box_bounds` keeps of the entries from `from` on.
    fn forget_split_bounds(&mut self, from: usize) {
        while self.ws.split_bounds.last().is_some_and(|known| known.0 >= from) {
            self.ws.split_bounds.pop();
        }
    }

    /// The padding box of the inline box at entry `at` as a containing block, from the run's corner: from its first
    /// fragment's start padding edge to its last one's end padding edge. None when it is on no line. One of the direction
    /// the lines are not of goes from and to the same fragments' border edges (Chromium 152, probed: a left-to-right box
    /// with 2 and 5 of borders among right-to-left lines, and the reverse; WPT css-position `static-position/htb-rtl-ltr`).
    ///
    /// A box a block splits has a fragment on the block's line too, as wide as the lines (`inner_width`) and as tall as
    /// the block (Chromium 152, probed; WPT css-position `position-absolute-in-inline-003`): its first fragment is on
    /// the line it opens on, its last one on the last it reaches, whether or not it holds something there; but a block
    /// without height leaves none, and the box ends where it did before (probed: "XX" then an empty block, is as wide as "XX"). The
    /// run is laid out from `top`, its lines on `baselines`.
    fn inline_box_bounds(&self, at: usize, top: f64, inner_width: Option<f64>, baselines: &[f64]) -> Option<((f64, f64), (f64, f64))> {
        let outer = self.ws.inline_entries[at];
        let extent = self.ws.inline_extents[at];
        let along = (self.own_style(outer.node).text_direction == crate::flex::Direction::Rtl) == self.frame.rtl;
        if extent.open.is_nan() {
            return None;
        }
        let (ascent, descent) = if extent.flat { (0.0, 0.0) } else { outer.area };
        let border = if along { self.style(outer.node).border } else { Edges::default() };
        if outer.split {
            let line_of = |block: usize| {
                #[cfg(test)]
                LOOKS.with(|looks| looks.set(looks.get() + 1));
                self.ws.inline_extents[block].line
            };
            let mut blocks =
                (at + 1..outer.end as usize).filter(|&inner| self.ws.inline_entries[inner].kind == InlineKind::Block && self.ws.inline_extents[inner].placed);
            let mut from_the_end = blocks.clone().rev().peekable();
            // Its block on a line, if one is there, the lines asked for from the last up: each entry is gone through once.
            let mut block_on = |line: u32| {
                while from_the_end.next_if(|&block| line_of(block) > line).is_some() {}
                from_the_end.peek().copied().filter(|&block| line_of(block) == line)
            };
            let baseline_of = |line: u32| baselines.get(line as usize).copied();
            let start = match blocks.find(|&block| line_of(block) == extent.first_line) {
                Some(block) => (0.0, self.ws.inline_rects[block].y - top),
                None => (extent.open + border.left, baseline_of(extent.first_line)? - ascent - outer.inset.top + border.top),
            };
            // A box whose end is on no line ends on the last one: nothing follows its block.
            let ending = (baselines.len() as u32).saturating_sub(1);
            let reached = if extent.close.is_nan() { ending } else { extent.line.min(ending) };
            let flat = |block: usize| self.ws.inline_rects[block].height == 0.0;
            let mut last = reached;
            while last > extent.first_line && block_on(last).is_some_and(flat) {
                last -= 1;
            }
            let end = match block_on(last) {
                Some(block) if flat(block) => (0.0, self.ws.inline_rects[block].y - top),
                Some(block) => {
                    let rect = self.ws.inline_rects[block];
                    (inner_width.unwrap_or(rect.x + rect.width), rect.y + rect.height - top)
                }
                None => {
                    // On a line before the one it ends on: as far as what it holds there, or where it opens.
                    let right = if last < reached {
                        (at + 1..outer.end as usize)
                            .map(|inner| self.ws.inline_extents[inner])
                            .filter(|inner| inner.placed && inner.line == last)
                            .fold(extent.open + outer.inset.left, |right, inner| right.max(inner.line_end))
                    } else {
                        extent.line_end
                    };
                    (right - border.right, baseline_of(last)? + descent + outer.inset.bottom - border.bottom)
                }
            };
            return Some((start, end));
        }
        if !(extent.placed && extent.low <= extent.high) {
            return None;
        }
        let start = (
            extent.open + border.left,
            extent.low - ascent - outer.inset.top + border.top,
        );
        let end = (
            extent.line_end - border.right,
            extent.high + descent + outer.inset.bottom - border.bottom,
        );
        Some((start, end))
    }

    /// The records of the run's entries `start..len` laid out from `(left, top)`, relative to their parents' boxes,
    /// from the last entry up: an inline box's after its children's (`lay_out_run`).
    #[inline(never)]
    fn run_records(
        &mut self,
        (start, len): (usize, usize),
        (inner_width, inner_height): (Option<f64>, Option<f64>),
        offset_height: Option<f64>,
        depth: usize,
        (left, top): (f64, f64),
        baselines: &[f64],
    ) -> Result<(), PassError> {
        // The floats not met yet: the run placed them in the order of its entries.
        let mut floats = self.ws.nested_floats.len();
        for index in (start..len).rev() {
            // (What is known of a box is asked for within it and by its own entry, which comes last.)
            self.forget_split_bounds(index + 1);
            let entry = self.ws.inline_entries[index];
            let rect = self.ws.inline_rects[index];
            let (origin_x, origin_y) = if entry.parent == NONE {
                (0.0, 0.0)
            } else {
                let parent = self.ws.inline_rects[entry.parent as usize];
                (parent.x, parent.y)
            };
            let (x, y) = (rect.x - origin_x, rect.y - origin_y);
            let record = match entry.kind {
                InlineKind::Atomic | InlineKind::Block => {
                    let annotation = self.ws.inline_extents[index].annotation;
                    let record = if annotation.is_nan() { entry.record } else { self.annotated_column(entry, annotation)? };
                    let record = self.held_by_inline_box(index, record, (rect.x, rect.y), depth, (left, top), (inner_width, baselines))?;
                    let laid = self.ws.records[record as usize];
                    if entry.kind == InlineKind::Block && laid.node != entry.node && laid.child_count == 1 {
                        // Laid out among the container's floats: where it is in the anonymous block it is alone in.
                        let placed = self.ws.records[self.ws.record_children[laid.children as usize] as usize];
                        self.push_record(BoxRecord { x: x + placed.x, y: y + placed.y, ..placed })?
                    } else {
                        self.place(record, x, y, entry.margins, inner_width, inner_height)?
                    }
                }
                // A float inside an inline box that the container has placed: there, relative to that box.
                InlineKind::Other
                    if entry.parent != NONE
                        && let Some(found) = self.ws.nested_floats[..floats].iter().rposition(|&(node, _)| {
                            #[cfg(test)]
                            LOOKS.with(|looks| looks.set(looks.get() + 1));
                            node == entry.node
                        }) =>
                {
                    let placed = self.ws.nested_floats[found].1;
                    floats = if found + 1 == floats { found } else { floats };
                    let BoxRecord { x, y, .. } = self.ws.records[placed as usize];
                    let placed = self.held_by_inline_box(index, placed, (x, y), depth, (left, top), (inner_width, baselines))?;
                    let laid = self.ws.records[placed as usize];
                    self.push_record(BoxRecord {
                        x: laid.x - origin_x,
                        y: laid.y - origin_y,
                        ..laid
                    })?
                }
                // An absolute box inside an inline box: laid out in its containing block, not where the line is.
                InlineKind::Other
                    if entry.parent != NONE
                        && self.own_style(entry.node).position.out_of_flow()
                        && self.own_style(entry.node).display != Display::None =>
                {
                    self.absolute_in_inline_box(index, depth, (left, top), (x, y), rect, (inner_width, baselines))?
                }
                InlineKind::Other => {
                    // What is on a line spans no columns (`Pass::span_width`: a block in an inline box is not the columns' to
                    // split, the short check of the nested spanners, R3).
                    let outer_span = self.span_width.take();
                    let record = self.compute(
                        entry.node,
                        depth + 1,
                        inner_width,
                        inner_height,
                        None,
                        None,
                        None,
                        None,
                        false,
                        false,
                    )?;
                    self.span_width = outer_span;
                    self.place(record, x, y, Edges::default(), inner_width, inner_height)?
                }
                InlineKind::Box | InlineKind::First => {
                    // Its children's records, in order, are those of its direct child entries.
                    let base = self.ws.results.len();
                    let mut child = index + 1;
                    while child < entry.end as usize {
                        push(&mut self.ws.results, self.ws.inline_entries[child].record)?;
                        child = self.ws.inline_entries[child].end as usize;
                    }
                    let count = self.ws.results.len() - base;
                    self.note_computed(entry.node);
                    let (dx, dy) = self
                        .style(entry.node)
                        .relative_offset(inner_width, offset_height);
                    let record = self.with_children(
                        BoxRecord {
                            node: entry.node,
                            children: 0,
                            child_count: 0,
                            x: x + dx,
                            y: y + dy,
                            width: rect.width,
                            height: rect.height,
                            padding: Edges::default(),
                            margins: Edges::default(),
                            baseline: rect.baseline,
                            last: NONE,
                            collapse: NONE,
                            flags: 0,
                            columns: 0,
                            marks: 0,
                        },
                        base,
                        count,
                    )?;
                    self.ws.results.truncate(base);
                    self.note_inline_block(index, record, (left, top), (inner_width, baselines))?;
                    record
                }
                InlineKind::Text => {
                    self.note_computed(entry.node);
                    self.push_record(BoxRecord {
                        node: entry.node,
                        children: 0,
                        child_count: 0,
                        x,
                        y,
                        width: rect.width,
                        height: rect.height,
                        padding: Edges::default(),
                        margins: Edges::default(),
                        baseline: if rect.baseline.is_nan() {
                            f64::NAN
                        } else {
                            rect.baseline
                        },
                        last: NONE,
                        collapse: NONE,
                        flags: 0,
                        columns: 0,
                        marks: 0,
                    })?
                }
            };
            self.ws.inline_entries[index].record = record;
        }
        self.forget_split_bounds(start);
        Ok(())
    }

    /// Whether the entry `at` is a float, or a block of the container's flow that holds some.
    pub(super) fn flows_floats(&mut self, at: usize) -> bool {
        let entry = self.ws.inline_entries[at];
        match entry.kind {
            InlineKind::Other => entry.parent != NONE && self.floating(entry.node),
            InlineKind::Block => self.own_style(entry.node).display.is_block() && !self.avoids_floats(entry.node) && self.holds_floats(entry.node, 0),
            _ => false,
        }
    }

    /// A block's margins in an inline box with what collapses through its top and bottom from its children (Edge 158:
    /// a 15 px top margin of its first child goes above it, `<div><span><div><div style="margin-top: 15px">`); when its
    /// top and bottom adjoin, all of them above it.
    #[inline(never)]
    pub(super) fn collapsed_margins(&self, laid: &BoxRecord, margins: Edges) -> Edges {
        let collapse = self.collapse_of(laid);
        let top = collapse.top.with(margins.top);
        let bottom = collapse.bottom.with(margins.bottom);
        if collapse.through {
            Edges { top: top.join(bottom).resolve(), bottom: 0.0, ..margins }
        } else {
            Edges { top: top.resolve(), bottom: bottom.resolve(), ..margins }
        }
    }

    /// Where the blocks of the run from `start` that margins collapse through are, of no height: after a block, below what
    /// adjoins their own top margin over them; after a line or at the run's start, where what adjoins their margins ends, as
    /// the last of them and the block after them (Chromium 152, probed: of 10, 20 and a text after `a`, both are 20 below
    /// it; after `<p>a</p>`, 10 and 20; WPT CSS2 `block-in-inline-margins-003`).
    #[inline(never)]
    fn settle_empty_blocks(&mut self, start: usize, inner_width: Option<f64>) {
        // The block before: its line, its bottom border edge (none after such blocks alone) and what is pending under it.
        let mut before: Option<(u32, Option<f64>, MarginSet)> = None;
        // The first of the blocks that go where what follows them does, and where the last one is.
        let mut waiting: Option<(usize, f64)> = None;
        for index in start..=self.ws.inline_entries.len() {
            let entry = self.ws.inline_entries.get(index).copied();
            if entry.is_some_and(|entry| entry.kind != InlineKind::Block || entry.record == NONE || !self.ws.inline_extents[index].placed) {
                continue;
            }
            let line = if entry.is_some() { self.ws.inline_extents[index].line } else { NONE };
            let clears = entry.is_some_and(|entry| self.run_flow.around != Some(true) && self.own_style(entry.node).clear != crate::flex::Clear::None);
            before = before.filter(|&(last, ..)| last.checked_add(1) == Some(line) && !clears);
            if before.is_none()
                && let Some((first, border_top)) = waiting.take()
            {
                self.stand_at(first..index, border_top);
            }
            let Some(entry) = entry else { break };
            let border_top = self.ws.inline_extents[index].first + entry.margins.top;
            if !entry.hollow {
                if let Some((first, _)) = waiting.take() {
                    self.stand_at(first..index, border_top);
                }
                let height = self.ws.records[entry.record as usize].height;
                before = Some((line, Some(border_top + height), MarginSet::of(entry.margins.bottom)));
                continue;
            }
            let (edge, pending) = before.map_or((None, MarginSet::ZERO), |(_, edge, pending)| (edge, pending));
            match edge {
                Some(edge) => {
                    let own = self.own_style(entry.node).margin.resolve(inner_width).top;
                    let over = self.collapse_of(&self.ws.records[entry.record as usize]).top.with(own);
                    self.stand_at(index..index + 1, edge + pending.join(over).resolve());
                }
                None => waiting = Some((waiting.map_or(index, |(first, _)| first), border_top)),
            }
            before = Some((line, edge, pending.with(entry.margins.top)));
        }
    }

    /// The blocks among the entries `among` that margins collapse through, their top border edges at `y`.
    fn stand_at(&mut self, among: std::ops::Range<usize>, y: f64) {
        for index in among {
            let entry = self.ws.inline_entries[index];
            if entry.kind == InlineKind::Block && entry.hollow {
                self.ws.inline_extents[index].first = y - entry.margins.top;
            }
        }
    }

    /// What collapses at a laid out run's ends: the blocks on its first lines, their top margins and what collapses through
    /// their tops, as far as margins go through them; those on its last lines, their bottom margins likewise. Its container
    /// collapses them as a block child's (Edge 158, probed: in `<div><span><div style="margin: 10px">` the block is
    /// at the top of the div, its margin above the div).
    /// A block that clears floats of the run (`floats`) is below them, its margins its own.
    #[inline(never)]
    fn note_block_margins(&mut self, start: usize, count: usize, floats: bool) {
        self.ws.run_block_margins = [None, None];
        self.ws.run_through = None;
        self.ws.run_block_clear = crate::flex::Clear::None;
        self.ws.run_end_blocks = [None, None];
        let Some(last) = count.checked_sub(1) else {
            return;
        };
        // (Not of a last line past a clamp's.)
        let cut = last > 0 && self.clamp == Some(0) || last > self.ws.run_clamp.1 as usize;
        let (mut empty, mut brought) = (0, MarginSet::ZERO);
        // The line whose block's margins adjoin the run's start, with those before it; the last block's line, with what is
        // pending under it.
        let mut leading = (0, MarginSet::ZERO);
        let mut under = (NONE, MarginSet::ZERO);
        for index in start..self.ws.inline_entries.len() {
            let entry = self.ws.inline_entries[index];
            let extent = self.ws.inline_extents[index];
            if entry.kind != InlineKind::Block
                || entry.record == NONE
                || !extent.placed
                || extent.line == NONE
            {
                continue;
            }
            // Its margins already hold what collapses through it (`collapsed_margins`).
            // (Among floats, its clearance is in its place.)
            let around = self.run_flow.around == Some(true);
            let clear = if around { crate::flex::Clear::None } else { self.own_style(entry.node).clear };
            let top = MarginSet::of(entry.margins.top);
            if entry.hollow {
                empty += 1;
                brought = brought.join(top);
            }
            if extent.line == leading.0 && clear == crate::flex::Clear::None || extent.line == 0 && !floats {
                let set = leading.1.join(top);
                self.ws.run_block_margins[0] = Some((set.resolve(), set));
                if extent.line == 0 {
                    self.ws.run_block_clear = clear;
                }
                self.ws.run_end_blocks[0] = Some(entry.node);
                leading = (if entry.hollow { extent.line + 1 } else { NONE }, set);
            }
            let pending = if under.0.checked_add(1) == Some(extent.line) && clear == crate::flex::Clear::None { under.1 } else { MarginSet::ZERO };
            under = (extent.line, if entry.hollow { pending.join(top) } else { MarginSet::of(entry.margins.bottom) });
            if extent.line as usize == last && !cut {
                self.ws.run_block_margins[1] = Some((under.1.resolve(), under.1));
                self.ws.run_end_blocks[1] = Some(entry.node);
            }
        }
        // A block has its line to itself: as many such blocks as lines, and there is nothing else on them.
        if !floats && empty == count {
            self.ws.run_through = Some(brought);
        }
    }

    /// Where a run whose first line is a block goes, its top margin collapsing as a block child's would: with the
    /// margins pending before it (`active`), or with its container's top margin (`into_first`); trimmed by a
    /// block-start `margin-trim` (`trim`; Edge 158, WPT css-box `margin-trim/block-container-block-in-inline-001`).
    /// `None` when its first line is not a block.
    #[inline(never)]
    pub(super) fn run_collapsed_top(
        &mut self,
        committed: f64,
        active: MarginSet,
        into_first: bool,
        trim: bool,
    ) -> Option<f64> {
        let (margin, top) = self.ws.run_block_margins[0]?;
        let top = if trim { MarginSet::ZERO } else { top };
        let border_top = committed + if into_first { 0.0 } else { active.join(top).resolve() };
        // Clearance puts it below the floats it clears, its margins its own (CSS 2.1 §8.3.1, §9.5.2).
        if self
            .clearance_line(self.ws.run_block_clear)
            .is_some_and(|line| line - self.floats.y > border_top + 1e-9)
        {
            self.ws.run_block_margins[0] = None;
            return None;
        }
        Some(border_top - margin)
    }

    /// The lines of the run from `start` turned over, where the line-over side is the block end (`vertical-lr`,
    /// Chromium's `IsFlippedLinesWritingMode`): what was this far below a line's top is as far above its bottom.
    /// Baselines become distances from the block start, as Chromium keeps them
    /// (`BlockLayoutAlgorithm::PropagateBaselineFromLineBox`: the line's descent). A text run or an inline box on
    /// several lines keeps its lowest baseline on its first line and its highest on its last.
    #[inline(never)]
    fn flip_lines(&mut self, start: usize, lines: &mut inline::Lines) {
        let ws = &mut *self.ws;
        let run_lines = &ws.run_lines;
        let turn = |line: u32| -> Option<f64> {
            let [top, height, _] = *run_lines.get(line as usize)?;
            Some(2.0 * top + height)
        };
        let len = ws.inline_entries.len().min(ws.inline_extents.len());
        for index in start..len {
            let entry = ws.inline_entries[index];
            let extent = &mut ws.inline_extents[index];
            if !extent.placed {
                continue;
            }
            let (Some(first), Some(last)) = (turn(extent.first_line), turn(extent.line)) else {
                continue;
            };
            match entry.kind {
                InlineKind::Atomic | InlineKind::Block => {
                    extent.first = last - extent.first - entry.height;
                }
                _ => {
                    let (low, high) = (first - extent.low, last - extent.high);
                    extent.first = first - extent.first;
                    extent.low = low.min(high);
                    extent.high = low.max(high);
                }
            }
        }
        if let (Some(baseline), Some(turned)) = (lines.first_baseline, turn(0)) {
            lines.first_baseline = Some(turned - baseline);
        }
        let clamped = ws.run_clamp.1 as usize;
        if let (Some(baseline), Some(count)) = (lines.last_baseline, lines.count.checked_sub(1))
            && let Some(turned) = u32::try_from(count.min(clamped)).ok().and_then(turn)
        {
            lines.last_baseline = Some(turned - baseline);
        }
    }

    /// A text leaf's first and last baselines, from its content's start, as its lines' mode has them: a leaf set on its own
    /// (a flex container's text) is measured upright. `height` is that of all its lines, each as high as the others.
    pub(super) fn turned_baselines(&self, node: u32, baselines: (Option<f64>, Option<f64>), height: f64) -> (Option<f64>, Option<f64>) {
        let (Some(first), Some(last), true) = (baselines.0, baselines.1, self.frame.is_vertical()) else {
            return baselines;
        };
        let source = NodeId(self.source_of(node));
        let Some(InlineContent::Text { font, style, .. }) = self.measurer.as_deref().and_then(|measurer| measurer.inline_content(source)) else {
            return baselines;
        };
        let mode = LineMode::of(self.frame, style.orientation == crate::text::TextOrientation::Sideways);
        let area = crate::text::content_area(font, style);
        let within = first + mode.area(area).0 - area.0;
        // (The last line's top is as far from the first's as their baselines are.)
        let within = if mode.flipped { height - last + first - within } else { within };
        (Some(within), Some(last - first + within))
    }

    /// A text run's content area above and below its baseline (its font's ascent and descent, scaled).
    fn content_area(&self, node: u32) -> (f64, f64) {
        match self
            .measurer
            .as_deref()
            .and_then(|measurer| measurer.inline_content(NodeId(node)))
        {
            Some(InlineContent::Text { font, style, .. }) => crate::text::content_area(font, style),
            // A break's: its font's.
            Some(InlineContent::Break) => {
                self.ws
                    .inline_slot
                    .get(node as usize)
                    .map_or((0.0, 0.0), |&index| {
                        self.ws
                            .inline_entries
                            .get(index as usize)
                            .map_or((0.0, 0.0), |entry| entry.area)
                    })
            }
            _ => (0.0, 0.0),
        }
    }
}

/// The font a container's (or an inline box's) children align to, from its strut.
pub(crate) fn em_of(strut: Option<Strut>) -> Em {
    strut
        .filter(|strut| strut.metrics.is_some())
        .map_or(Em::default(), |strut| Em {
            size: strut.size,
            x_height: strut.x_height,
            ascent: strut.area.0,
            descent: strut.area.1,
            em_ascent: strut.em_ascent,
        })
}

/// A box in the run's container's coordinates, with its first baseline from its top.
#[derive(Clone, Copy, Debug)]
pub(super) struct Rect4 {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    baseline: f64,
    placed: bool,
}

impl Rect4 {
    fn at(x: f64, y: f64) -> Rect4 {
        Rect4 {
            x,
            y,
            width: 0.0,
            height: 0.0,
            baseline: f64::NAN,
            placed: false,
        }
    }

    fn union(self, other: Rect4) -> Rect4 {
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        let right = (self.x + self.width).max(other.x + other.width);
        let bottom = (self.y + self.height).max(other.y + other.height);
        Rect4 {
            x,
            y,
            width: right - x,
            height: bottom - y,
            baseline: if self.baseline.is_nan() {
                other.baseline + other.y - y
            } else {
                self.baseline + self.y - y
            },
            placed: true,
        }
    }
}

/// The containing block an inline box is for the absolute boxes in it (`Workspace::inline_block`): its record's children
/// and their count (its layout identity), and that block, physical, from its border box's corner.
#[derive(Clone, Copy, Debug)]
pub(crate) struct InlineBlock {
    pub children: u32,
    pub child_count: u32,
    pub rect: [f64; 4],
}

impl<S: LayoutSource> Pass<'_, '_, '_, S> {
    /// Keeps the containing block the inline box at entry `index` (its `record` just made, in the run laid out from
    /// `(left, top)`) is for the absolute boxes in it, for a host that reads it; none when no such box is in it.
    fn note_inline_block(
        &mut self,
        index: usize,
        record: u32,
        (left, top): (f64, f64),
        (inner_width, baselines): (Option<f64>, &[f64]),
    ) -> Result<(), PassError> {
        let BoxRecord { node, children, child_count, width, height, .. } = self.ws.records[record as usize];
        let style = self.own_style(node);
        let holds = style.contain & crate::flex::contain::HOLDS_ABSOLUTES != 0 || style.position != crate::flex::Position::Static;
        // (Whether a fixed box is below is not known: a box that would hold one is kept.)
        let any = style.contain & crate::flex::contain::HOLDS_FIXED != 0 || self.source.may_hold_absolutes(self.ws.source_of(node));
        if child_count == 0 || !holds || !any {
            return Ok(());
        }
        let Some((start, end)) = self.known_box_bounds(index, top, inner_width, baselines) else {
            return Ok(());
        };
        let rect = self.ws.inline_rects[index];
        // (One that ends before it starts, on a later line, has no width: Chromium 152, probed.)
        let block = (left + start.0 - rect.x, top + start.1 - rect.y, (end.0 - start.0).max(0.0), (end.1 - start.1).max(0.0));
        let size = if self.frame.is_vertical() { (height, width) } else { (width, height) };
        let rect = super::frame::physical_rect(block, self.frame, size).into();
        push(&mut self.ws.inline_blocks, InlineBlock { children, child_count, rect })
    }
}
