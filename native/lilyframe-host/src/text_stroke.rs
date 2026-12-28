//! A text's stroke (`-webkit-text-stroke`): the outline of each of its glyphs, as the platform's fonts have it, drawn as a line by
//! the svg engine in a texture of its own, kept by the glyph, its size, its place between two pixels and the stroke's width.

use crate::draw::{DrawList, Rect};
use crate::view::{Host, View};
use std::collections::HashMap;

/// A glyph's stroke as it was drawn: its texture's name, where its corner is from the pen's whole pixel, and its size, in the
/// screen's pixels.
struct Drawn {
    key: String,
    at: (f32, f32),
    size: (u32, u32),
}

#[derive(Default)]
pub(crate) struct Strokes {
    kept: HashMap<(String, u32, u32, u8, u32), Option<Drawn>>,
}

/// Its quads: texture and rectangle.
pub(crate) type StrokeQuad = (u32, Rect);

impl View {
    /// The strokes `width` wide of the glyphs `placed` (a character and its pen) of the face `file` at `size`, their baseline at
    /// `baseline`, drawn with `scale` pixels a CSS pixel.
    pub(crate) fn stroke_quads(&mut self, host: &mut dyn Host, file: &str, size: f32, placed: &[(u32, f32)], baseline: f32, width: f32, scale: f32) -> Vec<StrokeQuad> {
        const MOST_KEPT: usize = 1024;
        const LARGEST: f32 = 2048.0;
        if self.strokes.kept.len() > MOST_KEPT {
            for drawn in std::mem::take(&mut self.strokes.kept).into_values().flatten() {
                host.forget_texture(&drawn.key);
            }
        }
        let mut quads = Vec::with_capacity(placed.len());
        let (em, line) = (size * scale, width * scale);
        for &(code, pen) in placed {
            // (The pen at a quarter of a pixel, as the glyphs' own.)
            let shifted = pen * scale + 0.125;
            let whole = shifted.floor();
            let quarter = (((shifted - whole) * 4.0) as u8).min(3);
            let key = (file.to_string(), em.to_bits(), code, quarter, line.to_bits());
            let drawn = self.strokes.kept.entry(key).or_insert_with(|| {
                let path = crate::svg::glyph_outline(file, em, code).filter(|path| !path.is_empty())?;
                let [left, top, right, bottom] = crate::svg::path_reach(&path)?;
                // (Its corners reach no further than their miter limit, 4 as Skia's, lets them.)
                let around = 2.0 * line + 1.0;
                let shift = f32::from(quarter) / 4.0;
                let (x0, y0) = ((left + shift - around).floor(), (top - around).floor());
                let (w, h) = ((right + shift + around).ceil() - x0, (bottom + around).ceil() - y0);
                if !(w >= 1.0 && h >= 1.0 && w <= LARGEST && h <= LARGEST) {
                    return None;
                }
                let key = format!(
                    "text-stroke:{w}x{h}:<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{x0} {y0} {w} {h}\"><path transform=\"translate({shift})\" fill=\"none\" stroke=\"#fff\" stroke-width=\"{line}\" d=\"{path}\"/></svg>"
                );
                Some(Drawn { key, at: (x0, y0), size: (w as u32, h as u32) })
            });
            let Some(drawn) = drawn else { continue };
            let (w, h) = drawn.size;
            let svg = drawn.key.splitn(3, ':').nth(2).unwrap_or_default();
            let texture = host.texture(&drawn.key, w, h, &mut || crate::view::white_raster(svg, w, h));
            if texture != 0 {
                let line = (baseline * scale).round();
                quads.push((texture, Rect::new((whole + drawn.at.0) / scale, (line + drawn.at.1) / scale, w as f32 / scale, h as f32 / scale)));
            }
        }
        quads
    }
}

/// Those quads in a colour.
pub(crate) fn draw(list: &mut DrawList, quads: &[StrokeQuad], rgba: u32) {
    for &(texture, rect) in quads {
        list.image(texture, rect, Rect::new(0.0, 0.0, 1.0, 1.0), rgba);
    }
}
