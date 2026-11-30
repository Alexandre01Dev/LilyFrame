//! Part 4 of the C ABI (`include/lilyframe_host.h`): the inspector of a document the host builds and draws itself, a
//! lilyframe-ui retained document (docs/inspector.md, milestone 2). The endpoint, its agents and its overlay are
//! [`EmbeddedInspector`]'s; this is that, behind the checks every call on a view makes.
//!
//! The host starts it once (`lfh_inspect_start`: a port, 0 for any; `agent.json` written where the MCP bridge looks),
//! calls `lfh_inspect_frame` once a frame with its document and where it drew it, and draws the overlay's items the
//! frame hands back over the document. Agents are answered from that call whether the inspector's window is open or
//! not; the window is another FrogLight (`froglight --inspector-window`) the UI's dock button, an agent or the host
//! (`lfh_inspect_open_window`) starts.
//!
//! Documents are read through the core that made them: this library's own (the `lf_ui_*` exports it carries), or,
//! when the host loaded a `lilyframe_ui` library of its own beside this one, that library's functions, handed over in
//! an `lfh_document_reader` table at start. The document is only read, during the call it is passed to.
//!
//! An inspector is called from the thread that started it (`LFH_WRONG_THREAD`), never from inside another call on it
//! (`LFH_BUSY`: a host callback asked for a glyph; a stop then frees it when that call ends), and after a panic caught
//! in it only `lfh_inspect_stop` is taken (`LFH_POISONED`).

use super::*;
use crate::core;
use crate::inspect::document::{CoreReader, DocumentRef};
use crate::inspect::embed::{EmbedOptions, EmbeddedInspector, FrameIn, InfoFolder};
use std::collections::HashMap;
use std::path::PathBuf;

/// `lfh_inspect_options.flags`: the overlay neither glides nor fades (the user asked for less motion).
pub const LFH_INSPECT_STILL: u32 = 1;
/// No `agent.json` is written (agents are given the address some other way: `inspector-mcp.py --url`).
pub const LFH_INSPECT_NO_INFO: u32 = 2;
/// The inspector's window opens at start (as the UI's dock button opens it).
pub const LFH_INSPECT_OPEN_WINDOW: u32 = 4;
const LFH_INSPECT_OPTION_FLAGS: u32 = LFH_INSPECT_STILL | LFH_INSPECT_NO_INFO | LFH_INSPECT_OPEN_WINDOW;

/// `lfh_inspect_overlay.flags`, written by the frame: the inspector's window is connected.
pub const LFH_INSPECT_WINDOW: u32 = 1;
/// Its process was started and has not connected yet.
pub const LFH_INSPECT_WINDOW_STARTING: u32 = 2;
/// The window was asked for (the UI's dock button, an agent's `open`) and could not be started.
pub const LFH_INSPECT_OPEN_FAILED: u32 = 4;
/// Pick mode is on: the host gives the pointer to `lfh_inspect_pointer` first.
pub const LFH_INSPECT_PICKING: u32 = 8;
/// The overlay is still moving: draw another frame soon.
pub const LFH_INSPECT_MOVING: u32 = 16;

/// A core function's address, as the host resolved it (`lfh_core_function`).
pub type LfhCoreFunction = Option<unsafe extern "C" fn()>;

/// The core's functions documents are read with (`lfh_document_reader`, 56 bytes): the exports of these names of the
/// `lilyframe_ui` library that made them.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct LfhDocumentReader {
    /// `sizeof(lfh_document_reader)`.
    pub size: u32,
    pub reserved0: u32,
    pub abi_version: LfhCoreFunction,
    pub read_tree: LfhCoreFunction,
    pub read_boxes: LfhCoreFunction,
    pub read_styles: LfhCoreFunction,
    pub hit_test: LfhCoreFunction,
    pub read_paint: LfhCoreFunction,
}

/// How an inspector starts (`lfh_inspect_options`, 104 bytes). Strings NUL-terminated UTF-8, NULL for the default.
#[repr(C)]
pub struct LfhInspectOptions {
    /// `sizeof(lfh_inspect_options)`.
    pub size: u32,
    /// `LFH_INSPECT_STILL`, `LFH_INSPECT_NO_INFO`, `LFH_INSPECT_OPEN_WINDOW`.
    pub flags: u32,
    /// The endpoint's port on 127.0.0.1, 0 for any free one.
    pub port: u32,
    pub reserved0: u32,
    /// What the UI's header shows: the application ("Embedded document"), its window's title, the document's address.
    pub host: *const c_char,
    pub title: *const c_char,
    pub url: *const c_char,
    /// Where `agent.json` and the UI's settings are kept; NULL: the inspector's folder in the user's cache, where
    /// FrogLight keeps its own and the bridge looks first.
    pub info_folder: *const c_char,
    /// The FrogLight that shows the window; NULL: `LILY_FROGLIGHT`, else `froglight` on the PATH.
    pub froglight: *const c_char,
    /// The window's size in logical pixels; 0: 460 by 720.
    pub window_width: u32,
    pub window_height: u32,
    /// The core documents are read with; NULL: this library's own.
    pub reader: *const LfhDocumentReader,
    /// NULL.
    pub reserved: [*mut c_void; 4],
}

/// A frame of the inspector (`lfh_inspect_overlay`, 88 bytes): the host sets `size` and where it drew the document, the
/// frame writes the rest. The tables are valid until the inspector's next frame or its stop.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct LfhInspectOverlay {
    /// `sizeof(lfh_inspect_overlay)`, set by the host.
    pub size: u32,
    /// `LFH_INSPECT_WINDOW` and the others, written.
    pub flags: u32,
    /// Where the document was drawn, the host's coordinates (origin at the top left): the overlay is clipped to it.
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// The host's units per document unit (1: drawn as laid out; not a positive number: 1).
    pub zoom: f32,
    /// The device's pixels per host unit (where the overlay's hairlines are snapped).
    pub scale: f32,
    /// The host's last frame time in milliseconds, shown in the UI's performance pane (0: unknown).
    pub frame_ms: f64,
    /// The overlay, written: draw items as a view's (`lfh_draw_item`), with their clips and matrices.
    pub items: *const Item,
    pub clips: *const Rect,
    pub matrices: *const [f32; 6],
    pub item_count: u32,
    pub clip_count: u32,
    pub matrix_count: u32,
    /// Requests (or batches) answered by this frame.
    pub answered: u32,
    /// Agents connected (the window not counted).
    pub agents: u32,
    pub reserved0: u32,
}

impl Default for LfhInspectOverlay {
    fn default() -> Self {
        LfhInspectOverlay {
            size: size_of::<LfhInspectOverlay>() as u32,
            flags: 0,
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
            zoom: 1.0,
            scale: 1.0,
            frame_ms: 0.0,
            items: std::ptr::null(),
            clips: std::ptr::null(),
            matrices: std::ptr::null(),
            item_count: 0,
            clip_count: 0,
            matrix_count: 0,
            answered: 0,
            agents: 0,
            reserved0: 0,
        }
    }
}

const _: () = {
    // The header's offsets, written for 64-bit pointers (`P` = 8), hold for 32-bit ones as these say.
    const P: usize = size_of::<usize>();
    assert!(size_of::<LfhDocumentReader>() == 8 + 6 * P);
    assert!(size_of::<LfhInspectOptions>() == 24 + 10 * P);
    assert!(std::mem::offset_of!(LfhInspectOptions, host) == 16);
    assert!(std::mem::offset_of!(LfhInspectOptions, window_width) == 16 + 5 * P);
    assert!(std::mem::offset_of!(LfhInspectOptions, reader) == 24 + 5 * P);
    assert!(std::mem::offset_of!(LfhInspectOverlay, frame_ms) == 32);
    assert!(std::mem::offset_of!(LfhInspectOverlay, items) == 40);
    assert!(std::mem::offset_of!(LfhInspectOverlay, item_count) == 40 + 3 * P);
    assert!(std::mem::offset_of!(LfhInspectOverlay, agents) == 56 + 3 * P);
    assert!(P != 8 || size_of::<LfhInspectOverlay>() == 88);
};

/// What an inspector holds.
struct InspectInner {
    embedded: EmbeddedInspector,
    reader: CoreReader,
    /// What a host table needs to be a [`Host`] (`Bridge`): images (none), the host's glyphs, its textures.
    images: ImageStore,
    glyphs: GlyphCache,
    textures: HashMap<String, u32>,
    scale: f32,
}

impl InspectInner {
    fn document(&self, document: *mut core::Document) -> Option<DocumentRef> {
        // SAFETY: the host's promise at `lfh_inspect_frame` / `lfh_inspect_pointer`: null or a live document of the core
        // the reader is, used by nothing else during the call; the reader was checked at start.
        unsafe { DocumentRef::with_reader(document, self.reader) }
    }
}

/// An inspector and its overlay, behind the checks every call makes.
pub struct LfhInspector {
    thread: std::thread::ThreadId,
    state: Cell<u8>,
    doomed: Cell<bool>,
    inner: UnsafeCell<InspectInner>,
}

/// The inspectors this library started and has not freed, by address.
static INSPECTORS: Mutex<Option<HashSet<usize>>> = Mutex::new(None);

fn inspector_registered(inspector: *const LfhInspector) -> bool {
    INSPECTORS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|s| s.contains(&(inspector as usize)))
}

/// Whether `inspector` is one this library started and has not freed (a test's check that a stop was done).
pub fn is_inspecting(inspector: *const LfhInspector) -> bool {
    !inspector.is_null() && inspector_registered(inspector)
}

fn free_inspector(inspector: *mut LfhInspector) {
    if let Some(set) = INSPECTORS.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        set.remove(&(inspector as usize));
    }
    // SAFETY: the caller owns the box; a panic in the teardown (the endpoint closing) stays here.
    let _ = catch_unwind(AssertUnwindSafe(|| drop(unsafe { Box::from_raw(inspector) })));
}

/// A call on an inspector, entered (as [`Call`] for a view).
struct InspectCall {
    inspector: *const LfhInspector,
}

impl InspectCall {
    /// # Safety
    /// `inspector` is null or comes from `lfh_inspect_start` and was not freed.
    unsafe fn enter(inspector: *const LfhInspector) -> Result<InspectCall, u32> {
        if inspector.is_null() || !inspector_registered(inspector) {
            return Err(LFH_INVALID_ARGUMENT);
        }
        // SAFETY: a registered inspector is alive (it leaves the registry before it is freed, on its own thread, never
        // during a call on it); only shared references to the handle are made, its contents are behind `inner`.
        let v = unsafe { &*inspector };
        if v.thread != std::thread::current().id() {
            return Err(LFH_WRONG_THREAD);
        }
        match v.state.get() {
            IDLE => {}
            IN_CALL => return Err(LFH_BUSY),
            _ => return Err(LFH_POISONED),
        }
        v.state.set(IN_CALL);
        Ok(InspectCall { inspector })
    }

    fn handle(&self) -> &LfhInspector {
        // SAFETY: the inspector lives until this call ends (a stop meanwhile only marks it).
        unsafe { &*self.inspector }
    }

    /// Runs `f` on the inspector's contents; a panic caught poisons it.
    fn run<T>(&self, fallback: T, f: impl FnOnce(&mut InspectInner) -> T) -> T {
        let result = catch_unwind(AssertUnwindSafe(|| {
            fault::point();
            // SAFETY: the state is IN_CALL, set by this call alone: no other reference to the contents exists.
            f(unsafe { &mut *self.handle().inner.get() })
        }));
        match result {
            Ok(value) => value,
            Err(_) => {
                eprintln!("lfh: a panic was caught: the inspector takes no more calls but lfh_inspect_stop");
                self.handle().state.set(POISONED);
                fallback
            }
        }
    }
}

impl Drop for InspectCall {
    fn drop(&mut self) {
        let v = self.handle();
        if v.state.get() == IN_CALL {
            v.state.set(if std::thread::panicking() { POISONED } else { IDLE });
        }
        if v.doomed.get() {
            free_inspector(self.inspector as *mut LfhInspector);
        }
    }
}

/// An optional string argument: Ok(None) for null, Err for one that is not UTF-8.
///
/// # Safety
/// `p` is null or a NUL-terminated string.
unsafe fn optional_text(p: *const c_char) -> Result<Option<String>, ()> {
    if p.is_null() {
        return Ok(None);
    }
    // SAFETY: as documented.
    unsafe { text(p) }.map(|s| Some(s.to_string())).ok_or(())
}

/// The reader a table names, or None for a table that is short or misses a function.
///
/// # Safety
/// `table` points to a table at least as large as its `size` says, whose functions are the exports of their names of
/// one `lilyframe_ui` library.
unsafe fn reader_of(table: *const LfhDocumentReader) -> Option<CoreReader> {
    // SAFETY: as documented; the size is read before the rest.
    let size = unsafe { std::ptr::addr_of!((*table).size).read_unaligned() };
    if (size as usize) < size_of::<LfhDocumentReader>() {
        return None;
    }
    // SAFETY: as large as this library's.
    let t = unsafe { &*table };
    // SAFETY: each function is the core's export of its name (as documented), whose signature the header gives; a
    // function pointer of one signature is transmuted to that signature.
    unsafe {
        Some(CoreReader {
            abi_version: std::mem::transmute::<unsafe extern "C" fn(), unsafe extern "C" fn() -> u32>(t.abi_version?),
            read_tree: std::mem::transmute::<unsafe extern "C" fn(), _>(t.read_tree?),
            read_boxes: std::mem::transmute::<unsafe extern "C" fn(), _>(t.read_boxes?),
            read_styles: std::mem::transmute::<unsafe extern "C" fn(), _>(t.read_styles?),
            hit_test: std::mem::transmute::<unsafe extern "C" fn(), _>(t.hit_test?),
            read_paint: std::mem::transmute::<unsafe extern "C" fn(), _>(t.read_paint?),
        })
    }
}

/// Starts an inspector: binds its endpoint, writes `agent.json` (unless `LFH_INSPECT_NO_INFO`), opens its window when
/// asked. `LFH_ABI_MISMATCH` for another host ABI or a reader whose core has another document ABI than this library
/// reads; `LFH_OPEN_FAILED` when the port is taken (or the window asked for could not be started: nothing started).
///
/// # Safety
/// `options` is a table at least as large as its `size` says (its strings NUL-terminated or NULL, its reader a table
/// of one `lilyframe_ui` library's exports or NULL); `out` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_inspect_start(abi: u32, options: *const LfhInspectOptions, out: *mut *mut LfhInspector) -> u32 {
    guard(LFH_PANIC, || {
        if out.is_null() {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: as documented.
        unsafe { out.write(std::ptr::null_mut()) };
        fault::point();
        if abi != HOST_ABI_VERSION {
            return LFH_ABI_MISMATCH;
        }
        if options.is_null() {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: as documented; the size is read before the rest.
        let size = unsafe { std::ptr::addr_of!((*options).size).read_unaligned() };
        if (size as usize) < size_of::<LfhInspectOptions>() {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: as large as this library's.
        let o = unsafe { &*options };
        if o.flags & !LFH_INSPECT_OPTION_FLAGS != 0 || o.port > u16::MAX as u32 || o.reserved.iter().any(|p| !p.is_null()) {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: as documented.
        let strings = unsafe {
            (optional_text(o.host), optional_text(o.title), optional_text(o.url), optional_text(o.info_folder), optional_text(o.froglight))
        };
        let (Ok(host), Ok(title), Ok(url), Ok(info_folder), Ok(froglight)) = strings else {
            return LFH_INVALID_ARGUMENT;
        };
        let reader = if o.reader.is_null() {
            CoreReader::LINKED
        } else {
            // SAFETY: as documented.
            match unsafe { reader_of(o.reader) } {
                Some(r) => r,
                None => return LFH_INVALID_ARGUMENT,
            }
        };
        if !reader.compatible() {
            return LFH_ABI_MISMATCH;
        }
        let defaults = EmbedOptions::default();
        let options = EmbedOptions {
            port: o.port as u16,
            motion: o.flags & LFH_INSPECT_STILL == 0,
            host: host.filter(|h| !h.is_empty()).unwrap_or(defaults.host),
            title: title.unwrap_or_default(),
            url: url.unwrap_or_default(),
            info: if o.flags & LFH_INSPECT_NO_INFO != 0 {
                InfoFolder::Nowhere
            } else {
                info_folder.filter(|f| !f.is_empty()).map(|f| InfoFolder::At(PathBuf::from(f))).unwrap_or_default()
            },
            froglight: froglight.filter(|f| !f.is_empty()).map(PathBuf::from),
            window_size: (
                if o.window_width == 0 { defaults.window_size.0 } else { o.window_width },
                if o.window_height == 0 { defaults.window_size.1 } else { o.window_height },
            ),
        };
        let mut embedded = match EmbeddedInspector::start(options) {
            Ok(e) => e,
            Err(e) => {
                eprintln!("lfh: the inspector could not start: {e}");
                return LFH_OPEN_FAILED;
            }
        };
        if o.flags & LFH_INSPECT_OPEN_WINDOW != 0
            && let Err(e) = embedded.open_window()
        {
            eprintln!("lfh: the inspector's window could not open: {e}");
            return LFH_OPEN_FAILED;
        }
        let inspector = Box::into_raw(Box::new(LfhInspector {
            thread: std::thread::current().id(),
            state: Cell::new(IDLE),
            doomed: Cell::new(false),
            inner: UnsafeCell::new(InspectInner {
                embedded,
                reader,
                images: ImageStore::new(HashMap::new()),
                glyphs: GlyphCache::default(),
                textures: HashMap::new(),
                scale: 1.0,
            }),
        }));
        INSPECTORS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashSet::new).insert(inspector as usize);
        // SAFETY: as documented.
        unsafe { out.write(inspector) };
        LFH_OK
    })
}

/// A string of the inspector's, copied out as `give` copies (`LFH_BUFFER_TOO_SMALL`: the length needed written).
///
/// # Safety
/// As for `lfh_inspect_url`.
unsafe fn give_string(
    inspector: *mut LfhInspector,
    buffer: *mut c_char,
    capacity: u32,
    length: *mut u32,
    f: impl FnOnce(&InspectInner) -> String,
) -> u32 {
    if length.is_null() || (buffer.is_null() && capacity != 0) {
        return LFH_INVALID_ARGUMENT;
    }
    // SAFETY: as documented.
    let call = match unsafe { InspectCall::enter(inspector) } {
        Ok(c) => c,
        Err(status) => return status,
    };
    call.run(LFH_PANIC, |inner| {
        let value = f(inner);
        // SAFETY: as documented.
        if unsafe { give(&value, buffer, capacity, length) } { LFH_OK } else { LFH_BUFFER_TOO_SMALL }
    })
}

/// The endpoint's address with its token (`ws://127.0.0.1:<port>/inspector?token=…`): what an agent connects to
/// (`inspector-mcp.py --url`).
///
/// # Safety
/// `inspector` comes from `lfh_inspect_start`; `buffer` has `capacity` bytes (or is NULL with 0); `length` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_inspect_url(inspector: *mut LfhInspector, buffer: *mut c_char, capacity: u32, length: *mut u32) -> u32 {
    // SAFETY: as documented.
    guard(LFH_PANIC, || unsafe { give_string(inspector, buffer, capacity, length, |i| i.embedded.url()) })
}

/// The address the inspector's window connects to: `LILY_INSPECTOR_REMOTE` of a `froglight --inspector-window` started
/// by hand.
///
/// # Safety
/// As for `lfh_inspect_url`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_inspect_window_url(
    inspector: *mut LfhInspector,
    buffer: *mut c_char,
    capacity: u32,
    length: *mut u32,
) -> u32 {
    // SAFETY: as documented.
    guard(LFH_PANIC, || unsafe { give_string(inspector, buffer, capacity, length, |i| i.embedded.window_url()) })
}

/// The `agent.json` written, its path (empty when none was: `LFH_INSPECT_NO_INFO`, or a folder that could not be made
/// or was not the user's own).
///
/// # Safety
/// As for `lfh_inspect_url`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_inspect_info_file(
    inspector: *mut LfhInspector,
    buffer: *mut c_char,
    capacity: u32,
    length: *mut u32,
) -> u32 {
    guard(LFH_PANIC, || {
        // SAFETY: as documented.
        unsafe {
            give_string(inspector, buffer, capacity, length, |i| {
                i.embedded.info_file().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
            })
        }
    })
}

/// One frame: what came over the endpoint answered against `document` as the host drew it (NULL: no document is
/// shown, every request is refused), the events sent, the window opened or closed as asked, and the overlay written
/// into `overlay` to draw over the document. `host` gives the glyphs of the overlay's tag (NULL: no tag).
///
/// # Safety
/// `inspector` comes from `lfh_inspect_start`; `host` is NULL or a valid table; `document` is NULL or a live
/// `lf_ui_document` of the core the inspector reads (see `lfh_inspect_options.reader`), in no other call during this
/// one; `overlay` is a table at least as large as its `size` says.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_inspect_frame(
    inspector: *mut LfhInspector,
    host: *const LfhHost,
    document: *mut core::Document,
    overlay: *mut LfhInspectOverlay,
) -> u32 {
    guard(LFH_PANIC, || {
        if overlay.is_null() {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: as documented; the size is read before the rest.
        let size = unsafe { std::ptr::addr_of!((*overlay).size).read_unaligned() };
        if (size as usize) < size_of::<LfhInspectOverlay>() {
            return LFH_INVALID_ARGUMENT;
        }
        let empty = LfhHost::new();
        let table = if host.is_null() {
            &empty
        } else {
            // SAFETY: as documented.
            match unsafe { host_table(host) } {
                Some(h) => h,
                None => return LFH_INVALID_ARGUMENT,
            }
        };
        // SAFETY: as documented.
        let call = match unsafe { InspectCall::enter(inspector) } {
            Ok(c) => c,
            Err(status) => return status,
        };
        // SAFETY: as documented (writable, as large as this library's).
        let f = unsafe { &mut *overlay };
        let input = FrameIn {
            bounds: Rect { x: f.x, y: f.y, w: f.width, h: f.height },
            zoom: f.zoom,
            scale: f.scale,
            frame_ms: f.frame_ms,
        };
        call.run(LFH_PANIC, |inner| {
            if f.scale.is_finite() && f.scale > 0.0 {
                inner.scale = f.scale;
            }
            let document = inner.document(document);
            let mut bridge = Bridge {
                host: table,
                images: &mut inner.images,
                glyphs: &mut inner.glyphs,
                scale: inner.scale,
                textures: &mut inner.textures,
            };
            let out = inner.embedded.frame(document, input, &mut bridge);
            let list = inner.embedded.overlay();
            f.flags = if out.window { LFH_INSPECT_WINDOW } else { 0 }
                | if out.window_starting { LFH_INSPECT_WINDOW_STARTING } else { 0 }
                | if out.open_failed { LFH_INSPECT_OPEN_FAILED } else { 0 }
                | if out.picking { LFH_INSPECT_PICKING } else { 0 }
                | if out.moving { LFH_INSPECT_MOVING } else { 0 };
            f.items = list.items.as_ptr();
            f.clips = list.clips.as_ptr();
            f.matrices = list.matrices.as_ptr();
            f.item_count = list.items.len() as u32;
            f.clip_count = list.clips.len() as u32;
            f.matrix_count = list.matrices.len() as u32;
            f.answered = out.answered.min(u32::MAX as usize) as u32;
            f.agents = out.agents.min(u32::MAX as usize) as u32;
            LFH_OK
        })
    })
}

/// The pointer moved (`press` 1: pressed) to `(x, y)` of the host: in pick mode, what the document shows there is
/// highlighted, and a press selects it and ends pick mode. `*taken` 1 when the event is the inspector's (the host then
/// does nothing else with it). Read against where the last frame drew the document.
///
/// # Safety
/// As for `lfh_inspect_frame`; `taken` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_inspect_pointer(
    inspector: *mut LfhInspector,
    document: *mut core::Document,
    x: f32,
    y: f32,
    press: u32,
    taken: *mut u32,
) -> u32 {
    guard(LFH_PANIC, || {
        if taken.is_null() {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: as documented.
        unsafe { taken.write(0) };
        // SAFETY: as documented.
        let call = match unsafe { InspectCall::enter(inspector) } {
            Ok(c) => c,
            Err(status) => return status,
        };
        call.run(LFH_PANIC, |inner| {
            if let Some(document) = inner.document(document)
                && inner.embedded.pointer(document, x, y, press != 0)
            {
                // SAFETY: as documented.
                unsafe { taken.write(1) };
            }
            LFH_OK
        })
    })
}

/// Turns pick mode on (1) or off (0), an application's key: the UI and agents are told.
///
/// # Safety
/// `inspector` comes from `lfh_inspect_start`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_inspect_set_pick(inspector: *mut LfhInspector, on: u32) -> u32 {
    guard(LFH_PANIC, || {
        // SAFETY: as documented.
        let call = match unsafe { InspectCall::enter(inspector) } {
            Ok(c) => c,
            Err(status) => return status,
        };
        call.run(LFH_PANIC, |inner| {
            inner.embedded.set_pick(on != 0);
            LFH_OK
        })
    })
}

/// Opens the inspector's window, unless it is open (`LFH_OPEN_FAILED`: its FrogLight could not be started).
///
/// # Safety
/// `inspector` comes from `lfh_inspect_start`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_inspect_open_window(inspector: *mut LfhInspector) -> u32 {
    guard(LFH_PANIC, || {
        // SAFETY: as documented.
        let call = match unsafe { InspectCall::enter(inspector) } {
            Ok(c) => c,
            Err(status) => return status,
        };
        call.run(LFH_PANIC, |inner| match inner.embedded.open_window() {
            Ok(()) => LFH_OK,
            Err(e) => {
                eprintln!("lfh: the inspector's window could not open: {e}");
                LFH_OPEN_FAILED
            }
        })
    })
}

/// Closes the inspector's window and what it showed over the document (pick mode, the highlight). Agents stay
/// connected and answered.
///
/// # Safety
/// `inspector` comes from `lfh_inspect_start`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_inspect_close_window(inspector: *mut LfhInspector) -> u32 {
    guard(LFH_PANIC, || {
        // SAFETY: as documented.
        let call = match unsafe { InspectCall::enter(inspector) } {
            Ok(c) => c,
            Err(status) => return status,
        };
        call.run(LFH_PANIC, |inner| {
            inner.embedded.close();
            LFH_OK
        })
    })
}

/// Stops the inspector: its endpoint closed, its agents and window let go, `agent.json` left (the next start writes
/// it again). Taken after a panic too. From inside a call on it (`LFH_BUSY`), it is freed when that call ends.
///
/// # Safety
/// `inspector` comes from `lfh_inspect_start` and was not stopped.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfh_inspect_stop(inspector: *mut LfhInspector) -> u32 {
    guard(LFH_PANIC, || {
        fault::point();
        if inspector.is_null() || !inspector_registered(inspector) {
            return LFH_INVALID_ARGUMENT;
        }
        // SAFETY: as documented.
        let v = unsafe { &*inspector };
        if v.thread != std::thread::current().id() {
            return LFH_WRONG_THREAD;
        }
        if v.state.get() == IN_CALL {
            v.doomed.set(true);
            return LFH_BUSY;
        }
        free_inspector(inspector);
        LFH_OK
    })
}

#[cfg(test)]
#[path = "ffi_inspect_tests.rs"]
mod tests;
