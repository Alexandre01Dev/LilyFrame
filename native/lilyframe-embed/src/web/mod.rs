//! Pages of the web in a view (`lfe_view_open` with an address). A process of its own runs and draws each one, behind a wall:
//! `host` starts it, `link` and `view` speak with it, `surface` takes its pictures. It has no network, no cookies and no file:
//! it asks this process for them, where `net`, `cookies`, `files` and `answer` say what a site may have. `site` is what the
//! view holds of all that, for `page::Runner`; `hands` turns the user's input to the page host's.
//!
//! On a system without them, `none`: a site that cannot be made, and why.

use std::sync::Arc;

use crate::picture::{Format, Gallery, Pixels, Rect};

pub mod allow;
#[cfg(target_os = "macos")]
mod answer;
#[cfg(target_os = "macos")]
mod cookies;
#[cfg(target_os = "macos")]
mod files;
#[cfg(target_os = "macos")]
mod hands;
#[cfg(target_os = "macos")]
mod host;
#[cfg(target_os = "macos")]
mod kept;
#[cfg(target_os = "macos")]
mod link;
#[cfg(target_os = "macos")]
mod meet;
#[cfg(target_os = "macos")]
mod net;
#[cfg(not(target_os = "macos"))]
mod none;
#[cfg(target_os = "macos")]
mod site;
#[cfg(target_os = "macos")]
mod steps;
#[cfg(target_os = "macos")]
mod surface;
// The bridge's own, shared: the parser its rules go by. (rustfmt would write over it.)
#[rustfmt::skip]
#[path = "../../../lilyframe-jsbridge/src/net/url.rs"]
#[allow(dead_code)]
pub mod url;
#[cfg(target_os = "macos")]
mod view;

#[cfg(not(target_os = "macos"))]
pub use none::{Site, Window, there};
#[cfg(target_os = "macos")]
pub use site::{Site, Window, there};
#[cfg(target_os = "macos")]
pub use surface::Given;
/// What shows a page, for `crate::sites`.
#[cfg(target_os = "macos")]
pub mod kit {
    pub use super::host::Kit;
}

/// Whether a text is an address of the web, and not a path: begins with http:// or https://, whatever the case.
pub fn is_address(text: &str) -> bool {
    ["http://", "https://"].iter().any(|scheme| text.get(..scheme.len()).is_some_and(|t| t.eq_ignore_ascii_case(scheme)))
}

/// What the user may do among the pages of the web shown (`Site::ways`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Ways {
    /// How many are before the one there, and after it.
    pub back: i32,
    pub forward: i32,
    /// How far from it the one on its way is, when it is one of them.
    pub gone: i32,
    pub reload: bool,
    pub stop: bool,
}

impl Ways {
    /// As they are once the view goes back (below 0) or forward, or loads the one there again (0). None: nowhere to go.
    pub fn by(self, by: i32) -> Option<Ways> {
        let gone = if by == 0 { 0 } else { self.gone.checked_add(by)? };
        let there = if by == 0 { self.reload } else { (-self.back..=self.forward).contains(&gone) };
        there.then_some(Ways { gone, reload: true, stop: true, ..self })
    }

    /// As they are once the page on its way is given up. None: none is.
    pub fn stopped(self) -> Option<Ways> {
        self.stop.then_some(Ways { gone: 0, stop: false, ..self })
    }

    /// LFE_EVENT_ADDRESS's value.
    pub fn bits(self) -> i32 {
        i32::from(self.by(-1).is_some()) | i32::from(self.by(1).is_some()) << 1
    }
}

/// What a site has for the application.
#[derive(Debug, PartialEq)]
pub enum Said {
    /// Another document is there, in the place of the one before.
    Document(Came),
    /// It goes to another page.
    Navigate(String),
    /// The address of the page in the picture.
    Address(String),
    /// How the one that is there was compiled.
    Compiled(Compiled),
    /// Its title.
    Loaded(String),
    LoadFailed(String),
    Title(String),
    /// By its place in `page::CURSORS`.
    Cursor(u8),
    /// x, y, width, height in CSS pixels.
    Caret(Option<[f32; 4]>),
    /// An address the user asked for that the view does not show.
    Open(String),
    Clipboard(String),
    /// 0 log, 1 warning, 2 error.
    Console(u8, String),
}

/// What a document's compilation took up of the one before (froglight's kept_pages.rs), of how many elements, and how long it
/// was. A page host's word.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Compiled {
    /// `cache`: all of it; `partial`; `all`: nothing, all of it was compiled.
    pub from: &'static str,
    pub reused: u32,
    pub total: u32,
    pub ms: f32,
}

/// A document that came.
#[derive(Debug, PartialEq)]
pub struct Came {
    pub address: String,
    /// It may have what the application gives its origin (`allow`): a page of HTML that nobody else can have written.
    pub sound: bool,
    /// It has its `lilyframe` object from its start.
    pub bound: bool,
}

/// A whole picture, 0xAARRGGBB premultiplied, and where it is not the last one.
pub struct Shown {
    pub canvas: Arc<Pixels>,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub dirty: Vec<Rect>,
}

/// What a turn found.
#[derive(Default)]
pub struct Turned {
    pub picture: Option<Shown>,
    /// In place of it, where `Window::surfaces` says so.
    #[cfg(target_os = "macos")]
    pub given: Option<Given>,
    /// The page there has no picture yet: the one of the page before is to go, its address is another's.
    pub blank: bool,
    pub said: Vec<Said>,
    /// The load the application waits for is answered.
    pub answered: Option<Result<(), String>>,
    /// Nothing runs any more, and why.
    pub ended: Option<String>,
}

/// The view's picture is this one from now on: whoever reads on another thread finds the one before, or this one whole.
pub fn count(gallery: &mut Gallery, picture: Shown) {
    let Shown { canvas, width, height, scale, dirty } = picture;
    if gallery.format == Format::Bgra && gallery.takes_canvas() {
        gallery.lend();
        gallery.take_back(canvas, (width, height), scale, &dirty);
    } else {
        gallery.publish(&canvas, (width, height), scale, &dirty);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_step_starts_where_the_last_one_leads() {
        let two = Ways { back: 2, forward: 1, reload: true, ..Ways::default() };
        assert_eq!((two.bits(), Ways::default().bits(), two.stopped()), (3, 0, None));
        let back = two.by(-1).and_then(|w| w.by(-1)).expect("two are before it");
        assert_eq!((back.gone, back.bits(), back.by(-1)), (-2, 2, None));
        // (Loaded again, or given up, it is the one there that counts.)
        assert_eq!((back.by(0).map(|w| w.gone), back.stopped().map(|w| w.gone)), (Some(0), Some(0)));
        assert_eq!((back.by(3).map(|w| w.gone), back.by(4), back.by(i32::MIN)), (Some(1), None, None));
        assert!(Ways::default().by(0).is_none());
    }

    #[test]
    fn a_picture_is_counted_in_both_orders_of_bytes() {
        let shown = |colour: u32, dirty| Shown {
            canvas: Arc::new(Pixels::new(6, colour)),
            width: 3,
            height: 2,
            scale: 1.0,
            dirty: vec![dirty],
        };
        for (format, bytes) in [(Format::Bgra, [0x33, 0x22, 0x11, 0xFF]), (Format::Rgba, [0x11, 0x22, 0x33, 0xFF])] {
            let mut gallery = Gallery::new(format);
            count(&mut gallery, shown(0xFF00_0000, Rect::whole(3, 2)));
            count(&mut gallery, shown(0xFF11_2233, Rect::whole(3, 2)));
            assert_eq!((gallery.number(), gallery.is_lent()), (2, false));
            assert_eq!(gallery.front()[5].to_le_bytes(), bytes);
            // One that changed nothing has no number of its own.
            count(&mut gallery, Shown { dirty: Vec::new(), ..shown(0xFF11_2233, Rect::whole(3, 2)) });
            assert_eq!((gallery.number(), gallery.front().len()), (2, 6));
        }
    }

    #[test]
    fn an_address_is_told_from_a_path() {
        assert!(is_address("HTTPS://x") && is_address("http://"));
        assert!(!is_address("/a/https://x") && !is_address("example.com") && !is_address("httpé//") && !is_address(""));
    }
}
