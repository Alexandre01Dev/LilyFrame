//! The canvas's background (CSS Backgrounds 3 §2.11: the root element's, or the body's when the root's is none; its colour
//! the viewport's, its images the root element's), inline svgs with a view box alone, and math functions in the font
//! shorthand (the C# host's RootBackgroundTests and InlineSvgSizeTests, d3979b61).
use lilyframe_compiler::compiler::{CompileOptions, CompiledPage, compile};
use lilyframe_compiler::node::NodeId;
use lilyframe_compiler::ui::UiLength;

const FILL_MARKER: u32 = 0x0000_0001;

fn page(html: &str) -> CompiledPage {
    compile(html, CompileOptions { best_effort: true, viewport_width: 1000.0, viewport_height: 700.0, ..CompileOptions::default() })
}

fn body(page: &CompiledPage) -> NodeId {
    let root = page.root.unwrap();
    *page.tree[root].children.iter().find(|&&c| page.tree[c].tag.as_deref() == Some("body")).expect("a body")
}

fn named(page: &CompiledPage, id: &str) -> NodeId {
    page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"))
}

#[test]
fn a_body_gradient_without_a_colour_is_the_root_elements_and_the_canvas_has_no_colour() {
    let page = page(
        "<!DOCTYPE html><html><head><style>body { margin: 0; background: linear-gradient(90deg, #d53369, #daae51); }</style></head>\
         <body><p>text</p></body></html>",
    );
    // Not the fill marker of an image taken for a colour: no colour at all.
    assert_eq!(page.viewport.as_ref().unwrap().canvas_rgba, 0);
    let root = page.root.unwrap();
    let background = page.tree[root].background.as_ref().expect("the root's images");
    assert!(background.address.contains("linear-gradient"));
    assert_eq!(page.tree[root].style.rgba, FILL_MARKER);
    assert!(page.tree[body(&page)].background.is_none());
    assert_eq!(page.tree[body(&page)].style.rgba, 0);
}

#[test]
fn a_body_colour_and_image_go_their_ways_and_an_html_background_keeps_the_bodys_own() {
    let both = page(
        "<!DOCTYPE html><html><head><style>body { background: #102030 linear-gradient(#f00, #00f); }</style></head><body></body></html>",
    );
    assert_eq!(both.viewport.as_ref().unwrap().canvas_rgba, 0x102030FF);
    assert!(both.tree[both.root.unwrap()].background.is_some());
    assert!(both.tree[body(&both)].background.is_none());

    let html = page(
        "<!DOCTYPE html><html><head><style>html { background: #eee; } body { background: linear-gradient(#f00, #00f); }</style></head><body></body></html>",
    );
    assert_eq!(html.viewport.as_ref().unwrap().canvas_rgba, 0xEEEEEEFF);
    assert!(html.tree[html.root.unwrap()].background.is_none());
    assert!(html.tree[body(&html)].background.is_some());
}

fn svg(html: &str, id: &str) -> (CompiledPage, NodeId) {
    let page = page(html);
    assert!(!page.elements.iter().any(|e| e.unsupported.iter().any(|u| u == "<svg>")));
    let n = named(&page, id);
    (page, n)
}

#[test]
fn a_view_box_alone_stretches_with_its_ratio_and_no_natural_size() {
    let (page, s) = svg("<!DOCTYPE html><div style=\"width:600px\"><svg id=\"s\" viewBox=\"0 0 100 50\"></svg></div>", "s");
    assert_eq!(page.tree[s].style.width.unit, UiLength::Stretch.unit);
    assert!((page.tree[s].style.aspect_ratio + 2.0).abs() < 1e-6);
    assert_eq!(page.tree[s].natural.as_deref().copied(), Some((0.0, 0.0)));
}

#[test]
fn a_css_size_or_attributes_keep_the_natural_size() {
    let (page, s) = svg("<!DOCTYPE html><svg id=\"s\" viewBox=\"0 0 16 16\" style=\"width: 24px\"></svg>", "s");
    assert_ne!(page.tree[s].style.width.unit, UiLength::Stretch.unit);
    assert_eq!(page.tree[s].natural.as_deref().copied(), Some((300.0, 300.0)));
    let (page, s) = svg("<!DOCTYPE html><svg id=\"s\" width=\"40\" height=\"20\" viewBox=\"0 0 100 50\"></svg>", "s");
    assert_eq!(page.tree[s].natural.as_deref().copied(), Some((40.0, 20.0)));
    let (page, s) = svg("<!DOCTYPE html><svg id=\"s\"></svg>", "s");
    assert_eq!(page.tree[s].natural.as_deref().copied(), Some((300.0, 150.0)));
}

#[test]
fn the_font_shorthand_takes_a_math_function_for_its_size_and_line_height() {
    let page = page(
        "<!DOCTYPE html><html><head><style>:root { --display: \"Segoe UI\", sans-serif; }\
         p { font: 900 clamp(120px, 22vw, 210px)/.85 var(--display); } h1 { font: 700 calc(10px + 1em)/calc(1em + 4px) Arial; }</style></head>\
         <body><p id=\"p\">404</p><h1 id=\"h\">title</h1></body></html>",
    );
    assert!(!page.elements.iter().any(|e| e.unsupported.iter().any(|u| u.starts_with("font:"))));
    let text = |id: &str| {
        let n = named(&page, id);
        let leaf = *page.tree[n].children.iter().find(|&&c| page.tree[c].text.is_some()).expect("its text");
        page.tree[leaf].text_style.clone()
    };
    assert!((text("p").font_size - 210.0).abs() < 1e-3);
    assert!((text("p").line_height - 0.85).abs() < 1e-3);
    // A font size's em is its parent's (16 px): 10 + 16.
    assert!((text("h").font_size - 26.0).abs() < 1e-3);
}
