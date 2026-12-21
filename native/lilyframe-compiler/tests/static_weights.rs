//! A family of one font file a weight (`font-weight: 300`, `400`, `500`, `700`, each its own file) draws each weight in
//! its own file, and a weight it lacks in the nearest one CSS Fonts 4 §5.2 names. Before, its files were its regular or
//! its bold face, the last declared of each: 300 and 400 were drawn at 500.
use lilyframe_compiler::site::{compile_site, desktop_options, face_file};

/// Inter's latin subset (wght 100 to 900), WOFF 2.0: instanced here into the static files the page names.
const INTER_LATIN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../studio/src/polices/UcC73FwrK3iLTeHuS_nVMrMxCp50SjIa1ZL7.woff2");

#[test]
fn each_weight_is_drawn_in_its_own_file() {
    let folder = std::env::temp_dir().join(format!("lilyframe-static-weights-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let inter = lilyframe_compiler::woff2::to_sfnt(&std::fs::read(INTER_LATIN).unwrap()).unwrap();
    for weight in [300, 400, 500, 700] {
        std::fs::write(folder.join(format!("w{weight}.ttf")), lilyframe_compiler::var_instance::instance(&inter, f64::from(weight)).unwrap()).unwrap();
    }
    let rules: String = [300, 400, 500, 700].map(|w| format!("@font-face {{ font-family: Some; font-weight: {w}; src: url(w{w}.ttf) }}")).concat();
    let texts: String = [200, 300, 400, 450, 500, 600, 700, 900].map(|w| format!("<p id=\"w{w}\" style=\"font-weight: {w}\">Text</p>")).concat();
    std::fs::write(
        folder.join("index.html"),
        format!(
            "<!DOCTYPE html><html><head><style>{rules} @font-face {{ font-family: 'Some Light'; src: url(w700.ttf) }}\
             @font-face {{ font-family: Wide; font-weight: 100 900; src: url(w400.ttf) }} p {{ font-family: Some, serif }}</style></head>\
             <body>{texts}<p id=\"wide\" style=\"font: 700 16px Wide\">Text</p><p id=\"named\" style=\"font: 16px Some Light, serif\">Text</p></body></html>"
        ),
    )
    .unwrap();
    // SAFETY: this test's process alone sets it (its own test binary).
    unsafe { std::env::set_var("LILYFRAME_CACHE", folder.join("cache")) };
    let page = compile_site(&folder.to_string_lossy(), "index.html", desktop_options(800.0, 600.0)).unwrap();
    let file_of = |id: &str| {
        let p = page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).expect(id);
        let face = page.tree.nodes.iter().find(|n| n.parent == Some(p) && n.text.is_some()).and_then(|n| n.text_style.face.clone()).expect("its face");
        let file = face_file(&face).unwrap_or_else(|| panic!("{face} has a file"));
        std::path::Path::new(&file).file_name().unwrap().to_string_lossy().into_owned()
    };
    for (id, file) in [("w200", "w300"), ("w300", "w300"), ("w400", "w400"), ("w450", "w500"), ("w500", "w500"), ("w600", "w700"), ("w700", "w700"), ("w900", "w700"), ("wide", "w400")] {
        assert_eq!(file_of(id), format!("{file}.ttf"), "{id}");
    }
    // A family named as another's light face would be: each its own file.
    assert_eq!(file_of("named"), "w700.ttf");
    let _ = std::fs::remove_dir_all(&folder);
}
