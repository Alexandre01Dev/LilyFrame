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

/// What the elements alike share of a rule.
pub(super) enum Kind {
    /// They match it or not alike: it reads the names and the attributes of its element and of those above it alone.
    Plain,
    /// It reads states, places or siblings too: they may match it alike, by its selector without those.
    Eased(Box<Complex>),
    /// Nothing.
    Other,
}

/// What the elements of one signature match.
struct Alikes {
    /// The plain rules, in order.
    rules: Box<[u32]>,
    found: Rc<Declared>,
    pseudo: OfPseudo,
    /// The eased rules one of them may match, in order: each tries these alone.
    may: Box<[u32]>,
    /// With such other rules besides.
    with: RefCell<Vec<(Box<[u32]>, Rc<Declared>, OfPseudo)>>,
}

pub(super) struct Alike {
    reads: Rc<Reads>,
    /// The plain rules, tried on the first element of a signature.
    plain: Option<Rc<RuleIndex>>,
    /// The eased rules, tried on the first element of a signature.
    eased: Option<Rc<RuleIndex>>,
    /// The others, tried on each element.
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

fn kind(entry: &Entry) -> &Kind {
    entry.kind.get_or_init(|| {
        if entry.unknown.is_some() || entry.scoped.is_some() || (entry.sheets != EVERY_TREE && entry.sheets != DOCUMENT_SHEETS) {
            Kind::Other
        } else if !in_container(entry) && plain_selector(&entry.selector) {
            Kind::Plain
        } else {
            eased(&entry.selector).map_or(Kind::Other, |s| Kind::Eased(Box::new(s)))
        }
    })
}

/// Whether a condition of the rule asks the size of its element's containers.
fn in_container(entry: &Entry) -> bool {
    entry.contained
}

fn plain_selector(selector: &Complex) -> bool {
    selector.combinators.iter().all(|c| matches!(c, b' ' | b'>')) && selector.compounds.iter().all(|c| c.parts.iter().all(plain_part))
}

fn plain_part(part: &Simple) -> bool {
    match part {
        Simple::Type(_) | Simple::Id(_) | Simple::Class(_) => true,
        // (What is written in these is each element's own: read, no two would be alike.)
        Simple::Attribute(a) => a.op.is_none() || !["href", "src", "style", "title"].iter().any(|n| a.name.eq_ignore_ascii_case(n)),
        Simple::Pseudo(p) => match p.name.as_str() {
            "not" | "is" | "where" | "matches" => p.selectors.as_ref().is_some_and(|l| l.selectors.iter().all(plain_selector)),
            "root" | "scope" | "defined" | "link" | "any-link" | "-webkit-any-link" | selector::IN_NAMESPACE => true,
            _ => false,
        },
    }
}

/// The selector without what is not plain in it, the elements before the others among their siblings with it: it matches
/// every element the selector does. None when it goes through a shadow tree.
fn eased(selector: &Complex) -> Option<Complex> {
    if !selector.combinators.iter().all(|c| matches!(c, b' ' | b'>' | b'+' | b'~')) {
        return None;
    }
    let beside = |i: usize| matches!(selector.combinators.get(i), Some(b'+' | b'~'));
    // (`:is(.dark .button:hover)`: `:is(.dark .button)`.)
    let part = |p: &Simple| match p {
        p if plain_part(p) => Some(p.clone()),
        Simple::Pseudo(p) => p.easing(eased).map(|p| Simple::Pseudo(p.into())),
        _ => None,
    };
    let compounds = selector.compounds.iter().enumerate().filter(|(i, _)| !beside(*i)).map(|(_, c)| selector::Compound {
        parts: c.parts.iter().filter_map(part).collect(),
        pseudo_element: c.pseudo_element.clone(),
    });
    let combinators = selector.combinators.iter().copied().filter(|c| matches!(c, b' ' | b'>'));
    Some(Complex { compounds: compounds.collect(), combinators: combinators.collect(), specificity: selector.specificity })
}

impl Alike {
    fn new(entries: &[Rc<Entry>]) -> Alike {
        let mut reads = Reads::default();
        let indexes = read(entries, 0..entries.len(), &mut reads).map(|rules| (!rules.is_empty()).then(|| Rc::new(RuleIndex::new(entries, rules))));
        Alike::of(Rc::new(reads), indexes)
    }

    fn of(reads: Rc<Reads>, [plain, eased, others]: [Option<Rc<RuleIndex>>; 3]) -> Alike {
        Alike { reads, plain, eased, others, shared: Default::default(), classes: HashMap::default(), above: Default::default(), pass: 0 }
    }

    /// The same for the same rules, no element matched yet.
    pub(super) fn again(&self) -> Alike {
        let indexes = [&self.plain, &self.eased, &self.others].map(Clone::clone);
        Alike { classes: self.classes.clone(), ..Alike::of(self.reads.clone(), indexes) }
    }

    /// The same for `entries`, whose rules from `first` to `was` are now those from `first` to `now`: what the rules
    /// gone read is still read, which only tells apart elements that are alike.
    pub(super) fn spliced(&self, entries: &[Rc<Entry>], first: usize, was: usize, now: usize) -> Alike {
        let mut reads = self.reads.clone();
        let added = if first == now { Default::default() } else { read(entries, first..now, Rc::make_mut(&mut reads)) };
        let spliced = |old: &Option<Rc<RuleIndex>>, added: Vec<usize>| {
            match old {
                Some(old) if first == was && first == now => Some(old.clone()),
                Some(old) => Some(Rc::new(RuleIndex::spliced(old, entries, first, was, now, added))),
                None => (!added.is_empty()).then(|| Rc::new(RuleIndex::new(entries, added))),
            }
            .filter(|index| !index.rules.is_empty())
        };
        let [plain, eased, others] = added;
        let indexes = [spliced(&self.plain, plain), spliced(&self.eased, eased), spliced(&self.others, others)];
        let classes = if Rc::ptr_eq(&reads, &self.reads) { self.classes.clone() } else { HashMap::default() };
        Alike { classes, ..Alike::of(reads, indexes) }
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
            let class = match dom[e].class_names() {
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

/// Adds to `reads` what the plain rules among `these` read, and the eased ones as they are eased; these, those, and the
/// others.
fn read(entries: &[Rc<Entry>], these: std::ops::Range<usize>, reads: &mut Reads) -> [Vec<usize>; 3] {
    let (mut plain, mut eased, mut others) = (Vec::with_capacity(these.len()), Vec::new(), Vec::new());
    for i in these {
        match kind(&entries[i]) {
            Kind::Plain if reads.add_own(&entries[i].selector) => plain.push(i),
            Kind::Eased(selector) if reads.add_own(selector) => eased.push(i),
            _ => others.push(i),
        }
    }
    [plain, eased, others]
}

impl Cascade {
    /// What the element matches, from what one alike did when there was one, for `cascade` to keep in `matched_rules`;
    /// None for an element of a shadow tree, past the budget, or when a rule cannot be decided.
    pub(super) fn match_alike(&mut self, dom: &Dom, element: ElementId) -> Option<(MatchState, Rc<Declared>, OfPseudo)> {
        if !ON.with(std::cell::Cell::get) {
            return None;
        }
        let mut alike = self.alike.take().unwrap_or_else(|| {
            let started = std::time::Instant::now();
            let new = Box::new(Alike::new(&self.entries));
            add_index_ms(started);
            new
        });
        let matched = self.match_as(&mut alike, dom, element);
        self.alike = Some(alike);
        matched
    }

    fn match_as(&mut self, alike: &mut Alike, dom: &Dom, element: ElementId) -> Option<(MatchState, Rc<Declared>, OfPseudo)> {
        let signature = alike.signature(dom, element)?;
        let state = selector::state();
        let shared = match alike.shared.get(&signature) {
            Some(shared) => shared.clone(),
            None => {
                let (mut rules, mut sure) = (Vec::new(), true);
                if let Some(index) = &alike.plain {
                    self.match_these(dom, element, index, &mut rules, &mut sure)?;
                }
                let (found, pseudo) = self.weighed(&rules);
                let may = alike.eased.as_ref().map_or_else(Vec::new, |index| self.may_match_eased(index, dom, element));
                let shared = Rc::new(Alikes { rules: rules.into(), found, pseudo, may: may.into(), with: RefCell::default() });
                if sure {
                    if alike.shared.len() >= MOST {
                        alike.shared.clear();
                    }
                    alike.shared.insert(signature, shared.clone());
                }
                shared
            }
        };
        let mut others = Vec::new();
        self.match_eased(dom, element, &shared.may, &mut others)?;
        if let Some(index) = &alike.others {
            self.match_these(dom, element, index, &mut others, &mut true)?;
        }
        if others.is_empty() {
            return Some((state, shared.found.clone(), shared.pseudo.clone()));
        }
        others.sort_unstable();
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

    /// The eased rules an element alike `element` may match.
    fn may_match_eased(&mut self, index: &RuleIndex, dom: &Dom, element: ElementId) -> Vec<u32> {
        let mut ancestors = None;
        let mut may = Vec::new();
        for candidate in index.candidates(dom, element) {
            let entry = self.entries[candidate].clone();
            let Kind::Eased(eased) = kind(&entry) else { continue };
            // (Those above it named as the rule wants are read by the signature, `Reads`: as is what the eased one asks.)
            if !entry.ancestor_keys.is_empty() {
                let filter = ancestors.get_or_insert_with(|| selector::ancestors_of(dom, element));
                if entry.ancestor_keys.iter().any(|&key| !filter.may_contain(key)) {
                    continue;
                }
            }
            // (A media query answering otherwise lets all of it go, `forget`; a container is its element's own.)
            if !in_container(&entry) && !entry.conditions.is_empty() && !self.block_holds(&entry) {
                continue;
            }
            if selector::matches(dom, eased, element, &mut None) != Match::No {
                may.push(candidate as u32);
            }
        }
        may
    }

    /// Those of these eased rules, which the elements alike may match, that this one does, added to `out`; None past the
    /// budget.
    fn match_eased(&mut self, dom: &Dom, element: ElementId, may: &[u32], out: &mut Vec<u32>) -> Option<()> {
        if may.is_empty() {
            return Some(());
        }
        let within = self.trees.around(dom, element);
        for &rule in may {
            let entry = self.entries[rule as usize].clone();
            if !selector::spend(1, &mut None) {
                return None;
            }
            if entry.origin == Origin::UserAgent && dom[element].is_foreign() || in_container(&entry) && !self.may_apply(dom, element, rule as usize, &mut None) {
                continue;
            }
            let mut why = None;
            match entry.matches(dom, element, &within, &mut why) {
                Match::No => {}
                Match::Yes => out.push(rule),
                Match::Unknown => self.note_unsupported(format!("{} ({})", why.unwrap_or_default(), entry.source())),
            }
        }
        Some(())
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
        i:lang(fr) { top: 15px } .card:last-child b { bottom: 16px }
        :is(.dark .title) { top: 17px } :is(body .card:hover .title:hover) { top: 18px } :where(.card.last, #list) .title { left: 19px }
        :is(.card:first-child, #list i) { left: 20px } :is(.last, a:not(.last .title)) { left: 21px } :is(.card:empty, *) b { top: 22px }
        :is(.card:hover, .last) > :is(a, i) { left: 23px } :is(.card + .last) { left: 24px } :is(:is(.title, .last):hover, i) { left: 25px }
        :not(:is(.card, a)) { top: 26px }";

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
