//! The media elements' script (src/media.js): HTMLMediaElement, Media Source Extensions and Media Capabilities over the
//! host's players. Compiled in a page's realm the first time it needs it (`__dom.mediaSetup`, 03-html.js `media()`):
//! nothing of it is read by a page without media.

/// media.js, NUL-terminated (QuickJS's JS_Eval reads one past its length).
const SOURCE: &str = concat!(include_str!(concat!(env!("OUT_DIR"), "/media.js")), "\0");

/// The script, without its NUL.
pub fn source() -> &'static str {
    &SOURCE[..SOURCE.len() - 1]
}

/// The script for QuickJS (dombind.c).
///
/// # Safety
/// `length` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfmedia_source(length: *mut usize) -> *const u8 {
    // SAFETY: the caller's out-parameter.
    unsafe { *length = source().len() };
    SOURCE.as_ptr()
}
