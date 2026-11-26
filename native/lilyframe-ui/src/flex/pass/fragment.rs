//! Lot 0 of the fragmentation by break tokens (shared note `conception-jetons-de-coupure.md`, accepted with its
//! conditions on 26/11/2026): the types every layout mode will take and give back to be laid out in a column up to a
//! height and resume where it stopped, as LayoutNG's break tokens do. No layout reads them yet: the pass keeps
//! [`super::Pass::fragmentainer`] at `None`, so every result is the one before this lot, bit for bit.
//!
//! They live in fields of the pass, saved and put back around a child's layout, never in `compute`'s arguments: the
//! recursion runs on a 1 MiB stack in release (the note's section 6.5).

// Read from lot 1 on (the block layout's driver of columns).
#![allow(dead_code)]

/// The space a box is fragmented in, given it by its parent: the column's height, where the box starts in it, and
/// whether nothing is placed in the column yet (then nothing is pushed to the next one: content at the start of a
/// column is never moved past it, which is also what makes every layout progress).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fragmentainer {
    pub(crate) height: f64,
    pub(crate) offset: f64,
    pub(crate) at_start: bool,
}

/// How good a break point is, from the worst to the best, as Blink 158 ranks them (`BreakAppeal`,
/// core/layout/break_appeal.h, read): a box breaks at the best point it passed. Forced breaks are perfect.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum BreakAppeal {
    /// A break between two pieces where none is allowed: only when nothing better fits.
    LastResort,
    /// A break that goes against `break-before`, `break-after` or `break-inside: avoid`.
    ViolatingAvoid,
    /// A break that only leaves fewer lines than `orphans` before it or `widows` after it.
    ViolatingOrphansWidows,
    #[default]
    Perfect,
}

/// `BreakToken::flags`.
pub(crate) mod break_flags {
    /// The break was forced (`break-before` / `break-after: column`): the margins after it are kept.
    pub(crate) const FORCED: u8 = 1;
    /// The box is done; only what overflows it goes on in the next column.
    pub(crate) const AT_BLOCK_END: u8 = 2;
    /// The break is before the child: nothing of it is placed yet.
    pub(crate) const BEFORE: u8 = 4;
}

/// Where a box that did not finish in its column resumes. Values only, never a reference: the box (`slot`), how much
/// of its block size the columns before took (`consumed`, stretched to their end, as Blink's `ConsumedBlockSize`), its
/// child (or line, row or item) to resume at, and that child's own token when it broke too (`inner`: an index in the
/// pass's list of tokens, `NONE` for none; the chain is at most `MAX_FLEX_DEPTH` long). A token whose slot is no
/// longer the box's is ignored: the box starts again from its start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct BreakToken {
    pub(crate) slot: u32,
    pub(crate) consumed: f64,
    pub(crate) child: u32,
    pub(crate) inner: u32,
    pub(crate) flags: u8,
}

/// What a fragmented box tells its parent besides its token: the appeal of the break it chose, by how much the
/// column fell short of the content it could not break (the balancing's `MinimalSpaceShortage`), and its tallest
/// piece that cannot break.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct BreakInfo {
    pub(crate) appeal: BreakAppeal,
    pub(crate) shortage: f64,
    pub(crate) tallest_unbreakable: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The appeals compare as Blink's: a perfect break beats one against orphans or widows, which beats one against
    /// `avoid`, which beats the last resort.
    #[test]
    fn break_appeals_rank_as_blinks() {
        use BreakAppeal::*;
        assert!(LastResort < ViolatingAvoid && ViolatingAvoid < ViolatingOrphansWidows);
        assert!(ViolatingOrphansWidows < Perfect);
        assert_eq!(BreakInfo::default().appeal, Perfect);
        assert_eq!(
            [Perfect, LastResort, ViolatingOrphansWidows, ViolatingAvoid].iter().max(),
            Some(&Perfect)
        );
        assert_eq!(break_flags::FORCED | break_flags::AT_BLOCK_END | break_flags::BEFORE, 7);
    }

    /// The types are small values: a token in a list of the pass, a fragmentainer in a field. The sizes are exact (audit
    /// of lot 0, I4): a field added to a token shows here, not only once it pushes past a bound padding would hide.
    #[test]
    fn break_tokens_are_small_values() {
        // consumed 8, slot, child and inner 12, flags 1, padded to 8.
        assert_eq!(std::mem::size_of::<BreakToken>(), 24);
        // height and offset 16, at_start 1 (its niche holds None), padded to 8.
        assert_eq!(std::mem::size_of::<Option<Fragmentainer>>(), 24);
        // shortage and tallest_unbreakable 16, appeal 1, padded to 8.
        assert_eq!(std::mem::size_of::<BreakInfo>(), 24);
    }
}
