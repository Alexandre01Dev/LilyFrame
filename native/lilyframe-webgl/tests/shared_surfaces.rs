//! macOS: a canvas's picture handed over in an IOSurface (`shared`): the same pixels as the copy gives, in a surface that
//! nobody shows, and by copy again when all are shown. A file of its own: the secret is the whole process's.
#![cfg(target_os = "macos")]

mod common;
use common::*;
use lilyframe_webgl::shared::{self, MARK, Texture, WANTED};
use lilyframe_webgl::{Pages, Ret};
use std::ffi::c_void;

#[link(name = "IOSurface", kind = "framework")]
unsafe extern "C" {
    fn IOSurfaceIncrementUseCount(s: *mut c_void);
    fn IOSurfaceDecrementUseCount(s: *mut c_void);
    fn IOSurfaceLock(s: *mut c_void, options: u32, seed: *mut u32) -> i32;
    fn IOSurfaceUnlock(s: *mut c_void, options: u32, seed: *mut u32) -> i32;
    fn IOSurfaceGetBaseAddress(s: *mut c_void) -> *const u8;
    fn IOSurfaceGetBytesPerRow(s: *mut c_void) -> usize;
}
#[link(name = "objc")]
unsafe extern "C" {
    fn sel_registerName(name: *const std::ffi::c_char) -> *mut c_void;
    fn objc_msgSend();
}

const SIDE: usize = 16;

/// The rows of `t`'s surface, once its event says they are whole.
fn read(t: Texture) -> Vec<u8> {
    let (s, _kept) = t.open().expect("a surface that lives");
    let s = s as *mut c_void;
    // SAFETY: what `open` gave, kept: a live event and a live surface of SIDE by SIDE pixels, locked while read.
    unsafe {
        let wait: unsafe extern "C" fn(*mut c_void, *mut c_void, u64, u64) -> i8 =
            std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        assert!(
            wait(t.ready.0 as *mut c_void, sel_registerName(c"waitUntilSignaledValue:timeoutMS:".as_ptr()), t.ready.1, 5_000)
                != 0
        );
        assert_eq!(IOSurfaceLock(s, 1, std::ptr::null_mut()), 0);
        let (base, row) = (IOSurfaceGetBaseAddress(s), IOSurfaceGetBytesPerRow(s));
        let rows = (0..SIDE).flat_map(|y| std::slice::from_raw_parts(base.add(y * row), SIDE * 4).to_vec()).collect();
        IOSurfaceUnlock(s, 1, std::ptr::null_mut());
        rows
    }
}

/// The frame's picture as its canvas's box is given it: a texture, or its pixels.
fn shown(p: &mut Pages, id: f64) -> Result<Texture, Vec<u8>> {
    let mut px = vec![0u8; SIDE * SIDE * 4];
    assert_eq!(call(p, id, "present", vec![A::B(&mut px, 1), A::N(2.0), A::N(2.0)]), Ret::Bool(true));
    shared::marked(&px).ok_or(px)
}

/// Two halves of two colours (the bottom one `a`).
fn draw(p: &mut Pages, id: f64, a: [f64; 4], b: [f64; 4]) {
    let mut n = |name: &str, v: &[f64]| call(p, id, name, v.iter().map(|&x| A::N(x)).collect());
    n("disable", &[0x0C11 as f64]);
    n("clearColor", &b);
    n("clear", &[16384.0]);
    n("enable", &[0x0C11 as f64]);
    n("scissor", &[0.0, 0.0, SIDE as f64, SIDE as f64 / 2.0]);
    n("clearColor", &a);
    n("clear", &[16384.0]);
}

#[test]
fn a_canvas_s_picture_goes_by_the_graphics_card() {
    // (alpha, premultipliedAlpha, WebGL version)
    let kinds = [(1.0, 1.0, 2.0), (1.0, 0.0, 2.0), (0.0, 1.0, 2.0), (1.0, 1.0, 1.0), (0.0, 1.0, 1.0)];
    let mut p = Pages::default();
    let make = |p: &mut Pages, (alpha, premultiplied, version): (f64, f64, f64)| {
        let side = SIDE as f64;
        match call(p, 0.0, "create", [side, side, version, alpha, 1.0, 0.0, 1.0, premultiplied, 0.0].map(A::N).into()) {
            Ret::Nums(v) => Some(v[0]),
            _ => None,
        }
    };
    let (half, dark) = ([0.5, 0.25, 0.0, 0.5], [0.0, 0.1, 0.2, 0.25]);
    // By copy, as nobody asked for textures yet.
    let mut copies = Vec::new();
    for kind in kinds {
        let Some(id) = make(&mut p, kind) else {
            eprintln!("skipped: no executor on this system");
            return;
        };
        draw(&mut p, id, half, dark);
        copies.push(shown(&mut p, id).expect_err("nobody asked for a texture"));
    }
    // SAFETY: this file's only test: no other thread of the process reads the environment.
    unsafe { std::env::set_var(WANTED, "0123456789abcdef0123456789abcdef") };
    for (kind, copy) in kinds.into_iter().zip(&copies) {
        let id = make(&mut p, kind).unwrap();
        draw(&mut p, id, half, dark);
        let texture = shown(&mut p, id).expect("a texture");
        assert!(read(texture) == *copy, "{kind:?}: {:?} is not {:?}", &read(texture)[..4], &copy[..4]);
        // (A script that reads its canvas is given pixels.)
        draw(&mut p, id, half, dark);
        let mut px = vec![0u8; SIDE * SIDE * 4];
        assert_eq!(call(&mut p, id, "present", vec![A::B(&mut px, 1), A::N(0.0)]), Ret::Bool(true));
        assert!(px == *copy);
    }

    // One that is shown is not drawn into: another each time, six at most, then by copy; and one again once let go of.
    let id = make(&mut p, kinds[2]).unwrap();
    let mut held: Vec<Texture> = Vec::new();
    let of = |n: usize| [n as f64 * 20.0 / 255.0, 0.0, 0.0, 1.0];
    for n in 0..6 {
        draw(&mut p, id, of(n), of(n));
        let t = shown(&mut p, id).expect("a texture");
        assert!(held.iter().all(|h| h.serial != t.serial), "drawn in one that is shown");
        let (s, kept) = t.open().unwrap();
        // SAFETY: a live surface.
        unsafe { IOSurfaceIncrementUseCount(s as *mut c_void) };
        drop(kept);
        held.push(t);
    }
    draw(&mut p, id, of(9), of(9));
    let px = shown(&mut p, id).expect_err("all are shown");
    assert_eq!(px[..4], [180, 0, 0, 255]);
    for (n, t) in held.iter().enumerate() {
        assert_eq!(read(*t)[0], n as u8 * 20, "picture {n} is still its own");
    }
    let (s, kept) = held[3].open().unwrap();
    // SAFETY: a live surface.
    unsafe { IOSurfaceDecrementUseCount(s as *mut c_void) };
    drop(kept);
    draw(&mut p, id, of(9), of(9));
    let t = shown(&mut p, id).expect("a texture");
    assert_eq!((t.serial, read(t)[0]), (held[3].serial, 180));

    // At rest, those that nobody shows are given back, but not the last picture; the next frame is drawn as any other.
    // SAFETY: a live surface.
    unsafe { IOSurfaceDecrementUseCount(held[0].open().unwrap().0 as *mut c_void) };
    p.rest();
    assert!(held[0].open().is_none(), "nobody shows it");
    assert!(held[1].open().is_some() && t.open().is_some(), "shown, and the last one");
    assert_eq!(read(t)[0], 180);
    draw(&mut p, id, of(5), of(3));
    let (after, t) = (shown(&mut p, id).expect("a texture"), t);
    assert_eq!((read(after)[0], read(after)[SIDE * SIDE * 4 - 4]), (60, 100), "drawn whole after the rest");
    assert_eq!(read(t)[0], if after.serial == t.serial { 60 } else { 180 });

    // Kept past its context; gone with who kept it.
    let t = after;
    let kept = t.open().unwrap();
    drop(p);
    assert_eq!(read(t)[0], 60);
    drop(kept);
    let gone = (0..500).any(|_| {
        t.open().is_none() || {
            std::thread::sleep(std::time::Duration::from_millis(10));
            false
        }
    });
    assert!(gone, "the surface outlives all who kept it");

    // Another's bytes are no mark.
    let mut px = vec![1u8; MARK];
    assert_eq!(shared::marked(&px), None);
    assert!(shared::mark(&mut px, t) && shared::marked(&px) == Some(t));
    assert!(!shared::mark(&mut px[..MARK - 1], t));
}
