//! The @scope rules (CSS Cascade 6 §2.5): a rule in one matches the elements under a scoping root, down to the scope's
//! limits, `:scope` being that root; of two rules alike otherwise, the one whose root is nearer wins.

use super::*;
use crate::selector::SelectorList;

/// How far above an element its scoping root is, for a rule that has none.
pub(super) const UNSCOPED: u16 = u16::MAX;

/// What an @scope rule says, for the rules in it.
pub(super) struct Scope {
    /// What its roots match; None when it does not say.
    start: Option<SelectorList>,
    /// The elements its limits match are out of the scope, with what is under them.
    end: Option<SelectorList>,
    /// The root of one that does not say: the element the style sheet's own is in; None for the root of its tree, or
    /// the tree's host.
    owner: Option<ElementId>,
    /// The @scope rule it is in.
    outer: Option<Rc<Scope>>,
    /// Another's is another.
    pub(super) hash: u64,
    /// What its selectors name (`selector::naming`).
    pub(super) names: Option<selector::Compound>,
}

/// A rule of an @scope: its scope, and its selector (`Entry::selector` has the names of the scope's before it).
pub(super) struct Scoped {
    pub(super) scope: Rc<Scope>,
    selector: Complex,
}

/// The selectors of a scope's start or end; None when they are invalid.
fn list(text: &str, any_case: bool) -> Option<SelectorList> {
    let mut list = selector::parse(text, false).ok()?;
    // (A pseudo-element is no element: it is no root, nor a limit.)
    list.selectors.retain(|s| s.pseudo_element().is_none());
    if any_case {
        list.selectors.iter_mut().for_each(selector::lower_names);
    }
    Some(list)
}

impl Scope {
    /// The @scope rule with this prelude in `outer`, in a style sheet of `owner`; None when it is invalid.
    pub(super) fn new(prelude: &str, any_case: bool, owner: Option<ElementId>, outer: Option<Rc<Scope>>) -> Option<Scope> {
        use std::hash::{Hash, Hasher};
        let (start, end) = css_parser::scope_prelude(prelude)?;
        let (start, end) = (start.map(|s| list(s, any_case).ok_or(())).transpose().ok()?, end.map(|e| list(e, any_case).ok_or(())).transpose().ok()?);
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (prelude, start.is_none().then_some(owner), outer.as_ref().map(|o| o.hash)).hash(&mut h);
        let mut lists: Vec<&SelectorList> = start.iter().chain(&end).collect();
        let mut at = outer.as_deref();
        while let Some(o) = at {
            lists.extend(o.start.iter().chain(&o.end));
            at = o.outer.as_deref();
        }
        let names = selector::naming(&lists);
        Some(Scope { start, end, owner, outer, hash: h.finish(), names })
    }

    /// Whether its root may be the host of the shadow tree its style sheet is in.
    pub(super) fn may_be_host(&self) -> bool {
        match &self.start {
            None => self.owner.is_none(),
            Some(list) => list.selectors.iter().any(|s| s.subject_in() == SubjectIn::Host),
        }
    }

    /// The scoping roots `element` is in the scope of, each with how many elements above it it is, the nearest first; in
    /// `tree`, that of the style sheet. `Match::Unknown` when one could not be told.
    fn roots(&self, tree: i32, dom: &Dom, element: ElementId, why: &mut Option<String>) -> (Vec<(ElementId, usize)>, Match) {
        let mut unknown = Match::No;
        let outer: Vec<Option<ElementId>> = match &self.outer {
            None => vec![None],
            Some(outer) => {
                let (roots, m) = outer.roots(tree, dom, element, why);
                unknown = m;
                roots.into_iter().map(|r| Some(r.0)).collect()
            }
        };
        let above: Vec<ElementId> = if outer.is_empty() { Vec::new() } else { selector::inclusive_ancestors(dom, element, tree).collect() };
        // (Each a step of the matching's budget, as those of a selector are.)
        if !selector::spend(above.len() as u64, why) {
            return (Vec::new(), Match::Unknown);
        }
        // (In any state: a limit that a state makes is not one in all of them.)
        let any_state = selector::state().any_state;
        let (mut roots, mut seen) = (Vec::new(), vec![false; above.len()]);
        for within in outer {
            let is = |list: &SelectorList, root: Option<ElementId>, e: ElementId, why: &mut Option<String>| {
                let mut m = Match::No;
                for s in &list.selectors {
                    match selector::around_subject(|| selector::matches_scoped(tree, root, dom, s, e, why)) {
                        Match::Yes => return Match::Yes,
                        Match::Unknown => m = Match::Unknown,
                        Match::No => {}
                    }
                }
                m
            };
            for (i, &root) in above.iter().enumerate() {
                let starts = match (&self.start, self.owner) {
                    (Some(start), _) => is(start, within, root, why),
                    (None, Some(owner)) if owner == root => Match::Yes,
                    (None, None) if i + 1 == above.len() => Match::Yes,
                    _ => Match::No,
                };
                if starts == Match::Unknown {
                    unknown = Match::Unknown;
                }
                if starts == Match::Yes && !seen[i] {
                    let ended = self.end.as_ref().is_some_and(|end| {
                        !(any_state && end.selectors.iter().any(selector::uses_state))
                            && above[..=i].iter().any(|&e| is(end, Some(root), e, why) != Match::No)
                    });
                    if !ended {
                        seen[i] = true;
                        roots.push((root, i));
                    }
                }
                if within == Some(root) {
                    break;
                }
            }
        }
        roots.sort_by_key(|r| r.1);
        (roots, unknown)
    }
}

impl Scoped {
    /// `selector` in `scope`, and what `Entry::selector` is of it: what the scope's own name is above the elements it
    /// matches, so that a change there reaches them.
    pub(super) fn new(scope: &Rc<Scope>, selector: Complex) -> (Scoped, Complex) {
        let named = match &scope.names {
            None => selector.clone(),
            Some(names) => Complex {
                compounds: std::iter::once(names).chain(&selector.compounds).cloned().collect(),
                combinators: std::iter::once(&b' ').chain(&selector.combinators).copied().collect(),
                specificity: selector.specificity,
            },
        };
        (Scoped { scope: scope.clone(), selector }, named)
    }

    /// Whether it matches the element in one of these trees, and how far above it the root it does with is.
    pub(super) fn matches(&self, trees: impl Iterator<Item = i32>, dom: &Dom, element: ElementId, why: &mut Option<String>) -> (Match, u16) {
        let mut found = (Match::No, UNSCOPED);
        for tree in trees {
            let (roots, unknown) = self.scope.roots(tree, dom, element, why);
            if unknown == Match::Unknown && found.0 == Match::No {
                found.0 = Match::Unknown;
            }
            for (root, up) in roots {
                match selector::matches_scoped(tree, Some(root), dom, &self.selector, element, why) {
                    Match::Yes => {
                        let up = up.min(UNSCOPED as usize - 1) as u16;
                        found = (Match::Yes, if found.0 == Match::Yes { up.min(found.1) } else { up });
                        break;
                    }
                    Match::Unknown if found.0 == Match::No => found.0 = Match::Unknown,
                    _ => {}
                }
            }
        }
        found
    }
}
