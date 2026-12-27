//! Two copies of the crate in one program, as a program and a library it loads have: the second is compiled into this
//! test from the same sources. Handed the first's table, it has the first's display and turn, and the context made
//! current by either is known to both. (Not with the C ABI: its names would be there twice.)
#![cfg(not(feature = "ffi"))]

use graphic_angle as first;
use std::time::Duration;

#[path = "../src/lib.rs"]
#[allow(dead_code, unused_imports)]
mod second;

/// A 1×1 framebuffer cleared to a colour in the current context, left bound.
macro_rules! target {
    ($gl:expr) => {{
        let gl = $gl;
        let (mut fb, mut rb) = (0, 0);
        // SAFETY: the context is current; the framebuffer and renderbuffer are its own.
        unsafe {
            (gl.GenFramebuffers)(1, &mut fb);
            (gl.GenRenderbuffers)(1, &mut rb);
            (gl.BindRenderbuffer)(0x8D41, rb);
            (gl.RenderbufferStorage)(0x8D41, 0x8058, 1, 1); // RGBA8
            (gl.BindFramebuffer)(0x8D40, fb);
            (gl.FramebufferRenderbuffer)(0x8D40, 0x8CE0, 0x8D41, rb);
            assert_eq!((gl.CheckFramebufferStatus)(0x8D40), 0x8CD5);
        }
    }};
}
macro_rules! clear {
    ($gl:expr, $r:expr, $b:expr) => {
        // SAFETY: the context is current, its framebuffer bound.
        unsafe {
            ($gl.ClearColor)($r, 0.0, $b, 1.0);
            ($gl.Clear)(0x4000);
        }
    };
}
macro_rules! pixel {
    ($gl:expr) => {{
        let mut px = [0u8; 4];
        // SAFETY: the context is current, its framebuffer bound; four bytes to fill.
        unsafe { ($gl.ReadPixels)(0, 0, 1, 1, 0x1908, 0x1401, px.as_mut_ptr().cast()) };
        px
    }};
}

#[test]
fn a_second_copy_takes_the_firsts_angle() {
    // What is no table of this version is refused, and changes nothing.
    // SAFETY: a null pointer, then a table's first two words, which say another version.
    unsafe {
        assert!(!second::adopt(std::ptr::null()));
        assert!(!second::adopt([99u32, 4096].as_ptr().cast()));
    }
    // SAFETY: the first copy's table, a static.
    assert!(unsafe { second::adopt(first::owner()) });
    assert!(unsafe { second::adopt(first::owner()) }, "again: the same one");
    assert_eq!(second::owner(), first::owner(), "handed on, it is the first's");

    // One turn: a thread that has it by the one keeps another thread out of the other.
    let short = Duration::from_millis(20);
    assert!(first::take_turn(short));
    std::thread::spawn(move || assert!(!second::take_turn(short))).join().unwrap();
    assert!(second::take_turn(short), "this thread has it, by either");
    second::release_turn();
    std::thread::spawn(move || {
        assert!(first::take_turn(short));
        first::release_turn();
    })
    .join()
    .unwrap();

    // One display, and one context current on the thread.
    let (a, b) = match (first::Display::shared(None), second::Display::shared(None)) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(a), Err(b)) => {
            assert_eq!(a.to_string(), b.to_string());
            eprintln!("skipped: {a}");
            return;
        }
        (a, b) => panic!("only one has a display: {:?} {:?}", a.err(), b.err()),
    };
    assert_eq!(a.handles(), b.handles());
    assert_eq!((a.version(), a.backend().name, a.max_major()), (b.version(), b.backend().name, b.max_major()));
    assert!(first::take_turn(Duration::from_secs(5)));
    let x = first::Context::new(a, first::Options::default()).expect("a context");
    let y = second::Context::new(b, second::Options::default()).expect("a context of the other copy");
    assert!(x.make_current());
    target!(x.gl());
    assert!(y.make_current() && !x.is_current());
    target!(y.gl());
    for _ in 0..2 {
        assert!(x.make_current() && !y.is_current());
        clear!(x.gl(), 1.0, 0.0);
        assert!(y.make_current() && !x.is_current());
        clear!(y.gl(), 0.0, 1.0);
    }
    assert!(x.make_current());
    assert_eq!(pixel!(x.gl()), [255, 0, 0, 255]);
    assert!(y.make_current());
    assert_eq!(pixel!(y.gl()), [0, 0, 255, 255]);
    // Let go by the one, it is no longer current for the other, whose own is made current again.
    drop(y);
    assert!(!x.is_current() && x.make_current());
    assert_eq!(pixel!(x.gl()), [255, 0, 0, 255]);
    // ANGLE's device is let go of once neither copy has a context left, whichever asks; the next context makes it again.
    // (Windows: elsewhere it is kept.)
    assert!(!first::rest() && !second::rest(), "a context is left");
    assert_eq!(pixel!(x.gl()), [255, 0, 0, 255]);
    drop(x);
    if cfg!(windows) {
        for _ in 0..2 {
            assert!(second::rest(), "none is left");
            assert!(!first::rest(), "let go of already");
            let z = first::Context::new(a, first::Options::default()).expect("a context after the device was let go of");
            assert!(z.make_current());
            target!(z.gl());
            clear!(z.gl(), 0.0, 1.0);
            assert_eq!(pixel!(z.gl()), [0, 0, 255, 255]);
        }
    }
    first::release_turn();
}

#[test]
fn a_copy_that_was_used_keeps_its_own() {
    // The first copy holds its own from here on: it cannot be handed another's.
    first::owner();
    let own = first::owner();
    // SAFETY: its own table; then a table of the same version that is not its own (a copy of its bytes, kept).
    unsafe {
        assert!(first::adopt(own));
        let other: &'static mut [u64; 16] = Box::leak(Box::new([0; 16]));
        std::ptr::copy_nonoverlapping(own.cast::<u8>(), other.as_mut_ptr().cast::<u8>(), (*own.cast::<[u32; 2]>())[1] as usize);
        assert!(!first::adopt(other.as_ptr().cast()));
    }
    assert_eq!(first::owner(), own);
}
