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
    /// A value out of its range, or one its system cannot write, falls back (decimal by default); a style nobody defines
    /// is decimal.
    pub(crate) fn represent(&self, n: i32, style: &str, depth: u32) -> Option<CounterRepresentation> {
        if depth > 8 {
            return Some(CounterRepresentation::new(n.to_string(), "", ". "));
        }
        let lower = lower_invariant(style);
        let name = if lower != style && is_predefined(&lower) { &lower } else { style };
        if let Some((_, descriptors)) = self.cascade.counter_styles.iter().find(|(key, _)| key == name) {
            return self.represent_custom(n, descriptors, depth);
        }
        if lower == "cjk-decimal" {
            // (From 0 on: a value below is written in decimal.)
            let text = numeric(i64::from(n), &CJK_DIGITS).unwrap_or_else(|| n.to_string());
            return Some(CounterRepresentation::new(text, "", "、"));
        }
        if let Some((text, suffix)) = predefined(n, &lower) {
            return Some(CounterRepresentation::new(text, "", suffix));
        }
        let suffix = if matches!(lower.as_str(), "disc" | "circle" | "square" | "disclosure-open" | "disclosure-closed" | "none") { " " } else { ". " };
        // A style nobody defines writes its numbers in decimal (CSS Counter Styles 3 §2, §3.1.7).
        let text = super::pseudo::counter_text(n, &lower).unwrap_or_else(|| n.to_string());
        Some(CounterRepresentation::new(text, "", suffix))
    }

    /// Whether `style` is `disclosure-open` (true) or `disclosure-closed` (false), or a page's style that extends one: its
    /// symbol is drawn, not written (Chromium 152, whatever else the extending rule says; WPT css-counter-styles
    /// `disclosure-closed-extends-direction-001`).
    pub(crate) fn disclosure(&self, style: &str) -> Option<bool> {
        let mut name = style.trim().to_string();
        for _ in 0..8 {
            let lower = lower_invariant(&name);
            match lower.as_str() {
                "disclosure-open" => return Some(true),
                "disclosure-closed" => return Some(false),
                _ => {}
            }
            let (_, rule) = self.cascade.counter_styles.iter().find(|(key, _)| *key == name)?;
            let system = descriptor(rule, "system")?;
            let system = system.trim();
            if !lower_invariant(system).starts_with("extends") {
                return None;
            }
            name = system[7..].trim().to_string();
        }
        None
    }

    fn represent_custom(&self, n: i32, rule: &[Declaration], depth: u32) -> Option<CounterRepresentation> {
        let system = descriptor(rule, "system").unwrap_or_else(|| "symbolic".into());
        let system = system.trim();
        let system_lower = lower_invariant(system);
        if system_lower.starts_with("extends") {
            return self.represent_extended(n, rule, system[7..].trim(), depth);
        }
        let (prefix_given, suffix_given) = prefix_and_suffix(rule);
        let symbols_list = symbols(&descriptor(rule, "symbols").unwrap_or_default());
        let kind = system_lower.split(' ').find(|s| !s.is_empty()).unwrap_or("symbolic").to_string();
        if out_of_range(n, descriptor(rule, "range").as_deref(), Some(&kind)) {
            return self.counter_fallback(n, rule, depth);
        }
        // Symbolic, alphabetic, numeric and additive write a negative value as its absolute one inside the negative sign.
        let signed = n < 0 && matches!(kind.as_str(), "symbolic" | "alphabetic" | "numeric" | "additive");
        let value = if signed { n.wrapping_neg() } else { n };
        let Some(written) = system_text(&kind, value, system, &symbols_list, rule) else {
            return self.counter_fallback(n, rule, depth);
        };
        let signs = signed.then(|| symbols(&descriptor(rule, "negative").unwrap_or_else(|| "\"-\"".into())));
        let Some(mut written) = pad(&written, descriptor(rule, "pad").as_deref(), signed, signs.as_deref()) else {
            return self.counter_fallback(n, rule, depth);
        };
        if let Some(signs) = signs {
            written = format!("{}{written}{}", signs.first().map_or("-", String::as_str), signs.get(1).map_or("", String::as_str));
        }
        Some(CounterRepresentation { text: written, prefix: prefix_given.unwrap_or_default(), suffix: suffix_given.unwrap_or_else(|| ". ".into()) })
    }

    /// `system: extends`: the other style's algorithm, this rule's other descriptors over its.
    fn represent_extended(&self, n: i32, rule: &[Declaration], extended: &str, depth: u32) -> Option<CounterRepresentation> {
        if extended.is_empty() || extended.eq_ignore_ascii_case("extends") {
            return self.represent(n, "decimal", depth + 1);
        }
        let inner = if out_of_range(n, descriptor(rule, "range").as_deref(), None) { None } else { self.represent(n, extended, depth + 1) };
        let Some(r) = inner else {
            return self.counter_fallback(n, rule, depth);
        };
        // A negative sign of its own, or a range of its own where the extended style leaves the value to its fallback: the
        // extended style's text of the value without its sign, with this one or its own (§3.1.4, §3.1.8).
        let mut text = r.text.clone();
        if n < 0
            && let Some(negative) = descriptor(rule, "negative").or_else(|| self.sign_under(n, &r.text, rule, extended))
            && let Some(positive) = self.represent(n.wrapping_neg(), extended, depth + 1)
        {
            let signs = symbols(&negative);
            text = format!("{}{}{}", signs.first().map_or("-", String::as_str), positive.text, signs.get(1).map_or("", String::as_str));
        }
        let Some(text) = pad(&text, descriptor(rule, "pad").as_deref(), n < 0, None) else {
            return self.counter_fallback(n, rule, depth);
        };
        let (prefix_given, suffix_given) = prefix_and_suffix(rule);
        Some(CounterRepresentation {
            text,
            prefix: prefix_given.unwrap_or(r.prefix),
            suffix: suffix_given.unwrap_or(r.suffix),
        })
    }

    /// The sign `extended` puts before a negative value that only the range of `rule`, which extends it, lets it write
    /// (`written`: what it makes of it, its fallback's decimal); None when it writes the value itself, or no sign.
    fn sign_under(&self, n: i32, written: &str, rule: &[Declaration], extended: &str) -> Option<String> {
        if written != n.to_string() || descriptor(rule, "range").is_none_or(|range| range.eq_ignore_ascii_case("auto")) {
            return None;
        }
        let lower = lower_invariant(extended);
        let Some((_, base)) = self.cascade.counter_styles.iter().find(|(name, _)| name == extended || *name == lower) else {
            return Some("\"-\"".into());
        };
        let system = descriptor(base, "system").map_or_else(|| "symbolic".into(), |system| lower_invariant(&system));
        let signless = ["cyclic", "fixed"].iter().any(|kind| system.starts_with(kind));
        (!signless).then(|| descriptor(base, "negative").unwrap_or_else(|| "\"-\"".into()))
    }

    /// The rule's fallback style's representation (decimal when it names none), with this rule's prefix and suffix
    /// when it gives them.
    fn counter_fallback(&self, n: i32, rule: &[Declaration], depth: u32) -> Option<CounterRepresentation> {
        let fallback = descriptor(rule, "fallback").filter(|f| !f.is_empty()).unwrap_or_else(|| "decimal".into());
        let (prefix, suffix) = prefix_and_suffix(rule);
        match self.represent(n, &fallback, depth + 1) {
            Some(r) => Some(CounterRepresentation { text: r.text, prefix: prefix.unwrap_or(r.prefix), suffix: suffix.unwrap_or(r.suffix) }),
            None => self.represent(n, "decimal", depth + 1),
        }
    }
}

/// A @counter-style rule's descriptor: its last value, trimmed. One whose symbols are not all symbols is none: an identifier
/// that CSS keeps for itself (`inherit`, `default`) is no `<custom-ident>` (CSS Values 4 §4.2).
fn descriptor(rule: &[Declaration], name: &str) -> Option<String> {
    let kept = |token: &str| token.eq_ignore_ascii_case("default") || crate::validity::WIDE_KEYWORDS.iter().any(|word| token.eq_ignore_ascii_case(word));
    let symbols = matches!(name, "symbols" | "prefix" | "suffix" | "negative" | "pad");
    let mut given = rule.iter().rev().filter(|d| d.property == name && !(symbols && tokenize(&d.value).into_iter().any(kept)));
    given.next().map(|d| d.value.trim().to_string())
}

/// A rule's prefix and suffix where it gives them: their first symbol.
fn prefix_and_suffix(rule: &[Declaration]) -> (Option<String>, Option<String>) {
    let first = |name: &str| descriptor(rule, name).map(|v| symbols(&v).into_iter().next().unwrap_or_default());
    (first("prefix"), first("suffix"))
}

/// The longest text a system makes by repeating its symbols, and a pad makes of one, in UTF-16 units: a longer one is left to
/// the style's fallback, as Blink leaves it (counter_style.cc, kCounterLengthLimit; CSS Counter Styles 3 §2 allows it past 60
/// characters). Without it `pad: 2000000000 "x"` asked for all the memory of the machine.
const LONGEST: usize = 120;

/// `symbol` written `times` over, None past `LONGEST` with the `before` units there are already.
fn repeated(symbol: &str, times: i32, before: usize) -> Option<String> {
    let units = symbol.encode_utf16().take(LONGEST + 1).count().checked_mul(usize::try_from(times).ok()?)?;
    (units + before <= LONGEST).then(|| symbol.repeat(times as usize))
}

/// A value (not negative where the system writes a sign) in a counter style's system, `kind` (`system` written in
/// full), with its symbols; None when the system cannot write it, or not within `LONGEST`.
fn system_text(kind: &str, value: i32, system: &str, symbols_list: &[String], rule: &[Declaration]) -> Option<String> {
    let count = symbols_list.len() as i32;
    match kind {
        "cyclic" => (count > 0).then(|| symbols_list[((value.wrapping_sub(1) % count + count) % count) as usize].clone()),
        "fixed" => fixed(value, system, symbols_list),
        "symbolic" if count > 0 && value >= 1 => repeated(&symbols_list[((value - 1) % count) as usize], (value - 1) / count + 1, 0),
        "alphabetic" => (count >= 2 && value >= 1).then(|| alphabetic_of(value, symbols_list)),
        "numeric" if count < 2 => None,
        "numeric" => numeric(i64::from(value), symbols_list),
        "additive" => additive(value, &descriptor(rule, "additive-symbols").unwrap_or_default()),
        _ => None,
    }
}

/// Whether `name` (lower case) is a counter style of CSS's: those are named in any case, the page's own in theirs (CSS
/// Counter Styles 3 §3, Blink's `ConsumeCounterStyleName`).
pub(crate) fn is_predefined(name: &str) -> bool {
    name == "cjk-decimal"
        || super::pseudo::counter_text(1, name).is_some()
        || predefined(1, name).is_some()
        // (The browser's sheet has the others.)
        || crate::ua::CSS.contains(&format!("@counter-style {name} "))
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
    !range.split(',').filter_map(range_bounds).any(|(low, high)| n >= low && n <= high)
}

/// A range's pair of bounds, `infinite` the widest (a bound not read: an empty range); None when it is not a pair.
fn range_bounds(pair: &str) -> Option<(i64, i64)> {
    let bounds: Vec<&str> = pair.trim().split(' ').filter(|b| !b.is_empty()).collect();
    if bounds.len() != 2 {
        return None;
    }
    let low = if bounds[0].eq_ignore_ascii_case("infinite") { i64::MIN } else { bounds[0].parse::<i64>().unwrap_or(i64::MAX) };
    let high = if bounds[1].eq_ignore_ascii_case("infinite") { i64::MAX } else { bounds[1].parse::<i64>().unwrap_or(i64::MIN) };
    Some((low, high))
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
    let mut tuples: Vec<(i32, String)> = split_outside_quotes(descriptor, b',').into_iter().filter_map(additive_tuple).collect();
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
            s.push_str(&repeated(symbol, count, s.encode_utf16().count())?);
            n -= count * weight;
        }
        if n == 0 {
            break;
        }
    }
    (n == 0).then_some(s)
}

/// One additive tuple: a weight and one symbol; None when it is not one.
fn additive_tuple(entry: &str) -> Option<(i32, String)> {
    let mut weight_text = String::new();
    let mut symbol: Vec<String> = Vec::new();
    for token in tokenize(entry) {
        if token.as_bytes().first().is_some_and(u8::is_ascii_digit) && weight_text.is_empty() && token.parse::<i32>().is_ok() {
            weight_text = token.to_string();
        } else {
            symbol.push(unquote(token));
        }
    }
    (!weight_text.is_empty() && symbol.len() == 1).then(|| (weight_text.parse().unwrap_or(0), symbol.remove(0)))
}

/// A text's length as .NET's StringInfo counts it (text elements): its characters, a combining mark counted with the
/// one before it.
fn text_elements(text: &str) -> i32 {
    text.chars().filter(|&c| !crate::unicode_classes::is_combining_mark(c)).count() as i32
}

/// pad: <integer> <symbol>, in either order: the symbol before the text up to that many characters (less the negative
/// sign's, when it has one). None when that is longer than `LONGEST`.
fn pad(text: &str, pad: Option<&str>, negative: bool, signs: Option<&[String]>) -> Option<String> {
    let Some(pad) = pad else { return Some(text.to_string()) };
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
    let Some(symbol) = symbol.filter(|s| !s.is_empty() && length >= 0) else { return Some(text.to_string()) };
    let sign_length = if negative {
        match signs {
            Some(signs) => signs.iter().map(|s| text_elements(s)).sum(),
            None => 1,
        }
    } else {
        0
    };
    let missing = length - sign_length - text_elements(text);
    if missing <= 0 {
        return Some(text.to_string());
    }
    Some(repeated(&symbol, missing, text.encode_utf16().count())? + text)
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
    if !token.contains('\\') {
        return token.to_string();
    }
    let (mut text, mut i) = (String::new(), 0);
    while let Some(c) = token[i..].chars().next() {
        i += c.len_utf8();
        if c == '\\' && i < token.len() {
            i = super::pseudo::read_escape(token, i, &mut text);
        } else {
            text.push(c);
        }
    }
    text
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
        i = if c == '"' || c == '\'' { string_end(value, i) } else { word_end(value, i) };
        tokens.push(&value[start..i]);
    }
    tokens
}

/// Where a quoted string starting at `i` ends: after its closing quote (escapes passed over), or at the value's end.
fn string_end(value: &str, mut i: usize) -> usize {
    let b = value.as_bytes();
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
    i
}

/// Where a word starting at `i` ends: at a space or a quote, an escape's own space passed over.
fn word_end(value: &str, mut i: usize) -> usize {
    while i < value.len() {
        let c = value[i..].chars().next().unwrap();
        if c.is_whitespace() || c == '"' || c == '\'' {
            break;
        }
        i += c.len_utf8();
        if c == '\\' && i < value.len() {
            i = super::pseudo::read_escape(value, i, &mut String::new());
        }
    }
    i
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

/// The longhand styles of Chinese, Japanese and Korean (§7.1): the digits from 0, the marks of tens, hundreds and
/// thousands, those of ten thousands and of hundreds of millions, the negative sign, the suffix, and how a 1 and a 0 are
/// written before a mark.
const LONGHAND: &[(&str, &str, &str, &str, &str, &str, Longhand)] = &[
    ("simp-chinese-informal", "零一二三四五六七八九", "十百千", "万亿", "负", "、", Longhand::Chinese(true)),
    ("simp-chinese-formal", "零壹贰叁肆伍陆柒捌玖", "拾佰仟", "万亿", "负", "、", Longhand::Chinese(false)),
    ("trad-chinese-informal", "零一二三四五六七八九", "十百千", "萬億", "負", "、", Longhand::Chinese(true)),
    ("trad-chinese-formal", "零壹貳參肆伍陸柒捌玖", "拾佰仟", "萬億", "負", "、", Longhand::Chinese(false)),
    ("cjk-ideographic", "零一二三四五六七八九", "十百千", "萬億", "負", "、", Longhand::Chinese(true)),
    ("japanese-informal", "〇一二三四五六七八九", "十百千", "", "マイナス", "、", Longhand::MarkAlone),
    ("japanese-formal", "零壱弐参四伍六七八九", "拾百阡", "", "マイナス", "、", Longhand::Whole),
    ("korean-hangul-formal", "영일이삼사오육칠팔구", "십백천", "만억", "마이너스 ", ", ", Longhand::Whole),
    ("korean-hanja-informal", "零一二三四五六七八九", "十百千", "萬億", "마이너스 ", ", ", Longhand::MarkAlone),
    ("korean-hanja-formal", "零壹貳參四五六七八九", "拾百仟", "萬億", "마이너스 ", ", ", Longhand::Whole),
];

#[derive(Clone, Copy, PartialEq)]
enum Longhand {
    /// One 0 for the empty places inside the number; `true`: 10 to 19 begin with their mark.
    Chinese(bool),
    /// No 0, a mark alone for 1 of it, a space between two groups of four digits.
    MarkAlone,
    /// The same, with a digit before every mark.
    Whole,
}

/// `n` in one of CSS Counter Styles 3's styles with an algorithm of their own (the others are the browser's sheet's,
/// `ua.rs`), with the suffix of its marker; None for another name.
fn predefined(n: i32, style: &str) -> Option<(String, &'static str)> {
    match style {
        "ethiopic-numeric" => return Some((if n >= 1 { ethiopic(n) } else { n.to_string() }, "/ ")),
        "hebrew" => return Some((if (1..=999_999).contains(&n) { hebrew(n as u32) } else { n.to_string() }, ". ")),
        "armenian" | "upper-armenian" | "lower-armenian" => {
            let first = if style == "lower-armenian" { 0x0561 } else { 0x0531 };
            return Some((if (1..=99_999_999).contains(&n) { armenian(n as u32, first) } else { n.to_string() }, ". "));
        }
        _ => {}
    }
    let &(_, digits, marks, groups, minus, suffix, kind) = LONGHAND.iter().find(|(name, ..)| *name == style)?;
    if groups.is_empty() && !(-9999..=9999).contains(&n) {
        // (cjk-decimal, the fallback, begins at 0.)
        return Some((numeric(i64::from(n), &CJK_DIGITS).unwrap_or_else(|| n.to_string()), suffix));
    }
    let sign = if n < 0 { minus } else { "" };
    Some((format!("{sign}{}", longhand(n.unsigned_abs(), digits, marks, groups, kind)), suffix))
}

/// A number in a longhand style (`LONGHAND`), four digits at a time. (Chromium 152 writes every value so in Chinese and
/// Korean, where the specification asks for no more than 9999.)
fn longhand(n: u32, digits: &str, marks: &str, groups: &str, kind: Longhand) -> String {
    let [digits, marks, groups] = [digits, marks, groups].map(|text| text.chars().collect::<Vec<char>>());
    if n == 0 {
        return digits[0].to_string();
    }
    let mut text = String::new();
    let mut empty = false;
    for (group, group_weight) in [(2usize, 100_000_000), (1, 10_000), (0, 1)] {
        let value = n / group_weight % 10_000;
        // (One of ten thousands is its mark alone too.)
        let mark_only = kind == Longhand::MarkAlone && group == 1 && value == 1;
        if value > 0 && !text.is_empty() && !matches!(kind, Longhand::Chinese(_)) {
            text.push(' ');
        }
        for (place, weight) in [(3usize, 1000), (2, 100), (1, 10), (0, 1)] {
            let digit = value / weight % 10;
            if digit == 0 {
                empty = !text.is_empty();
                continue;
            }
            if empty && matches!(kind, Longhand::Chinese(_)) {
                text.push(digits[0]);
            }
            empty = false;
            let bare = digit == 1 && place > 0 && (kind == Longhand::MarkAlone || kind == Longhand::Chinese(true) && place == 1 && value < 20);
            if !bare && !mark_only {
                text.push(digits[digit as usize]);
            }
            if place > 0 {
                text.push(marks[place - 1]);
            }
        }
        if group > 0 && value > 0 {
            text.push(groups[group - 1]);
        }
    }
    text
}

/// A number up to 999,999 in Hebrew letters, its thousands before a geresh (Chromium 152; the specification stops at
/// 10,999).
fn hebrew(n: u32) -> String {
    let letter = |letters: &str, at: u32| at.checked_sub(1).and_then(|at| letters.chars().nth(at as usize));
    let under_thousand = |n: u32, text: &mut String| {
        (0..n / 400).for_each(|_| text.push('ת'));
        text.extend(letter("קרש", n % 400 / 100));
        match n % 100 {
            // (9 and 6, 9 and 7: with a 10 they would begin the name of God.)
            15 => text.push_str("טו"),
            16 => text.push_str("טז"),
            n => text.extend([letter("יכלמנסעפצ", n / 10), letter("אבגדהוזחט", n % 10)].into_iter().flatten()),
        }
    };
    let mut text = String::new();
    if n >= 1000 {
        under_thousand(n / 1000, &mut text);
        text.push('׳');
    }
    under_thousand(n % 1000, &mut text);
    text
}

/// A number up to 99,999,999 in Armenian letters from `first`, its ten thousands with a circumflex on each (Chromium
/// 152; the specification stops at 9999).
fn armenian(n: u32, first: u32) -> String {
    let mut text = String::new();
    for (value, circumflex) in [(n / 10_000, true), (n % 10_000, false)] {
        for (place, weight) in [(3, 1000), (2, 100), (1, 10), (0, 1)] {
            let digit = value / weight % 10;
            if digit > 0 {
                text.extend(char::from_u32(first + place * 9 + digit - 1));
                text.extend(circumflex.then_some('\u{302}'));
            }
        }
    }
    text
}

/// A number from 1 in Ethiopic numerals (§7.2): two digits at a time, a mark of hundreds or of ten thousands after each.
fn ethiopic(n: i32) -> String {
    let mark = |base: u32, digit: i32| char::from_u32(base + digit as u32 - 1).unwrap_or_default();
    if n == 1 {
        return "፩".into();
    }
    let mut groups = Vec::new();
    let mut rest = n;
    while rest > 0 {
        groups.push(rest % 100);
        rest /= 100;
    }
    let mut text = String::new();
    for (index, &value) in groups.iter().enumerate().rev() {
        let bare = value == 0 || value == 1 && (index + 1 == groups.len() || index % 2 == 1);
        if !bare {
            if value >= 10 {
                text.push(mark(0x1372, value / 10));
            }
            if value % 10 > 0 {
                text.push(mark(0x1369, value % 10));
            }
        }
        if index % 2 == 1 {
            if value != 0 {
                text.push('፻');
            }
        } else if index > 0 {
            text.push('፼');
        }
    }
    text
}
