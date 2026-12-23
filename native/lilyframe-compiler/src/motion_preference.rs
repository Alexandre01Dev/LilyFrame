//! `prefers-reduced-motion`: whether the user asked the system to show less motion (macOS: System Settings,
//! Accessibility, Motion; Windows: Settings, Accessibility, Visual effects, Animation effects off). Asked by the style
//! sheets (cascade.rs) and by the scripts' matchMedia (the host tells the bridge). As the colour scheme (site.rs): one
//! answer for the process, the system's as last read unless the host chose one. A system this file cannot ask (Linux,
//! Android, iOS) answers that nothing was asked for: `no-preference`.

use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

/// The host's choice: 0 none (the system's), 1 no preference, 2 less motion.
static CHOSEN: AtomicU8 = AtomicU8::new(0);
/// The system's setting as last read: 0 not yet, 1 no preference, 2 less motion.
static SYSTEM: AtomicU8 = AtomicU8::new(0);

/// Answers less motion (`Some(true)`), no preference (`Some(false)`) or the system's setting (`None`) from now on, for
/// every page the process shows (FrogLight's --reduced-motion).
pub fn set_reduced_motion(reduced: Option<bool>) {
    CHOSEN.store(match reduced {
        None => 0,
        Some(false) => 1,
        Some(true) => 2,
    }, Relaxed);
}

/// Whether pages are to show less motion: the host's choice, else the system's setting as last read.
pub fn reduced_motion() -> bool {
    match (CHOSEN.load(Relaxed), SYSTEM.load(Relaxed)) {
        (0, 0) => reduced_motion_now(),
        (0, system) => system == 2,
        (chosen, _) => chosen == 2,
    }
}

/// `reduced_motion`, the system's setting read again first (a host that follows it while a page runs).
pub fn reduced_motion_now() -> bool {
    match CHOSEN.load(Relaxed) {
        0 => {
            let reduced = system_setting();
            SYSTEM.store(if reduced { 2 } else { 1 }, Relaxed);
            reduced
        }
        chosen => chosen == 2,
    }
}

fn system_setting() -> bool {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn SystemParametersInfoW(action: u32, wide: u32, data: *mut std::ffi::c_void, change: u32) -> i32;
        }
        const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;
        let mut animated = 1i32;
        // SAFETY: the action fills one BOOL, `animated`.
        let read = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut animated).cast(), 0) };
        read != 0 && animated == 0
    }
    #[cfg(target_os = "macos")]
    {
        macos_flag(c"reduceMotion", c"com.apple.universalaccess")
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    false
}

/// A yes-or-no preference of the user's: `key` of `application`, false when it was never set.
#[cfg(target_os = "macos")]
fn macos_flag(key: &std::ffi::CStr, application: &std::ffi::CStr) -> bool {
    use std::ffi::{c_char, c_void};
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringCreateWithCString(allocator: *const c_void, text: *const c_char, encoding: u32) -> *const c_void;
        fn CFPreferencesAppSynchronize(application: *const c_void) -> u8;
        fn CFPreferencesGetAppBooleanValue(key: *const c_void, application: *const c_void, valid: *mut u8) -> u8;
        fn CFRelease(object: *const c_void);
    }
    const UTF8: u32 = 0x0800_0100;
    // SAFETY: NUL-terminated names; the two strings created here are released here, asked with only when both are there.
    unsafe {
        let key = CFStringCreateWithCString(std::ptr::null(), key.as_ptr(), UTF8);
        let application = CFStringCreateWithCString(std::ptr::null(), application.as_ptr(), UTF8);
        let mut valid = 0;
        let mut set = false;
        if !key.is_null() && !application.is_null() {
            CFPreferencesAppSynchronize(application);
            set = CFPreferencesGetAppBooleanValue(key, application, &mut valid) != 0 && valid != 0;
        }
        for object in [key, application] {
            if !object.is_null() {
                CFRelease(object);
            }
        }
        set
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use std::process::Command;

    /// The user's own setting is only read; a setting of this test's own, in a file of its own, is turned on and off.
    #[test]
    fn a_preference_is_read_as_the_system_has_it() {
        let asked = |domain: &str, key: &str| {
            let out = Command::new("/usr/bin/defaults").args(["read", domain, key]).output().expect("defaults");
            out.status.success() && String::from_utf8_lossy(&out.stdout).trim() == "1"
        };
        set_reduced_motion(None);
        assert_eq!(reduced_motion_now(), asked("com.apple.universalaccess", "reduceMotion"));

        let file = std::env::temp_dir().join(format!("lilyframe-motion-{}", std::process::id()));
        let domain = std::ffi::CString::new(file.to_str().unwrap()).unwrap();
        assert!(!macos_flag(c"reduceMotion", &domain), "never set");
        for on in [true, false] {
            let value = if on { "true" } else { "false" };
            let done = Command::new("/usr/bin/defaults").arg("write").arg(&file).args(["reduceMotion", "-bool", value]).status().expect("defaults");
            assert!(done.success());
            assert_eq!(macos_flag(c"reduceMotion", &domain), on);
        }
        let _ = std::fs::remove_file(file.with_extension("plist"));
    }
}
