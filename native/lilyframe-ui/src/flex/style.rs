//! Resolved style input of the flexbox engine: the Rust mirror of `LilyFrame.Layout.LayoutStyle` and its value
//! types. No cascade: every value is already computed. Defaults match a CSS flex container in horizontal LTR.

/// A CSS length. Percentages use 0–100, not 0–1. The default is `Auto`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Length {
    #[default]
    Auto,
    Points(f64),
    Percent(f64),
    /// The intrinsic size keywords (CSS Sizing 3 §3.2), for sizes, their limits and the flex basis only: the box's
    /// min-content or max-content size, its fit-content size within the room it has, or that room (`stretch`, CSS
    /// Sizing 4; `-webkit-fill-available`). In the block axis, all but `stretch` behave as `auto`, as in Chromium, but
    /// as a minimum or maximum height: there they are the block size the box's content gives it (Edge 158).
    MinContent,
    MaxContent,
    FitContent,
    Stretch,
    /// `calc()` of a length and a percentage (CSS Values 4 §10.1, document ABI 41), as Chromium keeps it
    /// (`PixelsAndPercent`, both floats): `px` plus `percent` (0–100) of the same reference as [`Length::Percent`];
    /// below 0 it is 0 for a property that takes no negative value (`nonnegative`: sizes, gaps, padding), as
    /// `CalculationValue::Evaluate` clamps it.
    Calc { px: f32, percent: f32, nonnegative: bool },
    /// `min()`, `max()` or `clamp()` of a percentage and lengths (document ABI 51), all floats as Chromium evaluates
    /// them: what [`Bound`] makes of `px` plus `percent` (0–100) of the reference and `limit`, below 0 as `Calc`.
    Bounded { bound: Bound, px: f32, percent: f32, limit: f32, nonnegative: bool },
    /// `calc-size()` (CSS Values 5 §10.4, document ABI 52), for sizes and their limits only: a size keyword, `basis`,
    /// and what is made of the size it gives (`Length::calculated`). Its floats are `times` of that size, `px` and
    /// `percent` (0–100 of the containing block's), or the second bound of a `min()` or a `max()`, in pixels.
    CalcSize { basis: SizeBasis, bound: SizeBound, times: f32, px: f32, percent: f32 },
}

// (A style holds dozens of them.)
const _: () = assert!(std::mem::size_of::<Length>() == 16);

/// The size keyword of a [`Length::CalcSize`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SizeBasis {
    Auto,
    MinContent,
    MaxContent,
    FitContent,
    Stretch,
}

/// What a [`Length::CalcSize`] makes of its basis's size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SizeBound {
    /// `size * times + px + percent`.
    None,
    /// `min(size * times + px, percent px)`.
    Min,
    /// `max(size * times + px, percent px)`.
    Max,
}

/// How a [`Length::Bounded`] is bounded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bound {
    /// `min(px + percent, limit)`.
    Min,
    /// `max(px + percent, limit)`.
    Max,
    /// `clamp(px, percent, limit)`: the least, `px`, wins over the most (CSS Values 4 §10.3).
    Clamp,
}

/// `Pixels() + Percent() / 100 * max_value` in floats; None for a percentage of nothing.
fn pixels_and_percent(px: f32, percent: f32, reference: Option<f64>) -> Option<f32> {
    if percent == 0.0 {
        return Some(px);
    }
    Some(px + percent / 100.0 * reference? as f32)
}

impl Length {
    pub const ZERO: Length = Length::Points(0.0);

    /// Whether it refers to its reference (a percentage, or a math function with one): indefinite without it.
    pub(crate) fn has_percent(self) -> bool {
        match self {
            Length::Percent(_) => true,
            Length::Calc { percent, .. } | Length::Bounded { percent, .. } => percent != 0.0,
            Length::CalcSize { bound: SizeBound::None, percent, .. } => percent != 0.0,
            _ => false,
        }
    }

    /// The same length for a property that takes no negative value.
    pub(crate) fn non_negative(self) -> Length {
        match self {
            Length::Calc { px, percent, .. } => Length::Calc { px, percent, nonnegative: true },
            Length::Bounded { bound, px, percent, limit, .. } => {
                Length::Bounded { bound, px, percent, limit, nonnegative: true }
            }
            other => other,
        }
    }

    pub fn is_auto(self) -> bool {
        matches!(self, Length::Auto)
    }

    /// One of the intrinsic size keywords, or a `calc-size()` of one.
    pub fn is_keyword(self) -> bool {
        matches!(
            self,
            Length::MinContent | Length::MaxContent | Length::FitContent | Length::Stretch | Length::CalcSize { .. }
        )
    }

    /// A size its box's content gives: `min-content`, `max-content`, `fit-content`, or a `calc-size()` of a keyword.
    pub(crate) fn of_content(self) -> bool {
        matches!(self, Length::MinContent | Length::MaxContent | Length::FitContent | Length::CalcSize { .. })
    }

    /// The size keyword a `calc-size()` is of; None for any other length.
    pub(crate) fn basis(self) -> Option<Length> {
        let Length::CalcSize { basis, .. } = self else { return None };
        Some(match basis {
            SizeBasis::Auto => Length::Auto,
            SizeBasis::MinContent => Length::MinContent,
            SizeBasis::MaxContent => Length::MaxContent,
            SizeBasis::FitContent => Length::FitContent,
            SizeBasis::Stretch => Length::Stretch,
        })
    }

    /// What a `calc-size()` makes of `size`, its keyword's, never below 0 (a percentage of an unknown `reference` is 0);
    /// `size` itself for any other length.
    pub(crate) fn calculated(self, size: f64, reference: Option<f64>) -> f64 {
        let Length::CalcSize { bound, times, px, percent, .. } = self else { return size };
        let (size, percent) = (size * f64::from(times) + f64::from(px), f64::from(percent));
        layout_unit(match bound {
            SizeBound::None => size + percent / 100.0 * reference.unwrap_or(0.0),
            SizeBound::Min => size.min(percent),
            SizeBound::Max => size.max(percent),
        })
        .max(0.0)
    }

    /// The number carried by the length; `Auto` carries 0, as in C#. A math function carries the size of its parts (0
    /// when all are, never negative; not finite when one is not).
    pub(crate) fn value(self) -> f64 {
        match self {
            Length::Points(value) | Length::Percent(value) => value,
            Length::Calc { px, percent, .. } => f64::from(px.abs()) + f64::from(percent.abs()),
            Length::Bounded { px, percent, limit, .. } => {
                f64::from(px.abs()) + f64::from(percent.abs()) + f64::from(limit.abs())
            }
            Length::CalcSize { times, px, percent, .. } => {
                f64::from(times.abs()) + f64::from(px.abs()) + f64::from(percent.abs())
            }
            _ => 0.0,
        }
    }

    /// A gap: its points, or its percentage of `reference`; without one, a percentage is 0 and a `calc()` its length, as
    /// Chromium resolves a gap against an indefinite size (Edge 158, WPT css-grid `grid-gutters-009`: an inline grid of
    /// auto size, `gap: calc(20px + 5%)`, keeps gaps of 20).
    pub(crate) fn resolve_gap(self, reference: Option<f64>) -> f64 {
        self.resolve(reference).or_else(|| self.resolve(Some(0.0))).unwrap_or(0.0)
    }

    /// Its points, or its percentage of `reference`, in Chromium's layout unit ([`layout_unit`]): the percentage
    /// taken in floats, as `MinimumValueForLength` does (Edge 158 makes 33.3333 % of 300 99.984375).
    pub(crate) fn resolve(self, reference: Option<f64>) -> Option<f64> {
        match self {
            Length::Points(value) => Some(layout_unit(value)),
            Length::Percent(value) => reference
                .map(|reference| percent_unit(reference, value)),
            // Clamped at 0 for a non-negative property.
            Length::Calc { px, percent, nonnegative } => {
                let value = pixels_and_percent(px, percent, reference)?;
                Some(layout_unit(f64::from(if nonnegative { value.max(0.0) } else { value })))
            }
            Length::Bounded { bound, px, percent, limit, nonnegative } => {
                let value = match bound {
                    Bound::Min => pixels_and_percent(px, percent, reference)?.min(limit),
                    Bound::Max => pixels_and_percent(px, percent, reference)?.max(limit),
                    Bound::Clamp => pixels_and_percent(0.0, percent, reference)?.min(limit).max(px),
                };
                Some(layout_unit(f64::from(if nonnegative { value.max(0.0) } else { value })))
            }
            // Auto, or a keyword the layout sizes itself.
            _ => None,
        }
    }

    /// What the percentage of this minimum size is of: beside lengths, in a `calc()`, `min()`, `max()` or `clamp()`, it is
    /// 0 where the containing block's size is not known, and leaves the lengths (Chromium 152, WPT css-values
    /// `calc-min-height-block-1`: `min-height: calc(25px + 50%)` in a block of automatic height is 25 px).
    pub(crate) fn minimum_reference(self, reference: Option<f64>) -> Option<f64> {
        reference.or(matches!(self, Length::Calc { .. } | Length::Bounded { .. }).then_some(0.0))
    }
}

/// The largest value of Chromium's layout unit ((2^31 - 1) / 64 px, `LayoutUnit::Max`), where its arithmetic stops:
/// what the core clamps the lengths Chromium's saturation keeps within it, where they would otherwise pass the core's
/// coordinate limit and refuse the batch (WPT css-tables `multicol-table-crash`: `vertical-align: 1e16em`; CSS2
/// floats `line-pushed-by-floats-crash`: 65 535 columns 65 536 px apart; Edge 158 lays both out).
pub(crate) const LAYOUT_UNIT_MAX: f64 = 33_554_431.984375;

/// `value` in Chromium's layout unit: taken as a float and truncated to 1/64 px, toward zero (`LayoutUnit(float)`;
/// Edge 158 lays out `width: 33.999px` 33.984375 wide). Past that unit's range (2^25 px), and when it is not finite,
/// it stays as it is: the core's coordinate limit is wider and refuses what is too far.
pub(crate) fn layout_unit(value: f64) -> f64 {
    // (Most margins, paddings and borders.)
    if value == 0.0 {
        return value;
    }
    let screen = crate::text::screen();
    unit_of(value * screen) / screen
}

/// `layout_unit` of a length in the screen's pixels, as Chromium has them (a zoomed page laid out in them).
fn unit_of(value: f64) -> f64 {
    const RANGE: f64 = 33_554_432.0;
    if value.is_finite() && value.abs() < RANGE {
        f64::from((value as f32 * 64.0).trunc()) / 64.0
    } else {
        value
    }
}

/// `percent` of `reference` in Chromium's layout unit, taken in floats of the screen's pixels.
pub(crate) fn percent_unit(reference: f64, percent: f64) -> f64 {
    let screen = crate::text::screen();
    unit_of(f64::from((reference * screen) as f32 * percent as f32 / 100.0)) / screen
}

/// A length in 64ths of the screen's pixels, the page zoomed as it is: what Chromium counts in (`LayoutUnit`). A whole
/// number of them comes back whole, though a CSS pixel is no whole number of the screen's: 7.997159 px at 110 % is 563 of
/// them, not 562.99999.
pub(crate) fn in_units(value: f64) -> f64 {
    let screen = crate::text::screen();
    let units = value * screen * 64.0;
    if screen == 1.0 {
        return units;
    }
    let whole = units.round();
    if (units - whole).abs() < 1e-4 { whole } else { units }
}

/// The length of so many 64ths (`in_units`).
pub(crate) fn of_units(units: f64) -> f64 {
    units / 64.0 / crate::text::screen()
}

/// Physical edges in points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Edges {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

impl Edges {
    pub const fn all(value: f64) -> Edges {
        Edges {
            left: value,
            top: value,
            right: value,
            bottom: value,
        }
    }

    pub fn horizontal(&self) -> f64 {
        self.left + self.right
    }

    pub fn vertical(&self) -> f64 {
        self.top + self.bottom
    }
}

/// Physical edge lengths. Percentage padding and margins refer to the containing block's width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EdgeLengths {
    pub left: Length,
    pub top: Length,
    pub right: Length,
    pub bottom: Length,
}

impl EdgeLengths {
    pub const ZERO: EdgeLengths = EdgeLengths::all(Length::ZERO);
    pub const AUTO: EdgeLengths = EdgeLengths::all(Length::Auto);

    pub const fn all(value: Length) -> EdgeLengths {
        EdgeLengths {
            left: value,
            top: value,
            right: value,
            bottom: value,
        }
    }

    /// Margins, padding or borders: each edge's points, or its percentage of `width`; without a width, a percentage is 0
    /// and a `calc()` its length, as Chromium resolves them against 0 (`MinimumValueForLength`; Edge 158, WPT css-sizing
    /// `calc-margins-*`: `margin-left: calc(10% + 100px)` adds 100 to a min-content width).
    #[inline]
    pub(crate) fn resolve(&self, width: Option<f64>) -> Edges {
        // (Most boxes have none.)
        if self.are_zero() { Edges::default() } else { self.resolve_each(width) }
    }

    /// Whether each edge is a length of 0.
    #[inline]
    fn are_zero(&self) -> bool {
        let zero = |length: &Length| matches!(length, Length::Points(value) if *value == 0.0);
        zero(&self.left) && zero(&self.top) && zero(&self.right) && zero(&self.bottom)
    }

    #[inline(never)]
    fn resolve_each(&self, width: Option<f64>) -> Edges {
        let edge = |length: Length| length.resolve(width).or_else(|| length.resolve(Some(0.0))).unwrap_or(0.0);
        Edges {
            left: edge(self.left),
            top: edge(self.top),
            right: edge(self.right),
            bottom: edge(self.bottom),
        }
    }

    /// Insets: each edge's points, or its percentage of `reference`; without one, a percentage or a `calc()` with one
    /// is 0 (none).
    pub(crate) fn resolve_insets(&self, reference: Option<f64>) -> Edges {
        Edges {
            left: self.left.resolve(reference).unwrap_or(0.0),
            top: self.top.resolve(reference).unwrap_or(0.0),
            right: self.right.resolve(reference).unwrap_or(0.0),
            bottom: self.bottom.resolve(reference).unwrap_or(0.0),
        }
    }

    pub(crate) fn lengths(&self) -> [Length; 4] {
        [self.left, self.top, self.right, self.bottom]
    }

    /// The same edges for a property that takes no negative value (padding).
    pub(crate) fn non_negative(self) -> EdgeLengths {
        EdgeLengths {
            left: self.left.non_negative(),
            top: self.top.non_negative(),
            right: self.right.non_negative(),
            bottom: self.bottom.non_negative(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Display {
    #[default]
    Flex,
    Block,
    None,
    /// A block container that starts a formatting context of its own (`display: flow-root`): no margin collapses
    /// through it.
    FlowRoot,
    /// CSS tables (CSS 2.1 §17): a table (`inline` makes it an `inline-table`), its row groups (header and footer
    /// groups go first and last), rows, cells, captions, columns and column groups. A cell or a caption is a block
    /// container that starts a formatting context; the others are laid out by their table (outside one, as blocks).
    Table,
    TableRowGroup,
    TableHeaderGroup,
    TableFooterGroup,
    TableRow,
    TableCell,
    TableCaption,
    TableColumn,
    TableColumnGroup,
    /// A grid container (CSS Grid 1; `inline` makes it an `inline-grid`): its items placed in rows and columns
    /// (`pass::grid`).
    Grid,
    /// `display: contents` (CSS Display 3 §2.5): no box of its own; its children are laid out, set in lines and
    /// painted in its place, as its parent's. The retained document keeps it in the tree (events, accessibility) and
    /// gives it an empty box; a layout source never shows it to the pass, which lays a root that is one out as a
    /// block.
    Contents,
    /// `display: math` (MathML Core §3.1, document ABI 42): a MathML box laid out by its [`MathStyle`] (a row when it
    /// has none). `inline` makes it `inline math`; inside a MathML box its children are laid out by it, whatever
    /// their outer display. It starts a formatting context of its own.
    Math,
}

/// How many parameters a [`MathStyle`] carries.
pub const MATH_PARAMS: usize = 14;

/// Which MathML Core layout lays a [`Display::Math`] box out (MathML Core §3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MathKind {
    /// `mrow` and the elements laid out as one (`math`, `mstyle`, `merror`, `mphantom`, `semantics`): its
    /// children side by side on one baseline.
    #[default]
    Row,
    /// A token (`mi`, `mn`, `mo`, `mtext`, `ms`): its text, its box its ink's.
    Token,
    Fraction,
    Sub,
    Sup,
    SubSup,
    Under,
    Over,
    UnderOver,
    Sqrt,
    Root,
    /// `mspace`: an empty box of a given width, height and depth.
    Space,
    /// `mpadded`: a row in a box of given sizes.
    Padded,
    /// `mtable`: an inline table (laid out as one) whose middle is on the math axis.
    Table,
    /// A rule its parent sizes and places: a fraction's bar, a radical's overbar.
    Bar,
    /// A radical's sign: a token its parent places.
    Surd,
}

/// [`MathStyle::flags`] bits.
/// A multi-column container's columns, and a box's place among them (CSS Multi-column Layout 1, document ABI 44): what
/// a host sends in an operation's `lf_ui_multicol`. A box is a multi-column container when its count or its width is
/// set ([`Multicol::is_container`]); its children's [`multicol_flags`] say how they break between columns.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Multicol {
    /// `column-count`: 0 is `auto`.
    pub count: u32,
    /// `column-width` in points: 0 is `auto`.
    pub width: f64,
    /// [`multicol_flags`] bits.
    pub flags: u32,
    /// `column-rule-width` in points (0: no rule), its colour (straight RGBA) and its style (a [`column_rule`] value,
    /// drawn by the host).
    pub rule_width: f64,
    pub rule_rgba: u32,
    pub rule_style: u32,
    /// `column-height` in points (document ABI 50): 0 is `auto`. Decoded and kept; no layout reads it yet.
    pub height: f64,
}

/// CSS `scrollbar-gutter` (CSS Overflow 3 §6.2): room kept for a scrollbar that is not there; on both edges too.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScrollbarGutter {
    pub stable: bool,
    pub both_edges: bool,
    /// Its vertical bar is on its right even where its lines run right to left: a window's, as Chromium's
    /// (`LayoutView::ShouldPlaceBlockDirectionScrollbarOnLogicalLeft`).
    pub on_right: bool,
}

/// CSS `overflow-clip-margin` (CSS Overflow 4 §3.2): how far past its box a box clipped on both axes still draws;
/// the length in 64ths of a pixel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OverflowClipMargin {
    pub edge: ClipMarginEdge,
    pub length_64ths: u16,
}

/// The box `overflow-clip-margin` is measured from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ClipMarginEdge {
    #[default]
    PaddingBox,
    ContentBox,
    BorderBox,
}

/// CSS `column-wrap` (document ABI 50), from [`multicol_flags::WRAP_NOWRAP`] and [`multicol_flags::WRAP_WRAP`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnWrap {
    Auto,
    NoWrap,
    Wrap,
}

impl Multicol {
    /// The most columns a container asks for (`column-count`); more is a malformed record.
    pub const MAX_COUNT: u32 = 65_535;

    /// A multi-column container: `column-count`, `column-width` or `column-height` is not `auto` (Chromium 152: a
    /// box with a column height alone is one, in one column; WPT css-multicol `column-height-012`).
    pub fn is_container(&self) -> bool {
        self.count > 0 || self.width > 0.0 || self.height > 0.0
    }

    /// Its edges are on each of its fragments (`box-decoration-break: clone`).
    pub fn clones(&self) -> bool {
        self.flags & multicol_flags::DECORATION_CLONE != 0
    }

    /// Its columns are filled one after the other (`column-fill: auto`), not balanced.
    pub fn fills_sequentially(&self) -> bool {
        self.flags & multicol_flags::FILL_AUTO != 0
    }

    /// A rule is drawn between its columns: a positive width and a visible style.
    pub fn has_rule(&self) -> bool {
        self.rule_width > 0.0 && self.rule_style > column_rule::HIDDEN
    }

    /// What the core accepts, from the C ABI or its Rust API alike (audit of 2026-11-25, A3 and A4): at most
    /// [`Multicol::MAX_COUNT`] columns, known flags and rule styles, widths finite, not negative and within the
    /// core's coordinate limit.
    pub fn is_valid(&self) -> bool {
        let size = |value: f64| (0.0..=crate::layout::MAX_COORDINATE).contains(&value);
        self.count <= Self::MAX_COUNT
            && self.flags & !multicol_flags::ALL == 0
            && self.rule_style <= column_rule::LAST
            && size(self.width)
            && size(self.rule_width)
            && size(self.height)
            && self.flags & multicol_flags::WRAP != multicol_flags::WRAP
    }

    /// `column-wrap`: its flag, `auto` without one.
    pub fn wrap(&self) -> ColumnWrap {
        match self.flags & multicol_flags::WRAP {
            multicol_flags::WRAP_NOWRAP => ColumnWrap::NoWrap,
            multicol_flags::WRAP_WRAP => ColumnWrap::Wrap,
            _ => ColumnWrap::Auto,
        }
    }
}

/// [`Multicol::flags`] bits (`LF_UI_MULTICOL_*`).
pub mod multicol_flags {
    /// The container's `column-fill: auto` (else `balance`).
    pub const FILL_AUTO: u32 = 1 << 0;
    /// A child's `column-span: all`.
    pub const SPAN_ALL: u32 = 1 << 1;
    /// A child's `break-inside: avoid` or `avoid-column`.
    pub const AVOID_BREAK_INSIDE: u32 = 1 << 2;
    /// A child's `break-before: column` (or `page`, `always`), and its `break-after`.
    pub const BREAK_BEFORE: u32 = 1 << 3;
    pub const BREAK_AFTER: u32 = 1 << 4;
    /// The container's `column-wrap` (document ABI 49): `nowrap` or `wrap`, neither for `auto`; both is malformed.
    pub const WRAP_NOWRAP: u32 = 1 << 5;
    pub const WRAP_WRAP: u32 = 1 << 6;
    pub const WRAP: u32 = WRAP_NOWRAP | WRAP_WRAP;
    /// A child's `break-before` and `break-after: avoid` (or `avoid-column`; document ABI 50): a break there is
    /// taken only when no better one fits (Blink 158: `JoinFragmentainerBreakValues`, `CalculateBreakAppealBefore`).
    /// Decoded and kept; the columns do not read them yet.
    pub const AVOID_BREAK_BEFORE: u32 = 1 << 7;
    pub const AVOID_BREAK_AFTER: u32 = 1 << 8;
    /// A box's `box-decoration-break: clone`: each of its fragments has its block-start and block-end border and
    /// padding, its background and radii (`multicol.rs`; else `slice`).
    pub const DECORATION_CLONE: u32 = 1 << 9;
    pub const ALL: u32 = FILL_AUTO
        | SPAN_ALL
        | AVOID_BREAK_INSIDE
        | BREAK_BEFORE
        | BREAK_AFTER
        | WRAP
        | AVOID_BREAK_BEFORE
        | AVOID_BREAK_AFTER
        | DECORATION_CLONE;
}

/// [`Multicol::rule_style`] values (`LF_UI_RULE_*`, CSS `column-rule-style`), in CSS's order.
pub mod column_rule {
    pub const NONE: u32 = 0;
    pub const HIDDEN: u32 = 1;
    pub const DOTTED: u32 = 2;
    pub const DASHED: u32 = 3;
    pub const SOLID: u32 = 4;
    pub const DOUBLE: u32 = 5;
    pub const GROOVE: u32 = 6;
    pub const RIDGE: u32 = 7;
    pub const INSET: u32 = 8;
    pub const OUTSET: u32 = 9;
    pub const LAST: u32 = OUTSET;
}

pub mod math_flags {
    /// A fraction of no thickness: a stack (MathML Core §3.3.2.2).
    pub const STACK: u32 = 1 << 0;
    /// A script's or a limit's base is an embellished large operator: its italic correction moves the scripts.
    pub const LARGEOP_BASE: u32 = 1 << 1;
    /// An under/over box's overscript is an accent, its underscript one.
    pub const ACCENT: u32 = 1 << 2;
    pub const ACCENT_UNDER: u32 = 1 << 3;
    /// An under/over box's underscript and overscript are limits (a large or stretchy base): their shift is the
    /// larger of a minimum shift and a gap past the script's ink; else they are bars, a gap from the base.
    pub const UNDER_LIMIT: u32 = 1 << 4;
    pub const OVER_LIMIT: u32 = 1 << 5;
    /// A token (or an overscript) has a top accent attachment (else half its width).
    pub const TOP_ACCENT: u32 = 1 << 6;
    /// An `mpadded` keeps its content's width, height or depth.
    pub const AUTO_WIDTH: u32 = 1 << 7;
    pub const AUTO_HEIGHT: u32 = 1 << 8;
    pub const AUTO_DEPTH: u32 = 1 << 9;
    /// A block `math`: its content centred in its box.
    pub const CENTER: u32 = 1 << 10;
    pub const ALL: u32 = (1 << 11) - 1;
}

/// A MathML box's layout (document ABI 42): its kind and its parameters, in points, which the host resolved from the
/// font's OpenType MATH table, `math-style`, `math-shift` and the operator dictionary (the layout needs no font).
///
/// - Token, Surd: ink ascent, ink descent, italic correction, top accent attachment, the least width (a stretchy
///   operator's preferred inline size: its widest variant's), how far its text is raised (a symmetric stretched
///   glyph centred on the math axis).
/// - Fraction: thickness, numerator shift (a stack's top shift), numerator gap (a stack's gap), denominator shift (a
///   stack's bottom shift), denominator gap, axis height.
/// - Sub, Sup, SubSup: subscript shift down, subscript top max, subscript baseline drop min, superscript shift up,
///   superscript bottom min, superscript baseline drop max, sub/superscript gap min, superscript bottom max with
///   subscript, space after script, the base's italic correction.
/// - Under, Over, UnderOver: underscript shift min, gap, extra descender; overscript shift min, gap, extra ascender;
///   accent base height; the base's italic correction; the overscript's top accent attachment.
/// - Sqrt, Root: vertical gap, rule thickness, extra ascender, kern before degree, kern after degree, degree bottom
///   raise (a fraction).
/// - Space: width, height, depth. Padded: width, height, depth, lspace, voffset. Table: axis height.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MathStyle {
    pub kind: MathKind,
    pub flags: u32,
    pub params: [f32; MATH_PARAMS],
}

impl Display {
    /// Laid out as a block container: `block`, `flow-root`, a table cell or caption (their content).
    pub fn is_block(self) -> bool {
        matches!(
            self,
            Display::Block | Display::FlowRoot | Display::TableCell | Display::TableCaption
        )
    }

    /// A part of a table that only its table lays out: a row group, a row, a column or a column group.
    pub fn is_table_part(self) -> bool {
        matches!(
            self,
            Display::TableRowGroup
                | Display::TableHeaderGroup
                | Display::TableFooterGroup
                | Display::TableRow
                | Display::TableColumn
                | Display::TableColumnGroup
        )
    }
}

/// A table's and its parts' own properties (CSS 2.1 §17).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TableStyle {
    /// `table-layout: fixed` (else `auto`).
    pub fixed: bool,
    /// `border-collapse: collapse` (else `separate`).
    pub collapse: bool,
    /// `border-spacing`, across and down, finite and nonnegative.
    pub spacing_x: f64,
    pub spacing_y: f64,
    /// `caption-side: bottom` (else `top`), on a caption.
    pub caption_bottom: bool,
    /// `visibility: collapse` on a row, a row group, a column or a column group: its track takes no room and its
    /// cells are not drawn (CSS 2 §17.5.5). The table layout makes such a column 0 wide and such a row 0 high
    /// (`pass/table.rs`).
    pub track_collapsed: bool,
    /// `border-style: hidden` on each side (bit 0 top, 1 right, 2 bottom, 3 left), which wins every conflict of
    /// collapsed borders and draws nothing (CSS 2 §17.6.2.1; document ABI 50): the edges it is on are 0 wide
    /// (`pass/table.rs`).
    pub hidden_borders: u8,
    /// A cell's `colspan` (a column's or a column group's `span`) and `rowspan`; 0 is 1.
    pub column_span: u32,
    pub row_span: u32,
}

/// A grid container's `grid-auto-flow` and a grid item's placement (CSS Grid 1 §7.7, §8.3). Its track lists,
/// template areas and line names are strings its source holds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GridStyle {
    /// `grid-auto-flow`: `column` (else `row`), and `dense`.
    pub flow_column: bool,
    pub dense: bool,
    /// `grid-row-start` and `-end`, `grid-column-start` and `-end`.
    pub row_start: GridLine,
    pub row_end: GridLine,
    pub column_start: GridLine,
    pub column_end: GridLine,
}

impl GridStyle {
    pub const DEFAULT: GridStyle = GridStyle {
        flow_column: false,
        dense: false,
        row_start: GridLine::Auto,
        row_end: GridLine::Auto,
        column_start: GridLine::Auto,
        column_end: GridLine::Auto,
    };
}

/// One end of a grid item's placement on an axis (CSS Grid 1 §8.3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GridLine {
    #[default]
    Auto,
    /// A line: its number, from 1 (negative from the end, never 0); with a name (`named`), the number-th line so
    /// named (0: the name alone, CSS's `<custom-ident>`).
    Line { number: i32, named: bool },
    /// A span of `count` tracks (at least 1); with a name, up to the count-th line so named (0 is 1).
    Span { count: u32, named: bool },
}

/// `justify-self` / `justify-items` of a block-level box in block layout (CSS Box Alignment 3 §6.1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Justify {
    /// For `justify-self`, the parent's `justify-items`; for `justify-items`, `normal`.
    #[default]
    Auto,
    /// Fill the line (a block-level box's auto width stretches).
    Normal,
    Stretch,
    /// At the line's start, end or center, an auto width taking its content's width.
    Start,
    End,
    Center,
    /// `baseline` and `last baseline`: in a grid, the items of a column line their border boxes' left edges up (a
    /// box parallel to its grid has no other baseline in that axis), as Edge 158, the group at the column's start or
    /// end; in block layout, as `Start`.
    Baseline,
    LastBaseline,
}

/// A `Justify` value and its overflow alignment: `safe` falls back to the start when the box is wider than its
/// line; otherwise (`unsafe`, the default in block layout) it overflows both ways as aligned.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct JustifyAlign {
    pub value: Justify,
    pub safe: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FlexDirection {
    #[default]
    Row,
    RowReverse,
    Column,
    ColumnReverse,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FlexWrap {
    #[default]
    NoWrap,
    Wrap,
    WrapReverse,
    /// `flex-wrap: balance` (CSS Flexbox 2): as many lines as `wrap` makes, the items shared among them so that what
    /// they leave is as even as it can be.
    Balance,
    /// `flex-wrap: wrap-reverse balance`: those lines stacked against the cross direction.
    BalanceReverse,
}

impl FlexWrap {
    /// Whether the lines stack against the cross direction.
    pub fn is_reverse(self) -> bool {
        matches!(self, FlexWrap::WrapReverse | FlexWrap::BalanceReverse)
    }

    /// Whether the items are shared among the lines so that they are even.
    pub fn balances(self) -> bool {
        matches!(self, FlexWrap::Balance | FlexWrap::BalanceReverse)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum JustifyContent {
    #[default]
    FlexStart,
    FlexEnd,
    Center,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
    /// `stretch`: a grid's auto tracks share the free room (its `normal`); in a flex container, as `FlexStart`.
    Stretch,
    /// `baseline` and `last baseline` (CSS Align 3 §5.3, lot 48): decoded and kept; until a layout shares the
    /// baselines, their fallback alignments, the start and the end.
    Baseline,
    LastBaseline,
}

/// `align-items` / `align-self`. `Auto` is only meaningful for `align-self`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Auto,
    FlexStart,
    FlexEnd,
    Center,
    Stretch,
    Baseline,
    /// `normal`: as `stretch` in a flex line; in a grid area, as `stretch` for a box without a ratio, else as
    /// `start` (an explicit `stretch` stretches a box with a ratio too).
    Normal,
    /// `last baseline`: on its line's (row's) shared last baseline, the group at the end; in a column, at the end.
    LastBaseline,
}

impl Align {
    /// Stretched in a flex line.
    pub(crate) fn stretches(self) -> bool {
        matches!(self, Align::Stretch | Align::Normal)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignContent {
    FlexStart,
    FlexEnd,
    Center,
    Stretch,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
    /// `baseline` and `last baseline` (CSS Align 3 §5.3, lot 48): decoded and kept; until a layout shares the
    /// baselines, their fallback alignments, the start and the end.
    Baseline,
    LastBaseline,
}

/// CSS `initial-letter` (CSS Inline 3 §7; Blink 158: `StyleInitialLetter`, core/style/style_initial_letter.cc): a
/// drop cap `size` lines tall (in 64ths of a line, from 64: one line) whose baseline is on the line number `size`,
/// the text beside it starting `size - sink` lines lower (`sink` from 1: `drop` is the whole lines of `size`,
/// `raise` is 1). It is laid out on a float before its container's first line, whose font and top margin the host
/// gives for that size and sink (document ABI 52); the layout lowers the line, and indents both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InitialLetter {
    pub size_64ths: u16,
    pub sink: u8,
}

/// CSS `float` (CSS 2.1 §9.5): a child of a block container out of the flow, at its left or right, the line boxes
/// beside it shortened. Ignored on a flex or grid item and on an absolute or fixed box.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Float {
    #[default]
    None,
    Left,
    Right,
}

/// CSS `direction` (CSS Writing Modes 3 §2.1): the way lines run, its inline base direction; `rtl` lays a box's
/// content out from the right (from the bottom in a vertical writing mode, `pass::frame`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Direction {
    #[default]
    Ltr,
    Rtl,
}

/// CSS `writing-mode` (CSS Writing Modes 3 §3.1): the axis lines run along (inline) and the way they stack (block).
/// A box lays its content out in its own writing mode; one whose writing mode is not its parent's is a formatting
/// context of its own (`pass::frame`). The `sideways` values lay out as the `vertical` ones (they only turn
/// glyphs), but for `sideways-lr`, whose lines run bottom to top.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WritingMode {
    #[default]
    HorizontalTb,
    /// Lines run top to bottom and stack right to left.
    VerticalRl,
    /// Lines run top to bottom and stack left to right.
    VerticalLr,
    /// As `vertical-rl`.
    SidewaysRl,
    /// Lines run bottom to top and stack left to right.
    SidewaysLr,
}

impl WritingMode {
    /// Lines run vertically: the inline axis is the physical vertical one.
    pub fn is_vertical(self) -> bool {
        self != WritingMode::HorizontalTb
    }
}

/// CSS `clear` (CSS 2.1 §9.5.2): the floats of its block formatting context a block-level box or a float goes below.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Clear {
    #[default]
    None,
    Left,
    Right,
    Both,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Position {
    /// In flow, offset by its insets; a containing block for absolute descendants.
    #[default]
    Relative,
    /// Out of flow, placed in its containing block's padding box (the nearest positioned ancestor's, or the root's).
    Absolute,
    /// In flow, insets ignored; not a containing block: absolute descendants belong to an ancestor.
    Static,
    /// Out of flow, placed in the root's padding box (the viewport's) whatever its ancestors (CSS 2 §9.6.1), and
    /// a stacking context; drawn where it is laid out whatever its ancestors scroll, clipped by none of them but the
    /// root.
    Fixed,
    /// In flow, insets not offsets but how close to its scrollport's edges it stays (CSS Positioned Layout 3 §3.4); a
    /// containing block for absolute descendants.
    Sticky,
}

impl Position {
    /// Out of flow: absolutely positioned or fixed.
    pub const fn out_of_flow(self) -> bool {
        matches!(self, Position::Absolute | Position::Fixed)
    }
}

impl Style {
    /// Whether a scroll container's vertical scrollbar is on its left: one whose lines run right to left across the page;
    /// a vertical writing mode's is on the right whatever its direction (Edge 159, probed on Windows), and so is a
    /// window's (`ScrollbarGutter::on_right`).
    pub(crate) fn bar_on_left(&self) -> bool {
        self.text_direction == Direction::Rtl && !self.writing_mode.is_vertical() && !self.scrollbar_gutter.on_right
    }

    /// `overflow-y`: its own value, else `overflow-x`'s.
    pub fn overflow_y(&self) -> Overflow {
        self.overflow_y.unwrap_or(self.overflow)
    }

    /// `own`, its block axis's overflow, as its baseline in a line reads it (`InlineBaseline::baseline`): an inline-flex,
    /// inline-grid, inline-table or inline math box keeps its own baseline whatever its overflow (Blink's block layout
    /// alone takes the margin edge for a scroll container).
    pub(crate) fn baseline_overflow(&self, own: Overflow) -> Overflow {
        match self.display {
            Display::Flex | Display::Grid | Display::Table | Display::Math => Overflow::Visible,
            // (Nor does a baseline the page names hide.)
            _ if self.inline_baseline.source != BaselineSource::Auto => Overflow::Visible,
            _ => own,
        }
    }

    /// Whether its own baseline in a line is its first one, not its last (`baseline-source`): by default an
    /// inline-block's is its last line's, any other box's its first.
    pub(crate) fn on_first_baseline(&self) -> bool {
        match self.inline_baseline.source {
            BaselineSource::First => true,
            BaselineSource::Last => false,
            BaselineSource::Auto => matches!(self.display, Display::Flex | Display::Table | Display::Grid | Display::Math),
        }
    }

    /// A scroll container (CSS Overflow 3 §3): either axis is `hidden`, `scroll` or `auto`. Blink's
    /// `ComputedStyle::IsScrollContainer` (core/style/computed_style.h, @158.0.8127.100).
    pub fn scroll_container(&self) -> bool {
        self.overflow.scrollable() || self.overflow_y.is_some_and(Overflow::scrollable)
    }

    /// The axes (x, y) on which the box clips what is inside it: both for a scroll container, else each axis that is
    /// not `visible` (`overflow-x: clip` beside `overflow-y: visible` clips x alone). Blink's
    /// `LayoutBox::ComputeOverflowClipAxes` (core/layout/layout_box.cc, @158.0.8127.100).
    pub fn clip_axes(&self) -> (bool, bool) {
        match self.overflow_y {
            None => {
                let clips = self.overflow != Overflow::Visible;
                (clips, clips)
            }
            Some(_) if self.scroll_container() => (true, true),
            Some(y) => (self.overflow != Overflow::Visible, y != Overflow::Visible),
        }
    }

    /// How far a relatively positioned box moves (CSS 2 §9.4.3): `left`, else minus `right`, against `width`; `top`,
    /// else minus `bottom`, against `height` (percentages of an unknown size are 0). Nothing for any other position.
    pub fn relative_offset(&self, width: Option<f64>, height: Option<f64>) -> (f64, f64) {
        if self.position != Position::Relative {
            return (0.0, 0.0);
        }
        let x = self
            .inset
            .left
            .resolve(width)
            .unwrap_or_else(|| -self.inset.right.resolve(width).unwrap_or(0.0));
        let y = self
            .inset
            .top
            .resolve(height)
            .unwrap_or_else(|| -self.inset.bottom.resolve(height).unwrap_or(0.0));
        (x, y)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Overflow {
    #[default]
    Visible,
    Hidden,
    Scroll,
    Auto,
    Clip,
}

impl Overflow {
    /// `hidden`, `scroll` or `auto`: the axis scrolls (Blink's `ComputedStyle::IsOverflowValueScrollable`).
    pub const fn scrollable(self) -> bool {
        matches!(self, Overflow::Hidden | Overflow::Scroll | Overflow::Auto)
    }
}

/// [`Style::inline_baseline`]: where an inline-level box finds its baseline in its line (CSS 2.1 §10.8.1). By default
/// its own (an inline-block's last line box's, an inline-flex's first), or its bottom margin edge when it has none or
/// its overflow is not `visible`. Blink's `ShouldIgnoreOverflowPropertyForInlineBlockBaseline` and
/// `InlineBlockBaselineEdge`, which the user agent's style sets on form controls (`html_button_element.cc`,
/// `HTMLButtonElement::AdjustStyle`, @158.0.8127.100: a `<button>` keeps its last line's baseline whatever its
/// overflow, and has its content box's bottom edge without one).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InlineBaseline {
    /// Its own baseline even when its overflow is not `visible`.
    pub ignores_overflow: bool,
    /// The edge its baseline is synthesized from when it has none (or its overflow hides it).
    pub edge: BaselineEdge,
    /// Which of its baselines it is.
    pub source: BaselineSource,
}

/// `baseline-source` (CSS Inline 3 §4.2.1): which of an inline-level box's baselines is on its line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BaselineSource {
    #[default]
    Auto,
    First,
    Last,
}

/// The bottom edge an inline-level box's baseline is synthesized from (Blink's `EInlineBlockBaselineEdge`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BaselineEdge {
    #[default]
    Margin,
    Border,
    Content,
}

impl InlineBaseline {
    /// An inline-level box's baseline from its margin box's top, as Blink's `LogicalBoxFragment::BaselineMetrics`
    /// (`logical_box_fragment.cc`, @158.0.8127.100, BSD; read and reimplemented): `own` (from its border box's top)
    /// unless it has none or `overflow` hides it (a scroll container's); else its edge's bottom. `height` is its border box's,
    /// `margins` its top and bottom margins, `insets` its border, padding and scrollbar above and below its content
    /// box (only the content edge reads them).
    pub(crate) fn baseline(
        self,
        own: Option<f64>,
        overflow: Overflow,
        height: f64,
        margins: (f64, f64),
        insets: (f64, f64),
    ) -> f64 {
        match own {
            // (A scroll container's hides it: `overflow: clip` makes none and keeps it, as Blink's
            // `UseBlockEndMarginEdgeForInlineBlockBaseline`; Edge 158, WPT css-viewport `zoom/column-rule-width`.)
            Some(own) if !overflow.scrollable() || self.ignores_overflow => margins.0 + own,
            _ => match self.edge {
                BaselineEdge::Margin => margins.0 + height + margins.1,
                BaselineEdge::Border => margins.0 + height,
                BaselineEdge::Content => margins.0 + insets.0 + (height - insets.0 - insets.1).max(0.0),
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BoxSizing {
    #[default]
    ContentBox,
    BorderBox,
}

/// Immutable, resolved style. Widths, heights and basis follow `box_sizing`; results always describe border boxes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub display: Display,
    pub direction: FlexDirection,
    pub wrap: FlexWrap,
    pub justify_content: JustifyContent,
    pub align_items: Align,
    pub align_self: Align,
    pub align_content: AlignContent,
    /// `safe` on `align-items`, `align-self`, `align-content` and `justify-content` (CSS Align 3 §4.4: a box or a
    /// content that overflows its container is aligned to the start instead). Decoded and kept; no layout reads
    /// them yet (lot 48: wpt-grilles, wpt-flex-sizing).
    pub align_items_safe: bool,
    pub align_self_safe: bool,
    /// `unsafe` is written before `align-self`, and before `justify-self`: an absolute box between two insets stays
    /// where it is aligned even out of its containing block (the default moves it back in).
    pub align_self_unsafe: bool,
    pub justify_self_unsafe: bool,
    pub align_content_safe: bool,
    /// `unsafe` is written before a block container's `align-content`: a content higher than it is goes over its start.
    pub align_content_unsafe: bool,
    pub justify_content_safe: bool,
    /// `flex-line-count`: the fewest lines of a `flex-wrap: balance` container; 0 as 1. Decoded and kept (lot 48,
    /// wpt-flex-sizing).
    pub flex_line_count: u16,
    /// How a block container places its children in the inline axis (their `justify-self: auto`).
    pub justify_items: JustifyAlign,
    /// How a block-level box is placed in its block container's inline axis.
    pub justify_self: JustifyAlign,
    pub grow: f64,
    pub shrink: f64,
    pub basis: Length,
    pub width: Length,
    pub height: Length,
    pub min_width: Length,
    pub min_height: Length,
    pub max_width: Length,
    pub max_height: Length,
    pub padding: EdgeLengths,
    pub border: Edges,
    pub margin: EdgeLengths,
    /// Gaps between rows and columns; `Auto` is `normal`: none, but in a subgrid's subgridded axis its parent's gap.
    pub row_gap: Length,
    pub column_gap: Length,
    pub box_sizing: BoxSizing,
    /// Preferred width / height ratio, in the sizing box selected by `box_sizing` (`ratio_box`).
    pub aspect_ratio: Option<f64>,
    /// The ratio is of the content box whatever `box_sizing`: a replaced element's natural ratio, and `auto` beside a
    /// ratio (CSS Sizing 4 §5.1). An image 200 wide with 9 of padding, `border-box`, is as high as its picture is 182
    /// wide, and its padding.
    pub content_ratio: bool,
    pub position: Position,
    /// `float` and `clear`, which go with the position.
    pub float: Float,
    /// CSS `initial-letter` on an inline-level box (a `::first-letter`'s): the lines it spans and the lines it sinks.
    /// Decoded and kept; no layout reads it yet (lot 48, `coeur-initial-letter-conception.md`).
    pub initial_letter: Option<InitialLetter>,
    pub clear: Clear,
    pub inset: EdgeLengths,
    /// `overflow-x`, and `overflow-y` too unless `overflow_y` says otherwise.
    pub overflow: Overflow,
    /// `overflow-y` when it is not `overflow-x`'s value (the computed pair: `visible` and `clip` only go with each
    /// other, CSS Overflow 3 §3.1). In a vertical frame's view of the style (`pass/frame.rs`) `overflow` is the
    /// inline axis's value and this the block axis's.
    pub overflow_y: Option<Overflow>,
    /// CSS `scrollbar-gutter` (document ABI 50): the room a scroll container keeps beside its content.
    pub scrollbar_gutter: ScrollbarGutter,
    /// CSS `overflow-clip-margin` (document ABI 50): decoded and kept, read by no layout yet.
    pub overflow_clip_margin: OverflowClipMargin,
    /// The width of the box's scrollbars: `overflow-y: scroll` reserves the vertical bar's from the width,
    /// `overflow-x: scroll` the horizontal bar's from the height, `auto` on an axis whose content overflows. Given sizes
    /// keep their size and the content box shrinks; automatic sizes grow by it.
    pub scrollbar_width: f64,
    /// Stable ascending order; results keep the original child order.
    pub order: i32,
    /// The outer display is inline (CSS Display 3): in a block container, the box is laid out in line boxes with
    /// its inline-level siblings. With `display` (the inner display) `Block` it is an inline box whose content joins
    /// the line (a text run when it is a text leaf), with `FlowRoot` an `inline-block` and with `Flex` an
    /// `inline-flex` (one unbreakable box). A flex container's items are blockified: it changes nothing there.
    pub inline: bool,
    /// CSS `vertical-align` of an inline-level box: where it sits in its line (CSS 2.1 §10.8.1); of a table cell,
    /// where its content sits in its row.
    pub vertical_align: VerticalAlign,
    /// A table's and its parts' own properties.
    pub table: TableStyle,
    /// A grid container's flow and a grid item's placement.
    pub grid: GridStyle,
    /// CSS `margin-trim` (CSS Box 4 §3): [`margin_trim`] bits of the margins it trims at its edges. A block container
    /// trims its first in-flow child's block-start margin and its last one's block-end margin, with every margin that
    /// collapses with them. With [`margin_trim::FILLS`], a quirk beside them.
    pub margin_trim: u8,
    /// CSS `text-box-trim` and `text-box-edge` (CSS Inline 3 §5): [`text_box`] bits.
    pub text_box: u8,
    /// CSS `writing-mode`.
    pub writing_mode: WritingMode,
    /// CSS `direction`.
    pub text_direction: Direction,
    /// CSS `contain`'s size containment: [`contain`] bits (`size` is both, `inline-size` the inline one).
    pub contain: u8,
    /// CSS `contain-intrinsic-size`: the content size a contained axis takes (`Auto` for none, 0), physical.
    pub contain_intrinsic_width: Length,
    pub contain_intrinsic_height: Length,
    /// `-webkit-line-clamp` on a `display: -webkit-box; -webkit-box-orient: vertical` container (sent as a block
    /// container): with an automatic height, it ends after this many line boxes of its formatting context, the blocks
    /// holding the last one ending there too; 0 for none.
    pub line_clamp: u32,
    /// A replaced element (an image, a canvas, an iframe): measured content sized as CSS sizes replaced boxes (its
    /// natural size, not its line, the other side from its ratio), unlike host-measured text.
    pub replaced: bool,
    /// A form control whose inline size does not come from its content (Blink's text fields, text areas and menu
    /// lists; document ABI 49, `LF_UI_CONTAIN_COMPRESSIBLE`): with a percentage in its `width`, its min-content
    /// width is nothing, and its min-content contribution is its border and padding, the percentage resolving
    /// against zero (CSS Sizing 3 §5.2.2, compressible replaced elements; Blink
    /// `LayoutTextControl::ComputeIntrinsicLogicalWidths`, whose minimum is 0 for a percentage or calc width;
    /// Chromium 158: an `<input style="width: 100%">` in a `flex: 1` item of a 100 px row leaves the item 100 wide
    /// whatever its placeholder). Its max-content sizes are unchanged, and so is a percentage maximum width, unlike a
    /// replaced element's. The compiler gives such a control `contain: inline-size` with its intrinsic width too.
    pub compressible: bool,
    /// An anonymous block a compiler puts around a box's content (a `<button>`'s, centred in it;
    /// `LF_UI_CONTAIN_ANONYMOUS`): a percentage height in it refers to its own containing block's height, as if it were
    /// not there (CSS 2.1 §9.2.1.1; Blink's `CalculateChildPercentageSize` in `length_utils.cc`, whose anonymous
    /// blocks pass on the size they were given).
    pub anonymous: bool,
    /// The box is painted from a whole device pixel, with all that is in it (`UiDocument::settled`; `LF_UI_CONTAIN_SETTLES`):
    /// paint containment, content-visibility, `will-change` naming a transformation. Its layout keeps its fraction.
    pub settles: bool,
    /// CSS Fragmentation 3 §3.3 `orphans` and `widows` of a block container: the fewest of its lines a column ends
    /// with before a break between them (`orphans`) and starts with after one (`widows`), when the columns can keep
    /// them; 2 initially, 0 taken as 1.
    pub orphans: u16,
    pub widows: u16,
    /// Where it finds its baseline as an inline-level box.
    pub inline_baseline: InlineBaseline,
}

/// [`Style::contain`] bits, in the box's own writing mode.
pub mod contain {
    pub const INLINE_SIZE: u8 = 1 << 0;
    pub const BLOCK_SIZE: u8 = 1 << 1;
    pub const SIZE: u8 = INLINE_SIZE | BLOCK_SIZE;
    /// The box is the containing block of the absolute boxes in it though it is static: a filter, a perspective,
    /// `will-change: transform`, layout or paint containment... (what a transformation does too).
    pub const HOLDS_ABSOLUTES: u8 = 1 << 2;
    /// And of the fixed ones.
    pub const HOLDS_FIXED: u8 = 1 << 3;
    /// Layout containment: it has no baseline (CSS Contain 2 §3.3).
    pub const NO_BASELINE: u8 = 1 << 4;
    /// An atomic inline that is a ruby column: its negative block margins are how far its annotations reach over and
    /// under its line (CSS Ruby 1). Its `inset`, which places nothing else, tells its line where to put its annotation, on
    /// one baseline with the others of the line (`inline::RubyEdge`): `left`, how far its base's texts reach past the
    /// baseline on the annotation's side (`auto`: no text); `right` and `top`, how much of the annotation is between its
    /// baseline and the base, and past it; `bottom`, from its baseline to its box's edge that faces the base. Its
    /// `basis`: how far its base's texts reach on the other side (`auto`: as its strut's em).
    pub const RUBY_COLUMN: u8 = 1 << 5;
    /// No containment: a hidden node of its block's first line, whose style `::first-line` changes. A text (or the box
    /// around its runs) is on that line in place of the one before it; a break gives the one before it its font there;
    /// a node with neither content nor children, first in its box, gives it its edges and its font there.
    pub const FIRST_LINE: u8 = 1 << 6;
    /// No containment: a list item's marker, an atomic inline that the white space after it collapses with, as with a space
    /// or a line's start. With `display: none`, first in an item: the line of its outside marker, whose box is in another
    /// box's first line or out of the flow just after; the item's first box with a baseline is no higher than it lets it be.
    pub const SPACED: u8 = 1 << 7;
    pub const ALL: u8 = u8::MAX;
}

/// [`Style::text_box`] bits.
pub mod text_box {
    /// The block's first line, or its first child's when nothing is between them, starts at the edge its block says.
    pub const START: u8 = 1 << 0;
    /// And its last one ends at the other edge.
    pub const END: u8 = 1 << 1;
    pub const BOTH: u8 = START | END;
    /// The edges of the lines of the block that has them, inherited by the compiler: over the text its font's ascent,
    /// its cap height, or its x-height; under it its font's descent, or the baseline.
    pub const CAP: u8 = 1 << 2;
    pub const EX: u8 = 1 << 3;
    pub const ALPHABETIC: u8 = 1 << 4;
    pub const ALL: u8 = (1 << 5) - 1;
    /// Of a layout only (`ClampEnd`): the line that ends the clamp around it is trimmed, more follows it in the clamp, it is
    /// in an inline box.
    pub const CLAMPED: u8 = 1 << 5;
    pub const FOLLOWED: u8 = 1 << 6;
    pub const IN_LINE: u8 = 1 << 7;
}

/// [`Style::margin_trim`] bits.
pub mod margin_trim {
    pub const BLOCK_START: u8 = 1 << 0;
    pub const INLINE_END: u8 = 1 << 1;
    pub const BLOCK_END: u8 = 1 << 2;
    pub const INLINE_START: u8 = 1 << 3;
    pub const ALL: u8 = (1 << 4) - 1;
    /// Not CSS `margin-trim`: the html element of a quirks-mode document, or its body, which fills its room (Quirks
    /// Mode §3.5 and §3.6): with an auto height, its border box is at least its containing block's height (the
    /// html element's: the room it fills itself when its own height is auto) less its margins as they collapse.
    pub const FILLS: u8 = 1 << 4;
    /// Not CSS `margin-trim`: a block of auto height in a quirks-mode document, through which the percentage heights of
    /// what it holds go up (Quirks Mode §3.4): they are of its containing block's height; in one that fills its room, of
    /// that room less its own margins, borders and padding.
    pub const PASSES: u8 = 1 << 5;
    /// Not CSS `margin-trim`: a table cell of a quirks-mode document, whose height counts its padding and its borders
    /// (Quirks Mode §3.8), whatever its `box-sizing`.
    pub const WHOLE_HEIGHT: u8 = 1 << 6;
    /// Not CSS `margin-trim`: an editing host (`contenteditable`), with an auto height at least one of its lines high when
    /// nothing in flow is in it (Chromium 152, `LayoutBlock::HasLineIfEmpty`).
    pub const LINE_IF_EMPTY: u8 = 1 << 7;
}

/// CSS `vertical-align` (CSS 2.1 §10.8.1): an inline-level box's baseline raised (positive) or lowered from its
/// parent's, or the box put at its line box's top or bottom.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum VerticalAlign {
    /// On the parent's baseline.
    #[default]
    Baseline,
    /// Lowered for a subscript (a fifth of the parent's font size and a pixel, as Blink).
    Sub,
    /// Raised for a superscript (a third of the parent's font size and a pixel).
    Super,
    /// Its top at the top of the parent's content area.
    TextTop,
    /// Its bottom at the bottom of the parent's content area.
    TextBottom,
    /// Its middle at the parent's baseline plus half the parent's x-height (half its font size).
    Middle,
    /// Its top at the line box's top.
    Top,
    /// Its bottom at the line box's bottom.
    Bottom,
    /// Raised by this length.
    Length(f64),
    /// Raised by this percentage of its own line height.
    Percent(f64),
}

impl VerticalAlign {
    /// Its length or percentage, 0 for the keywords.
    pub fn value(self) -> f64 {
        match self {
            VerticalAlign::Length(value) | VerticalAlign::Percent(value) => value,
            _ => 0.0,
        }
    }
}

impl Style {
    /// The box `aspect_ratio` is of.
    pub(crate) fn ratio_box(&self) -> BoxSizing {
        if self.content_ratio { BoxSizing::ContentBox } else { self.box_sizing }
    }

    /// The initial style: a CSS flex container in horizontal LTR.
    pub const DEFAULT: Style = Style {
        display: Display::Flex,
        direction: FlexDirection::Row,
        wrap: FlexWrap::NoWrap,
        justify_content: JustifyContent::FlexStart,
        align_items: Align::Stretch,
        align_self: Align::Auto,
        align_content: AlignContent::Stretch,
        align_items_safe: false,
        align_self_safe: false,
        align_self_unsafe: false,
        justify_self_unsafe: false,
        align_content_safe: false,
        align_content_unsafe: false,
        justify_content_safe: false,
        flex_line_count: 0,
        justify_items: JustifyAlign {
            value: Justify::Auto,
            safe: false,
        },
        justify_self: JustifyAlign {
            value: Justify::Auto,
            safe: false,
        },
        grow: 0.0,
        shrink: 1.0,
        basis: Length::Auto,
        width: Length::Auto,
        height: Length::Auto,
        min_width: Length::Auto,
        min_height: Length::Auto,
        max_width: Length::Auto,
        max_height: Length::Auto,
        padding: EdgeLengths::ZERO,
        border: Edges::all(0.0),
        margin: EdgeLengths::ZERO,
        row_gap: Length::Auto,
        column_gap: Length::Auto,
        box_sizing: BoxSizing::ContentBox,
        aspect_ratio: None,
        content_ratio: false,
        position: Position::Relative,
        float: Float::None,
        initial_letter: None,
        clear: Clear::None,
        inset: EdgeLengths::AUTO,
        overflow: Overflow::Visible,
        overflow_y: None,
        scrollbar_gutter: ScrollbarGutter { stable: false, both_edges: false, on_right: false },
        overflow_clip_margin: OverflowClipMargin { edge: ClipMarginEdge::PaddingBox, length_64ths: 0 },
        scrollbar_width: 0.0,
        inline: false,
        vertical_align: VerticalAlign::Baseline,
        table: TableStyle {
            fixed: false,
            collapse: false,
            spacing_x: 0.0,
            spacing_y: 0.0,
            caption_bottom: false,
            track_collapsed: false,
            hidden_borders: 0,
            column_span: 0,
            row_span: 0,
        },
        grid: GridStyle::DEFAULT,
        order: 0,
        margin_trim: 0,
        text_box: 0,
        writing_mode: WritingMode::HorizontalTb,
        text_direction: Direction::Ltr,
        contain: 0,
        contain_intrinsic_width: Length::Auto,
        contain_intrinsic_height: Length::Auto,
        line_clamp: 0,
        replaced: false,
        compressible: false,
        anonymous: false,
        settles: false,
        orphans: 2,
        widows: 2,
        inline_baseline: InlineBaseline {
            ignores_overflow: false,
            edge: BaselineEdge::Margin,
            source: BaselineSource::Auto,
        },
    };

    /// The same style with every zero stored as +0, so that equal styles have equal bits.
    pub(crate) fn canonical(mut self) -> Style {
        fn zero(value: f64) -> f64 {
            if value == 0.0 { 0.0 } else { value }
        }
        fn single(value: f32) -> f32 {
            if value == 0.0 { 0.0 } else { value }
        }
        fn length(value: Length) -> Length {
            match value {
                Length::Points(value) => Length::Points(zero(value)),
                Length::Percent(value) => Length::Percent(zero(value)),
                Length::Calc { px, percent, nonnegative } => Length::Calc {
                    px: single(px),
                    percent: single(percent),
                    nonnegative,
                },
                Length::Bounded { bound, px, percent, limit, nonnegative } => Length::Bounded {
                    bound,
                    px: single(px),
                    percent: single(percent),
                    limit: single(limit),
                    nonnegative,
                },
                Length::CalcSize { basis, bound, times, px, percent } => Length::CalcSize {
                    basis,
                    bound,
                    times: single(times),
                    px: single(px),
                    percent: single(percent),
                },
                other => other,
            }
        }
        fn edges(value: EdgeLengths) -> EdgeLengths {
            EdgeLengths {
                left: length(value.left),
                top: length(value.top),
                right: length(value.right),
                bottom: length(value.bottom),
            }
        }
        self.grow = zero(self.grow);
        self.shrink = zero(self.shrink);
        // `orphans` and `widows` 0 (malformed CSS, possible through the Rust API) are 1.
        self.orphans = self.orphans.max(1);
        self.widows = self.widows.max(1);
        for value in [
            &mut self.basis,
            &mut self.width,
            &mut self.height,
            &mut self.min_width,
            &mut self.min_height,
            &mut self.max_width,
            &mut self.max_height,
            &mut self.row_gap,
            &mut self.column_gap,
        ] {
            *value = length(*value);
        }
        self.padding = edges(self.padding);
        self.margin = edges(self.margin);
        self.inset = edges(self.inset);
        self.border = Edges {
            left: zero(self.border.left),
            top: zero(self.border.top),
            right: zero(self.border.right),
            bottom: zero(self.border.bottom),
        };
        self.aspect_ratio = self.aspect_ratio.map(zero);
        self.scrollbar_width = zero(self.scrollbar_width);
        self.table.spacing_x = zero(self.table.spacing_x);
        self.table.spacing_y = zero(self.table.spacing_y);
        self.vertical_align = match self.vertical_align {
            VerticalAlign::Length(value) => VerticalAlign::Length(zero(value)),
            VerticalAlign::Percent(value) => VerticalAlign::Percent(zero(value)),
            keyword => keyword,
        };
        self
    }
}

impl Default for Style {
    fn default() -> Style {
        Style::DEFAULT
    }
}
