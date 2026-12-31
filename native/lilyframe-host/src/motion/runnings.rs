//! The transitions that run, in their order, found by the node they move or give their events to without a walk over the
//! others: a page's theme changed starts thousands at once (`* { transition: color .2s }`), each asked for by its node
//! several times as it starts and ends.

use super::Running;
use std::collections::HashMap;
use std::ops::{Index, IndexMut};

/// Each at its place, which it keeps until `compact`; a hole where one was taken out.
#[derive(Default)]
pub(super) struct Runnings {
    slots: Vec<Option<Running>>,
    /// Their places, by the node each moves and by its events' (`Running::target`), in their order.
    of: HashMap<usize, Vec<u32>>,
    count: usize,
}

impl Runnings {
    /// How many run.
    pub fn count(&self) -> usize {
        self.count
    }

    /// One past the last place.
    pub fn end(&self) -> usize {
        self.slots.len()
    }

    pub fn get(&self, at: usize) -> Option<&Running> {
        self.slots.get(at)?.as_ref()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Running> {
        self.slots.iter().flatten()
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut Running> {
        self.slots.iter_mut().flatten()
    }

    /// Those that move a node or give it their events, in their order, with their places.
    pub fn of(&self, node: usize) -> impl DoubleEndedIterator<Item = (usize, &Running)> {
        self.of.get(&node).into_iter().flatten().filter_map(|&at| {
            #[cfg(test)]
            tests::LOOKS.set(tests::LOOKS.get() + 1);
            Some((at as usize, self.get(at as usize)?))
        })
    }

    /// The last one pushed.
    pub fn last_mut(&mut self) -> Option<&mut Running> {
        self.slots.last_mut()?.as_mut()
    }

    /// One more, after the others; the places noted before may be others' then.
    pub fn push(&mut self, running: Running) {
        if self.slots.len() > 2 * self.count + 64 {
            self.compact();
        }
        self.count += 1;
        Self::note(&mut self.of, &running, self.slots.len());
        self.slots.push(Some(running));
    }

    fn note(of: &mut HashMap<usize, Vec<u32>>, running: &Running, at: usize) {
        of.entry(running.node).or_default().push(at as u32);
        if running.target != running.node {
            of.entry(running.target).or_default().push(at as u32);
        }
    }

    /// Takes one out; the others keep their places.
    pub fn remove(&mut self, at: usize) -> Running {
        let running = self.slots[at].take().expect("one runs there");
        self.count -= 1;
        for node in [running.node, running.target] {
            if let Some(places) = self.of.get_mut(&node) {
                if let Ok(i) = places.binary_search(&(at as u32)) {
                    places.remove(i);
                }
                if places.is_empty() {
                    self.of.remove(&node);
                }
            }
        }
        running
    }

    /// Keeps those `keep` says, which may give them other nodes.
    pub fn retain_mut(&mut self, mut keep: impl FnMut(&mut Running) -> bool) {
        self.slots.retain_mut(|slot| slot.as_mut().is_some_and(&mut keep));
        self.index();
    }

    /// Takes the holes out: each one's place may be another then.
    pub fn compact(&mut self) {
        if self.count == 0 {
            // (Nothing kept at rest.)
            *self = Self::default();
        } else if self.count < self.slots.len() {
            self.slots.retain(Option::is_some);
            self.index();
        }
    }

    fn index(&mut self) {
        self.count = self.slots.len();
        self.of.clear();
        for (at, running) in self.slots.iter().enumerate() {
            Self::note(&mut self.of, running.as_ref().expect("no hole is left"), at);
        }
    }
}

impl Index<usize> for Runnings {
    type Output = Running;

    fn index(&self, at: usize) -> &Running {
        self.slots[at].as_ref().expect("one runs there")
    }
}

impl IndexMut<usize> for Runnings {
    fn index_mut(&mut self, at: usize) -> &mut Running {
        self.slots[at].as_mut().expect("one runs there")
    }
}

#[cfg(test)]
mod tests {
    use crate::draw::{DrawList, Rect};
    use crate::test_host::FakeHost;
    use crate::{Pointer, PointerKind};
    use std::cell::Cell;

    thread_local! {
        /// The transitions looked at to find those of a node.
        pub static LOOKS: Cell<usize> = const { Cell::new(0) };
    }

    /// Every row's colours change at once, moved by the host and by declarations: each finds its own transitions, not all
    /// there are (8,000 elements of two colours took 49 s to start in a debug build, 23 times what 2,000 did), and their
    /// events come element by element, in the page's order.
    #[test]
    fn many_transitions_that_start_and_end_at_once_look_for_their_own() {
        let looks = |rows: usize| {
            let dir = std::env::temp_dir().join(format!("lfh-many-{rows}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            // (No scroll bar: the one of a page this tall fades a second after it opened, by the real clock, while this is read.)
            let css = "html { overflow: hidden } body { margin: 0; height: 300px } p { margin: 0; height: 1px; transition: all .1s linear } body:hover p { color: red; background: blue; filter: blur(1px) }";
            let body: String = (0..rows).map(|i| format!("<p>{i}</p>")).collect();
            std::fs::write(dir.join("index.html"), format!("<!DOCTYPE html><style>{css}</style>{body}")).unwrap();
            let mut view = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap().view;
            std::fs::remove_dir_all(&dir).ok();
            view.motion_virtual_clock = true;
            let (mut host, mut list) = (FakeHost::default(), DrawList::new());
            let mut frame = |view: &mut crate::view::View, host: &mut FakeHost| {
                list.clear();
                view.frame(host, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).unwrap();
            };
            frame(&mut view, &mut host);
            LOOKS.set(0);
            view.pointer(&mut host, Pointer { kind: PointerKind::Move, x: 10.0, y: 10.0, button: 0, notches: 0.0, shift: false });
            for _ in 0..12 {
                frame(&mut view, &mut host);
            }
            let events = view.take_css_events();
            assert!(!view.animating(), "{}", view.animating_why());
            for kind in ["transitionrun", "transitionstart", "transitionend"] {
                let of: Vec<(usize, &str)> = events.iter().filter(|e| e.kind == kind).map(|e| (e.target, &*e.name)).collect();
                assert_eq!(of.len(), 3 * rows, "{kind}");
                for name in ["color", "background-color", "filter"] {
                    let targets: Vec<usize> = of.iter().filter(|e| e.1 == name).map(|e| e.0).collect();
                    assert!(targets.len() == rows && targets.is_sorted(), "{kind} of {name}: {} of {rows}", targets.len());
                }
            }
            LOOKS.get()
        };
        let (few, many) = (looks(50), looks(400));
        assert!(few > 0 && many <= 9 * few, "{few} looks for 50 rows, {many} for 400");
    }
}
