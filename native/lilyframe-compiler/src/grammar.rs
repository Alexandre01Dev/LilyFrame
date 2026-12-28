//! What each property takes, by its own grammar (`grammar.txt`, in CSS's value definition syntax: CSS Values 4 §2), as
//! Chromium 159 has them: every property Edge knows, checked against its answers for 275,000 values. A declaration
//! whose value is none of its property's is dropped for the one before it; a value a `var()` gives, invalid at
//! computed-value time.
//!
//! A value is cut in tokens, functions and brackets in them (`Token`), and matched with the property's syntax, read when
//! the property is first asked for (`Syntax`). The matcher follows every way at once (the places a part may end at), so
//! that no value takes more than its length times its grammar's.

use std::collections::HashMap;
use std::sync::OnceLock;

/// Whether `property` takes `value`, both in lower case and nothing to substitute in it; None for a property that is not
/// in the table.
pub fn takes(property: &str, value: &str) -> Option<bool> {
    let syntax = syntax_of(property)?;
    let value = value.trim();
    // (One word: nearly all values are a keyword or a number.)
    if value.len() < 24 && value.bytes().all(|b| b.is_ascii_lowercase() || b == b'-') && crate::validity::WIDE_KEYWORDS.contains(&value) {
        return Some(true);
    }
    // (Pictures written in the page: their text is not read.)
    let Some(tokens) = tokens(value) else { return Some(false) };
    Some(!tokens.is_empty() && matches_all(syntax, &tokens))
}

/// `takes`, or what the property's name with a prefix takes: what a page writes with it is read as the property's own
/// (`old_names`).
pub(crate) fn keeps(property: &str, value: &str) -> Option<bool> {
    // (The browser's own rules have values no page writes.)
    Some(takes(property, value)? || WIDER_ONCE.contains(&property) && takes(&format!("-webkit-{property}"), value) == Some(true) || value.contains("-internal-"))
}

/// The properties whose prefixed name takes more than their own.
pub(crate) const WIDER_ONCE: [&str; 6] = ["mask", "mask-clip", "mask-composite", "mask-origin", "background-clip", "background-origin"];

/// `value`, once its calculations are done, brought into what its property takes (CSS Values 4 §10.12): the nearest
/// integer where one is asked, zero for what is not to be negative, one where that is the least. None when it is in it as
/// it is, or when that is not what is wrong with it.
pub(crate) fn into_range(property: &str, value: &str) -> Option<String> {
    if takes(property, value) != Some(false) {
        return None;
    }
    // (A whole number first: `z-index: calc(-1.6)` is -2, not 0.)
    let ways: [fn(f64) -> f64; 5] = [|n| (n + 0.5).floor(), |n| n.max(0.0), |n| (n + 0.5).floor().max(0.0), |n| n.max(1.0), |n| (n + 0.5).floor().max(1.0)];
    ways.into_iter().map(|way| each_number(value, way)).find(|value| takes(property, value) == Some(true))
}

/// `value` with each of its numbers changed, but in a name or a string.
fn each_number(value: &str, change: fn(f64) -> f64) -> String {
    let b = value.as_bytes();
    let (mut out, mut i) = (String::with_capacity(value.len()), 0);
    while i < b.len() {
        let start = i;
        if matches!(b[i], b'"' | b'\'') {
            i = (crate::css_parser::string_end(value, i) + 1).min(b.len());
        } else if let Some(end) = crate::validity::scan_number(b, i, true) {
            i = end;
            match crate::number::parse_double(&value[start..end]) {
                Some(n) if change(n) != n => out.push_str(&crate::values::format(change(n))),
                _ => out.push_str(&value[start..end]),
            }
            continue;
        } else if name_end(b, i) > i {
            i = name_end(b, i);
        } else {
            i += value[i..].chars().next().map_or(1, char::len_utf8);
        }
        out.push_str(&value[start..i]);
    }
    out
}

// ---- The table. ----

type Lines = HashMap<&'static str, (&'static str, OnceLock<Syntax>)>;

/// The syntaxes by name, the properties' and those they share (`<name>`), each read when first asked for.
fn lines() -> &'static Lines {
    static LINES: OnceLock<Lines> = OnceLock::new();
    LINES.get_or_init(|| {
        let mut lines = HashMap::new();
        for line in include_str!("grammar.txt").lines() {
            if let Some((names, syntax)) = line.split_once(" = ") {
                for name in names.split_whitespace() {
                    lines.insert(name, (syntax.trim(), OnceLock::new()));
                }
            }
        }
        lines
    })
}

fn syntax_of(name: &str) -> Option<&'static Syntax> {
    let (text, read) = lines().get(name)?;
    Some(read.get_or_init(|| Parser { text, at: 0 }.alternatives()))
}

#[derive(Debug)]
enum Syntax {
    Word(&'static str),
    /// A type: `<length>`, or another line of the table.
    Type(Type),
    Named(&'static str),
    Comma,
    Slash,
    /// `name( … )`.
    Function(&'static str, Box<Syntax>),
    /// `'[' … ']'`: a grid's names of lines.
    Brackets(Box<Syntax>),
    /// One after the other.
    Sequence(Vec<Syntax>),
    /// `&&`: all, in any order.
    All(Vec<Syntax>),
    /// `||`: one or more, in any order.
    Some(Vec<Syntax>),
    /// `|`.
    One(Vec<Syntax>),
    /// At least and at most so many times, with commas between or not.
    Times(Box<Syntax>, usize, usize, bool),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Type {
    /// A quantity: what it is of, its least and its greatest value.
    Quantity(Of, f64, f64),
    Color,
    Image,
    Url,
    Text,
    /// A string of four characters: a font's.
    Tag,
    /// A length with its unit, no calculation.
    Written,
    /// A name of the page's; not one of these words.
    Name(&'static str),
    Dashed,
    /// Whatever is there, to the end.
    Anything,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Of {
    Number,
    Integer,
    Length,
    Percentage,
    /// A length, a percentage or their sum.
    Both,
    Angle,
    Time,
    Resolution,
    Flex,
}

/// Reads the value definition syntax.
struct Parser {
    text: &'static str,
    at: usize,
}

impl Parser {
    fn rest(&mut self) -> &'static str {
        let rest = &self.text[self.at..];
        let trimmed = rest.trim_start();
        self.at += rest.len() - trimmed.len();
        trimmed
    }

    fn skip(&mut self, sign: &str) -> bool {
        let there = self.rest().starts_with(sign);
        self.at += if there { sign.len() } else { 0 };
        there
    }

    fn list(&mut self, part: fn(&mut Parser) -> Syntax, sign: &str, not: &str, of: fn(Vec<Syntax>) -> Syntax) -> Syntax {
        let mut parts = vec![part(self)];
        while (not.is_empty() || !self.rest().starts_with(not)) && self.skip(sign) {
            parts.push(part(self));
        }
        if parts.len() == 1 { parts.remove(0) } else { of(parts) }
    }

    fn alternatives(&mut self) -> Syntax {
        self.list(Parser::some, "|", "||", Syntax::One)
    }

    fn some(&mut self) -> Syntax {
        self.list(Parser::all, "||", "", Syntax::Some)
    }

    fn all(&mut self) -> Syntax {
        self.list(Parser::sequence, "&&", "", Syntax::All)
    }

    fn sequence(&mut self) -> Syntax {
        let mut parts = Vec::new();
        loop {
            let rest = self.rest();
            if rest.is_empty() || rest.starts_with(['|', ']', ')']) || rest.starts_with("&&") || rest.starts_with("']'") {
                break;
            }
            parts.push(self.repeated());
        }
        if parts.len() == 1 { parts.remove(0) } else { Syntax::Sequence(parts) }
    }

    fn repeated(&mut self) -> Syntax {
        let mut one = self.one();
        loop {
            const ANY: usize = usize::MAX;
            let (least, most, commas) = match self.text.as_bytes().get(self.at) {
                Some(b'?') => (0, 1, false),
                Some(b'*') => (0, ANY, false),
                Some(b'+') => (1, ANY, false),
                Some(b'#') => (1, ANY, true),
                Some(b'{') => (0, 0, false),
                _ => return one,
            };
            if most > 0 {
                self.at += 1;
            }
            let counted = self.text[self.at..].strip_prefix('{').and_then(|rest| rest.split_once('}'));
            let (least, most) = match counted.filter(|_| most == 0 || commas) {
                Some((counts, _)) => {
                    self.at += counts.len() + 2;
                    let number = |n: &str| n.trim().parse().unwrap_or(ANY);
                    counts.split_once(',').map_or_else(|| (number(counts), number(counts)), |(least, most)| (number(least), number(most)))
                }
                None => (least, most),
            };
            one = Syntax::Times(Box::new(one), least, most, commas);
        }
    }

    fn one(&mut self) -> Syntax {
        let rest = self.rest();
        if self.skip("[") {
            let inside = self.alternatives();
            self.skip("]");
            return inside;
        }
        if self.skip("'['") {
            let inside = self.alternatives();
            self.skip("']'");
            return Syntax::Brackets(Box::new(inside));
        }
        if self.skip(",") {
            return Syntax::Comma;
        }
        if self.skip("/") {
            return Syntax::Slash;
        }
        if let Some(name) = rest.strip_prefix('<').and_then(|r| r.split_once('>')).map(|(name, _)| name) {
            self.at += name.len() + 2;
            return type_named(name).map_or(Syntax::Named(name), Syntax::Type);
        }
        let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-')).unwrap_or(rest.len()).max(1);
        self.at += end;
        if &rest[..end] == "0" {
            return Syntax::Type(Type::Quantity(Of::Number, 0.0, 0.0));
        }
        if self.text.as_bytes().get(self.at) == Some(&b'(') {
            self.at += 1;
            let inside = self.alternatives();
            self.skip(")");
            return Syntax::Function(&rest[..end], Box::new(inside));
        }
        Syntax::Word(&rest[..end])
    }
}

/// `length`, `length+` (not negative), `integer1` (from one), `integer-1` (to less one), `number01` (from 0 to 1), `name!none,auto` (any but these).
fn type_named(name: &'static str) -> Option<Type> {
    if let Some(but) = name.strip_prefix("name") {
        return Some(Type::Name(but.strip_prefix('!').unwrap_or("")));
    }
    let (kind, least, most) = if let Some(kind) = name.strip_suffix('+') {
        (kind, 0.0, f64::INFINITY)
    } else if let Some(kind) = name.strip_suffix("-1") {
        (kind, f64::NEG_INFINITY, -1.0)
    } else if let Some(kind) = name.strip_suffix("01") {
        (kind, 0.0, 1.0)
    } else if let Some(kind) = name.strip_suffix('1') {
        (kind, 1.0, f64::INFINITY)
    } else {
        (name, f64::NEG_INFINITY, f64::INFINITY)
    };
    let of = match kind {
        "number" => Of::Number,
        "integer" => Of::Integer,
        "length" => Of::Length,
        "percentage" => Of::Percentage,
        "lp" => Of::Both,
        "angle" => Of::Angle,
        "time" => Of::Time,
        "resolution" => Of::Resolution,
        "flex" => Of::Flex,
        "color" => return Some(Type::Color),
        "image" => return Some(Type::Image),
        "url" => return Some(Type::Url),
        "string" => return Some(Type::Text),
        "tag" => return Some(Type::Tag),
        "written" => return Some(Type::Written),
        "dashed" => return Some(Type::Dashed),
        "any" => return Some(Type::Anything),
        _ => return None,
    };
    Some(Type::Quantity(of, least, most))
}

// ---- A value's tokens. ----

#[derive(Debug)]
enum Token<'a> {
    Word(&'a str),
    /// A number and its unit, `%` or none; whether it is written as an integer.
    Number(f64, &'a str, bool),
    /// What is between its quotes.
    Text(&'a str),
    Hash(&'a str),
    Url,
    /// Its name, what is in it and how it is written.
    Function(&'a str, Vec<Token<'a>>, &'a str),
    Brackets(Vec<Token<'a>>),
    /// Parentheses alone, in a calculation.
    Group(Vec<Token<'a>>),
    Comma,
    Slash,
    /// `+`, `-` or `*`, and whether white space is on both sides of it.
    Sign(u8, bool),
}

/// How deep a value's functions go: one deeper is none (it would take the stack). A calculation's depth, and no more:
/// `values::MAX_MATH_DEPTH` judges it.
const DEEPEST: usize = crate::values::MAX_MATH_DEPTH + 1;

fn tokens(value: &str) -> Option<Vec<Token<'_>>> {
    let mut at = 0;
    let read = tokens_until(value, &mut at, 0, 0)?;
    (at >= value.len()).then_some(read)
}

fn tokens_until<'a>(value: &'a str, at: &mut usize, close: u8, depth: usize) -> Option<Vec<Token<'a>>> {
    if depth > DEEPEST {
        return None;
    }
    let b = value.as_bytes();
    let mut out = Vec::new();
    while let Some(&c) = b.get(*at) {
        let start = *at;
        match c {
            b' ' | b'\t' | b'\n' | b'\r' | b'\x0c' => *at += 1,
            b')' | b']' => {
                if c != close {
                    return None;
                }
                *at += 1;
                return Some(out);
            }
            b'"' | b'\'' => {
                let end = crate::css_parser::string_end(value, start);
                if b.get(end) == Some(&b'\n') {
                    return None;
                }
                *at = end + 1;
                // (One left open ends with the value.)
                let inside = start + 1..end.min(value.len()).max(start + 1);
                out.push(Token::Text(value.get(inside).unwrap_or_default()));
            }
            b',' | b'/' => {
                *at += 1;
                out.push(if c == b',' { Token::Comma } else { Token::Slash });
            }
            b'[' | b'(' => {
                *at += 1;
                let inside = tokens_until(value, at, if c == b'[' { b']' } else { b')' }, depth + 1)?;
                out.push(if c == b'[' { Token::Brackets(inside) } else { Token::Group(inside) });
            }
            b'#' => {
                *at = name_end(b, start + 1);
                out.push(Token::Hash(&value[start + 1..*at]));
            }
            _ => {
                if let Some(end) = crate::validity::scan_number(b, start, true) {
                    let number = crate::number::parse_double(&value[start..end])?;
                    let unit = if b.get(end) == Some(&b'%') { end + 1 } else { name_end(b, end) };
                    let whole = !value[start..end].contains(['.', 'e', 'E']);
                    *at = unit;
                    out.push(Token::Number(number, &value[end..unit], whole));
                    continue;
                }
                if matches!(c, b'+' | b'*') || c == b'-' && name_end(b, start) == start + 1 {
                    *at += 1;
                    let apart = |i: Option<usize>| i.and_then(|i| b.get(i)).is_some_and(|c| c.is_ascii_whitespace() || matches!(c, b'(' | b')'));
                    out.push(Token::Sign(c, apart(start.checked_sub(1)) && apart(Some(start + 1))));
                    continue;
                }
                let end = name_end(b, start);
                if end == start {
                    return None;
                }
                *at = end;
                let name = &value[start..end];
                if b.get(end) != Some(&b'(') {
                    out.push(Token::Word(name));
                    continue;
                }
                *at += 1;
                if name == "url" && !value[*at..].trim_start().starts_with(['"', '\'']) {
                    while b.get(*at).is_some_and(|c| *c != b')') {
                        *at += if b[*at] == b'\\' { 2 } else { 1 };
                    }
                    *at = (*at + 1).min(value.len());
                    out.push(Token::Url);
                    continue;
                }
                let inside = tokens_until(value, at, b')', depth + 1)?;
                out.push(if matches!(name, "url" | "src") { Token::Url } else { Token::Function(name, inside, value.get(start..(*at).min(value.len())).unwrap_or_default()) });
            }
        }
    }
    // (Brackets left open are closed by the end: CSS Syntax 3 §5.4.)
    Some(out)
}

fn name_end(b: &[u8], mut i: usize) -> usize {
    while let Some(&c) = b.get(i) {
        match c {
            b'\\' => i += 2,
            b'-' | b'_' | 0x80.. => i += 1,
            _ if c.is_ascii_alphanumeric() => i += 1,
            _ => break,
        }
    }
    i.min(b.len())
}

// ---- A value against a syntax. ----

fn matches_all(syntax: &Syntax, tokens: &[Token]) -> bool {
    ends(syntax, tokens, 0).contains(&tokens.len())
}

/// The places a part of `tokens` that starts at `at` and is of this syntax may end at, each once.
fn ends(syntax: &Syntax, tokens: &[Token], at: usize) -> Vec<usize> {
    let one = |yes: bool| if yes { vec![at + 1] } else { Vec::new() };
    let token = tokens.get(at);
    match syntax {
        Syntax::Word(word) => one(matches!(token, Some(Token::Word(w)) if w == word)),
        Syntax::Comma => one(matches!(token, Some(Token::Comma))),
        Syntax::Slash => one(matches!(token, Some(Token::Slash))),
        Syntax::Named(name) => syntax_of(name).map(|s| ends(s, tokens, at)).unwrap_or_default(),
        Syntax::Function(name, inside) => one(matches!(token, Some(Token::Function(n, given, _)) if n == name && matches_all(inside, given))),
        Syntax::Brackets(inside) => one(matches!(token, Some(Token::Brackets(given)) if matches_all(inside, given))),
        Syntax::Type(Type::Anything) => vec![tokens.len()],
        Syntax::Type(kind) => one(token.is_some_and(|t| is_of(t, *kind))),
        Syntax::One(several) => {
            let mut all = Vec::new();
            for one in several {
                add(&mut all, ends(one, tokens, at));
            }
            all
        }
        Syntax::Sequence(parts) => {
            let mut from = vec![at];
            for part in parts {
                let mut next = Vec::new();
                for &p in &from {
                    add(&mut next, ends(part, tokens, p));
                }
                from = next;
                if from.is_empty() {
                    break;
                }
            }
            from
        }
        Syntax::Times(one, least, most, commas) => {
            let (mut from, mut all, mut count) = (vec![at], Vec::new(), 0);
            if *least == 0 {
                all.push(at);
            }
            while count < *most && !from.is_empty() {
                let mut next = Vec::new();
                for &p in &from {
                    let p = match (commas, count) {
                        (true, 1..) => match tokens.get(p) {
                            Some(Token::Comma) => p + 1,
                            _ => continue,
                        },
                        _ => p,
                    };
                    add(&mut next, ends(one, tokens, p).into_iter().filter(|&end| end > p).collect());
                }
                count += 1;
                if count >= *least {
                    // (Those reached already go no further than they did.)
                    next.retain(|end| !all.contains(end) || count == *least);
                    add(&mut all, next.clone());
                }
                from = next;
            }
            all
        }
        Syntax::All(parts) | Syntax::Some(parts) => {
            let every = matches!(syntax, Syntax::All(_));
            // (Each way to have taken some of them: which, and to where.)
            let mut ways: Vec<(u32, usize)> = vec![(0, at)];
            let mut next = 0;
            while let Some(&(taken, p)) = ways.get(next) {
                next += 1;
                for (i, part) in parts.iter().enumerate().filter(|(i, _)| taken & (1 << i) == 0) {
                    for end in ends(part, tokens, p) {
                        let way = (taken | 1 << i, end);
                        if (end > p || every) && !ways.contains(&way) {
                            ways.push(way);
                        }
                    }
                }
            }
            let whole = (1u32 << parts.len()) - 1;
            let mut all = Vec::new();
            add(&mut all, ways.into_iter().filter(|(taken, _)| if every { *taken == whole } else { *taken != 0 }).map(|(_, end)| end).collect());
            all
        }
    }
}

fn add(all: &mut Vec<usize>, more: Vec<usize>) {
    for one in more {
        if !all.contains(&one) {
            all.push(one);
        }
    }
}

fn is_of(token: &Token, kind: Type) -> bool {
    match kind {
        Type::Quantity(of, least, most) => quantity(token, of, least, most),
        Type::Color => color(token),
        Type::Image => image(token),
        Type::Url => matches!(token, Token::Url),
        Type::Text => matches!(token, Token::Text(_)),
        Type::Tag => matches!(token, Token::Text(tag) if tag.len() == 4 && tag.bytes().all(|b| matches!(b, 0x20..=0x7e))),
        Type::Written => matches!(token, Token::Number(_, unit, _) if is_length(unit)),
        Type::Dashed => matches!(token, Token::Word(w) if w.starts_with("--") && w.len() > 2),
        Type::Name(but) => matches!(token, Token::Word(w) if !crate::validity::WIDE_KEYWORDS.contains(w) && *w != "default" && !but.split(',').any(|b| b == *w)),
        Type::Anything => true,
    }
}

fn quantity(token: &Token, of: Of, least: f64, most: f64) -> bool {
    match token {
        Token::Number(n, unit, whole) => {
            let is = match of {
                Of::Number => unit.is_empty(),
                Of::Integer => unit.is_empty() && *whole,
                Of::Length => is_length(unit) || unit.is_empty() && *n == 0.0,
                Of::Percentage => *unit == "%",
                Of::Both => *unit == "%" || is_length(unit) || unit.is_empty() && *n == 0.0,
                Of::Angle => matches!(*unit, "deg" | "grad" | "rad" | "turn"),
                Of::Time => matches!(*unit, "s" | "ms"),
                Of::Resolution => matches!(*unit, "dppx" | "x" | "dpi" | "dpcm"),
                Of::Flex => *unit == "fr",
            };
            is && (least..=most).contains(n)
        }
        // (A calculation is brought into the range, not refused.)
        Token::Function(name, inside, _) if least != most => calculated(name, inside).is_some_and(|kind| match of {
            Of::Number | Of::Integer => kind == Kind::NUMBER,
            Of::Length => kind == Kind::LENGTH,
            Of::Percentage => kind == Kind::PERCENTAGE,
            Of::Both => kind.sum(Kind::LENGTH.mixed()).is_some_and(|sum| sum.powers[0] == 1) && !kind.is_number(),
            Of::Angle => kind.powers == Kind::ANGLE.powers && !kind.percent,
            Of::Time => kind.powers == Kind::TIME.powers && !kind.percent,
            Of::Resolution => kind.powers == Kind::RESOLUTION.powers && !kind.percent,
            Of::Flex => false,
        }),
        _ => false,
    }
}

fn is_length(unit: &str) -> bool {
    unit.len() <= 6 && !matches!(unit, "%" | "fr") && crate::validity::LENGTH_UNITS.contains(&unit)
}

/// What a calculation comes to (CSS Values 4 §10.9): the power of each dimension, and whether percentages are in it.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Kind {
    /// Of a length, an angle, a time, a resolution; of percentages alone.
    powers: [i8; 5],
    /// Percentages added to another dimension.
    percent: bool,
}

impl Kind {
    const NUMBER: Kind = Kind::of(9);
    const LENGTH: Kind = Kind::of(0);
    const ANGLE: Kind = Kind::of(1);
    const TIME: Kind = Kind::of(2);
    const RESOLUTION: Kind = Kind::of(3);
    const PERCENTAGE: Kind = Kind::of(4);

    const fn of(dimension: usize) -> Kind {
        let mut powers = [0; 5];
        if dimension < 5 {
            powers[dimension] = 1;
        }
        Kind { powers, percent: false }
    }

    fn mixed(self) -> Kind {
        Kind { percent: true, ..self }
    }

    fn is_number(self) -> bool {
        self == Kind::NUMBER
    }

    /// What the two added are; None when they are not of a kind.
    fn sum(self, other: Kind) -> Option<Kind> {
        if self.powers == other.powers {
            return Some(Kind { percent: self.percent || other.percent, ..self });
        }
        // (Percentages, of the length or the angle beside them.)
        let along = |percent: Kind, of: Kind| (percent.powers == Kind::PERCENTAGE.powers && matches!(of.powers, [1, 0, 0, 0, 0] | [0, 1, 0, 0, 0])).then(|| of.mixed());
        along(self, other).or_else(|| along(other, self))
    }

    fn times(self, other: Kind, power: i8) -> Option<Kind> {
        let mut powers = self.powers;
        for (p, o) in powers.iter_mut().zip(other.powers) {
            *p = p.checked_add(o.checked_mul(power)?)?;
        }
        Some(Kind { powers, percent: self.percent || other.percent })
    }
}

/// What a math function comes to; None for another function, or arguments that are none of its own.
fn calculated(name: &str, inside: &[Token]) -> Option<Kind> {
    let arguments: Vec<&[Token]> = inside.split(|t| matches!(t, Token::Comma)).collect();
    let word = |argument: &[Token], words: &[&str]| matches!(argument, [Token::Word(w)] if words.contains(w));
    let same = |arguments: &[&[Token]]| {
        let mut kinds = arguments.iter().map(|a| sum(a));
        let first = kinds.next()??;
        kinds.try_fold(first, |all, kind| all.sum(kind?))
    };
    match (name, &arguments[..]) {
        ("calc" | "-webkit-calc", [one]) => sum(one),
        ("min" | "max" | "hypot", all) => same(all),
        ("clamp", all @ [_, _, _]) => same(&all.iter().copied().filter(|a| !word(a, &["none"])).collect::<Vec<_>>()),
        ("round", [strategy, rest @ ..]) if word(strategy, &["nearest", "up", "down", "to-zero"]) => rounded(rest),
        ("round", all) => rounded(all),
        ("mod" | "rem", all @ [_, _]) => same(all),
        ("abs", [one]) => sum(one),
        ("sign", [one]) => sum(one).map(|_| Kind::NUMBER),
        ("sin" | "cos" | "tan", [one]) => sum(one).filter(|k| k.is_number() || *k == Kind::ANGLE).map(|_| Kind::NUMBER),
        ("asin" | "acos" | "atan", [one]) => sum(one).filter(|k| k.is_number()).map(|_| Kind::ANGLE),
        ("atan2", all @ [_, _]) => same(all).map(|_| Kind::ANGLE),
        ("pow", [_, _]) | ("sqrt" | "exp", [_]) | ("log", [_] | [_, _]) => same(&arguments).filter(|k| k.is_number()),
        ("progress", all @ [_, _, _]) => same(all).map(|_| Kind::NUMBER),
        ("random", all) => {
            // (Ends and a step, after what shares its draw: words that are no calculation.)
            let named = all.first().is_some_and(|first| sum(first).is_none());
            let ends = &all[usize::from(named)..];
            if (2..=3).contains(&ends.len()) { same(ends) } else { None }
        }
        ("sibling-index" | "sibling-count", [[]]) => Some(Kind::NUMBER),
        ("anchor" | "anchor-size", _) => Some(Kind::LENGTH.mixed()),
        _ => None,
    }
}

fn rounded(arguments: &[&[Token]]) -> Option<Kind> {
    match arguments {
        [one] => sum(one).filter(|k| k.is_number()),
        [one, step] => sum(one)?.sum(sum(step)?),
        _ => None,
    }
}

/// What a sum of products comes to: `+` and `-` between white spaces.
fn sum(tokens: &[Token]) -> Option<Kind> {
    let mut whole: Option<Kind> = None;
    let mut from = 0;
    for at in 0..=tokens.len() {
        let ends = match tokens.get(at) {
            None => true,
            Some(Token::Sign(b'+' | b'-', apart)) => *apart || return None,
            _ => false,
        };
        if ends {
            let kind = product(&tokens[from..at])?;
            whole = Some(match whole {
                Some(whole) => whole.sum(kind)?,
                None => kind,
            });
            from = at + 1;
        }
    }
    whole
}

fn product(tokens: &[Token]) -> Option<Kind> {
    let mut whole = Kind::NUMBER;
    let mut power = 1;
    for (at, token) in tokens.iter().enumerate() {
        if at % 2 == 1 {
            power = match token {
                Token::Sign(b'*', _) => 1,
                Token::Slash => -1,
                _ => return None,
            };
            continue;
        }
        let kind = match token {
            Token::Number(_, unit, _) => match *unit {
                "" => Kind::NUMBER,
                "%" => Kind::PERCENTAGE,
                "deg" | "grad" | "rad" | "turn" => Kind::ANGLE,
                "s" | "ms" => Kind::TIME,
                "dppx" | "x" | "dpi" | "dpcm" => Kind::RESOLUTION,
                unit if is_length(unit) => Kind::LENGTH,
                _ => return None,
            },
            Token::Word("e" | "pi" | "infinity" | "-infinity" | "nan") => Kind::NUMBER,
            // (A colour's channels and `calc-size()`'s own size.)
            Token::Word("r" | "g" | "b" | "h" | "s" | "l" | "w" | "a" | "c" | "x" | "y" | "z" | "alpha") => Kind::NUMBER,
            Token::Word("size") => Kind::LENGTH,
            Token::Group(inside) => sum(inside)?,
            Token::Function(name, inside, _) => calculated(name, inside)?,
            _ => return None,
        };
        whole = whole.times(kind, power)?;
    }
    (tokens.len() % 2 == 1).then_some(whole)
}

fn color(token: &Token) -> bool {
    match token {
        Token::Hash(digits) => matches!(digits.len(), 3 | 4 | 6 | 8) && digits.bytes().all(|b| b.is_ascii_hexdigit()),
        Token::Word(name) => crate::accepted::is_color_name(name),
        Token::Function(name, inside, _) => match *name {
            "rgb" | "rgba" | "hsl" | "hsla" | "hwb" | "lab" | "lch" | "oklab" | "oklch" | "color" | "color-mix" | "light-dark" | "contrast-color" | "alpha" => {
                // (Its alpha is one value, and names no channel but its own.)
                if *name == "alpha" && !(inside.len() == 4 && !matches!(&inside[3], Token::Word(word) if !matches!(*word, "alpha" | "none"))) {
                    return false;
                }
                let name = match *name {
                    "rgba" => "rgb",
                    "hsla" => "hsl",
                    name => name,
                };
                syntax_of(&format!("{name}()")).is_some_and(|syntax| matches_all(syntax, inside))
            }
            _ => false,
        },
        _ => false,
    }
}

fn image(token: &Token) -> bool {
    match token {
        Token::Url => true,
        Token::Function(name, inside, written) => match *name {
            "image-set" | "-webkit-image-set" => syntax_of("image-set()").is_some_and(|syntax| matches_all(syntax, inside)),
            "-webkit-cross-fade" => syntax_of("-webkit-cross-fade()").is_some_and(|syntax| matches_all(syntax, inside)),
            "light-dark" => syntax_of("light-dark-image()").is_some_and(|syntax| matches_all(syntax, inside)),
            name if name.ends_with("gradient") => !inside.is_empty() && !crate::gradient_grammar::refused(written),
            _ => false,
        },
        _ => false,
    }
}
