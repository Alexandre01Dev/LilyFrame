//! A font file read as a browser lays text out with it: the reader shared with the HTML/CSS compiler and the host
//! (native/lilyframe-truetype), so that SVG text is set with the advances and kerning HTML text is (the compiler's
//! measure); `fonts.rs` outlines the glyphs.

/// A font as the SVG engine measures it.
pub type TrueType = lilyframe_truetype::TrueType<lilyframe_truetype::Fractional>;
