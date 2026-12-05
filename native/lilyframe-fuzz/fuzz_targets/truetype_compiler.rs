//! The font reader of lilyframe_compiler (`truetype.rs`) on any bytes: no panic, no endless loop, whatever the tables say.
//! Its kerning (`Kerning`: GPOS pair adjustment, else `kern`) is asked for every pair of the characters pages use.

#![no_main]

use libfuzzer_sys::fuzz_target;
use lilyframe_compiler::truetype::{common_characters, TrueType};

fuzz_target!(|data: &[u8]| {
    let face = data.first().map_or(0, |b| (*b & 3) as usize);
    let Some(font) = TrueType::parse_face(data, face) else { return };
    let characters: Vec<u32> = common_characters().into_iter().take(96).collect();
    let _ = font.kerns();
    let _ = font.kerning_pairs(&characters, 16.0);
    let _ = font.line_metrics(13.0);
    for &c in characters.iter().take(16) {
        let _ = font.advance(c, 16.0);
        let _ = font.glyph(c);
    }
});
