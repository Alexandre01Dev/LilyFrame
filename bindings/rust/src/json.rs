//! JSON, as small as pages need it: what goes to a page and comes from it, from Rust's own values and to them.

use std::collections::{BTreeMap, HashMap};
use std::fmt::{self, Write as _};
use std::hash::{BuildHasher, Hash};

/// How deep lists and records may be in each other: a page's text may be hostile.
const DEEPEST: usize = 128;

/// A JSON value.
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// `null`: an absent value.
    Null,
    /// `true` or `false`.
    Bool(bool),
    /// A number without a point or an exponent, of 64 bits: Froglet's `Int`.
    Int(i64),
    /// Any other number.
    Float(f64),
    /// A text. The name of a value of a Froglet `enum` is one too.
    Text(String),
    /// A list.
    List(Vec<Value>),
    /// A record's fields, or a map's entries, in their order.
    Record(Vec<(String, Value)>),
}

impl Value {
    /// The value a JSON text holds; None when it is no JSON.
    pub fn parse(json: &str) -> Option<Value> {
        let mut parser = Parser { text: json, at: 0 };
        let value = parser.value(0)?;
        (parser.next_byte().is_none()).then_some(value)
    }

    /// The whole number it is.
    pub fn as_int(&self) -> Option<i64> {
        if let Value::Int(value) = self { Some(*value) } else { None }
    }

    /// The number it is, whole or not.
    pub fn as_float(&self) -> Option<f64> {
        match self {
            Value::Float(value) => Some(*value),
            Value::Int(value) => Some(*value as f64),
            _ => None,
        }
    }

    /// The truth value it is.
    pub fn as_bool(&self) -> Option<bool> {
        if let Value::Bool(value) = self { Some(*value) } else { None }
    }

    /// The text it is.
    pub fn as_text(&self) -> Option<&str> {
        if let Value::Text(value) = self { Some(value) } else { None }
    }

    /// The items of the list it is.
    pub fn items(&self) -> Option<&[Value]> {
        if let Value::List(items) = self { Some(items) } else { None }
    }

    /// The field `name` of the record it is.
    pub fn get(&self, name: &str) -> Option<&Value> {
        let Value::Record(fields) = self else { return None };
        fields.iter().rev().find(|(field, _)| field == name).map(|(_, value)| value)
    }

    /// Whether it is absent.
    pub fn is_null(&self) -> bool {
        *self == Value::Null
    }
}

/// Its JSON text.
impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.to_json())
    }
}

/// A text as JSON writes it, between quotes.
pub fn quote(text: &str) -> String {
    text.to_json()
}

struct Parser<'a> {
    text: &'a str,
    at: usize,
}

impl Parser<'_> {
    /// The next byte that is no space, not taken.
    fn next_byte(&mut self) -> Option<u8> {
        let rest = &self.text.as_bytes()[self.at..];
        self.at += rest.iter().take_while(|b| matches!(b, b' ' | b'\t' | b'\n' | b'\r')).count();
        self.text.as_bytes().get(self.at).copied()
    }

    fn take(&mut self, byte: u8) -> Option<()> {
        (self.next_byte()? == byte).then(|| self.at += 1)
    }

    fn word(&mut self, word: &str, value: Value) -> Option<Value> {
        self.text[self.at..].starts_with(word).then(|| self.at += word.len())?;
        Some(value)
    }

    fn value(&mut self, depth: usize) -> Option<Value> {
        if depth > DEEPEST {
            return None;
        }
        match self.next_byte()? {
            b'n' => self.word("null", Value::Null),
            b't' => self.word("true", Value::Bool(true)),
            b'f' => self.word("false", Value::Bool(false)),
            b'"' => self.string().map(Value::Text),
            b'[' => self.many(b']', |p| p.value(depth + 1)).map(Value::List),
            b'{' => {
                let field = |p: &mut Self| {
                    p.next_byte();
                    let name = p.string()?;
                    p.take(b':')?;
                    Some((name, p.value(depth + 1)?))
                };
                self.many(b'}', field).map(Value::Record)
            }
            _ => self.number(),
        }
    }

    /// What is between this opening byte and `end`, with commas.
    fn many<T>(&mut self, end: u8, mut one: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        self.at += 1;
        let mut all = Vec::new();
        if self.take(end).is_some() {
            return Some(all);
        }
        loop {
            all.push(one(self)?);
            if self.take(end).is_some() {
                return Some(all);
            }
            self.take(b',')?;
        }
    }

    fn number(&mut self) -> Option<Value> {
        let rest = &self.text[self.at..];
        let text = &rest[..rest.find(|c: char| !matches!(c, '0'..='9' | '-' | '+' | '.' | 'e' | 'E')).unwrap_or(rest.len())];
        // (Rust reads more than JSON allows: "+1", ".5", "1.", "01".)
        let digits = text.strip_prefix('-').unwrap_or(text).as_bytes();
        let ends_well = text.as_bytes().last()?.is_ascii_digit() && !text.contains(".e") && !text.contains(".E");
        if !digits.first()?.is_ascii_digit() || digits[0] == b'0' && digits.get(1).is_some_and(u8::is_ascii_digit) || !ends_well {
            return None;
        }
        self.at += text.len();
        text.parse().map(Value::Int).or_else(|_| text.parse().map(Value::Float)).ok()
    }

    fn string(&mut self) -> Option<String> {
        self.text[self.at..].starts_with('"').then(|| self.at += 1)?;
        let mut text = String::new();
        loop {
            let rest = &self.text[self.at..];
            let plain = rest.find(|c: char| c == '"' || c == '\\' || c < ' ')?;
            text.push_str(&rest[..plain]);
            self.at += plain + 1;
            match rest.as_bytes()[plain] {
                b'"' => return Some(text),
                b'\\' => text.push(self.escaped()?),
                _ => return None,
            }
        }
    }

    fn escaped(&mut self) -> Option<char> {
        let kind = *self.text.as_bytes().get(self.at)?;
        self.at += 1;
        Some(match kind {
            b'"' | b'\\' | b'/' => kind as char,
            b'b' => '\u{8}',
            b'f' => '\u{c}',
            b'n' => '\n',
            b'r' => '\r',
            b't' => '\t',
            b'u' => {
                let first = self.unit()?;
                if !(0xD800..0xDC00).contains(&first) {
                    // (Half a character alone, which JavaScript allows in its texts, has no place in Rust's.)
                    return Some(char::from_u32(first).unwrap_or(char::REPLACEMENT_CHARACTER));
                }
                let before = self.at;
                if self.text[self.at..].starts_with("\\u") {
                    self.at += 2;
                    let second = self.unit()?;
                    if (0xDC00..0xE000).contains(&second) {
                        return char::from_u32(0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00));
                    }
                    self.at = before;
                }
                char::REPLACEMENT_CHARACTER
            }
            _ => return None,
        })
    }

    fn unit(&mut self) -> Option<u32> {
        let digits = self.text.get(self.at..self.at + 4).filter(|d| d.bytes().all(|b| b.is_ascii_hexdigit()))?;
        self.at += 4;
        u32::from_str_radix(digits, 16).ok()
    }
}

/// A value a page can be given. [`record!`](crate::record) makes a structure one.
pub trait ToJson {
    /// Writes it at the end of a JSON text.
    fn write_json(&self, out: &mut String);

    /// Its JSON text.
    fn to_json(&self) -> String {
        let mut out = String::new();
        self.write_json(&mut out);
        out
    }
}

/// A value a page can give. [`record!`](crate::record) makes a structure one.
pub trait FromJson: Sized {
    /// The value, when that JSON is one of this type.
    fn from_json(value: &Value) -> Option<Self>;
}

macro_rules! whole_numbers {
    ($($kind:ty)*) => {$(
        impl ToJson for $kind {
            fn write_json(&self, out: &mut String) {
                let _ = write!(out, "{self}");
            }
        }

        impl FromJson for $kind {
            fn from_json(value: &Value) -> Option<$kind> {
                value.as_int()?.try_into().ok()
            }
        }
    )*};
}

whole_numbers!(i8 i16 i32 i64 isize u8 u16 u32 u64 usize);

impl ToJson for f64 {
    fn write_json(&self, out: &mut String) {
        // (Infinity and what is no number have no JSON.)
        let _ = if self.is_finite() { write!(out, "{self:?}") } else { write!(out, "null") };
    }
}

impl FromJson for f64 {
    fn from_json(value: &Value) -> Option<f64> {
        value.as_float()
    }
}

impl ToJson for f32 {
    fn write_json(&self, out: &mut String) {
        f64::from(*self).write_json(out);
    }
}

impl FromJson for f32 {
    fn from_json(value: &Value) -> Option<f32> {
        value.as_float().map(|value| value as f32)
    }
}

impl ToJson for bool {
    fn write_json(&self, out: &mut String) {
        let _ = write!(out, "{self}");
    }
}

/// Any answer, let go: `page.call::<()>("save", ())`.
impl FromJson for () {
    fn from_json(_: &Value) -> Option<()> {
        Some(())
    }
}

impl FromJson for bool {
    fn from_json(value: &Value) -> Option<bool> {
        value.as_bool()
    }
}

impl ToJson for str {
    fn write_json(&self, out: &mut String) {
        out.push('"');
        for c in self.chars() {
            match c {
                '"' | '\\' => out.extend(['\\', c]),
                c if c < ' ' => drop(write!(out, "\\u{:04x}", c as u32)),
                c => out.push(c),
            }
        }
        out.push('"');
    }
}

impl ToJson for String {
    fn write_json(&self, out: &mut String) {
        self.as_str().write_json(out);
    }
}

impl FromJson for String {
    fn from_json(value: &Value) -> Option<String> {
        value.as_text().map(str::to_owned)
    }
}

impl<T: ToJson + ?Sized> ToJson for &T {
    fn write_json(&self, out: &mut String) {
        (**self).write_json(out);
    }
}

impl<T: ToJson> ToJson for Option<T> {
    fn write_json(&self, out: &mut String) {
        match self {
            Some(value) => value.write_json(out),
            None => out.push_str("null"),
        }
    }
}

impl<T: FromJson> FromJson for Option<T> {
    fn from_json(value: &Value) -> Option<Option<T>> {
        if value.is_null() { Some(None) } else { T::from_json(value).map(Some) }
    }
}

impl<T: ToJson> ToJson for [T] {
    fn write_json(&self, out: &mut String) {
        write_many(out, "[]", self.iter(), |out, item| item.write_json(out));
    }
}

impl<T: ToJson, const N: usize> ToJson for [T; N] {
    fn write_json(&self, out: &mut String) {
        self.as_slice().write_json(out);
    }
}

impl<T: ToJson> ToJson for Vec<T> {
    fn write_json(&self, out: &mut String) {
        self.as_slice().write_json(out);
    }
}

impl<T: FromJson> FromJson for Vec<T> {
    fn from_json(value: &Value) -> Option<Vec<T>> {
        value.items()?.iter().map(T::from_json).collect()
    }
}

impl<K: AsRef<str>, T: ToJson, S> ToJson for HashMap<K, T, S> {
    fn write_json(&self, out: &mut String) {
        write_many(out, "{}", self.iter(), write_field);
    }
}

impl<K: From<String> + Eq + Hash, T: FromJson, S: BuildHasher + Default> FromJson for HashMap<K, T, S> {
    fn from_json(value: &Value) -> Option<Self> {
        entries(value)
    }
}

impl<K: AsRef<str>, T: ToJson> ToJson for BTreeMap<K, T> {
    fn write_json(&self, out: &mut String) {
        write_many(out, "{}", self.iter(), write_field);
    }
}

impl<K: From<String> + Ord, T: FromJson> FromJson for BTreeMap<K, T> {
    fn from_json(value: &Value) -> Option<Self> {
        entries(value)
    }
}

impl ToJson for Value {
    fn write_json(&self, out: &mut String) {
        match self {
            Value::Null => out.push_str("null"),
            Value::Bool(value) => value.write_json(out),
            Value::Int(value) => value.write_json(out),
            Value::Float(value) => value.write_json(out),
            Value::Text(value) => value.write_json(out),
            Value::List(items) => items.write_json(out),
            Value::Record(fields) => write_many(out, "{}", fields.iter().map(|(name, value)| (name, value)), write_field),
        }
    }
}

impl FromJson for Value {
    fn from_json(value: &Value) -> Option<Value> {
        Some(value.clone())
    }
}

fn entries<K: From<String>, T: FromJson, M: FromIterator<(K, T)>>(value: &Value) -> Option<M> {
    let Value::Record(fields) = value else { return None };
    fields.iter().map(|(name, value)| Some((name.clone().into(), T::from_json(value)?))).collect()
}

fn write_field<K: AsRef<str>, T: ToJson + ?Sized>(out: &mut String, (name, value): (&K, &T)) {
    name.as_ref().write_json(out);
    out.push(':');
    value.write_json(out);
}

/// Items with commas, between the two `ends`.
fn write_many<T>(out: &mut String, ends: &str, items: impl Iterator<Item = T>, mut write: impl FnMut(&mut String, T)) {
    out.push_str(&ends[..1]);
    for (i, item) in items.enumerate() {
        if i > 0 {
            out.push(',');
        }
        write(out, item);
    }
    out.push_str(&ends[1..]);
}

/// For [`record!`](crate::record): the name of a field, whose Rust name may be a keyword (`r#type`).
#[doc(hidden)]
pub fn field(name: &'static str) -> &'static str {
    name.strip_prefix("r#").unwrap_or(name)
}

/// For [`record!`](crate::record).
#[doc(hidden)]
pub fn write_record(out: &mut String, fields: &[(&'static str, &dyn ToJson)]) {
    write_many(out, "{}", fields.iter().map(|(name, value)| (name, *value)), write_field);
}

/// Writes a structure, or an enumeration of names, as is, and what a page needs of it: [`ToJson`] and [`FromJson`].
///
/// ```
/// use lilyframe_embed::record;
///
/// record! {
///     #[derive(Debug, Clone)]
///     pub struct Item { pub name: String, pub count: i64, pub rank: Rank }
/// }
///
/// record! {
///     #[derive(Debug, Clone, Copy, PartialEq)]
///     pub enum Rank { Common = "common", Rare = "rare", Epic = "epic" }
/// }
/// ```
#[macro_export]
macro_rules! record {
    ($(#[$about:meta])* $see:vis struct $name:ident {
        $($(#[$field_about:meta])* $field_see:vis $field:ident: $kind:ty),+ $(,)?
    }) => {
        $(#[$about])*
        $see struct $name { $($(#[$field_about])* $field_see $field: $kind),+ }

        impl $crate::json::ToJson for $name {
            fn write_json(&self, out: &mut String) {
                $crate::json::write_record(out, &[$(($crate::json::field(stringify!($field)), &self.$field)),+]);
            }
        }

        impl $crate::json::FromJson for $name {
            fn from_json(value: &$crate::json::Value) -> Option<$name> {
                let field = |name| value.get($crate::json::field(name)).unwrap_or(&$crate::json::Value::Null);
                Some($name { $($field: $crate::json::FromJson::from_json(field(stringify!($field)))?),+ })
            }
        }
    };
    ($(#[$about:meta])* $see:vis enum $name:ident {
        $($(#[$variant_about:meta])* $variant:ident = $text:literal),+ $(,)?
    }) => {
        $(#[$about])*
        $see enum $name { $($(#[$variant_about])* $variant),+ }

        impl $crate::json::ToJson for $name {
            fn write_json(&self, out: &mut String) {
                $crate::json::ToJson::write_json(match self { $($name::$variant => $text),+ }, out);
            }
        }

        impl $crate::json::FromJson for $name {
            fn from_json(value: &$crate::json::Value) -> Option<$name> {
                match value.as_text()? { $($text => Some($name::$variant),)+ _ => None }
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_read_is_written() {
        for json in [
            r#"null"#,
            r#"[1,-2,9223372036854775807,0.5,1e300,true,"a \"quote\"\\"]"#,
            r#"{"name":"Zoé","bag":[{"count":1},{}],"none":null,"":[]}"#,
        ] {
            assert_eq!(Value::parse(json).unwrap().to_string(), json);
        }
        assert_eq!(Value::parse(" [ 1 , {\"a\" : 2} ]\n").unwrap().to_string(), r#"[1,{"a":2}]"#);
        assert_eq!(Value::parse(r#""\ud83c\udf38 \n\/\ud800x""#).unwrap().as_text(), Some("\u{1F338} \n/\u{FFFD}x"));
        assert_eq!(quote("tab\t"), r#""tab\u0009""#);
        assert_eq!(Value::parse("9223372036854775808"), Some(Value::Float(9223372036854775808.0)));
    }

    #[test]
    fn what_is_no_json_is_refused() {
        let deep = "[".repeat(100_000);
        let wrong = [
            "",
            "nul",
            "[1",
            "[1,]",
            "{\"a\"}",
            "{a:1}",
            "01",
            "+1",
            ".5",
            "1.",
            "-",
            "1e",
            "\"a",
            "\"\\x\"",
            "\"\n\"",
            "1 2",
            "\"\\u12",
            "\"\\ud800\\u\"",
            "é",
            &deep,
        ];
        for json in wrong {
            assert_eq!(Value::parse(json), None, "{}", &json[..json.len().min(20)]);
        }
    }

    record! {
        #[derive(Debug, PartialEq)]
        struct Item { name: String, r#type: Rank, notes: Option<Vec<f64>>, tags: BTreeMap<String, bool> }
    }

    record! {
        #[derive(Debug, PartialEq)]
        enum Rank { Common = "common", Epic = "epic" }
    }

    #[test]
    fn a_structure_goes_and_comes_back() {
        let tags = BTreeMap::from([("sharp".to_owned(), true)]);
        let item = Item { name: "Sword".into(), r#type: Rank::Epic, notes: Some(vec![1.0, 0.5]), tags };
        let json = item.to_json();
        assert_eq!(json, r#"{"name":"Sword","type":"epic","notes":[1.0,0.5],"tags":{"sharp":true}}"#);
        assert_eq!(Item::from_json(&Value::parse(&json).unwrap()), Some(item));
        let read = |json| Item::from_json(&Value::parse(json).unwrap());
        assert_eq!(read(r#"{"name":"Bow","type":"common","tags":{}}"#).unwrap().notes, None);
        assert_eq!(read(r#"{"name":"Bow","type":"gold","tags":{}}"#), None);
        assert_eq!(read("[]"), None);
        assert_eq!(u8::from_json(&Value::Int(256)), None);
    }
}
