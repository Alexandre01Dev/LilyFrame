//! Transitions and animations while they run (the C# host's LilyTransitionRunner and LilyAnimationRunner), on the page's
//! nodes by index: each frame gives the nodes they move their values of that moment (background, border and text
//! colours, the transformation; an animated opacity applied to everything inside its element), which the view sends
//! to the core. Their specs come compiled (`lilyframe_compiler::motion`, the bundle's TRANSITIONS and ANIMATIONS).

use std::collections::{HashMap, HashSet};

use lilyframe_compiler::motion::{field as afield, mix, Animation, Easing, Fill, Keyframe, TransitionSpec};
use lilyframe_compiler::ui::UiTransform;

use crate::page::Page;
use crate::style::{field, Style};

/// A node's values before a change: what a transition starts from (`page::Changed::before`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Values {
    pub rgba: u32,
    pub border_rgba: u32,
    pub text_rgba: u32,
    pub transform: [f64; 10],
}

impl Values {
    pub fn of(style: &Style, text_rgba: u32) -> Values {
        Values { rgba: style.rgba(), border_rgba: style.border_rgba(), text_rgba, transform: style.transform() }
    }
}

/// The fields a transition moves: a text leaf's colour is its text style's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Rgba,
    BorderRgba,
    TextRgba,
    Transform,
}

const KINDS: [Kind; 4] = [Kind::Rgba, Kind::BorderRgba, Kind::TextRgba, Kind::Transform];

/// A field's value: a colour (packed RGBA) or a transformation.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Value {
    rgba: u32,
    transform: [f64; 10],
}

fn ui(t: &[f64; 10]) -> UiTransform {
    UiTransform::new(t[0], t[1], t[2], t[3], t[4], t[5], t[6], t[7], t[8], t[9])
}

fn raw(t: &UiTransform) -> [f64; 10] {
    [t.a, t.b, t.c, t.d, t.e, t.f, t.ew, t.fw, t.eh, t.fh]
}

/// None as the core's default (all zero): the identity reads as none too.
fn canonical(t: [f64; 10]) -> [f64; 10] {
    if ui(&t).is_none() { [0.0; 10] } else { t }
}

fn of(kind: Kind, v: &Values) -> Value {
    match kind {
        Kind::Rgba => Value { rgba: v.rgba, transform: [0.0; 10] },
        Kind::BorderRgba => Value { rgba: v.border_rgba, transform: [0.0; 10] },
        Kind::TextRgba => Value { rgba: v.text_rgba, transform: [0.0; 10] },
        Kind::Transform => Value { rgba: 0, transform: canonical(v.transform) },
    }
}

fn with(v: &mut Values, kind: Kind, value: Value) {
    match kind {
        Kind::Rgba => v.rgba = value.rgba,
        Kind::BorderRgba => v.border_rgba = value.rgba,
        Kind::TextRgba => v.text_rgba = value.rgba,
        Kind::Transform => v.transform = value.transform,
    }
}

/// Whether the core draws two transformations differently (document ABI 36): one that only moves and scales along the
/// axes through it, any other as none (still a stacking context, as every transformed box). A rotation going on is
/// written to the node but not sent to the core: nothing it draws changes.
pub fn drawn_differently(a: &[f64; 10], b: &[f64; 10]) -> bool {
    let (ua, ub) = (ui(a), ui(b));
    let shown = |t: &UiTransform| !t.is_none() && t.axis_aligned();
    if shown(&ua) || shown(&ub) {
        return a != b;
    }
    ua.is_none() != ub.is_none()
}

fn field_of(kind: Kind) -> u32 {
    match kind {
        Kind::Rgba => field::RGBA,
        Kind::BorderRgba => field::BORDER_RGBA,
        Kind::TextRgba => field::TEXT_RGBA,
        Kind::Transform => field::POSITION,
    }
}

/// Between two values at an eased progress: colours in premultiplied sRGB, transformations number by number.
fn interpolate(kind: Kind, from: Value, to: Value, p: f64) -> Value {
    if kind == Kind::Transform {
        let t = lilyframe_compiler::motion::interpolate_transform(&ui(&from.transform), &ui(&to.transform), p);
        return Value { rgba: 0, transform: canonical(raw(&t)) };
    }
    Value { rgba: mix(from.rgba, to.rgba, p), transform: [0.0; 10] }
}

/// The transition of an element for a field: by its CSS property, or `opacity` for the colours (folded in); the last
/// one naming the property wins (§2.1).
fn spec(specs: &[TransitionSpec], kind: Kind, text_leaf: bool) -> Option<&TransitionSpec> {
    let names: &[&str] = match kind {
        Kind::Rgba if !text_leaf => &["background-color", "background", "opacity"],
        Kind::BorderRgba if !text_leaf => &["border-color", "border", "border-top-color", "border-left-color", "opacity"],
        Kind::TextRgba => &["color", "opacity"],
        Kind::Transform if !text_leaf => &["transform", "translate", "rotate", "scale"],
        _ => &[],
    };
    specs.iter().rev().find(|s| s.property == "all" || names.contains(&s.property.as_str()))
}

struct Running {
    node: usize,
    kind: Kind,
    from: Value,
    to: Value,
    start: f64,
    duration: f64,
    easing: Easing,
    // §3.1: where it started from (a reversed transition goes back to it), and its shortening factor.
    reversing_start: Value,
    shortening: f64,
}

impl Running {
    fn at(&self, now: f64) -> Value {
        let progress = if self.duration <= 0.0 { 1.0 } else { ((now - self.start) / self.duration).clamp(0.0, 1.0) };
        interpolate(self.kind, self.from, self.to, self.easing.at(progress))
    }
}

/// The transitions of a page while they run (CSS Transitions 1 §3).
#[derive(Default)]
pub struct Transitions {
    running: Vec<Running>,
}

impl Transitions {
    /// Whether a transition runs: the window must be drawn again.
    pub fn active(&self) -> bool {
        !self.running.is_empty()
    }

    /// The page's nodes numbered again (its scripts changed its tree): each transition follows its node; those of the
    /// nodes taken out end.
    pub fn renumber(&mut self, place: &dyn Fn(usize) -> Option<usize>) {
        self.running.retain_mut(|r| match place(r.node) {
            Some(n) => {
                r.node = n;
                true
            }
            None => false,
        });
    }

    /// Whether one moves this node.
    pub fn moves(&self, node: usize) -> bool {
        self.running.iter().any(|r| r.node == node)
    }

    fn find(&self, node: usize, kind: Kind) -> Option<usize> {
        self.running.iter().position(|r| r.node == node && r.kind == kind)
    }

    fn remove(&mut self, node: usize, kind: Kind) {
        self.running.retain(|r| !(r.node == node && r.kind == kind));
    }

    /// A node going from `current` to `target` (a state, or anything restyling it): the values to give it now, its
    /// transitioned fields where they are at this moment (the transitions started or retargeted to the target), the
    /// others at the target. `specs` are the after-change style's transitions (its parent's for a text leaf).
    pub fn intercept(&mut self, now: f64, node: usize, specs: Option<&[TransitionSpec]>, text_leaf: bool, current: &Values, target: &Values) -> Values {
        self.intercept_only(now, node, specs, text_leaf, current, target, None)
    }

    /// A text leaf's colour going from `current` to `target`: its colour at this moment.
    pub fn intercept_text(&mut self, now: f64, leaf: usize, specs: Option<&[TransitionSpec]>, current: u32, target: u32) -> u32 {
        let (c, t) = (Values { text_rgba: current, ..Values::default() }, Values { text_rgba: target, ..Values::default() });
        self.intercept_only(now, leaf, specs, true, &c, &t, Some(Kind::TextRgba)).text_rgba
    }

    #[allow(clippy::too_many_arguments)]
    fn intercept_only(
        &mut self,
        now: f64,
        node: usize,
        specs: Option<&[TransitionSpec]>,
        text_leaf: bool,
        current: &Values,
        target: &Values,
        only: Option<Kind>,
    ) -> Values {
        let mut shown = *target;
        let Some(specs) = specs.filter(|s| !s.is_empty()) else {
            match only {
                Some(kind) => self.remove(node, kind),
                None => self.running.retain(|r| !(r.node == node && r.kind != Kind::TextRgba)),
            }
            return shown;
        };
        for kind in KINDS {
            // A text leaf's colour is its text style's (intercept_text); its own style carries none of these.
            if match only {
                Some(single) => kind != single,
                None => kind == Kind::TextRgba,
            } {
                continue;
            }
            let old = self.find(node, kind);
            let from = match old {
                Some(i) => self.running[i].at(now),
                None => of(kind, current),
            };
            let to = of(kind, target);
            if from == to && old.is_none() {
                continue;
            }
            let Some(spec) = spec(specs, kind, text_leaf) else {
                self.remove(node, kind);
                continue;
            };
            if let Some(i) = old
                && self.running[i].to == to
            {
                // Already going there (§3: a running transition to the same value goes on).
                with(&mut shown, kind, from);
                continue;
            }
            let (mut duration, mut delay, mut shortening, mut reversing_start) = (spec.duration, spec.delay, 1.0, from);
            // Back towards where the running one started (§3.1): as long as the way back took to come, no longer.
            if let Some(i) = old
                && self.running[i].reversing_start == to
            {
                let r = &self.running[i];
                let progress = ((now - r.start) / r.duration).clamp(0.0, 1.0);
                let output = r.easing.at(progress);
                shortening = (output * r.shortening + (1.0 - r.shortening)).abs().clamp(0.0, 1.0);
                duration *= shortening;
                if delay < 0.0 {
                    delay *= shortening;
                }
                reversing_start = r.to;
            }
            self.remove(node, kind);
            if duration <= 0.0 || from == to {
                continue;
            }
            self.running.push(Running { node, kind, from, to, start: now + delay, duration, easing: spec.easing.clone(), reversing_start, shortening });
            with(&mut shown, kind, from);
        }
        shown
    }

    /// The values of this moment given to the nodes the transitions move (their styles; a text leaf's colour on its
    /// text style); returns each node changed with the fields to send. Ended transitions are done.
    pub fn advance(&mut self, now: f64, page: &mut Page) -> Vec<(usize, u32)> {
        let mut fields: HashMap<usize, u32> = HashMap::new();
        let mut i = self.running.len();
        while i > 0 {
            i -= 1;
            let r = &self.running[i];
            let progress = if r.duration <= 0.0 { 1.0 } else { ((now - r.start) / r.duration).clamp(0.0, 1.0) };
            let value = if progress >= 1.0 { r.to } else { r.at(now) };
            let (node, kind) = (r.node, r.kind);
            if node < page.nodes.len() {
                let n = &mut page.nodes[node];
                if kind == Kind::TextRgba {
                    if n.text_style.rgba != value.rgba {
                        n.text_style.rgba = value.rgba;
                        *fields.entry(node).or_default() |= field::TEXT_RGBA;
                    }
                } else {
                    let mut v = Values::of(&n.style, 0);
                    let before = v;
                    with(&mut v, kind, value);
                    if v != before {
                        write(&mut n.style, &v);
                        if kind != Kind::Transform || drawn_differently(&before.transform, &v.transform) {
                            *fields.entry(node).or_default() |= field_of(kind);
                        }
                    }
                }
            }
            if progress >= 1.0 {
                self.running.remove(i);
            }
        }
        let mut out: Vec<(usize, u32)> = fields.into_iter().collect();
        out.sort_unstable();
        out
    }
}

/// A node's colours and transformation written into its (shared) style.
pub fn write(style: &mut crate::style::SharedStyle, v: &Values) {
    let s: &mut Style = style;
    s.set_rgba(v.rgba);
    s.set_border_rgba(v.border_rgba);
    s.set_transform(&v.transform);
}

/// A colour with its alpha multiplied by `factor`.
fn faded(rgba: u32, factor: f64) -> u32 {
    if factor >= 1.0 {
        return rgba;
    }
    (rgba & 0xFFFF_FF00) | ((rgba & 0xFF) as f64 * factor).round_ties_even().clamp(0.0, 255.0) as u32
}

struct Playing {
    node: usize,
    animation: usize,
    start: f64,
}

/// A node an animation writes to: its own values (what the page and its states give it, noted again whenever they differ
/// from what this last wrote) and what this last wrote; this frame's values before the opacity factor.
#[derive(Default)]
struct Held {
    own: Values,
    written: Values,
    has_written: bool,
    now: Values,
    factor: f64,
}

/// A page's animations while they run (CSS Animations 1).
#[derive(Default)]
pub struct Animations {
    playing: Vec<Playing>,
    filled: Vec<Playing>,
    held: HashMap<usize, Held>,
}

impl Animations {
    /// Whether an animation still changes something, or has its end to write.
    pub fn active(&self) -> bool {
        !self.playing.is_empty()
    }

    /// The page's nodes numbered again (its scripts changed its tree): each animation follows its node, those of the
    /// nodes taken out end; the nodes in `fresh` (new, or styled again) start theirs now.
    pub fn renumber(&mut self, place: &dyn Fn(usize) -> Option<usize>, now: f64, page: &Page, fresh: &HashSet<usize>) {
        for list in [&mut self.playing, &mut self.filled] {
            list.retain_mut(|p| match place(p.node) {
                Some(n) if !fresh.contains(&n) => {
                    p.node = n;
                    true
                }
                _ => false,
            });
        }
        self.held = std::mem::take(&mut self.held).into_iter().filter_map(|(n, h)| place(n).filter(|m| !fresh.contains(m)).map(|m| (m, h))).collect();
        let mut fresh: Vec<usize> = fresh.iter().copied().collect();
        fresh.sort_unstable();
        for n in fresh {
            let Some(animations) = page.nodes.get(n).and_then(|node| node.motion.as_ref()).and_then(|m| m.animations.as_ref()) else { continue };
            for (i, a) in animations.iter().enumerate() {
                if !a.paused {
                    self.playing.push(Playing { node: n, animation: i, start: now });
                }
            }
        }
    }

    /// The animations of a page's nodes, started now (a page shown, its elements styled).
    pub fn start(&mut self, now: f64, page: &Page) {
        for (n, node) in page.nodes.iter().enumerate() {
            let Some(animations) = node.motion.as_ref().and_then(|m| m.animations.as_ref()) else { continue };
            for (i, a) in animations.iter().enumerate() {
                if !a.paused {
                    self.playing.push(Playing { node: n, animation: i, start: now });
                }
            }
        }
    }

    /// The values of this moment given to the animated nodes (and, for opacity, to everything inside them); returns the
    /// nodes changed with the fields to send. An animation that ended gives its nodes their own values back, or its last
    /// keyframe's with a forwards fill, and is done.
    pub fn advance(&mut self, now: f64, page: &mut Page) -> Vec<(usize, u32)> {
        let mut changed = Vec::new();
        if self.playing.is_empty() {
            return changed;
        }
        let mut touched: HashSet<usize> = HashSet::new();
        let mut order: Vec<usize> = Vec::new();
        fn hold<'a>(held: &'a mut HashMap<usize, Held>, touched: &mut HashSet<usize>, order: &mut Vec<usize>, page: &Page, n: usize) -> &'a mut Held {
            let h = held.entry(n).or_default();
            if touched.insert(n) {
                order.push(n);
                let node = &page.nodes[n];
                let text = if node.text.is_some() { node.text_style.rgba } else { 0 };
                let current = Values::of(&node.style, text);
                if !h.has_written || current.rgba != h.written.rgba {
                    h.own.rgba = current.rgba;
                }
                if !h.has_written || current.border_rgba != h.written.border_rgba {
                    h.own.border_rgba = current.border_rgba;
                }
                if !h.has_written || current.text_rgba != h.written.text_rgba {
                    h.own.text_rgba = current.text_rgba;
                }
                if !h.has_written || current.transform != h.written.transform {
                    h.own.transform = current.transform;
                }
                (h.now, h.factor) = (h.own, 1.0);
            }
            h
        }
        let animation = |page: &Page, p: &Playing| -> Option<Animation> {
            page.nodes.get(p.node)?.motion.as_ref()?.animations.as_ref()?.get(p.animation).cloned()
        };
        let mut i = self.playing.len();
        while i > 0 {
            i -= 1;
            let (node, start) = (self.playing[i].node, self.playing[i].start);
            let Some(a) = animation(page, &self.playing[i]) else {
                self.playing.remove(i);
                continue;
            };
            let time = now - start;
            let progress = a.progress(time);
            let ended = a.iterations != f64::INFINITY && time >= a.delay + a.duration * a.iterations;
            let at: Option<Keyframe> = progress.map(|p| a.at(p));
            {
                let h = hold(&mut self.held, &mut touched, &mut order, page, node);
                if let Some(k) = &at {
                    if a.fields & afield::RGBA != 0 {
                        h.now.rgba = k.rgba;
                    }
                    if a.fields & afield::BORDER_RGBA != 0 {
                        h.now.border_rgba = k.border_rgba;
                    }
                    if a.fields & afield::TRANSFORM != 0 {
                        h.now.transform = canonical(raw(&k.transform));
                    }
                }
            }
            let children: Vec<usize> = page.nodes[node].children.iter().copied().filter(|&c| page.nodes[c].text.is_some()).collect();
            if let Some(k) = &at
                && a.fields & afield::TEXT_RGBA != 0
            {
                for &c in &children {
                    hold(&mut self.held, &mut touched, &mut order, page, c).now.text_rgba = k.text_rgba;
                }
            }
            if a.fields & afield::OPACITY != 0 {
                // Everything inside the element, which was compiled at opacity 1: at the opacity of this moment, or at its
                // own once the animation has no effect.
                let own = page.nodes[node].motion.as_ref().and_then(|m| m.animated_opacity).unwrap_or(1.0);
                let opacity = at.as_ref().map_or(own, |k| k.opacity);
                for under in subtree(page, node) {
                    hold(&mut self.held, &mut touched, &mut order, page, under).factor *= opacity;
                }
            } else if a.fields & afield::TEXT_RGBA != 0 {
                for &c in &children {
                    hold(&mut self.held, &mut touched, &mut order, page, c);
                }
            }
            if ended {
                let p = self.playing.remove(i);
                // A forwards fill holds its end: written again under the others, as CSS keeps its effect.
                if matches!(a.fill, Fill::Forwards | Fill::Both) {
                    self.filled.push(p);
                }
            }
        }
        // The animations that ended filling forwards keep writing their end under the others.
        for p in &self.filled {
            if touched.contains(&p.node) {
                continue;
            }
            let Some(a) = animation(page, p) else { continue };
            let Some(end) = a.progress(now - p.start) else { continue };
            let k = a.at(end);
            {
                let h = hold(&mut self.held, &mut touched, &mut order, page, p.node);
                if a.fields & afield::RGBA != 0 {
                    h.now.rgba = k.rgba;
                }
                if a.fields & afield::BORDER_RGBA != 0 {
                    h.now.border_rgba = k.border_rgba;
                }
                if a.fields & afield::TRANSFORM != 0 {
                    h.now.transform = canonical(raw(&k.transform));
                }
            }
            if a.fields & afield::OPACITY != 0 {
                for under in subtree(page, p.node) {
                    hold(&mut self.held, &mut touched, &mut order, page, under).factor *= k.opacity;
                }
            }
        }
        for n in order {
            let h = self.held.get_mut(&n).expect("held");
            let (rgba, border) = (faded(h.now.rgba, h.factor), faded(h.now.border_rgba, h.factor));
            let node = &mut page.nodes[n];
            let mut f = 0u32;
            if node.text.is_some() {
                let text = faded(h.now.text_rgba, h.factor);
                if node.text_style.rgba != text {
                    node.text_style.rgba = text;
                    f |= field::TEXT_RGBA;
                }
                h.written.text_rgba = text;
            }
            let current = Values::of(&node.style, 0);
            let next = Values { rgba, border_rgba: border, text_rgba: 0, transform: h.now.transform };
            if next != current {
                f |= if next.rgba != current.rgba { field::RGBA } else { 0 }
                    | if next.border_rgba != current.border_rgba { field::BORDER_RGBA } else { 0 }
                    | if drawn_differently(&next.transform, &current.transform) { field::POSITION } else { 0 };
                write(&mut node.style, &next);
            }
            (h.written.rgba, h.written.border_rgba, h.written.transform, h.has_written) = (rgba, border, h.now.transform, true);
            if f != 0 {
                changed.push((n, f));
            }
        }
        // What no animation writes to any more is its own again (written above, this frame): forgotten.
        if self.playing.is_empty() {
            self.held.clear();
            self.filled.clear();
        }
        changed
    }
}

/// A node and every node under it.
fn subtree(page: &Page, n: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut stack = vec![n];
    while let Some(m) = stack.pop() {
        out.push(m);
        stack.extend(page.nodes[m].children.iter().rev().copied());
    }
    out
}
