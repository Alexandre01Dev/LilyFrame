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

use lilyframe_compiler::compiler::view_transition::{Named, CHILDREN, CHILDREN_ANIMATION, FRAME, FROM, GIVEN, GROUP, GROUP_ANIMATION, PAIR, PICTURE};
use lilyframe_compiler::html::ElementId;

use crate::draw::{Corners, DrawList, ItemKind, Rect};
use super::{Aside, Host, View};

/// An element of the page a transition shows apart, and by what.
#[derive(Clone, Debug, PartialEq)]
struct Element {
    id: ElementId,
    node: usize,
    named: Named,
    /// The name of the group its own is in (`CompiledPage::containing_groups`).
    within: Option<String>,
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
    /// A group's: the borders and the corners of its element, those of the box of the groups in it, for what asks of one it has not.
    pub frame: Option<String>,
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
        all.extend(self.frame.clone().map(|frame| (FRAME, frame)));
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
    /// It is from the page before this one, whose pictures its host keeps until it is over; its types, as the rules of this page
    /// give them (`@view-transition`), until its scripts' side takes it up.
    arriving: Option<String>,
    left: bool,
}

/// What a page that is left showed, for the one that takes its place (CSS View Transitions 2 §3).
pub struct Leaving {
    old: Vec<Shown>,
    frame: DrawList,
    size: (f32, f32),
    origin: String,
}

impl Leaving {
    /// The page as it was, in the window's list: `zoom` times larger, from `corner`.
    pub fn draw(&self, list: &mut DrawList, zoom: f32, corner: (f32, f32)) {
        list.append_zoomed(self.frame.clone(), zoom, corner);
    }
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
    /// The lists set aside, the innermost last, each with where the one drawn instead is of, and with what it has that stays when
    /// the page is moved aside.
    outer: Vec<(DrawList, usize, Place, Rect, Aside)>,
    /// What turns the content of each of them (its transformation and those around it), which its own list does not say.
    turned: Vec<[f32; 6]>,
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

    /// Its place in the box of the groups in the group of `outer`, whose borders are these (`Named::borders`).
    fn within(&self, outer: &Place, borders: &str) -> Place {
        // (From its box's own corner, as a matrix has it, and back about its middle.)
        let whole = |p: &Place| {
            let ([a, b, c, d, x, y], cx, cy) = (p.transform, p.width / 2.0, p.height / 2.0);
            [a, b, c, d, x + cx - a * cx - c * cy, y + cy - b * cx - d * cy]
        };
        let ([a, b, c, d, e, f], own) = (whole(outer), whole(self));
        let by = a * d - b * c;
        if by.abs() < 1e-9 {
            return *self;
        }
        let back = |x: f64, y: f64| ((d * x - c * y) / by, (a * y - b * x) / by);
        let ((m0, m1), (m2, m3), (x, y)) = (back(own[0], own[1]), back(own[2], own[3]), back(own[4] - e, own[5] - f));
        let width = |k: usize| borders.split_ascii_whitespace().nth(k).and_then(|w| w.strip_suffix("px")).and_then(|w| w.parse::<f64>().ok()).unwrap_or(0.0);
        let (cx, cy) = (self.width / 2.0, self.height / 2.0);
        let transform = [m0, m1, m2, m3, m0 * cx + m2 * cy + x - width(3) - cx, m1 * cx + m3 * cy + y - width(0) - cy];
        Place { transform, ..*self }
    }

    fn declared(&self, backdrop: &str) -> String {
        let n = |v: f64| {
            // (As fine as what a page reads of it, far down a long one too.)
            let v = (v * 1e8).round() / 1e8;
            format!("{}", if v == 0.0 { 0.0 } else { v })
        };
        let m = self.transform.map(n).join(", ");
        format!("width: {}px; height: {}px; transform: matrix({m}); backdrop-filter: {backdrop}", n(self.width), n(self.height))
    }

    /// Moved by `inner` in what transforms it, then by `outer` with that.
    fn moved(mut self, inner: (f64, f64), outer: (f64, f64)) -> Place {
        let [a, b, c, d, ..] = self.transform;
        self.transform[4] += a * inner.0 + c * inner.1 + outer.0;
        self.transform[5] += b * inner.0 + d * inner.1 + outer.1;
        self
    }

    fn near(&self, other: &Place) -> bool {
        let close = |a: f64, b: f64| (a - b).abs() < 0.01;
        close(self.width, other.width) && close(self.height, other.height) && self.transform.iter().zip(&other.transform).all(|(a, b)| close(*a, *b))
    }
}

impl ViewTransition {
    fn asked() -> ViewTransition {
        ViewTransition { phase: Phase::Asked, old: Vec::new(), new: Vec::new(), frame: None, moved: false, frames: 0, refused: None, size: (0.0, 0.0), textures: Vec::new(), arriving: None, left: false }
    }

    /// Its boxes, from what was shown and what shows now: a group for each name, in the order they are painted.
    fn boxes(&self) -> TransitionBox {
        let find = |list: &[Shown], name: &str| list.iter().position(|s| s.of.named.name == name);
        let names = self.old.iter().map(|s| &s.of.named.name).chain(self.new.iter().map(|s| &s.of.named.name).filter(|name| find(&self.old, name).is_none()));
        let both = |name: &str| (find(&self.old, name).map(|i| &self.old[i]), find(&self.new, name).map(|i| &self.new[i]));
        // (Each with the group it is in, as what shows now has it.)
        let mut groups: Vec<(&str, Option<&str>, Option<TransitionBox>)> = Vec::new();
        for name in names {
            let (old, new) = both(name);
            let last = new.or(old).unwrap();
            let named = |kind: &str| {
                let classes: String = last.of.named.classes.split_ascii_whitespace().map(|c| format!(" .{c}")).collect();
                TransitionBox { id: format!("::view-transition-{kind}({name})"), parts: format!("::view-transition-{kind} * ={name}{classes}"), ..TransitionBox::default() }
            };
            let outer = last.of.within.as_deref().map(|outer| (outer, both(outer))).filter(|(_, (old, new))| old.is_some() || new.is_some());
            // (Where it is in that one: as it was in it as it was, as it is in it as it is.)
            let placed = |shown: &Shown, of_old: bool| match outer {
                Some((_, (old, new))) => {
                    let outer = if of_old { old.or(new) } else { new.or(old) }.unwrap();
                    shown.place.within(&outer.place, &new.or(old).unwrap().of.named.borders)
                }
                None => shown.place,
            };
            let mut group = named("group");
            group.name = Some(name.clone());
            group.frame = Some(format!("border-width: {}{}", last.of.named.borders, last.of.named.corners));
            group.given = format!("{GROUP}; {}{}", last.of.named.style, placed(last, new.is_none()).declared(&last.of.named.backdrop));
            if let (Some(old), Some(_)) = (old, new) {
                let _ = write!(group.given, "; animation-name: {GROUP_ANIMATION}{name}");
                group.from = Some(placed(old, true).declared(&old.of.named.backdrop));
            }
            let mut pair = named("image-pair");
            pair.given = format!("{PAIR}{}", if old.is_some() && new.is_some() { "; isolation: isolate" } else { "" });
            for (kind, shown, fade) in [("old", old, "out"), ("new", new, "in")] {
                let Some(shown) = shown else { continue };
                let mut one = named(kind);
                let lighter = if old.is_some() && new.is_some() { ", -ua-mix-blend-mode-plus-lighter" } else { "" };
                one.given = format!("{PICTURE}; animation-name: -ua-view-transition-fade-{fade}{lighter}");
                one.picture = Some((shown.place.width, shown.place.height));
                pair.children.push(one);
            }
            group.children.push(pair);
            groups.push((name.as_str(), outer.map(|(outer, _)| outer), Some(group)));
        }
        // Each in the box of the groups of the one it is in, in their order.
        fn whole(t: &ViewTransition, k: usize, groups: &mut [(&str, Option<&str>, Option<TransitionBox>)]) -> TransitionBox {
            let mut group = groups[k].2.take().unwrap_or_default();
            let name = groups[k].0;
            let inside: Vec<usize> = (0..groups.len()).filter(|&i| groups[i].1 == Some(name)).collect();
            if !inside.is_empty() {
                let frame = |list: &[Shown]| {
                    let of = list.iter().find(|s| s.of.named.name == name);
                    of.map(|s| format!("border-width: {}{}", s.of.named.borders, s.of.named.corners))
                };
                let (old, new) = (frame(&t.old), frame(&t.new));
                let moves = if old.is_some() && new.is_some() { format!("; animation-name: {CHILDREN_ANIMATION}{name}") } else { String::new() };
                let from = old.clone().filter(|_| new.is_some());
                group.children.push(TransitionBox {
                    id: format!("::view-transition-group-children({name})"),
                    parts: group.parts.replacen("::view-transition-group", "::view-transition-group-children", 1),
                    given: format!("{CHILDREN}; {}{moves}", new.or(old).unwrap_or_default()),
                    from,
                    children: inside.into_iter().map(|i| whole(t, i, groups)).collect(),
                    ..TransitionBox::default()
                });
            }
            group
        }
        let top: Vec<usize> = (0..groups.len()).filter(|&i| groups[i].1.is_none()).collect();
        TransitionBox {
            id: "::view-transition".into(),
            parts: "::view-transition".into(),
            given: "position: fixed; inset: 0".into(),
            children: top.into_iter().map(|k| whole(self, k, &mut groups)).collect(),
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

    /// The pictures of what the page shows, as its host takes another in its place, drawn in `bounds`: None for a page whose
    /// rules give its navigations no transition, or that cannot show one.
    pub fn leave_with_pictures(&mut self, host: &mut dyn Host, bounds: Rect, scale: f32) -> Option<Leaving> {
        if self.origin.is_empty() || self.origin == "null" || self.page.live_mut()?.navigation_transition().is_none() {
            return None;
        }
        self.end_view_transition();
        self.transition = Some(Box::new(ViewTransition::asked()));
        let mut list = DrawList::new();
        self.frame(host, &mut list, bounds, scale).ok()?;
        let t = self.transition.take()?;
        let frame = t.frame.filter(|_| t.refused.is_none() && t.phase == Phase::Held)?;
        Some(Leaving { old: t.old, frame, size: t.size, origin: self.origin.clone() })
    }

    /// The page takes the place of one that left these pictures: they show until its scripts' side leads the transition on
    /// (`arrived`). False when it has none: another origin, or no rule of this page's for it.
    pub fn arrive(&mut self, leaving: Leaving) -> bool {
        let Some(types) = self.page.live_mut().and_then(|live| live.navigation_transition()).filter(|_| leaving.origin == self.origin) else { return false };
        let kept = ViewTransition { phase: Phase::Held, old: leaving.old, frame: Some(leaving.frame), size: leaving.size, arriving: Some(types), left: true, ..ViewTransition::asked() };
        self.transition = Some(Box::new(kept));
        true
    }

    /// Whether the page took the place of one whose pictures show, and its scripts' side leads their transition not yet.
    pub fn has_arrived(&self) -> bool {
        self.transition.as_deref().is_some_and(|t| t.arriving.is_some())
    }

    /// The types of the transition from the page before this one, once, for its scripts' side to lead it.
    pub fn view_transition_arrived(&mut self) -> Option<String> {
        self.transition.as_deref_mut()?.arriving.take()
    }

    /// Whether the boxes of the transition show.
    pub fn shows_transition(&self) -> bool {
        self.transition.as_deref().is_some_and(|t| t.phase == Phase::Shown)
    }

    /// Whether it shows pictures of the page before this one, which its host keeps until then.
    pub fn shows_left(&self) -> bool {
        self.transition.as_deref().is_some_and(|t| t.left)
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
        // (Before anything is drawn: what takes the place of one of them in this frame must find it still shown.)
        for &(texture, stays) in &t.textures {
            host.image_again(texture, stays);
        }
        match t.phase {
            Phase::Asked => {
                let mut page = list.beside();
                self.paint_page(host, &mut page, bounds, pixel_scale);
                list.append_zoomed(page.clone(), 1.0, (0.0, 0.0));
                t.textures = self.painted.textures().collect();
                // (Nor the page's own alone: a large svg in parts, or one drawn late, is asked for anew at each frame.)
                let drawn = page.items.iter().filter(|i| i.kind == ItemKind::Image).filter_map(|i| Some((i.texture, host.image_made(i.texture)?)));
                t.textures.extend(drawn);
                t.textures.sort_unstable();
                t.textures.dedup();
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
                elements.push(Element { id, node, named, within: None });
            }
            let within = live.containing_groups(&elements.iter().map(|e| (e.id, &e.named)).collect::<Vec<_>>());
            let names: Vec<_> = within.into_iter().map(|k| k.map(|k| elements[k].named.name.clone())).collect();
            for (element, name) in elements.iter_mut().zip(names) {
                element.within = name;
            }
        }
        let root = self.root_element().and_then(|n| of.remove(&n));
        let boxes = self.transition_boxes();
        let mut changed = false;
        for (n, node) in self.page.nodes.iter_mut().enumerate() {
            let apart = of.contains_key(&n) || Some(n) == boxes;
            // (Read before it is written: a node is given a box of its rare members at the first write.)
            if node.apart != apart {
                node.apart = apart;
                changed = true;
            }
        }
        if changed {
            self.plan_again();
        }
        self.apart = Some(Box::new(Apart { elements, of, root, boxes, ..Apart::default() }));
        self.paint_page(host, list, bounds, pixel_scale);
        let apart = self.apart.take().map(|a| *a).unwrap_or_default();
        let mut shown = apart.shown;
        // (Those out of the window, which nothing is drawn of, and those that draw nothing: where they are all the same.)
        for of in &apart.elements {
            if !shown.iter().any(|one| one.of.id == of.id) {
                shown.extend(self.unseen(of));
            }
        }
        // (In the order of the tree: the root element's is painted under the others.)
        shown.sort_by_key(|s| s.of.node);
        Ok(shown)
    }

    /// The place of the element of node `n`, laid out at `laid` and drawn in `rect` through `matrix`: on a whole pixel of the
    /// screen, as Chromium has it, with the outermost box it is in that a transformation draws, and in that one.
    fn whole_place(&self, n: usize, laid: Option<&crate::core::SceneItem>, rect: &mut Rect, matrix: &[f32; 6], origin: (f32, f32)) -> Place {
        let Some(b) = laid else { return Place::of((0.0, 0.0), *rect, matrix, origin) };
        let scale = self.doc.paint_scale();
        let whole = |v: f64| (v * scale).round() / scale - v;
        let transformed = std::iter::successors(Some(n), |&p| self.page.nodes[p].parent).filter(|&p| self.page.nodes[p].style.transformed()).last();
        match transformed.and_then(|outer| self.settled_box(outer)) {
            Some(o) => Place::of((b.width, b.height), *rect, matrix, origin).moved((whole(b.x - o.x), whole(b.y - o.y)), (whole(o.x), whole(o.y))),
            None => {
                (rect.x, rect.y) = (rect.x + whole(b.x) as f32, rect.y + whole(b.y) as f32);
                Place::of((b.width, b.height), *rect, matrix, origin)
            }
        }
    }

    /// Where an element shown apart is, without a picture, as its box and the transformations around it have it; None for one
    /// without a box.
    fn unseen(&self, of: &Element) -> Option<Shown> {
        let b = self.settled_box(of.node)?;
        let moved = self.moved_boxes();
        // (From the page's points to those it is laid out in, then back.)
        let laid = |x: f64, y: f64| self.laid_at(of.node, (x, y), &moved);
        const FAR: f64 = 1024.0;
        let (o, across, down) = (laid(0.0, 0.0), laid(FAR, 0.0), laid(0.0, FAR));
        let [a, b2, c, d] = [(across.0 - o.0) / FAR, (across.1 - o.1) / FAR, (down.0 - o.0) / FAR, (down.1 - o.1) / FAR];
        let by = a * d - b2 * c;
        if by.abs() < 1e-9 {
            return None;
        }
        let [a, b2, c, d] = [d / by, -b2 / by, -c / by, a / by];
        let matrix = [a, b2, c, d, -(a * o.0 + c * o.1), -(b2 * o.0 + d * o.1)].map(|v| v as f32);
        let fixed = self.is_fixed(of.node);
        let corner = if fixed { (0.0, 0.0) } else { (self.scroll_x, self.scroll_y) };
        let mut rect = Rect::new(b.x as f32, b.y as f32, b.width as f32, b.height as f32);
        let place = self.whole_place(of.node, Some(&b), &mut rect, &matrix, corner);
        Some(Shown { of: of.clone(), place, picture: DrawList::new(), at: rect })
    }

    /// A page's painting begins: into the root element's own list when it is shown apart.
    pub(crate) fn begin_apart(&mut self, list: &mut DrawList, bounds: Rect, aside: &mut Aside) {
        let Some(apart) = self.apart.as_deref_mut() else { return };
        let Some(root) = apart.root else { return };
        let place = Place { width: f64::from(bounds.w), height: f64::from(bounds.h), transform: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0] };
        let own = list.beside();
        let set = std::mem::replace(aside, Aside { by: aside.by, ..Aside::default() });
        apart.outer.push((std::mem::replace(list, own), root, place, bounds, set));
        apart.turned.push([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    }

    /// The element `n`'s own layer begins (`end`: ends): whether nothing else is to be done of it, as it is one for the
    /// transition alone.
    pub(crate) fn turn_apart(&mut self, list: &mut DrawList, n: usize, end: bool, matrices: usize, bounds: Rect, aside: &mut Aside) {
        let Some(mut apart) = self.apart.take() else { return };
        if apart.boxes == Some(n) {
            // The boxes, painted last, over all the page.
            if !end {
                apart.close(list, aside);
            }
        } else if let Some(&at) = apart.of.get(&n) {
            if end {
                apart.close(list, aside);
            } else {
                let laid = self.settled_box(n);
                let origin = (bounds.x, bounds.y + self.shift(Some(n)));
                // (As its layers are: `paint_page`.)
                let drawn = if matrices > 0 { None } else { self.drawn_offset(n) };
                let mut rect = match (drawn, laid) {
                    (Some((x, y, w, h)), _) => Rect::new(origin.0 + x, origin.1 + y, w, h),
                    (None, Some(b)) => Rect::new(origin.0 + b.x as f32, origin.1 + b.y as f32, b.width as f32, b.height as f32),
                    (None, None) => Rect::default(),
                };
                let matrix = (list.matrix_now() as usize).checked_sub(1).and_then(|m| list.matrices.get(m)).copied().unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
                // (In one shown apart too, whose list begins with none: this one's, then that one's.)
                let matrix = apart.turned.last().map_or(matrix, |outer| {
                    let ([a, b, c, d, e, f], [p, q, r, s, t, u]) = (*outer, matrix);
                    [a * p + c * q, b * p + d * q, a * r + c * s, b * r + d * s, a * t + c * u + e, b * t + d * u + f]
                });
                // (Where it is once the page scrolled sideways is moved, as its list is.)
                let by = if self.is_fixed(n) { 0.0 } else { aside.by };
                let place = self.whole_place(n, laid.as_ref(), &mut rect, &matrix, (bounds.x + by, bounds.y));
                let own = list.beside();
                let set = std::mem::replace(aside, Aside { by: aside.by, ..Aside::default() });
                apart.outer.push((std::mem::replace(list, own), at, place, Rect::new(rect.x - by, rect.y, rect.w, rect.h), set));
                apart.turned.push(matrix);
            }
        }
        self.apart = Some(apart);
    }

    /// The page painted: the root element's own list closed, when no box closed it.
    pub(crate) fn end_apart(&mut self, list: &mut DrawList, aside: &mut Aside) {
        let Some(apart) = self.apart.as_deref_mut() else { return };
        while !apart.outer.is_empty() {
            apart.close(list, aside);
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
    fn close(&mut self, list: &mut DrawList, aside: &mut Aside) {
        let Some((outer, at, place, rect, set)) = self.outer.pop() else { return };
        self.turned.pop();
        list.close_masks();
        std::mem::replace(aside, set).moved(list);
        let picture = std::mem::replace(list, outer);
        list.takes_budgets(&picture);
        self.shown.push(Shown { of: self.elements[at].clone(), place, picture, at: rect });
    }
}
