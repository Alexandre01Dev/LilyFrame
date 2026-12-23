//! The core's style record and its tags, generated from the C# interop (`src/LilyFrame.UI.Interop/UiStyle.cs`) by
//! the port's generator: every enumeration a `u32` newtype whose constants keep the C# member names, so the ported
//! compiler reads as the C# one. Do not edit by hand.
#![allow(non_upper_case_globals, dead_code)]
use crate::ui::{UiCorners, UiEdgeLengths, UiEdges, UiGridLine, UiLength, UiTransform};

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiDisplay(pub u32);
impl UiDisplay {
    pub const Flex: Self = Self(0);
    pub const Block: Self = Self(1);
    pub const None: Self = Self(2);
    pub const FlowRoot: Self = Self(3);
    pub const Inline: Self = Self(4);
    pub const InlineBlock: Self = Self(5);
    pub const InlineFlex: Self = Self(6);
    pub const Table: Self = Self(7);
    pub const InlineTable: Self = Self(8);
    pub const TableRowGroup: Self = Self(9);
    pub const TableHeaderGroup: Self = Self(10);
    pub const TableFooterGroup: Self = Self(11);
    pub const TableRow: Self = Self(12);
    pub const TableCell: Self = Self(13);
    pub const TableCaption: Self = Self(14);
    pub const TableColumn: Self = Self(15);
    pub const TableColumnGroup: Self = Self(16);
    pub const Grid: Self = Self(17);
    pub const InlineGrid: Self = Self(18);
    pub const Contents: Self = Self(19);
    pub const Math: Self = Self(20);
    pub const InlineMath: Self = Self(21);
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiCursor(pub u32);
impl UiCursor {
    pub const Inherit: Self = Self(0);
    pub const Auto: Self = Self(1);
    pub const Default: Self = Self(2);
    pub const None: Self = Self(3);
    pub const ContextMenu: Self = Self(4);
    pub const Help: Self = Self(5);
    pub const Pointer: Self = Self(6);
    pub const Progress: Self = Self(7);
    pub const Wait: Self = Self(8);
    pub const Cell: Self = Self(9);
    pub const Crosshair: Self = Self(10);
    pub const Text: Self = Self(11);
    pub const VerticalText: Self = Self(12);
    pub const Alias: Self = Self(13);
    pub const Copy: Self = Self(14);
    pub const Move: Self = Self(15);
    pub const NoDrop: Self = Self(16);
    pub const NotAllowed: Self = Self(17);
    pub const Grab: Self = Self(18);
    pub const Grabbing: Self = Self(19);
    pub const AllScroll: Self = Self(20);
    pub const ColResize: Self = Self(21);
    pub const RowResize: Self = Self(22);
    pub const NResize: Self = Self(23);
    pub const EResize: Self = Self(24);
    pub const SResize: Self = Self(25);
    pub const WResize: Self = Self(26);
    pub const NeResize: Self = Self(27);
    pub const NwResize: Self = Self(28);
    pub const SeResize: Self = Self(29);
    pub const SwResize: Self = Self(30);
    pub const EwResize: Self = Self(31);
    pub const NsResize: Self = Self(32);
    pub const NeswResize: Self = Self(33);
    pub const NwseResize: Self = Self(34);
    pub const ZoomIn: Self = Self(35);
    pub const ZoomOut: Self = Self(36);
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiUserSelect(pub u32);
impl UiUserSelect {
    pub const Auto: Self = Self(0);
    pub const None: Self = Self(1);
    pub const Text: Self = Self(2);
    pub const All: Self = Self(3);
    pub const Contain: Self = Self(4);
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiPointerFlags(pub u32);
impl UiPointerFlags {
    pub const None: Self = Self(0);
    pub const Editable: Self = Self(1);
    pub const PointerEventsNone: Self = Self(2);
}
impl core::ops::BitOr for UiPointerFlags { type Output = Self; fn bitor(self, o: Self) -> Self { Self(self.0 | o.0) } }
impl core::ops::BitOrAssign for UiPointerFlags { fn bitor_assign(&mut self, o: Self) { self.0 |= o.0; } }
impl core::ops::BitAnd for UiPointerFlags { type Output = Self; fn bitand(self, o: Self) -> Self { Self(self.0 & o.0) } }
impl UiPointerFlags { pub fn has(self, o: Self) -> bool { self.0 & o.0 != 0 } }

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiMarginTrim(pub u32);
impl UiMarginTrim {
    pub const None: Self = Self(0);
    pub const BlockStart: Self = Self(1);
    pub const InlineEnd: Self = Self(2);
    pub const BlockEnd: Self = Self(4);
    pub const InlineStart: Self = Self(8);
    pub const Block: Self = Self(Self::BlockStart.0 | Self::BlockEnd.0);
    pub const Inline: Self = Self(Self::InlineStart.0 | Self::InlineEnd.0);
    pub const Fills: Self = Self(16);
    /// Additive in document ABI 52: a block through which percentage heights go up.
    pub const Passes: Self = Self(32);
    pub const WholeHeight: Self = Self(64);
    /// Additive in document ABI 52: an editing host, a line high with nothing in it.
    pub const LineIfEmpty: Self = Self(128);
}
impl core::ops::BitOr for UiMarginTrim { type Output = Self; fn bitor(self, o: Self) -> Self { Self(self.0 | o.0) } }
impl core::ops::BitOrAssign for UiMarginTrim { fn bitor_assign(&mut self, o: Self) { self.0 |= o.0; } }
impl core::ops::BitAnd for UiMarginTrim { type Output = Self; fn bitand(self, o: Self) -> Self { Self(self.0 & o.0) } }
impl UiMarginTrim { pub fn has(self, o: Self) -> bool { self.0 & o.0 != 0 } }

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiBoxFlags(pub u32);
impl UiBoxFlags {
    pub const None: Self = Self(0);
    pub const LaidOut: Self = Self(1);
    pub const Scrolls: Self = Self(2);
    pub const Fixed: Self = Self(4);
    pub const Inline: Self = Self(8);
}
impl core::ops::BitOr for UiBoxFlags { type Output = Self; fn bitor(self, o: Self) -> Self { Self(self.0 | o.0) } }
impl core::ops::BitOrAssign for UiBoxFlags { fn bitor_assign(&mut self, o: Self) { self.0 |= o.0; } }
impl core::ops::BitAnd for UiBoxFlags { type Output = Self; fn bitand(self, o: Self) -> Self { Self(self.0 & o.0) } }
impl UiBoxFlags { pub fn has(self, o: Self) -> bool { self.0 & o.0 != 0 } }

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiGridFlow(pub u32);
impl UiGridFlow {
    pub const Row: Self = Self(0);
    pub const Column: Self = Self(1);
    pub const Dense: Self = Self(2);
}
impl core::ops::BitOr for UiGridFlow { type Output = Self; fn bitor(self, o: Self) -> Self { Self(self.0 | o.0) } }
impl core::ops::BitOrAssign for UiGridFlow { fn bitor_assign(&mut self, o: Self) { self.0 |= o.0; } }
impl core::ops::BitAnd for UiGridFlow { type Output = Self; fn bitand(self, o: Self) -> Self { Self(self.0 & o.0) } }
impl UiGridFlow { pub fn has(self, o: Self) -> bool { self.0 & o.0 != 0 } }

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiGridLineKind(pub u32);
impl UiGridLineKind {
    pub const Auto: Self = Self(0);
    pub const Line: Self = Self(1);
    pub const Span: Self = Self(2);
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiTableLayout(pub u32);
impl UiTableLayout {
    pub const Auto: Self = Self(0);
    pub const Fixed: Self = Self(1);
    pub const TrackCollapsed: Self = Self(0x100);
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiBorderCollapse(pub u32);
impl UiBorderCollapse {
    pub const Separate: Self = Self(0);
    pub const Collapse: Self = Self(1);
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiCaptionSide(pub u32);
impl UiCaptionSide {
    pub const Top: Self = Self(0);
    pub const Bottom: Self = Self(1);
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiJustify(pub u32);
impl UiJustify {
    pub const Auto: Self = Self(0);
    pub const Normal: Self = Self(1);
    pub const Stretch: Self = Self(2);
    pub const Start: Self = Self(3);
    pub const End: Self = Self(4);
    pub const Center: Self = Self(5);
    pub const Baseline: Self = Self(6);
    pub const LastBaseline: Self = Self(7);
    pub const Safe: Self = Self(0x100);
    pub const Unsafe: Self = Self(0x200);
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiFlexDirection(pub u32);
impl UiFlexDirection {
    pub const Row: Self = Self(0);
    pub const RowReverse: Self = Self(1);
    pub const Column: Self = Self(2);
    pub const ColumnReverse: Self = Self(3);
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiFlexWrap(pub u32);
impl UiFlexWrap {
    pub const NoWrap: Self = Self(0);
    pub const Wrap: Self = Self(1);
    pub const WrapReverse: Self = Self(2);
    pub const Balance: Self = Self(3);
    pub const BalanceReverse: Self = Self(4);
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiJustifyContent(pub u32);
impl UiJustifyContent {
    pub const FlexStart: Self = Self(0);
    pub const FlexEnd: Self = Self(1);
    pub const Center: Self = Self(2);
    pub const SpaceBetween: Self = Self(3);
    pub const SpaceAround: Self = Self(4);
    pub const SpaceEvenly: Self = Self(5);
    pub const Stretch: Self = Self(6);
    pub const Baseline: Self = Self(7);
    pub const LastBaseline: Self = Self(8);
    pub const Safe: Self = Self(0x100);
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiAlign(pub u32);
impl UiAlign {
    pub const Auto: Self = Self(0);
    pub const FlexStart: Self = Self(1);
    pub const FlexEnd: Self = Self(2);
    pub const Center: Self = Self(3);
    pub const Stretch: Self = Self(4);
    pub const Baseline: Self = Self(5);
    pub const Normal: Self = Self(6);
    pub const LastBaseline: Self = Self(7);
    pub const Safe: Self = Self(0x100);
    pub const Unsafe: Self = Self(0x200);
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiAlignContent(pub u32);
impl UiAlignContent {
    pub const FlexStart: Self = Self(0);
    pub const FlexEnd: Self = Self(1);
    pub const Center: Self = Self(2);
    pub const Stretch: Self = Self(3);
    pub const SpaceBetween: Self = Self(4);
    pub const SpaceAround: Self = Self(5);
    pub const SpaceEvenly: Self = Self(6);
    pub const Baseline: Self = Self(7);
    pub const LastBaseline: Self = Self(8);
    pub const Safe: Self = Self(0x100);
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiFloat(pub u32);
impl UiFloat {
    pub const None: Self = Self(0);
    pub const Left: Self = Self(1);
    pub const Right: Self = Self(2);
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiContain(pub u32);
impl UiContain {
    pub const None: Self = Self(0);
    pub const InlineSize: Self = Self(1);
    pub const BlockSize: Self = Self(2);
    pub const Size: Self = Self(3);
    pub const HoldsAbsolutes: Self = Self(4);
    pub const HoldsFixed: Self = Self(8);
    pub const NoBaseline: Self = Self(16);
    pub const RubyColumn: Self = Self(32);
    pub const FirstLine: Self = Self(64);
    pub const Spaced: Self = Self(128);
    pub const Compressible: Self = Self(256);
    pub const Anonymous: Self = Self(512);
    pub const Settles: Self = Self(1024);
}
impl core::ops::BitOr for UiContain { type Output = Self; fn bitor(self, o: Self) -> Self { Self(self.0 | o.0) } }
impl core::ops::BitOrAssign for UiContain { fn bitor_assign(&mut self, o: Self) { self.0 |= o.0; } }
impl core::ops::BitAnd for UiContain { type Output = Self; fn bitand(self, o: Self) -> Self { Self(self.0 & o.0) } }
impl UiContain { pub fn has(self, o: Self) -> bool { self.0 & o.0 != 0 } }

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiTextDirection(pub u32);
impl UiTextDirection {
    pub const Ltr: Self = Self(0);
    pub const Rtl: Self = Self(1);
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiFontKerning(pub u32);
impl UiFontKerning {
    pub const Auto: Self = Self(0);
    pub const Normal: Self = Self(1);
    pub const None: Self = Self(2);
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiTextFlags(pub u32);
impl UiTextFlags {
    pub const None: Self = Self(0);
    pub const OverflowWrapBreakWord: Self = Self(1);
    pub const OverflowWrapAnywhere: Self = Self(2);
    pub const WordBreakBreakAll: Self = Self(1 << 2);
    pub const WordBreakKeepAll: Self = Self(2 << 2);
    pub const WordBreakBreakWord: Self = Self(3 << 2);
    pub const UnicodeBidiEmbed: Self = Self(1 << 4);
    pub const UnicodeBidiIsolate: Self = Self(2 << 4);
    pub const UnicodeBidiBidiOverride: Self = Self(3 << 4);
    pub const UnicodeBidiIsolateOverride: Self = Self(4 << 4);
    pub const UnicodeBidiPlaintext: Self = Self(5 << 4);
    pub const UnicodeBidiPlaintextAligned: Self = Self(6 << 4);
    /// Additive in document ABI 52: a box that gives its lines nothing of its own font where they hold none of its text.
    pub const Hollow: Self = Self(1 << 8);
    /// Additive in document ABI 52: CSS `text-fit`, and which of a text's spacings follow the size of its font.
    pub const FitGrow: Self = Self(1 << 9);
    pub const FitShrink: Self = Self(2 << 9);
    pub const FitPerLine: Self = Self(1 << 11);
    pub const FitPerLineAll: Self = Self(2 << 11);
    pub const LetterPercent: Self = Self(1 << 13);
    pub const WordPercent: Self = Self(1 << 14);
    pub const CombineUpright: Self = Self(1 << 18);
    pub const WrapBalance: Self = Self(1 << 19);
    pub const WrapPretty: Self = Self(2 << 19);
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiPaintFlags(pub u32);
impl UiPaintFlags {
    pub const None: Self = Self(0);
    pub const Outline: Self = Self(1);
    /// Document ABI 45: a stacking context for a reason the core does not see (isolation, opacity, a filter...).
    pub const StackingContext: Self = Self(2);
}

/// Where an inline-level box finds its baseline in its line (`LF_UI_BASELINE_*`, document ABI 45).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiBaselineFlags(pub u32);
impl UiBaselineFlags {
    pub const None: Self = Self(0);
    pub const IgnoresOverflow: Self = Self(1);
    pub const EdgeMargin: Self = Self(0);
    pub const EdgeBorder: Self = Self(2);
    pub const EdgeContent: Self = Self(4);
    pub const SourceAuto: Self = Self(0);
    pub const SourceFirst: Self = Self(8);
    pub const SourceLast: Self = Self(16);
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiWritingMode(pub u32);
impl UiWritingMode {
    pub const HorizontalTb: Self = Self(0);
    pub const VerticalRl: Self = Self(1);
    pub const VerticalLr: Self = Self(2);
    pub const SidewaysRl: Self = Self(3);
    pub const SidewaysLr: Self = Self(4);
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiClear(pub u32);
impl UiClear {
    pub const None: Self = Self(0);
    pub const Left: Self = Self(1);
    pub const Right: Self = Self(2);
    pub const Both: Self = Self(3);
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiPosition(pub u32);
impl UiPosition {
    pub const Relative: Self = Self(0);
    pub const Absolute: Self = Self(1);
    pub const Static: Self = Self(2);
    pub const Fixed: Self = Self(3);
    pub const Sticky: Self = Self(4);
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiOverflow(pub u32);
impl UiOverflow {
    pub const Visible: Self = Self(0);
    pub const Hidden: Self = Self(1);
    pub const Scroll: Self = Self(2);
    pub const Auto: Self = Self(3);
    pub const Clip: Self = Self(4);
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiBoxSizing(pub u32);
impl UiBoxSizing {
    pub const ContentBox: Self = Self(0);
    pub const BorderBox: Self = Self(1);
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiContentKind(pub u32);
impl UiContentKind {
    pub const None: Self = Self(0);
    pub const Measured: Self = Self(1);
    pub const Replaced: Self = Self(4);
    pub const Text: Self = Self(2);
    pub const Break: Self = Self(3);
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiWhiteSpace(pub u32);
impl UiWhiteSpace {
    pub const Normal: Self = Self(0);
    pub const NoWrap: Self = Self(1);
    pub const Pre: Self = Self(2);
    pub const PreWrap: Self = Self(3);
    pub const PreLine: Self = Self(4);
    pub const BreakSpaces: Self = Self(5);
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiTextAlign(pub u32);
impl UiTextAlign {
    pub const Start: Self = Self(0);
    pub const End: Self = Self(1);
    pub const Center: Self = Self(2);
    pub const Justify: Self = Self(3);
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiZIndexKind(pub u32);
impl UiZIndexKind {
    pub const Auto: Self = Self(0);
    pub const Integer: Self = Self(1);
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiVerticalAlign(pub u32);
impl UiVerticalAlign {
    pub const Baseline: Self = Self(0);
    pub const Sub: Self = Self(1);
    pub const Super: Self = Self(2);
    pub const TextTop: Self = Self(3);
    pub const TextBottom: Self = Self(4);
    pub const Middle: Self = Self(5);
    pub const Top: Self = Self(6);
    pub const Bottom: Self = Self(7);
    pub const Length: Self = Self(8);
    pub const Percent: Self = Self(9);
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiLineHeightUnit(pub u32);
impl UiLineHeightUnit {
    pub const Normal: Self = Self(0);
    pub const Number: Self = Self(1);
    pub const Length: Self = Self(2);
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiFocus(pub u32);
impl UiFocus {
    pub const None: Self = Self(0);
    pub const Focusable: Self = Self(1);
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiRole(pub u32);
impl UiRole {
    pub const None: Self = Self(0);
    pub const Button: Self = Self(1);
    pub const Checkbox: Self = Self(2);
    pub const Radio: Self = Self(3);
    pub const Switch: Self = Self(4);
    pub const Link: Self = Self(5);
    pub const Text: Self = Self(6);
    pub const TextField: Self = Self(7);
    pub const Heading: Self = Self(8);
    pub const Image: Self = Self(9);
    pub const List: Self = Self(10);
    pub const ListItem: Self = Self(11);
    pub const Group: Self = Self(12);
    pub const Dialog: Self = Self(13);
    pub const Slider: Self = Self(14);
    pub const ProgressBar: Self = Self(15);
    pub const Tab: Self = Self(16);
    pub const TabList: Self = Self(17);
    pub const TabPanel: Self = Self(18);
    pub const Menu: Self = Self(19);
    pub const MenuItem: Self = Self(20);
    pub const ScrollArea: Self = Self(21);
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiAccess(pub u32);
impl UiAccess {
    pub const None: Self = Self(0);
    pub const Disabled: Self = Self(1 << 0);
    pub const Checked: Self = Self(1 << 1);
    pub const Mixed: Self = Self(1 << 2);
    pub const Selected: Self = Self(1 << 3);
    pub const Expandable: Self = Self(1 << 4);
    pub const Expanded: Self = Self(1 << 5);
    pub const Hidden: Self = Self(1 << 6);
    pub const ReadOnly: Self = Self(1 << 7);
    pub const Required: Self = Self(1 << 8);
    pub const Focusable: Self = Self(1 << 16);
    pub const Focused: Self = Self(1 << 17);
}
impl core::ops::BitOr for UiAccess { type Output = Self; fn bitor(self, o: Self) -> Self { Self(self.0 | o.0) } }
impl core::ops::BitOrAssign for UiAccess { fn bitor_assign(&mut self, o: Self) { self.0 |= o.0; } }
impl core::ops::BitAnd for UiAccess { type Output = Self; fn bitand(self, o: Self) -> Self { Self(self.0 & o.0) } }
impl UiAccess { pub fn has(self, o: Self) -> bool { self.0 & o.0 != 0 } }

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct UiLengthUnit(pub u32);
impl UiLengthUnit {
    pub const Auto: Self = Self(0);
    pub const Points: Self = Self(1);
    pub const Percent: Self = Self(2);
    pub const MinContent: Self = Self(3);
    pub const MaxContent: Self = Self(4);
    pub const FitContent: Self = Self(5);
    pub const Stretch: Self = Self(6);
    pub const Calc: Self = Self(7);
    pub const Min: Self = Self(8);
    pub const Max: Self = Self(9);
    pub const Clamp: Self = Self(10);
    pub const Size: Self = Self(11);
}

/// `lf_ui_style`, as the C# `UiStyle` lays it out (document ABI 45: 976 bytes).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct UiStyle {
    pub display: UiDisplay,
    pub direction: UiFlexDirection,
    pub wrap: UiFlexWrap,
    pub justify_content: UiJustifyContent,
    pub align_items: UiAlign,
    pub align_self: UiAlign,
    pub align_content: UiAlignContent,
    pub position: UiPosition,
    pub overflow: UiOverflow,
    pub box_sizing: UiBoxSizing,
    pub order: i32,
    pub rgba: u32,
    pub grow: f64,
    pub shrink: f64,
    pub aspect_ratio: f64,
    pub basis: UiLength,
    pub width: UiLength,
    pub height: UiLength,
    pub min_width: UiLength,
    pub min_height: UiLength,
    pub max_width: UiLength,
    pub max_height: UiLength,
    pub row_gap: UiLength,
    pub column_gap: UiLength,
    pub padding: UiEdgeLengths,
    pub margin: UiEdgeLengths,
    pub inset: UiEdgeLengths,
    pub border: UiEdges,
    pub content_kind: UiContentKind,
    pub justify_items: UiJustify,
    pub content: u64,
    pub border_rgba: u32,
    pub text_rgba: u32,
    pub radii: UiCorners,
    pub font: u32,
    pub text_offset: u32,
    pub text_length: u32,
    pub justify_self: UiJustify,
    pub font_size: f64,
    pub line_height: f64,
    pub letter_spacing: f64,
    pub focus: UiFocus,
    pub tab_index: i32,
    pub role: UiRole,
    pub access: UiAccess,
    pub label_offset: u32,
    pub label_length: u32,
    pub scrollbar_width: f64,
    pub white_space: UiWhiteSpace,
    pub text_align: UiTextAlign,
    pub line_height_unit: UiLineHeightUnit,
    pub zindex_kind: UiZIndexKind,
    pub zindex: i32,
    pub vertical_align: UiVerticalAlign,
    pub vertical_align_value: f64,
    pub table_layout: UiTableLayout,
    pub border_collapse: UiBorderCollapse,
    pub border_spacing_x: f64,
    pub border_spacing_y: f64,
    pub caption_side: UiCaptionSide,
    pub column_span: u32,
    pub row_span: u32,
    pub text_direction: UiTextDirection,
    pub grid_template_columns_offset: u32,
    pub grid_template_columns_length: u32,
    pub grid_template_rows_offset: u32,
    pub grid_template_rows_length: u32,
    pub grid_template_areas_offset: u32,
    pub grid_template_areas_length: u32,
    pub grid_auto_columns_offset: u32,
    pub grid_auto_columns_length: u32,
    pub grid_auto_rows_offset: u32,
    pub grid_auto_rows_length: u32,
    pub grid_auto_flow: UiGridFlow,
    pub paint_flags: UiPaintFlags,
    pub grid_row_start: UiGridLine,
    pub grid_row_end: UiGridLine,
    pub grid_column_start: UiGridLine,
    pub grid_column_end: UiGridLine,
    pub cursor: UiCursor,
    pub cursor_image: u32,
    pub user_select: UiUserSelect,
    pub pointer: UiPointerFlags,
    pub margin_trim: UiMarginTrim,
    pub writing_mode: UiWritingMode,
    pub float: UiFloat,
    pub clear: UiClear,
    pub contain: UiContain,
    pub line_clamp: u32,
    pub contain_intrinsic_width: UiLength,
    pub contain_intrinsic_height: UiLength,
    pub transform: UiTransform,
    pub text_indent: UiLength,
    pub word_spacing: f64,
    pub font_kerning: UiFontKerning,
    pub text_flags: UiTextFlags,
    pub orphans: u16,
    pub widows: u16,
    pub baseline_flags: UiBaselineFlags,
    pub radii_y: UiCorners,
}
const _: () = assert!(core::mem::size_of::<UiStyle>() == 976);
const _: () = assert!(core::mem::offset_of!(UiStyle, orphans) == 936);
const _: () = assert!(core::mem::offset_of!(UiStyle, widows) == 938);
const _: () = assert!(core::mem::offset_of!(UiStyle, baseline_flags) == 940);
const _: () = assert!(core::mem::offset_of!(UiStyle, radii_y) == 944);
const _: () = assert!(core::mem::offset_of!(UiStyle, paint_flags) == 684);
const _: () = assert!(core::mem::offset_of!(UiStyle, text_flags) == 932);
const _: () = assert!(core::mem::offset_of!(UiStyle, transform) == 824);

impl UiStyle {
    /// Its negative zeros made positive: .NET compares doubles so (-0.0 equals 0.0), and the C# compiler shares equal
    /// styles by that equality (`LilyNode.SharingStyles`).
    pub fn zeroes_positive(&mut self) {
        if self.grow == 0.0 { self.grow = 0.0; }
        if self.shrink == 0.0 { self.shrink = 0.0; }
        if self.aspect_ratio == 0.0 { self.aspect_ratio = 0.0; }
        self.basis.zeroes_positive();
        self.width.zeroes_positive();
        self.height.zeroes_positive();
        self.min_width.zeroes_positive();
        self.min_height.zeroes_positive();
        self.max_width.zeroes_positive();
        self.max_height.zeroes_positive();
        self.row_gap.zeroes_positive();
        self.column_gap.zeroes_positive();
        self.padding.zeroes_positive();
        self.margin.zeroes_positive();
        self.inset.zeroes_positive();
        self.border.zeroes_positive();
        self.radii.zeroes_positive();
        self.radii_y.zeroes_positive();
        if self.font_size == 0.0 { self.font_size = 0.0; }
        if self.line_height == 0.0 { self.line_height = 0.0; }
        if self.letter_spacing == 0.0 { self.letter_spacing = 0.0; }
        if self.scrollbar_width == 0.0 { self.scrollbar_width = 0.0; }
        if self.vertical_align_value == 0.0 { self.vertical_align_value = 0.0; }
        if self.border_spacing_x == 0.0 { self.border_spacing_x = 0.0; }
        if self.border_spacing_y == 0.0 { self.border_spacing_y = 0.0; }
        self.contain_intrinsic_width.zeroes_positive();
        self.contain_intrinsic_height.zeroes_positive();
        self.transform.zeroes_positive();
        self.text_indent.zeroes_positive();
        if self.word_spacing == 0.0 { self.word_spacing = 0.0; }
    }
}

/// Each field of the record and where it starts, for diagnostics.
pub const STYLE_FIELDS: &[(&str, usize)] = &[
    ("display", core::mem::offset_of!(UiStyle, display)),
    ("direction", core::mem::offset_of!(UiStyle, direction)),
    ("wrap", core::mem::offset_of!(UiStyle, wrap)),
    ("justify_content", core::mem::offset_of!(UiStyle, justify_content)),
    ("align_items", core::mem::offset_of!(UiStyle, align_items)),
    ("align_self", core::mem::offset_of!(UiStyle, align_self)),
    ("align_content", core::mem::offset_of!(UiStyle, align_content)),
    ("position", core::mem::offset_of!(UiStyle, position)),
    ("overflow", core::mem::offset_of!(UiStyle, overflow)),
    ("box_sizing", core::mem::offset_of!(UiStyle, box_sizing)),
    ("order", core::mem::offset_of!(UiStyle, order)),
    ("rgba", core::mem::offset_of!(UiStyle, rgba)),
    ("grow", core::mem::offset_of!(UiStyle, grow)),
    ("shrink", core::mem::offset_of!(UiStyle, shrink)),
    ("aspect_ratio", core::mem::offset_of!(UiStyle, aspect_ratio)),
    ("basis", core::mem::offset_of!(UiStyle, basis)),
    ("width", core::mem::offset_of!(UiStyle, width)),
    ("height", core::mem::offset_of!(UiStyle, height)),
    ("min_width", core::mem::offset_of!(UiStyle, min_width)),
    ("min_height", core::mem::offset_of!(UiStyle, min_height)),
    ("max_width", core::mem::offset_of!(UiStyle, max_width)),
    ("max_height", core::mem::offset_of!(UiStyle, max_height)),
    ("row_gap", core::mem::offset_of!(UiStyle, row_gap)),
    ("column_gap", core::mem::offset_of!(UiStyle, column_gap)),
    ("padding", core::mem::offset_of!(UiStyle, padding)),
    ("margin", core::mem::offset_of!(UiStyle, margin)),
    ("inset", core::mem::offset_of!(UiStyle, inset)),
    ("border", core::mem::offset_of!(UiStyle, border)),
    ("content_kind", core::mem::offset_of!(UiStyle, content_kind)),
    ("justify_items", core::mem::offset_of!(UiStyle, justify_items)),
    ("content", core::mem::offset_of!(UiStyle, content)),
    ("border_rgba", core::mem::offset_of!(UiStyle, border_rgba)),
    ("text_rgba", core::mem::offset_of!(UiStyle, text_rgba)),
    ("radii", core::mem::offset_of!(UiStyle, radii)),
    ("font", core::mem::offset_of!(UiStyle, font)),
    ("text_offset", core::mem::offset_of!(UiStyle, text_offset)),
    ("text_length", core::mem::offset_of!(UiStyle, text_length)),
    ("justify_self", core::mem::offset_of!(UiStyle, justify_self)),
    ("font_size", core::mem::offset_of!(UiStyle, font_size)),
    ("line_height", core::mem::offset_of!(UiStyle, line_height)),
    ("letter_spacing", core::mem::offset_of!(UiStyle, letter_spacing)),
    ("focus", core::mem::offset_of!(UiStyle, focus)),
    ("tab_index", core::mem::offset_of!(UiStyle, tab_index)),
    ("role", core::mem::offset_of!(UiStyle, role)),
    ("access", core::mem::offset_of!(UiStyle, access)),
    ("label_offset", core::mem::offset_of!(UiStyle, label_offset)),
    ("label_length", core::mem::offset_of!(UiStyle, label_length)),
    ("scrollbar_width", core::mem::offset_of!(UiStyle, scrollbar_width)),
    ("white_space", core::mem::offset_of!(UiStyle, white_space)),
    ("text_align", core::mem::offset_of!(UiStyle, text_align)),
    ("line_height_unit", core::mem::offset_of!(UiStyle, line_height_unit)),
    ("zindex_kind", core::mem::offset_of!(UiStyle, zindex_kind)),
    ("zindex", core::mem::offset_of!(UiStyle, zindex)),
    ("vertical_align", core::mem::offset_of!(UiStyle, vertical_align)),
    ("vertical_align_value", core::mem::offset_of!(UiStyle, vertical_align_value)),
    ("table_layout", core::mem::offset_of!(UiStyle, table_layout)),
    ("border_collapse", core::mem::offset_of!(UiStyle, border_collapse)),
    ("border_spacing_x", core::mem::offset_of!(UiStyle, border_spacing_x)),
    ("border_spacing_y", core::mem::offset_of!(UiStyle, border_spacing_y)),
    ("caption_side", core::mem::offset_of!(UiStyle, caption_side)),
    ("column_span", core::mem::offset_of!(UiStyle, column_span)),
    ("row_span", core::mem::offset_of!(UiStyle, row_span)),
    ("text_direction", core::mem::offset_of!(UiStyle, text_direction)),
    ("grid_template_columns_offset", core::mem::offset_of!(UiStyle, grid_template_columns_offset)),
    ("grid_template_columns_length", core::mem::offset_of!(UiStyle, grid_template_columns_length)),
    ("grid_template_rows_offset", core::mem::offset_of!(UiStyle, grid_template_rows_offset)),
    ("grid_template_rows_length", core::mem::offset_of!(UiStyle, grid_template_rows_length)),
    ("grid_template_areas_offset", core::mem::offset_of!(UiStyle, grid_template_areas_offset)),
    ("grid_template_areas_length", core::mem::offset_of!(UiStyle, grid_template_areas_length)),
    ("grid_auto_columns_offset", core::mem::offset_of!(UiStyle, grid_auto_columns_offset)),
    ("grid_auto_columns_length", core::mem::offset_of!(UiStyle, grid_auto_columns_length)),
    ("grid_auto_rows_offset", core::mem::offset_of!(UiStyle, grid_auto_rows_offset)),
    ("grid_auto_rows_length", core::mem::offset_of!(UiStyle, grid_auto_rows_length)),
    ("grid_auto_flow", core::mem::offset_of!(UiStyle, grid_auto_flow)),
    ("paint_flags", core::mem::offset_of!(UiStyle, paint_flags)),
    ("grid_row_start", core::mem::offset_of!(UiStyle, grid_row_start)),
    ("grid_row_end", core::mem::offset_of!(UiStyle, grid_row_end)),
    ("grid_column_start", core::mem::offset_of!(UiStyle, grid_column_start)),
    ("grid_column_end", core::mem::offset_of!(UiStyle, grid_column_end)),
    ("cursor", core::mem::offset_of!(UiStyle, cursor)),
    ("cursor_image", core::mem::offset_of!(UiStyle, cursor_image)),
    ("user_select", core::mem::offset_of!(UiStyle, user_select)),
    ("pointer", core::mem::offset_of!(UiStyle, pointer)),
    ("margin_trim", core::mem::offset_of!(UiStyle, margin_trim)),
    ("writing_mode", core::mem::offset_of!(UiStyle, writing_mode)),
    ("float", core::mem::offset_of!(UiStyle, float)),
    ("clear", core::mem::offset_of!(UiStyle, clear)),
    ("contain", core::mem::offset_of!(UiStyle, contain)),
    ("line_clamp", core::mem::offset_of!(UiStyle, line_clamp)),
    ("contain_intrinsic_width", core::mem::offset_of!(UiStyle, contain_intrinsic_width)),
    ("contain_intrinsic_height", core::mem::offset_of!(UiStyle, contain_intrinsic_height)),
    ("transform", core::mem::offset_of!(UiStyle, transform)),
    ("text_indent", core::mem::offset_of!(UiStyle, text_indent)),
    ("word_spacing", core::mem::offset_of!(UiStyle, word_spacing)),
    ("font_kerning", core::mem::offset_of!(UiStyle, font_kerning)),
    ("text_flags", core::mem::offset_of!(UiStyle, text_flags)),
    ("orphans", core::mem::offset_of!(UiStyle, orphans)),
    ("widows", core::mem::offset_of!(UiStyle, widows)),
    ("baseline_flags", core::mem::offset_of!(UiStyle, baseline_flags)),
    ("radii_y", core::mem::offset_of!(UiStyle, radii_y)),
];
