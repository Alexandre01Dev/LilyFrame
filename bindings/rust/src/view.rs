//! A view: a page shown in the application.

use std::marker::PhantomData;
use std::ops::Range;
use std::path::Path;
use std::time::Duration;

use crate::error::Error;
use crate::event::Event;
use crate::input::{Button, Key, KeyAction, Mods, WheelUnit, bits};
use crate::native::{BUFFER_TOO_SMALL, Handle, Held, INVALID_VIEW, RawOptions, SURFACE_PIXELS};
use crate::picture::{Format, Picture};

/// Tells the application's own loop that a view has something for it: an event, a picture, or a reason to update it. It is
/// called from any thread, at most once until the application polls or updates, and must only post to that loop: an update,
/// a wait or a close from inside it is [`Status::Busy`](crate::Status::Busy). A panic in it is stopped there.
pub type Wake = Box<dyn Fn() + Send + Sync>;

bits! {
    /// What a page may reach beyond its folder: nothing by default.
    Grants {
        /// The web: pictures, fonts, styles, fetch, sockets.
        NETWORK = 1;
        /// A script writes the clipboard during the user's gesture (`Event::Clipboard`).
        CLIPBOARD_WRITE = 2;
        /// IndexedDB is kept in `Library::data`; without this it is gone with the page.
        STORAGE = 4;
        /// A page whose logic is Froglet, loaded as any other page is, runs it as native code, with the application's own
        /// powers: only for pages the application ships. (What a [`Page`](crate::Page) opens needs no grant.)
        NATIVE_LOGIC = 8;
    }
}

/// The colours the page is asked for (`prefers-color-scheme`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum ColorScheme {
    #[default]
    Light = 0,
    Dark = 1,
}

/// How a view is made.
pub struct ViewOptions {
    /// CSS pixels, at least 1.
    pub width: u32,
    /// CSS pixels, at least 1.
    pub height: u32,
    /// The picture's pixels per CSS pixel, 0.25 to 8.
    pub scale: f32,
    /// What the page does not paint stays transparent; else it is white.
    pub transparent: bool,
    /// The page's scripts run.
    pub scripts: bool,
    /// Development: what a [`Page`](crate::Page) or a [`Script`](crate::Script) opened is loaded again when its files are
    /// saved, its values kept. What a build says goes to the standard error, with the file, the line and the column.
    pub watch: bool,
    /// What the page may reach beyond its folder.
    pub grants: Grants,
    /// The order of the pictures' bytes.
    pub format: Format,
    /// The colours the page is asked for.
    pub color_scheme: ColorScheme,
    /// A threaded view: the most pictures a second while the page moves. 0: 60.
    pub max_fps: u32,
    /// How many threads may draw a picture together. 0: one, up to four for a threaded view.
    pub draw_threads: u32,
    /// Tells the application that there is something for it. None: the application polls.
    pub wake: Option<Wake>,
}

impl Default for ViewOptions {
    fn default() -> ViewOptions {
        ViewOptions {
            width: 800,
            height: 600,
            scale: 1.0,
            transparent: false,
            scripts: true,
            watch: false,
            grants: Grants::NONE,
            format: Format::Bgra,
            color_scheme: ColorScheme::Light,
            max_fps: 0,
            draw_threads: 0,
            wake: None,
        }
    }
}

const FLAG_TRANSPARENT: u32 = 1;
const FLAG_NO_SCRIPTS: u32 = 2;
const FLAG_THREADED: u32 = 4;
const FLAG_WATCH: u32 = 8;

const WAIT_LOADED: u32 = 1;
const WAIT_IDLE: u32 = 2;

fn create<D: Driver>(options: ViewOptions) -> Result<View<D>, Error> {
    let flag = |on: bool, bit: u32| if on { bit } else { 0 };
    let raw = RawOptions {
        flags: flag(options.transparent, FLAG_TRANSPARENT)
            | flag(!options.scripts, FLAG_NO_SCRIPTS)
            | flag(D::THREADED, FLAG_THREADED)
            | flag(options.watch, FLAG_WATCH),
        width: options.width,
        height: options.height,
        scale: options.scale,
        format: options.format as u32,
        grants: options.grants.0,
        color_scheme: options.color_scheme as u32,
        max_fps: options.max_fps,
        draw_threads: options.draw_threads,
    };
    Ok(View { handle: Handle::create(&raw, options.wake)? })
}

/// Who runs a page: [`Driven`] or [`Threaded`].
pub trait Driver: 'static {
    #[doc(hidden)]
    const THREADED: bool;
}

/// Which functions a page takes from the application: any, when it stays on the application's thread; those that are `Send`,
/// when a thread of the library's runs it.
#[diagnostic::on_unimplemented(
    message = "a function given to a threaded page must be `Send`",
    note = "the page calls it on a thread of the library's own"
)]
pub trait Takes<F>: Driver {}

impl Driver for Driven {
    const THREADED: bool = false;
}

impl<F> Takes<F> for Driven {}

impl Driver for Threaded {
    const THREADED: bool = true;
}

impl<F: Send> Takes<F> for Threaded {}

/// The application runs the page, in [`View::update`]: the view stays on its thread.
pub struct Driven(PhantomData<*const ()>);

/// A thread of the library's runs the page: the view is used from any thread, through an `Arc` for instance.
pub struct Threaded;

/// A view that runs its page on a thread of the library's.
pub type ThreadedView = View<Threaded>;

/// A page inside the application. Dropping it ends the page. Coordinates are CSS pixels from the page's top left corner;
/// every call but `update` and the waits returns at once.
///
/// Its thread is part of its type. A page the application runs does not leave the thread it was made on:
///
/// ```compile_fail
/// let view = lilyframe_embed::View::new(Default::default()).unwrap();
/// std::thread::spawn(move || view.update());
/// ```
pub struct View<D: Driver = Driven> {
    pub(crate) handle: Handle<D>,
}

pub(crate) fn milliseconds(time: Duration) -> u32 {
    u32::try_from(time.as_millis()).unwrap_or(u32::MAX)
}

/// What an update did.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Turn {
    /// There is a new picture.
    pub drawn: bool,
    /// When the page wants its next turn: at once when it is zero; None when only input or a wake gives it one.
    pub next: Option<Duration>,
}

impl View {
    /// A view whose page the application runs, on this thread, with [`View::update`].
    pub fn new(options: ViewOptions) -> Result<View, Error> {
        create(options)
    }

    /// The page's turn, now: what was asked since the last one, its scripts, its timers, and a picture when something
    /// changed. The thread needs a stack of 1 MiB for the application's own pages ([`Page`](crate::Page)), of 2 MiB for others.
    pub fn update(&self) -> Result<Turn, Error> {
        let (drawn, next) = self.handle.update()?;
        // (Below zero, it is no duration: never.)
        Ok(Turn { drawn, next: Duration::try_from_secs_f64(next).ok() })
    }
}

impl View<Threaded> {
    /// A view whose page runs on a thread of the library's, at its own pace: the application never waits for it.
    pub fn threaded(options: ViewOptions) -> Result<ThreadedView, Error> {
        create(options)
    }
}

impl<D: Driver> View<D> {
    fn done(&self, status: u32) -> Result<(), Error> {
        self.handle.api.check(status).map(drop)
    }

    // ---- The page. ----

    /// Shows a page of the site in `folder`: it reads that folder and nothing above it. `page`: "index.html",
    /// "docs/a.html?x=1#y". [`Event::Loaded`] or [`Event::LoadFailed`] tells how it went, for the last one asked for.
    pub fn load_folder(&self, folder: impl AsRef<Path>, page: &str) -> Result<(), Error> {
        self.handle.load_folder(folder.as_ref(), page)
    }

    /// Shows an HTML file: its own folder is the site.
    pub fn load_file(&self, file: impl AsRef<Path>) -> Result<(), Error> {
        self.handle.load_file(file.as_ref())
    }

    /// Shows a page given as text, which has no folder.
    pub fn load_html(&self, html: &str) -> Result<(), Error> {
        self.handle.load_html(html)
    }

    /// The view's size in CSS pixels, and its picture's pixels for each of them.
    pub fn resize(&self, width: u32, height: u32, scale: f32) -> Result<(), Error> {
        self.done((self.handle.api.f.lfe_view_resize)(self.handle.id, width, height, scale))
    }

    /// The keyboard is the page's, or not: its caret blinks, its focus styles show.
    pub fn focus(&self, focused: bool) -> Result<(), Error> {
        self.done((self.handle.api.f.lfe_view_focus)(self.handle.id, focused.into()))
    }

    /// Hidden, a page draws nothing and its animations wait.
    pub fn visible(&self, visible: bool) -> Result<(), Error> {
        self.done((self.handle.api.f.lfe_view_visible)(self.handle.id, visible.into()))
    }

    /// The colours the page is asked for.
    pub fn color_scheme(&self, scheme: ColorScheme) -> Result<(), Error> {
        self.done((self.handle.api.f.lfe_view_color_scheme)(self.handle.id, scheme as u32))
    }

    /// JSON for the page: its `lilyframe.onmessage` gets the value.
    pub fn post(&self, json: &str) -> Result<(), Error> {
        self.handle.post(json)
    }

    /// The oldest event not taken yet; None: there is none.
    pub fn poll(&self) -> Result<Option<Event>, Error> {
        self.take(0)
    }

    /// The same, but an event of the kind `stays` is left there; 0: none is.
    pub(crate) fn take(&self, stays: u32) -> Result<Option<Event>, Error> {
        let mut buffer = [0u8; 1024];
        // (Without room for its text an event is seen, and stays. One that has no text is taken.)
        let room = if stays == 0 { buffer.len() } else { 0 };
        let (mut status, mut event) = self.handle.poll(&mut buffer[..room]);
        let mut long = Vec::new();
        // (More than once: another thread may take the event this one made room for.)
        while status == BUFFER_TOO_SMALL {
            if event.kind == stays {
                return Ok(None);
            }
            long.resize(event.text_length as usize + 1, 0);
            (status, event) = self.handle.poll(&mut long);
        }
        if !self.handle.api.check(status)? {
            return Ok(None);
        }
        let text = if long.is_empty() { &buffer[..] } else { &long[..] };
        let text = String::from_utf8_lossy(&text[..text.len().min(event.text_length as usize)]);
        Ok(Some(Event::from(&event, text.into_owned())))
    }

    /// Waits until the page asked for last is there and drawn; an error `LoadFailed` when it cannot be. For scripts, captures
    /// and tests. A page the application runs is updated here.
    pub fn wait_loaded(&self, time: Duration) -> Result<(), Error> {
        self.wait(WAIT_LOADED, time)
    }

    /// The same, until all input is answered and nothing more is about to change the picture.
    pub fn wait_idle(&self, time: Duration) -> Result<(), Error> {
        self.wait(WAIT_IDLE, time)
    }

    fn wait(&self, what: u32, time: Duration) -> Result<(), Error> {
        self.handle.wait(what, milliseconds(time))
    }

    /// Ends the page now; dropping the view does it too. Every later call is an error `InvalidView`, but this one.
    pub fn close(&self) -> Result<(), Error> {
        match (self.handle.api.f.lfe_view_destroy)(self.handle.id) {
            INVALID_VIEW => Ok(()),
            status => self.done(status),
        }
    }

    // ---- Pictures. ----

    /// Brings the application's copy up to the newest picture, writing only what changed, which `picture.frame().dirty`
    /// then tells. False: there is none newer.
    pub fn refresh(&self, picture: &mut Picture) -> Result<bool, Error> {
        if picture.view != self.handle.id {
            *picture = Picture { view: self.handle.id, ..Picture::default() };
        }
        // (More than once: the page may draw a larger picture in between.)
        loop {
            match self.handle.copy_pixels(picture.frame.number, &mut picture.pixels) {
                Ok(None) => return Ok(false),
                Ok(Some(frame)) if frame.stride as usize * frame.height as usize <= picture.pixels.len() => {
                    picture.frame = frame;
                    return Ok(true);
                }
                Err((_, bytes)) if bytes > picture.pixels.len() => picture.pixels.resize(bytes, 0),
                Ok(Some(_)) => return Err(Error::new(crate::Status::Panic, "the library wrote more than there is room for")),
                Err((error, _)) => return Err(error),
            }
        }
    }

    /// The newest picture without a copy; None: none is newer than the one numbered `since` (0: any).
    pub fn acquire(&self, since: u64) -> Result<Option<Held>, Error> {
        self.handle.acquire(SURFACE_PIXELS, since)
    }

    /// The newest picture in an IOSurface; None: none is newer than the one numbered `since` (0: any).
    #[cfg(target_os = "macos")]
    pub fn acquire_surface(&self, since: u64) -> Result<Option<crate::Surface>, Error> {
        Ok(self.handle.acquire(crate::native::SURFACE_IOSURFACE, since)?.map(crate::Surface))
    }

    /// The last picture's opacity at a point, 0 outside. For a page over a scene: the pointer is the page's where it is not 0.
    pub fn alpha_at(&self, x: f32, y: f32) -> Result<u8, Error> {
        self.handle.alpha_at(x, y).map(|alpha| alpha.min(255) as u8)
    }

    // ---- Input. ----

    fn pointer(&self, kind: u32, x: f32, y: f32, button: u32, mods: Mods) -> Result<(), Error> {
        self.done((self.handle.api.f.lfe_view_pointer)(self.handle.id, kind, x, y, button, mods.0))
    }

    /// The pointer moved, a button held or not.
    pub fn pointer_move(&self, x: f32, y: f32, mods: Mods) -> Result<(), Error> {
        self.pointer(1, x, y, 0, mods)
    }

    /// A button is pressed.
    pub fn pointer_down(&self, x: f32, y: f32, button: Button, mods: Mods) -> Result<(), Error> {
        self.pointer(2, x, y, button as u32, mods)
    }

    /// A button is let go.
    pub fn pointer_up(&self, x: f32, y: f32, button: Button, mods: Mods) -> Result<(), Error> {
        self.pointer(3, x, y, button as u32, mods)
    }

    /// The pointer left the view: nothing is hovered.
    pub fn pointer_leave(&self) -> Result<(), Error> {
        self.pointer(4, 0.0, 0.0, 0, Mods::NONE)
    }

    /// The wheel turned at a point. Positive `dy`: towards the page's end; positive `dx`: towards its right.
    pub fn wheel(&self, x: f32, y: f32, dx: f32, dy: f32, unit: WheelUnit, mods: Mods) -> Result<(), Error> {
        self.done((self.handle.api.f.lfe_view_wheel)(self.handle.id, x, y, dx, dy, unit as u32, mods.0))
    }

    /// A key, by its place: "KeyA", "Enter", or GLFW's number. `text`: what it types with these modifiers, typed in the field
    /// unless the page takes the key; with Control or Command held, the key's letter ("c"). A system that gives the text
    /// apart from the key: [`View::text`].
    pub fn key<'a>(&self, action: KeyAction, key: impl Into<Key<'a>>, mods: Mods, text: Option<&str>) -> Result<(), Error> {
        let key = match key.into() {
            Key::Code(name) => self.handle.api.key(name),
            Key::Number(number) => number,
        };
        self.handle.key(action as u32, key, mods.0, text)
    }

    /// Text typed, pasted or dictated, without a key.
    pub fn text(&self, text: &str) -> Result<(), Error> {
        self.handle.typed(text)
    }

    /// An input method's text being composed, shown underlined at the caret; `selected`: bytes of it. An empty text takes it
    /// away; the final one comes by [`View::text`], which replaces it.
    pub fn compose(&self, text: &str, selected: Range<usize>) -> Result<(), Error> {
        self.handle.compose(text, selected.start, selected.end)
    }

    /// The text the next paste takes. Call it when the user asks to paste, before the paste key is passed on.
    pub fn clipboard(&self, text: &str) -> Result<(), Error> {
        self.handle.clipboard(text)
    }
}

// A threaded view is any thread's.
const _: () = {
    const fn shared<T: Send + Sync>() {}
    shared::<ThreadedView>();
};
