//! The large gradients that change at every frame: a light a script moves, a mask that opens, an animated length in a stop. A large
//! gradient is made by a worker, and shown when the next frame asks for it again; one whose text is another at each frame was never
//! asked for twice, so none of them was ever shown: the element had no light, or stayed hidden behind a mask that never came, for as
//! long as it moved. It is made at once instead, no finer than a frame has time for, and as fine as it is once it stands still.

use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Default)]
pub(crate) struct Moving {
    of: HashMap<usize, Vec<Layer>>,
    /// The frame that is being drawn; the pixels those that move have in it, and those they had in the last.
    frame: u64,
    asked: u64,
    before: u64,
    /// The dithered ones, by node (`carried`).
    placed: HashMap<usize, Vec<Placed>>,
}

/// A gradient that is dithered by its place on the page (`view.rs`, its key's last part): the raster it has, the one its place asks for,
/// and the frame in which that was last another.
struct Placed {
    place: u32,
    made: String,
    asked: String,
    moved: u64,
}

struct Layer {
    /// Which of its node's: `place`.
    place: u32,
    text: String,
    /// When its text last was another.
    changed: Option<Instant>,
    /// It had changed shortly before that, too.
    again: bool,
    /// What it shows: the name it is tracked by, and its raster's.
    shown: Option<(String, String)>,
}

/// A layer of an element's background, of its mask, or its border's picture.
pub(crate) fn place(layer: usize, mask: bool) -> u32 {
    (layer as u32) << 1 | u32::from(mask)
}
pub(crate) const BORDER: u32 = u32::MAX;

impl Moving {
    /// A gradient that stayed the same so long stands still: its own pixels are made, by a worker. (A script may change it at every
    /// other frame of the window, or at each of its own thirty a second.)
    const STILL: Duration = Duration::from_millis(120);
    /// However many there are, each has so many pixels: what stands for a gradient not made yet always had.
    const LEAST: u64 = 16_000;

    /// The gradient `text` the layer `place` of the node `n` draws in the frame `frame`, `pixels` of them: when it moves, how much
    /// smaller a side it is to be made for all those that move to take `most` pixels together (1: as large as it is).
    pub fn smaller(&mut self, n: usize, place: u32, text: &str, pixels: u64, frame: u64, most: u64) -> Option<f64> {
        let now = Instant::now();
        let of = self.of.entry(n).or_default();
        let Some(layer) = of.iter_mut().find(|l| l.place == place) else {
            of.push(Layer { place, text: text.to_owned(), changed: None, again: false, shown: None });
            return None;
        };
        let lately = layer.changed.is_some_and(|t| now.duration_since(t) < Self::STILL);
        if layer.text != text {
            text.clone_into(&mut layer.text);
            (layer.changed, layer.again) = (Some(now), lately);
        } else if !lately {
            layer.changed = None;
            return None;
        }
        if self.frame != frame {
            (self.frame, self.before, self.asked) = (frame, self.asked, 0);
        }
        self.asked += pixels;
        let all = self.before.max(self.asked);
        let own = (pixels as f64 * (most as f64 / all as f64).min(1.0)).max(Self::LEAST.min(pixels) as f64);
        Some((own / pixels as f64).sqrt())
    }

    /// How many frames after its last move a gradient has the dither of its place.
    const REST: u64 = 8;

    /// The raster the layer `place` of the node `n` goes on showing in the frame `frame` in place of `key`, which is the same gradient, as
    /// large, dithered for where it is now: one that moves keeps the dither it was made with, a level at most, which nobody sees of
    /// what moves. (Made again at each pixel it went, a light of 900 by 900 took all the cores for 6 ms of each frame.) None: `key`.
    pub fn carried(&mut self, n: usize, place: u32, key: &str, frame: u64) -> Option<String> {
        let alike = |a: &str, b: &str| a.rsplit_once('|').map(|k| k.0) == b.rsplit_once('|').map(|k| k.0);
        let of = self.placed.entry(n).or_default();
        let Some(it) = of.iter_mut().find(|p| p.place == place) else {
            of.push(Placed { place, made: key.to_owned(), asked: key.to_owned(), moved: 0 });
            return None;
        };
        if !alike(&it.made, key) {
            (it.made, it.asked, it.moved) = (key.to_owned(), key.to_owned(), 0);
            return None;
        }
        if it.asked != key {
            key.clone_into(&mut it.asked);
            it.moved = frame;
        }
        if it.made == key {
            return None;
        }
        if frame.saturating_sub(it.moved) < Self::REST {
            return Some(it.made.clone());
        }
        key.clone_into(&mut it.made);
        None
    }

    /// Notes what a layer shows. Gives what it showed before, when it is one of many that go by: nothing will show that one again.
    pub fn shows(&mut self, n: usize, place: u32, tracked: &str, raster: &str) -> Option<(String, String)> {
        let layer = self.of.get_mut(&n)?.iter_mut().find(|l| l.place == place)?;
        if layer.shown.as_ref().is_some_and(|(_, r)| r == raster) {
            return None;
        }
        layer.shown.replace((tracked.to_owned(), raster.to_owned())).filter(|(t, _)| layer.again && t != tracked)
    }

    /// The raster a layer showed last, which stands for the one to come.
    pub fn last(&self, n: usize, place: u32) -> Option<&str> {
        self.of.get(&n)?.iter().find(|l| l.place == place)?.shown.as_ref().map(|(_, r)| r.as_str())
    }

    /// The nodes moved: `place` says where each is now, if it still is.
    pub fn remap(&mut self, place: impl Fn(usize) -> Option<usize>) {
        super::remap_in_place(&mut self.of, &place);
        super::remap_in_place(&mut self.placed, place);
    }
}

#[cfg(test)]
mod tests {
    use super::Moving;

    #[test]
    fn one_that_moves_has_what_a_frame_has_time_for() {
        let mut moving = Moving::default();
        // Seen for the first time, and the same again: a worker makes it.
        assert_eq!(moving.smaller(3, 0, "a", 400_000, 1, 100_000), None);
        assert_eq!(moving.smaller(3, 0, "a", 400_000, 2, 100_000), None);
        // Another: a quarter of its pixels, half as many a side. Then two of them share the frame.
        assert_eq!(moving.smaller(3, 0, "b", 400_000, 3, 100_000), Some(0.5));
        assert_eq!(moving.smaller(3, 0, "c", 400_000, 4, 100_000), Some(0.5));
        moving.smaller(5, 0, "a", 400_000, 4, 100_000);
        for frame in 5..8 {
            let text = frame.to_string();
            let sizes = [3, 5].map(|n| moving.smaller(n, 0, &text, 400_000, frame, 100_000).unwrap());
            assert!(frame == 5 || sizes.iter().all(|s| (s * s * 400_000.0 - 50_000.0).abs() < 1.0), "{sizes:?}");
        }
        // As large as it is when there is time, and never less than what stood for it.
        assert_eq!(moving.smaller(3, 1, "a", 90_000, 8, 1 << 20), None);
        assert_eq!(moving.smaller(3, 1, "b", 90_000, 9, 1 << 20), Some(1.0));
        assert!(moving.smaller(3, 1, "c", 90_000, 10, 1).unwrap() > 0.4);
        // Once it has stood still a while, a worker makes it again.
        assert!(moving.smaller(3, 1, "c", 90_000, 11, 1 << 20).is_some());
        std::thread::sleep(Moving::STILL);
        assert_eq!(moving.smaller(3, 1, "c", 90_000, 12, 1 << 20), None);
    }

    #[test]
    fn one_that_goes_elsewhere_keeps_its_dither_until_it_rests() {
        let mut moving = Moving::default();
        let at = |x: u32| format!("light|900x900|900x900|dF{x}.-1.0,3.-1.0");
        assert_eq!(moving.carried(3, 0, &at(1), 1), None);
        assert_eq!(moving.carried(3, 0, &at(1), 2), None);
        for frame in 3..40 {
            assert_eq!(moving.carried(3, 0, &at(frame), u64::from(frame)), Some(at(1)), "{frame}");
        }
        // It stands still: as it was for a few frames, then dithered for where it is, and so it stays.
        assert_eq!(moving.carried(3, 0, &at(39), 39 + Moving::REST - 1), Some(at(1)));
        assert_eq!(moving.carried(3, 0, &at(39), 39 + Moving::REST), None);
        assert_eq!(moving.carried(3, 0, &at(39), 200), None);
        // Another light, or another size of it, is made.
        assert_eq!(moving.carried(3, 0, "light|901x900|901x900|dF4.-1.0,3.-1.0", 201), None);
        moving.remap(|n| (n == 3).then_some(4));
        assert_eq!(moving.carried(4, 0, "light|901x900|901x900|dF5.-1.0,3.-1.0", 202).as_deref(), Some("light|901x900|901x900|dF4.-1.0,3.-1.0"));
    }

    #[test]
    fn those_that_go_by_are_let_go_of_and_the_last_stands() {
        let mut moving = Moving::default();
        let mut gone = Vec::new();
        for (frame, text) in ["a", "b", "c", "d"].into_iter().enumerate() {
            moving.smaller(3, 0, text, 90_000, frame as u64, 1 << 20);
            gone.extend(moving.shows(3, 0, text, &format!("{text} raster")));
            assert_eq!(moving.last(3, 0), Some(&*format!("{text} raster")));
        }
        // (The first two may be a page's two states: one pointed at, and not.)
        assert_eq!(gone, [("b".to_owned(), "b raster".to_owned()), ("c".to_owned(), "c raster".to_owned())]);
        moving.remap(|n| (n == 3).then_some(4));
        assert_eq!((moving.last(3, 0), moving.last(4, 0)), (None, Some("d raster")));
    }
}
