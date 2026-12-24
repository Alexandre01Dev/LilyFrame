//! A line for a stream nobody reads any more: the browser that started a page's process may have ended, and its end of
//! the process's error stream is then closed. The line is dropped and the page goes on; std's `eprintln!` stops there.
use lilyframe_compiler::compiler::{compile, CompileOptions};
use std::process::{Command, Stdio};

const CLOSED: &str = "LILYFRAME_TEST_CLOSED_STREAM";

#[test]
fn a_line_nobody_can_read_ends_no_program() {
    // (Nobody reads what this one writes: its reader is dropped at once.)
    let mut child = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "child_compiles_a_page_and_says_so", "--ignored", "--nocapture", "--test-threads=1"])
        .env(CLOSED, "1")
        .env("LF_TRACE_MATCHED", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stderr.take());
    // It waits for this, so that its first line comes after.
    drop(child.stdin.take());
    assert!(child.wait().unwrap().success());
}

#[test]
#[ignore = "run by a_line_nobody_can_read_ends_no_program"]
fn child_compiles_a_page_and_says_so() {
    if std::env::var_os(CLOSED).is_none() {
        return;
    }
    std::io::stdin().read_line(&mut String::new()).unwrap();
    use std::io::Write;
    assert!(std::io::stderr().write_all(b"\n").is_err(), "somebody still reads the stream");
    let page = compile("<style>p { color: red }</style><p>One<p>Two", CompileOptions { best_effort: true, ..CompileOptions::default() });
    assert!(page.root.is_some());
}

/// Every library of a page's process has its own `eprintln!`, at the head of its lib.rs.
#[test]
fn no_library_writes_with_std_s() {
    let native = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    for library in ["compiler", "cronet", "embed", "jsbridge", "svg", "truetype", "ui", "webgl"] {
        let text = std::fs::read_to_string(native.join(format!("lilyframe-{library}/src/lib.rs"))).unwrap();
        let own = text.find("macro_rules! eprintln").unwrap_or_else(|| panic!("lilyframe-{library}: std's eprintln!"));
        let first = text.find("\nmod ").or_else(|| text.find("\npub mod ")).unwrap_or(text.len());
        assert!(own < first, "lilyframe-{library}: a module before its eprintln!");
    }
}
