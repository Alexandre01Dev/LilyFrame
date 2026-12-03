//! The memory budget's thread through the C ABI: a budget made on a thread that ended is gone with it, and another
//! thread may make one (it was refused LFH_WRONG_THREAD for the rest of the process). Its own process: the budget's
//! thread is the process's.

use lilyframe_host::ffi::*;

fn budget_seen() -> (u32, u64) {
    let mut s = LfhMemoryStats { size: size_of::<LfhMemoryStats>() as u32, ..Default::default() };
    // SAFETY: a writable struct as large as its size says.
    let status = unsafe { lfh_memory_stats(&mut s) };
    (status, s.budget)
}

#[test]
fn a_budget_whose_thread_ended_lets_another_thread_make_one() {
    const MB: u64 = 1 << 20;
    std::thread::spawn(|| {
        assert_eq!(lfh_set_memory_budget(64), LFH_OK);
        assert_eq!(lfh_memory_govern(), LFH_OK);
        assert_eq!(budget_seen(), (LFH_OK, 64 * MB));
    })
    .join()
    .unwrap();
    // That thread ended, its budget with it: this one may make its own, and governs it.
    assert_eq!(budget_seen(), (LFH_OK, 0), "no budget left");
    assert_eq!(lfh_set_memory_budget(32), LFH_OK);
    assert_eq!(lfh_memory_govern(), LFH_OK);
    assert_eq!(budget_seen(), (LFH_OK, 32 * MB));
    // While this one lives, another thread is still refused.
    std::thread::spawn(|| assert_eq!(lfh_set_memory_budget(16), LFH_WRONG_THREAD)).join().unwrap();

    // Past the soft limit but within the budget: the fetched images stay (an <img> compiled again would not find
    // them). The process made to hold some 200 MB, the budget a ninth above it (its soft limit is 80 % of it).
    let held = std::hint::black_box(vec![1u8; 200 << 20]);
    assert_eq!(lfh_set_memory_budget(LFH_MAX_MEMORY_BUDGET_MB), LFH_OK);
    assert_eq!(lfh_memory_govern(), LFH_OK);
    let mut s = LfhMemoryStats { size: size_of::<LfhMemoryStats>() as u32, ..Default::default() };
    // SAFETY: a writable struct as large as its size says.
    assert_eq!(unsafe { lfh_memory_stats(&mut s) }, LFH_OK);
    let budget_mb = (s.usage / MB) * 10 / 9 + 1;
    let svg = format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"><!--{}--></svg>", "x".repeat(MB as usize));
    assert!(lilyframe_host::images::put_web_image("https://example.test/kept.svg", svg.into_bytes()).is_some());
    let cached = lilyframe_host::images::web_images_bytes();
    assert_eq!(lfh_set_memory_budget(budget_mb), LFH_OK);
    for _ in 0..3 {
        assert_eq!(lfh_memory_govern(), LFH_OK);
    }
    // SAFETY: as above.
    assert_eq!(unsafe { lfh_memory_stats(&mut s) }, LFH_OK);
    assert!(s.usage > s.soft_limit && s.usage <= s.budget, "between the soft limit and the budget: {s:?}");
    assert_eq!(lilyframe_host::images::web_images_bytes(), cached, "the fetched images stay: {s:?}");
    drop(held);
}
