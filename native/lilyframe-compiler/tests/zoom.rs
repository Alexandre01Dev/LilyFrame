//! CSS zoom (CSS Viewport 1 §5, as Chromium computes it): the lengths of an element are computed in the multiples of
//! its effective zoom, its own times its ancestors'; what it inherits from a parent of another zoom is scaled to its own.

use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::Node;
use lilyframe_compiler::ui::*;

fn page(css: &str, body: &str) -> CompiledPage {
    let html = format!("<!doctype html><html><head><style>body {{ margin: 0 }} {css}</style></head><body>{body}</body></html>");
    compile(&html, CompileOptions { viewport_width: 800.0, viewport_height: 600.0, best_effort: true, ..CompileOptions::default() })
}

fn node<'a>(p: &'a CompiledPage, name: &str) -> &'a Node {
    let id = p.tree.descendants_and_self(p.root.unwrap()).into_iter().find(|&n| p.tree[n].name.as_deref() == Some(name));
    &p.tree[id.unwrap_or_else(|| panic!("no {name}"))]
}

/// The first text leaf under a node.
fn text_of<'a>(p: &'a CompiledPage, name: &str) -> &'a Node {
    let named = p.tree.descendants_and_self(p.root.unwrap()).into_iter().find(|&n| p.tree[n].name.as_deref() == Some(name)).unwrap();
    &p.tree[p.tree.descendants_and_self(named).into_iter().find(|&n| p.tree[n].text.is_some()).expect("a text")]
}

fn px(v: f64) -> UiLength {
    UiLength { unit: UiLengthUnit::Points, reserved: 0, value: v }
}

#[test]
fn lengths_are_computed_in_the_effective_zoom() {
    let p = page(
        ".z { zoom: 2 } .a { width: 100px; height: 1in; margin-left: 10%; padding-top: 2vw; border: thin solid; font-size: medium }\
         .b { zoom: 150%; width: 10px; height: 1em; border-left: 1px solid }",
        "<div class=z><div id=a class=a>x</div><div id=b class=b></div></div><div id=c class=a>x</div>",
    );
    let a = &node(&p, "a").style;
    assert_eq!((a.width, a.height, a.margin.left, a.padding.top), (px(200.0), px(192.0), UiLength::Percent(10.0), px(32.0)));
    assert_eq!((a.border.left, text_of(&p, "a").text_style.font_size), (2.0, 32.0));
    // 2 × 1.5: 30px wide, its font (inherited, 32px in a zoom of 2) 48px; a 3px border floored to device pixels.
    let b = &node(&p, "b").style;
    assert_eq!((b.width, b.height, b.border.left), (px(30.0), px(48.0), 3.0));
    let c = &node(&p, "c").style;
    assert_eq!((c.width, c.border.left, text_of(&p, "c").text_style.font_size), (px(100.0), 1.0, 16.0));
}

#[test]
fn what_is_inherited_is_scaled_to_the_child_s_zoom() {
    let p = page(
        ".p { font-size: 12px; line-height: 12px; letter-spacing: 2px; width: 50px; position: relative; top: 5px }\
         .z { zoom: 2 } .w { width: inherit; top: inherit; position: absolute }",
        "<div class=p><div id=a class=z>x</div><div id=b class='z w'></div></div>",
    );
    let a = &text_of(&p, "a").text_style;
    // (The text's line height in its font's multiples: 24px.)
    assert_eq!((a.font_size, a.line_height, a.letter_spacing), (24.0, 1.0, 4.0));
    let b = &node(&p, "b").style;
    assert_eq!((b.width, b.inset.top), (px(100.0), px(10.0)));
}

#[test]
fn rem_is_the_root_s_font_size_out_of_its_zoom_in_the_element_s() {
    let p = page(":root { font-size: 10px; zoom: 2 } .z { zoom: 2 }", "<div id=a style='width: 1rem'></div><div class=z><div id=b style='width: 1rem; height: 1vw'></div></div>");
    assert_eq!(node(&p, "a").style.width, px(20.0));
    let b = &node(&p, "b").style;
    assert_eq!((b.width, b.height), (px(40.0), px(32.0)));
}

/// In font-size and line-height, `lh` is the parent's line height (CSS Values 4 §6.1.1), in the element's zoom (WPT
/// css-viewport `zoom/relative-units-from-parent`): 1lh under a line height of 2 at 10px is 20px, at any font size of
/// the element's; 2lh under 15px, zoomed twice, 60px.
#[test]
fn lh_in_the_line_height_is_the_parent_s() {
    let p = page(
        ".p { font-size: 10px; line-height: 2 } .q { font-size: 10px; line-height: 15px }\
         .c { font-size: 20px; line-height: 1lh } .z { zoom: 2; font-size: 2em; line-height: 2lh }",
        "<div class=p><div id=a class=c>x</div></div><div class=q><div id=b class=z>x</div></div>",
    );
    let a = &text_of(&p, "a").text_style;
    assert_eq!((a.font_size, a.line_height), (20.0, 1.0));
    let b = &text_of(&p, "b").text_style;
    assert_eq!((b.font_size, b.line_height), (40.0, 1.5));
}

/// A custom property is tokens, not a length: zoomed once, where a property uses it, inherited or not (WPT
/// css-viewport `zoom/custom-property`: `--test: 100px; width: var(--test); zoom: 2` is 200 wide).
#[test]
fn a_custom_property_is_zoomed_where_it_is_used() {
    let p = page(
        ".o { --t: 100px }",
        "<div id=a style='--t: 100px; width: var(--t); zoom: 2'></div><div class=o><div id=b style='--t: inherit; width: var(--t); zoom: 2'></div></div>",
    );
    assert_eq!((node(&p, "a").style.width, node(&p, "b").style.width), (px(200.0), px(200.0)));
    // Registered, a length's computed value is out of the zoom too.
    let p = page(
        "@property --t { syntax: '<length-percentage>'; inherits: false; initial-value: 0px } .o { --t: 100px }",
        "<div id=a style='--t: 100px; width: var(--t); zoom: 2'></div><div class=o><div id=b style='--t: inherit; width: var(--t); zoom: 2'></div></div>",
    );
    assert_eq!((node(&p, "a").style.width, node(&p, "b").style.width), (px(200.0), px(200.0)));
}

#[test]
fn a_static_box_s_insets_are_inherited_in_the_child_s_zoom() {
    let p = page(".p { bottom: 50px } #a { zoom: 2; position: absolute; bottom: inherit }", "<div id=p class=p><div id=a></div></div>");
    assert_eq!((node(&p, "p").style.inset.bottom, node(&p, "a").style.inset.bottom), (UiLength::Auto, px(100.0)));
}

#[test]
fn a_shape_s_lengths_are_zoomed_once() {
    let p = page(
        ".p { font-size: 10px; shape-outside: circle(25px at 5em 10%); shape-margin: 3px; clip-path: inset(1px 2em 3% 4px) }\
         div div { float: left; zoom: 2; width: 10px; height: 10px } #b { shape-outside: inherit; shape-margin: inherit; clip-path: inherit }\
         #c { shape-outside: circle(50px at 10em 10%); shape-margin: 6px; clip-path: inset(2px 4em 3% 8px); zoom: 1; width: 20px; height: 20px }",
        "<div class=p><div id=a class=p></div><div id=b></div><div id=c></div></div>",
    );
    let shape = |name: &str| (node(&p, name).shape.clone(), node(&p, name).clip_path.clone());
    let zoomed = shape("a");
    assert!(zoomed.0.is_some() && zoomed.1.is_some());
    assert_eq!(zoomed, shape("b"));
    assert_eq!(zoomed, shape("c"));
}

#[test]
fn a_broken_image_s_icon_is_zoomed() {
    let p = page("img { zoom: .5 }", "<img src='' alt=none>");
    let icon = node(&p, "#broken-image-icon");
    assert_eq!((icon.style.width, icon.style.height), (px(8.0), px(8.0)));
}

/// A shape inherited by an element of another zoom is in that element's pixels, as if it were its own (Edge 159, probed for
/// `shape-outside`, `shape-margin` and `clip-path`; WPT css-viewport `zoom/shape-outside-inset`. Chromium 152 kept the
/// parent's own pixels).
#[test]
fn an_inherited_shape_is_zoomed_as_its_elements_own() {
    for shape in ["inset(20px 30px 20px 0)", "circle(40px at 30px 50px)", "polygon(0 0, 40px 0, 40px 100px, 0 100px)", "inset(10% 30% 10% 0)"] {
        let p = page(
            &format!(".p {{ shape-outside: {shape}; shape-margin: 10px; clip-path: {shape} }} div div {{ float: left; zoom: 2; width: 100px; height: 100px }} #b {{ shape-outside: inherit; shape-margin: inherit; clip-path: inherit }} #c {{ clip-path: path('M0 0H40V80H0Z') }} #d {{ clip-path: inherit }}"),
            "<div class=p><div id=a class=p></div><div id=b></div></div><div style=\"clip-path: path('M0 0H40V80H0Z')\"><div id=c></div><div id=d></div></div>",
        );
        let shape_of = |name: &str| (node(&p, name).shape.clone(), node(&p, name).clip_path.clone());
        assert!(shape_of("a").0.is_some() && shape_of("a").1.is_some() && shape_of("c").1.is_some(), "{shape}");
        assert_eq!(shape_of("a"), shape_of("b"), "{shape}");
        assert_eq!(shape_of("c").1, shape_of("d").1, "path()");
    }
}
