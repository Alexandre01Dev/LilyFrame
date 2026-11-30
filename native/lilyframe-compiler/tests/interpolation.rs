//! CSS values interpolated as Chromium interpolates them, beyond transforms (transform_animation.rs) and visibility
//! (visibility_animation.rs, visibility_transition.rs).
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::motion::Animation;
use lilyframe_compiler::node::NodeId;

fn page(css: &str, body: &str) -> CompiledPage {
    let html = format!("<!doctype html><html><head><style>body {{ margin: 0 }} {css}</style></head><body>{body}</body></html>");
    compile(&html, CompileOptions { viewport_width: 800.0, viewport_height: 600.0, states: true, best_effort: true, ..CompileOptions::default() })
}

fn named(p: &CompiledPage, name: &str) -> NodeId {
    p.tree.descendants_and_self(p.root.unwrap()).into_iter().find(|&n| p.tree[n].name.as_deref() == Some(name)).unwrap_or_else(|| panic!("no {name}"))
}

fn animation(p: &CompiledPage, n: NodeId) -> Animation {
    p.tree[n].motion.as_ref().and_then(|m| m.animations.as_ref()).and_then(|a| a.first()).cloned().expect("an animation")
}

#[test]
fn an_overshooting_easing_keeps_an_animated_opacity_within_0_and_1() {
    // Blink interpolates opacity as a number and its style builder clamps it to [0, 1].
    let p = page(
        "@keyframes f { from { opacity: 0 } to { opacity: 1 } } .box { width: 10px; height: 10px; animation: f 1s cubic-bezier(.5, -1, .5, 2) }",
        "<div id=box class=box></div>",
    );
    let a = animation(&p, named(&p, "box"));
    assert_eq!(a.at(0.1).opacity, 0.0, "the easing below 0 there");
    assert_eq!(a.at(0.9).opacity, 1.0, "the easing above 1 there");
    let half = a.at(0.5).opacity;
    assert!(half > 0.0 && half < 1.0);
}
