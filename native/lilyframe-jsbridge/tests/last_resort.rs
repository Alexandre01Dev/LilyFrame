//! A script that passed its time or its memory, and that V8 cannot stop, ends its process where that process is its host's to end
//! (`lfjs_set_last_resort`), and there alone; one that V8 stops ends nothing. Each case is a process of its own: this program again.
#![cfg(feature = "v8")]

use lilyframe_jsbridge::*;
use std::ffi::{c_char, c_int, c_void};
use std::process::Command;
use std::time::{Duration, Instant};

/// The loops V8 15.2 did not stop once its last optimizer had unrolled them (`LFJS_V8_FLAGS` gives that back here), which keep nothing.
const LOOPS: [&str; 6] = [
    "for (;;) globalThis.last = new Array(1000)",
    "for (let i = 0; i < 1e13; i++) globalThis.last = new Array(1000)",
    "let n = 0; do { globalThis.last = new Array(300).fill(n) } while (++n)",
    "const make = Array.bind(null, 1000); for (;;) globalThis.last = make()",
    "const a = Array.from({ length: 1000 }, (_, i) => i); for (;;) a.sort((x, y) => y - x)",
    "const work = (n) => { for (let i = 0; i < n; i++) globalThis.last = new Array(1000) }; for (let k = 0; k < 20000; k++) work(3); work(Infinity)",
];
const KEEPS: &str = "const kept = []; for (;;) kept.push(new Array(1000))";

/// The host's work: an operation that takes three seconds of a processor.
unsafe extern "C" fn host(_: *mut c_void, _: *mut Lfjs, op: *const c_char, length: usize, _: *const c_char, _: usize) -> c_int {
    if unsafe { std::slice::from_raw_parts(op.cast::<u8>(), length) } == b"three.seconds" {
        let began = Instant::now();
        while began.elapsed() < Duration::from_secs(3) {
            std::hint::black_box(began);
        }
    }
    0
}

unsafe extern "C" fn end(user: *mut c_void, why: c_int, amount: u64) {
    assert_eq!(user as usize, 7);
    println!("ended {why} {amount}");
    // (At once: what an exit runs would wait for V8, whose thread is in the script.)
    #[cfg(unix)]
    libc::_exit(40 + why);
    #[cfg(not(unix))]
    std::process::exit(40 + why)
}

/// What a process of this test does (`LAST_RESORT_CASE`: whether it may be ended, its budget, its memory in MB, its script).
#[test]
fn a_case() {
    let Ok(case) = std::env::var("LAST_RESORT_CASE") else { return };
    let mut parts = case.splitn(4, '|');
    let mut next = || parts.next().unwrap();
    let (mine, budget, memory, code) = (next() == "mine", next().parse().unwrap(), next().parse::<usize>().unwrap() << 20, next());
    unsafe {
        if mine {
            lfjs_set_last_resort(end, 7 as *mut c_void);
        }
        let js = lfjs_new(Some(host), std::ptr::null_mut(), memory, 1 << 20, 0);
        lfjs_set_budget(js, budget);
        let code = format!("{{ {code} }}");
        let status = lfjs_eval(js, code.as_ptr().cast(), code.len(), c"case.js".as_ptr(), 0);
        println!("went on {status}");
        lfjs_free(js);
    }
}

/// More than any of those that end by themselves takes, on a machine at work that may leave this test aside for a while.
const LONG: Duration = Duration::from_secs(240);

/// How a case's process ended: its code (None: this test ended it, after `most`), what it said, how long it took.
fn run(mine: bool, budget: u32, memory: usize, code: &str, most: Duration) -> (Option<i32>, String, Duration) {
    let case = format!("{}|{budget}|{memory}|{code}", if mine { "mine" } else { "" });
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["a_case", "--exact", "--nocapture", "--test-threads", "1"])
        .env("LAST_RESORT_CASE", case)
        .env("LFJS_V8_FLAGS", "--turboshaft-loop-unrolling")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let began = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status.code();
        }
        if began.elapsed() > most {
            child.kill().unwrap();
            child.wait().unwrap();
            break None;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let mut said = String::new();
    std::io::Read::read_to_string(&mut child.stdout.take().unwrap(), &mut said).unwrap();
    (status, said, began.elapsed())
}

#[test]
fn a_loop_that_nothing_stops_ends_its_process_two_seconds_after_its_time() {
    let mut by_the_last_resort = 0;
    for code in LOOPS {
        let (status, said, took) = run(true, 300, 64, code, LONG);
        // (V8 may stop one all the same: it is not always unrolled in time.)
        if said.contains("went on 2") {
            continue;
        }
        by_the_last_resort += 1;
        assert_eq!(status, Some(41), "{code}: {said}");
        assert!(said.contains("ended 1 300") && !said.contains("went on"), "{code}: {said}");
        // (Its time and the two seconds are a processor's: no less on the wall.)
        assert!(took >= Duration::from_millis(2300), "{code}: {took:?}");
    }
    assert!(by_the_last_resort >= 3, "{by_the_last_resort} of {}", LOOPS.len());
}

#[test]
fn one_that_fills_the_memory_ends_it_before() {
    let (status, said, _) = run(true, 0, 64, KEEPS, LONG);
    assert_eq!(status, Some(42), "{said}");
    assert!(said.contains(&format!("ended 2 {}", 64 << 20)), "{said}");
}

/// The host's work for a script, and a native function's, are not the script's: V8 stops nothing meanwhile, and does as they come back. A
/// loop that nothing stops, after it, ends its process all the same.
#[test]
fn what_the_host_does_for_a_script_is_not_counted() {
    for after in ["for (;;) globalThis.last = { a: 1 }", "let x = 0; for (;;) x = (x * 31 + 7) | 0"] {
        let (status, said, _) = run(true, 300, 64, &format!("__lily_host('three.seconds'); {after}"), LONG);
        assert!(status == Some(0) && said.contains("went on 2"), "{after}: {status:?} {said}");
    }
    let (status, said, took) = run(true, 300, 64, &format!("__lily_host('three.seconds'); {}", LOOPS[0]), LONG);
    assert!(said.contains("went on 2") || status == Some(41) && took >= Duration::from_secs(5), "{status:?} {said} {took:?}");
}

/// V8 ends the process by itself when one object asks for more than is left (an object of many names, whose table doubles): that end is
/// told too.
#[test]
fn an_end_of_v8s_own_is_told() {
    let (status, said, _) = run(true, 0, 64, "const kept = {}; for (let n = 0;; n++) kept['k' + n] = n", LONG);
    assert!(status == Some(42) && said.contains("ended 2") || status == Some(0) && said.contains("went on 2"), "{status:?}: {said}");
}

/// What V8 stops ends nothing, however long past its time it was asked; nor does a long computation under its limit.
#[test]
fn what_v8_stops_and_what_is_under_its_limits_end_nothing() {
    for (code, budget, status) in [
        ("for (;;) globalThis.last = { a: [1, 2, 3] }", 300, 2),
        ("let x = 0; for (;;) x = (x * 31 + 7) | 0", 300, 2),
        // (Three seconds of it, of the twenty an application's page has.)
        ("const until = Date.now() + 3000; let x = 0; while (Date.now() < until) for (let i = 0; i < 1e6; i++) x = (x * 31 + i) | 0; globalThis.last = x", 20_000, 0),
        ("const a = Array.from({ length: 1000 }, (_, i) => i); for (let i = 0; i < 200000; i++) a.sort((x, y) => y - x)", 20_000, 0),
    ] {
        let (ended, said, _) = run(true, budget, 64, code, LONG);
        assert_eq!(ended, Some(0), "{code}: {said}");
        assert!(said.contains(&format!("went on {status}")), "{code}: {said}");
    }
}

/// A process that is not said to be its host's is ended by nobody.
#[test]
fn a_process_that_is_somebodys_goes_on() {
    let (status, said, _) = run(false, 300, 64, LOOPS[0], Duration::from_secs(6));
    assert_eq!(status, None, "{said}");
    assert!(!said.contains("ended"), "{said}");
}
