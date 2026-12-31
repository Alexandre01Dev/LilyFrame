//! Registered custom properties (CSS Properties and Values API 1): an @property rule's syntax, inheritance and initial
//! value, a value checked against its syntax and computed (lengths in pixels, angles in degrees, colours as rgba()),
//! and two computed values of a single type interpolated.
use crate::number::parse_double;
use crate::values::format;

/// One type a syntax component accepts (§5.1).
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Length,
    Number,
    Integer,
    Percentage,
    LengthPercentage,
    Angle,
    Time,
    Color,
    CustomIdent,
    /// A keyword written as itself in the syntax.
    Ident(String),
    /// A type taken as written, not computed (<image>, <url>, <string>, <transform-list>…).
    Any,
}

/// A syntax component: its type and its multiplier (`+` a space-separated list, `#` a comma-separated one).
#[derive(Clone, Debug, PartialEq)]
pub struct Component {
    pub kind: Kind,
    pub list: Option<char>,
}

/// A syntax: `*` (None: any value, not computed) or its alternatives.
#[derive(Clone, Debug, PartialEq)]
pub struct Syntax(pub Option<Vec<Component>>);

/// An @property rule as registered.
#[derive(Clone, Debug, PartialEq)]
pub struct Registered {
    pub syntax: Syntax,
    pub inherits: bool,
    /// Its initial value, computed; None for the universal syntax without one (the guaranteed-invalid value).
    pub initial: Option<String>,
}

impl Syntax {
    /// A syntax string's syntax (§5.4), its quotes taken off; None when it is not one.
    pub fn parse(text: &str) -> Option<Syntax> {
        let text = text.trim();
        let text = text.strip_prefix('"').and_then(|t| t.strip_suffix('"')).or_else(|| text.strip_prefix('\'').and_then(|t| t.strip_suffix('\''))).unwrap_or(text).trim();
        if text == "*" {
            return Some(Syntax(None));
        }
        let mut components = Vec::new();
        for part in text.split('|') {
            let part = part.trim();
            let (body, list) = match part.chars().last()? {
                '+' => (&part[..part.len() - 1], Some(' ')),
                '#' => (&part[..part.len() - 1], Some(',')),
                _ => (part, None),
            };
            let kind = match body {
                "<length>" => Kind::Length,
                "<number>" => Kind::Number,
                "<integer>" => Kind::Integer,
                "<percentage>" => Kind::Percentage,
                "<length-percentage>" => Kind::LengthPercentage,
                "<angle>" => Kind::Angle,
                "<time>" => Kind::Time,
                "<color>" => Kind::Color,
                "<custom-ident>" => Kind::CustomIdent,
                "<image>" | "<url>" | "<string>" | "<transform-function>" | "<transform-list>" | "<resolution>" => Kind::Any,
                b if b.starts_with('<') => return None,
                b if !b.is_empty() && b.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_') && !crate::validity::WIDE_KEYWORDS.contains(&b) => {
                    Kind::Ident(b.to_string())
                }
                _ => return None,
            };
            components.push(Component { kind, list });
        }
        (!components.is_empty()).then_some(Syntax(Some(components)))
    }

    /// Whether a value of this syntax may be a colour, or hold some.
    pub fn has_colours(&self) -> bool {
        self.0.as_ref().is_some_and(|all| all.iter().any(|c| c.kind == Kind::Color))
    }

    /// Whether a value of this syntax interpolates (§6.2: a single number, length, percentage, angle, time or colour).
    pub fn interpolates(&self) -> bool {
        matches!(&self.0, Some(c) if c.len() == 1 && c[0].list.is_none()
            && matches!(c[0].kind, Kind::Length | Kind::Number | Kind::Integer | Kind::Percentage | Kind::Angle | Kind::Time | Kind::Color))
    }

    /// `value` (its var() substituted, its relative lengths made pixels: `resolve`) checked against the syntax and
    /// computed (§2.4); None when it matches no alternative (invalid at computed-value time).
    pub fn compute(&self, value: &str) -> Option<String> {
        let value = value.trim();
        let Some(components) = &self.0 else { return Some(value.to_string()) };
        if value.is_empty() {
            return None;
        }
        components.iter().find_map(|c| match c.list {
            None => compute_one(&c.kind, value),
            Some(sep) => {
                let items = if sep == ',' { between_commas(value) } else { crate::motion::top_level(value, ' ') };
                let done: Option<Vec<String>> = items.iter().map(|v| compute_one(&c.kind, v)).collect();
                done.map(|d| d.join(if sep == ',' { ", " } else { " " }))
            }
        })
    }
}

/// `value` where what a calculation gave is no whole number and `syntax` asks one: the nearest (CSS Values 4 §10.12).
pub(crate) fn whole(syntax: &Syntax, value: &str) -> Option<String> {
    let integers = syntax.0.as_ref().is_some_and(|c| c.iter().any(|c| c.kind == Kind::Integer && c.list.is_none()));
    let number = parse_double(value.trim()).filter(|n| integers && n.is_finite())?;
    Some(format((number + 0.5).floor()))
}

/// A computed value as an animation or a transition moves it: after `motion::WHOLE` where it is of whole numbers alone.
pub(crate) fn moving(syntax: &Syntax, value: &str) -> String {
    let has = |kind: Kind| syntax.0.as_ref().is_some_and(|c| c.iter().any(|c| c.kind == kind));
    let whole = has(Kind::Integer) && !has(Kind::Number) && value.split([' ', ',']).filter(|v| !v.is_empty()).all(|v| v.parse::<i64>().is_ok());
    if whole { format!("{}{value}", crate::motion::WHOLE) } else { value.to_string() }
}

/// One value of one type, computed; None when it is not of it.
/// The items of a list with commas, those of a function (`rgb(1, 2, 3)`) being its own; an empty one is an item, of no type.
fn between_commas(value: &str) -> Vec<&str> {
    let (mut depth, mut start, mut items) = (0i32, 0, Vec::new());
    for (i, b) in value.bytes().enumerate() {
        match b {
            b'(' => depth += 1,
            b')' => depth -= 1,
            b',' if depth == 0 => {
                items.push(value[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    items.push(value[start..].trim());
    items
}

fn compute_one(kind: &Kind, value: &str) -> Option<String> {
    let lower = value.to_ascii_lowercase();
    let value = lower.as_str();
    match kind {
        Kind::Length => length(value).map(|px| format!("{}px", format(px))),
        Kind::Number => parse_double(value).filter(|n| n.is_finite()).map(format),
        Kind::Integer => parse_double(value).filter(|n| n.fract() == 0.0 && n.is_finite()).map(format),
        Kind::Percentage => percentage(value).map(|p| format!("{}%", format(p))),
        Kind::LengthPercentage => length(value)
            .map(|px| format!("{}px", format(px)))
            .or_else(|| percentage(value).map(|p| format!("{}%", format(p))))
            .or_else(|| (value.starts_with("calc(") && value.ends_with(')')).then(|| value.to_string())),
        Kind::Angle => angle(value).map(|deg| format!("{}deg", format(deg))),
        Kind::Time => time(value).map(|s| format!("{}s", format(s))),
        Kind::Color => match crate::compiler::paint::try_color(value)? {
            Some(rgba) => Some(rgba_text(rgba)),
            None => Some("currentcolor".to_string()),
        },
        Kind::CustomIdent => (!value.is_empty()
            && value.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_')
            && !value.chars().next().is_some_and(|c| c.is_ascii_digit())
            && !crate::validity::WIDE_KEYWORDS.contains(&value)
            && value != "default")
            .then(|| value.to_string()),
        Kind::Ident(word) => (value == word).then(|| value.to_string()),
        Kind::Any => Some(value.to_string()),
    }
}

fn length(value: &str) -> Option<f64> {
    if value == "0" {
        return Some(0.0);
    }
    value.strip_suffix("px").and_then(parse_double).filter(|n| n.is_finite())
}

fn percentage(value: &str) -> Option<f64> {
    value.strip_suffix('%').and_then(parse_double).filter(|n| n.is_finite())
}

/// An angle in degrees.
pub fn angle(value: &str) -> Option<f64> {
    let (n, factor) = if let Some(n) = value.strip_suffix("deg") {
        (n, 1.0)
    } else if let Some(n) = value.strip_suffix("grad") {
        (n, 0.9)
    } else if let Some(n) = value.strip_suffix("rad") {
        (n, 180.0 / std::f64::consts::PI)
    } else if let Some(n) = value.strip_suffix("turn") {
        (n, 360.0)
    } else if value == "0" {
        ("0", 1.0)
    } else {
        return None;
    };
    parse_double(n).filter(|n| n.is_finite()).map(|n| n * factor)
}

fn time(value: &str) -> Option<f64> {
    if let Some(n) = value.strip_suffix("ms") {
        return parse_double(n).map(|n| n / 1000.0);
    }
    value.strip_suffix('s').and_then(parse_double)
}

fn rgba_text(rgba: u32) -> String {
    let [r, g, b, a] = rgba.to_be_bytes();
    if a == 255 { format!("rgb({r}, {g}, {b})") } else { format!("rgba({r}, {g}, {b}, {})", format(f64::from(a) / 255.0)) }
}

/// Two computed values of an interpolating syntax at `t` (0 the first, 1 the second; §6.2), as computed values; None
/// when either is not of the syntax's type.
pub fn interpolate(syntax: &Syntax, from: &str, to: &str, t: f64) -> Option<String> {
    let kind = &syntax.0.as_ref()?.first()?.kind;
    let lerp = |a: f64, b: f64| a + (b - a) * t;
    match kind {
        Kind::Length => Some(format!("{}px", format(lerp(length(from)?, length(to)?)))),
        Kind::Number => Some(format(lerp(parse_double(from)?, parse_double(to)?))),
        Kind::Integer => Some(format(lerp(parse_double(from)?, parse_double(to)?).round())),
        Kind::Percentage => Some(format!("{}%", format(lerp(percentage(from)?, percentage(to)?)))),
        Kind::Angle => Some(format!("{}deg", format(lerp(angle(from)?, angle(to)?)))),
        Kind::Time => Some(format!("{}s", format(lerp(time(from)?, time(to)?)))),
        Kind::Color => {
            let (a, b) = (crate::compiler::paint::try_color(from)??, crate::compiler::paint::try_color(to)??);
            let (a, b) = (a.to_be_bytes(), b.to_be_bytes());
            let mix: Vec<u8> = (0..4).map(|i| lerp(f64::from(a[i]), f64::from(b[i])).round().clamp(0.0, 255.0) as u8).collect();
            Some(rgba_text(u32::from_be_bytes([mix[0], mix[1], mix[2], mix[3]])))
        }
        _ => None,
    }
}

/// An @property rule's registration (§3): its name and descriptors; None when it is invalid (no syntax, no inherits,
/// an initial value missing where the syntax is not universal, or one that is not of the syntax or not computationally
/// independent).
pub fn register(name: &str, descriptors: &[(String, String)]) -> Option<(String, Registered)> {
    let name = name.trim();
    if !name.starts_with("--") || name.len() < 3 {
        return None;
    }
    let get = |key: &str| descriptors.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v.trim());
    let syntax = Syntax::parse(get("syntax")?)?;
    let inherits = match get("inherits")?.to_ascii_lowercase().as_str() {
        "true" => true,
        "false" => false,
        _ => return None,
    };
    let initial = match get("initial-value") {
        Some(v) => {
            let lower = v.to_ascii_lowercase();
            // Computationally independent: no font-relative or viewport length, no var().
            if lower.contains("var(") || ["em", "ex", "ch", "lh", "cap", "ic", "rcap", "ric", "vw", "vh", "vmin", "vmax", "cq"].iter().any(|u| has_unit(&lower, u)) {
                return None;
            }
            Some(syntax.compute(&crate::values::resolve_math(&crate::values::replace_unit_numbers(v, &mut |n, unit| {
                let n = parse_double(n)?;
                let px = match unit {
                    "in" => n * 96.0,
                    "cm" => n * 96.0 / 2.54,
                    "mm" => n * 96.0 / 25.4,
                    "q" => n * 96.0 / 101.6,
                    "pt" => n * 96.0 / 72.0,
                    "pc" => n * 16.0,
                    _ => return None,
                };
                Some(format!("{}px", format(px)))
            })))?)
        }
        None if syntax.0.is_none() => None,
        None => return None,
    };
    Some((name.to_string(), Registered { syntax, inherits, initial }))
}

/// Whether a number with `unit` is in `value` (rem only as rem).
fn has_unit(value: &str, unit: &str) -> bool {
    let b = value.as_bytes();
    let mut from = 0;
    while let Some(at) = value[from..].find(unit) {
        let i = from + at;
        let digit_before = i > 0 && (b[i - 1].is_ascii_digit() || b[i - 1] == b'.');
        let after = b.get(i + unit.len()).copied();
        let word_after = after.is_some_and(|c| c.is_ascii_alphanumeric());
        let rem = unit == "em" && i > 0 && b[i - 1] == b'r';
        if digit_before && !word_after && !rem {
            return true;
        }
        from = i + unit.len();
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn syntaxes_check_and_compute_values() {
        let length = Syntax::parse("'<length>'").unwrap();
        assert_eq!(length.compute("12px"), Some("12px".into()));
        assert_eq!(length.compute("red"), None);
        let either = Syntax::parse("\"<color> | auto\"").unwrap();
        assert_eq!(either.compute("auto"), Some("auto".into()));
        assert!(either.compute("#ff0000").is_some_and(|c| c == "rgb(255, 0, 0)"));
        assert_eq!(Syntax::parse("<angle>").unwrap().compute("0.5turn"), Some("180deg".into()));
        assert_eq!(Syntax::parse("<length>+").unwrap().compute("1px 2px"), Some("1px 2px".into()));
        assert_eq!(Syntax::parse("<number>#").unwrap().compute("1, 2.5"), Some("1, 2.5".into()));
        assert_eq!(Syntax::parse("<number>#").unwrap().compute("1, , 2.5"), None);
        assert_eq!(Syntax::parse("<color>#").unwrap().compute("rgb(1, 2, 3), red"), Some("rgb(1, 2, 3), rgb(255, 0, 0)".into()));
        assert_eq!(Syntax::parse("<color>+").unwrap().compute("rgb(1, 2, 3) red"), Some("rgb(1, 2, 3) rgb(255, 0, 0)".into()));
        assert!(Syntax::parse("<nonsense>").is_none());
        assert!(Syntax::parse("<angle>").unwrap().interpolates());
        assert!(!Syntax::parse("<angle>+").unwrap().interpolates());
        assert_eq!(interpolate(&Syntax::parse("<angle>").unwrap(), "0deg", "360deg", 0.25), Some("90deg".into()));
        assert_eq!(interpolate(&Syntax::parse("<color>").unwrap(), "rgb(0, 0, 0)", "rgb(255, 255, 255)", 0.5), Some("rgb(128, 128, 128)".into()));
    }

    #[test]
    fn an_invalid_registration_is_none() {
        let d = |pairs: &[(&str, &str)]| pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<Vec<_>>();
        assert!(register("--a", &d(&[("syntax", "'<length>'"), ("inherits", "false"), ("initial-value", "1in")])).is_some_and(|r| r.1.initial.as_deref() == Some("96px")));
        assert!(register("--a", &d(&[("syntax", "'<length>'"), ("inherits", "false")])).is_none());
        assert!(register("--a", &d(&[("syntax", "'<length>'"), ("initial-value", "0")])).is_none());
        assert!(register("--a", &d(&[("syntax", "'<length>'"), ("inherits", "true"), ("initial-value", "2em")])).is_none());
        assert!(register("--a", &d(&[("syntax", "'*'"), ("inherits", "true")])).is_some_and(|r| r.1.initial.is_none()));
        assert!(register("a", &d(&[("syntax", "'*'"), ("inherits", "true")])).is_none());
    }
}
