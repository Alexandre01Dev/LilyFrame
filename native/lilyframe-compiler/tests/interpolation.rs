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

fn shadow(x: f64, y: f64, blur: f64, spread: f64, rgba: u32, inset: bool) -> lilyframe_compiler::node::Shadow {
    lilyframe_compiler::node::Shadow { x, y, blur, spread, rgba: Some(rgba), inset }
}

#[test]
fn box_shadow_lists_interpolate_as_blink_does() {
    use lilyframe_compiler::motion::mix_shadows;
    // From none: padded with a neutral shadow (no offset, blur or spread, transparent), the colour fading in.
    let to = [shadow(0.0, 8.0, 16.0, 2.0, 0x0000_00FF, false)];
    let half = mix_shadows(&[], &to, 0.5).expect("interpolable");
    assert_eq!(half, vec![shadow(0.0, 4.0, 8.0, 1.0, 0x0000_0080, false)]);
    // Two against one: the second faded out towards the neutral shadow; the first between its two values.
    let from = [shadow(2.0, 2.0, 4.0, 0.0, 0xFF00_00FF, false), shadow(0.0, 0.0, 10.0, 0.0, 0x00FF_00FF, false)];
    let half = mix_shadows(&from, &to, 0.5).expect("interpolable");
    assert_eq!(half.len(), 2);
    assert_eq!((half[0].x, half[0].y, half[0].blur, half[0].spread), (1.0, 5.0, 10.0, 1.0));
    assert_eq!(half[0].rgba, Some(0x8000_00FF), "red to black, as colours");
    assert_eq!(half[1], shadow(0.0, 0.0, 5.0, 0.0, 0x00FF_0080, false));
    // An overshooting easing: the blur not below 0, the spread and offsets past their ends.
    let over = mix_shadows(&[shadow(0.0, 0.0, 2.0, 0.0, 0x0000_00FF, false)], &[shadow(4.0, 0.0, 6.0, 0.0, 0x0000_00FF, false)], -1.0).unwrap();
    assert_eq!((over[0].x, over[0].blur), (-4.0, 0.0));
    // One inset and one not: not interpolable (discrete).
    assert!(mix_shadows(&[shadow(0.0, 2.0, 4.0, 0.0, 0x0000_00FF, true)], &to, 0.5).is_none());
    // An inset shadow from none: padded with a neutral inset one.
    assert!(mix_shadows(&[], &[shadow(0.0, 2.0, 4.0, 0.0, 0x0000_00FF, true)], 0.5).is_some_and(|l| l[0].inset));
}
