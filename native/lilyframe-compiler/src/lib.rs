//! LilyFrame's HTML/CSS compiler in Rust: the FrogEngine C# compiler (`HtmlCssCompiler`, its CSS parser, selectors
//! and cascade, the user-agent style sheet) ported so a host without .NET compiles pages itself. What it makes is the
//! C# compiler's node tree, written as the page bundle's node records (`NODE`), so both compare byte for byte.

// As std's, but a line to a stream nobody reads any more is dropped: std's stop the program there, and the browser that
// started this one may have ended (its pipe is then closed).
#[cfg(not(test))]
#[allow(unused_macros)]
macro_rules! eprintln {
    ($($arg:tt)*) => {{
        let line = ::std::format!($($arg)*) + "\n";
        let _ = ::std::io::Write::write_all(&mut ::std::io::stderr(), line.as_bytes());
    }};
}

pub mod arabic;
pub mod atom;
pub mod avif;
pub mod breaks;
pub mod brotli;
pub mod by_element;
pub mod cascade;
pub mod casing;
pub mod clip_path;
pub mod compiler;
pub mod computed;
pub mod css_color;
pub mod css_parser;
pub mod dates;
pub mod device;
pub mod exif;
pub mod fallback;
pub mod fast;
mod dictionary;
mod hyphenate;
pub mod filter;
pub mod ffi;
pub mod gap_rules;
pub mod gradient;
mod gradient_grammar;
pub mod held;
pub mod html;
pub mod integrity;
pub mod keep;
mod known;
pub mod math_font;
pub mod math_operators;
mod math_operators_data;
pub mod motion;
pub mod motion_preference;
pub mod node;
pub mod number;
pub mod old_names;
pub mod pattern;
pub mod picker;
pub mod prepared;
pub mod press;
pub mod quirks;
pub mod random;
pub mod record;
pub mod registered;
pub mod anchor;
pub mod selector;
mod sheets_ahead;
pub mod site;
pub mod slider;
pub mod states;
pub mod told_face;
pub mod truetype;
pub mod ua;
pub mod ui;
pub mod unicode_classes;
mod ui_gen;
mod accepted;
#[doc(hidden)]
pub mod grammar;
mod supported;
pub mod validity;
pub mod values;
pub mod var_instance;
pub mod woff;
pub mod woff2;
pub mod xhtml;
pub mod zlib;

/// This thread as before the work a panic stopped (caught by the host): what that work set for its own length and had
/// not put back would be read by the next page's.
pub fn after_panic() {
    selector::start_afresh();
    sheets_ahead::end();
}
