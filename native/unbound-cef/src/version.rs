//! What the app checks first: the API hash its headers were made with (cef_api_hash) and the version (cef_version_info).
//! Taken from include/cef_api_hash.h and include/cef_version.h at CEF commit 2b7d20b8cdcba6e4e9507a1015b8262515a196c6,
//! and checked against OBS's own libcef.dll (they answer the same).

use std::ffi::c_char;

/// CEF_API_HASH_PLATFORM for Windows.
pub const API_HASH_PLATFORM: &str = "2e66390b5f0fa21ab4667b503e76164037cd674e";
/// CEF_API_HASH_UNIVERSAL.
pub const API_HASH_UNIVERSAL: &str = "d3709fcbd6630817b73287083d5440bffffcfb0b";
/// CEF_COMMIT_HASH.
pub const COMMIT_HASH: &str = "2b7d20b8cdcba6e4e9507a1015b8262515a196c6";
/// CEF_VERSION_MAJOR, _MINOR, _PATCH, CEF_COMMIT_NUMBER, CHROME_VERSION_MAJOR, _MINOR, _BUILD, _PATCH.
pub const VERSION: [i32; 8] = [127, 145, 7, 3039, 127, 0, 6533, 120];

static PLATFORM: &[u8] = b"2e66390b5f0fa21ab4667b503e76164037cd674e\0";
static UNIVERSAL: &[u8] = b"d3709fcbd6630817b73287083d5440bffffcfb0b\0";
static COMMIT: &[u8] = b"2b7d20b8cdcba6e4e9507a1015b8262515a196c6\0";

/// 0: the platform's hash, 1: the universal one, 2: the commit; anything else: null.
#[no_mangle]
pub extern "C" fn cef_api_hash(entry: i32) -> *const c_char {
    match entry {
        0 => PLATFORM.as_ptr() as _,
        1 => UNIVERSAL.as_ptr() as _,
        2 => COMMIT.as_ptr() as _,
        _ => std::ptr::null(),
    }
}

/// The version's entries (see VERSION); 0 past them.
#[no_mangle]
pub extern "C" fn cef_version_info(entry: i32) -> i32 {
    usize::try_from(entry).ok().and_then(|i| VERSION.get(i).copied()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_are_the_headers() {
        let at = |i| unsafe { std::ffi::CStr::from_ptr(cef_api_hash(i)) }.to_str().unwrap().to_owned();
        assert_eq!(at(0), API_HASH_PLATFORM);
        assert_eq!(at(1), API_HASH_UNIVERSAL);
        assert_eq!(at(2), COMMIT_HASH);
        assert!(cef_api_hash(3).is_null());
        assert_eq!(cef_version_info(0), 127);
        assert_eq!(cef_version_info(7), 120);
        assert_eq!(cef_version_info(8), 0);
    }
}
