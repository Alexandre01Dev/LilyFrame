//! A small JSON reader and string writer (no crate): what the JS bridge's mutation records and host operations need.

use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Json>),
    Object(BTreeMap<String, Json>),
}

impl Json {
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Object(m) => m.get(key),
            _ => None,
        }
    }
    pub fn str(&self) -> Option<&str> {
        match self {
            Json::String(s) => Some(s),
            _ => None,
        }
    }
    pub fn boolean(&self) -> Option<bool> {
        match self {
            Json::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn int(&self) -> Option<i64> {
        match self {
            Json::Number(n) if n.fract() == 0.0 => Some(*n as i64),
            _ => None,
        }
    }
    pub fn num(&self) -> Option<f64> {
        match self {
            Json::Number(n) => Some(*n),
            _ => None,
        }
    }
    pub fn array(&self) -> &[Json] {
        match self {
            Json::Array(a) => a,
            _ => &[],
        }
    }
    pub fn is_null(&self) -> bool {
        matches!(self, Json::Null)
    }
}

pub fn parse(text: &str) -> Option<Json> {
    let mut p = Parser { s: text.as_bytes(), at: 0, depth: 0 };
    let v = p.value()?;
    p.ws();
    (p.at == p.s.len()).then_some(v)
}

/// How deep arrays and objects nest in what is read, as the C# host's JsonDocument (MaxDepth 2048): past it the text is
/// not read (None). A script's inserted subtree is two levels an element: 1,023 elements deep, past the HTML parser's
/// 512. The reader recurses a level a nesting: 3,000 fit a thread of 1 MiB, 6,000 overflowed it (audit of 2026-11-25, N4).
pub const MAX_DEPTH: usize = 2048;

struct Parser<'a> {
    s: &'a [u8],
    at: usize,
    /// The arrays and objects open where it reads.
    depth: usize,
}

impl Parser<'_> {
    fn ws(&mut self) {
        while self.at < self.s.len() && matches!(self.s[self.at], b' ' | b'\t' | b'\n' | b'\r') {
            self.at += 1;
        }
    }

    fn value(&mut self) -> Option<Json> {
        self.ws();
        if matches!(self.s.get(self.at), Some(b'{' | b'[')) {
            if self.depth >= MAX_DEPTH {
                return None;
            }
            self.depth += 1;
            let container = self.container();
            self.depth -= 1;
            return container;
        }
        self.scalar()
    }

    /// An object or an array, at `self.at`.
    fn container(&mut self) -> Option<Json> {
        match *self.s.get(self.at)? {
            b'{' => {
                self.at += 1;
                let mut m = BTreeMap::new();
                self.ws();
                if self.s.get(self.at) == Some(&b'}') {
                    self.at += 1;
                    return Some(Json::Object(m));
                }
                loop {
                    self.ws();
                    let Json::String(k) = self.string()? else { return None };
                    self.ws();
                    (self.s.get(self.at) == Some(&b':')).then_some(())?;
                    self.at += 1;
                    let v = self.value()?;
                    m.insert(k, v);
                    self.ws();
                    match *self.s.get(self.at)? {
                        b',' => self.at += 1,
                        b'}' => {
                            self.at += 1;
                            return Some(Json::Object(m));
                        }
                        _ => return None,
                    }
                }
            }
            b'[' => {
                self.at += 1;
                let mut a = Vec::new();
                self.ws();
                if self.s.get(self.at) == Some(&b']') {
                    self.at += 1;
                    return Some(Json::Array(a));
                }
                loop {
                    a.push(self.value()?);
                    self.ws();
                    match *self.s.get(self.at)? {
                        b',' => self.at += 1,
                        b']' => {
                            self.at += 1;
                            return Some(Json::Array(a));
                        }
                        _ => return None,
                    }
                }
            }
            _ => None,
        }
    }

    /// A string, true, false, null or a number, at `self.at`.
    fn scalar(&mut self) -> Option<Json> {
        match *self.s.get(self.at)? {
            b'"' => self.string(),
            b't' if self.s[self.at..].starts_with(b"true") => {
                self.at += 4;
                Some(Json::Bool(true))
            }
            b'f' if self.s[self.at..].starts_with(b"false") => {
                self.at += 5;
                Some(Json::Bool(false))
            }
            b'n' if self.s[self.at..].starts_with(b"null") => {
                self.at += 4;
                Some(Json::Null)
            }
            _ => {
                let start = self.at;
                while self.at < self.s.len() && matches!(self.s[self.at], b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9') {
                    self.at += 1;
                }
                std::str::from_utf8(&self.s[start..self.at]).ok()?.parse().ok().map(Json::Number)
            }
        }
    }

    fn hex4(&mut self) -> Option<u32> {
        let h = std::str::from_utf8(self.s.get(self.at..self.at + 4)?).ok()?;
        self.at += 4;
        u32::from_str_radix(h, 16).ok()
    }

    fn string(&mut self) -> Option<Json> {
        (self.s.get(self.at) == Some(&b'"')).then_some(())?;
        self.at += 1;
        let mut out = String::new();
        loop {
            let start = self.at;
            while self.at < self.s.len() && self.s[self.at] != b'"' && self.s[self.at] != b'\\' {
                self.at += 1;
            }
            out.push_str(std::str::from_utf8(self.s.get(start..self.at)?).ok()?);
            match *self.s.get(self.at)? {
                b'"' => {
                    self.at += 1;
                    return Some(Json::String(out));
                }
                _ => {
                    self.at += 1;
                    let c = *self.s.get(self.at)?;
                    self.at += 1;
                    match c {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let mut cp = self.hex4()?;
                            if (0xD800..0xDC00).contains(&cp) && self.s.get(self.at..self.at + 2) == Some(b"\\u") {
                                self.at += 2;
                                let low = self.hex4()?;
                                cp = 0x10000 + ((cp - 0xD800) << 10) + (low.wrapping_sub(0xDC00) & 0x3FF);
                            }
                            out.push(char::from_u32(cp).unwrap_or('\u{FFFD}'));
                        }
                        _ => return None,
                    }
                }
            }
        }
    }
}

/// A string as a JSON literal.
pub fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_records() {
        let v = parse(r#"[{"o":"text","i":12,"t":-3,"x":"1,234 étés 😀"},{"o":"attr","i":4,"n":"class","v":null}]"#).unwrap();
        let a = v.array();
        assert_eq!(a[0].get("o").and_then(Json::str), Some("text"));
        assert_eq!(a[0].get("t").and_then(Json::int), Some(-3));
        assert_eq!(a[0].get("x").and_then(Json::str), Some("1,234 étés 😀"));
        assert!(a[1].get("v").unwrap().is_null());
        assert_eq!(quote("a\"b\n"), r#""a\"b\n""#);
        assert!(parse("[1,").is_none());
    }
}
