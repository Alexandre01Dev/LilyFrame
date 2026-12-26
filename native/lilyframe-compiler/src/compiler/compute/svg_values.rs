//! The properties of an inline svg's elements that are their own, inherited by none: what moves them (CSS Transforms 1 §7:
//! `transform` and its companions apply to what a drawing holds) and their geometry (SVG 2 §8.12, §9.3: `cx`, `r`, `d`…).
//! The svg is drawn as a picture (`inline_svg`), which knows no unit but its own: their values are written in its markup
//! with their lengths in px and percentages, their angles in degrees, checked: one that is not valid is as if it were not
//! there. `between` is a value on the way from one to another, for the host to play their animations (lilyframe-host's
//! svg_motion.rs).

use super::super::transform::{self, blend_list, compiled_length, length_text, primitives, transform_origin, Length, Primitive};
use crate::computed::Computed;

/// In the order they are written.
pub const OWN_PROPERTIES: [&str; 16] = [
    "transform",
    "translate",
    "rotate",
    "scale",
    "transform-origin",
    "transform-box",
    "cx",
    "cy",
    "r",
    "rx",
    "ry",
    "x",
    "y",
    "width",
    "height",
    "d",
];

/// What the lengths of an inline svg's elements are of: the svg's own values, and the root's font size.
#[derive(Clone, Copy)]
pub(super) struct Units<'a> {
    pub of: &'a Computed,
    pub rem: f64,
}

/// Whether the elements named `tag` have `property`: a geometry property is of the shapes it is written on.
pub(super) fn is_of(property: &str, tag: &str) -> bool {
    match property {
        "cx" | "cy" => matches!(tag, "circle" | "ellipse"),
        "r" => tag == "circle",
        "rx" | "ry" => matches!(tag, "rect" | "ellipse"),
        "x" | "y" | "width" | "height" => matches!(tag, "rect" | "image" | "svg"),
        "d" => tag == "path",
        _ => true,
    }
}

/// Whether a style attribute may give one of them in units the markup does not know (a script writes `translate(3px)`
/// nearly always, which is left as it is).
pub(super) fn may_have_units(style: &str) -> bool {
    let known = |unit: &str| matches!(unit, "px" | "deg" | "rad" | "turn" | "grad" | "s" | "ms");
    let mut rest = style;
    while let Some(i) = rest.find(|c: char| c.is_ascii_digit()) {
        rest = rest[i..].trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
        let end = rest.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(rest.len());
        if end > 0 && !known(&rest[..end].to_ascii_lowercase()) {
            return true;
        }
        rest = &rest[end..];
    }
    ["calc(", "min(", "max(", "clamp(", "var("].iter().any(|f| style.contains(f))
}

impl super::super::Compilation {
    /// The value of one of the `OWN_PROPERTIES` as the markup writes it; None when it is not valid.
    pub(super) fn svg_own_value(&mut self, property: &str, value: &str, units: Units) -> Option<String> {
        let value = value.trim();
        if property == "d" {
            return (value == "none" || path_data(value).is_some()).then(|| value.to_string());
        }
        // (No unit to resolve: nearly always, each time a script moves a part of a drawing.)
        let resolved;
        let value = if may_have_units(value) {
            resolved = crate::values::resolve_math(&self.resolve_units(value, units.of.font_size, units.rem, units.of));
            resolved.trim()
        } else {
            value
        };
        canonical(property, &value.to_ascii_lowercase())
    }
}

/// A value whose units are resolved as the markup writes it; None when it is not valid.
fn canonical(property: &str, value: &str) -> Option<String> {
    if value == "none" && matches!(property, "transform" | "translate" | "rotate" | "scale") {
        return Some(value.to_string());
    }
    match property {
        "transform" => primitives(value, &compiled_length).filter(|list| !list.is_empty()).map(|list| transform::text(&list)),
        "translate" | "rotate" | "scale" => alone(property, value).map(|f| text_alone(&f)),
        "transform-origin" => {
            transform_origin(Some(value).filter(|v| !v.is_empty()), &compiled_length).map(|(x, y)| format!("{} {}", length_text(x), length_text(y)))
        }
        "transform-box" => matches!(value, "content-box" | "border-box" | "fill-box" | "stroke-box" | "view-box").then(|| value.to_string()),
        // (Geometry: a length, not below zero where it is a size.)
        "rx" | "ry" | "width" | "height" if value == "auto" => Some(value.to_string()),
        _ => {
            let length = compiled_length(value)?;
            let size = matches!(property, "r" | "rx" | "ry" | "width" | "height");
            (!(size && length.fraction == 0.0 && length.points < 0.0)).then(|| length_text(length))
        }
    }
}

/// `translate`, `rotate` or `scale` (not none) as the function it is.
fn alone(property: &str, value: &str) -> Option<Primitive> {
    let pick = |name: &str| (property == name).then_some(value);
    let source = transform::TransformSource::of(None, pick("translate"), pick("rotate"), pick("scale"), None, &compiled_length)?;
    source.translate.or(source.rotate).or(source.scale)
}

/// The function of `translate`, `rotate` or `scale` as that property's value.
fn text_alone(function: &Primitive) -> String {
    let n = crate::values::format;
    match function {
        Primitive::Translate(x, y, _) => format!("{} {}", length_text(*x), length_text(*y)),
        Primitive::Scale(x, y, z) => format!("{} {} {}", n(*x), n(*y), n(*z)),
        Primitive::Rotate([x, y, z], t) => format!("{} {} {} {}deg", n(*x), n(*y), n(*z), n(t.to_degrees())),
        _ => "none".to_string(),
    }
}

/// The initial value of one of them (`transform-origin`: what the browser's sheet gives what a drawing holds).
pub(super) fn initial(property: &str) -> &'static str {
    match property {
        "transform" | "translate" | "rotate" | "scale" | "d" => "none",
        "transform-origin" => "0px 0px",
        "transform-box" => "view-box",
        "rx" | "ry" | "width" | "height" => "auto",
        _ => "0px",
    }
}

/// An attribute's value as the property it is the presentation attribute of: SVG's own syntax, its lengths and angles
/// without a unit, a turn about a point; None when it is not one.
pub(super) fn of_attribute(property: &str, value: &str) -> Option<String> {
    match property {
        "transform" => {
            let mut out = Vec::new();
            for function in value.split(')').map(|f| f.trim_start_matches([',', ' ', '\t', '\n', '\r'])).filter(|f| !f.trim().is_empty()) {
                let (name, inside) = function.split_once('(')?;
                let v: Vec<f64> = inside.split([',', ' ', '\t', '\n', '\r']).filter(|n| !n.is_empty()).map(|n| crate::number::parse_double(n)).collect::<Option<_>>()?;
                let n = |i: usize| crate::values::format(v[i]);
                out.push(match (name.trim(), v.len()) {
                    ("translate", 1) => format!("translate({}px, 0px)", n(0)),
                    ("translate", 2) => format!("translate({}px, {}px)", n(0), n(1)),
                    ("scale", 1) => format!("scale({})", n(0)),
                    ("scale", 2) => format!("scale({}, {})", n(0), n(1)),
                    ("rotate", 1) => format!("rotate({}deg)", n(0)),
                    ("rotate", 3) => format!("translate({0}px, {1}px) rotate({2}deg) translate({3}px, {4}px)", n(1), n(2), n(0), crate::values::format(-v[1]), crate::values::format(-v[2])),
                    ("skewX", 1) => format!("skewX({}deg)", n(0)),
                    ("skewY", 1) => format!("skewY({}deg)", n(0)),
                    ("matrix", 6) => format!("matrix({}, {}, {}, {}, {}, {})", n(0), n(1), n(2), n(3), n(4), n(5)),
                    _ => return None,
                });
            }
            (!out.is_empty()).then(|| out.join(" "))
        }
        "d" => Some(format!("path(\"{}\")", value.replace(['"', '\n', '\r', '\t'], " "))),
        _ => {
            let value = value.trim();
            let number = crate::number::parse_double(value).map(|n| length_text(Length { points: n, fraction: 0.0 }));
            number.or_else(|| canonical(property, &value.to_ascii_lowercase()))
        }
    }
}

/// The data of a `path("…")`.
fn path_data(value: &str) -> Option<&str> {
    let inside = value.strip_prefix("path(")?.strip_suffix(')')?.trim();
    let quote = inside.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    inside.strip_prefix(quote)?.strip_suffix(quote).filter(|data| !data.contains(quote))
}

/// The value between two of one of the `OWN_PROPERTIES` as the markup writes them, `p` of the way (eased: it may be past
/// them); None where it does not interpolate.
pub fn between(property: &str, from: &str, to: &str, p: f64) -> Option<String> {
    let functions = |v: &str| if v == "none" { Some(Vec::new()) } else { primitives(v, &compiled_length) };
    let lengths = |a: Length, b: Length| Length { points: a.points + (b.points - a.points) * p, fraction: a.fraction + (b.fraction - a.fraction) * p };
    match property {
        "transform" => Some(transform::text(&blend_list(&functions(from)?, &functions(to)?, p))),
        // (None: as if nothing were moved.)
        "translate" | "rotate" | "scale" => {
            let one = |v: &str| if v == "none" { Some(Vec::new()) } else { alone(property, v).map(|f| vec![f]) };
            Some(blend_list(&one(from)?, &one(to)?, p).first().map_or("none".to_string(), text_alone))
        }
        "transform-origin" => {
            let (a, b) = (transform_origin(Some(from), &compiled_length)?, transform_origin(Some(to), &compiled_length)?);
            Some(format!("{} {}", length_text(lengths(a.0, b.0)), length_text(lengths(a.1, b.1))))
        }
        "transform-box" => None,
        "d" => path_between(path_data(from)?, path_data(to)?, p).map(|data| format!("path(\"{data}\")")),
        _ => {
            let mut at = lengths(compiled_length(from)?, compiled_length(to)?);
            if matches!(property, "r" | "rx" | "ry" | "width" | "height") && at.fraction == 0.0 {
                at.points = at.points.max(0.0);
            }
            Some(length_text(at))
        }
    }
}

/// Two paths' data between (SVG 2 §9.3.2: of the same commands, each number moves; an arc's flags take the nearer
/// end's); None for others.
pub(crate) fn path_between(from: &str, to: &str, p: f64) -> Option<String> {
    let (a, b) = (commands(from)?, commands(to)?);
    if a.len() != b.len() || a.iter().zip(&b).any(|(a, b)| a.0 != b.0 || a.1.len() != b.1.len()) {
        return None;
    }
    let mut out = String::with_capacity(from.len().max(to.len()));
    for ((letter, x), (_, y)) in a.iter().zip(&b) {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push(*letter);
        for (i, (x, y)) in x.iter().zip(y).enumerate() {
            let flag = letter.eq_ignore_ascii_case(&'a') && matches!(i % 7, 3 | 4);
            let v = if flag { if p < 0.5 { *x } else { *y } } else { x + (y - x) * p };
            out.push(' ');
            out.push_str(&crate::values::format((v * 1e4).round() / 1e4));
        }
    }
    Some(out)
}

/// A path's commands, each with its numbers; None when the data is not of numbers and commands alone.
fn commands(data: &str) -> Option<Vec<(char, Vec<f64>)>> {
    let b = data.as_bytes();
    let mut out: Vec<(char, Vec<f64>)> = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            c if c.is_ascii_whitespace() || c == b',' => i += 1,
            c if b"MmLlHhVvCcSsQqTtAaZz".contains(&c) => {
                out.push((c as char, Vec::new()));
                i += 1;
            }
            _ => {
                let (letter, numbers) = out.last_mut()?;
                // (An arc's flags may be written against what follows them: `a5 5 0 0110 10`.)
                if letter.eq_ignore_ascii_case(&'a') && matches!(numbers.len() % 7, 3 | 4) {
                    numbers.push(match b[i] {
                        b'0' => 0.0,
                        b'1' => 1.0,
                        _ => return None,
                    });
                    i += 1;
                    continue;
                }
                let start = i;
                if matches!(b[i], b'+' | b'-') {
                    i += 1;
                }
                let mut dotted = false;
                while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.' && !dotted) {
                    dotted |= b[i] == b'.';
                    i += 1;
                }
                if i < b.len() && matches!(b[i], b'e' | b'E') {
                    let digits = i + 1 + usize::from(b.get(i + 1).is_some_and(|c| matches!(c, b'+' | b'-')));
                    if b.get(digits).is_some_and(u8::is_ascii_digit) {
                        i = digits;
                        while i < b.len() && b[i].is_ascii_digit() {
                            i += 1;
                        }
                    }
                }
                numbers.push(crate::number::parse_double(&data[start..i])?);
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_written_in_px_and_degrees() {
        for (property, value, told) in [
            ("transform", "translate(10px,50%) rotate(.25turn)", Some("translate(10px, 50%) rotate(90deg)")),
            ("transform", "translatex(calc(-50% + 3px)) scalex(-1)", Some("translate(calc(3px + -50%), 0px) scale(-1, 1)")),
            ("transform", "rotate(45)", None),
            ("transform", "none", Some("none")),
            ("translate", "3px", Some("3px 0px")),
            ("rotate", "y 60deg", Some("0 1 0 60deg")),
            ("scale", "50%", Some("0.5 0.5 1")),
            ("transform-origin", "center", Some("50% 50%")),
            ("transform-origin", "right 4px", Some("100% 4px")),
            ("transform-box", "fill-box", Some("fill-box")),
            ("transform-box", "margin-box", None),
            ("r", "12px", Some("12px")),
            ("r", "-1px", None),
            ("cx", "-1px", Some("-1px")),
            ("rx", "auto", Some("auto")),
        ] {
            assert_eq!(canonical(property, value).as_deref(), told, "{property}: {value}");
        }
    }

    #[test]
    fn attributes_are_read_in_svg_s_syntax() {
        for (property, value, told) in [
            ("transform", "translate(10 5)", Some("translate(10px, 5px)")),
            ("transform", "rotate(45, 12,12),scale(2)", Some("translate(12px, 12px) rotate(45deg) translate(-12px, -12px) scale(2)")),
            ("transform", "turn(1)", None),
            ("cx", "12", Some("12px")),
            ("width", "50%", Some("50%")),
            ("d", "M0 0L1 1", Some("path(\"M0 0L1 1\")")),
        ] {
            assert_eq!(of_attribute(property, value).as_deref(), told, "{property}: {value}");
        }
    }

    #[test]
    fn values_move_between_two() {
        for (property, from, to, p, told) in [
            ("transform", "rotate(0deg)", "rotate(360deg)", 0.25, Some("rotate(90deg)")),
            ("transform", "none", "translate(10px, 50%)", 0.5, Some("translate(5px, 25%)")),
            ("translate", "none", "10px 20px", 0.5, Some("5px 10px")),
            ("rotate", "none", "0 0 1 90deg", 0.5, Some("0 0 1 45deg")),
            ("scale", "1 1 1", "2 3 1", 0.5, Some("1.5 2 1")),
            ("transform-origin", "0px 0px", "50% 10px", 0.5, Some("25% 5px")),
            ("transform-box", "fill-box", "view-box", 0.5, None),
            ("r", "4px", "0px", 1.5, Some("0px")),
            ("cx", "4px", "50%", 0.5, Some("calc(2px + 25%)")),
            ("d", "path(\"M0 0L10-5a1 1 0 0110 10\")", "path(\"M 2,0 L 20 5 a 3 1 0 1 1 20 10\")", 0.5, Some("path(\"M 1 0 L 15 0 a 2 1 0 1 1 15 10\")")),
            ("d", "path(\"M0 0L1 1\")", "path(\"M0 0H1\")", 0.5, None),
        ] {
            assert_eq!(between(property, from, to, p).as_deref(), told, "{property}: {from} to {to}");
        }
    }

    #[test]
    fn only_units_the_markup_does_not_know_are_looked_for() {
        assert!(!may_have_units("transform: translate(3.5px, -2px) rotate(45deg); opacity: .5"));
        assert!(may_have_units("transform: translate(1em)"));
        assert!(may_have_units("transform: translateX(calc(1px + 2px))"));
        assert!(may_have_units("cx: 10vw"));
    }
}
