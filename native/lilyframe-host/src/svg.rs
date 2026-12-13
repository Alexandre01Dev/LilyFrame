//! SVG images: LilyFrame's SVG engine (the `lilyframe_svg` crate, native/lilyframe-svg), linked in. The C# host calls the
//! same engine through the core's `lf_svg_*` exports, so a bundle's SVG rasters and FrogLight's are drawn by one code.

pub use lilyframe_svg::{chevron_svg, has_no_view_box, is_svg, is_svg_text, natural_size, overflow_area, render, render_area, render_in, styled_toggle_svg, toggle_svg, with_images, Picture};
