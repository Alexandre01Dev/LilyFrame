//! A LilyFrame page inside any application or engine, by one small C interface (include/lilyframe_embed.h; how to use it:
//! docs/embedding.md).
//!
//! `abi` checks what comes in; `view` is what every thread may touch; `page` runs the page, on one thread, through the
//! engine's Rust host (`lilyframe_host`); `host`, `paint` and `glyphs` draw it on the processor; `picture`, `surface` and
//! `fill` hand its pictures over.

pub mod abi;
mod error;
mod fill;
mod glyphs;
mod host;
mod keys;
mod library;
mod page;
mod paint;
mod picture;
mod stack;
#[cfg(target_os = "macos")]
mod surface;
mod view;
