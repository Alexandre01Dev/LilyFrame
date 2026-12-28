//! What the rules an element matches declare, weighed once for all the elements that match the same ones. A page's
//! elements match few sets of rules (react.dev's 1,297 elements some 300), but each declaration was a record of its own,
//! sorted among the others for each element alike and listed again for each element: a third of compiling that page,
//! whose every element has a hundred declarations for its `::before`, `::after` and `::backdrop` (Tailwind's). The rules
//! are weighed here, not their declarations, and the list is one for all that match them.

use super::*;
use crate::atom::Atom;
use crate::compiler::{is_movable, movable, Movable, PageMoves};

/// How far above the element the root is that `rule` matches with, `ups` being sorted; None for a rule of no @scope.
fn up_of(ups: &[(u32, u16)], rule: u32) -> Option<u16> {
    ups.binary_search_by_key(&rule, |up| up.0).ok().map(|at| ups[at].1)
}

/// Past so many lists, those known are let go.
const MOST: usize = 8_192;

/// What a set of rules declares for the element itself, lowest precedence first (`precedence`): each declaration by its
/// rule (its place in `Cascade::entries`) and its index there, 8 bytes.
#[derive(Default)]
pub(super) struct Declared {
    at: Box<[(u32, u32)]>,
    /// How many are normal, then how many are normal or an author's important ones: the style attribute's normal
    /// declarations go after the first, its important ones after the second.
    normal: usize,
    author: usize,
    /// Whether one of them takes others' place (`resets`).
    resets: bool,
    /// The list as `Computed` reads it, while a pass runs (`Cascade::keep_lists`).
    kept: RefCell<Option<Rc<Sheets>>>,
}

impl Declared {
    pub(super) fn places(&self) -> &[(u32, u32)] {
        &self.at
    }

    /// The same declarations, their rules at other places.
    pub(super) fn moved(&self, to: impl Fn((u32, u32)) -> (u32, u32)) -> Declared {
        Declared { at: self.at.iter().map(|&at| to(at)).collect(), kept: RefCell::default(), ..*self }
    }

    /// Whether every rule it names is there, with its declaration (the rules only grow, and clear the matches kept when
    /// they do).
    pub(super) fn fits(&self, entries: &[Rc<Entry>]) -> bool {
        self.kept.borrow().is_some() || self.at.iter().all(|&(at, i)| entries.get(at as usize).is_some_and(|e| (i as usize) < e.declarations.len()))
    }
}

/// What the style sheets declare for an element, as `Computed` reads it, `revert` and `all` resolved.
#[derive(Debug, Default)]
pub struct Sheets {
    list: Box<[Cascaded]>,
    /// The properties whose presentational hints they roll back too (`resolved`); none for nearly every element.
    reverts: Box<[String]>,
    /// Of which declarations they are, not of what these say: two lists of the same ones have the same.
    pub(crate) hash: u64,
    /// What the cache of computed values asks of them, once asked (`MatchedKey`).
    pub(crate) plain: std::cell::OnceCell<bool>,
    pub(crate) insets: std::cell::OnceCell<bool>,
    /// Those a transition may move by declarations of the moment, once asked (`compiler::changes`), for a page that has this
    /// (`PageMoves`): the last one that asked.
    movable: std::cell::RefCell<Option<(PageMoves, Option<Movable>)>>,
}

impl Sheets {
    fn new((list, reverts): (Vec<Cascaded>, Vec<String>)) -> Sheets {
        use std::hash::{BuildHasher, Hash};
        let mut hash = identity(list.iter().map(|c| &c.declaration));
        if !reverts.is_empty() {
            let mut h = crate::fast::Seeded::default().build_hasher();
            (hash, &reverts).hash(&mut h);
            hash = std::hash::Hasher::finish(&h);
        }
        Sheets { list: list.into(), reverts: reverts.into(), hash, ..Sheets::default() }
    }
}

impl std::ops::Deref for Sheets {
    type Target = [Cascaded];
    fn deref(&self) -> &[Cascaded] {
        &self.list
    }
}

/// The same declarations, each the rule's own.
impl PartialEq for Sheets {
    fn eq(&self, other: &Sheets) -> bool {
        self.hash == other.hash
            && self.list.len() == other.list.len()
            && self.reverts == other.reverts
            && self.list.iter().zip(&other.list).all(|(a, b)| Rc::ptr_eq(&a.declaration, &b.declaration))
    }
}

/// What was found for a page of this kind, or `find`'s.
fn kept_for<T: Clone>(kept: &std::cell::RefCell<Option<(PageMoves, T)>>, page: PageMoves, find: impl FnOnce() -> T) -> T {
    if let Some((of, found)) = kept.borrow().as_ref()
        && *of == page
    {
        return found.clone();
    }
    let found = find();
    *kept.borrow_mut() = Some((page, found.clone()));
    found
}

fn identity<'a>(declarations: impl Iterator<Item = &'a Rc<Declaration>>) -> u64 {
    use std::hash::{BuildHasher, Hasher};
    let mut h = crate::fast::Seeded::default().build_hasher();
    declarations.for_each(|d| h.write_usize(Rc::as_ptr(d) as usize));
    h.finish()
}

/// An element's own declarations, lowest precedence first: the style sheets', shared by all that match the same rules,
/// with its style attribute's among them.
pub struct Own {
    pub(crate) sheets: Rc<Sheets>,
    /// The style attribute's, in its order; None without any.
    pub(crate) inline: Option<Rc<[Rc<Declaration>]>>,
    /// Both together, when there is a style attribute.
    all: Option<Vec<Cascaded>>,
    /// `Sheets::reverts` of both together, when one of them takes others' place.
    reverts: Option<Box<[String]>>,
}

impl Own {
    /// HTML's presentational hints without those a `revert` rolls back: they are the author's (CSS Cascade 5 §6.1, §7.3.1).
    pub(crate) fn hinted(&self, mut hints: Vec<Declaration>) -> Vec<Declaration> {
        let reverts = self.reverts.as_deref().unwrap_or(&self.sheets.reverts);
        if !reverts.is_empty() {
            hints.retain(|hint| !reverts.iter().any(|property| rolled_back(property, &hint.property)));
        }
        hints
    }

    /// Those a transition may move by declarations of the moment, HTML's and SVG's presentational ones (`hints`) first.
    pub(crate) fn movable(&self, hints: &[Declaration], page: PageMoves) -> Option<Movable> {
        if self.all.is_none() && !hints.iter().any(|d| is_movable(d, page)) {
            return kept_for(&self.sheets.movable, page, || movable(self.sheets.iter().map(|c| &c.declaration), page));
        }
        let hints: Vec<Rc<Declaration>> = hints.iter().filter(|d| is_movable(d, page)).cloned().map(Rc::new).collect();
        movable(hints.iter().chain(self.iter().map(|c| &c.declaration)), page)
    }
}

impl std::ops::Deref for Own {
    type Target = [Cascaded];
    fn deref(&self) -> &[Cascaded] {
        self.all.as_deref().unwrap_or(&self.sheets)
    }
}

/// The declarations the rules give an element's pseudo-elements, each by its pseudo-element's name, lowest precedence
/// first.
#[derive(Debug, Default)]
pub struct Generated {
    list: Box<[(Atom, Cascaded)]>,
    /// As `Sheets::hash`.
    pub(crate) hash: u64,
    /// Whether one is of a pseudo-element the element's own values read: its selection, its scrollbars.
    pub(crate) read_by_element: bool,
    /// Those of `::before` and of `::after` a transition may move by declarations of the moment, once asked.
    movable: std::cell::RefCell<Option<(PageMoves, [Option<Movable>; 2])>>,
}

/// One list, shared by all that keep it (a page styled with Tailwind has a hundred for each of its elements).
pub type OfPseudo = Rc<Generated>;

impl Generated {
    fn new(mut list: Vec<(Atom, Cascaded)>) -> Generated {
        list.retain(|(name, c)| takes(name, &c.declaration.property));
        let hash = identity(list.iter().map(|(_, c)| &c.declaration));
        let read_by_element = list.iter().any(|(name, _)| name == "selection" || name.starts_with("-webkit-scrollbar"));
        Generated { list: list.into(), hash, read_by_element, movable: Default::default() }
    }

    /// Those of `::before` (0) or `::after` (1) a transition may move by declarations of the moment.
    pub(crate) fn movable(&self, which: usize, page: PageMoves) -> Option<Movable> {
        let of = |name: &str| movable(self.list.iter().filter(|(of, _)| *of == name).map(|(_, c)| &c.declaration), page);
        let [before, after] = kept_for(&self.movable, page, || [of("before"), of("after")]);
        if which == 0 { before } else { after }
    }
}

impl std::ops::Deref for Generated {
    type Target = [(Atom, Cascaded)];
    fn deref(&self) -> &[(Atom, Cascaded)] {
        &self.list
    }
}

impl PartialEq for Generated {
    fn eq(&self, other: &Generated) -> bool {
        self.hash == other.hash
            && self.list.len() == other.list.len()
            && self.list.iter().zip(&other.list).all(|(a, b)| Rc::ptr_eq(&a.1.declaration, &b.1.declaration) && a.0 == b.0)
    }
}

/// Whether a pseudo-element takes a property: `::first-line`, `::first-letter` and `::marker` take a few alone, by the names
/// they are written with (CSS Pseudo-Elements 4 §2.1.1, §2.3.2 and §4.2, as Chromium 152: `padding-top` but no
/// `padding-block-start` on a first letter, no `display` or `position` on any).
fn takes(pseudo: &str, property: &str) -> bool {
    let of = |starts: &[&str], names: &[&str]| starts.iter().any(|start| property.starts_with(start)) || names.contains(&property);
    let line = || {
        of(
            &["--", "font", "background", "text-decoration", "text-underline"],
            &[
                "color", "line-height", "letter-spacing", "word-spacing", "text-transform", "text-shadow", "text-justify", "vertical-align", "opacity", "visibility",
                "box-shadow", "-webkit-font-smoothing", "-webkit-font-feature-settings", "-webkit-background-clip", "-webkit-background-origin", "-webkit-background-size",
                "-webkit-box-shadow", "-webkit-opacity",
            ],
        )
    };
    match pseudo {
        "first-line" => line() || matches!(property, "ruby-position"),
        "first-letter" => {
            line()
                || matches!(property, "padding" | "padding-top" | "padding-right" | "padding-bottom" | "padding-left" | "float" | "initial-letter")
                || of(&["border", "-webkit-border", "margin", "-webkit-margin", "corner-"], &[]) && !matches!(property, "border-collapse" | "border-shape" | "margin-trim")
        }
        "marker" | "before::marker" | "after::marker" => of(
            &["--", "font", "text-emphasis", "-webkit-text-emphasis", "animation", "-webkit-animation", "transition", "-webkit-transition"],
            &[
                "color", "content", "cursor", "direction", "hyphens", "letter-spacing", "word-spacing", "line-break", "line-height", "overflow-wrap", "word-wrap", "tab-size",
                "text-combine-upright", "text-decoration-skip-ink", "text-orientation", "-webkit-text-orientation", "text-shadow", "text-transform", "text-wrap",
                "text-wrap-style", "unicode-bidi", "word-break", "-webkit-font-feature-settings",
            ],
        ),
        _ => true,
    }
}

/// The lists made so far, by their rules (in order): those of the elements' own, and of their pseudo-elements.
#[derive(Default)]
pub(super) struct Weighed {
    own: HashMap<Box<[u32]>, Rc<Declared>>,
    generated: HashMap<Box<[u32]>, OfPseudo>,
    /// While a pass runs, the lists that keep what `Computed` reads of them.
    passing: bool,
    kept: Vec<Rc<Declared>>,
}

impl Weighed {
    pub(super) fn clear(&mut self) {
        self.own.clear();
        self.generated.clear();
    }

    pub(super) fn let_go(&mut self) {
        *self = Weighed { passing: self.passing, kept: std::mem::take(&mut self.kept), ..Weighed::default() };
    }
}

impl Cascade {
    /// Whether the lists keep what `Computed` reads of them, 24 bytes a declaration: while a pass computes the values of
    /// many elements.
    pub(crate) fn keep_lists(&mut self, on: bool) {
        self.weighed.passing = on;
        if !on {
            for declared in std::mem::take(&mut self.weighed.kept) {
                *declared.kept.borrow_mut() = None;
            }
        }
    }

    /// What these rules (in order, each once) declare: for the element they match, and for its pseudo-elements.
    pub(super) fn weighed(&mut self, rules: &[u32]) -> (Rc<Declared>, OfPseudo) {
        self.weighed_scoped(rules, &[])
    }

    /// `weighed`, for those of an @scope (`ups`) with how far above the element the root each matches with is
    /// (`Found::up`).
    pub(super) fn weighed_scoped(&mut self, rules: &[u32], ups: &[(u32, u16)]) -> (Rc<Declared>, OfPseudo) {
        let (mut own, mut generated) = (Vec::with_capacity(rules.len()), Vec::new());
        for &rule in rules {
            let entry = &self.entries[rule as usize];
            if entry.declarations.is_empty() {
                continue;
            }
            if entry.selector.pseudo_element().is_some() { &mut generated } else { &mut own }.push(rule);
        }
        let ups = &{
            let mut by_rule = ups.to_vec();
            by_rule.sort_unstable();
            by_rule
        }[..];
        // (Lists of the same rules with other roots are others: past the end of the rules, no rule's place.)
        let keyed = |rules: &[u32]| -> Box<[u32]> {
            let ups = rules.iter().filter_map(|&rule| Some([u32::MAX, rule, u32::from(up_of(ups, rule)?)]));
            rules.iter().copied().chain(ups.flatten()).collect()
        };
        let (own_key, generated_key) = if ups.is_empty() { (None, None) } else { (Some(keyed(&own)), Some(keyed(&generated))) };
        if self.weighed.own.len().max(self.weighed.generated.len()) >= MOST {
            self.weighed.clear();
        }
        let declared = match self.weighed.own.get(own_key.as_deref().unwrap_or(&own)) {
            Some(known) => known.clone(),
            None => {
                let new = Rc::new(self.weigh(&mut own.clone(), ups));
                self.weighed.own.insert(own_key.unwrap_or_else(|| own.into()), new.clone());
                new
            }
        };
        let of_pseudo = match self.weighed.generated.get(generated_key.as_deref().unwrap_or(&generated)) {
            Some(known) => known.clone(),
            None => {
                let new = Rc::new(self.weigh_generated(&generated, ups));
                self.weighed.generated.insert(generated_key.unwrap_or_else(|| generated.into()), new.clone());
                new
            }
        };
        (declared, of_pseudo)
    }

    /// The rules' declarations sorted (`precedence`), which these rules are: those of one have the same place among the
    /// others', but the important ones.
    fn weigh(&self, rules: &mut Vec<u32>, ups: &[(u32, u16)]) -> Declared {
        let entry = |rule: u32| &*self.entries[rule as usize];
        let browser = |rule: u32| entry(rule).origin == Origin::UserAgent;
        let layered = |a: u32, b: u32| {
            let (a, b) = (entry(a), entry(b));
            a.context().cmp(&b.context()).then_with(|| if Rc::ptr_eq(&a.layer, &b.layer) { Ordering::Equal } else { compare_layers(&a.layer, &b.layer) })
        };
        let up = |rule: u32| up_of(ups, rule).unwrap_or(scope::UNSCOPED);
        let among = |a: u32, b: u32| {
            let specific = entry(a).selector.specificity.cmp(&entry(b).selector.specificity);
            let nearer = if ups.is_empty() { specific } else { specific.then_with(|| up(b).cmp(&up(a))) };
            nearer.then_with(|| self.orders[a as usize].cmp(&self.orders[b as usize]))
        };
        rules.sort_by(|&a, &b| browser(b).cmp(&browser(a)).then_with(|| layered(a, b)).then_with(|| among(a, b)));
        // (One rule by two of its selectors, `a, .b` on a link of that class, at the same place: once is enough.)
        rules.dedup_by(|a, b| {
            let (of, before) = (entry(*a), entry(*b));
            Rc::ptr_eq(&of.rule, &before.rule)
                && of.selector.specificity == before.selector.specificity
                && of.context() == before.context()
                && of.selector.pseudo_element() == before.selector.pseudo_element()
        });
        let mut at = Vec::with_capacity(rules.iter().map(|&rule| entry(rule).declarations.len()).sum());
        let (mut important, mut resetting) = (false, false);
        for &rule in rules.iter() {
            for (i, d) in entry(rule).declarations.iter().enumerate() {
                resetting |= resets(d);
                if d.important {
                    important = true;
                } else {
                    at.push((rule, i as u32));
                }
            }
        }
        let normal = at.len();
        let mut author = normal;
        if important {
            rules.sort_by(|&a, &b| browser(a).cmp(&browser(b)).then_with(|| layered(b, a)).then_with(|| among(a, b)));
            for &rule in rules.iter() {
                at.extend(entry(rule).declarations.iter().enumerate().filter(|(_, d)| d.important).map(|(i, _)| (rule, i as u32)));
                if !browser(rule) {
                    author = at.len();
                }
            }
        }
        Declared { at: at.into(), normal, author, resets: resetting, kept: RefCell::default() }
    }

    fn weigh_generated(&self, rules: &[u32], ups: &[(u32, u16)]) -> Generated {
        if rules.is_empty() {
            return Generated::default();
        }
        let declared = self.weigh(&mut rules.to_vec(), ups);
        let mut last: Option<(u32, Atom)> = None;
        let mut name = |rule: u32| match &last {
            Some((of, name)) if *of == rule => name.clone(),
            _ => {
                let name = Atom::new(self.entries[rule as usize].selector.pseudo_element().unwrap_or_default());
                last = Some((rule, name.clone()));
                name
            }
        };
        if !declared.resets {
            return Generated::new(declared.at.iter().map(|&(rule, i)| (name(rule), self.cascaded(rule, i))).collect());
        }
        Generated::new(resolved_by_name(declared.at.iter().map(|&(rule, i)| (name(rule), self.found_at(rule, i))).collect()))
    }

    fn cascaded(&self, rule: u32, index: u32) -> Cascaded {
        let entry = &self.entries[rule as usize];
        Cascaded { declaration: entry.declarations[index as usize].clone(), source: entry.sheet.clone() }
    }

    fn found_at(&self, rule: u32, index: u32) -> Found {
        let entry = &self.entries[rule as usize];
        entry.found(self.orders[rule as usize], index as usize, &entry.declarations[index as usize])
    }

    /// The list as `Computed` reads it, made once a pass.
    fn sheets(&mut self, declared: &Rc<Declared>) -> Rc<Sheets> {
        if let Some(sheets) = &*declared.kept.borrow() {
            return sheets.clone();
        }
        let sheets = Rc::new(Sheets::new(if declared.resets {
            resolved(declared.at.iter().map(|&(rule, i)| self.found_at(rule, i)).collect())
        } else {
            (declared.at.iter().map(|&(rule, i)| self.cascaded(rule, i)).collect(), Vec::new())
        }));
        if self.weighed.passing {
            *declared.kept.borrow_mut() = Some(sheets.clone());
            self.weighed.kept.push(declared.clone());
        }
        sheets
    }

    /// An element's declarations: these of the rules it matches, and its style attribute's; none past the matching's
    /// budget.
    pub(super) fn own(&mut self, declared: &Rc<Declared>, style: Option<&str>) -> Own {
        let sheets = self.sheets(declared);
        let inline = style.filter(|s| !s.is_empty()).map(|text| self.inline_styles.read(text)).filter(|list| !list.is_empty());
        let Some(inline) = inline else { return Own { sheets, inline: None, all: None, reverts: None } };
        let source = self.inline_styles.source();
        let cascaded = |d: &Rc<Declaration>| Cascaded { declaration: d.clone(), source: source.clone() };
        let mut reverts = None;
        let all = if declared.resets || inline.iter().any(|d| resets(d)) {
            // (Each list is in order (`weigh`): the style attribute's go between.)
            let of_rules = |at: &[(u32, u32)]| at.iter().map(|&(rule, i)| self.found_at(rule, i)).collect::<Vec<_>>();
            let of_style = |important: bool| {
                let of = inline.iter().enumerate().filter(move |(_, d)| d.important == important);
                of.map(|(i, d)| Found::inline(i, cascaded(d))).collect::<Vec<_>>()
            };
            let (normal, author) = (declared.normal, declared.author);
            let (all, past) = resolved([of_rules(&declared.at[..normal]), of_style(false), of_rules(&declared.at[normal..author]), of_style(true), of_rules(&declared.at[author..])].concat());
            reverts = Some(past.into());
            all
        } else {
            let mut all = Vec::with_capacity(sheets.len() + inline.len());
            all.extend_from_slice(&sheets[..declared.normal]);
            all.extend(inline.iter().filter(|d| !d.important).map(cascaded));
            all.extend_from_slice(&sheets[declared.normal..declared.author]);
            all.extend(inline.iter().filter(|d| d.important).map(cascaded));
            all.extend_from_slice(&sheets[declared.author..]);
            all
        };
        Own { sheets, inline: Some(inline), all: Some(all), reverts }
    }

    /// The same from declarations found one by one, those of an inspector's edits: none is kept.
    pub(super) fn own_edited(&mut self, mut found: Vec<Found>, style: Option<&str>) -> Own {
        if let Some(text) = style.filter(|s| !s.is_empty()) {
            let source = self.inline_styles.source();
            let read = self.inline_styles.read(text);
            found.extend(read.iter().enumerate().map(|(i, d)| Found::inline(i, Cascaded { declaration: d.clone(), source: source.clone() })));
        }
        found.sort_by(precedence);
        Own { sheets: Rc::new(Sheets::new(resolved(found))), inline: None, all: None, reverts: None }
    }

    pub(super) fn generated_edited(mut generated: Vec<(Atom, Found)>) -> OfPseudo {
        generated.sort_by(|a, b| precedence(&a.1, &b.1));
        Rc::new(Generated::new(resolved_by_name(generated)))
    }
}

impl Own {
    pub(super) fn none() -> Own {
        Own { sheets: Rc::default(), inline: None, all: None, reverts: None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::html::parse;

    /// The declarations weighed by their rules come in the order they have weighed one by one, whatever their origins,
    /// layers, importance, specificity and order, the style attribute's at its place.
    #[test]
    fn rules_weighed_whole_give_the_order_of_their_declarations() {
        let mut c = Cascade::new(Media { width: 800.0, height: 600.0, dark: false, scripting: true }, None);
        c.add("p { a: ua; b: ua !important } .x { c: ua !important; d: ua }", Origin::UserAgent, "ua", None, None);
        c.add(
            "@layer one, two; @layer two { p { e: 1; f: 2 !important } } @layer one { p.x { e: 3; f: 4 !important; g: 5 } }
             p, .x, #i { h: 6; i: 7 !important; h: 8 } .x { f: 9 !important; e: 10 } #i { j: 11; e: 12 } p.x { k: 13 !important }
             .x, .y { l: 14 } p::before { m: 15; n: 16 !important } .x::before, #i::before { m: 17 !important; n: 18 } .none { }",
            Origin::Author,
            "s",
            None,
            None,
        );
        let dom = parse("<!doctype html><p id=i class='x y none'>x</p>", false);
        let p = dom.find_by_id(crate::html::DOCUMENT, "i").unwrap();
        let said = |list: &[Cascaded]| list.iter().map(|c| format!("{}{}", c.declaration.property, c.declaration.value)).collect::<Vec<_>>();
        for style in [None, Some("o: 19; f: 20 !important; e: 21"), Some("")] {
            let mut pseudo = Vec::new();
            let own = c.cascade(&dom, p, style, &mut pseudo);
            let matched = c.matched_rules[&p].1.clone();
            let mut found: Vec<Found> = matched.at.iter().rev().map(|&(rule, i)| c.found_at(rule, i)).collect();
            let inline = css_parser::parse_declarations(style.unwrap_or_default());
            found.extend(inline.into_iter().enumerate().map(|(i, d)| Found::inline(i, Cascaded { declaration: Rc::new(d), source: Rc::from("") })));
            found.sort_by(precedence);
            assert_eq!(said(&own), said(&found.into_iter().map(|f| f.value).collect::<Vec<_>>()));
            // (Its three selectors match: at two places, by their two specificities under the id's.)
            assert_eq!(own.iter().filter(|c| c.declaration.value == "8").count(), 3);
            assert_eq!(own.iter().filter(|c| c.declaration.value == "14").count(), 1);
            let before: Vec<String> = pseudo.iter().map(|(name, c)| format!("{name} {}", c.declaration.value)).collect();
            assert_eq!(before, ["before 15", "before 18", "before 18", "before 16", "before 17", "before 17"]);
        }
    }

    /// The elements that match the same rules share one list, also those that are not alike to the rules; the lists are
    /// let go with the pass.
    #[test]
    fn elements_that_match_the_same_rules_share_their_list() {
        let mut c = Cascade::new(Media { width: 800.0, height: 600.0, dark: false, scripting: true }, None);
        c.add(".a { color: red } *::before { left: 0 } .b i { top: 0 } .c { }", Origin::Author, "s", None, None);
        let dom = parse("<!doctype html><p id=x class=a></p><p id=y class='a b'></p><p id=z class='a c'></p><p id=w></p>", false);
        let of = |name: &str| dom.find_by_id(crate::html::DOCUMENT, name).unwrap();
        c.keep_lists(true);
        let [x, y, z, w] = ["x", "y", "z", "w"].map(|name| c.cascade_shared(&dom, of(name), None));
        assert!(Rc::ptr_eq(&x.0.sheets, &y.0.sheets) && Rc::ptr_eq(&x.0.sheets, &z.0.sheets) && !Rc::ptr_eq(&x.0.sheets, &w.0.sheets));
        assert!(Rc::ptr_eq(&x.1, &w.1) && x.1.len() == 1 && !x.1.read_by_element);
        let styled = c.cascade_shared(&dom, of("y"), Some("color: blue"));
        assert!(Rc::ptr_eq(&x.0.sheets, &styled.0.sheets) && styled.0.len() == 2 && x.0.len() == 1);
        c.keep_lists(false);
        let again = c.cascade_shared(&dom, of("x"), None);
        assert!(!Rc::ptr_eq(&x.0.sheets, &again.0.sheets) && *x.0.sheets == *again.0.sheets);
        assert_eq!(Rc::strong_count(&again.0.sheets), 1);
    }
}
