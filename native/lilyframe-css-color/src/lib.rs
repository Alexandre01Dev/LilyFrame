//! CSS Color 4 and 5's functions as Chromium computes them for display, ported from the C# `Css/CssColor.cs`: rgb(),
//! hsl(), hwb(), lab(), lch(), oklab(), oklch(), color() (srgb, srgb-linear, display-p3, xyz), color-mix(), the relative
//! syntax (`oklch(from … l c h)`) and calc() in a channel. A colour is kept in floating point (gamma-encoded sRGB, 0..1,
//! out of gamut allowed) until it is packed: Chromium clips each channel to sRGB then, as here.
//!
//! One reader of CSS colours for the HTML/CSS compiler and the SVG engine (an SVG's colours read exactly as the page's),
//! with the colours without a function (hex, named and system colours) and the number reader they need. No dependency.

use std::collections::HashMap;

/// The compiler's white space (`html::is_white`).
fn is_white(c: char) -> bool {
    c.is_whitespace()
}

/// `double.TryParse(s, NumberStyles.Float, CultureInfo.InvariantCulture)`: white space around, a sign, digits with
/// one decimal point, an exponent; `Infinity`, `-Infinity`, `NaN` and `∞` as .NET spells them.
pub fn parse_double(s: &str) -> Option<f64> {
    let t = s.trim_matches(|c: char| matches!(c, ' ' | '\t' | '\n' | '\u{b}' | '\u{c}' | '\r'));
    if t.is_empty() {
        return None;
    }
    let b = t.as_bytes();
    let (sign, body) = match b[0] {
        b'+' => (1.0, &t[1..]),
        b'-' => (-1.0, &t[1..]),
        _ => (1.0, t),
    };
    match body {
        "Infinity" | "∞" => return Some(sign * f64::INFINITY),
        "NaN" => return Some(f64::NAN),
        _ => {}
    }
    let bb = body.as_bytes();
    let mut i = digits_end(bb, 0);
    let mut digits = i;
    if i < bb.len() && bb[i] == b'.' {
        let end = digits_end(bb, i + 1);
        digits += end - (i + 1);
        i = end;
    }
    if digits == 0 {
        return None;
    }
    if i < bb.len() && (bb[i] == b'e' || bb[i] == b'E') {
        i = exponent_end(bb, i + 1)?;
    }
    if i != bb.len() {
        return None;
    }
    body.parse::<f64>().ok().map(|v| sign * v)
}

/// Where the ASCII digits from `i` end.
fn digits_end(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    i
}

/// Where an exponent's sign and digits from `i` (past the `e`) end; None without a digit.
fn exponent_end(b: &[u8], mut i: usize) -> Option<usize> {
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let end = digits_end(b, i);
    (end != i).then_some(end)
}

/// A colour in gamma-encoded sRGB (channels 0..1, out of gamut allowed) with its alpha.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rgb {
    pub r: f64,
    pub g: f64,
    pub b: f64,
    pub a: f64,
    pub hue: Hue,
}

/// The hue of a colour written, or mixed, in a space of lightness, chroma and hue: `No` for `none`. (Read from another space it
/// is `Read`: whether it has one is then for its chroma to say, `hueless`.)
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Hue {
    #[default]
    Read,
    Lch,
    Oklch,
    No,
}

fn rgb(r: f64, g: f64, b: f64, a: f64) -> Rgb {
    Rgb { r, g, b, a, hue: Hue::Read }
}

/// The hue of a colour of `space`, which has one or not.
fn hue_of(space: &str, has: bool) -> Hue {
    match space {
        "lch" | "oklch" if !has => Hue::No,
        "lch" => Hue::Lch,
        "oklch" => Hue::Oklch,
        _ => Hue::Read,
    }
}

pub type Named<'a> = &'a dyn Fn(&str) -> Option<u32>;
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

/// How deep a reader lets colours and their math nest. Blink has no bound of its own on colours (ConsumeColor recurses:
/// Edge 158 reads 3,000 nested color-mix() and its renderer dies at 10,000); the compiler bounds them so that a page
/// nesting a million is read on a stack of 1 MiB (audit of 2026-11-25, C1: its `css_color::LIMITS`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// How many colours nest in one another (color-mix(), the relative syntax's origin): a colour inside `colors - 1`
    /// others is read, inside `colors` it is not a colour.
    pub colors: usize,
    /// How deep a channel's math nests, as Blink reads CSS math (the same parser in Blink for a channel as for a
    /// length).
    pub math: usize,
}

impl Limits {
    /// No bound: the SVG engine's colours are read so (see lilyframe-svg's color.rs).
    pub const NONE: Limits = Limits { colors: usize::MAX, math: usize::MAX };
}

thread_local! {
    /// The colours `try_parse` is reading on this thread, the outer one first.
    static NESTED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// One more colour being read (`NESTED`), until dropped; None past `Limits::colors`.
struct Nested;

impl Nested {
    /// The colour entered and how many are being read with it (1 for the outer one).
    fn enter(most: usize) -> Option<(Nested, usize)> {
        NESTED.with(|n| (n.get() < most).then(|| {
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
/// nested past `limits`.
pub fn try_parse(value: &str, named: Named, limits: Limits) -> Option<Rgb> {
    let (_nested, depth) = Nested::enter(limits.colors)?;
    let value = value.trim_matches(is_white);
    // The outer colour: parentheses deeper than any colour can nest them (`limits.colors` colours, the math of a channel
    // `limits.math` deep) are no colour, found in one pass rather than after reading the text again at each of
    // `limits.colors` levels (a colour of 2 MB took 5 s).
    if depth == 1 && nests_deeper(value, limits.colors.saturating_add(limits.math)) {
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
        return mix(inner, named, limits);
    }
    // Black or white, whichever is read best on it (CSS Color 5 §5; WCAG 2.1's contrast, black where they are even).
    if function == "contrast-color" {
        let [r, g, b, _] = pack(try_parse(inner, named, limits)?).to_be_bytes();
        let linear = |c: u8| {
            let c = f64::from(c) / 255.0;
            if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        let light = 0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b);
        let black = (light + 0.05) / 0.05 >= 1.05 / (light + 0.05);
        return Some(unpack(if black { 0x0000_00FF } else { 0xFFFF_FFFF }));
    }
    if function == "alpha" {
        let (_, origin, alpha) = with_alpha(inner, named, limits)?;
        return Some(Rgb { a: alpha.unwrap_or(0.0), ..origin });
    }
    let mut args = tokens(inner);
    // The relative syntax: from <origin>, then the channels, in which the origin's channels are keywords.
    let mut bound: Option<Bound> = None;
    let mut hueless_origin = false;
    if args.len() > 1 && args[0] == "from" {
        let origin = try_parse(&args[1], named, limits)?;
        args.drain(0..2);
        let space = if function == "color" && !args.is_empty() { args[0].clone() } else { function.to_string() };
        bound = Some(channels(origin, &space)?);
        hueless_origin = has_no_hue(origin, function);
    }
    let has_hue = args.get(2).is_none_or(|hue| hue != "none" && !(hueless_origin && hue == "h"));
    let color = from_function(function, args, bound.as_ref(), limits.math)?;
    Some(Rgb { hue: hue_of(function, has_hue), ..color })
}

/// `alpha(from <colour> / <alpha>)`'s arguments (CSS Color 5 §4.3): the colour as written, as it is, and the alpha it is given (None
/// for `none`), in which `alpha` is its own. (Without one it is no colour in Chromium 159.)
fn with_alpha(inner: &str, named: Named, limits: Limits) -> Option<(String, Rgb, Option<f64>)> {
    let args: [String; 4] = tokens(inner).try_into().ok()?;
    let [from, origin, slash, alpha] = args;
    if from != "from" || slash != "/" {
        return None;
    }
    let color = try_parse(&origin, named, limits)?;
    if alpha == "none" {
        return Some((origin, color, None));
    }
    let bound = Bound::from([("alpha", color.a)]);
    let given = number(&alpha, Some(&bound), 1.0, false, limits.math)?;
    Some((origin, color, Some(clamp(given, 0.0, 1.0))))
}

/// A colour as a computed value writes it where it is not of the old notations: its space, its three channels in it and
/// its alpha, None for `none`.
#[derive(Clone, Debug, PartialEq)]
pub struct Spelled {
    pub space: String,
    pub channels: [Option<f64>; 3],
    pub alpha: Option<f64>,
}

/// How a computed value writes `value` (as `try_parse` reads it): None for a colour of the old notations, which is an
/// `rgb()`, and for what is no colour (CSS Color 4 §15, CSS Color 5 §4.2: `rgb(from …)` and a mix in hsl are `color(srgb …)`).
pub fn spelled(value: &str, named: Named, limits: Limits) -> Option<Spelled> {
    let color = try_parse(value, named, limits)?;
    let value = value.trim_matches(is_white);
    let open = value.find('(')?;
    let (function, inner) = (&value[..open], &value[open + 1..value.len() - 1]);
    let of = |space: &str, c: [f64; 3], alpha: f64| Some(Spelled { space: space.into(), channels: c.map(Some), alpha: Some(alpha) });
    let in_srgb = || of("srgb", [color.r, color.g, color.b], color.a);
    if function == "color-mix" {
        let (space, c, alpha, has_hue) = mixed(inner, named, limits)?;
        // (Two greys have no hue to give, and are then written in their space.)
        return match space.as_str() {
            "hsl" | "hwb" if !has_hue => Some(Spelled { space, channels: [None, Some(c[1] * 100.0), Some(c[2] * 100.0)], alpha: Some(alpha) }),
            "srgb" | "hsl" | "hwb" => in_srgb(),
            "lch" | "oklch" if !has_hue => Some(Spelled { space, channels: [Some(c[0]), Some(c[1]), None], alpha: Some(alpha) }),
            space => of(if space == "xyz" { "xyz-d65" } else { space }, c, alpha),
        };
    }
    // (In its colour's own space.)
    if function == "alpha" {
        let (origin, _, alpha) = with_alpha(inner, named, limits)?;
        let own = spelled(&origin, named, limits).or_else(in_srgb)?;
        return Some(Spelled { alpha, ..own });
    }
    let mut args = tokens(inner);
    let mut bound = None;
    // (The hue of a grey is `none` where it is asked for as it is.)
    let mut hueless_origin = false;
    if args.len() > 1 && args[0] == "from" {
        if matches!(function, "rgb" | "rgba") {
            return in_srgb();
        }
        let origin = try_parse(&args[1], named, limits)?;
        args.drain(0..2);
        hueless_origin = has_no_hue(origin, function);
        if matches!(function, "hsl" | "hsla" | "hwb") {
            if !hueless_origin || args[0] != "h" {
                return in_srgb();
            }
            let (c, alpha) = components(&args, channels(origin, function).as_ref(), [0.0, 100.0, 100.0], 0, limits.math)?;
            return Some(Spelled { space: function[..3].into(), channels: [None, Some(c[1]), Some(c[2])], alpha: Some(alpha) });
        }
        bound = Some(channels(origin, args.first().filter(|_| function == "color").map_or(function, |space| space.as_str()))?);
    }
    let (space, scale, hue) = match function {
        "color" if !args.is_empty() => (args.remove(0), [1.0, 1.0, 1.0], -1),
        "lab" => (function.to_string(), [100.0, 125.0, 125.0], -1),
        "lch" => (function.to_string(), [100.0, 150.0, 0.0], 2),
        "oklab" => (function.to_string(), [1.0, 0.4, 0.4], -1),
        "oklch" => (function.to_string(), [1.0, 0.4, 0.0], 2),
        _ => return None,
    };
    let (mut c, alpha) = components(&args, bound.as_ref(), scale, hue, limits.math)?;
    if function != "color" {
        c[0] = clamp(c[0], 0.0, scale[0]);
        if hue == 2 {
            (c[1], c[2]) = (max(c[1], 0.0), c[2].rem_euclid(360.0));
        }
    }
    let given: Vec<&String> = args.iter().filter(|a| *a != "/").collect();
    let kept = |i: usize, v: f64| (given.get(i).is_none_or(|text| *text != "none" && !(hueless_origin && *text == "h"))).then_some(v);
    Some(Spelled {
        space: if space == "xyz" { "xyz-d65".into() } else { space },
        channels: [kept(0, c[0]), kept(1, c[1]), kept(2, c[2])],
        alpha: kept(3, alpha),
    })
}

/// A colour function's colour from its channels (`args`, the origin's channels `bound` in the relative syntax).
fn from_function(function: &str, mut args: Vec<String>, bound: Option<&Bound>, math: usize) -> Option<Rgb> {
    if function == "color" {
        if args.is_empty() {
            return None;
        }
        let space = args.remove(0);
        let (c, alpha) = components(&args, bound, [1.0, 1.0, 1.0], -1, math)?;
        return from_space(&space, c[0], c[1], c[2], alpha);
    }
    match function {
        "rgb" | "rgba" => {
            let (c, alpha) = components(&args, bound, [255.0, 255.0, 255.0], -1, math)?;
            Some(rgb(c[0] / 255.0, c[1] / 255.0, c[2] / 255.0, alpha))
        }
        "hsl" | "hsla" => {
            let (c, alpha) = components(&args, bound, [0.0, 100.0, 100.0], 0, math)?;
            Some(hsl(c[0], c[1] / 100.0, c[2] / 100.0, alpha))
        }
        "hwb" => {
            let (c, alpha) = components(&args, bound, [0.0, 100.0, 100.0], 0, math)?;
            Some(hwb(c[0], c[1] / 100.0, c[2] / 100.0, alpha))
        }
        "lab" => {
            let (c, alpha) = components(&args, bound, [100.0, 125.0, 125.0], -1, math)?;
            from_space("lab", c[0], c[1], c[2], alpha)
        }
        "lch" => {
            let (c, alpha) = components(&args, bound, [100.0, 150.0, 0.0], 2, math)?;
            from_space("lch", c[0], c[1], c[2], alpha)
        }
        "oklab" => {
            let (c, alpha) = components(&args, bound, [1.0, 0.4, 0.4], -1, math)?;
            from_space("oklab", c[0], c[1], c[2], alpha)
        }
        "oklch" => {
            let (c, alpha) = components(&args, bound, [1.0, 0.4, 0.0], 2, math)?;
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
fn components(args: &[String], bound: Option<&Bound>, scale: [f64; 3], hue: i32, math: usize) -> Option<([f64; 3], f64)> {
    let mut values = [0.0; 3];
    let mut alpha = bound.map_or(1.0, |b| b.get("alpha").copied().unwrap_or(1.0));
    let channels: Vec<&String> = args.iter().filter(|a| *a != "/").collect();
    let slash = args.iter().position(|a| a == "/");
    if channels.len() < 3 || channels.len() > 4 || (channels.len() == 4 && slash.is_none() && args.iter().any(|a| a == "/")) {
        return None;
    }
    for i in 0..3 {
        let is_hue = i as i32 == hue;
        values[i] = number(channels[i], bound, if is_hue { 0.0 } else { scale[i] }, is_hue, math)?;
    }
    if channels.len() == 4 {
        alpha = number(channels[3], bound, 1.0, false, math)?;
    }
    Some((values, clamp(alpha, 0.0, 1.0)))
}

/// A channel: none (0), a number, a percentage of the scale, an angle (a hue), a keyword of the origin's, or calc().
fn number(text: &str, bound: Option<&Bound>, scale: f64, angle: bool, math: usize) -> Option<f64> {
    if text == "none" {
        return Some(0.0);
    }
    let (n, unit) = calc(text, bound, math)?;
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
/// deeper than `math` (`Limits::math`).
fn calc(text: &str, bound: Option<&Bound>, math: usize) -> Option<(f64, String)> {
    let s: Vec<char> = text.chars().collect();
    let mut at = 0;
    let Term { value, unit, .. } = sum(&s, &mut at, bound, Depth { at: 0, most: math })?;
    (at == s.len() && value.is_finite()).then_some((value, unit))
}

/// A value of a channel's math, and whether Blink keeps it as an operation rather than one literal (an origin's channel,
/// a min(), max() or clamp() of percentages, anything made from one): each step of a chain that gives one adds a level.
struct Term {
    value: f64,
    unit: String,
    operation: bool,
}

/// How deep a channel's math is, and the most it may be (`Limits::math`).
#[derive(Clone, Copy)]
struct Depth {
    at: usize,
    most: usize,
}

impl Depth {
    /// One level deeper; None past the most.
    fn deeper(self) -> Option<Depth> {
        (self.at < self.most).then_some(Depth { at: self.at + 1, most: self.most })
    }
}

/// A chain's next step at `chain` levels: one more when it is kept as an operation, back to where the chain starts
/// (`depth` + 1) when it is simplified; None past the bound (Blink's ParseAdditiveValueExpression).
fn chained(term: Term, chain: &mut usize, depth: Depth) -> Option<Term> {
    *chain = if term.operation { *chain + 1 } else { depth.at + 1 };
    (*chain <= depth.most).then_some(term)
}

fn skip(s: &[char], at: &mut usize) {
    while *at < s.len() && is_white(s[*at]) {
        *at += 1;
    }
}

fn sum(s: &[char], at: &mut usize, bound: Option<&Bound>, depth: Depth) -> Option<Term> {
    let mut left = product(s, at, bound, depth)?;
    let mut chain = depth.at + 1;
    loop {
        skip(s, at);
        if *at >= s.len() || !matches!(s[*at], '+' | '-') {
            return Some(left);
        }
        let op = s[*at];
        *at += 1;
        let right = product(s, at, bound, depth)?;
        left = chained(add(left, op, right)?, &mut chain, depth)?;
    }
}

/// `left + right` or `left - right`: of one unit, or one side a unitless zero; None otherwise.
fn add(left: Term, op: char, right: Term) -> Option<Term> {
    if left.unit != right.unit && !(left.value == 0.0 && left.unit.is_empty()) && !(right.value == 0.0 && right.unit.is_empty()) {
        return None;
    }
    let operation = left.operation || right.operation;
    let value = if op == '+' { left.value + right.value } else { left.value - right.value };
    let unit = if left.unit.is_empty() { right.unit } else { left.unit };
    Some(Term { value, unit, operation })
}

fn product(s: &[char], at: &mut usize, bound: Option<&Bound>, depth: Depth) -> Option<Term> {
    let mut left = factor(s, at, bound, depth)?;
    let mut chain = depth.at + 1;
    loop {
        skip(s, at);
        if *at >= s.len() || !matches!(s[*at], '*' | '/') {
            return Some(left);
        }
        let op = s[*at];
        *at += 1;
        let right = factor(s, at, bound, depth)?;
        left = chained(multiply(left, op, right)?, &mut chain, depth)?;
    }
}

/// `left * right` (one side unitless) or `left / right` (by a unitless number other than zero); None otherwise.
fn multiply(left: Term, op: char, right: Term) -> Option<Term> {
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
    Some(Term { value, unit, operation })
}

fn factor(s: &[char], at: &mut usize, bound: Option<&Bound>, depth: Depth) -> Option<Term> {
    skip(s, at);
    if *at >= s.len() {
        return None;
    }
    if s[*at] == '(' {
        *at += 1;
        let r = sum(s, at, bound, depth.deeper()?)?;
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
            return math_function(&word, s, at, bound, depth.deeper()?);
        }
        // An origin's channel: not known when Blink parses, so an operation.
        return bound.and_then(|b| b.get(word.as_str()).copied()).map(|value| Term { value, unit: String::new(), operation: true });
    }
    number_term(s, at, start)
}

/// calc(), min(), max() or clamp() from past its parenthesis: its arguments, of one unit, at `inner` depth.
fn math_function(word: &str, s: &[char], at: &mut usize, bound: Option<&Bound>, inner: Depth) -> Option<Term> {
    let mut items: Vec<Term> = Vec::new();
    loop {
        let item = sum(s, at, bound, inner)?;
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
    let value = match word {
        "calc" if items.len() == 1 => return items.pop(),
        "min" => extreme(&items, true),
        "max" => extreme(&items, false),
        "clamp" if items.len() == 3 => max(items[0].value, min(items[1].value, items[2].value)),
        _ => return None,
    };
    Some(Term { value, unit, operation })
}

/// The least (or greatest) of the items' values as Enumerable.Min and Max give it: NaN wins.
fn extreme(items: &[Term], less: bool) -> f64 {
    let mut v = items[0].value;
    for x in items[1..].iter().map(|i| i.value) {
        if x.is_nan() || v.is_nan() {
            v = f64::NAN;
        } else if (less && x < v) || (!less && x > v) {
            v = x;
        }
    }
    v
}

/// A number from `start`, its exponent, its unit (none, a percentage or an angle).
fn number_term(s: &[char], at: &mut usize, start: usize) -> Option<Term> {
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
    let hue = |a: f64, b: f64| if has_no_hue(c, space) { 0.0 } else { hue(a, b) };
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
        "xyz-d50" => Some(from_xyz50(x, y, z, alpha)),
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

/// From linear sRGB to XYZ (D50, D65), to Oklab's cones and to linear Display P3, by the rounded matrices Chromium goes
/// through (Skia's gamuts and its adaptation of D65 to D50): what a script reads of a mix has their digits.
const TO_XYZ50: [[f64; 3]; 3] = [
    [0.4360656740, 0.3851470950, 0.1430664060],
    [0.2224884030, 0.7168731690, 0.0606079100],
    [0.0139160160, 0.0970764160, 0.7140960690],
];
const TO_XYZ65: [[f64; 3]; 3] = [
    [0.4124258767, 0.3576280210, 0.1804516101],
    [0.2126476970, 0.7151425692, 0.0721746463],
    [0.0193173134, 0.1191749419, 0.9504053047],
];
const TO_CONES: [[f64; 3]; 3] = [
    [0.4122550859, 0.5363614199, 0.0514320480],
    [0.2119122436, 0.6806760055, 0.1073749897],
    [0.0882978921, 0.2817014746, 0.6298922619],
];
const TO_P3: [[f64; 3]; 3] = [
    [0.8225471425, 0.1776785327, -0.0000048381],
    [0.0331798180, 0.9667237517, -0.0000100821],
    [0.0170703088, 0.0723818654, 0.9103984127],
];

fn through(m: &[[f64; 3]; 3], c: Rgb) -> [f64; 3] {
    let (r, g, b) = (linear(c.r), linear(c.g), linear(c.b));
    m.map(|row| row[0] * r + row[1] * g + row[2] * b)
}

const LAB_EPSILON: f64 = 216.0 / 24389.0;
const LAB_KAPPA: f64 = 24389.0 / 27.0;
/// The white Chromium divides by, going to lab.
const WHITE: [f64; 3] = [0.9642, 1.0, 0.8251];
const D50: [f64; 3] = [0.3457 / 0.3585, 1.0, (1.0 - 0.3457 - 0.3585) / 0.3585];

fn from_lab(l: f64, a: f64, b: f64, alpha: f64) -> Rgb {
    let fy = (l + 16.0) / 116.0;
    let fx = fy + a / 500.0;
    let fz = fy - b / 200.0;
    let x = if fx.powf(3.0) > LAB_EPSILON { fx.powf(3.0) } else { (116.0 * fx - 16.0) / LAB_KAPPA };
    let y = if l > LAB_KAPPA * LAB_EPSILON { fy.powf(3.0) } else { l / LAB_KAPPA };
    let z = if fz.powf(3.0) > LAB_EPSILON { fz.powf(3.0) } else { (116.0 * fz - 16.0) / LAB_KAPPA };
    from_xyz50(x * D50[0], y * D50[1], z * D50[2], alpha)
}

/// D50 to D65 (Bradford, CSS Color 4 §17).
fn from_xyz50(x: f64, y: f64, z: f64, alpha: f64) -> Rgb {
    let xx = 0.955473421488075 * x - 0.02309845494876471 * y + 0.06325924320057072 * z;
    let yy = -0.0283697093338637 * x + 1.0099953980813041 * y + 0.021041441191917323 * z;
    let zz = 0.012314014864481998 * x - 0.020507649298898964 * y + 1.330365926242124 * z;
    from_xyz65(xx, yy, zz, alpha)
}

fn to_lab(c: Rgb) -> (f64, f64, f64) {
    let [x, y, z] = through(&TO_XYZ50, c);
    let f = |t: f64| if t > LAB_EPSILON { t.cbrt() } else { (LAB_KAPPA * t + 16.0) / 116.0 };
    let (fx, fy, fz) = (f(x / WHITE[0]), f(y / WHITE[1]), f(z / WHITE[2]));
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

/// A colour's lightness and its two axes in Oklab, where two colours that are not both of the old notations mix.
pub fn oklab(c: Rgb) -> (f64, f64, f64) {
    to_oklab(c)
}

fn to_oklab(c: Rgb) -> (f64, f64, f64) {
    let [l, m, s] = through(&TO_CONES, c).map(f64::cbrt);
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
fn mix(inner: &str, named: Named, limits: Limits) -> Option<Rgb> {
    let (space, c, alpha, has_hue) = mixed(inner, named, limits)?;
    let color = match space.as_str() {
        "srgb" => rgb(c[0], c[1], c[2], alpha),
        "hsl" => hsl(c[0], c[1], c[2], alpha),
        "hwb" => hwb(c[0], c[1], c[2], alpha),
        _ => from_space(&space, c[0], c[1], c[2], alpha).unwrap_or_default(),
    };
    let known = matches!(space.as_str(), "srgb" | "hsl" | "hwb" | "srgb-linear" | "lab" | "lch" | "oklab" | "oklch" | "xyz" | "xyz-d65" | "xyz-d50" | "display-p3");
    known.then_some(Rgb { hue: hue_of(&space, has_hue), ..color })
}

/// A mix's space, its channels there, its alpha, and whether one of its colours has a hue.
fn mixed(inner: &str, named: Named, limits: Limits) -> Option<(String, [f64; 3], f64, bool)> {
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
    let (first, p1) = mix_side(&parts[1], named, limits)?;
    let (second, p2) = mix_side(&parts[2], named, limits)?;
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
    let mut a1 = coordinates(first, space)?;
    let mut a2 = coordinates(second, space)?;
    let mut alpha = first.a * w1 + second.a * w2;
    let mut mixed = [0.0; 3];
    let hue_index = if matches!(space, "hsl" | "hwb") { 0 } else { 2 };
    // A grey, white, black or transparent has no hue of its own: the mix keeps the other's (CSS Color 4 §4.4.1 and
    // §12.2; Bootstrap 6's tints, `color-mix(in oklch, var(--bs-white) 60%, oklch(...))`, were violet for blue).
    let lacks = (has_no_hue(first, space), has_no_hue(second, space));
    if polar {
        match lacks {
            (true, false) => a1[hue_index] = a2[hue_index],
            (false, true) => a2[hue_index] = a1[hue_index],
            (true, true) => (a1[hue_index], a2[hue_index]) = (0.0, 0.0),
            _ => {}
        }
    }
    for i in 0..3 {
        if polar && i == hue_index {
            mixed[i] = mix_hue(a1[i], a2[i], w1, w2, hue_method);
        } else {
            mixed[i] = if alpha == 0.0 { 0.0 } else { (a1[i] * first.a * w1 + a2[i] * second.a * w2) / alpha };
        }
    }
    alpha *= alpha_scale;
    Some((space.to_string(), mixed, alpha, lacks != (true, true)))
}

/// Whether a colour has no hue in a polar space: `none` where it was written there, else by its chroma (`hueless`).
fn has_no_hue(color: Rgb, space: &str) -> bool {
    match (space, color.hue) {
        ("lch", Hue::Lch) | ("oklch", Hue::Oklch) => false,
        ("lch" | "oklch", Hue::No) => true,
        ("hsl" | "hsla" | "hwb" | "lch" | "oklch", _) => {
            let space = if space == "hsla" { "hsl" } else { space };
            coordinates(color, space).is_some_and(|c| hueless(c, space))
        }
        _ => false,
    }
}

/// Whether a colour's hue says nothing in a polar space it is read in (`coordinates`): no saturation, too little chroma for
/// one (Edge 159: under 0.02, in Oklch as in LCH), or white and black that fill it.
fn hueless(c: [f64; 3], space: &str) -> bool {
    match space {
        "hsl" => c[1] <= 1e-6,
        "hwb" => c[1] + c[2] >= 1.0 - 1e-6,
        _ => c[1] < 0.02,
    }
}

/// One colour of a color-mix() and its percentage, if it has one.
fn mix_side(text: &str, named: Named, limits: Limits) -> Option<(Rgb, Option<f64>)> {
    let mut percent = None;
    let mut colour: Option<String> = None;
    for token in tokens(text) {
        if token.ends_with('%') && calc(&token, None, limits.math).is_some_and(|(_, unit)| unit == "%") {
            let (n, _) = calc(&token, None, limits.math).unwrap();
            percent = Some(clamp(n / 100.0, 0.0, 1.0));
        } else if colour.is_none() {
            colour = Some(token);
        } else {
            return None;
        }
    }
    Some((try_parse(&colour?, named, limits)?, percent))
}

/// Two hues mixed with weights `w1` and `w2` by a hue interpolation method (CSS Color 4 §12.4), in 0..360.
fn mix_hue(mut h1: f64, mut h2: f64, w1: f64, w2: f64, method: &str) -> f64 {
    let delta = h2 - h1;
    match method {
        "shorter" if delta > 180.0 => h1 += 360.0,
        "shorter" if delta < -180.0 => h2 += 360.0,
        "longer" if delta > 0.0 && delta < 180.0 => h1 += 360.0,
        "longer" if delta > -180.0 && delta <= 0.0 => h2 += 360.0,
        "increasing" if delta < 0.0 => h2 += 360.0,
        "decreasing" if delta > 0.0 => h1 += 360.0,
        _ => {}
    }
    ((h1 * w1 + h2 * w2) % 360.0 + 360.0) % 360.0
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
        "xyz" | "xyz-d65" => Some(through(&TO_XYZ65, c)),
        "xyz-d50" => Some(through(&TO_XYZ50, c)),
        "display-p3" => Some(through(&TO_P3, c).map(gamma)),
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

// ---- The colours without a function (the compiler's paint.rs), and the entry point of a whole colour. ----

/// `Math.Round(x, 4)`: scaled, rounded half to even, scaled back.
fn round4(x: f64) -> f64 {
    (x * 10000.0).round_ties_even() / 10000.0
}

/// A CSS colour (lower case) as straight 0xRRGGBBAA: a named or system colour, hex, and every CSS Color 4 and 5
/// function (`try_parse`, within `limits`); Some(None) for currentcolor.
pub fn try_color(value: &str, limits: Limits) -> Option<Option<u32>> {
    let value = value.trim();
    if value == "currentcolor" {
        return Some(None);
    }
    let color = try_parse(value, &simple, limits)?;
    Some(Some(pack(color)))
}

/// A colour without a function: hex, a named or system colour, transparent (straight 0xRRGGBBAA).
pub fn simple(value: &str) -> Option<u32> {
    if let Some(digits) = value.strip_prefix('#') {
        if !matches!(digits.len(), 3 | 4 | 6 | 8) || !digits.bytes().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        let digits: String = if digits.len() <= 4 { digits.chars().flat_map(|c| [c, c]).collect() } else { digits.to_string() };
        let channel_at = |i: usize| u8::from_str_radix(&digits[i * 2..i * 2 + 2], 16).unwrap();
        let alpha = if digits.len() == 8 { channel_at(3) as f64 / 255.0 } else { 1.0 };
        return Some(pack_bytes(channel_at(0), channel_at(1), channel_at(2), round4(alpha)));
    }
    named_colors().get(value).copied()
}

/// `(byte)Math.Clamp(Math.Round(value, MidpointRounding.AwayFromZero), 0, 255)`.
fn channel(value: f64) -> u8 {
    value.round().clamp(0.0, 255.0) as u8
}

fn pack_bytes(r: u8, g: u8, b: u8, alpha: f64) -> u32 {
    (r as u32) << 24 | (g as u32) << 16 | (b as u32) << 8 | channel(alpha * 255.0) as u32
}

const NAMED_TABLE: &str = "aliceblue f0f8ff antiquewhite faebd7 aqua 00ffff aquamarine 7fffd4 azure f0ffff beige f5f5dc bisque ffe4c4 \
black 000000 blanchedalmond ffebcd blue 0000ff blueviolet 8a2be2 brown a52a2a burlywood deb887 \
cadetblue 5f9ea0 chartreuse 7fff00 chocolate d2691e coral ff7f50 cornflowerblue 6495ed cornsilk fff8dc \
crimson dc143c cyan 00ffff darkblue 00008b darkcyan 008b8b darkgoldenrod b8860b darkgray a9a9a9 \
darkgreen 006400 darkgrey a9a9a9 darkkhaki bdb76b darkmagenta 8b008b darkolivegreen 556b2f \
darkorange ff8c00 darkorchid 9932cc darkred 8b0000 darksalmon e9967a darkseagreen 8fbc8f \
darkslateblue 483d8b darkslategray 2f4f4f darkslategrey 2f4f4f darkturquoise 00ced1 darkviolet 9400d3 \
deeppink ff1493 deepskyblue 00bfff dimgray 696969 dimgrey 696969 dodgerblue 1e90ff firebrick b22222 \
floralwhite fffaf0 forestgreen 228b22 fuchsia ff00ff gainsboro dcdcdc ghostwhite f8f8ff gold ffd700 \
goldenrod daa520 gray 808080 green 008000 greenyellow adff2f grey 808080 honeydew f0fff0 hotpink ff69b4 \
indianred cd5c5c indigo 4b0082 ivory fffff0 khaki f0e68c lavender e6e6fa lavenderblush fff0f5 \
lawngreen 7cfc00 lemonchiffon fffacd lightblue add8e6 lightcoral f08080 lightcyan e0ffff \
lightgoldenrodyellow fafad2 lightgray d3d3d3 lightgreen 90ee90 lightgrey d3d3d3 lightpink ffb6c1 \
lightsalmon ffa07a lightseagreen 20b2aa lightskyblue 87cefa lightslategray 778899 lightslategrey 778899 \
lightsteelblue b0c4de lightyellow ffffe0 lime 00ff00 limegreen 32cd32 linen faf0e6 magenta ff00ff \
maroon 800000 mediumaquamarine 66cdaa mediumblue 0000cd mediumorchid ba55d3 mediumpurple 9370db \
mediumseagreen 3cb371 mediumslateblue 7b68ee mediumspringgreen 00fa9a mediumturquoise 48d1cc \
mediumvioletred c71585 midnightblue 191970 mintcream f5fffa mistyrose ffe4e1 moccasin ffe4b5 \
navajowhite ffdead navy 000080 oldlace fdf5e6 olive 808000 olivedrab 6b8e23 orange ffa500 \
orangered ff4500 orchid da70d6 palegoldenrod eee8aa palegreen 98fb98 paleturquoise afeeee \
palevioletred db7093 papayawhip ffefd5 peachpuff ffdab9 peru cd853f pink ffc0cb plum dda0dd \
powderblue b0e0e6 purple 800080 rebeccapurple 663399 red ff0000 rosybrown bc8f8f royalblue 4169e1 \
saddlebrown 8b4513 salmon fa8072 sandybrown f4a460 seagreen 2e8b57 seashell fff5ee sienna a0522d \
silver c0c0c0 skyblue 87ceeb slateblue 6a5acd slategray 708090 slategrey 708090 snow fffafa \
springgreen 00ff7f steelblue 4682b4 tan d2b48c teal 008080 thistle d8bfd8 tomato ff6347 \
turquoise 40e0d0 violet ee82ee wheat f5deb3 white ffffff whitesmoke f5f5f5 yellow ffff00 \
yellowgreen 9acd32 \
canvas ffffff canvastext 000000 linktext 0000ee visitedtext 551a8b activetext ff0000 buttonface efefef \
buttontext 000000 buttonborder 767676 field ffffff fieldtext 000000 highlight 3399ff highlighttext ffffff \
selecteditem 3399ff selecteditemtext ffffff mark ffff00 marktext 000000 graytext 6d6d6d accentcolor 0075ff \
accentcolortext ffffff -webkit-link 0000ee \
activeborder 000000 activecaption ffffff appworkspace ffffff background ffffff buttonhighlight f0f0f0 buttonshadow f0f0f0 \
captiontext 000000 inactiveborder 000000 inactivecaption ffffff inactivecaptiontext 808080 infobackground ffffff infotext 000000 \
menu ffffff menutext 000000 scrollbar ffffff threeddarkshadow 000000 threedface f0f0f0 threedhighlight 000000 \
threedlightshadow 000000 threedshadow 000000 window ffffff windowframe 000000 windowtext 000000";

/// CSS Color 4's named colours, and the system colours as Chromium has them in a light page.
fn named_colors() -> &'static std::collections::HashMap<&'static str, u32> {
    static TABLE: std::sync::OnceLock<std::collections::HashMap<&'static str, u32>> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| {
        let words: Vec<&str> = NAMED_TABLE.split(' ').filter(|w| !w.is_empty()).collect();
        let mut colors = std::collections::HashMap::new();
        colors.insert("transparent", 0u32);
        let mut i = 0;
        while i + 1 < words.len() {
            colors.insert(words[i], u32::from_str_radix(words[i + 1], 16).unwrap() << 8 | 0xFF);
            i += 2;
        }
        colors
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The compiler's bounds (`css_color::LIMITS`: 100 colours, math 100 deep).
    const LIMITS: Limits = Limits { colors: 100, math: 100 };

    fn parse(v: &str) -> Option<u32> {
        try_parse(v, &|s: &str| if s == "red" { Some(0xFF0000FF) } else if s == "blue" { Some(0x0000FFFF) } else { None }, LIMITS).map(pack)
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

    /// Chromium 143's own pixels (a canvas filled with each).
    #[test]
    fn a_grey_or_transparent_takes_the_other_colours_hue_in_a_mix() {
        let near = |v: &str, expected: [i32; 4]| {
            let c = try_color(v, LIMITS).flatten().unwrap_or_else(|| panic!("{v}"));
            let got = [24, 16, 8, 0].map(|s| (c >> s & 0xFF) as i32);
            assert!(got.iter().zip(expected).all(|(g, e)| (g - e).abs() <= 2), "{v}: {got:?}, not {expected:?}");
        };
        near("color-mix(in oklch, white 60%, oklch(56% .24 260))", [161, 199, 255, 255]);
        near("color-mix(in oklch, oklch(56% .24 260) 50%, transparent)", [0, 102, 253, 128]);
        near("color-mix(in hsl, white, blue)", [159, 159, 223, 255]);
        near("color-mix(in hwb, black 30%, rgb(0 128 255))", [0, 90, 179, 255]);
        near("color-mix(in lch, #888, rgb(255 0 0))", [205, 101, 75, 255]);
        near("color-mix(in oklch, #888 50%, rgb(255 0 0))", [202, 103, 89, 255]);
        near("color-mix(in oklch, white, black)", [99, 99, 99, 255]);
    }

    #[test]
    fn colours_without_a_function() {
        assert_eq!(try_color("#fff", LIMITS), Some(Some(0xFFFFFFFF)));
        assert_eq!(try_color("#1238", LIMITS), Some(Some(0x11223388)));
        assert_eq!(try_color(" rebeccapurple ", LIMITS), Some(Some(0x663399FF)));
        assert_eq!(try_color("transparent", LIMITS), Some(Some(0)));
        assert_eq!(try_color("canvastext", LIMITS), Some(Some(0x000000FF)));
        assert_eq!(try_color("currentcolor", LIMITS), Some(None));
        assert_eq!(try_color("#ggg", LIMITS), None);
        assert_eq!(try_color("#12345", LIMITS), None);
        assert_eq!(try_color("nope", LIMITS), None);
        // A colour of 0.5 alpha in hex: 0x80 is 0.50196..., rounded to four places, 0.502, then to 128.
        assert_eq!(try_color("#ff000080", LIMITS), Some(Some(0xFF000080)));
    }

    /// The bounds are the reader's: colours nested past `colors`, math past `math` are none within them, read with
    /// `Limits::NONE` (the SVG engine's).
    #[test]
    fn nesting_is_bounded_by_the_limits_given() {
        let named = &|s: &str| if s == "red" { Some(0xFF0000FF) } else if s == "blue" { Some(0x0000FFFF) } else { None };
        let mut nested = "red".to_string();
        for _ in 0..3 {
            nested = format!("color-mix(in srgb, {nested}, blue)");
        }
        let three = Limits { colors: 3, math: 100 };
        let four = Limits { colors: 4, math: 100 };
        assert!(try_parse(&nested, named, three).is_none(), "a colour inside three others");
        assert_eq!(try_parse(&nested, named, four).map(pack), try_parse(&nested, named, Limits::NONE).map(pack));
        assert!(try_parse(&nested, named, Limits::NONE).is_some());
        let deep = "rgb(calc(((255))) 0 0)";
        // calc() is a level, each parenthesis in it another: three.
        assert_eq!(try_parse(deep, named, Limits { colors: 2, math: 3 }).map(pack), Some(0xFF0000FF));
        assert!(try_parse(deep, named, Limits { colors: 2, math: 2 }).is_none());
        assert!(try_parse("rgb(min(max(255)) 0 0)", named, Limits { colors: 2, math: 1 }).is_none());
        assert_eq!(try_parse("rgb(min(max(255)) 0 0)", named, Limits { colors: 2, math: 2 }).map(pack), Some(0xFF0000FF));
        // A chain of operations is a level a step (an origin's channel is one).
        let chain = "rgb(from red calc(r + r + r) g b)";
        assert_eq!(try_parse(chain, named, Limits { colors: 2, math: 4 }).map(pack), Some(0xFF0000FF));
        assert!(try_parse(chain, named, Limits { colors: 2, math: 3 }).is_none());
        assert_eq!(try_color("rgb(calc(((255))) 0 0)", Limits::NONE), Some(Some(0xFF0000FF)));
        assert_eq!(try_color("rgb(calc(((255))) 0 0)", Limits { colors: 1, math: 2 }), None);
    }

    /// A mix's digits are Chromium's, whose conversions go through rounded matrices (Edge 159's own answers).
    /// `alpha()`, as Edge 159 computes and writes it.
    #[test]
    fn a_colour_with_another_alpha_is_in_its_own_space() {
        let said = |v: &str| spelled(v, &simple, LIMITS).map(|s| (s.space, s.channels.map(|c| (c.unwrap() * 1e3).round() / 1e3), s.alpha.map(|a| (a * 1e3).round() / 1e3)));
        let is = |space: &str, channels: [f64; 3], alpha: Option<f64>| Some((space.to_string(), channels, alpha));
        assert_eq!(said("alpha(from red / 50%)"), is("srgb", [1.0, 0.0, 0.0], Some(0.5)));
        assert_eq!(said("alpha(from rgb(0 51 0 / .4) / calc(alpha / 2))"), is("srgb", [0.0, 0.2, 0.0], Some(0.2)));
        assert_eq!(said("alpha(from oklch(.7 .1 200) / .3)"), is("oklch", [0.7, 0.1, 200.0], Some(0.3)));
        assert_eq!(said("alpha(from color(display-p3 1 0 0) / 2)"), is("display-p3", [1.0, 0.0, 0.0], Some(1.0)));
        assert_eq!(said("alpha(from red / none)"), is("srgb", [1.0, 0.0, 0.0], None));
        assert_eq!(said("alpha(from alpha(from red / .5) / calc(alpha * .5))"), is("srgb", [1.0, 0.0, 0.0], Some(0.25)));
        assert_eq!(try_color("alpha(from #00f / -1)", LIMITS), Some(Some(0x0000_FF00)));
        for wrong in ["alpha(from red)", "alpha(red)", "alpha(from red .5)", "alpha(from red / r)", "alpha(from red / .5 .5)", "alpha(from red, .5)"] {
            assert_eq!(try_color(wrong, LIMITS), None, "{wrong}");
        }
    }

    /// The hue of a colour nearly grey, as Edge 159 has it: none once read in another space, its own where it was written in it.
    #[test]
    fn a_colour_nearly_grey_has_no_hue_to_give() {
        let said = |v: &str| {
            let s = spelled(v, &simple, LIMITS).unwrap_or_else(|| panic!("{v}"));
            // (A hue to the degree: at so little chroma, the way to sRGB and back moves it by a tenth of one.)
            let digits = |i: usize| if i == 2 && s.space.ends_with("lch") { 0 } else { 2 };
            let said: Vec<String> = s.channels.iter().enumerate().map(|(i, c)| c.map_or("none".into(), |c| format!("{c:.*}", digits(i)))).collect();
            format!("{} {}", s.space, said.join(" "))
        };
        for (value, wanted) in [
            ("oklch(from rgb(1 2 3) l c h)", "oklch 0.08 0.01 none"), ("oklch(from rgb(10 20 30) l c h)", "oklch 0.19 0.03 249"), ("oklch(from rgb(1 2 3) l .1 calc(h + 30))", "oklch 0.08 0.10 30"),
            ("oklch(from oklch(.5 .01 100) l c h)", "oklch 0.50 0.01 100"), ("oklch(from oklch(.5 0 none) l c h)", "oklch 0.50 0.00 none"), ("oklch(from lch(50 1 100) l c h)", "oklch 0.57 0.00 none"),
            ("lch(from rgb(60 60 61) l c h)", "lch 25.34 0.64 286"), ("lch(from gray l c h)", "lch 53.58 0.01 none"), ("oklch(from gray l h c)", "oklch 0.60 none 0"),
            ("hsl(from gray h s l)", "hsl none 0.00 50.20"), ("hsl(from gray calc(h + 30) s l)", "srgb 0.50 0.50 0.50"), ("hwb(from gray h w b)", "hwb none 50.20 49.80"),
            ("color-mix(in oklch, rgb(60 60 61), red)", "oklch 0.49 0.13 29"), ("color-mix(in oklch, oklch(.5 .01 100), red)", "oklch 0.56 0.13 65"), ("color-mix(in oklch, gray, white)", "oklch 0.80 0.00 none"),
            ("color-mix(in hsl, gray, gray)", "hsl none 0.00 50.20"), ("color-mix(in hsl, gray, red)", "srgb 0.75 0.25 0.25"), ("color-mix(in oklch, oklch(.5 .01 100), oklch(.5 .01 200))", "oklch 0.50 0.01 150"),
            ("oklch(from color-mix(in oklch, gray, white) l c h)", "oklch 0.80 0.00 none"),
        ] {
            assert_eq!(said(value), wanted, "{value}");
        }
    }

    #[test]
    fn a_mix_is_written_with_chromiums_digits() {
        let named = &|s: &str| Some(match s { "red" => 0xFF0000FF, "blue" => 0x0000FFFF, "lime" => 0x00FF00FF, "white" => 0xFFFFFFFF, "#808080" => 0x808080FF, "transparent" => 0, _ => return None });
        for (value, space, channels) in [
            ("color-mix(in oklab, red 50%, transparent)", "oklab", [0.627966, 0.22488, 0.125859]),
            ("color-mix(in oklab, blue 50%, transparent)", "oklab", [0.451981, -0.0324624, -0.311523]),
            ("color-mix(in oklab, lime 50%, transparent)", "oklab", [0.866435, -0.23384, 0.179502]),
            ("color-mix(in oklab, red, blue)", "oklab", [0.539974, 0.0962086, -0.0928316]),
            ("oklab(from red l a b)", "oklab", [0.627966, 0.22488, 0.125859]),
            ("lab(from red l a b)", "lab", [54.29, 80.8198, 69.8997]),
            ("color-mix(in lab, red, blue)", "lab", [41.9277, 74.5607, -21.0676]),
            ("color-mix(in lch, red, blue)", "lch", [41.9277, 119.034, 351.112]),
            ("color-mix(in xyz, red, blue)", "xyz-d65", [0.296439, 0.142411, 0.484861]),
            ("color-mix(in xyz-d50, red, blue)", "xyz-d50", [0.289566, 0.141548, 0.364006]),
            ("color-mix(in display-p3, red, blue)", "display-p3", [0.458734, 0.100055, 0.549017]),
            ("color-mix(in srgb-linear, red, #808080)", "srgb-linear", [0.60793, 0.10793, 0.10793]),
        ] {
            let said = spelled(value, named, Limits::NONE).unwrap_or_else(|| panic!("{value}"));
            assert_eq!(said.space, space, "{value}");
            for (is, wanted) in said.channels.iter().zip(channels) {
                assert!((is.unwrap() - wanted).abs() < 1e-5 * wanted.abs().max(0.5), "{value}: {:?}, not {channels:?}", said.channels);
            }
        }
    }
}
