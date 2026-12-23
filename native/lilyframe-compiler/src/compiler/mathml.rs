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
use crate::math_font::{GlyphAssembly, MathConstant as M, MathFont};
use crate::math_operators::{self as ops, OperatorForm};
use crate::node::{Node, NodeId, shared_name};
use crate::ui::{math_flags as F, UiDisplay, UiEdgeLengths, UiLength, UiLengthUnit, UiMath, UiMathKind, UiStyle};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

/// MathML Core's elements below `math` (but the tables'), as the HTML parser puts them in its namespace.
pub(crate) const MATH_TAGS: &[&str] = &[
    "mrow", "mi", "mn", "mo", "mtext", "ms", "mspace", "mfrac", "msqrt", "mroot", "msub", "msup", "msubsup", "munder", "mover",
    "munderover", "mmultiscripts", "mprescripts", "none", "mstyle", "merror", "mpadded", "mphantom", "semantics", "maction",
    "annotation", "annotation-xml",
];

/// Whether an element of this tag is one of MathML's.
pub(crate) fn is_math(tag: &str) -> bool {
    MATH_TAGS.contains(&tag) || matches!(tag, "math" | "mtable" | "mtr" | "mtd")
}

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
    /// An `mo`'s computed values (the text leaves of the assembly a fence stretches to are in them).
    pub computed: Option<Arc<Computed>>,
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
        && let Some(value) = signed_int(&level)
    {
        let relative = level.starts_with(['+', '-']);
        add("math-depth", if relative { format!("add({value})") } else { value.to_string() });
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

/// Where the number at the start of a MathML length ends: `-?(?:\d+\.?\d*|\.\d+)`; None when there is none.
fn math_number_end(b: &[u8]) -> Option<usize> {
    let digits_from = |mut i: usize| {
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        i
    };
    let start = usize::from(b.first() == Some(&b'-'));
    let i = digits_from(start);
    if i > start {
        // Digits, then a point and digits or not.
        return Some(if i < b.len() && b[i] == b'.' { digits_from(i + 1) } else { i });
    }
    // A point and at least one digit.
    if i >= b.len() || b[i] != b'.' {
        return None;
    }
    let end = digits_from(i + 1);
    (end > i + 1).then_some(end)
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
    let i = math_number_end(value.as_bytes())?;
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

/// The most glyphs an assembly has: repetitions beyond it are dropped, as Blink drops them past
/// `HarfBuzzRunGlyphData::kMaxGlyphs` (1 << 15, platform/fonts/shaping/glyph_data.h @158.0.8127.100). Lower here,
/// each glyph being a node of the page: a font's MATH table is untrusted data, and an extender a unit tall would
/// otherwise make a page of tens of thousands of nodes per operator; real fonts' extenders, half an em or more, reach
/// hundreds of ems first.
const MAX_ASSEMBLY_GLYPHS: u32 = 1024;

/// The most assembly glyphs a page has, all its operators together (security audit E1, 2026-11-25): past it an
/// operator takes its largest variant, as when its font has no assembly. Each glyph is a node.
pub(crate) const MAX_PAGE_ASSEMBLY_GLYPHS: u32 = 16384;

/// The assembly glyphs a page and its frames share (security audit R1, 2026-11-25: each frame compiled with a budget
/// of its own let a page of small iframes have tens of gigabytes of nodes). Each document compiled with it holds what
/// its last compilation took, under its key: compiled again it takes its share anew, it does not add to it; a
/// document gone gives its share back (`release`). The C# `LilyMathBudget`.
#[derive(Debug, Default)]
pub struct MathBudget {
    taken: RefCell<HashMap<u64, u32>>,
    next_key: Cell<u64>,
}

impl MathBudget {
    /// A page's budget, its documents' to share (`CompileOptions::math_budget`).
    pub fn new() -> Rc<MathBudget> {
        Rc::new(MathBudget::default())
    }

    /// A key for a document of the page (one per frame, kept by it for its compilations).
    pub fn key(&self) -> u64 {
        self.next_key.set(self.next_key.get() + 1);
        self.next_key.get()
    }

    /// What a document may take: the page's budget less what the others hold.
    pub fn left(&self, key: u64) -> u32 {
        let others: u32 = self.taken.borrow().iter().filter(|entry| *entry.0 != key).fold(0u32, |sum, entry| sum.saturating_add(*entry.1));
        MAX_PAGE_ASSEMBLY_GLYPHS.saturating_sub(others)
    }

    /// What a document's last compilation took.
    pub fn take(&self, key: u64, glyphs: u32) {
        self.taken.borrow_mut().insert(key, glyphs);
    }

    /// A document gone: its share back to the others.
    pub fn release(&self, key: u64) {
        self.taken.borrow_mut().remove(&key);
    }
}

/// A glyph stretched to a size (MathML Core §5.3, as Blink's StretchyOperatorShaper): its first glyph's text and its
/// token (ink box, italic correction, top accent attachment, raise), whether it is not the character's own glyph, and
/// an assembly's glyphs after its first, each a token of its own.
pub(crate) struct Stretched {
    pub text: String,
    pub token: UiMath,
    pub stretched: bool,
    pub parts: Vec<StretchedPart>,
    /// How wide its glyphs lay out (the first one as the core rounds a text; an inline assembly to its last).
    pub width: f64,
    /// An assembly's glyphs (what it takes of the page's budget); 0 for a glyph or a variant.
    pub assembly_glyphs: u32,
}

/// A glyph of an assembly after its first: its text (a glyph code point), its token (its ink box above and below the
/// operator's baseline, its glyph raised by its sixth parameter), and the margins of its box, which is no wide: where
/// it goes from the box before it, and after the last one, how wide the assembly is.
pub(crate) struct StretchedPart {
    pub text: String,
    pub token: UiMath,
    pub margin_left: f64,
    pub margin_right: f64,
}

/// A fraction's ascent and descent (the core's fraction layout, a stack's without a rule) from its numerator's and
/// denominator's.
fn fraction_metrics(math: &UiMath, num: (f64, f64), den: (f64, f64)) -> (f64, f64) {
    let p = |i: usize| math.get(i) as f64;
    let has = |flag: u32| math.flags & flag != 0;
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

/// A sub/superscript layout's ascent and descent (its scripts' shifts as the core's layout makes them) from its base's
/// and its scripts'.
fn scripts_metrics(math: &UiMath, parts: &[(f64, f64)]) -> (f64, f64) {
    let p = |i: usize| math.get(i) as f64;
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

/// An under/over layout's ascent and descent from its base's and its scripts' (limits, accents or bars).
fn under_over_metrics(math: &UiMath, parts: &[(f64, f64)]) -> (f64, f64) {
    let p = |i: usize| math.get(i) as f64;
    let has = |flag: u32| math.flags & flag != 0;
    let b = parts[0];
    let (mut ascent, mut descent) = b;
    if math.kind != UiMathKind::Over {
        let u = parts[1];
        let drop = under_drop(math, u);
        let extra = if has(F::UNDER_LIMIT) { 0.0 } else { p(2) };
        descent = net_max(descent, b.1 + drop + u.1 + extra);
        ascent = net_max(ascent, u.0 - b.1 - drop);
    }
    if math.kind != UiMathKind::Under {
        let o = parts[if math.kind == UiMathKind::UnderOver { 2 } else { 1 }];
        let rise = over_rise(math, b, o);
        let extra = if has(F::OVER_LIMIT) { 0.0 } else { p(5) };
        ascent = net_max(ascent, b.0 + rise + o.0 + extra);
        descent = net_max(descent, o.1 - b.0 - rise);
    }
    (ascent, descent)
}

/// How far under its base an under script `u` hangs: a limit's, an accent's or a bar's distance.
fn under_drop(math: &UiMath, u: (f64, f64)) -> f64 {
    let p = |i: usize| math.get(i) as f64;
    if math.flags & F::UNDER_LIMIT != 0 {
        net_max(p(0), p(1) + u.0)
    } else if math.flags & F::ACCENT_UNDER != 0 {
        u.0
    } else {
        p(1) + u.0
    }
}

/// How far over its base `b` an over script `o` rises: a limit's, an accent's or a bar's distance.
fn over_rise(math: &UiMath, b: (f64, f64), o: (f64, f64)) -> f64 {
    let p = |i: usize| math.get(i) as f64;
    if math.flags & F::OVER_LIMIT != 0 {
        net_max(p(3), p(4) + o.1)
    } else if math.flags & F::ACCENT != 0 {
        net_max(p(6) - b.0, 0.0) + o.1
    } else {
        p(4) + o.1
    }
}

/// A sub/superscript layout's content width from its children's (base first), with its italic corrections and the
/// space after its scripts.
fn scripts_width(math: &UiMath, widths: &[f64]) -> f64 {
    let p = |i: usize| math.get(i) as f64;
    let has = |flag: u32| math.flags & flag != 0;
    let (italic, largeop_italic) = if has(F::LARGE_OP_BASE) { (0.0, p(9)) } else { (p(9), 0.0) };
    let base = widths[0];
    let mut end = base;
    if math.kind != UiMathKind::Sup {
        end = net_max(end, base - largeop_italic + widths[1]);
    }
    if math.kind != UiMathKind::Sub {
        end = net_max(end, base + italic + widths[widths.len() - 1]);
    }
    end + p(8)
}

/// An under/over layout's content width from its children's (base first), its scripts centred on it (an accent at its
/// attachment, a large operator's italic correction shared).
fn under_over_width(math: &UiMath, widths: &[f64]) -> f64 {
    let p = |i: usize| math.get(i) as f64;
    let has = |flag: u32| math.flags & flag != 0;
    let italic = if has(F::LARGE_OP_BASE) { p(7) } else { 0.0 };
    let base = widths[0];
    let (mut right, mut left) = (base / 2.0, -base / 2.0);
    if math.kind != UiMathKind::Over {
        let width = widths[1];
        right = net_max(right, width / 2.0 - italic / 2.0);
        left = net_min(left, -width / 2.0 - italic / 2.0);
    }
    if math.kind != UiMathKind::Under {
        let width = widths[widths.len() - 1];
        let attachment = if has(F::TOP_ACCENT) { p(8) } else { width / 2.0 };
        right = net_max(right, width - attachment + italic / 2.0);
        left = net_min(left, -attachment + italic / 2.0);
    }
    right - left
}

/// A row's layout: mrow, math, mstyle, merror, mphantom, semantics, maction; an element of the wrong number of children
/// too (an mmultiscripts reported). A display math element's row is centred.
fn row_math(tag: &str, display: UiDisplay, sink: &mut HashSet<String>) -> UiMath {
    if tag == "mmultiscripts" {
        sink.insert("<mmultiscripts> (laid out as a row)".into());
    }
    UiMath::new(UiMathKind::Row, if tag == "math" && display == UiDisplay::Math { F::CENTER } else { F::NONE }, &[])
}

/// An under/over layout's shifts and gaps below then above (a baseline shift, a gap, an extra descender or ascender):
/// a large operator's limits, a stretch stack's (a base stretched along the inline axis), or the under and over bars'.
fn limit_shifts(p: &dyn Fn(M) -> f32, largeop: bool, stretched: bool) -> [f32; 6] {
    if largeop {
        [p(M::LowerLimitBaselineDropMin), p(M::LowerLimitGapMin), 0.0, p(M::UpperLimitBaselineRiseMin), p(M::UpperLimitGapMin), 0.0]
    } else if stretched {
        [p(M::StretchStackBottomShiftDown), p(M::StretchStackGapBelowMin), 0.0, p(M::StretchStackTopShiftUp), p(M::StretchStackGapAboveMin), 0.0]
    } else {
        [0.0, p(M::UnderbarVerticalGap), p(M::UnderbarExtraDescender), 0.0, p(M::OverbarVerticalGap), p(M::OverbarExtraAscender)]
    }
}

/// A stretchy glyph at a size in the block axis or the inline one (MathML Core §5.3.2, as Blink's
/// StretchyOperatorShaper::Shape): the first of the character's own glyph and its variants whose ink reaches the size;
/// else its assembly when it has a valid one (§5.3.1); else its largest variant. Its text is the character, or the
/// glyph's code point (U+100000 + glyph: the engine draws the glyph, the hosts measure it); its box its ink, centred on
/// the math axis when it is symmetric (the glyph raised by the token's sixth parameter). As Blink: third_party/blink/renderer/platform/fonts/shaping/stretchy_operator_shaper.cc @158.0.8127.100.
#[allow(clippy::too_many_arguments)]
fn stretch(font: &MathFont, k: f64, codepoint: u32, target: f64, center: bool, axis: f64, kind: UiMathKind, inline: bool, budget: u32) -> Stretched {
    // A size that is not a number stretches nothing (security audit F2: no NaN into the arithmetic below).
    let target = if target.is_finite() { target } else { 0.0 };
    let own = font.glyph(codepoint);
    // Blink compares the ink of the glyph and of each variant (not their advance measurements) with the size.
    let extent = |glyph: u32| {
        font.bounds(glyph).map_or(0.0, |b| if inline { b.x_max as f64 - b.x_min as f64 } else { b.y_max as f64 - b.y_min as f64 } * k)
    };
    let mut glyph = own;
    let mut reached = extent(own) >= target;
    // The variants and the assembly read once per glyph and axis, the first reaching variant bisected (security audit F1).
    let stretchy = (!reached).then(|| font.stretchy(own, inline));
    if let Some(stretchy) = &stretchy {
        match stretchy.first_reaching(k, target) {
            Some(at) => (glyph, reached) = (stretchy.variants[at].glyph, true),
            None => glyph = stretchy.variants.last().map_or(own, |v| v.glyph),
        }
    }
    if !reached
        && let Some(assembly) = stretchy.as_ref().and_then(|s| s.assembly.as_ref())
        && let Some(stretched) = assemble(font, k, assembly, target, center, axis, kind, inline, budget)
    {
        return stretched;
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
    let token = UiMath::new(kind, flags, &[ascent as f32, descent as f32, italic, top, 0.0, raise as f32]);
    Stretched { text, token, stretched: glyph != own, parts: Vec::new(), width: snapped_width(font.advance(glyph), k), assembly_glyphs: 0 }
}

/// A glyph assembly at a size (MathML Core §5.3.1, in Blink's arithmetic: GetAssemblyParameters, in floats): the
/// fewest repetitions of its extenders that reach the size, then the overlap between parts that makes it that size, at
/// least minConnectorOverlap and at most what its connectors allow; its parts placed one after the other, bottom to top
/// or left to right. Its box is its glyphs' ink, centred on the math axis when `center`; its italic correction the
/// assembly's. None for an assembly Blink refuses (no extender, connectors shorter than the least overlap). As Blink:
/// third_party/blink/renderer/platform/fonts/shaping/stretchy_operator_shaper.cc @158.0.8127.100, GetAssemblyParameters.
#[allow(clippy::too_many_arguments)]
fn assemble(font: &MathFont, k: f64, assembly: &GlyphAssembly, target: f64, center: bool, axis: f64, kind: UiMathKind, inline: bool, budget: u32) -> Option<Stretched> {
    let px = |units: i32| (units as f64 * k) as f32;
    let min_overlap = px(font.min_connector_overlap());
    let mut max_overlap = f32::MAX;
    let (mut non_sum, mut ext_sum, mut non_count, mut ext_count) = (0f32, 0f32, 0u32, 0u32);
    let last = assembly.parts.len().checked_sub(1)?;
    for (i, part) in assembly.parts.iter().enumerate() {
        if part.extender {
            ext_count += 1;
            ext_sum += px(part.full);
        } else {
            non_count += 1;
            non_sum += px(part.full);
        }
        // The start connector of all but the first part, the end connector of all but the last.
        if part.extender || i != 0 {
            max_overlap = max_overlap.min(px(part.start));
        }
        if part.extender || i != last {
            max_overlap = max_overlap.min(px(part.end));
        }
    }
    let ext_non_overlapping = ext_sum - min_overlap * ext_count as f32;
    if ext_count == 0 || max_overlap < min_overlap || ext_non_overlapping <= 0.0 {
        return None;
    }
    // Not Blink's: an assembly of numbers that are not finite (a font size or a scale out of range), or of more
    // non-extenders than an assembly may have glyphs, is refused (security audit E1, F2).
    if !(non_sum.is_finite() && ext_sum.is_finite() && min_overlap.is_finite() && max_overlap.is_finite()) || non_count > MAX_ASSEMBLY_GLYPHS {
        return None;
    }
    let target = target as f32;
    // Blink's counts are unsigned: no non-extender would wrap (as there).
    let repetitions = ((target - non_sum + min_overlap * non_count.wrapping_sub(1) as f32) / ext_non_overlapping).ceil().max(0.0) as u32;
    let repetitions = repetitions.min(MAX_ASSEMBLY_GLYPHS.saturating_sub(non_count) / ext_count);
    let count = non_count + repetitions * ext_count;
    // Past what is left of the page's budget: its largest variant instead (security audit E1).
    if count > budget {
        return None;
    }
    let mut overlap = max_overlap;
    if count > 1 {
        let theoretical = (non_sum + repetitions as f32 * ext_sum - target) / (count - 1) as f32;
        overlap = min_overlap.max(overlap.min(theoretical));
    }
    // Its glyphs where they go in the stretch axis, from the first.
    let mut glyphs: Vec<(u32, f32)> = Vec::with_capacity(count as usize);
    let mut at = 0f32;
    for part in &assembly.parts {
        for _ in 0..if part.extender { repetitions } else { 1 } {
            glyphs.push((part.glyph, at));
            at += px(part.full) - overlap;
        }
    }
    if glyphs.is_empty() {
        return None;
    }
    let (top, bottom) = assembly_ink(font, k, &glyphs, inline);
    let (mut ascent, mut descent, mut raise) = (top, -bottom, 0.0);
    if center {
        let half = (ascent + descent) / 2.0;
        raise = half + axis - ascent;
        (ascent, descent) = (half + axis, half - axis);
    }
    let italic = (assembly.italic as i32 as f64 * k) as f32;
    let token = UiMath::new(kind, F::NONE, &[ascent as f32, descent as f32, italic, 0.0, 0.0, raise as f32]);
    // The other glyphs are boxes no wide after the first's text, placed by margins in whole 64ths (which the core keeps
    // as they are): back over the first's width (its advance as the core rounds a text's width) and up in the block
    // axis; each where it goes in the inline one; the last's margin-right takes the row to the assembly's width (the
    // first's in the block axis), which its token's layout centres.
    let (parts, width) = assembly_parts(font, k, &glyphs, inline);
    Some(Stretched { text: char_of(0x100000 + glyphs[0].0), token, stretched: true, parts, width, assembly_glyphs: count })
}

/// An assembly's ink above and below its first glyph's baseline (its glyphs at their places in the block axis unless
/// it stretches inline); 0 and 0 when no glyph has bounds.
fn assembly_ink(font: &MathFont, k: f64, glyphs: &[(u32, f32)], inline: bool) -> (f64, f64) {
    let (mut top, mut bottom) = (f64::NEG_INFINITY, f64::INFINITY);
    for &(glyph, at) in glyphs {
        if let Some(b) = font.bounds(glyph) {
            let shift = if inline { 0.0 } else { at as f64 };
            top = net_max(top, shift + b.y_max as f64 * k);
            bottom = net_min(bottom, shift + b.y_min as f64 * k);
        }
    }
    if top == f64::NEG_INFINITY {
        (top, bottom) = (0.0, 0.0);
    }
    (top, bottom)
}

/// An assembly's glyphs after its first, boxes no wide placed by margins (see `assemble`), and the assembly's width.
fn assembly_parts(font: &MathFont, k: f64, glyphs: &[(u32, f32)], inline: bool) -> (Vec<StretchedPart>, f64) {
    let first = snapped_width(font.advance(glyphs[0].0), k);
    let mut parts = Vec::with_capacity(glyphs.len() - 1);
    let (mut cursor, mut width) = (first, first);
    for (i, &(glyph, at)) in glyphs.iter().enumerate().skip(1) {
        let b = font.bounds(glyph).unwrap_or_default();
        let shift = if inline { 0.0 } else { at as f64 };
        let place = if inline { unit(at as f64) } else { 0.0 };
        let margin_left = place - cursor;
        cursor = place;
        let end = if inline { unit(at as f64 + font.advance(glyph) as f64 * k) } else { first };
        width = end;
        let margin_right = if i == glyphs.len() - 1 { end - place } else { 0.0 };
        let ink = [(shift + b.y_max as f64 * k) as f32, (-(shift + b.y_min as f64 * k)) as f32, 0.0, 0.0, 0.0, shift as f32];
        parts.push(StretchedPart { text: char_of(0x100000 + glyph), token: UiMath::new(UiMathKind::Token, F::NONE, &ink), margin_left, margin_right });
    }
    (parts, width)
}

/// An operator's lspace and rspace (not below 0) added to its box's side margins (a margin in points kept under them).
fn add_operator_space(style: &mut UiStyle, lspace: f64, rspace: f64) {
    let add = |length: UiLength, points: f64| {
        if length.unit == UiLengthUnit::Points { UiLength::Points(length.value + points) } else { UiLength::Points(points) }
    };
    let margin = style.margin;
    style.margin = UiEdgeLengths::new(add(margin.left, net_max(0.0, lspace)), margin.top, add(margin.right, net_max(0.0, rspace)), margin.bottom);
}

/// A length in points; a percentage or auto counts nothing.
fn points(length: UiLength) -> f64 {
    if length.unit == UiLengthUnit::Points { length.value } else { 0.0 }
}

/// A length in whole 64ths of a pixel, the nearest (the core keeps a margin of whole 64ths as it is).
fn unit(value: f64) -> f64 {
    (value * 64.0).round() / 64.0
}

/// A glyph's advance as the core lays a text of it out: as Chromium's shaper keeps it (a float truncated to 1/65536
/// px), then rounded up to 64ths (`text::shaped`, `text::ceil_unit` in lilyframe-ui).
fn snapped_width(advance: i32, k: f64) -> f64 {
    let fixed = ((advance as f64 * k) as f32 * 65536.0).trunc();
    let width = if fixed.is_finite() { f64::from(fixed) / 65536.0 } else { advance as f64 * k };
    ceil_unit(width)
}

/// A text's width as the core lays it out: rounded up to 64ths (`text::ceil_unit` in lilyframe-ui).
fn ceil_unit(width: f64) -> f64 {
    (width * 64.0 - 1e-6).ceil() / 64.0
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

    /// What the document may still take of the assembly glyphs: what it may hold less what its elements hold.
    fn math_budget_left(&self) -> u32 {
        self.math_budget_limit.saturating_sub(self.math_glyphs_total)
    }

    /// An assembly's glyphs, held by the element whose layout stretched it until it is built again.
    fn hold_assembly_glyphs(&mut self, owner: ElementId, glyphs: u32) {
        if glyphs > 0 {
            *self.math_glyphs_held.entry(owner).or_default() += glyphs;
            self.math_glyphs_total += glyphs;
        }
    }

    /// An element built again in a restyling pass: the assembly glyphs its last layout stretched given back (those of a
    /// pass that keeps the old boxes kept aside, `settle_math_budget`).
    pub(crate) fn release_assembly_glyphs(&mut self, element: ElementId) {
        if let Some(glyphs) = self.math_glyphs_held.remove(&element) {
            self.math_glyphs_total -= glyphs;
            if self.math_pass_keeps_boxes {
                let kept = self.math_glyphs_kept.entry(element).or_default();
                *kept = (*kept).max(glyphs);
            }
        }
    }

    /// A restyling pass's start (security audit R1-b): what the document may hold is what its page and frames leave it
    /// now; what its elements hold stays theirs until they are built again. `keeps_boxes`: the pass patches the old
    /// boxes and takes those gone only out of the layout (no restructuring), their assembly parts staying in the tree.
    /// What the elements held, to put back if it fails.
    pub(crate) fn start_math_pass(&mut self, keeps_boxes: bool) -> HashMap<ElementId, u32> {
        self.math_budget_limit =
            self.options.math_budget.as_ref().map_or(MAX_PAGE_ASSEMBLY_GLYPHS, |(budget, key)| budget.left(*key));
        self.math_pass_keeps_boxes = keeps_boxes;
        self.math_glyphs_kept.clear();
        self.math_glyphs_held.clone()
    }

    /// A pass that failed: its elements hold what they held before it.
    pub(crate) fn restore_math_pass(&mut self, held: HashMap<ElementId, u32>) {
        self.math_glyphs_total = held.values().fold(0u32, |sum, g| sum.saturating_add(*g));
        self.math_glyphs_held = held;
        self.math_glyphs_kept.clear();
        self.math_pass_keeps_boxes = false;
    }

    /// After a compilation or a pass: the elements no longer in the page hold nothing (security audit R1-c: those a pass
    /// took out, and those whose node is no longer in the tree, a formula hidden by display: none), and the budget the
    /// document shares is told what it holds.
    pub(crate) fn settle_math_budget(&mut self, pass: bool) {
        // A pass that kept the old boxes kept their parts: each element holds the most of what it held and what it
        // holds now.
        for (element, kept) in std::mem::take(&mut self.math_glyphs_kept) {
            let held = self.math_glyphs_held.entry(element).or_default();
            *held = (*held).max(kept);
        }
        self.math_pass_keeps_boxes = false;
        if pass && self.options.states && !self.math_glyphs_held.is_empty() {
            let top = self.root_element.and_then(|r| self.node_of.get(&r)).map(|_| self.top_node());
            let mut in_tree: HashMap<NodeId, bool> = HashMap::new();
            let owners: Vec<ElementId> = self.math_glyphs_held.keys().copied().collect();
            for owner in owners {
                let kept = match (self.node_of.get(&owner), top) {
                    (Some(node), Some(top)) => self.in_tree(node, top, &mut in_tree),
                    _ => false,
                };
                if !kept {
                    self.math_glyphs_held.remove(&owner);
                }
            }
        }
        self.math_glyphs_total = self.math_glyphs_held.values().fold(0u32, |sum, g| sum.saturating_add(*g));
        if let Some((budget, key)) = &self.options.math_budget {
            budget.take(*key, self.math_glyphs_total);
        }
    }

    /// Whether a node is in the tree: each box up to the top its parent's child. What it finds on the way is kept in
    /// `seen` (each box looked at once, however many elements a pass settles).
    fn in_tree(&self, node: NodeId, top: NodeId, seen: &mut HashMap<NodeId, bool>) -> bool {
        let mut path = Vec::new();
        let mut n = node;
        let found = loop {
            if let Some(&known) = seen.get(&n) {
                break known;
            }
            path.push(n);
            match self.tree[n].parent {
                Some(p) if self.tree[p].children.contains(&n) => n = p,
                Some(_) => break false,
                None => break n == top,
            }
        };
        for n in path {
            seen.insert(n, found);
        }
        found
    }

    /// Whether an operator's text (white space collapsed and trimmed, as its stretching reads it) is one character whose
    /// glyph has an assembly in either axis: what its stretching may turn into parts.
    fn may_assemble(&self, mo: ElementId, font: Option<&MathFont>) -> bool {
        let Some(font) = font else { return false };
        let Some(codepoint) = ops::single_code_point(collapse(&text_content(&self.dom, mo)).trim()) else { return false };
        let glyph = font.glyph(codepoint);
        font.stretchy(glyph, false).assembly.is_some() || font.stretchy(glyph, true).assembly.is_some()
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
        // A recursive call inside map/collect keeps the iterator's stack
        // frames alive at each level in debug builds on Windows.
        let mut built = Vec::with_capacity(kids.len());
        for &child in &kids {
            built.push(self.build(child, c, false, false, elements));
        }
        self.build_depth -= 1;
        self.math_close(element, c, node, kids, built, font, sink)
    }

    /// A token's text: CSS white space collapsed and trimmed (a no-break space is text); the invisible operators
    /// (function application, invisible times, separator, plus) draw nothing; a single letter of an mi in its italic
    /// form (math-auto).
    fn token_text(&self, element: ElementId, tag: &str, c: &Computed) -> String {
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
        text
    }

    /// A MathML box before its children (see `build_math`): a token done (None), else a container's element children and its font.
    #[inline(never)]
    fn math_open(&mut self, element: ElementId, c: &Computed, node: NodeId) -> Option<(Vec<ElementId>, Option<Arc<MathFont>>)> {
        let tag = self.dom[element].tag.clone();
        let font = self.math_font_of(c);
        let display = self.tree[node].style.display;
        // The computed values kept only for an operator that can stretch to an assembly, whose parts are text leaves in
        // them (security audit F6: each mo copied them).
        let computed = (tag == "mo" && self.may_assemble(element, font.as_deref())).then(|| Arc::new(c.clone()));
        self.math_built.insert(element, MathBuilt { node, font_size: c.font_size, font: font.clone(), display, math: None, computed });
        self.math_forget(element);
        let k = font.as_ref().map_or(0.0, |f| c.font_size / f.units_per_em as f64);
        let p = |constant: M| -> f32 { font.as_ref().map_or(0.0, |f| (f.get(constant) as f64 * k) as f32) };
        // A token: its text, white space collapsed and trimmed, a single letter of an mi in its italic form.
        if is_token(&tag) || !MATH_TAGS.contains(&tag.as_str()) && tag != "math" && tag != "mtable" {
            let mut text = self.token_text(element, &tag, c);
            // A large operator in display style: its variant at least DisplayOperatorMinHeight tall, centred on the math
            // axis (MathML Core §3.2.4.3).
            let (mut large, mut parts, mut large_width) = (None, Vec::new(), None);
            if tag == "mo"
                && !c.math_compact
                && let Some(f) = font.as_deref()
                && ops::large_op(&text)
                && !attribute_is(&self.dom, element, "largeop", "false")
            {
                let codepoint = ops::single_code_point(&text).unwrap();
                let stretched =
                    stretch(f, k, codepoint, f.get(M::DisplayOperatorMinHeight) as f64 * k, true, p(M::AxisHeight) as f64, UiMathKind::Token, false, self.math_budget_left());
                self.hold_assembly_glyphs(element, stretched.assembly_glyphs);
                text = stretched.text;
                large = Some(stretched.token);
                parts = stretched.parts;
                large_width = Some(stretched.width);
            }
            if !text.is_empty() {
                let leaf = self.text_leaf(&text, c);
                self.tree.add(node, &[leaf]);
                self.add_assembly_parts(node, &parts, c);
            }
            let token = large.unwrap_or_else(|| {
                let mut token = token_math(&text, c, font.as_deref(), k, UiMathKind::Token);
                // A radical stretches to its base's ink. At sizes with a
                // bitmap strike, use the same pixel grid as the sign.
                if self.dom[element].parent.is_some_and(|p| matches!(self.dom[p].tag.as_str(), "msqrt" | "mroot"))
                    && let Some(f) = font.as_deref()
                    && let Some(ch) = ops::single_code_point(&text)
                    && let Some((a, d)) = f.strike_ink(c.font_size, f.glyph(ch), (token.get(0) as f64, token.get(1) as f64))
                {
                    token.set(0, a as f32);
                    token.set(1, d as f32);
                }
                token
            });
            self.set_math(element, Some(node), token);
            self.math_metrics.insert(element, (token.get(0) as f64, token.get(1) as f64));
            if let Some(width) = large_width.or_else(|| self.text_width_of(&text, c)) {
                self.math_widths.insert(element, net_max(width, token.get(4) as f64) + self.box_extra(node));
            }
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
        // A radical's sign: how wide it lays out.
        let mut sign_width = Some(0.0);
        let math = match tag.as_str() {
            "mtable" => UiMath::new(UiMathKind::Table, F::NONE, &[p(M::AxisHeight)]),
            "mfrac" if count == 2 => self.fraction_math(element, c, node, &p),
            "msub" | "msup" | "msubsup" if count == if tag == "msubsup" { 3 } else { 2 } => {
                let kind = match tag.as_str() {
                    "msub" => UiMathKind::Sub,
                    "msup" => UiMathKind::Sup,
                    _ => UiMathKind::SubSup,
                };
                self.scripts_math(kind, c, &p, kids[in_flow[0]])
            }
            "munder" | "mover" | "munderover" if count == if tag == "munderover" { 3 } else { 2 } => {
                self.stretch_inline(element, &kids, &built, &in_flow);
                self.under_over_math(element, &tag, c, &p, &kids, &in_flow)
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
                let (base_ascent, base_descent) = self.radical_base_metrics(tag == "msqrt", &kids, &in_flow);
                // The sign (a token of √ in the radical's font, or of the variant it stretches to), then the overbar.
                let (sign, width) = self.radical_sign(element, c, font.as_deref(), k, (math.get(1) + math.get(0)) as f64 + base_ascent + base_descent);
                sign_width = width;
                self.tree.add(node, &[sign]);
                let bar = self.math_bar(c);
                self.tree.add(node, &[bar]);
                math
            }
            "mspace" => self.space_math(element, c),
            "mpadded" => {
                let math = self.padded_math(element, c);
                self.space_operators(element, &kids, &built, &in_flow, false);
                math
            }
            _ => row_math(&tag, display, sink),
        };
        if math.kind == UiMathKind::Row {
            self.space_operators(element, &kids, &built, &in_flow, tag == "math");
        }
        self.set_math(element, Some(node), math);
        let metrics = self.metrics_of(element, &math, &kids, &in_flow, node, font.as_deref(), k);
        self.math_metrics.insert(element, metrics);
        if let Some(width) = sign_width.and_then(|sign| self.width_of_math(&math, &kids, &built, &in_flow, sign)) {
            self.math_widths.insert(element, width + self.box_extra(node));
        }
        node
    }

    /// A token's text as the core lays it out: its width as the host measures it (each run in the face that draws it),
    /// rounded up to 64ths; None when the compiler measures no text.
    fn text_width_of(&self, text: &str, c: &Computed) -> Option<f64> {
        if text.is_empty() {
            return Some(0.0);
        }
        self.width_of(&self.face_of(c), c.font_size, text, c).map(ceil_unit)
    }

    /// A box's padding and border across, in points (a percentage counts nothing).
    fn box_extra(&self, node: NodeId) -> f64 {
        let style = &self.tree[node].style;
        points(style.padding.left) + points(style.padding.right) + style.border.left + style.border.right
    }

    /// A MathML box's content width from its children's margin boxes, as the core's layouts compute it
    /// (flex/pass/math.rs: a row, a fraction, scripts, under and over, a radical, a space, a padded box); None when a
    /// child's is not known here (a table, a box not of MathML).
    fn width_of_math(&self, math: &UiMath, kids: &[ElementId], built: &[NodeId], in_flow: &[usize], sign: f64) -> Option<f64> {
        let mut widths = Vec::with_capacity(in_flow.len());
        for &i in in_flow {
            let margin = self.tree[built[i]].style.margin;
            widths.push(*self.math_widths.get(&kids[i])? + points(margin.left) + points(margin.right));
        }
        let p = |i: usize| math.get(i) as f64;
        let has = |flag: u32| math.flags & flag != 0;
        // Added up from 0 as the C# does (Rust's float sum starts at -0).
        let row = widths.iter().fold(0.0, |sum, width| sum + width);
        Some(match (math.kind, widths.len()) {
            (UiMathKind::Fraction, 2) => net_max(widths[0], widths[1]),
            (UiMathKind::Sub | UiMathKind::Sup, 2) | (UiMathKind::SubSup, 3) => scripts_width(math, &widths),
            (UiMathKind::Under | UiMathKind::Over, 2) | (UiMathKind::UnderOver, 3) => under_over_width(math, &widths),
            (UiMathKind::Sqrt, _) => sign + row,
            (UiMathKind::Root, 2) => net_max(p(3), 0.0) + widths[1] + net_max(p(4), -widths[1]) + sign + widths[0],
            (UiMathKind::Space, _) => net_max(p(0), 0.0),
            (UiMathKind::Padded, _) => {
                if has(F::AUTO_WIDTH) {
                    row
                } else {
                    net_max(p(0), 0.0)
                }
            }
            (UiMathKind::Table, _) => return None,
            _ => row,
        })
    }

    /// MathML Core §3.4.2, as Blink lays out under and over scripts: the children that are operators stretchy along the
    /// inline axis stretch to the widest of the others' boxes (their margins left out), or to nothing when all of them
    /// stretch; all are left as they are when a width is not known here. As Blink: third_party/blink/renderer/core/layout/mathml/math_under_over_layout_algorithm.cc @158.0.8127.100.
    fn stretch_inline(&mut self, owner: ElementId, kids: &[ElementId], built: &[NodeId], in_flow: &[usize]) {
        let stretchy: Vec<(usize, u32, String)> =
            in_flow.iter().filter_map(|&i| self.inline_stretchy(kids, i).map(|(codepoint, text)| (i, codepoint, text))).collect();
        if stretchy.is_empty() {
            return;
        }
        let mut target = 0.0;
        for &i in in_flow {
            if stretchy.iter().any(|s| s.0 == i) {
                continue;
            }
            match self.math_widths.get(&kids[i]) {
                Some(&width) => target = net_max(target, width),
                None => return,
            }
        }
        for (index, codepoint, text) in stretchy {
            let mo = kids[index];
            let core = self.math_built[&mo].clone();
            let Some(font) = core.font.as_deref() else { continue };
            let k = core.font_size / font.units_per_em as f64;
            let stretched = stretch(font, k, codepoint, target, false, 0.0, UiMathKind::Token, true, self.math_budget_left());
            self.hold_assembly_glyphs(owner, stretched.assembly_glyphs);
            // Its node when this pass built it (a kept one's node is the page's, which the C# would change in place).
            let node = (core.node == built[index]).then_some(core.node);
            if let Some(node) = node
                && stretched.text != text
                && let [leaf] = self.tree[node].children[..]
                && self.tree[leaf].text.is_some()
            {
                self.tree[leaf].text = Some(stretched.text.clone());
                if let Some(c) = core.computed.as_deref() {
                    self.add_assembly_parts(node, &stretched.parts, c);
                }
            }
            let token = stretched.token;
            self.set_math(mo, node, token);
            self.math_metrics.insert(mo, (token.get(0) as f64, token.get(1) as f64));
            self.math_widths.insert(mo, net_max(stretched.width, token.get(4) as f64) + self.box_extra(built[index]));
        }
    }

    /// An `mo` child that stretches along the inline axis: its code point and its text. MathML Core §3.2.4: its
    /// stretchy attribute, else Blink's dictionary in its form (its form attribute, else its place among its element
    /// siblings: first of several prefix, last postfix, infix otherwise, as Blink's `ComputeDictionaryCategory`).
    fn inline_stretchy(&self, kids: &[ElementId], i: usize) -> Option<(u32, String)> {
        let mo = kids[i];
        if self.dom[mo].tag != "mo" || !self.math_built.get(&mo).and_then(|b| b.math).is_some_and(|m| m.kind == UiMathKind::Token) {
            return None;
        }
        let text = collapse(&text_content(&self.dom, mo)).trim().to_string();
        let codepoint = ops::single_code_point(&text).filter(|&c| ops::inline_axis(c))?;
        let stretchy = if attribute_is(&self.dom, mo, "stretchy", "true") {
            true
        } else if attribute_is(&self.dom, mo, "stretchy", "false") {
            false
        } else {
            let (form, explicit) = match self.dom[mo].attr("form").map(|f| super::lower_invariant(f.trim())).as_deref() {
                Some("prefix") => (OperatorForm::Prefix, true),
                Some("postfix") => (OperatorForm::Postfix, true),
                Some("infix") => (OperatorForm::Infix, true),
                _ if i == 0 && kids.len() > 1 => (OperatorForm::Prefix, false),
                _ if i > 0 && i == kids.len() - 1 => (OperatorForm::Postfix, false),
                _ => (OperatorForm::Infix, false),
            };
            ops::inline_stretchy(codepoint, form, explicit)
        };
        stretchy.then_some((codepoint, text))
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
            UiMathKind::Fraction if parts.len() == 2 => fraction_metrics(math, parts[0], parts[1]),
            UiMathKind::Sub | UiMathKind::Sup | UiMathKind::SubSup if parts.len() >= 2 => scripts_metrics(math, &parts),
            UiMathKind::Under | UiMathKind::Over | UiMathKind::UnderOver if parts.len() >= 2 => under_over_metrics(math, &parts),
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
            UiMathKind::Table => self.table_metrics(element, font.map_or(0.0, |f| f.x_height as f64 * k), math),
            _ => row(&parts),
        }
    }

    /// A table's ascent and descent: its rows' heights (each its cells' content around their baselines, and the cells'
    /// 0.5ex `padding`s), its middle on the axis.
    fn table_metrics(&self, element: ElementId, padding: f64, math: &UiMath) -> (f64, f64) {
        let p = |i: usize| math.get(i) as f64;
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

    /// A fraction's layout: its rule's thickness (linethickness, the font's by default) and its shifts and gaps; a stack's
    /// when the rule is 0, a fraction's with its bar otherwise (the bar added to `node`).
    fn fraction_math(&mut self, element: ElementId, c: &Computed, node: NodeId, p: &dyn Fn(M) -> f32) -> UiMath {
        // The display style's constant, or the text style's.
        let styled = |display: M, text: M| p(if c.math_compact { text } else { display });
        let default_thickness = p(M::FractionRuleThickness) as f64;
        let thickness = net_max(
            0.0,
            math_length(self.dom[element].attr("linethickness"), c.font_size, true, default_thickness).unwrap_or(default_thickness),
        );
        if thickness == 0.0 {
            return UiMath::new(
                UiMathKind::Fraction,
                F::STACK,
                &[
                    0.0,
                    styled(M::StackTopDisplayStyleShiftUp, M::StackTopShiftUp),
                    styled(M::StackDisplayStyleGapMin, M::StackGapMin),
                    styled(M::StackBottomDisplayStyleShiftDown, M::StackBottomShiftDown),
                    0.0,
                    p(M::AxisHeight),
                ],
            );
        }
        let math = UiMath::new(
            UiMathKind::Fraction,
            F::NONE,
            &[
                thickness as f32,
                styled(M::FractionNumeratorDisplayStyleShiftUp, M::FractionNumeratorShiftUp),
                styled(M::FractionNumDisplayStyleGapMin, M::FractionNumeratorGapMin),
                styled(M::FractionDenominatorDisplayStyleShiftDown, M::FractionDenominatorShiftDown),
                styled(M::FractionDenomDisplayStyleGapMin, M::FractionDenominatorGapMin),
                p(M::AxisHeight),
            ],
        );
        let bar = self.math_bar(c);
        self.tree.add(node, &[bar]);
        math
    }

    /// An under/over layout (munder, mover, munderover, its children in flow counted): in compact style over a base whose
    /// limits move (a sum inline), its scripts' layout; otherwise its shifts and gaps, flags and attachments.
    fn under_over_math(&self, element: ElementId, tag: &str, c: &Computed, p: &dyn Fn(M) -> f32, kids: &[ElementId], in_flow: &[usize]) -> UiMath {
        let base = kids[in_flow[0]];
        let core = self.core_operator_text(base);
        let kind = match tag {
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
            self.scripts_math(scripts, c, p, base)
        } else {
            let largeop = core.as_deref().is_some_and(ops::large_op);
            // A base stretched along the inline axis keeps its scripts as a stretch stack (MathML Core §3.4.2.1,
            // Blink's GetUnderOverVerticalParameters): limits, of the StretchStack constants (third_party/blink/renderer/core/layout/mathml/math_under_over_layout_algorithm.cc @158.0.8127.100).
            let stretched = !largeop && self.inline_stretchy(kids, in_flow[0]).is_some();
            let (flags, top) = self.under_over_flags(element, tag, largeop, stretched, kids[in_flow[in_flow.len() - 1]]);
            let italic = if largeop { self.italic_correction_of(base) } else { 0.0 };
            let [below_shift, below_gap, below_extra, above_shift, above_gap, above_extra] = limit_shifts(p, largeop, stretched);
            let accent_base = p(M::AccentBaseHeight);
            UiMath::new(kind, flags, &[below_shift, below_gap, below_extra, above_shift, above_gap, above_extra, accent_base, italic, top])
        }
    }

    /// An under/over layout's flags (a large operator's, limits, accents) and its over script's top accent attachment
    /// (`over`, its last child in flow, a token with a top accent; 0 otherwise).
    fn under_over_flags(&self, element: ElementId, tag: &str, largeop: bool, stretched: bool, over: ElementId) -> (u32, f32) {
        let limits = largeop || stretched;
        let accent = tag != "munder" && attribute_is(&self.dom, element, "accent", "true");
        let accent_under = tag != "mover" && attribute_is(&self.dom, element, "accentunder", "true");
        let mut flags = if largeop { F::LARGE_OP_BASE } else { F::NONE }
            | if limits { F::UNDER_LIMIT | F::OVER_LIMIT } else { F::NONE }
            | if accent { F::ACCENT } else { F::NONE }
            | if accent_under { F::ACCENT_UNDER } else { F::NONE };
        let mut top = 0.0f32;
        if tag != "munder"
            && let Some(over) = self.math_built.get(&over).and_then(|b| b.math)
            && over.kind == UiMathKind::Token
            && over.flags & F::TOP_ACCENT != 0
        {
            top = over.get(3);
            flags |= F::TOP_ACCENT;
        }
        (flags, top)
    }

    /// The ascent and descent of a radical's base: a square root's children as a row, a root's first child.
    fn radical_base_metrics(&self, sqrt: bool, kids: &[ElementId], in_flow: &[usize]) -> (f64, f64) {
        if !sqrt {
            return self.metrics_of_element(kids[in_flow[0]]);
        }
        (
            linq_max(in_flow.iter().map(|&i| self.metrics_of_element(kids[i]).0)),
            linq_max(in_flow.iter().map(|&i| self.metrics_of_element(kids[i]).1)),
        )
    }

    /// A radical's sign: a token of √ in the radical's font, or of the variant it stretches to (`height`, the rule, the
    /// gap and the base's ink), its assembly's glyphs held; its box and how wide it lays out.
    fn radical_sign(&mut self, element: ElementId, c: &Computed, font: Option<&MathFont>, k: f64, height: f64) -> (NodeId, Option<f64>) {
        let mut surd_text = "√".to_string();
        let mut surd = token_math(&surd_text, c, font, k, UiMathKind::Surd);
        let mut parts = Vec::new();
        let mut sign_width = self.text_width_of(&surd_text, c);
        if let Some(f) = font {
            let stretched = stretch(f, k, 0x221A, height, false, 0.0, UiMathKind::Surd, false, self.math_budget_left());
            self.hold_assembly_glyphs(element, stretched.assembly_glyphs);
            (surd_text, surd, parts) = (stretched.text, stretched.token, stretched.parts);
            // Unstretched, a radical's sign is as wide as its widest variant; stretched, as its variant (or its
            // assembly).
            if !stretched.stretched {
                let glyph = f.glyph(0x221A);
                let mut preferred = f.preferred_width(glyph) as f64 * k;
                if let Some((a, d)) = f.strike_ink(c.font_size, glyph, (surd.get(0) as f64, surd.get(1) as f64)) {
                    surd.set(0, a as f32);
                    surd.set(1, d as f32);
                    preferred = preferred.round();
                }
                surd.set(4, preferred as f32);
            }
            sign_width = Some(net_max(stretched.width, surd.get(4) as f64));
        }
        let mut sign = Node::new(UiStyle { display: UiDisplay::Math, ..UiStyle::initial() });
        sign.name = Some(shared_name("#radical"));
        let sign = self.tree.add_node(sign);
        let leaf = self.text_leaf(&surd_text, c);
        self.tree.add(sign, &[leaf]);
        self.add_assembly_parts(sign, &parts, c);
        self.tree[sign].math = Some(Box::new(surd));
        (sign, sign_width)
    }

    /// An mspace's layout: its width, height and depth (those two not below 0).
    fn space_math(&self, element: ElementId, c: &Computed) -> UiMath {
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

    /// An mpadded's layout: its width, height, depth (each auto when not given), lspace and voffset.
    fn padded_math(&self, element: ElementId, c: &Computed) -> UiMath {
        let length = |name: &str| math_length(self.dom[element].attr(name), c.font_size, false, 0.0);
        let (width, height, depth) = (length("width"), length("height"), length("depth"));
        let flags = if width.is_none() { F::AUTO_WIDTH } else { 0 }
            | if height.is_none() { F::AUTO_HEIGHT } else { 0 }
            | if depth.is_none() { F::AUTO_DEPTH } else { 0 };
        UiMath::new(
            UiMathKind::Padded,
            flags,
            &[
                net_max(0.0, width.unwrap_or(0.0)) as f32,
                net_max(0.0, height.unwrap_or(0.0)) as f32,
                net_max(0.0, depth.unwrap_or(0.0)) as f32,
                net_max(0.0, length("lspace").unwrap_or(0.0)) as f32,
                length("voffset").unwrap_or(0.0) as f32,
            ],
        )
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
    /// An assembly's glyphs after its first (see [`StretchedPart`]): each a token of its own ("#part", no wide) after
    /// the operator's text, in its computed values.
    fn add_assembly_parts(&mut self, node: NodeId, parts: &[StretchedPart], c: &Computed) {
        for part in parts {
            let mut style = UiStyle { display: UiDisplay::Math, width: UiLength::Points(0.0), ..UiStyle::initial() };
            let margin = style.margin;
            style.margin =
                UiEdgeLengths::new(UiLength::Points(part.margin_left), margin.top, UiLength::Points(part.margin_right), margin.bottom);
            let mut glyph = Node::new(style);
            glyph.name = Some(shared_name("#part"));
            glyph.math = Some(Box::new(part.token));
            let glyph = self.tree.add_node(glyph);
            let leaf = self.text_leaf(&part.text, c);
            self.tree.add(glyph, &[leaf]);
            self.tree.add(node, &[glyph]);
        }
    }

    fn math_bar(&mut self, c: &Computed) -> NodeId {
        let rgba = if c.visible { super::build::fade(c.color, c.group_opacity()) } else { 0 };
        let mut bar = Node::new(UiStyle { display: UiDisplay::Math, rgba, ..UiStyle::initial() });
        bar.name = Some(shared_name("#bar"));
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

    /// `core_operator` `depth` below where it was asked: none deeper than `build` goes (a tree scripts made). Each
    /// element's is kept (`math_core`): a row asked it of its children, then its parent of it, each walking again all that
    /// is below them, and `space_like` likewise: cubic for a chain of rows over many siblings (the audit's counter-check of
    /// 2026-11-25, N5: 2,000 nested mrow compiled in 9.7 s). Asked once the element's subtree is built, it holds until an
    /// element of it is built again (`math_forget`). The depth bound is never reached under a tree the parser or a script
    /// made (at most 514 deep: html::MAX_DEPTH, html::insert_capped), so what is kept is what any depth would find.
    fn core_operator_at(&self, element: ElementId, depth: usize) -> Option<ElementId> {
        if depth > super::build::MAX_BUILD_DEPTH {
            return None;
        }
        if let Some(&known) = self.math_core.borrow().get(&element) {
            return known;
        }
        let found = self.find_core_operator(element, depth);
        self.math_core.borrow_mut().insert(element, found);
        found
    }

    /// An element built (again): what was kept about it and its ancestors (`core_operator_at`), which counted it in flow
    /// or not, forgotten. It climbs while something is kept: an ancestor's was found through each element between.
    fn math_forget(&self, element: ElementId) {
        let mut core = self.math_core.borrow_mut();
        let mut space = self.math_space_like.borrow_mut();
        if core.is_empty() && space.is_empty() {
            return;
        }
        core.remove(&element);
        space.remove(&element);
        let mut at = self.dom[element].parent;
        while let Some(parent) = at {
            let kept = core.remove(&parent).is_some() | space.remove(&parent).is_some();
            if !kept {
                break;
            }
            at = self.dom[parent].parent;
        }
    }

    fn find_core_operator(&self, element: ElementId, depth: usize) -> Option<ElementId> {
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

    /// `space_like` `depth` below where it was asked: nothing deeper than `build` goes is (a tree scripts made). Each
    /// element's is kept (`math_space_like`), as `core_operator_at` says.
    fn space_like_at(&self, element: ElementId, depth: usize) -> bool {
        if depth > super::build::MAX_BUILD_DEPTH {
            return false;
        }
        if let Some(&known) = self.math_space_like.borrow().get(&element) {
            return known;
        }
        let found = match self.dom[element].tag.as_str() {
            "mtext" | "mspace" => true,
            "mrow" | "mstyle" | "mphantom" | "mpadded" | "maction" => {
                self.dom[element].children.iter().filter(|&&ch| !self.dom[ch].is_text() && self.in_flow(ch)).all(|&ch| self.space_like_at(ch, depth + 1))
            }
            _ => false,
        };
        self.math_space_like.borrow_mut().insert(element, found);
        found
    }

    /// An operator's form: its form attribute, else prefix first and postfix last in a row of more than one child
    /// (`counted`, those not space-like), else infix.
    fn operator_form(&self, mo: ElementId, i: usize, counted: &[usize]) -> OperatorForm {
        match self.dom[mo].attr("form").map(|f| super::lower_invariant(f.trim())).as_deref() {
            Some("prefix") => OperatorForm::Prefix,
            Some("postfix") => OperatorForm::Postfix,
            Some("infix") => OperatorForm::Infix,
            _ if counted.len() > 1 && counted[0] == i => OperatorForm::Prefix,
            _ if counted.len() > 1 && counted[counted.len() - 1] == i => OperatorForm::Postfix,
            _ => OperatorForm::Infix,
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
            let form = self.operator_form(mo, i, &counted);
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
            add_operator_space(&mut self.tree[built[i]].style, lspace, rspace);
        }
        // MathML Core §3.3.1.1: the fences stretch to the ink of the row's other children, symmetric about the math axis;
        // as wide as their widest variant whatever they stretch to (Edge 158).
        let stretchy: HashSet<usize> = fences.iter().map(|f| f.0).collect();
        let others: Vec<(f64, f64)> = in_flow.iter().filter(|i| !stretchy.contains(i)).map(|&i| self.metrics_of_element(kids[i])).collect();
        let ink = (!others.is_empty()).then(|| (linq_max(others.iter().map(|m| m.0)), linq_max(others.iter().map(|m| m.1))));
        for fence in fences {
            self.stretch_fence(row, fence, built, ink);
        }
    }

    /// A row's fence stretched to the ink of the row's other children (`ink`, their ascent and descent; None when it has
    /// none), symmetric about the math axis; as wide as its widest variant whatever it stretches to (Edge 158).
    fn stretch_fence(&mut self, row: ElementId, fence: (usize, ElementId, String), built: &[NodeId], ink: Option<(f64, f64)>) {
        let (index, mo, text) = fence;
        let core = self.math_built[&mo].clone();
        let (Some(font), Some(codepoint)) = (core.font.as_deref(), ops::single_code_point(&text)) else { return };
        let k = core.font_size / font.units_per_em as f64;
        let axis = font.get(M::AxisHeight) as f64 * k;
        let target = ink.map_or(0.0, |(ascent, descent)| 2.0 * net_max(ascent - axis, descent + axis));
        let stretched = stretch(font, k, codepoint, target, true, axis, UiMathKind::Token, false, self.math_budget_left());
        self.hold_assembly_glyphs(row, stretched.assembly_glyphs);
        let (glyph, mut token) = (stretched.text, stretched.token);
        token.set(4, (font.preferred_width(font.glyph(codepoint)) as f64 * k) as f32);
        // Its node when this pass built it (a kept one's node is the page's, which the C# would change in place).
        let node = (core.node == built[index]).then_some(core.node);
        if let Some(node) = node
            && glyph != text
            && let [leaf] = self.tree[node].children[..]
            && self.tree[leaf].text.is_some()
        {
            self.tree[leaf].text = Some(glyph);
            if let Some(c) = core.computed.as_deref() {
                self.add_assembly_parts(node, &stretched.parts, c);
            }
        }
        self.set_math(mo, node, token);
        self.math_metrics.insert(mo, (token.get(0) as f64, token.get(1) as f64));
        self.math_widths.insert(mo, net_max(stretched.width, token.get(4) as f64) + self.box_extra(built[index]));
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
