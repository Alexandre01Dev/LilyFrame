//! Glyphs drawn by CoreText, as FrogEngine draws them on a Mac (engine_font_mac.cpp): black on white with the system's font
//! smoothing, at the pen asked for, reduced to one coverage a pixel. Any difference from it shows in every text.

use std::ffi::c_void;
use std::ptr::null;

use lilyframe_truetype::{Fractional, TrueType, glyph_code_point};

use super::raster::MOST_SIDE;
use super::sfnt::u32_at;
use super::{Mask, MaskKind};

pub type Ref = *const c_void;

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct Pair {
    pub x: f64,
    pub y: f64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Box4 {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    pub fn CFRelease(r: Ref);
    pub fn CFRetain(r: Ref) -> Ref;
    pub fn CFEqual(a: Ref, b: Ref) -> u8;
    pub fn CFArrayGetCount(a: Ref) -> isize;
    pub fn CFArrayGetValueAtIndex(a: Ref, i: isize) -> Ref;
    fn CFDataGetBytePtr(d: Ref) -> *const u8;
    fn CFDataGetLength(d: Ref) -> isize;
    fn CFURLCreateFromFileSystemRepresentation(a: Ref, path: *const u8, length: isize, folder: u8) -> Ref;
    // (With the pointers `surface` declares them with.)
    fn CFDictionaryCreateMutable(a: Ref, capacity: isize, keys: Ref, values: Ref) -> *mut c_void;
    fn CFDictionarySetValue(d: *mut c_void, key: Ref, value: Ref);
    pub fn CFDictionaryGetValue(d: Ref, key: Ref) -> Ref;
    static kCFTypeDictionaryKeyCallBacks: u8;
    static kCFTypeDictionaryValueCallBacks: u8;
}

#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
    fn CTFontManagerCreateFontDescriptorsFromURL(url: Ref) -> Ref;
    pub fn CTFontCreateWithFontDescriptor(d: Ref, size: f64, matrix: Ref) -> Ref;
    fn CTFontCreateCopyWithAttributes(f: Ref, size: f64, matrix: Ref, descriptor: Ref) -> Ref;
    pub fn CTFontDescriptorCreateWithAttributes(attributes: Ref) -> Ref;
    fn CTFontCopyVariationAxes(f: Ref) -> Ref;
    fn CTFontCopyTable(f: Ref, tag: u32, options: u32) -> Ref;
    fn CTFontGetGlyphsForCharacters(f: Ref, units: *const u16, glyphs: *mut u16, count: isize) -> bool;
    pub fn CTFontGetGlyphCount(f: Ref) -> isize;
    pub fn CTFontGetSymbolicTraits(f: Ref) -> u32;
    fn CTFontCreatePathForGlyph(f: Ref, glyph: u16, matrix: Ref) -> Ref;
    fn CTFontGetBoundingRectsForGlyphs(f: Ref, way: u32, glyphs: *const u16, boxes: *mut Box4, count: isize) -> Box4;
    fn CTFontDrawGlyphs(f: Ref, glyphs: *const u16, at: *const Pair, count: usize, context: Ref);
    static kCTFontVariationAttribute: Ref;
    static kCTFontVariationAxisIdentifierKey: Ref;
    static kCTFontVariationAxisDefaultValueKey: Ref;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGColorSpaceCreateWithName(name: Ref) -> Ref;
    fn CGColorSpaceCreateDeviceRGB() -> Ref;
    fn CGColorSpaceCreateDeviceGray() -> Ref;
    static kCGColorSpaceSRGB: Ref;
    fn CGPathIsEmpty(path: Ref) -> bool;
    fn CGBitmapContextCreate(data: *mut c_void, w: usize, h: usize, bits: usize, row: usize, space: Ref, info: u32) -> Ref;
    fn CGContextSetShouldAntialias(c: Ref, on: bool);
    fn CGContextSetAllowsFontSmoothing(c: Ref, on: bool);
    fn CGContextSetShouldSmoothFonts(c: Ref, on: bool);
    fn CGContextSetAllowsFontSubpixelPositioning(c: Ref, on: bool);
    fn CGContextSetShouldSubpixelPositionFonts(c: Ref, on: bool);
    fn CGContextSetAllowsFontSubpixelQuantization(c: Ref, on: bool);
    fn CGContextSetShouldSubpixelQuantizeFonts(c: Ref, on: bool);
    fn CGContextSetInterpolationQuality(c: Ref, quality: i32);
    fn CGContextSetGrayFillColor(c: Ref, gray: f64, alpha: f64);
    fn CGContextTranslateCTM(c: Ref, x: f64, y: f64);
}

/// kCTFontTraitColorGlyphs.
pub const COLORED: u32 = 1 << 13;

/// A CoreFoundation object, released with its holder.
pub struct Cf(Ref);

// SAFETY: what is held here (fonts, descriptors, strings, tables) never changes once made, and CoreFoundation counts its
// references atomically: several threads may use and release them.
unsafe impl Send for Cf {}
// SAFETY: as above.
unsafe impl Sync for Cf {}

impl Cf {
    /// Takes over an object a `Create` or a `Copy` function returned; None for null.
    ///
    /// # Safety
    /// `r` is null or an object whose reference is the caller's to give.
    pub unsafe fn of(r: Ref) -> Option<Cf> {
        if r.is_null() { None } else { Some(Cf(r)) }
    }

    /// Holds one more reference of an object someone else has.
    ///
    /// # Safety
    /// `r` is null or a live object.
    pub unsafe fn also(r: Ref) -> Option<Cf> {
        // SAFETY: a live object, as the caller says.
        if r.is_null() { None } else { unsafe { Cf::of(CFRetain(r)) } }
    }

    pub fn get(&self) -> Ref {
        self.0
    }
}

impl Clone for Cf {
    fn clone(&self) -> Cf {
        // SAFETY: a live object, held by `self`.
        Cf(unsafe { CFRetain(self.0) })
    }
}

impl Drop for Cf {
    fn drop(&mut self) {
        // SAFETY: the reference is ours.
        unsafe { CFRelease(self.0) };
    }
}

/// A dictionary of CoreFoundation objects.
pub fn dictionary(entries: &[(Ref, Ref)]) -> Option<Cf> {
    // SAFETY: the keys and the values are live objects, which the dictionary retains.
    unsafe {
        let made = Cf::of(CFDictionaryCreateMutable(
            null(),
            0,
            (&raw const kCFTypeDictionaryKeyCallBacks).cast(),
            (&raw const kCFTypeDictionaryValueCallBacks).cast(),
        ))?;
        for &(key, value) in entries {
            CFDictionarySetValue(made.0.cast_mut(), key, value);
        }
        Some(made)
    }
}

/// The start of a font's table, `most` bytes of it; empty when it has none. (The emoji font's pictures are 190 MB.)
pub fn table(font: &Cf, tag: &[u8; 4], most: usize) -> Vec<u8> {
    // SAFETY: a live font; the bytes are read while the data is held.
    unsafe {
        let Some(data) = Cf::of(CTFontCopyTable(font.0, u32::from_be_bytes(*tag), 0)) else { return Vec::new() };
        let (bytes, length) = (CFDataGetBytePtr(data.0), usize::try_from(CFDataGetLength(data.0)).unwrap_or(0));
        if bytes.is_null() { Vec::new() } else { std::slice::from_raw_parts(bytes, length.min(most)).to_vec() }
    }
}

/// The glyph of a character in a font, 0 when it has none.
pub fn glyph(font: &Cf, character: u32) -> u16 {
    let mut units = [0u16; 2];
    let Some(character) = char::from_u32(character) else { return 0 };
    let count = character.encode_utf16(&mut units).len();
    let mut glyphs = [0u16; 2];
    // SAFETY: a live font and two arrays of at least `count`.
    let all = unsafe { CTFontGetGlyphsForCharacters(font.0, units.as_ptr(), glyphs.as_mut_ptr(), count as isize) };
    if all { glyphs[0] } else { 0 }
}

/// A face of a font file, from which its fonts of each size are made.
struct Source {
    /// As CoreText lists it.
    listed: Cf,
    /// For a variable face: the default of each of its axes, where the listed one is an instance of it.
    defaults: Option<Cf>,
}

impl Source {
    /// Face `index` of a file. CoreText lists a variable face once for each of its named instances, the lightest first: the
    /// file's face is known by its name table, the same for them all.
    fn find(path: &str, index: usize) -> Option<Source> {
        let length = isize::try_from(path.len()).ok()?;
        // SAFETY: CoreFoundation and CoreText calls on objects held through them.
        unsafe {
            let url = Cf::of(CFURLCreateFromFileSystemRepresentation(null(), path.as_ptr(), length, 0))?;
            let faces = Cf::of(CTFontManagerCreateFontDescriptorsFromURL(url.0))?;
            let (mut last, mut face) = (Vec::new(), None::<usize>);
            for i in 0..CFArrayGetCount(faces.0) {
                let listed = Cf::also(CFArrayGetValueAtIndex(faces.0, i))?;
                let font = Cf::of(CTFontCreateWithFontDescriptor(listed.0, 16.0, null()))?;
                let axes = Cf::of(CTFontCopyVariationAxes(font.0)).filter(|axes| CFArrayGetCount(axes.0) > 0);
                let name = if axes.is_some() { table(&font, b"name", usize::MAX) } else { Vec::new() };
                if name.is_empty() || name != last {
                    face = Some(face.map_or(0, |face| face + 1));
                }
                last = name;
                if face == Some(index) {
                    let defaults = match axes {
                        Some(axes) => Some(defaults(&axes)?),
                        None => None,
                    };
                    return Some(Source { listed, defaults });
                }
            }
            None
        }
    }

    fn sized(&self, size: f64) -> Option<Cf> {
        // SAFETY: live descriptors.
        unsafe {
            let font = Cf::of(CTFontCreateWithFontDescriptor(self.listed.0, size, null()))?;
            match &self.defaults {
                Some(defaults) => Cf::of(CTFontCreateCopyWithAttributes(font.0, size, null(), defaults.0)),
                None => Some(font),
            }
        }
    }
}

/// A font descriptor that sets each axis to its default.
fn defaults(axes: &Cf) -> Option<Cf> {
    // SAFETY: an array of dictionaries, as CTFontCopyVariationAxes gives it.
    unsafe {
        let values: Vec<(Ref, Ref)> = (0..CFArrayGetCount(axes.0))
            .map(|i| CFArrayGetValueAtIndex(axes.0, i))
            .filter(|axis| !axis.is_null())
            .map(|axis| {
                (
                    CFDictionaryGetValue(axis, kCTFontVariationAxisIdentifierKey),
                    CFDictionaryGetValue(axis, kCTFontVariationAxisDefaultValueKey),
                )
            })
            .filter(|(tag, value)| !tag.is_null() && !value.is_null())
            .collect();
        let values = dictionary(&values)?;
        let attributes = dictionary(&[(kCTFontVariationAttribute, values.0)])?;
        Cf::of(CTFontDescriptorCreateWithAttributes(attributes.0))
    }
}

/// Face `index` of a font file at a size.
pub fn font(path: &str, index: usize, size: f64) -> Option<Cf> {
    Source::find(path, index)?.sized(size)
}

/// Whether a font has bitmaps of a few sizes, in colour or not: the engine has CoreText draw such a font as it is at any
/// size, without the smoothing (`frog_mac_font_open` in engine_font.cpp's `loadFont`; Monaco and Courier New are of them).
fn has_bitmaps(font: &Cf) -> bool {
    let counts = |tag: &[u8; 4]| u32_at(&table(font, tag, 8), 4).is_some_and(|count| count > 0);
    [b"CBLC", b"EBLC", b"bloc", b"sbix"].into_iter().any(counts)
}

/// A letter and what goes with it as the face shapes them, placed from the pen: an emoji of several characters, a letter
/// and its marks (`sequences`). Places and advances are in ems.
pub struct Sequence {
    /// Its first character: what a font that does not shape it draws.
    pub first: u32,
    pub glyphs: Vec<u16>,
    pub places: Vec<Pair>,
    pub advance: f32,
}

/// The most sizes a face is kept at.
const MOST_SIZES: usize = 16;

/// A face, and its fonts of the sizes last asked for (the last one last).
pub struct Face {
    source: Source,
    sizes: Vec<(u32, Cf)>,
    colored: bool,
    bitmaps: bool,
    glyphs: isize,
    file: (String, usize),
    /// The characters as the page engine reads them, read the first time CoreText has no glyph for one.
    characters: Option<Option<Box<TrueType<Fractional>>>>,
}

impl Face {
    pub fn open(path: &str, index: usize) -> Option<Face> {
        let source = Source::find(path, index)?;
        let font = source.sized(16.0)?;
        // SAFETY: a live font.
        let (traits, glyphs) = unsafe { (CTFontGetSymbolicTraits(font.0), CTFontGetGlyphCount(font.0)) };
        Some(Face {
            source,
            sizes: Vec::new(),
            colored: traits & COLORED != 0,
            bitmaps: has_bitmaps(&font),
            glyphs,
            file: (path.to_string(), index),
            characters: None,
        })
    }

    pub fn trim(&mut self) {
        if self.sizes.len() > 2 {
            self.sizes.drain(..self.sizes.len() - 2);
        }
        self.sizes.shrink_to_fit();
        self.characters = None;
    }

    /// The glyph of a character CoreText finds none for: the page engine, which set the text, may have found one all the same
    /// (Chalkduster's "Ā", in a table of characters CoreText does not read). 0: the face lacks it.
    fn other_glyph(&mut self, character: u32) -> u16 {
        let (path, index) = &self.file;
        let characters = self.characters.get_or_insert_with(|| super::characters(path, *index));
        let glyph = characters.as_ref().and_then(|font| font.glyph(character)).and_then(|glyph| u16::try_from(glyph).ok());
        glyph.filter(|&glyph| isize::try_from(glyph).is_ok_and(|glyph| glyph < self.glyphs)).unwrap_or(0)
    }

    fn sized(&mut self, size: f32) -> Option<Cf> {
        let bits = size.to_bits();
        if let Some(at) = self.sizes.iter().position(|(own, _)| *own == bits) {
            let last = self.sizes.len() - 1;
            self.sizes[at..].rotate_left(1);
            return self.sizes.get(last).map(|(_, font)| font.clone());
        }
        let font = self.source.sized(f64::from(size))?;
        if self.sizes.len() >= MOST_SIZES {
            self.sizes.remove(0);
        }
        self.sizes.push((bits, font.clone()));
        Some(font)
    }

    pub fn mask(&mut self, codepoint: u32, size: f32, x: f32, smooth: bool) -> Option<Mask> {
        let font = self.sized(size)?;
        let glyph = match glyph_code_point(codepoint) {
            Some(glyph) if isize::try_from(glyph).is_ok_and(|glyph| glyph < self.glyphs) => u16::try_from(glyph).ok()?,
            Some(_) => return None,
            None => match glyph(&font, codepoint) {
                0 => match self.other_glyph(codepoint) {
                    0 if super::shows_nothing(codepoint) => return Some(Mask::empty(self.kind(smooth))),
                    glyph => glyph,
                },
                glyph => glyph,
            },
        };
        self.draw(&font, &[glyph], &[Pair { x: f64::from(x), y: 0.0 }], smooth)
    }

    pub fn sequence(&mut self, sequence: &Sequence, size: f32, x: f32, smooth: bool) -> Option<Mask> {
        let font = self.sized(size)?;
        let em = f64::from(size);
        let at: Vec<Pair> = sequence.places.iter().map(|p| Pair { x: p.x * em + f64::from(x), y: p.y * em }).collect();
        self.draw(&font, &sequence.glyphs, &at, smooth)
    }

    /// What a coverage goes through: the engine's font of bitmaps has no unsmoothed variant.
    fn kind(&self, smooth: bool) -> MaskKind {
        if smooth || self.bitmaps { MaskKind::Smooth } else { MaskKind::Plain }
    }

    /// Glyphs at their places from the pen, drawn as one picture.
    fn draw(&self, font: &Cf, glyphs: &[u16], at: &[Pair], smooth: bool) -> Option<Mask> {
        let kind = self.kind(smooth);
        let Some(area) = Area::around(font, glyphs, at)? else { return Some(Mask::empty(kind)) };
        let mask = |kind, px| Some(Mask { left: area.left, top: area.top, w: area.w as u32, h: area.h as u32, kind, px });
        if self.colored
            && let Some(px) = area.colors(font, glyphs, at)?
        {
            return mask(MaskKind::Color, px);
        }
        mask(kind, area.coverage(font, glyphs, at, smooth && !self.bitmaps)?)
    }
}

/// The pixels glyphs are drawn on.
struct Area {
    left: i32,
    top: i32,
    bottom: i32,
    w: usize,
    h: usize,
}

impl Area {
    /// Those of glyphs, and one more on each side for the antialiasing of their edges. Some(None): nothing to draw; None: too
    /// many pixels.
    #[allow(clippy::option_option)]
    fn around(font: &Cf, glyphs: &[u16], at: &[Pair]) -> Option<Option<Area>> {
        let count = glyphs.len().min(at.len());
        let mut boxes = vec![Box4::default(); count];
        // SAFETY: a live font and two arrays of `count`.
        unsafe { CTFontGetBoundingRectsForGlyphs(font.0, 1, glyphs.as_ptr(), boxes.as_mut_ptr(), count as isize) };
        let (mut low, mut high) = ([f64::MAX; 2], [f64::MIN; 2]);
        for (b, at) in boxes.iter().zip(at).filter(|(b, _)| b.w > 0.0 && b.h > 0.0) {
            low = [low[0].min(b.x + at.x), low[1].min(b.y + at.y)];
            high = [high[0].max(b.x + at.x + b.w), high[1].max(b.y + at.y + b.h)];
        }
        if !(low[0] < high[0] && low[1] < high[1]) {
            return Some(None);
        }
        // (Far within an i32, before the pixel round it is added.)
        let whole = |v: f64| v.clamp(-1e6, 1e6) as i32;
        let (left, right) = (whole(low[0].floor()) - 1, whole(high[0].ceil()) + 1);
        let (bottom, top) = (whole(low[1].floor()) - 1, whole(high[1].ceil()) + 1);
        let (w, h) = (right - left, top - bottom);
        if w > MOST_SIDE || h > MOST_SIDE {
            return None;
        }
        Some(Some(Area { left, top, bottom, w: usize::try_from(w).ok()?, h: usize::try_from(h).ok()? }))
    }

    /// Draws the glyphs into `px`, of `channels` bytes a pixel; `ink`: the grey they are drawn in.
    #[allow(clippy::too_many_arguments)]
    fn draw(
        &self,
        font: &Cf,
        glyphs: &[u16],
        at: &[Pair],
        px: &mut [u8],
        channels: usize,
        smooth: bool,
        info: u32,
        ink: f64,
    ) -> Option<()> {
        if px.len() != self.w * self.h * channels {
            return None;
        }
        // SAFETY: the context draws on `px`, whose length is its rows', and is released before this returns.
        unsafe {
            let space = Cf::of(match (channels, smooth) {
                (4, false) => CGColorSpaceCreateWithName(kCGColorSpaceSRGB),
                (4, true) => CGColorSpaceCreateDeviceRGB(),
                _ => CGColorSpaceCreateDeviceGray(),
            })?;
            let row = self.w * channels;
            let c = Cf::of(CGBitmapContextCreate(px.as_mut_ptr().cast(), self.w, self.h, 8, row, space.0, info))?;
            CGContextSetShouldAntialias(c.0, true);
            CGContextSetAllowsFontSmoothing(c.0, smooth);
            CGContextSetShouldSmoothFonts(c.0, smooth);
            CGContextSetAllowsFontSubpixelPositioning(c.0, true);
            CGContextSetShouldSubpixelPositionFonts(c.0, true);
            // (At the pen asked for, as Skia has it.)
            CGContextSetAllowsFontSubpixelQuantization(c.0, false);
            CGContextSetShouldSubpixelQuantizeFonts(c.0, false);
            CGContextSetInterpolationQuality(c.0, 3);
            CGContextSetGrayFillColor(c.0, ink, 1.0);
            CGContextTranslateCTM(c.0, -f64::from(self.left), -f64::from(self.bottom));
            CTFontDrawGlyphs(font.0, glyphs.as_ptr(), at.as_ptr(), glyphs.len().min(at.len()), c.0);
        }
        Some(())
    }

    /// The glyphs' coverage. Smoothed, they are drawn black on white in RGB, the one way the system smooths them.
    fn coverage(&self, font: &Cf, glyphs: &[u16], at: &[Pair], smooth: bool) -> Option<Vec<u8>> {
        if !smooth {
            let mut px = vec![0u8; self.w * self.h];
            // kCGImageAlphaNone.
            self.draw(font, glyphs, at, &mut px, 1, false, 0, 1.0)?;
            return Some(px);
        }
        let mut px = vec![255u8; self.w * self.h * 4];
        // kCGImageAlphaNoneSkipFirst | kCGBitmapByteOrder32Little.
        self.draw(font, glyphs, at, &mut px, 4, true, 6 | 2 << 12, 0.0)?;
        // (Blue, green and red: a grey, or its subpixels averaged.)
        Some(
            px.as_chunks()
                .0
                .iter()
                .map(|&[b, g, r, _]| (255 - (u32::from(b) + u32::from(g) + u32::from(r) + 1) / 3) as u8)
                .collect(),
        )
    }

    /// The glyphs in their colours, straight; Some(None) when they have none (a digit of the emoji face is an outline).
    #[allow(clippy::option_option)]
    fn colors(&self, font: &Cf, glyphs: &[u16], at: &[Pair]) -> Option<Option<Vec<u8>>> {
        let mut px = vec![0u8; self.w * self.h * 4];
        // kCGImageAlphaPremultipliedLast | kCGBitmapByteOrder32Big.
        self.draw(font, glyphs, at, &mut px, 4, false, 1 | 4 << 12, 0.0)?;
        // A face of layers gives its glyphs outlines too: one is in colours when it is not all in the ink it is drawn with.
        let outlined = || {
            // SAFETY: a live font.
            glyphs
                .iter()
                .all(|&g| unsafe { Cf::of(CTFontCreatePathForGlyph(font.0, g, null())).is_some_and(|p| !CGPathIsEmpty(p.0)) })
        };
        if px.as_chunks().0.iter().all(|&[r, g, b, _]| [r, g, b] == [0; 3]) && outlined() {
            return Some(None);
        }
        for p in px.as_chunks_mut::<4>().0 {
            let a = u32::from(p[3]);
            if a != 0 && a != 255 {
                for v in &mut p[..3] {
                    *v = ((u32::from(*v) * 255 + a / 2) / a).min(255) as u8;
                }
            }
        }
        Some(Some(px))
    }
}
