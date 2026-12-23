//! The stack of open elements, and the list of active formatting elements beside it, each question the algorithms ask
//! of them answered without a walk: a hostile page has a million open elements and asks at each tag.
//!
//! An element on the stack knows the nearest element of its name under it, and the nearest limit of each kind at or under
//! it (`names::LIMITS`: a scope's boundary, a special element, an element that says the insertion mode…). "Has a `p` in
//! button scope" compares two places: the last `p`'s and the last boundary's. Taking an element out of the middle, or
//! putting one in, places those above it again; that is counted (`Stack::moved`), for the tree builder to bound.

use crate::names::*;

#[derive(Clone, Copy)]
pub(crate) struct Open<N> {
    pub node: N,
    pub name: Name,
    pub facts: u32,
    /// Its entry in the list of formatting elements (`Formatting`), or NONE.
    pub entry: u32,
    /// The place, from 1, of the element of its name under it (0: none).
    under: u32,
    limits: [u32; LIMITS],
}

pub(crate) const NONE: u32 = u32::MAX;

pub(crate) struct Stack<N> {
    open: Vec<Open<N>>,
    /// The place, from 1, of the last open element of each name: HTML's at twice its number, a foreign one after it.
    last: Vec<u32>,
}

fn slot(name: Name, facts: u32) -> usize {
    name.0 as usize * 2 + usize::from(facts & FOREIGN != 0)
}

impl<N: Copy + Eq> Stack<N> {
    pub fn new() -> Stack<N> {
        Stack { open: Vec::with_capacity(32), last: vec![0; KNOWN.len() * 2] }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.open.len()
    }

    #[inline]
    pub fn get(&self, at: usize) -> Option<&Open<N>> {
        self.open.get(at)
    }

    #[inline]
    pub fn top(&self) -> Option<&Open<N>> {
        self.open.last()
    }

    /// What is known of the current node (0 without one).
    #[inline]
    pub fn facts(&self) -> u32 {
        self.open.last().map_or(0, |o| o.facts)
    }

    /// Whether the current node is the HTML element `name`.
    #[inline]
    pub fn is_top(&self, name: Name) -> bool {
        self.open.last().is_some_and(|o| o.name == name && o.facts & IS_HTML != 0)
    }

    #[inline]
    pub fn push(&mut self, node: N, name: Name, facts: u32, entry: u32) {
        let at = self.open.len() as u32;
        let mut limits = self.open.last().map_or([0; LIMITS], |o| o.limits);
        for (kind, limit) in limits.iter_mut().enumerate() {
            if facts >> kind & 1 != 0 {
                *limit = at;
            }
        }
        let slot = slot(name, facts);
        if slot >= self.last.len() {
            self.last.resize(slot + 2, 0);
        }
        let under = std::mem::replace(&mut self.last[slot], at + 1);
        self.open.push(Open { node, name, facts, entry, under, limits });
    }

    #[inline]
    pub fn pop(&mut self) -> Option<Open<N>> {
        let o = self.open.pop()?;
        self.last[slot(o.name, o.facts)] = o.under;
        Some(o)
    }

    /// The place, from 1, of the last open HTML element `name` (0: none).
    #[inline]
    pub fn last(&self, name: Name) -> usize {
        self.last.get(name.0 as usize * 2).map_or(0, |&at| at as usize)
    }

    /// The same of a foreign element.
    #[inline]
    pub fn last_foreign(&self, name: Name) -> usize {
        self.last.get(name.0 as usize * 2 + 1).map_or(0, |&at| at as usize)
    }

    /// The place, from 0, of the last limit of a kind.
    #[inline]
    pub fn limit(&self, kind: usize) -> usize {
        self.open.last().map_or(0, |o| o.limits[kind] as usize)
    }

    /// Whether an HTML element `name` is in the scope of a kind of limit.
    #[inline]
    pub fn has(&self, name: Name, kind: usize) -> bool {
        self.last(name) > self.limit(kind)
    }

    /// The place, from 0, of the element `node` whose name is `name`: the last of that name, or one under it.
    pub fn find(&self, node: N, name: Name) -> Option<usize> {
        let mut at = self.last(name);
        while at > 0 {
            if self.open[at - 1].node == node {
                return Some(at - 1);
            }
            at = self.open[at - 1].under as usize;
        }
        None
    }

    pub fn entry_of(&mut self, at: usize, entry: u32) {
        if let Some(o) = self.open.get_mut(at) {
            o.entry = entry;
        }
    }

    /// The elements from `at` up, taken off.
    pub fn split_off(&mut self, at: usize) -> Vec<Open<N>> {
        let mut above = Vec::with_capacity(self.open.len().saturating_sub(at));
        while self.open.len() > at {
            above.extend(self.pop());
        }
        above.reverse();
        above
    }
}

/// An element of the list of active formatting elements.
pub(crate) struct Entry<N, V> {
    pub node: N,
    pub name: Name,
    /// The place, from 0, of its element on the stack; NONE once it is closed.
    pub at: u32,
    /// Its name and attributes, whatever their order: two entries alike have the same.
    alike: u64,
    /// What it takes to make the element again.
    pub made_of: V,
}

/// How many formatting elements are kept after the last marker. Chromium keeps them all, but three alike (HTML's
/// "Noah's Ark" clause): only a page that leaves hundreds of formatting elements open, each unlike the others, has more,
/// and it loses that the first of them is opened again in the blocks after the one it was closed in. Each formatting tag
/// looks through this many at most.
pub(crate) const MOST_FORMATTING: usize = 256;

const MARKER: u32 = u32::MAX;

/// The list of active formatting elements: the entries by number, their order apart, so that an element on the stack
/// can name its entry.
pub(crate) struct Formatting<N, V> {
    entries: Vec<Option<Entry<N, V>>>,
    free: Vec<u32>,
    order: Vec<u32>,
    /// Where the markers are in `order`.
    markers: Vec<u32>,
}

impl<N, V> Formatting<N, V> {
    pub fn new() -> Self {
        Formatting { entries: Vec::new(), free: Vec::new(), order: Vec::new(), markers: Vec::new() }
    }

    pub fn mark(&mut self) {
        self.markers.push(self.order.len() as u32);
        self.order.push(MARKER);
    }

    /// The first place after the last marker.
    fn start(&self) -> usize {
        self.markers.last().map_or(0, |&m| m as usize + 1)
    }

    /// The entries up to the last marker, and it, taken off; each closed (`entry_of`) by the caller's stack.
    pub fn clear_to_marker(&mut self, mut dropped: impl FnMut(u32)) {
        let start = self.start();
        while self.order.len() > start {
            if let Some(entry) = self.order.pop() {
                if let Some(e) = self.drop_entry(entry) {
                    dropped(e.at);
                }
            }
        }
        if self.markers.pop().is_some() {
            self.order.pop();
        }
    }

    fn drop_entry(&mut self, entry: u32) -> Option<Entry<N, V>> {
        let e = self.entries.get_mut(entry as usize)?.take();
        self.free.push(entry);
        e
    }

    #[inline]
    pub fn entry(&self, entry: u32) -> Option<&Entry<N, V>> {
        self.entries.get(entry as usize)?.as_ref()
    }

    #[inline]
    pub fn entry_mut(&mut self, entry: u32) -> Option<&mut Entry<N, V>> {
        self.entries.get_mut(entry as usize)?.as_mut()
    }

    #[inline]
    pub fn closed(&mut self, entry: u32) {
        if let Some(e) = self.entry_mut(entry) {
            e.at = NONE;
        }
    }

    /// Whether the last entry is of an element that is no longer open: there are some to make again.
    #[inline]
    pub fn has_closed(&self) -> bool {
        match self.order.last() {
            Some(&last) if last != MARKER => self.entry(last).is_some_and(|e| e.at == NONE),
            _ => false,
        }
    }

    /// The place in the list of the first of the closed entries its end is made of.
    pub fn first_closed(&self) -> usize {
        let start = self.start();
        let mut at = self.order.len();
        while at > start && self.entry(self.order[at - 1]).is_some_and(|e| e.at == NONE) {
            at -= 1;
        }
        at
    }

    pub fn at(&self, place: usize) -> Option<u32> {
        self.order.get(place).copied().filter(|&e| e != MARKER)
    }

    /// The last entry of this name after the last marker, and its place.
    pub fn last_of(&self, name: Name) -> Option<(usize, u32)> {
        let start = self.start();
        (start..self.order.len()).rev().map(|place| (place, self.order[place])).find(|&(_, e)| self.entry(e).is_some_and(|e| e.name == name))
    }

    pub fn place_of(&self, entry: u32) -> Option<usize> {
        let start = self.start();
        (start..self.order.len()).rev().find(|&place| self.order[place] == entry)
    }

    /// Takes the entry at `place` out of the list.
    pub fn remove(&mut self, place: usize) -> Option<Entry<N, V>> {
        let entry = self.order.remove(place);
        self.drop_entry(entry)
    }

    /// The entries from `place` on, all closed, given up.
    pub fn give_up(&mut self, place: usize) {
        while self.order.len() > place.max(self.start()) {
            if let Some(entry) = self.order.pop() {
                self.drop_entry(entry);
            }
        }
    }

    /// Moves an entry of the list from a place to another (counted once it is out of the first).
    pub fn reorder(&mut self, from: usize, to: usize) {
        let entry = self.order.remove(from);
        self.order.insert(to.min(self.order.len()), entry);
    }

    /// Adds an open element: its entry, and the stack's place of one it put out of the list (the first of three alike,
    /// or the first of too many).
    pub fn push(&mut self, node: N, name: Name, at: usize, alike: Option<u64>, made_of: V) -> (u32, Option<u32>) {
        let start = self.start();
        let mut out = None;
        // (An `a` closes the one before it: there are never two.)
        if let Some(alike) = alike {
            let (mut first, mut count) = (0, 0);
            for place in start..self.order.len() {
                if self.entry(self.order[place]).is_some_and(|e| e.alike == alike) {
                    if count == 0 {
                        first = place;
                    }
                    count += 1;
                }
            }
            if count >= 3 {
                out = self.remove(first);
            }
        }
        if out.is_none() && self.order.len() - start >= MOST_FORMATTING {
            out = self.remove(start);
        }
        let entry = Entry { node, name, at: at as u32, alike: alike.unwrap_or(0), made_of };
        let number = match self.free.pop() {
            Some(n) => {
                self.entries[n as usize] = Some(entry);
                n
            }
            None => {
                self.entries.push(Some(entry));
                self.entries.len() as u32 - 1
            }
        };
        self.order.push(number);
        (number, out.map(|e| e.at).filter(|&at| at != NONE))
    }
}

/// What two alike formatting tags have the same, and no two others but by chance (one in 2^64): the hash of the name and
/// of each attribute added up, as their order does not count.
pub(crate) fn alike(tag: &crate::Tag) -> u64 {
    fn hash(mut h: u64, text: &str) -> u64 {
        let mut chunks = text.as_bytes().chunks_exact(8);
        let step = |h: u64, w: u64| (h.rotate_left(23) ^ w).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        for c in &mut chunks {
            h = step(h, c.first_chunk::<8>().map_or(0, |c| u64::from_le_bytes(*c)));
        }
        let mut rest = 0u64;
        for &b in chunks.remainder() {
            rest = rest << 8 | b as u64;
        }
        let h = step(step(h, rest), text.len() as u64);
        h ^ h >> 29
    }
    let mut sum = hash(1, tag.name());
    for (name, value) in tag.attributes() {
        sum = sum.wrapping_add(hash(hash(2, name), value).wrapping_mul(0xD6E8_FEB8_6659_FD93));
    }
    sum
}
