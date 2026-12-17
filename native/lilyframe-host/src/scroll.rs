//! How far and how smoothly the wheel and the keyboard scroll: Chromium's by default (read from its source, measured on
//! Edge 158 by the C# host's LilyScrollBehavior), and the animation that eases a scroll to its target.

use std::time::Instant;

/// The wheel and keyboard behaviour; every number can be set.
#[derive(Debug, Clone, PartialEq)]
pub struct ScrollBehavior {
    /// Lines per wheel notch; `None`: the system's (Windows' WheelScrollLines, 3 elsewhere); -1: a page.
    pub lines_per_notch: Option<i32>,
    pub pixels_per_line: f64,
    /// A share of the window per notch instead of lines (percent-based scrolling).
    pub fraction_per_notch: Option<f64>,
    pub arrow_step: f64,
    pub page_fraction: f64,
    pub smooth_wheel: bool,
    pub smooth_keyboard: bool,
    pub longest_wheel: f64,
    pub shortest_wheel: f64,
    pub short_distance: f64,
    pub long_distance: f64,
    pub keyboard_duration: f64,
}

impl Default for ScrollBehavior {
    fn default() -> Self {
        Self::chromium()
    }
}

impl ScrollBehavior {
    pub fn chromium() -> Self {
        Self {
            lines_per_notch: None,
            pixels_per_line: 100.0 / 3.0,
            fraction_per_notch: None,
            arrow_step: 40.0,
            page_fraction: 0.875,
            smooth_wheel: true,
            smooth_keyboard: true,
            longest_wheel: 12.0 / 60.0,
            shortest_wheel: 6.0 / 60.0,
            short_distance: 120.0,
            long_distance: 480.0,
            keyboard_duration: 9.0 / 60.0,
        }
    }

    pub fn instant() -> Self {
        Self { smooth_wheel: false, smooth_keyboard: false, ..Self::chromium() }
    }

    /// `chromium`, `instant`, `<pixels per notch>` or `<percent of the window>%`.
    pub fn parse(text: &str) -> Option<Self> {
        let t = text.trim().to_ascii_lowercase();
        match t.as_str() {
            "chromium" | "chrome" | "edge" => Some(Self::chromium()),
            "instant" => Some(Self::instant()),
            _ if t.ends_with('%') => {
                let p: f64 = t[..t.len() - 1].parse().ok()?;
                (p > 0.0).then(|| Self { fraction_per_notch: Some(p / 100.0), ..Self::chromium() })
            }
            _ => {
                let px: f64 = t.parse().ok()?;
                (px > 0.0).then(|| Self { lines_per_notch: Some(1), pixels_per_line: px, ..Self::chromium() })
            }
        }
    }

    /// How far `notches` of the wheel scroll (positive: down) in a scroller `height` tall.
    pub fn wheel_delta(&self, notches: f64, height: f64) -> f64 {
        if let Some(f) = self.fraction_per_notch {
            return notches * f * height;
        }
        let lines = self.lines_per_notch.unwrap_or_else(system_lines_per_notch);
        if lines < 0 { notches * height } else { notches * lines as f64 * self.pixels_per_line }
    }

    /// How long a wheel scroll of `distance` takes: 0.2 s up to 120 px, down to 0.1 s from 480 px.
    pub fn wheel_duration(&self, distance: f64) -> f64 {
        let d = distance.abs();
        if d <= self.short_distance {
            return self.longest_wheel;
        }
        if d >= self.long_distance {
            return self.shortest_wheel;
        }
        self.longest_wheel
            + (d - self.short_distance) / (self.long_distance - self.short_distance) * (self.shortest_wheel - self.longest_wheel)
    }
}

/// Whether `notches` of the wheel are a precise scroll's (a precision touchpad, a free-spinning wheel) rather than whole
/// clicks: Windows gives those in fractions of WHEEL_DELTA (120), and Chromium marks such a wheel event
/// `has_precise_scrolling_deltas` and scrolls it at once, not animated. Animating each of a trackpad's 100+ small deltas a
/// second over 0.1–0.2 s left the page trailing the fingers, then gliding on after they stopped.
pub fn precise_notches(notches: f64) -> bool {
    let delta = (notches * 120.0).round();
    delta != 0.0 && delta % 120.0 != 0.0
}

/// Windows' lines per wheel notch (`SPI_GETWHEELSCROLLLINES`, -1 for a page), 3 elsewhere.
pub fn system_lines_per_notch() -> i32 {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn SystemParametersInfoW(action: u32, param: u32, value: *mut core::ffi::c_void, ini: u32) -> i32;
        }
        const SPI_GETWHEELSCROLLLINES: u32 = 0x0068;
        let mut lines: u32 = 3;
        // SAFETY: the out parameter is a valid u32.
        if unsafe { SystemParametersInfoW(SPI_GETWHEELSCROLLLINES, 0, (&mut lines as *mut u32).cast(), 0) } != 0 {
            return if lines == u32::MAX {
                -1
            } else if lines > 0 {
                lines as i32
            } else {
                3
            };
        }
        3
    }
    #[cfg(not(windows))]
    {
        3
    }
}

/// A scroll easing from where it is to a target: cubic-bezier(0.42, 0, 0.58, 1) from rest, or a Hermite curve that
/// keeps the speed of the motion it replaces (a notch that follows another).
#[derive(Debug, Clone)]
pub struct ScrollAnimation {
    from: f64,
    to: f64,
    speed: f64,
    duration: f64,
    start: Instant,
    pub running: bool,
}

impl Default for ScrollAnimation {
    fn default() -> Self {
        Self { from: 0.0, to: 0.0, speed: 0.0, duration: 1.0, start: Instant::now(), running: false }
    }
}

impl ScrollAnimation {
    pub fn target(&self) -> f64 {
        self.to
    }

    pub fn start(&mut self, from: f64, to: f64, duration: f64) {
        let speed = if self.running { self.speed_now() } else { 0.0 };
        *self = Self { from, to, speed, duration: duration.max(1e-3), start: Instant::now(), running: true };
    }

    pub fn stop(&mut self) {
        self.running = false;
    }

    pub fn position(&mut self) -> f64 {
        if !self.running {
            return self.to;
        }
        let t = self.start.elapsed().as_secs_f64() / self.duration;
        if t >= 1.0 {
            self.running = false;
            return self.to;
        }
        self.at(t)
    }

    fn at(&self, t: f64) -> f64 {
        if self.speed == 0.0 {
            return self.from + (self.to - self.from) * ease_in_out(t);
        }
        let (t2, t3) = (t * t, t * t * t);
        (2.0 * t3 - 3.0 * t2 + 1.0) * self.from
            + (t3 - 2.0 * t2 + t) * self.speed * self.duration
            + (-2.0 * t3 + 3.0 * t2) * self.to
    }

    fn speed_now(&self) -> f64 {
        let t = (self.start.elapsed().as_secs_f64() / self.duration).clamp(0.0, 1.0);
        const H: f64 = 1e-3;
        let (a, b) = (self.at((t - H).max(0.0)), self.at((t + H).min(1.0)));
        (b - a) / (((t + H).min(1.0) - (t - H).max(0.0)) * self.duration)
    }
}

/// cubic-bezier(0.42, 0, 0.58, 1) at `x`: x(s) = x solved by Newton's method, then y(s).
pub fn ease_in_out(x: f64) -> f64 {
    const X1: f64 = 0.42;
    const X2: f64 = 0.58;
    let mut s = x;
    for _ in 0..8 {
        let xs = 3.0 * (1.0 - s) * (1.0 - s) * s * X1 + 3.0 * (1.0 - s) * s * s * X2 + s * s * s - x;
        let dx = 3.0 * (1.0 - s) * (1.0 - s) * X1 + 6.0 * (1.0 - s) * s * (X2 - X1) + 3.0 * s * s * (1.0 - X2);
        if dx.abs() < 1e-9 {
            break;
        }
        s = (s - xs / dx).clamp(0.0, 1.0);
    }
    3.0 * (1.0 - s) * s * s + s * s * s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chromium_numbers() {
        let b = ScrollBehavior { lines_per_notch: Some(3), ..ScrollBehavior::chromium() };
        assert!((b.wheel_delta(1.0, 800.0) - 100.0).abs() < 1e-9);
        assert_eq!(b.wheel_duration(100.0), 0.2);
        assert_eq!(b.wheel_duration(500.0), 0.1);
        assert!((b.wheel_duration(300.0) - 0.15).abs() < 1e-9);
        let page = ScrollBehavior { lines_per_notch: Some(-1), ..ScrollBehavior::chromium() };
        assert_eq!(page.wheel_delta(1.0, 800.0), 800.0);
        assert_eq!(ScrollBehavior::parse("60").unwrap().wheel_delta(2.0, 0.0), 120.0);
        // Whole clicks of the wheel ease; a trackpad's fractions of WHEEL_DELTA (and a sum of them) do not.
        assert!(!super::precise_notches(1.0) && !super::precise_notches(-2.0) && !super::precise_notches(0.0));
        assert!(super::precise_notches(3.0 / 120.0) && super::precise_notches(-30.0 / 120.0) && super::precise_notches(1.25));
        assert_eq!(ScrollBehavior::parse("12.5%").unwrap().wheel_delta(1.0, 800.0), 100.0);
    }

    #[test]
    fn easing_ends_and_middle() {
        assert!(ease_in_out(0.0).abs() < 1e-9);
        assert!((ease_in_out(1.0) - 1.0).abs() < 1e-9);
        assert!((ease_in_out(0.5) - 0.5).abs() < 1e-6);
        assert!(ease_in_out(0.25) < 0.25);
    }
}

/// How far a band pulled `raw` pixels past an end shows, in a scroller `extent` tall: AppKit's resistance (as WebKit
/// reproduces it), (1 - 1 / (|raw| * 0.55 / extent + 1)) * extent, with raw's sign. It never reaches the extent.
pub fn rubber_band(raw: f32, extent: f32) -> f32 {
    if extent <= 0.0 || raw == 0.0 {
        return 0.0;
    }
    ((1.0 - 1.0 / (raw.abs() * 0.55 / extent + 1.0)) * extent).copysign(raw)
}

/// The pull a band showing `shown` pixels past an end stands for (`rubber_band`'s inverse): fingers that grab a band on
/// its way back carry on from where it is.
pub fn rubber_band_pull(shown: f32, extent: f32) -> f32 {
    if extent <= 0.0 || shown == 0.0 {
        return 0.0;
    }
    let s = (shown.abs() / extent).min(0.999);
    (extent / 0.55 * (1.0 / (1.0 - s) - 1.0)).copysign(shown)
}

/// A band springing back to rest as macOS returns it: critically damped, x(t) = (x0 + (v0 + w x0) t) e^(-w t), from where
/// it is (`from`, pixels past the end) and at the speed it had (`velocity`, pixels a second: a momentum that reached
/// the end overshoots, then comes back).
#[derive(Debug, Clone, Copy)]
pub struct Bounce {
    pub from: f32,
    pub velocity: f32,
    pub started: Instant,
}

impl Bounce {
    /// The spring's angular frequency: back within about 0.4 s, as AppKit's.
    pub const OMEGA: f32 = 12.0;

    /// How far past the end the band is at `now`; `None` once it is back at rest.
    pub fn at(&self, now: Instant) -> Option<f32> {
        let t = now.saturating_duration_since(self.started).as_secs_f32();
        let x = (self.from + (self.velocity + Self::OMEGA * self.from) * t) * (-Self::OMEGA * t).exp();
        if t * Self::OMEGA > 1.5 && x.abs() < 0.25 { None } else { Some(x) }
    }
}

#[cfg(test)]
mod band_tests {
    use super::*;

    #[test]
    fn the_band_resists_from_the_start_more_and_more_and_never_reaches_the_extent() {
        // AppKit's slope is 0.55 at the end itself, then less and less.
        let (a, b, c) = (rubber_band(10.0, 600.0), rubber_band(100.0, 600.0), rubber_band(10_000.0, 600.0));
        assert!(a > 5.0 && a < 5.5, "{a}");
        assert!(b > 45.0 && b < 55.0, "{b}");
        assert!(c > 500.0 && c < 600.0, "{c}");
        assert_eq!(rubber_band(-100.0, 600.0), -b);
        assert_eq!(rubber_band(5.0, 0.0), 0.0);
        // The fingers' 300 px past the top of an 852 px window (Wikipedia's held capture): 138 px shown.
        let shown = rubber_band(-300.0, 852.0);
        assert!(shown < -137.5 && shown > -139.0, "{shown}");
    }

    #[test]
    fn a_pull_comes_back_from_what_the_band_shows() {
        for raw in [-250.0f32, -3.0, 0.5, 40.0, 900.0] {
            let back = rubber_band_pull(rubber_band(raw, 700.0), 700.0);
            assert!((back - raw).abs() < raw.abs() * 1e-3 + 1e-3, "{raw} -> {back}");
        }
    }

    #[test]
    fn a_band_let_go_comes_back_to_rest_and_a_momentum_overshoots_first() {
        let t0 = Instant::now();
        let let_go = Bounce { from: -60.0, velocity: 0.0, started: t0 };
        assert_eq!(let_go.at(t0), Some(-60.0));
        let later = let_go.at(t0 + std::time::Duration::from_millis(100)).unwrap();
        assert!(later > -60.0 && later < 0.0, "{later}");
        assert_eq!(let_go.at(t0 + std::time::Duration::from_millis(700)), None);
        let thrown = Bounce { from: 0.0, velocity: 3000.0, started: t0 };
        let peak = thrown.at(t0 + std::time::Duration::from_secs_f32(1.0 / Bounce::OMEGA)).unwrap();
        assert!(peak > 50.0 && peak < 150.0, "{peak}");
        assert_eq!(thrown.at(t0 + std::time::Duration::from_millis(900)), None);
    }
}
