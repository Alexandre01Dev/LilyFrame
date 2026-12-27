//! The media core against small files made with ffmpeg (`fixtures/`, a test pattern and a 440 Hz tone of 3 s), and
//! against files cut and damaged. Players run with a platform that decodes nothing: its pictures are their times.

use super::buffer::{Placing, Source, range_at};
use super::codecs::{self, Segments, Support};
use super::file::{self, Bytes};
use super::player::*;
use super::*;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const FILM: &[u8] = include_bytes!("fixtures/film.mp4");
const FILM_FRAGMENTS: &[u8] = include_bytes!("fixtures/film.frag.mp4");
const PICTURES: &[u8] = include_bytes!("fixtures/pictures.frag.mp4");
const SOUND: &[u8] = include_bytes!("fixtures/sound.frag.mp4");
const WEBM: &[u8] = include_bytes!("fixtures/film.webm");

fn fixture(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/media/fixtures").join(name)
}

fn samples(name: &str, from: Option<f64>) -> (Movie, Vec<Vec<Sample>>) {
    let mut bytes = Bytes::open(&fixture(name)).unwrap();
    let mut d = file::open(&mut bytes).unwrap_or_else(|e| panic!("{name}: {e:?}"));
    let movie = d.movie().clone();
    if let Some(s) = from {
        d.seek(from_seconds(s), &mut bytes).unwrap();
    }
    let mut out: Vec<Vec<Sample>> = movie.tracks.iter().map(|_| Vec::new()).collect();
    for t in 0..movie.tracks.len() {
        while let Some(s) = d.next(t, &mut bytes).unwrap() {
            out[s.track].push(s);
        }
    }
    (movie, out)
}

/// Each container: its codecs, how many samples, when they end (what ffprobe says of the same files).
#[test]
fn files_are_read() {
    let cases: [(&str, &[(Codec, usize)], f64); 10] = [
        ("film.mp4", &[(Codec::H264, 72), (Codec::Aac, 142)], 3.0),
        ("film.frag.mp4", &[(Codec::H264, 72), (Codec::Aac, 142)], 3.083),
        ("film.webm", &[(Codec::Vp9, 72), (Codec::Opus, 151)], 3.0),
        ("sound.frag.mp4", &[(Codec::Aac, 142)], 3.029),
        ("tone.mp3", &[(Codec::Mp3, 126)], 3.024),
        ("tone.aac", &[(Codec::Aac, 142)], 3.029),
        ("tone.flac", &[(Codec::Flac, 47)], 1.0),
        ("tone.wav", &[(Codec::Pcm, 50)], 1.0),
        ("tone.opus", &[(Codec::Opus, 151)], 3.013),
        ("tone.ogg", &[(Codec::Vorbis, 142)], 3.0),
    ];
    for (name, tracks, end) in cases {
        let (movie, got) = samples(name, None);
        assert_eq!(movie.tracks.iter().map(|t| t.codec).collect::<Vec<_>>(), tracks.iter().map(|t| t.0).collect::<Vec<_>>(), "{name}");
        assert_eq!(got.iter().map(Vec::len).collect::<Vec<_>>(), tracks.iter().map(|t| t.1).collect::<Vec<_>>(), "{name}");
        let last = got[0].iter().map(|s| s.pts + s.duration).max().unwrap();
        assert!((seconds(last) - end).abs() < 0.03, "{name} ends at {}", seconds(last));
        // (Packets of sound follow each other without a hole.)
        for t in got.iter().filter(|t| t[0].sync && t[1].sync) {
            for w in t.windows(2) {
                assert!((seconds(w[0].pts + w[0].duration - w[1].pts)).abs() < 0.0015, "{name}: {} then {}", seconds(w[0].pts), seconds(w[1].pts));
            }
        }
    }
}

/// A seek gives a picture that stands alone, at or before its time, and near it.
#[test]
fn files_are_sought() {
    for name in ["film.mp4", "film.frag.mp4", "film.webm", "veil.webm", "veil.mp4", "tone.mp3", "tone.aac", "tone.flac", "tone.wav", "tone.opus", "tone.ogg"] {
        for to in [0.0, 0.5, 0.99] {
            let (movie, got) = samples(name, Some(to));
            let first = got[0].first().unwrap_or_else(|| panic!("{name} at {to}: nothing"));
            assert!(first.sync, "{name}");
            let late = seconds(first.pts) - to;
            // (A frame of 1/24 s after 0: the delay of B pictures in a file in fragments.)
            assert!(late <= 0.1 && late > if movie.tracks[0].codec.is_video() { -1.1 } else { -1.0 }, "{name} at {to}: {late}");
        }
    }
    let (_, got) = samples("film.mp4", Some(2.5));
    assert_eq!(got[0].len(), 24);
    let (_, got) = samples("film.frag.mp4", Some(2.5));
    assert_eq!(got[0].len(), 24);
    let (_, got) = samples("tone.ogg", Some(2.5));
    assert!(got[0].len() < 142);
}

/// The same samples however the bytes are cut.
#[test]
fn streams_are_read_in_any_pieces() {
    for (kind, file) in [(Segments::Mp4, FILM_FRAGMENTS), (Segments::WebM, WEBM)] {
        let mut all = Vec::new();
        for step in [1, 17, 1000, file.len()] {
            let mut stream = buffer::stream(kind);
            let mut found = Vec::new();
            for piece in file.chunks(step) {
                stream.push(piece, &mut found).unwrap();
            }
            let list: Vec<_> = found.iter().filter_map(|f| if let Found::Sample(s) = f { Some((s.track, s.dts, s.pts, s.duration, s.sync, s.bytes.clone())) } else { None }).collect();
            all.push(list);
        }
        assert!(all[0].len() > 200);
        assert!(all.windows(2).all(|w| w[0] == w[1]));
    }
}

/// Files cut anywhere, and with bytes changed: an error or fewer samples, no panic and nothing huge kept.
#[test]
fn damaged_files_do_no_harm() {
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let mut random = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed as usize
    };
    let names = ["film.mp4", "film.frag.mp4", "film.webm", "veil.webm", "veil.mp4", "tone.mp3", "tone.aac", "tone.flac", "tone.wav", "tone.opus", "tone.ogg"];
    for name in names {
        let whole = std::fs::read(fixture(name)).unwrap();
        for round in 0..400 {
            let mut b = whole.clone();
            if round % 4 == 0 {
                b.truncate(random() % b.len());
            } else {
                // (The heads most: that is where the lengths are.)
                let within = if round % 2 == 0 { b.len() } else { b.len().min(2000) };
                for _ in 0..1 + round % 5 {
                    let at = random() % within;
                    b[at] = [0, 0xFF, 0x7F, 0x80, random() as u8][random() % 5];
                }
            }
            let length = b.len() as u64;
            let mut web = file::Web::default();
            web.length = Some(length);
            web.put(0, b.clone());
            let mut bytes = Bytes::Web(web);
            if let Ok(mut d) = file::open(&mut bytes) {
                for to in [None, Some(SECOND * 2)] {
                    if let Some(to) = to
                        && d.seek(to, &mut bytes).is_err()
                    {
                        break;
                    }
                    let mut n = 0;
                    while let Ok(Some(s)) = d.next(0, &mut bytes) {
                        assert!(s.bytes.len() <= b.len());
                        n += 1;
                        assert!(n < 100_000, "{name}: samples without end");
                    }
                }
            }
            let kind = if name.ends_with("webm") { Segments::WebM } else { Segments::Mp4 };
            let mut stream = buffer::stream(kind);
            let mut found = Vec::new();
            for piece in b.chunks(4096) {
                if stream.push(piece, &mut found).is_err() {
                    break;
                }
            }
        }
    }
}

fn close(a: &[(Ticks, Ticks)], b: &[(f64, f64)]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (seconds(a.0) - b.0).abs() < 0.03 && (seconds(a.1) - b.1).abs() < 0.03)
}

/// Where the first box of a kind is.
fn find(b: &[u8], kind: &[u8; 4], nth: usize) -> usize {
    b.windows(4).enumerate().filter(|(_, w)| w == kind).nth(nth).unwrap().0 - 4
}

/// A film that loops keeps its pieces: its second turn asks for none. One that does not lets go of those it has read.
#[test]
fn a_looping_file_is_asked_for_once() {
    const PIECE: usize = 1000;
    let whole: Vec<u8> = (0..200_000u32).map(|i| i as u8).collect();
    for stays in [false, true] {
        let mut web = file::Web::default();
        (web.stays, web.length) = (stays, Some(whole.len() as u64));
        let mut asked = 0;
        for _turn in 0..2 {
            for at in (0..whole.len()).step_by(100) {
                let mut bytes = Bytes::Web(std::mem::take(&mut web));
                let got = loop {
                    match bytes.read(at as u64, 100) {
                        Ok(got) => break got,
                        Err(file::Stop::Need(from)) => {
                            let (Bytes::Web(web), from) = (&mut bytes, from as usize) else { unreachable!() };
                            web.put(from as u64, whole[from..(from + PIECE).min(whole.len())].to_vec());
                            asked += 1;
                        }
                        Err(e) => panic!("{e:?}"),
                    }
                };
                assert_eq!(got, whole[at..at + 100]);
                let Bytes::Web(back) = bytes else { unreachable!() };
                web = back;
            }
        }
        // (Not looping: the first piece, and those read last, are still there.)
        assert!(if stays { asked == 200 } else { asked > 380 }, "{asked} pieces asked for, stays {stays}");
    }
}

#[test]
fn a_source_buffer_places_and_replaces() {
    let mut s = Source::new(Segments::Mp4);
    let mut placing = Placing::default();
    // In two pieces cut in the middle of a box: the first initialization segment is told once.
    let a = s.append(&PICTURES[..500], &mut placing, 0).unwrap();
    let b = s.append(&PICTURES[500..], &mut placing, 0).unwrap();
    assert!(a.movie.is_some() != b.movie.is_some());
    assert!(close(&s.ranges(false), &[(0.083, 3.083)]), "{:?}", s.ranges(false));
    assert_eq!(s.lanes[0].first(from_seconds(1.5)).unwrap().1.pts, from_seconds(1.0 + 2.0 / 24.0));
    // The same again two seconds later: what it covers goes, decoded pictures that needed it too.
    placing.offset = 2 * SECOND;
    s.append(PICTURES, &mut placing, 0).unwrap();
    assert!(close(&s.ranges(false), &[(0.083, 5.083)]), "{:?}", s.ranges(false));
    let (mut at, first) = s.lanes[0].first(from_seconds(1.5)).unwrap();
    let (mut n, mut last) = (1, first.pts);
    while let Some((c, sample)) = s.lanes[0].after(at) {
        (at, n, last) = (c, n + 1, last.max(sample.pts));
    }
    assert_eq!(n, 24 + 72);
    assert!((seconds(last) - 5.04).abs() < 0.01);
    // A hole: what is before it ends there, a reader does not jump over it.
    s.remove(from_seconds(2.0), from_seconds(3.0));
    assert!(close(&s.ranges(false), &[(0.083, 2.083 - 2.0 / 24.0), (3.083, 5.083)]) || close(&s.ranges(false), &[(0.083, 2.0), (3.083, 5.083)]), "{:?}", s.ranges(false));
    let (mut at, _) = s.lanes[0].first(from_seconds(1.5)).unwrap();
    while let Some((c, _)) = s.lanes[0].after(at) {
        at = c;
    }
    assert!(at.key.2 < from_seconds(2.1));
    assert_eq!(range_at(&s.ranges(false), from_seconds(4.0), 0).map(|r| r.0 > from_seconds(3.0)), Some(true));
}

#[test]
fn a_source_buffer_keeps_its_window_and_its_order() {
    let mut s = Source::new(Segments::Mp4);
    // The window: whole samples alone, and pictures from one that stands alone.
    let mut placing = Placing { window: (from_seconds(0.5), from_seconds(2.0)), ..Default::default() };
    s.append(PICTURES, &mut placing, 0).unwrap();
    assert!(close(&s.ranges(false), &[(1.083, 2.0)]), "{:?}", s.ranges(false));
    // A sequence: each segment after the one before, whatever times it says.
    let mut s = Source::new(Segments::Mp4);
    let mut placing = Placing { sequence: true, ..Default::default() };
    s.append(SOUND, &mut placing, 0).unwrap();
    s.reset();
    let a = s.append(SOUND, &mut placing, 0).unwrap();
    assert!(close(&s.ranges(false), &[(0.0, 6.058)]), "{:?}", s.ranges(false));
    assert!((seconds(a.offset) - 3.029).abs() < 0.01);
    // Frames alone are always one.
    let mut s = Source::new(Segments::Frames(Codec::Mp3));
    let mut placing = Placing { sequence: true, ..Default::default() };
    s.append(include_bytes!("fixtures/tone.mp3"), &mut placing, 0).unwrap();
    assert!(close(&s.ranges(false), &[(0.0, 3.0)]), "{:?}", s.ranges(false));
}

#[test]
fn a_source_buffer_is_bounded() {
    let mut s = Source::new(Segments::Mp4);
    let mut placing = Placing::default();
    s.append(SOUND, &mut placing, 0).unwrap();
    let one = s.bytes();
    let (mut n, mut at) = (1, 3);
    // Appended ahead of a time that does not move: refused, and what is about to play stays.
    while s.room(SOUND.len(), 0) {
        placing.offset = at * SECOND;
        s.append(SOUND, &mut placing, 0).unwrap();
        (n, at) = (n + 1, at + 3);
        assert!(n < 2000);
    }
    assert!(s.bytes() <= buffer::MOST_AUDIO + one && s.bytes() > buffer::MOST_AUDIO - 2 * one);
    assert_eq!(s.ranges(false)[0].0, 0);
    // Played: what is behind makes room.
    assert!(s.room(SOUND.len(), from_seconds(60.0)));
    assert!(s.ranges(false)[0].0 > 0);
    // One before its movie, and one of other tracks.
    assert!(Source::new(Segments::Mp4).append(&PICTURES[find(PICTURES, b"moof", 0)..], &mut Placing::default(), 0).is_err());
    assert!(s.append(PICTURES, &mut placing, 0).is_err());
}

#[test]
fn types_are_told_truly() {
    let decodes = |c: Codec| !matches!(c, Codec::Av1 | Codec::Vp8);
    let can = |t: &str| codecs::can_play(t, &decodes);
    assert_eq!(can("video/mp4"), Support::Maybe);
    assert_eq!(can("video/mp4; codecs=\"avc1.42E01E, mp4a.40.2\""), Support::Probably);
    assert_eq!(can("video/mp4; codecs=\"avc1.6E0032\""), Support::No);
    assert_eq!(can("video/webm; codecs=\"vp9, opus\""), Support::Probably);
    assert_eq!(can("video/webm; codecs=\"vp8, vorbis\""), Support::No);
    assert_eq!(can("video/mp4; codecs=\"av01.0.08M.08\""), Support::No);
    assert_eq!(can("audio/mpeg"), Support::Probably);
    assert_eq!(can("audio/ogg; codecs=opus"), Support::Probably);
    assert_eq!(can("application/octet-stream"), Support::No);
    assert_eq!(can("video/quicktime-of-mine"), Support::No);
    let mse = |t: &str| codecs::segments(t, &decodes);
    assert_eq!(mse("video/mp4; codecs=\"avc1.640028\""), Some(Segments::Mp4));
    assert_eq!(mse("video/mp4"), None);
    assert_eq!(mse("audio/mpeg"), Some(Segments::Frames(Codec::Mp3)));
    assert_eq!(mse("video/webm; codecs=\"vp09.00.51.08.01.01.01.01.00\"; width=3840; height=2160; framerate=60"), Some(Segments::WebM));
    // (YouTube asks for what cannot be, to know who answers without reading.)
    assert_eq!(mse("video/webm; codecs=\"vp9\"; width=99999; height=99999"), None);
    assert_eq!(mse("video/webm; codecs=\"vp9\"; eotf=catavision"), None);
    assert_eq!(mse("video/webm; codecs=\"vp09.02.51.10.01.09.16.09.00\""), None);
    assert_eq!(mse("video/mp4; codecs=\"avc1.640028\"; framerate=9999"), None);
}

/// A picture's alpha: beside it in a WebM, said by its parameters in an HEVC; read so in both ways a file comes.
#[test]
fn an_alpha_is_read_with_its_picture() {
    let (movie, got) = samples("veil.webm", None);
    assert_eq!(got[0].len(), 10);
    assert!(got[0][0].sync && !got[0][1].sync);
    for s in &got[0] {
        assert!(s.alpha.as_ref().is_some_and(|a| !a.is_empty()) && s.weight() > s.bytes.len());
    }
    let (_, w, h) = codecs::vp9_key_frame(got[0][0].alpha.as_ref().unwrap()).unwrap();
    assert_eq!((w, h), (128, 128));
    assert_eq!(codecs::hevc_alpha(&movie.tracks[0].setup), None);
    let (movie, got) = samples("veil.mp4", None);
    assert_eq!((movie.tracks[0].codec, got[0].len()), (Codec::Hevc, 10));
    let setup = &movie.tracks[0].setup;
    assert_eq!(codecs::hevc_alpha(setup), Some(true));
    assert_eq!(codecs::parameter_sets(Codec::Hevc, setup).map(|all| all.len()), Some(3));
    // (Cut anywhere, it is read to where it goes.)
    assert_eq!((0..setup.len()).filter(|&n| codecs::hevc_alpha(&setup[..n]).is_some()).count(), 0);
    let (_, got) = samples("film.webm", None);
    assert!(got[0].iter().all(|s| s.alpha.is_none()));
}

/// The two halves of a picture meet whatever order they come in; one that comes alone is told lost, not waited for.
#[test]
fn an_alpha_joins_its_picture() {
    use super::alpha::Twice;
    type Held = Arc<Mutex<Vec<(Arc<dyn Sink>, Ticks)>>>;
    struct Late(Arc<dyn Sink>, Held);
    impl Decoder for Late {
        fn decode(&mut self, s: &Sample, show: bool) -> Result<(), String> {
            if show {
                self.1.lock().unwrap().push((self.0.clone(), s.pts));
            }
            Ok(())
        }
        fn flush(&mut self) {}
    }
    struct Two(Held);
    impl Platform for Two {
        fn decodes(&self, _: Codec) -> bool {
            true
        }
        fn decoder(&self, _: &Track, sink: Arc<dyn Sink>) -> Result<Box<dyn Decoder>, String> {
            Ok(Box::new(Late(sink, self.0.clone())))
        }
        fn output(&self) -> Result<Box<dyn Output>, String> {
            Err("none".into())
        }
    }
    #[derive(Default)]
    struct Got(Mutex<Vec<(Ticks, Result<bool, String>)>>);
    impl Sink for Got {
        fn picture(&self, pts: Ticks, _: Ticks, p: Result<Arc<dyn Picture>, String>) {
            self.0.lock().unwrap().push((pts, p.map(|p| p.veil().is_some())));
        }
    }
    let (movie, got) = samples("veil.webm", None);
    let (held, seen) = (Held::default(), Arc::new(Got::default()));
    let mut d = Twice::new(Arc::new(Two(held.clone())), &movie.tracks[0], seen.clone()).unwrap();
    for s in &got[0][..3] {
        d.decode(s, true).unwrap();
    }
    d.decode(&got[0][3], false).unwrap();
    let mut order: Vec<_> = held.lock().unwrap().drain(..).collect();
    assert_eq!(order.len(), 6);
    order.reverse();
    let last = order.pop().unwrap();
    for (sink, pts) in order {
        sink.picture(pts, 1, Ok(Arc::new(Dot)));
    }
    let pts = |i: usize| got[0][i].pts;
    assert_eq!(*seen.0.lock().unwrap(), [(pts(2), Ok(true)), (pts(1), Ok(true))]);
    // The first one's colours never come.
    drop(last);
    d.flush();
    assert_eq!(seen.0.lock().unwrap().pop(), Some((pts(0), Err("half a picture".into()))));
    // A block without its alpha.
    d.decode(&Sample { alpha: None, ..got[0][4].clone() }, true).unwrap();
    let (sink, at) = held.lock().unwrap().pop().unwrap();
    sink.picture(at, 1, Ok(Arc::new(Dot)));
    assert_eq!(seen.0.lock().unwrap().pop(), Some((pts(4), Err("a picture without its alpha".into()))));
}

#[test]
fn a_vp9_key_frame_says_its_shape() {
    let (_, got) = samples("film.webm", None);
    let (setup, w, h) = codecs::vp9_key_frame(&got[0][0].bytes).unwrap();
    assert_eq!((w, h, setup.len()), (128, 72, 12));
    assert!(codecs::vp9_key_frame(&got[0][1].bytes).is_none());
}

// ---- Players ----

struct Dot;
impl Picture for Dot {
    fn size(&self) -> (u32, u32) {
        (96, 54)
    }
    fn rgba(&self) -> Option<Vec<u8>> {
        None
    }
}

#[derive(Default)]
struct Log {
    decoded: Vec<Ticks>,
    heard: Vec<Ticks>,
    outputs: usize,
    /// How many of them, the first ones, gave up.
    broken: usize,
}
#[derive(Default)]
struct Fake(Arc<Mutex<Log>>);

struct FakeDecoder(Arc<dyn Sink>, Arc<Mutex<Log>>);
impl Decoder for FakeDecoder {
    fn decode(&mut self, s: &Sample, show: bool) -> Result<(), String> {
        self.1.lock().unwrap().decoded.push(s.pts);
        if show {
            self.0.picture(s.pts, s.duration, Ok(Arc::new(Dot)));
        }
        Ok(())
    }
    fn flush(&mut self) {}
}

struct FakeClock(Mutex<(Instant, Ticks, f64)>);
impl Clock for FakeClock {
    fn now(&self) -> Ticks {
        let c = self.0.lock().unwrap();
        c.1 + from_seconds(c.0.elapsed().as_secs_f64() * c.2)
    }
}
struct FakeOutput(Arc<FakeClock>, Arc<Mutex<Log>>, usize);
impl Output for FakeOutput {
    fn clock(&self) -> Arc<dyn Clock> {
        self.0.clone()
    }
    fn set_rate(&mut self, rate: f64, at: Ticks) {
        *self.0.0.lock().unwrap() = (Instant::now(), at, rate);
    }
    fn set_volume(&mut self, _: f32, _: bool) {}
    fn enqueue(&mut self, _: &Track, s: &Sample) -> Result<(), String> {
        self.1.lock().unwrap().heard.push(s.pts);
        Ok(())
    }
    fn wants(&self) -> bool {
        true
    }
    fn flush(&mut self) {}
    fn failed(&self) -> Option<String> {
        (self.2 <= self.1.lock().unwrap().broken).then(|| "it gave up".into())
    }
}

impl Platform for Fake {
    fn decodes(&self, codec: Codec) -> bool {
        codec != Codec::Av1
    }
    fn decoder(&self, _: &Track, sink: Arc<dyn Sink>) -> Result<Box<dyn Decoder>, String> {
        Ok(Box::new(FakeDecoder(sink, self.0.clone())))
    }
    fn output(&self) -> Result<Box<dyn Output>, String> {
        let mut log = self.0.lock().unwrap();
        log.outputs += 1;
        Ok(Box::new(FakeOutput(Arc::new(FakeClock(Mutex::new((Instant::now(), 0, 0.0)))), self.0.clone(), log.outputs)))
    }
}

pub(super) fn fake() -> Arc<dyn Platform> {
    Arc::new(Fake::default())
}

fn player(from: From) -> (Player, Arc<Mutex<Log>>) {
    let fake = Fake::default();
    let log = fake.0.clone();
    (Player::new(Arc::new(fake), from, true, Arc::new(|| {})).unwrap(), log)
}

fn wait(what: &str, p: &Player, done: impl Fn(&State) -> bool) {
    let until = Instant::now() + Duration::from_secs(10);
    while !done(&p.state()) {
        p.picture();
        if Instant::now() > until {
            let s = p.state();
            panic!("{what}: ready {} seeking {} ended {} waiting {} at {} error {:?} need {:?} buffered {:?}", s.ready, s.seeking, s.ended, s.waiting, seconds(s.now()), s.error, s.need, s.buffered);
        }
        std::thread::sleep(Duration::from_millis(3));
    }
}

/// The system's output gives up (its device goes away): the one that takes its place has again what the first was given
/// and had not played. It was lost, a second of it: a shorter sound ended at once, unheard.
#[test]
fn what_an_output_that_gave_up_had_is_given_to_the_next() {
    let (p, log) = player(From::Disk(fixture("tone.wav")));
    wait("its sound", &p, |s| s.ready == 4 && log.lock().unwrap().heard.len() == 50);
    let first = log.lock().unwrap().heard.clone();
    log.lock().unwrap().broken = 1;
    p.play();
    wait("its end", &p, |s| s.ended);
    assert_eq!(p.state().duration, Some(SECOND));
    let log = log.lock().unwrap();
    assert_eq!(log.outputs, 2);
    assert!(log.heard[..50] == first && log.heard[50..] == first, "{:?}", log.heard);
}

/// What a browser asks before it puts a page's process to sleep.
#[test]
fn a_player_is_heard_while_it_plays_aloud() {
    let (p, _) = player(From::Disk(fixture("tone.wav")));
    p.set_looping(true);
    wait("its sound", &p, |s| s.ready == 4);
    assert!(!p.state().audible, "not played yet");
    p.play();
    wait("heard", &p, |s| s.audible);
    p.set_volume(1.0, true);
    wait("muted", &p, |s| !s.audible);
    p.set_volume(0.0, false);
    std::thread::sleep(Duration::from_millis(30));
    assert!(!p.state().audible, "at no volume");
    p.set_volume(0.5, false);
    wait("heard again", &p, |s| s.audible);
    p.pause();
    wait("paused", &p, |s| !s.audible);
}

#[test]
fn a_file_plays_to_its_end() {
    let (p, log) = player(From::Disk(fixture("film.mp4")));
    wait("its first picture", &p, |s| s.ready == 4);
    let shown = p.picture().unwrap();
    assert_eq!((shown.pts, shown.size), (0, (96, 54)));
    assert_eq!(p.state().duration, Some(3 * SECOND));
    // Paused, it decodes no more than its few pictures.
    std::thread::sleep(Duration::from_millis(50));
    assert!(log.lock().unwrap().decoded.len() <= 12, "{}", log.lock().unwrap().decoded.len());
    assert!(!p.state().playing());
    // Sought while paused: the picture there, and no time that goes.
    p.seek(from_seconds(2.5));
    assert!(p.state().seeking);
    wait("the seek", &p, |s| !s.seeking);
    assert_eq!(p.picture().unwrap().pts, from_seconds(2.5));
    assert_eq!(p.state().now(), from_seconds(2.5));
    // Its very end: its last picture, then its start.
    p.seek(3 * SECOND);
    wait("its last picture", &p, |s| !s.seeking);
    let last = p.picture().unwrap().pts;
    assert!(last > from_seconds(2.9), "{}", seconds(last));
    assert_eq!(p.state().now(), 3 * SECOND);
    // (What is heard from there on: each seek takes the sound back.)
    log.lock().unwrap().heard.clear();
    p.seek(from_seconds(2.5));
    wait("the seek back", &p, |s| !s.seeking);
    assert_eq!(p.picture().unwrap().pts, from_seconds(2.5));
    let start = Instant::now();
    p.play();
    wait("its end", &p, |s| s.ended);
    let took = start.elapsed().as_secs_f64();
    // (Long bounds: these run beside others.)
    assert!((0.45..3.0).contains(&took), "{took}");
    let s = p.state();
    assert!((seconds(s.now()) - 3.0).abs() < 0.03);
    assert!(s.dropped < 12, "{}", s.dropped);
    drop(s);
    let heard = log.lock().unwrap().heard.clone();
    assert!(heard.last().unwrap() > &from_seconds(2.95) && heard.windows(2).filter(|w| w[0] >= w[1]).count() <= 1);
}

/// A decoder that keeps some pictures, to give them in the order they are shown in (Media Foundation's), is asked for them
/// once there are no more to give it: a film's last ones were never shown. So too when the film ends on the way to a time
/// sought near its end, whose own picture is there already.
#[test]
fn the_pictures_a_decoder_keeps_are_shown_at_the_end() {
    struct Keeps(Arc<Mutex<usize>>, usize);
    /// How many it keeps, at the end.
    struct Keeper(Arc<dyn Sink>, Vec<(Ticks, Ticks, bool)>, Arc<Mutex<usize>>, usize);
    impl Keeper {
        fn give(&mut self, kept: usize) {
            while self.1.len() > kept {
                let i = (0..self.1.len()).min_by_key(|&i| self.1[i].0).unwrap();
                let (pts, duration, show) = self.1.swap_remove(i);
                if show {
                    self.0.picture(pts, duration, Ok(Arc::new(Dot)));
                }
            }
        }
    }
    impl Decoder for Keeper {
        fn decode(&mut self, s: &Sample, show: bool) -> Result<(), String> {
            self.1.push((s.pts, s.duration, show));
            self.give(self.3);
            Ok(())
        }
        fn flush(&mut self) {
            *self.2.lock().unwrap() += 1;
            self.give(0);
        }
    }
    impl Platform for Keeps {
        fn decodes(&self, _: Codec) -> bool {
            true
        }
        fn decoder(&self, _: &Track, sink: Arc<dyn Sink>) -> Result<Box<dyn Decoder>, String> {
            Ok(Box::new(Keeper(sink, Vec::new(), self.0.clone(), self.1)))
        }
        fn output(&self) -> Result<Box<dyn Output>, String> {
            Err("none".into())
        }
    }
    let (movie, given) = samples("film.mp4", None);
    let last = given.iter().flatten().filter(|s| movie.tracks[s.track].codec.is_video()).map(|s| s.pts).max().unwrap();
    for (kept, sought) in [(4, None), (2, None), (2, Some(2.9)), (4, Some(2.9))] {
        let flushes = Arc::new(Mutex::new(0));
        let p = Player::new(Arc::new(Keeps(flushes.clone(), kept)), From::Disk(fixture("film.mp4")), true, Arc::new(|| {})).unwrap();
        wait("its first picture", &p, |s| s.ready == 4);
        if let Some(to) = sought {
            p.seek(from_seconds(to));
            wait("the seek", &p, |s| !s.seeking);
            assert_eq!(p.picture().unwrap().pts, from_seconds(2.875), "{kept} kept");
        }
        let before = *flushes.lock().unwrap();
        p.play();
        wait("its end", &p, |s| s.ended);
        assert_eq!(p.picture().unwrap().pts, last, "{kept} kept, from {sought:?}");
        // (Once: a decoder that is drained has its group to decode again.)
        if sought.is_none() {
            assert_eq!(*flushes.lock().unwrap() - before, 1);
        }
    }
}

/// A page that goes while a time is sought leaves the way to it there: the pictures from the last that stands alone were
/// all decoded, for nobody.
#[test]
fn a_player_let_go_while_it_seeks_decodes_no_more() {
    struct Slow(Arc<Mutex<Log>>);
    struct SlowDecoder(FakeDecoder);
    impl Decoder for SlowDecoder {
        fn decode(&mut self, s: &Sample, show: bool) -> Result<(), String> {
            std::thread::sleep(Duration::from_millis(20));
            self.0.decode(s, show)
        }
        fn flush(&mut self) {}
    }
    impl Platform for Slow {
        fn decodes(&self, _: Codec) -> bool {
            true
        }
        fn decoder(&self, _: &Track, sink: Arc<dyn Sink>) -> Result<Box<dyn Decoder>, String> {
            Ok(Box::new(SlowDecoder(FakeDecoder(sink, self.0.clone()))))
        }
        fn output(&self) -> Result<Box<dyn Output>, String> {
            Err("none".into())
        }
    }
    let log = Arc::new(Mutex::new(Log::default()));
    let p = Player::new(Arc::new(Slow(log.clone())), From::Disk(fixture("film.mp4")), true, Arc::new(|| {})).unwrap();
    wait("its first picture", &p, |s| s.ready == 4);
    log.lock().unwrap().decoded.clear();
    // (Twenty-one pictures after the one that stands alone at 2 s.)
    p.seek(from_seconds(2.9));
    wait("the way there", &p, |_| log.lock().unwrap().decoded.len() >= 3);
    drop(p);
    std::thread::sleep(Duration::from_millis(700));
    let decoded = log.lock().unwrap().decoded.len();
    assert!(decoded < 15, "{decoded}");
}

/// A film none of whose pictures its decoder gives back is told as one not decoded, not waited for.
#[test]
fn a_film_that_is_not_decoded_says_so() {
    struct Mute;
    struct Nothing(Arc<dyn Sink>);
    impl Decoder for Nothing {
        fn decode(&mut self, s: &Sample, show: bool) -> Result<(), String> {
            if show {
                self.0.picture(s.pts, s.duration, Err("no".into()));
            }
            Ok(())
        }
        fn flush(&mut self) {}
    }
    impl Platform for Mute {
        fn decodes(&self, _: Codec) -> bool {
            true
        }
        fn decoder(&self, _: &Track, sink: Arc<dyn Sink>) -> Result<Box<dyn Decoder>, String> {
            Ok(Box::new(Nothing(sink)))
        }
        fn output(&self) -> Result<Box<dyn Output>, String> {
            Err("none".into())
        }
    }
    for name in ["film.mp4", "veil.webm", "veil.mp4"] {
        let p = Player::new(Arc::new(Mute), From::Disk(fixture(name)), true, Arc::new(|| {})).unwrap();
        p.play();
        wait(name, &p, |s| s.error.is_some());
        assert_eq!(p.state().error.as_ref().unwrap().code, super::player::DECODE);
    }
}

/// A decoder that keeps its last pictures, for the order they are shown in, gives them at the film's end: played whole, and
/// from a place so near the end that nothing after it is decoded.
#[test]
fn a_film_s_last_pictures_are_shown() {
    struct Keeps(usize);
    struct Keeping(Arc<dyn Sink>, usize, std::collections::VecDeque<(Ticks, Ticks)>);
    impl Keeping {
        fn give(&mut self, left: usize) {
            while self.2.len() > left {
                let Some((pts, lasts)) = self.2.pop_front() else { break };
                self.0.picture(pts, lasts, Ok(Arc::new(Dot)));
            }
        }
    }
    impl Decoder for Keeping {
        fn decode(&mut self, s: &Sample, show: bool) -> Result<(), String> {
            if show {
                self.2.push_back((s.pts, s.duration));
            }
            self.give(self.1);
            Ok(())
        }
        fn flush(&mut self) {
            self.give(0);
        }
    }
    impl Platform for Keeps {
        fn decodes(&self, codec: Codec) -> bool {
            codec.is_video()
        }
        fn decoder(&self, _: &Track, sink: Arc<dyn Sink>) -> Result<Box<dyn Decoder>, String> {
            Ok(Box::new(Keeping(sink, self.0, std::collections::VecDeque::new())))
        }
        fn output(&self) -> Result<Box<dyn Output>, String> {
            Err("none".into())
        }
    }
    let last = samples("film.mp4", None).1[0].iter().map(|s| s.pts).max().unwrap();
    for keeps in [0, 2, 4] {
        let p = Player::new(Arc::new(Keeps(keeps)), From::Disk(fixture("film.mp4")), true, Arc::new(|| {})).unwrap();
        for from in [2.0, 2.9, 2.93] {
            p.pause();
            p.seek(from_seconds(from));
            wait("the seek", &p, |s| !s.seeking);
            p.play();
            wait("its end", &p, |s| s.ended);
            assert_eq!(p.picture().unwrap().pts, last, "{keeps} kept, from {from}");
        }
    }
}

/// Pictures timed half a second before their order: on the way to the one asked for, a decoder that cannot have it is not
/// emptied (Windows's then decodes its whole group again).
#[test]
fn a_decoder_is_emptied_only_for_the_picture_asked_for() {
    struct Counted(Arc<Mutex<usize>>);
    struct Emptied(Arc<dyn Sink>, Arc<Mutex<usize>>);
    impl Decoder for Emptied {
        fn decode(&mut self, s: &Sample, show: bool) -> Result<(), String> {
            if show {
                self.0.picture(s.pts, s.duration, Ok(Arc::new(Dot)));
            }
            Ok(())
        }
        fn flush(&mut self) {
            *self.1.lock().unwrap() += 1;
        }
    }
    impl Platform for Counted {
        fn decodes(&self, codec: Codec) -> bool {
            codec.is_video()
        }
        fn decoder(&self, _: &Track, sink: Arc<dyn Sink>) -> Result<Box<dyn Decoder>, String> {
            Ok(Box::new(Emptied(sink, self.0.clone())))
        }
        fn output(&self) -> Result<Box<dyn Output>, String> {
            Err("none".into())
        }
    }
    // The film's `ctts` (its composition offsets), signed and half a second back.
    let mut bytes = std::fs::read(fixture("film.mp4")).unwrap();
    let (at, scale) = (find(&bytes, b"ctts", 0) + 8, find(&bytes, b"mdhd", 0) + 20);
    let four = |b: &[u8], i: usize| u32::from_be_bytes(b[i..i + 4].try_into().unwrap());
    let half = (four(&bytes, scale) / 2) as i32;
    bytes[at] = 1;
    for i in 0..four(&bytes, at + 4) as usize {
        let place = at + 12 + i * 8;
        let offset = four(&bytes, place) as i32 - half;
        bytes[place..place + 4].copy_from_slice(&offset.to_be_bytes());
    }
    let file = std::env::temp_dir().join(format!("lilyframe-early-pictures-{}.mp4", std::process::id()));
    std::fs::write(&file, bytes).unwrap();
    let count = Arc::new(Mutex::new(0));
    let p = Player::new(Arc::new(Counted(count.clone())), From::Disk(file.clone()), true, Arc::new(|| {})).unwrap();
    wait("its first picture", &p, |s| s.ready >= 2);
    let before = *count.lock().unwrap();
    p.seek(from_seconds(1.5));
    wait("the seek", &p, |s| !s.seeking);
    let emptied = *count.lock().unwrap() - before;
    assert_eq!(p.picture().unwrap().pts, from_seconds(1.5));
    // (Once for the seek itself, once for the picture at most.)
    assert!(emptied <= 2, "{emptied}");
    drop(p);
    let _ = std::fs::remove_file(file);
}

#[test]
fn a_file_loops_and_changes_its_pace() {
    let (p, _) = player(From::Disk(fixture("film.webm")));
    p.set_looping(true);
    p.set_rate(4.0);
    p.play();
    wait("two turns", &p, |s| s.seeks >= 2);
    assert!(!p.state().ended);
    // Without sound its turns follow each other at their pace: ten of a second at four times take two and a half.
    let (p, _) = player(From::Disk(fixture("veil.webm")));
    p.set_looping(true);
    p.set_rate(4.0);
    p.play();
    wait("its start", &p, |s| s.playing());
    let start = Instant::now();
    wait("ten turns", &p, |s| s.seeks >= 10);
    let took = start.elapsed().as_secs_f64();
    println!("ten turns in {took:.3} s");
    assert!((2.4..2.8).contains(&took), "{took}");
    // A muted film opens no sound output, and has one once heard.
    let (p, log) = player(From::Disk(fixture("film.mp4")));
    p.set_volume(1.0, true);
    p.play();
    wait("playing", &p, |s| s.now() > SECOND / 2);
    assert_eq!(log.lock().unwrap().outputs, 0);
    p.set_volume(1.0, false);
    wait("sound", &p, |s| s.now() > SECOND);
    let log = log.lock().unwrap();
    assert_eq!(log.outputs, 1);
    assert!(log.heard[0] > SECOND / 3, "{}", seconds(log.heard[0]));
}

#[test]
fn a_film_nobody_sees_is_not_decoded() {
    let (p, log) = player(From::Disk(fixture("film.mp4")));
    p.play();
    wait("playing", &p, |s| s.playing());
    // (A second and a half without being asked, then half a second more.)
    std::thread::sleep(Duration::from_millis(2300));
    let n = log.lock().unwrap().decoded.len();
    assert!(n < 60, "{n}");
    p.picture();
    std::thread::sleep(Duration::from_millis(60));
    let shown = p.picture().unwrap();
    assert!(p.state().now() - shown.pts < SECOND / 10, "{} at {}", seconds(shown.pts), seconds(p.state().now()));
}

/// A file whose bytes come when they are asked for.
#[test]
fn a_web_file_asks_for_its_bytes() {
    let (p, _) = player(From::Web);
    let (mut asked, until) = (Vec::new(), Instant::now() + Duration::from_secs(20));
    p.play();
    loop {
        p.picture();
        let need = p.state().need;
        if let Some((at, _)) = need
            && asked.last() != Some(&at)
        {
            asked.push(at);
            let at = at as usize;
            let end = (at + 2000).min(FILM.len());
            p.data(at as u64, Some(FILM.len() as u64), FILM[at..end].to_vec());
        }
        if p.state().ended {
            break;
        }
        assert!(Instant::now() < until, "{:?} {asked:?}", p.state().need);
        std::thread::sleep(Duration::from_millis(1));
    }
    // (Its moov is at its end: read there, then from its start.)
    assert!(asked.len() < 16, "{asked:?}");
    let s = p.state();
    assert_eq!(s.error, None);
    assert!(close(&s.buffered, &[(0.0, 3.0)]), "{:?}", s.buffered);
}

#[test]
fn a_file_that_is_none_says_so() {
    let (p, _) = player(From::Web);
    p.data(0, Some(4000), b"<!DOCTYPE html>".repeat(300)[..4000].to_vec());
    wait("an error", &p, |s| s.error.is_some());
    assert_eq!(p.state().error.as_ref().unwrap().code, UNSUPPORTED);
    let (p, _) = player(From::Web);
    p.lost("404");
    wait("an error", &p, |s| s.error.is_some());
    assert_eq!(p.state().error.as_ref().unwrap().code, UNSUPPORTED);
}

fn answer(p: &Player, what: &str) -> Answer {
    wait(what, p, |s| !s.answers.is_empty());
    p.state().answers.remove(0)
}

#[test]
fn a_media_source_plays_what_it_is_given() {
    let (p, log) = player(From::Source);
    p.add_source(1, Segments::Mp4);
    p.add_source(2, Segments::Mp4);
    // The two first seconds of its pictures, all of its sound.
    let second = find(PICTURES, b"moof", 2);
    assert!(p.append(1, PICTURES[..second].to_vec(), Placing::default()));
    let a = answer(&p, "the pictures");
    assert_eq!((a.source, a.result.as_ref().unwrap().movie.as_ref().map(|m| m.tracks.len())), (1, Some(1)));
    assert_eq!(p.state().ready, 0);
    p.append(2, SOUND.to_vec(), Placing::default());
    assert_eq!(answer(&p, "the sound").source, 2);
    wait("data", &p, |s| s.ready >= 3);
    // (Both tracks' times: the sound has what the pictures lack.)
    assert!(close(&p.state().buffered, &[(0.083, 2.083)]), "{:?}", p.state().buffered);
    assert!(close(&p.ranges(2, false), &[(0.0, 3.029)]));
    p.set_rate(4.0);
    p.play();
    wait("a stall", &p, |s| s.waiting);
    assert!((seconds(p.state().now()) - 2.083).abs() < 0.03, "{}", seconds(p.state().now()));
    p.append(1, PICTURES[second..].to_vec(), Placing::default());
    answer(&p, "the rest").result.unwrap();
    p.end_of_stream(true);
    wait("its end", &p, |s| s.ended);
    assert!((seconds(p.state().now()) - 3.083).abs() < 0.03, "{}", seconds(p.state().now()));
    let decoded = log.lock().unwrap().decoded.len();
    assert_eq!(decoded, 72);
    // Sought to where nothing is: it waits for it.
    p.end_of_stream(false);
    p.remove(1, 0, SECOND);
    answer(&p, "a removal").result.unwrap();
    p.seek(SECOND / 2);
    std::thread::sleep(Duration::from_millis(50));
    assert!(p.state().seeking);
    p.append(1, PICTURES[..second].to_vec(), Placing::default());
    wait("the seek", &p, |s| !s.seeking);
    assert!((p.picture().unwrap().pts - SECOND / 2).abs() < SECOND / 20);
}
