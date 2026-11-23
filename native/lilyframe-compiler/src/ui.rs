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
        if self.value == 0.0 {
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

    /// The record's bytes, as the core and the bundle take them.
    pub fn as_bytes(&self) -> &[u8] {
        // SAFETY: UiStyle is repr(C), Copy, made only of integers, floats and repr(C) structs of them, with every
        // padding spelled out as a field, so all its 784 bytes are initialised.
        unsafe { std::slice::from_raw_parts(self as *const UiStyle as *const u8, std::mem::size_of::<UiStyle>()) }
    }
}
