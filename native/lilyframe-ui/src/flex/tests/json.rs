//! A small JSON reader for the shared layout fixtures. Test-only: the crate keeps no dependencies, and the
//! fixtures are trusted files of this repository. It panics on anything malformed.

#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Json>),
    /// Members in file order.
    Object(Vec<(String, Json)>),
}

impl Json {
    pub fn parse(text: &str) -> Json {
        let mut parser = Parser {
            bytes: text.as_bytes(),
            at: 0,
        };
        let value = parser.value();
        parser.skip_whitespace();
        assert_eq!(
            parser.at,
            parser.bytes.len(),
            "trailing characters after the JSON value"
        );
        value
    }

    pub fn members(&self) -> &[(String, Json)] {
        match self {
            Json::Object(members) => members,
            other => panic!("expected an object, found {other:?}"),
        }
    }

    pub fn get(&self, name: &str) -> Option<&Json> {
        self.members()
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value)
    }

    pub fn items(&self) -> &[Json] {
        match self {
            Json::Array(items) => items,
            other => panic!("expected an array, found {other:?}"),
        }
    }

    pub fn text(&self) -> &str {
        match self {
            Json::String(text) => text,
            other => panic!("expected a string, found {other:?}"),
        }
    }

    pub fn number(&self) -> f64 {
        match self {
            Json::Number(number) => *number,
            other => panic!("expected a number, found {other:?}"),
        }
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Parser<'_> {
    fn skip_whitespace(&mut self) {
        while self.at < self.bytes.len()
            && matches!(self.bytes[self.at], b' ' | b'\t' | b'\n' | b'\r')
        {
            self.at += 1;
        }
    }

    fn peek(&self) -> u8 {
        *self.bytes.get(self.at).expect("unexpected end of JSON")
    }

    fn expect(&mut self, byte: u8) {
        assert_eq!(
            self.peek(),
            byte,
            "expected '{}' at byte {}",
            byte as char,
            self.at
        );
        self.at += 1;
    }

    fn value(&mut self) -> Json {
        self.skip_whitespace();
        match self.peek() {
            b'{' => self.object(),
            b'[' => self.array(),
            b'"' => Json::String(self.string()),
            b't' => self.literal("true", Json::Bool(true)),
            b'f' => self.literal("false", Json::Bool(false)),
            b'n' => self.literal("null", Json::Null),
            _ => self.number(),
        }
    }

    fn literal(&mut self, word: &str, value: Json) -> Json {
        assert!(
            self.bytes[self.at..].starts_with(word.as_bytes()),
            "expected {word} at byte {}",
            self.at
        );
        self.at += word.len();
        value
    }

    fn object(&mut self) -> Json {
        self.expect(b'{');
        let mut members = Vec::new();
        self.skip_whitespace();
        if self.peek() == b'}' {
            self.at += 1;
            return Json::Object(members);
        }
        loop {
            self.skip_whitespace();
            let key = self.string();
            self.skip_whitespace();
            self.expect(b':');
            let value = self.value();
            assert!(
                members.iter().all(|(existing, _)| existing != &key),
                "duplicate key {key}"
            );
            members.push((key, value));
            self.skip_whitespace();
            match self.peek() {
                b',' => self.at += 1,
                b'}' => {
                    self.at += 1;
                    return Json::Object(members);
                }
                other => panic!(
                    "expected ',' or '}}' at byte {}, found '{}'",
                    self.at, other as char
                ),
            }
        }
    }

    fn array(&mut self) -> Json {
        self.expect(b'[');
        let mut items = Vec::new();
        self.skip_whitespace();
        if self.peek() == b']' {
            self.at += 1;
            return Json::Array(items);
        }
        loop {
            items.push(self.value());
            self.skip_whitespace();
            match self.peek() {
                b',' => self.at += 1,
                b']' => {
                    self.at += 1;
                    return Json::Array(items);
                }
                other => panic!(
                    "expected ',' or ']' at byte {}, found '{}'",
                    self.at, other as char
                ),
            }
        }
    }

    fn string(&mut self) -> String {
        self.expect(b'"');
        let mut text = String::new();
        loop {
            let start = self.at;
            while !matches!(self.peek(), b'"' | b'\\') {
                assert!(
                    self.peek() >= 0x20,
                    "control character in a JSON string at byte {}",
                    self.at
                );
                self.at += 1;
            }
            text.push_str(
                std::str::from_utf8(&self.bytes[start..self.at]).expect("UTF-8 JSON string"),
            );
            if self.peek() == b'"' {
                self.at += 1;
                return text;
            }
            self.at += 1;
            let escaped = self.peek();
            self.at += 1;
            match escaped {
                b'"' => text.push('"'),
                b'\\' => text.push('\\'),
                b'/' => text.push('/'),
                b'b' => text.push('\u{8}'),
                b'f' => text.push('\u{c}'),
                b'n' => text.push('\n'),
                b'r' => text.push('\r'),
                b't' => text.push('\t'),
                b'u' => {
                    let digits =
                        std::str::from_utf8(&self.bytes[self.at..self.at + 4]).expect("hex digits");
                    let code = u32::from_str_radix(digits, 16).expect("\\u escape");
                    text.push(
                        char::from_u32(code)
                            .expect("a scalar value (surrogate pairs are not needed here)"),
                    );
                    self.at += 4;
                }
                other => panic!("unknown escape \\{}", other as char),
            }
        }
    }

    fn number(&mut self) -> Json {
        let start = self.at;
        while self.at < self.bytes.len()
            && matches!(
                self.bytes[self.at],
                b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9'
            )
        {
            self.at += 1;
        }
        let text = std::str::from_utf8(&self.bytes[start..self.at]).expect("ASCII number");
        Json::Number(
            text.parse()
                .unwrap_or_else(|_| panic!("invalid JSON number '{text}' at byte {start}")),
        )
    }
}

#[test]
fn parses_the_value_kinds_and_escapes() {
    let value =
        Json::parse(r#" { "a": [1, -2.5e1, true, false, null], "b": "x\"\\\/\né" , "c": {} } "#);
    assert_eq!(
        value.get("a"),
        Some(&Json::Array(vec![
            Json::Number(1.0),
            Json::Number(-25.0),
            Json::Bool(true),
            Json::Bool(false),
            Json::Null
        ]))
    );
    assert_eq!(value.get("b").map(Json::text), Some("x\"\\/\n\u{e9}"));
    assert_eq!(value.get("c"), Some(&Json::Object(Vec::new())));
}

#[test]
#[should_panic(expected = "duplicate key")]
fn refuses_duplicate_keys() {
    Json::parse(r#"{ "a": 1, "a": 2 }"#);
}
