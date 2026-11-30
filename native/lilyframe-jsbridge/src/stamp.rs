//! The bridge's build stamp (build.rs's LFJS_SOURCE_STAMP): the last LilyFrame commit that touched
//! native/lilyframe-jsbridge when this library was built, with `-dirty` after it when that folder had changes not
//! committed, or `unknown` (no git, or git failed). Every engine's library carries it.
//!
//! unbound-electron reads it from the library's bytes, after its marker, without loading the library
//! (lib/bridge-check.cjs). When it runs from a checkout, it warns if the bridge lacks commits that touched the folder.

use std::ffi::c_char;

/// The marker, the stamp and a NUL, kept whole in the library (`#[used]`): the marker is what unbound-electron looks
/// for, and lfjs_source_stamp gives what follows it.
#[used]
static CARRIED: &str = concat!("lilyframe-jsbridge-source-stamp:", env!("LFJS_SOURCE_STAMP"), "\0");
const MARKER: usize = "lilyframe-jsbridge-source-stamp:".len();

/// The build stamp, as a C string (static, UTF-8): a commit's 40 hex digits, the same with `-dirty`, or `unknown`.
#[unsafe(no_mangle)]
pub extern "C" fn lfjs_source_stamp() -> *const c_char {
    CARRIED[MARKER..].as_ptr().cast()
}

/// The build stamp, without its NUL.
pub fn source_stamp() -> &'static str {
    &CARRIED[MARKER..CARRIED.len() - 1]
}

#[cfg(test)]
mod tests {
    /// A commit (and `-dirty`) or `unknown`, the same through the C export, and the marker before it in the library.
    #[test]
    fn the_library_carries_its_build_stamp() {
        let s = super::source_stamp();
        let commit = s.len() >= 40 && s.as_bytes()[..40].iter().all(u8::is_ascii_hexdigit) && matches!(&s[40..], "" | "-dirty");
        assert!(s == "unknown" || commit, "a stamp of neither form: {s:?}");
        let c = unsafe { std::ffi::CStr::from_ptr(super::lfjs_source_stamp()) };
        assert_eq!(c.to_str(), Ok(s));
        assert!(super::CARRIED.starts_with("lilyframe-jsbridge-source-stamp:") && super::CARRIED.ends_with('\0'));
    }
}
