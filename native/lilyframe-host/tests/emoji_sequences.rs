//! The mobile host asks for the UTF-16 string behind each emoji before rasterizing it.
//! It owns the font choice and marks colour textures with LFH_GLYPH_COLOR.
#[path = "support/lfh.rs"]
mod lfh;
use lilyframe_host::{clusters, draw::{ItemKind, Rect}, ffi::*};
use std::ffi::{c_char, c_void};

fn sequence(cp: char, out: &mut [u16]) -> i32 {
    // SAFETY: the name is terminated and the output is a writable slice.
    unsafe { lfh_emoji_sequence(c"font".as_ptr(), cp as u32, out.as_mut_ptr(), out.len() as u32) }
}

#[test]
fn sequences_are_opt_in_and_keep_character_and_utf16_offsets() {
    std::thread::spawn(|| {
        let mut buf = [0xFFFF; 64];
        assert_eq!(sequence('😀', &mut buf), 0);
        assert_eq!(clusters::shaped("font", "👩🏽‍💻"), "👩🏽‍💻");
        assert_eq!(lfh_enable_emoji_sequences(), LFH_OK);
        for text in ["😀", "👩🏽‍💻", "👨‍👩‍👧‍👦", "🇫🇷", "1️⃣", "#\u{20E3}", "❤️", "☀\u{FE0E}",
                     "🏴\u{E0067}\u{E0062}\u{E0065}\u{E006E}\u{E0067}\u{E007F}"] {
            let shaped = clusters::shaped("font", text);
            assert_eq!(shaped.chars().count(), text.chars().count());
            let n = text.encode_utf16().count();
            assert_eq!(shaped.encode_utf16().count(), n);
            let mut chars = shaped.chars();
            let first = chars.next().unwrap();
            assert_eq!(clusters::advance("font", first as u32, 24.0), Some(24.0));
            buf.fill(0xFFFF);
            assert_eq!(sequence(first, &mut buf[..n-1]), n as i32);
            assert_eq!(buf, [0xFFFF; 64]);
            assert_eq!(sequence(first, &mut buf), n as i32);
            assert_eq!(String::from_utf16(&buf[..n]).unwrap(), text);
            for c in chars {
                assert!(clusters::continues("font", c));
                assert_eq!(sequence(c, &mut buf), -1);
            }
            assert_eq!(lfh_enable_emoji_sequences(), LFH_OK);
            assert_eq!(clusters::shaped("font", text), shaped);
        }
        for c in "A#*123♥©\u{200D}".chars() {
            assert_eq!(sequence(c, &mut buf), 0);
        }
        let pair = clusters::shaped("font", "🇫🇷🇧🇪");
        assert_eq!(pair, clusters::shaped("font", "🇫🇷") + &clusters::shaped("font", "🇧🇪"));
        let long = "😀\u{200D}".repeat(22) + "😀";
        assert_eq!(clusters::shaped("font", &long), long);
        assert_eq!(clusters::shaped("font", "A\u{200D}B"), "A\u{200D}B");
        let other = clusters::shaped("icons", "🇫🇷").chars().next().unwrap();
        assert_eq!(sequence(other, &mut buf), 0);
        std::thread::spawn(|| assert_eq!(sequence('😀', &mut []), 0)).join().unwrap();
    }).join().unwrap();
}

#[test]
fn exhaustion_cannot_reassign_a_cached_glyph() {
    std::thread::spawn(|| {
        assert_eq!(lfh_enable_emoji_sequences(), LFH_OK);
        let seq = |i: u32| format!("🏴{}{}{}\u{E007F}", '\u{E0067}',
            char::from_u32(0xE0020 + i / 80).unwrap(), char::from_u32(0xE0020 + i % 80).unwrap());
        let first = clusters::shaped("font", &seq(0)).chars().next().unwrap();
        for i in 1..4096 {
            assert_ne!(clusters::shaped("font", &seq(i)), seq(i));
        }
        assert_eq!(clusters::shaped("font", &seq(4096)), seq(4096));
        let mut buf = [0; 64];
        let n = sequence(first, &mut buf);
        assert_eq!(String::from_utf16(&buf[..n as usize]).unwrap(), seq(0));
    }).join().unwrap();
}

unsafe extern "C" fn glyph(ctx: *mut c_void, file: *const c_char, size: f32, cp: u32, _: u32, out: *mut LfhGlyphVariant) -> i32 {
    let mut buf = [0; 64];
    // SAFETY: the callback borrows the face name for the call, the slice holds 64 units.
    let n = unsafe { lfh_emoji_sequence(file, cp, buf.as_mut_ptr(), 64) };
    if !(0..=64).contains(&n) {
        return 0;
    }
    let (texture, flags) = if n > 0 {
        // SAFETY: the test lends its vector exclusively during the render.
        let seen = unsafe { &mut *ctx.cast::<Vec<String>>() };
        let text = String::from_utf16_lossy(&buf[..n as usize]);
        let flags = if text.contains('\u{FE0E}') { 0 } else { LFH_GLYPH_COLOR };
        seen.push(text);
        (seen.len() as u32 + 1, flags)
    } else {
        (1, 0)
    };
    // SAFETY: the core provides a writable variant for this glyph.
    unsafe {
        *out = LfhGlyphVariant { flags, glyph: LfhGlyph {
            texture, width: size, height: size, bearing_x: 0.0, bearing_y: size * 0.8, uv: Rect::new(0.0, 0.0, 1.0, 1.0)
        }};
    }
    1
}

#[test]
fn page_text_reaches_the_host_as_whole_sequences_and_colour_is_not_tinted() {
    if !lfh::fonts() {
        return;
    }
    assert_eq!(lfh_enable_emoji_sequences(), LFH_OK);
    let html = "<!doctype html><meta charset=utf-8><body style='margin:0;color:#14283c;font-size:24px'>A😀👩🏽‍💻🇫🇷1️⃣❤️☀\u{FE0E}</body>";
    let dir = lfh::site("emoji-sequences", &[("index.html", html)]);
    let view = lfh::open(&dir, "index.html", None, "");
    let mut host = LfhHost::new();
    let mut seen: Vec<String> = Vec::new();
    host.glyph_variant = Some(glyph);
    host.context = (&mut seen as *mut Vec<String>).cast();
    for _ in 0..2 {
        let mut frame = LfhFrame::default();
        // SAFETY: the live host and view own their data until the next render.
        assert_eq!(unsafe { lfh_view_render(view, &host, 0.0, 0.0, 400.0, 300.0, 2.0, &mut frame) }, LFH_OK);
        assert!(!frame.items.is_null());
        let items = unsafe { std::slice::from_raw_parts(frame.items, frame.item_count as usize) };
        let images: Vec<_> = items.iter().filter(|item| item.kind == ItemKind::Image).collect();
        assert_eq!(seen, ["😀", "👩🏽‍💻", "🇫🇷", "1️⃣", "❤️", "☀\u{FE0E}"]);
        assert_eq!(images.len(), 5);
        assert!(images.iter().all(|i| i.rgba == 0xFFFF_FFFF));
        assert_eq!(items.iter().filter(|i| i.kind == ItemKind::Glyph && i.rgba == 0x14283CFF).count(), 2);
        // The mobile host changed its typeface. New rasterizations must still see the same sequences.
        assert_eq!(unsafe { lfh_view_forget_glyphs(view) }, LFH_OK);
        seen.clear();
    }
    lfh::destroy(view);
    std::fs::remove_dir_all(dir).unwrap();
}
