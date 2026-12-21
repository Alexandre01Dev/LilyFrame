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
    }
    // A second context of the same display, then the first made current again.
    let c2 = Context::new(d, Options { major: 2, strict: true, robust: true }).expect("a second context");
    assert!(c2.make_current());
    assert!(!c.is_current());
    assert!(c.make_current());
}
