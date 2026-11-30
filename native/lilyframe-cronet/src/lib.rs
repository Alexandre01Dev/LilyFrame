//! LilyFrame's optional network: Chromium's own (`//net`, through Cronet's C API), loaded at run time from the
//! `lilyframe_cronet` package. BoringSSL as Chromium configures it, HTTP/2, HTTP/3, brotli; nothing pretends to be
//! anything: the engine sets no user agent and copies no fingerprint, it *is* Chromium's network code.
//!
//! - `Engine`: one per process, `Engine::start` sends one hop (redirects come back as heads), `Call` reads the body.
//! - `select`: which network a process uses, chosen once at start-up.
//! - `service`: the protocol of `lilyframe-cronet-service`, the network as a process (unbound-electron's).
//! - `testing`: a stand-in for Chromium's library, for tests only.
//!
//! docs/cronet.md has the design: where the library comes from, what changes, and what is left.

pub mod api;
mod engine;
mod error;
#[path = "../../lilyframe-jsbridge/src/json.rs"]
#[allow(dead_code)]
mod json;
pub mod select;
pub mod service;
pub mod testing;

pub use engine::{Call, Canceller, Engine, Head, Request};
pub use error::{net_error_name, Error};

#[cfg(test)]
mod tests;
