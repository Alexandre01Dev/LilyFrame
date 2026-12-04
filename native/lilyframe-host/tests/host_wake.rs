//! The host's wake (`pty::set_wake`) is what another thread's news calls, on every platform: a plugin's, the Electron
//! main process's answers to a page (`plugins::wake`). On Windows it was left out, and that news waited for the loop's
//! next turn: up to 5 s for a Froglet page in a FrogLight at rest.

use std::sync::atomic::{AtomicUsize, Ordering};

static WOKEN: AtomicUsize = AtomicUsize::new(0);

fn woken() {
    WOKEN.fetch_add(1, Ordering::SeqCst);
}

#[test]
fn news_from_another_thread_wakes_the_host_s_loop() {
    lilyframe_host::pty::set_wake(woken);
    let before = WOKEN.load(Ordering::SeqCst);
    std::thread::spawn(lilyframe_host::plugins::wake).join().unwrap();
    assert_eq!(WOKEN.load(Ordering::SeqCst), before + 1, "a plugin's news, from its thread");
    lilyframe_host::plugins::wake();
    assert_eq!(WOKEN.load(Ordering::SeqCst), before + 2, "and from the loop's own");
}
