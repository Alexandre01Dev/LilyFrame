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
