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

/// How deep arrays and objects may nest in what the host parses (the bridge's records of a page's DOM nest two levels a
/// node: a subtree 256 nodes deep, where Blink's parser stops at 512 for a whole page): deeper is no JSON of ours,
/// refused before the parser's recursion (and the value's drop) runs out of stack. 2048 overflowed a test thread's
/// 2 MB in a debug build; 512 leaves a debug build's 1 MB main thread room.
pub const MAX_DEPTH: u32 = 512;

pub fn parse(text: &str) -> Option<Json> {
    parse_limited(text, MAX_DEPTH)
}

/// `parse` with at most `max_depth` levels of arrays and objects (a file a page names, its manifest: a few).
pub fn parse_limited(text: &str, max_depth: u32) -> Option<Json> {
    let mut p = Parser { s: text.as_bytes(), at: 0, depth: 0, max_depth };
    let v = p.value()?;
    p.ws();
    (p.at == p.s.len()).then_some(v)
}

/// The items of the array `text` holds, parsed one at a time as they are asked for: a script's batch of DOM records
/// (3.6 MB for a page that makes 60,000 elements again) is applied record by record, never all of it parsed at once
/// (the tree of values was twenty times the text). Stops at the array's end, or at what is not one (`complete` then
/// stays false: the items before it were given).
pub fn array_items(text: &str) -> ArrayItems<'_> {
    let mut p = Parser { s: text.as_bytes(), at: 0, depth: 0, max_depth: MAX_DEPTH };
    p.ws();
    let open = p.s.get(p.at) == Some(&b'[');
    if open {
        p.at += 1;
        p.ws();
    }
    let empty = open && p.s.get(p.at) == Some(&b']');
    if empty {
        p.at += 1;
    }
    ArrayItems { p, done: !open || empty, complete: empty }
}

pub struct ArrayItems<'a> {
    p: Parser<'a>,
    done: bool,
    pub complete: bool,
}

impl Iterator for ArrayItems<'_> {
    type Item = Json;
    fn next(&mut self) -> Option<Json> {
        if self.done {
            return None;
        }
        self.p.depth = 1;
        let Some(v) = self.p.value() else {
            self.done = true;
            return None;
        };
        self.p.ws();
        match self.p.s.get(self.p.at) {
            Some(b',') => self.p.at += 1,
            Some(b']') => {
                self.p.at += 1;
                self.p.ws();
                self.done = true;
                self.complete = self.p.at == self.p.s.len();
            }
            _ => self.done = true,
        }
        Some(v)
    }
}

struct Parser<'a> {
    s: &'a [u8],
    at: usize,
    depth: u32,
    max_depth: u32,
}

impl Parser<'_> {
    fn value(&mut self) -> Option<Json> {
        if self.depth >= self.max_depth {
            return None;
        }
        self.depth += 1;
        let v = self.value_within();
        self.depth -= 1;
        v
    }

    fn ws(&mut self) {
        while self.at < self.s.len() && matches!(self.s[self.at], b' ' | b'\t' | b'\n' | b'\r') {
            self.at += 1;
        }
    }

    fn value_within(&mut self) -> Option<Json> {
        self.ws();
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
    quote_into(&mut out, s);
    out
}

/// `quote`, written at the end of `out`: what needs no escape is copied whole (a page's document is read through here,
/// megabytes of it).
pub fn quote_into(out: &mut String, s: &str) {
    out.push('"');
    let mut from = 0;
    for (i, b) in s.bytes().enumerate() {
        let escape = match b {
            b'"' => "\\\"",
            b'\\' => "\\\\",
            b'\n' => "\\n",
            b'\r' => "\\r",
            b'\t' => "\\t",
            0..0x20 => "",
            _ => continue,
        };
        out.push_str(&s[from..i]);
        from = i + 1;
        if escape.is_empty() {
            // (Below 0x20: no text is made for each, a page may write millions of them.)
            out.push_str(if b < 0x10 { "\\u000" } else { "\\u001" });
            out.push(char::from(b"0123456789abcdef"[usize::from(b & 0xF)]));
        } else {
            out.push_str(escape);
        }
    }
    out.push_str(&s[from..]);
    out.push('"');
}

/// A value written back as JSON text (numbers that are not finite as `null`, as JSON.stringify writes them).
pub fn stringify(v: &Json) -> String {
    let mut out = String::new();
    write(v, &mut out);
    out
}

fn write(v: &Json, out: &mut String) {
    match v {
        Json::Null => out.push_str("null"),
        Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Json::Number(n) if !n.is_finite() => out.push_str("null"),
        Json::Number(n) if n.fract() == 0.0 && n.abs() < 1e15 => out.push_str(&format!("{}", *n as i64)),
        Json::Number(n) => out.push_str(&format!("{n}")),
        Json::String(s) => out.push_str(&quote(s)),
        Json::Array(a) => {
            out.push('[');
            for (i, item) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write(item, out);
            }
            out.push(']');
        }
        Json::Object(m) => {
            out.push('{');
            for (i, (k, item)) in m.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&quote(k));
                out.push(':');
                write(item, out);
            }
            out.push('}');
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stringify_writes_back_what_parse_read() {
        for text in ["null", "true", "[1,2.5,-3]", "{\"a\":[{\"b\":\"x\\ny\"}],\"c\":false}", "\"\\u0001\"", "[]", "{}"] {
            let v = parse(text).unwrap();
            assert_eq!(parse(&stringify(&v)).unwrap(), v, "{text}");
        }
        assert_eq!(stringify(&parse("[1,2.5]").unwrap()), "[1,2.5]");
    }

    /// JSON nested deeper than the host takes is refused, not parsed until the stack runs out (a manifest of 8 KB nested
    /// 3 500 times overflowed it): the parser stops at its bound before it recurses further, so 100 000 levels cost no
    /// more stack than MAX_DEPTH. Run on a thread with a stack of its own (a debug build's frames are larger than a
    /// release build's), so that the test checks the bound, not the test runner's stack size.
    #[test]
    fn json_nested_too_deep_is_refused() {
        std::thread::Builder::new()
            .stack_size(16 << 20)
            .spawn(|| {
                let deep = |n: usize| format!("{}{}", "[".repeat(n), "]".repeat(n));
                assert!(parse(&deep(MAX_DEPTH as usize)).is_some());
                assert!(parse(&deep(MAX_DEPTH as usize + 1)).is_none());
                assert!(parse(&deep(100_000)).is_none());
                assert!(parse(&format!("{}1{}", "{\"a\":".repeat(100_000), "}".repeat(100_000))).is_none());
                assert!(parse_limited(&deep(4), 4).is_some());
                assert!(parse_limited(&deep(5), 4).is_none());
            })
            .unwrap()
            .join()
            .expect("the deep JSON checks");
    }

    /// The bound holds whatever the thread's stack: refusing 100 000 levels takes no more of it than MAX_DEPTH levels do,
    /// checked on a thread with a small stack (256 KB, a quarter of a debug build's 1 MB main thread) with a bound that
    /// fits it.
    #[test]
    fn deep_json_is_refused_before_the_stack_is_used_up() {
        std::thread::Builder::new()
            .stack_size(256 << 10)
            .spawn(|| {
                let deep = |n: usize| format!("{}{}", "[".repeat(n), "]".repeat(n));
                assert!(parse_limited(&deep(64), 64).is_some());
                assert!(parse_limited(&deep(1_000_000), 64).is_none());
            })
            .unwrap()
            .join()
            .expect("the deep JSON refused on a small stack");
    }

    #[test]
    fn reads_records() {
        let v = parse(r#"[{"o":"text","i":12,"t":-3,"x":"1,234 étés 😀"},{"o":"attr","i":4,"n":"class","v":null}]"#).unwrap();
        let a = v.array();
        assert_eq!(a[0].get("o").and_then(Json::str), Some("text"));
        assert_eq!(a[0].get("t").and_then(Json::int), Some(-3));
        assert_eq!(a[0].get("x").and_then(Json::str), Some("1,234 étés 😀"));
        assert!(a[1].get("v").unwrap().is_null());
        assert_eq!(quote("a\"b\n"), r#""a\"b\n""#);
        assert_eq!(quote("\\\"\r\té\u{1}\u{1f}frog \u{1f438}\\"), "\"\\\\\\\"\\r\\té\\u0001\\u001ffrog \u{1f438}\\\\\"");
        assert_eq!(quote(""), "\"\"");
        assert!(parse("[1,").is_none());
    }
}

#[cfg(test)]
mod array_items_tests {
    use super::*;

    #[test]
    fn the_items_come_one_at_a_time_and_a_broken_array_stops_them() {
        let items: Vec<Json> = array_items(r#" [ {"o":"insert","i":1}, 2, "x" ] "#).collect();
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].get("o").and_then(Json::str), Some("insert"));
        let mut all = array_items("[]");
        assert!(all.next().is_none() && all.complete);
        let mut broken = array_items(r#"[1, 2 3]"#);
        assert_eq!(broken.by_ref().count(), 2);
        assert!(!broken.complete);
        assert_eq!(array_items("{}").count(), 0);
    }
}
