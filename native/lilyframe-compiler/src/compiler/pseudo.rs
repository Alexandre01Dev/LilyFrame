//! `::before` and `::after`, and CSS counters (the C# `HtmlCssCompiler.PseudoElements.cs`).

use crate::casing::InvariantCase;
use super::build::FILL_MARKER;
use super::compute::expand;
use super::states::FirstLine;
use super::{lower_invariant, noted_place, Compilation};
use crate::computed::Computed;
use crate::css_parser::Declaration;
use crate::html::ElementId;
use crate::node::{Control, Node, NodeId, shared_name};
use crate::ui::*;
use crate::values::{collapse, collapse_in_line, is_collapsible, text_of};
use std::collections::HashSet;
use std::rc::Rc;

/// A counter (CSS Lists 3 §4): its name, its value, and the element whose end ends its scope.
#[derive(Clone, Debug, PartialEq)]
pub struct Counter {
    pub name: String,
    pub scope_end: ElementId,
    pub value: i32,
    /// What a list item steps it by (a reversed list's list-item counter: -1).
    pub step: i32,
}

/// The counters noted at a place of the page (`counters_at_place`): the first `keep` of `base`'s, some of their values
/// changed, then `own`. A place shares with the one noted before it what did not change at their start (under nested
/// lists, the outer lists' counters, which an item's step leaves alone): each place of 10,000 nested lists copied its 256
/// counters, 290 MB (the audit's counter-check of 2026-11-25, N5). A full copy every `MAX_NOTE_LINKS` notes keeps one
/// short to read. The C# CountersNoted.
pub struct CountersNoted {
    base: Option<Rc<CountersNoted>>,
    keep: usize,
    values: Box<[(usize, i32)]>,
    own: Box<[Counter]>,
    links: usize,
}

/// How many notes a note's counters are read through at most (`CountersNoted`).
const MAX_NOTE_LINKS: usize = 16;

impl CountersNoted {
    /// No counters.
    pub fn empty() -> Self {
        CountersNoted { base: None, keep: 0, values: Box::new([]), own: Box::new([]), links: 0 }
    }

    /// The counters it notes.
    pub fn to_vec(&self) -> Vec<Counter> {
        let mut counters = match &self.base {
            Some(base) => {
                let mut counters = base.to_vec();
                counters.truncate(self.keep);
                counters
            }
            None => Vec::new(),
        };
        for &(at, value) in self.values.iter() {
            counters[at].value = value;
        }
        counters.extend_from_slice(&self.own);
        counters
    }

    /// `counters` noted after `last`, which noted `was`: the counters they have at the start (the same name, scope and
    /// step) kept from it with the values that changed, unless that is no shorter than a copy.
    pub fn after(last: &Rc<CountersNoted>, was: &[Counter], counters: &[Counter]) -> CountersNoted {
        let keep = was.iter().zip(counters).take_while(|(a, b)| a.name == b.name && a.scope_end == b.scope_end && a.step == b.step).count();
        let values: Vec<(usize, i32)> = (0..keep).filter(|&i| was[i].value != counters[i].value).map(|i| (i, counters[i].value)).collect();
        if last.links >= MAX_NOTE_LINKS || keep == 0 || values.len() * 2 > keep {
            return CountersNoted { base: None, keep: 0, values: Box::new([]), own: counters.into(), links: 0 };
        }
        CountersNoted { base: Some(last.clone()), keep, values: values.into(), own: counters[keep..].into(), links: last.links + 1 }
    }
}

/// `int.TryParse(s, NumberStyles.AllowLeadingSign)`.
fn signed(s: &str) -> Option<i32> {
    let digits = s.strip_prefix(['+', '-']).unwrap_or(s);
    if digits.is_empty() || !digits.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    s.parse::<i32>().ok()
}

impl Compilation {
    /// The box CSS generates for `::before` or `::after` (see the C# `Generated`); None when there is no box.
    pub(crate) fn generated(&mut self, element: ElementId, which: &str, c: &Computed, own: &mut HashSet<String>, paint: &mut HashSet<String>) -> Option<NodeId> {
        let all = self.pseudo_of.get(&element)?;
        // (Its `content` first: a rule for every `::before`, as Tailwind's, gives dozens of declarations to each element of
        // the page, and most have none.)
        let content = all.iter().rev().find(|p| p.0 == which && p.1.declaration.property == "content")?;
        let mut value = content.1.declaration.value.trim().to_string();
        let no_box = |value: &str| {
            matches!(lower_invariant(value).as_str(), "none" | "normal" | "initial" | "unset" | "inherit" | "revert" | "revert-layer")
        };
        let substituted = super::apply::has_substitution(&value);
        if !substituted && no_box(&value) {
            return None;
        }
        let declarations: Vec<Rc<Declaration>> = all.iter().filter(|p| p.0 == which).map(|p| p.1.declaration.clone()).collect();
        let mut sink = HashSet::new();
        let mut not_drawn = HashSet::new();
        let mut p = Computed::inherit(c);
        let expanded = expand(declarations.iter().cloned(), &mut sink, &mut self.warnings);
        // Its lengths in viewport units are its element's (a resize restyles it: h5up-forty's `width: calc(100vw + 3em)`
        // kept the width it had at the last width a media condition flipped at). The C# Generated.
        let before = std::mem::replace(&mut self.uses_viewport, false);
        self.apply_declarations(&mut p, c, &expanded, &mut sink, &mut not_drawn, false);
        if self.uses_viewport && self.options.states {
            self.viewport_elements.insert(element);
        }
        self.uses_viewport |= before;
        // Its var()s are its own custom properties', known now: Tailwind's `before:` utilities declare
        // `--tw-content: ""; content: var(--tw-content)` in one rule, and no box was made of them (an empty line of
        // code, which such an inline-block holds open, was lost on nodejs.org).
        if substituted {
            value = self.substitute(&value, &p.custom, 0).unwrap_or_else(|| "none".into()).trim().to_string();
            if no_box(&value) {
                return None;
            }
        }
        self.follow_scheme(element, &p);
        if p.display == "none" {
            return None;
        }
        // Its counters: ::before's now, ::after's once the element's children are done.
        let counted = [&b"counter"[..], b"-quote"].iter().any(|w| value.as_bytes().windows(w.len()).any(|v| v.eq_ignore_ascii_case(w)));
        let late = which == "after";
        if !late {
            self.apply_counters(element, None, &p);
        }
        let mut images: Vec<(usize, String)> = Vec::new();
        let text = if late && counted { Some(String::new()) } else { self.content(element, &p, &value, &mut sink, Some(&mut images)) };
        // A table with no content (a clearfix's " "): a box of its own formatting context, shrunk to nothing.
        let empty_table = displays_table(&declarations) && collapse(text.as_deref().unwrap_or("")).is_empty() && images.is_empty();
        if empty_table {
            p.display = "flow-root".into();
        }
        let mut node = self.pseudo_box(which, &mut p, c, &mut sink, &mut not_drawn);
        if empty_table && node.style.width.unit == UiLengthUnit::Auto {
            let mut style = *node.style;
            style.width = UiLength::Zero;
            node.style = style.into();
        }
        let node = self.tree.add_node(node);
        // Its url() images among its text, each a box of its natural size on the baseline (Chromium's anonymous image;
        // the C# host's 72060ac9).
        let text = text.unwrap_or_default();
        let mut from = 0;
        for (at, source) in images {
            self.add_generated_text(node, &text[from..at], &p, &mut sink);
            from = at;
            if shows_content(&self.tree[node]) {
                let child = self.generated_image(&source, which, &p);
                self.tree.add(node, &[child]);
            }
        }
        self.add_generated_text(node, &text[from..], &p, &mut sink);
        self.generated_table_content(node);
        if late {
            self.pending_after = Some((node, p.clone(), if counted { Some(value.clone()) } else { None }));
        }
        own.extend(sink.iter().map(|reason| format!("{reason} (::{which})")));
        paint.extend(not_drawn);
        Some(node)
    }

    /// The box under an element of the top layer (`::backdrop`, CSS Positioned Layout 4 §5.2), out of the flow as it is.
    pub(crate) fn backdrop_box(&mut self, element: ElementId, c: &Computed, paint: &mut HashSet<String>) -> Option<NodeId> {
        let declarations: Vec<Rc<Declaration>> =
            self.pseudo_of.get(&element)?.iter().filter(|p| p.0 == "backdrop").map(|p| p.1.declaration.clone()).collect();
        let (mut sink, mut not_drawn) = (HashSet::new(), HashSet::new());
        let mut p = Computed::inherit(c);
        let expanded = expand(declarations, &mut sink, &mut self.warnings);
        // (Its lengths in viewport units are its element's, as `generated`'s.)
        let before = std::mem::replace(&mut self.uses_viewport, false);
        self.apply_declarations(&mut p, c, &expanded, &mut sink, &mut not_drawn, false);
        if self.uses_viewport && self.options.states {
            self.viewport_elements.insert(element);
        }
        self.uses_viewport |= before;
        self.follow_scheme(element, &p);
        if p.display == "none" {
            return None;
        }
        super::compute::layered_position(&mut p);
        p.z_index = Some(i32::MAX);
        // (Not in its element's formatting context: the page's top holds it.)
        p.parent_display = Some("block".into());
        let mut node = self.pseudo_box("backdrop", &mut p, c, &mut sink, &mut not_drawn);
        // (Just under its element's box.)
        node.top_layer = super::build::top_layer_of(&self.dom, element) - 1;
        let mut style = *node.style;
        super::finish::layered_insets(&mut style, None);
        node.style = style.into();
        paint.extend(not_drawn);
        Some(self.tree.add_node(node))
    }

    /// The node of a pseudo-element's box, of the values `p` over its element's `c`.
    fn pseudo_box(&mut self, which: &str, p: &mut Computed, c: &Computed, sink: &mut HashSet<String>, not_drawn: &mut HashSet<String>) -> Node {
        // Its opacity, and a filter's opacity(), as an element's (build.rs): one picture faded as a whole on its node, its
        // colours compiled at opacity 1; each of them was faded apart, its text over its background showing through.
        let group_opacity = fade_as_group(p);
        // An opacity below 1 (its own or a filter's opacity()): a stacking context (document ABI 45). Read before the
        // group opacity took it off p.opacity, as build.rs does with group_opacity.is_some().
        let below_one = group_opacity.is_some();
        let best_effort = self.options.best_effort;
        let mut style = self.finish(p, c, false, &format!("::{which}"), sink, best_effort);
        let p = &*p;
        let backdrop = self.backdrop(p, not_drawn);
        let mask = self.mask_of(p, not_drawn);
        self.finish_paint(&mut style, p, not_drawn, backdrop.is_some());
        let border_image = self.border_image_of(p, &mut style, not_drawn);
        style.text_align = super::build::text_align_of(p);
        let shadows = super::build::shadows_of(p);
        // Its outer shadows, or a backdrop-filter, on a transparent box, as an element's: the fill command is where they
        // are drawn.
        if (shadows.is_some() || p.backdrop_filter.is_some()) && style.rgba & 0xFF == 0 {
            style.rgba = FILL_MARKER;
        }
        // A stacking context the core does not see, as an element's (document ABI 45).
        if super::finish::stacking_context(p, &style, below_one) {
            style.paint_flags = UiPaintFlags(style.paint_flags.0 | UiPaintFlags::StackingContext.0);
        }
        let sides = self.sides_of(p, &style, not_drawn);
        let mut node = Node::new(style);
        node.name = Some(shared_name(&format!("::{which}")));
        // Its sides' own colours, as an element's: a triangle made of borders (a tooltip's arrow, a menu's caret) was a
        // square of its one opaque side's.
        node.border_sides = sides.map(Box::new);
        node.background = backdrop.map(Box::new);
        // Its mask, as an element's: an icon drawn as a ::before or an ::after (Wikipedia's chevrons, MDN's) was a square
        // of its colour.
        node.mask = mask.map(Box::new);
        node.border_image = border_image.map(Box::new);
        node.shadows = shadows;
        node.radii_percent = crate::node::boxed_corners(p.radii_percent);
        node.radii_y_percent = crate::node::boxed_corners(p.radii_y_percent);
        node.z_index = p.z_index;
        // Fixed in the window, as an element's: without it the host scrolled a `body::before { position: fixed }` band
        // (a status bar's backdrop under a safe-area inset) away with the page instead of keeping it at the top.
        node.fixed = p.is_fixed;
        node.strut = Some(self.strut_of(p).into());
        node.cursor = p.cursor.clone().unwrap_or_default();
        node.selectable = false;
        node.no_pointer = p.out_of_reach();
        node.visibility = [crate::node::visibility_code(p.visible, p.collapsed); 2];
        node.app_region = p.app_region;
        // Its mix-blend-mode, as an element's (a duotone's tint: ::after { background: ...; mix-blend-mode: multiply }).
        node.blend = p.mix_blend;
        // Its clip-path, as an element's: VsCompiled's active tab draws its shoulder as an ::after whose shadow
        // clip-path: inset(0) cuts (it spread square past it).
        node.clip_path = p.clip_path.as_deref().or_else(|| p.positioned_clip()).cloned().map(Box::new);
        node.border_shape = super::build::border_shape_of(p, &mut node).or_else(|| super::build::corner_shape_of(p, &mut node));
        // Its group opacity and its filter, as an element's (the audit's diagnosis of VsCompiled's edges).
        node.group_opacity = group_opacity;
        node.filter = super::build::filter_of(p);
        // Its backdrop-filter and background-clip, as an element's (FrogLight's clip_backdrop_blend read them on
        // elements only: a pseudo-element's were dropped).
        node.backdrop = super::build::backdrop_of(p);
        node.background_clip = super::build::background_clip_of(p);
        node
    }

    /// A generated box's url() image: a box of its natural size on the baseline (Chromium's anonymous image; the C#
    /// host's 72060ac9), faded as the box is.
    fn generated_image(&mut self, source: &str, which: &str, p: &Computed) -> NodeId {
        let (width, height) = self.options.image_size.as_ref().and_then(|f| f(source)).unwrap_or((0.0, 0.0));
        let address = self.options.resolve_image.as_ref().and_then(|r| r(source)).unwrap_or_default();
        let picture = UiStyle {
            display: UiDisplay::InlineBlock,
            width: UiLength::Points(width),
            height: UiLength::Points(height),
            rgba: FILL_MARKER,
            ..UiStyle::initial()
        };
        let mut image = crate::node::Image::new(&address);
        image.is_background = true;
        image.size = "100% 100%".into();
        image.repeat = "no-repeat".into();
        image.alpha = if p.visible { p.group_opacity() } else { 0.0 };
        let mut child = Node::new(picture);
        child.name = Some(shared_name(&format!("::{which} image")));
        child.selectable = false;
        child.background = Some(Box::new(image));
        self.tree.add_node(child)
    }

    /// A generated box's text leaf, when its text is not empty once its white space is dealt with as its `white-space`
    /// says: pre, pre-wrap, pre-line and break-spaces keep its line breaks, as an element's text (Chromium 152, WPT CSS2
    /// `content-white-space-001`: `content: "a\A b"` with `white-space: pre-line` is two lines).
    pub(crate) fn add_generated_text(&mut self, node: NodeId, text: &str, p: &Computed, sink: &mut HashSet<String>) {
        if !shows_content(&self.tree[node]) {
            return;
        }
        let flows = matches!(self.tree[node].style.display, UiDisplay::Inline | UiDisplay::InlineBlock | UiDisplay::Block | UiDisplay::FlowRoot);
        let shown = if matches!(p.white_space.as_str(), "pre" | "pre-wrap" | "pre-line" | "break-spaces") {
            // (Spaces alone in pre-line are nothing, as in normal.)
            if p.white_space == "pre-line" && !text.contains('\n') && collapse(text).is_empty() {
                return;
            }
            text_of(text, &p.white_space, flows)
        } else {
            let collapsed = collapse(text);
            if collapsed.is_empty() {
                return;
            }
            if flows { collapse_in_line(text) } else { collapsed }
        };
        if shown.is_empty() {
            return;
        }
        self.check_text(p, sink);
        let leaf = self.text_leaf(&shown, p);
        self.tree.add(node, &[leaf]);
    }

    /// A generated row group's text and images in the anonymous row CSS gives them (CSS 2.1 §17.2.1), as an element's
    /// children are (`build_close`; the core makes the row's cells): Chromium 152, WPT CSS2 `after-content-display-008`,
    /// `display: table-row-group` on `::after` shows its text.
    pub(super) fn generated_table_content(&mut self, node: NodeId) {
        let display = self.tree[node].style.display;
        if !matches!(display, UiDisplay::TableRowGroup | UiDisplay::TableHeaderGroup | UiDisplay::TableFooterGroup) {
            return;
        }
        let mut children = std::mem::take(&mut self.tree[node].children);
        for &child in &children {
            self.tree[child].parent = None;
        }
        super::build::anonymous_table_boxes(&mut self.tree, display, &mut children);
        self.tree.add(node, &children);
    }

    /// The counters noted for an element's place (or its ::after's): the note before when they did not change, a new
    /// one sharing what did not with it otherwise.
    fn note_counters(&mut self, element: ElementId, after: bool) {
        let note = self.counters_noted();
        self.counters_at.insert(noted_place(element, after), note);
    }

    /// The counters as they are, noted (`note_counters`).
    pub(crate) fn counters_noted(&mut self) -> Rc<CountersNoted> {
        if self.last_counters[..] != self.counters[..] {
            self.last_note = Rc::new(CountersNoted::after(&self.last_note, &self.last_counters, &self.counters));
            self.last_counters.clone_from(&self.counters);
        }
        self.last_note.clone()
    }

    /// The counters at an element's end, once built: noted while the page is first built and in a change that counts
    /// (`RestylePass::counting`), unless they are not known there.
    pub(crate) fn note_counters_end(&mut self, element: ElementId) {
        self.counters_used |= self.pass.is_none() && !self.counters.is_empty();
        if !self.counters_used {
            return;
        }
        match self.pass.as_ref() {
            Some(pass) if !pass.counting => {}
            Some(pass) if pass.flow_broken => {
                self.counters_end.remove(&element);
            }
            _ => {
                let note = self.counters_noted();
                self.counters_end.insert(element, note);
            }
        }
    }

    /// In a change that counts, for an element nothing else changes: whether it is built again all the same, for the
    /// numbers in it or after it: the counters reach it with other values than those noted for it, and one of these is
    /// shown there or later. Otherwise it is kept, and the elements after it go on from the counters noted at its end.
    /// So a script put in the head, or a line in the middle of a page whose footnotes are numbered, builds what it
    /// changes, and an item put first in a list numbers the others again.
    pub(crate) fn counts_otherwise(&mut self, element: ElementId) -> bool {
        let broken = self.pass.as_ref().is_some_and(|p| p.flow_broken);
        let noted = match self.counters_at.get(&noted_place(element, false)) {
            Some(n) => n.to_vec(),
            None if self.counted_none(element) => Vec::new(),
            // (Where its numbers start is not known: those of its place now, when they are.)
            None if !broken => return true,
            None => {
                self.pass.as_mut().unwrap().counters_unknown = true;
                return false;
            }
        };
        if !broken && self.counters_shifted(element, noted) {
            return true;
        }
        let end = match self.counters_end.get(&element) {
            Some(n) => Some(n.to_vec()),
            None => self.counted_none(element).then(Vec::new),
        };
        self.pass.as_mut().unwrap().flow_broken = end.is_none();
        self.counters = end.unwrap_or_default();
        false
    }

    /// Before an element (or its ::after) builds its counters: the counters as they are noted for that place while the
    /// page is first built (places with the same counters sharing one copy), or put back as they were noted when a change
    /// builds it again. They went on from the end of the page: each restyle of a cite note's ::before or a list item
    /// counted it once more, and the page never came back to rest. The C# CountersAt.
    ///
    /// Once a counter's value is shown (`counters_read`), a change counts from the counters noted for its top only: the
    /// elements in it go on from those before them (an item put first numbers the others again: the audit of acf1736,
    /// C1), and what they count is noted for the next change; past an element kept as it is, from those noted at its end
    /// (`counts_otherwise`), or the next takes its own when they are not known.
    pub(crate) fn counters_at_place(&mut self, element: ElementId, after: bool) {
        if self.pass.is_none() {
            if !after {
                self.counter_seq += 1;
                self.order_of.insert(element, self.counter_seq);
            }
            self.counters_used |= !self.counters.is_empty();
            if !self.counters_used {
                return;
            }
            self.counters_from.get_or_insert(self.counter_seq);
            self.note_counters(element, after);
            return;
        }
        if !self.counters_used {
            return;
        }
        let goes_on = {
            let pass = self.pass.as_ref().unwrap();
            pass.counting && (after || pass.top != Some(element)) && !pass.flow_broken
        };
        if goes_on {
            // Noted as the first build notes them (main's CountersNoted, shared with the note before when unchanged).
            self.note_counters(element, after);
            return;
        }
        let pass = self.pass.as_mut().unwrap();
        if pass.counting {
            pass.flow_broken = false;
        }
        // An element the first build did not reach (it was hidden) keeps the counters as they are; one it reached before
        // the page used counters had none.
        self.counters = match self.counters_at.get(&noted_place(element, after)) {
            Some(noted) => noted.to_vec(),
            None if !after && self.counted_none(element) => Vec::new(),
            None => {
                // (Counting: where its numbers start is not known.)
                let pass = self.pass.as_mut().unwrap();
                if pass.counting {
                    pass.counters_unknown = true;
                }
                return;
            }
        };
    }

    /// Whether the page's build met `element` before it had any counter (its counters: none).
    pub(crate) fn counted_none(&self, element: ElementId) -> bool {
        self.order_of.get(&element).is_some_and(|at| self.counters_from.is_none_or(|from| at < from))
    }

    /// Whether the counters, noted `noted` at `element`'s place, have now another value of one shown there or after; the
    /// others that differ are then noted stale from there (`counters_stale`). Those out of scope there count for nothing.
    pub(crate) fn counters_shifted(&mut self, element: ElementId, noted: Vec<Counter>) -> bool {
        if noted == self.counters {
            return false;
        }
        let now = std::mem::replace(&mut self.counters, noted);
        self.prune_counters(element);
        let noted = std::mem::replace(&mut self.counters, now);
        self.prune_counters(element);
        if noted == self.counters {
            return false;
        }
        let at = self.order_of.get(&element);
        let mut names: Vec<String> = noted.iter().filter(|k| !self.counters.contains(k)).map(|k| k.name.clone()).collect();
        names.extend(self.counters.iter().filter(|k| !noted.contains(k)).map(|k| k.name.clone()));
        let from = at.unwrap_or(0);
        if names.iter().any(|name| self.last_read.get(name).is_some_and(|&read| read >= from)) {
            return true;
        }
        for name in names {
            let stale = self.counters_stale.entry(name).or_insert(from);
            *stale = (*stale).min(from);
        }
        false
    }

    /// A counter's value goes into the picture (a `counter()` in a content, a marker's number): from now on an element's
    /// place among the others sets numbers that are seen (`counters_read`). LF_TRACE_REGION=1 says which element was the
    /// first.
    pub(crate) fn counter_read(&mut self, element: ElementId, name: &str) {
        // Where: as far as the build has counted; in a change, the element's place (an ::after's, or a new element's:
        // the end of the top's subtree, at the latest). A value shown where a change left the counter stale fails the change.
        let at = if self.pass.is_none() {
            self.counter_seq
        } else {
            let end = self.pass.as_ref().filter(|p| p.counting).map_or(u32::MAX, |p| p.top_end);
            if self.reading_late { end } else { self.order_of.get(&element).unwrap_or(end) }
        };
        let read = self.last_read.entry(name.to_string()).or_insert(at);
        *read = (*read).max(at);
        if self.pass.is_some() && self.counters_stale.get(name).is_some_and(|&stale| at >= stale) {
            self.pass.as_mut().unwrap().counters_unknown = true;
        }
        if self.counters_read {
            return;
        }
        self.counters_read = true;
        if std::env::var_os("LF_TRACE_REGION").is_some() {
            let e = &self.dom[element];
            eprintln!(
                "trace: a counter's value is shown from now on (first by <{}{}>{}): a change counts what is after it",
                e.tag,
                e.attr("class").map(|k| format!(" class={k:?}")).unwrap_or_default(),
                if self.pass.is_some() { ", in a change compiled in place" } else { "" }
            );
        }
    }

    /// Drops the counters whose scope ended before `at` (the element their creator is in is not around it). The elements
    /// around it are found once, not again for each counter: under nested lists each element walked up to each list's
    /// counter, 256 lists for 512 levels (the audit's counter-check of 2026-11-25, N5: 10,000 nested lists in 9.5 s).
    /// They are marked in `around` with this call's number rather than put in a set: hashing each of them into a new set
    /// took half of those lists' compilation.
    pub(crate) fn prune_counters(&mut self, at: ElementId) {
        if self.counters.is_empty() {
            return;
        }
        if self.around.len() < self.dom.nodes.len() {
            self.around.resize(self.dom.nodes.len(), 0);
        }
        self.around_mark = self.around_mark.wrapping_add(1);
        if self.around_mark == 0 {
            // (Wrapped: the marks of four billion calls ago would read as this one's.)
            self.around.fill(0);
            self.around_mark = 1;
        }
        let (dom, around, mark) = (&self.dom, &mut self.around, self.around_mark);
        let mut e = Some(at);
        while let Some(x) = e {
            around[x] = mark;
            e = dom[x].parent;
        }
        self.counters.retain(|counter| around.get(counter.scope_end) == Some(&mark));
    }

    /// A counter an element (`own`; a pseudo-element: None) in `scope_end` resets, in place of the one an element before
    /// it there made. The elements after it go on with it, unless the page around them has one of that name: theirs is
    /// then that one (CSS Lists 3 §4.4, as Chromium: an `ol` straight in an `ol` does not renumber the items after it).
    fn reset_counter(&mut self, name: String, scope_end: ElementId, own: Option<ElementId>, value: i32, step: i32) {
        if let Some(at) = self.counters.iter().rposition(|k| k.name == name)
            && self.counters[at].scope_end == scope_end
        {
            self.counters.remove(at);
        }
        let around = self.counters.iter().any(|k| k.name == name);
        self.counters.push(Counter { name, scope_end: own.filter(|_| around).unwrap_or(scope_end), value, step });
    }

    /// An element's (`own`; None: a pseudo-element's) counter-reset, then counter-increment, then counter-set.
    pub(crate) fn apply_counters(&mut self, scope_end: ElementId, own: Option<ElementId>, c: &Computed) {
        for (name, value) in counter_pairs(c.counter_reset.as_deref(), 0) {
            self.reset_counter(name, scope_end, own, value, 1);
        }
        for (name, value) in counter_pairs(c.counter_increment.as_deref(), 1) {
            let at = self.innermost(&name, scope_end);
            self.counters[at].value = self.counters[at].value.wrapping_add(value);
        }
        for (name, value) in counter_pairs(c.counter_set.as_deref(), 0) {
            let at = self.innermost(&name, scope_end);
            self.counters[at].value = value;
        }
    }

    fn innermost(&mut self, name: &str, scope_end: ElementId) -> usize {
        if let Some(at) = self.counters.iter().rposition(|k| k.name == name) {
            return at;
        }
        self.counters.push(Counter { name: name.to_string(), scope_end, value: 0, step: 1 });
        self.counters.len() - 1
    }

    /// A list's list-item counter reset (HTML's `ol start` and `reversed`), in place of one of the same scope.
    fn reset_list_item(&mut self, element: ElementId, tag: &str) {
        let e = &self.dom[element];
        let reversed = tag == "ol" && e.has_attr("reversed");
        let items = if reversed { self.dom.elements(element).filter(|&k| self.dom[k].tag == "li").count() as i32 } else { 0 };
        let start = match e.attr("start").filter(|_| tag == "ol").and_then(|s| signed(s.trim())) {
            Some(s) => s,
            None if reversed => items,
            None => 1,
        };
        let scope = e.parent.unwrap_or(element);
        let value = if reversed { start.wrapping_add(1) } else { start.wrapping_sub(1) };
        self.reset_counter("list-item".into(), scope, Some(element), value, if reversed { -1 } else { 1 });
    }

    /// The list-item counter (CSS Lists 3 §4.5, HTML's `ol start`, `reversed` and `li value`): a list resets it (unless its
    /// own counter-reset names it), a list item steps it (unless its own counter-increment names it) and a value sets it.
    /// A list item's number, for its marker; None for anything else.
    pub(crate) fn list_item_counters(&mut self, element: ElementId, c: &Computed) -> Option<i32> {
        let tag = self.dom[element].tag.clone();
        if matches!(tag.as_str(), "ol" | "ul" | "menu" | "dir") && c.display != "none" && !names(c.counter_reset.as_deref(), "list-item") {
            self.reset_list_item(element, &tag);
        }
        if c.display != "list-item" {
            return None;
        }
        let parent = self.dom[element].parent;
        let at = self.innermost("list-item", parent.unwrap_or(element));
        if !names(c.counter_increment.as_deref(), "list-item") {
            self.counters[at].value = self.counters[at].value.wrapping_add(self.counters[at].step);
        }
        if parent.is_some_and(|p| self.dom[p].tag == "ol")
            && let Some(set) = self.dom[element].attr("value").and_then(|v| signed(v.trim()))
        {
            self.counters[at].value = set;
        }
        Some(self.counters[at].value)
    }

    /// A list item's marker (CSS Lists 3 §3, as Chromium lays out `::marker`), in the item's font and colour (its `::marker`
    /// rules over them): its number's text in its counter style with ". " after it, a string type or a `::marker` content
    /// as it is, or a disc, a circle or a square drawn as Chromium draws them (a shape as wide as two thirds of the font's
    /// ascent, plus one, halved; three halves of the rest of the ascent under the line's top). Outside, an inline-block of
    /// no advance: a symbol starts two thirds of the ascent and 7 pixels before the item's content edge, a text ends at it;
    /// inside, the first box of the item's line (a symbol then takes two thirds of the ascent and 13 pixels). None when it
    /// has none (list-style-type: none, a type not known here: reported). The C# `Marker`. A summary's triangle:
    /// `disclosure_marker`.
    pub(crate) fn marker(&mut self, element: ElementId, c: &Computed, number: i32, sink: &mut HashSet<String>) -> Option<NodeId> {
        let mut p = Computed::inherit(c);
        let content = self.marker_rules(element, c, &mut p, sink)?;
        let ty = c.list_style_type.clone();
        if !p.visible || content.is_none() && ty == "none" && c.list_style_image.is_none() {
            return None;
        }
        // Chromium's ::marker: white-space: pre, not selected with the text.
        p.white_space = "pre".into();
        p.selectable = false;
        p.text_align = "start".into();
        let face = self.face_of(&p);
        let size = p.font_size;
        let rtl = c.direction == "rtl";
        let inside = c.list_inside;
        // An image (list-style-image, 1cd87641), at its natural size on the baseline, 7 px before the content edge outside,
        // 7 px before the text inside (Edge 158); its type's marker while its size is not known.
        if content.is_none()
            && let Some(source) = c.list_style_image.as_deref()
            && let Some(address) = self.options.resolve_image.as_ref().and_then(|f| f(source))
            && let Some((w, h)) = self.options.image_size.as_ref().and_then(|f| f(source)).filter(|&(w, h)| w > 0.0 && h > 0.0)
        {
            return Some(self.image_marker(&address, (w, h), 7.0, inside, rtl, p.group_opacity()));
        }
        if content.is_none() && matches!(ty.as_str(), "disclosure-open" | "disclosure-closed") {
            return Some(self.disclosure_marker(ty == "disclosure-open", &p, inside, rtl));
        }
        if content.is_none() && matches!(ty.as_str(), "disc" | "circle" | "square") {
            let scale = lilyframe_truetype::screen_scale();
            let ascent = (self.options.font_ascent.as_ref().and_then(|f| f(&face, size)).unwrap_or(size * 0.9) * scale).round() as i32;
            let color = super::build::fade(p.color, p.group_opacity());
            return Some(self.shape_marker(&ty, ascent, inside, rtl, color));
        }
        let text = match content {
            Some(text) => Some(text),
            None if ty.len() > 1 && ty.starts_with(['"', '\'']) => Some(unquoted(&ty)),
            // A counter style's representation inside its prefix and suffix (". " for the predefined ones, a page's
            // @counter-style its own).
            None => {
                self.counter_read(element, "list-item");
                self.represent(number, &ty, 0).map(|counted| counted.prefix + &counted.text + &counted.suffix)
            }
        };
        let Some(text) = text else {
            sink.insert(format!("list-style-type: {ty}"));
            return None;
        };
        if text.is_empty() {
            return None;
        }
        Some(self.text_marker(&text, &p, &face, inside, rtl))
    }

    /// A marker's text (see `marker`): outside, an inline-block of no advance whose text ends at the item's content edge;
    /// inside, the first box of the item's line.
    fn text_marker(&mut self, text: &str, p: &Computed, face: &str, inside: bool, rtl: bool) -> NodeId {
        let size = p.font_size;
        let text_width = self.width_of(face, size, text, p).unwrap_or(text.encode_utf16().count() as f64 * size / 2.0);
        let hang = if inside { 0.0 } else { -text_width };
        let style = UiStyle {
            display: UiDisplay::InlineBlock,
            width: if inside { UiLength::Auto } else { UiLength::Points(text_width) },
            margin: UiEdgeLengths::new(UiLength::Points(if rtl { 0.0 } else { hang }), UiLength::Points(0.0), UiLength::Points(if rtl { hang } else { 0.0 }), UiLength::Points(0.0)),
            text_align: UiTextAlign::Start,
            ..UiStyle::initial()
        };
        let mut node = Node::new(style);
        node.name = Some(shared_name("::marker"));
        node.strut = Some(self.strut_of(p).into());
        node.selectable = false;
        let node = self.tree.add_node(node);
        let leaf = self.text_leaf(text, p);
        self.tree.add(node, &[leaf]);
        node
    }

    /// A disc, circle or square marker as Chromium draws it (see `marker`): a shape as wide as two thirds of the font's
    /// `ascent`, plus one, halved; three halves of the rest of the ascent under the line's top. All of it in the screen's
    /// pixels, the ascent given in them, as Chromium lays its pages out: on a screen of two a CSS pixel a disc is half a
    /// pixel finer and nearer its text, a circle's ring half a pixel thick.
    fn shape_marker(&mut self, ty: &str, ascent: i32, inside: bool, rtl: bool, color: u32) -> NodeId {
        let offset = ascent * 2 / 3;
        let width = (offset + 1) / 2;
        let below = 3 * (ascent - offset) / 2;
        // Its start and the room it takes on the line (none outside), its bottom margin putting it on the baseline.
        let pixel = 1.0 / lilyframe_truetype::screen_scale();
        let start = if inside { 0.0 } else { -f64::from(offset + 7) * pixel };
        let advance = if inside { f64::from(offset + 13) * pixel } else { 0.0 };
        let bottom = f64::from(ascent - below - width) * pixel;
        // A circle: a ring of a pixel about the square's edge, where Chromium strokes it (half a pixel off the grid: the
        // host draws a marker unsnapped).
        let ring = ty == "circle";
        let (side, grown) = if ring { (f64::from(width + 1) * pixel, 0.5 * pixel) } else { (f64::from(width) * pixel, 0.0) };
        let before = start - grown;
        let after = advance - start - side + grown;
        let (left, right) = if rtl { (after, before) } else { (before, after) };
        let mut shape = UiStyle {
            display: UiDisplay::InlineBlock,
            width: UiLength::Points(side),
            height: UiLength::Points(side),
            margin: UiEdgeLengths::new(UiLength::Points(left), UiLength::Points(0.0), UiLength::Points(right), UiLength::Points(bottom - grown)),
            rgba: color,
            radii: if ty == "square" { UiCorners::default() } else { UiCorners::All(side / 2.0) },
            ..UiStyle::initial()
        };
        if ring {
            // Its border of a pixel inside its side, in its colour, and nothing filled.
            (shape.width, shape.height) = (UiLength::Points(side - 2.0 * pixel), UiLength::Points(side - 2.0 * pixel));
            (shape.rgba, shape.border, shape.border_rgba) = (0, UiEdges::new(pixel, pixel, pixel, pixel), color);
        }
        let mut node = Node::new(shape);
        node.name = Some(shared_name("::marker"));
        node.selectable = false;
        self.tree.add_node(node)
    }

    /// A `disclosure-open` or `disclosure-closed` marker (a summary's) as Chromium draws it: a triangle down, or along
    /// the line, in a square of 0.66em on the baseline, 0.4em before the text inside, 8 px before the content edge
    /// outside. (Chromium 152, whose lengths are whole 64ths of a pixel.)
    fn disclosure_marker(&mut self, open: bool, p: &Computed, inside: bool, rtl: bool) -> NodeId {
        let em = |part: f64| (p.font_size * part * 64.0).floor() / 64.0;
        let path = match (open, rtl) {
            (true, _) => "M0 7 50 93 100 7Z",
            (false, false) => "M0 0 86 50 0 100Z",
            (false, true) => "M100 0 14 50 100 100Z",
        };
        let picture = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 100 100\"><path d=\"{path}\" fill=\"#{:06x}\" fill-opacity=\"{}\"/></svg>",
            p.color >> 8,
            f64::from(p.color & 0xFF) / 255.0
        );
        let address = format!("data:image/svg+xml,{}", super::compute::escape_data_string(&picture));
        let side = em(0.66);
        self.image_marker(&address, (side, side), if inside { em(0.4) } else { 8.0 }, inside, rtl, p.group_opacity())
    }

    /// A list-style-image marker: at its natural `size` on the baseline, `gap` (7 px, Edge 158) before the content edge
    /// outside, before the text inside, faded by `alpha`.
    fn image_marker(&mut self, address: &str, size: (f64, f64), gap: f64, inside: bool, rtl: bool, alpha: f64) -> NodeId {
        let (w, h) = size;
        let start = if inside { 0.0 } else { -(w + gap) };
        let picture = UiStyle {
            display: UiDisplay::InlineBlock,
            width: UiLength::Points(w),
            height: UiLength::Points(h),
            margin: UiEdgeLengths::new(
                UiLength::Points(if rtl { gap } else { start }),
                UiLength::Points(0.0),
                UiLength::Points(if rtl { start } else { gap }),
                UiLength::Points(0.0),
            ),
            rgba: super::build::FILL_MARKER,
            ..UiStyle::initial()
        };
        let mut node = Node::new(picture);
        node.name = Some(shared_name("::marker"));
        node.selectable = false;
        let mut image = crate::node::Image::new(address);
        image.is_background = true;
        image.size = "100% 100%".into();
        image.repeat = "no-repeat".into();
        image.alpha = alpha;
        node.background = Some(Box::new(image));
        self.tree.add_node(node)
    }

    /// An item's `::marker` rules applied over `p`: its content (None for normal), or None when it has none (`content:
    /// none`, or a content not readable).
    fn marker_rules(&mut self, element: ElementId, c: &Computed, p: &mut Computed, sink: &mut HashSet<String>) -> Option<Option<String>> {
        let declarations: Vec<Declaration> = match self.pseudo_of.get(&element) {
            Some(all) => all.iter().filter(|d| d.0 == "marker").map(|d| (*d.1.declaration).clone()).collect(),
            None => Vec::new(),
        };
        if declarations.is_empty() {
            return Some(None);
        }
        let mut ignored = HashSet::new();
        let mut not_drawn = HashSet::new();
        let expanded = expand(declarations.iter().cloned().map(Rc::new), &mut ignored, &mut self.warnings);
        self.apply_declarations(p, c, &expanded, &mut ignored, &mut not_drawn, false);
        let Some(given) = declarations.iter().rev().find(|d| d.property == "content") else { return Some(None) };
        let value = given.value.trim();
        if matches!(lower_invariant(value).as_str(), "normal" | "initial" | "unset" | "inherit") {
            return Some(None);
        }
        if value.eq_ignore_ascii_case("none") {
            return None;
        }
        Some(Some(self.content(element, p, value, sink, None)?))
    }

    /// `node` inserted at `at` among the element's `children` (owner None), or among `owner`'s.
    fn insert_child(&mut self, owner: Option<NodeId>, at: usize, node: NodeId, children: &mut Vec<NodeId>) {
        match owner {
            None => children.insert(at, node),
            Some(o) => {
                self.tree[node].parent = Some(o);
                self.tree[o].children.insert(at, node);
            }
        }
    }

    /// A marker in its item's first line: before the first in-flow box of the item's lines, or of its first block's when
    /// the line is there (`li > p`, a nested list), white space at the line's start left before it and out of its first
    /// text; inside, before the first in-flow box of the item itself (a block after it then comes on a line of its own).
    /// False when that line is not a block's lines (a flex, a grid, a table or a replaced box first). The C# `PlaceMarker`.
    pub(crate) fn place_marker(&mut self, marker: NodeId, children: &mut Vec<NodeId>, inside: bool) -> bool {
        let mut owner: Option<NodeId> = None;
        loop {
            let list: Vec<NodeId> = match owner {
                None => children.clone(),
                Some(o) => self.tree[o].children.clone(),
            };
            let at = list.iter().position(|&n| in_line_flow(&self.tree[n])).unwrap_or(list.len());
            let first = list.get(at).copied();
            // An outside marker goes in the first line of a block that begins an inline box at the item's start, as
            // in a block child's (Chromium 158 puts it in the block-in-inline's first line: WPT css-lists
            // `outside-marker-with-block-in-nested-inline`, the marker beside "xx", not on a line of its own).
            // A block without lines there (a picture) has no line to take it.
            match first.filter(|_| !inside).and_then(|f| self.block_starting_inline(f)) {
                Some(Ok(block)) => {
                    owner = Some(block);
                    continue;
                }
                Some(Err(())) => return false,
                None => {}
            }
            let in_line = first.is_none_or(|f| on_line(&self.tree[f]));
            let block = first.is_some_and(|f| plain_block(&self.tree[f]));
            if in_line || inside {
                if let Some(f) = first
                    && collapses(&self.tree[f])
                {
                    trim_line_start(&mut self.tree[f]);
                }
                self.insert_child(owner, at, marker, children);
                return true;
            }
            if !block {
                return false;
            }
            owner = first;
        }
    }

    /// The block that begins inline box `node` (through the inline boxes that begin it), nothing else on a line before
    /// it: Ok when it is a block container of lines, Err for another block-level box.
    fn block_starting_inline(&self, node: NodeId) -> Option<Result<NodeId, ()>> {
        let mut at = node;
        for _ in 0..64 {
            if !plain_inline(&self.tree[at]) {
                return None;
            }
            let first = self.tree[at].children.iter().copied().find(|&k| in_line_flow(&self.tree[k]))?;
            if plain_block(&self.tree[first]) {
                return Some(Ok(first));
            }
            if !on_line(&self.tree[first]) {
                return Some(Err(()));
            }
            at = first;
        }
        None
    }

    /// What the first child built of `open` in its lines must be built for: this element's own marker or first letter, or
    /// one of an element above whose first line it is in (`entered`). No once one of its boxes begins the line.
    pub(super) fn starts_line(&self, open: &super::build::Open, entered: FirstLine) -> FirstLine {
        let line = if self.has_first_letter(open.element) || entered == FirstLine::Letter && entered.goes_in(&self.tree[open.node]) {
            FirstLine::Letter
        } else if open.list_item && !open.c.list_inside || entered.goes_in(&self.tree[open.node]) {
            FirstLine::Marker
        } else {
            FirstLine::No
        };
        if open.children.iter().any(|&n| in_line_flow(&self.tree[n])) { FirstLine::No } else { line }
    }

    /// The outermost element above a node whose marker, or first letter, is in the node: put there once the element's
    /// children were built (`place_marker`, `first_letter`), it is no part of what the node's own element builds.
    pub(super) fn line_owner(&self, node: NodeId) -> Option<ElementId> {
        let first_of = |n: NodeId| {
            let kids = self.tree[n].children.iter().copied();
            kids.filter(|&k| self.tree[k].name.as_deref() != Some("::marker")).find(|&k| in_line_flow(&self.tree[k]) || self.is_letter(k))
        };
        // The line's start, from the node down: whether a marker or a letter is there.
        let mut at = node;
        while !self.tree[at].children.iter().any(|&k| self.is_letter(k) || self.tree[k].name.as_deref() == Some("::marker")) {
            at = first_of(at).filter(|&k| FirstLine::Letter.goes_in(&self.tree[k]))?;
        }
        // From the node up, as long as it begins the line.
        let (mut owner, mut at) = (None, node);
        while let Some(p) = self.tree[at].parent.filter(|&p| first_of(p) == Some(at)) {
            if let Some(e) = self.element_of.get(&p).filter(|e| self.line_starts.contains(e)) {
                owner = Some(e);
            }
            if !FirstLine::Letter.goes_in(&self.tree[p]) {
                break;
            }
            at = p;
        }
        owner
    }

    /// Whether the element just computed has `::first-letter` rules.
    pub(super) fn has_first_letter(&self, element: ElementId) -> bool {
        self.pseudo_of.get(&element).is_some_and(|all| all.iter().any(|d| d.0 == "first-letter"))
    }

    fn is_letter(&self, n: NodeId) -> bool {
        self.tree[n].name.as_deref() == Some("::first-letter")
    }

    /// A `::first-letter` box holding `letter`, styled by its `declarations` over what it inherits from `c` (a float makes
    /// it a drop cap, else it is inline); whether it floats. Its reasons go to `sink` and `not_drawn`.
    fn first_letter_box(&mut self, c: &Computed, declarations: Vec<Declaration>, letter: &str, sink: &mut HashSet<String>, not_drawn: &mut HashSet<String>) -> (NodeId, bool) {
        let mut p = Computed::inherit(c);
        let expanded = expand(declarations.into_iter().map(Rc::new), sink, &mut self.warnings);
        self.apply_declarations(&mut p, c, &expanded, sink, not_drawn, false);
        let best_effort = self.options.best_effort;
        let mut style = self.finish(&mut p, c, false, "::first-letter", sink, best_effort);
        // Not floated, it is an inline box of the line (its display is not its own to choose).
        if style.float == UiFloat::None {
            style.display = UiDisplay::Inline;
        }
        let backdrop = self.backdrop(&p, not_drawn);
        self.finish_paint(&mut style, &p, not_drawn, backdrop.is_some());
        let floated = style.float != UiFloat::None;
        // initial-letter (document ABI 48, float_side's bits 8 to 31): on a letter that does not float.
        if let (Some((size, sink_by)), false) = (p.initial_letter, floated) {
            style.float = UiFloat(
                style.float.0 | u32::from(size) << lot48::INITIAL_LETTER_SIZE_SHIFT | u32::from(sink_by) << lot48::INITIAL_LETTER_SINK_SHIFT,
            );
        }
        // A stacking context the core does not see, as an element's (document ABI 45).
        let below_one = p.opacity * p.filter.as_ref().map_or(1.0, |f| f.opacity) < 1.0;
        if super::finish::stacking_context(&p, &style, below_one) {
            style.paint_flags = UiPaintFlags(style.paint_flags.0 | UiPaintFlags::StackingContext.0);
        }
        let mut node = Node::new(style);
        node.name = Some(shared_name("::first-letter"));
        node.background = backdrop.map(Box::new);
        node.radii_percent = crate::node::boxed_corners(p.radii_percent);
        node.radii_y_percent = crate::node::boxed_corners(p.radii_y_percent);
        node.strut = Some(self.strut_of(&p).into());
        let boxed = self.tree.add_node(node);
        let letter = self.text_leaf(letter, &p);
        self.tree.add(boxed, &[letter]);
        (boxed, floated)
    }

    /// `::first-letter` (CSS Pseudo-Elements 4 §2.3; the C# host's FirstLetter, c3519fa1): the first letter of the element's
    /// first line, with the punctuation before it, in a box of its own styled by the element's `::first-letter` rules
    /// over what it inherits (a float makes it a drop cap beside the lines, else it stays inline). Its text is the
    /// element's own or its first block's, through inline boxes, white space at the line's start passed over; nothing
    /// when the line starts with something else (an image, a flex box). The reasons are returned (marked with the
    /// pseudo-element).
    pub(crate) fn first_letter(&mut self, element: ElementId, c: &Computed, children: &mut Vec<NodeId>) -> Option<Vec<String>> {
        let declarations: Vec<Declaration> = self
            .pseudo_of
            .get(&element)?
            .iter()
            .filter(|d| d.0 == "first-letter")
            .map(|d| (*d.1.declaration).clone())
            .collect();
        if declarations.is_empty() {
            return None;
        }
        // The first text of the first line: where it is, in whom; where a float goes (in the block whose line it is,
        // before the inline box the letter is in).
        let (mut owner, mut leaf, mut at): (Option<NodeId>, Option<NodeId>, usize) = (None, None, 0);
        let mut block: Option<(Option<NodeId>, usize)> = None;
        while leaf.is_none() {
            let list: Vec<NodeId> = match owner {
                None => children.clone(),
                Some(o) => self.tree[o].children.clone(),
            };
            let found = list.iter().enumerate().find(|&(_, &n)| {
                let node = &self.tree[n];
                !(node.name.as_deref() == Some("::marker")
                    || matches!(node.style.position, UiPosition::Absolute | UiPosition::Fixed)
                    || node.style.floats()
                    || node.style.display == UiDisplay::None
                    || node.text.as_deref().is_some_and(is_collapsible))
            });
            let (index, &first) = found?;
            let node = &self.tree[first];
            if node.text.is_some() {
                (leaf, at) = (Some(first), index);
            } else if node.image.is_none()
                && node.natural.is_none()
                && node.control == Control::None
                && node.field.is_none()
                && matches!(node.style.display, UiDisplay::Inline | UiDisplay::Block | UiDisplay::FlowRoot)
            {
                if node.style.display == UiDisplay::Inline {
                    block.get_or_insert((owner, index));
                } else {
                    block = None;
                }
                owner = Some(first);
            } else {
                return None;
            }
        }
        let leaf = leaf?;
        // Its letter: the punctuation before the first letter or digit, that one with its marks.
        // (A text its face lacks characters of is cut in runs, `text_leaf_split`: the one text all the same.)
        let runs: Vec<NodeId> = match owner {
            Some(o) if self.tree[o].name.as_deref() == Some("#text-runs") => self.tree[o].children[at..].to_vec(),
            _ => vec![leaf],
        };
        let whole: String = runs.iter().filter_map(|&run| self.tree[run].text.as_deref()).collect();
        let text = whole.trim_start_matches([' ', '\t', '\n', '\r', '\x0C']);
        let end = first_letter_end(text)?;
        let mut sink = HashSet::new();
        let mut not_drawn = HashSet::new();
        let (boxed, floated) = self.first_letter_box(c, declarations, &text[..end], &mut sink, &mut not_drawn);
        let mut taken = whole.len() - text.len() + end;
        for run in runs {
            let own = self.tree[run].text.as_deref().unwrap_or("");
            let here = taken.min(own.len());
            let rest = own[here..].to_string();
            self.tree[run].text = Some(rest);
            taken -= here;
            if taken == 0 {
                break;
            }
        }
        // A floated letter in the block itself (a float in an inline box keeps no line beside it), an inline one in its
        // text's box.
        let (into, place) = match block {
            Some(outer) if floated => outer,
            _ => (owner, at),
        };
        self.insert_child(into, place, boxed, children);
        sink.extend(not_drawn);
        let mut reasons: Vec<String> = sink.into_iter().map(|reason| format!("{reason} (::first-letter)")).collect();
        reasons.sort();
        Some(reasons)
    }

    /// counter(name[, style]) or counters(name, "separator"[, style]): the counters in scope; None when not readable.
    fn counter_function(&self, token: &str) -> Option<String> {
        let open = token.find('(')?;
        let all = token[..open].eq_ignore_ascii_case("counters");
        let args = function_arguments(token, open);
        let (min, max) = if all { (2, 3) } else { (1, 2) };
        if args.len() < min || args.len() > max || args[0].is_empty() {
            return None;
        }
        let name = &args[0];
        let mut separator = String::new();
        if all {
            let a = args[1].as_bytes();
            if a.len() < 2 || (a[0] != b'"' && a[0] != b'\'') {
                return None;
            }
            read_string(&args[1], 0, &mut separator);
        }
        // Its style, after the name (and the separator): decimal when it names none.
        let style = lower_invariant(args.get(if all { 2 } else { 1 }).map_or("decimal", String::as_str));
        // (Chromium has no `symbols()`: the declaration is invalid.)
        if style.contains('(') {
            return None;
        }
        let mut values: Vec<i32> = self.counters.iter().filter(|k| k.name == *name).map(|k| k.value).collect();
        if values.is_empty() {
            values.push(0);
        }
        if !all {
            values = vec![*values.last().unwrap()];
        }
        let mut texts = Vec::new();
        for v in values {
            texts.push(self.represent(v, &style, 0)?.text);
        }
        Some(texts.join(&separator))
    }

    /// `open-quote`, `close-quote` and the two that write nothing (CSS Generated Content 3 §3.2): the mark for how many
    /// quotations are open there, in the page's order. How many is kept as a counter of the root's, of a name no page
    /// can write: a change counts them again as it does the page's own.
    fn quote_mark(&mut self, element: ElementId, c: &Computed, token: &str, text: &mut String) {
        const DEPTH: &str = "\u{1}quotes";
        let mut root = element;
        while let Some(parent) = self.dom[root].parent {
            root = parent;
        }
        let at = self.innermost(DEPTH, root);
        let depth = self.counters[at].value;
        let opens = token.ends_with("open-quote");
        // (A close with no quotation open writes nothing and closes none.)
        if !opens && depth == 0 {
            return;
        }
        let depth = if opens { depth } else { depth - 1 };
        self.counters[at].value = if opens { depth + 1 } else { depth };
        if token.starts_with("no-") {
            return;
        }
        self.counter_read(element, DEPTH);
        let mark = 2 * depth as usize + usize::from(!opens);
        match c.text_other.get("quotes").map(String::as_str) {
            None => {
                // auto: the marks of the language around the element.
                let mut around = self.dom[element].parent;
                let language = loop {
                    let Some(e) = around else { break "" };
                    if let Some(lang) = self.dom[e].attr("lang").or_else(|| self.dom[e].attr("xml:lang")) {
                        break lang;
                    }
                    around = self.dom[e].parent;
                };
                text.push(language_quotes(language)[mark.min(2 + usize::from(!opens))]);
            }
            Some("none") => {}
            Some(written) => {
                let mut marks: Vec<String> = Vec::new();
                let mut i = 0;
                while i < written.len() {
                    if matches!(written.as_bytes()[i], b'"' | b'\'') {
                        let mut one = String::new();
                        i = read_string(written, i, &mut one);
                        marks.push(one);
                    } else {
                        i += 1;
                    }
                }
                let pairs = marks.len() / 2;
                if pairs > 0 {
                    text.push_str(&marks[2 * (depth as usize).min(pairs - 1) + usize::from(!opens)]);
                }
            }
        }
    }

    /// A token of a `content` value other than a string, added to its `text`: an `attr()`, a counter, a `url()` image
    /// (see `content`); anything else reported.
    fn content_token(&mut self, element: ElementId, c: &Computed, token: &str, text: &mut String, sink: &mut HashSet<String>, images: Option<&mut Vec<(usize, String)>>) {
        let lower = lower_invariant(token);
        if lower.starts_with("attr(") && lower.ends_with(')') {
            let name = lower[5..lower.len() - 1].trim().split([' ', ',']).next().unwrap_or("").to_string();
            text.push_str(self.dom[element].attr(&name).unwrap_or(""));
        } else if (lower.starts_with("counter(") || lower.starts_with("counters(")) && lower.ends_with(')') && self.counter_function(token).is_some() {
            text.push_str(&self.counter_function(token).unwrap());
            let name = token[token.find('(').map_or(0, |i| i + 1)..token.len() - 1].split(',').next().unwrap_or("").trim().to_string();
            self.counter_read(element, &name);
        } else if matches!(lower.as_str(), "open-quote" | "close-quote" | "no-open-quote" | "no-close-quote") {
            self.quote_mark(element, c, &lower, text);
        } else if let Some(images) = images
            && lower.starts_with("url(")
            && lower.ends_with(')')
            && let Some(source) = super::paint::url(token, sink)
            && self.options.resolve_image.as_ref().and_then(|r| r(&source)).is_some()
            && self.options.image_size.as_ref().and_then(|f| f(&source)).is_some_and(|(w, h)| w > 0.0 && h > 0.0)
        {
            images.push((text.len(), source));
        } else {
            let shown = match lower.find('(') {
                Some(p) => format!("{}…)", &lower[..p + 1]),
                None => lower.clone(),
            };
            sink.insert(format!("generated content: {shown}"));
        }
    }

    /// The text of a `content` value: its strings, `attr()`s and counters, in order; its `url()` images, where `images`
    /// is given and their size is known, as places in that text (byte offsets); what else it holds is refused.
    pub(crate) fn content(
        &mut self,
        element: ElementId,
        c: &Computed,
        value: &str,
        sink: &mut HashSet<String>,
        mut images: Option<&mut Vec<(usize, String)>>,
    ) -> Option<String> {
        let b = value.as_bytes();
        let mut text = String::new();
        let mut i = 0;
        while i < b.len() {
            let ch = value[i..].chars().next().unwrap();
            if ch.is_whitespace() {
                i += ch.len_utf8();
                continue;
            }
            if ch == '"' || ch == '\'' {
                i = read_string(value, i, &mut text);
                continue;
            }
            let end = content_token_end(value, i);
            self.content_token(element, c, &value[i..end], &mut text, sink, images.as_deref_mut());
            i = end;
        }
        Some(text)
    }
}

/// The quotation marks of `quotes: auto` in a language (a BCP 47 tag), an outer quotation's and an inner one's: the
/// CLDR's, as Blink has them (`layout_quote.cc`); English's for a language it does not list.
fn language_quotes(language: &str) -> [char; 4] {
    let lower = lower_invariant(language).replace('_', "-");
    match lower.as_str() {
        "de-ch" | "fr-ch" | "it-ch" => return ['«', '»', '‹', '›'],
        "pt-pt" => return ['«', '»', '“', '”'],
        _ if lower.starts_with("zh-hant") || matches!(lower.as_str(), "zh-tw" | "zh-hk" | "zh-mo") => return ['「', '」', '『', '』'],
        _ => {}
    }
    match lower.split('-').next().unwrap_or("") {
        "ja" => ['「', '」', '『', '』'],
        "fr" | "hy" | "nn" | "sg" => ['«', '»', '«', '»'],
        "am" | "br" | "dyo" | "fa" | "gsw" | "rm" | "tzm" | "ti" => ['«', '»', '‹', '›'],
        "az" | "bas" | "el" | "es" | "ewo" | "it" | "shi" | "zgh" => ['«', '»', '“', '”'],
        "mg" | "bm" | "dua" | "nmg" | "rn" => ['«', '»', '“', '”'],
        "nb" | "no" => ['«', '»', '‘', '’'],
        "be" | "ru" | "uk" | "sah" => ['«', '»', '„', '“'],
        "ca" => ['«', '»', '“', '”'],
        "cs" | "de" | "dsb" | "hr" | "hsb" | "is" | "lb" | "mk" | "sk" | "sl" | "et" => ['„', '“', '‚', '‘'],
        "bg" | "lt" => ['„', '“', '„', '“'],
        "agq" | "ff" | "sq" | "sr" => ['„', '”', '‚', '’'],
        "pl" | "ro" => ['„', '”', '«', '»'],
        "hu" => ['„', '”', '»', '«'],
        "ka" => ['„', '“', '«', '»'],
        "fi" | "sv" | "lg" | "sn" => ['”', '”', '’', '’'],
        "ar" | "ur" => ['”', '“', '’', '‘'],
        "he" => ['”', '”', '’', '’'],
        "cy" => ['‘', '’', '“', '”'],
        _ => ['“', '”', '‘', '’'],
    }
}

/// Whether a counter list names `name`.
fn names(list: Option<&str>, name: &str) -> bool {
    counter_pairs(list, 0).iter().any(|p| p.0 == name)
}

/// A CSS string's text, its escapes read.
fn unquoted(value: &str) -> String {
    let mut text = String::new();
    read_string(value, 0, &mut text);
    text
}

/// Whether a box is in its line's flow for a marker: not out of flow, floated or not displayed, and not white space that
/// collapses.
pub(super) fn in_line_flow(n: &Node) -> bool {
    !(matches!(n.style.position, UiPosition::Absolute | UiPosition::Fixed) || n.style.floats() || n.style.display == UiDisplay::None)
        && !(n.text.as_deref().is_some_and(is_collapsible) && collapses(n))
}

/// Whether a box is on a line: a text, a line break or an inline-level box.
fn on_line(n: &Node) -> bool {
    n.text.is_some()
        || n.line_break
        || matches!(n.style.display, UiDisplay::Inline | UiDisplay::InlineBlock | UiDisplay::InlineFlex | UiDisplay::InlineGrid | UiDisplay::InlineTable)
}

/// Whether a box is a block container of lines: a block or a flow root that is no text, picture, control or field.
pub(super) fn plain_block(n: &Node) -> bool {
    matches!(n.style.display, UiDisplay::Block | UiDisplay::FlowRoot) && holds_boxes(n)
}

/// Whether a box is an inline box with what is in it, not a text, a picture or a control.
pub(super) fn plain_inline(n: &Node) -> bool {
    n.style.display == UiDisplay::Inline && holds_boxes(n)
}

/// Whether a node is a box around others: no text, picture, control or field.
fn holds_boxes(n: &Node) -> bool {
    n.text.is_none()
        && n.image.is_none()
        && n.natural.is_none()
        && n.control == Control::None
        && n.field.is_none()
}

/// A text leaf's white space at its line's start removed.
fn trim_line_start(leaf: &mut Node) {
    if let Some(text) = leaf.text.as_mut() {
        let trimmed = text.trim_start_matches([' ', '\t', '\n', '\r', '\x0C']);
        if trimmed.len() != text.len() {
            *text = trimmed.to_string();
        }
    }
}

/// Where a text's first letter ends: the punctuation before its first letter or digit, that one with its marks; None
/// when the text does not start so or the letter would be all of it.
fn first_letter_end(text: &str) -> Option<usize> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut k = 0;
    while k < chars.len() && crate::unicode_classes::is_punctuation(chars[k].1) {
        k += 1;
    }
    if k >= chars.len() || !crate::unicode_classes::is_letter_or_digit(chars[k].1) {
        return None;
    }
    k += 1;
    while k < chars.len() && crate::unicode_classes::is_combining_mark(chars[k].1) {
        k += 1;
    }
    chars.get(k).map(|&(at, _)| at)
}

/// Whether a generated box shows its text and images: a table column shows no content, nor does a column group but its
/// columns (Blink's LayoutTableColumn::IsChildAllowed; Chromium 152, WPT CSS2 `after-content-display-012`).
fn shows_content(node: &Node) -> bool {
    !matches!(node.style.display, UiDisplay::TableColumn | UiDisplay::TableColumnGroup)
}

/// Whether a pseudo-element's declarations make it a table (its last display).
fn displays_table(declarations: &[Rc<Declaration>]) -> bool {
    declarations.iter().rev().find(|d| d.property == "display").map(|d| lower_invariant(d.value.trim())).as_deref() == Some("table")
}

/// A box faded as a whole (its opacity, and its filter's opacity(), below 1): its group opacity, `p`'s opacity set to 1.
fn fade_as_group(p: &mut Computed) -> Option<f64> {
    let filter_opacity = p.filter.as_ref().map_or(1.0, |f| f.opacity);
    if p.opacity * filter_opacity < 1.0 {
        let group = p.opacity * filter_opacity;
        p.opacity = 1.0;
        return Some(group);
    }
    None
}

/// decimal-leading-zero: a 0 before a single digit (after the sign).
fn leading_zero(n: i32) -> String {
    match n {
        -9..=-1 => format!("-0{}", -n),
        0..=9 => format!("0{n}"),
        _ => n.to_string(),
    }
}

/// A number in roman numerals from 1 to 3999, in decimal otherwise.
fn roman_or_decimal(n: i32, lower: bool) -> String {
    match n {
        1..=3999 if lower => roman(n).lower_invariant(),
        1..=3999 => roman(n),
        _ => n.to_string(),
    }
}

/// A number in an alphabetic system from 1, in decimal otherwise.
fn alphabetic_or_decimal(n: i32, letters: &str) -> String {
    if n >= 1 { alphabetic(n, letters) } else { n.to_string() }
}

/// Where a token of a `content` value starting at `i` ends: at a space or a string outside its parentheses
/// (" "counter(x)"\a0 " is three); a string inside them is passed over whole.
fn content_token_end(value: &str, i: usize) -> usize {
    let b = value.as_bytes();
    let mut end = i;
    let mut depth = 0;
    while end < b.len() {
        let c = value[end..].chars().next().unwrap();
        if depth == 0 && (c.is_whitespace() || c == '"' || c == '\'') {
            break;
        }
        if depth > 0 && (c == '"' || c == '\'') {
            end = match value[end + 1..].find(c) {
                Some(close) => end + 1 + close + 1,
                None => b.len(),
            };
            continue;
        }
        depth += match c {
            '(' => 1,
            ')' => -1,
            _ => 0,
        };
        end += c.len_utf8();
    }
    end
}

/// A function token's arguments (`open`, where its parenthesis opens; it ends with its closing one), split at the commas
/// outside nested parentheses and strings, trimmed.
fn function_arguments(token: &str, open: usize) -> Vec<String> {
    let b = token.as_bytes();
    let mut args: Vec<String> = Vec::new();
    let mut depth = 0;
    let mut start = open + 1;
    let mut i = open + 1;
    while i < b.len() - 1 {
        let ch = b[i];
        if ch == b'"' || ch == b'\'' {
            i = match b[i + 1..].iter().position(|&c| c == ch) {
                Some(e) => i + 1 + e,
                None => b.len(),
            };
            i += 1;
            continue;
        }
        depth += match ch {
            b'(' => 1,
            b')' => -1,
            _ => 0,
        };
        if ch == b',' && depth == 0 {
            args.push(token[start..i].trim().to_string());
            start = i + 1;
        }
        i += 1;
    }
    args.push(token[start.min(b.len() - 1)..b.len() - 1].trim().to_string());
    args
}

/// Whether a text leaf's white space collapses (normal, nowrap, pre-line: its spaces at a line's start go).
fn collapses(leaf: &Node) -> bool {
    matches!(leaf.style.white_space, UiWhiteSpace::Normal | UiWhiteSpace::NoWrap | UiWhiteSpace::PreLine)
}

/// "name [integer]? ..." into its pairs (the integer defaulting to `fallback`).
fn counter_pairs(value: Option<&str>, fallback: i32) -> Vec<(String, i32)> {
    let Some(value) = value else { return Vec::new() };
    let tokens: Vec<&str> = value.split([' ', '\t', '\n']).filter(|t| !t.is_empty()).collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let name = tokens[i];
        if signed(name).is_some() {
            i += 1;
            continue;
        }
        let mut amount = fallback;
        if i + 1 < tokens.len() {
            if let Some(n) = signed(tokens[i + 1]) {
                amount = n;
                i += 1;
            }
        }
        out.push((name.to_string(), amount));
        i += 1;
    }
    out
}

/// A counter's value in a counter style (CSS Counter Styles 3's predefined ones); None for a style not known here.
pub(crate) fn counter_text(n: i32, style: &str) -> Option<String> {
    Some(match style {
        "decimal" => n.to_string(),
        "decimal-leading-zero" => leading_zero(n),
        "lower-roman" | "upper-roman" => roman_or_decimal(n, style == "lower-roman"),
        "lower-alpha" | "lower-latin" => alphabetic_or_decimal(n, "abcdefghijklmnopqrstuvwxyz"),
        "upper-alpha" | "upper-latin" => alphabetic_or_decimal(n, "ABCDEFGHIJKLMNOPQRSTUVWXYZ"),
        "lower-greek" => alphabetic_or_decimal(n, "αβγδεζηθικλμνξοπρστυφχψω"),
        "disc" => "•".into(),
        "circle" => "◦".into(),
        "square" => "▪".into(),
        "disclosure-open" => "▾".into(),
        "disclosure-closed" => "▸".into(),
        "none" => String::new(),
        _ => return None,
    })
}

fn roman(mut n: i32) -> String {
    let mut s = String::new();
    for (value, digits) in [(1000, "M"), (900, "CM"), (500, "D"), (400, "CD"), (100, "C"), (90, "XC"), (50, "L"), (40, "XL"), (10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")] {
        while n >= value {
            s.push_str(digits);
            n -= value;
        }
    }
    s
}

fn alphabetic(mut n: i32, letters: &str) -> String {
    let letters: Vec<char> = letters.chars().collect();
    let mut s: Vec<char> = Vec::new();
    while n > 0 {
        n -= 1;
        s.insert(0, letters[n as usize % letters.len()]);
        n /= letters.len() as i32;
    }
    s.into_iter().collect()
}

/// A CSS string from `start` (its quote) into `text`, escapes read; the index after it.
pub fn read_string(value: &str, start: usize, text: &mut String) -> usize {
    let b = value.as_bytes();
    let quote = b[start];
    let mut i = start + 1;
    while i < b.len() && b[i] != quote {
        if b[i] != b'\\' {
            let ch = value[i..].chars().next().unwrap();
            text.push(ch);
            i += ch.len_utf8();
            continue;
        }
        i += 1;
        if i >= b.len() {
            break;
        }
        i = read_escape(value, i, text);
    }
    i + 1
}

/// A CSS escape after its backslash (at `i`, in the string) into `text`: an escaped line break (nothing), up to six hex
/// digits and a white space after them, or the character itself; the index after it.
fn read_escape(value: &str, i: usize, text: &mut String) -> usize {
    let b = value.as_bytes();
    if matches!(b[i], b'\n' | b'\r' | 0x0C) {
        return i + 1;
    }
    let mut hex = 0;
    while hex < 6 && i + hex < b.len() && b[i + hex].is_ascii_hexdigit() {
        hex += 1;
    }
    if hex == 0 {
        let ch = value[i..].chars().next().unwrap();
        text.push(ch);
        return i + ch.len_utf8();
    }
    let code = u32::from_str_radix(&value[i..i + hex], 16).unwrap_or(0);
    text.push(if code == 0 || code > 0x10FFFF || (0xD800..=0xDFFF).contains(&code) { '\u{FFFD}' } else { char::from_u32(code).unwrap() });
    let after = i + hex;
    after + value[after..].chars().next().filter(|c| c.is_whitespace()).map_or(0, char::len_utf8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_shares_what_did_not_change_and_reads_back_what_was_noted() {
        // The audit's counter-check of 2026-11-25, N5: each place of 10,000 nested lists noted its own copy of their 256
        // counters. A note keeps from the one before it the counters they start with, the values that changed, then its
        // own: read back, each is what was noted, through chains of notes and the copies between them; 1,000 places each
        // stepping the innermost of 256 counters hold about 1/16 of the copies.
        let counter = |i: usize, value: i32| Counter { name: format!("c{}", i % 3), scope_end: i, value, step: 1 };
        let mut counters: Vec<Counter> = (0..256).map(|i| counter(i, i as i32)).collect();
        let mut last = Rc::new(CountersNoted::empty());
        let mut was: Vec<Counter> = Vec::new();
        let mut noted: Vec<(Rc<CountersNoted>, Vec<Counter>)> = Vec::new();
        for step in 0..1000usize {
            match step % 50 {
                // A counter gone and another made (a list's end, the next one's start).
                7 => {
                    counters.pop();
                    counters.push(Counter { name: "list-item".into(), scope_end: 9000 + step, value: 0, step: -1 });
                }
                // An outer counter set (counter-set on an element under all of them).
                23 => counters[3].value = -(step as i32),
                _ => counters.last_mut().unwrap().value += 1,
            }
            last = Rc::new(CountersNoted::after(&last, &was, &counters));
            was.clone_from(&counters);
            noted.push((last.clone(), counters.clone()));
        }
        for (i, (note, counters)) in noted.iter().enumerate() {
            assert_eq!(&note.to_vec(), counters, "place {i}");
            assert!(note.links <= MAX_NOTE_LINKS);
        }
        let held: usize = noted.iter().map(|(note, _)| note.own.len() + note.values.len()).sum();
        assert!(held < 1000 * 256 / 10, "{held} counters held for 1,000 places of 256");
    }
}
