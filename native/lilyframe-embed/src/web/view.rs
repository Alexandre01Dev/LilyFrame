//! The view's end of the view link: how large the view is and what the user does over it go to the page host; its finished
//! pictures, the pointer's look and the caret come back. froglight's own end of it is `view_link::Channel`, whose thread wakes
//! by one function for the whole process and whose queue has no limit: here each view has its own.

use std::collections::VecDeque;
use std::io::ErrorKind;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use lilyframe_host::composing::{Composing, TextCaret};
use lilyframe_host::electron::{COMMAND, TO_PAGE};
use lilyframe_host::json::{self, Json};
use lilyframe_host::view_link::{self, Frame, Input, Layout, kind};

use super::Compiled;
use super::host::{End, Shared, WINDOW, lock};
use super::link::{NO_KIND, Room, Socket, read};
use super::surface::{Arrivals, Canvases, Given, Picture, Surface};
use crate::picture::{MAX_DIRTY, Rect, fewer};

/// How the view is, for the page host.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Window {
    pub width: u32,
    pub height: u32,
    pub scale: f32,
    pub visible: bool,
    pub focused: bool,
    pub dark: bool,
    /// Read at the start only.
    pub transparent: bool,
    /// Pictures a second at most.
    pub hz: f32,
    /// Its pictures are handed over in the page host's own surfaces (`Host::given`), and not copied. Read at the start only.
    pub surfaces: bool,
}

/// What the page host tells the application. The last title, cursor and caret only; eight addresses at most.
#[derive(Debug, Clone, PartialEq)]
pub enum Seen {
    Title(String),
    /// By its place in `page::CURSORS`.
    Cursor(u8),
    /// x, y, width, height in CSS pixels; None: nothing is typed in.
    Caret(Option<[f32; 4]>),
    /// The page's scripts ran, `did-finish-load`.
    Loaded,
    /// How the document was compiled.
    Compiled(Compiled),
    /// An address froglight would open in the user's browser, as it came.
    Opens(String),
    /// The page host is ended, by itself or by a rule: why. The last one.
    Ended(String),
}

/// What the application has not taken yet.
#[derive(Default)]
pub struct News {
    pub given: Option<Given>,
    pub compiled: Option<Compiled>,
    pub picture: Option<Picture>,
    pub title: Option<String>,
    pub cursor: Option<u8>,
    pub caret: Option<Option<[f32; 4]>>,
    pub loaded: bool,
    opens: VecDeque<String>,
    ended: Option<String>,
    /// The end is in it, or was taken: nothing comes after.
    pub closed: bool,
}

impl News {
    pub fn is_empty(&self) -> bool {
        let little = self.title.is_none() && self.cursor.is_none() && self.caret.is_none() && !self.loaded;
        little && self.compiled.is_none() && self.given.is_none() && self.picture.is_none() && self.opens.is_empty() && self.ended.is_none()
    }

    pub fn open(&mut self, address: &str) {
        const WAITING: usize = 8;
        if self.opens.len() < WAITING {
            self.opens.push_back(address.to_owned());
        }
    }

    pub fn end(&mut self, why: String) {
        (self.ended, self.closed) = (Some(why), true);
    }

    /// A picture in place of the one not taken, which it changes with all that one did.
    fn show(&mut self, mut picture: Picture) {
        if let Some(was) = self.picture.take() {
            let same = (was.width, was.height, was.scale) == (picture.width, picture.height, picture.scale);
            picture.dirty = if same {
                fewer([was.dirty, picture.dirty].concat(), MAX_DIRTY)
            } else {
                vec![Rect::whole(picture.width, picture.height)]
            };
        }
        self.picture = Some(picture);
    }

    /// Everything but the picture, in the order to be told.
    pub fn take(&mut self) -> Vec<Seen> {
        let mut out = Vec::new();
        out.extend(self.title.take().map(Seen::Title));
        out.extend(self.cursor.take().map(Seen::Cursor));
        out.extend(self.caret.take().map(Seen::Caret));
        out.extend(self.compiled.take().map(Seen::Compiled));
        out.extend(std::mem::take(&mut self.loaded).then_some(Seen::Loaded));
        out.extend(self.opens.drain(..).map(Seen::Opens));
        out.extend(self.ended.take().map(Seen::Ended));
        out
    }
}

/// What waits for the view link's writer.
enum Said {
    Layout(Layout),
    /// With when it was given, by the system's clock.
    Input(Input, u64),
    /// A surface is given back.
    Release(u32),
    /// The page's colours, dark or not: for the main link, by the same thread, so that the application never waits.
    Dark(bool),
    /// For the page itself, likewise.
    Word(String),
}

/// A size the page host was asked for: its pixels, and the view's own.
#[derive(Clone, Copy, PartialEq)]
struct Asked {
    pixels: (i32, i32),
    size: (u32, u32),
    scale: f32,
}

pub struct Out {
    waiting: VecDeque<Said>,
    /// How many of them are words: `site` counts those it lets wait.
    words: usize,
    layout: Layout,
    dark: bool,
    /// The last sizes asked for, the newest last: a picture of another is not shown.
    asked: VecDeque<Asked>,
    pub over: bool,
}

/// More that waits than a page host that reads ever lets wait.
const WAITING: usize = 1024;
/// A view's edge drawn with the mouse asks for 120 sizes a second, and a page may take a second to be laid out: its
/// pictures are then of sizes long past.
const SIZES: usize = 256;

impl Out {
    pub fn new(window: &Window) -> Out {
        // (The colour under a page that has none, RRGGBBAA: a transparent view's is nothing.)
        let background = if window.transparent { 0 } else { 0xFFFF_FFFF };
        let layout = Layout {
            width: 0.0,
            height: 0.0,
            scale: 1.0,
            visible: false,
            focused: false,
            background,
            hz: 0.0,
            origin: (0.0, 0.0),
        };
        let mut out = Out { waiting: VecDeque::new(), words: 0, layout, dark: window.dark, asked: VecDeque::new(), over: false };
        out.window(window);
        out
    }

    /// How the view is now. False: nothing changed.
    pub fn window(&mut self, window: &Window) -> bool {
        let layout = Layout {
            width: window.width as f32,
            height: window.height as f32,
            scale: window.scale,
            visible: window.visible,
            focused: window.focused,
            hz: window.hz,
            ..self.layout
        };
        let (laid_out, coloured) = (self.layout != layout, self.dark != window.dark);
        if coloured {
            self.dark = window.dark;
            self.waiting.push_back(Said::Dark(window.dark));
        }
        if laid_out {
            self.layout = layout;
            let asked = Asked { pixels: layout.pixels(), size: (window.width, window.height), scale: window.scale };
            self.asked.retain(|a| *a != asked);
            self.asked.push_back(asked);
            if self.asked.len() > SIZES {
                self.asked.pop_front();
            }
            match self.waiting.back_mut() {
                Some(Said::Layout(last)) => *last = layout,
                _ => self.waiting.push_back(Said::Layout(layout)),
            }
        }
        laid_out || coloured
    }

    pub fn input(&mut self, input: Input) {
        let now = view_link::now_us();
        // (Only the last of the places the pointer went through one after the other: the page has it at each picture.)
        if let (Input::Move { .. }, Some(Said::Input(last @ Input::Move { .. }, at))) = (&input, self.waiting.back_mut()) {
            (*last, *at) = (input, now);
            return;
        }
        // A message of the view link has 1 MB at most, and a character may be written with six: a long text goes in parts.
        const PART: usize = 128 << 10;
        if let Input::Compose(Composing::Commit { text }) = &input
            && text.len() > PART
        {
            let mut left = text.as_str();
            while !left.is_empty() {
                let part = super::link::cut(left, PART);
                self.waiting.push_back(Said::Input(Input::Compose(Composing::Commit { text: part.to_owned() }), now));
                left = &left[part.len()..];
            }
            return;
        }
        let input = match input {
            Input::Compose(Composing::Mark { text, .. }) if text.len() > PART => {
                Input::Compose(Composing::Mark { text: super::link::cut(&text, PART).to_owned(), from: 0, count: 0 })
            }
            Input::Compose(Composing::Replace { text, from, count }) if text.len() > PART => {
                Input::Compose(Composing::Replace { text: super::link::cut(&text, PART).to_owned(), from, count })
            }
            other => other,
        };
        self.waiting.push_back(Said::Input(input, now));
    }

    pub fn word(&mut self, text: String) {
        self.words += 1;
        self.waiting.push_back(Said::Word(text));
    }

    /// The words that wait, taken.
    #[cfg(test)]
    pub fn take_words(&mut self) -> Vec<String> {
        self.words = 0;
        let all = std::mem::take(&mut self.waiting).into_iter();
        all.filter_map(|said| if let Said::Word(text) = said { Some(text) } else { None }).collect()
    }

    /// The page host does not read any more: more waits for it than ever does.
    pub fn is_full(&self) -> bool {
        self.waiting.len() > WAITING + self.words
    }

    /// The size asked for whose pictures have these pixels, the newest.
    fn asked(&self, pixels: (i32, i32)) -> Option<Asked> {
        self.asked.iter().rev().find(|a| a.pixels == pixels).copied()
    }
}

/// How long a page host's surface may come after the word of it.
const COMES: Duration = Duration::from_millis(100);
/// The messages read while a picture waits to be taken from its surface: one that never stops sending is not waited for.
const AHEAD: u32 = 64;
const ROOM: Room = Room::whole(1 << 20);

/// The view link, on the thread that reads it.
pub struct View {
    pub shared: Arc<Shared>,
    pub arrivals: Arc<Arrivals>,
    /// Where the page host listens.
    pub file: PathBuf,
    pub surfaces: bool,
    pub child: i32,
    pub secret: String,
    pub rendezvous: String,
    pub until: Instant,
}

impl View {
    /// Links to the page host, starts the thread that writes, then reads until the link is closed.
    pub fn run(self) {
        let socket = match self.meet() {
            Ok(Some(socket)) => socket,
            Ok(None) => return,
            Err(why) => return self.shared.end(End::Rule(why)),
        };
        let (shared, to) = (self.shared.clone(), socket.clone());
        if let Err(why) = Shared::thread(&self.shared, "lilyframe web input", 256 << 10, move || write(&shared, &to)) {
            return self.shared.end(End::Rule(why));
        }
        let mut canvases = Canvases::default();
        let mut waiting: Option<Frame> = None;
        let mut ahead = 0;
        loop {
            if ahead >= AHEAD || !socket.ready() {
                if let Some(frame) = waiting.take() {
                    self.show(&mut canvases, &frame);
                }
                ahead = 0;
            }
            let room = |k| if (kind::FRAME..=kind::CARET).contains(&k) { ROOM } else { NO_KIND };
            let heard = match read(&mut socket.until(None), room) {
                Ok(Some((kind, body))) => self.hear(kind, &body, &mut waiting),
                Err(e) if e.kind() == ErrorKind::InvalidData => Err(e.to_string()),
                Ok(None) | Err(_) => return self.shared.end(End::Closed),
            };
            if let Err(why) = heard {
                return self.shared.end(End::Rule(format!("the page's process sent {why}")));
            }
            ahead += u32::from(waiting.is_some());
        }
    }

    fn meet(&self) -> Result<Option<Arc<Socket>>, String> {
        let socket = loop {
            if self.shared.is_over() {
                return Ok(None);
            }
            // (The page host listens before it links to the program: this is the first try, but for one that lies.)
            if let Ok(socket) = UnixStream::connect(&self.file).and_then(Socket::new)
                && socket.peer() == Some(self.child)
            {
                break Arc::new(socket);
            }
            if Instant::now() >= self.until {
                return Err("the page's process gave no way to its pictures".to_owned());
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        if !self.shared.shuts(&socket) {
            return Ok(None);
        }
        // (froglight would give the view to whoever links after us with the secret: there is nothing to link to any more.)
        let _ = std::fs::remove_file(&self.file);
        let hello = view_link::hello_json(&self.secret, u64::from(WINDOW), &self.rendezvous);
        match socket.write(kind::HELLO, &[hello.as_bytes()], Some(self.until)) {
            Ok(()) => Ok(Some(socket)),
            Err(_) => {
                self.shared.end(End::Closed);
                Ok(None)
            }
        }
    }

    /// One message of the page host's; the error is what it is.
    fn hear(&self, kind: u8, body: &[u8], waiting: &mut Option<Frame>) -> Result<(), String> {
        let text = std::str::from_utf8(body).map_err(|_| format!("a message that is no text (kind {kind})"))?;
        let bad = || format!("a message that says nothing (kind {kind})");
        match kind {
            kind::FRAME => {
                let frame = Frame::parse(text).ok_or_else(bad)?;
                // Only the last picture is taken from its surface; the page may draw in the others again.
                if let Some(before) = waiting.replace(frame) {
                    self.arrivals.forget(&before.dropped);
                    self.release(before.surface);
                }
            }
            kind::CURSOR => {
                let said = json::parse_limited(text, 4).and_then(|j| j.get("cursor").and_then(Json::num)).ok_or_else(bad)?;
                // froglight's 0 is the default; its others are the places in `page::CURSORS`, from 1.
                const DEFAULT: u8 = 1;
                const LAST: f64 = 36.0;
                let cursor = if (1.0..=LAST).contains(&said) { said as u8 - 1 } else { DEFAULT };
                self.shared.tell(|news| news.cursor = Some(cursor));
            }
            kind::DROP => {
                json::parse_limited(text, 4).ok_or_else(bad)?;
                self.arrivals.forget(&view_link::parse_drop(text));
            }
            kind::CARET => {
                json::parse_limited(text, 4).ok_or_else(bad)?;
                let place = TextCaret::parse(text).map(|c| [c.place.x, c.place.y, c.place.w, c.place.h]);
                let caret = place.filter(|p| p.iter().all(|v| v.is_finite()));
                self.shared.tell(|news| news.caret = Some(caret));
            }
            // (REGIONS: where a page would have its window dragged. A view has no window.)
            _ => {}
        }
        Ok(())
    }

    /// The picture a page host says it drew: copied from its surface, which is given back at once.
    fn show(&self, canvases: &mut Canvases, frame: &Frame) {
        if self.surfaces {
            return self.give(frame);
        }
        let drawn = self.draw(canvases, frame);
        self.arrivals.forget(&frame.dropped);
        self.release(frame.surface);
        if let Some(picture) = drawn {
            self.shared.tell(|news| news.show(picture));
        }
    }

    /// None: nothing is to be shown, for it is the last picture again, or not one that was asked for. What a page says wrong
    /// here is not a rule broken: a size may be asked for while a picture of another is on its way.
    fn draw(&self, canvases: &mut Canvases, frame: &Frame) -> Option<Picture> {
        let (surface, said, size, scale) = self.asked_for(frame)?;
        canvases.draw(&surface, said, size, scale).ok()?
    }

    /// The surface of a frame, its size as the page host says it, what of it is the view's, and its pixels to a point.
    #[allow(clippy::type_complexity)]
    fn asked_for(&self, frame: &Frame) -> Option<(Arc<Surface>, (u32, u32), (u32, u32), f32)> {
        // (Under the page's own rows there may be a sheet of things apart, which no view of ours asks for.)
        let rows = if frame.page > 0 { frame.page.min(frame.height) } else { frame.height };
        let asked = lock(&self.shared.out).asked((frame.width, rows))?;
        // (The page host rounds a side up, a view to the nearest: the row and the column too many are left out.)
        let size = crate::page::pixels(asked.size.0, asked.size.1, asked.scale);
        let surface = self.arrivals.wait(frame.surface, COMES)?;
        let said = (u32::try_from(frame.width).ok()?, u32::try_from(frame.height).ok()?);
        Some((surface, said, size, asked.scale))
    }

    /// The same, handed over as it is; the one before it, not taken yet, goes back.
    fn give(&self, frame: &Frame) {
        let given = self.asked_for(frame).and_then(|(surface, said, size, _)| {
            let (shared, id) = (Arc::downgrade(&self.shared), frame.surface);
            let back = Box::new(move || {
                if let Some(shared) = shared.upgrade() {
                    shared.say(|out| out.waiting.push_back(Said::Release(id)));
                }
            });
            let whole = size.0 > 0 && size.1 > 0 && size.0 <= said.0 && size.1 <= said.1;
            surface.check(said).ok().filter(|_| whole).map(|_| Given::new(surface, said, size, back))
        });
        self.arrivals.forget(&frame.dropped);
        let Some(given) = given else { return self.release(frame.surface) };
        // (Let go of out of the lock: it says something to the page host.)
        let mut before = Some(given);
        self.shared.tell(|news| std::mem::swap(&mut news.given, &mut before));
        drop(before);
    }

    fn release(&self, surface: u32) {
        self.shared.say(|out| out.waiting.push_back(Said::Release(surface)));
    }
}

/// Writes what waits, on a thread of its own, until the page host is over.
fn write(shared: &Shared, to: &Socket) {
    loop {
        let batch = {
            let mut out = lock(&shared.out);
            loop {
                if out.over {
                    return;
                }
                if !out.waiting.is_empty() {
                    out.words = 0;
                    break std::mem::take(&mut out.waiting);
                }
                out = shared.more.wait(out).unwrap_or_else(std::sync::PoisonError::into_inner);
            }
        };
        for said in batch {
            let main = |kind, text: &str| shared.send(kind, &[text.as_bytes()]);
            let (kind, text) = match said {
                Said::Layout(layout) => (kind::LAYOUT, layout.to_json()),
                Said::Input(input, at) => (kind::INPUT, input.to_json(at)),
                Said::Release(surface) => (kind::RELEASE, format!("{{\"surface\":{surface}}}")),
                Said::Dark(dark) => {
                    if main(COMMAND, &format!("{{\"op\":\"setColorScheme\",\"scheme\":\"{}\"}}", scheme(dark))) {
                        continue;
                    }
                    return;
                }
                Said::Word(text) => {
                    if main(TO_PAGE, &text) {
                        continue;
                    }
                    return;
                }
            };
            // (No time: `Shared::end` frees it, which comes at the latest when too much waits behind it.)
            if to.write(kind, &[text.as_bytes()], None).is_err() {
                return shared.end(End::Closed);
            }
        }
    }
}

/// The page's colours as froglight names them.
pub fn scheme(dark: bool) -> &'static str {
    if dark { "dark" } else { "light" }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: Window =
        Window { width: 801, height: 601, scale: 1.25, visible: true, focused: false, dark: false, transparent: false, hz: 60.0, surfaces: false };

    fn picture(value: u32, size: (u32, u32), dirty: Vec<Rect>) -> Picture {
        let canvas = Arc::new(crate::picture::Pixels::new(size.0 as usize * size.1 as usize, value));
        Picture { canvas, width: size.0, height: size.1, scale: 1.0, dirty }
    }

    #[test]
    fn a_picture_not_taken_hands_its_changes_on() {
        let one = |x| Rect { x, y: 0, width: 1, height: 1 };
        let mut news = News::default();
        assert!(news.is_empty());
        news.show(picture(1, (4, 1), vec![one(0)]));
        news.show(picture(2, (4, 1), vec![one(3)]));
        let mut taken = news.picture.take().unwrap();
        taken.dirty.sort_by_key(|r| r.x);
        assert_eq!((taken.canvas[0], taken.dirty), (2, vec![one(0), one(3)]));
        // Taken: the next one says its own changes only. Another size: the whole.
        news.show(picture(3, (4, 1), vec![one(1)]));
        news.show(picture(4, (2, 2), vec![one(1)]));
        assert_eq!(news.picture.take().unwrap().dirty, vec![Rect::whole(2, 2)]);
        for i in 0..20 {
            news.open(&format!("https://{i}"));
        }
        news.title = Some("t".into());
        news.end("over".into());
        let told = news.take();
        assert!(told.len() == 10 && told[0] == Seen::Title("t".into()) && told[9] == Seen::Ended("over".into()), "{told:?}");
        assert!(news.is_empty());
    }

    #[test]
    fn what_waits_is_joined_where_nothing_is_lost() {
        let mut out = Out::new(&WINDOW);
        assert_eq!(out.waiting.len(), 1);
        assert!(!out.window(&WINDOW));
        for width in 1..=600 {
            out.window(&Window { width, ..WINDOW });
        }
        assert!(out.waiting.len() == 1 && out.asked.len() == SIZES);
        assert_eq!(out.asked(Layout { width: 600.0, ..out.layout }.pixels()).unwrap().size, (600, 601));
        assert!(out.asked((1002, 752)).is_none(), "a size of long ago");
        out.window(&Window { dark: true, ..WINDOW });
        for x in 0..5000 {
            out.input(Input::Move { x: f64::from(x), y: 0.0 });
        }
        assert!(out.waiting.len() == 4 && !out.is_full(), "a layout, the colours, a layout, a move");
        // A long text in parts, whole, no character cut.
        let text = "aé".repeat(200_000);
        out.waiting.clear();
        out.input(Input::Compose(Composing::Commit { text: text.clone() }));
        let mut whole = String::new();
        for said in &out.waiting {
            let Said::Input(input @ Input::Compose(Composing::Commit { text }), at) = said else { panic!("not a text") };
            assert!(input.to_json(*at).len() < 1 << 20);
            whole.push_str(text);
        }
        assert!(whole == text && out.waiting.len() > 1);
    }

    #[test]
    fn a_size_is_found_by_its_pixels() {
        let out = Out::new(&WINDOW);
        // froglight rounds 1001.25 by 751.25 up; the view's own picture is of the nearest.
        let asked = out.asked((1002, 752)).unwrap();
        assert_eq!(crate::page::pixels(asked.size.0, asked.size.1, asked.scale), (1001, 751));
        assert!(out.asked((1001, 751)).is_none());
    }
}
