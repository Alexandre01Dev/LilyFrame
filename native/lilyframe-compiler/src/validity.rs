//! Whether the browser keeps a declaration (what `@supports` asks), ported from the C# `CssValidity.cs`.

const ALIGN: &[&str] = &[
    "normal", "stretch", "baseline", "center", "start", "end", "self-start", "self-end", "flex-start", "flex-end",
    "flow-start", "flow-end", "anchor-center", "left", "right", "space-between", "space-around", "space-evenly",
];
const BORDER_STYLES: &[&str] = &["none", "hidden", "dotted", "dashed", "solid", "double", "groove", "ridge", "inset", "outset"];
const FONT_SIZE_KEYWORDS: &[&str] =
    &["xx-small", "x-small", "small", "medium", "large", "x-large", "xx-large", "xxx-large", "smaller", "larger", "math"];

fn keywords(property: &str) -> Option<Vec<&'static str>> {
    let with = |extra: &[&'static str]| -> Vec<&'static str> { ALIGN.iter().chain(extra.iter()).copied().collect() };
    Some(match property {
        "display" => vec![
            "block", "inline", "inline-block", "flex", "inline-flex", "grid", "inline-grid", "flow-root", "none",
            "contents", "table", "inline-table", "table-row", "table-cell", "table-row-group", "table-header-group",
            "table-footer-group", "table-column", "table-column-group", "table-caption", "list-item", "ruby", "ruby-text", "math",
            "flow", "-webkit-box", "-webkit-inline-box",
        ],
        "position" => vec!["static", "relative", "absolute", "fixed", "sticky"],
        // Inherited, laid out by the core (document ABI 39): without its keywords font-kerning: none would be dropped.
        "font-kerning" => vec!["auto", "normal", "none"],
        "font-optical-sizing" | "font-synthesis-weight" | "font-synthesis-small-caps" => vec!["auto", "none"],
        "-webkit-font-smoothing" => vec!["auto", "none", "antialiased", "subpixel-antialiased"],
        "font-synthesis-style" => vec!["auto", "none", "oblique-only"],
        "image-orientation" => vec!["none", "from-image"],
        "baseline-source" => vec!["auto", "first", "last"],
        "field-sizing" => vec!["fixed", "content"],
        "backface-visibility" => vec!["visible", "hidden"],
        "transform-box" => vec!["content-box", "border-box", "fill-box", "stroke-box", "view-box"],
        "ruby-align" => vec!["start", "center", "space-between", "space-around"],
        "ruby-position" => vec!["over", "under"],
        "ruby-overhang" => vec!["auto", "none", "spaces"],
        "box-sizing" => vec!["content-box", "border-box"],
        "margin-trim" => vec!["none", "block", "inline", "block-start", "block-end", "inline-start", "inline-end"],
        "flex-direction" => vec!["row", "row-reverse", "column", "column-reverse"],
        "flex-wrap" => vec!["nowrap", "wrap", "wrap-reverse", "balance"],
        "flex-flow" => vec!["row", "row-reverse", "column", "column-reverse", "nowrap", "wrap", "wrap-reverse", "balance"],
        "direction" => vec!["ltr", "rtl"],
        "overflow" | "overflow-x" | "overflow-y" => vec!["visible", "hidden", "clip", "scroll", "auto", "overlay"],
        "justify-content" => with(&["safe", "unsafe"]),
        "align-items" => with(&["safe", "unsafe", "first", "last"]),
        "align-self" => with(&["auto", "safe", "unsafe", "first", "last"]),
        "align-content" => with(&["safe", "unsafe", "first", "last"]),
        "justify-items" => with(&["auto", "safe", "unsafe", "legacy", "first", "last", "self-start", "self-end"]),
        "justify-self" => with(&["auto", "safe", "unsafe", "first", "last", "self-start", "self-end"]),
        // Inherited, one keyword (document ABI 48). match-parent is behind a flag that is off in Edge 158
        // (css_parser_fast_paths.cc, CSSTextAlignMatchParent).
        "text-align-last" => vec!["auto", "start", "end", "left", "right", "center", "justify"],
        "text-autospace" => vec!["normal", "no-autospace"],
        "text-justify" => vec!["auto", "none", "inter-word", "inter-character", "distribute"],
        "text-align" => vec![
            "start", "end", "left", "right", "center", "justify", "match-parent", "justify-all", "-webkit-left",
            "-webkit-right", "-webkit-center", "-webkit-match-parent",
        ],
        "writing-mode" => vec!["horizontal-tb", "vertical-rl", "vertical-lr", "sideways-rl", "sideways-lr", "lr", "lr-tb", "rl", "rl-tb", "tb", "tb-rl"],
        "float" => vec!["left", "right", "none", "inline-start", "inline-end"],
        "clear" => vec!["left", "right", "both", "none", "inline-start", "inline-end"],
        "border-style" | "border-left-style" | "border-top-style" | "border-right-style" | "border-bottom-style"
        | "border-inline-start-style" | "border-inline-end-style" | "border-block-start-style" | "border-block-end-style" => {
            BORDER_STYLES.to_vec()
        }
        "font-style" => vec!["normal", "italic", "oblique"],
        "table-layout" => vec!["auto", "fixed"],
        "border-collapse" => vec!["separate", "collapse"],
        "caption-side" => vec!["top", "bottom", "block-start", "block-end"],
        _ => return None,
    })
}

const LENGTH_PROPERTIES: &[&str] = &[
    "width", "height", "min-width", "min-height", "max-width", "max-height", "flex-basis", "gap", "row-gap",
    "column-gap", "margin", "margin-left", "margin-top", "margin-right", "margin-bottom", "margin-inline-start",
    "margin-inline-end", "margin-block-start", "margin-block-end", "padding", "padding-left", "padding-top",
    "padding-right", "padding-bottom", "inset", "left", "top", "right", "bottom", "border-width",
    "border-left-width", "border-top-width", "border-right-width", "border-bottom-width", "font-size",
    "inset-inline-start", "inset-inline-end", "inset-block-start", "inset-block-end", "margin-inline", "margin-block",
    "padding-inline", "padding-block", "padding-inline-start", "padding-inline-end", "padding-block-start",
    "padding-block-end", "inset-inline", "inset-block", "inline-size", "block-size", "min-inline-size",
    "min-block-size", "max-inline-size", "max-block-size", "border-inline-start-width", "border-inline-end-width",
    "border-block-start-width", "border-block-end-width", "grid-gap", "grid-row-gap", "grid-column-gap",
    "letter-spacing", "word-spacing", "text-indent", "border-spacing", "text-underline-offset", "text-decoration-thickness",
    // Chromium's aliases of the logical margins and paddings.
    "-webkit-margin-start", "-webkit-margin-end", "-webkit-margin-before", "-webkit-margin-after",
    "-webkit-padding-start", "-webkit-padding-end", "-webkit-padding-before", "-webkit-padding-after",
];

const NUMBER_PROPERTIES: &[&str] = &["flex-grow", "flex-shrink", "order", "line-height", "z-index", "opacity"];

const OTHER_PROPERTIES: &[&str] = &[
    "flex", "aspect-ratio", "border", "border-left", "border-top", "border-right", "border-bottom", "grid",
    "grid-template-columns", "grid-template-rows", "grid-template-areas", "grid-template", "grid-auto-columns",
    "grid-auto-rows", "grid-auto-flow", "grid-row", "grid-column", "grid-row-start", "grid-row-end",
    "grid-column-start", "grid-column-end", "grid-area", "place-items", "place-content", "place-self", "transform",
    "contain", "visibility", "white-space", "word-break", "overflow-wrap", "vertical-align", "font", "font-weight",
    "scrollbar-width", "scrollbar-gutter", "content-visibility", "box-shadow", "font-family",
    "font-stretch", "text-transform", "text-decoration-inset", "line-break", "hyphens", "hyphenate-limit-chars", "hyphenate-character", "text-wrap", "text-wrap-mode", "text-wrap-style", "white-space-collapse",
    "zoom", "columns", "column-count", "column-width", "container", "container-name", "container-type",
    "list-style-position", "box-decoration-break", "shape-outside", "-webkit-box-sizing", "animation",
    "animation-name", "animation-duration", "animation-timing-function", "animation-delay", "animation-iteration-count",
    "animation-direction", "animation-fill-mode", "animation-play-state", "translate", "rotate", "scale", "perspective", "perspective-origin", "transform-origin", "-webkit-transform-origin", "word-wrap", "border-inline-start",
    "border-inline-end", "border-block-start", "border-block-end", "content", "unicode-bidi", "text-orientation",
    "text-combine-upright", "-webkit-text-combine",
    "-webkit-line-clamp", "clip", "quotes", "tab-size", "text-fit",
    // The flexible boxes of 2009 (`LegacyBox`).
    "-webkit-box-orient", "-webkit-box-direction", "-webkit-box-pack", "-webkit-box-align", "-webkit-box-flex", "-webkit-box-ordinal-group",
    // Size containment's sizes (document ABI 29).
    "contain-intrinsic-size", "contain-intrinsic-width", "contain-intrinsic-height", "contain-intrinsic-inline-size",
    "contain-intrinsic-block-size",
    // MathML Core §4: math-depth, math-style, math-shift (MathML boxes, document ABI 42).
    "math-depth", "math-style", "math-shift",
    // Whether a missing bold, italic or small capital is made; a variable font's axes; the size its glyphs are brought
    // to (their values: `is_valid`).
    "font-synthesis", "font-variation-settings", "font-size-adjust",
    // CSS Anchor Positioning 1 (RECORD prop ANCHOR, resolved by the host).
    "anchor-name", "position-anchor", "position-try-fallbacks", "position-try", "position-visibility",
    // CSS Scroll Snap 1 (RECORD prop SCROLL_SNAP, their values read by `compiler/snap.rs`).
    "scroll-snap-type", "scroll-snap-align", "scroll-snap-stop", "scroll-margin", "scroll-margin-left",
    "scroll-margin-top", "scroll-margin-right", "scroll-margin-bottom", "scroll-margin-inline",
    "scroll-margin-inline-start", "scroll-margin-inline-end", "scroll-margin-block", "scroll-margin-block-start",
    "scroll-margin-block-end", "scroll-padding", "scroll-padding-left", "scroll-padding-top",
    "scroll-padding-right", "scroll-padding-bottom", "scroll-padding-inline", "scroll-padding-inline-start",
    "scroll-padding-inline-end", "scroll-padding-block", "scroll-padding-block-start", "scroll-padding-block-end",
];

/// The properties whose value is colours, with how many each takes (`border-color` one to four, as a box's sides). The
/// compiler applies them with the paint ones (`apply_paint`), which judge their values themselves; `@supports` and
/// `CSS.supports` ask the colour parser those draw with (`try_color`). Out of this table they answered false for every
/// colour: `@supports (color: red)` too, and Tailwind 4's `@supports (color: color-mix(in lab, red, red))` left its
/// opaque fallback in place of the translucent colour (`bg-danger-200/10`: Claude desktop's error card, a solid red disc
/// over its red icon).
fn color_count(property: &str) -> Option<usize> {
    Some(match property {
        "color" | "background-color" | "border-left-color" | "border-top-color" | "border-right-color" | "border-bottom-color"
        | "outline-color" | "text-decoration-color" | "-webkit-text-decoration-color" | "caret-color" | "accent-color" | "column-rule-color"
        | "-webkit-text-fill-color" => 1,
        "border-color" => 4,
        _ => return None,
    })
}

/// Whether `value` (lower case, not a CSS-wide keyword) is what the colour property `property` keeps: one to `count`
/// colours as the paint path reads them; a value with a substitution in it is kept until it is computed, as a browser
/// keeps it.
fn colors_valid(property: &str, value: &str, count: usize) -> bool {
    if value.contains("var(") || value.contains("env(") || value.contains("attr(") || value.contains('(') && crate::compiler::chooses_or_calls(value) {
        return true;
    }
    let tokens = top_level_tokens(value);
    !tokens.is_empty()
        && tokens.len() <= count
        && tokens.iter().all(|t| crate::compiler::paint::try_color(t).is_some() || (matches!(property, "caret-color" | "accent-color") && t == "auto"))
}

/// Whether `property` is a line's width, style and colour in one: a border's, an outline's, a column rule's.
fn is_line(property: &str) -> bool {
    matches!(
        property,
        "border" | "border-left" | "border-top" | "border-right" | "border-bottom" | "border-inline" | "border-block" | "border-inline-start"
            | "border-inline-end" | "border-block-start" | "border-block-end" | "outline" | "column-rule"
    )
}

/// Whether `value` is one: each of the three once at most, in any order, and nothing else (`red solid 16px red`, `solid
/// -1px` are dropped whole). What a substitution or a calculation gives is judged once it is computed.
fn line_valid(property: &str, value: &str) -> bool {
    if value.contains("var(") || value.contains("env(") || value.contains("attr(") || value.contains('(') && crate::compiler::chooses_or_calls(value) {
        return true;
    }
    let outline = property == "outline";
    let (mut width, mut style, mut color) = (0, 0, 0);
    let tokens = top_level_tokens(value);
    for token in &tokens {
        let t = token.as_str();
        if matches!(t, "thin" | "medium" | "thick") || starts_with_function(t) || is_length(t) && !t.ends_with('%') && !t.starts_with('-') || is_number(t) && is_zero(t) {
            width += 1;
        } else if matches!(t, "none" | "dotted" | "dashed" | "solid" | "double" | "groove" | "ridge" | "inset" | "outset")
            || t == if outline { "auto" } else { "hidden" }
        {
            style += 1;
        } else if crate::compiler::paint::try_color(t).is_some() || outline && t == "invert" {
            color += 1;
        } else {
            return false;
        }
    }
    !tokens.is_empty() && width <= 1 && style <= 1 && color <= 1
}

/// The properties a box's size is: fit-content() and stretch() are not theirs in Edge 158.
const SIZE_PROPERTIES: &[&str] = &[
    "width", "height", "min-width", "min-height", "max-width", "max-height", "flex-basis", "inline-size", "block-size",
    "min-inline-size", "min-block-size", "max-inline-size", "max-block-size",
];

pub const WIDE_KEYWORDS: &[&str] = &["inherit", "initial", "unset", "revert", "revert-layer", "revert-rule"];

pub(crate) const LENGTH_UNITS: &[&str] = &[
    "px", "em", "rem", "%", "vw", "vh", "vmin", "vmax", "ch", "ex", "cm", "mm", "in", "pt", "pc", "q", "fr", "lh",
    "rlh", "cap", "ic", "rex", "rch", "rcap", "ric", "cqw", "cqh", "cqi", "cqb", "cqmin", "cqmax", "svh", "lvh", "dvh", "svw", "lvw", "dvw", "vi", "vb", "svi", "svb", "lvi", "lvb", "dvi", "dvb", "svmin", "svmax", "lvmin", "lvmax", "dvmin", "dvmax",
];

/// The end of `[+-]?(\d+\.?\d*|\.\d+)(e[+-]?\d+)?` from `i`, if a number starts there.
pub fn scan_number(s: &[u8], i: usize, exponent: bool) -> Option<usize> {
    let mut j = i;
    if j < s.len() && (s[j] == b'+' || s[j] == b'-') {
        j += 1;
    }
    let digits = j;
    j = digits_end(s, j);
    if j > digits {
        if j < s.len() && s[j] == b'.' {
            j = digits_end(s, j + 1);
        }
    } else {
        if j >= s.len() || s[j] != b'.' {
            return None;
        }
        let frac = j + 1;
        j = digits_end(s, frac);
        if j == frac {
            return None;
        }
    }
    if exponent && j < s.len() && s[j] == b'e' {
        j = exponent_end(s, j);
    }
    Some(j)
}

/// The end of the run of ASCII digits from `j`.
fn digits_end(s: &[u8], mut j: usize) -> usize {
    while j < s.len() && s[j].is_ascii_digit() {
        j += 1;
    }
    j
}

/// The end of an exponent from its `e` at `j` (a sign, then digits); `j` itself when no digit follows.
fn exponent_end(s: &[u8], j: usize) -> usize {
    let mut k = j + 1;
    if k < s.len() && (s[k] == b'+' || s[k] == b'-') {
        k += 1;
    }
    let e = k;
    k = digits_end(s, e);
    if k > e { k } else { j }
}

fn is_length(t: &str) -> bool {
    let b = t.as_bytes();
    if let Some(end) = scan_number(b, 0, true) {
        if LENGTH_UNITS.contains(&&t[end..]) {
            return true;
        }
    }
    t == "0" || t == "+0" || t == "-0"
}

fn is_number(t: &str) -> bool {
    scan_number(t.as_bytes(), 0, true) == Some(t.len())
}

fn starts_with_function(value: &str) -> bool {
    ["fit-content(", "var(", "env(", "minmax(", "repeat("].iter().any(|f| value.starts_with(f))
        || value.split_once('(').is_some_and(|(name, _)| crate::supported::MATH_FUNCTIONS.contains(&name))
}

/// The functions no layout of the engine resolves, whatever the property: a value calling one is dropped, as a browser
/// without them drops it, so the declaration before it (its fallback) stays and `@supports` and `CSS.supports` answer
/// false. CSS anchor positioning's (Chromium 125): `top: 10px; top: anchor(bottom)` kept `anchor(bottom)`, which
/// meant nothing, over the 10px a browser without it keeps, and `@supports (top: anchor(top))` told a page it could
/// count on it. Out of this list when the layout resolves them.
const UNRESOLVED_FUNCTIONS: &[&str] = &["anchor", "anchor-size"];

/// Whether a value calls one of `UNRESOLVED_FUNCTIONS`: a name followed by `(`, outside strings (an unquoted url
/// holds no `(`).
fn calls_unresolved(value: &str) -> bool {
    let b = value.as_bytes();
    let ident = |c: u8| c.is_ascii_alphanumeric() || c == b'-' || c == b'_';
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            quote @ (b'"' | b'\'') => i = past_string(b, i + 1, quote),
            c if ident(c) => {
                let start = i;
                while i < b.len() && ident(b[i]) {
                    i += 1;
                }
                if b.get(i) != Some(&b'(') {
                    continue;
                }
                let name = &value[start..i];
                if UNRESOLVED_FUNCTIONS.iter().any(|f| name.eq_ignore_ascii_case(f)) {
                    return true;
                }
            }
            _ => i += 1,
        }
    }
    false
}

/// The index past a string's closing `quote`, from `i` just past its opening one (escapes skipped).
pub(crate) fn past_string(b: &[u8], mut i: usize, quote: u8) -> usize {
    while i < b.len() && b[i] != quote {
        i += if b[i] == b'\\' { 2 } else { 1 };
    }
    i + 1
}

/// Whether the browser keeps `property: value`, the value lowercased as the cascade and `@supports` give it.
pub fn is_valid(property: &str, value: &str) -> bool {
    if value.is_empty() {
        return false;
    }
    if value.contains('(') && let Some(counted) = crate::compiler::siblings_counted(value) {
        return is_valid(property, &counted);
    }
    // (Most values name no anchor: the scan only for those that may.)
    // Anchor positioning's (CSS Anchor Positioning 1): its functions in the insets and sizes the host resolves.
    if matches!(property, "anchor-name" | "position-anchor" | "position-try-fallbacks" | "position-try" | "position-visibility") {
        return crate::anchor::declaration(property, value).is_some();
    }
    // (Its words apart.)
    if property == "text-indent" && let Some((length, 1..)) = crate::compiler::indent_words(value) {
        return is_valid(property, &length);
    }
    if value.contains("anchor") && calls_unresolved(value) {
        // (A shorthand of four sides: each as its own; `apply` splits it so.)
        if matches!(property, "inset" | "margin") {
            let sides = crate::values::words(value);
            let own = |at: usize| if property == "margin" { ["margin-top", "margin-right", "margin-bottom", "margin-left"][at] } else { ["top", "right", "bottom", "left"][at] };
            let side = |at: usize| sides.get(at).or_else(|| sides.get(at.wrapping_sub(2))).unwrap_or(&sides[0]);
            return (1..=4).contains(&sides.len()) && (0..4).all(|at| is_valid(own(at), side(at)));
        }
        // (The two of an axis, whichever sides those are in its element's flow.)
        if let Some(own) = [("inset-block", "top"), ("inset-inline", "left"), ("margin-block", "margin-top"), ("margin-inline", "margin-left")].iter().find(|(both, _)| *both == property) {
            let sides = crate::values::words(value);
            return (1..=2).contains(&sides.len()) && sides.iter().all(|side| is_valid(own.1, side));
        }
        return matches!(crate::anchor::declaration(property, value), Some(crate::anchor::Anchored::Rule(..) | crate::anchor::Anchored::Formula(_) | crate::anchor::Anchored::Invalid));
    }
    // Edge 158 has neither fit-content() nor stretch() on a box's size: dropped, as it drops them.
    if SIZE_PROPERTIES.contains(&property) && (value.starts_with("fit-content(") || value.starts_with("stretch(")) {
        return false;
    }
    if (property == "grid-template-columns" || property == "grid-template-rows") && !(auto_repeat_valid(value) && crate::compiler::grid::line_names_valid(value)) {
        return false;
    }
    if (property == "grid-template" || property == "grid") && value.split('/').any(|part| !auto_repeat_valid(part)) {
        return false;
    }
    if let Some(count) = color_count(property) {
        return WIDE_KEYWORDS.contains(&value) || colors_valid(property, value, count);
    }
    if is_line(property) {
        return known(property) && (WIDE_KEYWORDS.contains(&value) || line_valid(property, value));
    }
    // A CSS-wide keyword, or a value with a function in it (calc(), var(), min()…): valid when the property is.
    if WIDE_KEYWORDS.contains(&value) || starts_with_function(value) || value.contains('(') {
        return known(property);
    }
    // A variable font's axes: normal, or quoted four-letter tags each with a number.
    if property == "font-variation-settings" {
        return value == "normal" || !crate::var_instance::variation_settings(value).is_empty();
    }
    if property == "font-size-adjust" {
        return value == "none" || crate::var_instance::size_adjust(value).is_some();
    }
    if property == "font-size" && FONT_SIZE_KEYWORDS.contains(&value) {
        return true;
    }
    if property == "font-style" && let Some(angle) = value.strip_prefix("oblique ") {
        return crate::registered::angle(angle.trim()).is_some_and(|degrees| degrees.abs() <= 90.0);
    }
    if property == "white-space" {
        return white_space(value).is_some();
    }
    if let Some(valid) = alignment_valid(property, value) {
        return valid;
    }
    match property {
        "flex-wrap" => return crate::values::flex_wrap(value).is_some(),
        "flex-flow" => return crate::values::flex_flow(value).is_some(),
        _ => {}
    }
    let tokens: Vec<&str> = value.split(' ').filter(|t| !t.is_empty()).collect();
    if property == "text-align-last" && tokens.len() != 1 {
        return false;
    }
    // A number of spaces, or a length: one, not negative.
    if property == "text-fit" {
        // `[none | grow | shrink] [consistent | per-line | per-line-all]? <percentage [0,∞]>?` (Chromium 152).
        let parts = crate::values::length_parts(value);
        let share = |part: &str| {
            let percent = part.strip_suffix('%').and_then(|share| share.parse::<f64>().ok());
            percent.map_or_else(|| crate::values::pixels_and_percent(part).is_some_and(|(px, _)| px == 0.0), |percent| percent >= 0.0)
        };
        let rest = match parts.as_slice() {
            ["none" | "grow" | "shrink", "consistent" | "per-line" | "per-line-all", rest @ ..] => rest,
            ["none" | "grow" | "shrink", rest @ ..] => rest,
            _ => return false,
        };
        return rest.is_empty() || rest.len() == 1 && share(rest[0]);
    }
    if property == "tab-size" {
        return tokens.len() == 1 && (tokens[0].parse::<f64>().is_ok_and(|n| n >= 0.0) || lengths_valid("padding-left", &tokens) && !tokens[0].ends_with('%'));
    }
    if property == "hyphenate-character" {
        return crate::hyphenate::character(value).is_some();
    }
    if property == "hyphenate-limit-chars" {
        return crate::hyphenate::limits(value).is_some();
    }
    // none, or what may be made, each named once.
    if property == "font-synthesis" {
        return tokens == ["none"]
            || tokens.iter().enumerate().all(|(i, t)| matches!(*t, "weight" | "style" | "small-caps" | "position") && !tokens[..i].contains(t));
    }
    if let Some(keywords) = keywords(property) {
        return tokens.iter().all(|t| keywords.contains(t));
    }
    if LENGTH_PROPERTIES.contains(&property) {
        return lengths_valid(property, &tokens);
    }
    if NUMBER_PROPERTIES.contains(&property) {
        return number_valid(property, &tokens);
    }
    OTHER_PROPERTIES.contains(&property)
}

/// white-space's value as its one keyword: one of CSS 2's, or CSS Text 4's shorthand of white-space-collapse and
/// text-wrap-mode, in any order. None for what a browser drops: `white-space: -moz-pre-wrap !important` after
/// `white-space: pre-wrap` was kept and laid out as normal, python.org's code on one wrapped line.
pub fn white_space(value: &str) -> Option<&'static str> {
    const KEYWORDS: &[&str] = &["normal", "nowrap", "pre", "pre-wrap", "pre-line", "break-spaces"];
    if let Some(keyword) = KEYWORDS.iter().find(|k| **k == value) {
        return Some(keyword);
    }
    let (mut collapse, mut wrap) = (None, None);
    for token in value.split_whitespace() {
        let (part, value) = match token {
            "collapse" | "preserve" | "preserve-breaks" | "break-spaces" => (&mut collapse, token),
            "wrap" | "nowrap" => (&mut wrap, token),
            _ => return None,
        };
        if part.replace(value).is_some() {
            return None;
        }
    }
    if collapse.is_none() && wrap.is_none() {
        return None;
    }
    Some(white_space_of(collapse.unwrap_or("collapse"), wrap == Some("nowrap")))
}

/// The keyword of `white-space` that says a `white-space-collapse` and whether lines do not wrap (`text-wrap-mode`).
pub fn white_space_of(collapse: &str, unwrapped: bool) -> &'static str {
    match (collapse, unwrapped) {
        // (Where no line wraps, the spaces `break-spaces` keeps are laid out as `pre`'s.)
        ("preserve" | "break-spaces", true) => "pre",
        ("preserve", false) => "pre-wrap",
        // (Breaks kept without wrapping has no keyword of CSS 2: its breaks count for more.)
        ("preserve-breaks", _) => "pre-line",
        ("break-spaces", false) => "break-spaces",
        (_, true) => "nowrap",
        _ => "normal",
    }
}

/// The `white-space-collapse` of a `white-space` keyword, and whether its lines do not wrap.
pub fn white_space_parts(keyword: &str) -> (&'static str, bool) {
    match keyword {
        "nowrap" => ("collapse", true),
        "pre" => ("preserve", true),
        "pre-wrap" => ("preserve", false),
        "pre-line" => ("preserve-breaks", false),
        "break-spaces" => ("break-spaces", false),
        _ => ("collapse", false),
    }
}

/// A length property's value (`tokens`): one to four lengths it allows, or its keywords.
fn lengths_valid(property: &str, tokens: &[&str]) -> bool {
    tokens.len() <= 4
        && tokens.iter().all(|t| {
            (is_length(t) && allowed(property, t))
                || matches!(
                    *t,
                    "auto" | "none" | "max-content" | "min-content" | "fit-content" | "stretch" | "normal"
                        | "-webkit-fill-available" | "-webkit-fit-content" | "-webkit-min-content" | "-webkit-max-content"
                        | "thin" | "medium" | "thick" | "content"
                )
                || (property == "text-decoration-thickness" && *t == "from-font")
        })
}

/// A number property's value (`tokens`): one number, not negative unless an order or a z-index; a line height's may be
/// normal or a length, a z-index auto.
fn number_valid(property: &str, tokens: &[&str]) -> bool {
    tokens.len() == 1
        // A negative zero is zero (line-height: -0, -0px, -0em are valid in Edge 158, as lengths' are).
        && (!tokens[0].starts_with('-') || is_zero(tokens[0]) || property == "order" || property == "z-index")
        && (is_number(tokens[0])
            || (property == "line-height" && (tokens[0] == "normal" || is_length(tokens[0])))
            || (property == "z-index" && tokens[0] == "auto"))
}

/// A negative length only where CSS takes one; a negative zero is zero.
fn allowed(property: &str, length: &str) -> bool {
    (!length.starts_with('-')
        || is_zero(length)
        || property.starts_with("margin")
        || property.starts_with("-webkit-margin")
        || property.starts_with("inset")
        || matches!(property, "left" | "top" | "right" | "bottom" | "letter-spacing" | "word-spacing" | "text-indent" | "text-underline-offset"))
        && (!length.ends_with('%') || !property.starts_with("border"))
}

/// A math function resolved to a negative length where CSS takes none, clamped to zero: a calc(), min(), max() or
/// clamp() is clamped to the range its property allows (CSS Values 4 §10.12, "Range Checking"), where a negative
/// length written as such drops the declaration (`is_valid`). Each of the value's lengths (`padding: 0 calc(…)` has
/// two); None when none is clamped. The core refuses a negative padding, size or gap, and the whole document with it:
/// the scalpel's title bar, `calc(env(titlebar-area-x, 6px) - 6px)`, on Windows where the area starts at 0, had the
/// window's first batch refused.
pub fn clamp_resolved_math(property: &str, value: &str) -> Option<String> {
    if !LENGTH_PROPERTIES.contains(&property) {
        return None;
    }
    let parts = crate::values::length_parts(value);
    let clamp = |t: &str| is_length(t) && t.starts_with('-') && !allowed(property, t);
    if !parts.iter().any(|t| clamp(t)) {
        return None;
    }
    Some(parts.iter().map(|t| if clamp(t) { if t.ends_with('%') { "0%" } else { "0px" } } else { *t }).collect::<Vec<_>>().join(" "))
}

fn is_zero(length: &str) -> bool {
    let end = length.bytes().position(|c| !(c.is_ascii_digit() || c == b'+' || c == b'-' || c == b'.')).unwrap_or(length.len());
    crate::number::parse_double(&length[..end]) == Some(0.0)
}

/// An alignment's values, one or two, each a keyword, `safe` or `unsafe` and a keyword, or `first` or `last` and
/// `baseline` (CSS Box Alignment 3; what the place-* shorthands take apart). None for anything else.
pub fn alignment_groups(value: &str) -> Option<Vec<String>> {
    let mut groups = Vec::new();
    let mut words = value.split_whitespace();
    while let Some(word) = words.next() {
        groups.push(match word {
            "safe" | "unsafe" | "first" | "last" => format!("{word} {}", words.next()?),
            _ => word.to_string(),
        });
    }
    (1..=2).contains(&groups.len()).then_some(groups)
}

/// The self and content alignment properties as Blink 158 parses them (css_parsing_utils.cc:
/// ConsumeSelfPositionOverflowPosition, ConsumeContentDistributionOverflowPosition; longhands_custom.cc: AlignItems,
/// AlignSelf, AlignContent, JustifyContent; shorthands_custom.cc: PlaceContent, PlaceItems, PlaceSelf): `safe` and
/// `unsafe` only before a position, align-content's baseline only first, no baseline on justify-content, left and right
/// on justify-content only. None for the other properties.
fn alignment_valid(property: &str, value: &str) -> Option<bool> {
    let groups = || alignment_groups(value);
    let justify_words = |group: &str, own: bool| {
        let keywords = keywords(if own { "justify-self" } else { "justify-items" }).unwrap_or_default();
        group.split_whitespace().all(|w| keywords.contains(&w))
    };
    Some(match property {
        "align-items" => self_alignment(value, false),
        "align-self" => self_alignment(value, true),
        "align-content" => content_alignment(value, false),
        "justify-content" => content_alignment(value, true),
        "place-content" => groups().is_some_and(|g| {
            content_alignment(&g[0], false)
                && match g.len() {
                    1 => g[0] == "baseline" || g[0] == "first baseline" || content_alignment(&g[0], true),
                    _ => content_alignment(&g[1], true),
                }
        }),
        "place-items" => groups().is_some_and(|g| self_alignment(&g[0], false) && justify_words(&g[g.len() - 1], false)),
        "place-self" => groups().is_some_and(|g| self_alignment(&g[0], true) && justify_words(&g[g.len() - 1], true)),
        _ => return None,
    })
}

const SELF_POSITIONS: &[&str] =
    &["start", "end", "center", "self-start", "self-end", "flex-start", "flex-end", "flow-start", "flow-end", "anchor-center"];
const CONTENT_POSITIONS: &[&str] = &["start", "end", "center", "flex-start", "flex-end", "flow-start", "flow-end"];
const DISTRIBUTIONS: &[&str] = &["space-between", "space-around", "space-evenly", "stretch"];

/// One of `positions` or `extra`, after an overflow position (safe, unsafe) or not.
fn positioned(value: &str, positions: &[&str], extra: &[&str]) -> bool {
    let words: Vec<&str> = value.split_whitespace().collect();
    match words[..] {
        [position] => positions.contains(&position) || extra.contains(&position),
        ["safe" | "unsafe", position] => positions.contains(&position) || extra.contains(&position),
        _ => false,
    }
}

/// An align-items value (`auto`: an align-self one).
fn self_alignment(value: &str, auto: bool) -> bool {
    matches!(value, "normal" | "stretch" | "baseline" | "first baseline" | "last baseline")
        || (auto && value == "auto")
        || positioned(value, SELF_POSITIONS, &[])
}

/// An align-content value (`justify`: a justify-content one).
fn content_alignment(value: &str, justify: bool) -> bool {
    value == "normal"
        || (!justify && (value == "baseline" || value == "first baseline"))
        || DISTRIBUTIONS.contains(&value)
        || positioned(value, CONTENT_POSITIONS, if justify { &["left", "right"] } else { &[] })
}

/// Whether `is_valid` judges the values of a property other than a colour's (which `supported` reads itself, those the
/// cascade resolves before it paints them being no colour here).
pub(crate) fn judges(property: &str) -> bool {
    color_count(property).is_none() && known(property)
}

fn known(property: &str) -> bool {
    keywords(property).is_some()
        || LENGTH_PROPERTIES.contains(&property)
        || NUMBER_PROPERTIES.contains(&property)
        || OTHER_PROPERTIES.contains(&property)
}

/// A track list with an auto-repeat has only that one and only fixed sizes, in it and beside it (CSS Grid 2 §7.2.3);
/// a list without an auto-repeat is not judged here.
pub fn auto_repeat_valid(value: &str) -> bool {
    if !value.contains("auto-fill") && !value.contains("auto-fit") {
        return true;
    }
    let mut autos = 0;
    for token in top_level_tokens(value) {
        if token.starts_with('[') || token == "subgrid" {
            continue;
        }
        if token.starts_with("repeat(") && token.ends_with(')') {
            match fixed_repeat(&token[7..token.len() - 1]) {
                Some(auto) => autos += usize::from(auto),
                None => return false,
            }
            continue;
        }
        if !fixed_size(&token) {
            return false;
        }
    }
    autos <= 1
}

/// A repeat()'s argument (`inner`) whose tracks are all of fixed sizes: whether its count is an auto-repeat; None when
/// it has no comma or a track is not fixed.
fn fixed_repeat(inner: &str) -> Option<bool> {
    let comma = top_level_comma(inner)?;
    let count = inner[..comma].trim();
    let auto = count == "auto-fill" || count == "auto-fit";
    for track in top_level_tokens(&inner[comma + 1..]) {
        if !track.starts_with('[') && !fixed_size(&track) {
            return None;
        }
    }
    Some(auto)
}

fn fixed_breadth(t: &str) -> bool {
    (is_length(t) && !t.starts_with('-') && !t.ends_with("fr"))
        || t.starts_with("calc(")
        || t.starts_with("min(")
        || t.starts_with("max(")
        || t.starts_with("clamp(")
}

fn inflexible(t: &str) -> bool {
    fixed_breadth(t) || matches!(t, "min-content" | "max-content" | "auto")
}

fn track_breadth(t: &str) -> bool {
    inflexible(t) || (t.ends_with("fr") && is_number(&t[..t.len() - 2]) && !t.starts_with('-'))
}

fn fixed_size(t: &str) -> bool {
    if fixed_breadth(t) {
        return true;
    }
    if !t.starts_with("minmax(") || !t.ends_with(')') {
        return false;
    }
    let inner = &t[7..t.len() - 1];
    let Some(comma) = top_level_comma(inner) else { return false };
    let (min, max) = (inner[..comma].trim(), inner[comma + 1..].trim());
    (fixed_breadth(min) && track_breadth(max)) || (inflexible(min) && fixed_breadth(max))
}

/// The value's tokens split at white space outside parentheses and brackets.
fn top_level_tokens(value: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut depth = 0i32;
    let mut start: Option<usize> = None;
    for (i, c) in value.char_indices().chain(std::iter::once((value.len(), ' '))) {
        if c == '(' || c == '[' {
            depth += 1;
        } else if c == ')' || c == ']' {
            depth -= 1;
        }
        if c.is_whitespace() && depth == 0 {
            if let Some(s) = start.take() {
                tokens.push(value[s..i].to_string());
            }
        } else if start.is_none() {
            start = Some(i);
        }
    }
    tokens
}

fn top_level_comma(value: &str) -> Option<usize> {
    let mut depth = 0i32;
    for (i, c) in value.char_indices() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            ',' if depth == 0 => return Some(i),
            _ => {}
        }
    }
    None
}
