//! Inline formatting contexts (CSS 2.1 §9.4.2): a run of inline-level boxes laid out in line boxes.
//!
//! A block container lays each run of consecutive inline-level children in line boxes, as CSS's anonymous block boxes
//! do. A run's items are, in tree order: text runs (their words, as [`crate::text`] breaks them), inline boxes (their
//! content takes their place), atomic inlines (an `inline-block`, an `inline-flex`, measured content such as an image:
//! one unbreakable box), and forced breaks (`<br>`).
//!
//! - White space collapses across item boundaries: a collapsible space after another one takes no room, nor does one
//!   at the start or the end of a line. A text run whose `white-space` keeps spaces (`pre`, `pre-wrap`,
//!   `break-spaces`) gives them as kept spaces: they never collapse, indent a line at the run's start or after a
//!   forced break, and hang at the end of a line; one that keeps newlines makes each a forced break.
//! - Lines break at the opportunities of each text run (spaces, zero-width spaces, after a hyphen or a slash before a
//!   letter), before and after an atomic inline, and after a forced break; words of two runs with nothing between
//!   them are one word. Lines fill greedily; what is wider than the line overflows it on a line of its own.
//! - A text's last character kerns with the next text's first (the font's pair, in the first one's advance) when only
//!   inline box edges that take no room come between them and the next is set in the same font, size and spacing at
//!   the same place, as Edge 158 shapes such texts as one run.
//! - An inline box's start edge (its left margin, border and padding) and end edge (right) take room on the lines
//!   it starts and ends on, glued to the content after and before them (`box-decoration-break: slice`). End edges
//!   right after the space a line breaks at end that line, past its width if need be (as Edge 158).
//! - A line box is as tall as what it holds, on a common baseline: each text run's line box (its line height, the
//!   glyphs centered in it), each atomic inline's margin box (its baseline, or its bottom margin edge), the line box
//!   of an inline box's own font on the lines its edges are on, and the container's strut (its own font's line box)
//!   when it has one.
//! - `vertical-align` (CSS 2.1 §10.8.1) raises or lowers a box from its parent's baseline (`sub`, `super`,
//!   `text-top`, `text-bottom`, `middle`, lengths, percentages of its line height), its content with it, or puts it
//!   at the line box's top or bottom once the rest has set the line's height (`top`, `bottom`). A parent's x-height
//!   is half its font size (CSS's fallback when a font does not give one).
//! - The container's `text-align` places each line; justified lines but the last (and those a forced break ends)
//!   share their room among their collapsed spaces.
//! - Beside floats ([`Shape`]) a line is as wide as the room the floats leave over its height, and one whose first
//!   piece does not fit there goes down to where a float ends, until it fits or no float is beside it (CSS 2.1 §9.5).
//!
//! The same walk measures (the layout pass) and places (the display list), allocating nothing: each line is walked
//! once to measure it and once to place it.
#![forbid(unsafe_code)]

use crate::flex::{Clear, VerticalAlign};
use crate::text::{self, Font, LineMetrics, Segments, TextAlign, TextStyle, Words};

/// A line accepts another piece while it stays within this much of its width (rounding of sums).
const FIT_EPSILON: f64 = 1e-7;

/// The text item a line is in the middle of: Chromium's line breaker takes each text's part on a line at its width
/// rounded up to 1/64 px (`ShapeResult::SnappedWidth`), so what follows it starts that much further (as Edge 158 puts
/// an inline-block after a text). A text's words and the spaces between them are one item.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Snap {
    /// Its text's node, or `NO_ITEM` between items.
    node: u32,
    /// Its width so far on the line.
    width: f64,
}

/// No text item open.
const NO_ITEM: u32 = u32::MAX;

impl Snap {
    const NONE: Snap = Snap {
        node: NO_ITEM,
        width: 0.0,
    };

    /// The room the open item's rounding takes when it ends.
    fn gap(self) -> f64 {
        if self.node == NO_ITEM {
            0.0
        } else {
            text::ceil_unit(self.width) - self.width
        }
    }

    /// Before a piece `width` wide of the text `owner` (`None`: an edge, an atomic inline, a break): the room the
    /// item before it takes for its rounding when this piece is not of it; the piece then counts in its own.
    fn before(&mut self, owner: Option<u32>, width: f64) -> f64 {
        let gap = if owner == Some(self.node) {
            0.0
        } else {
            let gap = self.gap();
            *self = match owner {
                Some(node) => Snap { node, width: 0.0 },
                None => Snap::NONE,
            };
            gap
        };
        if owner.is_some() {
            self.width += width;
        }
        gap
    }
}

/// What an inline-level node is, for the line breaker.
#[derive(Clone, Copy)]
pub(crate) enum Item<'a> {
    /// A text run: its words in `font` with `style`.
    Text {
        font: &'a Font,
        text: &'a str,
        style: &'a TextStyle,
    },
    /// One unbreakable box: its margin box's size, its baseline from its margin box's top, and its own line height
    /// (what a percentage `vertical-align` refers to).
    Atomic {
        width: f64,
        height: f64,
        baseline: f64,
        line_height: f64,
    },
    /// A forced line break (`<br>`), with its own font's line box, which its line holds.
    Break { strut: Option<LineMetrics> },
    /// A block-level box inside an inline box (CSS 2.1 §9.2.1.1): a line of its own, as wide as the line, as tall as
    /// its margin box (no strut); its top and bottom margins, in that height, collapse with a block's on the line
    /// before; its first and last baselines from its margin box's top (NaN without: it has no line box).
    Block { width: f64, height: f64, margins: [f64; 2], baselines: [f64; 2] },
    /// An inline box: its children are items in its place, after its start edge (its left margin, border and padding)
    /// and before its end edge (right); `strut` is its own font's line box, which the lines its edges are on hold, and
    /// `em` that font, which its children align to (its parent's without one).
    Inline {
        start: f64,
        end: f64,
        strut: Option<LineMetrics>,
        em: Option<Em>,
    },
    /// Not on the line (out of flow, not displayed, empty).
    Skip,
}

/// The tree of a run, as the line breaker reads it.
pub(crate) trait Source {
    fn item(&self, node: u32) -> Item<'_>;
    /// An inline box's `unicode-bidi` when it opens something for the bidi algorithm, and whether it is right to left.
    fn embedding(&self, _node: u32) -> Option<(crate::text::UnicodeBidi, bool)> {
        None
    }
    fn first_child(&self, node: u32) -> Option<u32>;
    fn next_sibling(&self, node: u32) -> Option<u32>;
    fn parent(&self, node: u32) -> Option<u32>;
    /// An inline-level node's `vertical-align`.
    /// The floats a forced break's next line goes below (`br { clear: both }`).
    fn clear(&self, _node: u32) -> Clear {
        Clear::None
    }
    fn vertical_align(&self, _node: u32) -> VerticalAlign {
        VerticalAlign::Baseline
    }
    /// A text run's line box in its font: its height and where its baseline is. A vertical line's baseline is the
    /// central one (`flex/pass/inline_run.rs`, `LineMode`).
    fn text_metrics(&self, font: &Font, style: &TextStyle) -> LineMetrics {
        text::line_metrics(font, style)
    }
}

/// A font as an inline box's children align to it: its size, its x-height and its content area (ascent above the
/// baseline, descent below).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Em {
    pub size: f64,
    pub x_height: f64,
    pub ascent: f64,
    pub descent: f64,
}

/// What a piece's baseline is relative to.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Anchor {
    /// The line's baseline.
    Line,
    /// A subtree aligned to the line box's top, its root's baseline this far below its root's own top; and its root
    /// (the node `vertical-align: top` is on).
    Top(f64, u32),
    /// A subtree aligned to the line box's bottom, its root's baseline this far above its root's own bottom; and its
    /// root.
    Bottom(f64, u32),
}

/// Where a piece's baseline is: `shift` above its anchor's.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    shift: f64,
    anchor: Anchor,
}

impl Place {
    const LINE: Place = Place {
        shift: 0.0,
        anchor: Anchor::Line,
    };
}

/// Inside an inline box (or the container): where its baseline is, and the font its children align to.
#[derive(Clone, Copy, Debug)]
struct Context {
    place: Place,
    em: Em,
}

/// Where the box `node`, whose extent above and below its baseline is `ascent` and `descent`, and whose line height
/// is `line_height`, goes with `align` in `parent`.
fn align(
    parent: Context,
    node: u32,
    align: VerticalAlign,
    ascent: f64,
    descent: f64,
    line_height: f64,
) -> Place {
    let finite = |value: f64| if value.is_finite() { value } else { 0.0 };
    let (ascent, descent) = (finite(ascent), finite(descent));
    let em = parent.em;
    // Blink's: a fifth (sub) or a third (super) of the parent's font size, and a pixel, in its layout unit (the size
    // rounded to 1/64 px, divided and truncated: `ComputedFontSizeAsFixed() / 5 + 1`). Edge 158 drops a sub at 64 px
    // by 13.796875 (WPT CSS2 `text-decoration-va-sub-super-001`).
    let fraction = |divisor: f64| {
        let size = (em.size as f32 * 64.0).round();
        if size.is_finite() { (f64::from(size) / divisor).trunc() / 64.0 + 1.0 } else { 0.0 }
    };
    let raise = match align {
        VerticalAlign::Baseline => 0.0,
        VerticalAlign::Sub => -fraction(5.0),
        VerticalAlign::Super => fraction(3.0),
        VerticalAlign::TextTop => em.ascent - ascent,
        VerticalAlign::TextBottom => descent - em.descent,
        // Its middle at the parent's baseline plus half its x-height.
        VerticalAlign::Middle => em.x_height / 2.0 - (ascent - descent) / 2.0,
        // Within Chromium's layout unit, which saturates there (`LAYOUT_UNIT_MAX`).
        VerticalAlign::Length(length) => length.clamp(-crate::flex::LAYOUT_UNIT_MAX, crate::flex::LAYOUT_UNIT_MAX),
        VerticalAlign::Percent(percent) => {
            (percent / 100.0 * line_height).clamp(-crate::flex::LAYOUT_UNIT_MAX, crate::flex::LAYOUT_UNIT_MAX)
        }
        VerticalAlign::Top => {
            return Place {
                shift: 0.0,
                anchor: Anchor::Top(ascent, node),
            };
        }
        VerticalAlign::Bottom => {
            return Place {
                shift: 0.0,
                anchor: Anchor::Bottom(descent, node),
            };
        }
    };
    Place {
        shift: parent.place.shift + raise,
        anchor: parent.place.anchor,
    }
}

/// A line box being placed: its top, baseline and bottom (from the run's top), and the subtrees aligned to its top or
/// bottom that reach past their root's own box (`Breaker::aligned_subtrees`).
#[derive(Clone, Copy)]
struct LineBox<'l> {
    top: f64,
    baseline: f64,
    bottom: f64,
    aligned: &'l [Aligned],
    /// Where its tab stops are counted from: its start, its indent not in it.
    start: f64,
}

/// White space on a line waiting for what follows it: its width, its text (the first one's), and how much of it is kept
/// at the line's end (up to its last space that does not collapse).
#[derive(Clone, Copy)]
struct Pending {
    width: f64,
    node: u32,
    kept: f64,
}

/// A subtree aligned to its line's top or bottom, on a line: its root, and how far above and below its root's
/// baseline it reaches there.
#[derive(Clone, Copy, Debug)]
struct Aligned {
    root: u32,
    /// Aligned to the line's top (else to its bottom).
    top: bool,
    above: f64,
    below: f64,
}

impl LineBox<'_> {
    /// Where a piece placed at `place` has its baseline: a subtree aligned to the line's top has its highest piece's
    /// top there, one aligned to its bottom its lowest piece's bottom.
    fn baseline_of(self, place: Place) -> f64 {
        let reach = |root: u32| self.aligned.iter().find(|aligned| aligned.root == root);
        match place.anchor {
            Anchor::Line => self.baseline - place.shift,
            Anchor::Top(ascent, root) => {
                self.top + reach(root).map_or(ascent, |aligned| aligned.above) - place.shift
            }
            Anchor::Bottom(descent, root) => {
                self.bottom - reach(root).map_or(descent, |aligned| aligned.below) - place.shift
            }
        }
    }
}

/// A run: the children of `container` from `first` up to `end` (exclusive; `None` is its last child).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Run {
    pub container: u32,
    pub first: u32,
    pub end: Option<u32>,
}

/// Where the line breaker puts things.
pub(crate) trait Sink {
    /// A word of a text run: its glyphs start at `x` on the line, on `baseline` (from the run's top).
    fn word(&mut self, _node: u32, _text: &str, _x: f64, _width: f64, _baseline: f64) {}
    /// White space of a text run the line keeps, `width` wide from `x`, on `baseline` (the piece's before it, the line's
    /// first): the painter's text run covers it, so a decoration is drawn under it as Edge draws it (an underline under
    /// a code line's indent and between its tokens). Not given in a line the bidi algorithm reorders.
    fn space(&mut self, _node: u32, _x: f64, _width: f64, _baseline: f64) {}
    /// Kept white space that ends a line, as `space`: the boxes it is in reach past it, though it may hang.
    fn hang(&mut self, node: u32, x: f64, width: f64, baseline: f64) {
        self.space(node, x, width, baseline);
    }
    /// The hyphen drawn after a soft one the line breaks at, in its text.
    fn hyphen(&mut self, node: u32, x: f64, width: f64, baseline: f64) {
        self.hang(node, x, width, baseline);
    }
    /// An atomic inline's margin box, its top-left corner at (`x`, `top`).
    fn atomic(&mut self, _node: u32, _x: f64, _top: f64) {}

    /// A block inside an inline box, on its own line at `top`.
    fn block(&mut self, _node: u32, _x: f64, _top: f64) {}
    /// An inline box starts: its start edge (from its left margin edge) at `x`, on `baseline`.
    fn open(&mut self, _node: u32, _x: f64, _baseline: f64) {}
    /// An inline box ends: its end edge (from its right padding edge) at `x`, on `baseline`.
    fn close(&mut self, _node: u32, _x: f64, _baseline: f64) {}
    /// A forced break (`<br>`) ends its line at `x`, after what the line holds, on `baseline`.
    fn line_break(&mut self, _node: u32, _x: f64, _baseline: f64) {}
    /// A line box: its top, height and baseline (from the run's top).
    fn line(&mut self, _top: f64, _height: f64, _baseline: f64) {}
    /// An atomic inline `width` wide (what the line breaker calls; the bidi sink reorders by the width).
    fn atomic_sized(&mut self, node: u32, x: f64, top: f64, _width: f64) {
        self.atomic(node, x, top);
    }
    /// An inline box's start edge, `width` wide.
    fn open_sized(&mut self, node: u32, x: f64, baseline: f64, _width: f64) {
        self.open(node, x, baseline);
    }
    /// An inline box's end edge, `width` wide.
    fn close_sized(&mut self, node: u32, x: f64, baseline: f64, _width: f64) {
        self.close(node, x, baseline);
    }
}

/// A piece a [`BidiSink`] holds until its line ends.
#[derive(Clone, Debug)]
enum Held {
    Word { node: u32, text: String, x: f64, width: f64, baseline: f64 },
    Atomic { node: u32, x: f64, top: f64, width: f64 },
    Open { node: u32, x: f64, baseline: f64, width: f64 },
    Close { node: u32, x: f64, baseline: f64, width: f64 },
    Break { node: u32, x: f64, baseline: f64 },
}

/// A word at a right-to-left level as it is painted, left to right: its clusters (a character and the marks, joiners and
/// selectors that hold to it) in reverse order, each cluster's own order kept, and the characters with a mirrored glyph
/// (UAX #9 rule L4: brackets, guillemets) swapped for their mirror. HarfBuzz hands a right-to-left run's glyphs in this
/// visual order (Chromium's `ShapeResult`); the core places a word's characters left to right, so it is given them so
/// (`صحيفة`, its contextual forms from the compiler, reads right to left as Edge 158 draws it).
fn visual_word(text: &str) -> String {
    let mut clusters: Vec<&str> = Vec::new();
    let mut start = 0;
    let mut last: Option<char> = None;
    for (index, c) in text.char_indices() {
        if index > 0 && !holds_to_previous(c) && last != Some('\u{200D}') {
            clusters.push(&text[start..index]);
            start = index;
        }
        last = Some(c);
    }
    clusters.push(&text[start..]);
    clusters.iter().rev().flat_map(|cluster| cluster.chars()).map(mirrored).collect()
}

/// A character that belongs to the cluster of the one before it: a combining mark (Latin, Hebrew, Arabic, Syriac,
/// diacritics for symbols), a joiner, a variation selector.
pub(crate) fn holds_to_previous(c: char) -> bool {
    matches!(c as u32,
        0x0300..=0x036F
            | 0x0483..=0x0489
            | 0x0591..=0x05BD
            | 0x05BF
            | 0x05C1..=0x05C2
            | 0x05C4..=0x05C5
            | 0x05C7
            | 0x0610..=0x061A
            | 0x064B..=0x065F
            | 0x0670
            | 0x06D6..=0x06DC
            | 0x06DF..=0x06E4
            | 0x06E7..=0x06E8
            | 0x06EA..=0x06ED
            | 0x0711
            | 0x0730..=0x074A
            | 0x08CA..=0x08E1
            | 0x08E3..=0x08FF
            | 0x1AB0..=0x1AFF
            | 0x1DC0..=0x1DFF
            | 0x200C..=0x200D
            | 0x20D0..=0x20FF
            | 0xFE00..=0xFE0F
            | 0xFE20..=0xFE2F
            | 0xE0100..=0xE01EF)
}

/// The mirror of a bidi-mirrored character (BidiMirroring.txt's common pairs), the character itself otherwise.
pub(crate) fn mirrored(c: char) -> char {
    match c {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '{' => '}',
        '}' => '{',
        '<' => '>',
        '>' => '<',
        '«' => '»',
        '»' => '«',
        '‹' => '›',
        '›' => '‹',
        _ => c,
    }
}

/// A line's unit for the bidi algorithm: a word or an atomic inline, the white space between two pieces (`piece`
/// `None`), or the place of an inline box with nothing in it on the line (`piece` `None`, `empty` set).
#[derive(Clone, Copy, Debug)]
struct Unit {
    piece: Option<usize>,
    /// Where it is in the line's logical order: `2 i + 1` for the held piece `i`, `2 i` before it (between the pieces
    /// `i - 1` and `i`; 0 before the first), `2 n` at the end of a line of `n` pieces.
    at: usize,
    /// How far the line breaker advanced over it.
    width: f64,
    class: crate::bidi::Class,
    /// Its explicit embedding level.
    level: u8,
    empty: bool,
    /// Of a word, the bytes of its text it holds: a character before the levels are resolved, then a run of them at one
    /// level (`None`: the whole piece).
    range: Option<(usize, usize)>,
    /// How many isolates it is in (`bidi::resolve_isolated`).
    isolates: u8,
}

/// An inline box on a line: the held pieces of its start and end edges, `None` when it starts on a line before or ends
/// on a line after.
#[derive(Clone, Copy, Debug)]
struct BoxOnLine {
    open: Option<usize>,
    close: Option<usize>,
}

/// A sink that holds each line's pieces and gives them to `inner` in the order the bidi algorithm puts them
/// (`crate::bidi`), in the line's frame: a right-to-left paragraph (`paragraph` 1) is laid out left to right and its
/// frame mirrors it, so its lines are given in the reverse of their visual order. As in Chromium
/// (`NGInlineLayoutAlgorithm::BidiReorder`, `NGInlineLayoutStateStack::UpdateAfterReorder`), the line's content is
/// reordered and each inline box is rebuilt around its own: its start edge before the first of its pieces, its end
/// edge after the last, in the frame (Edge 158 keeps `<span>abc</span> <span>def</span>` left to right in an `rtl`
/// block with each span's borders around its word, and puts a period after Latin text on its left). An inline box with
/// nothing on the line takes the place of what follows it. The embeddings, overrides and isolates the text opens go on
/// from line to line.
struct BidiSink<'a> {
    inner: &'a mut dyn Sink,
    paragraph: u8,
    held: Vec<Held>,
    embeddings: crate::bidi::Embeddings,
    /// Each inline box's embedding (`Source::embedding`).
    embedding: &'a dyn Fn(u32) -> Option<(crate::text::UnicodeBidi, bool)>,
    /// How wide a part of a text node's word is set alone (a run of one level of a word the bidi algorithm cuts).
    measure: &'a dyn Fn(u32, &str) -> f64,
    /// The line's pieces could not be held (no memory): they are given as they come until the line ends.
    passing: bool,
}

/// The most characters of a line's words resolved one by one (`BidiSink`): past it the line's words are units again,
/// each of the class of its first strong character. A unit costs about 150 bytes while the line is reordered, twice an
/// image (layout and painting): a word of ten million characters took 1.8 GB so. A line of text a person reads holds
/// a few hundred characters.
pub(crate) const CHARACTER_UNITS: usize = 16_384;

/// What is left of a word `total` wide for its last run once the runs before it took `used`: never less than nothing
/// (the runs are measured alone, the word with its kerning: a pair kerned in across two runs can leave less than none).
fn rest_width(total: f64, used: f64) -> f64 {
    (total - used).max(0.0)
}

#[cfg(test)]
thread_local! {
    /// A test's refusal of memory: the reservation of this rank from now (1 the next one) on this thread fails as if
    /// the memory were not there; 0 for none.
    pub(crate) static REFUSE_AT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Whether a test refuses the memory a held piece asks for (`REFUSE_AT`): never outside the tests.
#[inline]
fn refused() -> bool {
    #[cfg(test)]
    {
        REFUSE_AT.with(|at| match at.get() {
            0 => false,
            rank => {
                at.set(rank - 1);
                rank == 1
            }
        })
    }
    #[cfg(not(test))]
    {
        false
    }
}

/// A vector with room for `count` items, or `None` when the memory is not there (the line is then given as laid out).
pub(crate) fn with_room<T>(count: usize) -> Option<Vec<T>> {
    let mut vector = Vec::new();
    vector.try_reserve_exact(count).ok()?;
    Some(vector)
}

/// The smallest and the largest of `values` over ranges of them, in the logarithm of their count (a line's inline
/// boxes each ask for the places of the units they hold: a walk of every unit for every box cost their product).
struct Extremes {
    count: usize,
    /// A binary tree in an array: the leaves from `count`, each node the (least, greatest) of its two children.
    nodes: Vec<(usize, usize)>,
}

impl Extremes {
    fn of(values: &[usize]) -> Option<Extremes> {
        let count = values.len();
        let mut nodes = with_room(2 * count)?;
        nodes.resize(2 * count, (usize::MAX, 0));
        for (at, &value) in values.iter().enumerate() {
            nodes[count + at] = (value, value);
        }
        for at in (1..count).rev() {
            let (left, right) = (nodes[2 * at], nodes[2 * at + 1]);
            nodes[at] = (left.0.min(right.0), left.1.max(right.1));
        }
        Some(Extremes { count, nodes })
    }

    /// The least and the greatest of the values `from..to` (`(usize::MAX, 0)` for none).
    fn over(&self, from: usize, to: usize) -> (usize, usize) {
        let (mut low, mut high) = (usize::MAX, 0);
        let (mut left, mut right) = (from + self.count, to + self.count);
        while left < right {
            if left % 2 == 1 {
                (low, high) = (low.min(self.nodes[left].0), high.max(self.nodes[left].1));
                left += 1;
            }
            if right % 2 == 1 {
                right -= 1;
                (low, high) = (low.min(self.nodes[right].0), high.max(self.nodes[right].1));
            }
            (left, right) = (left / 2, right / 2);
        }
        (low, high)
    }
}

impl BidiSink<'_> {
    /// Holds a piece of the line. Without the memory for it, what is held is given as it was laid out, and the rest of
    /// the line as it comes (`passing`).
    fn hold(&mut self, piece: Held) {
        if self.passing || refused() || self.held.try_reserve(1).is_err() {
            return self.pass(|inner| give_to(inner, &piece));
        }
        self.held.push(piece);
    }

    /// Gives what is held as it was laid out, then what `give` gives, and the rest of the line unreordered.
    fn pass(&mut self, give: impl FnOnce(&mut dyn Sink)) {
        let held = std::mem::take(&mut self.held);
        for piece in &held {
            self.give(piece);
        }
        self.passing = true;
        give(&mut *self.inner);
    }

    /// Gives the line held, reordered; as it was laid out when the memory to reorder it is not there.
    fn flush(&mut self) {
        let held = std::mem::take(&mut self.held);
        if self.reorder(&held).is_none() {
            for piece in &held {
                self.give(piece);
            }
        }
    }

    /// Reorders `held` and gives it to `inner`; `None`, nothing given, when a vector could not be allocated.
    #[inline(never)]
    fn reorder(&mut self, held: &[Held]) -> Option<()> {
        use crate::bidi::{self, Class};
        // The inline boxes on the line, each start edge with its end edge.
        let edges = held.iter().filter(|piece| matches!(piece, Held::Open { .. } | Held::Close { .. })).count();
        let mut boxes: Vec<BoxOnLine> = with_room(edges)?;
        let mut open: Vec<(u32, usize)> = with_room(edges)?;
        for (index, piece) in held.iter().enumerate() {
            match *piece {
                Held::Open { node, .. } => {
                    open.push((node, boxes.len()));
                    boxes.push(BoxOnLine { open: Some(index), close: None });
                }
                Held::Close { node, .. } => match open.last() {
                    Some(&(opened, at)) if opened == node => {
                        open.pop();
                        boxes[at].close = Some(index);
                    }
                    _ => boxes.push(BoxOnLine { open: None, close: Some(index) }),
                },
                _ => {}
            }
        }
        // The units, in logical order: the gap between two pieces is white space when it is wider than a layout unit,
        // else what the line breaker rounded the piece before up by (or kerned it in by), which goes with it.
        // Character by character while the line's words hold few enough (`CHARACTER_UNITS`), word by word past it.
        let mut characters = 0usize;
        for piece in held {
            if let Held::Word { text, .. } = piece {
                characters = characters.saturating_add(text.chars().take(CHARACTER_UNITS + 1 - characters).count());
                if characters > CHARACTER_UNITS {
                    break;
                }
            }
        }
        let by_character = characters <= CHARACTER_UNITS;
        let room = held.len().checked_mul(3)?.checked_add(if by_character { characters } else { 0 })?;
        let mut units: Vec<Unit> = with_room(room)?;
        let mut end: Option<f64> = None;
        for (index, piece) in held.iter().enumerate() {
            let (x, width) = match *piece {
                Held::Word { x, width, .. }
                | Held::Atomic { x, width, .. }
                | Held::Open { x, width, .. }
                | Held::Close { x, width, .. } => (x, width),
                Held::Break { .. } => continue,
            };
            if let Some(end) = end {
                let gap = x - end;
                if gap > crate::text::UNIT + 1e-9 {
                    let (level, over) = self.embeddings.here(self.paragraph);
                    let class = over.unwrap_or(Class::N);
                    units.push(Unit {
                        piece: None,
                        at: 2 * index,
                        width: gap,
                        class,
                        level,
                        empty: false,
                        range: None,
                        isolates: self.embeddings.isolates(),
                    });
                } else if let Some(last) = units.last_mut() {
                    last.width = (last.width + gap).max(0.0);
                }
            }
            end = Some(x + width);
            // An inline box's edges open and close what its `unicode-bidi` says, around what it holds.
            match *piece {
                Held::Open { node, .. } => {
                    if let Some((bidi, rtl)) = (self.embedding)(node) {
                        self.embeddings.open_box(bidi, rtl, self.paragraph);
                    }
                }
                Held::Close { node, .. } => {
                    if let Some((bidi, _)) = (self.embedding)(node) {
                        self.embeddings.close_box(bidi, self.paragraph);
                    }
                }
                _ => {}
            }
            let (class, level) = match piece {
                // A word: a unit a character, each of its own class (the override's in one), the word's width on its
                // last (where what the line breaker rounded goes too).
                Held::Word { text, .. } if by_character && !text.is_empty() => {
                    // The isolates the boxes around it opened (one its own text opens is taken as an embedding).
                    let isolates = self.embeddings.isolates();
                    let (level, over) = self.embeddings.word(text, self.paragraph);
                    let last = text.char_indices().next_back().map_or(0, |(at, _)| at);
                    for (at, c) in text.char_indices() {
                        units.push(Unit {
                            piece: Some(index),
                            at: 2 * index + 1,
                            width: if at == last { width } else { 0.0 },
                            class: over.unwrap_or_else(|| bidi::char_class(c)),
                            level,
                            empty: false,
                            range: Some((at, at + c.len_utf8())),
                            isolates,
                        });
                    }
                    continue;
                }
                // A word as one unit (a line past `CHARACTER_UNITS`, an empty word): its first strong character's class.
                Held::Word { text, .. } => {
                    let (level, over) = self.embeddings.word(text, self.paragraph);
                    (over.unwrap_or_else(|| bidi::text_class(text)), level)
                }
                Held::Atomic { .. } => {
                    let (level, over) = self.embeddings.here(self.paragraph);
                    (over.unwrap_or(Class::N), level)
                }
                _ => continue,
            };
            let isolates = self.embeddings.isolates();
            units.push(Unit { piece: Some(index), at: 2 * index + 1, width, class, level, empty: false, range: None, isolates });
        }
        // Each box with nothing on the line holds an empty unit, before its end edge (or at the line's end); inner
        // boxes first, as an outer box holds what they hold.
        // A box holds nothing when no unit is between its edges (the units are in the order of their places: a range
        // found by bisection, no box walks them). An empty box around another empty one gets its own empty unit too,
        // next to the inner one's: the edges come out in the same order at the same places.
        let placed = units.len();
        for line_box in &boxes {
            let from = line_box.open.map_or(0, |open| units[..placed].partition_point(|unit| unit.at <= 2 * open + 1));
            let to = line_box.close.map_or(placed, |close| units[..placed].partition_point(|unit| unit.at < 2 * close + 1));
            if from >= to {
                // Before its end edge, which may be the line's first piece (a box closed at a line's start: place 0).
                let at = line_box.close.map_or(2 * held.len(), |close| 2 * close);
                units.push(Unit {
                    piece: None,
                    at,
                    width: 0.0,
                    class: Class::N,
                    level: 0,
                    empty: true,
                    range: None,
                    isolates: 0,
                });
            }
        }
        // The empty units into their places among the others (after a unit at the same place), without a sort that
        // allocates: both are in order.
        if units.len() > placed {
            units[placed..].sort_unstable_by_key(|unit| unit.at);
            let mut merged: Vec<Unit> = with_room(units.len())?;
            let (mut unit, mut empty) = (0, placed);
            while unit < placed || empty < units.len() {
                if empty == units.len() || (unit < placed && units[unit].at <= units[empty].at) {
                    merged.push(units[unit]);
                    unit += 1;
                } else {
                    merged.push(units[empty]);
                    empty += 1;
                }
            }
            units = merged;
        }
        // An empty box is at the embedding level of what is before it.
        let mut before = (self.paragraph, 0);
        for unit in &mut units {
            if unit.empty {
                (unit.level, unit.isolates) = before;
            } else {
                before = (unit.level, unit.isolates);
            }
        }
        let reorders = self.paragraph % 2 == 1
            || units
                .iter()
                .any(|unit| unit.level != self.paragraph || matches!(unit.class, Class::R | Class::Al | Class::An));
        // The levels, character by character: resolved, or the embedding levels where nothing reorders.
        let mut levels: Vec<u8> = with_room(units.len())?;
        levels.extend(units.iter().map(|unit| unit.level));
        if reorders && !units.is_empty() {
            let mut classes: Vec<Class> = with_room(units.len())?;
            classes.extend(units.iter().map(|unit| unit.class));
            let mut embedding: Vec<u8> = with_room(units.len())?;
            embedding.extend(units.iter().map(|unit| unit.level));
            let mut isolates: Vec<u8> = with_room(units.len())?;
            isolates.extend(units.iter().map(|unit| unit.isolates));
            if !bidi::resolve_isolated(&classes, &embedding, &isolates, self.paragraph, &mut levels) {
                return None;
            }
            // An empty box takes the level of what follows it (the paragraph's at the line's end).
            let mut next = self.paragraph;
            for (unit, level) in units.iter().zip(levels.iter_mut()).rev() {
                if unit.empty {
                    *level = next;
                } else {
                    next = *level;
                }
            }
        }
        // A word's characters at one level make one run: Edge 158 reverses only the Hebrew of `abc אבגdef` and puts
        // the ° of `٢٨°` left of its Arabic-Indic digits, each run its own glyphs.
        let mut runs: Vec<Unit> = with_room(units.len())?;
        let mut run_levels: Vec<u8> = with_room(units.len())?;
        for (unit, &level) in units.iter().zip(&levels) {
            if let (Some(last), Some(&last_level)) = (runs.last_mut(), run_levels.last())
                && last.piece.is_some()
                && last.piece == unit.piece
                && last_level == level
                && let (Some((start, _)), Some((_, end))) = (last.range, unit.range)
            {
                last.range = Some((start, end));
                last.width += unit.width;
                continue;
            }
            runs.push(*unit);
            run_levels.push(level);
        }
        // A word cut into runs: each but its last as wide as it is set alone, the last what is left of the word.
        let mut split = false;
        let mut first_run = 0;
        while first_run < runs.len() {
            let piece = runs[first_run].piece;
            let mut end = first_run + 1;
            while end < runs.len() && piece.is_some() && runs[end].piece == piece && runs[end].range.is_some() {
                end += 1;
            }
            if end - first_run > 1
                && let Some(Held::Word { node, text, .. }) = piece.map(|piece| &held[piece])
            {
                split = true;
                let total: f64 = runs[first_run..end].iter().map(|run| run.width).sum();
                let mut used = 0.0;
                for run in &mut runs[first_run..end - 1] {
                    let (from, to) = run.range.unwrap_or((0, 0));
                    run.width = (self.measure)(*node, &text[from..to]);
                    used += run.width;
                }
                runs[end - 1].width = rest_width(total, used);
            }
            first_run = end;
        }
        drop(units);
        let mut order: Vec<usize> = with_room(runs.len())?;
        if reorders && !runs.is_empty() {
            bidi::visual_order(&run_levels, &mut order);
            if self.paragraph % 2 == 1 {
                order.reverse();
            }
        }
        // A line the algorithm leaves in its order, its words whole, is given as it was laid out; a word at an odd
        // (right-to-left) level in visual order (`visual_word`).
        if !split && order.iter().enumerate().all(|(at, &unit)| at == unit) {
            let mut right_to_left: Vec<bool> = with_room(held.len())?;
            right_to_left.resize(held.len(), false);
            for (run, &level) in runs.iter().zip(&run_levels) {
                if let Some(piece) = run.piece {
                    right_to_left[piece] = level % 2 == 1;
                }
            }
            for (index, piece) in held.iter().enumerate() {
                match piece {
                    Held::Word { node, text, x, width, baseline } if right_to_left[index] => {
                        self.inner.word(*node, &visual_word(text), *x, *width, *baseline)
                    }
                    piece => self.give(piece),
                }
            }
            return Some(());
        }
        let units = runs;
        // Each box's first and last places in the new order; boxes in logical order are outer before inner.
        // The units a box holds are a range of them (they are in the order of their places on the line): its first and
        // last places are the least and the greatest of that range's.
        let mut place_of: Vec<usize> = with_room(units.len())?;
        place_of.resize(units.len(), 0);
        for (place, &unit) in order.iter().enumerate() {
            place_of[unit] = place;
        }
        let extremes = Extremes::of(&place_of)?;
        let mut first: Vec<usize> = with_room(boxes.len())?;
        let mut last: Vec<usize> = with_room(boxes.len())?;
        for line_box in &boxes {
            let from = line_box.open.map_or(0, |open| units.partition_point(|unit| unit.at <= 2 * open + 1));
            let to = line_box.close.map_or(units.len(), |close| units.partition_point(|unit| unit.at < 2 * close + 1));
            let (low, high) = if from < to { extremes.over(from, to) } else { (usize::MAX, 0) };
            first.push(low);
            last.push(high);
        }
        let mut by_start: Vec<usize> = with_room(boxes.len())?;
        by_start.extend(0..boxes.len());
        // Outer boxes first: the one that starts earlier, or ends later.
        by_start.sort_unstable_by_key(|&index| {
            let line_box = boxes[index];
            (line_box.open.map_or(0, |open| open + 1), std::cmp::Reverse(line_box.close.unwrap_or(usize::MAX)))
        });
        let start = held
            .iter()
            .find_map(|piece| match *piece {
                Held::Word { x, .. } | Held::Atomic { x, .. } | Held::Open { x, .. } | Held::Close { x, .. } => Some(x),
                Held::Break { .. } => None,
            })
            .unwrap_or(0.0);
        // The boxes by the place they start at (outer first) and by the place they end at (inner first): each is
        // reached once as the places go by.
        let mut opening: Vec<usize> = with_room(boxes.len())?;
        opening.extend(by_start.iter().copied().filter(|&index| first[index] != usize::MAX));
        let mut rank: Vec<usize> = with_room(boxes.len())?;
        rank.resize(boxes.len(), 0);
        for (place, &index) in by_start.iter().enumerate() {
            rank[index] = place;
        }
        opening.sort_unstable_by_key(|&index| (first[index], rank[index]));
        let mut closing: Vec<usize> = with_room(boxes.len())?;
        closing.extend(by_start.iter().rev().copied().filter(|&index| first[index] != usize::MAX));
        closing.sort_unstable_by_key(|&index| (last[index], std::cmp::Reverse(rank[index])));
        let (mut next_opening, mut next_closing) = (0, 0);
        let mut cursor = start;
        for (place, &unit) in order.iter().enumerate() {
            while next_opening < opening.len() && first[opening[next_opening]] == place {
                let index = opening[next_opening];
                next_opening += 1;
                if let Some(open) = boxes[index].open
                    && let Held::Open { node, baseline, width, .. } = held[open]
                {
                    self.inner.open_sized(node, cursor, baseline, width);
                    cursor += width;
                }
            }
            match units[unit].piece.map(|piece| &held[piece]) {
                Some(Held::Word { node, text, width, baseline, .. }) => {
                    // A run of the word, or the whole word (as wide as the line breaker set it).
                    let (from, to) = units[unit].range.unwrap_or((0, text.len()));
                    let run_width = if (from, to) == (0, text.len()) { *width } else { units[unit].width };
                    if run_levels[unit] % 2 == 1 {
                        self.inner.word(*node, &visual_word(&text[from..to]), cursor, run_width, *baseline);
                    } else {
                        self.inner.word(*node, &text[from..to], cursor, run_width, *baseline);
                    }
                }
                Some(Held::Atomic { node, top, width, .. }) => self.inner.atomic_sized(*node, cursor, *top, *width),
                _ => {}
            }
            cursor += units[unit].width;
            // Inner boxes first.
            while next_closing < closing.len() && last[closing[next_closing]] == place {
                let index = closing[next_closing];
                next_closing += 1;
                if let Some(close) = boxes[index].close
                    && let Held::Close { node, baseline, width, .. } = held[close]
                {
                    self.inner.close_sized(node, cursor, baseline, width);
                    cursor += width;
                }
            }
        }
        for piece in held {
            if let Held::Break { node, x, baseline } = *piece {
                self.inner.line_break(node, x, baseline);
            }
        }
        Some(())
    }

    /// Gives a piece to `inner` where the line breaker put it.
    fn give(&mut self, piece: &Held) {
        give_to(self.inner, piece);
    }
}

/// Gives a piece to `inner` where the line breaker put it.
fn give_to(inner: &mut dyn Sink, piece: &Held) {
    {
        match *piece {
            Held::Word { node, ref text, x, width, baseline } => inner.word(node, text, x, width, baseline),
            Held::Atomic { node, x, top, width } => inner.atomic_sized(node, x, top, width),
            Held::Open { node, x, baseline, width } => inner.open_sized(node, x, baseline, width),
            Held::Close { node, x, baseline, width } => inner.close_sized(node, x, baseline, width),
            Held::Break { node, x, baseline } => inner.line_break(node, x, baseline),
        }
    }
}

impl Sink for BidiSink<'_> {
    fn word(&mut self, node: u32, text: &str, x: f64, width: f64, baseline: f64) {
        let mut held = String::new();
        if held.try_reserve_exact(text.len()).is_err() {
            return self.pass(|inner| inner.word(node, text, x, width, baseline));
        }
        held.push_str(text);
        self.hold(Held::Word { node, text: held, x, width, baseline });
    }

    fn atomic(&mut self, node: u32, x: f64, top: f64) {
        self.atomic_sized(node, x, top, 0.0);
    }

    fn atomic_sized(&mut self, node: u32, x: f64, top: f64, width: f64) {
        self.hold(Held::Atomic { node, x, top, width });
    }

    fn block(&mut self, node: u32, x: f64, top: f64) {
        self.flush();
        // A block ends the paragraph, and what it opened.
        self.embeddings = crate::bidi::Embeddings::default();
        self.inner.block(node, x, top);
    }

    fn open(&mut self, node: u32, x: f64, baseline: f64) {
        self.open_sized(node, x, baseline, 0.0);
    }

    fn open_sized(&mut self, node: u32, x: f64, baseline: f64, width: f64) {
        self.hold(Held::Open { node, x, baseline, width });
    }

    fn close(&mut self, node: u32, x: f64, baseline: f64) {
        self.close_sized(node, x, baseline, 0.0);
    }

    fn close_sized(&mut self, node: u32, x: f64, baseline: f64, width: f64) {
        self.hold(Held::Close { node, x, baseline, width });
    }

    fn line_break(&mut self, node: u32, x: f64, baseline: f64) {
        self.hold(Held::Break { node, x, baseline });
    }

    fn line(&mut self, top: f64, height: f64, baseline: f64) {
        self.flush();
        self.passing = false;
        self.inner.line(top, height, baseline);
    }
}

/// What laying a run out gave.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Lines {
    pub height: f64,
    /// The first line's baseline, from the run's top; `None` without a line.
    pub first_baseline: Option<f64>,
    /// The last line's baseline, from the run's top; `None` without a line.
    pub last_baseline: Option<f64>,
    /// The last line's bottom, from the run's top: above `height` when a clearing break ends the run.
    pub last_bottom: f64,
    pub count: usize,
    /// The widest line's content.
    pub widest: f64,
}

/// The painter's last visible line, before bidi reordering or column shifts.
/// Trim only the words emitted to the painter, at the same cluster boundaries
/// used when breaking a long word. The marker shares the final text run.
struct EllipsizedLine<'a> {
    source: &'a dyn Source,
    sink: &'a mut dyn Sink,
    run: Run,
    edge: f64,
    spare: f64,
    end: f64,
    owner: Option<u32>,
    trimmed: bool,
}

impl EllipsizedLine<'_> {
    fn marker(font: &Font, style: &TextStyle) -> (&'static str, f64) {
        let dots = if font.advance('…') > 0.0 { "…" } else { "..." };
        (dots, text::word_width(font, style, dots))
    }

    fn text_node(&self, node: u32) -> u32 {
        // A link's own colour and font stop with the link. Use a direct text
        // child of the block for the marker when the run starts with one.
        if self.source.parent(node) != Some(self.run.container)
            && matches!(self.source.item(self.run.first), Item::Text { .. })
        {
            self.run.first
        } else {
            node
        }
    }

    fn room(&self, owner: u32, x: f64) -> f64 {
        let Item::Text { font, style, .. } = self.source.item(owner) else { return 0.0 };
        let width = Self::marker(font, style).1;
        // Chromium keeps the existing alignment when the complete text and
        // marker fit the line, even when end alignment clips the marker.
        if width <= self.spare + FIT_EPSILON { f64::INFINITY } else { self.edge - width - x }
    }

    fn finish(self, baseline: f64) {
        // A blank line between two forced breaks can use the run's first face.
        let node = self.owner.unwrap_or(self.run.first);
        if let Item::Text { font, style, .. } = self.source.item(node) {
            let (dots, width) = Self::marker(font, style);
            self.sink.word(node, dots, self.end, width, baseline);
        }
    }
}

impl Sink for EllipsizedLine<'_> {
    fn word(&mut self, node: u32, word: &str, x: f64, width: f64, baseline: f64) {
        if self.trimmed {
            return;
        }
        let Item::Text { font, style, .. } = self.source.item(node) else { return };
        let owner = self.text_node(node);
        let room = self.room(owner, x);
        let (word, width) = if width > room + FIT_EPSILON {
            self.trimmed = true;
            // split_point keeps at least one cluster. Drop even that one if
            // the remaining room after a previous word cannot contain it.
            let cut = text::split_point(font, style, word, width, room).unwrap_or(word.len());
            let head = &word[..cut];
            let advance = text::word_width(font, style, head);
            if advance > room + FIT_EPSILON && self.owner.is_some() {
                return;
            }
            (head, advance)
        } else {
            (word, width)
        };
        self.sink.word(node, word, x, width, baseline);
        self.owner = Some(owner);
        self.end = x + width;
    }

    fn hyphen(&mut self, node: u32, x: f64, width: f64, baseline: f64) {
        if !self.trimmed && self.room(self.text_node(node), x) + FIT_EPSILON >= width {
            self.sink.hyphen(node, x, width, baseline);
            self.end = x + width;
        }
    }

    fn space(&mut self, node: u32, x: f64, width: f64, baseline: f64) {
        if self.trimmed {
            return;
        }
        let Item::Text { style, .. } = self.source.item(node) else { return };
        let owner = self.text_node(node);
        let room = self.room(owner, x);
        let kept = width.min(room.max(0.0));
        if kept > 0.0 {
            self.sink.space(node, x, kept, baseline);
            if style.white_space.keeps_spaces() {
                self.owner = Some(owner);
                self.end = x + kept;
            }
        }
    }

    fn open_sized(&mut self, node: u32, x: f64, baseline: f64, width: f64) {
        self.sink.open_sized(node, x, baseline, width);
    }

    fn close_sized(&mut self, node: u32, x: f64, baseline: f64, width: f64) {
        self.sink.close_sized(node, x, baseline, width);
        if !self.trimmed && width > 0.0 {
            self.end = x + width;
        }
    }

    fn atomic_sized(&mut self, node: u32, x: f64, top: f64, width: f64) {
        self.sink.atomic_sized(node, x, top, width);
        if !self.trimmed {
            self.end = x + width;
        }
    }

    fn block(&mut self, node: u32, x: f64, top: f64) {
        self.sink.block(node, x, top);
    }

    fn line_break(&mut self, node: u32, x: f64, baseline: f64) {
        self.sink.line_break(node, x, baseline);
    }
}

/// A piece of a line.
#[derive(Clone, Copy)]
enum Piece<'s> {
    Word {
        node: u32,
        text: &'s str,
        width: f64,
        ascent: f64,
        descent: f64,
        place: Place,
    },
    /// White space (`breaks` false in a run that does not wrap, where it joins what is around it): collapsible, or
    /// `kept` (never collapsing, all its spaces' advances).
    Space {
        /// The text it is in.
        node: u32,
        width: f64,
        breaks: bool,
        kept: bool,
        /// Kept white space with a tab in it, whose width depends on where it is (`Breaker::space_width`); else "".
        tabs: &'s str,
    },
    /// A break opportunity that takes no room (a zero-width space, after a hyphen).
    Opportunity,
    Atomic {
        node: u32,
        width: f64,
        height: f64,
        baseline: f64,
        place: Place,
        /// Whether a line may break before and after it (its parent's `white-space` wraps).
        breaks: bool,
    },
    /// An inline box's start edge, glued to what follows it, with its own font's extent.
    Open {
        node: u32,
        width: f64,
        ascent: f64,
        descent: f64,
        place: Place,
    },
    /// An inline box's end edge, glued to what precedes it.
    Close {
        node: u32,
        width: f64,
        ascent: f64,
        descent: f64,
        place: Place,
    },
    /// A block inside an inline box: alone on its line.
    Block { node: u32, width: f64, height: f64, margins: [f64; 2], baselines: [f64; 2] },
    /// A forced break: a `<br>` (its node, its font's extent), or a text run's newline (no node, no extent).
    Break {
        node: Option<u32>,
        ascent: f64,
        descent: f64,
        place: Place,
    },
}

impl Piece<'_> {
    /// A text run's newline.
    const NEWLINE: Piece<'static> = Piece::Break {
        node: None,
        ascent: f64::NEG_INFINITY,
        descent: f64::NEG_INFINITY,
        place: Place::LINE,
    };
}

/// An inline box's font's extent above and below the baseline (none without a font).
fn strut_extent(strut: Option<LineMetrics>) -> (f64, f64) {
    strut.map_or((f64::NEG_INFINITY, f64::NEG_INFINITY), |strut| {
        (strut.baseline, strut.height - strut.baseline)
    })
}

/// A text run being read.
#[derive(Clone)]
struct Reading<'s> {
    node: u32,
    font: &'s Font,
    style: &'s TextStyle,
    /// The words of the segment being read (the whole text when newlines collapse), and the segments after it.
    words: Words<'s, 's>,
    segments: Option<Segments<'s>>,
    space: f64,
    /// Its lines wrap at its spaces and opportunities.
    breaks: bool,
    /// Its spaces are kept.
    keeps: bool,
    metrics: LineMetrics,
    place: Place,
    first: bool,
    trailing: bool,
    /// A word came from the segment being read.
    worded: bool,
    /// The text is empty and keeps newlines: one empty line.
    empty: bool,
    /// It is set right to left whatever its characters (`Cursor::overridden_rtl`).
    reversed: bool,
}

impl<'s> Reading<'s> {
    /// An empty word in the run's line box, for a line of no word: it gives the line the run's height and a place.
    fn empty_word(&self) -> Piece<'s> {
        Piece::Word {
            node: self.node,
            text: "",
            width: 0.0,
            ascent: self.metrics.baseline,
            descent: self.metrics.height - self.metrics.baseline,
            place: self.place,
        }
    }
}

/// The run's pieces, in order.
struct Cursor<'s, S: Source> {
    source: &'s S,
    run: Run,
    /// The next node to read, or `None` at the run's end.
    node: Option<u32>,
    reading: Option<Reading<'s>>,
    /// Pieces read ahead, the first one next: four at most, and the one before them put back (`unread`).
    queued: [Option<Piece<'s>>; 5],
    /// A word to break where it overflows its line (`overflow-wrap`): it gives its start, then an opportunity and
    /// its rest.
    cut: Option<Cut>,
    /// The last piece given was collapsible white space (the next one collapses).
    spaced: bool,
    /// That white space offers no break (a `nowrap` text's).
    tied: bool,
    /// An inline box whose content was all read: its end edge comes next.
    closing: Option<u32>,
    /// A break opportunity (a zero-width space that ended a text) waits for the end edges after it.
    owed: bool,
    /// The container's context, and the innermost open inline box's.
    root: Context,
    context: Context,
    /// A look-ahead for the kerning after a text's last word: it does not look further.
    peeking: bool,
    /// The last character of the last word given, while only edges and opportunities came after it: the next text's
    /// first word touches it, and they may break apart as the first one's text says (`text::breaks_between`; Chromium
    /// asks it at the end of each item, in that item's style; whether it keeps white space as letters:
    /// `white-space: break-spaces`).
    last: Option<(char, Option<(text::TextWrap, bool)>)>,
    /// How many pieces `next` gave: where the cursor is in the run.
    given: usize,
}

/// What `Cursor::next` changes when it gives a piece, but for what it has read (`Cursor::unread`).
#[derive(Clone, Copy)]
struct Mark {
    spaced: bool,
    tied: bool,
    last: Option<(char, Option<(text::TextWrap, bool)>)>,
    given: usize,
}

/// How a text's lines break between its letters, and whether its white space is letters too.
fn wrapping(style: &TextStyle) -> (text::TextWrap, bool) {
    (style.wrap, style.white_space == text::WhiteSpace::BreakSpaces)
}

impl<S: Source> Clone for Cursor<'_, S> {
    fn clone(&self) -> Self {
        Cursor {
            source: self.source,
            run: self.run,
            node: self.node,
            reading: self.reading.clone(),
            queued: self.queued,
            cut: self.cut,
            spaced: self.spaced,
            tied: self.tied,
            closing: self.closing,
            owed: self.owed,
            root: self.root,
            context: self.context,
            peeking: self.peeking,
            last: self.last,
            given: self.given,
        }
    }
}

impl<'s, S: Source> Cursor<'s, S> {
    fn new(source: &'s S, run: Run, em: Em) -> Self {
        let root = Context {
            place: Place::LINE,
            em,
        };
        Cursor {
            source,
            run,
            node: Some(run.first),
            reading: None,
            queued: [None; 5],
            cut: None,
            spaced: false,
            tied: false,
            closing: None,
            owed: false,
            root,
            context: root,
            peeking: false,
            last: None,
            given: 0,
        }
    }

    /// The kerning after `last`, the last character of a text in `font` with `style` at `place`, with the first
    /// character of the next one: when only edges of no width come between them and the next is set in the same font,
    /// size, spacing and `font-kerning` at the same place (Edge 158 shapes text across inline boxes that take no room,
    /// as one run: `P<span>A</span>` kerns P and A, the kerning in P's advance; padding, a margin, a border, another
    /// font or spacing, or a `vertical-align` keeps them apart).
    fn kern_after(&self, last: char, font: &Font, style: &TextStyle, place: Place) -> f64 {
        let mut peek = self.clone();
        peek.peeking = true;
        loop {
            match peek.next_raw() {
                Some(Piece::Open { width, .. } | Piece::Close { width, .. }) if width == 0.0 => {}
                // Where CJK text may break between the two texts: they kern all the same when the line goes on.
                Some(Piece::Opportunity) => {}
                // The next text starts with collapsible white space: the word kerns with it, as with a space of its
                // own text (Chromium shapes an inline formatting context's text as one string,
                // `inline/inline_items_builder.cc` and `inline/inline_node.cc` `InlineNode::ShapeText`; Edge 158, WPT
                // CSS2 `line-height-125`: the L of `<span>FAIL</span> <span>` is 1.86 narrower at 50 px, Times New
                // Roman's "L, space" pair).
                Some(Piece::Space { node, kept: false, .. }) if last != ' ' && peek.context.place == place => {
                    let Item::Text { font: next, style: next_style, .. } = self.source.item(node) else {
                        return 0.0;
                    };
                    let same = std::ptr::eq(next, font)
                        && next_style.font_size == style.font_size
                        && next_style.letter_spacing == style.letter_spacing
                        && next_style.word_spacing == style.word_spacing
                        && next_style.kerning == style.kerning;
                    // Only a space that a word or an atomic inline follows: one that ends the run, or comes before a
                    // forced break or a block, is not in the text Chromium shapes
                    // (`InlineItemsBuilderTemplate::RemoveTrailingCollapsibleSpaceIfExists`, from `ExitBlock` and
                    // `AppendForcedBreak`; Edge 158, WPT css-contain `contain-layout-018`: `<span>FAIL</span>` before
                    // the white space that ends the block keeps its L's whole advance). One the line wraps at stays
                    // in it, and the word stays kerned.
                    peek.spaced = true;
                    return if same && continues(&peek) { text::kern(font, style, last, ' ') } else { 0.0 };
                }
                Some(Piece::Word {
                    text,
                    place: next_place,
                    ..
                }) if next_place == place => {
                    let (Some(reading), Some(first)) = (peek.reading.as_ref(), text.chars().next())
                    else {
                        return 0.0;
                    };
                    let same = std::ptr::eq(reading.font, font)
                        && reading.style.font_size == style.font_size
                        && reading.style.letter_spacing == style.letter_spacing
                        && reading.style.word_spacing == style.word_spacing
                        && reading.style.kerning == style.kerning;
                    return if same {
                        text::kern(font, style, last, first)
                    } else {
                        0.0
                    };
                }
                _ => return 0.0,
            }
        }
    }

    /// Whether `node`'s text is set right to left whatever its characters: the nearest inline box around it that
    /// opens something for the bidi algorithm is a right-to-left override (`unicode-bidi: bidi-override` or
    /// `isolate-override` with `direction: rtl`).
    fn overridden_rtl(&self, node: u32) -> bool {
        let mut at = self.source.parent(node);
        // No deeper than a tree can be.
        for _ in 0..1024 {
            let Some(parent) = at.filter(|&parent| parent != self.run.container) else {
                return false;
            };
            if let Some((bidi, rtl)) = self.source.embedding(parent) {
                return rtl
                    && matches!(
                        bidi,
                        crate::text::UnicodeBidi::BidiOverride | crate::text::UnicodeBidi::IsolateOverride
                    );
            }
            at = self.source.parent(parent);
        }
        false
    }

    /// The context inside `node`: the container's, or an inline box's within its parent's.
    fn context_of(&self, node: u32) -> Context {
        if node == self.run.container {
            return self.root;
        }
        let Some(parent) = self.source.parent(node) else {
            return self.root;
        };
        let outer = self.context_of(parent);
        match self.source.item(node) {
            Item::Inline { strut, em, .. } => self.inside(outer, node, strut, em),
            _ => outer,
        }
    }

    /// The context inside the inline box `node` in `outer`.
    fn inside(
        &self,
        outer: Context,
        node: u32,
        strut: Option<LineMetrics>,
        em: Option<Em>,
    ) -> Context {
        let (ascent, descent) = strut_extent(strut);
        let line_height = strut.map_or(0.0, |strut| strut.height);
        Context {
            place: align(
                outer,
                node,
                self.source.vertical_align(node),
                ascent,
                descent,
                line_height,
            ),
            em: em.unwrap_or(outer.em),
        }
    }

    /// Move past `node` (not entering it): to its next sibling within the run, or to its inline box's end edge.
    /// Whether a line may break before and after the atomic inline `node`: as its parent's `white-space` says
    /// (Chromium 158 `inline/line_breaker.cc`, `LineBreaker::HandleAtomicInline`: `auto_wrap_` is the style's the
    /// atomic inline is in). A style's `white-space` is its texts': the parent's first text among its first children
    /// in the run tells (a bounded look: without one there, the line may break).
    fn wraps_around(&self, node: u32) -> bool {
        self.wraps_in(self.source.parent(node).filter(|&parent| parent != self.run.container))
    }

    /// Whether the inline box `parent` wraps its lines (`None`: the run's container).
    fn wraps_in(&self, parent: Option<u32>) -> bool {
        const LOOK: usize = 16;
        let mut sibling = match parent {
            Some(parent) => self.source.first_child(parent),
            None => Some(self.run.first),
        };
        for _ in 0..LOOK {
            let Some(at) = sibling.filter(|&at| Some(at) != self.run.end) else {
                break;
            };
            if let Item::Text { style, .. } = self.source.item(at) {
                return style.white_space.wraps();
            }
            sibling = self.source.next_sibling(at);
        }
        true
    }

    fn finish(&mut self, node: u32) {
        if let Some(next) = self.source.next_sibling(node) {
            self.node = (Some(next) != self.run.end).then_some(next);
            return;
        }
        self.node = None;
        self.closing = self
            .source
            .parent(node)
            .filter(|&parent| parent != self.run.container);
    }

    fn next(&mut self) -> Option<Piece<'s>> {
        loop {
            let piece = self.next_raw()?;
            match piece {
                // Kept spaces never collapse, nor make what follows collapse.
                Piece::Space { kept: true, .. } => self.spaced = false,
                // Collapsible white space after white space takes no room.
                Piece::Space { node, breaks, .. } => {
                    if self.spaced {
                        // It collapses, but the line may still break where it was when its text wraps and the space
                        // kept does not: after `<span style="white-space: nowrap">X </span>` and a space of the
                        // wrapping block (CSS Text 3 §5.1; Chromium's `LineBreaker` keeps the collapsed text's empty
                        // item, `HandleEmptyText`, breakable after the space before it; Edge 158, WPT CSS2
                        // `white-space-007`). A space of no width: the one kept stays where it is, in its box.
                        if breaks && std::mem::take(&mut self.tied) {
                            return Some(Piece::Space {
                                node,
                                width: 0.0,
                                breaks: true,
                                kept: false,
                                tabs: "",
                            });
                        }
                        continue;
                    }
                    self.spaced = true;
                    self.tied = !breaks;
                }
                // White space collapses across opportunities and inline boxes' edges.
                Piece::Opportunity | Piece::Open { .. } | Piece::Close { .. } => {}
                _ => self.spaced = false,
            }
            self.given += 1;
            return Some(piece);
        }
    }

    /// Where the cursor is, to put back the piece `next` is about to give (`unread`).
    fn mark(&self) -> Mark {
        Mark { spaced: self.spaced, tied: self.tied, last: self.last, given: self.given }
    }

    /// The piece `next` just gave, put back to be given next, `mark` taken before it was: what reading it took is kept
    /// (a copy of the cursor from before it, 800 bytes, would measure its word again).
    fn unread(&mut self, piece: Piece<'s>, mark: Mark) {
        debug_assert!(self.queued[4].is_none(), "a piece leaves four at most read ahead");
        self.queued.rotate_right(1);
        self.queued[0] = Some(piece);
        let Mark { spaced, tied, last, given } = mark;
        (self.spaced, self.tied, self.last, self.given) = (spaced, tied, last, given);
    }

    fn unqueue(&mut self) -> Option<Piece<'s>> {
        let piece = self.queued[0].take()?;
        self.queued.rotate_left(1);
        Some(piece)
    }

    /// The next piece, a word to cut given as its start (an opportunity and its rest read ahead, before what was).
    /// Remembers the last character of a word given (`last`) until something other than an edge or an opportunity.
    fn next_raw(&mut self) -> Option<Piece<'s>> {
        let piece = self.next_cut()?;
        match piece {
            Piece::Word { node, text, .. } => {
                let own = self.reading.as_ref().filter(|reading| reading.node == node);
                let wrap = own.filter(|reading| reading.breaks).map(|reading| wrapping(reading.style));
                self.last = text.chars().next_back().map(|last| (last, wrap));
            }
            Piece::Opportunity | Piece::Open { .. } | Piece::Close { .. } => {}
            _ => self.last = None,
        }
        Some(piece)
    }

    fn next_cut(&mut self) -> Option<Piece<'s>> {
        let piece = self.next_piece()?;
        if let Some(cut) = self.cut
            && let Piece::Word { node, text, width, ascent, descent, place } = piece
            && text.as_ptr() as usize == cut.at
            && cut.head > 0
            && text.is_char_boundary(cut.head)
            && let Some(reading) = self.reading.as_ref().filter(|reading| reading.node == node)
            && self.queued.iter().filter(|queued| queued.is_some()).count() <= 2
        {
            self.cut = None;
            let (font, style) = (reading.font, reading.style);
            if cut.head == text.len() {
                // The whole word, its text's last: a break after it, and after the end edges there.
                self.owed = true;
                return Some(piece);
            }
            let (head, rest) = text.split_at(cut.head);
            // The rest keeps what the word's width had past its characters (its kerning with the next text).
            let extra = width - text::word_width(font, style, text);
            let word = |text, width| Piece::Word { node, text, width, ascent, descent, place };
            self.queued.rotate_right(2);
            self.queued[0] = Some(Piece::Opportunity);
            self.queued[1] = Some(word(rest, text::word_width(font, style, rest) + extra));
            return Some(word(head, text::word_width(font, style, head)));
        }
        Some(piece)
    }

    fn next_piece(&mut self) -> Option<Piece<'s>> {
        if let Some(piece) = self.unqueue() {
            return Some(piece);
        }
        loop {
            if let Some(reading) = self.reading.as_mut() {
                if let Some(word) = reading.words.next() {
                    let first = std::mem::replace(&mut reading.first, false);
                    // A zero-width space before the text's first word is a break opportunity as one inside it is.
                    let first = first && !reading.words.broke();
                    reading.worded = true;
                    // The text's last word, nothing after it (no white space, no newline): it may kern with the next.
                    let ends = reading.words.ends_text(&word)
                        && reading
                            .segments
                            .as_ref()
                            .is_none_or(|segments| segments.clone().next().is_none());
                    let (font, style, place, metrics) =
                        (reading.font, reading.style, reading.place, reading.metrics);
                    let (node, keeps, breaks) = (reading.node, reading.keeps, reading.breaks);
                    let mut width = word.width;
                    // Set right to left, its characters kern in the order they are drawn: each pair the other way
                    // round (Chromium shapes a right-to-left segment in visual order,
                    // `platform/fonts/shaping/harfbuzz_shaper.cc`; Edge 158, WPT CSS2 `inline-formatting-context-023`:
                    // "txeT" under an override is narrower by Times New Roman's "T, e" pair).
                    if reading.reversed {
                        let mut characters = word.text.chars();
                        let mut left = characters.next();
                        for right in characters {
                            if let Some(left) = left {
                                width += text::kern(font, style, right, left) - text::kern(font, style, left, right);
                            }
                            left = Some(right);
                        }
                    }
                    // Only after a character some pair starts with: the look-ahead reads on to the next text.
                    if ends
                        && !self.peeking
                        && style.kerning != text::FontKerning::None
                        && let Some(last) = word.text.chars().next_back()
                        && font.kerns_after(last)
                    {
                        width += self.kern_after(last, font, style, place);
                    }
                    let piece = Piece::Word {
                        node,
                        text: word.text,
                        width,
                        ascent: metrics.baseline,
                        descent: metrics.height - metrics.baseline,
                        place,
                    };
                    if word.kept > 0.0 {
                        let kept = Piece::Space {
                            node,
                            width: word.kept,
                            breaks,
                            kept: true,
                            tabs: word.tabs,
                        };
                        // The collapsible space before an ideographic one.
                        let lead = word.joiner - word.kept;
                        if !keeps && lead > 0.0 {
                            queue(&mut self.queued, kept);
                            queue(&mut self.queued, piece);
                            return Some(Piece::Space {
                                node,
                                width: lead,
                                breaks,
                                kept: false,
                                tabs: "",
                            });
                        }
                        queue(&mut self.queued, piece);
                        return Some(kept);
                    }
                    if word.spaced && !keeps {
                        // A space's advance, with the font's kerning across it.
                        queue(&mut self.queued, piece);
                        return Some(Piece::Space {
                            node,
                            width: word.joiner,
                            breaks,
                            kept: false,
                            tabs: "",
                        });
                    }
                    // A break inside the word (a zero-width space, after a hyphen), where lines wrap.
                    if !first && breaks {
                        queue(&mut self.queued, piece);
                        return Some(Piece::Opportunity);
                    }
                    // A text's first word touching the previous text's last one: a break between them where CJK text
                    // breaks, as between two words of one text (Edge 158 breaks `が<a>水平線</a>が` around 水平線), or
                    // where the style breaks between any two letters.
                    // (Of a text that wraps and one that does not, the one that does says.)
                    if first
                        && let (Some((last, wrap)), Some(next)) = (self.last, word.text.chars().next())
                        && let Some((wrap, letters)) = wrap.or(breaks.then_some(wrapping(style)))
                        && text::breaks_across(last, next, wrap, letters)
                    {
                        queue(&mut self.queued, piece);
                        return Some(Piece::Opportunity);
                    }
                    return Some(piece);
                }
                // The segment's words are read: its kept spaces after them.
                let (lead, kept) = reading.words.trailing();
                let space = |width, kept, tabs| {
                    (width > 0.0).then_some(Piece::Space {
                        node: reading.node,
                        width,
                        breaks: reading.breaks,
                        kept,
                        tabs,
                    })
                };
                let lead = space(lead, false, "");
                let kept_space = space(kept, true, reading.words.trailing_tabs());
                // What collapsed after an ideographic space that ends the text.
                let after_kept = if kept_space.is_some() { space(reading.words.trailing_collapsed(), false, "") } else { None };
                if let Some((segment, _)) = reading
                    .segments
                    .as_mut()
                    .and_then(|segments| segments.next())
                {
                    // A newline ended it: a line of no word still holds the run (an empty word), then the forced
                    // break, then the next segment.
                    let empty = (!reading.worded).then(|| reading.empty_word());
                    reading.words = text::run_words(reading.font, reading.style, segment);
                    reading.first = true;
                    reading.worded = false;
                    return give(&mut self.queued, [lead, kept_space, empty, Some(Piece::NEWLINE)]);
                }
                // The collapsed spaces after its last word: one for each run of white space (zero-width spaces part
                // them, `Words::trailing_collapsed`). Without one, a zero-width space there is a break opportunity.
                let runs = reading.words.trailing_collapsed();
                let (trailing, space, breaks) = (
                    reading.trailing || (!reading.keeps && runs != 0.0),
                    if runs != 0.0 { runs } else { reading.space },
                    reading.breaks,
                );
                let broke = reading.words.broke() && breaks;
                // The collapsible space after its last word kerns with that word's last character (as Edge 158 sets
                // "A " before an inline-flex in WPT css-flexbox `flexbox-baseline-single-item-001a`).
                let space = match reading.words.last_char() {
                    Some(last) if trailing && reading.style.kerning != text::FontKerning::None => {
                        space + text::kern(reading.font, reading.style, last, ' ')
                    }
                    _ => space,
                };
                // An empty text that keeps newlines is one empty line (an empty text field).
                let empty = reading.empty.then(|| reading.empty_word());
                let node = reading.node;
                let (font, style, place) = (reading.font, reading.style, reading.place);
                self.reading = None;
                self.finish(node);
                if kept_space.is_some() || empty.is_some() {
                    return give(&mut self.queued, [lead, kept_space, after_kept, empty]);
                }
                if trailing {
                    // And with the next text's first character, as a space between words of one text does, when that
                    // text goes on right after it (the same font, size, spacing and place, past edges of no width).
                    let after = if !self.peeking
                        && style.kerning != text::FontKerning::None
                        && font.kerns_after(' ')
                    {
                        self.kern_after(' ', font, style, place)
                    } else {
                        0.0
                    };
                    return Some(Piece::Space {
                        node,
                        width: space + after,
                        breaks,
                        kept: false,
                        tabs: "",
                    });
                }
                if broke || std::mem::take(&mut self.owed) {
                    // The end edges right after it come before the break (Chromium's `LineBreaker::HandleCloseTag`: a
                    // break opportunity before a close tag goes after it; Edge 158, WPT css-text `line-breaking-006`:
                    // `X<span>&#x200B;</span>X`, the span whole on the first line).
                    if self.closing.is_some() {
                        self.owed = true;
                        continue;
                    }
                    return Some(Piece::Opportunity);
                }
                continue;
            }
            if let Some(boxed) = self.closing.take() {
                self.finish(boxed);
                // The box's end edge where the box is; what follows is in its parent's context.
                let place = self.context.place;
                self.context = match self.source.parent(boxed) {
                    Some(parent) => self.context_of(parent),
                    None => self.root,
                };
                if self.closing.is_none() && std::mem::take(&mut self.owed) {
                    queue(&mut self.queued, Piece::Opportunity);
                }
                if let Item::Inline { end, strut, .. } = self.source.item(boxed) {
                    let (ascent, descent) = strut_extent(strut);
                    return Some(Piece::Close {
                        node: boxed,
                        width: end,
                        ascent,
                        descent,
                        place,
                    });
                }
                continue;
            }
            let node = self.node?;
            match self.source.item(node) {
                Item::Text { font, text, style } => {
                    // Its segments between newlines when it keeps them, else the whole text.
                    let white_space = style.white_space;
                    let mut segments = white_space.keeps_newlines().then(|| text::segments(text));
                    let first_segment = segments
                        .as_mut()
                        .and_then(|segments| segments.next())
                        .map_or(text, |(segment, _)| segment);
                    let words = text::run_words(font, style, first_segment);
                    let keeps = white_space.keeps_spaces();
                    // A text run with nothing but collapsible white space is one collapsible space; one of zero-width
                    // spaces only is none, but a break opportunity (Edge 158, WPT CSS2 `text-indent-intrinsic-002`:
                    // two inline-blocks with `&#x200B;` between them touch).
                    let blank = !keeps && words.clone().next().is_none() && text::has_space(text);
                    let metrics = self.source.text_metrics(font, style);
                    let place = align(
                        self.context,
                        node,
                        self.source.vertical_align(node),
                        metrics.baseline,
                        metrics.height - metrics.baseline,
                        metrics.height,
                    );
                    self.reading = Some(Reading {
                        node,
                        font,
                        style,
                        words,
                        segments,
                        space: text::space_advance(font, style),
                        breaks: white_space.wraps(),
                        keeps,
                        metrics,
                        place,
                        first: true,
                        trailing: !keeps && (text::ends_spaced(text) || blank),
                        worded: false,
                        empty: text.is_empty() && white_space.keeps_newlines(),
                        reversed: style.kerning != text::FontKerning::None && self.overridden_rtl(node),
                    });
                }
                Item::Atomic {
                    width,
                    height,
                    baseline,
                    line_height,
                } => {
                    self.finish(node);
                    let place = align(
                        self.context,
                        node,
                        self.source.vertical_align(node),
                        baseline,
                        height - baseline,
                        line_height,
                    );
                    return Some(Piece::Atomic {
                        node,
                        width,
                        height,
                        baseline,
                        place,
                        breaks: self.wraps_around(node),
                    });
                }
                Item::Block { width, height, margins, baselines } => {
                    self.finish(node);
                    return Some(Piece::Block {
                        node,
                        width,
                        height,
                        margins,
                        baselines,
                    });
                }
                Item::Break { strut } => {
                    self.finish(node);
                    let (ascent, descent) = strut_extent(strut);
                    let place = align(
                        self.context,
                        node,
                        self.source.vertical_align(node),
                        ascent,
                        descent,
                        strut.map_or(0.0, |strut| strut.height),
                    );
                    return Some(Piece::Break {
                        node: Some(node),
                        ascent,
                        descent,
                        place,
                    });
                }
                Item::Inline {
                    start, strut, em, ..
                } => {
                    match self.source.first_child(node) {
                        Some(child) => self.node = Some(child),
                        None => {
                            self.node = None;
                            self.closing = Some(node);
                        }
                    }
                    self.context = self.inside(self.context, node, strut, em);
                    let (ascent, descent) = strut_extent(strut);
                    return Some(Piece::Open {
                        node,
                        width: start,
                        ascent,
                        descent,
                        place: self.context.place,
                    });
                }
                Item::Skip => self.finish(node),
            }
        }
    }
}

/// Whether a word or an atomic inline comes next from `cursor`, past inline box edges.
fn continues<S: Source>(cursor: &Cursor<'_, S>) -> bool {
    let mut cursor = cursor.clone();
    loop {
        match cursor.next() {
            Some(Piece::Open { .. } | Piece::Close { .. }) => {}
            Some(Piece::Word { .. } | Piece::Atomic { .. }) => return true,
            _ => return false,
        }
    }
}

/// Read `piece` ahead.
fn queue<'s>(queued: &mut [Option<Piece<'s>>; 5], piece: Piece<'s>) {
    if let Some(slot) = queued.iter_mut().find(|slot| slot.is_none()) {
        *slot = Some(piece);
    }
}

/// A word to break where it overflows its line: where its text starts, and how many bytes of it stay on the line.
#[derive(Clone, Copy, Debug)]
struct Cut {
    at: usize,
    head: usize,
}

/// Give `pieces` in order: the first now, the others read ahead.
fn give<'s>(
    queued: &mut [Option<Piece<'s>>; 5],
    pieces: [Option<Piece<'s>>; 4],
) -> Option<Piece<'s>> {
    let mut given = None;
    for piece in pieces.into_iter().flatten() {
        if given.is_none() {
            given = Some(piece);
        } else {
            queue(queued, piece);
        }
    }
    given
}

/// One line, as measured: where it starts, how many pieces it takes, and what it holds.
struct Line<'s, S: Source> {
    start: Cursor<'s, S>,
    end: Cursor<'s, S>,
    width: f64,
    /// The end edges after the space it breaks at, in `width`: they never make it too wide beside floats.
    hanging: f64,
    ascent: f64,
    descent: f64,
    /// Collapsed spaces between its content (justification opportunities).
    spaces: usize,
    /// A forced break ends it.
    forced: bool,
    /// The floats the next line goes below (its forced break's `clear`).
    clear: Clear,
    /// Its subtrees aligned to its top or bottom that reach past their root's own box.
    aligned: Vec<Aligned>,
    /// It is a block in an inline box (alone on it).
    block: Option<BlockLine>,
}

/// A block in an inline box, on a line of its own: its top and bottom margins, its first and last baselines from its
/// margin box's top (NaN without), the floats it clears.
#[derive(Clone, Copy)]
struct BlockLine {
    margins: [f64; 2],
    baselines: [f64; 2],
    clear: Clear,
}

/// The vertical extent a line's pieces give it: above and below its baseline, and how far below its top (above its
/// bottom) the pieces aligned to its top (bottom) reach.
#[derive(Clone, Copy)]
struct Extent {
    ascent: f64,
    descent: f64,
    below_top: f64,
    above_bottom: f64,
}

impl Extent {
    const NONE: Extent = Extent {
        ascent: f64::NEG_INFINITY,
        descent: f64::NEG_INFINITY,
        below_top: f64::NEG_INFINITY,
        above_bottom: f64::NEG_INFINITY,
    };

    fn of(strut: Option<LineMetrics>) -> Extent {
        match strut {
            Some(strut) => {
                Extent::NONE.with(strut.baseline, strut.height - strut.baseline, Place::LINE)
            }
            None => Extent::NONE,
        }
    }

    /// With a piece `ascent` above and `descent` below its baseline, placed at `place`.
    fn with(self, ascent: f64, descent: f64, place: Place) -> Extent {
        let mut extent = self;
        match place.anchor {
            Anchor::Line => {
                extent.ascent = extent.ascent.max(ascent + place.shift);
                extent.descent = extent.descent.max(descent - place.shift);
            }
            Anchor::Top(below, _) => {
                extent.below_top = extent.below_top.max(below - place.shift + descent);
            }
            Anchor::Bottom(above, _) => {
                extent.above_bottom = extent.above_bottom.max(above + place.shift + ascent);
            }
        }
        extent
    }

    fn join(self, other: Extent) -> Extent {
        Extent {
            ascent: self.ascent.max(other.ascent),
            descent: self.descent.max(other.descent),
            below_top: self.below_top.max(other.below_top),
            above_bottom: self.above_bottom.max(other.above_bottom),
        }
    }

    /// (ascent, descent), zero when nothing gave any: the pieces on the baseline set them, then a line too short for
    /// what is aligned to its top grows down, and one too short for what is aligned to its bottom grows up.
    fn finish(self) -> (f64, f64) {
        let (mut ascent, mut descent) = if self.ascent == f64::NEG_INFINITY {
            (0.0, 0.0)
        } else {
            (self.ascent, self.descent)
        };
        if self.below_top > ascent + descent {
            descent = self.below_top - ascent;
        }
        if self.above_bottom > ascent + descent {
            ascent = self.above_bottom - descent;
        }
        (ascent, descent)
    }
}

/// Pieces that cannot be broken apart (`Breaker::segment`): their width and extent, the cursor after them, how many
/// they are and whether they take room.
struct Segment<'s, S: Source> {
    width: f64,
    extent: Extent,
    after: Cursor<'s, S>,
    pieces: usize,
    content: bool,
    /// It holds a word or an atomic inline, not edges alone.
    inked: bool,
    /// The text item open after it.
    snap: Snap,
    /// The text its last word is of, when that ends with a soft hyphen.
    soft: Option<u32>,
}

/// A segment's measure so far.
#[derive(Clone, Copy)]
struct Measure {
    width: f64,
    extent: Extent,
    pieces: usize,
    content: bool,
    snap: Snap,
}

/// Two adjoining margins collapsed (CSS 2.1 §8.3.1): the largest positive one and the most negative one, added.
fn collapse(a: f64, b: f64) -> f64 {
    a.max(b).max(0.0) + a.min(b).min(0.0)
}

/// The room floats leave for lines (CSS 2.1 §9.5), in the run's coordinates.
pub(crate) trait Shape {
    /// The room of a line at `top` at least `height` tall: its left offset and width, and the next place below `top`
    /// where it changes (a float's bottom), `None` when no float is beside or below it.
    fn room(&self, top: f64, height: f64) -> (f64, f64, Option<f64>);
    /// Where a line at `top` or lower goes below the floats `clear` names: those that start above `top` (a float
    /// after a forced break starts at its line's bottom), or at `top` too when `from` (a block in an inline box clears
    /// the floats beside its line).
    fn clearance(&self, top: f64, _clear: Clear, _from: bool) -> f64 {
        top
    }
}

/// A run's line breaker over `width`, or the room `shape` leaves of it.
pub(crate) struct Breaker<'s, S: Source> {
    pub source: &'s S,
    pub run: Run,
    pub width: f64,
    pub shape: Option<&'s dyn Shape>,
    pub strut: Option<LineMetrics>,
    pub align: TextAlign,
    /// `text-align-last`: the alignment of the last line and of each line a forced break ends.
    pub align_last: text::TextAlignLast,
    /// `text-wrap-style`: balanced or pretty lines are broken in a narrower width than they are aligned in.
    pub wrap_style: text::WrapStyle,
    /// How far the first line starts in (`text-indent`, resolved against the container's width; any sign).
    pub indent: f64,
    /// The container's font, which its inline-level children align to.
    pub em: Em,
    /// The paragraph is right to left (its container's `direction`): its lines are reordered by the bidi algorithm,
    /// and so are a left-to-right one's that hold right-to-left text.
    pub rtl: bool,
}

impl<'s, S: Source> Breaker<'s, S> {
    /// The pieces from `from` that cannot be broken apart: a word (with the words of other runs it touches and the
    /// edges of the inline boxes between them), or an atomic inline (with the edges around it). Start edges after the
    /// last of them go with what follows. Returns its width, its extent, the cursor after it, its pieces and whether it
    /// holds anything (a word, an atomic inline or an edge that takes room): edges of no width alone take no room.
    /// Its width counts the rounding of the text items that end in it, from `snap`, the one open before it.
    /// The cursor at `from` with its first word broken where it overflows `room`, after the start edges before it: when
    /// it is the segment's first content, its text wraps and allows it (`overflow-wrap`, `word-break: break-word`; for
    /// a min-content size, `minimum`, only when it breaks anywhere), and it can break (two characters or more). Out of
    /// the line loop's frame.
    #[inline(never)]
    fn cut_overflowing(&self, from: &Cursor<'s, S>, room: f64, minimum: bool) -> Option<Cursor<'s, S>> {
        let mut probe = from.clone();
        let mut used = 0.0;
        let mut cut: Option<Cut> = None;
        // The end of the last word, a place to break once another text's word follows it.
        let mut ended: Option<Cut> = None;
        loop {
            match probe.next() {
                Some(Piece::Open { width, .. } | Piece::Close { width, .. }) => used += width,
                Some(Piece::Word { node, text, width, .. }) => {
                    let Some(reading) = probe.reading.as_ref().filter(|reading| reading.node == node) else { break };
                    let wrap = reading.style.wrap;
                    let breaks = reading.breaks && if minimum { wrap.breaks_anywhere() } else { wrap.breaks_overflowing() };
                    let fits = used + width <= room + text::UNIT + FIT_EPSILON;
                    cut = ended.take().or(cut);
                    let head = if !breaks || fits {
                        None
                    } else {
                        text::split_point(reading.font, reading.style, text, width, room - used)
                            // (One character at least is taken, but where the line holds some it has to fit.)
                            .filter(|&head| cut.is_none() || used + text::word_width(reading.font, reading.style, &text[..head]) <= room + text::UNIT + FIT_EPSILON)
                    };
                    // The last place of the segment that fits: in this word, or after it when it goes on in another text
                    // (`<b>aaaa</b>aaaa`; Chromium retries the whole line with breaks anywhere,
                    // `inline/line_breaker.cc`, `LineBreaker::HandleOverflow`).
                    if let Some(head) = head {
                        cut = Some(Cut { at: text.as_ptr() as usize, head });
                    }
                    if !fits {
                        break;
                    }
                    ended = breaks.then_some(Cut { at: text.as_ptr() as usize, head: text.len() });
                    used += width;
                }
                _ => break,
            }
        }
        let mut start = from.clone();
        start.cut = Some(cut?);
        Some(start)
    }

    /// The width of kept white space with a tab in it, `x` from its line's start.
    #[inline(never)]
    fn tabs_width(&self, node: u32, tabs: &str, x: f64) -> f64 {
        match self.source.item(node) {
            Item::Text { font, style, .. } => text::gap_width(font, style, tabs, x),
            _ => 0.0,
        }
    }

    fn segment(&self, from: &Cursor<'s, S>, snap: Snap, start: f64) -> Segment<'s, S> {
        let mut cursor = from.clone();
        let mut at = Measure {
            width: 0.0,
            extent: Extent::NONE,
            pieces: 0,
            content: false,
            snap,
        };
        // Before the start edges that end the segment so far (they may go with what follows).
        let mut opened: Option<(Measure, Cursor<'s, S>)> = None;
        let (mut word, mut atomic) = (false, false);
        // The text its last word is of, when that ends with a soft hyphen.
        let mut soft: Option<u32> = None;
        loop {
            let mark = cursor.mark();
            let piece = cursor.next();
            // Its width, extent, whether it is a start edge, and the text it is of.
            let (width, extent, opening, owner) = match piece {
                Some(Piece::Open {
                    width,
                    ascent,
                    descent,
                    place,
                    ..
                }) if !atomic => (width, Extent::NONE.with(ascent, descent, place), true, None),
                Some(Piece::Close {
                    width,
                    ascent,
                    descent,
                    place,
                    ..
                }) => (width, Extent::NONE.with(ascent, descent, place), false, None),
                Some(Piece::Word {
                    node,
                    text,
                    width,
                    ascent,
                    descent,
                    place,
                }) if !atomic => {
                    word = true;
                    soft = text.ends_with(text::SOFT_HYPHEN).then_some(node);
                    at.content = true;
                    let extent = Extent::NONE.with(ascent, descent, place);
                    (width, extent, false, Some(node))
                }
                // An atomic inline whose parent does not wrap offers no break before or after it: it joins what is
                // around it as a word does (Chromium 158 `inline/line_breaker.cc`, `HandleAtomicInline`: no break
                // after it without `auto_wrap_`; Edge 158, WPT css-overflow `text-overflow-026`).
                Some(Piece::Atomic {
                    width,
                    height,
                    baseline,
                    place,
                    breaks,
                    ..
                }) if !atomic && (!breaks || !word) => {
                    if breaks {
                        atomic = true;
                    } else {
                        word = true;
                    }
                    at.content = true;
                    let extent = Extent::NONE.with(baseline, height - baseline, place);
                    (width, extent, false, None)
                }
                // A nowrap run's space joins what is around it, when something follows it: at the run's end (or a
                // break) it is white space at a line's end, which collapses (Edge 158, WPT CSS2 `float-nowrap-3`). A
                // kept space (white-space: pre) never collapses: it joins all the same (xterm.js's rows, "st> " in its
                // own inline-block, lost their prompt's space).
                Some(Piece::Space {
                    node,
                    width,
                    breaks: false,
                    kept,
                    tabs,
                }) if word && (kept || continues(&cursor)) => {
                    let width = if tabs.is_empty() { width } else { self.tabs_width(node, tabs, start + at.width) };
                    (width, Extent::NONE, false, Some(node))
                }
                _ => {
                    if let Some(piece) = piece {
                        cursor.unread(piece, mark);
                    }
                    break;
                }
            };
            if !opening {
                opened = None;
            } else if opened.is_none()
                && let Some(piece) = piece
            {
                let mut before = cursor.clone();
                before.unread(piece, mark);
                opened = Some((at, before));
            }
            at.width += at.snap.before(owner, width) + width;
            at.extent = at.extent.join(extent);
            // An edge takes room when it has a width (a word or an atomic inline always holds something).
            at.content |= width > 0.0;
            at.pieces += 1;
        }
        let (measure, after) = match opened {
            Some((measure, start)) if measure.content => (measure, start),
            _ => (at, cursor),
        };
        Segment {
            width: measure.width,
            extent: measure.extent,
            after,
            pieces: measure.pieces,
            content: measure.content,
            inked: word || atomic,
            snap: measure.snap,
            soft,
        }
    }

    /// Measure the line from `from`, or with `place`, put its pieces in `sink` from `offset`, `share` added at each
    /// collapsed space, in its line box. `None` when nothing is left but white space.
    fn walk(
        &self,
        from: &Cursor<'s, S>,
        place: Option<(&mut dyn Sink, f64, f64, LineBox<'_>)>,
        forced_start: bool,
        line_width: f64,
        indent: f64,
    ) -> Option<Line<'s, S>> {
        let mut cursor = from.clone();
        // White space and opportunities at a line's start take no room, but kept spaces after a forced break (or at
        // the run's start) indent it.
        loop {
            let mark = cursor.mark();
            let piece = cursor.next()?;
            let kept = forced_start && matches!(piece, Piece::Space { kept: true, .. });
            if kept || !matches!(piece, Piece::Space { .. } | Piece::Opportunity) {
                cursor.unread(piece, mark);
                break;
            }
        }
        let start = cursor.clone();
        let mut place = place;
        let mut width = 0.0;
        let mut extent = Extent::of(self.strut);
        let mut spaces = 0;
        // The white space waiting for what follows it, and the text it is in (the first one's: the others collapse).
        let mut pending: Option<Pending> = None;
        // How much of the line's width is kept white space that ends it, and may hang.
        let mut ending = 0.0;
        let mut placed = false;
        // A word, an atomic inline or a kept space is on the line: a collapsible space after it takes room. One after
        // edges alone is still at the line's start and goes, whatever the edges' padding (CSS Text 3 §4.1.2; Chromium
        // 158 drops it when it builds the items, `inline/inline_items_builder.cc`, and skips a line's leading spaces
        // in `inline/line_breaker.cc`; Edge 158, WPT CSS2 `inlines-016`: `<span> XX</span>` with a left padding, the
        // words right after the padding).
        let mut inked = false;
        let mut forced = false;
        let mut clear = Clear::None;
        let mut block_margins = None;
        let mut hanging = 0.0;
        // The text item open at `width` (its rounding is not in `width` yet).
        let mut snap = Snap::NONE;
        // Edges of no width after a pending space, from where they start and how many pieces: they wait for what
        // follows the space (after it if the line goes on; the end edges end the line if it breaks there).
        let mut deferred: Option<(Cursor<'s, S>, usize)> = None;
        // The white space before the next segment offers no break: a `pre` or `nowrap` space (CSS Text 3 §5.1; Edge
        // 158, WPT css-overflow `text-overflow-014`: a `pre` block's leading space and a span after it on one line).
        let mut glued = false;
        loop {
            let mark = cursor.mark();
            let piece = cursor.next();
            // Kept spaces that end the run or come before a forced break are on the line, where they hang past its
            // end if need be (CSS Text 3 §4.1.3: conditionally).
            if matches!(piece, None | Some(Piece::Break { .. }))
                && inked
                && let Some(Pending { node, kept, .. }) = pending
                && kept > 0.0
            {
                let gap = snap.before(Some(node), kept);
                if let Some((sink, offset, share, line)) = place.as_mut() {
                    let x = *offset + width + gap + *share * spaces as f64;
                    sink.hang(node, x, kept, line.baseline);
                }
                width += gap + kept;
                ending = kept;
                pending = None;
            }
            // What ends the line or the run, or more white space: the waiting edges where they are now.
            if !matches!(
                piece,
                Some(
                    Piece::Word { .. }
                        | Piece::Atomic { .. }
                        | Piece::Open { .. }
                        | Piece::Close { .. }
                )
            // A collapsed space kept as a break opportunity (no width, `Cursor::next`) leaves them waiting: where they
            // go depends on whether the line breaks there.
            ) && !matches!(piece, Some(Piece::Space { width, kept: false, .. }) if width == 0.0)
                && let Some((from, pieces)) = deferred.take()
                && let Some((sink, offset, share, line)) = place.as_mut()
            {
                let mut at = snap;
                let space = match pending {
                    Some(Pending { width: space, node, .. }) if matches!(piece, Some(Piece::Space { .. })) => {
                        at.before(Some(node), space) + space
                    }
                    _ => 0.0,
                };
                let x = *offset + width + space + *share * spaces as f64;
                self.emit(&from, pieces, x, *line, &mut **sink, at);
            }
            let Some(piece) = piece else { break };
            match piece {
                Piece::Space {
                    node,
                    width: space,
                    kept,
                    breaks,
                    tabs,
                } => {
                    glued = !breaks;
                    let space = if tabs.is_empty() {
                        space
                    } else {
                        let before = pending.filter(|_| inked).map_or(0.0, |pending| pending.width);
                        self.tabs_width(node, tabs, indent + width + before)
                    };
                    if kept && !inked {
                        // Kept spaces that start the line indent it, in their text's run (`Sink::space`: its
                        // decorations go under them, as Edge underlines a code line's indent in a span of its own).
                        let gap = snap.before(Some(node), space);
                        if let Some((sink, offset, share, line)) = place.as_mut() {
                            let x = *offset + width + gap + *share * spaces as f64;
                            sink.space(node, x, space, line.baseline);
                        }
                        width += gap + space;
                        placed = true;
                        inked = true;
                        continue;
                    }
                    pending = Some(match pending {
                        Some(before) if kept => {
                            let width = before.width + space;
                            Pending { width, kept: width, ..before }
                        }
                        Some(before) if before.kept > 0.0 => Pending { width: before.width + space, ..before },
                        Some(before) => before,
                        None => Pending { width: space, node, kept: if kept { space } else { 0.0 } },
                    });
                }
                Piece::Opportunity => glued = false,
                Piece::Block {
                    node,
                    width: block,
                    height,
                    margins,
                    baselines,
                } => {
                    // A block in an inline box ends the line before it and takes one of its own, as tall as its
                    // margin box (CSS 2.1 §9.2.1.1, as Chromium's block-in-inline).
                    if placed {
                        cursor.unread(piece, mark);
                        forced = true;
                        break;
                    }
                    if let Some((sink, offset, _, line)) = place.as_mut() {
                        sink.block(node, *offset + width, line.top);
                    }
                    width += block;
                    extent = Extent::of(None).with(height, 0.0, Place::LINE);
                    block_margins = Some(BlockLine { margins, baselines, clear: self.source.clear(node) });
                    placed = true;
                    forced = true;
                    break;
                }
                Piece::Break {
                    node,
                    ascent,
                    descent,
                    place: at,
                } => {
                    // A `<br>`'s font is on its line; its box ends what the line holds, after the text before it.
                    extent = extent.with(ascent, descent, at);
                    width += snap.before(None, 0.0);
                    if let (Some(node), Some((sink, offset, share, line))) = (node, place.as_mut())
                    {
                        let x = *offset + width + *share * spaces as f64;
                        sink.line_break(node, x, line.baseline_of(at));
                    }
                    if let Some(node) = node {
                        clear = self.source.clear(node);
                        // The end edges of the boxes that close right after a `<br>` are on its line, after it, not at
                        // the start of the next one (Edge 158, probed: in `<span>א<br></span>א` and its variants the
                        // span has one rectangle, on the first line, its end border in it; the second line starts
                        // with the text).
                        let (count, edges, edges_extent, after) = self.closes(&cursor);
                        if count > 0 {
                            if let Some((sink, offset, share, line)) = place.as_mut() {
                                let x = *offset + width + *share * spaces as f64;
                                self.emit(&cursor, count, x, *line, &mut **sink, Snap::NONE);
                            }
                            width += edges;
                            extent = extent.join(edges_extent);
                            cursor = after;
                        }
                    }
                    forced = true;
                    break;
                }
                Piece::Word { .. } | Piece::Atomic { .. } | Piece::Open { .. } | Piece::Close { .. } => {
                    // (The cursor before it: each way out of here sets `cursor` anew.)
                    cursor.unread(piece, mark);
                    let before = cursor;
                    // The pending space (in its text's item) and the edges waiting after it come before the segment, but
                    // for end edges that close the run: the space is at the end of its last line, and goes (Chromium:
                    // a box's end padding after it does not keep it, Edge 158, WPT CSS2 `inline-formatting-context-007`).
                    let trailing = inked
                        && pending.is_some_and(|pending| pending.kept == 0.0)
                        && matches!(piece, Piece::Close { .. })
                        && self.closes_the_run(&before);
                    let mut ahead = snap;
                    let (space, space_gap) = match pending {
                        Some(Pending { width: space, node, .. }) if inked && !trailing => (space, ahead.before(Some(node), space)),
                        _ => (0.0, 0.0),
                    };
                    let after_space = ahead;
                    let edges_gap = if deferred.is_some() {
                        ahead.before(None, 0.0)
                    } else {
                        0.0
                    };
                    let Segment {
                        width: segment,
                        extent: piece_extent,
                        after,
                        pieces,
                        content,
                        inked: segment_inked,
                        snap: segment_snap,
                        soft,
                    } = self.segment(&before, ahead, indent + width + space_gap + space + edges_gap);
                    if !content {
                        // Edges of no width after a pending space: they wait for what follows it.
                        if inked && pending.is_some() {
                            match &mut deferred {
                                Some((_, count)) => *count += pieces,
                                None => deferred = Some((before, pieces)),
                            }
                            extent = extent.join(piece_extent);
                            cursor = after;
                            continue;
                        }
                        // Elsewhere: where they are, taking no room (after the rounding of the text before them).
                        if let Some((sink, offset, share, line)) = place.as_mut() {
                            let x = *offset + width + *share * spaces as f64;
                            self.emit(&before, pieces, x, *line, &mut **sink, snap);
                        }
                        width += snap.before(None, 0.0);
                        extent = extent.join(piece_extent);
                        cursor = after;
                        continue;
                    }
                    let mut reach = width + space_gap + space + edges_gap + segment + segment_snap.gap();
                    // It ends with a soft hyphen the line has to break at: the hyphen is on the line.
                    let hyphen = soft.map_or(0.0, |node| self.hyphen_at(node, &after, reach, line_width));
                    reach += hyphen;
                    // A line's first segment that does not fit breaks its first word where it overflows, when its
                    // text allows it (`overflow-wrap`, CSS Text 3 §5.5): the start on this line, the rest on the next.
                    if !placed
                        && reach > line_width + text::UNIT + FIT_EPSILON
                        && let Some(cut) = self.cut_overflowing(&before, line_width - (width + edges_gap), false)
                    {
                        cursor = cut;
                        continue;
                    }
                    // Up to one layout unit past the room still fits (`text::UNIT`).
                    if placed && !glued && reach > line_width + text::UNIT + FIT_EPSILON {
                        // From the first edge waiting after the space, if any.
                        let from = deferred.take().map_or(before, |(from, _)| from);
                        // Kept spaces hang there with their width, inside their boxes: the edges come after them
                        // (Chromium 158 `inline/line_breaker.cc`, `LineBreaker::HandleTrailingSpaces`: the spaces stay
                        // an item of their own width; Edge 158, WPT css-overflow `line-clamp/block-ellipsis-032`).
                        let mut hang = 0.0;
                        if let Some(Pending { node, kept, .. }) = pending
                            && kept > 0.0
                            && inked
                        {
                            hang = kept;
                            if let Some((sink, offset, share, line)) = place.as_mut() {
                                let x = *offset + width + space_gap + *share * spaces as f64;
                                sink.hang(node, x, kept, line.baseline);
                            }
                        }
                        if pending.is_some() {
                            // The end edges right after the space the line breaks at end it, past its width if need
                            // be: the space goes at the line's end, the edges are glued to the content before it (as
                            // Edge 158 breaks `<span>ab </span><span>cd`).
                            let (closes, edges, edges_extent, after) = self.closes(&from);
                            if closes > 0 {
                                if let Some((sink, offset, share, line)) = place.as_mut() {
                                    let x = *offset + width + hang + *share * spaces as f64;
                                    self.emit(&from, closes, x, *line, &mut **sink, snap);
                                }
                                width += snap.before(None, 0.0) + edges;
                                hanging = edges;
                                extent = extent.join(edges_extent);
                                cursor = after;
                                break;
                            }
                        }
                        cursor = from;
                        break;
                    }
                    let spaced = inked && pending.is_some() && !trailing;
                    let waiting = deferred.take();
                    if let Some((sink, offset, share, line)) = place.as_mut() {
                        // Each collapsed space so far, this one's included, takes its share of a justified line.
                        let shares = (spaces + usize::from(spaced)) as f64;
                        let x = *offset + width + space_gap + space + *share * shares;
                        // The collapsed space itself, with its share (`Sink::space`: its text's decorations go under it).
                        if spaced && let Some(Pending { node, .. }) = pending {
                            let from = *offset + width + space_gap + *share * spaces as f64;
                            if x > from {
                                sink.space(node, from, x - from, line.baseline);
                            }
                        }
                        // The edges that waited after the space: there, before what follows them.
                        if let Some((from, count)) = waiting {
                            self.emit(&from, count, x, *line, &mut **sink, after_space);
                        }
                        self.emit_hyphenated(&before, pieces, x + edges_gap, *line, &mut **sink, ahead, hyphen);
                    }
                    width += space_gap + space + edges_gap + segment + hyphen;
                    snap = segment_snap;
                    spaces += usize::from(spaced);
                    extent = extent.join(piece_extent);
                    placed = true;
                    inked |= segment_inked;
                    pending = None;
                    glued = false;
                    cursor = after;
                    if hyphen > 0.0 {
                        break;
                    }
                }
            }
        }
        if !placed && !forced {
            // Nothing but white space and edges of no width.
            return None;
        }
        // The last text item on the line ends with it. Kept spaces at its end take what they fill of it.
        width += snap.gap();
        if ending > 0.0 {
            width -= ending.min((width - line_width).max(0.0));
        }
        // Measuring a line that holds something aligned to its top or bottom: the subtrees that reach past their root.
        let aligned = if place.is_none()
            && (extent.below_top != f64::NEG_INFINITY || extent.above_bottom != f64::NEG_INFINITY)
        {
            self.aligned_subtrees(&start, &cursor, &mut extent)
        } else {
            Vec::new()
        };
        let (ascent, descent) = extent.finish();
        Some(Line {
            start,
            end: cursor,
            width,
            hanging,
            ascent,
            descent,
            spaces,
            forced,
            clear,
            aligned,
            block: block_margins,
        })
    }

    /// The subtrees aligned to the line's top or bottom, on the line from `start` to `end`, that reach past their
    /// root's own box: a piece of one aligned to the top that is higher than its root's top (a taller child on the
    /// root's baseline, a raised one), a piece of one aligned to the bottom that is lower than its root's bottom. The
    /// whole subtree is aligned, not its root's box (CSS 2.1 §10.8.1, the aligned subtree; Chromium aligns the box's
    /// metrics united with its descendants' on the line: `inline/inline_box_state.cc`,
    /// `InlineLayoutStateStack::ApplyBaselineShift` for `kTop` and `kBottom`, and `EndBoxState`; Edge 158, WPT CSS2
    /// `anonymous-inline-inherit-001`: a `vertical-align: top` span around a span five times its size has that
    /// span's top at the line's top). `extent` grows to hold them. Most lines have none: nothing is kept then. At most
    /// 16 a line, the others stay aligned by their root's box.
    #[inline(never)]
    fn aligned_subtrees(&self, start: &Cursor<'s, S>, end: &Cursor<'s, S>, extent: &mut Extent) -> Vec<Aligned> {
        // A piece's subtree root, and how far above and below the root's baseline it reaches; whether that is past
        // the root's box.
        let reach = |piece: Option<Piece<'s>>| {
            let (ascent, descent, place) = match piece? {
                Piece::Word { ascent, descent, place, .. }
                | Piece::Open { ascent, descent, place, .. }
                | Piece::Close { ascent, descent, place, .. }
                | Piece::Break { ascent, descent, place, .. } => (ascent, descent, place),
                Piece::Atomic { height, baseline, place, .. } => (baseline, height - baseline, place),
                _ => return None,
            };
            let (above, below) = (ascent + place.shift, descent - place.shift);
            match place.anchor {
                Anchor::Top(own, root) => {
                    Some((Aligned { root, top: true, above, below }, above > own + FIT_EPSILON))
                }
                Anchor::Bottom(own, root) => {
                    Some((Aligned { root, top: false, above, below }, below > own + FIT_EPSILON))
                }
                Anchor::Line => None,
            }
        };
        let mut found: Vec<Aligned> = Vec::new();
        let mut cursor = start.clone();
        while cursor.given < end.given {
            let piece = cursor.next();
            if piece.is_none() {
                break;
            }
            if let Some((aligned, true)) = reach(piece)
                && found.iter().all(|known| known.root != aligned.root)
                && found.len() < 16
                && found.try_reserve(1).is_ok()
            {
                found.push(aligned);
            }
        }
        if found.is_empty() {
            return found;
        }
        // All that each of them holds on the line.
        let mut cursor = start.clone();
        while cursor.given < end.given {
            let piece = cursor.next();
            if piece.is_none() {
                break;
            }
            if let Some((aligned, _)) = reach(piece)
                && let Some(known) = found.iter_mut().find(|known| known.root == aligned.root)
            {
                known.above = known.above.max(aligned.above);
                known.below = known.below.max(aligned.below);
            }
        }
        // The line is as tall as each of them at least: it grows down for one aligned to its top, up for one
        // aligned to its bottom.
        for aligned in &found {
            let height = aligned.above + aligned.below;
            if height.is_finite() && aligned.top {
                extent.below_top = extent.below_top.max(height);
            } else if height.is_finite() {
                extent.above_bottom = extent.above_bottom.max(height);
            }
        }
        found
    }

    /// The room of the hyphen after a segment of text `node` that ends with a soft hyphen, `reach` into its line: 0
    /// when what follows fits on the line as far as another place to break (a later soft hyphen with its hyphen).
    #[cold]
    #[inline(never)]
    fn hyphen_at(&self, node: u32, after: &Cursor<'s, S>, reach: f64, line_width: f64) -> f64 {
        let width = |node| match self.source.item(node) {
            Item::Text { font, style, .. } => text::hyphen_width(font, style),
            _ => 0.0,
        };
        let (mut cursor, mut reach) = (after.clone(), reach);
        loop {
            if !matches!(cursor.next(), Some(Piece::Opportunity)) {
                return 0.0;
            }
            let segment = self.segment(&cursor, Snap::NONE, reach);
            if !segment.content {
                return 0.0;
            }
            reach += segment.width + segment.snap.gap();
            if reach > line_width + text::UNIT + FIT_EPSILON {
                return width(node);
            }
            match segment.soft {
                Some(next) if reach + width(next) > line_width + text::UNIT + FIT_EPSILON => cursor = segment.after,
                _ => return 0.0,
            }
        }
    }

    /// Whether only end edges, then collapsible white space, come from `from` to the end of the run or a forced break.
    fn closes_the_run(&self, from: &Cursor<'s, S>) -> bool {
        let mut cursor = from.clone();
        let mut closes = false;
        loop {
            match cursor.next() {
                Some(Piece::Close { .. }) => closes = true,
                Some(Piece::Space { kept: false, .. } | Piece::Opportunity) => {}
                None | Some(Piece::Break { .. }) => return closes,
                _ => return false,
            }
        }
    }

    /// The inline boxes' end edges at `from`, the collapsed spaces between them skipped: how many, their width and
    /// extent, and the cursor after them.
    fn closes(&self, from: &Cursor<'s, S>) -> (usize, f64, Extent, Cursor<'s, S>) {
        let mut cursor = from.clone();
        let (mut count, mut width, mut extent) = (0, 0.0, Extent::NONE);
        loop {
            let mark = cursor.mark();
            let piece = cursor.next();
            match piece {
                Some(Piece::Close {
                    width: edge,
                    ascent,
                    descent,
                    place,
                    ..
                }) => {
                    count += 1;
                    width += edge;
                    extent = extent.join(Extent::NONE.with(ascent, descent, place));
                }
                _ => {
                    if let Some(piece) = piece {
                        cursor.unread(piece, mark);
                    }
                    return (count, width, extent, cursor);
                }
            }
        }
    }

    /// Put `pieces` pieces from `from` at `x` in `line`, `snap` the text item open before them (the rounding of the
    /// items that end among them goes before what follows each).
    fn emit(&self, from: &Cursor<'s, S>, pieces: usize, x: f64, line: LineBox<'_>, sink: &mut dyn Sink, snap: Snap) {
        self.emit_hyphenated(from, pieces, x, line, sink, snap, 0.0);
    }

    /// `emit`, with a hyphen `hyphen` wide (0 for none) after the soft one the last of its words ends with.
    #[allow(clippy::too_many_arguments)]
    fn emit_hyphenated(
        &self,
        from: &Cursor<'s, S>,
        pieces: usize,
        x: f64,
        line: LineBox<'_>,
        sink: &mut dyn Sink,
        snap: Snap,
        hyphen: f64,
    ) {
        let mut cursor = from.clone();
        let (mut x, mut snap) = (x, snap);
        // The baseline of the last piece that has one: a space's (its piece does not know its place).
        let mut last_baseline = line.baseline;
        for _ in 0..pieces {
            match cursor.next() {
                Some(Piece::Word {
                    node,
                    text,
                    width,
                    place,
                    ..
                }) => {
                    x += snap.before(Some(node), width);
                    last_baseline = line.baseline_of(place);
                    sink.word(node, text, x, width, last_baseline);
                    x += width;
                    if hyphen > 0.0 && text.ends_with(text::SOFT_HYPHEN) {
                        sink.hyphen(node, x, hyphen, last_baseline);
                        x += hyphen;
                    }
                }
                Some(Piece::Atomic {
                    node,
                    width,
                    baseline: own,
                    place,
                    ..
                }) => {
                    x += snap.before(None, width);
                    sink.atomic_sized(node, x, line.baseline_of(place) - own, width);
                    x += width;
                }
                Some(Piece::Open {
                    node, width, place, ..
                }) => {
                    x += snap.before(None, width);
                    last_baseline = line.baseline_of(place);
                    sink.open_sized(node, x, last_baseline, width);
                    x += width;
                }
                Some(Piece::Close {
                    node, width, place, ..
                }) => {
                    x += snap.before(None, width);
                    last_baseline = line.baseline_of(place);
                    sink.close_sized(node, x, last_baseline, width);
                    x += width;
                }
                Some(Piece::Space { node, width, tabs, .. }) => {
                    let width = if tabs.is_empty() { width } else { self.tabs_width(node, tabs, x - line.start) };
                    x += snap.before(Some(node), width);
                    if width > 0.0 {
                        sink.space(node, x, width, last_baseline);
                    }
                    x += width;
                }
                _ => {}
            }
        }
    }

    /// The line from `from` at `top`, or lower when its first piece does not fit beside the floats there: the line, its
    /// left offset and width; `top` is where it goes. `indent` (the first line's `text-indent`) moves its start in.
    fn line_at(
        &self,
        from: &Cursor<'s, S>,
        forced_start: bool,
        top: &mut f64,
        indent: f64,
        narrower: f64,
    ) -> Option<(Line<'s, S>, f64, f64)> {
        let Some(shape) = self.shape else {
            let width = self.width - indent;
            return self
                .walk(from, None, forced_start, (width - narrower).max(0.0), indent)
                .map(|line| (line, indent, width));
        };
        let least = self.strut.map_or(0.0, |strut| strut.height);
        loop {
            // The room over the line's own height: a float that starts or ends within it narrows the whole line (as
            // Edge 158 lays out WPT CSS2 `floats-wrap-top-below-inline-001l`), so a taller line is broken again in
            // the room its height leaves, a few times at most.
            let mut band = least;
            let mut tries = 0;
            let (line, width, left, below) = loop {
                let (left, width, below) = shape.room(*top, band);
                let (left, width) = (left + indent, width - indent);
                let line = self.walk(from, None, forced_start, width, indent)?;
                // A block in an inline box is laid out as a block child of the container: over the floats, as wide
                // as the container (Chromium 158 lays it out as one, `inline/inline_layout_algorithm.cc`,
                // `PlaceBlockInInline`; WPT CSS2 `block-in-inline-margins-004`: after a float, at the float's top).
                if let Some(block) = line.block {
                    // Below the floats it clears: its border box, under its top margin (CSS 2.1 §9.5.2).
                    if block.clear != Clear::None {
                        let [margin, _] = block.margins;
                        *top = top.max(shape.clearance(*top + margin, block.clear, true) - margin);
                    }
                    return Some((line, 0.0, self.width));
                }
                let height = line.ascent + line.descent;
                if height > band + FIT_EPSILON && tries < 3 {
                    let (taller_left, taller_width, _) = shape.room(*top, height);
                    if taller_left + indent != left || taller_width - indent != width {
                        band = height;
                        tries += 1;
                        continue;
                    }
                }
                break (line, width, left, below);
            };
            match below {
                // A container that does not wrap its lines keeps the line where it is, overflowing beside the
                // floats (Chromium 158 `inline/inline_layout_algorithm.cc`, `InlineLayoutAlgorithm::Layout`: the
                // next layout opportunity is tried only when `Node().Style().ShouldWrapLine()`; Edge 158, WPT
                // css-overflow `text-overflow-006`).
                Some(below)
                    if line.width - line.hanging > width + FIT_EPSILON
                        && below > *top
                        && Cursor::new(self.source, self.run, self.em).wraps_in(None) =>
                {
                    *top = below
                }
                _ => return Some((line, left, width)),
            }
        }
    }

    /// Lay the run out in lines into `sink`.
    pub(crate) fn lay_out(&self, sink: &mut dyn Sink) -> Lines {
        self.lay_out_with_clamp(sink, 0)
    }

    /// Only text painting requests an ellipsis. Keep the same line breaks,
    /// geometry and subsequent overflow as layout and hit testing.
    pub(crate) fn lay_out_with_clamp(&self, sink: &mut dyn Sink, limit: usize) -> Lines {
        if self.rtl || self.has_right_to_left() {
            let mut bidi = BidiSink {
                inner: sink,
                paragraph: u8::from(self.rtl),
                held: Vec::new(),
                embeddings: crate::bidi::Embeddings::default(),
                embedding: &|node| self.source.embedding(node),
                passing: false,
                measure: &|node, part| match self.source.item(node) {
                    Item::Text { font, style, .. } => text::word_width(font, style, part),
                    _ => 0.0,
                },
            };
            return self.lay_out_into(&mut bidi, limit);
        }
        self.lay_out_into(sink, limit)
    }

    /// Whether the run holds right-to-left text (its lines need the bidi algorithm in a left-to-right paragraph).
    fn has_right_to_left(&self) -> bool {
        let mut node = Some(self.run.first);
        while let Some(current) = node {
            if Some(current) == self.run.end {
                return false;
            }
            if self.holds_right_to_left(current, 0) {
                return true;
            }
            node = self.source.next_sibling(current);
        }
        false
    }

    fn holds_right_to_left(&self, node: u32, depth: usize) -> bool {
        match self.source.item(node) {
            Item::Text { text, .. } => crate::bidi::has_right_to_left(text),
            // An inline box that opens a right-to-left embedding or an override.
            Item::Inline { .. }
                if self.source.embedding(node).is_some_and(|(bidi, rtl)| {
                    rtl || matches!(
                        bidi,
                        crate::text::UnicodeBidi::BidiOverride | crate::text::UnicodeBidi::IsolateOverride
                    )
                }) =>
            {
                true
            }
            Item::Inline { .. } if depth < 256 => {
                let mut child = self.source.first_child(node);
                while let Some(current) = child {
                    if self.holds_right_to_left(current, depth + 1) {
                        return true;
                    }
                    child = self.source.next_sibling(current);
                }
                false
            }
            _ => false,
        }
    }

    /// How much narrower than its width `text-wrap-style` breaks each of the run's lines from `from` (`indent` in) to a
    /// forced break, `first` for the run's first ones (CSS Text 4 §6.2.1); empty where they fill the width as usual:
    /// beside floats, in an unbounded width, and as Chromium 158 decides (800 random paragraphs, all but two broken at
    /// the same words):
    /// - balance: the breaks whose lines, the last one too, leave the least room (its squares' sum), for 2 to 6 lines,
    ///   and only those before the first forced break (getbootstrap.com's lead paragraph);
    /// - pretty: only when the last line is one unbreakable piece shorter than a third of the width; then, over the last
    ///   four lines, the breaks that give it company and whose other lines leave the least room.
    #[inline(never)]
    fn narrowings(&self, from: &Cursor<'s, S>, first: bool, indent: f64) -> Vec<f64> {
        const BALANCED: usize = 6;
        const PRETTY: usize = 4;
        const TIE: f64 = 1e-6;
        let balance = self.wrap_style == text::WrapStyle::Balance;
        if self.wrap_style == text::WrapStyle::Auto
            || self.shape.is_some()
            || !self.width.is_finite()
            || self.width <= 0.0
            || balance && !first
        {
            return Vec::new();
        }
        let line_at = |from: &Cursor<'s, S>, started: bool, indent: f64, narrower: f64| {
            self.line_at(from, started, &mut 0.0, indent, narrower).map(|(line, _, room)| (line, room))
        };
        // The lines as they fill the width: the last ones kept, all of them counted.
        let mut lines: Vec<(Line<'s, S>, f64)> = Vec::new();
        let mut count = 0;
        let mut next = line_at(from, true, indent, 0.0);
        while let Some((line, room)) = next {
            count += 1;
            // (A block in an inline box, or a word cut where it overflows: left as they are.)
            if balance && count > BALANCED || line.block.is_some() || line.end.cut.is_some() {
                return Vec::new();
            }
            if lines.len() == PRETTY && !balance {
                lines.remove(0);
            }
            next = if line.forced { None } else { line_at(&line.end, false, 0.0, 0.0) };
            lines.push((line, room));
        }
        // The next line shorter than one `width` wide in `room`.
        let shorter = |width: f64, room: f64| room - width + 2.0 * text::UNIT;
        // Whether a line has no break in it: no shorter one starts where it does.
        let single = |line: &Line<'s, S>, room: f64| {
            line_at(&line.start, false, 0.0, shorter(line.width, room)).is_none_or(|(less, _)| less.end.given >= line.end.given)
        };
        let Some((last, room)) = lines.last().filter(|_| count > 1) else { return Vec::new() };
        if !balance && (last.width >= room / 3.0 || !single(last, *room)) {
            return Vec::new();
        }
        let end = last.end.given;
        // Every place a line may start, by how far in the run it is: the least cost of the lines before it, the line
        // that led there. The lines go forward, so the nearest one left has its cost for good.
        struct Start<C> {
            cursor: C,
            at: usize,
            cost: f64,
            before: usize,
            narrower: f64,
            done: bool,
        }
        let mut starts = vec![Start { cursor: lines[0].0.start.clone(), at: lines[0].0.start.given, cost: 0.0, before: usize::MAX, narrower: 0.0, done: false }];
        // No dearer than the lines as they are.
        let mut bound = if balance { lines.iter().map(|(line, room)| (room - line.width).max(0.0).powi(2)).sum::<f64>() + TIE } else { f64::INFINITY };
        while let Some(index) = (0..starts.len()).filter(|&i| !starts[i].done && starts[i].at != end).min_by_key(|&i| starts[i].at) {
            starts[index].done = true;
            let (cursor, cost) = (starts[index].cursor.clone(), starts[index].cost);
            let opening = index == 0 && count == lines.len();
            let mut narrower = 0.0;
            while let Some((line, room)) = line_at(&cursor, opening, if opening { indent } else { 0.0 }, narrower) {
                let left = (room - line.width).max(0.0);
                let whole = line.end.given == end;
                if line.end.cut.is_some()
                    || narrower > 0.0 && left < narrower - 1.5 * text::UNIT
                    || (balance || !whole) && cost + left * left > bound
                {
                    break;
                }
                let total = if balance || !whole {
                    cost + left * left
                } else if single(&line, room) {
                    f64::INFINITY
                } else {
                    cost
                };
                if total <= bound {
                    match starts.iter().position(|start| start.at == line.end.given) {
                        // (Of two as good, the one whose lines before are longer.)
                        Some(known) if starts[known].cost < total - TIE => {}
                        Some(known) => (starts[known].cost, starts[known].before, starts[known].narrower) = (total, index, narrower),
                        None => starts.push(Start { at: line.end.given, cost: total, before: index, narrower, done: false, cursor: line.end.clone() }),
                    }
                    if whole {
                        bound = total + TIE;
                    }
                }
                // (A line that overflows, one piece wider than the room, is as short as it gets: narrowing it again
                // gives it back, for ever.)
                let next = shorter(line.width, room);
                if next <= narrower || next >= room {
                    break;
                }
                narrower = next;
            }
        }
        let Some(mut at) = starts.iter().position(|start| start.at == end && start.cost.is_finite()) else { return Vec::new() };
        let mut narrowings = Vec::new();
        while at != 0 {
            narrowings.push(starts[at].narrower);
            at = starts[at].before;
        }
        narrowings.resize(narrowings.len() + count - lines.len(), 0.0);
        narrowings.reverse();
        narrowings
    }

    fn lay_out_into(&self, sink: &mut dyn Sink, limit: usize) -> Lines {
        let start = Cursor::new(self.source, self.run, self.em);
        let mut narrowings = self.narrowings(&start, true, self.indent).into_iter();
        let mut narrower = narrowings.next().unwrap_or(0.0);
        let mut lines = Lines::default();
        let mut forced_start = true;
        let mut top = 0.0;
        // The first line starts `indent` in (`text-indent`); the others at the start.
        let mut next = self.line_at(&start, true, &mut top, self.indent, narrower);
        let mut indent = self.indent;
        // The bottom margin of the block on the line before, which the next block's top margin collapses with.
        let mut block_bottom: Option<f64> = None;
        while let Some((line, left, line_width)) = next {
            let height = line.ascent + line.descent;
            // Blocks in inline boxes one after the other are block siblings: their margins collapse (CSS 2.1 §8.3.1;
            // Chromium 158 carries the margin strut from one to the next, WPT CSS2
            // `block-in-inlines-in-different-spans-margin-collapse`: 40 and 30 make a 40 px gap).
            if let (Some(BlockLine { margins: [margin, _], clear: Clear::None, .. }), Some(before)) = (line.block, block_bottom) {
                top -= before + margin - collapse(before, margin);
            }
            block_bottom = line.block.map(|block| block.margins[1]);
            let mut next_top = top + height;
            if line.clear != Clear::None
                && let Some(shape) = self.shape
            {
                next_top = shape.clearance(next_top, line.clear, false);
            }
            let broken_in = (line_width - narrower).max(0.0);
            if line.forced {
                narrowings = self.narrowings(&line.end, false, 0.0).into_iter();
            }
            narrower = narrowings.next().unwrap_or(0.0);
            next = self.line_at(&line.end, line.forced, &mut next_top, 0.0, narrower);
            let room = line_width - line.width;
            let last = next.is_none() || line.forced;
            let (offset, share) = match self.align_last.of_line(self.align, last) {
                _ if room <= 0.0 || !room.is_finite() => (0.0, 0.0),
                TextAlign::Start => (0.0, 0.0),
                TextAlign::End => (room, 0.0),
                TextAlign::Center => (text::half_unit(room), 0.0),
                TextAlign::Justify if line.spaces > 0 => (0.0, room / line.spaces as f64),
                TextAlign::Justify => (0.0, 0.0),
            };
            let offset = offset + left;
            let baseline = top + line.ascent;
            let line_box = LineBox {
                top,
                baseline,
                bottom: top + height,
                aligned: &line.aligned,
                start: offset - indent,
            };
            let emit = |target: &mut dyn Sink| {
                self.walk(
                    &line.start,
                    Some((target, offset, share, line_box)),
                    forced_start,
                    broken_in,
                    indent,
                );
            };
            // A final <br> alone does not produce another line. The lookahead
            // already accounts for collapsed space, empty runs and soft wraps.
            if limit == lines.count + 1 && next.is_some() {
                let mut visible = EllipsizedLine {
                    source: self.source,
                    sink,
                    run: self.run,
                    edge: left + line_width,
                    spare: room,
                    end: offset,
                    owner: None,
                    trimmed: false,
                };
                emit(&mut visible);
                visible.finish(baseline);
            } else {
                emit(sink);
            }
            forced_start = line.forced;
            sink.line(top, height, baseline);
            // A block's line has the block's baselines, none when it has no line box (Chromium 158,
            // `BlockLayoutAlgorithm::PropagateBaselineFromLineBox`, takes a block-in-inline's from the block; WPT CSS2
            // `block-in-inline-baseline-001`: an inline-block ending in an empty block sits on its line of text).
            let (first, last) = match line.block {
                Some(BlockLine { baselines: [first, last], .. }) => (top + first, top + last),
                None => (baseline, baseline),
            };
            if !first.is_nan() {
                lines.first_baseline.get_or_insert(first);
            }
            if !last.is_nan() {
                lines.last_baseline = Some(last);
            }
            lines.height = top + height;
            lines.last_bottom = lines.height;
            // A clearing break that ends the run: its clearance is in the run's height (Edge 158).
            if line.clear != Clear::None && next.is_none() {
                lines.height = lines.height.max(next_top);
            }
            top = next_top;
            lines.count += 1;
            // The first line's indent is in the room it takes (its max-content width).
            lines.widest = lines.widest.max(line.width + indent);
            indent = 0.0;
        }
        lines
    }

    /// The widest piece that cannot be broken (the run's min-content width). End edges after a space count with the
    /// piece before the space, as the line they end (Edge 158: `<span style="padding-right: 30px">ab </span>cd` is as
    /// wide as "ab" and 30).
    pub(crate) fn widest_segment(&self) -> f64 {
        let mut cursor = Cursor::new(self.source, self.run, self.em);
        let mut widest = 0.0f64;
        // The last piece's width, while only white space came after it.
        let mut last: Option<f64> = None;
        let mut spaced = false;
        // Kept spaces that offer no break (`white-space: pre`) before what comes next.
        let mut lead = 0.0;
        // The first piece starts the first line, `text-indent` in.
        let mut indent = self.indent;
        loop {
            let mark = cursor.mark();
            let Some(piece) = cursor.next() else { return widest };
            match piece {
                Piece::Word { .. } | Piece::Atomic { .. } | Piece::Open { .. } | Piece::Close { .. } => {
                    cursor.unread(piece, mark);
                    let mut from = cursor;
                    let mut ended = None;
                    if let (true, Some(last)) = (spaced, last) {
                        let (closes, edges, _, after) = self.closes(&from);
                        if closes > 0 {
                            widest = widest.max(last + edges);
                            ended = Some(last + edges);
                            from = after;
                        }
                    }
                    spaced = false;
                    // A word that may break anywhere (`overflow-wrap: anywhere`, `word-break: break-word`) counts
                    // letter by letter: each its own segment.
                    if let Some(cut) = self.cut_overflowing(&from, 0.0, true) {
                        from = cut;
                    }
                    // Alone on a line: its text items rounded as they end.
                    let segment = self.segment(&from, Snap::NONE, lead);
                    let mut width = segment.width + segment.snap.gap() + std::mem::take(&mut indent) + std::mem::take(&mut lead);
                    // (A line no wider than it breaks at its soft hyphen, whatever follows.)
                    if let Some(node) = segment.soft {
                        width += self.hyphen_at(node, &segment.after, width, width);
                    }
                    widest = widest.max(width);
                    last = if segment.pieces == 0 {
                        ended
                    } else {
                        Some(width)
                    };
                    cursor = segment.after;
                }
                Piece::Space { node, width, breaks: false, kept: true, tabs } => {
                    lead += if tabs.is_empty() { width } else { self.tabs_width(node, tabs, lead) };
                    widest = widest.max(lead);
                }
                Piece::Space { .. } => spaced = true,
                Piece::Opportunity => {}
                // A block in an inline box is a line by itself, no narrower than its own min-content width (Hacker News'
                // icon, `<a><img style="display: block">` in a cell 18 wide, lost its border).
                Piece::Block { width, .. } => {
                    widest = widest.max(width);
                    (last, lead) = (None, 0.0);
                }
                _ => (last, lead) = (None, 0.0),
            }
        }
    }
}

#[cfg(test)]
mod tests;
