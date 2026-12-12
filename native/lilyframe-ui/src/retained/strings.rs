//! Per-slot strings (text leaves' strings, accessible names), staged and committed beside the styles.
//!
//! The committed and staged arrays are equal between batches. A batch sets staged strings, journaled once per slot;
//! staging then reserves the room the commit needs, so the commit copies without allocating, and a rollback
//! restores the committed strings. A slot keeps its strings' storage across changes, so a string no longer than the
//! slot's longest one changes without allocating.
#![forbid(unsafe_code)]

use std::collections::TryReserveError;
use std::ops::Index;

#[derive(Debug, Default)]
pub(super) struct SlotStrings {
    committed: Vec<String>,
    staged: Vec<String>,
    /// Slots whose staged string the batch set, once each.
    journal: Vec<u32>,
    /// The batch that last journaled each slot.
    stamps: Vec<u64>,
}

impl SlotStrings {
    /// Bytes it holds: both copies' strings and their heaps, and its stamps (a memory audit).
    #[cfg(test)]
    pub(super) fn heap_bytes(&self) -> usize {
        let strings = |list: &Vec<String>| {
            list.capacity() * std::mem::size_of::<String>()
                + list.iter().map(String::capacity).sum::<usize>()
        };
        strings(&self.committed)
            + strings(&self.staged)
            + self.journal.capacity() * 4
            + self.stamps.capacity() * 8
    }
}

/// The committed string of a slot.
impl Index<usize> for SlotStrings {
    type Output = String;

    fn index(&self, slot: usize) -> &String {
        &self.committed[slot]
    }
}

impl SlotStrings {
    pub(super) fn staged(&self, slot: usize) -> &str {
        &self.staged[slot]
    }

    /// Every committed string, by slot.
    #[cfg(test)]
    pub(super) fn committed_all(&self) -> &[String] {
        &self.committed
    }


    /// Every staged string, by slot.
    pub(super) fn staged_all(&self) -> &[String] {
        &self.staged
    }

    pub(super) fn reserve(&mut self, nodes: usize) -> Result<(), TryReserveError> {
        self.committed.try_reserve(nodes)?;
        self.staged.try_reserve(nodes)?;
        self.journal.try_reserve(nodes)?;
        self.stamps.try_reserve(nodes)
    }

    /// A new staged slot, empty.
    pub(super) fn push_slot(&mut self) -> Result<(), TryReserveError> {
        self.staged.try_reserve(1)?;
        self.stamps.try_reserve(1)?;
        self.staged.push(String::new());
        self.stamps.push(0);
        Ok(())
    }

    /// Set a slot's staged string in batch `batch`.
    pub(super) fn set(
        &mut self,
        slot: u32,
        source: &str,
        batch: u64,
    ) -> Result<(), TryReserveError> {
        let index = slot as usize;
        while self.stamps.len() <= index {
            self.stamps.try_reserve(1)?;
            self.stamps.push(0);
        }
        if self.stamps[index] != batch {
            self.journal.try_reserve(1)?;
            self.stamps[index] = batch;
            self.journal.push(slot);
        }
        let staged = &mut self.staged[index];
        staged.clear();
        staged.try_reserve(source.len())?;
        staged.push_str(source);
        Ok(())
    }

    /// Reserve, while staging, the room the commit needs: committed strings for the new slots, and room in the
    /// committed strings the batch changed. The committed array runs ahead of the arena until the commit.
    pub(super) fn prepare_commit(&mut self, committed_len: usize) -> Result<(), TryReserveError> {
        self.committed.truncate(committed_len);
        self.committed
            .try_reserve(self.staged.len() - committed_len)?;
        for index in committed_len..self.staged.len() {
            let mut string = String::new();
            string.try_reserve_exact(self.staged[index].len())?;
            self.committed.push(string);
        }
        for &slot in &self.journal {
            let index = slot as usize;
            if index < committed_len {
                let needed = self.staged[index].len();
                let committed = &mut self.committed[index];
                committed.try_reserve(needed.saturating_sub(committed.len()))?;
            }
        }
        Ok(())
    }

    /// Publish the staged strings; the room was reserved by `prepare_commit`, so nothing is allocated.
    pub(super) fn commit(&mut self, committed_len: usize) {
        for index in committed_len..self.staged.len() {
            self.committed[index].clone_from(&self.staged[index]);
        }
        for &slot in &self.journal {
            if (slot as usize) < committed_len {
                self.committed[slot as usize].clone_from(&self.staged[slot as usize]);
            }
        }
        self.journal.clear();
    }

    /// A slot whose node a committed batch took out made empty, its storage in both copies given back (a removed slot
    /// kept its strings until it was reused). Between batches only: both copies stay equal.
    pub(super) fn release_slot(&mut self, slot: usize) {
        if let Some(committed) = self.committed.get_mut(slot) {
            *committed = String::new();
        }
        if let Some(staged) = self.staged.get_mut(slot) {
            *staged = String::new();
        }
    }

    /// Restore the committed strings. A staged string never shrinks its storage, so this allocates nothing.
    pub(super) fn discard(&mut self, committed_len: usize) {
        for &slot in &self.journal {
            if (slot as usize) < committed_len {
                self.staged[slot as usize].clone_from(&self.committed[slot as usize]);
            }
        }
        self.journal.clear();
        self.staged.truncate(committed_len);
        self.committed.truncate(committed_len);
    }

    #[cfg(test)]
    pub(super) fn verify(&self, slots: usize) {
        assert_eq!(self.committed.len(), slots);
        assert_eq!(self.staged.len(), slots);
        assert!(self.journal.is_empty());
    }

    #[cfg(test)]
    pub(super) fn same(&self, slot: usize) -> bool {
        self.committed[slot] == self.staged[slot]
    }
}
