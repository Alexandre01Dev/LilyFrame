//! graphic-angle's tests: where ANGLE is looked for, a missing library as an error, and (where this system has ANGLE)
//! a context drawing into a shared surface.

use graphic_angle::*;
use std::path::{Path, PathBuf};

#[test]
fn places_are_given_then_beside_the_executable_then_the_system_s() {
    let given = std::env::temp_dir().join("graphic-angle-none.dylib");
    let p = places(Some(&given));
    assert_eq!(p[0].egl, given);
    let exe_dir = std::env::current_exe().unwrap().parent().unwrap().to_path_buf();
    assert!(p[1].egl.starts_with(&exe_dir));
    #[cfg(target_os = "macos")]
    assert_eq!(p.last().unwrap().egl, PathBuf::from(SYSTEM_ANGLE));
    // A relative path, or the current folder, is never a place.
    let rel = places(Some(Path::new("libEGL.dylib")));
    assert!(rel.iter().all(|x| x.egl.is_absolute() && x.gles.is_absolute()));
    assert!(rel.iter().all(|x| x.egl.parent() != Some(Path::new(""))));
}

#[test]
fn a_missing_library_is_an_error() {
    let none = PathBuf::from("/nonexistent/graphic-angle/libANGLE-shared.dylib");
    let r = Display::open_at(&Place { egl: none.clone(), gles: none.clone() });
    assert_eq!(r.err(), Some(Error::NotFound(vec![none])));
    let r = Display::open_at(&Place { egl: PathBuf::from("rel.dylib"), gles: PathBuf::from("rel.dylib") });
    assert!(matches!(r, Err(Error::NotFound(_))));
    // A library that is not ANGLE: its first entry point is missing.
    #[cfg(target_os = "macos")]
    {
        let z = PathBuf::from("/usr/lib/libz.1.dylib");
        let r = Display::open_at(&Place { egl: z.clone(), gles: z });
        assert_eq!(r.err(), Some(Error::Missing("EGL_GetPlatformDisplayEXT")));
    }
}

#[test]
fn a_context_draws_into_a_shared_surface() {
    assert!(take_turn(std::time::Duration::from_secs(5)));
    let d = match Display::shared(None) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("skipped: {e}");
            return;
        }
    };
    assert!(d.version().contains("ANGLE"));
    let c = Context::new(d, Options::default()).expect("a context");
    assert!(c.make_current());
    let renderer = c.string(0x1F01);
    assert!(!renderer.is_empty());
    eprintln!("{} / {renderer} / {}", d.version(), c.string(0x1F02));
    #[cfg(target_os = "macos")]
    {
        let s = SharedSurface::new(&c, 4, 2).expect("a shared surface");
        let gl = c.gl();
        let mut px = vec![0u8; 4 * 2 * 4];
        // SAFETY: the context is current; the framebuffer and texture are its own.
        unsafe {
            let mut fb = 0;
            (gl.GenFramebuffers)(1, &mut fb);
            (gl.BindFramebuffer)(0x8D40, fb);
            (gl.FramebufferTexture2D)(0x8D40, 0x8CE0, 0x0DE1, s.texture(), 0);
            assert_eq!((gl.CheckFramebufferStatus)(0x8D40), 0x8CD5);
            (gl.ClearColor)(0.0, 1.0, 0.0, 1.0);
            (gl.Clear)(0x4000);
            (gl.Finish)();
            (gl.DeleteFramebuffers)(1, &fb);
        }
        assert!(s.read(&mut px));
        assert_eq!(&px[0..4], &[0, 255, 0, 255]);
        assert!(!s.io_surface().is_null());
        // The same without glFinish: the event says when the picture is whole, each one after the last.
        let mut last = 0;
        for shade in [255u8, 0, 128] {
            // SAFETY: as above.
            unsafe {
                let mut fb = 0;
                (gl.GenFramebuffers)(1, &mut fb);
                (gl.BindFramebuffer)(0x8D40, fb);
                (gl.FramebufferTexture2D)(0x8D40, 0x8CE0, 0x0DE1, s.texture(), 0);
                (gl.ClearColor)(f32::from(shade) / 255.0, 0.0, 0.0, 1.0);
                (gl.Clear)(0x4000);
                (gl.DeleteFramebuffers)(1, &fb);
            }
            let Some(drawn) = c.send() else {
                eprintln!("skipped: no shared event in this ANGLE");
                break;
            };
            assert!(drawn.event() != 0 && drawn.value() > last);
            last = drawn.value();
            assert!(drawn.wait(5_000), "never drawn");
            assert!(s.read(&mut px));
            assert_eq!(&px[0..4], &[shade, 0, 0, 255]);
        }
        // Whoever shows it says so, and may keep it past its maker.
        #[link(name = "IOSurface", kind = "framework")]
        unsafe extern "C" {
            fn IOSurfaceIncrementUseCount(s: *mut std::ffi::c_void);
            fn IOSurfaceDecrementUseCount(s: *mut std::ffi::c_void);
            fn IOSurfaceGetWidth(s: *mut std::ffi::c_void) -> usize;
        }
        // (Metal says so too, until its command buffer is over, a moment after the event.)
        let soon = |what: &dyn Fn() -> bool| (0..500).any(|_| what() || { std::thread::sleep(std::time::Duration::from_millis(10)); false });
        let raw = s.io_surface();
        assert!(soon(&|| !s.in_use()));
        // SAFETY: a live surface, then one `Kept` keeps alive.
        unsafe {
            IOSurfaceIncrementUseCount(raw);
            assert!(s.in_use());
            IOSurfaceDecrementUseCount(raw);
            assert!(!s.in_use());
            let name = s.name();
            let kept = Kept::find(name).expect("a surface that lives");
            IOSurfaceIncrementUseCount(kept.io_surface());
            assert!(s.in_use());
            IOSurfaceDecrementUseCount(kept.io_surface());
            assert!(Kept::find((name.0, name.1 + 1)).is_none());
            drop(s);
            assert_eq!(IOSurfaceGetWidth(kept.io_surface()), 4);
            assert!(Kept::find(name).is_some());
            drop(kept);
            // Gone, and its number given to another, as the system does at once: not taken for it. (One that was drawn stays
            // with its context until that draws elsewhere.)
            let gone = SharedSurface::new(&c, 4, 2).expect("a shared surface").name();
            assert!(Kept::find(gone).is_none());
            let other = SharedSurface::new(&c, 4, 2).expect("a shared surface");
            assert!(other.name().1 != gone.1 && Kept::find((other.name().0, gone.1)).is_none());
        }
    }
    // A second context of the same display, then the first made current again.
    let c2 = Context::new(d, Options { major: 2, strict: true, robust: true }).expect("a second context");
    assert!(c2.make_current());
    assert!(!c.is_current());
    assert!(c.make_current());
    release_turn();
}

#[test]
fn the_system_s_graphics_apis_come_in_its_order() {
    let order = backends();
    #[cfg(target_os = "macos")]
    assert_eq!(order[0], Backend::METAL);
    #[cfg(windows)]
    assert_eq!(order[0], Backend::D3D11);
    #[cfg(all(unix, not(target_os = "macos"), not(target_os = "ios")))]
    assert_eq!(order[0], Backend::VULKAN);
    assert!(order.iter().all(|b| b.platform != 0));
    if let Ok(d) = Display::shared(None) {
        assert_eq!(d.backend(), order[0]);
        assert_eq!(d.max_major(), 3);
        eprintln!("ANGLE on {}", d.backend().name);
    }
}

/// The first API that gives nothing is passed over for the next; none at all is an error naming each one tried.
#[test]
fn an_api_that_gives_nothing_is_passed_over() {
    let Ok(d) = Display::shared(None) else { return };
    let place = d.place().clone();
    let none = Backend { name: "nothing", platform: 0x1234, device: 0 };
    let r = Display::open_on(&place, &[none, d.backend()]);
    assert_eq!(r.as_ref().map(|x| x.backend()).ok(), Some(d.backend()));
    match Display::open_on(&place, &[none]) {
        Err(Error::NoBackend(v)) => {
            assert_eq!(v.len(), 1);
            assert_eq!(v[0].0, "nothing");
            assert!(Error::NoBackend(v.clone()).to_string().contains("nothing (ANGLE gave no display"));
        }
        other => panic!("{:?}", other.map(|x| x.backend())),
    }
    assert!(Error::NoBackend(Vec::new()).to_string().contains("no graphics API"));
}

/// Each of the system's other APIs, where ANGLE has it: a context made, cleared and read back on it.
#[test]
fn the_fallback_apis_draw_where_angle_has_them() {
    let Ok(d) = Display::shared(None) else { return };
    let place = d.place().clone();
    for &b in &backends()[1..] {
        assert!(take_turn(std::time::Duration::from_secs(5)));
        match Display::open_on(&place, &[b]) {
            Err(e) => eprintln!("{}: not there ({e})", b.name),
            Ok(other) => {
                // (A display of its own: leaked, as the process's is, since ANGLE keeps it.)
                let other: &'static Display = Box::leak(Box::new(other));
                let c = Context::new(other, Options { major: other.max_major(), strict: true, robust: true }).expect("a context");
                assert!(c.make_current());
                let gl = c.gl();
                let mut px = [0u8; 4];
                // SAFETY: the context is current; the framebuffer and renderbuffer are its own.
                unsafe {
                    let (mut fb, mut rb) = (0, 0);
                    (gl.GenFramebuffers)(1, &mut fb);
                    (gl.GenRenderbuffers)(1, &mut rb);
                    (gl.BindRenderbuffer)(0x8D41, rb);
                    (gl.RenderbufferStorage)(0x8D41, 0x8058, 1, 1); // RGBA8
                    (gl.BindFramebuffer)(0x8D40, fb);
                    (gl.FramebufferRenderbuffer)(0x8D40, 0x8CE0, 0x8D41, rb);
                    assert_eq!((gl.CheckFramebufferStatus)(0x8D40), 0x8CD5);
                    (gl.ClearColor)(1.0, 0.0, 1.0, 1.0);
                    (gl.Clear)(0x4000);
                    (gl.ReadPixels)(0, 0, 1, 1, 0x1908, 0x1401, px.as_mut_ptr().cast());
                    (gl.DeleteFramebuffers)(1, &fb);
                    (gl.DeleteRenderbuffers)(1, &rb);
                }
                assert_eq!(px, [255, 0, 255, 255], "{}", b.name);
                eprintln!("{}: draws ({} / {}, OpenGL ES {})", b.name, other.version(), c.string(0x1F01), other.max_major());
                drop(c);
            }
        }
        release_turn();
    }
}

