//! Numbers as .NET reads and writes them with the invariant culture, so the port reads values and writes strings
//! exactly as the C# compiler does.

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
    let mut i = 0;
    let mut digits = 0;
    while i < bb.len() && bb[i].is_ascii_digit() {
        i += 1;
        digits += 1;
    }
    if i < bb.len() && bb[i] == b'.' {
        i += 1;
        while i < bb.len() && bb[i].is_ascii_digit() {
            i += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return None;
    }
    if i < bb.len() && (bb[i] == b'e' || bb[i] == b'E') {
        let mut k = i + 1;
        if k < bb.len() && (bb[k] == b'+' || bb[k] == b'-') {
            k += 1;
        }
        let e = k;
        while k < bb.len() && bb[k].is_ascii_digit() {
            k += 1;
        }
        if k == e {
            return None;
        }
        i = k;
    }
    if i != bb.len() {
        return None;
    }
    body.parse::<f64>().ok().map(|v| sign * v)
}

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
    let n = digits.len() as i32;
    let mut out = String::new();
    if negative {
        out.push('-');
    }
    // .NET's shortest: fixed notation when -5 < exponent < 15, otherwise scientific "d.dddE+xx".
    if (-4..15).contains(&exponent) {
        if exponent >= 0 {
            if n <= exponent + 1 {
                out.push_str(&digits);
                for _ in 0..(exponent + 1 - n) {
                    out.push('0');
                }
            } else {
                out.push_str(&digits[..(exponent + 1) as usize]);
                out.push('.');
                out.push_str(&digits[(exponent + 1) as usize..]);
            }
        } else {
            out.push_str("0.");
            for _ in 0..(-exponent - 1) {
                out.push('0');
            }
            out.push_str(&digits);
        }
    } else {
        out.push_str(&digits[..1]);
        if n > 1 {
            out.push('.');
            out.push_str(&digits[1..]);
        }
        out.push('E');
        out.push(if exponent < 0 { '-' } else { '+' });
        out.push_str(&format!("{:02}", exponent.abs()));
    }
    out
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
