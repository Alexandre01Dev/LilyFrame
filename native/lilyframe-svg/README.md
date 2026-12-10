# lilyframe-svg: LilyFrame's SVG engine

SVG images and inline `<svg>` drawn to straight RGBA pixels at the size they are shown, as Edge 158 draws them. One
engine for every host:

- **FrogLight** (Rust) links this crate through `native/lilyframe-host` (`lilyframe_host::svg` re-exports it).
- **The C# host** (FrogEngine-Csharp, `LilyFrame.FrogEngine/LilySvg.cs`) calls it through the core: `lilyframe_ui`
  links the crate and exports `lf_svg_abi_version`, `lf_svg_natural_size` and `lf_svg_render`
  (`native/lilyframe-ui/src/ffi/svg.rs`, documented in `include/lilyframe_ui.h`), bound in C# by
  `src/LilyFrame.UI.Interop/RustSvg.cs`. `LilySvg` only finds the core and wraps the pixels.

So a bundle's SVG rasters (written by LilyFrameDesktop) and the pictures FrogLight draws itself come from the same
code; `cargo run --release --example svg_check -- page.lfb` in `native/lilyframe-host` checks it.

Why here: the C# host loads only `lilyframe_ui.dll`, not `lilyframe_host`, so the engine sits in a crate both link,
with no dependency but two small crates of LilyFrame's own that the HTML/CSS compiler reads with too: the CSS colour
reader (`native/lilyframe-css-color`, `color.rs`) and the TrueType reader (`native/lilyframe-truetype`,
`truetype.rs`). The crate is `rlib` only; the core is the one native library a host loads.

## API

`natural_size`, `is_svg`, `is_svg_text`, `render(svg, w, h)`, `render_in(svg, w, h, viewport_w, viewport_h)` (an
inline svg with no size nor view box takes its user units from the CSS box it fills), `bleed`, and the form controls
the hosts draw through it: `toggle_svg` (checkboxes, radio buttons) and `chevron_svg`.

## What it draws

See the crate's documentation (`src/lib.rs`, `src/gradient.rs`, `src/text.rs`): shapes and paths, fills and strokes,
solid colours, `currentColor`, linear and radial gradients, clip paths, text and tspans in the platform's fonts (the
files HTML text is set in; on Windows each glyph drawn by DirectWrite as Edge draws an image's text, elsewhere from its
outline), strokes with caps, joins and dashes, group opacity as a layer, patterns, masks, filters (blur, offset, flood, colour matrix, blend,
composite, merge, drop shadow), transforms, `use`, `<style>`
rules. Not yet: images, the other filter primitives (turbulence, morphology, lighting, component transfer), markers,
text on a path, a site's own fonts (`register_face` exists, no host calls it yet).

## Checking it

- Paths are drawn with Direct3D's 4x MSAA, as Edge's GPU raster draws them (its edges show four levels); rect, circle
  and ellipse with the analytic coverage, as Blink draws them (drawRect, drawRRect, drawOval). The form controls keep
  the first rasterizer. `LF_SVG_MSAA=0` turns it off.
- Switches for measuring: `LF_SVG_DWRITE_GRAY=1` (DirectWrite's own grayscale antialiasing instead of ClearType's
  averaged), `LF_SVG_NO_DWRITE=1` (glyphs from their outlines, as on other platforms), `LF_SVG_DWRITE_TRACE=1` (each glyph
  DirectWrite draws: its mode, size, box and a sum of its bytes), `LF_SVG_DWRITE_MODE=n` (a rendering mode forced),
  `LF_SVG_DWRITE_BY_PATH=1` (font files given to DirectWrite by their path, as before 26/11/2026),
  `LF_SVG_DWRITE_GRID=0` (outlines not fitted to the grid, as Skia asks for unhinted text: worse, 91.4 %),
  `LF_SVG_LCD=1` (subpixel text over white where the picture is clear, see below).
- What Edge does with an image's text (measured 2026-11-25): the "seven grey levels" are not grey. Drawn straight
  into the page's opaque layer, an SVG image's text is ClearType, subpixel by subpixel, blended with whatever is
  behind the image (seven values a channel: DirectWrite's 3x1 texture through Skia's tables, as HTML text); in a layer
  (`opacity`, `will-change`) it is the ClearType averaged grey drawn here (exact). `LF_SVG_LCD=1` composites each
  channel through its table, RGB565, over white: the text test files go from 92.7 % to 99.0 % within 8, seven of ten
  exact. Not done: the picture is rasterized alone on a clear canvas, so the host must draw such text itself over the
  real backdrop (side-session-notes `svg-texte-images-edge.md`).
- Font files go to DirectWrite as bytes (its in-memory loader), not by their path. By path, a glyph's coverage depended
  on Windows' font cache, which processes share: while another process rasterized the same fonts, or from one hour to
  the next, DirectWrite handed back a glyph a few levels off (Segoe UI 21 px, Arial Bold Italic 18 px; the Georgia italic
  of fx-filters-shadows' logo, two pictures 157 pixels apart). As bytes, four fresh processes draw the same glyphs
  (`dwrite::tests::the_same_glyphs_in_fresh_processes`), the same as FrogEngine-CPP's engine_font.cpp draws them.

- `cargo test --release` (unit tests: shapes, gradients, clips, the form controls).
- `cargo run --release --example hashes -- <folders>`: a hash per SVG file and form control; diff two runs to see what
  a change altered (the form controls are tuned to Edge's pixels and must not move).
- `cargo run --release --example render_raw -- <list> <out>`: raw pictures for the Edge bench (each file shown by Edge
  as an `<img>` on white, GPU raster, against the engine's pixels on white).
- `conformance-data/sites/svg-features`: one SVG file per feature, and a page showing them all.
