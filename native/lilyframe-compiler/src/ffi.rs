//! The compiler's C ABI (`include/lilyframe_compiler.h`), version 2: a static site's page compiled as
//! LilyFrameDesktop compiles it, read back as the page bundle's node records, its states' sections and the compiler's
//! reports.

use crate::compiler::CompiledPage;
use crate::node::NodeId;
use crate::record::node_section;
use crate::site::{compile_site, desktop_options, viewport_root};
use crate::states::state_sections;
use std::cell::{OnceCell, RefCell};
use std::ffi::{c_char, CStr};

pub const LFC_ABI_VERSION: u32 = 2;

/// A compiled page: its node records (the bundle's NODE section body, the page in its window), its reports, and what
/// its states are made from (their sections made when first read).
pub struct LfcPage {
    nodes: Vec<u8>,
    unsupported: Vec<u8>,
    warnings: Vec<u8>,
    not_drawn: Vec<u8>,
    compiled: bool,
    page: RefCell<CompiledPage>,
    root: Option<NodeId>,
    size: (f64, f64),
    states: OnceCell<(Vec<u8>, Vec<u8>)>,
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
        let mut root = viewport_root(&mut compiled);
        // A tree the core could not be handed flattened (audit of 2026-11-25, N6): not compiled, and why.
        if let Some(why) = root.and_then(|r| crate::record::core_refusal(&compiled.tree, r)) {
            compiled.unsupported.push(why);
            root = None;
        }
        // A state or a width giving an element past the core's depth what flattening would lose: not compiled either,
        // and why. It failed open before (M-1-bis): the sections came empty, the page shown as at rest at every width
        // (@media { opacity: 0 } reached by a resize drew what flattening put beside). So the sections are made here.
        let states = OnceCell::new();
        if let Some(r) = root {
            let s = state_sections(&mut compiled, r, width, height);
            match s.refusal {
                Some(why) => {
                    compiled.unsupported.push(why);
                    root = None;
                }
                None => {
                    let _ = states.set((s.stat(), s.mdia()));
                }
            }
        }
        Some(LfcPage {
            nodes: root.map(|r| node_section(&compiled.tree, r)).unwrap_or_default(),
            unsupported: joined(&compiled.unsupported),
            warnings: joined(&compiled.warnings),
            not_drawn: joined(&compiled.not_drawn),
            compiled: root.is_some(),
            page: RefCell::new(compiled),
            root,
            size: (width, height),
            states,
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
pub const LFC_STATES: u32 = 4;
pub const LFC_MEDIA: u32 = 5;

/// One of the page's byte strings (`LFC_NODES`: the NODE section body; `LFC_STATES`, `LFC_MEDIA`: the STAT and MDIA
/// section bodies, made with the page, which may take seconds on a large page with media queries (a state or a width
/// refused makes the page not compiled: M-1-bis);
/// the reports: UTF-8 lines joined by `\n`), valid until the page is freed; its length in `length`. NULL for an
/// unknown kind.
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
        LFC_STATES | LFC_MEDIA => {
            let (stat, mdia) = page.states.get_or_init(|| {
                let Some(root) = page.root else { return (Vec::new(), Vec::new()) };
                let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let s = state_sections(&mut page.page.borrow_mut(), root, page.size.0, page.size.1);
                    // A state or a width giving an element past the core's depth what flattening would lose: none of
                    // them (the page stays as it was accepted at rest; the C# bundle is refused).
                    if s.refusal.is_some() {
                        return (crate::states::StateSections::default().stat(), crate::states::StateSections::default().mdia());
                    }
                    (s.stat(), s.mdia())
                }));
                made.unwrap_or_default()
            });
            if kind == LFC_STATES { stat } else { mdia }
        }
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
