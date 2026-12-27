//! Whether CSS refuses a gradient (CSS Images 4 §3, as Chromium parses it): the declaration holding it is then dropped, or
//! unset when a variable was put in it, and nothing is drawn. VS Code's connected tab writes `linear-gradient(var(--a) 1px,
//! transparent 1px)`, whose variable is there and empty: a grey box, the one of what is valid and cannot be drawn
//! (`finish_paint`). So only what is surely invalid is refused: a function not known here, an escape, a prefixed form pass.

use crate::supported::{colour, parts, COLOUR_FUNCTIONS, MATH_FUNCTIONS};
use crate::validity::{past_string, scan_number, LENGTH_UNITS};

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Linear,
    Radial,
    Conic,
}

/// A part of an argument, by what it may stand for.
#[derive(Clone, Copy, PartialEq)]
enum Part<'a> {
    Colour,
    Length,
    Percent,
    Angle,
    Zero,
    /// A length, a percentage or an angle: its type is not looked at.
    Math,
    Word(&'a str),
    /// What no gradient takes.
    Refused,
}

/// Whether a value (lower case, its variables replaced) holds a gradient the browser refuses, read once for a text
/// (`known.rs`): a declaration is asked it by its property's grammar, by its cascade and as it is applied.
pub(crate) fn refused(value: &str) -> bool {
    thread_local! {
        static KNOWN: std::cell::RefCell<crate::known::Known<bool>> = std::cell::RefCell::default();
    }
    crate::known::known_or(&KNOWN, value, || Some(refused_as_read(value))).unwrap_or(false)
}

/// `refused`, in one pass, whatever the value nests.
fn refused_as_read(value: &str) -> bool {
    let b = value.as_bytes();
    let (mut i, mut name) = (0, 0);
    while i < b.len() {
        match b[i] {
            quote @ (b'"' | b'\'') => {
                i = past_string(b, i + 1, quote);
                name = i;
            }
            b'\\' => i += 2,
            b'(' => {
                let word = &value[name..i];
                let kind = kind(word);
                if kind.is_some() || word == "url" {
                    let Some(end) = closing(b, i, word == "url") else { return false };
                    if kind.is_some_and(|kind| invalid(kind, &value[i + 1..end])) {
                        return true;
                    }
                    i = end;
                }
                i += 1;
                name = i;
            }
            c if c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_') || c >= 0x80 => i += 1,
            _ => {
                i += 1;
                name = i;
            }
        }
    }
    false
}

fn kind(name: &str) -> Option<Kind> {
    match name.strip_prefix("repeating-").unwrap_or(name) {
        "linear-gradient" => Some(Kind::Linear),
        "radial-gradient" => Some(Kind::Radial),
        "conic-gradient" => Some(Kind::Conic),
        _ => None,
    }
}

/// Where the bracket open at `open` closes; an unquoted url()'s address holds no bracket.
fn closing(b: &[u8], open: usize, url: bool) -> Option<usize> {
    let (mut i, mut depth) = (open + 1, 1);
    while i < b.len() {
        match b[i] {
            quote @ (b'"' | b'\'') => {
                i = past_string(b, i + 1, quote);
                continue;
            }
            b'\\' => i += 1,
            b'(' if !url => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    None
}

fn invalid(kind: Kind, arguments: &str) -> bool {
    if arguments.contains(['\\', '"', '\'']) || arguments.contains("/*") {
        return false;
    }
    let Some(texts) = parts(arguments) else { return false };
    // One part not known here, and the gradient is not judged.
    let Some(found) = texts.iter().map(|t| if *t == "," { Some(Part::Word(",")) } else { part(t) }).collect::<Option<Vec<_>>>() else {
        return false;
    };
    let mut groups = found.split(|p| *p == Part::Word(",")).peekable();
    // What comes before the stops has no colour.
    if groups.peek().is_some_and(|first| !first.contains(&Part::Colour)) {
        let first = groups.next().unwrap_or(&[]);
        if !before_stops(kind, first) {
            return true;
        }
    }
    // Colour stops, and at most one hint between two of them.
    let mut hint = true;
    for group in groups {
        match stop(kind, group) {
            Some(colour) if colour || !hint => hint = !colour,
            _ => return true,
        }
    }
    hint
}

/// What a part is; None when it may be anything.
fn part(text: &str) -> Option<Part<'_>> {
    if let Some(name) = text.ends_with(')').then(|| &text[..text.find('(').unwrap_or(0)]) {
        return match name {
            _ if COLOUR_FUNCTIONS.contains(&name) => Some(if colour(text) { Part::Colour } else { Part::Refused }),
            _ if MATH_FUNCTIONS.contains(&name) => Some(Part::Math),
            _ => None,
        };
    }
    if text == "/" {
        return Some(Part::Refused);
    }
    if let Some(end) = scan_number(text.as_bytes(), 0, true) {
        return Some(match &text[end..] {
            "" if text.parse::<f64>().is_ok_and(|n| n == 0.0) => Part::Zero,
            "%" => Part::Percent,
            "deg" | "grad" | "rad" | "turn" => Part::Angle,
            "cap" | "rcap" | "rex" | "ic" | "ric" | "rch" => Part::Length,
            unit if unit != "fr" && LENGTH_UNITS.contains(&unit) => Part::Length,
            // (`0%red`: two parts written together.)
            unit if unit.starts_with('%') => return None,
            _ => Part::Refused,
        });
    }
    Some(if colour(text) { Part::Colour } else { Part::Word(text) })
}

/// A stop (true), a hint (false), or neither: a colour with up to two positions beside each other, or a position alone.
fn stop(kind: Kind, group: &[Part]) -> Option<bool> {
    let position = |p: &Part| match p {
        Part::Percent | Part::Zero | Part::Math => true,
        Part::Length => kind != Kind::Conic,
        Part::Angle => kind == Kind::Conic,
        _ => false,
    };
    match group {
        [Part::Colour, rest @ ..] | [rest @ .., Part::Colour] if rest.len() <= 2 && rest.iter().all(position) => Some(true),
        [one] if position(one) => Some(false),
        _ => None,
    }
}

/// Whether a first argument without a colour is one: a direction, a shape, a size, a centre, a colour space.
fn before_stops(kind: Kind, group: &[Part]) -> bool {
    let word = |p: Option<&Part>, words: &[&str]| matches!(p, Some(Part::Word(w)) if words.contains(w));
    let mut group = group.to_vec();
    // `in <space> [<which> hue]`, before or after the rest (a space not known is let through: the reader's to judge).
    let mut spaced = false;
    if let Some(at) = group.iter().position(|p| *p == Part::Word("in")) {
        if !matches!(group.get(at + 1), Some(Part::Word(_))) {
            return false;
        }
        let hue = word(group.get(at + 2), &["shorter", "longer", "increasing", "decreasing"]) && word(group.get(at + 3), &["hue"]);
        group.drain(at..at + if hue { 4 } else { 2 });
        spaced = true;
    }
    if group.is_empty() {
        return spaced;
    }
    let turned = |p: &Part| matches!(p, Part::Angle | Part::Zero | Part::Math);
    if kind == Kind::Linear {
        return match &group[..] {
            [Part::Word("to"), Part::Word(side)] => across(side).is_some(),
            [Part::Word("to"), Part::Word(a), Part::Word(b)] => matches!((across(a), across(b)), (Some(a), Some(b)) if a != b),
            [one] => turned(one),
            _ => false,
        };
    }
    let (before, centre) = match group.iter().position(|p| *p == Part::Word("at")) {
        Some(at) => (&group[..at], Some(&group[at + 1..])),
        None => (&group[..], None),
    };
    if centre.is_some_and(|centre| !is_centre(centre)) {
        return false;
    }
    if kind == Kind::Conic {
        return match before {
            [] => true,
            [Part::Word("from"), angle] => turned(angle),
            _ => false,
        };
    }
    let (mut circle, mut ellipse, mut extents, mut sizes) = (0, 0, 0, Vec::new());
    for p in before {
        match p {
            Part::Word("circle") => circle += 1,
            Part::Word("ellipse") => ellipse += 1,
            Part::Word("closest-side" | "closest-corner" | "farthest-side" | "farthest-corner") => extents += 1,
            Part::Length | Part::Percent | Part::Zero | Part::Math => sizes.push(*p),
            _ => return false,
        }
    }
    // A circle has one size, a length; an ellipse two.
    circle + ellipse <= 1
        && extents <= 1
        && match &sizes[..] {
            [] => true,
            [one] => extents == 0 && ellipse == 0 && *one != Part::Percent,
            [_, _] => extents == 0 && circle == 0,
            _ => false,
        }
}

/// Whether a side's word is across (left, right) or not (top, bottom); None for another word.
fn across(side: &str) -> Option<bool> {
    match side {
        "left" | "right" => Some(true),
        "top" | "bottom" => Some(false),
        _ => None,
    }
}

/// A centre, after `at`: one or two places, or two sides each with how far from it.
fn is_centre(places: &[Part]) -> bool {
    let far = |p: &Part| matches!(p, Part::Length | Part::Percent | Part::Zero | Part::Math);
    let side = |p: &Part| match p {
        Part::Word(w) => across(w),
        _ => None,
    };
    let placed = |p: &Part| far(p) || side(p).is_some() || *p == Part::Word("center");
    match places {
        [one] => placed(one),
        // (The horizontal one first, unless both are words.)
        [a, b] => placed(a) && placed(b) && (side(a).is_none() || side(a) != side(b)) && !(side(a) == Some(false) && far(b)) && !(far(a) && side(b) == Some(true)),
        [a, x, b, y] => far(x) && far(y) && matches!((side(a), side(b)), (Some(a), Some(b)) if a != b),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::refused;

    #[test]
    fn what_css_refuses() {
        for value in [
            "linear-gradient(nonsense 1px, transparent 1px)",
            "linear-gradient( 1px, transparent 1px)",
            "linear-gradient()",
            "linear-gradient(to right)",
            "linear-gradient(red,)",
            "linear-gradient(red,, blue)",
            "linear-gradient(, red, blue)",
            "linear-gradient(red 50, blue)",
            "linear-gradient(red 10deg, blue)",
            "linear-gradient(10% red 20%, blue)",
            "linear-gradient(red blue)",
            "linear-gradient(red, 10%, 20%, blue)",
            "linear-gradient(red, blue, 10%)",
            "linear-gradient(left, red, blue)",
            "linear-gradient(to left right, red, blue)",
            "linear-gradient(45, red, blue)",
            "linear-gradient(rgba(, .5), blue)",
            "linear-gradient(at center, red, blue)",
            "radial-gradient(circle 10px 20px, red, blue)",
            "radial-gradient(ellipse 10px, red, blue)",
            "radial-gradient(10%, red, blue)",
            "radial-gradient(center, red, blue)",
            "radial-gradient(at, red, blue)",
            "radial-gradient(at left left, red, blue)",
            "radial-gradient(at top 10px, red, blue)",
            "conic-gradient(45deg, red, blue)",
            "conic-gradient(red 10px, blue)",
            "url(a.png), linear-gradient(#ggg, red)",
            "url(\"a)b(\") no-repeat, repeating-linear-gradient(red 1foo, blue)",
        ] {
            assert!(refused(value), "{value}");
        }
    }

    #[test]
    fn what_css_takes_or_is_not_known_here() {
        for value in [
            "linear-gradient(red, blue)",
            "linear-gradient(red)",
            "linear-gradient(to top left, #fff 0 10%, 20%, 30px rgb(0 0 0 / 50%))",
            "linear-gradient(rgba(0,0,0,.5)10%,red)",
            "linear-gradient(in hsl longer hue, red, currentcolor)",
            "linear-gradient(45deg in oklab, red calc(1px + 2%), blue 1.5e1cqw)",
            "linear-gradient(0, light-dark(red, blue), canvastext)",
            "linear-gradient(calc(1turn / 3), color-mix(in srgb, red, blue), transparent)",
            "radial-gradient(red, blue)",
            "radial-gradient(1px, transparent 1px)",
            "radial-gradient(farthest-side circle at 10px bottom, red, blue)",
            "radial-gradient(50% 25% at left 10px top 0, red, blue)",
            "radial-gradient(at bottom right, red, blue)",
            "repeating-conic-gradient(from 45deg at center, red 0 25%, blue 0 50grad)",
            "conic-gradient(in oklch from .5turn, red, blue)",
            // Not judged: another grammar, or what may be a colour one day.
            "-webkit-linear-gradient(left, red, blue)",
            "-webkit-gradient(linear, 0 0, 0 100%, from(red), to(blue))",
            "linear-gradient(contrast-color(red), blue)",
            "linear-gradient(r\\65 d, blue)",
            "linear-gradient(red, blue",
            // No gradients.
            "url(linear-gradient(x), \"linear-gradient(x)\"",
            "url(\"data:image/svg+xml,<style>a{background:linear-gradient(x)}\")",
            "a-linear-gradient(x) 10px é(",
            "",
        ] {
            assert!(!refused(value), "{value}");
        }
    }

    #[test]
    fn a_long_nest_is_read_once() {
        let started = std::time::Instant::now();
        assert!(!refused(&"linear-gradient(".repeat(100_000)));
        assert!(!refused(&format!("{}{}", "linear-gradient(".repeat(100_000), ")".repeat(100_000))));
        assert!(started.elapsed().as_secs() < 5, "{:?}", started.elapsed());
    }
}
