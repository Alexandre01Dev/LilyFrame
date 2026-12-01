//! LilyFrame's HTML/CSS compiler in Rust: the FrogEngine C# compiler (`HtmlCssCompiler`, its CSS parser, selectors
//! and cascade, the user-agent style sheet) ported so a host without .NET compiles pages itself. What it makes is the
//! C# compiler's node tree, written as the page bundle's node records (`NODE`), so both compare byte for byte.

pub mod arabic;
pub mod brotli;
pub mod cascade;
pub mod casing;
pub mod clip_path;
pub mod compiler;
pub mod computed;
pub mod css_color;
pub mod css_parser;
pub mod dates;
pub mod device;
pub mod entities;
pub mod fallback;
pub mod filter;
pub mod ffi;
pub mod gradient;
pub mod html;
pub mod math_font;
pub mod math_operators;
mod math_operators_data;
pub mod motion;
pub mod node;
pub mod number;
pub mod picker;
pub mod record;
pub mod selector;
pub mod site;
pub mod states;
pub mod truetype;
pub mod ua;
pub mod ui;
pub mod unicode_classes;
mod ui_gen;
pub mod validity;
pub mod values;
pub mod woff;
pub mod woff2;
pub mod xhtml;
pub mod zlib;
