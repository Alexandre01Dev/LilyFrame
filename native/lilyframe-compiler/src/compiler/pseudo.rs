//! `::before` and `::after`, and CSS counters (the C# `HtmlCssCompiler.PseudoElements.cs`).

use crate::casing::InvariantCase;
use super::build::FILL_MARKER;
use super::compute::expand;
use super::states::FirstLine;
use super::{lower_invariant, noted_place, Compilation};
use crate::computed::{Computed, LineHeightKind};
use crate::css_parser::Declaration;
use crate::html::ElementId;
use crate::node::{Control, Node, NodeId, TableParts, shared_name};
use crate::ui::*;
use crate::values::{collapse, collapse_in_line, is_collapsible, text_of};
use std::collections::HashSet;
use std::rc::Rc;

/// A counter (CSS Lists 3 §4): its name, its value, and the element whose end ends its scope.
#[derive(Clone, Debug, PartialEq)]
pub struct Counter {
    pub name: String,
    pub scope_end: ElementId,
    /// The element that made it, `NO_ELEMENT` for a pseudo-element.
    pub maker: ElementId,
    pub value: i32,
    /// What a list item steps it by (a reversed list's list-item counter: -1).
    pub step: i32,
}

/// A list item's marker, built but not placed (`Compilation::place_marker`).
pub(crate) struct Marker {
    /// None: an outside one of no text (`::marker { content: "" }`), which only holds a line in an item without content.
    pub(crate) node: Option<NodeId>,
    /// Whether it ends with a space, with which those after it collapse.
    spaced: bool,
    /// The height of its line.
    line: f64,
    /// Its picture is higher than its font's letters: its line is as high as that.
    tall: bool,
    /// Its values.
    values: Computed,
}

/// A counter's maker when it is a pseudo-element (`Counter::maker`).
const NO_ELEMENT: ElementId = ElementId::MAX;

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
        let keep = was.iter().zip(counters).take_while(|(a, b)| a.name == b.name && a.scope_end == b.scope_end && a.maker == b.maker && a.step == b.step).count();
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
        // the page, and most have none. The last a browser keeps.)
        let content = all.iter().rev().find(|p| p.0 == which && p.1.declaration.property == "content" && content_valid(&p.1.declaration.value))?;
        let mut value = content.1.declaration.value.trim().to_string();
        if makes_no_box(&value) {
            return None;
        }
        let mut declarations: Vec<Rc<Declaration>> = all.iter().filter(|p| p.0 == which).map(|p| p.1.declaration.clone()).collect();
        // What its animations give it at this moment (`animate_declarations`), as an element's.
        if let Some(animated) = super::moments::moved(element, Some(which)).and_then(|key| self.animated.get(&key)) {
            let at = declarations.iter().position(|d| d.important).unwrap_or(declarations.len());
            declarations.splice(at..at, animated.iter().cloned().map(Rc::new));
        }
        let of = super::moments::moved(element, Some(which));
        declarations.extend(of.and_then(|key| self.moving_over.get(&key)).into_iter().flatten().cloned().map(Rc::new));
        let movable = of.filter(|_| self.options.states).and_then(|(_, which)| all.movable(usize::from(which) - 1, self.page_moves()));
        (self.current_element, self.of_pseudo) = (Some(element), true);
        let mut sink = HashSet::new();
        let mut not_drawn = HashSet::new();
        let mut p = Computed::inherit(c);
        let expanded = self.expand_shared(declarations.to_vec(), &mut sink);
        // Its lengths in viewport units are its element's (a resize restyles it: h5up-forty's `width: calc(100vw + 3em)`
        // kept the width it had at the last width a media condition flipped at). The C# Generated.
        let before = std::mem::replace(&mut self.uses_viewport, false);
        self.apply_declarations(&mut p, c, &expanded, &mut sink, &mut not_drawn, false);
        if self.uses_viewport && self.options.states {
            self.viewport_elements.insert(element);
        }
        self.uses_viewport |= before;
        value = self.shown_content(value, &p)?;
        self.follow_scheme(element, &p);
        if p.display == "none" {
            return None;
        }
        if let Some(of) = of.filter(|_| self.options.states) {
            self.values_changed(of, movable, true, &p, c);
        }
        // Its counters: ::before's now, ::after's once the element's children are done.
        let counted = [&b"counter"[..], b"-quote"].iter().any(|w| value.as_bytes().windows(w.len()).any(|v| v.eq_ignore_ascii_case(w)));
        let late = which == "after";
        if !late {
            self.apply_counters(element, None, &p);
        }
        let mut images = ContentPictures::new();
        let text = if late && counted { Some(String::new()) } else { self.content(element, &p, &value, &mut sink, Some(&mut images)) };
        // A table with no content (a clearfix's " "): a box of its own formatting context, shrunk to nothing.
        // (Not one whose text is only known later: a counter or a quote, after the element's children.)
        let empty_table = !(late && counted) && displays_table(&declarations) && collapse(text.as_deref().unwrap_or("")).is_empty() && images.is_empty();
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
        self.add_generated_content(node, &text.unwrap_or_default(), &images, which, &p, &mut sink);
        if !late {
            self.generated_marker(node, element, which, &p, &mut sink);
        }
        if late {
            self.pending_after = Some((node, p.clone(), if counted { Some(value.clone()) } else { None }));
        }
        own.extend(sink.iter().map(|reason| format!("{reason} (::{which})")));
        paint.extend(not_drawn);
        Some(node)
    }

    /// The `content` a generated box shows: its var()s the box's own custom properties', known once it is styled (Tailwind's
    /// `before:` utilities declare `--tw-content: ""; content: var(--tw-content)` in one rule, and no box was made of them:
    /// an empty line of code, which such an inline-block holds open, was lost on nodejs.org), one image of each
    /// image-set(). None: it makes no box.
    pub(super) fn shown_content(&mut self, mut value: String, p: &Computed) -> Option<String> {
        if super::apply::has_substitution(&value) {
            value = self.substitute(&value, &p.custom, 0).unwrap_or_else(|| "none".into()).trim().to_string();
            if !content_valid(&value) {
                return None;
            }
        }
        if makes_no_box(&value) {
            return None;
        }
        Some(if has_image_set(&value) { self.pick_image_sets(&value) } else { value })
    }

    /// The marker of the box `node` that `::before` or `::after` makes, a list item (`::before::marker`'s rules), once its
    /// counters and its content are done.
    pub(super) fn generated_marker(&mut self, node: NodeId, element: ElementId, which: &str, p: &Computed, sink: &mut HashSet<String>) {
        if !p.is_list_item() {
            return;
        }
        let number = self.count_list_item(element, None, p);
        let of = if which == "before" { "before::marker" } else { "after::marker" };
        if !p.list_markers && !self.gives_marker_content(element, of) {
            return;
        }
        if let Some(marker) = self.marker(element, of, p, number, sink) {
            let mut children = std::mem::take(&mut self.tree[node].children);
            for &child in &children {
                self.tree[child].parent = None;
            }
            self.place_marker(&marker, node, &mut children, p.marker_inside());
            self.tree.add(node, &children);
        }
    }

    /// The box under an element of the top layer (`::backdrop`, CSS Positioned Layout 4 §5.2), out of the flow as it is.
    pub(crate) fn backdrop_box(&mut self, element: ElementId, c: &Computed, paint: &mut HashSet<String>) -> Option<NodeId> {
        let declarations: Vec<Rc<Declaration>> =
            self.pseudo_of.get(&element)?.iter().filter(|p| p.0 == "backdrop").map(|p| p.1.declaration.clone()).collect();
        (self.current_element, self.of_pseudo) = (Some(element), true);
        let (mut sink, mut not_drawn) = (HashSet::new(), HashSet::new());
        let mut p = Computed::inherit(c);
        let expanded = self.expand_shared(declarations, &mut sink);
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

    /// The box of what a `<details>` holds (`::details-content`): a block, empty and closed upon itself when it is not `open`.
    pub(super) fn details_box(&mut self, element: ElementId, c: &Computed, open: bool) -> Option<NodeId> {
        let declarations: Vec<Rc<Declaration>> = self.pseudo_of.get(&element)?.iter().filter(|p| p.0 == "details-content").map(|p| p.1.declaration.clone()).collect();
        (self.current_element, self.of_pseudo) = (Some(element), true);
        let (mut sink, mut not_drawn) = (HashSet::new(), HashSet::new());
        let mut p = Computed::inherit(c);
        p.display = if open { "block" } else { "flow-root" }.into();
        let expanded = self.expand_shared(declarations, &mut sink);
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
        let node = self.pseudo_box("details-content", &mut p, c, &mut sink, &mut not_drawn);
        Some(self.tree.add_node(node))
    }

    /// The node of a pseudo-element's box, of the values `p` over its element's `c`.
    pub(super) fn pseudo_box(&mut self, which: &str, p: &mut Computed, c: &Computed, sink: &mut HashSet<String>, not_drawn: &mut HashSet<String>) -> Node {
        // Its opacity, and a filter's opacity(), as an element's (build.rs): one picture faded as a whole on its node, its
        // colours compiled at opacity 1; each of them was faded apart, its text over its background showing through.
        let (group_opacity, animated_opacity) = self.group_opacity(p);
        // Its animations' keyframes are computed from its values before `finish`, as an element's.
        let before_finish = p.motion.as_ref().is_some_and(|m| m.animations.is_some()).then(|| p.clone());
        // An opacity below 1 (its own or a filter's opacity()): a stacking context (document ABI 45). Read before the
        // group opacity took it off p.opacity, as build.rs does with group_opacity.is_some().
        let below_one = group_opacity.is_some();
        let best_effort = self.options.best_effort;
        let name = format!("::{which}");
        let mut style = self.finish(p, c, false, &name, sink, best_effort);
        // Its animations and its transitions (CSS Animations 1 §3: the properties apply to all elements, ::before and
        // ::after). None ran: a loading wheel made of turning ::after halves (YouTube's) stood still, half drawn.
        let mut animations = match (&before_finish, self.current_element) {
            (Some(before), Some(element)) => {
                let of = super::build::Animated { element, pseudo: Some(which), tag: &name };
                self.animations_of(of, before, c, false, animated_opacity, not_drawn)
            }
            _ => None,
        };
        if !super::finish::transformable(&style) {
            style.transform = UiTransform::default();
            for animation in animations.iter_mut().flatten() {
                animation.fields &= !crate::motion::field::TRANSFORM;
            }
        }
        style.line_height_unit = super::build::line_height_unit(p.line_height_kind);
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
        node.name = Some(shared_name(&name));
        node.motion = super::build::node_motion(p, animations, animated_opacity, !self.wide_page);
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
        node.radii_math = p.radii_math.clone();
        node.z_index = p.z_index;
        // Fixed in the window, as an element's: without it the host scrolled a `body::before { position: fixed }` band
        // (a status bar's backdrop under a safe-area inset) away with the page instead of keeping it at the top.
        node.fixed = p.is_fixed;
        self.own_line(&mut node, p);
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
        node.shape = super::finish::shape_of(p, self.options.image_rows.as_ref(), false);
        // Its group opacity and its filter, as an element's (the audit's diagnosis of VsCompiled's edges).
        node.group_opacity = group_opacity;
        // What it is to depth, as an element's (a card's sides made of its ::before and ::after).
        node.transform_source = super::build::transform_source_of(p, &node.style).filter(|t| !t.is_flat());
        node.depth = super::finish::depth_of(p, &node.style, below_one);
        node.filter = super::build::filter_of(p);
        // Its backdrop-filter and background-clip, as an element's (FrogLight's clip_backdrop_blend read them on
        // elements only: a pseudo-element's were dropped).
        node.backdrop = super::build::backdrop_of(p);
        node.background_clip = super::build::background_clip_of(p);
        node
    }

    /// A generated box's content: its `text` with its `images` where they are in it, each a box of its size on the baseline
    /// (Chromium's anonymous image; the C# host's 72060ac9). Those images are in its lines, never items of a flex or a grid
    /// box's: there, with the text beside them, they are one item, a block of lines (Chromium 152, probed: a 32 px icon in
    /// `::before { display: flex; content: url(…) }` makes it 37 high in Arial 16/20, as it makes a line).
    pub(super) fn add_generated_content(&mut self, node: NodeId, text: &str, images: &[(usize, ContentPicture)], which: &str, p: &Computed, sink: &mut HashSet<String>) {
        let of = node;
        let node = if !images.is_empty() && super::build::is_container(self.tree[of].style.display) { self.generated_lines(of, p) } else { of };
        let mut from = 0;
        for (at, source) in images {
            self.add_generated_text(node, &text[from..*at], p, sink);
            from = *at;
            if shows_content(&self.tree[node]) {
                // (A file not found, or of a kind not read.)
                if self.picture_size(source, p).is_none() {
                    sink.insert("generated content: url(…)".to_string());
                }
                let child = self.generated_picture(source, which, p);
                self.tree.add(node, &[child]);
            }
        }
        self.add_generated_text(node, &text[from..], p, sink);
        self.generated_table_content(node);
    }

    /// An anonymous block in the generated box `of`, for lines of its font.
    fn generated_lines(&mut self, of: NodeId, p: &Computed) -> NodeId {
        let style = &self.tree[of].style;
        let mut lines = Node::new(UiStyle {
            display: UiDisplay::Block,
            text_align: style.text_align,
            text_direction: style.text_direction,
            writing_mode: style.writing_mode,
            ..UiStyle::initial()
        });
        self.own_line(&mut lines, p);
        lines.selectable = false;
        let lines = self.tree.add_node(lines);
        self.tree.add(of, &[lines]);
        lines
    }

    /// The size of a picture of a `content` in a box of these values, None for a file not found. (An image that gives none is
    /// as wide as its container lets it, and as high as its ratio says: a view box alone; a gradient has none.)
    fn picture_size(&mut self, picture: &ContentPicture, p: &Computed) -> Option<PictureSize> {
        match picture {
            ContentPicture::Url(source) => {
                let natural = self.natural_of(source, self.density_of(source), p)?;
                let zoom = p.zoom as f64;
                Some(if natural.stretched > 0.0 { PictureSize::Across(natural.stretched) } else { PictureSize::Of(natural.width * zoom, natural.height * zoom) })
            }
            ContentPicture::Gradient => Some(PictureSize::Across(0.0)),
            ContentPicture::Disclosure(_) => Some(PictureSize::Of(disclosure_side(p), disclosure_side(p))),
        }
    }

    /// A generated box's picture: a box of its size on the baseline (Chromium's anonymous image; the C# host's 72060ac9),
    /// faded as the box is; an url() of no size where its file does not load. A counter's symbol is a part of the text to
    /// its line, whose height it does not change.
    fn generated_picture(&mut self, source: &ContentPicture, which: &str, p: &Computed) -> NodeId {
        let size = self.picture_size(source, p).unwrap_or(PictureSize::Of(0.0, 0.0));
        let (width, height) = size.sides();
        let address = match source {
            ContentPicture::Url(source) => {
                let address = self.options.resolve_image.as_ref().and_then(|r| r(source)).unwrap_or_default();
                self.drawn_from(address, p)
            }
            // (Of no height: nothing of it shows.)
            ContentPicture::Gradient => String::new(),
            ContentPicture::Disclosure(open) => disclosure_picture(*open, p),
        };
        let mut picture = UiStyle {
            display: UiDisplay::InlineBlock,
            width: UiLength::Points(width),
            height: UiLength::Points(height),
            rgba: FILL_MARKER,
            ..UiStyle::initial()
        };
        if let PictureSize::Across(ratio) = size {
            // (`svg_natural`.)
            picture.width = UiLength::Stretch;
            if ratio > 0.0 {
                (picture.height, picture.aspect_ratio) = (UiLength::Auto, -ratio);
            }
        }
        let symbol = matches!(source, ContentPicture::Disclosure(_));
        if symbol {
            // (Its margins leave it no height, at the middle of the font's line: in the line box however low that is. The
            // baseline of a vertical line is in its middle already.)
            let central = matches!(super::finish::writing_mode_of(&p.writing_mode), UiWritingMode::VerticalRl | UiWritingMode::VerticalLr);
            let face = self.face_of(p);
            let ascent = self.options.font_ascent.as_ref().and_then(|f| f(&face, p.font_size)).unwrap_or(p.font_size * 0.9);
            let content = self.options.font_metrics.as_ref().and_then(|m| m(&face, p.font_size)).map_or(p.font_size * 1.15, |f| f.1);
            let raised = if central { height / 2.0 } else { ascent - content / 2.0 };
            picture.margin = UiEdgeLengths::new(UiLength::Points(0.0), UiLength::Points(raised - height), UiLength::Points(0.0), UiLength::Points(-raised));
            if !central {
                picture.set_vertical_align(UiVerticalAlign::Length, raised);
            }
        }
        let mut image = crate::node::Image::new(&address);
        image.is_background = true;
        image.size = "100% 100%".into();
        image.repeat = "no-repeat".into();
        image.alpha = if p.visible { p.group_opacity() } else { 0.0 };
        let mut child = Node::new(picture);
        child.name = Some(shared_name(&format!("::{which} image")));
        child.selectable = false;
        child.background = Some(Box::new(image));
        child.natural = matches!(size, PictureSize::Across(_)).then(|| Box::new((0.0, 0.0)));
        let child = self.tree.add_node(child);
        if symbol {
            self.turn_marker(child, p, true);
        }
        child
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
            // (Spaces alone are a space of the line an inline box is in, as an inline element's.)
            if collapsed.is_empty() && (text.is_empty() || self.tree[node].style.display != UiDisplay::Inline) {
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
        super::build::anonymous_table_boxes(&mut self.tree, node, &mut children);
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
    /// it there made. The elements after it go on with it, unless their parent has one of that name, its own or one it
    /// goes on with: theirs is then that one, and the new one ends with its element (CSS Lists 3 §4.4.1, as Chromium 152:
    /// an `ol` straight in an `ol` does not renumber the items after it).
    fn reset_counter(&mut self, name: String, scope_end: ElementId, own: Option<ElementId>, value: i32, step: i32) {
        let from = self.contained_from();
        // (One that ends with the parent itself is the parent's.)
        if let Some(at) = self.counters[from..].iter().rposition(|k| k.name == name)
            && self.counters[from + at].scope_end == scope_end
            && self.counters[from + at].maker != scope_end
        {
            self.counters.remove(from + at);
        }
        let around = self.counters[from..].iter().any(|k| k.name == name);
        let maker = own.unwrap_or(NO_ELEMENT);
        self.counters.push(Counter { name, scope_end: if around { maker } else { scope_end }, maker, value, step });
    }

    /// An element's (`own`; None: a pseudo-element's) counter-reset, then counter-increment, then counter-set.
    pub(crate) fn apply_counters(&mut self, scope_end: ElementId, own: Option<ElementId>, c: &Computed) {
        if own.is_none() {
            // (Those that ended with the pseudo-element before it.)
            self.counters.retain(|k| k.scope_end != NO_ELEMENT);
        }
        for (name, value) in counter_pairs(c.counter_reset.as_deref(), 0) {
            self.reset_counter(name, scope_end, own, value, 1);
        }
        for (name, value) in counter_pairs(c.counter_increment.as_deref(), 1) {
            let at = self.innermost(&name, scope_end, own);
            self.counters[at].value = self.counters[at].value.wrapping_add(value);
        }
        for (name, value) in counter_pairs(c.counter_set.as_deref(), 0) {
            let at = self.innermost(&name, scope_end, own);
            self.counters[at].value = value;
        }
    }

    /// Where the counters made inside the nearest element of style containment around start: an element in it counts with
    /// those only (CSS Containment 2 §3.4), the ones around it still read by `counter()` and `counters()`.
    fn contained_from(&self) -> usize {
        self.counters.iter().rposition(|k| k.name == CONTAINED).map_or(0, |at| at + 1)
    }

    /// From here to the end of `element`, of `contain: style`, its counters are its own.
    pub(super) fn contain_counters(&mut self, element: ElementId) {
        self.counters.push(Counter { name: CONTAINED.into(), scope_end: element, maker: element, value: 0, step: 0 });
    }

    /// The counter `name` an element counts with, made by `own` (None: by its pseudo-element) where there is none.
    fn innermost(&mut self, name: &str, scope_end: ElementId, own: Option<ElementId>) -> usize {
        let from = self.contained_from();
        if let Some(at) = self.counters[from..].iter().rposition(|k| k.name == name) {
            return from + at;
        }
        self.counters.push(Counter { name: name.to_string(), scope_end, maker: own.unwrap_or(NO_ELEMENT), value: 0, step: 1 });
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
        if !c.is_list_item() {
            return None;
        }
        let parent = self.dom[element].parent;
        self.count_list_item(parent.unwrap_or(element), Some(element), c);
        let at = self.innermost("list-item", parent.unwrap_or(element), Some(element));
        if parent.is_some_and(|p| self.dom[p].tag == "ol")
            && !names(c.counter_set.as_deref(), "list-item")
            && let Some(set) = self.dom[element].attr("value").and_then(|v| signed(v.trim()))
        {
            self.counters[at].value = set;
        }
        Some(self.counters[at].value)
    }

    /// A list item's step of its counter, unless its own counter-increment names it, then its counter-set (CSS Lists 3 §4.6: it
    /// comes after every increment); its number then.
    fn count_list_item(&mut self, scope_end: ElementId, own: Option<ElementId>, c: &Computed) -> i32 {
        let at = self.innermost("list-item", scope_end, own);
        if !names(c.counter_increment.as_deref(), "list-item") {
            self.counters[at].value = self.counters[at].value.wrapping_add(self.counters[at].step);
        }
        if let Some((_, set)) = counter_pairs(c.counter_set.as_deref(), 0).into_iter().rfind(|(name, _)| name == "list-item") {
            self.counters[at].value = set;
        }
        self.counters[at].value
    }

    /// A list item's marker (CSS Lists 3 §3, as Chromium lays out `::marker`), in the item's font and colour (its `::marker`
    /// rules over them): its number's text in its counter style with ". " after it, a string type or a `::marker` content
    /// as it is, or a disc, a circle or a square drawn as Chromium draws them (a shape as wide as two thirds of the font's
    /// ascent, plus one, halved; three halves of the rest of the ascent under the line's top). Outside, an inline-block of
    /// no advance: a symbol starts two thirds of the ascent and 7 pixels before the item's content edge, a text ends at it;
    /// inside, the first box of the item's line (a symbol then takes its width, a pixel and the font size). None when it
    /// has none (list-style-type: none, a type not known here: reported). The C# `Marker`. A summary's triangle:
    /// `disclosure_marker`. `which`: the pseudo-element whose rules it takes, the element's marker or its generated box's.
    pub(crate) fn marker(&mut self, element: ElementId, which: &str, c: &Computed, number: i32, sink: &mut HashSet<String>) -> Option<Marker> {
        let mut p = Computed::inherit(c);
        // (Blink's html.css, ::marker.)
        p.unicode_bidi = UiTextFlags::UnicodeBidiIsolate;
        for name in ["text-transform", "text-indent"] {
            if p.text_other.contains_key(name) {
                Rc::make_mut(&mut p.text_other).remove(name);
            }
        }
        let (content, tabular) = self.marker_rules(element, which, c, &mut p, sink)?;
        let ty = c.list_style_type.clone();
        if !p.visible || content.is_none() && ty == "none" && c.list_style_image.is_none() {
            return None;
        }
        // Chromium's ::marker: white-space: pre outside (Blink's StyleAdjuster), not selected with the text.
        let rtl = c.direction == "rtl";
        let inside = c.marker_inside();
        if !inside {
            p.white_space = "pre".into();
        }
        p.selectable = false;
        p.text_align = "start".into();
        let face = self.face_of(&p);
        let size = p.font_size;
        let line = self.line_height_of(&face, &p);
        let ascent = |this: &Self| this.options.font_ascent.as_ref().and_then(|f| f(&face, size)).unwrap_or(size * 0.9);
        let boxed = |this: &mut Self, node: NodeId, spaced: bool| {
            if spaced {
                this.tree[node].style.contain |= UiContain::Spaced;
            }
            this.marker_line(node, c, &p, inside)
        };
        // A gradient has no size of its own: half the font's ascent (Blink's `LayoutListMarkerImage::DefaultSize`).
        if content.is_none()
            && let Some(address) = c.list_style_image.clone().filter(|address| crate::gradient::is_gradient(address))
        {
            let side = ascent(self) / 2.0;
            let node = self.image_marker(&address, (side, side), 7.0, inside, rtl, p.group_opacity());
            self.turn_marker(node, &p, true);
            let node = boxed(self, node, !inside);
            return Some(Marker { node: Some(node), spaced: !inside, line, tall: false, values: p });
        }
        // An image (list-style-image, 1cd87641), at its natural size on the baseline, 7 px before the content edge outside,
        // 7 px before the text inside (Edge 158); its type's marker while its size is not known.
        if content.is_none()
            && let Some(source) = c.list_style_image.as_deref()
            && let Some(address) = self.options.resolve_image.as_ref().and_then(|f| f(source))
            && let Some((w, h)) = self.options.image_size.as_ref().and_then(|f| f(source)).filter(|&(w, h)| w > 0.0 && h > 0.0)
        {
            let node = self.image_marker(&address, (w, h), 7.0, inside, rtl, p.group_opacity());
            self.turn_marker(node, &p, true);
            let node = boxed(self, node, !inside);
            let tall = h > ascent(self);
            return Some(Marker { node: Some(node), spaced: !inside, line, tall, values: p });
        }
        if content.is_none()
            && let Some(open) = self.disclosure(&ty)
        {
            let node = self.disclosure_marker(open, &p, inside, rtl);
            self.turn_marker(node, &p, true);
            let node = boxed(self, node, true);
            return Some(Marker { node: Some(node), spaced: true, line, tall: false, values: p });
        }
        if content.is_none() && matches!(ty.as_str(), "disc" | "circle" | "square") {
            let scale = lilyframe_truetype::screen_scale();
            let ascent = (ascent(self) * scale).round() as i32;
            let color = super::build::fade(p.color, p.group_opacity());
            let room = inside.then(|| (size * scale * 64.0).floor() / 64.0);
            let node = self.shape_marker(&ty, ascent, room, rtl, color);
            self.turn_marker(node, &p, false);
            let node = boxed(self, node, true);
            return Some(Marker { node: Some(node), spaced: true, line, tall: false, values: p });
        }
        let (content, images) = content.unzip();
        let images = images.unwrap_or_default();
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
        if text.is_empty() && images.is_empty() && !inside {
            return Some(Marker { node: None, spaced: true, line, tall: false, values: p });
        }
        // Its figures of one width (Blink's html.css), unless its rules say.
        let face = if tabular && text.bytes().any(|b| b.is_ascii_digit()) {
            Rc::make_mut(&mut p.text_other).insert("font-variant-numeric".into(), "tabular-nums".into());
            self.face_of(&p)
        } else {
            face
        };
        // (Inside a right-to-left item, a box of its own on the line: the core orders a line's isolates by their levels
        // alone, which would take the marker into the left-to-right text after it.)
        let flows = inside && !rtl;
        let node = if flows { self.inside_marker(&text, &images, &p, sink) } else { self.text_marker(&text, &images, &p, &face, inside, rtl) };
        if !flows {
            self.turn_marker(node, &p, false);
            self.tree[node].style.contain |= UiContain::Spaced;
        }
        Some(Marker { node: Some(node), spaced: !flows, line, tall: !images.is_empty(), values: p })
    }

    /// A marker's box, made for upright lines, on the turned ones of a vertical writing mode: its sizes across, its
    /// margins on the sides its line's start, end, over and under are. `upright`: a picture, which does not turn: the
    /// room it takes on the line is its height.
    pub(super) fn turn_marker(&mut self, node: NodeId, p: &Computed, upright: bool) {
        let mode = super::finish::writing_mode_of(&p.writing_mode);
        if mode == UiWritingMode::HorizontalTb {
            return;
        }
        let s = &mut self.tree[node].style;
        let UiEdgeLengths { left: mut start, top: over, right: mut end, bottom: under } = s.margin;
        if upright {
            let less = super::build::points(s.width) - super::build::points(s.height);
            for side in [&mut start, &mut end] {
                if super::build::points(*side) < 0.0 {
                    *side = UiLength::Points(super::build::points(*side) + less);
                }
            }
        } else {
            (s.width, s.height) = (s.height, s.width);
        }
        let [left, top, right, bottom] = match mode {
            UiWritingMode::SidewaysLr => [over, end, under, start],
            _ => [under, start, over, end],
        };
        s.margin = UiEdgeLengths { left, top, right, bottom };
        s.writing_mode = mode;
    }

    /// The height of a line of a text of these values in `face`.
    fn line_height_of(&self, face: &str, p: &Computed) -> f64 {
        match p.line_height_kind {
            LineHeightKind::Number => p.line_height * p.font_size,
            LineHeightKind::Length => p.line_height,
            LineHeightKind::Normal => self.options.font_metrics.as_ref().and_then(|m| m(face, p.font_size)).map_or(p.font_size * 1.15, |f| f.1),
        }
    }

    /// A symbol's or an image's marker inside its item's lines: in an inline box of its own font and line height, when
    /// these are not the item's.
    fn marker_line(&mut self, node: NodeId, c: &Computed, p: &Computed, inside: bool) -> NodeId {
        let same = (c.font_size, c.line_height, c.line_height_kind, &c.font_family) == (p.font_size, p.line_height, p.line_height_kind, &p.font_family);
        if !inside || same {
            return node;
        }
        self.tree[node].name = Some(shared_name("::marker symbol"));
        let line = self.inside_marker("", &[], p, &mut HashSet::new());
        self.tree.add(line, &[node]);
        line
    }

    /// An inside marker's box (see `marker`): an inline box at the start of its item's lines, its text and `images` in it.
    fn inside_marker(&mut self, text: &str, images: &[(usize, ContentPicture)], p: &Computed, sink: &mut HashSet<String>) -> NodeId {
        let mut node = Node::new(UiStyle {
            display: UiDisplay::Inline,
            text_direction: if p.direction == "rtl" { UiTextDirection::Rtl } else { UiTextDirection::Ltr },
            text_flags: p.unicode_bidi,
            ..UiStyle::initial()
        });
        node.name = Some(shared_name("::marker"));
        self.own_line(&mut node, p);
        node.selectable = false;
        let node = self.tree.add_node(node);
        self.add_generated_content(node, text, images, "marker", p, sink);
        node
    }

    /// An outside marker's text and `images` (see `marker`): an inline-block of no advance whose content ends at the item's
    /// content edge, its first line on the item's first (that of an inline flex box, for a text of several). `inside`: as
    /// wide as its content.
    fn text_marker(&mut self, text: &str, images: &[(usize, ContentPicture)], p: &Computed, face: &str, inside: bool, rtl: bool) -> NodeId {
        let size = p.font_size;
        let width = |line: &str| self.width_of(face, size, line, p).unwrap_or(line.encode_utf16().count() as f64 * size / 2.0);
        let mut text_width = text.split('\n').map(width).fold(0.0, f64::max);
        for (_, source) in images {
            text_width += self.picture_size(source, p).map_or(0.0, |size| size.sides().0);
        }
        let hang = if inside { 0.0 } else { -text_width };
        let style = UiStyle {
            display: if text.contains('\n') { UiDisplay::InlineFlex } else { UiDisplay::InlineBlock },
            width: UiLength::Points(text_width),
            margin: UiEdgeLengths::new(UiLength::Points(if rtl { 0.0 } else { hang }), UiLength::Points(0.0), UiLength::Points(if rtl { hang } else { 0.0 }), UiLength::Points(0.0)),
            text_align: UiTextAlign::Start,
            ..UiStyle::initial()
        };
        let mut node = Node::new(style);
        node.name = Some(shared_name("::marker"));
        self.own_line(&mut node, p);
        node.selectable = false;
        let node = self.tree.add_node(node);
        let mut from = 0;
        for (at, source) in images.iter().map(|(at, source)| (*at, Some(source))).chain([(text.len(), None)]) {
            if from < at {
                let leaf = self.text_leaf(&text[from..at], p);
                self.tree.add(node, &[leaf]);
            }
            from = at;
            if let Some(source) = source {
                let image = self.generated_picture(source, "marker", p);
                self.tree.add(node, &[image]);
            }
        }
        node
    }

    /// A disc, circle or square marker as Chromium draws it (see `marker`): a shape as wide as two thirds of the font's
    /// `ascent`, plus one, halved; three halves of the rest of the ascent under the line's top. All of it in the screen's
    /// pixels, the ascent given in them, as Chromium lays its pages out: on a screen of two a CSS pixel a disc is half a
    /// pixel finer and nearer its text, a circle's ring half a pixel thick. `room`: inside, the font size, what it leaves
    /// after it with a pixel more (Blink's `ListMarker::InlineMarginsForInside`; Chromium 152, WPT css-lists `inline-list`).
    fn shape_marker(&mut self, ty: &str, ascent: i32, room: Option<f64>, rtl: bool, color: u32) -> NodeId {
        let offset = ascent * 2 / 3;
        let width = (offset + 1) / 2;
        let below = 3 * (ascent - offset) / 2;
        // Its start and the room it takes on the line (none outside), its bottom margin putting it on the baseline.
        let pixel = 1.0 / lilyframe_truetype::screen_scale();
        let start = if room.is_some() { 0.0 } else { -f64::from(offset + 7) * pixel };
        let advance = room.map_or(0.0, |room| (f64::from(width + 1) + room) * pixel);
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

    /// A `disclosure-open` or `disclosure-closed` marker (a summary's) as Chromium draws it (`disclosure_picture`): on the
    /// baseline, 0.4em before the text inside, 8 px before the content edge outside.
    pub(super) fn disclosure_marker(&mut self, open: bool, p: &Computed, inside: bool, rtl: bool) -> NodeId {
        let side = disclosure_side(p);
        let gap = if inside { whole_64ths(p.font_size * 0.4) } else { 8.0 };
        self.image_marker(&disclosure_picture(open, p), (side, side), gap, inside, rtl, p.group_opacity())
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

    /// Whether an item's `::marker` rules give it a content with a counter in it, or one a variable may bring.
    pub(crate) fn marker_counts(&self, element: ElementId) -> bool {
        self.pseudo_of.get(&element).is_some_and(|all| {
            all.iter().any(|d| {
                let d = (d.0 == "marker").then_some(&d.1.declaration).filter(|d| d.property == "content");
                d.is_some_and(|d| super::apply::has_substitution(&d.value) || d.value.to_ascii_lowercase().contains("counter"))
            })
        })
    }

    /// An item's `::marker` rules applied over `p`: its content's text and images (`content`; None for normal), or None
    /// when it has none (`content: none`, or a content not readable).
    /// With it, whether no rule says which figures it has.
    #[allow(clippy::type_complexity)]
    fn marker_rules(&mut self, element: ElementId, which: &str, c: &Computed, p: &mut Computed, sink: &mut HashSet<String>) -> Option<(Option<(String, ContentPictures)>, bool)> {
        let declarations: Vec<Declaration> = match self.pseudo_of.get(&element) {
            Some(all) => all.iter().filter(|d| d.0 == which).map(|d| (*d.1.declaration).clone()).collect(),
            None => Vec::new(),
        };
        if declarations.is_empty() {
            return Some((None, true));
        }
        let tabular = !declarations.iter().any(|d| matches!(d.property.as_str(), "font" | "font-variant" | "font-variant-numeric"));
        (self.current_element, self.of_pseudo) = (Some(element), true);
        let mut ignored = HashSet::new();
        let mut not_drawn = HashSet::new();
        let expanded = expand(declarations.iter().cloned().map(Rc::new), &mut ignored, &mut self.warnings);
        self.apply_declarations(p, c, &expanded, &mut ignored, &mut not_drawn, false);
        let Some(given) = declarations.iter().rev().find(|d| d.property == "content" && content_valid(&d.value)) else { return Some((None, tabular)) };
        let mut value = given.value.trim().to_string();
        if super::apply::has_substitution(&value) {
            value = self.substitute(&value, &p.custom, 0).filter(|v| content_valid(v)).unwrap_or_else(|| "unset".into());
        }
        if has_image_set(&value) {
            value = self.pick_image_sets(&value);
        }
        match lower_invariant(value.trim()).as_str() {
            "none" => return None,
            "normal" => return Some((None, tabular)),
            word if crate::validity::WIDE_KEYWORDS.contains(&word) => return Some((None, tabular)),
            _ => {}
        }
        let mut images = ContentPictures::new();
        let text = self.content(element, p, &value, sink, Some(&mut images))?;
        Some((Some((text, images)), tabular))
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

    /// The node with what is in it: that of an element kept as it is, given its stand-in (`states.rs`, `kept`).
    pub(super) fn built_node(&self, n: NodeId) -> NodeId {
        self.pass.as_ref().and_then(|pass| pass.stand_ins.get(&n).copied()).unwrap_or(n)
    }

    /// Whether a box in the flow has a line in it: a text, a line break, a box on a line, or one that holds such a box.
    pub(super) fn has_line(&self, n: NodeId) -> bool {
        let n = self.built_node(n);
        let node = &self.tree[n];
        if !in_line_flow(node) {
            return false;
        }
        if !(plain_inline(node) || plain_block(node) || !on_line(node) && holds_boxes(node)) {
            return on_line(node);
        }
        if let Some(&known) = self.lines.borrow().as_ref().and_then(|lines| lines.get(&n)) {
            return known;
        }
        let line = node.children.iter().any(|&k| self.has_line(k));
        if let Some(lines) = self.lines.borrow_mut().as_mut() {
            lines.insert(n, line);
        }
        line
    }

    /// Where the first line of the boxes `list` starts, for an outside marker or a first letter: at the first with a line
    /// in it (an empty block has none: Blink's `UnpositionedListMarker::ContentAlignmentBaseline`), or at those on that
    /// line before it; at the first in the flow without one.
    fn line_start(&self, list: &[NodeId]) -> usize {
        let Some(line) = list.iter().position(|&n| self.has_line(n)) else {
            return list.iter().position(|&n| in_line_flow(&self.tree[n])).unwrap_or(list.len());
        };
        let mut at = line;
        if on_line(&self.tree[list[line]]) {
            for k in (0..line).rev().filter(|&k| in_line_flow(&self.tree[list[k]])) {
                if !on_line(&self.tree[list[k]]) || self.holds_block(list[k]) {
                    break;
                }
                at = k;
            }
        }
        at
    }

    /// Whether an inline box holds a block in the flow, which parts its lines.
    fn holds_block(&self, n: NodeId) -> bool {
        let n = self.built_node(n);
        plain_inline(&self.tree[n])
            && self.tree[n].children.iter().any(|&k| in_line_flow(&self.tree[k]) && !no_box(&self.tree[k]) && (!on_line(&self.tree[k]) || self.holds_block(k)))
    }

    /// The marker of `item` in its first line: before the first box of the item's lines, or of its first block's when the
    /// line is there (`li > p`, a nested list), white space at the line's start left before it and out of its first text;
    /// inside, before the first in-flow box of the item itself (a block after it then comes on a line of its own).
    /// An outside one makes its line higher above its baseline only (Blink's `UnpositionedListMarker::AddToBox`); in a
    /// block's of the item it takes no room, and the core puts that block as low as the marker's line asks
    /// (`hidden_marker`). Where that line is not a block's lines (a flex, a grid or a table box first), or there is none, it
    /// is out of the flow, on that line or at the item's top, the item as high as it at least when it has no line. The C#
    /// `PlaceMarker`.
    pub(crate) fn place_marker(&mut self, marker: &Marker, item: NodeId, children: &mut Vec<NodeId>, inside: bool) {
        let lines = children.iter().any(|&n| self.has_line(n));
        let Marker { node: marker, spaced, line, tall, ref values } = *marker;
        let Some(marker) = marker else {
            // (Chromium 152: an empty `<li>`, or one of floats, is a line of its own font high; one with a block as high as it.)
            let block = |&n: &NodeId| in_line_flow(&self.tree[n]) && !no_box(&self.tree[n]) && (!on_line(&self.tree[n]) || self.holds_block(n));
            if !lines && !children.iter().any(block) {
                let mut node = Node::new(UiStyle {
                    display: UiDisplay::InlineBlock,
                    width: UiLength::Zero,
                    height: UiLength::Zero,
                    contain: UiContain::Spaced,
                    ..UiStyle::initial()
                });
                node.name = Some(shared_name("::marker"));
                node.selectable = false;
                let node = self.tree.add_node(node);
                children.insert(self.line_start(children), node);
            }
            return;
        };
        let mut owner: Option<NodeId> = None;
        // Whether the line is in a block of the item's (Some(false): in an inline box of its lines).
        let mut apart: Option<bool> = None;
        loop {
            let list: Vec<NodeId> = match owner {
                None => children.clone(),
                Some(o) => self.tree[o].children.clone(),
            };
            let at = if inside { list.iter().position(|&n| in_line_flow(&self.tree[n])).unwrap_or(list.len()) } else { self.line_start(&list) };
            let first = list.get(at).copied();
            if let Some(f) = first.filter(|&f| !inside && no_box(&self.tree[f]) && lines) {
                owner = Some(f);
                continue;
            }
            // An outside marker goes in the first line of a block that begins an inline box at the item's start, as
            // in a block child's (Chromium 158 puts it in the block-in-inline's first line: WPT css-lists
            // `outside-marker-with-block-in-nested-inline`, the marker beside "xx", not on a line of its own).
            // A block without lines there (a picture) has no line to take it.
            match first.filter(|_| !inside).and_then(|f| self.block_starting_inline(f)) {
                Some(Ok(block)) => {
                    apart.get_or_insert(false);
                    owner = Some(block);
                    continue;
                }
                Some(Err(())) => break,
                None => {}
            }
            let in_line = first.is_none_or(|f| on_line(&self.tree[f]));
            if in_line || inside {
                if let Some(f) = first
                    && spaced
                    && collapses(&self.tree[f])
                {
                    trim_line_start(&mut self.tree[f]);
                    // (What stands on the first line may hold no text: a picture after a break.)
                    if let Some(&there) = self.stood_in(f, &list).filter(|_| !self.first_lined.is_empty()).iter().flatten().next() {
                        trim_line_start(&mut self.tree[there]);
                    }
                }
                if !inside && !self.tree[marker].children.is_empty() {
                    *super::build::block_size(&mut self.tree[marker].style) = UiLength::Zero;
                }
                self.insert_child(owner, at, marker, children);
                if apart == Some(true) && !inside && !tall {
                    // Its room over the line goes, the item has it.
                    let margin = &mut self.tree[marker].style.margin;
                    let over = match super::finish::writing_mode_of(&values.writing_mode) {
                        UiWritingMode::HorizontalTb => &mut margin.top,
                        UiWritingMode::SidewaysLr => &mut margin.left,
                        _ => &mut margin.right,
                    };
                    *over = UiLength::Points(-line);
                    let hidden = self.hidden_marker(values);
                    children.insert(0, hidden);
                }
                return;
            }
            if !lines || !first.is_some_and(|f| plain_block(&self.tree[f])) {
                break;
            }
            apart.get_or_insert(true);
            owner = first;
        }
        // Out of the flow, at its static position.
        let on_line = lines && !tall && apart != Some(false);
        let marker = if on_line && self.tree[marker].children.is_empty() { self.lined_marker(marker, values) } else { marker };
        self.tree[marker].style.position = UiPosition::Absolute;
        let held = children.iter().any(|&n| in_line_flow(&self.tree[n]) && !no_box(&self.tree[n]));
        children.insert(0, marker);
        if on_line {
            let hidden = self.hidden_marker(values);
            children.insert(0, hidden);
        }
        let style = &mut self.tree[item].style;
        let free = |length: UiLength| length == UiLength::Auto || length == UiLength::Zero;
        if lines || style.max_height != UiLength::Auto {
            return;
        }
        let edges = super::build::points(style.padding.top) + super::build::points(style.padding.bottom) + style.border.top + style.border.bottom;
        let bordered = style.box_sizing == UiBoxSizing::BorderBox;
        if !held {
            // An empty item holds a line as high as the marker's.
            if style.height == UiLength::Auto && free(style.min_height) {
                style.min_height = UiLength::Points(line + if bordered { edges } else { 0.0 });
            }
        } else if free(style.min_height) || style.min_height.unit == UiLengthUnit::Points {
            // One of blocks without a line has its border box at least that high, its own height or not (Chromium 152: 18
            // for a block 3 high and paddings of 5 beside a marker 18 high).
            let least = if bordered { line } else { (line - edges).max(0.0) };
            let own = if free(style.min_height) { 0.0 } else { super::build::points(style.min_height) };
            if least > own {
                style.min_height = UiLength::Points(least);
            }
        }
    }

    /// The line of an item's outside marker for the core, when the marker is not in the item's own lines: a node without a
    /// box, first in the item, of the marker's font.
    fn hidden_marker(&mut self, p: &Computed) -> NodeId {
        let mut node = Node::new(UiStyle { display: UiDisplay::None, contain: UiContain::Spaced, ..UiStyle::initial() });
        self.own_line(&mut node, p);
        node.selectable = false;
        self.tree.add_node(node)
    }

    /// A symbol's or an image's marker out of the flow, on a line of its font as in its item's lines.
    fn lined_marker(&mut self, symbol: NodeId, p: &Computed) -> NodeId {
        let mut node = Node::new(UiStyle {
            display: UiDisplay::Block,
            width: UiLength::Zero,
            contain: UiContain::Spaced,
            writing_mode: super::finish::writing_mode_of(&p.writing_mode),
            ..UiStyle::initial()
        });
        node.name = Some(shared_name("::marker"));
        self.own_line(&mut node, p);
        node.selectable = false;
        self.tree[symbol].name = Some(shared_name("::marker symbol"));
        let line = self.tree.add_node(node);
        self.tree.add(line, &[symbol]);
        line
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
        if open.lined || entered == FirstLine::Line && entered.goes_in(&self.tree[open.node]) {
            return if open.children.iter().any(|&n| self.ends_first_line(n)) { FirstLine::No } else { FirstLine::Line };
        }
        let line = if self.has_first_letter(open.element) || entered == FirstLine::Letter && entered.goes_in(&self.tree[open.node]) {
            FirstLine::Letter
        } else if open.list_item && !open.c.marker_inside() || entered.goes_in(&self.tree[open.node]) {
            FirstLine::Marker
        } else {
            FirstLine::No
        };
        if open.children.iter().any(|&n| self.has_line(n)) { FirstLine::No } else { line }
    }

    /// The outermost element above a node whose marker, or first letter, is in the node: put there once the element's
    /// children were built (`place_marker`, `first_letter`), it is no part of what the node's own element builds.
    /// So is a ruby's annotation, and the text beside a ruby: from the block whose lines they are on (`ruby.rs`). And the table's parts a
    /// `display: contents` box holds: from the element around it whose box took them (`move_table_parts`).
    /// So is what is on the first line of an element with `::first-line` rules (`first_line_owner`).
    pub(super) fn line_owner(&self, node: NodeId) -> Option<ElementId> {
        if self.first_lined.is_empty() {
            return self.start_owner(node);
        }
        // (Each may be in the other's.)
        let (mut owner, mut at) = (None, node);
        while let Some(above) = self.first_line_owner(at).or_else(|| self.start_owner(at)) {
            let Some(n) = self.node_of.get(&above).filter(|&n| n != at) else { return owner.or(Some(above)) };
            (owner, at) = (Some(above), n);
        }
        owner
    }

    fn start_owner(&self, node: NodeId) -> Option<ElementId> {
        if self.tree[node].table_parts != TableParts::None {
            let mut at = self.element_of.get(&node)?;
            while let Some(around) = self.dom[at].parent.and_then(|p| self.with_node(p)) {
                at = around;
                let node = self.node_of.of(at);
                if self.tree[node].table_parts == TableParts::None {
                    return Some(self.start_owner(node).unwrap_or(at));
                }
            }
        }
        let ruby = self.ruby_block(node);
        if self.line_starts.is_empty() {
            return ruby;
        }
        self.letter_owner(ruby.map_or(node, |block| self.node_of.of(block))).or(ruby)
    }

    fn letter_owner(&self, node: NodeId) -> Option<ElementId> {
        let first_of = |n: NodeId| {
            let kids: Vec<NodeId> = self.tree[n].children.iter().copied().filter(|&k| self.tree[k].name.as_deref() != Some("::marker")).collect();
            let start = self.line_start(&kids);
            kids.iter().copied().take(start).find(|&k| self.is_letter(k)).or_else(|| kids.get(start).copied())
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

    /// Whether the rules of a marker (`which`) of the element just computed give it a content, which an item of
    /// `list-style-type: none` shows too (WPT css-pseudo `marker-content-012`).
    pub(super) fn gives_marker_content(&self, element: ElementId, which: &str) -> bool {
        self.pseudo_of.get(&element).is_some_and(|all| all.iter().any(|d| d.0 == which && d.1.declaration.property == "content"))
    }

    /// Whether the element just computed has `::first-letter` rules.
    pub(super) fn has_first_letter(&self, element: ElementId) -> bool {
        self.pseudo_of.get(&element).is_some_and(|all| all.iter().any(|d| d.0 == "first-letter"))
    }

    fn is_letter(&self, n: NodeId) -> bool {
        self.tree[n].name.as_deref() == Some("::first-letter")
    }

    pub(super) fn first_letter_rules(&self, element: ElementId) -> Vec<Declaration> {
        let all = self.pseudo_of.get(&element).into_iter().flat_map(|all| all.iter());
        all.filter(|d| d.0 == "first-letter").map(|d| (*d.1.declaration).clone()).collect()
    }

    /// A `::first-letter` box holding `letter`, styled by its `declarations` over what it inherits from `c` (a float or
    /// an `initial-letter` makes it a drop cap, else it is inline); whether it floats. `block`: the values of the block
    /// whose line it starts. Its reasons go to `sink` and `not_drawn`.
    pub(super) fn first_letter_box(&mut self, c: &Computed, block: &Computed, declarations: Vec<Declaration>, letter: &str, sink: &mut HashSet<String>, not_drawn: &mut HashSet<String>) -> (NodeId, bool) {
        let mut p = Computed::inherit(c);
        let expanded = expand(declarations.into_iter().map(Rc::new), sink, &mut self.warnings);
        self.apply_declarations(&mut p, c, &expanded, sink, not_drawn, false);
        // initial-letter: on a letter that does not float, which is laid out as a float all the same.
        let initial = p.initial_letter.filter(|_| p.style.float == UiFloat::None);
        if initial.is_some() {
            p.style.float = if block.direction == "rtl" { UiFloat::Right } else { UiFloat::Left };
        }
        let best_effort = self.options.best_effort;
        let mut style = self.finish(&mut p, c, false, "::first-letter", sink, best_effort);
        if let Some((size, sink_by)) = initial {
            self.set_initial_letter(&mut p, &mut style, block, (size, sink_by), letter);
        }
        style.line_height_unit = super::build::line_height_unit(p.line_height_kind);
        // Not floated, it is an inline box of the line (its display is not its own to choose).
        if style.float == UiFloat::None {
            style.display = UiDisplay::Inline;
            style.transform = UiTransform::default();
        }
        let backdrop = self.backdrop(&p, not_drawn);
        self.finish_paint(&mut style, &p, not_drawn, backdrop.is_some());
        let floated = style.float != UiFloat::None;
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
        node.radii_math = p.radii_math.clone();
        self.own_line(&mut node, &p);
        let boxed = self.tree.add_node(node);
        let letter = self.text_leaf(letter, &p);
        self.tree.add(boxed, &[letter]);
        (boxed, floated)
    }

    /// The initial letter `letter` (CSS Inline 3 §7), `p` computed and `style` finished, of `size` lines (in 64ths) sunk by `sink`
    /// at the start of a line of `block`: the font size that makes its capitals as tall as from the cap height of its first
    /// line to the baseline of its last, its box the one of its outlines whatever its line height (its font's content area
    /// where they are not known), and as its top margin how far that box is below the block's first line. Its capitals start
    /// at that line's cap height, its padding and its border above it; on lines whose characters are centred (vertical ones),
    /// its box is centred on the lines it is on instead; one sunk by more lines than it is on ends with the last of them,
    /// padding and border in (Chromium 152). The core lowers the line itself (document ABI 52, float_side's bits 8 to 31).
    fn set_initial_letter(&mut self, p: &mut Computed, style: &mut UiStyle, block: &Computed, (size, sink): (u16, u8), letter: &str) {
        use crate::values::LONGEST;
        // Blink's largest font size (`FontSizeFunctions`).
        const LARGEST: f64 = 10_000.0;
        let face = self.face_of(block);
        let em = |face: &str, size: f64| crate::site::content_area(face, size).unwrap_or((size * 0.8, size * 0.2));
        let (ascent, descent) = em(&face, block.font_size);
        let line = match block.line_height_kind {
            LineHeightKind::Normal => self.options.font_metrics.clone().and_then(|m| m(&face, block.font_size)).map_or(ascent + descent, |f| f.1),
            LineHeightKind::Number => block.line_height * block.font_size,
            LineHeightKind::Length => block.line_height,
        }
        .min(LONGEST);
        let capitals = |face: &str| crate::site::cap_height(face).filter(|&cap| cap > 0.0).unwrap_or(0.8);
        let rows = f64::from(size) / 64.0;
        let tall = (rows - 1.0) * line + capitals(&face) * block.font_size;
        let own = self.face_of(p);
        p.font_size = (tall / capitals(&own)).min(LARGEST);
        // (Half the leading as the core rounds it, `text::line_metrics`.)
        let scale = lilyframe_truetype::screen_scale();
        let baseline_in = |line: f64, ascent: f64, descent: f64| ((line - ascent - descent) / 2.0 * scale).floor() / scale + ascent;
        let baseline = baseline_in(line, ascent, descent);
        let shown = super::build::text_transformed(letter, p, || None);
        let (vertical, turned) = (super::apply::vertical_text(p), super::build::is_turned(style));
        let upright = vertical && (super::apply::upright_text(p) || shown.chars().any(|c| c >= '\u{1100}'));
        // Its outlines' box: from its line's start (the under side of `vertical-lr`'s characters, lying on their right), the
        // text's own line as high as puts it there. (Upright characters of vertical lines go by their heights: left as they are.)
        let ink = crate::site::ink(&own, &shown, p.font_size).filter(|_| !upright);
        let mode = super::finish::writing_mode_of(&block.writing_mode);
        let (mut over, mut under) = em(&own, p.font_size);
        p.line_height = over + under;
        if let Some([_, bottom, _, top]) = ink {
            let (before, after, first, last) = if mode == UiWritingMode::VerticalLr { (-bottom, top, under, over) } else { (top, -bottom, over, under) };
            let height = 2.0 * before - first + last;
            if height >= 0.0 {
                (p.line_height, over) = (height, baseline_in(height, first, last));
                under = (after + over).max(0.0) - over;
            }
        }
        p.line_height_kind = LineHeightKind::Length;
        let points = |length: UiLength| if length.unit == UiLengthUnit::Points { f64::from(length.value) } else { 0.0 };
        let (padding, border) = (style.padding, style.border);
        let (edge, start, end) = match mode {
            UiWritingMode::HorizontalTb => (&mut style.margin.top, points(padding.top) + border.top, points(padding.bottom) + border.bottom),
            UiWritingMode::VerticalLr | UiWritingMode::SidewaysLr => (&mut style.margin.left, points(padding.left) + border.left, points(padding.right) + border.right),
            _ => (&mut style.margin.right, points(padding.right) + border.right, points(padding.left) + border.left),
        };
        let below = if f64::from(sink) > rows.ceil() {
            f64::from(sink) * line - (over + under) - end
        } else if vertical {
            (rows.ceil() * line - (over + under) + start - end) / 2.0
        } else {
            (rows - 1.0) * line + baseline - over
        };
        *edge = UiLength::Points((points(*edge) + below - start).clamp(-LONGEST, LONGEST));
        // Its text starts where its outlines do (not after what they have before its start), in a box that ends with them.
        style.text_indent = UiLength::Zero;
        if let Some([left, _, right, _]) = ink {
            let left = left.max(0.0);
            let wide = UiLength::Points(((right - left).max(0.0) * 64.0).ceil() / 64.0);
            let high = UiLength::Points(over + under);
            (style.width, style.height) = if turned { (high, wide) } else { (wide, high) };
            style.box_sizing = UiBoxSizing::ContentBox;
            style.text_indent = UiLength::Points(-left);
            p.white_space = "nowrap".into();
        }
        style.float = UiFloat(style.float.0 | u32::from(size) << lot48::INITIAL_LETTER_SIZE_SHIFT | u32::from(sink) << lot48::INITIAL_LETTER_SINK_SHIFT);
    }

    /// The first text of an element's first line in the boxes `list` (`owner`'s, None: the element's own), its marker, the
    /// floats and what is out of the flow passed over (Blink's `FirstLetterPseudoElement::FirstLetterTextLayoutObject`):
    /// Ok(None) with none there, Err when the line starts with something else (an image, a flex box). `block`: where a
    /// float goes, in the block whose line it is, before the inline box the letter is in.
    #[allow(clippy::type_complexity)]
    fn first_text(&self, owner: Option<NodeId>, list: &[NodeId], block: Option<(Option<NodeId>, usize)>) -> Result<Option<FirstText>, ()> {
        for (index, &n) in list.iter().enumerate() {
            let node = &self.tree[n];
            if node.name.as_deref() == Some("::marker")
                || matches!(node.style.position, UiPosition::Absolute | UiPosition::Fixed)
                || node.style.floats()
                || node.style.display == UiDisplay::None
            {
                continue;
            }
            if let Some(text) = node.text.as_deref() {
                if first_letter_end(text, keeps_breaks(node)).is_none() {
                    continue;
                }
                return Ok(Some(FirstText { owner, at: index, leaf: n, block }));
            }
            let flows = plain_inline(node) || no_box(node);
            if node.line_break || !flows && !plain_block(node) {
                return Err(());
            }
            let block = if flows { block.or(Some((owner, index))) } else { None };
            if let Some(found) = self.first_text(Some(n), &node.children, block)? {
                return Ok(Some(found));
            }
        }
        Ok(None)
    }

    /// `::first-letter` (CSS Pseudo-Elements 4 §2.3; the C# host's FirstLetter, c3519fa1): the first letter of a block
    /// container's first line, with the punctuation around it, in a box of its own styled by the element's
    /// `::first-letter` rules over what it inherits (a float makes it a drop cap beside the lines, else it stays inline).
    /// Its text is the element's own or its first block's (`first_text`). The reasons are returned (marked with the
    /// pseudo-element). `built`: the elements built with it.
    pub(crate) fn first_letter(
        &mut self,
        element: ElementId,
        node: NodeId,
        c: &Computed,
        children: &mut Vec<NodeId>,
        built: &[super::CompiledElement],
    ) -> Option<Vec<String>> {
        let declarations = self.first_letter_rules(element);
        let container =
            matches!(self.tree[node].style.display, UiDisplay::Block | UiDisplay::FlowRoot | UiDisplay::InlineBlock | UiDisplay::TableCell | UiDisplay::TableCaption);
        if declarations.is_empty() || !container {
            return None;
        }
        let FirstText { owner, at, leaf, block } = self.first_text(None, children, None).ok()??;
        // (A text its face lacks characters of is cut in runs, `text_leaf_split`: the one text all the same.)
        let runs: Vec<NodeId> = match owner {
            Some(o) if self.tree[o].name.as_deref() == Some("#text-runs") => self.tree[o].children[at..].to_vec(),
            _ => vec![leaf],
        };
        let letter = self.cut_first_letter(&runs)?;
        // (And from what stands for the text on the first line of a block in this one.)
        let mut there = None;
        if !self.first_lined.is_empty() {
            let text = if runs[..] == [leaf] { leaf } else { owner? };
            let siblings = match self.tree[text].parent {
                Some(p) => &self.tree[p].children,
                None => &*children,
            };
            there = self.stood_in(text, siblings);
            if let Some(there) = &there {
                self.cut_first_letter(there);
            }
        }
        (self.current_element, self.of_pseudo) = (Some(element), true);
        let mut sink = HashSet::new();
        let mut not_drawn = HashSet::new();
        // It inherits from the box its text is in (Blink's `FirstLetterPseudoElement::StyleForFirstLetter`).
        let holder = match owner {
            Some(o) if self.tree[o].name.as_deref() == Some("#text-runs") => self.tree[o].parent,
            o => o,
        };
        let around = holder.and_then(|n| built.iter().find(|e| e.node == n)).and_then(|e| self.computed.get(&e.element).cloned());
        let line_of = match block {
            Some((outer, _)) => outer,
            None => owner,
        };
        let line_of = line_of.and_then(|n| built.iter().find(|e| e.node == n)).and_then(|e| self.computed.get(&e.element).cloned());
        let (boxed, floated) =
            self.first_letter_box(around.as_deref().unwrap_or(c), line_of.as_deref().unwrap_or(c), declarations, &letter, &mut sink, &mut not_drawn);
        if self.first_lines.depth > 0 {
            let text = if runs[..] == [leaf] { leaf } else { owner? };
            self.first_lines.letters.insert(boxed, (element, text));
            self.first_lines.cut.insert(text);
        }
        // A floated letter in the block itself (a float in an inline box keeps no line beside it), an inline one in its
        // text's box.
        let (into, place) = match block {
            Some(outer) if floated => outer,
            _ => (owner, at),
        };
        self.insert_child(into, place, boxed, children);
        // A text that was the letter alone is no more.
        if self.tree[leaf].text.as_deref() == Some("") {
            match owner {
                None => children.retain(|&n| n != leaf),
                Some(o) => {
                    let there = there.filter(|there| there.len() == 1).map(|there| there[0]);
                    self.tree[o].children.retain(|&n| n != leaf && Some(n) != there);
                    self.tree[leaf].parent = None;
                }
            }
        }
        sink.extend(not_drawn);
        let mut reasons: Vec<String> = sink.into_iter().map(|reason| format!("{reason} (::first-letter)")).collect();
        reasons.sort();
        Some(reasons)
    }

    /// The first letter of a text cut in `runs` taken out of it, with the spaces before it where they are kept.
    pub(super) fn cut_first_letter(&mut self, runs: &[NodeId]) -> Option<String> {
        let leaf = &self.tree[*runs.first()?];
        let breaks = keeps_breaks(leaf);
        let whole: String = runs.iter().filter_map(|&run| self.tree[run].text.as_deref()).collect();
        let text = if collapses(leaf) {
            let kept: &[char] = if breaks { &[' ', '\t'] } else { &[' ', '\t', '\n', '\r', '\x0C'] };
            whole.trim_start_matches(kept)
        } else {
            &whole[..]
        };
        let end = first_letter_end(text, breaks)?;
        let mut taken = whole.len() - text.len() + end;
        for &run in runs {
            let own = self.tree[run].text.as_deref().unwrap_or("");
            let here = taken.min(own.len());
            let rest = own[here..].to_string();
            self.tree[run].text = Some(rest);
            taken -= here;
            if taken == 0 {
                break;
            }
        }
        Some(text[..end].to_string())
    }

    /// counter(name[, style]) or counters(name, "separator"[, style]): the counters in scope, added to `text`; the symbols
    /// drawn (`disclosure`) are `images` in it, where these are given. None when not readable.
    fn counter_function(&self, token: &str, text: &mut String, mut images: Option<&mut ContentPictures>) -> Option<()> {
        let (name, separator, style) = counter_reference(token)?;
        // (decimal when it names none.)
        let style = style.as_deref().unwrap_or("decimal");
        let mut values: Vec<i32> = self.counters.iter().filter(|k| k.name == name).map(|k| k.value).collect();
        if values.is_empty() {
            values.push(0);
        }
        if separator.is_none() {
            values = vec![*values.last().unwrap()];
        }
        let written = values.into_iter().map(|v| Some(self.represent(v, style, 0)?.text)).collect::<Option<Vec<String>>>()?;
        let open = self.disclosure(style);
        for (i, value) in written.iter().enumerate() {
            if i > 0 {
                text.push_str(separator.as_deref().unwrap_or_default());
            }
            match (open, images.as_deref_mut(), value.strip_suffix(['▸', '▾'])) {
                (Some(open), Some(images), Some(padding)) => {
                    text.push_str(padding);
                    images.push((text.len(), ContentPicture::Disclosure(open)));
                }
                _ => text.push_str(value),
            }
        }
        Some(())
    }

    /// `open-quote`, `close-quote` and the two that write nothing (CSS Generated Content 3 §3.2): the mark for how many
    /// quotations are open there, in the page's order. How many is kept as a counter of the root's, of a name no page
    /// can write: a change counts them again as it does the page's own.
    fn quote_mark(&mut self, element: ElementId, c: &Computed, token: &str, text: &mut String) {
        const DEPTH: &str = "\u{1}quotes";
        let around = self.counters.iter().rposition(|k| k.name == DEPTH);
        let depth = around.map_or(0, |at| self.counters[at].value);
        let at = around.filter(|&at| at >= self.contained_from()).unwrap_or_else(|| {
            // The root's, or that of the nearest element of style containment: from the depth around it, unchanged.
            let mut scope_end = element;
            while !self.computed.get(&scope_end).is_some_and(|c| super::build::contains_style(c))
                && let Some(parent) = self.dom[scope_end].parent
            {
                scope_end = parent;
            }
            self.counters.push(Counter { name: DEPTH.into(), scope_end, maker: NO_ELEMENT, value: depth, step: 1 });
            self.counters.len() - 1
        });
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

    /// A token of a `content` value other than a string, added to its `text`: a counter, a quotation mark, a `url()`
    /// image (see `content`); anything else reported.
    fn content_token(&mut self, element: ElementId, c: &Computed, token: &str, text: &mut String, sink: &mut HashSet<String>, mut images: Option<&mut ContentPictures>) {
        let lower = lower_invariant(token);
        if (lower.starts_with("counter(") || lower.starts_with("counters("))
            && lower.ends_with(')')
            && self.counter_function(token, text, images.as_deref_mut()).is_some()
        {
            let name = token[token.find('(').map_or(0, |i| i + 1)..token.len() - 1].split(',').next().unwrap_or("").trim().to_string();
            self.counter_read(element, &name);
        } else if matches!(lower.as_str(), "open-quote" | "close-quote" | "no-open-quote" | "no-close-quote") {
            self.quote_mark(element, c, &lower, text);
        } else if let Some(images) = images.as_deref_mut()
            && lower.starts_with("url(")
            && lower.ends_with(')')
            && let Some(source) = super::paint::url(token, sink)
        {
            images.push((text.len(), ContentPicture::Url(source)));
        } else if let Some(images) = images
            && lower.ends_with(')')
            && lower.split('(').next().is_some_and(|name| name.ends_with("-gradient"))
        {
            images.push((text.len(), ContentPicture::Gradient));
        } else {
            let shown = match lower.find('(') {
                Some(p) => format!("{}…)", &lower[..p + 1]),
                None => lower.clone(),
            };
            sink.insert(format!("generated content: {shown}"));
        }
    }

    /// The text of a `content` value, its substitutions done: its strings and counters, in order; its pictures, where
    /// `images` is given, as places in that text (byte offsets); what else it holds is refused. Its alternative
    /// text, after a slash, is not shown.
    pub(crate) fn content(
        &mut self,
        element: ElementId,
        c: &Computed,
        value: &str,
        sink: &mut HashSet<String>,
        mut images: Option<&mut ContentPictures>,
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
            if ch == '/' {
                break;
            }
            let end = content_token_end(value, i);
            self.content_token(element, c, &value[i..end], &mut text, sink, images.as_deref_mut());
            i = end;
        }
        Some(text)
    }
}

/// A picture in a `content` value: a `url()` image, a gradient, or a counter's symbol that is drawn (`disclosure-open` or
/// not).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ContentPicture {
    Url(String),
    Gradient,
    Disclosure(bool),
}

/// The size of a `content` picture: its own, or as wide as its container lets it and of a ratio (0: of no height).
#[derive(Clone, Copy)]
enum PictureSize {
    Of(f64, f64),
    Across(f64),
}

impl PictureSize {
    /// What it asks of its container.
    fn sides(self) -> (f64, f64) {
        match self {
            PictureSize::Of(width, height) => (width, height),
            PictureSize::Across(_) => (0.0, 0.0),
        }
    }
}

/// The pictures of a `content` value, each with its place in the value's text (a byte offset).
pub(crate) type ContentPictures = Vec<(usize, ContentPicture)>;

/// A length as Chromium keeps it, in whole 64ths of a pixel.
fn whole_64ths(length: f64) -> f64 {
    (length * 64.0).floor() / 64.0
}

/// The side of the square a disclosure's symbol is drawn in.
fn disclosure_side(p: &Computed) -> f64 {
    whole_64ths(p.font_size * 0.66)
}

/// The symbol of `disclosure-open` or `disclosure-closed` as Chromium 152 draws it: a triangle that points to where the
/// next lines are, or to its line's end.
fn disclosure_picture(open: bool, p: &Computed) -> String {
    const RIGHT: &str = "M0 0 86 50 0 100Z";
    const LEFT: &str = "M100 0 14 50 100 100Z";
    const DOWN: &str = "M0 7 50 93 100 7Z";
    const UP: &str = "M0 93 50 7 100 93Z";
    let rtl = p.direction == "rtl";
    let path = match (super::finish::writing_mode_of(&p.writing_mode), open) {
        (UiWritingMode::HorizontalTb, true) => DOWN,
        (UiWritingMode::HorizontalTb, false) => if rtl { LEFT } else { RIGHT },
        (UiWritingMode::VerticalRl | UiWritingMode::SidewaysRl, true) => LEFT,
        (_, true) => RIGHT,
        (UiWritingMode::SidewaysLr, false) => if rtl { DOWN } else { UP },
        (_, false) => if rtl { UP } else { DOWN },
    };
    let picture = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 100 100\"><path d=\"{path}\" fill=\"#{:06x}\" fill-opacity=\"{}\"/></svg>",
        p.color >> 8,
        f64::from(p.color & 0xFF) / 255.0
    );
    format!("data:image/svg+xml,{}", super::compute::escape_data_string(&picture))
}

/// The quotation marks of `quotes: auto` in a language (a BCP 47 tag), an outer quotation's and an inner one's, as Chromium
/// 152's ICU data has them (read for every code of two letters, and the regions of those that have marks): English's for a
/// language not here.
fn language_quotes(language: &str) -> [char; 4] {
    let lower = lower_invariant(language).replace('_', "-");
    let mut tags = lower.split('-');
    match (tags.next().unwrap_or(""), tags.next().unwrap_or("")) {
        ("am" | "fa", _) | ("fr", "ch") | ("az", "cyrl") => ['«', '»', '‹', '›'],
        ("fr", "ca") => ['«', '»', '”', '“'],
        ("fr", _) => ['«', '»', '«', '»'],
        ("nb" | "nn" | "no", _) => ['«', '»', '‘', '’'],
        ("ru" | "uk", _) => ['«', '»', '„', '“'],
        ("ca" | "el" | "it", _) | ("es", "us") => ['«', '»', '“', '”'],
        ("pt", "ao" | "ch" | "cv" | "gq" | "gw" | "lu" | "mo" | "mz" | "pt" | "st" | "tl") => ['«', '»', '“', '”'],
        ("nl", _) | ("ti", "er") => ['‘', '’', '‘', '’'],
        ("ar" | "ur", _) => ['”', '“', '’', '‘'],
        ("fi" | "he" | "sv", _) => ['”', '”', '’', '’'],
        ("cs" | "de" | "et" | "hr" | "sk" | "sl", _) | ("bs", "cyrl") => ['„', '“', '‚', '‘'],
        ("bg" | "lt", _) => ['„', '“', '„', '“'],
        ("pl" | "ro", _) => ['„', '”', '«', '»'],
        ("hu", _) => ['„', '”', '»', '«'],
        ("sr", _) => ['„', '”', '’', '’'],
        ("ja", _) | ("zh", "hant") => ['「', '」', '『', '』'],
        _ => ['“', '”', '‘', '’'],
    }
}

/// Whether a counter list names `name`.
fn names(list: Option<&str>, name: &str) -> bool {
    counter_pairs(list, 0).iter().any(|p| p.0 == name)
}

/// A CSS string's text, its escapes read.
pub(super) fn unquoted(value: &str) -> String {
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
pub(super) fn on_line(n: &Node) -> bool {
    n.text.is_some()
        || n.line_break
        || matches!(n.style.display, UiDisplay::Inline | UiDisplay::InlineBlock | UiDisplay::InlineFlex | UiDisplay::InlineGrid | UiDisplay::InlineTable)
}

/// Whether a box is a block container of lines: a block or a flow root that is no text, picture, control or field.
pub(super) fn plain_block(n: &Node) -> bool {
    matches!(n.style.display, UiDisplay::Block | UiDisplay::FlowRoot) && holds_boxes(n)
}

/// Whether an element makes no box, what it holds in its place (`display: contents`).
pub(super) fn no_box(n: &Node) -> bool {
    n.style.display == UiDisplay::Contents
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
pub(super) fn trim_line_start(leaf: &mut Node) {
    if let Some(text) = leaf.text.as_mut() {
        let trimmed = text.trim_start_matches([' ', '\t', '\n', '\r', '\x0C']);
        if trimmed.len() != text.len() {
            *text = trimmed.to_string();
        }
    }
}

/// The first text of a line (`Compilation::first_text`): its leaf, `at` in `owner`'s boxes.
struct FirstText {
    owner: Option<NodeId>,
    at: usize,
    leaf: NodeId,
    block: Option<(Option<NodeId>, usize)>,
}

/// Whether a text's line breaks are kept.
pub(super) fn keeps_breaks(leaf: &Node) -> bool {
    !matches!(leaf.style.white_space, UiWhiteSpace::Normal | UiWhiteSpace::NoWrap)
}

/// Where a text's first letter ends (Blink's `FirstLetterPseudoElement::FirstLetterLength`): the spaces at its start,
/// the punctuation before a character, that one, and the punctuation after it; a line break is no space where it is
/// kept (`breaks`). None for spaces alone.
fn first_letter_end(text: &str, breaks: bool) -> Option<usize> {
    let space = |c: char| c.is_whitespace() && !(breaks && matches!(c, '\n' | '\r'));
    let punctuation = |at: usize| text[at..].chars().next().is_some_and(marks_first_letter);
    let mut at = text.len() - text.trim_start_matches(space).len();
    if at == text.len() {
        return None;
    }
    while punctuation(at) {
        at = character_end(text, at);
    }
    if at < text.len() {
        at = character_end(text, at);
    }
    while punctuation(at) {
        at = character_end(text, at);
    }
    Some(at)
}

/// The punctuation that goes with a first letter: Ps, Pe, Pi, Pf and Po, the dashes (Pd) and the connectors (Pc) not.
fn marks_first_letter(c: char) -> bool {
    crate::unicode_classes::is_punctuation(c)
        && !matches!(
            c as u32,
            0x2D | 0x5F | 0x58A | 0x5BE | 0x1400 | 0x1806 | 0x2010..=0x2015 | 0x203F | 0x2040 | 0x2054 | 0x2E17 | 0x2E1A | 0x2E3A | 0x2E3B | 0x2E40 | 0x2E5D
                | 0x301C | 0x3030 | 0x30A0 | 0xFE31..=0xFE34 | 0xFE4D..=0xFE4F | 0xFE58 | 0xFE63 | 0xFF0D | 0xFF3F | 0x10D6E | 0x10EAD
        )
}

/// Where the character at `at` ends as a reader sees it: with its marks, its variation selector, the characters joined
/// to it (U+200D), an emoji's skin tone; a flag's two regional indicators.
fn character_end(text: &str, at: usize) -> usize {
    let mut chars = text[at..].char_indices().map(|(i, c)| (at + i, c));
    let flag = |c: char| ('\u{1F1E6}'..='\u{1F1FF}').contains(&c);
    let Some((_, first)) = chars.next() else { return at };
    let (mut joined, mut paired) = (false, !flag(first));
    for (i, c) in chars {
        let goes_on = joined || c == '\u{200D}' || crate::unicode_classes::is_combining_mark(c) || ('\u{1F3FB}'..='\u{1F3FF}').contains(&c) || !paired && flag(c);
        if !goes_on {
            return i;
        }
        paired |= flag(c);
        joined = c == '\u{200D}';
    }
    text.len()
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

/// The counter that marks where those inside an element of style containment start (no page can name it).
const CONTAINED: &str = "\u{1}contained";

/// Whether a value holds an `image-set()`.
pub(super) fn has_image_set(value: &str) -> bool {
    value.contains('(') && value.to_ascii_lowercase().contains("image-set(")
}

/// Whether a `content` makes no box, as it is written.
fn makes_no_box(value: &str) -> bool {
    matches!(lower_invariant(value).as_str(), "none" | "normal" | "initial" | "unset" | "inherit" | "revert" | "revert-layer")
}

/// Whether a browser keeps a `content` value (CSS Generated Content 3 §1.1): a keyword alone, or strings, images,
/// counters and quotation marks, then after a slash an alternative text of strings and counters. One with a
/// substitution is kept until it is done.
pub(super) fn content_valid(value: &str) -> bool {
    let value = value.trim();
    let lower = lower_invariant(value);
    if lower == "none" || lower == "normal" || crate::validity::WIDE_KEYWORDS.contains(&lower.as_str()) || super::apply::has_substitution(value) {
        return true;
    }
    let (mut i, mut shown, mut alternative) = (0, 0, None);
    while i < value.len() {
        let ch = value[i..].chars().next().unwrap();
        if ch.is_whitespace() {
            i += ch.len_utf8();
            continue;
        }
        if ch == '/' {
            if shown == 0 || alternative.is_some() {
                return false;
            }
            alternative = Some(0);
            i += 1;
            continue;
        }
        if ch == '"' || ch == '\'' {
            i = read_string(value, i, &mut String::new());
        } else {
            let end = content_token_end(value, i);
            let token = &lower_invariant(&value[i..end]);
            let known = match token.split_once('(') {
                None => alternative.is_none() && matches!(token.as_str(), "open-quote" | "close-quote" | "no-open-quote" | "no-close-quote"),
                Some(_) if !token.ends_with(')') => false,
                Some(("counter" | "counters", _)) => counter_reference(&value[i..end]).is_some(),
                Some((name, _)) => alternative.is_none() && (matches!(name, "url" | "src") || name.ends_with("image-set") || name.ends_with("gradient") || name.ends_with("cross-fade")),
            };
            if !known {
                return false;
            }
            i = end;
        }
        *alternative.as_mut().unwrap_or(&mut shown) += 1;
    }
    shown > 0 && alternative != Some(0)
}

/// What a `counter(name[, style])` or a `counters(name, "separator"[, style])` names: its counter, its separator (None
/// for the first) and its style as written; None when it is neither (Chromium has no `symbols()`).
fn counter_reference(token: &str) -> Option<(String, Option<String>, Option<String>)> {
    let open = token.find('(')?;
    let all = token[..open].eq_ignore_ascii_case("counters");
    let mut args = function_arguments(token, open).into_iter();
    let ident = |s: &String| !s.is_empty() && !s.starts_with(|c: char| c.is_ascii_digit()) && !s.contains(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '(' | ','));
    let name = args.next().filter(ident)?;
    let separator = match all {
        false => None,
        true => {
            let written = args.next().filter(|s| s.starts_with(['"', '\'']))?;
            let mut separator = String::new();
            if read_string(&written, 0, &mut separator) != written.len() {
                return None;
            }
            Some(separator)
        }
    };
    let style = args.next();
    if style.as_ref().is_some_and(|s| !ident(s)) || args.next().is_some() {
        return None;
    }
    Some((name, separator, style))
}

/// Where a token of a `content` value starting at `i` ends: at a space, a string or a slash outside its parentheses
/// (" "counter(x)"\a0 " is three); a string inside them is passed over whole.
pub(super) fn content_token_end(value: &str, i: usize) -> usize {
    let b = value.as_bytes();
    let mut end = i;
    let mut depth = 0;
    while end < b.len() {
        let c = value[end..].chars().next().unwrap();
        if depth == 0 && (c.is_whitespace() || matches!(c, '"' | '\'' | '/')) {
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

/// "name [integer]? ..." into its pairs (the integer defaulting to `fallback`, a math function rounded to one).
fn counter_pairs(value: Option<&str>, fallback: i32) -> Vec<(String, i32)> {
    let Some(value) = value else { return Vec::new() };
    let tokens = super::paint::tokens(value);
    // (An integer too large is the nearest there is, Blink's `ClampTo<int>`.)
    let too_large = |t: &str| {
        let digits = t.strip_prefix(['+', '-']).unwrap_or(t);
        (digits.len() > 9 && digits.bytes().all(|c| c.is_ascii_digit())).then_some(if t.starts_with('-') { i32::MIN } else { i32::MAX })
    };
    let math = |t: &str| if t.contains('(') { super::paint::z_index(&lower_invariant(t)) } else { None };
    let signed = |t: &str| signed(t).or_else(|| too_large(t)).or_else(|| math(t));
    let mut out = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let name = &tokens[i];
        if signed(name).is_some() {
            i += 1;
            continue;
        }
        let mut amount = fallback;
        if i + 1 < tokens.len() {
            if let Some(n) = signed(&tokens[i + 1]) {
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
        // (Blink's: a larger square than CSS Counter Styles 3's, U+25AA.)
        "square" => "■".into(),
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
pub(super) fn read_escape(value: &str, i: usize, text: &mut String) -> usize {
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
        let counter = |i: usize, value: i32| Counter { name: format!("c{}", i % 3), scope_end: i, maker: i, value, step: 1 };
        let mut counters: Vec<Counter> = (0..256).map(|i| counter(i, i as i32)).collect();
        let mut last = Rc::new(CountersNoted::empty());
        let mut was: Vec<Counter> = Vec::new();
        let mut noted: Vec<(Rc<CountersNoted>, Vec<Counter>)> = Vec::new();
        for step in 0..1000usize {
            match step % 50 {
                // A counter gone and another made (a list's end, the next one's start).
                7 => {
                    counters.pop();
                    counters.push(Counter { name: "list-item".into(), scope_end: 9000 + step, maker: 9000 + step, value: 0, step: -1 });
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
