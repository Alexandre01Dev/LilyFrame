//! The screen's scale is the process's (`set_screen_scale`), so this binary has one test: a page's lines are measured for
//! the screen it is shown on, and again when the window goes to one of another scale.
#![cfg(target_os = "macos")]

/// Arial at 13 px has an ascent of 11.77 px, a descent of 2.75 and a gap of 0.43: 12 + 3 + 0 on a screen of one pixel a
/// CSS pixel; twice as many pixels on a Retina one, 24 + 6 + 1 of them, 15.5.
#[test]
fn a_page_is_laid_out_again_for_a_screen_of_another_scale() {
    const ARIAL: &str = "/System/Library/Fonts/Supplemental/Arial.ttf";
    let Some(font) = std::fs::read(ARIAL).ok().and_then(|f| lilyframe_host::truetype::TrueType::parse(&f)) else { return };
    let height = |view: &mut lilyframe_host::view::View| {
        let n = view.page.nodes.iter().position(|n| n.name.as_deref() == Some("p")).expect("#p");
        view.reflow();
        view.doc.box_of(n).expect("its box").height
    };
    let dir = std::env::temp_dir().join(format!("lf-screen-scale-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), "<!doctype html><style>body { margin: 0; font: 13px Arial }</style><p id=\"p\" style=\"margin: 0\">Text</p><style>#q { width: 10px } @media (min-resolution: 1.5dppx) { #q { width: 20px } }</style><div id=q>q</div>").unwrap();
    let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap();
    std::fs::remove_dir_all(&dir).ok();
    let view = &mut opened.view;
    let width = |view: &lilyframe_host::view::View| {
        let n = view.page.nodes.iter().position(|n| n.name.as_deref() == Some("q")).expect("#q");
        view.doc.box_of(n).expect("its box").width
    };
    let sum = |(a, d, g): (f64, f64, f64)| a + d + g;
    view.resize_viewport(400.0, 300.0);
    let one = height(view);
    assert_eq!((one, width(view)), (sum(font.line_metrics(13.0)), 10.0));
    lilyframe_host::set_screen_scale(2.0);
    view.resize_viewport(400.0, 300.0);
    let two = height(view);
    // (Its `resolution` queries too.)
    assert_eq!((two, width(view)), (sum(font.line_metrics(13.0)), 20.0));
    assert_eq!((one, two), (15.0, 15.5));
    lilyframe_host::set_screen_scale(1.0);
    view.resize_viewport(400.0, 300.0);
    assert_eq!((height(view), width(view)), (one, 10.0), "back on the first screen");
}
