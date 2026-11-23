//! What moves over time (the C# `LilyTransitions.cs` and `LilyAnimations.cs`, their compiled part): an element's
//! transitions (CSS Transitions 1) from its `transition-*` lists, timing functions (CSS Easing 1), and its animations
//! (CSS Animations 1) with their keyframes as the element's values. The runners that play them are the host's
//! (`lilyframe_host::motion`).

use crate::number::parse_double;
use crate::ui::UiTransform;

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
            let duration = time(&durations[i % durations.len()]).unwrap_or(0.0);
            let delay = time(&delays[i % delays.len()]).unwrap_or(0.0);
            // A transition that ends as it starts changes nothing (its value is applied at once, §3).
            if duration <= 0.0 || property == "none" {
                continue;
            }
            let easing = Easing::parse(&easings[i % easings.len()]).unwrap_or_else(Easing::ease);
            specs.get_or_insert_with(Vec::new).push(TransitionSpec { property: property.clone(), duration, delay, easing });
        }
        specs
    }

    /// The `transition` shorthand's single transitions as the four longhand lists (§2.5); None when it is not valid.
    #[allow(clippy::type_complexity)]
    pub fn shorthand(value: &str) -> Option<(Vec<String>, Vec<String>, Vec<String>, Vec<String>)> {
        let (mut properties, mut durations, mut easings, mut delays) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for single in top_level(value, ',') {
            let (mut property, mut duration, mut easing, mut delay): (Option<&str>, Option<&str>, Option<&str>, Option<&str>) =
                (None, None, None, None);
            for token in top_level(single, ' ') {
                if time(token).is_some() {
                    if duration.is_none() {
                        duration = Some(token);
                    } else if delay.is_none() {
                        delay = Some(token);
                    } else {
                        return None;
                    }
                } else if Easing::parse(token).is_some() && easing.is_none() {
                    easing = Some(token);
                } else if matches!(token, "normal" | "allow-discrete") {
                    continue;
                } else if property.is_none() && is_ident(token) {
                    property = Some(token);
                } else {
                    return None;
                }
            }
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

    /// Whether this transition is for a CSS property (by its name, or `all`).
    pub fn covers(&self, property: &str) -> bool {
        self.property == "all" || self.property == property
    }
}

/// A comma-separated longhand list (its items trimmed), parentheses kept whole.
pub fn list(value: &str) -> Vec<String> {
    top_level(value, ',').into_iter().map(str::to_string).collect()
}

fn is_ident(token: &str) -> bool {
    token.chars().next().is_some_and(|c| c.is_alphabetic() || c == '-' || c == '_')
}

/// A CSS time in milliseconds (`s` or `ms`); None when it is not one.
pub fn time(value: &str) -> Option<f64> {
    let value = value.trim().to_lowercase();
    if let Some(ms) = value.strip_suffix("ms").and_then(number) {
        return Some(ms);
    }
    if let Some(s) = value.strip_suffix('s').and_then(number) {
        return Some(s * 1000.0);
    }
    (value == "0").then_some(0.0)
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
            "linear" if args.len() >= 2 => linear_from(&args),
            _ => None,
        }
    }

    pub fn at(&self, input: f64) -> f64 {
        match self {
            Easing::CubicBezier(x1, y1, x2, y2) => {
                let (x1, y1, x2, y2) = (*x1, *y1, *x2, *y2);
                if input <= 0.0 {
                    return if x1 > 0.0 { y1 / x1 * input } else { 0.0 };
                }
                if input >= 1.0 {
                    return 1.0;
                }
                let t = solve_x(x1, x2, input);
                sample(y1, y2, t)
            }
            Easing::Steps(count, position) => {
                let count = *count;
                let mut current = (input * count as f64).floor();
                if matches!(position, StepPosition::JumpStart | StepPosition::JumpBoth) {
                    current += 1.0;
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
            Easing::Linear(points) => {
                if points.len() < 2 {
                    return input;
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
        }
    }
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
    Some(Easing::Linear(points.into_iter().map(|(x, y)| (x.unwrap_or(0.0), y)).collect()))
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
}

/// The fields a CSS property animates.
pub fn fields_of(property: &str) -> u32 {
    match property {
        "background-color" | "background" => field::RGBA,
        "border-color" | "border" | "border-top-color" | "border-right-color" | "border-bottom-color" | "border-left-color" | "border-top"
        | "border-right" | "border-bottom" | "border-left" => field::BORDER_RGBA,
        "color" => field::TEXT_RGBA,
        "transform" | "translate" | "rotate" | "scale" | "-webkit-transform" => field::TRANSFORM,
        "opacity" => field::OPACITY,
        _ => field::NONE,
    }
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
}

impl Animation {
    /// Where the animation is `time` milliseconds after it started: the directed progress through its keyframes (0 to
    /// 1), or None when it has no effect then (before its delay, after its end, without a fill there).
    pub fn progress(&self, time: f64) -> Option<f64> {
        let active = time - self.delay;
        let total = if self.iterations == f64::INFINITY { f64::INFINITY } else { self.duration * self.iterations };
        let (overall, iteration);
        if active < 0.0 {
            if !matches!(self.fill, Fill::Backwards | Fill::Both) {
                return None;
            }
            (overall, iteration) = (0.0, 0.0);
        } else if active >= total {
            if !matches!(self.fill, Fill::Forwards | Fill::Both) {
                return None;
            }
            // The end of its last iteration: a whole count ends at 1 of the last, a fraction where it stops (§4.3).
            let overall = self.iterations;
            let iteration =
                if self.iterations > 0.0 && self.iterations == self.iterations.floor() { self.iterations - 1.0 } else { self.iterations.floor() };
            let fraction = overall - iteration;
            return Some(self.directed(iteration, if self.iterations == 0.0 { 0.0 } else if fraction == 0.0 { 1.0 } else { fraction }));
        } else {
            overall = if self.duration <= 0.0 { 0.0 } else { active / self.duration };
            iteration = overall.floor();
        }
        Some(self.directed(iteration, overall - iteration))
    }

    fn directed(&self, iteration: f64, progress: f64) -> f64 {
        let odd = (iteration as i64) & 1 == 1;
        let reversed = match self.direction {
            Direction::Reverse => true,
            Direction::Alternate => odd,
            Direction::AlternateReverse => !odd,
            Direction::Normal => false,
        };
        if reversed { 1.0 - progress } else { progress }
    }

    /// The values at a directed progress: between the keyframes around it, eased by the earlier one's timing function.
    pub fn at(&self, progress: f64) -> Keyframe {
        let f = &self.frames;
        if progress <= f[0].offset {
            return f[0].clone();
        }
        for i in 1..f.len() {
            if progress <= f[i].offset || i == f.len() - 1 {
                let (a, b) = (&f[i - 1], &f[i]);
                let span = b.offset - a.offset;
                let p = if span <= 0.0 { 1.0 } else { ((progress - a.offset) / span).clamp(0.0, 1.0) };
                let e = a.easing.at(p);
                return Keyframe {
                    offset: progress,
                    rgba: mix(a.rgba, b.rgba, e),
                    border_rgba: mix(a.border_rgba, b.border_rgba, e),
                    text_rgba: mix(a.text_rgba, b.text_rgba, e),
                    transform: interpolate_transform(&a.transform, &b.transform, e),
                    opacity: a.opacity + (b.opacity - a.opacity) * e,
                    easing: a.easing.clone(),
                };
            }
        }
        f[f.len() - 1].clone()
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
        ((f + (t - f) * p) / a).round_ties_even().clamp(0.0, 255.0) as u32
    };
    (channel(24) << 24) | (channel(16) << 16) | (channel(8) << 8) | (a * 255.0).round_ties_even().clamp(0.0, 255.0) as u32
}

/// Between two transformations, number by number (none as the identity); the identity comes back as none.
pub fn interpolate_transform(from: &UiTransform, to: &UiTransform, p: f64) -> UiTransform {
    let a = if from.is_none() { UiTransform::IDENTITY } else { *from };
    let b = if to.is_none() { UiTransform::IDENTITY } else { *to };
    let l = |x: f64, y: f64| x + (y - x) * p;
    let t = UiTransform::new(l(a.a, b.a), l(a.b, b.b), l(a.c, b.c), l(a.d, b.d), l(a.e, b.e), l(a.f, b.f), l(a.ew, b.ew), l(a.fw, b.fw), l(a.eh, b.eh), l(a.fh, b.fh));
    if t == UiTransform::IDENTITY { UiTransform::default() } else { t }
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
            for token in top_level(single, ' ') {
                let t = token.to_lowercase();
                if time(&t).is_some() {
                    if duration.is_none() {
                        duration = Some(t);
                    } else if delay.is_none() {
                        delay = Some(t);
                    } else {
                        return None;
                    }
                } else if easing.is_none() && Easing::parse(&t).is_some() {
                    easing = Some(t);
                } else if count.is_none() && (t == "infinite" || parse_double(&t).is_some_and(|n| n >= 0.0)) {
                    count = Some(t);
                } else if direction.is_none() && matches!(t.as_str(), "normal" | "reverse" | "alternate" | "alternate-reverse") {
                    direction = Some(t);
                } else if fill.is_none() && (matches!(t.as_str(), "forwards" | "backwards" | "both") || (t == "none" && name.is_some())) {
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
        let duration = time(at(&self.durations, i, "0s")).unwrap_or(0.0);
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

    #[test]
    fn animation_lists() {
        let l = AnimationLists::shorthand("spin 2s linear infinite").unwrap();
        let t = l.timing(0);
        assert_eq!((t.duration, t.iterations), (2000.0, f64::INFINITY));
        assert_eq!(l.names, vec!["spin"]);
    }
}
