//! The rules the elements of a page match, found once for those alike: what a script adds is most often what is there
//! already, another card of a list, another comment, its hundred elements each matched against the page's rules again
//! (YouTube's: 0.1 ms each of them, a second for a screen of comments).
//!
//! Most rules read only the names and the attributes of the element and of those above it (`plain`): two elements that
//! are the same to these rules, under elements that are, match the same ones (`Reads`, the signature the kept matches
//! have). The other rules, which look at the siblings, the state of the pointer, what is inside or the container, are
//! tried on each element.

use super::kept::{ByHash, Reads};
use super::*;
use crate::html::DOCUMENT;

/// Past so many signatures or class lists, those known are let go.
const MOST: usize = 20_000;

/// Past so many lists of the other rules for one signature, they are weighed again.
const MOST_WITH: usize = 16;

/// What the elements of one signature match.
struct Alikes {
    /// The plain rules, in order.
    rules: Box<[u32]>,
    found: Rc<[(u32, u32)]>,
    pseudo: OfPseudo,
    /// With such other rules besides.
    with: RefCell<Vec<(Box<[u32]>, Rc<[(u32, u32)]>, OfPseudo)>>,
}

pub(super) struct Alike {
    reads: Rc<Reads>,
    /// The rules that are not plain, tried on each element.
    others: Option<Rc<RuleIndex>>,
    shared: ByHash<Rc<Alikes>>,
    /// Each class list met, as the rules read it on the element and above one.
    classes: HashMap<Box<str>, [u64; 2]>,
    /// What the rules read of an element and of those above it, for the elements inside it; in one pass.
    above: ByHash<u64>,
    pass: u64,
}

thread_local! {
    static ON: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

/// Whether the elements alike share their matches on this thread, for the tests that compare a page with and without.
#[doc(hidden)]
pub fn set_alike(on: bool) {
    ON.with(|c| c.set(on));
}

/// Whether the rule matches by the names and the attributes of its element and of those above it alone.
fn is_plain(entry: &Entry) -> bool {
    match entry.plain.get() {
        Some(plain) => plain,
        None => {
            let plain = entry.unknown.is_none()
                && (entry.sheets == EVERY_TREE || entry.sheets == DOCUMENT_SHEETS)
                && !entry.conditions.iter().any(|c| c.starts_with(CONTAINER_MARK))
                && plain_selector(&entry.selector);
            entry.plain.set(Some(plain));
            plain
        }
    }
}

fn plain_selector(selector: &Complex) -> bool {
    selector.combinators.iter().all(|c| matches!(c, b' ' | b'>'))
        && selector.compounds.iter().flat_map(|c| c.parts.iter()).all(|part| match part {
            Simple::Type(_) | Simple::Id(_) | Simple::Class(_) => true,
            // (What is written in these is each element's own: read, no two would be alike.)
            Simple::Attribute(a) => a.op.is_none() || !["href", "src", "style", "title"].iter().any(|n| a.name.eq_ignore_ascii_case(n)),
            Simple::Pseudo(p) => match p.name.as_str() {
                "not" | "is" | "where" | "matches" => p.selectors.as_ref().is_some_and(|l| l.selectors.iter().all(plain_selector)),
                "root" | "scope" | "defined" | "link" | "any-link" | "-webkit-any-link" => true,
                _ => false,
            },
        })
}

impl Alike {
    fn new(entries: &[Rc<Entry>]) -> Alike {
        let mut reads = Reads::default();
        let others = read(entries, 0..entries.len(), &mut reads);
        Alike::of(Rc::new(reads), Some(others).filter(|o| !o.is_empty()).map(|o| Rc::new(RuleIndex::new(entries, o))))
    }

    fn of(reads: Rc<Reads>, others: Option<Rc<RuleIndex>>) -> Alike {
        Alike { reads, others, shared: Default::default(), classes: HashMap::new(), above: Default::default(), pass: 0 }
    }

    /// The same for `entries`, whose rules from `first` to `was` are now those from `first` to `now`: what the rules
    /// gone read is still read, which only tells apart elements that are alike.
    pub(super) fn spliced(&self, entries: &[Rc<Entry>], first: usize, was: usize, now: usize) -> Alike {
        let mut reads = self.reads.clone();
        let added = if first == now { Vec::new() } else { read(entries, first..now, Rc::make_mut(&mut reads)) };
        let others = match &self.others {
            Some(old) if first == was && first == now => Some(old.clone()),
            Some(old) => Some(Rc::new(RuleIndex::spliced(old, entries, first, was, now, added))),
            None => (!added.is_empty()).then(|| Rc::new(RuleIndex::new(entries, added))),
        };
        let others = others.filter(|o| !o.rules.is_empty());
        let classes = if Rc::ptr_eq(&reads, &self.reads) { self.classes.clone() } else { HashMap::new() };
        Alike { classes, ..Alike::of(reads, others) }
    }

    /// The matches found let go: a media query answers otherwise.
    pub(super) fn forget(&mut self) {
        self.shared = Default::default();
    }

    /// The element's signature; None for one of a shadow tree, or under one.
    fn signature(&mut self, dom: &Dom, element: ElementId) -> Option<u64> {
        let key = |e: ElementId| (e as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let pass = selector::pass_number();
        if self.pass != pass || !selector::passing() {
            self.pass = pass;
            self.above.clear();
        }
        if self.classes.len() > MOST {
            self.classes.clear();
        }
        let Alike { reads, classes, above, .. } = self;
        let mut read = |e: ElementId, of: usize| {
            let class = match dom[e].attr("class") {
                None => 0,
                Some(list) => match classes.get(list) {
                    Some(read) => read[of],
                    None => {
                        let read = reads.classes(list);
                        classes.insert(list.into(), read);
                        read[of]
                    }
                },
            };
            reads.element(dom, e, of, class)
        };
        if dom[element].tree != 0 || dom[element].shadow != 0 {
            return None;
        }
        // The elements above it that are not known yet, the nearest first.
        let mut missing = Vec::new();
        let mut at = dom[element].parent;
        // (One out of the page matches as the page's own element does, `:root` apart.)
        let mut seen = 1u64;
        while let Some(a) = at {
            if let Some(&known) = above.get(&key(a)) {
                seen = known;
                break;
            }
            if a == DOCUMENT {
                seen = 2;
                break;
            }
            missing.push(a);
            at = dom[a].parent;
        }
        for &a in missing.iter().rev() {
            // (0: a shadow tree is around, and what is in it is matched on its own.)
            seen = if seen == 0 || dom[a].tree != 0 || dom[a].shadow != 0 { 0 } else { kept::mixed(&[seen, read(a, 1)]).max(3) };
            above.insert(key(a), seen);
        }
        (seen != 0).then(|| kept::mixed(&[seen, read(element, 0)]))
    }
}

/// Adds to `reads` what the plain rules among `these` read; the others.
fn read(entries: &[Rc<Entry>], these: std::ops::Range<usize>, reads: &mut Reads) -> Vec<usize> {
    these.filter(|&i| !is_plain(&entries[i]) || !reads.add_own(&entries[i].selector)).collect()
}

impl Cascade {
    /// What the element matches, from what one alike did when there was one, for `cascade` to keep in `matched_rules`;
    /// None for an element of a shadow tree, past the budget, or when a rule cannot be decided.
    pub(super) fn match_alike(&mut self, dom: &Dom, element: ElementId) -> Option<(MatchState, Rc<[(u32, u32)]>, OfPseudo)> {
        if !ON.with(std::cell::Cell::get) {
            return None;
        }
        let mut alike = self.alike.take().unwrap_or_else(|| Box::new(Alike::new(&self.entries)));
        let matched = self.match_as(&mut alike, dom, element);
        self.alike = Some(alike);
        matched
    }

    fn match_as(&mut self, alike: &mut Alike, dom: &Dom, element: ElementId) -> Option<(MatchState, Rc<[(u32, u32)]>, OfPseudo)> {
        let signature = alike.signature(dom, element)?;
        let state = selector::state();
        let mut others = Vec::new();
        if let Some(index) = &alike.others {
            self.match_these(dom, element, index, |_| true, &mut others, &mut true)?;
        }
        let shared = match alike.shared.get(&signature) {
            Some(shared) => shared.clone(),
            None => {
                if self.index.is_none() {
                    let started = std::time::Instant::now();
                    self.index = Some(Rc::new(RuleIndex::new(&self.entries, (0..self.entries.len()).collect())));
                    add_index_ms(started);
                }
                let index = self.index.clone()?;
                let (mut rules, mut sure) = (Vec::new(), true);
                self.match_these(dom, element, &index, is_plain, &mut rules, &mut sure)?;
                let (found, pseudo) = self.weighed(&rules);
                let shared = Rc::new(Alikes { rules: rules.into(), found, pseudo, with: RefCell::default() });
                if sure {
                    if alike.shared.len() >= MOST {
                        alike.shared.clear();
                    }
                    alike.shared.insert(signature, shared.clone());
                }
                shared
            }
        };
        if others.is_empty() {
            return Some((state, shared.found.clone(), shared.pseudo.clone()));
        }
        let mut with = shared.with.borrow_mut();
        if let Some((_, found, pseudo)) = with.iter().find(|w| *w.0 == *others) {
            return Some((state, found.clone(), pseudo.clone()));
        }
        let mut rules = others.clone();
        rules.extend_from_slice(&shared.rules);
        rules.sort_unstable();
        let (found, pseudo) = self.weighed(&rules);
        if with.len() >= MOST_WITH {
            with.clear();
        }
        with.push((others.into(), found.clone(), pseudo.clone()));
        Some((state, found, pseudo))
    }

    /// These rules' declarations as `matched_rules` keeps them.
    pub(super) fn weighed(&self, rules: &[u32]) -> (Rc<[(u32, u32)]>, OfPseudo) {
        let (found, generated) = self.weigh(rules);
        (found.iter().map(|f| (f.entry, f.index as u32)).collect(), resolved_by_name(generated).into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULES: &str = "
        .card { color: red } .card > .title { color: blue } #list .title b { width: 1px } :root { --a: 1 } body:not(.dark) .card { height: 2px }
        .card:first-child .title { height: 3px } .card + .card { width: 4px } .card:hover .title { width: 5px } .title:hover { left: 6px }
        .card:nth-child(2n) i { top: 7px } [hidden] { display: none } .card[data-kind=big] .title { left: 8px } [data-kind] i { right: 9px }
        a:link { color: green } .title:empty { color: gray } .card:has(i) .title { top: 10px } .title:is(.card *, .other) { bottom: 11px }
        .title::before { content: 'x'; all: revert } .card.last .title::after { color: red } @media (min-width: 500px) { .title { margin: 12px } }
        .title:focus-within { right: 13px } .card ~ p { color: pink } a[href^=http] { left: 14px } .title { color: black !important }
        i:lang(fr) { top: 15px } .card:last-child b { bottom: 16px }";

    fn page() -> Dom {
        let card = |class: &str, more: &str, inside: &str| {
            format!("<div class='{class}' {more}><a class=title href=x{class}>{inside}</a><a href=http://b>c</a></div>")
        };
        let cards: String = (0..40)
            .map(|i| match i % 8 {
                0 => card("card", "", "<b>x</b>"),
                1 => card("card other", "data-kind=big", "<i>x</i>"),
                2 => card("  card\tunknown ", "", "<b>x</b>"),
                3 => card("card", "data-kind=small lang=fr", "<i>x</i>"),
                4 => card("card", "hidden", ""),
                5 => format!("<p id=p{i} class=title>x<b>y</b></p>"),
                6 => card("card last", "title=x", "<b>x</b>"),
                _ => card("card", "id=list", "<b><i class=title></i></b>"),
            })
            .collect();
        crate::html::parse(&format!("<!doctype html><body><main id=list>{cards}</main><section>{cards}</section>"), false)
    }

    fn all(c: &mut Cascade, dom: &Dom) -> Vec<String> {
        (0..dom.nodes.len())
            .filter(|&e| e != DOCUMENT && !dom[e].is_text())
            .map(|e| {
                let mut pseudo = Vec::new();
                let own = c.cascade(dom, e, None, &mut pseudo);
                let said = |d: &Cascaded| format!("{}:{};", d.declaration.property, d.declaration.value);
                own.iter().map(said).chain(pseudo.iter().map(|(n, d)| format!("{n} {}", said(d)))).collect::<String>()
            })
            .collect()
    }

    fn cascade(css: &str) -> Cascade {
        let mut c = Cascade::new(Media { width: 800.0, height: 600.0, dark: false, scripting: true }, None);
        c.add(css, Origin::Author, "s.css", None, None);
        c
    }

    /// The page's rules matched for each element and once for those alike: the same, in any state, after a class, a
    /// media query or a style sheet changed.
    #[test]
    fn elements_alike_match_what_they_match_alone() {
        let mut dom = page();
        let window = selector::PageWindow::default();
        let both = |c: &mut Cascade, alone: &mut Cascade, dom: &Dom, state: MatchState| {
            let _pass = selector::start_match_pass(&window, "test");
            selector::with_state(state, || {
                set_alike(false);
                let wanted = all(alone, dom);
                set_alike(true);
                assert_eq!(all(c, dom), wanted);
            })
        };
        let title = |dom: &Dom, n: usize| (0..dom.nodes.len()).filter(|&e| dom[e].has_class("title")).nth(n).unwrap();
        let (mut c, mut alone) = (cascade(RULES), cascade(RULES));
        both(&mut c, &mut alone, &dom, MatchState::default());
        let alike = c.alike.as_ref().unwrap();
        let elements = (0..dom.nodes.len()).filter(|&e| !dom[e].is_text()).count();
        assert!(alike.shared.len() * 4 < elements, "{} for {elements}", alike.shared.len());
        for n in [0, 3, 9] {
            let on = title(&dom, n);
            both(&mut c, &mut alone, &dom, MatchState { hovered: Some(on), focused: Some(on), ..MatchState::default() });
        }
        let changed = title(&dom, 2);
        dom.nodes[changed].set_attr("class", "title card last".into());
        [&mut c, &mut alone].into_iter().for_each(Cascade::taken_again);
        both(&mut c, &mut alone, &dom, MatchState::default());
        let narrow = Media { width: 400.0, height: 600.0, dark: false, scripting: true };
        [&mut c, &mut alone].into_iter().for_each(|c| c.set_media(narrow.clone()));
        both(&mut c, &mut alone, &dom, MatchState::default());
        // Another sheet, whose rules read what the ones before did not.
        for more in [".unknown { left: 1px } [title] b { top: 2px }", ".card:nth-child(3) { left: 3px }"] {
            let css = format!(".a {{ top: 1px }} {more} {RULES}");
            let (mut again, mut alone) = (cascade(&css), cascade(&css));
            [&mut again, &mut alone].into_iter().for_each(|c| c.set_media(narrow.clone()));
            again.take_indexes_from(&c);
            assert!(again.alike.is_some());
            both(&mut again, &mut alone, &dom, MatchState::default());
        }
    }
}
