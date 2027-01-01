//! A LilyFrame page inside any application or engine, by one small C interface (include/lilyframe_embed.h; how to use it:
//! docs/embedding.md).
//!
//! `abi` checks what comes in; `view` is what every thread may touch; `page` runs the page, on one thread, through the
//! engine's Rust host (`lilyframe_host`); `host`, `paint` and `glyphs` draw it on the processor; `picture`, `surface` and
//! `fill` hand its pictures over. `own` opens a page or a script of the application's own (`.fletx`, `.flet`, HTML), built by
//! frog when it changed (`watch`); `bound` keeps what it shares with the application, as `describe` says it is typed; `logic`
//! and `script` run Froglet. `web` shows a page of the web, which a process of its own runs.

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

pub mod abi;
mod bound;
mod describe;
mod error;
mod fill;
mod glyphs;
mod guest;
mod host;
mod json;
mod keys;
mod library;
mod logic;
mod own;
mod page;
mod paint;
mod picture;
mod room;
mod said;
mod script;
#[cfg(target_os = "macos")]
pub mod sites;
mod stack;
#[cfg(target_os = "macos")]
mod surface;
mod turns;
mod view;
mod watch;
mod web;
