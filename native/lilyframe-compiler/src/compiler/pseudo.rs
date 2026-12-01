//! `::before` and `::after`, and CSS counters (the C# `HtmlCssCompiler.PseudoElements.cs`).

use crate::casing::InvariantCase;
use super::build::FILL_MARKER;
use super::compute::expand;
use super::{lower_invariant, Compilation};
use crate::computed::Computed;
use crate::css_parser::Declaration;
use crate::html::ElementId;
use crate::node::{Control, Node, NodeId};
use crate::ui::*;
use crate::values::{collapse, collapse_in_line, is_collapsible};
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
        let declarations: Vec<Declaration> = all.iter().filter(|p| p.0 == which).map(|p| (*p.1.declaration).clone()).collect();
        let content = declarations.iter().rev().find(|d| d.property == "content")?;
        let mut value = content.value.trim().to_string();
        if super::apply::has_substitution(&value) {
            value = self.substitute(&value, &c.custom, 0).unwrap_or_else(|| "none".into());
        }
        if matches!(lower_invariant(&value).as_str(), "none" | "normal" | "initial" | "unset" | "inherit" | "revert" | "revert-layer") {
            return None;
        }
        let mut sink = HashSet::new();
        let mut not_drawn = HashSet::new();
        let mut p = Computed::inherit(c);
        let expanded = expand(declarations.clone(), &mut sink, &mut self.warnings);
        // Its lengths in viewport units are its element's (a resize restyles it: h5up-forty's `width: calc(100vw + 3em)`
        // kept the width it had at the last width a media condition flipped at). The C# Generated.
        let before = std::mem::replace(&mut self.uses_viewport, false);
        self.apply_declarations(&mut p, c, &expanded, &mut sink, &mut not_drawn, false);
        if self.uses_viewport && self.options.states {
            self.viewport_elements.insert(element);
        }
        self.uses_viewport |= before;
        if p.display == "none" {
            return None;
        }
        // Its counters: ::before's now, ::after's once the element's children are done.
        let counted = value.to_ascii_lowercase().contains("counter");
        let late = which == "after";
        if !late {
            self.apply_counters(element, &p);
        }
        let mut images: Vec<(usize, String)> = Vec::new();
        let text = if late && counted { Some(String::new()) } else { self.content(element, &value, &mut sink, Some(&mut images)) };
        // A table with no content (a clearfix's " "): a box of its own formatting context, shrunk to nothing.
        let empty_table = declarations.iter().rev().find(|d| d.property == "display").map(|d| lower_invariant(d.value.trim())).as_deref()
            == Some("table")
            && collapse(text.as_deref().unwrap_or("")).is_empty()
            && images.is_empty();
        if empty_table {
            p.display = "flow-root".into();
        }
        // Its opacity, and a filter's opacity(), as an element's (build.rs): one picture faded as a whole on its node, its
        // colours compiled at opacity 1; each of them was faded apart, its text over its background showing through.
        let filter_opacity = p.filter.as_ref().map_or(1.0, |f| f.opacity);
        let mut group_opacity = None;
        if p.opacity * filter_opacity < 1.0 {
            (group_opacity, p.opacity) = (Some(p.opacity * filter_opacity), 1.0);
        }
        // An opacity below 1 (its own or a filter's opacity()): a stacking context (document ABI 45). Read before the
        // group opacity took it off p.opacity, as build.rs does with group_opacity.is_some().
        let below_one = group_opacity.is_some();
        let best_effort = self.options.best_effort;
        let mut style = self.finish(&mut p, c, false, &format!("::{which}"), &mut sink, best_effort);
        if empty_table && style.width.unit == UiLengthUnit::Auto {
            style.width = UiLength::Zero;
        }
        let backdrop = self.backdrop(&p, &mut not_drawn);
        self.finish_paint(&mut style, &p, &mut not_drawn, backdrop.is_some());
        style.text_align = super::build::text_align_of(&p);
        let shadows = super::build::shadows_of(&p);
        if shadows.is_some() && style.rgba & 0xFF == 0 {
            style.rgba = FILL_MARKER;
        }
        // A backdrop-filter on a transparent box too, as an element's: the fill command is where its layer is drawn.
        if p.backdrop_filter.is_some() && style.rgba & 0xFF == 0 {
            style.rgba = FILL_MARKER;
        }
        // A stacking context the core does not see, as an element's (document ABI 45).
        if super::finish::stacking_context(&p, &style, below_one) {
            style.paint_flags = UiPaintFlags(style.paint_flags.0 | UiPaintFlags::StackingContext.0);
        }
        let mut node = Node::new(style);
        node.name = Some(format!("::{which}"));
        node.background = backdrop.map(Box::new);
        node.shadows = shadows;
        node.radii_percent = p.radii_percent;
        node.radii_y_percent = p.radii_y_percent;
        node.z_index = p.z_index;
        // Fixed in the window, as an element's: without it the host scrolled a `body::before { position: fixed }` band
        // (a status bar's backdrop under a safe-area inset) away with the page instead of keeping it at the top.
        node.fixed = p.is_fixed;
        node.strut = Some(Box::new(self.strut_of(&p)));
        node.cursor = p.cursor.clone().unwrap_or_default();
        node.selectable = false;
        node.no_pointer = p.pointer_none || !p.visible;
        node.visibility = [crate::node::visibility_code(p.visible, p.collapsed); 2];
        node.app_region = p.app_region;
        // Its mix-blend-mode, as an element's (a duotone's tint: ::after { background: ...; mix-blend-mode: multiply }).
        node.blend = p.mix_blend;
        // Its clip-path, as an element's: VsCompiled's active tab draws its shoulder as an ::after whose shadow
        // clip-path: inset(0) cuts (it spread square past it).
        node.clip_path = p.clip_path.as_deref().cloned().map(Box::new);
        // Its group opacity and its filter, as an element's (the audit's diagnosis of VsCompiled's edges).
        node.group_opacity = group_opacity;
        node.filter = match p.filter.as_deref() {
            Some(f) if f.drawn => Some(f.to_filter(p.color).unwrap_or_default()),
            Some(f) => f.to_filter(p.color),
            None => None,
        };
        // Its backdrop-filter and background-clip, as an element's (FrogLight's clip_backdrop_blend read them on
        // elements only: a pseudo-element's were dropped).
        node.backdrop = p.backdrop_filter.as_deref().map(|f| Box::new(crate::node::Backdrop { filter: f.to_filter(p.color).unwrap_or_default(), opacity: f.opacity }));
        node.background_clip = match p.background_clip.as_deref() {
            Some("padding-box") => crate::node::BACKGROUND_CLIP_PADDING_BOX,
            Some("content-box") => crate::node::BACKGROUND_CLIP_CONTENT_BOX,
            Some("text") => crate::node::BACKGROUND_CLIP_TEXT,
            _ => crate::node::BACKGROUND_CLIP_BORDER_BOX,
        };
        let node = self.tree.add_node(node);
        // Its url() images among its text, each a box of its natural size on the baseline (Chromium's anonymous image;
        // the C# host's 72060ac9).
        let text = text.unwrap_or_default();
        let mut from = 0;
        for (at, source) in images {
            self.add_generated_text(node, &text[from..at], &p, &mut sink);
            from = at;
            let (width, height) = self.options.image_size.as_ref().and_then(|f| f(&source)).unwrap_or((0.0, 0.0));
            let address = self.options.resolve_image.as_ref().and_then(|r| r(&source)).unwrap_or_default();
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
            child.name = Some(format!("::{which} image"));
            child.selectable = false;
            child.background = Some(Box::new(image));
            let child = self.tree.add_node(child);
            self.tree.add(node, &[child]);
        }
        self.add_generated_text(node, &text[from..], &p, &mut sink);
        if late {
            self.pending_after = Some((node, p.clone(), if counted { Some(value.clone()) } else { None }));
        }
        own.extend(sink.iter().map(|reason| format!("{reason} (::{which})")));
        paint.extend(not_drawn);
        Some(node)
    }

    /// A generated box's text leaf, when its text is not empty once collapsed.
    pub(crate) fn add_generated_text(&mut self, node: NodeId, text: &str, p: &Computed, sink: &mut HashSet<String>) {
        let collapsed = collapse(text);
        if collapsed.is_empty() {
            return;
        }
        self.check_text(p, sink);
        let flows = matches!(self.tree[node].style.display, UiDisplay::Inline | UiDisplay::InlineBlock | UiDisplay::Block | UiDisplay::FlowRoot);
        let shown = if flows { collapse_in_line(text) } else { collapsed };
        let leaf = self.text_leaf(&shown, p);
        self.tree.add(node, &[leaf]);
    }

    /// Before an element (or its ::after) builds its counters: the counters as they are noted for that place while the
    /// page is first built (places with the same counters sharing one copy), or put back as they were noted when a change
    /// builds it again. They went on from the end of the page: each restyle of a cite note's ::before or a list item
    /// counted it once more, and the page never came back to rest. The C# CountersAt.
    ///
    /// Once a counter's value is shown (`counters_read`), a change counts from the counters noted for its top only: the
    /// elements in it go on from those before them (an item put first numbers the others again: the audit of acf1736,
    /// C1), and what they count is noted for the next change; past an element kept as it is, the next takes its own.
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
            if self.last_counters[..] != self.counters[..] {
                self.last_note = Rc::new(CountersNoted::after(&self.last_note, &self.last_counters, &self.counters));
                self.last_counters.clone_from(&self.counters);
            }
            self.counters_at.insert((element, after), self.last_note.clone());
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
            if self.last_counters[..] != self.counters[..] {
                self.last_note = Rc::new(CountersNoted::after(&self.last_note, &self.last_counters, &self.counters));
                self.last_counters.clone_from(&self.counters);
            }
            self.counters_at.insert((element, after), self.last_note.clone());
            return;
        }
        let pass = self.pass.as_mut().unwrap();
        if pass.counting {
            pass.flow_broken = false;
        }
        // An element the first build did not reach (it was hidden) keeps the counters as they are; one it reached before
        // the page used counters had none.
        self.counters = match self.counters_at.get(&(element, after)) {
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
        self.order_of.get(&element).is_some_and(|&at| self.counters_from.is_none_or(|from| at < from))
    }

    /// Whether `now`, where the counters were noted `noted` at place `at` (None: not known), has a counter of other value
    /// whose value is shown there or after; the others that differ are noted stale from there (`counters_stale`).
    pub(crate) fn counters_shifted(&mut self, noted: &[Counter], at: Option<u32>) -> bool {
        if noted == &self.counters[..] {
            return false;
        }
        let mut names: Vec<String> = noted.iter().filter(|k| !self.counters.contains(k)).map(|k| k.name.clone()).collect();
        names.extend(self.counters.iter().filter(|k| !noted.contains(k)).map(|k| k.name.clone()));
        let from = at.unwrap_or(0);
        for name in names {
            if self.last_read.get(&name).is_some_and(|&read| read >= from) {
                return true;
            }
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
            if self.reading_late { end } else { self.order_of.get(&element).copied().unwrap_or(end) }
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
                "trace: a counter's value is shown from now on (first by <{}{}>{}): changes of children restyle from their top",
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

    /// An element's (or pseudo-element's) counter-reset, then counter-increment, then counter-set.
    pub(crate) fn apply_counters(&mut self, scope_end: ElementId, c: &Computed) {
        for (name, value) in counter_pairs(c.counter_reset.as_deref(), 0) {
            if let Some(at) = self.counters.iter().rposition(|k| k.name == name) {
                if self.counters[at].scope_end == scope_end {
                    self.counters.remove(at);
                }
            }
            self.counters.push(Counter { name, scope_end, value, step: 1 });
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

    /// The list-item counter (CSS Lists 3 §4.5, HTML's `ol start`, `reversed` and `li value`): a list resets it (unless its
    /// own counter-reset names it), a list item steps it (unless its own counter-increment names it) and a value sets it.
    /// A list item's number, for its marker; None for anything else.
    pub(crate) fn list_item_counters(&mut self, element: ElementId, c: &Computed) -> Option<i32> {
        let tag = self.dom[element].tag.clone();
        if matches!(tag.as_str(), "ol" | "ul" | "menu" | "dir") && c.display != "none" && !names(c.counter_reset.as_deref(), "list-item") {
            let e = &self.dom[element];
            let reversed = tag == "ol" && e.has_attr("reversed");
            let items = if reversed { self.dom.elements(element).filter(|&k| self.dom[k].tag == "li").count() as i32 } else { 0 };
            let start = match e.attr("start").filter(|_| tag == "ol").and_then(|s| signed(s.trim())) {
                Some(s) => s,
                None if reversed => items,
                None => 1,
            };
            let scope = e.parent.unwrap_or(element);
            if let Some(at) = self.counters.iter().rposition(|k| k.name == "list-item") {
                if self.counters[at].scope_end == scope {
                    self.counters.remove(at);
                }
            }
            let value = if reversed { start.wrapping_add(1) } else { start.wrapping_sub(1) };
            self.counters.push(Counter { name: "list-item".into(), scope_end: scope, value, step: if reversed { -1 } else { 1 } });
        }
        if c.display != "list-item" {
            return None;
        }
        let parent = self.dom[element].parent;
        let at = self.innermost("list-item", parent.unwrap_or(element));
        if !names(c.counter_increment.as_deref(), "list-item") {
            self.counters[at].value = self.counters[at].value.wrapping_add(self.counters[at].step);
        }
        if parent.is_some_and(|p| self.dom[p].tag == "ol") {
            if let Some(set) = self.dom[element].attr("value").and_then(|v| signed(v.trim())) {
                self.counters[at].value = set;
            }
        }
        Some(self.counters[at].value)
    }

    /// A list item's marker (CSS Lists 3 §3, as Chromium lays out `::marker`), in the item's font and colour (its `::marker`
    /// rules over them): its number's text in its counter style with ". " after it, a string type or a `::marker` content
    /// as it is, or a disc, a circle or a square drawn as Chromium draws them (a shape as wide as two thirds of the font's
    /// ascent, plus one, halved; three halves of the rest of the ascent under the line's top). Outside, an inline-block of
    /// no advance: a symbol starts two thirds of the ascent and 7 pixels before the item's content edge, a text ends at it;
    /// inside, the first box of the item's line (a symbol then takes two thirds of the ascent and 13 pixels). None when it
    /// has none (list-style-type: none, a type not known here: reported). The C# `Marker`.
    pub(crate) fn marker(&mut self, element: ElementId, c: &Computed, number: i32, sink: &mut HashSet<String>) -> Option<NodeId> {
        let mut p = Computed::inherit(c);
        let mut content: Option<String> = None;
        let declarations: Vec<Declaration> = match self.pseudo_of.get(&element) {
            Some(all) => all.iter().filter(|d| d.0 == "marker").map(|d| (*d.1.declaration).clone()).collect(),
            None => Vec::new(),
        };
        if !declarations.is_empty() {
            let mut ignored = HashSet::new();
            let mut not_drawn = HashSet::new();
            let expanded = expand(declarations.clone(), &mut ignored, &mut self.warnings);
            self.apply_declarations(&mut p, c, &expanded, &mut ignored, &mut not_drawn, false);
            if let Some(given) = declarations.iter().rev().find(|d| d.property == "content") {
                let value = given.value.trim();
                if !matches!(lower_invariant(value).as_str(), "normal" | "initial" | "unset" | "inherit") {
                    if value.eq_ignore_ascii_case("none") {
                        return None;
                    }
                    content = Some(self.content(element, value, sink, None)?);
                }
            }
        }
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
            let start = if inside { 0.0 } else { -(w + 7.0) };
            let picture = UiStyle {
                display: UiDisplay::InlineBlock,
                width: UiLength::Points(w),
                height: UiLength::Points(h),
                margin: UiEdgeLengths::new(
                    UiLength::Points(if rtl { 7.0 } else { start }),
                    UiLength::Points(0.0),
                    UiLength::Points(if rtl { start } else { 7.0 }),
                    UiLength::Points(0.0),
                ),
                rgba: super::build::FILL_MARKER,
                ..UiStyle::initial()
            };
            let mut node = Node::new(picture);
            node.name = Some("::marker".into());
            node.selectable = false;
            let mut image = crate::node::Image::new(&address);
            image.is_background = true;
            image.size = "100% 100%".into();
            image.repeat = "no-repeat".into();
            image.alpha = p.group_opacity();
            node.background = Some(Box::new(image));
            return Some(self.tree.add_node(node));
        }
        if content.is_none() && matches!(ty.as_str(), "disc" | "circle" | "square") {
            let ascent = self.options.font_ascent.as_ref().and_then(|f| f(&face, size)).unwrap_or(size * 0.9).round() as i32;
            let offset = ascent * 2 / 3;
            let width = (offset + 1) / 2;
            let below = 3 * (ascent - offset) / 2;
            // Its start and the room it takes on the line (none outside), its bottom margin putting it on the baseline.
            let start = if inside { 0.0 } else { -(offset + 7) as f64 };
            let advance = if inside { (offset + 13) as f64 } else { 0.0 };
            let bottom = (ascent - below - width) as f64;
            // A circle: a ring of 1 px about the square's edge, where Chromium strokes it (half a pixel off the grid: the
            // host draws a marker unsnapped).
            let ring = ty == "circle";
            let side = if ring { (width + 1) as f64 } else { width as f64 };
            let grown = if ring { 0.5 } else { 0.0 };
            let color = super::build::fade(p.color, p.group_opacity());
            let before = start - grown;
            let after = advance - start - side + grown;
            let shape = UiStyle {
                display: UiDisplay::InlineBlock,
                width: UiLength::Points(if ring { side - 2.0 } else { side }),
                height: UiLength::Points(if ring { side - 2.0 } else { side }),
                margin: UiEdgeLengths::new(
                    UiLength::Points(if rtl { after } else { before }),
                    UiLength::Points(0.0),
                    UiLength::Points(if rtl { before } else { after }),
                    UiLength::Points(bottom - grown),
                ),
                rgba: if ring { 0 } else { color },
                border: if ring { UiEdges::new(1.0, 1.0, 1.0, 1.0) } else { UiEdges::default() },
                border_rgba: if ring { color } else { 0 },
                radii: if ty == "square" { UiCorners::default() } else { UiCorners::All(side / 2.0) },
                ..UiStyle::initial()
            };
            let mut node = Node::new(shape);
            node.name = Some("::marker".into());
            node.selectable = false;
            return Some(self.tree.add_node(node));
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
        let text_width = self.width_of(&face, size, &text, &p).unwrap_or(text.encode_utf16().count() as f64 * size / 2.0);
        let hang = if inside { 0.0 } else { -text_width };
        let style = UiStyle {
            display: UiDisplay::InlineBlock,
            width: if inside { UiLength::Auto } else { UiLength::Points(text_width) },
            margin: UiEdgeLengths::new(UiLength::Points(if rtl { 0.0 } else { hang }), UiLength::Points(0.0), UiLength::Points(if rtl { hang } else { 0.0 }), UiLength::Points(0.0)),
            text_align: UiTextAlign::Start,
            ..UiStyle::initial()
        };
        let mut node = Node::new(style);
        node.name = Some("::marker".into());
        node.strut = Some(Box::new(self.strut_of(&p)));
        node.selectable = false;
        let node = self.tree.add_node(node);
        let leaf = self.text_leaf(&text, &p);
        self.tree.add(node, &[leaf]);
        Some(node)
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
            let mut at = 0;
            let mut first: Option<NodeId> = None;
            while at < list.len() {
                let n = &self.tree[list[at]];
                if matches!(n.style.position, UiPosition::Absolute | UiPosition::Fixed) || n.style.floats() || n.style.display == UiDisplay::None {
                    at += 1;
                    continue;
                }
                if n.text.as_deref().is_some_and(is_collapsible) && collapses(n) {
                    at += 1;
                    continue;
                }
                first = Some(list[at]);
                break;
            }
            let in_line = first.is_none_or(|f| {
                let n = &self.tree[f];
                n.text.is_some()
                    || n.line_break
                    || matches!(n.style.display, UiDisplay::Inline | UiDisplay::InlineBlock | UiDisplay::InlineFlex | UiDisplay::InlineGrid | UiDisplay::InlineTable)
            });
            let block = first.is_some_and(|f| {
                let n = &self.tree[f];
                n.text.is_none()
                    && n.image.is_none()
                    && n.natural.is_none()
                    && n.control == Control::None
                    && n.field.is_none()
                    && matches!(n.style.display, UiDisplay::Block | UiDisplay::FlowRoot)
            });
            if in_line || inside {
                if let Some(f) = first {
                    if collapses(&self.tree[f]) {
                        if let Some(text) = self.tree[f].text.as_mut() {
                            let trimmed = text.trim_start_matches([' ', '\t', '\n', '\r', '\x0C']);
                            if trimmed.len() != text.len() {
                                *text = trimmed.to_string();
                            }
                        }
                    }
                }
                match owner {
                    None => children.insert(at, marker),
                    Some(o) => {
                        self.tree[marker].parent = Some(o);
                        self.tree[o].children.insert(at, marker);
                    }
                }
                return true;
            }
            if !block {
                return false;
            }
            owner = first;
        }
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
        let text: String = self.tree[leaf].text.as_deref().unwrap_or("").trim_start_matches([' ', '\t', '\n', '\r', '\x0C']).to_string();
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
        if k >= chars.len() {
            return None;
        }
        let end = chars[k].0;
        let mut sink = HashSet::new();
        let mut not_drawn = HashSet::new();
        let mut p = Computed::inherit(c);
        let expanded = expand(declarations, &mut sink, &mut self.warnings);
        self.apply_declarations(&mut p, c, &expanded, &mut sink, &mut not_drawn, false);
        let best_effort = self.options.best_effort;
        let mut style = self.finish(&mut p, c, false, "::first-letter", &mut sink, best_effort);
        // Not floated, it is an inline box of the line (its display is not its own to choose).
        if style.float == UiFloat::None {
            style.display = UiDisplay::Inline;
        }
        let backdrop = self.backdrop(&p, &mut not_drawn);
        self.finish_paint(&mut style, &p, &mut not_drawn, backdrop.is_some());
        let floated = style.float != UiFloat::None;
        // initial-letter (document ABI 48, float_side's bits 8 to 31): on a letter that does not float.
        if let (Some((size, sink)), false) = (p.initial_letter, floated) {
            style.float = UiFloat(
                style.float.0 | u32::from(size) << lot48::INITIAL_LETTER_SIZE_SHIFT | u32::from(sink) << lot48::INITIAL_LETTER_SINK_SHIFT,
            );
        }
        // A stacking context the core does not see, as an element's (document ABI 45).
        let below_one = p.opacity * p.filter.as_ref().map_or(1.0, |f| f.opacity) < 1.0;
        if super::finish::stacking_context(&p, &style, below_one) {
            style.paint_flags = UiPaintFlags(style.paint_flags.0 | UiPaintFlags::StackingContext.0);
        }
        let mut node = Node::new(style);
        node.name = Some("::first-letter".into());
        node.background = backdrop.map(Box::new);
        node.radii_percent = p.radii_percent;
        node.radii_y_percent = p.radii_y_percent;
        node.strut = Some(Box::new(self.strut_of(&p)));
        let boxed = self.tree.add_node(node);
        let letter = self.text_leaf(&text[..end], &p);
        self.tree.add(boxed, &[letter]);
        self.tree[leaf].text = Some(text[end..].to_string());
        // A floated letter in the block itself (a float in an inline box keeps no line beside it), an inline one in its
        // text's box.
        let (into, place) = match block {
            Some(outer) if floated => outer,
            _ => (owner, at),
        };
        match into {
            None => children.insert(place, boxed),
            Some(o) => {
                self.tree[boxed].parent = Some(o);
                self.tree[o].children.insert(place, boxed);
            }
        }
        sink.extend(not_drawn);
        let mut reasons: Vec<String> = sink.into_iter().map(|reason| format!("{reason} (::first-letter)")).collect();
        reasons.sort();
        Some(reasons)
    }

    /// counter(name[, style]) or counters(name, "separator"[, style]): the counters in scope; None when not readable.
    fn counter_function(&self, token: &str) -> Option<String> {
        let open = token.find('(')?;
        let all = token[..open].eq_ignore_ascii_case("counters");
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
        let style = lower_invariant(if all {
            if args.len() == 3 { &args[2] } else { "decimal" }
        } else if args.len() == 2 {
            &args[1]
        } else {
            "decimal"
        });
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

    /// The text of a `content` value: its strings, `attr()`s and counters, in order; its `url()` images, where `images`
    /// is given and their size is known, as places in that text (byte offsets); what else it holds is refused.
    pub(crate) fn content(
        &mut self,
        element: ElementId,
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
            // A token runs to a space or a string outside its parentheses (" "counter(x)"\a0 " is three); a string inside
            // them is passed over whole.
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
            let token = &value[i..end];
            let lower = lower_invariant(token);
            if lower.starts_with("attr(") && lower.ends_with(')') {
                let name = lower[5..lower.len() - 1].trim().split([' ', ',']).next().unwrap_or("").to_string();
                text.push_str(self.dom[element].attr(&name).unwrap_or(""));
            } else if (lower.starts_with("counter(") || lower.starts_with("counters(")) && lower.ends_with(')') && self.counter_function(token).is_some() {
                text.push_str(&self.counter_function(token).unwrap());
                let name = token[token.find('(').map_or(0, |i| i + 1)..token.len() - 1].split(',').next().unwrap_or("").trim().to_string();
                self.counter_read(element, &name);
            } else if let Some(images) = images.as_deref_mut()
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
            i = end;
        }
        Some(text)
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
        "decimal-leading-zero" => {
            if n > -10 && n < 10 {
                if n < 0 { format!("-0{}", -n) } else { format!("0{n}") }
            } else {
                n.to_string()
            }
        }
        "lower-roman" | "upper-roman" => {
            if (1..=3999).contains(&n) {
                if style == "lower-roman" { roman(n).lower_invariant() } else { roman(n) }
            } else {
                n.to_string()
            }
        }
        "lower-alpha" | "lower-latin" => {
            if n >= 1 { alphabetic(n, "abcdefghijklmnopqrstuvwxyz") } else { n.to_string() }
        }
        "upper-alpha" | "upper-latin" => {
            if n >= 1 { alphabetic(n, "ABCDEFGHIJKLMNOPQRSTUVWXYZ") } else { n.to_string() }
        }
        "lower-greek" => {
            if n >= 1 { alphabetic(n, "αβγδεζηθικλμνξοπρστυφχψω") } else { n.to_string() }
        }
        "disc" => "•".into(),
        "circle" => "◦".into(),
        "square" => "▪".into(),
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
        if matches!(b[i], b'\n' | b'\r' | 0x0C) {
            i += 1;
            continue;
        }
        let mut hex = 0;
        while hex < 6 && i + hex < b.len() && b[i + hex].is_ascii_hexdigit() {
            hex += 1;
        }
        if hex == 0 {
            let ch = value[i..].chars().next().unwrap();
            text.push(ch);
            i += ch.len_utf8();
            continue;
        }
        let code = u32::from_str_radix(&value[i..i + hex], 16).unwrap_or(0);
        text.push(if code == 0 || code > 0x10FFFF || (0xD800..=0xDFFF).contains(&code) { '\u{FFFD}' } else { char::from_u32(code).unwrap() });
        i += hex;
        if let Some(w) = value[i..].chars().next().filter(|c| c.is_whitespace()) {
            i += w.len_utf8();
        }
    }
    i + 1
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
