//! LilyFrame inside a web page, a trial: one page (HTML, CSS), laid out and drawn by the engine into pixels in memory.
//!
//! The painter, the glyphs and what the engine asks of its host are `lilyframe-embed`'s own files. `page` runs the page;
//! `pieces` parts its picture by the planes seen in depth;
//! `world` is its scripts' side, which is outside (the page around gives the changes of the DOM and hears the events);
//! `parts` reads HTML for it; `abi` is what the web page calls.

#[cfg(target_arch = "wasm32")]
extern crate lilyframe_web_std as std;

#[allow(dead_code, unused_imports)]
#[path = "../../lilyframe-embed/src/glyphs/mod.rs"]
mod glyphs;
#[allow(dead_code)]
#[path = "../../lilyframe-embed/src/host.rs"]
mod host;
#[allow(dead_code)]
#[path = "../../lilyframe-embed/src/paint/mod.rs"]
mod paint;
#[allow(dead_code)]
#[path = "../../lilyframe-embed/src/picture.rs"]
mod picture;

// (The picture's, on macOS: only for examples/native.rs.)
#[cfg(target_os = "macos")]
#[allow(dead_code)]
#[path = "../../lilyframe-embed/src/surface.rs"]
mod surface;

#[cfg(target_arch = "wasm32")]
mod abi;
pub mod page;
pub mod parts;
pub mod pieces;
pub mod world;
