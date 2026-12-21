//! A background shorthand whose position or size is a math function (svelte.dev's logo:
//! `url(...) no-repeat 0 50% / calc(100% - var(--padding-right)) auto`): it was left out with the functions that are no
//! length, and the logo was drawn at its own size.

use lilyframe_compiler::compiler::{compile, CompileOptions};

fn background(value: &str) -> (String, String) {
    let options = CompileOptions {
        best_effort: true,
        viewport_width: 400.0,
        viewport_height: 300.0,
        resolve_image: Some(std::rc::Rc::new(|url: &str| Some(url.to_string()))),
        ..CompileOptions::default()
    };
    let page = compile(&format!("<!doctype html><style>#a {{ --p: 2rem; background: {value} }}</style><div id=a>x</div>"), options);
    let node = page.tree.nodes.iter().find(|n| n.name.as_deref() == Some("a")).unwrap();
    let image = node.background.as_deref().expect("a background image");
    (image.position.clone(), image.size.clone())
}

#[test]
fn a_shorthand_keeps_its_math() {
    let of = |position: &str, size: &str| (position.to_string(), size.to_string());
    assert_eq!(background("url(a.png) no-repeat 0 50% / calc(100% - var(--p)) auto"), of("0 50%", "calc(100% - 32px) auto"));
    assert_eq!(background("#eee url(a.png) calc(100% - 1rem) center/min(100px, 50%) no-repeat"), of("calc(100% - 16px) center", "min(100px, 50%)"));
    // Colours and pictures are no lengths.
    assert_eq!(background("rgb(1 2 3) linear-gradient(red, blue) 10px 0"), of("10px 0", "auto"));
}
