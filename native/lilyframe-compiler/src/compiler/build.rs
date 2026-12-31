//! `Compilation.Build` and what it calls first (the C# `HtmlCssCompiler.cs`, from `Viewport` to `VideoOf`).

use crate::casing::InvariantCase;
use super::states::FirstLine;
use super::{round, CompiledElement, CompiledViewport, Compilation, Said};
use crate::computed::{CompiledScrollbar, Computed, LineHeightKind};
use crate::html::ElementId;
use crate::node::{
    BorderSides, Control, Field, FieldFocus, FieldKind, Grid, GridPlacement, Image, Media, Node, NodeId, Outline, TextStyle, Tree,
    shared_name, TableParts};
use crate::number::{parse_double, parse_int};
use crate::selector::{self, eq_ci};
use crate::site::AskedAs;
use crate::ui::*;
use crate::values::{is_collapsible, pre_text, text_of};
use std::collections::HashSet;

pub const FILL_MARKER: u32 = 0x00000001;

/// Whether a box's background is one the canvas takes (CSS Backgrounds 3 §2.11.2): a colour neither transparent nor the
/// fill marker (which is no colour, only the mark of images), or images. `Compilation::viewport` asks it of the root
/// element and then of the body, and so does a script's change of their colours (`structure.rs`, `recolour_canvas`).
pub(super) fn paints_canvas(rgba: u32, background: Option<&Image>) -> bool {
    (rgba & 0xFF != 0 && rgba != FILL_MARKER) || background.is_some()
}

/// The viewport's overflow, of the element's it comes from (CSS Overflow 3 §3.3): visible on the viewport is auto, clip
/// is hidden, on each axis (document ABI 48: overflow-y in the word's bits 8 to 11). Its `scrollbar-gutter` is `html`'s,
/// the root element's, never the body's (CSS Overflow 3 §3.3; WPT css-overflow `scrollbar-gutter-propagation-001`).
pub(super) fn viewport_overflow(from: UiOverflow, html: UiOverflow) -> UiOverflow {
    let viewport = |axis: UiOverflow| match axis {
        UiOverflow::Visible => UiOverflow::Auto,
        UiOverflow::Clip => UiOverflow::Hidden,
        other => other,
    };
    let (x, y) = lot48::overflow_axes(from);
    UiOverflow(lot48::overflow_word(viewport(x), viewport(y)).0 | html.0 & (lot48::OVERFLOW_GUTTER_STABLE | lot48::OVERFLOW_GUTTER_BOTH_EDGES))
}

impl Compilation {
    /// Whether what the viewport and the canvas take from the body when the html element says nothing (its writing mode,
    /// direction, overflow and background) is taken: not while either is contained (CSS Contain 2 §2).
    pub(super) fn body_propagates(&self, html: ElementId, body: ElementId) -> bool {
        use crate::computed::context::{CONTAIN_LAYOUT, CONTAIN_STYLE, CONTENT_VISIBILITY};
        ![html, body].iter().any(|element| {
            self.computed.get(element).is_some_and(|c| {
                c.context_reasons & (CONTAIN_LAYOUT | CONTAIN_STYLE | CONTENT_VISIBILITY) != 0
                    || c.container_type != 0
                    || c.style.contain.has(UiContain::Size)
            })
        })
    }

    /// The viewport's overflow is the html element's, or the body's when the html element's is visible; the element it
    /// comes from keeps visible (`viewport_overflow`).
    pub(super) fn viewport(&mut self, elements: &[CompiledElement], scrollbar: Option<CompiledScrollbar>) -> CompiledViewport {
        let html = elements[0].node;
        let body = elements.iter().find(|e| e.tag == "body" && self.tree[e.node].parent == Some(html)).map(|e| e.node);
        for n in std::iter::once(html).chain(body) {
            let style = &self.tree[n].style;
            let flow = (style.writing_mode, style.text_direction);
            self.viewport_inputs.insert(n, (style.overflow, style.rgba, self.tree[n].background.clone(), flow));
        }
        let body = body.filter(|&b| {
            elements.iter().find(|e| e.node == b).is_none_or(|e| self.body_propagates(elements[0].element, e.element))
        });
        // The principal writing mode and direction (CSS Writing Modes 3 §8): the body's, which the root element uses too.
        let (writing_mode, text_direction) = self.viewport_inputs[&body.unwrap_or(html)].3;
        if (writing_mode, text_direction) != self.viewport_inputs[&html].3 {
            self.tree[html].style.writing_mode = writing_mode;
            self.tree[html].style.text_direction = text_direction;
        }
        let from = match body {
            Some(b) if lot48::overflow_visible(self.tree[html].style.overflow) => b,
            _ => html,
        };
        let overflow = viewport_overflow(self.tree[from].style.overflow, self.tree[html].style.overflow);
        self.tree[from].style.overflow = UiOverflow::Visible;
        self.moved_to_viewport.insert(from, (true, false));
        // The canvas: the root's background, or the body's when the root's is none (a transparent colour and no image;
        // CSS Backgrounds 3 §2.11.2; the C# host's d3979b61). Its colour is the canvas's; its images are the root
        // element's, positioned in its box and painted over the whole canvas (the host's view: the root element's
        // background images). A box with images and no colour has the fill marker for them, which is no colour.
        let paints = |this: &Self, n: NodeId| paints_canvas(this.tree[n].style.rgba, this.tree[n].background.as_deref());
        let painted = if paints(self, html) { Some(html) } else { body.filter(|&b| paints(self, b)) };
        let canvas = match painted {
            Some(p) if self.tree[p].style.rgba != FILL_MARKER => self.tree[p].style.rgba,
            _ => 0,
        };
        if let Some(p) = painted {
            let images = self.tree[p].background.clone();
            self.tree[p].style.rgba = 0;
            let overflow_moved = self.moved_to_viewport.get(&p).is_some_and(|m| m.0);
            self.moved_to_viewport.insert(p, (overflow_moved, true));
            if let Some(images) = images {
                self.tree[p].background = None;
                self.tree[html].background = Some(images);
                self.tree[html].style.rgba = FILL_MARKER;
                let overflow_moved = self.moved_to_viewport.get(&html).is_some_and(|m| m.0);
                self.moved_to_viewport.insert(html, (overflow_moved, true));
            }
        }
        CompiledViewport {
            overflow,
            writing_mode,
            text_direction,
            scrollbar_width: self.tree[html].style.scrollbar_width,
            canvas_rgba: canvas,
            scrollbar,
            overscroll_y: self.root_overscroll_y,
            window_border: self.root_window_border,
            dark: self.root_dark,
            host_canvas: 0,
            no_scrolling: false,
        }
    }

    /// An element's boxes (see the C# `Build`). The element's own work is done by `build_open` and `build_close`, whose
    /// values live on the heap: this frame, the only one kept while its children are built, stays small, so that a page
    /// nested to the parser's 512 (`html::MAX_DEPTH`) is compiled on a thread of 1 MiB (it took 14 KiB a level: 70
    /// nested `<div>`s overflowed FrogLight's main thread).
    pub(super) fn build(&mut self, element: ElementId, parent: &Computed, is_root: bool, hidden: bool, elements: &mut Vec<CompiledElement>) -> NodeId {
        let outermost = self.lines.get_mut().is_none();
        if outermost {
            *self.lines.get_mut() = Some(Default::default());
        }
        let node = match self.build_entered(element, parent, is_root, hidden, elements) {
            Ok((mut open, mut around)) => {
                let lined = open.lined.then_some(open.element_at);
                for k in 0..open.children_ids.len() {
                    if self.enter_child(&mut open, &mut around, k) {
                        // (What its texts before this child asked for is its own, not the child's.)
                        self.note_coming(element);
                        let hidden = open.inside || around.unrendered;
                        let built = self.build(open.children_ids[k], &open.c, false, hidden, elements);
                        self.leave_child(&mut open, &mut around, built);
                    }
                }
                let node = self.build_close(open, elements);
                if let Some(at) = lined {
                    self.first_line(element, node, &elements[at..]);
                }
                node
            }
            Err(node) => node,
        };
        self.note_coming(element);
        self.note_counters_end(element);
        self.leave_scroll_parts(element, node);
        if outermost {
            *self.lines.get_mut() = None;
        }
        node
    }

    /// An element built again by itself, not among its parent's children: what a <details> that is not open holds, but its
    /// summary, is not rendered (`leave_child`).
    pub(super) fn build_alone(&mut self, element: ElementId, parent: &Computed, is_root: bool, hidden: bool) -> NodeId {
        let closed = |parent: ElementId| self.dom[parent].tag == "details" && !self.dom[parent].has_attr("open");
        let unrendered = self.dom[element].parent.is_some_and(closed) && self.in_details_content(element) || !self.base_selects.is_empty() && self.in_closed_picker(element);
        let built = self.build(element, parent, is_root, hidden, &mut Vec::new());
        if unrendered {
            self.tree[built].style.display = UiDisplay::None;
        }
        built
    }

    /// Notes the pictures to come asked since the last call as `element`'s (`Compilation::coming`).
    pub(super) fn note_coming(&mut self, element: ElementId) {
        let addresses = crate::site::take_coming();
        if !addresses.is_empty() {
            wait_for(&mut self.coming, element, addresses);
        }
    }

    /// The element entered, its children still to build; or its node, when it has none to build (kept, a formula).
    #[inline(never)]
    fn build_entered(&mut self, element: ElementId, parent: &Computed, is_root: bool, hidden: bool, elements: &mut Vec<CompiledElement>) -> Result<(Box<Open>, Around), NodeId> {
        let lines = self.first_lines.depth;
        let opened = self.build_open(element, parent, is_root, hidden, elements);
        self.note_coming(element);
        if let Ok(open) = &opened
            && self.tree[open.node].style.display != UiDisplay::Inline
        {
            self.said = Said::Nothing;
        }
        if opened.is_err() {
            self.first_lines.depth = lines;
        }
        let open = match opened {
            Ok(open) => open,
            Err(Opened::Done(node)) => return Err(node),
            Err(Opened::Math(c, node, mut own)) => return Err(self.build_math(element, &c, node, elements, &mut own)),
        };
        // A <details> without `open` shows its first <summary> child and nothing else (HTML Standard §15.6, the details
        // element's rendering: its other content is in a slot that is not rendered, whatever display the page gives
        // it). Its other children are built hidden, its own text left out. (Pico's dropdown, `nav details.dropdown {
        // display: inline; margin: -1rem 0 }`: its list, a block shown inside the inline <details>, made the vertical
        // margins take effect, the button 17 px too high and the page under it 16 px too high.)
        // (A list its page draws, closed, shows its button alone: `base_select.rs`.)
        let picker = open.tag == "select" && self.dom[element].picker.is_none() && self.base_selects.contains(&element);
        let closed = picker || open.tag == "details" && !self.dom[element].has_attr("open");
        let entered = self.pass.as_ref().map(|pass| pass.first_line);
        let line = entered.map_or(FirstLine::No, |entered| self.starts_line(&open, entered));
        let summary = match closed {
            true if picker => self.base_select_button(element),
            true => open.children_ids.iter().copied().find(|&ch| self.dom[ch].tag == "summary"),
            false => None,
        };
        Ok((open, Around { closed, summary, line, unrendered: false, said: Said::Nothing }))
    }

    /// The `k`th child met: whether it is an element to build now (`leave_child` after it); a text is built here.
    #[inline(never)]
    fn enter_child(&mut self, open: &mut Open, around: &mut Around, k: usize) -> bool {
        let child = open.children_ids[k];
        if open.inside && self.makes_no_node(child) {
            return false;
        }
        if !self.dom[child].is_text() {
            if self.build_depth >= MAX_BUILD_DEPTH {
                self.unsupported.insert(TOO_DEEP.to_string());
                return false;
            }
            self.build_depth += 1;
            if let Some(pass) = self.pass.as_mut() {
                pass.first_line = around.line;
            }
            around.unrendered = around.closed && Some(child) != around.summary;
            around.said = self.said;
            return true;
        }
        if !around.closed {
            if open.runs && !self.said_before(open, k) {
                self.text_child(open, k, child);
            }
            self.line_begun(open, around);
        }
        false
    }

    /// The child `enter_child` said to build, built.
    #[inline(never)]
    fn leave_child(&mut self, open: &mut Open, around: &mut Around, built: NodeId) {
        self.build_depth -= 1;
        // (A box that is no inline one parts what is before it from what is after it; one that is not shown does not.)
        self.said = match self.tree[built].style.display {
            UiDisplay::Inline if !self.tree[built].line_break => self.said,
            UiDisplay::None => around.said,
            _ => Said::Nothing,
        };
        if around.unrendered {
            // (Built as what lies under an element that is not rendered, and not rendered itself.)
            self.tree[built].style.display = UiDisplay::None;
        }
        // (With the boxes beside its own: `scroll_parts`.)
        let beside = if self.beside.is_empty() { None } else { self.beside.remove(&built) }.unwrap_or_default();
        open.children.extend(beside.before);
        open.children.push(built);
        open.children.extend(beside.after);
        self.line_begun(open, around);
    }

    /// Whether the last child built begins the first line, which those after it are then not on.
    fn line_begun(&self, open: &Open, around: &mut Around) {
        if around.line != FirstLine::No
            && open.children.last().is_some_and(|&n| if around.line == FirstLine::Line { self.ends_first_line(n) } else { self.has_line(n) })
        {
            around.line = FirstLine::No;
        }
    }

    /// Whether a child of an element that is not rendered makes no node (`CompileOptions::sparse_hidden`): all of them but
    /// those the host finds by their nodes without a box, and what is around these: a frame (its page runs all the same),
    /// a sound or a video, a field its label sets.
    fn makes_no_node(&self, child: ElementId) -> bool {
        if !self.options.sparse_hidden {
            return false;
        }
        let mut walk = vec![child];
        while let Some(e) = walk.pop() {
            let element = &self.dom[e];
            if matches!(element.tag.as_str(), "iframe" | "frame" | "object" | "embed" | "video" | "audio" | "input" | "select" | "textarea") {
                return false;
            }
            walk.extend_from_slice(&element.children);
        }
        true
    }

    /// Whether a text child was built with the text before it: in a flex or grid container, texts with no element between
    /// them (a comment parts them: `Hello <!-- -->Ada`, as React writes it) are one item (CSS Flexbox 1 §4).
    fn said_before(&self, open: &Open, k: usize) -> bool {
        !open.flows && !open.in_table && k > 0 && self.dom[open.children_ids[k - 1]].is_text()
    }

    /// The character `said` is.
    fn last_said(&self, said: Said) -> Option<char> {
        let mut at = match said {
            Said::Nothing => return None,
            Said::One(c) => return Some(c),
            Said::Before(node) => node,
        };
        // The last text of a box: `Err` where it is no inline box, `Ok(None)` where it has none.
        fn last(tree: &Tree, node: NodeId) -> Result<Option<char>, ()> {
            let n = &tree[node];
            if let Some(text) = n.text.as_deref() {
                return Ok(text.chars().next_back());
            }
            match n.style.display {
                UiDisplay::None => Ok(None),
                UiDisplay::Inline if !n.line_break => {
                    for &child in n.children.iter().rev() {
                        if let Some(c) = last(tree, child)? {
                            return Ok(Some(c));
                        }
                    }
                    Ok(None)
                }
                _ => Err(()),
            }
        }
        while let Some(parent) = self.tree[at].parent {
            let siblings = &self.tree[parent].children;
            let place = siblings.iter().position(|&n| n == at)?;
            for &sibling in siblings[..place].iter().rev() {
                match last(&self.tree, sibling) {
                    Ok(None) => {}
                    Ok(found) => return found,
                    Err(()) => return None,
                }
            }
            if self.tree[parent].style.display != UiDisplay::Inline {
                return None;
            }
            at = parent;
        }
        None
    }

    /// Whether what an element holds is in an inline box: its own (`node`), or the one a `display: contents` element is in,
    /// through others of that kind (Edge 159, WPT css-display `display-contents-whitespace-inside-inline`: a space alone
    /// in one between two letters of a span is a space of its line).
    fn in_inline_box(&self, element: ElementId, node: NodeId) -> bool {
        let (mut at, mut display) = (element, self.tree[node].style.display);
        while display == UiDisplay::Contents {
            let Some(parent) = self.dom[at].parent else { return false };
            let Some(holder) = self.built.get(&parent) else { return false };
            (at, display) = (parent, self.tree[self.built_node(holder)].style.display);
        }
        display == UiDisplay::Inline
    }

    /// A text child of the element being built (`build`): a run in its lines, or nothing.
    #[inline(never)]
    fn text_child(&mut self, open: &mut Open, k: usize, child: ElementId) {
        let text_of_child = |dom: &crate::html::Dom, ch: ElementId| dom[ch].text.clone().unwrap_or_default();
        let (flows, in_table, preserves) = (open.flows, open.in_table, open.preserves);
        // In lines, a space between elements is a space; in a flex container, white space alone makes no item.
        let mut t = text_of_child(&self.dom, child);
        if !flows && !in_table {
            for &next in open.children_ids[k + 1..].iter().take_while(|&&ch| self.dom[ch].is_text()) {
                t.push_str(self.dom[next].text.as_deref().unwrap_or(""));
            }
        }
        let keep = if flows || in_table || preserves { !t.is_empty() } else { !is_collapsible(&t) };
        if keep {
            let raw = if k == 0 { pre_text(&open.tag, &t, self.options.xhtml).to_string() } else { t };
            let shown = text_of(&raw, &open.c.white_space, flows || in_table);
            let leaf = self.text_leaf(&shown, &open.c);
            open.children.push(leaf);
        }
    }

    /// Restyling (a state changed): the node an element nothing changes for keeps, and what is under it; otherwise the
    /// element is built again (None), what its last build held given back.
    fn restyle_entry(&mut self, element: ElementId, hidden: bool) -> Option<NodeId> {
        self.pass.as_ref()?;
        if let Some(kept) = self.kept(element) {
            return Some(kept);
        }
        // Built again, it gives back the assembly glyphs its last layout stretched, whatever it is built as now (a
        // formula hidden is built as plain boxes).
        self.release_assembly_glyphs(element);
        // Under an element whose display: none above it came or went, what is under it is built again whatever its own
        // values: hidden now as the page compiled at this width or in this state builds it (no struts, nothing noted),
        // or shown again. Keeping what nothing else changed (43ee119, then the C# host's way) made a node depend on the
        // changes before: a navbar's collapsed items kept their strut from rest but lost it when a width rebuilt them
        // hidden, and kept so once shown again. The C# host's Build, since lf-lily-unapplied.
        if self.hidden_elements.contains(&element) != hidden {
            self.pass.as_mut().unwrap().inherit_changed.insert(element);
        }
        None
    }

    /// The element's own work before its children (see `build`): its values and node; Err when it has no children to build.
    #[inline(never)]
    fn build_open(&mut self, element: ElementId, parent: &Computed, is_root: bool, hidden: bool, elements: &mut Vec<CompiledElement>) -> Result<Box<Open>, Opened> {
        if let Some(kept) = self.restyle_entry(element, hidden) {
            return Err(Opened::Done(kept));
        }
        self.coming.remove(&element);
        self.coming_struts.remove(&element);
        self.waiting_images.remove(&element);
        let was_hidden = if hidden {
            self.hidden_elements.insert(element);
            true
        } else {
            self.hidden_elements.remove(&element)
        };
        // What this element alone cannot be compiled with, and what of its paint is not drawn.
        let mut own: HashSet<String> = HashSet::new();
        let mut paint: HashSet<String> = HashSet::new();
        let mut throwaway_own = HashSet::new();
        let mut throwaway_paint = HashSet::new();
        let mut c = if hidden {
            self.compute(element, parent, &mut throwaway_own, &mut throwaway_paint)
        } else {
            self.compute(element, parent, &mut own, &mut paint)
        };
        if self.pass.is_some() {
            self.recomputed(element, &c);
        }
        if self.options.states {
            if !was_hidden && !hidden && (c.motion.is_some() || self.displayed.contains_key(&element)) {
                let tag = self.dom[element].tag.clone();
                self.hold_display(element, &tag, &mut c, parent);
            }
            let movable = self.movable_now.take();
            self.values_changed((element, 0), movable, !was_hidden, &c, parent);
        }
        let tag = self.dom[element].tag.clone();
        // An embed that names nothing to show makes no box (Blink's HTMLEmbedElement::LayoutObjectIsNeeded), nor a replaced
        // element or a control that is `display: contents` (CSS Display 3, appendix B).
        if tag == "embed" && c.display != "none" && !self.dom[element].has_attr("src") && !self.dom[element].has_attr("type")
            || c.display == "contents" && super::finish::unboxed_contents(&tag)
        {
            c.display = "none".into();
        }
        let none = c.display == "none";
        // In the top layer: over everything of the page, whatever its z-index (`Tree::placed`).
        let top_layer = if hidden { 0 } else { top_layer_of(&self.dom, element) };
        if top_layer != 0 {
            c.z_index = Some(i32::MAX);
        }
        // An element of opacity under 1, or whose opacity an animation moves, is one picture faded as a whole (CSS Color 4
        // §4, group opacity): compiled at opacity 1, everything inside it unfaded, its own opacity on its node for the host
        // to draw it as a layer (and for its transitions and animations to move).
        let (group_opacity, animated_opacity) = self.group_opacity(&mut c);
        let animated = c.motion.as_ref().and_then(|m| m.animations.as_ref()).is_some();
        // (Its keyframes are computed from its own visibility, not from the one an animation or a transition draws.)
        let before_finish = (animated && !hidden && (!none || self.hidden_by_moment(element))).then(|| {
            let mut before = c.clone();
            if let Some(h) = self.visibility_held.get(&element) {
                (before.visible, before.collapsed) = h.base;
            }
            before
        });
        // Its starting style's values (@starting-style), before `finish`: what its first style transitions from.
        let starting_before = (!hidden
            && !none
            && self.cascade.has_starting_style()
            && c.motion.as_ref().is_some_and(|m| m.transition_properties.is_some() || m.transition_durations.is_some()))
        .then(|| c.clone());
        let best_effort = self.options.best_effort;
        let mut style = if hidden {
            let mut sink = HashSet::new();
            self.finish(&mut c, parent, is_root, &tag, &mut sink, best_effort)
        } else {
            self.finish(&mut c, parent, is_root, &tag, &mut own, best_effort)
        };
        match super::finish::holds(&c, Some(element) == self.root_element) {
            (true, fixed) => {
                self.holders.insert(element, fixed);
            }
            _ => {
                self.holders.remove(&element);
            }
        }
        if c.ruby != 0 && style.display == UiDisplay::Inline {
            self.annotation_line(&mut c);
        }
        // (Stretched by its own justify-self alone.)
        if inline_size(&mut style).unit == UiLength::Auto.unit
            && style.aspect_ratio == 0.0
            && matches!(tag.as_str(), "button" | "input" | "select" | "textarea")
            && style.justify_self.0 & 0xFF != UiJustify::Stretch.0
            && shrinks_in_flow(&c, parent, &style)
        {
            *inline_size(&mut style) = UiLength::FitContent;
        }
        // A `<br>` is a line break, no box, whatever the page gives it (a `content` too: Chromium 152).
        let breaks = !hidden && !none && tag == "br";
        if breaks {
            super::finish::break_style(&mut style);
        }
        self.quirky_margins(element, parent, &mut style);
        if self.fills_viewport(element, is_root, &c, &style) {
            style.margin_trim |= UiMarginTrim::Fills;
        }
        if self.dom[element].has_attr("contenteditable") && edits(&self.dom, Some(element)) && !edits(&self.dom, self.dom[element].parent) {
            style.margin_trim |= UiMarginTrim::LineIfEmpty;
        }
        let mut animations = match &before_finish {
            Some(before) => {
                let of = Animated { element, pseudo: None, tag: &tag };
                self.animations_of(of, before, parent, is_root, animated_opacity, &mut paint)
            }
            None => None,
        };
        if let Some(before) = &starting_before
            && let Some(entry) = self.starting_animations(element, before, parent, is_root, &tag, animated_opacity)
        {
            animations.get_or_insert_with(Vec::new).extend(entry);
        }
        // Asleep (`ASLEEP`): an empty box as tall as its border box was, its children out of the page's copy.
        if let Some(height) = self.dom[element].attr(super::structure::ASLEEP).and_then(|v| v.parse::<f64>().ok()) {
            asleep_box(&mut style, height);
        }
        // Where its lines go (a container's text-align places the lines it lays out), and its last one.
        style.text_align = text_align_of(&c);
        table_spans(&self.dom[element], &tag, &mut style);
        // A broken image Blink does not show as a replaced box: its alternative text in its place (fallback_image).
        let shown = !none && shown_by_content(&self.dom, &self.options, element, &c).is_some();
        let is_image = tag == "img" || tag == "input" && input_type(&self.dom, element).as_deref() == Some("image");
        let fallback = if is_image && !none && !shown { self.fallback_image(element, &mut style) } else { None };
        // An `<img>` without an address nor a text is a replaced box still for a grid, whose `normal` leaves it its size,
        // none (Chromium 152: 0 by 0, where one with an empty address fills its cell).
        if tag == "img" && matches!(&*parent.display, "grid" | "inline-grid") && ["src", "srcset", "alt"].iter().all(|a| self.dom[element].attr(a).is_none()) {
            let normal = |own: u32, items: u32, auto: u32, normal: u32| own == normal || own == auto && (items == normal || items == auto);
            if normal(style.align_self.0, parent.style.align_items.0, UiAlign::Auto.0, UiAlign::Normal.0) {
                style.align_self = UiAlign::FlexStart;
            }
            if normal(style.justify_self.0, parent.style.justify_items.0, UiJustify::Auto.0, UiJustify::Normal.0) {
                style.justify_self = UiJustify::Start;
            }
        }
        // A replaced element on a line is one atomic box. So are a fieldset and a button, whose box is always a block
        // container: Blink's HTMLFieldSetElement::CreateLayoutObject always makes a LayoutFieldset, and
        // HTMLButtonElement::CreateLayoutObject a LayoutBlockFlow unless the button is a flex or grid container, so
        // display: inline gives an atomic inline-level box. A button that is a flex or grid item was blockified by
        // `finish` and is not inline here.
        let block_container = tag == "fieldset" || tag == "button";
        // The picture its `content` is, in place of what it holds: a replaced box, block-level or on a line.
        if shown {
            style.display = match style.display {
                UiDisplay::Inline | UiDisplay::InlineBlock | UiDisplay::InlineFlex | UiDisplay::InlineGrid | UiDisplay::InlineTable => UiDisplay::InlineBlock,
                _ => UiDisplay::Block,
            };
            super::finish::inline_box_only(&mut style);
        }
        if fallback.is_none() && (is_replaced(&self.dom, element) || block_container) && style.display == UiDisplay::Inline {
            style.display = UiDisplay::InlineBlock;
            super::finish::inline_box_only(&mut style);
        }
        let inside = hidden || none;
        // An element that is not rendered has nothing else to compile.
        if none {
            own.clear();
        }
        let backdrop = if inside { None } else { self.backdrop(&c, &mut paint) };
        let mask = if inside { None } else { self.mask_of(&c, &mut paint) };
        if inside {
            self.finish_paint(&mut style, &c, &mut HashSet::new(), backdrop.is_some());
        } else {
            self.finish_paint(&mut style, &c, &mut paint, backdrop.is_some());
        }
        let border_image = if inside { None } else { self.border_image_of(&c, &mut style, &mut paint) };
        let mut picture: Option<Image> = None;
        self.natural = None;
        // An editable field: a box of its own around the text it shows (its value, or its placeholder).
        let field = if inside { None } else { self.field_of(element, &mut style, &c, parent) };
        // Audio and video share the same local-only media resolver.
        let media = if !inside && matches!(tag.as_str(), "video" | "audio") {
            Some(self.media_of(element, &c, &mut style))
        } else {
            None
        };
        // An iframe: a page of its own in its content box, shown by the host (FrogLight does not show it yet).
        // One not rendered (display: none, or under an element that is not) keeps its record, no box: a browser loads and
        // runs its page all the same (the host does, undrawn: a frame that only does work).
        let iframe = tag == "iframe";
        if iframe && !inside {
            // No natural ratio: the page's aspect-ratio applies to it (width: 100px; aspect-ratio: 1 is 100 by 100).
            self.natural = Some((300.0, 150.0));
            if style.rgba & 0xFF == 0 {
                style.rgba = FILL_MARKER;
            }
        }
        let replaced_tags = [
            "img", "input", "select", "textarea", "video", "audio", "canvas", "iframe", "svg", "object", "embed", "progress", "meter",
        ];
        // A checkbox or a radio button with appearance: none is the page's own box, not the system's control: its size,
        // border, corners, background and ::before / ::after are the page's (Pico's switch, a pill with a round thumb in
        // ::before; Bootstrap's .form-check-input, a light rounded square with its check as a background image). Blink
        // lays such an input out as any inline-block and draws nothing of its own. It stays a toggle to the host (a
        // click checks it, :checked restyles it), drawn with the page's look (`page_look`).
        let page_toggle = is_toggle(&self.dom, element).is_some() && c.appearance == "none";
        // A drop-down list its page draws (`appearance: base-select`): a box as another.
        let base = tag == "select" && !inside && self.base_selects.contains(&element);
        if !inside
            && fallback.is_none()
            && field.is_none()
            && media.is_none()
            && !iframe
            && !page_toggle
            && !is_button(&self.dom, element)
            && !base
            && !is_file_input(&self.dom, element)
            && date_input_type(&self.dom, element).is_none()
            && (shown || replaced_tags.contains(&tag.as_str()))
            && (tag != "object" || is_replaced(&self.dom, element))
        {
            let reasons = if hidden { &mut throwaway_own } else { &mut own };
            picture = self.replaced_picture(element, &tag, &c, &mut style, reasons, &mut paint);
        }
        // A replaced element is sent as one (the core's REPLACED content, document ABI 35): the core gives a block-level one its
        // natural width rather than its line, keeps an absolute one at its natural size, does not stretch it in a grid, and
        // takes a ratio box's height from its used width with its limits, as Chromium does.
        // A list item's marker is drawn (marker, place_marker): reported where it cannot be.
        // (An element that makes a box of its own kind is no list item: Blink's `Element::CreateLayoutObject`.)
        let marked = c.is_list_item() && (c.list_markers || self.gives_marker_content(element, "marker"));
        let list_item = !inside && !shown && marked && !block_container && (fallback.is_some() || !is_replaced(&self.dom, element));
        // Its outer shadows (drawn under its background: a transparent box still gets a fill command for them).
        let shadows = if inside { None } else { shadows_of(&c) };
        if shadows.is_some() && style.rgba & 0xFF == 0 {
            style.rgba = FILL_MARKER;
        }
        // A backdrop-filter on a transparent box too: the fill command is where its layer, and its backdrop, are drawn.
        if !inside && !none && c.backdrop_filter.is_some() && style.rgba & 0xFF == 0 {
            style.rgba = FILL_MARKER;
        }
        // Its strut's line height as a number, zero included: line-height: 0 is not normal.
        style.line_height_unit = line_height_unit(c.line_height_kind);
        // Its outline (outline-style other than none with a width, or auto): the core's display list gives it an outline
        // command where Chromium paints it, at which the host draws the ring (document ABI 43, LF_UI_PAINT_FLAG_OUTLINE).
        let outline = if inside { None } else { outline_of(&c, &style) };
        style.paint_flags = if outline.is_some() { UiPaintFlags::Outline } else { UiPaintFlags::None };
        if !super::finish::transformable(&style) {
            style.transform = UiTransform::default();
            for animation in animations.iter_mut().flatten() {
                animation.fields &= !crate::motion::field::TRANSFORM;
            }
        }
        // A stacking context the core does not see (document ABI 45): beside the outline, under the background's field.
        if !inside && super::finish::stacking_context(&c, &style, group_opacity.is_some()) {
            style.paint_flags = UiPaintFlags(style.paint_flags.0 | UiPaintFlags::StackingContext.0);
        }
        // Where a form control finds its baseline in its line (document ABI 45), as Blink's user agent style sets it,
        // beside its `baseline-source`.
        style.baseline_flags.0 |= super::finish::baseline_flags_of(&self.dom, element, &c).0;
        // A text area's last line is its value's, one while it is empty, not its placeholder's (Chromium 152, WPT css-inline
        // `baseline-source-last-textarea-001`).
        if style.baseline_flags.0 & UiBaselineFlags::SourceLast.0 != 0
            && field.as_ref().is_some_and(|field| field.kind == FieldKind::TextArea && field.shows_placeholder())
        {
            style.baseline_flags.0 ^= UiBaselineFlags::SourceLast.0 | UiBaselineFlags::SourceFirst.0;
        }
        // `position-area`: its insets and self-alignment in the area of its containing block its anchor cuts out.
        let tried = self.position_tries(element, &c, parent, &style);
        let around = if c.anchor.is_some() { self.flow_around(element, c.is_fixed) } else { Default::default() };
        let mut anchor = super::finish::position_area(&c, around, &mut style);
        // (`anchor-valid` asks nothing of a box that does not read its default anchor.)
        if let Some(own) = anchor.as_mut().filter(|own| own.visibility & 8 != 0)
            && !(own.reads_default() || c.anchor.as_ref().is_some_and(|own| own.area.is_some()) || c.self_sides & super::finish::ANCHOR_CENTERS != 0)
        {
            std::rc::Rc::make_mut(own).visibility ^= 8;
        }
        if let Some(anchor) = &mut anchor {
            super::finish::position_fallbacks(std::rc::Rc::make_mut(anchor), around, &style, tried);
        }
        if top_layer != 0 {
            super::finish::layered_insets(&mut style, anchor.as_deref());
        }
        // (An anchor out of sight hides the boxes anchored to it.)
        if let Some(anchor) = anchor.as_mut().filter(|anchor| !anchor.names.is_empty() && !c.visible) {
            std::rc::Rc::make_mut(anchor).visibility |= 4;
        }
        let mut node = Node::new(style);
        node.top_layer = top_layer;
        {
            let e = &self.dom[element];
            node.line_break = breaks && !parent.ruby_inside;
            node.strut = if inside || shown || fallback.is_none() && !base && is_replaced(&self.dom, element) {
                None
            } else if matches!(style.display, UiDisplay::Block | UiDisplay::Flex | UiDisplay::Grid)
                && field.is_none() && fallback.is_none() && !list_item
                && !e.children.iter().any(|&child| self.dom[child].is_text())
            {
                let (face, late) = crate::site::coming_in(|| self.box_face(&c));
                if !late.is_empty() {
                    self.coming_struts.insert(element, (late, false));
                }
                Some(TextStyle { emphasis: self.emphasis_of(&c), ..Self::strut_with_face(&c, face) }.into())
            } else {
                let (strut, late) = crate::site::coming_in(|| self.strut_of(&c));
                if !late.is_empty() {
                    // (An inline box's is read for its ruby's lines too.)
                    if matches!(style.display, UiDisplay::Block | UiDisplay::Flex | UiDisplay::Grid) && strut.emphasis.is_none() {
                        self.coming_struts.insert(element, (late, true));
                    } else {
                        wait_for(&mut self.coming, element, late);
                    }
                }
                Some(strut.into())
            };
            // (A line break takes the line of the box it is in; in quirks mode its own, where the line holds no text.)
            if breaks && self.options.standards_mode.unwrap_or(self.options.xhtml || !crate::html::is_quirks_mode(&self.dom)) {
                self.own_line(&mut node, parent);
            }
            node.name = Some(shared_name(e.id().unwrap_or(&tag)));
            node.tag = Some(shared_name(&tag));
            node.image = picture.or_else(|| media.as_ref().and_then(|m| m.poster.clone())).map(Box::new);
            node.background = backdrop.map(Box::new);
            node.mask = mask.map(Box::new);
            node.shadows = shadows;
            node.radii_percent = crate::node::boxed_corners(c.radii_percent);
            node.radii_y_percent = crate::node::boxed_corners(c.radii_y_percent);
            node.radii_math = c.radii_math.clone();
            node.media = media.clone().map(Box::new);
            node.href = if !inside && tag == "a" { e.attr("href").map(str::to_string) } else { None };
            node.fixed = c.is_fixed;
            node.z_index = c.z_index;
            node.motion = node_motion(&c, animations, animated_opacity, !self.wide_page && self.draws_text_colour(element, &c));
            node.transform_source = transform_source_of(&c, &node.style);
            node.snap = super::snap::snap_of(&c);
            node.depth = if inside { None } else { super::finish::depth_of(&c, &node.style, group_opacity.is_some()) };
            node.group_opacity = if none { None } else { group_opacity };
            // A filter that draws (even brightness(1) or opacity() alone): a filtered layer, an empty filter at least, so its
            // text is drawn in grayscale as Edge draws it.
            node.filter = if none { None } else { filter_of(&c) };
            // Its lines ellipsized where they pass its content edge: a block container that clips its overflow sideways.
            node.text_overflow = c.text_overflow_ellipsis
                && !lot48::overflow_visible(node.style.overflow)
                && !matches!(node.style.display, UiDisplay::Inline | UiDisplay::Contents);
            node.clip_path = if none { None } else { c.clip_path.as_deref().or_else(|| c.positioned_clip()).cloned().map(Box::new) };
            node.border_shape = if none { None } else { border_shape_of(&c, &mut node).or_else(|| corner_shape_of(&c, &mut node)) };
            node.anchor = anchor.as_deref().filter(|a| !none && !a.is_empty()).map(|a| Box::new(a.clone()));
            if let Some(spec) = node.anchor.as_mut().filter(|spec| spec.order > 2) {
                spec.order = if (spec.order == 3) == around.vertical { 2 } else { 1 };
            }
            if let (Some(spec), Some(scopes)) = (&mut node.anchor, &c.anchor_scopes) {
                spec.in_scopes(scopes);
            }
            node.blend = if none { 0 } else { c.mix_blend };
            node.transitions = !none && c.context_reasons & crate::computed::context::VIEW_TRANSITION != 0;
            node.fit = (self.dom[element].tree == crate::html::VIEW_TRANSITION_TREE).then(|| Box::new(super::compute::object_fit(&c)));
            // Its own bars (scrollbar-width, scrollbar-color, ::-webkit-scrollbar), on a box that scrolls.
            let scrolls = |o: &str| matches!(o, "auto" | "scroll" | "overlay");
            node.scrollbar = c.scrollbar.filter(|_| !none && (scrolls(&c.overflow_x) || scrolls(&c.overflow_y))).map(Box::new);
            node.backdrop = if none { None } else { backdrop_of(&c) };
            node.background_clip = background_clip_of(&c);
            node.tab_index = if inside || c.inert { None } else { tab_index_of(&self.dom, element) };
            node.cursor = c.cursor.clone().unwrap_or_default();
            node.selectable = c.selectable && !c.inert;
            node.no_pointer = c.out_of_reach();
            node.buried = tag == "svg" && c.out_of_reach_whole();
            node.visibility = self.visibility_of(element, &c);
            node.app_region = c.app_region;
            node.outline = outline.map(Box::new);
            node.multicol = if inside { None } else { super::finish::multicol_of(&c).map(Box::new) };
            if c.gap_rules && !inside && !none {
                node.gap_rules = self.gap_rules_of(element, None, &c, &mut node).map(Box::new);
            }
            node.shape = if inside { None } else { super::finish::shape_of(&c, self.options.image_rows.as_ref(), self.natural.is_some()) };
            // (In the element's zoom, as Blink's LayoutReplaced scales its intrinsic size.)
            let zoom = c.zoom as f64;
            node.natural = if inside { None } else { self.natural.map(|(w, h)| Box::new((w * zoom, h * zoom))) };
        }
        node.border_sides = if inside { None } else { self.sides_of(&c, &style, &mut paint).map(Box::new) };
        node.border_image = border_image.map(Box::new);
        node.grid = grid_of(&c, &style);
        node.grid_placement = grid_placement_of(&c);
        node.control = match &field {
            Some(f) if f.native_look => {
                if f.kind == FieldKind::TextArea {
                    Control::TextArea
                } else {
                    Control::TextField
                }
            }
            _ if inside => Control::None,
            _ => self.control_of(element, &tag, &c, &own),
        };
        self.theme_paint(&mut node, element, &c);
        node.page_look = matches!(node.control, Control::Select | Control::ListBox | Control::Checkbox | Control::Radio | Control::Range) && c.appearance == "none" || base;
        self.form_attributes(&mut node, element, &tag, &c, inside);
        node.field = field.map(Box::new);
        node.iframe = if iframe { Some(Box::new(self.iframe_of(element))) } else { None };
        let node_control = node.control;
        let node_options = node.options.clone();
        let node_selected = node.selected_index;
        let has_field = node.field.is_some();
        let node = self.tree.add_node(node);
        if self.pass.is_none() && self.options.states {
            self.node_of.insert(element, node);
            self.element_of.insert(node, element);
        }
        if self.pass.is_none() {
            self.built.insert(element, node);
        } else if let Some(pass) = self.pass.as_mut() {
            pass.fresh.insert(node, element);
        }
        if top_layer != 0
            && !none
            && (self.dom[element].modal || self.dom[element].popover_open || self.dom[element].fullscreen)
            && let Some(backdrop) = self.backdrop_box(element, &c, &mut paint)
        {
            self.tree.add(node, &[backdrop]);
        }

        // Where white-space keeps spaces or line breaks, white space is text too.
        let preserves = matches!(c.white_space.as_str(), "pre" | "pre-wrap" | "pre-line" | "break-spaces");
        let children_ids = self.dom[element].children.clone();
        let text_of_child = |dom: &crate::html::Dom, ch: ElementId| dom[ch].text.clone().unwrap_or_default();
        // (White space alone in an inline box is a space of the line around it: `a<span> </span>b`.)
        let kept = preserves || self.in_inline_box(element, node);
        let has_text = children_ids.iter().any(|&ch| {
            self.dom[ch].is_text() && {
                let t = text_of_child(&self.dom, ch);
                if kept { !t.is_empty() } else { !is_collapsible(&t) }
            }
        });
        let has_elements = children_ids.iter().any(|&ch| !self.dom[ch].is_text());
        // Text beside elements: runs in the element's lines, or flex items in a flex container.
        let d = self.tree[node].style.display;
        let laid_out = if d == UiDisplay::Contents { parent.style.display } else { d };
        // (What a <details> holds is in a block of its own: `details_content`.)
        let flows = matches!(
            laid_out,
            UiDisplay::Block | UiDisplay::FlowRoot | UiDisplay::Inline | UiDisplay::InlineBlock | UiDisplay::TableCell | UiDisplay::TableCaption | UiDisplay::Contents
        ) || tag == "details" && is_container(laid_out);
        // Text in a table, a row or a row group flows in the lines of the anonymous cell around it (CSS 2.1 §17.2.1): its
        // spaces kept at its ends, and white space beside it with it ("Cell 1 <script/> Cell 2" is "Cell 1 Cell 2", as in
        // Edge).
        let in_table = matches!(
            laid_out,
            UiDisplay::Table | UiDisplay::InlineTable | UiDisplay::TableRow | UiDisplay::TableRowGroup | UiDisplay::TableHeaderGroup | UiDisplay::TableFooterGroup
        );
        // In lines, even white space alone between elements is a run.
        let runs = has_elements && (has_text || flows && !inside && children_ids.iter().any(|&ch| self.dom[ch].is_text()));
        if has_text && (!has_elements || runs) && !inside {
            if hidden {
                self.check_text(&c, &mut throwaway_own);
            } else {
                self.check_text(&c, &mut own);
            }
        }
        // Its counters (CSS Lists 3 §4): those of its place in the page (built again: as the page's build found them),
        // what went out of scope dropped, then its own resets, increments, sets.
        self.counters_at_place(element, false);
        self.prune_counters(element);
        let mut ordinal = None;
        if !inside {
            let scope = self.dom[element].parent.unwrap_or(element);
            // (An element of no box counts nothing, CSS Lists 3 §4.)
            if c.display != "contents" {
                self.apply_counters(scope, Some(element), &c);
            }
            ordinal = self.list_item_counters(element, &c);
            // (With no counter around, nothing to keep from what it holds.)
            if !self.counters.is_empty() && contains_style(&c) {
                self.contain_counters(element);
            }
        }
        // The boxes ::before and ::after generate, whose reasons are the element's. (A line break, or where one may be, is a
        // text to Blink, which has no children: its rules step no quote or counter either.)
        // (Nor has a replaced element, whose picture is all it shows, nor an img without an address, which shows none; an image
        // that is broken has them.)
        let bare = inside
            || shown
            || match tag.as_str() {
                "br" | "wbr" | "canvas" | "video" | "audio" | "iframe" | "embed" | "svg" => true,
                "object" => is_replaced(&self.dom, element),
                _ => is_image && fallback.is_none() && self.pseudo_of.contains_key(&element) && (self.image_reached(element) || self.unasked_image(element)),
            };
        let lined = !bare && self.styles_first_line(element, self.tree[node].style.display);
        self.first_lines.depth += usize::from(lined);
        // (Its marker, placed once what it holds is built, shows the counters as they are before that.)
        let marker_counters = (list_item && !self.counters.is_empty() && self.marker_counts(element)).then(|| self.counters.clone());
        let before = if bare { None } else { self.generated(element, "before", &c, &mut own, &mut paint) };
        let after = if bare { None } else { self.generated(element, "after", &c, &mut own, &mut paint) };
        let after_counters = self.pending_after.take();
        self.enter_scroll_parts(element, &c, inside, &mut own, &mut paint);
        self.unsupported.extend(own.iter().cloned());
        self.not_drawn.extend(paint.iter().cloned());
        let mut own_sorted: Vec<String> = own.iter().cloned().collect();
        own_sorted.sort_by(|a, b| super::ordinal(a, b));
        let mut paint_sorted: Vec<String> = paint.iter().cloned().collect();
        paint_sorted.sort_by(|a, b| super::ordinal(a, b));
        let element_at = elements.len();
        elements.push(CompiledElement { element, tag: tag.clone(), node, unsupported: own_sorted, not_drawn: paint_sorted });
        if has_field {
            let leaf = self.field_text(node, &c);
            self.align_field_text(element, node, leaf, &c);
            self.tree.add(node, &[leaf]);
            return Err(Opened::Done(node));
        }
        // What an iframe holds in the HTML is never rendered (its page replaces it), nor an object's fallback when it shows
        // its data, nor what an element shown by its `content` holds.
        if shown || tag == "iframe" || (tag == "object" && is_replaced(&self.dom, element)) {
            return Err(Opened::Done(node));
        }
        // Nor a canvas's, a video's or an audio's fallback content, nor a meter's or a progress bar's text: the element shows
        // its own picture and stays a replaced leaf of its natural size (Chromium, scripts on: <canvas>canvas</canvas> is a
        // blank 300 by 150).
        if matches!(tag.as_str(), "canvas" | "video" | "audio" | "meter" | "progress") {
            return Err(Opened::Done(node));
        }
        // An svg's content is its picture, not boxes of the page's layout.
        if tag == "svg" {
            return Err(Opened::Done(node));
        }
        // A MathML box (MathML Core): its children laid out by its MathML layout, a token's text its own.
        let display = self.tree[node].style.display;
        if !inside && (display == UiDisplay::Math || display == UiDisplay::InlineMath || super::mathml::is_math_table(&tag, display)) {
            return Err(Opened::Math(Box::new(c), node, own));
        }
        // A template's content is a fragment of its own, not its children in the DOM (nor rendered). (A declarative shadow
        // root's is its host's shadow tree by now, `html::flat_tree`: one left is a template, as in a browser.)
        if tag == "template" {
            return Err(Opened::Done(node));
        }
        // A list box: its options in rows (a group's label in bold, its options 20 px in).
        if !inside && tag == "select" && is_list_box(&self.dom, element) && !own.contains("<select>") {
            let mut text = c.clone();
            text.white_space = "pre".into();
            text.selectable = false;
            let (width, height) = self.list_rows(element, node, &text, elements);
            // (Size containment: as if it had no option.)
            let contained = self.tree[node].style.contain;
            let row = if height > 0.0 && !contained.has(UiContain::BlockSize) { height } else { self.list_line_height(&text) + 1.0 };
            // (`field-sizing: content`: as high as its options.)
            let fits = c.field_sizing && !self.tree[node].children.is_empty();
            let rows = list_box_rows(&self.dom, element) as f64;
            let style = &mut self.tree[node].style;
            // (The sheet's own corners: the platform's frame has them.)
            if [c.radii.top_left, c.radii.top_right, c.radii.bottom_right, c.radii.bottom_left] == [2.0; 4] {
                style.radii = UiCorners::default();
            }
            // (Its scrollbar's room is the core's to add to its intrinsic width, Edge 159, probed; a vertical one's is in the
            // height written for it.)
            let gutter = if is_turned(style) && lot48::overflow_axes(style.overflow).1 == UiOverflow::Scroll { style.scrollbar_width } else { 0.0 };
            intrinsic_size(style, if contained.has(UiContain::InlineSize) { 0.0 } else { width } + gutter, (!fits).then_some(rows * row));
            return Err(Opened::Done(node));
        }
        // A drop-down list: its chosen option's text on one line; its options are elements without a box.
        if node_control == Control::Select && !base {
            self.drop_down_text(element, node, &c, node_options.as_deref(), node_selected, elements);
            return Err(Opened::Done(node));
        }
        // A file input as Chromium builds it: the platform's button ("Choose File"), 4 px before its text ("No file chosen"),
        // both in the language of the platform's interface (Edge 158 on a French Windows: "Choisir un fichier", "Aucun
        // fichier n'a été sélectionné"), side by side on their baseline; its box as wide as they are (the C# host's
        // ef0ca364).
        if !inside && is_file_input(&self.dom, element) {
            self.file_input_boxes(element, node, &c);
            return Err(Opened::Done(node));
        }
        // A date or time input as Chromium builds it (the C# host's): its fields in the platform's short date and time
        // formats and the interface's language (Edge 158 on this French Windows: "jj-mm-aaaa" or "15-03-2021", "--:--" or
        // "08:30", "janvier 2026", "Semaine 49, 2026"), each field 1 px in from each side, the fields 1 px from top and
        // bottom; then its picker indicator, a calendar or for a time a clock, not drawn when it is disabled; the box a
        // text field's frame (Edge's shadow tree: 116.33 x 21.33 for a date, 74 x 24 for a time in monospace 13.33 px,
        // Consolas).
        if let Some(date_type) = (!inside).then(|| date_input_type(&self.dom, element)).flatten() {
            self.date_input_boxes(element, node, &c, date_type);
            return Err(Opened::Done(node));
        }
        if !inside && tag == "input" && is_button(&self.dom, element) {
            self.input_button_label(element, node, &c);
            return Err(Opened::Done(node));
        }
        let mut children: Vec<NodeId> = Vec::new();
        if let Some(b) = before {
            children.push(b);
        }
        // The mark of an option chosen, in such a list.
        if !inside && tag == "option" && self.base_select_of(element).is_some() {
            let mark = self.base_select_box(element, "checkmark", &c, &mut own, &mut paint);
            children.extend(mark);
        }
        if !inside && tag == "optgroup" && self.base_select_of(element).is_some() {
            children.extend(self.base_select_label(element, &c));
        }
        // The inline formatter already treats U+200B as a soft break.
        // Keep it out of DOM text and the user's selection.
        // (It breaks a line whatever its `white-space` is: Blink's LineBreaker, `HandleControlItem`.)
        if !inside && tag == "wbr" {
            let mut opportunity = c.clone();
            opportunity.white_space = "normal".into();
            opportunity.selectable = false;
            children.push(self.text_leaf("\u{200B}", &opportunity));
        }
        // No line ends in a ruby's lines: a break there is a space that stays (Chromium 152).
        if breaks && parent.ruby_inside {
            children.push(self.text_leaf("\u{A0}", &c));
        }
        if let Some(Some(alt)) = &fallback {
            self.alt_text_boxes(alt, &c, &mut children);
        }
        // (A closed <details> shows none of its own: `start_children`.)
        let shows_text = has_text && !has_elements && !(tag == "details" && !self.dom[element].has_attr("open"));
        if shows_text && !(inside && self.options.sparse_hidden) {
            // In a table, a row or a row group, the texts of white space alone before the first other one make no box
            // (table_white_space).
            let first = if in_table {
                children_ids.iter().position(|&ch| !is_collapsible(&text_of_child(&self.dom, ch))).unwrap_or(children_ids.len())
            } else {
                0
            };
            if first < children_ids.len() {
                let joined: String = children_ids[first..].iter().map(|&ch| text_of_child(&self.dom, ch)).collect();
                let raw = if first == 0 { pre_text(&tag, &joined, self.options.xhtml) } else { &joined };
                let t = text_of(raw, &c.white_space, flows || in_table);
                children.push(self.text_leaf(&t, &c));
            }
        }
        Ok(Box::new(Open { element, c, children_ids, children, inside, hidden, runs, flows, in_table, preserves, tag, after, after_counters, marker_counters, element_at, list_item, lined, node, ordinal, own, throwaway_own }))
    }

    /// A drop-down list's box: its chosen option's text on one line; its options are elements without a box.
    fn drop_down_text(&mut self, element: ElementId, node: NodeId, c: &Computed, options: Option<&[String]>, selected: i32, elements: &mut Vec<CompiledElement>) {
        let mut text = c.clone();
        if c.appearance != "none" {
            text.line_height_kind = LineHeightKind::Normal;
            text.line_height = 0.0;
        }
        text.white_space = "pre".into();
        text.selectable = false;
        let shown = match options {
            Some(all) if !all.is_empty() => all[(selected.max(0) as usize).min(all.len() - 1)].clone(),
            _ => String::new(),
        };
        // (Without an option chosen it has a line all the same, whose baseline is the list's.)
        let leaf = self.text_leaf(if shown.is_empty() { "\u{200B}" } else { &shown }, &text);
        if text.line_height_kind == LineHeightKind::Normal
            && let Some(face) = self.tree[leaf].text_style.face.as_deref()
            && let Some(height) = crate::site::caption_height(face, text.font_size)
        {
            *block_size(&mut self.tree[leaf].style) = UiLength::Points(height);
        }
        self.place_alone(leaf, c);
        self.tree.add(node, &[leaf]);
        for option in descendants(&self.dom, element) {
            let mut n = Node::new(UiStyle { display: UiDisplay::None, ..UiStyle::initial() });
            n.name = Some(shared_name(self.dom[option].id().unwrap_or(&self.dom[option].tag)));
            n.tag = Some(shared_name(&self.dom[option].tag));
            let id = self.tree.add_node(n);
            // Under the list in the tree too, as in the DOM.
            self.tree.add(node, &[id]);
            elements.push(CompiledElement { element: option, tag: self.dom[option].tag.clone(), node: id, unsupported: Vec::new(), not_drawn: Vec::new() });
        }
    }

    /// A file input's boxes (see `build_open`): the platform's button, then its text.
    fn file_input_boxes(&mut self, element: ElementId, node: NodeId, c: &Computed) {
        let (pick, nothing) = file_input_labels(self.dom[element].has_attr("multiple"));
        let s = &mut self.tree[node].style;
        s.display = if s.display == UiDisplay::Block { UiDisplay::Flex } else { UiDisplay::InlineFlex };
        s.align_items = UiAlign::Baseline;
        let mut shown = c.clone();
        shown.white_space = "pre".into();
        shown.selectable = false;
        // Keep the UA declarations in the same cascade as the author's pseudo-element
        // rules so setting just a colour doesn't reset the native font or padding.
        let declarations: Vec<_> = self.pseudo_of.get(&element).into_iter().flat_map(|all| all.iter())
            .filter(|(name, _)| matches!(name.as_str(), "file-selector-button" | "-webkit-file-upload-button"))
            .map(|(_, item)| item.declaration.clone()).collect();
        let (mut sink, mut not_drawn) = (HashSet::new(), HashSet::new());
        let mut label = Computed::inherit(c);
        let rules = super::compute::expand(declarations, &mut sink, &mut self.warnings);
        (self.current_element, self.of_pseudo) = (Some(element), true);
        self.apply_declarations(&mut label, c, &rules, &mut sink, &mut not_drawn, false);
        let mut style = self.finish(&mut label, c, false, "::file-selector-button", &mut sink, self.options.best_effort);
        // Its own width (Blink's FileUploadControlIntrinsicInlineSize): 34 `0`s, or its button and its label when wider.
        let width_of = |c: &Computed, text: &str| self.options.text_width.as_ref().and_then(|tw| tw(&self.face_of(c), c.font_size, text));
        if let (Some(zero), Some(text), Some(caption)) = (width_of(c, "0"), width_of(c, nothing), width_of(&label, pick)) {
            let (across, width) = (inline_edges(&style), *inline_size(&mut style));
            let button = match width.unit {
                _ if style.display == UiDisplay::None => 0.0,
                UiLengthUnit::Points if style.box_sizing == UiBoxSizing::BorderBox => points(width).max(across),
                UiLengthUnit::Points => points(width) + across,
                _ => caption + across,
            } + if style.display == UiDisplay::None { 0.0 } else { 4.0 * c.zoom as f64 };
            intrinsic_size(&mut self.tree[node].style, (34.0 * zero).max(button + text).ceil(), None);
        }
        let backdrop = self.backdrop(&label, &mut not_drawn);
        self.finish_paint(&mut style, &label, &mut not_drawn, backdrop.is_some());
        if style.display != UiDisplay::None {
            style.display = UiDisplay::InlineFlex;
            style.justify_content = UiJustifyContent::Center;
            style.align_items = UiAlign::Center;
            style.shrink = 0.0;
        }
        // Of the browser's own colours and border: a button as the others, which the host draws (its box marked, `view.rs`).
        let (dark, disabled) = (self.used_dark(c), selector::disabled(&self.dom, element));
        let (face, line) = match (dark, disabled) {
            (false, false) => (0xEFEFEFFF, label.color),
            (true, false) => (0x6B6B6BFF, label.color),
            (false, true) => (0xEFEFEF4D, 0x7676764D),
            (true, true) => (0x1301014D, 0xC3C3C34D),
        };
        let native = label.border_style_top == "outset"
            && label.border_color_top.is_none_or(|own| own == line)
            && label.background == Some(face)
            && label.radii == UiCorners::default()
            && backdrop.is_none()
            && matches!(label.appearance.as_str(), "button" | "push-button");
        if native {
            (style.rgba, style.border_rgba) = (FILL_MARKER, 0);
        }
        let mut face = Node::new(style);
        if native {
            (face.control_dark, face.disabled) = (dark, disabled);
        }
        face.name = Some(shared_name("::file-selector-button"));
        face.visibility = [crate::node::visibility_code(label.shows_contents(), label.collapsed); 2];
        face.background = backdrop.map(Box::new);
        face.shadows = shadows_of(&label);
        self.own_line(&mut face, &label);
        face.cursor = label.cursor.clone().unwrap_or_default();
        let face = self.tree.add_node(face);
        label.text_align = "center".into();
        let pick = self.text_leaf(pick, &label);
        self.tree.add(face, &[pick]);
        let chosen = self.dom[element].chosen.clone();
        let said = self.text_leaf(chosen.as_deref().unwrap_or(nothing), &shown);
        self.tree.add(node, &[face, said]);
    }

    /// The widest of a date part's texts in the field's face (0 when the host measures none).
    fn widest_text(&self, candidates: &[String], face: &str, em: f64) -> f64 {
        candidates.iter().fold(0.0, |widest: f64, candidate| widest.max(self.options.text_width.as_ref().and_then(|tw| tw(face, em, candidate)).unwrap_or(0.0)))
    }

    /// A date input's field around its text `leaf`: 1 px around its text, its focus highlight's box (Edge's shadow tree),
    /// the line 1 px above and below.
    fn date_field_box(&mut self, leaf: NodeId, shown: &Computed) -> NodeId {
        let around = UiLength::Points(shown.zoom as f64);
        let mut field = Node::new(UiStyle {
            display: UiDisplay::InlineBlock,
            padding: UiEdgeLengths::new(around, around, around, around),
            writing_mode: super::finish::writing_mode_of(&shown.writing_mode),
            ..UiStyle::initial()
        });
        field.name = Some(shared_name("::-webkit-datetime-edit-field"));
        self.own_line(&mut field, shown);
        let field = self.tree.add_node(field);
        self.tree.add(field, &[leaf]);
        field
    }

    /// A date input's picker indicator (Chromium 152, from 8 to 60 px): a calendar's content box 1em, a clock's 1.05em and
    /// 2 px and 8 px from the fields, both 2 px of padding, all zoomed; its Fluent icon drawn in a square of whole pixels at
    /// its content box's corner, a calendar's rounded down, a clock's rounded; none when disabled.
    fn picker_indicator(&mut self, clock: bool, c: &Computed, disabled: bool, dark: bool) -> NodeId {
        let px = UiLength::Points;
        let (em, zoom, mode) = (c.font_size, c.zoom as f64, super::finish::writing_mode_of(&c.writing_mode));
        let (size, gap, around) = (if clock { 1.05 * em + 2.0 * zoom } else { em }, if clock { 8.0 * zoom } else { 0.0 }, px(2.0 * zoom));
        let square = if clock { (size + 0.5).floor() } else { em.floor() };
        let mut indicator = Node::new(UiStyle {
            display: UiDisplay::Block,
            shrink: 0.0,
            width: px(size),
            height: px(size),
            padding: UiEdgeLengths::new(around, around, around, around),
            margin: match mode {
                UiWritingMode::HorizontalTb => UiEdgeLengths::new(px(gap), px(0.0), px(0.0), px(0.0)),
                UiWritingMode::SidewaysLr => UiEdgeLengths::new(px(0.0), px(0.0), px(0.0), px(gap)),
                _ => UiEdgeLengths::new(px(0.0), px(gap), px(0.0), px(0.0)),
            },
            align_self: UiAlign::Center,
            rgba: if disabled || square < 1.0 { 0 } else { FILL_MARKER },
            ..UiStyle::initial()
        });
        indicator.name = Some(shared_name("::-webkit-calendar-picker-indicator"));
        indicator.visibility = [crate::node::visibility_code(c.shows_contents(), c.collapsed); 2];
        indicator.image = (!disabled && square >= 1.0).then(|| {
            let icon = if clock { crate::dates::CLOCK_ICON } else { crate::dates::CALENDAR_ICON };
            let mut image = Image::new(icon);
            if dark && let Some(data) = crate::site::read_image(icon)
                && let Ok(svg) = String::from_utf8(data)
            {
                let light = svg.replacen("<path ", "<path fill='#ffffff' ", 1);
                image = Image::new(&format!("data:image/svg+xml,{}", super::compute::escape_data_string(&light)));
            }
            image.size = format!("{square}px {square}px");
            image.position = "0px 0px".into();
            image.repeat = "no-repeat".into();
            Box::new(image)
        });
        self.tree.add_node(indicator)
    }

    /// A date or time input's boxes (see `build_open`): its fields, its picker indicator, and its value as they make it.
    fn date_input_boxes(&mut self, element: ElementId, node: NodeId, c: &Computed, date_type: String) {
        {
            let s = &mut self.tree[node].style;
            s.display = if s.display == UiDisplay::Block { UiDisplay::Flex } else { UiDisplay::InlineFlex };
            // Its fields and its indicator centred (its baseline its text's, as the flex box's first item gives it).
            s.align_items = UiAlign::Center;
        }
        let mut shown = c.clone();
        shown.white_space = "pre".into();
        shown.selectable = false;
        let px = UiLength::Points;
        let face = self.face_of(c);
        let em = c.font_size;
        let mut edit = Node::new(UiStyle {
            display: UiDisplay::Block,
            // flex: 1 (Chromium's sheet): a box wider than its text keeps the indicator at its end.
            grow: 1.0,
            shrink: 1.0,
            min_width: px(0.0),
            overflow: UiOverflow::Hidden,
            writing_mode: super::finish::writing_mode_of(&c.writing_mode),
            ..UiStyle::initial()
        });
        edit.name = Some(shared_name("::-webkit-datetime-edit"));
        self.own_line(&mut edit, &shown);
        let edit = self.tree.add_node(edit);
        // As wide as Chromium makes it (DateTimeEditElement): its parts' maximum widths (a field's widest text and 1 px
        // each side, a year's maximum 275760 as wide as six digits) added and rounded up, whatever it shows.
        let mut widest_text = 0.0;
        let (language, date_pattern, time_pattern) = crate::dates::platform_formats();
        let e = &self.dom[element];
        let parts = crate::dates::date_input_parts(
            &date_type,
            e.attr("value").unwrap_or("").trim(),
            e.attr("step"),
            language,
            date_pattern,
            time_pattern,
            e.attr("max").unwrap_or("").trim(),
            e.attr("min").unwrap_or("").trim(),
        );
        let mut date_fields: Vec<crate::dates::DateField> = Vec::new();
        for part in parts {
            widest_text += self.widest_text(&part.widths, &face, em) + if part.field.is_some() { 2.0 } else { 0.0 };
            let leaf = self.text_leaf(&part.text, &shown);
            let Some(kind) = part.field else {
                self.tree.add(edit, &[leaf]);
                continue;
            };
            let field = self.date_field_box(leaf, &shown);
            self.tree.add(edit, &[field]);
            date_fields.push(crate::dates::DateField {
                kind,
                minimum: part.minimum,
                maximum: part.maximum,
                step: part.step,
                step_base: part.step_base,
                placeholder: part.placeholder.clone(),
                symbols: part.symbols.clone(),
                value: part.value,
                node: Some(field),
            });
        }
        let edit_style = &mut self.tree[edit].style;
        let widest = if is_turned(edit_style) { &mut edit_style.min_height } else { &mut edit_style.min_width };
        *widest = px(widest_text.ceil());
        let disabled = selector::disabled(&self.dom, element);
        // Disabled in the platform's look: the field painted as the theme has it (#F8F8F8 on white) (Edge 158), whatever its CSS background.
        if disabled && self.native_field_look(c, true) {
            self.tree[node].style.rgba = SheetColors::disabled_field(self.used_dark(c));
        }
        let indicator = self.picker_indicator(date_type == "time", c, disabled, self.used_dark(c));
        self.tree.add(node, &[edit, indicator]);
        // Its fields as Chromium edits them, and its value as they make it.
        let mut date = crate::dates::DateInput {
            ty: date_type.clone(),
            read_only: self.dom[element].has_attr("readonly"),
            value: String::new(),
            fields: date_fields,
        };
        date.value = date.value_of_fields();
        self.tree[node].date_input = Some(Box::new(date));
    }

    /// An input button's label (its value, or the default of its type) in a `<button>`'s own block, whatever its `display`: its
    /// `text-align` and its `text-indent` are those of any block's lines (the browser's rule centres them).
    fn input_button_label(&mut self, element: ElementId, node: NodeId, c: &Computed) {
        let e = &self.dom[element];
        let ty = e.attr("type").unwrap_or("").trim().lower_invariant();
        let label = e.attr("value").map(str::to_string).unwrap_or_else(|| match ty.as_str() {
            "submit" => "Submit".into(),
            "reset" => "Reset".into(),
            _ => String::new(),
        });
        let s = &mut self.tree[node].style;
        let on_line = matches!(s.display, UiDisplay::Inline | UiDisplay::InlineBlock | UiDisplay::InlineFlex);
        s.display = if on_line { UiDisplay::InlineBlock } else { UiDisplay::Block };
        super::finish::inline_box_only(s);
        // (One without a label is as high as a line of its text all the same.)
        let leaf = self.text_leaf(if label.is_empty() { "\u{200B}" } else { &label }, c);
        self.button_content(node, c, &[leaf]);
    }

    /// Blink's alternative text tree (HTMLImageFallbackHelper::CreateAltTextShadowTree): the broken image icon, 16 by 16
    /// in its zoom,
    /// then the text. Blink floats the icon to the line's start, yet Edge's box for the image holds it (79.1 wide for
    /// "Some alt" in Arial 16 px). The icon starts at the top of the line, independently of the font descent.
    fn alt_text_boxes(&mut self, alt: &str, c: &Computed, children: &mut Vec<NodeId>) {
        let mut icon = Node::new(UiStyle {
            display: UiDisplay::Block,
            float: if c.direction == "rtl" { UiFloat::Right } else { UiFloat::Left },
            width: UiLength::Points(16.0 * c.zoom as f64),
            height: UiLength::Points(16.0 * c.zoom as f64),
            rgba: if c.shows_contents() { FILL_MARKER } else { 0 },
            ..UiStyle::initial()
        });
        icon.name = Some(shared_name("#broken-image-icon"));
        icon.no_pointer = c.out_of_reach();
        icon.visibility = [crate::node::visibility_code(c.shows_contents(), c.collapsed); 2];
        children.push(self.tree.add_node(icon));
        if !alt.is_empty() {
            let shown = text_of(alt, &c.white_space, true);
            let leaf = self.text_leaf(&shown, c);
            children.push(leaf);
        }
    }

    /// The table's parts that the `display: contents` boxes among `children` hold, moved out of them, so that the
    /// anonymous boxes of `node`'s children go around them (Blink's layout tree has no box for such an element; Chromium
    /// 152, WPT css-display `display-contents-tr-001`: the cells of two such rows are in one anonymous row). A box of that
    /// kind says that it holds some and leaves them to the one it is in.
    fn move_table_parts(&mut self, node: NodeId, children: &mut Vec<NodeId>) {
        let holds = |tree: &Tree, n: NodeId| is_table_part(tree, n) || tree[n].table_parts == TableParts::Held;
        if self.tree[node].style.display == UiDisplay::Contents {
            if children.iter().any(|&n| holds(&self.tree, n)) {
                self.tree[node].table_parts = TableParts::Held;
            }
            return;
        }
        if !children.iter().any(|&n| self.tree[n].table_parts == TableParts::Held) {
            return;
        }
        let mut left: Vec<NodeId> = children.drain(..).rev().collect();
        while let Some(n) = left.pop() {
            children.push(n);
            if self.tree[n].table_parts == TableParts::Held {
                self.tree[n].table_parts = TableParts::Moved;
                let own = std::mem::take(&mut self.tree[n].children);
                for &part in &own {
                    self.tree[part].parent = None;
                }
                left.extend(own.into_iter().rev());
            }
        }
    }

    /// The element's own work once its children are built (see `build`).
    #[inline(never)]
    fn build_close(&mut self, open: Box<Open>, elements: &mut Vec<CompiledElement>) -> NodeId {
        let Open { element, c, children_ids, mut children, inside, hidden, runs: _, flows, in_table, preserves, tag, after, after_counters, marker_counters, element_at, list_item, lined, node, ordinal, mut own, throwaway_own: _ } = *open;
        if lined {
            self.first_lined.insert(element);
        } else if !self.first_lined.is_empty() {
            self.first_lined.remove(&element);
        }
        if list_item && !c.marker_inside() || self.has_first_letter(element) {
            self.line_starts.insert(element);
        } else {
            self.line_starts.remove(&element);
        }
        if let Some(a) = after {
            // ::after's counters, and its content when it shows them, after the element's children.
            if let Some(late) = after_counters {
                self.late_after_counters(element, late, &mut own);
            }
            children.push(a);
        }
        self.move_table_parts(node, &mut children);
        if c.ruby != 0 || !self.rubies.is_empty() || !self.annotations.is_empty() || !self.columns.is_empty() {
            self.close_ruby(element, node, &c, &mut children);
        }
        if in_table {
            table_white_space(&self.tree, &mut children, preserves_breaks(&c.white_space));
        }
        if self.arabic && children.len() > 1 {
            self.join_texts(&children, false);
        }
        if !preserves {
            let inline = self.in_inline_box(element, node);
            drop_blank_between_blocks(&self.tree, &mut children, inline);
        }
        if !inside && tag == "details" {
            self.details_content(element, node, &c, &mut children);
        }
        if !inside && self.base_selects.contains(&element) {
            self.base_select_boxes(element, &c, &mut children);
        }
        // An editing host with nothing in it is as high as a line of its text, where the caret goes (Blink's
        // `LayoutBlockFlow::HasLineIfEmpty`; Chromium 152, WPT css-ui `caret-shape-block-empty-001`).
        if matches!(self.tree[node].style.display, UiDisplay::Block | UiDisplay::FlowRoot | UiDisplay::InlineBlock | UiDisplay::TableCell | UiDisplay::TableCaption)
            && children.iter().all(|&n| last_box(&self.tree, n, true).is_none())
            && !inside
            && selector::editing_host(&self.dom, element)
        {
            let line = self.text_leaf("\u{200B}", &Computed { selectable: false, ..c.clone() });
            self.tree[line].name = Some(shared_name("::empty-line"));
            // (Margins pass it: the core knows it by this.)
            self.tree[line].style.margin_trim |= UiMarginTrim::LineIfEmpty;
            children.push(line);
        }
        // Table parts out of place get the anonymous boxes CSS gives them (CSS 2.1 §17.2.1), hidden ones too: the core
        // takes no table cell outside a row, shown or not (fx-media-queries under 600 px: its thead hidden, its rows
        // blocks, their th still cells, and the core refused the page). The C# Build.
        anonymous_table_boxes(&mut self.tree, node, &mut children);
        let d = self.tree[node].style.display;
        if !(flows || in_table || inside || hidden)
            && matches!(d, UiDisplay::Flex | UiDisplay::InlineFlex | UiDisplay::Grid | UiDisplay::InlineGrid | UiDisplay::Contents)
        {
            self.text_items(node, &c, &children_ids, preserves, &mut children);
        }
        // A <button>: its content in one anonymous block, centred in it from top to bottom.
        let d = self.tree[node].style.display;
        if !inside && tag == "button" && (d == UiDisplay::InlineBlock || d == UiDisplay::Block) {
            self.button_content(node, &c, &children);
            return node;
        }
        if !inside && tag == "fieldset" && self.fieldset_content(node, &mut children) {
            return node;
        }
        // Its first letter's box (::first-letter), then a list item's marker before it in its first line.
        if !inside
            && let Some(reasons) = self.first_letter(element, node, &c, &mut children, &elements[element_at..])
            && !reasons.is_empty()
        {
            add_sorted(&mut elements[element_at].unsupported, &reasons);
            self.unsupported.extend(reasons);
        }
        if list_item {
            let after = marker_counters.map(|own| std::mem::replace(&mut self.counters, own));
            self.list_item_marker(element, node, &c, ordinal, &mut children, &mut elements[element_at]);
            if let Some(after) = after {
                self.counters = after;
            }
        }
        self.tree.add(node, &children);
        self.inset_lines(node, &c);
        node
    }

    /// ::after's counters once the element's children are counted, and its content when it shows them.
    fn late_after_counters(&mut self, element: ElementId, late: (NodeId, Computed, Option<String>), own: &mut HashSet<String>) {
        let (late_node, late_style, late_content) = late;
        self.counters_at_place(element, true);
        self.prune_counters(element);
        self.apply_counters(element, None, &late_style);
        if let Some(counted) = late_content {
            self.reading_late = true;
            let mut images = Vec::new();
            let text = self.content(element, &late_style, &counted, own, Some(&mut images)).unwrap_or_default();
            self.reading_late = false;
            self.add_generated_content(late_node, &text, &images, "after", &late_style, own);
        }
        self.generated_marker(late_node, element, "after", &late_style, own);
        self.unsupported.extend(own.iter().cloned());
    }

    /// HTML rendering, the details element: its first summary child, one of its own when it has none, then what else it holds
    /// in a block of its own. That block is made where it changes something: in a flex or a grid container it is one item,
    /// past a summary that is on a line it is under it, and closed it is empty but there, the margin under the summary over
    /// it (Chromium 152, probed: `summary { margin-bottom: 10px }` makes a closed <details> 10 px higher).
    #[inline(never)]
    fn details_content(&mut self, element: ElementId, node: NodeId, c: &Computed, children: &mut Vec<NodeId>) {
        let display = self.tree[node].style.display;
        let open = self.dom[element].has_attr("open");
        let named = |c: &Self, n: Option<&NodeId>, name: &str| n.is_some_and(|&n| c.tree[n].tag.is_none() && c.tree[n].name.as_deref() == Some(name));
        let start = usize::from(named(self, children.first(), "::before"));
        let mut end = children.len() - usize::from(named(self, children.last(), "::after"));
        match children.iter().position(|&n| self.tree[self.built_node(n)].tag.as_deref() == Some("summary")) {
            Some(at) => children[start..=at].rotate_right(1),
            // (A line that says "Details" after its symbol, whatever `list-style` says.)
            None => {
                let summary = self.block_in(node, c, UiDisplay::Block, "#default-summary");
                let c = Computed { selectable: false, ..c.clone() };
                let marker = self.disclosure_marker(open, &c, true, c.direction == "rtl");
                self.turn_marker(marker, &c, true);
                let text = self.text_leaf("Details", &c);
                self.tree.add(summary, &[marker, text]);
                children.insert(start, summary);
                end += 1;
            }
        }
        // (Its `::after` is under that block too.)
        let on_line = |n: Option<&NodeId>| n.is_some_and(|&n| super::pseudo::on_line(&self.tree[n]) && super::pseudo::in_line_flow(&self.tree[n]));
        // (The first line of that block is indented.)
        let indented = !matches!(self.tree[node].style.text_indent, UiLength::Auto | UiLength::Zero) && on_line(children.get(start + 1));
        let on_line = on_line(children.get(start)) || on_line(children.get(end));
        let holds = is_container(display) || display == UiDisplay::Inline || on_line || indented;
        // (A box of its own, whatever the page's rules give it: `::details-content`, CSS Pseudo 4 §4.4.)
        if self.pseudo_of.get(&element).is_some_and(|all| all.iter().any(|p| p.0 == "details-content")) {
            let content = self.details_box(element, c, open);
            let held: Vec<NodeId> = if open { children.splice(start + 1..end, content).collect() } else { children.splice(end..end, content).collect() };
            if let Some(content) = content {
                self.tree.add(content, &held);
            }
            return;
        }
        if !holds && open || !(holds || matches!(display, UiDisplay::Block | UiDisplay::FlowRoot | UiDisplay::InlineBlock)) {
            return;
        }
        let content = self.block_in(node, c, if open { UiDisplay::Block } else { UiDisplay::FlowRoot }, "#details-content");
        if holds {
            let held: Vec<NodeId> = children.splice(start + 1..end, [content]).collect();
            self.tree.add(content, &held);
        } else {
            children.insert(end, content);
        }
    }

    /// An anonymous block of lines, or a flow root of them, for the element `node` of these values.
    fn block_in(&mut self, node: NodeId, c: &Computed, display: UiDisplay, name: &str) -> NodeId {
        let s = &self.tree[node].style;
        let mut block = Node::new(UiStyle {
            display,
            writing_mode: s.writing_mode,
            text_direction: s.text_direction,
            text_align: text_align_of(c),
            text_indent: s.text_indent,
            word_spacing: s.word_spacing,
            white_space: s.white_space,
            text_flags: super::finish::anonymous_text_flags(s),
            ..anonymous_style()
        });
        block.name = Some(shared_name(name));
        self.own_line(&mut block, c);
        self.tree.add_node(block)
    }

    /// Whether an element is in the block of what a <details> holds: a child of it, not its summary.
    pub(super) fn in_details_content(&mut self, element: ElementId) -> bool {
        if !self.base_selects.is_empty() && self.dom[element].parent.is_some_and(|p| self.base_selects.contains(&p) && self.base_select_button(p) != Some(element)) {
            return true;
        }
        let Some(details) = self.dom[element].parent.filter(|&parent| self.dom[parent].tag == "details") else {
            return false;
        };
        if self.dom[element].tag != "summary" {
            return true;
        }
        // (Its first one looked for once in a pass, however many it holds.)
        let dom = &self.dom;
        let find = || dom.elements(details).find(|&child| dom[child].tag == "summary");
        let first = match self.matched.as_mut() {
            Some(matched) => *matched.summaries.entry(details).or_insert_with(find),
            None => find(),
        };
        first != Some(element)
    }

    /// HTML rendering, the fieldset and legend elements. The legend reserves
    /// at least the top border's height. Grid tracks, flex gaps and padding
    /// start with the other children, even when the legend follows them.
    fn fieldset_content(&mut self, node: NodeId, children: &mut Vec<NodeId>) -> bool {
        let s = &self.tree[node].style;
        if s.display == UiDisplay::Contents {
            return false;
        }
        // Its block axis: its height, from its top, or its width in vertical lines.
        let turned = is_turned(s);
        let (tall, least) = if turned { (s.width, s.min_width) } else { (s.height, s.min_height) };
        let (border, padding) = match s.writing_mode {
            UiWritingMode::HorizontalTb => (s.border.top, s.padding.top),
            UiWritingMode::VerticalRl | UiWritingMode::SidewaysRl => (s.border.right, s.padding.right),
            _ => (s.border.left, s.padding.left),
        };
        let at_start = |edges: &mut UiEdgeLengths, mode: UiWritingMode, length: UiLength| match mode {
            UiWritingMode::HorizontalTb => edges.top = length,
            UiWritingMode::VerticalRl | UiWritingMode::SidewaysRl => edges.right = length,
            _ => edges.left = length,
        };
        let at = children.iter().position(|&id| {
            // A restyle can keep this element through an anonymous stand-in.
            let original = self.pass.as_ref().and_then(|pass| pass.stand_ins.get(&id));
            let child = &self.tree[original.copied().unwrap_or(id)];
            child.tag.as_deref() == Some("legend")
                && !matches!(child.style.display, UiDisplay::None | UiDisplay::Contents)
                && !matches!(child.style.position, UiPosition::Absolute | UiPosition::Fixed)
                && !child.style.floats()
        });
        // Without a legend, its anonymous content box shows where its content does not lay out as the fieldset's own would:
        // a flex or a grid container, one of a given height.
        let container = matches!(s.display, UiDisplay::Flex | UiDisplay::InlineFlex | UiDisplay::Grid | UiDisplay::InlineGrid);
        if at.is_none() && !container && tall.unit == UiLengthUnit::Auto {
            return false;
        }
        let inline = matches!(s.display, UiDisplay::InlineBlock | UiDisplay::InlineFlex | UiDisplay::InlineGrid);
        // Size-contained, it keeps its padding whatever it holds: the legend drawn over it, and the content after the legend.
        let contained = s.contain.has(UiContain::BlockSize) && padding.unit == UiLengthUnit::Points;
        let kept = if contained { points(padding) } else { 0.0 };
        let legend = at.map(|at| children.remove(at));
        let row = legend.map(|legend| Node::new(UiStyle {
            display: UiDisplay::Flex,
            text_direction: s.text_direction,
            direction: UiFlexDirection::Row,
            align_items: UiAlign::Center,
            justify_content: match self.tree[legend].style.justify_self {
                UiJustify::Center => UiJustifyContent::Center,
                UiJustify::End => UiJustifyContent::FlexEnd,
                _ => UiJustifyContent::FlexStart,
            },
            min_height: if turned { UiLength::Auto } else { UiLength::Points(border) },
            min_width: if turned { UiLength::Points(border) } else { UiLength::Auto },
            shrink: 0.0,
            writing_mode: s.writing_mode,
            // The fieldset's baselines are its content's.
            contain: UiContain::Anonymous | UiContain::NoBaseline,
            ..anonymous_style()
        }))
        .map(|mut row| {
            row.name = Some(shared_name("#fieldset-legend"));
            at_start(&mut row.style.margin, s.writing_mode, UiLength::Points(-border - kept));
            // A rendered legend is never broken between columns (Edge 158, WPT css-break `fieldset-006`: a legend 100 high,
            // 50 down in columns 100 high, is whole in the second column, not cut as an empty block): kept whole as the
            // core keeps a box with `break-inside: avoid`.
            row.multicol = Some(Box::new(UiMulticol { flags: multicol_flags::AVOID_BREAK_INSIDE, ..UiMulticol::default() }));
            row
        });
        let mut body = Node::new(UiStyle {
            display: match s.display {
                UiDisplay::Flex | UiDisplay::InlineFlex => UiDisplay::Flex,
                UiDisplay::Grid | UiDisplay::InlineGrid => UiDisplay::Grid,
                _ => UiDisplay::FlowRoot,
            },
            text_direction: s.text_direction,
            text_align: s.text_align,
            text_indent: s.text_indent,
            word_spacing: s.word_spacing,
            white_space: s.white_space,
            text_flags: super::finish::anonymous_text_flags(s),
            direction: s.direction,
            align_items: s.align_items,
            align_content: s.align_content,
            justify_items: s.justify_items,
            justify_content: s.justify_content,
            wrap: s.wrap,
            grid_auto_flow: s.grid_auto_flow,
            row_gap: s.row_gap,
            column_gap: s.column_gap,
            // As high as the fieldset's own height leaves it, not its minimum.
            grow: if tall.unit == UiLengthUnit::Auto && !matches!(least.unit, UiLengthUnit::Auto) && least != UiLength::Zero { 0.0 } else { 1.0 },
            min_height: if turned { UiLength::Auto } else { UiLength::Zero },
            min_width: if turned { UiLength::Zero } else { UiLength::Auto },
            writing_mode: s.writing_mode,
            ..anonymous_style()
        });
        body.name = Some(shared_name("#fieldset-content"));
        if row.is_some() {
            at_start(&mut body.style.padding, s.writing_mode, padding);
        } else if tall.unit != UiLengthUnit::Auto && !turned {
            // Percentage heights in it are of the fieldset's own height while its widths are measured too, but beside a
            // legend (Edge 159, probed; WPT css-sizing `intrinsic-percent-replaced-022`).
            body.style.margin_trim.0 |= UiMarginTrim::Passes.0;
        }
        body.strut = self.tree[node].strut.clone();
        body.style.line_height_unit = self.tree[node].style.line_height_unit;
        body.grid = self.tree[node].grid.take();
        // Its columns are its content's; where it breaks, what it spans and what its fragments repeat are its own (Chromium
        // 152, probed; WPT css-break `box-decoration-break-clone-024`).
        if let Some(both) = self.tree[node].multicol.take() {
            let own = UiMulticol { flags: both.flags & multicol_flags::CHILD, ..UiMulticol::default() };
            let columns = UiMulticol { flags: both.flags & !multicol_flags::CHILD, ..*both };
            let some = |multicol: UiMulticol| (multicol != UiMulticol::default()).then(|| Box::new(multicol));
            (self.tree[node].multicol, body.multicol) = (some(own), some(columns));
        }
        let s = &mut self.tree[node].style;
        if s.display == UiDisplay::InlineBlock {
            super::finish::on_last_line(s);
        }
        s.display = if inline { UiDisplay::InlineFlex } else { UiDisplay::Flex };
        s.direction = UiFlexDirection::Column;
        if row.is_some() && !contained {
            let mode = s.writing_mode;
            // The padding that went to the content is in no height of the fieldset's own any more: a content box's lengths
            // take it in (Edge 159, probed: `height: 100px` with 10 of padding and 5 of border is 130 high).
            if s.box_sizing == UiBoxSizing::ContentBox && padding.unit == UiLengthUnit::Points {
                let taken = |size: UiLength| if size.unit == UiLengthUnit::Points { UiLength::Points(points(size) + points(padding)) } else { size };
                if turned {
                    (s.width, s.min_width, s.max_width) = (taken(s.width), taken(s.min_width), taken(s.max_width));
                } else {
                    (s.height, s.min_height, s.max_height) = (taken(s.height), taken(s.min_height), taken(s.max_height));
                }
            }
            at_start(&mut s.padding, mode, UiLength::Zero);
        }
        s.align_items = UiAlign::Stretch;
        s.justify_content = UiJustifyContent::FlexStart;
        s.wrap = UiFlexWrap::NoWrap;
        s.row_gap = UiLength::Zero;
        s.column_gap = UiLength::Zero;
        if let (Some(row), Some(legend)) = (row, legend) {
            let row = self.tree.add_node(row);
            self.tree.add(row, &[legend]);
            self.tree.add(node, &[row]);
        }
        let body = self.tree.add_node(body);
        self.tree.add(body, children);
        self.tree.add(node, &[body]);
        true
    }

    /// A <button>'s content in one anonymous block, centred in it from top to bottom (from its top when it is taller).
    fn button_content(&mut self, node: NodeId, c: &Computed, children: &[NodeId]) {
        let on_line = self.tree[node].style.display == UiDisplay::InlineBlock;
        let empty = children.iter().all(|&n| self.tree[n].text.as_ref().is_some_and(|t| is_collapsible(t)));
        // An empty one that is on no line has no baseline: a flex or a grid container takes its border box's bottom (Edge
        // 159, probed; WPT css-grid `stretch-grid-item-button-overflow`).
        if empty && !on_line {
            self.tree[node].style.display = UiDisplay::FlowRoot;
            self.tree.add(node, children);
            return;
        }
        let s = &mut self.tree[node].style;
        s.display = if on_line { UiDisplay::InlineFlex } else { UiDisplay::Flex };
        s.direction = UiFlexDirection::Column;
        super::finish::on_last_line(s);
        // Safely: a content taller than the button starts at its top and overflows below it only (Blink centres it by
        // auto margins). YouTube's player: icons of 40 px on a line of 64, in buttons of 40.
        s.justify_content = UiJustifyContent(UiJustifyContent::Center.0 | UiAlign::Safe.0);
        s.align_items = UiAlign::Stretch;
        let mut content = Node::new(UiStyle {
            display: UiDisplay::Block,
            writing_mode: s.writing_mode,
            text_direction: s.text_direction,
            text_align: text_align_of(c),
            text_indent: s.text_indent,
            word_spacing: s.word_spacing,
            text_flags: super::finish::anonymous_text_flags(s),
            shrink: 0.0,
            ..anonymous_style()
        });
        content.style.contain |= UiContain::Anonymous;
        // (Its lines are trimmed there: Chromium 152, WPT css-inline `text-box-trim-on-button`.)
        content.style.margin_trim.0 |= u32::from(c.text_box) << 8;
        content.name = Some(shared_name("#button-content"));
        self.own_line(&mut content, c);
        // An empty button has no line box: Blink's HTMLButtonElement::AdjustStyle puts its baseline at the bottom of
        // its content box (InlineBlockBaselineEdge kContentBox). Its empty content fills that box, whose bottom is the
        // baseline the flex box synthesizes from it.
        if empty {
            content.style.grow = 1.0;
        }
        let content = self.tree.add_node(content);
        self.tree.add(content, children);
        self.tree.add(node, &[content]);
    }

    /// A list item's marker placed in its first line, or reported (on the element too) where it cannot be.
    fn list_item_marker(&mut self, element: ElementId, item: NodeId, c: &Computed, ordinal: Option<i32>, children: &mut Vec<NodeId>, compiled: &mut CompiledElement) {
        let mut marker_sink = HashSet::new();
        let marker = self.marker(element, "marker", c, ordinal.unwrap_or(0), &mut marker_sink);
        let missing = match marker {
            Some(marker) => {
                self.place_marker(&marker, item, children, c.marker_inside());
                None
            }
            None => (marker_sink.is_empty() && c.list_style_type != "none" && c.visible).then(|| "list-item markers".to_string()),
        };
        if missing.is_none() && marker_sink.is_empty() {
            return;
        }
        if let Some(m) = &missing {
            add_sorted(&mut compiled.not_drawn, std::slice::from_ref(m));
        }
        add_sorted(&mut compiled.unsupported, &marker_sink);
        if let Some(m) = missing {
            self.not_drawn.insert(m);
        }
        self.unsupported.extend(marker_sink);
    }

    /// A text leaf in the element's text style: its size, line height, spacing, face, colour, underline.
    pub(crate) fn text_leaf(&mut self, text: &str, c: &Computed) -> NodeId {
        if let Some(cell) = self.combined_text(text, c) {
            return cell;
        }
        self.text_leaf_split(text, c, true)
    }

    /// A text leaf (see the C# `TextLeaf`). A text its face lacks characters of (`CompileOptions::font_fallback`; `split`)
    /// is an anonymous inline box ("#text-runs", no font of its own) holding a leaf per run, each in the face that draws it.
    /// So is one whose small capitals are made (`small_caps`), each leaf at its size.
    pub(crate) fn text_leaf_split(&mut self, text: &str, c: &Computed, split: bool) -> NodeId {
        // Where its words may be hyphenated (`hyphens`): nowhere (nor with `word-break: auto-phrase`, CSS Text 4 §5.2),
        // or where the platform says beside the soft hyphens.
        let phrases = c.text_other.get("word-break").is_some_and(|v| v == "auto-phrase");
        let source = (split && self.first_lines.depth > 0).then(|| text.to_string());
        let hyphenated: Option<String> = match c.text_other.get("hyphens").map(String::as_str) {
            _ if phrases => text.contains('\u{AD}').then(|| text.replace('\u{AD}', "")),
            Some("none") if text.contains('\u{AD}') => Some(text.replace('\u{AD}', "")),
            Some("auto") => c.lang.as_deref().and_then(|language| {
                let limits = crate::hyphenate::limits(c.text_other.get("hyphenate-limit-chars").map_or("auto", String::as_str))?;
                crate::hyphenate::soft_hyphens(text, language, limits)
            }),
            _ => None,
        };
        let text = hyphenated.as_deref().unwrap_or(text);
        // The words of the scripts that put no space between them, where its lines wrap.
        let worded = (!matches!(c.white_space.as_str(), "nowrap" | "pre")).then(|| crate::dictionary::word_breaks(text)).flatten();
        let text = worded.as_deref().unwrap_or(text);
        // Arabic letters in their joined forms (the leaf is laid out and drawn a character at a time).
        let shaped = if c.left_to_right_over { crate::arabic::shape_turned(text) } else { crate::arabic::shape(text) };
        self.arabic |= matches!(shaped, std::borrow::Cow::Owned(_));
        let text: &str = &shaped;
        // (In a ruby's lines, a newline kept is a space that stays, as a `<br>` is.)
        let unbroken = (c.ruby_inside && text.contains('\n') && !matches!(c.white_space.as_str(), "normal" | "nowrap")).then(|| text.replace('\n', "\u{A0}"));
        let text = unbroken.as_deref().unwrap_or(text);
        let size = c.font_size;
        let line_height = line_height_ratio(c);
        let (face, late, unseen) = crate::site::with_lateness(|| self.leaf_face(c));
        if late {
            // (Not what this element waits for: it is built again when the first comes.)
            crate::site::coming_in(|| self.ask_parts(text, c));
        }
        let own_face = self.face_of(c);
        let tracking = crate::var_instance::tracking(&own_face, size);
        let said = self.said;
        self.said = text.chars().next_back().map_or(said, Said::One);
        let text = text_transformed(text, c, || self.last_said(said));
        // Its glyphs' fill: -webkit-text-fill-color over its colour. (None while its font is to come, unless the page says so:
        // `font-display`.)
        let mut color = fade(c.text_fill_color.unwrap_or(c.color), if c.shows_contents() && !unseen { c.group_opacity() } else { 0.0 });
        // Transparent text over a background clipped to it: the core paints no transparent text, and its glyphs are the
        // background's mask. An alpha of 1 (of 255) has the core place them; the view paints them only as the mask. The same for
        // glyphs that show nothing with lines under them, or a stroke, that do.
        if color & 0xFF == 0 && c.shows_contents() && (c.in_text_clip || c.background_clip.as_deref() == Some("text") || super::text_stroke::line_color(c).is_some() || decoration_of(c).0 & 0xFF != 0) {
            color |= 1;
        }
        let leaf = UiStyle {
            display: UiDisplay::Inline,
            text_align: text_align_of(c),
            white_space: ui_white_space(&c.white_space),
            line_height_unit: line_height_unit(c.line_height_kind),
            // Inherited: the core lays its lines out in it (document ABI 25), in its direction (document ABI 27).
            writing_mode: super::finish::writing_mode_of(&c.writing_mode),
            text_direction: if c.direction == "rtl" { UiTextDirection::Rtl } else { UiTextDirection::Ltr },
            // The room after each space and no-break space (document ABI 38), and the font's pairs kept off with
            // font-kerning: none (document ABI 39; auto and normal kern, as Edge 158 does).
            word_spacing: word_spacing_of(c).unwrap_or(0.0),
            font_kerning: if c.text_other.get("font-kerning").map(String::as_str) == Some("none") {
                UiFontKerning::None
            } else {
                UiFontKerning::Auto
            },
            // How its words break (document ABI 41): overflow-wrap (and its alias word-wrap) and word-break, inherited.
            text_flags: text_wrap_of(c),
            text_indent: if tab_size_of(c) == Some(0xFF) { tab_length_of(c).unwrap_or(UiLength::Auto) } else { UiLength::Auto },
            ..UiStyle::initial()
        };
        // A size of 0 is sent as it is (document ABI 40): no advance but the letter and word spacing, lines of no
        // height when normal or a number. Its font is the face's 1 px one (the host's document keys it so).
        let (lines, decoration_style) = decoration_of(c);
        let [underline, overline, line_through] = c.text_lines();
        let ts = TextStyle {
            font_size: size,
            rgba: color,
            line_height,
            letter_spacing: c.letter_spacing() + tracking,
            face,
            underline,
            overline,
            line_through,
            unsmoothed: unsmoothed(c),
            unligated: unligated(c) || self.unligated_by_rule(c),
            decoration_rgba: if lines == color { 0 } else { lines },
            shadow: text_shadow_of(c),
            decoration_style,
            underline_offset: if underline { underline_offset_of(c) } else { None },
            decoration_thickness: if underline || overline || line_through { self.decoration_thickness_in(c) } else { None },
            emphasis: self.emphasis_of(c),
            inset: None,
            stroke: super::text_stroke::text_stroke_of(c, if c.shows_contents() && !unseen { c.group_opacity() } else { 0.0 }),
            hyphen: c.text_other.get("hyphenate-character").and_then(|value| crate::hyphenate::character(value)).flatten().map(Into::into),
        };
        let make = |part: &str, part_face: Option<String>, small: bool| -> Node {
            let size = if small { super::small_caps::size(size) } else { size };
            // (The font's own tracking is its characters' alone, not those of a run another font draws.)
            let letter_spacing = if part_face == ts.face {
                if small { c.letter_spacing() + crate::var_instance::tracking(&own_face, size) } else { ts.letter_spacing }
            } else {
                c.letter_spacing() + part_face.as_deref().map_or(0.0, |f| crate::var_instance::stand_in_tracking(f, size))
            };
            let mut style = TextStyle { face: part_face, font_size: size, letter_spacing, ..ts.clone() };
            // Smaller capitals keep the lines under them where the text's own size puts them.
            if small && (ts.underline || ts.overline || ts.line_through) {
                let thick = ts.decoration_thickness.unwrap_or((ts.font_size / 10.0).max(1.0));
                style.underline_offset = ts.underline.then(|| ts.underline_offset.unwrap_or((thick / 2.0).ceil().max(1.0)));
                style.decoration_thickness = Some(if ts.decoration_thickness.is_some() { thick } else { thick.floor() });
            }
            let mut n = Node::text(part, style, Some(leaf));
            n.name = Some(shared_name("#text"));
            n.selectable = c.selectable && !c.inert && !c.skipped && !c.skips_contents();
            n.no_pointer = c.out_of_reach() || c.skips_contents();
            n.visibility = [crate::node::visibility_code(c.shows_contents(), c.collapsed); 2];
            n.line_height_fixed = c.line_height_kind == LineHeightKind::Length;
            n.selection_rgba = c.selection_background.unwrap_or(0);
            n.selection_text_rgba = c.selection_text.unwrap_or(0);
            n.cursor = c.cursor.clone().unwrap_or_default();
            n
        };
        // Characters its face lacks: drawn from the fonts Edge falls back to, a leaf a run, in an inline box of no font
        // (its lines keep the element's own strut; a run's font lifts a line only with line-height normal, as Blink's
        // fallback fonts do: the host's document gives a run of an explicit line height its element's metrics).
        let runs: Option<Vec<(String, Option<String>, bool)>> = if !split {
            None
        } else if let Some(made) = c.text_other.get("font-variant-caps").and_then(|caps| super::small_caps::made(&own_face, caps))
            && c.text_other.get("font-synthesis-small-caps").is_none_or(|v| v != "none")
        {
            let mut runs = Vec::new();
            for (part, small) in super::small_caps::parts(&text, made) {
                match ts.face.as_ref().and_then(|face| self.fallback_runs(&part, face, c)) {
                    Some(faces) => runs.extend(faces.into_iter().map(|(part, face)| (part, face, small))),
                    None => runs.push((part, None, small)),
                }
            }
            runs.iter().any(|run| run.1.is_some() || run.2).then_some(runs)
        } else {
            let runs = ts.face.as_ref().and_then(|face| self.fallback_runs(&text, face, c));
            runs.map(|runs| runs.into_iter().map(|(part, face)| (part, face, false)).collect())
        };
        if let Some(runs) = runs {
            let mut wrapper = Node::new(UiStyle {
                display: UiDisplay::Inline,
                writing_mode: leaf.writing_mode,
                text_direction: leaf.text_direction,
                white_space: leaf.white_space,
                text_align: leaf.text_align,
                ..UiStyle::initial()
            });
            wrapper.name = Some(shared_name("#text-runs"));
            // (A line of an old page that holds a text of the box takes the box's own font too.)
            if self.line_quirk {
                self.own_line(&mut wrapper, c);
            }
            wrapper.selectable = c.selectable && !c.inert;
            wrapper.no_pointer = c.out_of_reach();
            wrapper.cursor = c.cursor.clone().unwrap_or_default();
            let id = self.tree.add_node(wrapper);
            let children: Vec<NodeId> = runs
                .into_iter()
                .map(|(part, part_face, small)| self.tree.add_node(make(&part, part_face.or_else(|| ts.face.clone()), small)))
                .collect();
            self.tree.add(id, &children);
            if let Some(source) = source {
                self.first_lines.texts.insert(id, source);
            }
            return id;
        }
        let face = ts.face.clone();
        let id = self.tree.add_node(make(&text, face, false));
        if let Some(source) = source {
            self.first_lines.texts.insert(id, source);
        }
        id
    }

    /// An element of opacity under 1, or whose opacity an animation moves, is one picture faded as a whole (CSS Color 4
    /// §4, group opacity): compiled at opacity 1 (`c`'s set so), everything inside it unfaded, its own opacity on its node
    /// for the host to draw it as a layer (and for its transitions and animations to move). Its group opacity, and that
    /// opacity again when an animation moves it.
    pub(super) fn group_opacity(&self, c: &mut Computed) -> (Option<f64>, Option<f64>) {
        let animates_opacity = c.motion.as_ref().and_then(|m| m.animations.as_ref()).is_some_and(|l| self.animates_opacity(l));
        // A filter's opacity() fades it as a whole too (its colour functions leave alpha as it is: the order is moot).
        let filter_opacity = c.filter.as_ref().map_or(1.0, |f| f.opacity);
        let mut group_opacity = None;
        if c.opacity * filter_opacity < 1.0 || animates_opacity {
            (group_opacity, c.opacity) = (Some(c.opacity * filter_opacity), 1.0);
        }
        (group_opacity, if animates_opacity { group_opacity } else { None })
    }

    /// A replaced element's picture: None when its size is not known here (reported in `reasons`, the element's or the
    /// throwaway ones of a hidden element) unless in best effort; a canvas's pictures reported as not drawn.
    fn replaced_picture(&mut self, element: ElementId, tag: &str, c: &Computed, style: &mut UiStyle, reasons: &mut HashSet<String>, paint: &mut HashSet<String>) -> Option<Image> {
        let sized = self.replaced_sized(element, tag, c);
        if !sized {
            reasons.insert(format!("<{tag}>"));
        }
        let picture = if sized || self.options.best_effort { self.replaced(element, style, c, paint) } else { None };
        if sized && tag == "canvas" {
            paint.insert("<canvas> pictures (drawn by scripts)".into());
        }
        picture
    }

    /// A form element's attributes on its new node (`Node::new`'s values otherwise): checked, disabled, a list's options
    /// and choice, a radio's name, a label's control, a gauge's values.
    fn form_attributes(&self, node: &mut Node, element: ElementId, tag: &str, c: &Computed, inside: bool) {
        let e = &self.dom[element];
        node.checked = e.has_attr("checked");
        node.disabled = selector::disabled(&self.dom, element);
        if !inside {
            node.gauge = gauge_of(&self.dom, element).map(Box::new);
            // (A slider the page draws the track of has the browser's thumb all the same.)
            let drawn = !node.page_look || node.control == Control::Range;
            if tag == "audio" || drawn && !matches!(node.control, Control::None | Control::ListOption) {
                node.control_dark = self.used_dark(c);
            }
            if drawn && matches!(node.control, Control::Checkbox | Control::Radio | Control::Progress | Control::Range | Control::Meter) {
                node.mixed = node.control == Control::Checkbox && e.indeterminate;
                node.control_accent = c.accent_color.map(|colour| colour.unwrap_or(c.color));
            }
        }
        match tag {
            "select" => {
                node.multiple = e.has_attr("multiple");
                node.list_text_rgba = fade(c.color, if c.shows_contents() { c.group_opacity() } else { 0.0 });
                node.options = (!inside).then(|| option_texts(&self.dom, element));
                node.selected_index = selected_option(&self.dom, element);
            }
            "input" => node.radio_name = e.attr("name").map(str::to_string),
            "label" => node.label_for = e.attr("for").map(str::to_string),
            _ => {}
        }
    }

    /// What the platform's theme paints of a control in place of its box: a slider has no background nor border (Blink paints
    /// none of a box its theme painted), a colour well of the browser's own colours has the frame of the others.
    fn theme_paint(&self, node: &mut Node, element: ElementId, c: &Computed) {
        if c.appearance == "none" {
            return;
        }
        match node.control {
            Control::Range => {
                // (Marked: the host draws the slider at its fill command, and a transparent box has none.)
                (node.style.rgba, node.style.border_rgba, node.background, node.border_sides) = (FILL_MARKER, 0, None, None);
            }
            Control::ColorWell => {
                let (dark, disabled) = (self.used_dark(c), selector::disabled(&self.dom, element));
                let colors = SheetColors::of(dark, disabled);
                let shown = |rgba: u32| fade(rgba, if c.shows_contents() { c.group_opacity() } else { 0.0 });
                if c.border_color_top.unwrap_or(c.color) == colors.button_border {
                    // (Dark, the host draws its face's colour, disabled or not.)
                    node.style.border_rgba = shown(if dark { SheetColors::of(true, false).field_border } else { colors.field_border });
                }
                if c.background == Some(colors.button) {
                    node.style.rgba = shown(match (dark, disabled) {
                        (true, false) => 0x6B6B6BFF,
                        (true, true) => 0x363636FF,
                        (false, true) => DISABLED_FACE,
                        (false, false) => 0xEFEFEFFF,
                    });
                }
            }
            // (A drop-down list of the browser's own background: a field's when disabled.)
            Control::Select if !node.page_look && selector::disabled(&self.dom, element) && !self.used_dark(c) && c.background == Some(0xFFFFFFFF) => {
                node.style.rgba = fade(SheetColors::disabled_field(false), if c.shows_contents() { c.group_opacity() } else { 0.0 });
            }
            _ => {}
        }
    }

    /// Whether a replaced element's size is known here (otherwise it is reported, and drawn only in best effort).
    fn replaced_sized(&mut self, element: ElementId, tag: &str, c: &Computed) -> bool {
        match tag {
            _ if shown_by_content(&self.dom, &self.options, element, c).is_some() => true,
            "img" => self.natural_size(element, c).is_some(),
            "embed" if is_image_embed(&self.dom, element) => self.natural_size(element, c).is_some(),
            "input" if input_type(&self.dom, element).as_deref() == Some("image") => self.natural_size(element, c).is_some(),
            // An object showing an image: as an img (its data's natural size); one of no data shows nothing.
            "object" => !self.dom[element].has_attr("data") || self.object_size(element).is_some(),
            "canvas" => true,
            "input" => is_toggle(&self.dom, element).is_some() || matches!(input_type(&self.dom, element).as_deref(), Some("range" | "color")),
            // Sized by the browser's sheet.
            "progress" | "meter" => true,
            // A drop-down list or a list box, when its text can be measured.
            "select" => {
                self.options.text_width.as_ref().and_then(|tw| tw(&self.face_of(c), c.font_size, "0")).is_some()
                    && (!is_list_box(&self.dom, element)
                        || self.options.font_metrics.as_ref().and_then(|m| m(&self.face_of(c), c.font_size)).is_some())
            }
            // An outer svg: its width and height attributes, its CSS size and its ratio (one with a view box alone
            // and an auto size is stretched across its containing block, as in Chromium: `replaced`).
            "svg" => true,
            _ => false,
        }
    }

    /// The host's control a rendered element without a native-looking field is (`Control::None` for most).
    fn control_of(&self, element: ElementId, tag: &str, c: &Computed, own: &HashSet<String>) -> Control {
        let select = tag == "select" && !own.contains("<select>");
        match () {
            _ if is_button(&self.dom, element) && self.native_button(c, selector::disabled(&self.dom, element)) => Control::Button,
            _ if is_toggle(&self.dom, element).is_some() => is_toggle(&self.dom, element).unwrap(),
            _ if select && !is_list_box(&self.dom, element) => Control::Select,
            _ if select => Control::ListBox,
            _ if input_type(&self.dom, element).as_deref() == Some("range") => Control::Range,
            _ if input_type(&self.dom, element).as_deref() == Some("color") => Control::ColorWell,
            _ if date_input_type(&self.dom, element).is_some() && self.native_field_look(c, selector::disabled(&self.dom, element)) => Control::TextField,
            _ if tag == "progress" => Control::Progress,
            _ if tag == "meter" => Control::Meter,
            _ => Control::None,
        }
    }

    /// The face of the strut of a container with no text of its own, which needs vertical metrics only.
    pub(super) fn box_face(&self, c: &Computed) -> Option<String> {
        // Optical instancing preserves those, but builds every glyph in the
        // font. Descendant text still selects its own exact optical size.
        let faces = self.options.font_faces.as_ref()?;
        let face = self.weighted_face_of(c);
        let face = self.size_adjusted(&face, c, &face).unwrap_or(face);
        // (A face made of one there is, a weight between two hundreds or a slant: known by the one it is
        // made of, as `leaf_face`'s. Without a font its lines had only their inline boxes' metrics: GitLab's
        // quote, at 660, had each line 1 px too high.)
        let there = faces.contains(&face) || faces.contains(&crate::var_instance::base_face(&face));
        (!self.options.best_effort || there).then_some(face)
    }

    /// The face of a leaf or a strut: None without the host's faces, or one it does not have in best effort.
    pub(super) fn leaf_face(&self, c: &Computed) -> Option<String> {
        let faces = self.options.font_faces.as_ref()?;
        let face = self.face_of(c);
        if self.options.best_effort && !faces.contains(&crate::var_instance::base_face(&face)) {
            return None;
        }
        Some(face)
    }

    /// Whether the page is compiled for a system (`Platform::platforms`).
    pub(crate) fn is_on(&self, system: &str) -> bool {
        self.options.platform.as_ref().is_some_and(|p| p.platforms.split(' ').any(|t| t == system))
    }

    /// What a drop-down list keeps before its caption, after it (its arrow) and over and under it, at a CSS zoom of `zoom`:
    /// 4, 16 and 1 px, in whole pixels of the screen. What goes over and under is cut to them: nothing at 90 %, a pixel from
    /// 100 to 150 %, two at 200 % (Edge 159, ten fonts and sizes). Before and after, both were measured together: 18, 20, 21,
    /// 25, 30 and 40 pixels at 90, 100, 110, 125, 150 and 200 %; the one rounded and the other cut is a fit of those six
    /// values, not a rule read or proven. macOS's were not measured, and stay as they were.
    pub(crate) fn menu_room(&self, zoom: f64) -> (f64, f64, f64) {
        let (before, after, over) = (4.0 * zoom, 16.0 * zoom, zoom);
        if self.is_on("macos") {
            return (before, after, over);
        }
        let scale = lilyframe_truetype::screen_scale();
        let cut = |v: f64| (v * scale + 1e-5).floor() / scale;
        ((before * scale).round() / scale, cut(after), cut(over))
    }

    /// A field's average character width and the room it keeps for one wide character, as Blink takes them on macOS
    /// (`LayoutTextControl::GetAvgCharWidth`, `SimpleFontData::PlatformInit`): the advance of the face's `x`, rounded
    /// when that rounds it up (`max(x, roundf(x))`, as measured), and its rounded ascent. A family Blink does not trust
    /// (`INVALID_AVERAGE_WIDTH_FAMILIES`, or an internal one, named with a leading dot) has the width of its `0` and no
    /// such room. None on another platform, or when the face cannot be measured.
    ///
    /// Measured in Brave 1.100 on macOS (Chromium 158): 43 families at 12, 13.333 and 16 px, sizes 1, 5 and 20, 10 and 20
    /// columns, every width exact (`ceil(A × size + M − A)`, a text area `ceil(A × cols) + 16`). Not
    /// `system-ui`: San Francisco's widths change with its size in a way the face's file does not tell.
    fn mac_field_char_widths(&self, c: &Computed) -> Option<(f64, f64)> {
        if !self.is_on("macos") {
            return None;
        }
        let measure = self.options.text_width.as_ref()?;
        let (face, size) = (self.face_of(c), c.font_size);
        if self.untrusted_width(c) {
            return Some((measure(&face, size, "0")?, 0.0));
        }
        let x = measure(&face, size, "x")?;
        let ascent = self.options.font_ascent.as_ref().and_then(|f| f(&face, size))?;
        // C's roundf: halves away from zero.
        Some((x.max(x.round()), ascent.round()))
    }

    /// Whether Blink does not trust the average character width of a text's font: by the family the page names first,
    /// whether or not it is installed, as the page writes it (`helvetica` is trusted; a page that writes a list in both
    /// cases has the first one: `family_names`).
    fn untrusted_width(&self, c: &Computed) -> bool {
        let list = self.family_names.get(&*c.font_family).map_or(&*c.font_family, String::as_str);
        let first = list.split(',').next().unwrap_or("").trim().trim_matches(['"', '\'']).trim();
        first.starts_with('.') || INVALID_AVERAGE_WIDTH_FAMILIES.contains(&first)
    }

    /// A text field's character widths on Windows, as Edge 158 sizes one by its `size`: its `x`'s width (DirectWrite gives
    /// Skia no average width there, so Blink's average is the `x`), rounded when that rounds it up (`max(x, roundf(x))`,
    /// layout_text_control.cc), and the width of the box every glyph of the face fits in (head's xMax - xMin), rounded
    /// (simple_font_data.cc). The field is `ceil(A × (size - 1) + M)` wide: measured in Edge 158 on Windows 11, 9 families
    /// (Segoe UI, Arial, Times New Roman, Georgia, Verdana, Tahoma, Consolas, Courier New, Calibri) at 10 to 20 px, sizes
    /// 1, 10 and 30, all 162 exact. None on another platform, or when the face cannot be measured. In the screen's pixels,
    /// `scale` a CSS pixel, as the page is zoomed (Edge 159 at 90, 110, 125, 150 and 200 %). A family Blink does not trust,
    /// installed or not, has the width of its font's `0` for both (`untrusted_width`; Edge 159: Helvetica, Times, Courier).
    fn windows_field_char_widths(&self, c: &Computed, scale: f64) -> Option<(f64, f64)> {
        if !self.is_on("windows") {
            return None;
        }
        let measure = self.options.text_width.as_ref()?;
        let (face, size) = (self.face_of(c), c.font_size * scale);
        if self.untrusted_width(c) {
            return measure(&face, size, "0").filter(|zero| *zero > 0.0).map(|zero| (zero, zero));
        }
        let x = measure(&face, size, "x")?;
        let widest = crate::site::font_box_width(&face, size)?;
        (x > 0.0 && widest > 0.0).then(|| (x.max(x.round()), widest.round()))
    }

    /// An editable field's size where the page leaves it auto: its `cols` and `rows` (a text area) or its `size` (a field)
    /// in characters of its font.
    fn size_field(&self, e: &crate::html::Element, s: &mut UiStyle, c: &Computed, area: bool) {
        // (Its text sizes it, whatever its `cols`, its `rows` or its `size`: CSS UI 4, `field-sizing`.)
        if c.field_sizing {
            s.contain |= UiContain::Compressible;
            return;
        }
        let number = |name: &str, fallback: i32| e.attr(name).and_then(parse_int).filter(|&n| n > 0).unwrap_or(fallback);
        let font_size = c.font_size;
        // A number field of a known range is as wide as its longest number, its two buttons beside it.
        let digits = if area { None } else { number_field_digits(e) };
        let size = digits.filter(|&n| n > 0).unwrap_or_else(|| number("size", 20));
        let scale = lilyframe_truetype::screen_scale();
        let windows = self.windows_field_char_widths(c, scale);
        // (A zoom is a single's, a hair over 1.1: 121 pixels are not 122.)
        let up = |v: f64| (v - 1e-4).ceil();
        // Its scrollbar's room, but where it cannot have one (Blink's TextAreaIntrinsicInlineSize).
        let bars = lot48::overflow_axes(s.overflow).1;
        let bar = |width: f64| if matches!(bars, UiOverflow::Hidden | UiOverflow::Clip) || c.scrollbar_keyword == "none" { 0.0 } else { width };
        let content = match self.mac_field_char_widths(c) {
            // A text area's: `cols` average characters, the whole rounded up, and the room of the system's bar, whatever bar the
            // page is drawn with: its pixels are the screen's, whatever the page's zoom (Edge 159: 15 at 90 to 200 %, 19 and 23
            // on a screen of 125 and 150 %; 10 for a thin one).
            _ if area && let Some((average, _)) = windows => {
                let system = if c.scrollbar_keyword == "thin" { WINDOWS_THIN_SCROLLBAR } else { WINDOWS_SCROLLBAR };
                let room = (system * crate::device::get().pixel_ratio).round() / scale;
                up(average * number("cols", 20) as f64) / scale + bar(room)
            }
            _ if windows.is_some() => {
                let (average, widest) = windows.unwrap_or_default();
                up(average * (size - 1) as f64 + widest) / scale
            }
            // Blink's: `cols` average characters and its scrollbar's room for a text area, `size` average characters and
            // room for one wide character for a field, the whole rounded up (measured in Brave on macOS).
            Some((average, _)) if area => (average * number("cols", 20) as f64).ceil() + bar(MAC_TEXT_AREA_SCROLLBAR),
            Some((average, widest)) if widest > average => (average * size as f64 + widest - average).ceil(),
            Some((average, _)) => (average * size as f64).ceil(),
            // Elsewhere (and a face that cannot be measured), the fixed proportions of a 13.333 px Arial field.
            None if area => (number("cols", 20) as f64 * font_size * 0.55 * scale).ceil() / scale + bar(self.options.scrollbar_width),
            None => (round(font_size * 0.525) * size as f64).ceil() + round(font_size * 2.7) - round(font_size * 0.525),
        } + if digits.is_some() { (SPIN_BUTTON_WIDTH * c.zoom as f64).ceil() } else { 0.0 };
        let line = match c.line_height_kind {
            LineHeightKind::Number if area => c.line_height * font_size,
            LineHeightKind::Length if area => c.line_height,
            // Its font's own line, as its text is set (macOS's Menlo at 13.333 px: 15, and 15.5 on a Retina screen; Edge 159
            // on Windows: Segoe UI at 15 px, 20, Consolas at 20 px, 23).
            _ => field_line(c).unwrap_or_else(|| self.list_line_height(c)),
        };
        // (A field is as high as its text, but where it is size-contained.)
        let height = if area {
            Some(number("rows", 2) as f64 * line)
        } else {
            s.contain.has(UiContain::BlockSize).then_some(line)
        };
        intrinsic_size(s, content, height);
    }

    /// An editable field (`<input>` of a text kind, `<textarea>`) as Chromium builds one (see the C# `FieldOf`).
    fn field_of(&mut self, element: ElementId, s: &mut UiStyle, c: &Computed, parent: &Computed) -> Option<Field> {
        let e = &self.dom[element];
        let k = field_kind(e)?;
        let area = k == FieldKind::TextArea;
        self.size_field(e, s, c, area);
        // (A text area sits on its bottom margin edge in its line, as a block container that scrolls does; an inline-flex
        // would sit on its first line.)
        s.display = match s.display {
            UiDisplay::Inline | UiDisplay::InlineBlock | UiDisplay::InlineFlex if area => UiDisplay::InlineBlock,
            UiDisplay::Inline | UiDisplay::InlineBlock | UiDisplay::InlineFlex => UiDisplay::InlineFlex,
            _ => UiDisplay::Flex,
        };
        super::finish::inline_box_only(s);
        s.direction = if area { UiFlexDirection::Column } else { UiFlexDirection::Row };
        s.align_items = if area { UiAlign::Stretch } else { UiAlign::Center };
        s.overflow = if area { UiOverflow::Hidden } else { UiOverflow::Visible };
        let value = if area { text_area_value(&self.dom, element) } else { e.attr("value").unwrap_or("").to_string() };
        let mut placeholder = e.attr("placeholder").unwrap_or("").to_string();
        if !area {
            placeholder = placeholder.replace('\r', "").replace('\n', "");
        }
        let name = e.attr("name").map(str::to_string);
        let read_only = e.has_attr("readonly");
        let disabled = selector::disabled(&self.dom, element);
        let max_length = e.attr("maxlength").and_then(parse_int).filter(|&m| m >= 0).unwrap_or(-1);
        let hint = self.placeholder_look(element, c);
        let placeholder = text_transformed(&placeholder, &hint, || None);
        let placeholder_color = fade(hint.color, hint.opacity);
        // Its look with the focus: the page's :focus rules, what they change.
        let focused = self.focused_of(element, parent);
        let focus = field_focus(&focused, c);
        // The platform's look: auto, and the border and background the browser's.
        let default_edge = if area { 1.0 } else { 2.0 };
        let colors = SheetColors::of(self.used_dark(c), disabled);
        let native = matches!(c.appearance.as_str(), "auto" | "textfield" | "textarea")
            && [c.border_color_top, c.border_color_right, c.border_color_bottom, c.border_color_left]
                .iter().all(|edge| *edge == Some(colors.field_border))
            && [&c.border_style_top, &c.border_style_right, &c.border_style_bottom, &c.border_style_left]
                .iter().all(|edge| edge.as_str() == if area { "solid" } else { "inset" })
            && [s.border.top, s.border.right, s.border.bottom, s.border.left] == [default_edge; 4]
            && c.background == Some(colors.field)
            && c.radii == UiCorners::default();
        if native && disabled && c.shows_contents() {
            s.rgba = fade(SheetColors::disabled_field(self.used_dark(c)), c.group_opacity());
        }
        let mut field = Field::new(k, &value, &placeholder);
        field.name = name;
        field.read_only = read_only;
        field.disabled = disabled;
        field.max_length = max_length;
        field.value_rgba = fade(c.color, if c.shows_contents() { c.group_opacity() } else { 0.0 });
        field.placeholder_rgba = fade(placeholder_color, if c.shows_contents() { c.group_opacity() } else { 0.0 });
        field.caret_rgba = c.caret_color.unwrap_or(c.color);
        field.focus = Some(focus);
        field.native_look = native;
        field.spelling_off = self.spelling_off(element);
        Some(field)
    }

    /// What the nearest `spellcheck` says, the element's own or one around it (HTML, 6.8.7): on without one.
    fn spelling_off(&self, element: ElementId) -> bool {
        let mut at = Some(element);
        while let Some(e) = at {
            match self.dom[e].attr("spellcheck").map(|v| v.to_ascii_lowercase()).as_deref() {
                Some("false") => return true,
                Some("true" | "") => return false,
                _ => at = self.dom[e].parent,
            }
        }
        false
    }

    /// Gives an anonymous box the strut of `c`'s font, and how its line height is to be read: 0 is `normal`'s without it.
    pub(super) fn own_line(&self, node: &mut Node, c: &Computed) {
        node.strut = Some(self.strut_of(c).into());
        node.style.line_height_unit = line_height_unit(c.line_height_kind);
    }

    /// A box's own font: its face, size and line height, as its text would have them (its lines' strut).
    pub(crate) fn strut_of(&self, c: &Computed) -> TextStyle {
        TextStyle { emphasis: self.emphasis_of(c), ..Self::strut_with_face(c, self.leaf_face(c)) }
    }

    fn strut_with_face(c: &Computed, face: Option<String>) -> TextStyle {
        let line_height = line_height_ratio(c);
        // font-size: 0 is a strut of size 0 (document ABI 40), its font the face's 1 px one (the host's document).
        TextStyle {
            font_size: c.font_size,
            rgba: 0,
            line_height,
            letter_spacing: c.letter_spacing(),
            face,
            ..TextStyle::default()
        }
    }

    /// Compute the placeholder independently: its colour, its opacity (a translucent hint must not fade the typed value)
    /// and its case (svelte.dev's "search"). Its font is the field's.
    fn placeholder_look(&mut self, element: ElementId, c: &Computed) -> Computed {
        let mut hint = c.clone();
        // (In both schemes, Edge 159.)
        hint.color = PLACEHOLDER;
        hint.opacity = 1.0;
        let Some(pseudo) = self.pseudo_of.get(&element).cloned() else { return hint };
        let (mut sink, mut not_drawn) = (HashSet::new(), HashSet::new());
        for (name, cascaded) in pseudo.iter() {
            if matches!(name.as_str(), "placeholder" | "-webkit-input-placeholder" | "-moz-placeholder")
                && matches!(cascaded.declaration.property.as_str(), "color" | "opacity" | "text-transform")
            {
                self.apply(&mut hint, c, &cascaded.declaration, &mut sink, &mut not_drawn, false);
            }
        }
        hint
    }

    /// Where a text laid out alone in its control's box goes, a one-line field's or a drop-down list's: where `text-align`
    /// sends it elsewhere than to its line's start, its leaf is as wide as that box and aligns its line itself. (It was as
    /// wide as its text, at the start whatever the alignment.) A text wider than the box still begins at its start.
    /// Its `text-indent` is a margin at that start: the core indents the lines of a box, not a leaf laid out alone.
    /// Whether it fills the box.
    fn place_alone(&mut self, leaf: NodeId, c: &Computed) -> bool {
        let (style, rtl) = (&mut self.tree[leaf].style, c.direction == "rtl");
        if let Some(mut indent) = text_indent_of(c).filter(|&v| v != UiLength::Auto) {
            // (Its one line is its first.)
            indent = if indent.unit.0 & 1 << 8 != 0 { UiLength::Zero } else { UiLength { unit: UiLengthUnit(indent.unit.0 & 0xff), ..indent } };
            *if rtl { &mut style.margin.right } else { &mut style.margin.left } = indent;
        }
        let align = align_of(&c.text_align, &c.direction);
        if !matches!(align, UiTextAlign::Center | UiTextAlign::End) {
            return false;
        }
        style.grow = 1.0;
        // (A leaf laid out alone has its line's start at its left, whatever its direction.)
        if rtl && align == UiTextAlign::End {
            style.text_align = UiTextAlign::Start;
        }
        true
    }

    /// The same for a one-line field, less the room of the button Blink keeps after its text.
    fn align_field_text(&mut self, element: ElementId, node: NodeId, leaf: NodeId, c: &Computed) {
        use crate::node::FieldKind;
        let kind = self.tree[node].field.as_ref().map_or(FieldKind::TextArea, |f| f.kind);
        if kind == FieldKind::TextArea || !self.place_alone(leaf, c) {
            return;
        }
        // The inner spin button, the search field's cancel button and the 4 px before it (Blink's
        // AdjustSearchFieldCancelButtonStyle): their room is kept drawn or not, also with `appearance: textfield`.
        let (button, room, bare) = match kind {
            FieldKind::Number => ("-webkit-inner-spin-button", SPIN_BUTTON_WIDTH * c.zoom as f64, 0.0),
            FieldKind::Search => {
                let gap = 4.0 * c.zoom as f64;
                ("-webkit-search-cancel-button", (c.font_size * 9.0 / 13.0).clamp(5.0, 21.0).round() + gap, gap)
            }
            _ => ("", 0.0, 0.0),
        };
        let mut look = c.clone();
        look.display = "block".into();
        look.appearance = "auto".into();
        if room > 0.0 && let Some(pseudo) = self.pseudo_of.get(&element).cloned() {
            let (mut sink, mut not_drawn) = (HashSet::new(), HashSet::new());
            for (name, cascaded) in pseudo.iter() {
                if name.as_str() == button && matches!(cascaded.declaration.property.as_str(), "display" | "appearance" | "-webkit-appearance") {
                    self.apply(&mut look, c, &cascaded.declaration, &mut sink, &mut not_drawn, false);
                }
            }
        }
        let room = if look.display == "none" { 0.0 } else if look.appearance == "none" { bare } else { room };
        if room > 0.0 {
            let margin = &mut self.tree[leaf].style.margin;
            *if c.direction == "rtl" { &mut margin.left } else { &mut margin.right } = UiLength::Points(room);
        }
    }

    /// The element's values computed again with the focus on it (`:focus` and the like then match).
    fn focused_of(&mut self, element: ElementId, parent: &Computed) -> Computed {
        let at_rest = self.computed.get(&element).cloned();
        let pseudo_at_rest = self.pseudo_of.get(&element).cloned();
        self.computed.remove(&element);
        let state = selector::MatchState { focused: Some(element), ..selector::state() };
        let before = selector::state();
        selector::set_state(state);
        let out = self.compute(element, parent, &mut HashSet::new(), &mut HashSet::new());
        selector::set_state(before);
        if let Some(a) = at_rest {
            self.computed.insert(element, a);
        }
        if let Some(p) = pseudo_at_rest {
            self.pseudo_of.insert(element, p);
        }
        out
    }

    /// An `<iframe>`'s page and how it is shown (the C# `IframeOf`; its box is sized where it is built).
    fn iframe_of(&self, element: ElementId) -> crate::node::Iframe {
        let e = &self.dom[element];
        let src = e.attr("src").map(str::trim);
        let (mut file, mut url) = (None, None);
        if let Some(src) = src.filter(|s| !s.is_empty()) {
            let lower = src.get(..8).unwrap_or(src).to_ascii_lowercase();
            if lower.starts_with("http://") || lower.starts_with("https://") {
                url = Some(src.to_string());
            } else if let Some((root, directory)) = &self.options.site {
                (file, url) = crate::site::frame_page(root, directory, src);
            }
            if src.starts_with("//") && file.is_none() && url.is_none() {
                url = Some(format!("https:{src}"));
            }
        }
        // A sandbox without allow-scripts keeps its scripts from running, one without allow-same-origin gives its page an
        // opaque origin (HTML §4.8.5 and §2.3.3; Chromium 158 HTMLIFrameElement::ParseAttribute hands the attribute to the
        // network service's ParseWebSandboxPolicy, not in the reference clone).
        let sandbox = crate::node::Sandbox::of(e.attr("sandbox"));
        let scripts = self.options.iframe_scripts && !sandbox.scriptless;
        let is = |name: &str, value: &str| e.attr(name).unwrap_or("").trim().eq_ignore_ascii_case(value);
        let referrer_policy = self.referrer.of_element(&self.dom, element).unwrap_or(0);
        crate::node::Iframe {
            source: src.filter(|s| !s.is_empty()).map(str::to_string),
            file,
            url,
            srcdoc: e.attr("srcdoc").map(str::to_string),
            name: e.attr("name").map(str::to_string),
            title: e.attr("title").map(str::to_string),
            scripts,
            no_scrolling: is("scrolling", "no"),
            lazy: is("loading", "lazy"),
            webview: e.has_attr("data-lily-webview"),
            sandbox_known: true,
            opaque_origin: sandbox.opaque,
            referrer_policy,
            kept: sandbox.kept,
            ..Default::default()
        }
    }

    /// A video's first <source> child with an address and not of an Ogg type.
    fn video_source(&self, element: ElementId) -> Option<String> {
        self.dom
            .elements(element)
            .filter(|&x| self.dom[x].tag == "source")
            .map(|x| {
                let s = self.dom[x].attr("src").map(|v| v.trim().to_string());
                let t = self.dom[x].attr("type").unwrap_or("").trim().lower_invariant();
                (s, t)
            })
            .find(|(s, t)| s.as_deref().is_some_and(|s| !s.is_empty()) && !t.contains("ogg"))
            .and_then(|(s, _)| s)
    }

    fn media_of(&mut self, element: ElementId, c: &Computed, s: &mut UiStyle) -> Media {
        let e = &self.dom[element];
        let mut src = e.attr("src").map(|v| v.trim().to_string());
        if src.as_deref().is_none_or(str::is_empty) {
            src = self.video_source(element);
        }
        // What it plays: a file of the site only (`site::resolve`), never a data: URL or a web address, which the
        // platform's player would open itself (a path outside the site, the network outside the host's policy: the
        // video audit's E1 and E2); one of the web's that the host asks its authority for (`site::media_address`). The
        // poster is an image, decoded here.
        let address = match (&src, &self.options.site) {
            (Some(s), Some((root, directory))) if !s.is_empty() => {
                let what = if e.tag == "audio" { AskedAs::Audio } else { AskedAs::Video };
                crate::site::asking(what, || crate::site::media_address(root, directory, s))
            }
            _ => None,
        };
        let on_play = address.as_ref().is_some_and(|(_, web)| *web)
            && !e.has_attr("autoplay")
            && e.attr("preload").is_some_and(|p| p.trim().eq_ignore_ascii_case("none"));
        let address = address.map(|(address, _)| address);
        let mut controls_list = distinct_words(&e.attr("controlslist").unwrap_or("").lower_invariant());
        if s.rgba & 0xFF == 0 {
            s.rgba = FILL_MARKER;
        }
        if e.tag == "audio" {
            // Audio controls have independent intrinsic dimensions. A decoder's
            // video frame size, width/height attributes and posters don't apply.
            self.natural = Some((300.0, 54.0));
            s.aspect_ratio = 0.0;
            if !controls_list.iter().any(|token| token == "nofullscreen") {
                controls_list.push("nofullscreen".into());
            }
            return Media {
                address,
                controls: e.has_attr("controls"),
                autoplay: e.has_attr("autoplay"),
                looping: e.has_attr("loop"),
                muted: e.has_attr("muted"),
                controls_list,
                no_picture_in_picture: true,
                on_play,
                ..Media::default()
            };
        }
        let resolve = self.options.resolve_image.clone();
        let poster_source = e.attr("poster").map(|v| v.trim().to_string());
        let poster = match &poster_source {
            Some(p) if !p.is_empty() => resolve.as_ref().and_then(|r| r(p)),
            _ => None,
        };
        let (auto_width, auto_height) = (s.width.unit == UiLengthUnit::Auto, s.height.unit == UiLengthUnit::Auto);
        // Its natural size: its pictures' (the host gives it once it knows it), its poster's until then, else the default
        // object size, which is no ratio; both attributes are one (`aspect-ratio: auto width / height`, HTML §15.4.3).
        let poster_size = poster.as_ref().and_then(|_| self.options.image_size.as_ref()?(poster_source.as_deref()?)).filter(|&(w, h)| w > 0.0 && h > 0.0);
        let fit = super::compute::object_fit(c);
        let media = Media {
            address,
            controls: e.has_attr("controls"),
            autoplay: e.has_attr("autoplay"),
            looping: e.has_attr("loop"),
            muted: e.has_attr("muted"),
            poster: poster.map(|p| Image { size: fit.0.clone(), position: fit.1.clone(), ..Image::new(&p) }),
            fit: Some(fit).filter(|(size, position)| size != "contain" || position != "50% 50%"),
            auto_width,
            auto_height,
            controls_list,
            no_picture_in_picture: e.has_attr("disablepictureinpicture"),
            on_play,
        };
        match poster_size {
            Some((w, h)) => {
                let [_, _, w, h] = super::compute::shown_part(c, w, h);
                self.natural(s, w, h);
            }
            None => {
                self.natural = Some(super::compute::DEFAULT_OBJECT_SIZE);
                self.hinted_ratio(s, element, c);
            }
        }
        media
    }
}

pub fn points(length: UiLength) -> f64 {
    if length.unit == UiLengthUnit::Points { length.value } else { 0.0 }
}

/// `text_align` as the core reads it: `text-align` in the low byte, `text-align-last` in bits 8 to 11 (document ABI 48,
/// `LF_UI_TEXT_ALIGN_LAST_*`: 0 auto, 1 start, 2 end, 3 center, 4 justify; left and right in the element's direction),
/// `text-justify` in bits 12 to 15 (`LF_UI_TEXT_JUSTIFY_*`), how far `text-fit` goes above them.
pub fn text_align_of(c: &Computed) -> UiTextAlign {
    let rtl = c.direction == "rtl";
    let last: u32 = match c.text_other.get("text-align-last").map(String::as_str) {
        Some("start") => 1,
        Some("end") => 2,
        Some("left") => if rtl { 2 } else { 1 },
        Some("right") => if rtl { 1 } else { 2 },
        Some("center") => 3,
        Some("justify") => 4,
        _ => 0,
    };
    let justify: u32 = match c.text_other.get("text-justify").map(String::as_str) {
        Some("none") => 1,
        Some("inter-word") => 2,
        Some("inter-character" | "distribute") => 3,
        _ => 0,
    };
    let limit = text_fit_of(c).map_or(0, |fit| fit.1);
    UiTextAlign(
        align_of(&c.text_align, &c.direction).0
            | last << lot48::TEXT_ALIGN_LAST_SHIFT
            | justify << lot48::TEXT_JUSTIFY_SHIFT
            | limit << lot48::TEXT_FIT_LIMIT_SHIFT,
    )
}

/// The core aligns start and end in the line's direction (document ABI 27): left and right are physical.
pub fn align_of(text_align: &str, direction: &str) -> UiTextAlign {
    let rtl = direction == "rtl";
    match text_align {
        "center" | "-webkit-center" | "-internal-center" => UiTextAlign::Center,
        "end" => UiTextAlign::End,
        "right" | "-webkit-right" => if rtl { UiTextAlign::Start } else { UiTextAlign::End },
        "left" | "-webkit-left" => if rtl { UiTextAlign::End } else { UiTextAlign::Start },
        "justify" => UiTextAlign::Justify,
        _ => UiTextAlign::Start,
    }
}

/// Whether a box's lines are turned: its inline size is its height.
pub(crate) fn is_turned(s: &UiStyle) -> bool {
    s.writing_mode != UiWritingMode::HorizontalTb
}

/// A box's size across its lines.
pub(crate) fn block_size(s: &mut UiStyle) -> &mut UiLength {
    if is_turned(s) { &mut s.width } else { &mut s.height }
}

/// `element` is to be built again once one of these has come (`Compilation::coming`).
fn wait_for(coming: &mut std::collections::HashMap<ElementId, Vec<String>>, element: ElementId, addresses: Vec<String>) {
    let of = coming.entry(element).or_default();
    for address in addresses {
        if !of.contains(&address) {
            of.push(address);
        }
    }
}

/// A box's size along its lines.
fn inline_size(s: &mut UiStyle) -> &mut UiLength {
    if is_turned(s) { &mut s.height } else { &mut s.width }
}

/// A box's padding and border at its left and right, and at its top and bottom.
fn edges(s: &UiStyle) -> (f64, f64) {
    (
        points(s.padding.left) + points(s.padding.right) + s.border.left + s.border.right,
        points(s.padding.top) + points(s.padding.bottom) + s.border.top + s.border.bottom,
    )
}

/// A box's padding and border at the ends of its lines.
fn inline_edges(s: &UiStyle) -> f64 {
    if is_turned(s) { edges(s).1 } else { edges(s).0 }
}

/// A box's padding and border before and after its lines.
fn block_edges(s: &UiStyle) -> f64 {
    if is_turned(s) { edges(s).0 } else { edges(s).1 }
}

/// A form control's own inline size, `content` wide (its content box), whatever its value, placeholder or selected
/// option: Blink sizes a text field by its `size`, a text area by its `cols` and a menu list by its widest option, and
/// its min-content width is nothing with a percentage width (`LayoutTextControl::ComputeIntrinsicLogicalWidths`,
/// `LayoutMenuList`). Its text is not what sizes it: an `<input style="width: 100%">` with a long placeholder in a
/// `flex: 1` item of a 100 px row leaves the item 100 wide in Chromium 158 (VS Code's Problems filter). Sent as
/// size containment with that size as its `contain-intrinsic-size` (unless the page contains that axis itself and gives
/// it one), and `LF_UI_CONTAIN_COMPRESSIBLE` (document ABI 49) for the percentage; its width and height stay `auto`, for
/// what stretches it (a flexbox, a grid, two insets) and for a percentage that resolves against nothing. `height` where
/// its content does not make it. A vertical control has them as its width and height.
pub(crate) fn intrinsic_size(s: &mut UiStyle, width: f64, height: Option<f64>) {
    let (width, height) = (width.max(0.0), height.map(|h| h.max(0.0)));
    // (Its lines turned, its width is its height.)
    if is_turned(s) {
        let border_box = s.box_sizing == UiBoxSizing::BorderBox;
        let (along, across) = if border_box { (inline_edges(s), block_edges(s)) } else { (0.0, 0.0) };
        if matches!(s.height.unit, UiLengthUnit::Auto | UiLengthUnit::FitContent) {
            s.height = UiLength::Points(width + along);
        }
        if let Some(height) = height.filter(|_| s.width.unit == UiLengthUnit::Auto) {
            s.width = UiLength::Points(height + across);
        }
        return;
    }
    if !s.contain.has(UiContain::InlineSize) || s.contain_intrinsic_width.unit == UiLengthUnit::Auto {
        s.contain_intrinsic_width = UiLength::Points(width);
    }
    s.contain |= UiContain::InlineSize;
    if let Some(height) = height {
        if !s.contain.has(UiContain::BlockSize) || s.contain_intrinsic_height.unit == UiLengthUnit::Auto {
            s.contain_intrinsic_height = UiLength::Points(height);
        }
        s.contain |= UiContain::BlockSize;
    }
    s.contain |= UiContain::Compressible;
}

/// The width of a number field's two buttons (Blink's inner spin button).
const SPIN_BUTTON_WIDTH: f64 = 15.0;

/// How many characters a number field of a known range shows at most, its bounds' and its step's (Blink's
/// NumberInputType::SizeShouldIncludeDecoration): None without both bounds, with `step="any"`, or for another element.
fn number_field_digits(e: &crate::html::Element) -> Option<i32> {
    if !e.attr("type").is_some_and(|t| t.trim().eq_ignore_ascii_case("number")) {
        return None;
    }
    let step = e.attr("step").unwrap_or("");
    if step.eq_ignore_ascii_case("any") {
        return None;
    }
    let (min, max) = (number_digits(e.attr("min")?)?, number_digits(e.attr("max")?)?);
    let step = number_digits(step).unwrap_or((1, 0));
    let (before, after) = (min.0.max(max.0).max(step.0), min.1.max(max.1).max(step.1));
    Some(before + after + (after > 0) as i32)
}

/// The characters of a number before and after its point (Blink's CalculateRenderSize): None when it is not one.
fn number_digits(text: &str) -> Option<(i32, i32)> {
    text.bytes().next().filter(|b| matches!(b, b'-' | b'.' | b'0'..=b'9'))?;
    text.parse::<f64>().ok().filter(|n| n.is_finite())?;
    let (mantissa, exponent) = text.split_once(['e', 'E']).unwrap_or((text, "0"));
    let (sign, mantissa) = mantissa.strip_prefix('-').map_or((0, mantissa), |m| (1, m));
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits = format!("{whole}{fraction}");
    let digits = digits.trim_start_matches('0').len().clamp(1, 1023) as i32;
    // (Its exponent bounded, as Blink's Decimal.)
    let exponent = (exponent.parse::<i64>().ok()?.clamp(-1023, 1023) - fraction.len().min(1023) as i64) as i32;
    Some(if exponent >= 0 {
        (sign + digits, 0)
    } else if exponent + digits > 0 {
        (sign + exponent + digits, -exponent)
    } else {
        (sign + 1, -exponent)
    })
}

/// An element whose content is not laid out as boxes: an atomic leaf on a line; an object only when it shows its data, or
/// has no fallback content to show instead (Blink's HTMLObjectElement::HasFallbackContent).
pub fn is_replaced(dom: &crate::html::Dom, element: ElementId) -> bool {
    let tag = dom[element].tag.as_str();
    if tag == "input" {
        return input_type(dom, element).as_deref() == Some("image");
    }
    if tag == "object" {
        let fallback = |&e: &ElementId| dom[e].tag != "param" && !dom[e].text.as_deref().is_some_and(|t| t.trim_ascii().is_empty());
        return dom[element].has_attr("data") || !dom[element].children.iter().any(fallback);
    }
    matches!(tag, "img" | "svg" | "video" | "audio" | "canvas" | "iframe" | "embed" | "progress" | "meter" | "select")
}

/// The address of the picture an element shows by its `content` (`RareComputed::content_image`) in place of what it holds:
/// on an element that makes no box of its own kind (Blink's `Element::CreateLayoutObject`), and on an img when the
/// picture loads.
pub(super) fn shown_by_content<'a>(dom: &crate::html::Dom, options: &super::CompileOptions, element: ElementId, c: &'a Computed) -> Option<&'a str> {
    let source = c.content_image.as_deref()?;
    let e = &dom[element];
    let plain = !e.is_foreign()
        && !matches!(
            e.tag.as_str(),
            "input" | "select" | "textarea" | "video" | "audio" | "canvas" | "iframe" | "svg" | "object" | "embed" | "progress" | "meter" | "button"
                | "fieldset" | "br" | "wbr" | "html"
        );
    let loads = || options.image_size.as_ref().and_then(|f| f(source)).is_some_and(|(w, h)| w > 0.0 && h > 0.0);
    (plain && c.display != "contents" && (e.tag != "img" || loads())).then_some(source)
}

/// Whether what an element holds counts and quotes for itself (CSS Containment 2 §3.4): `contain: style`, a
/// `content-visibility` other than visible, a query container.
pub(super) fn contains_style(c: &Computed) -> bool {
    use crate::computed::context::{CONTAIN_STYLE, CONTENT_VISIBILITY};
    // (An element without a box contains nothing.)
    c.display != "contents" && (c.context_reasons & (CONTAIN_STYLE | CONTENT_VISIBILITY) != 0 || c.container_type != 0)
}

/// Only image embeds share the image loader. Documents and plug-ins are separate content.
pub(super) fn is_image_embed(dom: &crate::html::Dom, element: ElementId) -> bool {
    let e = &dom[element];
    if e.tag != "embed" {
        return false;
    }
    // (Without a type, its address's: Blink's HTMLPlugInElement::IsImageType.)
    match e.attr("type").map(str::trim).filter(|t| !t.is_empty()) {
        Some(ty) => ty.get(..6).is_some_and(|m| m.eq_ignore_ascii_case("image/")) && !ty.eq_ignore_ascii_case("image/svg+xml"),
        None => {
            let path = e.attr("src").unwrap_or("").split(['?', '#']).next().unwrap_or("").trim().to_ascii_lowercase();
            [".png", ".gif", ".jpg", ".jpeg", ".webp", ".avif", ".bmp", ".ico"].iter().any(|x| path.ends_with(x))
        }
    }
}

/// An input's type, lower case ("" for none); None for another element.
pub fn input_type(dom: &crate::html::Dom, element: ElementId) -> Option<String> {
    (dom[element].tag == "input").then(|| dom[element].attr("type").unwrap_or("").trim().lower_invariant())
}

/// A select shown as a list box: multiple, or a size over one.
pub fn is_list_box(dom: &crate::html::Dom, select: ElementId) -> bool {
    let e = &dom[select];
    e.has_attr("multiple") || e.attr("size").and_then(|s| parse_int(s.trim())).is_some_and(|size| size > 1)
}

/// How many rows a list box shows: its size, 4 for a multiple one without.
pub fn list_box_rows(dom: &crate::html::Dom, select: ElementId) -> i32 {
    let e = &dom[select];
    match e.attr("size").and_then(|s| parse_int(s.trim())) {
        Some(size) if size > 0 => size.max(if e.has_attr("multiple") { 1 } else { 2 }),
        _ => 4,
    }
}

/// A slider's, progress bar's or meter's value and range, HTML's defaults resolved; a colour well's colour.
pub fn gauge_of(dom: &crate::html::Dom, element: ElementId) -> Option<crate::node::Gauge> {
    use crate::node::Gauge;
    let e = &dom[element];
    let number = |name: &str| e.attr(name).and_then(|v| parse_double(v.trim())).filter(|n| n.is_finite());
    let clamp = |v: f64, lo: f64, hi: f64| if v < lo { lo } else if v > hi { hi } else { v };
    let kind = if e.tag == "input" { format!("input-{}", input_type(dom, element).unwrap_or_default()) } else { e.tag.clone() };
    match kind.as_str() {
        "input-range" => {
            let s = crate::slider::Slider::of(|name| e.attr(name));
            Some(Gauge { value: s.value(e.attr("value")), min: s.min, max: s.max, low: s.step, high: s.base, ..Default::default() })
        }
        "input-color" => {
            let value = e.attr("value").unwrap_or("").trim();
            let rgb = (value.chars().count() == 7 && value.starts_with('#'))
                .then(|| value[1..].trim_matches(|c: char| c.is_ascii_whitespace()))
                .filter(|h| !h.is_empty() && h.len() <= 8 && h.bytes().all(|c| c.is_ascii_hexdigit()))
                .and_then(|h| u32::from_str_radix(h, 16).ok());
            Some(Gauge { value: 0.0, min: 0.0, max: 1.0, rgba: rgb.map_or(0x000000FF, |rgb| (rgb << 8) | 0xFF), ..Default::default() })
        }
        "progress" => {
            let max = number("max").filter(|&m| m > 0.0).unwrap_or(1.0);
            Some(match number("value") {
                Some(v) => Gauge { value: clamp(v, 0.0, max), min: 0.0, max, ..Default::default() },
                None => Gauge { value: 0.0, min: 0.0, max, indeterminate: true, ..Default::default() },
            })
        }
        "meter" => {
            let min = number("min").unwrap_or(0.0);
            let max = min.max(number("max").unwrap_or(1.0));
            let low = clamp(number("low").unwrap_or(min), min, max);
            let high = clamp(number("high").unwrap_or(max), low, max);
            let optimum = clamp(number("optimum").unwrap_or((min + max) / 2.0), min, max);
            Some(Gauge { value: clamp(number("value").unwrap_or(0.0), min, max), min, max, low, high, optimum, ..Default::default() })
        }
        _ => None,
    }
}

impl Compilation {
    /// A list item's line box uses its own font, independent of the select's line-height.
    pub(super) fn list_line_height(&self, c: &Computed) -> f64 {
        let face = self.face_of(c);
        self.options.font_metrics.as_ref().and_then(|m| m(&face, c.font_size)).map_or((c.font_size * 1.15).round_ties_even(), |m| m.1)
    }

    /// The natural size of the image an object shows (its data's file); None for none or another kind of data.
    pub(crate) fn object_size(&self, element: ElementId) -> Option<(f64, f64)> {
        let data = self.dom[element].attr(if self.dom[element].tag == "embed" { "src" } else { "data" })?;
        self.options.image_size.as_ref().and_then(|f| f(data)).filter(|&(w, h)| w > 0.0 && h > 0.0)
    }

    /// A list box's group label: a row of its own, in bold.
    fn group_label_row(&mut self, item: ElementId, b: NodeId, row: f64, text: &Computed) {
        let mut bold = text.clone();
        bold.font_weight = 700;
        // (Upright: 2 px at its line's ends and 1 px under it; its line turned, that is on its left in `vertical-rl`.)
        let writing_mode = super::finish::writing_mode_of(&text.writing_mode);
        let [left, top, right, bottom] = match writing_mode {
            UiWritingMode::HorizontalTb => [2.0, 0.0, 2.0, 1.0],
            UiWritingMode::VerticalRl | UiWritingMode::SidewaysRl => [1.0, 2.0, 0.0, 2.0],
            _ => [0.0, 2.0, 1.0, 2.0],
        }
        .map(UiLength::Points);
        let mut label = UiStyle { display: UiDisplay::Block, padding: UiEdgeLengths { left, top, right, bottom }, writing_mode, ..UiStyle::initial() };
        *block_size(&mut label) = UiLength::Points(row - 1.0);
        let label = Node::new(label);
        let label = self.tree.add_node(label);
        let shown = self.dom[item].attr("label").filter(|l| !l.is_empty()).unwrap_or(" ").to_string();
        let leaf = self.text_leaf(&shown, &bold);
        self.tree.add(label, &[leaf]);
        self.tree.add(b, &[label]);
    }

    /// Build the visible list rows with their own cascade. Return the widest label
    /// and tallest row for a list box with an intrinsic width or height.
    fn list_rows(&mut self, parent: ElementId, parent_node: NodeId, text: &Computed, elements: &mut Vec<CompiledElement>) -> (f64, f64) {
        let items: Vec<_> = self.dom.elements(parent).filter(|&e| matches!(self.dom[e].tag.as_str(), "option" | "optgroup")).collect();
        let mut widest = 0.0_f64;
        let mut tallest = 0.0_f64;
        for item in items {
            let tag = self.dom[item].tag.clone();
            let group = tag == "optgroup";
            let (mut unsupported, mut paint) = (HashSet::new(), HashSet::new());
            let mut row = self.compute(item, text, &mut unsupported, &mut paint);
            row.white_space = "pre".into();
            row.selectable = false;
            row.line_height_kind = LineHeightKind::Normal;
            row.line_height = 0.0;
            let mut style = self.finish(&mut row, text, false, &tag, &mut unsupported, self.options.best_effort);
            let backdrop = self.backdrop(&row, &mut paint);
            self.finish_paint(&mut style, &row, &mut paint, backdrop.is_some());
            let normal = self.list_line_height(&row);
            // (A group's label is as high as an option: 1.2em at least, and a pixel.)
            let label = normal.max((row.font_size * 1.2 * 64.0).round() / 64.0) + 1.0;
            let edges = block_edges(&style);
            let inside = style.box_sizing == UiBoxSizing::BorderBox;
            if !group && block_size(&mut style).unit == UiLengthUnit::Auto {
                *block_size(&mut style) = UiLength::Points(normal + if inside { edges } else { 0.0 });
            }
            let shown = crate::values::collapse(&self.dom[item].attr("label").map(str::to_string)
                .unwrap_or_else(|| if group { String::new() } else { text_content(&self.dom, item) }));
            if style.display != UiDisplay::None {
                let face = self.face_of(&row);
                let width = self.options.text_width.as_ref()
                    .and_then(|tw| tw(&face, row.font_size, &shown)).unwrap_or(0.0);
                let inset = inline_edges(&style);
                widest = widest.max(width + inset + if group { 4.0 } else { 0.0 });
                let least = if is_turned(&style) { style.min_width } else { style.min_height };
                let height = points(*block_size(&mut style)).max(points(least));
                tallest = tallest.max(if group { label } else if inside { height } else { height + edges });
            }
            style.shrink = 0.0;
            let mut n = Node::new(style);
            let e = &self.dom[item];
            n.name = Some(shared_name(e.id().unwrap_or(&tag)));
            n.tag = Some(shared_name(&tag));
            n.control = if group { Control::None } else { Control::ListOption };
            n.checked = !group && selector::option_chosen(&self.dom, item);
            // (Its background is its own box's, square: not a control's face.)
            n.page_look = !group;
            n.disabled = e.has_attr("disabled") || self.tree[parent_node].disabled;
            n.background = backdrop.map(Box::new);
            n.shadows = shadows_of(&row);
            let b = self.tree.add_node(n);
            self.tree.add(parent_node, &[b]);
            self.unsupported.extend(unsupported.iter().cloned());
            self.not_drawn.extend(paint.iter().cloned());
            let mut unsupported = Vec::from_iter(unsupported);
            let mut not_drawn = Vec::from_iter(paint);
            unsupported.sort();
            not_drawn.sort();
            elements.push(CompiledElement { element: item, tag, node: b, unsupported, not_drawn });
            if group {
                self.group_label_row(item, b, label, &row);
                let (width, height) = self.list_rows(item, b, &row, elements);
                if self.tree[b].style.display != UiDisplay::None {
                    widest = widest.max(width);
                    tallest = tallest.max(height);
                }
            } else {
                let leaf = self.text_leaf(if shown.is_empty() { " " } else { &shown }, &row);
                self.tree.add(b, &[leaf]);
            }
        }
        (widest, tallest)
    }
}

/// How deep `build` goes below the page's root: twice the parser's depth (`html::MAX_DEPTH`), which only a tree scripts
/// made can pass. The elements deeper are not compiled (`TOO_DEEP`): no stack would hold them (the C# Build's).
pub(crate) const MAX_BUILD_DEPTH: usize = 2 * crate::html::MAX_DEPTH;

/// Why the elements past `MAX_BUILD_DEPTH` are not compiled.
pub(crate) const TOO_DEEP: &str = "elements nested deeper than 1024 (not compiled)";

/// An element being built (`Compilation::build`), between its own work before its children and after them: on the heap,
/// so that the recursion keeps no more than a pointer a level.
pub(super) struct Open {
    pub element: ElementId,
    pub c: Computed,
    pub children_ids: Vec<ElementId>,
    pub children: Vec<NodeId>,
    pub inside: bool,
    pub hidden: bool,
    pub runs: bool,
    pub flows: bool,
    pub in_table: bool,
    pub preserves: bool,
    pub tag: String,
    pub after: Option<NodeId>,
    pub after_counters: Option<(NodeId, Computed, Option<String>)>,
    /// The counters its `::marker`'s content reads.
    pub marker_counters: Option<Vec<super::pseudo::Counter>>,
    pub element_at: usize,
    pub list_item: bool,
    /// Whether its first line has a style (`first_line.rs`).
    pub lined: bool,
    pub node: NodeId,
    pub ordinal: Option<i32>,
    pub own: HashSet<String>,
    pub throwaway_own: HashSet<String>,
}

/// An element built before its children (`Compilation::build_open`): its node, or a MathML box whose children its MathML
/// layout builds (`build_math`, from the small frame).
pub(super) enum Opened {
    Done(NodeId),
    Math(Box<Computed>, NodeId, HashSet<String>),
}

/// What the children of an element being built (`Open`) are built in.
struct Around {
    /// A closed <details>: all but its `summary` is built and not rendered.
    closed: bool,
    summary: Option<ElementId>,
    /// What the first line still waits for.
    line: FirstLine,
    /// Whether the child being built is not rendered.
    unrendered: bool,
    /// What was before it (`Compilation::said`).
    said: Said,
}

/// The kind of editable field an element is, if it is one.
fn field_kind(e: &crate::html::Element) -> Option<FieldKind> {
    match e.tag.as_str() {
        "textarea" => Some(FieldKind::TextArea),
        "input" => match e.attr("type").unwrap_or("").trim().lower_invariant().as_str() {
            "" | "text" => Some(FieldKind::Text),
            "password" => Some(FieldKind::Password),
            "email" => Some(FieldKind::Email),
            "search" => Some(FieldKind::Search),
            "url" => Some(FieldKind::Url),
            "tel" => Some(FieldKind::Tel),
            "number" => Some(FieldKind::Number),
            "hidden" | "date" | "month" | "week" | "time" | "datetime-local" | "range" | "color" | "checkbox" | "radio" | "file" | "submit"
            | "image" | "reset" | "button" => None,
            // (A type HTML does not know: a text field.)
            _ => Some(FieldKind::Text),
        },
        _ => None,
    }
}

/// What a field's :focus rules change of its look (`focused`, its values with the focus, against `c`).
fn field_focus(focused: &Computed, c: &Computed) -> FieldFocus {
    FieldFocus {
        background: if focused.background != c.background { focused.background } else { None },
        border: if focused.border_color_top != c.border_color_top { Some(focused.border_color_top.unwrap_or(focused.color)) } else { None },
        text: if focused.color != c.color { Some(focused.color) } else { None },
        outline: !matches!(focused.outline_style.as_str(), "none" | "hidden") && focused.outline_width > 0.0,
    }
}

/// Whether what `element` holds is edited: by its own `contenteditable`, or by the nearest one around it that says (HTML
/// §6.8.1).
fn edits(dom: &crate::html::Dom, mut element: Option<ElementId>) -> bool {
    while let Some(id) = element {
        match dom[id].attr("contenteditable").map(|value| value.to_ascii_lowercase()).as_deref() {
            Some("" | "true" | "plaintext-only") => return true,
            Some("false") => return false,
            _ => element = dom[id].parent,
        }
    }
    false
}

/// The line height a single-line field declares, in pixels; None for its font's own, which it has where it declares one no
/// higher than its font, in whole pixels (Chromium 152, `InnerEditorElement`; HTML §15.5.4: no lower than normal).
pub(super) fn field_line(c: &Computed) -> Option<f64> {
    let line = match c.line_height_kind {
        LineHeightKind::Number => c.line_height * c.font_size,
        LineHeightKind::Length => c.line_height,
        LineHeightKind::Normal => return None,
    };
    (line.trunc() > c.font_size).then_some(line)
}

/// A text's line height as a multiple of its font size (0 for normal); a length on a text of size 0, as it is: its lines
/// are that high (Chromium 152; its `line_height_unit` says a length). Its lines are no higher than the longest length.
fn line_height_ratio(c: &Computed) -> f64 {
    use crate::values::LONGEST;
    match c.line_height_kind {
        LineHeightKind::Number if c.line_height * c.font_size > LONGEST => LONGEST / c.font_size,
        LineHeightKind::Number => c.line_height,
        LineHeightKind::Length if c.font_size > 0.0 => c.line_height.min(LONGEST) / c.font_size,
        LineHeightKind::Length => c.line_height.min(LONGEST),
        LineHeightKind::Normal => 0.0,
    }
}

/// A text as its text-transform writes it.
pub(super) fn text_transformed(text: &str, c: &Computed, before: impl FnOnce() -> Option<char>) -> String {
    match c.text_other.get("text-transform").map(String::as_str) {
        Some("uppercase") => super::text_case::upper(text, c.lang.as_deref()),
        Some("lowercase") => super::text_case::lower(text, c.lang.as_deref()),
        Some("capitalize") => super::text_case::capitalized(text, before()),
        _ => text.to_string(),
    }
}

/// The core's white-space of a computed one.
pub(super) fn ui_white_space(white_space: &str) -> UiWhiteSpace {
    match white_space {
        "nowrap" => UiWhiteSpace::NoWrap,
        "pre" => UiWhiteSpace::Pre,
        "pre-wrap" => UiWhiteSpace::PreWrap,
        "pre-line" => UiWhiteSpace::PreLine,
        "break-spaces" => UiWhiteSpace::BreakSpaces,
        _ => UiWhiteSpace::Normal,
    }
}

/// A text's decoration lines: their colour (its element's own lines', else those its ancestors give it; 0 when there
/// are none) and their style the same way (solid when none is named: 0; 1 double, 2 dotted, 3 dashed, 4 wavy).
fn decoration_of(c: &Computed) -> (u32, u8) {
    let own_lines = c.own_lines() != [false; 3];
    if c.text_lines() == [false; 3] {
        return (0, 0);
    }
    let lines = fade(if own_lines { c.line_rgba() } else { c.decoration_inherited_rgba }, if c.shows_contents() { c.group_opacity() } else { 0.0 });
    let line_style = if own_lines { c.decoration_style.as_deref() } else { c.decoration_inherited_style.as_deref() };
    let decoration_style = match line_style {
        Some("double") => 1,
        Some("dotted") => 2,
        Some("dashed") => 3,
        Some("wavy") => 4,
        _ => 0,
    };
    (lines, decoration_style)
}

/// The reasons added to an element's list (each once), the list kept in order.
fn add_sorted<'a>(list: &mut Vec<String>, reasons: impl IntoIterator<Item = &'a String>) {
    for reason in reasons {
        if !list.contains(reason) {
            list.push(reason.clone());
        }
    }
    list.sort_by(|a, b| super::ordinal(a, b));
}

/// White space alone between blocks (or at a block's ends) makes no line. At the ends of an `inline` box it is on the
/// line the box is on (`a<span> </span>b`: a space between the letters, in the span). In an `inline` box, white space
/// alone after a block-level box in flow (a block, a table part; not a float) makes no box either, whatever follows it
/// (Blink's Text::TextLayoutObjectIsNeeded, `<span><div/> <div/></span>`; Chromium 152, WPT CSS2
/// `table-anonymous-objects-167`: no space between the table its cells make and the span after it).
fn drop_blank_between_blocks(tree: &Tree, children: &mut Vec<NodeId>, inline: bool) {
    let in_line = |tree: &Tree, n: NodeId| match &tree[n].text {
        Some(t) => !is_collapsible(t),
        None => {
            tree[n].line_break
                || matches!(
                    tree[n].style.display,
                    UiDisplay::Inline | UiDisplay::InlineBlock | UiDisplay::InlineFlex | UiDisplay::InlineTable | UiDisplay::InlineGrid
                )
        }
    };
    // The box before a child, past those that make none (display: none).
    let block_level_before = |tree: &Tree, children: &[NodeId], i: usize| {
        let before = children[..i].iter().rev().map(|&n| &tree[n]).find(|n| n.text.is_some() || n.style.display != UiDisplay::None);
        before.is_some_and(|n| {
            n.text.is_none()
                && !n.line_break
                && !n.style.floats()
                && !matches!(n.style.position, UiPosition::Absolute | UiPosition::Fixed)
                && matches!(
                    n.style.display,
                    UiDisplay::Block
                        | UiDisplay::FlowRoot
                        | UiDisplay::Flex
                        | UiDisplay::Grid
                        | UiDisplay::Table
                        | UiDisplay::Math
                        | UiDisplay::TableRowGroup
                        | UiDisplay::TableHeaderGroup
                        | UiDisplay::TableFooterGroup
                        | UiDisplay::TableRow
                        | UiDisplay::TableCell
                        | UiDisplay::TableCaption
                        | UiDisplay::TableColumn
                        | UiDisplay::TableColumnGroup
                )
        })
    };
    let mut i = children.len();
    while i > 0 {
        i -= 1;
        let blank = tree[children[i]].text.as_deref().is_some_and(is_collapsible);
        if !blank {
            continue;
        }
        // (What makes no box is not beside it: `x<script></script> <script></script>y` keeps its space.)
        let shown = |n: &&NodeId| tree[**n].text.is_some() || tree[**n].style.display != UiDisplay::None;
        let before = children[..i].iter().rev().find(shown).map_or(inline, |&n| in_line(tree, n));
        let after = children[i + 1..].iter().find(shown).map_or(inline, |&n| in_line(tree, n));
        if !before && !after || inline && block_level_before(tree, children, i) {
            children.remove(i);
        }
    }
}

/// The words of a space-separated list, each once, in their order.
fn distinct_words(list: &str) -> Vec<String> {
    let mut words: Vec<String> = Vec::new();
    for w in list.split(' ').filter(|w| !w.is_empty()) {
        if !words.iter().any(|c| c == w) {
            words.push(w.to_string());
        }
    }
    words
}

/// Whose animations are made (`Compilation::animations_of`): an element, or its pseudo-element (`before`, `after`…,
/// without its colons), and the name `finish` knows it by.
#[derive(Clone, Copy)]
pub(super) struct Animated<'a> {
    pub element: ElementId,
    pub pseudo: Option<&'a str>,
    pub tag: &'a str,
}

/// A node's transitions and animations (None when it has neither); the opacity an animation moves only with animations.
/// `with_parent`: the colour it inherits moves with its parent's here, its texts one by one. (Not on a page whose colours go by
/// declarations, `goes_by_declarations`: what is under an element is computed again with it there.)
pub(super) fn node_motion(c: &Computed, animations: Option<Vec<crate::motion::Animation>>, animated_opacity: Option<f64>, with_parent: bool) -> Option<Box<crate::node::NodeMotion>> {
    use crate::motion::{BORDER_OF_TEXT, FILL_OF_TEXT, TEXT_OF_PARENT, TransitionSpec};
    let m = c.motion.as_deref();
    let mut transitions = TransitionSpec::of(
        m.and_then(|m| m.transition_properties.as_deref()),
        m.and_then(|m| m.transition_durations.as_deref()),
        m.and_then(|m| m.transition_easings.as_deref()),
        m.and_then(|m| m.transition_delays.as_deref()),
    )
    .map(|specs| super::changes::by_what_moves(specs, c));
    if let Some(moves) = c.color_moves.as_deref().filter(|_| with_parent && !transitions.iter().flatten().any(|s| s.covers("color"))) {
        transitions.get_or_insert_default().push(TransitionSpec { property: TEXT_OF_PARENT.into(), ..moves.clone() });
    }
    if let Some(specs) = &mut transitions {
        // (One of no width moves nothing that shows: at once, and no transition for each element whose text's colour changes.)
        match super::paint::border_drawn(c) {
            (None, true) => TransitionSpec::following(specs, BORDER_OF_TEXT),
            (None, false) => TransitionSpec::at_once(specs, BORDER_OF_TEXT),
            _ => {}
        }
        if c.background.is_none() {
            TransitionSpec::following(specs, FILL_OF_TEXT);
        }
    }
    let animated_opacity = if animations.is_some() { animated_opacity } else { None };
    (transitions.is_some() || animations.is_some()).then(|| Box::new(crate::node::NodeMotion { transitions, animations, animated_opacity }))
}

/// Its transformation's functions, for a transition of it, when it draws one (`s.transform`, as `finish` folds them).
pub(super) fn transform_source_of(c: &Computed, s: &UiStyle) -> Option<Box<super::transform::TransformSource>> {
    c.motion
        .as_deref()
        .filter(|_| !s.transform.is_none())
        .and_then(|m| super::transform::TransformSource::of_motion(m, super::finish::transform_inset(m, s)))
        .filter(|t| t.matrix().map(|t| t.to_ui()) == Some(s.transform))
        .map(Box::new)
}

/// An element's place in the top layer (`Node::top_layer`), 0 for one out of it; its backdrop's is the one before.
pub(super) fn top_layer_of(dom: &crate::html::Dom, element: ElementId) -> u32 {
    match dom[element].top_layer {
        0 => 0,
        order => layer_of_order(order),
    }
}

pub(super) fn layer_of_order(order: u32) -> u32 {
    order.saturating_mul(2).saturating_add(1)
}

/// A filter that draws (even brightness(1) or opacity() alone): a filtered layer, an empty filter at least, so its text
/// is drawn in grayscale as Edge draws it.
pub(super) fn filter_of(c: &Computed) -> Option<crate::filter::NodeFilter> {
    match c.filter.as_deref() {
        Some(f) if f.drawn => Some(f.to_filter(c.color).unwrap_or_default()),
        Some(f) => f.to_filter(c.color),
        None => None,
    }
}

/// Its backdrop-filter's layer and opacity.
pub(super) fn backdrop_of(c: &Computed) -> Option<Box<crate::node::Backdrop>> {
    c.backdrop_filter
        .as_deref()
        .map(|f| Box::new(crate::node::Backdrop { filter: f.to_filter(c.color).unwrap_or_default(), opacity: f.opacity }))
}

/// background-clip as the host paints it (text: as border-box, reported).
pub(super) fn background_clip_of(c: &Computed) -> u8 {
    match c.background_clip.as_deref() {
        Some("padding-box") => crate::node::BACKGROUND_CLIP_PADDING_BOX,
        Some("content-box") => crate::node::BACKGROUND_CLIP_CONTENT_BOX,
        Some("text") => crate::node::BACKGROUND_CLIP_TEXT,
        Some("border-area") => crate::node::BACKGROUND_CLIP_BORDER_AREA,
        _ => crate::node::BACKGROUND_CLIP_BORDER_BOX,
    }
}

/// A grid container's tracks and areas. One that is a formatting context of its own whatever its parent (layout or paint
/// containment, content-visibility, a query container) is no subgrid: `subgrid` is `none` there (CSS Grid 2 §9).
fn grid_of(c: &Computed, style: &UiStyle) -> Option<Box<Grid>> {
    use crate::computed::context::{CONTAIN_LAYOUT, CONTENT_VISIBILITY};
    let apart = c.context_reasons & (CONTAIN_LAYOUT | CONTENT_VISIBILITY) != 0 || c.container_type != 0;
    let tracks = |list: &Option<String>| list.clone().filter(|list| !apart || !list.starts_with("subgrid"));
    (style.display == UiDisplay::Grid || style.display == UiDisplay::InlineGrid).then(|| {
        Box::new(Grid {
            columns: tracks(&c.grid_columns),
            rows: tracks(&c.grid_rows),
            areas: c.grid_areas.clone(),
            auto_columns: c.grid_auto_columns.clone(),
            auto_rows: c.grid_auto_rows.clone(),
        })
    })
}

/// A grid item's lines, None when all four are auto.
fn grid_placement_of(c: &Computed) -> Option<Box<GridPlacement>> {
    let auto_line = crate::node::GridLine::default();
    if c.grid_row_start == auto_line && c.grid_row_end == auto_line && c.grid_column_start == auto_line && c.grid_column_end == auto_line {
        return None;
    }
    Some(Box::new(GridPlacement {
        row_start: c.grid_row_start.clone(),
        row_end: c.grid_row_end.clone(),
        column_start: c.grid_column_start.clone(),
        column_end: c.grid_column_end.clone(),
    }))
}

/// A cell's colspan and rowspan, a column's or column group's span.
fn table_spans(e: &crate::html::Element, tag: &str, style: &mut UiStyle) {
    if tag == "td" || tag == "th" {
        style.column_span = span(e, "colspan", 1).clamp(1, 1000) as u32;
        // rowspan="0": to the end of its row group.
        let rows = span(e, "rowspan", 1);
        style.row_span = if rows == 0 { 65534 } else { rows.clamp(1, 65534) as u32 };
    } else if tag == "col" || tag == "colgroup" {
        style.column_span = span(e, "span", 1).clamp(1, 1000) as u32;
    }
}

/// A child that is a block in the flow (not inline-level, not out of flow, not floating).
pub fn is_block_level(tree: &Tree, n: NodeId) -> bool {
    let n = &tree[n];
    n.text.is_none()
        && !n.line_break
        && matches!(n.style.display, UiDisplay::Block | UiDisplay::FlowRoot | UiDisplay::Flex | UiDisplay::Table | UiDisplay::Grid)
        && n.style.position != UiPosition::Absolute
        && n.style.position != UiPosition::Fixed
        && !n.style.floats()
}

/// An HTML span attribute's value (colspan, rowspan, span), or `fallback` when it has none or a bad one.
fn span(e: &crate::html::Element, name: &str, fallback: i32) -> i32 {
    e.attr(name).and_then(|v| parse_int(v.trim())).filter(|&n| n >= 0).unwrap_or(fallback)
}

/// Whether white-space keeps line breaks (a `<br>` before a text of white space alone in a table then keeps it).
fn preserves_breaks(white_space: &str) -> bool {
    matches!(white_space, "pre" | "pre-wrap" | "pre-line" | "break-spaces")
}

/// What the box `n` leaves before what follows it: Some(true) a text, Some(false) another box, None no box in the flow.
fn last_box(tree: &Tree, n: NodeId, breaks_kept: bool) -> Option<bool> {
    let node = &tree[n];
    if node.text.is_some() {
        return Some(true);
    }
    if node.line_break {
        return Some(breaks_kept);
    }
    let s = &node.style;
    if s.display == UiDisplay::None || matches!(s.position, UiPosition::Absolute | UiPosition::Fixed) || s.floats() {
        return None;
    }
    if s.display == UiDisplay::Contents {
        return node.children.iter().rev().find_map(|&ch| last_box(tree, ch, breaks_kept));
    }
    Some(false)
}

/// A text of white space alone directly in a table, a row group or a row makes no box unless the box before it is a text
/// (or a line break, where line breaks are kept), floats, absolutes and hidden boxes passed over: after a cell, a row, an
/// element or at the start it goes, white-space: pre included. As Edge 158 does (CSS 2.1 §17.2.1 removes it beside table
/// parts; Blink's Text::TextLayoutObjectIsNeeded, measured: `display: table-row; white-space: pre` with
/// `<cell>a</cell> <!-- -->bc<!-- --> <cell>d</cell>` keeps the second space only, CSS2 table-anonymous-objects-201, -202).
fn table_white_space(tree: &Tree, children: &mut Vec<NodeId>, breaks_kept: bool) {
    let mut after_text = false;
    children.retain(|&n| {
        if tree[n].text.as_deref().is_some_and(is_collapsible) && !after_text {
            return false;
        }
        if let Some(text) = last_box(tree, n, breaks_kept) {
            after_text = text;
        }
        true
    });
}

/// CSS 2.1 §17.2.1: cells outside a row in an anonymous row, rows outside a table in an anonymous table; in a table or a
/// row group, what is no part of a table in an anonymous row too (anonymous_rows). `node`: the box whose children they are.
pub(super) fn anonymous_table_boxes(tree: &mut Tree, node: NodeId, children: &mut Vec<NodeId>) {
    let parent = tree[node].style.display;
    let cell = |t: &Tree, n: NodeId| t[n].text.is_none() && t[n].style.display == UiDisplay::TableCell;
    // A proper table child (a row, a row group, a caption, a column or a column group) outside a table, in one anonymous
    // table with those beside it; a column in a column group is where it belongs (CSS 2.1 §17.2.1 rule 2.3, Blink's
    // `LayoutObject::AddChild` `needs_table`; Edge 158, WPT CSS2 `table-layout-applies-to-002`: the column groups of a
    // block's rows are its anonymous table's).
    let proper = |t: &Tree, n: NodeId| {
        t[n].text.is_none()
            && match t[n].style.display {
                UiDisplay::TableRow
                | UiDisplay::TableRowGroup
                | UiDisplay::TableHeaderGroup
                | UiDisplay::TableFooterGroup
                | UiDisplay::TableCaption
                | UiDisplay::TableColumnGroup => true,
                UiDisplay::TableColumn => parent != UiDisplay::TableColumnGroup,
                _ => false,
            }
    };
    // In an inline box, an inline table (Blink's `LayoutTable::CreateAnonymousWithParent`; Edge 158, WPT CSS2
    // `table-layout-applies-to-001`).
    let table = if parent == UiDisplay::Inline { UiDisplay::InlineTable } else { UiDisplay::Table };
    match parent {
        // (No box: its parts are its parent's, `move_table_parts`.)
        UiDisplay::Contents => {}
        // Nothing in a column has a box, nor in a column group but its columns (Blink's `LayoutTableCol::IsChildAllowed`).
        UiDisplay::TableColumn | UiDisplay::TableColumnGroup => {
            children.retain(|&n| tree[n].text.is_none());
            for &n in children.iter() {
                if parent == UiDisplay::TableColumn || tree[n].style.display != UiDisplay::TableColumn {
                    tree[n].style.display = UiDisplay::None;
                }
            }
        }
        // A table that holds no part of a table keeps its content: the core gives it one anonymous cell.
        UiDisplay::Table | UiDisplay::InlineTable if children.iter().any(|&n| is_table_part(tree, n)) => {
            anonymous_rows(tree, node, children, &|tree, n| is_table_part(tree, n) && tree[n].style.display != UiDisplay::TableCell);
        }
        UiDisplay::Table | UiDisplay::InlineTable => {}
        // (In a row group a row alone is no content of an anonymous one: a caption, a column or a row group there is a table
        // of its own in a cell; Blink's `LayoutTableSection::AddChild`, Chromium 152, WPT CSS2 `table-anonymous-objects-105`.)
        UiDisplay::TableRowGroup | UiDisplay::TableHeaderGroup | UiDisplay::TableFooterGroup => {
            anonymous_rows(tree, node, children, &|tree, n| tree[n].text.is_none() && tree[n].style.display == UiDisplay::TableRow);
        }
        UiDisplay::TableRow => wrap(tree, node, children, &proper, table, "#anonymous-table"),
        _ => {
            wrap(tree, node, children, &cell, UiDisplay::TableRow, "#anonymous-row");
            wrap(tree, node, children, &proper, table, "#anonymous-table");
        }
    }
}

/// Hidden, or a `display: contents` box whose children were moved out of it.
fn makes_no_box(tree: &Tree, n: NodeId) -> bool {
    tree[n].style.display == UiDisplay::None || tree[n].table_parts == TableParts::Moved
}

/// An anonymous part of a table for children of `node`: what tables and lines inherit is its, the rest initial (Blink's
/// `CreateAnonymousStyleWithDisplay`; WPT CSS2 `content-142`: a cell in a `<table>` made a block keeps the 2 px around it).
fn anonymous_part(tree: &Tree, node: NodeId, display: UiDisplay, name: &str) -> Node {
    let around = &tree[node];
    let s = &around.style;
    let mut part = Node::new(UiStyle {
        display,
        writing_mode: s.writing_mode,
        text_direction: s.text_direction,
        text_align: s.text_align,
        text_indent: s.text_indent,
        word_spacing: s.word_spacing,
        white_space: s.white_space,
        text_flags: super::finish::anonymous_text_flags(s),
        border_collapse: s.border_collapse,
        border_spacing_x: s.border_spacing_x,
        border_spacing_y: s.border_spacing_y,
        caption_side: s.caption_side,
        ..anonymous_style()
    });
    (part.strut, part.style.line_height_unit) = (around.strut.clone(), s.line_height_unit);
    part.name = Some(shared_name(name));
    part
}

/// An absolute or a fixed box: a block, whatever part of a table it asks to be (CSS 2.1 §9.7).
fn out_of_flow(tree: &Tree, n: NodeId) -> bool {
    tree[n].text.is_none() && matches!(tree[n].style.position, UiPosition::Absolute | UiPosition::Fixed)
}

/// A box shown as a part of a table: a row, a row group, a cell, a caption, a column or a column group.
fn is_table_part(tree: &Tree, n: NodeId) -> bool {
    tree[n].text.is_none()
        && matches!(
            tree[n].style.display,
            UiDisplay::TableRow
                | UiDisplay::TableRowGroup
                | UiDisplay::TableHeaderGroup
                | UiDisplay::TableFooterGroup
                | UiDisplay::TableCell
                | UiDisplay::TableCaption
                | UiDisplay::TableColumn
                | UiDisplay::TableColumnGroup
        )
}

/// A table's or a row group's children as Blink lays them out (LayoutTable and LayoutTableSection add a child to the last
/// anonymous row when it is their last box, else to a new one; Edge 158 measured): a cell, or anything that is no part of
/// a table (a text, a block, a float, an image), goes into the anonymous row open before it, else opens one; what `ends`
/// it stands beside it: a row, and in a table a row group, a caption or a column. The core gives a row's content outside cells its anonymous cells. Hidden
/// boxes open no row: between two that go into a row they go into it too, after the last one they stay outside it. An
/// absolute box is content like another (Edge 159, probed: alone between rows, it adds a row 0 high and its spacing). A figure's image beside its
/// `display: table-caption` (Wikipedia's thumbnails): an anonymous row, not a box the table leaves out.
fn anonymous_rows(tree: &mut Tree, node: NodeId, children: &mut Vec<NodeId>, ends: &dyn Fn(&Tree, NodeId) -> bool) {
    let mut out: Vec<NodeId> = Vec::with_capacity(children.len());
    let mut row: Vec<NodeId> = Vec::new();
    // Hidden boxes met while a row is open.
    let mut hidden: Vec<NodeId> = Vec::new();
    let close = |tree: &mut Tree, out: &mut Vec<NodeId>, row: &mut Vec<NodeId>, hidden: &mut Vec<NodeId>| {
        if !row.is_empty() {
            let b = anonymous_part(tree, node, UiDisplay::TableRow, "#anonymous-row");
            let b = tree.add_node(b);
            anonymous_table_boxes(tree, b, row);
            tree.add(b, row);
            out.push(b);
            row.clear();
        }
        out.append(hidden);
    };
    for &n in children.iter() {
        let node = &tree[n];
        if node.text.is_none() && makes_no_box(tree, n) {
            if row.is_empty() {
                out.push(n);
            } else {
                hidden.push(n);
            }
            continue;
        }
        if ends(tree, n) && !out_of_flow(tree, n) {
            close(tree, &mut out, &mut row, &mut hidden);
            out.push(n);
        } else {
            row.append(&mut hidden);
            row.push(n);
        }
    }
    close(tree, &mut out, &mut row, &mut hidden);
    *children = out;
}

/// Each run of children that pass the test in one anonymous box, with the white space and the hidden elements between
/// them: a display: none element (a <script>) makes no box, so it does not end a run (CSS 2.1 §17.2.1).
fn wrap(tree: &mut Tree, node: NodeId, children: &mut Vec<NodeId>, part: &dyn Fn(&Tree, NodeId) -> bool, display: UiDisplay, name: &str) {
    let mut i = 0;
    while i < children.len() {
        if !part(tree, children[i]) {
            i += 1;
            continue;
        }
        let mut end = i;
        for j in i + 1..children.len() {
            if part(tree, children[j]) {
                end = j;
            } else if match tree[children[j]].text.as_deref() {
                Some(blank) => !is_collapsible(blank),
                None => !makes_no_box(tree, children[j]),
            } {
                break;
            }
        }
        let b = anonymous_part(tree, node, display, name);
        let inner: Vec<NodeId> = children[i..=end].iter().copied().filter(|&n| tree[n].text.is_none()).collect();
        let b = tree.add_node(b);
        tree.add(b, &inner);
        children.splice(i..=end, [b]);
        i += 1;
    }
}

/// The tab index HTML gives an element (see the C# `TabIndexOf`).
fn tab_index_of(dom: &crate::html::Dom, element: ElementId) -> Option<i32> {
    let e = &dom[element];
    let disabled = matches!(e.tag.as_str(), "button" | "input" | "select" | "textarea") && selector::disabled(dom, element);
    if disabled || e.tag == "input" && eq_ci(e.attr("type").unwrap_or("").trim(), "hidden") {
        return None;
    }
    if let Some(attribute) = e.attr("tabindex") {
        let t = attribute.trim();
        let digits = t.strip_prefix(['+', '-']).unwrap_or(t);
        if !digits.is_empty() && digits.bytes().all(|c| c.is_ascii_digit()) {
            if let Ok(index) = t.parse::<i32>() {
                return Some(index);
            }
        }
    }
    let focusable = match e.tag.as_str() {
        "a" | "area" => e.has_attr("href"),
        "button" | "input" | "select" | "textarea" | "iframe" | "summary" => true,
        "audio" | "video" => e.has_attr("controls"),
        _ => e.attr("contenteditable").is_some_and(|v| !eq_ci(v.trim(), "false")),
    };
    focusable.then_some(0)
}

/// The element's outline (see the C# `OutlineOf`).
fn outline_of(c: &Computed, style: &UiStyle) -> Option<Outline> {
    if matches!(c.outline_style.as_str(), "none" | "hidden") || !c.visible {
        return None;
    }
    let auto = c.outline_style == "auto";
    if !auto && c.outline_width <= 0.0 {
        return None;
    }
    // Its offset and width within the core's coordinates (LF_UI_MAX_COORDINATE; security audit E1 of the hosts at
    // ABI 41/43: an offset of 1e8 px drew a ring of 400 million dots). The C# `OutlineOf` does the same.
    const MAX_COORDINATE: f64 = 1e9;
    let mut offset = line_offset(c.outline_offset.clamp(-MAX_COORDINATE, MAX_COORDINATE));
    if auto {
        let bordered = style.border.top > 0.0 || style.border.right > 0.0 || style.border.bottom > 0.0 || style.border.left > 0.0;
        offset -= 1.0 + if bordered { 1.0 } else { 0.0 };
    }
    let color = fade(c.outline_color.unwrap_or(c.color), c.group_opacity());
    let line = super::paint::line_of(&c.outline_style);
    let sides = if matches!(c.outline_style.as_str(), "inset" | "outset" | "groove" | "ridge") {
        let side = |s: char| super::paint::side_of(&c.outline_style, s, color);
        Some(BorderSides { top: side('t'), right: side('r'), bottom: side('b'), left: side('l') })
    } else {
        None
    };
    Some(Outline { width: if auto { 2.0 } else { line_width(c.outline_width.min(MAX_COORDINATE)) }, offset, rgba: color, auto, line, sides })
}

/// A line's width as Blink keeps it (StyleBuilderConverter's ClampLineWidth, core/css/resolver/style_builder_converter.cc
/// @158.0.8127.100; read, not copied): under a pixel but above none, a pixel; otherwise whole pixels, rounded down
/// (security audit N2: an outline 1e-30 px wide was dotted at that pitch). The C# `LineWidth`. The pixels are the screen's,
/// the page zoomed as it is: a border, an outline and a column's rule of 1, 1.5, 1.7, 2 and 3 px are of 0.8, 0.8, 1.6, 1.6
/// and 2.4 px in Edge 159 at 125 %, a screen's scale or a page's zoom, and of 1.11, 1.11, 1.11, 1.11 and 2.22 px at 90 %
/// (tests/line_widths.rs). An underline's thickness is not one: it keeps its own.
pub(crate) fn line_width(width: f64) -> f64 {
    if !(width > 0.0) {
        return 0.0;
    }
    let scale = lilyframe_truetype::screen_scale();
    // (A zoom is a single's: 1.2 a hair under it.)
    (width * scale + 1e-5).floor().max(1.0) / scale
}

/// An outline's offset, whole pixels as a line's width is, towards the box from either side (measured as it is).
pub(crate) fn line_offset(offset: f64) -> f64 {
    line_width(offset.abs()).copysign(offset)
}

/// A date or time input's type (date, time, datetime-local, month, week); None for anything else.
fn date_input_type(dom: &crate::html::Dom, element: ElementId) -> Option<String> {
    crate::dates::date_input_type(&dom[element].tag, dom[element].attr("type"))
}

/// The colours the browser's sheet (`ua.rs`) gives controls: one that has others is styled by the page.
/// The colour of a placeholder the page gives none.
pub(super) const PLACEHOLDER: u32 = 0x757575FF;

/// A disabled button's face, light: the page shows through it, as through its frame (Edge 159, on white and on green).
const DISABLED_FACE: u32 = 0xD8D8D870;

struct SheetColors {
    field: u32,
    field_border: u32,
    button: u32,
    button_border: u32,
}

impl SheetColors {
    fn of(dark: bool, disabled: bool) -> SheetColors {
        match (dark, disabled) {
            (true, false) => SheetColors { field: 0x3B3B3BFF, field_border: 0x858585FF, button: 0x6B6B6BFF, button_border: 0xFFFFFFFF },
            (true, true) => SheetColors { field: 0x3B3B3B4D, field_border: 0x7676764D, button: 0x1301014D, button_border: 0xC3C3C34D },
            (false, false) => SheetColors { field: 0xFFFFFFFF, field_border: 0x767676FF, button: 0xF0F0F0FF, button_border: 0x000000FF },
            (false, true) => SheetColors { field: 0xEFEFEF4D, field_border: 0x7676764D, button: 0xEFEFEF4D, button_border: 0x7676764D },
        }
    }

    /// What Edge's theme fills a disabled field of its own look with, whatever its background.
    fn disabled_field(dark: bool) -> u32 {
        if dark { 0x3B3B3BFF } else { 0xF5F5F5AD }
    }
}

impl Compilation {
    /// A field's platform look: auto, the browser's border and background (a page that styles either gets CSS's).
    fn native_field_look(&self, c: &Computed, disabled: bool) -> bool {
        let colors = SheetColors::of(self.used_dark(c), disabled);
        matches!(c.appearance.as_str(), "auto" | "textfield")
            && c.border_color_top.unwrap_or(c.color) == colors.field_border
            && c.background == Some(colors.field)
            && c.radii == UiCorners::default()
    }

    /// A button in the platform's look.
    fn native_button(&self, c: &Computed, disabled: bool) -> bool {
        let colors = SheetColors::of(self.used_dark(c), disabled);
        matches!(c.appearance.as_str(), "auto" | "button" | "push-button")
            && c.border_style_top == "outset"
            && c.border_color_top.unwrap_or(c.color) == colors.button_border
            && c.background == Some(colors.button)
            && c.radii == UiCorners::default()
    }
}

/// A button: `<button>`, or an `<input>` of type submit, button or reset.
/// An <input type=file>.
pub fn is_file_input(dom: &crate::html::Dom, element: ElementId) -> bool {
    let e = &dom[element];
    e.tag == "input" && e.attr("type").is_some_and(|t| t.trim().eq_ignore_ascii_case("file"))
}

/// A file input's button and text in the platform's interface language, as Chromium's strings say them.
fn file_input_labels(multiple: bool) -> (&'static str, &'static str) {
    match crate::site::ui_language() {
        "fr" => (if multiple { "Choisir des fichiers" } else { "Choisir un fichier" }, "Aucun fichier n’a été sélectionné"),
        "de" => (if multiple { "Dateien auswählen" } else { "Datei auswählen" }, "Keine ausgewählt"),
        "es" => (if multiple { "Elegir archivos" } else { "Elegir archivo" }, "No se eligió ningún archivo"),
        _ => (if multiple { "Choose Files" } else { "Choose File" }, "No file chosen"),
    }
}

/// Whether a button or another control that is a block, a flex or a grid container in its parent's flow is as wide as its
/// content (HTML, rendering, the button layout: an auto width is `fit-content`): `<button class="flex items-center">` in a
/// plain div.
/// An item of a flexbox or a grid, and one between its two insets, takes the size they give it.
fn shrinks_in_flow(c: &Computed, parent: &Computed, style: &UiStyle) -> bool {
    matches!(style.display, UiDisplay::Block | UiDisplay::FlowRoot | UiDisplay::Flex | UiDisplay::Grid)
        && !matches!(c.parent_display.as_deref().unwrap_or(&parent.display), "flex" | "inline-flex" | "grid" | "inline-grid")
        && !matches!(c.position.as_str(), "absolute" | "fixed")
        && c.style.float == UiFloat::None
}

pub fn is_button(dom: &crate::html::Dom, element: ElementId) -> bool {
    let e = &dom[element];
    e.tag == "button" || e.tag == "input" && matches!(e.attr("type").unwrap_or("").trim().lower_invariant().as_str(), "submit" | "button" | "reset")
}

/// A text area's value: its text, less the one line break that may follow its start tag.
fn text_area_value(dom: &crate::html::Dom, element: ElementId) -> String {
    let text: String = dom[element].children.iter().filter(|&&ch| dom[ch].is_text()).filter_map(|&ch| dom[ch].text.clone()).collect();
    text.strip_prefix("\r\n").or_else(|| text.strip_prefix('\n')).unwrap_or(&text).to_string()
}

/// A select's options' texts in order, their white space collapsed.
pub fn option_texts(dom: &crate::html::Dom, select: ElementId) -> Vec<String> {
    descendants(dom, select)
        .into_iter()
        .filter(|&e| dom[e].tag == "option")
        .map(|o| crate::values::collapse(&dom[o].attr("label").map(str::to_string).unwrap_or_else(|| text_content(dom, o))))
        .collect()
}

/// The chosen option: the last with a selected attribute, else the first not disabled.
pub fn selected_option(dom: &crate::html::Dom, select: ElementId) -> i32 {
    let all: Vec<ElementId> = descendants(dom, select).into_iter().filter(|&e| dom[e].tag == "option").collect();
    if let Some(chosen) = all.iter().rposition(|&o| dom[o].has_attr("selected")) {
        return chosen as i32;
    }
    all.iter().position(|&o| !dom[o].has_attr("disabled")).map_or(0, |p| p as i32)
}

/// The elements under `element`, in document order (not itself).
pub fn descendants(dom: &crate::html::Dom, element: ElementId) -> Vec<ElementId> {
    let mut all = dom.descendants_and_self(element);
    all.remove(0);
    all
}

pub fn text_content(dom: &crate::html::Dom, element: ElementId) -> String {
    dom[element].children.iter().map(|&c| if dom[c].is_text() { dom[c].text.clone().unwrap_or_default() } else { text_content(dom, c) }).collect()
}

/// A checkbox or a radio button input; None otherwise.
pub fn is_toggle(dom: &crate::html::Dom, element: ElementId) -> Option<Control> {
    let e = &dom[element];
    if e.tag != "input" {
        return None;
    }
    toggle_kind(&e.attr("type").unwrap_or("").trim().lower_invariant())
}

/// Its box-shadows, a colour left out being the text colour; none on a box not visible (CSS 2 §11.2: an invisible box
/// draws nothing, its shadows neither, as Blink paints none: its colours are faded out, these are not).
pub(super) fn shadows_of(c: &Computed) -> Option<Vec<crate::node::Shadow>> {
    if !c.visible {
        return None;
    }
    let all = c.box_shadows.as_ref().filter(|a| !a.is_empty())?;
    Some(all.iter().map(|s| crate::node::Shadow { rgba: Some(s.rgba.unwrap_or(c.color)), ..s.clone() }).collect())
}

impl Compilation {
    /// Whether an element's own box shows its text's colour: a text of its own, a marker, a border or a background of it.
    /// (An element that only holds others has nothing to move: a page has thousands, and its `body` may have a transition.)
    fn draws_text_colour(&self, element: ElementId, c: &Computed) -> bool {
        c.color_moves.is_some()
            && (c.background.is_none()
                || c.display.contains("list-item")
                || matches!(super::paint::border_drawn(c), (None, true))
                || self.redraws_text_colour(element, c)
                || self.dom[element].children.iter().any(|&ch| self.dom[ch].text.as_deref().is_some_and(|t| !t.trim_ascii().is_empty())))
    }

    /// Whether one of the page's @keyframes these animations name gives an opacity.
    pub(super) fn animates_opacity(&self, lists: &crate::motion::AnimationLists) -> bool {
        lists.names.iter().any(|name| {
            let fades = |rules: &[(String, Vec<crate::css_parser::Declaration>)]| rules.iter().any(|(_, ds)| ds.iter().any(|d| d.property == "opacity"));
            match self.cascade.keyframes.get(name) {
                Some(rules) => fades(rules),
                None => name.starts_with("-ua-") && self.browsers_keyframes(name).is_some_and(|rules| fades(&rules)),
            }
        })
    }

    /// The animations of an element or of one of its pseudo-elements (`of`; `parent` what it inherits, its element's values
    /// for a pseudo-element; CSS Animations 1 §4): for each name its @keyframes give, its keyframes as the element's values there, each computed as the element is with the keyframe's declarations applied over it (the element's own
    /// values where a keyframe, or the implicit first and last, names none). What keyframes animate that is not run yet
    /// is reported in `not_drawn`.
    pub(super) fn animations_of(
        &mut self,
        of: Animated,
        before: &Computed,
        parent: &Computed,
        is_root: bool,
        own_opacity: Option<f64>,
        not_drawn: &mut HashSet<String>,
    ) -> Option<Vec<crate::motion::Animation>> {
        use crate::motion::{field, Animation, Easing, Keyframe};
        let Animated { element, pseudo, tag } = of;
        let lists = before.motion.as_ref()?.animations.clone()?;
        if let Some(kept) = self.animations_kept(&of) {
            return Some(kept);
        }
        let read_viewport = std::mem::replace(&mut self.uses_viewport, false);
        let (dependents, important) = match pseudo {
            None => (self.var_dependents.get(&element).cloned().unwrap_or_default(), self.important_of(element)),
            Some(which) => self.pseudo_dependents(element, which),
        };
        let mut result: Option<Vec<Animation>> = None;
        let timelines = if self.cascade.names_timeline() { self.timelines_of(&of, before) } else { Vec::new() };
        for (i, name) in lists.names.iter().enumerate() {
            if name == "none" {
                continue;
            }
            let Some(rules) = self.keyframes_named(name) else { continue };
            // (One of no duration has its start until its delay is over and its end from then on, as its fill keeps them:
            // `animation-duration: 0s` under reduced motion leaves what fades in shown.)
            let mut timing = lists.timing(i);
            let mut along = None;
            // (Along a timeline that is not the clock's, or along none: at rest, `Animation::DRIVEN` from its start to its
            // end, until its page's side says where it is, 0867-animations.js.)
            if let Some(timeline) = timelines.get(i % timelines.len().max(1)).filter(|timeline| *timeline != "auto") {
                if timeline == "none" {
                    continue;
                }
                along = Some(Box::new(self.along(&of, before, parent, i)));
                timing.duration = crate::motion::DRIVEN;
                timing.iterations = if timing.iterations.is_finite() { timing.iterations } else { 1.0 };
                (timing.delay, timing.paused) = (0.0, true);
            }
            let mut by_offset = keyframes_by_offset(&rules);
            for (_, declarations) in &mut by_offset {
                *declarations = self.keyframe_declarations(declarations, before);
            }
            // Those of registered custom properties that more than what its host moves reads: given at each moment, as the
            // others' (`custom_keys`), and what reads them computed again.
            let registered = self.registered_keys(&of, before, parent, is_root, &mut by_offset, &timing.easing, &dependents);
            // Keyframes of registered custom properties alone: each interval sampled, as their values interpolate
            // (`registered_frames`).
            if let Some(sampled) = self.registered_frames(&by_offset, before, &timing.easing) {
                by_offset = sampled;
            }
            // Those its host does not move by itself (`between.rs`), its corners among them where they are more than pixels.
            let mut moving = Vec::new();
            let mut apart = field::NONE;
            if self.options.states {
                let keys = super::moments::keys_of(&by_offset, &timing.easing);
                let corners = self.uneven_radii(of, before, parent, is_root, &keys);
                apart = self.colours_apart(before, parent, is_root, &keys) | self.colour_handed_down(&of, &keys);
                let sizes = self.keyword_sizes(of, before, parent, is_root, &keys);
                moving = self.moving_values(of, before, parent, is_root, &keys, &timing.easing, corners, apart, &sizes);
                if !sizes.is_empty() {
                    by_offset.iter_mut().for_each(|k| k.1.retain(|d| !sizes.contains(&d.property)));
                }
                if corners {
                    by_offset.iter_mut().for_each(|k| k.1.retain(|d| !super::moments::is_corner(&d.property)));
                }
            } else {
                let declared = by_offset.iter().flat_map(|k| &k.1).filter(|d| d.property != "animation-timing-function");
                not_drawn.extend(declared.filter(|d| crate::motion::fields_of(&d.property) == field::NONE).map(|d| format!("animation of {} (not animated yet)", d.property)));
            }
            let mut fields = field::NONE;
            // The lengths its keyframes move, in the order of their kinds (a SortedSet in the C#).
            let mut lengths: std::collections::BTreeSet<u8> = std::collections::BTreeSet::new();
            // What each keyframe gives.
            let mut keys: Vec<(f64, u64)> = Vec::new();
            let mut frame = |this: &mut Self, offset: f64, declarations: &[crate::css_parser::Declaration]| -> Keyframe {
                let easing = keyframe_easing(declarations, timing.easing.clone());
                let declarations: Vec<&crate::css_parser::Declaration> =
                    declarations.iter().filter(|d| d.property != "animation-timing-function").collect();
                let (mut own, mut moved) = (field::NONE, std::collections::BTreeSet::new());
                let made =
                    this.keyframe_of(before, parent, is_root, tag, own_opacity, offset, &declarations, easing, &mut own, &mut moved, &dependents, &important);
                own &= !apart;
                let key = (offset, crate::motion::given(own, moved.iter().copied()));
                keys.insert(if offset > 0.0 { keys.len() } else { 0 }, key);
                fields |= own;
                lengths.extend(moved);
                made
            };
            let mut frames: Vec<Keyframe> = Vec::new();
            for (offset, declarations) in &by_offset {
                frames.push(frame(self, *offset, declarations));
            }
            // The implicit first and last keyframes: the element's own values (§4).
            if frames.is_empty() || frames[0].offset > 0.0 {
                let first = frame(self, 0.0, &[]);
                frames.insert(0, first);
            }
            if frames[frames.len() - 1].offset < 1.0 {
                let last = frame(self, 1.0, &[]);
                frames.push(last);
            }
            // (Custom properties' values of the moment are an element's to be given, not a pseudo-element's.)
            let mut discrete = if pseudo.is_none() { self.custom_keys(element, &rules, &timing.easing) } else { Vec::new() };
            discrete.extend(registered);
            discrete.extend(moving);
            // (One that gives nothing plays all the same: its events are how a page is told that a rule came to match,
            // `@keyframes seen {}`. No frame is made for it.)
            finish_frames(&mut frames, fields);
            result.get_or_insert_with(Vec::new).push(Animation {
                name: name.clone(),
                frames,
                duration: timing.duration,
                delay: timing.delay,
                iterations: timing.iterations,
                direction: timing.direction,
                fill: timing.fill,
                paused: timing.paused,
                fields,
                lengths: (!lengths.is_empty()).then(|| lengths.iter().copied().collect()),
                iteration_start: 0.0,
                end_delay: 0.0,
                easing: Easing::linear(),
                discrete,
                gaps: crate::motion::gaps_of(&keys),
                along,
            });
        }
        self.keep_animations(&of, result.as_ref());
        self.uses_viewport |= read_viewport;
        result
    }

    /// An element's `animation-timeline`, which its `animation` sets back to `auto` where it comes after.
    fn timelines_of(&mut self, of: &Animated, c: &Computed) -> Vec<String> {
        let list = self.declared_list(of.element, of.pseudo);
        match self.declared(&list, &["animation-timeline", "animation"], c) {
            Some((0, value)) => crate::motion::list(&super::lower_invariant(&value)),
            _ => Vec::new(),
        }
    }

    /// What the animation of that place in the list goes along, as a script would be told: its page's side asks at each scroll and
    /// each change of the layout, and each answer computed the element again.
    fn along(&mut self, of: &Animated, c: &Computed, parent: &Computed, place: usize) -> crate::motion::Along {
        let mut nth = |name: &str, initial: &str| {
            let told = self.resolved_one(of.element, of.pseudo, c, parent, name);
            let all = crate::motion::top_level(if told.is_empty() { initial } else { &told }, ',');
            all[place % all.len()].trim().to_string()
        };
        crate::motion::Along { timeline: nth("animation-timeline", "auto"), from: nth("animation-range-start", "normal"), to: nth("animation-range-end", "normal") }
    }

    /// The registered custom properties of these keyframes that something reads its host does not move by itself (a
    /// gradient's angle, a counter, an element under this one): their keys, computed, taken out of the keyframes. The
    /// others are left there, sampled (`registered_frames`): nothing is computed again for them.
    #[allow(clippy::too_many_arguments)]
    fn registered_keys(
        &mut self,
        of: &Animated,
        before: &Computed,
        parent: &Computed,
        is_root: bool,
        by_offset: &mut [(f64, Vec<crate::css_parser::Declaration>)],
        easing: &crate::motion::Easing,
        dependents: &[crate::css_parser::Declaration],
    ) -> Vec<crate::motion::Discrete> {
        use crate::motion::{fields_of, lengths_of, Discrete, REGISTERED};
        if self.cascade.registered.is_empty() || !self.options.states {
            return Vec::new();
        }
        let mut names: Vec<(String, std::rc::Rc<crate::registered::Registered>)> = Vec::new();
        for d in by_offset.iter().flat_map(|k| &k.1).filter(|d| d.property.starts_with("--")) {
            if let Some(r) = self.cascade.registered.get(&d.property).filter(|r| r.syntax.0.is_some())
                && !names.iter().any(|n| n.0 == d.property)
            {
                names.push((d.property.clone(), r.clone()));
            }
        }
        // (Those nothing reads but what the host moves are told to scripts: they stay among the keyframes.)
        let drawn = |(name, r): &(String, std::rc::Rc<crate::registered::Registered>)| {
            let mut own = dependents.iter().filter(|d| d.value.contains(name.as_str())).peekable();
            let read_here = own.peek().is_some();
            // (A shorthand may give more than what it is said to move here.)
            let moved = |d: &crate::css_parser::Declaration| {
                let whole = d.property == "background" && ["gradient(", "url(", "image("].iter().any(|f| d.value.contains(f)) || d.property == "offset";
                !whole && (fields_of(&d.property) != 0 || !lengths_of(&d.property).is_empty())
            };
            if !own.all(moved) {
                return true;
            }
            let holds = of.pseudo.is_none() && (self.dom.elements(of.element).next().is_some() || self.pseudo_of.get(&of.element).is_some_and(|p| p.iter().next().is_some()));
            r.inherits && holds && self.cascade.times_read(name) > u32::from(read_here)
        };
        let drawn: Vec<bool> = names.iter().map(drawn).collect();
        if names.is_empty() {
            return Vec::new();
        }
        // (Its values without what an animation gives it at this moment.)
        let given = super::moments::moved(of.element, of.pseudo).and_then(|key| self.animated.remove(&key).map(|list| (key, list)));
        let own = given.is_some().then(|| self.computed_unmoved(of, before, parent, is_root));
        let base = own.as_ref().unwrap_or(before);
        let mut out = Vec::new();
        for ((name, r), drawn) in names.into_iter().zip(drawn) {
            let own = base.custom.get(&name).map(str::to_string).or_else(|| r.initial.clone()).map(|v| format!("{REGISTERED}{}", crate::registered::moving(&r.syntax, &v)));
            let mut keys = Vec::new();
            for (offset, declarations) in by_offset.iter_mut() {
                let Some(d) = declarations.iter().rev().find(|d| d.property == name) else { continue };
                let value = if super::apply::has_substitution(&d.value) { self.substitute_static(&d.value, &base.custom, 0) } else { Some(d.value.clone()) };
                let value = value.map(|v| self.in_scheme(&r.syntax, v, base));
                let value = value.map(|v| crate::values::resolve_math(&self.resolve_units(v.trim(), base.font_size, self.root_font_size, base)));
                let value = value.and_then(|v| r.syntax.compute(&v));
                keys.push((*offset, keyframe_easing(declarations, easing.clone()), value.map(|v| format!("{REGISTERED}{}", crate::registered::moving(&r.syntax, &v))).or_else(|| own.clone())));
                if drawn {
                    declarations.retain(|d| d.property != name);
                }
            }
            if keys.first().is_none_or(|k: &(f64, _, _)| k.0 > 0.0) {
                keys.insert(0, (0.0, easing.clone(), own.clone()));
            }
            if keys.last().is_none_or(|k| k.0 < 1.0) {
                keys.push((1.0, easing.clone(), own));
            }
            out.push(Discrete { property: if drawn { name } else { format!("{}{name}", crate::motion::TOLD) }, keys, own: None });
        }
        if let Some((key, list)) = given {
            self.animated.insert(key, list);
        }
        out
    }

    /// The unregistered custom properties a @keyframes rule gives, with their keys; those that nothing under the element
    /// reads are told to scripts alone: such an animation would have its page drawn for nothing.
    fn custom_keys(
        &mut self,
        element: ElementId,
        rules: &[(String, Vec<crate::css_parser::Declaration>)],
        easing: &crate::motion::Easing,
    ) -> Vec<crate::motion::Discrete> {
        let mut names: Vec<&str> = Vec::new();
        for d in rules.iter().flat_map(|(_, declarations)| declarations) {
            let name = d.property.as_str();
            // (One of any syntax, `*`, switches as those that are not registered do.)
            if name.starts_with("--") && !names.contains(&name) && self.cascade.registered.get(name).is_none_or(|r| r.syntax.0.is_none()) {
                names.push(name);
            }
        }
        if names.is_empty() {
            return Vec::new();
        }
        let names: Vec<(&str, bool)> = names.into_iter().map(|name| (name, self.reads_custom(element, name))).collect();
        let keyframes: Vec<crate::motion::ScriptKeyframe> = keyframes_by_offset(rules)
            .into_iter()
            .map(|(offset, declarations)| crate::motion::ScriptKeyframe {
                offset,
                easing: keyframe_easing(&declarations, easing.clone()),
                declarations: declarations.into_iter().map(|d| (d.property, d.value)).collect(),
            })
            .collect();
        names
            .into_iter()
            .map(|(name, drawn)| {
                let mut keys = discrete_keys(&keyframes, name);
                // (The implicit first keyframe is eased as the animation is.)
                if let Some(first) = keys.first_mut().filter(|k| k.2.is_none()) {
                    first.1 = easing.clone();
                }
                crate::motion::Discrete { property: if drawn { name.to_string() } else { format!("{}{name}", crate::motion::TOLD) }, keys, own: None }
            })
            .collect()
    }

    /// Whether a rule reads a custom property, or an attribute of the element or of one under it.
    fn reads_custom(&mut self, element: ElementId, name: &str) -> bool {
        self.cascade.reads_custom(name)
            || self.dom.descendants_and_self(element).into_iter().any(|e| {
                self.dom[e].attributes.iter().any(|(_, value)| value.contains(name) && super::apply::has_substitution(value))
            })
    }

    /// What an element's first style transitions from (CSS Transitions 2 §3.2): for each of its transitions, the
    /// declarations @starting-style gives it for the properties that transition, run once as an animation from them to
    /// its own values (named `\u{1}starting-style`, filling backwards through its delay). None without any.
    #[allow(clippy::too_many_arguments)]
    fn starting_animations(
        &mut self,
        element: ElementId,
        before: &Computed,
        parent: &Computed,
        is_root: bool,
        tag: &str,
        own_opacity: Option<f64>,
    ) -> Option<Vec<crate::motion::Animation>> {
        use crate::motion::{field, Animation, Direction, Easing, Fill, TransitionSpec};
        let declarations = self.cascade.starting_declarations(&self.dom, element);
        if declarations.is_empty() {
            return None;
        }
        let m = before.motion.as_deref()?;
        let specs = TransitionSpec::of(
            m.transition_properties.as_deref(),
            m.transition_durations.as_deref(),
            m.transition_easings.as_deref(),
            m.transition_delays.as_deref(),
        )
        .map(|specs| super::changes::by_what_moves(specs, before))?;
        let covers = |p: &str, d: &str| p == "all" || p == d || d.starts_with(&format!("{p}-")) || p.starts_with(&format!("{d}-"));
        // The declarations each transition (the last one naming a property) covers, grouped by timing.
        let mut groups: Vec<(f64, f64, Easing, Vec<crate::css_parser::Declaration>)> = Vec::new();
        for d in &declarations {
            let Some(spec) = specs.iter().rev().find(|s| covers(&s.property, &d.property)) else { continue };
            match groups.iter_mut().find(|g| g.0 == spec.duration && g.1 == spec.delay && g.2 == spec.easing) {
                Some(g) => g.3.push(d.clone()),
                None => groups.push((spec.duration, spec.delay, spec.easing.clone(), vec![d.clone()])),
            }
        }
        let mut out = Vec::new();
        for (i, (duration, delay, easing, ds)) in groups.into_iter().enumerate() {
            let (mut fields, mut lengths) = (field::NONE, std::collections::BTreeSet::new());
            let refs: Vec<&crate::css_parser::Declaration> = ds.iter().collect();
            let first = self.keyframe_of(before, parent, is_root, tag, own_opacity, 0.0, &refs, easing, &mut fields, &mut lengths, &[], &[]);
            let last = self.keyframe_of(before, parent, is_root, tag, own_opacity, 1.0, &[], Easing::linear(), &mut fields, &mut lengths, &[], &[]);
            if fields == field::NONE || duration <= 0.0 {
                continue;
            }
            let mut frames = vec![first, last];
            finish_frames(&mut frames, fields);
            out.push(Animation {
                name: format!("\u{1}starting-style{i}"),
                frames,
                duration,
                delay,
                iterations: 1.0,
                direction: Direction::Normal,
                fill: Fill::Backwards,
                paused: false,
                fields,
                lengths: (!lengths.is_empty()).then(|| lengths.iter().copied().collect()),
                iteration_start: 0.0,
                end_delay: 0.0,
                easing: Easing::linear(),
                discrete: Vec::new(),
                gaps: Vec::new(),
                along: None,
            });
        }
        (!out.is_empty()).then_some(out)
    }

    /// The keyframes of an animation that moves registered custom properties of an interpolating syntax alone, each
    /// interval cut in `REGISTERED_STEPS` keyframes of their interpolated values (eased as the interval is, linear
    /// between them): what reads them then follows them, though it is no linear function of them (a colour mixed, an
    /// angle's sine). None for any other animation (its keyframes as they are).
    fn registered_frames(
        &mut self,
        by_offset: &[(f64, Vec<crate::css_parser::Declaration>)],
        before: &Computed,
        easing: &crate::motion::Easing,
    ) -> Option<Vec<(f64, Vec<crate::css_parser::Declaration>)>> {
        const REGISTERED_STEPS: usize = 16;
        use crate::css_parser::Declaration;
        let mut names: Vec<String> = Vec::new();
        for (_, ds) in by_offset {
            for d in ds.iter().filter(|d| d.property != "animation-timing-function") {
                let r = self.cascade.registered.get(&d.property)?;
                if !d.property.starts_with("--") || !r.syntax.interpolates() {
                    return None;
                }
                if !names.contains(&d.property) {
                    names.push(d.property.clone());
                }
            }
        }
        if names.is_empty() {
            return None;
        }
        // Each property's keyframes: its values where a keyframe gives it, the element's own at 0 and 1 where none does;
        // each with the easing of the interval it starts.
        let mut tracks: Vec<(String, Vec<(f64, String, crate::motion::Easing)>)> = Vec::new();
        for name in &names {
            let r = self.cascade.registered.get(name).cloned()?;
            let own = before.custom.get(name).map(str::to_string).or_else(|| r.initial.clone())?;
            let mut keys: Vec<(f64, String, crate::motion::Easing)> = Vec::new();
            for (offset, ds) in by_offset {
                let Some(d) = ds.iter().rev().find(|d| &d.property == name) else { continue };
                let told = self.in_scheme(&r.syntax, d.value.clone(), before);
                let resolved = crate::values::resolve_math(&self.resolve_units(told.trim(), before.font_size, self.root_font_size, before));
                let value = r.syntax.compute(&resolved)?;
                let e = ds
                    .iter()
                    .rev()
                    .find(|d| d.property == "animation-timing-function")
                    .and_then(|d| crate::motion::Easing::parse(d.value.trim()))
                    .unwrap_or_else(|| easing.clone());
                keys.push((*offset, value, e));
            }
            if keys.first().is_none_or(|k| k.0 > 0.0) {
                keys.insert(0, (0.0, own.clone(), easing.clone()));
            }
            if keys.last().is_none_or(|k| k.0 < 1.0) {
                keys.push((1.0, own, easing.clone()));
            }
            tracks.push((name.clone(), keys));
        }
        let mut offsets: Vec<f64> = tracks.iter().flat_map(|t| t.1.iter().map(|k| k.0)).collect();
        offsets.sort_by(f64::total_cmp);
        offsets.dedup();
        let mut out = Vec::new();
        for (i, &a) in offsets.iter().enumerate() {
            let b = offsets.get(i + 1).copied();
            let steps = if b.is_some() { REGISTERED_STEPS } else { 1 };
            for step in 0..steps {
                let at = b.map_or(a, |b| a + (b - a) * step as f64 / steps as f64);
                let mut ds = vec![Declaration { property: "animation-timing-function".into(), value: "linear".into(), important: false }];
                for (name, keys) in &tracks {
                    let r = self.cascade.registered.get(name).cloned()?;
                    let j = keys.iter().rposition(|k| k.0 <= at).unwrap_or(0);
                    let value = match keys.get(j + 1) {
                        Some(next) if next.0 > keys[j].0 => {
                            let t = keys[j].2.at((at - keys[j].0) / (next.0 - keys[j].0));
                            crate::registered::interpolate(&r.syntax, &keys[j].1, &next.1, t)?
                        }
                        _ => keys[j].1.clone(),
                    };
                    ds.push(Declaration { property: name.clone(), value, important: false });
                }
                out.push((at, ds));
            }
        }
        Some(out)
    }

    /// Of a pseudo-element's declarations, those that read custom properties (what a registered one's animation moves,
    /// `keyframe_of`) and the important ones (`important_of`).
    #[allow(clippy::type_complexity)]
    pub(super) fn pseudo_dependents(&mut self, element: ElementId, which: &str) -> (std::rc::Rc<Vec<crate::css_parser::Declaration>>, Vec<std::rc::Rc<crate::css_parser::Declaration>>) {
        let own: Vec<_> = self
            .pseudo_of
            .get(&element)
            .into_iter()
            .flat_map(|all| all.iter())
            .filter(|p| p.0 == which && !p.1.declaration.property.starts_with("--"))
            .map(|p| p.1.declaration.clone())
            .collect();
        let important = own.iter().filter(|d| d.important).cloned().collect();
        let mut dependents = Vec::new();
        if !self.cascade.registered.is_empty() {
            let reading = own.into_iter().filter(|d| super::apply::has_substitution(&d.value)).collect();
            dependents = self.expand_shared(reading, &mut HashSet::new()).iter().map(|d| (**d).clone()).collect();
            // (Sampled at each rebuild with the page's values, as an element's.)
            self.uses_viewport = true;
        }
        (std::rc::Rc::new(dependents), self.expand_shared(important, &mut HashSet::new()))
    }

    /// The important declarations of an element, which win over its animations (CSS Cascade 5 §6.1; Chromium 152, probed;
    /// WPT css-animations `translation-animation-on-important-property`), its custom properties' left out.
    fn important_of(&mut self, element: ElementId) -> Vec<std::rc::Rc<crate::css_parser::Declaration>> {
        let inline = if self.dom[element].is_foreign() { None } else { self.dom[element].attr("style").map(str::to_string) };
        let (own, _) = self.cascade.cascade_shared(&self.dom, element, inline.as_deref());
        let important = own.iter().map(|d| &d.declaration).filter(|d| d.important && !d.property.starts_with("--")).cloned().collect();
        self.expand_shared(important, &mut HashSet::new())
    }

    /// A keyframe of an element's animation, a CSS one's or a script's: the element's values (`before`, its computed
    /// values) with the keyframe's declarations applied over them, then its own important ones over those
    /// (`important_of`), finished as the element is built; the fields and the lengths the keyframe's declarations name are
    /// added to `fields` and `lengths`.
    #[allow(clippy::too_many_arguments)]
    fn keyframe_of(
        &mut self,
        before: &Computed,
        parent: &Computed,
        is_root: bool,
        tag: &str,
        own_opacity: Option<f64>,
        offset: f64,
        declarations: &[&crate::css_parser::Declaration],
        easing: crate::motion::Easing,
        fields: &mut u32,
        lengths: &mut std::collections::BTreeSet<u8>,
        dependents: &[crate::css_parser::Declaration],
        important: &[std::rc::Rc<crate::css_parser::Declaration>],
    ) -> crate::motion::Keyframe {
        use crate::motion::{fields_of, Keyframe};
        let mut k = before.clone();
        let (mut ignored, mut unseen) = (HashSet::new(), HashSet::new());
        // Registered custom properties (CSS Properties and Values API 1 §6.2): their values in the keyframe, and the
        // element's declarations that read them applied again, so that what they move is interpolated.
        let mut moved: Vec<String> = Vec::new();
        let mut opacity = false;
        let mut own = crate::computed::CustomValues::new();
        for d in declarations.iter().filter(|d| d.property.starts_with("--")) {
            let Some(r) = self.cascade.registered.get(&d.property).cloned() else { continue };
            if !r.syntax.interpolates() {
                continue;
            }
            let told = self.in_scheme(&r.syntax, d.value.clone(), &k);
            let resolved = crate::values::resolve_math(&self.resolve_units(told.trim(), k.font_size, self.root_font_size, &k));
            if let Some(v) = r.syntax.compute(&resolved) {
                let taint = k.custom.value(&d.property).map(|v| v.taint).unwrap_or_default();
                own.insert(d.property.as_str().into(), Some(crate::computed::CustomValue { text: v.into(), taint }));
                moved.push(d.property.clone());
            }
        }
        if !moved.is_empty() {
            // (In the element's own layer where it has one: what it declares from them moves with them.)
            k.custom = if std::rc::Rc::ptr_eq(&k.custom, &parent.custom) { self.custom_layer(&k.custom, own) } else { self.custom_layer_with(&k.custom, own) };
            for d in dependents.iter().filter(|d| moved.iter().any(|m| d.value.contains(m.as_str()))) {
                opacity |= d.property == "opacity";
                *fields |= fields_of(&d.property);
                lengths.extend(crate::motion::lengths_of(&d.property).iter().copied());
                self.apply(&mut k, parent, d, &mut ignored, &mut unseen, is_root);
            }
        }
        for d in declarations.iter().filter(|d| !d.property.starts_with("--")) {
            *fields |= fields_of(&d.property);
            lengths.extend(crate::motion::lengths_of(&d.property).iter().copied());
            opacity |= d.property == "opacity";
            self.apply(&mut k, parent, d, &mut ignored, &mut unseen, is_root);
        }
        for d in important {
            self.apply(&mut k, parent, d, &mut ignored, &mut unseen, is_root);
        }
        let key_opacity = if opacity { k.opacity } else { own_opacity.unwrap_or(before.opacity) };
        // The colours as the element is compiled (at opacity 1 when its opacity animates), as a visible element's: faded
        // out below where the keyframe is not visible, unless the animation names visibility (its runner fades them out
        // where it draws the element not visible, as Blink keeps a visible element's colours until its visibility
        // changes).
        k.opacity = before.opacity;
        let visibility = crate::node::visibility_code(k.visible, k.collapsed);
        k.visible = true;
        let mut s = self.finish(&mut k, parent, is_root, tag, &mut ignored, true);
        self.finish_paint(&mut s, &k, &mut ignored, false);
        // Its transformation's functions, which the animation interpolates (as `finish` reads them).
        let transform_source =
            k.motion.as_deref().and_then(|m| super::transform::TransformSource::of_motion(m, super::finish::transform_inset(m, &s)));
        Keyframe {
            offset,
            rgba: s.rgba,
            border_rgba: s.border_rgba,
            text_rgba: fade(k.color, k.group_opacity()),
            transform: s.transform,
            opacity: key_opacity,
            easing,
            lengths: Some(crate::motion::lengths(&s)),
            font: Some({
                let strut = self.strut_of(&k);
                crate::motion::KeyframeFont { size: strut.font_size, line_height: strut.line_height, letter_spacing: strut.letter_spacing }
            }),
            transform_source: transform_source.map(Box::new),
            visibility,
            shadows: Some(shadows_of(&k).unwrap_or_default()),
        }
    }

    /// The values a script's effect on an element inherits: its parent's (the root's initial ones), at opacity 1 when
    /// the parent is faded as a whole; Err when the parent is not compiled.
    fn script_parent(&self, element: ElementId, is_root: bool) -> Result<Computed, String> {
        if is_root {
            return Ok(self.root_parent.clone());
        }
        let Some(p) = self.dom[element].parent.and_then(|p| self.computed.get(&p)) else {
            return Err("its parent is not compiled".into());
        };
        let mut parent = Computed::clone(p);
        let animates = parent.motion.as_ref().and_then(|m| m.animations.as_ref()).is_some_and(|l| self.animates_opacity(l));
        if parent.opacity < 1.0 || animates {
            parent.opacity = 1.0;
        }
        Ok(parent)
    }

    /// A script's keyframe effect on `element` (Web Animations 1 §5.3, Blink's `KeyframeEffect`), compiled as its CSS
    /// animations' keyframes are (`animations_of`: each keyframe the element's values with its declarations applied, one
    /// interpolation for both), with what differs for a script's (Blink's `KeyframeEffectModelBase`): a keyframe's easing
    /// is its own (linear by default, not `ease`), the effect has its own easing, iteration start and end delay, and each
    /// property has its own keyframes, those that give it and neutral ones at 0 and 1 where none does (the element's own
    /// value), properties written together (a transformation and `translate`, a font's size and line height, colours with
    /// visibility) sharing theirs. A property its runner cannot interpolate is applied discretely (`Discrete`); what Blink
    /// ignores in keyframes is ignored. Err when the element is not compiled.
    pub(crate) fn script_effect(
        &mut self,
        element: ElementId,
        keyframes: &[crate::motion::ScriptKeyframe],
        timing: &crate::motion::ScriptTiming,
    ) -> Result<crate::motion::ScriptEffect, String> {
        use crate::motion::{field, fields_of, lengths_of, Animation, Discrete, Easing, ScriptEffect};
        if element >= self.dom.nodes.len() || self.dom[element].is_text() {
            return Err("not an element".into());
        }
        let is_root = Some(element) == self.root_element;
        let parent = self.script_parent(element, is_root)?;
        // Its computed values as its build has them (computed again when a change kept them no longer, the cache left as
        // it was).
        let cached = self.computed.contains_key(&element);
        let had_pseudo = self.pseudo_of.contains_key(&element);
        let mut before = self.compute(element, &parent, &mut HashSet::new(), &mut HashSet::new());
        if !cached {
            self.computed.remove(&element);
        }
        if !had_pseudo {
            self.pseudo_of.remove(&element);
        }
        if before.display == "none" {
            return Err("it is not displayed".into());
        }
        // Faded as a whole (group opacity): compiled at opacity 1, its own opacity the keyframes' where they name none.
        let filter_opacity = before.filter.as_ref().map_or(1.0, |f| f.opacity);
        let own_opacity = before.opacity * filter_opacity;
        before.opacity = 1.0;
        if let Some(h) = self.visibility_held.get(&element) {
            (before.visible, before.collapsed) = h.base;
        }
        let tag = self.dom[element].tag.clone();
        let transformable = self.node_of.get(&element).is_none_or(|node| super::finish::transformable(&self.tree[node].style));
        let important = self.important_of(element);
        let mut effect = ScriptEffect::default();
        // Their declarations as the properties they are of here (a logical side's, `font`'s longhands).
        let keyframes: Vec<crate::motion::ScriptKeyframe> = keyframes
            .iter()
            .map(|k| {
                let named = |(p, v): &(String, String)| crate::css_parser::Declaration { property: p.clone(), value: v.clone(), important: false };
                let declarations = self.keyframe_declarations(&k.declarations.iter().map(named).collect::<Vec<_>>(), &before);
                crate::motion::ScriptKeyframe { offset: k.offset, easing: k.easing.clone(), declarations: declarations.into_iter().map(|d| (d.property, d.value)).collect() }
            })
            .collect();
        let keyframes = &keyframes[..];
        // The properties the keyframes name, in their order, and the fields each writes.
        let properties = keyframe_properties(keyframes);
        // Those its host does not move by itself, as a CSS animation's.
        let of = Animated { element, pseudo: None, tag: &tag };
        let keys: Vec<super::moments::Key> = keyframes
            .iter()
            .map(|k| {
                let named = |(p, v): &(String, String)| crate::css_parser::Declaration { property: p.clone(), value: v.clone(), important: false };
                (k.offset, k.easing.clone(), k.declarations.iter().map(named).collect())
            })
            .collect();
        let corners = self.uneven_radii(of, &before, &parent, is_root, &keys);
        let apart = self.colours_apart(&before, &parent, is_root, &keys) | self.colour_handed_down(&of, &keys);
        let sizes = self.keyword_sizes(of, &before, &parent, is_root, &keys);
        effect.discrete = self.moving_values(of, &before, &parent, is_root, &keys, &Easing::linear(), corners, apart, &sizes);
        let colours = field::RGBA | field::BORDER_RGBA | field::TEXT_RGBA | field::SHADOW;
        let writes = |p: &str| -> (u32, Vec<u8>) {
            let f = fields_of(p) & !field::LENGTH;
            let f = if f & field::VISIBILITY != 0 { f | colours } else { f };
            let f = f & !apart;
            (f, lengths_of(p).to_vec())
        };
        let mut groups: Vec<(Vec<String>, u32, Vec<u8>)> = Vec::new();
        for p in &properties {
            if crate::motion::ignored_in_keyframes(p) {
                effect.ignored.push(p.clone());
                continue;
            }
            if p.starts_with("--") {
                // Applied discretely: its keyframes, and neutral ones at 0 and 1 where it has none.
                let mut keys = discrete_keys(keyframes, p);
                // (One of a type, as in `registered_keys`.)
                if let Some(r) = self.cascade.registered.get(p).filter(|r| r.syntax.0.is_some()).cloned() {
                    let own = before.custom.get(p).map(str::to_string).or_else(|| r.initial.clone());
                    for key in &mut keys {
                        let value = key.2.take().filter(|v| !super::apply::has_substitution(v)).map(|v| self.in_scheme(&r.syntax, v, &before));
                        let value = value.map(|v| crate::values::resolve_math(&self.resolve_units(v.trim(), before.font_size, self.root_font_size, &before)));
                        key.2 = value.and_then(|v| r.syntax.compute(&v)).or_else(|| own.clone()).map(|v| format!("{}{}", crate::motion::REGISTERED, crate::registered::moving(&r.syntax, &v)));
                    }
                }
                effect.discrete.push(Discrete { property: p.clone(), keys, own: None });
                continue;
            }
            if fields_of(p) == field::NONE || corners && super::moments::is_corner(p) || sizes.contains(p) {
                continue;
            }
            let (f, l) = writes(p);
            if f == field::NONE && l.is_empty() {
                continue;
            }
            merge_group(&mut groups, (vec![p.clone()], f, l));
        }
        // Each group's keyframes, in the order its properties first appear.
        groups.sort_by_key(|g| g.0.iter().filter_map(|p| properties.iter().position(|q| q == p)).min());
        for (names, _, _) in groups {
            let mut fields = field::NONE;
            let mut lengths: std::collections::BTreeSet<u8> = std::collections::BTreeSet::new();
            let mut frames: Vec<crate::motion::Keyframe> = Vec::new();
            // What each keyframe gives.
            let mut keys: Vec<(f64, u64)> = Vec::new();
            for k in keyframes {
                let declarations = group_declarations(k, &names);
                if declarations.is_empty() {
                    continue;
                }
                let refs: Vec<&crate::css_parser::Declaration> = declarations.iter().collect();
                let (mut own, mut moved) = (field::NONE, std::collections::BTreeSet::new());
                let frame = self.keyframe_of(&before, &parent, is_root, &tag, Some(own_opacity), k.offset, &refs, k.easing.clone(), &mut own, &mut moved, &[], &important);
                keys.push((k.offset, crate::motion::given(own, moved.iter().copied())));
                fields |= own;
                lengths.extend(moved);
                frames.push(frame);
            }
            // The neutral keyframes: the element's own values (Blink's synthetic keyframes, eased linearly).
            if frames.first().is_none_or(|f| f.offset > 0.0) {
                let first = self.keyframe_of(&before, &parent, is_root, &tag, Some(own_opacity), 0.0, &[], Easing::linear(), &mut fields, &mut lengths, &[], &important);
                frames.insert(0, first);
                keys.insert(0, (0.0, 0));
            }
            if frames.last().is_none_or(|f| f.offset < 1.0) {
                let last = self.keyframe_of(&before, &parent, is_root, &tag, Some(own_opacity), 1.0, &[], Easing::linear(), &mut fields, &mut lengths, &[], &important);
                frames.push(last);
                keys.push((1.0, 0));
            }
            if !transformable {
                fields &= !field::TRANSFORM;
            }
            fields &= !apart;
            if fields == field::NONE {
                continue;
            }
            finish_frames(&mut frames, fields);
            effect.parts.push(Animation {
                name: String::new(),
                frames,
                duration: timing.duration,
                delay: timing.delay,
                iterations: timing.iterations,
                direction: timing.direction,
                fill: timing.fill,
                paused: false,
                fields,
                lengths: (!lengths.is_empty()).then(|| lengths.iter().copied().collect()),
                iteration_start: timing.iteration_start,
                end_delay: timing.end_delay,
                easing: timing.easing.clone(),
                discrete: Vec::new(),
                gaps: crate::motion::gaps_of(&keys),
                along: None,
            });
        }
        Ok(effect)
    }
}

/// A keyframe's easing (its animation-timing-function, else the animation's).
pub(super) fn keyframe_easing(declarations: &[crate::css_parser::Declaration], mut easing: crate::motion::Easing) -> crate::motion::Easing {
    for d in declarations.iter().filter(|d| d.property == "animation-timing-function") {
        easing = crate::motion::Easing::parse(&d.value).unwrap_or(easing);
    }
    easing
}

/// A script keyframe's declarations of the properties of one group.
fn group_declarations(k: &crate::motion::ScriptKeyframe, names: &[String]) -> Vec<crate::css_parser::Declaration> {
    k.declarations
        .iter()
        .filter(|d| names.contains(&d.0))
        .map(|(p, v)| crate::css_parser::Declaration { property: p.clone(), value: v.clone(), important: false })
        .collect()
}

/// The properties a script's keyframes name, each once, in the order they first appear.
fn keyframe_properties(keyframes: &[crate::motion::ScriptKeyframe]) -> Vec<String> {
    let mut properties: Vec<String> = Vec::new();
    for k in keyframes {
        for (p, _) in &k.declarations {
            if !properties.contains(p) {
                properties.push(p.clone());
            }
        }
    }
    properties
}

/// A property a script animates discretely: its keyframes' values (each keyframe's last one), and neutral keys at 0 and
/// 1 where it has none.
fn discrete_keys(keyframes: &[crate::motion::ScriptKeyframe], p: &str) -> Vec<(f64, crate::motion::Easing, Option<String>)> {
    use crate::motion::Easing;
    let mut keys: Vec<(f64, Easing, Option<String>)> = keyframes
        .iter()
        .filter_map(|k| k.declarations.iter().rev().find(|d| d.0 == p).map(|d| (k.offset, k.easing.clone(), Some(d.1.clone()))))
        .collect();
    if keys.first().is_none_or(|k| k.0 > 0.0) {
        keys.insert(0, (0.0, Easing::linear(), None));
    }
    if keys.last().is_none_or(|k| k.0 < 1.0) {
        keys.push((1.0, Easing::linear(), None));
    }
    keys
}

/// A property's group (its names, the fields and lengths it writes) added to the groups, merged with those whose fields
/// or lengths it shares (they leave the list, the merged group goes at its end).
fn merge_group(groups: &mut Vec<(Vec<String>, u32, Vec<u8>)>, mut merged: (Vec<String>, u32, Vec<u8>)) {
    groups.retain(|g| {
        if g.1 & merged.1 != 0 || g.2.iter().any(|x| merged.2.contains(x)) {
            merged.0.extend(g.0.iter().cloned());
            merged.1 |= g.1;
            merged.2.extend(g.2.iter().copied());
            false
        } else {
            true
        }
    });
    groups.push(merged);
}

/// A @keyframes rule's blocks by offset (from 0, to 1, percentages), those of one offset merged in their order, the
/// offsets in order; selectors outside 0% to 100% left out.
pub(super) fn keyframes_by_offset(rules: &[(String, Vec<crate::css_parser::Declaration>)]) -> Vec<(f64, Vec<crate::css_parser::Declaration>)> {
    let mut by_offset: Vec<(f64, Vec<crate::css_parser::Declaration>)> = Vec::new();
    for (selectors, declarations) in rules {
        for selector in selectors.split(',') {
            let s = selector.trim().to_lowercase();
            let offset = match s.as_str() {
                "from" => Some(0.0),
                "to" => Some(1.0),
                _ => s.strip_suffix('%').and_then(crate::number::parse_double).map(|p| p / 100.0),
            };
            let Some(o) = offset.filter(|o| (0.0..=1.0).contains(o)) else { continue };
            match by_offset.iter_mut().find(|e| e.0 == o) {
                Some(e) => e.1.extend(declarations.iter().cloned()),
                None => by_offset.push((o, declarations.clone())),
            }
        }
    }
    by_offset.sort_by(|a, b| a.0.total_cmp(&b.0));
    by_offset
}

/// An animation's keyframes as its runner reads them, given the fields it moves: a keyframe that is not visible, of an
/// animation that does not name visibility, with its colours faded out (as the element is drawn, which no runner
/// changes); the shadows and the transformation's functions only where it moves them.
fn finish_frames(frames: &mut [crate::motion::Keyframe], fields: u32) {
    use crate::motion::field;
    if fields & field::VISIBILITY == 0 {
        for f in frames.iter_mut().filter(|f| f.visibility != crate::node::VISIBLE) {
            (f.rgba, f.border_rgba, f.text_rgba) = (fade(f.rgba, 0.0), fade(f.border_rgba, 0.0), fade(f.text_rgba, 0.0));
            f.shadows = Some(Vec::new());
        }
    }
    if fields & field::SHADOW == 0 {
        for f in frames.iter_mut() {
            f.shadows = None;
        }
    }
    if fields & field::TRANSFORM == 0 {
        for f in frames.iter_mut() {
            f.transform_source = None;
        }
    }
}

/// A line height's unit as the core takes it: normal, a number (zero included: line-height: 0 is not normal), or a length
/// (document ABI 11's LF_UI_LINE_HEIGHT_LENGTH: the host sends it as a length, which the core rounds to 1/64 px as
/// Chromium; the C# host's 529e75d5).
pub(super) fn line_height_unit(kind: LineHeightKind) -> UiLineHeightUnit {
    match kind {
        LineHeightKind::Normal => UiLineHeightUnit::Normal,
        LineHeightKind::Length => UiLineHeightUnit::Length,
        LineHeightKind::Number => UiLineHeightUnit::Number,
    }
}

/// A text leaf's text-shadow as the view draws it (None for none): each shadow's offset, its standard deviation (half its
/// blur radius, as box-shadow's), its colour (the text's when it has none) faded as the text is; the transparent ones
/// left out (the C# host's TextShadowOf, bc2aa088).
fn text_shadow_of(c: &Computed) -> Option<crate::filter::NodeFilter> {
    let shadows = c.text_shadows.as_deref().filter(|s| !s.is_empty())?;
    let ops: Vec<crate::filter::FilterOp> = shadows
        .iter()
        .filter_map(|s| {
            let rgba = fade(s.rgba.unwrap_or(c.color), if c.visible { c.group_opacity() } else { 0.0 });
            (rgba & 0xFF != 0).then(|| crate::filter::FilterOp::text_shadow(s.x as f32, s.y as f32, (s.blur / 2.0) as f32, rgba))
        })
        .collect();
    (!ops.is_empty()).then(|| crate::filter::NodeFilter::new(ops))
}

/// Whether what a box of this display holds are items.
pub(super) fn is_container(display: UiDisplay) -> bool {
    matches!(display, UiDisplay::Flex | UiDisplay::InlineFlex | UiDisplay::Grid | UiDisplay::InlineGrid)
}

/// An anonymous box's style: the initial one, not positioned, so what is absolute in it refers to the box it is made for
/// (or one around it), as the core's own anonymous boxes (a badge in a `position: relative` button).
pub(super) fn anonymous_style() -> UiStyle {
    UiStyle { position: UiPosition::Static, inset: UiEdgeLengths::Auto, ..UiStyle::initial() }
}

/// A colour with an opacity applied to its alpha.
pub fn fade(rgba: u32, opacity: f64) -> u32 {
    super::paint::fade(rgba, opacity)
}

fn toggle_kind(ty: &str) -> Option<Control> {
    match ty {
        "checkbox" => Some(Control::Checkbox),
        "radio" => Some(Control::Radio),
        _ => None,
    }
}

/// Whether a text is drawn without the system's font smoothing: `-webkit-font-smoothing: antialiased` (and `none`, whose
/// glyphs Chromium does not antialias at all).
pub(crate) fn unsmoothed(c: &Computed) -> bool {
    c.text_other.contains_key("-webkit-font-smoothing")
}

/// What a `font-feature-settings` says of the common ligatures; None for nothing.
pub(crate) fn asked_ligatures(settings: &str) -> Option<bool> {
    if settings.is_empty() {
        return None;
    }
    crate::var_instance::font_features("", settings).get(b"liga").map(|&on| on != 0)
}

/// Whether a text's letters are never drawn joined in one glyph: `font-variant-ligatures: none` or `no-common-ligatures` (or
/// `font-variant`'s, kept beside its numeric words), or `font-feature-settings: "liga" 0`, which wins.
pub(crate) fn unligated(c: &Computed) -> bool {
    let told = |name: &str| c.text_other.get(name).map(String::as_str).unwrap_or("");
    if let Some(joined) = asked_ligatures(told("font-feature-settings")) {
        return !joined;
    }
    ["font-variant-ligatures", "font-variant-numeric"]
        .iter()
        .any(|name| told(name).split_ascii_whitespace().any(|w| w.eq_ignore_ascii_case("none") || w.eq_ignore_ascii_case("no-common-ligatures")))
}

/// A text's `overflow-wrap` (`word-wrap` is its alias, see `apply`) and `word-break` as the core's `text_flags` bits 0 to 3
/// (document ABI 41, `LF_UI_TEXT_FLAGS_*`): break-word 1 and anywhere 2; break-all 4, keep-all 8 and break-word 12; any
/// other value normal (0, reported by `check_text`). The C# `TextWrapOf`.
pub(crate) fn text_wrap_of(c: &Computed) -> UiTextFlags {
    let overflow = match c.text_other.get("overflow-wrap").map(String::as_str) {
        Some("break-word") => UiTextFlags::OverflowWrapBreakWord.0,
        Some("anywhere") => UiTextFlags::OverflowWrapAnywhere.0,
        _ => 0,
    };
    let word_break = match c.text_other.get("word-break").map(String::as_str) {
        Some("break-all") => UiTextFlags::WordBreakBreakAll.0,
        Some("keep-all") => UiTextFlags::WordBreakKeepAll.0,
        Some("break-word") => UiTextFlags::WordBreakBreakWord.0,
        _ => 0,
    };
    // text-wrap-style (CSS Text 4 §6.1); `stable` wraps as auto.
    let style = match c.text_other.get("text-wrap-style").map(String::as_str) {
        Some("balance") => UiTextFlags::WrapBalance.0,
        Some("pretty") => UiTextFlags::WrapPretty.0,
        _ => 0,
    };
    // line-break in bits 21 to 23 and tab-size in bits 24 to 31 (0 its initial 8 spaces).
    let autospace = u32::from(c.text_other.contains_key("text-autospace"));
    let line_break = match c.text_other.get("line-break").map(String::as_str) {
        // Chinese, Japanese and Korean texts have rules of their own (CSS Text 3 §5.3).
        Some("loose") => if cjk(c) { 5 } else { 1 },
        Some("normal") => if cjk(c) { 6 } else { 2 },
        Some("strict") => 3,
        Some("anywhere") => 4,
        _ => 0,
    };
    // text-orientation in bits 16 and 17 (document ABI 50): of vertical lines alone, but `sideways`.
    let orientation = match c.text_other.get("text-orientation").map(String::as_str) {
        Some("sideways" | "sideways-right") => 2,
        _ if !super::apply::vertical_text(c) => 0,
        Some("upright") => 1,
        _ => 3,
    };
    let fit = text_fit_of(c).map_or(0, |fit| fit.0.0);
    UiTextFlags(overflow | word_break | style | orientation << 16 | autospace << 7 | line_break << 21 | tab_size_of(c).unwrap_or(0) << 24 | fit)
}

/// The element's `text-fit` (CSS Text 5), None where it scales nothing: its text flags, with which of its spacings follow the
/// size of its text, and how far it goes in thousandths of it (0: no limit).
pub(crate) fn text_fit_of(c: &Computed) -> Option<(UiTextFlags, u32)> {
    let parts = crate::values::length_parts(c.text_other.get("text-fit")?);
    let mut flags = match *parts.first()? {
        "grow" => UiTextFlags::FitGrow.0,
        "shrink" => UiTextFlags::FitShrink.0,
        _ => return None,
    };
    let mut limit = 0;
    for part in &parts[1..] {
        match *part {
            "per-line" => flags |= UiTextFlags::FitPerLine.0,
            "per-line-all" => flags |= UiTextFlags::FitPerLineAll.0,
            "consistent" => {}
            share => {
                let percent = share.strip_suffix('%').and_then(|share| share.parse::<f64>().ok());
                let percent = percent.or_else(|| crate::values::pixels_and_percent(share).map(|(_, percent)| percent))?;
                // (0 % is a limit: the least there is.)
                limit = (percent * 10.0).round().clamp(1.0, 65535.0) as u32;
            }
        }
    }
    // (The room a font adds between its own letters follows its size.)
    if c.letter_spacing == 0.0 {
        flags |= UiTextFlags::LetterPercent.0;
    }
    if c.text_other.get("word-spacing").is_none_or(|spacing| spacing.ends_with('%')) {
        flags |= UiTextFlags::WordPercent.0;
    }
    Some((UiTextFlags(flags), limit))
}

/// Whether the element's text is in Chinese, Japanese or Korean, as its `lang` says.
fn cjk(c: &Computed) -> bool {
    let language = c.lang.as_deref().unwrap_or("");
    let primary = language.split(['-', '_']).next().unwrap_or("");
    ["zh", "ja", "ko"].iter().any(|known| primary.eq_ignore_ascii_case(known))
}

/// The element's `tab-size` as the core's `text_flags` bits 24 to 31, one more than its number of spaces: 0 for the initial 8.
/// All of them for the others, a fraction of a space or a length, which its text's leaf says (`tab_length_of`); None for a
/// value the core cannot take.
pub(crate) fn tab_size_of(c: &Computed) -> Option<u32> {
    let Some(value) = c.text_other.get("tab-size") else { return Some(0) };
    match value.parse::<f64>() {
        Ok(8.0) => Some(0),
        Ok(spaces) if spaces.fract() == 0.0 && (0.0..=126.0).contains(&spaces) => Some(spaces as u32 + 1),
        // (Without any room between them, a length is as good as a number.)
        Err(_) if crate::values::px(value) == Some(0.0) => Some(1),
        _ => tab_length_of(c).map(|_| 0xFF),
    }
}

/// A text's `tab-size` where the flags cannot say it: pixels, or a percentage of a space of its block's.
fn tab_length_of(c: &Computed) -> Option<UiLength> {
    let value = c.text_other.get("tab-size")?;
    let size = match value.parse::<f64>() {
        Ok(spaces) => UiLength::Percent(spaces * 100.0),
        Err(_) => UiLength::Points(crate::values::px(value)?),
    };
    (size.value.is_finite() && size.value > 0.0).then_some(size)
}

/// A length of an element's text in pixels, a percentage in it one of the element's font size (CSS Text 4 §8.1, CSS Text
/// Decoration 4 §2.4 and §2.6); None for a value the core cannot take.
pub(crate) fn font_length(value: &str, c: &Computed) -> Option<f64> {
    if let Some(px) = crate::values::px(value) {
        return Some(px);
    }
    let (px, share) = match value.strip_suffix('%').and_then(|share| share.parse::<f64>().ok()) {
        Some(share) => (0.0, share),
        None => crate::values::pixels_and_percent(value)?,
    };
    Some(px + share / 100.0 * c.font_size).filter(|length| length.is_finite())
}

/// The element's `word-spacing` in pixels (any sign; `normal` is 0, when no entry is recorded), or None for a value the
/// core cannot take. A percentage is inherited as one: of each element's own font size (Chromium 152, WPT css-text
/// `word-spacing-percent-001`).
pub(crate) fn word_spacing_of(c: &Computed) -> Option<f64> {
    match c.text_other.get("word-spacing") {
        None => Some(0.0),
        Some(value) => font_length(value, c),
    }
}

/// The element's `text-underline-offset` in pixels (any sign), None for auto (no entry recorded) or a value the host
/// cannot take (a keyword): an underline drawn that far under the baseline, as Edge draws it.
pub(crate) fn underline_offset_of(c: &Computed) -> Option<f64> {
    font_length(c.text_other.get("text-underline-offset")?, c)
}

/// The element's `text-decoration-thickness` in pixels, None for auto (no entry recorded), from-font
/// (`Compilation::decoration_thickness_in`) or a value the host cannot take: its lines drawn that thick, as Edge draws them
/// (Kassina's 6px links).
pub(crate) fn decoration_thickness_of(c: &Computed) -> Option<f64> {
    font_length(c.text_other.get("text-decoration-thickness")?, c).filter(|v| *v >= 0.0)
}

/// The element's `text-indent` (document ABI 38): points or a percentage of its width, any sign, `UiLength::Auto` for
/// none, or both added; None for a value the core cannot take (a bound of both, a keyword). The C# `TextIndentOf`.
pub(crate) fn text_indent_of(c: &Computed) -> Option<UiLength> {
    match c.text_other.get("text-indent") {
        None => Some(UiLength::Auto),
        Some(value) => {
            let (value, words) = indent_words(value)?;
            let mut length = crate::values::length(&value, false).or_else(|| {
                crate::values::pixels_and_percent(&value)?;
                crate::values::calc_length(&value)
            })?;
            // (An indent of nothing has no line to say.)
            if !matches!(length, UiLength::Auto | UiLength::Zero) {
                length.unit.0 |= words;
            }
            Some(length)
        }
    }
}

/// A `text-indent`'s length and its keywords, as the core has them in the length's unit (`INDENT_HANGING`, `INDENT_EACH_LINE`);
/// None for a word that is none, or one twice.
pub(crate) fn indent_words(value: &str) -> Option<(std::borrow::Cow<'_, str>, u32)> {
    if !value.contains("ing") && !value.contains("line") {
        return Some((value.into(), 0));
    }
    let (mut length, mut words) = (None, 0);
    for part in crate::values::words(value) {
        let bit = if part.eq_ignore_ascii_case("hanging") {
            1 << 8
        } else if part.eq_ignore_ascii_case("each-line") {
            1 << 9
        } else if length.replace(part).is_none() {
            continue;
        } else {
            return None;
        };
        if words & bit != 0 {
            return None;
        }
        words |= bit;
    }
    Some((length?.to_string().into(), words))
}

/// The families whose average character width Blink does not trust (`kFontFamiliesWithInvalidCharWidth`,
/// layout_text_control.cc): a field in one is `size` widths of its `0`, with no room for a wide character. Matched
/// against the first family a page lists, as written. All but the four `#` names measured in Brave on
/// macOS, where those 30 are installed (and 19 families not listed are trusted).
const INVALID_AVERAGE_WIDTH_FAMILIES: [&str; 34] = [
    "American Typewriter", "Arial Hebrew", "Chalkboard", "Cochin", "Corsiva Hebrew", "Courier", "Euphemia UCAS", "Geneva",
    "Gill Sans", "Hei", "Helvetica", "Hoefler Text", "InaiMathi", "Kai", "Lucida Grande", "Marker Felt", "Monaco",
    "Mshtakan", "New Peninim MT", "Osaka", "Raanana", "STHeiti", "Symbol", "Times", "Apple Braille", "Apple LiGothic",
    "Apple LiSung", "Apple Symbols", "AppleGothic", "AppleMyungjo", "#GungSeo", "#HeadLineA", "#PCMyungjo", "#PilGi",
];

/// The room a text area keeps for its scrollbar in its intrinsic width on macOS: 16, though overlay scrollbars take
/// none (Brave, Chromium 158: a 20-column text area of 8 px characters is 176 wide, its client width as much).
const MAC_TEXT_AREA_SCROLLBAR: f64 = 16.0;

/// Windows' own scrollbar and a thin one, which a text area keeps room for (`size_field`).
const WINDOWS_SCROLLBAR: f64 = 15.0;
const WINDOWS_THIN_SCROLLBAR: f64 = 10.0;

/// An element's border-shape as drawn (`clip_path::BorderShape`): its shape, stroked by its first side that has a style
/// (top, left, bottom, right: CSS Borders 4 §7.6's block-start, inline-start, block-end, inline-end in horizontal-tb,
/// left to right), in the colour the core would draw its border in. Its border radii are ignored (§7.5.1): set to 0.
impl Compilation {
    /// The rules in the gaps of a grid, a flex box or columns; None where the core draws them, plain ones between columns, or
    /// where there are none.
    pub(super) fn gap_rules_of(&mut self, element: ElementId, pseudo: Option<&str>, c: &Computed, node: &mut Node) -> Option<crate::gap_rules::GapRules> {
        let columns = node.multicol.as_deref().is_some_and(|m| m.column_count > 0 || m.column_width > 0.0 || m.column_height > 0.0);
        let tracks = matches!(node.style.display, UiDisplay::Grid | UiDisplay::InlineGrid | UiDisplay::Flex | UiDisplay::InlineFlex);
        if !columns && !tracks {
            return None;
        }
        let opacity = if c.visible { c.group_opacity() } else { 0.0 };
        let mut value = |name: &str| self.told(element, pseudo, name, false, c).or_else(|| name.ends_with("-color").then(|| crate::motion::css_color(c.color)));
        let mut rules = crate::gap_rules::GapRules::read(&mut value, f64::from(c.zoom), &|color| fade(color, opacity))?;
        if columns && !tracks {
            if rules.is_plain() {
                return None;
            }
            // (The core tells where they are, by plain ones the host does not draw.)
            rules.gap = Some(if c.column_gap_normal { c.font_size } else { points(node.style.column_gap) });
            let m = node.multicol.as_deref_mut()?;
            (m.rule_style, m.rule_width, m.rule_rgba) = (crate::ui::column_rule::of("solid")?, rules.widest().max(1.0), FILL_MARKER);
        } else if node.style.rgba & 0xFF == 0 {
            // (Drawn over its background: the host draws them at its fill command.)
            node.style.rgba = FILL_MARKER;
        }
        Some(rules)
    }
}

pub(crate) fn border_shape_of(c: &Computed, node: &mut Node) -> Option<Box<crate::clip_path::BorderShape>> {
    let mut shape = c.border_shape.as_deref()?.clone();
    let b = node.style.border;
    let width = [(c.styled_top, b.top), (c.styled_left, b.left), (c.styled_bottom, b.bottom), (c.styled_right, b.right)]
        .into_iter()
        .find(|s| s.0)
        .map_or(b.top, |s| s.1);
    node.style.radii = Default::default();
    node.style.radii_y = Default::default();
    node.radii_percent = Default::default();
    node.radii_y_percent = Default::default();
    node.radii_math = None;
    (shape.width, shape.rgba, shape.borders) = (width, node.style.border_rgba, [b.top, b.right, b.bottom, b.left]);
    Some(Box::new(shape))
}

/// A sleeping element's box (`structure::ASLEEP`): its border box `height` tall whatever it holds, no ratio.
fn asleep_box(style: &mut UiStyle, height: f64) {
    let h = crate::ui::UiLength { unit: crate::ui::UiLengthUnit::Points, reserved: 0, value: height.max(0.0) };
    style.box_sizing = crate::ui::UiBoxSizing::BorderBox;
    (style.height, style.min_height, style.max_height) = (h, h, h);
    style.aspect_ratio = 0.0;
}

/// An element's corner-shape (CSS Borders 4 §6) where a corner is rounded and not round: drawn as a border-shape of two
/// shapes, its border box's corners and what is inside its border, its border filled between them. None where every
/// rounded corner is round: the core draws those.
pub(crate) fn corner_shape_of(c: &Computed, node: &mut Node) -> Option<Box<crate::clip_path::BorderShape>> {
    use crate::clip_path::{corner_shape_path as corners, shape_box, BorderShape, ClipLength};
    let (r, ry, p, py) = (node.style.radii, node.style.radii_y, crate::node::corners_of(&node.radii_percent), crate::node::corners_of(&node.radii_y_percent));
    let get = |u: &crate::ui::UiCorners| [u.top_left, u.top_right, u.bottom_right, u.bottom_left];
    let (r, ry, p, py) = (get(&r), get(&ry), get(&p), get(&py));
    let rounded = |i: usize| r[i] > 0.0 || p[i] > 0.0;
    if !(0..4).any(|i| rounded(i) && c.corner_shape[i] != 1.0) {
        return None;
    }
    let rx: [ClipLength; 4] = std::array::from_fn(|i| ClipLength::new(r[i], p[i]));
    let rv: [ClipLength; 4] = std::array::from_fn(|i| ClipLength::new(if ry[i] == 0.0 && py[i] == p[i] { r[i] } else { ry[i] }, py[i]));
    let b = node.style.border;
    // Each corner's horizontal side and vertical side: top-left's left and top, clockwise.
    let (across, down) = ([b.left, b.right, b.right, b.left], [b.top, b.top, b.bottom, b.bottom]);
    let inner = crate::clip_path::corner_shape_inside(rx, rv, c.corner_shape, across, down);
    let shape = BorderShape {
        shape: corners(rx, rv, c.corner_shape),
        inner: Some(inner),
        boxes: [shape_box::CORNERS, shape_box::BORDER],
        ..Default::default()
    };
    let mut c2 = c.clone();
    c2.border_shape = Some(std::rc::Rc::new(shape));
    border_shape_of(&c2, node)
}
