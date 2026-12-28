//! What a cascade made again for a change of the page's style sheets takes from the one before: the rules of the style
//! sheets that stayed (the seed's, `CascadeSeed`), before and after those that changed; those of a sheet a rule was
//! added to; the rule indexes and what each element matched. A script that writes a rule at each step of an animation
//! (Emotion's and MUI's class of each value: `insertRule`, sixty times a second) then costs that rule, not the page's.

use super::*;

/// What a style sheet adds besides rules, layers, @keyframes and fonts: what a seed's states keep of it.
#[derive(Clone)]
pub(super) enum Other {
    /// An @property rule.
    Registered(String, Rc<crate::registered::Registered>),
    /// A rule inside @starting-style, and its place.
    Starting(Complex, Rc<Vec<Declaration>>, i32),
    /// An @counter-style rule.
    CounterStyle(String, Vec<Declaration>),
    /// An @position-try rule.
    PositionTry(String, Rc<Vec<Declaration>>),
    /// An @function rule.
    Function(String, Rc<crate::compiler::Function>),
    /// An @view-transition rule: the queries of the rules around it, and its types when a navigation has a transition.
    Navigates(Rc<[String]>, Option<String>),
    /// The sheet has @container rules.
    Container,
}

impl Other {
    fn moved_by(&self, shift: i32) -> Other {
        match self {
            Other::Starting(selector, declarations, at) => Other::Starting(selector.clone(), declarations.clone(), at + shift),
            other => other.clone(),
        }
    }
}

/// Where a cascade's journals are before a style sheet is added to it.
pub(super) struct Mark {
    warnings: usize,
    unsupported: usize,
    layers: usize,
    keyframes: usize,
    others: usize,
    font_faces: usize,
}

type Link<T> = Option<Rc<Gathered<T>>>;

fn same_link<T: Clone>(a: &Link<T>, b: &Link<T>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => Rc::ptr_eq(a, b),
        _ => false,
    }
}

/// `was`, a link after `after`, as it is after `now`: itself when the two are one.
fn moved_link<T: Clone>(now: &Link<T>, after: &Link<T>, was: &Link<T>) -> Link<T> {
    if same_link(now, after) {
        return was.clone();
    }
    Gathered::after(now, Gathered::since(was, after).into_iter().cloned().collect())
}

/// Before any style sheet.
fn nothing() -> SheetState {
    SheetState {
        entries: 0,
        layers: None,
        anonymous: 0,
        order: 0,
        unsupported: None,
        warnings: None,
        keyframes: None,
        others: None,
        font_faces: 0,
        held: 0,
        whole: std::cell::Cell::new(None),
    }
}

/// What `now` has after the text of `was`, the same sheet whose text a script made longer; None for another sheet, or
/// one whose text ended inside a rule, a string or a comment (`state`: the cascade's after `was`).
pub(super) fn added_text<'a>(was: &SheetInput, now: &'a SheetInput, state: &SheetState) -> Option<&'a str> {
    if was.css.is_empty() || !was.is_as(now) {
        return None;
    }
    let added = now.css.strip_prefix(&*was.css)?;
    let whole = state.whole.get().unwrap_or_else(|| css_parser::ends_between_rules(&was.css));
    state.whole.set(Some(whole));
    whole.then_some(added)
}

impl Cascade {
    pub(super) fn mark(&self) -> Mark {
        Mark {
            warnings: self.warnings.len(),
            unsupported: self.unsupported_journal.len(),
            layers: self.layer_journal.len(),
            keyframes: self.keyframes_journal.len(),
            others: self.other_journal.len(),
            font_faces: self.font_faces.len(),
        }
    }

    /// The state once what came since `mark` is added, after `before` (the first style sheet: None).
    pub(super) fn state_after(&self, before: Option<&SheetState>, mark: &Mark, whole: Option<bool>) -> SheetState {
        let none = nothing();
        let before = before.unwrap_or(&none);
        // (An `add` may drop warnings it had: then all of them.)
        let warnings = self.warnings.get(mark.warnings..).map_or_else(|| self.warnings.clone(), <[String]>::to_vec);
        let unsupported = self.unsupported_journal[mark.unsupported..].to_vec();
        let layers = self.layer_journal[mark.layers..].to_vec();
        SheetState {
            entries: self.entries.len(),
            held: before.held + warnings.len() + unsupported.len() + layers.len(),
            layers: Gathered::after(&before.layers, layers),
            anonymous: self.anonymous,
            order: self.order,
            unsupported: Gathered::after(&before.unsupported, unsupported),
            warnings: Gathered::after(&before.warnings, warnings),
            keyframes: Gathered::after(&before.keyframes, self.keyframes_journal[mark.keyframes..].to_vec()),
            others: Gathered::after(&before.others, self.other_journal[mark.others..].to_vec()),
            font_faces: self.font_faces.len(),
            whole: std::cell::Cell::new(whole),
        }
    }

    /// Notes what a style sheet adds besides its rules, for a seed's states, and adds it.
    pub(super) fn add_other(&mut self, other: Other) {
        match &other {
            Other::Registered(name, registered) => {
                self.registered.insert(name.clone(), registered.clone());
                self.registered_names.take();
            }
            Other::Starting(selector, declarations, at) => self.starting.push((selector.clone(), declarations.clone(), *at)),
            Other::CounterStyle(name, descriptors) => match self.counter_styles.iter_mut().find(|(key, _)| key == name) {
                Some(entry) => entry.1 = descriptors.clone(),
                None => self.counter_styles.push((name.clone(), descriptors.clone())),
            },
            Other::PositionTry(name, declarations) => {
                self.position_tries.insert(name.clone(), declarations.clone());
            }
            Other::Function(name, function) => {
                let all = Rc::make_mut(self.functions.get_or_insert_default()).entry(name.clone()).or_default();
                let at = all.partition_point(|f| compare_layers(&f.layer, &function.layer) != Ordering::Greater);
                all.insert(at, function.clone());
            }
            Other::Navigates(conditions, types) => self.navigates.push((conditions.clone(), types.clone())),
            Other::Container => self.container_rules = true,
        }
        self.other_journal.push(other);
    }

    /// Adds what the seed's style sheet `k` added when it was read: its rules, shared, in their places after those there
    /// are here. (The layers, unsupported features and faces before it are those it came after: `adds_alike`.)
    pub(super) fn take_sheet(&mut self, seed: &CascadeSeed, k: usize) {
        let none = nothing();
        let before = if k == 0 { &none } else { &*seed.states[k - 1] };
        let at = &*seed.states[k];
        let shift = self.order - before.order;
        self.entries.extend_from_slice(&seed.entries[before.entries..at.entries]);
        self.orders.extend(seed.orders[before.entries..at.entries].iter().map(|order| order + shift));
        self.order = at.order + shift;
        self.anonymous += at.anonymous - before.anonymous;
        for (parent, segment) in Gathered::since(&at.layers, &before.layers) {
            self.add_layer(*parent, segment.clone());
        }
        for feature in Gathered::since(&at.unsupported, &before.unsupported) {
            self.note_unsupported(feature.clone());
        }
        for (name, frames) in Gathered::since(&at.keyframes, &before.keyframes) {
            self.keyframes_journal.push((name.clone(), frames.clone()));
            self.keyframes.insert(name.clone(), frames.clone());
        }
        self.warnings.extend(Gathered::since(&at.warnings, &before.warnings).into_iter().cloned());
        self.font_faces.extend_from_slice(&seed.font_faces[before.font_faces..at.font_faces]);
        for other in Gathered::since(&at.others, &before.others) {
            self.add_other(other.moved_by(shift));
        }
    }

    /// The state after the seed's style sheet `k`, taken (`take_sheet`) after `before`.
    pub(super) fn state_taken(&self, seed: &CascadeSeed, k: usize, before: Option<&SheetState>) -> SheetState {
        let none = nothing();
        let now = before.unwrap_or(&none);
        let was = if k == 0 { &none } else { &*seed.states[k - 1] };
        let at = &*seed.states[k];
        let own = Gathered::since(&at.others, &was.others);
        let shift = (self.order - at.order) * i32::from(own.iter().any(|o| matches!(o, Other::Starting(..))));
        SheetState {
            entries: self.entries.len(),
            layers: moved_link(&now.layers, &was.layers, &at.layers),
            anonymous: self.anonymous,
            order: self.order,
            unsupported: moved_link(&now.unsupported, &was.unsupported, &at.unsupported),
            warnings: moved_link(&now.warnings, &was.warnings, &at.warnings),
            keyframes: moved_link(&now.keyframes, &was.keyframes, &at.keyframes),
            others: if shift == 0 {
                moved_link(&now.others, &was.others, &at.others)
            } else {
                Gathered::after(&now.others, own.into_iter().map(|o| o.moved_by(shift)).collect())
            },
            font_faces: self.font_faces.len(),
            held: now.held + at.held - was.held,
            whole: at.whole.clone(),
        }
    }

    /// Whether what was added since `mark` leaves the style sheets after it what they were after the seed's `common..was`:
    /// the same layers, unsupported features, fonts and, for a shadow tree's sheet (`shadows`), @keyframes' names. Its
    /// rules may be others.
    pub(super) fn adds_alike(&self, seed: &CascadeSeed, common: usize, was: usize, mark: &Mark, shadows: bool) -> bool {
        let none = nothing();
        let state = |n: usize| if n == 0 { &none } else { &*seed.states[n - 1] };
        let (from, to) = (state(common), state(was));
        self.anonymous == to.anonymous
            && self.layer_journal[mark.layers..].iter().eq(Gathered::since(&to.layers, &from.layers))
            && self.unsupported_journal[mark.unsupported..].iter().eq(Gathered::since(&to.unsupported, &from.unsupported))
            && self.font_faces[mark.font_faces..] == seed.font_faces[from.font_faces..to.font_faces]
            && (!shadows
                || self.keyframes_journal[mark.keyframes..].iter().map(|k| &k.0).eq(Gathered::since(&to.keyframes, &from.keyframes).into_iter().map(|k| &k.0)))
    }

    /// How many rules this cascade and `before` have alike from the start, and from the end after those.
    pub(super) fn alike(&self, before: &Cascade) -> (usize, usize) {
        let (new, old) = (&self.entries, &before.entries);
        let first = new.iter().zip(old).take_while(|(a, b)| same_rule(a, b)).count();
        let rest = new.len().min(old.len()) - first;
        let last = new.iter().rev().zip(old.iter().rev()).take(rest).take_while(|(a, b)| same_rule(a, b)).count();
        (first, last)
    }

    /// Takes what each element matched in `before` (the cascade the page had, its style sheets since changed) while the
    /// rules it matched are still there, at their new places. An element a rule added or changed may match is forgotten
    /// by the caller (`Compilation::restructure`), and so is one of a tree whose sheets changed. Without this a rule
    /// added anywhere had every element built again afterwards, an animated icon's hundred paths, matched against every
    /// rule of the page.
    pub fn take_matches_from(&mut self, before: &mut Cascade) {
        if !self.matched_rules.is_empty() {
            return;
        }
        let (first, last) = self.alike(before);
        let (was, now) = (before.entries.len() - last, self.entries.len() - last);
        // (What a rule gives a pseudo-element is kept without the rule it is of.)
        let generated = before.entries[first..was].iter().any(|e| e.selector.pseudo_element().is_some());
        let mut kept = std::mem::take(&mut before.matched_rules);
        // (Each list of rules moved once, for all the elements that share it.)
        let mut moved: HashMap<*const Declared, (Rc<Declared>, Rc<Declared>)> = HashMap::default();
        kept.retain(|_, (_, found, pseudo)| {
            if generated && !pseudo.is_empty() || found.places().iter().any(|&(at, _)| (first..was).contains(&(at as usize))) {
                return false;
            }
            if was != now && found.places().iter().any(|&(at, _)| at as usize >= was) {
                *found = moved
                    .entry(Rc::as_ptr(found))
                    .or_insert_with(|| {
                        let now = found.moved(|(at, i)| (if (at as usize) < was { at } else { (at as usize - was + now) as u32 }, i));
                        (found.clone(), Rc::new(now))
                    })
                    .1
                    .clone();
            }
            true
        });
        self.matched_rules = kept;
    }
}

/// Where an index's numbers go when the rules between two runs that stayed are replaced: those below `kept` stay, those
/// from `tail` on go to `to` and after.
pub(super) struct Splice {
    pub kept: u32,
    pub tail: u32,
    pub to: u32,
}

impl Splice {
    /// `old`, in order, as it is after the change, with the numbers of `added` (each `offset` more) between its runs.
    pub fn list(&self, old: &[u32], added: &[u32], offset: u32, out: &mut Vec<u32>) {
        out.extend_from_slice(&old[..old.partition_point(|&i| i < self.kept)]);
        out.extend(added.iter().map(|&i| i + offset));
        out.extend(old[old.partition_point(|&i| i < self.tail)..].iter().map(|&i| i - self.tail + self.to));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::html::{parse, DOCUMENT};

    const MEDIA: Media = Media { width: 800.0, height: 600.0, dark: false, scripting: true };

    fn sheet(source: &str, css: &str) -> SheetInput {
        SheetInput { css: css.into(), origin: Origin::Author, source: source.into(), media: None, sheets: 0, owner: None }
    }

    /// Everything a cascade says of the page's rules.
    fn said(c: &mut Cascade, dom: &Dom) -> Vec<String> {
        let mut out: Vec<String> = c
            .entries
            .iter()
            .zip(&c.orders)
            .map(|(e, order)| format!("{order} {} {} {:?} {:?} {:?}", e.sheet, e.selectors, e.layer, e.conditions, e.declarations.iter().map(|d| format!("{}:{}", d.property, d.value)).collect::<Vec<_>>()))
            .collect();
        out.push(format!("{:?} {:?} {:?} {} {}", c.layer_paths, c.layer_journal, c.unsupported_journal, c.anonymous, c.order));
        out.push(format!("{:?} {:?} {:?} {:?}", c.warnings, c.keyframes_journal, c.counter_styles, c.functions));
        let mut registered: Vec<String> = c.registered.iter().map(|(n, r)| format!("{n} {r:?}")).collect();
        registered.sort();
        out.push(format!("{registered:?} {:?} {}", c.starting.iter().map(|s| (&s.1, s.2)).collect::<Vec<_>>(), c.container_rules));
        out.push(format!("{:?}", c.font_faces.iter().map(|f| &f.face).collect::<Vec<_>>()));
        for e in dom.descendants_and_self(DOCUMENT) {
            let mut pseudo = Vec::new();
            let found = c.cascade(dom, e, None, &mut pseudo);
            out.push(format!("{e}: {:?} {:?}", found.iter().map(|f| (&f.declaration.property, &f.declaration.value)).collect::<Vec<_>>(), pseudo.iter().map(|(n, f)| (n, &f.declaration.value)).collect::<Vec<_>>()));
            out.push(format!("{:?}", c.state_rules_for(dom, e)));
        }
        out
    }

    /// Style sheets changed one after the other, each time a cascade made from the one before (its seed, its indexes,
    /// what its elements matched): it says what one made whole says. A rule added at the end of a sheet in the middle,
    /// a sheet put in, one taken out, one whose layers, @keyframes, @property or @starting-style change, one whose text
    /// ended inside a rule.
    #[test]
    fn a_cascade_made_from_the_one_before_says_what_one_made_whole_says() {
        let dom = parse(
            "<body class=page><p id=x class='a b'>t<b class=c>u</b></p><ul class=list><li class=a><li class='b d'></ul><svg><g class=c><path class=d /></g></svg></body>",
            false,
        );
        let first = sheet("first.css", "p { color: red } .a { margin: 1px } .list li:nth-child(2) { top: 0 } @layer base { .b { left: 1px } } @property --p { syntax: '<number>'; inherits: false; initial-value: 1 }");
        let last = sheet(
            "last.css",
            ".b, .c { padding: 2px } .a:hover .c { color: blue } @layer base, over; @layer over { .d { width: 1px } } @layer { .d { width: 2px } } \
             @keyframes k { to { top: 1px } } @starting-style { .a { opacity: 0 } } @counter-style mine { system: cyclic; symbols: x } \
             @container (width > 1px) { .c { height: 1px } } p:bogus { color: red } @media (min-width: 100px) { .d::before { content: 'x' } }",
        );
        let middle = [
            ".a { color: green }",
            ".a { color: green }\n.v1 { left: 1px }",
            ".a { color: green }\n.v1 { left: 1px }\n.b { left: 2px }",
            ".a { color: green }\n.v1 { left: 1px }\n.b { left: 2px } .d { bottom: 3px } @media (max-width: 1px) { .a { left: 9px } }",
            ".b { left: 2px }",
            ".b { left: 2px } @layer mine { .b { right: 1px } }",
            ".b { left: 2px } @layer mine { .b { right: 1px } } @layer { .c { right: 2px } }",
            ".b { left: 2px } @property --q { syntax: '*'; inherits: true } @starting-style { .b { opacity: .5 } }",
            ".b { left: 2px } @property --q { syntax: '*'; inherits: true } @starting-style { .b { opacity: .5 } } .c { right: 3px }",
            ".b { left: 2px } .c { right: 3px",
            ".b { left: 2px } .c { right: 3px } .a { top: 4px }",
            ".b { left: 2px } .c { right: 3px } .a { top: 4px } /* open",
            ".b { left: 2px } .c { right: 3px } .a { top: 4px } /* open .a { top: 5px } */ .a { bottom: 6px }",
            ".a::before { content: 'y' }",
            "",
            "@import 'none.css';",
            "@import 'none.css'; .a { color: teal }",
            ".b { color: 'a}b' } @keyframes k { to { left: 1px } } @font-face { font-family: F; src: url(f.woff) }",
            ".b { color: 'a}b' } @keyframes k { to { left: 1px } } @font-face { font-family: F; src: url(f.woff) } .b\\} { top: 1px } .b { top: 7px }",
        ];
        let mut steps: Vec<Vec<SheetInput>> = middle.iter().map(|css| vec![first.clone(), sheet("m.css", css), last.clone()]).collect();
        let extra = sheet("extra.css", ".c { color: pink } p { left: 0 }");
        steps.push(vec![first.clone(), extra.clone(), sheet("m.css", middle[0]), last.clone()]);
        steps.push(vec![first.clone(), extra.clone(), last.clone()]);
        steps.push(vec![first.clone(), last.clone()]);
        steps.push(vec![last.clone()]);
        steps.push(vec![extra.clone(), last.clone(), first.clone()]);
        steps.push(vec![extra.clone(), last.clone(), last.clone(), first.clone()]);
        let seed = RefCell::new(CascadeSeed::default());
        let mut before: Option<Cascade> = None;
        for (n, inputs) in steps.into_iter().enumerate() {
            let mut again = Cascade::new(MEDIA, None);
            again.add_all(inputs.clone(), Some(&seed));
            let mut whole = Cascade::new(MEDIA, None);
            whole.add_all(inputs, None);
            if let Some(mut before) = before.take() {
                again.take_indexes_from(&before);
                let reach = again.changed_since(&before);
                again.take_matches_from(&mut before);
                // (As `restructure` does with the elements the changed rules may match.)
                for e in dom.descendants_and_self(DOCUMENT) {
                    if reach.may_match(&dom[e]) || !reach.scoped.is_empty() || !reach.wide.is_empty() {
                        again.forget(e);
                    }
                }
            }
            assert_eq!(said(&mut again, &dom), said(&mut whole, &dom), "step {n}");
            let reaches = |c: &mut Cascade| format!("{:?}", c.positional_reach().iter().map(|p| p.element.all).collect::<Vec<_>>());
            assert_eq!(reaches(&mut again), reaches(&mut whole), "step {n}");
            for features in [(2, "a"), (2, "b"), (2, "c"), (3, "class"), (4, "hover")] {
                let of = |c: &mut Cascade| {
                    let i = c.invalidation(&[(features.0, features.1.to_string())]);
                    let mut names: Vec<String> = i.tags.iter().chain(&i.ids).chain(&i.classes).map(|n| n.to_string()).collect();
                    names.sort();
                    (i.all, i.siblings, names)
                };
                assert_eq!(of(&mut again), of(&mut whole), "step {n} {features:?}");
            }
            before = Some(again);
        }
    }

    /// A rule added to a style sheet of the page's (`insertRule`) is the one rule read: the others are those the cascade
    /// before had, shared, before it and after it, and an element it does not reach keeps what it matched.
    #[test]
    fn a_rule_added_is_the_one_rule_read() {
        let dom = parse("<p id=x class=a>t</p><p id=y class=b>u</p>", false);
        let (x, y) = (dom.find_by_id(DOCUMENT, "x").unwrap(), dom.find_by_id(DOCUMENT, "y").unwrap());
        let inputs = |middle: &str| vec![sheet("first.css", "p { color: red }"), sheet("m.css", middle), sheet("last.css", ".a { top: 1px } .b { top: 2px }")];
        let seed = RefCell::new(CascadeSeed::default());
        let mut before = Cascade::new(MEDIA, None);
        before.add_all(inputs(".a { left: 1px }"), Some(&seed));
        for e in [x, y] {
            before.cascade(&dom, e, None, &mut Vec::new());
        }
        let mut again = Cascade::new(MEDIA, None);
        again.add_all(inputs(".a { left: 1px }\n.a { left: 2px }"), Some(&seed));
        assert_eq!(again.alike(&before), (2, 2));
        let shared = again.entries.iter().filter(|e| before.entries.iter().any(|b| Rc::ptr_eq(e, b))).count();
        assert_eq!((shared, again.entries.len()), (4, 5));
        assert_eq!(again.orders, [0, 1, 2, 3, 4]);
        again.take_indexes_from(&before);
        assert!(again.alike.is_some() && again.index.is_none(), "the indexes taken, and no other made");
        again.take_matches_from(&mut before);
        let left = |c: &mut Cascade, e| c.cascade(&dom, e, None, &mut Vec::new()).iter().map(|f| format!("{}:{}", f.declaration.property, f.declaration.value)).collect::<Vec<_>>();
        assert!(again.matched_rules.contains_key(&y));
        assert_eq!(left(&mut again, y), ["color:red", "top:2px"]);
        again.forget(x);
        assert_eq!(left(&mut again, x), ["color:red", "left:1px", "left:2px", "top:1px"]);
    }
}
