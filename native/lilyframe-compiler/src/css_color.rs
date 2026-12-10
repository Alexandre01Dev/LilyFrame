//! CSS Color 4 and 5's functions as Chromium computes them for display, ported from the C# `Css/CssColor.cs`: the
//! reader shared with the SVG engine (native/lilyframe-css-color), read here within the compiler's bounds (`LIMITS`).

pub use lilyframe_css_color::{Limits, Named, Rgb, pack};

/// How many colours nest in one another (color-mix(), the relative syntax's origin): a colour inside 99
/// others is read, inside 100 it is not a colour. Blink has no bound of its own (ConsumeColor recurses: Edge 158 reads
/// 3,000 nested color-mix() and its renderer dies at 10,000); this is its bound on math (`values::MAX_MATH_DEPTH`), past
/// any page, so that a page nesting a million is read on a stack of 1 MiB (audit of 2026-11-25, C1).
pub const MAX_COLOR_DEPTH: usize = crate::values::MAX_MATH_DEPTH;

/// The compiler's bounds: `MAX_COLOR_DEPTH` colours, a channel's math no deeper than Blink reads CSS math
/// (`values::MAX_MATH_DEPTH`, the same parser in Blink for a channel as for a length).
pub const LIMITS: Limits = Limits { colors: MAX_COLOR_DEPTH, math: crate::values::MAX_MATH_DEPTH };

/// `value` (lower case) as sRGB; `named` resolves a named or system colour, hex and the keywords (straight
/// 0xRRGGBBAA). None for what is not a colour or what needs the element (currentcolor inside a function), or for one
/// nested past `LIMITS`.
pub fn try_parse(value: &str, named: Named) -> Option<Rgb> {
    lilyframe_css_color::try_parse(value, named, LIMITS)
}

/// `value` (lower case) as straight 0xRRGGBBAA, within the compiler's bounds; None for what is not a colour, or for
/// currentcolor (which takes the element's: lilyframe-host's svg_motion.rs has the svg's already written in).
pub fn color(value: &str) -> Option<u32> {
    lilyframe_css_color::try_color(value, LIMITS).flatten()
}
