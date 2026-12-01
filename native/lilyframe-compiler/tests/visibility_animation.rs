//! `visibility` in keyframe animations as Chromium runs it (Blink's CSSVisibilityInterpolationType): between a visible
//! keyframe and one that is not, every point strictly inside is visible; between hidden and collapse the value switches
//! halfway. The keyframes record their visibility (ANIMATION_VISIBILITY); the colours of an animation that names
//! visibility are a visible element's (its runner fades them where it draws the element hidden), and the element's
//! compilation holds the visibility the host's animation gives it, over its states' changes, until it is given back.
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::motion::{field, mix_visibility, Animation};
use lilyframe_compiler::node::{NodeId, COLLAPSE, HIDDEN, VISIBLE};
use lilyframe_compiler::record::{prop, record};
use std::collections::HashMap;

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

/// The bytes of a node's record under a tag.
fn tagged(p: &CompiledPage, n: NodeId, wanted: u16) -> Option<Vec<u8>> {
    let index: HashMap<NodeId, i32> = p.tree.descendants_and_self(p.root.unwrap()).into_iter().enumerate().map(|(i, n)| (n, i as i32)).collect();
    let bytes = record(&p.tree, n, &index);
    let (mut at, mut found) = (2usize, None);
    for _ in 0..u16::from_le_bytes([bytes[0], bytes[1]]) {
        let tag = u16::from_le_bytes([bytes[at], bytes[at + 1]]);
        let len = u32::from_le_bytes(bytes[at + 2..at + 6].try_into().unwrap()) as usize;
        if tag == wanted {
            found = Some(bytes[at + 6..at + 6 + len].to_vec());
        }
        at += 6 + len;
    }
    found
}

#[test]
fn visibility_interpolates_as_blink_does() {
    assert_eq!(mix_visibility(VISIBLE, HIDDEN, 0.0), VISIBLE);
    assert_eq!(mix_visibility(VISIBLE, HIDDEN, 0.999), VISIBLE);
    assert_eq!(mix_visibility(VISIBLE, HIDDEN, 1.0), HIDDEN);
    assert_eq!(mix_visibility(HIDDEN, VISIBLE, 0.0), HIDDEN);
    assert_eq!(mix_visibility(HIDDEN, VISIBLE, 0.001), VISIBLE);
    // An easing that overshoots: its ends kept out of the interval.
    assert_eq!(mix_visibility(HIDDEN, VISIBLE, -0.2), HIDDEN);
    assert_eq!(mix_visibility(VISIBLE, HIDDEN, 1.2), HIDDEN);
    // hidden and collapse: discrete, halfway.
    assert_eq!(mix_visibility(HIDDEN, COLLAPSE, 0.49), HIDDEN);
    assert_eq!(mix_visibility(HIDDEN, COLLAPSE, 0.5), COLLAPSE);
}

const FADE_OUT: &str = "@keyframes out { to { visibility: hidden; background-color: rgb(255, 0, 0) } }
    .box { width: 100px; height: 50px; background: #2563eb; animation: out 1s forwards }";

#[test]
fn a_keyframe_animation_records_its_visibility_and_a_visible_element_s_colours() {
    let p = page(FADE_OUT, "<div id=box class=box>Text</div>");
    let n = named(&p, "box");
    let a = animation(&p, n);
    assert_ne!(a.fields & field::VISIBILITY, 0);
    assert_eq!(a.frames.iter().map(|k| k.visibility).collect::<Vec<_>>(), vec![VISIBLE, HIDDEN]);
    // Its hidden keyframe's colours are a visible element's: the runner fades them where it draws the element hidden.
    assert_eq!(a.frames[1].rgba, 0xFF0000FF);
    assert_eq!(a.frames[1].text_rgba & 0xFF, 0xFF);
    // Visible all the way through, hidden at its end.
    assert_eq!(a.at(0.5).visibility, VISIBLE);
    assert_eq!(a.at(0.999).visibility, VISIBLE);
    assert_eq!(a.at(1.0).visibility, HIDDEN);
    // The record carries it: one animation, two keyframes, a byte each.
    let mut expected = 1i32.to_le_bytes().to_vec();
    expected.extend(2i32.to_le_bytes());
    expected.extend([VISIBLE, HIDDEN]);
    assert_eq!(tagged(&p, n, prop::ANIMATION_VISIBILITY), Some(expected));
    // An animation that does not name visibility records none, and its keyframes of a hidden element are faded.
    let p = page(
        "@keyframes c { to { background-color: rgb(255, 0, 0) } } .box { width: 10px; height: 10px; visibility: hidden; animation: c 1s }",
        "<div id=box class=box></div>",
    );
    let n = named(&p, "box");
    assert_eq!(tagged(&p, n, prop::ANIMATION_VISIBILITY), None);
    assert!(animation(&p, n).frames.iter().all(|k| k.rgba & 0xFF == 0 && k.visibility == HIDDEN));
}

const SHOW: &str = "@keyframes show { from { visibility: hidden } }
    .wrap { width: 200px; height: 200px }
    .box { width: 100px; height: 50px; background: #2563eb; animation: show 1s }
    .wrap:hover .box { visibility: hidden }
    .wrap:active .box { width: 120px; animation-duration: 2s }";
const BOX: &str = "<div id=wrap class=wrap><div id=box class=box><p id=item>Item</p></div></div>";

#[test]
fn the_visibility_an_animation_gives_is_held_over_the_element_s_states() {
    let mut p = page(SHOW, BOX);
    p.set_holds_visibility(true);
    let (wrap, n, item) = (named(&p, "wrap"), named(&p, "box"), named(&p, "item"));
    assert_eq!(p.tree[n].visibility, [VISIBLE, VISIBLE]);
    // The animation's first moment: hidden, its item too.
    p.animate_visibility(n, Some(HIDDEN), true);
    assert_eq!(p.tree[n].visibility, [HIDDEN, VISIBLE]);
    assert_eq!(p.tree[item].visibility, [HIDDEN, HIDDEN]);
    assert_eq!(p.tree[n].style.rgba & 0xFF, 0);
    // A state giving it another timing records its keyframes again: from its own visibility, not the one drawn (the
    // implicit last keyframe visible).
    p.apply_states(None, Some(wrap), None, false);
    let a = animation(&p, n);
    assert_eq!(a.duration, 2000.0);
    assert_eq!(a.frames.iter().map(|k| k.visibility).collect::<Vec<_>>(), vec![HIDDEN, VISIBLE]);
    assert_eq!(p.tree[n].visibility, [HIDDEN, VISIBLE]);
    // Then visible: drawn so even where a state makes it compute hidden (the animation overrides it), and kept over
    // another change of that state.
    p.animate_visibility(n, Some(VISIBLE), true);
    assert_eq!(p.tree[n].visibility, [VISIBLE, VISIBLE]);
    p.apply_states(Some(wrap), None, None, false);
    assert_eq!(p.tree[n].visibility, [VISIBLE, HIDDEN]);
    assert_eq!(p.tree[n].style.rgba & 0xFF, 0xFF);
    p.apply_states(Some(wrap), Some(wrap), None, false);
    assert_eq!(p.tree[n].style.width.value, 120.0);
    assert_eq!(p.tree[n].visibility, [VISIBLE, HIDDEN]);
    // Given back (the animation over): as it computes.
    p.animate_visibility(n, None, true);
    assert_eq!(p.tree[n].visibility, [HIDDEN, HIDDEN]);
    assert_eq!(p.tree[item].visibility, [HIDDEN, HIDDEN]);
}
