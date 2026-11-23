//! Small text helpers for the backends: JSON strings out, a few fields read back from the browser's JSON, base64.

/// `text` as a JSON string literal.
pub fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c == '\u{2028}' || c == '\u{2029}' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Where the value of the first `"key":` starts in `json` (any depth: the browser's messages have unique keys).
fn value_at(json: &str, key: &str) -> Option<usize> {
    let pattern = format!("\"{key}\"");
    let mut from = 0;
    while let Some(found) = json[from..].find(&pattern) {
        let mut at = from + found + pattern.len();
        let bytes = json.as_bytes();
        while at < bytes.len() && bytes[at].is_ascii_whitespace() {
            at += 1;
        }
        if at < bytes.len() && bytes[at] == b':' {
            at += 1;
            while at < bytes.len() && bytes[at].is_ascii_whitespace() {
                at += 1;
            }
            return Some(at);
        }
        from = at;
    }
    None
}

/// The number at `key`.
pub fn json_number(json: &str, key: &str) -> Option<f64> {
    let at = value_at(json, key)?;
    let end = json[at..].find(|c: char| !(c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E'))).map_or(json.len(), |e| at + e);
    json[at..end].parse().ok()
}

/// The string at `key`, unescaped.
pub fn json_text(json: &str, key: &str) -> Option<String> {
    let at = value_at(json, key)?;
    parse_string(&json[at..])
}

/// The JSON string literal at the start of `json`, unescaped.
pub fn parse_string(json: &str) -> Option<String> {
    let mut chars = json.strip_prefix('"')?.chars();
    let mut out = String::new();
    loop {
        match chars.next()? {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'b' => out.push('\u{8}'),
                'f' => out.push('\u{c}'),
                'u' => {
                    let hex: String = chars.by_ref().take(4).collect();
                    let unit = u32::from_str_radix(&hex, 16).ok()?;
                    if (0xd800..0xdc00).contains(&unit) {
                        // A surrogate pair: 😀.
                        let rest: String = chars.by_ref().take(6).collect();
                        let low = rest.strip_prefix("\\u").and_then(|h| u32::from_str_radix(h, 16).ok())?;
                        out.push(char::from_u32(0x10000 + ((unit - 0xd800) << 10) + (low - 0xdc00)).unwrap_or('\u{fffd}'));
                    } else {
                        out.push(char::from_u32(unit).unwrap_or('\u{fffd}'));
                    }
                }
                c => out.push(c),
            },
            c => out.push(c),
        }
    }
}

/// Standard base64 (padding optional, whitespace skipped) onto `out`.
pub fn base64_decode(text: &str, out: &mut Vec<u8>) -> Result<(), &'static str> {
    out.clear();
    out.reserve(text.len() / 4 * 3);
    let (mut buffer, mut bits) = (0u32, 0u32);
    for &c in text.as_bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' => break,
            b' ' | b'\n' | b'\r' | b'\t' => continue,
            _ => return Err("not base64"),
        };
        buffer = (buffer << 6) | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_are_read_from_the_browsers_json() {
        let json = r#"{"data":"aGVsbG8=","metadata":{"offsetTop":0,"scrollOffsetX":0,"scrollOffsetY":233.5,"timestamp":1.7e9},"sessionId":4}"#;
        assert_eq!(json_number(json, "sessionId"), Some(4.0));
        assert_eq!(json_number(json, "scrollOffsetY"), Some(233.5));
        assert_eq!(json_number(json, "timestamp"), Some(1.7e9));
        let mut bytes = Vec::new();
        base64_decode(&json_text(json, "data").unwrap(), &mut bytes).unwrap();
        assert_eq!(bytes, b"hello");
        assert_eq!(json_number(json, "missing"), None);
    }

    #[test]
    fn strings_go_out_and_come_back() {
        let text = "a \"quote\", a \\ and\n\u{1}é 😀";
        let literal = json_string(text);
        assert_eq!(parse_string(&literal).unwrap(), text);
        assert_eq!(parse_string(r#""😀 é""#).unwrap(), "😀 é");
    }
}
