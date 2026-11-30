//! The runtime's channel to its host (`start` with an `on_output`, `input`): what a page's `lilyframe.node` uses.
//! Each test runs a small program on an isolate and talks to it as lilyframe-host's node.rs does.

use super::*;
use std::sync::Condvar;

/// What the programs gave their host, by program: (kind, bytes), and their exit codes.
#[derive(Default)]
struct Seen {
    output: Vec<(u32, i32, Vec<u8>)>,
    exits: Vec<(u32, i32)>,
}

static SEEN: Mutex<Option<Seen>> = Mutex::new(None);
static CHANGED: Condvar = Condvar::new();

fn with_seen<T>(f: impl FnOnce(&mut Seen) -> T) -> T {
    let mut guard = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let out = f(guard.get_or_insert_with(Seen::default));
    CHANGED.notify_all();
    out
}

unsafe extern "C" fn on_output(_: *mut c_void, id: u32, kind: i32, bytes: *const u8, length: usize) {
    // SAFETY: the runtime's bytes, valid for the call.
    let data = if length == 0 { Vec::new() } else { unsafe { std::slice::from_raw_parts(bytes, length) }.to_vec() };
    with_seen(|s| s.output.push((id, kind, data)));
}

unsafe extern "C" fn on_exit(_: *mut c_void, id: u32, code: i32) {
    with_seen(|s| s.exits.push((id, code)));
}

/// Waits (10 s at most) until `done` holds for what was seen; panics otherwise.
fn wait_for(what: &str, done: impl Fn(&Seen) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut guard = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        if done(guard.get_or_insert_with(Seen::default)) {
            return;
        }
        let left = deadline.saturating_duration_since(Instant::now());
        assert!(!left.is_zero(), "timed out waiting for {what}");
        guard = CHANGED.wait_timeout(guard, left).unwrap_or_else(|e| e.into_inner()).0;
    }
}

fn exit_of(id: u32) -> Option<i32> {
    with_seen(|s| s.exits.iter().find(|e| e.0 == id).map(|e| e.1))
}

/// What program `id` gave of `kind`, concatenated.
fn bytes_of(id: u32, kind: i32) -> Vec<u8> {
    with_seen(|s| s.output.iter().filter(|o| o.0 == id && o.1 == kind).flat_map(|o| o.2.clone()).collect())
}

/// Its messages, each as its JSON.
fn messages_of(id: u32) -> Vec<String> {
    with_seen(|s| s.output.iter().filter(|o| o.0 == id && o.1 == OUT_MESSAGE).map(|o| String::from_utf8_lossy(&o.2).into_owned()).collect())
}

/// Starts `source` (written to a file of its own) with `options` (JSON members besides `main`).
fn start_program(name: &str, source: &str, options: &str) -> u32 {
    let dir = std::env::temp_dir().join(format!("lfjs-node-channel-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let main = dir.join(name);
    std::fs::write(&main, source).unwrap();
    let options = format!("{{\"main\":{},{options}}}", crate::json::quote(&main.to_string_lossy()));
    let id = start(&options, Some(on_exit), Some(on_output), std::ptr::null_mut());
    assert_ne!(id, 0, "{name} did not start");
    id
}

#[test]
fn stdin_and_stdout_cross_the_channel() {
    let id = start_program(
        "echo.js",
        "process.stdin.setEncoding('utf8');\n\
         let all = '';\n\
         process.stdin.on('data', (t) => { all += t; process.stdout.write(t.toUpperCase()); });\n\
         process.stdin.on('end', () => { console.error('read ' + all.length); });\n",
        "\"stdio\":\"pipe\"",
    );
    assert!(input(id, IN_STDIN, b"hello ".to_vec()));
    assert!(input(id, IN_STDIN, "wörld".as_bytes().to_vec()));
    wait_for("the echo", |s| s.output.iter().filter(|o| o.0 == id && o.1 == OUT_STDOUT).map(|o| o.2.len()).sum::<usize>() >= 12);
    assert!(input(id, IN_STDIN_END, Vec::new()));
    wait_for("the end", |s| s.exits.iter().any(|e| e.0 == id));
    assert_eq!(String::from_utf8(bytes_of(id, OUT_STDOUT)).unwrap(), "HELLO WÖRLD");
    assert_eq!(String::from_utf8(bytes_of(id, OUT_STDERR)).unwrap(), "read 11\n");
    assert_eq!(exit_of(id), Some(0), "stdin's end left nothing to wait for");
    assert!(!input(id, IN_STDIN, b"late".to_vec()), "an ended program takes nothing");
}

#[test]
fn messages_go_both_ways_and_disconnect_ends_the_program() {
    let id = start_program(
        "ipc.js",
        "if (!process.connected || typeof process.send !== 'function') throw new Error('no channel');\n\
         process.on('message', (m) => {\n\
           process.send({ got: m, twice: m.n * 2 });\n\
           if (m.last) process.disconnect();\n\
         });\n\
         process.on('disconnect', () => console.log('disconnected ' + process.connected));\n",
        "\"ipc\":true",
    );
    assert!(input(id, IN_MESSAGE, br#"{"n":21}"#.to_vec()));
    assert!(input(id, IN_MESSAGE, br#"{"n":1,"last":true}"#.to_vec()));
    wait_for("the end", |s| s.exits.iter().any(|e| e.0 == id));
    assert_eq!(messages_of(id), [r#"{"got":{"n":21},"twice":42}"#, r#"{"got":{"n":1,"last":true},"twice":2}"#]);
    assert!(with_seen(|s| s.output.iter().any(|o| o.0 == id && o.1 == OUT_DISCONNECT)), "the program's disconnect is told");
    assert_eq!(String::from_utf8(bytes_of(id, OUT_STDOUT)).unwrap(), "disconnected false\n");
    assert_eq!(exit_of(id), Some(0));
}

#[test]
fn a_message_listener_keeps_the_program_alive_until_the_host_disconnects() {
    let id = start_program(
        "listener.js",
        "process.on('message', () => {});\n\
         process.on('disconnect', () => console.log('bye'));\n",
        "\"ipc\":true",
    );
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(exit_of(id), None, "listening for messages keeps it alive, as in Node");
    assert!(input(id, IN_DISCONNECT, Vec::new()));
    wait_for("the end", |s| s.exits.iter().any(|e| e.0 == id));
    assert_eq!(String::from_utf8(bytes_of(id, OUT_STDOUT)).unwrap(), "bye\n");
    assert_eq!(exit_of(id), Some(0));
}

#[test]
fn unref_lets_a_listening_program_end() {
    let id = start_program("unref.js", "process.on('message', () => {});\nprocess.channel.unref();\n", "\"ipc\":true");
    wait_for("the end", |s| s.exits.iter().any(|e| e.0 == id));
    assert_eq!(exit_of(id), Some(0));
}

#[test]
fn without_ipc_there_is_no_channel_and_output_still_comes() {
    let id = start_program(
        "plain.js",
        "console.log(typeof process.send, process.connected);\nconsole.error('to stderr');\nprocess.exitCode = 3;\n",
        "\"name\":\"plain\"",
    );
    wait_for("the end", |s| s.exits.iter().any(|e| e.0 == id));
    assert_eq!(String::from_utf8(bytes_of(id, OUT_STDOUT)).unwrap(), "undefined false\n");
    assert_eq!(String::from_utf8(bytes_of(id, OUT_STDERR)).unwrap(), "to stderr\n");
    assert_eq!(exit_of(id), Some(3));
}

#[test]
fn a_stdin_nobody_reads_does_not_keep_the_program_alive() {
    let id = start_program("unread.js", "setTimeout(() => console.log('done'), 20);\n", "\"stdio\":\"pipe\"");
    wait_for("the end", |s| s.exits.iter().any(|e| e.0 == id));
    assert_eq!(String::from_utf8(bytes_of(id, OUT_STDOUT)).unwrap(), "done\n");
}

#[test]
fn stop_ends_a_program_that_waits_for_messages() {
    let id = start_program("waits.js", "process.on('message', () => {});\n", "\"ipc\":true");
    std::thread::sleep(Duration::from_millis(100));
    stop(id);
    wait_for("the end", |s| s.exits.iter().any(|e| e.0 == id));
    assert_eq!(exit_of(id), Some(143));
}
