//! Whether this machine has Arial, which the pages of many tests are set in: Windows' own file, or macOS's, the same face.
//! Without it a test cannot say anything of its page, and says so. Included by `#[path]`, as `support/lfh.rs` is.

use std::io::Write;

/// True where Arial is. Elsewhere the test that asks is named on the standard error, and returns: it did not run.
#[track_caller]
pub fn there() -> bool {
    let files = ["C:/Windows/Fonts/arial.ttf", "/System/Library/Fonts/Supplemental/Arial.ttf"];
    if files.iter().any(|file| std::path::Path::new(file).exists()) {
        return true;
    }
    let (thread, asked) = (std::thread::current(), std::panic::Location::caller());
    // (To the stream itself: the test runner keeps what `eprintln!` says of a test that passes.)
    let _ = writeln!(std::io::stderr(), "NOT RUN: {} ({asked}): no Arial on this machine", thread.name().unwrap_or("a test's thread"));
    false
}
