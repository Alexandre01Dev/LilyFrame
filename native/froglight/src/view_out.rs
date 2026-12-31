//! A WebContentsView's page host (`--view-out <socket>`; macOS and Windows): the FrogLight that runs a view's page for its
//! webContents' whole life, whichever window shows it (docs/electron-compat.md, "Windows").
//!
//! The window its view is in connects to its socket (lilyframe-host's view_link.rs) and tells it the view's layout and
//! the user's input over it; the page host lays its page out at the view's size, gives it the input as its own window's,
//! and draws each frame into a surface it shares with the window's process (view_surface.rs, view_surface_win.rs), saying FRAME on the link
//! once the frame is whole. Its own window is never shown. A view moved to another window: the new window connects,
//! and the page goes on as it was (its scripts, its timers, its state); the old window's link is closed.

use std::sync::Arc;
use std::time::{Duration, Instant};

use lilyframe_host::composing::TextCaret;
use lilyframe_host::lead::Moves;
use lilyframe_host::view_link::{self, Apart, Channel, Input, Layout, Listener, Region, kind};

use crate::view_surface::{Awake, GpuWaiter, Pool, SurfaceSender};

pub struct ViewOut {
    listener: Listener,
    /// The view's webContents' id (the page host's window id): which view the surfaces sent are for.
    view: u64,
    link: Option<Arc<Channel>>,
    sender: Option<SurfaceSender>,
    /// The view's layout as its window last said it (None: not said yet, or no window).
    pub layout: Option<Layout>,
    /// The last window's layout, kept while no other has said its own.
    last: Option<Layout>,
    pool: Pool,
    /// Waits for the GPU while the next frame is prepared (None: not started yet; inside, None: not to be had).
    gpu: Option<Option<GpuWaiter>>,
    seq: u64,
    /// When the latest input given since the last frame was sent (the window's clock: view_link::now_us).
    input_sent: u64,
    /// When the latest input the page was ever given was sent.
    heard: u64,
    cursor: Option<i32>,
    regions: Option<Vec<Region>>,
    /// The caret the window was last told of.
    caret: Option<Option<TextCaret>>,
    /// A frame was laid out but not drawn (every surface on screen or on its way): drawn once one is given back.
    pub starved: bool,
    /// Since when, and how many times in a row: drawn again soon (`retry_at`), a surface the last window showed being
    /// freed without a word from the new one.
    retry: Option<(Instant, u32)>,
    /// When the last frame was started: the next one of an animation is a beat of the screen later (`beat_in`).
    beat: Option<Instant>,
    /// When the last frame was sent to the window.
    sent_at: Option<Instant>,
    /// The page is seen: the system does not let this process nap.
    awake: Option<Awake>,
    /// The pointer over the page (moved over it, not left): it leaves when its window lets the view go or hides it.
    pointer_in: bool,
    /// What the window said before the page was there to hear it (`meet`), for the first `poll`.
    early: Polled,
    /// The page was laid out and nothing of it drawn yet, nobody seeing it (`withhold`).
    withheld: bool,
    /// The surfaces whose frame the graphics card did not draw, told by the thread that waits for it: never said to the
    /// window, given back at the next `poll`, the page drawn again.
    lost: Arc<std::sync::Mutex<Vec<u32>>>,
}

/// How long a page laid out waits, before its scripts start, for what its window is about to say (`ViewOut::drawn_first`):
/// it comes 20 to 45 ms after the page is known.
const WORD_COMES: Duration = Duration::from_millis(100);

/// What the view's window said since the last turn.
#[derive(Default)]
pub struct Polled {
    /// The input over the view, in order.
    pub inputs: Vec<Input>,
    /// The window, the layout or the focus changed: a frame is drawn for it.
    pub changed: bool,
    /// A surface was given back while a frame waited for one.
    pub unstarved: bool,
}

impl ViewOut {
    /// Listens at `path` for the window of view `view`, those that say `token`.
    pub fn bind(path: &str, token: &str, view: u64) -> Result<ViewOut, String> {
        Ok(ViewOut {
            listener: Listener::bind(path, token)?,
            view,
            link: None,
            sender: None,
            layout: None,
            last: None,
            #[cfg(target_os = "macos")]
            pool: Pool::default(),
            #[cfg(windows)]
            pool: Pool::of_link(view_link::surface_link(path, token)),
            gpu: None,
            awake: None,
            seq: 0,
            input_sent: 0,
            heard: 0,
            cursor: None,
            regions: None,
            caret: None,
            starved: false,
            retry: None,
            beat: None,
            sent_at: None,
            pointer_in: false,
            early: Polled::default(),
            withheld: false,
            lost: Arc::default(),
        })
    }

    /// Whether a window shows the view now: linked, its rendezvous found, the view laid out and seen. Its size in points
    /// and pixels then.
    pub fn showing(&self) -> Option<Layout> {
        let layout = self.layout?;
        (self.link.is_some() && self.sender.is_some() && layout.visible && layout.width > 0.0 && layout.height > 0.0).then_some(layout)
    }

    /// What a window has of the view, for a trace.
    pub fn shown_by(&self) -> String {
        format!("a window's link {}, its port {}, layout {:?}", self.link.is_some(), self.sender.is_some(), self.layout)
    }

    /// The layout the page is laid out at: its window's, else the last window's (a view taken out of its window or
    /// moved to another keeps its size, as in Electron; None before any window). An empty one is none: a window says
    /// it for a view it has not laid out yet.
    pub fn laid_out(&self) -> Option<Layout> {
        self.layout.filter(sized).or(self.last)
    }

    /// When the frame that had no surface to draw into is drawn again (None: none waits): soon, then less often while
    /// none frees (a quarter of a beat, twice as long each time, up to the heartbeat's 500 ms): Core Animation says
    /// nothing when it lets a surface go.
    pub fn retry_at(&self) -> Option<Instant> {
        self.retry.map(|(at, n)| at + (self.step() / 4 * (1u32 << n.min(10))).min(Duration::from_millis(500)))
    }

    /// The time between two frames of the screen the view's window is on (60 a second when it did not say).
    pub fn step(&self) -> Duration {
        let hz = self.layout.or(self.last).map_or(0.0, |l| l.hz);
        Duration::from_secs_f32(1.0 / if hz > 0.0 { hz } else { 60.0 })
    }

    /// How long until the next frame of what moves by itself (an animation): no present of its own paces a page host, its
    /// window's screen does. A beat after the last one; a moment while no surface is free. None: now.
    pub fn beat_in(&self, now: Instant) -> Option<Duration> {
        let due = self.beat.map(|b| b + self.step()).and_then(|due| due.checked_duration_since(now)).unwrap_or_default();
        let room = if self.pool.full() { self.step() / 4 } else { Duration::ZERO };
        // (Less than a third of a millisecond: not worth a wait.)
        Some(due.max(room)).filter(|w| *w >= Duration::from_micros(300))
    }

    /// How long the next frame may wait for the window to take the last one (Windows: they have one surface, and one is
    /// shown at each of the screen's frames): made sooner it has nowhere to go, and is made again; every other frame of
    /// an animated page were. None: none is waited for, or not by a window that shows none any more.
    #[cfg(windows)]
    pub fn room_in(&self, now: Instant) -> Option<Duration> {
        let until = self.sent_at.filter(|_| self.pool.full())? + self.step() * 2;
        until.checked_duration_since(now).filter(|w| *w >= Duration::from_micros(300))
    }

    /// A frame starts: the beats go on from it, or from the time it was due when it is only a little late.
    pub fn beaten(&mut self, now: Instant) {
        let due = self.beat.map(|b| b + self.step());
        self.beat = Some(due.filter(|d| *d <= now && now.duration_since(*d) < self.step() / 2).unwrap_or(now));
    }

    /// Whether the keys go to the page (its window focused, the view's page the focused one): None without a window.
    pub fn focused(&self) -> Option<bool> {
        self.link.as_ref().map(|_| self.layout.is_some_and(|l| l.focused))
    }

    /// Takes in what the window said, for a page that is not there yet: its next `poll` is told it all.
    pub fn meet(&mut self) {
        self.early = self.poll();
    }

    /// The layout the window shows the view at, waited for: it says it as it links to the view, about when the page is
    /// asked for. None once `whole` says the page itself is ready.
    #[cfg(any(target_os = "macos", windows))]
    pub fn wait_shown(&mut self, whole: impl Fn() -> bool) -> Option<Layout> {
        loop {
            self.meet();
            if let Some(layout) = self.showing() {
                return Some(layout);
            }
            if whole() {
                return None;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// The frame laid out is not drawn, nobody seeing the page.
    pub fn withhold(&mut self) {
        self.withheld = self.seq == 0;
    }

    /// Whether the page, its scripts about to start, is to be drawn before: its first frame was not, its window not having
    /// said how it shows it when that frame was begun, and it has since. (The scripts started then, and the first picture
    /// waited for them: 0.4 s for a page of GitHub.) Once: the next time, they start.
    ///
    /// `coming`: its view is one to be seen in a window that has said nothing yet, and is about to: heard for a little, until
    /// it says anything, that nobody sees the page too.
    pub fn drawn_first(&mut self, coming: bool) -> bool {
        let until = Instant::now() + WORD_COMES;
        self.drawn_first_waiting(coming, || {
            std::thread::sleep(Duration::from_millis(1));
            Instant::now() < until
        })
    }

    /// `pause`: a moment between two looks at what the window says, false once that was long enough.
    fn drawn_first_waiting(&mut self, coming: bool, mut pause: impl FnMut() -> bool) -> bool {
        if !std::mem::take(&mut self.withheld) {
            return false;
        }
        while coming && self.layout.is_none() && pause() {
            self.meet();
        }
        self.showing().is_some()
    }

    /// A picture already made (`w` by `h` pixels) shown as a frame: `fill` puts it in the surface's rows, and says whether
    /// it could. Whether it was sent.
    #[cfg(target_os = "macos")]
    pub fn show_pixels(&mut self, w: i32, h: i32, fill: impl FnOnce(&mut [u8]) -> bool) -> bool {
        if self.begin_held(w, h).is_none() {
            return false;
        }
        if self.pool.fill(|pixels, _| fill(pixels)) != Some(true) {
            self.pool.abandon();
            return false;
        }
        self.end(h, 1.0, &[])
    }

    /// Calls `done` with the last frame's surface once the GPU has drawn it.
    #[cfg(any(target_os = "macos", windows))]
    pub fn with_last(&mut self, done: Box<dyn FnOnce(crate::view_surface::Shot) + Send>) {
        let Some(shot) = self.pool.last() else { return };
        if let Some(Some(gpu)) = &self.gpu {
            gpu.after(Box::new(move |drawn| {
                if drawn {
                    done(shot);
                }
            }));
        }
    }

    /// What the window said since the last turn (a new window taking the view first: the last connected wins).
    pub fn poll(&mut self) -> Polled {
        let mut out = std::mem::take(&mut self.early);
        for surface in std::mem::take(&mut *self.lost.lock().unwrap_or_else(|e| e.into_inner())) {
            trace_sent("lost: surface", surface.into());
            self.pool.release(surface);
            out.unstarved = true;
        }
        for (hello, channel) in self.listener.accept() {
            if let Some(old) = self.link.take() {
                old.close();
            }
            self.sender = match SurfaceSender::look_up(&hello.rendezvous) {
                Ok(s) => Some(s),
                Err(why) => {
                    eprintln!("view out: window {}'s rendezvous: {why}", hello.window);
                    None
                }
            };
            self.link = Some(Arc::new(channel));
            self.reset(&mut out);
            out.changed = true;
        }
        if self.link.as_ref().is_some_and(|l| l.closed()) {
            self.link = None;
            self.sender = None;
            self.reset(&mut out);
            out.changed = true;
        }
        let Some(link) = self.link.as_ref() else { return out };
        for (k, body) in link.take() {
            let text = String::from_utf8_lossy(&body);
            match k {
                kind::LAYOUT => {
                    if let Some(layout) = Layout::parse(&text).map(|l| Layout { scale: view_link::density(l.width, l.height, l.scale), ..l })
                        && self.layout != Some(layout)
                    {
                        // (Hidden with the pointer over it: the pointer has left it.)
                        if !layout.visible && std::mem::take(&mut self.pointer_in) {
                            out.inputs.push(Input::Leave);
                        }
                        lilyframe_host::session::set_screen_origin(layout.origin.0, layout.origin.1);
                        let on = |l: &Layout| (l.visible, l.focused, l.scale, l.hz);
                        #[cfg(target_os = "macos")]
                        if self.layout.as_ref().map(on) != Some(on(&layout)) {
                            crate::no_window::screen_may_differ();
                        }
                        #[cfg(windows)]
                        let _ = on;
                        // (The window moved with it: nothing of the page changes.)
                        out.changed |= self.layout.map(|was| Layout { origin: layout.origin, ..was }) != Some(layout);
                        self.layout = Some(layout);
                    }
                }
                kind::INPUT => {
                    if let Some((input, sent)) = Input::parse(&text) {
                        self.input_sent = self.input_sent.max(sent);
                        self.heard = self.heard.max(sent);
                        match input {
                            Input::Move { .. } => self.pointer_in = true,
                            Input::Leave => self.pointer_in = false,
                            _ => {}
                        }
                        out.inputs.push(input);
                    }
                }
                kind::RELEASE => {
                    if let Some(s) = released(&text) {
                        trace_sent("given back: surface", s as u64);
                        self.pool.release(s);
                        self.retry = None;
                        if std::mem::take(&mut self.starved) {
                            out.unstarved = true;
                        }
                    }
                }
                _ => {}
            }
        }
        if self.layout.is_some_and(|l| l.visible) != self.awake.is_some() {
            self.awake = if self.awake.is_some() { None } else { Some(Awake::start()) };
        }
        out
    }

    /// Another window (or none): nothing of the last one's kept; the pointer that was over the page has left it.
    fn reset(&mut self, out: &mut Polled) {
        self.last = self.layout.filter(sized).or(self.last);
        self.layout = None;
        self.pool.new_window();
        self.cursor = None;
        self.caret = None;
        self.regions = None;
        self.starved = false;
        self.retry = None;
        if std::mem::take(&mut self.pointer_in) {
            out.inputs.push(Input::Leave);
        }
    }

    /// The page rests: what its next frames make again is given back, the window told of it.
    pub fn trim(&mut self) {
        let hidden = self.layout.is_some_and(|l| !l.visible);
        let dropped = self.pool.trim(hidden);
        self.let_go(dropped);
    }

    /// Between two frames: the surfaces they no longer need given back.
    pub fn rest(&mut self, now: Instant) {
        let dropped = self.pool.rest(now);
        self.let_go(dropped);
    }

    fn let_go(&self, dropped: Vec<u32>) {
        if let Some(link) = self.link.as_ref().filter(|_| !dropped.is_empty()) {
            link.send(kind::DROP, &view_link::drop_to_json(&dropped));
        }
    }

    /// No surface to draw the frame into: drawn when one is given back, or soon (`retry_at`).
    fn starve(&mut self) {
        trace_sent(&format!("no surface ({} ) after frame", self.pool.held_by()), self.seq);
        self.starved = true;
        let n = self.retry.map_or(0, |(_, n)| n + 1);
        self.retry = Some((Instant::now(), n));
    }

    /// The framebuffer the next frame is drawn into (`w` by `h` pixels), bound by the caller; None when none is free
    /// (the frame is then not drawn: `starved`).
    pub fn begin(&mut self, w: i32, h: i32) -> Option<u32> {
        match self.pool.acquire(w, h) {
            Ok(Some(fbo)) => {
                self.retry = None;
                Some(fbo)
            }
            Ok(None) => {
                self.starve();
                None
            }
            Err(why) => {
                eprintln!("view out: no surface to draw into: {why}");
                self.starve();
                None
            }
        }
    }

    /// The input the window sent that no turn has taken yet (it stays for `poll`).
    #[cfg(any(target_os = "macos", windows))]
    pub fn input_waiting(&self) -> Vec<(Input, u64)> {
        self.link.as_ref().map(|l| l.input_waiting()).unwrap_or_default()
    }

    /// As `begin`, for a frame drawn while the page is busy: the surfaces given back meanwhile are taken in; none free is
    /// no matter, the next one comes a frame later.
    #[cfg(any(target_os = "macos", windows))]
    pub fn begin_held(&mut self, w: i32, h: i32) -> Option<u32> {
        let link = self.link.as_ref()?;
        for body in link.take_kind(kind::RELEASE) {
            if let Some(s) = released(&String::from_utf8_lossy(&body)) {
                self.pool.release(s);
            }
        }
        let fbo = self.pool.acquire(w, h).ok().flatten();
        if fbo.is_none() {
            trace_sent(&format!("held: no surface ({} ) after frame", self.pool.held_by()), self.seq);
        }
        fbo
    }

    /// The frame drawn into the surface `begin` gave: its surface sent to the window if it never was, FRAME said once the
    /// GPU has drawn it. False when it could not be sent. `apart`: the things of the page given apart in it, under its first
    /// `page` rows, at `scale` pixels a point.
    pub fn end(&mut self, page: i32, scale: f32, apart: &[Apart]) -> bool {
        self.end_moving(page, scale, apart, None)
    }

    /// When the latest input the page was given was sent.
    pub fn heard(&self) -> u64 {
        self.heard
    }

    /// `end`, for a picture its window may move (`lead`), `page` the view's rows.
    pub fn end_moving(&mut self, page: i32, scale: f32, apart: &[Apart], moves: Option<Moves>) -> bool {
        let Some((id, w, h, announce, dropped)) = self.pool.finish() else {
            trace_sent("not sent: no surface drawn, after frame", self.seq);
            return false;
        };
        let sent = !announce || match (self.sender.as_ref(), self.pool.surface(id)) {
            (Some(sender), Some(io)) => sender.send(self.view, id, io),
            _ => false,
        };
        self.pool.announced(id, sent);
        let Some(link) = self.link.as_ref().filter(|_| sent) else {
            trace_sent(&format!("not sent: surface {id}, link {}, given {sent}, after frame", self.link.is_some()), self.seq);
            return false;
        };
        self.seq += 1;
        self.sent_at = Some(Instant::now());
        trace_sent("sent: frame", self.seq);
        let frame = view_link::Frame { surface: id, width: w, height: h, seq: self.seq, input: std::mem::take(&mut self.input_sent), dropped, page, scale, apart: apart.to_vec(), moves };
        #[cfg(target_os = "macos")]
        let shot = shot_of(self.seq).zip(self.pool.last());
        let (lost, dropped) = (self.lost.clone(), frame.dropped.clone());
        let (link, frame) = (link.clone(), frame.to_json());
        let done = move |drawn: bool| {
            // (Not whole, the graphics card stuck or gone: the window keeps the one it shows, the surface is free again.)
            if !drawn {
                if !dropped.is_empty() {
                    link.send(kind::DROP, &view_link::drop_to_json(&dropped));
                }
                return lost.lock().unwrap_or_else(|e| e.into_inner()).push(id);
            }
            #[cfg(target_os = "macos")]
            if let Some((path, shot)) = shot {
                keep_shot(&path, &shot);
            }
            link.send(kind::FRAME, &frame);
        };
        match self.gpu.get_or_insert_with(GpuWaiter::start) {
            Some(gpu) => gpu.after(Box::new(done)),
            None => {
                crate::view_surface::finish();
                done(true);
            }
        }
        true
    }

    /// The pointer's look over the page (0 the default, else a CSS keyword's index + 1), told when it changed.
    pub fn cursor(&mut self, cursor: i32) {
        if let Some(link) = self.link.as_ref()
            && self.cursor != Some(cursor)
        {
            self.cursor = Some(cursor);
            link.send(kind::CURSOR, &format!("{{\"cursor\":{cursor}}}"));
        }
    }

    /// The caret of what takes text in the page (the view's points), told when it changed.
    pub fn caret(&mut self, caret: Option<TextCaret>) {
        if let Some(link) = self.link.as_ref()
            && self.caret != Some(caret)
        {
            self.caret = Some(caret);
            link.send(kind::CARET, &TextCaret::to_json(caret));
        }
    }

    /// The page's draggable regions (the view's points), told when they changed.
    pub fn regions(&mut self, regions: Vec<Region>) {
        if let Some(link) = self.link.as_ref()
            && self.regions.as_ref() != Some(&regions)
        {
            link.send(kind::REGIONS, &view_link::regions_to_json(&regions));
            self.regions = Some(regions);
        }
    }
}

/// FROGLIGHT_TRACE_SENT=<file>: when each frame was given to the window (what the user sees move), a line each.
fn trace_sent(what: &str, seq: u64) {
    use std::io::Write;
    static FILE: std::sync::OnceLock<Option<std::fs::File>> = std::sync::OnceLock::new();
    let file = FILE.get_or_init(|| {
        let path = std::env::var_os("FROGLIGHT_TRACE_SENT")?;
        std::fs::OpenOptions::new().create(true).append(true).open(path).ok()
    });
    if let Some(mut file) = file.as_ref() {
        if let Err(why) = file.write_all(format!("{what} {seq} at {:.1} ms\n", view_link::now_us() as f64 / 1000.0).as_bytes()) {
            eprintln!("view out: the trace of the frames sent is not written: {why}");
        }
    }
}

/// FROGLIGHT_VIEW_SHOTS=<prefix>: each frame as it is in its surface when its window is told of it, in `<prefix>-<frame>.bmp`
/// (a frame told before the GPU was done with it shows there what it lacks).
#[cfg(target_os = "macos")]
fn shot_of(seq: u64) -> Option<String> {
    static PREFIX: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    let prefix = PREFIX.get_or_init(|| std::env::var("FROGLIGHT_VIEW_SHOTS").ok().filter(|p| !p.is_empty())).as_ref()?;
    Some(format!("{prefix}-{seq:06}.bmp"))
}

/// A surface's picture in a file: 32-bit BMP, whose rows go up as the surface's do on macOS.
#[cfg(target_os = "macos")]
fn keep_shot(path: &str, shot: &crate::view_surface::Shot) {
    let (w, h) = (shot.io.width(), shot.io.height());
    let kept = shot.io.read(|pixels, stride| {
        let row = w as usize * 4;
        let mut file = Vec::with_capacity(54 + row * h as usize);
        file.extend(*b"BM");
        file.extend((54 + row as u32 * h as u32).to_le_bytes());
        file.extend([0; 4]);
        file.extend([54u32, 40].map(u32::to_le_bytes).concat());
        file.extend([w, h].map(i32::to_le_bytes).concat());
        file.extend([1u16, 32].map(u16::to_le_bytes).concat());
        file.extend([0; 24]);
        for line in pixels.chunks(stride).take(h as usize) {
            file.extend(&line[..row]);
        }
        std::fs::write(path, file)
    });
    if !matches!(kept, Some(Ok(()))) {
        eprintln!("view out: {path} not written");
    }
}

/// The surface a RELEASE gives back.
fn released(text: &str) -> Option<u32> {
    lilyframe_host::json::parse(text)?.get("surface").and_then(lilyframe_host::json::Json::num).map(|s| s as u32)
}

/// Whether a layout has a size to lay a page out at.
fn sized(l: &Layout) -> bool {
    l.width > 0.0 && l.height > 0.0
}

/// An RRGGBBAA colour premultiplied by its alpha (a surface's pixels are, as Core Animation reads them).
pub fn premultiplied(rgba: u32) -> u32 {
    let a = rgba & 0xFF;
    let c = |shift: u32| (((rgba >> shift) & 0xFF) * a / 255) << shift;
    c(24) | c(16) | c(8) | a
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use crate::view_surface::Rendezvous;

    fn poll_until(out: &mut ViewOut, mut done: impl FnMut(&Polled, &ViewOut) -> bool) -> Polled {
        let until = Instant::now() + Duration::from_secs(5);
        let mut all = Polled::default();
        while Instant::now() < until {
            let p = out.poll();
            all.changed |= p.changed;
            all.unstarved |= p.unstarved;
            all.inputs.extend(p.inputs);
            if done(&all, out) {
                return all;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        panic!("never came");
    }

    /// A view's page host goes on through its view's move to another window: the window that connects last takes the
    /// view (its layout, its input), the one before is let go, and nothing of what it said is kept.
    #[test]
    fn the_window_that_connects_last_takes_the_view() {
        let folder = std::env::temp_dir().join(format!("froglight-view-out-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&folder);
        let path = folder.join("view-9.sock");
        let path = path.to_str().unwrap();
        let name = |n: u32| format!("org.lilyframe.views.test.{}.{n}", std::process::id());
        let (first_rv, second_rv) = (Rendezvous::check_in_as(&name(1)).unwrap(), Rendezvous::check_in_as(&name(2)).unwrap());
        let mut out = ViewOut::bind(path, "tok", 9).unwrap();
        assert!(out.showing().is_none() && out.focused().is_none(), "no window yet");

        let first = view_link::connect(path, "tok", 1, &first_rv.name).unwrap();
        let layout = Layout { width: 300.0, height: 200.0, scale: 2.0, visible: true, focused: true, background: 0xFFFF_FFFF, hz: 120.0, origin: (0.0, 0.0) };
        first.send(kind::LAYOUT, &layout.to_json());
        first.send(kind::INPUT, &Input::Move { x: 5.0, y: 6.0 }.to_json(view_link::now_us()));
        let got = poll_until(&mut out, |p, o| o.layout.is_some() && !p.inputs.is_empty());
        assert!(got.changed);
        assert_eq!(got.inputs, vec![Input::Move { x: 5.0, y: 6.0 }]);
        assert_eq!(out.showing(), Some(layout));
        assert_eq!(out.focused(), Some(true));

        // Moved to another window: it connects; the first one's link is closed, its layout forgotten until the new
        // one says its own.
        let second = view_link::connect(path, "tok", 2, &second_rv.name).unwrap();
        poll_until(&mut out, |p, o| p.changed && o.layout.is_none());
        assert_eq!(out.laid_out(), Some(layout), "laid out at the size it had until the new window says its own");
        let until = Instant::now() + Duration::from_secs(5);
        while !first.closed() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(first.closed(), "the window it left let go");
        let hidden = Layout { visible: false, focused: false, ..layout };
        second.send(kind::LAYOUT, &hidden.to_json());
        poll_until(&mut out, |_, o| o.layout == Some(hidden));
        assert_eq!(out.laid_out(), Some(hidden));
        assert_eq!(out.showing(), None, "laid out but not seen: not drawn");
        assert_eq!(out.focused(), Some(false));
        drop(out);
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// The turns of a page host as the program's loop makes them, its window saying `word` while the page lays its first
    /// frame out: how many frames are drawn before the page's scripts start.
    fn drawn_before_scripts(name: &str, word: Option<Layout>) -> usize {
        let folder = std::env::temp_dir().join(format!("froglight-view-out-{name}-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&folder);
        let path = folder.join("view.sock");
        let path = path.to_str().unwrap();
        let rv = Rendezvous::check_in_as(&format!("org.lilyframe.views.test.{}.{name}", std::process::id())).unwrap();
        let mut out = ViewOut::bind(path, "tok", 11).unwrap();
        let mut window = None;
        let (mut laid_out, mut drawn) = (0, 0);
        for _turn in 0..8 {
            out.poll();
            let unseen = out.showing().is_none();
            if laid_out >= 1 && !out.drawn_first(false) {
                break;
            }
            if let Some(layout) = word.filter(|_| laid_out == 0) {
                let link = view_link::connect(path, "tok", 1, &rv.name).unwrap();
                link.send(kind::LAYOUT, &layout.to_json());
                window = Some(link);
                let until = Instant::now() + Duration::from_secs(5);
                while out.layout.is_none() && Instant::now() < until {
                    out.meet();
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
            laid_out += 1;
            if unseen {
                out.withhold();
            } else {
                drawn += 1;
            }
        }
        drop((out, window));
        let _ = std::fs::remove_dir_all(&folder);
        drawn
    }

    /// A page that its window shows once its first frame is begun is drawn before its scripts start; one nobody sees has them
    /// started, nothing drawn.
    #[test]
    fn a_page_shown_is_drawn_before_its_scripts_start() {
        let shown = Layout { width: 300.0, height: 200.0, scale: 2.0, visible: true, focused: true, background: 0xFFFF_FFFF, hz: 120.0, origin: (0.0, 0.0) };
        assert_eq!(drawn_before_scripts("shown", Some(shown)), 1);
        assert_eq!(drawn_before_scripts("behind", Some(Layout { visible: false, ..shown })), 0, "a tab in the background");
        assert_eq!(drawn_before_scripts("nobody", None), 0, "in no window");
    }

    /// A page laid out whose window has said nothing: how many moments it waits before its scripts start, the window saying
    /// `word` in the third, and whether it is drawn first.
    fn moments_waited(name: &str, coming: bool, word: Option<Layout>) -> (usize, bool) {
        let folder = std::env::temp_dir().join(format!("froglight-view-out-{name}-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&folder);
        let path = folder.join("view.sock");
        let path = path.to_str().unwrap();
        let rv = Rendezvous::check_in_as(&format!("org.lilyframe.views.test.{}.{name}", std::process::id())).unwrap();
        let mut out = ViewOut::bind(path, "tok", 12).unwrap();
        let link = view_link::connect(path, "tok", 1, &rv.name).unwrap();
        out.withhold();
        let mut moments = 0;
        let first = out.drawn_first_waiting(coming, || {
            moments += 1;
            if let Some(layout) = word.filter(|_| moments == 3) {
                link.send(kind::LAYOUT, &layout.to_json());
            }
            // (Longer than what is said takes to come.)
            std::thread::sleep(Duration::from_millis(if moments >= 3 { 100 } else { 1 }));
            moments < 12
        });
        drop((out, link));
        let _ = std::fs::remove_dir_all(&folder);
        (moments, first)
    }

    /// What a window is about to say of a page is waited for until it says anything, and not for ever; a page in the
    /// background, or in no window, waits for nothing.
    #[test]
    fn a_page_waits_for_its_window_s_word_and_no_longer() {
        let shown = Layout { width: 300.0, height: 200.0, scale: 2.0, visible: true, focused: true, background: 0xFFFF_FFFF, hz: 120.0, origin: (0.0, 0.0) };
        assert_eq!(moments_waited("background", false, Some(shown)), (0, false), "a tab in the background");
        let (moments, first) = moments_waited("seen", true, Some(shown));
        assert!((3..12).contains(&moments) && first, "said to be seen: {moments} moments, drawn first {first}");
        let (moments, first) = moments_waited("not-seen", true, Some(Layout { visible: false, ..shown }));
        assert!((3..12).contains(&moments) && !first, "said not to be seen: {moments} moments, drawn first {first}");
        assert_eq!(moments_waited("silent", true, None), (12, false), "a window that says nothing");
    }

    /// A window that has not laid its view out yet says an empty layout first (the view not in its layout yet): the
    /// page keeps the size it had. (Before, it was laid out at its own hidden window's size in between, 800 by 600.)
    #[test]
    fn an_empty_layout_keeps_the_size_the_page_had() {
        let folder = std::env::temp_dir().join(format!("froglight-view-out-empty-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&folder);
        let path = folder.join("view-10.sock");
        let path = path.to_str().unwrap();
        let name = |n: u32| format!("org.lilyframe.views.test.{}.{n}", std::process::id());
        let rv: Vec<Rendezvous> = (11..14).map(|n| Rendezvous::check_in_as(&name(n)).unwrap()).collect();
        let mut out = ViewOut::bind(path, "tok", 10).unwrap();
        let first = view_link::connect(path, "tok", 1, &rv[0].name).unwrap();
        let layout = Layout { width: 300.0, height: 200.0, scale: 2.0, visible: true, focused: true, background: 0xFFFF_FFFF, hz: 120.0, origin: (0.0, 0.0) };
        first.send(kind::LAYOUT, &layout.to_json());
        poll_until(&mut out, |_, o| o.layout == Some(layout));
        // Moved to a window that says an empty layout before its own.
        let second = view_link::connect(path, "tok", 2, &rv[1].name).unwrap();
        poll_until(&mut out, |p, o| p.changed && o.layout.is_none());
        let empty = Layout { width: 0.0, height: 0.0, visible: false, focused: false, ..layout };
        second.send(kind::LAYOUT, &empty.to_json());
        poll_until(&mut out, |_, o| o.layout == Some(empty));
        assert_eq!(out.laid_out(), Some(layout), "the size it had, not none");
        // And moved on before that window laid it out: still that size.
        let _third = view_link::connect(path, "tok", 3, &rv[2].name).unwrap();
        poll_until(&mut out, |p, o| p.changed && o.layout.is_none());
        assert_eq!(out.laid_out(), Some(layout));
        drop(out);
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// The pointer over the page when its window lets it go (the view taken out or moved, its window gone) or hides it:
    /// the page hears it leave. (Before, its hover stayed.)
    #[test]
    fn the_page_hears_the_pointer_leave_when_its_window_lets_go() {
        let folder = std::env::temp_dir().join(format!("froglight-view-out-leave-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&folder);
        let path = folder.join("view-11.sock");
        let path = path.to_str().unwrap();
        let name = |n: u32| format!("org.lilyframe.views.test.{}.{n}", std::process::id());
        let rv: Vec<Rendezvous> = (21..23).map(|n| Rendezvous::check_in_as(&name(n)).unwrap()).collect();
        let mut out = ViewOut::bind(path, "tok", 11).unwrap();
        let layout = Layout { width: 300.0, height: 200.0, scale: 2.0, visible: true, focused: false, background: 0xFFFF_FFFF, hz: 120.0, origin: (0.0, 0.0) };
        let first = view_link::connect(path, "tok", 1, &rv[0].name).unwrap();
        first.send(kind::LAYOUT, &layout.to_json());
        first.send(kind::INPUT, &Input::Move { x: 5.0, y: 6.0 }.to_json(view_link::now_us()));
        let got = poll_until(&mut out, |p, _| !p.inputs.is_empty());
        assert_eq!(got.inputs, vec![Input::Move { x: 5.0, y: 6.0 }]);
        first.close();
        let got = poll_until(&mut out, |p, o| p.changed && o.focused().is_none());
        assert_eq!(got.inputs, vec![Input::Leave], "its window gone");
        // Over it in another window, which hides it.
        let second = view_link::connect(path, "tok", 2, &rv[1].name).unwrap();
        second.send(kind::LAYOUT, &layout.to_json());
        second.send(kind::INPUT, &Input::Move { x: 1.0, y: 1.0 }.to_json(view_link::now_us()));
        let got = poll_until(&mut out, |p, _| !p.inputs.is_empty());
        assert_eq!(got.inputs, vec![Input::Move { x: 1.0, y: 1.0 }], "nothing more of the first window's");
        second.send(kind::LAYOUT, &Layout { visible: false, ..layout }.to_json());
        let got = poll_until(&mut out, |_, o| o.layout.is_some_and(|l| !l.visible));
        assert_eq!(got.inputs, vec![Input::Leave], "hidden");
        drop(out);
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// A frame with no surface to draw into (none free, or none could be made) is drawn again soon, then less often
    /// while none frees: a surface the last window let go of frees without a word from the new one (IOSurfaceIsInUse).
    /// (Before, it waited for the heartbeat, half a second.)
    #[test]
    fn a_starved_frame_is_drawn_again_soon() {
        let folder = std::env::temp_dir().join(format!("froglight-view-out-starved-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&folder);
        let path = folder.join("view-12.sock");
        let path = path.to_str().unwrap();
        let mut out = ViewOut::bind(path, "tok", 12).unwrap();
        assert_eq!(out.retry_at(), None);
        // (No OpenGL context on a test's thread: no surface can be made.)
        let before = Instant::now();
        assert_eq!(out.begin(4, 4), None);
        let first = out.retry_at().expect("drawn again");
        let soon = out.step() / 4;
        assert!(first >= before + soon && first <= Instant::now() + soon, "soon");
        assert_eq!(out.begin(4, 4), None);
        let second = out.retry_at().unwrap();
        assert!(second.duration_since(first) >= soon, "then less often");
        for _ in 0..8 {
            out.begin(4, 4);
        }
        assert!(out.retry_at().unwrap() <= Instant::now() + Duration::from_millis(500), "never later than the heartbeat");
        // A window connecting: drawn for it at once, not on the retry.
        let name = format!("org.lilyframe.views.test.{}.31", std::process::id());
        let rv = Rendezvous::check_in_as(&name).unwrap();
        let _window = view_link::connect(path, "tok", 1, &rv.name).unwrap();
        poll_until(&mut out, |p, _| p.changed);
        assert_eq!(out.retry_at(), None);
        drop(out);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_colour_is_premultiplied_by_its_alpha() {
        assert_eq!(premultiplied(0x1C19_17FF), 0x1C19_17FF);
        assert_eq!(premultiplied(0xFF80_0080), 0x8040_0080);
        assert_eq!(premultiplied(0x1234_5600), 0);
    }
}
