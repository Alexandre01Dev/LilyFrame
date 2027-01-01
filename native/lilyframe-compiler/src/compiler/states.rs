//! A compiled page's dynamic states, ported from the C# `HtmlCssCompiler.States.cs`: where the pointer is
//! (`:hover`), what a press is on (`:active`), what has the focus (`:focus`, `:focus-visible`, `:focus-within`), and
//! the viewport's size (media queries, viewport units). Each change restyles only what a rule naming a state (or a
//! flipped media condition) applies to differently, and what inherits from it: the elements are built again and the
//! page's nodes patched with what differs.

use super::{CompiledPage, Compilation};
use crate::cascade::Media;
use crate::computed::Computed;
use crate::html::ElementId;
use crate::node::{Node, NodeId, TableParts};
use crate::selector::{self, MatchState};
use crate::ui::{UiAlign, UiDisplay, UiJustify, UiPosition, UiStyle};
use std::collections::{HashMap, HashSet};

/// One change of state being applied: what it restyles, and what it found on the way.
#[derive(Default)]
pub struct RestylePass {
    pub(super) restyled: HashSet<ElementId>,
    pub(super) visited: HashSet<ElementId>,
    pub(super) inherit_changed: HashSet<ElementId>,
    /// The containers whose size is another to what they hold (`Compilation::container_computed`), and what they hold as
    /// it is met: built again, however deep.
    pub(super) contained: HashSet<ElementId>,
    /// Whether each element sized in container query units is among `restyled`.
    pub(super) units_restyled: bool,
    /// What the @container queries asked of their new sizes took to read (`Cascade::container_flips`).
    pub(super) queries_read: usize,
    pub(super) before: HashMap<ElementId, Computed>,
    /// Whether an element computed again gives its children other values of what they take by name
    /// (`Compilation::takes_otherwise`).
    pub(super) gives_otherwise: HashMap<ElementId, bool>,
    /// The last two compared and what came of it: the items of a list change alike.
    pub(super) last_given: Option<(Computed, std::rc::Rc<Computed>, bool)>,
    /// The element each fresh node was built for (a structural change adopts some: `structure.rs`).
    pub(super) fresh: HashMap<NodeId, ElementId>,
    /// Each stand-in and the node it stands for.
    pub(super) stand_ins: HashMap<NodeId, NodeId>,
    /// The fresh subtrees a change added in their places, and the old ones it took out (`rearrange`).
    pub(super) inserted: Vec<NodeId>,
    pub(super) removed: Vec<NodeId>,
    /// The nodes the stand-ins stand for (none may leave the tree), once a change takes boxes out.
    pub(super) kept: Option<HashSet<NodeId>>,
    /// Whether each top is reconciled with the tree as soon as it is built (`structure.rs`), not once all are.
    pub(super) at_once: bool,
    /// An element the pass built was met again, its node no more the tree's: the page is compiled again.
    pub(super) lost: bool,
    /// Whether a counter's value was shown when the pass began: the elements of a change are then counted from its top
    /// on (`counters_at_place`), each top's counters checked after it (`structure.rs`).
    pub(super) counting: bool,
    /// The element the pass builds again at its outermost (whose counters are those noted for it).
    pub(super) top: Option<ElementId>,
    /// The last place (as `order_of`) the top's subtree may hold: where a value shown in it by an element the page's
    /// build did not meet, or by an ::after, is taken to be (u32::MAX: not known).
    pub(super) top_end: u32,
    /// An element kept as it is was passed, the counters at its end not known: the next one counted takes those noted
    /// for it.
    pub(super) flow_broken: bool,
    /// Whether the element built next begins the first line of an element above whose marker, or first letter, is put in
    /// that line once its children are built (`Compilation::starts_line`).
    pub(super) first_line: FirstLine,
    /// A number the pass would show may be wrong (counters not known, or left stale before): the page is compiled again.
    pub(super) counters_unknown: bool,
    /// The html element's or the body's own overflow, or background colour, is another (`patch_one`): the viewport's is
    /// taken again (`take_viewport_again`).
    pub(super) viewport_overflow: bool,
    pub(super) canvas_colour: bool,
}

/// What an element's build is to find where its first line starts, in the children built for it: nothing, a place for a
/// list item's marker (through blocks), a first letter (through inline boxes too), or all that may be on that line.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum FirstLine {
    #[default]
    No,
    Marker,
    Letter,
    Line,
}

impl FirstLine {
    /// Whether what looks for the line's start goes in a box that is there: a block's lines, or an inline box's.
    pub(super) fn goes_in(self, n: &Node) -> bool {
        match self {
            FirstLine::No => false,
            FirstLine::Marker => super::pseudo::plain_block(n) || super::pseudo::no_box(n),
            FirstLine::Letter | FirstLine::Line => super::pseudo::plain_block(n) || super::pseudo::plain_inline(n) || super::pseudo::no_box(n),
        }
    }
}

/// An element's visibility drawn otherwise than it computes it (`Compilation::visibility_held`): as `Computed::visible`
/// and `collapsed`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct HeldVisibility {
    pub drawn: (bool, bool),
    pub base: (bool, bool),
    /// Given by the host's animation of it (kept until the host gives it back), not held by a change for a transition.
    pub animation: bool,
}

/// Whether an element's transitions (its after-change style's, CSS Transitions 1 §3) run its visibility from `from` to
/// `to`: one of them visible (Blink's `CSSVisibilityInterpolationType::MaybeMergeSingles` merges no other pair: hidden
/// to collapse is discrete, not transitioned), and the last transition naming it, or all, lasting longer than 0 with
/// its delay (CSS Transitions 1 §3: its combined duration).
pub(crate) fn transitions_visibility(c: &Computed, from: (bool, bool), to: (bool, bool)) -> bool {
    if from == to || !(from.0 || to.0) {
        return false;
    }
    let m = c.motion.as_deref();
    let specs = crate::motion::TransitionSpec::of(
        m.and_then(|m| m.transition_properties.as_deref()),
        m.and_then(|m| m.transition_durations.as_deref()),
        m.and_then(|m| m.transition_easings.as_deref()),
        m.and_then(|m| m.transition_delays.as_deref()),
    );
    specs.is_some_and(|specs| specs.iter().rev().find(|s| s.covers("visibility")).is_some_and(|s| s.duration.max(0.0) + s.delay > 0.0))
}

/// A node the pass keeps as it is (it and what is under it): nothing changed for it.
const KEPT_NAME: &str = "\0kept";

/// The pointer's element, the press's, the focus's, and whether the focus is visible.
pub type PageState = (Option<ElementId>, Option<ElementId>, Option<ElementId>, bool);

/// What one of the page's states (the pointer's, the press's, the focus's) is on as the page was last built: its
/// element and those above it, inner first, and the controls the labels among them label
/// (`Compilation::state_chain`). A DOM change that takes the element out of the document or moves it, or moves what
/// is above it, changes what matches the state, which the elements' own changes do not say
/// (`Compilation::states_moved`).
#[derive(Clone, Debug, Default)]
pub(crate) struct StateChain {
    pub(super) above: Vec<ElementId>,
    pub(super) controls: Vec<ElementId>,
}

impl StateChain {
    pub(super) fn contains(&self, e: ElementId) -> bool {
        self.above.contains(&e) || self.controls.contains(&e)
    }

    pub(super) fn elements(&self) -> impl Iterator<Item = ElementId> + '_ {
        self.above.iter().chain(&self.controls).copied()
    }
}

pub(super) fn set_states(s: PageState) {
    selector::set_state(MatchState { hovered: s.0, active: s.1, focused: s.2, focus_visible: s.3, any_state: false });
}

impl Compilation {
    /// While a pass builds again: None for an element it rebuilds, otherwise a stand-in for its node, kept as it is.
    pub(super) fn kept(&mut self, element: ElementId) -> Option<NodeId> {
        let parent = self.dom[element].parent;
        let old = self.node_of.get(&element);
        let pass = self.pass.as_ref().unwrap();
        // (Built already by this change, and met again as an element around it is built for it, `rebuild_top`, or as the
        // numbers after it are counted, `count_on`: its node holds what was built, when the tree still has it.)
        let built = pass.at_once && pass.visited.contains(&element);
        let contained = !built && !pass.contained.is_empty() && parent.is_some_and(|p| pass.contained.contains(&p));
        let again = !built && pass.restyled.contains(&element) || !built && parent.is_some_and(|p| pass.inherit_changed.contains(&p)) || old.is_none() || contained;
        if contained {
            self.pass.as_mut().unwrap().contained.insert(element);
            self.cascade.forget_matched(element);
        }
        if built && !old.is_some_and(|n| self.tree[n].parent.is_some_and(|p| self.tree[p].children.contains(&n))) {
            self.pass.as_mut().unwrap().lost = true;
        }
        // (What an element above puts in its first line is put in no stand-in: built again, the marker or the letter that
        // is in it going with its old nodes, or that may come in it.)
        let in_line = |c: &Self| old.is_some_and(|n| c.pass.as_ref().unwrap().first_line.goes_in(&c.tree[n]) || c.line_owner(n).is_some());
        // (`counts_otherwise` last: an element it keeps is counted.)
        // (A stand-in has no children: the table's parts a `display: contents` box holds are its parent's to place.)
        let parts = old.is_some_and(|n| self.tree[n].table_parts != TableParts::None);
        if again || !built && self.takes_otherwise(element, parent) || parts || in_line(self) || self.makes_scroll_parts(element) || self.pass.as_ref().unwrap().counting && self.counts_otherwise(element) {
            let pass = self.pass.as_mut().unwrap();
            pass.visited.insert(element);
            if let Some(before) = self.computed.remove(&element) {
                pass.before.entry(element).or_insert_with(|| std::rc::Rc::unwrap_or_clone(before));
            }
            return None;
        }
        let old = old.unwrap();
        // A stand-in that looks like the node to the build around it (a block, a line break…).
        let mut stand_in = Node::new(*self.tree[old].style);
        stand_in.name = Some(KEPT_NAME.into());
        stand_in.line_break = self.tree[old].line_break;
        let id = self.tree.add_node(stand_in);
        self.pass.as_mut().unwrap().stand_ins.insert(id, old);
        Some(id)
    }

    /// An element's visibility as it is drawn, given what it computes (`c`, changed to what is drawn): Blink's
    /// `CSSVisibilityInterpolationType` applied, where a transition of it starts from what was drawn, every point inside
    /// it visible. A change (`pass`) that makes an element compute another visibility than the one drawn holds the drawn
    /// one when a transition of it runs (on a live page, whose host runs the transition and gives it back at its end,
    /// `CompiledPage::animate_visibility`); a change that does not change it keeps what is held; one that changes it
    /// again starts another transition from what is drawn (or none: what it computes, at once). What the host gives
    /// (a transition's value of the moment, an animation's) is drawn as it is. The value inherited is the one drawn,
    /// as an animated value is.
    pub(super) fn compute_visibility(&mut self, element: ElementId, c: &mut Computed) {
        let base = (c.visible, c.collapsed);
        let set = self.visibility_set.remove(&element);
        let held = self.visibility_held.get(&element).copied();
        let drawn = match held {
            Some(h) if set || h.animation => Some(h.drawn),
            None if set => None,
            Some(h) if h.base == base => Some(h.drawn),
            Some(h) => transitions_visibility(c, h.drawn, base).then_some(h.drawn),
            None if self.holds_visibility => {
                let before = self.pass.as_ref().and_then(|p| p.before.get(&element)).map(|b| (b.visible, b.collapsed));
                before.filter(|&b| transitions_visibility(c, b, base))
            }
            None => None,
        };
        // (An animation's value is kept while it gives it, even where the element computes the same: a change of what
        // it computes does not show through, as animations override the cascade.)
        let animation = held.is_some_and(|h| h.animation);
        match drawn.filter(|&d| d != base || animation) {
            Some(d) => {
                self.visibility_held.insert(element, HeldVisibility { drawn: d, base, animation });
                (c.visible, c.collapsed) = d;
            }
            None => {
                self.visibility_held.remove(&element);
            }
        }
    }

    /// What an element's node records of its visibility (`Node::visibility`): as drawn (`c`), and as computed.
    pub(super) fn visibility_of(&self, element: ElementId, c: &Computed) -> [u8; 2] {
        let drawn = crate::node::visibility_code(c.visible, c.collapsed);
        let base = self.visibility_held.get(&element).map_or(drawn, |h| crate::node::visibility_code(h.base.0, h.base.1));
        [drawn, base]
    }

    /// An element computed again: what is under it is built again too when what it inherits changed, or when it became
    /// a query container or stopped being one (what is under it asks its @container rules of it, or of none now).
    pub(super) fn recomputed(&mut self, element: ElementId, now: &Computed) {
        let pass = self.pass.as_ref().unwrap();
        let before = pass.before.get(&element).filter(|before| inherits_but_custom(before, now) && before.container_type == now.container_type);
        let custom = before.map(|before| before.custom.clone());
        // (Of the custom properties, those something under it reads: `unread.rs`.)
        if !custom.is_some_and(|was| was == now.custom || self.custom_unread(element, &was, &now.custom)) {
            self.pass.as_mut().unwrap().inherit_changed.insert(element);
        }
    }

    /// The element a node is (a text leaf or a generated box: the element it is part of); None outside the page.
    fn element_of_node(&self, node: Option<NodeId>) -> Option<ElementId> {
        let mut n = node;
        while let Some(x) = n {
            if let Some(e) = self.element_of.get(&x) {
                return Some(e);
            }
            n = self.tree[x].parent;
        }
        None
    }

    /// The elements a state on `inner` is on (what `:hover`, `:active`, `:focus-within` match): it, those above it, and
    /// the control of a label among them.
    fn state_chain(&self, inner: Option<ElementId>) -> StateChain {
        let mut chain = StateChain::default();
        let mut e = inner;
        while let Some(x) = e.filter(|&x| self.dom[x].tag != "#document") {
            chain.above.push(x);
            if self.dom[x].tag == "label" {
                if let Some(control) = selector::labelled_control(&self.dom, x) {
                    chain.controls.push(control);
                }
            }
            e = self.dom[x].parent;
        }
        chain
    }

    /// The page's states put on `next`: the elements in one of a state's chains as the page was last built
    /// (`state_chains`) and as they are now, and not in the other (each chain kept for the next change of state or of
    /// the DOM: once the DOM changed, an element taken out has no parents to say what it was under).
    pub(super) fn move_states(&mut self, next: PageState) -> HashSet<ElementId> {
        let mut changed = HashSet::new();
        for (slot, e) in [next.0, next.1, next.2].into_iter().enumerate() {
            let now = self.state_chain(e);
            let was = std::mem::replace(&mut self.state_chains[slot], now);
            let now = &self.state_chains[slot];
            changed.extend(was.elements().filter(|&x| !now.contains(x)));
            changed.extend(now.elements().filter(|&x| !was.contains(x)));
        }
        self.page_state = next;
        changed
    }

    /// Restyles the page for these states (nodes of the page; a text leaf or a generated box stands for its element);
    /// returns how many nodes changed, and adds them to `patched`.
    /// (`drawn`: the elements an inline svg draws that are hovered and pressed, which have no node, over those of the nodes.)
    fn apply_states(&mut self, hovered: Option<NodeId>, active: Option<NodeId>, focused: Option<NodeId>, focus_visible: bool, drawn: [Option<ElementId>; 2], patched: &mut HashSet<NodeId>) -> usize {
        let focus = self.element_of_node(focused);
        let drawn = drawn.map(|e| e.filter(|&e| e < self.dom.nodes.len() && self.in_document(e)));
        let next: PageState =
            (drawn[0].or_else(|| self.element_of_node(hovered)), drawn[1].or_else(|| self.element_of_node(active)), focus, focus.is_some() && focus_visible);
        if next == self.page_state {
            return 0;
        }
        let before = self.page_state;
        // The elements whose state changed: in or out of the pointer's chain, the press's, the focus's.
        let mut changed = self.move_states(next);
        if before.2 != next.2 || before.3 != next.3 {
            changed.extend(before.2);
            changed.extend(next.2);
        }
        // What a rule can reach from them: themselves, and their subtrees (descendant combinators) and their next
        // siblings' (+ and ~) only where a rule names a state in a compound before such a combinator that they match
        // (Cascade::state_reach): the first hover's chain, from html down, reached every element of the page.
        let mut region: HashSet<ElementId> = HashSet::new();
        for &element in &changed {
            region.insert(element);
            let (subtree, siblings) = self.cascade.state_reach(&self.dom, element);
            if subtree {
                region.extend(self.dom.descendants_and_self(element));
            }
            if siblings {
                for sibling in self.dom.next_elements(element) {
                    region.extend(self.dom.descendants_and_self(sibling));
                }
            }
        }
        // The elements some rule naming a state applies to differently now.
        let mut restyled = HashSet::new();
        for &element in &region {
            // (One an inline svg draws: its picture is drawn again.)
            let shown = if self.node_of.contains_key(&element) { Some(element) } else { self.picture_of(element) };
            let Some(shown) = shown.filter(|_| !self.dom[element].is_text()) else { continue };
            if !self.state_rules.contains_key(&element) {
                let rules = self.cascade.state_rules_for(&self.dom, element);
                self.state_rules.insert(element, rules);
            }
            for &rule in &self.state_rules[&element] {
                set_states(before);
                let was = self.cascade.state_rule_matches(rule, &self.dom, element);
                set_states(next);
                if self.cascade.state_rule_matches(rule, &self.dom, element) != was {
                    restyled.insert(shown);
                    break;
                }
            }
        }
        set_states((None, None, None, false));
        if restyled.is_empty() { 0 } else { self.rebuild(restyled, patched) }
    }

    /// An element's visibility drawn as the host gives it (`CompiledPage::animate_visibility`), or as it computes it
    /// (None); returns how many nodes changed.
    fn animate_visibility(&mut self, node: NodeId, drawn: Option<u8>, animation: bool, patched: &mut HashSet<NodeId>) -> usize {
        let Some(element) = self.element_of_node(Some(node)) else { return 0 };
        let decode = |v: u8| (v == crate::node::VISIBLE, v == crate::node::COLLAPSE);
        // What is drawn now, and what the element computes.
        let current = self.computed.get(&element).map(|c| (c.visible, c.collapsed));
        match drawn.map(decode) {
            Some(d) => {
                let base = self.visibility_held.get(&element).map(|h| h.base).or(current).unwrap_or(d);
                if current == Some(d) {
                    if d == base && !animation {
                        self.visibility_held.remove(&element);
                    } else {
                        self.visibility_held.insert(element, HeldVisibility { drawn: d, base, animation });
                    }
                    return 0;
                }
                self.visibility_held.insert(element, HeldVisibility { drawn: d, base, animation });
            }
            None => {
                if self.visibility_held.remove(&element).is_none() {
                    return 0;
                }
            }
        }
        self.visibility_set.insert(element);
        let count = self.rebuild(HashSet::from([element]), patched);
        self.visibility_set.remove(&element);
        count
    }

    /// The declarations the host's animations and transitions give elements now (`CompiledPage::animate_declarations`);
    /// returns how many nodes changed. All built again at once: many move together (a list whose rows fade one after
    /// another, a theme's change).
    fn animate_declarations(&mut self, moments: Vec<super::Moment>, patched: &mut HashSet<NodeId>) -> usize {
        let list_of = |given: Vec<(String, String)>| -> Vec<crate::css_parser::Declaration> {
            given.into_iter().map(|(property, value)| crate::css_parser::Declaration { property, value, important: false }).collect()
        };
        let mut restyled = HashSet::new();
        for moment in moments {
            let Some(element) = self.element_of_node(Some(moment.node)) else { continue };
            // (Its own, or those of the pseudo-element whose box the node is.)
            let key = (element, self.pseudo_of_node(element, moment.node));
            // (Those of what an svg draws, each its own element's.)
            let (parts, own): (Vec<_>, Vec<_>) = moment.transitions.into_iter().partition(|(property, _)| property.starts_with(crate::motion::PART));
            if self.move_in_svg(element, parts) {
                restyled.insert(element);
            }
            let (list, over) = (list_of(moment.animations), list_of(own));
            let old = self.animated.get(&key);
            let same = |old: Option<&Vec<crate::css_parser::Declaration>>, new: &Vec<crate::css_parser::Declaration>| old.map_or(new.is_empty(), |old| old == new);
            if same(old, &list) && same(self.moving_over.get(&key), &over) {
                continue;
            }
            // A custom property's value may be read by its other keyframes: these are compiled again with it.
            let custom = old.into_iter().flatten().chain(&list).any(|d| d.property.starts_with("--"));
            for (map, list) in [(&mut self.animated, list), (&mut self.moving_over, over)] {
                if list.is_empty() {
                    map.remove(&key);
                } else {
                    map.insert(key, list);
                }
            }
            if custom {
                self.moment.remove(&element);
            } else if !restyled.contains(&element) {
                self.moment.insert(element);
            }
            restyled.insert(element);
        }
        if restyled.is_empty() {
            return 0;
        }
        self.momentary = true;
        let count = self.rebuild(restyled, patched);
        (self.moment, self.momentary) = (HashSet::new(), false);
        count
    }

    /// The page for a viewport of this size: the rules whose media condition now answers otherwise, and the lengths in
    /// viewport units, restyled; returns how many nodes changed.
    fn resize(&mut self, width: f64, height: f64, patched: &mut HashSet<NodeId>) -> usize {
        if width <= 0.0 || height <= 0.0 || (width, height) == (self.viewport_width, self.viewport_height) {
            return 0;
        }
        let before = self.cascade.media();
        let after = Media { width, height, ..before };
        let flipped = self.cascade.flipped(before, after);
        (self.viewport_width, self.viewport_height) = (width, height);
        self.cascade.set_media(after);
        // What a flipped condition may apply to, and what is sized in viewport units.
        let mut restyled: HashSet<ElementId> = self.viewport_elements.clone();
        if !flipped.is_empty() {
            let elements: Vec<ElementId> = self.node_of.keys().collect();
            for element in elements {
                if !self.conditions_of.contains_key(&element) {
                    let lists = self.cascade.conditions_for(&self.dom, element);
                    self.conditions_of.insert(element, lists);
                }
                if self.conditions_of[&element].iter().any(|list| list.iter().any(|c| flipped.contains(c))) {
                    restyled.insert(element);
                }
            }
        }
        if restyled.is_empty() { 0 } else { self.rebuild(restyled, patched) }
    }

    /// The page for a screen of another density (`device::set_pixel_ratio`: the window went to another one): all of it
    /// styled again, its rules' `resolution` and its images' srcsets and `image-set()`s answered for this one; returns
    /// how many nodes changed.
    fn set_pixel_ratio(&mut self, ratio: f64, patched: &mut HashSet<NodeId>) -> usize {
        // (Whatever its rules ask: any line is of the screen's pixels, `line_width`, a field's width, a list's marker.)
        if !self.cascade.set_ratio(ratio) {
            return 0;
        }
        let _measured = crate::device::Measured::at(ratio);
        let all: HashSet<ElementId> = self.node_of.keys().collect();
        if all.is_empty() { 0 } else { self.rebuild(all, patched) }
    }

    /// The page for a user who asked for less motion, or no longer does (`prefers-reduced-motion`): all of it styled
    /// again when a rule asked; returns how many nodes changed.
    fn set_less_motion(&mut self, less: bool, patched: &mut HashSet<NodeId>) -> usize {
        if !self.cascade.set_less_motion(less) {
            return 0;
        }
        let all: HashSet<ElementId> = self.node_of.keys().collect();
        if all.is_empty() { 0 } else { self.rebuild(all, patched) }
    }

    /// The page for another colour scheme (`prefers-color-scheme`): the rules whose media condition now answers otherwise,
    /// restyled; returns how many nodes changed.
    fn set_dark(&mut self, dark: bool, patched: &mut HashSet<NodeId>) -> usize {
        let before = self.cascade.media();
        self.options.color_scheme_dark = Some(dark);
        if before.dark == dark {
            return 0;
        }
        let after = Media { dark, ..before };
        let flipped = self.cascade.flipped(before, after);
        self.cascade.set_media(after);
        let mut root_restyled = false;
        // The elements that follow the preference by themselves (`follow_scheme`), whatever their rules' conditions.
        let scheme: Vec<ElementId> = self.scheme_elements.iter().copied().filter(|e| self.node_of.contains_key(e)).collect();
        if !flipped.is_empty() || !scheme.is_empty() {
            let mut restyled: HashSet<ElementId> = HashSet::new();
            if let Some(root) = self.root_element
                && scheme.contains(&root)
            {
                root_restyled = true;
            }
            restyled.extend(scheme);
            let elements: Vec<ElementId> = if flipped.is_empty() { Vec::new() } else { self.node_of.keys().collect() };
            for element in elements {
                if !self.conditions_of.contains_key(&element) {
                    let lists = self.cascade.conditions_for(&self.dom, element);
                    self.conditions_of.insert(element, lists);
                }
                if self.conditions_of[&element].iter().any(|list| list.iter().any(|c| flipped.contains(c))) {
                    if self.root_element == Some(element) {
                        root_restyled = true;
                    }
                    restyled.insert(element);
                }
            }
            if !restyled.is_empty() {
                let count = self.rebuild(restyled, patched);
                if !root_restyled && let Some(custom) = self.root_element.and_then(|e| self.computed.get(&e)).map(|c| c.custom.clone()) {
                    self.apply_window_border_tokens(&custom);
                }
                return count;
            }
        }
        if !root_restyled && let Some(custom) = self.root_element.and_then(|e| self.computed.get(&e)).map(|c| c.custom.clone()) {
            self.apply_window_border_tokens(&custom);
        }
        0
    }

    /// The window widths from `from` to `to` where a media condition answers otherwise than one pixel narrower.
    fn media_breaks(&mut self, height: f64, from: f64, to: f64) -> Vec<f64> {
        let mut breaks = Vec::new();
        if !self.cascade.has_conditions() {
            return breaks;
        }
        let base = self.cascade.media();
        let mut previous = Media { width: from, height, ..base };
        let mut width = from + 1.0;
        while width <= to {
            let next = Media { width, height, ..base };
            if !self.cascade.flipped(previous, next).is_empty() {
                breaks.push(width);
            }
            previous = next;
            width += 1.0;
        }
        breaks
    }

    /// Elements in document order (an ancestor before what is under it, siblings in their order): each element's place
    /// found from its ancestors, its index among its parent's children at every level from the top. Each parent's
    /// children are indexed once for all the elements under it: a long list of siblings scanned again for every element
    /// under it (VS Code's) took a fifth of VS Code's start. (A map of the whole document, made at the first change,
    /// walked every element of a big page and brought it all back in memory: only the parents met are indexed.)
    pub(super) fn document_order(&self, elements: &HashSet<ElementId>) -> Vec<ElementId> {
        // Many elements (a resize restyles a whole page): their order from one walk of the document, rather than from each
        // one's path from the top, which costs its depth (100,000 nested divs, 512 deep: 6 s of a resize, audit of
        // 2026-11-25 D4); into the elements that hold some alone, what comes to a page not costing what is there (the
        // comments of a video). A few (a hover): their paths. One the walk does not meet (not in the document) is
        // ordered by the paths, as before.
        if elements.len() > 64 {
            let mut hold: HashSet<ElementId> = HashSet::with_capacity(elements.len());
            for &e in elements {
                let mut at = self.dom[e].parent;
                #[cfg(test)]
                tests::order_step();
                while let Some(p) = at.filter(|&p| hold.insert(p)) {
                    #[cfg(test)]
                    tests::order_step();
                    at = self.dom[p].parent;
                }
            }
            let mut order = Vec::with_capacity(elements.len());
            let mut stack = vec![crate::html::DOCUMENT];
            while let Some(e) = stack.pop() {
                #[cfg(test)]
                tests::order_step();
                if elements.contains(&e) {
                    order.push(e);
                }
                if hold.contains(&e) {
                    stack.extend(self.dom[e].children.iter().rev());
                }
            }
            if order.len() == elements.len() {
                return order;
            }
        }
        // Two of them are ordered where their paths part: only there is a child's place among its siblings looked for (one
        // element's change went to all the siblings of each of its ancestors: a hover in a list of 10,000).
        if elements.len() < 2 {
            return elements.iter().copied().collect();
        }
        let mut taken: crate::fast::HashMap<ElementId, Vec<ElementId>> = Default::default();
        for &element in elements {
            let mut e = element;
            while let Some(parent) = self.dom[e].parent {
                #[cfg(test)]
                tests::order_step();
                let children = taken.entry(parent).or_default();
                // (Its way up is known from there.)
                if children.contains(&e) {
                    break;
                }
                children.push(e);
                e = parent;
            }
        }
        let mut place: crate::fast::HashMap<ElementId, usize> = Default::default();
        for (&parent, children) in taken.iter().filter(|(_, children)| children.len() > 1) {
            let mut left = children.len();
            for (i, c) in self.dom[parent].children.iter().enumerate() {
                #[cfg(test)]
                tests::order_step();
                if children.contains(c) && !place.contains_key(c) {
                    place.insert(*c, i);
                    left -= 1;
                    if left == 0 {
                        break;
                    }
                }
            }
        }
        let mut keyed: Vec<(Vec<usize>, ElementId)> = Vec::with_capacity(elements.len());
        for &element in elements {
            let mut path = Vec::new();
            let mut e = element;
            while let Some(parent) = self.dom[e].parent {
                path.push(place.get(&e).copied().unwrap_or(0));
                e = parent;
            }
            path.reverse();
            keyed.push((path, element));
        }
        keyed.sort();
        keyed.into_iter().map(|(_, e)| e).collect()
    }

    /// A legend that stops generating a box can promote a later sibling.
    /// Both can change anonymous parents, so neither the row nor the body
    /// may contain stand-ins for the nodes that move between them.
    pub(super) fn include_legend_groups(&self, restyled: &mut HashSet<ElementId>) {
        let groups: HashSet<_> = restyled.iter().copied()
            .filter(|&e| self.dom[e].tag == "legend")
            .filter_map(|e| self.dom[e].parent)
            .filter(|&p| self.dom[p].tag == "fieldset")
            .collect();
        if groups.is_empty() {
            return;
        }
        let mut pending: Vec<_> = groups.into_iter().collect();
        let mut seen = HashSet::new();
        while let Some(element) = pending.pop() {
            if seen.insert(element) {
                restyled.insert(element);
                pending.extend(self.dom.elements(element));
            }
        }
    }

    /// Each element built again in the current state and viewport (`rebuild_once`); then, in quirks mode, the tables
    /// when that changed the body's colour: they take it whatever is between (`quirks::BODY_COLOR`).
    pub(super) fn rebuild(&mut self, restyled: HashSet<ElementId>, patched: &mut HashSet<NodeId>) -> usize {
        let count = self.rebuild_once(restyled, patched);
        if !std::mem::take(&mut self.body_recoloured) {
            return count;
        }
        let tables = self.node_of.keys().filter(|&e| self.dom[e].tag == "table").collect();
        count + self.rebuild_once(tables, patched)
    }

    /// Each element built again in the current state and viewport, from the outermost, its node patched with what changed.
    fn rebuild_once(&mut self, mut restyled: HashSet<ElementId>, patched: &mut HashSet<NodeId>) -> usize {
        self.include_legend_groups(&mut restyled);
        let owners: Vec<ElementId> = restyled.iter().filter_map(|e| self.line_owner(self.node_of.get(e)?)).collect();
        restyled.extend(owners);
        let owners: Vec<ElementId> = restyled.iter().filter_map(|&e| self.beside_owner(e)).collect();
        restyled.extend(owners);
        self.beside.clear();
        set_states(self.page_state);
        let ordered = self.document_order(&restyled);
        let _late = crate::site::LatePictures::during(true);
        let units_restyled = self.container_units.is_subset(&restyled);
        self.pass = Some(RestylePass { restyled, units_restyled, ..Default::default() });
        self.start_math_pass(!self.restructures);
        super::apply::start_substitutions();
        // The nodes built for the pass go after the page's, and are dropped once it is patched.
        let arena = self.tree.nodes.len();
        let mut count = 0;
        // Restructuring, every element built before any is patched (a parent may have to be built again).
        let mut tops: Vec<(ElementId, NodeId)> = Vec::new();
        for element in ordered {
            if self.pass.as_ref().unwrap().visited.contains(&element) || !self.node_of.contains_key(&element) {
                continue;
            }
            let Some(fresh) = self.build_top(element) else { continue };
            if self.restructures {
                tops.push((element, fresh));
            } else {
                let old = self.node_of.of(element);
                count += self.patch(old, fresh, patched);
            }
        }
        if self.restructures {
            self.parents_built_again(&mut tops);
            for (element, fresh) in tops {
                let old = self.node_of.of(element);
                count += self.patch(old, fresh, patched);
            }
        }
        count += self.take_viewport_again(patched);
        let pass = self.pass.take().unwrap();
        let adopted = !pass.inserted.is_empty();
        if adopted || !pass.removed.is_empty() {
            count += self.rebased(&pass);
            self.live_nodes = None;
        }
        set_states((None, None, None, false));
        self.trim();
        // The pass's nodes: none adopted, all dropped; otherwise kept (unused ones with them) until a DOM change compacts
        // the tree (`structure.rs`).
        if !adopted {
            self.tree.nodes.truncate(arena);
        }
        self.settle_math_budget(true);
        count
    }

    /// An element built again where it is (its parent's values as they are now); None outside the compiled page.
    fn build_top(&mut self, element: ElementId) -> Option<NodeId> {
        let is_root = Some(element) == self.root_element;
        let parent = if is_root {
            self.root_parent.clone()
        } else if let Some(p) = self.dom[element].parent.and_then(|p| self.computed.get(&p)) {
            // As a parent, an element faded as a whole (group opacity) gives what is under it its values at opacity 1, as
            // the build compiles it (the C# TryComputedOf).
            let mut p = Computed::clone(p);
            let animates = p.motion.as_ref().and_then(|m| m.animations.as_ref()).is_some_and(|l| self.animates_opacity(l));
            if p.opacity < 1.0 || animates {
                p.opacity = 1.0;
            }
            p
        } else {
            return None;
        };
        let hidden = self.hidden_elements.contains(&element);
        if let Some(pass) = self.pass.as_mut() {
            pass.first_line = FirstLine::No;
        }
        self.said = self.node_of.get(&element).map_or(super::Said::Nothing, super::Said::Before);
        Some(self.build_alone(element, &parent, is_root, hidden))
    }

    /// The first <summary> of a <details> is now another thing to it: what else the <details> holds goes in a block of its
    /// own, or out of it (`details_content`), so all of that is built again with the <details>.
    pub(super) fn restyle_beside_summary(&mut self, element: ElementId) {
        if self.dom[element].tag == "summary"
            && let Some(details) = self.dom[element].parent.filter(|&parent| self.dom[parent].tag == "details")
            && !self.in_details_content(element)
        {
            let held: Vec<ElementId> = self.dom.descendants_and_self(details).into_iter().filter(|&e| !self.dom[e].is_text()).collect();
            self.pass.as_mut().unwrap().restyled.extend(held);
        }
    }

    /// The elements built whose box is now another thing to their parent's (`outer_kind`): the parent built again with
    /// them (its boxes then other: the spaces kept between list items now inline-block, an anonymous block around a run
    /// of inline boxes), outermost first, until none is; those it builds again are in it, those under what it keeps as
    /// it is are patched as they were built. The C# ParentsBuiltAgain.
    fn parents_built_again(&mut self, tops: &mut Vec<(ElementId, NodeId)>) {
        for _ in 0..16 {
            let mut parents: Vec<ElementId> = Vec::new();
            let mut held: Vec<ElementId> = Vec::new();
            for &(element, fresh) in tops.iter() {
                if Some(element) != self.root_element
                    && self.tree[fresh].name.as_deref() != Some(KEPT_NAME)
                    && (self.kind_in(self.node_of.of(element), self.node_of.of(element)) != self.kind_in(fresh, self.node_of.of(element)) || self.beside.contains_key(&fresh))
                    && let Some(p) = self.dom[element].parent
                    && let Some(parent) = self.with_node(p)
                {
                    if self.dom[element].tag == "summary" {
                        held.push(element);
                    }
                    if !parents.contains(&parent) {
                        parents.push(parent);
                    }
                }
            }
            if parents.is_empty() {
                return;
            }
            for element in held {
                self.restyle_beside_summary(element);
            }
            let ordered = self.document_order(&parents.iter().copied().collect());
            for parent in ordered {
                let pass = self.pass.as_mut().unwrap();
                pass.restyled.insert(parent);
                if pass.visited.contains(&parent) {
                    continue;
                }
                let Some(fresh) = self.build_top(parent) else { continue };
                let pass = self.pass.as_ref().unwrap();
                let rebuilt: HashSet<ElementId> = self.tree.descendants_and_self(fresh).iter().filter_map(|n| pass.fresh.get(n).copied()).collect();
                tops.retain(|t| !rebuilt.contains(&t.0));
                tops.push((parent, fresh));
            }
            // In document order again (a stable sort: an element's place, `document_order`).
            let rank: HashMap<ElementId, usize> =
                self.document_order(&tops.iter().map(|t| t.0).collect()).into_iter().enumerate().map(|(i, e)| (e, i)).collect();
            tops.sort_by_key(|t| rank[&t.0]);
        }
    }

    /// The boxes a change added and took out (`rearrange`): what is taken out is no element's node any more, what is
    /// added is its elements' nodes (as a DOM change's, `rebuild_reconciling`). How many nodes were added. The C#
    /// Rebased.
    fn rebased(&mut self, pass: &RestylePass) -> usize {
        let mut adopted: HashSet<ElementId> = HashSet::new();
        let mut owners: Vec<(NodeId, ElementId)> = Vec::new();
        let mut added = 0;
        for &root in &pass.inserted {
            for n in self.tree.descendants_and_self(root) {
                added += 1;
                if let Some(&e) = pass.fresh.get(&n) {
                    adopted.insert(e);
                    owners.push((n, e));
                }
            }
        }
        for &root in &pass.removed {
            for n in self.tree.descendants_and_self(root) {
                // An element whose node moves (a button's content now in its content box) keeps what it was built with.
                if let Some(e) = self.element_of.remove(&n)
                    && !adopted.contains(&e)
                    && self.node_of.get(&e) == Some(n)
                {
                    self.let_go(e);
                }
                self.moved_to_viewport.remove(&n);
                self.viewport_inputs.remove(&n);
            }
        }
        for (n, e) in owners {
            self.node_of.insert(e, n);
            self.element_of.insert(n, e);
        }
        self.restructured += 1;
        added
    }

    /// An element whose node a change took out: nothing it was built with is kept, as a change of what has no node is not
    /// followed (`CompileOptions::sparse_hidden`): its rules are matched again once it is built.
    pub(super) fn let_go(&mut self, e: ElementId) {
        self.node_of.remove(&e);
        self.computed.remove(&e);
        self.own_fonts.remove(&e);
        self.hidden_elements.remove(&e);
        self.viewport_elements.remove(&e);
        self.forget_moments(e);
        self.visibility_held.remove(&e);
        self.state_rules.remove(&e);
        self.conditions_of.remove(&e);
        self.has_asked.remove(&e);
        self.has_answers.remove(&e);
        self.pseudo_of.remove(&e);
        self.beside_of.remove(&e);
        self.holders.remove(&e);
        self.cascade.forget(e);
    }

    /// A field's box whose children a change rearranged: hidden, a field has no text (its value kept); shown again, the
    /// fresh text leaf is its, showing its value in the look it has now; compiled hidden and shown, the box is the fresh
    /// field (with its leaf, adopted). The C# FieldRearranged.
    fn field_rearranged(&mut self, old: NodeId, fresh: NodeId) {
        if self.tree[old].field.is_none() {
            self.tree[old].field = self.tree[fresh].field.clone();
            return;
        }
        let Some((leaf, compiled)) = self.tree[fresh].field.as_deref().and_then(|f| f.leaf.map(|l| (l, f.shown()))) else { return };
        if self.tree[leaf].parent != Some(old) {
            return;
        }
        let field = self.tree[old].field.as_deref_mut().unwrap();
        field.leaf = Some(leaf);
        // What it shows, where it is not what the page compiled shows (whose text is shaped as compiled:
        // bs5-cheatsheet-rtl's Arabic placeholder).
        let (shown, rgba) = (field.shown(), if field.shows_placeholder() { field.placeholder_rgba } else { field.value_rgba });
        if shown != compiled {
            self.tree[leaf].text = Some(shown);
            self.tree[leaf].text_style.rgba = rgba;
        }
    }

    /// A node's children as the fresh node's: those paired kept (patched already), the fresh ones new adopted, the old
    /// ones gone taken out (`rebased` at the end of the change). False, nothing done, when it cannot be done in place: a
    /// fresh box new holds a stand-in (an element kept as it is whose node is elsewhere), or an old one gone holds a node
    /// a stand-in keeps. The C# Rearrange.
    fn rearrange(&mut self, old: NodeId, was: &[NodeId], now: &[NodeId], pairs: &[(usize, usize)], paired: &[bool]) -> bool {
        let mut old_of: Vec<Option<usize>> = vec![None; now.len()];
        for &(o, f) in pairs {
            old_of[f] = Some(o);
        }
        let pass = self.pass.as_mut().unwrap();
        if !pass.stand_ins.is_empty() {
            for (f, &n) in now.iter().enumerate() {
                if old_of[f].is_none() && self.tree.descendants_and_self(n).iter().any(|d| pass.stand_ins.contains_key(d)) {
                    return false;
                }
            }
            let kept = pass.kept.get_or_insert_with(|| pass.stand_ins.values().copied().collect());
            for (o, &n) in was.iter().enumerate() {
                if !paired[o] && self.tree.descendants_and_self(n).iter().any(|d| kept.contains(d)) {
                    return false;
                }
            }
        }
        let children: Vec<NodeId> = (0..now.len()).map(|f| old_of[f].map_or(now[f], |o| was[o])).collect();
        for f in 0..now.len() {
            if old_of[f].is_none() {
                pass.inserted.push(now[f]);
            }
        }
        for (o, &n) in was.iter().enumerate() {
            if !paired[o] {
                pass.removed.push(n);
                self.tree[n].parent = None;
            }
        }
        for &c in &children {
            self.tree[c].parent = Some(old);
        }
        self.tree[old].children = children;
        self.reparented.push(old);
        true
    }

    /// Keeps between changes only what a change reads: the computed values of the elements with elements under them, and
    /// of those with transitions (or whose `::before` or `::after` has), which start from them (`values_changed`, `compute_visibility`); the pseudo-elements'
    /// declarations are read only while their element is built.
    pub(super) fn trim(&mut self) {
        self.pseudo_of.clear();
        // (Of those the change computed: the others were looked at by the change that did.)
        for e in self.computed.take_given() {
            if self.dom[e].children.iter().any(|&c| !self.dom[c].is_text()) || self.keeps_values(e) {
                continue;
            }
            // (Its parent's are kept: it has a child that is an element.)
            let Some(c) = self.computed.remove(&e) else { continue };
            self.taken.keep(e, c.takes);
            if super::light::apart(&c) {
                self.pictures_apart.insert(e);
            } else {
                self.pictures_apart.remove(&e);
            }
            // (Of one that moves and holds no text, no box says its text's colour.)
            if (c.color_moves.is_some() || c.motion.as_ref().is_some_and(|m| m.transition_durations.is_some())) && self.dom[e].children.is_empty() {
                self.untold_colours.insert(e, c.color);
            }
            let parent = self.dom[e].parent.and_then(|p| self.computed.get(&p));
            if parent.is_some_and(|p| p.font_family == c.font_family && p.lang == c.lang) {
                self.own_fonts.remove(&e);
            } else {
                self.own_fonts.insert(e, (c.font_family.clone(), c.lang.clone()));
            }
        }
    }

    /// Gives `old`, and what is under it, what `fresh` has that differs; returns how many nodes changed. A tree at a
    /// time from a work list, not by recursion: a node's own work (`patch_one`) needs none of its children's, which are
    /// patched after it in their order, so that a page nested deep keeps one frame (520 nested `<div>`s restyled by a
    /// width overflowed a thread of 1 MiB; the C# host recurses on its thread of 256 MiB, in the same order of results).
    fn patch(&mut self, old: NodeId, fresh: NodeId, patched: &mut HashSet<NodeId>) -> usize {
        let mut work = vec![(old, fresh)];
        let mut count = 0;
        while let Some((old, fresh)) = work.pop() {
            let at = work.len();
            count += self.patch_one(old, fresh, patched, &mut work);
            // Its children in their order: the first one taken next.
            work[at..].reverse();
        }
        count
    }

    /// One node of `patch`: its own values, its children paired (each pair left on `work`), added, taken out or withdrawn.
    fn patch_one(&mut self, old: NodeId, fresh: NodeId, patched: &mut HashSet<NodeId>, work: &mut Vec<(NodeId, NodeId)>) -> usize {
        if self.tree[fresh].name.as_deref() == Some(KEPT_NAME) {
            return 0;
        }
        if self.tree[old].text.is_some() != self.tree[fresh].text.is_some() {
            self.unapplied += 1;
            return 0;
        }
        let mut count = 0;
        let mut style = *self.tree[fresh].style;
        // The html element's and the body's writing mode and direction are the window's too, and the html element uses the
        // body's: changed, the page is compiled again.
        if let Some((.., flow)) = self.viewport_inputs.get(&old) {
            if (style.writing_mode, style.text_direction) != *flow {
                self.unapplied += 1;
            }
            let used = &self.tree[old].style;
            (style.writing_mode, style.text_direction) = (used.writing_mode, used.text_direction);
        }
        // (A page whose nodes stay, a bundle's, keeps the viewport it was compiled with.)
        if self.restructures
            && let Some((overflow, rgba, ..)) = self.viewport_inputs.get_mut(&old)
            && let Some(pass) = self.pass.as_mut()
        {
            pass.viewport_overflow |= *overflow != style.overflow;
            pass.canvas_colour |= *rgba != style.rgba;
            (*overflow, *rgba) = (style.overflow, style.rgba);
        }
        // The root's overflow and the canvas's background stay the viewport's.
        if let Some(&(overflow, canvas)) = self.moved_to_viewport.get(&old) {
            if overflow {
                style.overflow = self.tree[old].style.overflow;
            }
            if canvas {
                style.rgba = self.tree[old].style.rgba;
            }
        }
        let mut fields = 0u32;
        let mut changed = false;
        // Its animations changed alone: reported, not counted (the C#'s Patched).
        let mut animated = false;
        if self.tree[old].text.is_some() {
            // A field's own text is its value as typed (or its placeholder): kept, in the look the field's text has now
            // (its font, its value's colour or its placeholder's, whichever it shows). The C# Patch.
            let mut look = self.tree[fresh].text_style.clone();
            let mut text = self.tree[fresh].text.clone();
            if let Some(field) = self.tree[old].parent.and_then(|p| self.tree[p].field.as_deref()) {
                if self.tree[old].text != text
                    && let Some(now) = self.tree[fresh].parent.and_then(|p| self.tree[p].field.as_deref())
                {
                    look.rgba = if field.shows_placeholder() { now.placeholder_rgba } else { now.value_rgba };
                }
                text = self.tree[old].text.clone();
            }
            if self.tree[old].text != text
                || self.tree[old].text_style != look
                || self.tree[old].line_height_fixed != self.tree[fresh].line_height_fixed
                || self.tree[old].selectable != self.tree[fresh].selectable
                || self.tree[old].no_pointer != self.tree[fresh].no_pointer
                || self.tree[old].page_look != self.tree[fresh].page_look
                || self.tree[old].visibility != self.tree[fresh].visibility
                || self.tree[old].cursor != self.tree[fresh].cursor
            {
                self.tree[old].text = text;
                // Its element's visibility as drawn (its colour faded with it).
                self.tree[old].visibility = self.tree[fresh].visibility;
                self.tree[old].line_height_fixed = self.tree[fresh].line_height_fixed;
                // Whether it is selectable, and hit (pointer-events, visibility: a text leaf shown again by a width).
                (self.tree[old].selectable, self.tree[old].no_pointer) = (self.tree[fresh].selectable, self.tree[fresh].no_pointer);
                // Its element's cursor, which the leaf carries (`build.rs`): the pointer over a text finds the leaf
                // first, so a `:hover { cursor: pointer }` the leaf did not take showed the old one over its text (in
                // Blink a text's style is its element's, cursor included).
                self.tree[old].cursor = self.tree[fresh].cursor.clone();
                self.tree[old].page_look = self.tree[fresh].page_look;
                self.tree[old].text_style = look;
                changed = true;
            }
        } else {
            // What a box has only while it is shown (a hidden one has none: its link's address, its place in the tab order,
            // its control, its gauge, a select's options, its outer shadows, a line break; its natural size below), and its
            // cursor and whether its text is selectable: a box one width hides and another shows takes them (a navbar's
            // links compiled collapsed had no address once shown), a state changing its cursor or its shadows too. The C#
            // Patch.
            let (o, f) = (&self.tree[old], &self.tree[fresh]);
            if o.tab_index != f.tab_index
                || o.href != f.href
                || o.control != f.control
                || o.page_look != f.page_look
                || o.control_accent != f.control_accent
                || o.control_dark != f.control_dark
                || o.mixed != f.mixed
                || o.line_break != f.line_break
                || o.selectable != f.selectable
                || o.gauge != f.gauge
                || o.cursor != f.cursor
                || o.options != f.options
                || o.shadows != f.shadows
            {
                let (tab, href, control, line_break, selectable) = (f.tab_index, f.href.clone(), f.control, f.line_break, f.selectable);
                let (gauge, cursor, shadows) = (f.gauge.clone(), f.cursor.clone(), f.shadows.clone());
                let toggle = (f.page_look, f.control_accent, f.control_dark, f.mixed);
                // A select's options, its choice kept while they are the same.
                let options = (o.options != f.options).then(|| (f.options.clone(), f.selected_index));
                let o = &mut self.tree[old];
                (o.tab_index, o.href, o.control, o.line_break, o.selectable) = (tab, href, control, line_break, selectable);
                (o.gauge, o.cursor, o.shadows) = (gauge, cursor, shadows);
                (o.page_look, o.control_accent, o.control_dark, o.mixed) = toggle;
                if let Some((options, selected)) = options {
                    (o.options, o.selected_index) = (options, selected);
                }
                changed = true;
            }
            // A field's colours (its value's, its placeholder's, its caret's, with the focus): what typing shows next.
            if let (Some(o), Some(f)) = (self.tree[old].field.as_deref(), self.tree[fresh].field.as_deref())
                && (o.value_rgba != f.value_rgba || o.placeholder_rgba != f.placeholder_rgba || o.caret_rgba != f.caret_rgba || o.focus != f.focus)
            {
                let (value, placeholder, caret, focus) = (f.value_rgba, f.placeholder_rgba, f.caret_rgba, f.focus.clone());
                let o = self.tree[old].field.as_deref_mut().unwrap();
                (o.value_rgba, o.placeholder_rgba, o.caret_rgba, o.focus) = (value, placeholder, caret, focus);
                changed = true;
            }
            let (o, f) = (&self.tree[old], &self.tree[fresh]);
            if o.outline != f.outline || o.border_sides != f.border_sides || o.border_image != f.border_image || o.fixed != f.fixed || o.z_index != f.z_index || (o.no_pointer, o.buried) != (f.no_pointer, f.buried) || o.page_look != f.page_look || o.app_region != f.app_region {
                let buried = f.buried;
                let (outline, sides, picture, fixed, z, no_pointer, page_look, app_region) = (f.outline.clone(), f.border_sides.clone(), f.border_image.clone(), f.fixed, f.z_index, f.no_pointer, f.page_look, f.app_region);
                let o = &mut self.tree[old];
                (o.outline, o.border_sides, o.border_image, o.fixed, o.z_index, o.no_pointer, o.page_look, o.app_region) = (outline, sides, picture, fixed, z, no_pointer, page_look, app_region);
                o.buried = buried;
                changed = true;
            }
            let (o, f) = (&self.tree[old], &self.tree[fresh]);
            // The canvas's images stay where the viewport put them (the root element's).
            let background = if self.moved_to_viewport.get(&old).is_some_and(|m| m.1) { &o.background } else { &f.background };
            if o.image != f.image || o.background != *background || o.radii_percent != f.radii_percent || o.radii_y_percent != f.radii_y_percent || o.radii_math != f.radii_math || o.mask != f.mask {
                let (image, background, radii, radii_y, math, mask) = (f.image.clone(), background.clone(), f.radii_percent.clone(), f.radii_y_percent.clone(), f.radii_math.clone(), f.mask.clone());
                let o = &mut self.tree[old];
                (o.image, o.background, o.radii_percent, o.radii_y_percent, o.radii_math, o.mask) = (image, background, radii, radii_y, math, mask);
                changed = true;
            }
            if self.tree[old].strut != self.tree[fresh].strut {
                self.tree[old].strut = self.tree[fresh].strut.clone();
                fields |= FIELD_CONTENT;
            }
            // Its columns (document ABI 44): patched with the display, which a host sends them with (LF_UI_EXTRA_MULTICOL).
            if self.tree[old].multicol != self.tree[fresh].multicol {
                self.tree[old].multicol = self.tree[fresh].multicol.clone();
                fields |= FIELD_DISPLAY;
            }
            // The shape of a float, sent with the display too (document ABI 52).
            if self.tree[old].shape != self.tree[fresh].shape {
                self.tree[old].shape = self.tree[fresh].shape.clone();
                fields |= FIELD_DISPLAY;
            }
            // A replaced element's natural size (a srcset candidate chosen again at another width, at its density; the C#
            // host's 84973f1a).
            if self.tree[old].natural != self.tree[fresh].natural {
                self.tree[old].natural = self.tree[fresh].natural.clone();
                fields |= FIELD_CONTENT;
            }
            // Its group opacity (a state fading it; the host moves it over its opacity transition).
            if self.tree[old].group_opacity != self.tree[fresh].group_opacity {
                self.tree[old].group_opacity = self.tree[fresh].group_opacity;
                changed = true;
            }
            // Its filter (a state changing it: img:hover { filter: none }), at once (filter transitions are not run).
            if self.tree[old].text_overflow != self.tree[fresh].text_overflow {
                self.tree[old].text_overflow = self.tree[fresh].text_overflow;
                changed = true;
            }
            // (Written only where it says something else: what a node says rarely is made for it at the first write.)
            if self.tree[old].transitions != self.tree[fresh].transitions {
                self.tree[old].transitions = self.tree[fresh].transitions;
            }
            if self.tree[old].fit != self.tree[fresh].fit {
                self.tree[old].fit = self.tree[fresh].fit.clone();
            }
            if self.tree[old].gap_rules != self.tree[fresh].gap_rules {
                self.tree[old].gap_rules = self.tree[fresh].gap_rules.clone();
                changed = true;
            }
            let (o, f) = (&self.tree[old], &self.tree[fresh]);
            if o.filter != f.filter || o.background_clip != f.background_clip || o.clip_path != f.clip_path || o.border_shape != f.border_shape || o.backdrop != f.backdrop || o.blend != f.blend {
                let (filter, clip, clip_path, backdrop, blend) = (f.filter.clone(), f.background_clip, f.clip_path.clone(), f.backdrop.clone(), f.blend);
                let border_shape = f.border_shape.clone();
                let o = &mut self.tree[old];
                (o.filter, o.background_clip, o.clip_path, o.backdrop, o.blend) = (filter, clip, clip_path, backdrop, blend);
                o.border_shape = border_shape;
                changed = true;
            }
            // Its own bars (a state colouring or hiding them: `.list:hover { scrollbar-color: ... }`), drawn at once.
            if self.tree[old].scrollbar != self.tree[fresh].scrollbar {
                self.tree[old].scrollbar = self.tree[fresh].scrollbar.clone();
                changed = true;
            }
            // A state giving it animations or taking them away (CSS Animations 1 §3): the host starts the new ones, carries
            // on those still listed and cancels the others; nothing to restyle, but the node is reported (its state's delta
            // carries its animations).
            let fresh_animations = self.tree[fresh].motion.as_ref().map(|m| (m.animations.clone(), m.animated_opacity));
            let old_animations = self.tree[old].motion.as_ref().map(|m| (m.animations.clone(), m.animated_opacity));
            let list = |m: &Option<(Option<Vec<crate::motion::Animation>>, Option<f64>)>| m.as_ref().and_then(|m| m.0.clone());
            if !crate::motion::same_animations(list(&old_animations).as_deref(), list(&fresh_animations).as_deref()) {
                let (animations, opacity) = fresh_animations.unwrap_or((None, None));
                let motion = self.tree[old].motion.get_or_insert_with(Default::default);
                (motion.animations, motion.animated_opacity) = (animations, opacity);
                if **motion == crate::node::NodeMotion::default() {
                    self.tree[old].motion = None;
                }
                animated = true;
            }
            // The after-change style's transitions are the ones that run (CSS Transitions 1 §3).
            let mut transitions = self.tree[fresh].motion.as_ref().and_then(|m| m.transitions.clone());
            if let Some(fresh) = &mut transitions {
                crate::motion::TransitionSpec::just_following(self.tree[old].motion.as_ref().and_then(|m| m.transitions.as_deref()), fresh);
            }
            if self.tree[old].motion.as_ref().and_then(|m| m.transitions.as_ref()) != transitions.as_ref() {
                let motion = self.tree[old].motion.get_or_insert_with(Default::default);
                motion.transitions = transitions;
                if **motion == crate::node::NodeMotion::default() {
                    self.tree[old].motion = None;
                }
            }
            // Its transformation's functions (a state turning it: a chevron's :hover), what a transition of it
            // interpolates: patched with its matrix, and alone where they differ while the matrix does not (rotate(0)
            // to rotate(360deg)).
            // Its visibility as drawn and as computed (a transition of it runs while they differ).
            if self.tree[old].visibility != self.tree[fresh].visibility {
                self.tree[old].visibility = self.tree[fresh].visibility;
                changed = true;
            }
            if self.tree[old].transform_source != self.tree[fresh].transform_source {
                self.tree[old].transform_source = self.tree[fresh].transform_source.clone();
                changed = true;
            }
            if self.tree[old].snap != self.tree[fresh].snap {
                self.tree[old].snap = self.tree[fresh].snap.clone();
                changed = true;
            }
            if self.tree[old].depth != self.tree[fresh].depth {
                self.tree[old].depth = self.tree[fresh].depth.clone();
                changed = true;
            }
            let (o, f) = (&self.tree[old], &self.tree[fresh]);
            if o.grid != f.grid || o.grid_placement != f.grid_placement {
                let (grid, placement) = (f.grid.clone(), f.grid_placement.clone());
                let o = &mut self.tree[old];
                (o.grid, o.grid_placement) = (grid, placement);
                fields |= FIELD_DISPLAY;
            }
            // Its children, each patched with the fresh box it is (`pair_children`). Where a state or a width gives the
            // element other boxes, those still there take what they have now (zipped by place, none did: the text of
            // bootstrap-cheatsheet's h2 kept its size where 1200 px gives the h2 a ::before), those it adds are added and
            // those gone taken out (`rearrange`); where that cannot be done (or is not, `restructures`), those gone are
            // taken out of the layout (`withdraw`), and those it adds are not added (`unapplied`). A field hidden has no
            // text (`field_rearranged`). The C# Patch.
            let (old_children, fresh_children) = (self.tree[old].children.clone(), self.tree[fresh].children.clone());
            let pairs = self.pair_children(&old_children, &fresh_children);
            let mut paired = vec![false; old_children.len()];
            for &(o, f) in &pairs {
                paired[o] = true;
                work.push((old_children[o], fresh_children[f]));
            }
            if pairs.len() == old_children.len() && pairs.len() == fresh_children.len() {
            } else if self.restructures && self.rearrange(old, &old_children, &fresh_children, &pairs, &paired) {
                changed = true;
                if self.tree[old].field.is_some() || self.tree[fresh].field.is_some() {
                    self.field_rearranged(old, fresh);
                }
            } else {
                for (o, &was) in paired.iter().enumerate() {
                    if !was {
                        count += self.withdraw(old_children[o], patched);
                    }
                }
                if pairs.len() < fresh_children.len() {
                    self.unapplied += 1;
                }
            }
        }
        fields |= changes(&self.tree[old].style, &style);
        if fields != 0 {
            self.tree[old].style = style.into();
            changed = true;
        } else if *self.tree[old].style != style {
            // What differs is none of the core's style fields (a cursor, a role, what the box selects): the node takes it.
            self.tree[old].style = style.into();
            changed = true;
        }
        if changed || animated {
            patched.insert(old);
        }
        count + changed as usize
    }

    /// Which of a node's fresh children each old one is, as a DOM change reconciles them (`match_children`): an
    /// element's node by its element, in order; between two, text, generated and anonymous boxes in order, a text by a
    /// text and a box by one of its name. The pairs (old place, fresh place); an old child in none is gone, a fresh one
    /// in none new. The C# PairChildren.
    fn pair_children(&self, old: &[NodeId], fresh: &[NodeId]) -> Vec<(usize, usize)> {
        let mut pairs = Vec::with_capacity(fresh.len());
        if old.len() == fresh.len() {
            let same = old.iter().zip(fresh).all(|(&o, &f)| {
                let (ko, kf) = (self.key_of_old(o), self.key_of_fresh(f));
                ko == kf
                    && (ko.is_some() || (self.tree[o].text.is_some() == self.tree[f].text.is_some() && self.tree[o].name == self.tree[f].name))
                    && self.same_layer(o, f)
            });
            if same {
                pairs.extend((0..old.len()).map(|i| (i, i)));
                return pairs;
            }
        }
        let mut place: HashMap<ElementId, usize> = HashMap::new();
        for (j, &o) in old.iter().enumerate() {
            if let Some(e) = self.key_of_old(o) {
                place.insert(e, j);
            }
        }
        let mut from = 0;
        let mut between: Vec<usize> = Vec::new();
        for (fi, &f) in fresh.iter().enumerate() {
            match self.key_of_fresh(f).and_then(|e| place.get(&e).copied()).filter(|&j| j >= from && self.same_layer(old[j], f)) {
                Some(j) => {
                    self.pair_between(old, from, j, fresh, &between, &mut pairs);
                    between.clear();
                    pairs.push((j, fi));
                    from = j + 1;
                }
                None => between.push(fi),
            }
        }
        self.pair_between(old, from, old.len(), fresh, &between, &mut pairs);
        pairs
    }

    /// Between two elements' nodes: the old boxes that are no element's, in order, each fresh one the next old one of its
    /// kind (a text a text, a box one of its name), those of another kind before it passed over (a heading's ::before
    /// gone, its text after it is its text still). The C# PairBetween.
    fn pair_between(&self, old: &[NodeId], from: usize, to: usize, fresh: &[NodeId], between: &[usize], pairs: &mut Vec<(usize, usize)>) {
        let rest: Vec<usize> = (from..to).filter(|&j| self.key_of_old(old[j]).is_none()).collect();
        let mut k = 0;
        for &fi in between {
            let f = fresh[fi];
            if self.key_of_fresh(f).is_some() {
                continue;
            }
            let alike = |o: NodeId| {
                self.tree[o].text.is_some() == self.tree[f].text.is_some() && self.tree[o].name == self.tree[f].name && self.same_layer(o, f)
            };
            if let Some(r) = (k..rest.len()).find(|&r| alike(old[rest[r]])) {
                pairs.push((rest[r], fi));
                k = r + 1;
            }
        }
    }

    /// A box its element no longer has in this state or at this width: out of the layout (display: none), what it and
    /// what is under it hold kept as it was, for it to come back with when the box is there again. The C# Withdraw.
    fn withdraw(&mut self, node: NodeId, patched: &mut HashSet<NodeId>) -> usize {
        // A field's own text is the field's, which no restyle patches (nor would bring it back).
        let field_text = self.tree[node].text.is_some() && self.tree[node].parent.is_some_and(|p| self.tree[p].field.is_some());
        if self.tree[node].style.display == UiDisplay::None || field_text {
            return 0;
        }
        // With what of the top layer it holds, which its box alone does not hide (`Tree::placed`).
        let mut nodes = vec![node];
        nodes.extend(self.tree.descendants_and_self(node).into_iter().skip(1).filter(|&n| self.tree[n].top_layer != 0));
        for &n in &nodes {
            let mut style = *self.tree[n].style;
            style.display = UiDisplay::None;
            self.tree[n].style = style.into();
            patched.insert(n);
        }
        self.withdrawn += nodes.len() as u32;
        nodes.len()
    }
}

/// What a box is to its parent's build: hidden (whatever its position), its children its parent's, out of the flow,
/// floated, inline-level, block-level, or a table's part (each its own). The C# OuterKind.
pub(super) fn outer_kind(n: &Node) -> u32 {
    if n.text.is_some() || n.line_break {
        return 0;
    }
    let s = &n.style;
    if s.display == UiDisplay::None {
        return 3;
    }
    if s.display == UiDisplay::Contents {
        return match n.table_parts {
            TableParts::None => 4,
            TableParts::Held => 7,
            TableParts::Moved => 8,
        };
    }
    if s.position == UiPosition::Absolute || s.position == UiPosition::Fixed {
        return 1;
    }
    if s.floats() {
        return 2;
    }
    match s.display {
        UiDisplay::Inline | UiDisplay::InlineBlock | UiDisplay::InlineFlex | UiDisplay::InlineTable | UiDisplay::InlineGrid => 5,
        UiDisplay::Block | UiDisplay::FlowRoot | UiDisplay::Flex | UiDisplay::Table | UiDisplay::Grid => 6,
        d => 10 + d.0,
    }
}

/// Whether what an element's children take from it is the same: what they inherit (all that `Computed::inherit` takes, but
/// for the custom properties: `Compilation::custom_unread`), and the box they are in.
fn inherits_but_custom(a: &Computed, b: &Computed) -> bool {
    // The colour and the style of the line drawn under, over or through the text of what is in the element.
    let decoration = |c: &Computed| {
        if c.own_lines() != [false; 3] {
            (c.line_rgba(), c.decoration_style.clone(), c.decoration_inset.clone())
        } else {
            (c.decoration_inherited_rgba, c.decoration_inherited_style.clone(), None)
        }
    };
    let in_text_clip = |c: &Computed| c.in_text_clip || c.background_clip.as_deref() == Some("text");
    a.zoom == b.zoom
        && a.font_size == b.font_size
        && a.line_height == b.line_height
        && a.line_height_kind == b.line_height_kind
        && a.font_family == b.font_family
        && a.font_weight == b.font_weight
        && a.font_style == b.font_style
        && a.letter_spacing == b.letter_spacing
        && a.text_align == b.text_align
        && a.direction == b.direction
        && a.writing_mode == b.writing_mode
        && a.white_space == b.white_space
        && a.text_other == b.text_other
        && a.color == b.color
        && a.visible == b.visible
        && (a.skipped, a.skips_contents()) == (b.skipped, b.skips_contents())
        && a.pointer_none == b.pointer_none
        && a.inert == b.inert
        && a.in_cut_away == b.in_cut_away
        // (`cursor` is inherited: a `:hover { cursor: pointer }` reaches the texts of the elements under the one hovered)
        && a.cursor == b.cursor
        && a.app_region == b.app_region
        && a.list_markers == b.list_markers
        && a.list_style_type == b.list_style_type
        && a.list_inside == b.list_inside
        && a.list_style_image == b.list_style_image
        && a.font_size_keyword == b.font_size_keyword
        && a.font_size_absolute == b.font_size_absolute
        && a.anchor_scopes == b.anchor_scopes
        && (a.math_depth, a.math_compact, a.math_shift_compact) == (b.math_depth, b.math_compact, b.math_shift_compact)
        && a.lang == b.lang
        && a.color_canvas_text == b.color_canvas_text
        && a.color_moved_by() == b.color_moved_by()
        && a.collapsed == b.collapsed
        && a.text_fill_color == b.text_fill_color
        && in_text_clip(a) == in_text_clip(b)
        && a.border_collapse == b.border_collapse
        && (a.border_spacing_x, a.border_spacing_y) == (b.border_spacing_x, b.border_spacing_y)
        && a.caption_bottom == b.caption_bottom
        && (a.orphans, a.widows) == (b.orphans, b.widows)
        && (a.text_box ^ b.text_box) & crate::computed::text_box::EDGE == 0
        && decoration(a) == decoration(b)
        && a.scrollbar_thumb == b.scrollbar_thumb
        && a.scrollbar_track == b.scrollbar_track
        && a.selectable == b.selectable
        && a.selection_background == b.selection_background
        && a.selection_text == b.selection_text
        && a.text_lines() == b.text_lines()
        && a.text_shadows == b.text_shadows
        && a.group_opacity() == b.group_opacity()
        && a.caret_color == b.caret_color
        && a.accent_color == b.accent_color
        && a.color_scheme == b.color_scheme
        && a.display == b.display
        && a.style.display == b.style.display
        && a.style.wrap == b.style.wrap
        && a.style.direction == b.style.direction
        && of_items(a) == of_items(b)
        // (the blocks a `<center>` places, unless its `justify-items` does)
        && a.style.justify_items == b.style.justify_items
}

/// What an item's own alignment takes from its container's `align-items` and `justify-items`: their self-start and
/// self-end, which are the item's sides.
fn of_items(c: &Computed) -> Option<(u8, UiAlign, UiJustify)> {
    use crate::computed::{ALIGN_ITEMS_SIDE, JUSTIFY_ITEMS_SIDE};
    let sides = c.self_sides & (ALIGN_ITEMS_SIDE | JUSTIFY_ITEMS_SIDE);
    (sides != 0).then_some((sides, c.style.align_items, c.style.justify_items))
}

const FIELD_DISPLAY: u32 = 1 << 0;
const FIELD_CONTENT: u32 = 1 << 28;

/// The fields of a patch that carry what differs between two styles (the C# `Changes`, grouped as the core takes them).
pub fn changes(a: &UiStyle, b: &UiStyle) -> u32 {
    let mut f = 0u32;
    let mut bit = |i: u32, differs: bool| {
        if differs {
            f |= 1 << i;
        }
    };
    // Each field with the mask the core patches it with (the C# UiStyle.Masked): a box's float only, a table's layout,
    // its writing mode, its containment… changed nothing before.
    bit(
        0,
        a.display != b.display
            || a.writing_mode != b.writing_mode
            || a.text_direction != b.text_direction
            || a.contain != b.contain
            || a.contain_intrinsic_width != b.contain_intrinsic_width
            || a.contain_intrinsic_height != b.contain_intrinsic_height
            || a.line_clamp != b.line_clamp
            || a.table_layout != b.table_layout
            || a.border_collapse != b.border_collapse
            || a.border_spacing_x != b.border_spacing_x
            || a.border_spacing_y != b.border_spacing_y
            || a.caption_side != b.caption_side
            || a.column_span != b.column_span
            || a.row_span != b.row_span
            || a.grid_auto_flow != b.grid_auto_flow
            || a.grid_row_start != b.grid_row_start
            || a.grid_row_end != b.grid_row_end
            || a.grid_column_start != b.grid_column_start
            || a.grid_column_end != b.grid_column_end
            || a.orphans != b.orphans
            || a.widows != b.widows
            || a.baseline_flags != b.baseline_flags,
    );
    bit(1, a.direction != b.direction);
    bit(2, a.wrap != b.wrap);
    bit(3, a.justify_content != b.justify_content);
    bit(4, a.align_items != b.align_items || a.justify_items != b.justify_items);
    bit(5, a.align_self != b.align_self || a.justify_self != b.justify_self || a.vertical_align != b.vertical_align || a.vertical_align_value != b.vertical_align_value);
    bit(6, a.align_content != b.align_content);
    bit(7, a.position != b.position || a.float != b.float || a.clear != b.clear || a.zindex_kind != b.zindex_kind || a.zindex != b.zindex || a.transform != b.transform);
    bit(8, a.overflow != b.overflow || a.scrollbar_width != b.scrollbar_width);
    bit(9, a.box_sizing != b.box_sizing);
    bit(10, a.order != b.order);
    // The background and the paint flags (document ABI 43: the outline), under one mask.
    bit(11, a.rgba != b.rgba || a.paint_flags != b.paint_flags);
    bit(12, a.grow != b.grow);
    bit(13, a.shrink != b.shrink);
    bit(14, a.aspect_ratio != b.aspect_ratio);
    bit(15, a.basis != b.basis);
    bit(16, a.width != b.width);
    bit(17, a.height != b.height);
    bit(18, a.min_width != b.min_width);
    bit(19, a.min_height != b.min_height);
    bit(20, a.max_width != b.max_width);
    bit(21, a.max_height != b.max_height);
    bit(22, a.row_gap != b.row_gap);
    bit(23, a.column_gap != b.column_gap);
    bit(24, a.padding != b.padding);
    bit(25, a.margin != b.margin || a.margin_trim != b.margin_trim);
    bit(26, a.inset != b.inset);
    bit(27, a.border != b.border);
    bit(
        28,
        a.content_kind != b.content_kind
            || a.content != b.content
            || a.font != b.font
            || a.text_offset != b.text_offset
            || a.text_length != b.text_length
            || a.font_size != b.font_size
            || a.line_height != b.line_height
            || a.letter_spacing != b.letter_spacing
            || a.white_space != b.white_space
            || a.text_align != b.text_align
            || a.line_height_unit != b.line_height_unit
            || a.text_indent != b.text_indent
            || a.word_spacing != b.word_spacing
            || a.font_kerning != b.font_kerning
            || a.text_flags != b.text_flags,
    );
    bit(29, a.border_rgba != b.border_rgba);
    // The corners, both axes (document ABI 45: radii_y the vertical ones).
    bit(30, a.radii != b.radii || a.radii_y != b.radii_y);
    bit(31, a.text_rgba != b.text_rgba);
    f
}

/// A compiled page's states, as the C# `LilyPageStates` gives them: each call restyles the page's nodes in place.
impl CompiledPage {
    /// Whether the page has states (a rule naming one, a media condition, a length in viewport units).
    pub fn has_states(&self) -> bool {
        self.compilation.is_some()
    }

    /// `f` on the page's compilation, in a pass of the matching's budget (`kind` naming it); None without one, or when
    /// the page is refused (`refused`: it restyles no more).
    pub(super) fn with_compilation<T>(&mut self, kind: &'static str, f: impl FnOnce(&mut Compilation) -> T) -> Option<T> {
        let c = self.compilation.as_mut()?;
        if c.refused().is_some() {
            return None;
        }
        std::mem::swap(&mut c.dom, &mut self.dom);
        std::mem::swap(&mut c.tree, &mut self.tree);
        let pass = c.match_pass(kind);
        let measured = crate::device::Measured::at(c.cascade.ratio_styled());
        let out = f(c);
        drop(measured);
        c.note_has_asked(&pass);
        drop(pass);
        std::mem::swap(&mut c.dom, &mut self.dom);
        std::mem::swap(&mut c.tree, &mut self.tree);
        Some(out)
    }

    /// An element's resolved values, as `getComputedStyle` gives them (`Compilation::resolved_style`): `pseudo` one of its
    /// pseudo-elements, without its colons, `used` its box as laid out, `only` one property. None for a page that keeps
    /// no compilation, or an element out of its document.
    pub fn resolved_style(&mut self, element: ElementId, pseudo: Option<&str>, used: Option<&super::resolved::UsedBox>, only: Option<&str>) -> Option<Vec<(&'static str, String)>> {
        self.with_question(|c| c.resolved_style(element, pseudo, used, only))?
    }

    /// Several properties of an element at once (`Compilation::resolved_each`).
    pub(super) fn resolved_each(&mut self, element: ElementId, names: &[&str]) -> Option<Vec<String>> {
        self.with_question(|c| c.resolved_each(element, names))?
    }

    /// A custom property of an element, or of its pseudo-element, as `getComputedStyle` gives it; None without one.
    pub fn resolved_custom(&mut self, element: ElementId, pseudo: Option<&str>, name: &str) -> Option<String> {
        self.with_question(|c| c.resolved_custom(element, pseudo, name))?
    }

    /// Whether an animation of the page goes along something else than the clock (`Cascade::names_timeline`).
    pub fn names_timeline(&self) -> bool {
        self.compilation.as_ref().is_some_and(|c| c.cascade.names_timeline())
    }

    /// `f`, a script's question, on the page's compilation, its matching counted in a budget of its own: a script asking
    /// for many styles takes nothing of its page's restyles, nor gets the page refused.
    fn with_question<T>(&mut self, f: impl FnOnce(&mut Compilation) -> T) -> Option<T> {
        let c = self.compilation.as_mut().filter(|c| c.refused().is_none())?;
        let window = std::mem::take(&mut c.match_window);
        let out = self.with_compilation("style", f);
        self.compilation.as_mut()?.match_window = window;
        out
    }

    /// Restyles the page for these states (`hovered` the deepest node under the pointer, `active` the node a press is
    /// on, `focused` the node with the focus, `focus_visible` when the keyboard gave it): how many nodes changed, and
    /// which.
    pub fn apply_states(&mut self, hovered: Option<NodeId>, active: Option<NodeId>, focused: Option<NodeId>, focus_visible: bool) -> (usize, HashSet<NodeId>) {
        self.apply_states_drawn(hovered, active, focused, focus_visible, [None; 2])
    }

    /// As `apply_states`, where what is hovered or pressed is an element an inline svg draws (`drawn_in_svg`).
    pub fn apply_states_drawn(
        &mut self, hovered: Option<NodeId>, active: Option<NodeId>, focused: Option<NodeId>, focus_visible: bool, drawn: [Option<ElementId>; 2],
    ) -> (usize, HashSet<NodeId>) {
        let mut patched = HashSet::new();
        let count = self.with_compilation("states", |c| c.apply_states(hovered, active, focused, focus_visible, drawn, &mut patched)).unwrap_or(0);
        self.viewport_restyled(count, patched)
    }

    /// The cursor over an element an inline svg draws: `Cursor::keyword`, 0 for `auto`.
    pub fn cursor_in_svg(&mut self, element: ElementId) -> u8 {
        let found = self.with_question(|c| {
            let state = crate::selector::state();
            set_states(c.page_state);
            let found = c.with_resolved(element, None, |_, c, _| c.cursor.as_ref().map_or(0, |cursor| cursor.keyword as u8));
            crate::selector::set_state(state);
            found
        });
        found.flatten().flatten().unwrap_or(0)
    }

    /// The elements the picture of an inline svg draws, one an element of its markup, in their order there.
    pub fn drawn_in_svg(&mut self, node: NodeId) -> Vec<ElementId> {
        self.with_question(|c| c.element_of_node(Some(node)).map(|svg| c.drawn_in_svg(svg))).flatten().unwrap_or_default()
    }

    /// The page after its scripts changed attributes of its elements (by their ids in its DOM; the value, None when the
    /// attribute was removed): the DOM changed, then the change compiled into the tree (`restructure`); how many nodes
    /// changed or were added, and which kept ones changed. None when that cannot be done in place.
    pub fn restyle_attributes(&mut self, changes: &[(ElementId, String, Option<String>)]) -> Option<(usize, HashSet<NodeId>)> {
        let mut dom_changes = super::DomChanges::default();
        for (e, name, value) in changes {
            if *e >= self.dom.nodes.len() || self.dom[*e].is_text() {
                return None;
            }
            dom_changes.note_previous(*e, name, self.dom[*e].attr(name));
            match value {
                Some(v) => self.dom[*e].set_attr(name, v.clone()),
                None => {
                    self.dom[*e].remove_attr(name);
                }
            }
            self.dom.name(*e);
            if matches!(self.dom[*e].tag.as_str(), "style" | "link") {
                dom_changes.sheets = true;
            }
            dom_changes.attributes.insert(*e);
        }
        let r = self.restructure(&dom_changes).ok()?;
        Some((r.count, r.patched))
    }

    /// The matching steps the page's passes took in its current minute (the tests of what a change matches again).
    #[doc(hidden)]
    pub fn match_steps_this_minute(&self) -> u64 {
        self.compilation.as_ref().map_or(0, |c| c.match_window.borrow().minute_used)
    }

    /// The page's current second of matching as if `used` steps were spent in it already (the tests of
    /// `selector::MAX_MATCH_STEPS_PER_SECOND`).
    #[doc(hidden)]
    pub fn spend_match_second(&mut self, used: u64) {
        if let Some(c) = self.compilation.as_mut() {
            let mut w = c.match_window.borrow_mut();
            (w.since, w.used) = (Some(std::time::Instant::now()), used);
        }
    }

    /// The page's passes from here are the compiler's own (a bundle's state sections: one for each state, each width),
    /// not its scripts' nor its user's: counted together, `budget` steps in all, not by the second. The budget is set
    /// each time (what a caller put in the window before does not stand); the count begins when the passes begin to be
    /// counted together.
    pub(crate) fn count_passes_together(&mut self, budget: u64) {
        if let Some(c) = self.compilation.as_mut() {
            let mut w = c.match_window.borrow_mut();
            if w.together.is_none() {
                (w.since, w.used) = (None, 0);
            }
            w.together = Some(budget);
        }
    }

    /// The root element's window border preference as last compiled or restyled.
    pub fn window_border(&self) -> super::WindowBorder {
        self.compilation.as_ref().map_or_else(
            || self.viewport.as_ref().map(|v| v.window_border).unwrap_or_default(),
            |c| c.root_window_border,
        )
    }

    /// Why the page is refused after it was compiled: a restyle of it, or a compilation of its scripts' changes, went past
    /// the matching's budget (`selector::MAX_MATCH_STEPS`). Its host then draws nothing of it, and shows the reason (the
    /// audit of 2026-11-25, N-4); it restyles no more. A page refused when compiled has no root instead.
    pub fn refused(&self) -> Option<String> {
        self.compilation.as_ref().and_then(|c| c.refused())
    }

    /// The page for a viewport of this size: how many nodes changed, and which.
    pub fn resize(&mut self, width: f64, height: f64) -> (usize, HashSet<NodeId>) {
        let mut patched = HashSet::new();
        let count = self.with_compilation("resize", |c| c.resize(width, height, &mut patched)).unwrap_or(0);
        self.viewport_restyled(count, patched)
    }

    /// The page for a screen of another density: how many nodes changed, and which.
    pub fn set_pixel_ratio(&mut self, ratio: f64) -> (usize, HashSet<NodeId>) {
        let mut patched = HashSet::new();
        let count = self.with_compilation("pixel ratio", |c| c.set_pixel_ratio(ratio, &mut patched)).unwrap_or(0);
        self.viewport_restyled(count, patched)
    }

    /// The density of the screen the page is styled for; None when nothing of it asked it, and a CSS pixel covers whole
    /// pixels of the screen (its lines would be others where it does not: `line_width`).
    pub fn pixel_ratio_asked(&self) -> Option<f64> {
        let cascade = &self.compilation.as_ref()?.cascade;
        cascade.ratio_asked().or_else(|| Some(cascade.ratio_styled()).filter(|r| r.fract() != 0.0))
    }

    /// The page for a user who asked for less motion, or no longer does: how many nodes changed, and which.
    pub fn set_less_motion(&mut self, less: bool) -> (usize, HashSet<NodeId>) {
        let mut patched = HashSet::new();
        let count = self.with_compilation("less motion", |c| c.set_less_motion(less, &mut patched)).unwrap_or(0);
        self.viewport_restyled(count, patched)
    }

    /// The page for another colour scheme (the system's theme changed): how many nodes changed, and which.
    pub fn set_dark(&mut self, dark: bool) -> (usize, HashSet<NodeId>) {
        let mut patched = HashSet::new();
        let count = self.with_compilation("colour scheme", |c| c.set_dark(dark, &mut patched)).unwrap_or(0);
        self.viewport_restyled(count, patched)
    }

    /// An element's visibility (`node`, its node or one of its text leaves) drawn as `drawn` (`node::VISIBLE`,
    /// `HIDDEN`, `COLLAPSE`), or as it computes it again (None): what a transition of it or an animation gives at a
    /// moment (Blink's `CSSVisibilityInterpolationType`), set by the host that runs them (`animation`: kept until the
    /// host gives it back, whatever a change makes it compute). How many nodes changed, and which.
    pub fn animate_visibility(&mut self, node: NodeId, drawn: Option<u8>, animation: bool) -> (usize, HashSet<NodeId>) {
        let mut patched = HashSet::new();
        let count = self.with_compilation("visibility", |c| c.animate_visibility(node, drawn, animation, &mut patched)).unwrap_or(0);
        (count, patched)
    }

    /// The declarations the host's animations give elements (`node`, one's node or one of its text leaves) at this
    /// moment, for the properties their runner does not interpolate (a script animation's discrete ones, flipped at the
    /// eased half of each interval: `motion::Discrete`), as the property, then the value as the keyframe gives it; none:
    /// none any more. Applied as the cascade's animations origin (CSS Cascade 5 §6.1: over the element's normal
    /// declarations, under its important ones), the element and what inherits from it restyled, as a declared value is
    /// (layout follows, and so do `var()`s of a custom property). Kept over the element's later restyles until the host
    /// gives it others. How many nodes changed, and which.
    ///
    /// `transitions`: those its transitions give it, over all of its own (what `take_changes` told moves so).
    pub fn animate_declarations(&mut self, moments: Vec<super::Moment>) -> (usize, HashSet<NodeId>) {
        let mut patched = HashSet::new();
        let count = self.with_compilation("animated declarations", |c| c.animate_declarations(moments, &mut patched)).unwrap_or(0);
        self.viewport_restyled(count, patched)
    }

    /// A script's keyframe effect on the element whose node is `node` (`Element.animate`, `new KeyframeEffect`), compiled
    /// as its CSS animations' keyframes are (`Compilation::script_effect`), the page left as it was. Err without a
    /// compilation, or when the node is no element's.
    pub fn script_effect(
        &mut self,
        node: NodeId,
        keyframes: &[crate::motion::ScriptKeyframe],
        timing: &crate::motion::ScriptTiming,
    ) -> Result<crate::motion::ScriptEffect, String> {
        self.with_compilation("script animation", |c| {
            let element = c.element_of.get(&node).ok_or_else(|| "no element's node".to_string())?;
            c.script_effect(element, keyframes, timing)
        })
        .unwrap_or_else(|| Err("the page has no compilation".into()))
    }

    /// Whether a change that makes an element compute another visibility holds the one drawn while a transition of it
    /// runs (`Compilation::compute_visibility`): a live page's, whose host runs the transitions (false by default: a
    /// bundle's states are compiled in no time).
    pub fn set_holds_visibility(&mut self, on: bool) {
        if let Some(c) = self.compilation.as_mut() {
            c.holds_visibility = on;
        }
    }

    /// The window widths from `from` to `to` where a media condition answers otherwise than one pixel narrower.
    pub fn media_breaks(&mut self, height: f64, from: f64, to: f64) -> Vec<f64> {
        self.with_compilation("media breaks", |c| c.media_breaks(height, from, to)).unwrap_or_default()
    }

    /// Whether some box is sized in viewport units (a resize restyles it at every size).
    pub fn uses_viewport_units(&self) -> bool {
        self.compilation.as_ref().is_some_and(|c| !c.viewport_elements.is_empty())
    }

    /// How many times a state or a width should have added boxes, which it could not.
    pub fn unapplied(&self) -> u32 {
        self.compilation.as_ref().map_or(0, |c| c.unapplied)
    }

    /// How many times a change took a box out of the layout because its element no longer has it (the C# Withdrawn).
    pub fn withdrawn(&self) -> u32 {
        self.compilation.as_ref().map_or(0, |c| c.withdrawn)
    }

    /// Whether a change that gives an element other boxes adds the new ones and takes the old ones out of the tree
    /// (false by default: see `Compilation::restructures`); a page whose tree is restructured so is the one compiled in
    /// that state or at that width.
    pub fn set_restructures(&mut self, on: bool) {
        if let Some(c) = self.compilation.as_mut() {
            c.restructures = on;
        }
    }

    /// How many style sheet changes took again a cascade the page had before (`Compilation::reload_sheets`).
    pub fn cascades_taken_again(&self) -> u32 {
        self.compilation.as_ref().map_or(0, |c| c.taken_again)
    }

    /// How many cascades the page keeps beside its own, to take again (`Compilation::set_aside`).
    pub fn cascades_set_aside(&self) -> usize {
        self.compilation.as_ref().map_or(0, |c| c.set_aside.len())
    }

    /// How many changes added or took out boxes since the page was compiled.
    pub fn restructured(&self) -> u32 {
        self.compilation.as_ref().map_or(0, |c| c.restructured)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::{UiLength, UiPaintFlags, UiTextFlags};

    thread_local! {
        /// The elements `Compilation::document_order` has gone to, for the test of its cost.
        static ORDER_STEPS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }

    pub(super) fn order_step() {
        ORDER_STEPS.set(ORDER_STEPS.get() + 1);
    }

    /// The audit of 2026-11-25, N7 (mutant M9 survived) and D4: a resize restyling many deep elements ordered them by each
    /// one's path from the top, its depth in steps each; one walk of the document orders them now, some three steps an
    /// element however deep. Counted, not timed: beside the page's compile, which got faster, the resize's time said nothing
    /// of the order (8 ms of 600; 2026-12-24). A few elements still go by their paths.
    #[test]
    fn a_resize_restyling_many_deep_elements_orders_them_in_one_walk() {
        let steps = |depth: usize, spans: usize| {
            let mut html = String::from("<!DOCTYPE html><style>@media (max-width: 500px) { span { color: red } }</style><body>");
            html.push_str(&"<div>".repeat(depth));
            html.push_str(&"<span>x</span>".repeat(spans));
            let options = crate::compiler::CompileOptions { viewport_width: 800.0, viewport_height: 600.0, best_effort: true, states: true, ..Default::default() };
            let mut page = crate::compiler::compile(&html, options);
            ORDER_STEPS.set(0);
            assert!(page.resize(400.0, 600.0).0 >= spans);
            let steps = ORDER_STEPS.get();
            // In the document's order.
            page.with_compilation("test", |c| {
                let found: Vec<ElementId> = c.dom.descendants_and_self(crate::html::DOCUMENT).into_iter().filter(|&e| c.dom[e].tag == "span").collect();
                assert_eq!(found.len(), spans);
                assert_eq!(c.document_order(&found.iter().copied().collect()), found);
            });
            steps
        };
        let (shallow, deep) = (steps(4, 3_000), steps(400, 3_000));
        assert!(shallow <= 4 * 3_000 && deep <= shallow + 4 * 400, "{shallow} steps 4 deep, {deep} steps 400 deep");
    }

    /// A change of few elements goes to no sibling of theirs but where their paths part; they are in the document's order.
    #[test]
    fn a_change_in_a_long_list_goes_to_none_of_its_other_rows() {
        let rows: String = (0..5_000).map(|i| format!("<li id=r{i}><b>{i}</b><i>x</i></li>")).collect();
        let options = crate::compiler::CompileOptions { viewport_width: 800.0, viewport_height: 600.0, best_effort: true, states: true, ..Default::default() };
        let mut page = crate::compiler::compile(&format!("<!DOCTYPE html><style>li:hover {{ color: red }}</style><body><ul>{rows}</ul>"), options);
        let row = |page: &CompiledPage, i: usize| page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(&*format!("r{i}"))).unwrap();
        ORDER_STEPS.set(0);
        let node = row(&page, 3_000);
        assert!(page.apply_states(Some(node), None, None, false).1.len() >= 2);
        assert!(ORDER_STEPS.get() < 20, "{} steps for a hover", ORDER_STEPS.get());
        // (Some in others, some beside others, one the parent of two.)
        page.with_compilation("test", |c| {
            let all = c.dom.descendants_and_self(crate::html::DOCUMENT);
            assert!(all.len() > 14_002, "{} elements", all.len());
            for mut few in [vec![0, 1, 2], vec![5, 6, 7, 900, 901], vec![3, 4, 14_000, 14_001, 14_002], (0..60).map(|i| i * 211 % all.len()).collect()] {
                few.sort_unstable();
                let expected: Vec<ElementId> = few.iter().map(|&i| all[i]).collect();
                assert_eq!(c.document_order(&expected.iter().copied().collect()), expected);
            }
        })
        .unwrap();
    }

    /// A patch carries the paint flags with the background (document ABI 43) and the text flags with the content (41).
    #[test]
    fn paint_and_text_flags_are_patched_under_their_masks() {
        let a = UiStyle::initial();
        let b = UiStyle { paint_flags: UiPaintFlags::Outline, ..a };
        assert_eq!(changes(&a, &b), 1 << 11);
        let c = UiStyle { text_flags: UiTextFlags::WordBreakBreakAll, ..a };
        assert_eq!(changes(&a, &c), FIELD_CONTENT);
        let d = UiStyle { width: UiLength::Calc(-20.0, 100.0), ..a };
        let e = UiStyle { width: UiLength::Calc(-20.0, 50.0), ..a };
        assert_eq!(changes(&d, &e), 1 << 16);
    }

    /// Document ABI 45: orphans, widows and the baseline flags under the display, the vertical radii under the radii,
    /// the stacking-context marker under the background.
    #[test]
    fn abi45_members_are_patched_under_their_masks() {
        use crate::ui::{UiBaselineFlags, UiCorners};
        let a = UiStyle::initial();
        assert_eq!(changes(&a, &UiStyle { orphans: 3, ..a }), FIELD_DISPLAY);
        assert_eq!(changes(&a, &UiStyle { widows: 3, ..a }), FIELD_DISPLAY);
        assert_eq!(changes(&a, &UiStyle { baseline_flags: UiBaselineFlags::IgnoresOverflow, ..a }), FIELD_DISPLAY);
        assert_eq!(changes(&a, &UiStyle { radii_y: UiCorners::new(1.0, 0.0, 0.0, 0.0), ..a }), 1 << 30);
        assert_eq!(changes(&a, &UiStyle { paint_flags: UiPaintFlags::StackingContext, ..a }), 1 << 11);
    }
}
