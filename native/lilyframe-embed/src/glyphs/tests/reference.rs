//! Compared with FrogEngine's own code.

use super::super::{fallback, sequences};
use super::*;

/// FrogEngine's engine_font_mac.cpp built as a library of its own, named by GLYPHS_REFERENCE: what this module must
/// answer and draw exactly. (With `ref_open`, `ref_draw` and `ref_cluster` over its C++ functions.)
struct Reference(*mut std::ffi::c_void);

impl Reference {
    fn open() -> Option<Reference> {
        unsafe extern "C" {
            fn dlopen(path: *const std::ffi::c_char, mode: i32) -> *mut std::ffi::c_void;
        }
        let path = std::ffi::CString::new(std::env::var("GLYPHS_REFERENCE").ok()?).ok()?;
        // SAFETY: a NUL-terminated path.
        let library = unsafe { dlopen(path.as_ptr(), 2) };
        assert!(!library.is_null(), "GLYPHS_REFERENCE does not load");
        Some(Reference(library))
    }

    /// # Safety
    /// `F` is the type of the function of that name.
    unsafe fn get<F: Copy>(&self, name: &std::ffi::CStr) -> F {
        unsafe extern "C" {
            fn dlsym(library: *mut std::ffi::c_void, name: *const std::ffi::c_char) -> *mut std::ffi::c_void;
        }
        // SAFETY: a live library; the type is the caller's to know.
        unsafe {
            let found = dlsym(self.0, name.as_ptr());
            assert!(!found.is_null() && size_of::<F>() == size_of::<*mut std::ffi::c_void>(), "{name:?}");
            std::mem::transmute_copy(&found)
        }
    }
}

type OpenFn = unsafe extern "C" fn(*const std::ffi::c_char, i32, f32) -> *mut std::ffi::c_void;
type CloseFn = unsafe extern "C" fn(*mut std::ffi::c_void);
type DrawFn = unsafe extern "C" fn(
    *mut std::ffi::c_void,
    *const u16,
    *const f32,
    *const f32,
    i32,
    i32,
    i32,
    *mut i32,
    *mut u8,
    i32,
) -> i32;

/// Whether the engine has CoreText draw a face as one of bitmaps.
fn has_bitmaps(font: &Sfnt) -> bool {
    [b"CBLC", b"EBLC", b"bloc", b"sbix"].iter().any(|tag| super::super::sfnt::u32_at(font.table(tag), 4).is_some_and(|n| n > 0))
}

#[test]
fn glyphs_are_the_engine_s_to_the_byte() {
    let Some(reference) = Reference::open() else { return };
    // SAFETY: the reference's own functions.
    let (open, close, draw): (OpenFn, CloseFn, DrawFn) =
        unsafe { (reference.get(c"ref_open"), reference.get(c"ref_close"), reference.get(c"ref_draw")) };
    let (mut same, mut colored, mut empty) = (0u32, 0u32, 0u32);
    let mut faces = Faces::new();
    let mut room = vec![0u8; 1 << 24];
    for file in font_files() {
        let Some(data) = outline::read_file(&file) else { continue };
        for index in 0..face_count(&data) {
            let Some(font) = Sfnt::read(Arc::clone(&data), index) else { continue };
            let glyphs = u32::from(super::super::sfnt::u16_at(font.table(b"maxp"), 4).unwrap_or(0));
            let bitmaps = has_bitmaps(&font);
            let face = format!("{file}#{index}");
            let path = std::ffi::CString::new(file.as_str()).unwrap();
            for size in [13.0f32, 16.5, 40.0] {
                // SAFETY: the reference's own functions, on a font it opened and a buffer of the room said.
                let handle = unsafe { open(path.as_ptr(), index as i32, size) };
                assert!(!handle.is_null(), "{face}");
                for i in 0..12u32 {
                    let glyph = (i * i * 37 + 3 * i) % glyphs.max(1);
                    let (quarter, smooth) = ((i % 4) as u8, i % 5 != 4);
                    let mut own = faces.mask(&face, size, 0x10_0000 + glyph, quarter, smooth).unwrap();
                    let mut sides = [0i32; 4];
                    let kind = unsafe {
                        draw(
                            handle,
                            &(glyph as u16),
                            &(f32::from(quarter) * 0.25),
                            &0.0,
                            1,
                            i32::from(bitmaps),
                            i32::from(smooth && !bitmaps),
                            sides.as_mut_ptr(),
                            room.as_mut_ptr(),
                            room.len() as i32,
                        )
                    };
                    assert!(kind >= 0, "{face} {glyph}");
                    let [w, h, left, top] = sides;
                    assert_eq!((own.w as i32, own.h as i32), (w, h), "{face} {glyph} {size}");
                    if w == 0 {
                        empty += 1;
                        continue;
                    }
                    assert_eq!((own.left, own.top), (left, top), "{face} {glyph} {size}");
                    let expected = match kind {
                        1 => MaskKind::Color,
                        _ if bitmaps || smooth => MaskKind::Smooth,
                        _ => MaskKind::Plain,
                    };
                    assert_eq!(own.kind, expected, "{face} {glyph} {size}");
                    let px = std::mem::take(&mut own.px);
                    assert!(px[..] == room[..px.len()], "{face} glyph {glyph} at {size}, quarter {quarter}, smooth {smooth}");
                    same += 1;
                    colored += u32::from(kind == 1);
                }
                // SAFETY: opened above.
                unsafe { close(handle) };
            }
        }
    }
    println!("{same} glyphs the same to the byte ({colored} in colours), {empty} empty ones");
    assert!(same > 1000 && colored > 0);
}


const PIECES: &[&str] = &[
    "Hello ", "déjà", "日本語", "漢字", "かな", "カナ", "한국어", "مرحبا", "سلام ", "שלום", "हिन्दी", "ไทย", "ภาษา", "தமிழ்", "বাংলা", "ქართული", "հայ",
    "αβγ", "Привет", "👨‍👩‍👧‍👦", "👍🏽", "🇫🇷", "1️⃣", "©️", "©", "☺︎", "☺️", "☺", "❤", "❤️", "→", "∑", "≠", "▾", "▸", "⏎", "✓", "★", "①", "㊙", "㊙️", "𝔸", "𝒳",
    "𠮷", "\u{e001}", "\u{f8ff}", "a\u{301}", "ệ", "é", "\u{2011}", "\u{a0}", "\u{200d}", "\u{200b}", "\n", "\t", "\u{ad}", "…", "“”", "€", "₿", "ሰላም",
    "ខ្មែរ", "မြန်မာ", "ລາວ", "བོད", "ᐃᓄᒃ", "ᏣᎳᎩ", "𓀀", "𝄞", "⠿", "■", "⌘", "⌥", "🏴\u{e0067}\u{e0062}\u{e0065}\u{e006e}\u{e0067}\u{e007f}", "🧑🏻‍💻", "👩‍❤️‍💋‍👨", "#️⃣",
    "🫠", "🪿", "\u{1f3fb}", "🇫", "ﷺ", "ﬁ", "Ω", "𝟘", "ʰ", "ꟸ", "꜀", "⁂", "⸺", "〽", "〜", "「", "、", "Ａ", "ｱ", "ㄅ", "ㆠ", "ゟ", "㍿", "㎏", "\u{0}", "\u{7f}", "\u{85}", "\u{fdd0}", "\u{378}",
];

type RunsFn = lilyframe_host::font_fallback::RunsFn;

#[allow(clippy::too_many_arguments)]
fn runs_of(f: RunsFn, text: &[u16], face: &str, families: &str, first: &str, weight: i32, italic: i32, mono: i32, locale: &str) -> (Vec<i32>, String) {
    let c = |s: &str| std::ffi::CString::new(s).unwrap();
    let (face, families, first, locale) = (c(face), c(families), c(first), c(locale));
    let (mut lengths, mut names) = (vec![0i32; text.len().max(1)], vec![0u8; 65536]);
    let count = unsafe {
        f(text.as_ptr(), text.len() as i32, face.as_ptr(), families.as_ptr(), first.as_ptr(), weight, italic, mono, locale.as_ptr(),
            lengths.as_mut_ptr(), names.as_mut_ptr(), names.len() as i32, lengths.len() as i32)
    };
    lengths.truncate(count.max(0) as usize);
    let end = names.iter().position(|b| *b == 0).unwrap();
    (lengths, String::from_utf8_lossy(&names[..end]).into_owned())
}

const FACES: &[(&str, &str)] = &[
    ("/System/Library/Fonts/Supplemental/Arial.ttf", "Arial"),
    ("/System/Library/Fonts/SFNS.ttf", "-apple-system"),
    ("/System/Library/Fonts/Supplemental/Times New Roman.ttf", "Times New Roman"),
    ("/System/Library/Fonts/Hiragino Sans GB.ttc#0", "Hiragino Sans GB"),
    ("/System/Library/Fonts/Menlo.ttc#0", "Menlo"),
    ("/System/Library/Fonts/Apple Color Emoji.ttc", "Apple Color Emoji"),
    ("/System/Library/Fonts/Supplemental/Georgia.ttf", "Georgia"),
    ("/System/Library/Fonts/Helvetica.ttc#0", "Helvetica"),
];

#[test]
fn runs_are_the_engine_s() {
    let Some(reference) = Reference::open() else { return };
    let engine: RunsFn = unsafe { reference.get(c"font_fallback_runs") };
    let mut dice = Dice(0x1234_5678_9abc_def1);
    let (mut texts, mut apart, mut some) = (0, 0, 0);
    let families = ["", "Hiragino Sans\nArial", "Menlo\nCourier New", "Nope\nsans-serif", "Noto Sans Arabic\nPingFang SC\nHelvetica Neue", "serif", "Apple Color Emoji\nGeorgia", "Webdings\nWingdings"];
    let mut check = |text: String, dice: &mut Dice| {
        let units: Vec<u16> = text.encode_utf16().collect();
        let (face, first) = FACES[dice.next(FACES.len())];
        let list = families[dice.next(families.len())];
        let (weight, italic, mono) = ([400, 700, 600, 300][dice.next(4)], dice.next(2) as i32, (dice.next(4) == 0) as i32);
        let locale = ["", "", "ja", "zh-TW", "zh-CN", "ko", "ar"][dice.next(7)];
        let ask = |f| runs_of(f, &units, face, list, first, weight, italic, mono, locale);
        let (a, b) = (ask(fallback::runs), ask(engine));
        texts += 1;
        some += usize::from(a.0.len() > 1);
        if a != b {
            apart += 1;
            if apart < 40 {
                println!("{text:?} {face} {list:?} {weight} {italic} {mono} {locale}\n  own {a:?}\n  eng {b:?}");
            }
        }
    };
    for _ in 0..6000 {
        let text: String = (0..1 + dice.next(8)).map(|_| PIECES[dice.next(PIECES.len())]).collect();
        check(text, &mut dice);
    }
    // Every seventh character of the first planes, eight by eight.
    let all: Vec<char> = (0x20..0x20000u32).step_by(7).filter_map(char::from_u32).collect();
    for part in all.chunks(8) {
        check(part.iter().collect(), &mut dice);
    }
    println!("{texts} texts, {some} in several runs, {apart} apart");
    assert_eq!(apart, 0);
}

type ShapeFn = unsafe extern "C" fn(*const std::ffi::c_char, *const u16, i32, *mut u16) -> i32;
type AdvanceFn = unsafe extern "C" fn(*const std::ffi::c_char, u32, *mut f32) -> i32;
type ClusterFn = unsafe extern "C" fn(*const std::ffi::c_char, u32, *mut u16, *mut f32, *mut f32, f32, i32) -> i32;

#[test]
fn shapes_are_the_engine_s() {
    let Some(reference) = Reference::open() else { return };
    let (engine, sequence, advance, cluster): (ShapeFn, ShapeFn, AdvanceFn, ClusterFn) = unsafe {
        (reference.get(c"font_shape_clusters"), reference.get(c"font_shape_sequence"), reference.get(c"font_cluster_advance"), reference.get(c"ref_cluster"))
    };
    let (open, draw): (OpenFn, DrawFn) = unsafe { (reference.get(c"ref_open"), reference.get(c"ref_draw")) };
    let mut dice = Dice(0x9876_5432_1abc_def1);
    let mut masks = Faces::new();
    let faces: Vec<&str> = FACES.iter().map(|f| f.0).chain([
        "/System/Library/Fonts/Supplemental/Devanagari Sangam MN.ttc#0", "/System/Library/Fonts/ThonburiUI.ttc#0", "/System/Library/Fonts/Supplemental/Zapfino.ttf",
        "/System/Library/Fonts/GeezaPro.ttc#0", "/System/Library/Fonts/Supplemental/Khmer MN.ttc#0", "/System/Library/Fonts/Kohinoor.ttc#0", "/System/Library/Fonts/Supplemental/Tamil MN.ttc#0",
    ]).filter(|f| std::path::Path::new(f.split('#').next().unwrap()).exists()).collect();
    println!("{} faces", faces.len());
    let (mut texts, mut replaced, mut drawn, mut room) = (0, 0, 0, vec![0u8; 1 << 22]);
    for face in &faces {
        let name = std::ffi::CString::new(*face).unwrap();
        let (path, index) = lilyframe_truetype::split_face(face);
        let path = std::ffi::CString::new(path).unwrap();
        let handle = unsafe { open(path.as_ptr(), index as i32, 21.0) };
        let bitmaps = has_bitmaps(&Sfnt::read(outline::read_file(path.to_str().unwrap()).unwrap(), index).unwrap());
        let mut made = std::collections::BTreeSet::new();
        for i in 0..1500 {
            let whole = i % 5 == 0;
            let text: String = (0..1 + dice.next(if whole { 2 } else { 6 })).map(|_| if whole { ["fi", "ffi", "->", "لا", "ff", "क्ष", "Th", "st", "fl", "zz"][dice.next(10)] } else { PIECES[dice.next(PIECES.len())] }).collect();
            let units: Vec<u16> = text.encode_utf16().collect();
            let ask = |f: ShapeFn| {
                let mut out = vec![0u16; units.len()];
                let count = unsafe { f(name.as_ptr(), units.as_ptr(), units.len() as i32, out.as_mut_ptr()) };
                (count, out)
            };
            let (a, b) = if whole { (ask(sequences::shape_sequence), ask(sequence)) } else { (ask(sequences::shape_clusters), ask(engine)) };
            assert_eq!(a, b, "{text:?} in {face}");
            texts += 1;
            replaced += a.0;
            for c in char::decode_utf16(a.1.iter().copied()).flatten().map(u32::from) {
                let ask = |f: AdvanceFn| {
                    let mut em = 0.0;
                    (unsafe { f(name.as_ptr(), c, &mut em) }, em)
                };
                let (a, b) = (ask(sequences::cluster_advance), ask(advance));
                assert!(a.0 == b.0 && (a.1 - b.1).abs() < 1e-6, "{c:x} of {text:?} in {face}: {a:?} {b:?}");
                if a.0 == 1 { made.insert(c); }
            }
        }
        for c in made {
            for quarter in 0..2u8 {
                let (mut glyphs, mut xs, mut ys) = ([0u16; 300], [0f32; 300], [0f32; 300]);
                let count = unsafe { cluster(name.as_ptr(), c, glyphs.as_mut_ptr(), xs.as_mut_ptr(), ys.as_mut_ptr(), 21.0, 300) };
                let own = masks.mask(face, 21.0, c, quarter, true).unwrap();
                if count <= 0 { assert_eq!(own.w, 0); continue; }
                for x in &mut xs { *x += f32::from(quarter) * 0.25; }
                let mut sides = [0i32; 4];
                let kind = unsafe { draw(handle, glyphs.as_ptr(), xs.as_ptr(), ys.as_ptr(), count, i32::from(bitmaps), i32::from(!bitmaps), sides.as_mut_ptr(), room.as_mut_ptr(), room.len() as i32) };
                assert!(kind >= 0);
                assert_eq!((own.w as i32, own.h as i32), (sides[0], sides[1]), "{c:x} in {face}");
                if own.w == 0 { continue; }
                assert_eq!((own.left, own.top), (sides[2], sides[3]));
                assert_eq!(own.kind == MaskKind::Color, kind == 1);
                let far = own.px.iter().zip(&room).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
                assert!(far <= 1, "{c:x} in {face}: {far}");
                drawn += 1;
            }
        }
    }
    println!("{texts} texts, {replaced} clusters replaced, {drawn} drawn the same");
}
