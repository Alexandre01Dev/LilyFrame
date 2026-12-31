//! A site in a view: the web it asks (`Web`, for as long as the view shows pages of the web) and the process that shows its
//! document (`Host`, one for each document). It belongs to the page's thread, which calls `turn` when it is woken; nothing
//! here waits for the network nor for the page.
//!
//! The picture, the address and the hands go together. While another document is on its way, the one before is there, with
//! all three; once that one has come, the picture stays and the hands go nowhere until its first picture.

use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use super::answer::{Allows, Heard, Places, Visit, Web, Word};
use super::hands::Hands;
pub use super::host::Window;
use super::host::{Host, Kit, SANDBOX, Seen};
use super::kept::Kept;
use super::meet::{Place, Wake};
use super::steps::{Into, Step, Steps};
use super::{Came, Said, Shown, Turned, Ways};
use lilyframe_host::view_link::Input;

use crate::library::{self, Folder};
use crate::page::{self, Next};
use crate::picture::{Pixels, Rect};
use crate::said::Line;
use crate::view::Command;

/// How long a document may take to be drawn before the view is blank, and its.
const BLANK: Duration = Duration::from_secs(5);
/// Without a picture or a word for as long, a page is still.
const QUIET: Duration = Duration::from_millis(100);
/// Documents that send the view elsewhere by themselves before anyone has seen them, one after the other: more is a circle.
/// (Not so many in so long, as for the application's own pages: each is a process to start, which takes what it takes.)
const HURRIED: u32 = 10;
const SEEN: Duration = Duration::from_secs(1);
/// The application's words a page was sent and did not say it took: more wait here, where the application is told that they
/// are too many.
const MOST_SENT: usize = 1024;
const MOST_SENT_BYTES: usize = 4 << 20;
/// "default", in `page::CURSORS`.
const ARROW: u8 = 1;

/// Whether this machine shows pages of the web; a sentence says why not.
pub fn there() -> Result<(), String> {
    kit().map(|_| ())
}

/// What a page host is made of, its wall included: without one there is no page of the web.
fn kit() -> Result<Kit, String> {
    static KIT: OnceLock<Kit> = OnceLock::new();
    if let Some(kit) = KIT.get() {
        return Ok(kit.clone());
    }
    walled_in()?;
    let (told, own, bridge) = (library::page_host(), library::own_file(), library::bridge_file()?);
    let kit = Kit::find(told.as_deref(), own.as_deref(), &bridge)?;
    // (Asked before `lfe_init`, it settles nothing.)
    Ok(if library::settled() { KIT.get_or_init(|| kit).clone() } else { kit })
}

/// Whether this machine closes a page host in.
fn walled_in() -> Result<(), String> {
    if !cfg!(target_arch = "aarch64") {
        // (Its graphics drivers have names the wall does not know: a page host ends there without a picture.)
        return Err("pages of the web are shown on Macs with Apple's own processors only so far".to_owned());
    }
    if !Path::new(SANDBOX).is_file() {
        return Err(format!("pages of the web need {SANDBOX}, which closes them in: this system does not have it"));
    }
    Ok(())
}

pub struct Site {
    kit: Kit,
    web: Arc<Web>,
    wake: Wake,
    window: Window,
    /// The process of the document there; None: it ended, or nothing has come yet.
    host: Option<Host>,
    /// The document there, by its number.
    here: u64,
    address: String,
    title: String,
    since: Instant,
    /// Its scripts ran, and what it asked for first is there.
    loaded: bool,
    /// The picture is its own: its address was told, the hands go to it.
    open: bool,
    /// When it was told that it is there.
    told: Option<Instant>,
    /// Its page takes words; those sent that it had not taken when it said the last line heard, by their size and by the value
    /// they set. The first of them it has taken since, as many as `freed`; how many bytes the others have.
    ready: bool,
    sent: VecDeque<(usize, Option<String>)>,
    freed: usize,
    sent_bytes: usize,
    steps: Steps,
    /// The last document asked for, and whether it is on its way; where it goes among the steps.
    asked: u64,
    coming: bool,
    into: Into,
    /// The one the application asked for last, until it comes.
    wanted: Option<(Into, Step)>,
    /// It was given up at the application's word.
    stopped: bool,
    /// The application asked for that one; else the document there did, after a press of the user's or by itself.
    ours: bool,
    meant: bool,
    /// A load of the application's has no answer yet.
    waited: bool,
    /// The documents before this one that nobody had the time to see.
    hurried: u32,
    hands: Hands,
    /// Nothing of this machine nor of the local network is reached, whoever names it (`Site::apart`).
    far: bool,
    /// What its pages' compilations leave for their next load; None: nothing is kept.
    kept: Option<Kept>,
    /// When something last happened to it, and its last picture.
    busy: Instant,
    pictured: Option<Instant>,
    moving: bool,
}

// (A view's page may be ended by another thread than its own, once that one is gone.)
const _: () = {
    const fn sent<T: Send>() {}
    sent::<Site>();
};

impl Site {
    pub fn new(view: u64, window: Window) -> Result<Site, String> {
        Ok(Site::with(kit()?, view, window))
    }

    fn with(kit: Kit, view: u64, window: Window) -> Site {
        // (This view only: the other pages of the process have nothing to look for.)
        let wake: Wake = Arc::new(move || {
            if let Ok(v) = crate::view::find(view) {
                v.news();
            }
        });
        let allows = move |origin: &str| crate::view::find(view).is_ok_and(|v| v.state().bound.allowed.of(origin).is_some());
        Site::made(kit, view, window, wake, Box::new(allows))
    }

    /// One of a program that has no view of the library's (`crate::sites`): it is given nothing of the program's, and reaches
    /// nothing of this machine nor of the local network, unless `near` (a test's own server). `folders`: whose its folders are.
    pub fn apart(kit: Kit, folders: u64, window: Window, wake: Wake, near: bool) -> Result<Site, String> {
        walled_in()?;
        let mut site = Site::made(kit, folders, window, wake, Box::new(|_| false));
        (site.far, site.kept) = (!near, Some(Kept::default()));
        Ok(site)
    }

    fn made(kit: Kit, view: u64, window: Window, wake: Wake, allows: Allows) -> Site {
        let places: Places = Box::new(move || {
            let folder = Folder::new(view).map_err(|e| format!("a folder for a page of the web could not be made: {e}"))?;
            let path = folder.path().to_owned();
            Place::new(&path, Box::new(folder))
        });
        let (now, web) = (Instant::now(), Web::new(places, wake.clone()));
        let _ = web.allows.set(allows);
        Site {
            kit,
            web,
            wake,
            window,
            host: None,
            here: 0,
            address: String::new(),
            title: String::new(),
            since: now,
            loaded: false,
            open: false,
            told: None,
            ready: false,
            sent: VecDeque::new(),
            freed: 0,
            sent_bytes: 0,
            steps: Steps::default(),
            asked: 0,
            coming: false,
            into: Into::Next,
            wanted: None,
            stopped: false,
            ours: false,
            meant: false,
            waited: false,
            hurried: 0,
            hands: Hands::default(),
            far: false,
            kept: None,
            busy: now,
            pictured: None,
            moving: false,
        }
    }

    /// The application opens an address. The document there stays until that one has come.
    pub fn open(&mut self, address: &str) {
        self.wants(Into::Next, Step { address: address.to_owned(), home: !self.far });
        self.go(Visit { address: address.to_owned(), from: None, form: None });
    }

    /// The application goes back (below 0) or forward among the documents shown, from the one on its way when it is one of
    /// them; or loads the one there again (0). Its address, and whether a load of the application's had no answer yet: it is
    /// this one now. None: nowhere to go.
    pub fn step(&mut self, by: i32) -> Option<(String, bool)> {
        // (Nothing is there, and the last one asked for did not come: that one again.)
        let again = self.wanted.clone().filter(|_| by == 0 && self.host.is_none());
        let by = if by == 0 { 0 } else { by.saturating_add(self.gone()) };
        let (into, step) = again.or_else(|| self.steps.by(by))?;
        let waited = self.give_up();
        self.wants(into, step.clone());
        self.goes_again(step.clone());
        Some((step.address, waited))
    }

    /// `Ways::gone`.
    fn gone(&self) -> i32 {
        if self.coming { self.steps.to(self.into) } else { 0 }
    }

    fn wants(&mut self, into: Into, step: Step) {
        (self.ours, self.meant, self.waited) = (true, true, true);
        self.hurried = 0;
        (self.into, self.wanted) = (into, Some((into, step)));
    }

    /// Gives up the document on its way.
    pub fn stop(&mut self) {
        if std::mem::take(&mut self.coming) {
            self.web.stop();
            self.stopped = true;
        }
    }

    /// What the user may do.
    pub fn ways(&self) -> Ways {
        let (back, forward) = self.steps.around();
        let reload = self.steps.by(0).is_some() || self.wanted.is_some();
        Ways { back, forward, gone: self.gone(), reload, stop: self.coming }
    }

    /// Whether a document the application asked for is on its way.
    pub fn waits(&self) -> bool {
        self.waited && self.coming
    }

    /// Whether the document there is the one the application asked for, until it is seen.
    pub fn is_waited_for(&self) -> bool {
        self.waited
    }

    /// The application waits for something else from now on. Whether a load of its had no answer yet: this is it.
    pub fn give_up(&mut self) -> bool {
        std::mem::take(&mut self.waited)
    }

    /// It asks for another page than one the user went to: the one on its way does not come. As `give_up`.
    pub fn leaves(&mut self) -> bool {
        if std::mem::take(&mut self.coming) {
            self.web.stop();
        }
        (self.stopped, self.wanted) = (false, None);
        self.give_up()
    }

    fn go(&mut self, visit: Visit) {
        self.asked += 1;
        (self.coming, self.stopped) = (true, false);
        if self.far && visit.from.is_none() { self.web.go_away(self.asked, visit) } else { self.web.go(self.asked, visit) }
    }

    fn goes_again(&mut self, step: Step) {
        self.asked += 1;
        (self.coming, self.stopped) = (true, false);
        self.web.again(self.asked, step.address, step.home);
    }

    pub fn window(&mut self, window: Window) {
        if window == self.window {
            return;
        }
        (self.window, self.busy) = (window, Instant::now());
        if let Some(host) = &self.host {
            host.window(window);
        }
    }

    /// What the user does. `paste`: the text the application gave for a paste.
    pub fn takes(&mut self, command: Command, paste: impl FnOnce() -> Option<String>) {
        let Some(host) = self.host.as_ref().filter(|_| self.open) else { return };
        let now = Instant::now();
        for input in self.hands.of(command, now, paste) {
            host.input(input);
            self.busy = now;
        }
    }

    /// An address the page there wanted in a window of its own (`Said::Open`), in its place: the page asks for it, not the
    /// application, whose word would have another site's strictest cookies sent.
    pub fn follows(&mut self, address: &str) {
        (self.ours, self.meant, self.hurried, self.into) = (false, true, 0, Into::Next);
        self.go(Visit { address: address.to_owned(), from: Some(self.here), form: None });
    }

    /// What the user does, as froglight itself takes it.
    pub fn input(&mut self, input: Input) {
        if let Some(host) = self.host.as_ref().filter(|_| self.open) {
            host.input(input);
            self.busy = Instant::now();
        }
    }

    // ---- What the application and the page say to each other (`guest`). ----

    /// Looks at what the page took. (Its lines before that may wait, for the page to take the answers to others.)
    pub fn frees(&mut self) {
        let took = self.web.takes(self.here).min(self.sent.len() - self.freed);
        self.sent_bytes -= self.sent.iter().skip(self.freed).take(took).map(|(bytes, _)| bytes).sum::<usize>();
        self.freed += took;
    }

    /// Whether a word of so many bytes may be sent to the page now.
    pub fn has_room(&self, bytes: usize) -> bool {
        let sent = self.sent.len() - self.freed;
        let little = sent == 0 || self.sent_bytes.saturating_add(bytes) <= MOST_SENT_BYTES;
        self.ready && self.host.is_some() && sent < MOST_SENT && little
    }

    /// Sends one: what it is, its parts as a JSON array, and the name of the value it `sets`.
    pub fn tells(&mut self, channel: &str, payload: &str, sets: Option<String>) {
        let Some(host) = &self.host else { return };
        host.word(format!("{{\"t\":\"lfe\",\"c\":\"{channel}\",\"p\":{payload}}}"));
        self.sent.push_back((payload.len(), sets));
        self.sent_bytes += payload.len();
        self.busy = Instant::now();
    }

    /// Whether the page is about to be given the value `name`: what it says of it is of the one before.
    pub fn sets(&self, name: &str) -> bool {
        self.sent.iter().any(|(_, sets)| sets.as_deref() == Some(name))
    }

    /// The next line the page said, and its number. Nothing before its address was told.
    pub fn word(&mut self) -> Option<(i64, Line)> {
        while self.open {
            match self.web.word(self.here)? {
                Word::Said { number, line, .. } => return Some((number, line)),
                Word::Took(count) => {
                    self.frees();
                    // (More than it was sent, it says what is not so.)
                    let count = count.min(self.freed);
                    self.sent.drain(..count);
                    self.freed -= count;
                    self.busy = Instant::now();
                }
            }
        }
        None
    }

    /// Whether `word` has one to give.
    pub fn has_words(&self) -> bool {
        self.open && self.web.has_words(self.here)
    }

    /// Something about the page, on its console: so many a second (`Web::line`).
    pub fn warns(&self, text: &str) {
        self.web.line(self.here, 1, text);
    }

    /// Takes what came, and starts the process of a document that did. Never under the view's lock.
    pub fn turn(&mut self) -> Turned {
        let mut t = Turned::default();
        if std::mem::take(&mut self.stopped) {
            self.gives_up(&mut t, "the page on its way was stopped (lfe_view_go)".to_owned());
        }
        for heard in self.web.heard() {
            self.hears(&mut t, heard);
        }
        let Some(host) = &self.host else { return t };
        self.ready = self.ready || self.web.is_ready(self.here);
        let (picture, given, seen) = (host.picture(), host.given(), host.seen());
        let mut ended = None;
        for seen in seen {
            match seen {
                Seen::Title(title) => {
                    self.title = title;
                    if self.told.is_some() {
                        t.said.push(Said::Title(self.title.clone()));
                    }
                }
                Seen::Cursor(cursor) => t.said.push(Said::Cursor(cursor)),
                Seen::Caret(caret) => t.said.push(Said::Caret(caret)),
                Seen::Loaded => self.loaded = true,
                Seen::Compiled(compiled) => t.said.push(Said::Compiled(compiled)),
                Seen::Opens(address) => {
                    if self.gesture() && self.web.may_open(self.here, &address) {
                        t.said.push(Said::Open(address));
                    }
                }
                Seen::Ended(why) => ended = Some(why),
            }
            self.busy = Instant::now();
        }
        if picture.is_some() || given.is_some() {
            let now = Instant::now();
            self.moving = self.pictured.is_some_and(|at| now.duration_since(at) < QUIET);
            (self.pictured, self.busy) = (Some(now), now);
            t.given = given;
            t.picture = picture.map(|p| Shown { canvas: p.canvas, width: p.width, height: p.height, scale: p.scale, dirty: p.dirty });
            self.is_there(&mut t);
        } else if ended.is_none() {
            // A hidden page is not drawn: it is there once it has run.
            let hidden = !self.window.visible && self.loaded;
            if !self.open && (hidden || self.since.elapsed() >= BLANK) {
                // (Who draws from surfaces draws a page's colour under it.)
                t.picture = (!self.window.surfaces).then(|| self.blank());
                self.opens(&mut t);
            }
            if hidden {
                self.is_there(&mut t);
            }
        }
        if let Some(why) = ended {
            self.host = None;
            // (One on its way takes its place, or says why not.)
            if !self.coming {
                self.fail(&mut t, why);
            }
        }
        if self.busy.elapsed() >= QUIET {
            self.moving = false;
        }
        t
    }

    fn hears(&mut self, t: &mut Turned, heard: Heard) {
        match heard {
            Heard::Document(document) if self.has_come(document.number) => {
                (self.here, self.address) = (document.number, document.address.clone());
                self.title.clear();
                (self.loaded, self.open, self.ready, self.moving) = (false, false, false, false);
                self.sent.clear();
                (self.freed, self.sent_bytes, self.wanted) = (0, 0, None);
                self.steps.came(self.into, Step { address: document.address.clone(), home: document.home });
                let came = Came { address: document.address.clone(), sound: document.sound, bound: document.bound };
                t.said.push(Said::Document(came));
                (self.since, self.busy, self.pictured, self.told) = (Instant::now(), Instant::now(), None, None);
                self.hands = Hands::default();
                t.said.extend([Said::Cursor(ARROW), Said::Caret(None)]);
                // (The one before is ended first: one process a view.)
                self.host = None;
                let mut document = document;
                if let Some(kept) = &mut self.kept {
                    kept.take();
                    document.kept = document.may_keep.then(|| kept.give(&document.address, &document.place));
                }
                match Host::start(&self.kit, document, self.window, self.wake.clone()) {
                    Ok(host) => self.host = Some(host),
                    Err(why) => self.fail(t, why),
                }
            }
            Heard::Failed(number, why) if self.has_come(number) => self.gives_up(t, why),
            Heard::File(number, address) if self.has_come(number) => {
                // (Nobody is there to keep it for a page that stands apart: handed over, it was gone to again, a file each time, and
                // its server was asked for it without end.)
                if self.ours {
                    self.fail(t, format!("{address} is a file to keep, not a page to show"));
                } else if self.kept.is_some() {
                    t.said.push(Said::LoadFailed("a file to keep, not a page to show".to_owned()));
                } else if self.meant && self.web.may_open(self.here, &address) {
                    t.said.push(Said::Open(address));
                } else {
                    t.said.push(Said::Console(1, format!("a file nobody asked for is not taken: {address}")));
                }
            }
            Heard::Goes(number, visit) if self.may_go(number) => {
                let into = if self.web.replaces(number) { Into::Same } else { Into::Next };
                self.goes(t, visit.address.clone(), into, |s| s.go(visit));
            }
            Heard::Steps(number, by) if self.may_go(number) => {
                if let Some((into, step)) = self.steps.by(by) {
                    self.goes(t, step.address.clone(), into, |s| s.goes_again(step));
                }
            }
            Heard::Address(number, address) if number == self.here => {
                self.steps.readdressed(&address);
                self.address = address;
                if self.open {
                    t.said.push(Said::Address(self.address.clone()));
                }
            }
            Heard::Copied(number, text) if number == self.here && self.gesture() => t.said.push(Said::Clipboard(text)),
            Heard::Console(number, level, text) if number == self.here => t.said.push(Said::Console(level, text)),
            _ => {}
        }
    }

    /// Whether it is the document asked for last: it is on its way no more.
    fn has_come(&mut self, number: u64) -> bool {
        number == self.asked && std::mem::take(&mut self.coming)
    }

    /// (The application's own word comes before the page's, which would take its place.)
    fn may_go(&self, number: u64) -> bool {
        number == self.here && !(self.coming && self.ours)
    }

    /// The document there sends the view elsewhere.
    fn goes(&mut self, t: &mut Turned, address: String, into: Into, go: impl FnOnce(&mut Site)) {
        let meant = self.gesture();
        let seen = meant || self.told.is_some_and(|at| at.elapsed() >= SEEN);
        if !seen && self.hurried >= HURRIED {
            let said = format!("the page goes from page to page without end: {address} is not loaded");
            return t.said.push(Said::Console(2, said));
        }
        self.hurried = if seen { 0 } else { self.hurried + 1 };
        (self.ours, self.meant) = (false, meant);
        // (Nobody goes back to a page that left by itself before it was seen: it would leave again.)
        self.into = if into == Into::Next && !seen { Into::Same } else { into };
        t.said.push(Said::Navigate(address));
        go(self);
    }

    /// The view is the document's from now on.
    fn opens(&mut self, t: &mut Turned) {
        if !std::mem::replace(&mut self.open, true) {
            t.blank = t.picture.is_none() && t.given.is_none();
            t.said.push(Said::Address(self.address.clone()));
        }
    }

    fn is_there(&mut self, t: &mut Turned) {
        self.opens(t);
        if self.told.is_none() {
            self.told = Some(Instant::now());
            t.said.push(Said::Loaded(self.title.clone()));
            // (Not for one the application asked for since: it is waited for still.)
            if !(self.coming && self.ours) {
                self.answer(t, Ok(()));
            }
        }
    }

    fn blank(&self) -> Shown {
        let (width, height) = page::pixels(self.window.width, self.window.height, self.window.scale);
        let colour = if self.window.transparent { 0 } else { 0xFFFF_FFFF };
        Shown {
            canvas: Arc::new(Pixels::new(width as usize * height as usize, colour)),
            width,
            height,
            scale: self.window.scale,
            dirty: vec![Rect::whole(width, height)],
        }
    }

    fn gesture(&self) -> bool {
        self.host.as_ref().is_some_and(Host::gesture)
    }

    /// The document asked for does not come. One that is there stays.
    fn gives_up(&mut self, t: &mut Turned, why: String) {
        if self.ours || self.host.is_none() {
            self.fail(t, why);
        } else {
            t.said.push(Said::LoadFailed(why));
        }
    }

    fn fail(&mut self, t: &mut Turned, why: String) {
        t.said.push(Said::LoadFailed(why.clone()));
        match self.host {
            Some(_) => self.wanted = None,
            None => t.ended = Some(why.clone()),
        }
        self.answer(t, Err(why));
    }

    fn answer(&mut self, t: &mut Turned, how: Result<(), String>) {
        if self.give_up() {
            t.answered = Some(how);
        }
    }

    /// Whether other pictures follow the last one.
    pub fn moves(&self) -> bool {
        self.moving
    }

    /// Whether nothing is about to change the picture, as far as is known.
    pub fn is_idle(&self) -> bool {
        let still = || self.told.is_some() && self.loaded && self.busy.elapsed() >= QUIET;
        !self.coming && (self.host.is_none() || still() && self.sent.is_empty() && !self.web.has_words(self.here))
    }

    /// When it wants a turn that nobody wakes it for.
    pub fn next(&self) -> Next {
        let now = Instant::now();
        if self.host.is_none() {
            return Next::Never;
        }
        let blank = (!self.open).then_some(self.since + BLANK);
        // (Then it is told to be still.)
        let still = Some(self.busy + QUIET).filter(|at| *at > now);
        blank.into_iter().chain(still).min().map_or(Next::Never, Next::At)
    }
}

/// A page without a process, for the tests of `guest`: they say what it says, and look at what it is sent.
#[cfg(test)]
impl Site {
    pub fn of_nobody(view: u64) -> Site {
        let window =
            Window { width: 10, height: 10, scale: 1.0, visible: true, focused: true, dark: false, transparent: false, hz: 60.0, surfaces: false };
        let mut site = Site::with(Kit { read: "".into(), program: "".into(), engine: None, bridge: "".into() }, view, window);
        (site.host, site.open) = (Some(Host::of_nobody(window)), true);
        site
    }

    /// Another document is there; its page takes nothing yet.
    pub fn shows(&mut self, number: u64) {
        (self.here, self.ready) = (number, false);
        self.sent.clear();
        (self.freed, self.sent_bytes) = (0, 0);
        self.web.knows(number);
    }

    pub fn is_ready(&mut self) {
        self.ready = true;
    }

    pub fn says(&self, number: i64, line: &str) {
        self.web.says(self.here, number, line);
    }

    pub fn took(&self, count: usize) {
        self.web.took(self.here, count);
    }

    pub fn is_sent(&self) -> Vec<String> {
        self.host.as_ref().map(Host::take_words).unwrap_or_default()
    }
}

impl Drop for Site {
    fn drop(&mut self) {
        self.host = None;
        self.web.end();
    }
}
