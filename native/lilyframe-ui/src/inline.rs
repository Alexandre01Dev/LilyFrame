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
    /// before; its first and last baselines from its margin box's top (NaN without: it has no line box). `through`: its
    /// margins adjoin one another, all of them its top one here.
    Block { width: f64, height: f64, margins: [f64; 2], baselines: [f64; 2], through: bool },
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
    /// An inline-level absolute box: on no line, but where the lines would have it is its static position
    /// (`Sink::place`). It is to them as an inline box with nothing in it.
    Place,
}

/// What is over and under an atomic inline: a ruby column's annotations (`flex::contain::RUBY_COLUMN`), how far they reach
/// over the top and under the bottom of its margin box, which is its base's line box; or the emphasis marks of any other,
/// over and under the whole box (`base`: `None`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Annotations {
    pub over: f64,
    pub under: f64,
    /// A ruby column's base's font, whose em box they keep clear of.
    pub base: Option<Em>,
    /// A ruby column's annotation, which the line places with the others of its side.
    pub ruby: Option<RubyEdge>,
}

/// A ruby column's annotation as its line places it: a line's annotations of one side share a baseline, clear of the em
/// boxes of all its bases (Blink's `RubyBlockPositionCalculator`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RubyEdge {
    pub under: bool,
    /// How far its base's texts reach past the baseline on that side; `None` without text (its line box's edge then).
    base: Option<f64>,
    /// How much of the annotation is between its baseline and the bases, and how much past it.
    near: f64,
    far: f64,
    /// From its baseline to the edge of its box that faces the base.
    foot: f64,
    /// How far its base's texts reach past the baseline on the other side; `None` when it is not said.
    away: Option<f64>,
}

impl RubyEdge {
    /// From a column's `inset` and `basis`, which size and place nothing else (`flex::contain::RUBY_COLUMN`): none,
    /// when it says nothing.
    pub fn of(inset: &crate::flex::EdgeLengths, away: crate::flex::Length, under: bool) -> Option<RubyEdge> {
        let points = |length: crate::flex::Length| length.resolve(None).filter(|given| given.is_finite());
        let held = |given: f64| given.clamp(-crate::flex::LAYOUT_UNIT_MAX, crate::flex::LAYOUT_UNIT_MAX);
        Some(RubyEdge {
            under,
            base: points(inset.left).map(held),
            near: held(points(inset.right)?),
            far: held(points(inset.top)?),
            foot: held(points(inset.bottom)?),
            away: points(away).map(held),
        })
    }

    /// How far its base's texts reach over their baseline and under it, `edges` where that is not said.
    fn texts(&self, (over, under): (f64, f64)) -> (f64, f64) {
        let (above, below) = if self.under { (self.away, self.base) } else { (self.base, self.away) };
        (above.unwrap_or(over), below.unwrap_or(under))
    }

    /// The edge of its box that faces its base, its line's annotations being on `baseline`.
    pub fn facing(&self, baseline: f64) -> f64 {
        if self.under { baseline - self.foot } else { baseline + self.foot }
    }
}

/// The ruby columns of a line whose annotations are on one side, measured away from its bases.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RubySide {
    texts: f64,
    boxes: f64,
    near: f64,
    far: f64,
}

/// A line's ruby columns: those with their annotation over their base, and under it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RubyLine([RubySide; 2]);

impl RubyLine {
    pub const EMPTY: RubyLine = RubyLine([RubySide { texts: f64::NEG_INFINITY, boxes: f64::NEG_INFINITY, near: 0.0, far: 0.0 }; 2]);

    /// A column on `baseline`, its margin box from `top` to `bottom`.
    pub fn hold(&mut self, edge: &RubyEdge, baseline: f64, top: f64, bottom: f64) {
        let side = &mut self.0[usize::from(edge.under)];
        let (baseline, box_edge) = if edge.under { (baseline, bottom) } else { (-baseline, -top) };
        if let Some(base) = edge.base {
            side.texts = side.texts.max(baseline + base);
        }
        side.boxes = side.boxes.max(box_edge);
        side.near = side.near.max(edge.near);
        side.far = side.far.max(edge.far);
    }

    /// The baseline of the annotations over the line (or `under` it), and how far they reach: `None` without any.
    pub fn side(&self, under: bool) -> Option<(f64, f64)> {
        let side = &self.0[usize::from(under)];
        let base = if side.texts.is_finite() { side.texts } else { side.boxes };
        let baseline = base + side.near;
        base.is_finite().then(|| if under { (baseline, baseline + side.far) } else { (-baseline, -(baseline + side.far)) })
    }
}

impl Annotations {
    /// From a column's margins over and under its line: a page's values, held within the layout's range.
    pub fn of((over, under): (f64, f64), base: Em, inset: &crate::flex::EdgeLengths, away: crate::flex::Length) -> Annotations {
        let reach = |margin: f64| if margin.is_finite() { (-margin).clamp(0.0, crate::flex::LAYOUT_UNIT_MAX) } else { 0.0 };
        let (over, under) = (reach(over), reach(under));
        Annotations { over, under, base: Some(base), ruby: RubyEdge::of(inset, away, under > over) }
    }
}

/// The part of a content area that annotations keep clear of, over and under the baseline: the em box, out to whole pixels
/// (Blink's `AdjustTextOverUnderOffsetsForEmHeight`). `em_ascent`: how much of the em is over the baseline; 0 when it is
/// not known, the em then parted as the area is. About a `central` baseline, half of it is over it.
fn em_edges(size: f64, em_ascent: f64, (ascent, descent): (f64, f64), central: bool) -> (f64, f64) {
    let area = ascent + descent;
    if !(area > 0.0 && size > 0.0 && area.is_finite() && size.is_finite()) {
        return (ascent, descent);
    }
    // (Whole pixels of a length in 64ths of one, as Blink's are.)
    let spare = |side: f64, em: f64| {
        let screen = text::screen();
        ((crate::flex::in_units(side - em).round() / 64.0).floor() / screen).max(0.0)
    };
    if central {
        let spare = spare(area / 2.0, size / 2.0);
        return (ascent - spare, descent - spare);
    }
    let over = if em_ascent > 0.0 { em_ascent } else { ascent / area * size };
    (ascent - spare(ascent, over), descent - spare(descent, size - over))
}

/// The tree of a run, as the line breaker reads it.
pub(crate) trait Source {
    fn item(&self, node: u32) -> Item<'_>;
    /// Whether the run goes on from an `initial-letter`: the white space it starts with is between two words.
    fn lettered(&self) -> bool {
        false
    }
    /// An inline box's `unicode-bidi` when it opens something for the bidi algorithm, and whether it is right to left.
    fn embedding(&self, _node: u32) -> Option<(crate::text::UnicodeBidi, bool)> {
        None
    }
    /// Whether the run's container sets its text right to left whatever its characters (a right-to-left override).
    fn overrides(&self, _container: u32) -> bool {
        false
    }
    /// Whether the run's container is right to left.
    fn right_to_left(&self, _container: u32) -> bool {
        false
    }
    /// Whether the container, an inline box or a line break gives its line nothing of its own font's line box where the
    /// line holds none of its text (`TextStyle::hollow`).
    fn hollow(&self, _node: u32) -> bool {
        false
    }
    /// Whether an inline box has a border or a padding at its start, or at its `end`: that edge gives its line the
    /// box's line height, hollow or not.
    fn edged(&self, _node: u32, _end: bool) -> bool {
        true
    }
    /// Whether the white space after an atomic inline collapses with it (`contain::SPACED`).
    fn spaced(&self, _node: u32) -> bool {
        false
    }
    /// Whether an item that is on no line is a float.
    fn floating(&self, _node: u32) -> bool {
        false
    }
    /// Whether an inline box of the run has its edges on each of its lines (`box-decoration-break: clone`), and whether
    /// that one does.
    fn clones(&self) -> bool {
        false
    }

    /// Whether the lines of `node`, an inline box or the run's container, do not wrap by its own style (`white-space:
    /// nowrap`): what it holds may be boxes alone.
    fn unwrapped(&self, _node: u32) -> bool {
        false
    }
    fn cloned(&self, _node: u32) -> bool {
        false
    }
    /// The tab stops of the container's lines (None: those of the font each tab is in).
    fn stops(&self, _container: u32) -> Option<crate::text::Stops> {
        None
    }
    /// Whether a node that is not on the line keeps the texts beside it from kerning with one another: an absolute box, a float.
    fn parts(&self, _node: u32) -> bool {
        false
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
    /// A text run's content area over and under the lines' baseline.
    fn text_area(&self, font: &Font, style: &TextStyle) -> (f64, f64) {
        text::content_area(font, style)
    }
    /// How far the lines after the run's first start in: those a forced break is before, and the others (`text-indent`'s
    /// `each-line` and `hanging`).
    fn later_indents(&self) -> [f64; 2] {
        [0.0; 2]
    }
    /// Whether the run holds annotations, ruby columns' or emphasis marks, which its lines leave room for (`Breaker::reach`).
    fn annotated(&self) -> bool {
        false
    }
    /// An atomic inline's annotations; `None` for one without any.
    fn annotations(&self, _node: u32) -> Option<Annotations> {
        None
    }
    /// The text an atomic inline is set from (`text-combine-upright`), and how it wraps: lines break around it as around
    /// that text; `None` for any other.
    fn combined(&self, _node: u32) -> Option<(&str, (text::TextWrap, bool))> {
        None
    }
    /// Whether the lines have a central baseline (`vertical-rl`, `vertical-lr`).
    fn central(&self) -> bool {
        false
    }
    /// Whether the run's lines are a ruby column's, its base's or its annotation's: the inline boxes at their two ends
    /// reach the column's edges (Blink's `ApplyRubyAlign` puts the room it shares out in them).
    fn columned(&self) -> bool {
        false
    }
    /// Whether the lines' over side is where the blocks end (`vertical-lr`).
    fn turned_over(&self) -> bool {
        false
    }
    /// The container's own line box and font on the run's first line, when a `::first-line` styles it (`None` inside:
    /// without a font); its nodes are then read with `first_item` and `first_vertical_align` until that line ends.
    fn first_line(&self) -> Option<(Option<LineMetrics>, Em)> {
        None
    }
    /// What a node is on that line: a text that another stands for there is skipped, and the other one read.
    fn first_item(&self, node: u32) -> Item<'_> {
        self.item(node)
    }
    fn first_vertical_align(&self, node: u32) -> VerticalAlign {
        self.vertical_align(node)
    }
    /// The line box and the font of a container, an inline box or a line break, `fit` times as large (`text-fit`).
    fn fitted(&self, _node: u32, _fit: f64) -> (Option<LineMetrics>, Option<Em>) {
        (None, None)
    }
}

/// What `node` is on the line it was given on: a text that is only on a first line has no other item.
fn given_item<S: Source + ?Sized>(source: &S, node: u32) -> Item<'_> {
    match source.item(node) {
        Item::Skip => source.first_item(node),
        item => item,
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
    /// How much of the em is over the baseline (`FontTraits::em_ascent`; 0: not known).
    pub em_ascent: f64,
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
    /// A subtree aligned to the top (else to the bottom) of the subtree so aligned that it is in: its root's own ascent
    /// (descent), and its root.
    Within(bool, f64, u32),
    /// A subtree that `vertical-align: middle`, `text-top` or `text-bottom` on its root, an inline box, aligns by all it
    /// holds on the line: how far above its parent's baseline its root's is by the root's own box alone, and its root.
    Held(f64, u32),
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
        let screen = text::screen();
        let size = ((em.size * screen) as f32 * 64.0).round();
        if size.is_finite() { ((f64::from(size) / divisor).trunc() / 64.0 + 1.0) / screen } else { 0.0 }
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
        VerticalAlign::Top | VerticalAlign::Bottom => {
            let top = align == VerticalAlign::Top;
            let own = if top { ascent } else { descent };
            let anchor = match parent.place.anchor {
                Anchor::Line if top => Anchor::Top(own, node),
                Anchor::Line => Anchor::Bottom(own, node),
                _ => Anchor::Within(top, own, node),
            };
            return Place { shift: 0.0, anchor };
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
    /// How many characters it is, when there is a tab in it: 0 without.
    tabbed: usize,
}

/// A subtree aligned to its line's top or bottom, or by all it holds, on a line: its root, and how far above and below its
/// root's baseline it reaches there.
#[derive(Clone, Copy, Debug)]
struct Aligned {
    root: u32,
    to: AlignedTo,
    above: f64,
    below: f64,
    /// The root of the subtree it is aligned in, rather than in the line, and how far above that one's baseline its own is
    /// (`AlignedTo::Parent`: or above the line's).
    within: Option<u32>,
    raise: f64,
}

/// What an [`Aligned`] subtree is aligned to: the top or the bottom of its line or of the subtree it is in, or its parent's
/// baseline and font.
#[derive(Clone, Copy, Debug, PartialEq)]
enum AlignedTo {
    Top,
    Bottom,
    Parent,
}

impl AlignedTo {
    fn side(top: bool) -> AlignedTo {
        if top { AlignedTo::Top } else { AlignedTo::Bottom }
    }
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
            Anchor::Within(top, own, root) => {
                self.baseline_within(root).unwrap_or(if top { self.top + own } else { self.bottom - own }) - place.shift
            }
            Anchor::Held(own, root) => self.baseline_within(root).unwrap_or(self.baseline - own) - place.shift,
        }
    }

    /// The baseline of the root of a subtree aligned in another or by what it holds: from the one in the line that holds
    /// them all, or the line's.
    #[cold]
    #[inline(never)]
    fn baseline_within(self, mut root: u32) -> Option<f64> {
        let mut raise = 0.0;
        for _ in 0..self.aligned.len() {
            let aligned = self.aligned.iter().find(|aligned| aligned.root == root)?;
            raise += aligned.raise;
            match (aligned.within, aligned.to) {
                (Some(outer), _) => root = outer,
                (None, AlignedTo::Top) => return Some(self.top + aligned.above - raise),
                (None, AlignedTo::Bottom) => return Some(self.bottom - aligned.below - raise),
                (None, AlignedTo::Parent) => return Some(self.baseline - raise),
            }
        }
        None
    }
}

/// A run: the children of `container` from `first` up to `end` (exclusive; `None` is its last child).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Run {
    pub container: u32,
    pub first: u32,
    pub end: Option<u32>,
    /// How many times its own size its text is set at, on the line being read (`text-fit`): 1 but where a line is fitted
    /// (`Breaker::fit`).
    pub fit: f64,
}

/// Where the line breaker puts things.
pub(crate) trait Sink {
    /// Whether it takes what is on the lines: else they are only measured, each read once.
    fn takes(&self) -> bool {
        true
    }
    /// How many times its own size the text of the next line is set at. Only told by a run with a `text-fit`.
    fn fit(&mut self, _fit: f64) {}
    /// A word of a text run: its glyphs start at `x` on the line, on `baseline` (from the run's top).
    fn word(&mut self, _node: u32, _text: &str, _x: f64, _width: f64, _baseline: f64) {}
    /// `word`, one whose first or last letter kerns with another text's: its glyphs start at `x` all the same, but its own
    /// room starts `before` sooner and ends `after` sooner (either may be negative: `Font::second_share`).
    fn word_between(&mut self, node: u32, text: &str, x: f64, width: f64, baseline: f64, (_before, _after): (f64, f64)) {
        self.word(node, text, x, width, baseline);
    }
    /// White space of a text run the line keeps, `width` wide from `x`, on `baseline` (the piece's before it, the line's
    /// first): the painter's text run covers it, so a decoration is drawn under it as Edge draws it (an underline under
    /// a code line's indent and between its tokens). Not given in a line the bidi algorithm reorders.
    fn space(&mut self, _node: u32, _x: f64, _width: f64, _baseline: f64) {}
    /// Kept white space of `count` characters, a tab among them, as `space`.
    fn tab(&mut self, node: u32, x: f64, width: f64, baseline: f64, _count: usize) {
        self.space(node, x, width, baseline);
    }
    /// Kept white space that ends a line, as `space`: the boxes it is in reach past it, though it may hang.
    fn hang(&mut self, node: u32, x: f64, width: f64, baseline: f64) {
        self.space(node, x, width, baseline);
    }
    /// The hyphen `text` drawn after a soft one the line breaks at, in its text.
    fn hyphen(&mut self, node: u32, _text: &str, x: f64, width: f64, baseline: f64) {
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
    /// An absolute box (`Item::Place`) would be at `x` on the line: its left side there, or its right side in a
    /// right-to-left run of it (None: a line in the order of its pieces).
    fn place(&mut self, _node: u32, _x: f64, _right_to_left: Option<bool>) {}
    /// The same of one after the run's last line, on an empty line under it.
    fn below(&mut self, _node: u32, _x: f64, _right_to_left: Option<bool>) {}
    /// A forced break (`<br>`) ends its line at `x`, after what the line holds, on `baseline`.
    /// `flat`: its box is of no height, on the baseline.
    fn line_break(&mut self, _node: u32, _x: f64, _baseline: f64, _flat: bool) {}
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
    /// The start edge, or the `end` one, of an inline box that has its edges on each of its lines, where it goes on from the
    /// line before or on to the next one.
    fn again(&mut self, _node: u32, _x: f64, _baseline: f64, _width: f64, _end: bool) {}
    /// It puts the pieces of a line in another order: each starts where the one before it ends.
    fn reorders(&self) -> bool {
        false
    }
    /// The next line starts a paragraph of the bidi algorithm (the run's first line, and one after a forced break).
    fn paragraph(&mut self, _right_to_left: bool) {}
}

/// A piece a [`BidiSink`] holds until its line ends.
#[derive(Clone, Debug)]
enum Held {
    Word { node: u32, text: String, x: f64, width: f64, baseline: f64 },
    Atomic { node: u32, x: f64, top: f64, width: f64 },
    Open { node: u32, x: f64, baseline: f64, width: f64 },
    Close { node: u32, x: f64, baseline: f64, width: f64 },
    Again { node: u32, x: f64, baseline: f64, width: f64, end: bool },
    Place { node: u32, x: f64, right_to_left: bool },
    Break { node: u32, x: f64, baseline: f64, flat: bool },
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
    /// The base level of the paragraph the line is in: its container's direction, or its own with `unicode-bidi:
    /// plaintext`.
    paragraph: u8,
    /// The container is right to left: its frame is mirrored.
    mirrored: bool,
    /// The inline boxes open at this point whose `unicode-bidi` opens something, which a new paragraph opens again.
    around: Vec<(crate::text::UnicodeBidi, bool)>,
    /// A paragraph starts on the line held.
    starts: bool,
    held: Vec<Held>,
    /// Of its words that kern with another text's across an edge, by their place in `held`: `Sink::word_between`'s.
    shares: Vec<(usize, (f64, f64))>,
    /// The kept spaces that end the line, past its content: their text, place, width and baseline.
    hanging: Option<(u32, f64, f64, f64)>,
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
        self.shares.clear();
    }

    /// Reorders `held` and gives it to `inner`; `None`, nothing given, when a vector could not be allocated.
    #[inline(never)]
    fn reorder(&mut self, held: &[Held]) -> Option<()> {
        use crate::bidi::{self, Class};
        // A paragraph starts with nothing open but the inline boxes around it.
        if std::mem::take(&mut self.starts) {
            self.embeddings = bidi::Embeddings::default();
            for at in 0..self.around.len() {
                let (bidi, rtl) = self.around[at];
                let outer = self.around.len() - 1 - at;
                let rtl = if plain(bidi) { self.first_strong(held, 0, 0, outer) } else { rtl };
                self.embeddings.open_box(bidi, rtl, self.paragraph);
            }
        }
        // The inline boxes on the line, each start edge with its end edge.
        let edges = held.iter().filter(|piece| matches!(piece, Held::Open { .. } | Held::Close { .. } | Held::Again { .. })).count();
        let mut boxes: Vec<BoxOnLine> = with_room(edges)?;
        let mut open: Vec<(u32, usize)> = with_room(edges)?;
        for (index, piece) in held.iter().enumerate() {
            match *piece {
                Held::Open { node, .. } | Held::Again { node, end: false, .. } => {
                    open.push((node, boxes.len()));
                    boxes.push(BoxOnLine { open: Some(index), close: None });
                }
                Held::Close { node, .. } | Held::Again { node, .. } => match open.last() {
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
                | Held::Close { x, width, .. }
                | Held::Again { x, width, .. } => (x, width),
                Held::Place { x, .. } => (x, 0.0),
                Held::Break { .. } => continue,
            };
            if let Some(end) = end {
                let gap = x - end;
                if gap > crate::text::unit() + 1e-9 {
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
                        self.around.push((bidi, rtl));
                        let rtl = if plain(bidi) { self.first_strong(held, index + 1, 0, 0) } else { rtl };
                        self.embeddings.open_box(bidi, rtl, self.paragraph);
                    }
                }
                Held::Close { node, .. } => {
                    if let Some((bidi, _)) = (self.embedding)(node) {
                        self.around.pop();
                        self.embeddings.close_box(bidi, self.paragraph);
                    }
                }
                _ => {}
            }
            let (class, level) = match piece {
                // A word: a unit a character, each of its own class (the override's in one), the word's width on its
                // last (where what the line breaker rounded goes too).
                Held::Word { text, .. } if by_character && !text.is_empty() => {
                    // The explicit formatting characters in it open and close theirs, and are units no more (X9).
                    let from = units.len();
                    for (at, c) in text.char_indices() {
                        let next = at + c.len_utf8();
                        let mut embeddings = std::mem::take(&mut self.embeddings);
                        let formatting = embeddings.passes(c, self.paragraph, || self.first_strong(held, index, next, 0));
                        self.embeddings = embeddings;
                        if formatting {
                            continue;
                        }
                        let (level, over) = self.embeddings.here(self.paragraph);
                        let isolates = self.embeddings.isolates();
                        units.push(Unit {
                            piece: Some(index),
                            at: 2 * index + 1,
                            width: 0.0,
                            class: over.unwrap_or_else(|| bidi::char_class(c)),
                            level,
                            empty: false,
                            range: Some((at, next)),
                            isolates,
                        });
                    }
                    if units.len() > from {
                        if let Some(last) = units.last_mut() {
                            last.width = width;
                        }
                        continue;
                    }
                    // (Nothing but formatting characters.)
                    (Class::N, self.embeddings.here(self.paragraph).0)
                }
                // A word as one unit (a line past `CHARACTER_UNITS`, an empty word): its first strong character's class.
                Held::Word { text, .. } => {
                    let (level, over) = self.embeddings.word(text, self.paragraph);
                    (over.unwrap_or_else(|| bidi::text_class(text)), level)
                }
                Held::Atomic { .. } | Held::Place { .. } => {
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
        let reorders = self.mirrored
            || self.paragraph % 2 == 1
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
            if self.mirrored {
                order.reverse();
            }
        }
        // A line the algorithm leaves in its order, its words whole, is given as it was laid out; a word at an odd
        // (right-to-left) level in visual order (`visual_word`).
        if !split && self.shares.is_empty() && order.iter().enumerate().all(|(at, &unit)| at == unit) {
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
                    &Held::Place { node, x, .. } => self.inner.place(node, x, Some(right_to_left[index])),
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
            .find_map(Held::start)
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
        // Where a unit and the one at its right, in the line's frame, meet.
        let (shares, mirrored) = (std::mem::take(&mut self.shares), self.mirrored);
        let meet_at = |place: usize| {
            let (Some(&before), Some(&after)) = (order.get(place), order.get(place + 1)) else { return 0.0 };
            let level = run_levels[before] % 2;
            if shares.is_empty() || level != run_levels[after] % 2 {
                return 0.0;
            }
            meets(&shares, (units[before].piece, units[after].piece), (level == 1) == mirrored)
        };
        let mut met;
        let mut meet = 0.0;
        for (place, &unit) in order.iter().enumerate() {
            (met, meet) = (meet, meet_at(place));
            while next_opening < opening.len() && first[opening[next_opening]] == place {
                let index = opening[next_opening];
                next_opening += 1;
                match boxes[index].open.map(|open| &held[open]) {
                    Some(&Held::Open { node, baseline, width, .. }) => {
                        self.inner.open_sized(node, cursor - met, baseline, width);
                        cursor += width;
                    }
                    Some(&Held::Again { node, baseline, width, end, .. }) => {
                        self.inner.again(node, cursor, baseline, width, end);
                        cursor += width;
                    }
                    _ => {}
                }
            }
            match units[unit].piece.map(|piece| &held[piece]) {
                Some(Held::Word { node, text, width, baseline, .. }) => {
                    // A run of the word, or the whole word (as wide as the line breaker set it).
                    let (from, to) = units[unit].range.unwrap_or((0, text.len()));
                    let run_width = if (from, to) == (0, text.len()) { *width } else { units[unit].width };
                    let turned = (run_levels[unit] % 2 == 1).then(|| visual_word(&text[from..to]));
                    let text = turned.as_deref().unwrap_or(&text[from..to]);
                    self.inner.word_between(*node, text, cursor, run_width, *baseline, (met, meet));
                }
                Some(Held::Atomic { node, top, width, .. }) => self.inner.atomic_sized(*node, cursor, *top, *width),
                Some(Held::Place { node, .. }) => self.inner.place(*node, cursor, Some(run_levels[unit] % 2 == 1)),
                _ => {}
            }
            cursor += units[unit].width;
            // Inner boxes first.
            while next_closing < closing.len() && last[closing[next_closing]] == place {
                let index = closing[next_closing];
                next_closing += 1;
                match boxes[index].close.map(|close| &held[close]) {
                    Some(&Held::Close { node, baseline, width, .. }) => {
                        self.inner.close_sized(node, cursor - meet, baseline, width);
                        cursor += width;
                    }
                    Some(&Held::Again { node, baseline, width, end, .. }) => {
                        self.inner.again(node, cursor, baseline, width, end);
                        cursor += width;
                    }
                    _ => {}
                }
            }
        }
        for piece in held {
            if let Held::Break { node, x, baseline, flat } = *piece {
                self.inner.line_break(node, x, baseline, flat);
            }
        }
        Some(())
    }

    /// Whether the first strong character from the byte `at` of the held piece `from`, in the isolate it is in or the one
    /// `outer` isolates out of it, is right to left. (On this line: an isolate that has none there is left to right.)
    #[inline(never)]
    fn first_strong(&self, held: &[Held], from: usize, at: usize, outer: usize) -> bool {
        use crate::bidi::{FirstStrong, Strong};
        let mut search = FirstStrong::default();
        (0..outer).for_each(|_| search.enter());
        let mut at = at;
        for piece in held.get(from..).unwrap_or_default() {
            let found = match piece {
                Held::Word { text, .. } => search.text(text.get(at..).unwrap_or_default()),
                Held::Open { node, .. } if self.isolating(*node) => {
                    search.enter();
                    None
                }
                Held::Close { node, .. } if self.isolating(*node) => search.leave(),
                _ => None,
            };
            at = 0;
            if let Some(found) = found {
                return found == Strong::RightToLeft;
            }
        }
        false
    }

    fn isolating(&self, node: u32) -> bool {
        (self.embedding)(node).is_some_and(|(bidi, _)| crate::bidi::isolates(bidi))
    }

    /// Gives a piece to `inner` where the line breaker put it.
    fn give(&mut self, piece: &Held) {
        give_to(self.inner, piece);
    }
}

/// How much sooner than the first one's advance ends two of a line's pieces beside one another meet, their texts kerning
/// (`shares`, `BidiSink::shares`): the later one has its share of it, on the side they are set in (`forward`: it comes after
/// the other).
fn meets(shares: &[(usize, (f64, f64))], (before, after): (Option<usize>, Option<usize>), forward: bool) -> f64 {
    let (first, second) = if forward { (before, after) } else { (after, before) };
    let of = |piece: Option<usize>| shares.binary_search_by_key(&piece?, |(at, _)| *at).ok().map(|found| shares[found].1);
    match (of(first), of(second)) {
        (Some((_, end)), Some((start, _))) if end == start && first < second => if forward { end } else { -end },
        _ => 0.0,
    }
}

impl Held {
    /// Where it is on its line; a forced break has no place of its own.
    fn start(&self) -> Option<f64> {
        match *self {
            Held::Word { x, .. }
            | Held::Atomic { x, .. }
            | Held::Open { x, .. }
            | Held::Close { x, .. }
            | Held::Again { x, .. }
            | Held::Place { x, .. } => Some(x),
            Held::Break { .. } => None,
        }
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
            Held::Again { node, x, baseline, width, end } => inner.again(node, x, baseline, width, end),
            Held::Break { node, x, baseline, flat } => inner.line_break(node, x, baseline, flat),
            Held::Place { node, x, right_to_left } => inner.place(node, x, Some(right_to_left)),
        }
    }
}

impl Sink for BidiSink<'_> {
    // (Told between two lines: nothing of the one before is held.)
    fn fit(&mut self, fit: f64) {
        self.inner.fit(fit);
    }

    fn word(&mut self, node: u32, text: &str, x: f64, width: f64, baseline: f64) {
        let mut held = String::new();
        if held.try_reserve_exact(text.len()).is_err() {
            return self.pass(|inner| inner.word(node, text, x, width, baseline));
        }
        held.push_str(text);
        self.hold(Held::Word { node, text: held, x, width, baseline });
    }

    fn word_between(&mut self, node: u32, text: &str, x: f64, width: f64, baseline: f64, shares: (f64, f64)) {
        // (Without the memory for it, the two texts meet where the first one's advance ends.)
        if self.shares.try_reserve(1).is_ok() {
            self.shares.push((self.held.len(), shares));
        }
        self.word(node, text, x, width, baseline);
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
        self.starts = true;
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

    fn place(&mut self, node: u32, x: f64, _right_to_left: Option<bool>) {
        self.hold(Held::Place { node, x, right_to_left: self.paragraph % 2 == 1 });
    }

    fn below(&mut self, node: u32, x: f64, _right_to_left: Option<bool>) {
        self.inner.below(node, x, Some(self.paragraph % 2 == 1));
    }

    fn close_sized(&mut self, node: u32, x: f64, baseline: f64, width: f64) {
        self.hold(Held::Close { node, x, baseline, width });
    }

    fn again(&mut self, node: u32, x: f64, baseline: f64, width: f64, end: bool) {
        self.hold(Held::Again { node, x, baseline, width, end });
    }

    fn line_break(&mut self, node: u32, x: f64, baseline: f64, flat: bool) {
        self.hold(Held::Break { node, x, baseline, flat });
    }

    fn hang(&mut self, node: u32, x: f64, width: f64, baseline: f64) {
        self.hanging = Some((node, x, width, baseline));
    }

    /// (After the last word: where that word's text goes on.)
    fn hyphen(&mut self, node: u32, text: &str, x: f64, width: f64, baseline: f64) {
        self.word(node, text, x, width, baseline);
    }

    fn line(&mut self, top: f64, height: f64, baseline: f64) {
        // Spaces at a line's end are at its paragraph's end, whatever is before them (UAX #9 L1).
        if let Some((node, x, width, baseline)) = self.hanging.take() {
            let onwards = (self.paragraph % 2 == 1) == self.mirrored;
            let x = if onwards { x } else { self.held.iter().find_map(Held::start).unwrap_or(x) - width };
            self.inner.hang(node, x, width, baseline);
        }
        self.flush();
        self.passing = false;
        self.inner.line(top, height, baseline);
    }

    fn reorders(&self) -> bool {
        true
    }

    fn paragraph(&mut self, right_to_left: bool) {
        self.paragraph = u8::from(right_to_left);
        self.starts = true;
    }
}

/// Whether what an inline box holds gives its direction.
fn plain(bidi: crate::text::UnicodeBidi) -> bool {
    matches!(bidi, crate::text::UnicodeBidi::Plaintext | crate::text::UnicodeBidi::PlaintextAligned)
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
    /// What the break that ends the run, if one does, clears: `height` goes as far.
    pub clear: Clear,
    /// How far annotations (ruby's, emphasis marks) reach out of the lines: over the first line's top (the container finds
    /// room for them, and moves the run down by what is missing) and under the last one's bottom. Below zero, the room the
    /// line's content leaves there.
    pub over: f64,
    pub under: f64,
    /// How much the first and the last line are scaled (`text-fit`); `None` where nothing scales any.
    pub fits: Option<[f64; 2]>,
}

/// Where the content of a line starts and ends across it, its annotations with it (`Breaker::reach`).
struct Reach<'a> {
    source: &'a dyn Source,
    /// The run's container, and its font.
    container: (u32, Em),
    /// The line's (`Run::fit`).
    fit: f64,
    /// The line's content, and its annotations.
    content: [f64; 2],
    annotations: [f64; 2],
    ruby: RubyLine,
}

impl Reach<'_> {
    fn hold(&mut self, baseline: f64, (over, under): (f64, f64)) {
        self.content = [self.content[0].min(baseline - over), self.content[1].max(baseline + under)];
    }

    /// Annotations `over` and `under` high past `top` and `bottom`.
    fn annotate(&mut self, top: f64, bottom: f64, over: f64, under: f64) {
        if over > 0.0 {
            self.annotations[0] = self.annotations[0].min(top - over);
        }
        if under > 0.0 {
            self.annotations[1] = self.annotations[1].max(bottom + under);
        }
    }
}

impl Reach<'_> {
    /// The content area of a text's element, which may be another font's than the one its letters are drawn in; `None`
    /// when no box around it has a font.
    fn area(&self, node: u32) -> Option<(f64, f64)> {
        let mut at = self.source.parent(node);
        let em = loop {
            match at {
                Some(parent) if parent != self.container.0 => {
                    if let Item::Inline { em: Some(em), .. } = self.source.item(parent) {
                        break if self.fit == 1.0 { em } else { self.source.fitted(parent, self.fit).1.unwrap_or(em) };
                    }
                    at = self.source.parent(parent);
                }
                _ => break self.container.1,
            }
        };
        (em.size > 0.0).then_some((em.ascent, em.descent))
    }

    /// Text of `node` on `baseline`, `marked` when it has a character that emphasis marks are drawn over.
    fn text(&mut self, node: u32, baseline: f64, marked: bool) {
        if let Item::Text { font, style, .. } = given_item(self.source, node) {
            let style = &style.fitted(self.fit);
            let traits = text::scaled_traits(font, style);
            let edges = em_edges(style.font_size, traits.em_ascent, self.area(node).unwrap_or_else(|| self.source.text_area(font, style)), self.source.central());
            self.hold(baseline, edges);
            if marked {
                self.annotate(baseline - edges.0, baseline + edges.1, traits.over, traits.under);
            }
        }
    }
}

impl Sink for Reach<'_> {
    fn word(&mut self, node: u32, text: &str, _x: f64, _width: f64, baseline: f64) {
        // (An empty line's word is empty: no room for marks there, Chromium 152.)
        self.text(node, baseline, !text.is_empty());
    }

    fn space(&mut self, node: u32, _x: f64, _width: f64, baseline: f64) {
        // Marks are not drawn over spaces, but a line of kept ones has their room; one of tabs alone has not (Chromium
        // 152, WPT css-text-decor `text-emphasis-style-property-010*`).
        let marked = matches!(given_item(self.source, node), Item::Text { text, .. }
            if text.chars().any(|c| c.is_whitespace() && !matches!(c, '\t' | '\n' | '\r')));
        self.text(node, baseline, marked);
    }

    fn atomic(&mut self, node: u32, _x: f64, top: f64) {
        let Item::Atomic { height, baseline, .. } = self.source.item(node) else { return };
        match self.source.annotations(node) {
            Some(Annotations { over, under, base, ruby }) => {
                match base {
                    Some(base) => {
                        let edges = em_edges(base.size, base.em_ascent, (base.ascent, base.descent), self.source.central());
                        self.hold(top + baseline, ruby.map_or(edges, |ruby| ruby.texts(edges)));
                    }
                    None => self.hold(top, (0.0, height)),
                }
                match ruby {
                    Some(ruby) => self.ruby.hold(&ruby, top + baseline, top, top + height),
                    None => self.annotate(top, top + height, over, under),
                }
            }
            None => self.hold(top, (0.0, height)),
        }
    }
}

/// A line of a ruby column (`Source::columned`): the room before what it holds is in the inline boxes that start there, the
/// room after it in those that end there.
struct ColumnLine<'a> {
    sink: &'a mut dyn Sink,
    /// The room before the line's content and after it.
    room: [f64; 2],
    /// Something of the line came.
    started: bool,
    /// The edges that ended since the last of it: node, place, baseline and width.
    ends: Vec<(u32, f64, f64, f64)>,
}

impl ColumnLine<'_> {
    /// Something of the line comes: the boxes that ended before it end where they did.
    fn holds(&mut self) {
        self.started = true;
        for (node, x, baseline, width) in self.ends.drain(..) {
            self.sink.close_sized(node, x, baseline, width);
        }
    }

    fn finish(mut self) {
        for (node, x, baseline, width) in self.ends.drain(..) {
            self.sink.close_sized(node, x + self.room[1], baseline, width);
        }
    }
}

impl Sink for ColumnLine<'_> {
    fn word(&mut self, node: u32, text: &str, x: f64, width: f64, baseline: f64) {
        self.holds();
        self.sink.word(node, text, x, width, baseline);
    }

    fn word_between(&mut self, node: u32, text: &str, x: f64, width: f64, baseline: f64, shares: (f64, f64)) {
        self.holds();
        self.sink.word_between(node, text, x, width, baseline, shares);
    }

    fn space(&mut self, node: u32, x: f64, width: f64, baseline: f64) {
        self.holds();
        self.sink.space(node, x, width, baseline);
    }

    fn hang(&mut self, node: u32, x: f64, width: f64, baseline: f64) {
        self.holds();
        self.sink.hang(node, x, width, baseline);
    }

    fn hyphen(&mut self, node: u32, text: &str, x: f64, width: f64, baseline: f64) {
        self.holds();
        self.sink.hyphen(node, text, x, width, baseline);
    }

    fn atomic_sized(&mut self, node: u32, x: f64, top: f64, width: f64) {
        self.holds();
        self.sink.atomic_sized(node, x, top, width);
    }

    fn block(&mut self, node: u32, x: f64, top: f64) {
        self.holds();
        self.sink.block(node, x, top);
    }

    fn open_sized(&mut self, node: u32, x: f64, baseline: f64, width: f64) {
        if self.started {
            self.holds();
        }
        self.sink.open_sized(node, if self.started { x } else { x - self.room[0] }, baseline, width);
    }

    fn close_sized(&mut self, node: u32, x: f64, baseline: f64, width: f64) {
        if self.started && self.ends.try_reserve(1).is_ok() {
            self.ends.push((node, x, baseline, width));
        } else {
            self.sink.close_sized(node, x, baseline, width);
        }
    }

    fn again(&mut self, node: u32, x: f64, baseline: f64, width: f64, end: bool) {
        self.sink.again(node, x, baseline, width, end);
    }

    fn place(&mut self, node: u32, x: f64, right_to_left: Option<bool>) {
        self.sink.place(node, x, right_to_left);
    }

    fn line_break(&mut self, node: u32, x: f64, baseline: f64, flat: bool) {
        self.sink.line_break(node, x, baseline, flat);
    }

    fn reorders(&self) -> bool {
        self.sink.reorders()
    }
}

/// A line that nothing is made of (its shares are counted).
struct Nowhere;

impl Sink for Nowhere {
    fn takes(&self) -> bool {
        false
    }
}

/// A justified line that takes room in its words too (`text::Shares`): each of its pieces after the room before it, its
/// words in parts, the room in the boxes of the characters it is taken at.
struct StretchedLine<'a> {
    source: &'a dyn Source,
    sink: &'a mut dyn Sink,
    shares: text::Shares,
    /// The line's (`Run::fit`).
    fit: f64,
    /// The room taken so far.
    moved: f64,
}

impl Sink for StretchedLine<'_> {
    fn word(&mut self, node: u32, word: &str, x: f64, width: f64, baseline: f64) {
        let Item::Text { font, style, .. } = given_item(self.source, node) else { return };
        let style = &style.fitted(self.fit);
        self.shares.of(style.justify);
        let StretchedLine { sink, shares, moved, .. } = self;
        let mut at = x + *moved;
        // (What the word's width has more than its characters is after them.)
        let mut left = width;
        let mut placed = 0;
        text::stretch_word(font, style, word, shares, &mut |part, before, wide, after| {
            if before > 0.0 {
                sink.space(node, at, before, baseline);
                at += before;
            }
            placed += part.len();
            let wide = if placed == word.len() { left } else { wide };
            left -= wide;
            sink.word(node, part, at, wide, baseline);
            at += wide;
            if after > 0.0 {
                sink.space(node, at, after, baseline);
                at += after;
            }
            *moved += before + after;
        });
    }

    fn space(&mut self, node: u32, x: f64, width: f64, baseline: f64) {
        self.tab(node, x, width, baseline, kept_spaces(&given_item(self.source, node), self.fit, width));
    }

    // (Each kept space and each tab is one: Chromium 152 widens the tabs too, once they are at their stops.)
    fn tab(&mut self, node: u32, x: f64, width: f64, baseline: f64, count: usize) {
        if let Item::Text { style, .. } = given_item(self.source, node) {
            self.shares.of(style.justify);
        }
        let room: f64 = (0..count.min(MAX_KEPT_SPACES)).map(|_| self.shares.cluster(' ').1).sum();
        self.sink.space(node, x + self.moved, width + room, baseline);
        self.moved += room;
    }

    fn hang(&mut self, node: u32, x: f64, width: f64, baseline: f64) {
        self.sink.hang(node, x + self.moved, width, baseline);
    }

    fn hyphen(&mut self, node: u32, text: &str, x: f64, width: f64, baseline: f64) {
        self.sink.hyphen(node, text, x + self.moved, width, baseline);
    }

    fn atomic_sized(&mut self, node: u32, x: f64, top: f64, width: f64) {
        self.shares.other();
        self.sink.atomic_sized(node, x + self.moved, top, width);
    }

    fn block(&mut self, node: u32, x: f64, top: f64) {
        self.sink.block(node, x, top);
    }

    fn open_sized(&mut self, node: u32, x: f64, baseline: f64, width: f64) {
        self.sink.open_sized(node, x + self.moved, baseline, width);
    }

    fn close_sized(&mut self, node: u32, x: f64, baseline: f64, width: f64) {
        self.sink.close_sized(node, x + self.moved, baseline, width);
    }

    fn again(&mut self, node: u32, x: f64, baseline: f64, width: f64, end: bool) {
        self.sink.again(node, x + self.moved, baseline, width, end);
    }

    fn place(&mut self, node: u32, x: f64, right_to_left: Option<bool>) {
        self.sink.place(node, x + self.moved, right_to_left);
    }

    fn line_break(&mut self, node: u32, x: f64, baseline: f64, flat: bool) {
        self.sink.line_break(node, x + self.moved, baseline, flat);
    }

    fn reorders(&self) -> bool {
        self.sink.reorders()
    }
}

/// The most kept characters of one gap a justified line gives room to.
const MAX_KEPT_SPACES: usize = 10_000;

/// How many spaces of a text are `width` wide on a line of its size times `fit`: one where they collapse.
fn kept_spaces(item: &Item<'_>, fit: f64, width: f64) -> usize {
    match item {
        Item::Text { font, style, .. } if style.white_space.keeps_spaces() => {
            (width / text::word_width(font, &style.fitted(fit), " ")).round().clamp(1.0, MAX_KEPT_SPACES as f64) as usize
        }
        _ => 1,
    }
}

/// An ellipsis in a font, three dots where it has none, and its width.
pub(crate) fn ellipsis_of(font: &Font, style: &TextStyle) -> (&'static str, f64) {
    let dots = if font.advance('…') > 0.0 { "…" } else { "..." };
    (dots, text::word_width(font, style, dots))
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
    fn text_node(&self, node: u32) -> u32 {
        // A link's own colour and font stop with the link. Use a direct text
        // child of the block for the marker when the run starts with one.
        // One that stands for a text on the first line has that line's.
        if (self.source.parent(node) != Some(self.run.container) || matches!(self.source.item(node), Item::Skip))
            && matches!(self.source.item(self.run.first), Item::Text { .. })
        {
            self.run.first
        } else {
            node
        }
    }

    fn room(&self, owner: u32, x: f64) -> f64 {
        let Item::Text { font, style, .. } = given_item(self.source, owner) else { return 0.0 };
        let width = ellipsis_of(font, &style.fitted(self.run.fit)).1;
        // Chromium keeps the existing alignment when the complete text and
        // marker fit the line, even when end alignment clips the marker.
        if width <= self.spare + FIT_EPSILON { f64::INFINITY } else { self.edge - width - x }
    }

    fn finish(self, baseline: f64) {
        // A blank line between two forced breaks can use the run's first face.
        let node = self.owner.unwrap_or(self.run.first);
        if let Item::Text { font, style, .. } = given_item(self.source, node) {
            let (dots, width) = ellipsis_of(font, &style.fitted(self.run.fit));
            self.sink.word(node, dots, self.end, width, baseline);
        }
    }
}

impl Sink for EllipsizedLine<'_> {
    fn word(&mut self, node: u32, word: &str, x: f64, width: f64, baseline: f64) {
        if self.trimmed {
            return;
        }
        let Item::Text { font, style, .. } = given_item(self.source, node) else { return };
        let owner = self.text_node(node);
        let room = self.room(owner, x);
        let (word, width) = if width > room + FIT_EPSILON {
            self.trimmed = true;
            // split_point keeps at least one cluster. Drop even that one if
            // the remaining room after a previous word cannot contain it.
            let style = style.fitted(self.run.fit);
            let cut = text::split_point(font, &style, word, room).unwrap_or(word.len());
            let head = &word[..cut];
            let advance = text::word_width(font, &style, head);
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

    fn hyphen(&mut self, node: u32, text: &str, x: f64, width: f64, baseline: f64) {
        if !self.trimmed && self.room(self.text_node(node), x) + FIT_EPSILON >= width {
            self.sink.hyphen(node, text, x, width, baseline);
            self.end = x + width;
        }
    }

    fn space(&mut self, node: u32, x: f64, width: f64, baseline: f64) {
        if self.trimmed {
            return;
        }
        let Item::Text { style, .. } = given_item(self.source, node) else { return };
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

    fn again(&mut self, node: u32, x: f64, baseline: f64, width: f64, end: bool) {
        self.sink.again(node, x, baseline, width, end);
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

    fn line_break(&mut self, node: u32, x: f64, baseline: f64, flat: bool) {
        self.sink.line_break(node, x, baseline, flat);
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
    /// A break opportunity that takes no room (a zero-width space, after a hyphen, between two ideographs). `kern`: how
    /// the letters on its two sides kern in the text `node` when the line goes on there (Chromium shapes a text whole and
    /// again where it breaks: Hiragino's kana, "well-known" in Arial).
    Opportunity { node: u32, kern: f64 },
    Atomic {
        node: u32,
        width: f64,
        height: f64,
        baseline: f64,
        place: Place,
        /// Whether a line may break before and after it (its parent's `white-space` wraps).
        breaks: bool,
    },
    /// An inline box's start edge, glued to what follows it, with its own font's extent; `mark`: an absolute box's
    /// place (`Item::Place`), as an empty inline box.
    Open {
        node: u32,
        width: f64,
        ascent: f64,
        descent: f64,
        place: Place,
        mark: bool,
    },
    /// An inline box's end edge, glued to what precedes it.
    Close {
        node: u32,
        width: f64,
        ascent: f64,
        descent: f64,
        place: Place,
        mark: bool,
    },
    /// A block inside an inline box: alone on its line.
    Block { node: u32, width: f64, height: f64, margins: [f64; 2], baselines: [f64; 2], through: bool },
    /// A forced break: a `<br>` (its node, its font's extent), or a text run's newline (no node, no extent).
    Break {
        node: Option<u32>,
        ascent: f64,
        descent: f64,
        place: Place,
    },
}

impl Piece<'_> {
    /// A break opportunity across which nothing kerns.
    const OPPORTUNITY: Piece<'static> = Piece::Opportunity { node: NO_ITEM, kern: 0.0 };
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

/// Where the aligned subtrees of a line that are in others are in them, the innermost first, and how far those reach with
/// them (Chromium 152 `InlineLayoutStateStack::MetricsForTopAndBottomAlign`): what holds the tallest of them grows for it,
/// down when it is aligned to the top, up when to the bottom, then each goes to its top or its bottom.
#[cold]
#[inline(never)]
fn align_within(found: &mut [Aligned]) {
    let depth = |found: &[Aligned], mut at: Aligned| {
        let mut depth = 0;
        while let Some(outer) = at.within.and_then(|outer| found.iter().find(|known| known.root == outer))
            && depth < found.len()
        {
            (at, depth) = (*outer, depth + 1);
        }
        depth
    };
    let deepest = found.iter().map(|&aligned| depth(found, aligned)).max().unwrap_or(0);
    for level in (0..deepest).rev() {
        for at in 0..found.len() {
            let outer = found[at];
            if depth(found, outer) != level {
                continue;
            }
            let own = if (outer.above + outer.below).is_finite() { (outer.above, outer.below) } else { (0.0, 0.0) };
            let (mut room, mut whole) = (own, own);
            let in_it = |inner: &Aligned| inner.within == Some(outer.root) && inner.to != AlignedTo::Parent;
            for inner in found.iter().filter(|inner| in_it(inner)) {
                let height = inner.above + inner.below;
                if height.is_finite() && height > room.0 + room.1 {
                    room = if inner.to == AlignedTo::Top { (own.0, height - own.0) } else { (height - own.1, own.1) };
                }
            }
            for inner in found.iter_mut().filter(|inner| in_it(inner)) {
                if (inner.above + inner.below).is_finite() {
                    inner.raise = if inner.to == AlignedTo::Top { room.0 - inner.above } else { inner.below - room.1 };
                    whole = (whole.0.max(inner.above + inner.raise), whole.1.max(inner.below - inner.raise));
                }
            }
            (found[at].above, found[at].below) = whole;
        }
    }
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

/// `text` as a run set right to left draws it: its characters from the last one to the first, each with its marks.
#[inline(never)]
fn flipped(text: &str) -> String {
    let mut flipped = String::with_capacity(text.len());
    let mut end = text.len();
    for (start, character) in text.char_indices().rev() {
        if start == 0 || !holds_to_previous(character) {
            flipped.push_str(&text[start..end]);
            end = start;
        }
    }
    flipped
}

/// The part of the kerning between two texts that is on the later one's side: the half Chromium gives the second glyph,
/// or, when both are set right to left, what it gives the first one.
fn later_share(font: &Font, kerning: f64, reversed: bool) -> f64 {
    if reversed { kerning - font.second_share(kerning) } else { font.second_share(kerning) }
}

/// How many pieces a cursor holds.
const READ_AHEAD: usize = 5;
type Queue<'s> = [Option<Piece<'s>>; READ_AHEAD];

/// The run's pieces, in order.
struct Cursor<'s, S: Source> {
    source: &'s S,
    run: Run,
    /// The next node to read, or `None` at the run's end.
    node: Option<u32>,
    reading: Option<Reading<'s>>,
    /// Pieces read ahead, the first one next: four at most, and the one before them put back (`unread`).
    queued: Queue<'s>,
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
    /// Of a look-ahead: a box that is not on the line, but parts the texts beside it (`Source::parts`), was passed over.
    parted: bool,
    /// Of the kerning of the last word (or space) with the next text, what is in that text's first letter
    /// (`Font::second_share`): the edges of the inline boxes between them are before it.
    late: f64,
    /// The last text opened that a room of `text-autospace` is in or before, and whether the next text has one before its
    /// first letter (`room_after`).
    rooms: Rooms,
    /// Something other than a text came since the last one opened.
    apart: bool,
    /// The last character of the last word given, while only edges and opportunities came after it: the next text's
    /// first word touches it, and they may break apart as the first one's text says (`text::breaks_across`; Chromium
    /// asks it at the end of each item, in that item's style; whether it keeps white space as letters:
    /// `white-space: break-spaces`).
    last: Option<(&'s str, Option<(text::TextWrap, bool)>)>,
    /// The character that touches that word before it, in another text or not: a hyphen alone in its text (one that a fallback font
    /// has, or `12<b>-</b>34`) starts no word.
    earlier: Option<char>,
    /// How many pieces `next` gave: where the cursor is in the run.
    given: usize,
    /// The last letter of the texts opened: white space after it is of its script (`Words::after`).
    letter: Option<char>,
    /// It is on the run's first line, which has a style of its own (`Source::first_line`).
    first: bool,
    /// How the last inline box asked about wraps its lines, by the first of its texts (`wrap_in`): asked at each atomic
    /// inline and each end edge, and always the same.
    wrapping: std::cell::Cell<Option<(Option<u32>, Wrapping)>>,
}

/// What the first texts of an inline box say of how its lines wrap.
#[derive(Clone, Copy, Debug)]
enum Wrapping {
    /// It has a text: whether it wraps, and how.
    Told(Option<(text::TextWrap, bool)>),
    /// No text among its first children.
    Untold,
}

/// Where the last room of `text-autospace` in the paragraph is: nowhere yet, in or before the text being read, or before.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum LastRoom {
    #[default]
    Never,
    Here,
    Before,
}

/// What a cursor knows of `text-autospace`'s rooms between texts (`Cursor::room_after`).
#[derive(Clone, Copy, Debug, Default)]
struct Rooms {
    last: LastRoom,
    /// There is one before the next text: what of it is that text's to give, and whether the two are parts of one text.
    next: Option<(f64, bool)>,
    /// What the text being read has yet to give before its first letter, likewise.
    here: (f64, bool),
    /// Something is between the text being read and the one before: they are no parts of one text.
    apart: bool,
}

impl Rooms {
    /// A text is opened, with a room `inside` it or not, something between it and the one before (`apart`) or not.
    fn open(&mut self, inside: bool, apart: bool) {
        self.last = match self.last {
            _ if inside || self.next.is_some() => LastRoom::Here,
            LastRoom::Here if apart => LastRoom::Before,
            last => last,
        };
        (self.here, self.apart) = (self.next.take().unwrap_or_default(), apart);
    }
}

/// How far a cursor is on a first line, whatever the style its texts have there (which may cut them in other runs): how
/// many edges, atomic inlines, blocks and breaks it gave, the words between white space since the last of them, and the
/// characters of the last word.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Tally {
    marks: u32,
    words: u32,
    letters: u32,
}

impl Tally {
    fn count(&mut self, piece: &Piece<'_>) {
        match *piece {
            Piece::Word { text, .. } => self.letters += text.chars().count() as u32,
            Piece::Space { .. } if self.letters > 0 => (self.words, self.letters) = (self.words + 1, 0),
            Piece::Space { .. } | Piece::Opportunity { .. } => {}
            // The box around a text's runs, which has no font.
            Piece::Open { width: 0.0, ascent: f64::NEG_INFINITY, .. } | Piece::Close { width: 0.0, ascent: f64::NEG_INFINITY, .. } => {}
            _ => *self = Tally { marks: self.marks + 1, words: 0, letters: 0 },
        }
    }
}

/// What `Cursor::next` changes when it gives a piece, but for what it has read (`Cursor::unread`).
#[derive(Clone, Copy)]
struct Mark<'s> {
    spaced: bool,
    tied: bool,
    last: Option<(&'s str, Option<(text::TextWrap, bool)>)>,
    earlier: Option<char>,
    given: usize,
}

/// How a text's lines break between its letters, and whether its white space is letters too.
/// `Source::combined` from an atomic inline's children: the text it holds first, when it is a combined one.
pub(crate) fn combined_text<'a>(
    node: u32,
    first_child: impl Fn(u32) -> Option<u32>,
    text: impl Fn(u32) -> Option<(&'a str, &'a TextStyle)>,
) -> Option<(&'a str, (text::TextWrap, bool))> {
    // (Its cell, its line, the runs of its faces.)
    let mut at = node;
    for _ in 0..4 {
        at = first_child(at)?;
        if let Some((text, style)) = text(at) {
            return (style.combine_upright && !text.is_empty()).then(|| (text, wrapping(style)));
        }
    }
    None
}

fn wrapping(style: &TextStyle) -> (text::TextWrap, bool) {
    (style.wrap, style.white_space == text::WhiteSpace::BreakSpaces)
}

#[cfg(test)]
thread_local! {
    /// How many copies of a cursor a test's thread made.
    static COPIES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl<S: Source> Clone for Cursor<'_, S> {
    fn clone(&self) -> Self {
        #[cfg(test)]
        COPIES.with(|copies| copies.set(copies.get() + 1));
        Cursor {
            source: self.source,
            run: self.run,
            node: self.node,
            reading: self.reading.clone(),
            // (They are half a kilobyte, and most often one: the rest is not copied.)
            queued: {
                let mut queued = [const { None }; READ_AHEAD];
                for (copy, piece) in queued.iter_mut().zip(&self.queued) {
                    let Some(piece) = piece else { break };
                    *copy = Some(*piece);
                }
                queued
            },
            cut: self.cut,
            spaced: self.spaced,
            tied: self.tied,
            closing: self.closing,
            owed: self.owed,
            root: self.root,
            context: self.context,
            peeking: self.peeking,
            parted: self.parted,
            late: self.late,
            rooms: self.rooms,
            apart: self.apart,
            last: self.last,
            earlier: self.earlier,
            given: self.given,
            letter: self.letter,
            first: self.first,
            wrapping: self.wrapping.clone(),
        }
    }
}

impl<'s, S: Source> Cursor<'s, S> {
    /// Whether the text being read has nothing left: its last piece was the newline that ends it.
    fn ends_its_text(&self) -> bool {
        self.reading.as_ref().is_some_and(|reading| {
            reading.words.at_end() && reading.segments.clone().is_none_or(|mut segments| segments.next().is_none())
        })
    }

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
            queued: [None; READ_AHEAD],
            cut: None,
            spaced: false,
            tied: false,
            closing: None,
            owed: false,
            root,
            context: root,
            peeking: false,
            parted: false,
            late: 0.0,
            rooms: Rooms::default(),
            apart: true,
            last: None,
            earlier: None,
            given: 0,
            letter: None,
            first: false,
            wrapping: std::cell::Cell::new(None),
        }
    }

    /// What `node` is on the line being read.
    fn item(&self, node: u32) -> Item<'s> {
        if self.first { self.source.first_item(node) } else { self.source.item(node) }
    }

    fn vertical_align(&self, node: u32) -> VerticalAlign {
        if self.first { self.source.first_vertical_align(node) } else { self.source.vertical_align(node) }
    }

    /// The kerning after `last`, the last character of a text in `font` with `style` at `place`, with the first
    /// character of the next one: when only edges of no width come between them and the next is set in the same font,
    /// size, spacing and `font-kerning` at the same place (Edge 158 shapes text across inline boxes that take no room,
    /// as one run: `P<span>A</span>` kerns P and A, the kerning in P's advance; padding, a margin, a border, another
    /// font or spacing, or a `vertical-align` keeps them apart).
    /// Texts set right to left kern the other way round (`Reading::reversed`), and none does across the edge of a box
    /// that opens something for the bidi algorithm: its text is a run of its own.
    fn kern_after(&self, last: char, font: &Font, style: &TextStyle, place: Place, reversed: bool) -> f64 {
        // (Without the room of `text-autospace`: `Cursor::room_after`.)
        let kern = |next| if reversed { text::kern_alone(font, style, next, last) } else { text::kern_alone(font, style, last, next) };
        let mut peek = self.clone();
        (peek.peeking, peek.parted) = (true, false);
        loop {
            match peek.next_raw() {
                // (An absolute box or a float, even an empty one, is a character of its own in the text Chromium shapes: Edge 159,
                // probed; WPT css-text `text-transform-capitalize-034`.)
                _ if peek.parted => return 0.0,
                Some(Piece::Open { node, .. } | Piece::Close { node, .. }) if self.source.embedding(node).is_some() => return 0.0,
                Some(Piece::Open { width, .. } | Piece::Close { width, .. }) if width == 0.0 => {}
                // Where CJK text may break between the two texts: they kern all the same when the line goes on.
                Some(Piece::Opportunity { .. }) => {}
                // (White space after white space collapses.)
                Some(Piece::Space { kept: false, .. }) if last == ' ' => {}
                // The next text starts with collapsible white space: the word kerns with it, as with a space of its
                // own text (Chromium shapes an inline formatting context's text as one string,
                // `inline/inline_items_builder.cc` and `inline/inline_node.cc` `InlineNode::ShapeText`; Edge 158, WPT
                // CSS2 `line-height-125`: the L of `<span>FAIL</span> <span>` is 1.86 narrower at 50 px, Times New
                // Roman's "L, space" pair).
                Some(Piece::Space { node, kept: false, .. }) if last != ' ' && peek.context.place == place => {
                    let Item::Text { font: next, style: next_style, .. } = self.item(node) else {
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
                    return if same && continues(&peek) { kern(' ') } else { 0.0 };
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
                    // (White space is of the script of the letter before it: `Words::across`.)
                    let apart = last == ' ' && self.letter.is_some_and(|letter| text::script::differ(letter, first));
                    return if same && !apart { kern(first) } else { 0.0 };
                }
                _ => return 0.0,
            }
        }
    }

    /// The room `text-autospace` puts between a text that ends with `word` and the next one, whatever its font is and the
    /// edges between them are: what is after the first one, in its size. The next one has it before its first letter
    /// instead, in its own, when the last room of the paragraph was before the first one, or that one is set right to left
    /// (Chromium 152, probed; Blink's `TextAutoSpace` knows of the first one only when its last room was there). Between two
    /// parts of one text (one a fallback font has) it goes where a line breaks there.
    #[inline(never)]
    fn room_after(&mut self, word: &str, style: &TextStyle, reversed: bool) -> f64 {
        let Some(last) = word.chars().rev().find(|&c| !holds_to_previous(c)) else { return 0.0 };
        let mut peek = self.clone();
        (peek.peeking, peek.apart) = (true, false);
        let (room, size) = loop {
            match peek.next_raw() {
                Some(Piece::Open { .. } | Piece::Close { .. } | Piece::Opportunity { .. }) => {}
                Some(Piece::Word { text, .. }) => {
                    let Some(next) = peek.reading.as_ref().filter(|reading| reading.style.autospace) else { return 0.0 };
                    break (text.chars().next().map_or(0.0, |first| text::autospace::between(last, first)), next.style.font_size);
                }
                _ => return 0.0,
            }
        };
        if room == 0.0 {
            return 0.0;
        }
        let one = !peek.rooms.apart;
        let after = !one && self.rooms.last != LastRoom::Before && !reversed;
        self.rooms.next = Some((if after { 0.0 } else if one { room * style.font_size } else { room * size }, one));
        if after { room * style.font_size } else { 0.0 }
    }

    /// Whether `node`'s text is set right to left whatever its characters: the nearest inline box around it that
    /// opens something for the bidi algorithm, or the container, is a right-to-left override (`unicode-bidi:
    /// bidi-override` or `isolate-override` with `direction: rtl`).
    fn overridden_rtl(&self, node: u32) -> bool {
        let mut at = self.source.parent(node);
        // No deeper than a tree can be.
        for _ in 0..1024 {
            let Some(parent) = at.filter(|&parent| parent != self.run.container) else {
                return self.source.overrides(self.run.container);
            };
            if let Some((bidi, rtl)) = self.source.embedding(parent) {
                return rtl
                    && bidi.overrides();
            }
            at = self.source.parent(parent);
        }
        false
    }

    /// Whether `node`'s text is in a right-to-left context: what the nearest inline box around it opens for the bidi
    /// algorithm says, or the container.
    fn in_right_to_left(&self, node: u32) -> bool {
        let mut at = self.source.parent(node);
        for _ in 0..1024 {
            let Some(parent) = at.filter(|&parent| parent != self.run.container) else { break };
            if let Some((_, rtl)) = self.source.embedding(parent) {
                return rtl;
            }
            at = self.source.parent(parent);
        }
        self.source.right_to_left(self.run.container)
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
        match self.item(node) {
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
        let to = self.vertical_align(node);
        let mut place = align(outer, node, to, ascent, descent, line_height);
        if matches!(to, VerticalAlign::Middle | VerticalAlign::TextTop | VerticalAlign::TextBottom) && self.holds_more(node) {
            place = Place { shift: 0.0, anchor: Anchor::Held(place.shift - outer.place.shift, node) };
        }
        Context { place, em: em.unwrap_or(outer.em) }
    }

    /// Whether the inline box `node` holds more than a text of its own, as high as its own line box.
    fn holds_more(&self, node: u32) -> bool {
        let child = self.source.first_child(node);
        child.is_some_and(|child| self.source.next_sibling(child).is_some() || !matches!(self.item(child), Item::Text { .. }))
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
        self.wrap_in(parent).is_some()
    }

    /// How the inline box `parent` wraps its lines, when it does.
    fn wrap_in(&self, parent: Option<u32>) -> Option<(text::TextWrap, bool)> {
        if self.source.unwrapped(parent.unwrap_or(self.run.container)) {
            return None;
        }
        let told = match self.wrapping.get() {
            Some((asked, told)) if asked == parent => told,
            _ => {
                let told = self.first_wrapping(parent);
                self.wrapping.set(Some((parent, told)));
                told
            }
        };
        match told {
            Wrapping::Told(wrap) => wrap,
            // (As the last text read has it: how words break is inherited.)
            Wrapping::Untold => Some((self.reading.as_ref().map_or_else(text::TextWrap::default, |reading| reading.style.wrap), false)),
        }
    }

    /// What the first text among the first children of the inline box `parent` says of how its lines wrap.
    #[inline(never)]
    fn first_wrapping(&self, parent: Option<u32>) -> Wrapping {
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
                return Wrapping::Told(style.white_space.wraps().then(|| wrapping(style)));
            }
            sibling = self.source.next_sibling(at);
        }
        Wrapping::Untold
    }

    /// After the end edge of `node`: what does not wrap in it may be broken after when what is around it wraps (Blink's
    /// `LineBreaker::HandleCloseTag`; Chromium 152: `<nobr>a-</nobr><nobr>b</nobr>`).
    #[inline(never)]
    fn closed(&mut self, node: u32) {
        let around = self.wrap_in(self.source.parent(node).filter(|&parent| parent != self.run.container));
        if let Some((_, wrap)) = &mut self.last {
            *wrap = around;
        }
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

    /// The run's next piece, as it is on the line being read.
    fn next(&mut self) -> Option<Piece<'s>> {
        let piece = self.next_own()?;
        if self.run.fit == 1.0 { Some(piece) } else { Some(self.fitted(piece, 1.0, self.run.fit)) }
    }

    /// `piece` as `from` times its own size has it, `to` times instead (`text-fit`): its text's width but for the spacings that
    /// are lengths, its line box, where its box aligns it.
    #[cold]
    #[inline(never)]
    fn fitted(&self, piece: Piece<'s>, from: f64, to: f64) -> Piece<'s> {
        // (Above and below the baseline: nothing for a box without a font.)
        let strut = |node| strut_extent(self.source.fitted(node, to).0);
        let within = |node| self.source.parent(node).map_or(Place::LINE, |parent| self.fitted_context(parent, to).place);
        match piece {
            Piece::Word { node, text, width, .. } => {
                let Item::Text { font, style, .. } = given_item(self.source, node) else { return piece };
                let kept = text::unfitted_width(style, text);
                let (ascent, descent) = strut_extent(Some(self.source.text_metrics(font, &style.fitted(to))));
                Piece::Word { node, text, width: (width - kept) / from * to + kept, ascent, descent, place: within(node) }
            }
            Piece::Space { node, width, breaks, kept, tabs } => {
                let Item::Text { font, style, .. } = given_item(self.source, node) else { return piece };
                let one = text::space_advance(font, &style.fitted(from));
                let unfitted = text::unfitted_width(style, " ");
                let spaces = if unfitted != 0.0 && one > 0.0 { (width / one).round() } else { 0.0 };
                Piece::Space { node, width: (width - spaces * unfitted) / from * to + spaces * unfitted, breaks, kept, tabs }
            }
            Piece::Opportunity { node, kern } => Piece::Opportunity { node, kern: kern / from * to },
            Piece::Atomic { node, width, height, baseline, breaks, .. } => {
                let line_height = match self.source.item(node) {
                    Item::Atomic { line_height, .. } => line_height,
                    _ => 0.0,
                };
                let outer = self.source.parent(node).map_or(self.root, |parent| self.fitted_context(parent, to));
                let place = align(outer, node, self.vertical_align(node), baseline, height - baseline, line_height);
                Piece::Atomic { node, width, height, baseline, place, breaks }
            }
            Piece::Open { node, width, mark, .. } if !mark => {
                let (ascent, descent) = strut(node);
                Piece::Open { node, width, ascent, descent, place: self.fitted_context(node, to).place, mark }
            }
            Piece::Close { node, width, mark, .. } if !mark => {
                let (ascent, descent) = strut(node);
                Piece::Close { node, width, ascent, descent, place: self.fitted_context(node, to).place, mark }
            }
            Piece::Break { node: Some(node), .. } => {
                let (ascent, descent) = strut(node);
                Piece::Break { node: Some(node), ascent, descent, place: within(node) }
            }
            piece => piece,
        }
    }

    /// `context_of`, its fonts `fit` times as large.
    fn fitted_context(&self, node: u32, fit: f64) -> Context {
        if node == self.run.container {
            return Context { place: Place::LINE, em: self.source.fitted(node, fit).1.unwrap_or(self.root.em) };
        }
        let Some(parent) = self.source.parent(node) else {
            return self.root;
        };
        let outer = self.fitted_context(parent, fit);
        match self.item(node) {
            Item::Inline { .. } => {
                let (strut, em) = self.source.fitted(node, fit);
                self.inside(outer, node, strut, em)
            }
            _ => outer,
        }
    }

    fn next_own(&mut self) -> Option<Piece<'s>> {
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
                Piece::Opportunity { .. } | Piece::Open { .. } | Piece::Close { .. } => {}
                _ => self.spaced = false,
            }
            self.given += 1;
            return Some(piece);
        }
    }

    /// Where the cursor is, to put back the piece `next` is about to give (`unread`).
    fn mark(&self) -> Mark<'s> {
        Mark { spaced: self.spaced, tied: self.tied, last: self.last, earlier: self.earlier, given: self.given }
    }

    /// The piece `next` just gave, put back to be given next, `mark` taken before it was: what reading it took is kept
    /// (a copy of the cursor from before it, 800 bytes, would measure its word again).
    fn unread(&mut self, piece: Piece<'s>, mark: Mark<'s>) {
        debug_assert!(self.queued[READ_AHEAD - 1].is_none(), "a piece leaves four at most read ahead");
        // (What is read ahead is as its own size has it.)
        let piece = if self.run.fit == 1.0 { piece } else { self.fitted(piece, self.run.fit, 1.0) };
        if self.queued[0].is_some() {
            self.queued.rotate_right(1);
        }
        self.queued[0] = Some(piece);
        let Mark { spaced, tied, last, earlier, given } = mark;
        (self.spaced, self.tied, self.last, self.earlier, self.given) = (spaced, tied, last, earlier, given);
    }

    /// Whether the word `text` of the text `node`, that `next` just gave, is surely a segment by itself whose width alone
    /// tells whether it fits: its text goes on with white space or a break. Nothing is read.
    #[inline]
    fn alone(&self, node: u32, text: &str) -> bool {
        self.queued[0].is_none()
            && !self.owed
            && !text.is_empty()
            && !text.ends_with(text::SOFT_HYPHEN)
            && self.reading.as_ref().is_some_and(|reading| reading.node == node && reading.breaks && reading.words.goes_on())
    }

    /// Whether the text being read breaks between any two letters, in its min-content width too.
    #[inline]
    fn breaks_anywhere(&self) -> bool {
        self.reading.as_ref().is_some_and(|reading| reading.style.wrap.breaks_anywhere())
    }

    /// Whether an absolute box's place comes next, from a cursor its next piece was put back in.
    fn at_a_place(&self) -> bool {
        matches!(self.queued[0], Some(Piece::Open { mark: true, .. }))
    }

    fn unqueue(&mut self) -> Option<Piece<'s>> {
        let piece = self.queued[0].take()?;
        // (They are half a kilobyte.)
        if self.queued[1].is_some() {
            self.queued.rotate_left(1);
        }
        Some(piece)
    }

    /// The next piece, a word to cut given as its start (an opportunity and its rest read ahead, before what was).
    /// Remembers a word given (`last`) until something other than an edge or an opportunity.
    fn next_raw(&mut self) -> Option<Piece<'s>> {
        let piece = self.next_cut()?;
        match piece {
            Piece::Word { node, text, .. } => {
                let own = self.reading.as_ref().filter(|reading| reading.node == node);
                let wrap = own.filter(|reading| reading.breaks).map(|reading| wrapping(reading.style));
                self.earlier = self.last.and_then(|(before, _)| before.chars().next_back());
                self.last = (!text.is_empty()).then_some((text, wrap));
            }
            Piece::Close { node, .. } if matches!(self.last, Some((_, None))) => self.closed(node),
            Piece::Opportunity { .. } | Piece::Open { .. } | Piece::Close { .. } => {}
            Piece::Atomic { node, width, height, baseline, place, breaks } if let Some((text, wrap)) = self.source.combined(node) => {
                return Some(self.combined_piece(Piece::Atomic { node, width, height, baseline, place, breaks: false }, (node, breaks), text, wrap));
            }
            _ => self.last = None,
        }
        Some(piece)
    }

    /// `piece`, an atomic inline set from `text`, as a word of it to the breaker: a break before it where that text and
    /// the last one have one (Blink's `InlineItemsBuilder::AppendAtomicInline` puts its text on the line, not U+FFFC;
    /// Chromium 152, WPT css-writing-modes `text-combine-upright-line-breaking-rules-001`). `breaks`: that is not
    /// settled yet.
    #[inline(never)]
    fn combined_piece(&mut self, piece: Piece<'s>, (node, breaks): (u32, bool), text: &'s str, wrap: (text::TextWrap, bool)) -> Piece<'s> {
        let before = self.last;
        if breaks
            && let Some((last, Some((wrap, letters)))) = before
            && text::breaks_across((self.earlier, last), text, wrap, letters)
        {
            self.queued.rotate_right(1);
            self.queued[0] = Some(piece);
            return Piece::OPPORTUNITY;
        }
        self.earlier = before.and_then(|(before, _)| before.chars().next_back());
        self.last = Some((text, self.wraps_around(node).then_some(wrap)));
        piece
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
            let (before, after) = text::cut_widths(font, style, text, width, cut.head);
            let word = |text, width| Piece::Word { node, text, width, ascent, descent, place };
            self.queued.rotate_right(2);
            self.queued[0] = Some(Piece::OPPORTUNITY);
            self.queued[1] = Some(word(rest, after));
            return Some(word(head, before));
        }
        Some(piece)
    }

    fn next_piece(&mut self) -> Option<Piece<'s>> {
        if let Some(piece) = self.unqueue() {
            return Some(piece);
        }
        loop {
            if let Some(reading) = self.reading.as_mut() {
                let before = if reading.reversed { reading.words.last_char() } else { None };
                if let Some(mut word) = reading.words.next() {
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
                    let mut late = 0.0;
                    // Set right to left, its characters kern in the order they are drawn: each pair the other way
                    // round (Chromium shapes a right-to-left segment in visual order,
                    // `platform/fonts/shaping/harfbuzz_shaper.cc`; Edge 158, WPT CSS2 `inline-formatting-context-023`:
                    // "txeT" under an override is narrower by Times New Roman's "T, e" pair; Chromium 152: "if" has the
                    // width of the ligature of "fi"), and the space before it as well.
                    let reversed = reading.reversed;
                    if reversed {
                        width += text::word_width(font, style, &flipped(word.text)) - text::word_width(font, style, word.text);
                        if word.spaced && !keeps {
                            let around = |left, right| text::kern(font, style, right, left) - text::kern(font, style, left, right);
                            word.joiner += before.map_or(0.0, |before| around(before, ' '))
                                + word.text.chars().next().map_or(0.0, |after| around(' ', after));
                        }
                    }
                    // Only after a character some pair starts with: the look-ahead reads on to the next text.
                    if ends
                        && !self.peeking
                        && style.kerning != text::FontKerning::None
                        && let Some(last) = word.text.chars().next_back()
                        && font.kerns_after(last)
                    {
                        let kerning = self.kern_after(last, font, style, place, reversed);
                        width += kerning;
                        late = later_share(font, kerning, reversed);
                    }
                    if !self.peeking {
                        self.late = late;
                        if ends && style.autospace {
                            width += self.room_after(word.text, style, reversed);
                        }
                    }
                    let of = |text, width| Piece::Word { node, text, width, ascent: metrics.baseline, descent: metrics.height - metrics.baseline, place };
                    let piece = of(word.text, width);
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
                        return Some(Piece::Opportunity { node, kern: word.joiner });
                    }
                    // A text's first word touching the previous text's last one: a break between them where CJK text
                    // breaks, as between two words of one text (Edge 158 breaks `が<a>水平線</a>が` around 水平線), or
                    // where the style breaks between any two letters.
                    // (The one before says, or what it is in: `closed`.)
                    let parts = first
                        && matches!(self.last, Some((last, Some((wrap, letters)))) if text::breaks_across((self.earlier, last), word.text, wrap, letters));
                    // The room before it, a word of no letter: on its line where they part, but with nothing between them.
                    let (room, one) = std::mem::take(&mut self.rooms.here);
                    let (kern, room) = if parts && one { (room, 0.0) } else { (0.0, room) };
                    let opportunity = parts.then_some(Piece::Opportunity { node, kern });
                    return give(&mut self.queued, [opportunity, (room > 0.0).then(|| of("", room)), Some(piece), None]);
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
                    reading.words = text::run_words(reading.font, reading.style, segment).wrapping(reading.breaks);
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
                    Some(last) if trailing && !reading.words.kerned() && reading.style.kerning != text::FontKerning::None => {
                        let (left, right) = if reading.reversed { (' ', last) } else { (last, ' ') };
                        space + text::kern(reading.font, reading.style, left, right)
                    }
                    _ => space,
                };
                // An empty text that keeps newlines is one empty line (an empty text field).
                let empty = reading.empty.then(|| reading.empty_word());
                let node = reading.node;
                let (font, style, place, reversed) = (reading.font, reading.style, reading.place, reading.reversed);
                self.reading = None;
                self.finish(node);
                if kept_space.is_some() || empty.is_some() {
                    let mut kept_space = kept_space;
                    // (A kept space kerns with the next text's first letter as a collapsible one does, below.)
                    if let Some(Piece::Space { width, tabs: "", .. }) = &mut kept_space
                        && !self.peeking
                        && after_kept.is_none()
                        && empty.is_none()
                        && style.kerning != text::FontKerning::None
                        && font.kerns_after(' ')
                    {
                        let after = self.kern_after(' ', font, style, place, reversed);
                        *width += after;
                        self.late = later_share(font, after, reversed);
                    }
                    return give(&mut self.queued, [lead, kept_space, after_kept, empty]);
                }
                if trailing {
                    // And with the next text's first character, as a space between words of one text does, when that
                    // text goes on right after it (the same font, size, spacing and place, past edges of no width).
                    // (One that collapses takes no room: the space before it read that far already.)
                    let after = if !self.peeking
                        && !self.spaced
                        && style.kerning != text::FontKerning::None
                        && font.kerns_after(' ')
                    {
                        self.kern_after(' ', font, style, place, reversed)
                    } else {
                        0.0
                    };
                    if !self.spaced {
                        self.late = later_share(font, after, reversed);
                    }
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
                    return Some(Piece::OPPORTUNITY);
                }
                continue;
            }
            if let Some(boxed) = self.closing.take() {
                self.apart = true;
                self.finish(boxed);
                // The box's end edge where the box is; what follows is in its parent's context.
                let place = self.context.place;
                self.context = match self.source.parent(boxed) {
                    Some(parent) => self.context_of(parent),
                    None => self.root,
                };
                if self.closing.is_none() && std::mem::take(&mut self.owed) {
                    queue(&mut self.queued, Piece::OPPORTUNITY);
                }
                let (end, strut, mark) = match self.item(boxed) {
                    Item::Inline { end, strut, .. } => (end, strut, false),
                    Item::Place => (0.0, None, true),
                    _ => continue,
                };
                let (ascent, descent) = strut_extent(strut.filter(|_| !self.source.hollow(boxed) || self.source.edged(boxed, true)));
                return Some(Piece::Close {
                    node: boxed,
                    width: end,
                    ascent,
                    descent,
                    place,
                    mark,
                });
            }
            let node = self.node?;
            let item = self.item(node);
            self.apart |= !matches!(item, Item::Text { .. } | Item::Skip);
            match item {
                Item::Text { font, text, style } => {
                    // Its segments between newlines when it keeps them, else the whole text.
                    let white_space = style.white_space;
                    let mut segments = white_space.keeps_newlines().then(|| text::segments(text));
                    let first_segment = segments
                        .as_mut()
                        .and_then(|segments| segments.next())
                        .map_or(text, |(segment, _)| segment);
                    let words = text::run_words(font, style, first_segment)
                        .wrapping(white_space.wraps())
                        .after(self.letter)
                        .in_right_to_left(font.kerns() && self.in_right_to_left(node));
                    self.letter = text::script::last_letter(text).or(self.letter);
                    let inside = style.autospace && !self.peeking && text::autospace::inside(text);
                    self.rooms.open(inside, std::mem::take(&mut self.apart));
                    let keeps = white_space.keeps_spaces();
                    // A text run with nothing but collapsible white space is one collapsible space; one of zero-width
                    // spaces only is none, but a break opportunity (Edge 158, WPT CSS2 `text-indent-intrinsic-002`:
                    // two inline-blocks with `&#x200B;` between them touch).
                    let blank = !keeps && text::wordless(text) && words.clone().next().is_none() && text::has_space(text);
                    let metrics = self.source.text_metrics(font, style);
                    let place = align(
                        self.context,
                        node,
                        self.vertical_align(node),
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
                        // (After a kept newline, the white space of the last line only.)
                        trailing: match white_space.keeps_newlines() {
                            _ if keeps => false,
                            true => text::segments(text).last().is_some_and(|(last, _)| text::ends_spaced(last)),
                            false => text::ends_spaced(text) || blank,
                        },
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
                        self.vertical_align(node),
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
                Item::Block { width, height, margins, baselines, through } => {
                    self.finish(node);
                    return Some(Piece::Block {
                        node,
                        width,
                        height,
                        margins,
                        baselines,
                        through,
                    });
                }
                Item::Break { strut } => {
                    self.finish(node);
                    let (ascent, descent) = strut_extent(strut);
                    let place = align(
                        self.context,
                        node,
                        self.vertical_align(node),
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
                    let (ascent, descent) = strut_extent(strut.filter(|_| !self.source.hollow(node) || self.source.edged(node, false)));
                    return Some(Piece::Open {
                        node,
                        width: start,
                        ascent,
                        descent,
                        place: self.context.place,
                        mark: false,
                    });
                }
                Item::Skip => {
                    self.parted |= self.peeking && self.source.parts(node);
                    self.finish(node);
                }
                Item::Place => {
                    self.parted = true;
                    self.node = None;
                    self.closing = Some(node);
                    let (ascent, descent) = strut_extent(None);
                    let place = self.context.place;
                    return Some(Piece::Open { node, width: 0.0, ascent, descent, place, mark: true });
                }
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

/// The width of an inline box's edge, of its margin, border and padding there. One of parts that make up for one another
/// still holds its line open (CSS 2.1 §9.4.2; Chromium 152, WPT CSS2 `margin-right-114`): it is not 0.
pub(crate) fn edge(parts: [f64; 3]) -> f64 {
    let width = parts[0] + parts[1] + parts[2];
    if width == 0.0 && parts != [0.0; 3] { f64::MIN_POSITIVE } else { width }
}

/// Read `piece` ahead.
fn queue<'s>(queued: &mut Queue<'s>, piece: Piece<'s>) {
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
fn give<'s>(queued: &mut Queue<'s>, pieces: [Option<Piece<'s>>; 4]) -> Option<Piece<'s>> {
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
    /// The width it is broken in, less than there is: its last word went on with the end edges after it.
    narrowed: Option<f64>,
}

/// A block in an inline box, on a line of its own: its top and bottom margins, its first and last baselines from its
/// margin box's top (NaN without), whether its margins adjoin one another (its top one is all of them), the floats it
/// clears.
#[derive(Clone, Copy)]
struct BlockLine {
    margins: [f64; 2],
    baselines: [f64; 2],
    through: bool,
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
            // As far as the one it is in reaches with it (`Breaker::aligned_subtrees`, which this has the line go through).
            Anchor::Within(..) | Anchor::Held(..) => extent.below_top = extent.below_top.max(0.0),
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
    /// How far its texts reach past `width`: an end edge after one goes back (a negative margin). A text has to fit on
    /// its line by itself, an atomic inline with the edges after it (Blink's `LineBreaker::HandleText` against
    /// `HandleAtomicInline`; Chromium 152, WPT CSS2 `negative-margin-inline-002`: `dog.` goes to the next line though
    /// the margin after it would bring it back on this one).
    past: f64,
    extent: Extent,
    after: Cursor<'s, S>,
    pieces: usize,
    content: bool,
    /// It holds a word or an atomic inline, not edges alone.
    inked: bool,
    /// It holds an atomic inline a line may break before and after.
    atomic: bool,
    /// It holds only the empty word of a line without words.
    hollow: bool,
    /// The text item open after it.
    snap: Snap,
    /// The text its last word is of, when that ends with a soft hyphen.
    soft: Option<u32>,
    /// It ends with start edges that take room, before a space (`Breaker::segment_before`).
    starts: bool,
    /// It ends with an inline box that has nothing in it.
    vacant: bool,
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

/// An inline box that has its edges on each of its lines, where it goes on over the end of one: its edges' widths.
struct Cloned {
    node: u32,
    start: f64,
    end: f64,
}

/// Two adjoining margins collapsed (CSS 2.1 §8.3.1): the largest positive one and the most negative one, added.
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
    /// The room from `top` down, for lines `height` tall that are chosen together (`Breaker::limits`): `None` where it
    /// changes more than once, or a float starts under the first of them.
    fn steps(&self, _top: f64, _height: f64) -> Option<Steps> {
        None
    }
}

/// The room of lines beside floats that end together, then under them ([`Shape::steps`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Steps {
    /// The width beside the floats, and how far down it goes (0: no float is there).
    pub beside: f64,
    pub end: f64,
    /// The width under them.
    pub under: f64,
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
    /// `text-justify`: where a justified line takes its room.
    pub justify: text::TextJustify,
    /// `text-wrap-style`: balanced or pretty lines are broken in a narrower width than they are aligned in.
    pub wrap_style: text::WrapStyle,
    /// How far the first line starts in (`text-indent`, resolved against the container's width; any sign). The lines after it:
    /// `Source::later_indents`.
    pub indent: f64,
    /// The container's font, which its inline-level children align to.
    pub em: Em,
    /// The paragraph is right to left (its container's `direction`): its lines are reordered by the bidi algorithm,
    /// and so are a left-to-right one's that hold right-to-left text.
    pub rtl: bool,
    /// The container's `unicode-bidi`: with `plaintext` each paragraph's first strong character gives its direction, an
    /// override is around its lines; anything else says nothing here.
    pub bidi: crate::text::UnicodeBidi,
    /// The container's `text-fit`: how its lines are scaled once they are broken.
    pub fit: text::TextFit,
}

/// How much of a line's width follows the size of its text (`Breaker::fits`).
struct FittedText<'a> {
    source: &'a dyn Source,
    text: f64,
    /// Its texts' items, each rounded by itself where it ends.
    items: usize,
}

impl Sink for FittedText<'_> {
    fn word(&mut self, node: u32, text: &str, _x: f64, width: f64, _baseline: f64) {
        if let Item::Text { style, .. } = given_item(self.source, node) {
            self.text += width - text::unfitted_width(style, text);
            self.items += 1;
        }
    }

    fn space(&mut self, node: u32, _x: f64, width: f64, _baseline: f64) {
        if let Item::Text { font, style, .. } = given_item(self.source, node) {
            let (one, kept) = (text::space_advance(font, style), text::unfitted_width(style, " "));
            self.text += if kept != 0.0 && one > 0.0 { width - (width / one).round() * kept } else { width };
            self.items += 1;
        }
    }

    fn hyphen(&mut self, _node: u32, _text: &str, _x: f64, width: f64, _baseline: f64) {
        self.text += width;
    }

    // (In the order it is read.)
    fn reorders(&self) -> bool {
        true
    }
}

impl<'s, S: Source> Breaker<'s, S> {
    /// How far a line but the first starts in, `forced` after a forced break.
    fn later_indent(&self, forced: bool) -> f64 {
        self.source.later_indents()[usize::from(!forced)]
    }

    /// How much of `line`, broken in `broken_in`, follows the size of its text, and in how many items.
    fn fits(&self, line: &Line<'s, S>, forced_start: bool, broken_in: f64, indent: f64) -> (f64, usize) {
        let line_box = LineBox { top: 0.0, baseline: line.ascent, bottom: line.ascent + line.descent, aligned: &line.aligned, start: 0.0 };
        let mut fitted = FittedText { source: self.source, text: 0.0, items: 0 };
        self.walk(&line.start, Some((&mut fitted, 0.0, 0.0, line_box)), forced_start, broken_in, indent);
        (fitted.text, fitted.items)
    }

    /// How the lines of the run are scaled together: as the one with the least room for more allows (`text-fit: consistent`).
    #[cold]
    #[inline(never)]
    fn consistent_fit(&self) -> f64 {
        // (No line is scaled to a room nobody knows yet, as while the widest content is asked.)
        if !self.width.is_finite() {
            return 1.0;
        }
        let mut top = 0.0;
        let (mut forced_start, mut indent) = (true, self.indent);
        let mut next = self.line_at(&self.start(), true, &mut top, indent, f64::INFINITY);
        let mut least: Option<f64> = None;
        while let Some((mut line, _, room)) = next {
            if line.end.first {
                line.end = self.after_first_line(self.first_line_holds(&line));
            }
            if line.block.is_none() {
                let (text, _) = self.fits(&line, forced_start, line.narrowed.unwrap_or(room), indent);
                // (Chromium 152 counts no indent: an indented line grows past its room by as much.)
                if let Some(fit) = self.fit.of_line(line.width, text, room + indent) {
                    least = Some(least.map_or(fit, |least| least.min(fit)));
                }
            }
            top += line.ascent + line.descent;
            (forced_start, indent) = (line.forced, self.later_indent(line.forced));
            next = self.line_at(&line.end, line.forced, &mut top, indent, f64::INFINITY);
        }
        least.unwrap_or(1.0)
    }

    /// How `line`, broken in `broken_in` of its `room`, is scaled by itself (`text-fit: per-line` or `per-line-all`).
    #[cold]
    #[inline(never)]
    fn line_fit(&self, line: &Line<'s, S>, forced_start: bool, broken_in: f64, room: f64, indent: f64) -> f64 {
        if self.fit.lines == text::FitLines::PerLine && (line.forced || self.walk(&line.end, None, false, broken_in, self.later_indent(false)).is_none()) {
            return 1.0;
        }
        let (text, _) = self.fits(line, forced_start, broken_in, indent);
        self.fit.of_line(line.width, text, room + indent).unwrap_or(1.0)
    }

    /// `line`, broken in `broken_in`, `fit` times as large, with the breaker that reads it so and the width
    /// that breaks it where it was broken.
    #[cold]
    #[inline(never)]
    fn fit_line(&self, line: &Line<'s, S>, fit: f64, forced_start: bool, broken_in: f64, indent: f64) -> Option<(Breaker<'s, S>, Line<'s, S>, f64)> {
        let (text, items) = self.fits(line, forced_start, broken_in, indent);
        let run = Run { fit, ..self.run };
        let (strut, em) = self.source.fitted(run.container, fit);
        let breaker = Breaker { run, strut: strut.or(self.strut), em: em.unwrap_or(self.em), ..*self };
        let mut start = line.start.clone();
        start.run = run;
        // (Room enough for its items' roundings, too little for anything after them.)
        let width = line.width + text * (fit - 1.0) + (items + 1) as f64 * text::unit();
        let fitted = breaker.walk(&start, None, forced_start, width, indent)?;
        Some((breaker, fitted, width))
    }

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
                    let style = &reading.style.fitted(self.run.fit);
                    let wrap = style.wrap;
                    let breaks = reading.breaks && if minimum { wrap.breaks_anywhere() } else { wrap.breaks_overflowing() };
                    let fits = used + width <= room + text::unit() + FIT_EPSILON;
                    cut = ended.take().or(cut);
                    let head = if !breaks || fits {
                        None
                    } else {
                        text::split_point(reading.font, style, text, room - used)
                            // (One character at least is taken, but where the line holds some it has to fit.)
                            .filter(|&head| cut.is_none() || used + text::word_width(reading.font, style, &text[..head]) <= room + text::unit() + FIT_EPSILON)
                    };
                    // The last place of the segment that fits: in this word, or after it when it goes on in another text
                    // (`<b>aaaa</b>aaaa`; Chromium retries the whole line with breaks anywhere,
                    // `inline/line_breaker.cc`, `LineBreaker::HandleOverflow`).
                    if let Some(head) = head {
                        cut = Some(Cut { at: text.as_ptr() as usize, head });
                    }
                    // (A word too wide that has no place in it, one of a text that does not break or of one character: the
                    // next one after it.)
                    if !fits && cut.is_some() {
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

    /// The cursor at `from` with the last word of its segment broken before its last character, where the end edges after it,
    /// in the segment or `beyond` it, have no room and its text allows it (Blink's `LineBreaker::HandleOverflow` takes the
    /// last item that can break; Chromium 152, probed: a `<code>` with a padding whose word is as wide as its line). An empty
    /// box's edges hang there, but where `word-break: break-all` finds no place to break after them.
    #[cold]
    #[inline(never)]
    fn cut_before_edges(&self, from: &Cursor<'s, S>, beyond: bool) -> Option<Cursor<'s, S>> {
        let mut probe = from.clone();
        let mut cut: Option<Cut> = None;
        let mut edges = 0.0;
        // The boxes that open after that word, whether they have edges, and whether it breaks between any two letters.
        let (mut open, mut boxed, mut letters) = (0usize, false, false);
        loop {
            match probe.next() {
                Some(Piece::Open { width, .. }) => {
                    open += 1;
                    boxed |= width > 0.0;
                }
                Some(Piece::Close { width, .. }) if open > 0 => {
                    open -= 1;
                    boxed |= width > 0.0;
                }
                Some(Piece::Close { width, .. }) => edges += width,
                Some(Piece::Word { node, text, width, .. }) => {
                    let reading = probe.reading.as_ref().filter(|reading| reading.node == node)?;
                    (open, boxed, letters) = (0, false, reading.style.wrap.breaks_all());
                    cut = if reading.breaks && reading.style.wrap.breaks_overflowing() {
                        text::split_point(reading.font, reading.style, text, width - 2.0 * text::unit())
                            .map(|head| Cut { at: text.as_ptr() as usize, head })
                    } else {
                        None
                    };
                    edges = 0.0;
                }
                Some(Piece::Space { .. } | Piece::Break { .. }) => break,
                _ => {
                    letters = false;
                    break;
                }
            }
        }
        if boxed && edges == 0.0 {
            if !letters {
                return None;
            }
            edges = 1.0;
        }
        let mut start = from.clone();
        start.cut = Some(cut.filter(|_| beyond || edges > 0.0)?);
        Some(start)
    }

    /// The boxes with edges on each of their lines that are open at `at`, the innermost first (Blink's
    /// `cloned_box_decorations_initial_size_` and `cloned_box_decorations_end_size_`). `starts`: at the start of a line,
    /// which is not one of a block in an inline box.
    #[cold]
    #[inline(never)]
    fn cloned_at(&self, at: &Cursor<'s, S>, starts: bool) -> Vec<Cloned> {
        // In a text that goes on, without its next word, which may be long.
        if at.queued[0].is_none()
            && let Some(reading) = at.reading.as_ref().filter(|reading| reading.words.goes_on())
        {
            return self.cloned_around(at, self.source.parent(reading.node));
        }
        let mut next = at.clone();
        let inside = loop {
            break match next.next() {
                None => return Vec::new(),
                Some(Piece::Opportunity { .. }) => continue,
                Some(Piece::Block { .. }) if starts => return Vec::new(),
                Some(Piece::Close { node, mark: false, .. }) => Some(node),
                Some(
                    Piece::Word { node, .. }
                    | Piece::Atomic { node, .. }
                    | Piece::Space { node, .. }
                    | Piece::Block { node, .. }
                    | Piece::Open { node, .. }
                    | Piece::Close { node, .. }
                    | Piece::Break { node: Some(node), .. },
                ) => self.source.parent(node),
                // (A kept newline.)
                Some(Piece::Break { node: None, .. }) => next.reading.as_ref().and_then(|reading| self.source.parent(reading.node)),
            };
        };
        self.cloned_around(at, inside)
    }

    /// The boxes with edges on each of their lines from `inside` out to the run's container.
    fn cloned_around(&self, line: &Cursor<'s, S>, inside: Option<u32>) -> Vec<Cloned> {
        const DEPTH: usize = 256;
        let mut found = Vec::new();
        let mut at = inside;
        for _ in 0..DEPTH {
            let Some(node) = at.filter(|&node| node != self.run.container) else { break };
            if self.source.cloned(node)
                && let Item::Inline { start, end, .. } = line.item(node)
                && found.try_reserve(1).is_ok()
            {
                found.push(Cloned { node, start, end });
            }
            at = self.source.parent(node);
        }
        found
    }

    /// The width of kept white space with a tab in it, `x` from its line's start.
    #[inline(never)]
    fn tabs_width(&self, node: u32, tabs: &str, x: f64) -> f64 {
        match given_item(self.source, node) {
            Item::Text { font, style, .. } => {
                let fit = self.run.fit;
                let stops = self.source.stops(self.run.container).map(|of| text::Stops { space: of.space * fit, letter: of.letter * fit });
                text::gap_width(font, &style.fitted(fit), tabs, x, stops)
            }
            _ => 0.0,
        }
    }

    fn segment(&self, from: &Cursor<'s, S>, snap: Snap, start: f64) -> Segment<'s, S> {
        self.segment_before(from, snap, start, true)
    }

    /// The same: start edges that take room and come right before a space are at its end when it `keeps` them, else they go
    /// with the text that space is of.
    fn segment_before(&self, from: &Cursor<'s, S>, snap: Snap, start: f64, keeps: bool) -> Segment<'s, S> {
        let mut cursor = from.clone();
        let mut at = Measure {
            width: 0.0,
            extent: Extent::NONE,
            pieces: 0,
            content: false,
            snap,
        };
        // Before the start edges that end the segment so far (they may go with what follows), and `vacant` there; how many of
        // their boxes are still open, whether one holds an absolute box's place, and whether an end edge came after them.
        let mut opened: Option<(Measure, Cursor<'s, S>, bool)> = None;
        let (mut inside, mut held, mut closed) = (0usize, false, false);
        // It ends with an inline box that has nothing in it; and what comes next is a word or an atomic inline.
        let mut vacant = false;
        let ended;
        let (mut word, mut atomic) = (false, false);
        // Its last content is an atomic inline; a line may break after that, or between its last word and one: they are in
        // boxes that wrap, or end there in one that does, and then the characters say too (`Cursor::closed`).
        let (mut boxed, mut loose) = (false, false);
        // Its words are empty ones: a line of no word.
        let mut hollow = true;
        // It has a list item's marker alone, which white space collapses after.
        let mut marker = false;
        // The text its last word is of, when that ends with a soft hyphen.
        let mut soft: Option<u32> = None;
        // Where its texts end, the farthest.
        let mut crest = f64::NEG_INFINITY;
        // It ends with start edges that take room, before a space.
        let mut starts = false;
        loop {
            let mark = cursor.mark();
            let piece = cursor.next();
            let wording = matches!(piece, Some(Piece::Word { .. }));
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
                    node,
                    width,
                    ascent,
                    descent,
                    place,
                    ..
                }) => {
                    if word && !loose {
                        loose = match cursor.last {
                            Some((text, Some((wrap, letters)))) => text::breaks_across((cursor.earlier, text), text::OBJECT, wrap, letters),
                            _ => boxed && cursor.wraps_around(node),
                        };
                    }
                    (width, Extent::NONE.with(ascent, descent, place), false, None)
                }
                Some(Piece::Word {
                    node,
                    text,
                    width,
                    ascent,
                    descent,
                    place,
                    // (Neither an empty line's word nor a zero-width space goes to the next line without what is before it.)
                }) if !(atomic || boxed && loose && text::breaks_across((None, text::OBJECT), text, text::TextWrap::NORMAL, false))
                    || text.is_empty()
                    || text.starts_with(text::ZERO_WIDTH_SPACE) =>
                {
                    (word, boxed) = (true, false);
                    loose = match cursor.last {
                        Some((_, wrap)) => wrap.is_some(),
                        None => cursor.wraps_around(node),
                    };
                    marker &= text.is_empty();
                    hollow &= text.is_empty();
                    soft = text.ends_with(text::SOFT_HYPHEN).then_some(node);
                    at.content = true;
                    let extent = Extent::NONE.with(ascent, descent, place);
                    (width, extent, false, Some(node))
                }
                // An atomic inline whose parent does not wrap offers no break after it: it joins what is after it as a word
                // does (Chromium 158 `inline/line_breaker.cc`, `HandleAtomicInline`: no break after it without
                // `auto_wrap_`; Edge 158, WPT css-overflow `text-overflow-026`). What is before it says whether a line may
                // break there: before the icon of `text<span style="white-space:nowrap"><img> 1</span>`, one does.
                Some(Piece::Atomic {
                    node,
                    width,
                    height,
                    baseline,
                    place,
                    breaks,
                }) if !atomic && (!loose || !word || !breaks && self.source.combined(node).is_some()) => {
                    marker = !word && self.source.spaced(node);
                    if breaks {
                        atomic = true;
                    } else {
                        word = true;
                    }
                    // (A combined text is a letter among the others: its cursor gave the breaks around it.)
                    (boxed, loose) = (breaks || self.source.combined(node).is_none(), breaks);
                    hollow = false;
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
                }) if word && !marker && (kept || continues(&cursor)) => {
                    (boxed, loose) = (false, false);
                    let width = if tabs.is_empty() { width } else { self.tabs_width(node, tabs, start + at.width) };
                    (width, Extent::NONE, false, Some(node))
                }
                // A place to break after start edges that take room is before them (Chromium 152, probed: `<n>abc-</n><n>def</n>`,
                // `<n>` nowrap with a padding).
                Some(Piece::Opportunity { .. }) if at.content && !word && !atomic && !closed && opened.is_some() => {
                    at.pieces += 1;
                    continue;
                }
                _ => {
                    // A line breaks at a space, not before the start edges it comes after: they are on the line of the word
                    // before them (Chromium 152, probed; WPT css-sizing `slice-intrinsic-size`).
                    if matches!(piece, Some(Piece::Space { breaks: true, .. }))
                        && opened.as_ref().is_some_and(|(before, ..)| before.content && before.width != at.width)
                        // (A space alone in their box has nothing to take them along.)
                        && (keeps || matches!(cursor.clone().next(), None | Some(Piece::Close { .. })))
                    {
                        (starts, opened) = (true, None);
                    }
                    // Nor before those a line break comes after (Chromium 152, probed: `ab ab<s><br>`, the last word goes with them
                    // where they have no room).
                    if matches!(piece, Some(Piece::Break { .. })) && !atomic {
                        opened = None;
                    }
                    ended = matches!(piece, Some(Piece::Word { .. } | Piece::Atomic { .. }));
                    if let Some(piece) = piece {
                        cursor.unread(piece, mark);
                    }
                    break;
                }
            };
            match piece {
                // (Its own place says nothing of what is around it, but that the box it is in is not empty; after an empty one
                // it goes with a word or an atomic inline that follows, but an ideograph.)
                Some(piece @ Piece::Open { mark: true, .. }) => {
                    held |= inside > 0;
                    if opened.is_none() && vacant {
                        let mut before = cursor.clone();
                        before.unread(piece, mark);
                        if !self.before_ideograph(&before) {
                            opened = Some((at, before, true));
                            (inside, held, closed) = (0, false, true);
                        }
                    }
                }
                Some(Piece::Close { mark: true, .. }) => {}
                Some(piece) if opening => {
                    inside += 1;
                    if opened.is_none() {
                        let mut before = cursor.clone();
                        before.unread(piece, mark);
                        opened = Some((at, before, vacant));
                        (inside, held, closed) = (1, false, false);
                    }
                    vacant = true;
                }
                // (An empty box stays with what is before it, but in one that goes with what follows.)
                Some(Piece::Close { .. }) if inside > 1 || inside == 1 && held => {
                    inside -= 1;
                    closed = true;
                }
                Some(Piece::Close { .. }) => (opened, inside) = (None, 0),
                _ => (opened, inside, vacant) = (None, 0, false),
            }
            at.width += at.snap.before(owner, width) + width;
            if wording {
                crest = crest.max(at.width);
            }
            at.extent = at.extent.join(extent);
            // An edge holds the line open when it has a width, backwards too (a word or an atomic inline always does).
            at.content |= width != 0.0;
            at.pieces += 1;
        }
        let (measure, after, vacant) = match opened {
            Some((measure, start, vacant)) if measure.content && (ended || !closed) => (measure, start, vacant),
            _ => (at, cursor, vacant),
        };
        Segment {
            width: measure.width,
            past: (crest - measure.width).max(0.0),
            extent: measure.extent,
            after,
            pieces: measure.pieces,
            content: measure.content,
            inked: (word || atomic) && !marker,
            atomic,
            hollow: hollow && word,
            snap: measure.snap,
            soft,
            starts,
            vacant,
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
            // (A line that ends between two texts: they do not kern. What a word or a space not taken yet has is its own.)
            if !cursor.queued.iter().flatten().any(|piece| matches!(piece, Piece::Word { .. } | Piece::Space { .. })) {
                cursor.late = 0.0;
            }
            let mark = cursor.mark();
            let mut piece = cursor.next()?;
            if let Piece::Space { kept, .. } = &mut piece {
                *kept |= mark.given == 0 && self.source.lettered();
            }
            let kept = forced_start && matches!(piece, Piece::Space { kept: true, .. });
            if kept || !matches!(piece, Piece::Space { .. } | Piece::Opportunity { .. }) {
                cursor.unread(piece, mark);
                break;
            }
        }
        let start = cursor.clone();
        let mut place = place;
        let mut width = 0.0;
        // The start edges of the boxes open there that have theirs on each line come first where they go on from the line
        // before.
        let cloning = self.source.clones();
        if cloning {
            for cloned in self.cloned_at(&start, true).iter().rev() {
                if let Some((sink, offset, _, line)) = place.as_mut() {
                    let baseline = line.baseline_of(start.context_of(cloned.node).place);
                    sink.again(cloned.node, *offset + width, baseline, cloned.start, false);
                }
                width += cloned.start;
            }
        }
        let mut extent = if self.source.hollow(self.run.container) { Extent::NONE } else { Extent::of(self.strut_at(from)) };
        let mut spaces = 0;
        // The white space waiting for what follows it, and the text it is in (the first one's: the others collapse).
        let mut pending: Option<Pending> = None;
        // How much of the line's width is kept white space that ends it, and may hang.
        let mut ending = 0.0;
        let mut hangs = false;
        let mut placed = false;
        let mut spent = false;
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
        // The width a line may break before its last segment in: just less than it takes; and whether that is an atomic inline.
        let mut before_last = None;
        let mut atomic_last = false;
        // The last piece ends with an empty inline box.
        let mut vacant = false;
        // The kerning across the opportunity just read, and its text: the line's when the next segment is on it.
        let mut joint: Option<(u32, f64)> = None;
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
                extent = extent.join(self.space_extent(&cursor, node));
                ending = kept;
                // (An ideographic space among collapsible white space always hangs, CSS Text 3 §4.1.3.)
                hangs = matches!(given_item(self.source, node), Item::Text { style, .. } if !style.white_space.keeps_spaces());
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
                            if tabs.is_empty() {
                                sink.space(node, x, space, line.baseline);
                            } else {
                                sink.tab(node, x, space, line.baseline, tabs.chars().count());
                            }
                        }
                        width += gap + space;
                        extent = extent.join(self.space_extent(&cursor, node));
                        placed = true;
                        inked = true;
                        continue;
                    }
                    pending = Some(match pending {
                        Some(before) if kept => {
                            let width = before.width + space;
                            let tabbed = if before.tabbed == 0 && tabs.is_empty() {
                                0
                            } else {
                                let count = |known: usize, node, width| if known > 0 { known } else { kept_spaces(&self.source.item(node), self.run.fit, width) };
                                count(before.tabbed, before.node, before.width) + count(tabs.chars().count(), node, space)
                            };
                            Pending { width, kept: width, tabbed, ..before }
                        }
                        Some(before) if before.kept > 0.0 => Pending { width: before.width + space, ..before },
                        Some(before) => before,
                        None => Pending { width: space, node, kept: if kept { space } else { 0.0 }, tabbed: tabs.chars().count() },
                    });
                }
                Piece::Opportunity { node, kern } => {
                    glued = false;
                    joint = Some((node, kern)).filter(|_| kern != 0.0);
                }
                Piece::Block {
                    node,
                    width: block,
                    height,
                    margins,
                    baselines,
                    through,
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
                    block_margins = Some(BlockLine { margins, baselines, through, clear: self.source.clear(node) });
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
                    // A `<br>`'s font is on its line; its box ends what the line holds, after the text before it. (A hollow
                    // one's is not when its own box holds something before it there, and its box is flat then unless that
                    // is a text of the box itself: Chromium 152.)
                    let flat = match node.filter(|&node| self.source.hollow(node)).map(|node| self.before_break(&start, node)) {
                        Some((held, worded)) => held && !worded,
                        None => false,
                    };
                    if !flat {
                        extent = extent.with(ascent, descent, at);
                    }
                    width += snap.before(None, 0.0);
                    if let (Some(node), Some((sink, offset, share, line))) = (node, place.as_mut())
                    {
                        let x = *offset + width + *share * spaces as f64;
                        sink.line_break(node, x, line.baseline_of(at), flat);
                    }
                    if let Some(node) = node {
                        clear = self.source.clear(node);
                    }
                    if node.is_some() || cursor.ends_its_text() {
                        // The end edges of the boxes that close right after a `<br>` are on its line, after it, not at
                        // the start of the next one (Edge 158, probed: in `<span>א<br></span>א` and its variants the
                        // span has one rectangle, on the first line, its end border in it; the second line starts
                        // with the text). So are those after a kept newline that ends its text.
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
                    // Most segments: a word, and white space the line may break at after it. It is measured and put as
                    // below, without the copies of the cursor that takes (a kilobyte for each word of a page).
                    if let Piece::Word { node, text, width: word, ascent, descent, place: at } = piece
                        && deferred.is_none()
                        && cursor.alone(node, text)
                    {
                        let mut ahead = snap;
                        let (space, space_gap) = match pending {
                            Some(Pending { width: space, node, .. }) if inked => (space, ahead.before(Some(node), space)),
                            Some(_) => (0.0, 0.0),
                            None => joint.map_or((0.0, 0.0), |(node, kern)| (kern, ahead.before(Some(node), kern))),
                        };
                        let gap = ahead.before(Some(node), word);
                        let segment = gap + word;
                        let reach = width + space_gap + space + segment + ahead.gap();
                        let fits = reach <= line_width + text::unit() + FIT_EPSILON;
                        if fits && !spent || inked && glued {
                            if placed && !glued {
                                before_last = Some(reach);
                            }
                            let spaced = inked && pending.is_some();
                            if spaced && let Some(Pending { node, .. }) = pending {
                                extent = extent.join(self.space_extent(&cursor, node));
                            }
                            if let Some((sink, offset, share, line)) = place.as_mut() {
                                let x = *offset + width + space_gap + space + *share * (spaces + usize::from(spaced)) as f64;
                                if spaced && let Some(Pending { node, tabbed, .. }) = pending {
                                    let from = *offset + width + space_gap + *share * spaces as f64;
                                    if x > from {
                                        match tabbed {
                                            0 => sink.space(node, from, x - from, line.baseline),
                                            count => sink.tab(node, from, x - from, line.baseline, count),
                                        }
                                    }
                                }
                                sink.word(node, text, x + gap, word, line.baseline_of(at));
                            }
                            width += space_gap + space + segment;
                            snap = ahead;
                            spaces += usize::from(spaced);
                            extent = extent.join(Extent::NONE.with(ascent, descent, at));
                            (placed, inked, glued, atomic_last) = (true, true, false, false);
                            (pending, joint) = (None, None);
                            continue;
                        }
                    }
                    // (The cursor before it: each way out of here sets `cursor` anew.)
                    cursor.unread(piece, mark);
                    let before = cursor;
                    // The pending space (in its text's item) and the edges waiting after it come before the segment, but
                    // for edges that close the run: the space is at the end of its last line, and goes (Chromium:
                    // a box's end padding after it does not keep it, Edge 158, WPT CSS2 `inline-formatting-context-007`).
                    let collapses = inked && pending.is_some_and(|pending| pending.kept == 0.0);
                    let mut trailing = false;
                    // A forced break ends the edges that come after the word and the space before them: no line breaks at that
                    // space.
                    let mut held = false;
                    let joint = joint.take();
                    let (space, space_gap, after_space, edges_gap, ahead, segment) = loop {
                        let mut ahead = snap;
                        let (space, space_gap) = match pending {
                            Some(Pending { width: space, node, .. }) if inked && !trailing => (space, ahead.before(Some(node), space)),
                            Some(_) => (0.0, 0.0),
                            None => joint.map_or((0.0, 0.0), |(node, kern)| (kern, ahead.before(Some(node), kern))),
                        };
                        let after_space = ahead;
                        let edges_gap = if deferred.is_some() {
                            ahead.before(None, 0.0)
                        } else {
                            0.0
                        };
                        let x = width + space_gap + space + edges_gap;
                        let mut segment = self.segment(&before, ahead, indent + x);
                        // On a line that holds nothing yet, start edges with no room after a word go to the next one.
                        if segment.starts && !placed && x + segment.width > line_width + text::unit() + FIT_EPSILON {
                            segment = self.segment_before(&before, ahead, indent + x, false);
                        }
                        // Before a kept newline alone in its text, the space ends the line too.
                        if collapses && !trailing {
                            let ends = if segment.content && (!segment.inked || segment.hollow) { self.closes_the_run(&before) } else { None };
                            if segment.hollow && segment.width == 0.0 || ends.is_some() {
                                trailing = true;
                                held = ends == Some(true) && !atomic_last;
                                continue;
                            }
                        }
                        break (space, space_gap, after_space, edges_gap, ahead, segment);
                    };
                    let Segment {
                        width: segment,
                        past,
                        extent: piece_extent,
                        after,
                        pieces,
                        content,
                        inked: segment_inked,
                        atomic,
                        hollow: _,
                        snap: segment_snap,
                        soft,
                        starts: _,
                        vacant: segment_vacant,
                    } = segment;
                    // An absolute box after a space with no room for it is after the break there, at the next line's start
                    // (Blink's `LineBreaker::NextLine`: it is no item that can trail; Chromium 152, probed; WPT CSS2
                    // `float-after-wrapped-out-of-flow-box`).
                    // So is one after what overflows the line, a space between them or not, where the line may break.
                    let away = !content
                        && !glued
                        && inked
                        && width + space_gap + space > line_width + text::unit() + FIT_EPSILON
                        && self.places(&before, pieces)
                        && (pending.is_some() || self.may_end(&after, atomic_last));
                    if !content && !away {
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
                    let reach = reach + past;
                    // (Edges alone before it, or a marker, are no place to break after: `<s></s> ab`.)
                    let first = !inked;
                    if first
                        && reach > line_width + text::unit() + FIT_EPSILON
                        && let Some(cut) = self
                            .cut_overflowing(&before, line_width - (width + edges_gap), false)
                            .or_else(|| self.cut_before_edges(&before, false))
                    {
                        cursor = cut;
                        continue;
                    }
                    // Up to one layout unit past the room still fits (`text::unit()`).
                    let ends = !first && !glued && (spent || away || reach > line_width + text::unit() + FIT_EPSILON);
                    // End edges after the last space of the run, or of what a break ends, go with the word before it where they
                    // have no room, the space not counted (Blink breaks a line again that is too wide at its end,
                    // `LineBreaker::HandleOverflow`; Chromium 152, probed). Before other content they hang.
                    // (Nor is what a box that does not wrap ends with a place to break: it goes with its edges.)
                    let past_end = ends || !first && glued && reach > line_width + text::unit() + FIT_EPSILON;
                    if past_end
                        && trailing
                        && !spent
                        && place.is_none()
                        && self.ends_past(deferred.as_ref().map_or(&before, |(from, _)| from), line_width - width, atomic_last)
                    {
                        if let Some(last) = before_last {
                            let narrowed = last - 2.0 * text::unit();
                            let line = self.walk(&start, None, forced_start, narrowed, indent)?;
                            return Some(Line { narrowed: Some(narrowed), ..line });
                        }
                        // The line's only word: its last character, where it may break anywhere.
                        if let Some(cut) = self.cut_before_edges(&start, true) {
                            return self.walk(&cut, None, forced_start, line_width, indent);
                        }
                    }
                    if ends && !held {
                        // From the first edge waiting after the space, if any.
                        let mut from = deferred.take().map_or(before, |(from, _)| from);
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
                        // An absolute box right where the line breaks stays on it, unless the space before it has no room there
                        // (Blink breaks after its item: Chromium 152, probed; not in an inline box that opens there), or an
                        // empty box ends the line before it, but where an ideograph comes next: its text may break before it.
                        if from.at_a_place() && (pending.is_some() || !vacant || self.before_ideograph(&from)) && width + space_gap + space <= line_width + text::unit() + FIT_EPSILON {
                            while from.at_a_place()
                                && let Some(Piece::Open { node, .. }) = from.next()
                            {
                                from.next();
                                if let Some((sink, offset, share, _)) = place.as_mut() {
                                    sink.place(node, *offset + width + hang + *share * spaces as f64, None);
                                }
                                let mark = from.mark();
                                if let Some(piece) = from.next() {
                                    from.unread(piece, mark);
                                }
                            }
                        }
                        // The end edges right after the space the line breaks at end it, past its width if need
                        // be: the space goes at the line's end, the edges are glued to the content before it (as
                        // Edge 158 breaks `<span>ab </span><span>cd`). So do the empty boxes there.
                        let (closes, edges, edges_extent, after) = self.line_end(&from, pending.is_some(), !away);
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
                        cursor = from;
                        break;
                    }
                    let spaced = inked && pending.is_some() && !trailing;
                    if spaced && let Some(Pending { node, .. }) = pending {
                        extent = extent.join(self.space_extent(&before, node));
                    }
                    let waiting = deferred.take();
                    if let Some((sink, offset, share, line)) = place.as_mut() {
                        // Each collapsed space so far, this one's included, takes its share of a justified line.
                        let shares = (spaces + usize::from(spaced)) as f64;
                        let x = *offset + width + space_gap + space + *share * shares;
                        // The collapsed space itself, with its share (`Sink::space`: its text's decorations go under it).
                        if spaced && let Some(Pending { node, tabbed, .. }) = pending {
                            let from = *offset + width + space_gap + *share * spaces as f64;
                            if x > from {
                                match tabbed {
                                    0 => sink.space(node, from, x - from, line.baseline),
                                    count => sink.tab(node, from, x - from, line.baseline, count),
                                }
                            }
                        }
                        // The edges that waited after the space: there, before what follows them.
                        if let Some((from, count)) = waiting {
                            self.emit(&from, count, x, *line, &mut **sink, after_space);
                        }
                        self.emit_hyphenated(&before, pieces, x + edges_gap, *line, &mut **sink, ahead, hyphen);
                    }
                    vacant = segment_vacant;
                    if segment_inked {
                        atomic_last = atomic;
                        if !first && !glued {
                            before_last = Some(reach);
                        }
                    }
                    width += space_gap + space + edges_gap + segment + hyphen;
                    snap = segment_snap;
                    spaces += usize::from(spaced);
                    extent = extent.join(piece_extent);
                    placed = true;
                    // (A text past the line ends it, though the edges after it come back.)
                    spent |= past > 0.0 && reach > line_width + text::unit() + FIT_EPSILON;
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
        // The end edges of the boxes that go on to the next line and have theirs on this one too, past its end if need be: no
        // line breaks before for want of room for them (Chromium 152, probed; WPT css-overflow `block-ellipsis-048`).
        let mut edges = 0.0;
        if cloning && block_margins.is_none() {
            for cloned in self.cloned_at(&cursor, false) {
                if let Some((sink, offset, share, line)) = place.as_mut() {
                    let x = *offset + width + edges + *share * spaces as f64;
                    sink.again(cloned.node, x, line.baseline_of(cursor.context_of(cloned.node).place), cloned.end, true);
                }
                edges += cloned.end;
            }
        }
        if ending > 0.0 {
            width -= if hangs && line_width.is_finite() { ending } else { ending.min((width - line_width).max(0.0)) };
        }
        width += edges;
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
            narrowed: None,
            ascent,
            descent,
            spaces,
            forced,
            clear,
            aligned,
            block: block_margins,
        })
    }

    /// The subtrees aligned to the line's top or bottom or by what they hold, on the line from `start` to `end`, the first
    /// where they reach past their root's own box: a piece of one aligned to the top that is higher than its root's top (a taller child on the
    /// root's baseline, a raised one), a piece of one aligned to the bottom that is lower than its root's bottom. The
    /// whole subtree is aligned, not its root's box (CSS 2.1 §10.8.1, the aligned subtree; Chromium aligns the box's
    /// metrics united with its descendants' on the line: `inline/inline_box_state.cc`,
    /// `InlineLayoutStateStack::ApplyBaselineShift` for `kTop` and `kBottom`, and `EndBoxState`; Edge 158, WPT CSS2
    /// `anonymous-inline-inherit-001`: a `vertical-align: top` span around a span five times its size has that
    /// span's top at the line's top). `extent` grows to hold them. Most lines have none: nothing is kept then. At most
    /// 16 a line, the others stay aligned by their root's box. One in another is aligned to that one's top or bottom, not
    /// to the line's (`ApplyBaselineShift` leaves it to the nearest box so aligned that it is in; WPT CSS2
    /// `first-line-pseudo-013`). `middle`, `text-top` and `text-bottom` take the box's metrics so united too: an icon of 32
    /// in a `middle` span has its middle there, not the span's letters (Chromium 152, probed).
    #[inline(never)]
    fn aligned_subtrees(&self, start: &Cursor<'s, S>, end: &Cursor<'s, S>, extent: &mut Extent) -> Vec<Aligned> {
        // A piece's subtree root, and how far above and below the root's baseline it reaches; whether that is past
        // the root's box, or the root in another subtree.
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
            let aligned = |root, to| Aligned { root, to, above, below, within: None, raise: 0.0 };
            match place.anchor {
                Anchor::Top(own, root) => Some((aligned(root, AlignedTo::Top), above > own + FIT_EPSILON)),
                Anchor::Bottom(own, root) => Some((aligned(root, AlignedTo::Bottom), below > own + FIT_EPSILON)),
                // (In which, `held_in` says.)
                Anchor::Within(top, _, root) => Some((Aligned { within: Some(root), ..aligned(root, AlignedTo::side(top)) }, true)),
                Anchor::Held(_, root) => Some((Aligned { within: Some(root), ..aligned(root, AlignedTo::Parent) }, true)),
                Anchor::Line => None,
            }
        };
        let mut nested = false;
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
                if aligned.within.is_some() {
                    nested = true;
                    self.held_in(start, &mut found);
                }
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
            let Some((aligned, _)) = reach(piece) else { continue };
            if let Some(known) = found.iter_mut().find(|known| known.root == aligned.root) {
                known.above = known.above.max(aligned.above);
                known.below = known.below.max(aligned.below);
            } else if aligned.to == AlignedTo::Parent {
                // (One too many: as if it were on the line's baseline.)
                *extent = extent.with(aligned.above, aligned.below, Place::LINE);
            }
        }
        if nested {
            self.align_held(start, &mut found, extent);
            align_within(&mut found);
        }
        // The line is as tall as each of them at least: it grows down for one aligned to its top, up for one
        // aligned to its bottom.
        for aligned in found.iter().filter(|aligned| aligned.within.is_none()) {
            let height = aligned.above + aligned.below;
            match aligned.to {
                _ if !height.is_finite() => {}
                AlignedTo::Top => extent.below_top = extent.below_top.max(height),
                AlignedTo::Bottom => extent.above_bottom = extent.above_bottom.max(height),
                AlignedTo::Parent => {}
            }
        }
        found
    }

    /// The subtrees the last of `found` is in, each aligned in the next: as tall as their roots' own fonts at least,
    /// whatever they have on the line that starts at `line`. One aligned to a top or a bottom is in the nearest one so
    /// aligned, one by what it holds in the nearest of any.
    #[cold]
    #[inline(never)]
    fn held_in(&self, line: &Cursor<'s, S>, found: &mut Vec<Aligned>) {
        let Some(inner) = found.last_mut() else { return };
        inner.within = None;
        let (mut at, mut held) = (self.source.parent(inner.root), inner.to == AlignedTo::Parent);
        while let Some(node) = at.filter(|&node| node != self.run.container) {
            at = self.source.parent(node);
            let to = match line.vertical_align(node) {
                VerticalAlign::Top => AlignedTo::Top,
                VerticalAlign::Bottom => AlignedTo::Bottom,
                VerticalAlign::Middle | VerticalAlign::TextTop | VerticalAlign::TextBottom if held => AlignedTo::Parent,
                _ => continue,
            };
            let Item::Inline { strut, .. } = line.item(node) else { continue };
            if let Some(inner) = found.last_mut() {
                inner.within = Some(node);
            }
            if found.iter().any(|known| known.root == node) || found.len() >= 16 || found.try_reserve(1).is_err() {
                return;
            }
            let (above, below) = strut_extent(strut);
            held = to == AlignedTo::Parent;
            found.push(Aligned { root: node, to, above, below, within: None, raise: 0.0 });
        }
    }

    /// Where the subtrees of the line that starts at `line` aligned by what they hold are, the innermost first, and how far
    /// what each is in reaches with it: another of `found`, or the line, whose `extent` grows.
    #[cold]
    #[inline(never)]
    fn align_held(&self, line: &Cursor<'s, S>, found: &mut [Aligned], extent: &mut Extent) {
        // (One in another comes after it, or just before it with `held_in`: by how many it is in.)
        let depth = |found: &[Aligned], mut at: Aligned| {
            let mut depth = 0;
            while let Some(outer) = at.within.and_then(|outer| found.iter().find(|known| known.root == outer))
                && depth < found.len()
            {
                (at, depth) = (*outer, depth + 1);
            }
            depth
        };
        for level in (0..found.len()).rev() {
            for at in 0..found.len() {
                let mut held = found[at];
                if held.to != AlignedTo::Parent || depth(found, held) != level {
                    continue;
                }
                if let Item::Inline { strut: Some(strut), .. } = line.item(held.root)
                    && !self.source.hollow(held.root)
                {
                    held.above = held.above.max(strut.baseline);
                    held.below = held.below.max(strut.height - strut.baseline);
                }
                let parent = self.source.parent(held.root).map_or(line.root, |parent| line.context_of(parent));
                let place = align(parent, held.root, line.vertical_align(held.root), held.above, held.below, 0.0);
                held.raise = place.shift;
                found[at] = held;
                let (above, below) = (held.above + held.raise, held.below - held.raise);
                match held.within.and_then(|outer| found.iter_mut().find(|known| known.root == outer)) {
                    Some(outer) => (outer.above, outer.below) = (outer.above.max(above), outer.below.max(below)),
                    None => (extent.ascent, extent.descent) = (extent.ascent.max(above), extent.descent.max(below)),
                }
            }
        }
    }

    /// The room of the hyphen after a segment of text `node` that ends with a soft hyphen, `reach` into its line: 0
    /// when what follows fits on the line as far as another place to break (a later soft hyphen with its hyphen).
    #[cold]
    #[inline(never)]
    fn hyphen_at(&self, node: u32, after: &Cursor<'s, S>, reach: f64, line_width: f64) -> f64 {
        let width = |node| match given_item(self.source, node) {
            Item::Text { font, style, .. } => text::hyphen_width(font, &style.fitted(self.run.fit)),
            _ => 0.0,
        };
        let (mut cursor, mut reach) = (after.clone(), reach);
        loop {
            if !matches!(cursor.next(), Some(Piece::Opportunity { .. })) {
                return 0.0;
            }
            let segment = self.segment(&cursor, Snap::NONE, reach);
            if !segment.content {
                return 0.0;
            }
            reach += segment.width + segment.snap.gap();
            if reach > line_width + text::unit() + FIT_EPSILON {
                return width(node);
            }
            match segment.soft {
                Some(next) if reach + width(next) > line_width + text::unit() + FIT_EPSILON => cursor = segment.after,
                _ => return 0.0,
            }
        }
    }

    /// Whether only the edges of inline boxes and collapsible white space come from `from` to the end of the run, a forced
    /// break or a block, and whether it is a break.
    fn closes_the_run(&self, from: &Cursor<'s, S>) -> Option<bool> {
        let mut cursor = from.clone();
        let mut closes = false;
        loop {
            match cursor.next() {
                Some(Piece::Open { .. } | Piece::Close { .. }) => closes = true,
                Some(Piece::Space { kept: false, .. } | Piece::Opportunity { .. }) => {}
                // (A kept newline that starts its text has an empty word before it.)
                Some(Piece::Word { text: "", .. }) => {}
                None | Some(Piece::Block { .. }) => return closes.then_some(false),
                Some(Piece::Break { .. }) => return closes.then_some(true),
                _ => return None,
            }
        }
    }

    /// What a space of the text `node` gives its line's height: its box's own font does otherwise, but for a hollow box
    /// (`TextStyle::hollow`).
    fn space_extent(&self, cursor: &Cursor<'s, S>, node: u32) -> Extent {
        let Some(parent) = self.source.parent(node).filter(|&parent| self.source.hollow(parent)) else {
            return Extent::NONE;
        };
        let Item::Text { font, style, .. } = cursor.item(node) else {
            return Extent::NONE;
        };
        let (ascent, descent) = strut_extent(Some(self.source.text_metrics(font, &style.fitted(self.run.fit))));
        let within = if self.run.fit == 1.0 { cursor.context_of(parent) } else { cursor.fitted_context(parent, self.run.fit) };
        Extent::NONE.with(ascent, descent, within.place)
    }

    /// What the box of the line break `node` holds before it on the line from `start`: a word or an atomic inline, and
    /// whether one of them is a word of its own (not of a box in it).
    #[inline(never)]
    fn before_break(&self, start: &Cursor<'s, S>, node: u32) -> (bool, bool) {
        const DEPTH: usize = 256;
        let parent = self.source.parent(node);
        let mut cursor = start.clone();
        let (mut held, mut worded) = (false, false);
        while let Some(piece) = cursor.next() {
            let (at, word) = match piece {
                Piece::Break { node: Some(at), .. } if at == node => break,
                Piece::Word { node, text, .. } if !text.is_empty() => (node, true),
                Piece::Atomic { node, .. } => (node, false),
                _ => continue,
            };
            let mut above = self.source.parent(at);
            worded |= word && above == parent;
            for _ in 0..DEPTH {
                held |= above == parent;
                if held || above.is_none() || above == Some(self.run.container) {
                    break;
                }
                above = above.and_then(|above| self.source.parent(above));
            }
        }
        (held, worded)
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

    /// Whether what comes from `from`, edges to the end of the run, a forced break or a block, starts with end edges that have
    /// no room in `room`, or has none before the break: no line breaks at the space before that.
    #[cold]
    #[inline(never)]
    fn ends_past(&self, from: &Cursor<'s, S>, room: f64, atomic: bool) -> bool {
        let over = |width: f64| width > room + text::unit() + FIT_EPSILON;
        let (count, width, _, mut rest) = self.closes(from);
        if count > 0 && over(width) {
            return true;
        }
        // (After an atomic inline a line may break: the start edges go to the next one.)
        if atomic && count == 0 {
            return false;
        }
        let mut edges = width;
        loop {
            match rest.next() {
                Some(Piece::Open { width, .. } | Piece::Close { width, .. }) => edges += width,
                Some(Piece::Space { .. } | Piece::Opportunity { .. } | Piece::Word { text: "", .. }) => {}
                Some(Piece::Break { .. }) => return over(edges),
                _ => return false,
            }
        }
    }

    /// What stays on the line that breaks at `from`, though what comes after it does not: the inline boxes with nothing in
    /// them, however wide their edges are, and with `closes` the end edges of those around (Blink's `LineBreaker::Rewind`, then the
    /// tags as items that trail, less the last open ones, `RewindTrailingOpenTags`; Chromium 152, probed: 390 rows
    /// of `<i></i><b></b>text`, `aa <u></u><i></i>`, `<b> </b>`; an absolute box's place goes with the empty box after it,
    /// and else with what follows; a box with one in it is not empty; without `places` none is gone past). How many pieces, their
    /// width and extent, and the cursor after them.
    #[inline(never)]
    fn line_end(&self, from: &Cursor<'s, S>, closes: bool, places: bool) -> (usize, f64, Extent, Cursor<'s, S>) {
        let mut cursor = from.clone();
        let mut found = (0, 0.0, Extent::NONE, from.clone());
        let (mut count, mut width, mut extent) = (0, 0.0, Extent::NONE);
        // The boxes open there, and the absolute boxes' places among them.
        let mut open = 0usize;
        loop {
            let (edge, ascent, descent, place) = match cursor.next() {
                Some(Piece::Open { mark: true, .. }) if open > 0 || !places => return found,
                Some(Piece::Open { mark: true, .. } | Piece::Close { mark: true, .. }) => {
                    count += 1;
                    continue;
                }
                Some(Piece::Open { width, ascent, descent, place, .. }) => {
                    open += 1;
                    (width, ascent, descent, place)
                }
                Some(Piece::Close { width, ascent, descent, place, .. }) if open > 0 || closes => {
                    open = open.saturating_sub(1);
                    (width, ascent, descent, place)
                }
                // (White space alone in a box collapses with what is before it.)
                Some(Piece::Space { kept: false, width: 0.0, .. } | Piece::Opportunity { .. }) if open > 0 => {
                    count += 1;
                    continue;
                }
                _ => return found,
            };
            count += 1;
            width += edge;
            extent = extent.join(Extent::NONE.with(ascent, descent, place));
            if open == 0 {
                let mark = cursor.mark();
                if let Some(piece) = cursor.next() {
                    cursor.unread(piece, mark);
                }
                found = (count, width, extent, cursor.clone());
            }
        }
    }

    /// Put `pieces` pieces from `from` at `x` in `line`, `snap` the text item open before them (the rounding of the
    /// items that end among them goes before what follows each).
    fn emit(&self, from: &Cursor<'s, S>, pieces: usize, x: f64, line: LineBox<'_>, sink: &mut dyn Sink, snap: Snap) {
        self.emit_hyphenated(from, pieces, x, line, sink, snap, 0.0);
    }

    /// Whether an absolute box's place is among the `pieces` from `from`.
    #[inline(never)]
    fn places(&self, from: &Cursor<'s, S>, pieces: usize) -> bool {
        let mut cursor = from.clone();
        (0..pieces).any(|_| matches!(cursor.next(), Some(Piece::Open { mark: true, .. })))
    }

    /// Whether a line may end before the absolute boxes' places that end at `after`: at an atomic inline (what is before them is
    /// `atomic`), at white space or at the run's end, past the edges there.
    #[inline(never)]
    fn may_end(&self, after: &Cursor<'s, S>, atomic: bool) -> bool {
        const LOOKAHEAD: usize = 16;
        let mut cursor = after.clone();
        if atomic && cursor.wraps_in(None) {
            return true;
        }
        for _ in 0..LOOKAHEAD {
            match cursor.next() {
                Some(Piece::Open { .. } | Piece::Close { .. }) => {}
                Some(Piece::Word { .. }) => return false,
                _ => return cursor.wraps_in(None),
            }
        }
        false
    }

    /// Give `sink` the absolute boxes' places from `from`, after the last line, which what is on it overflows: on an empty line
    /// at `top` (Chromium 152, probed).
    #[cold]
    #[inline(never)]
    fn places_below(&self, from: &Cursor<'s, S>, top: f64, sink: &mut dyn Sink) {
        let (left, width) = self.shape.map_or((0.0, self.width), |shape| {
            let (left, width, _) = shape.room(top, 0.0);
            (left, width)
        });
        let start = match self.align {
            TextAlign::End => width,
            TextAlign::Center => text::half_unit(width),
            _ => 0.0,
        };
        let mut cursor = from.clone();
        while let Some(piece) = cursor.next() {
            if let Piece::Open { node, mark: true, .. } = piece {
                sink.below(node, left + if width.is_finite() { start } else { 0.0 }, None);
            }
        }
    }

    /// Whether an ideograph is the first letter from `from`.
    #[inline(never)]
    fn before_ideograph(&self, from: &Cursor<'s, S>) -> bool {
        const LOOKAHEAD: usize = 16;
        let mut cursor = from.clone();
        for _ in 0..LOOKAHEAD {
            match cursor.next() {
                Some(Piece::Word { text, .. }) => return text.chars().next().is_some_and(text::ideograph),
                Some(Piece::Open { .. } | Piece::Close { .. } | Piece::Opportunity { .. }) => {}
                _ => return false,
            }
        }
        false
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
        // The kerning with the text before that is in the next one's first letter: the edges between them are before it.
        let mut shared = 0.0;
        // (A sink that puts them in another order finds where they meet there.)
        let places = !sink.reorders();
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
                    match (std::mem::take(&mut shared), cursor.late * self.run.fit) {
                        (0.0, 0.0) => sink.word(node, text, x, width, last_baseline),
                        shares => sink.word_between(node, text, x, width, last_baseline, shares),
                    }
                    x += width;
                    if hyphen > 0.0
                        && text.ends_with(text::SOFT_HYPHEN)
                        && let Item::Text { style, .. } = given_item(self.source, node)
                    {
                        sink.hyphen(node, style.hyphen.text(), x, hyphen, last_baseline);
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
                Some(Piece::Open { node, mark: true, .. }) => {
                    sink.place(node, x - if places { cursor.late * self.run.fit } else { 0.0 }, None);
                }
                Some(Piece::Close { mark: true, .. }) => {}
                Some(Piece::Open {
                    node, width, place, ..
                }) => {
                    x += snap.before(None, width);
                    last_baseline = line.baseline_of(place);
                    shared = cursor.late * self.run.fit;
                    sink.open_sized(node, x - if places { shared } else { 0.0 }, last_baseline, width);
                    x += width;
                }
                Some(Piece::Close {
                    node, width, place, ..
                }) => {
                    x += snap.before(None, width);
                    last_baseline = line.baseline_of(place);
                    shared = cursor.late * self.run.fit;
                    sink.close_sized(node, x - if places { shared } else { 0.0 }, last_baseline, width);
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
    /// left offset and width; `top` is where it goes. `indent` (the first line's `text-indent`) moves its start in; it is
    /// broken no wider than `limit` (`Self::limits`).
    fn line_at(
        &self,
        from: &Cursor<'s, S>,
        forced_start: bool,
        top: &mut f64,
        indent: f64,
        limit: f64,
    ) -> Option<(Line<'s, S>, f64, f64)> {
        let Some(shape) = self.shape else {
            let width = self.width - indent;
            return self
                .walk(from, None, forced_start, width.min(limit).max(0.0), indent)
                .map(|line| (line, indent, width));
        };
        let least = self.strut_at(from).filter(|_| !self.source.hollow(self.run.container)).map_or(0.0, |strut| strut.height);
        loop {
            // The room over the line's own height: a float that starts or ends within it narrows the whole line (as
            // Edge 158 lays out WPT CSS2 `floats-wrap-top-below-inline-001l`), so a taller line is broken again in
            // the room its height leaves, a few times at most.
            let mut band = least;
            let mut tries = 0;
            let (line, width, left, below) = loop {
                let (left, width, below) = shape.room(*top, band);
                let (left, width) = (left + indent, width - indent);
                let line = self.walk(from, None, forced_start, width.min(limit), indent)?;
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
                // What did not fit in the room a taller line leaves is gone from it: beside a float's shape, the line has
                // the room its own height leaves, when it stays as low there (Blink's `InlineLayoutAlgorithm::Layout`
                // breaks it again; Chromium 152, WPT css-shapes `shape-outside-border-box-border-radius-002`).
                if tries > 0 && height < band - FIT_EPSILON {
                    let (own_left, own_width, own_below) = shape.room(*top, height.max(least));
                    let (own_left, own_width) = (own_left + indent, own_width - indent);
                    if own_width > width + FIT_EPSILON {
                        let own = self.walk(from, None, forced_start, own_width.min(limit), indent)?;
                        if own.block.is_none() && own.ascent + own.descent <= height.max(least) + FIT_EPSILON {
                            break (own, own_width, own_left, own_below);
                        }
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
                        && Cursor::new(self.source, self.run, self.em).wraps_in(None)
                        && !Self::only_edges(from) =>
                {
                    *top = below
                }
                _ => return Some((line, left, width)),
            }
        }
    }

    /// Whether nothing but inline boxes' edges is left of the run: they overflow beside floats where a word goes down
    /// (Chromium 152, probed: after two floats of half the line, `<s style="padding-left: 30px"></s>` is beside them).
    #[cold]
    fn only_edges(from: &Cursor<'s, S>) -> bool {
        let mut cursor = from.clone();
        loop {
            match cursor.next() {
                None => return true,
                Some(Piece::Open { .. } | Piece::Close { .. } | Piece::Opportunity { .. } | Piece::Space { kept: false, .. }) => {}
                Some(_) => return false,
            }
        }
    }

    /// Lay the run out in lines into `sink`.
    pub(crate) fn lay_out(&self, sink: &mut dyn Sink) -> Lines {
        self.lay_out_with_clamp(sink, 0)
    }

    /// The run's lines, measured and put nowhere.
    pub(crate) fn measure(&self) -> Lines {
        self.lay_out_into(&mut Nowhere, 0)
    }

    /// Only text painting requests an ellipsis, on the line number `limit` (from
    /// 1; 0: none). Keep the same line breaks, geometry and subsequent overflow
    /// as layout and hit testing.
    pub(crate) fn lay_out_with_clamp(&self, sink: &mut dyn Sink, limit: usize) -> Lines {
        if self.rtl || self.has_right_to_left() {
            let mut bidi = BidiSink {
                inner: sink,
                paragraph: u8::from(self.rtl),
                mirrored: self.rtl,
                // (An override of the container is around its lines.)
                around: match self.bidi {
                    text::UnicodeBidi::BidiOverride | text::UnicodeBidi::IsolateOverride => vec![(self.bidi, self.rtl)],
                    _ => Vec::new(),
                },
                starts: false,
                held: Vec::new(),
                shares: Vec::new(),
            hanging: None,
                embeddings: crate::bidi::Embeddings::default(),
                embedding: &|node| self.source.embedding(node),
                passing: false,
                measure: &|node, part| match given_item(self.source, node) {
                    Item::Text { font, style, .. } => text::word_width(font, style, part),
                    _ => 0.0,
                },
            };
            return self.lay_out_into(&mut bidi, limit);
        }
        self.lay_out_into(sink, limit)
    }

    /// Whether the paragraph that starts at `from` is right to left: as its container, or with `unicode-bidi: plaintext`
    /// as its first strong character (UAX #9 P2 and P3), left to right without one.
    fn paragraph_direction(&self, from: &Cursor<'s, S>) -> bool {
        if !plain(self.bidi) {
            return self.rtl;
        }
        let mut search = crate::bidi::FirstStrong::default();
        let mut cursor = from.clone();
        let isolating = |node: u32| self.source.embedding(node).is_some_and(|(bidi, _)| crate::bidi::isolates(bidi));
        loop {
            let found = match cursor.next() {
                Some(Piece::Word { text, .. }) => search.text(text),
                Some(Piece::Open { node, .. }) if isolating(node) => {
                    search.enter();
                    None
                }
                Some(Piece::Close { node, .. }) if isolating(node) => {
                    // (One open since the paragraph before: what follows it is out of it.)
                    let _ = search.leave();
                    None
                }
                Some(Piece::Break { .. } | Piece::Block { .. }) | None => return false,
                Some(_) => None,
            };
            match found {
                Some(crate::bidi::Strong::RightToLeft) => return true,
                Some(crate::bidi::Strong::LeftToRight) => return false,
                _ => {}
            }
        }
    }

    /// Whether `holds` a text of the run.
    fn any_text(&self, holds: &dyn Fn(&str, &TextStyle) -> bool) -> bool {
        fn any<S: Source>(source: &S, mut node: Option<u32>, end: Option<u32>, depth: usize, holds: &dyn Fn(&str, &TextStyle) -> bool) -> bool {
            while let Some(current) = node.filter(|&node| Some(node) != end) {
                let found = match source.item(current) {
                    Item::Text { text, style, .. } => holds(text, style),
                    Item::Inline { .. } if depth < 256 => any(source, source.first_child(current), None, depth + 1, holds),
                    _ => false,
                };
                if found {
                    return true;
                }
                node = source.next_sibling(current);
            }
            false
        }
        any(self.source, Some(self.run.first), self.run.end, 0, holds)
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

    /// How wide `text-wrap-style` breaks each of the run's lines from `from` (at `top`, `indent` in, `started` after a
    /// forced break) to a forced break, `first` for the run's first ones (CSS Text 4 §6.2.1); empty where they fill the
    /// width as usual: in an unbounded width, and as Chromium 158 decides (800 random paragraphs, all but two broken at
    /// the same words):
    /// - balance: the breaks whose lines, the last one too, leave the least room (its squares' sum), for 2 to 6 lines,
    ///   and only those before the first forced break (getbootstrap.com's lead paragraph);
    /// - pretty: only when the last line is one unbreakable piece shorter than a third of the width; then, over the last
    ///   four lines, the breaks that give it company and whose other lines leave the least room.
    /// Beside floats each line has the room of its own place, as many lines being beside them as the container's line
    /// height tells; only where the room changes once, and every line is as high (`Self::level`; Chromium 152, 82
    /// written cases and 3,000 random paragraphs). A float among the texts leaves the lines as they are. `None` where
    /// `pretty` waits for the next line: the room changes more than once from this one.
    #[inline(never)]
    fn limits(&self, from: &Cursor<'s, S>, first: bool, started: bool, mut top: f64, indent: f64) -> Option<Vec<f64>> {
        const BALANCED: usize = 6;
        const PRETTY: usize = 4;
        const TIE: f64 = 1e-6;
        let balance = self.wrap_style == text::WrapStyle::Balance;
        // (Nor where the first line's texts are not the others'.)
        if self.wrap_style == text::WrapStyle::Auto
            || from.first
            || !self.width.is_finite()
            || self.width <= 0.0
            || balance && !first
            // (Edge 159: of 300 random texts with a hanging indent none is broken otherwise.)
            || !balance && self.later_indent(false) != 0.0
        {
            return Some(Vec::new());
        }
        // The room of each line: `beside` lines have the floats', those after them the one under.
        let (mut rooms, mut beside, mut lowered) = ([self.width; 2], 0, false);
        if let Some(shape) = self.shape {
            // (From where the first line goes: lower than `top` when its first word does not fit there.)
            let place = top;
            if self.line_at(from, started, &mut top, indent, f64::INFINITY).is_none() {
                return Some(Vec::new());
            }
            let height = self.strut_at(from).map_or(0.0, |strut| strut.height);
            let Some(steps) = shape.steps(top, height.max(0.0)) else { return balance.then(Vec::new) };
            rooms = [steps.beside, steps.under];
            lowered = top > place && steps.end <= 0.0;
            if lowered && !balance {
                return Some(Vec::new());
            }
            if steps.end > 0.0 {
                if height <= 0.0 || !self.level() {
                    return Some(Vec::new());
                }
                beside = ((steps.end - FIT_EPSILON) / height).ceil().clamp(0.0, 4096.0) as usize;
            }
        }
        if self.floats_among_texts() {
            return Some(Vec::new());
        }
        let room_of = |line: usize| if line < beside { rooms[0] } else { rooms[1] };
        // What a line that fills its room is broken in: beside the floats, the room it was chosen in, were it lower down
        // than counted (a taller line before it).
        let filled = |line: usize, indent: f64| if line < beside { rooms[0] - indent } else { f64::INFINITY };
        // (No forced break within them.)
        let later = self.later_indent(false);
        let as_they_are = |count: usize| (0..beside.min(count)).map(|line| filled(line, if line == 0 { indent } else { later })).collect::<Vec<_>>();
        // The line `line` lines after the first, broken `narrower` than its room.
        let line_at = |from: &Cursor<'s, S>, line: usize, started: bool, indent: f64, narrower: f64| {
            let room = room_of(line) - indent;
            self.walk(from, None, started, (room - narrower).max(0.0), indent).map(|line| (line, room))
        };
        // The lines as they fill the width: the last ones kept, all of them counted.
        let mut lines: Vec<(Line<'s, S>, f64)> = Vec::new();
        let mut count = 0;
        let mut next = line_at(from, 0, started, indent, 0.0);
        while let Some((line, room)) = next {
            count += 1;
            // (A block in an inline box, or a word cut where it overflows: left as they are.)
            if line.block.is_some() || line.end.cut.is_some() {
                return Some(Vec::new());
            }
            if balance && count > BALANCED {
                return Some(as_they_are(beside));
            }
            // (Nor one that does not fit beside the floats: it goes lower.)
            if count <= beside && line.width - line.hanging > room + FIT_EPSILON {
                return Some(Vec::new());
            }
            if lines.len() == PRETTY && !balance {
                lines.remove(0);
            }
            next = if line.forced { None } else { line_at(&line.end, count, false, later, 0.0) };
            lines.push((line, room));
        }
        // The next line shorter than one `width` wide in `room`.
        let shorter = |width: f64, room: f64| room - width + 2.0 * text::unit();
        // Whether a line has no break in it: no shorter one starts where it does.
        let single = |line: &Line<'s, S>, at: usize, room: f64| {
            line_at(&line.start, at, false, later, shorter(line.width, room)).is_none_or(|(less, _)| less.end.given >= line.end.given)
        };
        // A first word under the floats: the narrowest lines as many as these, each as full as it can be (Chromium 152:
        // 15 of 15 random paragraphs, where the least room left is that of 10).
        if lowered {
            let (mut narrow, mut wide) = (0.0, rooms[0]);
            while count > 1 && wide - narrow > text::unit() {
                let width = (narrow + wide) / 2.0;
                let mut next = self.walk(from, None, started, (width - indent).max(0.0), indent);
                let mut lines = 0;
                while let Some(line) = next.filter(|line| line.width - line.hanging <= width + FIT_EPSILON && line.end.cut.is_none()) {
                    lines += 1;
                    if line.forced || lines > count {
                        break;
                    }
                    next = self.walk(&line.end, None, false, (width - later).max(0.0), later);
                }
                *(if lines == count { &mut wide } else { &mut narrow }) = width;
            }
            let mut limits = vec![wide; if count > 1 { count } else { 0 }];
            limits.iter_mut().enumerate().for_each(|(line, limit)| *limit -= if line == 0 { indent } else { later });
            return Some(limits);
        }
        let Some((last, room)) = lines.last().filter(|_| count > 1) else { return Some(Vec::new()) };
        if !balance && (last.width >= room / 3.0 || !single(last, count - 1, *room)) {
            return Some(as_they_are(count));
        }
        let end = last.end.given;
        // Every place a line may start, by how far in the run it is: the least cost of the lines before it, the line that
        // led there, and which one it is from the first beside the floats. The lines go forward, so the nearest one left
        // has its cost for good. (Beside floats another way there, dearer but of other lines, might cost less in the end:
        // Chromium does not look for it.)
        struct Start<C> {
            cursor: C,
            at: usize,
            line: usize,
            cost: f64,
            before: usize,
            limit: f64,
            done: bool,
        }
        let opened = count - lines.len();
        let mut starts = vec![Start { cursor: lines[0].0.start.clone(), at: lines[0].0.start.given, line: opened.min(beside), cost: 0.0, before: usize::MAX, limit: f64::INFINITY, done: false }];
        // No dearer than the lines as they are.
        let mut bound = if balance && beside == 0 { lines.iter().map(|(line, room)| (room - line.width).max(0.0).powi(2)).sum::<f64>() + TIE } else { f64::INFINITY };
        while let Some(index) = (0..starts.len()).filter(|&i| !starts[i].done && starts[i].at != end).min_by_key(|&i| starts[i].at) {
            starts[index].done = true;
            let (cursor, cost, number) = (starts[index].cursor.clone(), starts[index].cost, starts[index].line);
            let opening = index == 0 && opened == 0;
            let mut narrower = 0.0;
            while let Some((line, room)) = line_at(&cursor, number, opening && started, if opening { indent } else { later }, narrower) {
                let left = (room - line.width).max(0.0);
                let whole = line.end.given == end;
                if line.end.cut.is_some()
                    || narrower > 0.0 && left < narrower - 1.5 * text::unit()
                    || (balance || !whole) && cost + left * left > bound
                {
                    break;
                }
                // (Beside floats a last line of one piece costs more: without it, 9 of 2,971 random paragraphs differ from
                // Chromium 152, with it 3, whose two choices leave the same room. A larger cost gives the same.)
                let alone = || if balance && whole && beside > 0 && single(&line, number, room) { 0.5 * self.em.size * self.width } else { 0.0 };
                let total = if balance || !whole {
                    cost + left * left + alone()
                } else if single(&line, number, room) {
                    f64::INFINITY
                } else {
                    cost
                };
                if total <= bound {
                    let limit = if narrower > 0.0 { room - narrower } else { filled(number, if opening { indent } else { later }) };
                    let after = if whole { 0 } else { (number + 1).min(beside) };
                    match starts.iter().position(|start| start.at == line.end.given) {
                        // (Of two as good, the one whose lines before are longer.)
                        Some(known) if starts[known].cost < total - TIE => {}
                        Some(known) => {
                            let start = &mut starts[known];
                            (start.cost, start.before, start.limit, start.line) = (total, index, limit, after);
                        }
                        None => starts.push(Start { at: line.end.given, line: after, cost: total, before: index, limit, done: false, cursor: line.end.clone() }),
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
        let Some(mut at) = starts.iter().position(|start| start.at == end && start.cost.is_finite()) else { return Some(Vec::new()) };
        let mut limits = Vec::new();
        while at != 0 {
            limits.push(starts[at].limit);
            at = starts[at].before;
        }
        limits.extend((0..opened).rev().map(|line| filled(line, if line == 0 { indent } else { later })));
        limits.reverse();
        Some(limits)
    }

    /// Whether a float of the run comes after some of its content.
    fn floats_among_texts(&self) -> bool {
        // (`met`: some content is before.)
        fn among<S: Source>(source: &S, mut node: Option<u32>, end: Option<u32>, depth: usize, met: &mut bool) -> bool {
            while let Some(current) = node.filter(|&node| Some(node) != end) {
                match source.item(current) {
                    Item::Skip | Item::Place => {
                        if *met && source.floating(current) {
                            return true;
                        }
                    }
                    Item::Inline { .. } => {
                        if depth < 256 && among(source, source.first_child(current), None, depth + 1, met) {
                            return true;
                        }
                    }
                    Item::Text { text, style, .. } => *met |= style.white_space.keeps_spaces() || !text.trim_matches([' ', '\t', '\n', '\r', '\x0c']).is_empty(),
                    _ => *met = true,
                }
                node = source.next_sibling(current);
            }
            false
        }
        among(self.source, Some(self.run.first), self.run.end, 0, &mut false)
    }

    /// Whether every line of the run is as high as its container's own: only texts and inline boxes on the baseline, in
    /// fonts that reach no further over and under it than the container's (their line heights are not looked at, as
    /// Chromium 152 does not).
    fn level(&self) -> bool {
        fn holds<S: Source>(source: &S, em: Em, mut node: Option<u32>, end: Option<u32>, depth: usize) -> bool {
            while let Some(current) = node.filter(|&node| Some(node) != end) {
                let fits = match source.item(current) {
                    Item::Inline { em: own, .. } => {
                        own.is_none_or(|own| own.ascent <= em.ascent + FIT_EPSILON && own.descent <= em.descent + FIT_EPSILON)
                            && source.vertical_align(current) == VerticalAlign::Baseline
                            && depth < 256
                            && holds(source, em, source.first_child(current), None, depth + 1)
                    }
                    Item::Atomic { .. } | Item::Block { .. } => false,
                    _ => true,
                };
                if !fits {
                    return false;
                }
                node = source.next_sibling(current);
            }
            true
        }
        holds(self.source, self.em, Some(self.run.first), self.run.end, 0)
    }

    /// How far a line's annotations reach out of it, before it and after it in the order of the blocks: below zero,
    /// the room its content leaves there (Blink's `ComputeAnnotationOverflow`).
    #[inline(never)]
    fn reach(&self, line: &Line<'s, S>, forced_start: bool, broken_in: f64, indent: f64) -> [f64; 2] {
        let height = line.ascent + line.descent;
        let line_box = LineBox { top: 0.0, baseline: line.ascent, bottom: height, aligned: &line.aligned, start: 0.0 };
        let mut reach = Reach {
            source: self.source,
            container: (self.run.container, self.em),
            fit: self.run.fit,
            content: [line.ascent; 2],
            annotations: [f64::INFINITY, f64::NEG_INFINITY],
            ruby: RubyLine::EMPTY,
        };
        self.walk(&line.start, Some((&mut reach, 0.0, 0.0, line_box)), forced_start, broken_in, indent);
        // What is lower than a letter of the line's font counts as one in the middle of the line (a small picture alone).
        if reach.content[1] - reach.content[0] < self.em.size {
            let over = ((height - self.em.size) / 2.0).max(0.0);
            reach.content = [over, over + self.em.size];
        }
        if let Some((_, over)) = reach.ruby.side(false) {
            reach.annotations[0] = reach.annotations[0].min(over);
        }
        if let Some((_, under)) = reach.ruby.side(true) {
            reach.annotations[1] = reach.annotations[1].max(under);
        }
        // Content taller than its line reaches out of nothing by itself.
        let side = |content: f64, annotation: f64| if annotation.is_finite() { content.max(annotation) } else { content.min(0.0) };
        let over = side(-reach.content[0], -reach.annotations[0]);
        let under = side(reach.content[1] - height, reach.annotations[1] - height);
        if self.source.turned_over() { [under, over] } else { [over, under] }
    }

    /// The start of the run: of its container's first line when that has a style of its own.
    fn start(&self) -> Cursor<'s, S> {
        let mut start = Cursor::new(self.source, self.run, self.em);
        if let Some((_, em)) = self.source.first_line() {
            start.first = true;
            start.root.em = em;
            start.context = start.root;
        }
        start
    }

    /// The container's own line box on the line that starts at `from`: on a first line of its own style the one of that style,
    /// unless the container's is higher (CSS Pseudo 4 §2.1; Chromium 152, WPT css-pseudo `first-line-line-height-002` and
    /// css-inline `text-box-trim-first-line-pseudo-003`).
    fn strut_at(&self, from: &Cursor<'s, S>) -> Option<LineMetrics> {
        // (On a fitted line, the container's own alone is as large as its text.)
        let first = if from.first && self.run.fit == 1.0 { self.source.first_line().and_then(|(strut, _)| strut) } else { None };
        self.strut.filter(|own| first.is_none_or(|first| own.height > first.height)).or(first)
    }

    /// `tally` gone on to where the first line's cursor `from` is once it has given `to` pieces.
    #[cold]
    #[inline(never)]
    fn tally(&self, from: &Cursor<'s, S>, to: usize, tally: &mut Tally) {
        let mut cursor = from.clone();
        while cursor.given < to
            && let Some(piece) = cursor.next()
        {
            tally.count(&piece);
        }
    }

    /// What the first line holds: of a word cut where it overflows, which is whole from the line's start, what is before the
    /// rest that follows the line.
    #[cold]
    #[inline(never)]
    fn first_line_holds(&self, line: &Line<'s, S>) -> Tally {
        let mut end = line.end.clone();
        let rest = loop {
            match end.next() {
                Some(Piece::Opportunity { .. }) => {}
                Some(Piece::Word { text, .. }) => break text.as_ptr() as usize,
                _ => break 0,
            }
        };
        let mut tally = Tally::default();
        let mut cursor = line.start.clone();
        while cursor.given < line.end.given
            && let Some(piece) = cursor.next()
        {
            if let Piece::Word { text, .. } = piece
                && let Some(head) = rest.checked_sub(text.as_ptr() as usize).filter(|&head| head > 0).and_then(|head| text.get(..head))
                && head.len() < text.len()
            {
                tally.letters += head.chars().count() as u32;
                break;
            }
            tally.count(&piece);
        }
        tally
    }

    /// The end of the first line, read on in the style of the lines after it: what that line holds, `to`, passed over. The
    /// word it ends in is cut after as many characters (Chromium 152 keeps one text for both, `inline/inline_node.cc`,
    /// `ShapeTextForFirstLineIfNeeded`: its first line's `text-transform` may not change its length).
    #[cold]
    #[inline(never)]
    fn after_first_line(&self, to: Tally) -> Cursor<'s, S> {
        let mut cursor = Cursor::new(self.source, self.run, self.em);
        let mut at = Tally::default();
        while at < to {
            let mark = cursor.mark();
            let Some(piece) = cursor.next() else { break };
            let mut after = at;
            after.count(&piece);
            if after > to
                && let Piece::Word { text, .. } = piece
            {
                let stays = (to.letters - at.letters) as usize;
                let head = text.char_indices().nth(stays).map_or(text.len(), |(head, _)| head);
                cursor.unread(piece, mark);
                cursor.cut = Some(Cut { at: text.as_ptr() as usize, head });
                cursor.next();
                break;
            }
            at = after;
        }
        cursor
    }

    fn lay_out_into(&self, sink: &mut dyn Sink, limit: usize) -> Lines {
        let start = self.start();
        let chosen = self.limits(&start, true, true, 0.0, self.indent);
        let mut later = chosen.is_none();
        let mut limits = chosen.unwrap_or_default().into_iter();
        let mut limit_width = limits.next().unwrap_or(f64::INFINITY);
        let mut lines = Lines::default();
        let mut forced_start = true;
        let mut top = 0.0;
        // The first line starts `indent` in (`text-indent`); the others at the start, but as `later_indents` says.
        let mut next = self.line_at(&start, true, &mut top, self.indent, limit_width);
        let mut indent = self.indent;
        // What the next block's top margin collapses with: the bottom margin of the block on the line before, and all those
        // of the blocks they collapse through (the largest positive one, the most negative one).
        let mut pending: Option<[f64; 2]> = None;
        // How far the annotations of the line before reach under it, or below zero the room under its content.
        let (annotated, columned) = (self.source.annotated(), self.source.columned());
        let mut before = 0.0;
        // Whether the paragraph's direction is the other one than its container's, whose frame the lines are in.
        let mut turned = false;
        // Whether a justified line takes room elsewhere than at the spaces between its words, once one is met.
        let mut stretches: Option<bool> = None;
        // `text-fit`: how much all its lines are scaled, when it is alike.
        let fits = self.fit.scale != text::FitScale::None;
        let together = (fits && self.fit.lines == text::FitLines::Consistent).then(|| self.consistent_fit());
        while let Some((mut line, left, line_width)) = next {
            if line.end.first {
                line.end = self.after_first_line(self.first_line_holds(&line));
            }
            let mut broken_in = line.narrowed.unwrap_or(line_width.min(limit_width).max(0.0));
            let mut fitted = None;
            if fits {
                let fit = match together {
                    _ if line.block.is_some() => 1.0,
                    Some(fit) => fit,
                    None => self.line_fit(&line, forced_start, broken_in, line_width, indent),
                };
                sink.fit(fit);
                lines.fits = Some([lines.fits.map_or(fit, |[first, _]| first), fit]);
                if fit != 1.0
                    && let Some((breaker, own, width)) = self.fit_line(&line, fit, forced_start, broken_in, indent)
                {
                    // (The next line starts where this one was broken, as its own size has it.)
                    line = Line { end: line.end, forced: line.forced, clear: line.clear, ..own };
                    broken_in = line.narrowed.unwrap_or(width);
                    fitted = Some(breaker);
                }
            }
            // What reads this line, at the size its text has on it.
            let reader = fitted.as_ref().unwrap_or(self);
            let height = line.ascent + line.descent;
            // Blocks in inline boxes one after the other are block siblings: their margins collapse (CSS 2.1 §8.3.1;
            // Chromium 158 carries the margin strut from one to the next, WPT CSS2
            // `block-in-inlines-in-different-spans-margin-collapse`: 40 and 30 make a 40 px gap).
            pending = line.block.map(|BlockLine { margins: [margin, bottom], through, clear, .. }| {
                let before = pending.filter(|_| clear == Clear::None).unwrap_or([0.0; 2]);
                let joined = [before[0].max(margin), before[1].min(margin)];
                top -= before[0] + before[1] + margin - (joined[0] + joined[1]);
                if through { joined } else { [bottom.max(0.0), bottom.min(0.0)] }
            });
            let mut under = 0.0f64;
            if annotated {
                let [over, after] = reader.reach(&line, forced_start, broken_in, indent);
                if lines.count == 0 {
                    lines.over = over;
                } else {
                    // What is under the line before goes into the room over this one's content, and the other way round.
                    top += if before > 0.0 { over.max(-before) } else { (over + before).max(0.0) };
                }
                before = after;
                under = after.max(0.0);
                lines.under = after;
            }
            let mut next_top = top + height + under;
            if line.clear != Clear::None
                && let Some(shape) = self.shape
            {
                next_top = shape.clearance(next_top, line.clear, false);
            }
            if line.forced || later {
                let chosen = self.limits(&line.end, false, line.forced, next_top, self.later_indent(line.forced));
                later = chosen.is_none();
                limits = chosen.unwrap_or_default().into_iter();
            }
            limit_width = limits.next().unwrap_or(f64::INFINITY);
            next = self.line_at(&line.end, line.forced, &mut next_top, self.later_indent(line.forced), limit_width);
            let room = line_width - line.width;
            let last = next.is_none() || line.forced;
            if forced_start {
                let right_to_left = self.paragraph_direction(&line.start);
                turned = right_to_left != self.rtl && self.bidi != text::UnicodeBidi::PlaintextAligned;
                sink.paragraph(right_to_left);
            }
            let align = match self.align_last.of_line(self.align, last) {
                TextAlign::Start if turned => TextAlign::End,
                TextAlign::End if turned => TextAlign::Start,
                align => align,
            };
            let ruby = matches!(self.justify, text::TextJustify::RubyBetween | text::TextJustify::RubyAround);
            // The shares of a justified line (`text::Shares`), where it takes room elsewhere than at the spaces its words
            // are parted by: counted as the line goes, then given.
            let mut shares = text::Shares::count(self.justify);
            if room > 0.0
                && room.is_finite()
                && (ruby || align == TextAlign::Justify)
                && *stretches.get_or_insert_with(|| self.justify == text::TextJustify::None || self.any_text(&|text, style| style.white_space.keeps_spaces() || style.justify == text::TextJustify::None || text::stretches(if ruby { self.justify } else { style.justify }, text)))
            {
                let line_box = LineBox { top, baseline: top + line.ascent, bottom: top + height, aligned: &line.aligned, start: left - indent };
                let mut nowhere = Nowhere;
                let mut counting = StretchedLine { source: self.source, sink: &mut nowhere, shares, fit: reader.run.fit, moved: 0.0 };
                reader.walk(&line.start, Some((&mut counting, left, 0.0, line_box)), forced_start, broken_in, indent);
                let (counted, count) = (counting.shares, counting.shares.met());
                shares = text::Shares::give(counted, room / (count + usize::from(self.justify == text::TextJustify::RubyAround)).max(1) as f64);
            }
            let stretched = shares.room();
            let (offset, share) = match align {
                _ if room <= 0.0 || !room.is_finite() => (0.0, 0.0),
                _ if stretched > 0.0 => (if self.justify == text::TextJustify::RubyAround { text::half_unit(room - stretched) } else { 0.0 }, 0.0),
                TextAlign::Justify if stretches == Some(true) => (if turned { room } else { 0.0 }, 0.0),
                TextAlign::Start => (0.0, 0.0),
                TextAlign::End => (room, 0.0),
                TextAlign::Center => (text::half_unit(room), 0.0),
                TextAlign::Justify if line.spaces > 0 => (0.0, room / line.spaces as f64),
                TextAlign::Justify => (if turned { room } else { 0.0 }, 0.0),
            };
            // (Its first line's indent is at its own start.)
            let offset = offset + left - if turned { indent } else { 0.0 };
            let baseline = top + line.ascent;
            let line_box = LineBox {
                top,
                baseline,
                bottom: top + height,
                aligned: &line.aligned,
                start: offset - indent,
            };
            let walk = |target: &mut dyn Sink| {
                reader.walk(
                    &line.start,
                    Some((target, offset, share, line_box)),
                    forced_start,
                    broken_in,
                    indent,
                );
            };
            let emit = |target: &mut dyn Sink| {
                if stretched > 0.0 {
                    walk(&mut StretchedLine { source: self.source, sink: target, shares, fit: reader.run.fit, moved: 0.0 });
                } else {
                    walk(target);
                }
            };
            // (A block's line has no text of this run: the ellipsis is in the block.)
            if !sink.takes() {
                // (Only measured.)
            } else if limit == lines.count + 1 && line.block.is_none() {
                let mut visible = EllipsizedLine {
                    source: self.source,
                    sink,
                    run: reader.run,
                    edge: left + line_width,
                    spare: room,
                    end: offset,
                    owner: None,
                    trimmed: false,
                };
                emit(&mut visible);
                visible.finish(baseline);
            } else if columned && !sink.reorders() {
                let mut line = ColumnLine { sink, room: [offset - left, left + line_width - offset - line.width - stretched], started: false, ends: Vec::new() };
                emit(&mut line);
                line.finish();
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
                lines.clear = line.clear;
            }
            if next.is_none() && !line.forced && line.width - line.hanging > line_width + text::unit() + FIT_EPSILON {
                self.places_below(&line.end, next_top, sink);
            }
            top = next_top;
            lines.count += 1;
            // The line's indent is in the room it takes (its max-content width).
            lines.widest = lines.widest.max(line.width + indent);
            indent = self.later_indent(forced_start);
        }
        lines
    }

    /// The widest piece that cannot be broken (the run's min-content width). End edges after a space count with the
    /// piece before the space, as the line they end (Edge 158: `<span style="padding-right: 30px">ab </span>cd` is as
    /// wide as "ab" and 30).
    ///
    /// The end edges after a text a line may break at the end of count with the widest of its words that start a line, not
    /// with its last one (Blink's `LineBreaker::HandleTextForFastMinContent` takes them as one item; Chromium 152, probed:
    /// `<a style="padding-right: 20px">wide words in it</a>` is as wide as "words" and 20; negative ones too).
    pub(crate) fn widest_segment(&self) -> f64 {
        let mut cursor = self.start();
        // The text whose words alone on their lines are being read, the widest, and what cloned edges add to it.
        let mut words: Option<(u32, f64, f64)> = None;
        let settle = |words: &mut Option<(u32, f64, f64)>| words.take().map_or(0.0, |(_, widest, edges)| widest + edges);
        // Whether something that ends a first line of its own style was read, and how far that line goes.
        let (mut left, mut tally) = (false, Tally::default());
        let mut widest = 0.0f64;
        // The last piece's width, while only white space came after it.
        let mut last: Option<f64> = None;
        let mut spaced = false;
        // The text the first white space after it is of.
        let mut space_of = u32::MAX;
        // Kept spaces that offer no break (`white-space: pre`) before what comes next.
        let mut lead = 0.0;
        // What the boxes that have their edges on each line add to a piece alone on one, which goes from there to there.
        let cloning = self.source.clones();
        let ends = |at: &Cursor<'s, S>| if cloning { self.cloned_at(at, false).iter().map(|cloned| cloned.end).sum() } else { 0.0f64 };
        let starts = |at: &Cursor<'s, S>| if cloning { self.cloned_at(at, true).iter().map(|cloned| cloned.start).sum() } else { 0.0f64 };
        // The first piece starts the first line, `text-indent` in.
        let mut indent = self.indent;
        loop {
            if left && cursor.first {
                cursor = self.after_first_line(tally);
            }
            let mark = cursor.mark();
            let Some(piece) = cursor.next() else { return widest.max(settle(&mut words)) };
            if cursor.first && !matches!(piece, Piece::Word { .. } | Piece::Atomic { .. } | Piece::Open { .. } | Piece::Close { .. }) {
                tally.count(&piece);
            }
            match piece {
                // Most pieces: a word, and white space its line may break at after it. It counts as below, without the copies
                // of the cursor that takes.
                Piece::Word { node, text, width: word, .. }
                    if !(cursor.first || cloning) && indent == 0.0 && lead == 0.0 && cursor.alone(node, text) && !cursor.breaks_anywhere() =>
                {
                    if words.is_some_and(|(of, ..)| of != node) {
                        widest = widest.max(settle(&mut words));
                    }
                    let mut snap = Snap::NONE;
                    let width = snap.before(Some(node), word) + word + snap.gap();
                    words = Some((node, words.map_or(width, |(_, wide, _)| wide.max(width)), 0.0));
                    (last, spaced, left) = (Some(width), false, true);
                }
                Piece::Word { .. } | Piece::Atomic { .. } | Piece::Open { .. } | Piece::Close { .. } => {
                    cursor.unread(piece, mark);
                    let mut from = cursor;
                    let mut ended = None;
                    if let Some(last) = last {
                        let (closes, edges, _, after) = self.line_end(&from, spaced, true);
                        if closes > 0 {
                            let last = match words.take() {
                                Some((node, widest, _)) if node == space_of => widest,
                                Some((_, wide, cloned)) => {
                                    widest = widest.max(wide + cloned);
                                    last
                                }
                                None => last,
                            };
                            widest = widest.max(last + edges + ends(&after));
                            ended = Some(last + edges);
                            if from.first {
                                self.tally(&from, after.given, &mut tally);
                            }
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
                    if from.first {
                        self.tally(&from, segment.after.given, &mut tally);
                    }
                    let before = std::mem::take(&mut indent) + std::mem::take(&mut lead);
                    let alone = if before == 0.0 { self.text_alone(&from, segment.pieces) } else { None };
                    let mut width = segment.width + segment.snap.gap() + before;
                    // (A line no wider than it breaks at its soft hyphen, whatever follows.)
                    if let Some(node) = segment.soft {
                        width += self.hyphen_at(node, &segment.after, width, width);
                    }
                    width += starts(&from);
                    let cloned = ends(&segment.after);
                    if words.is_some_and(|(node, ..)| alone.is_none_or(|(of, _)| of != node)) {
                        widest = widest.max(settle(&mut words));
                    }
                    match alone {
                        Some((node, 0.0)) => words = Some((node, words.map_or(width, |(_, wide, _)| wide.max(width)), cloned)),
                        Some((_, edges)) => {
                            // (A line does not break at the end of a text that white space comes after.)
                            let joined = matches!(segment.after.clone().next(), Some(Piece::Space { .. }));
                            let wide = match words {
                                Some((_, wide, _)) if !joined => {
                                    words = None;
                                    wide.max(width - edges)
                                }
                                _ => width - edges,
                            };
                            widest = widest.max(settle(&mut words)).max(wide + edges + cloned);
                        }
                        None => widest = widest.max(width + cloned),
                    }
                    last = if segment.pieces == 0 {
                        ended
                    } else {
                        Some(width)
                    };
                    left |= segment.content;
                    cursor = segment.after;
                }
                Piece::Space { node, width, breaks: false, kept: true, tabs } => {
                    lead += if tabs.is_empty() { width } else { self.tabs_width(node, tabs, lead) };
                    widest = widest.max(lead);
                }
                Piece::Space { node, .. } => {
                    if !spaced {
                        space_of = node;
                    }
                    spaced = true;
                }
                Piece::Opportunity { .. } => {}
                // A block in an inline box is a line by itself, no narrower than its own min-content width (Hacker News'
                // icon, `<a><img style="display: block">` in a cell 18 wide, lost its border).
                Piece::Block { width, .. } => {
                    widest = widest.max(width).max(settle(&mut words));
                    (last, lead, left) = (None, 0.0, true);
                }
                _ => {
                    widest = widest.max(settle(&mut words));
                    (last, lead, left) = (None, 0.0, true);
                }
            }
        }
    }

    /// The text the words of the segment of `pieces` from `from` are of, when nothing that takes room is before them, and the
    /// end edges after them.
    fn text_alone(&self, from: &Cursor<'s, S>, pieces: usize) -> Option<(u32, f64)> {
        let mut next = from.clone();
        let mut found: Option<(u32, f64)> = None;
        for _ in 0..pieces {
            match next.next()? {
                Piece::Word { node, .. } => match found {
                    None => found = Some((node, 0.0)),
                    Some((text, 0.0)) if text == node => {}
                    _ => return None,
                },
                Piece::Open { width: 0.0, .. } => {}
                Piece::Close { width, .. } => match &mut found {
                    Some((_, edges)) => *edges += width,
                    None if width == 0.0 => {}
                    None => return None,
                },
                _ => return None,
            }
        }
        found
    }
}

#[cfg(test)]
mod tests;

