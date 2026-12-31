//! A registered custom property that is a colour (`@property`) and says one for each colour scheme: `light-dark()`, a system
//! colour. It is computed where it is declared, with that element's scheme, and again when the scheme changes; what inherits it
//! has that colour. The values are those of Chromium 152 and of Safari's engine (macOS 27), 31 December 2026, but for
//! `color-mix()`, which both write as `color(srgb …)`.

use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::html::ElementId;
use lilyframe_compiler::node::NodeId;

const CSS: &str = "
@property --a { syntax: '<color>'; inherits: true; initial-value: rgb(1, 2, 3) }
@property --b { syntax: '<color>'; inherits: false; initial-value: rgb(1, 2, 3) }
@property --c { syntax: '<color>#'; inherits: true; initial-value: rgb(1, 2, 3) }
@property --s { syntax: '<color>'; inherits: true; initial-value: rgb(1, 2, 3) }
@property --w { syntax: '<custom-ident>'; inherits: true; initial-value: none }
:root { color-scheme: dark; --a: light-dark(rgb(250, 210, 90), rgb(20, 33, 63)); --c: light-dark(red, blue), light-dark(#fff, rgb(0, 0, 0)); --s: canvastext; --w: canvas }
:root:has(#lamp:checked) { color-scheme: light }
div { background: var(--a); height: 10px }
#b { --b: light-dark(lime, purple); background: var(--b) }
#s { background: var(--s) }
#own { color-scheme: light }
#mine { color-scheme: light; --a: light-dark(red, blue) }
#mix { --a: color-mix(in srgb, light-dark(white, black) 50%, red) }";

fn page(css: &str, body: &str) -> CompiledPage {
    let html = format!("<!doctype html><meta charset=utf-8><style>{css}</style><body>{body}");
    let mut p = compile(&html, CompileOptions { viewport_width: 800.0, viewport_height: 600.0, states: true, best_effort: true, keep_compilation: true, ..Default::default() });
    p.set_restructures(true);
    p
}

fn named(p: &CompiledPage, name: &str) -> (ElementId, NodeId) {
    let node = p.tree.descendants_and_self(p.root.expect("a page")).into_iter().find(|&n| p.tree[n].name.as_deref() == Some(name)).expect("its box");
    (p.element_of_node(node).expect("its element"), node)
}

fn fill(p: &mut CompiledPage, name: &str) -> String {
    let (element, _) = named(p, name);
    p.resolved_style(element, None, None, Some("background-color")).and_then(|mut all| all.pop()).expect("a colour").1
}

#[test]
fn a_registered_colour_is_that_of_its_elements_scheme_and_follows_it() {
    let boxes = "<input type=checkbox id=lamp><div id=t></div><div id=b></div><div id=s></div><div id=own></div><div id=mine></div><div id=mix></div>";
    let mut p = page(CSS, boxes);
    let names = ["t", "b", "s", "own", "mine", "mix"];
    let dark = ["rgb(20, 33, 63)", "rgb(128, 0, 128)", "rgb(255, 255, 255)", "rgb(20, 33, 63)", "rgb(255, 0, 0)", "rgb(128, 0, 0)"];
    let light = ["rgb(250, 210, 90)", "rgb(0, 255, 0)", "rgb(0, 0, 0)", "rgb(250, 210, 90)", "rgb(255, 0, 0)", "rgb(255, 128, 128)"];
    let (inside, _) = named(&p, "t");
    let lamp = p.dom.find_by_id(lilyframe_compiler::html::DOCUMENT, "lamp").expect("the box to tick");
    let list = |p: &mut CompiledPage, name: &str| p.resolved_custom(inside, None, name).unwrap_or_default();
    for turn in 0..2 {
        assert_eq!(names.map(|n| fill(&mut p, n)), dark, "in the dark, time {turn}");
        assert_eq!(list(&mut p, "--c"), "rgb(0, 0, 255), rgb(0, 0, 0)");
        assert_eq!(list(&mut p, "--w"), "canvas", "a word that is no colour is left");
        p.restyle_attributes(&[(lamp, "checked".into(), Some(String::new()))]).expect("in place");
        assert_eq!(names.map(|n| fill(&mut p, n)), light, "in the light, time {turn}");
        assert_eq!(list(&mut p, "--c"), "rgb(255, 0, 0), rgb(255, 255, 255)");
        p.restyle_attributes(&[(lamp, "checked".into(), None)]).expect("in place");
    }
}

#[test]
fn a_keyframe_s_registered_colour_is_that_of_the_scheme_too() {
    let css = "@property --a { syntax: '<color>'; inherits: false; initial-value: red } @keyframes k { from { --a: light-dark(red, rgb(0, 0, 40)) } to { --a: light-dark(red, rgb(0, 0, 80)) } }
        #t { color-scheme: dark; animation: k 1s linear; background: var(--a); height: 10px }";
    let p = page(css, "<div id=t></div>");
    let animation = p.tree[named(&p, "t").1].motion.as_ref().and_then(|m| m.animations.clone()).expect("its animation").remove(0);
    assert_eq!(lilyframe_compiler::motion::css_value_of("background-color", &animation.at(0.5)).as_deref(), Some("rgb(0, 0, 60)"));
}
