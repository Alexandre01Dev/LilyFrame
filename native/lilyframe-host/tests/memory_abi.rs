//! The memory budget through the C ABI (`lfh_set_memory_budget`, `lfh_memory_govern`, `lfh_memory_stats`; ABI 3,
//! added), as a careless or hostile host calls it: a null or short `out`, a budget past any machine, another thread;
//! each refused with nothing changed, and the budget made, changed, governed and read on its own thread.
//! (One test: the budget's thread is the process's first caller's.)

use lilyframe_host::ffi::*;

fn stats(size: u32) -> (u32, LfhMemoryStats) {
    let mut s = LfhMemoryStats { size, ..Default::default() };
    // SAFETY: a writable struct as large as its size says, or smaller (refused before writing).
    let status = unsafe { lfh_memory_stats(&mut s) };
    (status, s)
}

#[test]
fn the_budget_is_refused_what_is_wrong_and_kept_on_its_thread() {
    const MB: u64 = 1 << 20;
    // Before any budget: governing does nothing, the stats are 0.
    assert_eq!(lfh_memory_govern(), LFH_OK);
    let (status, s) = stats(size_of::<LfhMemoryStats>() as u32);
    assert_eq!((status, s.budget, s.usage), (LFH_OK, 0, 0));
    // A null or short `out`: refused, nothing written.
    // SAFETY: null is refused before anything is read.
    assert_eq!(unsafe { lfh_memory_stats(std::ptr::null_mut()) }, LFH_INVALID_ARGUMENT);
    for short in [0, 8, 71] {
        let (status, s) = stats(short);
        assert_eq!((status, s.size, s.budget), (LFH_INVALID_ARGUMENT, short, 0), "size {short}");
    }
    // Past any machine: refused, and no budget made.
    assert_eq!(lfh_set_memory_budget(LFH_MAX_MEMORY_BUDGET_MB + 1), LFH_INVALID_ARGUMENT);
    assert_eq!(lfh_set_memory_budget(u64::MAX), LFH_INVALID_ARGUMENT);
    assert_eq!(stats(72).1.budget, 0);
    // Made here, then changed; the stats follow, the size written is the struct's.
    assert_eq!(lfh_set_memory_budget(512), LFH_OK);
    let (status, s) = stats(4096);
    assert_eq!((status, s.size, s.budget), (LFH_OK, 72, 512 * MB));
    assert_eq!(lfh_set_memory_budget(LFH_MAX_MEMORY_BUDGET_MB), LFH_OK);
    assert_eq!(stats(72).1.budget, LFH_MAX_MEMORY_BUDGET_MB * MB);
    // Governed: the process's private bytes counted (the rest account).
    assert_eq!(lfh_memory_govern(), LFH_OK);
    assert!(stats(72).1.usage > 0, "the process's memory is counted");
    // A budget below what the process holds (16 MB more of its own here: a test process holds about 1 MB): governing
    // gives back what it can and goes on, never a stop.
    // A fetched image in the cache this host lends the budget: given back first.
    let svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"><!--{}--></svg>", "x".repeat(MB as usize));
    assert_eq!(lilyframe_host::images::put_web_image("https://example.test/big.svg", svg.into_bytes()), Some((10, 10)));
    let cached = lilyframe_host::images::web_images_bytes();
    assert!(cached > MB, "{cached}");
    let held = std::hint::black_box(vec![1u8; 16 << 20]);
    assert_eq!(lfh_set_memory_budget(1), LFH_OK);
    for _ in 0..3 {
        assert_eq!(lfh_memory_govern(), LFH_OK);
    }
    let s = stats(72).1;
    assert!(s.hard_overs >= 1, "past the budget is said: {s:?}");
    assert_eq!(lilyframe_host::images::web_images_bytes(), 0, "the fetched images went");
    assert!(s.released >= cached, "what they held is counted given back: {s:?}");
    drop(held);
    // 0 turns it off.
    assert_eq!(lfh_set_memory_budget(0), LFH_OK);
    assert_eq!(lfh_memory_govern(), LFH_OK);
    // Another thread: refused, nothing changed.
    std::thread::spawn(|| {
        assert_eq!(lfh_set_memory_budget(64), LFH_WRONG_THREAD);
        assert_eq!(lfh_memory_govern(), LFH_WRONG_THREAD);
        assert_eq!(stats(72).0, LFH_WRONG_THREAD);
    })
    .join()
    .unwrap();
    assert_eq!(stats(72).1.budget, 0);
}
