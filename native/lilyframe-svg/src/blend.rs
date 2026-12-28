//! `mix-blend-mode` within a drawing (Compositing 1 §10): the colour a pixel is drawn with, from its own and the one under it.

/// A mode but `normal`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Mode {
    Multiply,
    Screen,
    Overlay,
    Darken,
    Lighten,
    ColorDodge,
    ColorBurn,
    HardLight,
    SoftLight,
    Difference,
    Exclusion,
    Hue,
    Saturation,
    Color,
    Luminosity,
    PlusLighter,
}

impl Mode {
    pub fn of(name: &str) -> Option<Mode> {
        Some(match name.trim() {
            "multiply" => Mode::Multiply,
            "screen" => Mode::Screen,
            "overlay" => Mode::Overlay,
            "darken" => Mode::Darken,
            "lighten" => Mode::Lighten,
            "color-dodge" => Mode::ColorDodge,
            "color-burn" => Mode::ColorBurn,
            "hard-light" => Mode::HardLight,
            "soft-light" => Mode::SoftLight,
            "difference" => Mode::Difference,
            "exclusion" => Mode::Exclusion,
            "hue" => Mode::Hue,
            "saturation" => Mode::Saturation,
            "color" => Mode::Color,
            "luminosity" => Mode::Luminosity,
            "plus-lighter" => Mode::PlusLighter,
            _ => return None,
        })
    }

    /// The colour `over` (0..255) is drawn with over the pixel `under`: mixed as far as that one is opaque.
    pub fn mixed(self, over: [f64; 3], under: &[u8]) -> [f64; 3] {
        let below = f64::from(under[3]) / 255.0;
        let (s, b) = (over.map(|v| v / 255.0), [0, 1, 2].map(|k| f64::from(under[k]) / 255.0));
        let mixed = match self {
            Mode::Hue => with_luminosity(with_saturation(s, saturation(b)), luminosity(b)),
            Mode::Saturation => with_luminosity(with_saturation(b, saturation(s)), luminosity(b)),
            Mode::Color => with_luminosity(s, luminosity(b)),
            Mode::Luminosity => with_luminosity(b, luminosity(s)),
            _ => [0, 1, 2].map(|k| self.channel(s[k], b[k])),
        };
        [0, 1, 2].map(|k| ((1.0 - below) * s[k] + below * mixed[k]) * 255.0)
    }

    fn channel(self, s: f64, b: f64) -> f64 {
        let screen = |s: f64, b: f64| s + b - s * b;
        let hard = |s: f64, b: f64| if s <= 0.5 { 2.0 * s * b } else { screen(2.0 * s - 1.0, b) };
        match self {
            Mode::Multiply => s * b,
            Mode::Screen => screen(s, b),
            Mode::Overlay => hard(b, s),
            Mode::Darken => s.min(b),
            Mode::Lighten => s.max(b),
            Mode::ColorDodge if b <= 0.0 => 0.0,
            Mode::ColorDodge if s >= 1.0 => 1.0,
            Mode::ColorDodge => (b / (1.0 - s)).min(1.0),
            Mode::ColorBurn if b >= 1.0 => 1.0,
            Mode::ColorBurn if s <= 0.0 => 0.0,
            Mode::ColorBurn => 1.0 - ((1.0 - b) / s).min(1.0),
            Mode::HardLight => hard(s, b),
            Mode::SoftLight if s <= 0.5 => b - (1.0 - 2.0 * s) * b * (1.0 - b),
            Mode::SoftLight => {
                let d = if b <= 0.25 { ((16.0 * b - 12.0) * b + 4.0) * b } else { b.sqrt() };
                b + (2.0 * s - 1.0) * (d - b)
            }
            Mode::Difference => (s - b).abs(),
            Mode::Exclusion => s + b - 2.0 * s * b,
            Mode::PlusLighter => (s + b).min(1.0),
            _ => s,
        }
    }
}

fn luminosity(c: [f64; 3]) -> f64 {
    0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]
}

fn saturation(c: [f64; 3]) -> f64 {
    c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2])
}

fn with_luminosity(c: [f64; 3], wanted: f64) -> [f64; 3] {
    let by = wanted - luminosity(c);
    let c = c.map(|v| v + by);
    let (l, least, most) = (luminosity(c), c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2]));
    let c = if least < 0.0 { c.map(|v| l + (v - l) * l / (l - least)) } else { c };
    if most > 1.0 { c.map(|v| l + (v - l) * (1.0 - l) / (most - l)) } else { c }
}

fn with_saturation(c: [f64; 3], wanted: f64) -> [f64; 3] {
    let (least, across) = (c[0].min(c[1]).min(c[2]), saturation(c));
    if across > 0.0 { c.map(|v| (v - least) * wanted / across) } else { [0.0; 3] }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_mix_as_compositing_says() {
        let mixed = |mode: &str, over: [f64; 3], under: [u8; 4]| Mode::of(mode).unwrap().mixed(over, &under).map(|v| v.round() as i32);
        assert_eq!(mixed("multiply", [255.0, 128.0, 0.0], [255, 255, 0, 255]), [255, 128, 0]);
        assert_eq!(mixed("screen", [128.0, 0.0, 0.0], [128, 64, 0, 255]), [192, 64, 0]);
        assert_eq!(mixed("difference", [255.0, 255.0, 255.0], [255, 0, 100, 255]), [0, 255, 155]);
        // (Over nothing, itself.)
        assert_eq!(mixed("multiply", [200.0, 100.0, 50.0], [0, 0, 0, 0]), [200, 100, 50]);
        assert_eq!(mixed("luminosity", [128.0, 128.0, 128.0], [255, 0, 0, 255])[0] > 128, true);
        assert!(Mode::of("normal").is_none());
    }
}
