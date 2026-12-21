//! SVG images: LilyFrame's SVG engine (the `lilyframe_svg` crate, native/lilyframe-svg), linked in. The C# host calls the
//! same engine through the core's `lf_svg_*` exports, so a bundle's SVG rasters and FrogLight's are drawn by one code.

pub use lilyframe_svg::{chevron_svg, has_no_view_box, is_svg, is_svg_text, natural_size, overflow_area, render, render_area, render_in, sizeless_in, styled_toggle_svg, toggle_svg, with_images, Picture};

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
