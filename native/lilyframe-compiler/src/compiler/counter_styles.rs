//! Counter styles (CSS Counter Styles 3): the predefined ones, cjk-decimal and the page's `@counter-style` rules, as the
//! C# compiler's HtmlCssCompiler.CounterStyles writes them (72060ac9), line for line.

use super::{Compilation, lower_invariant};
use crate::css_parser::Declaration;

/// A counter value in a counter style: its representation, and the prefix and suffix a marker puts around it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CounterRepresentation {
    pub text: String,
    pub prefix: String,
    pub suffix: String,
}

impl CounterRepresentation {
    fn new(text: String, prefix: &str, suffix: &str) -> CounterRepresentation {
        CounterRepresentation { text, prefix: prefix.to_string(), suffix: suffix.to_string() }
    }
}

const CJK_DIGITS: [&str; 10] = ["〇", "一", "二", "三", "四", "五", "六", "七", "八", "九"];

impl Compilation {
    /// `n` in the counter style `style`: a predefined one, or the page's `@counter-style` of that name (its system,
    /// symbols, additive symbols, negative sign, range, pad and fallback; `extends` taking another style's algorithm).
    /// A value out of its range, or one its system cannot write, falls back (decimal by default). None for a style
    /// nobody defines.
    pub(crate) fn represent(&self, n: i32, style: &str, depth: u32) -> Option<CounterRepresentation> {
        if depth > 8 {
            return Some(CounterRepresentation::new(n.to_string(), "", ". "));
        }
        if let Some(descriptors) = self.counter_style_rule(style) {
            return self.represent_custom(n, descriptors, depth);
        }
        let lower = lower_invariant(style);
        if lower == "cjk-decimal" {
            let text = match numeric(i64::from(n).abs(), &CJK_DIGITS) {
                Some(cjk) => format!("{}{cjk}", if n < 0 { "-" } else { "" }),
                None => n.to_string(),
            };
            return Some(CounterRepresentation::new(text, "", "、"));
        }
        let suffix = if matches!(lower.as_str(), "disc" | "circle" | "square" | "none") { " " } else { ". " };
        super::pseudo::counter_text(n, &lower).map(|text| CounterRepresentation::new(text, "", suffix))
    }

    /// The page's @counter-style of that name: its exact name, else the same letters in another case (the type of a
    /// list-style is read in lower case).
    fn counter_style_rule(&self, name: &str) -> Option<&[Declaration]> {
        let styles = &self.cascade.counter_styles;
        if let Some((_, exact)) = styles.iter().find(|(key, _)| key == name) {
            return Some(exact);
        }
        styles.iter().find(|(key, _)| equals_ignoring_case(key, name)).map(|(_, value)| value.as_slice())
    }

    fn represent_custom(&self, n: i32, rule: &[Declaration], depth: u32) -> Option<CounterRepresentation> {
        let descriptor = |name: &str| rule.iter().rev().find(|d| d.property == name).map(|d| d.value.trim().to_string());
        let system = descriptor("system").unwrap_or_else(|| "symbolic".into());
        let system = system.trim();
        let system_lower = lower_invariant(system);
        let fallback = descriptor("fallback").filter(|f| !f.is_empty()).unwrap_or_else(|| "decimal".into());
        let prefix_given = descriptor("prefix").map(|p| symbols(&p).into_iter().next().unwrap_or_default());
        let suffix_given = descriptor("suffix").map(|s| symbols(&s).into_iter().next().unwrap_or_default());

        // extends: the other style's algorithm, this rule's other descriptors over its.
        if system_lower.starts_with("extends") {
            let extended = system[7..].trim();
            if extended.is_empty() || extended.eq_ignore_ascii_case("extends") {
                return self.represent(n, "decimal", depth + 1);
            }
            let inner = if out_of_range(n, descriptor("range").as_deref(), None) { None } else { self.represent(n, extended, depth + 1) };
            let Some(r) = inner else {
                return self.counter_fallback(n, &fallback, depth, prefix_given, suffix_given);
            };
            // A negative sign of its own: the extended style's text of the value without its sign, with this one.
            let mut text = r.text.clone();
            if n < 0
                && let Some(negative) = descriptor("negative")
                && let Some(positive) = self.represent(n.wrapping_neg(), extended, depth + 1)
            {
                let signs = symbols(&negative);
                text = format!("{}{}{}", signs.first().map_or("-", String::as_str), positive.text, signs.get(1).map_or("", String::as_str));
            }
            return Some(CounterRepresentation {
                text: pad(&text, descriptor("pad").as_deref(), n < 0, None),
                prefix: prefix_given.unwrap_or(r.prefix),
                suffix: suffix_given.unwrap_or(r.suffix),
            });
        }

        let symbols_list = symbols(&descriptor("symbols").unwrap_or_default());
        let kind = system_lower.split(' ').find(|s| !s.is_empty()).unwrap_or("symbolic").to_string();
        if out_of_range(n, descriptor("range").as_deref(), Some(&kind)) {
            return self.counter_fallback(n, &fallback, depth, prefix_given, suffix_given);
        }
        // Symbolic, alphabetic, numeric and additive write a negative value as its absolute one inside the negative sign.
        let signed = n < 0 && matches!(kind.as_str(), "symbolic" | "alphabetic" | "numeric" | "additive");
        let value = if signed { n.wrapping_neg() } else { n };
        let count = symbols_list.len() as i32;
        let written: Option<String> = match kind.as_str() {
            "cyclic" => (count > 0).then(|| symbols_list[((value.wrapping_sub(1) % count + count) % count) as usize].clone()),
            "fixed" => fixed(value, system, &symbols_list),
            "symbolic" => (count > 0 && value >= 1).then(|| symbols_list[((value - 1) % count) as usize].repeat(((value - 1) / count + 1) as usize)),
            "alphabetic" => (count >= 2 && value >= 1).then(|| alphabetic_of(value, &symbols_list)),
            "numeric" => {
                if count < 2 {
                    None
                } else {
                    numeric(i64::from(value), &symbols_list)
                }
            }
            "additive" => additive(value, &descriptor("additive-symbols").unwrap_or_default()),
            _ => None,
        };
        let Some(mut written) = written else {
            return self.counter_fallback(n, &fallback, depth, prefix_given, suffix_given);
        };
        if signed {
            let signs = symbols(&descriptor("negative").unwrap_or_else(|| "\"-\"".into()));
            let padded = pad(&written, descriptor("pad").as_deref(), true, Some(&signs));
            written = format!("{}{padded}{}", signs.first().map_or("-", String::as_str), signs.get(1).map_or("", String::as_str));
        } else {
            written = pad(&written, descriptor("pad").as_deref(), false, None);
        }
        Some(CounterRepresentation { text: written, prefix: prefix_given.unwrap_or_default(), suffix: suffix_given.unwrap_or_else(|| ". ".into()) })
    }

    /// The fallback style's representation, with this rule's prefix and suffix when it gives them.
    fn counter_fallback(&self, n: i32, fallback: &str, depth: u32, prefix: Option<String>, suffix: Option<String>) -> Option<CounterRepresentation> {
        match self.represent(n, fallback, depth + 1) {
            Some(r) => Some(CounterRepresentation { text: r.text, prefix: prefix.unwrap_or(r.prefix), suffix: suffix.unwrap_or(r.suffix) }),
            None => self.represent(n, "decimal", depth + 1),
        }
    }
}

/// .NET's OrdinalIgnoreCase: each character upper-cased alone (one to one).
fn equals_ignoring_case(a: &str, b: &str) -> bool {
    let upper = |c: char| {
        let mut u = c.to_uppercase();
        match (u.next(), u.next()) {
            (Some(single), None) => single,
            _ => c,
        }
    };
    a.chars().count() == b.chars().count() && a.chars().zip(b.chars()).all(|(x, y)| x == y || upper(x) == upper(y))
}

/// Whether the value is outside the rule's range (auto: the system's own; CSS Counter Styles 3 §3.1.6).
fn out_of_range(n: i32, range: Option<&str>, kind: Option<&str>) -> bool {
    let range = match range {
        Some(r) if !r.eq_ignore_ascii_case("auto") => r,
        _ => {
            return match kind {
                Some("alphabetic" | "symbolic") => n < 1,
                Some("additive") => n < 0,
                _ => false,
            };
        }
    };
    let n = i64::from(n);
    for pair in range.split(',') {
        let bounds: Vec<&str> = pair.trim().split(' ').filter(|b| !b.is_empty()).collect();
        if bounds.len() != 2 {
            continue;
        }
        let low = if bounds[0].eq_ignore_ascii_case("infinite") { i64::MIN } else { bounds[0].parse::<i64>().unwrap_or(i64::MAX) };
        let high = if bounds[1].eq_ignore_ascii_case("infinite") { i64::MAX } else { bounds[1].parse::<i64>().unwrap_or(i64::MIN) };
        if n >= low && n <= high {
            return false;
        }
    }
    true
}

/// fixed [first]: the symbols from the first value on, one each.
fn fixed(n: i32, system: &str, symbols: &[String]) -> Option<String> {
    let parts: Vec<&str> = system.split(' ').filter(|p| !p.is_empty()).collect();
    let first = if parts.len() > 1 { parts[1].parse::<i32>().unwrap_or(1) } else { 1 };
    let index = i64::from(n) - i64::from(first);
    (index >= 0 && index < symbols.len() as i64).then(|| symbols[index as usize].clone())
}

fn alphabetic_of(mut n: i32, symbols: &[String]) -> String {
    let count = symbols.len() as i32;
    let mut parts: Vec<&str> = Vec::new();
    while n > 0 {
        n -= 1;
        parts.push(&symbols[(n % count) as usize]);
        n /= count;
    }
    parts.iter().rev().copied().collect()
}

fn numeric<S: AsRef<str>>(mut n: i64, symbols: &[S]) -> Option<String> {
    if n < 0 {
        return None;
    }
    if n == 0 {
        return Some(symbols[0].as_ref().to_string());
    }
    let count = symbols.len() as i64;
    let mut parts: Vec<&str> = Vec::new();
    while n > 0 {
        parts.push(symbols[(n % count) as usize].as_ref());
        n /= count;
    }
    Some(parts.iter().rev().copied().collect())
}

/// additive-symbols: weights from the largest down, each used as often as it fits; None when some value is left.
fn additive(mut n: i32, descriptor: &str) -> Option<String> {
    let mut tuples: Vec<(i32, String)> = Vec::new();
    for entry in split_outside_quotes(descriptor, b',') {
        let mut weight_text = String::new();
        let mut symbol: Vec<String> = Vec::new();
        for token in tokenize(entry) {
            if token.as_bytes().first().is_some_and(u8::is_ascii_digit) && weight_text.is_empty() && token.parse::<i32>().is_ok() {
                weight_text = token.to_string();
            } else {
                symbol.push(unquote(token));
            }
        }
        if !weight_text.is_empty() && symbol.len() == 1 {
            tuples.push((weight_text.parse().unwrap_or(0), symbol.remove(0)));
        }
    }
    if tuples.is_empty() {
        return None;
    }
    tuples.sort_by(|a, b| b.0.cmp(&a.0));
    if n == 0 {
        return tuples.iter().find(|t| t.0 == 0).map(|t| t.1.clone());
    }
    let mut s = String::new();
    for (weight, symbol) in &tuples {
        if *weight <= 0 {
            continue;
        }
        let count = n / weight;
        if count > 0 {
            if count > 1000 {
                return None;
            }
            for _ in 0..count {
                s.push_str(symbol);
            }
            n -= count * weight;
        }
        if n == 0 {
            break;
        }
    }
    (n == 0).then_some(s)
}

/// A text's length as .NET's StringInfo counts it (text elements): its characters, a combining mark counted with the
/// one before it.
fn text_elements(text: &str) -> i32 {
    text.chars().filter(|&c| !crate::unicode_classes::is_combining_mark(c)).count() as i32
}

/// pad: <integer> <symbol>, in either order: the symbol before the text up to that many characters (less the negative
/// sign's, when it has one).
fn pad(text: &str, pad: Option<&str>, negative: bool, signs: Option<&[String]>) -> String {
    let Some(pad) = pad else { return text.to_string() };
    let mut length = -1;
    let mut symbol: Option<String> = None;
    for token in tokenize(pad) {
        if length < 0
            && let Ok(l) = token.parse::<i32>()
            && l >= 0
        {
            length = l;
        } else {
            symbol = Some(unquote(token));
        }
    }
    let Some(symbol) = symbol.filter(|s| !s.is_empty()) else { return text.to_string() };
    if length < 0 {
        return text.to_string();
    }
    let sign_length = if negative {
        match signs {
            Some(signs) => signs.iter().map(|s| text_elements(s)).sum(),
            None => 1,
        }
    } else {
        0
    };
    let missing = length - sign_length - text_elements(text);
    if missing > 0 { format!("{}{text}", symbol.repeat(missing as usize)) } else { text.to_string() }
}

/// A descriptor's symbols: its strings (escapes read) and identifiers, in order.
fn symbols(value: &str) -> Vec<String> {
    tokenize(value).into_iter().map(unquote).collect()
}

fn unquote(token: &str) -> String {
    if token.len() >= 2 && token.starts_with(['"', '\'']) {
        let mut text = String::new();
        super::pseudo::read_string(token, 0, &mut text);
        return text;
    }
    token.to_string()
}

/// Tokens separated by spaces, a quoted string being one token whatever it holds.
fn tokenize(value: &str) -> Vec<&str> {
    let b = value.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = value[i..].chars().next().unwrap();
        if c.is_whitespace() {
            i += c.len_utf8();
            continue;
        }
        let start = i;
        if c == '"' || c == '\'' {
            let quote = b[i];
            i += 1;
            while i < b.len() && b[i] != quote {
                i += if b[i] == b'\\' { 2 } else { 1 };
            }
            i = b.len().min(i + 1);
            // A step past an escaped character may land inside a longer one: on to its end.
            while i < b.len() && !value.is_char_boundary(i) {
                i += 1;
            }
        } else {
            while i < b.len() {
                let c = value[i..].chars().next().unwrap();
                if c.is_whitespace() || c == '"' || c == '\'' {
                    break;
                }
                i += c.len_utf8();
            }
        }
        tokens.push(&value[start..i]);
    }
    tokens
}

fn split_outside_quotes(value: &str, separator: u8) -> Vec<&str> {
    let b = value.as_bytes();
    let mut parts = Vec::new();
    let mut start = 0;
    let mut quote = 0u8;
    let mut i = 0;
    while i < b.len() {
        let ch = b[i];
        if quote != 0 {
            if ch == b'\\' {
                i += 1;
            } else if ch == quote {
                quote = 0;
            }
        } else if ch == b'"' || ch == b'\'' {
            quote = ch;
        } else if ch == separator {
            parts.push(&value[start..i]);
            start = i + 1;
        }
        i += 1;
    }
    parts.push(&value[start.min(b.len())..]);
    parts
}
