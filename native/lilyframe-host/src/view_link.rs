//! The link between an Electron window's FrogLight and the page host of one of its WebContentsViews, when the view's
//! page runs out of the window's process (docs/electron-compat.md, "Windows": design A, Chromium's model).
//!
//! Each WebContentsView's contents keep a FrogLight process of their own (the page host) for their whole life: the
//! page runs there, whatever window its view is in, and draws each frame into a surface it shares with the window
//! (an IOSurface on macOS, FrogLight's view_surface.rs). The window draws the latest complete frame at the view's
//! bounds, in the views' paint order, and sends the page host what the user does over it. Moving the view to another
//! window re-points the link; nothing of the page is lost.
//!
//! The page host listens on a socket in the main process's private folder (`--view-out <path>`, 0700; on Windows a port of
//! this machine's own, 127.0.0.1, its number in a file there); a window the main process tells of it (`viewRemote`)
//! connects there and says who it is with the main process's token (`HELLO`).
//! A newer window's connection replaces the older one. Frames are those of the main process's link
//! (`electron::write_frame`): a length, a kind, a JSON body.
//!
//! Nothing on the window's side waits on a page host: what it sends is queued for a thread of the link's own, what it
//! receives is read by another and taken at the next turn of its loop. A page busy for seconds (a long parse, a
//! synchronous request) leaves the window and its other views running, its last frame on screen.

#[cfg(any(unix, windows))]
use std::collections::VecDeque;
#[cfg(any(unix, windows))]
use std::sync::{Arc, Mutex};

use crate::composing::Composing;
use crate::json::{self, Json};

/// The kinds of a view link's frames.
pub mod kind {
    // From the window to the page host.
    /// `{token, window, rendezvous}`: who the window is, and the name its process receives surfaces at.
    pub const HELLO: u8 = 0;
    /// The view as the window lays it out (`Layout`).
    pub const LAYOUT: u8 = 1;
    /// What the user did over the view (`Input`), in the view's points.
    pub const INPUT: u8 = 2;
    /// `{surface}`: the window shows that surface no more (a newer frame replaced it): the page may draw into it again
    /// once nothing in the system uses it.
    pub const RELEASE: u8 = 3;
    // From the page host to the window.
    /// A complete frame in a surface (`Frame`).
    pub const FRAME: u8 = 16;
    /// `{cursor}`: the pointer's look over the page (0 the default, else a CSS keyword's index + 1).
    pub const CURSOR: u8 = 17;
    /// `{regions: [[x, y, w, h, kind]…]}`: the page's draggable regions in the view's points (kind 1 drags the
    /// window, 0 keeps a part of a drag region the page's), in tree order.
    pub const REGIONS: u8 = 18;
    /// `{surfaces: […]}`: the surfaces the page host let go of with no frame to say it in (a page at rest, or hidden):
    /// their memory is the page's until the window lets go of them too.
    pub const DROP: u8 = 19;
    /// `TextCaret`: where the caret of what takes text in the page is, in the view's points; `{}` when nothing does.
    pub const CARET: u8 = 20;

    /// Whether a message asks no more than to be taken, which each turn of the loop does, a frame drawn or not: the
    /// loop is woken for it, not told there is news for the page's scripts. (A picture shown and the surface given back
    /// for it each had the page's scripts pumped, its style and layout looked at and its list made again, to find the
    /// picture on screen: a film of 30 pictures a second had 64 turns a second, 34 of them for nothing, and the window
    /// as many turns as pictures. Measured on 2026-12-22.)
    pub fn only_taken(kind: u8) -> bool {
        matches!(kind, RELEASE | FRAME | DROP)
    }
}

/// The longest frame a view link takes (a page's regions, at most).
const MAX_FRAME: usize = 1 << 20;

/// A link's connection, and how it is made: a socket at `path`; on Windows a port of 127.0.0.1's, `path` the file its
/// number is in (whole when it is there: `listen` puts it in place). Any program of the machine can connect to a port, and
/// is let go of unheard without the token.
#[cfg(unix)]
mod wire {
    pub use std::os::unix::net::{UnixListener as Listening, UnixStream as Stream};

    pub fn listen(path: &str) -> std::io::Result<Listening> {
        Listening::bind(path)
    }

    pub fn connect(path: &str) -> std::io::Result<Stream> {
        Stream::connect(path)
    }
}

#[cfg(windows)]
mod wire {
    pub use std::net::{TcpListener as Listening, TcpStream as Stream};

    pub fn listen(path: &str) -> std::io::Result<Listening> {
        let listening = Listening::bind(("127.0.0.1", 0))?;
        let part = format!("{path}.part");
        std::fs::write(&part, listening.local_addr()?.port().to_string())?;
        std::fs::rename(&part, path)?;
        Ok(listening)
    }

    pub fn connect(path: &str) -> std::io::Result<Stream> {
        let port: u16 = std::fs::read_to_string(path)?.trim().parse().map_err(std::io::Error::other)?;
        let stream = Stream::connect(("127.0.0.1", port))?;
        // (An input is a few bytes: sent at once, not kept for more.)
        stream.set_nodelay(true)?;
        Ok(stream)
    }
}

#[cfg(any(unix, windows))]
use wire::Stream;

/// How long a connection has to say who it is before it is dropped.
#[cfg(any(unix, windows))]
const HELLO_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(3);

/// The view as its window lays it out: its size in points, the window's pixels per point, whether any of it is seen,
/// whether the keys go to it (the window focused and the view's page the focused one), and the colour under the page
/// (RRGGBBAA, as `view_pages::parse_color` reads Electron's).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    pub width: f32,
    pub height: f32,
    pub scale: f32,
    pub visible: bool,
    pub focused: bool,
    pub background: u32,
    /// The frames a second of the screen the window is on (0: not said).
    pub hz: f32,
    /// Where the view is on the screen, in points (`session::screen_origin`).
    pub origin: (f32, f32),
}

impl Layout {
    pub fn to_json(&self) -> String {
        format!(
            "{{\"width\":{},\"height\":{},\"scale\":{},\"visible\":{},\"focused\":{},\"background\":{},\"hz\":{},\"left\":{},\"top\":{}}}",
            self.width, self.height, self.scale, self.visible, self.focused, self.background, self.hz, self.origin.0, self.origin.1
        )
    }

    pub fn parse(text: &str) -> Option<Layout> {
        let j = json::parse(text)?;
        let num = |k: &str| j.get(k).and_then(Json::num).filter(|v| v.is_finite());
        Some(Layout {
            width: num("width")?.max(0.0) as f32,
            height: num("height")?.max(0.0) as f32,
            scale: num("scale").filter(|s| *s > 0.0).unwrap_or(1.0) as f32,
            visible: j.get("visible").and_then(Json::boolean).unwrap_or(true),
            focused: j.get("focused").and_then(Json::boolean).unwrap_or(false),
            background: num("background").map_or(crate::view_pages::DEFAULT_BACKGROUND, |b| b as u32),
            hz: num("hz").filter(|h| (1.0..=1000.0).contains(h)).unwrap_or(0.0) as f32,
            origin: (num("left").unwrap_or(0.0) as f32, num("top").unwrap_or(0.0) as f32),
        })
    }

    /// The surface a frame of this view is drawn into, in pixels (never empty).
    pub fn pixels(&self) -> (i32, i32) {
        let px = |v: f32| ((v * self.scale).ceil() as i32).clamp(1, MOST_PIXELS);
        (px(self.width), px(self.height))
    }
}

/// The most pixels a side of a surface has, on every graphics card this draws with.
pub const MOST_PIXELS: i32 = 16384;

/// The pixels a point of a view `width` by `height` points is drawn with in a window of `scale`: fewer when its longer side
/// would have more than a surface has (a long page shown whole). The view's page and its window reckon it alike.
pub fn density(width: f32, height: f32, scale: f32) -> f32 {
    scale.min(MOST_PIXELS as f32 / width.max(height).max(1.0))
}

/// What the user did over a view, as the window's GLFW gave it, the pointer in the view's points (its top left 0, 0):
/// the page host gives it to its page as its own window's input, so a view's page hears the wheel sideways, the
/// trackpad's phases, the pinch and the zoom keys as a window's page does.
#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    Move { x: f64, y: f64 },
    Button { button: i32, action: i32, mods: i32 },
    /// The wheel's notches (positive up and left, as GLFW's).
    Scroll { dx: f64, dy: f64, mods: i32 },
    /// A trackpad's scroll in pixels, with its phase and its momentum's (lilyframe-host's `scroll_phase`).
    Precise { dx: f64, dy: f64, phase: u8, momentum: u8, mods: i32 },
    /// A pinch step at (x, y), as the engine gives it (phase 1 or 2 began, 5 or 6 ended, else changed).
    Pinch { magnification: f64, x: f64, y: f64, phase: i32, mods: i32 },
    /// A key, with the character it types (GLFW gives it right after the key: sent with it, so the page hears both in
    /// the same turn and a key its scripts cancel types nothing).
    Key { key: i32, action: i32, mods: i32, typed: Option<u32> },
    Char { codepoint: u32 },
    /// What an input method did before a character is final.
    Compose(Composing),
    Leave,
}

impl Input {
    /// As sent, with when it was sent (`sent`, microseconds of the system's monotonic clock: `now_us`).
    pub fn to_json(&self, sent: u64) -> String {
        match *self {
            Input::Compose(ref c) => c.to_json(sent),
            Input::Move { x, y } => format!("{{\"e\":\"move\",\"x\":{x},\"y\":{y},\"t\":{sent}}}"),
            Input::Button { button, action, mods } => format!("{{\"e\":\"button\",\"b\":{button},\"a\":{action},\"m\":{mods},\"t\":{sent}}}"),
            Input::Scroll { dx, dy, mods } => format!("{{\"e\":\"scroll\",\"dx\":{dx},\"dy\":{dy},\"m\":{mods},\"t\":{sent}}}"),
            Input::Precise { dx, dy, phase, momentum, mods } => {
                format!("{{\"e\":\"precise\",\"dx\":{dx},\"dy\":{dy},\"p\":{phase},\"o\":{momentum},\"m\":{mods},\"t\":{sent}}}")
            }
            Input::Pinch { magnification, x, y, phase, mods } => {
                format!("{{\"e\":\"pinch\",\"g\":{magnification},\"x\":{x},\"y\":{y},\"p\":{phase},\"m\":{mods},\"t\":{sent}}}")
            }
            Input::Key { key, action, mods, typed } => match typed {
                Some(c) => format!("{{\"e\":\"key\",\"k\":{key},\"a\":{action},\"m\":{mods},\"c\":{c},\"t\":{sent}}}"),
                None => format!("{{\"e\":\"key\",\"k\":{key},\"a\":{action},\"m\":{mods},\"t\":{sent}}}"),
            },
            Input::Char { codepoint } => format!("{{\"e\":\"char\",\"c\":{codepoint},\"t\":{sent}}}"),
            Input::Leave => format!("{{\"e\":\"leave\",\"t\":{sent}}}"),
        }
    }

    /// Whether an input as sent is a scroll (`to_json`'s text: nothing of it is parsed).
    fn scrolls(text: &[u8]) -> bool {
        text.starts_with(b"{\"e\":\"scroll\"") || text.starts_with(b"{\"e\":\"precise\"")
    }

    /// An input and when it was sent (0 when not said).
    pub fn parse(text: &str) -> Option<(Input, u64)> {
        let j = json::parse(text)?;
        let f = |k: &str| j.get(k).and_then(Json::num).filter(|v| v.is_finite());
        let i = |k: &str| f(k).map(|v| v as i32);
        let sent = f("t").map_or(0, |t| t.max(0.0) as u64);
        let input = match j.get("e").and_then(Json::str)? {
            "move" => Input::Move { x: f("x")?, y: f("y")? },
            "button" => Input::Button { button: i("b")?, action: i("a")?, mods: i("m").unwrap_or(0) },
            "scroll" => Input::Scroll { dx: f("dx").unwrap_or(0.0), dy: f("dy").unwrap_or(0.0), mods: i("m").unwrap_or(0) },
            "precise" => Input::Precise {
                dx: f("dx").unwrap_or(0.0),
                dy: f("dy").unwrap_or(0.0),
                phase: i("p").unwrap_or(0).clamp(0, 255) as u8,
                momentum: i("o").unwrap_or(0).clamp(0, 255) as u8,
                mods: i("m").unwrap_or(0),
            },
            "pinch" => Input::Pinch { magnification: f("g").unwrap_or(0.0), x: f("x")?, y: f("y")?, phase: i("p")?, mods: i("m").unwrap_or(0) },
            "key" => Input::Key { key: i("k")?, action: i("a")?, mods: i("m").unwrap_or(0), typed: f("c").map(|c| c as u32) },
            "char" => Input::Char { codepoint: f("c")? as u32 },
            "compose" => Input::Compose(Composing::parse(&j)?),
            "leave" => Input::Leave,
            _ => return None,
        };
        Some((input, sent))
    }
}

/// A thing of the page given apart (`filter: -unbound-layer(<number>)`), in a frame's surface: its number, where it is on
/// the page (`x`, `y`, `w`, `h`), and where its picture is, in the sheet under the page (`u`, `v`, from the surface's top
/// left, as large). In pixels, in the order they are painted. Its picture is premultiplied, with nothing behind it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Apart {
    pub number: u32,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub u: i32,
    pub v: i32,
}

/// The most of them in a frame.
pub const MOST_APART: usize = 1024;

/// A complete frame the page host drew: the surface it is in (its id, which the window received through its
/// rendezvous before this message), its size in pixels, its number, when the last input it shows was sent (0: none
/// since the last frame), and the surfaces the page host let go of since its last frame (resized away). `page`: how many of
/// its rows, from the top, are the page's (0: all of them); under them, the pictures given apart (`apart`), at `scale`
/// pixels a point.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Frame {
    pub surface: u32,
    pub width: i32,
    pub height: i32,
    pub seq: u64,
    pub input: u64,
    pub dropped: Vec<u32>,
    pub page: i32,
    pub scale: f32,
    pub apart: Vec<Apart>,
    /// While the page is scrolled: how its window may move its picture (`lead`), `page` the view's rows.
    pub moves: Option<crate::lead::Moves>,
}

impl Frame {
    pub fn to_json(&self) -> String {
        let dropped: Vec<String> = self.dropped.iter().map(u32::to_string).collect();
        // (Said only by a frame that has some.)
        let apart = if self.apart.is_empty() {
            String::new()
        } else {
            let all: Vec<String> = self.apart.iter().map(|a| format!("[{},{},{},{},{},{},{}]", a.number, a.x, a.y, a.w, a.h, a.u, a.v)).collect();
            format!(",\"page\":{},\"scale\":{},\"apart\":[{}]", self.page, self.scale, all.join(","))
        };
        let apart = self.moves.as_ref().map_or(apart, |m| format!(",\"page\":{},\"scale\":{},\"moves\":{}", self.page, self.scale, m.to_json()));
        format!(
            "{{\"surface\":{},\"width\":{},\"height\":{},\"seq\":{},\"input\":{},\"dropped\":[{}]{apart}}}",
            self.surface,
            self.width,
            self.height,
            self.seq,
            self.input,
            dropped.join(",")
        )
    }

    pub fn parse(text: &str) -> Option<Frame> {
        let j = json::parse(text)?;
        let n = |k: &str| j.get(k).and_then(Json::num).filter(|v| v.is_finite() && *v >= 0.0);
        let (width, height) = (n("width")? as i32, n("height")? as i32);
        // (Said by a page's process: one that is not within its surface is left out.)
        let apart = j
            .get("apart")
            .map_or(&[][..], Json::array)
            .iter()
            .take(MOST_APART)
            .filter_map(|a| {
                let v: Vec<i32> = a.array().iter().filter_map(Json::num).filter(|v| v.is_finite()).map(|v| v as i32).collect();
                let &[number, x, y, w, h, u, v] = v.as_slice() else { return None };
                let within = |at: i32, long: i32, most: i32| at >= 0 && long > 0 && at.checked_add(long).is_some_and(|end| end <= most);
                (number > 0 && within(u, w, width) && within(v, h, height) && within(x, w, width) && within(y, h, height))
                    .then_some(Apart { number: number as u32, x, y, w, h, u, v })
            })
            .collect();
        let page = n("page").unwrap_or(0.0) as i32;
        let moves = j.get("moves").and_then(|m| crate::lead::Moves::parse(m, (width, height), page)).filter(|_| n("scale").is_some_and(|s| s > 0.0));
        Some(Frame {
            surface: n("surface")? as u32,
            width,
            height,
            seq: n("seq").unwrap_or(0.0) as u64,
            input: n("input").unwrap_or(0.0) as u64,
            dropped: j.get("dropped").map_or(&[][..], Json::array).iter().filter_map(Json::num).map(|v| v as u32).collect(),
            page,
            scale: n("scale").unwrap_or(0.0) as f32,
            apart,
            moves,
        })
    }
}

/// `kind::DROP`'s text, and the surfaces it names.
pub fn drop_to_json(surfaces: &[u32]) -> String {
    let ids: Vec<String> = surfaces.iter().map(u32::to_string).collect();
    format!("{{\"surfaces\":[{}]}}", ids.join(","))
}

pub fn parse_drop(text: &str) -> Vec<u32> {
    let j = json::parse(text);
    j.as_ref().and_then(|j| j.get("surfaces")).map_or(&[][..], Json::array).iter().filter_map(Json::num).map(|v| v as u32).collect()
}

/// A draggable region of a view's page, in the view's points: `kind` 1 drags the window, 0 does not.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Region {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub kind: u8,
}

pub fn regions_to_json(regions: &[Region]) -> String {
    let list: Vec<String> = regions.iter().map(|r| format!("[{},{},{},{},{}]", r.x, r.y, r.w, r.h, r.kind)).collect();
    format!("{{\"regions\":[{}]}}", list.join(","))
}

pub fn parse_regions(text: &str) -> Vec<Region> {
    let Some(j) = json::parse(text) else { return Vec::new() };
    j.get("regions")
        .map_or(&[][..], Json::array)
        .iter()
        .filter_map(|r| {
            let v: Vec<f64> = r.array().iter().filter_map(Json::num).collect();
            match v[..] {
                [x, y, w, h, k] => Some(Region { x: x as f32, y: y as f32, w: w as f32, h: h as f32, kind: (k == 1.0) as u8 }),
                _ => None,
            }
        })
        .collect()
}

/// The name surface `id` of the page host listening at `path` is shared under (Windows: a texture's, view_surface_win.rs),
/// which each end makes by itself: only who knows the main process's `token` can.
pub fn surface_name(link: &str, id: u32) -> String {
    format!("Local\\unbound-view-{:016x}-{id}", crate::bytecode::fnv1a64(link.as_bytes()))
}

/// What a link's surfaces are named from (`surface_name`).
pub fn surface_link(path: &str, token: &str) -> String {
    format!("{path}\n{token}")
}

/// Whether a press at (x, y) (the view's points) drags the window: the last region that has the point decides, as
/// Chromium builds its draggable region (each drag region added, each no-drag one taken away, in tree order).
pub fn drags_at(regions: &[Region], x: f32, y: f32) -> bool {
    regions.iter().rev().find(|r| x >= r.x && y >= r.y && x < r.x + r.w && y < r.y + r.h).is_some_and(|r| r.kind == 1)
}

/// Microseconds of the system's monotonic clock, the same in every process (to measure what the link adds).
pub fn now_us() -> u64 {
    #[cfg(unix)]
    {
        let mut ts = libc_timespec { tv_sec: 0, tv_nsec: 0 };
        // SAFETY: an out-parameter; CLOCK_MONOTONIC is system-wide (on macOS too, where it is
        // not mach_absolute_time: the two are seconds apart once the machine has slept).
        unsafe { clock_gettime(CLOCK_MONOTONIC, &mut ts) };
        ts.tv_sec as u64 * 1_000_000 + ts.tv_nsec as u64 / 1000
    }
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn QueryPerformanceCounter(count: *mut i64) -> i32;
            fn QueryPerformanceFrequency(count: *mut i64) -> i32;
        }
        static PER_SECOND: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
        let read = |f: unsafe extern "system" fn(*mut i64) -> i32| {
            let mut n = 0i64;
            // SAFETY: an out-parameter; both always answer (Windows XP and later).
            unsafe { f(&mut n) };
            n
        };
        let per_second = (*PER_SECOND.get_or_init(|| read(QueryPerformanceFrequency))).max(1);
        (i128::from(read(QueryPerformanceCounter)) * 1_000_000 / i128::from(per_second)) as u64
    }
    #[cfg(not(any(unix, windows)))]
    {
        0
    }
}

#[cfg(unix)]
#[repr(C)]
struct libc_timespec {
    tv_sec: i64,
    tv_nsec: i64,
}

#[cfg(target_os = "macos")]
const CLOCK_MONOTONIC: i32 = 6;
#[cfg(all(unix, not(target_os = "macos")))]
const CLOCK_MONOTONIC: i32 = 1;

#[cfg(unix)]
unsafe extern "C" {
    fn clock_gettime(clock: i32, ts: *mut libc_timespec) -> i32;
}

/// The process at the other end of a connected Unix socket (macOS's LOCAL_PEERPID), None where it cannot be told: what
/// the window checks a page host's surfaces came from (they reach it by another way than the link: view_surface.rs).
#[cfg(target_os = "macos")]
fn peer_pid(stream: &std::os::unix::net::UnixStream) -> Option<i32> {
    use std::os::fd::AsRawFd;
    unsafe extern "C" {
        fn getsockopt(fd: i32, level: i32, name: i32, value: *mut std::ffi::c_void, len: *mut u32) -> i32;
    }
    const SOL_LOCAL: i32 = 0;
    const LOCAL_PEERPID: i32 = 2;
    let (mut pid, mut len) = (0i32, std::mem::size_of::<i32>() as u32);
    // SAFETY: a connected socket's descriptor, and an out value of the size given.
    let ok = unsafe { getsockopt(stream.as_raw_fd(), SOL_LOCAL, LOCAL_PEERPID, (&mut pid as *mut i32).cast(), &mut len) } == 0;
    (ok && pid > 0).then_some(pid)
}

#[cfg(any(windows, all(unix, not(target_os = "macos"))))]
fn peer_pid(_: &Stream) -> Option<i32> {
    None
}

/// What a link's reading thread received, and whether its connection ended.
#[cfg(any(unix, windows))]
#[derive(Default)]
struct Inbox {
    frames: VecDeque<(u8, Vec<u8>)>,
    closed: bool,
}

static ON_PICTURE: std::sync::OnceLock<fn()> = std::sync::OnceLock::new();

/// `came` is called from now on, on the link's thread, when a page's picture is there to be taken, before the loop is woken.
pub fn on_picture(came: fn()) {
    let _ = ON_PICTURE.set(came);
}

/// One end of a view link: what it sends is queued for its writing thread (never waited on), what it receives is
/// read by its reading thread, which wakes the host's loop (`plugins::wake`, or the loop alone: `kind::only_taken`); the
/// loop takes it (`take`).
#[cfg(any(unix, windows))]
pub struct Channel {
    queue: Mutex<Option<std::sync::mpsc::Sender<(u8, Vec<u8>)>>>,
    inbox: Arc<Mutex<Inbox>>,
    stream: Stream,
    peer: Option<i32>,
}

#[cfg(any(unix, windows))]
impl Channel {
    /// The link over a connected stream: its threads started.
    pub fn new(stream: Stream) -> std::io::Result<Channel> {
        stream.set_read_timeout(None)?;
        let inbox = Arc::new(Mutex::new(Inbox::default()));
        let (tx, rx) = std::sync::mpsc::channel::<(u8, Vec<u8>)>();
        let mut writer = stream.try_clone()?;
        let wrote = inbox.clone();
        std::thread::Builder::new().name("view link out".into()).spawn(move || {
            for (kind, body) in rx {
                if crate::electron::write_frame(&mut writer, kind, &body).is_err() {
                    let _ = writer.shutdown(std::net::Shutdown::Both);
                    wrote.lock().unwrap_or_else(|e| e.into_inner()).closed = true;
                    crate::plugins::wake();
                    return;
                }
            }
        })?;
        let mut reader = stream.try_clone()?;
        let read = inbox.clone();
        std::thread::Builder::new().name("view link in".into()).spawn(move || {
            loop {
                let frame = read_limited(&mut reader);
                let taken = matches!(&frame, Ok(Some((k, _))) if kind::only_taken(*k));
                let picture = matches!(&frame, Ok(Some((kind::FRAME, _))));
                let mut inbox = read.lock().unwrap_or_else(|e| e.into_inner());
                match frame {
                    Ok(Some(f)) => {
                        // (Known at once: a page busy with a script is scrolled without it, `held`.)
                        if f.0 == kind::INPUT && Input::scrolls(&f.1) {
                            crate::held::scroll_came();
                        }
                        inbox.frames.push_back(f)
                    }
                    _ => {
                        inbox.closed = true;
                        drop(inbox);
                        crate::plugins::wake();
                        return;
                    }
                }
                drop(inbox);
                if picture && let Some(shown) = ON_PICTURE.get() {
                    shown();
                }
                if taken {
                    crate::pty::wake_host_loop();
                } else {
                    crate::plugins::wake();
                }
            }
        })?;
        let peer = peer_pid(&stream);
        Ok(Channel { queue: Mutex::new(Some(tx)), inbox, stream, peer })
    }

    /// The process at the other end, where the system tells it.
    pub fn peer_pid(&self) -> Option<i32> {
        self.peer
    }

    /// Queues a frame for the other end (dropped once the link has ended).
    pub fn send(&self, kind: u8, body: &str) {
        if let Some(tx) = self.queue.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            let _ = tx.send((kind, body.as_bytes().to_vec()));
        }
    }

    /// What was received since the last call, in order.
    pub fn take(&self) -> Vec<(u8, Vec<u8>)> {
        self.inbox.lock().unwrap_or_else(|e| e.into_inner()).frames.drain(..).collect()
    }

    /// What was received of one kind since the last `take`, in order; the rest waits for it.
    pub fn take_kind(&self, kind: u8) -> Vec<Vec<u8>> {
        let mut inbox = self.inbox.lock().unwrap_or_else(|e| e.into_inner());
        let (taken, left): (VecDeque<_>, _) = std::mem::take(&mut inbox.frames).into_iter().partition(|f| f.0 == kind);
        inbox.frames = left;
        taken.into_iter().map(|f| f.1).collect()
    }

    /// The input received and not taken yet, in order, with when each was sent, which stays for `take`.
    pub fn input_waiting(&self) -> Vec<(Input, u64)> {
        let inbox = self.inbox.lock().unwrap_or_else(|e| e.into_inner());
        let inputs = inbox.frames.iter().filter(|f| f.0 == kind::INPUT);
        inputs.filter_map(|f| Input::parse(&String::from_utf8_lossy(&f.1))).collect()
    }

    /// Whether the connection ended (the other end gone, or a frame it sent was not one).
    pub fn closed(&self) -> bool {
        let inbox = self.inbox.lock().unwrap_or_else(|e| e.into_inner());
        inbox.closed && inbox.frames.is_empty()
    }

    /// Ends the connection: the other end sees it close.
    pub fn close(&self) {
        self.queue.lock().unwrap_or_else(|e| e.into_inner()).take();
        let _ = self.stream.shutdown(std::net::Shutdown::Both);
    }
}

#[cfg(any(unix, windows))]
impl Drop for Channel {
    fn drop(&mut self) {
        self.close();
    }
}

/// Elsewhere no page host runs out of its window (unbound-electron draws the view's page in the window's
/// process there): a link that never connects.
#[cfg(not(any(unix, windows)))]
pub struct Channel;

#[cfg(not(any(unix, windows)))]
impl Channel {
    pub fn send(&self, _: u8, _: &str) {}
    pub fn peer_pid(&self) -> Option<i32> {
        None
    }
    pub fn take(&self) -> Vec<(u8, Vec<u8>)> {
        Vec::new()
    }
    pub fn closed(&self) -> bool {
        true
    }
    pub fn close(&self) {}
}

#[cfg(not(any(unix, windows)))]
pub fn connect(path: &str, _: &str, _: u64, _: &str) -> Result<Channel, String> {
    Err(format!("view link: {path}: a view's page runs in its window here"))
}

/// One frame, refused past `MAX_FRAME` (the main process's frames may be larger; a view link's never are).
#[cfg(any(unix, windows))]
fn read_limited(input: &mut dyn std::io::Read) -> std::io::Result<Option<(u8, Vec<u8>)>> {
    let mut len = [0u8; 4];
    match input.read_exact(&mut len) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let len = u32::from_le_bytes(len) as usize;
    if len == 0 || len > MAX_FRAME {
        return Err(std::io::Error::other(format!("view link: a frame of {len} bytes")));
    }
    let mut body = vec![0u8; len];
    input.read_exact(&mut body)?;
    let kind = body.remove(0);
    Ok(Some((kind, body)))
}

/// What a window said of itself when it connected.
#[derive(Clone, Debug, PartialEq)]
pub struct Hello {
    /// The window's id in the main process.
    pub window: u64,
    /// The name its process receives the surfaces at (macOS: a bootstrap service).
    pub rendezvous: String,
}

pub fn hello_json(token: &str, window: u64, rendezvous: &str) -> String {
    format!("{{\"token\":{},\"window\":{window},\"rendezvous\":{}}}", json::quote(token), json::quote(rendezvous))
}

/// The window's `HELLO`, if it carries `token`.
pub fn parse_hello(text: &str, token: &str) -> Option<Hello> {
    let j = json::parse(text)?;
    let given = j.get("token").and_then(Json::str)?;
    // (Compared in full whatever differs first: how long a refusal takes says nothing of the token.)
    let same = given.len() == token.len() && given.bytes().zip(token.bytes()).fold(0u8, |d, (a, b)| d | (a ^ b)) == 0;
    if !same {
        return None;
    }
    Some(Hello {
        window: j.get("window").and_then(Json::num).filter(|n| *n >= 0.0).map_or(0, |n| n as u64),
        rendezvous: j.get("rendezvous").and_then(Json::str).unwrap_or("").to_owned(),
    })
}

/// The window's side: connects to a page host's socket and says who it is.
#[cfg(any(unix, windows))]
pub fn connect(path: &str, token: &str, window: u64, rendezvous: &str) -> Result<Channel, String> {
    let stream = wire::connect(path).map_err(|e| format!("view link: {path}: {e}"))?;
    let channel = Channel::new(stream).map_err(|e| format!("view link: {e}"))?;
    channel.send(kind::HELLO, &hello_json(token, window, rendezvous));
    Ok(channel)
}

/// The page host's side: the windows that connected to its socket and said who they are with the main process's
/// token, handed over by a thread of its own (a connection that does not is closed unheard).
#[cfg(any(unix, windows))]
pub struct Listener {
    path: std::path::PathBuf,
    accepted: Arc<Mutex<Vec<(Hello, Channel)>>>,
    /// Given up (dropped): a window that connects now is let go at once.
    given_up: Arc<std::sync::atomic::AtomicBool>,
}

#[cfg(any(unix, windows))]
impl Listener {
    /// Listens at `path` (a file left there by an earlier page host of the same view is replaced).
    pub fn bind(path: &str, token: &str) -> Result<Listener, String> {
        let _ = std::fs::remove_file(path);
        let listener = wire::listen(path).map_err(|e| format!("view link: {path}: {e}"))?;
        let accepted: Arc<Mutex<Vec<(Hello, Channel)>>> = Arc::new(Mutex::new(Vec::new()));
        let given_up = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let (into, token, over) = (accepted.clone(), token.to_owned(), given_up.clone());
        std::thread::Builder::new()
            .name("view link listener".into())
            .spawn(move || {
                for stream in listener.incoming() {
                    let Ok(mut stream) = stream else { continue };
                    let _ = stream.set_read_timeout(Some(HELLO_TIMEOUT));
                    #[cfg(windows)]
                    let _ = stream.set_nodelay(true);
                    let hello = match read_limited(&mut stream) {
                        Ok(Some((kind::HELLO, body))) => String::from_utf8(body).ok().and_then(|t| parse_hello(&t, &token)),
                        _ => None,
                    };
                    let Some(hello) = hello else {
                        let _ = stream.shutdown(std::net::Shutdown::Both);
                        continue;
                    };
                    if let Ok(channel) = Channel::new(stream) {
                        // (Given up meanwhile: the window sees its link close, the channel dropped.)
                        let mut queue = into.lock().unwrap_or_else(|e| e.into_inner());
                        if over.load(std::sync::atomic::Ordering::Acquire) {
                            continue;
                        }
                        queue.push((hello, channel));
                        drop(queue);
                        crate::plugins::wake();
                    }
                }
            })
            .map_err(|e| format!("view link: {e}"))?;
        Ok(Listener { path: path.into(), accepted, given_up })
    }

    /// The windows that connected since the last call, oldest first.
    pub fn accept(&self) -> Vec<(Hello, Channel)> {
        std::mem::take(&mut *self.accepted.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

#[cfg(any(unix, windows))]
impl Drop for Listener {
    /// No window connects any more, and those that did but were not taken see their link close (a page host that
    /// cannot draw its view's page gives up its listener: its view's window then draws the page itself).
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
        let mut accepted = self.accepted.lock().unwrap_or_else(|e| e.into_inner());
        self.given_up.store(true, std::sync::atomic::Ordering::Release);
        accepted.clear();
    }
}

#[cfg(all(test, any(unix, windows)))]
mod tests {
    use super::*;

    #[cfg(unix)]
    fn pair() -> (Stream, Stream) {
        Stream::pair().unwrap()
    }

    #[cfg(windows)]
    fn pair() -> (Stream, Stream) {
        let listening = wire::Listening::bind(("127.0.0.1", 0)).unwrap();
        let one = Stream::connect(listening.local_addr().unwrap()).unwrap();
        let other = listening.accept().unwrap().0;
        one.set_nodelay(true).unwrap();
        other.set_nodelay(true).unwrap();
        (one, other)
    }

    use std::time::{Duration, Instant};

    fn wait_for(mut f: impl FnMut() -> bool) -> bool {
        let until = Instant::now() + Duration::from_secs(5);
        while Instant::now() < until {
            if f() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        false
    }

    #[test]
    fn every_input_goes_across_as_it_was_given() {
        let all = [
            Input::Move { x: 12.5, y: -3.0 },
            Input::Button { button: 1, action: 1, mods: 4 },
            Input::Scroll { dx: -1.0, dy: 0.0, mods: 1 },
            Input::Precise { dx: 3.0, dy: -7.5, phase: 3, momentum: 0, mods: 0 },
            Input::Pinch { magnification: 0.05, x: 100.0, y: 80.0, phase: 3, mods: 2 },
            Input::Key { key: 65, action: 1, mods: 0, typed: Some('a' as u32) },
            Input::Key { key: 262, action: 0, mods: 8, typed: None },
            Input::Char { codepoint: 0x1F600 },
            Input::Leave,
        ];
        for input in all {
            assert_eq!(Input::parse(&input.clone().to_json(42)), Some((input.clone(), 42)), "{input:?}");
        }
        assert_eq!(Input::parse("{\"e\":\"teleport\"}"), None);
        assert_eq!(Input::parse("{\"e\":\"move\",\"x\":1}"), None, "a move without its y");
    }

    #[test]
    fn a_layout_a_frame_and_regions_go_across() {
        let layout = Layout { width: 400.0, height: 300.5, scale: 2.0, visible: true, focused: false, background: 0x1C19_17FF, hz: 120.0, origin: (-30.0, 95.5) };
        assert_eq!(Layout::parse(&layout.to_json()), Some(layout));
        assert_eq!(layout.pixels(), (800, 601));
        let empty = Layout { width: 0.0, height: 0.0, ..layout };
        assert_eq!(empty.pixels(), (1, 1), "a surface is never empty");
        assert_eq!((density(1280.0, 800.0, 2.0), density(1280.0, 8192.0, 2.0)), (2.0, 2.0));
        let long = Layout { width: 1280.0, height: 20_000.0, scale: density(1280.0, 20_000.0, 2.0), ..layout };
        assert_eq!(long.pixels(), (1049, 16384), "a long page shown whole");
        let frame = Frame { surface: 77, width: 800, height: 601, seq: 9, input: 123, dropped: vec![70, 71], ..Frame::default() };
        assert!(!frame.to_json().contains("apart"));
        assert_eq!(Frame::parse(&frame.to_json()), Some(frame.clone()));
        // With things given apart: those that are within the surface, whatever its page host says.
        let one = Apart { number: 3, x: 10, y: 20, w: 30, h: 40, u: 0, v: 500 };
        let given = Frame { page: 500, scale: 2.0, apart: vec![one, Apart { number: 4, u: 780, ..one }, Apart { v: 600, ..one }, Apart { x: i32::MAX, ..one }], ..frame };
        assert_eq!(Frame::parse(&given.to_json()), Some(Frame { apart: vec![one], ..given }));
        let regions = [Region { x: 0.0, y: 0.0, w: 400.0, h: 30.0, kind: 1 }, Region { x: 350.0, y: 0.0, w: 50.0, h: 30.0, kind: 0 }];
        assert_eq!(parse_regions(&regions_to_json(&regions)), regions.to_vec());
    }

    #[test]
    fn the_last_region_that_has_the_point_says_whether_it_drags() {
        let regions = [
            Region { x: 0.0, y: 0.0, w: 400.0, h: 30.0, kind: 1 },
            Region { x: 350.0, y: 0.0, w: 50.0, h: 30.0, kind: 0 },
            Region { x: 360.0, y: 5.0, w: 10.0, h: 10.0, kind: 1 },
        ];
        assert!(drags_at(&regions, 10.0, 10.0));
        assert!(!drags_at(&regions, 352.0, 10.0), "a no-drag part of a drag region");
        assert!(drags_at(&regions, 362.0, 8.0), "a drag region inside it again");
        assert!(!drags_at(&regions, 10.0, 31.0), "below every region");
        assert!(!drags_at(&[], 1.0, 1.0));
    }

    /// A listener given up (a page host that cannot draw its view's page): a window that connected sees its link close,
    /// though the listener never took it, and no other window can connect.
    #[test]
    fn a_listener_given_up_closes_the_links_it_had_not_taken() {
        let folder = std::env::temp_dir().join(format!("lfh-view-link-given-up-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("view.sock");
        let path = path.to_str().unwrap();
        let listener = Listener::bind(path, "tok").unwrap();
        let window = connect(path, "tok", 1, "org.lilyframe.views.none").unwrap();
        assert!(wait_for(|| listener.accepted.lock().unwrap().len() == 1), "connected");
        drop(listener);
        assert!(wait_for(|| window.closed()), "the window sees its link close");
        assert!(connect(path, "tok", 2, "org.lilyframe.views.none").is_err(), "no other connects");
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_picture_and_its_surface_given_back_are_no_news_for_the_page() {
        let quiet: Vec<u8> = (0..=u8::MAX).filter(|k| kind::only_taken(*k)).collect();
        assert_eq!(quiet, [kind::RELEASE, kind::FRAME, kind::DROP]);
        // (What the page answers with a turn of its own stays news: its layout, an input, the pointer's look, its regions.)
        for k in [kind::HELLO, kind::LAYOUT, kind::INPUT, kind::CURSOR, kind::REGIONS] {
            assert!(!kind::only_taken(k));
        }
    }

    #[test]
    fn a_link_carries_frames_in_order_and_says_when_it_ends() {
        let (a, b) = pair();
        let (window, page) = (Channel::new(a).unwrap(), Channel::new(b).unwrap());
        for n in 0..50 {
            window.send(kind::INPUT, &Input::Move { x: n as f64, y: 0.0 }.to_json(n));
        }
        let mut got = Vec::new();
        assert!(wait_for(|| {
            got.extend(page.take());
            got.len() == 50
        }));
        for (n, (k, body)) in got.iter().enumerate() {
            assert_eq!(*k, kind::INPUT);
            let (input, sent) = Input::parse(std::str::from_utf8(body).unwrap()).unwrap();
            assert_eq!((input, sent), (Input::Move { x: n as f64, y: 0.0 }, n as u64), "in the order sent");
        }
        assert!(!page.closed());
        drop(window);
        assert!(wait_for(|| page.closed()), "the window's end gone: the page host's link says so");
    }

    #[test]
    fn a_window_without_the_token_is_never_handed_over() {
        let folder = std::env::temp_dir().join(format!("lfh-view-link-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&folder);
        let path = folder.join("view-1.sock");
        let path = path.to_str().unwrap();
        let listener = Listener::bind(path, "s3cret").unwrap();
        let stranger = connect(path, "guess", 5, "org.example").unwrap();
        let window = connect(path, "s3cret", 7, "org.lilyframe.views.1").unwrap();
        let mut accepted = Vec::new();
        assert!(wait_for(|| {
            accepted.extend(listener.accept());
            !accepted.is_empty()
        }));
        assert!(wait_for(|| stranger.closed()), "the connection without the token closed unheard");
        std::thread::sleep(Duration::from_millis(50));
        accepted.extend(listener.accept());
        assert_eq!(accepted.len(), 1, "only the window with the token");
        let (hello, page) = accepted.pop().unwrap();
        assert_eq!(hello, Hello { window: 7, rendezvous: "org.lilyframe.views.1".into() });
        page.send(kind::CURSOR, "{\"cursor\":3}");
        let mut got = Vec::new();
        assert!(wait_for(|| {
            got.extend(window.take());
            !got.is_empty()
        }));
        assert_eq!(got[0], (kind::CURSOR, b"{\"cursor\":3}".to_vec()));
        drop(listener);
        assert!(!std::path::Path::new(path).exists(), "its socket removed with it");
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// Each end of a link knows the process at the other (here this one): what the window checks a page host's
    /// surfaces against, as they come by another way than the link.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_link_knows_the_process_at_its_other_end() {
        let (a, b) = pair();
        let (window, page) = (Channel::new(a).unwrap(), Channel::new(b).unwrap());
        let me = std::process::id() as i32;
        assert_eq!((window.peer_pid(), page.peer_pid()), (Some(me), Some(me)));
    }

    /// The time an input takes from the window's loop to the page host's (the link alone: both threads and the
    /// socket), measured over a thousand moves; the page host's loop is woken by `plugins::wake` and takes what came.
    #[test]
    fn an_input_crosses_the_link_in_well_under_a_millisecond() {
        let (a, b) = pair();
        let (window, page) = (Channel::new(a).unwrap(), Channel::new(b).unwrap());
        let mut delays = Vec::new();
        for n in 0..1000 {
            window.send(kind::INPUT, &Input::Move { x: n as f64, y: 1.0 }.to_json(now_us()));
            let got = loop {
                let got = page.take();
                if !got.is_empty() {
                    break got;
                }
                std::hint::spin_loop();
            };
            let (_, sent) = Input::parse(std::str::from_utf8(&got[0].1).unwrap()).unwrap();
            delays.push(now_us().saturating_sub(sent));
        }
        delays.sort_unstable();
        let (median, p99) = (delays[500], delays[990]);
        eprintln!("view link: an input across in {median} µs (median), {p99} µs (99th percentile)");
        assert!(median < 1000, "median {median} µs");
    }
}
