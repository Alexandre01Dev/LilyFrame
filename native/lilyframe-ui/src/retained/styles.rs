//! The arena's styles, one per slot, each distinct value kept once.
//!
//! A page's nodes share few styles: the Wikipedia article of the corpus has 26,913 nodes and 1,707 distinct styles, so
//! a style per slot (840 B) held 22.6 MB where the distinct ones and an index per slot hold 1.5 MB. Read by index as
//! the slice of styles it replaces; written whole (`push`, `set`), never in place.
//!
//! A style's last slot moving away does not free it at once: it stays findable until the batch ends (`settle`), so a
//! rollback finds every style it puts back and allocates nothing. Every id has room reserved in the release and free
//! lists when it is made, so a steady state (styles going and coming back) allocates nothing either.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use super::{RetainedError, Style};
use crate::flex;

const NONE: u32 = u32::MAX;

#[derive(Clone, Debug, Default)]
pub(crate) struct StyleTable {
    /// Each slot's style: an index into `unique`.
    ids: Vec<u32>,
    unique: Vec<Style>,
    /// Slots using each distinct style.
    counts: Vec<u32>,
    /// The next distinct style of the same key, or `NONE`.
    next: Vec<u32>,
    /// The first distinct style of each key (a fingerprint; equal keys are told apart by `==`).
    heads: HashMap<u64, u32>,
    /// Styles no slot uses, out of their chains, to be made again.
    free: Vec<u32>,
    /// Styles whose last slot left during this batch: still findable until `settle`. Each id once, however often it is
    /// released in the batch (`queued`).
    released: Vec<u32>,
    /// Whether each distinct style waits in `released`. A style released, taken again and released again in one batch
    /// (A, B, A, B on one slot) was pushed there twice, and `settle` freed it twice: two new styles then shared its id,
    /// and a node read another's style (audit of 2026-11-25, E2).
    queued: Vec<bool>,
}

fn failed<E>(_: E) -> RetainedError {
    RetainedError::AllocationFailed
}

/// A fingerprint of the fields that tell most styles apart; styles with equal fingerprints are compared whole.
fn key(style: &Style) -> u64 {
    fn length(state: &mut impl Hasher, l: &flex::Length) {
        std::mem::discriminant(l).hash(state);
        match *l {
            flex::Length::Points(v) | flex::Length::Percent(v) => v.to_bits().hash(state),
            flex::Length::Calc { px, percent, .. } => (px.to_bits(), percent.to_bits()).hash(state),
            _ => {}
        }
    }
    fn edges(state: &mut impl Hasher, e: &flex::EdgeLengths) {
        for l in [&e.left, &e.top, &e.right, &e.bottom] {
            length(state, l);
        }
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (
        style.rgba,
        style.border_rgba,
        style.text_rgba,
        style.content,
        style.z_index,
        style.focus,
    )
        .hash(&mut h);
    (
        style.access,
        style.pointer,
        style.cursor,
        style.user_select,
        style.line_break,
    )
        .hash(&mut h);
    if let Some(text) = &style.text {
        (
            text.font,
            text.start,
            text.length,
            text.style.font_size.to_bits(),
        )
            .hash(&mut h);
    }
    let l = &style.layout;
    std::mem::discriminant(&l.display).hash(&mut h);
    std::mem::discriminant(&l.position).hash(&mut h);
    (l.inline, l.order, l.grow.to_bits(), l.shrink.to_bits()).hash(&mut h);
    for len in [&l.width, &l.height, &l.basis, &l.min_width, &l.max_width] {
        length(&mut h, len);
    }
    edges(&mut h, &l.margin);
    edges(&mut h, &l.padding);
    h.finish()
}

impl StyleTable {
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.ids.len()
    }

    pub(crate) fn get(&self, index: usize) -> Option<&Style> {
        self.ids.get(index).map(|&id| &self.unique[id as usize])
    }

    /// Every slot's style, in slot order.
    #[cfg(test)]
    pub(crate) fn iter(&self) -> impl Iterator<Item = &Style> {
        self.iter_from(0)
    }

    /// The styles of the slots from `start` on.
    pub(crate) fn iter_from(&self, start: usize) -> impl Iterator<Item = &Style> {
        self.ids[start.min(self.ids.len())..]
            .iter()
            .map(|&id| &self.unique[id as usize])
    }

    /// Room for `additional` more slots.
    pub(crate) fn try_reserve(&mut self, additional: usize) -> Result<(), RetainedError> {
        self.ids.try_reserve(additional).map_err(failed)
    }

    /// Gives back what the slots' growth by doubling left unused, as the arena's other stores do.
    pub(crate) fn spare(&mut self, reserved: usize) {
        super::spare(&mut self.ids, reserved);
    }

    pub(crate) fn push(&mut self, style: Style) -> Result<(), RetainedError> {
        self.ids.try_reserve(1).map_err(failed)?;
        let id = self.intern(style)?;
        self.ids.push(id);
        Ok(())
    }

    /// The slot's style replaced (a restyle).
    pub(crate) fn set(&mut self, index: usize, style: Style) -> Result<(), RetainedError> {
        let old = self.ids[index];
        if self.unique[old as usize] == style {
            return Ok(());
        }
        let id = self.intern(style)?;
        self.ids[index] = id;
        self.release(old);
        Ok(())
    }

    /// A rollback's `set`: the style it puts back was released this batch at the latest, so it is found, and nothing
    /// allocates.
    pub(crate) fn restore(&mut self, index: usize, style: Style) {
        let old = self.ids[index];
        if self.unique[old as usize] == style {
            return;
        }
        let id = match self.find(&style, key(&style)) {
            Some(id) => {
                self.counts[id as usize] += 1;
                id
            }
            // Not expected (see the module); a rollback must still complete.
            None => self
                .intern(style)
                .expect("a rolled-back style must still be in the table"),
        };
        self.ids[index] = id;
        self.release(old);
    }

    /// The slots from `len` on removed.
    pub(crate) fn truncate(&mut self, len: usize) {
        while self.ids.len() > len {
            let id = self.ids.pop().unwrap_or(NONE);
            if id != NONE {
                self.release(id);
            }
        }
    }

    /// The batch is over (committed or rolled back): the styles no slot uses any more leave their chains for reuse.
    pub(crate) fn settle(&mut self) {
        while let Some(id) = self.released.pop() {
            self.queued[id as usize] = false;
            if self.counts[id as usize] != 0 {
                continue;
            }
            self.unlink(id);
            self.free.push(id);
        }
    }

    /// Bytes it holds (a memory audit).
    #[cfg(test)]
    pub(crate) fn heap_bytes(&self) -> usize {
        fn vec<T>(vec: &Vec<T>) -> usize {
            vec.capacity() * std::mem::size_of::<T>()
        }
        vec(&self.ids)
            + vec(&self.unique)
            + vec(&self.counts)
            + vec(&self.next)
            + vec(&self.free)
            + vec(&self.released)
            + vec(&self.queued)
            + self.heads.capacity() * (std::mem::size_of::<(u64, u32)>() + 1)
    }

    /// Distinct styles held (a memory audit).
    #[cfg(test)]
    pub(crate) fn distinct(&self) -> usize {
        self.unique.len() - self.free.len()
    }

    fn find(&self, style: &Style, key: u64) -> Option<u32> {
        let mut id = *self.heads.get(&key)?;
        while id != NONE {
            if self.unique[id as usize] == *style {
                return Some(id);
            }
            id = self.next[id as usize];
        }
        None
    }

    fn intern(&mut self, style: Style) -> Result<u32, RetainedError> {
        let k = key(&style);
        if let Some(id) = self.find(&style, k) {
            self.counts[id as usize] += 1;
            return Ok(id);
        }
        self.heads.try_reserve(1).map_err(failed)?;
        let id = match self.free.pop() {
            Some(id) => {
                self.unique[id as usize] = style;
                self.counts[id as usize] = 1;
                id
            }
            None => {
                // Room for this id in the release and free lists too: releasing it later allocates nothing.
                self.unique.try_reserve(1).map_err(failed)?;
                self.counts.try_reserve(1).map_err(failed)?;
                self.next.try_reserve(1).map_err(failed)?;
                self.queued.try_reserve(1).map_err(failed)?;
                self.released
                    .try_reserve(self.unique.len() + 1 - self.released.len())
                    .map_err(failed)?;
                self.free
                    .try_reserve(self.unique.len() + 1 - self.free.len())
                    .map_err(failed)?;
                let id = u32::try_from(self.unique.len()).map_err(failed)?;
                self.unique.push(style);
                self.counts.push(1);
                self.next.push(NONE);
                self.queued.push(false);
                id
            }
        };
        self.next[id as usize] = self.heads.get(&k).copied().unwrap_or(NONE);
        self.heads.insert(k, id);
        Ok(id)
    }

    fn release(&mut self, id: u32) {
        let count = &mut self.counts[id as usize];
        // Never released more often than taken (`verify` recounts): the count cannot wrap whatever happens.
        debug_assert!(*count > 0, "style {id} released more often than it was taken");
        *count = count.saturating_sub(1);
        if *count == 0 && !self.queued[id as usize] {
            self.queued[id as usize] = true;
            self.released.push(id);
        }
    }

    /// Checks the table against its slots (tests, after each commit and rollback): every count is the number of slots
    /// using that style; a free style has none, is free once and is in no chain; a live one is the one its key finds;
    /// nothing waits in `released` between batches.
    #[cfg(test)]
    pub(crate) fn verify(&self) {
        let mut counts = vec![0u32; self.unique.len()];
        for &id in &self.ids {
            counts[id as usize] += 1;
        }
        assert_eq!(counts, self.counts, "style counts");
        assert!(self.released.is_empty(), "styles left in released");
        assert!(self.queued.iter().all(|&queued| !queued), "styles left queued");
        let mut free = vec![false; self.unique.len()];
        for &id in &self.free {
            assert!(!free[id as usize], "style {id} free twice");
            free[id as usize] = true;
            assert_eq!(self.counts[id as usize], 0, "free style {id} in use");
        }
        for (id, style) in self.unique.iter().enumerate() {
            let found = self.find(style, key(style));
            if free[id] {
                assert_ne!(found, Some(id as u32), "free style {id} still in its chain");
            } else if self.counts[id] > 0 {
                assert_eq!(found, Some(id as u32), "live style {id} not found by its key");
            }
        }
    }

    /// Takes a distinct style out of its key's chain.
    fn unlink(&mut self, id: u32) {
        let k = key(&self.unique[id as usize]);
        let Some(&head) = self.heads.get(&k) else {
            return;
        };
        let after = self.next[id as usize];
        if head == id {
            if after == NONE {
                self.heads.remove(&k);
            } else {
                self.heads.insert(k, after);
            }
        } else {
            let mut at = head;
            while at != NONE {
                let n = self.next[at as usize];
                if n == id {
                    self.next[at as usize] = after;
                    break;
                }
                at = n;
            }
        }
        self.next[id as usize] = NONE;
    }
}

impl std::ops::Index<usize> for StyleTable {
    type Output = Style;

    fn index(&self, index: usize) -> &Style {
        &self.unique[self.ids[index] as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn colored(rgba: u32) -> Style {
        Style { rgba, ..Style::default() }
    }

    /// A slot whose style goes A, B, A, B in one batch releases A twice: freed once, two new styles then get two ids
    /// (before the fix both got A's, and the first slot read the second's style; audit of 2026-11-25, E2).
    #[test]
    fn a_style_released_twice_in_a_batch_is_freed_once() {
        let mut table = StyleTable::default();
        table.push(colored(1)).unwrap();
        table.settle();
        table.set(0, colored(2)).unwrap();
        table.set(0, colored(1)).unwrap();
        table.set(0, colored(2)).unwrap();
        table.settle();
        table.verify();
        table.push(colored(3)).unwrap();
        table.push(colored(4)).unwrap();
        table.settle();
        table.verify();
        let rgba = |table: &StyleTable, index: usize| table.get(index).map(|style| style.rgba);
        assert_eq!((rgba(&table, 0), rgba(&table, 1), rgba(&table, 2)), (Some(2), Some(3), Some(4)));
        // A rollback's restore that brings the same style back and forth stays counted too.
        table.restore(1, colored(1));
        table.restore(1, colored(3));
        table.restore(1, colored(1));
        table.settle();
        table.verify();
        table.push(colored(5)).unwrap();
        table.push(colored(6)).unwrap();
        table.settle();
        table.verify();
        assert_eq!((rgba(&table, 1), rgba(&table, 3), rgba(&table, 4)), (Some(1), Some(5), Some(6)));
    }
}
