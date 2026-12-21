//! A picture's natural ratio is of its content box, whatever its box-sizing (CSS Sizing 4 §5.1; measured in Chromium 152
//! on 2026-12-21): sqlite.org's sponsors, `width: 200px; padding: 1ex; box-sizing: border-box`, were 14 px too flat.
use lilyframe_host::view::View;

fn size(view: &View, name: &str) -> (f64, f64) {
    let n = view.page.nodes.iter().position(|n| n.name.as_deref() == Some(name)).unwrap_or_else(|| panic!("#{name}"));
    let b = view.doc.box_of(n).unwrap_or_else(|| panic!("#{name}'s box"));
    (b.width, b.height)
}

#[test]
fn a_border_box_picture_keeps_the_ratio_of_its_content() {
    let dir = std::env::temp_dir().join(format!("lf-picture-ratio-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/images/halves.avif"), dir.join("a.avif")).unwrap(); // (64 x 32)
    std::fs::write(
        dir.join("index.html"),
        "<!doctype html><style>*{box-sizing:border-box}body{margin:0}img,svg,div{display:block;padding:10px}</style>\
         <img id=wide src=a.avif style='width:120px'><img id=high src=a.avif style='height:60px'>\
         <img id=most src=a.avif style='max-width:60px'><img id=own src=a.avif style='width:120px;aspect-ratio:1'>\
         <img id=auto src=a.avif style='width:120px;aspect-ratio:auto 1'>\
         <svg id=svg viewBox='0 0 2 1' style='width:120px'></svg><div id=box style='width:120px;aspect-ratio:2'></div>\
         <div id=both style='width:120px;aspect-ratio:auto 2'></div>",
    )
    .unwrap();
    let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 900.0, None).unwrap();
    std::fs::remove_dir_all(&dir).ok();
    opened.view.resize_viewport(400.0, 900.0);
    opened.view.reflow();
    let of = |name: &str| size(&opened.view, name);
    assert_eq!((of("wide"), of("high"), of("most")), ((120.0, 70.0), (100.0, 60.0), (60.0, 40.0)));
    assert_eq!((of("own"), of("auto"), of("svg")), ((120.0, 120.0), (120.0, 70.0), (120.0, 70.0)));
    assert_eq!((of("box"), of("both")), ((120.0, 60.0), (120.0, 70.0)));
}
