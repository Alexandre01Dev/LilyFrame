//! An interface written in Froglet (`.fletx`) and MOSS (`.moss`), or in HTML, CSS and JavaScript, inside a Rust application:
//! a [`Page`] is bound to it, values and functions both ways; a [`Script`] is Froglet without a page. A [`View`] is a page
//! that is shown and used, without the bindings. The application gets a finished picture, shows it where it likes, and passes
//! the user's input on.
//!
//! The native library (`lilyframe_embed`, with `lilyframe_jsbridge` beside it for JavaScript) is loaded at run time:
//! no build script, no linker setting, nothing of the engine's sources. It is looked for, once, in this order: the path
//! given to [`init`], the file `$LILYFRAME_EMBED` names, the program's own folder (and `../Frameworks`, a Mac application's),
//! and, in a debug build, the `bindings/lib` of the repository this crate was compiled in.

#![deny(unsafe_code)]
#![forbid(unsafe_op_in_unsafe_fn)]
#![warn(missing_docs)]

mod error;
mod event;
mod input;
pub mod json;
#[allow(unsafe_code)]
mod native;
mod page;
mod picture;
mod view;

use std::path::Path;

pub use error::{Error, Status};
pub use event::{Caret, Diagnostic, Event, Level};
pub use input::{Button, Key, KeyAction, Mods, WheelUnit};
pub use native::Held;
pub use page::{Answer, Arguments, Function, Go, IntoAnswer, Page, Script};
#[cfg(target_os = "macos")]
pub use picture::Surface;
pub use picture::{Format, Frame, Picture, Rect};
pub use view::{ColorScheme, Driven, Driver, Grants, Takes, Threaded, ThreadedView, Turn, View, ViewOptions, Wake};

/// What the whole library is told once; the default is right for most applications.
#[derive(Debug, Clone, Copy, Default)]
pub struct Library<'a> {
    /// The `lilyframe_embed` library's file. None: it is looked for.
    pub file: Option<&'a Path>,
    /// The `lilyframe_jsbridge` library's file. None: beside the first, then `$LILYFRAME_JSBRIDGE`.
    pub scripts: Option<&'a Path>,
    /// Where pages granted [`Grants::STORAGE`] keep it, a folder for each site. None: in memory.
    pub data: Option<&'a Path>,
    /// Froglet's compiler, which builds the pages that changed. None: `$LILYFRAME_FROG`, else the `PATH`'s `frog`. An empty
    /// path: none, and pages are opened as they were built.
    pub frog: Option<&'a Path>,
    /// The folder of the program that shows pages of the web. None: `web`, beside the first.
    pub page_host: Option<&'a Path>,
}

/// Loads and sets the library: optional, once, before anything else of this crate.
pub fn init(library: &Library) -> Result<(), Error> {
    let path = |path: Option<&Path>| path.map(native::path).transpose();
    let (scripts, data, frog) = (path(library.scripts)?, path(library.data)?, path(library.frog)?);
    let page_host = path(library.page_host)?;
    native::api(library.file)?.init(scripts.as_deref(), data.as_deref(), frog.as_deref(), page_host.as_deref())
}

/// What the library can do on this machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct Machine {
    /// Pages can run their scripts.
    pub scripts: bool,
    /// Pictures can be had as an IOSurface (macOS).
    pub io_surface: bool,
    /// The longest side of a picture, in its pixels.
    pub max_side: u32,
    /// The most pixels of a picture.
    pub max_pixels: u64,
    /// The most views at once.
    pub max_views: u32,
    /// Pages of the web can be shown (`Page::open("https://example.com", ..)`); else that is an error `Unsupported`, which
    /// says what is missing.
    pub web: bool,
}

/// What the library can do on this machine. Call [`init`] first, if at all: this loads the scripts' library.
pub fn machine() -> Result<Machine, Error> {
    let m = native::api(None)?.machine()?;
    Ok(Machine {
        scripts: m.scripts != 0,
        io_surface: m.surfaces & native::SURFACE_IOSURFACE != 0,
        max_side: m.max_side,
        max_pixels: m.max_pixels,
        max_views: m.max_views,
        web: m.web != 0,
    })
}

/// The native library's version, "0.1.0".
pub fn version() -> Result<String, Error> {
    Ok(native::api(None)?.version())
}

/// The listing of the README, compiled with the crate's tests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct Readme;
