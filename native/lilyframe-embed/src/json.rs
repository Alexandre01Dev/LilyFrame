//! JSON as it crosses the interface: checked and cut in pieces, its numbers left as they are written (an Int of Froglet's has
//! 64 bits, more than a double holds). What is not JSON is None, whoever sent it.

/// How deep arrays and objects may nest.
const DEPTH: u32 = 128;

struct Scan<'a> {
    s: &'a [u8],
    at: usize,
}

impl Scan<'_> {
    fn space(&mut self) {
        while matches!(self.s.get(self.at), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
    }

    fn eat(&mut self, byte: u8) -> bool {
        let there = self.s.get(self.at) == Some(&byte);
        self.at += usize::from(there);
        there
    }

    fn digits(&mut self) -> Option<()> {
        let from = self.at;
        while matches!(self.s.get(self.at), Some(b'0'..=b'9')) {
            self.at += 1;
        }
        (self.at > from).then_some(())
    }

    fn number(&mut self) -> Option<()> {
        self.eat(b'-');
        if !self.eat(b'0') {
            self.digits()?;
        }
        if self.eat(b'.') {
            self.digits()?;
        }
        if self.eat(b'e') || self.eat(b'E') {
            let _ = self.eat(b'+') || self.eat(b'-');
            self.digits()?;
        }
        Some(())
    }

    fn string(&mut self) -> Option<()> {
        if !self.eat(b'"') {
            return None;
        }
        loop {
            match *self.s.get(self.at)? {
                b'"' => {
                    self.at += 1;
                    return Some(());
                }
                b'\\' => {
                    let hex = |at: usize| self.s.get(at..at + 4).is_some_and(|h| h.iter().all(u8::is_ascii_hexdigit));
                    match *self.s.get(self.at + 1)? {
                        b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't' => self.at += 2,
                        b'u' if hex(self.at + 2) => self.at += 6,
                        _ => return None,
                    }
                }
                0..0x20 => return None,
                _ => self.at += 1,
            }
        }
    }

    /// One value, the space around its parts left out of `out` when there is one.
    fn value(&mut self, depth: u32, out: &mut Option<&mut String>) -> Option<()> {
        let from = self.at;
        match *self.s.get(self.at)? {
            open @ (b'{' | b'[') => {
                let close = if open == b'{' { b'}' } else { b']' };
                let put = |out: &mut Option<&mut String>, b: u8| {
                    if let Some(out) = out {
                        out.push(char::from(b));
                    }
                };
                if depth == 0 {
                    return None;
                }
                self.at += 1;
                put(out, open);
                self.space();
                if !self.eat(close) {
                    loop {
                        self.space();
                        if open == b'{' {
                            let name = self.at;
                            self.string()?;
                            self.copy(name, out);
                            self.space();
                            if !self.eat(b':') {
                                return None;
                            }
                            put(out, b':');
                            self.space();
                        }
                        self.value(depth - 1, out)?;
                        self.space();
                        if self.eat(close) {
                            break;
                        }
                        if !self.eat(b',') {
                            return None;
                        }
                        put(out, b',');
                    }
                }
                put(out, close);
                return Some(());
            }
            b'"' => self.string()?,
            b'-' | b'0'..=b'9' => self.number()?,
            _ => {
                let word = [&b"null"[..], b"true", b"false"].into_iter().find(|w| self.s[self.at..].starts_with(w))?;
                self.at += word.len();
            }
        }
        self.copy(from, out);
        Some(())
    }

    fn copy(&self, from: usize, out: &mut Option<&mut String>) {
        if let Some(out) = out {
            // (Cut at ASCII bytes of a text that is UTF-8.)
            out.push_str(std::str::from_utf8(&self.s[from..self.at]).unwrap_or_default());
        }
    }
}

/// The value `text` holds, without the space between its parts: two texts of one value written alike are the same.
pub fn compact(text: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut s = Scan { s: text.as_bytes(), at: 0 };
    s.space();
    s.value(DEPTH, &mut Some(&mut out))?;
    s.space();
    (s.at == s.s.len()).then_some(out)
}

/// Whether `text` is JSON: nothing is kept of it, however long it is.
pub fn is(text: &str) -> bool {
    let mut s = Scan { s: text.as_bytes(), at: 0 };
    s.space();
    let one = s.value(DEPTH, &mut None).is_some();
    s.space();
    one && s.at == s.s.len()
}

/// The first item of an array, whatever comes after it.
pub fn first(text: &str) -> Option<&str> {
    let mut s = Scan { s: text.as_bytes(), at: 0 };
    s.space();
    if !s.eat(b'[') {
        return None;
    }
    s.space();
    let from = s.at;
    s.value(DEPTH, &mut None)?;
    text.get(from..s.at)
}

/// The members of an object, or the items of an array (their names empty), each as it is written. None: they are more than `most`.
fn parts(text: &str, open: u8, most: usize) -> Option<Vec<(String, &str)>> {
    let close = if open == b'{' { b'}' } else { b']' };
    let mut s = Scan { s: text.as_bytes(), at: 0 };
    let mut found = Vec::new();
    s.space();
    if !s.eat(open) {
        return None;
    }
    s.space();
    if !s.eat(close) {
        loop {
            s.space();
            let mut name = String::new();
            if open == b'{' {
                let from = s.at;
                s.string()?;
                name = string(&text[from..s.at])?;
                s.space();
                if !s.eat(b':') {
                    return None;
                }
                s.space();
            }
            let from = s.at;
            s.value(DEPTH, &mut None).filter(|()| found.len() < most)?;
            found.push((name, &text[from..s.at]));
            s.space();
            if s.eat(close) {
                break;
            }
            if !s.eat(b',') {
                return None;
            }
        }
    }
    s.space();
    (s.at == s.s.len()).then_some(found)
}

pub fn items(text: &str) -> Option<Vec<&str>> {
    few(text, usize::MAX)
}

/// The items of an array that has `most` at most: of one with millions, nothing is kept.
pub fn few(text: &str, most: usize) -> Option<Vec<&str>> {
    Some(parts(text, b'[', most)?.into_iter().map(|(_, v)| v).collect())
}

pub fn members(text: &str) -> Option<Vec<(String, &str)>> {
    parts(text, b'{', usize::MAX)
}

/// The text a JSON string says.
pub fn string(text: &str) -> Option<String> {
    match lilyframe_host::json::parse_limited(text, 1)? {
        lilyframe_host::json::Json::String(s) => Some(s),
        _ => None,
    }
}

pub use lilyframe_host::json::quote;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_is_kept_as_written_without_its_space() {
        let same = |t: &str| assert_eq!(compact(t).as_deref(), Some(t));
        for t in ["0", "-1.5e+3", "9223372036854775807", "\"a \\u00e9 \\\" é\"", "null", "[]", "{}", "[1,[2],{\"a\":true}]"] {
            same(t);
        }
        assert_eq!(compact(" { \"a b\" : [ 1 , 2 ] ,\n\"c\":\t{ } } ").as_deref(), Some("{\"a b\":[1,2],\"c\":{}}"));
        for t in [
            "",
            " ",
            "01",
            "1.",
            ".5",
            "+1",
            "1e",
            "nul",
            "\"",
            "\"\\x\"",
            "\"\\u12g4\"",
            "\"\n\"",
            "[1,]",
            "[,1]",
            "{\"a\"}",
            "{a:1}",
            "{\"a\":1,}",
            "1 2",
            "[1",
            "NaN",
            "'a'",
        ] {
            assert_eq!((compact(t), is(t)), (None, false), "{t}");
        }
        assert!(is(" { \"a\" : [ 1 , 2 ] } ") && is("\"a\\u00e9\""));
    }

    #[test]
    fn it_is_cut_in_pieces() {
        assert_eq!(items(" [ 1, \"a,b\" , [2,3] ] "), Some(vec!["1", "\"a,b\"", "[2,3]"]));
        assert_eq!(items("[]"), Some(vec![]));
        assert_eq!(items("{}"), None);
        assert_eq!((few("[1,[2,3]]", 2), few("[1,2,3]", 2)), (Some(vec!["1", "[2,3]"]), None));
        assert_eq!((first(" [ \"a,b\" , 2"), first("[12,"), first("[]"), first("12")), (Some("\"a,b\""), Some("12"), None, None));
        let found = members("{\"a\\n\": 1, \"b\": {\"c\": 2}}").expect("an object");
        assert_eq!(found, vec![("a\n".to_owned(), "1"), ("b".to_owned(), "{\"c\": 2}")]);
        assert_eq!(string("\"\\u00e9\\ud83d\\ude00\""), Some("é😀".to_owned()));
    }

    #[test]
    fn depth_is_bounded() {
        let deep = |n: usize| format!("{}{}", "[".repeat(n), "]".repeat(n));
        assert!(compact(&deep(128)).is_some());
        assert!(compact(&deep(129)).is_none());
        assert!(compact(&deep(2_000_000)).is_none());
    }
}
