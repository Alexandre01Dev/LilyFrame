//! Glyphs as Edge 158 draws an SVG image's text on Windows (FrogEngine-CPP's engine_font.cpp, which reproduces Edge's
//! text bit for bit, line for line): DirectWrite's ClearType 3x1 alpha texture of the glyph at a quarter-pixel offset,
//! averaged to grayscale ((r + g + b) / 3, as Skia's RGBToA8 does: an image's text is grayscale), then Skia's coverage
//! table for the text's luminance (SkMaskGamma, contrast 1, sRGB gamma). The rendering mode is the engine's: the size
//! as is and DirectWrite's recommended mode (natural symmetric) for a font with a `gasp` table of version 1, an unhinted
//! one or one over 20 px; the size rounded and the natural mode otherwise; grid fitting on.
//!
//! DirectWrite is called through its COM interfaces by hand (no crate): dwrite.dll is loaded when the first glyph is
//! asked for. Glyphs are kept once made.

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
            Some(DirectWrite { factory, params: Com(params) })
        }
    })
    .as_ref()
}

/// A font file's DirectWrite face, made once.
fn face(path: &str) -> Option<Com> {
    static FACES: OnceLock<Mutex<HashMap<String, Option<Com>>>> = OnceLock::new();
    let faces = FACES.get_or_init(|| Mutex::new(HashMap::new()));
    let mut map = faces.lock().ok()?;
    if let Some(f) = map.get(path) {
        return *f;
    }
    let made = make_face(path);
    map.insert(path.to_string(), made);
    made
}

fn make_face(path: &str) -> Option<Com> {
    let dw = direct_write()?;
    let full = std::path::absolute(path).ok()?;
    let wide: Vec<u16> = full.to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: COM calls on live objects with local out pointers.
    unsafe {
        // IDWriteFactory::CreateFontFileReference (7).
        let reference: unsafe extern "system" fn(*mut c_void, *const u16, *const c_void, *mut *mut c_void) -> Hresult = dw.factory.method(7);
        let mut file: *mut c_void = std::ptr::null_mut();
        if reference(dw.factory.0, wide.as_ptr(), std::ptr::null(), &mut file) < 0 || file.is_null() {
            return None;
        }
        let file = Com(file);
        // IDWriteFontFile::Analyze (5).
        let analyze: unsafe extern "system" fn(*mut c_void, *mut i32, *mut u32, *mut u32, *mut u32) -> Hresult = file.method(5);
        let (mut supported, mut file_type, mut face_type, mut count) = (0i32, 0u32, 0u32, 0u32);
        let mut face: *mut c_void = std::ptr::null_mut();
        if analyze(file.0, &mut supported, &mut file_type, &mut face_type, &mut count) >= 0 && supported != 0 {
            // IDWriteFactory::CreateFontFace (9).
            let create: unsafe extern "system" fn(*mut c_void, u32, u32, *const *mut c_void, u32, u32, *mut *mut c_void) -> Hresult =
                dw.factory.method(9);
            if create(dw.factory.0, face_type, 1, &file.0, 0, 0, &mut face) < 0 {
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
}

