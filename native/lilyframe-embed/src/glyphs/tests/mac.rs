//! CoreText's glyphs, the fonts of a text's characters and the emoji sequences.

use super::super::{fallback, mac, sequences};
use super::*;

/// A glyph's outline as CoreText reads it, filled by CoreGraphics on the pixels of `like`: no fitting to the pixels, which
/// its drawing of glyphs has (below some 30 pixels an em it stretches letters so that their tops lie on a row's edge).
fn filled(font: &mac::Cf, glyph: u16, x: f32, like: &Mask) -> Mask {
    use mac::{Cf, Ref};
    #[link(name = "CoreGraphics", kind = "framework")]
    #[link(name = "CoreText", kind = "framework")]
    unsafe extern "C" {
        fn CGColorSpaceCreateDeviceGray() -> Ref;
        fn CGBitmapContextCreate(d: *mut std::ffi::c_void, w: usize, h: usize, b: usize, r: usize, s: Ref, i: u32) -> Ref;
        fn CGContextSetGrayFillColor(c: Ref, gray: f64, alpha: f64);
        fn CGContextTranslateCTM(c: Ref, x: f64, y: f64);
        fn CGContextAddPath(c: Ref, path: Ref);
        fn CGContextFillPath(c: Ref);
        fn CTFontCreatePathForGlyph(f: Ref, glyph: u16, matrix: Ref) -> Ref;
    }
    let mut mask = like.clone();
    mask.px.fill(0);
    let (w, h) = (mask.w as usize, mask.h as usize);
    // SAFETY: a live font, and a context on the mask's own pixels released before they are read.
    unsafe {
        let Some(path) = Cf::of(CTFontCreatePathForGlyph(font.get(), glyph, std::ptr::null())) else { return mask };
        let space = Cf::of(CGColorSpaceCreateDeviceGray()).unwrap();
        let c = Cf::of(CGBitmapContextCreate(mask.px.as_mut_ptr().cast(), w, h, 8, w, space.get(), 0)).unwrap();
        CGContextSetGrayFillColor(c.get(), 1.0, 1.0);
        CGContextTranslateCTM(c.get(), f64::from(x) - f64::from(mask.left), f64::from(mask.h) - f64::from(mask.top));
        CGContextAddPath(c.get(), path.get());
        CGContextFillPath(c.get());
    }
    mask
}

#[test]
fn our_outlines_against_the_system_s() {
    for (file, name) in [
        ("/System/Library/Fonts/Supplemental/Arial.ttf", "Arial"),
        ("/System/Library/Fonts/Supplemental/Times New Roman.ttf", "Times New Roman"),
        ("/System/Library/Fonts/SFNS.ttf", "San Francisco (variable)"),
        ("/System/Library/Fonts/Menlo.ttc", "Menlo"),
        ("/System/Library/Fonts/Supplemental/Zapfino.ttf", "Zapfino"),
        ("/System/Library/Fonts/Hiragino Sans GB.ttc", "Hiragino Sans GB (CFF, CID)"),
        ("/System/Library/Fonts/Supplemental/STIXGeneral.otf", "STIX (CFF)"),
        ("/System/Library/Fonts/SFIndia.ttc", "SF India (CFF2)"),
    ] {
        let Some(own) = outline::read_file(file).and_then(|data| Face::read(data, 0)) else { continue };
        let mut font = mac::Face::open(file, 0).unwrap();
        for size in [13.0f32, 16.0, 32.0] {
            let sized = mac::font(file, 0, f64::from(size)).unwrap();
            let (mut fill, mut draw) = ((0.0, 0u32, 0), (0.0, 0u32, 0));
            for c in '!'..='~' {
                for quarter in 0..4u8 {
                    let x = f32::from(quarter) * 0.25;
                    // (A face without Latin letters: its first glyphs.)
                    let glyph = Some(own.glyph(c as u32)).filter(|&g| g != 0).unwrap_or(c as u32);
                    let a = own.draw(glyph, size, x, MaskKind::Plain).unwrap();
                    let b = font.mask(0x10_0000 + glyph, size, x, false).unwrap();
                    if name.contains("India") && apart(&a, &filled(&sized, glyph as u16, x, &b)).1 > 40 {
                        println!("glyph {glyph} quarter {quarter} size {size} {:?}", apart(&a, &filled(&sized, glyph as u16, x, &b)));
                    }
                    for (sum, other) in [(&mut fill, &filled(&sized, glyph as u16, x, &b)), (&mut draw, &b)] {
                        let (mean, most, count) = apart(&a, other);
                        *sum = (sum.0 + mean * f64::from(count), sum.1 + count, sum.2.max(most));
                    }
                }
            }
            let mean = |sum: (f64, u32, i32)| sum.0 / f64::from(sum.1.max(1));
            println!(
                "{name}, {size} px: {:.2} levels of 255 (at most {}) from its outlines filled, {:.2} (at most {}) from its glyphs drawn",
                mean(fill),
                fill.2,
                mean(draw),
                draw.2
            );
            assert!(mean(fill) < 30.0, "{name} at {size}");
        }
    }
    let _ = (fallback::runs, sequences::shape_clusters);
}
