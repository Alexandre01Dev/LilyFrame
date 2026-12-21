//! What a family of one regular web font lacks, a browser makes (CSS Fonts 4 §2.8): its bold is its regular thickened,
//! its italic leaned, with the same advances, unless `font-synthesis` says not to. Before, a heading in such a font was
//! no bolder than its text and an `<em>` in it was drawn in the standard font.
use lilyframe_compiler::site::{compile_site, desktop_options, face_file, text_width};
use lilyframe_compiler::var_instance::{instance, synthesized};

/// Inter's latin subset (wght 100 to 900), WOFF 2.0: instanced here into one static regular file.
const INTER_LATIN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../studio/src/polices/UcC73FwrK3iLTeHuS_nVMrMxCp50SjIa1ZL7.woff2");

fn regular() -> Vec<u8> {
    instance(&lilyframe_compiler::woff2::to_sfnt(&std::fs::read(INTER_LATIN).unwrap()).unwrap(), 400.0).unwrap()
}

/// A glyph's bounds as its header has them (long offsets, as `synthesized` and `instance` write them).
fn bounds(sfnt: &[u8], glyph: usize) -> [i16; 4] {
    let word = |at: usize| u16::from_be_bytes([sfnt[at], sfnt[at + 1]]);
    let long = |at: usize| u32::from_be_bytes(sfnt[at..at + 4].try_into().unwrap()) as usize;
    let table = |tag: &[u8]| (0..word(4) as usize).map(|i| 12 + 16 * i).find(|&at| &sfnt[at..at + 4] == tag).map(|at| long(at + 8)).unwrap();
    let at = table(b"glyf") + long(table(b"loca") + 4 * glyph);
    [2, 4, 6, 8].map(|i| word(at + i) as i16)
}

#[test]
fn a_made_bold_is_thicker_on_every_side_and_a_made_italic_leans() {
    let font = regular();
    let glyph = lilyframe_compiler::truetype::TrueType::parse(&font).unwrap().glyph(u32::from(b'H')).unwrap() as usize;
    let (plain, bold, italic) = (bounds(&font, glyph), bounds(&synthesized(&font, true, false).unwrap(), glyph), bounds(&synthesized(&font, false, true).unwrap(), glyph));
    // Inter has 2048 units an em: a fiftieth of it, or so, on each side.
    let by = plain[0] - bold[0];
    assert!((30..50).contains(&by), "{by}");
    assert_eq!(bold, [plain[0] - by, plain[1] - by, plain[2] + by, plain[3] + by]);
    // Its foot stands where it was, its head a quarter of its height further.
    assert_eq!((italic[0], italic[1], italic[3]), (plain[0], plain[1], plain[3]));
    assert!((f64::from(italic[2] - plain[2]) - f64::from(plain[3]) / 4.0).abs() <= 1.0, "{italic:?} {plain:?}");
}

#[test]
fn a_family_of_one_file_has_a_bold_and_an_italic() {
    let folder = std::env::temp_dir().join(format!("lilyframe-synthetic-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("one.ttf"), regular()).unwrap();
    std::fs::write(
        folder.join("index.html"),
        "<!DOCTYPE html><html><head><style>@font-face { font-family: One; src: url(one.ttf) }\
         @font-face { font-family: Wide; font-weight: 100 900; src: url(one.ttf) } p { font: 20px One, serif }\
         </style></head><body><p id=\"plain\">Text</p><p id=\"medium\" style=\"font-weight: 500\">Text</p>\
         <p id=\"bold\" style=\"font-weight: 600\">Text</p><p id=\"italic\" style=\"font-style: italic\">Text</p>\
         <p id=\"both\" style=\"font-weight: 700; font-style: italic\">Text</p>\
         <p id=\"wide\" style=\"font-family: Wide; font-weight: 700\">Text</p>\
         <div style=\"font-synthesis: none\"><p id=\"none\" style=\"font-weight: 700; font-style: italic\">Text</p>\
         <p id=\"again\" style=\"font-weight: 700; font-style: italic; font-synthesis: style\">Text</p>\
         <p id=\"initial\" style=\"font-weight: 700; font-synthesis: initial\">Text</p></div></body></html>",
    )
    .unwrap();
    // SAFETY: this test's process alone sets it (its own test binary).
    unsafe { std::env::set_var("LILYFRAME_CACHE", folder.join("cache")) };
    let page = compile_site(&folder.to_string_lossy(), "index.html", desktop_options(800.0, 600.0)).unwrap();
    let face_of = |id: &str| {
        let p = page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).expect(id);
        page.tree.nodes.iter().find(|n| n.parent == Some(p) && n.text.is_some()).and_then(|n| n.text_style.face.clone()).expect("its face")
    };
    for (id, face) in [
        ("plain", "one"),
        ("medium", "one"),
        ("bold", "one +bold"),
        ("italic", "one +italic"),
        ("both", "one +bold italic"),
        ("wide", "wide bold"),
        ("none", "one"),
        ("again", "one +italic"),
        ("initial", "one +bold"),
    ] {
        assert_eq!(face_of(id), face, "{id}");
    }
    let made = std::fs::read(face_file("one +bold").unwrap()).unwrap();
    assert!(made != std::fs::read(folder.join("one.ttf")).unwrap());
    // As wide as the regular one: a browser thickens the outlines only.
    assert_eq!(text_width("one +bold italic", 20.0, "Hamburgefonts"), text_width("one", 20.0, "Hamburgefonts"));
    let _ = std::fs::remove_dir_all(&folder);
}
