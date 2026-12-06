//! Numbers as .NET reads and writes them with the invariant culture, so the port reads values and writes strings
//! exactly as the C# compiler does.

/// `double.TryParse(s, NumberStyles.Float, CultureInfo.InvariantCulture)`: the reader the CSS colours read their
/// numbers with (native/lilyframe-css-color).
pub use lilyframe_css_color::parse_double;

/// `int.TryParse(s, NumberStyles.Integer, CultureInfo.InvariantCulture)`.
pub fn parse_int(s: &str) -> Option<i32> {
    let t = s.trim_matches(|c: char| matches!(c, ' ' | '\t' | '\n' | '\u{b}' | '\u{c}' | '\r'));
    let digits = t.strip_prefix(['+', '-']).unwrap_or(t);
    if digits.is_empty() || !digits.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    t.parse::<i32>().ok()
}

/// `double.ToString(CultureInfo.InvariantCulture)` (.NET Core 3.0 and later): the shortest string that reads back
/// the same, in exponent form (`1E+16`, `1E-05`) where .NET switches to it.
pub fn format_double(v: f64) -> String {
    if v.is_nan() {
        return "NaN".into();
    }
    if v.is_infinite() {
        return if v > 0.0 { "Infinity".into() } else { "-Infinity".into() };
    }
    if v == 0.0 {
        return if v.is_sign_negative() { "-0".into() } else { "0".into() };
    }
    // The shortest digits and their decimal exponent, from Rust's own shortest formatting.
    let e = format!("{v:e}");
    let (mantissa, exponent) = e.split_once('e').unwrap();
    let exponent: i32 = exponent.parse().unwrap();
    let negative = mantissa.starts_with('-');
    let digits: String = mantissa.chars().filter(|c| c.is_ascii_digit()).collect();
    let mut out = String::new();
    if negative {
        out.push('-');
    }
    // .NET's shortest: fixed notation when -5 < exponent < 15, otherwise scientific "d.dddE+xx".
    if (-4..15).contains(&exponent) {
        push_fixed(&mut out, &digits, exponent);
    } else {
        push_scientific(&mut out, &digits, exponent);
    }
    out
}

/// The shortest digits `digits` × 10^(`exponent` + 1 − their count) in fixed notation.
fn push_fixed(out: &mut String, digits: &str, exponent: i32) {
    let n = digits.len() as i32;
    if exponent < 0 {
        out.push_str("0.");
        for _ in 0..(-exponent - 1) {
            out.push('0');
        }
        out.push_str(digits);
    } else if n <= exponent + 1 {
        out.push_str(digits);
        for _ in 0..(exponent + 1 - n) {
            out.push('0');
        }
    } else {
        out.push_str(&digits[..(exponent + 1) as usize]);
        out.push('.');
        out.push_str(&digits[(exponent + 1) as usize..]);
    }
}

/// The shortest digits in .NET's scientific notation, "d.dddE+xx".
fn push_scientific(out: &mut String, digits: &str, exponent: i32) {
    out.push_str(&digits[..1]);
    if digits.len() > 1 {
        out.push('.');
        out.push_str(&digits[1..]);
    }
    out.push('E');
    out.push(if exponent < 0 { '-' } else { '+' });
    out.push_str(&format!("{:02}", exponent.abs()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dotnet_numbers() {
        assert_eq!(parse_double(" +1.5e2 "), Some(150.0));
        assert_eq!(parse_double(".5"), Some(0.5));
        assert_eq!(parse_double("1."), Some(1.0));
        assert_eq!(parse_double("inf"), None);
        assert_eq!(parse_double("1e"), None);
        assert_eq!(format_double(12.5), "12.5");
        assert_eq!(format_double(1e16), "1E+16");
        assert_eq!(format_double(0.00001), "1E-05");
        assert_eq!(format_double(0.0001), "0.0001");
        assert_eq!(format_double(123456789012345.0), "123456789012345");
        assert_eq!(format_double(-0.1), "-0.1");
        assert_eq!(format_double(1.0 / 3.0), "0.3333333333333333");
    }
}
