//! The memory a page's scripts may use: one limit for its world and every worker it starts, so that a page cannot
//! multiply what it has by starting workers (each a thread and an engine of its own, workers.rs).
//!
//! - **The limit** is the host's (`lfjs_new`'s memory_limit, 64 MB in both hosts; `LFJS_MEMORY_MB` a developer's
//!   override, 0 for none). A site raises it with a capability line, declared as any other (caps.rs), after the user
//!   approved its manifest: `capability scripts memory=384M` (bytes, or with K, M or G). The bridge takes at most
//!   `MAX_GRANTED` (512 MB): a larger value is brought down to it and said on the error stream. A grant never lowers
//!   the host's limit, and a world without a limit stays without one.
//! - **The family**: a page's world and its workers (and theirs) share one `Family`. Its limit is the world's, granted
//!   or not; what each of them takes counts against it. QuickJS's worlds count every allocation of their engine
//!   (lilyjs.c's allocator, `lilyjs_family_take`), refused past the limit as QuickJS's own limit refuses one. V8's
//!   count their ArrayBuffers the same way (v8world.rs's allocator), and publish what they last measured of their heaps
//!   and WebAssembly reservations (`publish`), which their memory checks add to the family's.
//! - An iframe's page is a world of its own, with a family of its own; FrogLight gives it the page's `scripts` line and
//!   no other capability, so it has the page's limit, never more. One that lives in its page's world (`lfjs_new_page`)
//!   brings the family as much again while it is there (`join`): what the two had apart.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The most a site's grant gives (`capability scripts memory=…`): its family's limit, the world's and its workers'.
pub const MAX_GRANTED: usize = 512 << 20;

/// What a page's world and its workers use, against one limit.
#[derive(Debug, Default)]
pub struct Family {
    /// The limit in bytes, 0 for none.
    limit: AtomicUsize,
    /// What the family's engines counted as they allocated (QuickJS's heaps, V8's ArrayBuffers).
    counted: AtomicUsize,
    /// What its V8 worlds last measured of their heaps and WebAssembly reservations, summed (`publish`).
    measured: AtomicUsize,
}

impl Family {
    pub fn new(limit: usize) -> Arc<Family> {
        Arc::new(Family { limit: AtomicUsize::new(limit), ..Default::default() })
    }

    /// The limit in bytes, 0 for none.
    pub fn limit(&self) -> usize {
        self.limit.load(Ordering::Relaxed)
    }

    /// What the family holds, as last counted and measured.
    pub fn in_use(&self) -> usize {
        self.counted.load(Ordering::Relaxed).saturating_add(self.measured.load(Ordering::Relaxed))
    }

    /// What the family holds with a V8 world's fresh measure `now` in place of what it last published, `published`.
    pub fn in_use_with(&self, published: usize, now: usize) -> usize {
        self.in_use().saturating_sub(published).saturating_add(now)
    }

    /// The bytes still free under the limit (None: no limit).
    pub fn room(&self) -> Option<usize> {
        let limit = self.limit();
        (limit > 0).then(|| limit.saturating_sub(self.in_use()))
    }

    /// Counts `n` bytes the family is about to hold; false (nothing counted) when they would pass its limit.
    pub fn take(&self, n: usize) -> bool {
        let limit = self.limit();
        let mut current = self.counted.load(Ordering::Relaxed);
        loop {
            let Some(next) = current.checked_add(n) else { return false };
            if limit > 0 && next.saturating_add(self.measured.load(Ordering::Relaxed)) > limit {
                return false;
            }
            match self.counted.compare_exchange_weak(current, next, Ordering::Relaxed, Ordering::Relaxed) {
                Ok(_) => return true,
                Err(c) => current = c,
            }
        }
    }

    /// Counts `n` bytes the family already holds (an allocator's slack beyond what it was asked for).
    pub fn add(&self, n: usize) {
        self.counted.fetch_add(n, Ordering::Relaxed);
    }

    /// `n` counted bytes given back.
    pub fn give(&self, n: usize) {
        less(&self.counted, n);
    }

    /// A V8 world measured `now` where it last said `published`.
    pub fn publish(&self, published: usize, now: usize) {
        if now >= published {
            self.measured.fetch_add(now - published, Ordering::Relaxed);
        } else {
            less(&self.measured, published - now);
        }
    }

    /// A page of `share` bytes comes in the world, or goes: the limit from now on (0: none, as before).
    pub fn join(&self, share: usize, comes: bool) -> usize {
        let limit = self.limit();
        if limit == 0 {
            return 0;
        }
        let now = if comes { limit.saturating_add(share) } else { limit.saturating_sub(share).max(share) };
        self.limit.store(now, Ordering::Relaxed);
        now
    }

    /// The limit a grant of `requested` bytes gives: at most `MAX_GRANTED`, never less than the limit already there,
    /// none when there is none. Sets it, and returns it with whether the request was brought down.
    pub fn grant(&self, requested: usize) -> (usize, bool) {
        let limit = self.limit();
        if limit == 0 {
            return (0, false);
        }
        let clamped = requested > MAX_GRANTED;
        let granted = requested.min(MAX_GRANTED).max(limit);
        self.limit.store(granted, Ordering::Relaxed);
        (granted, clamped)
    }
}

/// `n` less in `count`, never below nothing.
fn less(count: &AtomicUsize, n: usize) {
    let mut current = count.load(Ordering::Relaxed);
    while let Err(c) = count.compare_exchange_weak(current, current.saturating_sub(n), Ordering::Relaxed, Ordering::Relaxed) {
        current = c;
    }
}

/// A size as a grant writes it: bytes (`402653184`), or a whole number of K, M or G (KiB, MiB, GiB; `384M`, `1g`).
/// None for anything else (no number, a fraction, a negative, zero, a size past what the address space holds).
pub fn parse_size(text: &str) -> Option<usize> {
    let t = text.trim();
    let (digits, unit) = match t.char_indices().last()? {
        (i, c) if c.is_ascii_alphabetic() => (&t[..i], c.to_ascii_uppercase()),
        _ => (t, 'B'),
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n: usize = digits.parse().ok()?;
    let shift = match unit {
        'B' => 0,
        'K' => 10,
        'M' => 20,
        'G' => 30,
        _ => return None,
    };
    let bytes = n.checked_mul(1usize.checked_shl(shift)?)?;
    (bytes > 0 && bytes >> shift == n).then_some(bytes)
}

/// What a declaration's `scripts` capability asks for its memory (`memory=<size>`), in bytes; None when it says
/// nothing that reads (a malformed size is said on the error stream and grants nothing).
pub fn requested(caps: &crate::caps::Capabilities) -> Option<usize> {
    let value = caps.get("scripts")?;
    let crate::json::Json::Obj(members) = value else { return None };
    let (_, memory) = members.iter().find(|(k, _)| k == "memory")?;
    let size = match memory {
        crate::json::Json::Num(n) if n.is_finite() && *n >= 1.0 && *n <= usize::MAX as f64 && n.fract() == 0.0 => Some(*n as usize),
        crate::json::Json::Str(s) => parse_size(s),
        _ => None,
    };
    if size.is_none() {
        eprintln!("lilyframe_jsbridge: capability scripts: memory={} is no size (bytes, or a whole number of K, M or G): nothing granted", memory.to_text());
    }
    size
}

/// The world's declaration taken (World::declare): what its `scripts` capability grants becomes its family's limit and
/// its engine's, and its workers' (`World::limits`), as soon as the host declares it, before the page runs.
pub(crate) fn apply(world: &crate::world::World) {
    let Some(requested) = requested(&world.caps()) else { return };
    let family = world.memory.borrow().clone();
    let before = family.limit();
    let (granted, clamped) = family.grant(requested);
    if clamped {
        eprintln!(
            "lilyframe_jsbridge: capability scripts memory={requested} is over the most a page may have ({} MB): {} MB granted",
            MAX_GRANTED >> 20,
            granted >> 20
        );
    }
    // (Nothing granted beyond the limit there: a world without one gets none, `grant`'s 0 then being its 0.)
    if granted == before {
        return;
    }
    let (_, stack) = world.limits.get();
    world.limits.set((granted, stack));
    let js = world.js.get();
    if !js.is_null() {
        // SAFETY: the world's live engine (declarations come right after lfjs_new, on its thread).
        unsafe { crate::lilyjs_set_memory_limit(js, granted) };
    }
}

/// QuickJS's allocator (lilyjs.c) counts `n` bytes in `family` (a `Family` its world holds): 1 taken, 0 refused.
///
/// # Safety
/// `family` is a live `Family` (`Arc::as_ptr` of the world's, which outlives its engine).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lilyjs_family_take(family: *const std::ffi::c_void, n: usize) -> std::ffi::c_int {
    // SAFETY: as the caller promises.
    unsafe { &*(family as *const Family) }.take(n) as std::ffi::c_int
}

/// QuickJS's allocator counts `n` bytes it already holds (its slack).
///
/// # Safety
/// As `lilyjs_family_take`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lilyjs_family_add(family: *const std::ffi::c_void, n: usize) {
    // SAFETY: as the caller promises.
    unsafe { &*(family as *const Family) }.add(n)
}

/// QuickJS's allocator gives `n` bytes back.
///
/// # Safety
/// As `lilyjs_family_take`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lilyjs_family_give(family: *const std::ffi::c_void, n: usize) {
    // SAFETY: as the caller promises.
    unsafe { &*(family as *const Family) }.give(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_as_bytes_or_whole_k_m_g() {
        assert_eq!(parse_size("384M"), Some(384 << 20));
        assert_eq!(parse_size("1g"), Some(1 << 30));
        assert_eq!(parse_size("512k"), Some(512 << 10));
        assert_eq!(parse_size("402653184"), Some(402_653_184));
        for bad in ["", "M", "0", "0M", "-1M", "+5M", "+402653184", "1.5G", "384MB", "384 M", "abc", "99999999999999999999G", "17179869184G"] {
            assert_eq!(parse_size(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_declarations_memory_is_a_whole_positive_number_or_a_size() {
        let asked = |text: &str| requested(&crate::caps::Capabilities::parse(text).expect(text));
        assert_eq!(asked(r#"{"scripts": {"memory": 402653184}}"#), Some(402_653_184));
        assert_eq!(asked(r#"{"scripts": {"memory": "384M"}}"#), Some(384 << 20));
        assert_eq!(asked("capability scripts memory=384M"), Some(384 << 20));
        assert_eq!(asked(r#"{"scripts": {"memory": 1}}"#), Some(1));
        for bad in ["0.5", "0", "-1", "-1048576", "1048576.5", "1e30", "true", "null", "[1]"] {
            assert_eq!(asked(&format!(r#"{{"scripts": {{"memory": {bad}}}}}"#)), None, "{bad}");
        }
        assert_eq!(asked(r#"{"scripts": {}}"#), None);
        assert_eq!(asked(r#"{"scripts": true}"#), None);
        assert_eq!(asked(r#"{"net": "*"}"#), None);
    }

    #[test]
    fn each_page_of_a_world_brings_its_share_and_takes_it_away() {
        let f = Family::new(64 << 20);
        assert_eq!((f.join(64 << 20, true), f.join(64 << 20, true)), (128 << 20, 192 << 20));
        assert_eq!((f.join(64 << 20, false), f.join(64 << 20, false)), (128 << 20, 64 << 20));
        assert_eq!(f.join(64 << 20, false), 64 << 20, "never under one page's");
        assert_eq!((Family::new(0).join(64 << 20, true), Family::new(0).join(64 << 20, false)), (0, 0), "no limit stays none");
    }

    #[test]
    fn a_grant_raises_up_to_the_most_never_lowers_and_leaves_no_limit_alone() {
        let f = Family::new(64 << 20);
        assert_eq!(f.grant(384 << 20), (384 << 20, false));
        assert_eq!(f.limit(), 384 << 20);
        let f = Family::new(64 << 20);
        assert_eq!(f.grant(4 << 30), (MAX_GRANTED, true), "over the most: brought down, and said");
        assert_eq!(f.grant(MAX_GRANTED), (MAX_GRANTED, false));
        let f = Family::new(64 << 20);
        assert_eq!(f.grant(16 << 20), (64 << 20, false), "never lower than the host's");
        let f = Family::new(0);
        assert_eq!(f.grant(384 << 20), (0, false), "no limit stays none");
    }

    #[test]
    fn the_family_counts_what_each_takes_against_one_limit() {
        let f = Family::new(100);
        assert!(f.take(60));
        assert!(!f.take(41), "past the limit: refused");
        assert_eq!(f.in_use(), 60, "a refusal counts nothing");
        f.publish(0, 30);
        assert!(!f.take(11), "what a V8 world measured counts too");
        assert!(f.take(10));
        assert_eq!(f.room(), Some(0));
        f.publish(30, 5);
        assert_eq!(f.in_use(), 75);
        f.publish(5, 12);
        assert_eq!(f.in_use(), 82, "a measure that grew adds what it grew by");
        f.publish(12, 5);
        assert_eq!(f.in_use_with(5, 20), 90);
        f.give(70);
        f.add(3);
        assert_eq!(f.in_use(), 8);
        f.give(1000);
        assert_eq!(f.in_use(), 5, "never below nothing");
        let none = Family::new(0);
        assert!(none.take(usize::MAX / 2) && none.room().is_none());
    }
}
