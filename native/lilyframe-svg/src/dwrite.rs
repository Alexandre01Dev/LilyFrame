//! Glyphs as Edge 158 draws an SVG image's text on Windows (FrogEngine-CPP's engine_font.cpp, which reproduces Edge's
//! text bit for bit, line for line): DirectWrite's ClearType 3x1 alpha texture of the glyph at a quarter-pixel offset,
//! averaged to grayscale ((r + g + b) / 3, as Skia's RGBToA8 does: an image's text is grayscale), then Skia's coverage
//! table for the text's luminance (SkMaskGamma, contrast 1, sRGB gamma). The rendering mode is the engine's: the size
//! as is and DirectWrite's recommended mode (natural symmetric) for a font with a `gasp` table of version 1, an unhinted
//! one or one over 20 px; the size rounded and the natural mode otherwise; grid fitting on.
//!
//! DirectWrite is called through its COM interfaces by hand (no crate): dwrite.dll is loaded when the first glyph is
//! asked for. Glyphs are kept once made.
//!
//! A font file is given to DirectWrite as bytes, through its in-memory loader (IDWriteFactory5, Windows 10 1703), not by
//! its path: a face made from a path is rasterised with the help of Windows' font cache, which processes share and which
//! outlives them, and its coverage changed with what that cache held (Georgia italic in fx-filters-shadows' logo, 157
//! pixels that flipped between two pictures from one hour to the next; FrogEngine-CPP's engine_font.cpp had the same and
//! reads its fonts through a loader of its own since 26/11/2026). Read as bytes, the same glyph is the same in every
//! process, and the same as the engine's. A file DirectWrite cannot take that way (no IDWriteFactory5, larger than
//! 256 MB, unreadable) is read by its path, as before; LF_SVG_DWRITE_BY_PATH=1 reads every file by its path.

use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::{Arc, Mutex, OnceLock};

type Hresult = i32;

#[repr(C)]
struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

/// IDWriteFactory2.
const IID_IDWRITE_FACTORY2: Guid =
    Guid { data1: 0x0439_fc60, data2: 0xca44, data3: 0x4994, data4: [0x8d, 0xee, 0x3a, 0x9a, 0xf7, 0xb7, 0x32, 0xec] };

/// IDWriteFactory5 (its in-memory font file loader).
const IID_IDWRITE_FACTORY5: Guid =
    Guid { data1: 0x958d_b99a, data2: 0xbe2a, data3: 0x4f09, data4: [0xaf, 0x7d, 0x65, 0x18, 0x98, 0x03, 0xd1, 0xd3] };

/// The largest font file given to DirectWrite as bytes; a larger one is read by its path. The largest font collections
/// are about 100 MB.
const MAX_IN_MEMORY: u64 = 256 << 20;

/// How each font file's face was made: true from its bytes, false by its path (a test's reading).
fn ways() -> &'static Mutex<HashMap<String, bool>> {
    static WAYS: OnceLock<Mutex<HashMap<String, bool>>> = OnceLock::new();
    WAYS.get_or_init(|| Mutex::new(HashMap::new()))
}

/// The file's bytes when it holds 1 to `limit` of them; None otherwise or when it cannot be read (a folder cannot be
/// opened as a file).
fn read_limited(full: &std::path::Path, limit: u64) -> Option<Vec<u8>> {
    read_bounded(std::fs::File::open(full).ok()?, limit)
}

/// What `source` holds when it is 1 to `limit` bytes; None otherwise. At most one byte past the limit is read, and so
/// held in memory: enough to know a source is too large, whatever its size (a 10 GB file costs limit + 1 bytes, not
/// 10 GB, before it is refused).
fn read_bounded(source: impl std::io::Read, limit: u64) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut bytes = Vec::new();
    source.take(limit.saturating_add(1)).read_to_end(&mut bytes).ok()?;
    (!bytes.is_empty() && bytes.len() as u64 <= limit).then_some(bytes)
}

#[repr(C)]
struct GlyphOffset {
    advance_offset: f32,
    ascender_offset: f32,
}

#[repr(C)]
struct GlyphRun {
    font_face: *mut c_void,
    font_em_size: f32,
    glyph_count: u32,
    glyph_indices: *const u16,
    glyph_advances: *const f32,
    glyph_offsets: *const GlyphOffset,
    is_sideways: i32,
    bidi_level: u32,
}

#[repr(C)]
#[derive(Default)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

const RENDERING_MODE_DEFAULT: u32 = 0;
const RENDERING_MODE_NATURAL: u32 = 4;
const RENDERING_MODE_NATURAL_SYMMETRIC: u32 = 5;
const RENDERING_MODE_OUTLINE: u32 = 6;
const MEASURING_MODE_NATURAL: u32 = 0;
const GRID_FIT_MODE_ENABLED: u32 = 2;
const ANTIALIAS_MODE_CLEARTYPE: u32 = 0;
const ANTIALIAS_MODE_GRAYSCALE: u32 = 1;
const TEXTURE_ALIASED_1X1: u32 = 0;
const TEXTURE_CLEARTYPE_3X1: u32 = 1;

/// DirectWrite's own grayscale antialiasing (its 1x1 texture) instead of ClearType's averaged (measuring which Edge
/// draws an image's text with): LF_SVG_DWRITE_GRAY=1.
static GRAYSCALE_MODE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Reads LF_SVG_DWRITE_GRAY once.
pub(crate) fn configure() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        if std::env::var("LF_SVG_DWRITE_GRAY").is_ok_and(|v| v == "1") {
            GRAYSCALE_MODE.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    });
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
}

/// A COM interface pointer, usable from any thread (DirectWrite's shared factory and its objects are thread-safe).
#[derive(Clone, Copy)]
struct Com(*mut c_void);
// SAFETY: DirectWrite's shared factory, font faces and glyph run analyses may be used from any thread.
unsafe impl Send for Com {}
// SAFETY: as above.
unsafe impl Sync for Com {}

impl Com {
    /// The method at `index` of the interface's table.
    ///
    /// # Safety
    /// The pointer is a live COM object whose table has that method with the signature `F`.
    unsafe fn method<F: Copy>(self, index: usize) -> F {
        // SAFETY: the caller's guarantee; a COM object starts with its table's address.
        unsafe {
            let table = *(self.0 as *const *const *const c_void);
            std::mem::transmute_copy(&*table.add(index))
        }
    }

    fn release(self) {
        if self.0.is_null() {
            return;
        }
        // SAFETY: IUnknown::Release is method 2 of every interface.
        unsafe {
            let release: unsafe extern "system" fn(*mut c_void) -> u32 = self.method(2);
            release(self.0);
        }
    }
}

struct DirectWrite {
    factory: Com,
    params: Com,
    /// The factory's in-memory font file loader, registered with it; null where there is none (before Windows 10 1703)
    /// or LF_SVG_DWRITE_BY_PATH=1.
    memory: Com,
}

fn direct_write() -> Option<&'static DirectWrite> {
    static DW: OnceLock<Option<DirectWrite>> = OnceLock::new();
    DW.get_or_init(|| {
        let name: Vec<u16> = "dwrite.dll\0".encode_utf16().collect();
        // SAFETY: plain Win32 and COM calls; every out pointer is a local.
        unsafe {
            let module = LoadLibraryW(name.as_ptr());
            if module.is_null() {
                return None;
            }
            let create = GetProcAddress(module, c"DWriteCreateFactory".as_ptr().cast());
            if create.is_null() {
                return None;
            }
            let create: unsafe extern "system" fn(u32, *const Guid, *mut *mut c_void) -> Hresult = std::mem::transmute(create);
            let mut factory: *mut c_void = std::ptr::null_mut();
            // DWRITE_FACTORY_TYPE_ISOLATED: a factory of our own, sharing no cache with the host's text in the same process
            // (its engine draws HTML text through DirectWrite too: with a shared factory a glyph came back a few levels off
            // when the host had drawn the same face).
            if create(1, &IID_IDWRITE_FACTORY2, &mut factory) < 0 || factory.is_null() {
                return None;
            }
            let factory = Com(factory);
            // IDWriteFactory::CreateRenderingParams (10).
            let create_params: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> Hresult = factory.method(10);
            let mut params: *mut c_void = std::ptr::null_mut();
            if create_params(factory.0, &mut params) < 0 {
                params = std::ptr::null_mut();
            }
            let memory = if std::env::var("LF_SVG_DWRITE_BY_PATH").is_ok_and(|v| v == "1") { Com(std::ptr::null_mut()) } else { memory_loader(factory) };
            Some(DirectWrite { factory, params: Com(params), memory })
        }
    })
    .as_ref()
}

/// The factory's in-memory font file loader, registered with it; null if the factory has none.
///
/// # Safety
/// `factory` is a live IDWriteFactory2.
unsafe fn memory_loader(factory: Com) -> Com {
    let none = Com(std::ptr::null_mut());
    // SAFETY: the caller's guarantee; every out pointer is a local; what is made is released on every failure.
    unsafe {
        // IUnknown::QueryInterface (0).
        let query: unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> Hresult = factory.method(0);
        let mut factory5: *mut c_void = std::ptr::null_mut();
        if query(factory.0, &IID_IDWRITE_FACTORY5, &mut factory5) < 0 || factory5.is_null() {
            return none;
        }
        let factory5 = Com(factory5);
        // IDWriteFactory5::CreateInMemoryFontFileLoader (44).
        let create: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> Hresult = factory5.method(44);
        let mut loader: *mut c_void = std::ptr::null_mut();
        if create(factory5.0, &mut loader) < 0 || loader.is_null() {
            factory5.release();
            return none;
        }
        let loader = Com(loader);
        // IDWriteFactory::RegisterFontFileLoader (13): the factory keeps a reference while it is registered.
        let register: unsafe extern "system" fn(*mut c_void, *mut c_void) -> Hresult = factory5.method(13);
        let registered = register(factory5.0, loader.0) >= 0;
        factory5.release();
        if !registered {
            loader.release();
            return none;
        }
        loader
    }
}

/// The font file at `full` as bytes in DirectWrite's in-memory loader (it keeps its own copy); None where it cannot be
/// (no loader, an empty or unreadable file, one over MAX_IN_MEMORY): the caller reads it by its path.
///
/// # Safety
/// `dw.memory` is null or a live IDWriteInMemoryFontFileLoader registered with `dw.factory`.
unsafe fn in_memory_file(dw: &DirectWrite, full: &std::path::Path) -> Option<Com> {
    if dw.memory.0.is_null() {
        return None;
    }
    let bytes = read_limited(full, MAX_IN_MEMORY)?;
    // SAFETY: the caller's guarantee; `bytes` outlives the call, which copies it (no owner object).
    unsafe {
        // IDWriteInMemoryFontFileLoader::CreateInMemoryFontFileReference (4).
        let reference: unsafe extern "system" fn(*mut c_void, *mut c_void, *const u8, u32, *mut c_void, *mut *mut c_void) -> Hresult =
            dw.memory.method(4);
        let mut file: *mut c_void = std::ptr::null_mut();
        if reference(dw.memory.0, dw.factory.0, bytes.as_ptr(), bytes.len() as u32, std::ptr::null_mut(), &mut file) < 0 || file.is_null() {
            return None;
        }
        Some(Com(file))
    }
}

/// A font file's DirectWrite face, made once.
fn face(path: &str) -> Option<Com> {
    face_at(path, 0)
}

/// A face of a font file (its index in a collection, 0 for a file of one), made once.
fn face_at(path: &str, index: u32) -> Option<Com> {
    static FACES: OnceLock<Mutex<HashMap<(String, u32), Option<Com>>>> = OnceLock::new();
    let faces = FACES.get_or_init(|| Mutex::new(HashMap::new()));
    let mut map = faces.lock().ok()?;
    if let Some(f) = map.get(&(path.to_string(), index)) {
        return *f;
    }
    let made = make_face(path, index);
    map.insert((path.to_string(), index), made);
    made
}

fn make_face(path: &str, index: u32) -> Option<Com> {
    // A file on a local disk only (fonts::local_font_file): not a share's, a device's or a relative one, by its bytes or
    // by its path.
    if !crate::fonts::local_font_file(path) {
        return None;
    }
    let dw = direct_write()?;
    let full = std::path::absolute(path).ok()?;
    let wide: Vec<u16> = full.to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: COM calls on live objects with local out pointers.
    unsafe {
        let file = match in_memory_file(dw, &full) {
            Some(file) => {
                if let Ok(mut ways) = ways().lock() {
                    ways.insert(path.to_string(), true);
                }
                file
            }
            None => {
                // IDWriteFactory::CreateFontFileReference (7).
                let reference: unsafe extern "system" fn(*mut c_void, *const u16, *const c_void, *mut *mut c_void) -> Hresult =
                    dw.factory.method(7);
                let mut file: *mut c_void = std::ptr::null_mut();
                if reference(dw.factory.0, wide.as_ptr(), std::ptr::null(), &mut file) < 0 || file.is_null() {
                    return None;
                }
                if let Ok(mut ways) = ways().lock() {
                    ways.insert(path.to_string(), false);
                }
                Com(file)
            }
        };
        // IDWriteFontFile::Analyze (5).
        let analyze: unsafe extern "system" fn(*mut c_void, *mut i32, *mut u32, *mut u32, *mut u32) -> Hresult = file.method(5);
        let (mut supported, mut file_type, mut face_type, mut count) = (0i32, 0u32, 0u32, 0u32);
        let mut face: *mut c_void = std::ptr::null_mut();
        if analyze(file.0, &mut supported, &mut file_type, &mut face_type, &mut count) >= 0 && supported != 0 {
            // IDWriteFactory::CreateFontFace (9).
            let create: unsafe extern "system" fn(*mut c_void, u32, u32, *const *mut c_void, u32, u32, *mut *mut c_void) -> Hresult =
                dw.factory.method(9);
            if create(dw.factory.0, face_type, 1, &file.0, index, 0, &mut face) < 0 {
                face = std::ptr::null_mut();
            }
        }
        file.release();
        (!face.is_null()).then_some(Com(face))
    }
}

/// A glyph's grayscale coverage: its box from the pen's pixel and the baseline (left, top), its size, raw coverage.
pub(crate) struct GlyphMask {
    pub left: i32,
    pub top: i32,
    pub width: usize,
    pub height: usize,
    pub coverage: Vec<u8>,
    /// DirectWrite's ClearType texture as it came (red, green, blue coverage a pixel), when it drew one: Edge composites
    /// an image's text subpixel by subpixel where it lands on an opaque backdrop.
    pub subpixel: Vec<u8>,
    /// The rendering mode and em size it was drawn with (for traces).
    pub mode: u32,
    pub em: f32,
}

/// The glyph `glyph` of the font file at `path` at `size` pixels, offset by `quarter` quarters of a pixel; `gasp_v1`
/// and `hinted` from the file pick the rendering mode. None where DirectWrite is not there or does not draw it.
pub(crate) fn glyph(path: &str, size: f32, glyph: u16, quarter: u8, gasp_v1: bool, hinted: bool) -> Option<Arc<GlyphMask>> {
    type Key = (String, u32, u16, u8);
    static GLYPHS: OnceLock<Mutex<HashMap<Key, Option<Arc<GlyphMask>>>>> = OnceLock::new();
    let glyphs = GLYPHS.get_or_init(|| Mutex::new(HashMap::new()));
    let key = (path.to_string(), size.to_bits(), glyph, quarter);
    if let Some(g) = glyphs.lock().ok()?.get(&key) {
        return g.clone();
    }
    let made = rasterize(path, size, glyph, quarter, gasp_v1, hinted).map(Arc::new);
    if std::env::var_os("LF_SVG_DWRITE_TRACE").is_some() {
        // A glyph as made, for comparing two processes: its file, size, glyph, quarter, box and a sum of its bytes.
        match &made {
            Some(g) => eprintln!(
                "dwrite {path} {size} {glyph} {quarter}: mode {} em {} {} {} {}x{} sum {}",
                g.mode,
                g.em,
                g.left,
                g.top,
                g.width,
                g.height,
                g.coverage.iter().map(|&c| c as u64).sum::<u64>()
            ),
            None => eprintln!("dwrite {path} {size} {glyph} {quarter}: none"),
        }
    }
    glyphs.lock().ok()?.insert(key, made.clone());
    made
}

fn rasterize(path: &str, size: f32, glyph: u16, quarter: u8, gasp_v1: bool, hinted: bool) -> Option<GlyphMask> {
    configure();
    let dw = direct_write()?;
    let face = face(path)?;
    // SAFETY: COM calls on live objects; the glyph run's arrays are locals that outlive the calls.
    unsafe {
        let (em, mode) = if gasp_v1 || size > 20.0 || !hinted {
            let mut mode = RENDERING_MODE_NATURAL_SYMMETRIC;
            // IDWriteFontFace::GetRecommendedRenderingMode (15).
            let recommended: unsafe extern "system" fn(*mut c_void, f32, f32, u32, *mut c_void, *mut u32) -> Hresult = face.method(15);
            if dw.params.0.is_null() || recommended(face.0, size, 1.0, MEASURING_MODE_NATURAL, dw.params.0, &mut mode) < 0 {
                mode = RENDERING_MODE_NATURAL_SYMMETRIC;
            }
            if mode == RENDERING_MODE_OUTLINE || mode == RENDERING_MODE_DEFAULT {
                mode = RENDERING_MODE_NATURAL_SYMMETRIC;
            }
            (size, mode)
        } else {
            ((size + 0.5).floor().max(1.0), RENDERING_MODE_NATURAL)
        };
        // LF_SVG_DWRITE_MODE=n: a rendering mode forced, for measuring which one Edge draws an image's text with.
        let mode = std::env::var("LF_SVG_DWRITE_MODE").ok().and_then(|v| v.parse::<u32>().ok()).unwrap_or(mode);
        // LF_SVG_DWRITE_GRID=0 (measuring): outlines not fitted to the grid, as Skia asks DirectWrite for text it does
        // not hint (DWRITE_GRID_FIT_MODE_DISABLED, the rendering mode then natural symmetric).
        let unfitted = std::env::var("LF_SVG_DWRITE_GRID").is_ok_and(|v| v == "0");
        let (mode, grid) = if unfitted { (RENDERING_MODE_NATURAL_SYMMETRIC, 1) } else { (mode, GRID_FIT_MODE_ENABLED) };
        let advance = 0.0f32;
        let offset = GlyphOffset { advance_offset: quarter as f32 * 0.25, ascender_offset: 0.0 };
        let run = GlyphRun {
            font_face: face.0,
            font_em_size: em,
            glyph_count: 1,
            glyph_indices: &glyph,
            glyph_advances: &advance,
            glyph_offsets: &offset,
            is_sideways: 0,
            bidi_level: 0,
        };
        // IDWriteFactory2::CreateGlyphRunAnalysis (30).
        #[allow(clippy::type_complexity)]
        let analyze: unsafe extern "system" fn(*mut c_void, *const GlyphRun, *const c_void, u32, u32, u32, u32, f32, f32, *mut *mut c_void) -> Hresult =
            dw.factory.method(30);
        let mut analysis: *mut c_void = std::ptr::null_mut();
        let gray = GRAYSCALE_MODE.load(std::sync::atomic::Ordering::Relaxed);
        let (antialias, texture_type, bytes) =
            if gray { (ANTIALIAS_MODE_GRAYSCALE, TEXTURE_ALIASED_1X1, 1) } else { (ANTIALIAS_MODE_CLEARTYPE, TEXTURE_CLEARTYPE_3X1, 3) };
        if analyze(dw.factory.0, &run, std::ptr::null(), mode, MEASURING_MODE_NATURAL, grid, antialias, 0.0, 0.0, &mut analysis) < 0
            || analysis.is_null()
        {
            return None;
        }
        let analysis = Com(analysis);
        let mut r = Rect::default();
        // IDWriteGlyphRunAnalysis::GetAlphaTextureBounds (3), CreateAlphaTexture (4).
        let bounds: unsafe extern "system" fn(*mut c_void, u32, *mut Rect) -> Hresult = analysis.method(3);
        bounds(analysis.0, texture_type, &mut r);
        let (w, h) = ((r.right - r.left).max(0) as usize, (r.bottom - r.top).max(0) as usize);
        let mut mask =
            GlyphMask { left: r.left, top: r.top, width: 0, height: 0, coverage: Vec::new(), subpixel: Vec::new(), mode, em };
        if w > 0 && h > 0 {
            let mut texture = vec![0u8; w * h * bytes];
            let create: unsafe extern "system" fn(*mut c_void, u32, *const Rect, *mut u8, u32) -> Hresult = analysis.method(4);
            if create(analysis.0, texture_type, &r, texture.as_mut_ptr(), texture.len() as u32) < 0 {
                analysis.release();
                return None;
            }
            mask.width = w;
            mask.height = h;
            if bytes == 1 {
                mask.coverage = texture;
            } else {
                mask.coverage =
                    texture.as_chunks::<3>().0.iter().map(|c| ((c[0] as u32 + c[1] as u32 + c[2] as u32) / 3) as u8).collect();
                mask.subpixel = texture;
            }
        }
        analysis.release();
        Some(mask)
    }
}

// ---- An HTML glyph as the engine draws it, for a host that draws without the engine (FrogLight's CPU renderer). ----

/// A glyph's raw ClearType coverage, three bytes a pixel (red, green, blue), as FrogEngine-CPP's engine_font.cpp
/// rasterises a glyph of HTML text under its "edge" preset (rasteriseRun: DirectWrite's CLEARTYPE_3x1 texture, kept per
/// channel): its box from the pen's pixel and the baseline (left, top) and its size.
pub struct LcdMask {
    pub left: i32,
    pub top: i32,
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
}

/// A face named as the compilers name it, "file#index" for a collection's (one to four digits after the last '#'):
/// its file and index.
fn split_face(spec: &str) -> (&str, u32) {
    if let Some(at) = spec.rfind('#') {
        let digits = &spec[at + 1..];
        if (1..=4).contains(&digits.len()) && digits.bytes().all(|b| b.is_ascii_digit()) {
            return (&spec[..at], digits.parse().unwrap_or(0));
        }
    }
    (spec, 0)
}

/// Whether a face has a `gasp` table of version 1 or more, and hinting instructions (maxp 1.0's maxSizeOfInstructions),
/// as engine_font.cpp's chooseDirectWriteMode reads them.
fn gasp_and_hinting(face: Com) -> (bool, bool) {
    let be16 = |p: *const u8| unsafe { u16::from_be_bytes([*p, *p.add(1)]) };
    let tag = |a: u8, b: u8, c: u8, d: u8| u32::from(a) | (u32::from(b) << 8) | (u32::from(c) << 16) | (u32::from(d) << 24);
    let (mut gasp_v1, mut hinted) = (false, false);
    // SAFETY: COM calls on a live face; a table's bytes are read within its size and released after.
    unsafe {
        // IDWriteFontFace::TryGetFontTable (12), ReleaseFontTable (13).
        #[allow(clippy::type_complexity)]
        let get: unsafe extern "system" fn(*mut c_void, u32, *mut *const u8, *mut u32, *mut *mut c_void, *mut i32) -> Hresult =
            face.method(12);
        let release: unsafe extern "system" fn(*mut c_void, *mut c_void) = face.method(13);
        for (name, which) in [(tag(b'g', b'a', b's', b'p'), 0), (tag(b'm', b'a', b'x', b'p'), 1)] {
            let (mut data, mut bytes, mut context, mut exists) = (std::ptr::null::<u8>(), 0u32, std::ptr::null_mut(), 0i32);
            if get(face.0, name, &mut data, &mut bytes, &mut context, &mut exists) < 0 || exists == 0 || data.is_null() {
                continue;
            }
            if which == 0 && bytes >= 4 {
                gasp_v1 = be16(data) >= 1;
            } else if which == 1 && bytes >= 32 && be16(data) == 1 && be16(data.add(2)) == 0 {
                hinted = be16(data.add(26)) != 0;
            }
            release(face.0, context);
        }
    }
    (gasp_v1, hinted)
}

/// A character's glyph (or a glyph index, as the engine takes one: a code point from 0x100000 to 0x10FFFD is the glyph
/// `cp - 0x100000`) of the face `spec` at `size` device pixels, offset by `quarter` quarters of a pixel, as the engine
/// rasterises it under its "edge" preset: the size as is and DirectWrite's recommended mode (natural symmetric) for a
/// face with a `gasp` table of version 1, an unhinted one or one over 20 px; the size rounded and the natural mode
/// otherwise; grid fitting on; ClearType's 3x1 texture. Not kept: the caller keeps what it draws. None where
/// DirectWrite is not there or does not have the face.
pub fn lcd_glyph(spec: &str, size: f32, codepoint: u32, quarter: u8) -> Option<LcdMask> {
    static MODES: OnceLock<Mutex<HashMap<String, (bool, bool)>>> = OnceLock::new();
    let dw = direct_write()?;
    let (file, index) = split_face(spec);
    let face = face_at(file, index)?;
    let (gasp_v1, hinted) = {
        let modes = MODES.get_or_init(|| Mutex::new(HashMap::new()));
        let mut map = modes.lock().ok()?;
        *map.entry(spec.to_string()).or_insert_with(|| gasp_and_hinting(face))
    };
    // SAFETY: COM calls on live objects; the glyph run's arrays are locals that outlive the calls.
    unsafe {
        let glyph: u16 = if (0x10_0000..=0x10_FFFD).contains(&codepoint) {
            (codepoint - 0x10_0000) as u16
        } else {
            // IDWriteFontFace::GetGlyphIndices (11).
            let indices: unsafe extern "system" fn(*mut c_void, *const u32, u32, *mut u16) -> Hresult = face.method(11);
            let mut g = 0u16;
            if indices(face.0, &codepoint, 1, &mut g) < 0 {
                return None;
            }
            g
        };
        let (em, mode) = if gasp_v1 || size > 20.0 || !hinted {
            let mut mode = RENDERING_MODE_NATURAL_SYMMETRIC;
            let recommended: unsafe extern "system" fn(*mut c_void, f32, f32, u32, *mut c_void, *mut u32) -> Hresult = face.method(15);
            if dw.params.0.is_null() || recommended(face.0, size, 1.0, MEASURING_MODE_NATURAL, dw.params.0, &mut mode) < 0 {
                mode = RENDERING_MODE_NATURAL_SYMMETRIC;
            }
            if mode == RENDERING_MODE_OUTLINE || mode == RENDERING_MODE_DEFAULT {
                mode = RENDERING_MODE_NATURAL_SYMMETRIC;
            }
            (size, mode)
        } else {
            ((size + 0.5).floor().max(1.0), RENDERING_MODE_NATURAL)
        };
        let advance = 0.0f32;
        let offset = GlyphOffset { advance_offset: f32::from(quarter & 3) * 0.25, ascender_offset: 0.0 };
        let run = GlyphRun {
            font_face: face.0,
            font_em_size: em,
            glyph_count: 1,
            glyph_indices: &glyph,
            glyph_advances: &advance,
            glyph_offsets: &offset,
            is_sideways: 0,
            bidi_level: 0,
        };
        #[allow(clippy::type_complexity)]
        let analyze: unsafe extern "system" fn(*mut c_void, *const GlyphRun, *const c_void, u32, u32, u32, u32, f32, f32, *mut *mut c_void) -> Hresult =
            dw.factory.method(30);
        let mut analysis: *mut c_void = std::ptr::null_mut();
        if analyze(dw.factory.0, &run, std::ptr::null(), mode, MEASURING_MODE_NATURAL, GRID_FIT_MODE_ENABLED, ANTIALIAS_MODE_CLEARTYPE, 0.0, 0.0, &mut analysis) < 0
            || analysis.is_null()
        {
            return None;
        }
        let analysis = Com(analysis);
        let mut r = Rect::default();
        let bounds: unsafe extern "system" fn(*mut c_void, u32, *mut Rect) -> Hresult = analysis.method(3);
        bounds(analysis.0, TEXTURE_CLEARTYPE_3X1, &mut r);
        let (w, h) = ((r.right - r.left).max(0) as usize, (r.bottom - r.top).max(0) as usize);
        let mut mask = LcdMask { left: r.left, top: r.top, width: 0, height: 0, rgb: Vec::new() };
        if w > 0 && h > 0 {
            let mut texture = vec![0u8; w * h * 3];
            let create: unsafe extern "system" fn(*mut c_void, u32, *const Rect, *mut u8, u32) -> Hresult = analysis.method(4);
            if create(analysis.0, TEXTURE_CLEARTYPE_3X1, &r, texture.as_mut_ptr(), texture.len() as u32) < 0 {
                analysis.release();
                return None;
            }
            (mask.width, mask.height, mask.rgb) = (w, h, texture);
        }
        analysis.release();
        Some(mask)
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Point {
    x: f32,
    y: f32,
}

/// What DirectWrite writes a glyph's outline in: its `IDWriteGeometrySink`, kept as a path's data.
#[repr(C)]
struct PathSink {
    methods: &'static SinkMethods,
    path: String,
}

#[repr(C)]
#[allow(clippy::type_complexity)]
struct SinkMethods {
    query: unsafe extern "system" fn(*mut PathSink, *const c_void, *mut *mut c_void) -> Hresult,
    add_ref: unsafe extern "system" fn(*mut PathSink) -> u32,
    release: unsafe extern "system" fn(*mut PathSink) -> u32,
    set_fill_mode: unsafe extern "system" fn(*mut PathSink, u32),
    set_segment_flags: unsafe extern "system" fn(*mut PathSink, u32),
    begin_figure: unsafe extern "system" fn(*mut PathSink, Point, u32),
    add_lines: unsafe extern "system" fn(*mut PathSink, *const Point, u32),
    add_beziers: unsafe extern "system" fn(*mut PathSink, *const [Point; 3], u32),
    end_figure: unsafe extern "system" fn(*mut PathSink, u32),
    close: unsafe extern "system" fn(*mut PathSink) -> Hresult,
}

/// Methods of a sink on the stack of the call it is given to: nothing keeps it after.
mod path_sink {
    use super::{c_void, Hresult, PathSink, Point, SinkMethods};
    use std::fmt::Write;

    const E_NOINTERFACE: Hresult = 0x8000_4002_u32 as Hresult;

    unsafe extern "system" fn query(_: *mut PathSink, _: *const c_void, _: *mut *mut c_void) -> Hresult {
        E_NOINTERFACE
    }
    unsafe extern "system" fn count(_: *mut PathSink) -> u32 {
        1
    }
    unsafe extern "system" fn ignore(_: *mut PathSink, _: u32) {}
    unsafe extern "system" fn begin(sink: *mut PathSink, at: Point, _: u32) {
        // SAFETY: the sink the caller made, alive for the call.
        let _ = write!(unsafe { &mut (*sink).path }, "M{} {}", at.x, at.y);
    }
    unsafe extern "system" fn lines(sink: *mut PathSink, points: *const Point, count: u32) {
        // SAFETY: as `begin`; `count` points there.
        let (path, points) = unsafe { (&mut (*sink).path, std::slice::from_raw_parts(points, count as usize)) };
        for p in points {
            let _ = write!(path, "L{} {}", p.x, p.y);
        }
    }
    unsafe extern "system" fn curves(sink: *mut PathSink, curves: *const [Point; 3], count: u32) {
        // SAFETY: as `lines`.
        let (path, curves) = unsafe { (&mut (*sink).path, std::slice::from_raw_parts(curves, count as usize)) };
        for [a, b, c] in curves {
            let _ = write!(path, "C{} {} {} {} {} {}", a.x, a.y, b.x, b.y, c.x, c.y);
        }
    }
    unsafe extern "system" fn end(sink: *mut PathSink, _: u32) {
        // SAFETY: as `begin`.
        unsafe { (*sink).path.push('Z') }
    }
    unsafe extern "system" fn close(_: *mut PathSink) -> Hresult {
        0
    }

    pub static METHODS: SinkMethods = SinkMethods {
        query,
        add_ref: count,
        release: count,
        set_fill_mode: ignore,
        set_segment_flags: ignore,
        begin_figure: begin,
        add_lines: lines,
        add_beziers: curves,
        end_figure: end,
        close,
    };
}

/// The outline of a character (or of a glyph, as `lcd_glyph` takes one) of the face `spec` in an em of `size`, as a path's data from
/// its pen on the baseline, y down; empty for one that draws nothing. None where DirectWrite is not there or does not have the face.
pub fn outline(spec: &str, size: f32, codepoint: u32) -> Option<String> {
    direct_write()?;
    let (file, index) = split_face(spec);
    let face = face_at(file, index)?;
    // SAFETY: COM calls on a live face; the arrays and the sink are locals that outlive them.
    unsafe {
        let glyph: u16 = if (0x10_0000..=0x10_FFFD).contains(&codepoint) {
            (codepoint - 0x10_0000) as u16
        } else {
            let indices: unsafe extern "system" fn(*mut c_void, *const u32, u32, *mut u16) -> Hresult = face.method(11);
            let mut g = 0u16;
            if indices(face.0, &codepoint, 1, &mut g) < 0 {
                return None;
            }
            g
        };
        // IDWriteFontFace::GetGlyphRunOutline (14).
        #[allow(clippy::type_complexity)]
        let run: unsafe extern "system" fn(*mut c_void, f32, *const u16, *const f32, *const GlyphOffset, u32, i32, i32, *mut PathSink) -> Hresult = face.method(14);
        let mut sink = PathSink { methods: &path_sink::METHODS, path: String::new() };
        (run(face.0, size, &glyph, std::ptr::null(), std::ptr::null(), 1, 0, 0, &mut sink) >= 0).then_some(sink.path)
    }
}

/// The engine's eight coverage tables for its "edge" preset (contrast 1, sRGB gamma; coverageTableRows): row `b` serves
/// a colour channel (subpixel text) or a luminance (grayscale text) in the b-th eighth of 0..255.
pub fn coverage_rows() -> &'static [[u8; 256]; 8] {
    static ROWS: OnceLock<[[u8; 256]; 8]> = OnceLock::new();
    ROWS.get_or_init(|| std::array::from_fn(|row| correcting_table(((row << 5) | (row << 2) | (row >> 1)) as u32, 1.0, 0.0)))
}

// ---- Skia's coverage tables (SkMaskGamma), as engine_font.cpp builds them. ----

fn luma_from(gamma: f32, v: f32) -> f32 {
    if gamma == 0.0 {
        return if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    }
    if gamma == 1.0 { v } else { v.powf(gamma) }
}

fn luma_to(gamma: f32, luma: f32) -> f32 {
    if gamma == 0.0 {
        return if luma <= 0.003_130_8 { luma * 12.92 } else { 1.055 * luma.powf(1.0 / 2.4) - 0.055 };
    }
    if gamma == 1.0 { luma } else { luma.powf(1.0 / gamma) }
}

fn correcting_table(source: u32, contrast: f32, gamma: f32) -> [u8; 256] {
    let src = source as f32 / 255.0;
    let lin_src = luma_from(gamma, src);
    let dst = 1.0 - src;
    let lin_dst = luma_from(gamma, dst);
    let adjusted = contrast * lin_dst;
    let mut table = [0u8; 256];
    let mut ii = 0.0f32;
    for entry in table.iter_mut() {
        let raw = ii / 255.0;
        let srca = raw + ((1.0 - raw) * adjusted * raw);
        let value = if (src - dst).abs() < 1.0 / 256.0 {
            srca
        } else {
            let dsta = 1.0 - srca;
            let out = luma_to(gamma, lin_src * srca + dsta * lin_dst);
            (out - dst) / (src - dst)
        };
        let v = (255.0 * value + 0.5).floor() as i32;
        *entry = v.clamp(0, 255) as u8;
        ii += 1.0;
    }
    table
}

fn tables() -> &'static [[u8; 256]; 8] {
    static TABLES: OnceLock<[[u8; 256]; 8]> = OnceLock::new();
    TABLES.get_or_init(|| std::array::from_fn(|row| correcting_table(((row << 5) | (row << 2) | (row >> 1)) as u32, 1.0, 0.0)))
}

/// The table for a text colour (straight RGB): chosen by its luminance (SkComputeLuminance), one of eight.
pub(crate) fn coverage_table(r: u8, g: u8, b: u8) -> &'static [u8; 256] {
    let lum = (r as u32 * 54 + g as u32 * 183 + b as u32 * 19) >> 8;
    &tables()[(lum >> 5) as usize]
}

/// The table for one channel of a text colour, for subpixel coverage: chosen by that channel's value, one of eight (as
/// Skia's SkMaskGamma preblend for LCD masks, and the engine's ui_lcd.frag).
pub(crate) fn channel_table(value: u8) -> &'static [u8; 256] {
    &tables()[(value >> 5) as usize]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn black_text_darkens_its_coverage() {
        let t = coverage_table(0, 0, 0);
        assert_eq!((t[0], t[255]), (0, 255));
        // Half coverage of black text blends to the sRGB value of a quarter of white's light, with contrast: 0.46.
        assert_eq!(t[128], 119);
        assert!(t.windows(2).all(|w| w[0] <= w[1]));
        let w = coverage_table(255, 255, 255);
        assert_eq!((w[0], w[255]), (0, 255));
    }

    #[test]
    fn arial_through_directwrite() {
        let path = "C:/Windows/Fonts/arial.ttf";
        if !std::path::Path::new(path).exists() {
            return;
        }
        // Arial's 'A' is glyph 36.
        let g = glyph(path, 16.0, 36, 0, true, true).expect("DirectWrite draws Arial's A");
        assert!(g.width >= 9 && g.width <= 13 && g.height >= 10 && g.height <= 13, "{}x{}", g.width, g.height);
        assert!(g.coverage.contains(&255));
        assert!(g.top < 0, "above the baseline");
    }

    /// A file of this process's own in the temporary folder (a face is made once per path).
    fn temp(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("lf-svg-dwrite-{}-{name}", std::process::id()))
    }

    /// A copy of a system font under a name of its own; None where the font is not there.
    fn copy_of(font: &str, name: &str) -> Option<std::path::PathBuf> {
        let source = std::path::Path::new(font);
        if !source.exists() {
            return None;
        }
        let copy = temp(name);
        std::fs::copy(source, &copy).ok()?;
        Some(copy)
    }

    #[test]
    fn a_face_is_made_from_the_files_bytes() {
        let Some(copy) = copy_of("C:/Windows/Fonts/ariali.ttf", "bytes.ttf") else { return };
        let path = copy.to_string_lossy().to_string();
        assert!(glyph(&path, 17.3, 36, 1, true, true).is_some(), "DirectWrite draws the copy's A");
        let way = ways().lock().unwrap().get(&path).copied();
        if std::env::var("LF_SVG_DWRITE_BY_PATH").is_err() {
            // Windows 10 1703 and later have the in-memory loader: every machine this runs on.
            assert_eq!(way, Some(true), "the face was made from the file's bytes, not its path");
        }
        // DirectWrite keeps its own copy of the bytes: the file is not held, and the face still draws once it is gone.
        std::fs::remove_file(&copy).expect("the font file is not held");
        assert!(glyph(&path, 23.1, 37, 2, true, true).is_some(), "the face draws from its copy once the file is gone");
    }

    #[test]
    fn a_file_is_read_only_whole_and_within_the_limit() {
        let empty = temp("empty.bin");
        std::fs::write(&empty, b"").unwrap();
        assert!(read_limited(&empty, 100).is_none(), "an empty file");
        let ten = temp("ten.bin");
        std::fs::write(&ten, [7u8; 10]).unwrap();
        assert_eq!(read_limited(&ten, 10).map(|b| b.len()), Some(10), "a file of exactly the limit");
        assert!(read_limited(&ten, 9).is_none(), "a file one byte over the limit");
        assert!(read_limited(&temp("missing.bin"), 100).is_none(), "a file that is not there");
        assert!(read_limited(&std::env::temp_dir(), 100).is_none(), "a folder");
        let _ = std::fs::remove_file(empty);
        let _ = std::fs::remove_file(ten);
    }

    /// A source of `size` bytes (zeros, none of them in memory) that counts what is pulled from it.
    struct Counting {
        size: u64,
        pulled: std::rc::Rc<std::cell::Cell<u64>>,
    }

    impl std::io::Read for Counting {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let left = self.size - self.pulled.get();
            let n = (buf.len() as u64).min(left) as usize;
            buf[..n].fill(0);
            self.pulled.set(self.pulled.get() + n as u64);
            Ok(n)
        }
    }

    /// A source far larger than the limit is refused after one byte past the limit, not read whole: a 10 GB file
    /// costs limit + 1 bytes before it is refused (here 64 MB against a limit of 1 MB; the real limit is 256 MB).
    #[test]
    fn a_large_file_is_refused_after_one_byte_past_the_limit() {
        let limit = 1u64 << 20;
        let pulled = std::rc::Rc::new(std::cell::Cell::new(0));
        assert!(read_bounded(Counting { size: 64 << 20, pulled: pulled.clone() }, limit).is_none(), "refused");
        assert_eq!(pulled.get(), limit + 1, "read no further than one byte past the limit");
        let pulled = std::rc::Rc::new(std::cell::Cell::new(0));
        assert_eq!(read_bounded(Counting { size: limit, pulled: pulled.clone() }, limit).map(|b| b.len() as u64), Some(limit), "the limit itself is taken");
        assert_eq!(pulled.get(), limit);
    }

    /// A font file is data from outside: files that are not fonts, or not whole, or whose tables point outside them,
    /// given as bytes; DirectWrite refuses them or draws, and the process lives.
    #[test]
    fn damaged_font_files_are_refused_or_drawn() {
        let Ok(real) = std::fs::read("C:/Windows/Fonts/ariali.ttf") else { return };
        let mut cases: Vec<(&str, Vec<u8>)> = vec![
            ("empty", Vec::new()),
            ("noise", vec![0xA5; 64]),
            ("half", real[..real.len() / 2].to_vec()),
            ("short-of-its-end", real[..real.len() - 1000].to_vec()),
        ];
        // The table directory: numTables at 4, then 16 bytes a table (tag, checksum, offset, length), big-endian.
        let tables = u16::from_be_bytes([real[4], real[5]]) as usize;
        for (name, at, value) in [("outlines-outside-the-file", 8usize, [0xFF, 0xFF, 0xFF, 0x00]), ("outlines-of-two-gigabytes", 12, [0x7F, 0xFF, 0xFF, 0xFF])] {
            let mut bad = real.clone();
            for t in 0..tables {
                let record = 12 + t * 16;
                if record + 16 > bad.len() {
                    break;
                }
                if &bad[record..record + 4] == b"glyf" || &bad[record..record + 4] == b"loca" {
                    bad[record + at..record + at + 4].copy_from_slice(&value);
                }
            }
            cases.push((name, bad));
        }
        for (name, bytes) in cases {
            let file = temp(&format!("{name}.ttf"));
            std::fs::write(&file, &bytes).unwrap();
            let path = file.to_string_lossy().to_string();
            let drawn = (0u16..80).filter(|&g| glyph(&path, 15.3, g, 0, true, true).is_some_and(|m| m.width > 0)).count();
            eprintln!("damaged font, {name}: {drawn} glyphs drawn");
            if name == "empty" {
                // Nothing to give as bytes: DirectWrite is asked by the path, as before, and refuses it.
                assert_eq!(ways().lock().unwrap().get(&path).copied(), Some(false), "an empty file goes by its path");
                assert_eq!(drawn, 0, "an empty file draws nothing");
            }
            let _ = std::fs::remove_file(&file);
        }
        // Still here: nothing above brought the process down.
    }

    /// The child's half of the_same_glyphs_in_fresh_processes: nothing in an ordinary run.
    #[test]
    fn child_glyphs() {
        let Ok(out) = std::env::var("LF_SVG_DWRITE_CHILD") else { return };
        let scale: f32 = std::env::var("LF_SVG_DWRITE_CHILD_SCALE").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0);
        let mut lines = String::new();
        for font in ["georgiai", "ariali", "timesi", "segoeuii"] {
            let path = format!("C:/Windows/Fonts/{font}.ttf");
            if !std::path::Path::new(&path).exists() {
                continue;
            }
            for size in [12.0f32, 14.0, 16.0, 18.0, 21.0, 24.0, 32.0] {
                let px = size * scale;
                let (mut hash, mut drawn) = (0xcbf2_9ce4_8422_2325u64, 0);
                let mut mix = |v: u64| hash = (hash ^ v).wrapping_mul(0x0000_0100_0000_01b3);
                for g in 3u16..120 {
                    for quarter in 0..4u8 {
                        if let Some(m) = glyph(&path, px, g, quarter, true, true) {
                            drawn += 1;
                            mix(m.left as u64);
                            mix(m.top as u64);
                            mix((m.width as u64) << 32 | m.height as u64);
                            m.coverage.iter().for_each(|&c| mix(c as u64));
                        }
                    }
                }
                lines += &format!("{font} {px} {drawn} {hash:016x}\n");
            }
        }
        std::fs::write(out, lines).unwrap();
    }

    /// Four fresh processes draw the same glyphs (Georgia italic, Arial, Times and Segoe UI italics at sizes no process
    /// has drawn: a scale from the clock), bit for bit. The witness, by path, is printed and not checked: Windows' font
    /// cache is not this test's to command, and when it holds nothing that differs no run could have caught the defect.
    #[test]
    fn the_same_glyphs_in_fresh_processes() {
        if !std::path::Path::new("C:/Windows/Fonts/georgiai.ttf").exists() {
            return;
        }
        let exe = std::env::current_exe().unwrap();
        let tick = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().subsec_nanos();
        let run = |n: usize, scale: f32, by_path: bool| -> String {
            let out = temp(&format!("child-{n}.txt"));
            let mut command = std::process::Command::new(&exe);
            command
                .args(["--exact", "dwrite::tests::child_glyphs", "--test-threads=1", "--quiet"])
                .env("LF_SVG_DWRITE_CHILD", &out)
                .env("LF_SVG_DWRITE_CHILD_SCALE", scale.to_string())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null());
            if by_path {
                command.env("LF_SVG_DWRITE_BY_PATH", "1");
            } else {
                command.env_remove("LF_SVG_DWRITE_BY_PATH");
            }
            assert!(command.status().expect("the child starts").success(), "a child failed");
            let lines = std::fs::read_to_string(&out).unwrap_or_default();
            let _ = std::fs::remove_file(&out);
            lines
        };
        let scale = 1.0 + (1 + tick % 4999) as f32 / 100_000.0;
        let first = run(0, scale, false);
        assert!(first.lines().count() >= 20, "the first process drew its fonts:\n{first}");
        assert!(first.lines().all(|l| l.split(' ').nth(2).is_some_and(|n| n.parse::<u32>().is_ok_and(|n| n > 300))), "every font drew its glyphs:\n{first}");
        for n in 1..4 {
            let again = run(n, scale, false);
            let differing = first.lines().zip(again.lines()).filter(|(a, b)| a != b).count();
            assert_eq!(again, first, "process {} drew {differing} fonts otherwise than the first", n + 1);
        }
        let witness_scale = 1.05 + (1 + (tick / 7) % 4999) as f32 / 100_000.0;
        let by_path: Vec<String> = (0..3).map(|n| run(10 + n, witness_scale, true)).collect();
        let differ = |a: &str, b: &str| a.lines().zip(b.lines()).filter(|(x, y)| x != y).count();
        eprintln!(
            "witness (LF_SVG_DWRITE_BY_PATH=1, x{witness_scale}): by path, process 1 against 2: {} fonts differ, 2 against 3: {}{}",
            differ(&by_path[0], &by_path[1]),
            differ(&by_path[1], &by_path[2]),
            if differ(&by_path[0], &by_path[1]) + differ(&by_path[1], &by_path[2]) == 0 { " (this run could not have caught the defect)" } else { "" }
        );
    }
}

