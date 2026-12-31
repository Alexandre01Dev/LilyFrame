//! When each slot of a document last changed: what was found of its boxes (`paint::Extents`) or painted of them
//! (`stretches`) stands for those that did not since. A page where one box moves is found, and painted, at the cost of that
//! box and of those around it, not of the page.

use super::{Rect, UiDocument};

#[derive(Debug, Default)]
pub(crate) struct Changes {
    /// When a layout was last committed: columns may have taken a box elsewhere then, though nothing of its own changed.
    laid_out: u32,
    /// The changes counted so far: commits, and scrolls.
    now: u32,
    /// By slot: when its own style or box last changed, and when anything in it did, itself included.
    of: Vec<(u32, u32)>,
}

impl Changes {
    pub(crate) fn now(&self) -> u32 {
        self.now
    }

    /// Whether a layout was committed after `since`.
    pub(crate) fn laid_out_since(&self, since: u32) -> bool {
        self.laid_out > since
    }

    /// When `slot`'s own style or box last changed (a slot not counted: now).
    pub(crate) fn own(&self, slot: u32) -> u32 {
        self.of.get(slot as usize).map_or(self.now, |of| of.0)
    }

    /// When `slot`, or anything in it, last changed.
    pub(crate) fn within(&self, slot: u32) -> u32 {
        self.of.get(slot as usize).map_or(self.now, |of| of.1)
    }

    pub(super) fn heap_bytes(&self) -> usize {
        self.of.capacity() * size_of::<(u32, u32)>()
    }

    /// A change begun, in a document of `slots` slots; false when they cannot be counted (they all changed then).
    fn begin(&mut self, slots: usize) -> bool {
        self.now += 1;
        self.of.truncate(slots);
        if self.of.try_reserve(slots - self.of.len()).is_err() {
            self.of.clear();
            return false;
        }
        self.of.resize(slots, (self.now, self.now));
        true
    }

    pub(super) fn give_back(&mut self) {
        super::give_back(&mut self.of);
    }
}

impl UiDocument {
    /// A change begun (`Changes::begin`); after four billion of them, the count again from the first, all that was found
    /// before forgotten.
    fn begin_change(&mut self) -> bool {
        if self.changes.now == u32::MAX {
            self.changes = Changes::default();
            *self.extents.get_mut() = super::paint::Extents::default();
            *self.stretches.get_mut() = super::paint::Stretches::default();
        }
        self.changes.begin(self.slots.len())
    }

    /// Counts the batch just committed among the changes, its journal still there: each slot it touched, and those around;
    /// `laid_out`: a layout of its came with it.
    pub(super) fn note_changes(&mut self, laid_out: bool) {
        let counted = self.begin_change();
        if laid_out {
            self.changes.laid_out = self.changes.now;
        }
        for index in 0..self.touched.len() {
            let slot = self.touched[index];
            self.weigh_text(slot);
            if !counted || slot as usize >= self.slots.len() {
                continue;
            }
            if self.changed_itself(slot) {
                self.changes.of[slot as usize].0 = self.changes.now;
            }
            self.note_within(slot);
        }
    }

    /// Counts a box scrolled (`UiDocument::set_scroll`) among the changes: what is in it is drawn elsewhere.
    pub(super) fn note_scrolled(&mut self, slot: u32) {
        if self.begin_change() {
            self.note_within(slot);
        }
    }

    fn note_within(&mut self, slot: u32) {
        let now = self.changes.now;
        let mut at = Some(slot);
        while let Some(current) = at {
            let Some(of) = self.changes.of.get_mut(current as usize).filter(|of| of.1 != now) else { break };
            of.1 = now;
            at = self.slots.get(current as usize).and_then(|slot| slot.node.as_ref()).and_then(|node| node.parent);
        }
    }

    /// Whether the batch just committed changed `slot`'s own style or box: not only what is in it, or beside it.
    fn changed_itself(&self, slot: u32) -> bool {
        let marks = &self.marks[slot as usize];
        if slot as usize >= self.committed_len || marks.restyled == self.batch {
            return true;
        }
        let same = |a: Option<Rect>, b: Option<Rect>| match (a, b) {
            (Some(a), Some(b)) => a.same_bits(b),
            (a, b) => a.is_none() && b.is_none(),
        };
        let old = self.slot_journal.get(marks.slot_at as usize);
        match (old.and_then(|old| old.node.as_ref()), self.slots[slot as usize].node.as_ref()) {
            (Some(old), Some(new)) => {
                old.parent != new.parent
                    || !same(old.rect, new.rect)
                    || old.depth != new.depth
                    || old.scroller != new.scroller
                    || old.columns != new.columns
                    || old.definite != new.definite
                    || old.unseen != new.unseen
                    || old.fixed_inside != new.fixed_inside
                    || old.absolute_inside != new.absolute_inside
            }
            _ => true,
        }
    }

    /// The bytes of `slot`'s text, and one for its line, counted in the document's (`UiDocument::command_budget`).
    fn weigh_text(&mut self, slot: u32) {
        let at = slot as usize;
        let weight = match self.slots.get(at).and_then(|slot| slot.node.as_ref()) {
            Some(_) => self.texts[at].len().saturating_add(usize::from(self.styles[at].text.is_some())),
            None => 0,
        };
        if self.text_weights.len() <= at {
            self.text_weights.resize(at + 1, 0);
        }
        let weight = u32::try_from(weight).unwrap_or(u32::MAX);
        let before = std::mem::replace(&mut self.text_weights[at], weight);
        self.text_weight = self.text_weight.saturating_sub(before as usize).saturating_add(weight as usize);
    }
}
