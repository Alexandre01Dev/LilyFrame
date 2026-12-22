//! A break in long work: between two of its steps, the program that asked for it may draw a frame (the page scrolled
//! while it is laid out). Nothing of the work in progress is given to it.

use std::sync::OnceLock;

static BREAK: OnceLock<fn()> = OnceLock::new();

/// What is called between two steps, from now on: once for the process, cheap when nothing is due.
pub fn on_break(f: fn()) {
    let _ = BREAK.set(f);
}

/// A step ended.
#[inline]
pub(crate) fn step() {
    if let Some(f) = BREAK.get() {
        f();
    }
}
