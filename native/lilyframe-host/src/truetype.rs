//! A font file read as a browser lays text out with it: the reader shared with the compiler and the SVG engine
//! (native/lilyframe-truetype), with the host's measure (as Edge measures: whole pixels at the sizes the font has
//! embedded bitmaps for, glyph code points kerned, font files of at most `MAX_FONT_FILE`).

pub use lilyframe_truetype::{MAX_FONT_FILE, common_characters, default_ignorable, glyph_code_point, split_face};

/// A font as the host measures it.
pub type TrueType = lilyframe_truetype::TrueType<lilyframe_truetype::Edge>;
