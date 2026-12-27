//! What a change of the page (a state, a class, a script's style) gives a property its host does not move by itself
//! (`motion::fields_of`), where a transition of the element names it (CSS Transitions 1 §3): its computed value before
//! and after, as text (`resolved.rs`), which the host moves (`between.rs`) and gives back for each moment as
//! declarations of the cascade's transitions origin (`CompiledPage::animate_declarations`).

use super::moments::{apart, is_colour, is_side_colour, longhands, Moved};
use super::Compilation;
use crate::computed::{wide, Computed};
use crate::css_parser::Declaration;
use crate::motion::{fields_of, field, TransitionSpec, TOLD};
use crate::html::ElementId;
use crate::node::{NodeId, Tree};
use std::rc::Rc;

/// The declarations of an element (or of its pseudo-element) that give it a property a transition may move so, lowest
/// precedence first; shared by all that match the same rules.
pub(crate) type Movable = Rc<[Rc<Declaration>]>;

/// What a page has that makes a transition move more by declarations than in the others: 1 for colours that are not of the
/// old notations, 2 for sizes between a keyword and a length; and, of an element, 4 for transitions of its own (`TRANSITS`).
pub(crate) type PageMoves = u8;

/// An element with transitions: the colours of its border's sides are then looked at one by one. (Kept for each box with a
/// border, they took 6 % of a page's compilation, and their memory.)
const TRANSITS: PageMoves = 4;

/// The most elements whose colours one change of the page moves by declarations: each of their moments styles them again.
const MOST_COLOURS: usize = 64;

/// The most changes kept for a host that does not take them.
const MOST_CHANGES: usize = 65_536;

/// One property of an element's node, or of its pseudo-element's, that a change gave another value.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub node: NodeId,
    pub property: String,
    pub before: String,
    pub after: String,
}

/// A property without its prefix, where the standard one is what it means.
fn standard(property: &str) -> &str {
    property.strip_prefix("-webkit-").filter(|p| super::between::moves(p) || *p == "mask").unwrap_or(property)
}

/// The longhands a declaration gives, of those a transition may move so among others.
fn given_by(property: &str) -> Vec<&str> {
    match property {
        "font" => vec!["font-weight", "font-style", "font-stretch"],
        "background" => vec!["background-position-x", "background-position-y", "background-size", "background-color"],
        "background-position" => vec!["background-position-x", "background-position-y"],
        _ => longhands(standard(property)),
    }
}

/// Whether a transition of a longhand goes by the declarations of the moment: it has values between two, and the host
/// has no field to move it by (nor its own transition of it: an outline's colour, a grid's tracks).
fn goes_by_declarations(name: &str, page: PageMoves) -> bool {
    if matches!(name, "color" | "background-color") {
        return page & 1 != 0;
    }
    if super::between::is_sizing(name) {
        return page & 2 != 0;
    }
    if is_side_colour(name) {
        return page & TRANSITS != 0;
    }
    super::between::moves(name)
        && (fields_of(name) == field::NONE || super::moments::is_corner(name) || super::moments::is_told(name))
        && !matches!(name, "outline-color" | "grid-template-columns" | "grid-template-rows" | "display" | "content-visibility")
}

/// Whether a declaration gives such a longhand (`Sheets::movable`). A background of one colour gives none to see.
pub(crate) fn is_movable(d: &Declaration, page: PageMoves) -> bool {
    // (Asked of every declaration of a page's rules, and few give one: their names' first letters and lengths first.)
    static NAMES: std::sync::LazyLock<[u32; 26]> = std::sync::LazyLock::new(|| {
        let mut names = [0; 26];
        for name in super::between::moving_names().chain(super::moments::SHORTHANDS.iter().copied()).chain(["font"]) {
            if given_by(name).iter().any(|name| goes_by_declarations(name, 7)) {
                names[usize::from(name.as_bytes()[0] - b'a')] |= 1 << name.len().min(31);
            }
        }
        names
    });
    let name = d.property.strip_prefix("-webkit-").unwrap_or(&d.property);
    let first = name.as_bytes().first().map_or(26, |b| usize::from(b.wrapping_sub(b'a')));
    if NAMES.get(first).is_none_or(|lengths| lengths & 1 << name.len().min(31) == 0) || page & 1 == 0 && name == "background" && !d.value.contains('(') {
        return false;
    }
    // (Those most boxes have, told by the page alone.)
    match name {
        "color" | "background-color" | "width" | "height" | "min-width" | "min-height" | "max-width" | "max-height" => return goes_by_declarations(name, page),
        "border" | "border-color" | "border-top" | "border-right" | "border-bottom" | "border-left" if page & TRANSITS == 0 => return false,
        _ => {}
    }
    given_by(&d.property).iter().any(|name| goes_by_declarations(name, page))
}

/// Those of some declarations a transition may move by the moment's; None without any.
pub(crate) fn movable<'a>(declarations: impl Iterator<Item = &'a Rc<Declaration>> + Clone, page: PageMoves) -> Option<Movable> {
    let transits = declarations.clone().any(|d| d.property.starts_with("transition") || d.property.starts_with("-webkit-transition"));
    let page = if transits { page | TRANSITS } else { page };
    let found: Vec<Rc<Declaration>> = declarations.filter(|d| is_movable(d, page)).cloned().collect();
    (!found.is_empty()).then(|| found.into())
}

/// Whether a transition is of this longhand: its own, its shorthand's or every property's.
pub fn covers(spec: &TransitionSpec, name: &str) -> bool {
    spec.covers(name) || standard(&spec.property) == name || given_by(&spec.property).contains(&name)
}

/// Whether a declared value computes otherwise with what surrounds it: another font, custom property. (`currentcolor`
/// stays one: no transition of `fill: currentcolor` starts with one of its colour, Chromium 152.)
fn is_relative(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    super::apply::has_substitution(value)
        || ["em", "ex", "ch", "ic", "lh", "cap"].iter().any(|unit| {
            lower.match_indices(unit).any(|(at, _)| at > 0 && lower.as_bytes()[at - 1].is_ascii_digit())
        })
        || matches!(lower.as_str(), "inherit" | "unset" | "bolder" | "lighter")
}

/// The inherited properties a transition moves so that two styles have otherwise.
fn inherited_otherwise<'a>(a: &'a Computed, b: &'a Computed) -> Vec<&'a str> {
    let mut found: Vec<&str> = Vec::new();
    if !Rc::ptr_eq(&a.text_other, &b.text_other) {
        for name in a.text_other.keys().chain(b.text_other.keys()) {
            if a.text_other.get(name) != b.text_other.get(name) && goes_by_declarations(name, 0) && !found.contains(&&**name) {
                found.push(name);
            }
        }
    }
    for (name, same) in [
        ("font-weight", a.font_weight == b.font_weight),
        ("text-shadow", a.text_shadows == b.text_shadows),
        ("border-spacing", (a.border_spacing_x, a.border_spacing_y) == (b.border_spacing_x, b.border_spacing_y)),
        ("caret-color", a.caret_color == b.caret_color),
        ("color", a.color == b.color || (a.wide | b.wide) & wide::TEXT == 0),
    ] {
        if !same {
            found.push(name);
        }
    }
    found
}

/// An element's transitions.
fn specs_of(m: &crate::computed::ComputedMotion) -> Option<Vec<TransitionSpec>> {
    TransitionSpec::of(m.transition_properties.as_deref(), m.transition_durations.as_deref(), m.transition_easings.as_deref(), m.transition_delays.as_deref())
}

/// Whether one of an element's transitions is of `display`, `allow-discrete` and longer than nothing.
fn transitions_display(m: &crate::computed::ComputedMotion) -> bool {
    let Some(discrete) = m.transition_discrete.as_ref().filter(|d| d.contains(&true)) else { return false };
    let all = ["all".to_string()];
    let properties = m.transition_properties.as_deref().unwrap_or(&all);
    let Some(at) = properties.iter().rposition(|p| p == "display" || p == "all") else { return false };
    let time = |list: &Option<Vec<String>>| list.as_ref().filter(|l| !l.is_empty()).and_then(|l| crate::motion::time(&l[at % l.len()])).unwrap_or(0.0);
    discrete[at % discrete.len()] && time(&m.transition_durations).max(0.0) + time(&m.transition_delays) > 0.0
}

impl Compilation {
    /// What the page has that its transitions move by declarations (`PageMoves`).
    pub(super) fn page_moves(&self) -> PageMoves {
        PageMoves::from(self.wide_page) | PageMoves::from(self.sizes_page) << 1
    }

    /// An element that a change hides (`display: none`) where a transition of `display` is `allow-discrete` (CSS Transitions
    /// 2 §3.1, CSS Display 4 §2.9): shown as it was until its host says the transition is over, the change told (`take_changes`).
    /// One shown again meanwhile is told so too.
    pub(super) fn hold_display(&mut self, element: ElementId, tag: &str, c: &mut Computed, parent: &Computed) {
        let of = (element, 0);
        if self.momentary {
            return;
        }
        if !c.motion.as_deref().is_some_and(transitions_display) {
            self.displayed.remove(&element);
            return;
        }
        let held = self.moving_over.get(&of).is_some_and(|list| list.iter().any(|d| d.property == "display"));
        let now = if held {
            let animated = super::build::Animated { element, pseudo: None, tag };
            self.computed_unmoved(&animated, c, parent, Some(element) == self.root_element).display
        } else {
            c.display.clone()
        };
        let before = self.displayed.insert(element, now.clone());
        let Some(before) = before.filter(|before| *before != now && self.pass.is_some() && self.holds_visibility && self.changes.len() < MOST_CHANGES) else { return };
        if now == "none" {
            self.changes.push((of, "display".into(), before.to_string(), "none".into()));
            self.moving_over.entry(of).or_default().push(Declaration { property: "display".into(), value: before.to_string(), important: false });
            c.display = before;
        } else if held {
            self.changes.push((of, "display".into(), "none".into(), now.to_string()));
        }
    }

    /// The registered custom properties a transition of an element moves (CSS Properties and Values API 1 §6.2) that a
    /// change gave another value: those its transitions name, and with `all` those it declares.
    fn registered_changed(&mut self, of: Moved, shown: bool, c: &Computed, parent: &Computed, moves: Option<&crate::computed::ComputedMotion>) {
        if self.momentary {
            return;
        }
        let Some(specs) = moves.and_then(specs_of).filter(|specs| specs.iter().any(|s| s.property == "all" || s.property.starts_with("--"))) else {
            self.registered_was.remove(&of);
            return;
        };
        let runs = self.moving_over.get(&of).is_some_and(|list| list.iter().any(|d| d.property.starts_with("--")));
        let tag = self.dom[of.0].tag.clone();
        let animated = super::build::Animated { element: of.0, pseudo: [None, Some("before"), Some("after")][usize::from(of.1)], tag: &tag };
        let still = runs.then(|| self.computed_unmoved(&animated, c, parent, Some(of.0) == self.root_element));
        let c = still.as_ref().unwrap_or(c);
        let own = if specs.iter().any(|s| s.property == "all") && !Rc::ptr_eq(&c.custom, &parent.custom) { c.custom.declared().map(|n| n.to_string()).collect() } else { Vec::new() };
        let was = self.registered_was.remove(&of);
        let named = specs.iter().map(|s| s.property.clone()).filter(|p| p.starts_with("--"));
        let mut now: Vec<(String, String)> = Vec::new();
        for name in named.chain(own).chain(was.iter().flatten().map(|(name, _)| name.clone())) {
            if now.iter().any(|(n, _)| *n == name) {
                continue;
            }
            let Some(r) = self.cascade.registered.get(&name).filter(|r| r.syntax.0.is_some()) else { continue };
            let value = c.custom.get(&name).map(str::to_string).or_else(|| r.initial.clone());
            now.extend(value.map(|value| (name, value.trim().to_string())));
        }
        if let Some(was) = &was
            && shown
            && self.pass.is_some()
            && self.holds_visibility
            && !self.placed_anew.contains(&of.0)
        {
            for (name, after) in &now {
                let Some(r) = self.cascade.registered.get(name).cloned() else { continue };
                let before = was.iter().find(|(n, _)| n == name).map(|(_, v)| v.clone()).or_else(|| {
                    let above = r.inherits.then(|| parent.custom.get(name).map(str::to_string)).flatten();
                    above.or_else(|| r.initial.clone())
                });
                let Some(before) = before.filter(|before| before != after && self.changes.len() < MOST_CHANGES) else { continue };
                let property = if self.draws_custom(&animated, name, r.inherits) { name.clone() } else { format!("{TOLD}{name}") };
                let [before, after] = [&before, after].map(|value| crate::registered::moving(&r.syntax, value));
                self.changes.push((of, property, before, after));
            }
        }
        self.registered_was.insert(of, now);
    }

    /// Whether something drawn reads a custom property of an element: its own declarations, or what is under it.
    fn draws_custom(&mut self, of: &super::build::Animated, name: &str, inherits: bool) -> bool {
        let reads = |list: &[Declaration]| list.iter().any(|d| d.value.contains(name));
        let own = match of.pseudo {
            // (Looked for here, at a change: kept for each element, no two with such a transition would share their values.)
            None => self.declared_list(of.element, None).iter().any(|d| !d.property.starts_with("--") && super::apply::has_substitution(&d.value) && d.value.contains(name)),
            Some(which) => reads(&self.pseudo_dependents(of.element, which).0),
        };
        let holds = || of.pseudo.is_none() && (self.dom.elements(of.element).next().is_some() || self.pseudo_of.get(&of.element).is_some_and(|p| p.iter().next().is_some()));
        own || inherits && holds() && self.cascade.times_read(name) > 0
    }

    /// An element's values computed again (`c`; `which`: its own, 0, its `::before`'s, 1, or its `::after`'s, 2), the
    /// declarations it has now of what a transition may move (`now`): what changed since it was last computed, kept for
    /// the host (`take_changes`) when its transitions name it. Nothing on its first style (§3: no before-change style; one
    /// put elsewhere is as new, `placed_anew`),
    /// nor out of the layout (`shown`: before and now), nor for what a moment of the host's animations and transitions changes.
    pub(super) fn values_changed(&mut self, of: Moved, now: Option<Movable>, shown: bool, c: &Computed, parent: &Computed) {
        let was = match &now {
            Some(list) => self.movable_of.insert(of, list.clone()),
            None if self.movable_of.is_empty() => None,
            None => self.movable_of.remove(&of),
        };
        let moves = c.motion.as_deref().filter(|m| m.transition_durations.is_some() || m.transition_delays.is_some());
        if !self.cascade.registered.is_empty() {
            self.registered_changed(of, shown, c, parent, moves);
        }
        if of.1 != 0 && moves.is_some() {
            self.pseudo_moves.insert(of);
        } else if of.1 != 0 && !self.pseudo_moves.is_empty() {
            self.pseudo_moves.remove(&of);
        }
        if !shown || self.placed_anew.contains(&of.0) || !self.holds_visibility || self.momentary || self.pass.is_none() || self.changes.len() >= MOST_CHANGES {
            return;
        }
        let Some(m) = moves else { return };
        let Some(specs) = specs_of(m) else { return };
        let (element, which) = of;
        let pass = self.pass.as_mut().expect("a change");
        let kept = pass.before.remove(&element);
        let was_kept = kept.is_some();
        // (Its values of before not kept (`keeps_values`): those of now, with its declarations of before and what its
        // parent gave it then.)
        let above = if which == 0 { self.dom[element].parent.and_then(|p| self.pass.as_ref()?.before.get(&p).cloned()) } else { None };
        let own_before = match kept {
            Some(before) => before,
            // (Without a box before: `display: none`, no transition of it starts.)
            None if self.node_of.get(&element).is_none_or(|n| self.tree[n].style.display == crate::ui::UiDisplay::None) => return,
            None if which == 0 => self.values_of_before(element, c, was.as_ref(), now.as_ref(), above.as_ref().unwrap_or(parent), parent),
            None => match self.computed.get(&element) {
                Some(own) => Computed::clone(own),
                None => return,
            },
        };
        if own_before.display != "none" && c.display != "none" {
            if which == 0 {
                self.compare_values(of, was, now, (&own_before, above.as_ref().unwrap_or(parent)), (c, parent), &specs);
            } else if self.pseudo_node(of).is_some() {
                // (Its values before: its element's then, under what it declared of these.)
                let mut before = Computed::inherit(&own_before);
                let list: Vec<Rc<Declaration>> = was.iter().flat_map(|list| list.iter().cloned()).collect();
                let list = self.expand_shared(list, &mut Default::default());
                self.apply_declarations(&mut before, &own_before, &list, &mut Default::default(), &mut Default::default(), false);
                self.compare_values(of, was, now, (&before, &own_before), (c, parent), &specs);
            }
        }
        if was_kept {
            self.pass.as_mut().expect("a change").before.insert(element, own_before);
        }
    }

    /// Whether the values of an element are kept once drawn (`trim`), for a change to know those of before: where a
    /// declaration of what a transition moves computes with others of them (a length of its font, a custom property).
    pub(super) fn keeps_values(&self, element: crate::html::ElementId) -> bool {
        !self.movable_of.is_empty()
            && [0, 1, 2].iter().any(|&which| self.movable_of.get(&(element, which)).is_some_and(|list| list.iter().any(|d| is_relative(&d.value))))
    }

    /// An element's values of before a change that were not kept, for what a transition moves: its values of now (`c`),
    /// with its declarations of before (`was`) for those of now, and what it inherited then (`above`) of what changed.
    fn values_of_before(&mut self, element: crate::html::ElementId, c: &Computed, was: Option<&Movable>, now: Option<&Movable>, above: &Computed, parent: &Computed) -> Computed {
        let mut before = c.clone();
        let mut names: Vec<&str> = now.iter().flat_map(|list| list.iter()).flat_map(|d| given_by(&d.property)).filter(|name| goes_by_declarations(name, self.page_moves() | TRANSITS)).collect();
        names.extend(inherited_otherwise(above, parent));
        let mut list: Vec<Rc<Declaration>> = Vec::with_capacity(names.len());
        for name in names {
            let known = !matches!(name, "color" | "background-color") && !is_side_colour(name) || was.is_some_and(|was| was.iter().any(|d| given_by(&d.property).contains(&name)));
            let value = if known { None } else { self.drawn_colour((element, 0), name) }.unwrap_or_else(|| "unset".into());
            list.push(Rc::new(Declaration { property: name.to_string(), value, important: false }));
        }
        list.extend(was.iter().flat_map(|list| list.iter().cloned()));
        let list = self.expand_shared(list, &mut Default::default());
        self.apply_declarations(&mut before, above, &list, &mut Default::default(), &mut Default::default(), false);
        before
    }

    /// The properties of an element that its declarations of before (`was`) and of now give, and those it inherits
    /// otherwise, compared where a transition is of them: its values, and those they are of (its parent's), of before
    /// and of now.
    fn compare_values(&mut self, of: Moved, was: Option<Movable>, now: Option<Movable>, before: (&Computed, &Computed), after: (&Computed, &Computed), specs: &[TransitionSpec]) {
        let ((before, parent_before), (c, parent)) = (before, after);
        let of_list = |list: &Option<Movable>, name: &str| -> Option<Rc<Declaration>> {
            list.iter().flat_map(|l| l.iter()).rev().find(|d| given_by(&d.property).contains(&name)).cloned()
        };
        let mut names: Vec<&str> = Vec::new();
        for d in was.iter().chain(&now).flat_map(|list| list.iter()) {
            for name in given_by(&d.property) {
                if goes_by_declarations(name, self.page_moves() | TRANSITS) && !names.contains(&name) && specs.iter().any(|s| covers(s, name)) {
                    names.push(name);
                }
            }
        }
        // What it inherits: its parent's changed.
        let mut inherited = inherited_otherwise(before, c);
        inherited.retain(|name| !names.contains(name) && specs.iter().any(|s| covers(s, name)));
        let own = names.len();
        names.extend(inherited);
        // (The host moves the colours by itself, but some: `apart`; not a transition of one side of a border.)
        if names.iter().any(|name| is_colour(name)) {
            let sides: Vec<&str> = names.iter().copied().filter(|name| is_side_colour(name)).collect();
            let mut fields = apart(before, &sides) | apart(c, &sides);
            let of_side = |s: &TransitionSpec| s.property.starts_with("border-") && given_by(&s.property).iter().filter(|name| is_side_colour(name)).count() == 1;
            if !sides.is_empty() && specs.iter().any(of_side) {
                fields |= field::BORDER_RGBA;
            }
            // (Many at once, a page that goes dark: its host moves them, each in the old way, and no frame is late.)
            if fields != field::NONE && self.colours_declared >= MOST_COLOURS {
                fields = field::NONE;
            }
            names.retain(|name| !is_colour(name) || fields_of(name) & fields != 0);
            self.colours_declared += usize::from(names.iter().any(|name| is_colour(name)));
        }
        if names.is_empty() {
            return;
        }
        // The after-change style has no transition's value of the moment (§3).
        let moving = self.moving_over.remove(&of);
        let tag = self.dom[of.0].tag.clone();
        let animated = super::build::Animated { element: of.0, pseudo: [None, Some("before"), Some("after")][usize::from(of.1)], tag: &tag };
        let still = moving.is_some().then(|| self.computed_unmoved(&animated, c, parent, Some(of.0) == self.root_element));
        let after = still.as_ref().unwrap_or(c);
        for (i, name) in names.into_iter().enumerate() {
            let runs = moving.as_ref().is_some_and(|list| list.iter().any(|d| d.property == name));
            let (old, new) = (of_list(&was, name), of_list(&now, name));
            let same = i < own
                && match (&old, &new) {
                    (Some(a), Some(b)) => (Rc::ptr_eq(a, b) || a.property == b.property && a.value == b.value) && !is_relative(&a.value),
                    _ => false,
                };
            if same && !runs {
                continue;
            }
            let value = match old {
                Some(d) => Rc::new(Declaration { important: false, ..Declaration::clone(&d) }),
                None => {
                    // (An svg's own attribute; what it inherited, kept as text or not.)
                    let drawn = of.1 == 0 && super::compute::SVG_INHERITED.contains(&name) && tag != "html";
                    let attribute = self.dom[of.0].attr(name).filter(|_| drawn).map(str::to_string);
                    let value = attribute.or_else(|| before.text_other.get(name).cloned()).unwrap_or_else(|| "unset".into());
                    Rc::new(Declaration { property: name.to_string(), value, important: false })
                }
            };
            let was_shown = match moving.as_ref().and_then(|list| list.iter().find(|d| d.property == name)) {
                Some(d) => Some(d.value.clone()),
                None => {
                    self.last_word = Some((of, value));
                    let was_shown = self.value_in(&animated, before, parent_before, name);
                    self.last_word = None;
                    was_shown
                }
            };
            let (Some(was_shown), Some(now_shown)) = (was_shown, self.value_in(&animated, after, parent, name)) else { continue };
            // (Two lengths are the host's; a keyword's size moves where the page says so, or by a calculation of it.)
            if super::between::is_sizing(name) {
                let keywords = [&was_shown, &now_shown].map(|value| super::between::keyword_size(value).is_some());
                let written = was_shown.starts_with("calc-size(") || now_shown.starts_with("calc-size(");
                if keywords == [false; 2] || !written && self.told(of.0, animated.pseudo, "interpolate-size", true, after).as_deref() != Some("allow-keywords") {
                    continue;
                }
            }
            // (A corner of pixels is moved by the host.)
            if super::moments::is_corner(name) && !was_shown.contains(['%', ' ']) && !now_shown.contains(['%', ' ']) {
                continue;
            }
            if was_shown != now_shown || runs {
                let property = if super::moments::is_told(name) { format!("{TOLD}{name}") } else { name.to_string() };
                self.changes.push((of, property, was_shown, now_shown));
            }
        }
        if let Some(moving) = moving {
            self.moving_over.insert(of, moving);
        }
    }

    /// An element's text's colour, its background's or a side's of its border, as it was last drawn: for the first change that
    /// gives the page a colour in the new notations, or the element its transitions, whose declarations of before were not
    /// kept (`is_movable`).
    fn drawn_colour(&self, of: Moved, name: &str) -> Option<String> {
        let node = &self.tree[self.node_of_moved(of)?];
        if is_side_colour(name) {
            let Some(sides) = node.border_sides.as_deref() else { return Some(crate::motion::css_color(node.style.border_rgba)) };
            let side = match name {
                "border-top-color" => &sides.top,
                "border-right-color" => &sides.right,
                "border-bottom-color" => &sides.bottom,
                _ => &sides.left,
            };
            return Some(crate::motion::css_color(if side.css_style.is_some() { side.css_rgba } else { side.rgba }));
        }
        let rgba = if name == "color" { node.children.iter().find(|&&n| self.tree[n].text.is_some()).map(|&n| self.tree[n].text_style.rgba)? } else { node.style.rgba };
        Some(crate::motion::css_color(if rgba == super::build::FILL_MARKER { 0 } else { rgba }))
    }

    /// What the changes since the last time gave the properties a transition moves by declarations, by node.
    fn take_changes(&mut self) -> Vec<Change> {
        let taken = std::mem::take(&mut self.changes);
        self.colours_declared = 0;
        taken
            .into_iter()
            .filter_map(|(of, property, before, after)| Some(Change { node: self.node_of_moved(of)?, property, before, after }))
            .collect()
    }

    /// The box of an element, or of its `::before` or `::after`.
    fn node_of_moved(&self, of: Moved) -> Option<NodeId> {
        if of.1 == 0 { self.node_of.get(&of.0) } else { self.pseudo_node(of) }
    }

    fn pseudo_node(&self, of: Moved) -> Option<NodeId> {
        let name = if of.1 == 1 { "::before" } else { "::after" };
        let held = |tree: &Tree, n: NodeId| tree[n].children.iter().copied().find(|&child| tree[child].name.as_deref() == Some(name) && !self.element_of.contains_key(&child));
        let own = self.node_of.get(&of.0)?;
        // (In an anonymous box around the inline ones, perhaps.)
        held(&self.tree, own).or_else(|| {
            let around = self.tree[own].children.iter().copied().filter(|n| !self.element_of.contains_key(n) && self.tree[*n].name.as_deref().is_none_or(|n| !n.starts_with("::")));
            around.into_iter().find_map(|n| held(&self.tree, n))
        })
    }
}

impl super::CompiledPage {
    /// What the page's changes since the last call gave the properties a host moves by declarations
    /// (`animate_declarations`), where a transition of their element names them: for its host to start or turn back a
    /// transition of each (`between`).
    pub fn take_changes(&mut self) -> Vec<Change> {
        if self.compilation.as_ref().is_none_or(|c| c.changes.is_empty()) {
            return Vec::new();
        }
        self.with_compilation("changes", |c| c.take_changes()).unwrap_or_default()
    }
}
