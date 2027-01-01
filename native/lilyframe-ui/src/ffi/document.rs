//! Experimental C ABI for the retained document: one call per batch into caller-owned buffers.
//!
//! The library never retains a caller pointer. Every used range is checked for null, alignment,
//! size overflow and numeric overlap before it is touched; those checks cannot prove that memory is
//! live or accessible, which remains the caller's contract (see `include/lilyframe_ui.h`).

use std::cell::{Cell, UnsafeCell};
use std::ffi::c_void;
use std::mem::{forget, size_of};
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::slice;

use super::text::UiTextFont;
use super::{BUFFER_TOO_SMALL, INVALID_ARGUMENT, OK, PANIC, checked_range, overlaps};
use crate::flex::Direction;
use crate::flex::{ClipMarginEdge, OverflowClipMargin, ScrollbarGutter, MATH_PARAMS, MathKind, MathStyle, math_flags};
use crate::flex::Multicol;
use crate::flex::{BaselineEdge, BaselineSource, InlineBaseline, SizeBasis, SizeBound};
use crate::flex::{
    Align, AlignContent, Bound, BoxSizing, Clear, Display, EdgeLengths, Edges, FlexDirection, FlexWrap,
    Float, GridLine, GridStyle, Justify, JustifyAlign, JustifyContent, Length, MeasureAxis,
    MeasureMode, MeasureRequest, Overflow, Position, Size, TableStyle, VerticalAlign, WritingMode,
};

use crate::retained::grid_part;
use crate::retained::{
    AnchorError, Corners, Failure, GridText, KeyInput, Label, MAX_DOCUMENT_NODES, MAX_OPERATIONS,
    MAX_TEXT_BYTES, Measurer, Mutation, NodeId, NodeRef, PaintCommand, PaintGlyph, PaintSink,
    PointerInput, RetainedError, Role, SceneCommand, Strut, Style, StylePatch, Text, UiDocument,
    access, cursor, extras, fields, pointer_flags, semantic_fields, user_select,
};
use crate::text::{
    FitLines, FitScale, FontKerning, LineHeight, OverflowWrap, TextAlign, TextAlignLast, TextFit, TextIndent, TextJustify, TextOrientation, TextStyle, TextWrap, UnicodeBidi, WhiteSpace,
    WordBreak,
};

mod accessibility;
mod cssom;
mod keys;
mod pointer;
#[cfg(feature = "record")]
mod record;
mod tree;
pub use accessibility::lf_ui_document_read_accessibility;
pub use tree::lf_ui_document_read_tree;
pub use cssom::{
    lf_ui_document_inline_containing_block, lf_ui_document_sticky_room, lf_ui_hyphen, lf_ui_document_read_boxes, lf_ui_document_read_places, lf_ui_document_read_styles,
};
pub use cssom::{lf_ui_document_is_at, lf_ui_document_read_client_rects, lf_ui_document_read_parts};
pub use keys::{lf_ui_document_focused, lf_ui_document_key_events};
pub use pointer::{
    lf_ui_document_cursor_at, lf_ui_document_hit_test, lf_ui_document_node_states,
    lf_ui_document_pointer_events, lf_ui_document_scroll_states, lf_ui_document_set_scroll,
};

/// Version of the retained-document structures and exports, checked by `lf_ui_document_create`.
/// Version 2: nodes carry a flexbox style (`lf_ui_style`) and are laid out by the flex engine.
/// Version 3: a style can make its node a measured leaf, sized by the host's measure callback.
/// Version 4: paint (border color, corner radii, text color) and text leaves in styles, the batch's text passed to
/// `apply`, document fonts, and the display list (`lf_ui_document_read_paint`).
/// Version 5: input. Hit-testing follows the display list (clips, rounded corners, `display: none`);
/// pointer events gain press, release and click, and bubbling events their propagation paths
/// (`lf_ui_pointer_event` 80 bytes, a path buffer, `lf_ui_pointer_result` 24 bytes); node states.
/// Version 6: focus and keyboard. Styles gain a semantic block (focus and tab index, role and accessibility
/// states, a reserved label range; `lf_ui_style` 560 bytes) and operations a semantic field mask (`lf_ui_op` 648);
/// pointer batches report focus changes; key batches (`lf_ui_document_key_events`) route keys to the focus.
/// Version 7: accessibility. The label range of the semantic block names the node (`LF_UI_SEMANTIC_LABEL`), and
/// `lf_ui_document_read_accessibility` exports the accessibility tree.
/// Version 8: positioning. `LF_UI_POSITION_STATIC`: in flow, insets ignored, not a containing block; an absolute
/// box is laid out in its nearest positioned ancestor's padding box (or the root's).
/// Version 9: scrollbars. `lf_ui_style` gains `scrollbar_width` (568 bytes; `lf_ui_op` 656), under the overflow
/// mask: `overflow: scroll` reserves it on both axes, `auto` on an axis whose content overflows.
/// Version 10: block alignment. The two reserved words of `lf_ui_style` become `justify_items` (offset 444, under the
/// align-items mask) and `justify_self` (508, under align-self); `LF_UI_DISPLAY_FLOW_ROOT` is a block that starts a
/// formatting context.
/// Version 11: text. `white_space`, `text_align`, `line_height_unit` (a line height of 0 is no longer normal);
/// negative letter spacing (`lf_ui_style` 584 bytes, `lf_ui_op` 672).
/// Version 12: paint order. `z_index_kind` and `z_index` under the position mask (`lf_ui_style` 592 bytes,
/// `lf_ui_op` 680): the display list and hit-testing follow CSS 2 Appendix E's stacking order.
/// Version 13: inline formatting. `LF_UI_DISPLAY_INLINE`, `_INLINE_BLOCK` and `_INLINE_FLEX`; a block container lays
/// its inline-level children out in line boxes. `LF_UI_CONTENT_BREAK` is a forced line break; a container's text
/// fields (content `LF_UI_CONTENT_NONE`) are its strut and the alignment of its lines.
/// Version 14: `vertical-align`. The style's reserved word becomes `vertical_align` (`LF_UI_VERTICAL_ALIGN_*`) and
/// gains `vertical_align_value` (a length or a percentage), both under the align-self mask (`lf_ui_style` 600
/// bytes, `lf_ui_op` 688). `LF_UI_WHITE_SPACE_PRE`, `_PRE_WRAP`, `_PRE_LINE` and `_BREAK_SPACES`: spaces kept
/// or collapsed, newlines as forced breaks.
/// Version 15: tables. `LF_UI_DISPLAY_TABLE` to `_TABLE_COLUMN_GROUP`, and the style's table fields at its end under
/// the display mask: `table_layout`, `border_collapse`, `border_spacing_x`/`_y`, `caption_side`, `column_span`,
/// `row_span` (`lf_ui_style` 640 bytes, `lf_ui_op` 728).
/// Version 16: grids. `LF_UI_DISPLAY_GRID` and `_INLINE_GRID`; the style's grid fields at its end under the display
/// mask: a grid container's track lists, template areas and auto tracks as strings of the batch's text, its
/// `grid_auto_flow`, a grid item's four lines (`lf_ui_grid_line`); `LF_UI_JUSTIFY_STRETCH` (`lf_ui_style` 752
/// bytes, `lf_ui_op` 840).
/// Version 17: cursors. The style's `cursor` (`LF_UI_CURSOR_*`, inherited by the core), `cursor_image` (the host's
/// image), `user_select` (`LF_UI_USER_SELECT_*`) and `pointer` (`LF_UI_POINTER_*`: editable, `pointer-events:
/// none`) under the new semantics bit `LF_UI_SEMANTIC_POINTER` (`lf_ui_style` 768 bytes, `lf_ui_op` 856);
/// `lf_ui_document_cursor_at`.
/// Version 18: scrolling. `lf_ui_document_set_scroll` and `lf_ui_document_scroll_states` (`lf_ui_scroll`): a scroll
/// container's offset, clamped to its scrollable overflow; hit-testing, cursors, pointer events, the display list and
/// the accessibility tree see the boxes where they are drawn.
/// Version 19: `LF_UI_POSITION_FIXED` (3): out of flow in the root's padding box, a stacking context, moved by no
/// scroll offset and clipped by no ancestor but the root.
/// Version 20: `margin-trim`. The style's `margin_trim` (`LF_UI_MARGIN_TRIM_*` bits, under `LF_UI_FIELD_MARGIN`)
/// and a reserved word (`lf_ui_style` 776 bytes, `lf_ui_op` 864).
/// Version 21: floats. The style's `float_side` (`LF_UI_FLOAT_*`) and `clear` (`LF_UI_CLEAR_*`), under
/// `LF_UI_FIELD_POSITION` (`lf_ui_style` 784 bytes, `lf_ui_op` 872).
/// Version 22: `LF_UI_DISPLAY_CONTENTS` (19): no box of its own, its children in its place.
/// Version 23: the size keywords `LF_UI_LENGTH_MIN_CONTENT`, `_MAX_CONTENT`, `_FIT_CONTENT` and `_STRETCH` (3 to 6,
/// value zero) for the sizes, their limits and the flex basis.
/// Version 24: `LF_UI_ALIGN_NORMAL` (6) for `align-items` and `align-self`.
/// Version 25: `writing-mode`. The style's word at 772 (reserved since version 20) is `writing_mode`
/// (`LF_UI_WRITING_MODE_*`), under `LF_UI_FIELD_DISPLAY`.
/// Version 26: layout reads for an emulated DOM: `lf_ui_document_read_boxes` (`lf_ui_box`, the CSSOM View's boxes)
/// and `lf_ui_document_read_styles` (the styles as the host sent them).
/// Version 27: `direction`. The style's word at 636 (reserved since version 15) is `text_direction`
/// (`LF_UI_TEXT_DIRECTION_*`), under `LF_UI_FIELD_DISPLAY`.
/// Version 28: `LF_UI_ALIGN_LAST_BASELINE` (7) for `align-items` and `align-self`.
/// Version 29: size containment. The style's `contain` (`LF_UI_CONTAIN_*` bits), a reserved word and
/// `contain_intrinsic_width` and `_height` (points, or auto for none), under `LF_UI_FIELD_DISPLAY` (`lf_ui_style` 824
/// bytes, `lf_ui_op` 912).
/// Version 30: `LF_UI_POSITION_STICKY` (4).
/// Versions 31 to 36: see `include/lilyframe_ui.h`.
/// Version 37: transforms. The style's `transform` (ten doubles at its end, `lf_ui_style` 904 bytes, `lf_ui_op` 992),
/// under `LF_UI_FIELD_POSITION`: `retained::Transform`'s `a b c d e f ew fw eh fh`, all zero (or the identity) for
/// none. A transformed box is a stacking context; the display list and hit-testing draw it through its transformation
/// when it only moves and scales along the axes (the others are drawn untransformed for now). No layout changes.
/// Version 38: `text_indent` (904, a length: auto for none, points or a percentage) and `word_spacing` (920), under
/// `LF_UI_FIELD_CONTENT` (`lf_ui_style` 928 bytes, `lf_ui_op` 1016).
/// Version 39: `font_kerning` (928, `LF_UI_FONT_KERNING_*`) and a reserved zero word, under `LF_UI_FIELD_CONTENT`
/// (`lf_ui_style` 936 bytes, `lf_ui_op` 1024).
/// Version 40: a text's or strut's `font_size` may be 0 (CSS `font-size: 0`). No structure changes.
/// Version 41: `calc()` of a length and a percentage (`LF_UI_LENGTH_CALC`, `Length::Calc`), wherever a length is
/// taken but `text_indent`, the vertical-align value and `contain-intrinsic-size`. No structure changes.
/// Version 42 (MathML Core; 41 is the style's `text_flags` and calc lengths): `LF_UI_DISPLAY_MATH` (20) and
/// `LF_UI_DISPLAY_INLINE_MATH` (21); the operation's reserved word becomes `extras` (`LF_UI_EXTRA_*`: the fields
/// beside the style it sets) and `lf_ui_op` ends with an `lf_ui_math` (64 bytes, `lf_ui_op` 1088): a MathML box's
/// kind (`LF_UI_MATH_*`), flags and fourteen float parameters in points, set by an INSERT or a PATCH with
/// `LF_UI_EXTRA_MATH` (zero otherwise). The style is unchanged (936 bytes).
/// Version 43: a transformation equal to the identity is a transformation (`transform: scale(1)` is a stacking
/// context and contains absolute and fixed boxes); only all zero is none. The style's word at 684 (reserved since
/// version 16) is `paint_flags` (`LF_UI_PAINT_FLAG_*`), under `LF_UI_FIELD_RGBA`: `LF_UI_PAINT_FLAG_OUTLINE` gives the
/// node an `LF_UI_PAINT_OUTLINE` command (9) at its place in the paint order. No structure changes.
/// Version 44: multi-column layout. `lf_ui_op` ends with an `lf_ui_multicol` (32 bytes at 1088, `lf_ui_op` 1120), set
/// by an INSERT or a PATCH with `LF_UI_EXTRA_MULTICOL` (zero otherwise): a container's `column-count`, `column-width`,
/// `column-fill` and rule, a child's `column-span`, `break-inside` and breaks (`flex::Multicol`); the display list
/// gains `LF_UI_PAINT_COLUMN_RULE` (10). The style is unchanged (936 bytes).
/// Version 45: a block container's CSS Fragmentation 3 `orphans` and `widows` (936 and 938, `u16`, 0 for their
/// initial 2: the fewest of its lines the columns leave before a break between them and carry after it) and
/// `baseline_flags` (940, `LF_UI_BASELINE_*`: an inline-level box's baseline whatever its overflow, and the edge one is
/// synthesized from without one, as the user agent's style of Blink's buttons sets them), under
/// `LF_UI_FIELD_DISPLAY`; `radii_y` (944, the vertical radii of elliptical corners, under `LF_UI_FIELD_RADII`: a
/// corner's 0 takes its horizontal radius), `lf_ui_style` 976 bytes, `lf_ui_op` 1160 (`semantics` 1056, `extras`
/// 1060, `math` 1064, `multicol` 1128); the paint command's `radii_y` (104, `lf_ui_paint_command` 120 bytes), a
/// clip's radii each less its own side's border. `paint_flags` gains `LF_UI_PAINT_FLAG_STACKING_CONTEXT` (2, under
/// `LF_UI_FIELD_RGBA`): the node is a stacking context the core does not see (`isolation`, opacity, a filter...); and
/// a sticky box is one.
/// Version 46: `lf_ui_box` ends with the border box where it is drawn (`drawn_*` at 232, `lf_ui_box` 264 bytes),
/// through the box's and its ancestors' transformations (`NodeBoxes::drawn_box`); its `x`..`height` stay the box as
/// laid out with the scroll offsets.
/// Version 47: no member changes; 46 with the core's lot of ABI 45 as audited (`lily/core-abi45` ad6c5dc: a clip's
/// radii, orphans and widows in balanced columns, the stacking-context marker's hit tests, a flipped axis's radii).
/// Version 48: the core's lot of fields (`lily/core-text-align-last` 254c70d): text-align-last, overflow-y, collapsed
/// table tracks, `safe` alignment, content baselines, `flex-line-count`, `initial-letter`, in free bits and values of
/// existing words; no size changes.
/// Version 49: no member changes; the style's `contain` word's bit 8 (`LF_UI_CONTAIN_COMPRESSIBLE`, no CSS value) is a
/// form control whose inline size does not come from its content (`flex::Style::compressible`): with a percentage
/// `width`, its min-content width is nothing and its min-content contribution its border and padding.
/// Version 50: text-orientation and text-combine-upright (`text_flags` bits 16 to 18), column-height
/// (`lf_ui_multicol` 40 bytes, `lf_ui_op` 1168) and the flags column-wrap, avoid-break-before and -after, the
/// overflow word's scrollbar-gutter and overflow-clip-margin, `table_layout`'s hidden borders; with text ABI 3 (the
/// fonts' x-height).
/// Version 51: `min()`, `max()` and `clamp()` of a percentage and lengths (`LF_UI_LENGTH_MIN`, `_MAX` and `_CLAMP`,
/// `Length::Bounded`), wherever `calc()` is taken; a grid's track lists take the four functions. No structure changes.
/// Version 52: `shape-outside`. `lf_ui_op` ends with a string of the batch's text (`shape_offset` and `shape_length` at
/// 1168, `lf_ui_op` 1176), set by an INSERT or a PATCH of the display with `LF_UI_EXTRA_SHAPE` (zero otherwise): the shape
/// the lines beside a float keep to, as `flex::pass::shape` reads it. And `text-box-trim` and `text-box-edge`
/// (`LF_UI_TEXT_BOX_*`, in `margin_trim`), with text ABI 4 (the fonts' cap height). And, in `contain`, the containing
/// blocks a style makes for a reason the core does not see, and layout containment's lack of a baseline. And boxes seen in
/// depth: `lf_ui_op` ends with a second string (`depth_offset` and `depth_length` at 1176, `lf_ui_op` 1184), set by an
/// INSERT or a PATCH with `LF_UI_EXTRA_DEPTH` (zero otherwise; empty: a flat box), as `retained::space` reads it.
pub(crate) const DOCUMENT_ABI_VERSION: u32 = 52;

/// `LF_UI_MATH_*`: a MathML box's layout (0 is none: only with `LF_UI_EXTRA_MATH` unset).
const MATH_KINDS: [MathKind; 16] = [
    MathKind::Row,
    MathKind::Token,
    MathKind::Fraction,
    MathKind::Sub,
    MathKind::Sup,
    MathKind::SubSup,
    MathKind::Under,
    MathKind::Over,
    MathKind::UnderOver,
    MathKind::Sqrt,
    MathKind::Root,
    MathKind::Space,
    MathKind::Padded,
    MathKind::Table,
    MathKind::Bar,
    MathKind::Surd,
];

/// `lf_ui_math` (document ABI 42): a MathML box's layout; see [`crate::flex::MathStyle`].
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawMath {
    /// `LF_UI_MATH_*`, from 1 (row).
    pub kind: u32,
    /// `LF_UI_MATH_FLAG_*` (`flex::math_flags`).
    pub flags: u32,
    pub params: [f32; MATH_PARAMS],
}

/// A MathML box's layout from its raw record: a known kind, known flags, finite parameters.
fn decode_math(raw: &RawMath) -> Option<MathStyle> {
    let kind = *MATH_KINDS.get((raw.kind as usize).checked_sub(1)?)?;
    if raw.flags & !math_flags::ALL != 0 || raw.params.iter().any(|value| !value.is_finite()) {
        return None;
    }
    // Stored canonically (every zero +0), as styles are.
    let params = raw.params.map(|value| if value == 0.0 { 0.0 } else { value });
    Some(MathStyle {
        kind,
        flags: raw.flags,
        params,
    })
}

/// `lf_ui_multicol` (document ABI 44): a multi-column container's columns, or a box's place among them; see
/// [`crate::flex::Multicol`].
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawMulticol {
    /// `column-count`: 0 is auto, at most `Multicol::MAX_COUNT`.
    pub column_count: u32,
    /// `LF_UI_MULTICOL_*` (`flex::multicol_flags`).
    pub flags: u32,
    /// `column-width` in points, finite and not negative: 0 is auto.
    pub column_width: f64,
    /// `column-rule-width` in points, finite and not negative.
    pub rule_width: f64,
    pub rule_rgba: u32,
    /// `LF_UI_RULE_*` (`flex::column_rule`).
    pub rule_style: u32,
    /// `column-height` in points (document ABI 50), finite and not negative: 0 is auto.
    pub column_height: f64,
}

/// A box's columns from their raw record: a count within its limit, known flags and rule style, finite sizes not
/// below zero.
fn decode_multicol(raw: &RawMulticol) -> Option<Multicol> {
    // -0 is 0; NaN, negative, infinite and finite widths past the coordinate limit are refused by `is_valid` (audit of
    // 2026-11-25, A4: a rule 1e300 wide reached the display list as an infinite rectangle).
    let size = |value: f64| if value == 0.0 { 0.0 } else { value };
    let multicol = Multicol {
        count: raw.column_count,
        width: size(raw.column_width),
        flags: raw.flags,
        rule_width: size(raw.rule_width),
        rule_rgba: raw.rule_rgba,
        rule_style: raw.rule_style,
        height: size(raw.column_height),
    };
    multicol.is_valid().then_some(multicol)
}

/// An operation's fields beside its style: its math and its columns, each when `extras` says it sets it (an all-zero
/// record otherwise).
fn decode_extras(raw: &RawOperation) -> Option<(Option<MathStyle>, Option<Multicol>)> {
    if raw.extras & !extras::ALL != 0 {
        return None;
    }
    let math = if raw.extras & extras::MATH != 0 {
        Some(decode_math(&raw.math)?)
    } else if raw.math == RawMath::default() {
        None
    } else {
        return None;
    };
    let multicol = if raw.extras & extras::MULTICOL != 0 {
        Some(decode_multicol(&raw.multicol)?)
    } else if raw.multicol == RawMulticol::default() {
        None
    } else {
        return None;
    };
    Some((math, multicol))
}

/// `LF_UI_FONT_KERNING_*`: CSS `font-kerning`.
const FONT_KERNINGS: [FontKerning; 3] = [FontKerning::Auto, FontKerning::Normal, FontKerning::None];

/// `LF_UI_GRID_FLOW_*` (`DENSE` or-ed) and `LF_UI_GRID_LINE_*`.
const GRID_FLOW_COLUMN: u32 = 1;
const GRID_FLOW_DENSE: u32 = 2;
const GRID_LINE_AUTO: u32 = 0;
const GRID_LINE_LINE: u32 = 1;
const GRID_LINE_SPAN: u32 = 2;

/// `LF_UI_TABLE_LAYOUT_*`, `LF_UI_BORDER_*` and `LF_UI_CAPTION_*`.
const TABLE_LAYOUT_AUTO: u32 = 0;
const TABLE_LAYOUT_FIXED: u32 = 1;
/// `LF_UI_TABLE_TRACK_COLLAPSED`: `table_layout`'s bit 8.
const TABLE_TRACK_COLLAPSED: u32 = 1 << 8;
/// `LF_UI_BORDER_HIDDEN_*`: `table_layout`'s bits 12 to 15, a `border-style: hidden` side each (document ABI 50).
const TABLE_HIDDEN_BORDERS: u32 = 0xf << 12;
const BORDER_SEPARATE: u32 = 0;
const BORDER_COLLAPSE: u32 = 1;
const CAPTION_TOP: u32 = 0;
const CAPTION_BOTTOM: u32 = 1;
/// HTML's limits on `colspan` and `rowspan`.
const MAX_COLUMN_SPAN: u32 = 1000;
const MAX_ROW_SPAN: u32 = 65534;

const INVALID_COUNT: u32 = 2;
const INVALID_TREE: u32 = 3;
const INVALID_STYLE: u32 = 4;
const DEPTH_LIMIT: u32 = 5;
const GEOMETRY_LIMIT: u32 = 6;
const ALLOCATION_FAILED: u32 = 9;
const ABI_MISMATCH: u32 = 10;
const MALFORMED_OPERATION: u32 = 11;
const STALE_REVISION: u32 = 12;
const REVISION_EXHAUSTED: u32 = 13;
const DOCUMENT_EPOCH_EXHAUSTED: u32 = 14;
const NODE_LIMIT: u32 = 15;
const WORK_LIMIT: u32 = 16;
const INVALID_REFERENCE: u32 = 17;
const WRONG_DOCUMENT: u32 = 18;
const STALE_ID: u32 = 19;
const INVALID_PARENT: u32 = 20;
const INVALID_ANCHOR: u32 = 21;
const ROOT_OPERATION: u32 = 22;
const CYCLE: u32 = 23;
const GENERATION_EXHAUSTED: u32 = 24;
const DOCUMENT_POISONED: u32 = 25;
// 26..=28 are the pointer statuses (`pointer.rs`).
const MEASUREMENT_FAILED: u32 = 29;
const INVALID_MEASUREMENT: u32 = 30;
const REENTRANT_CALL: u32 = 31;
/// Shared with the text ABI: a font the document does not hold, or a null font.
const INVALID_FONT: u32 = 32;
/// `LF_UI_FONT_IN_USE`: a font to remove or replace is named by a node's text or strut.
const FONT_IN_USE: u32 = 37;
/// Shared with the text ABI: the batch's text is not UTF-8, or a text range does not fit it.
const INVALID_TEXT: u32 = 33;

/// `LF_UI_CONTENT_*`: whether a node is laid out by its style or measured by the host.
const CONTENT_NONE: u32 = 0;
const CONTENT_MEASURED: u32 = 1;
const CONTENT_TEXT: u32 = 2;
const CONTENT_BREAK: u32 = 3;
const CONTENT_REPLACED: u32 = 4;

/// `LF_UI_WHITE_SPACE_*`, in this order (`PRE` to `BREAK_SPACES` since document ABI 14).
const WHITE_SPACES: [WhiteSpace; 6] = [
    WhiteSpace::Normal,
    WhiteSpace::NoWrap,
    WhiteSpace::Pre,
    WhiteSpace::PreWrap,
    WhiteSpace::PreLine,
    WhiteSpace::BreakSpaces,
];

/// `LF_UI_TEXT_ALIGN_*`.
const TEXT_ALIGN_START: u32 = 0;
const TEXT_ALIGN_END: u32 = 1;
const TEXT_ALIGN_CENTER: u32 = 2;
const TEXT_ALIGN_JUSTIFY: u32 = 3;
/// `text_align`: its low byte is `text-align`, its bits 8 to 11 `text-align-last` (`LF_UI_TEXT_ALIGN_LAST_*`), its bits 12
/// to 15 `text-justify` (`LF_UI_TEXT_JUSTIFY_*`).
const TEXT_ALIGN_LAST_SHIFT: u32 = 8;
const TEXT_ALIGN_MASK: u32 = 0xff;
const TEXT_ALIGN_LASTS: [TextAlignLast; 5] = [
    TextAlignLast::Auto,
    TextAlignLast::Start,
    TextAlignLast::End,
    TextAlignLast::Center,
    TextAlignLast::Justify,
];
const TEXT_JUSTIFY_SHIFT: u32 = 12;
const TEXT_JUSTIFIES: [TextJustify; 6] = [
    TextJustify::Auto,
    TextJustify::None,
    TextJustify::InterWord,
    TextJustify::InterCharacter,
    TextJustify::RubyBetween,
    TextJustify::RubyAround,
];

/// `LF_UI_Z_INDEX_*`: whether `z_index` is `auto` or an integer.
const Z_INDEX_AUTO: u32 = 0;
const Z_INDEX_INTEGER: u32 = 1;

/// `LF_UI_VERTICAL_ALIGN_*`, in `VERTICAL_ALIGNS` order; `LENGTH` and `PERCENT` take `vertical_align_value`.
const VERTICAL_ALIGN_LENGTH: u32 = 8;
const VERTICAL_ALIGN_PERCENT: u32 = 9;
const VERTICAL_ALIGNS: [VerticalAlign; 8] = [
    VerticalAlign::Baseline,
    VerticalAlign::Sub,
    VerticalAlign::Super,
    VerticalAlign::TextTop,
    VerticalAlign::TextBottom,
    VerticalAlign::Middle,
    VerticalAlign::Top,
    VerticalAlign::Bottom,
];

/// `LF_UI_LINE_HEIGHT_*`: what `line_height` is.
const LINE_HEIGHT_NORMAL: u32 = 0;
const LINE_HEIGHT_NUMBER: u32 = 1;
const LINE_HEIGHT_LENGTH: u32 = 2;

/// `LF_UI_FOCUS_*`.
const FOCUS_NONE: u32 = 0;
const FOCUS_FOCUSABLE: u32 = 1;

/// `LF_UI_MEASURE_*`, in `LilyFrame.Layout`'s `MeasureMode` order.
const MEASURE_UNDEFINED: u32 = 0;
const MEASURE_EXACTLY: u32 = 1;
const MEASURE_AT_MOST: u32 = 2;
const MEASURE_MIN_CONTENT: u32 = 3;

const OP_INSERT: u32 = 1;
const OP_PATCH: u32 = 2;
const OP_MOVE: u32 = 3;
const OP_REMOVE_SUBTREE: u32 = 4;

const REF_NONE: u32 = 0;
const REF_EXISTING: u32 = 1;
const REF_INSERTED: u32 = 2;

/// `LF_UI_LENGTH_*`: the unit of an `lf_ui_length`.
const LENGTH_AUTO: u32 = 0;
const LENGTH_POINTS: u32 = 1;
const LENGTH_PERCENT: u32 = 2;
const LENGTH_MIN_CONTENT: u32 = 3;
const LENGTH_MAX_CONTENT: u32 = 4;
const LENGTH_FIT_CONTENT: u32 = 5;
const LENGTH_STRETCH: u32 = 6;
/// Document ABI 41: `calc()` of a length and a percentage: the length in `value` (px), the percentage (0–100) as an
/// IEEE single's bits in `reserved`, both as Chromium keeps them (floats).
const LENGTH_CALC: u32 = 7;
/// Document ABI 51: `min()`, `max()` or `clamp()` of a percentage and lengths: the percentage as `LENGTH_CALC`'s, two
/// lengths (px) as IEEE singles in `value`'s bits, `px` in the low half and `limit` in the high one (`Length::Bounded`).
const LENGTH_MIN: u32 = 8;
const LENGTH_MAX: u32 = 9;
const LENGTH_CLAMP: u32 = 10;
/// Document ABI 52: `calc-size()` of a size keyword (`Length::CalcSize`), a size's or a limit's: in the unit's bits 8 to
/// 11 its basis (0 auto, 1 min-content, 2 max-content, 3 fit-content, 4 stretch), in bits 12 to 15 its bound (0 none,
/// 1 min(), 2 max()); `times` and `px` as IEEE singles in `value`'s bits, low half first, `percent` in `reserved`.
const LENGTH_SIZE: u32 = 11;
const SIZE_BASES: [SizeBasis; 5] =
    [SizeBasis::Auto, SizeBasis::MinContent, SizeBasis::MaxContent, SizeBasis::FitContent, SizeBasis::Stretch];
const SIZE_BOUNDS: [SizeBound; 3] = [SizeBound::None, SizeBound::Min, SizeBound::Max];

const SCENE_INSERT: u32 = 1;
const SCENE_REMOVE: u32 = 2;
const SCENE_MOVE: u32 = 3;
const SCENE_UPDATE: u32 = 4;

const NO_OPERATION: u32 = u32::MAX;

/// `LF_UI_PAINT_*`: display-list command kinds.
const PAINT_FILL: u32 = 1;
const PAINT_BORDER: u32 = 2;
const PAINT_TEXT: u32 = 3;
const PAINT_CONTENT: u32 = 4;
const PAINT_PUSH_CLIP: u32 = 5;
const PAINT_POP_CLIP: u32 = 6;
/// Document ABI 37: a transformation pushed (its matrix's `a b c d` in `radii` top left, top right, bottom right,
/// bottom left; `e f` in `rect.x`, `rect.y`), and popped.
const PAINT_PUSH_TRANSFORM: u32 = 7;
const PAINT_POP_TRANSFORM: u32 = 8;
/// `LF_UI_PAINT_PLANE*` (document ABI 52), a `PAINT_PUSH_TRANSFORM`'s flags: a plane seen in depth (its map's x and y rows as
/// a matrix's, its w row in `border`, its z row in `radii_y`, of points measured from `rect.width`, `rect.height`), in the
/// 3D rendering context of the plane it comes in.
const PAINT_PLANE: u32 = 1;
const PAINT_PLANE_INSIDE: u32 = 2;
/// Document ABI 43: a node's outline, where Chromium paints it; `rect` is its border box, the host draws the ring.
const PAINT_OUTLINE: u32 = 9;
/// Document ABI 44: a rule between two columns of a multi-column container (`node`): `rect` the rule, `rgba` its colour,
/// `content` its `LF_UI_RULE_*` style.
const PAINT_COLUMN_RULE: u32 = 10;
/// `LF_UI_PAINT_FLAG_OUTLINE` (document ABI 43), in the style's `paint_flags`: the node has an outline.
pub(crate) const PAINT_FLAG_OUTLINE: u32 = 1;
/// `LF_UI_PAINT_FLAG_STACKING_CONTEXT` (document ABI 45): the node is a stacking context for a reason the core does
/// not see (`retained::Style::stacking_context`).
pub(crate) const PAINT_FLAG_STACKING_CONTEXT: u32 = 2;
/// The style's `baseline_flags` (document ABI 45, `flex::InlineBaseline`): `LF_UI_BASELINE_IGNORES_OVERFLOW`, and in
/// bits 1 and 2 `LF_UI_BASELINE_EDGE_*` (margin 0, border, content; 3 is malformed); in bits 3 and 4
/// `LF_UI_BASELINE_SOURCE_*` (document ABI 52: auto 0, first, last; 3 is malformed).
pub(crate) const BASELINE_IGNORES_OVERFLOW: u32 = 1;
pub(crate) const BASELINE_EDGE_BORDER: u32 = 2;
pub(crate) const BASELINE_EDGE_CONTENT: u32 = 4;
const BASELINE_EDGE: u32 = BASELINE_EDGE_BORDER | BASELINE_EDGE_CONTENT;
pub(crate) const BASELINE_SOURCE_FIRST: u32 = 8;
pub(crate) const BASELINE_SOURCE_LAST: u32 = 16;
const BASELINE_SOURCE: u32 = BASELINE_SOURCE_FIRST | BASELINE_SOURCE_LAST;

/// How an inline-level box finds its baseline, from the style's `baseline_flags`: known bits, a known edge and source.
fn inline_baseline(flags: u32) -> Option<InlineBaseline> {
    if flags & !(BASELINE_IGNORES_OVERFLOW | BASELINE_EDGE | BASELINE_SOURCE) != 0 {
        return None;
    }
    let edge = match flags & BASELINE_EDGE {
        0 => BaselineEdge::Margin,
        BASELINE_EDGE_BORDER => BaselineEdge::Border,
        BASELINE_EDGE_CONTENT => BaselineEdge::Content,
        _ => return None,
    };
    let source = match flags & BASELINE_SOURCE {
        0 => BaselineSource::Auto,
        BASELINE_SOURCE_FIRST => BaselineSource::First,
        BASELINE_SOURCE_LAST => BaselineSource::Last,
        _ => return None,
    };
    Some(InlineBaseline {
        ignores_overflow: flags & BASELINE_IGNORES_OVERFLOW != 0,
        edge,
        source,
    })
}

/// The style's `baseline_flags` for `baseline`, the inverse of [`inline_baseline`].
fn baseline_flags(baseline: InlineBaseline) -> u32 {
    u32::from(baseline.ignores_overflow)
        | match baseline.edge {
            BaselineEdge::Margin => 0,
            BaselineEdge::Border => BASELINE_EDGE_BORDER,
            BaselineEdge::Content => BASELINE_EDGE_CONTENT,
        }
        | match baseline.source {
            BaselineSource::Auto => 0,
            BaselineSource::First => BASELINE_SOURCE_FIRST,
            BaselineSource::Last => BASELINE_SOURCE_LAST,
        }
}

/// `orphans` or `widows` from the style: 0 is the initial 2.
fn lines_kept(raw: u16) -> u16 {
    if raw == 0 { 2 } else { raw }
}

/// `lf_ui_node_id`: all-zero means "no node".
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RawNodeId {
    pub document: u64,
    pub slot: u32,
    pub generation: u32,
}

/// `lf_ui_node_ref`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct RawNodeRef {
    pub kind: u32,
    pub operation: u32,
    pub id: RawNodeId,
}

/// `lf_ui_length`: `LF_UI_LENGTH_AUTO` (value and reserved zero), `_POINTS` or `_PERCENT` (0–100).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawLength {
    pub unit: u32,
    pub reserved: u32,
    pub value: f64,
}

/// `lf_ui_edge_lengths`: padding, margin or inset.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawEdgeLengths {
    pub left: RawLength,
    pub top: RawLength,
    pub right: RawLength,
    pub bottom: RawLength,
}

/// `lf_ui_edges`: border widths in points.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawEdges {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

/// `lf_ui_corners`: corner radii in points.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawCorners {
    pub top_left: f64,
    pub top_right: f64,
    pub bottom_right: f64,
    pub bottom_left: f64,
}

/// `lf_ui_style`: a node's flexbox style and paint, and its content. Enumerations use the `LF_UI_*` tags of the
/// header, numbered as `LilyFrame.Layout` declares them.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawStyle {
    pub display: u32,
    pub direction: u32,
    pub wrap: u32,
    pub justify_content: u32,
    pub align_items: u32,
    pub align_self: u32,
    pub align_content: u32,
    pub position: u32,
    pub overflow: u32,
    pub box_sizing: u32,
    pub order: i32,
    pub rgba: u32,
    pub grow: f64,
    pub shrink: f64,
    /// Width / height; the all-zero bit pattern means none. Below zero, the ratio without its sign, of the content box
    /// whatever `box_sizing` (a picture's natural ratio).
    pub aspect_ratio: f64,
    pub basis: RawLength,
    pub width: RawLength,
    pub height: RawLength,
    pub min_width: RawLength,
    pub min_height: RawLength,
    pub max_width: RawLength,
    pub max_height: RawLength,
    pub row_gap: RawLength,
    pub column_gap: RawLength,
    pub padding: RawEdgeLengths,
    pub margin: RawEdgeLengths,
    pub inset: RawEdgeLengths,
    pub border: RawEdges,
    /// `LF_UI_CONTENT_*`: `NONE` (laid out by its style), `MEASURED` (a leaf the host sizes) or `TEXT`.
    pub content_kind: u32,
    pub justify_items: u32,
    /// For a measured leaf, the host's key for its content; zero otherwise.
    pub content: u64,
    pub border_rgba: u32,
    pub text_rgba: u32,
    pub radii: RawCorners,
    /// A text leaf: a document font (from 1), its string's bytes in the batch's text, and how it is set; zero
    /// otherwise.
    pub font: u32,
    pub text_offset: u32,
    pub text_length: u32,
    pub justify_self: u32,
    pub font_size: f64,
    pub line_height: f64,
    pub letter_spacing: f64,
    /// `LF_UI_FOCUS_*` and, for a focusable node, its sequential index.
    pub focus: u32,
    pub tab_index: i32,
    /// `LF_UI_ROLE_*` and `LF_UI_ACCESS_*` bits.
    pub role: u32,
    pub access: u32,
    /// The accessible name's bytes in the batch's text (length 0: none).
    pub label_offset: u32,
    pub label_length: u32,
    pub scrollbar_width: f64,
    /// A text leaf's `LF_UI_WHITE_SPACE_*`, `LF_UI_TEXT_ALIGN_*` and `LF_UI_LINE_HEIGHT_*` (what `line_height`
    /// is); zero otherwise.
    pub white_space: u32,
    pub text_align: u32,
    pub line_height_unit: u32,
    /// `LF_UI_Z_INDEX_*` and, for an integer, `z_index` (zero for `auto`).
    pub z_index_kind: u32,
    pub z_index: i32,
    /// `LF_UI_VERTICAL_ALIGN_*` and, for a length or a percentage, its value (+0.0 for the keywords).
    pub vertical_align: u32,
    pub vertical_align_value: f64,
    /// A table's `LF_UI_TABLE_LAYOUT_*`, `LF_UI_BORDER_*` and border spacing; a caption's `LF_UI_CAPTION_*`; a
    /// cell's spans (a column's or column group's `span`); zero elsewhere.
    pub table_layout: u32,
    pub border_collapse: u32,
    pub border_spacing_x: f64,
    pub border_spacing_y: f64,
    pub caption_side: u32,
    pub column_span: u32,
    pub row_span: u32,
    /// `LF_UI_TEXT_DIRECTION_*`, under `LF_UI_FIELD_DISPLAY` (document ABI 27).
    pub text_direction: u32,
    /// A grid container's strings in the batch's text, each an offset and a length (0 and 0 for none):
    /// `grid-template-columns`, `-rows`, `grid-template-areas`, `grid-auto-columns`, `-rows`.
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
    /// `LF_UI_GRID_FLOW_ROW` or `_COLUMN`, `_DENSE` or-ed.
    pub grid_auto_flow: u32,
    /// `LF_UI_PAINT_FLAG_*` bits (document ABI 43), under `LF_UI_FIELD_RGBA`: `PAINT_FLAG_OUTLINE`.
    pub paint_flags: u32,
    /// A grid item's `grid-row-start`, `-end`, `grid-column-start`, `-end`.
    pub grid_row_start: RawGridLine,
    pub grid_row_end: RawGridLine,
    pub grid_column_start: RawGridLine,
    pub grid_column_end: RawGridLine,
    /// `LF_UI_CURSOR_*` (`INHERIT`: the parent's), the host's image for it (0 for none), `LF_UI_USER_SELECT_*`, and
    /// `LF_UI_POINTER_*` bits, under `LF_UI_SEMANTIC_POINTER`.
    pub cursor: u32,
    pub cursor_image: u32,
    pub user_select: u32,
    pub pointer: u32,
    /// `LF_UI_MARGIN_TRIM_*` bits, under `LF_UI_FIELD_MARGIN`, and a reserved zero word.
    pub margin_trim: u32,
    /// `LF_UI_WRITING_MODE_*`, under `LF_UI_FIELD_DISPLAY` (document ABI 25).
    pub writing_mode: u32,
    /// `LF_UI_FLOAT_*` and `LF_UI_CLEAR_*`, under `LF_UI_FIELD_POSITION`.
    pub float_side: u32,
    pub clear: u32,
    /// `LF_UI_CONTAIN_*` bits and a reserved zero word, then `contain-intrinsic-size` (points, or auto for none),
    /// under `LF_UI_FIELD_DISPLAY` (document ABI 29).
    pub contain: u32,
    pub line_clamp: u32,
    pub contain_intrinsic_width: RawLength,
    pub contain_intrinsic_height: RawLength,
    /// The transformation (document ABI 37), under `LF_UI_FIELD_POSITION`: `retained::Transform`'s
    /// `a b c d e f ew fw eh fh`; all zero, or the identity, for none.
    pub transform: [f64; 10],
    /// A block container's `text-indent` (auto for none, points or a percentage, any sign) and a text's `word-spacing`
    /// (any sign), under `LF_UI_FIELD_CONTENT` (document ABI 38).
    pub text_indent: RawLength,
    pub word_spacing: f64,
    /// A text's `font-kerning` (`LF_UI_FONT_KERNING_*`, document ABI 39) and its `LF_UI_TEXT_FLAGS_*` (document ABI
    /// 41: `overflow-wrap` and `word-break`), under `LF_UI_FIELD_CONTENT`. Document ABI 52: `text-fit` in bits 9 to 14, its
    /// limit in `text_align`'s high half.
    pub font_kerning: u32,
    pub text_flags: u32,
    /// A block container's `orphans` and `widows` (0 for their initial 2) and how an inline-level box finds its
    /// baseline (`LF_UI_BASELINE_*`), under `LF_UI_FIELD_DISPLAY` (document ABI 45).
    pub orphans: u16,
    pub widows: u16,
    pub baseline_flags: u32,
    /// The vertical radii of elliptical corners, under `LF_UI_FIELD_RADII` (document ABI 45): a corner's 0 takes its
    /// horizontal radius (`radii`).
    pub radii_y: RawCorners,
}

/// `lf_ui_grid_line`: one end of a grid item's placement: `LF_UI_GRID_LINE_*`, an integer and a name in the batch's
/// text (offset and length; 0 and 0 for none).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RawGridLine {
    pub kind: u32,
    pub integer: i32,
    pub name_offset: u32,
    pub name_length: u32,
}

/// `lf_ui_paint_rect`: an absolute rectangle.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawPaintRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// `lf_ui_paint_corners`: corner radii.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawPaintCorners {
    pub top_left: f32,
    pub top_right: f32,
    pub bottom_right: f32,
    pub bottom_left: f32,
}

/// `lf_ui_paint_edges`: border widths.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawPaintEdges {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

/// `lf_ui_paint_command`: one display-list command; fields a kind does not use are zero.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawPaintCommand {
    pub kind: u32,
    pub rgba: u32,
    pub node: RawNodeId,
    pub rect: RawPaintRect,
    pub radii: RawPaintCorners,
    pub border: RawPaintEdges,
    pub content: u64,
    pub font: u32,
    pub first_glyph: u32,
    pub glyph_count: u32,
    pub font_size: f32,
    pub baseline: f32,
    /// PUSH_TRANSFORM: `LF_UI_PAINT_PLANE*` (document ABI 52).
    pub flags: u32,
    /// FILL, BORDER, PUSH_CLIP: the corners' vertical radii (document ABI 45; `radii` the horizontal ones).
    pub radii_y: RawPaintCorners,
}

/// `lf_ui_paint_glyph`: a character drawn with its origin at (x, its line's baseline).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawPaintGlyph {
    /// With `GLYPH_UPRIGHT` where it stands upright on a vertical line.
    pub codepoint: u32,
    pub x: f32,
}

/// `LF_UI_GLYPH_UPRIGHT`.
pub(crate) const GLYPH_UPRIGHT: u32 = 1 << 31;

/// `lf_ui_paint_info`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RawPaintInfo {
    pub document_revision: u64,
    pub scene_revision: u64,
    pub command_count: u32,
    pub glyph_count: u32,
    pub clip_depth: u32,
    pub reserved: u32,
}

/// `lf_ui_measure_axis`: `LF_UI_MEASURE_*` and, for `EXACTLY` and `AT_MOST`, a size.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawMeasureAxis {
    pub mode: u32,
    pub reserved: u32,
    pub size: f64,
}

/// `lf_ui_measure_request`: one measurement the document asks of its host.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawMeasureRequest {
    pub node: RawNodeId,
    pub content: u64,
    pub width: RawMeasureAxis,
    pub height: RawMeasureAxis,
}

/// `lf_ui_size`: the host's answer, the content box (no padding, border or margin).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawSize {
    pub width: f64,
    pub height: f64,
}

/// `lf_ui_measure_fn`: answers `count` requests into `sizes` and returns how many it answered.
pub type MeasureFn = unsafe extern "C" fn(
    context: *mut c_void,
    requests: *const RawMeasureRequest,
    count: u32,
    sizes: *mut RawSize,
) -> u32;

/// The host's measure callback as the document's [`Measurer`]: one request per call (see the header).
struct HostMeasurer {
    measure: MeasureFn,
    context: *mut c_void,
}

impl Measurer for HostMeasurer {
    fn measure(&mut self, node: NodeId, content: u64, request: MeasureRequest) -> Option<Size> {
        let axis = |axis: MeasureAxis| RawMeasureAxis {
            mode: match axis.mode {
                MeasureMode::Undefined => MEASURE_UNDEFINED,
                MeasureMode::Exactly => MEASURE_EXACTLY,
                MeasureMode::AtMost => MEASURE_AT_MOST,
                MeasureMode::MinContent => MEASURE_MIN_CONTENT,
            },
            reserved: 0,
            size: if axis.size == 0.0 { 0.0 } else { axis.size },
        };
        let raw = RawMeasureRequest {
            node: raw_id(Some(node)),
            content,
            width: axis(request.width),
            height: axis(request.height),
        };
        let mut size = RawSize::default();
        // SAFETY: the caller of `lf_ui_document_apply` passed a callable function for the call; the
        // request and the answer are live locals, valid for this one synchronous call.
        let answered = unsafe { (self.measure)(self.context, &raw, 1, &mut size) };
        (answered == 1).then_some(Size {
            width: size.width,
            height: size.height,
        })
    }
}

/// `lf_ui_op`: one mutation; every field an operation does not use must be zero.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct RawOperation {
    pub kind: u32,
    /// `LF_UI_FIELD_*`: the style fields an INSERT (all) or a PATCH (any subset) sets.
    pub fields: u32,
    pub target: RawNodeRef,
    pub parent: RawNodeRef,
    pub before: RawNodeRef,
    pub style: RawStyle,
    /// `LF_UI_SEMANTIC_*`: the semantic fields an INSERT (all) or a PATCH (any subset) sets.
    pub semantics: u32,
    /// `LF_UI_EXTRA_*` (document ABI 42): the fields beside the style an INSERT or a PATCH sets.
    pub extras: u32,
    /// A MathML box's layout, with `LF_UI_EXTRA_MATH` (document ABI 42).
    pub math: RawMath,
    /// A box's columns, with `LF_UI_EXTRA_MULTICOL` (document ABI 44).
    pub multicol: RawMulticol,
    /// A float's shape in the batch's text, with `LF_UI_EXTRA_SHAPE` (document ABI 52).
    pub shape_offset: u32,
    pub shape_length: u32,
    /// What the node is to depth, in the batch's text, with `LF_UI_EXTRA_DEPTH` (document ABI 52).
    pub depth_offset: u32,
    pub depth_length: u32,
}

/// `lf_ui_scene_command`: one display-list edit; unused fields are zero.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawSceneCommand {
    pub kind: u32,
    pub rgba: u32,
    pub node: RawNodeId,
    pub last: RawNodeId,
    pub after: RawNodeId,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// `lf_ui_scene_item`: one committed box in painter order.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawSceneItem {
    pub id: RawNodeId,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub rgba: u32,
    /// `LF_UI_SCENE_UNSEEN`.
    pub flags: u32,
}

/// `lf_ui_batch_result`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RawBatchResult {
    pub document_revision: u64,
    pub scene_revision: u64,
    pub error_node: RawNodeId,
    pub inserted_count: u32,
    pub command_count: u32,
    pub error_operation: u32,
    pub placed_count: u32,
}

/// `lf_ui_scene_info`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RawSceneInfo {
    pub document_revision: u64,
    pub scene_revision: u64,
    pub item_count: u32,
    pub reserved: u32,
}

const _: () = {
    assert!(size_of::<RawNodeId>() == 16);
    assert!(size_of::<RawNodeRef>() == 24);
    assert!(size_of::<RawLength>() == 16);
    assert!(size_of::<RawEdgeLengths>() == 64);
    assert!(size_of::<RawEdges>() == 32);
    assert!(std::mem::offset_of!(RawStyle, vertical_align_value) + 8 == 600);
    assert!(std::mem::offset_of!(RawStyle, vertical_align) == 588);
    assert!(std::mem::offset_of!(RawStyle, vertical_align_value) == 592);
    assert!(std::mem::offset_of!(RawStyle, z_index_kind) == 580);
    assert!(std::mem::offset_of!(RawStyle, z_index) == 584);
    assert!(std::mem::offset_of!(RawStyle, scrollbar_width) == 560);
    assert!(std::mem::offset_of!(RawStyle, white_space) == 568);
    assert!(std::mem::offset_of!(RawStyle, text_align) == 572);
    assert!(std::mem::offset_of!(RawStyle, line_height_unit) == 576);
    assert!(std::mem::offset_of!(RawStyle, focus) == 536);
    assert!(std::mem::offset_of!(RawStyle, label_offset) == 552);
    assert!(std::mem::offset_of!(RawStyle, border_rgba) == 456);
    assert!(std::mem::offset_of!(RawStyle, radii) == 464);
    assert!(std::mem::offset_of!(RawStyle, font) == 496);
    assert!(std::mem::offset_of!(RawStyle, font_size) == 512);
    assert!(std::mem::offset_of!(RawPaintCommand, rect) == 24);
    assert!(std::mem::offset_of!(RawPaintCommand, content) == 72);
    assert!(std::mem::offset_of!(RawPaintCommand, baseline) == 96);
    assert!(size_of::<RawPaintGlyph>() == 8);
    assert!(size_of::<RawPaintInfo>() == 32);
    assert!(std::mem::offset_of!(RawStyle, grow) == 48);
    assert!(std::mem::offset_of!(RawStyle, basis) == 72);
    assert!(std::mem::offset_of!(RawStyle, padding) == 216);
    assert!(std::mem::offset_of!(RawStyle, border) == 408);
    assert!(std::mem::offset_of!(RawStyle, content_kind) == 440);
    assert!(std::mem::offset_of!(RawStyle, content) == 448);
    assert!(size_of::<RawMeasureAxis>() == 16);
    assert!(size_of::<RawMeasureRequest>() == 56);
    assert!(std::mem::offset_of!(RawMeasureRequest, width) == 24);
    assert!(size_of::<RawSize>() == 16);
    assert!(size_of::<RawOperation>() == 1184);
    assert!(std::mem::offset_of!(RawOperation, shape_offset) == 1168);
    assert!(std::mem::offset_of!(RawOperation, depth_offset) == 1176);
    assert!(std::mem::offset_of!(RawOperation, multicol) == 1128);
    assert!(size_of::<RawMulticol>() == 40);
    assert!(std::mem::offset_of!(RawMulticol, column_width) == 8);
    assert!(std::mem::offset_of!(RawMulticol, rule_style) == 28);
    assert!(std::mem::offset_of!(RawOperation, semantics) == 1056);
    assert!(std::mem::offset_of!(RawOperation, extras) == 1060);
    assert!(std::mem::offset_of!(RawOperation, math) == 1064);
    assert!(size_of::<RawMath>() == 64);
    assert!(size_of::<RawStyle>() == 976);
    assert!(std::mem::offset_of!(RawStyle, radii_y) == 944);
    assert!(size_of::<RawPaintCommand>() == 120);
    assert!(std::mem::offset_of!(RawPaintCommand, radii_y) == 104);
    assert!(std::mem::offset_of!(RawStyle, orphans) == 936);
    assert!(std::mem::offset_of!(RawStyle, widows) == 938);
    assert!(std::mem::offset_of!(RawStyle, baseline_flags) == 940);
    assert!(std::mem::offset_of!(RawStyle, transform) == 824);
    assert!(std::mem::offset_of!(RawStyle, text_indent) == 904);
    assert!(std::mem::offset_of!(RawStyle, word_spacing) == 920);
    assert!(std::mem::offset_of!(RawStyle, font_kerning) == 928);
    assert!(std::mem::offset_of!(RawStyle, contain) == 784);
    assert!(std::mem::offset_of!(RawStyle, contain_intrinsic_width) == 792);
    assert!(std::mem::offset_of!(RawStyle, contain_intrinsic_height) == 808);
    assert!(DISPLAYS.len() == 22);
    assert!(std::mem::offset_of!(RawStyle, margin_trim) == 768);
    assert!(std::mem::offset_of!(RawStyle, float_side) == 776);
    assert!(std::mem::offset_of!(RawStyle, cursor) == 752);
    assert!(std::mem::offset_of!(RawStyle, pointer) == 764);
    assert!(std::mem::offset_of!(RawStyle, grid_template_columns_offset) == 640);
    assert!(std::mem::offset_of!(RawStyle, grid_template_areas_offset) == 656);
    assert!(std::mem::offset_of!(RawStyle, grid_auto_rows_length) == 676);
    assert!(std::mem::offset_of!(RawStyle, grid_auto_flow) == 680);
    assert!(std::mem::offset_of!(RawStyle, paint_flags) == 684);
    assert!(std::mem::offset_of!(RawStyle, grid_row_start) == 688);
    assert!(std::mem::offset_of!(RawStyle, grid_column_end) == 736);
    assert!(size_of::<RawGridLine>() == 16);
    assert!(std::mem::offset_of!(RawStyle, table_layout) == 600);
    assert!(std::mem::offset_of!(RawStyle, border_spacing_x) == 608);
    assert!(std::mem::offset_of!(RawStyle, caption_side) == 624);
    assert!(std::mem::offset_of!(RawStyle, row_span) == 632);
    assert!(std::mem::offset_of!(RawOperation, target) == 8);
    assert!(std::mem::offset_of!(RawOperation, style) == 80);
    assert!(size_of::<RawSceneCommand>() == 88);
    assert!(size_of::<RawSceneItem>() == 56);
    assert!(size_of::<RawBatchResult>() == 48);
    assert!(size_of::<RawSceneInfo>() == 24);
};

/// Opaque `lf_ui_document`. C callers must serialize all use and destruction of one document.
///
/// The state sits in an `UnsafeCell` beside a `busy` flag so that a call arriving while `apply`
/// runs the host's measure callback (on the same thread, through the same pointer) can read the
/// flag and be refused without ever forming a second reference to the state.
pub struct UiDocumentHandle {
    busy: Cell<bool>,
    state: UnsafeCell<DocumentState>,
}

pub(crate) struct DocumentState {
    pub(crate) document: UiDocument,
    /// Decoded operations, reused across batches.
    operations: Vec<Mutation>,
    /// What the batch says of depth, beside its operations (`retained::Depths`).
    depths: Vec<(u32, Label)>,
    /// Decoded pointer inputs, reused across batches.
    pointer_inputs: Vec<PointerInput>,
    /// Decoded key inputs, reused across batches.
    key_inputs: Vec<KeyInput>,
    /// Set after an unexpected panic; the document then refuses every call but destroy.
    poisoned: bool,
    #[cfg(test)]
    pub(crate) panic_while_staging: bool,
}

impl UiDocumentHandle {
    /// Release scratch storage after a burst of edits. No change to the live
    /// scene, its revision, the C ABI, or capacity reuse between active frames.
    pub fn trim_idle(&mut self) {
        if self.busy.get() {
            return;
        }
        let state = self.state.get_mut();
        if !state.poisoned {
            state.operations.clear();
            state.operations.shrink_to(64);
            state.document.trim_idle();
        }
    }

    /// Asks a node (its document, slot and generation) its tracks from the next batch on (`UiDocument::tell_tracks`): whether
    /// that batch lays it out for it.
    pub fn tell_tracks(&mut self, (document, slot, generation): (u64, u32, u32), asked: bool) -> bool {
        let node = NodeId::from_parts(document, slot, generation);
        !self.busy.get() && !self.state.get_mut().poisoned && self.state.get_mut().document.tell_tracks(node, asked)
    }

    /// The top and the bottom of all that is drawn of a node, given by its document, slot and generation, and of what is in it;
    /// None when that is not known, or not any more (`UiDocument::reach_of`).
    pub fn reach_of(&mut self, (document, slot, generation): (u64, u32, u32)) -> Option<(f64, f64)> {
        if self.busy.get() || self.state.get_mut().poisoned {
            return None;
        }
        self.state.get_mut().document.reach_of(NodeId::from_parts(document, slot, generation))
    }

    /// What it told of them (`UiDocument::told_tracks`).
    pub fn told_tracks(&mut self, (document, slot, generation): (u64, u32, u32)) -> Option<crate::flex::Told> {
        let node = NodeId::from_parts(document, slot, generation);
        if self.busy.get() || self.state.get_mut().poisoned {
            return None;
        }
        self.state.get_mut().document.told_tracks(node).cloned()
    }

    #[cfg(test)]
    pub(crate) fn state_mut(&mut self) -> &mut DocumentState {
        self.state.get_mut()
    }
}

/// The state of a document for one call, or `None` while `apply` is running its measure callback.
///
/// # Safety
/// `document` is a shape-checked pointer to a live handle, and the caller of the export
/// guarantees that no other thread uses it during the call.
unsafe fn enter<'a>(document: *mut UiDocumentHandle) -> Option<&'a mut DocumentState> {
    // SAFETY: a shared reference to the handle is sound even while `apply` holds the state:
    // the state is only ever reached through the `UnsafeCell`.
    let handle = unsafe { &*document };
    if handle.busy.get() {
        return None;
    }
    // SAFETY: not busy, so no other reference to the state exists (calls are serialized).
    Some(unsafe { &mut *handle.state.get() })
}

/// Marks a document busy for the duration of an `apply`, panics included.
struct Busy<'a>(&'a Cell<bool>);

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

/// Retained-document ABI version. This export cannot panic.
#[unsafe(no_mangle)]
pub extern "C" fn lf_ui_document_abi_version() -> u32 {
    DOCUMENT_ABI_VERSION
}

/// # Safety
/// `out_document` must be a live writable pointer slot, aligned and in one allocation.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_create(
    abi_version: u32,
    reserve: u32,
    out_document: *mut *mut UiDocumentHandle,
) -> u32 {
    if checked_range(out_document, 1).is_none() {
        return INVALID_ARGUMENT;
    }
    if abi_version != DOCUMENT_ABI_VERSION {
        return ABI_MISMATCH;
    }
    if reserve as usize > MAX_DOCUMENT_NODES {
        return INVALID_COUNT;
    }
    let result = catch_unwind(|| {
        let mut document = UiDocument::new()?;
        document.reserve(reserve as usize)?;
        Ok::<_, RetainedError>(Box::into_raw(Box::new(UiDocumentHandle {
            busy: Cell::new(false),
            state: UnsafeCell::new(DocumentState {
                document,
                operations: Vec::new(),
                depths: Vec::new(),
                pointer_inputs: Vec::new(),
                key_inputs: Vec::new(),
                poisoned: false,
                #[cfg(test)]
                panic_while_staging: false,
            }),
        })))
    });
    match result {
        Ok(Ok(document)) => {
            #[cfg(feature = "record")]
            record::created(document as usize);
            // SAFETY: caller provides a live writable pointer slot.
            unsafe { out_document.write(document) };
            OK
        }
        Ok(Err(error)) => status_of(error),
        Err(payload) => {
            forget(payload);
            PANIC
        }
    }
}

/// # Safety
/// Null is permitted. Otherwise pass exactly once the live pointer returned by create, with no
/// concurrent or future use. Must complete before unloading the module. A destroy from inside
/// the document's own measure callback is ignored: the document is still in use.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_destroy(document: *mut UiDocumentHandle) {
    if document.is_null() {
        return;
    }
    // SAFETY: a live handle (caller contract); a shared reference only reads the flag.
    if unsafe { &*document }.busy.get() {
        return;
    }
    #[cfg(feature = "record")]
    record::destroyed(document as usize);
    // SAFETY: caller guarantees unique ownership and no racing use; not inside `apply`.
    drop(unsafe { Box::from_raw(document) });
}

/// Apply one transaction and write its inserted identifiers and display-list edits.
///
/// # Safety
/// `document` must come from create and be exclusively owned for the call. Every non-empty range
/// must be live, initialized where read, writable where written, contained in one allocation,
/// disjoint from every other range and from document-owned storage, and not accessed concurrently.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_apply(
    document: *mut UiDocumentHandle,
    expected_revision: u64,
    operations: *const RawOperation,
    operation_count: u32,
    text: *const u8,
    text_length: u32,
    inserted: *mut RawNodeId,
    inserted_capacity: u32,
    commands: *mut RawSceneCommand,
    command_capacity: u32,
    measure: Option<MeasureFn>,
    measure_context: *mut c_void,
    out_result: *mut RawBatchResult,
) -> u32 {
    let Some(document_range) = checked_range(document, 1) else {
        return INVALID_ARGUMENT;
    };
    let Some(result_range) = checked_range(out_result, 1) else {
        return INVALID_ARGUMENT;
    };
    if overlaps(&document_range, &result_range) {
        return INVALID_ARGUMENT;
    }
    let count = operation_count as usize;
    // An over-long batch is reported as INVALID_COUNT without inspecting its input pointer.
    let used_input = if count <= MAX_OPERATIONS { count } else { 0 };
    let text_count = text_length as usize;
    let used_text = if text_count <= MAX_TEXT_BYTES {
        text_count
    } else {
        0
    };
    let (Some(input_range), Some(text_range), Some(inserted_range), Some(command_range)) = (
        optional_range(operations, used_input),
        optional_range(text, used_text),
        optional_range(inserted.cast_const(), inserted_capacity as usize),
        optional_range(commands.cast_const(), command_capacity as usize),
    ) else {
        return INVALID_ARGUMENT;
    };
    if !disjoint(&[
        Some(document_range),
        Some(result_range),
        input_range,
        text_range,
        inserted_range,
        command_range,
    ]) {
        return INVALID_ARGUMENT;
    }

    // SAFETY: shape-checked, disjoint from all caller buffers; the caller guarantees exclusive use.
    let Some(handle) = (unsafe { enter(document) }) else {
        // Called from this document's own measure callback: refused, and nothing else is read.
        let refused = RawBatchResult {
            error_operation: NO_OPERATION,
            ..RawBatchResult::default()
        };
        // SAFETY: shape-checked writable slot, disjoint from every other range.
        unsafe { out_result.write(refused) };
        return REENTRANT_CALL;
    };
    // SAFETY: as for `enter`; the flag is a `Cell` outside the state.
    let _busy = Busy(&unsafe { &*document }.busy);
    _busy.0.set(true);
    let mut report = Report::default();
    let bytes: &[u8] = if used_text == 0 {
        &[]
    } else {
        // SAFETY: checked shape; caller guarantees initialized, unmutated input for the call.
        unsafe { slice::from_raw_parts(text, used_text) }
    };
    let batch_text = std::str::from_utf8(bytes);
    let status = if handle.poisoned {
        DOCUMENT_POISONED
    } else if count > MAX_OPERATIONS || text_count > MAX_TEXT_BYTES {
        INVALID_COUNT
    } else if batch_text.is_err() {
        INVALID_TEXT
    } else {
        let batch_text = batch_text.unwrap_or_default();
        let input: &[RawOperation] = if count == 0 {
            &[]
        } else {
            // SAFETY: checked shape; caller guarantees initialized, unmutated input for the call.
            unsafe { slice::from_raw_parts(operations, count) }
        };
        let mut host = measure.map(|measure| HostMeasurer {
            measure,
            context: measure_context,
        });
        let outcome = catch_unwind(AssertUnwindSafe(|| {
            apply_checked(
                handle,
                expected_revision,
                input,
                batch_text,
                Output {
                    inserted,
                    inserted_capacity: inserted_capacity as usize,
                    commands,
                    command_capacity: command_capacity as usize,
                },
                host.as_mut().map(|host| host as &mut dyn Measurer),
                &mut report,
            )
        }));
        match outcome {
            Ok(status) => {
                #[cfg(feature = "record")]
                if status == OK {
                    record::applied(document as usize, input, batch_text);
                }
                status
            }
            Err(payload) => {
                forget(payload);
                handle.poisoned = true;
                handle.document.discard_staged();
                report = Report::default();
                PANIC
            }
        }
    };
    let result = RawBatchResult {
        document_revision: handle.document.document_revision(),
        scene_revision: handle.document.scene_revision(),
        error_node: report.error_node,
        inserted_count: report.inserted,
        command_count: report.commands,
        error_operation: report.error_operation,
        placed_count: report.placed,
    };
    // SAFETY: shape-checked writable slot, disjoint from every other range.
    unsafe { out_result.write(result) };
    status
}

/// Copy the committed painter-ordered scene into a caller buffer.
///
/// # Safety
/// As for `lf_ui_document_apply`: an exclusively owned document, live disjoint writable ranges.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_read_scene(
    document: *mut UiDocumentHandle,
    items: *mut RawSceneItem,
    item_capacity: u32,
    out_info: *mut RawSceneInfo,
) -> u32 {
    let Some(document_range) = checked_range(document, 1) else {
        return INVALID_ARGUMENT;
    };
    let Some(info_range) = checked_range(out_info, 1) else {
        return INVALID_ARGUMENT;
    };
    if overlaps(&document_range, &info_range) {
        return INVALID_ARGUMENT;
    }
    let Some(items_range) = optional_range(items.cast_const(), item_capacity as usize) else {
        return INVALID_ARGUMENT;
    };
    if !disjoint(&[Some(document_range), Some(info_range), items_range]) {
        return INVALID_ARGUMENT;
    }
    // SAFETY: shape-checked, disjoint; the caller guarantees exclusive use for the call.
    let Some(handle) = (unsafe { enter(document) }) else {
        // SAFETY: shape-checked writable slot, disjoint from every other range.
        unsafe { out_info.write(RawSceneInfo::default()) };
        return REENTRANT_CALL;
    };
    let mut info = RawSceneInfo {
        document_revision: handle.document.document_revision(),
        scene_revision: handle.document.scene_revision(),
        item_count: 0,
        reserved: 0,
    };
    let status = if handle.poisoned {
        DOCUMENT_POISONED
    } else {
        // Read the committed arena directly: no snapshot vector is built, nothing is allocated.
        let scene = handle.document.committed_scene();
        let count = scene.remaining();
        // Live count is bounded by MAX_DOCUMENT_NODES, which fits in u32.
        info.item_count = count as u32;
        if (item_capacity as usize) < count {
            BUFFER_TOO_SMALL
        } else {
            let any_unseen = handle.document.unseen_slots().next().is_some();
            for (index, rect) in scene.enumerate().take(count) {
                let item = RawSceneItem {
                    id: raw_id(Some(rect.id)),
                    x: rect.x,
                    y: rect.y,
                    width: rect.width,
                    height: rect.height,
                    rgba: rect.rgba,
                    flags: (any_unseen && handle.document.in_unseen(rect.id.slot())) as u32,
                };
                // SAFETY: index < len <= capacity; checked disjoint writable range.
                unsafe { items.add(index).write(item) };
            }
            OK
        }
    };
    // SAFETY: shape-checked writable slot, disjoint from every other range.
    unsafe { out_info.write(info) };
    status
}

/// Hold a text font for the document's text leaves and write its number (from 1) to `out_font`.
///
/// The document shares the font: destroying the font with `lf_ui_text_font_destroy` afterwards is allowed, and the
/// document keeps it until it is destroyed itself. The font must come from this loaded library.
///
/// # Safety
/// `document` exclusively owned for the call; `font` a live font from `lf_ui_text_font_create`; `out_font` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_add_font(
    document: *mut UiDocumentHandle,
    font: *const UiTextFont,
    out_font: *mut u32,
) -> u32 {
    let (Some(document_range), Some(out_range)) =
        (checked_range(document, 1), checked_range(out_font, 1))
    else {
        return INVALID_ARGUMENT;
    };
    if overlaps(&document_range, &out_range) {
        return INVALID_ARGUMENT;
    }
    // SAFETY: shape-checked writable slot.
    unsafe { out_font.write(0) };
    if checked_range(font, 1).is_none() {
        return INVALID_FONT;
    }
    // SAFETY: shape-checked, exclusively owned for the call.
    let Some(handle) = (unsafe { enter(document) }) else {
        return REENTRANT_CALL;
    };
    if handle.poisoned {
        return DOCUMENT_POISONED;
    }
    // SAFETY: the caller passes a live font of this library; it is only read.
    let shared = unsafe { &*font }.shared();
    #[cfg(feature = "record")]
    let recorded = std::sync::Arc::clone(&shared);
    match handle.document.add_font(shared) {
        Ok(number) => {
            #[cfg(feature = "record")]
            record::font(document as usize, &recorded);
            // SAFETY: shape-checked writable slot.
            unsafe { out_font.write(number) };
            OK
        }
        Err(error) => status_of(error),
    }
}

/// Stops holding the font numbered `font`, which no committed node's text or strut may name
/// (`LF_UI_FONT_IN_USE`); `lf_ui_document_add_font` gives its number out again. `LF_UI_INVALID_FONT` when no font has
/// that number.
///
/// # Safety
///
/// `document` must be a live handle from `lf_ui_document_create`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_remove_font(
    document: *mut UiDocumentHandle,
    font: u32,
) -> u32 {
    if checked_range(document, 1).is_none() {
        return INVALID_ARGUMENT;
    }
    // SAFETY: shape-checked, exclusively owned for the call.
    let Some(handle) = (unsafe { enter(document) }) else {
        return REENTRANT_CALL;
    };
    if handle.poisoned {
        return DOCUMENT_POISONED;
    }
    match handle.document.remove_font(font) {
        Ok(()) => {
            #[cfg(feature = "record")]
            record::font_removed(document as usize, font);
            OK
        }
        Err(error) => status_of(error),
    }
}

/// Holds `replacement` under the number of the font numbered `font`, which no committed node's text or strut may
/// name (`LF_UI_FONT_IN_USE`); the document drops its share of the font it held there. `LF_UI_INVALID_FONT` when no
/// font has that number, or for a null replacement.
///
/// # Safety
///
/// `document` must be a live handle from `lf_ui_document_create`; `replacement` a live font of this library, or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_replace_font(
    document: *mut UiDocumentHandle,
    font: u32,
    replacement: *const UiTextFont,
) -> u32 {
    if checked_range(document, 1).is_none() {
        return INVALID_ARGUMENT;
    }
    if checked_range(replacement, 1).is_none() {
        return INVALID_FONT;
    }
    // SAFETY: shape-checked, exclusively owned for the call.
    let Some(handle) = (unsafe { enter(document) }) else {
        return REENTRANT_CALL;
    };
    if handle.poisoned {
        return DOCUMENT_POISONED;
    }
    // SAFETY: the caller passes a live font of this library; it is only read.
    let shared = unsafe { &*replacement }.shared();
    #[cfg(feature = "record")]
    let recorded = std::sync::Arc::clone(&shared);
    match handle.document.replace_font(font, shared) {
        Ok(()) => {
            #[cfg(feature = "record")]
            record::font_replaced(document as usize, font, &recorded);
            OK
        }
        Err(error) => status_of(error),
    }
}

/// Writes display-list commands and glyphs into caller buffers while they have room, and counts them all.
struct PaintWriter {
    commands: *mut RawPaintCommand,
    command_capacity: usize,
    glyphs: *mut RawPaintGlyph,
    glyph_capacity: usize,
    command_count: usize,
    glyph_count: usize,
}

/// The furthest a display-list value goes, far past the core's coordinate limit and well within a float.
const PAINT_LIMIT: f64 = 1e18;

/// A display-list value as a float a host can draw: NaN as 0, anything else within `PAINT_LIMIT` (audit of
/// 2026-11-25, F5: a finite but huge transformation, or 0 times infinity in a composed map, made rectangles, radii
/// and matrices infinite or NaN).
fn paint_float(value: f64) -> f32 {
    if value.is_nan() { 0.0 } else { value.clamp(-PAINT_LIMIT, PAINT_LIMIT) as f32 }
}

fn paint_rect(x: f64, y: f64, width: f64, height: f64) -> RawPaintRect {
    RawPaintRect {
        x: paint_float(x),
        y: paint_float(y),
        width: paint_float(width),
        height: paint_float(height),
    }
}

fn paint_corners(radii: Corners) -> RawPaintCorners {
    RawPaintCorners {
        top_left: paint_float(radii.top_left),
        top_right: paint_float(radii.top_right),
        bottom_right: paint_float(radii.bottom_right),
        bottom_left: paint_float(radii.bottom_left),
    }
}

fn raw_paint(command: PaintCommand) -> RawPaintCommand {
    let rect =
        |rect: crate::retained::PaintRect| paint_rect(rect.x, rect.y, rect.width, rect.height);
    match command {
        PaintCommand::Fill {
            node,
            rect: area,
            radii,
            rgba,
        } => RawPaintCommand {
            kind: PAINT_FILL,
            rgba,
            node: raw_id(Some(node)),
            rect: rect(area),
            radii: paint_corners(radii.x),
            radii_y: paint_corners(radii.y),
            ..RawPaintCommand::default()
        },
        PaintCommand::Border {
            node,
            rect: area,
            radii,
            widths,
            rgba,
        } => RawPaintCommand {
            kind: PAINT_BORDER,
            rgba,
            node: raw_id(Some(node)),
            rect: rect(area),
            radii: paint_corners(radii.x),
            radii_y: paint_corners(radii.y),
            border: RawPaintEdges {
                left: paint_float(widths.left),
                top: paint_float(widths.top),
                right: paint_float(widths.right),
                bottom: paint_float(widths.bottom),
            },
            ..RawPaintCommand::default()
        },
        PaintCommand::Text {
            node,
            line,
            baseline,
            font,
            font_size,
            rgba,
            first_glyph,
            glyph_count,
        } => RawPaintCommand {
            kind: PAINT_TEXT,
            rgba,
            node: raw_id(Some(node)),
            rect: rect(line),
            font,
            first_glyph,
            glyph_count,
            font_size: paint_float(font_size),
            baseline: paint_float(baseline),
            ..RawPaintCommand::default()
        },
        PaintCommand::Content {
            node,
            rect: area,
            key,
        } => RawPaintCommand {
            kind: PAINT_CONTENT,
            node: raw_id(Some(node)),
            rect: rect(area),
            content: key,
            ..RawPaintCommand::default()
        },
        PaintCommand::PushClip {
            node,
            rect: area,
            radii,
        } => RawPaintCommand {
            kind: PAINT_PUSH_CLIP,
            node: raw_id(Some(node)),
            rect: rect(area),
            radii: paint_corners(radii.x),
            radii_y: paint_corners(radii.y),
            ..RawPaintCommand::default()
        },
        PaintCommand::PopClip { node } => RawPaintCommand {
            kind: PAINT_POP_CLIP,
            node: raw_id(Some(node)),
            ..RawPaintCommand::default()
        },
        PaintCommand::PushTransform {
            node,
            matrix: [a, b, c, d, e, f],
        } => RawPaintCommand {
            kind: PAINT_PUSH_TRANSFORM,
            node: raw_id(Some(node)),
            rect: RawPaintRect {
                x: paint_float(e),
                y: paint_float(f),
                width: 0.0,
                height: 0.0,
            },
            radii: RawPaintCorners {
                top_left: paint_float(a),
                top_right: paint_float(b),
                bottom_right: paint_float(c),
                bottom_left: paint_float(d),
            },
            ..RawPaintCommand::default()
        },
        PaintCommand::PushPlane {
            node,
            map: [x, y, z, w],
            from,
            inside,
        } => RawPaintCommand {
            kind: PAINT_PUSH_TRANSFORM,
            node: raw_id(Some(node)),
            rect: paint_rect(x[2], y[2], from.0, from.1),
            radii: RawPaintCorners {
                top_left: paint_float(x[0]),
                top_right: paint_float(y[0]),
                bottom_right: paint_float(x[1]),
                bottom_left: paint_float(y[1]),
            },
            border: RawPaintEdges {
                left: paint_float(w[0]),
                top: paint_float(w[1]),
                right: paint_float(w[2]),
                bottom: 0.0,
            },
            radii_y: RawPaintCorners {
                top_left: paint_float(z[0]),
                top_right: paint_float(z[1]),
                bottom_right: paint_float(z[2]),
                bottom_left: 0.0,
            },
            flags: PAINT_PLANE | if inside { PAINT_PLANE_INSIDE } else { 0 },
            ..RawPaintCommand::default()
        },
        PaintCommand::PopTransform { node } => RawPaintCommand {
            kind: PAINT_POP_TRANSFORM,
            node: raw_id(Some(node)),
            ..RawPaintCommand::default()
        },
        PaintCommand::Outline { node, rect: area } => RawPaintCommand {
            kind: PAINT_OUTLINE,
            node: raw_id(Some(node)),
            rect: rect(area),
            ..RawPaintCommand::default()
        },
        PaintCommand::ColumnRule {
            node,
            rect: area,
            rgba,
            style,
        } => RawPaintCommand {
            kind: PAINT_COLUMN_RULE,
            rgba,
            node: raw_id(Some(node)),
            rect: rect(area),
            content: u64::from(style),
            ..RawPaintCommand::default()
        },
    }
}

impl PaintSink for PaintWriter {
    fn command(&mut self, command: PaintCommand) {
        if self.command_count < self.command_capacity {
            // SAFETY: index < capacity of a shape-checked, disjoint, writable caller range.
            unsafe {
                self.commands
                    .add(self.command_count)
                    .write(raw_paint(command))
            };
        }
        self.command_count += 1;
    }

    fn glyph(&mut self, glyph: PaintGlyph) {
        if self.glyph_count < self.glyph_capacity {
            let raw = RawPaintGlyph {
                codepoint: glyph.character as u32 | if glyph.upright { GLYPH_UPRIGHT } else { 0 },
                x: paint_float(glyph.x),
            };
            // SAFETY: index < capacity of a shape-checked, disjoint, writable caller range.
            unsafe { self.glyphs.add(self.glyph_count).write(raw) };
        }
        self.glyph_count += 1;
    }
}

/// Paints from now on only the in-flow boxes with in-flow content in the band from `top` to `bottom` of the page's
/// space (`enabled` 1), or everything (`enabled` 0): `UiDocument::set_paint_window`. What the next
/// `lf_ui_document_read_paint` gives; a window that is not finite, or upside down, paints everything.
///
/// # Safety
/// `document` is a live handle from `lf_ui_document_create`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_set_paint_window(
    document: *mut UiDocumentHandle,
    enabled: u32,
    top: f64,
    bottom: f64,
) -> u32 {
    if checked_range(document, 1).is_none() {
        return INVALID_ARGUMENT;
    }
    // SAFETY: shape-checked; the caller guarantees exclusive use for the call.
    let Some(handle) = (unsafe { enter(document) }) else {
        return REENTRANT_CALL;
    };
    let window = (enabled != 0 && top.is_finite() && bottom.is_finite()).then_some((top, bottom));
    handle.document.set_paint_window(window);
    OK
}

/// The device pixels a point covers from now on (1 in a new document): `UiDocument::set_paint_scale`. One that is not
/// finite or not above 0 is `LF_UI_INVALID_ARGUMENT` and changes nothing. Added in version 52, no member changes.
///
/// # Safety
/// `document` is a live handle from `lf_ui_document_create`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_set_paint_scale(document: *mut UiDocumentHandle, scale: f64) -> u32 {
    if checked_range(document, 1).is_none() || !(scale.is_finite() && scale > 0.0) {
        return INVALID_ARGUMENT;
    }
    // SAFETY: shape-checked; the caller guarantees exclusive use for the call.
    let Some(handle) = (unsafe { enter(document) }) else {
        return REENTRANT_CALL;
    };
    handle.document.set_paint_scale(scale);
    OK
}

/// Whether the next batches leave their layout to the first after them that does not (`held` 1, then 0):
/// `UiDocument::hold_layout`. A change made of several batches is laid out once, by the last one or, `held` back to 0,
/// by an empty one; until then the new nodes have no box, and the boxes and the paint are not to be read.
///
/// # Safety
/// `document` is a live handle from `lf_ui_document_create`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_hold_layout(document: *mut UiDocumentHandle, held: u32) -> u32 {
    if checked_range(document, 1).is_none() {
        return INVALID_ARGUMENT;
    }
    // SAFETY: shape-checked; the caller guarantees exclusive use for the call.
    let Some(handle) = (unsafe { enter(document) }) else {
        return REENTRANT_CALL;
    };
    handle.document.hold_layout(held != 0);
    OK
}

/// Whether the batches that follow write their scene commands (`wanted` 1, as a new document does) or none (0):
/// `UiDocument::want_scene`. With none, `lf_ui_document_apply` takes no command buffer and counts no command; the scene's
/// revision, the boxes and the paint are what they are with them.
///
/// # Safety
/// `document` is a live handle from `lf_ui_document_create`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_want_scene(document: *mut UiDocumentHandle, wanted: u32) -> u32 {
    if checked_range(document, 1).is_none() {
        return INVALID_ARGUMENT;
    }
    // SAFETY: shape-checked; the caller guarantees exclusive use for the call.
    let Some(handle) = (unsafe { enter(document) }) else {
        return REENTRANT_CALL;
    };
    handle.document.want_scene(wanted != 0);
    OK
}

/// Whether a box past the coordinates stops at their bound (`bounded` 1) or refuses its batch with `LF_UI_GEOMETRY_LIMIT` (0, as
/// in a new document): `UiDocument::bound_boxes`. Added in version 52, no member changes.
///
/// # Safety
/// `document` is a live handle from `lf_ui_document_create`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_bound_boxes(document: *mut UiDocumentHandle, bounded: u32) -> u32 {
    if checked_range(document, 1).is_none() {
        return INVALID_ARGUMENT;
    }
    // SAFETY: shape-checked; the caller guarantees exclusive use for the call.
    let Some(handle) = (unsafe { enter(document) }) else {
        return REENTRANT_CALL;
    };
    handle.document.bound_boxes(bounded != 0);
    OK
}

/// The longest anchor record `lf_ui_document_set_anchors` reads: more than the bounds let one hold.
pub(crate) const MAX_ANCHOR_RECORD: u32 = 8192;

/// Give a node its anchor record (CSS Anchor Positioning 1, `UiDocument::set_anchors`): the names it is an anchor by,
/// its default anchor, the insets and sizes its anchors give it, the axes it is centered on one in (`anchor-center`)
/// and its fallbacks, as `flex::Anchoring::from_record`
/// reads them; `length` 0 takes its record away. The next `lf_ui_document_apply`, of no operation too, lays it out.
/// The record is read whole before anything is kept: one cut short, with an unknown tag or a value out of range is
/// `LF_UI_MALFORMED_OPERATION`, one past the bounds (or longer than `LF_UI_MAX_ANCHOR_RECORD`) `LF_UI_INVALID_COUNT`,
/// and the node keeps the record it had. `LF_UI_WRONG_DOCUMENT` or `LF_UI_STALE_ID` for an identifier that names no
/// live node of the document. A removed node's record goes with it. Added in version 52, no member changes.
///
/// # Safety
/// `document` is a live handle from `lf_ui_document_create`; `record`, when `length` is not 0, `length` readable bytes
/// apart from it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_set_anchors(
    document: *mut UiDocumentHandle,
    node: RawNodeId,
    record: *const u8,
    length: u32,
) -> u32 {
    let Some(document_range) = checked_range(document, 1) else {
        return INVALID_ARGUMENT;
    };
    if length > MAX_ANCHOR_RECORD {
        return INVALID_COUNT;
    }
    let bytes: &[u8] = if length == 0 {
        &[]
    } else {
        let Some(range) = checked_range(record, length as usize) else {
            return INVALID_ARGUMENT;
        };
        if overlaps(&document_range, &range) {
            return INVALID_ARGUMENT;
        }
        // SAFETY: shape-checked; the caller guarantees `length` initialized bytes, unmutated for the call.
        unsafe { slice::from_raw_parts(record, length as usize) }
    };
    // SAFETY: shape-checked; the caller guarantees exclusive use for the call.
    let Some(handle) = (unsafe { enter(document) }) else {
        return REENTRANT_CALL;
    };
    if handle.poisoned {
        return DOCUMENT_POISONED;
    }
    let id = NodeId::from_parts(node.document, node.slot, node.generation);
    match handle.document.set_anchors(id, bytes) {
        Ok(()) => OK,
        Err(AnchorError::Malformed) => MALFORMED_OPERATION,
        Err(AnchorError::TooMany) => INVALID_COUNT,
        Err(AnchorError::WrongDocument) => WRONG_DOCUMENT,
        Err(AnchorError::StaleId) => STALE_ID,
        Err(AnchorError::AllocationFailed) => ALLOCATION_FAILED,
    }
}

/// Write the committed document's display list into caller buffers, in one call, allocating nothing.
///
/// On `LF_UI_BUFFER_TOO_SMALL` the info holds the counts the buffers need and their contents are unspecified.
///
/// # Safety
/// As for `lf_ui_document_read_scene`: an exclusively owned document, live disjoint writable ranges.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lf_ui_document_read_paint(
    document: *mut UiDocumentHandle,
    commands: *mut RawPaintCommand,
    command_capacity: u32,
    glyphs: *mut RawPaintGlyph,
    glyph_capacity: u32,
    out_info: *mut RawPaintInfo,
) -> u32 {
    let (Some(document_range), Some(info_range)) =
        (checked_range(document, 1), checked_range(out_info, 1))
    else {
        return INVALID_ARGUMENT;
    };
    let (Some(command_range), Some(glyph_range)) = (
        optional_range(commands.cast_const(), command_capacity as usize),
        optional_range(glyphs.cast_const(), glyph_capacity as usize),
    ) else {
        return INVALID_ARGUMENT;
    };
    if !disjoint(&[
        Some(document_range),
        Some(info_range),
        command_range,
        glyph_range,
    ]) {
        return INVALID_ARGUMENT;
    }
    // SAFETY: shape-checked, disjoint; the caller guarantees exclusive use for the call.
    let Some(handle) = (unsafe { enter(document) }) else {
        // SAFETY: shape-checked writable slot, disjoint from every other range.
        unsafe { out_info.write(RawPaintInfo::default()) };
        return REENTRANT_CALL;
    };
    let mut info = RawPaintInfo {
        document_revision: handle.document.document_revision(),
        scene_revision: handle.document.scene_revision(),
        ..RawPaintInfo::default()
    };
    let status = if handle.poisoned {
        DOCUMENT_POISONED
    } else {
        let mut writer = PaintWriter {
            commands,
            command_capacity: command_capacity as usize,
            glyphs,
            glyph_capacity: glyph_capacity as usize,
            command_count: 0,
            glyph_count: 0,
        };
        let document = &handle.document;
        match catch_unwind(AssertUnwindSafe(|| document.paint(&mut writer))) {
            Ok(counts) => {
                match (u32::try_from(counts.commands), u32::try_from(counts.glyphs)) {
                    (Ok(command_count), Ok(glyph_count)) => {
                        info.command_count = command_count;
                        info.glyph_count = glyph_count;
                        // At most MAX_DEPTH clips nest.
                        info.clip_depth = counts.clip_depth as u32;
                        if counts.over_budget {
                            // Refused whole, whatever the room (`UiDocument::command_budget`): the counts say what it
                            // asked for. The geometry limit's status until document ABI 48's lot gives it its own.
                            GEOMETRY_LIMIT
                        } else if counts.commands > writer.command_capacity
                            || counts.glyphs > writer.glyph_capacity
                        {
                            BUFFER_TOO_SMALL
                        } else {
                            OK
                        }
                    }
                    _ => INVALID_COUNT,
                }
            }
            Err(payload) => {
                forget(payload);
                handle.poisoned = true;
                PANIC
            }
        }
    };
    // SAFETY: shape-checked writable slot, disjoint from every other range.
    unsafe { out_info.write(info) };
    status
}

struct Output {
    inserted: *mut RawNodeId,
    inserted_capacity: usize,
    commands: *mut RawSceneCommand,
    command_capacity: usize,
}

struct Report {
    inserted: u32,
    commands: u32,
    error_operation: u32,
    error_node: RawNodeId,
    placed: u32,
}

impl Default for Report {
    fn default() -> Self {
        Self {
            inserted: 0,
            commands: 0,
            error_operation: NO_OPERATION,
            error_node: RawNodeId::default(),
            placed: 0,
        }
    }
}

fn apply_checked(
    handle: &mut DocumentState,
    expected_revision: u64,
    input: &[RawOperation],
    text: &str,
    output: Output,
    measurer: Option<&mut dyn Measurer>,
    report: &mut Report,
) -> u32 {
    handle.operations.clear();
    handle.depths.clear();
    if handle.operations.try_reserve(input.len()).is_err() {
        return ALLOCATION_FAILED;
    }
    for (index, raw) in input.iter().enumerate() {
        let Some(operation) = decode_operation(raw) else {
            // Index fits: input.len() <= MAX_OPERATIONS.
            report.error_operation = index as u32;
            return MALFORMED_OPERATION;
        };
        handle.operations.push(operation);
        if raw.extras & extras::DEPTH != 0 {
            if handle.depths.try_reserve(1).is_err() {
                return ALLOCATION_FAILED;
            }
            handle.depths.push((index as u32, Label { start: raw.depth_offset, length: raw.depth_length }));
        }
    }

    let document = &mut handle.document;
    let staged =
        match document.stage_batch_text(expected_revision, &handle.operations, text, &handle.depths, measurer) {
            Ok(staged) => staged,
            Err(failure) => {
                record_failure(report, failure);
                return status_of(failure.error);
            }
        };
    #[cfg(test)]
    if handle.panic_while_staging {
        handle.panic_while_staging = false;
        panic!("injected panic after staging");
    }
    if staged.inserted > output.inserted_capacity || staged.commands > output.command_capacity {
        // Both counts are bounded by MAX_OPERATIONS + MAX_DOCUMENT_NODES, which fits in u32.
        report.inserted = staged.inserted as u32;
        report.commands = staged.commands as u32;
        document.discard_staged();
        return BUFFER_TOO_SMALL;
    }
    let summary = document.commit_staged();
    for (index, id) in document.last_inserted().iter().enumerate() {
        // SAFETY: index < staged.inserted <= capacity; checked disjoint writable range.
        unsafe { output.inserted.add(index).write(raw_id(*id)) };
    }
    for (index, command) in document.last_scene_commands().iter().enumerate() {
        // SAFETY: index < staged.commands <= capacity; checked disjoint writable range.
        unsafe { output.commands.add(index).write(raw_command(*command)) };
    }
    report.inserted = staged.inserted as u32;
    report.commands = staged.commands as u32;
    report.placed = summary.placed as u32;
    OK
}

fn record_failure(report: &mut Report, failure: Failure) {
    if let Some(operation) = failure.operation {
        report.error_operation = operation as u32;
    }
    report.error_node = raw_id(failure.node);
}

/// Put an operation's shape among its style's strings (`grid_part::SHAPE`): false for one that is malformed. It comes
/// with the display, as they do.
fn decode_shape(raw: &RawOperation, style: &mut Style) -> bool {
    if raw.extras & extras::SHAPE == 0 {
        return raw.shape_offset == 0 && raw.shape_length == 0;
    }
    if raw.fields & fields::DISPLAY == 0 || raw.shape_length == 0 {
        return false;
    }
    style.grid.get_or_insert_default().parts[grid_part::SHAPE] = Label {
        start: raw.shape_offset,
        length: raw.shape_length,
    };
    true
}

/// Strict decoding: unknown tags, missing or extra references, nonzero reserved fields and nonzero
/// unused fields are malformed. Numeric style validity (signs, finiteness, `align-items: auto`) is
/// checked later, against the final staged tree, as `flex::compute_layout` checks it.
fn decode_operation(raw: &RawOperation) -> Option<Mutation> {
    // (Its depth is kept beside it, `apply_checked`.)
    if raw.extras & extras::DEPTH == 0 && (raw.depth_offset != 0 || raw.depth_length != 0) {
        return None;
    }
    match raw.kind {
        OP_INSERT => {
            if raw.fields != fields::ALL
                || raw.semantics != semantic_fields::ALL
                || raw.target.kind != REF_NONE
                || !none_ref(&raw.target)
            {
                return None;
            }
            let mut style = decode_style(&raw.style, fields::ALL, semantic_fields::ALL)?;
            (style.math, style.multicol) = decode_extras(raw)?;
            if !decode_shape(raw, &mut style) {
                return None;
            }
            Some(Mutation::Insert {
                parent: optional_ref(&raw.parent)?,
                before: optional_ref(&raw.before)?,
                style,
            })
        }
        OP_PATCH => {
            // Every bit of the style mask names a field (`fields::ALL` is all 32).
            if raw.semantics & !semantic_fields::ALL != 0
                || !none_ref(&raw.parent)
                || !none_ref(&raw.before)
            {
                return None;
            }
            let mut style = decode_style(&raw.style, raw.fields, raw.semantics)?;
            (style.math, style.multicol) = decode_extras(raw)?;
            if !decode_shape(raw, &mut style) {
                return None;
            }
            Some(Mutation::Patch {
                target: required_ref(&raw.target)?,
                fields: StylePatch {
                    fields: raw.fields,
                    semantics: raw.semantics,
                    extras: raw.extras,
                    style,
                },
            })
        }
        OP_MOVE => {
            if raw.fields != 0
                || raw.semantics != 0
                || raw.extras != 0
                || raw.math != RawMath::default()
                || raw.multicol != RawMulticol::default()
                || raw.shape_offset != 0
                || raw.shape_length != 0
                || decode_style(&raw.style, 0, 0).is_none()
            {
                return None;
            }
            Some(Mutation::Move {
                target: required_ref(&raw.target)?,
                parent: required_ref(&raw.parent)?,
                before: optional_ref(&raw.before)?,
            })
        }
        OP_REMOVE_SUBTREE => {
            if raw.fields != 0
                || raw.semantics != 0
                || raw.extras != 0
                || raw.math != RawMath::default()
                || raw.multicol != RawMulticol::default()
                || raw.shape_offset != 0
                || raw.shape_length != 0
                || decode_style(&raw.style, 0, 0).is_none()
                || !none_ref(&raw.parent)
                || !none_ref(&raw.before)
            {
                return None;
            }
            Some(Mutation::RemoveSubtree {
                target: required_ref(&raw.target)?,
            })
        }
        _ => None,
    }
}

/// Decode the style fields named by `mask`; every other field must be zero (doubles: the +0.0 bit
/// pattern). Fields outside the mask keep their initial values and are never read.
pub(crate) fn decode_style(raw: &RawStyle, mask: u32, semantics: u32) -> Option<Style> {
    let has = |bit: u32| mask & bit != 0;
    let mut style = Style::default();
    let layout = &mut style.layout;
    // A field inside the mask decodes strictly; a field outside it must be zero.
    macro_rules! field {
        ($bit:expr, $decoded:expr, $zero:expr) => {
            if has($bit) {
                $decoded
            } else if !$zero {
                return None;
            }
        };
    }
    field!(
        fields::DISPLAY,
        {
            (layout.display, layout.inline) = display(raw.display)?;
            layout.table = table(raw)?;
            // A collapsed track is a row, a row group, a column or a column group.
            if layout.table.track_collapsed
                && !matches!(
                    layout.display,
                    Display::TableRow
                        | Display::TableRowGroup
                        | Display::TableHeaderGroup
                        | Display::TableFooterGroup
                        | Display::TableColumn
                        | Display::TableColumnGroup
                )
            {
                return None;
            }
            (layout.grid, style.grid) = grid(raw)?;
            layout.writing_mode = tag(raw.writing_mode, &WRITING_MODES)?;
            layout.text_direction = tag(raw.text_direction, &[Direction::Ltr, Direction::Rtl])?;
            layout.contain = contain_bits(raw.contain)?;
            layout.compressible = raw.contain & CONTAIN_COMPRESSIBLE != 0;
            layout.anonymous = raw.contain & CONTAIN_ANONYMOUS != 0;
            layout.settles = raw.contain & CONTAIN_SETTLES != 0;
            layout.contain_intrinsic_width = intrinsic_size(&raw.contain_intrinsic_width)?;
            layout.contain_intrinsic_height = intrinsic_size(&raw.contain_intrinsic_height)?;
            layout.line_clamp = raw.line_clamp;
            layout.orphans = lines_kept(raw.orphans);
            layout.widows = lines_kept(raw.widows);
            layout.inline_baseline = inline_baseline(raw.baseline_flags)?;
        },
        raw.display == 0
            && raw.writing_mode == 0
            && raw.text_direction == 0
            && raw.contain == 0
            && zero_length(&raw.contain_intrinsic_width)
            && zero_length(&raw.contain_intrinsic_height)
            && raw.line_clamp == 0
            && raw.orphans == 0
            && raw.widows == 0
            && raw.baseline_flags == 0
            && raw.table_layout == 0
            && raw.border_collapse == 0
            && raw.border_spacing_x.to_bits() == 0
            && raw.border_spacing_y.to_bits() == 0
            && raw.caption_side == 0
            && raw.column_span == 0
            && raw.row_span == 0
            && grid(raw) == Some((GridStyle::DEFAULT, None))
    );
    field!(
        fields::DIRECTION,
        layout.direction = direction(raw.direction)?,
        raw.direction == 0
    );
    field!(
        fields::WRAP,
        {
            // The low byte is `flex-wrap`; bits 16 to 31, `flex-line-count` (0 as 1); bits 8 to 15 are zero.
            layout.wrap = wrap(raw.wrap & 0xffff)?;
            layout.flex_line_count = (raw.wrap >> 16) as u16;
        },
        raw.wrap == 0
    );
    field!(
        fields::JUSTIFY_CONTENT,
        {
            layout.justify_content = justify(raw.justify_content & !ALIGN_SAFE)?;
            layout.justify_content_safe = raw.justify_content & ALIGN_SAFE != 0;
        },
        raw.justify_content == 0
    );
    field!(
        fields::ALIGN_ITEMS,
        {
            layout.align_items = align(raw.align_items & !ALIGN_SAFE)?;
            layout.align_items_safe = raw.align_items & ALIGN_SAFE != 0;
            layout.justify_items = justification(raw.justify_items)?;
        },
        raw.align_items == 0 && raw.justify_items == 0
    );
    field!(
        fields::ALIGN_SELF,
        {
            layout.align_self = align(raw.align_self & !(ALIGN_SAFE | ALIGN_UNSAFE))?;
            layout.align_self_safe = raw.align_self & ALIGN_SAFE != 0;
            layout.align_self_unsafe = raw.align_self & ALIGN_UNSAFE != 0;
            layout.justify_self = justification(raw.justify_self & !ALIGN_UNSAFE)?;
            layout.justify_self_unsafe = raw.justify_self & ALIGN_UNSAFE != 0;
            layout.vertical_align = vertical_align(raw.vertical_align, raw.vertical_align_value)?;
        },
        raw.align_self == 0
            && raw.justify_self == 0
            && raw.vertical_align == 0
            && raw.vertical_align_value.to_bits() == 0
    );
    field!(
        fields::ALIGN_CONTENT,
        {
            layout.align_content = align_content(raw.align_content & !(ALIGN_SAFE | ALIGN_UNSAFE))?;
            layout.align_content_safe = raw.align_content & ALIGN_SAFE != 0;
            layout.align_content_unsafe = raw.align_content & ALIGN_UNSAFE != 0;
        },
        raw.align_content == 0
    );
    field!(
        fields::POSITION,
        {
            layout.position = position(raw.position)?;
            layout.float = tag(raw.float_side & 0xff, &[Float::None, Float::Left, Float::Right])?;
            // Bits 8 to 23: `initial-letter`'s size in 64ths of a line, 0 for none; bits 24 to 31: its sink. A size
            // under a line, a size without a sink or a sink without a size is malformed. (Document ABI 52: a letter
            // that floats too is laid out as one.)
            layout.initial_letter = match ((raw.float_side >> 8) as u16, (raw.float_side >> 24) as u8) {
                (0, 0) => None,
                (size_64ths, sink) if size_64ths >= 64 && sink >= 1 => {
                    Some(crate::flex::InitialLetter { size_64ths, sink })
                }
                _ => return None,
            };
            layout.clear = tag(
                raw.clear,
                &[Clear::None, Clear::Left, Clear::Right, Clear::Both],
            )?;
            style.z_index = match raw.z_index_kind {
                Z_INDEX_AUTO if raw.z_index == 0 => None,
                Z_INDEX_INTEGER => Some(raw.z_index),
                _ => return None,
            };
            style.transform = transform(&raw.transform)?;
        },
        raw.position == 0
            && raw.z_index_kind == 0
            && raw.z_index == 0
            && raw.float_side == 0
            && raw.clear == 0
            && raw.transform.iter().all(|value| value.to_bits() == 0)
    );
    field!(
        fields::OVERFLOW,
        {
            (layout.overflow, layout.overflow_y) = overflow_axes(raw.overflow & OVERFLOW_AXES)?;
            (layout.scrollbar_gutter, layout.overflow_clip_margin) = overflow_extras(raw.overflow)?;
            layout.scrollbar_width = raw.scrollbar_width;
        },
        raw.overflow == 0 && raw.scrollbar_width.to_bits() == 0
    );
    field!(
        fields::BOX_SIZING,
        layout.box_sizing = box_sizing(raw.box_sizing)?,
        raw.box_sizing == 0
    );
    field!(fields::ORDER, layout.order = raw.order, raw.order == 0);
    field!(
        fields::RGBA,
        {
            style.rgba = raw.rgba;
            (style.outline, style.stacking_context) = paint_flags(raw.paint_flags)?;
        },
        raw.rgba == 0 && raw.paint_flags == 0
    );
    let layout = &mut style.layout;
    field!(
        fields::GROW,
        layout.grow = raw.grow,
        raw.grow.to_bits() == 0
    );
    field!(
        fields::SHRINK,
        layout.shrink = raw.shrink,
        raw.shrink.to_bits() == 0
    );
    field!(
        fields::ASPECT_RATIO,
        {
            layout.aspect_ratio = (raw.aspect_ratio.to_bits() != 0).then_some(raw.aspect_ratio.abs());
            layout.content_ratio = raw.aspect_ratio < 0.0;
        },
        raw.aspect_ratio.to_bits() == 0
    );
    field!(
        fields::BASIS,
        layout.basis = size(&raw.basis)?,
        zero_length(&raw.basis)
    );
    field!(
        fields::WIDTH,
        layout.width = size(&raw.width)?,
        zero_length(&raw.width)
    );
    field!(
        fields::HEIGHT,
        layout.height = size(&raw.height)?,
        zero_length(&raw.height)
    );
    field!(
        fields::MIN_WIDTH,
        layout.min_width = size(&raw.min_width)?,
        zero_length(&raw.min_width)
    );
    field!(
        fields::MIN_HEIGHT,
        layout.min_height = size(&raw.min_height)?,
        zero_length(&raw.min_height)
    );
    field!(
        fields::MAX_WIDTH,
        layout.max_width = size(&raw.max_width)?,
        zero_length(&raw.max_width)
    );
    field!(
        fields::MAX_HEIGHT,
        layout.max_height = size(&raw.max_height)?,
        zero_length(&raw.max_height)
    );
    field!(
        fields::ROW_GAP,
        layout.row_gap = length(&raw.row_gap)?.non_negative(),
        zero_length(&raw.row_gap)
    );
    field!(
        fields::COLUMN_GAP,
        layout.column_gap = length(&raw.column_gap)?.non_negative(),
        zero_length(&raw.column_gap)
    );
    field!(
        fields::PADDING,
        layout.padding = edge_lengths(&raw.padding)?.non_negative(),
        zero_edges(&raw.padding)
    );
    field!(
        fields::MARGIN,
        {
            layout.margin = edge_lengths(&raw.margin)?;
            (layout.margin_trim, layout.text_box) = margin_trim_bits(raw.margin_trim)?;
        },
        zero_edges(&raw.margin) && raw.margin_trim == 0
    );
    field!(
        fields::INSET,
        layout.inset = edge_lengths(&raw.inset)?,
        zero_edges(&raw.inset)
    );
    field!(
        fields::BORDER,
        layout.border = Edges {
            left: raw.border.left,
            top: raw.border.top,
            right: raw.border.right,
            bottom: raw.border.bottom,
        },
        [
            raw.border.left,
            raw.border.top,
            raw.border.right,
            raw.border.bottom
        ]
        .iter()
        .all(|value| value.to_bits() == 0)
    );
    let no_text = raw.font == 0
        && raw.text_offset == 0
        && raw.text_length == 0
        && raw.font_size.to_bits() == 0
        && raw.line_height.to_bits() == 0
        && raw.letter_spacing.to_bits() == 0
        && raw.white_space == 0
        && raw.text_align == 0
        && raw.line_height_unit == 0
        && zero_length(&raw.text_indent)
        && raw.word_spacing.to_bits() == 0
        && raw.font_kerning == 0
        && raw.text_flags == 0;
    let text_style = |leaf: bool| {
        // A text's tab size where the flags cannot say it: its own `text-indent` says nothing else.
        let sized = leaf && raw.text_flags & TEXT_FLAGS_TAB_SIZE == TEXT_FLAGS_TAB_SIZE && !zero_length(&raw.text_indent);
        let mut wrap = text_wrap(raw.text_flags)?;
        if sized {
            wrap.tab = tab_size(&raw.text_indent)?;
        }
        Some(TextStyle {
            font_size: raw.font_size,
            line_height: line_height(raw.line_height_unit, raw.line_height)?,
            letter_spacing: raw.letter_spacing,
            word_spacing: raw.word_spacing,
            white_space: tag(raw.white_space, &WHITE_SPACES)?,
            align: match raw.text_align & TEXT_ALIGN_MASK {
                TEXT_ALIGN_START => TextAlign::Start,
                TEXT_ALIGN_END => TextAlign::End,
                TEXT_ALIGN_CENTER => TextAlign::Center,
                TEXT_ALIGN_JUSTIFY => TextAlign::Justify,
                _ => return None,
            },
            align_last: *TEXT_ALIGN_LASTS.get((raw.text_align >> TEXT_ALIGN_LAST_SHIFT & 0xf) as usize)?,
            // Bits 12 to 15; a value past the last one is refused.
            justify: *TEXT_JUSTIFIES.get((raw.text_align >> TEXT_JUSTIFY_SHIFT & 0xf) as usize)?,
            indent: if sized { TextIndent::NONE } else { text_indent(&raw.text_indent)? },
            kerning: *FONT_KERNINGS.get(raw.font_kerning as usize)?,
            wrap,
            bidi: *UNICODE_BIDIS.get(((raw.text_flags & TEXT_FLAGS_UNICODE_BIDI) >> 4) as usize)?,
            orientation: TEXT_ORIENTATIONS[((raw.text_flags & TEXT_FLAGS_ORIENTATION) >> 16) as usize],
            combine_upright: raw.text_flags & TEXT_FLAGS_COMBINE_UPRIGHT != 0,
            autospace: raw.text_flags & TEXT_FLAGS_AUTOSPACE != 0,
            hollow: raw.text_flags & TEXT_FLAGS_HOLLOW != 0,
            fit: text_fit(raw.text_flags, raw.text_align)?,
            hyphen: if leaf { crate::text::Hyphen::numbered(raw.content)? } else { crate::text::Hyphen::DASH },
        })
    };
    field!(
        fields::CONTENT,
        match raw.content_kind {
            CONTENT_NONE if raw.content == 0 && no_text => {}
            // A container's text fields: its strut (from `font`, 0 for none) and its lines' alignment.
            CONTENT_NONE if raw.content == 0 && raw.text_offset == 0 && raw.text_length == 0 => {
                style.strut = Some(Strut {
                    font: raw.font,
                    style: text_style(false)?,
                })
            }
            CONTENT_MEASURED if no_text => style.content = Some(raw.content),
            CONTENT_REPLACED if no_text => {
                style.content = Some(raw.content);
                layout.replaced = true;
            }
            CONTENT_TEXT => {
                style.text = Some(Text {
                    font: raw.font,
                    style: text_style(true)?,
                    start: raw.text_offset,
                    length: raw.text_length,
                })
            }
            // A forced break; its text fields, when it has any, are its font (as an inline box's).
            CONTENT_BREAK if raw.content == 0 && raw.text_offset == 0 && raw.text_length == 0 => {
                style.line_break = true;
                if !no_text {
                    style.strut = Some(Strut {
                        font: raw.font,
                        style: text_style(false)?,
                    });
                }
            }
            _ => return None,
        },
        raw.content_kind == 0 && raw.content == 0 && no_text
    );
    field!(
        fields::BORDER_RGBA,
        style.border_rgba = raw.border_rgba,
        raw.border_rgba == 0
    );
    let corners = |raw: &RawCorners| Corners {
        top_left: raw.top_left,
        top_right: raw.top_right,
        bottom_right: raw.bottom_right,
        bottom_left: raw.bottom_left,
    };
    let zero = |raw: &RawCorners| {
        [raw.top_left, raw.top_right, raw.bottom_right, raw.bottom_left].iter().all(|value| value.to_bits() == 0)
    };
    field!(
        fields::RADII,
        (style.radii, style.radii_y) = (corners(&raw.radii), corners(&raw.radii_y)),
        zero(&raw.radii) && zero(&raw.radii_y)
    );
    field!(
        fields::TEXT_RGBA,
        style.text_rgba = raw.text_rgba,
        raw.text_rgba == 0
    );
    // The semantic fields, under their own mask.
    if semantics & semantic_fields::LABEL != 0 {
        style.label = match (raw.label_offset, raw.label_length) {
            (0, 0) => None,
            (_, 0) => return None,
            (start, length) => Some(Label { start, length }),
        };
    } else if raw.label_offset != 0 || raw.label_length != 0 {
        return None;
    }
    if semantics & semantic_fields::FOCUS != 0 {
        style.focus = match raw.focus {
            FOCUS_NONE if raw.tab_index == 0 => None,
            FOCUS_FOCUSABLE => Some(raw.tab_index),
            _ => return None,
        };
    } else if raw.focus != 0 || raw.tab_index != 0 {
        return None;
    }
    if semantics & semantic_fields::ROLE != 0 {
        style.role = Role::from_raw(raw.role)?;
        if raw.access & !access::ALL != 0 {
            return None;
        }
        style.access = raw.access;
    } else if raw.role != 0 || raw.access != 0 {
        return None;
    }
    // The cursor, its image (only with a keyword to stand in for it), user-select and the pointer bits.
    if semantics & semantic_fields::POINTER != 0 {
        if raw.cursor > u32::from(cursor::LAST)
            || (raw.cursor_image != 0 && raw.cursor == u32::from(cursor::INHERIT))
            || raw.user_select > u32::from(user_select::CONTAIN)
            || raw.pointer & !pointer_flags::ALL != 0
        {
            return None;
        }
        style.cursor = raw.cursor as u8;
        style.cursor_image = raw.cursor_image;
        style.user_select = raw.user_select as u8;
        style.pointer = raw.pointer;
    } else if raw.cursor != 0 || raw.cursor_image != 0 || raw.user_select != 0 || raw.pointer != 0 {
        return None;
    }
    Some(style)
}

/// `margin-trim` bits: any of the four `LF_UI_MARGIN_TRIM_*`, `LF_UI_MARGIN_FILLS` (document ABI 51, added to it) and
/// `LF_UI_MARGIN_PASSES`, `LF_UI_MARGIN_WHOLE_HEIGHT` and `LF_UI_MARGIN_LINE_IF_EMPTY` (added to document ABI 52);
/// then `LF_UI_TEXT_BOX_*` (document ABI 52), a byte higher.
fn margin_trim_bits(raw: u32) -> Option<(u8, u8)> {
    use crate::flex::text_box;
    let [margins, text, _, _] = raw.to_le_bytes();
    let known = raw >> 16 == 0 && text & !text_box::ALL == 0;
    (known && text & (text_box::CAP | text_box::EX) != text_box::CAP | text_box::EX).then_some((margins, text))
}

fn length(raw: &RawLength) -> Option<Length> {
    if raw.unit == LENGTH_CALC {
        let (px, percent) = (raw.value as f32, f32::from_bits(raw.reserved));
        return (px.is_finite() && percent.is_finite()).then_some(Length::Calc {
            px,
            percent,
            nonnegative: false,
        });
    }
    let bound = match raw.unit {
        LENGTH_MIN => Some(Bound::Min),
        LENGTH_MAX => Some(Bound::Max),
        LENGTH_CLAMP => Some(Bound::Clamp),
        _ => None,
    };
    if let Some(bound) = bound {
        let bits = raw.value.to_bits();
        let (px, limit) = (f32::from_bits(bits as u32), f32::from_bits((bits >> 32) as u32));
        let percent = f32::from_bits(raw.reserved);
        return (px.is_finite() && percent.is_finite() && limit.is_finite()).then_some(Length::Bounded {
            bound,
            px,
            percent,
            limit,
            nonnegative: false,
        });
    }
    if raw.reserved != 0 {
        return None;
    }
    match raw.unit {
        LENGTH_AUTO => (raw.value.to_bits() == 0).then_some(Length::Auto),
        LENGTH_POINTS => Some(Length::Points(raw.value)),
        LENGTH_PERCENT => Some(Length::Percent(raw.value)),
        _ => None,
    }
}

/// A size, its limits or the flex basis: a length (a math function of one never below 0), or a size keyword (value zero).
fn size(raw: &RawLength) -> Option<Length> {
    let keyword = match raw.unit {
        LENGTH_MIN_CONTENT => Length::MinContent,
        LENGTH_MAX_CONTENT => Length::MaxContent,
        LENGTH_FIT_CONTENT => Length::FitContent,
        LENGTH_STRETCH => Length::Stretch,
        unit if unit & 0xFF == LENGTH_SIZE && unit >> 16 == 0 => {
            let bits = raw.value.to_bits();
            let (times, px) = (f32::from_bits(bits as u32), f32::from_bits((bits >> 32) as u32));
            let percent = f32::from_bits(raw.reserved);
            let (basis, bound) = (*SIZE_BASES.get(unit as usize >> 8 & 0xF)?, *SIZE_BOUNDS.get(unit as usize >> 12)?);
            return [times, px, percent].iter().all(|n| n.is_finite()).then_some(Length::CalcSize { basis, bound, times, px, percent });
        }
        _ => return length(raw).map(Length::non_negative),
    };
    if raw.reserved != 0 {
        return None;
    }
    (raw.value.to_bits() == 0).then_some(keyword)
}

/// `text-indent`'s keywords, beside its length's unit: `hanging`, `each-line`.
const INDENT_HANGING: u32 = 1 << 8;
const INDENT_EACH_LINE: u32 = 1 << 9;

/// `text-indent`: auto (value zero) for none, else points, a percentage of the container's width, or both (any sign), with the
/// keywords' bits in its unit.
fn text_indent(raw: &RawLength) -> Option<TextIndent> {
    let (hanging, each_line) = (raw.unit & INDENT_HANGING != 0, raw.unit & INDENT_EACH_LINE != 0);
    let indent = indent_length(&RawLength { unit: raw.unit & !(INDENT_HANGING | INDENT_EACH_LINE), ..*raw })?;
    Some(TextIndent { hanging, each_line, ..indent })
}

fn indent_length(raw: &RawLength) -> Option<TextIndent> {
    match length(raw)? {
        Length::Auto => Some(TextIndent::NONE),
        Length::Points(px) => Some(TextIndent { px, ..TextIndent::NONE }),
        Length::Percent(percent) => Some(TextIndent { percent, ..TextIndent::NONE }),
        Length::Calc { px, percent, .. } => Some(TextIndent { px: px.into(), percent: percent.into(), ..TextIndent::NONE }),
        _ => None,
    }
}

/// `text-fit`: how and on which lines from the text flags, how far from `text_align`'s high half (a thousandth each, 0 for no
/// limit).
fn text_fit(flags: u32, align: u32) -> Option<TextFit> {
    Some(TextFit {
        scale: *FIT_SCALES.get((flags >> TEXT_FIT_SHIFT & 0b11) as usize)?,
        lines: *FIT_LINES.get((flags >> TEXT_FIT_LINES_SHIFT & 0b11) as usize)?,
        limit: (align >> TEXT_FIT_LIMIT_SHIFT) as f32 / 1000.0,
        letters: flags & TEXT_FLAGS_LETTER_PERCENT != 0,
        words: flags & TEXT_FLAGS_WORD_PERCENT != 0,
    })
}

/// `text_fit`'s part of the text flags.
fn text_fit_flags(fit: TextFit) -> u32 {
    let scale = FIT_SCALES.iter().position(|scale| *scale == fit.scale).unwrap_or(0) as u32;
    let lines = FIT_LINES.iter().position(|lines| *lines == fit.lines).unwrap_or(0) as u32;
    scale << TEXT_FIT_SHIFT
        | lines << TEXT_FIT_LINES_SHIFT
        | if fit.letters { TEXT_FLAGS_LETTER_PERCENT } else { 0 }
        | if fit.words { TEXT_FLAGS_WORD_PERCENT } else { 0 }
}

const FIT_SCALES: [FitScale; 3] = [FitScale::None, FitScale::Grow, FitScale::Shrink];
const FIT_LINES: [FitLines; 3] = [FitLines::Consistent, FitLines::PerLine, FitLines::PerLineAll];
/// Document ABI 52: `text-fit` in bits 9 to 12, and whether the letter and the word spacing are percentages of the font size.
const TEXT_FIT_SHIFT: u32 = 9;
const TEXT_FIT_LINES_SHIFT: u32 = 11;
const TEXT_FLAGS_LETTER_PERCENT: u32 = 1 << 13;
const TEXT_FLAGS_WORD_PERCENT: u32 = 1 << 14;
const TEXT_FLAGS_FIT: u32 = 0b1111 << TEXT_FIT_SHIFT | TEXT_FLAGS_LETTER_PERCENT | TEXT_FLAGS_WORD_PERCENT;
const TEXT_FIT_LIMIT_SHIFT: u32 = 16;

/// `LF_UI_TEXT_FLAGS_*` (document ABI 41): `overflow-wrap` in bits 0 and 1, `word-break` in bits 2 and 3, an inline
/// box's `unicode-bidi` in bits 4 to 6, the others zero.
const TEXT_FLAGS_OVERFLOW_WRAP: u32 = 0b11;
const TEXT_FLAGS_WORD_BREAK: u32 = 0b1100;
const TEXT_FLAGS_UNICODE_BIDI: u32 = 0b111_0000;
/// `text-autospace: normal`.
const TEXT_FLAGS_AUTOSPACE: u32 = 1 << 7;
/// A box whose lines take nothing of its font where they hold none of its text (`LF_UI_TEXT_FLAGS_HOLLOW`).
const TEXT_FLAGS_HOLLOW: u32 = 1 << 8;
/// Lot 48: `text-orientation` in bits 16 and 17 (`LF_UI_TEXT_FLAGS_TEXT_ORIENTATION_*`), `text-combine-upright: all` in
/// bit 18.
const TEXT_FLAGS_ORIENTATION: u32 = 0b11 << 16;
const TEXT_FLAGS_COMBINE_UPRIGHT: u32 = 1 << 18;
/// `text-wrap-style` in bits 19 and 20 (`LF_UI_TEXT_FLAGS_WRAP_*`): auto, balance, pretty.
const TEXT_FLAGS_WRAP_STYLE: u32 = 0b11 << 19;
/// `line-break` in bits 21 to 23: auto, loose, normal, strict, anywhere, then loose and normal in a Chinese, Japanese or
/// Korean text.
const TEXT_FLAGS_LINE_BREAK: u32 = 0b111 << 21;
/// `tab-size` in bits 24 to 31: 0 is its initial value (8 spaces), 1 to 127 one more than its number of spaces, 128 and
/// up its pixels past 128.
const TEXT_FLAGS_TAB_SIZE: u32 = 0xFF << 24;
const WRAP_STYLES: [crate::text::WrapStyle; 3] =
    [crate::text::WrapStyle::Auto, crate::text::WrapStyle::Balance, crate::text::WrapStyle::Pretty];
const LINE_BREAKS: [crate::text::LineBreak; 7] = [
    crate::text::LineBreak::Auto,
    crate::text::LineBreak::Loose,
    crate::text::LineBreak::Normal,
    crate::text::LineBreak::Strict,
    crate::text::LineBreak::Anywhere,
    crate::text::LineBreak::LooseCjk,
    crate::text::LineBreak::NormalCjk,
];
const TEXT_ORIENTATIONS: [TextOrientation; 4] =
    [TextOrientation::Mixed, TextOrientation::Upright, TextOrientation::Sideways, TextOrientation::MixedUpright];
const UNICODE_BIDIS: [UnicodeBidi; 7] = [
    UnicodeBidi::Normal,
    UnicodeBidi::Embed,
    UnicodeBidi::Isolate,
    UnicodeBidi::BidiOverride,
    UnicodeBidi::IsolateOverride,
    UnicodeBidi::Plaintext,
    UnicodeBidi::PlaintextAligned,
];
const OVERFLOW_WRAPS: [OverflowWrap; 3] = [OverflowWrap::Normal, OverflowWrap::BreakWord, OverflowWrap::Anywhere];
const WORD_BREAKS: [WordBreak; 4] = [WordBreak::Normal, WordBreak::BreakAll, WordBreak::KeepAll, WordBreak::BreakWord];

fn text_wrap(flags: u32) -> Option<TextWrap> {
    if flags
        & !(TEXT_FLAGS_OVERFLOW_WRAP
            | TEXT_FLAGS_WORD_BREAK
            | TEXT_FLAGS_UNICODE_BIDI
            | TEXT_FLAGS_AUTOSPACE
            | TEXT_FLAGS_HOLLOW
            | TEXT_FLAGS_FIT
            | TEXT_FLAGS_ORIENTATION
            | TEXT_FLAGS_COMBINE_UPRIGHT
            | TEXT_FLAGS_WRAP_STYLE
            | TEXT_FLAGS_LINE_BREAK
            | TEXT_FLAGS_TAB_SIZE)
        != 0
    {
        return None;
    }
    Some(TextWrap {
        overflow: *OVERFLOW_WRAPS.get((flags & TEXT_FLAGS_OVERFLOW_WRAP) as usize)?,
        word_break: WORD_BREAKS[((flags & TEXT_FLAGS_WORD_BREAK) >> 2) as usize],
        style: *WRAP_STYLES.get(((flags & TEXT_FLAGS_WRAP_STYLE) >> 19) as usize)?,
        line_break: *LINE_BREAKS.get(((flags & TEXT_FLAGS_LINE_BREAK) >> 21) as usize)?,
        tab: match flags >> 24 {
            0 => crate::text::TabSize::default(),
            spaces @ 1..=127 => crate::text::TabSize::Spaces((spaces - 1) as f32),
            pixels => crate::text::TabSize::Pixels((pixels - 128) as f32),
        },
    })
}

fn text_flags(text: &TextStyle) -> u32 {
    let overflow = OVERFLOW_WRAPS.iter().position(|value| *value == text.wrap.overflow).unwrap_or(0) as u32;
    let word_break = WORD_BREAKS.iter().position(|value| *value == text.wrap.word_break).unwrap_or(0) as u32;
    let bidi = UNICODE_BIDIS.iter().position(|value| *value == text.bidi).unwrap_or(0) as u32;
    let orientation = TEXT_ORIENTATIONS.iter().position(|value| *value == text.orientation).unwrap_or(0) as u32;
    overflow
        | word_break << 2
        | bidi << 4
        | orientation << 16
        | if text.combine_upright { TEXT_FLAGS_COMBINE_UPRIGHT } else { 0 }
        | if text.autospace { TEXT_FLAGS_AUTOSPACE } else { 0 }
        | if text.hollow { TEXT_FLAGS_HOLLOW } else { 0 }
        | text_fit_flags(text.fit)
        | (WRAP_STYLES.iter().position(|value| *value == text.wrap.style).unwrap_or(0) as u32) << 19
        | (LINE_BREAKS.iter().position(|value| *value == text.wrap.line_break).unwrap_or(0) as u32) << 21
        | match text.wrap.tab {
            tab if tab == crate::text::TabSize::default() => 0,
            crate::text::TabSize::Spaces(spaces) if whole(spaces, 126) => (spaces as u32 + 1) << 24,
            crate::text::TabSize::Pixels(pixels) if whole(pixels, 127) => (pixels as u32 + 128) << 24,
            _ => TEXT_FLAGS_TAB_SIZE,
        }
}

/// Whether the flags can say this tab size.
fn whole(size: f32, most: u16) -> bool {
    size.fract() == 0.0 && (0.0..=f32::from(most)).contains(&size)
}

/// A text's tab size as its `text-indent` says it: pixels, or a percentage of a space.
fn tab_size(raw: &RawLength) -> Option<crate::text::TabSize> {
    let size = match length(raw)? {
        Length::Points(pixels) => crate::text::TabSize::Pixels(pixels as f32),
        Length::Percent(percent) => crate::text::TabSize::Spaces((percent / 100.0) as f32),
        _ => return None,
    };
    let (crate::text::TabSize::Spaces(value) | crate::text::TabSize::Pixels(value)) = size;
    (value.is_finite() && value >= 0.0).then_some(size)
}

fn zero_length(raw: &RawLength) -> bool {
    raw.unit == 0 && raw.reserved == 0 && raw.value.to_bits() == 0
}

fn edge_lengths(raw: &RawEdgeLengths) -> Option<EdgeLengths> {
    Some(EdgeLengths {
        left: length(&raw.left)?,
        top: length(&raw.top)?,
        right: length(&raw.right)?,
        bottom: length(&raw.bottom)?,
    })
}

fn zero_edges(raw: &RawEdgeLengths) -> bool {
    [&raw.left, &raw.top, &raw.right, &raw.bottom]
        .into_iter()
        .all(zero_length)
}

/// A tag from a table indexed by its value.
fn tag<T: Copy>(value: u32, table: &[T]) -> Option<T> {
    table.get(value as usize).copied()
}

/// `LF_UI_DISPLAY_*`: the inner display, and whether the outer one is inline.
const DISPLAYS: [(Display, bool); 22] = [
    (Display::Flex, false),
    (Display::Block, false),
    (Display::None, false),
    (Display::FlowRoot, false),
    (Display::Block, true),
    (Display::FlowRoot, true),
    (Display::Flex, true),
    (Display::Table, false),
    (Display::Table, true),
    (Display::TableRowGroup, false),
    (Display::TableHeaderGroup, false),
    (Display::TableFooterGroup, false),
    (Display::TableRow, false),
    (Display::TableCell, false),
    (Display::TableCaption, false),
    (Display::TableColumn, false),
    (Display::TableColumnGroup, false),
    (Display::Grid, false),
    (Display::Grid, true),
    (Display::Contents, false),
    (Display::Math, false),
    (Display::Math, true),
];

/// A table's and its parts' fields: known tags, spans within HTML's limits (the spacing's range is the style's
/// validation's).
fn table(raw: &RawStyle) -> Option<TableStyle> {
    let flag = |value: u32, off: u32, on: u32| match value {
        _ if value == off => Some(false),
        _ if value == on => Some(true),
        _ => None,
    };
    (raw.column_span <= MAX_COLUMN_SPAN && raw.row_span <= MAX_ROW_SPAN).then_some(())?;
    Some(TableStyle {
        fixed: flag(
            raw.table_layout & !(TABLE_TRACK_COLLAPSED | TABLE_HIDDEN_BORDERS),
            TABLE_LAYOUT_AUTO,
            TABLE_LAYOUT_FIXED,
        )?,
        track_collapsed: raw.table_layout & TABLE_TRACK_COLLAPSED != 0,
        hidden_borders: ((raw.table_layout & TABLE_HIDDEN_BORDERS) >> 12) as u8,
        collapse: flag(raw.border_collapse, BORDER_SEPARATE, BORDER_COLLAPSE)?,
        spacing_x: raw.border_spacing_x,
        spacing_y: raw.border_spacing_y,
        caption_bottom: flag(raw.caption_side, CAPTION_TOP, CAPTION_BOTTOM)?,
        column_span: raw.column_span,
        row_span: raw.row_span,
    })
}

fn display(value: u32) -> Option<(Display, bool)> {
    tag(value, &DISPLAYS)
}

/// A grid container's and a grid item's fields: the flow's known bits, the lines' kinds with integers in range, and
/// the strings' ranges (a string of no length has offset 0); the strings themselves are checked against the batch's
/// text when it is applied. `None` for the strings when there are none.
fn grid(raw: &RawStyle) -> Option<(GridStyle, Option<GridText>)> {
    if raw.grid_auto_flow & !(GRID_FLOW_COLUMN | GRID_FLOW_DENSE) != 0 {
        return None;
    }
    let range = |offset: u32, length: u32| {
        (length != 0 || offset == 0).then_some(Label {
            start: offset,
            length,
        })
    };
    let line = |raw: RawGridLine| -> Option<(GridLine, Label)> {
        let name = range(raw.name_offset, raw.name_length)?;
        let named = name.length != 0;
        // Any integer: the layout clamps the lines it resolves to (`LF_UI_MAX_GRID_LINE`).
        let line = match raw.kind {
            GRID_LINE_AUTO if raw.integer == 0 && !named => GridLine::Auto,
            GRID_LINE_LINE if raw.integer != 0 || named => GridLine::Line {
                number: raw.integer,
                named,
            },
            GRID_LINE_SPAN if raw.integer > 0 || named && raw.integer == 0 => GridLine::Span {
                count: raw.integer as u32,
                named,
            },
            _ => return None,
        };
        Some((line, name))
    };
    let (row_start, row_start_name) = line(raw.grid_row_start)?;
    let (row_end, row_end_name) = line(raw.grid_row_end)?;
    let (column_start, column_start_name) = line(raw.grid_column_start)?;
    let (column_end, column_end_name) = line(raw.grid_column_end)?;
    let text = GridText {
        parts: [
            range(
                raw.grid_template_columns_offset,
                raw.grid_template_columns_length,
            )?,
            range(raw.grid_template_rows_offset, raw.grid_template_rows_length)?,
            range(
                raw.grid_template_areas_offset,
                raw.grid_template_areas_length,
            )?,
            range(raw.grid_auto_columns_offset, raw.grid_auto_columns_length)?,
            range(raw.grid_auto_rows_offset, raw.grid_auto_rows_length)?,
            row_start_name,
            row_end_name,
            column_start_name,
            column_end_name,
            // (The operation's: `decode_shape`.)
            Label::default(),
        ],
    };
    let style = GridStyle {
        flow_column: raw.grid_auto_flow & GRID_FLOW_COLUMN != 0,
        dense: raw.grid_auto_flow & GRID_FLOW_DENSE != 0,
        row_start,
        row_end,
        column_start,
        column_end,
    };
    let any = text.parts.iter().any(|part| part.length != 0);
    Some((style, any.then_some(text)))
}

/// A grid item's line, encoded with its name's range.
fn raw_grid_line(line: GridLine, name: Label) -> RawGridLine {
    let (kind, integer) = match line {
        GridLine::Auto => (GRID_LINE_AUTO, 0),
        GridLine::Line { number, .. } => (GRID_LINE_LINE, number),
        GridLine::Span { count, .. } => (GRID_LINE_SPAN, count as i32),
    };
    RawGridLine {
        kind,
        integer,
        name_offset: name.start,
        name_length: name.length,
    }
}

/// `LF_UI_JUSTIFY_SELF_*`, with `LF_UI_JUSTIFY_SELF_SAFE`; any other bit is malformed.
const JUSTIFY_SAFE: u32 = 0x100;
const JUSTIFY_VALUES: [Justify; 8] = [
    Justify::Auto,
    Justify::Normal,
    Justify::Stretch,
    Justify::Start,
    Justify::End,
    Justify::Center,
    Justify::Baseline,
    Justify::LastBaseline,
];

fn justification(value: u32) -> Option<JustifyAlign> {
    Some(JustifyAlign {
        value: tag(value & !JUSTIFY_SAFE, &JUSTIFY_VALUES)?,
        safe: value & JUSTIFY_SAFE != 0,
    })
}

fn justify_bits(value: JustifyAlign) -> u32 {
    let index = JUSTIFY_VALUES
        .iter()
        .position(|entry| *entry == value.value)
        .unwrap_or(0) as u32;
    index | if value.safe { JUSTIFY_SAFE } else { 0 }
}

fn direction(value: u32) -> Option<FlexDirection> {
    tag(
        value,
        &[
            FlexDirection::Row,
            FlexDirection::RowReverse,
            FlexDirection::Column,
            FlexDirection::ColumnReverse,
        ],
    )
}

fn wrap(value: u32) -> Option<FlexWrap> {
    tag(
        value,
        &[
            FlexWrap::NoWrap,
            FlexWrap::Wrap,
            FlexWrap::WrapReverse,
            FlexWrap::Balance,
            FlexWrap::BalanceReverse,
        ],
    )
}

/// `LF_UI_ALIGN_SAFE`: or-ed into `align_items`, `align_self`, `align_content` and `justify_content` (lot 48), the
/// bit of `LF_UI_JUSTIFY_SELF_SAFE`.
const ALIGN_SAFE: u32 = 0x100;

/// `LF_UI_ALIGN_UNSAFE`: or-ed into `align_self` and `justify_self`, and into a block container's `align_content`.
const ALIGN_UNSAFE: u32 = 0x200;

const JUSTIFY_CONTENTS: [JustifyContent; 9] = [
    JustifyContent::FlexStart,
    JustifyContent::FlexEnd,
    JustifyContent::Center,
    JustifyContent::SpaceBetween,
    JustifyContent::SpaceAround,
    JustifyContent::SpaceEvenly,
    JustifyContent::Stretch,
    JustifyContent::Baseline,
    JustifyContent::LastBaseline,
];

const ALIGN_CONTENTS: [AlignContent; 9] = [
    AlignContent::FlexStart,
    AlignContent::FlexEnd,
    AlignContent::Center,
    AlignContent::Stretch,
    AlignContent::SpaceBetween,
    AlignContent::SpaceAround,
    AlignContent::SpaceEvenly,
    AlignContent::Baseline,
    AlignContent::LastBaseline,
];

fn justify(value: u32) -> Option<JustifyContent> {
    tag(value, &JUSTIFY_CONTENTS)
}

fn align(value: u32) -> Option<Align> {
    tag(
        value,
        &[
            Align::Auto,
            Align::FlexStart,
            Align::FlexEnd,
            Align::Center,
            Align::Stretch,
            Align::Baseline,
            Align::Normal,
            Align::LastBaseline,
        ],
    )
}

fn align_content(value: u32) -> Option<AlignContent> {
    tag(value, &ALIGN_CONTENTS)
}

fn position(value: u32) -> Option<Position> {
    tag(
        value,
        &[
            Position::Relative,
            Position::Absolute,
            Position::Static,
            Position::Fixed,
            Position::Sticky,
        ],
    )
}

/// `overflow`: its low byte is `overflow-x`; its bits 8 to 11 are `overflow-y` plus one, 0 for the same value. The
/// pair is the computed one (Blink 158: `StyleAdjuster::AdjustOverflow`, core/css/resolver/style_adjuster.cc, with
/// `SingleAxisScrollContainers` stable): `visible` beside `hidden`, `scroll` or `auto` computes to `auto`, so that
/// pair is malformed; `clip` beside them stays `clip` (a container that scrolls along one axis only). A bit above
/// bit 11 is malformed.
/// The overflow word's axes (bits 0 to 11); the bits above are `overflow_extras`.
const OVERFLOW_AXES: u32 = 0xfff;
/// Lot 48: `scrollbar-gutter: stable` (bit 12) and `both-edges` (bit 13, with 12 only); `overflow-clip-margin`'s box
/// (bits 14 and 15: padding, content, border) and length in 64ths of a pixel (bits 16 to 31). 3 in bits 14 and 15 is no
/// box, and goes with no length: a window's scrollbar, on its right whatever its direction (`ScrollbarGutter::on_right`).
const OVERFLOW_GUTTER_STABLE: u32 = 1 << 12;
const OVERFLOW_GUTTER_BOTH_EDGES: u32 = 1 << 13;
const OVERFLOW_BAR_ON_RIGHT: u32 = 3 << 14;
const CLIP_MARGIN_EDGES: [ClipMarginEdge; 3] =
    [ClipMarginEdge::PaddingBox, ClipMarginEdge::ContentBox, ClipMarginEdge::BorderBox];

fn overflow_extras(word: u32) -> Option<(ScrollbarGutter, OverflowClipMargin)> {
    let gutter = ScrollbarGutter {
        stable: word & OVERFLOW_GUTTER_STABLE != 0,
        both_edges: word & OVERFLOW_GUTTER_BOTH_EDGES != 0,
        on_right: word & OVERFLOW_BAR_ON_RIGHT == OVERFLOW_BAR_ON_RIGHT,
    };
    if gutter.both_edges && !gutter.stable {
        return None;
    }
    if gutter.on_right {
        return (word >> 16 == 0).then_some((gutter, OverflowClipMargin::default()));
    }
    let margin = OverflowClipMargin {
        edge: *CLIP_MARGIN_EDGES.get(((word >> 14) & 0b11) as usize)?,
        length_64ths: (word >> 16) as u16,
    };
    Some((gutter, margin))
}

fn overflow_extras_word(gutter: ScrollbarGutter, margin: OverflowClipMargin) -> u32 {
    let edge = CLIP_MARGIN_EDGES.iter().position(|edge| *edge == margin.edge).unwrap_or(0) as u32;
    (if gutter.stable { OVERFLOW_GUTTER_STABLE } else { 0 })
        | (if gutter.both_edges { OVERFLOW_GUTTER_BOTH_EDGES } else { 0 })
        | (if gutter.on_right { OVERFLOW_BAR_ON_RIGHT } else { edge << 14 })
        | u32::from(margin.length_64ths) << 16
}

fn overflow_axes(word: u32) -> Option<(Overflow, Option<Overflow>)> {
    let x = overflow(word & 0xff)?;
    let y = match word >> 8 {
        0 => return Some((x, None)),
        above => overflow(above - 1)?,
    };
    let scrolls = |axis: Overflow| !matches!(axis, Overflow::Visible | Overflow::Clip);
    let visible_beside_scrolling =
        (x == Overflow::Visible && scrolls(y)) || (y == Overflow::Visible && scrolls(x));
    (!visible_beside_scrolling).then_some((x, (y != x).then_some(y)))
}

fn overflow(value: u32) -> Option<Overflow> {
    tag(
        value,
        &[
            Overflow::Visible,
            Overflow::Hidden,
            Overflow::Scroll,
            Overflow::Auto,
            Overflow::Clip,
        ],
    )
}

fn box_sizing(value: u32) -> Option<BoxSizing> {
    tag(value, &[BoxSizing::ContentBox, BoxSizing::BorderBox])
}

fn none_ref(reference: &RawNodeRef) -> bool {
    reference.kind == REF_NONE && reference.operation == 0 && reference.id == RawNodeId::default()
}

/// `Some(None)` for an absent reference, `Some(Some(..))` for a present one, `None` if malformed.
fn optional_ref(reference: &RawNodeRef) -> Option<Option<NodeRef>> {
    if reference.kind == REF_NONE {
        return none_ref(reference).then_some(None);
    }
    required_ref(reference).map(Some)
}

fn required_ref(reference: &RawNodeRef) -> Option<NodeRef> {
    match reference.kind {
        REF_EXISTING => {
            let id = reference.id;
            // Epochs and generations start at one, so zero can never name a node.
            (reference.operation == 0 && id.document != 0 && id.generation != 0).then_some(
                NodeRef::Existing(NodeId::from_parts(id.document, id.slot, id.generation)),
            )
        }
        REF_INSERTED => (reference.id == RawNodeId::default())
            .then_some(NodeRef::Inserted(reference.operation as usize)),
        _ => None,
    }
}

fn raw_id(id: Option<NodeId>) -> RawNodeId {
    id.map_or(RawNodeId::default(), |id| RawNodeId {
        document: id.document(),
        slot: id.slot(),
        generation: id.generation(),
    })
}

fn raw_command(command: SceneCommand) -> RawSceneCommand {
    match command {
        SceneCommand::Insert { node, after } => RawSceneCommand {
            kind: SCENE_INSERT,
            node: raw_id(Some(node)),
            after: raw_id(after),
            ..RawSceneCommand::default()
        },
        SceneCommand::Remove { first, last } => RawSceneCommand {
            kind: SCENE_REMOVE,
            node: raw_id(Some(first)),
            last: raw_id(Some(last)),
            ..RawSceneCommand::default()
        },
        SceneCommand::Move { first, last, after } => RawSceneCommand {
            kind: SCENE_MOVE,
            node: raw_id(Some(first)),
            last: raw_id(Some(last)),
            after: raw_id(after),
            ..RawSceneCommand::default()
        },
        SceneCommand::Update {
            node,
            x,
            y,
            width,
            height,
            rgba,
        } => RawSceneCommand {
            kind: SCENE_UPDATE,
            rgba,
            node: raw_id(Some(node)),
            x,
            y,
            width,
            height,
            ..RawSceneCommand::default()
        },
    }
}

pub(crate) fn status_of(error: RetainedError) -> u32 {
    match error {
        RetainedError::AllocationFailed => ALLOCATION_FAILED,
        RetainedError::StaleRevision { .. } => STALE_REVISION,
        RetainedError::RevisionExhausted => REVISION_EXHAUSTED,
        RetainedError::DocumentEpochExhausted => DOCUMENT_EPOCH_EXHAUSTED,
        RetainedError::InvalidOperationCount => INVALID_COUNT,
        RetainedError::NodeLimit => NODE_LIMIT,
        RetainedError::DepthLimit => DEPTH_LIMIT,
        RetainedError::WorkLimit => WORK_LIMIT,
        RetainedError::InvalidReference => INVALID_REFERENCE,
        RetainedError::WrongDocument => WRONG_DOCUMENT,
        RetainedError::StaleId => STALE_ID,
        RetainedError::InvalidParent => INVALID_PARENT,
        RetainedError::InvalidAnchor => INVALID_ANCHOR,
        RetainedError::RootOperation => ROOT_OPERATION,
        RetainedError::Cycle => CYCLE,
        RetainedError::GenerationExhausted => GENERATION_EXHAUSTED,
        RetainedError::InvalidTree => INVALID_TREE,
        RetainedError::InvalidStyle => INVALID_STYLE,
        RetainedError::GeometryLimit => GEOMETRY_LIMIT,
        RetainedError::MissingMeasurer | RetainedError::MeasurementFailed => MEASUREMENT_FAILED,
        RetainedError::InvalidMeasurement => INVALID_MEASUREMENT,
        RetainedError::InvalidFont => INVALID_FONT,
        RetainedError::FontInUse => FONT_IN_USE,
        RetainedError::InvalidText => INVALID_TEXT,
    }
}

/// `Some(None)` for an unused (zero-length) buffer, which may be null; `None` if malformed.
pub(crate) fn optional_range<T>(pointer: *const T, count: usize) -> Option<Option<Range<usize>>> {
    if count == 0 {
        Some(None)
    } else {
        checked_range(pointer, count).map(Some)
    }
}

/// Every used range must be pairwise disjoint from every other.
pub(crate) fn disjoint(ranges: &[Option<Range<usize>>]) -> bool {
    for (index, first) in ranges.iter().enumerate() {
        for second in &ranges[index + 1..] {
            if let (Some(a), Some(b)) = (first, second)
                && overlaps(a, b)
            {
                return false;
            }
        }
    }
    true
}

/// Test-only: a raw `lf_ui_style` for the fixed boxes of document ABI 1 (see
/// `retained::test_styles`): exactly `width` by `height` (border box, no shrink, no stretch),
/// children from the padding edge with `gap` between them, in a row or a column.
#[cfg(test)]
pub(crate) fn fixed_raw(
    width: f64,
    height: f64,
    padding: f64,
    gap: f64,
    column: bool,
    rgba: u32,
) -> RawStyle {
    let points = |value: f64| RawLength {
        unit: LENGTH_POINTS,
        reserved: 0,
        value,
    };
    RawStyle {
        direction: if column { 2 } else { 0 },
        align_items: 1, // flex-start
        box_sizing: 1,  // border-box
        rgba,
        shrink: 0.0,
        width: points(width),
        height: points(height),
        row_gap: points(gap),
        column_gap: points(gap),
        padding: RawEdgeLengths {
            left: points(padding),
            top: points(padding),
            right: points(padding),
            bottom: points(padding),
        },
        // A zeroed length is `auto`: margins must be set to 0 explicitly, insets stay auto.
        margin: RawEdgeLengths {
            left: points(0.0),
            top: points(0.0),
            right: points(0.0),
            bottom: points(0.0),
        },
        inset: RawEdgeLengths::default(),
        ..RawStyle::default()
    }
}

/// The raw form of a decoded style, the inverse of `decode_style` for every field (`lf_ui_document_read_styles`).
pub(crate) fn raw_style(style: &Style) -> RawStyle {
    let grid_parts = style
        .grid
        .map_or([Label::default(); grid_part::COUNT], |grid| grid.parts);
    fn length(value: Length) -> RawLength {
        match value {
            Length::Auto => RawLength::default(),
            Length::Points(value) => RawLength {
                unit: LENGTH_POINTS,
                reserved: 0,
                value,
            },
            Length::Percent(value) => RawLength {
                unit: LENGTH_PERCENT,
                reserved: 0,
                value,
            },
            Length::Calc { px, percent, .. } => RawLength {
                unit: LENGTH_CALC,
                reserved: percent.to_bits(),
                value: f64::from(px),
            },
            Length::Bounded { bound, px, percent, limit, .. } => RawLength {
                unit: match bound {
                    Bound::Min => LENGTH_MIN,
                    Bound::Max => LENGTH_MAX,
                    Bound::Clamp => LENGTH_CLAMP,
                },
                reserved: percent.to_bits(),
                value: f64::from_bits(u64::from(limit.to_bits()) << 32 | u64::from(px.to_bits())),
            },
            Length::CalcSize { basis, bound, times, px, percent } => RawLength {
                unit: LENGTH_SIZE | (basis as u32) << 8 | (bound as u32) << 12,
                reserved: percent.to_bits(),
                value: f64::from_bits(u64::from(px.to_bits()) << 32 | u64::from(times.to_bits())),
            },
            keyword => RawLength {
                unit: match keyword {
                    Length::MinContent => LENGTH_MIN_CONTENT,
                    Length::MaxContent => LENGTH_MAX_CONTENT,
                    Length::FitContent => LENGTH_FIT_CONTENT,
                    _ => LENGTH_STRETCH,
                },
                reserved: 0,
                value: 0.0,
            },
        }
    }
    fn edges(value: EdgeLengths) -> RawEdgeLengths {
        RawEdgeLengths {
            left: length(value.left),
            top: length(value.top),
            right: length(value.right),
            bottom: length(value.bottom),
        }
    }
    fn index<T: PartialEq>(value: T, table: &[T]) -> u32 {
        table.iter().position(|entry| *entry == value).unwrap() as u32
    }
    let layout = &style.layout;
    // A text leaf's text fields, or a container's strut.
    let text = style
        .text
        .map(|text| (text.font, text.style))
        .or(style.strut.map(|strut| (strut.font, strut.style)));
    RawStyle {
        display: index(
            (
                layout.display,
                layout.inline && layout.display != Display::None,
            ),
            &DISPLAYS,
        ),
        direction: index(
            layout.direction,
            &[
                FlexDirection::Row,
                FlexDirection::RowReverse,
                FlexDirection::Column,
                FlexDirection::ColumnReverse,
            ],
        ),
        wrap: index(
            layout.wrap,
            &[
                FlexWrap::NoWrap,
                FlexWrap::Wrap,
                FlexWrap::WrapReverse,
                FlexWrap::Balance,
                FlexWrap::BalanceReverse,
            ],
        ) | u32::from(layout.flex_line_count) << 16,
        justify_content: index(layout.justify_content, &JUSTIFY_CONTENTS) | if layout.justify_content_safe { ALIGN_SAFE } else { 0 },
        align_items: index(
            layout.align_items,
            &[
                Align::Auto,
                Align::FlexStart,
                Align::FlexEnd,
                Align::Center,
                Align::Stretch,
                Align::Baseline,
                Align::Normal,
                Align::LastBaseline,
            ],
        ) | if layout.align_items_safe { ALIGN_SAFE } else { 0 },
        align_self: index(
            layout.align_self,
            &[
                Align::Auto,
                Align::FlexStart,
                Align::FlexEnd,
                Align::Center,
                Align::Stretch,
                Align::Baseline,
                Align::Normal,
                Align::LastBaseline,
            ],
        ) | if layout.align_self_safe { ALIGN_SAFE } else { 0 }
            | if layout.align_self_unsafe { ALIGN_UNSAFE } else { 0 },
        align_content: index(layout.align_content, &ALIGN_CONTENTS)
            | if layout.align_content_safe { ALIGN_SAFE } else { 0 }
            | if layout.align_content_unsafe { ALIGN_UNSAFE } else { 0 },
        position: index(
            layout.position,
            &[
                Position::Relative,
                Position::Absolute,
                Position::Static,
                Position::Fixed,
                Position::Sticky,
            ],
        ),
        overflow: {
            let axes = [
                Overflow::Visible,
                Overflow::Hidden,
                Overflow::Scroll,
                Overflow::Auto,
                Overflow::Clip,
            ];
            index(layout.overflow, &axes)
                | layout.overflow_y.filter(|y| *y != layout.overflow).map_or(0, |y| (index(y, &axes) + 1) << 8)
                | overflow_extras_word(layout.scrollbar_gutter, layout.overflow_clip_margin)
        },
        box_sizing: index(
            layout.box_sizing,
            &[BoxSizing::ContentBox, BoxSizing::BorderBox],
        ),
        order: layout.order,
        rgba: style.rgba,
        grow: layout.grow,
        shrink: layout.shrink,
        aspect_ratio: layout.aspect_ratio.map_or(0.0, |ratio| if layout.content_ratio { -ratio } else { ratio }),
        basis: length(layout.basis),
        width: length(layout.width),
        height: length(layout.height),
        min_width: length(layout.min_width),
        min_height: length(layout.min_height),
        max_width: length(layout.max_width),
        max_height: length(layout.max_height),
        row_gap: length(layout.row_gap),
        column_gap: length(layout.column_gap),
        padding: edges(layout.padding),
        margin: edges(layout.margin),
        inset: edges(layout.inset),
        border: RawEdges {
            left: layout.border.left,
            top: layout.border.top,
            right: layout.border.right,
            bottom: layout.border.bottom,
        },
        content_kind: if style.content.is_some() && layout.replaced {
            CONTENT_REPLACED
        } else if style.content.is_some() {
            CONTENT_MEASURED
        } else if style.text.is_some() {
            CONTENT_TEXT
        } else if style.line_break {
            CONTENT_BREAK
        } else {
            CONTENT_NONE
        },
        justify_items: justify_bits(layout.justify_items),
        content: style.content.or(style.text.map(|text| u64::from(text.style.hyphen.number()))).unwrap_or(0),
        border_rgba: style.border_rgba,
        text_rgba: style.text_rgba,
        radii: RawCorners {
            top_left: style.radii.top_left,
            top_right: style.radii.top_right,
            bottom_right: style.radii.bottom_right,
            bottom_left: style.radii.bottom_left,
        },
        radii_y: RawCorners {
            top_left: style.radii_y.top_left,
            top_right: style.radii_y.top_right,
            bottom_right: style.radii_y.bottom_right,
            bottom_left: style.radii_y.bottom_left,
        },
        font: text.map_or(0, |(font, _)| font),
        text_offset: style.text.map_or(0, |text| text.start),
        text_length: style.text.map_or(0, |text| text.length),
        justify_self: justify_bits(layout.justify_self) | if layout.justify_self_unsafe { ALIGN_UNSAFE } else { 0 },
        font_size: text.map_or(0.0, |(_, text)| text.font_size),
        line_height: text.map_or(0.0, |(_, text)| text.line_height_value()),
        letter_spacing: text.map_or(0.0, |(_, text)| text.letter_spacing),
        focus: if style.focus.is_some() {
            FOCUS_FOCUSABLE
        } else {
            FOCUS_NONE
        },
        tab_index: style.focus.unwrap_or(0),
        role: style.role as u32,
        access: style.access,
        label_offset: style.label.map_or(0, |label| label.start),
        label_length: style.label.map_or(0, |label| label.length),
        scrollbar_width: layout.scrollbar_width,
        white_space: text.map_or(0, |(_, text)| {
            WHITE_SPACES
                .iter()
                .position(|entry| *entry == text.white_space)
                .unwrap() as u32
        }),
        text_align: text.map_or(0, |(_, text)| {
            (match text.align {
                TextAlign::Start => TEXT_ALIGN_START,
                TextAlign::End => TEXT_ALIGN_END,
                TextAlign::Center => TEXT_ALIGN_CENTER,
                TextAlign::Justify => TEXT_ALIGN_JUSTIFY,
            }) | (TEXT_ALIGN_LASTS.iter().position(|last| *last == text.align_last).unwrap() as u32)
                << TEXT_ALIGN_LAST_SHIFT
                | (TEXT_JUSTIFIES.iter().position(|justify| *justify == text.justify).unwrap() as u32) << TEXT_JUSTIFY_SHIFT
                | ((text.fit.limit * 1000.0).round() as u32).min(0xffff) << TEXT_FIT_LIMIT_SHIFT
        }),
        line_height_unit: text.map_or(0, |(_, text)| match text.line_height {
            LineHeight::Normal => LINE_HEIGHT_NORMAL,
            LineHeight::Number(_) => LINE_HEIGHT_NUMBER,
            LineHeight::Length(_) => LINE_HEIGHT_LENGTH,
        }),
        z_index_kind: if style.z_index.is_some() {
            Z_INDEX_INTEGER
        } else {
            Z_INDEX_AUTO
        },
        z_index: style.z_index.unwrap_or(0),
        vertical_align: match layout.vertical_align {
            VerticalAlign::Length(_) => VERTICAL_ALIGN_LENGTH,
            VerticalAlign::Percent(_) => VERTICAL_ALIGN_PERCENT,
            keyword => VERTICAL_ALIGNS
                .iter()
                .position(|entry| *entry == keyword)
                .unwrap() as u32,
        },
        vertical_align_value: layout.vertical_align.value(),
        table_layout: if layout.table.fixed {
            TABLE_LAYOUT_FIXED
        } else {
            TABLE_LAYOUT_AUTO
        } | if layout.table.track_collapsed { TABLE_TRACK_COLLAPSED } else { 0 }
            | u32::from(layout.table.hidden_borders & 0xf) << 12,
        border_collapse: if layout.table.collapse {
            BORDER_COLLAPSE
        } else {
            BORDER_SEPARATE
        },
        border_spacing_x: layout.table.spacing_x,
        border_spacing_y: layout.table.spacing_y,
        caption_side: if layout.table.caption_bottom {
            CAPTION_BOTTOM
        } else {
            CAPTION_TOP
        },
        column_span: layout.table.column_span,
        row_span: layout.table.row_span,
        text_direction: index(layout.text_direction, &[Direction::Ltr, Direction::Rtl]),
        grid_template_columns_offset: grid_parts[grid_part::TEMPLATE_COLUMNS].start,
        grid_template_columns_length: grid_parts[grid_part::TEMPLATE_COLUMNS].length,
        grid_template_rows_offset: grid_parts[grid_part::TEMPLATE_ROWS].start,
        grid_template_rows_length: grid_parts[grid_part::TEMPLATE_ROWS].length,
        grid_template_areas_offset: grid_parts[grid_part::TEMPLATE_AREAS].start,
        grid_template_areas_length: grid_parts[grid_part::TEMPLATE_AREAS].length,
        grid_auto_columns_offset: grid_parts[grid_part::AUTO_COLUMNS].start,
        grid_auto_columns_length: grid_parts[grid_part::AUTO_COLUMNS].length,
        grid_auto_rows_offset: grid_parts[grid_part::AUTO_ROWS].start,
        grid_auto_rows_length: grid_parts[grid_part::AUTO_ROWS].length,
        grid_auto_flow: if layout.grid.flow_column {
            GRID_FLOW_COLUMN
        } else {
            0
        } | if layout.grid.dense {
            GRID_FLOW_DENSE
        } else {
            0
        },
        paint_flags: if style.outline { PAINT_FLAG_OUTLINE } else { 0 }
            | if style.stacking_context { PAINT_FLAG_STACKING_CONTEXT } else { 0 },
        grid_row_start: raw_grid_line(layout.grid.row_start, grid_parts[grid_part::ROW_START]),
        grid_row_end: raw_grid_line(layout.grid.row_end, grid_parts[grid_part::ROW_END]),
        grid_column_start: raw_grid_line(
            layout.grid.column_start,
            grid_parts[grid_part::COLUMN_START],
        ),
        grid_column_end: raw_grid_line(layout.grid.column_end, grid_parts[grid_part::COLUMN_END]),
        cursor: u32::from(style.cursor),
        cursor_image: style.cursor_image,
        user_select: u32::from(style.user_select),
        pointer: style.pointer,
        margin_trim: u32::from(layout.margin_trim) | u32::from(layout.text_box) << 8,
        writing_mode: index(layout.writing_mode, &WRITING_MODES),
        float_side: index(layout.float, &[Float::None, Float::Left, Float::Right])
            | layout
                .initial_letter
                .map_or(0, |letter| u32::from(letter.size_64ths) << 8 | u32::from(letter.sink) << 24),
        clear: index(
            layout.clear,
            &[Clear::None, Clear::Left, Clear::Right, Clear::Both],
        ),
        contain: u32::from(layout.contain)
            | if layout.compressible { CONTAIN_COMPRESSIBLE } else { 0 }
            | if layout.anonymous { CONTAIN_ANONYMOUS } else { 0 }
            | if layout.settles { CONTAIN_SETTLES } else { 0 },
        line_clamp: layout.line_clamp,
        contain_intrinsic_width: length(layout.contain_intrinsic_width),
        contain_intrinsic_height: length(layout.contain_intrinsic_height),
        transform: style.transform.map_or([0.0; 10], |t| {
            [t.a, t.b, t.c, t.d, t.e, t.f, t.ew, t.fw, t.eh, t.fh]
        }),
        text_indent: text.map_or(RawLength::default(), |(_, text)| {
            let own = length(match text.indent {
                _ if style.text.is_some() && text_flags(&text) & TEXT_FLAGS_TAB_SIZE == TEXT_FLAGS_TAB_SIZE => match text.wrap.tab {
                    crate::text::TabSize::Spaces(spaces) => Length::Percent(f64::from(spaces) * 100.0),
                    crate::text::TabSize::Pixels(pixels) => Length::Points(f64::from(pixels)),
                },
                TextIndent { px, percent, .. } if percent != 0.0 && px != 0.0 => {
                    Length::Calc { px: px as f32, percent: percent as f32, nonnegative: false }
                }
                TextIndent { percent, .. } if percent != 0.0 => Length::Percent(percent),
                TextIndent { px, .. } if px != 0.0 => Length::Points(px),
                _ => Length::Auto,
            });
            let bit = |on: bool, bit: u32| if on && own.unit != LENGTH_AUTO { bit } else { 0 };
            RawLength { unit: own.unit | bit(text.indent.hanging, INDENT_HANGING) | bit(text.indent.each_line, INDENT_EACH_LINE), ..own }
        }),
        word_spacing: text.map_or(0.0, |(_, text)| text.word_spacing),
        font_kerning: text.map_or(0, |(_, text)| match text.kerning {
            FontKerning::Auto => 0,
            FontKerning::Normal => 1,
            FontKerning::None => 2,
        }),
        text_flags: text.map_or(0, |(_, text)| text_flags(&text)),
        orphans: if layout.orphans == 2 { 0 } else { layout.orphans },
        widows: if layout.widows == 2 { 0 } else { layout.widows },
        baseline_flags: baseline_flags(layout.inline_baseline),
    }
}

/// A style's transformation (document ABI 36): `None` when it is not finite; all zero is none. The identity is a
/// transformation (document ABI 43; before, it was none too).
fn transform(raw: &[f64; 10]) -> Option<Option<crate::retained::Transform>> {
    if raw.iter().all(|value| value.to_bits() == 0) {
        return Some(None);
    }
    if !raw.iter().all(|value| value.is_finite()) {
        return None;
    }
    let [a, b, c, d, e, f, ew, fw, eh, fh] = *raw;
    let transform = crate::retained::Transform {
        a,
        b,
        c,
        d,
        e,
        f,
        ew,
        fw,
        eh,
        fh,
    };
    Some(Some(transform))
}

/// `LF_UI_PAINT_FLAG_*` bits (document ABIs 43 and 45): whether the box has an outline, whether it is a stacking
/// context; `None` for an unknown bit.
fn paint_flags(raw: u32) -> Option<(bool, bool)> {
    (raw & !(PAINT_FLAG_OUTLINE | PAINT_FLAG_STACKING_CONTEXT) == 0)
        .then_some((raw & PAINT_FLAG_OUTLINE != 0, raw & PAINT_FLAG_STACKING_CONTEXT != 0))
}

/// `LF_UI_CONTAIN_*` bits: any of the two, and of the six of document ABI 52.
fn contain_bits(raw: u32) -> Option<u8> {
    let raw = raw & !(CONTAIN_COMPRESSIBLE | CONTAIN_ANONYMOUS | CONTAIN_SETTLES);
    (raw & !u32::from(crate::flex::contain::ALL) == 0).then_some(raw as u8)
}

/// The style's `contain` word's `LF_UI_CONTAIN_COMPRESSIBLE` (document ABI 49): no CSS value, beside it as intrinsic
/// sizing too (`flex::Style::compressible`).
pub(crate) const CONTAIN_COMPRESSIBLE: u32 = 1 << 8;
/// The same word's `LF_UI_CONTAIN_ANONYMOUS` (document ABI 51 with it): an anonymous block, which percentage heights
/// pass through (`flex::Style::anonymous`).
pub(crate) const CONTAIN_ANONYMOUS: u32 = 1 << 9;
/// The same word's `LF_UI_CONTAIN_SETTLES` (document ABI 52, added to it): a box painted from a whole device pixel
/// (`flex::Style::settles`).
pub(crate) const CONTAIN_SETTLES: u32 = 1 << 10;

/// A `contain-intrinsic-size`: a finite nonnegative length in points, or auto for none.
fn intrinsic_size(raw: &RawLength) -> Option<Length> {
    match length(raw)? {
        Length::Points(value) if value.is_finite() && value >= 0.0 => Some(Length::Points(value)),
        Length::Auto => Some(Length::Auto),
        _ => None,
    }
}

/// `LF_UI_WRITING_MODE_*` by value.
const WRITING_MODES: [WritingMode; 5] = [
    WritingMode::HorizontalTb,
    WritingMode::VerticalRl,
    WritingMode::VerticalLr,
    WritingMode::SidewaysRl,
    WritingMode::SidewaysLr,
];

/// `vertical-align` from its tag and value: a keyword takes none (+0.0).
fn vertical_align(tag: u32, value: f64) -> Option<VerticalAlign> {
    match tag {
        VERTICAL_ALIGN_LENGTH => Some(VerticalAlign::Length(value)),
        VERTICAL_ALIGN_PERCENT => Some(VerticalAlign::Percent(value)),
        _ if value.to_bits() == 0 => VERTICAL_ALIGNS.get(tag as usize).copied(),
        _ => None,
    }
}

/// A text leaf's line height from its unit and value: `normal` takes no value (+0.0).
fn line_height(unit: u32, value: f64) -> Option<LineHeight> {
    match unit {
        LINE_HEIGHT_NORMAL if value.to_bits() == 0 => Some(LineHeight::Normal),
        LINE_HEIGHT_NUMBER => Some(LineHeight::Number(value)),
        LINE_HEIGHT_LENGTH => Some(LineHeight::Length(value)),
        _ => None,
    }
}

#[cfg(test)]
mod measure_tests;
#[cfg(test)]
mod paint_tests;
#[cfg(test)]
mod replay_tests;
#[cfg(test)]
mod tests;
