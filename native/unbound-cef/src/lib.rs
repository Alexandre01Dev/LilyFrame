//! A libcef.dll for the apps built against CEF 127 (OBS Studio's release: 127.145.7+g2b7d20b+chromium-127.0.6533.120),
//! whose browsers will be FrogLight windows. Slice 1: the functions an app
//! calls before any browser — the API hash and version it checks, and CEF's strings, string lists, maps and multimaps
//! it builds every call with. See docs/cef-runtime.md.

#![allow(clippy::missing_safety_doc)]

pub mod strings;
pub mod version;
