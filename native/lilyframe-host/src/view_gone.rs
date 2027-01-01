//! The pictures a page no longer shows, which its host still holds: those of the elements that went, and those elements asked for
//! before they asked for another. Neither is drawn again by the node that had it, so no node gives it back: a page that made its
//! elements again at each frame held 900 MB before the memory budget took them, and one in an application, whose gradient
//! changed at each frame, a gigabyte of gradients made and never looked at.

use std::collections::{HashMap, HashSet};

/// Rasters no node is known to show. They stay a while: an interface that makes its elements again at each change shows the same
/// icons in its next frame, and they are not made again.
#[derive(Default)]
pub(crate) struct Gone {
    /// By the raster's mark (`mark`).
    all: HashMap<u64, Raster>,
    pixels: u64,
}

struct Raster {
    name: String,
    pixels: u64,
    frame: u64,
}

/// What a raster is known by: its name holds a whole svg's text, which is read once, when it is first shown.
pub(crate) fn mark(name: &str) -> u64 {
    std::hash::BuildHasher::hash_one(&std::hash::BuildHasherDefault::<std::hash::DefaultHasher>::default(), name)
}

impl Gone {
    /// The most pixels they hold together (16 MB); past them the oldest go first.
    pub const MOST_PIXELS: u64 = 4 << 20;
    /// How many frames one stays (about 3 s at 60 frames a second), as a shadow does.
    pub const FRAMES: u64 = 180;

    /// The raster `name` of an element that went after the frame `frame`.
    pub fn add(&mut self, mark: u64, name: String, pixels: u64, frame: u64) {
        let before = self.all.insert(mark, Raster { name, pixels, frame });
        self.pixels = self.pixels + pixels - before.map_or(0, |b| b.pixels);
    }

    #[cfg(test)]
    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    /// All of them, for another to give back.
    pub fn take(&mut self) -> Vec<(u64, String, u64)> {
        self.pixels = 0;
        std::mem::take(&mut self.all).into_iter().map(|(mark, r)| (mark, r.name, r.pixels)).collect()
    }

    /// Those to give back as a frame begins, `now` being the number of the last one: the ones gone for long, and the oldest while they
    /// are too many, but none before a frame was drawn without it. `shown`: the marks of what the nodes show.
    pub fn past(&mut self, now: u64, shown: impl FnOnce() -> HashSet<u64>) -> Vec<String> {
        let drawn_since = |r: &Raster| r.frame < now;
        if !self.all.values().any(|r| drawn_since(r) && (r.frame + Self::FRAMES < now || self.pixels > Self::MOST_PIXELS)) {
            return Vec::new();
        }
        let shown = shown();
        let mut old: Vec<(u64, u64)> = self.all.iter().filter(|(_, r)| drawn_since(r)).map(|(&mark, r)| (r.frame, mark)).collect();
        old.sort_unstable();
        let mut past = Vec::new();
        for (frame, mark) in old {
            // (One shown again is its node's.)
            let again = shown.contains(&mark);
            if !again && frame + Self::FRAMES >= now && self.pixels <= Self::MOST_PIXELS {
                continue;
            }
            if let Some(r) = self.all.remove(&mark) {
                self.pixels -= r.pixels;
                if !again {
                    past.push(r.name);
                }
            }
        }
        past
    }
}

/// The large gradients the nodes wait for, which workers make: one a node asks for no more, having asked for another, is given up.
#[derive(Default)]
pub(crate) struct Waited {
    of: HashMap<usize, Waiting>,
    /// The nodes drawn in the last frame that waited for one.
    drawn: Vec<usize>,
    /// What nodes that went waited for.
    orphans: Vec<String>,
}

#[derive(Default)]
struct Waiting {
    frame: u64,
    now: Vec<String>,
    before: Vec<String>,
}

impl Waited {
    /// The node `n`, drawn in the frame `frame`, waits for `key`; None: it has all it asks for.
    pub fn ask(&mut self, n: usize, key: Option<&str>, frame: u64) {
        if key.is_none() && !self.of.contains_key(&n) {
            return;
        }
        let of = self.of.entry(n).or_default();
        if of.frame != frame || of.now.is_empty() && of.before.is_empty() {
            of.frame = frame;
            of.before.append(&mut of.now);
            self.drawn.push(n);
        }
        if let Some(key) = key.filter(|key| !of.now.iter().any(|k| k == key)) {
            of.now.push(key.to_owned());
        }
    }

    /// Those the nodes of the last frame asked for before it, and not in it.
    pub fn given_up(&mut self) -> Vec<String> {
        let mut up = std::mem::take(&mut self.orphans);
        for n in std::mem::take(&mut self.drawn) {
            let Some(of) = self.of.get_mut(&n) else { continue };
            let now = &of.now;
            up.extend(of.before.drain(..).filter(|key| !now.contains(key)));
            if of.now.is_empty() {
                self.of.remove(&n);
            }
        }
        // (Two nodes of one gradient: the other may wait for it still.)
        up.retain(|key| !self.of.values().any(|of| of.now.contains(key)));
        up
    }

    /// The nodes moved: `place` says where each is now, if it still is. What those that went waited for is given up.
    pub fn remap(&mut self, place: impl Fn(usize) -> Option<usize>) {
        self.drawn.clear();
        for (n, mut of) in std::mem::take(&mut self.of) {
            let Some(p) = place(n) else {
                self.orphans.append(&mut of.now);
                self.orphans.append(&mut of.before);
                continue;
            };
            if !of.before.is_empty() {
                self.drawn.push(p);
            }
            self.of.insert(p, of);
        }
    }

    /// All that was waited for given up: the nodes are others.
    pub fn given_back(mut self) -> Waited {
        self.remap(|_| None);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::{Gone, Waited, mark};

    fn gone(all: &mut Gone, name: &str, pixels: u64, frame: u64) {
        all.add(mark(name), name.to_owned(), pixels, frame);
    }

    #[test]
    fn what_went_stays_for_the_frame_that_may_show_it_again() {
        let mut all = Gone::default();
        gone(&mut all, "icon", 400, 7);
        // (No frame was drawn since.)
        assert!(all.past(7, || panic!("nothing to look for")).is_empty());
        assert!(all.past(7 + Gone::FRAMES, || panic!("nothing to look for")).is_empty());
        assert_eq!(all.past(8 + Gone::FRAMES, || [mark("another")].into()), ["icon"]);
        assert!(all.is_empty());
        // Shown again by an element made since: that one gives it back.
        gone(&mut all, "icon", 400, 7);
        assert!(all.past(8 + Gone::FRAMES, || [mark("icon")].into()).is_empty() && all.is_empty());
    }

    #[test]
    fn many_pixels_go_the_oldest_first() {
        let mut all = Gone::default();
        for frame in 0..1000 {
            gone(&mut all, &format!("gradient {frame}"), Gone::MOST_PIXELS / 4, frame);
            // (The same one twice is one.)
            gone(&mut all, &format!("gradient {frame}"), Gone::MOST_PIXELS / 4, frame);
            let past = all.past(frame, Default::default);
            assert!(past.len() <= 1 && (frame < 4 || past == [format!("gradient {}", frame - 4)]), "frame {frame}: {past:?}");
        }
        assert_eq!(all.pixels, Gone::MOST_PIXELS);
    }

    #[test]
    fn a_node_gives_up_the_gradient_it_asks_for_no_more() {
        let mut waited = Waited::default();
        waited.ask(3, None, 1);
        assert!(waited.given_up().is_empty());
        // Two of them, asked for again at each frame: kept.
        for frame in 1..5 {
            waited.ask(3, Some("a"), frame);
            waited.ask(3, Some("b"), frame);
            waited.ask(9, Some("a"), frame);
            assert!(waited.given_up().is_empty(), "frame {frame}");
        }
        // Another in the place of one; the other node waits for the first still.
        waited.ask(3, Some("c"), 5);
        waited.ask(3, Some("b"), 5);
        assert!(waited.given_up().is_empty());
        waited.ask(9, Some("d"), 6);
        assert!(waited.given_up() == ["a"]);
        // It has what it asked for.
        waited.ask(3, None, 7);
        let mut up = waited.given_up();
        up.sort_unstable();
        assert_eq!(up, ["b", "c"]);
        // Frames that draw it not give up nothing; gone, it waits no more.
        assert!(waited.given_up().is_empty());
        waited.remap(|n| (n != 9).then_some(n));
        assert_eq!(waited.given_up(), ["d"]);
        assert!(waited.of.is_empty());
    }
}
