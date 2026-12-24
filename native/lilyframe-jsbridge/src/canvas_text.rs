//! The text of a 2D canvas (fillText, strokeText, measureText: src/dom/js/0864-canvas.js): its glyphs' outlines and its
//! metrics, set by the system's text engine as Chromium's are on that system, then filled or stroked by canvas2d.rs as
//! any path (its antialiasing, its paints, its compositing). On macOS Core Text: the font of the first family of the
//! list the system has (the generic families as Chromium's defaults on a Mac), its weight and slant, the text set as a
//! line (kerning, ligatures, and a fallback font for what the font lacks, as Core Text chooses it), each glyph's outline
//! from its font. Elsewhere none yet: `text` answers None and the page's text is not drawn (measureText estimates).
//!
//! What `text` gives (`lfcanvas_text`'s numbers): the advance width; the actual bounding box (left, right, ascent,
//! descent, from the glyphs' outlines); the font's ascent and descent (the line's); its ascent and descent normalized to
//! the em (OS/2's typographic ones, for the top, middle and bottom baselines, as Chromium's); then the outline's commands
//! as canvas2d.rs's `flatten` reads them (0 moveTo, 1 lineTo, 2 closePath, 4 quadraticCurveTo, 5 bezierCurveTo) in CSS
//! pixels from the pen at (0, 0) on the alphabetic baseline, y down.

/// The metrics `text` gives before the outline.
pub const METRICS: usize = 9;

/// The most characters set at once (a page's text past it is cut there).
const TEXT_MAX: usize = 1 << 16;

/// The most numbers an outline may take (past it: the metrics alone, and nothing drawn).
pub const OUTLINE_MAX: usize = 1 << 20;

/// What a font is asked by: the families (CSS's list, each unquoted), the weight (1 to 1000), italic, the size in CSS
/// pixels.
pub struct FontSpec<'a> {
    pub families: Vec<&'a str>,
    pub weight: f64,
    pub italic: bool,
    pub size: f64,
}

/// `spec`: the families separated by commas, the weight, 1 for italic (or 0), the size, then the text, each after a
/// NUL.
pub fn parse_spec(spec: &str) -> Option<(FontSpec<'_>, &str)> {
    let mut it = spec.splitn(5, '\0');
    let families = it.next()?.split(',').map(|f| f.trim()).filter(|f| !f.is_empty()).take(32).collect();
    let weight: f64 = it.next()?.parse().ok()?;
    let italic = it.next()? == "1";
    let size: f64 = it.next()?.parse().ok()?;
    let text = it.next()?;
    if !(weight.is_finite() && size.is_finite() && size > 0.0 && size <= 100_000.0) {
        return None;
    }
    Some((FontSpec { families, weight: weight.clamp(1.0, 1000.0), italic, size }, text))
}

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use std::ffi::c_void;

    type CFTypeRef = *const c_void;
    type CFStringRef = *const c_void;
    type CFIndex = isize;
    type CTFontRef = *const c_void;
    type CGPathRef = *const c_void;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct CGPoint {
        x: f64,
        y: f64,
    }
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct CGSize {
        w: f64,
        h: f64,
    }
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct CGRect {
        origin: CGPoint,
        size: CGSize,
    }
    #[repr(C)]
    struct CGAffineTransform {
        a: f64,
        b: f64,
        c: f64,
        d: f64,
        tx: f64,
        ty: f64,
    }
    #[repr(C)]
    struct CGPathElement {
        kind: i32,
        points: *const CGPoint,
    }
    #[repr(C)]
    struct CFRange {
        location: CFIndex,
        length: CFIndex,
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFTypeDictionaryKeyCallBacks: c_void;
        static kCFTypeDictionaryValueCallBacks: c_void;
        fn CFRelease(cf: CFTypeRef);
        fn CFStringCreateWithBytes(alloc: CFTypeRef, bytes: *const u8, len: CFIndex, encoding: u32, external: u8) -> CFStringRef;
        fn CFStringGetLength(s: CFStringRef) -> CFIndex;
        fn CFStringGetCharacters(s: CFStringRef, range: CFRange, out: *mut u16);
        fn CFDictionaryCreate(alloc: CFTypeRef, keys: *const CFTypeRef, values: *const CFTypeRef, n: CFIndex, kc: *const c_void, vc: *const c_void) -> CFTypeRef;
        fn CFDictionaryGetValue(d: CFTypeRef, key: CFTypeRef) -> CFTypeRef;
        fn CFAttributedStringCreate(alloc: CFTypeRef, s: CFStringRef, attrs: CFTypeRef) -> CFTypeRef;
        fn CFArrayGetCount(a: CFTypeRef) -> CFIndex;
        fn CFArrayGetValueAtIndex(a: CFTypeRef, i: CFIndex) -> CFTypeRef;
        fn CFDataGetLength(d: CFTypeRef) -> CFIndex;
        fn CFDataGetBytePtr(d: CFTypeRef) -> *const u8;
    }
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGPathApply(path: CGPathRef, info: *mut c_void, f: extern "C" fn(*mut c_void, *const CGPathElement));
        fn CGPathRelease(path: CGPathRef);
    }
    #[link(name = "CoreText", kind = "framework")]
    unsafe extern "C" {
        static kCTFontAttributeName: CFStringRef;
        static kCTFontFamilyNameAttribute: CFStringRef;
        fn CTFontDescriptorCreateWithAttributes(attrs: CFTypeRef) -> CFTypeRef;
        fn CTFontCreateWithFontDescriptor(desc: CFTypeRef, size: f64, matrix: *const c_void) -> CTFontRef;
        fn CTFontCreateUIFontForLanguage(kind: u32, size: f64, language: CFStringRef) -> CTFontRef;
        fn CTFontCreateCopyWithSymbolicTraits(font: CTFontRef, size: f64, matrix: *const c_void, value: u32, mask: u32) -> CTFontRef;
        fn CTFontCopyFamilyName(font: CTFontRef) -> CFStringRef;
        fn CTFontGetAscent(font: CTFontRef) -> f64;
        fn CTFontGetDescent(font: CTFontRef) -> f64;
        fn CTFontGetUnitsPerEm(font: CTFontRef) -> u32;
        fn CTFontCopyTable(font: CTFontRef, tag: u32, options: u32) -> CFTypeRef;
        fn CTFontCreatePathForGlyph(font: CTFontRef, glyph: u16, transform: *const CGAffineTransform) -> CGPathRef;
        fn CTLineCreateWithAttributedString(s: CFTypeRef) -> CFTypeRef;
        fn CTLineGetGlyphRuns(line: CFTypeRef) -> CFTypeRef;
        fn CTLineGetTypographicBounds(line: CFTypeRef, ascent: *mut f64, descent: *mut f64, leading: *mut f64) -> f64;
        fn CTLineGetBoundsWithOptions(line: CFTypeRef, options: u64) -> CGRect;
        fn CTRunGetGlyphCount(run: CFTypeRef) -> CFIndex;
        fn CTRunGetGlyphs(run: CFTypeRef, range: CFRange, out: *mut u16);
        fn CTRunGetPositions(run: CFTypeRef, range: CFRange, out: *mut CGPoint);
        fn CTRunGetAttributes(run: CFTypeRef) -> CFTypeRef;
    }

    const UTF8: u32 = 0x0800_0100;
    const BOLD: u32 = 1 << 1;
    const ITALIC: u32 = 1;
    /// kCTLineBoundsUseGlyphPathBounds
    const GLYPH_PATH_BOUNDS: u64 = 1 << 3;

    /// A Core Foundation object released when dropped.
    struct Cf(CFTypeRef);
    impl Drop for Cf {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: an object this code created (a Create or Copy call's), released once.
                unsafe { CFRelease(self.0) };
            }
        }
    }

    fn cfstr(s: &str) -> Cf {
        // SAFETY: the bytes are valid UTF-8 of that length.
        Cf(unsafe { CFStringCreateWithBytes(std::ptr::null(), s.as_ptr(), s.len() as CFIndex, UTF8, 0) })
    }

    fn string_of(s: CFStringRef) -> String {
        if s.is_null() {
            return String::new();
        }
        // SAFETY: a live CFString; the buffer holds its length in UTF-16 units.
        unsafe {
            let n = CFStringGetLength(s).clamp(0, 1024);
            let mut buf = vec![0u16; n as usize];
            CFStringGetCharacters(s, CFRange { location: 0, length: n }, buf.as_mut_ptr());
            String::from_utf16_lossy(&buf)
        }
    }

    /// Chromium's generic families on a Mac (its default font settings), and the system's UI font.
    fn generic(family: &str) -> Option<&'static str> {
        Some(match family.to_ascii_lowercase().as_str() {
            "sans-serif" => "Helvetica",
            "serif" => "Times",
            "monospace" => "Courier",
            "cursive" => "Apple Chancery",
            "fantasy" => "Papyrus",
            "system-ui" | "-apple-system" | "blinkmacsystemfont" | "ui-sans-serif" => "",
            // (The system's own serif, monospaced and rounded designs are not reached by a name: the nearest.)
            "ui-serif" => "Times",
            "ui-monospace" => "Menlo",
            "ui-rounded" => "",
            _ => return None,
        })
    }

    /// The font of the first family the system has (Helvetica when none), with the weight and slant asked.
    fn font_for(spec: &FontSpec) -> Option<Cf> {
        let mut chosen = None;
        for f in spec.families.iter().copied().chain(std::iter::once("sans-serif")) {
            let name = generic(f).unwrap_or(f);
            let font = if name.is_empty() {
                // SAFETY: kCTFontUIFontSystem (2) at the size, no language.
                Cf(unsafe { CTFontCreateUIFontForLanguage(2, spec.size, std::ptr::null()) })
            } else {
                let n = cfstr(name);
                if n.0.is_null() {
                    continue;
                }
                // SAFETY: a dictionary of one CFString, the descriptor made of it; no matrix.
                unsafe {
                    let keys = [kCTFontFamilyNameAttribute];
                    let values = [n.0];
                    let attrs = Cf(CFDictionaryCreate(std::ptr::null(), keys.as_ptr(), values.as_ptr(), 1, &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks));
                    let desc = Cf(CTFontDescriptorCreateWithAttributes(attrs.0));
                    if desc.0.is_null() {
                        continue;
                    }
                    Cf(CTFontCreateWithFontDescriptor(desc.0, spec.size, std::ptr::null()))
                }
            };
            if font.0.is_null() {
                continue;
            }
            // (Core Text gives another font for a name it does not have: taken only when its family is the one asked.)
            // SAFETY: a live font.
            let family = Cf(unsafe { CTFontCopyFamilyName(font.0) });
            let got = string_of(family.0);
            if name.is_empty() || got.eq_ignore_ascii_case(name) {
                chosen = Some(font);
                break;
            }
        }
        let font = chosen?;
        let traits = if spec.weight >= 600.0 { BOLD } else { 0 } | if spec.italic { ITALIC } else { 0 };
        if traits == 0 {
            return Some(font);
        }
        // SAFETY: a live font; the copy has the traits it could (the same font when none).
        let styled = Cf(unsafe { CTFontCreateCopyWithSymbolicTraits(font.0, spec.size, std::ptr::null(), traits, traits) });
        Some(if styled.0.is_null() { font } else { styled })
    }

    struct Sink {
        out: Vec<f64>,
        over: bool,
    }

    extern "C" fn element(info: *mut c_void, e: *const CGPathElement) {
        // SAFETY: `info` is the Sink CGPathApply was given; `e` a live element with its kind's points.
        let (sink, e) = unsafe { (&mut *(info as *mut Sink), &*e) };
        if sink.over {
            return;
        }
        let pts = |n: usize| -> Vec<f64> {
            // SAFETY: the element has n points (its kind's).
            (0..n).flat_map(|k| unsafe { let p = *e.points.add(k); [p.x, p.y] }).collect()
        };
        let (code, n) = match e.kind {
            0 => (0.0, 1),
            1 => (1.0, 1),
            2 => (4.0, 2),
            3 => (5.0, 3),
            4 => (2.0, 0),
            _ => return,
        };
        if sink.out.len() + 1 + n * 2 > OUTLINE_MAX {
            sink.over = true;
            return;
        }
        sink.out.push(code);
        sink.out.extend(pts(n));
    }

    /// The font's box (fontBoundingBoxAscent and Descent, the hanging and ideographic baselines) as Chromium's on a Mac
    /// (FontMetrics::AscentDescentWithHacks): its ascent and descent rounded, and Times, Helvetica and Courier given 15%
    /// of that height more ascent, as Safari gives them to match their Microsoft counterparts' lines.
    fn font_box(font: CTFontRef, ascent: f64, descent: f64) -> (f64, f64) {
        let (mut a, d) = ((ascent + 0.5).floor(), (descent + 0.5).floor());
        // SAFETY: a live font; the name released (Cf).
        let family = Cf(unsafe { CTFontCopyFamilyName(font) });
        if matches!(string_of(family.0).as_str(), "Times" | "Helvetica" | "Courier") {
            a += ((a + d) * 0.15 + 0.5).floor();
        }
        (a, d)
    }

    /// The OS/2 table's typographic ascender and descender, in units of the em.
    fn typo(font: CFTypeRef) -> Option<(f64, f64)> {
        // SAFETY: a live font; the table's bytes read within its length.
        unsafe {
            let t = Cf(CTFontCopyTable(font, u32::from_be_bytes(*b"OS/2"), 0));
            if t.0.is_null() || CFDataGetLength(t.0) < 72 {
                return None;
            }
            let d = std::slice::from_raw_parts(CFDataGetBytePtr(t.0), 72);
            let upm = CTFontGetUnitsPerEm(font).max(1) as f64;
            let a = i16::from_be_bytes([d[68], d[69]]) as f64;
            let ds = i16::from_be_bytes([d[70], d[71]]) as f64;
            Some((a / upm, -ds / upm))
        }
    }

    pub fn text(spec: &FontSpec, text: &str, outline: bool) -> Option<Vec<f64>> {
        let font = font_for(spec)?;
        let mut end = text.len().min(TEXT_MAX);
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        let text = &text[..end];
        let s = cfstr(text);
        if s.0.is_null() {
            return None;
        }
        // SAFETY: Core Foundation and Core Text over objects this function holds; each created one released (Cf).
        unsafe {
            let keys = [kCTFontAttributeName];
            let values = [font.0];
            let attrs = Cf(CFDictionaryCreate(std::ptr::null(), keys.as_ptr(), values.as_ptr(), 1, &kCFTypeDictionaryKeyCallBacks, &kCFTypeDictionaryValueCallBacks));
            let attributed = Cf(CFAttributedStringCreate(std::ptr::null(), s.0, attrs.0));
            let line = Cf(CTLineCreateWithAttributedString(attributed.0));
            if line.0.is_null() {
                return None;
            }
            let (mut ascent, mut descent, mut leading) = (0.0, 0.0, 0.0);
            let width = CTLineGetTypographicBounds(line.0, &mut ascent, &mut descent, &mut leading);
            let ink = CTLineGetBoundsWithOptions(line.0, GLYPH_PATH_BOUNDS);
            let (fa, fd) = (CTFontGetAscent(font.0), CTFontGetDescent(font.0));
            let (ta, td) = match typo(font.0) {
                Some((a, d)) if a + d > 0.0 => (a / (a + d) * spec.size, d / (a + d) * spec.size),
                _ => (fa / (fa + fd).max(1e-9) * spec.size, fd / (fa + fd).max(1e-9) * spec.size),
            };
            let (fa, fd) = font_box(font.0, fa, fd);
            let mut out = vec![
                width,
                -ink.origin.x,
                ink.origin.x + ink.size.w,
                ink.origin.y + ink.size.h,
                -ink.origin.y,
                fa,
                fd,
                ta,
                td,
            ];
            for v in &mut out {
                if !v.is_finite() {
                    *v = 0.0;
                }
            }
            if !outline {
                return Some(out);
            }
            let mut sink = Sink { out: std::mem::take(&mut out), over: false };
            let runs = CTLineGetGlyphRuns(line.0);
            for r in 0..CFArrayGetCount(runs) {
                let run = CFArrayGetValueAtIndex(runs, r);
                let n = CTRunGetGlyphCount(run).clamp(0, TEXT_MAX as CFIndex * 4);
                if n == 0 {
                    continue;
                }
                let mut glyphs = vec![0u16; n as usize];
                let mut pos = vec![CGPoint::default(); n as usize];
                CTRunGetGlyphs(run, CFRange { location: 0, length: n }, glyphs.as_mut_ptr());
                CTRunGetPositions(run, CFRange { location: 0, length: n }, pos.as_mut_ptr());
                let run_font = CFDictionaryGetValue(CTRunGetAttributes(run), kCTFontAttributeName);
                let f = if run_font.is_null() { font.0 } else { run_font };
                for (g, p) in glyphs.iter().zip(pos.iter()) {
                    // (y down: the glyph turned over, then put at the pen.)
                    let t = CGAffineTransform { a: 1.0, b: 0.0, c: 0.0, d: -1.0, tx: p.x, ty: -p.y };
                    let path = CTFontCreatePathForGlyph(f, *g, &t);
                    if path.is_null() {
                        continue;
                    }
                    CGPathApply(path, (&mut sink as *mut Sink).cast(), element);
                    CGPathRelease(path);
                    if sink.over {
                        break;
                    }
                }
            }
            if sink.over {
                sink.out.truncate(METRICS);
            }
            Some(sink.out)
        }
    }
}

/// The metrics of `text` in the font, then its outline when `outline` (module doc); None where the system has no text
/// engine here (not macOS) or no font at all.
pub fn text(spec: &FontSpec, text: &str, outline: bool) -> Option<Vec<f64>> {
    #[cfg(target_os = "macos")]
    {
        mac::text(spec, text, outline)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (spec, text, outline);
        None
    }
}

/// dombind.c's and v8world.rs's `canvasText(spec, out)`: `text` into `out`; how many numbers it gave, or -(how many
/// it needs) when `out` is too short, or 0 when there is no text engine or font.
///
/// # Safety
/// `spec` has `spec_len` bytes (UTF-8, or lossily read); `out` has `out_len` numbers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn lfcanvas_text(spec: *const u8, spec_len: usize, outline: u32, out: *mut f64, out_len: usize) -> i64 {
    if spec.is_null() || out.is_null() {
        return 0;
    }
    // SAFETY: as the caller says.
    let (spec, out) = unsafe { (std::slice::from_raw_parts(spec, spec_len), std::slice::from_raw_parts_mut(out, out_len)) };
    let spec = String::from_utf8_lossy(spec);
    let numbers = || parse_spec(&spec).and_then(|(font, s)| text(&font, s, outline != 0)).unwrap_or_default();
    let mut v = Vec::new();
    crate::panics::kept("lfcanvas_text", || v = numbers(), || {});
    if v.len() > out.len() {
        return -(v.len() as i64);
    }
    out[..v.len()].copy_from_slice(&v);
    v.len() as i64
}
