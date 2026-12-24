#![allow(non_upper_case_globals, non_snake_case)]
//! The core's style record as the C# interop builds it (`UiStyle.cs`): lengths, edges, corners, grid lines, the
//! initial style and its setters. The record and its tags are generated (`ui_gen.rs`).

pub use crate::ui_gen::*;

/// `lf_ui_length`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UiLength {
    pub unit: UiLengthUnit,
    pub reserved: u32,
    pub value: f64,
}

#[allow(non_snake_case)]
impl UiLength {
    pub const Auto: UiLength = UiLength { unit: UiLengthUnit::Auto, reserved: 0, value: 0.0 };
    pub const Zero: UiLength = UiLength { unit: UiLengthUnit::Points, reserved: 0, value: 0.0 };
    pub fn Points(value: f64) -> UiLength {
        UiLength { unit: UiLengthUnit::Points, reserved: 0, value }
    }
    pub fn Percent(value: f64) -> UiLength {
        UiLength { unit: UiLengthUnit::Percent, reserved: 0, value }
    }
    /// `calc(px + percent%)` (document ABI 41, `LF_UI_LENGTH_CALC`): both parts kept as floats, as Chromium keeps them
    /// (`PixelsAndPercent`): the pixels in `value`, the percentage's float bits in `reserved` (the C# `UiLength.Calc`).
    pub fn Calc(px: f32, percent: f32) -> UiLength {
        UiLength { unit: UiLengthUnit::Calc, reserved: percent.to_bits(), value: px as f64 }
    }
    /// `min(px + percent%, limit)` (document ABI 51, `LF_UI_LENGTH_MIN`; the C# `UiLength.Min`): the percentage as
    /// `Calc`'s, the two lengths as floats in `value`'s bits.
    pub fn Min(px: f32, percent: f32, limit: f32) -> UiLength {
        Self::bounded(UiLengthUnit::Min, px, percent, limit)
    }
    /// `max(px + percent%, limit)` (`LF_UI_LENGTH_MAX`; the C# `UiLength.Max`).
    pub fn Max(px: f32, percent: f32, limit: f32) -> UiLength {
        Self::bounded(UiLengthUnit::Max, px, percent, limit)
    }
    /// `clamp(least, percent%, most)` (`LF_UI_LENGTH_CLAMP`; the C# `UiLength.Clamp`).
    pub fn Clamp(least: f32, percent: f32, most: f32) -> UiLength {
        Self::bounded(UiLengthUnit::Clamp, least, percent, most)
    }
    /// `calc-size()` of a size keyword (document ABI 52, `LF_UI_LENGTH_SIZE`), `basis` its number (auto 0, min-content,
    /// max-content, fit-content, stretch): of the size it gives, `size * times + px + percent%`, or with a `bound` the
    /// min() (1) or the max() (2) of `size * times + px` and of `percent` pixels.
    pub fn CalcSize(basis: u32, bound: u32, times: f32, px: f32, percent: f32) -> UiLength {
        let value = f64::from_bits(u64::from(px.to_bits()) << 32 | u64::from(times.to_bits()));
        UiLength { unit: UiLengthUnit(UiLengthUnit::Size.0 | basis << 8 | bound << 12), reserved: percent.to_bits(), value }
    }
    fn bounded(unit: UiLengthUnit, px: f32, percent: f32, limit: f32) -> UiLength {
        let value = f64::from_bits(u64::from(limit.to_bits()) << 32 | u64::from(px.to_bits()));
        UiLength { unit, reserved: percent.to_bits(), value }
    }
    /// The two lengths of a `Min`, `Max` or `Clamp`, in their order; None for the others.
    pub fn bounds(&self) -> Option<(f32, f32)> {
        let bits = self.value.to_bits();
        matches!(self.unit, UiLengthUnit::Min | UiLengthUnit::Max | UiLengthUnit::Clamp)
            .then(|| (f32::from_bits(bits as u32), f32::from_bits((bits >> 32) as u32)))
    }
    /// The percentage part of a `Calc`, `Min`, `Max` or `Clamp` length (0 for the others; the C#
    /// `UiLength.CalcPercent`).
    pub fn calc_percent(&self) -> f32 {
        if self.unit == UiLengthUnit::Calc || self.bounds().is_some() { f32::from_bits(self.reserved) } else { 0.0 }
    }
    /// Its pixels where its percentage is of `base`; None for `auto` and the size keywords.
    pub fn resolve(&self, base: f64) -> Option<f64> {
        let percent = f64::from(self.calc_percent()) / 100.0 * base;
        let (a, b) = self.bounds().map_or((0.0, 0.0), |(a, b)| (f64::from(a), f64::from(b)));
        match self.unit {
            UiLengthUnit::Points => Some(self.value),
            UiLengthUnit::Percent => Some(self.value / 100.0 * base),
            UiLengthUnit::Calc => Some(self.value + percent),
            UiLengthUnit::Min => Some((a + percent).min(b)),
            UiLengthUnit::Max => Some((a + percent).max(b)),
            UiLengthUnit::Clamp => Some(percent.min(b).max(a)),
            _ => None,
        }
    }
    pub const MinContent: UiLength = UiLength { unit: UiLengthUnit::MinContent, reserved: 0, value: 0.0 };
    pub const MaxContent: UiLength = UiLength { unit: UiLengthUnit::MaxContent, reserved: 0, value: 0.0 };
    pub const FitContent: UiLength = UiLength { unit: UiLengthUnit::FitContent, reserved: 0, value: 0.0 };
    pub const Stretch: UiLength = UiLength { unit: UiLengthUnit::Stretch, reserved: 0, value: 0.0 };
}

/// `lf_ui_edge_lengths`: padding, margin or inset.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UiEdgeLengths {
    pub left: UiLength,
    pub top: UiLength,
    pub right: UiLength,
    pub bottom: UiLength,
}

#[allow(non_snake_case)]
impl UiEdgeLengths {
    pub fn new(left: UiLength, top: UiLength, right: UiLength, bottom: UiLength) -> Self {
        UiEdgeLengths { left, top, right, bottom }
    }
    pub const Zero: UiEdgeLengths =
        UiEdgeLengths { left: UiLength::Zero, top: UiLength::Zero, right: UiLength::Zero, bottom: UiLength::Zero };
    pub const Auto: UiEdgeLengths =
        UiEdgeLengths { left: UiLength::Auto, top: UiLength::Auto, right: UiLength::Auto, bottom: UiLength::Auto };
    pub fn All(length: UiLength) -> Self {
        UiEdgeLengths { left: length, top: length, right: length, bottom: length }
    }
}

/// `lf_ui_edges`: border widths in points.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UiEdges {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

#[allow(non_snake_case)]
impl UiEdges {
    pub fn new(left: f64, top: f64, right: f64, bottom: f64) -> Self {
        UiEdges { left, top, right, bottom }
    }
    pub fn All(size: f64) -> Self {
        UiEdges { left: size, top: size, right: size, bottom: size }
    }
}

/// `lf_ui_corners`: corner radii in points.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UiCorners {
    pub top_left: f64,
    pub top_right: f64,
    pub bottom_right: f64,
    pub bottom_left: f64,
}

#[allow(non_snake_case)]
impl UiCorners {
    pub fn new(top_left: f64, top_right: f64, bottom_right: f64, bottom_left: f64) -> Self {
        UiCorners { top_left, top_right, bottom_right, bottom_left }
    }
    pub fn All(radius: f64) -> Self {
        UiCorners::new(radius, radius, radius, radius)
    }
}

/// `lf_ui_style.transform` (document ABI 36): the map of the points of a box's border box, relative to its top left
/// corner, x' = a x + c y + e + ew w + eh h and y' = b x + d y + f + fw w + fh h for a border box w by h; all zero for
/// none (the C# `UiTransform`). Since document ABI 43 the identity is a transformation (CSS Transforms 1 §2: a stacking
/// context and the containing block of its absolute and fixed descendants, as Chromium).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UiTransform {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
    pub ew: f64,
    pub fw: f64,
    pub eh: f64,
    pub fh: f64,
}

#[allow(non_snake_case)]
impl UiTransform {
    #[allow(clippy::too_many_arguments)]
    pub fn new(a: f64, b: f64, c: f64, d: f64, e: f64, f: f64, ew: f64, fw: f64, eh: f64, fh: f64) -> Self {
        UiTransform { a, b, c, d, e, f, ew, fw, eh, fh }
    }
    pub const IDENTITY: UiTransform = UiTransform { a: 1.0, b: 0.0, c: 0.0, d: 1.0, e: 0.0, f: 0.0, ew: 0.0, fw: 0.0, eh: 0.0, fh: 0.0 };
    /// None: the default (all zero). The identity is a transformation (document ABI 43; the C# `UiTransform.IsNone`).
    pub fn is_none(&self) -> bool {
        *self == UiTransform::default()
    }
    /// It only moves and scales along the axes, without flipping: what the core draws transformed.
    pub fn axis_aligned(&self) -> bool {
        self.b == 0.0 && self.c == 0.0 && self.a > 0.0 && self.d > 0.0
    }
    pub fn zeroes_positive(&mut self) {
        for v in [&mut self.a, &mut self.b, &mut self.c, &mut self.d, &mut self.e, &mut self.f, &mut self.ew, &mut self.fw, &mut self.eh, &mut self.fh] {
            if *v == 0.0 {
                *v = 0.0;
            }
        }
    }
}

/// Which MathML Core layout lays out a `UiDisplay::Math` box (`LF_UI_MATH_*`, document ABI 42; the C# `UiMathKind`).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiMathKind(pub u32);

impl UiMathKind {
    pub const None: Self = Self(0);
    pub const Row: Self = Self(1);
    pub const Token: Self = Self(2);
    pub const Fraction: Self = Self(3);
    pub const Sub: Self = Self(4);
    pub const Sup: Self = Self(5);
    pub const SubSup: Self = Self(6);
    pub const Under: Self = Self(7);
    pub const Over: Self = Self(8);
    pub const UnderOver: Self = Self(9);
    pub const Sqrt: Self = Self(10);
    pub const Root: Self = Self(11);
    pub const Space: Self = Self(12);
    pub const Padded: Self = Self(13);
    pub const Table: Self = Self(14);
    pub const Bar: Self = Self(15);
    pub const Surd: Self = Self(16);
}

/// `UiMath::flags` bits (`LF_UI_MATH_FLAG_*`; the C# `UiMathFlags`).
pub mod math_flags {
    pub const NONE: u32 = 0;
    /// A fraction of no thickness: a stack.
    pub const STACK: u32 = 1 << 0;
    /// A script's or a limit's base is an embellished large operator.
    pub const LARGE_OP_BASE: u32 = 1 << 1;
    pub const ACCENT: u32 = 1 << 2;
    pub const ACCENT_UNDER: u32 = 1 << 3;
    /// An underscript or overscript is a limit (a large or stretchy base), else a bar.
    pub const UNDER_LIMIT: u32 = 1 << 4;
    pub const OVER_LIMIT: u32 = 1 << 5;
    /// A token or an overscript has a top accent attachment (else half its width).
    pub const TOP_ACCENT: u32 = 1 << 6;
    /// An `mpadded` keeps its content's width, height or depth.
    pub const AUTO_WIDTH: u32 = 1 << 7;
    pub const AUTO_HEIGHT: u32 = 1 << 8;
    pub const AUTO_DEPTH: u32 = 1 << 9;
    /// A block `math`: its content centred in its box.
    pub const CENTER: u32 = 1 << 10;
}

/// `UiMulticol::flags` bits (`LF_UI_MULTICOL_*`, document ABI 44; the C# `UiMulticolFlags`).
pub mod multicol_flags {
    /// A container's `column-fill: auto` (else balanced).
    pub const FILL_AUTO: u32 = 1 << 0;
    /// A child's `column-span: all`.
    pub const SPAN_ALL: u32 = 1 << 1;
    /// A child's `break-inside: avoid` or `avoid-column`.
    pub const AVOID_BREAK_INSIDE: u32 = 1 << 2;
    /// A child's `break-before: column`, `page` or `always`.
    pub const BREAK_BEFORE: u32 = 1 << 3;
    /// A child's `break-after: column`, `page` or `always`.
    pub const BREAK_AFTER: u32 = 1 << 4;
    /// A container's `column-wrap: nowrap` or `wrap` (document ABI 49; neither for `auto`).
    pub const WRAP_NOWRAP: u32 = 1 << 5;
    pub const WRAP_WRAP: u32 = 1 << 6;
    pub const WRAP: u32 = WRAP_NOWRAP | WRAP_WRAP;
    /// A child's `break-before: avoid` or `avoid-column`, and its `break-after` (document ABI 50).
    pub const AVOID_BREAK_BEFORE: u32 = 1 << 7;
    pub const AVOID_BREAK_AFTER: u32 = 1 << 8;
    /// A box's `box-decoration-break: clone` (CSS Fragmentation 3 §5.4): each of its fragments has its block-start and
    /// block-end border and padding, its background and radii (else `slice`).
    pub const DECORATION_CLONE: u32 = 1 << 9;
    /// The bits a child carries (any box), the others a container's.
    pub const CHILD: u32 =
        SPAN_ALL | AVOID_BREAK_INSIDE | BREAK_BEFORE | BREAK_AFTER | AVOID_BREAK_BEFORE | AVOID_BREAK_AFTER | DECORATION_CLONE;
}

/// Document ABI 50: `table_layout`'s bits 12 to 15, a `border-style: hidden` side each (`LF_UI_BORDER_HIDDEN_*`), which
/// wins every conflict of collapsed borders.
pub mod border_hidden {
    pub const TOP: u32 = 1 << 12;
    pub const RIGHT: u32 = 1 << 13;
    pub const BOTTOM: u32 = 1 << 14;
    pub const LEFT: u32 = 1 << 15;
    pub const ALL: u32 = TOP | RIGHT | BOTTOM | LEFT;
}

/// Document ABI 48 (the core's lot of fields, `lilyframe_ui.h`): values in free bits of existing words, 0 keeping the
/// meaning they had before (the C# `Lot48`).
pub mod lot48 {
    use super::UiOverflow;

    /// `text_align`'s bits 8 to 11: CSS `text-align-last` (`LF_UI_TEXT_ALIGN_LAST_*`: 0 auto, 1 start, 2 end, 3 center,
    /// 4 justify).
    pub const TEXT_ALIGN_LAST_SHIFT: u32 = 8;
    /// `text_align`'s bits 16 to 31: how far CSS `text-fit` goes, in thousandths of the font's size (0: no limit).
    pub const TEXT_FIT_LIMIT_SHIFT: u32 = 16;
    /// `text_align`'s bits 12 to 15: CSS `text-justify` (`LF_UI_TEXT_JUSTIFY_*`: 0 auto, 1 none, 2 inter-word,
    /// 3 inter-character), or a ruby line's `ruby-align` (4 space-between, 5 space-around).
    pub const TEXT_JUSTIFY_SHIFT: u32 = 12;
    /// `overflow`'s bits 8 to 11: `overflow-y` plus one, 0 when it is `overflow-x` (`LF_UI_OVERFLOW_Y_SHIFT`).
    pub const OVERFLOW_Y_SHIFT: u32 = 8;
    /// `overflow`'s low 12 bits: its two axes.
    pub const OVERFLOW_AXES: u32 = 0xfff;
    /// `overflow`'s bits 12 and 13: `scrollbar-gutter: stable` and, with it, `both-edges` (`LF_UI_OVERFLOW_GUTTER_*`).
    pub const OVERFLOW_GUTTER_STABLE: u32 = 1 << 12;
    pub const OVERFLOW_GUTTER_BOTH_EDGES: u32 = 1 << 13;
    /// `overflow`'s bits 14 and 15, both set: a window's vertical scrollbar, on its right whatever its page's direction
    /// (`LF_UI_OVERFLOW_BAR_ON_RIGHT`).
    pub const OVERFLOW_BAR_ON_RIGHT: u32 = 3 << 14;
    /// `wrap`'s bits 16 to 31: `flex-line-count` (0 as 1; `LF_UI_FLEX_LINE_COUNT_SHIFT`).
    pub const FLEX_LINE_COUNT_SHIFT: u32 = 16;
    /// `float_side`'s bits 8 to 23 and 24 to 31: `initial-letter`'s size in 64ths of a line and its sink.
    pub const INITIAL_LETTER_SIZE_SHIFT: u32 = 8;
    pub const INITIAL_LETTER_SINK_SHIFT: u32 = 24;

    /// The overflow word of a computed pair: `overflow-x` in the low byte, `overflow-y` plus one above when it differs.
    pub fn overflow_word(x: UiOverflow, y: UiOverflow) -> UiOverflow {
        if x == y { x } else { UiOverflow(x.0 | (y.0 + 1) << OVERFLOW_Y_SHIFT) }
    }

    /// Whether an overflow word is visible on both axes, whatever its gutter.
    pub fn overflow_visible(word: UiOverflow) -> bool {
        word.0 & OVERFLOW_AXES == UiOverflow::Visible.0
    }

    /// The two axes of an overflow word.
    pub fn overflow_axes(word: UiOverflow) -> (UiOverflow, UiOverflow) {
        let x = UiOverflow(word.0 & 0xff);
        match (word.0 & OVERFLOW_AXES) >> OVERFLOW_Y_SHIFT {
            0 => (x, x),
            y => (x, UiOverflow(y - 1)),
        }
    }
}

/// `lf_ui_multicol` (document ABI 44; the C# interop's `UiMulticol`, its first 32 bytes): a multi-column container's
/// `column-count` (0 auto, at most `MAX_COUNT`), flags, `column-width` in points (0 auto) and rule (its width in points,
/// colour and `LF_UI_RULE_*` style), and since document ABI 50 its `column-height` in points (0 auto); a child's
/// flags. Sent with `LF_UI_EXTRA_MULTICOL`, written as bundle prop MULTICOL.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UiMulticol {
    pub column_count: u32,
    pub flags: u32,
    pub column_width: f64,
    pub rule_width: f64,
    pub rule_rgba: u32,
    pub rule_style: u32,
    pub column_height: f64,
}
const _: () = assert!(core::mem::size_of::<UiMulticol>() == 40);

impl UiMulticol {
    /// The most columns a container may ask for (`LF_UI_MULTICOL_MAX_COUNT`; Blink keeps the count in 16 bits).
    pub const MAX_COUNT: u32 = 65535;
    /// The largest column or rule width the core takes, in points.
    pub const MAX_WIDTH: f64 = 1e9;
    /// A `column-height` of 0, which the record cannot tell from `auto`: less than any height a layout reads (1/64 px).
    pub const LEAST_HEIGHT: f64 = 1.0 / 1024.0;
    /// A container: a count, a width or a height.
    pub fn is_container(&self) -> bool {
        self.column_count > 0 || self.column_width > 0.0 || self.column_height > 0.0
    }
}

/// `UiMulticol::rule_style` (`LF_UI_RULE_*`, CSS's order; the C# `UiColumnRule`).
pub mod column_rule {
    pub const NONE: u32 = 0;
    pub const HIDDEN: u32 = 1;
    /// A border style keyword's rule style, None for no keyword of it.
    pub fn of(value: &str) -> Option<u32> {
        Some(match value {
            "none" => 0,
            "hidden" => 1,
            "dotted" => 2,
            "dashed" => 3,
            "solid" => 4,
            "double" => 5,
            "groove" => 6,
            "ridge" => 7,
            "inset" => 8,
            "outset" => 9,
            _ => return None,
        })
    }
}

/// A MathML box's layout (`lf_ui_math`, document ABI 42; the C# interop's `UiMath`): its kind, flags and fourteen
/// parameters in points (see the C# for each kind's). A parameter of zero is kept a positive zero, as the C# keeps it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UiMath {
    pub kind: UiMathKind,
    pub flags: u32,
    parameters: [f32; UiMath::PARAMETER_COUNT],
}

impl UiMath {
    /// How many parameters it carries.
    pub const PARAMETER_COUNT: usize = 14;

    pub fn new(kind: UiMathKind, flags: u32, parameters: &[f32]) -> UiMath {
        assert!(parameters.len() <= Self::PARAMETER_COUNT, "at most fourteen parameters");
        let mut math = UiMath { kind, flags, parameters: [0.0; Self::PARAMETER_COUNT] };
        for (i, &p) in parameters.iter().enumerate() {
            math.set(i, p);
        }
        math
    }

    /// A parameter, by index.
    pub fn get(&self, index: usize) -> f32 {
        self.parameters[index]
    }

    /// Sets a parameter (a negative zero as a positive one).
    pub fn set(&mut self, index: usize, value: f32) {
        self.parameters[index] = if value == 0.0 { 0.0 } else { value };
    }

    /// Its parameters in order.
    pub fn parameters(&self) -> &[f32; Self::PARAMETER_COUNT] {
        &self.parameters
    }
}

/// A string's place in a batch's text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UiTextRange {
    pub offset: u32,
    pub length: u32,
}

/// `lf_ui_grid_line`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UiGridLine {
    pub kind: UiGridLineKind,
    pub integer: i32,
    pub name_offset: u32,
    pub name_length: u32,
}

#[allow(non_snake_case)]
impl UiGridLine {
    pub fn Line(number: i32) -> Self {
        UiGridLine { kind: UiGridLineKind::Line, integer: number, ..Default::default() }
    }
    pub fn Span(count: i32) -> Self {
        UiGridLine { kind: UiGridLineKind::Span, integer: count, ..Default::default() }
    }
}

/// `UiTextStyle`: how a run of text is set.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UiTextStyle {
    pub font_size: f64,
    pub line_height: f64,
    pub letter_spacing: f64,
}

impl UiLength {
    /// Its value's negative zero made positive (see `UiStyle::zeroes_positive`).
    pub fn zeroes_positive(&mut self) {
        if self.bounds().is_none() && self.value == 0.0 {
            self.value = 0.0;
        }
    }
}

impl UiEdgeLengths {
    pub fn zeroes_positive(&mut self) {
        for side in [&mut self.left, &mut self.top, &mut self.right, &mut self.bottom] {
            side.zeroes_positive();
        }
    }
}

impl UiEdges {
    pub fn zeroes_positive(&mut self) {
        for side in [&mut self.left, &mut self.top, &mut self.right, &mut self.bottom] {
            if *side == 0.0 {
                *side = 0.0;
            }
        }
    }
}

impl UiCorners {
    pub fn zeroes_positive(&mut self) {
        for corner in [&mut self.top_left, &mut self.top_right, &mut self.bottom_right, &mut self.bottom_left] {
            if *corner == 0.0 {
                *corner = 0.0;
            }
        }
    }
}

impl UiStyle {
    /// `UiStyle.Initial`: CSS's initial values the core does not default to (stretch, shrink 1, zero gaps, padding
    /// and margins).
    pub fn initial() -> UiStyle {
        UiStyle {
            align_items: UiAlign::Stretch,
            align_content: UiAlignContent::Stretch,
            shrink: 1.0,
            row_gap: UiLength::Zero,
            column_gap: UiLength::Zero,
            padding: UiEdgeLengths::Zero,
            margin: UiEdgeLengths::Zero,
            ..Default::default()
        }
    }

    pub fn set_label(&mut self, label: UiTextRange) {
        self.label_offset = if label.length == 0 { 0 } else { label.offset };
        self.label_length = label.length;
    }

    pub fn set_vertical_align(&mut self, align: UiVerticalAlign, value: f64) {
        self.vertical_align = align;
        self.vertical_align_value =
            if align == UiVerticalAlign::Length || align == UiVerticalAlign::Percent { value } else { 0.0 };
    }

    pub fn set_z_index(&mut self, z_index: Option<i32>) {
        self.zindex_kind = if z_index.is_some() { UiZIndexKind::Integer } else { UiZIndexKind::Auto };
        self.zindex = z_index.unwrap_or(0);
    }

    pub fn set_focusable(&mut self, tab_index: i32) {
        self.focus = UiFocus::Focusable;
        self.tab_index = tab_index;
    }

    pub fn set_strut(&mut self, font: u32, style: &UiTextStyle) {
        self.content_kind = UiContentKind::None;
        self.content = 0;
        self.font = font;
        self.text_offset = 0;
        self.text_length = 0;
        self.set_text_metrics(style);
    }

    pub fn set_text(&mut self, font: u32, text: UiTextRange, style: &UiTextStyle) {
        self.content_kind = UiContentKind::Text;
        self.content = 0;
        self.font = font;
        self.text_offset = text.offset;
        self.text_length = text.length;
        self.set_text_metrics(style);
    }

    fn set_text_metrics(&mut self, style: &UiTextStyle) {
        self.font_size = style.font_size;
        self.line_height = if style.line_height == 0.0 { 0.0 } else { style.line_height };
        self.line_height_unit = if style.line_height == 0.0 { UiLineHeightUnit::Normal } else { UiLineHeightUnit::Number };
        self.letter_spacing = style.letter_spacing;
    }

    /// Whether the box floats: `float_side`'s low byte (its bits above are a `::first-letter`'s `initial-letter`,
    /// document ABI 48).
    pub fn floats(&self) -> bool {
        self.float.0 & 0xff != 0
    }

    /// The record's bytes, as the core and the bundle take them.
    pub fn as_bytes(&self) -> &[u8] {
        // SAFETY: UiStyle is repr(C), Copy, made only of integers, floats and repr(C) structs of them, with every
        // padding spelled out as a field, so all its 976 bytes are initialised.
        unsafe { std::slice::from_raw_parts(self as *const UiStyle as *const u8, std::mem::size_of::<UiStyle>()) }
    }
}
