//! CSS Color 4 and 5's functions as Chromium computes them for display, ported from the C# `Css/CssColor.cs`: rgb(),
//! hsl(), hwb(), lab(), lch(), oklab(), oklch(), color() (srgb, srgb-linear, display-p3, xyz), color-mix(), the relative
//! syntax (`oklch(from … l c h)`) and calc() in a channel. A colour is kept in floating point (gamma-encoded sRGB, 0..1,
//! out of gamut allowed) until it is packed: Chromium clips each channel to sRGB then, as here.

use crate::html::is_white;
use crate::number::parse_double;
use std::collections::HashMap;

/// A colour in gamma-encoded sRGB (channels 0..1, out of gamut allowed) with its alpha.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rgb {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
}

fn rgb(r: f64, g: f64, b: f64, a: f64) -> Rgb {
    Rgb { r, g, b, a }
}

type Named<'a> = &'a dyn Fn(&str) -> Option<u32>;
type Bound = HashMap<&'static str, f64>;

// .NET's Math.Max, Math.Min, Math.Clamp and Math.Sign on doubles (NaN and signed zeros as .NET has them).
fn max(a: f64, b: f64) -> f64 {
    if a > b {
        return a;
    }
    if a.is_nan() {
        return a;
    }
    if a == b {
        if b.is_sign_negative() { a } else { b }
    } else {
        b
    }
}

fn min(a: f64, b: f64) -> f64 {
    if a < b {
        return a;
    }
    if a.is_nan() {
        return a;
    }
    if a == b {
        if a.is_sign_negative() { a } else { b }
    } else {
        b
    }
}

fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

fn sign(v: f64) -> f64 {
    if v > 0.0 {
        1.0
    } else if v < 0.0 {
        -1.0
    } else {
        0.0
    }
}

/// How many colours nest in one another (color-mix(), the relative syntax's origin): a colour inside 99
/// others is read, inside 100 it is not a colour. Blink has no bound of its own (ConsumeColor recurses: Edge 158 reads
/// 3,000 nested color-mix() and its renderer dies at 10,000); this is its bound on math (`values::MAX_MATH_DEPTH`), past
/// any page, so that a page nesting a million is read on a stack of 1 MiB (audit of 2026-11-25, C1).
pub const MAX_COLOR_DEPTH: usize = crate::values::MAX_MATH_DEPTH;

thread_local! {
    /// The colours `try_parse` is reading on this thread, the outer one first.
    static NESTED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// One more colour being read (`NESTED`), until dropped; None past `MAX_COLOR_DEPTH`.
struct Nested;

impl Nested {
    /// The colour entered and how many are being read with it (1 for the outer one).
    fn enter() -> Option<(Nested, usize)> {
        NESTED.with(|n| (n.get() < MAX_COLOR_DEPTH).then(|| {
            n.set(n.get() + 1);
            (Nested, n.get())
        }))
    }
}

/// Whether the parentheses of `value` nest deeper than `most`.
fn nests_deeper(value: &str, most: usize) -> bool {
    let mut depth = 0usize;
    for b in value.bytes() {
        if b == b'(' {
            depth += 1;
            if depth > most {
                return true;
            }
        } else if b == b')' {
            depth = depth.saturating_sub(1);
        }
    }
    false
}

impl Drop for Nested {
    fn drop(&mut self) {
        NESTED.with(|n| n.set(n.get() - 1));
    }
}

/// `value` (lower case) as sRGB; `named` resolves a named or system colour, hex and the keywords (straight
/// 0xRRGGBBAA). None for what is not a colour or what needs the element (currentcolor inside a function), or for one
/// nested past `MAX_COLOR_DEPTH`.
pub fn try_parse(value: &str, named: Named) -> Option<Rgb> {
    let (_nested, depth) = Nested::enter()?;
    let value = value.trim_matches(is_white);
    // The outer colour: parentheses deeper than any colour can nest them (MAX_COLOR_DEPTH colours, the math of a channel
    // MAX_MATH_DEPTH deep) are no colour, found in one pass rather than after reading the text again at each of
    // MAX_COLOR_DEPTH levels (a colour of 2 MB took 5 s).
    if depth == 1 && nests_deeper(value, MAX_COLOR_DEPTH + crate::values::MAX_MATH_DEPTH) {
        return None;
    }
    if let Some(packed) = named(value) {
        return Some(unpack(packed));
    }
    let open = value.find('(')?;
    if open == 0 || !value.ends_with(')') {
        return None;
    }
    let function = &value[..open];
    let inner = &value[open + 1..value.len() - 1];
    if function == "color-mix" {
        return mix(inner, named);
    }
    let mut args = tokens(inner);
    // The relative syntax: from <origin>, then the channels, in which the origin's channels are keywords.
    let mut bound: Option<Bound> = None;
    if args.len() > 1 && args[0] == "from" {
        let origin = try_parse(&args[1], named)?;
        args.drain(0..2);
        let space = if function == "color" && !args.is_empty() { args[0].clone() } else { function.to_string() };
        bound = Some(channels(origin, &space)?);
    }
    let bound = bound.as_ref();
    if function == "color" {
        if args.is_empty() {
            return None;
        }
        let space = args.remove(0);
        let (c, alpha) = components(&args, bound, [1.0, 1.0, 1.0], -1)?;
        return from_space(&space, c[0], c[1], c[2], alpha);
    }
    match function {
        "rgb" | "rgba" => {
            let (c, alpha) = components(&args, bound, [255.0, 255.0, 255.0], -1)?;
            Some(rgb(c[0] / 255.0, c[1] / 255.0, c[2] / 255.0, alpha))
        }
        "hsl" | "hsla" => {
            let (c, alpha) = components(&args, bound, [0.0, 100.0, 100.0], 0)?;
            Some(hsl(c[0], c[1] / 100.0, c[2] / 100.0, alpha))
        }
        "hwb" => {
            let (c, alpha) = components(&args, bound, [0.0, 100.0, 100.0], 0)?;
            Some(hwb(c[0], c[1] / 100.0, c[2] / 100.0, alpha))
        }
        "lab" => {
            let (c, alpha) = components(&args, bound, [100.0, 125.0, 125.0], -1)?;
            from_space("lab", c[0], c[1], c[2], alpha)
        }
        "lch" => {
            let (c, alpha) = components(&args, bound, [100.0, 150.0, 0.0], 2)?;
            from_space("lch", c[0], c[1], c[2], alpha)
        }
        "oklab" => {
            let (c, alpha) = components(&args, bound, [1.0, 0.4, 0.4], -1)?;
            from_space("oklab", c[0], c[1], c[2], alpha)
        }
        "oklch" => {
            let (c, alpha) = components(&args, bound, [1.0, 0.4, 0.0], 2)?;
            from_space("oklch", c[0], c[1], c[2], alpha)
        }
        _ => None,
    }
}

/// The colour as straight 0xRRGGBBAA, each channel clipped to sRGB and rounded (as Chromium paints it).
pub fn pack(c: Rgb) -> u32 {
    (byte(c.r * 255.0) as u32) << 24 | (byte(c.g * 255.0) as u32) << 16 | (byte(c.b * 255.0) as u32) << 8 | byte(c.a * 255.0) as u32
}

fn byte(v: f64) -> u8 {
    if v.is_nan() { 0 } else { clamp(v.round(), 0.0, 255.0) as u8 }
}

fn unpack(rgba: u32) -> Rgb {
    rgb((rgba >> 24) as f64 / 255.0, ((rgba >> 16) & 0xFF) as f64 / 255.0, ((rgba >> 8) & 0xFF) as f64 / 255.0, (rgba & 0xFF) as f64 / 255.0)
}

/// The arguments: split at white space, commas and the slash before alpha (kept as "/"), outside parentheses.
fn tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start: Option<usize> = None;
    let chars: Vec<(usize, char)> = text.char_indices().chain(std::iter::once((text.len(), ' '))).collect();
    for &(i, c) in &chars {
        if c == '(' {
            depth += 1;
        } else if c == ')' {
            depth -= 1;
        }
        let separator = depth == 0 && (is_white(c) || c == ',' || c == '/');
        if separator {
            if let Some(s) = start {
                out.push(text[s..i].to_string());
            }
            start = None;
            if c == '/' {
                out.push("/".into());
            }
        } else if start.is_none() {
            start = Some(i);
        }
    }
    out
}

/// Three channels and an optional alpha; a percentage is of `scale` (0 for none allowed), the channel at `hue` an angle.
fn components(args: &[String], bound: Option<&Bound>, scale: [f64; 3], hue: i32) -> Option<([f64; 3], f64)> {
    let mut values = [0.0; 3];
    let mut alpha = bound.map_or(1.0, |b| b.get("alpha").copied().unwrap_or(1.0));
    let channels: Vec<&String> = args.iter().filter(|a| *a != "/").collect();
    let slash = args.iter().position(|a| a == "/");
    if channels.len() < 3 || channels.len() > 4 || (channels.len() == 4 && slash.is_none() && args.iter().any(|a| a == "/")) {
        return None;
    }
    for i in 0..3 {
        let is_hue = i as i32 == hue;
        values[i] = number(channels[i], bound, if is_hue { 0.0 } else { scale[i] }, is_hue)?;
    }
    if channels.len() == 4 {
        alpha = number(channels[3], bound, 1.0, false)?;
    }
    Some((values, clamp(alpha, 0.0, 1.0)))
}

/// A channel: none (0), a number, a percentage of the scale, an angle (a hue), a keyword of the origin's, or calc().
fn number(text: &str, bound: Option<&Bound>, scale: f64, angle: bool) -> Option<f64> {
    if text == "none" {
        return Some(0.0);
    }
    let (n, unit) = calc(text, bound)?;
    match unit.as_str() {
        "" => Some(n),
        "%" if scale > 0.0 => Some(n / 100.0 * scale),
        "deg" | "grad" | "rad" | "turn" if angle => Some(match unit.as_str() {
            "grad" => n * 0.9,
            "rad" => n * 180.0 / std::f64::consts::PI,
            "turn" => n * 360.0,
            _ => n,
        }),
        _ => None,
    }
}

/// A number with its unit, or a calc(), min(), max() or clamp() of numbers of one unit and the origin's channels; no
/// deeper than Blink reads CSS math (`values::MAX_MATH_DEPTH`, the same parser in Blink for a channel as for a length).
fn calc(text: &str, bound: Option<&Bound>) -> Option<(f64, String)> {
    let s: Vec<char> = text.chars().collect();
    let mut at = 0;
    let Term { value, unit, .. } = sum(&s, &mut at, bound, 0)?;
    (at == s.len() && value.is_finite()).then_some((value, unit))
}

/// A value of a channel's math, and whether Blink keeps it as an operation rather than one literal (an origin's channel,
/// a min(), max() or clamp() of percentages, anything made from one): each step of a chain that gives one adds a level.
struct Term {
    value: f64,
    unit: String,
    operation: bool,
}

/// A chain's next step at `chain` levels: one more when it is kept as an operation, back to where the chain starts
/// (`depth` + 1) when it is simplified; None past the bound (Blink's ParseAdditiveValueExpression).
fn chained(term: Term, chain: &mut usize, depth: usize) -> Option<Term> {
    *chain = if term.operation { *chain + 1 } else { depth + 1 };
    (*chain <= crate::values::MAX_MATH_DEPTH).then_some(term)
}

fn skip(s: &[char], at: &mut usize) {
    while *at < s.len() && is_white(s[*at]) {
        *at += 1;
    }
}

fn sum(s: &[char], at: &mut usize, bound: Option<&Bound>, depth: usize) -> Option<Term> {
    let mut left = product(s, at, bound, depth)?;
    let mut chain = depth + 1;
    loop {
        skip(s, at);
        if *at >= s.len() || !matches!(s[*at], '+' | '-') {
            return Some(left);
        }
        let op = s[*at];
        *at += 1;
        let right = product(s, at, bound, depth)?;
        if left.unit != right.unit && !(left.value == 0.0 && left.unit.is_empty()) && !(right.value == 0.0 && right.unit.is_empty()) {
            return None;
        }
        let unit = if left.unit.is_empty() { right.unit } else { left.unit };
        let value = if op == '+' { left.value + right.value } else { left.value - right.value };
        left = chained(Term { value, unit, operation: left.operation || right.operation }, &mut chain, depth)?;
    }
}

fn product(s: &[char], at: &mut usize, bound: Option<&Bound>, depth: usize) -> Option<Term> {
    let mut left = factor(s, at, bound, depth)?;
    let mut chain = depth + 1;
    loop {
        skip(s, at);
        if *at >= s.len() || !matches!(s[*at], '*' | '/') {
            return Some(left);
        }
        let op = s[*at];
        *at += 1;
        let right = factor(s, at, bound, depth)?;
        let operation = left.operation || right.operation;
        let (value, unit) = if op == '*' {
            if !left.unit.is_empty() && !right.unit.is_empty() {
                return None;
            }
            (left.value * right.value, if left.unit.is_empty() { right.unit } else { left.unit })
        } else {
            if !right.unit.is_empty() || right.value == 0.0 {
                return None;
            }
            (left.value / right.value, left.unit)
        };
        left = chained(Term { value, unit, operation }, &mut chain, depth)?;
    }
}

fn factor(s: &[char], at: &mut usize, bound: Option<&Bound>, depth: usize) -> Option<Term> {
    skip(s, at);
    if *at >= s.len() {
        return None;
    }
    if s[*at] == '(' {
        *at += 1;
        if depth + 1 > crate::values::MAX_MATH_DEPTH {
            return None;
        }
        let r = sum(s, at, bound, depth + 1)?;
        skip(s, at);
        if *at >= s.len() || s[*at] != ')' {
            return None;
        }
        *at += 1;
        return Some(r);
    }
    let start = *at;
    while *at < s.len() && (s[*at].is_ascii_alphabetic() || (s[*at] == '-' && *at == start && *at + 1 < s.len() && s[*at + 1].is_ascii_alphabetic())) {
        *at += 1;
    }
    let word: String = s[start..*at].iter().collect();
    if !word.is_empty() {
        if *at < s.len() && s[*at] == '(' {
            *at += 1;
            if depth + 1 > crate::values::MAX_MATH_DEPTH {
                return None;
            }
            let mut items: Vec<Term> = Vec::new();
            loop {
                let item = sum(s, at, bound, depth + 1)?;
                items.push(item);
                skip(s, at);
                if *at < s.len() && s[*at] == ',' {
                    *at += 1;
                    continue;
                }
                if *at < s.len() && s[*at] == ')' {
                    *at += 1;
                    break;
                }
                return None;
            }
            if items.iter().any(|i| i.unit != items[0].unit) {
                return None;
            }
            let unit = items[0].unit.clone();
            // Blink simplifies a comparison of numbers or angles to its result, not one of percentages.
            let operation = items.iter().any(|i| i.operation) || unit == "%";
            // Enumerable.Min and Max: NaN wins.
            let pick = |less: bool| {
                let mut v = items[0].value;
                for x in items[1..].iter().map(|i| i.value) {
                    if x.is_nan() || v.is_nan() {
                        v = f64::NAN;
                    } else if (less && x < v) || (!less && x > v) {
                        v = x;
                    }
                }
                v
            };
            let value = match word.as_str() {
                "calc" if items.len() == 1 => return items.pop(),
                "min" => pick(true),
                "max" => pick(false),
                "clamp" if items.len() == 3 => max(items[0].value, min(items[1].value, items[2].value)),
                _ => return None,
            };
            return Some(Term { value, unit, operation });
        }
        // An origin's channel: not known when Blink parses, so an operation.
        return bound.and_then(|b| b.get(word.as_str()).copied()).map(|value| Term { value, unit: String::new(), operation: true });
    }
    // A number, its exponent, its unit.
    if *at < s.len() && matches!(s[*at], '+' | '-') {
        *at += 1;
    }
    while *at < s.len() && (s[*at].is_ascii_digit() || s[*at] == '.') {
        *at += 1;
    }
    if *at < s.len() && matches!(s[*at], 'e' | 'E') && *at + 1 < s.len() && (s[*at + 1].is_ascii_digit() || matches!(s[*at + 1], '+' | '-')) {
        *at += 2;
        while *at < s.len() && s[*at].is_ascii_digit() {
            *at += 1;
        }
    }
    let number: String = s[start..*at].iter().collect();
    let value = parse_double(&number)?;
    let unit_start = *at;
    while *at < s.len() && (s[*at].is_ascii_alphabetic() || s[*at] == '%') {
        *at += 1;
    }
    let unit: String = s[unit_start..*at].iter().collect();
    matches!(unit.as_str(), "" | "%" | "deg" | "grad" | "rad" | "turn").then_some(Term { value, unit, operation: false })
}

/// The origin's channels as the relative syntax names them in a space (CSS Color 5 §4): numbers, alpha 0..1.
fn channels(c: Rgb, space: &str) -> Option<Bound> {
    let mut d: Bound = HashMap::new();
    d.insert("alpha", c.a);
    match space {
        "rgb" | "rgba" => {
            d.insert("r", c.r * 255.0);
            d.insert("g", c.g * 255.0);
            d.insert("b", c.b * 255.0);
        }
        "hsl" | "hsla" => {
            let (h, s, l) = to_hsl(c);
            d.insert("h", h);
            d.insert("s", s * 100.0);
            d.insert("l", l * 100.0);
        }
        "hwb" => {
            let (h, _, _) = to_hsl(c);
            let white = min(c.r, min(c.g, c.b));
            let black = 1.0 - max(c.r, max(c.g, c.b));
            d.insert("h", h);
            d.insert("w", white * 100.0);
            d.insert("b", black * 100.0);
        }
        "lab" | "lch" => {
            let (l, a, b) = to_lab(c);
            if space == "lab" {
                d.insert("l", l);
                d.insert("a", a);
                d.insert("b", b);
            } else {
                d.insert("l", l);
                d.insert("c", (a * a + b * b).sqrt());
                d.insert("h", hue(a, b));
            }
        }
        "oklab" | "oklch" => {
            let (l, a, b) = to_oklab(c);
            if space == "oklab" {
                d.insert("l", l);
                d.insert("a", a);
                d.insert("b", b);
            } else {
                d.insert("l", l);
                d.insert("c", (a * a + b * b).sqrt());
                d.insert("h", hue(a, b));
            }
        }
        "srgb" => {
            d.insert("r", c.r);
            d.insert("g", c.g);
            d.insert("b", c.b);
        }
        "srgb-linear" => {
            d.insert("r", linear(c.r));
            d.insert("g", linear(c.g));
            d.insert("b", linear(c.b));
        }
        _ => return None,
    }
    Some(d)
}

fn hue(a: f64, b: f64) -> f64 {
    let h = b.atan2(a) * 180.0 / std::f64::consts::PI;
    if h < 0.0 { h + 360.0 } else { h }
}

/// A colour given in `space` (lab and lch in their CSS ranges, oklab and oklch in theirs), as sRGB.
fn from_space(space: &str, x: f64, y: f64, z: f64, alpha: f64) -> Option<Rgb> {
    match space {
        "srgb" => Some(rgb(x, y, z, alpha)),
        "srgb-linear" => Some(rgb(gamma(x), gamma(y), gamma(z), alpha)),
        "display-p3" => {
            let (lr, lg, lb) = (linear(x), linear(y), linear(z));
            let xx = 0.4865709486482162 * lr + 0.26566769316909306 * lg + 0.1982172852343625 * lb;
            let yy = 0.2289745640697488 * lr + 0.6917385218365064 * lg + 0.079286914093745 * lb;
            let zz = 0.04511338185890264 * lg + 1.043944368900976 * lb;
            Some(from_xyz65(xx, yy, zz, alpha))
        }
        "xyz" | "xyz-d65" => Some(from_xyz65(x, y, z, alpha)),
        "lab" => Some(from_lab(x, y, z, alpha)),
        "lch" => {
            let h = z * std::f64::consts::PI / 180.0;
            Some(from_lab(x, y * h.cos(), y * h.sin(), alpha))
        }
        "oklab" => Some(from_oklab(x, y, z, alpha)),
        "oklch" => {
            let h = z * std::f64::consts::PI / 180.0;
            Some(from_oklab(x, y * h.cos(), y * h.sin(), alpha))
        }
        _ => None,
    }
}

fn linear(v: f64) -> f64 {
    if v.abs() <= 0.04045 { v / 12.92 } else { sign(v) * ((v.abs() + 0.055) / 1.055).powf(2.4) }
}

fn gamma(v: f64) -> f64 {
    if v.abs() <= 0.0031308 { v * 12.92 } else { sign(v) * (1.055 * v.abs().powf(1.0 / 2.4) - 0.055) }
}

fn from_xyz65(x: f64, y: f64, z: f64, alpha: f64) -> Rgb {
    rgb(
        gamma(3.2409699419045226 * x - 1.537383177570094 * y - 0.4986107602930034 * z),
        gamma(-0.9692436362808796 * x + 1.8759675015077202 * y + 0.04155505740717559 * z),
        gamma(0.05563007969699366 * x - 0.20397695888897652 * y + 1.0569715142428786 * z),
        alpha,
    )
}

fn to_xyz65(c: Rgb) -> (f64, f64, f64) {
    let (r, g, b) = (linear(c.r), linear(c.g), linear(c.b));
    (
        0.41239079926595934 * r + 0.357584339383878 * g + 0.1804807884018343 * b,
        0.21263900587151027 * r + 0.715168678767756 * g + 0.07219231536073371 * b,
        0.01933081871559182 * r + 0.11919477979462598 * g + 0.9505321522496607 * b,
    )
}

const LAB_EPSILON: f64 = 216.0 / 24389.0;
const LAB_KAPPA: f64 = 24389.0 / 27.0;
const D50: [f64; 3] = [0.3457 / 0.3585, 1.0, (1.0 - 0.3457 - 0.3585) / 0.3585];

fn from_lab(l: f64, a: f64, b: f64, alpha: f64) -> Rgb {
    let fy = (l + 16.0) / 116.0;
    let fx = fy + a / 500.0;
    let fz = fy - b / 200.0;
    let x = if fx.powf(3.0) > LAB_EPSILON { fx.powf(3.0) } else { (116.0 * fx - 16.0) / LAB_KAPPA };
    let y = if l > LAB_KAPPA * LAB_EPSILON { fy.powf(3.0) } else { l / LAB_KAPPA };
    let z = if fz.powf(3.0) > LAB_EPSILON { fz.powf(3.0) } else { (116.0 * fz - 16.0) / LAB_KAPPA };
    let (x, y, z) = (x * D50[0], y * D50[1], z * D50[2]);
    // D50 to D65 (Bradford, CSS Color 4 §17).
    let xx = 0.955473421488075 * x - 0.02309845494876471 * y + 0.06325924320057072 * z;
    let yy = -0.0283697093338637 * x + 1.0099953980813041 * y + 0.021041441191917323 * z;
    let zz = 0.012314014864481998 * x - 0.020507649298898964 * y + 1.330365926242124 * z;
    from_xyz65(xx, yy, zz, alpha)
}

fn to_lab(c: Rgb) -> (f64, f64, f64) {
    let (xx, yy, zz) = to_xyz65(c);
    // D65 to D50 (Bradford).
    let x = 1.0479298208405488 * xx + 0.022946793341019088 * yy - 0.05019222954313557 * zz;
    let y = 0.029627815688159344 * xx + 0.990434484573249 * yy - 0.01707382502938514 * zz;
    let z = -0.009243058152591178 * xx + 0.015055144896577895 * yy + 0.7518742899580008 * zz;
    let f = |t: f64| if t > LAB_EPSILON { t.cbrt() } else { (LAB_KAPPA * t + 16.0) / 116.0 };
    let (fx, fy, fz) = (f(x / D50[0]), f(y / D50[1]), f(z / D50[2]));
    (116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz))
}

fn from_oklab(l: f64, a: f64, b: f64, alpha: f64) -> Rgb {
    let l_ = l + 0.3963377773761749 * a + 0.2158037573099136 * b;
    let m_ = l - 0.1055613458156586 * a - 0.0638541728258133 * b;
    let s_ = l - 0.0894841775298119 * a - 1.2914855480194092 * b;
    let (ll, mm, ss) = (l_ * l_ * l_, m_ * m_ * m_, s_ * s_ * s_);
    rgb(
        gamma(4.076741636075958 * ll - 3.307711539258063 * mm + 0.2309699031821043 * ss),
        gamma(-1.2684379732850315 * ll + 2.609757349287688 * mm - 0.341319376002657 * ss),
        gamma(-0.0041960761386756 * ll - 0.7034186179359362 * mm + 1.7076146940746117 * ss),
        alpha,
    )
}

fn to_oklab(c: Rgb) -> (f64, f64, f64) {
    let (r, g, b) = (linear(c.r), linear(c.g), linear(c.b));
    let l = (0.4122214694707629 * r + 0.5363325372617349 * g + 0.0514459932675022 * b).cbrt();
    let m = (0.2119034958178251 * r + 0.6806995506452344 * g + 0.1073969535369406 * b).cbrt();
    let s = (0.0883024591900564 * r + 0.2817188391361215 * g + 0.6299787016738222 * b).cbrt();
    (
        0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
    )
}

fn hsl(hue: f64, saturation: f64, lightness: f64, alpha: f64) -> Rgb {
    let hue = ((hue % 360.0) + 360.0) % 360.0;
    let saturation = clamp(saturation, 0.0, 1.0);
    let lightness = clamp(lightness, 0.0, 1.0);
    let f = |n: f64| {
        let k = (n + hue / 30.0) % 12.0;
        let a = saturation * min(lightness, 1.0 - lightness);
        lightness - a * max(-1.0, min(k - 3.0, min(9.0 - k, 1.0)))
    };
    rgb(f(0.0), f(8.0), f(4.0), alpha)
}

fn to_hsl(c: Rgb) -> (f64, f64, f64) {
    let mx = max(c.r, max(c.g, c.b));
    let mn = min(c.r, min(c.g, c.b));
    let l = (mx + mn) / 2.0;
    let d = mx - mn;
    let (mut h, mut s) = (0.0, 0.0);
    if d != 0.0 {
        s = if l == 0.0 || l == 1.0 { 0.0 } else { (mx - l) / min(l, 1.0 - l) };
        h = if mx == c.r {
            (c.g - c.b) / d + if c.g < c.b { 6.0 } else { 0.0 }
        } else if mx == c.g {
            (c.b - c.r) / d + 2.0
        } else {
            (c.r - c.g) / d + 4.0
        };
        h *= 60.0;
    }
    (h, s, l)
}

fn hwb(hue: f64, white: f64, black: f64, alpha: f64) -> Rgb {
    let white = clamp(white, 0.0, 1.0);
    let black = clamp(black, 0.0, 1.0);
    if white + black >= 1.0 {
        let gray = white / (white + black);
        return rgb(gray, gray, gray, alpha);
    }
    let pure = hsl(hue, 1.0, 0.5, 1.0);
    let k = 1.0 - white - black;
    rgb(pure.r * k + white, pure.g * k + white, pure.b * k + white, alpha)
}

/// color-mix(in <space> [<hue> hue], <color> [p], <color> [p]) (CSS Color 5 §2).
fn mix(inner: &str, named: Named) -> Option<Rgb> {
    let parts = split_top_level(inner, ',');
    if parts.len() != 3 {
        return None;
    }
    let how = tokens(&parts[0]);
    if how.len() < 2 || how[0] != "in" {
        return None;
    }
    let space = how[1].as_str();
    let hue_method = if how.len() >= 4 && how[3] == "hue" { how[2].as_str() } else { "shorter" };
    let side = |text: &str| -> Option<(Rgb, Option<f64>)> {
        let mut percent = None;
        let mut colour: Option<String> = None;
        for token in tokens(text) {
            if token.ends_with('%') && calc(&token, None).is_some_and(|(_, unit)| unit == "%") {
                let (n, _) = calc(&token, None).unwrap();
                percent = Some(clamp(n / 100.0, 0.0, 1.0));
            } else if colour.is_none() {
                colour = Some(token);
            } else {
                return None;
            }
        }
        Some((try_parse(&colour?, named)?, percent))
    };
    let (first, p1) = side(&parts[1])?;
    let (second, p2) = side(&parts[2])?;
    let (w1, w2) = match (p1, p2) {
        (None, None) => (0.5, 0.5),
        (Some(a), None) => (a, 1.0 - a),
        (None, Some(b)) => (1.0 - b, b),
        (Some(a), Some(b)) => (a, b),
    };
    let sum = w1 + w2;
    if sum <= 0.0 {
        return None;
    }
    let alpha_scale = min(1.0, sum);
    let (w1, w2) = (w1 / sum, w2 / sum);
    let polar = matches!(space, "hsl" | "hwb" | "lch" | "oklch");
    let a1 = coordinates(first, space)?;
    let a2 = coordinates(second, space)?;
    let mut alpha = first.a * w1 + second.a * w2;
    let mut mixed = [0.0; 3];
    let hue_index = if matches!(space, "hsl" | "hwb") { 0 } else { 2 };
    for i in 0..3 {
        if polar && i == hue_index {
            let (mut h1, mut h2) = (a1[i], a2[i]);
            let delta = h2 - h1;
            match hue_method {
                "shorter" if delta > 180.0 => h1 += 360.0,
                "shorter" if delta < -180.0 => h2 += 360.0,
                "longer" if delta > 0.0 && delta < 180.0 => h1 += 360.0,
                "longer" if delta > -180.0 && delta <= 0.0 => h2 += 360.0,
                "increasing" if delta < 0.0 => h2 += 360.0,
                "decreasing" if delta > 0.0 => h1 += 360.0,
                _ => {}
            }
            mixed[i] = ((h1 * w1 + h2 * w2) % 360.0 + 360.0) % 360.0;
        } else {
            mixed[i] = if alpha == 0.0 { 0.0 } else { (a1[i] * first.a * w1 + a2[i] * second.a * w2) / alpha };
        }
    }
    alpha *= alpha_scale;
    let color = match space {
        "srgb" => rgb(mixed[0], mixed[1], mixed[2], alpha),
        "hsl" => hsl(mixed[0], mixed[1], mixed[2], alpha),
        "hwb" => hwb(mixed[0], mixed[1], mixed[2], alpha),
        _ => from_space(space, mixed[0], mixed[1], mixed[2], alpha).unwrap_or_default(),
    };
    matches!(space, "srgb" | "hsl" | "hwb" | "srgb-linear" | "lab" | "lch" | "oklab" | "oklch" | "xyz" | "xyz-d65" | "display-p3").then_some(color)
}

/// A colour's coordinates in an interpolation space (hsl and hwb as 0..1 fractions, the others in their ranges).
fn coordinates(c: Rgb, space: &str) -> Option<[f64; 3]> {
    match space {
        "srgb" => Some([c.r, c.g, c.b]),
        "srgb-linear" => Some([linear(c.r), linear(c.g), linear(c.b)]),
        "hsl" => {
            let (h, s, l) = to_hsl(c);
            Some([h, s, l])
        }
        "hwb" => {
            let (h, _, _) = to_hsl(c);
            Some([h, min(c.r, min(c.g, c.b)), 1.0 - max(c.r, max(c.g, c.b))])
        }
        "lab" | "lch" => {
            let (l, a, b) = to_lab(c);
            Some(if space == "lab" { [l, a, b] } else { [l, (a * a + b * b).sqrt(), hue(a, b)] })
        }
        "oklab" | "oklch" => {
            let (l, a, b) = to_oklab(c);
            Some(if space == "oklab" { [l, a, b] } else { [l, (a * a + b * b).sqrt(), hue(a, b)] })
        }
        "xyz" | "xyz-d65" => {
            let (x, y, z) = to_xyz65(c);
            Some([x, y, z])
        }
        _ => None,
    }
}

fn split_top_level(text: &str, separator: char) -> Vec<String> {
    let mut parts = Vec::new();
    let mut depth = 0i32;
    let mut start = 0;
    for (i, c) in text.char_indices() {
        if c == '(' {
            depth += 1;
        } else if c == ')' {
            depth -= 1;
        } else if c == separator && depth == 0 {
            parts.push(text[start..i].trim_matches(is_white).to_string());
            start = i + c.len_utf8();
        }
    }
    parts.push(text[start..].trim_matches(is_white).to_string());
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(v: &str) -> Option<u32> {
        try_parse(v, &|s: &str| if s == "red" { Some(0xFF0000FF) } else if s == "blue" { Some(0x0000FFFF) } else { None }).map(pack)
    }

    #[test]
    fn functions() {
        assert_eq!(parse("rgb(255 0 0)"), Some(0xFF0000FF));
        assert_eq!(parse("rgb(100% 50% 0% / 50%)"), Some(0xFF800080));
        assert_eq!(parse("hsl(120 100% 50%)"), Some(0x00FF00FF));
        assert_eq!(parse("hwb(0 0% 0%)"), Some(0xFF0000FF));
        assert_eq!(parse("color-mix(in srgb, red, blue)"), Some(0x800080FF));
        assert_eq!(parse("rgb(from red r g calc(b + 255))"), Some(0xFF00FFFF));
        assert_eq!(parse("oklch(0.628 0.2577 29.23)"), Some(0xFF0000FF));
        assert_eq!(parse("nope(1 2 3)"), None);
    }
}
