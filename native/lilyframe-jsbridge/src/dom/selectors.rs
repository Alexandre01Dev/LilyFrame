//! Selectors Level 4 matching for `querySelector(All)`, `matches` and `closest`: selector lists, the four combinators,
//! attribute selectors (all operators, `i` and `s` flags, HTML's case-insensitive values), `:is` `:where` `:not` `:has`,
//! the structural pseudo-classes (`:nth-*` with `of S`), `:root` `:scope` `:empty`, and the state pseudo-classes, read
//! from flags the JavaScript surface keeps (checked, focus, hover...). Pseudo-elements parse and match nothing.

use super::*;

/// Element states the JavaScript surface sets (`lfdom_set_state`).
pub const CHECKED: u16 = 1 << 2;
pub const FOCUS: u16 = 1 << 3;
pub const HOVER: u16 = 1 << 4;
pub const ACTIVE: u16 = 1 << 5;
/// A custom element that is defined (constructed or upgraded): `:defined` matches it.
pub const CUSTOM_DEFINED: u16 = 1 << 6;
pub const TARGET: u16 = 1 << 7;
pub const INDETERMINATE: u16 = 1 << 8;
pub const FOCUS_VISIBLE: u16 = 1 << 9;
/// Set once script changed an input's checkedness (or an option's selectedness): CHECKED is then the truth, not the
/// `checked` (`selected`) attribute.
pub const CHECKED_DIRTY: u16 = 1 << 10;
pub const POPOVER_OPEN: u16 = 1 << 13;
/// A dialog shown by showModal().
pub const MODAL: u16 = 1 << 14;
/// An element in full screen (dom/js/0898-fullscreen.js).
pub const FULLSCREEN: u16 = 1 << 15;
/// What a control's value is, above the bits of `Node::flags`: marked for one question alone (`Dom::validity`).
pub const VALID: u8 = 1;
pub const INVALID: u8 = 1 << 1;
pub const IN_RANGE: u8 = 1 << 2;
pub const OUT_OF_RANGE: u8 = 1 << 3;
pub const STATES: u16 = FULLSCREEN | POPOVER_OPEN | MODAL | CHECKED | FOCUS | HOVER | ACTIVE | CUSTOM_DEFINED | TARGET | INDETERMINATE | FOCUS_VISIBLE | CHECKED_DIRTY;

#[derive(Clone, Debug)]
enum Op {
    Exists,
    Equals,
    Includes,
    Dash,
    Prefix,
    Suffix,
    Substring,
}

#[derive(Clone, Debug)]
struct AttrSel {
    name: String,
    op: Op,
    value: String,
    insensitive: Option<bool>,
}

#[derive(Clone, Debug)]
enum Pseudo {
    Is(Vec<Complex>),
    Not(Vec<Complex>),
    Has(Vec<(Combinator, Complex)>),
    Nth { a: i64, b: i64, last: bool, of_type: bool, of: Option<Vec<Complex>> },
    Root,
    Scope,
    Checked,
    /// `:open`: a details or a dialog element that is (Selectors 4 §11.2).
    Open,
    /// `:active-view-transition`: the root element while a view transition of the page is on.
    Transition,
    Empty,
    State(u16),
    NotState(u16),
    /// What a control's value is, or its form's.
    Validity(u8),
    Disabled(bool),
    Link,
    Required(bool),
    ReadWrite(bool),
    PlaceholderShown,
    FocusWithin,
    Defined,
    Lang(String),
    Never,
}

#[derive(Clone, Debug, Default)]
struct Compound {
    tag: Option<String>,
    /// `|name` or `|*`: an element in no namespace.
    no_namespace: bool,
    ids: Vec<String>,
    classes: Vec<String>,
    attrs: Vec<AttrSel>,
    pseudos: Vec<Pseudo>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Combinator {
    Descendant,
    Child,
    Next,
    Subsequent,
}

/// A complex selector, its compounds right to left with the combinator before each one.
#[derive(Clone, Debug)]
struct Complex {
    parts: Vec<(Compound, Option<Combinator>)>,
}

pub struct Selector {
    list: Vec<Complex>,
    asks_validity: bool,
}

/// How deep selector lists nest in :is(), :where(), :not(), :has() and An+B of S, the outermost list counted: the Rust
/// compiler's `selector::MAX_NESTING` (`css_parser::MAX_NESTING`), the C# CssSelector's. Deeper, the selector is invalid
/// (a forgiving :is() drops that argument): `querySelector(':is('.repeat(1000) + 'p' + ')'.repeat(1000))` overflowed a
/// thread of 1 MiB, and 100,000 levels the C# host's (the audit's counter-check of 2026-11-25, C-2).
pub const MAX_NESTING: u32 = 64;

struct Parser<'a> {
    s: &'a [char],
    i: usize,
    /// Inside a functional pseudo-class's argument (:is, :not, :has, ...): no pseudo-element there.
    depth: u32,
    /// The compound just parsed has a pseudo-element: no combinator may follow.
    pseudo_element: bool,
}

/// Pseudo-elements a selector may name (they match no element: querySelector finds elements only).
fn known_pseudo_element(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.starts_with("-webkit-") || n.starts_with("-moz-") || n.starts_with("view-transition") || matches!(n.as_str(),
        "before" | "after" | "first-line" | "first-letter" | "marker" | "placeholder" | "selection" | "backdrop" | "cue" | "cue-region"
        | "slotted" | "part" | "highlight" | "file-selector-button" | "target-text" | "spelling-error" | "grammar-error"
        | "details-content" | "picker" | "picker-icon" | "checkmark" | "scroll-marker" | "scroll-marker-group" | "scroll-button"
        | "column" | "search-text")
}

type R<T> = Result<T, ()>;

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<char> {
        self.s.get(self.i).copied()
    }

    fn skip_ws(&mut self) -> bool {
        let start = self.i;
        while let Some(c) = self.peek() {
            if c.is_whitespace() {
                self.i += 1;
            } else if c == '/' && self.s.get(self.i + 1) == Some(&'*') {
                self.i += 2;
                while self.i < self.s.len() && !(self.s[self.i] == '*' && self.s.get(self.i + 1) == Some(&'/')) {
                    self.i += 1;
                }
                self.i = (self.i + 2).min(self.s.len());
            } else {
                break;
            }
        }
        self.i > start
    }

    fn ident_start(c: char) -> bool {
        c.is_ascii_alphabetic() || c == '_' || c == '-' || !c.is_ascii() || c == '\\'
    }

    fn escape(&mut self) -> R<char> {
        // After a backslash: hex digits (up to 6, then one whitespace) or any character.
        self.i += 1;
        let mut hex = String::new();
        while hex.len() < 6 {
            match self.peek() {
                Some(c) if c.is_ascii_hexdigit() => {
                    hex.push(c);
                    self.i += 1;
                }
                _ => break,
            }
        }
        if !hex.is_empty() {
            if self.peek().is_some_and(|c| c.is_whitespace()) {
                self.i += 1;
            }
            let v = u32::from_str_radix(&hex, 16).map_err(|_| ())?;
            return Ok(if v == 0 || v > 0x10FFFF || (0xD800..=0xDFFF).contains(&v) { '\u{fffd}' } else { char::from_u32(v).unwrap_or('\u{fffd}') });
        }
        match self.peek() {
            None => Ok('\u{fffd}'),
            Some('\n') => Err(()),
            Some(c) => {
                self.i += 1;
                Ok(c)
            }
        }
    }

    fn ident(&mut self) -> R<String> {
        let mut out = String::new();
        if self.peek() == Some('-') {
            out.push('-');
            self.i += 1;
            if self.peek() == Some('-') {
                out.push('-');
                self.i += 1;
            } else if !self.peek().is_some_and(Self::ident_start) || self.peek() == Some('-') {
                if !self.peek().is_some_and(Self::ident_start) {
                    return Err(());
                }
            }
        } else if !self.peek().is_some_and(Self::ident_start) || self.peek().is_some_and(|c| c.is_ascii_digit()) {
            return Err(());
        }
        while let Some(c) = self.peek() {
            if c == '\\' {
                out.push(self.escape()?);
            } else if c.is_ascii_alphanumeric() || c == '_' || c == '-' || !c.is_ascii() {
                out.push(if c == '\0' { '\u{fffd}' } else { c });
                self.i += 1;
            } else {
                break;
            }
        }
        if out.is_empty() { Err(()) } else { Ok(out) }
    }

    fn string(&mut self) -> R<String> {
        let quote = self.peek().ok_or(())?;
        self.i += 1;
        let mut out = String::new();
        loop {
            match self.peek() {
                None => return Ok(out),
                Some(c) if c == quote => {
                    self.i += 1;
                    return Ok(out);
                }
                Some('\\') => {
                    if self.s.get(self.i + 1) == Some(&'\n') {
                        self.i += 2;
                    } else if self.i + 1 >= self.s.len() {
                        self.i += 1;
                    } else {
                        out.push(self.escape()?);
                    }
                }
                Some('\n') => return Err(()),
                Some(c) => {
                    out.push(c);
                    self.i += 1;
                }
            }
        }
    }

    fn list(&mut self, relative: bool) -> R<Vec<Complex>> {
        let mut list = Vec::new();
        loop {
            self.skip_ws();
            list.push(self.complex(relative)?.1);
            self.skip_ws();
            match self.peek() {
                Some(',') => self.i += 1,
                _ => return Ok(list),
            }
        }
    }

    fn relative_list(&mut self) -> R<Vec<(Combinator, Complex)>> {
        let mut list = Vec::new();
        loop {
            self.skip_ws();
            let (lead, complex) = self.complex(true)?;
            let lead = lead.unwrap_or(Combinator::Descendant);
            let mut complex = complex;
            // Anchored: the leftmost compound is reached from the :has element (its :scope) by the leading combinator.
            if let Some(last) = complex.parts.last_mut() {
                last.1 = Some(lead);
            }
            complex.parts.push((Compound { pseudos: vec![Pseudo::Scope], ..Compound::default() }, None));
            list.push((lead, complex));
            self.skip_ws();
            match self.peek() {
                Some(',') => self.i += 1,
                _ => return Ok(list),
            }
        }
    }

    fn combinator(&mut self) -> Option<Combinator> {
        match self.peek() {
            Some('>') => {
                self.i += 1;
                Some(Combinator::Child)
            }
            Some('+') => {
                self.i += 1;
                Some(Combinator::Next)
            }
            Some('~') => {
                self.i += 1;
                Some(Combinator::Subsequent)
            }
            _ => None,
        }
    }

    /// A complex selector; for a relative one, the combinator it starts with.
    fn complex(&mut self, relative: bool) -> R<(Option<Combinator>, Complex)> {
        let mut lead = None;
        if relative {
            self.skip_ws();
            lead = self.combinator();
            self.skip_ws();
        }
        let mut parts: Vec<(Compound, Option<Combinator>)> = Vec::new();
        let mut pending: Option<Combinator> = None;
        loop {
            let compound = self.compound()?;
            parts.push((compound, pending));
            let had_ws = self.skip_ws();
            match self.peek() {
                Some('>') | Some('+') | Some('~') if !self.pseudo_element => {
                    pending = self.combinator();
                    self.skip_ws();
                }
                Some(',') | Some(')') | None => break,
                _ if had_ws && !self.pseudo_element => pending = Some(Combinator::Descendant),
                _ => return Err(()),
            }
        }
        // Stored right to left: each compound with the combinator that links it to the one on its left.
        let mut out = Vec::new();
        for k in (0..parts.len()).rev() {
            let comb = if k == 0 { None } else { parts[k].1 };
            out.push((std::mem::take(&mut parts[k].0), comb));
        }
        Ok((lead, Complex { parts: out }))
    }

    fn compound(&mut self) -> R<Compound> {
        let mut c = Compound::default();
        let mut any = false;
        self.pseudo_element = false;
        match self.peek() {
            Some('*') => {
                self.i += 1;
                any = true;
                if self.peek() == Some('|') && self.s.get(self.i + 1) != Some(&'=') {
                    self.i += 1;
                    c.tag = Some(self.ident().or_else(|_| if self.peek() == Some('*') { self.i += 1; Ok("*".into()) } else { Err(()) })?);
                    if c.tag.as_deref() == Some("*") {
                        c.tag = None;
                    }
                }
            }
            Some('|') if self.s.get(self.i + 1) != Some(&'=') => {
                self.i += 1;
                c.no_namespace = true;
                c.tag = if self.peek() == Some('*') {
                    self.i += 1;
                    None
                } else {
                    Some(self.ident()?)
                };
                any = true;
            }
            Some(ch) if Self::ident_start(ch) => {
                let name = self.ident()?;
                if self.peek() == Some('|') && self.s.get(self.i + 1) != Some(&'=') {
                    // ns|name: querySelector declares no namespace prefix, so a named one makes the selector invalid.
                    return Err(());
                } else {
                    c.tag = Some(name);
                }
                any = true;
            }
            Some('|') => {
                self.i += 1;
                c.tag = Some(self.ident()?);
                any = true;
            }
            _ => {}
        }
        loop {
            match self.peek() {
                Some('#') => {
                    self.i += 1;
                    // An ID is a hash token that would start an identifier: a raw digit cannot lead (an escaped one can).
                    let raw = (self.peek(), self.s.get(self.i + 1).copied());
                    if matches!(raw, (Some(d), _) if d.is_ascii_digit()) || matches!(raw, (Some('-'), Some(d)) if d.is_ascii_digit()) {
                        return Err(());
                    }
                    let mut id = String::new();
                    while let Some(ch) = self.peek() {
                        if ch == '\\' {
                            id.push(self.escape()?);
                        } else if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' || !ch.is_ascii() {
                            id.push(ch);
                            self.i += 1;
                        } else {
                            break;
                        }
                    }
                    if id.is_empty() {
                        return Err(());
                    }
                    c.ids.push(id);
                }
                Some('.') | Some('[') if self.pseudo_element => return Err(()),
                Some('.') => {
                    self.i += 1;
                    c.classes.push(self.ident()?);
                }
                Some('[') => {
                    self.i += 1;
                    self.skip_ws();
                    if self.peek() == Some('*') && self.s.get(self.i + 1) == Some(&'|') {
                        self.i += 2;
                    }
                    let name = self.ident()?;
                    if self.peek() == Some('|') && self.s.get(self.i + 1) != Some(&'=') {
                        return Err(());
                    }
                    self.skip_ws();
                    let op = match self.peek() {
                        Some(']') | None => Op::Exists,
                        Some('=') => Op::Equals,
                        Some('~') => Op::Includes,
                        Some('|') => Op::Dash,
                        Some('^') => Op::Prefix,
                        Some('$') => Op::Suffix,
                        Some('*') => Op::Substring,
                        _ => return Err(()),
                    };
                    let mut value = String::new();
                    let mut insensitive = None;
                    if !matches!(op, Op::Exists) {
                        if !matches!(op, Op::Equals) {
                            self.i += 1;
                            if self.peek() != Some('=') {
                                return Err(());
                            }
                        }
                        self.i += 1;
                        self.skip_ws();
                        value = match self.peek() {
                            Some('"') | Some('\'') => self.string()?,
                            _ => self.ident()?,
                        };
                        self.skip_ws();
                        match self.peek() {
                            Some('i') | Some('I') => {
                                insensitive = Some(true);
                                self.i += 1;
                            }
                            Some('s') | Some('S') => {
                                insensitive = Some(false);
                                self.i += 1;
                            }
                            _ => {}
                        }
                        self.skip_ws();
                    }
                    // The end of the selector closes an attribute selector left open (CSS closes what is open at EOF).
                    match self.peek() {
                        Some(']') => self.i += 1,
                        None => {}
                        _ => return Err(()),
                    }
                    c.attrs.push(AttrSel { name, op, value, insensitive });
                }
                Some(':') => {
                    self.i += 1;
                    if self.peek() == Some(':') {
                        // A pseudo-element: a known one, not inside a functional pseudo-class, only pseudo-classes after.
                        self.i += 1;
                        let name = self.ident()?;
                        if !known_pseudo_element(&name) || self.depth > 0 || self.pseudo_element {
                            return Err(());
                        }
                        if self.peek() == Some('(') {
                            self.skip_parens()?;
                        }
                        c.pseudos.push(Pseudo::Never);
                        self.pseudo_element = true;
                    } else {
                        let name = self.ident()?.to_ascii_lowercase();
                        if matches!(name.as_str(), "before" | "after" | "first-line" | "first-letter") && self.peek() != Some('(') {
                            // CSS 2's one-colon pseudo-elements.
                            if self.depth > 0 || self.pseudo_element {
                                return Err(());
                            }
                            c.pseudos.push(Pseudo::Never);
                            self.pseudo_element = true;
                            any = true;
                            continue;
                        }
                        if self.peek() == Some('(') {
                            self.i += 1;
                            self.depth += 1;
                            let p = self.functional(&name);
                            self.depth -= 1;
                            let p = p?;
                            self.skip_ws();
                            if self.peek() != Some(')') {
                                return Err(());
                            }
                            self.i += 1;
                            c.pseudos.push(p);
                        } else {
                            c.pseudos.push(simple_pseudo(&name)?);
                        }
                    }
                }
                _ => break,
            }
            any = true;
        }
        if any { Ok(c) } else { Err(()) }
    }

    fn skip_parens(&mut self) -> R<()> {
        let mut depth = 0;
        while let Some(c) = self.peek() {
            self.i += 1;
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        return Ok(());
                    }
                }
                _ => {}
            }
        }
        // The end of the selector closes what is open (CSS at EOF).
        Ok(())
    }

    fn functional(&mut self, name: &str) -> R<Pseudo> {
        self.skip_ws();
        // A selector list in this one would nest deeper than MAX_NESTING (`depth`: the functional pseudo-classes around
        // it, this one counted; the outermost list is one more).
        let too_deep = self.depth + 1 > MAX_NESTING;
        Ok(match name {
            "is" | "matches" | "any" | "where" | "-webkit-any" | "not" | "has" if too_deep => return Err(()),
            "is" | "matches" | "any" | "where" | "-webkit-any" => Pseudo::Is(self.forgiving_list()?),
            "not" => Pseudo::Not(self.list(false)?),
            "has" => Pseudo::Has(self.relative_list()?),
            "nth-child" | "nth-last-child" | "nth-of-type" | "nth-last-of-type" => {
                let (a, b) = self.an_plus_b()?;
                self.skip_ws();
                let mut of = None;
                if name.ends_with("child") && self.peek().is_some_and(|c| c == 'o' || c == 'O') {
                    let word = self.ident()?;
                    if !word.eq_ignore_ascii_case("of") || too_deep {
                        return Err(());
                    }
                    of = Some(self.list(false)?);
                }
                Pseudo::Nth { a, b, last: name.contains("last"), of_type: name.ends_with("type"), of }
            }
            "lang" => {
                let v = match self.peek() {
                    Some('"') | Some('\'') => self.string()?,
                    _ => self.ident()?,
                };
                Pseudo::Lang(v.to_ascii_lowercase())
            }
            "dir" => {
                self.ident()?;
                Pseudo::Never
            }
            "host" | "host-context" | "state" => {
                self.skip_parens_inside()?;
                Pseudo::Never
            }
            _ => return Err(()),
        })
    }

    fn skip_parens_inside(&mut self) -> R<()> {
        let mut depth = 1;
        while let Some(c) = self.peek() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        return Ok(());
                    }
                }
                _ => {}
            }
            self.i += 1;
        }
        Err(())
    }

    /// `:is()`'s forgiving list: invalid selectors in it are dropped.
    fn forgiving_list(&mut self) -> R<Vec<Complex>> {
        let mut list = Vec::new();
        loop {
            self.skip_ws();
            let start = self.i;
            match self.complex(false) {
                Ok((_, c)) => list.push(c),
                Err(()) => {
                    self.i = start;
                    let mut depth = 0;
                    while let Some(c) = self.peek() {
                        if depth == 0 && (c == ',' || c == ')') {
                            break;
                        }
                        if c == '(' {
                            depth += 1;
                        }
                        if c == ')' {
                            depth -= 1;
                        }
                        self.i += 1;
                    }
                }
            }
            self.skip_ws();
            match self.peek() {
                Some(',') => self.i += 1,
                _ => return Ok(list),
            }
        }
    }

    fn an_plus_b(&mut self) -> R<(i64, i64)> {
        let mut text = String::new();
        while let Some(c) = self.peek() {
            if c.is_ascii_alphanumeric() || c == '+' || c == '-' || c.is_whitespace() {
                if c.is_whitespace() {
                    // Whitespace ends it unless a sign or digits follow ("2n + 1").
                    let rest: String = self.s[self.i..].iter().collect();
                    let trimmed = rest.trim_start();
                    if !(trimmed.starts_with('+') || trimmed.starts_with('-') || trimmed.starts_with(|c: char| c.is_ascii_digit()))
                        || text.is_empty()
                        || !text.contains(['n', 'N'])
                    {
                        break;
                    }
                }
                text.push(c);
                self.i += 1;
            } else {
                break;
            }
        }
        let t: String = text.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_lowercase();
        match t.as_str() {
            "odd" => return Ok((2, 1)),
            "even" => return Ok((2, 0)),
            _ => {}
        }
        if let Some(n) = t.find('n') {
            let a_part = &t[..n];
            let a = match a_part {
                "" | "+" => 1,
                "-" => -1,
                s => s.parse().map_err(|_| ())?,
            };
            let b_part = &t[n + 1..];
            let b = if b_part.is_empty() { 0 } else { b_part.parse().map_err(|_| ())? };
            if b_part.starts_with("--") || b_part.starts_with("++") {
                return Err(());
            }
            Ok((a, b))
        } else {
            Ok((0, t.parse().map_err(|_| ())?))
        }
    }
}

fn simple_pseudo(name: &str) -> R<Pseudo> {
    Ok(match name {
        "root" => Pseudo::Root,
        "scope" => Pseudo::Scope,
        "empty" => Pseudo::Empty,
        "first-child" => Pseudo::Nth { a: 0, b: 1, last: false, of_type: false, of: None },
        "last-child" => Pseudo::Nth { a: 0, b: 1, last: true, of_type: false, of: None },
        "only-child" => Pseudo::Is(vec![]).only(false),
        "first-of-type" => Pseudo::Nth { a: 0, b: 1, last: false, of_type: true, of: None },
        "last-of-type" => Pseudo::Nth { a: 0, b: 1, last: true, of_type: true, of: None },
        "only-of-type" => Pseudo::Is(vec![]).only(true),
        "checked" => Pseudo::Checked,
        "focus" => Pseudo::State(FOCUS),
        "focus-visible" => Pseudo::State(FOCUS_VISIBLE),
        "focus-within" => Pseudo::FocusWithin,
        "hover" => Pseudo::State(HOVER),
        "active" => Pseudo::State(ACTIVE),
        "target" => Pseudo::State(TARGET),
        "indeterminate" => Pseudo::State(INDETERMINATE),
        "popover-open" => Pseudo::State(POPOVER_OPEN),
        "modal" => Pseudo::State(MODAL),
        "active-view-transition" => Pseudo::Transition,
        "fullscreen" | "-webkit-full-screen" => Pseudo::State(FULLSCREEN),
        "open" => Pseudo::Open,
        "defined" => Pseudo::Defined,
        "disabled" => Pseudo::Disabled(true),
        "enabled" => Pseudo::Disabled(false),
        "link" | "any-link" | "-webkit-any-link" => Pseudo::Link,
        "visited" | "target-within" | "current" | "past" | "future" | "playing" | "paused"
        | "user-invalid" | "user-valid" | "autofill" | "-webkit-autofill" | "picture-in-picture"
        | "closed" | "host" | "blank" | "local-link" => Pseudo::Never,
        "required" => Pseudo::Required(true),
        "optional" => Pseudo::Required(false),
        "read-write" => Pseudo::ReadWrite(true),
        "read-only" => Pseudo::ReadWrite(false),
        "placeholder-shown" => Pseudo::PlaceholderShown,
        "valid" => Pseudo::Validity(VALID),
        "invalid" => Pseudo::Validity(INVALID),
        "in-range" => Pseudo::Validity(IN_RANGE),
        "out-of-range" => Pseudo::Validity(OUT_OF_RANGE),
        "default" => Pseudo::NotState(0),
        _ => return Err(()),
    })
}

impl Pseudo {
    /// `:only-child` and `:only-of-type`: first and last at once.
    fn only(self, of_type: bool) -> Pseudo {
        Pseudo::Is(vec![Complex {
            parts: vec![(
                Compound {
                    pseudos: vec![
                        Pseudo::Nth { a: 0, b: 1, last: false, of_type, of: None },
                        Pseudo::Nth { a: 0, b: 1, last: true, of_type, of: None },
                    ],
                    ..Compound::default()
                },
                None,
            )],
        }])
    }
}

impl Selector {
    /// The ID when the selector is exactly `#id` (one compound, nothing else in it): what getElementById's index answers.
    pub fn single_id(&self) -> Option<&str> {
        let [complex] = self.list.as_slice() else { return None };
        let [(c, None)] = complex.parts.as_slice() else { return None };
        let only = c.tag.is_none() && !c.no_namespace && c.classes.is_empty() && c.attrs.is_empty() && c.pseudos.is_empty();
        match c.ids.as_slice() {
            [id] if only => Some(id),
            _ => None,
        }
    }

    pub fn parse(text: &str) -> Option<Selector> {
        let text = text.replace("\r\n", "\n").replace(['\r', '\x0c'], "\n").replace('\0', "\u{fffd}");
        let chars: Vec<char> = text.chars().collect();
        let mut p = Parser { s: &chars, i: 0, depth: 0, pseudo_element: false };
        let list = p.list(false).ok()?;
        p.skip_ws();
        if p.i != chars.len() {
            return None;
        }
        // (By its text: one that only quotes such a name is matched as well, a little later.)
        let lower = text.to_ascii_lowercase();
        let asks_validity = [":valid", ":invalid", "-range"].iter().any(|name| lower.contains(name));
        Some(Selector { list, asks_validity })
    }

    pub fn matches(&self, dom: &Dom, id: Id, scope: Id) -> bool {
        for (n, c) in self.list.iter().enumerate() {
            // Past the scripts' budget: none (the native operation then throws, dombind.c).
            if n % 256 == 255 && super::past_budget() {
                return false;
            }
            if matches_complex(dom, c, 0, id, scope) {
                return true;
            }
        }
        false
    }
}

/// Attributes whose values HTML compares without case in HTML documents (Selectors §6.3).
const CASE_INSENSITIVE: &[&str] = &[
    "accept", "accept-charset", "align", "alink", "axis", "bgcolor", "charset", "checked", "clear", "codetype", "color",
    "compact", "declare", "defer", "dir", "direction", "disabled", "enctype", "face", "frame", "hreflang", "http-equiv",
    "lang", "language", "link", "media", "method", "multiple", "nohref", "noresize", "noshade", "nowrap", "readonly", "rel",
    "rev", "rules", "scope", "scrolling", "selected", "shape", "target", "text", "type", "valign", "valuetype", "vlink",
];

fn parent_element(dom: &Dom, id: Id) -> Id {
    let p = dom.node(id).parent;
    if p != NONE && dom.kind(p) == ELEMENT { p } else { NONE }
}

fn prev_element(dom: &Dom, id: Id) -> Id {
    let mut at = dom.node(id).prev;
    while at != NONE && dom.kind(at) != ELEMENT {
        at = dom.node(at).prev;
    }
    at
}

/// How a compound and what is left of its selector after it matched an element: Blink's SelectorChecker::MatchStatus
/// (selector_checker.cc, BSD).
#[derive(Clone, Copy, PartialEq)]
enum Status {
    Matches,
    /// Not this element; another might.
    FailsLocally,
    /// Neither this element nor any sibling before it: a walk among siblings stops.
    FailsAllSiblings,
    /// Nor any ancestor: a walk among ancestors stops.
    FailsCompletely,
}

/// Whether `c`, from its part `k`, matches `id`, as Blink's SelectorChecker matches it: a walk among ancestors (or
/// siblings) for the rest of the selector stops where the rest fails completely (or for all siblings), so a selector is
/// matched in a time linear in its compounds and the element's ancestors. From a stack of the walks in progress, not a
/// call a compound: `'div '.repeat(2999) + 'div'` on 3,000 nested divs overflowed a thread of 1 MiB, and `span` and 8
/// `div`s by descendant combinators over 40 nested divs took 46.7 s, every ancestor tried again for each (the audit's
/// counter-check of 2026-11-25, C-2-bis). Past the scripts' budget (`super::match_step`, one tally for every nested
/// call: E-3), none.
fn matches_complex(dom: &Dom, c: &Complex, k: usize, id: Id, scope: Id) -> bool {
    // Each walk: the part that matched, and the element its relation is trying for the next part.
    let mut walks: Vec<(usize, Id)> = Vec::new();
    let mut at = (k, id);
    loop {
        if super::match_step() {
            return false;
        }
        // The part at.0 tried on at.1: a status, or a walk opened for the next part.
        let (k, id) = at;
        let (compound, comb) = &c.parts[k];
        let mut status = if !matches_compound(dom, compound, id, scope) {
            Status::FailsLocally
        } else if k + 1 == c.parts.len() || comb.is_none() {
            Status::Matches
        } else {
            let siblings = matches!(comb, Some(Combinator::Next | Combinator::Subsequent));
            let first = if siblings { prev_element(dom, id) } else { parent_element(dom, id) };
            if first == NONE {
                if siblings { Status::FailsAllSiblings } else { Status::FailsCompletely }
            } else {
                walks.push((k, first));
                at = (k + 1, first);
                continue;
            }
        };
        // The status back through the walks, until one goes on to its next element.
        loop {
            let Some(&(k, tried)) = walks.last() else { return status == Status::Matches };
            let next = match c.parts[k].1 {
                Some(Combinator::Descendant) if !matches!(status, Status::Matches | Status::FailsCompletely) => {
                    let p = parent_element(dom, tried);
                    if p == NONE {
                        status = Status::FailsCompletely;
                    }
                    p
                }
                Some(Combinator::Subsequent) if !matches!(status, Status::Matches | Status::FailsAllSiblings | Status::FailsCompletely) => {
                    let p = prev_element(dom, tried);
                    if p == NONE {
                        status = Status::FailsAllSiblings;
                    }
                    p
                }
                // A child or a next sibling: its one element's status is the relation's.
                _ => NONE,
            };
            if next == NONE {
                walks.pop();
                continue;
            }
            walks.last_mut().unwrap().1 = next;
            at = (k + 1, next);
            break;
        }
    }
}

fn in_html_document(dom: &Dom, id: Id) -> bool {
    dom.node(id).ns == NS_HTML && dom.html_documents.contains(&dom.node(id).owner)
}

fn matches_compound(dom: &Dom, c: &Compound, id: Id, scope: Id) -> bool {
    if dom.kind(id) != ELEMENT {
        return false;
    }
    let html = in_html_document(dom, id);
    if c.no_namespace && dom.node(id).ns != NS_NONE {
        return false;
    }
    if let Some(tag) = &c.tag {
        let local = dom.local_name(id);
        let same = if html { local == tag.to_ascii_lowercase() } else { local == tag };
        if !same {
            return false;
        }
    }
    for want in &c.ids {
        let quirks = dom.quirks.get(&dom.node(id).owner).copied() == Some(super::treebuilder::QUIRKS);
        match dom.get_attr_ns(id, NS_NONE, "id") {
            Some(v) if (quirks && v.eq_ignore_ascii_case(want)) || v == want => {}
            _ => return false,
        }
    }
    if !c.classes.is_empty() {
        let quirks = dom.quirks.get(&dom.node(id).owner).copied() == Some(super::treebuilder::QUIRKS);
        let have = dom.get_attr_ns(id, NS_NONE, "class").unwrap_or("");
        for want in &c.classes {
            if !have.split_ascii_whitespace().any(|h| if quirks { h.eq_ignore_ascii_case(want) } else { h == want }) {
                return false;
            }
        }
    }
    for a in &c.attrs {
        if !matches_attr(dom, a, id, html) {
            return false;
        }
    }
    c.pseudos.iter().all(|p| matches_pseudo(dom, p, id, scope))
}

fn matches_attr(dom: &Dom, a: &AttrSel, id: Id, html: bool) -> bool {
    let values: Vec<&str> = dom
        .attrs(id)
        .iter()
        .filter(|at| {
            let local = dom.atoms.get(at.local);
            let qualified = dom.qualified(at);
            if html { qualified.eq_ignore_ascii_case(&a.name) || local.eq_ignore_ascii_case(&a.name) && at.prefix == 0 } else { local == a.name }
        })
        .map(|at| &*at.value)
        .collect();
    let insensitive = a.insensitive.unwrap_or(html && CASE_INSENSITIVE.contains(&a.name.to_ascii_lowercase().as_str()));
    values.iter().any(|v| {
        let (v, want) = if insensitive { (v.to_lowercase(), a.value.to_lowercase()) } else { (v.to_string(), a.value.clone()) };
        match a.op {
            Op::Exists => true,
            Op::Equals => v == want,
            Op::Includes => !want.is_empty() && !want.contains(char::is_whitespace) && v.split_ascii_whitespace().any(|w| w == want),
            Op::Dash => v == want || v.starts_with(&format!("{want}-")),
            Op::Prefix => !want.is_empty() && v.starts_with(&want),
            Op::Suffix => !want.is_empty() && v.ends_with(&want),
            Op::Substring => !want.is_empty() && v.contains(&want),
        }
    })
}

fn nth_position(dom: &Dom, id: Id, last: bool, of_type: bool, of: Option<&Vec<Complex>>, scope: Id) -> i64 {
    let mut count = 1;
    let mut at = if last { dom.node(id).next } else { dom.node(id).prev };
    let name = dom.node(id).name;
    let ns = dom.node(id).ns;
    while at != NONE {
        // Each sibling a step of the budget (E-3: :nth-child(… of S) nested walked siblings uncounted).
        if super::match_step() {
            return count;
        }
        if dom.kind(at) == ELEMENT {
            let same = if of_type {
                dom.node(at).name == name && dom.node(at).ns == ns
            } else if let Some(list) = of {
                list.iter().any(|c| matches_complex(dom, c, 0, at, scope))
            } else {
                true
            };
            if same {
                count += 1;
            }
        }
        at = if last { dom.node(at).next } else { dom.node(at).prev };
    }
    count
}

fn matches_pseudo(dom: &Dom, p: &Pseudo, id: Id, scope: Id) -> bool {
    let flags = dom.node(id).flags;
    match p {
        Pseudo::Is(list) => list.iter().any(|c| matches_complex(dom, c, 0, id, scope)),
        Pseudo::Not(list) => !list.iter().any(|c| matches_complex(dom, c, 0, id, scope)),
        Pseudo::Has(list) => list.iter().any(|(comb, c)| has(dom, *comb, c, id)),
        Pseudo::Nth { a, b, last, of_type, of } => {
            if let Some(list) = of {
                if !list.iter().any(|c| matches_complex(dom, c, 0, id, scope)) {
                    return false;
                }
            }
            if parent_element(dom, id) == NONE && dom.node(id).parent == NONE {
                // Elements without a parent match the structural pseudo-classes (Selectors 4).
            }
            let n = nth_position(dom, id, *last, *of_type, of.as_ref(), scope);
            if *a == 0 { n == *b } else { (n - b) % a == 0 && (n - b) / a >= 0 }
        }
        Pseudo::Root => {
            let p = dom.node(id).parent;
            p != NONE && dom.kind(p) == DOCUMENT
        }
        Pseudo::Scope => {
            if scope == NONE || dom.kind(scope) != ELEMENT {
                let p = dom.node(id).parent;
                p != NONE && dom.kind(p) == DOCUMENT
            } else {
                id == scope
            }
        }
        Pseudo::Empty => dom.children(id).all(|c| !matches!(dom.kind(c), ELEMENT | TEXT | CDATA) || (dom.kind(c) != ELEMENT && dom.data(c).is_empty())),
        // (A list's is that its options show: `Pseudo::Open`.)
        Pseudo::State(s) => flags & s != 0 && (*s != MODAL || !matches!(dom.local_name(id), "select" | "html")),
        // (The root element's.)
        Pseudo::Transition => flags & MODAL != 0 && dom.local_name(id) == "html",
        Pseudo::Open => {
            dom.node(id).ns == NS_HTML && match dom.local_name(id) {
                "details" | "dialog" => dom.get_attr(id, "open").is_some(),
                "select" => flags & MODAL != 0,
                _ => false,
            }
        }
        Pseudo::Checked => {
            if dom.node(id).ns != NS_HTML {
                return false;
            }
            if flags & CHECKED_DIRTY != 0 {
                return flags & CHECKED != 0;
            }
            match dom.local_name(id) {
                "input" => {
                    let t = dom.get_attr(id, "type").unwrap_or("");
                    (t.eq_ignore_ascii_case("checkbox") || t.eq_ignore_ascii_case("radio")) && dom.get_attr(id, "checked").is_some()
                }
                "option" => dom.get_attr(id, "selected").is_some(),
                _ => false,
            }
        }
        Pseudo::NotState(_) => false,
        Pseudo::Validity(state) => dom.validity.as_ref().and_then(|marked| marked.get(&id)).is_some_and(|marks| marks & state != 0),
        Pseudo::Disabled(want) => {
            let form_control = dom.node(id).ns == NS_HTML
                && matches!(dom.local_name(id), "button" | "input" | "select" | "textarea" | "optgroup" | "option" | "fieldset");
            if !form_control {
                return false;
            }
            disabled(dom, id) == *want
        }
        Pseudo::Link => {
            dom.node(id).ns == NS_HTML && matches!(dom.local_name(id), "a" | "area") && dom.get_attr(id, "href").is_some()
        }
        Pseudo::Required(want) => {
            let field = dom.node(id).ns == NS_HTML && matches!(dom.local_name(id), "input" | "select" | "textarea");
            field && (dom.get_attr(id, "required").is_some() == *want)
        }
        Pseudo::ReadWrite(want) => {
            let editable = dom.node(id).ns == NS_HTML
                && ((dom.local_name(id) == "textarea" || (dom.local_name(id) == "input" && !matches!(dom.get_attr(id, "type").unwrap_or("text").to_ascii_lowercase().as_str(), "checkbox" | "radio" | "button" | "submit" | "reset" | "image" | "hidden" | "file" | "range" | "color")))
                    && dom.get_attr(id, "readonly").is_none()
                    && !disabled(dom, id)
                    || dom.get_attr(id, "contenteditable").is_some_and(|v| v.is_empty() || v.eq_ignore_ascii_case("true")));
            editable == *want
        }
        Pseudo::PlaceholderShown => {
            dom.node(id).ns == NS_HTML && matches!(dom.local_name(id), "input" | "textarea") && dom.get_attr(id, "placeholder").is_some() && dom.get_attr(id, "value").unwrap_or("").is_empty()
        }
        Pseudo::FocusWithin => {
            let mut stack = vec![id];
            while let Some(n) = stack.pop() {
                if dom.node(n).flags & FOCUS != 0 {
                    return true;
                }
                stack.extend(dom.children(n));
            }
            false
        }
        // Every element but an autonomous custom one (a name with a hyphen) not yet defined.
        Pseudo::Defined => flags & CUSTOM_DEFINED != 0 || dom.node(id).ns != NS_HTML || !dom.local_name(id).contains('-'),
        Pseudo::Lang(want) => {
            let mut at = id;
            while at != NONE {
                if dom.kind(at) == ELEMENT {
                    if let Some(l) = dom.get_attr(at, "lang").or_else(|| dom.get_attr_ns(at, NS_XML, "lang")) {
                        let l = l.to_ascii_lowercase();
                        return l == *want || l.starts_with(&format!("{want}-")) || want == "*";
                    }
                }
                at = dom.node(at).parent;
            }
            false
        }
        Pseudo::Never => false,
    }
}

fn disabled(dom: &Dom, id: Id) -> bool {
    if dom.get_attr(id, "disabled").is_some() {
        return true;
    }
    if dom.local_name(id) == "option" {
        let p = parent_element(dom, id);
        return p != NONE && dom.is_html(p, "optgroup") && dom.get_attr(p, "disabled").is_some();
    }
    // Inside a disabled fieldset, outside its first legend.
    let mut child = id;
    let mut at = parent_element(dom, id);
    while at != NONE {
        if dom.is_html(at, "fieldset") && dom.get_attr(at, "disabled").is_some() {
            let first_legend = dom.children(at).find(|&c| dom.is_html(c, "legend"));
            if first_legend != Some(child) {
                return true;
            }
        }
        child = at;
        at = parent_element(dom, at);
    }
    false
}

fn has(dom: &Dom, comb: Combinator, c: &Complex, id: Id) -> bool {
    // The relative selector ends with :scope (the anchor): a candidate matches it with `id` as the scope.
    let mut roots: Vec<Id> = Vec::new();
    match comb {
        Combinator::Descendant | Combinator::Child => roots.push(id),
        Combinator::Next | Combinator::Subsequent => {
            let mut at = dom.node(id).next;
            while at != NONE {
                // Each sibling and each descendant a step of the budget (E-3).
                if super::match_step() {
                    return false;
                }
                if dom.kind(at) == ELEMENT {
                    if matches_complex(dom, c, 0, at, id) {
                        return true;
                    }
                    roots.push(at);
                }
                at = dom.node(at).next;
            }
        }
    }
    roots.into_iter().any(|r| dom.descendants(r).any(|d| !super::match_step() && dom.kind(d) == ELEMENT && matches_complex(dom, c, 0, d, id)))
}

impl Dom {
    /// The elements under `root` matching `selector` (tree order; the first only unless `all`); None for an invalid
    /// selector (the surface throws SyntaxError).
    pub fn query(&mut self, root: Id, selector: &str, all: bool) -> Option<Vec<Id>> {
        let parsed = self.parsed_selector(selector)?;
        // Exactly `#id` under a document's tree (not in quirks mode, where it matches ignoring ASCII case): the index's
        // elements of that ID under `root`.
        if let Some(want) = parsed.single_id() {
            let doc = self.root_of(root);
            let quirks = self.quirks.get(&doc).copied() == Some(super::treebuilder::QUIRKS);
            if !quirks && let Some(found) = self.indexed_by_id(root, want, !all) {
                return Some(found);
            }
        }
        let mut out = Vec::new();
        for (n, id) in self.descendants(root).enumerate() {
            // Past the scripts' budget: what was found (the script is stopped as it goes on).
            if n % 256 == 255 && super::past_budget() {
                break;
            }
            if self.kind(id) == ELEMENT && parsed.matches(self, id, root) {
                out.push(id);
                if !all {
                    break;
                }
            }
        }
        Some(out)
    }

    pub fn matches_selector(&mut self, id: Id, selector: &str) -> Option<bool> {
        let parsed = self.parsed_selector(selector)?;
        Some(parsed.matches(self, id, id))
    }

    pub fn closest(&mut self, id: Id, selector: &str) -> Option<Id> {
        let parsed = self.parsed_selector(selector)?;
        let mut at = id;
        while at != NONE {
            if self.kind(at) == ELEMENT && parsed.matches(self, at, id) {
                return Some(at);
            }
            at = self.node(at).parent;
        }
        Some(NONE)
    }

    /// None too for one that asks what a control's value is while no control is marked: the JavaScript surface marks them
    /// and asks again (dom/js/0894-validity.js).
    fn parsed_selector(&mut self, selector: &str) -> Option<std::rc::Rc<Selector>> {
        if let Some(s) = self.selectors.get(selector) {
            return (!s.asks_validity || self.validity.is_some()).then(|| s.clone());
        }
        let parsed = std::rc::Rc::new(Selector::parse(selector)?);
        if self.selectors.len() > 512 {
            self.selectors.clear();
        }
        self.selectors.insert(selector.to_string(), parsed.clone());
        (!parsed.asks_validity || self.validity.is_some()).then_some(parsed)
    }

    pub fn set_state(&mut self, id: Id, bits: u16, on: bool) {
        let n = &mut self.nodes[id as usize];
        if on {
            n.flags |= bits & STATES;
        } else {
            n.flags &= !(bits & STATES);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::treebuilder::parse_document;
    use super::super::Dom;

    fn page(html: &str) -> Dom {
        let mut dom = Dom::new();
        let main = dom.main;
        parse_document(&mut dom, main, html, true);
        dom
    }

    fn ids(dom: &mut Dom, selector: &str) -> Vec<String> {
        let main = dom.main;
        dom.query(main, selector, true)
            .expect("a valid selector")
            .into_iter()
            .map(|e| dom.get_attr(e, "id").unwrap_or("").to_string())
            .collect()
    }

    #[test]
    fn selectors_level_4() {
        let mut dom = page(concat!(
            "<ul id=l><li id=a class='x y'>1<li id=b data-k='v w'>2<li id=c class=x>3<li id=d lang=fr-CA>4</ul>",
            "<p id=p><input id=i type=checkbox checked><input id=j disabled></p><div id=e></div>"
        ));
        assert_eq!(ids(&mut dom, ".x"), ["a", "c"]);
        assert_eq!(ids(&mut dom, "li:nth-child(2n+1)"), ["a", "c"]);
        assert_eq!(ids(&mut dom, "li:nth-last-child(1)"), ["d"]);
        assert_eq!(ids(&mut dom, "li:nth-child(odd of .x)"), ["a"]);
        assert_eq!(ids(&mut dom, "[data-k~=w]"), ["b"]);
        assert_eq!(ids(&mut dom, "[CLASS=X i]"), ["c"]);
        assert_eq!(ids(&mut dom, ":lang(fr)"), ["d"]);
        assert_eq!(ids(&mut dom, "li:not(.x, [data-k])"), ["d"]);
        assert_eq!(ids(&mut dom, ":is(ul, p) > :first-child"), ["a", "i"]);
        assert_eq!(ids(&mut dom, "li + li.x"), ["c"]);
        assert_eq!(ids(&mut dom, "#a ~ li"), ["b", "c", "d"]);
        assert_eq!(ids(&mut dom, ":has(> input:checked)"), ["p"]);
        assert_eq!(ids(&mut dom, "input:disabled"), ["j"]);
        assert_eq!(ids(&mut dom, "div:empty"), ["e"]);
        assert_eq!(ids(&mut dom, "body > :where(ul, div)"), ["l", "e"]);
        assert!(dom.query(dom.main, "li:bogus", true).is_none());
        assert!(dom.query(dom.main, "a[", true).is_none());
        let b = dom.query(dom.main, "#b", false).unwrap()[0];
        let l = dom.query(dom.main, "#l", false).unwrap()[0];
        assert_eq!(dom.closest(b, "ul"), Some(l));
        assert_eq!(dom.matches_selector(b, "ul > li:nth-of-type(2)"), Some(true));
    }

    #[test]
    fn a_selector_of_many_compounds_is_matched_on_a_small_stack_in_linear_time() {
        // The audit's counter-check of 2026-11-25, C-2-bis: matching recursed a compound at a time ('div '.repeat(2999)
        // + 'div' on 3,000 nested divs overflowed a thread of 1 MiB) and tried every ancestor again for each descendant
        // combinator (span and 8 divs over 40 nested divs: 46.7 s). As Blink's SelectorChecker, from a stack, a walk
        // stopping where the rest fails completely.
        std::thread::Builder::new()
            .stack_size(1 << 20)
            .spawn(|| {
                // Nested as a script nests them (the parser puts what is past 512 beside, as Blink's): the DOM's methods.
                let deep = |n: usize| {
                    let mut dom = page("");
                    let body = dom.query(dom.main, "body", false).unwrap()[0];
                    let mut at = body;
                    for _ in 0..n {
                        let div = dom.create_element(dom.main, super::super::NS_HTML, "", "div");
                        dom.insert(at, div, super::super::NONE);
                        at = div;
                    }
                    let leaf = dom.create_element(dom.main, super::super::NS_HTML, "", "p");
                    dom.set_attr(leaf, "id", "leaf");
                    dom.insert(at, leaf, super::super::NONE);
                    dom
                };
                // The audit's chain of 3,000 divs, all of them read by the selector.
                let mut dom = deep(3000);
                let leaf = dom.query(dom.main, "#leaf", false).unwrap()[0];
                let all = format!("{}p", "div ".repeat(3000));
                assert_eq!(dom.matches_selector(leaf, &all), Some(true));
                assert_eq!(dom.matches_selector(leaf, &format!("{}p", "div ".repeat(3001))), Some(false));
                assert_eq!(dom.matches_selector(leaf, &format!("{}p", "div > ".repeat(3000))), Some(true));
                assert_eq!(ids(&mut dom, &all), ["leaf"]);
                let t = std::time::Instant::now();
                let mut dom = deep(40);
                let leaf = dom.query(dom.main, "#leaf", false).unwrap()[0];
                for _ in 0..100 {
                    assert_eq!(dom.matches_selector(leaf, &format!("span {}p", "div ".repeat(8))), Some(false));
                    assert_eq!(dom.matches_selector(leaf, &format!("span ~ {}p", "div ~ ".repeat(8))), Some(false));
                }
                assert!(t.elapsed() < std::time::Duration::from_secs(1), "{:?}", t.elapsed());
                // Siblings: the next and the subsequent, and :is() inside.
                let mut dom = page("<a id=a></a><b id=b></b><i id=c></i><i id=d></i>");
                assert_eq!(ids(&mut dom, "a ~ b + i ~ i"), ["d"]);
                assert_eq!(ids(&mut dom, ":is(a, b) + i"), ["c"]);
                assert_eq!(ids(&mut dom, "b ~ a"), Vec::<String>::new());
            })
            .unwrap()
            .join()
            .unwrap();
    }

    #[test]
    fn selectors_nest_as_deep_as_the_compilers_and_no_deeper() {
        // The bound itself, as the compiler's (a mutant at 65 passed the rest).
        assert_eq!(super::MAX_NESTING, 64);
        // The audit's counter-check of 2026-11-25, C-2: the parser recursed without a bound (:is( 1,000 deep overflowed a
        // thread of 1 MiB). As the Rust compiler's selector::parse: 63 functional pseudo-classes nested read, 64 not (the
        // outermost list counted, 64 lists at most); :not(), :has() and An+B of S forgive nothing, a forgiving :is() or
        // :where() drops the argument that nests too deep and matches nothing there; 100,000 levels at once, on 1 MiB.
        std::thread::Builder::new()
            .stack_size(1 << 20)
            .spawn(|| {
                let nested = |open: &str, n: usize| format!("{}p{}", open.repeat(n), ")".repeat(n));
                let max = super::MAX_NESTING as usize;
                for open in [":not(", ":has(", ":nth-child(2n of "] {
                    assert!(super::Selector::parse(&nested(open, max - 1)).is_some(), "{open} {}", max - 1);
                    assert!(super::Selector::parse(&nested(open, max)).is_none(), "{open} {max}");
                    assert!(super::Selector::parse(&nested(open, 100_000)).is_none(), "{open} 100,000");
                }
                let mut dom = page("<p id=p>x</p>");
                let at_most = nested(":is(", max - 1);
                assert_eq!(ids(&mut dom, &at_most), ["p"]);
                for n in [max, 1000, 100_000] {
                    for open in [":is(", ":where("] {
                        assert_eq!(ids(&mut dom, &nested(open, n)), Vec::<String>::new(), "{open} {n}");
                    }
                }
                let p = dom.query(dom.main, "#p", false).unwrap()[0];
                assert_eq!(dom.matches_selector(p, &nested(":not(", 100_000)), None);
                // closest says none with NONE; an invalid selector with None.
                assert_eq!(dom.closest(p, &nested(":is(", 100_000)), Some(super::NONE));
                assert_eq!(dom.closest(p, &nested(":has(", 100_000)), None);
            })
            .unwrap()
            .join()
            .unwrap();
    }
}
