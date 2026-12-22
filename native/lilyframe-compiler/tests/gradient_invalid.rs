//! A gradient CSS refuses draws nothing: its declaration is dropped, or unset when a variable was put in it (invalid at
//! computed-value time). What is valid and cannot be drawn keeps its grey box.

use lilyframe_compiler::compiler::{compile, CompileOptions};

const GREY: u32 = 0x5A5A5AFF;

/// The fill of an element with these declarations, and its background images' addresses, the top one first.
fn background(declarations: &str) -> (u32, Vec<String>) {
    let options = CompileOptions {
        best_effort: true,
        viewport_width: 400.0,
        viewport_height: 300.0,
        resolve_image: Some(std::rc::Rc::new(|url: &str| Some(url.to_string()))),
        ..CompileOptions::default()
    };
    let page = compile(&format!("<!doctype html><style>#a {{ width: 50px; height: 20px; {declarations} }}</style><div><div id=a></div></div>"), options);
    let node = page.tree.nodes.iter().find(|n| n.name.as_deref() == Some("a")).unwrap();
    let (mut addresses, mut image) = (Vec::new(), node.background.as_deref());
    while let Some(one) = image {
        addresses.push(one.address.clone());
        image = one.under.as_deref();
    }
    (node.style.rgba, addresses)
}

#[test]
fn an_invalid_gradient_is_dropped_and_what_was_before_it_stays() {
    assert_eq!(background("background-image: linear-gradient(nonsense 1px, transparent 1px)"), (0, vec![]));
    assert_eq!(background("background: linear-gradient(left, red, blue)"), (0, vec![]));
    assert_eq!(background("background-image: url(a.png); background-image: linear-gradient(red 50, blue)").1, ["a.png"]);
    // The whole shorthand, its colour with it.
    assert_eq!(background("background: #123456; background: red linear-gradient(red,, blue)"), (0x123456FF, vec![]));
    // One layer refused, and so is the list.
    assert_eq!(background("background-image: url(a.png), linear-gradient(red 50, blue)"), (0, vec![]));
}

#[test]
fn a_variable_that_makes_it_invalid_unsets_it() {
    // (VS Code's connected tab, its accent empty.)
    assert_eq!(background("--a: ; background-image: linear-gradient(var(--a) 1px, transparent 1px)"), (0, vec![]));
    assert_eq!(background("--a: ; background-image: url(a.png); background-image: linear-gradient(var(--a) 1px, transparent 1px)"), (0, vec![]));
    assert_eq!(background("background-image: linear-gradient(var(--none) 1px, transparent 1px)"), (0, vec![]));
    assert_eq!(background("--a: ; background: #123456; background: red linear-gradient(var(--a), blue)"), (0, vec![]));
}

#[test]
fn a_valid_one_is_drawn_or_grey() {
    for value in ["linear-gradient(red 1px, transparent 1px)", "linear-gradient(rgba(0,0,0,.5)10%,red)", "radial-gradient(1px, transparent 1px)", "-webkit-linear-gradient(left, red, blue)"] {
        let (rgba, addresses) = background(&format!("background-image: {value}"));
        assert!(rgba != GREY && addresses.len() == 1, "{value}: {rgba:08x} {addresses:?}");
    }
    assert_eq!(background("background-image: linear-gradient(contrast-color(red), blue)"), (GREY, vec![]));
}
