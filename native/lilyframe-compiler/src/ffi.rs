//! The compiler's C ABI (`include/lilyframe_compiler.h`), version 1: a static site's page compiled as
//! LilyFrameDesktop compiles it, read back as the page bundle's node records and the compiler's reports.

use crate::record::node_section;
use crate::site::{compile_site, desktop_options, viewport_root};
use std::ffi::{c_char, CStr};

pub const LFC_ABI_VERSION: u32 = 1;

/// A compiled page: its node records (the bundle's NODE section body, the page in its window) and its reports.
pub struct LfcPage {
    nodes: Vec<u8>,
    unsupported: Vec<u8>,
    warnings: Vec<u8>,
    not_drawn: Vec<u8>,
    compiled: bool,
}

fn joined(lines: &[String]) -> Vec<u8> {
    lines.join("\n").into_bytes()
}

/// The ABI version this library implements.
#[unsafe(no_mangle)]
pub extern "C" fn lfc_abi_version() -> u32 {
    LFC_ABI_VERSION
}

/// Compiles `page` (relative to `folder`, UTF-8; NULL for index.html) of the static site in `folder` for a window of
/// `width` by `height` CSS pixels. NULL when the page cannot be read; otherwise a page to free with `lfc_page_free`
/// (one that is not compiled has no nodes and says why in its unsupported report).
///
/// # Safety
/// `folder` must be a NUL-terminated UTF-8 string; `page` NULL or one.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfc_compile_site(folder: *const c_char, page: *const c_char, width: f64, height: f64) -> *mut LfcPage {
    if folder.is_null() {
        return std::ptr::null_mut();
    }
    // SAFETY: the caller passes NUL-terminated strings.
    let folder = unsafe { CStr::from_ptr(folder) }.to_string_lossy().into_owned();
    let page = if page.is_null() { "index.html".to_string() } else { unsafe { CStr::from_ptr(page) }.to_string_lossy().into_owned() };
    let result = std::panic::catch_unwind(|| {
        let mut compiled = compile_site(&folder, &page, desktop_options(width, height)).ok()?;
        let root = viewport_root(&mut compiled);
        Some(LfcPage {
            nodes: root.map(|r| node_section(&compiled.tree, r)).unwrap_or_default(),
            unsupported: joined(&compiled.unsupported),
            warnings: joined(&compiled.warnings),
            not_drawn: joined(&compiled.not_drawn),
            compiled: root.is_some(),
        })
    });
    match result {
        Ok(Some(p)) => Box::into_raw(Box::new(p)),
        _ => std::ptr::null_mut(),
    }
}

/// Whether the page was compiled (it then has nodes).
///
/// # Safety
/// `page` must come from `lfc_compile_site` and not be freed.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfc_page_compiled(page: *const LfcPage) -> bool {
    // SAFETY: a live page, as documented.
    !page.is_null() && unsafe { &*page }.compiled
}

/// Which of a page's byte strings `lfc_page_bytes` reads.
pub const LFC_NODES: u32 = 0;
pub const LFC_UNSUPPORTED: u32 = 1;
pub const LFC_WARNINGS: u32 = 2;
pub const LFC_NOT_DRAWN: u32 = 3;

/// One of the page's byte strings (`LFC_NODES`: the NODE section body; the reports: UTF-8 lines joined by `\n`),
/// valid until the page is freed; its length in `length`. NULL for an unknown kind.
///
/// # Safety
/// `page` must come from `lfc_compile_site` and not be freed; `length` must be writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfc_page_bytes(page: *const LfcPage, kind: u32, length: *mut usize) -> *const u8 {
    if page.is_null() || length.is_null() {
        return std::ptr::null();
    }
    // SAFETY: a live page and a writable length, as documented.
    let page = unsafe { &*page };
    let bytes = match kind {
        LFC_NODES => &page.nodes,
        LFC_UNSUPPORTED => &page.unsupported,
        LFC_WARNINGS => &page.warnings,
        LFC_NOT_DRAWN => &page.not_drawn,
        _ => return std::ptr::null(),
    };
    unsafe { *length = bytes.len() };
    bytes.as_ptr()
}

/// Frees a page.
///
/// # Safety
/// `page` must come from `lfc_compile_site` (or be NULL) and not be used after.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfc_page_free(page: *mut LfcPage) {
    if !page.is_null() {
        // SAFETY: a page this library made, freed once.
        drop(unsafe { Box::from_raw(page) });
    }
}
