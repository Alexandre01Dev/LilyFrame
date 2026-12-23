//! A libcef.dll for the apps built against CEF 127 (OBS Studio's release: 127.145.7+g2b7d20b+chromium-127.0.6533.120),
//! whose browsers will be FrogLight windows. See docs/cef-runtime.md.
//! - Slice 1: the functions an app calls before any browser — the API hash and version it checks, and CEF's strings,
//!   string lists, maps and multimaps it builds every call with.
//! - Slice 2: the process — sub-processes, initialize and shutdown, the message loop, tasks on CEF's threads, the
//!   command line and the log.
//! - Slice 3a: a browser, its host and its frame; a local page in a FrogLight window set in the app's.
//! - Slice 3b: windowless browsers' frames (OBS's browser source), on the GPU when FrogLight's engine shares them.
//! - Slice 4: pages of the web (web.rs), through modules shared with unbound-webview2 (WinHTTP, the link to FrogLight,
//!   the spool, the cookie jar).

#![allow(clippy::missing_safety_doc)]

pub mod browser;
pub mod command_line;
#[cfg(windows)]
pub mod d3d;
#[cfg(windows)]
pub mod frames;
pub mod input;
pub mod objects;
pub mod page_messages;
pub mod pending;
pub mod process;
pub mod refcount;
pub mod schemes;
pub mod strings;
pub mod uri;
pub mod values;
pub mod version;
pub mod vtables;
pub mod win32;
#[cfg(windows)]
pub mod web;

// unbound-webview2's own modules, the same source (not copied): the web over WinHTTP, the link FrogLight speaks to
// the app's process, the spool that mirrors the web's addresses, the cookie jar, what a page leaves on the disk.
#[cfg(windows)]
#[path = "../../unbound-webview2/src/net.rs"]
mod net;
#[allow(dead_code)]
#[path = "../../unbound-webview2/src/link.rs"]
mod link;
#[allow(dead_code)]
#[path = "../../unbound-webview2/src/scheme.rs"]
mod scheme;
#[allow(dead_code)]
#[path = "../../unbound-webview2/src/cookies.rs"]
mod cookies;
#[path = "../../unbound-webview2/src/disk.rs"]
mod disk;
/// What net.rs traces (`crate::com::trace`, unbound-webview2's), in this library's log.
#[cfg(windows)]
mod com {
    pub fn trace(what: impl FnOnce() -> String) {
        crate::process::trace(&what());
    }
}
