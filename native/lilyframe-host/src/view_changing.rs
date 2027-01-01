//! A box whose picture changes: an img given another src, a background given another photograph. The new one is opened by a worker,
//! and drawn a few frames later. Until then the box drew nothing, a flash of what is under it at each change; it goes on showing the
//! one before, as a browser does (HTML's current request, which its pending request replaces once it is there).
//!
//! A page may change it again before the new one came, at each frame of a film: each that was being opened is shown as it comes, the
//! newest there first. (The one before alone would have stayed for as long as they went by.)

use super::{Host, View};
use std::collections::HashMap;

/// How many of those a box no longer wants are waited for: as many as may be opened at once, and one.
const COMING: usize = 3;

#[derive(Default)]
pub(crate) struct Changing {
    of: HashMap<usize, Vec<Layer>>,
    /// What is painted stands for one to come: nothing is noted of it.
    pub(crate) standing: bool,
}

/// A layer of a box (`moving::place`): the addresses of the picture it asks for, of the one it shows, and of those asked for since
/// then and being opened, the oldest first.
struct Layer {
    place: u32,
    wanted: String,
    shown: Option<String>,
    coming: Vec<String>,
}

impl Changing {
    /// The picture the layer asks for in this frame.
    pub fn wants(&mut self, n: usize, place: u32, address: &str) {
        let of = self.of.entry(n).or_default();
        let Some(layer) = of.iter_mut().find(|l| l.place == place) else {
            of.push(Layer { place, wanted: address.to_owned(), shown: None, coming: Vec::new() });
            return;
        };
        if layer.wanted == address {
            return;
        }
        let before = std::mem::replace(&mut layer.wanted, address.to_owned());
        layer.coming.retain(|a| a != address);
        // (When as many are waited for already, it was not begun: theirs are the places.)
        if layer.shown.as_deref() != Some(&*before) && layer.coming.len() < COMING {
            layer.coming.push(before);
        }
    }

    /// It is drawn: nothing stands for it, and those before it are waited for no more.
    pub fn shows(&mut self, n: usize, place: u32) {
        if let Some(layer) = self.layer(n, place) {
            if layer.shown.as_deref() != Some(&*layer.wanted) {
                layer.shown = Some(layer.wanted.clone());
            }
            layer.coming.clear();
        }
    }

    /// It will not come (no picture, or no room for it): the one before is not shown in its place.
    pub fn fails(&mut self, n: usize, place: u32) {
        if let Some(layer) = self.layer(n, place) {
            (layer.shown, layer.coming) = (None, Vec::new());
        }
    }

    /// What the layer shows until the picture it wants is there: the newest it was given meanwhile that is, else the one before.
    /// `there`: whether a picture can be drawn now; None for one that is not being opened either.
    pub fn stands(&mut self, n: usize, place: u32, mut there: impl FnMut(&str) -> Option<bool>) -> Option<String> {
        let layer = self.layer(n, place)?;
        let mut newest = None;
        layer.coming.retain(|address| match there(address) {
            Some(true) => {
                newest = Some(address.clone());
                true
            }
            Some(false) => true,
            None => false,
        });
        if let Some(newest) = newest {
            let at = layer.coming.iter().position(|a| *a == newest)?;
            layer.coming.drain(..=at);
            layer.shown = Some(newest);
        } else if layer.shown.as_deref().is_some_and(|a| there(a) != Some(true)) {
            layer.shown = None;
        }
        layer.shown.clone()
    }

    fn layer(&mut self, n: usize, place: u32) -> Option<&mut Layer> {
        self.of.get_mut(&n)?.iter_mut().find(|l| l.place == place)
    }

    /// The nodes moved: `place` says where each is now, if it still is.
    pub fn remap(&mut self, place: impl Fn(usize) -> Option<usize>) {
        super::remap_in_place(&mut self.of, place);
    }
}

impl View {
    /// The boxes that have no picture any more (a src taken away, a background of none) show none: one given later stands for itself.
    pub(crate) fn forget_bare_boxes(&mut self) {
        let nodes = &self.page.nodes;
        self.changing.of.retain(|&n, _| nodes.get(n).is_some_and(|node| node.image.is_some() || node.background.is_some() || node.mask.is_some()));
    }

    /// The picture the layer `place` of `n` shows until the one it wants is there.
    pub(crate) fn stand_in(&mut self, host: &mut dyn Host, n: usize, place: u32) -> Option<String> {
        self.changing.stands(n, place, |address| host.image_there(address))
    }
}

#[cfg(test)]
mod tests {
    use super::Changing;

    #[test]
    fn a_box_shows_the_newest_picture_that_came_until_the_one_it_wants_does() {
        let mut changing = Changing::default();
        let stands = |changing: &mut Changing, there: &[&str], coming: &[&str]| {
            changing.stands(1, 0, |a| if there.contains(&a) { Some(true) } else { coming.contains(&a).then_some(false) })
        };
        changing.wants(1, 0, "a");
        assert_eq!(stands(&mut changing, &[], &["a"]), None, "nothing before the first");
        changing.shows(1, 0);
        // Another at each frame: the one before, then each as it comes, never an older one again.
        changing.wants(1, 0, "b");
        assert_eq!(stands(&mut changing, &["a"], &["b"]).as_deref(), Some("a"));
        changing.wants(1, 0, "c");
        changing.wants(1, 0, "d");
        assert_eq!(stands(&mut changing, &["a"], &["b", "c", "d"]).as_deref(), Some("a"));
        changing.wants(1, 0, "e");
        assert_eq!(stands(&mut changing, &["a", "b", "c"], &["d", "e"]).as_deref(), Some("c"));
        changing.wants(1, 0, "f");
        assert_eq!(stands(&mut changing, &["a", "b", "c"], &["d", "e", "f"]).as_deref(), Some("c"));
        changing.shows(1, 0);
        changing.wants(1, 0, "g");
        assert_eq!(stands(&mut changing, &["d", "f"], &["g"]).as_deref(), Some("f"), "those before what was wanted and came are over");
        // One that fails: nothing, and nothing of before for the one after it.
        changing.fails(1, 0);
        changing.wants(1, 0, "h");
        assert_eq!(stands(&mut changing, &["f"], &["h"]), None);
    }

    #[test]
    fn what_was_never_begun_is_not_waited_for_and_what_was_let_go_of_is_not_shown() {
        let mut changing = Changing::default();
        changing.wants(1, 0, "a");
        changing.shows(1, 0);
        for address in ["b", "c", "d", "e", "f", "g"] {
            changing.wants(1, 0, address);
            // (Two are opened at once, and take long.)
            let shown = changing.stands(1, 0, |a| match a {
                "a" => Some(true),
                "b" | "c" => Some(false),
                _ => None,
            });
            assert_eq!(shown.as_deref(), Some("a"));
        }
        assert_eq!(changing.of[&1][0].coming, ["b", "c"], "the others have no worker");
        assert_eq!(changing.stands(1, 0, |_| None), None, "its texture is gone");
        // Another layer of the box, another box: their own.
        changing.wants(1, 2, "z");
        changing.wants(2, 0, "z");
        assert_eq!((changing.stands(1, 2, |_| Some(true)), changing.stands(2, 0, |_| Some(true))), (None, None));
        changing.remap(|n| (n == 2).then_some(7));
        assert_eq!(changing.of.keys().collect::<Vec<_>>(), [&7]);
    }
}
