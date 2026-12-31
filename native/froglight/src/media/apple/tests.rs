//! The decoders of this Mac on the core's small files: pictures that are the test pattern's, a tone that is 440 Hz.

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
fn share(pcm: &[f32], hz: f64, rate: f64) -> f64 {
    let k = 2.0 * (std::f64::consts::TAU * hz / rate).cos();
    let (mut a, mut b, mut all) = (0.0, 0.0, 0.0);
    for &x in pcm {
        let x = f64::from(x);
        (a, b, all) = (x + k * a - b, a, all + x * x);
    }
    (a * a + b * b - k * a * b) / (all * pcm.len() as f64 / 2.0).max(1e-9)
}

#[test]
fn every_sound_is_decoded() {
    for (name, track, lasts) in [("film.mp4", 1, 3.0), ("film.webm", 1, 3.0), ("tone.mp3", 0, 3.0), ("tone.aac", 0, 3.0), ("tone.flac", 0, 1.0), ("tone.wav", 0, 1.0), ("tone.opus", 0, 3.0), ("tone.ogg", 0, 3.0)] {
        let mut bytes = Bytes::open(&fixture(name)).unwrap();
        let mut d = open(&mut bytes).unwrap();
        let t = d.movie().tracks[track].clone();
        let mut c = Converter::new(api().unwrap(), &t).unwrap_or_else(|e| panic!("{name}: {e}"));
        let (mut pcm, mut start, mut end) = (Vec::new(), None, 0);
        while let Some(s) = d.next(track, &mut bytes).unwrap() {
            if s.track != track {
                continue;
            }
            if let Some((at, piece)) = c.decode(&s).unwrap_or_else(|e| panic!("{name}: {e} at {}", seconds(s.pts))) {
                start.get_or_insert(at);
                end = at + (piece.len() as i64 / i64::from(c.channels)) * SECOND / i64::from(c.rate);
                pcm.extend(piece.chunks(c.channels as usize).map(|f| f[0]));
            }
        }
        let start = seconds(start.unwrap());
        println!("{name}: from {start:.4} to {:.4}, {} samples at {}, {} channels", seconds(end), pcm.len(), c.rate, c.channels);
        assert!((-0.05..0.03).contains(&start), "{name} starts at {start}");
        assert!((seconds(end) - lasts).abs() < 0.06, "{name} ends at {}", seconds(end));
        // (Its middle second: the codecs' start and end apart.)
        let middle = &pcm[pcm.len() / 4..pcm.len() / 2];
        let tone = share(middle, 440.0, f64::from(c.rate));
        assert!(tone > 0.9, "{name}: 440 Hz is {tone} of it");
    }
}

/// The graphics card's pixels are the processor's to the bit, whatever the film's colours, its size or its alpha; a surface
/// said to be in use is not drawn in.
#[test]
fn the_graphics_cards_pixels_are_the_processors() {
    let mut films = crate::media::metal::Films::new().expect("Metal");
    for name in ["film.mp4", "film.webm", "red601.mp4", "red709.mp4", "veil.mp4", "veil.webm"] {
        let all = decoded(name);
        assert!(!all.is_empty(), "{name}");
        for picture in all.iter().take(8) {
            let drawn = films.draw(name, picture).unwrap_or_else(|| panic!("{name} not drawn"));
            assert!(films.wait(), "{name}");
            let (theirs, ours) = (picture.rgba().unwrap(), films.pixels(name, &drawn).unwrap());
            let far = theirs.iter().zip(&ours).map(|(a, b)| a.abs_diff(*b)).max();
            assert!(theirs == ours, "{name}: {far:?} of 255 apart");
        }
    }
}

struct Kept(Mutex<Vec<(Ticks, Result<Arc<dyn Picture>, String>)>>);
impl Sink for Kept {
    fn picture(&self, pts: Ticks, _: Ticks, p: Result<Arc<dyn Picture>, String>) {
        self.0.lock().unwrap().push((pts, p));
    }
}

/// The pictures of a small film, in their order.
fn decoded(name: &str) -> Vec<Arc<dyn Picture>> {
    let mut bytes = Bytes::open(&fixture(name)).unwrap();
    let mut d = open(&mut bytes).unwrap();
    let mut t = d.movie().tracks[0].clone();
    let kept = Arc::new(Kept(Mutex::new(Vec::new())));
    let mut decoder = None;
    while let Some(s) = d.next(0, &mut bytes).unwrap() {
        if s.track != 0 {
            continue;
        }
        if decoder.is_none() {
            if t.codec == Codec::Vp9 {
                t.setup = lilyframe_host::media::codecs::vp9_key_frame(&s.bytes).unwrap().0.into();
            }
            decoder = Some(Apple.decoder(&t, kept.clone()).unwrap());
        }
        decoder.as_mut().unwrap().decode(&s, true).unwrap();
    }
    drop(decoder);
    let mut all = std::mem::take(&mut *kept.0.lock().unwrap());
    all.sort_by_key(|p| p.0);
    all.into_iter().map(|(_, p)| p.unwrap()).collect()
}

#[test]
fn pictures_are_decoded_into_surfaces() {
    // (A VP9 of 96 by 54 has no decoder in this hardware: -12911.)
    for (name, size) in [("film.mp4", (96, 54)), ("film.webm", (128, 72))] {
        let mut bytes = Bytes::open(&fixture(name)).unwrap();
        let mut d = open(&mut bytes).unwrap();
        let mut t = d.movie().tracks[0].clone();
        assert!(Apple.decodes(t.codec));
        let kept = Arc::new(Kept(Mutex::new(Vec::new())));
        let mut decoder = None;
        while let Some(s) = d.next(0, &mut bytes).unwrap() {
            if s.track != 0 {
                continue;
            }
            if decoder.is_none() {
                if t.codec == Codec::Vp9 {
                    t.setup = lilyframe_host::media::codecs::vp9_key_frame(&s.bytes).unwrap().0.into();
                }
                decoder = Some(Apple.decoder(&t, kept.clone()).unwrap());
            }
            decoder.as_mut().unwrap().decode(&s, true).unwrap();
        }
        drop(decoder);
        let mut all = kept.0.lock().unwrap();
        all.sort_by_key(|p| p.0);
        assert_eq!(all.len(), 72, "{name}");
        for (pts, p) in all.iter() {
            let p = p.as_ref().unwrap_or_else(|e| panic!("{name} at {}: {e}", seconds(*pts)));
            assert_eq!(p.size(), size);
            assert!(!p.surface().is_null());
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

#[test]
fn a_film_plays_in_time() {
    let (p, waked) = {
        let waked = Arc::new(Mutex::new(0));
        let w = waked.clone();
        (Player::new(Arc::new(Apple), From::Disk(fixture("film.mp4")), true, Arc::new(move || *w.lock().unwrap() += 1)).unwrap(), waked)
    };
    // (Heard by nobody, but through the renderer all the same.)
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
    println!("played in {took:.3} s, {} pictures shown, {} dropped, waked {}", seen.len(), p.state().dropped, waked.lock().unwrap());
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

/// Four squares: red opaque, green half seen, blue going from a quarter up, and one not seen at all.
#[test]
fn pictures_keep_their_alpha() {
    for name in ["veil.webm", "veil.mp4"] {
        let p = Player::new(Arc::new(Apple), From::Disk(fixture(name)), true, Arc::new(|| {})).unwrap();
        let until = Instant::now() + Duration::from_secs(10);
        let at = |t: f64| {
            p.seek(from_seconds(t));
            while p.state().seeking {
                assert!(Instant::now() < until, "{name} at {t}");
                assert_eq!(p.state().error, None, "{name}");
                std::thread::sleep(Duration::from_millis(1));
            }
            p.picture().unwrap_or_else(|| panic!("{name}: no picture at {t}")).picture
        };
        let first = at(0.0);
        let veil = first.veil().unwrap_or_else(|| panic!("{name} is opaque"));
        assert!(!first.surface().is_null() && !veil.surface.is_null());
        let near = |p: &dyn Picture, x: usize, y: usize, want: [i32; 4]| {
            let (w, _) = p.size();
            let rgba = p.rgba().unwrap();
            let got = <[u8; 4]>::try_from(&rgba[(y * w as usize + x) * 4..][..4]).unwrap();
            println!("{name}: {got:?} for {want:?}, {veil:?}");
            // (Coded with a loss; a colour under half an alpha, multiplied by it then divided, loses more.)
            assert!(got.iter().zip(want).all(|(g, w)| (i32::from(*g) - w).abs() <= 12), "{name}: {got:?}, not {want:?}");
        };
        near(&*first, 30, 30, [200, 40, 50, 255]);
        near(&*first, 30, 96, [40, 180, 50, 128]);
        near(&*first, 96, 96, [30, 60, 200, 64]);
        assert!(first.rgba().unwrap()[(30 * 128 + 96) * 4 + 3] < 4, "{name}");
        near(&*at(0.85), 96, 96, [30, 60, 200, 128]);
    }
}

/// The same red coded with two matrices: each film's own is used, not the one its size would have.
#[test]
fn a_film_s_own_matrix_makes_its_colours() {
    for (name, matrix) in [("red601.mp4", Matrix::Bt601), ("red709.mp4", Matrix::Bt709)] {
        let p = Player::new(Arc::new(Apple), From::Disk(fixture(name)), true, Arc::new(|| {})).unwrap();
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

/// The sizes of small animations: what this Mac's decoder takes, and a failure told for what it does not.
#[test]
fn small_pictures_are_decoded_or_refused() {
    for name in std::env::var("LILY_TEST_FILMS").unwrap_or_default().split(':').filter(|n| !n.is_empty()) {
        let p = Player::new(Arc::new(Apple), From::Disk(name.into()), true, Arc::new(|| {})).unwrap();
        let until = Instant::now() + Duration::from_secs(5);
        while p.picture().is_none() && p.state().error.is_none() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(1));
        }
        let first = p.picture().and_then(|s| Some((s.size, s.picture.size(), s.picture.colour(), s.picture.rgba()?[..4].to_vec())));
        println!("{name}: {first:?}, luma {:?}, {:?}", p.picture().and_then(|s| Some(s.picture.luma()?[30 * 128 + 30])), p.state().error);
    }
}
