//! What the pages of the application hold of pictures, together, and how much they may: past it, each gives back what it does not
//! show. FrogLight has a budget for its window; an application that embeds a page had none, and a page nobody thought of could take
//! all there was. What a page shows is never taken away, whatever it weighs.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

/// The bytes of all the pages' pictures, in this process.
static HELD: AtomicU64 = AtomicU64::new(0);

/// The most they may hold: FrogLight's own budget on this machine, or `LILYFRAME_MEMORY_BUDGET_MB` (0: no end).
fn most() -> u64 {
    static MOST: OnceLock<u64> = OnceLock::new();
    *MOST.get_or_init(|| {
        let told = std::env::var("LILYFRAME_MEMORY_BUDGET_MB").ok().and_then(|v| v.trim().parse::<u64>().ok());
        match told.unwrap_or_else(lilyframe_host::memory::device_budget_mb) {
            0 => u64::MAX,
            mb => mb.saturating_mul(1 << 20),
        }
    })
}

/// A page's part of it.
#[derive(Default)]
pub struct Room {
    counted: u64,
    /// The frames to let go by: the last time, it had nothing to give back.
    wait: u32,
    /// Another end than the process's, for a test.
    #[cfg(test)]
    pub most: Option<u64>,
}

impl Room {
    /// How many frames a page that had nothing to give back is left alone (a second at 60).
    const PATIENCE: u32 = 60;

    /// The page holds `bytes` now. How many to give back, when there are too many: down to four fifths of what they may hold.
    pub fn holds(&mut self, bytes: u64) -> u64 {
        let others = HELD.fetch_add(bytes, Ordering::Relaxed).wrapping_sub(self.counted);
        HELD.fetch_sub(self.counted, Ordering::Relaxed);
        self.counted = bytes;
        let (most, all) = (self.most(), self.among(others, bytes));
        if all <= most {
            self.wait = 0;
            return 0;
        }
        if self.wait > 0 {
            self.wait -= 1;
            return 0;
        }
        all - most / 5 * 4
    }

    /// What it gave back of what it was asked.
    pub fn gave(&mut self, bytes: u64) {
        if bytes < self.most() / 20 {
            self.wait = Self::PATIENCE;
        }
    }

    #[cfg(not(test))]
    fn most(&self) -> u64 {
        most()
    }

    #[cfg(test)]
    fn most(&self) -> u64 {
        self.most.unwrap_or_else(most)
    }

    #[cfg(not(test))]
    fn among(&self, others: u64, bytes: u64) -> u64 {
        others + bytes
    }

    /// (Tests run side by side: one with an end of its own counts itself alone.)
    #[cfg(test)]
    fn among(&self, others: u64, bytes: u64) -> u64 {
        if self.most.is_some() { bytes } else { others + bytes }
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        HELD.fetch_sub(self.counted, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::Room;

    #[test]
    fn a_page_gives_back_past_its_end_and_is_left_alone_when_it_has_nothing_to_give() {
        let mut room = Room { most: Some(1000), ..Room::default() };
        assert_eq!((room.holds(900), room.holds(1000)), (0, 0));
        assert_eq!(room.holds(1500), 700);
        room.gave(700);
        // (All it holds is shown.)
        assert_eq!(room.holds(1500), 700);
        room.gave(0);
        for _ in 0..Room::PATIENCE {
            assert_eq!(room.holds(1500), 0);
        }
        assert_eq!(room.holds(1500), 700);
        assert_eq!(room.holds(10), 0);
    }
}
