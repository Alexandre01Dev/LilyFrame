//! A longhand's value as Chromium 159 writes back what was written (`written.rs`): its numbers, its colours, its strings and
//! its calculations in one writing, its words in lower case where they are not the page's, and what each property says
//! shorter or in its own order.

use super::resolved::{easing, fill_repeat, inset_sides, identifier, quoted, ratio, unquoted, words};
use super::told;
use crate::grammar::takes;
use crate::motion::{css_color, css_number, top_level};
use crate::number::parse_double;

/// Whether a value is one of the words every property takes.
pub(super) fn is_wide(value: &str) -> bool {
    crate::validity::WIDE_KEYWORDS.iter().any(|word| value.eq_ignore_ascii_case(word))
}

/// What a value of the longhand `property` says when it is read back.
pub(super) fn own(property: &str, value: &str) -> String {
    let value = value.trim();
    if is_wide(value) {
        return value.to_ascii_lowercase();
    }
    let said = if value.contains('(') && crate::random::has_random(value) { crate::random::as_declared(value, property) } else { None };
    let value = said.as_deref().unwrap_or(value);
    let geometry = matches!(property, "cx" | "cy" | "r" | "rx" | "ry" | "x" | "y" | "size") || property.starts_with("-webkit-") && property.contains("-origin-");
    let zero = geometry || takes(property, "0px") == Some(true) && takes(property, "7") != Some(true);
    let names = takes(property, "zz-any") == Some(true);
    let text = tidy(value, &Way { zero: if zero { "0px" } else { "" }, names });
    finish(property, text)
}

/// How a list of words is written: what a zero alone is, and whether its words are the page's own names.
#[derive(Clone, Copy)]
struct Way<'a> {
    zero: &'a str,
    names: bool,
}

/// Words apart by a space, commas after what they follow, slashes between spaces.
fn joined(parts: impl IntoIterator<Item = String>) -> String {
    let mut out = String::new();
    for part in parts {
        if part != "," && !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&part);
    }
    out
}

fn tidy(value: &str, way: &Way) -> String {
    joined(words(value).into_iter().map(|word| word_of(word, way)))
}

const MATH: &[&str] = &[
    "calc", "min", "max", "clamp", "round", "mod", "rem", "abs", "sign", "sin", "cos", "tan", "asin", "acos", "atan", "atan2", "pow", "sqrt", "hypot", "log", "exp",
];

fn word_of(word: &str, way: &Way) -> String {
    if word.starts_with(['"', '\'']) {
        return quoted(&unquoted(word));
    }
    let lower = word.to_ascii_lowercase();
    if let Some(open) = word.find('(').filter(|_| word.ends_with(')')) {
        return function(&lower[..open], &word[open + 1..word.len() - 1], way);
    }
    if word.starts_with('#')
        && let Some(Some(color)) = super::paint::try_color(&lower)
    {
        return css_color(color);
    }
    match dimension(&lower) {
        Some((0.0, "")) if !way.zero.is_empty() => way.zero.to_string(),
        Some((n, unit)) => format!("{}{unit}", css_number(n)),
        None if way.names && !matches!(lower.as_str(), "none" | "auto" | "normal") => word.to_string(),
        None => lower,
    }
}

/// A number and its unit, in lower case.
fn dimension(word: &str) -> Option<(f64, &str)> {
    let end = crate::validity::scan_number(word.as_bytes(), 0, true)?;
    let unit = &word[end..];
    (unit.is_empty() || unit == "%" || unit.bytes().all(|b| b.is_ascii_alphabetic())).then_some(())?;
    Some((parse_double(&word[..end])?, unit))
}

/// A function: its name in lower case, what it holds as it writes it.
fn function(name: &str, inner: &str, way: &Way) -> String {
    let plain = Way { zero: "", names: way.names };
    let length = Way { zero: "0px", names: false };
    match name {
        "url" | "src" => {
            let address = inner.trim();
            format!("{name}({})", quoted(&if address.starts_with(['"', '\'']) { unquoted(address) } else { address.to_string() }))
        }
        _ if MATH.contains(&name) => math::text(&format!("{name}({inner})")).unwrap_or_else(|| format!("{name}({})", tidy(inner, &plain))),
        "calc-size" => {
            let parts = top_level(inner, ',');
            let [basis, sum] = parts[..] else { return format!("{name}({})", tidy(inner, &plain)) };
            let sum = math::text(&format!("calc({sum})")).unwrap_or_else(|| sum.trim().to_string());
            let sum = sum.strip_prefix("calc(").and_then(|s| s.strip_suffix(')')).unwrap_or(&sum).to_string();
            format!("{name}({}, {sum})", tidy(basis, &length))
        }
        "rgb" | "rgba" | "hsl" | "hsla" | "hwb" | "lab" | "lch" | "oklab" | "oklch" | "color" | "alpha" => {
            let whole = format!("{name}({})", inner.to_ascii_lowercase());
            let relative = inner.trim_start().to_ascii_lowercase().starts_with("from ");
            if !relative && let Some(Some(color)) = super::paint::try_color(&whole) {
                return crate::css_color::spelled(&whole, color).unwrap_or_else(|| css_color(color));
            }
            format!("{name}({})", tidy(inner, &Way { zero: "", names: false }))
        }
        "color-mix" => color_mix(inner),
        "path" => format!("path({})", quoted(&path_text(&unquoted(inner.trim())))),
        "conic-gradient" | "repeating-conic-gradient" => {
            let at = tidy(inner, &Way { zero: "", names: false });
            format!("{name}({})", at.replacen(" at 50% 50%", "", 1).replacen("at 50% 50%, ", "", 1))
        }
        _ if name.ends_with("gradient") => format!("{name}({})", tidy(inner, &length)),
        "polygon" | "inset" | "circle" | "ellipse" | "rect" | "xywh" | "shape" => {
            let text = format!("{name}({})", tidy(inner, &length));
            inset_sides(&text).unwrap_or(text)
        }
        "cubic-bezier" | "steps" | "linear" => easing(&format!("{name}({inner})")),
        "scale" | "scalex" | "scaley" | "scalez" | "scale3d" => {
            let parts: Vec<String> = top_level(inner, ',').into_iter().map(|part| share(&tidy(part, &plain))).collect();
            format!("{}({})", transform_name(name), parts.join(", "))
        }
        "translate" | "translatex" | "translatey" | "translatez" | "translate3d" | "perspective" => format!("{}({})", transform_name(name), tidy(inner, &length)),
        "rotate" | "rotatex" | "rotatey" | "rotatez" | "skew" | "skewx" | "skewy" | "hue-rotate" => format!("{}({})", transform_name(name), tidy(inner, &Way { zero: "0deg", names: false })),
        "matrix" | "matrix3d" | "rotate3d" => {
            let mut parts: Vec<String> = top_level(inner, ',').into_iter().map(|part| tidy(part, &plain)).collect();
            if let Some(angle) = parts.get_mut(3).filter(|angle| name == "rotate3d" && *angle == "0") {
                *angle = "0deg".into();
            }
            format!("{name}({})", parts.join(", "))
        }
        "blur" => format!("blur({})", tidy(inner, &length)),
        "drop-shadow" => format!("drop-shadow({})", shadow(inner)),
        "grayscale" | "invert" | "sepia" => {
            let amount = tidy(inner, &plain);
            let most = match amount.strip_suffix('%') {
                Some(percent) => parse_double(percent).filter(|v| *v > 100.0).map(|_| "100%"),
                None => parse_double(&amount).filter(|v| *v > 1.0).map(|_| "1"),
            };
            format!("{name}({})", most.unwrap_or(&amount))
        }
        "ray" => {
            let said: Vec<String> = words(inner).into_iter().map(|word| word_of(word, &Way { zero: "0deg", names: false })).filter(|word| word != "closest-side").collect();
            format!("ray({})", said.join(" "))
        }
        _ => format!("{name}({})", tidy(inner, &plain)),
    }
}

/// A transformation's name as Chromium writes it.
fn transform_name(name: &str) -> String {
    match name.as_bytes().last() {
        Some(b @ (b'x' | b'y' | b'z')) if !name.ends_with("matrix") => format!("{}{}", &name[..name.len() - 1], char::from(b.to_ascii_uppercase())),
        _ => name.to_string(),
    }
}

/// A percentage as the number it is.
fn share(value: &str) -> String {
    value.strip_suffix('%').and_then(parse_double).map_or_else(|| value.to_string(), |percent| css_number(percent / 100.0))
}

/// A path's data, its commands and their numbers apart.
fn path_text(data: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let b = data.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_alphabetic() {
            out.push(char::from(b[i]).to_string());
            i += 1;
        } else if let Some(end) = crate::validity::scan_number(b, i, true) {
            out.push(parse_double(&data[i..end]).map_or_else(|| data[i..end].to_string(), css_number));
            i = end;
        } else {
            i += 1;
        }
    }
    out.join(" ")
}

/// `color-mix()`: the share of one said where it is not half, that of the second worked out from the first's.
fn color_mix(inner: &str) -> String {
    let plain = Way { zero: "", names: false };
    let parts: Vec<String> = top_level(inner, ',').into_iter().map(|part| tidy(part, &plain)).collect();
    let [space, a, b] = &parts[..] else { return format!("color-mix({})", parts.join(", ")) };
    let read = |part: &str| {
        let (shares, color): (Vec<&str>, Vec<&str>) = words(part).into_iter().partition(|word| word.ends_with('%'));
        (color.join(" "), shares.first().and_then(|w| w.strip_suffix('%')).and_then(parse_double))
    };
    let ((first, p), (second, q)) = (read(a), read(b));
    let shares = match (p, q) {
        (None, None) => None,
        (Some(p), None) => Some((p, 100.0 - p)),
        (None, Some(q)) => Some((100.0 - q, q)),
        (Some(p), Some(q)) => Some((p, q)),
    };
    match shares.filter(|shares| *shares != (50.0, 50.0)) {
        Some((p, q)) => format!("color-mix({space}, {first} {}%, {second} {}%)", css_number(p), css_number(q)),
        None => format!("color-mix({space}, {first}, {second})"),
    }
}

/// A shadow: its colour first, `inset` last.
fn shadow(value: &str) -> String {
    let way = Way { zero: "0px", names: false };
    let mut parts: Vec<(u8, String)> = words(value)
        .into_iter()
        .map(|word| {
            let text = word_of(word, &way);
            let kind = if text == "inset" { 2 } else if super::paint::try_color(&text).is_some() || text == "currentcolor" { 0 } else { 1 };
            (kind, text)
        })
        .collect();
    parts.sort_by_key(|part| part.0);
    parts.into_iter().map(|part| part.1).collect::<Vec<_>>().join(" ")
}

/// A place (`<position>`) along and down: the side it is said from with its offset, or a length.
pub(super) fn place_parts(value: &str) -> [String; 2] {
    let parts: Vec<String> = words(value).into_iter().map(|word| word_of(word, &Way { zero: "0px", names: false })).collect();
    let down = |word: &str| matches!(word, "top" | "bottom" | "block-start" | "block-end" | "y-start" | "y-end");
    let side = |word: &str| down(word) || matches!(word, "left" | "right" | "center" | "x-start" | "x-end");
    match &parts[..] {
        [one] if down(one) => ["center".into(), one.clone()],
        [one] => [one.clone(), "center".into()],
        [a, b] if down(a) || matches!(b.as_str(), "left" | "right") => [b.clone(), a.clone()],
        [a, b] => [a.clone(), b.clone()],
        _ => {
            let mut axes: [String; 2] = Default::default();
            let mut at = 0;
            while at < parts.len() {
                let offset = parts.get(at + 1).filter(|next| !side(next));
                let said = offset.map_or_else(|| parts[at].clone(), |offset| format!("{} {offset}", parts[at]));
                let axis = if down(&parts[at]) || parts[at] == "center" && !axes[0].is_empty() { 1 } else { 0 };
                axes[axis] = said;
                at += 1 + usize::from(offset.is_some());
            }
            axes
        }
    }
}

/// A `position-area`: along, then down; the two said once when they are the same.
fn area(value: &str) -> String {
    let across = |word: &str| matches!(word, "left" | "right" | "center" | "span-left" | "span-right" | "span-all") || word.contains("x-");
    let down = |word: &str| matches!(word, "top" | "bottom" | "span-top" | "span-bottom") || word.contains("y-");
    match &words(value)[..] {
        [a, b] if a == b => a.to_string(),
        [a, b] if down(a) && across(b) => format!("{b} {a}"),
        _ => value.to_string(),
    }
}

/// Each layer of a list, as `one` writes it.
fn each(value: &str, one: impl Fn(&str) -> String) -> String {
    top_level(value, ',').into_iter().map(|layer| one(layer.trim())).collect::<Vec<_>>().join(", ")
}

/// A list's items, a number after each name (`counter-increment`).
fn counted(value: &str, other: &str) -> String {
    let all = words(value);
    if all == ["none"] {
        return value.to_string();
    }
    let mut out: Vec<String> = Vec::new();
    for (k, word) in all.iter().enumerate() {
        out.push(word.to_string());
        let numbered = |word: &&&str| parse_double(word).is_some() || word.starts_with("calc(");
        if !numbered(&word) && all.get(k + 1).filter(numbered).is_none() {
            out.push(other.to_string());
        }
    }
    out.join(" ")
}

/// A name written without quotes, what is not a letter of a name escaped.
fn escaped(name: &str) -> String {
    if name.is_empty() {
        return "\"\"".into();
    }
    if identifier(name) || name.starts_with("--") && name.chars().all(|c| c.is_alphanumeric() || matches!(c, '-' | '_')) {
        return name.to_string();
    }
    let mut out = String::new();
    for (i, c) in name.chars().enumerate() {
        let start = i == 0 || i == 1 && name.starts_with('-');
        if c.is_ascii_digit() && start {
            out.push_str(&format!("\\{:x} ", c as u32));
        } else if c.is_alphanumeric() || matches!(c, '-' | '_') || !c.is_ascii() {
            out.push(c);
        } else {
            out.push('\\');
            out.push(c);
        }
    }
    out
}

/// A font family's names: one of several words, or of a custom property's look, in quotes; a string that is a name without.
fn families(value: &str) -> String {
    each(value, |family| {
        if family.starts_with(['"', '\'']) {
            let name = unquoted(family);
            let generic = matches!(name.to_ascii_lowercase().as_str(), "serif" | "sans-serif" | "monospace" | "cursive" | "fantasy" | "system-ui" | "math" | "inherit" | "initial" | "unset" | "default");
            return if identifier(&name) && !generic { name } else { quoted(&name) };
        }
        let all = words(family);
        if all.len() > 1 || family.starts_with("--") { quoted(&all.join(" ")) } else { family.to_string() }
    })
}

/// What `property` says shorter or in its own order than its words written anew.
fn finish(property: &str, text: String) -> String {
    let all = words(&text);
    let pick = |from: &[(&str, &str)]| from.iter().find(|(word, _)| *word == text).map(|(_, said)| said.to_string());
    match property {
        "counter-increment" => counted(&text, "1"),
        "counter-reset" | "counter-set" => counted(&text, "0"),
        "font-family" => families(&text),
        "stroke-dasharray" => all.into_iter().filter(|word| *word != ",").collect::<Vec<_>>().join(", "),
        "aspect-ratio" => ratio(&text),
        "box-shadow" | "text-shadow" if text != "none" => each(&text, shadow),
        "animation-name" => each(&text, |name| if name.starts_with('"') { escaped(&unquoted(name)) } else { name.to_string() }),
        "background-repeat" | "mask-repeat" => each(&text, fill_repeat),
        "background-size" | "mask-size" => each(&text, |size| match &words(size)[..] {
            [one] if !matches!(*one, "auto" | "cover" | "contain") => format!("{one} auto"),
            ["auto", "auto"] => "auto".into(),
            _ => size.to_string(),
        }),
        "object-position" | "perspective-origin" | "offset-anchor" | "offset-position" if !matches!(text.as_str(), "auto" | "normal") => place_parts(&text).join(" "),
        "transform-origin" => {
            let (place, depth) = if all.len() == 3 { (all[..2].join(" "), Some(all[2])) } else { (text.clone(), None) };
            let place = place_parts(&place).join(" ");
            depth.map_or_else(|| place.clone(), |depth| format!("{place} {depth}"))
        }
        "clip" if text.starts_with("rect(") => {
            let inside = &text[5..text.len() - 1];
            format!("rect({})", words(inside).into_iter().filter(|word| *word != ",").collect::<Vec<_>>().join(", "))
        }
        "clip-path" | "offset-path" | "border-shape" | "shape-outside" => {
            let default = if property == "shape-outside" { "margin-box" } else { "border-box" };
            match &all[..] {
                [shape, one] | [one, shape] if *one == default && shape.contains('(') && property != "border-shape" => shape.to_string(),
                [one, shape] if shape.contains('(') && one.ends_with("-box") => format!("{shape} {one}"),
                _ => text,
            }
        }
        "color-scheme" if all.first() == Some(&"only") => format!("{} only", all[1..].join(" ")),
        "display" => pick(&[("flow", "block"), ("block flow", "block"), ("inline flow", "inline"), ("block flow-root", "flow-root"), ("inline flow-root", "inline-block"), ("block flex", "flex"), ("inline flex", "inline-flex"), ("block grid", "grid"), ("inline grid", "inline-grid"), ("block table", "table"), ("inline table", "inline-table")]).unwrap_or(text),
        "font-feature-settings" => each(&text, |one| match &words(one)[..] {
            [tag, "on" | "1"] => tag.to_string(),
            [tag, "off"] => format!("{tag} 0"),
            _ => one.to_string(),
        }),
        "font-size-adjust" => text.strip_prefix("ex-height ").map(str::to_string).unwrap_or(text),
        _ if property.starts_with("grid-row-") || property.starts_with("grid-column-") => {
            // (`span` first, then the number, then the name.)
            let kind = |word: &&str| if *word == "span" { 0 } else if parse_double(word).is_some() || word.contains('(') { 1 } else { 2 };
            let mut all = all;
            all.sort_by_key(kind);
            if all.len() == 3 && all[1] == "1" { format!("span {}", all[2]) } else { all.join(" ") }
        }
        "grid-auto-flow" if all.len() == 2 => if all.contains(&"row") { "dense".into() } else { "column dense".into() },
        "overflow-clip-margin" => match &all[..] {
            ["padding-box"] => "0px".into(),
            ["padding-box", length] | [length, "padding-box"] => length.to_string(),
            [length, one] if one.ends_with("-box") => if *length == "0px" { one.to_string() } else { format!("{one} {length}") },
            [one, "0px"] => one.to_string(),
            _ => text,
        },
        "paint-order" => {
            fn default<'a>(said: &[&'a str]) -> Vec<&'a str> {
                let mut rest = said.to_vec();
                rest.extend(["fill", "stroke", "markers"].into_iter().filter(|one| !said.contains(one)));
                rest
            }
            let first = all;
            let whole = default(&first);
            (1..=first.len()).find(|&n| default(&first[..n]) == whole).map_or_else(|| text.clone(), |n| first[..n].join(" "))
        }
        "position-visibility" => text.replace("anchors-visible", "anchor-visible"),
        "ruby-overhang" => pick(&[("none", "spaces")]).unwrap_or(text),
        "scale" if text != "none" => {
            let shares: Vec<String> = all.iter().map(|word| share(word)).collect();
            match &shares[..] {
                [a, b] if a == b => a.clone(),
                [a, b, one] if one == "1" => if a == b { a.clone() } else { format!("{a} {b}") },
                _ => shares.join(" "),
            }
        }
        "translate" => match &all[..] {
            [x, "0px"] => x.to_string(),
            [x, y, "0px"] => if *y == "0px" { x.to_string() } else { format!("{x} {y}") },
            _ => text,
        },
        "rotate" => text.strip_prefix("z ").map(str::to_string).unwrap_or(text),
        "scroll-snap-type" => text.strip_suffix(" proximity").map(str::to_string).unwrap_or(text),
        "text-justify" => pick(&[("distribute", "inter-character")]).unwrap_or(text),
        "opacity" | "fill-opacity" | "stroke-opacity" | "stop-opacity" | "flood-opacity" | "shape-image-threshold" => share(&text),
        "align-content" | "align-items" | "align-self" | "justify-items" | "justify-self" | "justify-content" => text.strip_prefix("first ").map(str::to_string).unwrap_or(text),
        "scroll-snap-align" | "object-fit" | "border-spacing" => told::minimal(&all),
        "place-content" | "place-items" | "place-self" => text.replace("first baseline", "baseline"),
        _ if told::is_minimal(property) || property.ends_with("-radius") => each(&text, |one| told::minimal(&words(one))),
        "position-area" | "position-try-fallbacks" => each(&text, area),
        "-webkit-box-reflect" if all.len() == 1 && text != "none" => format!("{text} 0px"),
        _ if property.starts_with("-webkit-") && property.contains("-origin-") => match text.as_str() {
            "left" | "top" => "0%".into(),
            "center" => "50%".into(),
            "right" | "bottom" => "100%".into(),
            _ => text,
        },
        // (Its old name fills the middle.)
        "-webkit-border-image" if !all.contains(&"fill") => {
            let number = |word: &&str| dimension(word).is_some() || word.starts_with("calc(");
            let Some(from) = all.iter().position(number) else { return text };
            let to = from + all[from..].iter().take_while(|word| number(word)).count();
            joined(all[..from].iter().map(|word| word.to_string()).chain([told::minimal(&all[from..to]), "fill".into()]).chain(all[to..].iter().map(|word| word.to_string())))
        }
        _ => text,
    }
}

/// Calculations as they are kept: done as far as their units let them be (CSS Values 4 §10.12).
mod math {
    use super::{css_number, dimension, joined, top_level};

    #[derive(Clone, Debug, PartialEq)]
    enum Node {
        /// A number with its unit (`px`, `%`, nothing).
        Of(f64, String),
        Sum(Vec<Node>),
        Product(Vec<Node>),
        /// What divides.
        Under(Box<Node>),
        /// A function not done, or a word, and what it holds.
        Call(String, Vec<Node>),
        Word(String),
    }
    use Node::*;

    /// A calculation written anew; None where it is not read.
    pub(super) fn text(value: &str) -> Option<String> {
        let node = simple(term(value)?);
        Some(match &node {
            Call(name, _) if matches!(name.as_str(), "min" | "max" | "clamp" | "round" | "mod" | "rem" | "abs" | "sign" | "hypot") => write(&node),
            _ => format!("calc({})", write(&node)),
        })
    }

    /// The parts of a sum or a product, each with the sign before it.
    fn parts<'a>(value: &'a str, signs: &[u8]) -> Option<Vec<(u8, &'a str)>> {
        let b = value.as_bytes();
        let (mut depth, mut from, mut sign) = (0i32, 0, signs[0]);
        let mut out = Vec::new();
        for (i, &c) in b.iter().enumerate() {
            match c {
                b'(' => depth += 1,
                b')' => depth -= 1,
                _ if depth == 0 && signs.contains(&c) => {
                    // (A sum's signs stand between spaces: `-1` and `a-b` have none.)
                    let spaced = !matches!(c, b'+' | b'-') || i > 0 && b[i - 1].is_ascii_whitespace() && b.get(i + 1).is_some_and(u8::is_ascii_whitespace);
                    if spaced {
                        out.push((sign, value[from..i].trim()));
                        (from, sign) = (i + 1, c);
                    }
                }
                _ => {}
            }
        }
        out.push((sign, value[from..].trim()));
        out.iter().all(|part| !part.1.is_empty()).then_some(out)
    }

    fn sum(value: &str) -> Option<Node> {
        let all = parts(value, b"+-")?;
        let one = |(sign, part): (u8, &str)| {
            let node = product(part)?;
            Some(if sign == b'-' { Product(vec![Of(-1.0, String::new()), node]) } else { node })
        };
        let mut all = all.into_iter().map(one).collect::<Option<Vec<_>>>()?;
        Some(if all.len() == 1 { all.remove(0) } else { Sum(all) })
    }

    fn product(value: &str) -> Option<Node> {
        let all = parts(value, b"*/")?;
        let one = |(sign, part): (u8, &str)| {
            let node = term(part)?;
            Some(if sign == b'/' { Under(Box::new(node)) } else { node })
        };
        let mut all = all.into_iter().map(one).collect::<Option<Vec<_>>>()?;
        Some(if all.len() == 1 { all.remove(0) } else { Product(all) })
    }

    fn term(value: &str) -> Option<Node> {
        let value = value.trim();
        let lower = value.to_ascii_lowercase();
        if let Some((n, unit)) = dimension(&lower) {
            return Some(Of(n, unit.to_string()));
        }
        if let Some(inside) = value.strip_prefix('(').and_then(|v| v.strip_suffix(')')) {
            return sum(inside);
        }
        let named = |n: f64| Some(Of(n, String::new()));
        match lower.as_str() {
            "pi" => return named(std::f64::consts::PI),
            "e" => return named(std::f64::consts::E),
            "infinity" => return named(f64::INFINITY),
            "-infinity" => return named(f64::NEG_INFINITY),
            "nan" => return named(f64::NAN),
            _ => {}
        }
        let Some(open) = value.find('(').filter(|_| value.ends_with(')')) else {
            return value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')).then(|| Word(lower));
        };
        let (name, inside) = (&lower[..open], &value[open + 1..value.len() - 1]);
        if name == "calc" {
            return sum(inside);
        }
        if !super::MATH.contains(&name) {
            return Some(Word(format!("{name}({inside})")));
        }
        Some(Call(name.to_string(), top_level(inside, ',').into_iter().map(sum).collect::<Option<_>>()?))
    }

    /// How many pixels, degrees or seconds a fixed unit is.
    fn fixed(unit: &str) -> Option<(f64, &'static str)> {
        Some(match unit {
            "px" => (1.0, "px"),
            "cm" => (96.0 / 2.54, "px"),
            "mm" => (9.6 / 2.54, "px"),
            "q" => (2.4 / 2.54, "px"),
            "in" => (96.0, "px"),
            "pt" => (96.0 / 72.0, "px"),
            "pc" => (16.0, "px"),
            "deg" => (1.0, "deg"),
            "grad" => (0.9, "deg"),
            "rad" => (180.0 / std::f64::consts::PI, "deg"),
            "turn" => (360.0, "deg"),
            "s" => (1.0, "s"),
            "ms" => (0.001, "s"),
            _ => return None,
        })
    }

    /// Two numbers of one unit, their own or the one both are fixed parts of.
    fn alike(a: (f64, &str), b: (f64, &str)) -> Option<(f64, f64, String)> {
        if a.1 == b.1 {
            return Some((a.0, b.0, a.1.to_string()));
        }
        let ((ka, ua), (kb, ub)) = (fixed(a.1)?, fixed(b.1)?);
        (ua == ub).then(|| (a.0 * ka, b.0 * kb, ua.to_string()))
    }

    fn simple(node: Node) -> Node {
        match node {
            Sum(all) => {
                let mut flat: Vec<Node> = Vec::new();
                for part in all.into_iter().map(simple) {
                    match part {
                        Sum(inside) => flat.extend(inside),
                        other => flat.push(other),
                    }
                }
                let mut out: Vec<Node> = Vec::new();
                for part in flat {
                    let Of(n, unit) = &part else {
                        out.push(part);
                        continue;
                    };
                    let place = out.iter().position(|other| matches!(other, Of(m, other) if alike((*m, other), (*n, unit)).is_some()));
                    match place {
                        Some(k) => {
                            let Of(m, other) = &out[k] else { continue };
                            let (a, b, unit) = alike((*m, other), (*n, unit)).unwrap_or_default();
                            out[k] = Of(a + b, unit);
                        }
                        None => out.push(part),
                    }
                }
                // (A number, a percentage, the lengths by their units, then what is not known.)
                let order = |node: &Node| match node {
                    Of(_, unit) => (if unit.is_empty() { 0 } else if unit == "%" { 1 } else { 2 }, unit.clone()),
                    _ => (3, String::new()),
                };
                out.sort_by_key(order);
                if out.len() == 1 { out.remove(0) } else { Sum(out) }
            }
            Product(all) => {
                let mut by = 1.0;
                let mut rest: Vec<Node> = Vec::new();
                let mut waiting: Vec<Node> = all.into_iter().map(simple).rev().collect();
                while let Some(part) = waiting.pop() {
                    match part {
                        Of(n, unit) if unit.is_empty() => by *= n,
                        Under(inside) => match *inside {
                            Of(n, unit) if unit.is_empty() => by /= n,
                            other => rest.push(Under(Box::new(other))),
                        },
                        Product(inside) => waiting.extend(inside.into_iter().rev()),
                        other => rest.push(other),
                    }
                }
                match rest.len() {
                    0 => Of(by, String::new()),
                    1 => match rest.remove(0) {
                        Of(n, unit) => Of(n * by, unit),
                        Sum(inside) => simple(Sum(inside.into_iter().map(|part| Product(vec![Of(by, String::new()), part])).collect())),
                        other if by == 1.0 => other,
                        other => Product(vec![Of(by, String::new()), other]),
                    },
                    _ => {
                        if by != 1.0 {
                            // (A length takes the number.)
                            match rest.iter().position(|part| matches!(part, Of(..))) {
                                Some(k) => {
                                    if let Of(n, _) = &mut rest[k] {
                                        *n *= by;
                                    }
                                }
                                None => rest.insert(0, Of(by, String::new())),
                            }
                        }
                        Product(rest)
                    }
                }
            }
            Under(inside) => match simple(*inside) {
                Of(n, unit) if unit.is_empty() => Of(1.0 / n, unit),
                other => Under(Box::new(other)),
            },
            Call(name, all) => {
                let all: Vec<Node> = all.into_iter().map(simple).collect();
                done(&name, &all).unwrap_or(Call(name, all))
            }
            other => other,
        }
    }

    /// A function of numbers of one unit, done.
    fn done(name: &str, all: &[Node]) -> Option<Node> {
        let (all, way) = match (name, all) {
            ("round", [Word(way), rest @ ..]) => (rest, way.as_str()),
            _ => (all, "nearest"),
        };
        let Of(_, unit) = all.first()? else { return None };
        let mut unit = unit.clone();
        for other in all {
            let Of(n, other) = other else { return None };
            unit = alike((1.0, &unit), (*n, other))?.2;
        }
        let k = |part: &Node| match part {
            Of(n, own) if *own == unit => *n,
            Of(n, own) => n * fixed(own).map_or(1.0, |f| f.0),
            _ => f64::NAN,
        };
        let v: Vec<f64> = all.iter().map(k).collect();
        let radians = |v: f64| match unit.as_str() {
            "" => v,
            own => (v * fixed(own).map_or(1.0, |f| f.0)).to_radians(),
        };
        let same = |n: f64| Some(Of(n, unit.clone()));
        let number = |n: f64| Some(Of(n, String::new()));
        let angle = |n: f64| Some(Of(n.to_degrees(), "deg".into()));
        let near = |n: f64| if (n - n.round()).abs() < 1e-12 { n.round() } else { n };
        match (name, &v[..]) {
            ("min", _) => same(v.iter().copied().fold(f64::INFINITY, f64::min)),
            ("max", _) => same(v.iter().copied().fold(f64::NEG_INFINITY, f64::max)),
            ("clamp", [low, at, high]) => same(at.min(*high).max(*low)),
            ("round", [a, rest @ ..]) => {
                let step = rest.first().copied().unwrap_or(1.0);
                let by = a / step;
                same(step * match way { "up" => by.ceil(), "down" => by.floor(), "to-zero" => by.trunc(), _ => (by + 0.5).floor() })
            }
            ("mod", [a, b]) => same(a - b * (a / b).floor()),
            ("rem", [a, b]) => same(a % b),
            ("abs", [a]) => same(a.abs()),
            ("sign", [a]) => number(if *a == 0.0 { 0.0 } else { a.signum() }),
            ("hypot", _) => same(v.iter().map(|a| a * a).sum::<f64>().sqrt()),
            ("sin", [a]) => number(near(radians(*a).sin())),
            ("cos", [a]) => number(near(radians(*a).cos())),
            ("tan", [a]) => number(near(radians(*a).tan())),
            ("asin", [a]) if unit.is_empty() => angle(a.asin()),
            ("acos", [a]) if unit.is_empty() => angle(a.acos()),
            ("atan", [a]) if unit.is_empty() => angle(a.atan()),
            ("atan2", [a, b]) => angle(a.atan2(*b)),
            ("pow", [a, b]) if unit.is_empty() => number(a.powf(*b)),
            ("sqrt", [a]) if unit.is_empty() => number(a.sqrt()),
            ("exp", [a]) if unit.is_empty() => number(a.exp()),
            ("log", [a]) if unit.is_empty() => number(a.ln()),
            ("log", [a, b]) if unit.is_empty() => number(a.ln() / b.ln()),
            _ => None,
        }
    }

    fn write(node: &Node) -> String {
        match node {
            Of(n, unit) if n.is_nan() => if unit.is_empty() { "NaN".into() } else { format!("NaN * 1{unit}") },
            Of(n, unit) if n.is_infinite() => {
                let word = if *n > 0.0 { "infinity" } else { "-infinity" };
                if unit.is_empty() { word.into() } else { format!("{word} * 1{unit}") }
            }
            Of(n, unit) => format!("{}{unit}", css_number(*n)),
            Sum(all) => {
                let mut out = String::new();
                for (k, part) in all.iter().enumerate() {
                    let (minus, text) = match part {
                        Of(n, unit) if *n < 0.0 && k > 0 => (true, write(&Of(-n, unit.clone()))),
                        Product(inside) if k > 0 && matches!(inside[0], Of(n, ref unit) if n == -1.0 && unit.is_empty()) => (true, write(&if inside.len() == 2 { inside[1].clone() } else { Product(inside[1..].to_vec()) })),
                        _ => (false, write(part)),
                    };
                    if k > 0 {
                        out.push_str(if minus { " - " } else { " + " });
                    }
                    out.push_str(&text);
                }
                out
            }
            Product(all) => {
                let mut out = String::new();
                for (k, part) in all.iter().enumerate() {
                    let (by, part) = match part {
                        Under(inside) => (" / ", &**inside),
                        other => (" * ", other),
                    };
                    if k > 0 {
                        out.push_str(by);
                    } else if by == " / " {
                        out.push_str("1 / ");
                    }
                    out.push_str(&if matches!(part, Sum(_)) { format!("({})", write(part)) } else { write(part) });
                }
                out
            }
            Under(inside) => format!("1 / {}", write(inside)),
            Call(name, all) => format!("{name}({})", all.iter().map(write).collect::<Vec<_>>().join(", ")),
            Word(word) => match word.find('(').filter(|_| word.ends_with(')')) {
                Some(open) => format!("{}({})", &word[..open], joined(super::words(&word[open + 1..word.len() - 1]).into_iter().map(str::to_string))),
                None => word.clone(),
            },
        }
    }
}
