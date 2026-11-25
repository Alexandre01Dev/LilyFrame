//! A small JSON reader and writer: the parameters the JS surface sends (its normalized algorithm dictionaries) and JWKs,
//! read and written here so that a JWK's secret members never go through the page's realm as an object. Strict RFC 8259;
//! depth limited (a JWK is flat; the parameters are two levels deep).

use super::{Error, Result, data_error};

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Value>),
    Object(Vec<(String, Value)>),
}

const MAX_DEPTH: usize = 16;

/// A value's strings (a JWK's k, d, p...) and member names are wiped when it is dropped, a parse that fails half-way
/// included (each value built so far is dropped as the error goes up).
impl Drop for Value {
    fn drop(&mut self) {
        match self {
            Value::String(s) => wipe_string(s),
            Value::Object(members) => members.iter_mut().for_each(|(k, _)| wipe_string(k)),
            _ => {}
        }
    }
}

impl Value {
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Object(members) => members.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(s) => Some(s),
            _ => None,
        }
    }
}

fn bad() -> Error {
    data_error("The JSON is not valid.")
}

pub fn parse(text: &[u8]) -> Result<Value> {
    let mut p = Parser { s: text, i: 0 };
    p.space();
    let v = p.value(0)?;
    p.space();
    if p.i != p.s.len() {
        return Err(bad());
    }
    Ok(v)
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn space(&mut self) {
        while let Some(b' ' | b'\t' | b'\n' | b'\r') = self.s.get(self.i) {
            self.i += 1;
        }
    }

    fn eat(&mut self, word: &[u8]) -> Result<()> {
        if self.s[self.i..].starts_with(word) {
            self.i += word.len();
            Ok(())
        } else {
            Err(bad())
        }
    }

    fn value(&mut self, depth: usize) -> Result<Value> {
        if depth > MAX_DEPTH {
            return Err(bad());
        }
        match self.s.get(self.i).copied().ok_or_else(bad)? {
            b'{' => {
                self.i += 1;
                let mut members = Vec::new();
                self.space();
                if self.s.get(self.i) == Some(&b'}') {
                    self.i += 1;
                    return Ok(Value::Object(members));
                }
                loop {
                    self.space();
                    if self.s.get(self.i) != Some(&b'"') {
                        return Err(bad());
                    }
                    let k = self.string()?;
                    self.space();
                    self.eat(b":")?;
                    self.space();
                    let v = self.value(depth + 1)?;
                    members.push((k, v));
                    self.space();
                    match self.s.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b'}') => {
                            self.i += 1;
                            return Ok(Value::Object(members));
                        }
                        _ => return Err(bad()),
                    }
                }
            }
            b'[' => {
                self.i += 1;
                let mut items = Vec::new();
                self.space();
                if self.s.get(self.i) == Some(&b']') {
                    self.i += 1;
                    return Ok(Value::Array(items));
                }
                loop {
                    self.space();
                    items.push(self.value(depth + 1)?);
                    self.space();
                    match self.s.get(self.i) {
                        Some(b',') => self.i += 1,
                        Some(b']') => {
                            self.i += 1;
                            return Ok(Value::Array(items));
                        }
                        _ => return Err(bad()),
                    }
                }
            }
            b'"' => Ok(Value::String(self.string()?)),
            b't' => self.eat(b"true").map(|_| Value::Bool(true)),
            b'f' => self.eat(b"false").map(|_| Value::Bool(false)),
            b'n' => self.eat(b"null").map(|_| Value::Null),
            b'-' | b'0'..=b'9' => self.number(),
            _ => Err(bad()),
        }
    }

    fn number(&mut self) -> Result<Value> {
        let start = self.i;
        if self.s.get(self.i) == Some(&b'-') {
            self.i += 1;
        }
        match self.s.get(self.i) {
            Some(b'0') => self.i += 1,
            Some(b'1'..=b'9') => {
                while let Some(b'0'..=b'9') = self.s.get(self.i) {
                    self.i += 1;
                }
            }
            _ => return Err(bad()),
        }
        if self.s.get(self.i) == Some(&b'.') {
            self.i += 1;
            let digits = self.i;
            while let Some(b'0'..=b'9') = self.s.get(self.i) {
                self.i += 1;
            }
            if self.i == digits {
                return Err(bad());
            }
        }
        if let Some(b'e' | b'E') = self.s.get(self.i) {
            self.i += 1;
            if let Some(b'+' | b'-') = self.s.get(self.i) {
                self.i += 1;
            }
            let digits = self.i;
            while let Some(b'0'..=b'9') = self.s.get(self.i) {
                self.i += 1;
            }
            if self.i == digits {
                return Err(bad());
            }
        }
        let text = std::str::from_utf8(&self.s[start..self.i]).map_err(|_| bad())?;
        text.parse::<f64>().map(Value::Number).map_err(|_| bad())
    }

    fn hex4(&mut self) -> Result<u32> {
        let h = self.s.get(self.i..self.i + 4).ok_or_else(bad)?;
        // Four hex digits exactly (from_str_radix would also take a sign).
        if !h.iter().all(u8::is_ascii_hexdigit) {
            return Err(bad());
        }
        self.i += 4;
        let text = std::str::from_utf8(h).map_err(|_| bad())?;
        u32::from_str_radix(text, 16).map_err(|_| bad())
    }

    fn string(&mut self) -> Result<String> {
        self.i += 1; // the opening quote
        // As long as the literal at most (escapes only shorten it): no reallocation leaves a copy of a secret member
        // behind.
        let mut end = self.i;
        while end < self.s.len() && self.s[end] != b'"' {
            end += if self.s[end] == b'\\' { 2 } else { 1 };
        }
        let mut out: Vec<u8> = Vec::with_capacity(end.min(self.s.len()) - self.i + 4);
        loop {
            let b = *self.s.get(self.i).ok_or_else(bad)?;
            self.i += 1;
            match b {
                b'"' => break,
                b'\\' => {
                    let e = *self.s.get(self.i).ok_or_else(bad)?;
                    self.i += 1;
                    let c = match e {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => {
                            let mut u = self.hex4()?;
                            if (0xd800..0xdc00).contains(&u) && self.s[self.i..].starts_with(b"\\u") {
                                let save = self.i;
                                self.i += 2;
                                let low = self.hex4()?;
                                if (0xdc00..0xe000).contains(&low) {
                                    u = 0x10000 + ((u - 0xd800) << 10) + (low - 0xdc00);
                                } else {
                                    self.i = save;
                                }
                            }
                            // A lone surrogate becomes U+FFFD, as a USVString would.
                            char::from_u32(u).unwrap_or('\u{fffd}')
                        }
                        _ => return Err(bad()),
                    };
                    let mut buf = [0u8; 4];
                    out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
                }
                0..=0x1f => return Err(bad()),
                _ => out.push(b),
            }
        }
        String::from_utf8(out).map_err(|_| bad())
    }
}

/// Zeros over every string of a value (a JWK's secret members), keys included.
pub fn wipe_value(v: &mut Value) {
    match v {
        Value::String(s) => wipe_string(s),
        Value::Array(items) => items.iter_mut().for_each(wipe_value),
        Value::Object(members) => {
            for (k, v) in members.iter_mut() {
                wipe_string(k);
                wipe_value(v);
            }
        }
        _ => {}
    }
}

fn wipe_string(s: &mut String) {
    // SAFETY: zeros are valid UTF-8.
    super::wipe(unsafe { s.as_bytes_mut() });
}

/// A JSON string literal.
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
    fn json_is_read_strictly() {
        let v = parse(br#" {"a":[1,-2.5e3,true,null],"b":"x\u00e9\ud83d\ude00\n"} "#).unwrap();
        assert_eq!(v.get("b").unwrap().as_str().unwrap(), "x\u{e9}\u{1f600}\n");
        assert_eq!(v.get("a"), Some(&Value::Array(vec![Value::Number(1.0), Value::Number(-2500.0), Value::Bool(true), Value::Null])));
        // (and an escape with a sign or a space in its four digits: the audit's \u+004)
        for bad in [&b"{"[..], b"{\"a\":}", b"[1,]", b"01", b"\"\x01\"", b"{} x", b"tru", b"\"\\x\"", b"1.", b"-", b"\"\\u+004\"", b"\"\\u-001\"", b"\"\\u 041\""] {
            assert!(parse(bad).is_err(), "{:?}", String::from_utf8_lossy(bad));
        }
        let deep = "[".repeat(100) + &"]".repeat(100);
        assert!(parse(deep.as_bytes()).is_err());
        assert_eq!(quote("a\"\\\u{1}"), "\"a\\\"\\\\\\u0001\"");
    }
}
