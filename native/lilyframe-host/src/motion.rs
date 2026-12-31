//! Transitions and animations while they run (the C# host's LilyTransitionRunner, LilyAnimationRunner and LilyCssEvents),
//! on the page's nodes by index: each frame gives the nodes they move their values of that moment (background, border and
//! text colours, the transformation, the lengths: sizes, padding, margins, insets, gaps, border widths, radii; a text
//! leaf's font size, letter spacing and line height, its box's own font with them; an element's group opacity, which the
//! view draws as its layer's alpha), which the view sends to the core, and queues their events (`animationstart`…
//! `transitionend`) for the page's scripts. Their specs come compiled (`lilyframe_compiler::motion`, the bundle's
//! TRANSITIONS and ANIMATIONS).

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use lilyframe_compiler::motion::{
    field as afield, interpolable, interpolate_transform, kind, length, length_field, length_property, lengths_of, mix, mix_font_size,
    mix_length, mix_tracks, Animation, Direction, Discrete, Easing, Fill, Keyframe, KeyframeFont, ScriptEffect, ScriptKeyframe, ScriptTiming,
    TransitionSpec, BORDER_OF_TEXT, FILL_OF_TEXT, FLIPS, TEXT_OF_PARENT, TOLD,
};
use lilyframe_compiler::compiler::transform::{Factors, TransformSource};
use lilyframe_compiler::compiler::{between, covers};
use lilyframe_compiler::motion::{part_of, PART};
use lilyframe_compiler::ui::{UiLength, UiLengthUnit, UiTransform};

use crate::page::{Page, TextStyle};
use crate::style::{field, Style};

mod runnings;
use runnings::Runnings;

/// An event of the page's CSS animations and transitions, for its scripts (CSS Animations 1 §4.2, CSS Transitions 1 §6):
/// its element, its type, the animation's or the property's name, its `elapsedTime` in seconds.
#[derive(Debug, Clone, PartialEq)]
pub struct CssEvent {
    pub target: usize,
    pub kind: &'static str,
    pub name: String,
    pub elapsed: f64,
    /// When it was due (µs), and when its transition began: what the events of one frame are told in the order of (`in_order`).
    at: f64,
    generation: f64,
}

/// The events of a frame in the order Chromium 152 tells them in (CSS Transitions 2 §3.2, Animations 2 §4.3): as they were
/// due, a cancellation first; of one moment, the transitions' before the animations', element by element in the page's order
/// (its nodes'), an element's transitions as they began, then by their properties' names. (`transitionrun` is so followed by
/// its own `transitionstart`.)
pub fn in_order(events: &mut [CssEvent]) {
    events.sort_by(|a, b| {
        let names = || if a.is_animation() { std::cmp::Ordering::Equal } else { a.generation.total_cmp(&b.generation).then_with(|| a.name.cmp(&b.name)) };
        a.at.total_cmp(&b.at).then(a.is_animation().cmp(&b.is_animation())).then(a.target.cmp(&b.target)).then_with(names)
    });
}

impl CssEvent {
    /// One told by itself.
    pub fn of(target: usize, kind: &'static str, name: &str, elapsed: f64) -> CssEvent {
        CssEvent { target, kind, name: name.to_string(), elapsed, at: 0.0, generation: 0.0 }
    }

    /// An animation's (an `AnimationEvent`) rather than a transition's (a `TransitionEvent`).
    pub fn is_animation(&self) -> bool {
        self.kind.starts_with("animation")
    }
}

/// `between` of what a transition by declarations moves: a box's, or an element's that an inline svg draws.
fn between_named(property: &str, from: &str, to: &str, p: f64) -> Option<String> {
    match part_of(property) {
        Some((_, name)) => lilyframe_compiler::compiler::between_in_svg(name, from, to, p),
        None => between(property, from, to, p),
    }
}

/// The events a runner gives between two frames, in their order, each once (a colour's text leaves share their element's).
#[derive(Default)]
pub struct Events {
    list: Vec<CssEvent>,
    seen: HashSet<(usize, &'static str, String)>,
}

/// When what a frame at `now` finds passed by `past` ms of its own time was due; a held one or one that goes back: now.
fn due(now: f64, past: f64, rate: f64, held: bool) -> f64 {
    if held || rate <= 0.0 { now } else { now - past.max(0.0) / rate }
}

impl Events {
    fn add(&mut self, target: usize, kind: &'static str, name: &str, elapsed_ms: f64, (at, generation): (f64, f64)) {
        if self.seen.insert((target, kind, name.to_string())) {
            // (To the microsecond: two of one moment have one time however they were reckoned.)
            self.list.push(CssEvent { target, kind, name: name.to_string(), elapsed: elapsed_ms.max(0.0) / 1000.0, at: (at * 1000.0).round(), generation });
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

/// A text style's moving values: its font size, its line height (a multiple of the size, 0 for normal), its letter
/// spacing.
pub fn font_of(t: &TextStyle) -> [f64; 3] {
    [t.font_size, t.line_height, t.letter_spacing]
}

/// A node's values a transition or an animation moves: its colours, its transformation, its lengths (the kind
/// `length::WIDTH + i` at `i`), a text leaf's font (`font_of`); before a change, what a transition starts from
/// (`page::Changed::before`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Values {
    pub rgba: u32,
    pub border_rgba: u32,
    pub text_rgba: u32,
    pub transform: [f64; 10],
    pub lengths: [UiLength; length::COUNT],
    pub font: [f64; 3],
}

impl Default for Values {
    fn default() -> Self {
        Values { rgba: 0, border_rgba: 0, text_rgba: 0, transform: [0.0; 10], lengths: [UiLength::default(); length::COUNT], font: [0.0; 3] }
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
            font: [0.0; 3],
        }
    }

    /// A text leaf's: its colour and its font.
    pub fn of_text(t: &TextStyle) -> Values {
        Values { text_rgba: t.rgba, font: font_of(t), ..Values::default() }
    }
}

/// A node's colours, transformation and lengths written into its (shared) style.
pub fn write(style: &mut crate::style::SharedStyle, v: &Values) {
    if Values::of(style, 0) == (Values { text_rgba: 0, font: [0.0; 3], ..*v }) {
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
// colour, the transformation, an element's group opacity, a text leaf's font size, letter spacing and line height, then
// the lengths (length::WIDTH = 8 to 35).
const RGBA: u8 = kind::RGBA;
const BORDER: u8 = kind::BORDER_RGBA;
const TEXT: u8 = kind::TEXT_RGBA;
const TRANSFORM: u8 = kind::TRANSFORM;
const OPACITY: u8 = kind::OPACITY;
const FONT_SIZE: u8 = kind::FONT_SIZE;
const LETTER_SPACING: u8 = kind::LETTER_SPACING;
const LINE_HEIGHT: u8 = kind::LINE_HEIGHT;
const KINDS: std::ops::RangeInclusive<u8> = 0..=(length::WIDTH + length::COUNT as u8 - 1);
/// An element's visibility (its values `lilyframe_compiler::node::VISIBLE`, `HIDDEN`, `COLLAPSE` as points), which a
/// transition moves as Blink's `CSSVisibilityInterpolationType` does (`visibility_at`): not a field of its style (the
/// compiler folds it into its colours), drawn by its page's compilation (`Transitions::visibility_wanted`).
const VISIBILITY: u8 = 254;
/// A box's box-shadow (its node's `shadows`, which the host paints), which a transition moves as Blink's
/// `ShadowListInterpolationType` does (`lilyframe_compiler::motion::mix_shadows`): its lists on its `Running::shadows`.
const SHADOW: u8 = 253;
/// A box's outline colour (its node's `outline`, which the host paints at its `PAINT_OUTLINE` command), which a
/// transition moves as Blink's `CSSColorInterpolationType` does (`mix`, premultiplied): its outline's other values (its
/// width, offset and style, not interpolated here) are its target's at once.
const OUTLINE: u8 = 252;

/// A grid container's track lists (its node's `grid`: `grid-template-columns` first, `-rows` second), which a
/// transition moves as Chromium's `CSSGridTemplatePropertyInterpolationType` does
/// (`lilyframe_compiler::motion::mix_tracks`): its lists on its `Running::tracks`, sent with its display.
const COLUMNS: u8 = 251;
const ROWS: u8 = 250;
/// A property its host does not move by itself (`filter`, `clip-path`, `flex-grow`…): its values as text on its
/// `Running::texts`, that of each moment a declaration of its element (`Transitions::declarations_wanted`).
const DECLARED: u8 = 249;

/// A kind's bit in a node's mask of what its animations drive (`Animations::driven`, `Transitions::masked`).
fn mask_bit(kind: u8) -> u64 {
    match kind {
        VISIBILITY => 1 << 63,
        SHADOW => 1 << 62,
        OUTLINE => 1 << 61,
        COLUMNS => 1 << 60,
        ROWS => 1 << 59,
        k if k < 61 => 1 << k,
        _ => 0,
    }
}

type Shadows = Vec<lilyframe_compiler::node::Shadow>;

/// A visibility between `from` and `to` at an eased progress, as Blink's `CSSVisibilityNonInterpolableValue::Visibility`
/// gives it: its start at 0 and before, its end at 1 and after, visible between (one of them is: no other pair is
/// interpolated).
pub fn visibility_at(from: u8, to: u8, p: f64) -> u8 {
    lilyframe_compiler::motion::mix_visibility(from, to, p)
}

fn is_length(kind: u8) -> bool {
    kind >= length::WIDTH && kind < length::WIDTH + length::COUNT as u8
}

/// A text leaf's kind (its text style's): its colour, font size, letter spacing, line height.
fn is_text(kind: u8) -> bool {
    matches!(kind, TEXT | FONT_SIZE | LETTER_SPACING | LINE_HEIGHT)
}

/// A field's value: a colour (packed RGBA), a transformation, or a length (a font's numbers and an opacity as pixels).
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

/// None as the core's default (all zero, its negative zeros made positive). The identity is a transformation since
/// document ABI 43 (a stacking context and a containing block), so it stays as it is.
fn canonical(t: [f64; 10]) -> [f64; 10] {
    if ui(&t).is_none() { [0.0; 10] } else { t }
}

fn points(v: f64) -> Value {
    Value { length: UiLength::Points(v), ..NONE }
}

fn of(kind: u8, v: &Values) -> Value {
    match kind {
        RGBA => Value { rgba: v.rgba, ..NONE },
        BORDER => Value { rgba: v.border_rgba, ..NONE },
        TEXT => Value { rgba: v.text_rgba, ..NONE },
        TRANSFORM => Value { transform: canonical(v.transform), ..NONE },
        OPACITY => points(1.0),
        FONT_SIZE => points(v.font[0]),
        LETTER_SPACING => points(v.font[2]),
        // In pixels (a multiple of the size; normal is none, which moves to nothing).
        LINE_HEIGHT if v.font[1] > 0.0 => points(v.font[1] * v.font[0]),
        LINE_HEIGHT => NONE,
        _ => Value { length: v.lengths[(kind - length::WIDTH) as usize], ..NONE },
    }
}

fn with(v: &mut Values, kind: u8, value: Value) {
    match kind {
        RGBA => v.rgba = value.rgba,
        BORDER => v.border_rgba = value.rgba,
        TEXT => v.text_rgba = value.rgba,
        TRANSFORM => v.transform = value.transform,
        OPACITY => {}
        FONT_SIZE => v.font[0] = value.length.value,
        LETTER_SPACING => v.font[2] = value.length.value,
        LINE_HEIGHT => {
            v.font[1] = if value.length.unit == UiLengthUnit::Auto || v.font[0] <= 0.0 { 0.0 } else { value.length.value / v.font[0] };
        }
        _ => v.lengths[(kind - length::WIDTH) as usize] = value.length,
    }
}

fn field_of(kind: u8) -> u32 {
    match kind {
        RGBA => field::RGBA,
        BORDER => field::BORDER_RGBA,
        TEXT => field::TEXT_RGBA,
        TRANSFORM => field::POSITION,
        OPACITY | FONT_SIZE | LETTER_SPACING | LINE_HEIGHT => 0,
        _ => length_field(kind),
    }
}

/// The patch fields that carry what differs between two nodes' values (the C# `LilyTransitionRunner.Changed`; the
/// identity and none differ since document ABI 43).
pub fn changed_fields(a: &Values, b: &Values) -> u32 {
    KINDS.filter(|&k| of(k, a) != of(k, b)).fold(0, |f, k| f | field_of(k))
}

/// Whether the core draws two transformations differently: since document ABI 37 it draws every one (rotations, skews
/// and flips through a pushed matrix), so whenever they differ (the identity and none too since document ABI 43: one is
/// a stacking context).
pub fn drawn_differently(a: &[f64; 10], b: &[f64; 10]) -> bool {
    canonical(*a) != canonical(*b)
}

/// Whether a box goes from untransformed to transformed or back (it becomes a stacking context, or stops being one).
fn toggles(a: &[f64; 10], b: &[f64; 10]) -> bool {
    ui(a).is_none() != ui(b).is_none()
}

/// Between two values at an eased progress: colours in premultiplied sRGB, transformations number by number, a font size
/// on quarter pixels, lengths (and spacings, line heights, opacities) of one unit by number, else the first before
/// halfway and the second after.
fn interpolate(kind: u8, from: Value, to: Value, p: f64) -> Value {
    if kind == VISIBILITY {
        return points(visibility_at(from.length.value as u8, to.length.value as u8, p) as f64);
    }
    if is_length(kind) {
        return Value { length: mix_length(kind, &from.length, &to.length, p), ..NONE };
    }
    match kind {
        FONT_SIZE => return points(mix_font_size(from.length.value, to.length.value, p)),
        LETTER_SPACING | LINE_HEIGHT | OPACITY => {
            return if interpolable(&from.length, &to.length) {
                let v = from.length.value + (to.length.value - from.length.value) * p;
                // An opacity kept within 0 and 1 when an easing overshoots, as Blink's style builder clamps it.
                points(if kind == OPACITY { v.clamp(0.0, 1.0) } else { v })
            } else if p < 0.5 {
                from
            } else {
                to
            };
        }
        TRANSFORM => {
            return Value { transform: canonical(raw(&interpolate_transform(&ui(&from.transform), &ui(&to.transform), p))), ..NONE };
        }
        _ => {}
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
    // (A colour that is the text's own goes with the text's, or at once: but the opacity folded in it by its own.)
    let follows = match kind {
        BORDER => BORDER_OF_TEXT,
        RGBA => FILL_OF_TEXT,
        _ => "",
    };
    if let Some(of_text) = specs.iter().find(|s| s.property == follows) {
        return Some(of_text).filter(|s| s.duration + s.delay > 0.0).or_else(|| specs.iter().rev().find(|s| s.property == "opacity"));
    }
    // (A colour inherited, with the parent's: none of the element's own is of it then, `node_motion`.)
    if kind == TEXT
        && let Some(of_parent) = specs.iter().find(|s| s.property == TEXT_OF_PARENT)
    {
        return Some(of_parent);
    }
    let names: &[&str] = match kind {
        FONT_SIZE if text_leaf => &["font-size", "font"],
        LETTER_SPACING if text_leaf => &["letter-spacing"],
        LINE_HEIGHT if text_leaf => &["line-height", "font"],
        RGBA if !text_leaf => &["background-color", "background", "opacity"],
        // (One side's alone moves by declarations: `declares_sides`.)
        BORDER if !text_leaf => &["border-color", "border", "opacity"],
        TEXT => &["color", "opacity"],
        TRANSFORM if !text_leaf => {
            &["transform", "translate", "rotate", "scale", "offset", "offset-distance", "offset-path", "offset-position", "offset-rotate", "offset-anchor"]
        }
        _ => &[],
    };
    specs.iter().rev().find(|s| s.property == "all" || names.contains(&s.property.as_str()))
}

/// Whether a transition is of a border or a background of the text's colour, with the text's.
fn follows(spec: &TransitionSpec) -> bool {
    spec.property == BORDER_OF_TEXT || spec.property == FILL_OF_TEXT
}

/// Whether a transition moves this property by declarations: one of its name, or its parent's of the colour it inherits.
fn declares(spec: &TransitionSpec, property: &str) -> bool {
    covers(spec, property) || property == "color" && spec.property == TEXT_OF_PARENT
}

/// Whether a transition, one of `specs`, is of the colour its element inherits, or of what is drawn in it.
fn moves_with_parent(spec: &TransitionSpec, specs: &[TransitionSpec]) -> bool {
    spec.is_of_a_colour_inherited() && specs.iter().any(|s| s.property == TEXT_OF_PARENT)
}

fn is_side_colour(property: &str) -> bool {
    matches!(property, "border-top-color" | "border-right-color" | "border-bottom-color" | "border-left-color")
}

/// The CSS properties a field's transition is of, as Chromium names them in its events: the longhands it moves (a
/// border's colour is its four sides'), `opacity` for one folded into the colours or a group opacity.
fn properties_of(kind: u8, property: &str) -> Vec<String> {
    if kind == VISIBILITY {
        return vec!["visibility".into()];
    }
    if kind == SHADOW {
        return vec!["box-shadow".into()];
    }
    if kind == COLUMNS || kind == ROWS {
        return vec![if kind == COLUMNS { "grid-template-columns" } else { "grid-template-rows" }.into()];
    }
    if kind == OUTLINE && property != "opacity" {
        return vec!["outline-color".into()];
    }
    if kind == DECLARED {
        return vec![property.to_string()];
    }
    if is_length(kind) {
        return vec![length_property(kind).to_string()];
    }
    if property == "opacity" || kind == OPACITY {
        return vec!["opacity".into()];
    }
    if property == BORDER_OF_TEXT || property == FILL_OF_TEXT {
        return vec!["color".into()];
    }
    let names = |list: &[&str]| -> Vec<String> { list.iter().map(|s| s.to_string()).collect() };
    match kind {
        FONT_SIZE => names(&["font-size"]),
        LETTER_SPACING => names(&["letter-spacing"]),
        LINE_HEIGHT => names(&["line-height"]),
        RGBA => names(&["background-color"]),
        BORDER => names(&["border-top-color", "border-right-color", "border-bottom-color", "border-left-color"]),
        TEXT => names(&["color"]),
        _ if matches!(property, "translate" | "rotate" | "scale") => vec![property.to_string()],
        // (Told of apart: `Running::told`.)
        _ if property.starts_with("offset") => Vec::new(),
        _ => names(&["transform"]),
    }
}

/// A node's group opacity set (a layer's alpha); true when it gained or lost one (the paint order's layers change).
fn set_group_opacity(page: &mut Page, n: usize, value: Option<f64>) -> bool {
    let Some(node) = page.nodes.get_mut(n) else { return false };
    if node.group_opacity == value {
        return false;
    }
    let toggled = node.group_opacity.is_none() != value.is_none();
    node.group_opacity = value;
    toggled
}

/// A text leaf whose size or line height moved: its element's own font (its strut, which the line's height is at least)
/// goes with it when it was the text's (the C# `FollowStrut`). True when the strut changed (sent with CONTENT).
fn follow_strut(page: &mut Page, leaf: usize, before: &TextStyle, after: &TextStyle) -> bool {
    let Some(parent) = page.nodes[leaf].parent else { return false };
    if before.font_size == after.font_size && before.line_height == after.line_height {
        return false;
    }
    let Some(strut) = page.nodes[parent].strut.as_deref_mut() else { return false };
    if strut.font_size != before.font_size || strut.line_height != before.line_height || strut.face != before.face {
        return false;
    }
    (strut.font_size, strut.line_height) = (after.font_size, after.line_height);
    true
}

/// A text leaf restyled to `target` but held where its transition is: its element's strut, given the target's font,
/// goes where the text is drawn instead (the C# `AlignStrut`). True when it changed.
pub fn align_strut(page: &mut Page, leaf: usize, target: &TextStyle) -> bool {
    let Some(parent) = page.nodes[leaf].parent else { return false };
    let (shown_size, shown_line) = (page.nodes[leaf].text_style.font_size, page.nodes[leaf].text_style.line_height);
    let Some(strut) = page.nodes[parent].strut.as_deref_mut() else { return false };
    if strut.font_size != target.font_size
        || strut.line_height != target.line_height
        || strut.face != target.face
        || (shown_size == strut.font_size && shown_line == strut.line_height)
    {
        return false;
    }
    (strut.font_size, strut.line_height) = (shown_size, shown_line);
    true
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
    // A transformation's functions at its ends, interpolated as Blink does (`TransformSource::blend`); None where one
    // is not known (its matrices are then blended).
    sources: Option<Box<(TransformSource, TransformSource)>>,
    // A box-shadow's lists: from, to, and where it started from (§3.1, as `reversing_start`).
    shadows: Option<Box<[Shadows; 3]>>,
    // A grid container's track lists, the same way.
    tracks: Option<Box<[String; 3]>>,
    // A property moved by declarations of the moment (`DECLARED`): its computed values as text, the same way.
    texts: Option<Box<[String; 3]>>,
    /// Nothing is between its two texts: what the element's transitions name it by (`lilyframe_compiler::motion::FLIPS`).
    flips: Option<Box<str>>,
    // As the page's scripts see it (CSS Transitions 2, a `CSSTransition`): its uid (`t<uid>`, shared by the runnings of
    // one transition: an element's text leaves, the colours an opacity folds into), the time it began (its generation:
    // the transitions of one style change share it), its time as a script set it (Web Animations: its rate, its time
    // held), whether a script controls it, cancelled it (its end written at the next advance), or changed its time
    // (written at the next advance though held).
    uid: u32,
    generation: f64,
    rate: f64,
    frozen: Option<f64>,
    scripted: bool,
    cancelled: bool,
    dirty: bool,
    // Scripts alone are told of it (`motion::TOLD`): nothing drawn reads it.
    told: bool,
    // Nor are they told of it: the colour its element inherits, moved with its parent's (`TEXT_OF_PARENT`).
    silent: bool,
}

impl Running {
    /// When it next has an event to report, on the motion clock: its start once its delay is over, then its end.
    fn next_report(&self) -> Option<f64> {
        let active = if self.started { self.duration } else { 0.0 };
        (self.frozen.is_none() && self.rate > 0.0).then(|| self.start - self.delay + (self.delay + active) / self.rate)
    }

    /// Its current time (Web Animations 1 §4.4.4): from the time it began (its delay starts there), at its rate, or as
    /// held.
    fn current(&self, now: f64) -> f64 {
        self.frozen.unwrap_or((now - (self.start - self.delay)) * self.rate)
    }

    /// How far into its duration it is (negative in its delay); as the clock gives it while no script changed its time.
    fn active_time(&self, now: f64) -> f64 {
        match self.frozen {
            None if self.rate == 1.0 => now - self.start,
            _ => self.current(now) - self.delay,
        }
    }

    fn progress(&self, now: f64) -> f64 {
        let active = self.active_time(now);
        // One of no duration: at its start until its delay is over (transitions fill backwards), then at its end.
        if self.duration <= 0.0 {
            if active >= 0.0 { 1.0 } else { 0.0 }
        } else {
            (active / self.duration).clamp(0.0, 1.0)
        }
    }

    fn at(&self, now: f64) -> Value {
        let p = self.easing.at(self.progress(now));
        match &self.sources {
            Some(s) => Value { transform: canonical(raw(&s.0.interpolate(&s.1, p).map(|m| m.to_ui()).unwrap_or_default())), ..NONE },
            None => interpolate(self.kind, self.from, self.to, p),
        }
    }

    /// Its box-shadow now (at its end once over; its start while delayed: transitions fill backwards).
    fn shadows_at(&self, now: f64) -> Option<Shadows> {
        let lists = self.shadows.as_deref()?;
        let progress = self.progress(now);
        if progress >= 1.0 {
            return Some(lists[1].clone());
        }
        let p = self.easing.at(progress);
        Some(lilyframe_compiler::motion::mix_shadows(&lists[0], &lists[1], p).unwrap_or_else(|| lists[(p >= 0.5) as usize].clone()))
    }

    /// Its track lists at a progress (at its end once over; its start while delayed).
    fn tracks_at(&self, progress: f64) -> Option<String> {
        let lists = self.tracks.as_deref()?;
        if progress >= 1.0 {
            return Some(lists[1].clone());
        }
        let p = self.easing.at(progress);
        Some(mix_tracks(&lists[0], &lists[1], p).unwrap_or_else(|| lists[(p >= 0.5) as usize].clone()))
    }

    /// Whether it is of an element an inline svg draws, not of the node's own (`motion::part_of`).
    fn is_of_a_part(&self) -> bool {
        self.kind == DECLARED && self.properties[0].starts_with(PART)
    }

    /// The value it gives its property now, when it moves it by declarations (`DECLARED`).
    fn text_at(&self, progress: f64) -> Option<String> {
        let texts = self.texts.as_deref()?;
        let end = |at: usize| Some(lilyframe_compiler::motion::unmarked(&texts[at]).to_string());
        if progress >= 1.0 {
            return end(1);
        }
        let p = self.easing.at(progress);
        let mixed = if self.flips.is_some() { None } else { between_named(&self.properties[0], &texts[0], &texts[1], p) };
        mixed.or_else(|| end(usize::from(p >= 0.5)))
    }

    /// Its transformation's maps now, for a box that leaves its plane (`Node::factors`); None: it is not one of a
    /// transformation, or one that says nothing of depth at either end.
    fn factors_at(&self, now: f64) -> Option<Option<Box<Factors>>> {
        let (from, to) = self.sources.as_deref().filter(|s| !s.0.is_flat() || !s.1.is_flat())?;
        let progress = self.progress(now);
        let shown = if progress >= 1.0 || self.cancelled { to.factors() } else { from.blend(to, self.easing.at(progress)).factors() };
        Some(shown.map(Box::new))
    }

    /// Its transformation's functions now (what a transition replacing it starts from), when it has them.
    fn source_at(&self, now: f64) -> Option<TransformSource> {
        self.sources.as_ref().map(|s| s.0.blend(&s.1, self.easing.at(self.progress(now))))
    }
}

/// A transformation's functions, given with its values `v` (`Page`'s TRANSFORM_SOURCE): those when they draw its very
/// matrix, none's when it has none, else not known (None).
fn source_of(given: Option<&TransformSource>, v: &Values) -> Option<TransformSource> {
    let matrix = canonical(v.transform);
    match given {
        Some(s) if canonical(raw(&s.matrix().map(|m| m.to_ui()).unwrap_or_default())) == matrix => Some(s.clone()),
        _ if ui(&matrix).is_none() => TransformSource::of(None, None, None, None, None, &lilyframe_compiler::compiler::transform::compiled_length),
        _ => None,
    }
}

/// Where these functions of a transformation put its element (`Values::transform`).
pub fn drawn_by(source: &TransformSource) -> [f64; 10] {
    canonical(raw(&source.matrix().map(|m| m.to_ui()).unwrap_or_default()))
}

/// Whether what animations drove of a node (`Animations::driven`) holds its transformation.
pub fn moved_it(driven: u64) -> bool {
    driven & mask_bit(TRANSFORM) != 0
}

/// The transitions of a page while they run (CSS Transitions 1 §3).
#[derive(Default)]
pub struct Transitions {
    running: Runnings,
    /// Their events (run, start, end, cancel) since they were last taken.
    pub events: Events,
    /// A node gained a group opacity or lost one since this was last cleared (the paint order's layers change).
    pub layers_changed: bool,
    /// The elements (their nodes) whose visibility a transition has otherwise than they are drawn, found by `advance`
    /// and `intercept_visibility`: the visibility to draw them with (None: as they compute it, the transition over),
    /// which their page's compilation gives them (`Page::animate_visibility`, by the view).
    pub visibility_wanted: Vec<(usize, Option<u8>)>,
    /// What the animations drive (`Animations::driven`, given by the view each frame): a transition of it is not drawn
    /// and none starts (CSS Transitions 1 §3 "Application of transitions": the animation's value overrides the
    /// transition's; Blink's `CalculateTransitionActiveInterpolations` drops the transition's interpolation of a property
    /// an animation affects, and `CanCalculateTransitionUpdateForProperty` starts none). It keeps running, its events
    /// with it.
    pub masked: HashMap<usize, u64>,
    /// A transition an animation drives ended: its end value was written (what the element computes, under the
    /// animation), which the view writes the animations over again in the same frame (their own values taken from it).
    pub ended_under_animation: bool,
    /// The last uid given to a transition (`Running::uid`).
    next_uid: u32,
    /// What is restyled is so for another moment of the page's animations and transitions (`View::draw_declarations_wanted`):
    /// no transition starts (CSS Transitions 1 §3: the before-change style has the animations' values of that moment).
    pub still: bool,
    /// The declarations the page's compilation has of each node's transitions (`declarations_wanted`).
    given: HashMap<usize, Vec<(String, String)>>,
    /// The transition being begun is its parent's for the scripts (`Running::silent`).
    silent: bool,
}

impl Transitions {
    /// Whether a transition runs: the window must be drawn again. (Not for one that scripts alone are told of, but at what it
    /// reports: `next_report`.)
    pub fn active(&self) -> bool {
        self.running.iter().any(|r| r.frozen.is_none() && !r.told || r.dirty || r.cancelled)
    }

    /// When those that ask for no frame next have an event to report, on the motion clock.
    pub fn next_report(&self) -> Option<f64> {
        self.running.iter().filter(|r| r.told).filter_map(Running::next_report).min_by(f64::total_cmp)
    }

    /// Whether one of them has now: `advance` is then due.
    pub fn due(&self, now: f64) -> bool {
        self.next_report().is_some_and(|at| at <= now)
    }

    /// How many run.
    pub fn count(&self) -> usize {
        self.running.count()
    }

    /// What runs, for FROGLIGHT_TRACE_ANIMATING: how many, and the first few (node, properties, start, duration).
    pub fn describe(&self) -> String {
        let mut s = format!("{} running", self.running.count());
        for r in self.running.iter().take(6) {
            s.push_str(&format!("; node {} {:?} start {:.3} dur {:.3} delay {:.3} frozen {:?} dirty {} cancelled {}", r.node,
                r.properties, r.start, r.duration, r.delay, r.frozen, r.dirty, r.cancelled));
        }
        s
    }

    /// The page's nodes numbered again (its scripts changed its tree): each transition follows its node, its events its
    /// element (a text leaf's); those of the nodes taken out end.
    pub fn renumber(&mut self, place: &dyn Fn(usize) -> Option<usize>) {
        self.running.retain_mut(|r| match place(r.node) {
            Some(n) => {
                r.target = if r.target == r.node { n } else { place(r.target).unwrap_or(n) };
                r.node = n;
                true
            }
            None => false,
        });
        self.given = std::mem::take(&mut self.given).into_iter().filter_map(|(n, list)| Some((place(n)?, list))).collect();
        self.masked = std::mem::take(&mut self.masked).into_iter().filter_map(|(n, driven)| Some((place(n)?, driven))).collect();
    }

    /// What a change gave a property the host does not move by itself (`Page::take_changes`): its values before (as
    /// drawn) and after (CSS Transitions 1 §3). A transition of it starts from the one to the other where the element's
    /// name it for longer than 0 with their delay and both have values between them; one running to `after` already goes
    /// on; one going back to where it started is shortened (§3.1). Its value of each moment is a declaration of its
    /// element (`declarations_wanted`). One that is `allow-discrete` needs none between (`FLIPS`).
    pub fn intercept_declared(&mut self, now: f64, node: usize, specs: Option<&[TransitionSpec]>, property: &str, before: &str, after: &str) {
        let told = property.starts_with(TOLD);
        let (property, flips) = match property.strip_prefix(FLIPS).and_then(|p| p.split_once(FLIPS)) {
            Some((property, named)) => (property, Some(named)),
            None => (property.trim_start_matches(TOLD), None),
        };
        let old = self.running.of(node).find(|(_, r)| r.kind == DECLARED && r.node == node && r.properties[0] == property).map(|(at, _)| at);
        if old.is_some_and(|i| self.running[i].texts.as_ref().is_some_and(|t| t[1] == after)) {
            return;
        }
        let spec = specs.unwrap_or(&[]).iter().rev().find(|s| flips.map_or_else(|| declares(s, part_of(property).map_or(property, |(_, name)| name)), |named| s.property == named));
        // (Where the running one is now, not where the frame before drew it.)
        let from = match old {
            Some(i) => self.running[i].text_at(self.running[i].progress(now)).unwrap_or_else(|| before.to_string()),
            None => before.to_string(),
        };
        let (mut duration, mut delay, mut shortening, mut reversing_start) = spec.map_or((0.0, 0.0, 1.0, String::new()), |s| (s.duration, s.delay, 1.0, from.clone()));
        if let Some(r) = old.map(|i| &self.running[i])
            && let Some(texts) = r.texts.as_deref()
            && texts[2] == after
        {
            shortening = (r.easing.at(r.progress(now)) * r.shortening + (1.0 - r.shortening)).abs().clamp(0.0, 1.0);
            duration *= shortening;
            if delay < 0.0 {
                delay *= shortening;
            }
            reversing_start = texts[1].clone();
        }
        self.remove_where(now, node, |r| r.kind == DECLARED && r.properties[0] == property);
        let Some(spec) = spec.filter(|_| duration + delay > 0.0 && (from != after || flips.is_some()) && (flips.is_some() || between_named(property, &from, after, 0.5).is_some())) else { return };
        if property.starts_with("border-") && property.ends_with("-width") {
            // The host's own of a border's thickness, begun as its line came, is this one: scripts, told of it already or
            // not, hear of no end.
            let own: Vec<usize> = self.running.of(node).rev().filter(|(_, r)| r.node == node && lengths_of(property).contains(&r.kind)).map(|(at, _)| at).collect();
            own.into_iter().for_each(|at| drop(self.running.remove(at)));
        }
        let silent = spec.property == TEXT_OF_PARENT;
        let spec = TransitionSpec { property: property.to_string(), ..spec.clone() };
        self.silent = silent;
        self.begin(now, node, DECLARED, NONE, NONE, (duration, delay, shortening, NONE), &spec, node);
        self.silent = false;
        if let Some(r) = self.running.last_mut() {
            (r.texts, r.told, r.flips) = (Some(Box::new([from, after.to_string(), reversing_start])), told, flips.map(Box::from));
        }
    }

    /// Whether a transition moves a corner of this node by declarations (a percentage): its radii in pixels are then
    /// what these give them.
    fn declares_corners(&self, node: usize) -> bool {
        self.running.of(node).any(|(_, r)| r.kind == DECLARED && r.node == node && r.properties[0].ends_with("-radius"))
    }

    /// The colours and other fields a transition moves by declarations for this node (`mask_bit`): they are then not the host's to
    /// move.
    fn declares_colours(&self, node: usize) -> u64 {
        self.running.of(node).filter(|(_, r)| r.kind == DECLARED && r.node == node).fold(0, |all, (_, r)| {
            all | match r.properties[0].as_str() {
                "color" => mask_bit(TEXT),
                "background-color" => mask_bit(RGBA),
                "outline-color" => mask_bit(OUTLINE),
                "grid-template-columns" => mask_bit(COLUMNS),
                "grid-template-rows" => mask_bit(ROWS),
                // (What says where it is on a path, switched halfway: its transformation is what that makes it.)
                property if property.starts_with("offset-") && r.flips.is_some() => mask_bit(TRANSFORM),
                property if is_side_colour(property) => mask_bit(BORDER),
                property if property.starts_with("border-") && property.ends_with("-width") => lengths_of(property).iter().fold(0, |all, &kind| all | mask_bit(kind)),
                _ => 0,
            }
        })
    }

    /// The nodes whose transitions give them other declarations now than the page's compilation has of them, with those
    /// (none once over).
    pub fn declarations_wanted(&self, now: f64) -> std::collections::BTreeMap<usize, Vec<(String, String)>> {
        let mut lists: std::collections::BTreeMap<usize, Vec<(String, String)>> = self.given.keys().map(|&n| (n, Vec::new())).collect();
        for r in self.running.iter().filter(|r| r.kind == DECLARED && !r.cancelled && !r.told) {
            if let Some(text) = r.text_at(r.progress(now)) {
                lists.entry(r.node).or_default().push((r.properties[0].clone(), text));
            }
        }
        lists.retain(|n, list| self.given.get(n).map_or(!list.is_empty(), |given| given != list));
        lists
    }

    /// The declarations the page's compilation has of a node's transitions.
    pub fn declarations_of(&self, node: usize) -> Vec<(String, String)> {
        self.given.get(&node).cloned().unwrap_or_default()
    }

    /// The page's compilation has these declarations of a node's transitions now.
    pub fn declarations_given(&mut self, node: usize, list: Vec<(String, String)>) {
        if list.is_empty() {
            self.given.remove(&node);
        } else {
            self.given.insert(node, list);
        }
    }

    /// What the transitions of this element give one of its properties now, as `getComputedStyle` says it (CSS Transitions
    /// 1 §3: the computed value is the transition's), its percentages in a transformation those of a box of this `size`;
    /// None for a property none of them moves.
    pub fn computed_value(&self, now: f64, node: usize, property: &str, size: Option<[f64; 2]>) -> Option<String> {
        let of = |kind: u8| {
            self.running.of(node).map(|(_, r)| r).find(|r| r.kind == kind && !r.cancelled && !self.is_masked(node, kind))
        };
        let declared = self.running.of(node).map(|(_, r)| r).find(|r| r.kind == DECLARED && r.node == node && !r.cancelled && r.properties[0] == property);
        if let Some(r) = declared {
            let text = r.text_at(r.progress(now));
            return match size {
                Some(size) if matches!(property, "transform-origin" | "perspective-origin") => text.map(|text| lilyframe_compiler::compiler::place_in(&text, size)),
                _ => text,
            };
        }
        // (What says where a box is on its path is not known but by those.)
        if property.starts_with("offset-") {
            return None;
        }
        let mut k = beneath(&Held::default());
        let mut source = None;
        let kinds = lilyframe_compiler::motion::lengths_of(property);
        if !kinds.is_empty() {
            // (All of them, or those that stay where they are are not known here.)
            let mut lengths = vec![UiLength::Points(0.0); length::COUNT];
            for &kind in kinds {
                lengths[usize::from(kind - length::WIDTH)] = of(kind)?.at(now).length;
            }
            k.lengths = Some(lengths);
        }
        let text = |size: f64, line_height: f64, letter_spacing: f64| Some(KeyframeFont { size, line_height, letter_spacing });
        match property {
            _ if !kinds.is_empty() => {}
            "background-color" => k.rgba = of(RGBA)?.at(now).rgba,
            _ if is_side_colour(property) => k.border_rgba = of(BORDER)?.at(now).rgba,
            "color" => k.text_rgba = of(TEXT)?.at(now).rgba,
            "outline-color" => return Some(lilyframe_compiler::motion::css_color(of(OUTLINE)?.at(now).rgba)),
            "opacity" => k.opacity = of(OPACITY)?.at(now).length.value,
            "visibility" => k.visibility = of(VISIBILITY)?.at(now).length.value as u8,
            "font-size" => k.font = text(of(FONT_SIZE)?.at(now).length.value, 0.0, 0.0),
            "letter-spacing" => k.font = text(0.0, 0.0, of(LETTER_SPACING)?.at(now).length.value),
            "line-height" => k.font = text(1.0, of(LINE_HEIGHT)?.at(now).length.value, 0.0),
            "box-shadow" => k.shadows = of(SHADOW)?.shadows_at(now),
            _ if lilyframe_compiler::motion::fields_of(property) & afield::TRANSFORM != 0 => {
                let r = of(TRANSFORM)?;
                source = r.source_at(now);
                k.transform = ui(&r.at(now).transform);
            }
            _ => return None,
        }
        lilyframe_compiler::motion::css_value_in(property, &k, source.as_ref(), size)
    }

    /// Whether one moves this node.
    pub fn moves(&self, node: usize) -> bool {
        self.running.of(node).any(|(_, r)| r.node == node)
    }

    // Whether an animation drives this kind of this node (`masked`).
    fn is_masked(&self, node: usize, kind: u8) -> bool {
        self.masked.get(&node).is_some_and(|m| m & mask_bit(kind) != 0)
    }

    fn find(&self, node: usize, kind: u8) -> Option<usize> {
        self.running.of(node).find(|(_, r)| r.node == node && r.kind == kind).map(|(at, _)| at)
    }

    // A transition's event for each of its properties (§6.1): its elapsed time how far a negative delay put it in at its
    // run and its start, its duration at its end, the time it ran when cancelled.
    fn emit(events: &mut Events, r: &Running, kind: &'static str, now: f64) {
        if r.silent {
            return;
        }
        let elapsed = match kind {
            "transitionend" => r.duration,
            "transitioncancel" => r.active_time(now).clamp(0.0, r.duration),
            _ => (-r.delay).max(0.0).min(r.duration),
        };
        let at = match kind {
            "transitionrun" => r.generation,
            "transitioncancel" => f64::NEG_INFINITY,
            _ => {
                let from = if kind == "transitionend" { r.duration } else { (-r.delay).max(0.0) };
                due(now, r.active_time(now) - from, r.rate, r.frozen.is_some())
            }
        };
        for property in &r.properties {
            events.add(r.target, kind, property, elapsed, (at, r.generation));
        }
    }

    // Those of a node removed before their end: cancelled (§6), or ended when their time was up already.
    fn remove_where(&mut self, now: f64, node: usize, matches: impl Fn(&Running) -> bool) {
        let found: Vec<usize> = self.running.of(node).rev().filter(|(_, r)| r.node == node && matches(r)).map(|(at, _)| at).collect();
        for at in found {
            let r = self.running.remove(at);
            if r.cancelled {
                // (Cancelled by a script: its transitioncancel was given then.)
                continue;
            }
            if r.active_time(now) >= r.duration {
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
        self.remove_where(now, node, |r| r.kind == kind);
    }

    /// An element going from `current` to `target` (a state, or anything restyling it): the values to give it now, its
    /// transitioned fields where they are at this moment (the transitions started or retargeted to the target), the
    /// others at the target. `specs` are the after-change style's transitions; `sources` its transformation's
    /// functions before and after (`Node::transform_source`), which a transition of it interpolates as Blink does.
    pub fn intercept(
        &mut self,
        now: f64,
        node: usize,
        specs: Option<&[TransitionSpec]>,
        current: &Values,
        target: &Values,
        sources: (Option<&TransformSource>, Option<&TransformSource>),
    ) -> Values {
        self.intercept_kinds(now, node, node, specs, false, current, target, sources)
    }

    /// A text leaf's colour and font going from `current` to `target` (`parent` its element, which its events go to, whose
    /// transitions `specs` are): its colour and font at this moment (`Values::of_text`). A line height of a length, not
    /// moving itself, keeps the target's pixels over the size drawn now.
    #[allow(clippy::too_many_arguments)]
    pub fn intercept_text(
        &mut self,
        now: f64,
        leaf: usize,
        parent: Option<usize>,
        specs: Option<&[TransitionSpec]>,
        line_height_fixed: bool,
        current: &Values,
        target: &Values,
    ) -> Values {
        let mut shown = self.intercept_kinds(now, leaf, parent.unwrap_or(leaf), specs, true, current, target, (None, None));
        if line_height_fixed && self.find(leaf, LINE_HEIGHT).is_none() && target.font[1] > 0.0 && shown.font[0] > 0.0 {
            shown.font[1] = target.font[1] * target.font[0] / shown.font[0];
        }
        shown
    }

    #[allow(clippy::too_many_arguments)]
    fn intercept_kinds(
        &mut self,
        now: f64,
        node: usize,
        event_target: usize,
        specs: Option<&[TransitionSpec]>,
        leaf_kinds: bool,
        current: &Values,
        target: &Values,
        sources: (Option<&TransformSource>, Option<&TransformSource>),
    ) -> Values {
        let mut shown = *target;
        let Some(specs) = specs.filter(|s| !s.is_empty()) else {
            self.remove_where(now, node, |r| is_text(r.kind) == leaf_kinds && !matches!(r.kind, VISIBILITY | SHADOW | OUTLINE) && !r.is_of_a_part());
            return shown;
        };
        // (Those the after-change style no longer names end, §3.)
        self.remove_where(now, node, |r| {
            r.kind == DECLARED && !r.is_of_a_part() && !specs.iter().any(|s| r.flips.as_deref().map_or_else(|| declares(s, &r.properties[0]), |named| s.property == named))
        });
        let corners = self.declares_corners(node);
        let colours = self.declares_colours(event_target);
        for kind in KINDS {
            // A text leaf's colour and font are its text style's (intercept_text); a box's style carries none of these,
            // nor its group opacity (intercept_opacity).
            if is_text(kind) != leaf_kinds || kind == OPACITY {
                continue;
            }
            // Driven by an animation: no transition starts, a running one is left as it is (`masked`).
            if self.is_masked(node, kind) {
                continue;
            }
            // (A border or a background of the text's colour with it.)
            if colours != 0 && (colours & mask_bit(kind) != 0 || colours & mask_bit(TEXT) != 0 && spec(specs, kind, leaf_kinds).is_some_and(|s| follows(s))) {
                self.remove(now, node, kind);
                continue;
            }
            let old = self.find(node, kind);
            if old.is_none() && (self.still || corners && is_length(kind) && length_property(kind).ends_with("-radius")) {
                continue;
            }
            let mut from = match old {
                Some(i) => self.running[i].at(now),
                None => of(kind, current),
            };
            let to = of(kind, target);
            // A transformation's functions at both ends (CSS Transforms 2 §10), when known: from where a running
            // transition of it is, or the element's before; to its after. Its transform-origin moves with them only
            // when a transition names it, as Blink transitions it as a property of its own.
            let sources = match kind {
                TRANSFORM => {
                    let before = match old {
                        Some(i) => self.running[i].source_at(now),
                        None => source_of(sources.0, current),
                    };
                    match (before, source_of(sources.1, target)) {
                        (Some(mut a), Some(b)) => {
                            if !specs.iter().any(|s| s.property == "transform-origin" || s.property == "all") {
                                a.origin = b.origin;
                            }
                            from = Value { transform: canonical(raw(&a.matrix().map(|m| m.to_ui()).unwrap_or_default())), ..NONE };
                            Some(Box::new((a, b)))
                        }
                        _ => None,
                    }
                }
                _ => None,
            };
            // The same value: no transition (two functions drawing one matrix are not, rotate(0) and rotate(360deg)).
            let same = match &sources {
                Some(s) => s.0 == s.1,
                None => from == to,
            };
            if same && old.is_none() {
                continue;
            }
            let mut found = spec(specs, kind, leaf_kinds);
            // (The opacity folded in a colour its element inherits is the element's own, not its parent's to move.)
            if from.rgba >> 8 == to.rgba >> 8 && found.is_some_and(|s| moves_with_parent(s, specs)) {
                found = specs.iter().rev().find(|s| s.property == "opacity");
            }
            let Some(spec) = found else {
                self.remove(now, node, kind);
                continue;
            };
            // auto, or pixels against a percentage (a line height of normal): no transition, the new value at once
            // (§2.1).
            if (is_length(kind) || kind == LINE_HEIGHT) && !interpolable(&from.length, &to.length) {
                self.remove(now, node, kind);
                continue;
            }
            if let Some(i) = old
                && self.running[i].to == to
                && self.running[i].sources.as_ref().map(|s| &s.1) == sources.as_ref().map(|s| &s.1)
            {
                // Already going there (§3: a running transition to the same value goes on).
                with(&mut shown, kind, from);
                continue;
            }
            let Some((duration, delay, shortening, reversing_start)) = self.timing(now, old, spec, from, to) else { continue };
            self.remove(now, node, kind);
            // (Its combined duration not over 0: the new value at once, §3.)
            if duration + delay <= 0.0 || same {
                continue;
            }
            // (Of the parts of a transformation, those that change and that a transition names.)
            let names = sources.as_ref().map(|s| {
                let parts = [
                    ("transform", s.0.list != s.1.list),
                    ("translate", s.0.translate != s.1.translate),
                    ("rotate", s.0.rotate != s.1.rotate),
                    ("scale", s.0.scale != s.1.scale),
                ];
                let named = parts.iter().filter(|(name, other)| *other && specs.iter().any(|s| s.covers(name))).map(|(name, _)| name.to_string());
                named.collect::<Vec<_>>()
            });
            // (What moves with the parent's colour is a transition of the parent alone, for the scripts.)
            let names = names.or_else(|| moves_with_parent(spec, specs).then(Vec::new));
            self.begin_named(now, node, kind, from, to, (duration, delay, shortening, reversing_start), spec, event_target, names);
            if let Some(r) = self.running.last_mut() {
                r.sources = sources;
            }
            with(&mut shown, kind, from);
        }
        shown
    }

    /// Gives an element the maps its transformation's transition has at this moment, in depth (`Node::factors`); whether
    /// they are others than those it had.
    pub fn draw_depth(&self, now: f64, node: usize, page: &mut Page) -> bool {
        let Some(factors) = self.find(node, TRANSFORM).and_then(|i| self.running[i].factors_at(now)) else { return false };
        if self.is_masked(node, TRANSFORM) || page.nodes[node].factors == factors {
            return false;
        }
        page.nodes[node].factors = factors;
        true
    }

    // A new transition's duration and delay, shortened when it goes back towards where the running one started (§3.1:
    // as long as the way back took to come, no longer), its shortening factor and where it starts from.
    fn timing(&self, now: f64, old: Option<usize>, spec: &TransitionSpec, from: Value, to: Value) -> Option<(f64, f64, f64, Value)> {
        let (mut duration, mut delay, mut shortening, mut reversing_start) = (spec.duration, spec.delay, 1.0, from);
        if let Some(i) = old
            && self.running[i].reversing_start == to
        {
            let r = &self.running[i];
            let output = r.easing.at(r.progress(now));
            shortening = (output * r.shortening + (1.0 - r.shortening)).abs().clamp(0.0, 1.0);
            duration *= shortening;
            if delay < 0.0 {
                delay *= shortening;
            }
            reversing_start = r.to;
        }
        Some((duration, delay, shortening, reversing_start))
    }

    #[allow(clippy::too_many_arguments)]
    fn begin(&mut self, now: f64, node: usize, kind: u8, from: Value, to: Value, timing: (f64, f64, f64, Value), spec: &TransitionSpec, target: usize) {
        self.begin_named(now, node, kind, from, to, timing, spec, target, None);
    }

    #[allow(clippy::too_many_arguments)]
    fn begin_named(&mut self, now: f64, node: usize, kind: u8, from: Value, to: Value, timing: (f64, f64, f64, Value), spec: &TransitionSpec, target: usize, names: Option<Vec<String>>) {
        let (duration, delay, shortening, reversing_start) = timing;
        let properties = names.unwrap_or_else(|| properties_of(kind, &spec.property));
        // One transition of the style change for the scripts: its element's runnings of the same properties begun now.
        let uid = match self.running.of(target).find(|(_, r)| r.target == target && r.generation == now && r.properties == properties) {
            Some((_, r)) => r.uid,
            None => {
                self.next_uid += 1;
                self.next_uid
            }
        };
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
            target,
            properties,
            started: false,
            sources: None,
            shadows: None,
            tracks: None,
            texts: None,
            flips: None,
            uid,
            generation: now,
            rate: 1.0,
            frozen: None,
            scripted: false,
            cancelled: false,
            dirty: false,
            told: false,
            silent: self.silent,
        };
        Self::emit(&mut self.events, &started, "transitionrun", now);
        self.running.push(started);
    }

    /// A node whose visibility as drawn changed (its colours faded in or out by its compiler, which folds its visibility
    /// into them): its colours given at once, as Blink switches its visibility (its colours do not change), the running
    /// transitions of them ended there. `current` takes the target's colours (nothing to move from).
    pub fn switch_colours(&mut self, now: f64, node: usize, current: &mut Values, target: &Values) {
        self.remove_where(now, node, |r| matches!(r.kind, RGBA | BORDER | TEXT));
        (current.rgba, current.border_rgba, current.text_rgba) = (target.rgba, target.border_rgba, target.text_rgba);
    }

    /// An element after a change, its visibility as drawn and as it computes it (`Node::visibility`): while they differ
    /// (its compiler held what was drawn, a transition of its visibility naming it, CSS Transitions 1 §3), a transition
    /// runs from what is drawn to what it computes, at each moment drawn as Blink's `CSSVisibilityInterpolationType`
    /// gives it (`visibility_at`: a box hidden by a state stays visible until its transition's end, a box shown by one
    /// is from its start). A transition going there already goes on (what is drawn may be its end already); one going
    /// elsewhere is replaced by one from what is drawn (shortened when it goes back, §3.1), or cancelled when the
    /// element is drawn as it computes.
    pub fn intercept_visibility(&mut self, now: f64, node: usize, specs: Option<&[TransitionSpec]>, visibility: [u8; 2]) {
        if self.is_masked(node, VISIBILITY) {
            return;
        }
        let [drawn, computed] = visibility;
        let to = points(computed as f64);
        let old = self.find(node, VISIBILITY);
        if old.is_some_and(|i| self.running[i].to == to) {
            return;
        }
        if drawn == computed {
            self.remove(now, node, VISIBILITY);
            return;
        }
        let from = points(drawn as f64);
        let spec = specs.unwrap_or(&[]).iter().rev().find(|s| s.covers("visibility"));
        let timing = spec.and_then(|spec| self.timing(now, old, spec, from, to));
        self.remove(now, node, VISIBILITY);
        match (spec, timing) {
            (Some(spec), Some(timing)) if timing.0 + timing.1 > 0.0 => self.begin(now, node, VISIBILITY, from, to, timing, spec, node),
            // (None runs: drawn as it computes.)
            _ => self.visibility_wanted.push((node, None)),
        }
    }

    /// A box's box-shadow changed from `before` (as drawn) to `after` (CSS Transitions 1 §3): the shadows to draw it with
    /// now when a transition of it runs, where its element's transitions name `box-shadow` (or all) for longer than 0
    /// with their delay and the lists interpolate (`mix_shadows`: a pair of shadows one inset and one not do not, and the
    /// value changes at once, as in Blink); None to draw `after`. One running to `after` already goes on; one going
    /// back to where it started is shortened (§3.1).
    pub fn intercept_shadows(&mut self, now: f64, node: usize, specs: Option<&[TransitionSpec]>, before: &[lilyframe_compiler::node::Shadow], after: &[lilyframe_compiler::node::Shadow]) -> Option<Shadows> {
        if self.is_masked(node, SHADOW) {
            return None;
        }
        let old = self.find(node, SHADOW);
        if let Some(i) = old
            && self.running[i].shadows.as_ref().is_some_and(|l| l[1] == after)
        {
            return self.running[i].shadows_at(now);
        }
        let spec = specs.unwrap_or(&[]).iter().rev().find(|s| s.covers("box-shadow"));
        let interpolable = before != after && !(self.still && old.is_none()) && lilyframe_compiler::motion::mix_shadows(before, after, 0.5).is_some();
        let (Some(spec), true) = (spec, interpolable) else {
            self.remove(now, node, SHADOW);
            return None;
        };
        // Going back to where the running one started: shortened by how far that one got (§3.1).
        let (mut duration, mut delay, mut shortening, mut reversing_start) = (spec.duration, spec.delay, 1.0, before.to_vec());
        if let Some(r) = old.map(|i| &self.running[i])
            && let Some(lists) = r.shadows.as_deref()
            && lists[2] == after
        {
            let output = r.easing.at(r.progress(now));
            shortening = (output * r.shortening + (1.0 - r.shortening)).abs().clamp(0.0, 1.0);
            duration *= shortening;
            if delay < 0.0 {
                delay *= shortening;
            }
            reversing_start = lists[1].clone();
        }
        self.remove(now, node, SHADOW);
        if duration + delay <= 0.0 {
            return None;
        }
        self.begin(now, node, SHADOW, NONE, NONE, (duration, delay, shortening, NONE), spec, node);
        let r = self.running.last_mut()?;
        r.shadows = Some(Box::new([before.to_vec(), after.to_vec(), reversing_start]));
        r.shadows_at(now)
    }

    /// A grid container's track list on an axis (0 `grid-template-columns`, 1 `-rows`) changed from `before` (as drawn)
    /// to `after` (CSS Transitions 1 §3): the list to lay it out with now when a transition of it runs, where its
    /// element's transitions name the property, `grid-template` or `grid` (or all) for longer than 0 with their delay
    /// and the lists interpolate (`mix_tracks`: as many tracks); None to lay out `after` (a discrete change does not
    /// transition, as in Chromium without `transition-behavior: allow-discrete`). One running to `after` already goes
    /// on; one going back to where it started is shortened (§3.1).
    pub fn intercept_tracks(&mut self, now: f64, node: usize, specs: Option<&[TransitionSpec]>, axis: usize, before: &str, after: &str) -> Option<String> {
        let kind = if axis == 0 { COLUMNS } else { ROWS };
        if self.is_masked(node, kind) {
            return None;
        }
        if self.declares_colours(node) & mask_bit(kind) != 0 {
            self.remove(now, node, kind);
            return None;
        }
        let old = self.find(node, kind);
        if let Some(i) = old
            && self.running[i].tracks.as_ref().is_some_and(|l| l[1] == after)
        {
            let r = &self.running[i];
            return r.tracks_at(r.progress(now));
        }
        let names = [if axis == 0 { "grid-template-columns" } else { "grid-template-rows" }, "grid-template", "grid"];
        let spec = specs.unwrap_or(&[]).iter().rev().find(|s| names.iter().any(|&p| s.covers(p)));
        // (Not where all there is between is one, then the other.)
        let moves = || mix_tracks(before, after, 0.25).is_some_and(|early| early != before) || mix_tracks(before, after, 0.75).is_some_and(|late| late != after);
        let interpolable = before != after && !(self.still && old.is_none()) && moves();
        let (Some(spec), true) = (spec, interpolable) else {
            self.remove(now, node, kind);
            return None;
        };
        // Going back to where the running one started: shortened by how far that one got (§3.1).
        let (mut duration, mut delay, mut shortening, mut reversing_start) = (spec.duration, spec.delay, 1.0, before.to_string());
        if let Some(r) = old.map(|i| &self.running[i])
            && let Some(lists) = r.tracks.as_deref()
            && lists[2] == after
        {
            let output = r.easing.at(r.progress(now));
            shortening = (output * r.shortening + (1.0 - r.shortening)).abs().clamp(0.0, 1.0);
            duration *= shortening;
            if delay < 0.0 {
                delay *= shortening;
            }
            reversing_start = lists[1].clone();
        }
        self.remove(now, node, kind);
        if duration + delay <= 0.0 {
            return None;
        }
        self.begin(now, node, kind, NONE, NONE, (duration, delay, shortening, NONE), spec, node);
        let r = self.running.last_mut()?;
        r.tracks = Some(Box::new([before.to_string(), after.to_string(), reversing_start]));
        r.tracks_at(r.progress(now))
    }

    /// Whether a transition moves a node's track list on an axis (0 columns, 1 rows): its grid strings are then those
    /// of this moment.
    pub fn moves_tracks(&self, node: usize, axis: usize) -> bool {
        self.find(node, if axis == 0 { COLUMNS } else { ROWS }).is_some()
    }

    /// A box's outline colour changed from `before` (as drawn) to `after` (CSS Transitions 1 §3): the colour to draw it
    /// with now when a transition of it runs, where its element's transitions name `outline-color`, `outline` (or all;
    /// `opacity` too, which its compiler folds into it, as a border's) for longer than 0 with their delay; None to draw
    /// `after`. One running to `after` already goes on; one going back to where it started is shortened (§3.1).
    pub fn intercept_outline(&mut self, now: f64, node: usize, specs: Option<&[TransitionSpec]>, before: u32, after: u32) -> Option<u32> {
        let old = self.find(node, OUTLINE);
        if self.declares_colours(node) & mask_bit(OUTLINE) != 0 {
            self.remove(now, node, OUTLINE);
            return None;
        }
        let (from, to) = (Value { rgba: before, ..NONE }, Value { rgba: after, ..NONE });
        if let Some(i) = old
            && self.running[i].to == to
        {
            return Some(self.running[i].at(now).rgba);
        }
        let names = ["outline-color", "outline", "opacity"];
        let spec = specs.unwrap_or(&[]).iter().rev().find(|s| names.iter().any(|&p| s.covers(p)));
        let (Some(spec), true) = (spec, before != after && !(self.still && old.is_none())) else {
            self.remove(now, node, OUTLINE);
            return None;
        };
        let timing = self.timing(now, old, spec, from, to)?;
        self.remove(now, node, OUTLINE);
        if timing.0 + timing.1 <= 0.0 {
            return None;
        }
        self.begin(now, node, OUTLINE, from, to, timing, spec, node);
        Some(before)
    }

    /// A box's group opacity going from `current` to `target` (None: none, 1): the opacity to give it now, where its
    /// opacity transition is at this moment when its element's transitions name `opacity`; the target otherwise. The node
    /// keeps a group opacity while one moves (the C# `InterceptOpacity`).
    pub fn intercept_opacity(&mut self, now: f64, node: usize, specs: Option<&[TransitionSpec]>, current: Option<f64>, target: Option<f64>) -> Option<f64> {
        if self.is_masked(node, OPACITY) {
            return target;
        }
        let old = self.find(node, OPACITY);
        let from = match old {
            Some(i) => self.running[i].at(now),
            None => points(current.unwrap_or(1.0)),
        };
        let to = points(target.unwrap_or(1.0));
        let spec = specs.unwrap_or(&[]).iter().rev().find(|s| s.property == "opacity" || s.property == "all");
        let Some(spec) = spec.filter(|_| from != to && !(self.still && old.is_none())) else {
            self.remove(now, node, OPACITY);
            return target;
        };
        if let Some(i) = old
            && self.running[i].to == to
        {
            return Some(from.length.value);
        }
        let Some(timing) = self.timing(now, old, spec, from, to) else { return target };
        self.remove(now, node, OPACITY);
        if timing.0 + timing.1 <= 0.0 {
            return target;
        }
        self.begin(now, node, OPACITY, from, to, timing, spec, node);
        Some(from.length.value)
    }

    /// The values of this moment given to the nodes the transitions move (their styles; a text leaf's colour and font on
    /// its text style, its element's strut with it; a box's group opacity); returns each node changed with the fields to
    /// send (a text leaf's colour alone as TEXT_RGBA, its font as CONTENT), and whether it became transformed or stopped
    /// being so (a stacking context then, or no longer). Ended transitions are done (their nodes at their targets).
    pub fn advance(&mut self, now: f64, page: &mut Page) -> Vec<(usize, u32, bool)> {
        let mut fields: HashMap<usize, (u32, bool)> = HashMap::new();
        // Text leaves: their text style's values, given at once (a line height in pixels over the size of this moment).
        let mut texts: Vec<(usize, Values, Option<f64>)> = Vec::new();
        let mut text_of: HashMap<usize, usize> = HashMap::new();
        self.running.compact();
        for i in (0..self.running.end()).rev() {
            let Some(r) = self.running.get(i) else { continue };
            // Cancelled by a script: its effect taken away, the element at what it computes (its end), as Blink does.
            let progress = if r.cancelled { 1.0 } else { r.progress(now) };
            let value = if progress >= 1.0 { r.to } else { r.at(now) };
            let (node, kind) = (r.node, r.kind);
            let depth = r.factors_at(now);
            // One an animation drives runs on, not drawn (`masked`); at its end its value is the element's, under the
            // animation (written, and the animations written over it again: `ended_under_animation`).
            let masked = self.is_masked(node, kind);
            self.ended_under_animation |= masked && progress >= 1.0;
            if node < page.nodes.len() && (!masked || progress >= 1.0) {
                if kind == SHADOW {
                    // Its box-shadow of this moment, which the host paints (nothing for the core).
                    if let Some(list) = r.shadows_at(now) {
                        page.nodes[node].shadows = (!list.is_empty()).then(|| Box::new(list));
                    }
                } else if kind == COLUMNS || kind == ROWS {
                    // Its track list of this moment: the core reads its grid strings with its display.
                    let axis = (kind == ROWS) as usize;
                    if let Some(tracks) = r.tracks_at(progress)
                        && let Some(grid) = page.nodes[node].grid.as_deref_mut()
                        && grid[axis] != tracks
                    {
                        grid[axis] = tracks;
                        fields.entry(node).or_default().0 |= field::DISPLAY;
                    }
                } else if kind == DECLARED {
                    // (Its value of this moment is a declaration of its element: `declarations_wanted`.)
                } else if kind == OUTLINE {
                    // Its outline's colour of this moment, which the host paints (nothing for the core).
                    if let Some(outline) = page.nodes[node].outline.as_deref_mut() {
                        outline.rgba = value.rgba;
                    }
                } else if kind == VISIBILITY {
                    // Its visibility of this moment, or the one it computes once over: drawn by its page's compilation
                    // when it is not drawn so (`visibility_wanted`).
                    let [drawn, computed] = page.nodes[node].visibility;
                    let at = value.length.value as u8;
                    let wanted = (progress < 1.0 && at != computed).then_some(at);
                    if wanted.unwrap_or(computed) != drawn {
                        self.visibility_wanted.push((node, wanted));
                    }
                } else if kind == OPACITY {
                    // Its group opacity: drawn as its layer's alpha (the window is drawn again while this runs).
                    self.layers_changed |= set_group_opacity(page, node, Some(value.length.value));
                } else if is_text(kind) {
                    let at = *text_of.entry(node).or_insert_with(|| {
                        texts.push((node, Values::of_text(&page.nodes[node].text_style), None));
                        texts.len() - 1
                    });
                    if kind == LINE_HEIGHT {
                        texts[at].2 = Some(if value.length.unit == UiLengthUnit::Auto { 0.0 } else { value.length.value });
                    } else {
                        with(&mut texts[at].1, kind, value);
                    }
                } else {
                    let n = &mut page.nodes[node];
                    if let Some(factors) = depth
                        && n.factors != factors
                    {
                        n.factors = factors;
                        fields.entry(node).or_default().0 |= field::POSITION;
                    }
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
            r.dirty = false;
            if r.cancelled {
                self.running.remove(i);
                continue;
            }
            if !r.started && r.active_time(now) >= 0.0 {
                r.started = true;
                Self::emit(&mut self.events, r, "transitionstart", now);
            }
            if progress >= 1.0 {
                let r = self.running.remove(i);
                Self::emit(&mut self.events, &r, "transitionend", now);
            }
        }
        self.running.compact();
        for (leaf, mut working, line) in texts {
            let before = page.nodes[leaf].text_style.clone();
            if let Some(px) = line {
                working.font[1] = if px > 0.0 && working.font[0] > 0.0 { px / working.font[0] } else { 0.0 };
            } else if page.nodes[leaf].line_height_fixed && before.line_height > 0.0 && working.font[0] > 0.0 && working.font[0] != before.font_size {
                working.font[1] = before.line_height * before.font_size / working.font[0];
            }
            let mut after = before.clone();
            (after.rgba, after.font_size, after.line_height, after.letter_spacing) = (working.text_rgba, working.font[0], working.font[1], working.font[2]);
            if after == before {
                continue;
            }
            // Its colour alone is a recolouring; its font or spacing measures it again.
            let f = if font_of(&after) != font_of(&before) { field::CONTENT } else { field::TEXT_RGBA };
            page.nodes[leaf].text_style = after.clone();
            fields.entry(leaf).or_default().0 |= f;
            if follow_strut(page, leaf, &before, &after)
                && let Some(parent) = page.nodes[leaf].parent
            {
                fields.entry(parent).or_default().0 |= field::CONTENT;
            }
        }
        let mut out: Vec<(usize, u32, bool)> = fields.into_iter().map(|(n, (f, t))| (n, f, t)).collect();
        out.sort_unstable();
        out
    }

    /// A transition's time as a script set it (Web Animations 1 §4.4, a `CSSTransition` played, paused, sought, its rate
    /// changed): its time 0 on the motion clock (its delay starts there) while it plays, its time held, its rate; neither
    /// (idle) cancels it. Its runnings (its text leaves', the colours an opacity folds into) all follow. False: none.
    pub fn control(&mut self, uid: u32, clock: ScriptClock, now: f64) -> bool {
        if clock.start.is_none() && clock.hold.is_none() {
            return self.cancel(uid, now);
        }
        let mut found = false;
        for r in self.running.iter_mut().filter(|r| r.uid == uid && !r.cancelled) {
            if let Some(start) = clock.start {
                r.start = start + r.delay;
            }
            (r.frozen, r.rate, r.scripted, r.dirty) = (clock.hold, clock.rate, true, true);
            found = true;
        }
        found
    }

    /// A transition cancelled by a script (`CSSTransition.cancel()`): transitioncancel now, at its active time; its effect
    /// taken away at the next advance (its element at what it computes, the transition's end, as in Blink), with no
    /// transitionend. False: none.
    pub fn cancel(&mut self, uid: u32, now: f64) -> bool {
        let mut found = false;
        for r in self.running.iter_mut().filter(|r| r.uid == uid && !r.cancelled) {
            Self::emit(&mut self.events, r, "transitioncancel", now);
            (r.cancelled, r.dirty) = (true, true);
            found = true;
        }
        found
    }

    /// The running transitions as the scripts are told of them (`CssListed`): one per transition, one per property of
    /// one moving several (a border's colours: `t<uid>.<i>` after the first, their time shared), the cancelled ones
    /// left out.
    pub fn list(&self) -> Vec<CssListed> {
        let mut out: Vec<CssListed> = Vec::new();
        let mut seen: HashSet<u32> = HashSet::new();
        for r in self.running.iter().filter(|r| !r.cancelled && !r.silent) {
            if !seen.insert(r.uid) {
                continue;
            }
            for (i, property) in r.properties.iter().enumerate() {
                out.push(CssListed {
                    uid: if i == 0 { format!("t{}", r.uid) } else { format!("t{}.{i}", r.uid) },
                    animation: false,
                    node: r.target,
                    name: property.clone(),
                    index: 0,
                    generation: r.generation,
                    duration: r.duration,
                    delay: r.delay,
                    iterations: 1.0,
                    direction: "normal",
                    fill: "backwards",
                    start: r.frozen.is_none().then_some(r.start - r.delay),
                    hold: r.frozen,
                    rate: r.rate,
                    scripted: r.scripted,
                    along: None,
                    untold: false,
                });
            }
        }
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
        // (A page compiled again has none of their declarations.)
        self.given.clear();
    }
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
    // As the page's scripts see it (CSS Animations 2, a `CSSAnimation`): its uid (`a<uid>`, kept while its element lists
    // its name), its playback rate, whether a script controls its time (its play-state then no longer does: Blink's
    // `ignore_css_play_state_`), whether a script cancelled it (idle while its name is listed, until played again).
    uid: u32,
    rate: f64,
    scripted: bool,
    cancelled: bool,
}

impl Animations {
    /// Whether an animation of a style of these nodes has not ended.
    pub fn runs_in(&self, nodes: &std::ops::RangeInclusive<usize>) -> bool {
        // (One a script finished is held at its end.)
        let over = |p: &Playing| p.frozen.is_some_and(|time| if p.rate < 0.0 { time <= 0.0 } else { ended(&p.animation, time) });
        self.playing.iter().any(|p| !p.cancelled && nodes.contains(&p.node) && !over(p))
    }
}

impl Playing {
    /// Whether nothing drawn comes of it: scripts alone are told what it gives, by the clock when they ask (`told_value`). No
    /// frame is made for it, but for what it reports (`next_report`).
    fn silent(&self) -> bool {
        self.animation.fields == afield::NONE && self.animation.discrete.iter().all(|d| d.told().is_some())
    }

    /// When it next has an event to report, on the motion clock (`report`): its start once its delay is over, an iteration
    /// if the page listens to them, its end.
    fn next_report(&self) -> Option<f64> {
        if self.frozen.is_some() || self.rate <= 0.0 || self.phase == 2 {
            return None;
        }
        let a = &*self.animation;
        let total = a.active_duration();
        let from = match self.phase {
            0 => 0.0,
            _ if a.duration > 0.0 && ITERATIONS_HEARD.with(|heard| heard.get()) => ((self.iteration + 1.0) * a.duration).min(total),
            _ => total,
        };
        from.is_finite().then(|| self.start + (a.delay + from) / self.rate)
    }

    fn time(&self, now: f64) -> f64 {
        self.frozen.unwrap_or((now - self.start) * self.rate)
    }
}

/// A CSS animation or transition as the page's scripts are told of it (the bridge's `anim.list`, their `CSSAnimation`s
/// and `CSSTransition`s): its uid, its element's node, its animation's name or its property, its place in its element's
/// `animation-name` (an animation's) and the time it began (a transition's generation), its timing (CSS's: a
/// transition's fills backwards), its time on the motion clock (its start, None while held; its time held; its rate),
/// and whether a script controls it.
#[derive(Clone, Debug, PartialEq)]
pub struct CssListed {
    pub uid: String,
    pub animation: bool,
    pub node: usize,
    pub name: String,
    pub index: usize,
    pub generation: f64,
    pub duration: f64,
    pub delay: f64,
    pub iterations: f64,
    pub direction: &'static str,
    pub fill: &'static str,
    pub start: Option<f64>,
    pub hold: Option<f64>,
    pub rate: f64,
    pub scripted: bool,
    /// What it goes along when that is not the clock (`motion::Along`); and whether it may go along something its page does not
    /// say: one compiled before that was kept is at rest, a second long (`DRIVEN`), and its style tells.
    pub along: Option<Box<lilyframe_compiler::motion::Along>>,
    pub untold: bool,
}

fn direction_name(d: Direction) -> &'static str {
    match d {
        Direction::Normal => "normal",
        Direction::Reverse => "reverse",
        Direction::Alternate => "alternate",
        Direction::AlternateReverse => "alternate-reverse",
    }
}

fn fill_name(f: Fill) -> &'static str {
    match f {
        Fill::None => "none",
        Fill::Forwards => "forwards",
        Fill::Backwards => "backwards",
        Fill::Both => "both",
    }
}

fn ended(a: &Animation, time: f64) -> bool {
    time >= a.delay + a.active_duration()
}

/// A node an animation writes to: its own values (what the page and its states give it, noted again whenever they differ
/// from what this last wrote), what this last wrote, and this frame's; its lengths once an animation moves one; a text
/// leaf's font, a box's strut.
#[derive(Default)]
struct Held {
    own: Values,
    written: Values,
    has_written: bool,
    lengths: bool,
    now: Values,
    own_strut: [f64; 3],
    written_strut: [f64; 3],
    strut: [f64; 3],
    // Its box-shadow, once an animation moves it: its own, what this last wrote, this frame's.
    shadows: bool,
    own_shadows: Option<Box<Shadows>>,
    written_shadows: Option<Box<Shadows>>,
    now_shadows: Option<Box<Shadows>>,
    // Its transformation's maps, for a box that leaves its plane (`Node::factors`), the same way.
    own_factors: Option<Box<Factors>>,
    written_factors: Option<Box<Factors>>,
    now_factors: Option<Box<Factors>>,
    // What animations gave it this frame (`lilyframe_compiler::motion::given`), for one over them that starts from it or
    // ends at it (`beneath`): in `now`, its text's colour and font too for an element; its opacity and visibility; the
    // animation that gave its transformation, where it was, and its functions when it was itself over another.
    given: u64,
    opacity: f64,
    visibility: u8,
    transformed: Option<(Rc<Animation>, f64, bool)>,
    functions: Option<TransformSource>,
    // Its places in this frame's `opacities` and `visibilities`, once it has them.
    faded: Option<usize>,
    shown: Option<usize>,
}

/// What an advance gathers: the nodes written to this frame (in order), the opacity of each element whose opacity an
/// animation gives, the visibility of each element whose visibility one names (None: none of them has an effect).
#[derive(Default)]
struct Frame {
    touched: HashSet<usize>,
    order: Vec<usize>,
    opacities: Vec<(usize, f64)>,
    visibilities: Vec<(usize, Option<u8>)>,
    driven: HashMap<usize, u64>,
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
    /// The last uid given to a CSS animation (`Playing::uid`).
    next_uid: u32,
    /// Their events (start, iteration, end, cancel) since they were last taken.
    pub events: Events,
    /// A node gained a group opacity or lost one since this was last cleared (the paint order's layers change).
    pub layers_changed: bool,
    /// The elements (their nodes) whose visibility an animation gives, as it last gave it.
    visibility: HashMap<usize, u8>,
    /// The elements whose visibility an animation gives otherwise than it is drawn, or gives no more (None): drawn so
    /// by their page's compilation (`Page::animate_visibility`, as an animation's), which folds visibility into colours.
    pub visibility_wanted: Vec<(usize, Option<u8>)>,
    /// The scripts' animations (`Element.animate`), in the order they were made: over the CSS ones (Web Animations 1
    /// §5.4.2, the composite order: a CSS animation sorts before a script's), a later one over an earlier one.
    scripted: Vec<Scripted>,
    /// What the animations wrote with an effect at their last advance, by node (bits of `mask_bit`): what transitions
    /// leave alone (`Transitions::masked`).
    pub driven: HashMap<usize, u64>,
    /// The declarations the script animations give their elements (their nodes) for the properties the runner does not
    /// interpolate (`Discrete`), as last given.
    declared: HashMap<usize, Vec<(String, String)>>,
    /// The elements whose declarations those give otherwise than they last did (none: none any more): drawn so by their
    /// page's compilation (`Page::animate_declarations`, the cascade's animations origin).
    pub declarations_wanted: Vec<(usize, Vec<(String, String)>)>,
    /// The elements out of sight whose animations give them a colour that others inherit (`colour_givers`): they keep the last
    /// they were given until they come near the window, as each moment of it computes all that is in them again.
    pub out_of_sight: HashSet<usize>,
    /// Whether one of them has not its colour of now: the next advance, once in sight, gives it, its animation over or not.
    pub held_back: bool,
    /// A script animation that may give declarations was taken away: the next advance says what remains.
    declarations_due: bool,
    /// When they were last advanced, on the motion clock and on the machine's (`told_value`).
    clock: Option<(f64, std::time::Instant)>,
}

thread_local! {
    /// Whether an animation began since the last advance (`begun`).
    static BEGUN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Whether a page of this thread listens to `animationiteration` (`hear_iterations`).
    static ITERATIONS_HEARD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// A page of this thread listens to `animationiteration`: an animation that draws nothing is woken for each.
pub fn hear_iterations() {
    ITERATIONS_HEARD.with(|heard| heard.set(true));
}

/// Whether an animation of a page of this thread began and gave nothing yet: a script that reads a style then has what it
/// gives at its start, as in a browser.
pub fn begun() -> bool {
    BEGUN.with(|begun| begun.get())
}

/// No node: a script animation's element has none (out of the tree, or not found again yet).
const NO_NODE: usize = usize::MAX;

/// A script animation's time on the motion clock, as its scripts keep it (Web Animations 1 §4.4): the clock's time at its
/// local time 0 while it plays, or its local time held (paused, pending, finished), and its playback rate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScriptClock {
    pub start: Option<f64>,
    pub hold: Option<f64>,
    pub rate: f64,
}

impl ScriptClock {
    /// Its local time now (Web Animations 1 §4.4.4, its current time): held, or from its start at its rate; None while
    /// it has neither (idle: no effect).
    pub fn local(&self, now: f64) -> Option<f64> {
        self.hold.or_else(|| self.start.map(|s| (now - s) * self.rate))
    }

    fn moving(&self) -> bool {
        self.hold.is_none() && self.start.is_some() && self.rate != 0.0
    }
}

/// A script's animation (Web Animations 1: an `Animation` playing a `KeyframeEffect`): its element (the scripts' id) and
/// node, its keyframes and timing (compiled again for its node when its element is restyled or moves), what they
/// compiled to (`ScriptEffect`'s parts, each run as a CSS animation's keyframes are), its time.
#[derive(Clone)]
struct Scripted {
    uid: String,
    element: i32,
    node: usize,
    keyframes: Rc<Vec<ScriptKeyframe>>,
    timing: ScriptTiming,
    parts: Vec<Playing>,
    discrete: Vec<Discrete>,
    /// Its timing with no keyframes: its transformed progress, for its discrete properties.
    sampler: Rc<Animation>,
    clock: ScriptClock,
    // Its keyframes to compile again for its node (it moved, its element was restyled); its values to write again.
    stale: bool,
    dirty: bool,
}

impl Transitions {
    /// Whether a transition of these nodes has not ended.
    pub fn runs_in(&self, nodes: &std::ops::RangeInclusive<usize>) -> bool {
        self.running.iter().any(|r| !r.cancelled && nodes.contains(&r.node))
    }
}

/// An element's children, each with the one before it.
fn children_after(page: &Page, n: usize) -> impl Iterator<Item = (Option<usize>, usize)> + '_ {
    let children = &page.nodes[n].children;
    std::iter::once(None).chain(children.iter().copied().map(Some)).zip(children.iter().copied())
}

/// Whether an animation of an element's colour, or of its font, gives its values to the element's child `n`: a text, or
/// what stands on the first line for the one `before` it (`Page::stands_for`), unless `::first-line` gives it another.
fn takes_look(held: &HashMap<usize, Held>, page: &Page, (before, n): (Option<usize>, usize), font: bool) -> bool {
    let node = &page.nodes[n];
    node.text.is_some()
        && (!node.style.first_line() || before.is_some_and(|text| page.nodes[text].text.is_some() && same_at_rest(held, page, text, n, font)))
}

/// Whether two texts have the same colour, or font, but for what an animation wrote to them (as `hold` finds their own).
fn same_at_rest(held: &HashMap<usize, Held>, page: &Page, a: usize, b: usize, font: bool) -> bool {
    let own = |n: usize| {
        let style = &page.nodes[n].text_style;
        let (rgba, fonts) = (style.rgba, font_of(style));
        match held.get(&n).filter(|h| h.has_written) {
            Some(h) => (if rgba == h.written.text_rgba { h.own.text_rgba } else { rgba }, if fonts == h.written.font { h.own.font } else { fonts }),
            None => (rgba, fonts),
        }
    };
    let (a, b) = (own(a), own(b));
    if font { a.1 == b.1 } else { a.0 == b.0 }
}

/// The node's held values, from its own at the first write of the frame.
fn hold<'a>(held: &'a mut HashMap<usize, Held>, frame: &mut Frame, page: &Page, n: usize) -> &'a mut Held {
    let h = held.entry(n).or_default();
    if frame.touched.insert(n) {
        frame.order.push(n);
        (h.given, h.transformed, h.functions, h.faded, h.shown) = (0, None, None, None, None);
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
        if !h.has_written || current.transform != h.written.transform || node.factors != h.written_factors {
            h.own.transform = current.transform;
            h.own_factors = node.factors.clone();
        }
        h.now_factors = h.own_factors.clone();
        if node.text.is_some() {
            let font = font_of(&node.text_style);
            if !h.has_written || font != h.written.font {
                h.own.font = font;
            }
        }
        if let Some(strut) = node.strut.as_deref() {
            let own = font_of(strut);
            if !h.has_written || own != h.written_strut {
                h.own_strut = own;
            }
            h.strut = h.own_strut;
        }
        if h.lengths {
            for i in 0..length::COUNT {
                if !h.has_written || current.lengths[i] != h.written.lengths[i] {
                    h.own.lengths[i] = current.lengths[i];
                }
            }
        }
        h.now = h.own;
        if h.shadows {
            if !h.has_written || node.shadows != h.written_shadows {
                h.own_shadows = node.shadows.clone();
            }
            h.now_shadows = h.own_shadows.clone();
        }
    }
    h
}

/// The declarations an animation gives its node at a progress for the properties it does not move by itself, over those
/// before them.
fn declare(declared: &mut HashMap<usize, Vec<(String, String)>>, node: usize, discrete: &[Discrete], progress: f64) {
    for d in discrete.iter().filter(|d| d.told().is_none()) {
        let under = declared.get(&node).and_then(|list| list.iter().find(|(p, _)| p == &d.property)).map(|(_, value)| value.clone());
        if let Some(value) = d.at(progress, under.as_deref()) {
            let list = declared.entry(node).or_default();
            list.retain(|(p, _)| p != &d.property);
            list.push((d.property.clone(), value));
        }
    }
}

/// What an animation drives while it has an effect (bits of `mask_bit`): of its node, and of its text leaves.
fn drives(a: &Animation) -> (u64, u64) {
    let mut own = 0;
    for (f, k) in [(afield::RGBA, RGBA), (afield::BORDER_RGBA, BORDER), (afield::TRANSFORM, TRANSFORM), (afield::OPACITY, OPACITY), (afield::VISIBILITY, VISIBILITY), (afield::SHADOW, SHADOW)] {
        if a.fields & f != 0 {
            own |= mask_bit(k);
        }
    }
    for &k in a.lengths.iter().flatten() {
        own |= mask_bit(k);
    }
    let mut leaf = 0;
    if a.fields & afield::TEXT_RGBA != 0 {
        leaf |= mask_bit(TEXT);
    }
    if a.fields & afield::TEXT != 0 {
        leaf |= mask_bit(FONT_SIZE) | mask_bit(LETTER_SPACING) | mask_bit(LINE_HEIGHT);
    }
    (own, leaf)
}

/// What the animations before one made of its node this frame, as a keyframe of it.
fn beneath(h: &Held) -> Keyframe {
    let functions = || h.transformed.as_ref().and_then(|(a, progress, before)| a.transform_over(*progress, *before, None));
    let [size, line_height, letter_spacing] = h.now.font;
    Keyframe {
        offset: 0.0,
        rgba: h.now.rgba,
        border_rgba: h.now.border_rgba,
        text_rgba: h.now.text_rgba,
        transform: ui(&h.now.transform),
        opacity: h.opacity,
        easing: Easing::linear(),
        lengths: h.lengths.then(|| h.now.lengths.to_vec()),
        font: Some(KeyframeFont { size, line_height, letter_spacing }),
        transform_source: h.functions.clone().or_else(functions).map(Box::new),
        visibility: h.visibility,
        shadows: Some(h.now_shadows.as_deref().cloned().unwrap_or_default()),
    }
}

/// An animation's values where it is (its progress and its before flag; None: it has no effect, its node's own or those
/// before it) written to its node's held values.
fn write_at(held: &mut HashMap<usize, Held>, frame: &mut Frame, page: &Page, p: &Playing, at: Option<(f64, bool)>) {
    let a = &p.animation;
    let h = hold(held, frame, page, p.node);
    let at = at.map(|(progress, before)| {
        // (Alone on its element, or giving all that those before it move: its own values.)
        let moved = if h.given == 0 { 0 } else { h.given & a.neutral() };
        let under = (moved != 0).then(|| beneath(h));
        let under = under.as_ref().map(|values| (values, moved));
        if a.fields & afield::TRANSFORM != 0 {
            (h.transformed, h.functions) = if moved & u64::from(afield::TRANSFORM) != 0 {
                (None, a.transform_over(progress, before, under))
            } else {
                (Some((a.clone(), progress, before)), None)
            };
        }
        h.given |= a.moves();
        a.at_over(progress, before, under)
    });
    let at = at.as_ref();
    // An animation of visibility: its colours are a visible element's, faded out where it is not visible (as its
    // compilation draws the element, `Frame::visibilities`).
    let names_visibility = a.fields & afield::VISIBILITY != 0;
    let shown = |rgba: u32, k: &Keyframe| if names_visibility && k.visibility != lilyframe_compiler::node::VISIBLE { rgba & !0xFF } else { rgba };
    if names_visibility {
        let visibility = at.map(|k| k.visibility);
        let place = *h.shown.get_or_insert(frame.visibilities.len());
        match frame.visibilities.get_mut(place) {
            Some(e) => e.1 = visibility.or(e.1),
            None => frame.visibilities.push((p.node, visibility)),
        }
        h.visibility = visibility.unwrap_or(h.visibility);
    }
    if let Some(k) = at {
        if a.fields & afield::RGBA != 0 {
            h.now.rgba = shown(k.rgba, k);
        }
        if a.fields & afield::BORDER_RGBA != 0 {
            h.now.border_rgba = shown(k.border_rgba, k);
        }
        if a.fields & afield::TRANSFORM != 0 {
            h.now.transform = canonical(raw(&k.transform));
            h.now_factors = k.transform_source.as_ref().and_then(|s| s.factors()).map(Box::new);
        }
    }
    // Its box-shadow: none drawn where the animation draws the element not visible.
    if a.fields & afield::SHADOW != 0 {
        if !h.shadows {
            let own = page.nodes[p.node].shadows.clone();
            (h.own_shadows, h.written_shadows, h.now_shadows, h.shadows) = (own.clone(), own.clone(), own, true);
        }
        if let Some(k) = at
            && let Some(list) = &k.shadows
        {
            let hidden = names_visibility && k.visibility != lilyframe_compiler::node::VISIBLE;
            h.now_shadows = (!list.is_empty() && !hidden).then(|| Box::new(list.clone()));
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
    // (Its text's colour and font on the element itself: what an animation over this one finds, `beneath`.)
    if let Some(k) = at {
        if a.fields & afield::TEXT_RGBA != 0 {
            h.now.text_rgba = shown(k.text_rgba, k);
        }
        if let Some(f) = k.font.filter(|_| a.fields & afield::TEXT != 0) {
            h.now.font = [f.size, f.line_height, f.letter_spacing];
        }
    }
    // Its group opacity: at the opacity of this moment (a later animation's over an earlier one's), or at its own when no
    // animation of it has an effect.
    if a.fields & afield::OPACITY != 0 {
        let own = || page.nodes[p.node].motion.as_ref().and_then(|m| m.animated_opacity).unwrap_or(1.0);
        let place = *h.faded.get_or_insert(frame.opacities.len());
        h.opacity = at.map_or(h.opacity, |k| k.opacity);
        match frame.opacities.get_mut(place) {
            Some(e) => e.1 = at.map_or(e.1, |k| k.opacity),
            None => frame.opacities.push((p.node, at.map_or_else(own, |k| k.opacity))),
        }
    }
    // What it drives while it has an effect (`Animations::driven`): no transition of it is drawn.
    if at.is_some() {
        *frame.driven.entry(p.node).or_default() |= drives(a).0;
        for (field, font, leaf) in [
            (afield::TEXT_RGBA, false, mask_bit(TEXT)),
            (afield::TEXT, true, mask_bit(FONT_SIZE) | mask_bit(LETTER_SPACING) | mask_bit(LINE_HEIGHT)),
        ] {
            if a.fields & field != 0 {
                for (_, c) in children_after(page, p.node).filter(|&at| takes_look(held, page, at, font)) {
                    *frame.driven.entry(c).or_default() |= leaf;
                }
            }
        }
    }
    if a.fields & afield::TEXT_RGBA != 0 {
        for (before, c) in children_after(page, p.node) {
            if !takes_look(held, page, (before, c), false) {
                continue;
            }
            let t = hold(held, frame, page, c);
            if let Some(k) = at {
                t.now.text_rgba = shown(k.text_rgba, k);
            }
        }
    }
    // Its text's size, spacing and line height (the keyframe's font), and its box's own font with them.
    if a.fields & afield::TEXT != 0 {
        let font = at.and_then(|k| k.font).map(|f| [f.size, f.line_height, f.letter_spacing]);
        for (before, c) in children_after(page, p.node) {
            if !takes_look(held, page, (before, c), true) {
                continue;
            }
            let t = hold(held, frame, page, c);
            if let Some(f) = font {
                t.now.font = f;
            }
        }
        if page.nodes[p.node].strut.is_some()
            && let Some(f) = font
            && let Some(h) = held.get_mut(&p.node)
        {
            h.strut = f;
        }
    }
}

impl Scripted {
    /// Whether nothing drawn comes of it (`Playing::silent`): its scripts keep the time of its end themselves.
    fn silent(&self) -> bool {
        self.parts.iter().all(Playing::silent) && self.discrete.iter().all(|d| d.told().is_some())
    }
}

impl Animations {
    /// How many there are to work out at a moment, those kept at their end among them.
    pub fn count(&self) -> usize {
        self.playing.len() + self.filled.len() + self.scripted.len()
    }

    /// Whether an animation still changes something, or has values to write: the window must be drawn again. (Not for one
    /// that scripts alone are told of, but at what it reports: `next_report`.)
    pub fn active(&self) -> bool {
        !self.removed.is_empty()
            || self.playing.iter().any(|p| p.dirty || p.frozen.is_none() && !p.silent())
            || self.filled.iter().any(|p| p.dirty)
            || self.scripted.iter().any(|s| s.dirty || s.stale || s.clock.moving() && !s.silent())
            || self.declarations_due
    }

    /// When those that ask for no frame next have an event to report, on the motion clock.
    pub fn next_report(&self) -> Option<f64> {
        self.playing.iter().filter(|p| p.silent()).filter_map(Playing::next_report).min_by(f64::total_cmp)
    }

    /// Whether one of them has now: `advance` is then due.
    pub fn due(&self, now: f64) -> bool {
        self.next_report().is_some_and(|at| at <= now)
    }

    /// A script's animation set (`Element.animate`, its effect's keyframes, timing or target changed): `effect` its
    /// keyframes compiled for `node` (None: compiled when it has a node, `compile_scripts`). One of the same uid is
    /// replaced in its place (the composite order is the order the scripts made them), its values taken away first.
    #[allow(clippy::too_many_arguments)]
    pub fn set_script(&mut self, uid: &str, element: i32, node: Option<usize>, keyframes: Vec<ScriptKeyframe>, timing: ScriptTiming, effect: Option<ScriptEffect>, clock: ScriptClock) {
        let mut s = Scripted {
            uid: uid.to_string(),
            element,
            node: node.unwrap_or(NO_NODE),
            keyframes: Rc::new(keyframes),
            sampler: Rc::new(timing.sampler()),
            timing,
            parts: Vec::new(),
            discrete: Vec::new(),
            clock,
            stale: true,
            dirty: true,
        };
        if let Some(effect) = effect {
            self.give_effect(&mut s, effect);
        }
        match self.scripted.iter().position(|x| x.uid == uid) {
            Some(i) => {
                let old = std::mem::replace(&mut self.scripted[i], s);
                self.removed.extend(old.parts);
                self.declarations_due |= !old.discrete.is_empty();
            }
            None => self.scripted.push(s),
        }
    }

    fn give_effect(&mut self, s: &mut Scripted, effect: ScriptEffect) {
        s.parts = effect
            .parts
            .into_iter()
            .map(|a| {
                self.next_id += 1;
                // (No CSS events: its scripts give its own, phase 2 says nothing more is to be reported.)
                Playing { id: self.next_id, node: s.node, animation: Rc::new(a), start: 0.0, frozen: None, phase: 2, iteration: 0.0, dirty: true, uid: 0, rate: 1.0, scripted: false, cancelled: false }
            })
            .collect();
        s.discrete = effect.discrete;
        (s.stale, s.dirty) = (false, true);
    }

    /// A script animation's time changed (played, paused, sought, reversed, finished, its rate updated).
    pub fn script_clock(&mut self, uid: &str, clock: ScriptClock) {
        if let Some(s) = self.scripted.iter_mut().find(|s| s.uid == uid) {
            (s.clock, s.dirty) = (clock, true);
        }
    }

    /// A script animation cancelled (or removed, replaced by another): its values taken away.
    pub fn cancel_script(&mut self, uid: &str) {
        if let Some(i) = self.scripted.iter().position(|s| s.uid == uid) {
            let s = self.scripted.remove(i);
            self.removed.extend(s.parts);
            self.declarations_due |= !s.discrete.is_empty();
        }
    }

    /// What the animations of this element gave one of its properties at the last frame, as `getComputedStyle` says it, its
    /// percentages in a transformation those of a box of this `size`; None for a property none of them moves (or one that
    /// they move by declarations, which its page's compilation knows).
    pub fn computed_value(&self, node: usize, property: &str, size: Option<[f64; 2]>) -> Option<String> {
        use lilyframe_compiler::motion::{css_value_in, fields_of, given, lengths_of};
        if let Some(told) = self.told_value(node, property) {
            return Some(told);
        }
        let h = self.held.get(&node)?;
        let asked = given(fields_of(property), lengths_of(property).iter().copied());
        if asked == 0 || h.given & asked != asked {
            return None;
        }
        let k = beneath(h);
        css_value_in(property, &k, k.transform_source.as_deref(), size)
    }

    /// What they give a property nothing drawn reads now (`Discrete::told`): None for the others.
    fn told_value(&self, node: usize, property: &str) -> Option<String> {
        let now = || self.clock.map_or(0.0, |(now, at)| now + at.elapsed().as_secs_f64() * 1000.0);
        let of = |a: &Animation, progress: Option<f64>| a.discrete.iter().find(|d| d.told() == Some(property)).and_then(|d| d.at(progress?, None));
        let mut playing = self.filled.iter().chain(&self.playing).filter(|p| p.node == node && !p.animation.discrete.is_empty());
        let css = || playing.by_ref().filter_map(|p| of(&p.animation, p.animation.sample(p.time(now()), p.rate >= 0.0).progress)).last();
        let mut scripted = self.scripted.iter().rev().filter(|s| s.node == node && !s.discrete.is_empty());
        let script = scripted.find_map(|s| {
            let d = s.discrete.iter().find(|d| d.told() == Some(property))?;
            d.at(s.sampler.sample(s.clock.local(now())?, s.clock.rate >= 0.0).progress?, None)
        });
        script.or_else(css)
    }

    /// A script animation's values at a local time (`Animation.commitStyles`, the bridge's `anim.values`), each property
    /// of its keyframes as CSS gives it computed where the runner interpolates it (`motion::css_value_of`), else as its
    /// keyframes give it (where the transformed progress is on a keyframe giving it, that keyframe's text; between two,
    /// the one the discrete flip gives). A property whose value there is the element's own (a neutral keyframe's) is not
    /// given. None for no such animation, or one with no effect at that time.
    pub fn script_values(&self, uid: &str, local: f64) -> Option<Vec<(String, String)>> {
        let s = self.scripted.iter().find(|s| s.uid == uid)?;
        let progress = s.sampler.sample(local, s.clock.rate >= 0.0).progress?;
        let mut properties: Vec<&str> = Vec::new();
        for k in s.keyframes.iter() {
            for (p, _) in &k.declarations {
                if !properties.contains(&p.as_str()) && !lilyframe_compiler::motion::ignored_in_keyframes(p) {
                    properties.push(p);
                }
            }
        }
        let mut values = Vec::new();
        for p in properties {
            // Its keyframes, as a discrete track has them (neutral ones at 0 and 1 where none gives it).
            let mut keys: Vec<(f64, Easing, Option<String>)> = s
                .keyframes
                .iter()
                .filter_map(|k| k.declarations.iter().rev().find(|d| d.0 == p).map(|d| (k.offset, k.easing.clone(), Some(d.1.clone()))))
                .collect();
            if keys.first().is_none_or(|k| k.0 > 0.0) {
                keys.insert(0, (0.0, Easing::linear(), None));
            }
            if keys.last().is_none_or(|k| k.0 < 1.0) {
                keys.push((1.0, Easing::linear(), None));
            }
            let on_key = keys.iter().rev().find(|k| k.0 == progress).map(|k| k.2.clone());
            let interpolated = || {
                let moved = lilyframe_compiler::motion::fields_of(p);
                s.parts.iter().filter(|a| moved != 0 && a.animation.fields & moved != 0).find_map(|a| lilyframe_compiler::motion::css_value_of(p, &a.animation.at(progress)))
            };
            let value = match on_key {
                Some(text) => text,
                None => interpolated().or_else(|| {
                    // (What the declarations of the moment move, a shorthand's when they say all of it alike.)
                    let of = |name: &str| s.discrete.iter().find(|d| d.told().unwrap_or(&d.property) == name)?.at(progress, None);
                    let mut parts = lilyframe_compiler::compiler::longhands(p).into_iter().map(of);
                    let first = parts.next().flatten().filter(|first| parts.all(|part| part.as_ref() == Some(first)));
                    first.or_else(|| Discrete { property: p.to_string(), keys, own: None }.at(progress, None))
                }),
            };
            if let Some(v) = value {
                values.push((p.to_string(), v));
            }
        }
        Some(values)
    }

    /// Whether a script animation's keyframes are to be compiled (`compile_scripts`).
    pub fn scripts_stale(&self) -> bool {
        self.scripted.iter().any(|s| s.stale && s.node != NO_NODE)
    }

    /// The script animations whose keyframes are to be compiled again for their nodes (`compile`: a node's effect, its
    /// page's `Page::script_effect`), their values taken away first.
    pub fn compile_scripts(&mut self, compile: &mut dyn FnMut(usize, &[ScriptKeyframe], &ScriptTiming) -> ScriptEffect) {
        let mut scripted = std::mem::take(&mut self.scripted);
        for s in scripted.iter_mut().filter(|s| s.stale && s.node != NO_NODE) {
            self.removed.extend(std::mem::take(&mut s.parts));
            let effect = compile(s.node, &s.keyframes, &s.timing);
            self.give_effect(s, effect);
        }
        self.scripted = scripted;
    }

    /// The script animations' elements found again (`node_of`: an element's node now; the scripts' places after their
    /// page's tree changed or it was compiled again): one whose node changed is compiled again for its new one; one whose
    /// element has none keeps its time with no effect (Blink runs it on, drawing nothing).
    pub fn rebind_scripts(&mut self, node_of: &dyn Fn(i32) -> Option<usize>) {
        for s in self.scripted.iter_mut() {
            let node = node_of(s.element).unwrap_or(NO_NODE);
            if node != s.node {
                (s.node, s.stale, s.dirty) = (node, true, true);
                // (Its parts' values were on another node, which another page's or the renumbering's own values hold.)
                s.parts.clear();
            }
        }
    }

    /// A node restyled (its own values written again): its script animations compiled again (their neutral keyframes
    /// are its own values) and written again.
    pub fn restyled_script_node(&mut self, node: usize) {
        for s in self.scripted.iter_mut().filter(|s| s.node == node) {
            (s.stale, s.dirty) = (true, true);
        }
    }

    /// The script animations of a page compiled again, carried to its new runner (their nodes found again by
    /// `rebind_scripts`).
    pub fn carry_scripts(&mut self, from: &mut Animations) {
        let mut carried = std::mem::take(&mut from.scripted);
        for s in carried.iter_mut() {
            (s.node, s.stale, s.dirty) = (NO_NODE, true, true);
            s.parts.clear();
        }
        carried.append(&mut self.scripted);
        self.scripted = carried;
    }

    /// Whether an animation gives an element's visibility (its node `n`): no transition of it runs then (CSS
    /// Animations 1 §3: an animation overrides the element's value, which the transition would move).
    pub fn gives_visibility(&self, n: usize) -> bool {
        self.visibility.contains_key(&n)
    }

    /// The declarations the animations give a node now.
    /// The elements whose animations give them their colour by declarations, for what inherits it, and nothing else so.
    pub fn colour_givers(&self) -> HashSet<usize> {
        let mut givers = HashSet::new();
        let lists = self.playing.iter().chain(&self.filled).map(|p| (p.node, &p.animation.discrete));
        let all: Vec<(usize, &Vec<lilyframe_compiler::motion::Discrete>)> = lists.chain(self.scripted.iter().map(|s| (s.node, &s.discrete))).filter(|(_, list)| !list.is_empty()).collect();
        givers.extend(all.iter().filter(|(_, list)| list.iter().any(|d| d.property == "color")).map(|(n, _)| *n));
        for (n, _) in all.iter().filter(|(_, list)| list.iter().any(|d| d.property != "color")) {
            givers.remove(n);
        }
        givers
    }

    pub fn declarations_of(&self, node: usize) -> Vec<(String, String)> {
        self.declared.get(&node).into_iter().flatten().filter(|(property, _)| !property.is_empty()).cloned().collect()
    }

    /// Their values written once more at the next advance (a restyle of their nodes put their own values back).
    pub fn rewrite(&mut self) {
        for p in self.playing.iter_mut().chain(self.filled.iter_mut()) {
            p.dirty = true;
        }
        for s in self.scripted.iter_mut() {
            s.dirty = true;
        }
    }

    fn begin(&mut self, node: usize, animation: Rc<Animation>, now: f64) -> Playing {
        BEGUN.with(|begun| begun.set(true));
        self.next_id += 1;
        self.next_uid += 1;
        let frozen = animation.paused.then_some(0.0);
        Playing { id: self.next_id, node, animation, start: now, frozen, phase: 0, iteration: 0.0, dirty: true, uid: self.next_uid, rate: 1.0, scripted: false, cancelled: false }
    }

    /// The page's nodes numbered again (its scripts changed its tree): each animation follows its node, those of the
    /// nodes taken out end; the nodes in `fresh` (new, or styled again) are restyled: an animation whose name the node
    /// still lists goes on, the new ones start now, the others are cancelled.
    pub fn renumber(&mut self, place: &dyn Fn(usize) -> Option<usize>, now: f64, page: &Page, fresh: &HashSet<usize>) {
        for list in [&mut self.playing, &mut self.filled, &mut self.done, &mut self.removed] {
            list.retain_mut(|p| match place(p.node) {
                Some(n) => {
                    p.node = n;
                    true
                }
                None => false,
            });
        }
        // A script animation follows its node, compiled again where the node is new or styled again; one whose node was
        // taken out has none (until `rebind_scripts` finds its element again).
        for s in self.scripted.iter_mut().filter(|s| s.node != NO_NODE) {
            match place(s.node) {
                Some(n) => {
                    s.node = n;
                    for p in s.parts.iter_mut() {
                        p.node = n;
                    }
                    if fresh.contains(&n) {
                        (s.stale, s.dirty) = (true, true);
                    }
                }
                None => {
                    (s.node, s.stale) = (NO_NODE, true);
                    s.parts.clear();
                }
            }
        }
        self.held = std::mem::take(&mut self.held).into_iter().filter_map(|(n, h)| place(n).filter(|m| !fresh.contains(m)).map(|m| (m, h))).collect();
        self.visibility = std::mem::take(&mut self.visibility).into_iter().filter_map(|(n, v)| place(n).map(|m| (m, v))).collect();
        self.declared = std::mem::take(&mut self.declared).into_iter().filter_map(|(n, d)| place(n).map(|m| (m, d))).collect();
        self.driven = std::mem::take(&mut self.driven).into_iter().filter_map(|(n, d)| place(n).map(|m| (m, d))).collect();
        let mut fresh: Vec<usize> = fresh.iter().copied().collect();
        fresh.sort_unstable();
        for n in fresh {
            let animations = page.nodes.get(n).and_then(|node| node.motion.as_ref()).and_then(|m| m.animations.as_deref());
            self.restyle(now, n, animations);
            self.free(n, page);
        }
    }

    /// What a node just restyled (`restyle`) no longer has an animation for is driven no more, from now on and not from the
    /// next frame: a transition the same change starts of it begins (CSS Transitions 1 §3), its text leaves' too.
    pub fn free(&mut self, node: usize, page: &Page) {
        if self.driven.is_empty() || node >= page.nodes.len() {
            return;
        }
        let scripted = self.scripted.iter().filter(|s| s.node == node).flat_map(|s| s.parts.iter());
        let left = self.playing.iter().chain(&self.filled).filter(|p| p.node == node).chain(scripted);
        let (own, leaf) = left.map(|p| drives(&p.animation)).fold((0, 0), |a, b| (a.0 | b.0, a.1 | b.1));
        let leaves = children_after(page, node).map(|(_, c)| c).filter(|&c| page.nodes[c].text.is_some()).map(|c| (c, leaf));
        for (n, left) in std::iter::once((node, own)).chain(leaves) {
            if let std::collections::hash_map::Entry::Occupied(mut driven) = self.driven.entry(n) {
                *driven.get_mut() &= left;
                if *driven.get() == 0 {
                    driven.remove();
                }
            }
        }
    }

    /// The animations of a page's nodes, started now (a page shown, its elements styled).
    pub fn start(&mut self, now: f64, page: &Page) {
        self.clock = Some((now, std::time::Instant::now()));
        for (n, node) in page.nodes.iter().enumerate() {
            let Some(animations) = node.motion.as_ref().and_then(|m| m.animations.as_ref()) else { continue };
            for a in animations {
                let p = self.begin(n, Rc::new(a.clone()), now);
                self.playing.push(p);
            }
        }
    }

    // An animation of a node carried on from the one of the same name it had (its time and its events, paused or running
    // as it is now listed, unless a script controls its time; cancelled by a script, it stays so), or begun now.
    fn carried(&mut self, node: usize, animation: Rc<Animation>, old: &[Playing], kept: &mut HashSet<u64>, now: f64) -> Playing {
        let Some(prev) = old.iter().find(|p| p.animation.name == animation.name && !kept.contains(&p.id)) else {
            return self.begin(node, animation, now);
        };
        kept.insert(prev.id);
        self.next_id += 1;
        let (paused, mut start, mut frozen) = (animation.paused, prev.start, prev.frozen);
        if prev.scripted {
            // (Its play-state is ignored: the script's time goes on.)
        } else if paused && frozen.is_none() {
            frozen = Some(now - start);
        } else if !paused && let Some(held) = frozen {
            (frozen, start) = (None, now - held);
        }
        Playing {
            id: self.next_id,
            node,
            animation,
            start,
            frozen,
            phase: prev.phase,
            iteration: prev.iteration,
            dirty: true,
            uid: prev.uid,
            rate: prev.rate,
            scripted: prev.scripted,
            cancelled: prev.cancelled,
        }
    }

    // Where an animation goes: running (or paused) until its end has been reported, then its end kept or done.
    fn place(&mut self, mut p: Playing, now: f64) {
        if p.cancelled {
            p.dirty = false;
            self.done.push(p);
        } else if p.phase < 2 || p.frozen.is_some() || p.rate <= 0.0 || !ended(&p.animation, p.time(now)) {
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
        let total = a.active_duration();
        events.add(target, "animationcancel", &a.name, (p.time(now) - a.delay).clamp(0.0, total), (f64::NEG_INFINITY, 0.0));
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
        self.next_uid = self.next_uid.max(previous.next_uid);
        // (Those a change of its tree began before this frame, `renumber`: begun, or carried on, here with all of them.)
        (self.playing, self.filled) = (Vec::new(), Vec::new());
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

    /// A CSS animation's time as a script set it (Web Animations 1 §4.4, a `CSSAnimation` played, paused, sought, its
    /// rate changed): its time 0 on the motion clock while it plays, its time held, its rate; neither (idle) cancels it.
    /// From then on its play-state no longer moves it. One a script cancelled plays again from its events' start; one
    /// ended runs again. False: none.
    pub fn control_css(&mut self, uid: u32, clock: ScriptClock, now: f64) -> bool {
        if clock.start.is_none() && clock.hold.is_none() {
            return self.cancel_css(uid, now);
        }
        if let Some(p) = self.playing.iter_mut().find(|p| p.uid == uid) {
            Self::set_time(p, clock);
            return true;
        }
        for i in [1, 2] {
            let list = if i == 1 { &mut self.filled } else { &mut self.done };
            let Some(at) = list.iter().position(|p| p.uid == uid) else { continue };
            let mut p = list.remove(at);
            if p.cancelled {
                (p.cancelled, p.phase, p.iteration) = (false, 0, 0.0);
            }
            Self::set_time(&mut p, clock);
            self.playing.push(p);
            return true;
        }
        false
    }

    fn set_time(p: &mut Playing, clock: ScriptClock) {
        if let Some(start) = clock.start {
            p.start = start;
        }
        (p.frozen, p.rate, p.scripted, p.dirty) = (clock.hold, clock.rate, true, true);
    }

    /// A CSS animation cancelled by a script (`CSSAnimation.cancel()`): animationcancel (when it had not ended), its
    /// values taken away; it stays cancelled while its element lists its name. False: none.
    pub fn cancel_css(&mut self, uid: u32, now: f64) -> bool {
        for i in [0, 1] {
            let list = if i == 0 { &mut self.playing } else { &mut self.filled };
            let Some(at) = list.iter().position(|p| p.uid == uid) else { continue };
            let mut p = list.remove(at);
            Self::cancelled(&mut self.events, &p, p.node, now);
            self.removed.push(p.clone());
            (p.cancelled, p.dirty) = (true, false);
            self.done.push(p);
            return true;
        }
        false
    }

    /// The CSS animations as the scripts are told of them (`CssListed`): those running, paused or keeping their end, not
    /// those ended without a fill nor those a script cancelled; `page` gives each its place in its element's
    /// `animation-name`.
    pub fn list(&self, page: &Page) -> Vec<CssListed> {
        self.playing
            .iter()
            .chain(self.filled.iter())
            .filter(|p| !p.cancelled && p.uid != 0)
            .map(|p| {
                let a = &p.animation;
                let names = page.nodes.get(p.node).and_then(|n| n.motion.as_ref()).and_then(|m| m.animations.as_deref()).unwrap_or(&[]);
                CssListed {
                    uid: format!("a{}", p.uid),
                    animation: true,
                    node: p.node,
                    name: a.name.clone(),
                    index: names.iter().position(|n| n.name == a.name).unwrap_or(names.len()),
                    generation: 0.0,
                    duration: a.duration,
                    delay: a.delay,
                    iterations: a.iterations,
                    direction: direction_name(a.direction),
                    fill: fill_name(a.fill),
                    start: p.frozen.is_none().then_some(p.start),
                    hold: p.frozen,
                    rate: p.rate,
                    scripted: p.scripted,
                    along: a.along.clone(),
                    untold: a.along.is_none() && a.paused && a.delay == 0.0 && a.duration == lilyframe_compiler::motion::DRIVEN,
                }
            })
            .collect()
    }

    // Its events at this time (§4.2): animationstart out of its delay, animationiteration at each new iteration (one a
    // frame), animationend at its end; their elapsed time is the active time at that point.
    fn report(events: &mut Events, p: &mut Playing, time: f64, now: f64) {
        let a = p.animation.clone();
        let active = time - a.delay;
        let (rate, held) = (p.rate, p.frozen.is_some());
        let at = |from: f64| (due(now, active - from, rate, held), 0.0);
        if active < 0.0 {
            return;
        }
        let total = a.active_duration();
        let is_ended = active >= total;
        let iteration = if a.duration > 0.0 { (active.min(total) / a.duration).floor() } else { 0.0 };
        if p.phase == 0 {
            events.add(p.node, "animationstart", &a.name, (-a.delay).max(0.0).min(total), at((-a.delay).max(0.0).min(total)));
            (p.phase, p.iteration) = (1, iteration);
        } else if p.phase == 1 && !is_ended && iteration != p.iteration {
            events.add(p.node, "animationiteration", &a.name, iteration * a.duration, at(iteration * a.duration));
            p.iteration = iteration;
        }
        if is_ended && p.phase == 1 {
            events.add(p.node, "animationend", &a.name, total, at(total));
            p.phase = 2;
        }
    }

    /// The values of this moment given to the animated nodes; returns the nodes changed with the fields to send (a text
    /// leaf's colour alone as TEXT_RGBA, its font as CONTENT, a box's strut as CONTENT), and whether each became
    /// transformed or stopped being so. An opacity animation moves its element's group opacity (the layer it is drawn as
    /// fades, nothing inside it is restyled). An animation that ended gives its nodes their own values back, or its end
    /// with a forwards fill.
    pub fn advance(&mut self, now: f64, page: &mut Page) -> Vec<(usize, u32, bool)> {
        let mut changed = Vec::new();
        BEGUN.with(|begun| begun.set(false));
        self.clock = Some((now, std::time::Instant::now()));
        if !self.active() && !self.due(now) && !self.held_back {
            return changed;
        }
        let mut frame = Frame::default();
        // Animations a state took away: their nodes' own values once more.
        for p in std::mem::take(&mut self.removed) {
            write_at(&mut self.held, &mut frame, page, &p, None);
        }
        // The ended ones that keep their end, under the running ones (as CSS keeps their effect).
        for p in self.filled.iter_mut() {
            let end = p.animation.sample(p.time(now), true);
            if let Some(progress) = end.progress {
                write_at(&mut self.held, &mut frame, page, p, Some((progress, end.before)));
            }
            p.dirty = false;
        }
        // The running ones, a node's later over its earlier (the last name listed wins, §3).
        let mut finished: Vec<u64> = Vec::new();
        for p in self.playing.iter_mut() {
            let time = p.time(now);
            // (Its events as its time goes forwards; one held, by a script or paused as it began, tells where it was put, as
            // Blink's phases do.)
            if p.rate > 0.0 {
                Self::report(&mut self.events, p, time, now);
            }
            let at = p.animation.sample(time, p.rate >= 0.0);
            write_at(&mut self.held, &mut frame, page, p, at.progress.map(|progress| (progress, at.before)));
            p.dirty = false;
            if p.frozen.is_none() && p.rate > 0.0 && ended(&p.animation, time) {
                finished.push(p.id);
            }
        }
        // The scripts' animations, over the CSS ones, at their local time (before or after their active interval as their
        // rate goes: Web Animations 1 §4.6.2's animation direction).
        for s in self.scripted.iter_mut() {
            s.dirty = false;
            if s.node == NO_NODE || s.node >= page.nodes.len() {
                continue;
            }
            let Some(local) = s.clock.local(now) else { continue };
            for part in &s.parts {
                let at = part.animation.sample(local, s.clock.rate >= 0.0);
                write_at(&mut self.held, &mut frame, page, part, at.progress.map(|progress| (progress, at.before)));
            }
        }
        // The discrete properties of both: the declarations each gives its element at this moment (a later animation's
        // over an earlier one's), told to the page's compilation where they changed.
        let mut declared: HashMap<usize, Vec<(String, String)>> = HashMap::new();
        let ended = self.filled.iter().map(|p| (p, p.animation.progress(p.time(now))));
        let running = self.playing.iter().map(|p| (p, p.animation.sample(p.time(now), p.rate >= 0.0).progress));
        for (p, progress) in ended.chain(running) {
            if let Some(progress) = progress.filter(|_| p.node < page.nodes.len()) {
                declare(&mut declared, p.node, &p.animation.discrete, progress);
            }
        }
        for s in self.scripted.iter().filter(|s| !s.discrete.is_empty() && s.node != NO_NODE && s.node < page.nodes.len()) {
            let Some(local) = s.clock.local(now) else { continue };
            let Some(progress) = s.sampler.sample(local, s.clock.rate >= 0.0).progress else { continue };
            declare(&mut declared, s.node, &s.discrete, progress);
        }
        self.held_back = false;
        for n in &self.out_of_sight {
            if !declared.contains_key(n) || declared.get(n) == self.declared.get(n) {
                continue;
            }
            self.held_back = true;
            match self.declared.get(n) {
                Some(last) => drop(declared.insert(*n, last.clone())),
                None => drop(declared.remove(n)),
            }
        }
        for (&n, list) in &declared {
            if self.declared.get(&n) != Some(list) {
                self.declarations_wanted.push((n, list.clone()));
            }
        }
        for &n in self.declared.keys() {
            if !declared.contains_key(&n) {
                self.declarations_wanted.push((n, Vec::new()));
            }
        }
        self.declared = declared;
        self.declarations_due = false;
        // (In the order they play in: one walk, however many end together.)
        if !finished.is_empty() {
            let mut finished = finished.into_iter().peekable();
            for p in std::mem::take(&mut self.playing) {
                match (finished.next_if_eq(&p.id), p.animation.fill) {
                    (None, _) => self.playing.push(p),
                    (_, Fill::Forwards | Fill::Both) => self.filled.push(p),
                    _ => self.done.push(p),
                }
            }
        }
        // An opacity animation moves its element's group opacity: the layer it is drawn as fades (the window is drawn
        // again while it runs).
        for (element, opacity) in std::mem::take(&mut frame.opacities) {
            self.layers_changed |= set_group_opacity(page, element, Some(opacity));
        }
        // An animation of visibility: the element drawn so by its compilation (as an animation's, kept over its states'
        // changes until it gives it no more), every point strictly between visible and not visible keyframes visible.
        for (n, visibility) in std::mem::take(&mut frame.visibilities) {
            match visibility {
                Some(v) => {
                    if self.visibility.insert(n, v) != Some(v) || page.nodes.get(n).is_some_and(|node| node.visibility[0] != v) {
                        self.visibility_wanted.push((n, Some(v)));
                    }
                }
                None => {
                    if self.visibility.remove(&n).is_some() {
                        self.visibility_wanted.push((n, None));
                    }
                }
            }
        }
        for &n in &frame.order {
            let h = self.held.get_mut(&n).expect("held");
            let node = &mut page.nodes[n];
            let mut f = 0u32;
            if node.text.is_some() {
                let before = node.text_style.clone();
                let mut next = before.clone();
                (next.rgba, next.font_size, next.line_height, next.letter_spacing) = (h.now.text_rgba, h.now.font[0], h.now.font[1], h.now.font[2]);
                if next != before {
                    f |= if font_of(&next) != font_of(&before) { field::CONTENT } else { field::TEXT_RGBA };
                    node.text_style = next;
                }
                (h.written.text_rgba, h.written.font) = (h.now.text_rgba, h.now.font);
            }
            if let Some(strut) = node.strut.as_deref_mut() {
                if font_of(strut) != h.strut {
                    (strut.font_size, strut.line_height, strut.letter_spacing) = (h.strut[0], h.strut[1], h.strut[2]);
                    f |= field::CONTENT;
                }
                h.written_strut = h.strut;
            }
            let current = Values::of(&node.style, 0);
            let lengths = if h.lengths { h.now.lengths } else { current.lengths };
            let next = Values { rgba: h.now.rgba, border_rgba: h.now.border_rgba, text_rgba: 0, transform: h.now.transform, lengths, font: [0.0; 3] };
            let toggled = toggles(&current.transform, &next.transform);
            if next != current {
                f |= changed_fields(&current, &next);
                write(&mut node.style, &next);
            }
            if node.factors != h.now_factors {
                node.factors = h.now_factors.clone();
                f |= field::POSITION;
            }
            h.written_factors = h.now_factors.take();
            if h.lengths {
                h.written.lengths = h.now.lengths;
            }
            // Its box-shadow, which the host paints (nothing for the core).
            if h.shadows {
                if node.shadows != h.now_shadows {
                    node.shadows = h.now_shadows.clone();
                }
                h.written_shadows = h.now_shadows.clone();
            }
            (h.written.rgba, h.written.border_rgba, h.written.transform, h.has_written) = (h.now.rgba, h.now.border_rgba, h.now.transform, true);
            if f != 0 {
                changed.push((n, f, toggled));
            }
        }
        // What no animation writes to any more keeps the values written above: what was held of it is forgotten (a script
        // animation's own values are kept while it lasts: cancelled, it gives them back).
        if self.playing.is_empty() && self.scripted.is_empty() {
            self.held.clear();
        }
        self.driven = frame.driven;
        changed
    }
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
                font: None,
                transform_source: None,
                visibility: lilyframe_compiler::node::VISIBLE,
                shadows: None,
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
            iteration_start: 0.0,
            end_delay: 0.0,
            easing: Easing::linear(),
            discrete: Vec::new(),
            gaps: Vec::new(),
            along: None,
        }
    }

    /// `widening`, but of a property that scripts alone are told of.
    fn told(delay: f64, iterations: f64) -> Animation {
        let keys = vec![(0.0, Easing::linear(), Some("1px".to_string())), (1.0, Easing::linear(), Some("2px".to_string()))];
        let discrete = vec![Discrete { property: format!("{TOLD}--u"), keys, own: None }];
        Animation { fields: af::NONE, lengths: None, discrete, delay, iterations, ..widening() }
    }

    /// An animation that gives scripts alone something asks for a frame at what it reports, and for none between.
    #[test]
    fn an_animation_that_draws_nothing_asks_for_no_frame_but_at_its_events() {
        let playing = |animation: Animation| {
            let motion = NodeMotion { animations: Some(vec![animation]), ..NodeMotion::default() };
            let page = page(Some(motion));
            let mut a = Animations::default();
            a.start(0.0, &page);
            (page, a)
        };
        let (mut p, mut a) = playing(told(500.0, 2.0));
        assert!(a.active(), "new: its first frame");
        assert!(a.advance(0.0, &mut p).is_empty());
        assert_eq!((a.active(), a.next_report()), (false, Some(500.0)), "its start");
        assert!(a.advance(400.0, &mut p).is_empty() && !a.due(499.0) && a.due(500.0));
        a.advance(500.0, &mut p);
        assert_eq!((a.active(), a.next_report()), (false, Some(2500.0)), "its end: nobody listens to its iterations");
        a.advance(2500.0, &mut p);
        assert_eq!((a.active(), a.next_report()), (false, None));
        assert_eq!(kinds(a.events.take()), vec![("animationstart", "w".into(), 0.0), ("animationend", "w".into(), 2.0)]);
        // One without an end reports its start and wakes nothing more, until its iterations are listened to.
        let (mut p, mut a) = playing(told(0.0, f64::INFINITY));
        a.advance(0.0, &mut p);
        assert_eq!((a.active(), a.next_report()), (false, None));
        assert_eq!(kinds(a.events.take()), vec![("animationstart", "w".into(), 0.0)]);
        std::thread::scope(|threads| {
            // (Heard on its own thread: the others' tests are of pages that listen to nothing.)
            threads.spawn(|| {
                hear_iterations();
                let (mut p, mut a) = playing(told(0.0, f64::INFINITY));
                a.advance(0.0, &mut p);
                assert_eq!((a.active(), a.next_report()), (false, Some(1000.0)));
                a.advance(1000.0, &mut p);
                assert_eq!(a.next_report(), Some(2000.0));
            });
        });
        // One that draws asks for each.
        let (mut p, mut a) = playing(widening());
        a.advance(0.0, &mut p);
        assert_eq!((a.active(), a.next_report()), (true, None));
    }

    /// A page whose only animation is one of those is at rest between its start and its end, woken by then, and its scripts
    /// are told that it ended.
    #[test]
    fn a_page_whose_only_animation_draws_nothing_is_at_rest_until_its_end() {
        let page = "<!doctype html><style>@keyframes u { from { --u: 1px } to { --u: 2px } } #a { animation: u 300ms }</style><body><div id=a>a</div></body>";
        let dir = std::env::temp_dir().join(format!("lf-told-rest-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), page).unwrap();
        let mut opened = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        let view = &mut opened.view;
        view.lay_out_in_motion(400.0, 300.0).unwrap();
        let end = std::time::Instant::now() + std::time::Duration::from_millis(300);
        let mut told: Vec<&str> = view.take_css_events().into_iter().map(|e| e.kind).collect();
        assert_eq!(told, ["animationstart"]);
        assert!(!view.animating_why().contains("animations"), "{}", view.animating_why());
        let wake = view.wake_at().expect("woken for its end");
        assert!(wake <= end, "{:?} late", wake - end);
        std::thread::sleep(wake.saturating_duration_since(std::time::Instant::now()));
        view.lay_out_in_motion(400.0, 300.0).unwrap();
        told.extend(view.take_css_events().into_iter().map(|e| e.kind));
        assert_eq!(told, ["animationstart", "animationend"]);
        assert!(!view.animating_why().contains("animations"));
    }

    /// The same of a transition.
    #[test]
    fn a_transition_that_draws_nothing_asks_for_no_frame_but_at_its_events() {
        let spec = |property: &str| TransitionSpec { property: property.into(), duration: 400.0, delay: 100.0, easing: Easing::linear() };
        let mut page = page(None);
        let mut t = Transitions::default();
        t.intercept_declared(0.0, 0, Some(&[spec("--u")]), &format!("{TOLD}--u"), "1px", "3px");
        assert_eq!((t.active(), t.next_report()), (false, Some(100.0)));
        t.advance(100.0, &mut page);
        assert_eq!((t.active(), t.next_report()), (false, Some(500.0)));
        assert_eq!(t.computed_value(300.0, 0, "--u", None).as_deref(), Some("2px"));
        t.advance(500.0, &mut page);
        assert_eq!((t.active(), t.next_report()), (false, None));
        let names = |events: Vec<CssEvent>| events.into_iter().map(|e| e.kind).collect::<Vec<_>>();
        assert_eq!(names(t.events.take()), ["transitionrun", "transitionstart", "transitionend"]);
        // Read by something drawn, it asks for each.
        t.intercept_declared(600.0, 0, Some(&[spec("--u")]), "--u", "1px", "3px");
        assert_eq!((t.active(), t.next_report()), (true, None));
    }

    /// A border whose line comes halfway (`allow-discrete`): its thickness moves by declarations, not by the host too, whose own
    /// transition of it ended this one for the scripts.
    #[test]
    fn a_border_that_gets_a_line_has_one_transition_of_its_thickness() {
        let spec = TransitionSpec { property: "border-top".into(), duration: 400.0, delay: 0.0, easing: Easing::linear() };
        let page = page(None);
        let current = Values::of(&page.nodes[0].style, 0);
        let mut target = current;
        target.lengths[usize::from(length::BORDER_TOP_WIDTH - length::WIDTH)] = UiLength::Points(5.0);
        let mut t = Transitions::default();
        let specs = Some(std::slice::from_ref(&spec));
        t.intercept(0.0, 0, specs, &current, &target, (None, None));
        t.intercept_declared(0.0, 0, specs, "border-top-width", "3px", "5px");
        t.intercept(10.0, 0, specs, &current, &target, (None, None));
        assert_eq!(t.computed_value(200.0, 0, "border-top-width", None).as_deref(), Some("4px"));
        let told: Vec<_> = t.events.take().into_iter().map(|e| (e.kind, e.name)).collect();
        assert_eq!(told, [("transitionrun", "border-top-width".to_string())]);
    }

    #[test]
    fn a_width_transitions_and_its_events_are_given() {
        let spec = TransitionSpec { property: "width".into(), duration: 400.0, delay: 0.0, easing: Easing::linear() };
        let mut page = page(None);
        let current = Values::of(&page.nodes[0].style, 0);
        let mut target = current;
        target.lengths[0] = UiLength::Points(300.0);
        let mut t = Transitions::default();
        let shown = t.intercept(0.0, 0, Some(std::slice::from_ref(&spec)), &current, &target, (None, None));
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
    fn a_transformation_transitions_by_its_functions() {
        use lilyframe_compiler::compiler::transform::{compiled_length, TransformSource};
        let source = |t: &str| TransformSource::of(Some(t), None, None, None, None, &compiled_length).unwrap();
        let matrix = |s: &TransformSource| raw(&s.matrix().unwrap().to_ui());
        let close = |a: [f64; 10], b: [f64; 10]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-9);
        let spec = TransitionSpec { property: "transform".into(), duration: 400.0, delay: 0.0, easing: Easing::linear() };
        let specs = Some(std::slice::from_ref(&spec));
        let drawn = |page: &Page| Values::of(&page.nodes[0].style, 0).transform;
        // A chevron turned (none to rotate(180deg), about its centre): halfway a quarter turn about its centre, where
        // its matrices blended would have moved it half its size off.
        let mut page = page(None);
        let current = Values::of(&page.nodes[0].style, 0);
        let turned = source("rotate(180deg)");
        let mut target = current;
        target.transform = matrix(&turned);
        let mut t = Transitions::default();
        let shown = t.intercept(0.0, 0, specs, &current, &target, (None, Some(&turned)));
        write(&mut page.nodes[0].style, &shown);
        t.advance(200.0, &mut page);
        assert!(close(drawn(&page), matrix(&source("rotate(90deg)"))), "{:?}", drawn(&page));
        // Turned back from there: from its functions of this moment, back about its centre in half the time (§3.1).
        let shown = t.intercept(200.0, 0, specs, &Values::of(&page.nodes[0].style, 0), &current, (Some(&turned), None));
        write(&mut page.nodes[0].style, &shown);
        t.advance(300.0, &mut page);
        assert!(close(drawn(&page), matrix(&source("rotate(45deg)"))), "{:?}", drawn(&page));
        t.advance(400.0, &mut page);
        assert_eq!(drawn(&page), [0.0; 10]);
        // Two functions drawing one matrix are two values: rotate(0) to rotate(360deg) turns once.
        let mut t = Transitions::default();
        let (still, round) = (source("rotate(0deg)"), source("rotate(360deg)"));
        let (mut at_rest, mut turned_once) = (current, current);
        (at_rest.transform, turned_once.transform) = (matrix(&still), matrix(&round));
        t.intercept(0.0, 0, specs, &at_rest, &turned_once, (Some(&still), Some(&round)));
        t.advance(100.0, &mut page);
        assert!(close(drawn(&page), matrix(&source("rotate(90deg)"))), "{:?}", drawn(&page));
    }

    #[test]
    fn a_transition_out_of_the_page_keeps_its_depth() {
        use lilyframe_compiler::compiler::transform::compiled_length;
        let source = |list: &str| TransformSource::of(Some(list), None, None, None, None, &compiled_length).unwrap();
        let deep = |list: &str| source(list).factors().unwrap();
        let near = |page: &Page, list: &str| {
            let (a, b) = (page.nodes[0].factors.as_ref().unwrap().at(100.0, 50.0), deep(list).at(100.0, 50.0));
            assert!(a.iter().flatten().zip(b.iter().flatten()).all(|(a, b)| (a - b).abs() < 1e-9), "{a:?} {b:?}");
        };
        let matrix = |s: &TransformSource| canonical(raw(&s.matrix().unwrap().to_ui()));
        let specs = [TransitionSpec { property: "transform".into(), duration: 400.0, delay: 0.0, easing: Easing::linear() }];
        let specs = Some(&specs[..]);
        let mut page = page(None);
        let mut t = Transitions::default();
        // A card turned round: half way it is seen from its edge, as its matrix alone says too; at a quarter its depth shows.
        let (still, turned) = (source("rotateY(0deg)"), source("rotateY(180deg)"));
        let at_rest = Values::of(&page.nodes[0].style, 0);
        let (mut before, mut after) = (at_rest, at_rest);
        (before.transform, after.transform) = (matrix(&still), matrix(&turned));
        page.nodes[0].factors = turned.factors().map(Box::new);
        let shown = t.intercept(0.0, 0, specs, &before, &after, (Some(&still), Some(&turned)));
        write(&mut page.nodes[0].style, &shown);
        t.draw_depth(0.0, 0, &mut page);
        assert!(page.nodes[0].factors.as_ref().is_none_or(|f| f.at(100.0, 50.0) == Factors::default().at(100.0, 50.0)));
        assert_eq!(t.advance(100.0, &mut page), [(0, field::POSITION, false)]);
        near(&page, "rotateY(45deg)");
        t.advance(400.0, &mut page);
        near(&page, "rotateY(180deg)");
        // What only comes nearer moves too, though its matrix is the same all along.
        let (far, close) = (source("translateZ(0px)"), source("translateZ(100px)"));
        let mut at = at_rest;
        at.transform = matrix(&far);
        page.nodes[0].factors = close.factors().map(Box::new);
        t.intercept(1000.0, 0, specs, &at, &at, (Some(&far), Some(&close)));
        t.draw_depth(1000.0, 0, &mut page);
        t.advance(1000.0, &mut page);
        assert_eq!(t.advance(1200.0, &mut page), [(0, field::POSITION, false)]);
        near(&page, "translateZ(50px)");
        t.advance(1400.0, &mut page);
        near(&page, "translateZ(100px)");
    }

    #[test]
    fn a_box_shadow_transitions_as_blink_draws_it() {
        use lilyframe_compiler::node::Shadow;
        let shadow = |y: f64, blur: f64, rgba: u32, inset: bool| Shadow { x: 0.0, y, blur, spread: 0.0, rgba: Some(rgba), inset };
        let spec = TransitionSpec { property: "box-shadow".into(), duration: 1000.0, delay: 0.0, easing: Easing::linear() };
        let mut page = page(None);
        let lifted = vec![shadow(8.0, 16.0, 0x0000_00FF, false)];
        let mut t = Transitions::default();
        // From none: drawn from none at its start, half way at its middle (the colour fading in), as it is at its end.
        let shown = t.intercept_shadows(0.0, 0, Some(std::slice::from_ref(&spec)), &[], &lifted);
        assert_eq!(shown, Some(vec![shadow(0.0, 0.0, 0, false)]));
        page.nodes[0].shadows = shown.map(Box::new);
        t.advance(500.0, &mut page);
        assert_eq!(page.nodes[0].shadows.as_deref(), Some(&vec![shadow(4.0, 8.0, 0x0000_0080, false)]));
        let mut events = Vec::new();
        t.advance(1000.0, &mut page);
        events.extend(t.events.take().into_iter().map(|e| (e.kind, e.name)));
        assert_eq!(page.nodes[0].shadows.as_deref(), Some(&lifted));
        assert!(!t.active());
        assert!(events.contains(&("transitionend", "box-shadow".to_string())));
        // Back to none half way through: shortened to the time it ran (§3.1), padded to the largest list.
        t.intercept_shadows(2000.0, 0, Some(std::slice::from_ref(&spec)), &[], &lifted);
        t.advance(2250.0, &mut page);
        let drawn = page.nodes[0].shadows.as_deref().cloned().unwrap_or_default();
        t.intercept_shadows(2250.0, 0, Some(std::slice::from_ref(&spec)), &drawn, &[]);
        t.advance(2500.0, &mut page);
        assert_eq!(page.nodes[0].shadows, None, "back where it started after 250 ms, not 1 s");
        // One inset and one not: not interpolable, the value at once.
        let inset = vec![shadow(8.0, 16.0, 0x0000_00FF, true)];
        assert_eq!(t.intercept_shadows(3000.0, 0, Some(std::slice::from_ref(&spec)), &lifted, &inset), None);
        // Not named by the transitions: at once.
        let opacity = TransitionSpec { property: "opacity".into(), ..spec.clone() };
        assert_eq!(t.intercept_shadows(3000.0, 0, Some(std::slice::from_ref(&opacity)), &[], &lifted), None);
        assert!(!t.active());
    }

    #[test]
    fn a_keyframe_animation_moves_box_shadows() {
        use lilyframe_compiler::node::Shadow;
        let ring = |spread: f64, rgba: u32| Shadow { x: 0.0, y: 0.0, blur: 0.0, spread, rgba: Some(rgba), inset: false };
        let mut pulse = widening();
        pulse.fields = af::SHADOW;
        pulse.lengths = None;
        (pulse.frames[0].shadows, pulse.frames[1].shadows) = (Some(vec![]), Some(vec![ring(10.0, 0xFF00_00FF)]));
        let mut page = page(Some(NodeMotion { transitions: None, animations: Some(vec![pulse]), animated_opacity: None }));
        // (The record carried them to the page: ANIMATION_SHADOWS.)
        let read = page.nodes[0].motion.as_ref().and_then(|m| m.animations.as_ref()).expect("its animation");
        assert_eq!(read[0].frames[1].shadows, Some(vec![ring(10.0, 0xFF00_00FF)]));
        let mut a = Animations::default();
        a.start(0.0, &page);
        a.advance(500.0, &mut page);
        assert_eq!(page.nodes[0].shadows.as_deref(), Some(&vec![ring(5.0, 0xFF00_0080)]));
        // Taken away by a state: its own shadows (none) again.
        a.restyle(600.0, 0, None);
        a.advance(600.0, &mut page);
        assert_eq!(page.nodes[0].shadows, None);
    }

    /// A side menu's `grid-template-columns: 56px 1fr` to `280px 1fr` over 250 ms: its lists of each moment in its
    /// grid strings, sent with its display, its events those of `grid-template-columns`; closed half way, back in the
    /// time it ran (§3.1). A list of another count of tracks changes at once.
    #[test]
    fn a_grid_track_list_transitions_track_by_track() {
        let spec = TransitionSpec { property: "grid-template-columns".into(), duration: 250.0, delay: 0.0, easing: Easing::linear() };
        let specs = Some(std::slice::from_ref(&spec));
        let mut page = page(None);
        let grid = |columns: &str| Some(Box::new([columns.to_string(), String::new(), String::new(), String::new(), String::new()]));
        page.nodes[0].grid = grid("280px 1fr");
        let mut t = Transitions::default();
        let shown = t.intercept_tracks(0.0, 0, specs, 0, "56px 1fr", "280px 1fr");
        assert_eq!(shown.as_deref(), Some("56px 1fr"));
        page.nodes[0].grid = grid("56px 1fr");
        assert!(t.moves_tracks(0, 0) && !t.moves_tracks(0, 1));
        let moved = t.advance(125.0, &mut page);
        assert_eq!(page.nodes[0].grid.as_ref().unwrap()[0], "168px 1fr");
        assert_eq!(moved, vec![(0, crate::style::field::DISPLAY, false)]);
        assert_eq!(
            kinds(t.events.take()),
            vec![("transitionrun", "grid-template-columns".into(), 0.0), ("transitionstart", "grid-template-columns".into(), 0.0)]
        );
        // Closed half way: from where it is, back in the 125 ms it took.
        let drawn = page.nodes[0].grid.as_ref().unwrap()[0].clone();
        assert_eq!(t.intercept_tracks(125.0, 0, specs, 0, &drawn, "56px 1fr").as_deref(), Some("168px 1fr"));
        t.advance(187.5, &mut page);
        assert_eq!(page.nodes[0].grid.as_ref().unwrap()[0], "112px 1fr");
        t.advance(250.0, &mut page);
        assert_eq!(page.nodes[0].grid.as_ref().unwrap()[0], "56px 1fr");
        assert!(!t.active());
        assert_eq!(
            kinds(t.events.take()),
            vec![
                ("transitioncancel", "grid-template-columns".into(), 0.125),
                ("transitionrun", "grid-template-columns".into(), 0.0),
                ("transitionstart", "grid-template-columns".into(), 0.0),
                ("transitionend", "grid-template-columns".into(), 0.125),
            ]
        );
        // Rows by `grid-template`; another count of tracks, or a property not named: at once.
        let rows = TransitionSpec { property: "grid-template".into(), ..spec.clone() };
        assert_eq!(t.intercept_tracks(0.0, 0, Some(std::slice::from_ref(&rows)), 1, "0fr", "1fr").as_deref(), Some("0fr"));
        assert!(t.moves_tracks(0, 1));
        assert_eq!(t.intercept_tracks(0.0, 0, specs, 0, "1fr 1fr", "1fr"), None);
        let width = TransitionSpec { property: "width".into(), ..spec.clone() };
        assert_eq!(t.intercept_tracks(0.0, 0, Some(std::slice::from_ref(&width)), 0, "56px 1fr", "280px 1fr"), None);
    }

    #[test]
    fn an_outline_colour_transitions_as_blink_draws_it() {
        use lilyframe_compiler::node::{BorderLine, Outline};
        // A box outlined in red (its compiled record carries its outline to the page), focused: blue.
        let mut tree = Tree::default();
        let mut node = CompiledNode::new(UiStyle::initial());
        node.outline = Some(Box::new(Outline { width: 2.0, offset: 0.0, rgba: 0xFF00_00FF, auto: false, line: BorderLine::Solid, sides: None }));
        let id = tree.add_node(node);
        let record = lilyframe_compiler::record::record(&tree, id, &HashMap::from([(id, 0)]));
        let mut page = Page::from_bundle(&crate::bundle::Bundle { nodes: vec![(-1, record)], ..Default::default() }).expect("the page");
        let (red, blue) = (0xFF00_00FFu32, 0x0000_FFFFu32);
        assert_eq!(page.nodes[0].outline.as_ref().map(|o| o.rgba), Some(red));
        let spec = TransitionSpec { property: "outline-color".into(), duration: 1000.0, delay: 0.0, easing: Easing::linear() };
        let mut t = Transitions::default();
        let drawn = |page: &Page| page.nodes[0].outline.as_ref().map(|o| o.rgba);
        // Drawn red at its start, half way (premultiplied, as Blink's CSSColorInterpolationType) at its middle, blue at
        // its end.
        assert_eq!(t.intercept_outline(0.0, 0, Some(std::slice::from_ref(&spec)), red, blue), Some(red));
        t.advance(500.0, &mut page);
        assert_eq!(drawn(&page), Some(mix(red, blue, 0.5)));
        let mut events = Vec::new();
        t.advance(1000.0, &mut page);
        events.extend(t.events.take().into_iter().map(|e| (e.kind, e.name)));
        assert_eq!(drawn(&page), Some(blue));
        assert!(!t.active());
        assert!(events.contains(&("transitionend", "outline-color".to_string())));
        // Back to red a quarter of the way: shortened to the time it ran (§3.1).
        t.intercept_outline(2000.0, 0, Some(std::slice::from_ref(&spec)), blue, red);
        t.advance(2250.0, &mut page);
        let now = drawn(&page).unwrap();
        assert_eq!(t.intercept_outline(2250.0, 0, Some(std::slice::from_ref(&spec)), now, blue), Some(now));
        t.advance(2500.0, &mut page);
        assert_eq!(drawn(&page), Some(blue), "back where it started after 250 ms, not 1 s");
        // `outline` and `opacity` (folded into it) name it too; what does not, does not.
        for (property, moves) in [("outline", true), ("opacity", true), ("border-color", false)] {
            let named = TransitionSpec { property: property.into(), ..spec.clone() };
            let mut t = Transitions::default();
            assert_eq!(t.intercept_outline(0.0, 0, Some(std::slice::from_ref(&named)), red, blue).is_some(), moves, "{property}");
        }
    }

    #[test]
    fn an_overshooting_easing_keeps_opacity_within_0_and_1() {
        assert_eq!(interpolate(OPACITY, points(0.0), points(1.0), 1.2).length.value, 1.0);
        assert_eq!(interpolate(OPACITY, points(1.0), points(0.0), 1.2).length.value, 0.0);
        assert_eq!(interpolate(OPACITY, points(0.0), points(1.0), 0.25).length.value, 0.25);
        // (Not a letter spacing, which may be negative.)
        assert_eq!(interpolate(LETTER_SPACING, points(0.0), points(1.0), -0.5).length.value, -0.5);
    }

    #[test]
    fn a_visibility_transitions_as_blink_draws_it() {
        use lilyframe_compiler::node::{HIDDEN, VISIBLE};
        // Blink's CSSVisibilityNonInterpolableValue::Visibility: its start at 0, its end at 1, visible between.
        assert_eq!(visibility_at(VISIBLE, HIDDEN, 0.999), VISIBLE);
        assert_eq!(visibility_at(HIDDEN, VISIBLE, 0.001), VISIBLE);
        assert_eq!(visibility_at(HIDDEN, VISIBLE, 0.0), HIDDEN);
        assert_eq!(visibility_at(VISIBLE, HIDDEN, 1.0), HIDDEN);
        let spec = |duration: f64, delay: f64| TransitionSpec { property: "visibility".into(), duration, delay, easing: Easing::linear() };
        // A menu hidden by a state (`transition: opacity 1s, visibility 1s`): its compiler holds it visible, drawn so
        // until the transition's end, then as it computes.
        let mut page = page(None);
        page.nodes[0].visibility = [VISIBLE, HIDDEN];
        let mut t = Transitions::default();
        let one = spec(1000.0, 0.0);
        t.intercept_visibility(0.0, 0, Some(std::slice::from_ref(&one)), [VISIBLE, HIDDEN]);
        t.advance(500.0, &mut page);
        assert!(t.visibility_wanted.is_empty());
        t.advance(999.0, &mut page);
        assert!(t.visibility_wanted.is_empty());
        t.advance(1000.0, &mut page);
        assert_eq!(std::mem::take(&mut t.visibility_wanted), vec![(0, None)]);
        assert!(!t.active());
        assert_eq!(
            kinds(t.events.take()),
            vec![("transitionrun", "visibility".into(), 0.0), ("transitionstart", "visibility".into(), 0.0), ("transitionend", "visibility".into(), 1.0)]
        );
        // Shown by a state: hidden at its start, visible from its first moment on (as it computes: given back).
        page.nodes[0].visibility = [HIDDEN, VISIBLE];
        t.intercept_visibility(2000.0, 0, Some(std::slice::from_ref(&one)), [HIDDEN, VISIBLE]);
        t.advance(2000.0, &mut page);
        assert!(t.visibility_wanted.is_empty());
        t.advance(2016.0, &mut page);
        assert_eq!(std::mem::take(&mut t.visibility_wanted), vec![(0, None)]);
        // Given back, it goes on to its end (its events), asking nothing more.
        page.nodes[0].visibility = [VISIBLE, VISIBLE];
        t.intercept_visibility(2016.0, 0, Some(std::slice::from_ref(&one)), [VISIBLE, VISIBLE]);
        t.advance(2500.0, &mut page);
        assert!(t.active() && t.visibility_wanted.is_empty());
        t.advance(3000.0, &mut page);
        assert!(!t.active());
        // `visibility 0s .3s` (a menu kept shown while it fades): visible through the delay, hidden at its end.
        page.nodes[0].visibility = [VISIBLE, HIDDEN];
        let delayed = spec(0.0, 300.0);
        t.intercept_visibility(4000.0, 0, Some(std::slice::from_ref(&delayed)), [VISIBLE, HIDDEN]);
        t.advance(4299.0, &mut page);
        assert!(t.visibility_wanted.is_empty());
        t.advance(4300.0, &mut page);
        assert_eq!(std::mem::take(&mut t.visibility_wanted), vec![(0, None)]);
        // Hidden while it computes visible again (a state undone): no transition, drawn as it computes.
        page.nodes[0].visibility = [VISIBLE, HIDDEN];
        t.intercept_visibility(5000.0, 0, Some(std::slice::from_ref(&one)), [VISIBLE, HIDDEN]);
        t.intercept_visibility(5100.0, 0, Some(std::slice::from_ref(&one)), [VISIBLE, VISIBLE]);
        assert!(!t.active());
    }

    #[test]
    fn a_zero_duration_transition_waits_for_its_delay() {
        let spec = TransitionSpec { property: "width".into(), duration: 0.0, delay: 300.0, easing: Easing::linear() };
        let mut page = page(None);
        let current = Values::of(&page.nodes[0].style, 0);
        let mut target = current;
        target.lengths[0] = UiLength::Points(300.0);
        let mut t = Transitions::default();
        let shown = t.intercept(0.0, 0, Some(std::slice::from_ref(&spec)), &current, &target, (None, None));
        assert_eq!(shown.lengths[0], UiLength::Points(100.0));
        write(&mut page.nodes[0].style, &shown);
        t.advance(299.0, &mut page);
        assert_eq!(width(&page), UiLength::Points(100.0));
        t.advance(300.0, &mut page);
        assert_eq!(width(&page), UiLength::Points(300.0));
    }

    #[test]
    fn a_keyframe_animation_gives_visibility_as_blink_draws_it() {
        use lilyframe_compiler::node::{HIDDEN, VISIBLE};
        // Visible to hidden over a second with a colour, its end kept: a visible element's colours throughout, faded out
        // only where it is drawn hidden; its visibility asked of its compilation as an animation's.
        let mut fading = widening();
        fading.fields = af::VISIBILITY | af::RGBA;
        fading.lengths = None;
        fading.fill = Fill::Forwards;
        (fading.frames[0].rgba, fading.frames[1].rgba) = (0x0000_FFFF, 0xFF00_00FF);
        fading.frames[1].visibility = HIDDEN;
        let mut page = page(Some(NodeMotion { transitions: None, animations: Some(vec![fading.clone()]), animated_opacity: None }));
        // (The record carried the keyframes' visibility to the page: ANIMATION_VISIBILITY.)
        let read = page.nodes[0].motion.as_ref().and_then(|m| m.animations.as_ref()).expect("its animation");
        assert_eq!(read[0].frames.iter().map(|k| k.visibility).collect::<Vec<_>>(), vec![VISIBLE, HIDDEN]);
        let mut a = Animations::default();
        a.start(0.0, &page);
        a.advance(0.0, &mut page);
        assert_eq!(std::mem::take(&mut a.visibility_wanted), vec![(0, Some(VISIBLE))]);
        assert!(a.gives_visibility(0));
        a.advance(999.0, &mut page);
        assert!(a.visibility_wanted.is_empty(), "visible until its end");
        assert_eq!(page.nodes[0].style.rgba() & 0xFF, 0xFF);
        a.advance(1000.0, &mut page);
        assert_eq!(std::mem::take(&mut a.visibility_wanted), vec![(0, Some(HIDDEN))]);
        assert_eq!(page.nodes[0].style.rgba(), 0xFF00_0000, "its end's colour, faded out");
        // Its compilation draws it hidden: nothing more asked while its end is kept.
        page.nodes[0].visibility = [HIDDEN, VISIBLE];
        a.rewrite();
        a.advance(1100.0, &mut page);
        assert!(a.visibility_wanted.is_empty());
        // Taken away by a state: given back.
        a.restyle(1200.0, 0, None);
        a.advance(1200.0, &mut page);
        assert_eq!(std::mem::take(&mut a.visibility_wanted), vec![(0, None)]);
        assert!(!a.gives_visibility(0));
    }

    #[test]
    fn auto_to_pixels_does_not_transition() {
        let spec = TransitionSpec { property: "all".into(), duration: 400.0, delay: 0.0, easing: Easing::linear() };
        let mut current = Values::default();
        current.lengths[0] = UiLength::default();
        let mut target = current;
        target.lengths[0] = UiLength::Points(300.0);
        let mut t = Transitions::default();
        let shown = t.intercept(0.0, 0, Some(std::slice::from_ref(&spec)), &current, &target, (None, None));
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
        a.free(0, &page);
        assert!(a.driven[&0] != 0, "still listed: its width is still the animation's");
        a.advance(800.0, &mut page);
        assert_eq!(width(&page), UiLength::Points(240.0), "still listed: it goes on");
        a.restyle(900.0, 0, None);
        a.free(0, &page);
        assert!(a.driven.is_empty(), "taken away: a transition of its width may start in the same change");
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

    #[test]
    fn a_css_animation_and_a_transition_paused_and_seeked_by_script() {
        let clock = |start: Option<f64>, hold: Option<f64>, rate: f64| ScriptClock { start, hold, rate };
        // A CSS animation, as `document.getAnimations()` gives it: paused by a script (its play-state no longer moves
        // it), sought and played at another rate, cancelled (its own width back, not started again while listed).
        let mut page = page(Some(NodeMotion { transitions: None, animations: Some(vec![widening()]), animated_opacity: None }));
        let mut a = Animations::default();
        a.start(0.0, &page);
        a.advance(0.0, &mut page);
        let listed = a.list(&page);
        assert_eq!(listed.len(), 1);
        assert_eq!((listed[0].uid.as_str(), listed[0].name.as_str(), listed[0].index), ("a1", "w", 0));
        assert_eq!((listed[0].start, listed[0].hold, listed[0].scripted), (Some(0.0), None, false));
        assert!(a.control_css(1, clock(None, Some(250.0), 1.0), 300.0));
        a.advance(800.0, &mut page);
        assert_eq!(px(&page), 150.0, "held at 250 ms");
        assert!(!a.active());
        a.restyle(900.0, 0, Some(&[widening()]));
        a.advance(1000.0, &mut page);
        assert_eq!(px(&page), 150.0, "its play-state (running) does not move it once a script holds it");
        assert_eq!((a.list(&page)[0].start, a.list(&page)[0].hold, a.list(&page)[0].scripted), (None, Some(250.0), true));
        // At 750 ms on the clock's 1000, twice its rate.
        assert!(a.control_css(1, clock(Some(625.0), None, 2.0), 1000.0));
        a.advance(1050.0, &mut page);
        assert_eq!(px(&page), 270.0);
        assert!(a.cancel_css(1, 1050.0));
        a.advance(1100.0, &mut page);
        assert_eq!(px(&page), 100.0, "cancelled: the box's own width");
        assert!(a.list(&page).is_empty());
        a.restyle(1200.0, 0, Some(&[widening()]));
        a.advance(1300.0, &mut page);
        assert_eq!(px(&page), 100.0, "cancelled while its element lists it: not started again");
        assert_eq!(kinds(a.events.take()), vec![("animationstart", "w".into(), 0.0), ("animationcancel", "w".into(), 0.85)]);

        // A transition, as a `CSSTransition`: paused, sought, cancelled (its end value, what the box computes; no
        // transitionend).
        let spec = TransitionSpec { property: "width".into(), duration: 400.0, delay: 0.0, easing: Easing::linear() };
        let mut page = super::tests::page(None);
        let current = Values::of(&page.nodes[0].style, 0);
        let mut target = current;
        target.lengths[0] = UiLength::Points(300.0);
        let mut t = Transitions::default();
        let shown = t.intercept(0.0, 0, Some(std::slice::from_ref(&spec)), &current, &target, (None, None));
        write(&mut page.nodes[0].style, &shown);
        let listed = t.list();
        assert_eq!(listed.len(), 1);
        assert_eq!((listed[0].uid.as_str(), listed[0].name.as_str(), listed[0].fill, listed[0].start), ("t1", "width", "backwards", Some(0.0)));
        assert!(t.control(1, clock(None, Some(100.0), 1.0), 50.0));
        t.advance(300.0, &mut page);
        assert_eq!(px(&page), 150.0, "held at 100 ms");
        assert!(!t.active());
        assert!(t.control(1, clock(Some(700.0), None, 1.0), 1000.0));
        t.advance(1000.0, &mut page);
        assert_eq!(px(&page), 250.0, "at 300 ms");
        assert!(t.cancel(1, 1000.0));
        t.advance(1016.0, &mut page);
        assert_eq!(px(&page), 300.0);
        assert!(t.list().is_empty() && !t.active());
        assert_eq!(
            kinds(t.events.take()),
            vec![("transitionrun", "width".into(), 0.0), ("transitionstart", "width".into(), 0.0), ("transitioncancel", "width".into(), 0.3)]
        );
    }

    /// A frame as the view runs it: the animations, then the transitions (what the animations drive masked), and the
    /// animations written again over a transition that ended under them.
    fn frame(now: f64, a: &mut Animations, t: &mut Transitions, page: &mut Page) {
        a.advance(now, page);
        t.masked.clone_from(&a.driven);
        t.advance(now, page);
        if std::mem::take(&mut t.ended_under_animation) {
            a.rewrite();
            a.advance(now, page);
        }
    }

    fn px(page: &Page) -> f64 {
        width(page).value
    }

    /// A script's effect on the box's width, from `from` to `to` px over `duration` ms (the effect `Element.animate`
    /// compiles to, `CompiledPage::script_effect`).
    fn script_widening(from: f64, to: f64, duration: f64, fill: Fill) -> ScriptEffect {
        let mut a = Animation { name: String::new(), duration, fill, ..widening() };
        a.frames[0].lengths.as_mut().unwrap()[0] = UiLength::Points(from);
        a.frames[1].lengths.as_mut().unwrap()[0] = UiLength::Points(to);
        ScriptEffect { parts: vec![a], ..ScriptEffect::default() }
    }

    fn playing_from(start: f64, rate: f64) -> ScriptClock {
        ScriptClock { start: Some(start), hold: None, rate }
    }

    fn set(a: &mut Animations, uid: &str, effect: ScriptEffect, clock: ScriptClock) {
        a.set_script(uid, 1, Some(0), Vec::new(), ScriptTiming::default(), Some(effect), clock);
    }

    #[test]
    fn an_animation_hides_a_running_transition_of_its_property_and_a_script_one_goes_over_a_css_one() {
        // A width transition from 100 to 2100 px over 2 s (1 px a ms), a CSS animation of it (100 to 300 over 3 s), and a
        // script's (1000 to 2000 over 1 s): three writers of one field.
        let spec = TransitionSpec { property: "width".into(), duration: 2000.0, delay: 0.0, easing: Easing::linear() };
        let mut page = page(None);
        let current = Values::of(&page.nodes[0].style, 0);
        let mut target = current;
        target.lengths[0] = UiLength::Points(2100.0);
        let mut t = Transitions::default();
        let shown = t.intercept(0.0, 0, Some(std::slice::from_ref(&spec)), &current, &target, (None, None));
        write(&mut page.nodes[0].style, &shown);
        let mut a = Animations::default();
        a.restyle(0.0, 0, Some(&[Animation { duration: 3000.0, ..widening() }]));
        set(&mut a, "s1", script_widening(1000.0, 2000.0, 1000.0, Fill::None), playing_from(0.0, 1.0));
        frame(250.0, &mut a, &mut t, &mut page);
        assert_eq!(px(&page), 1250.0, "the script's animation over the CSS one, over the transition");
        a.cancel_script("s1");
        frame(600.0, &mut a, &mut t, &mut page);
        assert!((px(&page) - 140.0).abs() < 1e-9, "the CSS animation's: {}", px(&page));
        // The transition runs on under it: its events at its own time, its end the box's own width under the animation.
        frame(2000.0, &mut a, &mut t, &mut page);
        assert!((px(&page) - (100.0 + 200.0 * 2.0 / 3.0)).abs() < 1e-9, "{}", px(&page));
        let ended: Vec<_> = t.events.take().into_iter().map(|e| e.kind).collect();
        assert_eq!(ended, vec!["transitionrun", "transitionstart", "transitionend"]);
        a.restyle(2500.0, 0, None);
        frame(2500.0, &mut a, &mut t, &mut page);
        assert_eq!(px(&page), 2100.0, "the animation taken away: the width the transition ended at");
    }

    #[test]
    fn no_transition_starts_on_a_property_an_animation_drives() {
        let spec = TransitionSpec { property: "width".into(), duration: 400.0, delay: 0.0, easing: Easing::linear() };
        let mut page = page(None);
        let mut a = Animations::default();
        let mut t = Transitions::default();
        a.restyle(0.0, 0, Some(&[widening()]));
        frame(100.0, &mut a, &mut t, &mut page);
        let current = Values::of(&page.nodes[0].style, 0);
        let mut target = current;
        target.lengths[0] = UiLength::Points(600.0);
        let shown = t.intercept(100.0, 0, Some(std::slice::from_ref(&spec)), &current, &target, (None, None));
        assert!(!t.moves(0), "no transition of a width an animation gives");
        assert_eq!(shown.lengths[0], UiLength::Points(600.0), "the new width at once, under the animation");
        // Once no animation gives it, a change of it transitions again.
        a.restyle(200.0, 0, None);
        frame(200.0, &mut a, &mut t, &mut page);
        let current = Values::of(&page.nodes[0].style, 0);
        let mut target = current;
        target.lengths[0] = UiLength::Points(900.0);
        t.intercept(200.0, 0, Some(std::slice::from_ref(&spec)), &current, &target, (None, None));
        assert!(t.moves(0));
    }

    #[test]
    fn a_held_script_animation_stays_still_and_a_negative_rate_runs_back() {
        let mut page = page(None);
        let mut a = Animations::default();
        set(&mut a, "s1", script_widening(100.0, 300.0, 1000.0, Fill::None), playing_from(0.0, 1.0));
        a.advance(500.0, &mut page);
        assert_eq!(px(&page), 200.0);
        // Paused at 250 ms: still, and nothing to draw again once written.
        a.script_clock("s1", ScriptClock { start: None, hold: Some(250.0), rate: 1.0 });
        a.advance(600.0, &mut page);
        assert_eq!(px(&page), 150.0);
        assert!(!a.active());
        a.advance(900.0, &mut page);
        assert_eq!(px(&page), 150.0);
        // Reversed from 1000 ms at 1000 (its start time then 2000: its current time is (now - 2000) x -1).
        a.script_clock("s1", playing_from(2000.0, -1.0));
        assert!(a.active());
        a.advance(1250.0, &mut page);
        assert_eq!(px(&page), 250.0);
        a.advance(1750.0, &mut page);
        assert_eq!(px(&page), 150.0);
        // Back at its start, played backwards: in its before phase, no fill: the box's own width.
        a.advance(2000.0, &mut page);
        assert_eq!(px(&page), 100.0);
        // Twice as fast.
        a.script_clock("s1", playing_from(2000.0, 2.0));
        a.advance(2100.0, &mut page);
        assert_eq!(px(&page), 140.0);
    }

    #[test]
    fn a_cancelled_filling_script_animation_gives_the_own_value_back() {
        let mut page = page(None);
        let mut a = Animations::default();
        set(&mut a, "s1", script_widening(100.0, 300.0, 1000.0, Fill::Forwards), playing_from(0.0, 1.0));
        a.advance(500.0, &mut page);
        a.advance(1200.0, &mut page);
        assert_eq!(px(&page), 300.0, "filling forwards");
        // Finished: its scripts hold it at its end.
        a.script_clock("s1", ScriptClock { start: Some(0.0), hold: Some(1000.0), rate: 1.0 });
        a.advance(1300.0, &mut page);
        assert_eq!(px(&page), 300.0);
        a.cancel_script("s1");
        assert!(a.active());
        a.advance(1400.0, &mut page);
        assert_eq!(px(&page), 100.0, "the box's own width again");
        // Set again, then replaced by keyframes of another width: the first's values go before the second's are written.
        set(&mut a, "s2", script_widening(500.0, 500.0, 1000.0, Fill::Forwards), playing_from(1400.0, 1.0));
        a.advance(1500.0, &mut page);
        assert_eq!(px(&page), 500.0);
        set(&mut a, "s2", ScriptEffect::default(), playing_from(1400.0, 1.0));
        a.advance(1600.0, &mut page);
        assert_eq!(px(&page), 100.0, "its new keyframes give no width");
    }
}
