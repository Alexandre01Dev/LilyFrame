//! The strings beside the arena's slots: a text leaf's text, an accessible name, a grid's lines. Most slots have none
//! (of the 20,132 of Wikipedia's Frog, 9,000 have a text and next to none a name or a grid), so a slot keeps a number
//! and the strings a list of their own. One copy, which a batch edits in place: a string it sets goes beside the one
//! the slot had, which the journal keeps, so a rollback puts the number back and a commit forgets the old string.
//! (Both copies of a `String` per slot, for each of the three, held 7 MB of that page.)

#![forbid(unsafe_code)]

use std::collections::TryReserveError;
use std::ops::Index;

/// A slot's string was set by the batch being staged: the journal holds the one it had.
const JOURNALED: u32 = 1 << 31;

#[derive(Debug, Default)]
pub(super) struct SlotStrings {
    /// Each slot's string: 0 without one, else its place in `held` from 1 (and `JOURNALED`).
    at: Vec<u32>,
    held: Vec<String>,
    /// The places of `held` no slot has, with their storage, for the strings to come. Always has room for every place, so
    /// that a commit and a rollback allocate nothing.
    free: Vec<u32>,
    /// The slots whose string the batch set, once each, and the string each had.
    journal: Vec<(u32, u32)>,
}

impl SlotStrings {
    /// Bytes it holds: the strings and their heaps, and its lists (a memory audit).
    pub(super) fn heap_bytes(&self) -> usize {
        self.at.capacity() * 4
            + self.held.capacity() * std::mem::size_of::<String>()
            + self.held.iter().map(String::capacity).sum::<usize>()
            + self.free.capacity() * 4
            + self.journal.capacity() * 8
    }
}

/// The string of a slot, empty without one.
impl Index<usize> for SlotStrings {
    type Output = str;

    fn index(&self, slot: usize) -> &str {
        match self.at[slot] & !JOURNALED {
            0 => "",
            place => &self.held[place as usize - 1],
        }
    }
}

impl SlotStrings {
    /// No slot has a string (between batches: one being staged may leave one unused).
    pub(super) fn is_empty(&self) -> bool {
        self.held.len() == self.free.len()
    }

    /// The slots that have one, from the first.
    pub(super) fn slots(&self) -> impl Iterator<Item = u32> + '_ {
        self.at.iter().enumerate().filter(|(_, place)| **place & !JOURNALED != 0).map(|(slot, _)| slot as u32)
    }

    /// The batch being staged set `slot`'s.
    pub(super) fn journaled(&self, slot: u32) -> bool {
        self.at[slot as usize] & JOURNALED != 0
    }

    pub(super) fn reserve(&mut self, nodes: usize) -> Result<(), TryReserveError> {
        self.at.try_reserve(nodes)
    }

    /// A new staged slot, empty.
    pub(super) fn push_slot(&mut self) -> Result<(), TryReserveError> {
        self.at.try_reserve(1)?;
        self.at.push(0);
        Ok(())
    }

    /// Set a slot's string in the batch being staged. On an error the slot keeps what it had.
    pub(super) fn set(&mut self, slot: u32, source: &str) -> Result<(), TryReserveError> {
        let index = slot as usize;
        let now = self.at[index];
        // Set twice in a batch: in place.
        if now & JOURNALED != 0 && now != JOURNALED {
            let string = &mut self.held[(now & !JOURNALED) as usize - 1];
            string.try_reserve(source.len().saturating_sub(string.len()))?;
            string.clear();
            string.push_str(source);
            return Ok(());
        }
        if now & JOURNALED == 0 {
            self.journal.try_reserve(1)?;
        }
        let place = if source.is_empty() { 0 } else { self.hold(source)? };
        if now & JOURNALED == 0 {
            self.journal.push((slot, now));
        }
        self.at[index] = place | JOURNALED;
        Ok(())
    }

    /// The place of a new string, from 1.
    fn hold(&mut self, source: &str) -> Result<u32, TryReserveError> {
        if let Some(&place) = self.free.last() {
            let string = &mut self.held[place as usize - 1];
            string.clear();
            string.try_reserve_exact(source.len())?;
            string.push_str(source);
            self.free.pop();
            return Ok(place);
        }
        self.held.try_reserve(1)?;
        self.free.try_reserve(self.held.len() + 1 - self.free.len())?;
        let mut string = String::new();
        string.try_reserve_exact(source.len())?;
        string.push_str(source);
        self.held.push(string);
        Ok(self.held.len() as u32)
    }

    /// Publish the staged strings: the ones they replace are forgotten, their storage kept for the next ones.
    pub(super) fn commit(&mut self) {
        for &(slot, old) in &self.journal {
            self.at[slot as usize] &= !JOURNALED;
            if old != 0 {
                self.free.push(old);
            }
        }
        self.journal.clear();
    }

    /// A slot whose node a committed batch took out made empty, its string's storage given back (a removed slot kept
    /// its strings until it was reused). Between batches only.
    pub(super) fn release_slot(&mut self, slot: usize) {
        let place = std::mem::take(&mut self.at[slot]);
        if place != 0 {
            self.held[place as usize - 1] = String::new();
            self.free.push(place);
        }
    }

    /// Restore the committed strings, and the slots there were.
    pub(super) fn discard(&mut self, committed_len: usize) {
        for &(slot, old) in &self.journal {
            let staged = std::mem::replace(&mut self.at[slot as usize], old) & !JOURNALED;
            if staged != 0 {
                self.free.push(staged);
            }
        }
        self.journal.clear();
        self.at.truncate(committed_len);
    }

    /// At rest: the storage kept for strings to come given back, and the lists' spare room. Between batches only.
    pub(super) fn trim(&mut self) {
        for &place in &self.free {
            self.held[place as usize - 1] = String::new();
        }
        // (The last places, when nothing holds them, go too.)
        if self.free.len() == self.held.len() {
            self.held.clear();
            self.free.clear();
        }
        super::give_back(&mut self.at);
        super::give_back(&mut self.held);
        super::give_back(&mut self.journal);
        self.free.shrink_to(self.held.len());
    }

    #[cfg(test)]
    pub(super) fn verify(&self, slots: usize) {
        assert_eq!(self.at.len(), slots);
        assert!(self.journal.is_empty());
        assert!(self.free.capacity() >= self.held.len());
        // Every place is one slot's, or free.
        let mut owners = vec![0; self.held.len()];
        for &place in self.at.iter().filter(|&&place| place != 0).chain(&self.free) {
            owners[place as usize - 1] += 1;
        }
        assert!(owners.iter().all(|&count| count == 1), "{owners:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::SlotStrings;

    fn all(strings: &SlotStrings) -> Vec<&str> {
        (0..strings.at.len()).map(|slot| &strings[slot]).collect()
    }

    #[test]
    fn a_rollback_puts_back_the_strings_a_batch_set_and_drops_its_slots() {
        let mut strings = SlotStrings::default();
        for text in ["one", "", "three"] {
            strings.push_slot().unwrap();
            strings.set(strings.at.len() as u32 - 1, text).unwrap();
        }
        strings.commit();
        strings.verify(3);
        assert_eq!(all(&strings), ["one", "", "three"]);
        // Set, set again, emptied, set where there was none, and a new slot.
        strings.set(0, "uno").unwrap();
        strings.set(0, "un autre").unwrap();
        strings.set(1, "due").unwrap();
        strings.set(2, "").unwrap();
        strings.set(2, "tre").unwrap();
        strings.push_slot().unwrap();
        strings.set(3, "quattro").unwrap();
        assert_eq!(all(&strings), ["un autre", "due", "tre", "quattro"]);
        strings.discard(3);
        strings.verify(3);
        assert_eq!(all(&strings), ["one", "", "three"]);
        // The same committed: the places the old strings had serve the next ones.
        strings.set(0, "uno").unwrap();
        strings.set(2, "").unwrap();
        strings.commit();
        strings.verify(3);
        assert_eq!(all(&strings), ["uno", "", ""]);
        let places = strings.held.len();
        strings.set(1, "due").unwrap();
        strings.commit();
        assert_eq!(strings.held.len(), places);
        // A slot taken out, and what is kept for later given back at rest.
        strings.release_slot(0);
        strings.trim();
        strings.verify(3);
        assert_eq!(all(&strings), ["", "due", ""]);
        strings.set(0, "dopo").unwrap();
        strings.commit();
        strings.verify(3);
        assert_eq!(all(&strings), ["dopo", "due", ""]);
    }

    #[test]
    fn slots_without_a_string_take_a_number_each() {
        let mut strings = SlotStrings::default();
        for _ in 0..20_000 {
            strings.push_slot().unwrap();
        }
        strings.commit();
        strings.trim();
        assert!(strings.heap_bytes() <= 100_000, "{} bytes", strings.heap_bytes());
    }
}
