//! The C ABI (`include/lilyframe_host.h`, host ABI 3): a page opened from its bundle, or a site's page compiled in the
//! process with its scripts running (`lfh_view_open_site`), its frames as draw lists, its input, its cursor, its scroll,
//! its navigations and, shown as an installed app, its window's title bar; for a host in another language (the
//! FrogEngine C# host over P/Invoke). The host hands its engine calls as a table of callbacks; everything else is the
//! same Rust FrogLight runs (`session`, `scripts`, `jsbridge`).
//!
//! ABI 2 (plan §2.3b, H4.1): the whole draw list FrogLight's renderer reads, not only its quads: the layer marks
//! (mask, backdrop, a layer's filter, blend mode and isolation, already in the items' fields), the frame's matrices
//! (`lfh_view_matrices`) and filters (`lfh_view_filters`, their steps flattened into `lfh_view_filter_ops`), what the
//! list holds (`lfh_view_frame_info`), and the host's colour glyph pages (`lfh_host.texture_is_color`).
//!
//! ABI 3 (H4.3): a live page. `lfh_view_open_site` takes a site's folder, a page and a size, the JS bridge's library and
//! the capabilities the host grants the page's world, explicitly: nothing is inferred from the site's path or from a
//! manifest beside it (C1, audit 2026-11-25); `fs`, `pty`, the clipboard's, `trusted-bytecode` and `open-external` are
//! this library's to grant and to check (`grants.rs`), the bridge's own (`net`, `storage`) go to it as declared. The
//! user's input reaches the page's scripts first (`session.rs`); the page's iframes run in worlds granted nothing. The
//! host table carries its size, the iframes the host shows itself (`frame_texture`, `frame_pointer`) and reserved room
//! (media, next); the engine's font fallback and emoji shaping are installed once (`lfh_install_engine`). An app's
//! window: `lfh_view_app`, `lfh_view_title`, `lfh_view_title_regions`, `lfh_view_set_window` (the window controls
//! overlay and the title bar FrogLight's `--app` shows).
//!
//! Part 4 (`ffi_inspect.rs`, docs/inspector.md milestone 2): the inspector of a lilyframe-ui document the host builds
//! and draws itself, its endpoint answered once a frame and its overlay handed back as draw items.
//!
//! Every call on a view is checked before it is touched: a handle this library opened and has not freed (a freed or
//! forged one is `LFH_INVALID_ARGUMENT`, never read), from the thread that opened it (`LFH_WRONG_THREAD`), not from
//! inside another call on it, as a host's callback might (`LFH_BUSY`; a destroy then waits for the call's end), and not
//! after a panic caught in it (`LFH_POISONED`: only destroy is taken).

use std::cell::{Cell, UnsafeCell};
use std::collections::HashSet;
use std::sync::Mutex;
use std::ffi::{CStr, CString, c_char, c_void};
use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::draw::{DrawList, Item, Rect};
use crate::images::ImageStore;
use crate::input::{Pointer, PointerKind};
use crate::scrollbar::Textures;
use crate::session::LiveScripts;
use crate::view::{CursorShape, Glyph, Host, ImageTexture, View};

pub const HOST_ABI_VERSION: u32 = 3;

/// `lfh_frame_info.flags`: the list holds a layer (`LFH_ITEM_LAYER_BEGIN`).
pub const LFH_FRAME_LAYERS: u32 = 1;
/// The list holds a backdrop (`LFH_ITEM_BACKDROP`): the host draws the page into a target of its own to read it.
pub const LFH_FRAME_BACKDROPS: u32 = 2;
/// A layer blends with what is under it (CSS mix-blend-mode): the same.
pub const LFH_FRAME_BLENDS: u32 = 4;
/// H4.4, `lfh_frame.flags` only: the view is settling (a scroll easing, a drag, a raster being made on a worker, a
/// frame's page loading), what a capture waits for before it takes its picture (as FrogLight's --capture does), its
/// transitions and animations aside (a virtual clock has them where they are).
pub const LFH_FRAME_SETTLING: u32 = 8;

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
/// `dy`, `rgba`), 4 a text shadow (the same, without the picture), 5 a side
/// (`dx`, `dy`, `rgba`: how bright it is, as a grey, and how much it hides). Lengths in CSS pixels; `rgba` straight
/// 0xRRGGBBAA.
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
/// ABI 3: the buffer is too small; the length it needs is written, nothing is taken.
pub const LFH_BUFFER_TOO_SMALL: u32 = 2;
pub const LFH_PANIC: u32 = 8;
/// ABI 3: a panic was caught in an earlier call on this view: it takes nothing but `lfh_view_destroy`.
pub const LFH_POISONED: u32 = 9;
pub const LFH_ABI_MISMATCH: u32 = 10;
/// ABI 3: the view is in a call already (a host's callback called it again); a destroy waits for that call's end.
pub const LFH_BUSY: u32 = 11;
/// ABI 3: the view belongs to another thread (its JS world is bound to the thread that opened it).
pub const LFH_WRONG_THREAD: u32 = 12;
/// ABI 3: set once for the process, and set already.
pub const LFH_ALREADY_SET: u32 = 13;
pub const LFH_OPEN_FAILED: u32 = 40;
pub const LFH_CORE_FAILED: u32 = 41;
/// ABI 3: the capabilities are malformed or name what cannot be granted (`grants::declared`): nothing opened.
pub const LFH_CAPABILITIES_REFUSED: u32 = 42;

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

/// H4.4: a glyph's variant as the host rasterized it (`lfh_glyph_variant`, 40 bytes): the glyph, in logical pixels,
/// and its face's flags (`LFH_GLYPH_*`).
#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct LfhGlyphVariant {
    pub glyph: LfhGlyph,
    pub flags: u32,
}

/// `lfh_glyph_variant.flags`: the glyph's texture is a colour page (an emoji's), drawn as an image at the text's alpha.
pub const LFH_GLYPH_COLOR: u32 = 1;
/// The face places its glyphs at quarter-pixel pens (Skia's rounding: the pen plus an eighth, its quarter the variant).
pub const LFH_GLYPH_QUARTER_PENS: u32 = 2;
/// The face's text is drawn corrected (Edge's gamma): turned text rasterized at twice its size, grayscale variants.
pub const LFH_GLYPH_CORRECTED: u32 = 4;
/// `glyph_variant`'s variant: 0 to 3 the pen's quarter, plus this for the grayscale glyph (a filtered layer's text, a
/// background-clip: text mask).
pub const LFH_VARIANT_GRAYSCALE: u32 = 4;
/// `lfh_host.flags`: the host's renderer blurs a layer's picture (a blurred text shadow is then cast from the text's
/// silhouette; without it only the sharp shadows are drawn).
pub const LFH_HOST_BLURS_LAYERS: u32 = 1;

/// ABI 3: a picture the host made (`lfh_image`, 12 bytes): an iframe it shows itself.
#[repr(C)]
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct LfhImage {
    pub texture: u32,
    pub width: u32,
    pub height: u32,
}

/// ABI 3: the pointer over an iframe the host shows itself (`lfh_pointer`, 24 bytes): `kind` as `lfh_view_pointer`'s,
/// window coordinates in CSS pixels, GLFW's button and modifier bits.
#[repr(C)]
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct LfhPointer {
    pub kind: u32,
    pub x: f32,
    pub y: f32,
    pub button: u32,
    pub notches: f32,
    pub mods: u32,
}

/// The slots reserved in `lfh_host` (media: H4.2's video, in audit; then what comes next): NULL.
pub const LFH_HOST_RESERVED: usize = 7;

/// The host's engine calls (`lfh_host`, 136 bytes). Strings are NUL-terminated UTF-8, valid for the call. A callback may
/// call this library again for another view; for the same view it gets `LFH_BUSY`.
#[repr(C)]
pub struct LfhHost {
    /// ABI 3: `sizeof(lfh_host)`.
    pub size: u32,
    /// H4.4: `LFH_HOST_*` (0 before; bits this library does not know are ignored).
    pub flags: u32,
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
    /// ABI 3: an iframe the host shows itself (`data-lily-webview`, a web address without a page of ours): 1 with its
    /// picture for its content box (window coordinates, CSS pixels; `scale` the device's) written, 0 for none.
    pub frame_texture: Option<unsafe extern "C" fn(*mut c_void, u32, *const Rect, f32, *mut LfhImage) -> i32>,
    /// ABI 3: the pointer over such an iframe: 1 when the host's iframe took it.
    pub frame_pointer: Option<unsafe extern "C" fn(*mut c_void, u32, *const LfhPointer) -> i32>,
    /// H4.4: a glyph of a font file at the page's size (fractional: 13.333, an h3's 18.72), in a variant (its pen's
    /// quarter, 0 to 3, plus `LFH_VARIANT_GRAYSCALE`): 1 with `out` written, 0 when the face has none. Asked once a
    /// glyph and variant. Given, it is used instead of `glyph` (whole sizes), and the glyphs are placed as the face's
    /// flags say: at a quarter-pixel pen, or on the device's pixels at the frame's scale.
    pub glyph_variant: Option<unsafe extern "C" fn(*mut c_void, *const c_char, f32, u32, u32, *mut LfhGlyphVariant) -> i32>,
    /// NULL.
    pub reserved: [*mut c_void; LFH_HOST_RESERVED],
}

impl LfhHost {
    /// A table with its size and no callback (a Rust host's or a test's start).
    pub const fn new() -> LfhHost {
        LfhHost {
            size: size_of::<LfhHost>() as u32,
            flags: 0,
            context: std::ptr::null_mut(),
            glyph: None,
            texture: None,
            clipboard_set: None,
            clipboard_get: None,
            texture_is_color: None,
            frame_texture: None,
            frame_pointer: None,
            glyph_variant: None,
            reserved: [std::ptr::null_mut(); LFH_HOST_RESERVED],
        }
    }
}

impl Default for LfhHost {
    fn default() -> Self {
        Self::new()
    }
}

/// ABI 3: the engine's text functions (`lfh_engine`, 64 bytes), FrogEngine's exports of the same names, for every view
/// of the process: font fallback by character for the pages compiled here, emoji sequences as their face shapes them.
#[repr(C)]
pub struct LfhEngine {
    /// `sizeof(lfh_engine)`.
    pub size: u32,
    pub reserved0: u32,
    pub font_fallback_runs: Option<crate::font_fallback::RunsFn>,
    pub font_shape_clusters: Option<crate::clusters::ShapeFn>,
    pub font_cluster_advance: Option<crate::clusters::AdvanceFn>,
    /// NULL.
    pub reserved: [*mut c_void; 4],
}

/// `lfh_site_options.flags`: the page shown as an installed app (its manifest's display mode; with a Window Controls
/// Overlay, the page compiled for the title bar area the window's buttons leave).
pub const LFH_SITE_APP: u32 = 1;
/// With `LFH_SITE_APP`: the host gives the window a title bar the page draws (it takes its decorations away and
/// hit-tests `lfh_view_title_regions`); without, an app asking for a Window Controls Overlay is shown standalone.
pub const LFH_SITE_OVERLAY: u32 = 2;
const LFH_SITE_FLAGS: u32 = LFH_SITE_APP | LFH_SITE_OVERLAY;

/// ABI 3: a site's page to open (`lfh_site_options`, 88 bytes). Strings NUL-terminated UTF-8.
#[repr(C)]
pub struct LfhSiteOptions {
    /// `sizeof(lfh_site_options)`.
    pub size: u32,
    /// `LFH_SITE_*` bits.
    pub flags: u32,
    /// The site's folder, absolute.
    pub folder: *const c_char,
    /// The page in it (`index.html`, `docs/a.html?x=1#y`).
    pub page: *const c_char,
    /// The window's size in CSS pixels, which the page is compiled for (its media queries).
    pub width: f32,
    pub height: f32,
    /// The JS bridge's library, an absolute path the host trusts; NULL: the page's scripts do not run.
    pub jsbridge: *const c_char,
    /// What the page's world is granted beyond the DOM, the JS bridge's manifest lines (`capability <name> …`), exactly
    /// `capabilities_length` bytes; NULL or empty: nothing.
    pub capabilities: *const c_char,
    pub capabilities_length: u32,
    pub reserved0: u32,
    /// NULL.
    pub reserved: [*mut c_void; 4],
}

/// `lfh_info.flags`: a site's page compiled in the process (not a bundle).
pub const LFH_VIEW_SITE: u32 = 1;
/// A world of the JS bridge runs the page's scripts.
pub const LFH_VIEW_SCRIPTS: u32 = 2;
/// They started (after the view's first frame).
pub const LFH_VIEW_STARTED: u32 = 4;
/// Shown as an installed app (`lfh_view_app`).
pub const LFH_VIEW_APP: u32 = 8;
/// The bridge refused the capabilities it was declared: the world has none.
pub const LFH_VIEW_CAPABILITIES_REFUSED: u32 = 16;

/// `lfh_info.granted`: what the page's world was granted (`grants.rs`).
pub const LFH_GRANT_FS: u32 = 1;
pub const LFH_GRANT_PTY: u32 = 2;
pub const LFH_GRANT_CLIPBOARD_READ: u32 = 4;
pub const LFH_GRANT_CLIPBOARD_WRITE: u32 = 8;
pub const LFH_GRANT_TRUSTED_BYTECODE: u32 = 16;
pub const LFH_GRANT_OPEN_EXTERNAL: u32 = 32;
pub const LFH_GRANT_NODE: u32 = 64;

/// ABI 3: what a view is (`lfh_info`, 24 bytes; `lfh_view_info` is the function that writes it).
#[repr(C)]
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct LfhViewInfo {
    pub flags: u32,
    pub granted: u32,
    pub node_count: u32,
    /// Frames drawn.
    pub frames: u32,
    /// The size it was made for (the bundle's viewport, or the window's for a site), CSS pixels.
    pub viewport_width: f32,
    pub viewport_height: f32,
}

/// `lfh_app_info.flags`: the page is shown as an installed app.
pub const LFH_APP_WINDOW: u32 = 1;
/// With a Window Controls Overlay: the host takes its window's decorations away and gives it the title bar regions.
pub const LFH_APP_OVERLAY: u32 = 2;
/// The view draws the window's buttons at the end of its list (not on macOS: the system's are used).
pub const LFH_APP_BUTTONS_DRAWN: u32 = 4;

/// ABI 3: an app's window (`lfh_app_info`, 40 bytes), in CSS pixels at the last frame's width.
#[repr(C)]
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct LfhAppInfo {
    pub flags: u32,
    /// The title bar's colour, straight 0xRRGGBBAA.
    pub frame_rgba: u32,
    /// The title bar area the page draws in (`env(titlebar-area-*)`); zero without the overlay.
    pub titlebar: Rect,
    pub button_width: f32,
    pub button_height: f32,
    /// The room the window's buttons take on the left (macOS) and on the right.
    pub controls_left: f32,
    pub controls_right: f32,
}

/// ABI 3: a region of an app's title bar (`lfh_title_region`, 20 bytes), window coordinates in CSS pixels: `kind` 0 a
/// part the page keeps inside a drag region, 1 a drag region, 2 minimise, 3 maximise, 4 close (the engine's
/// `window_set_title_regions` kinds).
#[repr(C)]
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct LfhTitleRegion {
    pub rect: Rect,
    pub kind: u32,
}

/// `lfh_window_state.flags`.
pub const LFH_WINDOW_MAXIMIZED: u32 = 1;
pub const LFH_WINDOW_ACTIVE: u32 = 2;
/// `screen` is given.
pub const LFH_WINDOW_SCREEN: u32 = 4;

/// ABI 3: the window as the host sees it (`lfh_window_state`, 40 bytes).
#[repr(C)]
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct LfhWindowState {
    /// `sizeof(lfh_window_state)`.
    pub size: u32,
    pub flags: u32,
    /// The title bar button hovered and the one pressed (2, 3, 4; 0 for none).
    pub hovered: u32,
    pub pressed: u32,
    /// The screen it is on, CSS pixels: width, height, then the work area's x, y, width, height.
    pub screen: [f32; 6],
}

/// H4.4: a frame in one call (`lfh_frame`, 104 bytes): the host sets `size`, the library writes the rest. The tables
/// are valid until the view's next frame; `picture` changes only when the list does (a host keeps what it submitted
/// for an unchanged picture).
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct LfhFrame {
    /// `sizeof(lfh_frame)`, set by the host.
    pub size: u32,
    /// The frame's: `LFH_OK`, or `LFH_CORE_FAILED` (the core refused the page as it lays it out).
    pub status: u32,
    /// `LFH_FRAME_*`.
    pub flags: u32,
    /// The pointer's look (as `lfh_view_cursor`).
    pub cursor: u32,
    pub items: *const Item,
    pub clips: *const Rect,
    pub matrices: *const [f32; 6],
    pub filters: *const LfhFilter,
    pub filter_ops: *const LfhFilterOp,
    pub item_count: u32,
    pub clip_count: u32,
    pub matrix_count: u32,
    pub filter_count: u32,
    pub filter_op_count: u32,
    /// 1 while something moves on its own (draw again).
    pub animating: u32,
    /// Seconds until the next frame wanted, < 0 for none (as `lfh_view_animating`).
    pub wake: f64,
    pub scroll_y: f32,
    pub reserved0: u32,
    /// The picture's number: the same as the last frame's when the list, its clips, matrices and filters are.
    pub picture: u64,
}

impl Default for LfhFrame {
    fn default() -> Self {
        LfhFrame {
            size: size_of::<LfhFrame>() as u32,
            status: 0,
            flags: 0,
            cursor: 0,
            items: std::ptr::null(),
            clips: std::ptr::null(),
            matrices: std::ptr::null(),
            filters: std::ptr::null(),
            filter_ops: std::ptr::null(),
            item_count: 0,
            clip_count: 0,
            matrix_count: 0,
            filter_count: 0,
            filter_op_count: 0,
            animating: 0,
            wake: -1.0,
            scroll_y: 0.0,
            reserved0: 0,
            picture: 0,
        }
    }
}

/// `lfh_event.kind`: the pointer (`code` its kind as `lfh_view_pointer`'s, `action` its button, `x`, `y`, `notches`).
pub const LFH_EVENT_POINTER: u32 = 1;
/// A key (`code` GLFW's key, `action` 0 release / 1 press / 2 repeat, `typed` the character it types or 0).
pub const LFH_EVENT_KEY: u32 = 2;
/// A character typed (`code` its code point).
pub const LFH_EVENT_TEXT: u32 = 3;
/// H4.5: a step of a trackpad's pinch (`code` its `pinch_phase` bits, 1 began, 2 changed, 4 ended, at least one;
/// `notches` the step's scale, finite and above 0, 1 for none; `x`, `y` where the fingers are). The page hears it first
/// (Chromium's wheel with Ctrl held, `Session::pinch`); one it does not take magnifies the view, its layout kept
/// (`View::pinch`): the host draws the next frames `lfh_view_pinch`'s scale larger from its window's corner.
pub const LFH_EVENT_PINCH: u32 = 4;
/// The most events a batch takes.
pub const LFH_MAX_EVENTS: u32 = 4096;

/// H4.4: one input event of a batch (`lfh_event`, 32 bytes).
#[repr(C)]
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct LfhEvent {
    pub kind: u32,
    pub code: u32,
    pub action: u32,
    /// GLFW's modifier bits.
    pub mods: u32,
    pub x: f32,
    pub y: f32,
    pub notches: f32,
    pub typed: u32,
}

/// An event checked, before any of its batch is given (a batch with one bad event is refused whole).
enum Input {
    Pointer(Pointer, i32),
    Key(i32, i32, i32, Option<char>),
    Text(u32),
    /// Where, the step's scale, its phase bits, the modifiers.
    Pinch((f32, f32), f32, u8, i32),
}

fn checked(e: &LfhEvent) -> Option<Input> {
    let mods = (e.mods & 0x3F) as i32;
    match e.kind {
        LFH_EVENT_POINTER => {
            let kind = pointer_kind(e.code)?;
            if !(e.x.is_finite() && e.y.is_finite() && e.notches.is_finite()) || e.action > 7 {
                return None;
            }
            Some(Input::Pointer(Pointer { kind, x: e.x, y: e.y, button: e.action, notches: e.notches, shift: mods & crate::keys::MOD_SHIFT != 0 }, mods))
        }
        LFH_EVENT_KEY => {
            if e.action > 2 || e.code > i32::MAX as u32 {
                return None;
            }
            let typed = if e.typed == 0 { None } else { char::from_u32(e.typed).filter(|c| !c.is_control()) };
            Some(Input::Key(e.code as i32, e.action as i32, mods, typed))
        }
        LFH_EVENT_TEXT => char::from_u32(e.code).map(|_| Input::Text(e.code)),
        LFH_EVENT_PINCH => {
            let phases = e.code;
            if phases == 0 || phases > 7 || !(e.x.is_finite() && e.y.is_finite() && e.notches.is_finite() && e.notches > 0.0) {
                return None;
            }
            Some(Input::Pinch((e.x, e.y), e.notches, phases as u8, mods))
        }
        _ => None,
    }
}

/// A table's bytes into the picture's number: four lanes of 8 bytes, each multiplied and rotated (no lane waits on
/// another), folded at the end, the bytes past them one by one. The same picture the same number, as FNV-1a byte by byte
/// gave it, in a tenth of its time (H4.7: 32 KB of a HUD's tables took 30 us that way).
fn mix(hash: u64, bytes: &[u8]) -> u64 {
    const K: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut lanes = [hash, hash ^ K, hash.rotate_left(17), hash.rotate_left(41) ^ 0x2545_F491_4F6C_DD1D];
    let mut chunks = bytes.chunks_exact(32);
    for chunk in &mut chunks {
        for (i, lane) in lanes.iter_mut().enumerate() {
            let mut word = [0u8; 8];
            word.copy_from_slice(&chunk[i * 8..i * 8 + 8]);
            *lane = (*lane ^ u64::from_le_bytes(word)).wrapping_mul(K).rotate_left(29);
        }
    }
    let mut h = lanes[0] ^ lanes[1].rotate_left(7) ^ lanes[2].rotate_left(19) ^ lanes[3].rotate_left(43);
    for &b in chunks.remainder() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01B3);
    }
    (h ^ bytes.len() as u64).wrapping_mul(K)
}

fn bytes_of<T: Copy>(items: &[T]) -> &[u8] {
    // SAFETY: plain repr(C) data (items, rects, matrices, filters), read as its bytes.
    unsafe { std::slice::from_raw_parts(items.as_ptr().cast::<u8>(), std::mem::size_of_val(items)) }
}

/// What a view holds.
struct Inner {
    view: View,
    images: ImageStore,
    list: DrawList,
    /// The last frame's filters, flattened for the ABI (`lfh_view_filters`, `lfh_view_filter_ops`).
    filters: Vec<LfhFilter>,
    filter_ops: Vec<LfhFilterOp>,
    viewport: (f64, f64),
    /// The host's glyphs by face file, then (whole pixel size, code point): asked of the host once each.
    glyphs: GlyphCache,
    /// The device pixels a logical pixel of the last frame.
    scale: f32,
    /// The textures the host made for the view, by key.
    textures: std::collections::HashMap<String, u32>,
    /// A site's page: its scripts' session and its folder.
    live: Option<LiveScripts>,
    root: Option<String>,
    capabilities_refused: bool,
    /// A navigation or an address to open taken from the page but not yet handed over (its buffer was too small).
    navigation: Option<String>,
    opened: std::collections::VecDeque<String>,
}

const IDLE: u8 = 0;
const IN_CALL: u8 = 1;
const POISONED: u8 = 2;

/// A page and what it draws, behind the checks every call makes.
pub struct LfhView {
    /// The thread that opened it: its JS world, its `Rc`s and its core document are that thread's.
    thread: std::thread::ThreadId,
    state: Cell<u8>,
    /// Destroyed during a call on it: freed when that call ends.
    doomed: Cell<bool>,
    inner: UnsafeCell<Inner>,
}

impl Inner {
    fn new(view: View, images: ImageStore, viewport: (f64, f64)) -> Inner {
        Inner {
            view,
            images,
            list: DrawList::new(),
            filters: Vec::new(),
            filter_ops: Vec::new(),
            viewport,
            glyphs: GlyphCache::default(),
            scale: 1.0,
            textures: std::collections::HashMap::new(),
            live: None,
            root: None,
            capabilities_refused: false,
            navigation: None,
            opened: std::collections::VecDeque::new(),
        }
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

    /// The device pixels a logical one that glyphs are made and snapped for: the frame's scale, times a pinch's
    /// magnification once the fingers lifted (`View::pinch_raster_scale`), as FrogLight sets its host's scale.
    fn raster_scale(&self) -> f32 {
        self.scale * self.view.pinch_raster_scale()
    }

    /// One input event, given as `lfh_view_pointer`, `lfh_view_key` and `lfh_view_text` give theirs; true for a key the
    /// page's scripts took.
    fn input(&mut self, host: &LfhHost, input: Input) -> bool {
        let raster = self.raster_scale();
        let mut bridge = Bridge { host, images: &mut self.images, glyphs: &mut self.glyphs, scale: raster, textures: &mut self.textures };
        let took = match input {
            Input::Pointer(p, mods) => {
                match self.live.as_mut() {
                    Some(live) => live.pointer(&mut self.view, &mut bridge, p, mods),
                    None => {
                        self.view.pointer(&mut bridge, p);
                    }
                }
                false
            }
            Input::Key(key, action, mods, typed) => match self.live.as_mut() {
                Some(live) => live.key(&mut self.view, &mut bridge, key, action, mods, typed),
                None => {
                    self.view.key(&mut bridge, key, action, mods);
                    false
                }
            },
            Input::Text(cp) => {
                match self.live.as_mut() {
                    Some(live) => live.text(&mut self.view, &mut bridge, cp),
                    None => self.view.text(&mut bridge, cp),
                }
                false
            }
            Input::Pinch(at, scale, phases, mods) => {
                match self.live.as_mut() {
                    Some(live) => live.pinch(&mut self.view, at, scale as f64, phases, mods, true),
                    None => {
                        self.view.pinch(scale, at.0, at.1, phases);
                    }
                }
                false
            }
        };
        self.collect();
        took
    }

    /// A frame in `bounds` at `scale`: the scripts' turn first, then the list made; its status.
    fn draw(&mut self, host: &LfhHost, bounds: Rect, scale: f32) -> u32 {
        if scale.is_finite() && scale > 0.0 {
            self.scale = scale;
        }
        if let Some(live) = self.live.as_mut() {
            live.before_frame(&mut self.view, (bounds.w as f64, bounds.h as f64));
        }
        self.collect();
        self.list.clear();
        let raster = self.raster_scale();
        let mut bridge = Bridge { host, images: &mut self.images, glyphs: &mut self.glyphs, scale: raster, textures: &mut self.textures };
        let status = match self.view.frame(&mut bridge, &mut self.list, bounds, scale) {
            Ok(()) => LFH_OK,
            Err(e) => {
                eprintln!("lfh_view_frame: {e}");
                LFH_CORE_FAILED
            }
        };
        self.flatten_filters();
        status
    }

    /// The last frame as `lfh_frame` gives it.
    fn frame_out(&self, status: u32) -> LfhFrame {
        let l = &self.list;
        let info = self.frame_info();
        let scripts = self.live.as_ref().and_then(LiveScripts::next_wake);
        let at = match (self.view.wake_at(), scripts) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        let mut picture = mix(0xCBF2_9CE4_8422_2325, bytes_of(&l.items));
        picture = mix(picture, bytes_of(&l.clips));
        picture = mix(picture, bytes_of(&l.matrices));
        for (_, map) in &l.tilts {
            picture = mix(picture, bytes_of(map));
        }
        picture = mix(picture, bytes_of(&self.filters));
        picture = mix(picture, bytes_of(&self.filter_ops));
        LfhFrame {
            size: size_of::<LfhFrame>() as u32,
            status,
            flags: info.flags | if self.view.settling() { LFH_FRAME_SETTLING } else { 0 },
            cursor: match self.view.cursor {
                CursorShape::Default => 0,
                CursorShape::Keyword(k) => k as u32 + 1,
            },
            items: l.items.as_ptr(),
            clips: l.clips.as_ptr(),
            matrices: l.matrices.as_ptr(),
            filters: self.filters.as_ptr(),
            filter_ops: self.filter_ops.as_ptr(),
            item_count: l.items.len() as u32,
            clip_count: l.clips.len() as u32,
            matrix_count: l.matrices.len() as u32,
            filter_count: self.filters.len() as u32,
            filter_op_count: self.filter_ops.len() as u32,
            animating: (self.view.animating() || self.live.as_ref().is_some_and(LiveScripts::io_pending)) as u32,
            wake: at.map(|t| t.saturating_duration_since(std::time::Instant::now()).as_secs_f64()).unwrap_or(-1.0),
            scroll_y: self.view.scroll_y(),
            reserved0: 0,
            picture: picture.max(1),
        }
    }

    /// What the page's scripts asked for since the last call: a page of its site to go to, addresses to open.
    fn collect(&mut self) {
        let Some(live) = self.live.as_mut() else { return };
        if let Some(url) = live.take_navigation() {
            match self.root.as_deref().and_then(|root| crate::session::page_in_site(&url, root)) {
                Some(page) => self.navigation = Some(page),
                None => eprintln!("lfh: navigation to {url}: not a page of the site (an address outside it opens by take_opened only)"),
            }
        }
        for url in live.take_opened() {
            // The host hands these to the system; only what `external::allowed` lets through ever reaches it.
            if crate::external::allowed(&url).is_some() && self.opened.len() < 64 {
                self.opened.push_back(url);
            }
        }
    }
}

/// The views this library opened and has not freed, by address: a handle is checked here before it is read.
static VIEWS: Mutex<Option<HashSet<usize>>> = Mutex::new(None);

fn registered(view: *const LfhView) -> bool {
    VIEWS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|s| s.contains(&(view as usize)))
}

/// Whether `view` is a view this library opened and has not freed (a test's check that a destroy was done).
pub fn is_open(view: *const LfhView) -> bool {
    !view.is_null() && registered(view)
}

/// A call on a view, entered: the view's state set back when it ends, a destroy made meanwhile done then.
struct Call {
    view: *const LfhView,
}

impl Call {
    /// Enters a call on `view` when it may be called now; else the status that says why.
    ///
    /// # Safety
    /// `view` is null or comes from `lfh_view_open*` and was not freed.
    unsafe fn enter(view: *const LfhView) -> Result<Call, u32> {
        if view.is_null() || !registered(view) {
            return Err(LFH_INVALID_ARGUMENT);
        }
        // SAFETY: a registered view is alive (it leaves the registry before it is freed, on its own thread, never during a
        // call on it); only shared references to the handle are made, its contents are behind `inner`.
        let v = unsafe { &*view };
        if v.thread != std::thread::current().id() {
            return Err(LFH_WRONG_THREAD);
        }
        match v.state.get() {
            IDLE => {}
            IN_CALL => return Err(LFH_BUSY),
            _ => return Err(LFH_POISONED),
        }
        v.state.set(IN_CALL);
        Ok(Call { view })
    }

    fn handle(&self) -> &LfhView {
        // SAFETY: the view lives until this call ends (a destroy meanwhile only marks it).
        unsafe { &*self.view }
    }

    /// The view's contents, for this call only (no other call is in it: `enter`).
    #[allow(clippy::mut_from_ref)]
    fn inner(&self) -> &mut Inner {
        fault::point();
        // SAFETY: the state is IN_CALL, set by this call alone: no other reference to the contents exists.
        unsafe { &mut *self.handle().inner.get() }
    }

    /// Runs `f` on the view's contents with `host` as the current host for the page's scripts' clipboard; a panic
    /// caught poisons the view.
    fn run<T>(&self, host: *const LfhHost, fallback: T, f: impl FnOnce(&mut Inner) -> T) -> T {
        let previous = CURRENT_HOST.with(|h| h.replace(host));
        // (A panic of the page's work under a script's question is caught by the bridge: it poisons the view as well.)
        let result = crate::failed::attempt(|| f(self.inner()));
        CURRENT_HOST.with(|h| h.set(previous));
        match result {
            Ok(value) => value,
            Err(_) => {
                eprintln!("lfh: a panic was caught: the view takes no more calls but lfh_view_destroy");
                self.handle().state.set(POISONED);
                fallback
            }
        }
    }
}

impl Drop for Call {
    fn drop(&mut self) {
        let v = self.handle();
        if v.state.get() == IN_CALL {
            // Left by a panic outside `run` (the export's `guard` catches it): the view may be half changed, and takes no
            // more calls but lfh_view_destroy, as after a panic caught in `run`.
            v.state.set(if std::thread::panicking() { POISONED } else { IDLE });
        }
        if v.doomed.get() {
            // SAFETY: destroyed during this call, which was the last use; the box is the one `lfh_view_open*` made.
            free(self.view as *mut LfhView);
        }
    }
}

fn free(view: *mut LfhView) {
    if let Some(set) = VIEWS.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        set.remove(&(view as usize));
    }
    // SAFETY: the caller owns the box; a panic in the page's teardown stays here.
    let _ = catch_unwind(AssertUnwindSafe(|| drop(unsafe { Box::from_raw(view) })));
}

thread_local! {
    /// The host table of the call being made on this thread, for the page's scripts' clipboard (`clipboard_op`).
    static CURRENT_HOST: Cell<*const LfhHost> = const { Cell::new(std::ptr::null()) };
}

/// The page's scripts' clipboard operations, to the host of the call being made (asked only once
/// `scripts::clipboard_permitted` allowed them, `jsbridge`).
fn clipboard_op(op: &str, arg: &str) -> Option<Option<String>> {
    let host = CURRENT_HOST.with(Cell::get);
    if host.is_null() {
        return None;
    }
    // SAFETY: set for the duration of a call by `Call::run`, which the host made with a valid table.
    let host = unsafe { &*host };
    match op {
        "clipboard.write" => {
            clipboard_set(host, arg);
            Some(None)
        }
        "clipboard.read" => Some(Some(clipboard_get(host).unwrap_or_default())),
        _ => None,
    }
}

fn clipboard_set(host: &LfhHost, text: &str) {
    if let (Some(f), Ok(t)) = (host.clipboard_set, CString::new(text.replace('\0', ""))) {
        // SAFETY: the host promised a valid callback when it gave one; the string lives through the call.
        unsafe { f(host.context, t.as_ptr()) }
    }
}

fn clipboard_get(host: &LfhHost) -> Option<String> {
    let f = host.clipboard_get?;
    let mut buffer = vec![0u8; 4096];
    // SAFETY: as above; the buffer has the capacity given.
    let n = unsafe { f(host.context, buffer.as_mut_ptr().cast(), buffer.len() as u32) } as usize;
    if n >= buffer.len() {
        // A clipboard as large as the host says, up to 64 MB.
        buffer = vec![0u8; n.min(64 << 20) + 1];
        // SAFETY: as above.
        let again = unsafe { f(host.context, buffer.as_mut_ptr().cast(), buffer.len() as u32) } as usize;
        if again >= buffer.len() {
            return None;
        }
        buffer.truncate(again);
    } else {
        buffer.truncate(n);
    }
    String::from_utf8(buffer).ok()
}

/// Checks a host table: its size, its reserved slots.
///
/// # Safety
/// `host` is null or points to a table at least as large as its `size` says.
unsafe fn host_table<'a>(host: *const LfhHost) -> Option<&'a LfhHost> {
    if host.is_null() {
        return None;
    }
    // SAFETY: as documented; the size is read before the rest.
    let size = unsafe { std::ptr::addr_of!((*host).size).read_unaligned() };
    if (size as usize) < size_of::<LfhHost>() {
        return None;
    }
    // SAFETY: the table is as large as this library's.
    let host = unsafe { &*host };
    host.reserved.iter().all(|p| p.is_null()).then_some(host)
}

/// The host's glyphs a view keeps (a face's file, then its whole pixel size and code point; None: the face has none).
#[derive(Default)]
struct GlyphCache {
    faces: std::collections::HashMap<String, std::collections::HashMap<(i32, u32), Option<Glyph>>>,
    /// The host's variants (`glyph_variant`) by face file, then (the size's bits, code point, variant), with their flags.
    variants: std::collections::HashMap<String, std::collections::HashMap<(u32, u32, u32), Option<(Glyph, u32)>>>,
    /// Whether an atlas texture is a colour page, asked once a texture.
    colors: std::collections::HashMap<u32, bool>,
    count: usize,
}

/// The most glyphs a view keeps before it starts again (a page of every script and size).
const MAX_GLYPHS: usize = 1 << 16;

struct Bridge<'a> {
    host: &'a LfhHost,
    images: &'a mut ImageStore,
    glyphs: &'a mut GlyphCache,
    /// The device pixels a logical pixel of the last frame (where glyphs are snapped).
    scale: f32,
    /// The textures the host made, by key (`Textures::texture`).
    textures: &'a mut std::collections::HashMap<String, u32>,
}

impl Bridge<'_> {
    /// A glyph's variant from the host, asked once (`glyph_variant`), with its face's flags.
    fn variant(&mut self, font_file: &str, size: f32, codepoint: u32, variant: u32) -> Option<(Glyph, u32)> {
        let f = self.host.glyph_variant?;
        let key = (size.to_bits(), codepoint, variant);
        if let Some(known) = self.glyphs.variants.get(font_file).and_then(|face| face.get(&key)) {
            return *known;
        }
        let file = CString::new(font_file).ok()?;
        let mut out = LfhGlyphVariant::default();
        // SAFETY: the host promised a valid callback when it gave one; the strings and output live through the call.
        let found = unsafe { f(self.host.context, file.as_ptr(), size, codepoint, variant, &mut out) } != 0;
        if self.glyphs.count >= MAX_GLYPHS {
            *self.glyphs = GlyphCache::default();
        }
        let g = out.glyph;
        let answer = found.then_some((
            Glyph { texture: g.texture, width: g.width, height: g.height, bearing_x: g.bearing_x, bearing_y: g.bearing_y, uv: g.uv },
            out.flags,
        ));
        if let Some((glyph, flags)) = answer
            && glyph.texture != 0
        {
            self.glyphs.colors.insert(glyph.texture, flags & LFH_GLYPH_COLOR != 0);
        }
        self.glyphs.variants.entry(font_file.to_owned()).or_default().insert(key, answer);
        self.glyphs.count += 1;
        answer
    }

    /// Where a pen's glyph goes at a quarter-pixel pen: the pixel and the variant (the pen plus an eighth, its quarter).
    fn quarter(pen_x: f32) -> (f32, u32) {
        let shifted = pen_x + 0.125;
        let whole = shifted.floor();
        (whole, (((shifted - whole) * 4.0) as i32).clamp(0, 3) as u32)
    }
}

impl Bridge<'_> {
    fn upload(&mut self, key: &str, width: u32, height: u32, rgba: &[u8]) -> u32 {
        let Some(upload) = self.host.texture else { return 0 };
        if rgba.len() < width as usize * height as usize * 4 {
            return 0;
        }
        let name = CString::new(key.replace('\0', "")).unwrap_or_default();
        // SAFETY: the host promised a valid callback; the buffers live through the call.
        let texture = unsafe { upload(self.host.context, name.as_ptr(), width, height, rgba.as_ptr()) };
        if texture != 0 {
            self.textures.insert(key.to_owned(), texture);
        }
        texture
    }
}

impl Textures for Bridge<'_> {
    /// Made once a key (a key names its pixels: a shadow's, a gradient's at a size), as FrogLight's host keeps them; the
    /// host's texture callback then keeps its texture under that key, a later upload under it replacing it.
    fn texture(&mut self, key: &str, width: u32, height: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        if let Some(&known) = self.textures.get(key) {
            return known;
        }
        let rgba = make();
        self.upload(key, width, height, &rgba)
    }

    fn replace_texture(&mut self, key: &str, width: u32, height: u32, rgba: &[u8]) -> u32 {
        self.textures.remove(key);
        self.upload(key, width, height, rgba)
    }

    fn forget_texture(&mut self, key: &str) {
        self.textures.remove(key);
    }
}

impl Host for Bridge<'_> {
    fn glyph(&mut self, font_file: &str, size: f32, codepoint: u32) -> Option<Glyph> {
        if self.host.glyph_variant.is_some() {
            return self.variant(font_file, size, codepoint, 0).map(|(g, _)| g);
        }
        let f = self.host.glyph?;
        // The C ABI's glyph callback takes whole pixel sizes (lilyframe_host.h): the nearest one.
        let whole = (size.round_ties_even() as i32).max(1);
        // Asked of the host once a glyph (H4.7: nothing asked, nothing allocated, at rest).
        if let Some(known) = self.glyphs.faces.get(font_file).and_then(|face| face.get(&(whole, codepoint))) {
            return *known;
        }
        let file = CString::new(font_file).ok()?;
        let mut out = LfhGlyph::default();
        // SAFETY: as above.
        let found = unsafe { f(self.host.context, file.as_ptr(), whole, codepoint, &mut out) } != 0;
        if self.glyphs.count >= MAX_GLYPHS {
            *self.glyphs = GlyphCache::default();
        }
        let glyph = found.then_some(Glyph {
            texture: out.texture,
            width: out.width,
            height: out.height,
            bearing_x: out.bearing_x,
            bearing_y: out.bearing_y,
            uv: out.uv,
        });
        self.glyphs.faces.entry(font_file.to_owned()).or_default().insert((whole, codepoint), glyph);
        self.glyphs.count += 1;
        glyph
    }

    fn snap(&self, v: f32) -> f32 {
        // On the device's pixels at the frame's scale (half a logical pixel at 2x), as the hosts' engines snap.
        crate::draw::round(v * self.scale) / self.scale
    }

    fn place_glyph(&mut self, font_file: &str, size: f32, codepoint: u32, pen_x: f32) -> Option<(Glyph, f32)> {
        if self.host.glyph_variant.is_none() {
            let g = self.glyph(font_file, size, codepoint)?;
            return Some((g, self.snap(pen_x + g.bearing_x)));
        }
        // As FrogLight's EngineHost and the C# host's CachedFont.PlaceGlyph: at a quarter-pixel pen where the face says
        // so, its quarter picking one of four rasterisations; on the device's pixels otherwise.
        let (plain, flags) = self.variant(font_file, size, codepoint, 0)?;
        if flags & LFH_GLYPH_QUARTER_PENS == 0 {
            return Some((plain, self.snap(pen_x + plain.bearing_x)));
        }
        let (whole, quarter) = Self::quarter(pen_x);
        let g = if quarter == 0 { plain } else { self.variant(font_file, size, codepoint, quarter)?.0 };
        Some((g, whole + g.bearing_x))
    }

    fn place_glyph_variant(&mut self, font_file: &str, size: f32, codepoint: u32, pen_x: f32, grayscale: bool) -> Option<(Glyph, f32)> {
        if !grayscale || self.host.glyph_variant.is_none() {
            return self.place_glyph(font_file, size, codepoint, pen_x);
        }
        // In grayscale (a filtered layer's text, a mask), as Edge draws it: a face drawn corrected has its grayscale
        // glyphs; one not corrected is grayscale already.
        let (_, flags) = self.variant(font_file, size, codepoint, 0)?;
        if flags & LFH_GLYPH_CORRECTED == 0 {
            return self.place_glyph(font_file, size, codepoint, pen_x);
        }
        let quarter_pens = flags & LFH_GLYPH_QUARTER_PENS != 0;
        let (pixel, offset) = if quarter_pens { Self::quarter(pen_x) } else { (0.0, 0) };
        let (g, _) = self.variant(font_file, size, codepoint, offset | LFH_VARIANT_GRAYSCALE)?;
        Some((g, if quarter_pens { pixel + g.bearing_x } else { self.snap(pen_x + g.bearing_x) }))
    }

    fn text_corrected(&mut self, font_file: &str, size: f32) -> bool {
        // The face's flags, as its glyphs bring them ('n' asked when none was yet).
        self.host.glyph_variant.is_some()
            && self.variant(font_file, size, 'n' as u32, 0).is_some_and(|(_, flags)| flags & LFH_GLYPH_CORRECTED != 0)
    }

    fn blurs_layers(&self) -> bool {
        self.host.flags & LFH_HOST_BLURS_LAYERS != 0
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

    fn image_size_in(&self, address: &str, width: f32, height: f32) -> Option<(f32, f32)> {
        self.images.size_in(address, width, height)
    }

    fn has_image(&self, key: &str) -> bool {
        self.images.has(key)
    }

    fn is_svg(&self, address: &str) -> bool {
        self.images.is_svg(address)
    }

    fn svg_overflow(&self, address: &str, width: f32, height: f32) -> Option<[f64; 4]> {
        self.images.svg_overflow(address, width, height)
    }

    fn clipboard_set(&mut self, text: &str) {
        clipboard_set(self.host, text);
    }

    fn texture_is_color(&mut self, texture: u32) -> bool {
        if texture == 0 {
            return false;
        }
        if let Some(&known) = self.glyphs.colors.get(&texture) {
            return known;
        }
        // SAFETY: the host promised a valid callback when it gave one.
        let color = self.host.texture_is_color.is_some_and(|f| unsafe { f(self.host.context, texture) } == 1);
        self.glyphs.colors.insert(texture, color);
        color
    }

    fn clipboard_get(&mut self) -> Option<String> {
        clipboard_get(self.host)
    }

    fn frame_texture(&mut self, node: usize, content: Rect, scale: f32) -> Option<ImageTexture> {
        let f = self.host.frame_texture?;
        let mut out = LfhImage::default();
        // SAFETY: as above; the rectangle and the output live through the call.
        if unsafe { f(self.host.context, node as u32, &content, scale, &mut out) } != 1 || out.texture == 0 {
            return None;
        }
        Some(ImageTexture { texture: out.texture, width: out.width, height: out.height })
    }

    fn frame_pointer(&mut self, node: usize, pointer: &Pointer) -> bool {
        let Some(f) = self.host.frame_pointer else { return false };
        let p = LfhPointer {
            kind: pointer_kind_code(pointer.kind),
            x: pointer.x,
            y: pointer.y,
            button: pointer.button,
            notches: pointer.notches,
            mods: pointer.shift as u32,
        };
        // SAFETY: as above.
        unsafe { f(self.host.context, node as u32, &p) == 1 }
    }
}

fn pointer_kind(kind: u32) -> Option<PointerKind> {
    Some(match kind {
        1 => PointerKind::Move,
        2 => PointerKind::Down,
        3 => PointerKind::Up,
        4 => PointerKind::Scroll,
        5 => PointerKind::Pixels,
        _ => return None,
    })
}

fn pointer_kind_code(kind: PointerKind) -> u32 {
    match kind {
        PointerKind::Move => 1,
        PointerKind::Down => 2,
        PointerKind::Up => 3,
        PointerKind::Scroll => 4,
        PointerKind::Pixels => 5,
        #[allow(unreachable_patterns)]
        _ => 0,
    }
}

/// A NUL-terminated UTF-8 string argument; None for null or not UTF-8.
///
/// # Safety
/// `p` is null or a NUL-terminated string.
unsafe fn text<'a>(p: *const c_char) -> Option<&'a str> {
    if p.is_null() {
        return None;
    }
    // SAFETY: as documented.
    unsafe { CStr::from_ptr(p) }.to_str().ok()
}

/// Writes `value` (UTF-8, NUL-terminated) into `buffer` when it fits, its length in bytes into `length`.
///
/// # Safety
/// `buffer` has `capacity` bytes (or is null with 0); `length` is writable.
unsafe fn give(value: &str, buffer: *mut c_char, capacity: u32, length: *mut u32) -> bool {
    let n = value.len().min(u32::MAX as usize - 1);
    // SAFETY: as documented.
    unsafe { length.write(n as u32) };
    if buffer.is_null() || (capacity as usize) < n + 1 {
        return false;
    }
    // SAFETY: as documented; `n + 1` bytes fit.
    unsafe {
        std::ptr::copy_nonoverlapping(value.as_ptr(), buffer.cast::<u8>(), n);
        buffer.add(n).write(0);
    }
    true
}

fn boxed(inner: Inner) -> *mut LfhView {
    let view = Box::into_raw(Box::new(LfhView {
        thread: std::thread::current().id(),
        state: Cell::new(IDLE),
        doomed: Cell::new(false),
        inner: UnsafeCell::new(inner),
    }));
    VIEWS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashSet::new).insert(view as usize);
    view
}

/// What every export runs its work in: a panic is caught there and `fallback` returned (LFH_PANIC for a status, the
/// empty value otherwise), never unwound into the host, which an `extern "C"` function cannot do: the process aborted
/// (0xC0000409 on Windows). The security audit of 2026-11-25, H1: `lfh_view_animating`, outside any, aborted the host
/// on a page's `setTimeout(f, 1e300)`. `tests/ffi_guard.rs` checks that each export of this file goes through it, and
/// `tests/ffi_panic.rs` that a panic in each one's work is caught (`fault`).
fn guard<T>(fallback: T, f: impl FnOnce() -> T) -> T {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(fallback)
}

/// A panic a test asks for where an export does its work (`tests/ffi_panic.rs`): armed on the calling thread, the next
/// `point` reached panics. Its points are where a view's contents are reached (`Call::inner`: every export on a view) and
/// at the start of the other exports' work; an export that did part of its work outside `guard` would take the panic
/// across the ABI and abort the test. Not in the C ABI: a host cannot arm it.
#[doc(hidden)]
pub mod fault {
    use std::cell::Cell;

    thread_local! {
        static ARMED: Cell<bool> = const { Cell::new(false) };
    }

    /// The next point reached on this thread panics.
    pub fn arm() {
        ARMED.with(|a| a.set(true));
    }

    /// Whether a panic asked for is still waiting (no point was reached).
    pub fn armed() -> bool {
        ARMED.with(|a| a.get())
    }

    pub(super) fn point() {
        if ARMED.with(|a| a.replace(false)) {
            panic!("a fault a test asked for");
        }
    }
}

/// Part 4: the inspector of a document the host draws itself (`lfh_inspect_*`).
#[cfg(feature = "inspector")]
#[path = "ffi_inspect.rs"]
pub mod inspect;
#[cfg(feature = "inspector")]
pub use inspect::*;

#[unsafe(no_mangle)]
pub extern "C" fn lfh_abi_version() -> u32 {
    guard(HOST_ABI_VERSION, || HOST_ABI_VERSION)
}

/// Enable complete emoji sequences for the calling thread's glyph callbacks.
#[unsafe(no_mangle)]
pub extern "C" fn lfh_enable_emoji_sequences() -> u32 {
    guard(LFH_PANIC, || {
        fault::point();
        crate::clusters::emoji::enable();
        LFH_OK
    })
}

/// The UTF-16 sequence of this glyph, -1 for a continuation, 0 for ordinary text.
///
/// # Safety
/// `file` is the callback's NUL-terminated face name. `out` is null or writable for `capacity` units.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_emoji_sequence(file: *const c_char, codepoint: u32, out: *mut u16, capacity: u32) -> i32 {
    guard(0, || {
        fault::point();
        if file.is_null() || codepoint < 0x231A {
            return 0;
        }
        // SAFETY: the name belongs to the calling glyph callback.
        let Ok(file) = unsafe { CStr::from_ptr(file) }.to_str() else { return 0 };
        crate::clusters::emoji::lookup(file, codepoint, |units| {
            if units.is_empty() {
                return -1;
            }
            if !out.is_null() && units.len() <= capacity as usize {
                // SAFETY: capacity was checked and the source is private to the host.
                unsafe { std::ptr::copy_nonoverlapping(units.as_ptr(), out, units.len()) };
            }
            units.len() as i32
        }).unwrap_or(0)
    })
}

/// ABI 3: installs the engine's text functions for the process, before the first view opens. The first call counts:
/// `LFH_ALREADY_SET` after it (or once a page was compiled without them).
///
/// # Safety
/// `engine` is null or a table at least as large as its `size` says, its functions the engine's.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_install_engine(abi: u32, engine: *const LfhEngine) -> u32 {
    guard(LFH_PANIC, || {
        fault::point();
        if abi != HOST_ABI_VERSION {
            return LFH_ABI_MISMATCH;
        }
        if engine.is_null() {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: as documented; the size first.
        let size = unsafe { std::ptr::addr_of!((*engine).size).read_unaligned() };
        if (size as usize) < size_of::<LfhEngine>() {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: as documented.
        let e = unsafe { &*engine };
        if !e.reserved.iter().all(|p| p.is_null()) {
            return LFH_INVALID_ARGUMENT;
        }
        let fallback = crate::font_fallback::install(e.font_fallback_runs);
        let clusters = crate::clusters::install(e.font_shape_clusters, e.font_cluster_advance);
        if fallback && clusters { LFH_OK } else { LFH_ALREADY_SET }
    })
}

/// ABI 3: prefers-color-scheme for every page the process compiles or restyles from now on: 0 the system's, 1 light, 2
/// dark (FrogLight's --color-scheme).
#[unsafe(no_mangle)]
pub extern "C" fn lfh_set_color_scheme(scheme: u32) -> u32 {
    guard(LFH_PANIC, || {
        fault::point();
        let dark = match scheme {
            0 => None,
            1 => Some(false),
            2 => Some(true),
            _ => return LFH_INVALID_ARGUMENT,
        };
        crate::set_color_scheme(dark);
        LFH_OK
    })
}

/// ABI 3 (added): the device every page the process compiles from now on is shown on (docs/mobile.md): `platform` one
/// of android, ios, windows, macos, linux, web and `form_factor` one of mobile, tablet, desktop (NUL-terminated, case
/// ignored; null keeps the current one), `touch` 1 for a finger's pointer (`pointer: coarse`, `hover: none`), and
/// `marks_root` 1 for the pages' root to get `data-platform` and `data-form-factor`. LFH_INVALID_ARGUMENT for another
/// name, nothing changed.
///
/// # Safety
/// `platform` and `form_factor` must each be null or a valid C string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_set_device(platform: *const c_char, form_factor: *const c_char, touch: u32, marks_root: u32) -> u32 {
    guard(LFH_PANIC, || {
        fault::point();
        let mut device = crate::device::get();
        // SAFETY: the caller's contract: null or a C string.
        let name = |p: *const c_char| (!p.is_null()).then(|| unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned());
        if let Some(p) = name(platform) {
            let Some(p) = crate::device::platform_named(&p) else { return LFH_INVALID_ARGUMENT };
            device.platform = p;
        }
        if let Some(f) = name(form_factor) {
            let Some(f) = crate::device::form_factor_named(&f) else { return LFH_INVALID_ARGUMENT };
            device.form_factor = f;
        }
        (device.touch, device.marks_root) = (touch != 0, marks_root != 0);
        crate::device::set(device);
        LFH_OK
    })
}

/// ABI 3 (added): `env(safe-area-inset-*)` for pages compiled from now on, in CSS px (top, right, bottom, left; a
/// negative or non-finite one is 0; LFH_INVALID_ARGUMENT for one past 10 000, nothing changed): the system's bars over a
/// page laid out under them (`viewport-fit=cover`). A page
/// already open takes them when it is compiled again.
#[unsafe(no_mangle)]
pub extern "C" fn lfh_set_safe_area(top: f64, right: f64, bottom: f64, left: f64) -> u32 {
    guard(LFH_PANIC, || {
        fault::point();
        let insets = [top, right, bottom, left];
        // A budget that fails closed: an inset past any screen is the caller's mistake, refused with nothing changed.
        if insets.iter().any(|v| v.is_finite() && *v > crate::device::MAX_INSET) {
            return LFH_INVALID_ARGUMENT;
        }
        crate::device::set_safe_area(insets);
        LFH_OK
    })
}

/// What the memory budget saw (`lfh_memory_stats`), in bytes and counts. `size` is the caller's: at least this struct's.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct LfhMemoryStats {
    pub size: u32,
    pub reserved: u32,
    pub budget: u64,
    pub usage: u64,
    pub peak: u64,
    pub soft_limit: u64,
    pub soft_overs: u64,
    pub hard_overs: u64,
    pub released: u64,
    pub pressure_events: u64,
}

/// The largest budget taken, in MB (1 TB): past it the caller's mistake, refused with nothing changed.
pub const LFH_MAX_MEMORY_BUDGET_MB: u64 = 1 << 20;

thread_local! {
    /// The process's memory budget, on the thread that made it (`lfh_set_memory_budget`): only it governs.
    static MEMORY: std::cell::RefCell<Option<MemoryBudget>> = const { std::cell::RefCell::new(None) };
}
/// The thread the budget was made on, while it lives: none before, after a failed start, and once that thread ended
/// (its budget dropped with it), so that another thread may make one again.
static MEMORY_THREAD: std::sync::Mutex<Option<std::thread::ThreadId>> = std::sync::Mutex::new(None);

fn memory_owner() -> std::sync::MutexGuard<'static, Option<std::thread::ThreadId>> {
    MEMORY_THREAD.lock().unwrap_or_else(|e| e.into_inner())
}

/// The budget and the thread it belongs to: dropped (the thread ended), the thread is no longer the budget's.
struct MemoryBudget {
    budget: crate::memory::Budget,
    thread: std::thread::ThreadId,
}

impl Drop for MemoryBudget {
    fn drop(&mut self) {
        let mut owner = memory_owner();
        if *owner == Some(self.thread) {
            *owner = None;
        }
    }
}

/// What this host lends the budget: the fetched images' cache. The views' textures, the engine's targets and the
/// script heaps are the caller's (the C# host), which gives them back itself; the rest of the process is counted.
struct LfhHolder;

impl crate::memory::Holder for LfhHolder {
    fn usage(&self, kind: crate::memory::Kind) -> u64 {
        match kind {
            crate::memory::Kind::Images => crate::images::web_images_bytes(),
            _ => 0,
        }
    }
    fn release(&mut self, kind: crate::memory::Kind, max: u64, pressed: bool) -> u64 {
        match kind {
            // (Pressed only: an `<img>` compiled again would not find its source; see `release_web_images`.)
            crate::memory::Kind::Images if pressed => crate::images::release_web_images(max),
            _ => 0,
        }
    }
}

/// Whether the caller may use the budget: the thread it belongs to, or any while there is none (with `take`, the
/// caller's then becomes it).
fn memory_thread(take: bool) -> bool {
    let me = std::thread::current().id();
    let mut owner = memory_owner();
    match *owner {
        Some(t) => t == me,
        None => {
            if take {
                *owner = Some(me);
            }
            true
        }
    }
}

/// ABI 3 (added): the memory budget of the process's pages, in MB (lilyframe-host's `memory`, on frog-memory); 0
/// turns it off (counted, nothing given back but on the system's pressure). The first call makes it on the caller's
/// thread, which alone may call the `lfh_memory_*` functions after (LFH_WRONG_THREAD elsewhere) until it ends (its
/// budget then gone, another thread may make one); later calls change its size. LFH_INVALID_ARGUMENT past `LFH_MAX_MEMORY_BUDGET_MB`, nothing changed; LFH_CORE_FAILED when frog-memory
/// cannot start. Going past the budget never stops a page: it is said, and given to the black box.
#[unsafe(no_mangle)]
pub extern "C" fn lfh_set_memory_budget(budget_mb: u64) -> u32 {
    guard(LFH_PANIC, || {
        fault::point();
        if budget_mb > LFH_MAX_MEMORY_BUDGET_MB {
            return LFH_INVALID_ARGUMENT;
        }
        if !memory_thread(true) {
            return LFH_WRONG_THREAD;
        }
        MEMORY.with(|m| {
            let mut m = m.borrow_mut();
            match m.as_mut() {
                Some(owned) => match owned.budget.set_budget(budget_mb << 20) {
                    Ok(()) => LFH_OK,
                    Err(_) => LFH_CORE_FAILED,
                },
                None => match crate::memory::Budget::new(budget_mb << 20, || {}) {
                    Ok(budget) => {
                        let _ = budget.watch_os();
                        *m = Some(MemoryBudget { budget, thread: std::thread::current().id() });
                        LFH_OK
                    }
                    Err(_) => {
                        // (Not started: the thread is not the budget's.)
                        *memory_owner() = None;
                        LFH_CORE_FAILED
                    }
                },
            }
        })
    })
}

/// ABI 3 (added): the host's turn between two frames, on the budget's thread: the accounts pushed, then a pass when
/// one was asked (a threshold crossed, the system's pressure). LFH_OK with no budget made. Nothing wakes the host
/// for it: call it also while no frame is drawn (every 250 ms to 1 s), or the system's pressure waits for the next
/// frame.
#[unsafe(no_mangle)]
pub extern "C" fn lfh_memory_govern() -> u32 {
    guard(LFH_PANIC, || {
        fault::point();
        if !memory_thread(false) {
            return LFH_WRONG_THREAD;
        }
        MEMORY.with(|m| {
            if let Some(MemoryBudget { budget, .. }) = m.borrow().as_ref() {
                let mut holder = LfhHolder;
                budget.update(&holder);
                if budget.due() {
                    budget.govern(&mut holder);
                }
            }
        });
        LFH_OK
    })
}

/// ABI 3 (added): what the budget saw, written to `out` (its `size` set by the caller to at least
/// `sizeof(LfhMemoryStats)`, LFH_INVALID_ARGUMENT else); all 0 with no budget made. On the budget's thread.
///
/// # Safety
/// `out` must be null or point to writable memory of at least its `size` field's bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_memory_stats(out: *mut LfhMemoryStats) -> u32 {
    guard(LFH_PANIC, || {
        fault::point();
        if out.is_null() {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: as documented; the size first.
        let size = unsafe { std::ptr::addr_of!((*out).size).read_unaligned() };
        if (size as usize) < size_of::<LfhMemoryStats>() {
            return LFH_INVALID_ARGUMENT;
        }
        if !memory_thread(false) {
            return LFH_WRONG_THREAD;
        }
        let s = MEMORY.with(|m| m.borrow().as_ref().map(|b| b.budget.stats())).unwrap_or_default();
        let stats = LfhMemoryStats {
            size: size_of::<LfhMemoryStats>() as u32,
            reserved: 0,
            budget: s.budget,
            usage: s.usage,
            peak: s.peak,
            soft_limit: s.soft_limit,
            soft_overs: s.soft_overs,
            hard_overs: s.hard_overs,
            released: s.released,
            pressure_events: s.pressure_events,
        };
        // SAFETY: as documented (checked large enough).
        unsafe { out.write_unaligned(stats) };
        LFH_OK
    })
}

/// Opens a bundle (`path`, NUL-terminated UTF-8). On success writes a view owned by the caller.
///
/// # Safety
/// `path` must be a valid C string and `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_open(abi: u32, path: *const c_char, out: *mut *mut LfhView) -> u32 {
    guard(LFH_PANIC, || {
        fault::point();
        if abi != HOST_ABI_VERSION {
            return LFH_ABI_MISMATCH;
        }
        if path.is_null() || out.is_null() {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: checked non-null; the caller promised a C string.
        let Some(path) = (unsafe { text(path) }) else { return LFH_INVALID_ARGUMENT };
        catch_unwind(AssertUnwindSafe(|| match crate::open(std::path::Path::new(path), None) {
            Ok(opened) => {
                // An SVG its bundle names by its address is read from the bundle's own folder only, until its host names its
                // site (lfh_view_set_site).
                let mut images = ImageStore::new(opened.images);
                let folder = std::path::absolute(path).ok().and_then(|p| p.parent().map(|d| d.to_string_lossy().into_owned()));
                images.set_root(folder.as_deref());
                let inner = Inner::new(opened.view, images, opened.viewport);
                // SAFETY: checked non-null.
                unsafe { out.write(boxed(inner)) };
                LFH_OK
            }
            Err(e) => {
                eprintln!("lfh_view_open: {e}");
                LFH_OPEN_FAILED
            }
        }))
        .unwrap_or(LFH_PANIC)
    })
}

/// ABI 3: compiles the page `options.page` of the site in `options.folder` in the process for a window of
/// `options.width` by `options.height`, its scripts run by the JS bridge `options.jsbridge` (none without it) with the
/// capabilities `options.capabilities` granted and nothing else; writes a view owned by the caller.
///
/// # Safety
/// `options` is null or a table at least as large as its `size` says, its strings valid; `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_open_site(abi: u32, options: *const LfhSiteOptions, out: *mut *mut LfhView) -> u32 {
    guard(LFH_PANIC, || {
        fault::point();
        if abi != HOST_ABI_VERSION {
            return LFH_ABI_MISMATCH;
        }
        if options.is_null() || out.is_null() {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: as documented; the size first.
        let size = unsafe { std::ptr::addr_of!((*options).size).read_unaligned() };
        if (size as usize) < size_of::<LfhSiteOptions>() {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: as documented.
        let o = unsafe { &*options };
        if o.flags & !LFH_SITE_FLAGS != 0 || o.reserved0 != 0 || !o.reserved.iter().all(|p| p.is_null()) {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: the strings are the caller's, valid for the call.
        let (Some(folder), Some(page)) = (unsafe { text(o.folder) }, unsafe { text(o.page) }) else { return LFH_INVALID_ARGUMENT };
        let folder_path = std::path::Path::new(folder);
        if !folder_path.is_absolute() || page.is_empty() || page.contains('\0') {
            return LFH_INVALID_ARGUMENT;
        }
        // A share or a device path, by its text alone, before anything asks the file system (the check of main after the
        // merge of 26/11, S-1: `is_dir` of `\\192.0.2.1\share` contacted the server, SMB and maybe NTLM, and answered
        // after 21 s). `local_folder` is the rule lfh_view_set_site has: a drive letter's folder, no other colon.
        // (And a drive mapped to a share: the system's table of drives says so without contacting it.)
        if !local_folder(folder) || cfg!(windows) && !crate::files::local_drive(folder.as_bytes()[0]) {
            return LFH_INVALID_ARGUMENT;
        }
        // A folder that is not there: the site cannot be opened (LFH_OPEN_FAILED, as the header says), asked before the
        // page's rule, which judges no page of a folder it cannot resolve (within_root since within-root-unc's R5: a
        // root that cannot be resolved holds nothing) and would call it a bad argument.
        if !folder_path.is_dir() {
            return LFH_OPEN_FAILED;
        }
        // A page of the folder's only: relative, no `..`, no colon, inside it once its links are resolved (`page_of_site`).
        if !crate::files::page_of_site(folder, page) {
            return LFH_INVALID_ARGUMENT;
        }
        if !(o.width.is_finite() && o.height.is_finite() && o.width >= 1.0 && o.height >= 1.0 && o.width <= 16384.0 && o.height <= 16384.0) {
            return LFH_INVALID_ARGUMENT;
        }
        let jsbridge = if o.jsbridge.is_null() {
            None
        } else {
            // SAFETY: as above.
            match unsafe { text(o.jsbridge) } {
                Some(p) if std::path::Path::new(p).is_absolute() => Some(std::path::PathBuf::from(p)),
                _ => return LFH_INVALID_ARGUMENT,
            }
        };
        let declared = if o.capabilities.is_null() || o.capabilities_length == 0 {
            ""
        } else {
            // SAFETY: the caller gives `capabilities_length` bytes.
            let bytes = unsafe { std::slice::from_raw_parts(o.capabilities.cast::<u8>(), o.capabilities_length as usize) };
            match std::str::from_utf8(bytes) {
                Ok(t) => t,
                Err(_) => return LFH_CAPABILITIES_REFUSED,
            }
        };
        let (grants, bridge_text) = match crate::grants::declared(declared) {
            Ok(g) => g,
            Err(why) => {
                eprintln!("lfh_view_open_site: {why}: nothing opened");
                return LFH_CAPABILITIES_REFUSED;
            }
        };
        let (app, overlay) = (o.flags & LFH_SITE_APP != 0, o.flags & LFH_SITE_OVERLAY != 0);
        let (width, height) = (o.width as f64, o.height as f64);
        catch_unwind(AssertUnwindSafe(|| {
            let opened = if app {
                crate::open_app(folder, page, width, height, None, overlay)
            } else {
                crate::open_site(folder, page, width, height, None)
            };
            let mut opened = match opened {
                Ok(o) => o,
                Err(e) => {
                    eprintln!("lfh_view_open_site: {e}");
                    return LFH_OPEN_FAILED;
                }
            };
            let mut view = opened.view;
            // Where the page's iframes find their pages: the site's folder and the page's.
            let page_file = page.split(['?', '#']).next().unwrap_or(page);
            let directory = folder_path.join(page_file).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| folder.to_owned());
            view.frame_site = Some(crate::frames::FrameSite { root: folder.to_owned(), directory });
            let dom = opened.dom.take();
            let has_scripts = !opened.scripts.is_empty() || dom.as_ref().is_some_and(|d| d.has_scripts());
            let mut refused = false;
            let world: Option<Box<dyn crate::scripts::JsWorld>> = match (&jsbridge, has_scripts) {
                (Some(path), true) => match crate::jsbridge::load(path) {
                    Ok(api) => {
                        let world = crate::jsbridge::World::open(api, &bridge_text, Some(clipboard_op));
                        // The page's iframes: each in a world of the same bridge, granted nothing (C3) but the page's
                        // scripts' memory (`frame_lines`: the page's, never more), sharing the page's ports
                        // (MessagePorts pass between them in their messages).
                        let hub = world.as_ref().and_then(|w| w.port_hub());
                        let frame_caps = crate::grants::frame_lines(&bridge_text);
                        view.worlds = Some(std::rc::Rc::new(move || {
                            crate::jsbridge::World::open_in(api, &frame_caps, Some(clipboard_op), hub).map(|w| Box::new(w) as Box<dyn crate::scripts::JsWorld>)
                        }));
                        world.map(|w| {
                            refused = w.capabilities_refused;
                            Box::new(w) as Box<dyn crate::scripts::JsWorld>
                        })
                    }
                    Err(why) => {
                        eprintln!("lfh_view_open_site: {why}: the page's scripts do not run");
                        None
                    }
                },
                _ => None,
            };
            let live = LiveScripts::new(world, dom, std::mem::take(&mut opened.scripts), opened.live.take(), grants);
            let mut images = ImageStore::new(std::mem::take(&mut opened.images));
            images.set_root(Some(folder));
            let mut inner = Inner::new(view, images, (width, height));
            inner.live = Some(live);
            inner.root = Some(folder.to_owned());
            inner.capabilities_refused = refused;
            // SAFETY: checked non-null.
            unsafe { out.write(boxed(inner)) };
            LFH_OK
        }))
        .unwrap_or(LFH_PANIC)
    })
}

/// Frees a view: `LFH_OK`; `LFH_BUSY` when called from inside a call on it (a host's callback), freed when that call
/// ends; `LFH_WRONG_THREAD` (not freed) from another thread than the one that opened it.
///
/// A handle already freed, or never opened, is `LFH_INVALID_ARGUMENT`.
///
/// # Safety
/// `view` must come from `lfh_view_open*` and not be used afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_destroy(view: *mut LfhView) -> u32 {
    guard(LFH_PANIC, || {
        fault::point();
        if view.is_null() || !registered(view) {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: as documented.
        let v = unsafe { &*view };
        if v.thread != std::thread::current().id() {
            return LFH_WRONG_THREAD;
        }
        if v.state.get() == IN_CALL {
            v.doomed.set(true);
            return LFH_BUSY;
        }
        free(view);
        LFH_OK
    })
}

/// ABI 3: what the view is (`lfh_info`).
///
/// # Safety
/// `view` must be valid and `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_info(view: *const LfhView, out: *mut LfhViewInfo) -> u32 {
    guard(LFH_PANIC, || {
        if out.is_null() {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: as documented.
        let call = match unsafe { Call::enter(view) } {
            Ok(c) => c,
            Err(status) => return status,
        };
        call.run(std::ptr::null(), LFH_PANIC, |v| {
            let mut flags = 0;
            let mut granted = 0;
            if let Some(live) = &v.live {
                flags |= LFH_VIEW_SITE;
                if live.has_world() {
                    flags |= LFH_VIEW_SCRIPTS;
                }
                if live.started() {
                    flags |= LFH_VIEW_STARTED;
                }
                let g = live.grants();
                for (on, bit) in [
                    (g.fs.is_some(), LFH_GRANT_FS),
                    (g.pty, LFH_GRANT_PTY),
                    (g.clipboard_read, LFH_GRANT_CLIPBOARD_READ),
                    (g.clipboard_write, LFH_GRANT_CLIPBOARD_WRITE),
                    (g.trusted_bytecode, LFH_GRANT_TRUSTED_BYTECODE),
                    (g.open_external, LFH_GRANT_OPEN_EXTERNAL),
                    (g.node, LFH_GRANT_NODE),
                ] {
                    if on {
                        granted |= bit;
                    }
                }
            }
            if v.view.app_window.is_some() {
                flags |= LFH_VIEW_APP;
            }
            if v.capabilities_refused {
                flags |= LFH_VIEW_CAPABILITIES_REFUSED;
            }
            let info = LfhViewInfo {
                flags,
                granted,
                node_count: v.view.page.nodes.len() as u32,
                frames: v.view.frames.min(u32::MAX as u64) as u32,
                viewport_width: v.viewport.0 as f32,
                viewport_height: v.viewport.1 as f32,
            };
            // SAFETY: as documented.
            unsafe { out.write(info) };
            LFH_OK
        })
    })
}

/// Lays the page out in `x, y, w, h` and draws a frame; `lfh_view_items` and `lfh_view_clips` then hold it. A site's page
/// has its scripts' turn first (their timers, the viewport, their start after the first frame).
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
    guard(LFH_PANIC, || {
        if item_count.is_null() || clip_count.is_null() {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: as documented.
        let Some(table) = (unsafe { host_table(host) }) else { return LFH_INVALID_ARGUMENT };
        if ![x, y, w, h, scale].iter().all(|v| v.is_finite()) || w < 0.0 || h < 0.0 || scale <= 0.0 {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: as documented.
        let call = match unsafe { Call::enter(view) } {
            Ok(c) => c,
            Err(status) => return status,
        };
        call.run(host, LFH_PANIC, |v| {
            let status = v.draw(table, Rect::new(x, y, w, h), scale);
            // SAFETY: as documented.
            unsafe {
                item_count.write(v.list.items.len() as u32);
                clip_count.write(v.list.clips.len() as u32);
            }
            status
        })
    })
}

/// H4.4: a frame in one call. Lays the page out in `x, y, w, h` at `scale` and draws it, as `lfh_view_frame`; `out`
/// (its `size` set by the host) then holds the list and its tables, the cursor, whether it animates, when it wants its
/// next frame, the scroll and the picture's number. Returns the call's status (the frame's own is `out.status`).
///
/// # Safety
/// `view` and `host` must be valid; `out` writable, at least as large as its `size` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_render(view: *mut LfhView, host: *const LfhHost, x: f32, y: f32, w: f32, h: f32, scale: f32, out: *mut LfhFrame) -> u32 {
    guard(LFH_PANIC, || {
        if out.is_null() {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: as documented; the size first.
        let size = unsafe { std::ptr::addr_of!((*out).size).read_unaligned() };
        if (size as usize) < size_of::<LfhFrame>() {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: as documented.
        let Some(table) = (unsafe { host_table(host) }) else { return LFH_INVALID_ARGUMENT };
        if ![x, y, w, h, scale].iter().all(|v| v.is_finite()) || w < 0.0 || h < 0.0 || scale <= 0.0 {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: as documented.
        let call = match unsafe { Call::enter(view) } {
            Ok(c) => c,
            Err(status) => return status,
        };
        call.run(host, LFH_PANIC, |v| {
            let status = v.draw(table, Rect::new(x, y, w, h), scale);
            // SAFETY: as documented.
            unsafe { out.write(v.frame_out(status)) };
            LFH_OK
        })
    })
}

/// H4.4: the glyphs the view keeps of the host's forgotten (the host's atlas changed: a font given back, a scale
/// changed); they are asked again as they are drawn.
///
/// # Safety
/// `view` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_forget_glyphs(view: *mut LfhView) -> u32 {
    guard(LFH_PANIC, || {
        // SAFETY: as documented.
        let call = match unsafe { Call::enter(view) } {
            Ok(c) => c,
            Err(status) => return status,
        };
        call.run(std::ptr::null(), LFH_PANIC, |v| {
            v.glyphs = GlyphCache::default();
            LFH_OK
        })
    })
}

/// An absolute local folder by its form alone: a drive letter's on Windows (`C:\…` or `C:/…`, no other colon), `/`
/// elsewhere; never a share or a device path (`\\host\…`, `//…`, `\\?\`, `\\.\`). Nothing on the disk is read to say so.
fn local_folder(a: &str) -> bool {
    let b = a.as_bytes();
    if b.len() >= 2 && matches!(b[0], b'\\' | b'/') && matches!(b[1], b'\\' | b'/') {
        return false;
    }
    if cfg!(windows) {
        b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/') && !a[2..].contains(':')
    } else {
        a.starts_with('/')
    }
}

/// H4.4: the site a bundle's view belongs to, named by its host (as FrogLight's --site): where its iframes find their
/// pages, `folder` its root and `page` the page's path in it (its folder the iframes' relative addresses start from).
/// Never inferred from the bundle (trust's C3: a bundle's own `site` is not taken). `folder` must be an absolute local
/// folder that exists (no share, no device path); `page` a relative path in it.
///
/// # Safety
/// `view` must be valid; `folder` and `page` NUL-terminated UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_set_site(view: *mut LfhView, folder: *const c_char, page: *const c_char) -> u32 {
    guard(LFH_PANIC, || {
        // SAFETY: the caller's strings, valid for the call.
        let (Some(folder), Some(page)) = (unsafe { text(folder) }, unsafe { text(page) }) else { return LFH_INVALID_ARGUMENT };
        let page = page.split(['?', '#']).next().unwrap_or("");
        let relative = !page.is_empty() && !std::path::Path::new(page).has_root() && !page.contains(':') && !page.split(['/', '\\']).any(|p| p == "..");
        if !local_folder(folder) || !relative {
            return LFH_INVALID_ARGUMENT;
        }
        let root = std::path::Path::new(folder);
        if !root.is_dir() {
            return LFH_INVALID_ARGUMENT;
        }
        // A page of the folder's, as lfh_view_open_site's is (`page_of_site`): inside it once its links and junctions are
        // resolved, a page not there yet judged by its deepest folder that is.
        if !crate::files::page_of_site(folder, page) {
            return LFH_INVALID_ARGUMENT;
        }
        let directory = root.join(page).parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_else(|| folder.to_owned());
        // SAFETY: as documented.
        let call = match unsafe { Call::enter(view) } {
            Ok(c) => c,
            Err(status) => return status,
        };
        call.run(std::ptr::null(), LFH_PANIC, |v| {
            v.view.frame_site = Some(crate::frames::FrameSite { root: folder.to_owned(), directory: directory.clone() });
            // (And where the bundle's SVG images named by their address are read from.)
            v.images.set_root(Some(folder));
            LFH_OK
        })
    })
}

/// H4.4: the view's clock for its transitions and animations: `on` 1, a frame a 60th of a second whatever the
/// machine's speed (a capture's or a test's, as FrogLight's --capture and the C# host's captures count it); 0, the real
/// time (the default). Another value is refused.
///
/// # Safety
/// `view` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_set_virtual_clock(view: *mut LfhView, on: u32) -> u32 {
    guard(LFH_PANIC, || {
        if on > 1 {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: as documented.
        let call = match unsafe { Call::enter(view) } {
            Ok(c) => c,
            Err(status) => return status,
        };
        call.run(std::ptr::null(), LFH_PANIC, |v| {
            v.view.motion_virtual_clock = on == 1;
            LFH_OK
        })
    })
}

/// H4.4: a batch of input in one call (`count` events, at most `LFH_MAX_EVENTS`), each given in order as
/// `lfh_view_pointer`, `lfh_view_key` and `lfh_view_text` give theirs; `taken` (may be null; `count` bytes) set to
/// 1 for each key the page's scripts took. A batch with an event that is not one is refused whole (none given).
///
/// # Safety
/// `view` and `host` must be valid; `events` has `count` entries; `taken` null or `count` writable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_events(view: *mut LfhView, host: *const LfhHost, events: *const LfhEvent, count: u32, taken: *mut u8) -> u32 {
    guard(LFH_PANIC, || {
        if count > LFH_MAX_EVENTS || (count > 0 && events.is_null()) {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: as documented.
        let Some(table) = (unsafe { host_table(host) }) else { return LFH_INVALID_ARGUMENT };
        // SAFETY: `count` entries, as documented (none when 0).
        let batch = if count == 0 { &[][..] } else { unsafe { std::slice::from_raw_parts(events, count as usize) } };
        if !batch.iter().all(|e| checked(e).is_some()) {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: as documented.
        let call = match unsafe { Call::enter(view) } {
            Ok(c) => c,
            Err(status) => return status,
        };
        call.run(host, LFH_PANIC, |v| {
            for (i, e) in batch.iter().enumerate() {
                let Some(input) = checked(e) else { continue };
                let took = v.input(table, input);
                if !taken.is_null() {
                    // SAFETY: `count` writable bytes, as documented.
                    unsafe { taken.add(i).write(took as u8) };
                }
            }
            LFH_OK
        })
    })
}

/// ABI 2: what the last frame's list holds besides its items and clips (its matrices, filters and their steps, and
/// whether it needs layers, backdrops or blending).
///
/// # Safety
/// `view` must be valid and `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_frame_info(view: *const LfhView, out: *mut LfhFrameInfo) -> u32 {
    guard(LFH_PANIC, || {
        if out.is_null() {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: as documented.
        let call = match unsafe { Call::enter(view) } {
            Ok(c) => c,
            Err(status) => return status,
        };
        let info = call.inner().frame_info();
        // SAFETY: as documented.
        unsafe { out.write(info) };
        LFH_OK
    })
}

/// A pointer into the last frame's tables, valid until the next frame; null when the view cannot be read now.
///
/// # Safety
/// `view` is null or valid.
unsafe fn table<T>(view: *const LfhView, of: impl FnOnce(&Inner) -> *const T) -> *const T {
    // SAFETY: as documented.
    match unsafe { Call::enter(view) } {
        Ok(call) => of(call.inner()),
        Err(_) => std::ptr::null(),
    }
}

/// ABI 2: the last frame's matrices (six floats each: `m11, m12, m21, m22, m31, m32`, a point p drawn at p·m), valid
/// until the next frame; an item's `matrix` field is 1 + an index into them, 0 for none.
///
/// # Safety
/// `view` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_matrices(view: *const LfhView) -> *const [f32; 6] {
    guard(std::ptr::null(), || {
        // SAFETY: as documented.
        unsafe { table(view, |v| v.list.matrices.as_ptr()) }
    })
}

/// ABI 2: the last frame's filters (`lfh_filter`), valid until the next frame; a LAYER_BEGIN's or a BACKDROP's
/// `texture` field is 1 + an index into them, 0 for none.
///
/// # Safety
/// `view` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_filters(view: *const LfhView) -> *const LfhFilter {
    guard(std::ptr::null(), || {
        // SAFETY: as documented.
        unsafe { table(view, |v| v.filters.as_ptr()) }
    })
}

/// ABI 2: the steps of the last frame's filters (`lfh_filter_op`), one filter's after another, valid until the next
/// frame.
///
/// # Safety
/// `view` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_filter_ops(view: *const LfhView) -> *const LfhFilterOp {
    guard(std::ptr::null(), || {
        // SAFETY: as documented.
        unsafe { table(view, |v| v.filter_ops.as_ptr()) }
    })
}

/// The last frame's items (`lfh_draw_item`, 64 bytes each), valid until the next frame.
///
/// # Safety
/// `view` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_items(view: *const LfhView) -> *const Item {
    guard(std::ptr::null(), || {
        // SAFETY: as documented.
        unsafe { table(view, |v| v.list.items.as_ptr()) }
    })
}

/// The last frame's resolved clips (`lfh_rect`), valid until the next frame.
///
/// # Safety
/// `view` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_clips(view: *const LfhView) -> *const Rect {
    guard(std::ptr::null(), || {
        // SAFETY: as documented.
        unsafe { table(view, |v| v.list.clips.as_ptr()) }
    })
}

/// A pointer event: kind 1 move, 2 down, 3 up, 4 wheel (`notches` positive: down), 5 pixels; window coordinates in CSS
/// pixels; GLFW's button and, ABI 3, its modifier bits (`mods`: 1 shift, 2 control, 4 alt, 8 super). A site's page has
/// it first: what its scripts cancel does not reach the view.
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
    mods: u32,
) -> u32 {
    guard(LFH_PANIC, || {
        // SAFETY: as documented.
        let Some(table) = (unsafe { host_table(host) }) else { return LFH_INVALID_ARGUMENT };
        let Some(kind) = pointer_kind(kind) else { return LFH_INVALID_ARGUMENT };
        if !(x.is_finite() && y.is_finite() && notches.is_finite()) || button > 7 {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: as documented.
        let call = match unsafe { Call::enter(view) } {
            Ok(c) => c,
            Err(status) => return status,
        };
        call.run(host, LFH_PANIC, |v| {
            let mods = (mods & 0x3F) as i32;
            v.input(table, Input::Pointer(Pointer { kind, x, y, button, notches, shift: mods & crate::keys::MOD_SHIFT != 0 }, mods));
            LFH_OK
        })
    })
}

/// A key as GLFW reports it: key code, action (0 release, 1 press, 2 repeat), modifier bits; ABI 3: the character it
/// types when the host knows it (GLFW gives it right after the key; 0 for none), and `taken` (may be null) set to 1 when
/// the page's scripts took it (its character, given next by `lfh_view_text`, is then not typed).
///
/// # Safety
/// `view` and `host` must be valid; `taken` null or writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_key(
    view: *mut LfhView,
    host: *const LfhHost,
    key: i32,
    action: i32,
    mods: i32,
    typed: u32,
    taken: *mut u32,
) -> u32 {
    guard(LFH_PANIC, || {
        // SAFETY: as documented.
        let Some(table) = (unsafe { host_table(host) }) else { return LFH_INVALID_ARGUMENT };
        if !(0..=2).contains(&action) {
            return LFH_INVALID_ARGUMENT;
        }
        let typed = if typed == 0 { None } else { char::from_u32(typed).filter(|c| !c.is_control()) };
        // SAFETY: as documented.
        let call = match unsafe { Call::enter(view) } {
            Ok(c) => c,
            Err(status) => return status,
        };
        call.run(host, LFH_PANIC, |v| {
            let took = v.input(table, Input::Key(key, action, mods & 0x3F, typed));
            if !taken.is_null() {
                // SAFETY: as documented.
                unsafe { taken.write(took as u32) };
            }
            LFH_OK
        })
    })
}

/// A character typed (after its key).
///
/// # Safety
/// `view` and `host` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_text(view: *mut LfhView, host: *const LfhHost, codepoint: u32) -> u32 {
    guard(LFH_PANIC, || {
        // SAFETY: as documented.
        let Some(table) = (unsafe { host_table(host) }) else { return LFH_INVALID_ARGUMENT };
        if char::from_u32(codepoint).is_none() {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: as documented.
        let call = match unsafe { Call::enter(view) } {
            Ok(c) => c,
            Err(status) => return status,
        };
        call.run(host, LFH_PANIC, |v| {
            v.input(table, Input::Text(codepoint));
            LFH_OK
        })
    })
}

/// ABI 3: the system's theme changed: the page restyled for its prefers-color-scheme queries, its scripts told.
///
/// # Safety
/// `view` and `host` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_set_color_scheme(view: *mut LfhView, host: *const LfhHost, dark: u32) -> u32 {
    guard(LFH_PANIC, || {
        // SAFETY: as documented.
        if unsafe { host_table(host) }.is_none() {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: as documented.
        let call = match unsafe { Call::enter(view) } {
            Ok(c) => c,
            Err(status) => return status,
        };
        call.run(host, LFH_PANIC, |v| {
            match v.live.as_mut() {
                Some(live) => live.color_scheme(&mut v.view, dark != 0),
                None => v.view.set_color_scheme(dark != 0),
            }
            LFH_OK
        })
    })
}

/// The pointer's look: 0 the arrow, else `LF_UI_CURSOR_*` (the engine's `frog_cursor_css` keyword).
///
/// # Safety
/// `view` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_cursor(view: *const LfhView) -> u32 {
    guard(0, || {
        // SAFETY: as documented.
        let Ok(call) = (unsafe { Call::enter(view) }) else { return 0 };
        match call.inner().view.cursor {
            CursorShape::Default => 0,
            CursorShape::Keyword(k) => k as u32 + 1,
        }
    })
}

/// Whether the view must be drawn again although nothing happened (1), and in how many seconds it wants its next
/// frame at the latest (`wake`, negative for never): its animations', its iframes' and, ABI 3, its scripts' timers.
///
/// # Safety
/// `view` must be valid; `wake` writable or null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_animating(view: *const LfhView, wake: *mut f64) -> u32 {
    // (After a panic, or for a view that is none: not animating, no frame wanted.)
    let (animating, seconds) = guard((0, -1.0), || {
        // SAFETY: as documented.
        let Ok(call) = (unsafe { Call::enter(view) }) else { return (0, -1.0) };
        let v = call.inner();
        let scripts = v.live.as_ref().and_then(LiveScripts::next_wake);
        let at = match (v.view.wake_at(), scripts) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        let seconds = at.map(|t| t.saturating_duration_since(std::time::Instant::now()).as_secs_f64()).unwrap_or(-1.0);
        ((v.view.animating() || v.live.as_ref().is_some_and(LiveScripts::io_pending)) as u32, seconds)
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
    guard(0.0, || {
        // SAFETY: as documented.
        let Ok(call) = (unsafe { Call::enter(view) }) else { return 0.0 };
        call.inner().view.scroll_y()
    })
}

/// H4.5: how much a pinch magnifies the view (`LFH_EVENT_PINCH`): `out[0]` the scale (1 when it does not), `out[1]`,
/// `out[2]` the corner of the part shown in the window's units before magnification. The host draws the frame's list
/// `out[0]` larger from its window's corner (the list already moved for it); glyphs come at the magnified scale.
///
/// # Safety
/// `view` must be valid and `out` three writable floats.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_pinch(view: *const LfhView, out: *mut f32) -> u32 {
    guard(LFH_PANIC, || {
        if out.is_null() {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: as documented.
        let call = match unsafe { Call::enter(view) } {
            Ok(c) => c,
            Err(status) => return status,
        };
        let (scale, x, y) = call.inner().view.pinch_scale();
        // SAFETY: three writable floats, as documented.
        unsafe {
            out.write(scale);
            out.add(1).write(x);
            out.add(2).write(y);
        }
        LFH_OK
    })
}

/// # Safety
/// `view` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_set_scroll_y(view: *mut LfhView, y: f32) {
    guard((), || {
        if !y.is_finite() {
            return;
        }
        // SAFETY: as documented.
        if let Ok(call) = unsafe { Call::enter(view) } {
            call.run(std::ptr::null(), (), |v| v.view.set_scroll_y(y));
        }
    })
}

/// ABI 3: the page of its site the page asked to go to (`location`), its path in the site's folder with its query or
/// fragment, for the host to open in its place (`lfh_view_open_site` with the same folder): `length` 0 when none. An
/// address outside the site never comes here.
///
/// # Safety
/// `view` must be valid; `buffer` has `capacity` bytes (or is null with 0); `length` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_take_navigation(view: *mut LfhView, buffer: *mut c_char, capacity: u32, length: *mut u32) -> u32 {
    guard(LFH_PANIC, || {
        if length.is_null() {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: as documented.
        let call = match unsafe { Call::enter(view) } {
            Ok(c) => c,
            Err(status) => return status,
        };
        let v = call.inner();
        let Some(page) = v.navigation.as_deref() else {
            // SAFETY: as documented.
            unsafe { length.write(0) };
            return LFH_OK;
        };
        // SAFETY: as documented.
        if unsafe { give(page, buffer, capacity, length) } {
            v.navigation = None;
            LFH_OK
        } else {
            LFH_BUFFER_TOO_SMALL
        }
    })
}

/// ABI 3: the next address the page asked to open outside the app (a web or mail address, on the user's gesture or with
/// `open-external`; only http, https and mailto ever), for the host to hand the system: `length` 0 when none.
///
/// # Safety
/// As `lfh_view_take_navigation`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_take_opened(view: *mut LfhView, buffer: *mut c_char, capacity: u32, length: *mut u32) -> u32 {
    guard(LFH_PANIC, || {
        if length.is_null() {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: as documented.
        let call = match unsafe { Call::enter(view) } {
            Ok(c) => c,
            Err(status) => return status,
        };
        let v = call.inner();
        let Some(url) = v.opened.front() else {
            // SAFETY: as documented.
            unsafe { length.write(0) };
            return LFH_OK;
        };
        // SAFETY: as documented.
        if unsafe { give(url, buffer, capacity, length) } {
            v.opened.pop_front();
            LFH_OK
        } else {
            LFH_BUFFER_TOO_SMALL
        }
    })
}

/// ABI 3: the window's title: the page's (`document.title`, as a title bar may show it), else an app's name; `length` 0
/// when it has none.
///
/// # Safety
/// As `lfh_view_take_navigation`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_title(view: *const LfhView, buffer: *mut c_char, capacity: u32, length: *mut u32) -> u32 {
    guard(LFH_PANIC, || {
        if length.is_null() {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: as documented.
        let call = match unsafe { Call::enter(view) } {
            Ok(c) => c,
            Err(status) => return status,
        };
        let v = &call.inner().view;
        let title = v
            .document_title
            .clone()
            .filter(|t| !t.trim().is_empty())
            .or_else(|| v.app_window.as_ref().and_then(|a| a.manifest.name.as_deref().map(crate::app_window::window_title)))
            .unwrap_or_default();
        // SAFETY: as documented.
        if unsafe { give(&title, buffer, capacity, length) } || title.is_empty() { LFH_OK } else { LFH_BUFFER_TOO_SMALL }
    })
}

/// ABI 3: an app's window (`lfh_app_info`): flags 0 for a page not shown as an app.
///
/// # Safety
/// `view` must be valid and `out` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_app(view: *const LfhView, out: *mut LfhAppInfo) -> u32 {
    guard(LFH_PANIC, || {
        if out.is_null() {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: as documented.
        let call = match unsafe { Call::enter(view) } {
            Ok(c) => c,
            Err(status) => return status,
        };
        let v = &call.inner().view;
        let mut info = LfhAppInfo::default();
        if let Some(app) = &v.app_window {
            info.flags = LFH_APP_WINDOW;
            info.frame_rgba = app.frame_rgba();
            if let Some(c) = app.controls {
                info.flags |= LFH_APP_OVERLAY | if c.drawn { LFH_APP_BUTTONS_DRAWN } else { 0 };
                info.titlebar = app.titlebar_rect(v.bounds.w).unwrap_or_default();
                (info.button_width, info.button_height, info.controls_left, info.controls_right) = (c.button_width, c.height, c.left, c.right);
            }
        }
        // SAFETY: as documented.
        unsafe { out.write(info) };
        LFH_OK
    })
}

/// ABI 3: an app's title bar regions (`lfh_title_region`), the page's then the buttons', at the last frame's width:
/// `count` written; `LFH_BUFFER_TOO_SMALL` when more than `capacity` (none written then). None without the overlay.
///
/// # Safety
/// `view` must be valid; `regions` has `capacity` entries (or is null with 0); `count` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_title_regions(view: *const LfhView, regions: *mut LfhTitleRegion, capacity: u32, count: *mut u32) -> u32 {
    guard(LFH_PANIC, || {
        if count.is_null() {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: as documented.
        let call = match unsafe { Call::enter(view) } {
            Ok(c) => c,
            Err(status) => return status,
        };
        call.run(std::ptr::null(), LFH_PANIC, |v| {
            let list = v.view.app_window.as_ref().map(|a| a.title_regions(&v.view)).unwrap_or_default();
            // SAFETY: as documented.
            unsafe { count.write(list.len() as u32) };
            if list.is_empty() {
                return LFH_OK;
            }
            if regions.is_null() || (capacity as usize) < list.len() {
                return LFH_BUFFER_TOO_SMALL;
            }
            for (i, r) in list.iter().enumerate() {
                // SAFETY: `capacity` entries, checked.
                unsafe { regions.add(i).write(LfhTitleRegion { rect: r.rect, kind: r.kind as u32 }) };
            }
            LFH_OK
        })
    })
}

/// ABI 3: the window as the host sees it (`lfh_window_state`): an app's buttons' states, maximised, focused, and the
/// screen it is on; its scripts told when that changes what they hear (the screen).
///
/// # Safety
/// `view` and `host` must be valid; `state` a table at least as large as its `size` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_view_set_window(view: *mut LfhView, host: *const LfhHost, state: *const LfhWindowState) -> u32 {
    guard(LFH_PANIC, || {
        // SAFETY: as documented.
        if unsafe { host_table(host) }.is_none() || state.is_null() {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: as documented; the size first.
        let size = unsafe { std::ptr::addr_of!((*state).size).read_unaligned() };
        if (size as usize) < size_of::<LfhWindowState>() {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: as documented.
        let s = unsafe { *state };
        let screen_given = s.flags & LFH_WINDOW_SCREEN != 0;
        if screen_given && !s.screen.iter().all(|v| v.is_finite() && (0.0..=1.0e6).contains(&v.abs())) {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: as documented.
        let call = match unsafe { Call::enter(view) } {
            Ok(c) => c,
            Err(status) => return status,
        };
        call.run(host, LFH_PANIC, |v| {
            let button = |b: u32| if (2..=4).contains(&b) { b as u8 } else { 0 };
            if let Some(app) = v.view.app_window.as_mut() {
                (app.hovered, app.pressed) = (button(s.hovered), button(s.pressed));
                app.maximized = s.flags & LFH_WINDOW_MAXIMIZED != 0;
                app.active = s.flags & LFH_WINDOW_ACTIVE != 0;
            }
            let screen = screen_given.then_some(s.screen);
            if screen.is_some() && screen != v.view.screen {
                v.view.screen = screen;
                if let Some(live) = v.live.as_mut() {
                    live.window_changed(&mut v.view);
                }
            }
            LFH_OK
        })
    })
}

const _: () = {
    assert!(size_of::<Item>() == 64);
    assert!(size_of::<Rect>() == 16);
    assert!(size_of::<LfhGlyph>() == 36);
    assert!(size_of::<LfhFrameInfo>() == 16);
    assert!(size_of::<LfhMemoryStats>() == 72);
    assert!(size_of::<LfhFilter>() == 8);
    assert!(size_of::<LfhFilterOp>() == 68);
    assert!(size_of::<[f32; 6]>() == 24);
    assert!(size_of::<LfhImage>() == 12);
    assert!(size_of::<LfhPointer>() == 24);
    assert!(size_of::<LfhHost>() == 136);
    assert!(size_of::<LfhGlyphVariant>() == 40 && std::mem::offset_of!(LfhHost, glyph_variant) == 72);
    assert!(size_of::<LfhEngine>() == 64);
    assert!(size_of::<LfhSiteOptions>() == 88);
    assert!(size_of::<LfhViewInfo>() == 24);
    assert!(size_of::<LfhAppInfo>() == 40);
    assert!(size_of::<LfhTitleRegion>() == 20);
    assert!(size_of::<LfhWindowState>() == 40);
    assert!(size_of::<LfhFrame>() == 104);
    assert!(size_of::<LfhEvent>() == 32);
};

#[cfg(test)]
mod tests {
    use super::*;

    /// A panic caught in a call poisons the view: it takes nothing more but destroy, which frees it.
    #[test]
    fn a_panic_poisons_the_view_and_only_destroy_is_taken() {
        if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("lfh-poison-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), "<p>p</p>").unwrap();
        let opened = crate::open_site(&dir.to_string_lossy(), "index.html", 300.0, 200.0, None).unwrap();
        let view = boxed(Inner::new(opened.view, ImageStore::new(opened.images), (300.0, 200.0)));
        // SAFETY: a view of this test's, called on its thread.
        unsafe {
            let call = Call::enter(view).unwrap();
            assert_eq!(call.run(std::ptr::null(), LFH_PANIC, |_| -> u32 { panic!("a bug in a page's call") }), LFH_PANIC);
            drop(call);
            let mut info = LfhViewInfo::default();
            assert_eq!(lfh_view_info(view, &mut info), LFH_POISONED);
            let host = LfhHost::new();
            let (mut items, mut clips) = (0, 0);
            assert_eq!(lfh_view_frame(view, &host, 0.0, 0.0, 300.0, 200.0, 1.0, &mut items, &mut clips), LFH_POISONED);
            assert!(lfh_view_items(view).is_null());
            assert_eq!(lfh_view_destroy(view), LFH_OK);
            assert!(!is_open(view));
            assert_eq!(lfh_view_destroy(view), LFH_INVALID_ARGUMENT, "a freed handle is refused, never read");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
