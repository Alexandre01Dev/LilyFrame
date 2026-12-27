//! A value on the way from one to another, of a property whose values the host does not move by themselves (`motion::
//! fields_of`): its computed values as text, as `getComputedStyle` writes them, moved part by part (CSS Values 4 §3,
//! each property's "animation type"), and given to its element as an animation's declaration at each frame
//! (`Compilation::animate_declarations`). A pair that does not interpolate has no value between: it changes halfway.
//! Measured on Chromium 152: `tests/animated_values.rs`.

use super::resolved::words;
use super::resolved::points_and_percent;
use super::transform::{compiled_length, Length};
use crate::motion::{css_color, css_number, mix};

/// What a property's values are, for what an easing that overshoots may not pass.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// Lengths, percentages, numbers, colours of any sign.
    Any,
    /// None of them below zero.
    Positive,
    /// Numbers from 0 to 1.
    Part,
    /// Whole numbers, no less than this one.
    Whole(f64),
    /// A font's weight.
    Weight,
}

/// The properties that move part by part, in the order of their names.
const MOVING: &[(&str, Kind)] = &[
    ("-webkit-text-fill-color", Kind::Any),
    ("-webkit-text-stroke-color", Kind::Any),
    ("accent-color", Kind::Any),
    ("background-color", Kind::Any),
    ("border-bottom-color", Kind::Any),
    ("border-bottom-left-radius", Kind::Positive),
    ("border-bottom-right-radius", Kind::Positive),
    ("border-image-outset", Kind::Positive),
    ("border-image-slice", Kind::Positive),
    ("border-image-width", Kind::Positive),
    ("border-left-color", Kind::Any),
    ("border-right-color", Kind::Any),
    ("border-spacing", Kind::Positive),
    ("border-top-color", Kind::Any),
    ("border-top-left-radius", Kind::Positive),
    ("border-top-right-radius", Kind::Positive),
    ("bottom", Kind::Any),
    ("caret-color", Kind::Any),
    ("color", Kind::Any),
    ("column-count", Kind::Whole(1.0)),
    ("column-gap", Kind::Positive),
    ("column-rule-color", Kind::Any),
    ("column-rule-width", Kind::Positive),
    ("column-width", Kind::Positive),
    ("contain-intrinsic-height", Kind::Positive),
    ("contain-intrinsic-width", Kind::Positive),
    ("fill", Kind::Any),
    ("fill-opacity", Kind::Part),
    ("flex-basis", Kind::Positive),
    ("flex-grow", Kind::Positive),
    ("flex-shrink", Kind::Positive),
    ("flood-color", Kind::Any),
    ("flood-opacity", Kind::Part),
    ("font-size-adjust", Kind::Positive),
    ("font-stretch", Kind::Positive),
    ("font-style", Kind::Any),
    ("font-variation-settings", Kind::Any),
    ("font-weight", Kind::Weight),
    ("height", Kind::Positive),
    ("left", Kind::Any),
    ("letter-spacing", Kind::Any),
    ("lighting-color", Kind::Any),
    ("margin-bottom", Kind::Any),
    ("margin-left", Kind::Any),
    ("margin-right", Kind::Any),
    ("margin-top", Kind::Any),
    ("math-depth", Kind::Whole(f64::NEG_INFINITY)),
    ("max-height", Kind::Positive),
    ("max-width", Kind::Positive),
    ("min-height", Kind::Positive),
    ("min-width", Kind::Positive),
    ("object-position", Kind::Any),
    ("offset-anchor", Kind::Any),
    ("offset-distance", Kind::Any),
    ("offset-position", Kind::Any),
    ("order", Kind::Whole(f64::NEG_INFINITY)),
    ("orphans", Kind::Whole(1.0)),
    ("outline-color", Kind::Any),
    ("outline-offset", Kind::Any),
    ("outline-width", Kind::Positive),
    ("padding-bottom", Kind::Positive),
    ("padding-left", Kind::Positive),
    ("padding-right", Kind::Positive),
    ("padding-top", Kind::Positive),
    ("perspective", Kind::Positive),
    ("perspective-origin", Kind::Any),
    ("right", Kind::Any),
    ("row-gap", Kind::Positive),
    ("scrollbar-color", Kind::Any),
    ("shape-image-threshold", Kind::Part),
    ("shape-margin", Kind::Positive),
    ("stop-color", Kind::Any),
    ("stop-opacity", Kind::Part),
    ("stroke", Kind::Any),
    ("stroke-dashoffset", Kind::Any),
    ("stroke-miterlimit", Kind::Positive),
    ("stroke-opacity", Kind::Part),
    ("stroke-width", Kind::Positive),
    ("tab-size", Kind::Positive),
    ("text-decoration-color", Kind::Any),
    ("text-decoration-thickness", Kind::Positive),
    ("text-emphasis-color", Kind::Any),
    ("text-indent", Kind::Any),
    ("text-size-adjust", Kind::Positive),
    ("text-underline-offset", Kind::Any),
    ("top", Kind::Any),
    ("vertical-align", Kind::Any),
    ("widows", Kind::Whole(1.0)),
    ("width", Kind::Positive),
    ("word-spacing", Kind::Any),
    ("z-index", Kind::Whole(f64::NEG_INFINITY)),
    ("zoom", Kind::Positive),
];

/// Properties beside `MOVING`'s that move by rules of their own (`between`).
const MOVING_APART: &[&str] = &[
    "corner-bottom-left-shape",
    "corner-bottom-right-shape",
    "corner-top-left-shape",
    "corner-top-right-shape",
    "aspect-ratio",
    "backdrop-filter",
    "background-position",
    "background-position-x",
    "background-position-y",
    "background-size",
    "clip-path",
    "content-visibility",
    "display",
    "filter",
    "grid-template-columns",
    "grid-template-rows",
    "mask-position",
    "mask-size",
    "offset-path",
    "offset-rotate",
    "shape-outside",
    "stroke-dasharray",
    "text-shadow",
];

/// Their names without a prefix (`moves`).
pub(super) fn moving_names() -> impl Iterator<Item = &'static str> {
    MOVING.iter().map(|&(name, _)| name).chain(MOVING_APART.iter().copied()).map(|name| name.strip_prefix("-webkit-").unwrap_or(name))
}

/// Whether some values of `property` have one between them.
pub(crate) fn moves(property: &str) -> bool {
    MOVING.binary_search_by_key(&property, |&(name, _)| name).is_ok()
        || MOVING_APART.contains(&property)
}

/// The value of `property` between two computed ones, `p` of the way (eased: it may be past them); None where they do
/// not interpolate.
pub fn between(property: &str, from: &str, to: &str, p: f64) -> Option<String> {
    let (from, to) = (from.trim(), to.trim());
    match property {
        _ if property.starts_with("--") => between_registered(from, to, p),
        "filter" | "backdrop-filter" => filters(from, to, p),
        "text-shadow" => shadows(from, to, p),
        "clip-path" | "shape-outside" | "offset-path" => shape(from, to, p),
        "background-position" | "background-position-x" | "background-position-y" | "background-size" | "mask-position" | "mask-size" => layers(from, to, p, property.ends_with("size")),
        "stroke-dasharray" => dashes(from, to, p),
        "aspect-ratio" => ratio(from, to, p),
        "corner-top-left-shape" | "corner-top-right-shape" | "corner-bottom-right-shape" | "corner-bottom-left-shape" => corner(from, to, p),
        // (Upright is a slant of none.)
        "font-style" if from != to && (from == "normal" || to == "normal") => {
            let slant = |v: &'_ str| if v == "normal" { "oblique 0deg".to_string() } else { v.to_string() };
            write_lists(&mix_lists(&parse(&slant(from)), &parse(&slant(to)), p)?, Kind::Any)
        }
        // (Along the path and from it: one turn does not become the other.)
        "offset-rotate" => {
            let turn = |v: &str| match v.strip_prefix("auto") {
                Some("") => (true, "0deg".to_string()),
                Some(angle) => (true, angle.trim().to_string()),
                None => (false, v.to_string()),
            };
            let ((along, a), (other, b)) = (turn(from), turn(to));
            let (along, angle) = if along == other {
                (along, write_lists(&mix_lists(&parse(&a), &parse(&b), p)?, Kind::Any)?)
            } else if p < 0.5 {
                (along, a)
            } else {
                (other, b)
            };
            Some(if along { format!("auto {angle}") } else { angle })
        }
        "grid-template-columns" | "grid-template-rows" => crate::motion::mix_tracks(from, to, p),
        // Shown as soon and as long as one of the two shows it (CSS Display 4 §2.9; CSS Contain 3 §4.5).
        "display" | "content-visibility" => {
            let hidden = if property == "display" { "none" } else { "hidden" };
            ((from == hidden) != (to == hidden)).then(|| if from == hidden && p > 0.0 || to == hidden && p >= 1.0 { to } else { from }.to_string())
        }
        "font-variation-settings" => {
            let (from, to) = (sorted(from), sorted(to));
            write_lists(&mix_lists(&parse(&from), &parse(&to), p)?, Kind::Any)
        }
        _ if is_sizing(property) && (keyword_size(from).is_some() || keyword_size(to).is_some()) => sizes(from, to, p),
        _ => {
            let kind = MOVING[MOVING.binary_search_by_key(&property, |&(name, _)| name).ok()?].1;
            // (`normal` spacing is none: Blink's length types.)
            let plain = |v: &str| {
                let mut lists = parse(if v == "normal" && matches!(property, "word-spacing" | "letter-spacing") { "0px" } else { v });
                // (One spacing is both.)
                if property == "border-spacing" && let [list] = &mut lists[..] && let [both] = &list[..] {
                    let other = both.clone();
                    list.push(other);
                }
                lists
            };
            write_lists(&mix_lists(&plain(from), &plain(to), p)?, kind)
        }
    }
}

/// The sizes of a box, which a keyword may give (CSS Values 5 §10.4).
pub(super) fn is_sizing(property: &str) -> bool {
    matches!(property, "width" | "height" | "min-width" | "min-height" | "max-width" | "max-height")
}

const SIZES: [&str; 5] = ["auto", "min-content", "max-content", "fit-content", "stretch"];

/// The keyword a size is of, alone or in a `calc-size()`, with how many times it, the pixels and the percentage.
pub(super) fn keyword_size(value: &str) -> Option<(usize, [f64; 3])> {
    if let Some(at) = SIZES.iter().position(|keyword| *keyword == value) {
        return Some((at, [1.0, 0.0, 0.0]));
    }
    let size = crate::values::calc_size(value, true).filter(|_| value.starts_with("calc-size("))?;
    let (basis, bound) = (size.unit.0 >> 8 & 0xF, size.unit.0 >> 12 & 0xF);
    if size.unit.0 & 0xFF != crate::ui::UiLengthUnit::Size.0 || bound != 0 {
        return None;
    }
    let bits = size.value.to_bits();
    let [times, points] = [bits as u32, (bits >> 32) as u32].map(|bits| f64::from(f32::from_bits(bits)));
    Some((basis as usize, [times, points, f64::from(f32::from_bits(size.reserved))]))
}

/// Between a size keyword and a length, or two calculations of the same keyword's: `calc-size()` of it.
fn sizes(from: &str, to: &str, p: f64) -> Option<String> {
    let of = |value: &str| {
        keyword_size(value).map(|(keyword, parts)| (Some(keyword), parts)).or_else(|| {
            let length = match &parse(value)[..] {
                [one] if one.len() == 1 => length_of(&one[0])?,
                _ => return None,
            };
            Some((None, [0.0, length.points, length.fraction * 100.0]))
        })
    };
    let ((a, from), (b, to)) = (of(from)?, of(to)?);
    let keyword = SIZES[a.or(b).filter(|at| a.is_none_or(|a| a == *at) && b.is_none_or(|b| b == *at))?];
    let [times, points, percent] = std::array::from_fn(|i| lerp(from[i], to[i], p));
    // (All of the keyword and nothing else is the keyword.)
    if (times, points, percent) == (1.0, 0.0, 0.0) {
        return Some(keyword.into());
    }
    let percent = if percent == 0.0 { String::new() } else { format!(" + {}%", css_number(percent)) };
    Some(format!("calc-size({keyword}, size * {} + {}px{percent})", css_number(times), css_number(points)))
}

/// The value of a registered custom property between two computed ones; None where they do not interpolate.
pub(crate) fn between_registered(from: &str, to: &str, p: f64) -> Option<String> {
    use crate::motion::{unmarked, WHOLE};
    let moved = write_lists(&mix_lists(&parse(unmarked(from)), &parse(unmarked(to)), p)?, Kind::Any)?;
    if !(from.contains(WHOLE) && to.contains(WHOLE)) {
        return Some(moved);
    }
    // (The nearest whole number, away from 0 halfway.)
    let whole = |word: &str| match word.strip_suffix(',') {
        Some(number) => crate::number::parse_double(number).map(|n| format!("{},", css_number(n.round() + 0.0))),
        None => crate::number::parse_double(word).map(|n| css_number(n.round() + 0.0)),
    };
    moved.split(' ').map(whole).collect::<Option<Vec<_>>>().map(|all| all.join(" "))
}

/// Two superellipses, by how far each one's middle is from its corner (CSS Borders 4 §corner-shape-interpolation).
fn corner(from: &str, to: &str, p: f64) -> Option<String> {
    let middle = |v: &str| -> Option<f64> {
        let s = match v.strip_prefix("superellipse(")?.strip_suffix(')')? {
            "infinity" => return Some(1.0),
            "-infinity" => return Some(0.0),
            s => crate::number::parse_double(s)?,
        };
        let half = 0.5f64.powf(1.0 / s.abs().exp2());
        Some(if s < 0.0 { 1.0 - half } else { half })
    };
    let at = lerp(middle(from)?, middle(to)?, p).clamp(0.0, 1.0);
    let of = |half: f64| (0.5f64.ln() / half.ln()).log2();
    let s = match at {
        1.0 => "infinity".to_string(),
        0.0 => "-infinity".to_string(),
        _ => css_number(if at < 0.5 { -of(1.0 - at) } else { of(at) } + 0.0),
    };
    Some(format!("superellipse({s})"))
}

/// A part of a value.
#[derive(Clone, Debug, PartialEq)]
enum Part {
    Number(f64),
    Length(Length),
    /// Of what the property says (`0%` stays one: the background's of a page).
    Percent(f64),
    /// A number and its unit, an angle's or a time's.
    Unit(f64, String),
    Color(u32),
    /// One not of the old notations: its lightness, its two axes in Oklab and its alpha.
    Wide([f64; 4]),
    Function(String, Vec<Vec<Part>>),
    /// A word, a string, a slash.
    Text(String),
}

/// Lists separated by commas of parts separated by spaces.
fn parse(value: &str) -> Vec<Vec<Part>> {
    let mut lists = vec![Vec::new()];
    for word in words(value) {
        if word == "," {
            lists.push(Vec::new());
        } else {
            lists.last_mut().expect("one").push(part(word));
        }
    }
    lists
}

fn part(word: &str) -> Part {
    if word.starts_with(['"', '\'', '/']) {
        return Part::Text(word.to_string());
    }
    let lower = word.to_ascii_lowercase();
    if let Some(n) = crate::number::parse_double(&lower).filter(|n| n.is_finite()) {
        return Part::Number(n);
    }
    if crate::css_color::is_wide(&lower)
        && let Some(c) = crate::css_color::try_parse(&lower, &crate::css_color::simple)
    {
        let (l, a, b) = crate::css_color::oklab(c);
        return Part::Wide([l, a, b, c.a]);
    }
    if let Some(Some(color)) = super::paint::try_color(&lower) {
        return Part::Color(color);
    }
    if let Some(n) = lower.strip_suffix('%').and_then(crate::number::parse_double).filter(|n| n.is_finite()) {
        return Part::Percent(n);
    }
    if let Some(length) = compiled_length(&lower) {
        return Part::Length(length);
    }
    let digits = lower.len() - lower.trim_start_matches(|c: char| c.is_ascii_digit() || matches!(c, '.' | '+' | '-')).len();
    if let Some(n) = (digits > 0).then(|| crate::number::parse_double(&lower[..digits])).flatten() {
        return Part::Unit(n, lower[digits..].to_string());
    }
    if let Some(open) = word.find('(').filter(|_| word.ends_with(')') && !lower.starts_with("url(")) {
        return Part::Function(lower[..open].to_string(), parse(&word[open + 1..word.len() - 1]));
    }
    Part::Text(word.to_string())
}

/// A length, a percentage or a zero as a length.
fn length_of(part: &Part) -> Option<Length> {
    match part {
        Part::Length(l) => Some(*l),
        Part::Percent(n) => Some(Length { points: 0.0, fraction: n / 100.0 }),
        Part::Number(0.0) => Some(Length::ZERO),
        _ => None,
    }
}

fn lerp(a: f64, b: f64, p: f64) -> f64 {
    a + (b - a) * p
}

fn mix_length(a: Length, b: Length, p: f64) -> Length {
    Length { points: lerp(a.points, b.points, p), fraction: lerp(a.fraction, b.fraction, p) }
}

fn mix_part(a: &Part, b: &Part, p: f64) -> Option<Part> {
    Some(match (a, b) {
        (Part::Number(a), Part::Number(b)) => Part::Number(lerp(*a, *b, p)),
        (Part::Percent(a), Part::Percent(b)) => Part::Percent(lerp(*a, *b, p)),
        (Part::Number(_) | Part::Length(_) | Part::Percent(_), Part::Number(_) | Part::Length(_) | Part::Percent(_)) => Part::Length(mix_length(length_of(a)?, length_of(b)?, p)),
        (Part::Unit(a, unit), Part::Unit(b, other)) if unit == other => Part::Unit(lerp(*a, *b, p), unit.clone()),
        (Part::Color(a), Part::Color(b)) => Part::Color(mix(*a, *b, p)),
        (Part::Color(_) | Part::Wide(_), Part::Color(_) | Part::Wide(_)) => Part::Wide(mix_wide(wide_of(a)?, wide_of(b)?, p)),
        (Part::Function(name, a), Part::Function(other, b)) if name == other && !name.ends_with("gradient") => Part::Function(name.clone(), mix_lists(a, b, p)?),
        _ if a == b => a.clone(),
        _ => return None,
    })
}

/// A colour in Oklab, with its alpha.
fn wide_of(part: &Part) -> Option<[f64; 4]> {
    match part {
        Part::Wide(c) => Some(*c),
        Part::Color(c) => {
            let channel = |shift: u32| f64::from(c >> shift & 0xFF) / 255.0;
            let (l, a, b) = crate::css_color::oklab(crate::css_color::Rgb { r: channel(24), g: channel(16), b: channel(8), a: channel(0) });
            Some([l, a, b, channel(0)])
        }
        _ => None,
    }
}

/// Between two colours in Oklab, by their alpha (CSS Color 4 §12.3).
fn mix_wide(from: [f64; 4], to: [f64; 4], p: f64) -> [f64; 4] {
    let alpha = lerp(from[3], to[3], p);
    let mixed = |i: usize| if alpha > 0.0 { lerp(from[i] * from[3], to[i] * to[3], p) / alpha } else { 0.0 };
    [mixed(0), mixed(1), mixed(2), alpha.clamp(0.0, 1.0)]
}

fn mix_list(a: &[Part], b: &[Part], p: f64) -> Option<Vec<Part>> {
    (a.len() == b.len()).then(|| a.iter().zip(b).map(|(a, b)| mix_part(a, b, p)).collect::<Option<_>>()).flatten()
}

fn mix_lists(a: &[Vec<Part>], b: &[Vec<Part>], p: f64) -> Option<Vec<Vec<Part>>> {
    (a.len() == b.len()).then(|| a.iter().zip(b).map(|(a, b)| mix_list(a, b, p)).collect::<Option<_>>()).flatten()
}

fn write_part(part: &Part, kind: Kind) -> Option<String> {
    let least = if matches!(kind, Kind::Any) { f64::NEG_INFINITY } else { 0.0 };
    Some(match part {
        Part::Number(n) => css_number(match kind {
            Kind::Any => *n,
            Kind::Positive => n.max(0.0),
            Kind::Part => n.clamp(0.0, 1.0),
            // (A half goes up, `RoundHalfTowardsPositiveInfinity`.)
            Kind::Whole(least) => (n + 0.5).floor().max(least),
            Kind::Weight => n.clamp(1.0, 1000.0),
        }),
        Part::Length(l) => {
            // (A `calc()` keeps what it says: what reads it clamps it.)
            let l = if l.points == 0.0 || l.fraction == 0.0 { Length { points: l.points.max(least), fraction: l.fraction.max(least) } } else { *l };
            points_and_percent(l.points, l.fraction * 100.0)
        }
        Part::Percent(n) => format!("{}%", css_number(n.max(least))),
        Part::Unit(n, unit) => format!("{}{unit}", css_number(n.max(least))),
        Part::Color(c) => css_color(*c),
        Part::Wide([l, a, b, alpha]) => {
            let alpha = if *alpha < 1.0 { format!(" / {}", css_number(*alpha)) } else { String::new() };
            format!("oklab({} {} {}{alpha})", css_number(*l), css_number(*a), css_number(*b))
        }
        Part::Function(name, lists) => format!("{name}({})", write_lists(lists, kind)?),
        Part::Text(text) => text.clone(),
    })
}

fn write_list(parts: &[Part], kind: Kind) -> Option<String> {
    Some(parts.iter().map(|part| write_part(part, kind)).collect::<Option<Vec<_>>>()?.join(" "))
}

fn write_lists(lists: &[Vec<Part>], kind: Kind) -> Option<String> {
    Some(lists.iter().map(|list| write_list(list, kind)).collect::<Option<Vec<_>>>()?.join(", "))
}

/// Two lists of filter functions (Filter Effects 1 §12): each with the one in its place, those the shorter one lacks from
/// what changes nothing.
fn filters(from: &str, to: &str, p: f64) -> Option<String> {
    let list = |v: &str| -> Option<Vec<(String, Vec<Part>)>> {
        if v == "none" {
            return Some(Vec::new());
        }
        let one = |part: &Part| match part {
            Part::Function(name, lists) if lists.len() == 1 => Some((name.clone(), if lists[0].is_empty() { nothing(name, true)? } else { lists[0].clone() })),
            _ => None,
        };
        parse(v).first()?.iter().map(one).collect()
    };
    /// What a filter function takes when it has no argument, or to change nothing.
    fn nothing(name: &str, default: bool) -> Option<Vec<Part>> {
        let zero = || Part::Length(Length { points: 0.0, fraction: 0.0 });
        Some(match name {
            "blur" => vec![zero()],
            "hue-rotate" => vec![Part::Unit(0.0, "deg".into())],
            "brightness" | "contrast" | "saturate" | "opacity" => vec![Part::Number(1.0)],
            "grayscale" | "invert" | "sepia" => vec![Part::Number(f64::from(u8::from(default)))],
            "drop-shadow" if !default => vec![Part::Color(0), zero(), zero(), zero()],
            _ => return None,
        })
    }
    let (a, b) = (list(from)?, list(to)?);
    let mut out = Vec::new();
    for i in 0..a.len().max(b.len()) {
        let name = a.get(i).or(b.get(i))?.0.as_str();
        let side = |list: &[(String, Vec<Part>)]| match list.get(i) {
            Some((own, parts)) => (own == name).then(|| parts.clone()),
            None => nothing(name, false),
        };
        // (A percentage is the number it is of one.)
        let number = |part: Part| match part {
            Part::Percent(n) => Part::Number(n / 100.0),
            other => other,
        };
        let (a, b) = (side(&a)?.into_iter().map(number).collect::<Vec<_>>(), side(&b)?.into_iter().map(number).collect::<Vec<_>>());
        let mut parts = mix_list(&a, &b, p)?;
        let kind = match name {
            "hue-rotate" => Kind::Any,
            "grayscale" | "invert" | "sepia" | "opacity" => Kind::Part,
            "drop-shadow" => {
                if let Some(Part::Length(blur)) = parts.get_mut(3) {
                    blur.points = blur.points.max(0.0);
                }
                Kind::Any
            }
            _ => Kind::Positive,
        };
        out.push(format!("{name}({})", write_list(&parts, kind)?));
    }
    Some(if out.is_empty() { "none".into() } else { out.join(" ") })
}

/// Two lists of shadows (CSS Backgrounds 3 §7.1), the shorter one's others transparent and of no size.
fn shadows(from: &str, to: &str, p: f64) -> Option<String> {
    let list = |v: &str| if v == "none" { Vec::new() } else { parse(v) };
    let (a, b) = (list(from), list(to));
    let zero = || Part::Length(Length { points: 0.0, fraction: 0.0 });
    let none = vec![Part::Color(0), zero(), zero(), zero()];
    let mut out = Vec::new();
    for i in 0..a.len().max(b.len()) {
        let mut parts = mix_list(a.get(i).unwrap_or(&none), b.get(i).unwrap_or(&none), p)?;
        if let Some(Part::Length(blur)) = parts.get_mut(3) {
            blur.points = blur.points.max(0.0);
        }
        out.push(write_list(&parts, Kind::Any)?);
    }
    Some(if out.is_empty() { "none".into() } else { out.join(", ") })
}

/// Lists of a background's or a mask's sizes or positions, repeated until both are as long (Web Animations 1's
/// "repeatable list"); a layer whose sizes do not interpolate (`cover`, `auto` and a length) changes halfway by itself.
fn layers(from: &str, to: &str, p: f64, sizes: bool) -> Option<String> {
    let (a, b) = (parse(from), parse(to));
    let count = least_common_multiple(a.len(), b.len())?;
    let kind = if sizes { Kind::Positive } else { Kind::Any };
    let one = |i: usize| -> Option<String> {
        let (mut x, mut y) = (a[i % a.len()].clone(), b[i % b.len()].clone());
        if sizes {
            let auto = || Part::Text("auto".into());
            for parts in [&mut x, &mut y] {
                if parts.len() == 1 && !matches!(&parts[0], Part::Text(word) if word != "auto") {
                    parts.push(auto());
                }
            }
        }
        let each = |x: &Part, y: &Part| mix_part(x, y, p).or_else(|| sizes.then(|| if p < 0.5 { x.clone() } else { y.clone() }));
        let mixed = if x.len() == y.len() { x.iter().zip(&y).map(|(x, y)| each(x, y)).collect::<Option<Vec<_>>>() } else { None };
        write_list(&mixed.or_else(|| sizes.then(|| if p < 0.5 { x } else { y }))?, kind)
    };
    Some((0..count).map(one).collect::<Option<Vec<_>>>()?.join(", "))
}

/// The least number both divide; None past what a list is worth (a page may write two long ones of prime lengths).
fn least_common_multiple(a: usize, b: usize) -> Option<usize> {
    let (mut x, mut y) = (a, b);
    while y != 0 {
        (x, y) = (y, x % y);
    }
    (a / x.max(1)).checked_mul(b).filter(|&count| (1..=1024).contains(&count))
}

/// Two `stroke-dasharray` (SVG 2 §13.5.6), repeated until both are as long.
fn dashes(from: &str, to: &str, p: f64) -> Option<String> {
    let list = |v: &str| -> Vec<Part> { if v == "none" { Vec::new() } else { parse(v).into_iter().flatten().collect() } };
    let (a, b) = (list(from), list(to));
    let count = least_common_multiple(a.len(), b.len())?;
    let one = |i: usize| write_part(&mix_part(&a[i % a.len()], &b[i % b.len()], p)?, Kind::Positive);
    Some((0..count).map(one).collect::<Option<Vec<_>>>()?.join(", "))
}

/// Two ratios, by their logarithms (CSS Sizing 4 §5.1.3); none from or to `auto`.
fn ratio(from: &str, to: &str, p: f64) -> Option<String> {
    let read = |v: &str| -> Option<f64> {
        let (a, b) = v.split_once('/').unwrap_or((v, "1"));
        let ratio = crate::number::parse_double(a.trim())? / crate::number::parse_double(b.trim())?;
        (ratio.is_finite() && ratio > 0.0).then(|| ratio.ln())
    };
    Some(format!("{} / 1", css_number(lerp(read(from)?, read(to)?, p).exp())))
}

/// A list between commas in the order of its words (`font-variation-settings`: its axes in any order).
fn sorted(value: &str) -> String {
    let mut axes = crate::motion::top_level(value, ',');
    axes.sort_unstable();
    axes.join(",")
}

/// Two basic shapes of one kind in one box (CSS Shapes 1 §3.4): `rect()` and `xywh()` as the `inset()` they are.
fn shape(from: &str, to: &str, p: f64) -> Option<String> {
    let read = |v: &str| -> Option<(Shape, String)> {
        let all = words(v);
        let (shapes, boxes): (Vec<&str>, Vec<&str>) = all.iter().partition(|word| word.ends_with(')'));
        let [shape] = shapes[..] else { return None };
        // (The box said is the one meant by none: `border-box`.)
        Some((Shape::read(shape)?, boxes.iter().filter(|&&b| b != "border-box").copied().collect::<Vec<_>>().join(" ")))
    };
    let ((a, within), (b, other)) = (read(from)?, read(to)?);
    if within != other {
        return None;
    }
    let mut out = match (a, b) {
        (Shape::Path(rule, a), Shape::Path(other, b)) if rule == other => {
            let data = super::svg_values::path_between(&a, &b, p)?;
            if rule { format!("path(evenodd, \"{data}\")") } else { format!("path(\"{data}\")") }
        }
        (Shape::Inset(a, r), Shape::Inset(b, s)) => {
            let sides: Vec<Part> = mix_list(&a, &b, p)?;
            let corners = if r.is_none() && s.is_none() {
                String::new()
            } else {
                let square = || vec![Part::Length(Length { points: 0.0, fraction: 0.0 }); 8];
                let all = mix_list(&r.unwrap_or_else(square), &s.unwrap_or_else(square), p)?;
                let (across, down) = (write_four(&all[..4], Kind::Positive)?, write_four(&all[4..], Kind::Positive)?);
                if across == down { format!(" round {across}") } else { format!(" round {across} / {down}") }
            };
            format!("inset({}{corners})", write_four(&sides, Kind::Any)?)
        }
        (Shape::Round(name, a, at), Shape::Round(other, b, to)) if name == other => {
            let radii = write_list(&mix_list(&a, &b, p)?, Kind::Positive)?;
            // (The centre when neither says one.)
            if at.is_none() && to.is_none() {
                format!("{name}({radii})")
            } else {
                let half = || vec![Part::Percent(50.0); 2];
                format!("{name}({radii} at {})", write_list(&mix_list(&at.unwrap_or_else(half), &to.unwrap_or_else(half), p)?, Kind::Any)?)
            }
        }
        (Shape::Polygon(rule, a), Shape::Polygon(other, b)) if rule == other => {
            let points = write_lists(&mix_lists(&a, &b, p)?, Kind::Any)?;
            if rule { format!("polygon(evenodd, {points})") } else { format!("polygon({points})") }
        }
        _ => return None,
    };
    if !within.is_empty() {
        out.push(' ');
        out.push_str(&within);
    }
    Some(out)
}

/// A basic shape: a rule is whether it is `evenodd`.
enum Shape {
    /// Its four distances (top, right, bottom, left), and its corners' eight radii.
    Inset(Vec<Part>, Option<Vec<Part>>),
    /// `circle` or `ellipse`: its radii, and its centre when it says one.
    Round(String, Vec<Part>, Option<Vec<Part>>),
    Polygon(bool, Vec<Vec<Part>>),
    Path(bool, String),
}

impl Shape {
    fn read(value: &str) -> Option<Shape> {
        let (name, inside) = value.strip_suffix(')')?.split_once('(')?;
        let name = name.to_ascii_lowercase();
        let lists = || parse(inside);
        let one = || lists().into_iter().next().unwrap_or_default();
        let length = length_of;
        // (From the far side: `calc(100% - x - y)`.)
        let rest = |a: Length, b: Length| Part::Length(Length { points: -a.points - b.points, fraction: 1.0 - a.fraction - b.fraction });
        let nothing = Length { points: 0.0, fraction: 0.0 };
        let is = |part: &Part, word: &str| matches!(part, Part::Text(text) if text.eq_ignore_ascii_case(word));
        Some(match name.as_str() {
            "inset" | "rect" | "xywh" => {
                let mut parts = one();
                let round = parts.iter().position(|part| is(part, "round")).map(|at| {
                    let radii = parts.split_off(at);
                    corners(&radii[1..])
                });
                let round = match round {
                    Some(radii) => Some(radii?),
                    None => None,
                };
                let sides = match name.as_str() {
                    "inset" => four(&parts)?,
                    "rect" => {
                        let [top, right, bottom, left] = &parts[..] else { return None };
                        // (`auto`: the box's own side.)
                        let start = |part: &Part| if is(part, "auto") { Some(nothing) } else { length(part) };
                        let end = |part: &Part| if is(part, "auto") { Some(Part::Length(nothing)) } else { length(part).map(|l| rest(l, nothing)) };
                        vec![Part::Length(start(top)?), end(right)?, end(bottom)?, Part::Length(start(left)?)]
                    }
                    _ => {
                        let [x, y, width, height] = &parts[..] else { return None };
                        let (x, y) = (length(x)?, length(y)?);
                        vec![Part::Length(y), rest(x, length(width)?), rest(y, length(height)?), Part::Length(x)]
                    }
                };
                Shape::Inset(sides, round)
            }
            "circle" | "ellipse" => {
                let mut parts = one();
                let at = parts.iter().position(|part| is(part, "at")).map(|at| parts.split_off(at)[1..].to_vec());
                if parts.is_empty() {
                    parts = vec![Part::Text("closest-side".into()); if name == "circle" { 1 } else { 2 }];
                }
                let at = match at {
                    Some(at) => Some(place(&at)?),
                    None => None,
                };
                Shape::Round(name, parts, at)
            }
            "polygon" => {
                let mut points = lists();
                let rule = points.first().filter(|first| first.len() == 1).map(|first| is(&first[0], "evenodd"));
                if rule.is_some() {
                    points.remove(0);
                }
                Shape::Polygon(rule.unwrap_or(false), points)
            }
            "path" => {
                let words = words(inside);
                let data = words.last()?.trim_matches(['"', '\'']);
                Shape::Path(words.first()?.eq_ignore_ascii_case("evenodd"), data.to_string())
            }
            _ => return None,
        })
    }
}

/// A centre's two distances, its sides' names as percentages.
fn place(parts: &[Part]) -> Option<Vec<Part>> {
    let text = super::resolved::place(&write_list(parts, Kind::Any)?);
    let place = parse(&text).into_iter().next()?;
    (place.len() == 2).then_some(place)
}

/// Four sides' values as few as say them.
fn write_four(parts: &[Part], kind: Kind) -> Option<String> {
    let all = parts.iter().map(|part| write_part(part, kind)).collect::<Option<Vec<_>>>()?;
    let told = if all[1] != all[3] { 4 } else if all[0] != all[2] { 3 } else if all[0] != all[1] { 2 } else { 1 };
    Some(all[..told].join(" "))
}

/// One to four values for four sides.
fn four(parts: &[Part]) -> Option<Vec<Part>> {
    let at = |i: usize| parts[i].clone();
    Some(match parts.len() {
        1 => vec![at(0), at(0), at(0), at(0)],
        2 => vec![at(0), at(1), at(0), at(1)],
        3 => vec![at(0), at(1), at(2), at(1)],
        4 => parts.to_vec(),
        _ => return None,
    })
}

/// Corners' radii, `a b c d / e f g h`: the eight of them.
fn corners(parts: &[Part]) -> Option<Vec<Part>> {
    let slash = parts.iter().position(|part| matches!(part, Part::Text(text) if text == "/"));
    let mut across = four(&parts[..slash.unwrap_or(parts.len())])?;
    let down = if let Some(at) = slash { four(&parts[at + 1..])? } else { across.clone() };
    across.extend(down);
    Some(across)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_are_in_order() {
        assert!(MOVING.is_sorted_by_key(|&(name, _)| name));
    }

    #[test]
    fn values_past_their_ends_keep_to_what_the_property_takes() {
        for (property, from, to, p, told) in [
            ("filter", "blur(4px)", "blur(0px)", 1.5, Some("blur(0px)")),
            ("filter", "opacity(0)", "opacity(1)", 1.5, Some("opacity(1)")),
            ("filter", "none", "url(\"#a\")", 0.5, None),
            ("filter", "drop-shadow(rgb(255, 0, 0) 0px 0px 0px)", "none", 0.5, Some("drop-shadow(rgba(255, 0, 0, 0.5) 0px 0px 0px)")),
            ("flex-grow", "0", "1", -0.5, Some("0")),
            ("z-index", "0", "-5", 0.5, Some("-2")),
            ("column-count", "1", "3", -1.0, Some("1")),
            ("font-weight", "400", "900", 2.0, Some("1000")),
            ("outline-offset", "2px", "0px", 2.0, Some("-2px")),
            ("background-size", "50% 50%", "0% 50%", 2.0, Some("0% 50%")),
            ("display", "none", "block", 0.01, Some("block")),
            ("display", "block", "none", 0.99, Some("block")),
            ("display", "block", "none", 1.0, Some("none")),
            ("display", "flex", "block", 0.7, None),
        ] {
            assert_eq!(between(property, from, to, p).as_deref(), told, "{property}: {from} to {to} at {p}");
        }
    }

    #[test]
    fn a_page_s_long_lists_are_bounded() {
        let list = |count: usize| vec!["1px"; count].join(", ");
        assert_eq!(between("stroke-dasharray", &list(997), &list(991), 0.5), None);
        assert!(between("stroke-dasharray", &list(4), &list(6), 0.5).is_some_and(|v| v.split(',').count() == 12));
    }
}
