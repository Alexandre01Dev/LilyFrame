//! What moves over time (the C# `LilyTransitions.cs` and `LilyAnimations.cs`, their compiled part): an element's
//! transitions (CSS Transitions 1) from its `transition-*` lists, timing functions (CSS Easing 1), and its animations
//! (CSS Animations 1) with their keyframes as the element's values. The runners that play them are the host's
//! (`lilyframe_host::motion`).

use crate::number::parse_double;
use crate::ui::{UiLength, UiLengthUnit, UiStyle, UiTransform};

fn number(s: &str) -> Option<f64> {
    parse_double(s.trim()).filter(|v| v.is_finite())
}

/// The items of a list at the top level (parentheses kept whole), trimmed, the empty ones left out; `' '` splits at any
/// white space.
pub fn top_level(value: &str, separator: char) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut depth, mut start) = (0i32, 0usize);
    let chars: Vec<(usize, char)> = value.char_indices().collect();
    for k in 0..=chars.len() {
        let (i, ch) = if k < chars.len() { chars[k] } else { (value.len(), separator) };
        if ch == '(' {
            depth += 1;
        } else if ch == ')' {
            depth -= 1;
        } else if depth == 0 && (ch == separator || (separator == ' ' && ch.is_whitespace())) {
            let part = value[start..i].trim();
            if !part.is_empty() {
                out.push(part);
            }
            start = i + ch.len_utf8();
        }
    }
    out
}

/// What a border's colour that is the text's moves by, and a background's, among an element's transitions: no property's name
/// (a page cannot write one with a space).
pub const BORDER_OF_TEXT: &str = "border-color of color";
pub const FILL_OF_TEXT: &str = "background-color of color";
/// What the colour of a text moves by where its element inherits it: the transition that moves its parent's. It is the parent's
/// to be told to scripts.
pub const TEXT_OF_PARENT: &str = "color of parent";
const JUST_NOW: &str = " just now";

/// One transition of an element (CSS Transitions 1 §2): a property, its duration and delay in milliseconds, its timing
/// function.
#[derive(Clone, Debug, PartialEq)]
pub struct TransitionSpec {
    pub property: String,
    pub duration: f64,
    pub delay: f64,
    pub easing: Easing,
}

impl TransitionSpec {
    /// An element's transitions from its computed `transition-property`, `-duration`, `-timing-function` and `-delay`
    /// lists (None for their initial values): one per property, the other lists repeated to its length (§2); none when
    /// the property is `none` or nothing lasts. None when none would run.
    pub fn of(properties: Option<&[String]>, durations: Option<&[String]>, easings: Option<&[String]>, delays: Option<&[String]>) -> Option<Vec<TransitionSpec>> {
        let all = ["all".to_string()];
        let zero = ["0s".to_string()];
        let ease = ["ease".to_string()];
        let properties = properties.unwrap_or(&all);
        let durations = durations.unwrap_or(&zero);
        let easings = easings.unwrap_or(&ease);
        let delays = delays.unwrap_or(&zero);
        if properties.is_empty() || (properties.len() == 1 && properties[0] == "none") {
            return None;
        }
        let mut specs: Option<Vec<TransitionSpec>> = None;
        for (i, property) in properties.iter().enumerate() {
            let duration = time(&durations[i % durations.len()]).unwrap_or(0.0).max(0.0);
            let delay = time(&delays[i % delays.len()]).unwrap_or(0.0);
            // A transition whose combined duration (its duration, at least 0, and its delay) is not over 0 changes
            // nothing: its value is applied at once (§3). One of no duration after a delay runs: its value comes at the
            // delay's end (`visibility 0s .3s`, which keeps a menu shown while it fades).
            if duration + delay <= 0.0 || property == "none" {
                continue;
            }
            let easing = Easing::parse(&easings[i % easings.len()]).unwrap_or_else(Easing::ease);
            // (By an old name, it is of the property itself.)
            let property = crate::old_names::standard(property).map_or_else(|| property.clone(), str::to_string);
            specs.get_or_insert_with(Vec::new).push(TransitionSpec { property, duration, delay, easing });
        }
        specs
    }

    /// The `transition` shorthand's single transitions as the four longhand lists (§2.5); None when it is not valid.
    #[allow(clippy::type_complexity)]
    pub fn shorthand(value: &str) -> Option<(Vec<String>, Vec<String>, Vec<String>, Vec<String>)> {
        let (mut properties, mut durations, mut easings, mut delays) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for single in top_level(value, ',') {
            let (property, duration, easing, delay) = single_transition(single)?;
            properties.push(property.unwrap_or("all").to_string());
            durations.push(duration.unwrap_or("0s").to_string());
            easings.push(easing.unwrap_or("ease").to_string());
            delays.push(delay.unwrap_or("0s").to_string());
        }
        // none is valid only as the one transition (§2.1).
        if properties.len() > 1 && properties.iter().any(|p| p == "none") {
            return None;
        }
        (!properties.is_empty()).then_some((properties, durations, easings, delays))
    }

    /// `specs`, with what a colour that is the text's own (`currentcolor`) moves by: no transition of its property starts
    /// (Chromium 152: `currentcolor` stays one, and only `color` has events), it goes with the text's, or at once when that
    /// has none. `follows`: BORDER_OF_TEXT, FILL_OF_TEXT.
    pub fn following(specs: &mut Vec<TransitionSpec>, follows: &'static str) {
        let of_text = specs.iter().rev().find(|s| s.covers("color") || s.property == TEXT_OF_PARENT);
        let (duration, delay, easing) = of_text.map_or_else(|| (0.0, 0.0, Easing::linear()), |s| (s.duration, s.delay, s.easing.clone()));
        specs.push(TransitionSpec { property: follows.to_string(), duration, delay, easing });
    }

    /// `specs`, with a colour that is the text's own and does not show: it changes at once.
    pub fn at_once(specs: &mut Vec<TransitionSpec>, follows: &'static str) {
        specs.push(TransitionSpec { property: follows.to_string(), duration: 0.0, delay: 0.0, easing: Easing::linear() });
    }

    /// The after-change style's transitions `fresh`, where a colour became the text's own only now: from a colour of its
    /// own to `currentcolor`, a transition of its property does start, once.
    pub fn just_following(old: Option<&[TransitionSpec]>, fresh: &mut [TransitionSpec]) {
        let Some(old) = old else { return };
        for spec in fresh.iter_mut().filter(|s| [BORDER_OF_TEXT, FILL_OF_TEXT].contains(&&*s.property)) {
            if !old.iter().any(|o| o.property.strip_suffix(JUST_NOW).unwrap_or(&o.property) == spec.property) {
                spec.property.push_str(JUST_NOW);
            }
        }
    }

    /// Whether it moves an inherited colour, or what is drawn in the text's, and nothing the element's own rules name.
    pub fn is_of_a_colour_inherited(&self) -> bool {
        [TEXT_OF_PARENT, BORDER_OF_TEXT, FILL_OF_TEXT].contains(&&*self.property)
    }

    /// Whether this transition is for a CSS property (by its name, or `all`).
    pub fn covers(&self, property: &str) -> bool {
        self.property == "all" || self.property == property
    }
}

/// One `<single-transition>` (§2.5): its property, duration, easing and delay, each None when left out; None when it is
/// not valid.
#[allow(clippy::type_complexity)]
fn single_transition(single: &str) -> Option<(Option<&str>, Option<&str>, Option<&str>, Option<&str>)> {
    let (mut property, mut duration, mut easing, mut delay): (Option<&str>, Option<&str>, Option<&str>, Option<&str>) =
        (None, None, None, None);
    let mut behavior = false;
    for token in top_level(single, ' ') {
        if let Some(seconds) = time(token) {
            if duration.is_none() && seconds >= 0.0 {
                duration = Some(token);
            } else if delay.is_none() {
                delay = Some(token);
            } else {
                return None;
            }
        } else if Easing::parse(token).is_some() && easing.is_none() {
            easing = Some(token);
        } else if !behavior && matches!(token, "normal" | "allow-discrete") {
            behavior = true;
        } else if property.is_none() && is_ident(token) {
            property = Some(token);
        } else {
            return None;
        }
    }
    Some((property, duration, easing, delay))
}

/// A comma-separated longhand list (its items trimmed), parentheses kept whole.
pub fn list(value: &str) -> Vec<String> {
    top_level(value, ',').into_iter().map(str::to_string).collect()
}

fn is_ident(token: &str) -> bool {
    token.chars().next().is_some_and(|c| c.is_alphabetic() || c == '-' || c == '_')
}

/// A CSS time in milliseconds (`s` or `ms`); None when it is not one: a time has a unit, 0 too (CSS Values 4 §7.2; in
/// `animation: a 1s both 0` the 0 is how many times it runs).
pub fn time(value: &str) -> Option<f64> {
    let value = value.trim().to_lowercase();
    match value.strip_suffix("ms") {
        Some(ms) => number(ms),
        None => value.strip_suffix('s').and_then(number).map(|seconds| seconds * 1000.0),
    }
}

/// steps()'s jump positions (CSS Easing 1 §3.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepPosition {
    JumpStart = 0,
    JumpEnd = 1,
    JumpNone = 2,
    JumpBoth = 3,
}

/// A timing function (CSS Easing 1): input progress (0 to 1) to output progress.
#[derive(Clone, Debug, PartialEq)]
pub enum Easing {
    /// `linear(…)` through its points (`linear` with none).
    Linear(Vec<(f64, f64)>),
    CubicBezier(f64, f64, f64, f64),
    Steps(i32, StepPosition),
}

impl Easing {
    pub fn linear() -> Easing {
        Easing::Linear(Vec::new())
    }
    pub fn ease() -> Easing {
        Easing::CubicBezier(0.25, 0.1, 0.25, 1.0)
    }

    /// A timing function from its CSS text; None when it is not one.
    pub fn parse(value: &str) -> Option<Easing> {
        let value = value.trim().to_lowercase();
        match value.as_str() {
            "linear" => return Some(Easing::linear()),
            "ease" => return Some(Easing::ease()),
            "ease-in" => return Some(Easing::CubicBezier(0.42, 0.0, 1.0, 1.0)),
            "ease-out" => return Some(Easing::CubicBezier(0.0, 0.0, 0.58, 1.0)),
            "ease-in-out" => return Some(Easing::CubicBezier(0.42, 0.0, 0.58, 1.0)),
            "step-start" => return Some(Easing::Steps(1, StepPosition::JumpStart)),
            "step-end" => return Some(Easing::Steps(1, StepPosition::JumpEnd)),
            _ => {}
        }
        let open = value.find('(')?;
        if !value.ends_with(')') {
            return None;
        }
        let name = value[..open].trim();
        let args = top_level(&value[open + 1..value.len() - 1], ',');
        match name {
            "cubic-bezier" if args.len() == 4 => {
                let v = args.iter().map(|a| number(a)).collect::<Option<Vec<f64>>>()?;
                // The x coordinates stay in [0, 1] (§2.2).
                if !(0.0..=1.0).contains(&v[0]) || !(0.0..=1.0).contains(&v[2]) {
                    return None;
                }
                Some(Easing::CubicBezier(v[0], v[1], v[2], v[3]))
            }
            "steps" if (args.len() == 1 || args.len() == 2) && !args[0].is_empty() && args[0].bytes().all(|b| b.is_ascii_digit()) => {
                steps_from(&args)
            }
            "linear" if args.len() >= 2 => linear_from(&args),
            _ => None,
        }
    }

    pub fn at(&self, input: f64) -> f64 {
        self.at_flagged(input, false)
    }

    /// The output at `input` with the before flag (CSS Easing 1 §3.1.1, Web Animations 1 §4.10.1: set when an effect is
    /// in its before phase going forwards, or in its after phase going backwards): a step function then does not jump at
    /// a step's edge. Outside 0 to 1 (an effect's easing that overshoots, given to a keyframe's), a cubic Bézier goes on
    /// along its end tangents as Chromium's `gfx::CubicBezier::Solve` does, `linear(…)` along its first or last segment.
    pub fn at_flagged(&self, input: f64, before: bool) -> f64 {
        match self {
            Easing::CubicBezier(x1, y1, x2, y2) => cubic_bezier_at(*x1, *y1, *x2, *y2, input),
            Easing::Steps(count, position) => steps_at(*count, *position, input, before),
            Easing::Linear(points) => linear_at(points, input),
        }
    }
}

/// `steps(n, position)`'s arguments (§2.3, the count a whole number); None when they are not valid.
fn steps_from(args: &[&str]) -> Option<Easing> {
    let n: i32 = args[0].parse().ok()?;
    let position = if args.len() == 1 {
        StepPosition::JumpEnd
    } else {
        match args[1] {
            "jump-start" | "start" => StepPosition::JumpStart,
            "jump-end" | "end" => StepPosition::JumpEnd,
            "jump-none" => StepPosition::JumpNone,
            "jump-both" => StepPosition::JumpBoth,
            _ => return None,
        }
    };
    if n < 1 || (position == StepPosition::JumpNone && n < 2) {
        return None;
    }
    Some(Easing::Steps(n, position))
}

/// A cubic Bézier's output at `input`; outside 0 to 1, along its end tangents (Chromium's `gfx::CubicBezier::Solve`).
fn cubic_bezier_at(x1: f64, y1: f64, x2: f64, y2: f64, input: f64) -> f64 {
    if input <= 0.0 {
        let gradient = if x1 > 0.0 {
            y1 / x1
        } else if y1 == 0.0 && x2 > 0.0 {
            y2 / x2
        } else if y1 == 0.0 && y2 == 0.0 {
            1.0
        } else {
            0.0
        };
        return gradient * input;
    }
    if input >= 1.0 {
        let gradient = if x2 < 1.0 {
            (y2 - 1.0) / (x2 - 1.0)
        } else if y2 == 1.0 && x1 < 1.0 {
            (y1 - 1.0) / (x1 - 1.0)
        } else if y2 == 1.0 && y1 == 1.0 {
            1.0
        } else {
            0.0
        };
        return 1.0 + gradient * (input - 1.0);
    }
    let t = solve_x(x1, x2, input);
    sample(y1, y2, t)
}

/// A step function's output at `input` (CSS Easing 1 §2.3), with the before flag.
fn steps_at(count: i32, position: StepPosition, input: f64, before: bool) -> f64 {
    let mut current = (input * count as f64).floor();
    if matches!(position, StepPosition::JumpStart | StepPosition::JumpBoth) {
        current += 1.0;
    }
    if before && (input * count as f64).rem_euclid(1.0) == 0.0 {
        current -= 1.0;
    }
    let jumps = match position {
        StepPosition::JumpBoth => count + 1,
        StepPosition::JumpNone => count - 1,
        _ => count,
    } as f64;
    if input >= 0.0 && current < 0.0 {
        current = 0.0;
    }
    if input <= 1.0 && current > jumps {
        current = jumps;
    }
    current / jumps
}

/// `linear(…)`'s output at `input`: between the points around it; before its first point or after its last, along the
/// segment there (CSS Easing 2 §2.1.2).
fn linear_at(points: &[(f64, f64)], input: f64) -> f64 {
    if points.len() < 2 {
        return input;
    }
    let along = |a: (f64, f64), b: (f64, f64)| if a.0 == b.0 { b.1 } else { a.1 + (b.1 - a.1) * (input - a.0) / (b.0 - a.0) };
    let n = points.len();
    if input < points[0].0 && input < 0.0 {
        return along(points[0], points[1]);
    }
    if input > points[n - 1].0 && input > 1.0 {
        return along(points[n - 2], points[n - 1]);
    }
    if input <= points[0].0 {
        return points[0].1;
    }
    for i in 1..points.len() {
        let (x1, y1) = points[i];
        if input <= x1 {
            let (x0, y0) = points[i - 1];
            return if x1 == x0 { y1 } else { y0 + (y1 - y0) * (input - x0) / (x1 - x0) };
        }
    }
    points[points.len() - 1].1
}

fn sample(p1: f64, p2: f64, t: f64) -> f64 {
    ((((1.0 - 3.0 * p2 + 3.0 * p1) * t) + (3.0 * p2 - 6.0 * p1)) * t + 3.0 * p1) * t
}

fn slope(p1: f64, p2: f64, t: f64) -> f64 {
    (3.0 * (1.0 - 3.0 * p2 + 3.0 * p1) * t + 2.0 * (3.0 * p2 - 6.0 * p1)) * t + 3.0 * p1
}

/// t for x, as WebKit's UnitBezier solves it.
fn solve_x(x1: f64, x2: f64, x: f64) -> f64 {
    const EPSILON: f64 = 1e-7;
    let mut t = x;
    for _ in 0..8 {
        let error = sample(x1, x2, t) - x;
        if error.abs() < EPSILON {
            return t;
        }
        let d = slope(x1, x2, t);
        if d.abs() < 1e-6 {
            break;
        }
        t -= error / d;
    }
    let (mut lo, mut hi) = (0.0f64, 1.0f64);
    t = x;
    while lo < hi {
        let value = sample(x1, x2, t);
        if (value - x).abs() < EPSILON {
            return t;
        }
        if x > value {
            lo = t;
        } else {
            hi = t;
        }
        t = (lo + hi) / 2.0;
        if hi - lo < EPSILON {
            break;
        }
    }
    t
}

/// `linear(…)`'s points, the missing inputs filled in (§2.1.1).
fn linear_from(args: &[&str]) -> Option<Easing> {
    let mut stops: Vec<(f64, Vec<f64>)> = Vec::new();
    for arg in args {
        let parts: Vec<&str> = arg.split_whitespace().collect();
        if parts.is_empty() || parts.len() > 3 {
            return None;
        }
        let output = number(parts[0])?;
        let mut inputs = Vec::new();
        for p in &parts[1..] {
            inputs.push(number(p.strip_suffix('%')?)? / 100.0);
        }
        stops.push((output, inputs));
    }
    let mut points: Vec<(Option<f64>, f64)> = Vec::new();
    for (output, inputs) in stops {
        if inputs.is_empty() {
            points.push((None, output));
        }
        for input in inputs {
            points.push((Some(input), output));
        }
    }
    if points[0].0.is_none() {
        points[0].0 = Some(0.0);
    }
    let last = points.len() - 1;
    if points[last].0.is_none() {
        points[last].0 = Some(1.0);
    }
    let mut largest = f64::NEG_INFINITY;
    for p in points.iter_mut() {
        if let Some(x) = p.0 {
            largest = largest.max(x);
            p.0 = Some(largest);
        }
    }
    spread_missing_inputs(&mut points)?;
    Some(Easing::Linear(points.into_iter().map(|(x, y)| (x.unwrap_or(0.0), y)).collect()))
}

/// Each run of points without an input given inputs evenly spaced between the inputs around it (§2.1.1); the first
/// and the last have theirs.
fn spread_missing_inputs(points: &mut [(Option<f64>, f64)]) -> Option<()> {
    let mut i = 0;
    while i < points.len() {
        if points[i].0.is_some() {
            i += 1;
            continue;
        }
        let mut end = i;
        while points[end].0.is_none() {
            end += 1;
        }
        let (from, to) = (points[i - 1].0?, points[end].0?);
        for k in i..end {
            points[k].0 = Some(from + (to - from) * (k - i + 1) as f64 / (end - i + 1) as f64);
        }
        i = end + 1;
    }
    Some(())
}

/// animation-direction (§3.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    Normal = 0,
    Reverse = 1,
    Alternate = 2,
    AlternateReverse = 3,
}

/// animation-fill-mode (§3.8).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fill {
    None = 0,
    Forwards = 1,
    Backwards = 2,
    Both = 3,
}

/// What an animation's keyframes give values to (bits).
pub mod field {
    pub const NONE: u32 = 0;
    pub const RGBA: u32 = 1;
    pub const BORDER_RGBA: u32 = 2;
    pub const TEXT_RGBA: u32 = 4;
    pub const TRANSFORM: u32 = 8;
    pub const OPACITY: u32 = 16;
    pub const LENGTH: u32 = 32;
    /// Its text's size, letter spacing and line height (the keyframe's font), and its box's own font with them.
    pub const TEXT: u32 = 64;
    /// Its visibility (`Keyframe::visibility`; record ANIMATION_VISIBILITY): an element's drawn visibility, held by
    /// its compilation while the animation gives it (`CompiledPage::animate_visibility`).
    pub const VISIBILITY: u32 = 128;
    /// Its box-shadow (`Keyframe::shadows`; record ANIMATION_SHADOWS), which the host paints.
    pub const SHADOW: u32 = 256;
}

/// The kinds of a transition that are not lengths, numbered as the C# `LilyTransitionRunner.Kind` numbers them since
/// lf-lily-desktop-host f561e1ac: the colours (0 to 2) and the transformation (3), then a box's group opacity and a text
/// leaf's font size, letter spacing and line height; the lengths follow (`length::WIDTH` = 8).
pub mod kind {
    pub const RGBA: u8 = 0;
    pub const BORDER_RGBA: u8 = 1;
    pub const TEXT_RGBA: u8 = 2;
    pub const TRANSFORM: u8 = 3;
    pub const OPACITY: u8 = 4;
    pub const FONT_SIZE: u8 = 5;
    pub const LETTER_SPACING: u8 = 6;
    pub const LINE_HEIGHT: u8 = 7;
}

/// The lengths transitions and animations move (the C# `LilyLengths`), numbered as the C# `LilyTransitionRunner.Kind`
/// numbers them (since f561e1ac, after the font kinds): sizes, padding, margins and insets side by side, gaps, border
/// widths, corner radii.
pub mod length {
    pub const WIDTH: u8 = 8;
    pub const HEIGHT: u8 = 9;
    pub const MIN_WIDTH: u8 = 10;
    pub const MIN_HEIGHT: u8 = 11;
    pub const MAX_WIDTH: u8 = 12;
    pub const MAX_HEIGHT: u8 = 13;
    pub const PADDING_TOP: u8 = 14;
    pub const PADDING_RIGHT: u8 = 15;
    pub const PADDING_BOTTOM: u8 = 16;
    pub const PADDING_LEFT: u8 = 17;
    pub const MARGIN_TOP: u8 = 18;
    pub const MARGIN_RIGHT: u8 = 19;
    pub const MARGIN_BOTTOM: u8 = 20;
    pub const MARGIN_LEFT: u8 = 21;
    pub const TOP: u8 = 22;
    pub const RIGHT: u8 = 23;
    pub const BOTTOM: u8 = 24;
    pub const LEFT: u8 = 25;
    pub const ROW_GAP: u8 = 26;
    pub const COLUMN_GAP: u8 = 27;
    pub const BORDER_TOP_WIDTH: u8 = 28;
    pub const BORDER_RIGHT_WIDTH: u8 = 29;
    pub const BORDER_BOTTOM_WIDTH: u8 = 30;
    pub const BORDER_LEFT_WIDTH: u8 = 31;
    pub const RADIUS_TOP_LEFT: u8 = 32;
    pub const RADIUS_TOP_RIGHT: u8 = 33;
    pub const RADIUS_BOTTOM_RIGHT: u8 = 34;
    pub const RADIUS_BOTTOM_LEFT: u8 = 35;
    /// How many: a keyframe keeps one of each, the kind `WIDTH + i` at `i`.
    pub const COUNT: usize = 28;
}

/// The length kinds a CSS property sets (its longhands for a shorthand); none for any other property.
pub fn lengths_of(property: &str) -> &'static [u8] {
    use length::*;
    match property {
        "width" => &[WIDTH],
        "height" => &[HEIGHT],
        "min-width" => &[MIN_WIDTH],
        "min-height" => &[MIN_HEIGHT],
        "max-width" => &[MAX_WIDTH],
        "max-height" => &[MAX_HEIGHT],
        "padding" => &[PADDING_TOP, PADDING_RIGHT, PADDING_BOTTOM, PADDING_LEFT],
        "padding-top" => &[PADDING_TOP],
        "padding-right" => &[PADDING_RIGHT],
        "padding-bottom" => &[PADDING_BOTTOM],
        "padding-left" => &[PADDING_LEFT],
        "margin" => &[MARGIN_TOP, MARGIN_RIGHT, MARGIN_BOTTOM, MARGIN_LEFT],
        "margin-top" => &[MARGIN_TOP],
        "margin-right" => &[MARGIN_RIGHT],
        "margin-bottom" => &[MARGIN_BOTTOM],
        "margin-left" => &[MARGIN_LEFT],
        "inset" => &[TOP, RIGHT, BOTTOM, LEFT],
        "top" => &[TOP],
        "right" => &[RIGHT],
        "bottom" => &[BOTTOM],
        "left" => &[LEFT],
        "gap" | "grid-gap" => &[ROW_GAP, COLUMN_GAP],
        "row-gap" | "grid-row-gap" => &[ROW_GAP],
        "column-gap" | "grid-column-gap" => &[COLUMN_GAP],
        "border-width" | "border" => &[BORDER_TOP_WIDTH, BORDER_RIGHT_WIDTH, BORDER_BOTTOM_WIDTH, BORDER_LEFT_WIDTH],
        "border-top-width" | "border-top" => &[BORDER_TOP_WIDTH],
        "border-right-width" | "border-right" => &[BORDER_RIGHT_WIDTH],
        "border-bottom-width" | "border-bottom" => &[BORDER_BOTTOM_WIDTH],
        "border-left-width" | "border-left" => &[BORDER_LEFT_WIDTH],
        "border-radius" => &[RADIUS_TOP_LEFT, RADIUS_TOP_RIGHT, RADIUS_BOTTOM_RIGHT, RADIUS_BOTTOM_LEFT],
        "border-top-left-radius" => &[RADIUS_TOP_LEFT],
        "border-top-right-radius" => &[RADIUS_TOP_RIGHT],
        "border-bottom-right-radius" => &[RADIUS_BOTTOM_RIGHT],
        "border-bottom-left-radius" => &[RADIUS_BOTTOM_LEFT],
        _ => &[],
    }
}

/// The CSS longhand a length kind is, as Chromium names it in a transition's events.
pub fn length_property(kind: u8) -> &'static str {
    const NAMES: [&str; length::COUNT] = [
        "width", "height", "min-width", "min-height", "max-width", "max-height", "padding-top", "padding-right", "padding-bottom",
        "padding-left", "margin-top", "margin-right", "margin-bottom", "margin-left", "top", "right", "bottom", "left", "row-gap",
        "column-gap", "border-top-width", "border-right-width", "border-bottom-width", "border-left-width", "border-top-left-radius",
        "border-top-right-radius", "border-bottom-right-radius", "border-bottom-left-radius",
    ];
    NAMES.get(kind.wrapping_sub(length::WIDTH) as usize).copied().unwrap_or("border-bottom-left-radius")
}

/// The style's length of a kind (border widths and radii in pixels).
pub fn length_get(s: &UiStyle, kind: u8) -> UiLength {
    use length::*;
    match kind {
        WIDTH => s.width,
        HEIGHT => s.height,
        MIN_WIDTH => s.min_width,
        MIN_HEIGHT => s.min_height,
        MAX_WIDTH => s.max_width,
        MAX_HEIGHT => s.max_height,
        PADDING_TOP => s.padding.top,
        PADDING_RIGHT => s.padding.right,
        PADDING_BOTTOM => s.padding.bottom,
        PADDING_LEFT => s.padding.left,
        MARGIN_TOP => s.margin.top,
        MARGIN_RIGHT => s.margin.right,
        MARGIN_BOTTOM => s.margin.bottom,
        MARGIN_LEFT => s.margin.left,
        TOP => s.inset.top,
        RIGHT => s.inset.right,
        BOTTOM => s.inset.bottom,
        LEFT => s.inset.left,
        ROW_GAP => s.row_gap,
        COLUMN_GAP => s.column_gap,
        BORDER_TOP_WIDTH => UiLength::Points(s.border.top),
        BORDER_RIGHT_WIDTH => UiLength::Points(s.border.right),
        BORDER_BOTTOM_WIDTH => UiLength::Points(s.border.bottom),
        BORDER_LEFT_WIDTH => UiLength::Points(s.border.left),
        RADIUS_TOP_LEFT => UiLength::Points(s.radii.top_left),
        RADIUS_TOP_RIGHT => UiLength::Points(s.radii.top_right),
        RADIUS_BOTTOM_RIGHT => UiLength::Points(s.radii.bottom_right),
        _ => UiLength::Points(s.radii.bottom_left),
    }
}

/// The style with a kind's length changed.
pub fn length_set(s: &mut UiStyle, kind: u8, v: UiLength) {
    use length::*;
    match kind {
        WIDTH => s.width = v,
        HEIGHT => s.height = v,
        MIN_WIDTH => s.min_width = v,
        MIN_HEIGHT => s.min_height = v,
        MAX_WIDTH => s.max_width = v,
        MAX_HEIGHT => s.max_height = v,
        PADDING_TOP => s.padding.top = v,
        PADDING_RIGHT => s.padding.right = v,
        PADDING_BOTTOM => s.padding.bottom = v,
        PADDING_LEFT => s.padding.left = v,
        MARGIN_TOP => s.margin.top = v,
        MARGIN_RIGHT => s.margin.right = v,
        MARGIN_BOTTOM => s.margin.bottom = v,
        MARGIN_LEFT => s.margin.left = v,
        TOP => s.inset.top = v,
        RIGHT => s.inset.right = v,
        BOTTOM => s.inset.bottom = v,
        LEFT => s.inset.left = v,
        ROW_GAP => s.row_gap = v,
        COLUMN_GAP => s.column_gap = v,
        BORDER_TOP_WIDTH => s.border.top = v.value,
        BORDER_RIGHT_WIDTH => s.border.right = v.value,
        BORDER_BOTTOM_WIDTH => s.border.bottom = v.value,
        BORDER_LEFT_WIDTH => s.border.left = v.value,
        RADIUS_TOP_LEFT => s.radii.top_left = v.value,
        RADIUS_TOP_RIGHT => s.radii.top_right = v.value,
        RADIUS_BOTTOM_RIGHT => s.radii.bottom_right = v.value,
        _ => s.radii.bottom_left = v.value,
    }
}

/// The patch field (the core's `LF_UI_FIELD_*` bit) that carries a length kind.
pub fn length_field(kind: u8) -> u32 {
    use length::*;
    1u32 << match kind {
        WIDTH => 16,
        HEIGHT => 17,
        MIN_WIDTH => 18,
        MIN_HEIGHT => 19,
        MAX_WIDTH => 20,
        MAX_HEIGHT => 21,
        PADDING_TOP..=PADDING_LEFT => 24,
        MARGIN_TOP..=MARGIN_LEFT => 25,
        TOP..=LEFT => 26,
        ROW_GAP => 22,
        COLUMN_GAP => 23,
        BORDER_TOP_WIDTH..=BORDER_LEFT_WIDTH => 27,
        _ => 30,
    }
}

/// Whether two lengths move from one to the other: pixels, percentages or sums of both.
pub fn interpolable(a: &UiLength, b: &UiLength) -> bool {
    points_and_percent(a).is_some() && points_and_percent(b).is_some()
}

/// A length's pixels and its percentage; None for one that is not a sum of both (`auto`, a `min()`).
fn points_and_percent(l: &UiLength) -> Option<(f64, f64)> {
    match l.unit {
        UiLengthUnit::Points => Some((l.value, 0.0)),
        UiLengthUnit::Percent => Some((0.0, l.value)),
        UiLengthUnit::Calc => Some((l.value, f64::from(l.calc_percent()))),
        _ => None,
    }
}

/// Between two lengths of a kind at an eased progress: by number when they move (not below zero but for margins and
/// insets, when an easing overshoots), else the first before halfway and the second after.
pub fn mix_length(kind: u8, a: &UiLength, b: &UiLength, p: f64) -> UiLength {
    let (Some(from), Some(to)) = (points_and_percent(a), points_and_percent(b)) else {
        return if p < 0.5 { *a } else { *b };
    };
    let least = if (length::MARGIN_TOP..=length::LEFT).contains(&kind) { f64::NEG_INFINITY } else { 0.0 };
    let between = |a: f64, b: f64| a + (b - a) * p;
    let (points, percent) = (between(from.0, to.0), between(from.1, to.1));
    // (A percentage stays one at 0, which a height that is not given takes otherwise than 0px.)
    if from.1 == 0.0 && to.1 == 0.0 && (a.unit != UiLengthUnit::Percent || b.unit != UiLengthUnit::Percent) {
        UiLength::Points(points.max(least))
    } else if from.0 == 0.0 && to.0 == 0.0 {
        UiLength::Percent(percent.max(least))
    } else {
        // (What a sum comes to is kept from below zero where it is laid out.)
        UiLength::Calc(points as f32, percent as f32)
    }
}

/// A style's lengths, in the order of their kinds (an animation's keyframe keeps them).
pub fn lengths(s: &UiStyle) -> Vec<UiLength> {
    (0..length::COUNT as u8).map(|i| length_get(s, length::WIDTH + i)).collect()
}

/// The fields a CSS property animates.
pub fn fields_of(property: &str) -> u32 {
    (if lengths_of(property).is_empty() { field::NONE } else { field::LENGTH })
        | match property {
        "background-color" | "background" => field::RGBA,
        "border-color" | "border" | "border-top-color" | "border-right-color" | "border-bottom-color" | "border-left-color" | "border-top"
        | "border-right" | "border-bottom" | "border-left" => field::BORDER_RGBA,
        "color" => field::TEXT_RGBA,
        "transform" | "transform-origin" | "translate" | "rotate" | "scale" | "-webkit-transform" | "offset" | "offset-path" | "offset-distance" | "offset-position"
        | "offset-rotate" | "offset-anchor" => field::TRANSFORM,
        "opacity" => field::OPACITY,
        "font-size" | "letter-spacing" | "line-height" => field::TEXT,
        "visibility" => field::VISIBILITY,
        "box-shadow" => field::SHADOW,
        _ => field::NONE,
        }
}

/// A keyframe's font: its text's size, line height (a multiple of the size, 0 for normal) and letter spacing (the C#
/// keyframe's `Font`, its element's `StrutOf`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyframeFont {
    pub size: f64,
    pub line_height: f64,
    pub letter_spacing: f64,
}

/// A font size between two at an eased progress, on quarter pixels (a font is made for each size drawn).
pub fn mix_font_size(from: f64, to: f64, p: f64) -> f64 {
    ((from + (to - from) * p) * 4.0).round_ties_even().max(4.0) / 4.0
}

/// A keyframe of an element's animation: its offset (0 to 1), the element's values there (its style's colours and
/// transformation, its text's colour, its own opacity), and the timing function to the next keyframe.
#[derive(Clone, Debug, PartialEq)]
pub struct Keyframe {
    pub offset: f64,
    pub rgba: u32,
    pub border_rgba: u32,
    pub text_rgba: u32,
    pub transform: UiTransform,
    pub opacity: f64,
    pub easing: Easing,
    /// Its lengths in the order of their kinds (format 11).
    pub lengths: Option<Vec<UiLength>>,
    /// Its font (format 12).
    pub font: Option<KeyframeFont>,
    /// Its transformation's functions (`translate`, `rotate`, `scale`, the `transform` list and the origin), which
    /// the animation interpolates as Blink does (rotate(0) to rotate(360deg) turns once); None where they are not
    /// known (a record without ANIMATION_TRANSFORMS, a keyframe the animation does not transform), which interpolates
    /// the matrices.
    pub transform_source: Option<Box<crate::compiler::transform::TransformSource>>,
    /// Its visibility (`node::VISIBLE`, `HIDDEN`, `COLLAPSE`). Where the animation names visibility its colours are
    /// those of a visible element, which its runner fades out where it draws the element not visible.
    pub visibility: u8,
    /// Its box-shadow (colours resolved), where the animation names box-shadow; None otherwise.
    pub shadows: Option<Vec<crate::node::Shadow>>,
}

/// Between two visibilities at an eased progress, as Blink's `CSSVisibilityInterpolationType` interpolates them
/// (core/animation/css_visibility_interpolation_type.cc, `CSSVisibilityNonInterpolableValue::Visibility`): where one of
/// them is visible, the first at 0 and before, the second at 1 and after, visible strictly between; between two that
/// are not visible (hidden and collapse, which `MaybeMergeSingles` does not merge), the first before halfway and the
/// second after (CSS's discrete animation).
pub fn mix_visibility(from: u8, to: u8, p: f64) -> u8 {
    use crate::node::VISIBLE;
    if from == to {
        from
    } else if from != VISIBLE && to != VISIBLE {
        if p < 0.5 { from } else { to }
    } else if p <= 0.0 {
        from
    } else if p >= 1.0 {
        to
    } else {
        VISIBLE
    }
}

/// Two box-shadow lists at an eased progress, as Blink's `ShadowListInterpolationType` interpolates them
/// (core/animation/css_shadow_list_interpolation_type.cc, with `ListInterpolationFunctions::kPadToLargest` and
/// core/animation/shadow_interpolation_functions.cc): the shorter list padded with neutral shadows (no offset, blur or
/// spread, transparent, inset as the other's), each pair's offsets, blur (not below 0) and spread by number and colours
/// as colours (premultiplied, `mix`). None where a pair's inset differs (`ShadowInterpolationFunctions::
/// ShadowsAreCompatible`): not interpolable, so not transitioned (CSS Transitions 1 §3) and discrete in an animation.
pub fn mix_shadows(from: &[crate::node::Shadow], to: &[crate::node::Shadow], p: f64) -> Option<Vec<crate::node::Shadow>> {
    use crate::node::Shadow;
    let neutral = |inset: bool| Shadow { x: 0.0, y: 0.0, blur: 0.0, spread: 0.0, rgba: Some(0), inset };
    let lerp = |a: f64, b: f64| a + (b - a) * p;
    (0..from.len().max(to.len()))
        .map(|i| {
            let (a, b) = match (from.get(i), to.get(i)) {
                (Some(a), Some(b)) => (a.clone(), b.clone()),
                (Some(a), None) => (a.clone(), neutral(a.inset)),
                (None, Some(b)) => (neutral(b.inset), b.clone()),
                (None, None) => unreachable!(),
            };
            (a.inset == b.inset).then(|| Shadow {
                x: lerp(a.x, b.x),
                y: lerp(a.y, b.y),
                blur: lerp(a.blur, b.blur).max(0.0),
                spread: lerp(a.spread, b.spread),
                rgba: Some(mix(a.rgba.unwrap_or(0), b.rgba.unwrap_or(0), p)),
                inset: a.inset,
            })
        })
        .collect()
}

/// One animation of an element: its keyframes as the element's values, its timing, the fields its keyframes name.
#[derive(Clone, Debug, PartialEq)]
pub struct Animation {
    pub name: String,
    pub frames: Vec<Keyframe>,
    pub duration: f64,
    pub delay: f64,
    pub iterations: f64,
    pub direction: Direction,
    pub fill: Fill,
    pub paused: bool,
    pub fields: u32,
    /// The lengths its keyframes move (their kinds, in order).
    pub lengths: Option<Vec<u8>>,
    /// Web Animations' timing beyond CSS's (Web Animations 1 §4.7 and §4.10): where its iterations start
    /// (`iterationStart`, in iterations), the time after its active interval (`endDelay`, ms) and the easing of each
    /// whole iteration (the effect's `easing`). A CSS animation's are 0, 0 and linear: its keyframes ease (CSS
    /// Animations 1 §4, Blink's `CSSAnimations` gives its effect a linear timing function).
    pub iteration_start: f64,
    pub end_delay: f64,
    pub easing: Easing,
    /// The unregistered custom properties its keyframes give that something reads: their values do not interpolate (CSS
    /// Properties and Values API 1 §2.3), they switch halfway through each interval (record ANIMATION_CUSTOM).
    pub discrete: Vec<Discrete>,
    /// What each of its keyframes leaves out of what it moves (record ANIMATION_GAPS); empty when each gives all of it.
    pub gaps: Vec<Gap>,
    /// What it goes along when that is not the clock (record ANIMATION_ALONG).
    pub along: Option<Box<Along>>,
}

/// The timeline of an animation that goes along something else than the clock (Scroll-driven Animations 1), and the part of it
/// that it goes along, each as `getComputedStyle` tells it of its element: `animation-timeline`, `animation-range-start` and
/// `animation-range-end`, the one of each list that is this animation's.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Along {
    pub timeline: String,
    pub from: String,
    pub to: String,
}

/// What a keyframe leaves out of what its animation moves, a bit for each value (`given`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gap {
    /// Those the keyframes around it interpolate through it (CSS Animations 1 §3: each property has its own keyframes).
    pub skipped: u64,
    /// Those an animation starts from or ends at without giving them: what the animations under it make of the element
    /// (Web Animations 1 §5.3.3's neutral keyframes), its own values where none of them moves them, which it has here.
    pub neutral: u64,
}

/// The values some fields and lengths are (`Gap`): the bits of `field`, then a bit for each length from the 32nd on.
pub fn given(fields: u32, lengths: impl IntoIterator<Item = u8>) -> u64 {
    lengths.into_iter().fold(u64::from(fields & !field::LENGTH), |bits, kind| bits | 1 << (32 + u32::from(kind - length::WIDTH)))
}

/// The gaps of keyframes at these offsets, by what each gives.
pub(crate) fn gaps_of(keys: &[(f64, u64)]) -> Vec<Gap> {
    let all = keys.iter().fold(0, |all, k| all | k.1);
    if keys.iter().all(|k| k.1 == all) {
        return Vec::new();
    }
    // What is given at the first offset, and at the last one.
    let at = |offset: f64| keys.iter().filter(|k| k.0 == offset).fold(0, |bits, k| bits | k.1);
    let last = keys.len() - 1;
    let neutral = |(index, key): (usize, &(f64, u64))| {
        let neutral = if index == 0 || index == last { all & !at(key.0) } else { 0 };
        Gap { skipped: all & !key.1 & !neutral, neutral }
    };
    keys.iter().enumerate().map(neutral).collect()
}

/// Where an animation effect is in its time (Web Animations 1 §4.6.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Before,
    Active,
    After,
}

/// An effect sampled at a local time (Web Animations 1 §4.8 to §4.10, Blink's core/animation/timing.cc
/// `Timing::CalculateTimings`): its phase, its iteration and its transformed progress (None: no effect then).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sampled {
    pub phase: Phase,
    pub iteration: f64,
    pub progress: Option<f64>,
    /// The before flag of a timing function there (`Easing::at_flagged`).
    pub before: bool,
}

/// Whether two lists name the same animations with the same timing and values (a restyle that leaves them as they are; the C#
/// `LilyAnimationRunner.Same`).
pub fn same_animations(a: Option<&[Animation]>, b: Option<&[Animation]>) -> bool {
    let (a, b) = (a.unwrap_or(&[]), b.unwrap_or(&[]));
    a.len() == b.len()
        && a.iter().zip(b).all(|(x, y)| {
            x.name == y.name
                && x.duration == y.duration
                && x.delay == y.delay
                && x.iterations == y.iterations
                && x.direction == y.direction
                && x.fill == y.fill
                && x.paused == y.paused
                && x.fields == y.fields
                && x.discrete == y.discrete
                && x.gaps == y.gaps
                && x.along == y.along
                && x.frames == y.frames
        })
}

impl Animation {
    /// Its active duration (Web Animations 1 §4.7.4): its iteration duration times its iteration count, 0 when either is.
    pub fn active_duration(&self) -> f64 {
        if self.duration <= 0.0 || self.iterations <= 0.0 { 0.0 } else { self.duration * self.iterations }
    }

    /// Its end time (§4.6.1): its delay, active duration and end delay, not below 0.
    pub fn end_time(&self) -> f64 {
        (self.delay + self.active_duration() + self.end_delay).max(0.0)
    }

    /// The effect at local time `local` (ms), its animation playing `forwards` (a playback rate of 0 or more) or
    /// backwards: Web Animations 1 §4.6 to §4.10 as Blink's `Timing::CalculateTimings` computes them (phase, active time,
    /// overall and simple iteration progress with `iterationStart`, current iteration, directed progress, then the
    /// effect's easing with the before flag). A CSS animation's (iteration start 0, end delay 0, linear easing, forwards)
    /// is what `progress` gives.
    pub fn sample(&self, local: f64, forwards: bool) -> Sampled {
        let active_duration = self.active_duration();
        let end = self.end_time();
        let phase = self.phase(local, forwards, active_duration, end);
        let backwards_fill = matches!(self.fill, Fill::Backwards | Fill::Both);
        let forwards_fill = matches!(self.fill, Fill::Forwards | Fill::Both);
        let active = match phase {
            Phase::Before => backwards_fill.then(|| (local - self.delay).max(0.0)),
            Phase::Active => Some(local - self.delay),
            Phase::After => forwards_fill.then(|| (local - self.delay).min(active_duration).max(0.0)),
        };
        let Some(active) = active else {
            // (No effect; its iteration as Blink keeps it, for the API's computed timing.)
            return Sampled { phase, iteration: f64::NAN, progress: None, before: false };
        };
        let mut overall = if self.duration <= 0.0 {
            if phase == Phase::Before { 0.0 } else { self.iterations }
        } else {
            active / self.duration
        };
        overall += self.iteration_start;
        let mut simple = if overall.is_infinite() { self.iteration_start.rem_euclid(1.0) } else { overall.rem_euclid(1.0) };
        if simple == 0.0 && phase != Phase::Before && active == active_duration && self.iterations != 0.0 {
            simple = 1.0;
        }
        let iteration = if phase == Phase::After && self.iterations.is_infinite() {
            f64::INFINITY
        } else if simple == 1.0 {
            overall.floor() - 1.0
        } else {
            overall.floor()
        };
        let reversed = self.reversed(iteration);
        let directed = if reversed { 1.0 - simple } else { simple };
        let before = (phase == Phase::Before && !reversed) || (phase == Phase::After && reversed);
        Sampled { phase, iteration, progress: Some(self.easing.at_flagged(directed, before)), before }
    }

    /// Its phase at local time `local` (§4.6.2): before its active interval, in it, or after it.
    fn phase(&self, local: f64, forwards: bool, active_duration: f64, end: f64) -> Phase {
        let before_active = self.delay.min(end).max(0.0);
        let active_after = (self.delay + active_duration).min(end).max(0.0);
        if local < before_active || (!forwards && local == before_active) {
            Phase::Before
        } else if local > active_after || (forwards && local == active_after) {
            Phase::After
        } else {
            Phase::Active
        }
    }

    /// Whether its `iteration` plays in reverse (§4.9.1, the current direction).
    fn reversed(&self, iteration: f64) -> bool {
        match self.direction {
            Direction::Normal => false,
            Direction::Reverse => true,
            Direction::Alternate | Direction::AlternateReverse => {
                let d = if self.direction == Direction::AlternateReverse { iteration + 1.0 } else { iteration };
                d.is_finite() && d.rem_euclid(2.0) != 0.0
            }
        }
    }

    /// Where the animation is `time` milliseconds after it started: the directed progress through its keyframes (0 to
    /// 1), or None when it has no effect then (before its delay, after its end, without a fill there). A CSS
    /// animation's; `sample` is Web Animations' in full (the same for one of CSS's timing).
    pub fn progress(&self, time: f64) -> Option<f64> {
        self.sample(time, true).progress
    }

    /// Its values at local time `local`, playing `forwards` or not; None when it has no effect then.
    pub fn values_at(&self, local: f64, forwards: bool) -> Option<Keyframe> {
        let sampled = self.sample(local, forwards);
        sampled.progress.map(|progress| self.at_flagged(progress, sampled.before))
    }

    pub fn at(&self, progress: f64) -> Keyframe {
        self.at_flagged(progress, false)
    }

    /// The values at a directed progress: between the keyframes around it, eased by the earlier one's timing function,
    /// `before` its before flag (Blink's `InterpolationEffect` gives it the effect's: a `steps(1, start)` is not over
    /// its first step while the animation waits).
    pub fn at_flagged(&self, progress: f64, before: bool) -> Keyframe {
        self.at_over(progress, before, None)
    }

    /// Those values, over what the animations under this one make of its element: `under`, and which of its values they
    /// move (`given`).
    pub fn at_over(&self, progress: f64, before: bool, under: Option<(&Keyframe, u64)>) -> Keyframe {
        let f = &self.frames;
        // At the first keyframe's offset itself the values are still interpolated (at 0), as Blink does: a transform
        // from none is then an identity transform, not none, so the box keeps its stacking context as each cycle starts.
        if f.len() < 2 || (progress < f[0].offset && progress >= 0.0) {
            return f[0].clone();
        }
        let between = |around: (usize, usize)| {
            let (a, b) = (self.frame_over(around.0, under), self.frame_over(around.1, under));
            Keyframe::between(&a, &b, progress, self.eased(around, progress, before))
        };
        let nearest = self.around(progress, 0);
        let mut values = between(nearest);
        if self.gaps.is_empty() {
            return values;
        }
        // Each value one of those two leaves out, between the keyframes around that give it.
        let mut left = self.gap(nearest.0).skipped | self.gap(nearest.1).skipped;
        while left != 0 {
            let around = self.around(progress, left & left.wrapping_neg());
            let mut same = 0;
            let mut rest = left;
            while rest != 0 {
                let bit = rest & rest.wrapping_neg();
                rest &= !bit;
                if self.around(progress, bit) == around {
                    same |= bit;
                }
            }
            values.take(&between(around), same);
            left &= !same;
        }
        values
    }

    /// Its transformation's functions there, when its keyframes have them.
    pub fn transform_over(&self, progress: f64, before: bool, under: Option<(&Keyframe, u64)>) -> Option<crate::compiler::transform::TransformSource> {
        let around = self.around(progress, u64::from(field::TRANSFORM));
        let (a, b) = (self.frame_over(around.0, under), self.frame_over(around.1, under));
        Some(a.transform_source.as_ref()?.blend(b.transform_source.as_ref()?, self.eased(around, progress, before)))
    }

    /// Whether `progress` is before its first keyframe or after its last one (an effect's easing that overshoots: a
    /// script's): the first or the last interval goes on (Blink's `InterpolationEffect` applies them from -∞ and to +∞, and
    /// interpolates past their ends).
    fn outside(progress: f64) -> bool {
        !(0.0..=1.0).contains(&progress)
    }

    /// The two keyframes around a progress, of those that give `bits`.
    fn around(&self, progress: f64, bits: u64) -> (usize, usize) {
        let gives = |index: &usize| self.gap(*index).skipped & bits == 0;
        let (mut from, mut to) = (0, 0);
        for index in (1..self.frames.len()).filter(gives) {
            (from, to) = (to, index);
            if progress <= self.frames[index].offset {
                break;
            }
        }
        (from, to)
    }

    /// How far it is between two keyframes, eased as the first is.
    fn eased(&self, (from, to): (usize, usize), progress: f64, before: bool) -> f64 {
        let (a, b) = (&self.frames[from], &self.frames[to]);
        a.easing.at_flagged(interval_progress(a.offset, b.offset, progress, Self::outside(progress)), before)
    }

    /// A keyframe, what it leaves to the animations under this one as they make it.
    fn frame_over(&self, index: usize, under: Option<(&Keyframe, u64)>) -> std::borrow::Cow<'_, Keyframe> {
        let frame = std::borrow::Cow::Borrowed(&self.frames[index]);
        match under {
            Some((values, moved)) if moved & self.gap(index).neutral != 0 => {
                let mut frame = frame.into_owned();
                frame.take(values, moved & self.gap(index).neutral);
                std::borrow::Cow::Owned(frame)
            }
            _ => frame,
        }
    }

    fn gap(&self, index: usize) -> Gap {
        self.gaps.get(index).copied().unwrap_or_default()
    }

    /// The values it moves (`given`).
    pub fn moves(&self) -> u64 {
        given(self.fields, self.lengths.iter().flatten().copied())
    }

    /// Those it starts from or ends at as it finds them.
    pub fn neutral(&self) -> u64 {
        self.gaps.iter().fold(0, |bits, gap| bits | gap.neutral)
    }
}

/// Where `progress` is between two keyframes' offsets (0 to 1; past them when `outside`, 1 when they are at one offset).
fn interval_progress(from: f64, to: f64, progress: f64, outside: bool) -> f64 {
    let span = to - from;
    if span <= 0.0 {
        1.0
    } else if outside {
        (progress - from) / span
    } else {
        ((progress - from) / span).clamp(0.0, 1.0)
    }
}

impl Keyframe {
    /// Some of its values (`given`) as `from` has them.
    fn take(&mut self, from: &Keyframe, bits: u64) {
        let has = |field: u32| bits & u64::from(field) != 0;
        if has(field::RGBA) {
            self.rgba = from.rgba;
        }
        if has(field::BORDER_RGBA) {
            self.border_rgba = from.border_rgba;
        }
        if has(field::TEXT_RGBA) {
            self.text_rgba = from.text_rgba;
        }
        if has(field::TRANSFORM) {
            (self.transform, self.transform_source) = (from.transform, from.transform_source.clone());
        }
        if has(field::OPACITY) {
            self.opacity = from.opacity;
        }
        if has(field::TEXT) {
            self.font = from.font;
        }
        if has(field::VISIBILITY) {
            self.visibility = from.visibility;
        }
        if has(field::SHADOW) {
            self.shadows = from.shadows.clone();
        }
        if let (Some(own), Some(other)) = (&mut self.lengths, &from.lengths) {
            for (index, (own, other)) in own.iter_mut().zip(other).enumerate() {
                if bits >> (32 + index) & 1 != 0 {
                    *own = *other;
                }
            }
        }
    }

    /// The values at `offset` between keyframes `a` and `b`, `e` of the way (eased) from `a` to `b`.
    fn between(a: &Keyframe, b: &Keyframe, offset: f64, e: f64) -> Keyframe {
        // One that leaves its plane keeps its functions: its matrix does not say its depth.
        let deep = match (&a.transform_source, &b.transform_source) {
            (Some(from), Some(to)) if !from.is_flat() || !to.is_flat() => Some(Box::new(from.blend(to, e))),
            _ => None,
        };
        Keyframe {
            offset,
            rgba: mix(a.rgba, b.rgba, e),
            border_rgba: mix(a.border_rgba, b.border_rgba, e),
            text_rgba: mix(a.text_rgba, b.text_rgba, e),
            transform: match (&a.transform_source, &b.transform_source, &deep) {
                (.., Some(deep)) => deep.matrix().map(|m| m.to_ui()).unwrap_or_default(),
                (Some(from), Some(to), None) => from.interpolate(to, e).map(|m| m.to_ui()).unwrap_or_default(),
                _ => interpolate_transform(&a.transform, &b.transform, e),
            },
            // (Clamped to 0 to 1 as Blink's style builder clamps opacity, when an easing overshoots.)
            opacity: (a.opacity + (b.opacity - a.opacity) * e).clamp(0.0, 1.0),
            easing: a.easing.clone(),
            lengths: match (&a.lengths, &b.lengths) {
                (Some(la), Some(lb)) => {
                    Some(la.iter().zip(lb).enumerate().map(|(i, (x, y))| mix_length(length::WIDTH + i as u8, x, y, e)).collect())
                }
                _ => None,
            },
            font: match (&a.font, &b.font) {
                (Some(fa), Some(fb)) => Some(KeyframeFont::between(fa, fb, e)),
                _ => None,
            },
            transform_source: deep,
            visibility: mix_visibility(a.visibility, b.visibility, e),
            // (Lists that do not interpolate, a pair one inset and one not: the first before halfway.)
            shadows: match (&a.shadows, &b.shadows) {
                (Some(x), Some(y)) => Some(mix_shadows(x, y, e).unwrap_or_else(|| if e < 0.5 { x.clone() } else { y.clone() })),
                _ => None,
            },
        }
    }
}

impl KeyframeFont {
    /// The font `e` of the way from `fa` to `fb`.
    fn between(fa: &KeyframeFont, fb: &KeyframeFont, e: f64) -> KeyframeFont {
        let size = mix_font_size(fa.size, fb.size, e);
        // The line height in pixels between the keyframes' (normal against a number: halfway).
        let line = if fa.line_height > 0.0 && fb.line_height > 0.0 {
            (fa.line_height * fa.size + (fb.line_height * fb.size - fa.line_height * fa.size) * e) / size
        } else if e < 0.5 {
            fa.line_height
        } else {
            fb.line_height
        };
        KeyframeFont { size, line_height: line, letter_spacing: fa.letter_spacing + (fb.letter_spacing - fa.letter_spacing) * e }
    }
}

/// A keyframe a script gives (Web Animations 1 §5.3.3, as `KeyframeEffect`'s processed keyframes: its offset computed,
/// its easing parsed, its properties by their CSS names with the values the script wrote).
#[derive(Clone, Debug, PartialEq)]
pub struct ScriptKeyframe {
    pub offset: f64,
    pub easing: Easing,
    pub declarations: Vec<(String, String)>,
}

/// A script's effect timing (Web Animations 1 §5.2, `EffectTiming` resolved: `fill: auto` is none, `duration: auto` 0).
#[derive(Clone, Debug, PartialEq)]
pub struct ScriptTiming {
    pub duration: f64,
    pub delay: f64,
    pub end_delay: f64,
    pub iterations: f64,
    pub iteration_start: f64,
    pub direction: Direction,
    pub fill: Fill,
    pub easing: Easing,
}

impl Default for ScriptTiming {
    fn default() -> ScriptTiming {
        ScriptTiming {
            duration: 0.0,
            delay: 0.0,
            end_delay: 0.0,
            iterations: 1.0,
            iteration_start: 0.0,
            direction: Direction::Normal,
            fill: Fill::None,
            easing: Easing::linear(),
        }
    }
}

/// A property of an animation's keyframes that its host does not move by itself: its computed values as text, which move
/// as its type says (`compiler::between`); of a pair that does not interpolate, and of a custom property, the earlier
/// keyframe's value until the eased halfway of each interval, the later one's from there (Blink's
/// core/animation/css_default_interpolation_type.cc, a `DiscreteInterpolation`). Its keyframes: offset, easing to the next,
/// value (None: a neutral keyframe, one the animation does not give).
#[derive(Clone, Debug, PartialEq)]
pub struct Discrete {
    pub property: String,
    pub keys: Vec<(f64, Easing, Option<String>)>,
    /// The element's own value, which a neutral keyframe has; None where it is not known (a custom property's).
    pub own: Option<String>,
}

/// What starts a keyframe's value of a registered custom property, computed: those of its keyframes are moved from one to
/// another (CSS Properties and Values API 1 §6.2), where those of any other change halfway.
pub(crate) const REGISTERED: char = '\u{1}';

/// What starts a value of whole numbers alone (`<integer>`), after `REGISTERED`: between two of them are whole numbers.
pub(crate) const WHOLE: char = '\u{3}';

/// A value without what says how it moves (`REGISTERED`, `WHOLE`).
pub fn unmarked(value: &str) -> &str {
    value.trim_start_matches([REGISTERED, WHOLE])
}

/// How long an animation along a scroll's timeline lasts (Scroll-driven Animations 1 §3), in milliseconds of none's: what
/// moves it says how far along its range it is.
pub const DRIVEN: f64 = 1000.0;

/// What starts the property of a track that only scripts are told of: nothing drawn reads a custom property, or what
/// reads it is moved by itself (a box along its path).
pub const TOLD: char = '\u{2}';

/// Around the number of an element (its `ElementId`) before a property's name: what a transition moves is this element's, one
/// that an inline svg draws and that has no box of its own (`part_of`).
pub const PART: char = '\u{5}';

/// The element an inline svg draws that a moved property is of, and the property's name; None for one of a box's own.
pub fn part_of(property: &str) -> Option<(usize, &str)> {
    let (element, name) = property.strip_prefix(PART)?.split_once(PART)?;
    Some((element.parse().ok()?, name))
}

/// What starts the property of a transition with nothing between its two values (`transition-behavior: allow-discrete`,
/// CSS Transitions 2 §3): the first of them until halfway, then the other. After another one, the property the element's
/// transitions name it by.
pub const FLIPS: char = '\u{4}';

impl Discrete {
    /// The property a track scripts alone are told of is of (`TOLD`); None for one that is drawn.
    pub fn told(&self) -> Option<&str> {
        self.property.strip_prefix(TOLD)
    }

    /// Neutral keyframes at 0 and at 1 where it has none (CSS Animations 1 §4), the first eased as `neutral` says.
    pub(crate) fn close(&mut self, neutral: &Easing) {
        if self.keys.first().is_none_or(|k| k.0 > 0.0) {
            self.keys.insert(0, (0.0, neutral.clone(), None));
        }
        if self.keys.last().is_none_or(|k| k.0 < 1.0) {
            self.keys.push((1.0, neutral.clone(), None));
        }
    }

    /// Its value at a transformed progress, over the one the animations before it give the element (`under`; Web
    /// Animations 1 §5.3.3's neutral keyframes); None: what it has without this animation.
    pub fn at(&self, progress: f64, under: Option<&str>) -> Option<String> {
        let k = &self.keys;
        let plain = |v: &str| unmarked(v).to_string();
        let whole = |value: &Option<String>| value.as_ref().filter(|v| under.is_some() || self.own.as_ref() != Some(v)).map(|v| plain(v));
        if k.len() < 2 {
            return k.first().and_then(|x| whole(&x.2));
        }
        let outside = !(0.0..=1.0).contains(&progress);
        if progress < k[0].0 && !outside {
            return whole(&k[0].2);
        }
        for i in 1..k.len() {
            if progress <= k[i].0 || i == k.len() - 1 {
                let (a, b) = (&k[i - 1], &k[i]);
                let p = a.1.at(interval_progress(a.0, b.0, progress, outside));
                if a.2 != b.2
                    && let (Some(from), Some(to)) = (a.2.as_deref().and_then(|v| v.strip_prefix(REGISTERED)), b.2.as_deref().and_then(|v| v.strip_prefix(REGISTERED)))
                    && let Some(moved) = crate::compiler::between_registered(from, to, p)
                {
                    return Some(moved);
                }
                let property = self.told().unwrap_or(&self.property);
                if a.2 != b.2 && !property.starts_with("--") {
                    let value = |v: &'_ Option<String>| v.as_deref().or(under).or(self.own.as_deref()).map(str::to_string);
                    if let (Some(from), Some(to)) = (value(&a.2), value(&b.2))
                        && let Some(moved) = crate::compiler::between(property, &from, &to, p)
                    {
                        return Some(moved);
                    }
                }
                return whole(if p < 0.5 { &a.2 } else { &b.2 });
            }
        }
        whole(&k[k.len() - 1].2)
    }
}

impl ScriptTiming {
    /// An animation of no keyframes with this timing: what samples a script effect's transformed progress where no part
    /// of it does (its discrete properties alone: `Discrete::at`).
    pub fn sampler(&self) -> Animation {
        Animation {
            name: String::new(),
            frames: Vec::new(),
            duration: self.duration,
            delay: self.delay,
            iterations: self.iterations,
            direction: self.direction,
            fill: self.fill,
            paused: false,
            fields: field::NONE,
            lengths: None,
            iteration_start: self.iteration_start,
            end_delay: self.end_delay,
            easing: self.easing.clone(),
            discrete: Vec::new(),
            gaps: Vec::new(),
            along: None,
        }
    }
}

/// A number as CSS serializes it (at most six significant digits, no trailing zeros: Blink's
/// `FormatNumber`).
pub fn css_number(x: f64) -> String {
    if x == 0.0 || !x.is_finite() {
        return "0".into();
    }
    // (Past a million, a power of ten: `1e+06`, `3.35544e+07`.)
    if x.abs() >= 999_999.5 {
        let text = format!("{x:.5e}");
        let (digits, power) = text.split_once('e').unwrap_or((&text, "0"));
        let digits = if digits.contains('.') { digits.trim_end_matches('0').trim_end_matches('.') } else { digits };
        return format!("{digits}e+{power:0>2}");
    }
    let digits = 6 - 1 - x.abs().log10().floor() as i32;
    let scale = 10f64.powi(digits.clamp(0, 12));
    let rounded = (x * scale).round_ties_even() / scale; // (As printf's %g, which Chromium writes them with.)
    if rounded == 0.0 {
        return "0".into();
    }
    format!("{rounded}")
}

/// A colour (RGBA) as CSS serializes a computed one: `rgb(r, g, b)` opaque, else `rgba(r, g, b, a)` with the alpha as
/// Blink gives an 8-bit one (two decimals where they give the byte back, three otherwise).
pub fn css_color(rgba: u32) -> String {
    let (r, g, b, a) = (rgba >> 24, (rgba >> 16) & 0xFF, (rgba >> 8) & 0xFF, rgba & 0xFF);
    if a == 255 {
        return format!("rgb({r}, {g}, {b})");
    }
    let two = (a as f64 / 255.0 * 100.0).round() / 100.0;
    let alpha = if (two * 255.0).round() as u32 == a { two } else { (a as f64 / 255.0 * 1000.0).round() / 1000.0 };
    format!("rgba({r}, {g}, {b}, {})", css_number(alpha))
}

/// A length as CSS gives a computed one: pixels, a percentage, a math function of both, `auto`.
pub(crate) fn css_length(l: &UiLength) -> Option<String> {
    if let Some((a, b)) = l.bounds() {
        let (a, percent, b) = (css_number(a as f64), css_number(l.calc_percent() as f64), css_number(b as f64));
        let name = if l.unit == UiLengthUnit::Min { "min" } else { "max" };
        return Some(if l.unit == UiLengthUnit::Clamp {
            format!("clamp({a}px, {percent}%, {b}px)")
        } else if a == "0" {
            format!("{name}({percent}%, {b}px)")
        } else {
            format!("{name}({percent}% + {a}px, {b}px)")
        });
    }
    Some(match l.unit {
        UiLengthUnit::Points => format!("{}px", css_number(l.value)),
        UiLengthUnit::Percent => format!("{}%", css_number(l.value)),
        UiLengthUnit::Auto => "auto".into(),
        UiLengthUnit::Calc => format!("calc({}% + {}px)", css_number(l.calc_percent() as f64), css_number(l.value)),
        _ => return None,
    })
}

/// A property's value in a keyframe (one an animation interpolated: `Animation::at`) as CSS gives it computed, for what
/// `Animation.commitStyles` writes: opacity a number, the colours `rgb()`/`rgba()`, a transformation `matrix()` (a 2D
/// one, of no percentage), the lengths, the font's size and letter spacing, visibility its keyword. None for what the
/// keyframe keeps in no form CSS can be given back in (the caller takes the keyframes' own text).
pub fn css_value_of(property: &str, k: &Keyframe) -> Option<String> {
    css_value_in(property, k, k.transform_source.as_deref(), None)
}

/// `css_value_of`, a transformation from its functions there (`source`) and the percentages of it from the size of the box
/// it is of, where that is known (`getComputedStyle`).
pub fn css_value_in(property: &str, k: &Keyframe, source: Option<&crate::compiler::transform::TransformSource>, size: Option<[f64; 2]>) -> Option<String> {
    use crate::node::{COLLAPSE, HIDDEN};
    if let Some(source) = source
        && let Some(value) = crate::compiler::transform::css_value(property, source, size)
    {
        return Some(value);
    }
    let lengths = lengths_of(property);
    if !lengths.is_empty() && fields_of(property) == field::LENGTH {
        let all = k.lengths.as_ref()?;
        let one = |&kind: &u8| match all.get((kind - length::WIDTH) as usize)? {
            l if l.unit == UiLengthUnit::Auto && matches!(kind, length::MAX_WIDTH | length::MAX_HEIGHT) => Some("none".to_string()),
            l if l.unit == UiLengthUnit::Auto && matches!(kind, length::ROW_GAP | length::COLUMN_GAP) => Some("normal".to_string()),
            // (A line's: whole pixels, as it is computed.)
            l if property.starts_with("border") && property.ends_with("width") && l.unit == UiLengthUnit::Points => {
                css_length(&UiLength::Points(crate::compiler::line_width(l.value)))
            }
            l => css_length(l),
        };
        let parts: Option<Vec<String>> = lengths.iter().map(one).collect();
        let parts = parts?;
        // A shorthand of four equal sides gives one.
        return Some(if parts.iter().all(|p| p == &parts[0]) { parts[0].clone() } else { parts.join(" ") });
    }
    Some(match property {
        "opacity" => css_number(k.opacity),
        "background-color" => css_color(k.rgba),
        "color" => css_color(k.text_rgba),
        "border-color" | "border-top-color" | "border-right-color" | "border-bottom-color" | "border-left-color" => css_color(k.border_rgba),
        "transform" | "-webkit-transform" => {
            let t = &k.transform;
            if t.ew != 0.0 || t.fw != 0.0 || t.eh != 0.0 || t.fh != 0.0 {
                return None;
            }
            let m = [t.a, t.b, t.c, t.d, t.e, t.f].map(css_number);
            format!("matrix({})", m.join(", "))
        }
        "font-size" => format!("{}px", css_number(k.font?.size)),
        "line-height" => match k.font? {
            font if font.line_height > 0.0 => format!("{}px", css_number(font.size * font.line_height)),
            _ => "normal".into(),
        },
        "box-shadow" => crate::compiler::shadows_text(k.shadows.as_deref()?),
        "letter-spacing" => {
            let spacing = k.font?.letter_spacing;
            if spacing == 0.0 { "normal".into() } else { format!("{}px", css_number(spacing)) }
        }
        "visibility" => match k.visibility {
            HIDDEN => "hidden".into(),
            COLLAPSE => "collapse".into(),
            _ => "visible".into(),
        },
        _ => return None,
    })
}

/// A script's keyframe effect compiled for the element it targets: its parts (each an `Animation` of the properties
/// that share their keyframes, Blink's property-specific keyframes: a property a keyframe does not give is interpolated
/// between the keyframes that do, not taken as the element's own there), the properties it applies discretely, and those
/// it ignores (what Blink ignores in keyframes: `CSSAnimations::IsAnimationAffectingProperty`, the animation and
/// transition properties).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ScriptEffect {
    pub parts: Vec<Animation>,
    pub discrete: Vec<Discrete>,
    pub ignored: Vec<String>,
}

/// Whether Blink ignores this property in an animation's keyframes (core/animation/css/css_animations.cc
/// `IsAnimationAffectingProperty`, and the animation and transition properties, which are not animatable).
pub fn ignored_in_keyframes(property: &str) -> bool {
    property.starts_with("animation")
        || property.starts_with("transition")
        || property.starts_with("view-timeline")
        || property.starts_with("scroll-timeline")
        || property.starts_with("container")
        || matches!(
            property,
            "contain" | "direction" | "text-combine-upright" | "text-orientation" | "timeline-scope" | "unicode-bidi" | "will-change"
                | "writing-mode" | "-webkit-writing-mode" | "all"
        )
}

/// A grid container's track list (`grid-template-columns`, `-rows`) as its grid strings write it (`lilyframe_ui::grid`:
/// lengths in pixels, `calc(<n>% + <n>px)`), between two lists at an eased progress, as Chromium's
/// `CSSGridTemplatePropertyInterpolationType` interpolates them (CSS Grid 2 §7.2.3.3, `repeat()`; WPT css-grid
/// `animation/grid-template-columns-interpolation`): lists of as many tracks, their `repeat()`s of the same count and
/// as many tracks, move track by track: lengths and percentages as `calc()`, `fr` as a number (`0fr` to `1fr`, the
/// accordion), each end of a `minmax()` and a `fit-content()`'s argument alike; a track that does not (`10px` and `1fr`,
/// `fit-content()` and `minmax()`, two keywords) changes halfway, as the line names do. None between lists that do not
/// interpolate (another count of tracks or `repeat()`s, an automatic `repeat()`, `none`): the value changes at once.
pub fn mix_tracks(from: &str, to: &str, p: f64) -> Option<String> {
    let (a, b) = (tracks::list(from)?, tracks::list(to)?);
    if !tracks::alike(&a, &b) {
        return None;
    }
    let mut sizes = tracks::sizes(&a).into_iter().zip(tracks::sizes(&b)).map(|(x, y)| tracks::mix_size(x, y, p));
    let named = if p < 0.5 { &a } else { &b };
    Some(tracks::write(named, &mut || sizes.next(), false))
}

/// A track list of grid strings (`mix_tracks`) as `getComputedStyle` writes it: `calc()` with its length first, as
/// Chromium serializes one (`calc(6px + 8%)`). As it is when it is not one.
pub fn css_tracks(list: &str) -> String {
    match tracks::list(list) {
        Some(items) => {
            let mut sizes = tracks::sizes(&items).into_iter();
            tracks::write(&items, &mut || sizes.next(), true)
        }
        None => list.to_string(),
    }
}

/// Track lists read for `mix_tracks`.
mod tracks {
    /// A track's breadth: a length and a percentage (`unit`: 0 pixels, 1 a percentage, 2 `calc()` of both), `fr`, or a
    /// word kept as written (a keyword, `min()`, `max()`, `clamp()`).
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub(super) enum Breadth<'a> {
        Length { px: f64, percent: f64, unit: u8 },
        Fr(f64),
        Word(&'a str),
    }

    #[derive(Clone, Copy, Debug, PartialEq)]
    pub(super) enum Size<'a> {
        One(Breadth<'a>),
        MinMax(Breadth<'a>, Breadth<'a>),
        Fit(Breadth<'a>),
    }

    #[derive(Clone, Debug, PartialEq)]
    pub(super) enum Item<'a> {
        Names(&'a str),
        Track(Size<'a>),
        Repeat(&'a str, Vec<Item<'a>>),
    }

    /// The words of a list at its top level: white space outside parentheses and brackets.
    fn words(value: &str) -> Vec<&str> {
        let (mut out, mut depth, mut start) = (Vec::new(), 0i32, None);
        for (i, ch) in value.char_indices() {
            match ch {
                '(' | '[' => depth += 1,
                ')' | ']' => depth -= 1,
                _ => {}
            }
            if ch.is_whitespace() && depth == 0 {
                if let Some(s) = start.take() {
                    out.push(&value[s..i]);
                }
            } else if start.is_none() {
                start = Some(i);
            }
        }
        if let Some(s) = start {
            out.push(&value[s..]);
        }
        out
    }

    /// A function's arguments (`name(...)`), split at its top-level commas; None when it is not that function.
    fn arguments<'a>(word: &'a str, name: &str) -> Option<Vec<&'a str>> {
        let inner = word.strip_prefix(name)?.strip_prefix('(')?.strip_suffix(')')?;
        let (mut out, mut depth, mut start) = (Vec::new(), 0i32, 0);
        for (i, ch) in inner.char_indices() {
            match ch {
                '(' | '[' => depth += 1,
                ')' | ']' => depth -= 1,
                ',' if depth == 0 => {
                    out.push(inner[start..i].trim());
                    start = i + 1;
                }
                _ => {}
            }
        }
        out.push(inner[start..].trim());
        Some(out)
    }

    fn number(text: &str) -> Option<f64> {
        crate::number::parse_double(text.trim()).filter(|v| v.is_finite())
    }

    fn breadth(word: &str) -> Breadth<'_> {
        let length = |px: f64, percent: f64, unit: u8| Breadth::Length { px, percent, unit };
        if word == "0" {
            return length(0.0, 0.0, 0);
        }
        if let Some(v) = word.strip_suffix("px").and_then(number) {
            return length(v, 0.0, 0);
        }
        if let Some(v) = word.strip_suffix('%').and_then(number) {
            return length(0.0, v, 1);
        }
        if let Some(v) = word.strip_suffix("fr").and_then(number) {
            return Breadth::Fr(v);
        }
        // `calc(<n>% + <n>px)`, as the compiler writes one (either order read).
        if let Some(inner) = word.strip_prefix("calc(").and_then(|w| w.strip_suffix(')'))
            && let Some((x, y)) = inner.split_once(" + ")
        {
            let term = |t: &str| t.trim().strip_suffix("px").and_then(number).map(|v| (v, 0.0)).or_else(|| t.trim().strip_suffix('%').and_then(number).map(|v| (0.0, v)));
            if let (Some(x), Some(y)) = (term(x), term(y)) {
                return length(x.0 + y.0, x.1 + y.1, 2);
            }
        }
        Breadth::Word(word)
    }

    fn size(word: &str) -> Size<'_> {
        if let Some(a) = arguments(word, "minmax").filter(|a| a.len() == 2) {
            return Size::MinMax(breadth(a[0]), breadth(a[1]));
        }
        if let Some(a) = arguments(word, "fit-content").filter(|a| a.len() == 1) {
            return Size::Fit(breadth(a[0]));
        }
        Size::One(breadth(word))
    }

    fn items(value: &str, nested: bool) -> Option<Vec<Item<'_>>> {
        let mut out = Vec::new();
        for word in words(value) {
            if word.starts_with('[') {
                out.push(Item::Names(word));
            } else if let Some(a) = arguments(word, "repeat") {
                // An automatic repeat's tracks are as many as fit: none interpolates (Chromium's lists with one do not).
                if nested || a.len() != 2 || matches!(a[0], "auto-fill" | "auto-fit") {
                    return None;
                }
                out.push(Item::Repeat(a[0], items(a[1], true)?));
            } else {
                out.push(Item::Track(size(word)));
            }
        }
        Some(out)
    }

    /// A list's items; None for `none` (or nothing) and for one with an automatic `repeat()`.
    pub(super) fn list(value: &str) -> Option<Vec<Item<'_>>> {
        let value = value.trim();
        if value.is_empty() || value == "none" || value.starts_with("subgrid") {
            return None;
        }
        items(value, false)
    }

    /// Whether two lists have as many tracks where they are, their `repeat()`s of the same count (their names aside).
    pub(super) fn alike(a: &[Item], b: &[Item]) -> bool {
        let shape = |items: &[Item]| -> Vec<Option<(String, usize)>> {
            items
                .iter()
                .filter_map(|i| match i {
                    Item::Names(_) => None,
                    Item::Track(_) => Some(None),
                    Item::Repeat(count, inner) => Some(Some((count.to_string(), inner.iter().filter(|i| matches!(i, Item::Track(_))).count()))),
                })
                .collect()
        };
        shape(a) == shape(b)
    }

    /// A list's track sizes in their order, those of its `repeat()`s among them.
    pub(super) fn sizes<'a>(items: &[Item<'a>]) -> Vec<Size<'a>> {
        let mut out = Vec::new();
        for i in items {
            match i {
                Item::Track(s) => out.push(*s),
                Item::Repeat(_, inner) => out.extend(sizes(inner)),
                Item::Names(_) => {}
            }
        }
        out
    }

    fn mix_breadth<'a>(a: Breadth<'a>, b: Breadth<'a>, p: f64) -> Breadth<'a> {
        match (a, b) {
            (Breadth::Length { px: x, percent: xp, unit: xu }, Breadth::Length { px: y, percent: yp, unit: yu }) => {
                let unit = if xu == yu { xu } else { 2 };
                let (px, percent) = (x + (y - x) * p, xp + (yp - xp) * p);
                // Neither a length nor a percentage is below 0 (an easing that overshoots); a calc() is kept at 0 by
                // the layout.
                match unit {
                    0 => Breadth::Length { px: px.max(0.0), percent: 0.0, unit },
                    1 => Breadth::Length { px: 0.0, percent: percent.max(0.0), unit },
                    _ => Breadth::Length { px, percent, unit },
                }
            }
            (Breadth::Fr(x), Breadth::Fr(y)) => Breadth::Fr((x + (y - x) * p).max(0.0)),
            _ if a == b => a,
            _ if p < 0.5 => a,
            _ => b,
        }
    }

    pub(super) fn mix_size<'a>(a: Size<'a>, b: Size<'a>, p: f64) -> Size<'a> {
        let alike = |x: Breadth, y: Breadth| {
            matches!((x, y), (Breadth::Length { .. }, Breadth::Length { .. }) | (Breadth::Fr(_), Breadth::Fr(_))) || x == y
        };
        match (a, b) {
            (Size::One(x), Size::One(y)) if alike(x, y) => Size::One(mix_breadth(x, y, p)),
            (Size::MinMax(x, z), Size::MinMax(y, w)) => Size::MinMax(mix_breadth(x, y, p), mix_breadth(z, w, p)),
            (Size::Fit(x), Size::Fit(y)) if alike(x, y) => Size::Fit(mix_breadth(x, y, p)),
            _ if p < 0.5 => a,
            _ => b,
        }
    }

    /// A number as the grid strings write one: decimal, never in exponent form, to a ten-thousandth.
    fn num(v: f64) -> String {
        let v = (v * 10_000.0).round() / 10_000.0;
        if v == 0.0 { "0".into() } else { format!("{v}") }
    }

    fn write_breadth(out: &mut String, b: Breadth, css: bool) {
        match b {
            Breadth::Length { px, unit: 0, .. } => out.push_str(&format!("{}px", num(px))),
            Breadth::Length { percent, unit: 1, .. } => out.push_str(&format!("{}%", num(percent))),
            Breadth::Length { px, percent, .. } if css => out.push_str(&format!("calc({}px + {}%)", num(px), num(percent))),
            Breadth::Length { px, percent, .. } => out.push_str(&format!("calc({}% + {}px)", num(percent), num(px))),
            Breadth::Fr(v) => out.push_str(&format!("{}fr", num(v))),
            Breadth::Word(w) => out.push_str(w),
        }
    }

    /// `items` written with the sizes `next` gives in the place of theirs.
    pub(super) fn write<'a>(items: &[Item<'a>], next: &mut dyn FnMut() -> Option<Size<'a>>, css: bool) -> String {
        let mut out = String::new();
        for item in items {
            if !out.is_empty() {
                out.push(' ');
            }
            match item {
                Item::Names(names) => out.push_str(names),
                Item::Repeat(count, inner) => out.push_str(&format!("repeat({count}, {})", write(inner, next, css))),
                Item::Track(own) => match next().unwrap_or(*own) {
                    Size::One(b) => write_breadth(&mut out, b, css),
                    Size::MinMax(x, y) => {
                        out.push_str("minmax(");
                        write_breadth(&mut out, x, css);
                        out.push_str(", ");
                        write_breadth(&mut out, y, css);
                        out.push(')');
                    }
                    Size::Fit(b) => {
                        out.push_str("fit-content(");
                        write_breadth(&mut out, b, css);
                        out.push(')');
                    }
                },
            }
        }
        out
    }
}

/// Two packed RGBA colours (red in the high byte) mixed in premultiplied sRGB (CSS Color 4 §12.3).
pub fn mix(from: u32, to: u32, p: f64) -> u32 {
    let (fa, ta) = ((from & 0xFF) as f64 / 255.0, (to & 0xFF) as f64 / 255.0);
    let a = fa + (ta - fa) * p;
    if a <= 0.0 {
        return 0;
    }
    let channel = |shift: u32| -> u32 {
        let (f, t) = (((from >> shift) & 0xFF) as f64 * fa, ((to >> shift) & 0xFF) as f64 * ta);
        ((f + (t - f) * p) / a).round().clamp(0.0, 255.0) as u32
    };
    (channel(24) << 24) | (channel(16) << 16) | (channel(8) << 8) | (a * 255.0).round().clamp(0.0, 255.0) as u32
}

/// Between two transformations known only as matrices (none as the identity), as Chromium's `Transform::Blend` mixes
/// two matrices: decomposed into translation, rotation, skew and scale, these mixed, the rotation the shorter way
/// round (`compiler::transform::blend_matrices`); one or the other, switching halfway, when one is singular (Blink's
/// fallback to discrete interpolation). Where the functions are known, `TransformSource::interpolate` is faithful and
/// this is not: a rotation of 360° is no rotation here, and the origin, folded into the matrices, moves on the way.
/// None only between two nones: while a transformation moves, the box keeps one, the identity included (document ABI
/// 43: a stacking context and a containing block, as Blink's `HasCurrentTransformRelatedAnimation` in
/// core/style/computed_style.h @158.0.8127.100).
pub fn interpolate_transform(from: &UiTransform, to: &UiTransform, p: f64) -> UiTransform {
    use crate::compiler::transform::{blend_matrices, CssTransform};
    if from.is_none() && to.is_none() {
        return UiTransform::default();
    }
    let a = if from.is_none() { UiTransform::IDENTITY } else { *from };
    let b = if to.is_none() { UiTransform::IDENTITY } else { *to };
    let css = |t: &UiTransform| CssTransform { a: t.a, b: t.b, c: t.c, d: t.d, e: t.e, f: t.f, ew: t.ew, fw: t.fw, eh: t.eh, fh: t.fh };
    match blend_matrices(&css(&a), &css(&b), p) {
        Some(m) => m.to_ui(),
        None if p < 0.5 => a,
        None => b,
    }
}

/// The animation-* lists of an element, from the shorthand (§3.10) or its longhands.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AnimationLists {
    pub names: Vec<String>,
    pub durations: Vec<String>,
    pub easings: Vec<String>,
    pub delays: Vec<String>,
    pub iterations: Vec<String>,
    pub directions: Vec<String>,
    pub fills: Vec<String>,
    pub states: Vec<String>,
}

/// One animation's timing: duration and delay (ms), easing, iterations, direction, fill, paused.
pub struct Timing {
    pub duration: f64,
    pub delay: f64,
    pub easing: Easing,
    pub iterations: f64,
    pub direction: Direction,
    pub fill: Fill,
    pub paused: bool,
}

impl AnimationLists {
    /// The shorthand's single animations, each part in its place; None when it is not valid.
    pub fn shorthand(value: &str) -> Option<AnimationLists> {
        let mut lists = AnimationLists::default();
        for single in top_level(value, ',') {
            let (mut name, mut duration, mut easing, mut delay, mut count, mut direction, mut fill, mut state): (
                Option<String>,
                Option<String>,
                Option<String>,
                Option<String>,
                Option<String>,
                Option<String>,
                Option<String>,
                Option<String>,
            ) = Default::default();
            for token in crate::compiler::words(single) {
                let t = token.to_lowercase();
                if token.starts_with(['"', '\'']) && name.is_none() {
                    name = Some(token.trim_matches(['"', '\'']).to_string());
                } else if let Some(seconds) = time(&t) {
                    // (No duration is negative: `-1s x` waits, and lasts no time.)
                    if duration.is_none() && seconds >= 0.0 {
                        duration = Some(t);
                    } else if delay.is_none() {
                        delay = Some(t);
                    } else {
                        return None;
                    }
                } else if t == "auto" && duration.is_none() {
                    duration = Some("0s".into());
                } else if easing.is_none() && Easing::parse(&t).is_some() {
                    easing = Some(t);
                } else if count.is_none() && (t == "infinite" || parse_double(&t).is_some_and(|n| n >= 0.0)) {
                    count = Some(t);
                } else if direction.is_none() && matches!(t.as_str(), "normal" | "reverse" | "alternate" | "alternate-reverse") {
                    direction = Some(t);
                } else if fill.is_none() && matches!(t.as_str(), "none" | "forwards" | "backwards" | "both") {
                    fill = Some(t);
                } else if state.is_none() && matches!(t.as_str(), "running" | "paused") {
                    state = Some(t);
                } else if name.is_none() {
                    name = Some(token.trim_matches(['"', '\'']).to_string());
                } else {
                    return None;
                }
            }
            lists.names.push(name.unwrap_or_else(|| "none".into()));
            lists.durations.push(duration.unwrap_or_else(|| "0s".into()));
            lists.easings.push(easing.unwrap_or_else(|| "ease".into()));
            lists.delays.push(delay.unwrap_or_else(|| "0s".into()));
            lists.iterations.push(count.unwrap_or_else(|| "1".into()));
            lists.directions.push(direction.unwrap_or_else(|| "normal".into()));
            lists.fills.push(fill.unwrap_or_else(|| "none".into()));
            lists.states.push(state.unwrap_or_else(|| "running".into()));
        }
        (!lists.names.is_empty()).then_some(lists)
    }

    /// The i-th animation's timing, the shorter lists repeated (§3).
    pub fn timing(&self, i: usize) -> Timing {
        fn at<'a>(list: &'a [String], i: usize, initial: &'a str) -> &'a str {
            if list.is_empty() { initial } else { &list[i % list.len()] }
        }
        let duration = time(at(&self.durations, i, "0s")).unwrap_or(0.0).max(0.0);
        let delay = time(at(&self.delays, i, "0s")).unwrap_or(0.0);
        let easing = Easing::parse(at(&self.easings, i, "ease")).unwrap_or_else(Easing::ease);
        let count = at(&self.iterations, i, "1");
        let iterations = if count == "infinite" { f64::INFINITY } else { parse_double(count).filter(|&n| n >= 0.0).unwrap_or(1.0) };
        let direction = match at(&self.directions, i, "normal") {
            "reverse" => Direction::Reverse,
            "alternate" => Direction::Alternate,
            "alternate-reverse" => Direction::AlternateReverse,
            _ => Direction::Normal,
        };
        let fill = match at(&self.fills, i, "none") {
            "forwards" => Fill::Forwards,
            "backwards" => Fill::Backwards,
            "both" => Fill::Both,
            _ => Fill::None,
        };
        Timing { duration, delay, easing, iterations, direction, fill, paused: at(&self.states, i, "running") == "paused" }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As Chromium 152 reads them (`CSSStyleDeclaration`).
    #[test]
    fn a_zero_without_its_unit_is_a_count_and_no_time() {
        let read = |value: &str| AnimationLists::shorthand(value).map(|l| (l.durations[0].clone(), l.delays[0].clone(), l.iterations[0].clone()));
        let told = |duration: &str, count: &str| Some((duration.to_string(), "0s".to_string(), count.to_string()));
        assert_eq!(read("a 1s 0"), told("1s", "0"));
        assert_eq!(read("a 0 0s"), told("0s", "0"));
        assert_eq!(read("a 0s both"), told("0s", "1"));
        assert_eq!(read("a 0s 0 0"), None);
        assert_eq!(time("0"), None);
        assert!(TransitionSpec::shorthand("color 0").is_none());
        assert!(TransitionSpec::shorthand("color 0 1s").is_none());
    }

    #[test]
    fn transitions_and_easings() {
        let (p, d, e, l) = TransitionSpec::shorthand("background-color .3s ease-in, transform 200ms").unwrap();
        assert_eq!(p, vec!["background-color", "transform"]);
        assert_eq!(d, vec![".3s", "200ms"]);
        assert_eq!((e[1].as_str(), l[0].as_str()), ("ease", "0s"));
        let specs = TransitionSpec::of(Some(&p), Some(&d), Some(&e), Some(&l)).unwrap();
        assert_eq!(specs[0].duration, 300.0);
        assert_eq!(Easing::parse("steps(4, jump-end)").unwrap().at(0.3), 0.25);
        assert!((Easing::ease().at(0.5) - 0.8024033877399112).abs() < 1e-6);
        assert_eq!(Easing::parse("linear(0, 0.25, 1)").unwrap().at(0.25), 0.125);
        assert_eq!(mix(0xFF0000FF, 0x0000FFFF, 0.5), 0x800080FF);
    }

    /// As Chromium 158 interpolates them (WPT css-grid `animation/grid-template-columns-interpolation`), in the grid
    /// strings' syntax; `css_tracks` as getComputedStyle writes a `calc()`.
    #[test]
    fn track_lists_interpolate_track_by_track() {
        let at = |a: &str, b: &str, p: f64| mix_tracks(a, b, p);
        assert_eq!(at("10px 20px 30px", "20px 30px 40px", 0.4).as_deref(), Some("14px 24px 34px"));
        assert_eq!(at("10px 20px 30px", "20px 30px 40px", -1.0).as_deref(), Some("0px 10px 20px"));
        assert_eq!(at("10px 20px 30px", "20% 30% 40px", 0.4).as_deref(), Some("calc(8% + 6px) calc(12% + 12px) 34px"));
        assert_eq!(css_tracks("calc(8% + 6px) calc(12% + 12px) 34px"), "calc(6px + 8%) calc(12px + 12%) 34px");
        assert_eq!(at("1fr 1fr 1fr", "2fr auto 2fr", 0.4).as_deref(), Some("1.4fr 1fr 1.4fr"));
        assert_eq!(at("1fr 1fr 1fr", "2fr auto 2fr", 0.6).as_deref(), Some("1.6fr auto 1.6fr"));
        assert_eq!(at("1fr [a b] 1fr [d] 1fr", "2fr [c] auto 2fr", 0.4).as_deref(), Some("1.4fr [a b] 1fr [d] 1.4fr"));
        assert_eq!(at("1fr [a b] 1fr [d] 1fr", "2fr [c] auto 2fr", 0.6).as_deref(), Some("1.6fr [c] auto 1.6fr"));
        assert_eq!(at("fit-content(10px) fit-content(20px)", "fit-content(20px) max-content", 0.4).as_deref(), Some("fit-content(14px) fit-content(20px)"));
        assert_eq!(at("minmax(10px, 1fr) minmax(20px, 2fr)", "minmax(20px, 2fr) minmax(30px, auto)", 0.4).as_deref(), Some("minmax(14px, 1.4fr) minmax(24px, 2fr)"));
        assert_eq!(at("minmax(10px, 1fr) minmax(20px, 2fr)", "minmax(20px, 2fr) minmax(30px, auto)", 0.6).as_deref(), Some("minmax(16px, 1.6fr) minmax(26px, auto)"));
        assert_eq!(at("10px 10px 10px", "1fr fit-content(20px) minmax(20px, 2fr)", 0.6).as_deref(), Some("1fr fit-content(20px) minmax(20px, 2fr)"));
        assert_eq!(at("1fr repeat(2, 2fr auto 30px) 1fr", "2fr repeat(2, 3fr 30px 40px) 2fr", 0.4).as_deref(), Some("1.4fr repeat(2, 2.4fr auto 34px) 1.4fr"));
        // A side menu opening, an accordion (`0fr` to `1fr`), an easing that overshoots (never below 0).
        assert_eq!(at("56px 1fr", "280px 1fr", 0.5).as_deref(), Some("168px 1fr"));
        assert_eq!(at("0fr", "1fr", 0.25).as_deref(), Some("0.25fr"));
        assert_eq!(at("0fr 10px", "1fr 20px", -0.5).as_deref(), Some("0fr 5px"));
        for (a, b) in [
            ("1fr 1fr 1fr", "2fr 2fr"),
            ("1fr 1fr 1fr", "none"),
            ("", "20px 30px"),
            ("1fr repeat(2, 2fr 30px) 1fr", "2fr repeat(2, 3fr 40px 50px) 2fr"),
            ("1fr repeat(2, 2fr 30px) 1fr", "2fr repeat(3, 3fr 40px) 2fr"),
            ("repeat(2, 2fr 30px)", "repeat(4, 40px)"),
            ("10px repeat(auto-fill, minmax(25px, 1fr)) 10px", "20px repeat(auto-fill, minmax(35px, auto)) 20px"),
        ] {
            assert_eq!(mix_tracks(a, b, 0.4), None, "{a} to {b}");
        }
    }

    #[test]
    fn animation_lists() {
        let l = AnimationLists::shorthand("spin 2s linear infinite").unwrap();
        let t = l.timing(0);
        assert_eq!((t.duration, t.iterations), (2000.0, f64::INFINITY));
        assert_eq!(l.names, vec!["spin"]);
    }
}
