//! The style the core lays out, once every declaration is in (the C# `Finish` and `LogicalAlignment`).

use super::Compilation;
use crate::computed::{ALIGN_ANCHOR_CENTER, ALIGN_ITEMS_SIDE, ALIGN_SELF_SIDE, JUSTIFY_ANCHOR_CENTER, JUSTIFY_ITEMS_SIDE, JUSTIFY_SELF_SIDE, Computed, LOGICAL_CONTENT, LOGICAL_ITEMS, LOGICAL_JUSTIFY, LOGICAL_SELF};
use crate::ui::*;
use std::collections::HashSet;

/// The elements `display: contents` leaves without a box: the replaced ones and the form controls (CSS Display 3, B).
pub(super) fn unboxed_contents(tag: &str) -> bool {
    matches!(
        tag,
        "img" | "svg" | "video" | "audio" | "canvas" | "iframe" | "object" | "embed" | "input" | "select" | "textarea" | "progress" | "meter"
            | "br" | "wbr"
    )
}

/// The text flags a block container's lines are laid out by, all inherited: `text-fit`, `text-orientation` and
/// `text-wrap-style`.
const LINES_OF_BLOCKS: u32 = 0b11 << 19 | 0b11 << 16 | 0b11_1111 << 9;

/// Those of an anonymous block, from the box it is in.
pub(super) fn anonymous_text_flags(around: &UiStyle) -> UiTextFlags {
    UiTextFlags(around.text_flags.0 & LINES_OF_BLOCKS)
}

/// What is left of a line break's style: Blink makes a `<br>` a text (`HTMLBRElement::CreateLayoutObject`), which has no
/// position, no float, no edges and no alignment of its own.
pub(super) fn break_style(s: &mut UiStyle) {
    let display = if matches!(s.display, UiDisplay::None | UiDisplay::Contents) { s.display } else { UiDisplay::Inline };
    *s = UiStyle {
        display,
        position: UiPosition::Static,
        clear: s.clear,
        writing_mode: s.writing_mode,
        text_direction: s.text_direction,
        text_align: s.text_align,
        white_space: s.white_space,
        text_flags: s.text_flags,
        ..UiStyle::initial()
    };
}

impl Compilation {
    pub(crate) fn finish(&mut self, c: &mut Computed, parent: &Computed, is_root: bool, tag: &str, sink: &mut HashSet<String>, best_effort: bool) -> UiStyle {
        let mut style = finish(c, parent, is_root, tag, sink, best_effort);
        // An old page's lines take nothing of a box's font where they hold none of its text, but for a list item's. (Its
        // rubies' boxes are the compiler's own.)
        if self.line_quirk && !matches!(c.display.as_str(), "list-item" | "ruby" | "ruby-base" | "ruby-text") && !matches!(tag, "ruby" | "rb" | "rt" | "rp") {
            style.text_flags = UiTextFlags(style.text_flags.0 | UiTextFlags::Hollow.0);
        }
        // Percentage heights go up through the blocks of auto height of a page in quirks mode (Quirks Mode §3.4; Chromium
        // 152: not through a table's cells, a flex or grid container, nor an absolutely positioned box).
        if self.quirks
            && style.height.unit == UiLength::Auto.unit
            && style.writing_mode == UiWritingMode::HorizontalTb
            && matches!(c.display.as_str(), "block" | "flow-root" | "inline-block" | "list-item")
            && !matches!(c.position.as_str(), "absolute" | "fixed")
        {
            style.margin_trim |= UiMarginTrim::Passes;
        }
        // A cell's height counts its padding and its borders there (§3.8).
        if self.quirks && c.display == "table-cell" && style.height.unit == UiLength::Points(0.0).unit {
            style.margin_trim |= UiMarginTrim::WholeHeight;
        }
        style
    }

    /// Whether an element is the html element of a quirks-mode document, or its body, that fills the viewport (Quirks
    /// Mode §3.5 and §3.6; Chromium's `LayoutBox::StretchesToViewport`): with `height: auto`, neither floating nor
    /// absolutely positioned, block-level (`UiMarginTrim::Fills`). Horizontal only: the core's room is a height.
    pub(crate) fn fills_viewport(&self, element: crate::html::ElementId, is_root: bool, c: &Computed, style: &UiStyle) -> bool {
        let html = |id: crate::html::ElementId| self.root_element == Some(id) && self.dom[id].tag == "html";
        // The body element: the html element's first child that is a body or a frameset (HTML §3.1.3).
        let body = || {
            self.dom[element].tag == "body"
                && self.dom[element].parent.is_some_and(|parent| {
                    html(parent)
                        && self.dom.elements(parent).find(|&e| matches!(self.dom[e].tag.as_str(), "body" | "frameset")) == Some(element)
                })
        };
        ((is_root && html(element)) || body())
            && style.height.unit == UiLength::Auto.unit
            && style.float == UiFloat::None
            && c.position != "absolute"
            && c.position != "fixed"
            && !matches!(
                style.display,
                UiDisplay::None
                    | UiDisplay::Contents
                    | UiDisplay::Inline
                    | UiDisplay::InlineBlock
                    | UiDisplay::InlineFlex
                    | UiDisplay::InlineTable
                    | UiDisplay::InlineGrid
                    | UiDisplay::InlineMath
            )
            && style.writing_mode == UiWritingMode::HorizontalTb
            && self.quirks
    }
}

/// The elements whose margins the browser's own sheet gives in Chromium's `__qem`, the unit of the quirky ones.
const QUIRKY: &[&str] =
    &["p", "h1", "h2", "h3", "h4", "h5", "h6", "ul", "ol", "dl", "dir", "menu", "blockquote", "pre", "xmp", "listing", "plaintext"];

impl Compilation {
    /// The margins a quirks-mode document drops (HTML §15.3.10, Chromium's `NGMarginStrut::quirky_positive_margin`): one
    /// the browser's own sheet gives to a paragraph, a heading or a list, first in the body or in a table cell, or last in a cell. A page's own margin stays, the same or not.
    pub(crate) fn quirky_margins(&mut self, element: crate::html::ElementId, parent: &Computed, style: &mut UiStyle) {
        if !QUIRKY.contains(&self.dom[element].tag.as_str())
            || style.writing_mode != UiWritingMode::HorizontalTb
            || !self.quirks
        {
            return;
        }
        let Some(around) = self.dom[element].parent else { return };
        let cell = matches!(self.dom[around].tag.as_str(), "td" | "th");
        if !(cell || self.dom[around].tag == "body") || !matches!(parent.display.as_str(), "block" | "flow-root" | "table-cell") {
            return;
        }
        let shown = |&&kid: &&crate::html::ElementId| {
            let kid = &self.dom[kid];
            if kid.is_text() {
                kid.text.as_deref().is_some_and(|text| !text.trim_ascii().is_empty())
            } else {
                !matches!(kid.tag.as_str(), "script" | "style" | "link" | "meta" | "title" | "template" | "noscript" | "#comment")
            }
        };
        let kids = &self.dom[around].children;
        let (start, end) = (kids.iter().find(shown) == Some(&element), cell && kids.iter().rev().find(shown) == Some(&element));
        if !start && !end {
            return;
        }
        let inline = self.dom[element].attr("style").map(str::to_string);
        let (own, _) = self.cascade.cascade_shared(&self.dom, element, inline.as_deref());
        let quirky = |side: &str| {
            let named = |property: &str| property == "margin" || property == "margin-block" || property.strip_prefix("margin-").is_some_and(|rest| rest == side || rest == if side == "top" { "block-start" } else { "block-end" });
            own.iter().rev().find(|d| named(d.declaration.property.as_str())).is_some_and(|d| &*d.source == super::DEFAULTS)
        };
        if start && quirky("top") {
            style.margin.top = UiLength::Points(0.0);
        }
        if end && quirky("bottom") {
            style.margin.bottom = UiLength::Points(0.0);
        }
    }
}

/// A `display: -webkit-box`, laid out as Chromium does: a flex container of one line, its `-webkit-box-*` in place of the
/// flex properties; vertical and clamped, a block flow root (an inline-block for `-webkit-inline-box`) whose lines stop
/// after the Nth (document ABI 32).
pub(super) fn legacy_box(c: &mut Computed) {
    let Some(legacy) = c.legacy_box.as_deref().copied() else { return };
    let Some(inline) = legacy.display else { return };
    if legacy.clamps() {
        c.display = if inline { "inline-block".into() } else { "flow-root".into() };
        c.style.line_clamp = legacy.line_clamp;
        return;
    }
    c.display = if inline { "inline-flex".into() } else { "flex".into() };
    let s = &mut c.style;
    s.direction = match (legacy.vertical, legacy.reverse) {
        (false, false) => UiFlexDirection::Row,
        (false, true) => UiFlexDirection::RowReverse,
        (true, false) => UiFlexDirection::Column,
        (true, true) => UiFlexDirection::ColumnReverse,
    };
    s.wrap = UiFlexWrap::NoWrap;
    s.justify_content = legacy.pack;
    s.align_items = legacy.align;
    c.safe &= !(crate::computed::SAFE_JUSTIFY | crate::computed::SAFE_ITEMS);
    c.set_logical(crate::computed::LOGICAL_JUSTIFY, false);
    c.set_logical(crate::computed::LOGICAL_ITEMS, false);
}

/// Display, position, borders, overflow: what decides the core's style.
pub fn finish(c: &mut Computed, parent: &Computed, is_root: bool, tag: &str, sink: &mut HashSet<String>, best_effort: bool) -> UiStyle {
    legacy_box(c);
    // (Its children's own `-webkit-box-*`, in place of `flex-grow`, `flex-shrink` and `order`: those do nothing there, nor
    // does `align-self`: Edge 159, probed; WPT css-flexbox `flexbox-safe-overflow-position-006`.)
    if parent.legacy_box.as_ref().is_some_and(|l| l.display.is_some() && !l.clamps()) {
        let (flex, group) = c.legacy_box.as_ref().map_or((0.0, 1), |l| (l.flex, l.group));
        c.style.grow = flex;
        c.style.shrink = flex;
        c.style.order = group;
        // (But for an absolute box between its two insets, which aligns itself in its containing block.)
        let inset = c.style.inset;
        let between = inset.top != UiLength::Auto && inset.bottom != UiLength::Auto;
        if !(between && matches!(c.position.as_ref() as &str, "absolute" | "fixed")) {
            c.style.align_self = UiAlign::Auto;
            c.safe &= !(crate::computed::SAFE_SELF | crate::computed::UNSAFE_SELF);
            c.set_logical(LOGICAL_SELF, false);
            c.self_sides &= !ALIGN_SELF_SIDE;
        }
    }
    // A copy taken first, as the C# does: what follows changes `c.style.float` alone for the blockification test. The
    // bits of document ABI 48 that this function adds are taken off first (it may finish a style twice).
    let mut s = *c.style;
    s.wrap = UiFlexWrap(s.wrap.0 & 0xff);
    for align in [&mut s.align_items.0, &mut s.align_self.0, &mut s.align_content.0, &mut s.justify_content.0] {
        *align &= !(UiAlign::Safe.0 | UiAlign::Unsafe.0);
    }
    // An absolutely positioned or fixed box does not float; a float is blockified, as they are.
    if c.position == "absolute" || c.position == "fixed" {
        c.style.float = UiFloat::None;
    }
    // In a ruby, its annotations and the inline boxes in them, a box is an inline one and does not float (CSS Ruby 1 §2.2,
    // inlinification; Blink's `StyleAdjuster`, Chromium 152).
    let in_ruby = parent.ruby_inside && !(c.position == "absolute" || c.position == "fixed");
    let floats = c.style.float != UiFloat::None;
    if in_ruby && floats {
        c.style.float = UiFloat::None;
        s.float = UiFloat::None;
    }
    let blockify = matches!(c.parent_display.as_deref().unwrap_or(&parent.display), "flex" | "inline-flex" | "grid" | "inline-grid")
        || c.position == "absolute"
        || c.position == "fixed"
        || tag == "html"
        || floats;
    let ruby = c.ruby;
    // `math` on what is no element of MathML is `flow` (Blink's `StyleAdjuster`).
    if c.display.ends_with("math") && !super::mathml::is_math(tag) {
        c.display = if c.display == "block-math" { "block".into() } else { "inline".into() };
    }
    let mut display = c.display.as_str();
    // display: contents: the root's is block; a replaced element's or a form control's is none.
    if display == "contents" {
        if tag == "html" {
            display = "block";
        } else if unboxed_contents(tag) {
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
    if in_ruby {
        display = match display {
            // (A ruby that is a block is an inline one there.)
            "block" if ruby != 0 => "inline",
            "block" | "flow-root" => "inline-block",
            "list-item" => "inline",
            "flex" => "inline-flex",
            "grid" => "inline-grid",
            "table" => "inline-table",
            "block-math" => "inline-math",
            d => d,
        };
    }
    let ruby_inside = ruby == super::ruby::CONTAINER || in_ruby && matches!(display, "inline" | "contents");
    // A box with an `appearance` other than none is never an inline box or a table's part, whatever the element: an
    // inline-block, a block for a list item or a table (Blink's LayoutTheme::AdjustStyle, before it looks at the element;
    // Chromium 152, WPT css-ui `appearance-auto-001`: an `<a>` with `appearance: auto` is an inline-block 18 px high).
    // (Nor is a fieldset, always a block container: Blink's HTMLFieldSetElement::CreateLayoutObject.)
    let themed = match display {
        "table" | "table-row-group" | "table-header-group" | "table-footer-group" | "table-row" | "table-cell" | "table-caption"
        | "table-column" | "table-column-group"
            if tag == "fieldset" =>
        {
            Some("block")
        }
        // (A replaced element is no part of a table, but a block; a gauge, drawn as the platform's, an inline-block:
        // Chromium 152, WPT CSS2 `outline-applies-to-016`.)
        "table-row-group" | "table-header-group" | "table-footer-group" | "table-row" | "table-cell" | "table-caption" | "table-column"
        | "table-column-group"
            if matches!(tag, "img" | "svg" | "video" | "audio" | "canvas" | "iframe" | "embed") =>
        {
            Some("block")
        }
        "table-row-group" | "table-header-group" | "table-footer-group" | "table-row" | "table-cell" | "table-caption" | "table-column"
        | "table-column-group"
            if matches!(tag, "progress" | "meter") =>
        {
            Some(if c.appearance == "none" { "block" } else { "inline-block" })
        }
        _ if !themed_look(&c.appearance) => None,
        "inline" | "inline-table" | "table-row-group" | "table-header-group" | "table-footer-group" | "table-row" | "table-cell"
        | "table-caption" | "table-column" | "table-column-group" => Some("inline-block"),
        "list-item" | "table" => Some("block"),
        _ => None,
    };
    if let Some(themed) = themed {
        display = themed;
    }
    s.display = match display {
        // MathML boxes (MathML Core §3.1, document ABI 42), laid out by their MathML layout.
        "block-math" => UiDisplay::Math,
        "inline-math" => UiDisplay::InlineMath,
        // The root element starts the page's formatting context (Chromium): its children's margins do not collapse
        // through it. So does a fieldset, which holds its floats (Arch Linux's search box).
        "block" | "list-item" => {
            if matches!(tag, "html" | "fieldset") {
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
    // The lines the boxes around it draw on their text stop at a box out of the flow, one that floats, and one that is an
    // atom of its line (CSS Text Decoration 3 §2; Edge 159, an item of a flex container that floats included). At a
    // ruby's annotation too.
    if floats
        || tag == "rt"
        || c.position == "absolute"
        || c.position == "fixed"
        || matches!(s.display, UiDisplay::InlineBlock | UiDisplay::InlineFlex | UiDisplay::InlineGrid | UiDisplay::InlineTable)
    {
        (c.underline_inherited, c.overline_inherited, c.line_through_inherited) = (false, false, false);
        c.decoration_inherited_rgba = 0;
        c.decoration_inherited_style = None;
    }
    let left_to_right_over = match c.unicode_bidi {
        UiTextFlags::UnicodeBidiBidiOverride | UiTextFlags::UnicodeBidiIsolateOverride => c.direction == "ltr",
        UiTextFlags::None => parent.left_to_right_over && matches!(display, "inline" | "contents"),
        _ => false,
    };
    if c.left_to_right_over != left_to_right_over {
        c.left_to_right_over = left_to_right_over;
    }
    if c.ruby_inside != ruby_inside {
        c.ruby_inside = ruby_inside;
    }
    if c.display == "none" {
        s.display = UiDisplay::None;
    }
    // Its computed display too (a list item made a block has no marker), and an inline box's unicode-bidi no more.
    if let Some(themed) = themed {
        c.display = themed.into();
        inline_box_only(&mut s);
    }
    // `<center>` and the align attribute (`text-align: -webkit-center`) place the blocks too, not their lines alone: a
    // child without margins on the line goes as if they were auto (Blink's ComputeMarginsForInlineDirection). One with
    // margins of its own keeps them (Blink centres its margin box; a cell no wider than it, Hacker News' vote arrows,
    // shows the same). A table takes none of it into its cells (StyleAdjuster). A child justified otherwise than `normal`,
    // by its `justify-self` or its parent's `justify-items`, goes where that puts it (Chromium 152, probed: `stretch`,
    // `start`, `left` or `center` win over `-webkit-right`; WPT css-align `blocks/justify-self-text-align`).
    let justify = match UiJustify(s.justify_self.0 & 0xff) {
        UiJustify::Auto => UiJustify(parent.style.justify_items.0 & 0xff),
        own => own,
    };
    if !blockify
        && matches!(s.display, UiDisplay::Block | UiDisplay::FlowRoot | UiDisplay::Flex | UiDisplay::Grid | UiDisplay::Table)
        && [s.margin.left, s.margin.right].iter().all(|m| *m == UiLength::Zero || *m == UiLength::Points(0.0))
        && matches!(justify, UiJustify::Auto | UiJustify::Normal)
    {
        match parent.text_align.as_str() {
            "-webkit-center" => (s.margin.left, s.margin.right) = (UiLength::Auto, UiLength::Auto),
            "-webkit-right" if parent.direction != "rtl" => s.margin.left = UiLength::Auto,
            "-webkit-left" if parent.direction == "rtl" => s.margin.right = UiLength::Auto,
            _ => {}
        }
    }
    if tag == "table" && c.text_align.starts_with("-webkit-") {
        c.text_align = "start".into();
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
    let snap = super::build::line_width;
    s.border = UiEdges::new(
        snap(if c.styled_left { c.border_left } else { 0.0 }),
        snap(if c.styled_top { c.border_top } else { 0.0 }),
        snap(if c.styled_right { c.border_right } else { 0.0 }),
        snap(if c.styled_bottom { c.border_bottom } else { 0.0 }),
    );
    // Paint containment clips what overflows its padding box, as overflow: clip (here hidden, which the core clips).
    let paint_contained = (c.paint_contained || c.context_reasons & crate::computed::context::CONTENT_VISIBILITY != 0) && containable(&s);
    if paint_contained && c.overflow_x == "visible" && c.overflow_y == "visible" {
        (c.overflow_x, c.overflow_y) = ("clip".into(), "clip".into());
    }
    // overflow-x and overflow-y, the computed pair (document ABI 48: overflow-y in the word's bits 8 to 11), as Blink 158's
    // StyleAdjuster::AdjustOverflow (style_adjuster.cc) with SingleAxisScrollContainers: visible beside a scrolling axis
    // (hidden, scroll, auto) is auto, clip beside one stays clip; a table takes only hidden and visible, a conflicting
    // pair there both visible. overlay is auto.
    let overlay = |axis: &str| if axis == "overlay" { "auto".to_string() } else { axis.to_string() };
    let (mut x, mut y) = (overlay(&c.overflow_x), overlay(&c.overflow_y));
    let scrolls = |axis: &str| matches!(axis, "hidden" | "scroll" | "auto");
    if matches!(s.display, UiDisplay::Table | UiDisplay::InlineTable) && (scrolls(&x) || scrolls(&y)) {
        for axis in [&mut x, &mut y] {
            if axis != "hidden" {
                *axis = "visible".into();
            }
        }
        if x == "visible" {
            y = "visible".into();
        } else if y == "visible" {
            x = "visible".into();
        }
    } else if scrolls(&y) {
        if x == "visible" {
            x = "auto".into();
        }
    } else if scrolls(&x) && y == "visible" {
        y = "auto".into();
    }
    let axis = |axis: &str| match axis {
        "hidden" => UiOverflow::Hidden,
        "scroll" => UiOverflow::Scroll,
        "auto" => UiOverflow::Auto,
        "clip" => UiOverflow::Clip,
        _ => UiOverflow::Visible,
    };
    s.overflow = UiOverflow(lot48::overflow_word(axis(&x), axis(&y)).0 | c.scrollbar_gutter);
    // An svg's picture is cut at its box as it is drawn: hidden, as the browser's sheet has it, the core only sizes it as
    // what scrolls, whose automatic minimum is 0 (an icon in a row too narrow for it; Chromium 152, WPT css-overflow
    // `display-flex-svg-overflow-default`), and cuts what round corners take.
    if tag == "svg" && x == "hidden" && y == "hidden" {
        for least in [&mut s.min_width, &mut s.min_height] {
            if least.unit == UiLengthUnit::Auto {
                *least = UiLength::Zero;
            }
        }
        if c.radii == UiCorners::default() && c.radii_percent == UiCorners::default() {
            s.overflow = UiOverflow::Visible;
        }
    }
    // A table's row groups, rows, column groups and columns are laid out in their table's direction and writing mode,
    // whatever their own: Blink's StyleAdjuster gives them their parent's writing mode (CSS Writing Modes 4 §2.1: it does
    // not apply to them), and its table layout places the cells in the table's direction (CSS 2.1 §17.5, WPT CSS2
    // `direction-applies-to-001`). Their own direction stays theirs, for their cells to inherit.
    let track = matches!(
        s.display,
        UiDisplay::TableRowGroup
            | UiDisplay::TableHeaderGroup
            | UiDisplay::TableFooterGroup
            | UiDisplay::TableRow
            | UiDisplay::TableColumn
            | UiDisplay::TableColumnGroup
    );
    if track {
        // Nor does overflow, whatever it computes to, nor paint containment's clip (Chromium 152, probed: a row `overflow:
        // hidden` cuts nothing, one that scrolls has no scrollbar and goes on in the next column).
        s.overflow = UiOverflow::Visible;
    }
    if track && !is_root {
        // (Its font keeps the orientation its declared mode gave it, for its cells' `ch` too: Blink's FontBuilder has set
        // it before StyleAdjuster comes.)
        if c.writing_mode != parent.writing_mode && super::apply::upright_text(c) {
            std::rc::Rc::make_mut(&mut c.text_other).insert(super::apply::UPRIGHT_FONT.into(), "1".into());
        }
        c.writing_mode = parent.writing_mode.clone();
    } else {
        c.table_direction = c.direction.clone();
    }
    // The direction (document ABI 27): inherited, sent on every node; rtl reverses the inline axis in the core.
    s.text_direction = if c.table_direction == "rtl" { UiTextDirection::Rtl } else { UiTextDirection::Ltr };
    // The writing mode (document ABI 25): the core lays the box's content out in it.
    s.writing_mode = writing_mode_of(&c.writing_mode);
    // An inline box of another writing mode than its parent's is an inline-block (CSS Writing Modes 3 §3.1).
    if s.display == UiDisplay::Inline && writing_mode_of(&parent.writing_mode) != writing_mode_of(&c.writing_mode) && !is_root {
        s.display = UiDisplay::InlineBlock;
    }
    logical_alignment(c, &mut s, parent);
    // Document ABI 48: safe or-ed into the four alignments (LF_UI_ALIGN_SAFE), flex-line-count above flex-wrap, and a
    // collapsed table track (LF_UI_TABLE_TRACK_COLLAPSED, on the track displays only; visibility: collapse elsewhere is
    // hidden).
    use crate::computed::{SAFE_CONTENT, SAFE_ITEMS, SAFE_JUSTIFY, SAFE_SELF};
    let safe = |bit: u8| if c.safe & bit != 0 { UiAlign::Safe.0 } else { 0 };
    s.align_items.0 |= safe(SAFE_ITEMS);
    s.align_self.0 |= safe(SAFE_SELF);
    // unsafe, written, changes an absolute box's place alone (LF_UI_ALIGN_UNSAFE).
    let absolute = s.position == UiPosition::Absolute || s.position == UiPosition::Fixed;
    if !absolute {
        s.justify_self.0 &= !UiJustify::Unsafe.0;
    } else if c.safe & crate::computed::UNSAFE_SELF != 0 {
        s.align_self.0 |= UiAlign::Unsafe.0;
    }
    s.align_content.0 |= safe(SAFE_CONTENT);
    // Written on a block container, whose content is safe otherwise.
    let lines = matches!(s.display, UiDisplay::Flex | UiDisplay::InlineFlex | UiDisplay::Grid | UiDisplay::InlineGrid);
    if c.safe & crate::computed::UNSAFE_CONTENT != 0 && !lines {
        s.align_content.0 |= UiAlign::Unsafe.0;
    }
    s.justify_content.0 |= safe(SAFE_JUSTIFY);
    s.wrap.0 |= u32::from(c.flex_line_count) << lot48::FLEX_LINE_COUNT_SHIFT;
    let track = matches!(
        s.display,
        UiDisplay::TableRow
            | UiDisplay::TableRowGroup
            | UiDisplay::TableHeaderGroup
            | UiDisplay::TableFooterGroup
            | UiDisplay::TableColumn
            | UiDisplay::TableColumnGroup
    );
    s.table_layout.0 = (s.table_layout.0 & !UiTableLayout::TrackCollapsed.0) | if c.collapsed && track { UiTableLayout::TrackCollapsed.0 } else { 0 };
    // Document ABI 50: its `border-style: hidden` sides (LF_UI_BORDER_HIDDEN_*), which win the conflicts of a
    // collapsing table's borders (CSS 2 §17.6.2.1).
    let hidden = |style: &crate::atom::Atom, bit: u32| if *style == "hidden" { bit } else { 0 };
    s.table_layout.0 = (s.table_layout.0 & !border_hidden::ALL)
        | hidden(&c.border_style_top, border_hidden::TOP)
        | hidden(&c.border_style_right, border_hidden::RIGHT)
        | hidden(&c.border_style_bottom, border_hidden::BOTTOM)
        | hidden(&c.border_style_left, border_hidden::LEFT);
    // transform, translate, rotate, scale, offset and transform-origin, folded into one 2D map (document ABI 37): the core draws the
    // box and everything inside it through it (moves and scales in its rectangles, rotations, skews and flips as a matrix
    // the view draws through).
    if let Some(m) = c.motion.as_deref()
        && (m.transform.is_some() || m.translate.is_some() || m.rotate.is_some() || m.scale.is_some() || m.offset.is_some())
        && let Some(transform) = super::transform::TransformSource::of_motion(m, transform_inset(m, &s)).and_then(|t| t.matrix())
    {
        s.transform = transform.to_ui();
    }
    // text-indent (document ABI 38), inherited: the core indents the first line of a block container's content by it.
    // It goes with the strut fields; a box sent without a font sends none (the host's document).
    s.text_indent = super::build::text_indent_of(c).unwrap_or(UiLength::Auto);
    // word-spacing, with them as well: the tab stops of its lines are counted in its own spaces.
    s.word_spacing = super::build::word_spacing_of(c).unwrap_or(0.0);
    // white-space, with the strut fields too: whether a line breaks between the boxes it holds (two pictures side by side).
    s.white_space = super::build::ui_white_space(&c.white_space);
    // unicode-bidi (document ABI 41): what an inline box opens for the bidi algorithm, in text_flags bits 4 to 6 with
    // its strut fields. Of the other boxes, an override is around their lines, and with `plaintext` each paragraph has its
    // own direction, which moves its lines unless `text-align` names a side (`inline_box_only` clears it where the box
    // stops being an inline one).
    // text-wrap-style (bits 19 and 20), text-orientation (bits 16 and 17) and text-fit (bits 9 to 14), inherited: how a
    // block container's lines are chosen, the baseline of vertical ones, how they are scaled, with its strut fields.
    s.text_flags = if s.display == UiDisplay::Inline {
        c.unicode_bidi
    } else {
        let bidi = match c.unicode_bidi {
            UiTextFlags::UnicodeBidiPlaintext if matches!(c.text_align.as_str(), "left" | "right" | "-webkit-left" | "-webkit-right") => {
                UiTextFlags::UnicodeBidiPlaintextAligned
            }
            bidi @ (UiTextFlags::UnicodeBidiPlaintext | UiTextFlags::UnicodeBidiBidiOverride | UiTextFlags::UnicodeBidiIsolateOverride) => bidi,
            _ => UiTextFlags::None,
        };
        UiTextFlags(super::build::text_wrap_of(c).0 & LINES_OF_BLOCKS | bidi.0)
    };
    // column-gap: normal is 1em in a multi-column container, a block container with a count or a width (document ABI 44:
    // the core takes the style's column gap; Blink: ComputedStyle::ColumnGap's normal, the font size).
    if c.column_gap_normal
        && (c.column_count > 0 || c.column_width > 0.0 || c.column_height > 0.0)
        && matches!(s.display, UiDisplay::Block | UiDisplay::FlowRoot | UiDisplay::InlineBlock)
    {
        s.column_gap = UiLength::Points(c.font_size);
    }
    // So is row-gap: normal, between the rows of its columns (Edge 159, probed).
    if s.row_gap.unit == UiLengthUnit::Auto
        && (c.column_count > 0 || c.column_width > 0.0 || c.column_height > 0.0)
        && matches!(s.display, UiDisplay::Block | UiDisplay::FlowRoot | UiDisplay::InlineBlock)
    {
        s.row_gap = UiLength::Points(c.font_size);
    }
    // orphans and widows (document ABI 45), inherited: the core reads them on a block container.
    (s.orphans, s.widows) = (c.orphans, c.widows);
    // text-box-trim, and the edges of its lines (document ABI 52). (A fieldset's lines are in its anonymous content box,
    // which has none: Chromium 152.)
    if tag != "fieldset" {
        s.margin_trim.0 |= u32::from(c.text_box) << 8;
    }
    // (A replaced element or a form control on a line is no inline box.)
    let atomic = s.display == UiDisplay::Inline && unboxed_contents(tag) && !matches!(tag, "br" | "wbr");
    if s.contain.has(UiContain::Size) && !atomic && (!size_containable(&s) || c.ruby == super::ruby::TEXT) {
        s.contain.0 &= !UiContain::Size.0;
    }
    // Nor a preferred ratio to a table's inner boxes (CSS Sizing 4 §5.1; Edge 159, WPT css-sizing
    // `aspect-ratio/table-element-001`), whose computed value stays.
    let ratio = s.aspect_ratio;
    if (UiDisplay::TableRowGroup.0..=UiDisplay::TableCell.0).contains(&s.display.0) || matches!(s.display, UiDisplay::TableColumn | UiDisplay::TableColumnGroup) {
        s.aspect_ratio = 0.0;
    }
    let declared = c.style.inset;
    c.style = s.into();
    c.style.aspect_ratio = ratio;
    // (A static box's insets move nothing, and are its computed values all the same: `inherit` copies them.)
    if s.position == UiPosition::Static && declared != s.inset {
        c.style.inset = declared;
    }
    // Layout or paint containment, content-visibility and a size query's container: a formatting context of its own.
    use crate::computed::context::{CONTAIN_LAYOUT, CONTENT_VISIBILITY};
    if s.display == UiDisplay::Block && (c.context_reasons & (CONTAIN_LAYOUT | CONTENT_VISIBILITY) != 0 || c.container_type != 0) {
        s.display = UiDisplay::FlowRoot;
    }
    s.contain |= held_by(c, &s, tag == "html");
    if c.skips_contents() {
        if atomic || containable(&s) {
            s.contain |= UiContain::Size;
        } else {
            c.context_reasons &= !crate::computed::context::CONTENT_HIDDEN;
        }
    }
    s
}

/// The insets of a box of the top layer: an axis with none of its own (nor any its `anchor` gives it) at the page's
/// start, where Blink's static position of such a box is, not after the page's last box.
/// `position-area` (CSS Anchor Positioning 1 §3) on an absolutely positioned box with a default anchor: the area of its containing block the anchor's edges cut out is where its insets
/// start from, an `auto` one 0, each edge on the anchor a rule (`anchor::AnchorRule`), and its `normal` self-alignment
/// goes toward the anchor: `end` in the tracks before it, `start` in those after it, `center` in its own; across all
/// three it is centered on the anchor (between two rules at its center when its size is definite).
/// As Chromium 158 (WPT css-anchor-position `position-area-align-justify`: in a 300 square, an anchor at 100 to 200
/// on both axes and insets 10 15 20 25, a box 10 square at `top span-left` is at 175, 70). An axis whose insets read an
/// anchor already keeps them. Returns the element's spec, its area made rules.
/// `around`: its containing block's flow (`Compilation::flow_around`).
pub(super) fn position_area(c: &Computed, around: crate::anchor::Flow, s: &mut UiStyle) -> Option<std::rc::Rc<crate::anchor::AnchorSpec>> {
    let mut spec = c.anchor.clone()?;
    let own_flow = crate::anchor::Flow::of(&c.writing_mode, &c.direction);
    if !spec.rules.is_empty() || !spec.formulas.is_empty() {
        let spec = std::rc::Rc::make_mut(&mut spec);
        spec.rules.iter_mut().for_each(|rule| rule.resolve(around, own_flow));
        spec.formulas.iter_mut().for_each(|formula| formula.resolve(around, own_flow));
    }
    let applies = matches!(c.position.as_str(), "absolute" | "fixed") && spec.target.is_some();
    let Some(value) = spec.area.clone() else {
        if applies && c.self_sides & (ALIGN_ANCHOR_CENTER | JUSTIFY_ANCHOR_CENTER) != 0 {
            anchor_center(c, std::rc::Rc::make_mut(&mut spec));
        }
        return Some(spec);
    };
    let rtl = c.direction == "rtl";
    let tracks = crate::anchor::area(&value, around, own_flow).filter(|_| applies);
    let own = std::rc::Rc::make_mut(&mut spec);
    own.area = None;
    let Some(tracks) = tracks else { return Some(spec) };
    let px = |length: UiLength| if length.unit == UiLengthUnit::Points { length.value } else { 0.0 };
    // (What the page wrote, for the core: it lays the box out in the area itself.)
    let insets = [s.inset.left, s.inset.top, s.inset.right, s.inset.bottom];
    let autos = insets.iter().enumerate().map(|(at, inset)| u8::from(inset.unit == UiLengthUnit::Auto) << at).sum();
    let normal = [matches!(UiJustify(s.justify_self.0 & 0xff), UiJustify::Auto | UiJustify::Normal), matches!(s.align_self, UiAlign::Auto | UiAlign::Normal)];
    let mut zone = crate::anchor::AnchorZone { tracks, autos, ways: u8::from(normal[0]) | u8::from(normal[1]) << 1 };
    for (axis, mask) in tracks.into_iter().enumerate() {
        // Rule properties: 0 left, 1 top, 2 right, 3 bottom.
        let (start, end) = (axis as u8, axis as u8 + 2);
        if own.anchors(&[start, end]) {
            continue;
        }
        zone.ways |= 4 << axis;
        let insets = &mut s.inset;
        let (start_inset, end_inset) = if axis == 0 { (&mut insets.left, &mut insets.right) } else { (&mut insets.top, &mut insets.bottom) };
        let definite = (if axis == 0 { s.width } else { s.height }).unit == UiLengthUnit::Points;
        let (first, last) = (mask.trailing_zeros(), 7 - mask.leading_zeros());
        let rule = |property: u8, along: f64, offset: f64| crate::anchor::AnchorRule { property, name: None, along, offset };
        if mask == 7 && definite {
            own.rules.push(rule(start, 0.5, 0.0));
            own.rules.push(rule(end, 0.5, 0.0));
        } else {
            if first == 0 {
                if start_inset.unit == UiLengthUnit::Auto {
                    *start_inset = UiLength::Points(0.0);
                }
            } else {
                own.rules.push(rule(start, if first == 1 { 0.0 } else { 1.0 }, px(*start_inset)));
            }
            if last == 2 {
                if end_inset.unit == UiLengthUnit::Auto {
                    *end_inset = UiLength::Points(0.0);
                }
            } else {
                own.rules.push(rule(end, if last == 1 { 1.0 } else { 0.0 }, px(*end_inset)));
            }
        }
        // Toward the anchor: physical along x, the core's justify-self logical (its start on the right in rtl).
        let (before, after) = if axis == 0 && rtl { (false, true) } else { (true, false) };
        let toward = match mask {
            1 | 3 => Some(before),
            4 | 6 => Some(after),
            _ => None,
        };
        if axis == 0 && matches!(UiJustify(s.justify_self.0 & 0xff), UiJustify::Auto | UiJustify::Normal) {
            s.justify_self = match toward {
                Some(true) => UiJustify::End,
                Some(false) => UiJustify::Start,
                None => UiJustify::Center,
            };
        }
        if axis == 1 && matches!(s.align_self, UiAlign::Auto | UiAlign::Normal) {
            s.align_self = match toward {
                Some(true) => UiAlign::FlexEnd,
                Some(false) => UiAlign::FlexStart,
                None => UiAlign::Center,
            };
        }
    }
    if c.self_sides & (ALIGN_ANCHOR_CENTER | JUSTIFY_ANCHOR_CENTER) != 0 {
        anchor_center(c, own);
        // (Centered on the anchor over the three tracks already, as `normal` is there.)
        for (axis, bit) in [(0, JUSTIFY_ANCHOR_CENTER), (1, ALIGN_ANCHOR_CENTER)] {
            zone.ways |= u8::from(c.self_sides & bit != 0 && !own.rules.iter().any(|rule| rule.property == axis + 6)) << axis;
        }
    }
    own.zone = Some(zone);
    Some(spec)
}

impl super::Compilation {
    /// The flow of the containing block of an absolute or fixed element: the nearest box around it that holds it, else the
    /// window, whose flow is the body's (CSS Writing Modes 4 §8.1; Chromium 152, measured).
    pub(super) fn flow_around(&self, element: crate::html::ElementId, fixed: bool) -> crate::anchor::Flow {
        let flow = |c: &Computed| crate::anchor::Flow::of(&c.writing_mode, &c.direction);
        let (mut at, mut body, mut top) = (self.dom[element].parent, None, None);
        while let Some(e) = at {
            if let Some(c) = self.computed.get(&e) {
                if self.holders.get(&e).is_some_and(|&holds_fixed| holds_fixed || !fixed) {
                    return flow(c);
                }
                (body, top) = (top, Some(flow(c)));
            }
            at = self.dom[e].parent;
        }
        body.or(top).unwrap_or_default()
    }

    /// The computed values and the style of an element under each @position-try rule its `position-try-fallbacks` names, each
    /// `position-area` and each `flip-start`, in their order: its own with the rule's declarations over them (CSS Anchor Positioning 1 §5.3: only insets, margins,
    /// sizes, self-alignment and what anchors it). None for a name without a rule, which is no option.
    pub(super) fn position_tries(&mut self, element: crate::html::ElementId, c: &Computed, parent: &Computed, style: &UiStyle) -> Vec<Option<(Computed, UiStyle)>> {
        let made = |d: &(Option<String>, u8)| d.0.is_some() || d.1 & crate::anchor::FLIP_START != 0;
        let Some(anchor) = c.anchor.as_deref().filter(|a| a.declared.iter().any(made)) else { return Vec::new() };
        if !matches!(c.position.as_str(), "absolute" | "fixed") {
            return Vec::new();
        }
        let accepted = |p: &str| {
            ["inset", "margin", "min-", "max-"].iter().any(|start| p.starts_with(start))
                || matches!(p, "left" | "top" | "right" | "bottom" | "width" | "height" | "inline-size" | "block-size")
                || matches!(p, "align-self" | "justify-self" | "place-self" | "position-anchor" | "position-area")
        };
        // (An important declaration of the element's own is over the rule's.)
        let inline = if self.dom[element].is_foreign() { None } else { self.dom[element].attr("style") };
        let own = self.cascade.cascade_shared(&self.dom, element, inline).0;
        let important: Vec<_> = own.iter().map(|d| d.declaration.clone()).filter(|d| d.important && accepted(&d.property)).collect();
        let mut out = Vec::new();
        for (name, flips) in anchor.declared.iter().take(MOST_TRIES) {
            let turned = flips & crate::anchor::FLIP_START != 0;
            let rule = match name {
                Some(area) if crate::anchor::is_area(area) => {
                    Some(std::rc::Rc::new(vec![crate::css_parser::Declaration { property: "position-area".into(), value: area.clone(), important: false }]))
                }
                Some(name) => self.cascade.position_tries.get(name).cloned(),
                None => turned.then(Default::default),
            };
            out.push(rule.map(|declarations| {
                let mut tried = c.clone();
                let (mut sink, mut not_drawn) = Default::default();
                for d in declarations.iter().filter(|d| accepted(&d.property) && !d.important).chain(important.iter().map(|d| &**d)) {
                    self.apply(&mut tried, parent, d, &mut sink, &mut not_drawn, false);
                }
                // (What the build made of the element's own values stays where the rule changes none.)
                let mut of = style.clone();
                let (own, new) = (&c.style, &tried.style);
                macro_rules! take {
                    ($($field:ident),*) => { $(if own.$field != new.$field { of.$field = new.$field; })* };
                }
                take!(inset, margin, width, height, min_width, min_height, max_width, max_height, align_self, justify_self);
                if turned {
                    let around = self.flow_around(element, c.is_fixed);
                    turn_over(&mut tried, &mut of, around.corner_is_main());
                }
                (tried, of)
            }));
        }
        out
    }
}

/// A box's insets, margins, sizes, self-alignment and what they read of anchors, across the diagonal of its containing block's
/// start corner (`flip-start`, CSS Anchor Positioning 1 §5.1): of the top left one (`main`), or of the top right one.
fn turn_over(c: &mut Computed, of: &mut UiStyle, main: bool) {
    let turned = |mut e: UiEdgeLengths| {
        if main {
            std::mem::swap(&mut e.left, &mut e.top);
            std::mem::swap(&mut e.right, &mut e.bottom);
        } else {
            std::mem::swap(&mut e.left, &mut e.bottom);
            std::mem::swap(&mut e.right, &mut e.top);
        }
        e
    };
    (of.inset, of.margin) = (turned(of.inset), turned(of.margin));
    (of.width, of.height) = (of.height, of.width);
    (of.min_width, of.min_height) = (of.min_height, of.min_width);
    (of.max_width, of.max_height) = (of.max_height, of.max_width);
    let align = match UiJustify(of.justify_self.0 & 0xff) {
        UiJustify::Start => UiAlign::FlexStart,
        UiJustify::End => UiAlign::FlexEnd,
        UiJustify::Center => UiAlign::Center,
        UiJustify::Stretch => UiAlign::Stretch,
        UiJustify::Normal => UiAlign::Normal,
        _ => UiAlign::Auto,
    };
    of.justify_self = match of.align_self {
        UiAlign::FlexStart => UiJustify::Start,
        UiAlign::FlexEnd => UiJustify::End,
        UiAlign::Center => UiJustify::Center,
        UiAlign::Stretch => UiJustify::Stretch,
        UiAlign::Normal => UiJustify::Normal,
        _ => UiJustify::Auto,
    };
    of.align_self = align;
    let centered = c.self_sides & (ALIGN_ANCHOR_CENTER | JUSTIFY_ANCHOR_CENTER);
    if centered == ALIGN_ANCHOR_CENTER || centered == JUSTIFY_ANCHOR_CENTER {
        c.self_sides ^= ALIGN_ANCHOR_CENTER | JUSTIFY_ANCHOR_CENTER;
    }
    if let Some(anchor) = &mut c.anchor {
        std::rc::Rc::make_mut(anchor).turn(main);
    }
}

/// The options of `position-try-fallbacks` read, no more than the core tries in a layout (`MAX_ANCHOR_FALLBACKS`): each
/// @position-try rule of a longer list would be computed for every element that has it.
const MOST_TRIES: usize = 16;

/// An element's fallbacks as its record holds them: its flips, and each @position-try rule as what it changes of `style`,
/// the element's own (`Compilation::position_tries`).
pub(super) fn position_fallbacks(spec: &mut crate::anchor::AnchorSpec, around: crate::anchor::Flow, style: &UiStyle, tried: Vec<Option<(Computed, UiStyle)>>) {
    use crate::anchor::{AnchorTry, TRY};
    let mut tried = tried.into_iter();
    for (name, flips) in std::mem::take(&mut spec.declared).into_iter().take(MOST_TRIES) {
        let found = tried.next().flatten();
        // (`flip-x` is one of the two others, whichever axis is x there; two of the same undo one another.)
        let across = |on: bool, block: bool| if !on { 0 } else if block { 1 } else { 2 };
        let flips = flips & 3 ^ across(flips & crate::anchor::FLIP_X != 0, around.vertical) ^ across(flips & crate::anchor::FLIP_Y != 0, !around.vertical);
        if name.is_none() && found.is_none() {
            spec.fallbacks.push(flips);
        }
        let Some((c, mut of)) = found else { continue };
        let own = position_area(&c, around, &mut of).map(|own| (*own).clone()).unwrap_or_default();
        let pairs = [
            (style.inset.left, of.inset.left),
            (style.inset.top, of.inset.top),
            (style.inset.right, of.inset.right),
            (style.inset.bottom, of.inset.bottom),
            (style.width, of.width),
            (style.height, of.height),
            (style.margin.left, of.margin.left),
            (style.margin.top, of.margin.top),
            (style.margin.right, of.margin.right),
            (style.margin.bottom, of.margin.bottom),
            (style.min_width, of.min_width),
            (style.min_height, of.min_height),
            (style.max_width, of.max_width),
            (style.max_height, of.max_height),
        ];
        // (A size by its content, `min-content` and its like, is not told: the element's own stays.)
        let length = |l: UiLength| match l.unit {
            UiLengthUnit::Auto => Some(None),
            UiLengthUnit::Points => Some(Some([l.value, 0.0])),
            UiLengthUnit::Percent => Some(Some([0.0, l.value])),
            UiLengthUnit::Calc => Some(Some([l.value, f32::from_bits(l.reserved) as f64])),
            _ => None,
        };
        let lengths = pairs.iter().enumerate().filter(|(_, (a, b))| a != b).filter_map(|(at, (_, b))| Some((at as u8, length(*b)?))).collect();
        let justify = match UiJustify(of.justify_self.0 & 0xff) {
            UiJustify::Start => 1,
            UiJustify::End => 2,
            UiJustify::Center => 3,
            UiJustify::Stretch => 4,
            _ => 5,
        };
        let align = match of.align_self {
            UiAlign::FlexStart => 1,
            UiAlign::FlexEnd => 2,
            UiAlign::Center => 3,
            UiAlign::Stretch => 4,
            _ => 5,
        };
        let alignment = [if of.justify_self == style.justify_self { 0 } else { justify }, if of.align_self == style.align_self { 0 } else { align }];
        spec.fallbacks.push(TRY | flips);
        spec.tries.push(AnchorTry { target: own.target, rules: own.rules, formulas: own.formulas, lengths, alignment, zone: own.zone });
    }
}

/// Either `anchor-center` (`Computed::self_sides`).
pub(super) const ANCHOR_CENTERS: u8 = ALIGN_ANCHOR_CENTER | JUSTIFY_ANCHOR_CENTER;

/// `anchor-center` (CSS Anchor Positioning 1 §4.1) on an absolutely positioned box with a default anchor, in a
/// horizontal-tb containing block: in each axis it aligns, a rule for the layout to center it on the anchor's center
/// (6 in x, 7 in y: `flex::Pass::anchor_centered`), whatever its size and insets (its self-alignment is `center`
/// already); not where `position-area` centers it across all three tracks already. Without a default anchor it stays
/// `center` (Chromium 152).
fn anchor_center(c: &Computed, own: &mut crate::anchor::AnchorSpec) {
    for (axis, bit) in [(0u8, JUSTIFY_ANCHOR_CENTER), (1, ALIGN_ANCHOR_CENTER)] {
        let centered = |property: u8| own.rules.iter().any(|rule| rule.property == property && rule.along == 0.5);
        if c.self_sides & bit == 0 || centered(axis) && centered(axis + 2) || own.rules.iter().any(|rule| rule.property == axis + 6) {
            continue;
        }
        own.rules.push(crate::anchor::AnchorRule { property: axis + 6, name: None, along: 0.5, offset: 0.0 });
    }
}

pub(super) fn layered_insets(s: &mut UiStyle, anchor: Option<&crate::anchor::AnchorSpec>) {
    let anchored = |axis: [u8; 2]| anchor.is_some_and(|a| a.anchors(&axis));
    if s.inset.left == UiLength::Auto && s.inset.right == UiLength::Auto && !anchored([0, 2]) {
        s.inset.left = UiLength::Zero;
    }
    if s.inset.top == UiLength::Auto && s.inset.bottom == UiLength::Auto && !anchored([1, 3]) {
        s.inset.top = UiLength::Zero;
    }
}

/// Whether a flex container's lines stack against its cross direction (its line count, above the wrap, says nothing).
fn stacks_in_reverse(wrap: UiFlexWrap) -> bool {
    matches!(UiFlexWrap(wrap.0 & 0xff), UiFlexWrap::WrapReverse | UiFlexWrap::BalanceReverse)
}

/// Whether size containment applies to a box (Blink's `IsEligibleForSizeContainment`): not to an inline box, a table nor its
/// parts, but its captions (nor to a ruby's annotation, a box that its values alone tell).
fn size_containable(s: &UiStyle) -> bool {
    containable(s) && !matches!(s.display, UiDisplay::Table | UiDisplay::InlineTable | UiDisplay::TableCell)
}

/// Whether layout and paint containment apply to a box (Blink's `IsEligibleForPaintOrLayoutContainment`).
fn containable(s: &UiStyle) -> bool {
    !matches!(
        s.display,
        UiDisplay::Inline
            | UiDisplay::TableRow
            | UiDisplay::TableRowGroup
            | UiDisplay::TableHeaderGroup
            | UiDisplay::TableFooterGroup
            | UiDisplay::TableColumn
            | UiDisplay::TableColumnGroup
    )
}

/// The absolute and fixed boxes a box is the containing block of for a reason the core does not see (document ABI 52,
/// `LF_UI_CONTAIN_HOLDS_*`), as Chromium 152 has them: a filter or a backdrop-filter, or `will-change` naming one, on any
/// box but the root element's; a perspective, `transform-style: preserve-3d`, or `will-change` naming a transformation,
/// where a transformation applies; layout and paint containment, and content-visibility, where they apply;
/// `will-change: position`, of the absolute ones alone, as `offset-path` before it moves the box. And, for layout
/// containment, no baseline; for paint containment, content-visibility and `will-change` naming a transformation (but
/// `translate`), that it is painted from a whole device pixel (`LF_UI_CONTAIN_SETTLES`).
pub(super) fn held_by(c: &Computed, s: &UiStyle, root: bool) -> UiContain {
    use crate::computed::context::*;
    if matches!(s.display, UiDisplay::None | UiDisplay::Contents) {
        return UiContain::None;
    }
    let reasons = c.context_reasons;
    let both = UiContain(UiContain::HoldsAbsolutes.0 | UiContain::HoldsFixed.0);
    let mut held = UiContain::None;
    if !root && (c.filter.is_some() || c.backdrop_filter.is_some() || reasons & WILL_CHANGE_FILTER != 0) {
        held |= both;
    }
    if reasons & (PERSPECTIVE | PRESERVE_3D | WILL_CHANGE_TRANSFORM) != 0
        && !matches!(s.display, UiDisplay::Inline | UiDisplay::TableColumn | UiDisplay::TableColumnGroup)
    {
        held |= both;
        if reasons & WILL_CHANGE_SETTLES != 0 {
            held |= UiContain::Settles;
        }
    }
    if (c.paint_contained || reasons & CONTENT_VISIBILITY != 0) && containable(s) {
        held |= UiContain::Settles;
    }
    if reasons & (CONTAIN_LAYOUT | CONTENT_VISIBILITY | WILL_CHANGE_CONTAIN) != 0 && containable(s) {
        held |= both;
        if reasons & (NO_BASELINE | CONTENT_VISIBILITY) != 0 {
            held |= UiContain::NoBaseline;
        }
    }
    if reasons & WILL_CHANGE_POSITION != 0 {
        held |= UiContain::HoldsAbsolutes;
    }
    held
}

/// Whether a box is the containing block of the absolute boxes in it, and of the fixed ones (`root`: the root element's).
/// Of values with their style made (`finish`): some hold none on an inline box.
pub(super) fn holds(c: &Computed, root: bool) -> (bool, bool) {
    if c.display == "contents" {
        return (false, false);
    }
    let transformed = transformable(&c.style) && c.motion.as_ref().is_some_and(|m| m.transform.is_some() || m.translate.is_some() || m.rotate.is_some() || m.scale.is_some());
    let held = held_by(c, &c.style, root);
    let fixed = transformed || held.has(UiContain::HoldsFixed);
    (fixed || held.has(UiContain::HoldsAbsolutes) || c.position != "static", fixed)
}

/// Whether a box is a stacking context for a reason the core does not see (document ABI 45,
/// `LF_UI_PAINT_FLAG_STACKING_CONTEXT`): an opacity below 1 (`below_one`: its own, a filter's opacity() or an animation
/// of it), a filter, a backdrop-filter, a mix-blend-mode, a mask, and `context_reasons`, as Blink 158's
/// `ComputedStyle::CalculateIsStackingContextWithoutContainment` and `LayoutObject::IsStackingContext`
/// (computed_style.cc, layout_object.h @158.0.8127.100; read, not copied): will-change: z-index where z-index applies (a
/// positioned box, a flex or grid item), and an integer z-index on a flex or grid item; layout or paint containment, and content-visibility, on a box eligible for
/// them (not an inline box, a table row, row group or column). The C# `StackingContext`.
pub fn stacking_context(c: &Computed, s: &UiStyle, below_one: bool) -> bool {
    use crate::computed::context;
    if matches!(s.display, UiDisplay::None | UiDisplay::Contents) {
        return false;
    }
    let reasons = c.context_reasons;
    let z_index_applies = c.position != "static"
        || matches!(c.parent_display.as_deref().unwrap_or("block"), "flex" | "inline-flex" | "grid" | "inline-grid");
    let contained = containable(s);
    // An inline box is none for what does not apply to it: a transform to come, a perspective, a space of its own.
    let of_boxes = if transformable(s) {
        context::PERSPECTIVE | context::PRESERVE_3D | context::WILL_CHANGE
    } else if reasons & context::WILL_CHANGE_PAINT != 0 {
        context::WILL_CHANGE
    } else {
        0
    };
    below_one
        || c.filter.is_some()
        || c.backdrop_filter.is_some()
        || c.mix_blend != 0
        || c.mask_image.is_some()
        || reasons
            & (context::ISOLATION | context::CLIP_PATH | context::VIEW_TRANSITION | of_boxes)
            != 0
        || (reasons & context::WILL_CHANGE_Z_INDEX != 0 && z_index_applies)
        // A flex or grid item with an integer z-index, positioned or not (CSS Flexbox 1 §4.3, CSS Grid 1 §9.5): painted
        // as a positioned box is, at its z-index (a button's label of `z-index: 1` over the button's absolutely
        // positioned shine and gradient, Lunar Client's launch button; it was drawn under them, washed out).
        || (z_index_applies && c.z_index.is_some())
        || (reasons & (context::CONTAIN_LAYOUT | context::CONTENT_VISIBILITY) != 0 && contained)
}

/// What a box is to the depth of those it holds, and whether its back is drawn (record DEPTH); None where nothing says, or
/// where no transformation applies. `transform-style: preserve-3d` as used: flat with a property that has the box drawn
/// as one picture (CSS Transforms 2 §4.1; Blink's `HasGroupingPropertyForUsedTransformStyle3D`), `below_one` its opacity.
pub(super) fn depth_of(c: &Computed, s: &UiStyle, below_one: bool) -> Option<Box<crate::node::Depth>> {
    use crate::computed::context::*;
    let own = c.motion.as_deref().and_then(|m| m.depth.as_deref());
    let reasons = c.context_reasons;
    if own.is_none() && reasons & PRESERVE_3D == 0
        || matches!(s.display, UiDisplay::None | UiDisplay::Contents | UiDisplay::Inline | UiDisplay::TableColumn | UiDisplay::TableColumnGroup)
    {
        return None;
    }
    let cut = |o: &str| !matches!(o, "visible" | "clip");
    let grouped = below_one
        || c.filter.is_some()
        || c.backdrop_filter.is_some()
        || c.mix_blend != 0
        || c.mask_image.is_some()
        || cut(&c.overflow_x)
        || cut(&c.overflow_y)
        || c.positioned_clip().is_some()
        || c.clipped_away()
        || reasons & (ISOLATION | CLIP_PATH | VIEW_TRANSITION | WILL_CHANGE_GROUP) != 0
        || (c.paint_contained || reasons & CONTENT_VISIBILITY != 0) && containable(s);
    let half = super::transform::Length { points: 0.0, fraction: 0.5 };
    let depth = crate::node::Depth {
        preserves: reasons & PRESERVE_3D != 0 && !grouped,
        hides_back: own.is_some_and(|d| d.back_hidden),
        perspective: own.and_then(|d| d.perspective),
        origin: own
            .filter(|d| d.perspective.is_some())
            .and_then(|d| super::transform::transform_origin(d.origin.as_deref(), &super::transform::compiled_length))
            .unwrap_or((half, half)),
    };
    (depth.preserves || depth.hides_back || depth.perspective.is_some()).then(|| Box::new(depth))
}

/// A block of lines (a button) laid out as a flexible box: on its line by its last one, as an inline-block is, where the
/// page names no other (`baseline-source`).
pub(super) fn on_last_line(s: &mut UiStyle) {
    use crate::ui::UiBaselineFlags as B;
    if s.baseline_flags.0 & (B::SourceFirst.0 | B::SourceLast.0) == 0 {
        s.baseline_flags.0 |= B::SourceLast.0;
    }
}

/// Where an inline-level box finds its baseline in its line (document ABI 45, `LF_UI_BASELINE_*`), from Blink 158's
/// user agent style of the form controls (`HTMLButtonElement::AdjustStyle`, html_button_element.cc:78; layout_theme.cc;
/// read, not copied): a button, IGNORES_OVERFLOW | EDGE_CONTENT; a checkbox or a radio of its native appearance,
/// IGNORES_OVERFLOW | EDGE_BORDER; a file, text, date or time input and a drop-down select (here one box with its inner
/// one), IGNORES_OVERFLOW; a range, EDGE_BORDER; every other box 0. The C# `BaselineFlagsOf`.
pub fn baseline_flags_of(dom: &crate::html::Dom, element: crate::html::ElementId, c: &Computed) -> crate::ui::UiBaselineFlags {
    use crate::ui::UiBaselineFlags as B;
    let e = &dom[element];
    if super::build::is_button(dom, element) {
        return B(B::IgnoresOverflow.0 | B::EdgeContent.0);
    }
    match e.tag.as_str() {
        "select" if !super::build::is_list_box(dom, element) => B::IgnoresOverflow,
        "input" => {
            let kind = super::build::input_type(dom, element).unwrap_or_default();
            match kind.as_str() {
                "checkbox" | "radio" if c.appearance != "none" => B(B::IgnoresOverflow.0 | B::EdgeBorder.0),
                "" | "text" | "search" | "url" | "tel" | "email" | "password" | "number" | "file" | "date" | "time" | "datetime-local"
                | "month" | "week" => B::IgnoresOverflow,
                "range" => B::EdgeBorder,
                _ => B::None,
            }
        }
        _ => B::None,
    }
}

/// The shape the lines beside a float keep to, as the core reads it (None: its margin box). `rows` tells what an image
/// covers; `replaced`: the box shows an image itself.
pub fn shape_of(c: &Computed, rows: Option<&super::ImageRowsFn>, replaced: bool) -> Option<Box<str>> {
    let shape = c.shape_outside.as_deref()?;
    if c.style.float == crate::ui::UiFloat::None || c.position == "absolute" || c.position == "fixed" {
        return None;
    }
    if let Some(image) = shape.image.as_deref() {
        // An image's element gives it the place its own picture has (`object-fit` other than fill: not placed here).
        if replaced && c.object_fit != "fill" {
            return None;
        }
        let rows = rows?(image, f64::from(c.shape_threshold))?;
        return Some(rows.text(c.shape_margin, replaced, f64::from(c.zoom)).into());
    }
    let corner = |radii: &crate::ui::UiCorners| [radii.top_left, radii.top_right, radii.bottom_right, radii.bottom_left];
    let axis = |px, percent| {
        let (px, percent) = (corner(px), corner(percent));
        std::array::from_fn(|i| crate::clip_path::ClipLength::new(px[i], percent[i]))
    };
    let corners = [axis(&c.radii, &c.radii_percent), axis(&c.radii_y, &c.radii_y_percent)];
    shape.text(c.shape_margin, corners).map(Into::into)
}

/// A box's columns (document ABI 44), None when it has none: a container's count, width, height (document ABI 50: a
/// box with a column height alone is a container, as in Chromium 152), `column-fill: auto`, `column-wrap` and rule (a
/// rule of style none or hidden has no width nor colour; its colour faded as the box's border), and any box's breaks
/// and span. The C# `MulticolOf`.
pub fn multicol_of(c: &Computed) -> Option<UiMulticol> {
    use crate::ui::{column_rule, multicol_flags};
    let mut m = UiMulticol { flags: c.multicol_flags & multicol_flags::CHILD, ..UiMulticol::default() };
    if c.column_count > 0 || c.column_width > 0.0 || c.column_height > 0.0 {
        m.column_count = c.column_count;
        m.column_width = c.column_width;
        m.column_height = c.column_height;
        m.flags |= c.multicol_flags & (multicol_flags::FILL_AUTO | multicol_flags::WRAP);
        m.rule_style = c.column_rule_style;
        if !matches!(c.column_rule_style, column_rule::NONE | column_rule::HIDDEN) {
            // Rounded as a line width (security audit N2: a rule 0.01 px wide was dotted at that pitch).
            m.rule_width = super::build::line_width(c.column_rule_width);
            m.rule_rgba = super::paint::fade(c.column_rule_color.unwrap_or(c.color), if c.visible { c.group_opacity() } else { 0.0 });
        }
    }
    (m != UiMulticol::default()).then_some(m)
}

/// From a box's border box in to the box its transformation's origin and percentages are of (`transform-box`), left, top,
/// right, bottom.
pub(super) fn transform_inset(m: &crate::computed::ComputedMotion, s: &UiStyle) -> [f64; 4] {
    if !m.transform_box_content {
        return [0.0; 4];
    }
    let of = |border: f64, padding: UiLength| border + super::build::points(padding);
    [
        of(s.border.left, s.padding.left),
        of(s.border.top, s.padding.top),
        of(s.border.right, s.padding.right),
        of(s.border.bottom, s.padding.bottom),
    ]
}

/// Whether an `appearance` value is a theme's look: any keyword Blink takes but none (one it does not know is dropped by
/// its parser, which the cascade here does not check: taken as none).
fn themed_look(value: &str) -> bool {
    const KEYWORDS: &[&str] = &[
        "auto", "base-select", "button", "checkbox", "listbox", "menulist", "menulist-button", "meter", "progress-bar",
        "push-button", "radio", "searchfield", "slider-horizontal", "slider-vertical", "square-button", "textarea",
        "textfield", "inner-spin-button", "searchfield-cancel-button", "sliderthumb-horizontal", "sliderthumb-vertical",
        "media-slider", "media-sliderthumb", "media-volume-slider", "media-volume-sliderthumb",
    ];
    KEYWORDS.iter().any(|keyword| value.eq_ignore_ascii_case(keyword))
}

/// An inline box made another kind of box after `finish` (a replaced element on a line, a field): the unicode-bidi it sent as one is cleared (the C# `InlineBoxOnly`).
pub fn inline_box_only(s: &mut UiStyle) {
    if s.display != UiDisplay::Inline {
        s.text_flags = UiTextFlags(s.text_flags.0 & !0b111_0000);
    }
}

/// Whether a transformation applies to its box (CSS Transforms 1 §2.1, a transformable element): not to a box broken into
/// lines, nor to a table's columns.
pub(super) fn transformable(s: &UiStyle) -> bool {
    !matches!(s.display, UiDisplay::Inline | UiDisplay::TableColumn | UiDisplay::TableColumnGroup)
}

/// `start` and `end` follow the writing mode, `flex-start` and `flex-end` the flex lines: a logical keyword on a
/// reversed axis is the other flex one (start on row-reverse is flex-end) (CSS Box Alignment 3 §6.1). Left and right
/// are line-left and line-right on a row's main axis, the inline one: in a right-to-left row, left is the end (and in a
/// grid, justify-items' and justify-self's left and right are the end and the start). On a column's they are physical
/// where that axis is horizontal, a vertical writing mode's block axis (left is the end in vertical-rl), else start
/// (Chromium 152, WPT css-flexbox `flex-abspos-staticpos-justify-content-vertWM-001` and `-002`).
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
        let column = s.direction == UiFlexDirection::Column || s.direction == UiFlexDirection::ColumnReverse;
        if let Some(side @ ("left" | "right")) = c.justify_keyword.as_deref() {
            let start = if !column {
                (side == "left") != (c.direction == "rtl")
            } else if c.writing_mode == "horizontal-tb" {
                true
            } else {
                (side == "left") == matches!(&*c.writing_mode, "vertical-lr" | "sideways-lr")
            };
            s.justify_content = if start { UiJustifyContent::FlexStart } else { UiJustifyContent::FlexEnd };
        }
        if s.direction == UiFlexDirection::RowReverse || s.direction == UiFlexDirection::ColumnReverse {
            s.justify_content = if s.justify_content == UiJustifyContent::FlexStart { UiJustifyContent::FlexEnd } else { UiJustifyContent::FlexStart };
        }
    }
    if c.has(LOGICAL_ITEMS) && stacks_in_reverse(s.wrap) {
        s.align_items = flipped(s.align_items);
    }
    // left or right on the inline axis of the alignment container, line-relative in a vertical writing mode too
    // (Chromium 152, WPT css-grid `grid-self-alignment-non-static-positioned-items-001`), safe kept.
    let overflow = UiJustify::Safe.0 | UiJustify::Unsafe.0;
    let physical = |justify: UiJustify, side: &str, direction: &str| {
        let start = (side == "left") != (direction == "rtl");
        UiJustify((if start { UiJustify::Start } else { UiJustify::End }).0 | (justify.0 & overflow))
    };
    if let Some(items) = c.justify_items_side {
        s.justify_items = physical(s.justify_items, items, &c.direction);
    }
    if let Some(side) = c.justify_self_side {
        s.justify_self = physical(s.justify_self, side, &parent.direction);
    }
    if c.has(LOGICAL_CONTENT) && stacks_in_reverse(s.wrap) {
        s.align_content = if s.align_content == UiAlignContent::FlexStart {
            UiAlignContent::FlexEnd
        } else if s.align_content == UiAlignContent::FlexEnd {
            UiAlignContent::FlexStart
        } else {
            s.align_content
        };
    }
    if c.has(LOGICAL_SELF) && stacks_in_reverse(parent.style.wrap) {
        s.align_self = flipped(s.align_self);
    }
    // self-start and self-end are the box's own sides (CSS Box Alignment 3 §4.1): its container's other one where their
    // writing modes start that axis on opposite sides.
    let of_items = parent.self_sides & (ALIGN_ITEMS_SIDE | JUSTIFY_ITEMS_SIDE);
    if (c.self_sides | of_items) != 0 && (c.writing_mode != parent.writing_mode || c.direction != parent.direction) {
        let block_axis_vertical = parent.writing_mode == "horizontal-tb";
        // (The cross axis of a flex container's columns is its inline one.)
        let columns = matches!(parent.style.direction, UiFlexDirection::Column | UiFlexDirection::ColumnReverse)
            && matches!(parent.style.display, UiDisplay::Flex | UiDisplay::InlineFlex);
        let align_vertical = block_axis_vertical != columns;
        let opposite = |vertical: bool| starts_low(c, vertical) != starts_low(parent, vertical);
        if c.self_sides & ALIGN_SELF_SIDE != 0 && opposite(align_vertical) {
            s.align_self = flipped(s.align_self);
        }
        if c.self_sides & JUSTIFY_SELF_SIDE != 0 && opposite(!block_axis_vertical) {
            let end = s.justify_self.0 & !overflow == UiJustify::End.0;
            s.justify_self = UiJustify((if end { UiJustify::Start } else { UiJustify::End }).0 | (s.justify_self.0 & overflow));
        }
        // Said by its container of all its items, they are each item's own too.
        if of_items & ALIGN_ITEMS_SIDE != 0 && s.align_self == UiAlign::Auto && opposite(align_vertical) {
            // (The parent's as finished: on its reversed lines already.)
            let items = parent.style.align_items;
            s.align_self = UiAlign(flipped(UiAlign(items.0 & 0xff)).0 | (items.0 & UiAlign::Safe.0));
        }
        if of_items & JUSTIFY_ITEMS_SIDE != 0 && s.justify_self == UiJustify::Auto && opposite(!block_axis_vertical) {
            let items = parent.style.justify_items;
            let end = items.0 & !overflow == UiJustify::End.0;
            s.justify_self = UiJustify((if end { UiJustify::Start } else { UiJustify::End }).0 | (items.0 & overflow));
        }
    }
}

/// Whether a box's writing mode starts the vertical (or horizontal) axis at its top (or left).
fn starts_low(c: &Computed, vertical: bool) -> bool {
    let ltr = c.direction != "rtl";
    match (writing_mode_of(&c.writing_mode), vertical) {
        (UiWritingMode::HorizontalTb, true) => true,
        (UiWritingMode::HorizontalTb, false) => ltr,
        (mode, true) => ltr != (mode == UiWritingMode::SidewaysLr),
        (mode, false) => mode == UiWritingMode::VerticalLr || mode == UiWritingMode::SidewaysLr,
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
