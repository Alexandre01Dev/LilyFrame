//! `getComputedStyle` under `zoom` (CSS Viewport 1 §5): lengths out of the zoom, `zoom` the element's own (Edge 159).

use lilyframe_compiler::compiler::{CompileOptions, compile};
use lilyframe_compiler::html::DOCUMENT;

const STYLE: &str = "position:absolute;left:10px;width:50px;height:20px;min-width:3px;max-height:400px;margin:1px 2px;padding:3px;border:1px solid;\
border-radius:4px;font-size:10px;line-height:15px;letter-spacing:1px;word-spacing:2px;text-indent:3px;outline:2px solid;outline-offset:1px;\
box-shadow:1px 2px 3px red;text-shadow:1px 1px 2px red;columns:2 30px;column-gap:5px;row-gap:6px;column-height:20px;column-rule:1px solid;\
transform:translate(5px,6px) matrix(1,0,0,1,8,9);transform-origin:3px 4px;translate:7px;mask-size:7px 8px;mask-position:2px 3px;perspective:100px;background-position:3px 4px;background-size:5px 6px;\
clip-path:inset(1px);filter:blur(2px);tab-size:10px;scroll-margin:4px;scroll-padding:5px;border-spacing:3px;flex-basis:30px;vertical-align:4px;\
shape-margin:3px;-webkit-text-stroke-width:1px;text-decoration-thickness:2px;text-underline-offset:3px;object-position:3px 4px;\
grid-template-columns:30px 1fr;grid-auto-rows:7px;stroke-width:3px;stroke-dashoffset:2px;border-image-width:3px;offset-distance:5px";

fn told(style: &str, id: &str) -> Vec<(&'static str, String)> {
    let page = format!("<!DOCTYPE html><style>.a{{{STYLE};{style}}}</style><div id=a class=a>x<p id=b style='width:7px'>y</p><p id=c style='zoom:1.5;width:20px;border:1em solid'>z</p></div>");
    let options = CompileOptions { best_effort: true, states: true, keep_compilation: true, viewport_width: 400.0, viewport_height: 300.0, ..CompileOptions::default() };
    let mut page = compile(&page, options);
    let node = page.dom.find_by_id(DOCUMENT, id).unwrap();
    page.resolved_style(node, None, None, None).unwrap()
}

/// A zoom changes no computed value but its own.
#[test]
fn lengths_are_told_out_of_the_zoom() {
    let mut wrong = Vec::new();
    for zoom in [2.0, 0.5, 1.25] {
        for (id, own) in [("a", zoom), ("b", 1.0), ("c", 1.5)] {
            let (plain, zoomed) = (told("", id), told(&format!("zoom:{zoom}"), id));
            for ((name, plain), (_, zoomed)) in plain.iter().zip(&zoomed) {
                if *name == "zoom" {
                    assert_eq!(*zoomed, format!("{own}"));
                } else if plain != zoomed {
                    wrong.push(format!("{zoom} {id} {name}: {zoomed}, not {plain}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// So are the lengths of its box as laid out: 10 px of a box 24 wide with its borders under `zoom: 2`.
#[test]
fn a_box_s_used_lengths_are_told_out_of_the_zoom() {
    use lilyframe_compiler::compiler::UsedBox;
    let options = CompileOptions { best_effort: true, states: true, keep_compilation: true, viewport_width: 400.0, viewport_height: 300.0, ..CompileOptions::default() };
    let mut page = compile("<!DOCTYPE html><div id=a style='zoom:2;position:absolute;border:1px solid;width:auto;margin:auto'>x</div>", options);
    let node = page.dom.find_by_id(DOCUMENT, "a").unwrap();
    let used = UsedBox { size: [24.0, 44.0], margin: [6.0; 4], border: [2.0; 4], insets: Some([20.0, 40.0, 60.0, 80.0]), ..UsedBox::default() };
    let told = page.resolved_style(node, None, Some(&used), None).unwrap();
    let value = |name: &str| told.iter().find(|(n, _)| *n == name).unwrap().1.clone();
    assert_eq!(["width", "height", "margin-left", "left", "top", "transform-origin"].map(value), ["10px", "20px", "3px", "10px", "20px", "6px 11px"]);
}
