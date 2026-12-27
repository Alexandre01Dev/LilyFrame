//! A view transition of the page (`document.startViewTransition`, CSS View Transitions 1): what the page showed kept as
//! pictures (draw lists), what it shows now drawn apart at each frame, and both drawn by the boxes of the transition
//! (`::view-transition-group()` and those in it), which the page's style sheets style and move.
//!
//! Its scripts' side (lilyframe-jsbridge's 0867-animations.js) leads it, a step at a time: `ask` for the pictures of what
//! the page shows, taken by the next frame (`Phase::Asked`), which is what shows while the page changes (`Held`); then
//! where its elements are now (`Changed`, `Seen`); then the boxes (`Shown`), until nothing of them moves (`end`). A page
//! that draws no frame, hidden, is never waited for: its scripts' side skips the transition.

use std::collections::HashMap;
use std::fmt::Write;

use lilyframe_compiler::compiler::view_transition::{Named, FROM, GIVEN, GROUP, GROUP_ANIMATION, PAIR, PICTURE};
use lilyframe_compiler::html::ElementId;

use crate::draw::{Corners, DrawList, Rect};
use super::{Host, View};

/// An element of the page a transition shows apart, and by what.
#[derive(Clone, Debug, PartialEq)]
struct Element {
    id: ElementId,
    node: usize,
    named: Named,
}

/// Where an element is: its box's size as laid out, and what puts such a box, turned about its middle as a group is, at
/// its place in the window.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
struct Place {
    width: f64,
    height: f64,
    transform: [f64; 6],
}

/// An element shown apart: its picture, its border box there.
struct Shown {
    of: Element,
    place: Place,
    picture: DrawList,
    at: Rect,
}

/// A box of the transition, for the page's tree (`LiveSite::show_view_transition`).
#[derive(Debug, Default, PartialEq)]
pub struct TransitionBox {
    /// Its pseudo-element (`::view-transition-old(hero)`), and the parts it is for the page's rules.
    pub id: String,
    pub parts: String,
    pub name: Option<String>,
    /// What the browser gives it, and what its animation starts from (`compiler::view_transition`).
    pub given: String,
    pub from: Option<String>,
    /// One that shows a picture: its size.
    pub picture: Option<(f64, f64)>,
    pub children: Vec<TransitionBox>,
}

impl TransitionBox {
    /// Its element's attributes.
    pub(crate) fn attributes(&self) -> Vec<(&'static str, String)> {
        let mut all = vec![("id", self.id.clone()), ("part", self.parts.clone()), (GIVEN, self.given.clone())];
        all.extend(self.name.clone().map(|name| ("name", name)));
        all.extend(self.from.clone().map(|from| (FROM, from)));
        if let Some((w, h)) = self.picture {
            all.extend([("width", w.to_string()), ("height", h.to_string())]);
        }
        all
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    /// The next frame takes the pictures of what it draws.
    Asked,
    /// The page as it was shows.
    Held,
    /// The next frame sees where the page's elements are now.
    Changed,
    Seen,
    /// The boxes show.
    Shown,
}

pub(crate) struct ViewTransition {
    phase: Phase,
    old: Vec<Shown>,
    new: Vec<Shown>,
    /// The page as it was last drawn, shown while its scripts change it.
    frame: Option<DrawList>,
    /// Whether something the boxes show is elsewhere, or of another size, than they were made for.
    moved: bool,
    /// The frames drawn with the boxes.
    frames: u32,
    /// Why it cannot go on, once known.
    refused: Option<&'static str>,
    /// The page's window as the pictures were taken.
    size: (f32, f32),
    /// The textures of the pictures kept, with what tells whether the host still has them.
    textures: Vec<(u32, u64)>,
}

/// The elements drawn apart by the frame being drawn (`View::draw_apart`).
#[derive(Default)]
pub(crate) struct Apart {
    elements: Vec<Element>,
    /// By their nodes: their places in `elements`.
    of: HashMap<usize, usize>,
    /// The root element's place in `elements`: all the page draws but the others and the transition's boxes.
    root: Option<usize>,
    /// The node of `::view-transition`.
    boxes: Option<usize>,
    /// The lists set aside, the innermost last, each with where the one drawn instead is of.
    outer: Vec<(DrawList, usize, Place, Rect)>,
    shown: Vec<Shown>,
}

impl Place {
    /// A box `w` × `h` drawn in `at` (`origin`: the window's corner there), through `matrix`.
    fn of((w, h): (f64, f64), at: Rect, matrix: &[f32; 6], origin: (f32, f32)) -> Place {
        let m = matrix.map(f64::from);
        let (sx, sy) = (if w > 0.0 { f64::from(at.w) / w } else { 1.0 }, if h > 0.0 { f64::from(at.h) / h } else { 1.0 });
        let (a, b, c, d) = (sx * m[0], sx * m[1], sy * m[2], sy * m[3]);
        let (x, y) = (f64::from(at.x), f64::from(at.y));
        let (e, f) = (x * m[0] + y * m[2] + m[4] - f64::from(origin.0), x * m[1] + y * m[3] + m[5] - f64::from(origin.1));
        // (About its middle, as `transform-origin` has it.)
        let (cx, cy) = (w / 2.0, h / 2.0);
        Place { width: w, height: h, transform: [a, b, c, d, a * cx + c * cy + e - cx, b * cx + d * cy + f - cy] }
    }

    fn declared(&self, backdrop: &str) -> String {
        let n = |v: f64| {
            let v = (v * 1e5).round() / 1e5;
            format!("{}", if v == 0.0 { 0.0 } else { v })
        };
        let m = self.transform.map(n).join(", ");
        format!("width: {}px; height: {}px; transform: matrix({m}); backdrop-filter: {backdrop}", n(self.width), n(self.height))
    }

    fn near(&self, other: &Place) -> bool {
        let close = |a: f64, b: f64| (a - b).abs() < 0.01;
        close(self.width, other.width) && close(self.height, other.height) && self.transform.iter().zip(&other.transform).all(|(a, b)| close(*a, *b))
    }
}

impl ViewTransition {
    fn asked() -> ViewTransition {
        ViewTransition { phase: Phase::Asked, old: Vec::new(), new: Vec::new(), frame: None, moved: false, frames: 0, refused: None, size: (0.0, 0.0), textures: Vec::new() }
    }

    /// Its boxes, from what was shown and what shows now: a group for each name, in the order they are painted.
    fn boxes(&self) -> TransitionBox {
        let find = |list: &[Shown], name: &str| list.iter().position(|s| s.of.named.name == name);
        let names = self.old.iter().map(|s| &s.of.named.name).chain(self.new.iter().map(|s| &s.of.named.name).filter(|name| find(&self.old, name).is_none()));
        let groups = names.map(|name| {
            let (old, new) = (find(&self.old, name).map(|i| &self.old[i]), find(&self.new, name).map(|i| &self.new[i]));
            let last = new.or(old).unwrap();
            let named = |kind: &str| {
                let classes: String = last.of.named.classes.split_ascii_whitespace().map(|c| format!(" .{c}")).collect();
                TransitionBox { id: format!("::view-transition-{kind}({name})"), parts: format!("::view-transition-{kind} * ={name}{classes}"), ..TransitionBox::default() }
            };
            let both = old.is_some() && new.is_some();
            let mut group = named("group");
            group.name = Some(name.clone());
            group.given = format!("{GROUP}; {}{}", last.of.named.style, last.place.declared(&last.of.named.backdrop));
            if let (Some(old), Some(_)) = (old, new) {
                let _ = write!(group.given, "; animation-name: {GROUP_ANIMATION}{name}");
                group.from = Some(old.place.declared(&old.of.named.backdrop));
            }
            let mut pair = named("image-pair");
            pair.given = format!("{PAIR}{}", if both { "; isolation: isolate" } else { "" });
            for (kind, shown, fade) in [("old", old, "out"), ("new", new, "in")] {
                let Some(shown) = shown else { continue };
                let mut one = named(kind);
                let lighter = if both { ", -ua-mix-blend-mode-plus-lighter" } else { "" };
                one.given = format!("{PICTURE}; animation-name: -ua-view-transition-fade-{fade}{lighter}");
                one.picture = Some((shown.place.width, shown.place.height));
                pair.children.push(one);
            }
            group.children.push(pair);
            group
        });
        TransitionBox {
            id: "::view-transition".into(),
            parts: "::view-transition".into(),
            given: "position: fixed; inset: 0".into(),
            children: groups.collect(),
            ..TransitionBox::default()
        }
    }
}

impl View {
    /// A view transition asked for by the page's scripts: the next frame keeps what it draws.
    pub fn ask_view_transition(&mut self) {
        self.end_view_transition();
        self.transition = Some(Box::new(ViewTransition::asked()));
        self.wake_now();
    }

    /// Where the transition is, for the page's scripts: `wait` for the next frame, or done with what was asked (`ready`), or
    /// why it cannot go on.
    pub fn view_transition_state(&self) -> &'static str {
        match self.transition.as_deref() {
            None => "none",
            Some(ViewTransition { refused: Some(why), .. }) => why,
            Some(t) if matches!(t.phase, Phase::Asked | Phase::Changed) => "wait",
            Some(_) => "ready",
        }
    }

    /// The page is changed: the next frame sees where its elements are, the page as it was still showing.
    pub fn view_transition_changed(&mut self) {
        if let Some(t) = self.transition.as_deref_mut() {
            t.phase = Phase::Changed;
        }
        self.wake_now();
    }

    /// The boxes that show from now on; None when there is none to show.
    pub fn show_view_transition(&mut self) -> Option<TransitionBox> {
        let t = self.transition.as_deref_mut().filter(|t| t.refused.is_none())?;
        t.phase = Phase::Shown;
        t.frame = None;
        self.wake_now();
        Some(self.transition.as_deref()?.boxes())
    }

    /// The boxes again, once something they show is elsewhere or of another size; None as long as they stand.
    pub fn view_transition_moved(&mut self) -> Option<TransitionBox> {
        let t = self.transition.as_deref_mut()?;
        std::mem::take(&mut t.moved).then(|| t.boxes())
    }

    /// Whether something of the transition's boxes still moves, or is to: an animation of theirs, the page's or its scripts'.
    pub fn view_transition_runs(&mut self) -> bool {
        // (They begin with the first frame that has the boxes: one more is drawn, whatever moves.)
        if self.transition.as_deref().is_some_and(|t| t.phase == Phase::Shown && t.frames < 2) {
            self.wake_now();
            return true;
        }
        let Some(boxes) = self.transition_boxes() else { return false };
        let boxes = boxes..=self.page.subtree_end(boxes);
        self.animations.runs_in(&boxes) || self.transitions.runs_in(&boxes)
    }

    /// The transition over: its pictures let go at once, the page drawn as ever.
    pub fn end_view_transition(&mut self) {
        if self.transition.take().is_none() {
            return;
        }
        for node in self.page.nodes.iter_mut().filter(|node| node.apart) {
            node.apart = false;
        }
        self.plan_again();
        self.wake_now();
    }

    /// The node of a box of the transition, by its pseudo-element (without its colons).
    pub fn transition_box(&self, pseudo: &str) -> Option<usize> {
        let boxes = self.transition_boxes()?;
        (boxes..=self.page.subtree_end(boxes)).find(|&n| self.page.nodes[n].name.as_deref().and_then(|name| name.strip_prefix("::")) == Some(pseudo))
    }

    /// The page's order of painting made again: other elements are layers of their own.
    fn plan_again(&mut self) {
        if let Some(plan) = self.plan.as_mut() {
            plan.valid = false;
        }
    }

    /// The node of the page's root element.
    fn root_element(&self) -> Option<usize> {
        self.page.nodes[self.page.root()].children.first().copied()
    }

    /// The node of `::view-transition`.
    fn transition_boxes(&self) -> Option<usize> {
        self.page.nodes.iter().rposition(|n| n.name.as_deref() == Some("::view-transition"))
    }

    /// The page's picture while a transition of it is on.
    pub(crate) fn paint_transition(&mut self, host: &mut dyn Host, list: &mut DrawList, bounds: Rect, pixel_scale: f32) {
        let Some(mut t) = self.transition.take() else { return };
        let size = (bounds.w, bounds.h);
        if t.phase != Phase::Asked && t.size != size {
            t.refused = Some("resized");
        }
        if self.scroll_x != 0.0 || self.pinch.magnified() {
            // (What is drawn is moved once it is: the lists apart are not.)
            t.refused = Some("moved aside");
        }
        match t.phase {
            Phase::Asked => {
                let mut page = list.beside();
                self.paint_page(host, &mut page, bounds, pixel_scale);
                list.append_zoomed(page.clone(), 1.0, (0.0, 0.0));
                t.textures = self.painted.textures().collect();
                let mut apart = list.beside();
                match self.draw_apart(host, &mut apart, bounds, pixel_scale) {
                    Ok(shown) => (t.old, t.frame) = (shown, Some(page)),
                    Err(why) => t.refused = Some(why),
                }
                (t.phase, t.size) = (Phase::Held, size);
            }
            Phase::Changed => {
                let mut apart = list.beside();
                match self.draw_apart(host, &mut apart, bounds, pixel_scale) {
                    Ok(shown) => t.new = shown,
                    Err(why) => t.refused = Some(why),
                }
                t.phase = Phase::Seen;
            }
            _ => {}
        }
        for &(texture, stays) in &t.textures {
            host.image_again(texture, stays);
        }
        if t.phase == Phase::Shown {
            // (What the boxes draw reads the pictures: `paint_transition_picture`.)
            self.transition = Some(t);
            let shown = self.draw_apart(host, list, bounds, pixel_scale);
            if let (Ok(shown), Some(t)) = (shown, self.transition.as_deref_mut()) {
                t.moved |= shown.len() != t.new.len() || shown.iter().zip(&t.new).any(|(a, b)| a.of.named != b.of.named || !a.place.near(&b.place));
                t.new = shown;
                t.frames += 1;
            }
            return;
        }
        if let Some(page) = t.frame.as_ref().filter(|_| !matches!(t.phase, Phase::Asked)) {
            list.append_zoomed(page.clone(), 1.0, (0.0, 0.0));
        }
        self.transition = Some(t);
    }

    /// The page painted with the elements a transition shows apart each in a list of its own, less those in it, which are
    /// apart too; on `list`, what is left: the page itself when its root element is not among them, and the boxes.
    fn draw_apart(&mut self, host: &mut dyn Host, list: &mut DrawList, bounds: Rect, pixel_scale: f32) -> Result<Vec<Shown>, &'static str> {
        let mut elements: Vec<Element> = Vec::new();
        let mut of = HashMap::new();
        if let Some(live) = self.page.live_mut() {
            // (Those it showed in the frame before go by what they did.)
            let known = self.transition.as_deref().map(|t| &t.new[..]).unwrap_or_default();
            for (id, node) in live.view_transitions() {
                let before = known.iter().find(|s| s.of.id == id).map(|s| s.of.named.clone());
                let Some(named) = before.or_else(|| live.view_transition_of(id)) else { continue };
                if elements.iter().any(|other| other.named.name == named.name) {
                    return Err("named twice");
                }
                of.insert(node, elements.len());
                elements.push(Element { id, node, named });
            }
        }
        let root = self.root_element().and_then(|n| of.remove(&n));
        let boxes = self.transition_boxes();
        let mut changed = false;
        for (n, node) in self.page.nodes.iter_mut().enumerate() {
            let apart = of.contains_key(&n) || Some(n) == boxes;
            if node.apart != apart {
                (node.apart, changed) = (apart, true);
            }
        }
        if changed {
            self.plan_again();
        }
        self.apart = Some(Box::new(Apart { elements, of, root, boxes, ..Apart::default() }));
        self.paint_page(host, list, bounds, pixel_scale);
        let apart = self.apart.take().map(|a| *a).unwrap_or_default();
        let mut shown = apart.shown;
        // (In the order of the tree: the root element's is painted under the others.)
        shown.sort_by_key(|s| s.of.node);
        Ok(shown)
    }

    /// A page's painting begins: into the root element's own list when it is shown apart.
    pub(crate) fn begin_apart(&mut self, list: &mut DrawList, bounds: Rect) {
        let Some(apart) = self.apart.as_deref_mut() else { return };
        let Some(root) = apart.root else { return };
        let place = Place { width: f64::from(bounds.w), height: f64::from(bounds.h), transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] };
        let own = list.beside();
        apart.outer.push((std::mem::replace(list, own), root, place, bounds));
    }

    /// The element `n`'s own layer begins (`end`: ends): whether nothing else is to be done of it, as it is one for the
    /// transition alone.
    pub(crate) fn turn_apart(&mut self, list: &mut DrawList, n: usize, end: bool, matrices: usize, bounds: Rect) {
        let Some(mut apart) = self.apart.take() else { return };
        if apart.boxes == Some(n) {
            // The boxes, painted last, over all the page.
            if !end {
                apart.close(list);
            }
        } else if let Some(&at) = apart.of.get(&n) {
            if end {
                apart.close(list);
            } else {
                let laid = self.settled_box(n);
                let size = laid.map_or((0.0, 0.0), |b| (b.width, b.height));
                let origin = (bounds.x, bounds.y + self.shift(Some(n)));
                // (As its layers are: `paint_page`.)
                let drawn = if matrices > 0 { None } else { self.drawn_offset(n) };
                let rect = match (drawn, laid) {
                    (Some((x, y, w, h)), _) => Rect::new(origin.0 + x, origin.1 + y, w, h),
                    (None, Some(b)) => Rect::new(origin.0 + b.x as f32, origin.1 + b.y as f32, b.width as f32, b.height as f32),
                    (None, None) => Rect::default(),
                };
                let matrix = (list.matrix_now() as usize).checked_sub(1).and_then(|m| list.matrices.get(m)).copied().unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
                let place = Place::of(size, rect, &matrix, (bounds.x, bounds.y));
                let own = list.beside();
                apart.outer.push((std::mem::replace(list, own), at, place, rect));
            }
        }
        self.apart = Some(apart);
    }

    /// The page painted: the root element's own list closed, when no box closed it.
    pub(crate) fn end_apart(&mut self, list: &mut DrawList) {
        let Some(apart) = self.apart.as_deref_mut() else { return };
        while !apart.outer.is_empty() {
            apart.close(list);
        }
    }

    /// What a box of the transition shows (`::view-transition-old()`, `::view-transition-new()`), in its content box; whether
    /// it is one.
    pub(crate) fn paint_transition_picture(&self, list: &mut DrawList, n: usize, border: Rect, radii: Corners, scale: f32) -> bool {
        let Some(t) = self.transition.as_deref() else { return false };
        let Some(name) = self.page.nodes[n].name.as_deref() else { return false };
        let of = |start: &str| name.strip_prefix(start).and_then(|rest| rest.strip_suffix(')'));
        let shown = match (of("::view-transition-old("), of("::view-transition-new(")) {
            (Some(name), _) => t.old.iter().find(|s| s.of.named.name == name),
            (_, Some(name)) => match self.apart.as_deref() {
                Some(apart) => apart.shown.iter().find(|s| s.of.named.name == name),
                None => t.new.iter().find(|s| s.of.named.name == name),
            },
            _ => return false,
        };
        let Some(shown) = shown else { return true };
        let area = self.content_box(border, n);
        if area.w <= 0.0 || area.h <= 0.0 || shown.at.w <= 0.0 || shown.at.h <= 0.0 {
            return true;
        }
        // (What passes its box, a shadow or a picture that covers it, shows unless its `overflow` cuts it.)
        let cut = self.page.nodes[n].style.clips().then(|| list.push_rounded_clip(area, radii, scale));
        let area = self.fitted(n, area, (shown.at.w, shown.at.h));
        let (sx, sy) = (area.w / shown.at.w, area.h / shown.at.h);
        // (Alike both ways within a hair: a height that follows a width.)
        let sy = if (sy / sx - 1.0).abs() < 1e-3 { sx } else { sy };
        list.append_drawn(&shown.picture, [sx, 0.0, 0.0, sy, area.x - shown.at.x * sx, area.y - shown.at.y * sy]);
        if let Some(rounded) = cut {
            list.pop_rounded_clip(rounded);
        }
        true
    }

    /// Where a picture of this size goes in the box `area` of `n`, by its `object-fit` and its `object-position`.
    fn fitted(&self, n: usize, area: Rect, (w, h): (f32, f32)) -> Rect {
        let same = ((area.w / area.h) / (w / h) - 1.0).abs() < 1e-3;
        let Some((size, position)) = self.page.live().filter(|_| !same).and_then(|live| live.picture_fit(n)).filter(|fit| fit.0 != "100% 100%") else {
            return area;
        };
        let (fw, fh) = crate::paint::image_size(size, area, w, h);
        let (x, y) = crate::paint::image_position(position, area, fw, fh);
        Rect::new(x, y, fw, fh)
    }
}

impl Apart {
    /// The list being drawn is done: what it was of is kept, the one set aside is drawn again.
    fn close(&mut self, list: &mut DrawList) {
        let Some((outer, at, place, rect)) = self.outer.pop() else { return };
        list.close_masks();
        let picture = std::mem::replace(list, outer);
        list.takes_budgets(&picture);
        self.shown.push(Shown { of: self.elements[at].clone(), place, picture, at: rect });
    }
}
