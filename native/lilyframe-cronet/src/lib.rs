//! LilyFrame's optional network: Chromium's own (`//net`, through our C ABI `lfnet.h`), loaded at run time from the
//! `lilyframe_cronet` package. BoringSSL as Chromium configures it, HTTP/2, HTTP/3, brotli, zstd; nothing pretends to
//! be anything: the ABI has no user agent and copies no fingerprint, it *is* Chromium's network code.
//!
//! - `api`: `lfnet.h`'s types and functions, resolved from the library.
//! - `Engine`: one per process, `Engine::start` sends one hop (redirects come back as heads), `Call` reads the body,
//!   `Call::head_checked` sees the address connected to before anything is sent.
//! - `select`: which network a process uses, chosen once at start-up.
//! - `service`: the protocol of `lilyframe-cronet-service`, the network as a process (unbound-electron's).
//! - `testing`: a stand-in for Chromium's library (`lfnet.h` over plain HTTP/1.1), for tests only.
//!
//! docs/cronet.md has the design: where the library comes from, what changes, and what is left.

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

pub mod api;
mod engine;
mod error;
#[path = "../../lilyframe-jsbridge/src/json.rs"]
#[allow(dead_code)]
mod json;
pub mod select;
pub mod service;
pub mod testing;

pub use engine::{Call, Canceller, Connected, Engine, Head, Request, Via, ERR_BLOCKED_BY_CLIENT};
pub use error::{net_error_name, Error};

#[cfg(test)]
mod tests;
