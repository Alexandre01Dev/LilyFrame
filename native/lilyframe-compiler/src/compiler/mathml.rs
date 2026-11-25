//! MathML Core (document ABI 42), ported from the C# `HtmlCssCompiler.MathML.cs`: a `math` element and its MathML
//! descendants become MathML boxes (display: math) whose layout the core runs, each with its kind and its distances
//! in points, resolved here from the font's OpenType MATH table (`math_font`), `math-style`, `math-shift`,
//! `math-depth` and the operator dictionary (`math_operators`, an embellished operator's spacing its margins). A
//! fraction's bar and a radical's overbar are boxes of their own (painted by their background), a radical's sign a
//! token: the hosts draw nothing new.

use super::{CompiledElement, Compilation};
use crate::computed::Computed;
use crate::css_parser::Declaration;
use crate::html::{Dom, ElementId};
use crate::math_font::{MathConstant as M, MathFont};
use crate::math_operators::{self as ops, OperatorForm};
use crate::node::{Node, NodeId};
use crate::ui::{math_flags as F, UiDisplay, UiEdgeLengths, UiLength, UiLengthUnit, UiMath, UiMathKind, UiStyle};
use std::collections::HashSet;
use std::sync::Arc;

/// MathML Core's elements below `math` (but the tables'), as the HTML parser puts them in its namespace.
pub(crate) const MATH_TAGS: &[&str] = &[
    "mrow", "mi", "mn", "mo", "mtext", "ms", "mspace", "mfrac", "msqrt", "mroot", "msub", "msup", "msubsup", "munder", "mover",
    "munderover", "mmultiscripts", "mprescripts", "none", "mstyle", "merror", "mpadded", "mphantom", "semantics", "maction",
    "annotation", "annotation-xml",
];

/// What a MathML element built (the C# `mathBuilt`'s node and computed values): its node, what its computed values
/// give its parent (its font size and math font), and its node's display and layout as they were left, so a parent
/// built later reads them as the C# reads them through the node.
#[derive(Clone)]
pub(crate) struct MathBuilt {
    pub node: NodeId,
    pub font_size: f64,
    pub font: Option<Arc<MathFont>>,
    pub display: UiDisplay,
    pub math: Option<UiMath>,
}

fn is_token(tag: &str) -> bool {
    matches!(tag, "mi" | "mn" | "mo" | "mtext" | "ms" | "annotation")
}

/// An `mtable` (an inline table in a MathML box, whose middle is on the math axis).
pub(crate) fn is_math_table(tag: &str, display: UiDisplay) -> bool {
    tag == "mtable" && (display == UiDisplay::InlineTable || display == UiDisplay::Table)
}

/// The text of an element's descendants, in order.
fn text_content(dom: &Dom, element: ElementId) -> String {
    // From a stack, in order (a tree scripts made may be deeper than any stack).
    let mut text = String::new();
    let mut stack: Vec<ElementId> = dom[element].children.iter().rev().copied().collect();
    while let Some(e) = stack.pop() {
        if dom[e].is_text() {
            text.push_str(dom[e].text.as_deref().unwrap_or(""));
        } else {
            stack.extend(dom[e].children.iter().rev());
        }
    }
    text
}

/// `Regex.Replace(text, "[ \t\n\r\f]+", " ")`.
fn collapse(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_space = false;
    for ch in text.chars() {
        if matches!(ch, ' ' | '\t' | '\n' | '\r' | '\u{c}') {
            if !in_space {
                out.push(' ');
            }
            in_space = true;
        } else {
            out.push(ch);
            in_space = false;
        }
    }
    out
}

/// .NET's Math.Max on doubles (NaN and signed zeros as .NET has them).
fn net_max(a: f64, b: f64) -> f64 {
    if a > b || a.is_nan() {
        return a;
    }
    if a == b { if a.is_sign_negative() { b } else { a } } else { b }
}

/// .NET's Math.Min on doubles.
fn net_min(a: f64, b: f64) -> f64 {
    if a < b || a.is_nan() {
        return a;
    }
    if a == b { if a.is_sign_negative() { a } else { b } } else { b }
}

/// LINQ's `DefaultIfEmpty(0).Max()` on doubles: 0 for none; NaN ordered below every other value; the first of equals.
fn linq_max(values: impl IntoIterator<Item = f64>) -> f64 {
    let mut it = values.into_iter();
    let Some(mut value) = it.next() else { return 0.0 };
    while value.is_nan() {
        match it.next() {
            Some(v) => value = v,
            None => return value,
        }
    }
    for x in it {
        if x > value {
            value = x;
        }
    }
    value
}

/// `int.TryParse(value, NumberStyles.AllowLeadingSign)`: a sign and digits, nothing else.
fn signed_int(value: &str) -> Option<i32> {
    let digits = value.strip_prefix(['+', '-']).unwrap_or(value);
    if digits.is_empty() || !digits.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    value.parse::<i32>().ok()
}

/// `string.Equals(word, OrdinalIgnoreCase)` for an attribute, trimmed.
fn attribute_is(dom: &Dom, element: ElementId, name: &str, word: &str) -> bool {
    dom[element].attr(name).is_some_and(|v| super::upper_invariant(v.trim()) == super::upper_invariant(word))
}

/// MathML's attributes as the declarations they map to (MathML Core §2.1.3, below the page's styles): `displaystyle`
/// (math-style), `scriptlevel` (math-depth), `mathcolor`, `mathbackground`, `mathsize`, and an `mi`'s
/// `mathvariant="normal"` (text-transform: none).
pub(crate) fn math_hints(dom: &Dom, element: ElementId) -> Vec<Declaration> {
    let e = &dom[element];
    let tag = e.tag.as_str();
    let mut hints = Vec::new();
    let mut add = |property: &str, value: String| hints.push(Declaration { property: property.to_string(), value, important: false });
    let attribute = |name: &str| e.attr(name).map(|v| v.trim().to_string());
    if let Some(style) = attribute("displaystyle")
        && matches!(super::lower_invariant(&style).as_str(), "true" | "false")
        && matches!(tag, "mstyle" | "mtable" | "math")
    {
        add("math-style", if super::upper_invariant(&style) == "TRUE" { "normal" } else { "compact" }.to_string());
    }
    if let Some(level) = attribute("scriptlevel").filter(|l| !l.is_empty())
        && tag == "mstyle"
    {
        let relative = level.starts_with(['+', '-']);
        if let Some(value) = signed_int(&level) {
            add("math-depth", if relative { format!("add({value})") } else { value.to_string() });
        }
    }
    if let Some(color) = attribute("mathcolor").filter(|v| !v.is_empty()) {
        add("color", color);
    }
    if let Some(background) = attribute("mathbackground").filter(|v| !v.is_empty()) {
        add("background-color", background);
    }
    if let Some(size) = attribute("mathsize").filter(|v| !v.is_empty()) {
        add("font-size", size);
    }
    if tag == "mi" && attribute("mathvariant").is_some_and(|v| super::upper_invariant(&v) == "NORMAL") {
        add("text-transform", "none".to_string());
    }
    hints
}

/// `font-size: math`'s scale (MathML Core §4.5): from the parent's math-depth to the element's, the font's script and
/// script-script percentages for the first two levels down (0.71 for the others, and without a MATH table), inverted
/// going up.
pub(crate) fn math_scale(font: Option<&MathFont>, from: i32, to: i32) -> f64 {
    if from == to {
        return 1.0;
    }
    let invert = to < from;
    let (a, b) = if invert { (to, from) } else { (from, to) };
    let mut scale = 1.0;
    let mut steps = b - a;
    if let Some(font) = font {
        let mut script = font.get(M::ScriptPercentScaleDown) as f64 / 100.0;
        let mut script_script = font.get(M::ScriptScriptPercentScaleDown) as f64 / 100.0;
        if script <= 0.0 {
            script = 0.71;
        }
        if script_script <= 0.0 {
            script_script = 0.5041;
        }
        if a <= 0 && b >= 2 {
            scale *= script_script;
            steps -= 2;
        } else if a == 1 {
            scale *= script_script / script;
            steps -= 1;
        } else if b == 1 {
            scale *= script;
            steps -= 1;
        }
    }
    scale *= 0.71f64.powf(steps as f64);
    if invert { 1.0 / scale } else { scale }
}

/// `math-depth` (MathML Core §4.4): `auto-add` (one more when the parent is compact), `add(n)`, an integer.
pub(crate) fn math_depth_of(value: &str, parent: &Computed, c: &mut Computed) -> bool {
    if value == "auto-add" {
        c.math_depth = parent.math_depth.wrapping_add(if parent.math_compact { 1 } else { 0 });
        return true;
    }
    if value.starts_with("add(")
        && value.ends_with(')')
        && let Some(added) = signed_int(value[4..value.len() - 1].trim())
    {
        c.math_depth = parent.math_depth.wrapping_add(added);
        return true;
    }
    if let Some(depth) = signed_int(value) {
        c.math_depth = depth;
        return true;
    }
    false
}

/// A MathML length attribute (MathML Core §2.1.5: a CSS length, no percentage) in points; None if not one. A
/// percentage of `hundred` with `percent_of`.
fn math_length(value: Option<&str>, font_size: f64, percent_of: bool, hundred: f64) -> Option<f64> {
    let value = super::lower_invariant(value?.trim());
    if value.is_empty() || value.starts_with('+') {
        return None;
    }
    if percent_of
        && let Some(number) = value.strip_suffix('%')
        && let Some(percent) = crate::number::parse_double(number)
    {
        return Some(hundred * percent / 100.0);
    }
    // ^(-?(?:\d+\.?\d*|\.\d+))([a-z]*)$
    let b = value.as_bytes();
    let mut i = usize::from(b.first() == Some(&b'-'));
    let start = i;
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    if i > start {
        if i < b.len() && b[i] == b'.' {
            i += 1;
            while i < b.len() && b[i].is_ascii_digit() {
                i += 1;
            }
        }
    } else {
        if i >= b.len() || b[i] != b'.' {
            return None;
        }
        i += 1;
        let fraction = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        if i == fraction {
            return None;
        }
    }
    let unit = &value[i..];
    if !unit.bytes().all(|c| c.is_ascii_lowercase()) {
        return None;
    }
    let number = crate::number::parse_double(&value[..i])?;
    match unit {
        "" => (number == 0.0).then_some(0.0),
        "px" => Some(number),
        "em" => Some(number * font_size),
        "ex" => Some(number * font_size / 2.0),
        "pt" => Some(number * 4.0 / 3.0),
        "pc" => Some(number * 16.0),
        "in" => Some(number * 96.0),
        "cm" => Some(number * 96.0 / 2.54),
        "mm" => Some(number * 96.0 / 25.4),
        "rem" => Some(number * 16.0),
        _ => None,
    }
}

/// An operator dictionary's space, `eighteenths` of an em, as Blink resolves it: on the font size rounded to whole
/// pixels (ComputedStyle::FontSize, 14 for 14.4px), truncated to a 64th of a pixel (LayoutUnit): measured in Edge 158,
/// 5/18 em is 3.875 at 14.4px, 4.4375 at 16px, 5 at 18px; an mspace's em is not rounded.
fn dictionary_space(eighteenths: i32, font_size: f64) -> f64 {
    let em = (font_size + 0.5) as i64;
    ((em * eighteenths as i64 * 64) as f64 / 18.0).floor() / 64.0
}

/// MathML Core §4.2's math-auto: a single Latin or Greek letter (and a few symbols) in its italic form.
pub fn math_italic(c: u32) -> u32 {
    match c {
        0x41..=0x5A => c + 0x1D3F3,
        0x68 => 0x210E,
        0x61..=0x7A => c + 0x1D3ED,
        0x131 => 0x1D6A4,
        0x237 => 0x1D6A5,
        0x391..=0x3A1 => c + 0x1D351,
        0x3F4 => 0x1D6F3,
        0x3A3..=0x3A9 => c + 0x1D351,
        0x2207 => 0x1D6FB,
        0x3B1..=0x3C9 => c + 0x1D34B,
        0x2202 => 0x1D715,
        0x3F5 => 0x1D716,
        0x3D1 => 0x1D717,
        0x3F0 => 0x1D718,
        0x3D5 => 0x1D719,
        0x3F1 => 0x1D71A,
        0x3D6 => 0x1D71B,
        _ => c,
    }
}

/// A character of a code point (a glyph code point's too).
fn char_of(c: u32) -> String {
    char::from_u32(c).map(String::from).unwrap_or_default()
}

/// A stretchy glyph at a block size (MathML Core §5.3): the smallest of its variants that reaches it (the largest
/// without one), its text the character, or the variant's glyph code point (U+100000 + glyph: the engine draws the
/// glyph, the hosts measure it); its box its ink, centred on the math axis when it is symmetric (the glyph raised by
/// the token's sixth parameter). Whether a variant other than the character's own glyph was taken.
fn stretch(font: &MathFont, k: f64, codepoint: u32, target: f64, center: bool, axis: f64, kind: UiMathKind) -> (String, UiMath, bool) {
    let own = font.glyph(codepoint);
    let mut glyph = own;
    for (variant, size) in font.construction(own, false).0 {
        glyph = variant;
        if size as f64 * k >= target {
            break;
        }
    }
    let text = char_of(if glyph == own { codepoint } else { 0x100000 + glyph });
    let (y_min, y_max) = font.bounds(glyph).map_or((0, 0), |b| (b.y_min, b.y_max));
    let (mut ascent, mut descent, mut raise) = (y_max as f64 * k, (-(y_min as i32)) as f64 * k, 0.0);
    if center {
        let half = (ascent + descent) / 2.0;
        raise = half + axis - ascent;
        (ascent, descent) = (half + axis, half - axis);
    }
    let (mut flags, mut top) = (F::NONE, 0.0f32);
    if let Some(attachment) = font.top_accent_attachment(glyph) {
        (top, flags) = ((attachment as f64 * k) as f32, F::TOP_ACCENT);
    }
    let italic = (font.italic_correction(glyph).unwrap_or(0) as i32 as f64 * k) as f32;
    (text, UiMath::new(kind, flags, &[ascent as f32, descent as f32, italic, top, 0.0, raise as f32]), glyph != own)
}

/// A token's box: its text's ink (the font's glyph boxes), a single glyph's italic correction and top accent.
fn token_math(text: &str, c: &Computed, font: Option<&MathFont>, k: f64, kind: UiMathKind) -> UiMath {
    if text.is_empty() {
        return UiMath::new(kind, F::NONE, &[]);
    }
    let Some(font) = font else {
        return UiMath::new(kind, F::NONE, &[(c.font_size * 0.8) as f32, (c.font_size * 0.2) as f32]);
    };
    let (mut ascent, mut descent) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    let (mut glyphs, mut last) = (0, 0u32);
    for ch in text.chars() {
        let glyph = font.glyph(ch as u32);
        (glyphs, last) = (glyphs + 1, glyph);
        if glyph != 0
            && let Some(b) = font.bounds(glyph)
        {
            ascent = net_max(ascent, b.y_max as f64 * k);
            descent = net_max(descent, (-(b.y_min as i32)) as f64 * k);
        }
    }
    if ascent == f64::NEG_INFINITY {
        (ascent, descent) = (0.0, 0.0);
    }
    let (mut flags, mut italic, mut top) = (F::NONE, 0.0f32, 0.0f32);
    if glyphs == 1 && last != 0 {
        italic = (font.italic_correction(last).unwrap_or(0) as i32 as f64 * k) as f32;
        if let Some(attachment) = font.top_accent_attachment(last) {
            (top, flags) = ((attachment as f64 * k) as f32, F::TOP_ACCENT);
        }
    }
    UiMath::new(kind, flags, &[ascent as f32, descent as f32, italic, top])
}

impl Compilation {
    /// The MATH table of the face a computed style's text is in (None without one).
    pub(crate) fn math_font_of(&self, c: &Computed) -> Option<Arc<MathFont>> {
        let font = self.options.math_font.as_ref()?;
        font(&self.face_of(c))
    }

    /// `font-size: math`'s scale between the parent's math-depth and the element's, in the parent's math font.
    pub(crate) fn math_scale_between(&self, parent: &Computed, c: &Computed) -> f64 {
        math_scale(self.math_font_of(parent).as_deref(), parent.math_depth, c.math_depth)
    }

    /// The vertical extent a MathML element's box takes, (0, 0) for one not built as a MathML box.
    fn metrics_of_element(&self, element: ElementId) -> (f64, f64) {
        self.math_metrics.get(&element).copied().unwrap_or((0.0, 0.0))
    }

    /// Gives a built element's node its layout (its node when it is this pass's), and what its parent reads of it.
    fn set_math(&mut self, element: ElementId, node: Option<NodeId>, math: UiMath) {
        if let Some(node) = node {
            self.tree[node].math = Some(Box::new(math));
        }
        if let Some(built) = self.math_built.get_mut(&element) {
            built.math = Some(math);
        }
    }

    /// A MathML box's children and its MathML layout: a token's text (math-auto applied), a container's children (an
    /// embellished operator spaced by its margins), the generated bars and sign, its kind and distances.
    pub(super) fn build_math(&mut self, element: ElementId, c: &Computed, node: NodeId, elements: &mut Vec<CompiledElement>, sink: &mut HashSet<String>) -> NodeId {
        // Its own work before and after its children out of this frame (as Compilation::build): a page nested deep keeps
        // a small frame a level.
        let Some((kids, font)) = self.math_open(element, c, node) else { return node };
        // Past the depth `build` goes to, no children (as Compilation::build).
        let kids = if self.build_depth >= super::build::MAX_BUILD_DEPTH {
            self.unsupported.insert(super::build::TOO_DEEP.to_string());
            Vec::new()
        } else {
            kids
        };
        self.build_depth += 1;
        let built: Vec<NodeId> = kids.iter().map(|&child| self.build(child, c, false, false, elements)).collect();
        self.build_depth -= 1;
        self.math_close(element, c, node, kids, built, font, sink)
    }

    /// A MathML box before its children (see `build_math`): a token done (None), else a container's element children and its font.
    #[inline(never)]
    fn math_open(&mut self, element: ElementId, c: &Computed, node: NodeId) -> Option<(Vec<ElementId>, Option<Arc<MathFont>>)> {
        let tag = self.dom[element].tag.clone();
        let font = self.math_font_of(c);
        let display = self.tree[node].style.display;
        self.math_built.insert(element, MathBuilt { node, font_size: c.font_size, font: font.clone(), display, math: None });
        let k = font.as_ref().map_or(0.0, |f| c.font_size / f.units_per_em as f64);
        let p = |constant: M| -> f32 { font.as_ref().map_or(0.0, |f| (f.get(constant) as f64 * k) as f32) };
        // A token: its text, white space collapsed and trimmed, a single letter of an mi in its italic form.
        if is_token(&tag) || !MATH_TAGS.contains(&tag.as_str()) && tag != "math" && tag != "mtable" {
            // CSS white space collapsed and trimmed (a no-break space is text); the invisible operators (function
            // application, invisible times, separator, plus) draw nothing.
            let mut text = collapse(&text_content(&self.dom, element)).trim_matches(' ').to_string();
            if tag == "mo" {
                text.retain(|ch| !('\u{2061}'..='\u{2064}').contains(&ch));
            }
            if tag == "mi"
                && c.text_other.get("text-transform").map(String::as_str) == Some("math-auto")
                && let Some(letter) = ops::single_code_point(&text)
            {
                text = char_of(math_italic(letter));
            }
            // A large operator in display style: its variant at least DisplayOperatorMinHeight tall, centred on the math
            // axis (MathML Core §3.2.4.3).
            let mut large = None;
            if tag == "mo"
                && !c.math_compact
                && let Some(f) = font.as_deref()
                && ops::large_op(&text)
                && !attribute_is(&self.dom, element, "largeop", "false")
            {
                let codepoint = ops::single_code_point(&text).unwrap();
                let (stretched, token, _) =
                    stretch(f, k, codepoint, f.get(M::DisplayOperatorMinHeight) as f64 * k, true, p(M::AxisHeight) as f64, UiMathKind::Token);
                text = stretched;
                large = Some(token);
            }
            if !text.is_empty() {
                let leaf = self.text_leaf(&text, c);
                self.tree.add(node, &[leaf]);
            }
            let token = large.unwrap_or_else(|| token_math(&text, c, font.as_deref(), k, UiMathKind::Token));
            self.set_math(element, Some(node), token);
            self.math_metrics.insert(element, (token.get(0) as f64, token.get(1) as f64));
            return None;
        }
        // A container: its element children (white space and text between them are not rendered).
        let kids: Vec<ElementId> = self.dom[element].children.iter().copied().filter(|&ch| !self.dom[ch].is_text()).collect();
        Some((kids, font))
    }

    /// A MathML box once its children are built (see `build_math`): its MathML layout.
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    fn math_close(&mut self, element: ElementId, c: &Computed, node: NodeId, kids: Vec<ElementId>, built: Vec<NodeId>, font: Option<Arc<MathFont>>, sink: &mut HashSet<String>) -> NodeId {
        let tag = self.dom[element].tag.clone();
        let display = self.tree[node].style.display;
        let k = font.as_ref().map_or(0.0, |f| c.font_size / f.units_per_em as f64);
        let p = |constant: M| -> f32 { font.as_ref().map_or(0.0, |f| (f.get(constant) as f64 * k) as f32) };
        self.tree.add(node, &built);
        let in_flow: Vec<usize> = (0..kids.len()).filter(|&i| self.tree[built[i]].style.display != UiDisplay::None).collect();
        let count = in_flow.len();
        let math = match tag.as_str() {
            "mtable" => UiMath::new(UiMathKind::Table, F::NONE, &[p(M::AxisHeight)]),
            "mfrac" if count == 2 => {
                let display = !c.math_compact;
                let default_thickness = p(M::FractionRuleThickness) as f64;
                let thickness = net_max(
                    0.0,
                    math_length(self.dom[element].attr("linethickness"), c.font_size, true, default_thickness).unwrap_or(default_thickness),
                );
                if thickness == 0.0 {
                    UiMath::new(
                        UiMathKind::Fraction,
                        F::STACK,
                        &[
                            0.0,
                            p(if display { M::StackTopDisplayStyleShiftUp } else { M::StackTopShiftUp }),
                            p(if display { M::StackDisplayStyleGapMin } else { M::StackGapMin }),
                            p(if display { M::StackBottomDisplayStyleShiftDown } else { M::StackBottomShiftDown }),
                            0.0,
                            p(M::AxisHeight),
                        ],
                    )
                } else {
                    let math = UiMath::new(
                        UiMathKind::Fraction,
                        F::NONE,
                        &[
                            thickness as f32,
                            p(if display { M::FractionNumeratorDisplayStyleShiftUp } else { M::FractionNumeratorShiftUp }),
                            p(if display { M::FractionNumDisplayStyleGapMin } else { M::FractionNumeratorGapMin }),
                            p(if display { M::FractionDenominatorDisplayStyleShiftDown } else { M::FractionDenominatorShiftDown }),
                            p(if display { M::FractionDenomDisplayStyleGapMin } else { M::FractionDenominatorGapMin }),
                            p(M::AxisHeight),
                        ],
                    );
                    let bar = self.math_bar(c);
                    self.tree.add(node, &[bar]);
                    math
                }
            }
            "msub" | "msup" | "msubsup" if count == if tag == "msubsup" { 3 } else { 2 } => {
                let kind = match tag.as_str() {
                    "msub" => UiMathKind::Sub,
                    "msup" => UiMathKind::Sup,
                    _ => UiMathKind::SubSup,
                };
                self.scripts_math(kind, c, &p, kids[in_flow[0]])
            }
            "munder" | "mover" | "munderover" if count == if tag == "munderover" { 3 } else { 2 } => {
                let base = kids[in_flow[0]];
                let core = self.core_operator_text(base);
                let kind = match tag.as_str() {
                    "munder" => UiMathKind::Under,
                    "mover" => UiMathKind::Over,
                    _ => UiMathKind::UnderOver,
                };
                // Compact style and a base whose limits move (a sum inline): scripts.
                if c.math_compact && core.as_deref().is_some_and(ops::movable_limits) {
                    let scripts = match kind {
                        UiMathKind::Under => UiMathKind::Sub,
                        UiMathKind::Over => UiMathKind::Sup,
                        _ => UiMathKind::SubSup,
                    };
                    self.scripts_math(scripts, c, &p, base)
                } else {
                    let largeop = core.as_deref().is_some_and(ops::large_op);
                    let accent = tag != "munder" && attribute_is(&self.dom, element, "accent", "true");
                    let accent_under = tag != "mover" && attribute_is(&self.dom, element, "accentunder", "true");
                    let mut flags = if largeop { F::LARGE_OP_BASE | F::UNDER_LIMIT | F::OVER_LIMIT } else { F::NONE }
                        | if accent { F::ACCENT } else { F::NONE }
                        | if accent_under { F::ACCENT_UNDER } else { F::NONE };
                    let mut top = 0.0f32;
                    if tag != "munder"
                        && let Some(over) = self.math_built.get(&kids[in_flow[count - 1]]).and_then(|b| b.math)
                        && over.kind == UiMathKind::Token
                        && over.flags & F::TOP_ACCENT != 0
                    {
                        top = over.get(3);
                        flags |= F::TOP_ACCENT;
                    }
                    let italic = if largeop { self.italic_correction_of(base) } else { 0.0 };
                    UiMath::new(
                        kind,
                        flags,
                        &[
                            if largeop { p(M::LowerLimitBaselineDropMin) } else { 0.0 },
                            if largeop { p(M::LowerLimitGapMin) } else { p(M::UnderbarVerticalGap) },
                            if largeop { 0.0 } else { p(M::UnderbarExtraDescender) },
                            if largeop { p(M::UpperLimitBaselineRiseMin) } else { 0.0 },
                            if largeop { p(M::UpperLimitGapMin) } else { p(M::OverbarVerticalGap) },
                            if largeop { 0.0 } else { p(M::OverbarExtraAscender) },
                            p(M::AccentBaseHeight),
                            italic,
                            top,
                        ],
                    )
                }
            }
            "msqrt" | "mroot" if tag == "msqrt" || count == 2 => {
                let display = !c.math_compact;
                let math = UiMath::new(
                    if tag == "msqrt" { UiMathKind::Sqrt } else { UiMathKind::Root },
                    F::NONE,
                    &[
                        p(if display { M::RadicalDisplayStyleVerticalGap } else { M::RadicalVerticalGap }),
                        p(M::RadicalRuleThickness),
                        p(M::RadicalExtraAscender),
                        p(M::RadicalKernBeforeDegree),
                        p(M::RadicalKernAfterDegree),
                        font.as_ref().map_or(0.6f32, |f| f.get(M::RadicalDegreeBottomRaisePercent) as f32 / 100f32),
                    ],
                );
                // The base (a square root's children as a row, its operators spaced first) its sign stretches to: the
                // rule, the gap and the base's ink (MathML Core §3.3.3.1).
                if tag == "msqrt" {
                    self.space_operators(element, &kids, &built, &in_flow, false);
                }
                let (base_ascent, base_descent) = if tag == "msqrt" {
                    (
                        linq_max(in_flow.iter().map(|&i| self.metrics_of_element(kids[i]).0)),
                        linq_max(in_flow.iter().map(|&i| self.metrics_of_element(kids[i]).1)),
                    )
                } else {
                    self.metrics_of_element(kids[in_flow[0]])
                };
                // The sign (a token of √ in the radical's font, or of the variant it stretches to), then the overbar.
                let mut surd_text = "√".to_string();
                let mut surd = token_math(&surd_text, c, font.as_deref(), k, UiMathKind::Surd);
                if let Some(f) = font.as_deref() {
                    let stretched;
                    (surd_text, surd, stretched) =
                        stretch(f, k, 0x221A, (math.get(1) + math.get(0)) as f64 + base_ascent + base_descent, false, 0.0, UiMathKind::Surd);
                    // Unstretched, a radical's sign is as wide as its widest variant; stretched, as its variant.
                    if !stretched {
                        surd.set(4, (f.preferred_width(f.glyph(0x221A)) as f64 * k) as f32);
                    }
                }
                let mut sign = Node::new(UiStyle { display: UiDisplay::Math, ..UiStyle::initial() });
                sign.name = Some("#radical".into());
                let sign = self.tree.add_node(sign);
                let leaf = self.text_leaf(&surd_text, c);
                self.tree.add(sign, &[leaf]);
                self.tree[sign].math = Some(Box::new(surd));
                self.tree.add(node, &[sign]);
                let bar = self.math_bar(c);
                self.tree.add(node, &[bar]);
                math
            }
            "mspace" => {
                let length = |name: &str| math_length(self.dom[element].attr(name), c.font_size, false, 0.0);
                UiMath::new(
                    UiMathKind::Space,
                    F::NONE,
                    &[
                        length("width").unwrap_or(0.0) as f32,
                        net_max(0.0, length("height").unwrap_or(0.0)) as f32,
                        net_max(0.0, length("depth").unwrap_or(0.0)) as f32,
                    ],
                )
            }
            "mpadded" => {
                let length = |name: &str| math_length(self.dom[element].attr(name), c.font_size, false, 0.0);
                let (width, height, depth) = (length("width"), length("height"), length("depth"));
                let flags = if width.is_none() { F::AUTO_WIDTH } else { 0 }
                    | if height.is_none() { F::AUTO_HEIGHT } else { 0 }
                    | if depth.is_none() { F::AUTO_DEPTH } else { 0 };
                let math = UiMath::new(
                    UiMathKind::Padded,
                    flags,
                    &[
                        net_max(0.0, width.unwrap_or(0.0)) as f32,
                        net_max(0.0, height.unwrap_or(0.0)) as f32,
                        net_max(0.0, depth.unwrap_or(0.0)) as f32,
                        net_max(0.0, length("lspace").unwrap_or(0.0)) as f32,
                        length("voffset").unwrap_or(0.0) as f32,
                    ],
                );
                self.space_operators(element, &kids, &built, &in_flow, false);
                math
            }
            _ => {
                // A row: mrow, math, mstyle, merror, mphantom, semantics, maction; an element of the wrong number of
                // children too.
                if tag == "mmultiscripts" {
                    sink.insert("<mmultiscripts> (laid out as a row)".into());
                }
                UiMath::new(UiMathKind::Row, if tag == "math" && display == UiDisplay::Math { F::CENTER } else { F::NONE }, &[])
            }
        };
        if math.kind == UiMathKind::Row {
            self.space_operators(element, &kids, &built, &in_flow, tag == "math");
        }
        self.set_math(element, Some(node), math);
        let metrics = self.metrics_of(element, &math, &kids, &in_flow, node, font.as_deref(), k);
        self.math_metrics.insert(element, metrics);
        node
    }

    /// A MathML box's ascent and descent from its children's, as the core's layouts compute them (flex/pass/math.rs):
    /// what a stretchy operator around it stretches to.
    #[allow(clippy::too_many_arguments)]
    fn metrics_of(&self, element: ElementId, math: &UiMath, kids: &[ElementId], in_flow: &[usize], node: NodeId, font: Option<&MathFont>, k: f64) -> (f64, f64) {
        let parts: Vec<(f64, f64)> = in_flow.iter().map(|&i| self.metrics_of_element(kids[i])).collect();
        let row = |items: &[(f64, f64)]| (linq_max(items.iter().map(|m| m.0)), linq_max(items.iter().map(|m| m.1)));
        let p = |i: usize| math.get(i) as f64;
        let has = |flag: u32| math.flags & flag != 0;
        match math.kind {
            UiMathKind::Fraction if parts.len() == 2 => {
                let (num, den) = (parts[0], parts[1]);
                let (t, axis) = (p(0), p(5));
                if has(F::STACK) {
                    let (mut top, mut bottom) = (p(1), p(3));
                    let gap = (bottom - den.0) + (top - num.1);
                    let delta = p(2) - gap;
                    if delta > 0.0 {
                        (top, bottom) = (top + delta / 2.0, bottom + delta - delta / 2.0);
                    }
                    return (net_max(top + num.0, -bottom + den.0), net_max(net_max(-top + num.1, bottom + den.1), 0.0));
                }
                let up = net_max(p(1), axis + t / 2.0 + p(2) + num.1);
                let down = net_max(p(3), t / 2.0 + p(4) + den.0 - axis);
                (
                    net_max(net_max(up + num.0, -down + den.0), axis + t / 2.0),
                    net_max(net_max(net_max(-up + num.1, down + den.1), -axis + t / 2.0), 0.0),
                )
            }
            UiMathKind::Sub | UiMathKind::Sup | UiMathKind::SubSup if parts.len() >= 2 => {
                let b = parts[0];
                let sub = (math.kind != UiMathKind::Sup).then(|| parts[1]);
                let sup = (math.kind != UiMathKind::Sub).then(|| parts[if math.kind == UiMathKind::SubSup { 2 } else { 1 }]);
                let mut sub_shift = sub.map_or(0.0, |s| net_max(net_max(p(0), s.0 - p(1)), p(2) + b.1));
                let mut sup_shift = sup.map_or(0.0, |s| net_max(net_max(p(3), p(4) + s.1), b.0 - p(5)));
                if let (Some(sb), Some(sp)) = (sub, sup) {
                    let mut gap = (sub_shift - sb.0) + (sup_shift - sp.1);
                    if gap < p(6) {
                        let delta = p(7) - (sup_shift - sp.1);
                        if delta > 0.0 {
                            sup_shift += net_min(delta, p(6) - gap);
                        }
                        gap = (sub_shift - sb.0) + (sup_shift - sp.1);
                        if p(6) - gap > 0.0 {
                            sub_shift += p(6) - gap;
                        }
                    }
                }
                let (mut ascent, mut descent) = b;
                if let Some(u) = sub {
                    (ascent, descent) = (net_max(ascent, u.0 - sub_shift), net_max(descent, u.1 + sub_shift));
                }
                if let Some(o) = sup {
                    (ascent, descent) = (net_max(ascent, o.0 + sup_shift), net_max(descent, o.1 - sup_shift));
                }
                (ascent, descent)
            }
            UiMathKind::Under | UiMathKind::Over | UiMathKind::UnderOver if parts.len() >= 2 => {
                let b = parts[0];
                let (mut ascent, mut descent) = b;
                if math.kind != UiMathKind::Over {
                    let u = parts[1];
                    let drop = if has(F::UNDER_LIMIT) {
                        net_max(p(0), p(1) + u.0)
                    } else if has(F::ACCENT_UNDER) {
                        u.0
                    } else {
                        p(1) + u.0
                    };
                    let extra = if has(F::UNDER_LIMIT) { 0.0 } else { p(2) };
                    descent = net_max(descent, b.1 + drop + u.1 + extra);
                    ascent = net_max(ascent, u.0 - b.1 - drop);
                }
                if math.kind != UiMathKind::Under {
                    let o = parts[if math.kind == UiMathKind::UnderOver { 2 } else { 1 }];
                    let rise = if has(F::OVER_LIMIT) {
                        net_max(p(3), p(4) + o.1)
                    } else if has(F::ACCENT) {
                        net_max(p(6) - b.0, 0.0) + o.1
                    } else {
                        p(4) + o.1
                    };
                    let extra = if has(F::OVER_LIMIT) { 0.0 } else { p(5) };
                    ascent = net_max(ascent, b.0 + rise + o.0 + extra);
                    descent = net_max(descent, o.1 - b.0 - rise);
                }
                (ascent, descent)
            }
            UiMathKind::Sqrt | UiMathKind::Root => {
                let b = if math.kind == UiMathKind::Root && !parts.is_empty() { parts[0] } else { row(&parts) };
                let sign = self.tree[node]
                    .children
                    .iter()
                    .find_map(|&ch| self.tree[ch].math.as_deref().filter(|m| m.kind == UiMathKind::Surd).copied())
                    .unwrap_or_default();
                let mut ascent = net_max(b.0, b.0 + p(0) + p(1) + p(2));
                let mut descent = net_max(b.1, (sign.get(0) + sign.get(1)) as f64 + p(2) - ascent);
                if math.kind == UiMathKind::Root && parts.len() > 1 {
                    let index = parts[1];
                    let shift = -descent + p(5) * (ascent + descent) + index.1;
                    (ascent, descent) = (net_max(ascent, shift + index.0), net_max(descent, index.1 - shift));
                }
                (ascent, descent)
            }
            UiMathKind::Space => (p(1), p(2)),
            UiMathKind::Padded => {
                let inner = row(&parts);
                (if has(F::AUTO_HEIGHT) { inner.0 } else { p(1) }, if has(F::AUTO_DEPTH) { inner.1 } else { p(2) })
            }
            UiMathKind::Table => {
                // Its rows' heights (each its cells' content around their baselines, and the cells' 0.5ex paddings), its
                // middle on the axis.
                let padding = font.map_or(0.0, |f| f.x_height as f64 * k);
                let mut height = 0.0;
                let dom = &self.dom;
                for &row in dom[element].children.iter().filter(|&&r| dom[r].tag == "mtr") {
                    let (mut above, mut below) = (0.0, 0.0);
                    for &cell in dom[row].children.iter().filter(|&&cell| dom[cell].tag == "mtd") {
                        for &content in dom[cell].children.iter().filter(|&&ch| !dom[ch].is_text()) {
                            let m = self.metrics_of_element(content);
                            (above, below) = (net_max(above, m.0), net_max(below, m.1));
                        }
                    }
                    height += above + below + padding;
                }
                (height / 2.0 + p(0), height / 2.0 - p(0))
            }
            _ => row(&parts),
        }
    }

    /// A sub/superscript layout's distances, from the font of the scripted element and its base.
    fn scripts_math(&self, kind: UiMathKind, c: &Computed, p: &dyn Fn(M) -> f32, base: ElementId) -> UiMath {
        let core = self.core_operator_text(base);
        let largeop = core.as_deref().is_some_and(ops::large_op);
        UiMath::new(
            kind,
            if largeop { F::LARGE_OP_BASE } else { F::NONE },
            &[
                p(M::SubscriptShiftDown),
                p(M::SubscriptTopMax),
                p(M::SubscriptBaselineDropMin),
                p(if c.math_shift_compact { M::SuperscriptShiftUpCramped } else { M::SuperscriptShiftUp }),
                p(M::SuperscriptBottomMin),
                p(M::SuperscriptBaselineDropMax),
                p(M::SubSuperscriptGapMin),
                p(M::SuperscriptBottomMaxWithSubscript),
                p(M::SpaceAfterScript),
                self.italic_correction_of(base),
            ],
        )
    }

    /// A built element's italic correction: a token's single glyph's, a row's last child's.
    fn italic_correction_of(&self, element: ElementId) -> f32 {
        let Some(math) = self.math_built.get(&element).and_then(|b| b.math) else { return 0.0 };
        if math.kind == UiMathKind::Token {
            return math.get(2);
        }
        if math.kind == UiMathKind::Row
            && let Some(&last) = self.dom[element].children.iter().rev().find(|&&ch| !self.dom[ch].is_text())
        {
            return self.italic_correction_of(last);
        }
        0.0
    }

    /// A fraction's bar or a radical's overbar: a box of the text's colour its parent sizes and places.
    fn math_bar(&mut self, c: &Computed) -> NodeId {
        let rgba = if c.visible { super::build::fade(c.color, c.group_opacity()) } else { 0 };
        let mut bar = Node::new(UiStyle { display: UiDisplay::Math, rgba, ..UiStyle::initial() });
        bar.name = Some("#bar".into());
        bar.selectable = false;
        bar.math = Some(Box::new(UiMath::new(UiMathKind::Bar, F::NONE, &[])));
        self.tree.add_node(bar)
    }

    /// MathML Core §3.2.4.1: an embellished operator's core `mo`'s text: an mo; a scripted element's or a fraction's
    /// first child's; a grouping element's (mrow, mstyle, mphantom, mpadded) only one that is not space-like. None for
    /// anything else.
    fn core_operator_text(&self, element: ElementId) -> Option<String> {
        self.core_operator(element).map(|mo| collapse(&text_content(&self.dom, mo)).trim().to_string())
    }

    fn core_operator(&self, element: ElementId) -> Option<ElementId> {
        self.core_operator_at(element, 0)
    }

    /// `core_operator` `depth` below where it was asked: none deeper than `build` goes (a tree scripts made).
    fn core_operator_at(&self, element: ElementId, depth: usize) -> Option<ElementId> {
        if depth > super::build::MAX_BUILD_DEPTH {
            return None;
        }
        let kids: Vec<ElementId> = self.dom[element].children.iter().copied().filter(|&ch| !self.dom[ch].is_text() && self.in_flow(ch)).collect();
        match self.dom[element].tag.as_str() {
            "mo" => Some(element),
            "msub" | "msup" | "msubsup" | "munder" | "mover" | "munderover" | "mmultiscripts" | "mfrac" => {
                kids.first().and_then(|&first| self.core_operator_at(first, depth + 1))
            }
            "mrow" | "mstyle" | "mphantom" | "mpadded" | "maction" | "semantics" => {
                let mut only = None;
                for kid in kids {
                    if self.space_like_at(kid, depth + 1) {
                        continue;
                    }
                    if only.is_some() {
                        return None;
                    }
                    only = Some(kid);
                }
                only.and_then(|o| self.core_operator_at(o, depth + 1))
            }
            _ => None,
        }
    }

    fn in_flow(&self, element: ElementId) -> bool {
        self.math_built.get(&element).is_none_or(|b| b.display != UiDisplay::None)
    }

    /// MathML Core §3.2.7: mtext, mspace, and grouping elements of only space-like children.
    fn space_like(&self, element: ElementId) -> bool {
        self.space_like_at(element, 0)
    }

    /// `space_like` `depth` below where it was asked: nothing deeper than `build` goes is (a tree scripts made).
    fn space_like_at(&self, element: ElementId, depth: usize) -> bool {
        if depth > super::build::MAX_BUILD_DEPTH {
            return false;
        }
        match self.dom[element].tag.as_str() {
            "mtext" | "mspace" => true,
            "mrow" | "mstyle" | "mphantom" | "mpadded" | "maction" => {
                self.dom[element].children.iter().filter(|&&ch| !self.dom[ch].is_text() && self.in_flow(ch)).all(|&ch| self.space_like_at(ch, depth + 1))
            }
            _ => false,
        }
    }

    /// MathML Core §3.3.1.2: in a row, each embellished operator gets its lspace before it and its rspace after it (its
    /// margins), from its attributes or the operator dictionary in its form (first: prefix, last: postfix, else infix),
    /// in its core operator's font; a row that is itself an embellished operator leaves that to its parent (but the
    /// math element).
    fn space_operators(&mut self, row: ElementId, kids: &[ElementId], built: &[NodeId], in_flow: &[usize], is_math: bool) {
        if !is_math && self.core_operator(row).is_some() {
            return;
        }
        let counted: Vec<usize> = in_flow.iter().copied().filter(|&i| !self.space_like(kids[i])).collect();
        let mut fences: Vec<(usize, ElementId, String)> = Vec::new();
        for &i in in_flow {
            let Some(mo) = self.core_operator(kids[i]) else { continue };
            let text = collapse(&text_content(&self.dom, mo)).trim().to_string();
            let form = match self.dom[mo].attr("form").map(|f| super::lower_invariant(f.trim())).as_deref() {
                Some("prefix") => OperatorForm::Prefix,
                Some("postfix") => OperatorForm::Postfix,
                Some("infix") => OperatorForm::Infix,
                _ if counted.len() > 1 && counted[0] == i => OperatorForm::Prefix,
                _ if counted.len() > 1 && counted[counted.len() - 1] == i => OperatorForm::Postfix,
                _ => OperatorForm::Infix,
            };
            let core = self.math_built.get(&mo);
            let size = core.map_or(0.0, |b| b.font_size);
            // A fence of this row that stretches in the block axis (not stretchy=false), stretched once the row's other
            // children are known.
            if mo == kids[i]
                && core.and_then(|b| b.math).is_some_and(|m| m.kind == UiMathKind::Token)
                && !attribute_is(&self.dom, mo, "stretchy", "false")
                && ops::stretchy_fence(&text, form)
            {
                fences.push((i, mo, text.clone()));
            }
            let (left, right) = ops::spacing(&text, form);
            let lspace = math_length(self.dom[mo].attr("lspace"), size, false, 0.0).unwrap_or_else(|| dictionary_space(left, size));
            let rspace = math_length(self.dom[mo].attr("rspace"), size, false, 0.0).unwrap_or_else(|| dictionary_space(right, size));
            if lspace == 0.0 && rspace == 0.0 {
                continue;
            }
            let add = |length: UiLength, points: f64| {
                if length.unit == UiLengthUnit::Points { UiLength::Points(length.value + points) } else { UiLength::Points(points) }
            };
            let style = &mut self.tree[built[i]].style;
            let margin = style.margin;
            style.margin = UiEdgeLengths::new(add(margin.left, net_max(0.0, lspace)), margin.top, add(margin.right, net_max(0.0, rspace)), margin.bottom);
        }
        // MathML Core §3.3.1.1: the fences stretch to the ink of the row's other children, symmetric about the math axis;
        // as wide as their widest variant whatever they stretch to (Edge 158).
        let stretchy: HashSet<usize> = fences.iter().map(|f| f.0).collect();
        let others: Vec<(f64, f64)> = in_flow.iter().filter(|i| !stretchy.contains(i)).map(|&i| self.metrics_of_element(kids[i])).collect();
        let ink_ascent = linq_max(others.iter().map(|m| m.0));
        let ink_descent = linq_max(others.iter().map(|m| m.1));
        for (index, mo, text) in fences {
            let core = self.math_built[&mo].clone();
            let (Some(font), Some(codepoint)) = (core.font.as_deref(), ops::single_code_point(&text)) else { continue };
            let k = core.font_size / font.units_per_em as f64;
            let axis = font.get(M::AxisHeight) as f64 * k;
            let half = net_max(ink_ascent - axis, ink_descent + axis);
            let (glyph, mut token, _) =
                stretch(font, k, codepoint, if others.is_empty() { 0.0 } else { 2.0 * half }, true, axis, UiMathKind::Token);
            token.set(4, (font.preferred_width(font.glyph(codepoint)) as f64 * k) as f32);
            // Its node when this pass built it (a kept one's node is the page's, which the C# would change in place).
            let node = (core.node == built[index]).then_some(core.node);
            if let Some(node) = node
                && glyph != text
                && let [leaf] = self.tree[node].children[..]
                && self.tree[leaf].text.is_some()
            {
                self.tree[leaf].text = Some(glyph);
            }
            self.set_math(mo, node, token);
            self.math_metrics.insert(mo, (token.get(0) as f64, token.get(1) as f64));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_and_spaces() {
        assert_eq!(math_length(Some("1em"), 20.0, false, 0.0), Some(20.0));
        assert_eq!(math_length(Some(" .5EX "), 20.0, false, 0.0), Some(5.0));
        assert_eq!(math_length(Some("+1px"), 20.0, false, 0.0), None);
        assert_eq!(math_length(Some("3"), 20.0, false, 0.0), None);
        assert_eq!(math_length(Some("0"), 20.0, false, 0.0), Some(0.0));
        assert_eq!(math_length(Some("50%"), 20.0, true, 2.0), Some(1.0));
        assert_eq!(math_length(Some("1.5mm"), 20.0, false, 0.0), Some(1.5 * 96.0 / 25.4));
        assert_eq!(dictionary_space(5, 14.4), 3.875);
        assert_eq!(dictionary_space(5, 16.0), 4.4375);
        assert_eq!(dictionary_space(5, 18.0), 5.0);
        assert_eq!(math_italic('x' as u32), 0x1D465);
        assert_eq!(math_italic('h' as u32), 0x210E);
        assert_eq!(math_italic('θ' as u32), 0x1D703);
        assert_eq!(linq_max([]), 0.0);
        assert_eq!(linq_max([f64::NAN, 1.0, 3.0, 2.0]), 3.0);
    }
}
