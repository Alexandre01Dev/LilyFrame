//! What the rules whose subject names nothing or a type alone, or that go through siblings, can restyle:
//! `.toolbar > :not(.placeholder)`, `.js .box > a`, `.open + .menu a`. By their subject alone such a rule may be about
//! every element (or link) under the one that changed, and its next siblings' subtrees: a class given to an article's container restyled the article's 9,000 elements for a rule
//! about its first children. Here the rule is followed from the compound naming what changed to its subject, one
//! combinator at a time, through the elements whose names let them match, and from it up to what must be above it.
//! Finer than a browser's invalidation sets, which keep the subject's names only (core/css/invalidation/invalidation_set.h).

use super::*;
use crate::compiler::DomChanges;
use crate::html::{Dom, ElementId, DOCUMENT};

/// A rule followed from one of its compounds (`Invalidation::wide`): what changed is named there; None: from anywhere
/// (the rule itself was added, taken out or changed).
#[derive(Clone)]
pub struct Wide {
    entry: Rc<Entry>,
    from: Option<u32>,
}

impl std::fmt::Debug for Wide {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{:?} from {:?}", self.entry.selector, self.from)
    }
}

/// How many elements may be looked at for the rules followed from one element, times those under it: past it they reach
/// everything (a sheet of thousands of such rules).
const LOOKS: usize = 24;

impl Wide {
    /// The rule followed from its compound `from`, when it can be: one of the document's style sheets, joined by what an
    /// author writes only (a shadow tree's goes through hosts and slots).
    pub(super) fn of(entry: &Rc<Entry>, from: Option<u32>) -> Option<Wide> {
        let plain = entry.selector.combinators.iter().all(|c| matches!(c, b' ' | b'>' | b'+' | b'~'));
        (entry.sheets <= NO_SHEETS && plain && entry.scoped.is_none()).then(|| Wide { entry: entry.clone(), from })
    }

    pub(super) fn is(&self, other: &Wide) -> bool {
        self.from == other.from && Rc::ptr_eq(&self.entry, &other.entry)
    }
}

/// The elements' names in a batch of changes: each now, and before it.
pub struct Names<'a> {
    dom: &'a Dom,
    changes: &'a DomChanges,
    index: std::cell::OnceCell<Index<'a>>,
    /// Its elements by their attributes' names, now and before the batch, once a rule names nothing else.
    attributed: std::cell::OnceCell<HashMap<std::borrow::Cow<'a, str>, Vec<ElementId>>>,
    /// How many elements were walked to.
    walked: std::cell::Cell<usize>,
}

/// The page's elements by their names, now and before the batch, in document order.
struct Index<'a> {
    /// By type, id and class.
    named: [HashMap<&'a str, Vec<ElementId>>; 3],
    /// Those whose names before the batch are not told: perhaps any.
    untold: Vec<ElementId>,
}

impl<'a> Index<'a> {
    fn new(dom: &'a Dom, changes: &'a DomChanges) -> Index<'a> {
        let mut named: [HashMap<&str, Vec<ElementId>>; 3] = Default::default();
        let mut untold = Vec::new();
        for e in dom.descendants_and_self(DOCUMENT) {
            let mut put = |kind: usize, name: &'a str| {
                let list = named[kind].entry(name).or_default();
                if list.last() != Some(&e) {
                    list.push(e);
                }
            };
            let element = &dom[e];
            put(0, element.local_name());
            element.id_name().into_iter().for_each(|i| put(1, i));
            element.class_names().into_iter().flat_map(crate::html::class_words).for_each(|c| put(2, c));
            if !changes.attributes.contains(&e) {
                continue;
            }
            let Some(list) = changes.previous.get(&e) else {
                untold.push(e);
                continue;
            };
            for (name, value) in list {
                match (name.as_str(), value.as_deref()) {
                    // (Names with capitals that match in any case: as if not told, which is to be followed further.)
                    ("id" | "class", Some(value)) if dom.matches_in_any_case() && value.bytes().any(|b| b.is_ascii_uppercase()) => untold.push(e),
                    ("id", Some(value)) => put(1, value),
                    ("class", Some(value)) => crate::html::class_words(value).for_each(|c| put(2, c)),
                    _ => {}
                }
            }
        }
        Index { named, untold }
    }

    /// The elements with the name of `compound` the fewest have, and with those not told; None when it gives none.
    fn rarest(&self, compound: &selector::Compound) -> Option<(usize, impl Iterator<Item = ElementId> + '_)> {
        let mut fewest: Option<&[ElementId]> = None;
        for part in compound.parts.iter() {
            let (kind, name) = match part {
                // (An SVG type in capitals may be any type's, and one with a namespace is not told by its name.)
                Simple::Type(n) if &**n != "*" && !n.contains('|') => (0, n),
                Simple::Id(n) => (1, n),
                Simple::Class(n) => (2, n),
                _ => continue,
            };
            let list = self.named[kind].get(&**name).map_or(&[][..], Vec::as_slice);
            if fewest.is_none_or(|f| list.len() < f.len()) {
                fewest = Some(list);
            }
        }
        fewest.map(|f| (f.len() + self.untold.len(), f.iter().chain(&self.untold).copied()))
    }
}

impl<'a> Names<'a> {
    pub fn new(dom: &'a Dom, changes: &'a DomChanges) -> Names<'a> {
        Names { dom, changes, index: Default::default(), attributed: Default::default(), walked: Default::default() }
    }

    fn index(&self) -> &Index<'a> {
        self.index.get_or_init(|| Index::new(self.dom, self.changes))
    }

    /// The elements with an attribute `compound` names, the fewest have, and those not told; None when it names none.
    fn attributed(&self, compound: &selector::Compound) -> Option<(usize, Vec<ElementId>)> {
        let mut names = compound.parts.iter().filter_map(|p| if let Simple::Attribute(a) = p { Some(&*a.name) } else { None }).peekable();
        names.peek()?;
        let all = self.attributed.get_or_init(|| {
            let mut all: HashMap<std::borrow::Cow<str>, Vec<ElementId>> = HashMap::default();
            for e in self.dom.descendants_and_self(DOCUMENT) {
                let before = self.changes.previous.get(&e).filter(|_| self.changes.attributes.contains(&e));
                let names = self.dom[e].attributes.iter().map(|(n, _)| n).chain(before.into_iter().flatten().map(|(n, _)| n));
                for name in names {
                    // (Their names are compared whatever their case: `Element::attr`.)
                    let name = if name.bytes().any(|b| b.is_ascii_uppercase()) { name.to_ascii_lowercase().into() } else { name.as_str().into() };
                    let list = all.entry(name).or_default();
                    if list.last() != Some(&e) {
                        list.push(e);
                    }
                }
            }
            all
        });
        let fewest = names.map(|n| all.get(&*n.to_ascii_lowercase()).map_or(&[][..], Vec::as_slice)).min_by_key(|l| l.len())?;
        Some((fewest.len(), fewest.iter().chain(&self.index().untold).copied().collect()))
    }

    /// Whether `e` had, before the batch, a value of attribute `name` that `is` (not told: perhaps).
    fn had(&self, e: ElementId, name: &str, is: impl Fn(&str) -> bool) -> bool {
        if !self.changes.attributes.contains(&e) {
            return false;
        }
        match self.changes.previous.get(&e) {
            None => true,
            Some(list) => list.iter().any(|(n, v)| n.eq_ignore_ascii_case(name) && v.as_deref().is_some_and(&is)),
        }
    }

    /// Whether `e` may match `compound`, now or before the batch, by the names both give.
    fn may_be(&self, compound: &selector::Compound, e: ElementId) -> bool {
        let element = &self.dom[e];
        compound.parts.iter().all(|part| match part {
            Simple::Type(n) => &**n == "*" || element.local_name() == &**n || element.tag.bytes().any(|b| b.is_ascii_uppercase()) || n.contains('|'),
            Simple::Id(n) => element.id_name() == Some(&**n) || self.had(e, "id", |v| v.eq_ignore_ascii_case(n)),
            Simple::Class(n) => element.has_class(n) || self.had(e, "class", |v| crate::html::class_words(v).any(|w| w.eq_ignore_ascii_case(n))),
            Simple::Attribute(a) => {
                let is = |v: &str| selector::attribute_is(v, a.op.as_deref(), &a.value, a.ignore_case);
                element.attr(&a.name).is_some_and(is) || self.had(e, &a.name, is)
            }
            Simple::Pseudo(p) if p.name == "root" => element.parent == Some(DOCUMENT),
            Simple::Pseudo(p) if p.name == "is" || p.name == "where" => {
                p.selectors.as_ref().is_none_or(|l| l.selectors.iter().any(|s| s.compounds.last().is_none_or(|c| self.may_be(c, e))))
            }
            Simple::Pseudo(p) if p.name == "has" => p.selectors.as_ref().is_none_or(|l| l.selectors.is_empty() || l.selectors.iter().any(|s| self.may_have(e, s))),
            _ => true,
        })
    }

    /// Whether `e` may have what a `:has()` selector says, by the names of its last compound (`a:has(> .divider)`: of
    /// an article's 2,700 links, the thirty before a section's edit links); perhaps, when they are not indexed.
    fn may_have(&self, e: ElementId, has: &Complex) -> bool {
        const FEW: usize = 256;
        let Some((count, named)) = self.index.get().and_then(|i| i.rarest(has.compounds.last()?)) else { return true };
        // (Those after it, for a sibling combinator: under its parent.)
        let plain = has.combinators.iter().all(|c| matches!(c, b' ' | b'>'));
        let Some(top) = (if plain { Some(e) } else { self.dom[e].parent }) else { return true };
        count > FEW || named.into_iter().any(|x| std::iter::successors(self.dom[x].parent, |&p| self.dom[p].parent).any(|p| p == top))
    }

    /// Whether what `selector` needs above its compound `at` may be above `e`, which may match it.
    fn may_be_under(&self, selector: &Complex, at: usize, e: ElementId) -> bool {
        let (mut e, mut chosen) = (e, false);
        for i in (0..at).rev() {
            let compound = &selector.compounds[i];
            let up = std::iter::successors(self.dom[e].parent, |&p| self.dom[p].parent);
            match selector.combinators[i] {
                b'>' => match self.dom[e].parent {
                    Some(p) if self.may_be(compound, p) => e = p,
                    // (Another element than the nearest one chosen for a descendant combinator may have it.)
                    _ => return chosen,
                },
                b' ' => match up.into_iter().find(|&p| self.may_be(compound, p)) {
                    Some(p) => (e, chosen) = (p, true),
                    None => return false,
                },
                _ => return true,
            }
        }
        true
    }

    /// The elements the rule's subject may be, from `start` at its compound `at`, added to `out`. `looks`: how many
    /// elements may still be looked at; false once past it (some then in `out`).
    fn follow(&self, selector: &Complex, at: usize, start: Vec<ElementId>, looks: &mut usize, out: &mut HashSet<ElementId>) -> bool {
        let mut here = start;
        for i in at..selector.compounds.len() - 1 {
            let next = &selector.compounds[i + 1];
            let mut found: Vec<ElementId> = Vec::new();
            let mut seen: HashSet<ElementId> = HashSet::default();
            if selector.combinators[i] == b' ' && self.by_name(next, &here, looks, &mut found) {
                here = Vec::new();
            }
            let mut look = |e: ElementId| {
                *looks = looks.saturating_sub(1);
                let new = seen.insert(e);
                if new && self.may_be(next, e) {
                    found.push(e);
                }
                new
            };
            for &e in &here {
                match selector.combinators[i] {
                    b' ' => {
                        let mut walk = vec![e];
                        while let Some(p) = walk.pop() {
                            let under = self.dom[p].children.iter().copied().filter(|&c| !self.dom[c].is_text());
                            self.walked.set(self.walked.get() + self.dom[p].children.len());
                            // (One seen already: so is what is under it.)
                            walk.extend(under.filter(|&c| look(c)));
                        }
                    }
                    b'>' => {
                        for &c in self.dom[e].children.iter().filter(|&&c| !self.dom[c].is_text()) {
                            look(c);
                        }
                    }
                    b'+' => {
                        if let Some(&s) = self.dom.next_elements(e).first() {
                            look(s);
                        }
                    }
                    // (Those after one seen are seen.)
                    _ => {
                        self.dom.next_elements(e).into_iter().all(&mut look);
                    }
                }
            }
            if *looks == 0 {
                return false;
            }
            here = found;
            if here.is_empty() {
                return true;
            }
        }
        out.extend(here);
        true
    }

    /// Those that may be `next` under one of `here`, found by their names once as many elements were walked to as the
    /// page has (each rule of a class given to the root would walk the page); false when they are to be walked to.
    fn by_name(&self, next: &selector::Compound, here: &[ElementId], looks: &mut usize, found: &mut Vec<ElementId>) -> bool {
        if self.walked.get() < self.dom.nodes.len() && self.index.get().is_none() {
            return false;
        }
        let Some((count, named)) = self.index().rarest(next) else { return false };
        *looks = looks.saturating_sub(count);
        let above: HashSet<ElementId> = here.iter().copied().collect();
        found.extend(named.filter(|&e| {
            self.may_be(next, e) && std::iter::successors(self.dom[e].parent, |&p| self.dom[p].parent).any(|p| above.contains(&p))
        }));
        found.sort_unstable();
        found.dedup();
        true
    }
}

impl Invalidation {
    /// What the rules it follows (`wide`) reach from `e`, whose names changed as they name them, and what the others
    /// reach (`may_match`, `siblings`): with those there were too many to follow, told by their subject alone.
    pub fn followed(mut self, names: &Names, e: ElementId) -> (HashSet<ElementId>, Invalidation) {
        let mut out = HashSet::default();
        let wide = std::mem::take(&mut self.wide);
        if wide.is_empty() {
            return (out, self);
        }
        let tracing = std::env::var_os("LF_TRACE_REGION").is_some();
        let mut looks = names.dom.descendants_and_self(names.dom[e].parent.unwrap_or(e)).len().max(64) * LOOKS;
        for w in &wide {
            let (selector, at) = (&w.entry.selector, w.from.unwrap_or(0) as usize);
            if !names.may_be(&selector.compounds[at], e) || !names.may_be_under(selector, at, e) {
                continue;
            }
            let before = out.len();
            if !names.follow(selector, at, vec![e], &mut looks, &mut out) {
                let mut subject = subject_of(selector);
                subject.siblings = selector.combinators[at..].iter().any(|&k| k == b'+' || k == b'~');
                self.add(&subject);
            }
            // LF_TRACE_REGION=1: the rules that make a change restyle much.
            if tracing && out.len() > before + 300 {
                let parts: Vec<_> = selector.compounds.iter().map(|c| &c.parts).collect();
                eprintln!("trace: {} more elements reached by {parts:?}, {}", out.len() - before, w.entry.source());
            }
        }
        (out, self)
    }

    /// What the rules it follows reach in the whole page (they were added, taken out or changed), and what the others do.
    pub fn followed_anywhere(mut self, names: &Names) -> (HashSet<ElementId>, Invalidation) {
        let mut out = HashSet::default();
        let wide = std::mem::take(&mut self.wide);
        if wide.is_empty() {
            return (out, self);
        }
        let mut looks = names.dom.nodes.len().max(64) * LOOKS;
        for w in &wide {
            // From its compound whose name the fewest elements have.
            let selector = &w.entry.selector;
            let counts = selector.compounds.iter().enumerate().filter_map(|(i, c)| names.index().rarest(c).map(|(count, _)| (count, i)));
            let start = counts.min().and_then(|(_, i)| Some((i, names.index().rarest(&selector.compounds[i])?.1.collect::<Vec<_>>())));
            // (Or, when none names one, from the one whose attribute the fewest have.)
            let start = start.or_else(|| {
                let attributed = selector.compounds.iter().enumerate().filter_map(|(i, c)| names.attributed(c).map(|(count, all)| (count, i, all)));
                attributed.min_by_key(|(count, ..)| *count).map(|(_, i, all)| (i, all))
            });
            let done = start.is_some_and(|(at, mut start)| {
                start.sort_unstable();
                start.dedup();
                looks = looks.saturating_sub(start.len());
                start.retain(|&e| names.may_be(&selector.compounds[at], e) && names.may_be_under(selector, at, e));
                names.follow(selector, at, start, &mut looks, &mut out)
            });
            if !done {
                self.add(&subject_of(selector));
            }
        }
        (out, self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::html::parse;

    const MEDIA: Media = Media { width: 800.0, height: 600.0, dark: false, scripting: true };

    const PAGE: &str = "<div id=top class=outer><div id=bar class='bar open'><b id=b>1</b><i id=i class=hint><u id=u>2</u></i></div>\
        <p id=next><a id=a class=menu>3</a></p><p id=after><a id=a2 class=menu>4</a></p></div><div id=other><b id=ob>5</b></div>";

    fn cascade(css: &str) -> Cascade {
        let mut c = Cascade::new(MEDIA, None);
        c.add(css, Origin::Author, "a.css", None, None);
        c
    }

    /// The ids of what a class of `#bar` given or taken reaches.
    fn from_bar(css: &str, class: &str, before: &str) -> Vec<String> {
        let dom = parse(PAGE, false);
        let bar = dom.find_by_id(DOCUMENT, "bar").unwrap();
        let mut changes = DomChanges::default();
        changes.attributes.insert(bar);
        changes.note_previous(bar, "class", Some(before));
        let reach = cascade(css).invalidation(&[(2, class.to_string())]);
        assert!(!reach.all && !reach.siblings, "{css}: {reach:?}");
        let names = Names::new(&dom, &changes);
        // (Its elements walked to, then found by their names: the same.)
        let walked = reach.clone().followed(&names, bar);
        names.walked.set(dom.nodes.len());
        assert_eq!(walked.0, reach.clone().followed(&names, bar).0, "{css}");
        assert!(walked.1.is_empty(), "{css}");
        let mut ids: Vec<String> =
            reach.followed(&names, bar).0.iter().map(|&e| dom[e].id().unwrap().to_string()).collect();
        ids.sort();
        ids
    }

    #[test]
    fn a_rule_is_followed_from_what_changed_to_its_subject() {
        let none: [&str; 0] = [];
        assert_eq!(from_bar(".bar > * { color: red }", "bar", "open"), ["b", "i"]);
        assert_eq!(from_bar(".bar :hover { color: red }", "bar", "open"), ["b", "i", "u"]);
        assert_eq!(from_bar(".bar > :is(b, s, .x u) { color: red }", "bar", "open"), ["b"]);
        assert_eq!(from_bar(".bar > .hint > :not(s) { color: red }", "bar", "open"), ["u"]);
        assert_eq!(from_bar(".bar + p > * { color: red }", "bar", "open"), ["a"]);
        assert_eq!(from_bar(".bar p { color: red } .bar i:has(u), .bar b:not(:has(.gone)) { color: red }", "bar", "open"), ["b", "i"]);
        assert_eq!(from_bar(".bar ~ p .menu { color: red }", "bar", "open"), ["a", "a2"]);
        // What must be above it, or on it, is not there.
        assert_eq!(from_bar(".missing .bar > * { color: red }", "bar", "open"), none);
        assert_eq!(from_bar(".outer .bar > * { color: red }", "bar", "open"), ["b", "i"]);
        assert_eq!(from_bar("div > .outer > .bar > * { color: red }", "bar", "open"), none);
        assert_eq!(from_bar(".bar.shut > * { color: red }", "bar", "open"), none);
        // On it before the change.
        assert_eq!(from_bar(".bar.shut > * { color: red }", "bar", "shut"), ["b", "i"]);
    }

    /// `:has()` by the names of what it holds, once the page's are indexed.
    #[test]
    fn a_has_is_told_by_the_names_it_holds() {
        let dom = parse(PAGE, false);
        let changes = DomChanges::default();
        let names = Names::new(&dom, &changes);
        names.index();
        let having = |css: &str| {
            let rule = &cascade(css).entries[0].selector.compounds[0];
            let mut ids: Vec<&str> = dom.descendants_and_self(DOCUMENT).into_iter().filter(|&e| names.may_be(rule, e)).filter_map(|e| dom[e].id()).collect();
            ids.sort();
            ids.join(" ")
        };
        assert_eq!(having(":has(.menu) { color: red }"), "after next top");
        assert_eq!(having("p:has(> .menu) { color: red }"), "after next");
        assert_eq!(having("p:has(.gone) { color: red }"), "");
        assert_eq!(having("b:has(+ .hint, ~ i) { color: red }"), "b");
        assert_eq!(having("p:has(.gone, b, :hover) { color: red }"), "after next");
    }

    #[test]
    fn a_rule_changed_is_followed_from_its_rarest_name() {
        let dom = parse(PAGE, false);
        let reached = |css: &str, changes: &DomChanges| {
            let reach = cascade(css).changed_since(&cascade(""));
            assert!(!reach.all, "{css}");
            let mut ids: Vec<String> =
                reach.followed_anywhere(&Names::new(&dom, changes)).0.iter().filter_map(|&e| dom[e].id()).map(str::to_string).collect();
            ids.sort();
            ids
        };
        let none = DomChanges::default();
        assert_eq!(reached("div .hint > * { color: red }", &none), ["u"]);
        assert_eq!(reached(".missing .hint > * { color: red }", &none), [""; 0]);
        assert_eq!(reached("#other > * { color: red }", &none), ["ob"]);
        assert_eq!(reached(".outer > .bar > :focus, .hint * { color: red }", &none), ["b", "i", "u"]);
        // A class taken in the same batch, told and untold.
        let next = dom.find_by_id(DOCUMENT, "next").unwrap();
        let mut told = DomChanges::default();
        told.attributes.insert(next);
        told.note_previous(next, "class", Some("gone"));
        assert_eq!(reached(".gone > * { color: red }", &told), ["a"]);
        told.previous.clear();
        assert_eq!(reached(".gone > * { color: red }", &told), ["a"]);
    }
}
