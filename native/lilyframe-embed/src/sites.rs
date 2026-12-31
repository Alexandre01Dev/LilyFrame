//! Pages of the web for a program that places and draws their pictures itself (FrogLight, for an application whose maker
//! grants it `web-views`): the `Site` a view of the library's has, with its wall, its network and its rules, and no view.
//!
//! Such a page is given nothing of the program's: no `lilyframe` object, no word, no file, no origin that may ask for more;
//! nothing of this machine nor of the local network, even where the user names it; no clipboard, no file to keep, no other
//! program opened. Its cookies and its storage are in memory, its files in a folder that goes with it (`forget`), or at the
//! next start after a crash (`library::Folder`). Its picture is the surface it drew in, or a copy of it (`Window::surfaces`).

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use lilyframe_host::view_link::Input;

use crate::library;
use crate::page::Next;
pub use crate::picture::{Pixels, Rect};
use crate::web::Said;
use crate::web::kit::Kit;
pub use crate::web::{Compiled, Given, Shown, Ways, Window};

/// Whose folders those of these pages are (`library::Folder`): no view has this number.
const FOLDERS: u64 = u64::MAX;

/// What shows the pages: a froglight, which is the program itself or another, and the scripts' library.
#[derive(Clone)]
pub struct Shower(Kit);

impl Shower {
    /// `engine`: None when it is linked into `program`.
    pub fn new(program: &Path, engine: Option<&Path>, bridge: &Path) -> Result<Shower, String> {
        Kit::of(program, engine, bridge).map(Shower)
    }
}

/// What a page has to say.
#[derive(Debug, PartialEq)]
pub enum News {
    /// The address of the page in the picture.
    Address(String),
    Title(String),
    Compiled(Compiled),
    /// It is on its way to another page (true), or there (false).
    Busy(bool),
    /// Another page did not come, or this one ended, and why.
    Failed(String),
    /// A CSS keyword's place in `lilyframe_host`'s order.
    Cursor(u8),
}

pub struct Page {
    site: crate::web::Site,
    address: String,
    /// The document there is not shown yet, nor its address said; how it was compiled waits for that.
    unsaid: bool,
    compiled: Option<Compiled>,
    /// It is not all there: on its way, or its scripts have not run.
    loading: bool,
    busy: bool,
}

/// What a turn of a page found.
#[derive(Default)]
pub struct Turn {
    pub picture: Option<Shown>,
    /// In place of it, where `Window::surfaces` says so.
    pub given: Option<Given>,
    /// It has no picture yet, and the one shown is another page's: it is to go.
    pub blank: bool,
    pub news: Vec<News>,
}

impl Page {
    /// A page not opened yet. `wake`: called on any thread when `turn` has something to find. `near`: a test's own server, on
    /// this machine, may be reached; never for what a user is given.
    pub fn new(shower: &Shower, window: Window, wake: Arc<dyn Fn() + Send + Sync>, near: bool) -> Result<Page, String> {
        let site = crate::web::Site::apart(shower.0.clone(), FOLDERS, window, wake, near)?;
        Ok(Page { site, address: String::new(), unsaid: false, compiled: None, loading: false, busy: false })
    }

    /// Goes to an address of the web, and to nothing else.
    pub fn open(&mut self, address: &str) -> bool {
        let web = crate::web::is_address(address);
        if web {
            self.site.open(address);
        }
        web
    }

    /// Back (below 0), on, or the page there again (0). False: there is nowhere to go.
    pub fn step(&mut self, by: i32) -> bool {
        self.site.step(by).is_some()
    }

    pub fn ways(&self) -> Ways {
        self.site.ways()
    }

    pub fn window(&mut self, window: Window) {
        self.site.window(window);
    }

    /// What the user does over it, in its own points. Nothing before its first picture.
    pub fn input(&mut self, input: Input) {
        self.site.input(input);
    }

    /// Takes what came. Never waits for the network nor for the page.
    pub fn turn(&mut self) -> Turn {
        let turned = self.site.turn();
        let mut news = Vec::new();
        for said in turned.said {
            match said {
                Said::Address(address) => {
                    self.unsaid = false;
                    if address != self.address {
                        self.address.clone_from(&address);
                        news.push(News::Address(address));
                    }
                    news.extend(self.compiled.take().map(News::Compiled));
                }
                // (The first one comes with the page.)
                Said::Title(title) => news.push(News::Title(title)),
                Said::Loaded(title) => {
                    self.loading = false;
                    news.push(News::Title(title));
                }
                Said::Compiled(compiled) if self.unsaid => self.compiled = Some(compiled),
                Said::Compiled(compiled) => news.push(News::Compiled(compiled)),
                Said::LoadFailed(why) => {
                    self.loading = false;
                    news.push(News::Failed(why));
                }
                Said::Document(_) => (self.unsaid, self.compiled, self.loading) = (true, None, true),
                Said::Cursor(cursor) => news.push(News::Cursor(cursor)),
                // (A link for another window, after a press of the user's: this one goes there. Mail and the like open nothing.)
                Said::Open(address) => {
                    if crate::web::is_address(&address) {
                        self.site.follows(&address);
                    }
                }
                Said::Navigate(_) | Said::Caret(_) | Said::Clipboard(_) | Said::Console(..) => {}
            }
        }
        if let Some(why) = turned.ended {
            self.loading = false;
            news.push(News::Failed(why));
        }
        // (`stop`: a document is on its way, whoever asked for it.)
        let busy = self.site.ways().stop || self.loading;
        if std::mem::replace(&mut self.busy, busy) != busy {
            news.push(News::Busy(busy));
        }
        Turn { picture: turned.picture, given: turned.given, blank: turned.blank, news }
    }

    /// When it wants a turn that `wake` does not ask for.
    pub fn next(&self) -> Option<Instant> {
        match self.site.next() {
            Next::At(at) => Some(at),
            _ => None,
        }
    }
}

/// Every folder of these pages goes, now: as the program ends, its pages dropped, where their own threads may not have the time.
pub fn forget() {
    library::remove_folders_at_last(FOLDERS);
}
