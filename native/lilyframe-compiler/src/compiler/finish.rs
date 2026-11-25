//! The style the core lays out, once every declaration is in (the C# `Finish` and `LogicalAlignment`).

use super::Compilation;
use crate::computed::{Computed, LOGICAL_CONTENT, LOGICAL_ITEMS, LOGICAL_JUSTIFY, LOGICAL_SELF};
use crate::ui::*;
use std::collections::HashSet;

impl Compilation {
    pub(crate) fn finish(&mut self, c: &mut Computed, parent: &Computed, is_root: bool, tag: &str, sink: &mut HashSet<String>, best_effort: bool) -> UiStyle {
        finish(c, parent, is_root, tag, sink, best_effort)
    }
}

/// Display, position, borders, overflow: what decides the core's style.
pub fn finish(c: &mut Computed, parent: &Computed, is_root: bool, tag: &str, sink: &mut HashSet<String>, best_effort: bool) -> UiStyle {
    // -webkit-box, vertical, clamped: a block flow root (an inline-block for -webkit-inline-box) whose lines stop after
    // the Nth (document ABI 32). Not clamped, it is a legacy flexbox, which is not compiled.
    if let Some(boxed) = c.webkit_box.clone() {
        if c.box_vertical && c.line_clamp > 0 {
            c.display = if boxed == "-webkit-inline-box" { "inline-block".into() } else { "flow-root".into() };
            c.style.line_clamp = c.line_clamp;
        } else {
            sink.insert(format!("display: {boxed} (a legacy flexbox, laid out only with -webkit-box-orient: vertical and -webkit-line-clamp)"));
        }
    }
    // A copy taken first, as the C# does: what follows changes `c.style.float` alone for the blockification test.
    let mut s = *c.style;
    // An absolutely positioned or fixed box does not float; a float is blockified, as they are.
    if c.position == "absolute" || c.position == "fixed" {
        c.style.float = UiFloat::None;
    }
    let blockify = matches!(c.parent_display.as_deref().unwrap_or(&parent.display), "flex" | "inline-flex" | "grid" | "inline-grid")
        || c.position == "absolute"
        || c.position == "fixed"
        || tag == "html"
        || c.style.float != UiFloat::None;
    let mut display = c.display.as_str();
    // display: contents: the root's is block; a replaced element's or a form control's is none.
    if display == "contents" {
        if tag == "html" {
            display = "block";
        } else if matches!(
            tag,
            "img" | "svg" | "video" | "audio" | "canvas" | "iframe" | "object" | "embed" | "input" | "select" | "textarea" | "progress"
                | "meter" | "br" | "wbr"
        ) {
            display = "none";
        }
    }
    // An absolute or fixed box that was inline or inline-block goes as inline-block: the core places its static position
    // on its line (the C# host's 529e75d5).
    if (c.position == "absolute" || c.position == "fixed") && matches!(display, "inline" | "inline-block") {
        display = "inline-block";
    } else if blockify {
        display = match display {
            "inline" | "inline-block" | "list-item" => "block",
            "inline-flex" => "flex",
            "inline-table" => "table",
            "inline-grid" => "grid",
            "inline-math" => "block-math",
            "table-row-group" | "table-header-group" | "table-footer-group" | "table-row" | "table-cell" | "table-caption" | "table-column"
            | "table-column-group" => "block",
            d => d,
        };
    }
    s.display = match display {
        // MathML boxes (MathML Core §3.1, document ABI 42), laid out by their MathML layout.
        "block-math" => UiDisplay::Math,
        "inline-math" => UiDisplay::InlineMath,
        // The root element starts the page's formatting context (Chromium): its children's margins do not collapse
        // through it.
        "block" | "list-item" => {
            if tag == "html" {
                UiDisplay::FlowRoot
            } else {
                UiDisplay::Block
            }
        }
        // No box: its children laid out and painted in its place (document ABI 22).
        "contents" => UiDisplay::Contents,
        "flow-root" => UiDisplay::FlowRoot,
        "flex" => UiDisplay::Flex,
        "none" => UiDisplay::None,
        "inline" => UiDisplay::Inline,
        "inline-block" => UiDisplay::InlineBlock,
        "inline-flex" => UiDisplay::InlineFlex,
        "table" => UiDisplay::Table,
        "inline-table" => UiDisplay::InlineTable,
        "table-row-group" => UiDisplay::TableRowGroup,
        "table-header-group" => UiDisplay::TableHeaderGroup,
        "table-footer-group" => UiDisplay::TableFooterGroup,
        "table-row" => UiDisplay::TableRow,
        "table-cell" => UiDisplay::TableCell,
        "table-caption" => UiDisplay::TableCaption,
        "table-column" => UiDisplay::TableColumn,
        "table-column-group" => UiDisplay::TableColumnGroup,
        "grid" => UiDisplay::Grid,
        "inline-grid" => UiDisplay::InlineGrid,
        other => {
            sink.insert(format!("display: {other}"));
            // Best effort: a block, of its own formatting context for an atomic inline.
            if best_effort {
                match other {
                    "inline-flex" => UiDisplay::Flex,
                    "inline-block" => UiDisplay::FlowRoot,
                    _ => UiDisplay::Block,
                }
            } else {
                s.display
            }
        }
    };
    if c.display == "none" {
        s.display = UiDisplay::None;
    }
    // What tables inherit, in the fields the core reads on a table and a caption.
    s.border_collapse = if c.border_collapse { UiBorderCollapse::Collapse } else { UiBorderCollapse::Separate };
    (s.border_spacing_x, s.border_spacing_y) = (c.border_spacing_x, c.border_spacing_y);
    s.caption_side = if c.caption_bottom { UiCaptionSide::Bottom } else { UiCaptionSide::Top };
    // A grid: its flow; justify-content normal is stretch there.
    s.grid_auto_flow = c.grid_flow;
    if (s.display == UiDisplay::Grid || s.display == UiDisplay::InlineGrid)
        && c.justify_keyword.as_deref().is_none_or(|k| k == "normal" || k == "stretch")
    {
        s.justify_content = UiJustifyContent::Stretch;
    }
    match c.position.as_str() {
        "absolute" => s.position = UiPosition::Absolute,
        "fixed" => s.position = UiPosition::Fixed,
        "relative" => s.position = UiPosition::Relative,
        // In flow and a containing block, as relative; its insets keep it inside its nearest scrollport (document ABI 30;
        // placed as at a scroll of 0, as the bench measures Edge).
        "sticky" => s.position = UiPosition::Sticky,
        _ => {
            s.position = UiPosition::Static;
            s.inset = UiEdgeLengths::Auto;
        }
    }
    // Border widths snapped as Edge 158 snaps them at a device pixel ratio of 1: over 0 and under 1 px is 1, more is
    // floored.
    let snap = |w: f64| if w <= 0.0 { 0.0 } else if w < 1.0 { 1.0 } else { (w + 1e-9).floor() };
    s.border = UiEdges::new(
        snap(if c.styled_left { c.border_left } else { 0.0 }),
        snap(if c.styled_top { c.border_top } else { 0.0 }),
        snap(if c.styled_right { c.border_right } else { 0.0 }),
        snap(if c.styled_bottom { c.border_bottom } else { 0.0 }),
    );
    // Paint containment clips what overflows its padding box, as overflow: clip (here hidden, which the core clips).
    if c.paint_contained && c.overflow_x == "visible" && c.overflow_y == "visible" {
        (c.overflow_x, c.overflow_y) = ("clip".into(), "clip".into());
    }
    // overflow-x and overflow-y: visible or clip beside a scrolling axis computes to auto or hidden.
    let (mut x, mut y) = (c.overflow_x.clone(), c.overflow_y.clone());
    if x != y {
        let x_scrolls = matches!(x.as_str(), "hidden" | "scroll" | "auto");
        let y_scrolls = matches!(y.as_str(), "hidden" | "scroll" | "auto");
        if x_scrolls && !y_scrolls {
            y = if y == "visible" { "auto".into() } else { "hidden".into() };
        } else if y_scrolls && !x_scrolls {
            x = if x == "visible" { "auto".into() } else { "hidden".into() };
        }
    }
    if x != y {
        sink.insert(format!("overflow-x: {x} with overflow-y: {y}"));
    }
    s.overflow = match x.as_str() {
        "hidden" => UiOverflow::Hidden,
        "scroll" => UiOverflow::Scroll,
        "auto" | "overlay" => UiOverflow::Auto,
        "clip" => UiOverflow::Clip,
        _ => UiOverflow::Visible,
    };
    // The direction (document ABI 27): inherited, sent on every node; rtl reverses the inline axis in the core.
    s.text_direction = if c.direction == "rtl" { UiTextDirection::Rtl } else { UiTextDirection::Ltr };
    // The writing mode (document ABI 25): the core lays the box's content out in it.
    s.writing_mode = writing_mode_of(&c.writing_mode);
    // An inline box of another writing mode than its parent's is an inline-block (CSS Writing Modes 3 §3.1).
    if s.display == UiDisplay::Inline && writing_mode_of(&parent.writing_mode) != writing_mode_of(&c.writing_mode) && !is_root {
        s.display = UiDisplay::InlineBlock;
    }
    logical_alignment(c, &mut s, parent);
    // transform, translate, rotate, scale and transform-origin, folded into one 2D map (document ABI 37): the core draws the
    // box and everything inside it through it (moves and scales in its rectangles, rotations, skews and flips as a matrix
    // the view draws through).
    if let Some(m) = c.motion.as_deref()
        && (m.transform.is_some() || m.translate.is_some() || m.rotate.is_some() || m.scale.is_some())
        && let Some(transform) = super::transform::of(
            m.transform.as_deref(),
            m.translate.as_deref(),
            m.rotate.as_deref(),
            m.scale.as_deref(),
            m.transform_origin.as_deref(),
            &super::transform::compiled_length,
        )
    {
        s.transform = transform.to_ui();
    }
    // text-indent (document ABI 38), inherited: the core indents the first line of a block container's content by it.
    // It goes with the strut fields; a box sent without a font sends none (the host's document).
    s.text_indent = super::build::text_indent_of(c).unwrap_or(UiLength::Auto);
    // unicode-bidi (document ABI 41): what an inline box opens for the bidi algorithm, in text_flags bits 4 to 6 with
    // its strut fields; no other box sends it (the core reads it on inline boxes only; `inline_box_only` clears it where
    // the box stops being one).
    s.text_flags = if s.display == UiDisplay::Inline { c.unicode_bidi } else { UiTextFlags::None };
    // column-gap: normal is 1em in a multi-column container, a block container with a count or a width (document ABI 44:
    // the core takes the style's column gap; Blink: ComputedStyle::ColumnGap's normal, the font size).
    if c.column_gap_normal
        && (c.column_count > 0 || c.column_width > 0.0)
        && matches!(s.display, UiDisplay::Block | UiDisplay::FlowRoot | UiDisplay::InlineBlock)
    {
        s.column_gap = UiLength::Points(c.font_size);
    }
    c.style = s.into();
    s
}

/// A box's columns (document ABI 44), None when it has none: a container's count, width, `column-fill: auto` and rule
/// (a rule of style none or hidden has no width nor colour; its colour faded as the box's border), and any box's breaks
/// and span. The C# `MulticolOf`.
pub fn multicol_of(c: &Computed) -> Option<UiMulticol> {
    use crate::ui::{column_rule, multicol_flags};
    let mut m = UiMulticol { flags: c.multicol_flags & multicol_flags::CHILD, ..UiMulticol::default() };
    if c.column_count > 0 || c.column_width > 0.0 {
        m.column_count = c.column_count;
        m.column_width = c.column_width;
        m.flags |= c.multicol_flags & multicol_flags::FILL_AUTO;
        m.rule_style = c.column_rule_style;
        if !matches!(c.column_rule_style, column_rule::NONE | column_rule::HIDDEN) {
            // Rounded as a line width (security audit N2: a rule 0.01 px wide was dotted at that pitch).
            m.rule_width = super::build::line_width(c.column_rule_width);
            m.rule_rgba = super::paint::fade(c.column_rule_color.unwrap_or(c.color), if c.visible { c.group_opacity() } else { 0.0 });
        }
    }
    (m != UiMulticol::default()).then_some(m)
}

/// An inline box made another kind of box after `finish` (a replaced element on a line, an inline box around a block, a
/// field): the unicode-bidi it sent as one is cleared (the C# `InlineBoxOnly`).
pub fn inline_box_only(s: &mut UiStyle) {
    if s.display != UiDisplay::Inline {
        s.text_flags = UiTextFlags(s.text_flags.0 & !0b111_0000);
    }
}

/// `start` and `end` follow the writing mode, `flex-start` and `flex-end` the flex lines: a logical keyword on a
/// reversed axis is the other flex one (start on row-reverse is flex-end); on a column's main axis, left and right are
/// start (CSS Box Alignment 3 §6.1). Left and right are physical: in a right-to-left row, left is the end (and in a grid,
/// justify-items' and justify-self's left and right are the end and the start); in a vertical writing mode they are
/// start.
fn logical_alignment(c: &Computed, s: &mut UiStyle, parent: &Computed) {
    let flipped = |a: UiAlign| {
        if a == UiAlign::FlexStart {
            UiAlign::FlexEnd
        } else if a == UiAlign::FlexEnd {
            UiAlign::FlexStart
        } else {
            a
        }
    };
    if c.has(LOGICAL_JUSTIFY) {
        let across = s.direction == UiFlexDirection::Column || s.direction == UiFlexDirection::ColumnReverse || c.writing_mode != "horizontal-tb";
        let keyword = c.justify_keyword.as_deref();
        if across && keyword == Some("right") {
            s.justify_content = UiJustifyContent::FlexStart;
        } else if !across && c.direction == "rtl" && matches!(keyword, Some("left" | "right")) {
            s.justify_content = if keyword == Some("left") { UiJustifyContent::FlexEnd } else { UiJustifyContent::FlexStart };
        }
        if s.direction == UiFlexDirection::RowReverse || s.direction == UiFlexDirection::ColumnReverse {
            s.justify_content = if s.justify_content == UiJustifyContent::FlexStart { UiJustifyContent::FlexEnd } else { UiJustifyContent::FlexStart };
        }
    }
    if c.has(LOGICAL_ITEMS) && s.wrap == UiFlexWrap::WrapReverse {
        s.align_items = flipped(s.align_items);
    }
    // left or right on the inline axis of the alignment container (its writing mode and direction), safe kept.
    let physical = |justify: UiJustify, side: &str, writing_mode: &str, direction: &str| {
        let start = writing_mode != "horizontal-tb" || (side == "left") != (direction == "rtl");
        UiJustify((if start { UiJustify::Start } else { UiJustify::End }).0 | (justify.0 & UiJustify::Safe.0))
    };
    if let Some(items) = c.justify_items_side {
        s.justify_items = physical(s.justify_items, items, &c.writing_mode, &c.direction);
    }
    if let Some(side) = c.justify_self_side {
        s.justify_self = physical(s.justify_self, side, &parent.writing_mode, &parent.direction);
    }
    if c.has(LOGICAL_CONTENT) && s.wrap == UiFlexWrap::WrapReverse {
        s.align_content = if s.align_content == UiAlignContent::FlexStart {
            UiAlignContent::FlexEnd
        } else if s.align_content == UiAlignContent::FlexEnd {
            UiAlignContent::FlexStart
        } else {
            s.align_content
        };
    }
    if c.has(LOGICAL_SELF) && parent.style.wrap == UiFlexWrap::WrapReverse {
        s.align_self = flipped(s.align_self);
    }
}

/// The core's writing mode for a computed one (SVG 1.1's names as Chromium reads them).
pub fn writing_mode_of(writing_mode: &str) -> UiWritingMode {
    match writing_mode {
        "vertical-rl" | "tb-rl" | "tb" => UiWritingMode::VerticalRl,
        "vertical-lr" => UiWritingMode::VerticalLr,
        "sideways-rl" => UiWritingMode::SidewaysRl,
        "sideways-lr" => UiWritingMode::SidewaysLr,
        _ => UiWritingMode::HorizontalTb,
    }
}
