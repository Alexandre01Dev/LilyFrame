//! CSS read as the CSS Syntax specification does in what matters for a cascade, ported from the C#
//! `Css/CssParser.cs`: comments removed, strings and parentheses respected, blocks matched, a rule that does not parse
//! dropped up to where the browser resumes, CSS nesting flattened.

/// A declaration as written: the property (lower case; a custom property keeps its case), the value as written.
#[derive(Clone, Debug, PartialEq)]
pub struct Declaration {
    pub property: String,
    pub value: String,
    pub important: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Rule {
    /// A style rule: its selector list as written and its declarations.
    Style { selectors: String, declarations: Vec<Declaration> },
    /// A conditional or layer block: `@media`, `@supports`, `@layer name { }` and the like.
    Block { name: String, prelude: String, rules: Vec<Rule> },
    /// An at-rule without a block, or one whose block holds no style rules (`@page`, `@counter-style`…).
    At { name: String, prelude: String },
    /// `@font-face`: its descriptors (font-family, src, font-weight, font-style), a site's own font.
    FontFace { declarations: Vec<Declaration> },
    /// `@counter-style`: its name (the prelude) and its descriptors, read as declarations (the C# CssCounterStyleRule).
    CounterStyle { name: String, descriptors: Vec<Declaration> },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stylesheet {
    pub rules: Vec<Rule>,
}

/// How deep rules nest (grouping rules, CSS nesting) and selectors (:is(), :not()…, `selector::MAX_NESTING`): a block nested
/// deeper is dropped whole. Blink 158 has no such bound but a stack of 8 MiB; none of the corpus nests past 6, and 1,500
/// nested @media overflowed the compiler's stack (the C# CssParser's MaxNesting).
pub const MAX_NESTING: usize = 64;

/// At-rules whose block holds rules, as a stylesheet does.
const GROUPING_RULES: &[&str] = &["media", "supports", "layer", "container", "scope", "starting-style", "document", "-moz-document"];

pub fn parse_stylesheet(css: &str) -> Stylesheet {
    let text = strip_comments(css);
    let mut i = 0;
    Stylesheet { rules: parse_rules(&text, &mut i, false, 0) }
}

/// The declarations of a block or a `style` attribute, in order.
pub fn parse_declarations(block: &str) -> Vec<Declaration> {
    declarations(&strip_comments(block))
}

fn is_name_byte(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'-' || c == b'_'
}

fn parse_rules(s: &str, i: &mut usize, nested: bool, depth: usize) -> Vec<Rule> {
    let b = s.as_bytes();
    let mut rules = Vec::new();
    loop {
        skip_whitespace_and_cdo(s, i);
        if *i >= b.len() {
            break;
        }
        if b[*i] == b'}' {
            *i += 1;
            if nested {
                break;
            }
            continue;
        }
        if b[*i] == b'@' {
            *i += 1;
            let start = *i;
            while *i < b.len() && is_name_byte(b[*i]) {
                *i += 1;
            }
            let name = s[start..*i].lower_invariant();
            let end = find(s, *i, b'{', b';');
            let prelude = s[*i..end.min(b.len())].trim().to_string();
            if end >= b.len() || b[end] == b';' || b[end] == b'}' {
                // A statement, or a rule cut short by the end of its block.
                *i = if end < b.len() && b[end] == b';' { end + 1 } else { end };
                rules.push(Rule::At { name, prelude });
                continue;
            }
            *i = end + 1;
            // @keyframes: its keyframes as style rules whose selectors are their offsets (from, to, 50%).
            if GROUPING_RULES.contains(&name.as_str()) || name == "keyframes" || name == "-webkit-keyframes" {
                if depth + 1 >= MAX_NESTING {
                    *i = block_end(s, *i);
                    continue;
                }
                let inner = parse_rules(s, i, true, depth + 1);
                rules.push(Rule::Block { name, prelude, rules: inner });
            } else if name == "font-face" {
                let end = block_end(s, *i);
                let close = if end > *i && b[end - 1] == b'}' { end - 1 } else { end };
                rules.push(Rule::FontFace { declarations: declarations(&s[*i..close]) });
                *i = end;
            } else if name == "counter-style" {
                // Its descriptors (system, symbols, prefix, suffix…), read as declarations.
                let end = block_end(s, *i);
                let close = if end > *i && b[end - 1] == b'}' { end - 1 } else { end };
                rules.push(Rule::CounterStyle { name: prelude, descriptors: declarations(&s[*i..close]) });
                *i = end;
            } else {
                *i = block_end(s, *i);
                rules.push(Rule::At { name, prelude });
            }
            continue;
        }
        let brace = find(s, *i, b'{', 0);
        if brace >= b.len() || b[brace] == b'}' {
            // A prelude without a block: dropped, as the browser drops it.
            *i = if brace >= b.len() { b.len() } else { brace + if nested { 0 } else { 1 } };
            continue;
        }
        let selectors = s[*i..brace].trim().to_string();
        let end = block_end(s, brace + 1);
        // An unclosed block runs to the end of the sheet.
        let content_end = if end > brace + 1 && b[end - 1] == b'}' { end - 1 } else { end };
        let body = &s[brace + 1..content_end];
        *i = end;
        // CSS nesting (CSS Nesting 1): the rules in its block flattened after it; at the top level, & is :root.
        let selectors = if nested { selectors } else { top_level(&selectors) };
        style_rule(&selectors, body, &mut rules, depth);
    }
    rules
}

/// A style rule and the rules nested in its block, flattened in order (see the C# `StyleRule`).
fn style_rule(selectors: &str, body: &str, into: &mut Vec<Rule>, depth: usize) {
    let b = body.as_bytes();
    let mut run: Vec<Declaration> = Vec::new();
    let mut first = true;
    let flush = |run: &mut Vec<Declaration>, first: &mut bool, into: &mut Vec<Rule>| {
        if run.is_empty() && !*first {
            return;
        }
        into.push(Rule::Style { selectors: selectors.to_string(), declarations: std::mem::take(run) });
        *first = false;
    };
    let mut i = 0;
    while i < b.len() {
        let end = find(body, i, b';', b'{');
        if end < b.len() && b[end] == b'{' {
            let prelude = body[i..end].trim();
            let block = block_end(body, end + 1);
            let content_end = if block > end + 1 && b[block - 1] == b'}' { block - 1 } else { block };
            let inner = &body[end + 1..content_end];
            i = block;
            flush(&mut run, &mut first, into);
            // A block nested too deep: dropped (MAX_NESTING).
            if depth + 1 >= MAX_NESTING {
                continue;
            }
            if let Some(rest) = prelude.strip_prefix('@') {
                let at = rest.bytes().position(|c| !is_name_byte(c)).unwrap_or(rest.len());
                let name = rest[..at].lower_invariant();
                let after = rest[at..].trim().to_string();
                if GROUPING_RULES.contains(&name.as_str()) {
                    let mut nested = Vec::new();
                    style_rule(selectors, inner, &mut nested, depth + 1);
                    into.push(Rule::Block { name, prelude: after, rules: nested });
                } else {
                    into.push(Rule::At { name, prelude: after });
                }
            } else if !prelude.is_empty() {
                style_rule(&nest(selectors, prelude), inner, into, depth + 1);
            }
            continue;
        }
        let declaration = &body[i..end.min(b.len())];
        i = end + 1;
        if let Some(parsed) = parse_declaration(declaration) {
            run.push(parsed);
        }
    }
    flush(&mut run, &mut first, into);
}

/// A nested rule's selectors made absolute: & is the parent (:is() of a list), a selector without & is under it.
fn nest(parent: &str, nested: &str) -> String {
    let own = if split(parent).len() > 1 { format!(":is({parent})") } else { parent.to_string() };
    split(nested)
        .iter()
        .map(|selector| if selector.contains('&') { replace_ampersand(selector, &own) } else { format!("{own} {selector}") })
        .collect::<Vec<_>>()
        .join(", ")
}

/// A top-level rule's &: the scoping root, :root in a stylesheet.
fn top_level(selectors: &str) -> String {
    if selectors.contains('&') { replace_ampersand(selectors, ":root") } else { selectors.to_string() }
}

/// & outside strings and attribute selectors replaced.
fn replace_ampersand(selector: &str, by: &str) -> String {
    let b = selector.as_bytes();
    let mut result = String::with_capacity(selector.len() + by.len());
    let mut depth = 0i32;
    let mut i = 0;
    let mut copied = 0;
    while i < b.len() {
        let c = b[i];
        if c == b'"' || c == b'\'' {
            let end = string_end(selector, i).min(b.len() - 1);
            i = end + 1;
            continue;
        }
        if c == b'[' {
            depth += 1;
        } else if c == b']' {
            depth = (depth - 1).max(0);
        }
        if c == b'&' && depth == 0 {
            result.push_str(&selector[copied..i]);
            result.push_str(by);
            copied = i + 1;
        }
        i += 1;
    }
    result.push_str(&selector[copied..]);
    result
}

/// A selector list cut at its commas outside parentheses, brackets and strings.
pub fn split(list: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut start = 0;
    while start <= list.len() {
        let comma = find(list, start, b',', 0);
        parts.push(list[start..comma.min(list.len())].trim().to_string());
        if comma >= list.len() {
            break;
        }
        start = comma + 1;
    }
    parts.retain(|p| !p.is_empty());
    parts
}

/// One declaration (property: value [!important]); None when it is not one.
fn parse_declaration(declaration: &str) -> Option<Declaration> {
    let colon = find(declaration, 0, b':', 0);
    if colon >= declaration.len() {
        return None;
    }
    let mut property = declaration[..colon].trim().to_string();
    if property.is_empty() {
        return None;
    }
    if !property.starts_with("--") {
        property = property.lower_invariant();
    }
    let mut value = declaration[colon + 1..].trim();
    let mut important = false;
    if let Some(bang) = value.rfind('!') {
        if value[bang + 1..].trim().eq_ignore_ascii_case("important") {
            important = true;
            value = value[..bang].trim_end();
        }
    }
    Some(Declaration { property, value: value.to_string(), important })
}

fn declarations(body: &str) -> Vec<Declaration> {
    let b = body.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let end = find(body, i, b';', b'{');
        if end < b.len() && b[end] == b'{' {
            // A nested rule: CSS nesting, skipped here.
            i = block_end(body, end + 1);
            continue;
        }
        let declaration = &body[i..end.min(b.len())];
        i = end + 1;
        if let Some(parsed) = parse_declaration(declaration) {
            out.push(parsed);
        }
    }
    out
}

/// The index of the first `a` or `b` at this nesting level (or a closing `}`), else the length. `b` 0: none.
pub fn find(s: &str, mut i: usize, a: u8, b2: u8) -> usize {
    let b = s.as_bytes();
    let mut depth = 0i32;
    while i < b.len() {
        let c = b[i];
        if c == b'"' || c == b'\'' {
            i = string_end(s, i) + 1;
            continue;
        }
        if c == b'\\' {
            i += 2;
            continue;
        }
        if c == b'(' || c == b'[' {
            depth += 1;
        } else if c == b')' || c == b']' {
            depth = (depth - 1).max(0);
        } else if depth == 0 && (c == a || (b2 != 0 && c == b2)) {
            return i;
        } else if depth == 0 && c == b'}' {
            return i;
        }
        i += 1;
    }
    b.len()
}

/// The index just past the `}` closing a block whose content starts at `i`.
pub fn block_end(s: &str, mut i: usize) -> usize {
    let b = s.as_bytes();
    let mut depth = 1;
    while i < b.len() {
        let c = b[i];
        if c == b'"' || c == b'\'' {
            i = string_end(s, i);
        } else if c == b'\\' {
            i += 1;
        } else if c == b'{' {
            depth += 1;
        } else if c == b'}' {
            depth -= 1;
            if depth == 0 {
                return i + 1;
            }
        }
        i += 1;
    }
    b.len()
}

/// The index of the quote (or line feed) ending the string starting at `start`, else the length.
pub fn string_end(s: &str, start: usize) -> usize {
    let b = s.as_bytes();
    let quote = b[start];
    let mut i = start + 1;
    while i < b.len() {
        if b[i] == b'\\' {
            i += 1;
        } else if b[i] == quote || b[i] == b'\n' {
            return i;
        }
        i += 1;
    }
    b.len()
}

fn skip_whitespace_and_cdo(s: &str, i: &mut usize) {
    while *i < s.len() {
        let rest = &s[*i..];
        let c = rest.chars().next().unwrap();
        if c.is_whitespace() {
            *i += c.len_utf8();
        } else if rest.starts_with("<!--") {
            *i += 4;
        } else if rest.starts_with("-->") {
            *i += 3;
        } else {
            break;
        }
    }
}

/// The text without its comments; a comment inside a string is text.
pub fn strip_comments(css: &str) -> String {
    if !css.contains("/*") {
        return css.to_string();
    }
    let b = css.as_bytes();
    let mut text: Vec<u8> = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b'"' || c == b'\'' {
            let end = string_end(css, i);
            text.extend_from_slice(&b[i..(end + 1).min(b.len())]);
            i = end;
        } else if c == b'/' && i + 1 < b.len() && b[i + 1] == b'*' {
            let end = css[i + 2..].find("*/").map(|p| p + i + 2);
            i = match end {
                Some(e) => e + 1,
                None => b.len(),
            };
            text.push(b' ');
        } else {
            text.push(c);
        }
        i += 1;
    }
    String::from_utf8(text).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nesting_flattens() {
        let sheet = parse_stylesheet("a, b { color: red; &:hover { color: blue } .c { x: y } z: w !important } @media (x) { p { q: r } }");
        let selectors: Vec<String> = sheet
            .rules
            .iter()
            .filter_map(|r| match r {
                Rule::Style { selectors, .. } => Some(selectors.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(selectors, ["a, b", ":is(a, b):hover", ":is(a, b) .c", "a, b"]);
        let Rule::Style { declarations, .. } = &sheet.rules[3] else { panic!() };
        assert!(declarations[0].important);
        assert!(matches!(&sheet.rules[4], Rule::Block { name, .. } if name == "media"));
    }

    #[test]
    fn strings_and_comments() {
        let d = parse_declarations("background: url(\"a;b\") /* c; */; content: '/*x*/'");
        assert_eq!(d.len(), 2);
        assert_eq!(d[0].value, "url(\"a;b\")");
        assert_eq!(d[1].value, "'/*x*/'");
    }
}
use crate::casing::InvariantCase;
