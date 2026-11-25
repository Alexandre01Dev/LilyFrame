//! The C ABI (`include/lilyframe_host.h`, host ABI 2): a page opened from its bundle, its frames as draw lists, its
//! input, its cursor and its scroll, for a host in another language (the FrogEngine C# host over P/Invoke). The host
//! hands its engine calls as a table of callbacks; everything else is the same Rust FrogLight runs.
//!
//! ABI 2 (plan §2.3b, H4.1): the whole draw list FrogLight's renderer reads, not only its quads: the layer marks
//! (mask, backdrop, a layer's filter, blend mode and isolation, already in the items' fields), the frame's matrices
//! (`lfh_view_matrices`) and filters (`lfh_view_filters`, their steps flattened into `lfh_view_filter_ops`), what the
//! list holds (`lfh_view_frame_info`), and the host's colour glyph pages (`lfh_host.texture_is_color`).

use std::ffi::{CStr, CString, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::draw::{DrawList, Item, Rect};
use crate::images::ImageStore;
use crate::input::{Pointer, PointerKind};
use crate::scrollbar::Textures;
use crate::view::{CursorShape, Glyph, Host, ImageTexture, View};

pub const HOST_ABI_VERSION: u32 = 2;

/// `lfh_frame_info.flags`: the list holds a layer (`LFH_ITEM_LAYER_BEGIN`).
pub const LFH_FRAME_LAYERS: u32 = 1;
/// The list holds a backdrop (`LFH_ITEM_BACKDROP`): the host draws the page into a target of its own to read it.
pub const LFH_FRAME_BACKDROPS: u32 = 2;
/// A layer blends with what is under it (CSS mix-blend-mode): the same.
pub const LFH_FRAME_BLENDS: u32 = 4;

/// What a frame's list holds besides its items and clips (`lfh_frame_info`, 16 bytes).
#[repr(C)]
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct LfhFrameInfo {
    /// `LFH_FRAME_*` bits.
    pub flags: u32,
    /// Entries of `lfh_view_matrices`: an item's `matrix` field is 1 + an index into them.
    pub matrix_count: u32,
    /// Entries of `lfh_view_filters`: a LAYER_BEGIN's or a BACKDROP's `texture` field is 1 + an index into them.
    pub filter_count: u32,
    /// Entries of `lfh_view_filter_ops`, the filters' steps one after another.
    pub filter_op_count: u32,
}

/// A layer's filter (`lfh_filter`, 8 bytes): `op_count` steps from `first_op` in `lfh_view_filter_ops`, applied in
/// order.
#[repr(C)]
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct LfhFilter {
    pub first_op: u32,
    pub op_count: u32,
}

/// One step of a filter (`lfh_filter_op`, 68 bytes), the compiler's `FilterOp`: `kind` 1 a colour matrix (`matrix`, the
/// rows R, G, B of four: three factors and an offset), 2 a Gaussian blur (`sigma`), 3 a drop shadow (`sigma`, `dx`,
/// `dy`, `rgba`), 4 a text shadow (the same, without the picture). Lengths in CSS pixels; `rgba` straight 0xRRGGBBAA.
#[repr(C)]
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct LfhFilterOp {
    pub kind: u32,
    pub matrix: [f32; 12],
    pub sigma: f32,
    pub dx: f32,
    pub dy: f32,
    pub rgba: u32,
}
pub const LFH_OK: u32 = 0;
pub const LFH_INVALID_ARGUMENT: u32 = 1;
pub const LFH_ABI_MISMATCH: u32 = 10;
pub const LFH_OPEN_FAILED: u32 = 40;
pub const LFH_CORE_FAILED: u32 = 41;
pub const LFH_PANIC: u32 = 8;

/// A glyph as the host rasterized it (`lfh_glyph`, 36 bytes).
#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct LfhGlyph {
    pub texture: u32,
    pub width: f32,
    pub height: f32,
    pub bearing_x: f32,
    pub bearing_y: f32,
    pub uv: Rect,
}

/// The host's engine calls (`lfh_host`). Strings are NUL-terminated UTF-8, valid for the call.
#[repr(C)]
pub struct LfhHost {
    pub context: *mut c_void,
    /// A glyph of a font file at a pixel size: 1 with `out` written, 0 when the font has none.
    pub glyph: Option<unsafe extern "C" fn(*mut c_void, *const c_char, i32, u32, *mut LfhGlyph) -> i32>,
    /// Uploads straight RGBA (top row first) and returns its texture, 0 on failure.
    pub texture: Option<unsafe extern "C" fn(*mut c_void, *const c_char, u32, u32, *const u8) -> u32>,
    pub clipboard_set: Option<unsafe extern "C" fn(*mut c_void, *const c_char)>,
    /// Copies the clipboard's UTF-8 into `buffer` (NUL-terminated when it fits) and returns its length in bytes.
    pub clipboard_get: Option<unsafe extern "C" fn(*mut c_void, *mut c_char, u32) -> u32>,
    /// ABI 2: 1 when a glyph's texture is a colour page (an emoji's layers composed by the engine), drawn as an image at
    /// the text's alpha rather than as coverage in its colour; NULL or 0: coverage.
    pub texture_is_color: Option<unsafe extern "C" fn(*mut c_void, u32) -> i32>,
}

/// A page and what it draws.
pub struct LfhView {
    view: View,
    images: ImageStore,
    list: DrawList,
    /// The last frame's filters, flattened for the ABI (`lfh_view_filters`, `lfh_view_filter_ops`).
    filters: Vec<LfhFilter>,
    filter_ops: Vec<LfhFilterOp>,
}

impl LfhView {
    fn new(view: View, images: ImageStore) -> Self {
        Self { view, images, list: DrawList::new(), filters: Vec::new(), filter_ops: Vec::new() }
    }

    /// The list's filters in the ABI's form, after a frame (the vectors kept between frames: no allocation once they
    /// have grown to the page's needs).
    fn flatten_filters(&mut self) {
        self.filters.clear();
        self.filter_ops.clear();
        for filter in &self.list.filters {
            self.filters.push(LfhFilter { first_op: self.filter_ops.len() as u32, op_count: filter.ops.len() as u32 });
            self.filter_ops.extend(filter.ops.iter().map(|op| LfhFilterOp {
                kind: op.kind as u32,
                matrix: op.matrix.0,
                sigma: op.sigma,
                dx: op.dx,
                dy: op.dy,
                rgba: op.rgba,
            }));
        }
    }

    fn frame_info(&self) -> LfhFrameInfo {
        let l = &self.list;
        LfhFrameInfo {
            flags: if l.has_layers { LFH_FRAME_LAYERS } else { 0 }
                | if l.has_backdrops { LFH_FRAME_BACKDROPS } else { 0 }
                | if l.has_blends { LFH_FRAME_BLENDS } else { 0 },
            matrix_count: l.matrices.len() as u32,
            filter_count: self.filters.len() as u32,
            filter_op_count: self.filter_ops.len() as u32,
        }
    }
}

struct Bridge<'a> {
    host: &'a LfhHost,
    images: &'a mut ImageStore,
}

impl Textures for Bridge<'_> {
    fn texture(&mut self, key: &str, width: u32, height: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        let Some(upload) = self.host.texture else { return 0 };
        let rgba = make();
        let key = CString::new(key.replace('\0', "")).unwrap_or_default();
        // SAFETY: the host promised a valid callback; the buffers live through the call.
        unsafe { upload(self.host.context, key.as_ptr(), width, height, rgba.as_ptr()) }
    }
}

impl Host for Bridge<'_> {
    fn glyph(&mut self, font_file: &str, size: f32, codepoint: u32) -> Option<Glyph> {
        let f = self.host.glyph?;
        let file = CString::new(font_file).ok()?;
        let mut out = LfhGlyph::default();
        // The C ABI's glyph callback takes whole pixel sizes (lilyframe_host.h): the nearest one.
        let whole = (size.round_ties_even() as i32).max(1);
        // SAFETY: as above.
        if unsafe { f(self.host.context, file.as_ptr(), whole, codepoint, &mut out) } == 0 {
            return None;
        }
        Some(Glyph {
            texture: out.texture,
            width: out.width,
            height: out.height,
            bearing_x: out.bearing_x,
            bearing_y: out.bearing_y,
            uv: out.uv,
        })
    }

    fn image(&mut self, key: &str, rounded: Option<(f32, f32, f32)>, shown: (f32, f32)) -> Option<ImageTexture> {
        let host = self.host;
        self.images.image(key, rounded, shown, &mut |k, w, h, rgba| {
            let Some(upload) = host.texture else { return 0 };
            let k = CString::new(k.replace('\0', "")).unwrap_or_default();
            // SAFETY: as above.
            unsafe { upload(host.context, k.as_ptr(), w, h, rgba.as_ptr()) }
        })
    }

    fn image_size(&self, key: &str) -> Option<(u32, u32)> {
        self.images.size(key)
    }

    fn has_image(&self, key: &str) -> bool {
        self.images.has(key)
    }

    fn is_svg(&self, address: &str) -> bool {
        self.images.is_svg(address)
    }

    fn clipboard_set(&mut self, text: &str) {
        if let (Some(f), Ok(t)) = (self.host.clipboard_set, CString::new(text.replace('\0', ""))) {
            // SAFETY: as above.
            unsafe { f(self.host.context, t.as_ptr()) }
        }
    }

    fn texture_is_color(&mut self, texture: u32) -> bool {
        // SAFETY: the host promised a valid callback when it gave one.
        texture != 0 && self.host.texture_is_color.is_some_and(|f| unsafe { f(self.host.context, texture) } == 1)
    }

    fn clipboard_get(&mut self) -> Option<String> {
        let f = self.host.clipboard_get?;
        let mut buffer = vec![0u8; 4096];
        // SAFETY: as above.
        let n = unsafe { f(self.host.context, buffer.as_mut_ptr().cast(), buffer.len() as u32) } as usize;
        if n >= buffer.len() {
            buffer = vec![0u8; n + 1];
            // SAFETY: as above.
            unsafe { f(self.host.context, buffer.as_mut_ptr().cast(), buffer.len() as u32) };
        }
        buffer.truncate(n.min(buffer.len()));
        String::from_utf8(buffer).ok()
    }
}

/// What every export runs its work in: a panic is caught there and `fallback` returned (LFH_PANIC for a status, the
/// empty value otherwise), never unwound into the host, which an `extern "C"` function cannot do: the process aborted
/// (0xC0000409 on Windows). The security audit of 2026-11-25, H1: `lfh_view_animating`, outside any, aborted the host
/// on a page's `setTimeout(f, 1e300)`. `tests/ffi_guard.rs` checks that each export of this file goes through it.
fn guard<T>(fallback: T, f: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(fallback)
}

#[unsafe(no_mangle)]
pub extern "C" fn lfh_abi_version() -> u32 {
    guard(HOST_ABI_VERSION, || HOST_ABI_VERSION)
}

/// Opens a bundle (`path`, NUL-terminated UTF-8). On success writes a view owned by the caller.
///
/// # Safety
/// `path` must be a valid C string and `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_open(abi: u32, path: *const c_char, out: *mut *mut LfhView) -> u32 {
    if abi != HOST_ABI_VERSION {
        return LFH_ABI_MISMATCH;
    }
    if path.is_null() || out.is_null() {
        return LFH_INVALID_ARGUMENT;
    }
    // SAFETY: checked non-null; the caller promised a C string.
    let Ok(path) = unsafe { CStr::from_ptr(path) }.to_str() else { return LFH_INVALID_ARGUMENT };
    guard(LFH_PANIC, || match crate::open(std::path::Path::new(path), None) {
        Ok(opened) => {
            let view = Box::new(LfhView::new(opened.view, ImageStore::new(opened.images)));
            // SAFETY: checked non-null.
            unsafe { out.write(Box::into_raw(view)) };
            LFH_OK
        }
        Err(e) => {
            eprintln!("lfh_view_open: {e}");
            LFH_OPEN_FAILED
        }
    })
}

/// # Safety
/// `view` must come from `lfh_view_open` and not be used afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_destroy(view: *mut LfhView) {
    if !view.is_null() {
        // SAFETY: as documented. (A panic while the page is dropped leaks what is left of it; it never crosses the ABI.)
        guard((), || drop(unsafe { Box::from_raw(view) }));
    }
}

/// Lays the page out in `x, y, w, h` and draws a frame; `lfh_view_items` and `lfh_view_clips` then hold it.
///
/// # Safety
/// `view` and `host` must be valid; the counts writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_frame(
    view: *mut LfhView,
    host: *const LfhHost,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    scale: f32,
    item_count: *mut u32,
    clip_count: *mut u32,
) -> u32 {
    if view.is_null() || host.is_null() || item_count.is_null() || clip_count.is_null() {
        return LFH_INVALID_ARGUMENT;
    }
    // SAFETY: as documented.
    let (v, host) = unsafe { (&mut *view, &*host) };
    guard(LFH_PANIC, || {
        v.list.clear();
        let mut bridge = Bridge { host, images: &mut v.images };
        let status = match v.view.frame(&mut bridge, &mut v.list, Rect::new(x, y, w, h), scale) {
            Ok(()) => LFH_OK,
            Err(e) => {
                eprintln!("lfh_view_frame: {e}");
                LFH_CORE_FAILED
            }
        };
        v.flatten_filters();
        // SAFETY: as documented.
        unsafe {
            item_count.write(v.list.items.len() as u32);
            clip_count.write(v.list.clips.len() as u32);
        }
        status
    })
}

/// ABI 2: what the last frame's list holds besides its items and clips (its matrices, filters and their steps, and
/// whether it needs layers, backdrops or blending).
///
/// # Safety
/// `view` must be valid and `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_frame_info(view: *const LfhView, out: *mut LfhFrameInfo) -> u32 {
    if view.is_null() || out.is_null() {
        return LFH_INVALID_ARGUMENT;
    }
    guard(LFH_PANIC, || {
        // SAFETY: as documented.
        unsafe { out.write((*view).frame_info()) };
        LFH_OK
    })
}

/// ABI 2: the last frame's matrices (six floats each: `m11, m12, m21, m22, m31, m32`, a point p drawn at p·m), valid
/// until the next frame; an item's `matrix` field is 1 + an index into them, 0 for none.
///
/// # Safety
/// `view` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_matrices(view: *const LfhView) -> *const [f32; 6] {
    if view.is_null() {
        return std::ptr::null();
    }
    // SAFETY: as documented.
    guard(std::ptr::null(), || unsafe { (*view).list.matrices.as_ptr() })
}

/// ABI 2: the last frame's filters (`lfh_filter`), valid until the next frame; a LAYER_BEGIN's or a BACKDROP's
/// `texture` field is 1 + an index into them, 0 for none.
///
/// # Safety
/// `view` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_filters(view: *const LfhView) -> *const LfhFilter {
    if view.is_null() {
        return std::ptr::null();
    }
    // SAFETY: as documented.
    guard(std::ptr::null(), || unsafe { (*view).filters.as_ptr() })
}

/// ABI 2: the steps of the last frame's filters (`lfh_filter_op`), one filter's after another, valid until the next
/// frame.
///
/// # Safety
/// `view` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_filter_ops(view: *const LfhView) -> *const LfhFilterOp {
    if view.is_null() {
        return std::ptr::null();
    }
    // SAFETY: as documented.
    guard(std::ptr::null(), || unsafe { (*view).filter_ops.as_ptr() })
}

/// The last frame's items (`lfh_draw_item`, 64 bytes each), valid until the next frame.
///
/// # Safety
/// `view` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_items(view: *const LfhView) -> *const Item {
    if view.is_null() {
        return std::ptr::null();
    }
    // SAFETY: as documented.
    guard(std::ptr::null(), || unsafe { (*view).list.items.as_ptr() })
}

/// The last frame's resolved clips (`lfh_rect`), valid until the next frame.
///
/// # Safety
/// `view` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_clips(view: *const LfhView) -> *const Rect {
    if view.is_null() {
        return std::ptr::null();
    }
    // SAFETY: as documented.
    guard(std::ptr::null(), || unsafe { (*view).list.clips.as_ptr() })
}

/// A pointer event: kind 1 move, 2 down, 3 up, 4 wheel (`notches` positive: down).
///
/// # Safety
/// `view` and `host` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_pointer(
    view: *mut LfhView,
    host: *const LfhHost,
    kind: u32,
    x: f32,
    y: f32,
    button: u32,
    notches: f32,
    shift: u32,
) -> u32 {
    if view.is_null() || host.is_null() {
        return LFH_INVALID_ARGUMENT;
    }
    let kind = match kind {
        1 => PointerKind::Move,
        2 => PointerKind::Down,
        3 => PointerKind::Up,
        4 => PointerKind::Scroll,
        5 => PointerKind::Pixels,
        _ => return LFH_INVALID_ARGUMENT,
    };
    // SAFETY: as documented.
    let (v, host) = unsafe { (&mut *view, &*host) };
    guard(LFH_PANIC, || {
        let mut bridge = Bridge { host, images: &mut v.images };
        v.view.pointer(&mut bridge, Pointer { kind, x, y, button, notches, shift: shift != 0 });
        LFH_OK
    })
}

/// A key as GLFW reports it: key code, action (0 release, 1 press, 2 repeat), modifier bits.
///
/// # Safety
/// `view` and `host` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_key(view: *mut LfhView, host: *const LfhHost, key: i32, action: i32, mods: i32) -> u32 {
    if view.is_null() || host.is_null() {
        return LFH_INVALID_ARGUMENT;
    }
    // SAFETY: as documented.
    let (v, host) = unsafe { (&mut *view, &*host) };
    guard(LFH_PANIC, || {
        let mut bridge = Bridge { host, images: &mut v.images };
        v.view.key(&mut bridge, key, action, mods);
        LFH_OK
    })
}

/// A character typed (after its key).
///
/// # Safety
/// `view` and `host` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_text(view: *mut LfhView, host: *const LfhHost, codepoint: u32) -> u32 {
    if view.is_null() || host.is_null() {
        return LFH_INVALID_ARGUMENT;
    }
    // SAFETY: as documented.
    let (v, host) = unsafe { (&mut *view, &*host) };
    guard(LFH_PANIC, || {
        let mut bridge = Bridge { host, images: &mut v.images };
        v.view.text(&mut bridge, codepoint);
        LFH_OK
    })
}

/// The pointer's look: 0 the arrow, else `LF_UI_CURSOR_*` (the engine's `frog_cursor_css` keyword).
///
/// # Safety
/// `view` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_cursor(view: *const LfhView) -> u32 {
    if view.is_null() {
        return 0;
    }
    // SAFETY: as documented.
    guard(0, || match unsafe { (*view).view.cursor } {
        CursorShape::Default => 0,
        CursorShape::Keyword(k) => k as u32 + 1,
    })
}

/// Whether the view must be drawn again although nothing happened (1), and in how many seconds it wants its next
/// frame at the latest (`wake`, negative for never).
///
/// # Safety
/// `view` must be valid; `wake` writable or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_animating(view: *const LfhView, wake: *mut f64) -> u32 {
    if view.is_null() {
        return 0;
    }
    // SAFETY: as documented.
    let v = unsafe { &*view };
    // (After a panic: not animating, no frame wanted.)
    let (animating, seconds) = guard((0, -1.0), || {
        let seconds = match wake.is_null() {
            true => -1.0,
            false => v.view.wake_at().map(|t| t.saturating_duration_since(std::time::Instant::now()).as_secs_f64()).unwrap_or(-1.0),
        };
        (v.view.animating() as u32, seconds)
    });
    if !wake.is_null() {
        // SAFETY: as documented.
        unsafe { wake.write(seconds) };
    }
    animating
}

/// # Safety
/// `view` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_scroll_y(view: *const LfhView) -> f32 {
    if view.is_null() {
        return 0.0;
    }
    // SAFETY: as documented.
    guard(0.0, || unsafe { (*view).view.scroll_y() })
}

/// # Safety
/// `view` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_set_scroll_y(view: *mut LfhView, y: f32) {
    if !view.is_null() {
        // SAFETY: as documented.
        guard((), || unsafe { (*view).view.set_scroll_y(y) })
    }
}

const _: () = {
    assert!(size_of::<Item>() == 64);
    assert!(size_of::<Rect>() == 16);
    assert!(size_of::<LfhGlyph>() == 36);
    assert!(size_of::<LfhFrameInfo>() == 16);
    assert!(size_of::<LfhFilter>() == 8);
    assert!(size_of::<LfhFilterOp>() == 68);
    assert!(size_of::<[f32; 6]>() == 24);
};
