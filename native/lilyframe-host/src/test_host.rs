//! The hosts of the unit tests that lay pages out and draw them: every texture made (1), no image, no clipboard; glyphs
//! of 8 by 11 (texture 7) for every character but the space (`FakeHost`), or none (`Glyphless`). The integration tests
//! have the same two in `tests/support/`.

use crate::draw::Rect;
use crate::scrollbar::Textures;
use crate::view::{Glyph, Host, ImageTexture};

#[derive(Default)]
pub(crate) struct FakeHost;

impl Textures for FakeHost {
    fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        1
    }
}

impl Host for FakeHost {
    fn glyph(&mut self, _: &str, _: f32, codepoint: u32) -> Option<Glyph> {
        (codepoint != ' ' as u32).then_some(Glyph {
            texture: 7,
            width: 8.0,
            height: 11.0,
            bearing_x: 0.0,
            bearing_y: 11.0,
            uv: Rect::new(0.0, 0.0, 1.0, 1.0),
        })
    }
    fn image(&mut self, _: &str, _: Option<(f32, f32, f32)>, _: (f32, f32)) -> Option<ImageTexture> {
        None
    }
    fn image_size(&self, _: &str) -> Option<(u32, u32)> {
        None
    }
    fn has_image(&self, _: &str) -> bool {
        false
    }
    fn is_svg(&self, _: &str) -> bool {
        false
    }
    fn clipboard_set(&mut self, _: &str) {}
    fn clipboard_get(&mut self) -> Option<String> {
        None
    }
}

pub(crate) struct Glyphless;

thread_local! {
    /// The time `Glyphless` was last given for the svgs' animations.
    pub(crate) static SVG_TIME: std::cell::Cell<f64> = const { std::cell::Cell::new(-1.0) };
}

impl Textures for Glyphless {
    fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        1
    }
}

impl Host for Glyphless {
    fn svg_motion_time(&mut self, time: f64) {
        SVG_TIME.set(time);
    }
    fn glyph(&mut self, _: &str, _: f32, _: u32) -> Option<Glyph> {
        None
    }
    fn image(&mut self, _: &str, _: Option<(f32, f32, f32)>, _: (f32, f32)) -> Option<ImageTexture> {
        None
    }
    fn image_size(&self, _: &str) -> Option<(u32, u32)> {
        None
    }
    fn has_image(&self, _: &str) -> bool {
        false
    }
    fn is_svg(&self, _: &str) -> bool {
        false
    }
    fn clipboard_set(&mut self, _: &str) {}
    fn clipboard_get(&mut self) -> Option<String> {
        None
    }
}

/// A TrueType font of this machine copied into a test's site as `face.ttf`, and the style that makes it the page's
/// font: a page that names no face of its own draws in Windows' Times (`open_bundle`'s default file), which Linux has
/// not, so the frame fails there however little text the page has. Windows' Arial, macOS', or one under the font
/// folders (as `tests/trust.rs` picks); None at all fails, never skips.
pub(crate) fn site_font(site: &std::path::Path) -> &'static str {
    use std::path::{Path, PathBuf};
    fn any_ttf(dir: &Path, depth: u32) -> Option<PathBuf> {
        let mut entries: Vec<_> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).collect();
        entries.sort();
        if let Some(p) = entries.iter().find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("ttf"))) {
            return Some(p.clone());
        }
        entries.iter().filter(|p| depth < 4 && p.is_dir()).find_map(|p| any_ttf(p, depth + 1))
    }
    let known = [
        "C:/Windows/Fonts/arial.ttf",
        "/System/Library/Fonts/Supplemental/Arial.ttf",
        "/Library/Fonts/Arial.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/TTF/DejaVuSans.ttf",
        "/usr/share/fonts/dejavu/DejaVuSans.ttf",
        "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
    ];
    let font = known.iter().map(PathBuf::from).find(|p| p.exists()).or_else(|| {
        ["/System/Library/Fonts", "/usr/share/fonts", "/usr/local/share/fonts"].iter().find_map(|d| any_ttf(Path::new(d), 0))
    });
    let font = font.expect(
        "a test page draws: no TrueType font on this machine (C:/Windows/Fonts, /System/Library/Fonts, /usr/share/fonts)",
    );
    std::fs::copy(font, site.join("face.ttf")).unwrap();
    "<style>@font-face { font-family: lf-test; src: url(face.ttf); } html { font-family: lf-test; }</style>"
}

/// A test's site folder, taken away when the test is done with it: its page's font is read as frames are drawn, so the
/// folder stays while the page is open.
pub(crate) struct TempSite(pub std::path::PathBuf);

impl Drop for TempSite {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}
