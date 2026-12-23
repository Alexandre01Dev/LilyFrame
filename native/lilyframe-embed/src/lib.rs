//! A LilyFrame page inside any application or engine, by one small C interface (include/lilyframe_embed.h; how to use it:
//! docs/embedding.md).
//!
//! `abi` checks what comes in; `view` is what every thread may touch; `page` runs the page, on one thread, through the
//! engine's Rust host (`lilyframe_host`); `host`, `paint` and `glyphs` draw it on the processor; `picture`, `surface` and
//! `fill` hand its pictures over. `own` opens a page or a script of the application's own (`.fletx`, `.flet`, HTML), built by
//! frog when it changed (`watch`); `bound` keeps what it shares with the application, as `describe` says it is typed; `logic`
//! and `script` run Froglet.

pub mod abi;
mod bound;
mod describe;
mod error;
mod fill;
mod glyphs;
mod host;
mod json;
mod keys;
mod library;
mod logic;
mod own;
mod page;
mod paint;
mod picture;
mod script;
mod stack;
#[cfg(target_os = "macos")]
mod surface;
mod turns;
mod view;
mod watch;
