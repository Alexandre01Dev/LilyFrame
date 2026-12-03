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
}
