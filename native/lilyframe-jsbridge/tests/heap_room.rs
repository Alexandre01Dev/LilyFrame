//! A page's memory passed by one object that asks for much at once stops its script, and ends nobody's program. Each case is a process of
//! its own, this program again: V8 that lacks memory ends the process it is in.
#![cfg(feature = "v8")]

use lilyframe_jsbridge::*;
use std::process::Command;

/// What a process of this test does (`HEAP_ROOM_CASE`: its script, in a world of 64 MB).
#[test]
fn a_case() {
    let Ok(code) = std::env::var("HEAP_ROOM_CASE") else { return };
    unsafe {
        let js = lfjs_new(None, std::ptr::null_mut(), 64 << 20, 1 << 20, 0);
        let code = format!("{{ {code} }}");
        println!("went on {}", lfjs_eval(js, code.as_ptr().cast(), code.len(), c"case.js".as_ptr(), 0));
        lfjs_free(js);
    }
}

/// A page's memory passed by a table that doubles (an object of many names, a Map, a Set), from whatever it held before: our limit stops
/// its script, and V8 does not end the program, which is somebody's here.
#[test]
fn a_table_that_doubles_past_the_limit_ends_no_program() {
    let grows = [
        "const o = {}; for (let n = 0;; n++) o['k' + n] = n",
        "const m = new Map(); for (let n = 0;; n++) m.set(n, n)",
        "const s = new Set(); for (let n = 0;; n++) s.add('k' + n)",
    ];
    let mut ended = Vec::new();
    for first in [0, 10, 20, 30, 40, 48] {
        for more in grows {
            let code = format!("const kept = []; while (kept.length < {first} * 42) kept.push(Array.from({{ length: 500 }}, (_, i) => ({{ i, next: null }}))); {more}");
            let done = Command::new(std::env::current_exe().unwrap())
                .args(["a_case", "--exact", "--nocapture", "--test-threads", "1"])
                .env("HEAP_ROOM_CASE", code)
                .output()
                .unwrap();
            let said = String::from_utf8_lossy(&done.stdout);
            if !done.status.success() || !said.contains(&format!("went on {LFJS_INTERRUPTED}")) {
                ended.push(format!("{first} MB, {more}: {:?} {}", done.status, said.trim()));
            }
        }
    }
    assert!(ended.is_empty(), "{} of 18: {ended:#?}", ended.len());
}
