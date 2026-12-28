//! CSS read as the CSS Syntax specification does in what matters for a cascade, ported from the C#
//! `Css/CssParser.cs`: comments removed, strings and parentheses respected, blocks matched, a rule that does not parse
//! dropped up to where the browser resumes, CSS nesting flattened.

pub(crate) mod prepared;

/// A declaration as written: the property (lower case; a custom property keeps its case), the value as written.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Declaration {
    pub property: String,
    pub value: String,
    pub important: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Rule {
    /// A style rule: its selector list as written and its declarations.
    Style { selectors: String, declarations: Vec<Declaration> },
    /// A conditional or layer block: `@media`, `@supports`, `@layer name { }` and the like. An `@function` too.
    Block { name: String, prelude: String, rules: Vec<Rule> },
    /// An at-rule without a block, or one whose block holds no style rules (`@page`, `@counter-style`…).
    At { name: String, prelude: String },
    /// `@font-face`: its descriptors (font-family, src, font-weight, font-style), a site's own font.
    FontFace { declarations: Vec<Declaration> },
    /// `@counter-style`: its name (the prelude) and its descriptors, read as declarations (the C# CssCounterStyleRule).
    CounterStyle { name: String, descriptors: Vec<Declaration> },
    /// `@property`: the custom property it registers (the prelude) and its descriptors (syntax, inherits,
    /// initial-value), read as declarations.
    Property { name: String, descriptors: Vec<Declaration> },
    /// `@position-try`: its name (the prelude) and its declarations (CSS Anchor Positioning 1 §5.3).
    PositionTry { name: String, declarations: Vec<Declaration> },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stylesheet {
    pub rules: Vec<Rule>,
}

/// How deep rules nest (grouping rules, CSS nesting) and selectors (:is(), :not()…, `selector::MAX_NESTING`): a block nested
/// deeper is dropped whole. Blink 158 has no such bound but a stack of 8 MiB; none of the corpus nests past 6, and 1,500
/// nested @media overflowed the compiler's stack (the C# CssParser's MaxNesting).
pub const MAX_NESTING: usize = 64;

/// The longest selector list a nested rule may get once its `&` are replaced by its parent's selectors. A nested rule
/// whose list would be longer is dropped whole, as a block nested too deep is. Each `&` copies the parent, so a few `&`
/// on each of a few levels multiply the length level by level: 353 bytes of nesting reached 507 MB. Blink keeps `&` as a
/// reference to the parent rule and never writes the text out; none of the corpus' nested lists passes 1 KiB.
pub const MAX_NESTED_SELECTOR_LEN: usize = 64 * 1024;

/// The selector text a stylesheet's rules may hold in all, nesting's copies and expansions included: this many bytes,
/// plus `NESTING_BUDGET_PER_BYTE` for each byte of the sheet. A rule that would pass it is dropped. Without it, a list
/// just under `MAX_NESTED_SELECTOR_LEN` copied into each of many nested rules, or each run of declarations between
/// them, still grows with the square of the sheet's size.
pub const NESTING_BUDGET_BASE: usize = 4 * 1024 * 1024;
pub const NESTING_BUDGET_PER_BYTE: usize = 16;

/// What is left of a stylesheet's selector budget, and the room its rules' declarations are gathered in.
struct Budget {
    left: usize,
    refused: bool,
    /// The length of the preludes of the @scope rules around: each selector in them is kept with what those name.
    scopes: usize,
    run: Vec<Declaration>,
}

impl Budget {
    fn for_sheet(css: &str) -> Budget {
        Budget { left: NESTING_BUDGET_BASE.saturating_add(css.len().saturating_mul(NESTING_BUDGET_PER_BYTE)), refused: false, scopes: 0, run: Vec::new() }
    }

    /// Takes `bytes` if they are left; false (and nothing taken) otherwise.
    fn take(&mut self, bytes: usize) -> bool {
        if bytes > self.left {
            self.refused = true;
            return false;
        }
        self.left -= bytes;
        true
    }
}

/// At-rules whose block holds rules, as a stylesheet does.
const GROUPING_RULES: &[&str] = &["media", "supports", "layer", "container", "scope", "starting-style", "document", "-moz-document"];

pub fn parse_stylesheet(css: &str) -> Stylesheet {
    crate::prepared::stylesheet(css, || parse_source(css))
}

pub(crate) fn parse_source(css: &str) -> Stylesheet {
    let text = strip_comments(css);
    let mut i = 0;
    let mut budget = Budget::for_sheet(&text);
    Stylesheet { rules: parse_rules(&text, &mut i, false, 0, &mut budget) }
}

/// Where to cut a sheet's text (its comments taken out) in `pieces` read apart, each near an equal share and just past
/// the end of a block of the sheet itself; fewer when it has too few of them. A guess: `parse_piece` says whether the
/// rules do end there.
pub(crate) fn cuts(text: &str, pieces: usize) -> Vec<usize> {
    let b = text.as_bytes();
    let mut at: Vec<usize> = Vec::with_capacity(pieces);
    let mut i = 0;
    while at.len() + 1 < pieces {
        while i < b.len() && !SCANNED[b[i] as usize] {
            i += 1;
        }
        match b.get(i) {
            None => break,
            Some(b'"' | b'\'') => i = string_end(text, i) + 1,
            Some(b'\\') => i += 2,
            Some(b'{') => {
                i = block_end(text, i + 1);
                let last = at.last().copied().unwrap_or(0);
                if i - last >= (b.len() - last) / (pieces - at.len()) && i < b.len() {
                    at.push(i);
                }
            }
            Some(_) => i += 1,
        }
    }
    at
}

/// The rules of `text` from `from` to `to`, two of its `cuts` (or its ends), with the `share`th part of its budget; None
/// when that was not enough or when no rule ends at `to`: the whole is then read at once, as the text says it.
pub(crate) fn parse_piece(text: &str, from: usize, to: usize, share: usize) -> Option<Vec<Rule>> {
    let mut budget = Budget::for_sheet(text);
    budget.left /= share.max(1);
    let mut i = from;
    let rules = parse_rules_to(text, &mut i, to, false, 0, &mut budget);
    (!budget.refused && i == to).then_some(rules)
}

/// The declarations of a block or a `style` attribute, in order.
pub fn parse_declarations(block: &str) -> Vec<Declaration> {
    crate::prepared::inline(block, || declarations(&strip_comments(block)))
}

fn is_name_byte(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'-' || c == b'_'
}

fn parse_rules(s: &str, i: &mut usize, nested: bool, depth: usize, budget: &mut Budget) -> Vec<Rule> {
    parse_rules_to(s, i, s.len(), nested, depth, budget)
}

/// `parse_rules` up to `to`, or to the end of the first rule that goes past it.
fn parse_rules_to(s: &str, i: &mut usize, to: usize, nested: bool, depth: usize, budget: &mut Budget) -> Vec<Rule> {
    let b = s.as_bytes();
    let mut rules = Vec::new();
    while *i < to || to == b.len() {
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
            if let Some(rule) = at_rule(s, i, depth, budget) {
                rules.push(rule);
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
        style_rule(Some(&selectors), body, &mut rules, depth, budget);
    }
    rules
}

/// An at-rule from just past its `@`, `i` left past it: a statement, a grouping rule (or @keyframes) with its rules,
/// an @font-face or an @counter-style with its descriptors, or another with its block skipped. None for a grouping rule
/// nested too deep (MAX_NESTING), its block dropped.
fn at_rule(s: &str, i: &mut usize, depth: usize, budget: &mut Budget) -> Option<Rule> {
    let b = s.as_bytes();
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
        return Some(Rule::At { name, prelude });
    }
    *i = end + 1;
    // @keyframes: its keyframes as style rules whose selectors are their offsets (from, to, 50%).
    if GROUPING_RULES.contains(&name.as_str()) || name == "keyframes" || name == "-webkit-keyframes" {
        if depth + 1 >= MAX_NESTING {
            *i = block_end(s, *i);
            return None;
        }
        if name == "scope" {
            let end = block_end(s, *i);
            let close = if end > *i && b[end - 1] == b'}' { end - 1 } else { end };
            let inner = &s[*i..close];
            *i = end;
            return scope_rule(None, &prelude, inner, depth, budget);
        }
        let inner = parse_rules(s, i, true, depth + 1, budget);
        return Some(Rule::Block { name, prelude, rules: inner });
    }
    Some(match name.as_str() {
        "font-face" => Rule::FontFace { declarations: descriptors(s, i) },
        // The names a page gives a family's alternates (CSS Fonts 4 §6.9), as descriptors of the family: a rule of the
        // same kind, told by them (`FEATURE_VALUES`).
        "font-feature-values" => {
            let end = block_end(s, *i);
            let close = if end > *i && b[end - 1] == b'}' { end - 1 } else { end };
            let declarations = feature_values(&prelude, &s[*i..close]);
            *i = end;
            Rule::FontFace { declarations }
        }
        // Its descriptors (system, symbols, prefix, suffix…), read as declarations.
        "counter-style" => Rule::CounterStyle { name: prelude, descriptors: descriptors(s, i) },
        "position-try" => Rule::PositionTry { name: prelude, declarations: descriptors(s, i) },
        "property" => Rule::Property { name: prelude, descriptors: descriptors(s, i) },
        // (Its descriptors under a name no custom property has: CSS View Transitions 2 §2.2.)
        "view-transition" if prelude.trim().is_empty() => Rule::Property { name: VIEW_TRANSITION_RULE.into(), descriptors: descriptors(s, i) },
        // (Its declarations, and its conditional rules with theirs: CSS Mixins 1 §2.)
        "function" if depth + 1 < MAX_NESTING => {
            let end = block_end(s, *i);
            let close = if end > *i && b[end - 1] == b'}' { end - 1 } else { end };
            let mut rules = Vec::new();
            style_rule(None, &s[*i..close], &mut rules, depth + 1, budget);
            *i = end;
            Rule::Block { name, prelude, rules }
        }
        _ => {
            *i = block_end(s, *i);
            Rule::At { name, prelude }
        }
    })
}

/// The name an @view-transition rule is kept under, among the @property rules.
pub const VIEW_TRANSITION_RULE: &str = "@view-transition";

/// What the descriptors of an @font-feature-values rule start with, before the kind of alternates each names.
pub const FEATURE_VALUES: &str = "-lily-feature-";

/// An @font-feature-values rule's families and names: `@styleset { nice-l: 2 }` is `-lily-feature-styleset: nice-l 2`.
fn feature_values(families: &str, body: &str) -> Vec<Declaration> {
    let b = body.as_bytes();
    let mut out = vec![Declaration { property: "font-family".into(), value: families.to_string(), important: false }];
    let mut i = 0;
    while i < b.len() {
        let brace = find(body, i, b'{', b'{');
        if brace >= b.len() {
            break;
        }
        let end = block_end(body, brace + 1);
        let close = if end > brace + 1 && b[end - 1] == b'}' { end - 1 } else { end };
        let kind = body[i..brace].trim().trim_start_matches('@').to_ascii_lowercase();
        for named in declarations(&body[brace + 1..close]) {
            out.push(Declaration { property: format!("{FEATURE_VALUES}{kind}"), value: format!("{} {}", named.property, named.value), important: false });
        }
        i = end.max(brace + 1);
    }
    out
}

/// The declarations of the block from `i` (past its `{`), `i` left past its end.
fn descriptors(s: &str, i: &mut usize) -> Vec<Declaration> {
    let b = s.as_bytes();
    let end = block_end(s, *i);
    let close = if end > *i && b[end - 1] == b'}' { end - 1 } else { end };
    let read = declarations(&s[*i..close]);
    *i = end;
    read
}

/// What `&` is in an @scope rule, and its own declarations are for (CSS Cascade 6 §2.5.2): the scoping root, without
/// specificity. What the declarations of an @function rule are for too: nothing else is in it.
pub(crate) const SCOPING_ROOT: &str = ":where(:scope)";

/// An @scope rule (CSS Cascade 6 §2.5) in a style rule of the selectors `parent` or in none: its prelude, any `&` in it
/// made absolute, and its rules. None when the prelude is not one: the rule is dropped.
fn scope_rule(parent: Option<&str>, prelude: &str, body: &str, depth: usize, budget: &mut Budget) -> Option<Rule> {
    let (start, end) = scope_prelude(prelude)?;
    let own = parent.map_or(SCOPING_ROOT.to_string(), |p| if split(p).len() > 1 { format!(":is({p})") } else { p.to_string() });
    let mut absolute = String::new();
    if let Some(start) = start {
        if !budget.take(start.len() + ampersands(start).len() * own.len()) {
            return None;
        }
        absolute = format!("({})", replace_ampersand(start, &own));
    }
    if let Some(end) = end {
        absolute += &format!("{}to ({})", if absolute.is_empty() { "" } else { " " }, nest_in_scope(end, budget)?);
    }
    let mut rules = Vec::new();
    let around = budget.scopes;
    budget.scopes += absolute.len();
    style_rule(None, body, &mut rules, depth + 1, budget);
    budget.scopes = around;
    Some(Rule::Block { name: "scope".into(), prelude: absolute, rules })
}

/// The selectors of an @scope rule's prelude, `(<scope-start>)? [to (<scope-end>)]?`; None for anything else.
pub fn scope_prelude(prelude: &str) -> Option<(Option<&str>, Option<&str>)> {
    fn group(s: &str) -> Option<(&str, &str)> {
        let b = s.as_bytes();
        let (mut i, mut depth) = (0, 0);
        while i < b.len() {
            match b[i] {
                b'"' | b'\'' => i = string_end(s, i),
                b'\\' => i += 1,
                b'(' | b'[' => depth += 1,
                b')' | b']' if depth > 1 => depth -= 1,
                b')' => {
                    let inner = s[1..i].trim();
                    return (!inner.is_empty()).then(|| (inner, s[i + 1..].trim_start()));
                }
                _ => {}
            }
            i += 1;
        }
        None
    }
    let rest = prelude.trim();
    let (start, rest) = if rest.starts_with('(') { group(rest).map(|(s, rest)| (Some(s), rest))? } else { (None, rest) };
    if rest.is_empty() {
        return Some((start, None));
    }
    let after = rest.get(..2).filter(|to| to.eq_ignore_ascii_case("to")).map(|_| rest[2..].trim_start())?;
    let (end, rest) = after.starts_with('(').then(|| group(after))??;
    rest.is_empty().then_some((start, Some(end)))
}

/// The selectors of a rule in an @scope rule, or of its end: `&` is the scoping root, one starting with a combinator is
/// relative to it, and the others may name what is above it (CSS Cascade 6 §2.5.2). None past the budget.
fn nest_in_scope(selectors: &str, budget: &mut Budget) -> Option<String> {
    let selectors = split(selectors);
    let length = selectors.iter().map(|s| s.len() + 10 + ampersands(s).len() * SCOPING_ROOT.len()).sum();
    if length > MAX_NESTED_SELECTOR_LEN || !budget.take(length) {
        return None;
    }
    let absolute = |s: &String| {
        let s = s.trim();
        let relative = matches!(s.as_bytes().first(), Some(b'>' | b'+' | b'~'));
        let s = replace_ampersand(s, SCOPING_ROOT);
        if relative { format!(":scope {s}") } else { s }
    };
    Some(selectors.iter().map(absolute).collect::<Vec<_>>().join(", "))
}

/// A style rule and the rules nested in its block, flattened in order (see the C# `StyleRule`); `parent` its selectors,
/// None for the block of an @scope rule.
fn style_rule(parent: Option<&str>, body: &str, into: &mut Vec<Rule>, depth: usize, budget: &mut Budget) {
    let selectors = parent.unwrap_or(SCOPING_ROOT);
    let b = body.as_bytes();
    // (Without a declaration, a style rule is one all the same, for its place in the sheet; an @scope rule is none.)
    let mut first = parent.is_some();
    // Each run of declarations is a rule with its own copy of the selectors, paid from the budget: past it, dropped.
    // (Gathered in the budget's own room, each rule's then of its exact size.)
    let flush = |first: &mut bool, into: &mut Vec<Rule>, budget: &mut Budget| {
        if budget.run.is_empty() && !*first {
            return;
        }
        *first = false;
        let scoped = if budget.scopes == 0 { 0 } else { budget.scopes * (1 + selectors.bytes().filter(|&c| c == b',').count()) };
        if !budget.take(selectors.len() + scoped) {
            budget.run.clear();
            return;
        }
        into.push(Rule::Style { selectors: selectors.to_string(), declarations: budget.run.drain(..).collect() });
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
            flush(&mut first, into, budget);
            // A block nested too deep: dropped (MAX_NESTING).
            if depth + 1 < MAX_NESTING {
                nested_rule(parent, prelude, inner, into, depth, budget);
            }
            continue;
        }
        let declaration = &body[i..end.min(b.len())];
        i = end + 1;
        if let Some(parsed) = parse_declaration(declaration) {
            budget.run.push(parsed);
        }
    }
    flush(&mut first, into, budget);
}

/// A block nested in a style rule's (`parent`'s; None an @scope rule's): a grouping at-rule holding the same selectors'
/// declarations, another at-rule, or a nested style rule, its selectors made absolute.
fn nested_rule(parent: Option<&str>, prelude: &str, inner: &str, into: &mut Vec<Rule>, depth: usize, budget: &mut Budget) {
    if let Some(rest) = prelude.strip_prefix('@') {
        let at = rest.bytes().position(|c| !is_name_byte(c)).unwrap_or(rest.len());
        let name = rest[..at].lower_invariant();
        let after = rest[at..].trim().to_string();
        if name == "scope" {
            into.extend(scope_rule(parent, &after, inner, depth, budget));
        } else if GROUPING_RULES.contains(&name.as_str()) {
            let mut nested = Vec::new();
            style_rule(parent, inner, &mut nested, depth + 1, budget);
            into.push(Rule::Block { name, prelude: after, rules: nested });
        } else if parent.is_none() {
            // (@keyframes, @font-face… as at the top of the sheet: they are not scoped.)
            into.extend(at_rule(&format!("{name} {after}{{{inner}}}"), &mut 0, depth, budget));
        } else {
            into.push(Rule::At { name, prelude: after });
        }
    } else if !prelude.is_empty() {
        // A list that would be too long, or past the sheet's budget: the rule dropped (MAX_NESTED_SELECTOR_LEN).
        let selectors = match parent {
            Some(parent) => nest(parent, prelude, budget),
            None => nest_in_scope(prelude, budget),
        };
        if let Some(selectors) = selectors {
            style_rule(Some(&selectors), inner, into, depth + 1, budget);
        }
    }
}

/// A nested rule's selectors made absolute: & is the parent (:is() of a list), a selector without & is under it.
/// None when the list would be longer than `MAX_NESTED_SELECTOR_LEN` or than what is left of the budget: its length is
/// counted before anything is built, so a list that would not fit is never allocated.
fn nest(parent: &str, nested: &str, budget: &mut Budget) -> Option<String> {
    let own = if split(parent).len() > 1 { format!(":is({parent})") } else { parent.to_string() };
    let selectors = split(nested);
    let mut length = 0usize;
    for (n, selector) in selectors.iter().enumerate() {
        // As built below: a selector with a nesting & is not put under the parent; one whose only & is in a string or
        // an attribute selector has none, and is.
        let ampersands = ampersands(selector).len();
        let one = if ampersands > 0 {
            (selector.len() - ampersands).checked_add(ampersands.checked_mul(own.len())?)?
        } else {
            own.len() + 1 + selector.len()
        };
        length = length.checked_add(one)?.checked_add(if n > 0 { 2 } else { 0 })?;
        if length > MAX_NESTED_SELECTOR_LEN {
            return None;
        }
    }
    if !budget.take(length) {
        return None;
    }
    Some(
        selectors
            .iter()
            .map(|selector| if ampersands(selector).is_empty() { format!("{own} {selector}") } else { replace_ampersand(selector, &own) })
            .collect::<Vec<_>>()
            .join(", "),
    )
}

/// A top-level rule's &: the scoping root, :root in a stylesheet.
fn top_level(selectors: &str) -> String {
    if selectors.contains('&') { replace_ampersand(selectors, ":root") } else { selectors.to_string() }
}

/// & outside strings and attribute selectors replaced.
fn replace_ampersand(selector: &str, by: &str) -> String {
    let at = ampersands(selector);
    let mut result = String::with_capacity(selector.len() - at.len() + at.len() * by.len());
    let mut copied = 0;
    for i in at {
        result.push_str(&selector[copied..i]);
        result.push_str(by);
        copied = i + 1;
    }
    result.push_str(&selector[copied..]);
    result
}

/// Where the & outside strings and attribute selectors are, in order.
fn ampersands(selector: &str) -> Vec<usize> {
    let b = selector.as_bytes();
    let mut at = Vec::new();
    let mut depth = 0i32;
    let mut i = 0;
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
            at.push(i);
        }
        i += 1;
    }
    at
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
    const IMPORTANT: usize = "important".len();
    if value.len() > IMPORTANT && value.as_bytes()[value.len() - IMPORTANT..].eq_ignore_ascii_case(b"important") {
        if let Some(before) = value[..value.len() - IMPORTANT].trim_end().strip_suffix('!') {
            important = true;
            value = before.trim_end();
        }
    }
    // (A custom property's value is what the page wrote; unicode-range's `U+0-7F` is one token.)
    let value = if property.starts_with("--") || property == "unicode-range" { value.to_string() } else { separated(value).into_owned() };
    if let Some(standard) = crate::old_names::standard(&property) {
        let value = crate::old_names::value(&property, &value)?.into_owned();
        return Some(Declaration { property: standard.to_string(), value, important });
    }
    // (What only the prefixed name of a property takes, written with its own.)
    if crate::grammar::WIDER_ONCE.contains(&property.as_str())
        && !crate::compiler::has_substitution(&value)
        && crate::grammar::takes(&property, &value.lower_invariant()) == Some(false)
    {
        return None;
    }
    Some(Declaration { property, value, important })
}

/// `value` with a space between two tokens that touch, as minified style sheets write them: `5%0`, `solid#fff`,
/// `calc(1px)solid`, `url(a.png)no-repeat`, `var(--x)var(--y)`, `1.5"Arial"`, `[a]20px`, `.5em.8em` (CSS Syntax 3 §4
/// reads two tokens in each). What reads a value cuts it at its spaces.
pub(crate) fn separated(value: &str) -> std::borrow::Cow<'_, str> {
    #[derive(Clone, Copy, PartialEq)]
    enum Last {
        Nothing,
        Name,
        Number,
        /// A percentage, a string, a hash, a closed function or bracket: no letter after it belongs to it.
        Closed,
    }
    let b = value.as_bytes();
    let starts_name = |i: usize| match b.get(i) {
        Some(b'-') => matches!(b.get(i + 1), Some(b'-' | b'_' | b'\\' | b'a'..=b'z' | b'A'..=b'Z' | 0x80..)),
        Some(b'_' | b'\\' | b'a'..=b'z' | b'A'..=b'Z' | 0x80..) => true,
        _ => false,
    };
    let name_end = |mut i: usize| {
        while let Some(&c) = b.get(i) {
            match c {
                b'\\' => i += 2,
                0x80.. => i += 1,
                _ if is_name_byte(c) => i += 1,
                _ => break,
            }
        }
        i.min(b.len())
    };
    let digit = |i: usize| b.get(i).is_some_and(u8::is_ascii_digit);
    let mut out = String::new();
    let (mut copied, mut i, mut depth, mut last) = (0, 0, 0usize, Last::Nothing);
    while i < b.len() {
        let c = b[i];
        let signed = matches!(c, b'+' | b'-');
        let start = i;
        let digits = i + usize::from(signed);
        let (touches, next) = if digit(digits) || (b.get(digits) == Some(&b'.') && digit(digits + 1)) {
            i = digits;
            while digit(i) {
                i += 1;
            }
            if b.get(i) == Some(&b'.') && digit(i + 1) {
                i += 1;
                while digit(i) {
                    i += 1;
                }
            }
            // (`1e3`; `1em` has a unit.)
            if matches!(b.get(i), Some(b'e' | b'E')) && (digit(i + 1) || (matches!(b.get(i + 1), Some(b'+' | b'-')) && digit(i + 2))) {
                i += 2;
                while digit(i) {
                    i += 1;
                }
            }
            let kind = if b.get(i) == Some(&b'%') {
                i += 1;
                Last::Closed
            } else {
                if starts_name(i) {
                    i = name_end(i);
                }
                Last::Number
            };
            // (A sum's operator without its spaces is an error to keep: `calc(100%-20px)`.)
            (matches!(last, Last::Number | Last::Closed) && (!signed || depth == 0), kind)
        } else if starts_name(i) {
            i = name_end(i);
            if b.get(i) == Some(&b'(') && value[start..i].eq_ignore_ascii_case("url") {
                let inside = i + 1 + value[i + 1..].len() - value[i + 1..].trim_start().len();
                if !matches!(b.get(inside), Some(b'"' | b'\'')) {
                    while i < b.len() && b[i] != b')' {
                        i += if b[i] == b'\\' { 2 } else { 1 };
                    }
                    i = (i + 1).min(b.len());
                    (last == Last::Closed, Last::Closed)
                } else {
                    (last == Last::Closed, Last::Name)
                }
            } else {
                (last == Last::Closed, Last::Name)
            }
        } else {
            i += 1;
            match c {
                b'"' | b'\'' => {
                    i = (string_end(value, start) + 1).min(b.len());
                    (last != Last::Nothing, Last::Closed)
                }
                b'#' if name_end(i) > i => {
                    i = name_end(i);
                    (last != Last::Nothing, Last::Closed)
                }
                b'[' => (last != Last::Nothing, Last::Nothing),
                b'(' => {
                    depth += 1;
                    (false, Last::Nothing)
                }
                b')' | b']' => {
                    depth = depth.saturating_sub(usize::from(c == b')'));
                    (false, Last::Closed)
                }
                _ => (false, Last::Nothing),
            }
        };
        if touches {
            out.push_str(&value[copied..start]);
            out.push(' ');
            copied = start;
        }
        last = next;
    }
    if copied == 0 {
        return value.into();
    }
    out.push_str(&value[copied..]);
    out.into()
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

/// The bytes `find`, `block_end` and `cuts` stop at; what is between them they pass over.
static SCANNED: [bool; 256] = {
    let mut table = [false; 256];
    let bytes = b"\"'\\()[]{};:,";
    let mut i = 0;
    while i < bytes.len() {
        table[bytes[i] as usize] = true;
        i += 1;
    }
    table
};

/// The index of the first `a` or `b` at this nesting level (or a closing `}`), else the length. `b` 0: none. (Both of
/// `SCANNED`.)
pub fn find(s: &str, mut i: usize, a: u8, b2: u8) -> usize {
    let b = s.as_bytes();
    debug_assert!(SCANNED[a as usize] && (b2 == 0 || SCANNED[b2 as usize]));
    let mut depth = 0i32;
    while i < b.len() {
        let c = b[i];
        if !SCANNED[c as usize] {
            i += 1;
            continue;
        }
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
        if !SCANNED[c as usize] {
            i += 1;
            continue;
        }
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
            // (The white space after a code point's digits is the escape's, a line feed too: CSS Syntax 3 §4.3.7.)
            let digits = b.iter().skip(i).take(6).take_while(|c| c.is_ascii_hexdigit()).count();
            if digits > 0 {
                i += digits - 1 + usize::from(b.get(i + digits).is_some_and(u8::is_ascii_whitespace));
            }
        } else if b[i] == quote || b[i] == b'\n' {
            return i;
        }
        i += 1;
    }
    b.len()
}

/// Whether a style sheet's text ends right after a rule's block, no string, comment or block left open: what is added
/// after it then reads as it would alone (`Cascade::add_all`).
pub(crate) fn ends_between_rules(css: &str) -> bool {
    let b = css.as_bytes();
    let (mut depth, mut nested, mut last, mut i) = (0usize, 0usize, b'}', 0);
    while i < b.len() {
        let c = b[i];
        match c {
            b'"' | b'\'' => {
                i = string_end(css, i);
                if i >= b.len() {
                    return false;
                }
            }
            b'/' if b.get(i + 1) == Some(&b'*') => match css[i + 2..].find("*/") {
                Some(end) => {
                    i += end + 4;
                    continue;
                }
                None => return false,
            },
            b'\\' => i += 1,
            // (A bracket left open in a prelude takes what follows with it.)
            b'(' | b'[' if depth == 0 => nested += 1,
            b')' | b']' if depth == 0 => nested = nested.saturating_sub(1),
            b'{' if nested > 0 => return false,
            b'{' => depth += 1,
            b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
        if !c.is_ascii_whitespace() {
            last = c;
        }
        i += 1;
    }
    (depth, nested, last) == (0, 0, b'}')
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
    fn tokens_that_touch_are_read_apart() {
        for (written, read) in [
            ("4px solid#08f", "4px solid #08f"),
            ("calc(2*2px)solid red", "calc(2*2px) solid red"),
            ("10px 5%0 0", "10px 5% 0 0"),
            ("50%-5px", "50% -5px"),
            ("url(a.png)no-repeat#8cf", "url(a.png) no-repeat #8cf"),
            ("url( data:image/png;base64,a#b\\)c'd )50%50%", "url( data:image/png;base64,a#b\\)c'd ) 50% 50%"),
            ("url(\"a.png\")0 0/20px", "url(\"a.png\") 0 0/20px"),
            ("linear-gradient(red 5%,blue 50%60%)0 0", "linear-gradient(red 5%,blue 50% 60%) 0 0"),
            ("0 0 9px#000,0 0 1px rgb(1 2 3)inset", "0 0 9px #000,0 0 1px rgb(1 2 3) inset"),
            ("700 20px/1.5\"Arial\",'a b'", "700 20px/1.5 \"Arial\",'a b'"),
            ("[a]20px[b c]30px", "[a] 20px [b c] 30px"),
            ("\"a b\"\"c d\"", "\"a b\" \"c d\""),
            ("translate(-50%,0)rotate(3deg)", "translate(-50%,0) rotate(3deg)"),
            ("var(--x)var(--y)", "var(--x) var(--y)"),
            ("var(--x)px", "var(--x) px"),
            (".5em.8em", ".5em .8em"),
            ("1.5.5", "1.5 .5"),
            ("red#0f0 blue", "red #0f0 blue"),
            ("attr(a)\"é\"attr(b)", "attr(a) \"é\" attr(b)"),
        ] {
            assert_eq!(separated(written), read, "{written}");
            assert_eq!(separated(read), read, "{read}");
            assert_eq!(parse_declarations(&format!("a:{written}"))[0].value, read, "{written}");
        }
        for one in [
            "1px solid red", "-1px-2px", "1e3px", "1e-3px", "1E+3", "1em", "calc(100% - 20px)", "calc(100%-20px)", "calc(-1*var(--a))", "calc(1px*(2 + 3))",
            "url(a)", "url(a b", "#fff", "a\\31 b", "élan", "progid:DXImageTransform.Microsoft.gradient(startColorstr='#80000000',endColorstr='#80000000')",
            "alpha(opacity=50)", "\"5%0\"", "3/1", "10px/1.5 a,b", "-webkit-box", "--x", "U+26", "50%/2px", "", "+.5px", "5%", "min(10px,5%)", "@a", "1px,2px",
        ] {
            assert_eq!(separated(one), one);
        }
        let kept = parse_declarations("--a:5%0;unicode-range:U+0-7F,U+4??;--b:var(--a)px");
        assert_eq!(kept.iter().map(|d| d.value.as_str()).collect::<Vec<_>>(), ["5%0", "U+0-7F,U+4??", "var(--a)px"]);
    }

    #[test]
    fn scope_rules_are_relative_to_their_root() {
        fn show(rules: &[Rule], out: &mut Vec<String>) {
            for rule in rules {
                match rule {
                    Rule::Style { selectors, declarations } => out.push(format!("{selectors} {}", declarations.len())),
                    Rule::Block { name, prelude, rules } => {
                        out.push(format!("@{name} {prelude}"));
                        show(rules, out);
                    }
                    _ => out.push("at".into()),
                }
            }
        }
        let read = |css: &str| {
            let mut out = Vec::new();
            show(&parse_stylesheet(css).rules, &mut out);
            out
        };
        assert_eq!(read("@scope (.a) to (> .b, .c) { .d {x:y} > .e {x:y} & .f {x:y} :scope {x:y} }"), [
            "@scope (.a) to (:scope > .b, .c)", ".d 1", ":scope > .e 1", ":where(:scope) .f 1", ":scope 1",
        ]);
        assert_eq!(read("@scope { x:y; @media print { x:y; .a { .b {x:y} } } }"), ["@scope ", ":where(:scope) 1", "@media print", ":where(:scope) 1", ".a 0", ".a .b 1"]);
        // In a style rule: & in the prelude is the rule's, in the block the root.
        assert_eq!(read(".a, .b { @scope (& > .c) { & {x:y} } }"), [".a, .b 0", "@scope (:is(.a, .b) > .c)", ":where(:scope) 1"]);
        assert_eq!(read("@scope (.a:not([x=')'])) TO (.b) { @keyframes k { to {x:y} } }"), ["@scope (.a:not([x=')'])) to (.b)", "@keyframes k", "to 1"]);
        for wrong in ["@scope () {.a{x:y}}", "@scope .a {.a{x:y}}", "@scope (.a) .b {.a{x:y}}", "@scope (.a) to {.a{x:y}}", "@scope (.a) to (.b) c {.a{x:y}}"] {
            assert!(read(wrong).is_empty(), "{wrong}");
        }
        assert_eq!(read("@scope () {.a{x:y}} .z {x:y}"), [".z 1"]);
    }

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

    fn budget_of(left: usize) -> Budget {
        Budget { left, refused: false, scopes: 0, run: Vec::new() }
    }

    /// A sheet read in pieces is the sheet read whole, or it says that it cannot be.
    #[test]
    fn a_sheet_cut_in_pieces_reads_the_same() {
        let whole = |css: &str| {
            let mut i = 0;
            parse_rules(css, &mut i, false, 0, &mut Budget::for_sheet(css))
        };
        let in_pieces = |css: &str, pieces: usize| {
            let cuts = cuts(css, pieces);
            let ends = cuts.iter().copied().chain([css.len()]);
            let starts = [0].into_iter().chain(cuts.iter().copied());
            let read: Option<Vec<Vec<Rule>>> = starts.zip(ends).map(|(from, to)| parse_piece(css, from, to, pieces)).collect();
            (cuts.len() + 1, read.map(|r| r.into_iter().flatten().collect::<Vec<Rule>>()))
        };
        let regular = "a{b:c}@media (x:y){d{e:f}g{h:i}}@font-face{font-family:x;src:url(a)}.j,.k:is(.l,.m){n:o;&:hover{p:q}}@layer z;".repeat(12);
        for pieces in 1..6 {
            let (cut, read) = in_pieces(&regular, pieces);
            assert_eq!(cut, pieces);
            assert_eq!(format!("{:?}", read.unwrap()), format!("{:?}", whole(&regular)));
        }
        // What a page may write wrong: strings and braces left open, a brace too many, escapes, a rule without a block.
        for odd in [
            "", "}", "a{b:c", "}a{b:c}}d{e:f}", "a{b:'}'}d{e:\"{\"}", "@media x{a}b{c:d}}e{f:g}", "a\\{b{c:d}e{f:g}", "a(b{c:d}e)f{g:h}i{j:k}", "@import url(a{b);c{d:e}f{g:h}",
            "a[b='{']{c:d}e{f:g}", "é{b:c}\u{a0}è{d:e} <!-- f{g:h} --> i{j:k}", "@x{a{b:c}}d{e:f}@media y{@media z{a{b:c}}}g{h:i}", "a;b{c:d}e{f:g}", "a{b:c;d}e{f:g}h",
        ] {
            for text in [odd.to_string(), format!("{odd} x{{y:z}} {odd}"), format!("{regular}{odd}{regular}")] {
                for pieces in 2..5 {
                    if let Some(read) = in_pieces(&text, pieces).1 {
                        assert_eq!(format!("{read:?}"), format!("{:?}", whole(&text)), "{text}");
                    }
                }
            }
        }
        // A share of the budget that does not do: not read in pieces.
        let dear = format!(".abc{{{}{{x:y}}}}", "&".repeat(16384)).repeat(64);
        assert!(in_pieces(&dear, 4).1.is_none_or(|read| format!("{read:?}") == format!("{:?}", whole(&dear))));
    }

    #[test]
    fn important_is_read_at_the_end_only() {
        for (written, value, important) in [
            ("a:b!important", "b", true), ("a:b ! IMPORTANT ", "b", true), ("a:!important", "", true), ("a:b important", "b important", false),
            ("a:b!importan", "b!importan", false), ("a:'!'b", "'!' b", false), ("a:!!important", "!", true), ("a:é!important", "é", true), ("a:éimportant", "éimportant", false),
        ] {
            let read = parse_declaration(written).unwrap();
            assert_eq!((read.value.as_str(), read.important), (value, important), "{written}");
        }
    }

    #[test]
    fn the_budget_pays_for_what_it_holds_and_refuses_past_its_end() {
        let mut budget = budget_of(10);
        assert!(budget.take(4));
        assert!(budget.take(6));
        assert!(!budget.take(1));
        assert!(budget.take(0));
        // A refusal takes nothing.
        let mut budget = budget_of(5);
        assert!(!budget.take(6));
        assert!(budget.take(5));
        assert_eq!(Budget::for_sheet("").left, 4_194_304);
        assert_eq!(Budget::for_sheet("abcd").left, 4_194_304 + 4 * 16);
    }

    fn style_lengths(css: &str) -> Vec<usize> {
        parse_stylesheet(css)
            .rules
            .iter()
            .filter_map(|r| match r {
                Rule::Style { selectors, .. } => Some(selectors.len()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_nested_list_is_kept_up_to_its_bound() {
        // ".a" with 8 & a level: 2 * 8^k bytes at level k; 2 * 8^5 = 65,536 is the bound, 2 * 8^6 is past it.
        let tower = format!(".a{{{}x:y{}", "&&&&&&&&{".repeat(8), "}".repeat(9));
        assert_eq!(style_lengths(&tower), [2, 16, 128, 1024, 8192, 65536]);
        assert_eq!(style_lengths(&format!(".abc{{{}{{x:y}}}}", "&".repeat(16384))), [4, 65536]);
        assert_eq!(style_lengths(&format!(".abc{{{}b{{x:y}}}}", "&".repeat(16384))), [4]);
        // Under the parent (no &): parent, a space, the selector; a list's items joined by ", ".
        assert_eq!(nest("a", "b, & c", &mut budget_of(100)).as_deref(), Some("a b, a c"));
        assert_eq!(nest("a, b", "&.c", &mut budget_of(100)).as_deref(), Some(":is(a, b).c"));
        // A & only in an attribute value or a string is not a nesting selector: under the parent, its length counted so.
        let mut budget = budget_of(14);
        assert_eq!(nest("a", "[x='&']", &mut budget).as_deref(), Some("a [x='&']"));
        assert_eq!(budget.left, 5);
        assert_eq!(nest("a", "[x=\"&\"]&", &mut budget_of(100)).as_deref(), Some("[x=\"&\"]a"));
        // The length is counted exactly: "a b, a c" is 8 bytes, so a budget of 8 is enough and 7 is not.
        let mut budget = budget_of(8);
        assert!(nest("a", "b, & c", &mut budget).is_some());
        assert_eq!(budget.left, 0);
        assert!(nest("a", "b, & c", &mut budget_of(7)).is_none());
        assert_eq!(ampersands("&[x='&'] \"&\" &"), [0, 13]);
    }

    #[test]
    fn copies_of_the_selectors_between_runs_are_paid_until_the_budget_ends() {
        // Each run of declarations is a rule with its own copy of its selectors, and a nested list is paid when it is
        // built and again when its rule copies it: ".long" (5), ".long x" built (7) and copied (7) make 19 bytes.
        let kept = |left: usize| {
            let mut rules = Vec::new();
            let mut budget = budget_of(left);
            style_rule(Some(".long"), "a:b; x{} c:d; y{} e:f", &mut rules, 0, &mut budget);
            let selectors: Vec<String> = rules
                .iter()
                .filter_map(|r| match r {
                    Rule::Style { selectors, .. } => Some(selectors.clone()),
                    _ => None,
                })
                .collect();
            (selectors, budget.left)
        };
        // 19: the first run and x; the budget is then spent, and the second run, y and the third are dropped.
        assert_eq!(kept(19), (vec![".long".to_string(), ".long x".to_string()], 0));
        // 18: x's list is built (7 of the 13 left) but its copy (7 more) is refused, so x is dropped; the second run
        // still fits (5 of the 6 left), y and the third run do not.
        assert_eq!(kept(18), (vec![".long".to_string(), ".long".to_string()], 1));
        // Enough for all: three runs of ".long" and both nested rules.
        assert_eq!(kept(100).0, [".long", ".long x", ".long", ".long y", ".long"]);
    }

    fn decl(property: &str, value: &str) -> Declaration {
        Declaration { property: property.to_string(), value: value.to_string(), important: false }
    }

    fn style(selectors: &str, declarations: &[(&str, &str)]) -> Rule {
        Rule::Style { selectors: selectors.to_string(), declarations: declarations.iter().map(|(p, v)| decl(p, v)).collect() }
    }

    fn at(name: &str, prelude: &str) -> Rule {
        Rule::At { name: name.to_string(), prelude: prelude.to_string() }
    }

    fn block(name: &str, prelude: &str, rules: Vec<Rule>) -> Rule {
        Rule::Block { name: name.to_string(), prelude: prelude.to_string(), rules }
    }

    fn rules(css: &str) -> Vec<Rule> {
        parse_stylesheet(css).rules
    }

    #[test]
    fn an_at_rule_name_is_letters_digits_hyphens_and_underscores_in_lower_case() {
        assert_eq!(rules("@font-face { font-family: f }"), [Rule::FontFace { declarations: vec![decl("font-family", "f")] }]);
        assert_eq!(rules("@-webkit-keyframes k { to { a: b } }"), [block("-webkit-keyframes", "k", vec![style("to", &[("a", "b")])])]);
        assert_eq!(rules("@x_9-y z;"), [at("x_9-y", "z")]);
        assert_eq!(rules("@MEDIA (x) { p { q: r } }"), [block("media", "(x)", vec![style("p", &[("q", "r")])])]);
    }

    #[test]
    fn an_at_rule_statement_ends_at_its_semicolon_its_block_s_end_or_the_sheet_s_end() {
        assert_eq!(rules("@import url(a.css); a { b: c }"), [at("import", "url(a.css)"), style("a", &[("b", "c")])]);
        // Cut short by the end of its block: the block still ends there.
        assert_eq!(
            rules("@media (x) { @import y } a { b: c }"),
            [block("media", "(x)", vec![at("import", "y")]), style("a", &[("b", "c")])]
        );
        // Cut short by the end of the sheet, with or without a prelude.
        assert_eq!(rules("@import x"), [at("import", "x")]);
        assert_eq!(rules("a { b: c } @charset"), [style("a", &[("b", "c")]), at("charset", "")]);
    }

    #[test]
    fn grouping_rules_and_keyframes_hold_rules_and_other_blocks_keep_their_name_and_prelude() {
        assert_eq!(
            rules("@keyframes k { from { a: b } 50% { a: c } } p { q: r }"),
            [block("keyframes", "k", vec![style("from", &[("a", "b")]), style("50%", &[("a", "c")])]), style("p", &[("q", "r")])]
        );
        assert_eq!(rules("@page :first { margin: 0 } a { b: c }"), [at("page", ":first"), style("a", &[("b", "c")])]);
        assert_eq!(
            rules("@counter-style thumbs { system: cyclic; symbols: x } a { b: c }"),
            [
                Rule::CounterStyle { name: "thumbs".to_string(), descriptors: vec![decl("system", "cyclic"), decl("symbols", "x")] },
                style("a", &[("b", "c")])
            ]
        );
        assert_eq!(
            rules("@font-face { font-family: f; src: url(f.woff) } a { b: c }"),
            [Rule::FontFace { declarations: vec![decl("font-family", "f"), decl("src", "url(f.woff)")] }, style("a", &[("b", "c")])]
        );
    }

    #[test]
    fn a_block_ends_at_its_brace_even_inside_parentheses_or_at_the_end_of_the_sheet() {
        // block_end ignores parentheses, so the `}` after `f(x` closes the block; the body stops before it.
        let font_face = |value: &str| Rule::FontFace { declarations: vec![decl("font-family", value)] };
        let counter_style = |value: &str| Rule::CounterStyle { name: "c".to_string(), descriptors: vec![decl("system", value)] };
        assert_eq!(rules("@font-face { font-family: f(x }"), [font_face("f(x")]);
        assert_eq!(rules("@font-face { font-family: x"), [font_face("x")]);
        assert_eq!(rules("@counter-style c { system: f(x }"), [counter_style("f(x")]);
        assert_eq!(rules("@counter-style c { system: x"), [counter_style("x")]);
        assert_eq!(rules("a { b: f(x }"), [style("a", &[("b", "f(x")])]);
        assert_eq!(rules("a { b: c"), [style("a", &[("b", "c")])]);
    }

    #[test]
    fn a_prelude_without_a_block_a_stray_brace_or_a_rule_without_selectors_does_not_stop_the_sheet() {
        assert!(rules("a").is_empty());
        // A prelude ending in a two-byte space before a stray `}`.
        assert!(rules("a\u{a0}}").is_empty());
        assert_eq!(rules("} a { b: c }"), [style("a", &[("b", "c")])]);
        // In a block, a prelude without a block ends at the block's end.
        assert_eq!(rules("@media (x) { a } b { c: d }"), [block("media", "(x)", vec![]), style("b", &[("c", "d")])]);
        // A rule without selectors at the start of the sheet.
        assert_eq!(rules("{ a: b } c { d: e }").last(), Some(&style("c", &[("d", "e")])));
    }

    #[test]
    fn grouping_rules_nest_up_to_max_nesting() {
        // How many grouping rules are kept one in another, and what the innermost holds: 63 @media hold their style
        // rule; in 64, the innermost is dropped whole.
        fn innermost(css: &str) -> (usize, Vec<Rule>) {
            let mut levels = 0;
            let mut rules = parse_stylesheet(css).rules;
            while let [Rule::Block { rules: inner, .. }] = rules.as_slice() {
                levels += 1;
                rules = inner.clone();
            }
            (levels, rules)
        }
        let nested = |n: usize| format!("{}p {{ q: r }}{}", "@media a { ".repeat(n), "}".repeat(n));
        assert_eq!(innermost(&nested(MAX_NESTING - 1)), (MAX_NESTING - 1, vec![style("p", &[("q", "r")])]));
        assert_eq!(innermost(&nested(MAX_NESTING)), (MAX_NESTING - 1, vec![]));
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
