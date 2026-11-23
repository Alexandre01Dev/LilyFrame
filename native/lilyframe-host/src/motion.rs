//! Transitions and animations while they run (the C# host's LilyTransitionRunner, LilyAnimationRunner and LilyCssEvents),
//! on the page's nodes by index: each frame gives the nodes they move their values of that moment (background, border and
//! text colours, the transformation, the lengths: sizes, padding, margins, insets, gaps, border widths, radii; an animated
//! opacity applied to everything inside its element), which the view sends to the core, and queues their events
//! (`animationstart`… `transitionend`) for the page's scripts. Their specs come compiled (`lilyframe_compiler::motion`,
//! the bundle's TRANSITIONS and ANIMATIONS).

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use lilyframe_compiler::motion::{
    field as afield, interpolable, interpolate_transform, length, length_field, length_property, lengths_of, mix, mix_length, Animation,
    Easing, Fill, Keyframe, TransitionSpec,
};
use lilyframe_compiler::ui::{UiLength, UiLengthUnit, UiTransform};

use crate::page::Page;
use crate::style::{field, Style};

/// An event of the page's CSS animations and transitions, for its scripts (CSS Animations 1 §4.2, CSS Transitions 1 §6):
/// its element, its type, the animation's or the property's name, its `elapsedTime` in seconds.
#[derive(Debug, Clone, PartialEq)]
pub struct CssEvent {
    pub target: usize,
    pub kind: &'static str,
    pub name: String,
    pub elapsed: f64,
}

impl CssEvent {
    /// An animation's (an `AnimationEvent`) rather than a transition's (a `TransitionEvent`).
    pub fn is_animation(&self) -> bool {
        self.kind.starts_with("animation")
    }
}

/// The events a runner gives between two frames, in their order, each once (a colour's text leaves share their element's).
#[derive(Default)]
pub struct Events {
    list: Vec<CssEvent>,
    seen: HashSet<(usize, &'static str, String)>,
}

impl Events {
    fn add(&mut self, target: usize, kind: &'static str, name: &str, elapsed_ms: f64) {
        if self.seen.insert((target, kind, name.to_string())) {
            self.list.push(CssEvent { target, kind, name: name.to_string(), elapsed: elapsed_ms.max(0.0) / 1000.0 });
        }
    }

    pub fn any(&self) -> bool {
        !self.list.is_empty()
    }

    /// The events given since the last time, which are forgotten.
    pub fn take(&mut self) -> Vec<CssEvent> {
        self.seen.clear();
        std::mem::take(&mut self.list)
    }
}

/// A node's values a transition or an animation moves: its colours, its transformation, its lengths (the kind
/// `length::WIDTH + i` at `i`); before a change, what a transition starts from (`page::Changed::before`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Values {
    pub rgba: u32,
    pub border_rgba: u32,
    pub text_rgba: u32,
    pub transform: [f64; 10],
    pub lengths: [UiLength; length::COUNT],
}

impl Default for Values {
    fn default() -> Self {
        Values { rgba: 0, border_rgba: 0, text_rgba: 0, transform: [0.0; 10], lengths: [UiLength::default(); length::COUNT] }
    }
}

impl Values {
    pub fn of(style: &Style, text_rgba: u32) -> Values {
        Values {
            rgba: style.rgba(),
            border_rgba: style.border_rgba(),
            text_rgba,
            transform: style.transform(),
            lengths: std::array::from_fn(|i| style.length_of(length::WIDTH + i as u8)),
        }
    }
}

/// A node's colours, transformation and lengths written into its (shared) style.
pub fn write(style: &mut crate::style::SharedStyle, v: &Values) {
    if Values::of(style, 0) == (Values { text_rgba: 0, ..*v }) {
        return;
    }
    let s: &mut Style = style;
    s.set_rgba(v.rgba);
    s.set_border_rgba(v.border_rgba);
    s.set_transform(&v.transform);
    for (i, l) in v.lengths.iter().enumerate() {
        s.set_length_of(length::WIDTH + i as u8, *l);
    }
}

// The fields a transition moves (the C# LilyTransitionRunner.Kind): the background, the border's colour, a text leaf's
// colour, the transformation, then the lengths (length::WIDTH = 4 to 31).
const RGBA: u8 = 0;
const BORDER: u8 = 1;
const TEXT: u8 = 2;
const TRANSFORM: u8 = 3;
const KINDS: std::ops::RangeInclusive<u8> = 0..=31;

fn is_length(kind: u8) -> bool {
    kind >= length::WIDTH
}

/// A field's value: a colour (packed RGBA), a transformation or a length.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Value {
    rgba: u32,
    transform: [f64; 10],
    length: UiLength,
}

const NONE: Value = Value { rgba: 0, transform: [0.0; 10], length: UiLength { unit: UiLengthUnit(0), reserved: 0, value: 0.0 } };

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

fn of(kind: u8, v: &Values) -> Value {
    match kind {
        RGBA => Value { rgba: v.rgba, ..NONE },
        BORDER => Value { rgba: v.border_rgba, ..NONE },
        TEXT => Value { rgba: v.text_rgba, ..NONE },
        TRANSFORM => Value { transform: canonical(v.transform), ..NONE },
        _ => Value { length: v.lengths[(kind - length::WIDTH) as usize], ..NONE },
    }
}

fn with(v: &mut Values, kind: u8, value: Value) {
    match kind {
        RGBA => v.rgba = value.rgba,
        BORDER => v.border_rgba = value.rgba,
        TEXT => v.text_rgba = value.rgba,
        TRANSFORM => v.transform = value.transform,
        _ => v.lengths[(kind - length::WIDTH) as usize] = value.length,
    }
}

fn field_of(kind: u8) -> u32 {
    match kind {
        RGBA => field::RGBA,
        BORDER => field::BORDER_RGBA,
        TEXT => field::TEXT_RGBA,
        TRANSFORM => field::POSITION,
        _ => length_field(kind),
    }
}

/// The patch fields that carry what differs between two nodes' values (the C# `LilyTransitionRunner.Changed`; the
/// identity and none alike, as the core draws them).
pub fn changed_fields(a: &Values, b: &Values) -> u32 {
    KINDS.filter(|&k| of(k, a) != of(k, b)).fold(0, |f, k| f | field_of(k))
}

/// Whether the core draws two transformations differently: since document ABI 37 it draws every one (rotations, skews
/// and flips through a pushed matrix), so whenever they differ (the identity and none drawn alike).
pub fn drawn_differently(a: &[f64; 10], b: &[f64; 10]) -> bool {
    canonical(*a) != canonical(*b)
}

/// Whether a box goes from untransformed to transformed or back (it becomes a stacking context, or stops being one).
fn toggles(a: &[f64; 10], b: &[f64; 10]) -> bool {
    ui(a).is_none() != ui(b).is_none()
}

/// Between two values at an eased progress: colours in premultiplied sRGB, transformations number by number, lengths of
/// one unit by number (else the first before halfway, the second after).
fn interpolate(kind: u8, from: Value, to: Value, p: f64) -> Value {
    if is_length(kind) {
        return Value { length: mix_length(kind, &from.length, &to.length, p), ..NONE };
    }
    if kind == TRANSFORM {
        return Value { transform: canonical(raw(&interpolate_transform(&ui(&from.transform), &ui(&to.transform), p))), ..NONE };
    }
    Value { rgba: mix(from.rgba, to.rgba, p), ..NONE }
}

/// The transition of an element for a field: by its CSS property (a length's longhand or shorthand), or `opacity` for
/// the colours (folded in); the last one naming the property wins (§2.1).
fn spec(specs: &[TransitionSpec], kind: u8, text_leaf: bool) -> Option<&TransitionSpec> {
    if is_length(kind) {
        if text_leaf {
            return None;
        }
        return specs.iter().rev().find(|s| s.property == "all" || lengths_of(&s.property).contains(&kind));
    }
    let names: &[&str] = match kind {
        RGBA if !text_leaf => &["background-color", "background", "opacity"],
        BORDER if !text_leaf => &["border-color", "border", "border-top-color", "border-left-color", "opacity"],
        TEXT => &["color", "opacity"],
        TRANSFORM if !text_leaf => &["transform", "translate", "rotate", "scale"],
        _ => &[],
    };
    specs.iter().rev().find(|s| s.property == "all" || names.contains(&s.property.as_str()))
}

/// The CSS properties a field's transition is of, as Chromium names them in its events: the longhands it moves (a
/// border's colour is its four sides'), `opacity` for one folded into the colours.
fn properties_of(kind: u8, property: &str) -> Vec<String> {
    if is_length(kind) {
        return vec![length_property(kind).to_string()];
    }
    if property == "opacity" {
        return vec!["opacity".into()];
    }
    let names = |list: &[&str]| -> Vec<String> { list.iter().map(|s| s.to_string()).collect() };
    match kind {
        RGBA => names(&["background-color"]),
        BORDER if matches!(property, "border-top-color" | "border-right-color" | "border-bottom-color" | "border-left-color") => {
            vec![property.to_string()]
        }
        BORDER => names(&["border-top-color", "border-right-color", "border-bottom-color", "border-left-color"]),
        TEXT => names(&["color"]),
        _ if matches!(property, "translate" | "rotate" | "scale") => vec![property.to_string()],
        _ => names(&["transform"]),
    }
}

struct Running {
    node: usize,
    kind: u8,
    from: Value,
    to: Value,
    start: f64,
    duration: f64,
    delay: f64,
    easing: Easing,
    // §3.1: where it started from (a reversed transition goes back to it), and its shortening factor.
    reversing_start: Value,
    shortening: f64,
    // Its events' target (a text leaf's element), its properties' names (§6), and whether transitionstart was given.
    target: usize,
    properties: Vec<String>,
    started: bool,
}

impl Running {
    fn progress(&self, now: f64) -> f64 {
        if self.duration <= 0.0 { 1.0 } else { ((now - self.start) / self.duration).clamp(0.0, 1.0) }
    }

    fn at(&self, now: f64) -> Value {
        interpolate(self.kind, self.from, self.to, self.easing.at(self.progress(now)))
    }
}

/// The transitions of a page while they run (CSS Transitions 1 §3).
#[derive(Default)]
pub struct Transitions {
    running: Vec<Running>,
    /// Their events (run, start, end, cancel) since they were last taken.
    pub events: Events,
}

impl Transitions {
    /// Whether a transition runs: the window must be drawn again.
    pub fn active(&self) -> bool {
        !self.running.is_empty()
    }

    /// Whether one moves this node.
    pub fn moves(&self, node: usize) -> bool {
        self.running.iter().any(|r| r.node == node)
    }

    fn find(&self, node: usize, kind: u8) -> Option<usize> {
        self.running.iter().position(|r| r.node == node && r.kind == kind)
    }

    // A transition's event for each of its properties (§6.1): its elapsed time how far a negative delay put it in at its
    // run and its start, its duration at its end, the time it ran when cancelled.
    fn emit(events: &mut Events, r: &Running, kind: &'static str, now: f64) {
        let elapsed = match kind {
            "transitionend" => r.duration,
            "transitioncancel" => (now - r.start).clamp(0.0, r.duration),
            _ => (-r.delay).max(0.0).min(r.duration),
        };
        for property in &r.properties {
            events.add(r.target, kind, property, elapsed);
        }
    }

    // Removed before its end: cancelled (§6), or ended when its time was up already.
    fn remove_where(&mut self, now: f64, matches: impl Fn(&Running) -> bool) {
        let mut i = self.running.len();
        while i > 0 {
            i -= 1;
            if !matches(&self.running[i]) {
                continue;
            }
            let r = self.running.remove(i);
            if now >= r.start + r.duration {
                if !r.started {
                    Self::emit(&mut self.events, &r, "transitionstart", now);
                }
                Self::emit(&mut self.events, &r, "transitionend", now);
            } else {
                Self::emit(&mut self.events, &r, "transitioncancel", now);
            }
        }
    }

    fn remove(&mut self, now: f64, node: usize, kind: u8) {
        self.remove_where(now, |r| r.node == node && r.kind == kind);
    }

    /// An element going from `current` to `target` (a state, or anything restyling it): the values to give it now, its
    /// transitioned fields where they are at this moment (the transitions started or retargeted to the target), the
    /// others at the target. `specs` are the after-change style's transitions.
    pub fn intercept(&mut self, now: f64, node: usize, specs: Option<&[TransitionSpec]>, current: &Values, target: &Values) -> Values {
        self.intercept_only(now, node, node, specs, false, current, target, None)
    }

    /// A text leaf's colour going from `current` to `target` (`parent` its element, which its events go to, whose
    /// transitions `specs` are): its colour at this moment.
    pub fn intercept_text(
        &mut self,
        now: f64,
        leaf: usize,
        parent: Option<usize>,
        specs: Option<&[TransitionSpec]>,
        current: u32,
        target: u32,
    ) -> u32 {
        let (c, t) = (Values { text_rgba: current, ..Values::default() }, Values { text_rgba: target, ..Values::default() });
        self.intercept_only(now, leaf, parent.unwrap_or(leaf), specs, true, &c, &t, Some(TEXT)).text_rgba
    }

    #[allow(clippy::too_many_arguments)]
    fn intercept_only(
        &mut self,
        now: f64,
        node: usize,
        event_target: usize,
        specs: Option<&[TransitionSpec]>,
        text_leaf: bool,
        current: &Values,
        target: &Values,
        only: Option<u8>,
    ) -> Values {
        let mut shown = *target;
        let Some(specs) = specs.filter(|s| !s.is_empty()) else {
            match only {
                Some(kind) => self.remove(now, node, kind),
                None => self.remove_where(now, |r| r.node == node && r.kind != TEXT),
            }
            return shown;
        };
        for kind in KINDS {
            // A text leaf's colour is its text style's (intercept_text); an element's style carries none of it.
            if match only {
                Some(single) => kind != single,
                None => kind == TEXT,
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
                self.remove(now, node, kind);
                continue;
            };
            // auto, or pixels against a percentage: no transition, the new length at once (§2.1).
            if is_length(kind) && !interpolable(&from.length, &to.length) {
                self.remove(now, node, kind);
                continue;
            }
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
            self.remove(now, node, kind);
            if duration <= 0.0 || from == to {
                continue;
            }
            let started = Running {
                node,
                kind,
                from,
                to,
                start: now + delay,
                duration,
                delay,
                easing: spec.easing.clone(),
                reversing_start,
                shortening,
                target: event_target,
                properties: properties_of(kind, &spec.property),
                started: false,
            };
            Self::emit(&mut self.events, &started, "transitionrun", now);
            self.running.push(started);
            with(&mut shown, kind, from);
        }
        shown
    }

    /// The values of this moment given to the nodes the transitions move (their styles; a text leaf's colour on its text
    /// style); returns each node changed with the fields to send, and whether it became transformed or stopped being so
    /// (a stacking context then, or no longer). Ended transitions are done (their nodes at their targets).
    pub fn advance(&mut self, now: f64, page: &mut Page) -> Vec<(usize, u32, bool)> {
        let mut fields: HashMap<usize, (u32, bool)> = HashMap::new();
        let mut i = self.running.len();
        while i > 0 {
            i -= 1;
            let r = &self.running[i];
            let progress = r.progress(now);
            let value = if progress >= 1.0 { r.to } else { r.at(now) };
            let (node, kind) = (r.node, r.kind);
            if node < page.nodes.len() {
                let n = &mut page.nodes[node];
                if kind == TEXT {
                    if n.text_style.rgba != value.rgba {
                        n.text_style.rgba = value.rgba;
                        fields.entry(node).or_default().0 |= field::TEXT_RGBA;
                    }
                } else {
                    let before = Values::of(&n.style, 0);
                    let mut v = before;
                    with(&mut v, kind, value);
                    if v != before {
                        write(&mut n.style, &v);
                        if kind != TRANSFORM || drawn_differently(&before.transform, &v.transform) {
                            let e = fields.entry(node).or_default();
                            e.0 |= field_of(kind);
                            e.1 |= toggles(&before.transform, &v.transform);
                        }
                    }
                }
            }
            // Out of its delay: started; at its end: ended (both in one frame for one shorter than a frame).
            let r = &mut self.running[i];
            if !r.started && now >= r.start {
                r.started = true;
                Self::emit(&mut self.events, r, "transitionstart", now);
            }
            if progress >= 1.0 {
                let r = self.running.remove(i);
                Self::emit(&mut self.events, &r, "transitionend", now);
            }
        }
        let mut out: Vec<(usize, u32, bool)> = fields.into_iter().map(|(n, (f, t))| (n, f, t)).collect();
        out.sort_unstable();
        out
    }

    /// The page compiled again (its scripts changed it): each transition goes on on its node's new node (`now`, an
    /// element's or the same text leaf of it), its events' target the new element; one whose node has none any more is
    /// dropped, its element gone.
    pub fn remap(&mut self, now: &dyn Fn(usize) -> Option<usize>, parent: &dyn Fn(usize) -> Option<usize>) {
        self.running.retain_mut(|r| {
            let Some(node) = now(r.node) else { return false };
            let leaf = r.target != r.node;
            r.node = node;
            r.target = if leaf { parent(node).unwrap_or(node) } else { node };
            true
        });
    }
}

/// A colour with its alpha multiplied by `factor`.
fn faded(rgba: u32, factor: f64) -> u32 {
    if factor >= 1.0 {
        return rgba;
    }
    (rgba & 0xFFFF_FF00) | ((rgba & 0xFF) as f64 * factor).round_ties_even().clamp(0.0, 255.0) as u32
}

#[derive(Clone)]
struct Playing {
    id: u64,
    node: usize,
    animation: Rc<Animation>,
    // The clock's time at its time 0 (its delay starts there); paused (animation-play-state), its time held.
    start: f64,
    frozen: Option<f64>,
    // What its events said last: 0 nothing (before its delay), 1 started, 2 ended; and the iteration it was in.
    phase: u8,
    iteration: f64,
    // Its values to write once more (begun, carried to a node compiled again, paused).
    dirty: bool,
}

impl Playing {
    fn time(&self, now: f64) -> f64 {
        self.frozen.unwrap_or(now - self.start)
    }
}

fn ended(a: &Animation, time: f64) -> bool {
    a.iterations != f64::INFINITY && time >= a.delay + a.duration * a.iterations
}

/// A node an animation writes to: its own values (what the page and its states give it, noted again whenever they differ
/// from what this last wrote), what this last wrote, and this frame's before the opacity factor; its lengths once an
/// animation moves one.
#[derive(Default)]
struct Held {
    own: Values,
    written: Values,
    has_written: bool,
    lengths: bool,
    now: Values,
    factor: f64,
}

/// What an advance gathers: the nodes written to this frame (in order), the opacity of each element whose opacity an
/// animation gives.
#[derive(Default)]
struct Frame {
    touched: HashSet<usize>,
    order: Vec<usize>,
    opacities: Vec<(usize, f64)>,
}

/// A page's animations while they run (CSS Animations 1).
#[derive(Default)]
pub struct Animations {
    // Running or paused; ended filling forwards (their end kept, under the running ones); ended without (kept so that the
    // same animation of the same element is not started again); taken away by a state (their nodes' own values written
    // once more).
    playing: Vec<Playing>,
    filled: Vec<Playing>,
    done: Vec<Playing>,
    removed: Vec<Playing>,
    held: HashMap<usize, Held>,
    next_id: u64,
    /// Their events (start, iteration, end, cancel) since they were last taken.
    pub events: Events,
}

/// The node's held values, from its own at the first write of the frame.
fn hold<'a>(held: &'a mut HashMap<usize, Held>, frame: &mut Frame, page: &Page, n: usize) -> &'a mut Held {
    let h = held.entry(n).or_default();
    if frame.touched.insert(n) {
        frame.order.push(n);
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
        if h.lengths {
            for i in 0..length::COUNT {
                if !h.has_written || current.lengths[i] != h.written.lengths[i] {
                    h.own.lengths[i] = current.lengths[i];
                }
            }
        }
        (h.now, h.factor) = (h.own, 1.0);
    }
    h
}

/// An animation's values at a keyframe written to its node's held values (None: none, its node's own).
fn write_at(held: &mut HashMap<usize, Held>, frame: &mut Frame, page: &Page, p: &Playing, at: Option<&Keyframe>) {
    let a = &p.animation;
    let h = hold(held, frame, page, p.node);
    if let Some(k) = at {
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
    if let Some(kinds) = &a.lengths {
        if !h.lengths {
            let own = Values::of(&page.nodes[p.node].style, 0).lengths;
            (h.own.lengths, h.written.lengths, h.now.lengths, h.lengths) = (own, own, own, true);
        }
        if let Some(values) = at.and_then(|k| k.lengths.as_ref()) {
            for &kind in kinds {
                let i = kind.wrapping_sub(length::WIDTH) as usize;
                if let Some(v) = values.get(i).filter(|_| i < length::COUNT) {
                    h.now.lengths[i] = *v;
                }
            }
        }
    }
    if a.fields & afield::TEXT_RGBA != 0 {
        for &c in &page.nodes[p.node].children {
            if page.nodes[c].text.is_none() {
                continue;
            }
            let t = hold(held, frame, page, c);
            if let Some(k) = at {
                t.now.text_rgba = k.text_rgba;
            }
        }
    }
    // Everything inside the element, which was compiled at opacity 1: at the opacity of this moment, or at the element's
    // own once the animation has no effect (a later animation's over an earlier one's).
    if a.fields & afield::OPACITY != 0 {
        let own = page.nodes[p.node].motion.as_ref().and_then(|m| m.animated_opacity).unwrap_or(1.0);
        let opacity = at.map_or(own, |k| k.opacity);
        match frame.opacities.iter_mut().find(|e| e.0 == p.node) {
            Some(e) => e.1 = opacity,
            None => frame.opacities.push((p.node, opacity)),
        }
    }
}

impl Animations {
    /// Whether an animation still changes something, or has values to write: the window must be drawn again.
    pub fn active(&self) -> bool {
        !self.removed.is_empty() || self.playing.iter().any(|p| p.frozen.is_none() || p.dirty) || self.filled.iter().any(|p| p.dirty)
    }

    fn begin(&mut self, node: usize, animation: Rc<Animation>, now: f64) -> Playing {
        self.next_id += 1;
        let frozen = animation.paused.then_some(0.0);
        Playing { id: self.next_id, node, animation, start: now, frozen, phase: 0, iteration: 0.0, dirty: true }
    }

    /// The animations of a page's nodes, started now (a page shown, its elements styled).
    pub fn start(&mut self, now: f64, page: &Page) {
        for (n, node) in page.nodes.iter().enumerate() {
            let Some(animations) = node.motion.as_ref().and_then(|m| m.animations.as_ref()) else { continue };
            for a in animations {
                let p = self.begin(n, Rc::new(a.clone()), now);
                self.playing.push(p);
            }
        }
    }

    // An animation of a node carried on from the one of the same name it had (its time and its events, paused or running
    // as it is now listed), or begun now.
    fn carried(&mut self, node: usize, animation: Rc<Animation>, old: &[Playing], kept: &mut HashSet<u64>, now: f64) -> Playing {
        let Some(prev) = old.iter().find(|p| p.animation.name == animation.name && !kept.contains(&p.id)) else {
            return self.begin(node, animation, now);
        };
        kept.insert(prev.id);
        self.next_id += 1;
        let (paused, mut start, mut frozen) = (animation.paused, prev.start, prev.frozen);
        if paused && frozen.is_none() {
            frozen = Some(now - start);
        } else if !paused && let Some(held) = frozen {
            (frozen, start) = (None, now - held);
        }
        Playing { id: self.next_id, node, animation, start, frozen, phase: prev.phase, iteration: prev.iteration, dirty: true }
    }

    // Where an animation goes: running (or paused) until its end has been reported, then its end kept or done.
    fn place(&mut self, mut p: Playing, now: f64) {
        if p.phase < 2 || p.frozen.is_some() || !ended(&p.animation, p.time(now)) {
            self.playing.push(p);
        } else if matches!(p.animation.fill, Fill::Forwards | Fill::Both) {
            self.filled.push(p);
        } else {
            p.dirty = false;
            self.done.push(p);
        }
    }

    // Taken away before its end (its name no longer listed, its element restyled): animationcancel, at its active time.
    fn cancelled(events: &mut Events, p: &Playing, target: usize, now: f64) {
        if p.phase >= 2 {
            return;
        }
        let a = &p.animation;
        let total = if a.iterations == f64::INFINITY { f64::INFINITY } else { a.duration * a.iterations };
        events.add(target, "animationcancel", &a.name, (p.time(now) - a.delay).clamp(0.0, total));
    }

    /// A node's animations as a state restyled it (a `:hover` giving it an animation, or taking it away): those whose name
    /// it still lists go on, the new ones start now, the others are cancelled and their values go.
    pub fn restyle(&mut self, now: f64, node: usize, animations: Option<&[Animation]>) {
        let mut old: Vec<Playing> = Vec::new();
        let mut running: HashSet<u64> = HashSet::new();
        for (i, list) in [&mut self.playing, &mut self.filled, &mut self.done].into_iter().enumerate() {
            list.retain(|p| {
                if p.node != node {
                    return true;
                }
                if i == 0 {
                    running.insert(p.id);
                }
                old.push(p.clone());
                false
            });
        }
        let mut kept = HashSet::new();
        for a in animations.unwrap_or(&[]) {
            let p = self.carried(node, Rc::new(a.clone()), &old, &mut kept, now);
            self.place(p, now);
        }
        for p in old {
            if kept.contains(&p.id) {
                continue;
            }
            let was_running = running.contains(&p.id);
            if was_running {
                Self::cancelled(&mut self.events, &p, node, now);
            }
            // Its values are on the node (running, paused, or its end kept): the node's own again.
            if was_running || matches!(p.animation.fill, Fill::Forwards | Fill::Both) {
                self.removed.push(p);
            }
        }
    }

    /// The page compiled again (its scripts changed it): its nodes' animations carried on from `previous`'s where the
    /// node's element (`before`: a new node to the old one) had an animation of the same name, started now where it had
    /// none; the previous page's that are not there any more are cancelled (on their element's new node, when it has one).
    pub fn continue_from(&mut self, now: f64, previous: Animations, page: &Page, before: &HashMap<usize, usize>) {
        let mut was: HashMap<usize, Vec<Playing>> = HashMap::new();
        for p in previous.playing.iter().chain(&previous.filled).chain(&previous.done) {
            was.entry(p.node).or_default().push(p.clone());
        }
        self.next_id = self.next_id.max(previous.next_id);
        let mut kept = HashSet::new();
        for (n, node) in page.nodes.iter().enumerate() {
            let Some(animations) = node.motion.as_ref().and_then(|m| m.animations.as_ref()) else { continue };
            let old: Vec<Playing> = before.get(&n).and_then(|o| was.get(o)).cloned().unwrap_or_default();
            for a in animations {
                let p = self.carried(n, Rc::new(a.clone()), &old, &mut kept, now);
                self.place(p, now);
            }
        }
        let after: HashMap<usize, usize> = before.iter().map(|(&n, &o)| (o, n)).collect();
        for p in &previous.playing {
            if !kept.contains(&p.id)
                && let Some(&target) = after.get(&p.node)
            {
                Self::cancelled(&mut self.events, p, target, now);
            }
        }
    }

    // Its events at this time (§4.2): animationstart out of its delay, animationiteration at each new iteration (one a
    // frame), animationend at its end; their elapsed time is the active time at that point.
    fn report(events: &mut Events, p: &mut Playing, time: f64) {
        let a = p.animation.clone();
        let active = time - a.delay;
        if active < 0.0 {
            return;
        }
        let total = if a.iterations == f64::INFINITY { f64::INFINITY } else { a.duration * a.iterations };
        let is_ended = active >= total;
        let iteration = if a.duration > 0.0 { (active.min(total) / a.duration).floor() } else { 0.0 };
        if p.phase == 0 {
            events.add(p.node, "animationstart", &a.name, (-a.delay).max(0.0).min(total));
            (p.phase, p.iteration) = (1, iteration);
        } else if p.phase == 1 && !is_ended && iteration != p.iteration {
            events.add(p.node, "animationiteration", &a.name, iteration * a.duration);
            p.iteration = iteration;
        }
        if is_ended && p.phase == 1 {
            events.add(p.node, "animationend", &a.name, total);
            p.phase = 2;
        }
    }

    /// The values of this moment given to the animated nodes (and, for opacity, to everything inside them); returns the
    /// nodes changed with the fields to send (a text leaf's colour as TEXT_RGBA), and whether each became transformed or
    /// stopped being so. An animation that ended gives its nodes their own values back, or its end with a forwards fill.
    pub fn advance(&mut self, now: f64, page: &mut Page) -> Vec<(usize, u32, bool)> {
        let mut changed = Vec::new();
        if !self.active() {
            return changed;
        }
        let mut frame = Frame::default();
        // Animations a state took away: their nodes' own values once more.
        for p in std::mem::take(&mut self.removed) {
            write_at(&mut self.held, &mut frame, page, &p, None);
        }
        // The ended ones that keep their end, under the running ones (as CSS keeps their effect).
        for p in self.filled.iter_mut() {
            if let Some(end) = p.animation.progress(p.time(now)) {
                write_at(&mut self.held, &mut frame, page, p, Some(&p.animation.at(end)));
            }
            p.dirty = false;
        }
        // The running ones, a node's later over its earlier (the last name listed wins, §3).
        let mut finished: Vec<u64> = Vec::new();
        for p in self.playing.iter_mut() {
            let time = p.time(now);
            if p.frozen.is_none() {
                Self::report(&mut self.events, p, time);
            }
            let at = p.animation.progress(time).map(|d| p.animation.at(d));
            write_at(&mut self.held, &mut frame, page, p, at.as_ref());
            p.dirty = false;
            if p.frozen.is_none() && ended(&p.animation, time) {
                finished.push(p.id);
            }
        }
        for id in finished {
            if let Some(i) = self.playing.iter().position(|p| p.id == id) {
                let p = self.playing.remove(i);
                if matches!(p.animation.fill, Fill::Forwards | Fill::Both) {
                    self.filled.push(p);
                } else {
                    self.done.push(p);
                }
            }
        }
        for (element, opacity) in std::mem::take(&mut frame.opacities) {
            for under in subtree(page, element) {
                hold(&mut self.held, &mut frame, page, under).factor *= opacity;
            }
        }
        for &n in &frame.order {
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
            let lengths = if h.lengths { h.now.lengths } else { current.lengths };
            let next = Values { rgba, border_rgba: border, text_rgba: 0, transform: h.now.transform, lengths };
            let toggled = toggles(&current.transform, &next.transform);
            if next != current {
                f |= changed_fields(&current, &next);
                write(&mut node.style, &next);
            }
            if h.lengths {
                h.written.lengths = h.now.lengths;
            }
            (h.written.rgba, h.written.border_rgba, h.written.transform, h.has_written) = (rgba, border, h.now.transform, true);
            if f != 0 {
                changed.push((n, f, toggled));
            }
        }
        // What no animation writes to any more keeps the values written above: what was held of it is forgotten.
        if self.playing.is_empty() {
            self.held.clear();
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

#[cfg(test)]
mod tests {
    use super::*;
    use lilyframe_compiler::motion::{Direction, field as af};
    use lilyframe_compiler::node::{Node as CompiledNode, NodeMotion, Tree};
    use lilyframe_compiler::ui::UiStyle;

    /// A page of one box 100 px wide.
    fn page(motion: Option<NodeMotion>) -> Page {
        let mut tree = Tree::default();
        let mut style = UiStyle::initial();
        style.width = UiLength::Points(100.0);
        let mut node = CompiledNode::new(style);
        node.motion = motion.map(Box::new);
        let id = tree.add_node(node);
        let index = HashMap::from([(id, 0)]);
        let record = lilyframe_compiler::record::record(&tree, id, &index);
        let bundle = crate::bundle::Bundle { nodes: vec![(-1, record)], ..Default::default() };
        Page::from_bundle(&bundle).expect("the page")
    }

    fn width(page: &Page) -> UiLength {
        page.nodes[0].style.length_of(length::WIDTH)
    }

    fn kinds(events: Vec<CssEvent>) -> Vec<(&'static str, String, f64)> {
        events.into_iter().map(|e| (e.kind, e.name, e.elapsed)).collect()
    }

    fn widening() -> Animation {
        let frame = |offset: f64, w: f64| {
            let mut lengths = vec![UiLength::default(); length::COUNT];
            lengths[0] = UiLength::Points(w);
            Keyframe {
                offset,
                rgba: 0,
                border_rgba: 0,
                text_rgba: 0,
                transform: UiTransform::default(),
                opacity: 1.0,
                easing: Easing::linear(),
                lengths: Some(lengths),
            }
        };
        Animation {
            name: "w".into(),
            frames: vec![frame(0.0, 100.0), frame(1.0, 300.0)],
            duration: 1000.0,
            delay: 0.0,
            iterations: 1.0,
            direction: Direction::Normal,
            fill: Fill::None,
            paused: false,
            fields: af::LENGTH,
            lengths: Some(vec![length::WIDTH]),
        }
    }

    #[test]
    fn a_width_transitions_and_its_events_are_given() {
        let spec = TransitionSpec { property: "width".into(), duration: 400.0, delay: 0.0, easing: Easing::linear() };
        let mut page = page(None);
        let current = Values::of(&page.nodes[0].style, 0);
        let mut target = current;
        target.lengths[0] = UiLength::Points(300.0);
        let mut t = Transitions::default();
        let shown = t.intercept(0.0, 0, Some(std::slice::from_ref(&spec)), &current, &target);
        assert_eq!(shown.lengths[0], UiLength::Points(100.0));
        write(&mut page.nodes[0].style, &shown);
        let moved = t.advance(200.0, &mut page);
        assert_eq!(width(&page), UiLength::Points(200.0));
        assert_eq!(moved, vec![(0, crate::style::field::WIDTH, false)]);
        t.advance(400.0, &mut page);
        assert_eq!(width(&page), UiLength::Points(300.0));
        assert!(!t.active());
        assert_eq!(
            kinds(t.events.take()),
            vec![("transitionrun", "width".into(), 0.0), ("transitionstart", "width".into(), 0.0), ("transitionend", "width".into(), 0.4)]
        );
    }

    #[test]
    fn auto_to_pixels_does_not_transition() {
        let spec = TransitionSpec { property: "all".into(), duration: 400.0, delay: 0.0, easing: Easing::linear() };
        let mut current = Values::default();
        current.lengths[0] = UiLength::default();
        let mut target = current;
        target.lengths[0] = UiLength::Points(300.0);
        let mut t = Transitions::default();
        let shown = t.intercept(0.0, 0, Some(std::slice::from_ref(&spec)), &current, &target);
        assert_eq!(shown.lengths[0], UiLength::Points(300.0));
        assert!(!t.active() && !t.events.any());
    }

    #[test]
    fn a_state_starts_and_cancels_an_animation() {
        let mut page = page(None);
        let mut a = Animations::default();
        a.start(0.0, &page);
        assert!(!a.active());
        a.restyle(100.0, 0, Some(&[widening()]));
        a.advance(600.0, &mut page);
        assert_eq!(width(&page), UiLength::Points(200.0));
        a.restyle(700.0, 0, Some(&[widening()]));
        a.advance(800.0, &mut page);
        assert_eq!(width(&page), UiLength::Points(240.0), "still listed: it goes on");
        a.restyle(900.0, 0, None);
        a.advance(900.0, &mut page);
        assert_eq!(width(&page), UiLength::Points(100.0), "taken away: the box's own width again");
        assert_eq!(kinds(a.events.take()), vec![("animationstart", "w".into(), 0.0), ("animationcancel", "w".into(), 0.8)]);
    }

    #[test]
    fn a_paused_animation_holds_its_time() {
        let paused = Animation { paused: true, delay: -500.0, ..widening() };
        let mut page = page(Some(NodeMotion { transitions: None, animations: Some(vec![paused.clone()]), animated_opacity: None }));
        let mut a = Animations::default();
        a.start(0.0, &page);
        a.advance(0.0, &mut page);
        assert_eq!(width(&page), UiLength::Points(200.0));
        assert!(!a.active(), "paused and written: nothing to draw again");
        // Running again from where it was held.
        a.restyle(5000.0, 0, Some(&[Animation { paused: false, ..paused }]));
        a.advance(5250.0, &mut page);
        assert_eq!(width(&page), UiLength::Points(250.0));
    }
}
