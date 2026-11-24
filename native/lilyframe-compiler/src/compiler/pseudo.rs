//! `::before` and `::after`, and CSS counters (the C# `HtmlCssCompiler.PseudoElements.cs`).

use crate::casing::InvariantCase;
use super::build::{align_of, FILL_MARKER};
use super::compute::expand;
use super::{lower_invariant, Compilation};
use crate::computed::Computed;
use crate::css_parser::Declaration;
use crate::html::ElementId;
use crate::node::{Node, NodeId};
use crate::ui::*;
use crate::values::{collapse, collapse_in_line};
use std::collections::HashSet;

/// A counter (CSS Lists 3 §4): its name, its value, and the element whose end ends its scope.
#[derive(Clone, Debug)]
pub struct Counter {
    pub name: String,
    pub scope_end: ElementId,
    pub value: i32,
}

/// `int.TryParse(s, NumberStyles.AllowLeadingSign)`.
fn signed(s: &str) -> Option<i32> {
    let digits = s.strip_prefix(['+', '-']).unwrap_or(s);
    if digits.is_empty() || !digits.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    s.parse::<i32>().ok()
}

impl Compilation {
    /// The box CSS generates for `::before` or `::after` (see the C# `Generated`); None when there is no box.
    pub(crate) fn generated(&mut self, element: ElementId, which: &str, c: &Computed, own: &mut HashSet<String>, paint: &mut HashSet<String>) -> Option<NodeId> {
        let all = self.pseudo_of.get(&element)?;
        let declarations: Vec<Declaration> = all.iter().filter(|p| p.0 == which).map(|p| (*p.1.declaration).clone()).collect();
        let content = declarations.iter().rev().find(|d| d.property == "content")?;
        let mut value = content.value.trim().to_string();
        if value.to_ascii_lowercase().contains("var(") {
            value = self.substitute(&value, &c.custom, 0).unwrap_or_else(|| "none".into());
        }
        if matches!(lower_invariant(&value).as_str(), "none" | "normal" | "initial" | "unset" | "inherit" | "revert" | "revert-layer") {
            return None;
        }
        let mut sink = HashSet::new();
        let mut not_drawn = HashSet::new();
        let mut p = Computed::inherit(c);
        let expanded = expand(declarations.clone(), &mut sink, &mut self.warnings);
        self.apply_declarations(&mut p, c, &expanded, &mut sink, &mut not_drawn, false);
        if p.display == "none" {
            return None;
        }
        // Its counters: ::before's now, ::after's once the element's children are done.
        let counted = value.to_ascii_lowercase().contains("counter");
        let late = which == "after";
        if !late {
            self.apply_counters(element, &p);
        }
        let text = if late && counted { Some(String::new()) } else { self.content(element, &value, &mut sink) };
        // A table with no content (a clearfix's " "): a box of its own formatting context, shrunk to nothing.
        let empty_table = declarations.iter().rev().find(|d| d.property == "display").map(|d| lower_invariant(d.value.trim())).as_deref()
            == Some("table")
            && collapse(text.as_deref().unwrap_or("")).is_empty();
        if empty_table {
            p.display = "flow-root".into();
        }
        let best_effort = self.options.best_effort;
        let mut style = self.finish(&mut p, c, false, &format!("::{which}"), &mut sink, best_effort);
        if empty_table && style.width.unit == UiLengthUnit::Auto {
            style.width = UiLength::Zero;
        }
        let backdrop = self.backdrop(&p, &mut not_drawn);
        self.finish_paint(&mut style, &p, &mut not_drawn, backdrop.is_some());
        style.text_align = align_of(&p.text_align, &p.direction);
        let shadows = p.box_shadows.as_ref().filter(|a| !a.is_empty()).map(|all| {
            all.iter().map(|s| crate::node::Shadow { rgba: Some(s.rgba.unwrap_or(p.color)), ..s.clone() }).collect::<Vec<_>>()
        });
        if shadows.is_some() && style.rgba & 0xFF == 0 {
            style.rgba = FILL_MARKER;
        }
        let mut node = Node::new(style);
        node.name = Some(format!("::{which}"));
        node.background = backdrop.map(Box::new);
        node.shadows = shadows;
        node.radii_percent = p.radii_percent;
        node.z_index = p.z_index;
        node.strut = Some(Box::new(self.strut_of(&p)));
        node.cursor = p.cursor.clone().unwrap_or_default();
        node.no_pointer = p.pointer_none || !p.visible;
        let node = self.tree.add_node(node);
        self.add_generated_text(node, text.as_deref().unwrap_or(""), &p, &mut sink);
        if late {
            self.pending_after = Some((node, p.clone(), if counted { Some(value.clone()) } else { None }));
        }
        own.extend(sink.iter().map(|reason| format!("{reason} (::{which})")));
        paint.extend(not_drawn);
        Some(node)
    }

    /// A generated box's text leaf, when its text is not empty once collapsed.
    pub(crate) fn add_generated_text(&mut self, node: NodeId, text: &str, p: &Computed, sink: &mut HashSet<String>) {
        let collapsed = collapse(text);
        if collapsed.is_empty() {
            return;
        }
        self.check_text(p, sink);
        let flows = matches!(self.tree[node].style.display, UiDisplay::Inline | UiDisplay::InlineBlock | UiDisplay::Block | UiDisplay::FlowRoot);
        let shown = if flows { collapse_in_line(text) } else { collapsed };
        let leaf = self.text_leaf(&shown, p);
        self.tree.add(node, &[leaf]);
    }

    /// Drops the counters whose scope ended before `at`.
    pub(crate) fn prune_counters(&mut self, at: ElementId) {
        let dom = &self.dom;
        self.counters.retain(|counter| {
            let mut e = Some(at);
            while let Some(x) = e {
                if x == counter.scope_end {
                    return true;
                }
                e = dom[x].parent;
            }
            false
        });
    }

    /// An element's (or pseudo-element's) counter-reset, then counter-increment, then counter-set.
    pub(crate) fn apply_counters(&mut self, scope_end: ElementId, c: &Computed) {
        for (name, value) in counter_pairs(c.counter_reset.as_deref(), 0) {
            if let Some(at) = self.counters.iter().rposition(|k| k.name == name) {
                if self.counters[at].scope_end == scope_end {
                    self.counters.remove(at);
                }
            }
            self.counters.push(Counter { name, scope_end, value });
        }
        for (name, value) in counter_pairs(c.counter_increment.as_deref(), 1) {
            let at = self.innermost(&name, scope_end);
            self.counters[at].value = self.counters[at].value.wrapping_add(value);
        }
        for (name, value) in counter_pairs(c.counter_set.as_deref(), 0) {
            let at = self.innermost(&name, scope_end);
            self.counters[at].value = value;
        }
    }

    fn innermost(&mut self, name: &str, scope_end: ElementId) -> usize {
        if let Some(at) = self.counters.iter().rposition(|k| k.name == name) {
            return at;
        }
        self.counters.push(Counter { name: name.to_string(), scope_end, value: 0 });
        self.counters.len() - 1
    }

    /// counter(name[, style]) or counters(name, "separator"[, style]): the counters in scope; None when not readable.
    fn counter_function(&self, token: &str) -> Option<String> {
        let open = token.find('(')?;
        let all = token[..open].eq_ignore_ascii_case("counters");
        let b = token.as_bytes();
        let mut args: Vec<String> = Vec::new();
        let mut depth = 0;
        let mut start = open + 1;
        let mut i = open + 1;
        while i < b.len() - 1 {
            let ch = b[i];
            if ch == b'"' || ch == b'\'' {
                i = match b[i + 1..].iter().position(|&c| c == ch) {
                    Some(e) => i + 1 + e,
                    None => b.len(),
                };
                i += 1;
                continue;
            }
            depth += match ch {
                b'(' => 1,
                b')' => -1,
                _ => 0,
            };
            if ch == b',' && depth == 0 {
                args.push(token[start..i].trim().to_string());
                start = i + 1;
            }
            i += 1;
        }
        args.push(token[start.min(b.len() - 1)..b.len() - 1].trim().to_string());
        let (min, max) = if all { (2, 3) } else { (1, 2) };
        if args.len() < min || args.len() > max || args[0].is_empty() {
            return None;
        }
        let name = &args[0];
        let mut separator = String::new();
        if all {
            let a = args[1].as_bytes();
            if a.len() < 2 || (a[0] != b'"' && a[0] != b'\'') {
                return None;
            }
            read_string(&args[1], 0, &mut separator);
        }
        let style = lower_invariant(if all {
            if args.len() == 3 { &args[2] } else { "decimal" }
        } else if args.len() == 2 {
            &args[1]
        } else {
            "decimal"
        });
        let mut values: Vec<i32> = self.counters.iter().filter(|k| k.name == *name).map(|k| k.value).collect();
        if values.is_empty() {
            values.push(0);
        }
        if !all {
            values = vec![*values.last().unwrap()];
        }
        let mut texts = Vec::new();
        for v in values {
            texts.push(counter_text(v, &style)?);
        }
        Some(texts.join(&separator))
    }

    /// The text of a `content` value: its strings, `attr()`s and counters, in order; what else it holds is refused.
    pub(crate) fn content(&mut self, element: ElementId, value: &str, sink: &mut HashSet<String>) -> Option<String> {
        let b = value.as_bytes();
        let mut text = String::new();
        let mut i = 0;
        while i < b.len() {
            let ch = value[i..].chars().next().unwrap();
            if ch.is_whitespace() {
                i += ch.len_utf8();
                continue;
            }
            if ch == '"' || ch == '\'' {
                i = read_string(value, i, &mut text);
                continue;
            }
            let mut end = i;
            let mut depth = 0;
            while end < b.len() {
                let c = value[end..].chars().next().unwrap();
                if depth == 0 && c.is_whitespace() {
                    break;
                }
                depth += match c {
                    '(' => 1,
                    ')' => -1,
                    _ => 0,
                };
                end += c.len_utf8();
            }
            let token = &value[i..end];
            let lower = lower_invariant(token);
            if lower.starts_with("attr(") && lower.ends_with(')') {
                let name = lower[5..lower.len() - 1].trim().split([' ', ',']).next().unwrap_or("").to_string();
                text.push_str(self.dom[element].attr(&name).unwrap_or(""));
            } else if (lower.starts_with("counter(") || lower.starts_with("counters(")) && lower.ends_with(')') && self.counter_function(token).is_some() {
                text.push_str(&self.counter_function(token).unwrap());
            } else {
                let shown = match lower.find('(') {
                    Some(p) => format!("{}…)", &lower[..p + 1]),
                    None => lower.clone(),
                };
                sink.insert(format!("generated content: {shown}"));
            }
            i = end;
        }
        Some(text)
    }
}

/// "name [integer]? ..." into its pairs (the integer defaulting to `fallback`).
fn counter_pairs(value: Option<&str>, fallback: i32) -> Vec<(String, i32)> {
    let Some(value) = value else { return Vec::new() };
    let tokens: Vec<&str> = value.split([' ', '\t', '\n']).filter(|t| !t.is_empty()).collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let name = tokens[i];
        if signed(name).is_some() {
            i += 1;
            continue;
        }
        let mut amount = fallback;
        if i + 1 < tokens.len() {
            if let Some(n) = signed(tokens[i + 1]) {
                amount = n;
                i += 1;
            }
        }
        out.push((name.to_string(), amount));
        i += 1;
    }
    out
}

/// A counter's value in a counter style (CSS Counter Styles 3's predefined ones); None for a style not known here.
fn counter_text(n: i32, style: &str) -> Option<String> {
    Some(match style {
        "decimal" => n.to_string(),
        "decimal-leading-zero" => {
            if n > -10 && n < 10 {
                if n < 0 { format!("-0{}", -n) } else { format!("0{n}") }
            } else {
                n.to_string()
            }
        }
        "lower-roman" | "upper-roman" => {
            if (1..=3999).contains(&n) {
                if style == "lower-roman" { roman(n).lower_invariant() } else { roman(n) }
            } else {
                n.to_string()
            }
        }
        "lower-alpha" | "lower-latin" => {
            if n >= 1 { alphabetic(n, "abcdefghijklmnopqrstuvwxyz") } else { n.to_string() }
        }
        "upper-alpha" | "upper-latin" => {
            if n >= 1 { alphabetic(n, "ABCDEFGHIJKLMNOPQRSTUVWXYZ") } else { n.to_string() }
        }
        "lower-greek" => {
            if n >= 1 { alphabetic(n, "αβγδεζηθικλμνξοπρστυφχψω") } else { n.to_string() }
        }
        "disc" => "•".into(),
        "circle" => "◦".into(),
        "square" => "▪".into(),
        "none" => String::new(),
        _ => return None,
    })
}

fn roman(mut n: i32) -> String {
    let mut s = String::new();
    for (value, digits) in [(1000, "M"), (900, "CM"), (500, "D"), (400, "CD"), (100, "C"), (90, "XC"), (50, "L"), (40, "XL"), (10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")] {
        while n >= value {
            s.push_str(digits);
            n -= value;
        }
    }
    s
}

fn alphabetic(mut n: i32, letters: &str) -> String {
    let letters: Vec<char> = letters.chars().collect();
    let mut s: Vec<char> = Vec::new();
    while n > 0 {
        n -= 1;
        s.insert(0, letters[n as usize % letters.len()]);
        n /= letters.len() as i32;
    }
    s.into_iter().collect()
}

/// A CSS string from `start` (its quote) into `text`, escapes read; the index after it.
pub fn read_string(value: &str, start: usize, text: &mut String) -> usize {
    let b = value.as_bytes();
    let quote = b[start];
    let mut i = start + 1;
    while i < b.len() && b[i] != quote {
        if b[i] != b'\\' {
            let ch = value[i..].chars().next().unwrap();
            text.push(ch);
            i += ch.len_utf8();
            continue;
        }
        i += 1;
        if i >= b.len() {
            break;
        }
        if matches!(b[i], b'\n' | b'\r' | 0x0C) {
            i += 1;
            continue;
        }
        let mut hex = 0;
        while hex < 6 && i + hex < b.len() && b[i + hex].is_ascii_hexdigit() {
            hex += 1;
        }
        if hex == 0 {
            let ch = value[i..].chars().next().unwrap();
            text.push(ch);
            i += ch.len_utf8();
            continue;
        }
        let code = u32::from_str_radix(&value[i..i + hex], 16).unwrap_or(0);
        text.push(if code == 0 || code > 0x10FFFF || (0xD800..=0xDFFF).contains(&code) { '\u{FFFD}' } else { char::from_u32(code).unwrap() });
        i += hex;
        if let Some(w) = value[i..].chars().next().filter(|c| c.is_whitespace()) {
            i += w.len_utf8();
        }
    }
    i + 1
}
