//! The two substitutions that are more than a text put in place of another (`apply::expand`): `if()` (CSS Values 5 §8),
//! which chooses among several, and a call of the page's own `@function` (CSS Mixins 1). Edge 159's answers, probed.

use super::apply::{closing, expand, has_substitution, holds_address, spend, Declared, Expansion, Outside, Reader};
use crate::cascade::{container_condition, CONTAINER_MARK};
use crate::computed::{CustomProperties, CustomValue, CustomValues, Taint};
use crate::css_parser::{Rule, SCOPING_ROOT};
use crate::number::parse_double;
use crate::registered::Syntax;
use std::rc::Rc;

/// The page's functions by name, each name's from the weakest to the strongest (its layer's place, then its own).
pub(crate) type Functions = crate::fast::HashMap<String, Vec<Rc<Function>>>;

/// An `@function` rule.
#[derive(Debug, PartialEq)]
pub(crate) struct Function {
    parameters: Vec<Parameter>,
    returns: Syntax,
    body: Vec<Said>,
    /// The media queries of the rules around it: it is there only where each holds. (An @container rule around it asks
    /// nothing: Edge 159.)
    conditions: Rc<[String]>,
    pub layer: Rc<[i32]>,
    /// What a call costs of what a pass may substitute, whatever it gives (`apply::spend`).
    cost: usize,
}

#[derive(Debug, PartialEq)]
struct Parameter {
    name: Rc<str>,
    syntax: Syntax,
    default: Option<String>,
}

/// A declaration of a function's body: a custom property of its own, or its `result`.
#[derive(Debug, PartialEq)]
struct Said {
    name: Rc<str>,
    value: String,
    conditions: Rc<[String]>,
}

const RESULT: &str = "result";

impl Function {
    /// The rule `@function <prelude> { <rules> }`, and its name; None when it is not one: it is dropped.
    pub fn read(prelude: &str, rules: &[Rule], conditions: &Rc<[String]>, layer: &Rc<[i32]>) -> Option<(String, Function)> {
        let open = prelude.find('(')?;
        let name = &prelude[..open];
        if !is_custom_name(name) {
            return None;
        }
        let close = closing(prelude.as_bytes(), open)?;
        let mut parameters: Vec<Parameter> = Vec::new();
        let given = prelude[open + 1..close].trim();
        if !given.is_empty() {
            for one in parts(given, b',') {
                let one = one.trim();
                let end = one.find(|c: char| c.is_whitespace() || matches!(c, ':' | '<')).unwrap_or(one.len());
                let (own, rest) = one.split_at(end);
                let mut sides = parts(rest, b':').into_iter();
                let syntax = type_of(sides.next().unwrap_or(""))?;
                let default = sides.next().map(|_| rest[parts(rest, b':')[0].len() + 1..].trim().to_string());
                if !is_custom_name(own) || parameters.iter().any(|p| *p.name == *own) {
                    return None;
                }
                parameters.push(Parameter { name: own.into(), syntax, default });
            }
        }
        let after = prelude[close + 1..].trim();
        let returns = match after.get(..7) {
            Some(word) if word.eq_ignore_ascii_case("returns") => type_of(&after[7..]).filter(|_| after.len() > 7)?,
            _ if after.is_empty() => Syntax(None),
            _ => return None,
        };
        let mut body = Vec::new();
        said(rules, &Rc::from([]), &mut body);
        let cost = 64 + body.iter().map(|s| s.value.len()).sum::<usize>();
        let conditions = if conditions.iter().any(|c| c.starts_with(CONTAINER_MARK)) {
            conditions.iter().filter(|c| !c.starts_with(CONTAINER_MARK)).cloned().collect()
        } else {
            conditions.clone()
        };
        Some((name.to_string(), Function { parameters, returns, body, conditions, layer: layer.clone(), cost }))
    }

    /// What the conditional rules in it ask.
    pub fn queries(&self) -> impl Iterator<Item = &String> {
        self.body.iter().flat_map(|s| s.conditions.iter())
    }

    /// Its values as written, and its parameters' defaults.
    pub fn values(&self) -> impl Iterator<Item = &str> {
        self.body.iter().map(|s| s.value.as_str()).chain(self.parameters.iter().filter_map(|p| p.default.as_deref()))
    }
}

/// The declarations of a function's body, those of its conditional rules with their queries.
fn said(rules: &[Rule], conditions: &Rc<[String]>, into: &mut Vec<Said>) {
    for rule in rules {
        match rule {
            Rule::Style { selectors, declarations } if selectors == SCOPING_ROOT => {
                let own = declarations.iter().filter(|d| d.property == RESULT || d.property.starts_with("--"));
                into.extend(own.map(|d| Said { name: d.property.as_str().into(), value: d.value.clone(), conditions: conditions.clone() }));
            }
            Rule::Block { name, prelude, rules } if name == "media" => {
                said(rules, &conditions.iter().cloned().chain([prelude.clone()]).collect(), into);
            }
            Rule::Block { name, prelude, rules } if name == "container" => {
                said(rules, &conditions.iter().cloned().chain([container_condition(prelude)]).collect(), into);
            }
            Rule::Block { name, prelude, rules } if name == "supports" && crate::cascade::supports(prelude) => said(rules, conditions, into),
            _ => {}
        }
    }
}

/// A `<css-type>`: a syntax's one component, or `type()` of a whole syntax; any value for none.
fn type_of(text: &str) -> Option<Syntax> {
    let text = text.trim();
    if text.is_empty() {
        return Some(Syntax(None));
    }
    let inside = text.get(..5).filter(|t| t.eq_ignore_ascii_case("type(")).and_then(|_| text[5..].strip_suffix(')'));
    match inside {
        Some(syntax) => Syntax::parse(syntax),
        None => Syntax::parse(text).filter(|s| s.0.as_ref().is_some_and(|c| c.len() == 1)),
    }
}

fn is_custom_name(name: &str) -> bool {
    name.len() > 2 && name.starts_with("--") && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'\\' | 0x80..))
}

/// `text` cut at each `by` outside its strings, brackets and blocks.
fn parts(text: &str, by: u8) -> Vec<&str> {
    let b = text.as_bytes();
    let (mut out, mut from, mut depth, mut i) = (Vec::new(), 0, 0usize, 0);
    while i < b.len() {
        match b[i] {
            b'"' | b'\'' => i = crate::css_parser::string_end(text, i),
            b'\\' => i += 1,
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            c if c == by && depth == 0 => {
                out.push(&text[from..i]);
                from = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    out.push(&text[from..]);
    out
}

/// What an `if()` gives, `inside` its parentheses: the value of its first branch whose condition holds. None without one
/// (Chromium: the whole value is invalid), when that value cannot be, or when it is not an `if()`.
pub(super) fn chosen(inside: &str, custom: &CustomProperties, depth: i32, env: &mut Reader, x: &mut Expansion) -> Option<(String, Taint)> {
    let mut asked = Taint::Clean;
    for branch in parts(inside, b';') {
        let condition = parts(branch, b':')[0];
        if condition.len() == branch.len() {
            // (A last `;` with nothing after it.)
            if branch.trim().is_empty() {
                continue;
            }
            return None;
        }
        let value = branch[condition.len() + 1..].trim();
        let condition = condition.trim();
        let holds = condition.eq_ignore_ascii_case("else") || {
            let substituted;
            let condition = if has_substitution(condition) {
                match expand(condition, custom, depth + 1, env, x) {
                    Some((text, taint)) => {
                        asked = asked.max(taint);
                        substituted = text;
                        &substituted
                    }
                    None if x.cycle.is_some() => return None,
                    None => continue,
                }
            } else {
                condition
            };
            let mut asking = Asking { custom, depth: depth + 1, env, x, taint: Taint::Clean };
            let holds = asking.condition(condition, false, 0) == Some(true);
            asked = asked.max(asking.taint);
            holds
        };
        // (A custom property asked of itself: unwound to where its cycle starts.)
        if x.cycle.is_some() {
            return None;
        }
        if holds {
            let (text, taint) = expand(value, custom, depth + 1, env, x)?;
            // (Which address is asked for would say what the attribute is.)
            let taint = if asked != Taint::Clean && holds_address(&text) { Taint::Address } else { taint.max(asked) };
            return Some((text, taint));
        }
    }
    None
}

/// What answers the conditions of an `if()`.
struct Asking<'a, 'r, 'e> {
    custom: &'a CustomProperties,
    depth: i32,
    env: &'a mut Reader<'e>,
    x: &'r mut Expansion,
    taint: Taint,
}

impl Asking<'_, '_, '_> {
    /// A condition of an `if()`, or of a `style()` in it (`style`): `not`, or `and`s, or `or`s of its tests; None when it
    /// holds something unknown that decides it.
    fn condition(&mut self, text: &str, style: bool, nesting: usize) -> Option<bool> {
        if nesting > 32 {
            return None;
        }
        let b = text.as_bytes();
        let (mut i, mut negated, mut or, mut result): (usize, bool, Option<bool>, Option<Option<bool>>) = (0, false, None, None);
        loop {
            while b.get(i).is_some_and(u8::is_ascii_whitespace) {
                i += 1;
            }
            if i >= b.len() {
                break;
            }
            let start = i;
            while b.get(i).is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_')) {
                i += 1;
            }
            let word = text[start..i].to_ascii_lowercase();
            if b.get(i) != Some(&b'(') || matches!(word.as_str(), "and" | "or" | "not") {
                match (word.as_str(), result, or) {
                    ("not", None, _) if !negated => negated = true,
                    ("and", Some(_), None | Some(false)) if !negated => or = Some(false),
                    ("or", Some(_), None | Some(true)) if !negated => or = Some(true),
                    _ => return None,
                }
                continue;
            }
            let end = closing(b, i)?;
            let inside = text[i + 1..end].trim();
            i = end + 1;
            let holds = match word.as_str() {
                "" if style => self.style(inside, nesting + 1),
                "" => self.condition(inside, false, nesting + 1),
                "style" if !style => self.style(inside, nesting + 1),
                "media" if !style => {
                    let whole = inside.starts_with('(') || starts_with_not(inside);
                    let query = if whole { inside.to_string() } else { format!("({inside})") };
                    Some((self.env)(Outside::Media(&query)).is_some())
                }
                "supports" if !style => Some(crate::cascade::supports(&format!("({inside})"))),
                _ => None,
            };
            result = Some(match (result, or) {
                (None, _) => holds.map(|holds| holds != negated),
                (Some(before), Some(or)) => crate::cascade::join_known(or, before, holds),
                (Some(_), None) => return None,
            });
        }
        result?
    }

    /// What a `style()` holds: a condition of its own, or one feature.
    fn style(&mut self, text: &str, nesting: usize) -> Option<bool> {
        if text.starts_with('(') || starts_with_not(text) {
            return self.condition(text, true, nesting);
        }
        let name = parts(text, b':')[0];
        if name.len() < text.len() {
            let wanted = text[name.len() + 1..].trim();
            let name = name.trim();
            // (Of the other properties, none is asked: Chromium.)
            if !is_custom_name(name) {
                return None;
            }
            let own = self.value(name);
            if wanted.eq_ignore_ascii_case("initial") {
                let initial = (self.env)(Outside::Initial(name)).map(|v| v.0);
                return Some(own == initial);
            }
            let mut as_typed = |value: String| (self.env)(Outside::Typed(name, &value)).map_or(value, |v| v.0);
            return Some(own.is_some_and(|own| as_typed(own) == as_typed(wanted.to_string())));
        }
        if is_custom_name(text) {
            return Some(self.value(text).is_some());
        }
        self.range(text)
    }

    /// The element's custom property `name`, as a `var()` gives it.
    fn value(&mut self, name: &str) -> Option<String> {
        let (text, taint) = expand(&format!("var({name})"), self.custom, self.depth, self.env, self.x)?;
        self.taint = self.taint.max(taint);
        Some(text)
    }

    /// `--a > 5`, `1em < --a <= 2em`: two or three quantities of a kind, compared.
    fn range(&mut self, text: &str) -> Option<bool> {
        let b = text.as_bytes();
        let (mut sides, mut signs, mut from, mut depth, mut i) = (Vec::new(), Vec::new(), 0, 0usize, 0);
        while i < b.len() {
            match b[i] {
                b'(' => depth += 1,
                b')' => depth = depth.saturating_sub(1),
                b'<' | b'>' | b'=' if depth == 0 => {
                    let end = i + 1 + usize::from(b[i] != b'=' && b.get(i + 1) == Some(&b'='));
                    sides.push(&text[from..i]);
                    signs.push(&text[i..end]);
                    (from, i) = (end, end);
                    continue;
                }
                _ => {}
            }
            i += 1;
        }
        sides.push(&text[from..]);
        if signs.is_empty() || signs.len() > 2 {
            return None;
        }
        let mut quantities = Vec::with_capacity(3);
        for side in sides {
            let side = side.trim();
            let value = if is_custom_name(side) { self.value(side) } else { Some(side.to_string()) };
            let Some(quantity) = value.and_then(|v| quantity(&in_pixels(&v, self.env)?)) else { return Some(false) };
            quantities.push(quantity);
        }
        let holds = |k: usize| {
            let ((of, a), (other, b)) = (quantities[k], quantities[k + 1]);
            of == other
                && match signs[k] {
                    "<" => a < b,
                    "<=" => a <= b,
                    ">" => a > b,
                    ">=" => a >= b,
                    _ => a == b,
                }
        };
        Some((0..signs.len()).all(holds))
    }
}

/// Whether a `style()` of an @container rule holds for a container of these custom properties (CSS Conditional 5 §3.3);
/// None when it cannot be answered. (`rem` is of 16 px, as in the query's sizes.)
pub(crate) fn style_holds(cascade: &crate::cascade::Cascade, asked: &str, custom: &CustomProperties, font_size: f64) -> Option<bool> {
    let pixels = |number: f64, unit: &str| match unit.to_ascii_lowercase().as_str() {
        "em" => Some(number * font_size),
        "rem" => Some(number * 16.0),
        unit => cascade.media_unit(number, unit),
    };
    let written = |px: f64| format!("{}px", crate::values::format(px));
    let mut env = |from: Outside| {
        let told = match from {
            Outside::Length(number, unit) => pixels(number, unit).map(written),
            Outside::Typed(name, value) => cascade.registered.get(name).and_then(|r| {
                let lengths = crate::values::replace_unit_numbers(value, &mut |n, unit| pixels(parse_double(n)?, unit).map(written));
                r.syntax.compute(&crate::values::resolve_math(&lengths))
            }),
            Outside::Initial(name) => cascade.registered.get(name).and_then(|r| r.initial.clone()),
            _ => None,
        };
        told.map(|text| (text, Taint::Clean))
    };
    let mut asking = Asking { custom, depth: 1, env: &mut env, x: &mut Expansion::default(), taint: Taint::Clean };
    asking.style(asked.trim(), 0)
}

fn starts_with_not(text: &str) -> bool {
    text.get(..3).is_some_and(|w| w.eq_ignore_ascii_case("not")) && text[3..].starts_with(|c: char| c.is_ascii_whitespace() || c == '(')
}

/// `value`, its lengths in pixels and its calculations done; None with a unit nothing here knows the size of.
fn in_pixels(value: &str, env: &mut Reader) -> Option<String> {
    let mut known = true;
    let pixels = crate::values::replace_unit_numbers(value, &mut |number, unit| {
        let px = env(Outside::Length(parse_double(number)?, unit)).map(|v| v.0);
        known &= px.is_some();
        px
    });
    known.then(|| if pixels.contains('(') { crate::values::resolve_math(&pixels) } else { pixels })
}

/// A number and what it is of.
fn quantity(value: &str) -> Option<(char, f64)> {
    let value = value.trim().to_ascii_lowercase();
    let of = |unit: &str, kind: char| value.strip_suffix(unit).and_then(parse_double).map(|n| (kind, n));
    of("", '1')
        .or_else(|| of("%", '%'))
        .or_else(|| of("px", 'p'))
        .or_else(|| crate::registered::angle(&value).map(|n| ('a', n)))
        .or_else(|| of("ms", 's').map(|(kind, n)| (kind, n / 1000.0)))
        .or_else(|| of("s", 's'))
}

/// A value as one of `syntax`, computed; None when it is not of it. (One of a unit whose size is not known here is as it
/// was written.)
fn typed(syntax: &Syntax, value: &str, env: &mut Reader) -> Option<String> {
    if syntax.0.is_none() {
        return Some(value.to_string());
    }
    match in_pixels(value, env) {
        Some(pixels) => syntax.compute(&pixels),
        None => {
            let pixels = crate::values::replace_unit_numbers(value, &mut |n, _| Some(format!("{n}px")));
            syntax.compute(&crate::values::resolve_math(&pixels)).map(|_| value.to_string())
        }
    }
}

/// What the page's function `name` gives of the arguments `inside`: its body's `result`, over the custom properties of
/// the element that calls it, its parameters and its own. None when it cannot be: an argument missing or too many, a
/// value of another type, a function that calls itself.
pub(super) fn called(name: &str, inside: &str, custom: &CustomProperties, depth: i32, env: &mut Reader, x: &mut Expansion) -> Option<(String, Taint)> {
    let Some(functions) = x.functions.clone() else {
        env(Outside::Function);
        return None;
    };
    let holds = |query: &String, env: &mut Reader| {
        env(if query.starts_with(CONTAINER_MARK) { Outside::Container(query) } else { Outside::Media(query) }).is_some()
    };
    let mut there = |f: &Rc<Function>| f.conditions.iter().all(|query| holds(query, env));
    let function = functions.get(name)?.iter().rev().find(|f| there(f))?.clone();
    let given = if inside.trim().is_empty() { Vec::new() } else { parts(inside, b',') };
    if given.len() > function.parameters.len() || spend(function.cost) {
        return None;
    }
    let mut own = CustomValues::new();
    for (at, parameter) in function.parameters.iter().enumerate() {
        let mut value = None;
        if let Some(argument) = given.get(at).map(|a| a.trim()) {
            // (`{a, b}`: an argument with commas.)
            let argument = argument.strip_prefix('{').and_then(|a| a.strip_suffix('}')).unwrap_or(argument).trim();
            value = expand(argument, custom, depth + 1, env, x);
            if x.cycle.is_some() {
                return None;
            }
            value = value.and_then(|(text, taint)| Some((typed(&parameter.syntax, &text, env)?, taint)));
        } else if parameter.default.is_none() {
            return None;
        }
        let value = match (value, &parameter.default) {
            (Some((text, taint)), _) => Some(CustomValue { text: text.into(), taint }),
            // (One that reads the others is read in their place, whatever its type.)
            (None, Some(default)) if has_substitution(default) => Some(CustomValue::new(default)),
            (None, Some(default)) => typed(&parameter.syntax, default, env).map(|text| CustomValue::new(&text)),
            (None, None) => None,
        };
        own.insert(parameter.name.clone(), value);
    }
    let mut result = None;
    for said in &function.body {
        if !said.conditions.iter().all(|query| holds(query, env)) {
            continue;
        }
        if &*said.name == RESULT {
            result = Some(said.value.as_str());
        } else if said.value.eq_ignore_ascii_case("initial") {
            own.insert(said.name.clone(), None);
        } else if said.value.eq_ignore_ascii_case("inherit") || said.value.eq_ignore_ascii_case("unset") {
            own.remove(&said.name);
        } else {
            own.insert(said.name.clone(), Some(CustomValue::new(&said.value)));
        }
    }
    let result = result?;
    // (A name no custom property has.)
    let declared: Declared = (std::ptr::null(), format!("{name}("));
    if x.stack.contains(&declared) {
        x.cycle = Some(declared);
        return None;
    }
    // (Kept to the end of the substitution: what it expanded is known by the place of its layer.)
    let layer = Rc::new(custom.in_call(own));
    x.layers.push(layer.clone());
    x.stack.push(declared.clone());
    let done = expand(result, &layer, depth + 1, env, x);
    x.stack.pop();
    if x.cycle.as_ref() == Some(&declared) {
        x.cycle = None;
        return None;
    }
    let (text, taint) = done?;
    Some((typed(&function.returns, &text, env)?, taint))
}
