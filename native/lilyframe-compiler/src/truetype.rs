//! A font file read as a browser lays text out with it: the reader shared with the host and the SVG engine
//! (native/lilyframe-truetype), with the compiler's measure (unhinted fractional advances; a glyph code point measured,
//! not kerned).

pub use lilyframe_truetype::{common_characters, default_ignorable, glyph_code_point, split_face};

/// A font as the compiler measures it.
pub type TrueType = lilyframe_truetype::TrueType<lilyframe_truetype::Fractional>;
