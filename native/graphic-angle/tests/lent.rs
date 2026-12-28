//! ANGLE on the graphics device of a program's own engine (`set_lender`): its contexts are made on that device, asked for
//! before each turn, given back when none is left, and lent again, another one, after. Needs Windows, a graphics card, and
//! ANGLE in the folder GRAPHIC_ANGLE names (or beside the test): without them it says so and passes.
#![cfg(windows)]

use graphic_angle::{Context, Display, Lender, Options, end_call, is_lent, owner, release_turn, rest, set_lender, take_turn};
use std::ffi::c_void;
use std::sync::atomic::{AtomicI32, AtomicPtr, AtomicU32, Ordering::SeqCst};
use std::time::Duration;

type Handle = *mut c_void;

static DEVICE: AtomicPtr<c_void> = AtomicPtr::new(std::ptr::null_mut());
/// How many times each was asked; and how many threads keep the engine out now.
static LENDS: AtomicU32 = AtomicU32::new(0);
static ENTERS: AtomicU32 = AtomicU32::new(0);
static BACKS: AtomicU32 = AtomicU32::new(0);
static OUT: AtomicI32 = AtomicI32::new(0);

unsafe extern "C" fn lend() -> Handle {
    LENDS.fetch_add(1, SeqCst);
    DEVICE.load(SeqCst)
}
unsafe extern "C" fn enter(hold: i32) {
    ENTERS.fetch_add(1, SeqCst);
    OUT.fetch_add(hold, SeqCst);
}
unsafe extern "C" fn leave(held: i32) {
    OUT.fetch_sub(held, SeqCst);
}
unsafe extern "C" fn back() {
    BACKS.fetch_add(1, SeqCst);
}

/// An ID3D11Device of feature level 11_0, never let go of; None without a graphics card.
fn device() -> Option<Handle> {
    unsafe extern "system" {
        fn LoadLibraryA(name: *const u8) -> Handle;
        fn GetProcAddress(module: Handle, name: *const u8) -> Handle;
    }
    type Create = unsafe extern "system" fn(Handle, i32, Handle, u32, *const i32, u32, u32, *mut Handle, *mut i32, *mut Handle) -> i32;
    // SAFETY: the system's library and its function of this name, by its C signature (hardware, one level, SDK version 7).
    unsafe {
        let module = LoadLibraryA(b"d3d11.dll\0".as_ptr());
        let create = if module.is_null() { module } else { GetProcAddress(module, b"D3D11CreateDevice\0".as_ptr()) };
        if create.is_null() {
            return None;
        }
        let (mut made, mut level, mut context) = (std::ptr::null_mut(), 0, std::ptr::null_mut());
        let null = std::ptr::null_mut();
        let ok = std::mem::transmute::<Handle, Create>(create)(null, 1, null, 0, &0xB000, 1, 7, &mut made, &mut level, &mut context);
        (ok >= 0 && !made.is_null()).then_some(made)
    }
}

/// A pixel of a context's own target cleared to green.
fn draws(c: &Context) -> bool {
    if !c.make_current() {
        return false;
    }
    let gl = c.gl();
    let mut px = [0u8; 4];
    // SAFETY: the context is current; the framebuffer and the renderbuffer are its own.
    unsafe {
        let (mut fb, mut rb) = (0, 0);
        (gl.GenFramebuffers)(1, &mut fb);
        (gl.GenRenderbuffers)(1, &mut rb);
        (gl.BindRenderbuffer)(0x8D41, rb);
        (gl.RenderbufferStorage)(0x8D41, 0x8058, 1, 1); // RGBA8
        (gl.BindFramebuffer)(0x8D40, fb);
        (gl.FramebufferRenderbuffer)(0x8D40, 0x8CE0, 0x8D41, rb);
        (gl.ClearColor)(0.0, 1.0, 0.0, 1.0);
        (gl.Clear)(0x4000);
        (gl.ReadPixels)(0, 0, 1, 1, 0x1908, 0x1401, px.as_mut_ptr().cast());
    }
    px == [0, 255, 0, 255]
}

#[test]
fn contexts_are_made_on_the_device_lent() {
    let folder = std::env::var_os("GRAPHIC_ANGLE").map(std::path::PathBuf::from);
    let Some(first) = device() else {
        eprintln!("skipped: no Direct3D 11 device");
        return;
    };
    DEVICE.store(first, SeqCst);
    assert!(!owner().is_null() && !is_lent());
    // SAFETY: the four functions are this test's.
    assert!(unsafe { set_lender(Lender { lend, enter, leave, back }) });
    assert!(!unsafe { set_lender(Lender { lend, enter, leave, back }) }, "one lender");
    let patience = Duration::from_secs(5);
    assert!(take_turn(patience));
    let d = match Display::shared(folder.as_deref()) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("skipped: {e}");
            return;
        }
    };
    assert!(is_lent() && d.max_major() == 3, "{}", d.version());
    let c = Context::new(d, Options::default()).expect("a context");
    assert!(draws(&c));
    end_call();
    // Asked at each turn: the engine may have drawn between the two.
    let asked = ENTERS.load(SeqCst);
    assert!(take_turn(patience));
    assert_eq!((ENTERS.load(SeqCst), OUT.load(SeqCst)), (asked + 1, 0));
    release_turn();

    // On another thread, the engine is kept out for the call and no longer.
    std::thread::spawn(move || {
        assert!(take_turn(patience));
        assert_eq!(OUT.load(SeqCst), 1);
        assert!(take_turn(patience));
        assert_eq!(OUT.load(SeqCst), 1, "kept out once");
        let c = Context::new(d, Options::default()).expect("a context on another thread");
        assert!(draws(&c));
        end_call();
        assert_eq!(OUT.load(SeqCst), 0);
        assert!(take_turn(patience));
        drop(c);
        release_turn();
        assert_eq!(OUT.load(SeqCst), 0);
    })
    .join()
    .unwrap();

    // The last context gone, the device is given back; the next is made on the one lent then.
    assert!(take_turn(patience));
    assert!(!rest(), "a context is left");
    drop(c);
    assert_eq!(BACKS.load(SeqCst), 0);
    assert!(rest() && !is_lent());
    assert_eq!((BACKS.load(SeqCst), LENDS.load(SeqCst)), (1, 1));
    DEVICE.store(device().expect("a second device"), SeqCst);
    let c = Context::new(d, Options::default()).expect("a context on the second device");
    assert!(is_lent() && LENDS.load(SeqCst) == 2 && draws(&c));
    drop(c);
    assert!(rest());
    // None to lend: one of ANGLE's own.
    DEVICE.store(std::ptr::null_mut(), SeqCst);
    let c = Context::new(d, Options::default()).expect("a context on a device of ANGLE's");
    assert!(!is_lent() && draws(&c));
    drop(c);
    release_turn();
}
