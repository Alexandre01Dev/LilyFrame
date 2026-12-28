//! The pages of one origin of a window, in one world of the JS bridge.
//!
//! An iframe's page of the origin of a page that runs scripts gets its window in that page's world, not in one of its own:
//! `parent`, `contentWindow`, `contentDocument` are then the things themselves (HTML's similar-origin window agent). The
//! origins compared are this side's (`View::origin`, never what a page says); one of an opaque origin shares nothing. A page
//! granted the computer's files, terminals or programs shares nothing either: an iframe inherits none of what its page was
//! granted (the audit of 2026-11-25, C3), and would reach it through its page's objects.
//!
//! A script of one page may then call a function of another, which asks this side something as that other page: each page's
//! world is told what its operations are answered from (`Answers`), whichever page's script is under way.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use crate::scripts::{HostData, JsWorld, Running};
use crate::view::View;

/// Makes another page in a world (`JsWorld::pages`): of the realm the bridge named (`frame.blank`), or a new one (0). None
/// once that world is gone.
pub type Pages = Rc<dyn Fn(i32) -> Option<Box<dyn JsWorld>>>;

/// What the host operations of a page's world are answered from: the page's data, its view and its scripts, while they live.
pub struct Answers {
    pub(crate) data: Rc<RefCell<HostData>>,
    view: Cell<*mut View>,
    scripts: Cell<*mut Running>,
    /// The origin its world is for, and its number there (`JsWorld::page_number`); None: it shares its world with no other.
    pub(crate) place: Option<(Rc<str>, i32)>,
}

impl Answers {
    pub(crate) fn new(data: Rc<RefCell<HostData>>, place: Option<(Rc<str>, i32)>) -> Rc<Answers> {
        Rc::new(Answers { data, view: Cell::new(std::ptr::null_mut()), scripts: Cell::new(std::ptr::null_mut()), place })
    }

    /// Where its view and its scripts are now: told at each call into them, and by each view on the way to one of its
    /// iframes' pages (`View::here`), as either may have moved since.
    pub(crate) fn at(&self, view: *mut View, scripts: *mut Running) {
        self.view.set(view);
        self.scripts.set(scripts);
    }

    pub(crate) fn seen_at(&self, view: *mut View) {
        if !self.scripts.get().is_null() {
            self.view.set(view);
        }
    }

    /// Its page goes: nothing is answered any more.
    pub(crate) fn gone(&self) {
        self.at(std::ptr::null_mut(), std::ptr::null_mut());
    }

    pub(crate) fn under_way(&self) -> Option<crate::scripts::UnderWay> {
        let (view, scripts) = (self.view.get(), self.scripts.get());
        (!view.is_null() && !scripts.is_null()).then(|| (self.data.clone(), view, scripts))
    }
}

/// What a page of an iframe is told of its place as it starts: the iframe's element in the DOM of the page around it, and
/// whether it runs none of its scripts (its iframe's sandbox, or there are none: its window is made for the page around).
#[derive(Clone, Copy, Default)]
pub(crate) struct Shown {
    pub element: Option<i32>,
    pub scriptless: bool,
    /// Its window is there already, a script having made it for an iframe's empty page and put something in it: the page is
    /// that one (`__lily_attach`), not one to read.
    pub written: bool,
    /// The HTTP status of the answer it came in; 0, not known (the navigation's `responseStatus`).
    pub status: u16,
}

/// An iframe's empty page in which a script put something (`frame.blank`): the iframe's element in the page of serial
/// `around`, the realm the bridge named, the mode of its document (1 quirks, 2 limited, 0 none).
#[derive(Clone, Copy)]
pub(crate) struct Written {
    pub around: u64,
    pub element: i32,
    pub realm: i32,
    pub mode: u8,
    /// How many turns it waited for its iframe to be in the page's view.
    pub waited: u8,
}

/// The pages of a window by their serials (`View::serial`), the worlds that take more pages by their origins, and which
/// element of its page's DOM each iframe is.
#[derive(Default)]
pub(crate) struct Families {
    worlds: RefCell<Vec<(Rc<str>, Pages)>>,
    pages: RefCell<HashMap<u64, Weak<Answers>>>,
    elements: RefCell<HashMap<u64, Shown>>,
    written: RefCell<Vec<Written>>,
}

impl Families {
    /// A page of origin `key` runs in a world that takes others.
    pub(crate) fn begin(&self, key: &Rc<str>, pages: Pages) {
        let mut worlds = self.worlds.borrow_mut();
        worlds.retain(|(k, _)| k != key);
        worlds.push((key.clone(), pages));
    }

    /// Whether a page of origin `key` would find a world to live in.
    pub(crate) fn has(&self, key: &str) -> bool {
        self.worlds.borrow().iter().any(|(k, _)| &**k == key)
    }

    /// A page made in the world of origin `key`, of the realm the bridge named or a new one. (A world gone is forgotten.)
    pub(crate) fn page(&self, key: &str, realm: i32) -> Option<Box<dyn JsWorld>> {
        let make = self.worlds.borrow().iter().find(|(k, _)| &**k == key).map(|(_, make)| make.clone())?;
        let page = make(realm);
        if page.is_none() {
            self.worlds.borrow_mut().retain(|(k, _)| &**k != key);
        }
        page
    }

    pub(crate) fn seat(&self, serial: u64, answers: &Rc<Answers>) {
        let mut pages = self.pages.borrow_mut();
        pages.retain(|_, a| a.strong_count() > 0);
        pages.insert(serial, Rc::downgrade(answers));
    }

    pub(crate) fn answers(&self, serial: u64) -> Option<Rc<Answers>> {
        self.pages.borrow().get(&serial)?.upgrade()
    }

    /// The number of the page of this serial in the world of origin `key`; -1 when it is not there.
    pub(crate) fn number(&self, serial: u64, key: &str) -> i32 {
        self.answers(serial).and_then(|a| a.place.as_ref().filter(|(k, _)| &**k == key).map(|(_, n)| *n)).unwrap_or(-1)
    }

    pub(crate) fn show(&self, serial: u64, shown: Shown) {
        self.elements.borrow_mut().insert(serial, shown);
    }

    pub(crate) fn shown(&self, serial: u64) -> Shown {
        self.elements.borrow().get(&serial).copied().unwrap_or_default()
    }

    pub(crate) fn write(&self, written: Written) {
        self.written.borrow_mut().push(written);
    }

    /// Those in the page of serial `around`.
    pub(crate) fn take_written(&self, around: u64) -> Vec<Written> {
        let mut all = self.written.borrow_mut();
        let (these, others) = std::mem::take(&mut *all).into_iter().partition(|w| w.around == around);
        *all = others;
        these
    }

    /// The iframe of this serial is gone.
    pub(crate) fn forget(&self, serial: u64) {
        self.elements.borrow_mut().remove(&serial);
    }
}

/// What pages that share a world have in common: their origin; for files, which have none, the site's folder they are in, as
/// this engine has always taken the pages of one site. None: a page that shares with none (an opaque origin's, one of an
/// app's own scheme). `around`: the page around's, which an `about:` page of its origin (a srcdoc's) is of.
pub(crate) fn key_of(origin: &str, href: &str, root: Option<&str>, around: Option<&str>) -> Option<Rc<str>> {
    let scheme = |s: &str| href.get(..s.len()).is_some_and(|h| h.eq_ignore_ascii_case(s));
    match origin {
        "" => None,
        "null" if scheme("about:") => around.map(Rc::from),
        "null" if scheme("file:") => root.map(|r| format!("file {}", r.replace('\\', "/").trim_end_matches('/')).into()),
        "null" => None,
        web => Some(web.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::key_of;

    #[test]
    fn pages_share_a_world_by_their_origin_alone() {
        let key = |origin, href, root, around| key_of(origin, href, root, around).map(|k| k.to_string());
        assert_eq!(key("https://a.test", "https://a.test/x", None, None).as_deref(), Some("https://a.test"));
        // A srcdoc's is its page's; an opaque one's is nobody's, whatever its address.
        assert_eq!(key("https://a.test", "about:srcdoc", None, Some("https://b.test")).as_deref(), Some("https://a.test"));
        assert_eq!(key("", "https://a.test/x", None, Some("https://a.test")), None);
        // The files of one site's folder; never an app's own scheme, whose origins this side does not tell apart.
        assert_eq!(key("null", "file:///C:/site/a.html", Some("C:\\site\\"), None).as_deref(), Some("file C:/site"));
        assert_eq!(key("null", "about:srcdoc", None, Some("file C:/site")).as_deref(), Some("file C:/site"));
        assert_eq!(key("null", "app://one/a.html", Some("C:/site"), None), None);
    }
}
