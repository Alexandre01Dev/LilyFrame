//! A libcef.dll for the apps built against CEF 127 (OBS Studio's release: 127.145.7+g2b7d20b+chromium-127.0.6533.120),
//! whose browsers will be FrogLight windows. See docs/cef-runtime.md.
//! - Slice 1: the functions an app calls before any browser — the API hash and version it checks, and CEF's strings,
//!   string lists, maps and multimaps it builds every call with.
//! - Slice 2: the process — sub-processes, initialize and shutdown, the message loop, tasks on CEF's threads, the
//!   command line and the log.
//! - Slice 3a: a browser, its host and its frame; a local page in a FrogLight window set in the app's.
//! - Slice 3b: windowless browsers' frames (OBS's browser source), on the GPU when FrogLight's engine shares them.

#![allow(clippy::missing_safety_doc)]

pub mod browser;
pub mod command_line;
#[cfg(windows)]
pub mod d3d;
#[cfg(windows)]
pub mod frames;
pub mod objects;
pub mod pending;
pub mod process;
pub mod refcount;
pub mod strings;
pub mod uri;
pub mod values;
pub mod version;
pub mod vtables;
pub mod win32;
