//! The user's language as the system says it, for the pages' `navigator.language` (a BCP 47 tag: `fr-FR`).

use std::sync::OnceLock;

/// The first of the user's languages: macOS's preferred ones and Windows' user locale; elsewhere, or when they say
/// nothing, `LC_ALL`, `LC_MESSAGES` or `LANG`; else en-US, Chromium's default.
pub fn system() -> &'static str {
    static LANGUAGE: OnceLock<String> = OnceLock::new();
    LANGUAGE.get_or_init(|| {
        let from_environment = || {
            let set = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
            set("LC_ALL").or_else(|| set("LC_MESSAGES")).or_else(|| set("LANG")).as_deref().and_then(tag)
        };
        platform().as_deref().and_then(tag).or_else(from_environment).unwrap_or_else(|| "en-US".into())
    })
}

/// A language as the system writes it (`fr_FR.UTF-8`, `fr-FR`, `C`) as a BCP 47 tag: None for one that names none.
pub fn tag(name: &str) -> Option<String> {
    let name = name.split(['.', '@']).next().unwrap_or("").replace('_', "-");
    let mut parts = name.split('-');
    let language = parts.next().filter(|l| (2..=8).contains(&l.len()) && l.bytes().all(|b| b.is_ascii_alphabetic()))?;
    let mut out = language.to_ascii_lowercase();
    if out == "posix" {
        return None;
    }
    for part in parts {
        if part.is_empty() || part.len() > 8 || !part.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return None;
        }
        out.push('-');
        // (A region in capitals, a script with its first letter so.)
        match part.len() {
            2 => out.push_str(&part.to_ascii_uppercase()),
            4 if part.bytes().all(|b| b.is_ascii_alphabetic()) => {
                out.push_str(&part[..1].to_ascii_uppercase());
                out.push_str(&part[1..].to_ascii_lowercase());
            }
            _ => out.push_str(part),
        }
    }
    Some(out)
}

#[cfg(target_os = "macos")]
fn platform() -> Option<String> {
    use std::ffi::{CStr, c_char, c_void};
    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFLocaleCopyPreferredLanguages() -> *const c_void;
        fn CFArrayGetCount(array: *const c_void) -> isize;
        fn CFArrayGetValueAtIndex(array: *const c_void, index: isize) -> *const c_void;
        fn CFStringGetCString(string: *const c_void, buffer: *mut c_char, size: isize, encoding: u32) -> u8;
        fn CFRelease(object: *const c_void);
    }
    const UTF8: u32 = 0x0800_0100;
    let mut buffer = [0 as c_char; 64];
    // SAFETY: the array is ours to release (a Copy function's), its strings live as long as it; the buffer's size is told.
    let read = unsafe {
        let languages = CFLocaleCopyPreferredLanguages();
        if languages.is_null() {
            return None;
        }
        let read = CFArrayGetCount(languages) > 0
            && CFStringGetCString(CFArrayGetValueAtIndex(languages, 0), buffer.as_mut_ptr(), buffer.len() as isize, UTF8) != 0;
        CFRelease(languages);
        read
    };
    // SAFETY: CFStringGetCString ends what it writes with a zero.
    read.then(|| unsafe { CStr::from_ptr(buffer.as_ptr()) }.to_string_lossy().into_owned())
}

#[cfg(windows)]
fn platform() -> Option<String> {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetUserDefaultLocaleName(name: *mut u16, size: i32) -> i32;
    }
    let mut name = [0u16; 85];
    // SAFETY: the buffer's size is told (LOCALE_NAME_MAX_LENGTH); the length back counts the ending zero.
    let length = unsafe { GetUserDefaultLocaleName(name.as_mut_ptr(), name.len() as i32) };
    (length > 1).then(|| String::from_utf16_lossy(&name[..length as usize - 1]))
}

#[cfg(not(any(target_os = "macos", windows)))]
fn platform() -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_system_language_is_a_tag() {
        for (name, expected) in [
            ("fr_FR.UTF-8", Some("fr-FR")),
            ("en-us", Some("en-US")),
            ("zh-hans-CN", Some("zh-Hans-CN")),
            ("de", Some("de")),
            ("ca_ES@valencia", Some("ca-ES")),
            ("es-419", Some("es-419")),
            ("C", None),
            ("C.UTF-8", None),
            ("POSIX", None),
            ("", None),
            ("fr\"-x", None),
        ] {
            assert_eq!(tag(name).as_deref(), expected, "{name}");
        }
        assert_eq!(tag(system()).as_deref(), Some(system()));
    }
}
