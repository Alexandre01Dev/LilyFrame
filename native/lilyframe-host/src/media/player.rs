//! One media element's playing: a thread that reads its samples (`Feed`), has them decoded a little ahead, and one
//! clock that the pictures and the sound both follow. The host asks for the picture of the moment and when the next is
//! due; a page's scripts read the state and are told when it changed.
//!
//! The thread sleeps while nothing is to be done: paused with its pictures ready, it waits for a command.

use super::buffer::{self, Appended, Cursor, Placing, Ranges, Source};
use super::codecs::Segments;
use super::file::{self, Bytes, Demux, Stop, Web};
use super::{Codec, FOREVER, Movie, SECOND, Sample, Shape, Ticks, Track, seconds};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// A decoded picture, as its platform keeps it.
pub trait Picture: Send + Sync {
    /// Its size in pixels (the coded one; a page is told its track's shown size).
    fn size(&self) -> (u32, u32);
    /// Its pixels, straight RGBA, top row first: for a canvas, a window that takes nothing else.
    fn rgba(&self) -> Option<Vec<u8>>;
    /// The platform's own surface (macOS: an `IOSurfaceRef`, luma then chroma of half its size), null when it has none.
    /// Valid while the picture lives.
    fn surface(&self) -> *mut std::ffi::c_void {
        std::ptr::null_mut()
    }
    /// How its luma and chroma make RGB.
    fn colour(&self) -> Colour {
        Colour::default()
    }
    /// Its luma alone, as it is coded, a byte a pixel.
    fn luma(&self) -> Option<Vec<u8>> {
        None
    }
    /// Its alpha's place, for one that is not opaque.
    fn veil(&self) -> Option<Veil> {
        None
    }
}

/// Where a picture's alpha is: a plane of a platform's surface, a byte a pixel, of the picture's own size.
#[derive(Clone, Copy, Debug)]
pub struct Veil {
    pub surface: *mut std::ffi::c_void,
    pub plane: u32,
    /// The colours were multiplied by it.
    pub premultiplied: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Matrix {
    Bt601,
    #[default]
    Bt709,
    Bt2020,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Colour {
    pub matrix: Matrix,
    /// Its luma takes 0 to 255, not 16 to 235.
    pub full: bool,
}

impl Colour {
    /// RGB from (Y, Cb, Cr) in 0..1: three rows of a factor each for Y, Cb, Cr, and what is added.
    pub fn rows(self) -> [[f32; 4]; 3] {
        let (kr, kb) = match self.matrix {
            Matrix::Bt601 => (0.299f32, 0.114),
            Matrix::Bt709 => (0.2126, 0.0722),
            Matrix::Bt2020 => (0.2627, 0.0593),
        };
        let kg = 1.0 - kr - kb;
        let (y, c, low) = if self.full { (1.0, 1.0, 0.0) } else { (255.0 / 219.0, 255.0 / 224.0, 16.0 / 255.0) };
        let half = 128.0 / 255.0;
        let row = |cb: f32, cr: f32| [y, cb * c, cr * c, -low * y - half * c * (cb + cr)];
        [row(0.0, 2.0 * (1.0 - kr)), row(-2.0 * (1.0 - kb) * kb / kg, -2.0 * (1.0 - kr) * kr / kg), row(2.0 * (1.0 - kb), 0.0)]
    }
}

/// Where a decoder leaves its pictures, from any thread.
pub trait Sink: Send + Sync {
    fn picture(&self, pts: Ticks, duration: Ticks, picture: Result<Arc<dyn Picture>, String>);
}

pub trait Decoder: Send {
    /// Decodes one coded picture, given in decode order. `show`: its picture is wanted (not only those after it).
    fn decode(&mut self, sample: &Sample, show: bool) -> Result<(), String>;
    /// Waits for the pictures of what it was given. (One that could not go on from there may keep the last few, which come
    /// with the next samples.)
    fn flush(&mut self);
    /// Nothing follows for now: every picture of what it was given comes.
    fn end(&mut self) {
        self.flush();
    }
}

pub trait Clock: Send + Sync {
    fn now(&self) -> Ticks;
}

/// The sound's renderer, whose clock the pictures follow.
pub trait Output: Send {
    fn clock(&self) -> Arc<dyn Clock>;
    /// The clock at `at` from now on, going at `rate` (0: stopped).
    fn set_rate(&mut self, rate: f64, at: Ticks);
    fn set_volume(&mut self, volume: f32, muted: bool);
    fn enqueue(&mut self, track: &Track, sample: &Sample) -> Result<(), String>;
    /// Whether it takes more now.
    fn wants(&self) -> bool;
    fn flush(&mut self);
    fn failed(&self) -> Option<String>;
}

/// What a platform decodes and plays with.
pub trait Platform: Send + Sync {
    fn decodes(&self, codec: Codec) -> bool;
    fn decoder(&self, track: &Track, sink: Arc<dyn Sink>) -> Result<Box<dyn Decoder>, String>;
    fn output(&self) -> Result<Box<dyn Output>, String>;
}

/// A clock of the computer's own: for pictures without sound.
struct Steady(Mutex<(Instant, Ticks, f64)>);

impl Steady {
    fn new() -> Steady {
        Steady(Mutex::new((Instant::now(), 0, 0.0)))
    }
    fn set(&self, rate: f64, at: Ticks) {
        *lock(&self.0) = (Instant::now(), at, rate);
    }
}

impl Clock for Steady {
    fn now(&self) -> Ticks {
        let (since, at, rate) = *lock(&self.0);
        at + super::from_seconds(since.elapsed().as_secs_f64() * rate)
    }
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What is played.
pub enum From {
    /// A file of the disk, checked by the view (`video::playable`).
    Disk(std::path::PathBuf),
    /// A file whose bytes the page's side brings (`State::need`, `Player::data`).
    Web,
    /// A `MediaSource`.
    Source,
}

/// Why nothing (more) plays: `MediaError`'s codes.
#[derive(Clone, Debug, PartialEq)]
pub struct Failure {
    pub code: u8,
    pub why: String,
}
pub const NETWORK: u8 = 2;
pub const DECODE: u8 = 3;
pub const UNSUPPORTED: u8 = 4;

/// What became of a `SourceBuffer`'s operation.
#[derive(Debug)]
pub struct Answer {
    pub source: u32,
    pub result: Result<Appended, String>,
}

struct Frame {
    pts: Ticks,
    end: Ticks,
    picture: Arc<dyn Picture>,
    /// The size its track shows it at.
    shown: (u32, u32),
}

/// A player as its host and its page see it.
pub struct State {
    pub paused: bool,
    pub rate: f64,
    pub volume: f32,
    pub muted: bool,
    pub looping: bool,
    /// None until its metadata are read.
    pub movie: Option<Movie>,
    /// None: not known (a live stream).
    pub duration: Option<Ticks>,
    /// The size of the picture shown, or of the first to be.
    pub size: Option<(u32, u32)>,
    pub sound: bool,
    /// Its sound is heard now: it plays, and is neither muted nor at no volume.
    pub audible: bool,
    /// `readyState`.
    pub ready: u8,
    pub seeking: bool,
    /// The seeks that ended (a loop's too).
    pub seeks: u64,
    pub ended: bool,
    /// It should play and lacks data.
    pub waiting: bool,
    pub error: Option<Failure>,
    pub buffered: Ranges,
    /// The bytes of the file wanted, from there on; whether playing waits for them.
    pub need: Option<(u64, bool)>,
    pub answers: Vec<Answer>,
    pub presented: u64,
    pub dropped: u64,
    /// Goes up at each change a page is told of.
    pub version: u64,
    clock: Option<Arc<dyn Clock>>,
    running: bool,
    position: Ticks,
    /// What the clock is never said to be beyond: the end of what can play.
    limit: Ticks,
    frames: VecDeque<Frame>,
    flying: usize,
    current: Option<Frame>,
    serial: u64,
    epoch: u64,
    /// Pictures that end before are not shown (a seek's way to its time).
    from: Ticks,
    /// The pictures given that did not come back, since one did.
    lost: usize,
    asked: Instant,
}

impl State {
    pub fn now(&self) -> Ticks {
        match &self.clock {
            Some(clock) if self.running => clock.now().max(self.position).min(self.limit.max(self.position)),
            _ => self.position,
        }
    }

    pub fn playing(&self) -> bool {
        self.running
    }

    /// The time of the picture shown.
    pub fn shown_at(&self) -> Option<Ticks> {
        self.current.as_ref().map(|f| f.pts)
    }
}

type Wake = Arc<dyn Fn() + Send + Sync>;

struct Shared {
    state: Mutex<State>,
    wake: Wake,
    /// Its page let it go: nothing more is decoded for it.
    gone: AtomicBool,
}

/// The picture to show now.
pub struct Shown {
    /// Another number for each picture.
    pub serial: u64,
    pub picture: Arc<dyn Picture>,
    pub size: (u32, u32),
    pub pts: Ticks,
}

enum Command {
    Nudge,
    Play(bool),
    Seek(Ticks),
    Rate(f64),
    Volume,
    Data { at: u64, total: Option<u64>, bytes: Vec<u8> },
    Lost(String),
    Add(u32, Segments),
    Drop(u32),
    Change(u32, Segments),
    Append(u32, Vec<u8>, Placing),
    Remove(u32, Ticks, Ticks),
    Abort(u32),
    Ended(bool),
    Duration,
    Quit,
}

pub struct Player {
    shared: Arc<Shared>,
    send: Sender<Command>,
    /// A Media Source's buffers: an append is refused at once when it does not fit.
    sources: Arc<Mutex<Vec<(u32, Source)>>>,
}

impl Drop for Player {
    fn drop(&mut self) {
        // (Its thread ends by itself: a decoder's last pictures are not waited for here. The way to a time sought, thousands
        // of pictures in a film with few that stand alone, is left there: it was gone through after the page had closed.)
        self.shared.gone.store(true, Relaxed);
        let _ = self.send.send(Command::Quit);
    }
}

impl Player {
    /// `pictures`: a `<video>`; an `<audio>` plays a film's sound alone. `wake`: called from any thread when the state
    /// changed or a picture awaited came.
    pub fn new(platform: Arc<dyn Platform>, from: From, pictures: bool, wake: Wake) -> std::io::Result<Player> {
        let state = State {
            paused: true,
            rate: 1.0,
            volume: 1.0,
            muted: false,
            looping: false,
            movie: None,
            duration: None,
            size: None,
            sound: false,
            audible: false,
            ready: 0,
            seeking: false,
            seeks: 0,
            ended: false,
            waiting: false,
            error: None,
            buffered: Vec::new(),
            need: None,
            answers: Vec::new(),
            presented: 0,
            dropped: 0,
            version: 0,
            clock: None,
            running: false,
            position: 0,
            limit: 0,
            frames: VecDeque::new(),
            flying: 0,
            current: None,
            serial: 0,
            epoch: 0,
            from: 0,
            lost: 0,
            asked: Instant::now(),
        };
        let shared = Arc::new(Shared { state: Mutex::new(state), wake, gone: AtomicBool::new(false) });
        let sources = Arc::new(Mutex::new(Vec::new()));
        let (send, receive) = channel();
        let feed = match from {
            From::Disk(path) => Feed::File { bytes: Bytes::open(&path)?, demux: None, queues: Vec::new(), ended: false, passed: Vec::new() },
            From::Web => Feed::File { bytes: Bytes::Web(Web::default()), demux: None, queues: Vec::new(), ended: false, passed: Vec::new() },
            From::Source => Feed::Source { sources: sources.clone(), ended: false },
        };
        let engine = Engine {
            shared: shared.clone(),
            send: send.clone(),
            platform,
            pictures,
            feed,
            video: None,
            sound: None,
            track: None,
            decoder: None,
            output: None,
            steady: Arc::new(Steady::new()),
            at: [None; 2],
            pulled: [Pulled::default(); 2],
            given: VecDeque::new(),
            decoded: Ticks::MIN,
            settled: true,
            may_be: false,
            sought: true,
            turned: None,
            loaded: Vec::new(),
            loud: Loud::default(),
        };
        std::thread::Builder::new().name("media".into()).stack_size(2 << 20).spawn(move || engine.run(&receive))?;
        Ok(Player { shared, send, sources })
    }

    fn tell(&self, c: Command) {
        let _ = self.send.send(c);
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.shared.state)
    }

    pub fn play(&self) {
        self.set_paused(false);
    }
    pub fn pause(&self) {
        self.set_paused(true);
    }
    fn set_paused(&self, paused: bool) {
        let mut s = self.state();
        if s.paused == paused {
            return;
        }
        s.paused = paused;
        s.version += 1;
        if paused && s.running {
            // (The time says so at once: its thread stops the clock a moment later, there.)
            s.position = s.now();
            s.running = false;
        }
        drop(s);
        self.tell(Command::Play(!paused));
    }

    pub fn seek(&self, to: Ticks) {
        let mut s = self.state();
        let to = to.clamp(0, s.duration.unwrap_or(FOREVER));
        s.position = to;
        s.running = false;
        (s.seeking, s.ended) = (true, false);
        s.version += 1;
        drop(s);
        self.tell(Command::Seek(to));
    }

    pub fn set_rate(&self, rate: f64) {
        let rate = if rate.is_finite() { rate.clamp(0.0, 16.0) } else { 1.0 };
        self.state().rate = rate;
        self.tell(Command::Rate(rate));
    }

    pub fn set_volume(&self, volume: f32, muted: bool) {
        let mut s = self.state();
        (s.volume, s.muted) = (if volume.is_finite() { volume.clamp(0.0, 1.0) } else { 1.0 }, muted);
        drop(s);
        self.tell(Command::Volume);
    }

    pub fn set_looping(&self, looping: bool) {
        self.state().looping = looping;
        self.tell(Command::Nudge);
    }

    /// Bytes of its file that came, the first at `at`; the file's length when it is known.
    pub fn data(&self, at: u64, total: Option<u64>, bytes: Vec<u8>) {
        self.tell(Command::Data { at, total, bytes });
    }
    /// Its bytes are not to be had.
    pub fn lost(&self, why: &str) {
        self.tell(Command::Lost(why.to_owned()));
    }

    pub fn add_source(&self, id: u32, kind: Segments) {
        self.tell(Command::Add(id, kind));
    }
    pub fn drop_source(&self, id: u32) {
        self.tell(Command::Drop(id));
    }
    pub fn change_source(&self, id: u32, kind: Segments) {
        self.tell(Command::Change(id, kind));
    }
    /// False: it does not fit, even with what was played freed (`QuotaExceededError`).
    pub fn append(&self, id: u32, bytes: Vec<u8>, placing: Placing) -> bool {
        let now = self.state().now();
        let fits = lock(&self.sources).iter_mut().find(|s| s.0 == id).is_none_or(|s| s.1.room(bytes.len(), now));
        if fits {
            self.tell(Command::Append(id, bytes, placing));
        }
        fits
    }
    pub fn remove(&self, id: u32, from: Ticks, to: Ticks) {
        self.tell(Command::Remove(id, from, to));
    }
    pub fn abort(&self, id: u32) {
        self.tell(Command::Abort(id));
    }
    /// What a `SourceBuffer` has.
    pub fn ranges(&self, id: u32, ended: bool) -> Ranges {
        lock(&self.sources).iter().find(|s| s.0 == id).map(|s| s.1.ranges(ended)).unwrap_or_default()
    }
    /// Bytes its sources hold (`about:memory`, the tests).
    pub fn held(&self) -> usize {
        lock(&self.sources).iter().map(|s| s.1.bytes()).sum()
    }
    pub fn end_of_stream(&self, ended: bool) {
        self.tell(Command::Ended(ended));
    }
    pub fn set_duration(&self, duration: Option<Ticks>) {
        self.state().duration = duration;
        self.tell(Command::Duration);
    }

    /// The picture of the moment. Asking for it is what keeps pictures decoded: a player nobody looks at for a second
    /// plays its sound alone.
    pub fn picture(&self) -> Option<Shown> {
        let mut s = self.state();
        let away = s.asked.elapsed() > UNSEEN;
        s.asked = Instant::now();
        let now = s.now();
        let mut taken = 0u64;
        // (During a seek the picture stays: those that wait are of the time before.)
        while !s.seeking && s.frames.front().is_some_and(|f| f.pts <= now || s.current.is_none()) {
            s.current = s.frames.pop_front();
            taken += 1;
        }
        if taken > 0 {
            s.serial += 1;
            s.presented += 1;
            s.dropped += taken - 1;
            let size = s.current.as_ref().map(|f| f.shown);
            if s.size != size {
                s.size = size;
                s.version += 1;
            }
        }
        let shown = s.current.as_ref().map(|f| Shown { serial: s.serial, picture: f.picture.clone(), size: f.shown, pts: f.pts });
        drop(s);
        if taken > 0 || away {
            self.tell(Command::Nudge);
        }
        shown
    }

    /// How long until there is another picture than `drawn` to show. None: none is known to come (one that does wakes
    /// its host).
    pub fn due(&self, drawn: u64) -> Option<Duration> {
        let s = self.state();
        if s.current.is_some() && s.serial != drawn || s.current.is_none() && !s.seeking && !s.frames.is_empty() {
            return Some(Duration::ZERO);
        }
        if !s.running || s.rate <= 0.0 {
            return None;
        }
        let next = s.frames.front()?;
        Some(Duration::from_secs_f64((seconds(next.pts - s.now()) / s.rate).max(0.0)))
    }
}

/// After how long without being asked for a picture none is decoded any more.
const UNSEEN: Duration = Duration::from_millis(1500);
/// How far ahead the sound is given to its renderer, and how much of it starts it.
const SOUND_AHEAD: Ticks = SECOND;
const SOUND_START: Ticks = SECOND / 5;
/// How much must be there for a playing that lacked data to go on.
const RESUME: Ticks = SECOND / 2;
/// What is read ahead of the time.
const READ_AHEAD: Ticks = 2 * SECOND;
/// The sound decoded before a seek's time and not heard (a codec's own warming up: Opus asks for 80 ms).
const WARM: Ticks = SECOND / 10;

/// Sample kinds: a place in the pairs below.
const VIDEO: usize = 0;
const SOUND: usize = 1;

/// Where samples come from.
enum Feed {
    File {
        bytes: Bytes,
        demux: Option<Box<dyn Demux>>,
        /// Samples read and not taken, by track.
        queues: Vec<VecDeque<Sample>>,
        ended: bool,
        /// How far each track was read.
        passed: Vec<Ticks>,
    },
    Source { sources: Arc<Mutex<Vec<(u32, Source)>>>, ended: bool },
}

#[derive(Clone, Copy, Debug, Default)]
struct Pulled {
    /// The last sample's end, in the order they are shown.
    end: Ticks,
    /// There are no more.
    done: bool,
}

/// A sample asked of a feed.
enum Pull {
    Sample(Arc<Track>, Sample),
    /// It is not there yet.
    Wait,
    End,
}

/// A track of the feed: its number in the file, or its source's id and lane.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Which {
    source: u32,
    lane: usize,
}

struct Engine {
    shared: Arc<Shared>,
    send: Sender<Command>,
    platform: Arc<dyn Platform>,
    pictures: bool,
    feed: Feed,
    video: Option<Which>,
    sound: Option<Which>,
    /// The track the last picture was decoded with (a VP9's own shape, read in its key frame).
    track: Option<Arc<Track>>,
    decoder: Option<(Arc<Track>, Arc<Landing>, Box<dyn Decoder>)>,
    /// None while nothing is heard: a muted film pays for no sound.
    output: Option<Box<dyn Output>>,
    steady: Arc<Steady>,
    /// Where each kind was read to in a Media Source.
    at: [Option<Cursor>; 2],
    pulled: [Pulled; 2],
    /// What its output was given of a file's sound and has not played yet: the output that takes its place has it again.
    given: VecDeque<Sample>,
    /// The decode time of the last picture given to the decoder.
    decoded: Ticks,
    /// The picture of the time asked for was found (or there is none).
    settled: bool,
    /// Until it is: its decoder was given one that may be it, since it was last emptied.
    may_be: bool,
    /// The file is read from the time asked for.
    sought: bool,
    /// When a looping film came to its end, until its next turn starts.
    turned: Option<Instant>,
    /// The bytes of a web file that came, in order.
    loaded: Vec<(u64, u64)>,
    loud: Loud,
}

/// How many players of this process are heard. A page of the web has a process of its own: its window is told when the
/// page starts and stops being heard (Electron's `audio-state-changed`).
static HEARD: Mutex<usize> = Mutex::new(0);

/// A player's part of it, given back with the player.
#[derive(Default)]
struct Loud(bool);

impl Loud {
    fn set(&mut self, on: bool) {
        if std::mem::replace(&mut self.0, on) == on {
            return;
        }
        // (Said under the lock: two players that start and stop at once are told of in their order.)
        let mut heard = lock(&HEARD);
        *heard = if on { *heard + 1 } else { *heard - 1 };
        if *heard == on as usize {
            crate::electron::send_event(&format!("{{\"ev\":\"audio-state-changed\",\"audible\":{on}}}"));
        }
    }
}

impl Drop for Loud {
    fn drop(&mut self) {
        self.set(false);
    }
}

struct Landing {
    shared: Arc<Shared>,
    send: Sender<Command>,
    /// The seek its pictures come after.
    epoch: AtomicU64,
    shown: (u32, u32),
    /// Its decoder decodes an alpha beside the pictures.
    veiled: bool,
}

impl Sink for Landing {
    fn picture(&self, pts: Ticks, duration: Ticks, picture: Result<Arc<dyn Picture>, String>) {
        let mut s = lock(&self.shared.state);
        if s.epoch != self.epoch.load(Relaxed) {
            return;
        }
        s.flying = s.flying.saturating_sub(1);
        let end = pts + duration.max(1);
        let mut awaited = false;
        match picture {
            // (One a decoder drops, or that is not wanted: a few after a seek into an open group. A run of them: `fill_pictures`.)
            Err(_) => s.lost += 1,
            Ok(_) if end <= s.from => {}
            Ok(_) if s.current.as_ref().is_some_and(|c| c.pts >= pts) && !s.seeking => s.dropped += 1,
            Ok(picture) => {
                s.lost = 0;
                awaited = s.frames.is_empty();
                let i = s.frames.partition_point(|f| f.pts < pts);
                s.frames.insert(i, Frame { pts, end, picture, shown: self.shown });
            }
        }
        let tell = s.seeking || s.ready < 2;
        drop(s);
        if awaited && !tell {
            (self.shared.wake)();
        }
        if tell {
            let _ = self.send.send(Command::Nudge);
        }
    }
}

impl Engine {
    fn run(mut self, receive: &Receiver<Command>) {
        let mut wait = Some(Duration::ZERO);
        loop {
            let first = match wait {
                Some(d) => match receive.recv_timeout(d) {
                    Ok(c) => Some(c),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => break,
                },
                None => match receive.recv() {
                    Ok(c) => Some(c),
                    Err(_) => break,
                },
            };
            let mut next = first;
            while let Some(c) = next {
                if matches!(c, Command::Quit) {
                    return self.quit();
                }
                self.command(c);
                next = receive.try_recv().ok();
            }
            wait = self.step();
            let on = {
                let mut s = self.state();
                s.audible = self.output.is_some() && s.running && !s.muted && s.volume > 0.0;
                s.audible
            };
            self.loud.set(on);
        }
        self.quit();
    }

    fn quit(&mut self) {
        self.state().epoch += 1;
        if let Some(o) = &mut self.output {
            o.set_rate(0.0, 0);
            o.flush();
        }
        self.decoder = None;
    }

    fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.shared.state)
    }

    /// Changes the state and tells the page.
    fn change(&self, f: impl FnOnce(&mut State)) {
        let mut s = self.state();
        f(&mut s);
        s.version += 1;
        drop(s);
        (self.shared.wake)();
    }

    fn fail(&mut self, code: u8, why: String) {
        self.stop_clock();
        self.change(|s| {
            if s.error.is_none() {
                s.error = Some(Failure { code, why });
            }
            (s.need, s.waiting) = (None, false);
        });
    }

    fn command(&mut self, c: Command) {
        match c {
            Command::Nudge | Command::Quit => {}
            Command::Play(true) => {
                // (Played again from its end: from its start.)
                if self.state().ended {
                    self.seek(0);
                }
            }
            Command::Play(false) => self.stop_clock(),
            Command::Seek(to) => self.seek(to),
            Command::Rate(rate) => {
                let (running, now) = {
                    let s = self.state();
                    (s.running, s.now())
                };
                if running {
                    self.start_clock(rate, now);
                }
            }
            Command::Volume => {
                let (volume, muted) = {
                    let s = self.state();
                    (s.volume, s.muted)
                };
                match &mut self.output {
                    Some(o) => o.set_volume(volume, muted),
                    // Heard from now on: the clock becomes the sound's.
                    None if self.sound.is_some() && !muted && volume > 0.0 => {
                        self.stop_clock();
                        self.rewind_sound();
                    }
                    None => {}
                }
            }
            Command::Data { at, total, bytes } => {
                if let Feed::File { bytes: Bytes::Web(web), .. } = &mut self.feed {
                    web.length = web.length.or(total);
                    if bytes.is_empty() {
                        // (Nothing from there on: the file ends.)
                        web.length = Some(web.length.map_or(at, |l| l.min(at)));
                    }
                    let end = at + bytes.len() as u64;
                    web.put(at, bytes);
                    let i = self.loaded.partition_point(|r| r.0 < at);
                    self.loaded.insert(i, (at, end));
                    let mut joined: Vec<(u64, u64)> = Vec::new();
                    for r in self.loaded.drain(..) {
                        match joined.last_mut() {
                            Some(last) if r.0 <= last.1 => last.1 = last.1.max(r.1),
                            _ => joined.push(r),
                        }
                    }
                    self.loaded = joined;
                }
                self.buffered();
                self.state().need = None;
            }
            Command::Lost(why) => {
                let known = self.state().movie.is_some();
                self.fail(if known { NETWORK } else { UNSUPPORTED }, why);
            }
            Command::Add(id, kind) => self.with_sources(|s| s.push((id, Source::new(kind)))),
            Command::Drop(id) => {
                self.with_sources(|s| s.retain(|s| s.0 != id));
                if self.video.is_some_and(|w| w.source == id) {
                    self.video = None;
                }
                if self.sound.is_some_and(|w| w.source == id) {
                    self.sound = None;
                }
                self.answer(id, Ok(Appended::default()));
            }
            Command::Change(id, kind) => self.with_source(id, |s| s.change(kind)),
            Command::Abort(id) => self.with_source(id, Source::reset),
            Command::Append(id, bytes, mut placing) => {
                let now = self.state().now();
                let mut result = Err("no such source buffer".to_owned());
                self.with_source(id, |s| result = s.append(&bytes, &mut placing, now));
                self.answer(id, result);
            }
            Command::Remove(id, from, to) => {
                self.with_source(id, |s| s.remove(from, to));
                self.answer(id, Ok(Appended::default()));
            }
            Command::Ended(yes) => {
                if let Feed::Source { ended, .. } = &mut self.feed {
                    *ended = yes;
                }
                if !yes {
                    for p in &mut self.pulled {
                        p.done = false;
                    }
                }
            }
            Command::Duration => {}
        }
    }

    fn with_sources(&mut self, f: impl FnOnce(&mut Vec<(u32, Source)>)) {
        if let Feed::Source { sources, .. } = &self.feed {
            f(&mut lock(sources));
        }
    }

    fn with_source(&mut self, id: u32, f: impl FnOnce(&mut Source)) {
        self.with_sources(|all| {
            if let Some(s) = all.iter_mut().find(|s| s.0 == id) {
                f(&mut s.1);
            }
        });
    }

    fn answer(&mut self, source: u32, result: Result<Appended, String>) {
        // (`buffered` is right when the page hears of it.)
        self.buffered();
        self.change(|s| s.answers.push(Answer { source, result }));
    }

    // ---- The clock ----

    fn heard(&self) -> bool {
        let s = self.state();
        self.sound.is_some() && (self.output.is_some() || !s.muted && s.volume > 0.0)
    }

    fn start_clock(&mut self, rate: f64, at: Ticks) {
        let clock: Arc<dyn Clock> = match &mut self.output {
            Some(o) => {
                o.set_rate(rate, at);
                o.clock()
            }
            None => {
                self.steady.set(rate, at);
                self.steady.clone()
            }
        };
        let mut s = self.state();
        // (Paused, or sought, meanwhile: its command follows.)
        if s.paused || s.seeking {
            drop(s);
            self.stop_clock();
            return;
        }
        (s.clock, s.position, s.running) = (Some(clock), at, true);
    }

    fn stop_clock(&mut self) {
        let mut s = self.state();
        if s.running {
            s.position = s.now();
            s.running = false;
        }
        let at = s.position;
        drop(s);
        if let Some(o) = &mut self.output {
            o.set_rate(0.0, at);
        }
        self.steady.set(0.0, at);
    }

    // ---- Reading ----

    /// Reads what the file holds, or has the sources' first segments. True once it is known.
    fn open(&mut self) -> bool {
        if self.state().movie.is_some() {
            return true;
        }
        let platform = self.platform.clone();
        let decodes = move |c| platform.decodes(c);
        let movie = match &mut self.feed {
            Feed::File { bytes, demux, queues, passed, .. } => match file::open(bytes) {
                Ok(d) => {
                    let movie = d.movie().clone();
                    *queues = movie.tracks.iter().map(|_| VecDeque::new()).collect();
                    *passed = vec![Ticks::MIN; movie.tracks.len()];
                    let (v, a) = buffer::chosen(&movie, &decodes);
                    let which = |t: Option<usize>| t.map(|lane| Which { source: 0, lane });
                    (self.video, self.sound) = (which(v).filter(|_| self.pictures), which(a));
                    *demux = Some(d);
                    movie
                }
                Err(Stop::Need(at)) => {
                    self.ask(at, true);
                    return false;
                }
                Err(Stop::Bad(why)) => {
                    self.fail(UNSUPPORTED, why);
                    return false;
                }
            },
            Feed::Source { sources, .. } => {
                let all = lock(sources);
                if all.is_empty() || all.iter().any(|s| s.1.movie.is_none()) {
                    return false;
                }
                let mut movie = Movie::default();
                for (id, s) in all.iter() {
                    let Some(m) = &s.movie else { continue };
                    let (v, a) = buffer::chosen(m, &decodes);
                    let which = |t: Option<usize>| t.map(|lane| Which { source: *id, lane });
                    self.video = self.video.or(which(v)).filter(|_| self.pictures);
                    self.sound = self.sound.or(which(a));
                    movie.tracks.extend(m.tracks.iter().cloned());
                }
                movie
            }
        };
        if self.video.is_none() && self.sound.is_none() {
            self.fail(UNSUPPORTED, "no track this host decodes".into());
            return false;
        }
        let file = matches!(self.feed, Feed::File { .. });
        let size = self.video.and_then(|_| movie.tracks.iter().find_map(Track::shown));
        let sound = self.sound.is_some();
        self.settled = self.video.is_none();
        self.buffered();
        self.change(|s| {
            if file {
                s.duration = movie.duration;
            }
            (s.size, s.sound) = (size, sound);
            s.movie = Some(movie);
            s.ready = s.ready.max(1);
        });
        // A place asked for before it was known.
        let at = self.state().position;
        if at > 0 {
            self.seek(at);
        }
        true
    }

    fn ask(&mut self, at: u64, blocked: bool) {
        let mut s = self.state();
        if s.need.is_some_and(|n| n.0 == at && n.1 >= blocked) {
            return;
        }
        s.need = Some((at, blocked));
        s.version += 1;
        drop(s);
        (self.shared.wake)();
    }

    /// Reads a file on until track `lane` is known until `until`. False: bytes lack.
    fn reach(&mut self, lane: usize, until: Ticks) -> bool {
        let tracks = [self.video, self.sound].map(|w| w.map(|w| w.lane));
        let mut stop = None;
        if let Feed::File { bytes, demux: Some(demux), queues, ended, passed } = &mut self.feed {
            while !*ended && passed[lane] < until {
                match demux.next(lane, bytes) {
                    Ok(Some(s)) => {
                        let t = s.track;
                        passed[t] = passed[t].max(s.dts + s.duration);
                        if tracks.contains(&Some(t)) {
                            queues[t].push_back(s);
                        }
                    }
                    Ok(None) => {
                        passed[lane] = Ticks::MAX;
                        // (A film whose tracks are read apart ends for each on its own.)
                        *ended = passed.iter().enumerate().all(|(i, p)| *p == Ticks::MAX || !tracks.contains(&Some(i)));
                    }
                    Err(why) => {
                        stop = Some(why);
                        break;
                    }
                }
            }
        }
        match stop {
            None => true,
            Some(Stop::Need(at)) => {
                self.ask(at, true);
                false
            }
            Some(Stop::Bad(why)) => {
                // What was read plays; then it ends there (a file cut short), but one that gave nothing fails.
                let read = if let Feed::File { ended, passed, .. } = &mut self.feed {
                    *ended = true;
                    passed.iter().any(|p| *p != Ticks::MIN)
                } else {
                    true
                };
                if !read {
                    self.fail(DECODE, why);
                }
                true
            }
        }
    }

    /// The next sample of a kind.
    fn pull(&mut self, kind: usize) -> Pull {
        let Some(which) = [self.video, self.sound][kind] else { return Pull::End };
        if let Feed::File { queues, .. } = &self.feed
            && queues[which.lane].is_empty()
        {
            let until = if let Feed::File { passed, .. } = &self.feed { passed[which.lane].saturating_add(1) } else { 0 };
            if !self.reach(which.lane, until) {
                return Pull::Wait;
            }
        }
        match &mut self.feed {
            Feed::File { queues, demux, .. } => match queues[which.lane].pop_front() {
                Some(s) => {
                    let Some(track) = demux.as_ref().and_then(|d| d.movie().tracks.get(which.lane)) else { return Pull::End };
                    // (Shared by all its samples.)
                    let track = match &self.track {
                        Some(t) if kind == VIDEO && t.id == track.id => t.clone(),
                        _ => Arc::new(track.clone()),
                    };
                    Pull::Sample(track, s)
                }
                None => Pull::End,
            },
            Feed::Source { sources, ended } => {
                let (from, first) = {
                    let s = lock(&self.shared.state);
                    (s.position, s.from)
                };
                let all = lock(sources);
                let Some((_, source)) = all.iter().find(|s| s.0 == which.source) else { return Pull::End };
                let Some(lane) = source.lanes.get(which.lane) else { return Pull::End };
                let next = match self.at[kind] {
                    Some(c) => lane.after(c),
                    None if kind == SOUND => lane.first((from - WARM).max(0)).or_else(|| lane.first(from)),
                    None => lane.first(first),
                };
                match next {
                    Some((c, s)) => {
                        self.at[kind] = Some(c);
                        match source.setups[which.lane].get(s.track) {
                            Some(track) => Pull::Sample(track.clone(), s),
                            None => Pull::End,
                        }
                    }
                    None if *ended && (self.at[kind].is_some() || from >= lane.end()) => Pull::End,
                    None => Pull::Wait,
                }
            }
        }
    }

    /// Until when what is there goes on from `now`, for the kinds played.
    fn available(&mut self, now: Ticks) -> Ticks {
        let mut least = Ticks::MAX;
        for which in [self.video, self.sound].into_iter().flatten() {
            let end = match &self.feed {
                Feed::File { passed, ended, .. } => if *ended { Ticks::MAX } else { passed[which.lane] },
                Feed::Source { sources, ended } => {
                    let all = lock(sources);
                    let Some((_, source)) = all.iter().find(|s| s.0 == which.source) else { continue };
                    let Some(lane) = source.lanes.get(which.lane) else { continue };
                    let ranges = lane.ranges();
                    match buffer::range_at(&ranges, now, lane.gap()) {
                        Some(r) if *ended && ranges.last() == Some(&r) => Ticks::MAX,
                        Some(r) => r.1,
                        None if *ended && ranges.last().is_none_or(|r| r.1 <= now) => Ticks::MAX,
                        // (Nothing here: the time does not go on, nor back.)
                        None => now,
                    }
                }
            };
            least = least.min(end.max(now));
        }
        least
    }

    /// Where everything ends, once nothing more comes.
    fn end(&self) -> Option<Ticks> {
        match &self.feed {
            Feed::File { ended, .. } => {
                let all = [(self.video, VIDEO), (self.sound, SOUND)];
                // (A kind not decoded, muted or unseen, says nothing of its end: the file's own duration does.)
                let known = self.state().duration;
                let far = all.iter().filter(|(w, _)| w.is_some()).map(|&(_, k)| self.pulled[k].end).max().unwrap_or(0);
                let done = all.iter().filter(|(w, _)| w.is_some()).all(|&(_, k)| self.pulled[k].done);
                (*ended).then_some(if done { far } else { known.map_or(far, |d| d.max(far)) })
            }
            Feed::Source { sources, ended } => (*ended).then(|| lock(sources).iter().flat_map(|s| s.1.lanes.iter().map(buffer::Lane::end)).max().unwrap_or(0)),
        }
    }

    fn buffered(&mut self) {
        let ranges = match &self.feed {
            Feed::File { bytes: Bytes::Disk { .. }, .. } => self.state().duration.map(|d| vec![(0, d)]).unwrap_or_default(),
            // (As Chromium says of a file: the bytes it has, as if each second took as many.)
            Feed::File { bytes: Bytes::Web(w), .. } => match (w.length, self.state().duration) {
                (Some(l), Some(d)) if l > 0 => self.loaded.iter().map(|r| ((r.0 as f64 / l as f64 * d as f64) as Ticks, ((r.1 as f64 / l as f64).min(1.0) * d as f64) as Ticks)).collect(),
                _ => Vec::new(),
            },
            Feed::Source { sources, ended } => buffer::together(lock(sources).iter().filter(|s| s.1.movie.is_some()).map(|s| s.1.ranges(*ended)), *ended),
        };
        self.state().buffered = ranges;
    }

    // ---- Seeking ----

    fn seek(&mut self, to: Ticks) {
        self.stop_clock();
        let known = {
            let mut s = self.state();
            s.epoch += 1;
            (s.position, s.from, s.seeking, s.ended, s.waiting) = (to, to, true, false, false);
            s.lost = 0;
            s.ready = s.ready.min(1);
            s.frames.clear();
            s.flying = 0;
            s.movie.is_some()
        };
        if !known {
            return;
        }
        // (What it still had comes back now, and is dropped as of before.)
        if let Some((_, landing, decoder)) = &mut self.decoder {
            decoder.end();
            landing.epoch.store(lock(&self.shared.state).epoch, Relaxed);
        }
        self.decoded = Ticks::MIN;
        self.may_be = false;
        self.turned = None;
        self.settled = self.video.is_none();
        self.at = [None; 2];
        self.pulled = [Pulled::default(); 2];
        if let Some(o) = &mut self.output {
            o.flush();
        }
        self.seek_file(to);
    }

    /// Moves a file's reading. A seek whose bytes lack is taken again with them.
    fn seek_file(&mut self, to: Ticks) -> bool {
        let mut stop = None;
        if let Feed::File { bytes, demux: Some(demux), queues, ended, passed } = &mut self.feed {
            for q in queues.iter_mut() {
                q.clear();
            }
            self.given.clear();
            passed.fill(Ticks::MIN);
            *ended = false;
            if let Err(why) = demux.seek(to, bytes) {
                stop = Some(why);
            }
        }
        self.sought = stop.is_none();
        match stop {
            Some(Stop::Need(at)) => self.ask(at, true),
            Some(Stop::Bad(why)) => self.fail(DECODE, why),
            None => {}
        }
        self.sought
    }

    /// The sound again from now on, for another output (it was not read while muted; `trim` kept what a file had of it).
    fn rewind_sound(&mut self) {
        self.at[SOUND] = None;
        self.pulled[SOUND] = Pulled::default();
        if let (Some(which), Feed::File { queues, .. }) = (self.sound, &mut self.feed) {
            for sample in self.given.drain(..).rev() {
                queues[which.lane].push_front(sample);
            }
        }
    }

    // ---- Playing ----

    /// Drops what a file gave and nobody will ask for: the sound of a muted film, the pictures of one not seen.
    fn trim(&mut self, now: Ticks, heard: bool, seen: bool) {
        let (video, sound) = (self.video, self.sound);
        let Feed::File { queues, .. } = &mut self.feed else { return };
        if let Some(w) = sound.filter(|_| !heard) {
            while queues[w.lane].front().is_some_and(|s| s.pts + s.duration < now - WARM) {
                queues[w.lane].pop_front();
            }
        }
        if let Some(w) = video.filter(|_| !seen) {
            Self::skip(&mut queues[w.lane], now);
        }
    }

    /// Drops the pictures before the last that stands alone at or before `now`: how many.
    fn skip(queue: &mut VecDeque<Sample>, now: Ticks) -> usize {
        let n = queue.iter().rposition(|s| s.sync && s.pts <= now).unwrap_or(0);
        queue.drain(..n);
        n
    }

    /// The next picture to decode: when the time ran past (nobody looked, or the decoder is too slow), from the last
    /// one before it that stands alone.
    fn pull_picture(&mut self, now: Ticks) -> Pull {
        if self.decoded != Ticks::MIN && self.settled && self.pulled[VIDEO].end < now - SECOND / 10 {
            match (&mut self.feed, self.video) {
                (Feed::File { queues, .. }, Some(w)) => {
                    let n = Self::skip(&mut queues[w.lane], now);
                    self.state().dropped += n as u64;
                }
                (Feed::Source { sources, .. }, Some(w)) => {
                    let all = lock(sources);
                    if let Some((_, source)) = all.iter().find(|s| s.0 == w.source)
                        && let Some(lane) = source.lanes.get(w.lane)
                        && let Some(at) = self.at[VIDEO]
                        && let Some((c, s)) = lane.later(at, now)
                        && let Some(track) = source.setups[w.lane].get(s.track)
                    {
                        self.at[VIDEO] = Some(c);
                        return Pull::Sample(track.clone(), s);
                    }
                }
                _ => {}
            }
        }
        self.pull(VIDEO)
    }

    /// Gives a picture to its track's decoder, made for it when it changed.
    fn decode(&mut self, track: Arc<Track>, sample: &Sample, now: Ticks) -> Result<(), String> {
        // (A WebM's VP9 says its shape in its key frames alone.)
        let track = if track.codec == Codec::Vp9 && sample.sync {
            match super::codecs::vp9_key_frame(&sample.bytes) {
                Some((setup, width, height)) => {
                    let same = |t: &Arc<Track>| t.id == track.id && matches!(t.shape, Shape::Video { width: w, height: h, .. } if (w, h) == (width, height)) && *t.setup == *setup;
                    match self.track.clone().filter(same) {
                        Some(t) => t,
                        None => {
                            let shown = match track.shape {
                                // (Shown at its own size, when it is not the one its file says.)
                                Shape::Video { width: w, height: h, shown } if (w, h) == (width, height) => shown,
                                _ => (width, height),
                            };
                            Arc::new(Track { id: track.id, codec: Codec::Vp9, setup: setup.into(), shape: Shape::Video { width, height, shown } })
                        }
                    }
                }
                None => track,
            }
        } else if track.codec == Codec::Vp9 {
            self.track.clone().filter(|t| t.id == track.id).unwrap_or(track)
        } else {
            track
        };
        let veiled = track.codec == Codec::Vp9 && sample.alpha.is_some();
        let other = self.decoder.as_ref().is_none_or(|(t, l, _)| !Arc::ptr_eq(t, &track) && **t != *track || sample.sync && l.veiled != veiled);
        if other {
            if let Some((_, _, d)) = &mut self.decoder {
                d.end();
            }
            // (None left while the next is made: two of 1080p's surfaces are not held at once.)
            self.decoder = None;
            let landing = Arc::new(Landing {
                shared: self.shared.clone(),
                send: self.send.clone(),
                epoch: AtomicU64::new(self.state().epoch),
                shown: track.shown().unwrap_or((0, 0)),
                veiled,
            });
            let decoder: Box<dyn Decoder> = if veiled {
                Box::new(super::alpha::Twice::new(self.platform.clone(), &track, landing.clone())?)
            } else {
                self.platform.decoder(&track, landing.clone())?
            };
            self.decoder = Some((track.clone(), landing, decoder));
        }
        self.track = Some(track);
        let mut s = self.state();
        let show = sample.pts + sample.duration.max(1) > if self.settled { now } else { s.from };
        s.flying += usize::from(show);
        s.dropped += u64::from(!show && s.running);
        drop(s);
        self.may_be |= show && sample.pts <= now;
        let Some((_, _, decoder)) = &mut self.decoder else { return Ok(()) };
        let done = decoder.decode(sample, show);
        if done.is_err() && show {
            let mut s = self.state();
            s.flying = s.flying.saturating_sub(1);
        }
        done
    }

    /// How many pictures are kept decoded: six, or fewer very large ones.
    fn room(&self) -> usize {
        let (w, h) = self.track.as_ref().and_then(|t| t.shown()).unwrap_or((1920, 1080));
        ((40 << 20) / (w as usize * h as usize * 3 / 2).max(1)).clamp(3, 6)
    }

    /// Decodes until the picture of `now` is there, then a few ahead. False: samples lack.
    fn fill_pictures(&mut self, now: Ticks) -> bool {
        let mut failed = 0;
        loop {
            // (A new time sought waits, as in Chromium: else none would be shown while it is dragged along a film.)
            if self.shared.gone.load(Relaxed) {
                return true;
            }
            let (kept, running, lost) = {
                let s = self.state();
                (s.frames.len() + s.flying, s.running, s.lost)
            };
            let done = self.pulled[VIDEO].done;
            // (Of thirty in a row, or of all there are, none decoded.)
            if lost > 30 || lost > 0 && done && kept == 0 && self.state().current.is_none() {
                self.fail(DECODE, "its pictures are not decoded".into());
                return true;
            }
            if !self.settled && done && kept == 0 && self.last_picture() {
                continue;
            }
            if !self.settled {
                if (self.decoded > now || done) && self.settle(now, done || kept >= 5) {
                    continue;
                }
            } else if done || kept >= self.room() && !(running && self.decoded <= now && kept < 24) {
                return true;
            }
            match self.pull_picture(now) {
                Pull::Sample(track, sample) => {
                    self.decoded = sample.dts;
                    let p = &mut self.pulled[VIDEO];
                    p.end = p.end.max(sample.pts + sample.duration);
                    if let Err(why) = self.decode(track, &sample, now) {
                        // (One bad picture is passed over; a run of them is a file this host does not decode.)
                        failed += 1;
                        if failed > 30 || self.decoder.is_none() {
                            self.fail(DECODE, why);
                            return true;
                        }
                    }
                }
                Pull::End => {
                    self.pulled[VIDEO].done = true;
                    // (A decoder that keeps some, to give them in the order they are shown in, has no reason to now: a film's
                    // last pictures were never shown.)
                    if let Some((_, _, d)) = &mut self.decoder {
                        d.end();
                    }
                }
                Pull::Wait => return false,
            }
        }
    }

    /// A time asked for after the last picture's (a film's very end): that picture is the one to show, decoded from the last
    /// that stands alone. False: it was tried, or there is none.
    fn last_picture(&mut self) -> bool {
        let read = self.pulled[VIDEO].end;
        let end = match &self.feed {
            Feed::File { .. } => read,
            Feed::Source { sources, .. } => self.video.map_or(0, |w| lock(sources).iter().find(|s| s.0 == w.source).and_then(|s| s.1.lanes.get(w.lane)).map_or(0, buffer::Lane::end)),
        };
        let mut s = self.state();
        if end <= 0 || s.from < end {
            return false;
        }
        s.from = end - 1;
        drop(s);
        self.decoded = Ticks::MIN;
        self.at[VIDEO] = None;
        self.pulled[VIDEO] = Pulled::default();
        matches!(self.feed, Feed::Source { .. }) || self.seek_file(end - 1)
    }

    /// The picture of `now` is chosen among those decoded. False: none is it yet (`last`: it is the nearest, then).
    fn settle(&mut self, now: Ticks, last: bool) -> bool {
        // (Emptied only when that picture may be in it: some decoders then start their group again, which a file whose
        // pictures are timed long before their order would have done at each of them.)
        let there = self.state().frames.iter().any(|f| f.pts <= now && now < f.end);
        if !there && (last || self.may_be) {
            if let Some((_, _, d)) = &mut self.decoder {
                d.flush();
            }
            self.may_be = false;
        }
        let mut s = self.state();
        let n = s.frames.partition_point(|f| f.pts <= now);
        if n == 0 && !last {
            return false;
        }
        for _ in 0..n.max(1) {
            if let Some(f) = s.frames.pop_front() {
                s.size = Some(f.shown);
                s.current = Some(f);
            }
        }
        s.serial += 1;
        s.presented += 1;
        drop(s);
        self.settled = true;
        true
    }

    /// Gives its renderer the sound to come. False: samples lack.
    fn fill_sound(&mut self, now: Ticks, rate: f64) -> bool {
        if self.output.is_none() {
            match self.platform.output() {
                Ok(mut o) => {
                    let s = self.state();
                    o.set_volume(s.volume, s.muted);
                    drop(s);
                    o.set_rate(0.0, now);
                    self.output = Some(o);
                }
                Err(_) => {
                    // (No sound to be had: the pictures go on by the computer's clock.)
                    if self.video.is_some() {
                        self.sound = None;
                    } else {
                        self.fail(DECODE, "no sound output".into());
                    }
                    return true;
                }
            }
        }
        let kept = matches!(self.feed, Feed::File { .. });
        while self.given.front().is_some_and(|s| s.pts + s.duration <= now - WARM) {
            self.given.pop_front();
        }
        let ahead = (SOUND_AHEAD as f64 * rate.clamp(1.0, 4.0)) as Ticks;
        while !self.pulled[SOUND].done && self.pulled[SOUND].end < now + ahead && self.output.as_ref().is_some_and(|o| o.wants()) {
            match self.pull(SOUND) {
                Pull::Sample(track, sample) => {
                    let end = sample.pts + sample.duration;
                    self.pulled[SOUND].end = self.pulled[SOUND].end.max(end);
                    if end > now - WARM
                        && let Some(o) = &mut self.output
                        && let Err(why) = o.enqueue(&track, &sample)
                    {
                        if self.video.is_none() {
                            self.fail(DECODE, why);
                        } else {
                            (self.sound, self.output) = (None, None);
                            self.stop_clock();
                        }
                        return true;
                    }
                    if kept && end > now - WARM {
                        self.given.push_back(sample);
                    }
                }
                Pull::End => self.pulled[SOUND].done = true,
                Pull::Wait => return false,
            }
        }
        true
    }

    /// Does what is to be done now; says when to look again (None: at the next command).
    fn step(&mut self) -> Option<Duration> {
        if self.state().error.is_some() || !self.open() || self.state().error.is_some() {
            return None;
        }
        let (now, rate, unseen) = {
            let s = self.state();
            (s.now(), s.rate, s.running && s.asked.elapsed() > UNSEEN)
        };
        if !self.sought && !self.seek_file(now) {
            return None;
        }
        let heard = self.heard();
        if self.output.as_ref().and_then(|o| o.failed()).is_some() {
            // (The renderer gave up: another is made, and the clock goes on from there.)
            self.stop_clock();
            self.output = None;
            self.rewind_sound();
        }
        if matches!(self.feed, Feed::File { .. }) {
            for w in [self.video, self.sound].into_iter().flatten() {
                self.reach(w.lane, now + READ_AHEAD);
            }
            self.trim(now, heard, !unseen);
        }
        if heard {
            self.fill_sound(now, rate);
        }
        if self.video.is_some() && !unseen {
            self.fill_pictures(now);
        }
        if self.state().error.is_some() {
            return None;
        }
        // How far it can play.
        let available = self.available(now);
        let end = self.end();
        let sound = !heard || self.sound.is_none() || self.pulled[SOUND].done || self.pulled[SOUND].end >= now + SOUND_START.min(available.saturating_sub(now));
        let ready = if !self.settled || available <= now && available != Ticks::MAX {
            if self.settled { 2 } else { 1 }
        } else if available >= now.saturating_add(READ_AHEAD - SECOND / 4) {
            4
        } else if available - now > SECOND / 5 {
            3
        } else {
            2
        };
        let mut s = self.state();
        s.limit = end.unwrap_or(available).min(FOREVER);
        let now = s.now();
        let mut told = s.ready != ready;
        s.ready = ready;
        if s.seeking && self.settled && (available > now || end.is_some_and(|e| now >= e)) {
            (s.seeking, told) = (false, true);
            s.seeks += 1;
        }
        let over = end.is_some_and(|e| now + SECOND / 1000 >= e);
        let (paused, seeking, running, waiting, looping, was) = (s.paused, s.seeking, s.running, s.waiting, s.looping, s.ended);
        if told {
            s.version += 1;
        }
        drop(s);
        if told {
            (self.shared.wake)();
        }
        if paused || seeking {
            self.prefetch(now, false);
            return None;
        }
        if over {
            if !was {
                self.stop_clock();
                if looping {
                    self.seek(0);
                    self.turned = Some(Instant::now());
                    return Some(Duration::ZERO);
                }
                self.change(|s| {
                    (s.ended, s.waiting, s.position) = (true, false, end.unwrap_or(now));
                    s.duration = end;
                });
            }
            return None;
        }
        self.prefetch(now, true);
        if running {
            if available <= now + SECOND / 100 {
                self.stop_clock();
                self.change(|s| (s.waiting, s.ready) = (true, 2));
                return None;
            }
        } else {
            let enough = ready >= if waiting { 4 } else { 3 } || available >= now.saturating_add(RESUME);
            if !(enough && sound) {
                if !waiting {
                    self.change(|s| s.waiting = true);
                }
                // (A renderer that takes no more yet.)
                return (!sound && enough).then_some(Duration::from_millis(10));
            }
            // (A turn starts when the one before ended, not once its first pictures are decoded: a loop keeps its pace. One
            // that is heard starts at its first sound.)
            let late = self.turned.take().filter(|_| !heard).map_or(0, |t| super::from_seconds(t.elapsed().as_secs_f64().min(0.25) * rate));
            self.start_clock(rate, now + late);
            if waiting {
                self.change(|s| s.waiting = false);
            } else {
                (self.shared.wake)();
            }
        }
        if rate <= 0.0 {
            return None;
        }
        let left = seconds(end.unwrap_or(available).min(FOREVER) - now) / rate;
        Some(Duration::from_secs_f64(left.clamp(0.002, 0.2)))
    }

    /// Asks early for the bytes that follow those read.
    fn prefetch(&mut self, _now: Ticks, playing: bool) {
        let (looping, duration) = {
            let s = self.state();
            (s.looping, s.duration)
        };
        let Feed::File { bytes: Bytes::Web(web), .. } = &mut self.feed else { return };
        web.stays = looping && web.length.is_some_and(|l| l <= super::file::MOST_LOOPED);
        // Some twenty seconds of it.
        let pace = match (web.length, duration) {
            (Some(l), Some(d)) if d > 0 => l as f64 / seconds(d),
            _ => 256e3,
        };
        let ahead = if playing { (pace * 20.0).clamp(1e6, 12e6) as u64 } else { 512 << 10 };
        if let Some(at) = web.wanted(ahead) {
            self.ask(at, false);
        }
    }
}
