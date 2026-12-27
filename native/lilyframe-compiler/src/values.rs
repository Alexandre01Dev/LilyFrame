//! The compiler's value readers, ported from the static helpers of the C# `HtmlCssCompiler.cs` (`// Values.` to
//! the end): font sizes, alignment, flex, edges, lengths, white space, CSS math (`calc()`, `min()`, `max()`,
//! `clamp()`), the `font` shorthand, logical properties; the C# regexes written by hand.

use crate::number::parse_double;
use crate::ui::{UiAlign, UiEdgeLengths, UiFlexDirection, UiFlexWrap, UiJustify, UiLength, UiStyle};
use crate::validity::scan_number;

/// A logical property (CSS Logical 1) as the physical one it is in the element's writing mode, left to right: in
/// vertical-rl the inline start is the top and the block start the right, in vertical-lr the block start is the left,
/// in sideways-lr the inline start is the bottom; inline-size is the height in a vertical mode.
pub fn logical_to_physical_in(property: &str, writing_mode: &str, direction: &str) -> String {
    let mut named = logical_to_physical(property).to_string();
    // Right to left: the inline sides the left-to-right mapping chose swap (inline-start is the right; a corner's
    // start-start is the top right), before a vertical writing mode turns them.
    if direction == "rtl" && named != property {
        named = named.replace("left", "\u{E000}").replace("right", "left").replace('\u{E000}', "right");
    }
    if named == property || matches!(writing_mode, "horizontal-tb" | "lr" | "lr-tb" | "rl" | "rl-tb") {
        return named;
    }
    let named = named.as_str();
    let side = |horizontal: &str| vertical_side(horizontal, writing_mode);
    if property == "overflow-inline" || property == "overflow-block" {
        return if named == "overflow-x" { "overflow-y" } else { "overflow-x" }.to_string();
    }
    // A corner (border-<v>-<h>-radius, corner-<v>-<h>-shape): both its sides turned, written vertical side first.
    for (prefix, suffix) in [("border-", "-radius"), ("corner-", "-shape")] {
        if let Some((a, b)) = named.strip_prefix(prefix).and_then(|m| m.strip_suffix(suffix)).and_then(|m| m.split_once('-')) {
            let (a, b) = (side(a), side(b));
            let (v, h) = if a == "top" || a == "bottom" { (a, b) } else { (b, a) };
            return format!("{prefix}{v}-{h}{suffix}");
        }
    }
    if property.contains("inline-size") || property.contains("block-size") {
        return named.replace("width", "\u{1}").replace("height", "width").replace('\u{1}', "height");
    }
    for s in ["left", "right", "top", "bottom"] {
        if named == s {
            return side(s).to_string();
        }
        let dashed = format!("-{s}");
        if named.contains(&dashed) {
            return named.replace(&dashed, &format!("-{}", side(s)));
        }
    }
    named.to_string()
}

/// The physical side a horizontal page's side is in a vertical writing mode (vertical-rl, vertical-lr, sideways-rl,
/// sideways-lr).
fn vertical_side(horizontal: &str, writing_mode: &str) -> &'static str {
    let lr = writing_mode == "vertical-lr";
    let sideways_lr = writing_mode == "sideways-lr";
    match horizontal {
        "left" => if sideways_lr { "bottom" } else { "top" },
        "right" => if sideways_lr { "top" } else { "bottom" },
        "top" => if lr || sideways_lr { "left" } else { "right" },
        "bottom" => if lr || sideways_lr { "right" } else { "left" },
        _ => "",
    }
}

/// Logical properties in a horizontal, left-to-right page, and Chromium's aliases.
pub fn logical_to_physical(property: &str) -> &str {
    match property {
        // Logical corner radii (CSS Logical 1 §4.6): border-<block>-<inline>-radius (rtl swaps them above; the C# host's
        // 41f7bb51).
        "border-start-start-radius" => "border-top-left-radius",
        "border-start-end-radius" => "border-top-right-radius",
        "border-end-start-radius" => "border-bottom-left-radius",
        "border-end-end-radius" => "border-bottom-right-radius",
        // corner-shape's logical longhands (CSS Borders 4 §6.3), as the radii's.
        "corner-start-start-shape" => "corner-top-left-shape",
        "corner-start-end-shape" => "corner-top-right-shape",
        "corner-end-start-shape" => "corner-bottom-left-shape",
        "corner-end-end-shape" => "corner-bottom-right-shape",
        // Logical overflow (CSS Overflow 4 §2.2).
        "overflow-inline" => "overflow-x",
        "overflow-block" => "overflow-y",
        "-webkit-text-emphasis" => "text-emphasis",
        "-webkit-hyphenate-character" => "hyphenate-character",
        "-webkit-text-emphasis-style" => "text-emphasis-style",
        "-webkit-text-emphasis-color" => "text-emphasis-color",
        "-webkit-text-emphasis-position" => "text-emphasis-position",
        // Chromium's aliases of transforms, animations and transitions.
        "-webkit-transform" => "transform",
        "-webkit-perspective" => "perspective",
        "-webkit-perspective-origin" => "perspective-origin",
        "-webkit-backface-visibility" => "backface-visibility",
        "-webkit-transform-style" => "transform-style",
        "-webkit-transition" => "transition",
        "-webkit-transform-origin" => "transform-origin",
        "-webkit-animation" => "animation",
        "-webkit-animation-name" => "animation-name",
        "-webkit-animation-duration" => "animation-duration",
        "-webkit-animation-timing-function" => "animation-timing-function",
        "-webkit-animation-delay" => "animation-delay",
        "-webkit-animation-iteration-count" => "animation-iteration-count",
        "-webkit-animation-direction" => "animation-direction",
        "-webkit-animation-fill-mode" => "animation-fill-mode",
        "-webkit-animation-play-state" => "animation-play-state",
        "-webkit-transition-property" => "transition-property",
        "-webkit-transition-duration" => "transition-duration",
        "-webkit-transition-timing-function" => "transition-timing-function",
        "-webkit-transition-delay" => "transition-delay",
        "margin-inline-start" | "-webkit-margin-start" => "margin-left",
        "margin-inline-end" | "-webkit-margin-end" => "margin-right",
        "margin-block-start" | "-webkit-margin-before" => "margin-top",
        "margin-block-end" | "-webkit-margin-after" => "margin-bottom",
        "padding-inline-start" | "-webkit-padding-start" => "padding-left",
        "padding-inline-end" | "-webkit-padding-end" => "padding-right",
        "padding-block-start" | "-webkit-padding-before" => "padding-top",
        "padding-block-end" | "-webkit-padding-after" => "padding-bottom",
        "scroll-margin-inline-start" => "scroll-margin-left",
        "scroll-margin-inline-end" => "scroll-margin-right",
        "scroll-margin-block-start" => "scroll-margin-top",
        "scroll-margin-block-end" => "scroll-margin-bottom",
        "scroll-padding-inline-start" => "scroll-padding-left",
        "scroll-padding-inline-end" => "scroll-padding-right",
        "scroll-padding-block-start" => "scroll-padding-top",
        "scroll-padding-block-end" => "scroll-padding-bottom",
        "overscroll-behavior-inline" => "overscroll-behavior-x",
        "overscroll-behavior-block" => "overscroll-behavior-y",
        "inset-inline-start" => "left",
        "inset-inline-end" => "right",
        "inset-block-start" => "top",
        "inset-block-end" => "bottom",
        "inline-size" => "width",
        "block-size" => "height",
        "min-inline-size" => "min-width",
        "min-block-size" => "min-height",
        "max-inline-size" => "max-width",
        "max-block-size" => "max-height",
        "contain-intrinsic-inline-size" => "contain-intrinsic-width",
        "contain-intrinsic-block-size" => "contain-intrinsic-height",
        "border-inline-start-width" => "border-left-width",
        "border-inline-end-width" => "border-right-width",
        "border-block-start-width" => "border-top-width",
        "border-block-end-width" => "border-bottom-width",
        "border-inline-start-style" => "border-left-style",
        "border-inline-end-style" => "border-right-style",
        "border-block-start-style" => "border-top-style",
        "border-block-end-style" => "border-bottom-style",
        "border-inline-start" => "border-left",
        "border-inline-end" => "border-right",
        "border-inline-start-color" => "border-left-color",
        "border-inline-end-color" => "border-right-color",
        "border-block-start-color" => "border-top-color",
        "border-block-end-color" => "border-bottom-color",
        "border-block-start" => "border-top",
        "border-block-end" => "border-bottom",
        "-webkit-box-sizing" => "box-sizing",
        "-webkit-box-decoration-break" => "box-decoration-break",
        "-webkit-flex-direction" => "flex-direction",
        "-webkit-flex-wrap" => "flex-wrap",
        "-webkit-flex-flow" => "flex-flow",
        "-webkit-flex" => "flex",
        "-webkit-flex-grow" => "flex-grow",
        "-webkit-flex-shrink" => "flex-shrink",
        "-webkit-flex-basis" => "flex-basis",
        "-webkit-order" => "order",
        "-webkit-justify-content" => "justify-content",
        "-webkit-align-items" => "align-items",
        "-webkit-align-self" => "align-self",
        "-webkit-align-content" => "align-content",
        "-webkit-user-select" => "user-select",
        _ => property,
    }
}

pub const FONT_SIZE_KEYWORDS: &[&str] = &["xx-small", "x-small", "small", "medium", "large", "x-large", "xx-large", "xxx-large"];
/// Chromium's keyword sizes on Windows (default 16 px, fixed-width default 13 px), measured in Edge 158.
pub const KEYWORD_SIZES: [i32; 8] = [9, 10, 13, 16, 18, 24, 32, 48];
pub const MONOSPACE_KEYWORD_SIZES: [i32; 8] = [9, 10, 12, 13, 16, 20, 26, 39];

pub fn keyword_font_size(keyword: i32, monospace: bool) -> f64 {
    (if monospace { MONOSPACE_KEYWORD_SIZES } else { KEYWORD_SIZES })[(keyword - 1) as usize] as f64
}

/// Whether a font-family list is the monospace generic alone (Blink's FontDescription::IsMonospace).
pub fn is_monospace(families: &str) -> bool {
    families.trim().eq_ignore_ascii_case("monospace")
}

pub fn font_size(value: &str, parent_size: f64) -> Option<f64> {
    if let Some(k) = FONT_SIZE_KEYWORDS.iter().position(|k| *k == value) {
        return Some(KEYWORD_SIZES[k] as f64);
    }
    // smaller and larger: the parent's size divided or multiplied by 1.2, as Blink does.
    if value == "smaller" {
        return Some(parent_size / 1.2);
    }
    if value == "larger" {
        return Some(parent_size * 1.2);
    }
    if let Some(p) = value.strip_suffix('%') {
        if let Some(percent) = number(p).filter(|&p| p >= 0.0) {
            return Some(parent_size * percent / 100.0);
        }
    }
    // (A comparison of percentages: of the parent's size.)
    px(value).or_else(|| value.contains('%').then(|| math_pixels(value, parent_size)).flatten()).map(|s| s.max(0.0))
}

/// `flex-wrap` (CSS Flexbox 2): `nowrap`, or `wrap` or `wrap-reverse` and `balance` in either order (Edge 159).
pub fn flex_wrap(value: &str) -> Option<UiFlexWrap> {
    let words: Vec<&str> = value.split_whitespace().collect();
    match words[..] {
        ["nowrap"] => Some(UiFlexWrap::NoWrap),
        ["wrap"] => Some(UiFlexWrap::Wrap),
        ["wrap-reverse"] => Some(UiFlexWrap::WrapReverse),
        // Lines of balanced lengths (document ABI 33, reversed 52).
        ["balance"] | ["wrap", "balance"] | ["balance", "wrap"] => Some(UiFlexWrap::Balance),
        ["wrap-reverse", "balance"] | ["balance", "wrap-reverse"] => Some(UiFlexWrap::BalanceReverse),
        _ => None,
    }
}

pub fn flex_direction(value: &str) -> Option<UiFlexDirection> {
    match value {
        "row" => Some(UiFlexDirection::Row),
        "row-reverse" => Some(UiFlexDirection::RowReverse),
        "column" => Some(UiFlexDirection::Column),
        "column-reverse" => Some(UiFlexDirection::ColumnReverse),
        _ => None,
    }
}

/// `flex-flow`: a direction before or after the words of a `flex-wrap`, or one of the two alone.
pub fn flex_flow(value: &str) -> Option<(UiFlexDirection, UiFlexWrap)> {
    let value = value.trim();
    if let Some(direction) = flex_direction(value) {
        return Some((direction, UiFlexWrap::NoWrap));
    }
    if let Some(wrap) = flex_wrap(value) {
        return Some((UiFlexDirection::Row, wrap));
    }
    let (first, rest) = value.split_once(char::is_whitespace)?;
    if let Some(direction) = flex_direction(first) {
        return Some((direction, flex_wrap(rest)?));
    }
    let (rest, last) = value.rsplit_once(char::is_whitespace)?;
    Some((flex_direction(last)?, flex_wrap(rest)?))
}

pub fn align(value: &str, allow_auto: bool) -> Option<UiAlign> {
    match value {
        "auto" if allow_auto => Some(UiAlign::Auto),
        // flow-start and flow-end are the newer names of flex-start and flex-end (CSS Box Alignment 3 §4.2).
        "flex-start" | "flow-start" | "start" | "self-start" => Some(UiAlign::FlexStart),
        "flex-end" | "flow-end" | "end" | "self-end" => Some(UiAlign::FlexEnd),
        "center" => Some(UiAlign::Center),
        // normal is not stretch (document ABI 24): in a grid it stretches only a box without a ratio; in flex it is stretch.
        "normal" => Some(UiAlign::Normal),
        "stretch" => Some(UiAlign::Stretch),
        "baseline" | "first baseline" => Some(UiAlign::Baseline),
        // The last line's baseline (document ABI 28).
        "last baseline" => Some(UiAlign::LastBaseline),
        _ => None,
    }
}

/// `justify-items` and `justify-self` for block layout (left-to-right: left is start, right is end).
pub fn justify(value: &str, own: bool) -> Option<UiJustify> {
    let words: Vec<&str> = value.split(' ').filter(|w| !w.is_empty()).collect();
    if words.is_empty() {
        return None;
    }
    // Baseline alignment (document ABI 36): first (or plain) and last, before the two-word check below takes
    // `first` and `last` for unknown overflow keywords (`justify-self: last baseline` was dropped).
    match words.as_slice() {
        ["baseline"] | ["first", "baseline"] => return Some(UiJustify::Baseline),
        ["last", "baseline"] => return Some(UiJustify::LastBaseline),
        _ => {}
    }
    let safe = words.len() == 2 && words[0] == "safe";
    let stays = own && words.len() == 2 && words[0] == "unsafe";
    if words.len() == 2 && words[0] != "safe" && words[0] != "unsafe" {
        return None;
    }
    let keyword = match *words.last().unwrap() {
        "auto" if own => UiJustify::Auto,
        "normal" => {
            if own {
                UiJustify::Normal
            } else {
                UiJustify::Auto
            }
        }
        "stretch" => UiJustify::Stretch,
        "start" | "flex-start" | "flow-start" | "self-start" | "left" => UiJustify::Start,
        "end" | "flex-end" | "flow-end" | "self-end" | "right" => UiJustify::End,
        "center" => UiJustify::Center,
        _ => return None,
    };
    if words.len() > 2 || (safe && (keyword == UiJustify::Auto || keyword == UiJustify::Normal || keyword == UiJustify::Stretch)) {
        return None;
    }
    // (`unsafe` is told for an absolute box alone: `finish`.)
    Some(UiJustify(keyword.0 | if safe { UiJustify::Safe.0 } else { 0 } | if stays { UiJustify::Unsafe.0 } else { 0 }))
}

pub fn flex(parts: &[&str], s: &mut UiStyle, basis: impl Fn(&str) -> Option<UiLength>) -> bool {
    match parts {
        ["none"] => {
            (s.grow, s.shrink, s.basis) = (0.0, 0.0, UiLength::Auto);
            return true;
        }
        ["auto"] => {
            (s.grow, s.shrink, s.basis) = (1.0, 1.0, UiLength::Auto);
            return true;
        }
        _ => {}
    }
    // One or two factors side by side, the growing one first, and the basis before or after them; a factor left out
    // is 1, a basis left out 0. A third number is the basis: only 0 is a length without a unit.
    let factors = |parts: &[&str]| parts.iter().take(2).map_while(|part| flex_factor(part)).collect::<Vec<_>>();
    let first = factors(parts);
    let (numbers, size) = match (first.len(), parts.len()) {
        (0, 1) => (first, Some(parts[0])),
        (0, 2 | 3) => (factors(&parts[1..]), Some(parts[0])),
        (count, len) if count == len => (first, None),
        (count, len) if count + 1 == len => (first, Some(parts[count])),
        _ => return false,
    };
    if size.is_some() && numbers.len() + 1 != parts.len() || numbers.iter().any(|factor| *factor < 0.0) {
        return false;
    }
    let size = match size {
        None => UiLength::Percent(0.0),
        Some(size) => match basis(size) {
            Some(size) => size,
            None => return false,
        },
    };
    (s.grow, s.shrink, s.basis) = (numbers.first().copied().unwrap_or(1.0), numbers.get(1).copied().unwrap_or(1.0), size);
    true
}

/// A number of `flex-grow` or `flex-shrink`: `calc(infinity)` is the largest one (CSS Values 4 §10.9: clamped to
/// what the property takes), as Chromium's floats.
pub fn flex_factor(value: &str) -> Option<f64> {
    number(value).or_else(|| match value.to_ascii_lowercase().as_str() {
        "calc(infinity)" => Some(f64::from(f32::MAX)),
        "calc(-infinity)" | "calc(nan)" => Some(0.0),
        _ => None,
    })
}

/// One to four lengths in CSS's top, right, bottom, left order (calc() of a length and a percentage too).
pub fn edges(parts: &[&str], allow_auto: bool, out: &mut UiEdgeLengths) -> bool {
    if parts.is_empty() || parts.len() > 4 {
        return false;
    }
    let mut values = Vec::with_capacity(parts.len());
    for p in parts {
        match box_length(p, allow_auto) {
            Some(v) => values.push(v),
            None => return false,
        }
    }
    let (top, right, bottom, left) = match values.len() {
        1 => (values[0], values[0], values[0], values[0]),
        2 => (values[0], values[1], values[0], values[1]),
        3 => (values[0], values[1], values[2], values[1]),
        _ => (values[0], values[1], values[2], values[3]),
    };
    *out = UiEdgeLengths::new(left, top, right, bottom);
    true
}

/// One side (0 left, 1 top, 2 right, 3 bottom).
pub fn edge(value: &str, allow_auto: bool, edges: &mut UiEdgeLengths, side: i32) -> bool {
    let Some(l) = box_length(value, allow_auto) else { return false };
    match side {
        0 => edges.left = l,
        1 => edges.top = l,
        2 => edges.right = l,
        _ => edges.bottom = l,
    }
    true
}

/// One to four values in CSS's top, right, bottom, left order, each read by `read`.
pub fn four(parts: &[&str], read: impl Fn(&str) -> Option<f64>) -> Option<[f64; 4]> {
    if parts.is_empty() || parts.len() > 4 {
        return None;
    }
    let mut r = Vec::with_capacity(parts.len());
    for p in parts {
        r.push(read(p)?);
    }
    Some(match r.len() {
        1 => [r[0], r[0], r[0], r[0]],
        2 => [r[0], r[1], r[0], r[1]],
        3 => [r[0], r[1], r[2], r[1]],
        _ => [r[0], r[1], r[2], r[3]],
    })
}

pub fn border_width(value: &str) -> Option<f64> {
    match value {
        "thin" => Some(1.0),
        "medium" => Some(3.0),
        "thick" => Some(5.0),
        _ => px(value).filter(|&p| p >= 0.0),
    }
}

/// Whether a border style draws (and so has a width); None when `value` is no border style.
pub fn border_style(value: &str) -> Option<bool> {
    match value {
        "none" | "hidden" => Some(false),
        "dotted" | "dashed" | "solid" | "double" | "groove" | "ridge" | "inset" | "outset" => Some(true),
        _ => None,
    }
}

pub fn is_overflow(value: &str) -> bool {
    matches!(value, "visible" | "hidden" | "clip" | "scroll" | "auto" | "overlay")
}

/// `aspect-ratio`: width / height, 0 for `auto`; below zero with `auto` beside the ratio, which is then of the content
/// box whatever `box-sizing`, and gives way to the natural one of a picture (CSS Sizing 4 §5.1).
pub fn ratio(value: &str) -> Option<f64> {
    if value == "auto" {
        return Some(0.0);
    }
    let auto = value.starts_with("auto ") || value.ends_with(" auto");
    let sign = if auto { -1.0 } else { 1.0 };
    let v = if let Some(r) = value.strip_prefix("auto ") {
        r
    } else if let Some(r) = value.strip_suffix(" auto") {
        r
    } else {
        value
    };
    let parts: Vec<&str> = v.split('/').map(str::trim).collect();
    if parts.len() == 1 {
        return number(parts[0]).filter(|&r| r >= 0.0).map(|r| r * sign);
    }
    if parts.len() != 2 {
        return None;
    }
    let (a, b) = (number(parts[0])?, number(parts[1])?);
    (b > 0.0 && a >= 0.0).then(|| a / b * sign)
}

pub fn gap(value: &str) -> Option<UiLength> {
    // normal is the core's auto (document ABI 31): none, but in a subgrid's subgridded axis its parent grid's gap.
    if value == "normal" {
        return Some(UiLength::Auto);
    }
    box_length(value, false)
}

/// The longest length there is and the least, Blink's `kMaxValueForCssLength` and `kMinValueForCssLength`: any past them is
/// that one. (The core refuses a page with a box past 1e9 px: one `left: -99999999999px` lost it all.)
pub(crate) const LONGEST: f64 = (i32::MAX / 64 - 2) as f64;
const LEAST: f64 = (i32::MIN / 64 + 2) as f64;

pub fn length(value: &str, allow_auto: bool) -> Option<UiLength> {
    if value == "auto" {
        return allow_auto.then_some(UiLength::Auto);
    }
    if let Some(p) = value.strip_suffix('%') {
        if let Some(percent) = number(p) {
            return Some(UiLength::Percent(percent));
        }
    }
    px(value).map(|px| UiLength::Points(px.clamp(LEAST, LONGEST)))
}

/// A length of a box's size, its limits, the flex basis, a gap, padding, a margin or an inset: a length, a percentage,
/// or a math function of both (`calc_length`). The core takes none for text-indent, the vertical-align value nor
/// contain-intrinsic-size: those read `length`.
pub fn box_length(value: &str, allow_auto: bool) -> Option<UiLength> {
    length(value, allow_auto).or_else(|| calc_length(value))
}

/// A math function left unresolved by `resolve_math` because it adds pixels and a percentage (`calc(100% - 20px)`,
/// after em, rem and the viewport units are pixels): the core's `LF_UI_LENGTH_CALC` (document ABI 41), its two parts as
/// floats, as Chromium keeps them (`PixelsAndPercent`; Blink: third_party/blink/renderer/core/css/
/// css_math_expression_node.cc @158.0.8127.100); or bounds one by lengths (`min(100% - 32px, 1200px)`): its
/// `LF_UI_LENGTH_MIN`, `_MAX` or `_CLAMP` (document ABI 51). None for anything else (a number, a clamp() around a sum
/// of both, a comparison of two percentages that depends on what they are of), and for a part a float cannot hold (an
/// overflow to an infinity, or NaN): never sent, the declaration unsupported.
pub fn calc_length(value: &str) -> Option<UiLength> {
    if !["calc(", "min(", "max(", "clamp("].iter().any(|f| value.starts_with(f)) {
        return None;
    }
    let v = MathParser { text: value, i: 0, depth: 0 }.parse()?;
    if v.has_number {
        return None;
    }
    // (Plus 0: no negative zero.)
    let (px, percent) = (v.px as f32, v.percent as f32);
    let bound = |b: f64| b as f32 + 0.0;
    if ![px, percent, v.least.map_or(0.0, bound), v.most.map_or(0.0, bound)].iter().all(|n| n.is_finite()) {
        return None;
    }
    let px = px.clamp(LEAST as f32, LONGEST as f32);
    let bound = |b: f64| bound(b).clamp(LEAST as f32, LONGEST as f32);
    // (A percentage of 0 is one still: the core knows it by a part that is not 0.)
    let percent = if percent == 0.0 && v.is_of_percentage() { NO_PERCENT } else { percent };
    match (v.least, v.most) {
        (None, None) => Some(UiLength::Calc(px, percent)),
        (None, Some(most)) => Some(UiLength::Min(px + 0.0, percent, bound(most))),
        (Some(least), None) => Some(UiLength::Max(px + 0.0, percent, bound(least))),
        (Some(least), Some(most)) => (px == 0.0).then(|| UiLength::Clamp(bound(least), percent, bound(most))),
    }
}

/// The percentage of a `calc()` whose percentages come to 0 (`calc(40px + 0%)`): too small to count.
pub const NO_PERCENT: f32 = f32::MIN_POSITIVE;

/// `calc-size()` (CSS Values 5 §10.4) with its units in pixels: of a length, that calculation; of a size keyword, the
/// core's `LF_UI_LENGTH_SIZE` (document ABI 52). None for what it does not hold (a function of `size` but one min() or
/// max() around it all), and for `auto` where it is not `allowed`.
pub fn calc_size(value: &str, allowed: bool) -> Option<UiLength> {
    // (Each basis nested in another is written where the outer calculation says `size`, which may be several times:
    // `with_size` bounds what that makes.)
    const MAX_NESTED: usize = 8;
    let split = |value: &str| -> Option<(String, String)> {
        let inner = value.strip_prefix("calc-size(")?.strip_suffix(')')?;
        let parts = crate::selector::split_top_level(inner, b',');
        let [basis, calculation] = parts.as_slice() else { return None };
        Some((basis.trim().to_string(), calculation.trim().to_string()))
    };
    let (mut basis, mut calculation) = split(value)?;
    for _ in 0..MAX_NESTED {
        if !basis.starts_with("calc-size(") {
            break;
        }
        let (inner, of) = split(&basis)?;
        calculation = with_size(&calculation, &format!("({of})"))?;
        basis = inner;
    }
    let keyword = match basis.as_str() {
        "auto" if allowed => 0,
        "min-content" | "-webkit-min-content" => 1,
        "max-content" | "-webkit-max-content" => 2,
        "fit-content" | "-webkit-fit-content" => 3,
        "stretch" | "-webkit-fill-available" => 4,
        "any" => return calc_length(&format!("calc({})", with_size(&calculation, "0px")?)),
        _ => {
            let length = box_length(&basis, false).map(|_| format!("({basis})"))?;
            return calc_length(&format!("calc({})", with_size(&calculation, &length)?));
        }
    };
    // `size * times + px + percent`, read from its values at two sizes: a sum and products of them are nothing else.
    let linear = |of: &str| -> Option<[f64; 3]> {
        const FAR: f64 = 1024.0;
        let at = |size: &str| pixels_and_percent(&format!("calc({})", with_size(of, size)?));
        let functions = of.match_indices('(').any(|(i, _)| of[..i].ends_with(|c: char| c.is_ascii_alphanumeric() || c == '-') && !of[..i].ends_with("calc"));
        let ((px, percent), (far, _)) = (at("0px").filter(|_| !functions)?, at("1024px")?);
        Some([(far - px) / FAR, px, percent])
    };
    let bound = ["min(", "max("].iter().position(|f| calculation.starts_with(f)).map(|i| (i as u32 + 1, &calculation[4..]));
    let (bound, [times, px, percent]) = match bound {
        None => (0, linear(&calculation)?),
        Some((bound, inner)) => {
            let parts = crate::selector::split_top_level(inner.strip_suffix(')')?, b',');
            let parts = parts.iter().map(|part| linear(part.trim())).collect::<Option<Vec<_>>>()?;
            // (One is of the size, the others lengths: the least or the greatest of them.)
            let at = parts.iter().position(|part| part[0] != 0.0).unwrap_or(0);
            let others = parts.iter().enumerate().filter(|&(i, _)| i != at).map(|(_, part)| part);
            if parts.len() < 2 || parts.iter().any(|part| part[2] != 0.0) || others.clone().any(|part| part[0] != 0.0) {
                return None;
            }
            let other = others.map(|part| part[1]).reduce(if bound == 1 { f64::min } else { f64::max })?;
            (bound, [parts[at][0], parts[at][1], other])
        }
    };
    let parts = [times as f32, px as f32, percent as f32].map(|n| n + 0.0);
    parts.iter().all(|n| n.is_finite()).then(|| UiLength::CalcSize(keyword, bound, parts[0], parts[1], parts[2]))
}

/// The longest calculation of a `calc-size()` with its `size` written out.
const MAX_CALCULATION: usize = 16 * 1024;

/// A `calc-size()`'s calculation, `with` in place of its `size`; None when that is longer than `MAX_CALCULATION`.
fn with_size(calculation: &str, with: &str) -> Option<String> {
    let b = calculation.as_bytes();
    let word = |i: usize| b.get(i).is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'('));
    let mut out = String::with_capacity(calculation.len().min(MAX_CALCULATION));
    let mut copied = 0;
    for (i, _) in calculation.match_indices("size") {
        if (i > 0 && b[i - 1] != b'(' && word(i - 1)) || word(i + 4) {
            continue;
        }
        if out.len() + (i - copied) + with.len() > MAX_CALCULATION {
            return None;
        }
        out.push_str(&calculation[copied..i]);
        out.push_str(with);
        copied = i + 4;
    }
    out.push_str(&calculation[copied..]);
    (out.len() <= MAX_CALCULATION).then_some(out)
}

/// The pixels and the percentage of a math function of both that no length bounds (`calc(-50% + 320px)`), for a
/// transformation: its matrix keeps the two apart, a `min()` or a `clamp()` with a percentage it cannot.
pub fn pixels_and_percent(value: &str) -> Option<(f64, f64)> {
    if !["calc(", "min(", "max(", "clamp("].iter().any(|f| value.starts_with(f)) {
        return None;
    }
    let v = MathParser { text: value, i: 0, depth: 0 }.parse()?;
    let sum = !v.has_number && v.least.is_none() && v.most.is_none() && v.px.is_finite() && v.percent.is_finite();
    sum.then_some((v.px, v.percent))
}

/// A shorthand's values split at its spaces, a function's parentheses kept whole (`0 calc(50% - 10px)` is two values).
/// The C# `LengthParts`.
pub fn length_parts(value: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut depth, mut start) = (0i32, 0usize);
    for (i, b) in value.bytes().enumerate() {
        match b {
            b'(' => depth += 1,
            b')' => depth -= 1,
            b' ' if depth <= 0 => {
                if i > start {
                    parts.push(&value[start..i]);
                }
                start = i + 1;
            }
            _ => {}
        }
    }
    if value.len() > start {
        parts.push(&value[start..]);
    }
    parts
}

pub fn px(value: &str) -> Option<f64> {
    if matches!(value, "0" | "-0" | "+0") {
        return Some(0.0);
    }
    match value.strip_suffix("px") {
        Some(n) => number(n),
        // (A length of 0 needs no unit, however it is written: `0.0`.)
        None if value.starts_with(['0', '.', '-', '+']) => number(value).filter(|&n| n == 0.0).map(|_| 0.0),
        None => None,
    }
}

/// `double.TryParse(…, Float, Invariant)` and finite.
pub fn number(value: &str) -> Option<f64> {
    parse_double(value).filter(|n| n.is_finite())
}

/// `value.ToString("0.############", CultureInfo.InvariantCulture)`: .NET's 15 significant digits, then at most 12
/// decimals (halves away from zero), no trailing zeros.
pub fn format(value: f64) -> String {
    if !value.is_finite() {
        return crate::number::format_double(value);
    }
    // .NET Core 3.0 and later keep the sign of a negative zero, and of a negative number that rounds to zero.
    if value == 0.0 {
        return if value.is_sign_negative() { "-0".into() } else { "0".into() };
    }
    let e = format!("{:.14e}", value);
    let (mantissa, exponent) = e.split_once('e').unwrap();
    let exponent: i32 = exponent.parse().unwrap();
    let negative = mantissa.starts_with('-');
    let digits: Vec<u8> = mantissa.bytes().filter(u8::is_ascii_digit).map(|d| d - b'0').collect();
    // The digits as an integer part and a fraction, the number being 0.d1d2… × 10^(exponent + 1).
    let point = exponent + 1;
    let mut int_part: Vec<u8> = Vec::new();
    let mut frac: Vec<u8> = Vec::new();
    for (k, &d) in digits.iter().enumerate() {
        if (k as i32) < point {
            int_part.push(d);
        } else {
            frac.push(d);
        }
    }
    if point > digits.len() as i32 {
        int_part.extend(std::iter::repeat_n(0, (point - digits.len() as i32) as usize));
    }
    if point < 0 {
        let mut f = vec![0u8; (-point) as usize];
        f.extend(frac);
        frac = f;
    }
    // Round to 12 decimals, half away from zero.
    if frac.len() > 12 {
        let round_up = frac[12] >= 5;
        frac.truncate(12);
        if round_up && add_one(&mut frac) && add_one(&mut int_part) {
            int_part.insert(0, 1);
        }
    }
    while frac.last() == Some(&0) {
        frac.pop();
    }
    let mut out = String::new();
    if negative {
        out.push('-');
    }
    let int_str: String = int_part.iter().skip_while(|&&d| d == 0).map(|&d| (b'0' + d) as char).collect();
    out.push_str(if int_str.is_empty() { "0" } else { &int_str });
    if !frac.is_empty() {
        out.push('.');
        out.extend(frac.iter().map(|&d| (b'0' + d) as char));
    }
    out
}

/// One added to the last of these decimal digits, carried leftwards: true when it carries out of the first.
fn add_one(digits: &mut [u8]) -> bool {
    for d in digits.iter_mut().rev() {
        if *d == 9 {
            *d = 0;
        } else {
            *d += 1;
            return false;
        }
    }
    true
}

pub fn is_collapsible(text: &str) -> bool {
    text.chars().all(|c| matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{c}'))
}

/// `[ \t\n\r\f]+` replaced by one space.
pub fn collapse_in_line(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut run = false;
    for c in text.chars() {
        if matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{c}') {
            if !run {
                out.push(' ');
            }
            run = true;
        } else {
            out.push(c);
            run = false;
        }
    }
    out
}

/// `white-space: normal`: runs of spaces, tabs and line breaks are one space; none at either end.
pub fn collapse(text: &str) -> String {
    collapse_in_line(text).trim_matches(' ').to_string()
}

/// A text as its white-space keeps it.
pub fn text_of(text: &str, white_space: &str, flows: bool) -> String {
    match white_space {
        "pre" | "pre-wrap" | "break-spaces" => text.replace("\r\n", "\n"),
        "pre-line" => {
            // The spaces beside a line break go (CSS Text 3 §4.1.1). In a line with other boxes, one at the text's own
            // start or end is a space of that line, as in `normal`: `<b>a</b> c` had none.
            let text = text.replace("\r\n", "\n");
            let last = text.matches('\n').count();
            let mut out = String::with_capacity(text.len());
            for (at, line) in text.split('\n').enumerate() {
                if at > 0 {
                    out.push('\n');
                }
                let line = pre_line(line);
                let line = if flows && at == 0 { line.as_str() } else { line.trim_start_matches(' ') };
                out.push_str(if flows && at == last { line } else { line.trim_end_matches(' ') });
            }
            out
        }
        _ => {
            if flows {
                collapse_in_line(text)
            } else {
                collapse(text)
            }
        }
    }
}

/// A line of `white-space: pre-line` text: runs of spaces and tabs are one space.
fn pre_line(line: &str) -> String {
    let mut out = String::new();
    let mut run = false;
    for c in line.chars() {
        if matches!(c, ' ' | '\t' | '\u{c}' | '\r') {
            if !run {
                out.push(' ');
            }
            run = true;
        } else {
            out.push(c);
            run = false;
        }
    }
    out
}

/// The text of a `<pre>` or `<listing>`: a line break right after the start tag is dropped (HTML's parsing rule; an
/// XHTML page read as XML keeps it, as Edge's XML parser does).
pub fn pre_text<'a>(tag: &str, text: &'a str, xml: bool) -> &'a str {
    if xml || tag != "pre" && tag != "listing" {
        return text;
    }
    text.strip_prefix("\r\n").or_else(|| text.strip_prefix('\n')).unwrap_or(text)
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// CSS Values 4's math functions (§10), each with its opening parenthesis: what `resolve_math` reduces wherever it
/// appears in a value.
pub const MATH_FUNCTIONS: &[&str] = &[
    "calc(", "min(", "max(", "clamp(", "round(", "mod(", "rem(", "sin(", "cos(", "tan(", "asin(", "acos(", "atan2(", "atan(",
    "pow(", "sqrt(", "hypot(", "log(", "exp(", "abs(", "sign(",
    "progress(",
];

/// calc()'s first name, which Chromium still reads as calc().
const PREFIXED_CALC: &str = "-webkit-calc(";

/// `\b(?:calc|min|max|clamp|round|…)\(` (`MATH_FUNCTIONS`) from `from`: where it starts and how long it is.
fn math_function(value: &str, from: usize) -> Option<(usize, usize)> {
    let b = value.as_bytes();
    let mut next = from;
    // (Each name ends at a parenthesis: looked for before those alone, not at each letter.)
    while let Some(open) = b.get(next..).and_then(|rest| rest.iter().position(|&c| c == b'(')).map(|p| next + p) {
        next = open + 1;
        for name in MATH_FUNCTIONS {
            let Some(i) = next.checked_sub(name.len()).filter(|&i| i >= from && b[i..next] == *name.as_bytes()) else { continue };
            let before = value[..i].chars().next_back();
            // A hyphen before one of CSS Values 4's newer functions makes it another name (`my-sqrt(`).
            let old = matches!(*name, "calc(" | "min(" | "max(" | "clamp(");
            if before.is_none_or(|c| !is_word_char(c)) && (old || before != Some('-')) {
                let prefix = i.checked_sub(PREFIXED_CALC.len() - name.len()).filter(|&at| *name == "calc(" && value.get(at..).is_some_and(|v| v.starts_with(PREFIXED_CALC)));
                return Some(prefix.map_or((i, name.len()), |at| (at, PREFIXED_CALC.len())));
            }
        }
    }
    None
}

/// The index of the `)` closing the `(` at `open`, or the end.
fn closing_parenthesis(b: &[u8], open: usize) -> usize {
    let mut depth = 0;
    let mut end = open;
    while end < b.len() {
        if b[end] == b'(' {
            depth += 1;
        } else if b[end] == b')' {
            depth -= 1;
            if depth == 0 {
                break;
            }
        }
        end += 1;
    }
    end
}

/// Evaluates the math functions of `value` that reduce to one pixel or percentage value.
pub fn resolve_math(value: &str) -> String {
    reduce_math(value, false)
}

/// `value` with what `resolve_math` reduces of it as it is written, borrowed when that is nothing: for a value read whole,
/// where a function would be no number (`transition-duration: calc(var(--n) * 1ms)`), or its slash the value's own. One of
/// lengths that depend on the element, and one with an address in it, are left.
pub fn plain_math(value: &str) -> std::borrow::Cow<'_, str> {
    if !value.contains('(') || value.contains("url(") || math_function(value, 0).is_none() {
        return value.into();
    }
    let reduced = resolve_math(value);
    if reduced == value { value.into() } else { reduced.into() }
}

/// `resolve_math` for a box's size, its limits, an inset, a margin, padding, a gap or a flex basis: a sum whose percentage
/// comes to none (`calc(40px + 0%)`) is a percentage's all the same, for what is `auto` where that has nothing to be of
/// (Blink's `PixelsAndPercent::has_explicit_percent`).
pub fn resolve_box_math(value: &str) -> String {
    reduce_math(value, true)
}

fn reduce_math(value: &str, of_box: bool) -> String {
    if !value.contains('(') || math_function(value, 0).is_none() {
        return value.to_string();
    }
    thread_local! {
        static KNOWN: [std::cell::RefCell<crate::known::Known<std::rc::Rc<str>>>; 2] = Default::default();
    }
    if let Some(known) = KNOWN.with(|k| k[usize::from(of_box)].borrow_mut().find(value)) {
        return known.to_string();
    }
    let reduced = reduce_math_as_read(value, of_box);
    KNOWN.with(|k| k[usize::from(of_box)].borrow_mut().keep(value, reduced.as_str().into()));
    reduced
}

fn reduce_math_as_read(value: &str, of_box: bool) -> String {
    let b = value.as_bytes();
    let mut result = String::new();
    let mut i = 0;
    while i < b.len() {
        let Some((at, len)) = math_function(value, i) else {
            result.push_str(&value[i..]);
            break;
        };
        result.push_str(&value[i..at]);
        let end = closing_parenthesis(b, at + len - 1);
        if end >= b.len() {
            return value.to_string();
        }
        let expression = value[at..end + 1].strip_prefix("-webkit-").unwrap_or(&value[at..end + 1]);
        let evaluated = MathParser { text: expression, i: 0, depth: 0 }.parse();
        let evaluated = evaluated.and_then(|e| match e.px {
            _ if !of_box || !e.is_of_percentage() || e.percent != 0.0 || e.is_bounded() => e.to_css(),
            0.0 => Some("0%".into()),
            _ => None,
        });
        match evaluated {
            Some(css) => result.push_str(&css),
            None => result.push_str(expression),
        }
        i = end + 1;
    }
    result
}

/// How deep CSS math nests, as Blink's `kMaxExpressionDepth` (css_math_expression_node.h, BSD): the outer function is 1,
/// each parenthesis, `calc()`, `min()`, `max()` or `clamp()` inside it one more; and how long a chain of operations kept
/// as operations grows from where it starts (`MathParser::chained`). Past it the value is not one (Edge 158 drops the
/// declaration: `calc(` and 99 parentheses are read, 100 are not), and a page nesting a million deep is read on a small
/// stack (audit of 2026-11-25, C1).
pub const MAX_MATH_DEPTH: usize = 100;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct MathValue {
    px: f64,
    percent: f64,
    number: f64,
    has_number: bool,
    /// What Blink keeps as an operation instead of simplifying it to one literal: a sum of pixels and percentages, a
    /// min(), max() or clamp() of percentages, anything made from one of these. Each step of a chain that gives one adds
    /// a level to Blink's expression tree.
    operation: bool,
    /// A percentage literal (what is not an operation is a number when `has_number`, pixels or this).
    percentage: bool,
    /// What `number` counts, with `has_number`.
    of: Quantity,
    /// The pixels a sum of pixels and a percentage is kept from by min(), max() and clamp(): it is
    /// `max(least, min(most, px + percent%))`, `least` never above `most`.
    least: Option<f64>,
    most: Option<f64>,
}

/// What a math value's `number` counts.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Quantity {
    #[default]
    Number,
    /// Radians (deg, rad, grad, turn; what asin(), acos(), atan() and atan2() give).
    Angle,
    /// Seconds (s, ms).
    Time,
}

/// What a math value is made of, for the functions that take one kind of value (CSS Values 4 §10.9: their arguments'
/// types must match): `Mixed` is a sum of pixels and a percentage, which none of them takes here.
#[derive(Clone, Copy, Debug, PartialEq)]
enum MathKind {
    Number,
    Px,
    Percent,
    Angle,
    Time,
    Mixed,
}

/// Blink's longest length (`LayoutUnit::Max`, as `getBoundingClientRect` gives it).
const LONGEST_LENGTH: f64 = 33554428.0;

impl MathValue {
    fn is_number(&self) -> bool {
        self.has_number && self.of == Quantity::Number && self.px == 0.0 && self.percent == 0.0
    }

    /// Made from a percentage, though it may come to 0.
    fn is_of_percentage(&self) -> bool {
        self.operation || self.percentage
    }

    /// Kept from some pixels by a min(), max() or clamp() of a percentage.
    fn is_bounded(&self) -> bool {
        self.least.is_some() || self.most.is_some()
    }

    /// Its parts by `by`, those that are no part of its kind left at 0 (0 times an infinity is NaN).
    fn scaled(&self, operation: bool, by: impl Fn(f64) -> f64) -> MathValue {
        MathValue {
            px: if self.has_number || self.percentage { 0.0 } else { by(self.px) },
            percent: if self.is_of_percentage() { by(self.percent) } else { 0.0 },
            number: if self.has_number { by(self.number) } else { 0.0 },
            has_number: self.has_number,
            operation,
            percentage: self.percentage,
            of: self.of,
            ..Default::default()
        }
    }

    /// Bounded by these pixels: the least wins over the most, as in clamp().
    fn within(self, least: Option<f64>, most: Option<f64>) -> MathValue {
        // (An infinity bounds nothing on its side.)
        let (least, most) = (least.filter(|&b| b != f64::NEG_INFINITY), most.filter(|&b| b != f64::INFINITY));
        let most = match (least, most) {
            (Some(least), Some(most)) => Some(least.max(most)),
            _ => most,
        };
        MathValue { least, most, ..self }
    }

    /// `other`'s bounds, each through `by` (a sum, a product); `flipped` when it turns the order (a negative factor).
    fn bounded_as(self, other: &MathValue, flipped: bool, by: impl Fn(f64) -> f64) -> MathValue {
        let (least, most) = if flipped { (other.most, other.least) } else { (other.least, other.most) };
        MathValue { least: least.map(&by), most: most.map(&by), ..self }
    }

    fn kind(&self) -> MathKind {
        if self.is_bounded() {
            MathKind::Mixed
        } else if self.of == Quantity::Angle {
            MathKind::Angle
        } else if self.of == Quantity::Time {
            MathKind::Time
        } else if self.is_number() {
            MathKind::Number
        } else if self.px == 0.0 && (self.percent != 0.0 || self.percentage) {
            MathKind::Percent
        } else if self.percent == 0.0 {
            MathKind::Px
        } else {
            MathKind::Mixed
        }
    }

    /// Its one value, in its kind's unit (radians for an angle, seconds for a time).
    fn scalar(&self) -> f64 {
        match self.kind() {
            MathKind::Number | MathKind::Angle | MathKind::Time => self.number,
            MathKind::Px => self.px,
            MathKind::Percent => self.percent,
            MathKind::Mixed => f64::NAN,
        }
    }

    /// `v` in `kind`'s unit, a value of that kind.
    fn of_kind(kind: MathKind, v: f64) -> MathValue {
        match kind {
            MathKind::Number => MathValue { number: v, has_number: true, ..Default::default() },
            MathKind::Angle => MathValue { number: v, has_number: true, of: Quantity::Angle, ..Default::default() },
            MathKind::Time => MathValue { number: v, has_number: true, of: Quantity::Time, ..Default::default() },
            MathKind::Percent => MathValue { percent: v, percentage: true, ..Default::default() },
            MathKind::Px | MathKind::Mixed => MathValue { px: v, ..Default::default() },
        }
    }

    fn to_css(&self) -> Option<String> {
        // NaN is 0, an infinite length the longest one (CSS Values 4 §10.9; Tailwind's `rounded-full` is
        // `calc(infinity * 1px)`); an infinite number is for its property to read (`flex_number`).
        if self.has_number && !self.number.is_finite() {
            return match self.of {
                Quantity::Number if self.number.is_nan() => Some("0".into()),
                Quantity::Number if self.number > 0.0 => Some("calc(infinity)".into()),
                Quantity::Number => Some("calc(-infinity)".into()),
                _ => None,
            };
        }
        if !(self.px.is_finite() && self.percent.is_finite()) {
            let all = self.px + self.percent;
            let length = if all.is_nan() { 0.0 } else { LONGEST_LENGTH.copysign(all) };
            let bounded = length.min(self.most.unwrap_or(f64::INFINITY)).max(self.least.unwrap_or(f64::NEG_INFINITY));
            return Some(format!("{}px", format(bounded)));
        }
        if self.is_bounded() {
            return None;
        }
        if self.of == Quantity::Angle {
            Some(format!("{}deg", format(self.number.to_degrees())))
        } else if self.of == Quantity::Time {
            Some(format!("{}s", format(self.number)))
        } else if self.is_number() {
            Some(format(self.number))
        } else if self.percent == 0.0 {
            Some(format!("{}px", format(self.px)))
        } else if self.px == 0.0 {
            Some(format!("{}%", format(self.percent)))
        } else {
            None
        }
    }
}

/// A recursive-descent reader of CSS math: `+ - * /`, parentheses, nested `calc()`, `min()`, `max()`, `clamp()`; no
/// deeper than `MAX_MATH_DEPTH`.
struct MathParser<'a> {
    text: &'a str,
    i: usize,
    /// The functions and parentheses open where it reads.
    depth: usize,
}

impl MathParser<'_> {
    fn parse(&mut self) -> Option<MathValue> {
        let value = self.term();
        self.skip();
        if self.i == self.text.len() { value } else { None }
    }

    fn byte(&self) -> Option<u8> {
        self.text.as_bytes().get(self.i).copied()
    }

    /// A chain's next operation, `value`, at `chain` levels: one more when it is kept as an operation, back to where the
    /// chain starts when it is simplified; None past `MAX_MATH_DEPTH` (Blink's ParseAdditiveValueExpression and
    /// ParseValueMultiplicativeExpression).
    fn chained(&self, value: MathValue, chain: &mut usize) -> Option<MathValue> {
        *chain = if value.operation { *chain + 1 } else { self.depth + 1 };
        (*chain <= MAX_MATH_DEPTH).then_some(value)
    }

    fn term(&mut self) -> Option<MathValue> {
        let mut left = self.factor();
        let mut chain = self.depth + 1;
        while let Some(l) = left {
            self.skip();
            let Some(op) = self.byte().filter(|&c| c == b'+' || c == b'-') else { break };
            self.i += 1;
            let r = self.factor()?;
            if l.is_number() != r.is_number() || l.of != r.of {
                return None;
            }
            let sign = if op == b'+' { 1.0 } else { -1.0 };
            let operation = l.operation || r.operation || l.percentage != r.percentage;
            let sum = MathValue {
                px: l.px + sign * r.px,
                percent: l.percent + sign * r.percent,
                number: l.number + sign * r.number,
                has_number: l.is_number() || l.of != Quantity::Number,
                operation,
                percentage: !operation && l.percentage,
                of: l.of,
                ..Default::default()
            };
            // Bounds move with pixels alone.
            let sum = match (l.is_bounded(), r.is_bounded()) {
                (false, false) => sum,
                (true, false) if r.percent == 0.0 => sum.bounded_as(&l, false, |b| b + sign * r.px),
                (false, true) if l.percent == 0.0 => sum.bounded_as(&r, sign < 0.0, |b| l.px + sign * b),
                _ => return None,
            };
            left = Some(self.chained(sum, &mut chain)?);
        }
        left
    }

    fn factor(&mut self) -> Option<MathValue> {
        let mut left = self.atom();
        let mut chain = self.depth + 1;
        while let Some(l) = left {
            self.skip();
            let Some(op) = self.byte().filter(|&c| c == b'*' || c == b'/') else { break };
            self.i += 1;
            let r = self.atom()?;
            let operation = l.operation || r.operation;
            let product = if op == b'*' {
                if l.is_number() {
                    r.scaled(operation, |v| v * l.number).bounded_as(&r, l.number < 0.0, |b| b * l.number)
                } else if r.is_number() {
                    l.scaled(operation, |v| v * r.number).bounded_as(&l, r.number < 0.0, |b| b * r.number)
                } else {
                    return None;
                }
            } else if !r.is_number() && r.kind() == l.kind() && r.kind() != MathKind::Mixed {
                // A value over one of its own kind (10px / 2px, 90deg / 1turn): a number (CSS Values 4 §10.9.1).
                MathValue { number: l.scalar() / r.scalar(), has_number: true, operation, ..Default::default() }
            } else {
                if !r.is_number() {
                    return None;
                }
                l.scaled(operation, |v| v / r.number).bounded_as(&l, r.number < 0.0, |b| b / r.number)
            };
            left = Some(self.chained(product, &mut chain)?);
        }
        left
    }

    /// calc(), min(), max(), clamp() or parentheses (`name`, with its opening parenthesis) at `i`: its value.
    fn math_function(&mut self, name: &str) -> Option<MathValue> {
        self.i += name.len();
        // A value that does not parse ends the whole expression (no caller goes on): depth is only undone on success.
        self.depth += 1;
        if self.depth > MAX_MATH_DEPTH {
            return None;
        }
        // round()'s rounding strategy, before its first comma.
        let mut strategy = "nearest";
        if name == "round(" {
            self.skip();
            for word in ["nearest", "up", "down", "to-zero"] {
                let rest = &self.text[self.i..];
                if rest.starts_with(word) && rest[word.len()..].trim_start().starts_with(',') {
                    strategy = word;
                    self.i += word.len();
                    self.skip();
                    self.i += 1;
                    break;
                }
            }
        }
        let mut arguments = Vec::new();
        loop {
            let argument = self.term()?;
            arguments.push(argument);
            self.skip();
            if self.byte() == Some(b',') && !matches!(name, "calc(" | "(" | PREFIXED_CALC) {
                self.i += 1;
                continue;
            }
            break;
        }
        self.skip();
        if self.byte() != Some(b')') {
            return None;
        }
        self.i += 1;
        self.depth -= 1;
        let value = match name {
            "min(" => extreme(&arguments, true),
            "max(" => extreme(&arguments, false),
            "clamp(" if arguments.len() == 3 => {
                extreme(&[arguments[1], arguments[2]], true).and_then(|inner| extreme(&[inner, arguments[0]], false))
            }
            "clamp(" => None,
            "calc(" | "(" | PREFIXED_CALC => return (arguments.len() == 1).then(|| arguments[0]),
            _ => numeric_function(name, strategy, &arguments),
        };
        // Blink simplifies a comparison of pixels or of numbers to its result, not one of percentages.
        value.map(|v| {
            let operation = arguments.iter().any(|a| a.operation || a.percentage);
            MathValue { operation, percentage: !operation && v.percentage, ..v }
        })
    }

    fn atom(&mut self) -> Option<MathValue> {
        self.skip();
        if self.i >= self.text.len() {
            return None;
        }
        for name in MATH_FUNCTIONS.iter().copied().chain(["(", PREFIXED_CALC]) {
            if self.text[self.i..].starts_with(name) {
                return self.math_function(name);
            }
        }
        // CSS Values 4 §10.7.1's constants, whole words: e, pi, infinity, -infinity, NaN (case-insensitive).
        let rest = &self.text[self.i..];
        for (word, value) in [("-infinity", f64::NEG_INFINITY), ("infinity", f64::INFINITY), ("pi", std::f64::consts::PI), ("e", std::f64::consts::E), ("nan", f64::NAN)] {
            if rest.get(..word.len()).is_some_and(|start| start.eq_ignore_ascii_case(word))
                && !rest[word.len()..].chars().next().is_some_and(|c| is_word_char(c) || c == '-' || c == '(')
            {
                self.i += word.len();
                return Some(MathValue { number: value, has_number: true, ..Default::default() });
            }
        }
        // \G(?<n>number)(?<u>px|%|deg|grad|rad|turn|ms|s)?(?![\w])
        let b = self.text.as_bytes();
        let end = scan_number(b, self.i, true)?;
        let n = parse_double(&self.text[self.i..end])?;
        let word_after = |k: usize| self.text[k..].chars().next().is_some_and(is_word_char);
        let unit = ["px", "%", "deg", "grad", "rad", "turn", "ms", "s"].into_iter().find(|u| self.text[end..].starts_with(u) && !word_after(end + u.len()));
        let unit = match unit {
            Some(u) => u,
            None if !word_after(end) => "",
            None => return None,
        };
        self.i = end + unit.len();
        let angle = |radians: f64| Some(MathValue::of_kind(MathKind::Angle, radians));
        let time = |seconds: f64| Some(MathValue::of_kind(MathKind::Time, seconds));
        match unit {
            "px" => Some(MathValue { px: n, ..Default::default() }),
            "%" => Some(MathValue { percent: n, percentage: true, ..Default::default() }),
            "deg" => angle(n.to_radians()),
            "grad" => angle(n * std::f64::consts::PI / 200.0),
            "rad" => angle(n),
            "turn" => angle(n * std::f64::consts::TAU),
            "ms" => time(n / 1000.0),
            "s" => time(n),
            _ => Some(MathValue { number: n, has_number: true, ..Default::default() }),
        }
    }

    fn skip(&mut self) {
        while let Some(c) = self.text[self.i..].chars().next().filter(|c| c.is_whitespace()) {
            self.i += c.len_utf8();
        }
    }
}

/// min() or max(): of values of one kind (all pixels, all percentages or all numbers), the first extreme one; of
/// pixels and percentages, `bounded_extreme`.
fn extreme(values: &[MathValue], min: bool) -> Option<MathValue> {
    if values.is_empty() {
        return None;
    }
    if values.iter().any(|v| v.of != Quantity::Number) {
        if !values.iter().all(|v| v.of == values[0].of) {
            return None;
        }
        let key = |v: &MathValue| v.number;
        let mut best = values[0];
        for v in &values[1..] {
            if (min && key(v) < key(&best)) || (!min && key(v) > key(&best)) {
                best = *v;
            }
        }
        return Some(best);
    }
    let bounded = values.iter().any(MathValue::is_bounded);
    let numbers = values.iter().all(|v| v.is_number());
    let pxs = !bounded && values.iter().all(|v| !v.is_number() && v.percent == 0.0);
    let percents = !bounded && values.iter().all(|v| !v.is_number() && v.px == 0.0);
    if !(numbers || pxs || percents) {
        if values.iter().any(|v| v.is_number()) {
            return None;
        }
        let mut best = values[0];
        for v in &values[1..] {
            best = bounded_extreme(&best, v, min)?;
        }
        return Some(best);
    }
    let key = |v: &MathValue| if numbers { v.number } else if pxs { v.px } else { v.percent };
    let mut best = values[0];
    for v in &values[1..] {
        if (min && key(v) < key(&best)) || (!min && key(v) > key(&best)) {
            best = *v;
        }
    }
    Some(best)
}

/// min() or max() of two values of pixels and percentages: one bounded by the other's pixels, or the one that is the
/// extreme one whatever the percentages are of (nothing negative); None when that depends on it (`min(90%, 100% - 20px)`).
fn bounded_extreme(a: &MathValue, b: &MathValue, min: bool) -> Option<MathValue> {
    let pixels = |v: &MathValue| (v.percent == 0.0 && !v.is_bounded()).then_some(v.px);
    if let (Some(x), Some(y)) = (pixels(a), pixels(b)) {
        return Some(if (y < x) == min && x != y { *b } else { *a });
    }
    let bounded_by = |v: &MathValue, px: f64| {
        let nearest = |bound: Option<f64>| Some(bound.map_or(px, |b| if min { b.min(px) } else { b.max(px) }));
        // min(max(least, x), px) is max(min(least, px), min(x, px)); max(max(least, x), px), max(max(least, px), x).
        if min { v.within(v.least.map(|b| b.min(px)), nearest(v.most)) } else { v.within(nearest(v.least), v.most) }
    };
    if let Some(px) = pixels(b) {
        return Some(bounded_by(a, px));
    }
    if let Some(px) = pixels(a) {
        return Some(bounded_by(b, px));
    }
    // Two percentages, bounded on the side compared at most: that bound is the nearer of theirs.
    let (a_bound, b_bound, others) = if min { (a.most, b.most, (a.least, b.least)) } else { (a.least, b.least, (a.most, b.most)) };
    if others != (None, None) {
        return None;
    }
    let below = |v: &MathValue, w: &MathValue| v.px <= w.px && v.percent <= w.percent;
    let extreme = match (below(a, b), below(b, a)) {
        (true, _) => if min { a } else { b },
        (_, true) => if min { b } else { a },
        _ => return None,
    };
    let unbounded = MathValue { least: None, most: None, ..*extreme };
    Some([a_bound, b_bound].into_iter().flatten().fold(unbounded, |v, px| bounded_by(&v, px)))
}

/// CSS Values 4's other math functions (§10.4 to §10.9) over their arguments, already read: round() (with its
/// `strategy`), mod(), rem(), the trigonometric functions, pow(), sqrt(), hypot(), log(), exp(), abs(), sign(), progress(). None
/// when their types do not match (a sum of pixels and a percentage is no argument here) or when the arguments' count is
/// wrong; a result that is not finite is kept as a value (`to_css` leaves the expression as written).
fn numeric_function(name: &str, strategy: &str, a: &[MathValue]) -> Option<MathValue> {
    use MathKind::*;
    let kind = a.first()?.kind();
    if kind == Mixed {
        return None;
    }
    let same = a.iter().all(|v| v.kind() == kind);
    let number = |v: f64| Some(MathValue::of_kind(Number, v));
    let angle = |v: f64| Some(MathValue::of_kind(Angle, v));
    let x = a[0].scalar();
    match (name, a.len()) {
        ("round(", 1 | 2) if same => {
            // round(A) rounds to the nearest integer of its unit (CSS Values 4 §10.4: B defaults to 1).
            let step = a.get(1).map_or(1.0, MathValue::scalar).abs();
            if step == 0.0 {
                return Some(MathValue::of_kind(kind, f64::NAN));
            }
            let q = x / step;
            let r = match strategy {
                "up" => q.ceil(),
                "down" => q.floor(),
                "to-zero" => q.trunc(),
                // Half way rounds up, towards +∞.
                _ => (q + 0.5).floor(),
            };
            Some(MathValue::of_kind(kind, r * step))
        }
        ("mod(", 2) | ("rem(", 2) if same => {
            let b = a[1].scalar();
            if b == 0.0 {
                return Some(MathValue::of_kind(kind, f64::NAN));
            }
            // mod() takes the divisor's sign (floored), rem() the dividend's (truncated).
            let q = if name == "mod(" { (x / b).floor() } else { (x / b).trunc() };
            Some(MathValue::of_kind(kind, x - b * q))
        }
        ("sin(", 1) | ("cos(", 1) | ("tan(", 1) if matches!(kind, Number | Angle) => number(match name {
            "sin(" => x.sin(),
            "cos(" => x.cos(),
            _ => x.tan(),
        }),
        ("asin(", 1) if kind == Number => angle(x.asin()),
        ("acos(", 1) if kind == Number => angle(x.acos()),
        ("atan(", 1) if kind == Number => angle(x.atan()),
        ("atan2(", 2) if same => angle(x.atan2(a[1].scalar())),
        ("pow(", 2) if same && kind == Number => number(x.powf(a[1].scalar())),
        ("sqrt(", 1) if kind == Number => number(x.sqrt()),
        ("exp(", 1) if kind == Number => number(x.exp()),
        ("log(", 1) if kind == Number => number(x.ln()),
        ("log(", 2) if same && kind == Number => number(x.ln() / a[1].scalar().ln()),
        ("hypot(", _) if same => Some(MathValue::of_kind(kind, a.iter().map(|v| v.scalar() * v.scalar()).sum::<f64>().sqrt())),
        // How far from the second argument to the third the first is, from 0 to 1 (CSS Values 5 §2.5).
        ("progress(", 3) if same => {
            let (from, to) = (a[1].scalar(), a[2].scalar());
            number(if from == to { f64::from(u8::from(x > from)) } else { ((x - from) / (to - from)).clamp(0.0, 1.0) })
        }
        ("abs(", 1) => Some(MathValue::of_kind(kind, x.abs())),
        ("sign(", 1) => number(if x > 0.0 {
            1.0
        } else if x < 0.0 {
            -1.0
        } else {
            x
        }),
        _ => None,
    }
}

/// A math expression (`calc(…)`, `(…)` or any of `MATH_FUNCTIONS`) reduced to pixels plus a percentage of what it is
/// measured against, for the readers that resolve the percentage later (a clip-path's or a border-shape's points):
/// `calc((100% - 10px) / 2)` is (-5, 50). None when it is not a length, or does not parse.
pub fn math_length(expression: &str) -> Option<(f64, f64)> {
    let v = MathParser { text: expression.trim(), i: 0, depth: 0 }.parse()?;
    if v.of != Quantity::Number || v.is_bounded() || v.is_number() && v.number != 0.0 || !(v.px.is_finite() && v.percent.is_finite()) {
        return None;
    }
    Some((v.px, v.percent))
}

/// A math expression's pixels, its percentages those of `of`: written as pixels first, for a min() or a max() to compare
/// them with the others.
pub fn math_pixels(expression: &str, of: f64) -> Option<f64> {
    let mut text = String::with_capacity(expression.len() + 8);
    let mut rest = expression;
    while let Some(at) = rest.find('%') {
        let start = rest[..at].rfind(|c: char| !(c.is_ascii_digit() || c == '.')).map_or(0, |i| i + 1);
        let percent: f64 = rest[start..at].parse().ok()?;
        text.push_str(&rest[..start]);
        text.push_str(&format!("{}px", of * percent / 100.0));
        rest = &rest[at + 1..];
    }
    text.push_str(rest);
    math_length(&text).map(|(px, _)| px)
}

/// A value's words between its spaces, a function's (`calc(100% - 32px)`) kept whole.
pub fn words(value: &str) -> Vec<&str> {
    let (mut words, mut start, mut depth) = (Vec::new(), 0, 0i32);
    for (i, c) in value.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ' ' if depth <= 0 => {
                words.push(&value[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    words.push(&value[start..]);
    words.retain(|w| !w.is_empty());
    words
}

pub(crate) const UNIT_NUMBER_UNITS: &[&str] =
    &["em", "rem", "ex", "ch", "lh", "cap", "ic", "rex", "rch", "rlh", "rcap", "ric", "vw", "vh", "vmin", "vmax", "svw", "svh", "lvw", "lvh", "dvw", "dvh", "in", "cm", "mm", "q", "pt", "pc", "cqw", "cqh", "cqi", "cqb", "cqmin", "cqmax", "vi", "vb", "svi", "svb", "lvi", "lvb", "dvi", "dvb", "svmin", "svmax", "lvmin", "lvmax", "dvmin", "dvmax"];

/// `(?<![\w#.-])(?<n>number)(?<u>em|rem|…|pc)(?![\w%-])` replaced left to right by `f(number, unit)` (None keeps it).
pub fn replace_unit_numbers(value: &str, f: &mut dyn FnMut(&str, &str) -> Option<String>) -> String {
    replace_numbers_in(value, UNIT_NUMBER_UNITS, f)
}

/// Each length in px of a value multiplied by `k` (a zoom: CSS Viewport 1 §5), but in a string or a url().
pub fn scale_px(value: &str, k: f64) -> String {
    let scale = |part: &str| replace_numbers_in(part, &["px"], &mut |n, _| number(n).map(|n| format!("{}px", format(n * k))));
    if !value.contains(['"', '\'', '(']) {
        return scale(value);
    }
    let (b, mut out, mut from, mut i) = (value.as_bytes(), String::with_capacity(value.len()), 0, 0);
    while i < b.len() {
        let end = match b[i] {
            q @ (b'"' | b'\'') => b[i + 1..].iter().position(|&c| c == q).map_or(b.len(), |e| i + 2 + e),
            b'(' if value[..i].to_ascii_lowercase().ends_with("url") => b[i..].iter().position(|&c| c == b')').map_or(b.len(), |e| i + 1 + e),
            _ => {
                i += 1;
                continue;
            }
        };
        out.push_str(&scale(&value[from..i]));
        out.push_str(&value[i..end]);
        (from, i) = (end, end);
    }
    out.push_str(&scale(&value[from..]));
    out
}

fn replace_numbers_in(value: &str, units: &[&'static str], f: &mut dyn FnMut(&str, &str) -> Option<String>) -> String {
    let b = value.as_bytes();
    let mut out = String::with_capacity(value.len());
    let mut copied = 0;
    let mut i = 0;
    while i < b.len() {
        // (Where a number may start: never inside a character.)
        if !matches!(b[i], b'0'..=b'9' | b'+' | b'-' | b'.') {
            i += 1;
            continue;
        }
        if let Some((end, unit)) = unit_number_at(value, i, units) {
            let after = end + unit.len();
            if let Some(replacement) = f(&value[i..end], unit) {
                out.push_str(&value[copied..i]);
                out.push_str(&replacement);
                copied = after;
            }
            i = after;
            continue;
        }
        i += 1;
    }
    out.push_str(&value[copied..]);
    out
}

/// A number with one of `UNIT_NUMBER_UNITS` at `i` (a char boundary), a whole word: where its number ends, and its
/// unit.
fn unit_number_at(value: &str, i: usize, units: &[&'static str]) -> Option<(usize, &'static str)> {
    let before_ok = value[..i].chars().next_back().is_none_or(|c| !(is_word_char(c) || c == '#' || c == '.' || c == '-'));
    if !before_ok {
        return None;
    }
    let end = scan_number(value.as_bytes(), i, true)?;
    let unit = units.iter().find(|u| value[end..].starts_with(*u))?;
    let after = end + unit.len();
    let after_ok = value[after..].chars().next().is_none_or(|c| !(is_word_char(c) || c == '%' || c == '-'));
    after_ok.then_some((end, *unit))
}

/// The `font` shorthand: what precedes the size, the size, the line height, the family.
pub struct FontShorthand<'a> {
    pub pre: &'a str,
    pub size: &'a str,
    pub line_height: Option<&'a str>,
    pub family: &'a str,
}

const FONT_PRE: &[&str] = &[
    "normal", "italic", "oblique", "small-caps", "bold", "bolder", "lighter", "ultra-condensed", "extra-condensed",
    "condensed", "semi-condensed", "semi-expanded", "expanded", "extra-expanded", "ultra-expanded",
];
/// Longest first: the regex backtracks from `small` to `smaller` when only the longer word is followed by a space.
const FONT_SIZE_WORDS: &[&str] = &["xxx-large", "xx-small", "xx-large", "x-small", "x-large", "smaller", "larger", "medium", "small", "large"];

fn ws_len(s: &str) -> usize {
    s.chars().take_while(|c| c.is_whitespace()).map(char::len_utf8).sum()
}

/// Where a math function at `at` ends (after its closing parenthesis), as the C# `FontShorthand` regex matches one:
/// `(?:calc|clamp|min|max)\((?:[^()]|\((?:[^()]|\([^()]*\))*\))*\)`, parentheses nested three deep at most.
fn math_function_end(value: &str, at: usize) -> Option<usize> {
    let rest = &value[at..];
    let open = ["calc(", "clamp(", "min(", "max("].iter().find(|f| rest.starts_with(**f))?.len();
    let mut depth = 1;
    for (i, c) in rest[open..].char_indices() {
        match c {
            '(' if depth == 3 => return None,
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(at + open + i + 1);
                }
            }
            _ => {}
        }
    }
    None
}

/// The C# `FontShorthand` regex.
pub fn font_shorthand(value: &str) -> Option<FontShorthand<'_>> {
    let i = font_pre_end(value);
    let pre = &value[..i];
    let mut j = font_size_end(value, i)?;
    let size = &value[i..j];
    let mut line_height = None;
    if let Some((lh, end)) = font_line_height(value, j) {
        (line_height, j) = (Some(lh), end);
    }
    // \s+(?<family>.+)$
    let ws = ws_len(&value[j..]);
    if ws == 0 {
        return None;
    }
    let family = &value[j + ws..];
    if family.is_empty() {
        return None;
    }
    Some(FontShorthand { pre, size, line_height, family })
}

/// `(?<pre>(?:keyword\s+)*)`: where the keywords (and numeric weights) before the size end.
fn font_pre_end(value: &str) -> usize {
    let mut i = 0;
    loop {
        let rest = &value[i..];
        let word_len = rest.find(|c: char| c.is_whitespace()).unwrap_or(rest.len());
        let word = &rest[..word_len];
        // (Any whole number from 1 to 1000, CSS Fonts 4 §2.2: `font: 450 64px Geist`.)
        let is_weight = !word.is_empty() && word.bytes().all(|b| b.is_ascii_digit()) && word.parse().is_ok_and(|w: u32| (1..=1000).contains(&w));
        if (FONT_PRE.contains(&word) || is_weight) && word_len < rest.len() {
            let ws = ws_len(&rest[word_len..]);
            if ws > 0 {
                i += word_len + ws;
                continue;
            }
        }
        return i;
    }
}

/// `(?<size>math|[+]?(?:\d+\.?\d*|\.\d+)(?:px|em|rem|%|pt|vw|vh|ex|ch)|keywords|0)` from `i`: where the size ends.
fn font_size_end(value: &str, i: usize) -> Option<usize> {
    if let Some(end) = math_function_end(value, i) {
        return Some(end);
    }
    let b = value.as_bytes();
    let mut j = i;
    if j < b.len() && b[j] == b'+' {
        j += 1;
    }
    if let Some(end) = scan_number(b, j, false).filter(|_| j >= b.len() || b[j] != b'-') {
        for unit in [
            "px", "em", "rem", "%", "pt", "pc", "in", "cm", "mm", "q", "vw", "vh", "vmin", "vmax", "vi", "vb", "svw", "svh", "lvw", "lvh",
            "dvw", "dvh", "ex", "ch", "lh", "rlh", "cap", "ic", "rex", "rch", "rcap", "ric", "cqw", "cqh", "cqi", "cqb", "cqmin", "cqmax", "svi", "svb", "lvi", "lvb", "dvi", "dvb", "svmin", "svmax", "lvmin", "lvmax", "dvmin", "dvmax",
        ] {
            if value[end..].starts_with(unit) {
                return Some(end + unit.len());
            }
        }
    }
    FONT_SIZE_WORDS.iter().chain(["0"].iter()).find(|word| value[i..].starts_with(*word)).map(|word| i + word.len())
}

/// `(?:\s*/\s*(?<lh>math|[^\s]+))?` from `j`, the end of the size: the line height and where it ends, the first that the
/// family can follow (white space, then something); None for none.
fn font_line_height(value: &str, j: usize) -> Option<(&str, usize)> {
    let mut k = j + ws_len(&value[j..]);
    if !value[k..].starts_with('/') {
        return None;
    }
    k += 1;
    k += ws_len(&value[k..]);
    let run = value[k..].find(|c: char| c.is_whitespace()).unwrap_or(value.len() - k);
    let ends = [math_function_end(value, k), (run > 0).then_some(k + run)];
    let end = ends.into_iter().flatten().find(|&end| {
        let ws = ws_len(&value[end..]);
        ws > 0 && end + ws < value.len()
    })?;
    Some((&value[k..end], end))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values() {
        assert_eq!(format(0.1 + 0.2), "0.3");
        assert_eq!(format(1.0 / 3.0), "0.333333333333");
        assert_eq!(format(-2.5), "-2.5");
        assert_eq!(format(1234.0), "1234");
        assert_eq!(format(-0.0), "-0");
        assert_eq!(resolve_math("calc(10px + 2 * 5px) auto min(50%, 20%)"), "20px auto 20%");
        assert_eq!(resolve_math("clamp(1px, 5px, 3px)"), "3px");
        assert_eq!(resolve_math("calc(1px + 10%)"), "calc(1px + 10%)");
        // Percentages that come to 0: pixels, but for what a percentage of nothing makes `auto`.
        for (value, plain, of_box) in [
            ("calc(40px + 10% - 20% / 2)", "40px", "calc(40px + 10% - 20% / 2)"),
            ("calc(0px + 0%)", "0px", "0%"),
            ("calc(1px + 2px)", "3px", "3px"),
            ("calc(50%)", "50%", "50%"),
        ] {
            assert_eq!((resolve_math(value), resolve_box_math(value)), (plain.to_string(), of_box.to_string()), "{value}");
        }
        assert_eq!(calc_length("calc(40px + 0%)"), Some(UiLength::Calc(40.0, NO_PERCENT)));
        assert_eq!(calc_length("calc(40px)"), Some(UiLength::Calc(40.0, 0.0)));
        let f = font_shorthand("italic bold 12px/1.5 \"Helvetica Neue\", Arial").unwrap();
        assert_eq!((f.pre, f.size, f.line_height, f.family), ("italic bold ", "12px", Some("1.5"), "\"Helvetica Neue\", Arial"));
        let mut seen = Vec::new();
        let r = replace_unit_numbers("2em .5rem a1em #3em 4em%", &mut |n, u| {
            seen.push(format!("{n}{u}"));
            Some("X".into())
        });
        assert_eq!(r, "X X a1em #3em 4em%");
        assert_eq!(scale_px("1px calc(2.5px + 1em) url(a10px.png) \"3px\" -4px 5pt", 2.0), "2px calc(5px + 1em) url(a10px.png) \"3px\" -8px 5pt");
        assert_eq!(collapse("  a \n\t b  "), "a b");
        assert_eq!(text_of(" a  b \n  c ", "pre-line", false), "a b\nc");
        assert_eq!(text_of(" a  b \n  c ", "pre-line", true), " a b\nc ");
        assert_eq!(text_of("  ", "pre-line", true), " ");
        assert_eq!(text_of(" \n ", "pre-line", true), "\n");
    }

    #[test]
    fn a_length_is_no_longer_than_blink_s() {
        assert_eq!(length("-99999999999px", false), Some(UiLength::Points(-33554430.0)));
        assert_eq!(length("12345674890px", false), Some(UiLength::Points(33554429.0)));
        assert_eq!(length("33554429px", false), Some(UiLength::Points(33554429.0)));
        assert_eq!(box_length("calc(100% - 9999999999px)", false), Some(UiLength::Calc(LEAST as f32, 100.0)));
        assert_eq!(box_length("min(50%, 9999999999px)", false), Some(UiLength::Min(0.0, 50.0, LONGEST as f32)));
    }

    /// `math_function` as it was, each letter looked at.
    fn math_function_letter_by_letter(value: &str, from: usize) -> Option<(usize, usize)> {
        for i in (from..value.len()).filter(|&i| value.is_char_boundary(i)) {
            let before = value[..i].chars().next_back();
            if before.is_some_and(is_word_char) {
                continue;
            }
            for name in MATH_FUNCTIONS {
                let old = matches!(*name, "calc(" | "min(" | "max(" | "clamp(");
                if value[i..].starts_with(name) && (old || before != Some('-')) {
                    let prefixed = *name == "calc(" && value[..i].ends_with("-webkit-");
                    return Some(if prefixed { (i - 8, name.len() + 8) } else { (i, name.len()) });
                }
            }
        }
        None
    }

    #[test]
    fn a_math_function_is_found_by_its_parenthesis() {
        let pieces = ["calc(", "-webkit-calc(", "min(", "atan(", "tan(", "atan2(", "my-", "-", "é", "_", "1px", " ", ")", "(", "rgb(", "sqrt(", "progress(", "x", ","];
        let mut seed = 7_u32;
        for _ in 0..20_000 {
            let mut value = String::new();
            for _ in 0..6 {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                value.push_str(pieces[(seed >> 16) as usize % pieces.len()]);
            }
            for from in (0..=value.len()).filter(|&i| value.is_char_boundary(i)) {
                assert_eq!(math_function(&value, from), math_function_letter_by_letter(&value, from), "{value} from {from}");
            }
        }
        assert_eq!(math_function("-webkit-calc(1px)", 0), Some((0, 13)));
    }

    #[test]
    fn math_functions_of_css_values_4_are_reduced() {
        // The card of the border-shape example: --r = 1.5em / 2 + 0.25em at 16px, --c = --r * sqrt(2).
        assert_eq!(resolve_math("calc(calc(24px / 2 + 4px) * sqrt(2))"), "22.62741699797px");
        assert_eq!(resolve_math("calc(pow(2, 10) * 1px)"), "1024px");
        assert_eq!(resolve_math("hypot(3px, 4px)"), "5px");
        assert_eq!(resolve_math("round(10.5px)"), "11px");
        assert_eq!(resolve_math("round(-10.5px)"), "-10px");
        assert_eq!(resolve_math("round(down, 17px, 5px)"), "15px");
        assert_eq!(resolve_math("round(up, 11px, 5px) round(to-zero, -7.5, 2)"), "15px -6");
        assert_eq!(resolve_math("mod(-7px, 3px) rem(-7px, 3px)"), "2px -1px");
        assert_eq!(resolve_math("abs(-12%) sign(-3px) sign(0)"), "12% -1 0");
        assert_eq!(resolve_math("calc(sin(30deg) * 100px)"), "50px");
        assert_eq!(resolve_math("calc(cos(0.5turn) * 10px)"), "-10px");
        assert_eq!(resolve_math("calc(tan(45deg))"), "1");
        assert_eq!(resolve_math("atan2(1px, 1px) acos(0)"), "45deg 90deg");
        assert_eq!(resolve_math("calc(asin(1) / 1deg)"), "90");
        assert_eq!(resolve_math("calc(10px * pi / pi) calc(log(e)) exp(0) log(8, 2)"), "10px 1 1 3");
        assert_eq!(resolve_math("calc(100px / 4px)"), "25");
        assert_eq!(resolve_math("min(30deg, 1rad)"), "30deg");
        // Times (`animation-delay: calc(var(--i) * 80ms)`).
        assert_eq!(resolve_math("calc(3 * 80ms) calc(1s - 250ms) calc(-1 * .5s)"), "0.24s 0.75s -0.5s");
        assert_eq!(resolve_math("min(300ms, 1s) clamp(0s, 2s, 1500ms) round(1.3s, 500ms)"), "0.3s 1.5s 1.5s");
        assert_eq!(resolve_math("calc(1s / 250ms) calc(10px * (1s / 500ms))"), "4 20px");
        assert_eq!(resolve_math("fade calc(2 * 1s) ease calc(1s / 4)"), "fade 2s ease 0.25s");
        for mixed in ["calc(1s + 1)", "calc(1s + 1px)", "calc(1s + 1deg)", "max(1s, 1turn)", "calc(1s * 1s)", "calc(1 / 1s)"] {
            assert_eq!(resolve_math(mixed), mixed);
        }
        // Types that do not match, and what is not finite, stay as written.
        assert_eq!(resolve_math("sqrt(4px)"), "sqrt(4px)");
        assert_eq!(resolve_math("pow(2px, 2)"), "pow(2px, 2)");
        assert_eq!(resolve_math("calc(1px + 1deg)"), "calc(1px + 1deg)");
        assert_eq!(resolve_math("round(calc(1px + 10%))"), "round(calc(1px + 10%))");
        // An infinite length is the longest one, NaN is 0, and a division by zero is one or the other.
        for (value, resolved) in [
            ("calc(infinity * 1px)", "33554428px"),
            ("calc(-infinity * 1px)", "-33554428px"),
            ("calc(10px + 1px / 0)", "33554428px"),
            ("calc(100% / 0)", "33554428px"),
            ("calc(100% - infinity * 1px)", "-33554428px"),
            ("calc(NaN * 1px)", "0px"),
            ("calc(0px / 0)", "0px"),
            ("calc(infinity * 0px + 7px)", "0px"),
            ("min(infinity * 1px, 30px)", "30px"),
            ("clamp(10px, infinity * 1px, 40px)", "40px"),
            ("min(100%, infinity * 1px)", "100%"),
            ("min(100% / 0, 60px)", "60px"),
            ("calc(1px * (1 / 0))", "33554428px"),
            ("calc(1 / 0)", "calc(infinity)"),
            ("calc(NaN)", "0"),
        ] {
            assert_eq!(resolve_math(value), resolved, "{value}");
        }
        // calc()'s first name.
        assert_eq!(resolve_math("-webkit-calc(50px + 10px) calc(1px + -webkit-calc(2 * 2px))"), "60px 5px");
        assert_eq!(resolve_math("-webkit-calc(100% - 20px)"), "calc(100% - 20px)");
        assert_eq!(resolve_math("-moz-calc(1px + 1px)"), "-moz-2px");
        assert_eq!(resolve_math("progress(5, 0, 10) progress(15, 0, 10) progress(-5, 0, 10) progress(8, 10, 0)"), "0.5 1 0 0.2");
        assert_eq!(resolve_math("progress(5px, 0px, 20px) progress(250ms, 0s, 1s) progress(5, 10, 10) progress(15, 10, 10)"), "0.25 0.25 0 1");
        assert_eq!(resolve_math("progress(5px, 0, 10)"), "progress(5px, 0, 10)");
        // A word of another script is no constant, wherever its characters end.
        for word in ["é", "né", "ïnfinity", "infinit画", "-画", "画像"] {
            let written = format!("calc(1px * {word})");
            assert_eq!(resolve_math(&written), written);
        }
        assert_eq!(resolve_math("mod(5px, 0px)"), "0px");
        // Only functions: words that end with a function's name are not one.
        assert_eq!(resolve_math("my-sqrt(4) xsin(1)"), "my-sqrt(4) xsin(1)");
        assert_eq!(math_length("calc((100% - 10px) / 2)"), Some((-5.0, 50.0)));
        assert_eq!(math_length("calc(2 * sqrt(4) * 1px + 50%)"), Some((4.0, 50.0)));
        assert_eq!(math_length("calc(3)"), None);
    }

    /// A min(), max() or clamp() of a percentage and lengths, and what is made from one, is what CSS math makes of it
    /// whatever its percentage is of.
    #[test]
    fn math_of_a_length_and_a_percentage_is_kept_exactly() {
        type Of = fn(f64) -> f64;
        let cases: [(&str, Of); 21] = [
            ("min(100%, 500px)", |w| w.min(500.0)),
            ("min(500px, 100%)", |w| w.min(500.0)),
            ("max(10% + 8px, 90px)", |w| (w * 0.1 + 8.0).max(90.0)),
            ("clamp(16px, 5%, 48px)", |w| (w * 0.05).min(48.0).max(16.0)),
            ("clamp(60px, 5%, 48px)", |_| 60.0),
            ("clamp(5%, 40px, 100px)", |w| 40.0f64.max(w * 0.05)),
            ("max(16px, min(5%, 48px))", |w| (w * 0.05).min(48.0).max(16.0)),
            ("min(max(5%, 16px), 48px)", |w| (w * 0.05).max(16.0).min(48.0)),
            ("min(100%, 500px, 300px)", |w| w.min(300.0)),
            ("min(100px, 200px, 50%)", |w| (w * 0.5).min(100.0)),
            ("calc(min(100%, 500px) - 20px)", |w| w.min(500.0) - 20.0),
            ("calc(20px - min(100%, 500px))", |w| 20.0 - w.min(500.0)),
            ("calc(min(100%, 500px) / -2)", |w| w.min(500.0) / -2.0),
            ("calc(-1 * clamp(16px, 5%, 48px))", |w| -(w * 0.05).min(48.0).max(16.0)),
            ("calc((min(50%, 300px) + 10px) * 2)", |w| ((w * 0.5).min(300.0) + 10.0) * 2.0),
            ("calc((100% - min(500px, 400px)) / 2)", |w| (w - 400.0) / 2.0),
            ("min(50%, 50% - 10px)", |w| w * 0.5 - 10.0),
            ("max(20%, 50% + 10px, 80px)", |w| (w * 0.5 + 10.0).max(80.0)),
            ("min(min(100%, 500px), 50%)", |w| (w * 0.5).min(500.0)),
            ("max(max(5%, 20px), max(10%, 30px))", |w| (w * 0.1).max(30.0)),
            ("max(0px, 100% - 40px)", |w| (w - 40.0).max(0.0)),
        ];
        for (text, of) in cases {
            let length = calc_length(text).unwrap_or_else(|| panic!("{text}"));
            for base in [0.0, 1.0, 40.0, 100.0, 333.0, 640.0, 1000.0, 1920.0, 1e4] {
                let (kept, value) = (length.resolve(base).unwrap(), of(base));
                assert!((kept - value).abs() < 1e-9 * (1.0 + value.abs()), "{text} of {base}: {kept}, not {value} ({length:?})");
            }
        }
        for text in [
            "min(90%, 100% - 20px)",
            "min(100%, 5)",
            "max(0, 100% - 20px)",
            "min(100%, 500px) + 10%",
            "calc(min(100%, 500px) + 10%)",
            "calc(min(100%, 500px) + max(10%, 10px))",
            "clamp(10px, 5% + 4px, 40px)",
            "clamp(10px, 5%)",
            "min(max(5%, 20px), 10%)",
            "round(min(100%, 500px))",
            "calc(min(100%, 500px) * 1px)",
            "calc(1px / min(100%, 500px))",
        ] {
            assert_eq!(calc_length(text), None, "{text}");
        }
        assert_eq!(resolve_math("min(100%, 500px)"), "min(100%, 500px)");
        assert_eq!(math_length("min(100%, 500px)"), None);
        assert_eq!(length("min(100%, 500px)", false), None);
    }

    #[test]
    fn justify_takes_first_and_last_baseline() {
        assert_eq!(justify("last baseline", true), Some(UiJustify::LastBaseline));
        assert_eq!(justify("last  baseline", false), Some(UiJustify::LastBaseline));
        assert_eq!(justify("first baseline", true), Some(UiJustify::Baseline));
        assert_eq!(justify("baseline", true), Some(UiJustify::Baseline));
        assert_eq!(justify("last center", true), None);
        assert_eq!(justify("last", true), None);
        assert_eq!(justify("safe end", true), Some(UiJustify(UiJustify::End.0 | UiJustify::Safe.0)));
    }
}
