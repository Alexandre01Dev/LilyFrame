//! The cascade as an inspector shows it (docs/inspector.md): the rules that match an element, each declaration said
//! overridden when another one wins over it, and a table of edits (declarations switched off, values changed,
//! declarations added) that every cascade applies while it is set.

use super::{compare_layers, precedence, unlayered, Cascade, Found, Origin};
use crate::css_parser::{self, Declaration};
use crate::html::{Dom, ElementId};
use crate::selector::{self, Match, MatchState};
use std::collections::HashMap;
use std::cell::RefCell;
use std::rc::Rc;

/// One rule that matches an element (`Cascade::matched_rules`).
#[derive(Clone, Debug, PartialEq)]
pub struct MatchedRule {
    /// The rule's number in the cascade (the sheets' rules counted in order; `i32::MAX` for the element's own style
    /// attribute): with `selectors`, what an edit names it by (`EditKey`).
    pub order: i32,
    /// The style sheet's name: `<style>`, a linked sheet's address, "the browser's defaults", "style attribute".
    pub sheet: String,
    /// The rule's selectors as written (the whole list).
    pub selectors: String,
    /// The specificity of the selector of the list that matched (ids, classes, types).
    pub specificity: (i32, i32, i32),
    /// "user-agent", "author" or "inline".
    pub origin: &'static str,
    /// The cascade layer's path (empty: none).
    pub layer: Vec<i32>,
    /// The @media and @supports conditions it is under, as written.
    pub conditions: Vec<String>,
    /// The pseudo-element it styles (`::before`), None for the element itself.
    pub pseudo: Option<String>,
    pub declarations: Vec<MatchedDeclaration>,
}

/// One declaration of a matched rule.
#[derive(Clone, Debug, PartialEq)]
pub struct MatchedDeclaration {
    pub property: String,
    pub value: String,
    pub important: bool,
    /// Its index in its rule: what an edit names it by (one past the rule's last: added by an edit).
    pub index: i32,
    /// Another declaration of the same property (or a shorthand of it) wins over it.
    pub overridden: bool,
    /// Switched off by an edit: shown, not applied.
    pub disabled: bool,
    /// Its value is an edit's (or the edit added it).
    pub edited: bool,
}

/// Which declaration an edit is for.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct EditKey {
    /// The rule's number (`MatchedRule::order`).
    pub order: i32,
    /// The rule's selectors as written: a rule that took the number of another (a sheet added before it) is not
    /// edited by the other's edits.
    pub selectors: String,
    /// The rule's style sheet (`MatchedRule::sheet`): another page compiled on the same thread (the inspector's own)
    /// whose rule has the same number and selectors is not edited.
    pub sheet: String,
    /// The declaration's index in its rule; past its last, a declaration added to it.
    pub index: i32,
}

/// What an edit does to its declaration.
#[derive(Clone, Debug, PartialEq)]
pub enum DeclarationEdit {
    /// Not applied.
    Disabled,
    /// Applied with this property, value and importance instead (or added, past the rule's last declaration).
    Value(Declaration),
}

/// The edits in force, by rule number.
type EditTable = HashMap<i32, Vec<(String, String, i32, DeclarationEdit)>>;

thread_local! {
    /// The thread's edits (the compiler compiles a page on one thread: the host's that compiles it).
    static EDITS: RefCell<Option<Rc<EditTable>>> = const { RefCell::new(None) };
}

/// Sets the edits every cascade of this thread applies from now on (empty: none). The pages they are for must be
/// compiled again for them to show: a cascade caches nothing while edits are set.
pub fn set_edits(edits: &HashMap<EditKey, DeclarationEdit>) {
    let mut table: EditTable = HashMap::new();
    for (k, e) in edits {
        table.entry(k.order).or_default().push((k.selectors.clone(), k.sheet.clone(), k.index, e.clone()));
    }
    for list in table.values_mut() {
        list.sort_by_key(|(_, _, i, _)| *i);
    }
    let table = (!table.is_empty()).then(|| Rc::new(table));
    EDITS.with(|e| *e.borrow_mut() = table);
}

/// The edits in force, None for none.
pub(super) fn edits() -> Option<Rc<EditTable>> {
    EDITS.with(|e| e.borrow().clone())
}

/// A rule's edits, by its number, selectors and sheet.
pub(super) fn rule_edits<'a>(table: &'a EditTable, order: i32, selectors: &str, sheet: &str) -> impl Iterator<Item = (i32, &'a DeclarationEdit)> + 'a {
    let (selectors, sheet) = (selectors.to_string(), sheet.to_string());
    table.get(&order).into_iter().flatten().filter(move |(s, h, _, _)| *s == selectors && *h == sheet).map(|(_, _, i, e)| (*i, e))
}

/// A rule's declarations as the cascade applies them with `edits`: (index, declaration), the ones switched off left
/// out, the edited ones replaced, the added ones after the rest.
pub(super) fn applied<'a>(declarations: &'a [Rc<Declaration>], edits: Option<&'a EditTable>, order: i32, selectors: &str, sheet: &str) -> Vec<(i32, Rc<Declaration>)> {
    let mut out: Vec<(i32, Rc<Declaration>)> = declarations.iter().enumerate().map(|(i, d)| (i as i32, d.clone())).collect();
    let Some(table) = edits else { return out };
    let mut added = Vec::new();
    for (index, edit) in rule_edits(table, order, selectors, sheet) {
        match (out.iter().position(|(i, _)| *i == index), edit) {
            (Some(at), DeclarationEdit::Disabled) => {
                out.remove(at);
            }
            (Some(at), DeclarationEdit::Value(d)) => out[at].1 = Rc::new(d.clone()),
            (None, DeclarationEdit::Value(d)) if index as usize >= declarations.len() => added.push((index, Rc::new(d.clone()))),
            _ => {}
        }
    }
    out.extend(added);
    out
}

/// Whether a declaration of `longhand` is replaced by a later one of `property`: the same property, or a shorthand
/// that sets it (`margin` over `margin-left`, `border` over `border-top-color`, `font` over `font-size`).
fn sets(property: &str, longhand: &str) -> bool {
    if property == longhand {
        return true;
    }
    let Some(rest) = longhand.strip_prefix(property).and_then(|r| r.strip_prefix('-')) else { return false };
    // What a shorthand of the same prefix leaves alone.
    !matches!((property, rest), ("border", "radius" | "top-left-radius" | "top-right-radius" | "bottom-left-radius" | "bottom-right-radius" | "spacing" | "collapse"))
        && !rest.is_empty()
}

/// The declarations among `found` (in precedence order) that a later one replaces, by their places in it.
fn overridden(found: &[(&str, usize)]) -> Vec<bool> {
    let mut out = vec![false; found.len()];
    for (i, (longhand, _)) in found.iter().enumerate() {
        out[i] = found[i + 1..].iter().any(|(p, _)| sets(p, longhand));
    }
    out
}

impl Cascade {
    /// The rules that match `element` (its own style attribute `inline_style` as one more), highest precedence first,
    /// each declaration said overridden or not, with the edits in force (`set_edits`) shown: switched off, changed or
    /// added. Matched as the page is at rest (no pointer, no focus); the rules for its pseudo-elements after its own.
    pub fn matched_rules(&mut self, dom: &Dom, element: ElementId, inline_style: Option<&str>) -> Vec<MatchedRule> {
        let edits = edits();
        selector::with_state(MatchState::default(), || {
            if self.index.is_none() {
                self.index = Some(Rc::new(super::RuleIndex::new(&self.entries, (0..self.entries.len()).collect())));
            }
            let candidates = self.index.as_ref().unwrap().candidates(dom, element);
            let mut rules: Vec<(MatchedRule, Found)> = Vec::new();
            for candidate in candidates {
                let entry = self.entries[candidate].clone();
                if !entry.conditions.is_empty() && !self.holds(&entry.conditions) {
                    continue;
                }
                if entry.origin == Origin::UserAgent && dom[element].is_foreign() {
                    continue;
                }
                let mut why = None;
                if selector::matches(dom, &entry.selector, element, &mut why) != Match::Yes || entry.unknown.is_some() {
                    continue;
                }
                let s = entry.selector.specificity;
                let mut declarations: Vec<MatchedDeclaration> = entry
                    .declarations
                    .iter()
                    .enumerate()
                    .map(|(i, d)| MatchedDeclaration {
                        property: d.property.clone(),
                        value: d.value.clone(),
                        important: d.important,
                        index: i as i32,
                        overridden: false,
                        disabled: false,
                        edited: false,
                    })
                    .collect();
                if let Some(table) = edits.as_deref() {
                    for (index, edit) in rule_edits(table, entry.order, &entry.selectors, &entry.sheet) {
                        let at = declarations.iter().position(|d| d.index == index);
                        match (at, edit) {
                            (Some(at), DeclarationEdit::Disabled) => declarations[at].disabled = true,
                            (Some(at), DeclarationEdit::Value(d)) => {
                                let m = &mut declarations[at];
                                (m.property, m.value, m.important, m.edited) = (d.property.clone(), d.value.clone(), d.important, true);
                            }
                            (None, DeclarationEdit::Value(d)) => declarations.push(MatchedDeclaration {
                                property: d.property.clone(),
                                value: d.value.clone(),
                                important: d.important,
                                index,
                                overridden: false,
                                disabled: false,
                                edited: true,
                            }),
                            _ => {}
                        }
                    }
                }
                let rule = MatchedRule {
                    order: entry.order,
                    sheet: entry.sheet.to_string(),
                    selectors: entry.selectors.to_string(),
                    specificity: (s.ids, s.classes, s.types),
                    origin: if entry.origin == Origin::UserAgent { "user-agent" } else { "author" },
                    layer: entry.layer.to_vec(),
                    conditions: entry.conditions.to_vec(),
                    pseudo: entry.selector.pseudo_element().map(str::to_string),
                    declarations,
                };
                // (Its place among the others: the precedence of a normal declaration of it.)
                let key = Found {
                    rank: if entry.origin == Origin::UserAgent { 0 } else { 1 },
                    layer: entry.layer.clone(),
                    reverse: false,
                    specificity: s,
                    order: entry.order,
                    index: 0,
                    entry: u32::MAX,
                    value: super::Cascaded { declaration: Rc::new(Declaration { property: String::new(), value: String::new(), important: false }), source: entry.sheet.clone() },
                };
                // A selector list matched by several of its selectors: once, with the highest specificity.
                match rules.iter_mut().find(|(r, _)| r.order == rule.order && r.selectors == rule.selectors && r.pseudo == rule.pseudo) {
                    Some(known) if precedence(&known.1, &key) == std::cmp::Ordering::Less => *known = (rule, key),
                    Some(_) => {}
                    None => rules.push((rule, key)),
                }
            }
            if let Some(inline) = inline_style {
                let declarations: Vec<MatchedDeclaration> = css_parser::parse_declarations(inline)
                    .into_iter()
                    .enumerate()
                    .map(|(i, d)| MatchedDeclaration { property: d.property, value: d.value, important: d.important, index: i as i32, overridden: false, disabled: false, edited: false })
                    .collect();
                let rule = MatchedRule {
                    order: i32::MAX,
                    sheet: "style attribute".into(),
                    selectors: "element.style".into(),
                    specificity: (0, 0, 0),
                    origin: "inline",
                    layer: Vec::new(),
                    conditions: Vec::new(),
                    pseudo: None,
                    declarations,
                };
                let key = Found {
                    rank: 2,
                    layer: unlayered(),
                    reverse: false,
                    specificity: Default::default(),
                    order: i32::MAX,
                    index: 0,
                    entry: u32::MAX,
                    value: super::Cascaded { declaration: Rc::new(Declaration { property: String::new(), value: String::new(), important: false }), source: Rc::from("style attribute") },
                };
                rules.push((rule, key));
            }
            // Each declaration applied, in the cascade's order (importance, layers and origins as the cascade ranks
            // them), for the element and for each pseudo-element apart: what a later one sets is overridden.
            let mut applied: Vec<(Found, usize, usize)> = Vec::new();
            for (r, (rule, key)) in rules.iter().enumerate() {
                for (d, decl) in rule.declarations.iter().enumerate() {
                    if decl.disabled {
                        continue;
                    }
                    let rank = match (rule.origin, decl.important) {
                        ("user-agent", false) => 0,
                        ("user-agent", true) => 5,
                        ("inline", false) => 2,
                        ("inline", true) => 4,
                        (_, false) => 1,
                        (_, true) => 3,
                    };
                    let found = Found { rank, reverse: decl.important, index: decl.index, ..key.clone() };
                    applied.push((found, r, d));
                }
            }
            applied.sort_by(|a, b| precedence(&a.0, &b.0));
            let mut groups: HashMap<Option<String>, Vec<(&str, usize)>> = HashMap::new();
            for (k, (_, r, d)) in applied.iter().enumerate() {
                groups.entry(rules[*r].0.pseudo.clone()).or_default().push((rules[*r].0.declarations[*d].property.as_str(), k));
            }
            let mut beaten = vec![false; applied.len()];
            for list in groups.values() {
                for (i, over) in overridden(list).into_iter().enumerate() {
                    beaten[list[i].1] = over;
                }
            }
            let marks: Vec<(usize, usize, bool)> = applied.iter().zip(beaten).map(|((_, r, d), b)| (*r, *d, b)).collect();
            for (r, d, b) in marks {
                rules[r].0.declarations[d].overridden = b;
            }
            // Highest precedence first, the element's own rules before its pseudo-elements'.
            rules.sort_by(|a, b| {
                a.0.pseudo
                    .is_some()
                    .cmp(&b.0.pseudo.is_some())
                    .then_with(|| b.1.rank.cmp(&a.1.rank))
                    .then_with(|| compare_layers(&b.1.layer, &a.1.layer))
                    .then_with(|| b.1.specificity.cmp(&a.1.specificity))
                    .then_with(|| b.1.order.cmp(&a.1.order))
            });
            rules.into_iter().map(|(r, _)| r).collect()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cascade::{Media, Origin};
    use crate::html;

    fn cascade(css: &str) -> Cascade {
        let mut c = Cascade::new(Media { width: 800.0, height: 600.0, dark: false, scripting: true }, None);
        c.add(css, Origin::Author, "<style>", None, None);
        c
    }

    fn parse_doc(html: &str) -> Dom {
        html::parse(html, false)
    }

    fn element(dom: &Dom, id: &str) -> ElementId {
        dom.find_by_id(crate::html::DOCUMENT, id).unwrap()
    }

    #[test]
    fn matched_rules_come_highest_first_with_what_is_overridden() {
        let dom = parse_doc("<p id=a class='x y' style='color: green'>t</p>");
        let mut c = cascade("p { color: red; margin: 1px } .x { margin-left: 2px; padding: 0 } #a.y { margin: 3px }");
        let e = element(&dom, "a");
        let rules = c.matched_rules(&dom, e, Some("color: green"));
        let names: Vec<&str> = rules.iter().map(|r| r.selectors.as_str()).collect();
        assert_eq!(names, ["element.style", "#a.y", ".x", "p"]);
        let p = &rules[3];
        assert!(p.declarations[0].overridden, "p's color loses to the style attribute's");
        assert!(p.declarations[1].overridden, "p's margin loses to #a.y's");
        let x = &rules[2];
        assert!(x.declarations[0].overridden, ".x's margin-left loses to #a.y's margin, a shorthand of it");
        assert!(!x.declarations[1].overridden);
        assert!(!rules[1].declarations[0].overridden);
        assert!(!rules[0].declarations[0].overridden);
        assert_eq!(rules[1].specificity, (1, 1, 0));
    }

    #[test]
    fn important_and_the_browser_defaults_rank_as_the_cascade_ranks_them() {
        let dom = parse_doc("<div id=a class=x>t</div>");
        let mut c = cascade(".x { color: blue !important } #a { color: red }");
        c.add("div { display: block }", Origin::UserAgent, "the browser's defaults", None, None);
        let rules = c.matched_rules(&dom, element(&dom, "a"), None);
        let x = rules.iter().find(|r| r.selectors == ".x").unwrap();
        let a = rules.iter().find(|r| r.selectors == "#a").unwrap();
        assert!(!x.declarations[0].overridden, "!important wins over a higher specificity");
        assert!(a.declarations[0].overridden);
        let ua = rules.last().unwrap();
        assert_eq!(ua.origin, "user-agent");
        assert!(!ua.declarations[0].overridden);
    }

    #[test]
    fn edits_switch_off_change_and_add_declarations_in_both_the_cascade_and_its_view() {
        let dom = parse_doc("<p id=a class=x>t</p>");
        let css = ".x { color: red; margin: 1px } p { color: blue }";
        let mut c = cascade(css);
        let e = element(&dom, "a");
        let x = c.matched_rules(&dom, e, None).into_iter().find(|r| r.selectors == ".x").unwrap();
        let key = |index| EditKey { order: x.order, selectors: x.selectors.clone(), sheet: x.sheet.clone(), index };
        let mut edits = HashMap::new();
        edits.insert(key(0), DeclarationEdit::Disabled);
        edits.insert(key(1), DeclarationEdit::Value(Declaration { property: "margin".into(), value: "4px".into(), important: false }));
        edits.insert(key(2), DeclarationEdit::Value(Declaration { property: "padding".into(), value: "5px".into(), important: false }));
        set_edits(&edits);
        let applied: Vec<String> = c.cascade(&dom, e, None, &mut Vec::new()).iter().map(|c| format!("{}:{}", c.declaration.property, c.declaration.value)).collect();
        let rules = c.matched_rules(&dom, e, None);
        set_edits(&HashMap::new());
        assert_eq!(applied, ["color:blue", "margin:4px", "padding:5px"], "red switched off: p's blue applies");
        let x = rules.iter().find(|r| r.selectors == ".x").unwrap();
        assert!(x.declarations[0].disabled && !x.declarations[0].overridden);
        assert!(x.declarations[1].edited && x.declarations[1].value == "4px");
        assert_eq!((x.declarations[2].property.as_str(), x.declarations[2].index), ("padding", 2));
        let p = rules.iter().find(|r| r.selectors == "p").unwrap();
        assert!(!p.declarations[0].overridden, "with .x's color off, p's applies");
        // The edits gone, the cascade is as before (nothing of them cached).
        let after: Vec<String> = c.cascade(&dom, e, None, &mut Vec::new()).iter().map(|c| format!("{}:{}", c.declaration.property, c.declaration.value)).collect();
        assert_eq!(after, ["color:blue", "color:red", "margin:1px"]);
    }

    #[test]
    fn an_edit_is_not_applied_to_another_rule_that_took_the_number() {
        let dom = parse_doc("<p id=a class=x>t</p>");
        let mut c = cascade(".x { color: red }");
        let mut edits = HashMap::new();
        edits.insert(EditKey { order: 0, selectors: ".y".into(), sheet: "<style>".into(), index: 0 }, DeclarationEdit::Disabled);
        set_edits(&edits);
        let applied = c.cascade(&dom, element(&dom, "a"), None, &mut Vec::new()).len();
        set_edits(&HashMap::new());
        assert_eq!(applied, 1);
        // Nor to the same rule of another sheet (another page's, compiled on the same thread).
        let mut edits = HashMap::new();
        edits.insert(EditKey { order: 0, selectors: ".x".into(), sheet: "inspector.css".into(), index: 0 }, DeclarationEdit::Disabled);
        set_edits(&edits);
        let mut c = cascade(".x { color: red }");
        let applied = c.cascade(&dom, element(&dom, "a"), None, &mut Vec::new()).len();
        set_edits(&HashMap::new());
        assert_eq!(applied, 1);
    }

    #[test]
    fn pseudo_element_rules_come_after_and_are_overridden_among_themselves() {
        let dom = parse_doc("<p id=a>t</p>");
        let mut c = cascade("p::before { content: 'a' } #a::before { content: 'b' } p { color: red }");
        let rules = c.matched_rules(&dom, element(&dom, "a"), None);
        assert_eq!(rules[0].selectors, "p");
        assert!(!rules[0].declarations[0].overridden);
        assert_eq!(rules[1].pseudo.as_deref(), Some("before"));
        assert_eq!(rules[1].selectors, "#a::before");
        assert!(rules[2].declarations[0].overridden);
    }
}
