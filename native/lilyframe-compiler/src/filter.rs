//! An element's `filter` (Filter Effects 1 §5) as the view draws it, ported from the C# host's `LilyFilters.cs` and FrogUI's
//! `UIColorMatrix` (5e096178): its colour functions (invert, brightness, contrast, grayscale, sepia, saturate,
//! hue-rotate) one matrix its layer goes through, its opacity() functions its layer's alpha, and what it lists that is
//! not drawn (blur(), drop-shadow(), url()).

/// A colour transform a layer's picture goes through: red, green and blue each a weighted sum of the three plus an
/// offset, on straight colours in 0..1, the result clamped to 0..1; alpha untouched. Rows: red's, green's, blue's (the
/// weights of red, green and blue, then the offset), in single precision as FrogUI's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorMatrix(pub [f32; 12]);

impl ColorMatrix {
    pub const IDENTITY: ColorMatrix = ColorMatrix([1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]);

    pub fn is_identity(&self) -> bool {
        *self == Self::IDENTITY
    }

    /// A 3×3 matrix on red, green and blue (rows of three), no offset.
    pub fn linear3(m: [f32; 9]) -> ColorMatrix {
        ColorMatrix([m[0], m[1], m[2], 0.0, m[3], m[4], m[5], 0.0, m[6], m[7], m[8], 0.0])
    }

    /// Each channel c to slope · c + intercept (brightness, contrast, invert).
    pub fn linear(slope: f32, intercept: f32) -> ColorMatrix {
        ColorMatrix([slope, 0.0, 0.0, intercept, 0.0, slope, 0.0, intercept, 0.0, 0.0, slope, intercept])
    }

    /// This transform, then `next` (CSS's filter list, left to right).
    pub fn then(&self, next: &ColorMatrix) -> ColorMatrix {
        let [rr, rg, rb, ro, gr, gg, gb, go, br, bg, bb, bo] = self.0;
        let n = &next.0;
        ColorMatrix([
            n[0] * rr + n[1] * gr + n[2] * br,
            n[0] * rg + n[1] * gg + n[2] * bg,
            n[0] * rb + n[1] * gb + n[2] * bb,
            n[0] * ro + n[1] * go + n[2] * bo + n[3],
            n[4] * rr + n[5] * gr + n[6] * br,
            n[4] * rg + n[5] * gg + n[6] * bg,
            n[4] * rb + n[5] * gb + n[6] * bb,
            n[4] * ro + n[5] * go + n[6] * bo + n[7],
            n[8] * rr + n[9] * gr + n[10] * br,
            n[8] * rg + n[9] * gg + n[10] * bg,
            n[8] * rb + n[9] * gb + n[10] * bb,
            n[8] * ro + n[9] * go + n[10] * bo + n[11],
        ])
    }

    /// A straight 0xRRGGBBAA colour through the matrix, its alpha kept.
    pub fn apply(&self, rgba: u32) -> u32 {
        let (r, g, b) = ((rgba >> 24) as f32 / 255.0, ((rgba >> 16) & 0xFF) as f32 / 255.0, ((rgba >> 8) & 0xFF) as f32 / 255.0);
        let m = &self.0;
        let channel = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round_ties_even() as u32;
        channel(m[0] * r + m[1] * g + m[2] * b + m[3]) << 24
            | channel(m[4] * r + m[5] * g + m[6] * b + m[7]) << 16
            | channel(m[8] * r + m[9] * g + m[10] * b + m[11]) << 8
            | (rgba & 0xFF)
    }
}

/// An element's filter: its colour functions' matrix (None when there are none, or they leave colours as they are), its
/// opacity() functions multiplied (1 without any), and the functions it lists that are not drawn, as the compile report
/// names them.
#[derive(Clone, Debug, PartialEq)]
pub struct Filter {
    pub matrix: Option<ColorMatrix>,
    pub opacity: f64,
    pub not_drawn: Option<String>,
}

impl Filter {
    /// A filter list (lower case, its custom properties substituted; not `none`); None when it is not one (the
    /// declaration is then invalid: an unknown function, a negative amount, a length where an amount goes).
    pub fn parse(value: &str) -> Option<Filter> {
        let b = value.as_bytes();
        let (mut matrix, mut opacity, mut not_drawn): (Option<ColorMatrix>, f64, Vec<String>) = (None, 1.0, Vec::new());
        let (mut i, mut functions) = (0usize, 0usize);
        loop {
            while i < value.len() && value[i..].starts_with(char::is_whitespace) {
                i += value[i..].chars().next().map_or(1, char::len_utf8);
            }
            if i == value.len() {
                break;
            }
            let open = value[i..].find('(')? + i;
            let name = value[i..open].trim();
            // Its arguments, to the matching parenthesis (drop-shadow's colour may be rgb(…)).
            let (mut depth, mut close) = (0i32, None);
            for (k, &c) in b.iter().enumerate().skip(open) {
                if c == b'(' {
                    depth += 1;
                } else if c == b')' {
                    depth -= 1;
                    if depth == 0 {
                        close = Some(k);
                        break;
                    }
                }
            }
            let close = close?;
            let args = value[open + 1..close].trim();
            i = close + 1;
            functions += 1;
            let step = match name {
                "blur" | "drop-shadow" | "url" => {
                    not_drawn.push(format!("filter: {name}()"));
                    continue;
                }
                "opacity" => {
                    opacity *= amount(args, true)?;
                    continue;
                }
                "invert" => {
                    let a = amount(args, true)?;
                    ColorMatrix::linear((1.0 - 2.0 * a) as f32, a as f32)
                }
                "brightness" => ColorMatrix::linear(amount(args, false)? as f32, 0.0),
                "contrast" => {
                    let a = amount(args, false)?;
                    ColorMatrix::linear(a as f32, (0.5 - 0.5 * a) as f32)
                }
                "grayscale" => grayscale(amount(args, true)?),
                "sepia" => sepia(amount(args, true)?),
                "saturate" => saturate(amount(args, false)?),
                "hue-rotate" => hue_rotate(angle(args)?),
                _ => return None,
            };
            matrix = Some(match matrix {
                Some(before) => before.then(&step),
                None => step,
            });
        }
        if functions == 0 {
            return None;
        }
        if matrix.is_some_and(|m| m.is_identity()) {
            matrix = None;
        }
        // Each name once, in the order first listed (LINQ's Distinct).
        let mut distinct: Vec<String> = Vec::new();
        for n in not_drawn {
            if !distinct.contains(&n) {
                distinct.push(n);
            }
        }
        Some(Filter { matrix, opacity, not_drawn: (!distinct.is_empty()).then(|| distinct.join(", ")) })
    }
}

// An amount: a number or a percentage, 1 when left out; None when negative or not one. Those of invert, grayscale,
// sepia and opacity are clamped to 1 (Filter Effects 1 §13).
fn amount(text: &str, clamp: bool) -> Option<f64> {
    if text.is_empty() {
        return Some(1.0);
    }
    let percent = text.ends_with('%');
    let mut v = crate::number::parse_double(if percent { &text[..text.len() - 1] } else { text })?;
    if v < 0.0 || !v.is_finite() {
        return None;
    }
    if percent {
        v /= 100.0;
    }
    Some(if clamp { v.min(1.0) } else { v })
}

// hue-rotate's angle in degrees: deg, grad, rad, turn, or a unitless zero; 0 when left out.
fn angle(text: &str) -> Option<f64> {
    if text.is_empty() {
        return Some(0.0);
    }
    let (unit, scale) = if text.ends_with("deg") {
        ("deg", 1.0)
    } else if text.ends_with("grad") {
        ("grad", 0.9)
    } else if text.ends_with("rad") {
        ("rad", 180.0 / std::f64::consts::PI)
    } else if text.ends_with("turn") {
        ("turn", 360.0)
    } else {
        ("", 0.0)
    };
    let v = crate::number::parse_double(&text[..text.len() - unit.len()])?;
    if unit.is_empty() {
        return (v == 0.0).then_some(0.0);
    }
    Some(v * scale)
}

// Filter Effects 1 §13's matrices (the ones Chromium builds: cc's render_surface_filters).
fn grayscale(amount: f64) -> ColorMatrix {
    let k = (1.0 - amount) as f32;
    ColorMatrix::linear3([
        0.2126 + 0.7874 * k, 0.7152 - 0.7152 * k, 0.0722 - 0.0722 * k,
        0.2126 - 0.2126 * k, 0.7152 + 0.2848 * k, 0.0722 - 0.0722 * k,
        0.2126 - 0.2126 * k, 0.7152 - 0.7152 * k, 0.0722 + 0.9278 * k,
    ])
}

fn sepia(amount: f64) -> ColorMatrix {
    let k = (1.0 - amount) as f32;
    ColorMatrix::linear3([
        0.393 + 0.607 * k, 0.769 - 0.769 * k, 0.189 - 0.189 * k,
        0.349 - 0.349 * k, 0.686 + 0.314 * k, 0.168 - 0.168 * k,
        0.272 - 0.272 * k, 0.534 - 0.534 * k, 0.131 + 0.869 * k,
    ])
}

fn saturate(amount: f64) -> ColorMatrix {
    let s = amount as f32;
    ColorMatrix::linear3([
        0.213 + 0.787 * s, 0.715 - 0.715 * s, 0.072 - 0.072 * s,
        0.213 - 0.213 * s, 0.715 + 0.285 * s, 0.072 - 0.072 * s,
        0.213 - 0.213 * s, 0.715 - 0.715 * s, 0.072 + 0.928 * s,
    ])
}

fn hue_rotate(degrees: f64) -> ColorMatrix {
    let radians = degrees * std::f64::consts::PI / 180.0;
    let (cos, sin) = (radians.cos() as f32, radians.sin() as f32);
    ColorMatrix::linear3([
        0.213 + cos * 0.787 - sin * 0.213, 0.715 - cos * 0.715 - sin * 0.715, 0.072 - cos * 0.072 + sin * 0.928,
        0.213 - cos * 0.213 + sin * 0.143, 0.715 + cos * 0.285 + sin * 0.140, 0.072 - cos * 0.072 - sin * 0.283,
        0.213 - cos * 0.213 - sin * 0.787, 0.715 - cos * 0.715 + sin * 0.715, 0.072 + cos * 0.928 + sin * 0.072,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(r: u32, g: u32, b: u32) -> u32 {
        r << 24 | g << 16 | b << 8 | 0xFF
    }

    // The C# host's FilterTests (5e096178), the parser's cases.
    #[test]
    fn the_colour_functions_are_one_matrix_in_their_order() {
        let invert = Filter::parse("invert(1)").unwrap();
        assert_eq!(invert.matrix.unwrap().apply(rgb(0, 100, 255)), rgb(255, 155, 0));
        assert_eq!(invert.opacity, 1.0);
        // Bootstrap's --bs-btn-close-white-filter: a dark cross made white.
        let white = Filter::parse("invert(1) grayscale(100%) brightness(200%)").unwrap();
        assert_eq!(white.matrix.unwrap().apply(rgb(0, 0, 0)), rgb(255, 255, 255));
        // Amounts over 100% clamped where the function says so (invert), kept where it does not (brightness).
        assert_eq!(Filter::parse("invert(1)").unwrap().matrix, Filter::parse("invert(250%)").unwrap().matrix);
        assert_eq!(Filter::parse("brightness(3)").unwrap().matrix.unwrap().apply(rgb(50, 50, 50)), rgb(150, 150, 150));
        // Left out, an amount is 1 (hue-rotate's angle 0).
        assert_eq!(Filter::parse("grayscale(1)").unwrap().matrix, Filter::parse("grayscale()").unwrap().matrix);
        assert_eq!(Filter::parse("hue-rotate()").unwrap().matrix, None);
        // A half turn of hue: red goes towards cyan.
        let turned = Filter::parse("hue-rotate(0.5turn)").unwrap().matrix.unwrap().apply(rgb(255, 0, 0));
        assert!(turned >> 24 < 60 && (turned >> 16) & 0xFF > 80 && (turned >> 8) & 0xFF > 80, "{turned:08x}");
        assert_eq!(Filter::parse("hue-rotate(180deg)").unwrap().matrix, Filter::parse("hue-rotate(0.5turn)").unwrap().matrix);
    }

    #[test]
    fn opacity_is_an_alpha_and_what_is_not_drawn_is_named() {
        let f = Filter::parse("opacity(50%) blur(2px) opacity(0.5) drop-shadow(0 0 2px rgb(0 0 0 / 50%))").unwrap();
        assert!((f.opacity - 0.25).abs() < 1e-6);
        assert_eq!(f.matrix, None);
        assert_eq!(f.not_drawn.as_deref(), Some("filter: blur(), filter: drop-shadow()"));
    }

    #[test]
    fn a_value_that_is_not_a_filter_list_is_invalid() {
        for value in ["invert(-1)", "brightness(2px)", "sparkle(1)", "invert(1", "hue-rotate(30)"] {
            assert_eq!(Filter::parse(value), None, "{value}");
        }
    }
}
