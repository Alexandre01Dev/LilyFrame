//! A float's `shape-outside`, `shape-margin` and corners (CSS Shapes 1 §3), as the core reads them: `<box> <margin>
//! <kind> <numbers>` (lilyframe-ui's `flex/pass/shape.rs`), what Chromium 152 takes and leaves.
use lilyframe_compiler::compiler::{compile, CompileOptions};

/// The shape a float of this style is given.
fn shape(style: &str) -> Option<String> {
    let page = compile(
        &format!("<!DOCTYPE html><html><body><div id=\"a\" style=\"float: left; font-size: 10px; {style}\"></div></body></html>"),
        CompileOptions { viewport_width: 1000.0, viewport_height: 800.0, best_effort: true, ..CompileOptions::default() },
    );
    let float = page.tree.nodes.iter().find(|n| n.name.as_deref() == Some("a")).expect("the float");
    float.shape.as_deref().map(str::to_string)
}

#[test]
fn a_float_is_given_its_shape() {
    for (style, text) in [
        ("shape-outside: circle(20px)", "m 0 0 o 20 0 0 50 0 50"),
        ("shape-outside: circle() border-box", "b 0 0 o 0 -1 0 50 0 50"),
        ("shape-outside: padding-box circle(farthest-side at 1em 25%)", "p 0 0 o 0 -2 10 0 0 25"),
        ("shape-outside: ellipse(10% 2em at left 5px top 6px)", "m 0 0 e 0 10 20 0 5 0 6 0"),
        ("shape-outside: polygon(0 0, 100% 0, 50% calc(100% - 10px)); shape-margin: 1em", "m 10 0 p 0 0 0 0 0 100 0 0 0 50 -10 100"),
        ("shape-outside: PATH('M 1 2 L 30 0 l 0 40 z'); shape-margin: 5%", "m 0 5 p 1 0 2 0 30 0 0 0 30 0 40 0 1 0 2 0"),
        ("shape-outside: content-box; border-radius: 3px 10% / 4px", "c 0 0 k 3 0 0 10 3 0 0 10 4 0 4 0 4 0 4 0"),
    ] {
        assert_eq!(shape(style).as_deref(), Some(text), "{style}");
    }
    // Each corner's radii apart, the horizontal ones first.
    let inset = shape("shape-outside: inset(1px 2px 3px 4px round 5px 6px / 7px)").unwrap();
    assert_eq!(inset, "m 0 0 i 1 0 2 0 3 0 4 0 5 0 6 0 5 0 6 0 7 0 7 0 7 0 7 0");
}

#[test]
fn a_box_without_a_float_or_a_shape_has_none() {
    for style in [
        "",
        "shape-outside: none",
        "shape-margin: 10px",
        "shape-outside: circle(); float: none",
        "shape-outside: circle(); position: absolute",
        "shape-outside: circle(); shape-outside: initial",
        // An image nothing reads here: they keep to the margin box.
        "shape-outside: circle(); shape-outside: url(a.png)",
    ] {
        assert_eq!(shape(style), None, "{style}");
    }
}

/// An image's rows, asked with its threshold: over the content box for an image's own element, of the image's size
/// otherwise; the margin box for a picture the page may not read.
#[test]
fn an_image_shape_is_what_it_covers() {
    let shape = |tag: &str, style: &str| {
        let rows: lilyframe_compiler::compiler::ImageRowsFn = std::rc::Rc::new(|address, threshold| {
            let rows = std::rc::Rc::from([[0.0, threshold as f32], [1.0, 0.0]]);
            (address == "a.png").then(|| lilyframe_compiler::clip_path::ImageRows { size: (20.0, 10.0), rows })
        });
        let page = compile(
            &format!("<!DOCTYPE html><html><body><{tag} id=\"a\" style=\"float: left; {style}\"></body></html>"),
            CompileOptions { best_effort: true, image_rows: Some(rows), image_size: Some(std::rc::Rc::new(|_| Some((20.0, 10.0)))), ..CompileOptions::default() },
        );
        page.tree.nodes.iter().find(|n| n.name.as_deref() == Some("a")).expect("the float").shape.as_deref().map(str::to_string)
    };
    let image = "shape-outside: url(a.png); shape-margin: 3px";
    assert_eq!(shape("div", image).as_deref(), Some("c 3 0 n 20 10 0 0 1 0"));
    assert_eq!(shape("div", &format!("{image}; shape-image-threshold: 0.5; zoom: 2")).as_deref(), Some("c 6 0 n 40 20 0 0.5 1 0"));
    assert_eq!(shape("div", &format!("{image}; shape-image-threshold: 25%")).as_deref(), Some("c 3 0 n 20 10 0 0.25 1 0"));
    assert_eq!(shape("img src=\"a.png\"", &format!("{image}; shape-image-threshold: 7")).as_deref(), Some("c 3 0 r 0 1 1 0"));
    assert_eq!(shape("img src=\"a.png\"", &format!("{image}; object-fit: cover")), None);
    assert_eq!(shape("div", "shape-outside: url(b.png)"), None);
}

/// A value that is not one leaves the declaration before it.
#[test]
fn an_invalid_shape_is_dropped() {
    for value in ["circle(auto)", "circle(-5px)", "circle(50px, 50px)", "circle(farthest-corner)", "ellipse(10px)", "fill-box", "circle() circle()", "border-box content-box", "5px"] {
        assert_eq!(shape(&format!("shape-outside: border-box; shape-outside: {value}")).as_deref(), Some("b 0 0 k 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0"), "{value}");
    }
    assert_eq!(shape("shape-outside: circle(1px); shape-margin: 4px; shape-margin: -1px").as_deref(), Some("m 4 0 o 1 0 0 50 0 50"));
}
