//! SVG images: LilyFrame's SVG engine (the `lilyframe_svg` crate, native/lilyframe-svg), linked in. The C# host calls the
//! same engine through the core's `lf_svg_*` exports, so a bundle's SVG rasters and FrogLight's are drawn by one code.

pub use lilyframe_svg::plain;
pub use lilyframe_svg::{accent_in_dark, chevron_svg, image_hrefs, is_svg, is_svg_text, natural_size, on_this_thread, overflow_area, part_at, part_count, path_reach, recycle, render, sides, sizeless_in, styled_toggle_svg, toggle_svg, with_images, Drawn, Parts, Picture};

/// The outline of a character of a face at `size` pixels an em, as a path's data from its pen; None where the platform has none.
pub fn glyph_outline(face: &str, size: f32, character: u32) -> Option<String> {
    #[cfg(windows)]
    return lilyframe_svg::outline(face, size, character);
    #[cfg(not(windows))]
    return lilyframe_svg::outline_in_file(face, size, character);
}

/// `lilyframe_svg::render_in`, its texts in the page's own fonts too.
pub fn render_in(text: &str, w: u32, h: u32, box_w: f64, box_h: f64) -> Option<Vec<u8>> {
    know_site_faces(text);
    lilyframe_svg::render_in(text, w, h, box_w, box_h)
}

/// `lilyframe_svg::render_from`, its texts in the page's own fonts too.
pub fn render_from(text: &str, w: u32, h: u32, box_w: f64, box_h: f64, before: Option<Drawn>) -> Option<Drawn> {
    know_site_faces(text);
    lilyframe_svg::render_from(text, w, h, box_w, box_h, before)
}

/// `lilyframe_svg::render_area`, its texts in the page's own fonts too.
pub fn render_area(text: &str, w: u32, h: u32, box_w: f64, box_h: f64, area: [f64; 4]) -> Option<Vec<u8>> {
    know_site_faces(text);
    lilyframe_svg::render_area(text, w, h, box_w, box_h, area)
}

/// The sites' own faces (`@font-face`) given to the svgs' texts, before one that has any is drawn: an inline svg's are
/// set in its page's fonts as the texts around it (speedtest.net's gauge had its numbers in Arial, not Montserrat). An
/// address the sites' faces were not registered for reads the platform's, as before.
fn know_site_faces(text: &str) {
    use lilyframe_compiler::site;
    if !text.contains("<text") {
        return;
    }
    // (A face of some characters alone, `unicode-range`, has a name no family list holds.)
    let faces: Vec<String> = site::site_faces().into_iter().filter(|face| !site::is_subset_face(face)).collect();
    if faces.is_empty() {
        return;
    }
    // Those of the families it names: the others' fonts are not read for it.
    let text = text.to_lowercase();
    for face in faces.iter().filter(|face| text.contains(site::site_family(face).as_deref().unwrap_or(face))) {
        if let Some(file) = site::site_face_file(face) {
            lilyframe_svg::register_face(face, &file);
        }
    }
}

pub(crate) const BROKEN_IMAGE: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16">
  <defs>
    <linearGradient id="sky" x2="0" y2="100%">
      <stop stop-color="#f2f6fe"/><stop offset=".23" stop-color="#d0e0fb"/><stop offset="1" stop-color="#bcd0f2"/>
    </linearGradient>
    <linearGradient id="edge" x2="0" y2="100%">
      <stop stop-color="#a3a3a3"/><stop offset="1" stop-color="#838384"/>
    </linearGradient>
  </defs>
  <path fill="url(#edge)" d="M0 0H11L16 5V8L7 16H0ZM10 16L16 10V16Z"/>
  <path fill="url(#sky)" d="M1 1H10V5H15V8L7 15H1ZM11 15L15 11V15Z"/>
  <path fill="white" d="M11 1.5L13.5 4H11ZM1 6Q2 4 3.5 4.5Q5 1 7 4Q8 4 9 6Z"/>
  <path fill="#58ae39" d="M2 15Q6 6 11 11.5L7 15ZM11 15L13 13L15 15Z"/>
</svg>"##;

#[cfg(test)]
#[test]
fn fallback_image_has_a_visible_photo_and_a_transparent_tear_at_both_densities() {
    for size in [16, 32] {
        let pixels = render(BROKEN_IMAGE, size, size).unwrap();
        let at = |x: u32, y: u32| {
            let i = ((y * size / 16 * size + x * size / 16) * 4) as usize;
            &pixels[i..i + 4]
        };
        assert_eq!(at(3, 8)[3], 255);
        assert!(at(3, 8)[2] > at(3, 8)[0]);
        assert!(at(6, 13)[1] > at(6, 13)[2]);
        assert!(at(12, 12)[3] < 128);
    }
}

/// An svg's text is drawn in a font the page declares, once the page registered it.
#[cfg(test)]
#[test]
fn an_svgs_text_is_set_in_the_pages_own_font() {
    let fonts = ["/System/Library/Fonts/Supplemental/Courier New.ttf", "C:/Windows/Fonts/cour.ttf"];
    let Some(file) = fonts.iter().find(|f| std::path::Path::new(f).exists()) else { return };
    let svg = |family: &str| format!("<svg xmlns='http://www.w3.org/2000/svg' width='90' height='30'><text x='2' y='20' font-size='16' font-family='{family}, Arial'>iiii</text></svg>");
    let ink = |family: &str| {
        let pixels = render_in(&svg(family), 90, 30, 90.0, 30.0).unwrap();
        (0..90).filter(|x| (0..30).any(|y| pixels[(y * 90 + x) * 4 + 3] > 0)).max().unwrap()
    };
    let before = ink("lf svg own face");
    lilyframe_compiler::site::register_site_face("lf svg own face", file);
    assert!(ink("lf svg own face") > before + 8, "the wide i of the page's font, not Arial's");
}
