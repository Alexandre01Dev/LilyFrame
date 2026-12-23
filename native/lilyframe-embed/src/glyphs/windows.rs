//! Glyphs on Windows: DirectWrite's subpixel coverage, as FrogEngine rasterises text there (`lilyframe_svg::lcd_glyph`). A
//! face with colour layers (Segoe UI Emoji) is drawn in its colours by our own rasteriser, which has no part in the rest.

use lilyframe_truetype::glyph_code_point;

use super::{Mask, MaskKind, outline, own, sfnt};

pub struct Face {
    colored: Option<Box<outline::Face>>,
}

impl Face {
    /// None where DirectWrite does not open the face.
    pub fn open(face: &str, path: &str, index: usize) -> Option<Face> {
        lilyframe_svg::lcd_glyph(face, 16.0, 0x20, 0)?;
        let colored = sfnt::file_has(path, index, b"COLR") == Some(true);
        let colored = if colored { own(path, index).map(|(font, _)| font) } else { None };
        Some(Face { colored: colored.map(Box::new) })
    }

    pub fn mask(&self, face: &str, codepoint: u32, size: f32, quarter: u8) -> Option<Mask> {
        if let Some(font) = &self.colored {
            let glyph = glyph_code_point(codepoint).unwrap_or_else(|| font.glyph(codepoint));
            let x = f32::from(quarter) * 0.25;
            if let Some(mask) = font.draw(glyph, size, x, MaskKind::Plain).filter(|mask| mask.kind == MaskKind::Color) {
                return Some(mask);
            }
        }
        let m = lilyframe_svg::lcd_glyph(face, size, codepoint, quarter)?;
        let (w, h) = (u32::try_from(m.width).ok()?, u32::try_from(m.height).ok()?);
        Some(Mask { left: m.left, top: m.top.checked_neg()?, w, h, kind: MaskKind::Lcd, px: m.rgb })
    }
}
