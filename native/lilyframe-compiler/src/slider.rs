//! A slider's numbers (HTML's `input type=range`): its range, its steps, the values they allow, and what a key or a place
//! on its track makes of its value, as Blink's `StepRange` and `RangeInputType` have them. The page's DOM has the same
//! rules for its scripts (`lilyframe-jsbridge/src/dom/js/03-html.js`, `sliderOf`): the tests of both hold what
//! Chromium 152 answers.

/// A slider's range and steps, as its attributes give them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slider {
    pub min: f64,
    pub max: f64,
    /// 0 for any value (`step=any`).
    pub step: f64,
    /// Where its steps start from: its least value, else the value it was given.
    pub base: f64,
}

/// What a key asks of a slider's value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Less,
    More,
    /// A tenth of the range, or a step where it is longer.
    MuchLess,
    MuchMore,
    Least,
    Most,
}

/// HTML's valid floating-point number (no space around it, no `+`, digits after its point); None for anything else.
pub fn number(text: &str) -> Option<f64> {
    let digits = |s: &str| s.bytes().all(|c| c.is_ascii_digit());
    let (mantissa, exponent) = text.split_once(['e', 'E']).map_or((text, None), |(m, e)| (m, Some(e)));
    let unsigned = mantissa.strip_prefix('-').unwrap_or(mantissa);
    let (whole, part) = unsigned.split_once('.').map_or((unsigned, None), |(w, p)| (w, Some(p)));
    let written = digits(whole) && part.map_or(!whole.is_empty(), |p| !p.is_empty() && digits(p));
    let raised = exponent.map_or(Some(""), |e| Some(e.strip_prefix(['-', '+']).unwrap_or(e)).filter(|e| !e.is_empty()));
    // (Added to 0, -0 is 0.)
    (written && raised.is_some_and(digits)).then(|| text.parse().ok()).flatten().filter(|n: &f64| n.is_finite()).map(|n| n + 0.0)
}

/// A value as the control's own text has it (JavaScript's number to string).
pub fn text(v: f64) -> String {
    if v == 0.0 || (1e-6..1e21).contains(&v.abs()) {
        return format!("{v}");
    }
    let t = format!("{v:e}");
    if t.contains("e-") { t } else { t.replace('e', "e+") }
}

/// How many decimals a number is written with.
fn decimals(v: f64) -> usize {
    format!("{v}").split_once('.').map_or(0, |(_, d)| d.len())
}

impl Slider {
    /// The slider whose attributes `attribute` reads.
    pub fn of<'a>(attribute: impl Fn(&str) -> Option<&'a str>) -> Slider {
        let given = |name: &str| attribute(name).and_then(number);
        let least = given("min");
        let min = least.unwrap_or(0.0);
        let step = match attribute("step") {
            Some(s) if s.eq_ignore_ascii_case("any") => 0.0,
            Some(s) => number(s).filter(|&n| n > 0.0).unwrap_or(1.0),
            None => 1.0,
        };
        Slider { min, max: given("max").unwrap_or(100.0).max(min), step, base: least.or_else(|| given("value")).unwrap_or(0.0) }
    }

    /// `v` with no more decimals than its steps have (0.1 three times is 0.3).
    fn tidy(&self, v: f64) -> f64 {
        let places = decimals(self.step).max(decimals(self.base));
        if v.abs() < 1e21 { format!("{v:.places$}").parse().unwrap_or(v) } else { v }
    }

    /// The value nearest to `v` in the range and on the steps; in the range alone when no step falls there.
    pub fn clamp(&self, v: f64) -> f64 {
        let held = v.min(self.max).max(self.min);
        if self.step == 0.0 {
            // (Blink writes a number with 15 digits.)
            return format!("{held:.14e}").parse().unwrap_or(held);
        }
        // (Halfway goes away from the steps' start, whatever the last bit of the division says.)
        let n = (held - self.base) / self.step;
        let n = (n.abs() + 1e-12 * n.abs().max(1.0)).round().copysign(n);
        let on = self.tidy(self.base + n * self.step);
        let on = if on > self.max {
            self.tidy(on - self.step)
        } else if on < self.min {
            self.tidy(on + self.step)
        } else {
            on
        };
        if on < self.min || on > self.max { held } else { on }
    }

    /// The value its text gives: the middle of the range for one that is no number.
    pub fn value(&self, text: Option<&str>) -> f64 {
        self.clamp(text.and_then(number).unwrap_or(self.min + (self.max - self.min) / 2.0))
    }

    /// The value `fraction` of the way from its least to its most.
    pub fn at(&self, fraction: f64) -> f64 {
        self.clamp(self.min + (self.max - self.min) * fraction.clamp(0.0, 1.0))
    }

    /// What a key makes of `value`.
    pub fn moved(&self, value: f64, by: Move) -> f64 {
        let range = self.max - self.min;
        let step = if self.step == 0.0 { range / 100.0 } else { self.step };
        let far = (range / 10.0).max(step);
        self.clamp(match by {
            Move::Less => value - step,
            Move::More => value + step,
            Move::MuchLess => value - far,
            Move::MuchMore => value + far,
            Move::Least => self.min,
            Move::Most => self.max,
        })
    }
}
