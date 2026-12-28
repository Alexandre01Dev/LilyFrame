//! The transformation of an element of a drawing: its `transform` attribute, or what CSS says of it, which wins (CSS
//! Transforms 1 §7: the attribute is a presentation attribute): `translate`, `rotate`, `scale`, then `transform`, about its
//! `transform-origin` in its `transform-box` (Transforms 2 §6). CSS's syntax is its own: units, angles with theirs, the
//! functions of three dimensions, which an element of a drawing shows flattened (Blink's
//! `TransformHelper::ComputeTransform`, core/layout/svg/transform_helper.cc: the whole map's affine part). A value that is
//! not valid is as if it were not there.

use super::{get, number, parse_float, parse_transform, Context, Element, M, V2};

/// A map of space, by rows, points as columns.
type Map = [[f64; 4]; 4];

const FLAT: Map = [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];

/// `a` after `b`.
fn compose(a: &Map, b: &Map) -> Map {
    let mut out = [[0.0; 4]; 4];
    for (row, line) in out.iter_mut().enumerate() {
        for (column, v) in line.iter_mut().enumerate() {
            *v = (0..4).map(|k| a[row][k] * b[k][column]).sum();
        }
    }
    out
}

fn moved(x: f64, y: f64, z: f64) -> Map {
    let mut m = FLAT;
    (m[0][3], m[1][3], m[2][3]) = (x, y, z);
    m
}

fn scaled(x: f64, y: f64, z: f64) -> Map {
    let mut m = FLAT;
    (m[0][0], m[1][1], m[2][2]) = (x, y, z);
    m
}

/// A turn of `t` radians about an axis (Transforms 2 §13), exact at the quarters.
fn turned(axis: [f64; 3], t: f64) -> Map {
    let n = axis.iter().map(|v| v * v).sum::<f64>().sqrt();
    if !(n > 0.0 && n.is_finite()) {
        return FLAT;
    }
    let [x, y, z] = axis.map(|v| v / n);
    let quarters = t / std::f64::consts::FRAC_PI_2;
    let (s, c) = if (quarters - quarters.round()).abs() < 1e-9 {
        [(0.0, 1.0), (1.0, 0.0), (0.0, -1.0), (-1.0, 0.0)][quarters.round().rem_euclid(4.0) as usize]
    } else {
        t.sin_cos()
    };
    let k = 1.0 - c;
    [
        [c + x * x * k, x * y * k - z * s, x * z * k + y * s, 0.0],
        [y * x * k + z * s, c + y * y * k, y * z * k - x * s, 0.0],
        [z * x * k - y * s, z * y * k + x * s, c + z * z * k, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

/// The parts of a value between its spaces, or its commas (`by`), those inside parentheses kept whole.
fn parts(value: &str, by: fn(char) -> bool) -> Vec<&str> {
    let (mut out, mut depth, mut start) = (Vec::new(), 0u32, 0);
    for (i, c) in value.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            c if depth == 0 && by(c) => {
                out.push(&value[start..i]);
                start = i + c.len_utf8();
            }
            _ => {}
        }
    }
    out.push(&value[start..]);
    out.into_iter().map(str::trim).filter(|p| !p.is_empty()).collect()
}

/// A length, `of` what a percentage is of (None where it may be none); an em the font's size. A `calc()` is a sum of them
/// (what the compiler leaves of one, `calc(12px + 50%)`).
pub(crate) fn length(text: &str, of: Option<f64>, em: f64) -> Option<f64> {
    let t = text.trim();
    let lower = t.to_ascii_lowercase();
    if let Some(sum) = lower.strip_prefix("calc(").and_then(|r| r.strip_suffix(')')) {
        let (mut total, mut sign) = (0.0, 1.0);
        let mut awaited = true;
        for part in parts(sum, char::is_whitespace) {
            match (part, awaited) {
                ("+", false) => (sign, awaited) = (1.0, true),
                ("-", false) => (sign, awaited) = (-1.0, true),
                (term, true) if !term.starts_with("calc(") => (total, awaited) = (total + sign * length(term, of, em)?, false),
                _ => return None,
            }
        }
        return (!awaited).then_some(total);
    }
    let end = lower.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+'))).unwrap_or(lower.len());
    // (An exponent, `1e-7px`, as a script may write one.)
    let end = match lower[end..].strip_prefix('e').map(|r| r.trim_start_matches(['+', '-'])).filter(|r| r.starts_with(|c: char| c.is_ascii_digit())) {
        Some(_) => {
            let digits = end + 1 + lower[end + 1..].find(|c: char| c.is_ascii_digit())?;
            digits + lower[digits..].find(|c: char| !c.is_ascii_digit()).unwrap_or(lower.len() - digits)
        }
        None => end,
    };
    let v = parse_float(&lower[..end]).filter(|v| v.is_finite())?;
    let unit = match &lower[end..] {
        "px" => 1.0,
        "%" => return of.map(|of| v / 100.0 * of),
        "em" => em,
        "rem" => 16.0,
        "pt" => 96.0 / 72.0,
        "pc" => 16.0,
        "in" => 96.0,
        "cm" => 96.0 / 2.54,
        "mm" => 96.0 / 25.4,
        "q" => 96.0 / 101.6,
        "" if v == 0.0 => 0.0,
        _ => return None,
    };
    Some(v * unit)
}

/// An angle, in radians.
pub(crate) fn angle(text: &str) -> Option<f64> {
    let t = text.trim().to_ascii_lowercase();
    let pi = std::f64::consts::PI;
    for (unit, scale) in [("deg", pi / 180.0), ("grad", pi / 200.0), ("rad", 1.0), ("turn", 2.0 * pi)] {
        if let Some(v) = t.strip_suffix(unit).and_then(|v| parse_float(v.trim_end())) {
            return Some(v * scale).filter(|v| v.is_finite());
        }
    }
    (parse_float(&t) == Some(0.0)).then_some(0.0)
}

/// A factor: a number or a percentage.
fn factor(text: &str) -> Option<f64> {
    number(Some(text)).filter(|v| v.is_finite())
}

/// What a value's lengths are read with: the size of the box its percentages are of, and the font's.
struct Sizes {
    width: f64,
    height: f64,
    em: f64,
}

/// A `transform` list, the first function the outermost; None when one of them is not valid.
fn list(value: &str, sizes: &Sizes) -> Option<Map> {
    let mut out = FLAT;
    // (Each function with its parentheses, whatever separates them.)
    let mut rest = value.trim();
    while !rest.is_empty() {
        let open = rest.find('(')?;
        let mut depth = 0u32;
        let close = rest.char_indices().skip_while(|&(i, _)| i < open).find_map(|(i, c)| {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ => {}
            }
            (depth == 0).then_some(i)
        })?;
        let name = rest[..open].trim().to_ascii_lowercase();
        out = compose(&out, &function(&name, &parts(&rest[open + 1..close], |c| c == ','), sizes)?);
        rest = rest[close + 1..].trim_start();
    }
    Some(out)
}

fn function(name: &str, a: &[&str], sizes: &Sizes) -> Option<Map> {
    let x = |i: usize| length(a[i], Some(sizes.width), sizes.em);
    let y = |i: usize| length(a[i], Some(sizes.height), sizes.em);
    let z = |i: usize| length(a[i], None, sizes.em);
    let g = |i: usize| angle(a[i]);
    let f = |i: usize| factor(a[i]);
    let slanted = |ax: f64, ay: f64| {
        let mut m = FLAT;
        (m[0][1], m[1][0]) = (ax.tan(), ay.tan());
        m
    };
    Some(match (name, a.len()) {
        ("translate", 1) | ("translatex", 1) => moved(x(0)?, 0.0, 0.0),
        ("translate", 2) => moved(x(0)?, y(1)?, 0.0),
        ("translatey", 1) => moved(0.0, y(0)?, 0.0),
        ("translatez", 1) => moved(0.0, 0.0, z(0)?),
        ("translate3d", 3) => moved(x(0)?, y(1)?, z(2)?),
        ("scale", 1) => scaled(f(0)?, f(0)?, 1.0),
        ("scale", 2) => scaled(f(0)?, f(1)?, 1.0),
        ("scalex", 1) => scaled(f(0)?, 1.0, 1.0),
        ("scaley", 1) => scaled(1.0, f(0)?, 1.0),
        ("scalez", 1) => scaled(1.0, 1.0, f(0)?),
        ("scale3d", 3) => scaled(f(0)?, f(1)?, f(2)?),
        ("rotate", 1) | ("rotatez", 1) => turned([0.0, 0.0, 1.0], g(0)?),
        ("rotatex", 1) => turned([1.0, 0.0, 0.0], g(0)?),
        ("rotatey", 1) => turned([0.0, 1.0, 0.0], g(0)?),
        ("rotate3d", 4) => turned([parse_float(a[0])?, parse_float(a[1])?, parse_float(a[2])?], g(3)?),
        ("skew", 1) | ("skewx", 1) => slanted(g(0)?, 0.0),
        ("skew", 2) => slanted(g(0)?, g(1)?),
        ("skewy", 1) => slanted(0.0, g(0)?),
        // (What a perspective draws of a flat thing is flat again.)
        ("perspective", 1) => FLAT,
        ("matrix", 6) | ("matrix3d", 16) => {
            let v = a.iter().map(|v| parse_float(v.trim()).filter(|v| v.is_finite())).collect::<Option<Vec<f64>>>()?;
            let mut m = FLAT;
            if v.len() == 6 {
                (m[0][0], m[1][0], m[0][1], m[1][1], m[0][3], m[1][3]) = (v[0], v[1], v[2], v[3], v[4], v[5]);
            } else {
                for (i, v) in v.into_iter().enumerate() {
                    m[i % 4][i / 4] = v;
                }
            }
            m
        }
        _ => return None,
    })
}

/// The `translate`, `rotate` or `scale` property.
fn single(property: &str, value: &str, sizes: &Sizes) -> Option<Map> {
    let p = parts(value, char::is_whitespace);
    match (property, p.as_slice()) {
        ("translate", [x]) => function("translate", &[x], sizes),
        ("translate", [x, y]) => function("translate", &[x, y], sizes),
        ("translate", [x, y, z]) => function("translate3d", &[x, y, z], sizes),
        ("scale", [x]) => function("scale", &[x], sizes),
        ("scale", [x, y]) => function("scale", &[x, y], sizes),
        ("scale", [x, y, z]) => function("scale3d", &[x, y, z], sizes),
        ("rotate", [t]) => function("rotate", &[t], sizes),
        ("rotate", [axis, t]) => {
            let (axis, t) = if angle(axis).is_some() { (t, axis) } else { (axis, t) };
            match axis.to_ascii_lowercase().as_str() {
                "x" => function("rotatex", &[t], sizes),
                "y" => function("rotatey", &[t], sizes),
                "z" => function("rotate", &[t], sizes),
                _ => None,
            }
        }
        ("rotate", [x, y, z, t]) => function("rotate3d", &[x, y, z, t], sizes),
        _ => None,
    }
}

/// `transform-origin` in a box of `sizes`: keywords, lengths, percentages; None when it is not valid.
fn origin(value: &str, sizes: &Sizes) -> Option<(f64, f64)> {
    let p = parts(value, char::is_whitespace);
    let across = |v: &str| match v {
        "left" => Some(0.0),
        "center" => Some(sizes.width / 2.0),
        "right" => Some(sizes.width),
        v => length(v, Some(sizes.width), sizes.em),
    };
    let down = |v: &str| match v {
        "top" => Some(0.0),
        "center" => Some(sizes.height / 2.0),
        "bottom" => Some(sizes.height),
        v => length(v, Some(sizes.height), sizes.em),
    };
    match p.as_slice() {
        [one @ ("top" | "bottom")] => Some((sizes.width / 2.0, down(one)?)),
        [one] => Some((across(one)?, sizes.height / 2.0)),
        [x, y] | [x, y, _] => match (across(x), down(y)) {
            (Some(x), Some(y)) => Some((x, y)),
            // (Two keywords the other way round.)
            _ => Some((across(y)?, down(x)?)),
        },
        _ => None,
    }
}

impl Context<'_> {
    /// The transformation of `e`, whose properties are `p`, in its parent's user space; None without one. `bbox`: its
    /// box (`object_bbox`), asked only when its `transform-box` is its own; `viewport`: the nearest one's size, which
    /// percentages are of otherwise. `font_size`: its font's.
    pub(crate) fn own_transform(&self, e: &Element, p: &[(String, String)], font_size: f64, viewport: V2, bbox: impl FnOnce() -> Option<[f32; 4]>) -> Option<M> {
        let own = |name: &str| {
            let value = get(p, name)?.trim();
            let value = value.strip_suffix("!important").unwrap_or(value).trim_end();
            (!value.is_empty()).then_some(value)
        };
        let attribute = e.attr("transform");
        let styled = p.iter().any(|(n, _)| matches!(n.as_str(), "transform" | "translate" | "rotate" | "scale"));
        if attribute.is_none() && !styled {
            return None;
        }
        // The box its origin and its percentages are of: the viewport's, at its user space's 0, 0 (Transforms 1 §8), or its
        // own.
        let (mut left, mut top) = (0.0, 0.0);
        let mut sizes = Sizes { width: f64::from(viewport.x), height: f64::from(viewport.y), em: font_size };
        if let Some(kind @ ("fill-box" | "content-box" | "stroke-box" | "border-box")) = own("transform-box") {
            let b = bbox().unwrap_or([0.0; 4]).map(f64::from);
            let around = if matches!(kind, "stroke-box" | "border-box") && get(p, "stroke").is_some_and(|s| s.trim() != "none") {
                super::length(get(p, "stroke-width")).unwrap_or(1.0).max(0.0) / 2.0
            } else {
                0.0
            };
            (left, top) = (b[0] - around, b[1] - around);
            (sizes.width, sizes.height) = (b[2] - b[0] + 2.0 * around, b[3] - b[1] + 2.0 * around);
        }
        // `None`: as if it were not there; `Some(None)`: none.
        let read = |property: &str| -> Option<Map> {
            let value = own(property)?;
            if value.eq_ignore_ascii_case("none") {
                return Some(FLAT);
            }
            if property == "transform" { list(value, &sizes) } else { single(property, value, &sizes) }
        };
        let transform = read("transform").or_else(|| {
            let m = parse_transform(attribute?);
            let mut map = FLAT;
            (map[0][0], map[1][0], map[0][1]) = (f64::from(m.m11), f64::from(m.m12), f64::from(m.m21));
            (map[1][1], map[0][3], map[1][3]) = (f64::from(m.m22), f64::from(m.m31), f64::from(m.m32));
            Some(map)
        });
        // (0 0 by default for what a drawing holds: svg.css.)
        let about = own("transform-origin").or_else(|| e.attr("transform-origin")).and_then(|v| origin(&v.trim().to_ascii_lowercase(), &sizes)).unwrap_or((0.0, 0.0));
        let (ox, oy) = (left + about.0, top + about.1);
        let mut m = moved(ox, oy, 0.0);
        for part in [read("translate"), read("rotate"), read("scale"), transform].into_iter().flatten() {
            m = compose(&m, &part);
        }
        m = compose(&m, &moved(-ox, -oy, 0.0));
        let flat = [m[0][0], m[1][0], m[0][1], m[1][1], m[0][3], m[1][3]].map(|v| v as f32);
        flat.iter().all(|v| v.is_finite()).then(|| M::new(flat[0], flat[1], flat[2], flat[3], flat[4], flat[5]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(value: &str, point: (f64, f64)) -> Option<(f64, f64)> {
        let m = list(value, &Sizes { width: 200.0, height: 100.0, em: 10.0 })?;
        let round = |v: f64| (v * 1000.0).round() / 1000.0;
        Some((round(m[0][0] * point.0 + m[0][1] * point.1 + m[0][3]), round(m[1][0] * point.0 + m[1][1] * point.1 + m[1][3])))
    }

    #[test]
    fn a_list_is_read_as_css_writes_it() {
        assert_eq!(at("translate(10px, 5%)", (1.0, 1.0)), Some((11.0, 6.0)));
        assert_eq!(at("translate(-50%) scale(2)", (1.0, 1.0)), Some((-98.0, 2.0)));
        assert_eq!(at("translateY(calc(50% - 1em))", (0.0, 0.0)), Some((0.0, 40.0)));
        assert_eq!(at("rotate(90deg)", (1.0, 0.0)), Some((0.0, 1.0)));
        assert_eq!(at("ROTATE(.25turn)translateX(1e1px)", (0.0, 0.0)), Some((0.0, 10.0)));
        assert_eq!(at("rotateY(60deg)", (10.0, 3.0)), Some((5.0, 3.0)));
        assert_eq!(at("rotateY(90deg) rotateY(-90deg)", (10.0, 3.0)), Some((10.0, 3.0)));
        assert_eq!(at("matrix(1, 2, 3, 4, 5, 6)", (1.0, 1.0)), Some((9.0, 12.0)));
        assert_eq!(at("matrix3d(1,0,0,0, 0,1,0,0, 0,0,1,0, 7,8,9,1)", (0.0, 0.0)), Some((7.0, 8.0)));
        assert_eq!(at("skewX(45deg)", (0.0, 2.0)), Some((2.0, 2.0)));
        assert_eq!(at("", (1.0, 2.0)), Some((1.0, 2.0)));
        // A length or an angle without its unit, too many of them, an unknown function: none of the list.
        for wrong in ["translate(10)", "rotate(45)", "scale(1, 2, 3)", "turn(1deg)", "rotate(1deg", "translateZ(5%)", "translate(calc(1px +))"] {
            assert_eq!(at(wrong, (0.0, 0.0)), None, "{wrong}");
        }
    }

    #[test]
    fn an_origin_is_read_either_way_round() {
        let sizes = Sizes { width: 200.0, height: 100.0, em: 10.0 };
        for (value, told) in [
            ("center", (100.0, 50.0)),
            ("top", (100.0, 0.0)),
            ("bottom right", (200.0, 100.0)),
            ("right bottom", (200.0, 100.0)),
            ("25% 3px", (50.0, 3.0)),
            ("10px", (10.0, 50.0)),
            ("0 0 5px", (0.0, 0.0)),
            ("center top", (100.0, 0.0)),
        ] {
            assert_eq!(origin(value, &sizes), Some(told), "{value}");
        }
        assert_eq!(origin("somewhere", &sizes), None);
    }
}
