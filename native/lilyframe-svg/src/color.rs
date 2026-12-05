//! CSS colours as Chromium computes them for display: the reader the HTML/CSS compiler reads a page's with
//! (native/lilyframe-css-color), so that an SVG's colours read exactly as the page's. Read with no bound on how deep
//! colours and their math nest (`Limits::NONE`), as this engine has always read them.

use lilyframe_css_color::Limits;

const BLACK: u32 = 0x0000_00FF;

/// A CSS colour (lower case) as straight 0xRRGGBBAA, currentcolor black; None when it is not one.
pub fn parse_color(value: &str) -> Option<u32> {
    try_color(value).map(|c| c.unwrap_or(BLACK))
}

/// A CSS colour (lower case) as straight 0xRRGGBBAA: a named or system colour, hex, and every CSS Color 4 and 5
/// function; Some(None) for currentcolor.
pub fn try_color(value: &str) -> Option<Option<u32>> {
    lilyframe_css_color::try_color(value, Limits::NONE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours() {
        assert_eq!(parse_color("currentcolor"), Some(BLACK));
        assert_eq!(parse_color("color-mix(in srgb, red, blue)"), Some(0x800080FF));
        assert_eq!(try_color("#11223380"), Some(Some(0x11223380)));
        // As deep as it nests: past the compiler's bounds too.
        let deep = format!("rgb({}255{} 0 0)", "(".repeat(150), ")".repeat(150));
        assert_eq!(parse_color(&deep), Some(0xFF0000FF));
        assert_eq!(parse_color("nope"), None);
    }
}
