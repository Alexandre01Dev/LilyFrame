//! The decoders of this Windows on the core's small files: pictures that are the test pattern's, a tone that is 440 Hz.
//! (HEVC, VP9 and the like are extensions: what the system lacks is said and passed over.)

use super::*;
use lilyframe_host::media::file::{Bytes, open};
use lilyframe_host::media::player::{From, Player};
use lilyframe_host::media::{from_seconds, seconds};
use std::sync::Mutex;
use std::time::{Duration, Instant};

fn fixture(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../lilyframe-host/src/media/fixtures").join(name)
}

/// How strong a frequency is in a sound, of its whole strength (Goertzel).
pub(in crate::media) fn share(pcm: &[f32], hz: f64, rate: f64) -> f64 {
    let k = 2.0 * (std::f64::consts::TAU * hz / rate).cos();
    let (mut a, mut b, mut all) = (0.0, 0.0, 0.0);
    for &x in pcm {
        let x = f64::from(x);
        (a, b, all) = (x + k * a - b, a, all + x * x);
    }
    (a * a + b * b - k * a * b) / (all * pcm.len() as f64 / 2.0).max(1e-9)
}

fn has(codec: Codec, name: &str) -> bool {
    let has = Foundation.decodes(codec);
    if !has {
        println!("{name}: {codec:?} is not decoded by this system, passed over");
    }
    has
}

#[test]
fn every_sound_is_decoded() {
    for (name, track, lasts) in [("film.mp4", 1, 3.0), ("film.webm", 1, 3.0), ("tone.mp3", 0, 3.0), ("tone.aac", 0, 3.0), ("tone.flac", 0, 1.0), ("tone.wav", 0, 1.0), ("tone.opus", 0, 3.0)] {
        let mut bytes = Bytes::open(&fixture(name)).unwrap();
        let mut d = open(&mut bytes).unwrap();
        let t = d.movie().tracks[track].clone();
        if !has(t.codec, name) {
            continue;
        }
        let mut c = Sound::new(&t).unwrap_or_else(|e| panic!("{name}: {e}"));
        let (mut pcm, mut start, mut end) = (Vec::new(), None, 0);
        while let Some(s) = d.next(track, &mut bytes).unwrap() {
            if s.track != track {
                continue;
            }
            if let Some((at, piece)) = c.decode(&s).unwrap_or_else(|e| panic!("{name}: {e} at {}", seconds(s.pts))) {
                start.get_or_insert(at);
                end = at + piece.len() as i64 * SECOND / i64::from(c.rate());
                pcm.extend(piece.iter().map(|f| f[0]));
            }
        }
        let start = seconds(start.unwrap());
        println!("{name}: from {start:.4} to {:.4}, {} samples, {:?}", seconds(end), pcm.len(), c.written);
        assert!((-0.05..0.03).contains(&start), "{name} starts at {start}");
        assert!((seconds(end) - lasts).abs() < 0.07, "{name} ends at {}", seconds(end));
        // (Its middle second: the codecs' start and end apart.)
        let middle = &pcm[pcm.len() / 4..pcm.len() / 2];
        let tone = share(middle, 440.0, f64::from(c.rate()));
        assert!(tone > 0.9, "{name}: 440 Hz is {tone} of it");
    }
}

struct Kept(Mutex<Vec<(Ticks, Result<Arc<dyn Picture>, String>)>>);
impl Sink for Kept {
    fn picture(&self, pts: Ticks, _: Ticks, p: Result<Arc<dyn Picture>, String>) {
        self.0.lock().unwrap().push((pts, p));
    }
}

/// A film's coded pictures, with its track as its decoder wants it.
fn coded(name: &str) -> (Track, Vec<Sample>) {
    let mut bytes = Bytes::open(&fixture(name)).unwrap();
    let mut d = open(&mut bytes).unwrap();
    let mut t = d.movie().tracks[0].clone();
    let mut all = Vec::new();
    while let Some(s) = d.next(0, &mut bytes).unwrap() {
        if s.track == 0 {
            all.push(s);
        }
    }
    if t.codec == Codec::Vp9 {
        t.setup = lilyframe_host::media::codecs::vp9_key_frame(&all[0].bytes).unwrap().0.into();
    }
    (t, all)
}

#[test]
fn pictures_are_decoded() {
    for (name, size) in [("film.mp4", (96, 54)), ("film.webm", (128, 72))] {
        let (t, samples) = coded(name);
        if !has(t.codec, name) {
            continue;
        }
        let kept = Arc::new(Kept(Mutex::new(Vec::new())));
        let mut decoder = Foundation.decoder(&t, kept.clone()).unwrap();
        // The most it keeps for itself: the player counts them among its own.
        let mut held = 0;
        for (i, s) in samples.iter().enumerate() {
            decoder.decode(s, true).unwrap();
            held = held.max(i + 1 - kept.0.lock().unwrap().len());
        }
        decoder.flush();
        println!("{name}: {held} pictures held at most");
        assert!(held <= 4, "{name}: {held}");
        let all = kept.0.lock().unwrap();
        assert_eq!(all.len(), samples.len(), "{name}");
        assert!(all.windows(2).all(|w| w[0].0 < w[1].0), "{name}: not in the order they are shown in");
        for (pts, p) in all.iter() {
            let p = p.as_ref().unwrap_or_else(|e| panic!("{name} at {}: {e}", seconds(*pts)));
            assert_eq!(p.size(), size);
        }
        // The pattern's top left corner is black, its top right white; a blue is near its middle.
        let rgba = all[0].1.as_ref().unwrap().rgba().unwrap();
        let (w, h) = (size.0 as usize, size.1 as usize);
        assert_eq!(rgba.len(), w * h * 4);
        let at = |x: usize, y: usize| <[u8; 3]>::try_from(&rgba[(y * w + x) * 4..][..3]).unwrap();
        assert!(at(2, 2).iter().all(|c| *c < 12) && at(w - 6, 4).iter().all(|c| *c > 243), "{name}: {:?} {:?}", at(2, 2), at(w - 6, 4));
        let [r, g, b] = at(w * 5 / 12, 4);
        assert!(r < 20 && g < 20 && b > 235, "{name}: {r} {g} {b}");
    }
}

/// The player has the decoder's pictures back in the middle of a group (a seek), then goes on with it: every picture is
/// the one a decoder that never stopped gives.
#[test]
fn pictures_go_on_after_a_flush() {
    for name in ["film.mp4", "film.webm", "squares.av1.mp4", "squares.av1.webm"] {
        let (t, samples) = coded(name);
        if !has(t.codec, name) {
            continue;
        }
        let run = |flushed: &[usize]| {
            let kept = Arc::new(Kept(Mutex::new(Vec::new())));
            let mut decoder = Foundation.decoder(&t, kept.clone()).unwrap();
            for (i, s) in samples.iter().enumerate() {
                decoder.decode(s, true).unwrap();
                if flushed.contains(&i) {
                    decoder.flush();
                    assert_eq!(kept.0.lock().unwrap().len(), i + 1, "{name}: all of them are back");
                }
            }
            decoder.flush();
            let mut all = std::mem::take(&mut *kept.0.lock().unwrap());
            all.sort_by_key(|p| p.0);
            all.into_iter().map(|(at, p)| (at, p.unwrap_or_else(|e| panic!("{name} at {}: {e}", seconds(at))).rgba().unwrap())).collect::<Vec<_>>()
        };
        let (whole, cut) = (run(&[]), run(&[5, 6, 17, 30]));
        assert_eq!(whole.len(), cut.len(), "{name}");
        for (a, b) in whole.iter().zip(&cut) {
            assert_eq!(a.0, b.0);
            let far = a.1.iter().zip(&b.1).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
            assert!(far <= 2, "{name} at {}: {far}", seconds(a.0));
        }
    }
}

/// AV1, from an MP4 and a WebM: coloured squares on a dark ground, 128 by 72.
#[test]
fn av1_is_decoded() {
    for name in ["squares.av1.mp4", "squares.av1.webm"] {
        let (t, samples) = coded(name);
        if !has(t.codec, name) {
            continue;
        }
        let kept = Arc::new(Kept(Mutex::new(Vec::new())));
        let mut decoder = Foundation.decoder(&t, kept.clone()).unwrap();
        for s in &samples {
            decoder.decode(s, true).unwrap();
        }
        decoder.flush();
        let all = kept.0.lock().unwrap();
        println!("{name}: {} pictures of {}, {:?}", all.len(), samples.len(), all[0].1.as_ref().map(|p| p.colour()));
        assert_eq!(all.len(), samples.len(), "{name}");
        for (pts, p) in all.iter() {
            let p = p.as_ref().unwrap_or_else(|e| panic!("{name} at {}: {e}", seconds(*pts)));
            assert_eq!(p.size(), (128, 72));
            let rgba = p.rgba().unwrap();
            let (dark, bright) = (rgba.chunks(4).filter(|c| c[..3].iter().all(|v| *v < 150)).count(), rgba.chunks(4).filter(|c| c[..3].iter().any(|v| *v > 180)).count());
            assert!(dark > 500 && bright > 100, "{name} at {}: {dark} dark, {bright} bright", seconds(*pts));
        }
    }
}

#[test]
fn a_film_plays_in_time() {
    for name in ["film.mp4", "film.webm"] {
        if !has(coded(name).0.codec, name) {
            continue;
        }
        let waked = Arc::new(Mutex::new(0));
        let w = waked.clone();
        let p = Player::new(Arc::new(Foundation), From::Disk(fixture(name)), true, Arc::new(move || *w.lock().unwrap() += 1)).unwrap();
        // (Heard by nobody, but through the device all the same.)
        p.set_volume(0.01, false);
        let until = Instant::now() + Duration::from_secs(20);
        p.play();
        let (mut start, mut seen) = (None, Vec::new());
        loop {
            if let Some(shown) = p.picture()
                && seen.last().is_none_or(|l: &(u64, Ticks, Ticks)| l.0 != shown.serial)
            {
                seen.push((shown.serial, shown.pts, p.state().now()));
            }
            let s = p.state();
            assert_eq!(s.error, None);
            if s.playing() {
                start.get_or_insert(Instant::now());
            }
            if s.ended {
                break;
            }
            assert!(Instant::now() < until, "at {}, ready {}", seconds(s.now()), s.ready);
            drop(s);
            std::thread::sleep(p.due(seen.last().map_or(0, |l| l.0)).unwrap_or(Duration::from_millis(4)).min(Duration::from_millis(8)));
        }
        let took = start.unwrap().elapsed().as_secs_f64();
        let late = seen.iter().map(|s| seconds(s.2 - s.1)).fold(0.0, f64::max);
        println!("{name}: played in {took:.3} s, {} pictures shown, {} dropped, {late:.3} s late at most, waked {}", seen.len(), p.state().dropped, waked.lock().unwrap());
        assert!((2.7..4.5).contains(&took), "{took}");
        assert!(seen.len() > 40);
        assert!(seen.windows(2).all(|w| w[0].1 < w[1].1));
        // Sought back while it is over.
        p.seek(from_seconds(1.0));
        while p.state().seeking {
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(p.picture().unwrap().pts, SECOND);
    }
}

/// Paused, the time stops; it goes on from there, and at another rate from then on.
#[test]
fn a_pause_and_a_rate_hold_the_time() {
    let p = Player::new(Arc::new(Foundation), From::Disk(fixture("film.mp4")), true, Arc::new(|| {})).unwrap();
    p.set_volume(0.01, false);
    let until = Instant::now() + Duration::from_secs(20);
    let reach = |t: f64| {
        while seconds(p.state().now()) < t {
            assert!(Instant::now() < until && p.state().error.is_none(), "{:?}", p.state().error);
            let _ = p.picture();
            std::thread::sleep(Duration::from_millis(2));
        }
    };
    p.play();
    reach(0.5);
    p.pause();
    let at = p.state().now();
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(p.state().now(), at);
    p.play();
    reach(1.0);
    p.set_rate(2.0);
    std::thread::sleep(Duration::from_millis(50));
    let (at, from) = (seconds(p.state().now()), Instant::now());
    reach(at + 1.0);
    let took = from.elapsed().as_secs_f64();
    println!("a second at twice the rate in {took:.3} s");
    assert!((0.4..0.75).contains(&took), "{took}");
}

/// The same red coded with two matrices: each film's own is used, not the one its size would have.
#[test]
fn a_film_s_own_matrix_makes_its_colours() {
    for (name, matrix) in [("red601.mp4", Matrix::Bt601), ("red709.mp4", Matrix::Bt709)] {
        let p = Player::new(Arc::new(Foundation), From::Disk(fixture(name)), true, Arc::new(|| {})).unwrap();
        let until = Instant::now() + Duration::from_secs(5);
        while p.picture().is_none() {
            assert!(Instant::now() < until && p.state().error.is_none(), "{name}: {:?}", p.state().error);
            std::thread::sleep(Duration::from_millis(1));
        }
        let picture = p.picture().unwrap().picture;
        assert_eq!(picture.colour().matrix, matrix, "{name}");
        let got = picture.rgba().unwrap()[..3].to_vec();
        assert!(got.iter().zip([200, 40, 50]).all(|(g, w)| (i32::from(*g) - w).abs() <= 4), "{name}: {got:?}");
    }
}

/// A group too large to be kept: a flush in it loses no picture, nor any after it.
#[test]
fn a_flush_in_a_group_too_large_loses_nothing() {
    for name in ["film.mp4", "film.webm"] {
        let (t, samples) = coded(name);
        if !has(t.codec, name) {
            continue;
        }
        let kept = Arc::new(Kept(Mutex::new(Vec::new())));
        let mut decoder = Pictures::new(&t, kept.clone()).unwrap();
        decoder.most = 1;
        for (i, s) in samples.iter().enumerate() {
            decoder.decode(s, true).unwrap();
            if [5, 6, 17, 40].contains(&i) {
                assert!(decoder.group.is_empty(), "{name}: it is too large");
                decoder.flush();
            }
        }
        decoder.end();
        let all = kept.0.lock().unwrap();
        assert_eq!(all.len(), samples.len(), "{name}");
        assert!(all.iter().all(|p| p.1.is_ok()), "{name}");
    }
}

/// A group of very large pictures is not kept whole for a flush that may come.
#[test]
fn the_group_kept_is_bounded() {
    let (t, samples) = coded("film.mp4");
    let mut decoder = Pictures::new(&t, Arc::new(Kept(Mutex::new(Vec::new())))).unwrap();
    let kept = |d: &Pictures| d.group.iter().map(|g| g.0.len()).sum::<usize>();
    // (No picture's bytes, but as many as one may have: refused, and kept until their group is over.)
    let large: Arc<[u8]> = vec![0xFF; 3 << 20].into();
    let _ = decoder.decode(&samples[0], true);
    assert!(kept(&decoder) > 0);
    let mut most = 0;
    for _ in 0..40 {
        let _ = decoder.decode(&Sample { bytes: large.clone(), sync: false, ..samples[1].clone() }, true);
        most = most.max(kept(&decoder));
    }
    assert!(most > 3 << 20 && most <= MOST_GROUP_BYTES, "{most}");
    assert_eq!(kept(&decoder), 0);
    let _ = decoder.decode(&samples[0], true);
    assert_eq!(kept(&decoder), samples[0].bytes.len());
}

/// Bytes that are no picture, units whose length lies: an error, never a fault, and the pictures after them come.
#[test]
fn a_broken_picture_is_an_error() {
    let (t, samples) = coded("film.mp4");
    let kept = Arc::new(Kept(Mutex::new(Vec::new())));
    let mut decoder = Foundation.decoder(&t, kept.clone()).unwrap();
    let broken = |bytes: Vec<u8>| Sample { bytes: bytes.into(), ..samples[0].clone() };
    for bytes in [vec![], vec![0], vec![0xFF; 64], vec![0, 0, 0, 200, 1, 2, 3], [&[0, 0, 0, 60][..], &[0x65; 60]].concat()] {
        let _ = decoder.decode(&broken(bytes), true);
    }
    decoder.flush();
    kept.0.lock().unwrap().clear();
    for s in &samples {
        let _ = decoder.decode(s, true);
    }
    decoder.flush();
    let good = kept.0.lock().unwrap().iter().filter(|p| p.1.is_ok()).count();
    assert!(good >= samples.len() - 2, "{good} of {}", samples.len());
    // A track whose configuration is cut short.
    for setup in [vec![], vec![1, 2, 3], vec![1, 100, 0, 31, 0xFF, 0xE1, 0xFF, 0xFF, 0x67]] {
        let _ = Foundation.decoder(&Track { setup: setup.into(), ..t.clone() }, kept.clone());
    }
}
