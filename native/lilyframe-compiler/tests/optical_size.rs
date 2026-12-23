//! A variable font with an `opsz` axis (Inter, 14 to 32) is drawn at the text's size on that axis, as Chromium sets it
//! (font-optical-sizing: auto), unless the page turns it off; font-variation-settings sets an axis itself and wins.
//! Before, Inter was drawn at opsz 14 at every size: at 16 px its text was about 1 % wider than Edge's.
use lilyframe_compiler::site::{compile_site, desktop_options, face_file, text_width};

/// Inter 4's latin subset with both its axes (wght 100 to 900, opsz 14 to 32), WOFF 2.0, SIL OFL (inter-opsz-LICENSE.txt):
/// Kassina's (natif-repro 1-texte-tardif). The Studio's, as Google Fonts serves it by default, has wght alone.
const INTER_LATIN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/inter-opsz-latin.woff2");

#[test]
fn the_optical_size_follows_the_text_s_size() {
    let folder = std::env::temp_dir().join(format!("lilyframe-optical-size-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::copy(INTER_LATIN, folder.join("var.woff2")).unwrap();
    std::fs::write(
        folder.join("index.html"),
        "<!DOCTYPE html><html><head><style>\n\
         @font-face { font-family: 'Var'; font-weight: 100 900; src: url(var.woff2) format('woff2'); unicode-range: U+0000-00FF; }\n\
         p { font-family: 'Var', serif; }\n\
         </style></head><body><p id=\"a\" style=\"font-size: 14px\">Hamburgefonts</p>\
         <p id=\"b\" style=\"font-size: 16px\">Hamburgefonts</p>\
         <p id=\"c\" style=\"font-size: 16px; font-optical-sizing: none\">Hamburgefonts</p>\
         <p id=\"d\" style=\"font-size: 16px; font-variation-settings: 'opsz' 32\">Hamburgefonts</p>\
         <p id=\"e\" style=\"font-size: 16px; font-variation-settings: 'opsz' calc(2 * 16)\">Hamburgefonts</p></body></html>",
    )
    .unwrap();
    // SAFETY: this test's process alone sets it (its own test binary).
    unsafe { std::env::set_var("LILYFRAME_CACHE", folder.join("cache")) };
    let page = compile_site(&folder.to_string_lossy(), "index.html", desktop_options(800.0, 600.0)).unwrap();
    let face_of = |id: &str| {
        let p = page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).expect(id);
        page.tree.nodes.iter().find(|n| n.parent == Some(p) && n.text.is_some()).and_then(|n| n.text_style.face.clone()).expect("its face")
    };
    let (a, b, c, d) = (face_of("a"), face_of("b"), face_of("c"), face_of("d"));
    // 14 px is the axis' default: the face itself.
    assert_eq!(a, "var");
    assert_eq!(b, "var @wght400-opsz16");
    assert_eq!(c, "var");
    assert_eq!((d.as_str(), face_of("e")), ("var @wght400-opsz32", d.clone()));
    assert!(face_file(&b).is_some_and(|f| f != face_file(&c).unwrap()), "{b}");
    // Narrower as the optical size grows (Inter's display cut is set tighter).
    let w = |f: &str| text_width(f, 16.0, "Hamburgefonts").unwrap();
    assert!(w(&d) < w(&b) && w(&b) < w(&c), "{} {} {}", w(&d), w(&b), w(&c));
    unsafe { std::env::remove_var("LILYFRAME_CACHE") };
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn font_variation_settings_reads_quoted_tags_and_numbers() {
    use lilyframe_compiler::var_instance::variation_settings;
    assert_eq!(variation_settings("'wght' 650, \"opsz\" 20"), vec![(*b"wght", 650.0), (*b"opsz", 20.0)]);
    assert!(variation_settings("normal").is_empty());
    assert!(variation_settings("'wgh' 650").is_empty());
    assert!(variation_settings("wght 650").is_empty());
}
