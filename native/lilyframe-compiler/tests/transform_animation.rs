//! Transform animations interpolated as Chromium interpolates them (CSS Transforms 2 §10, Blink's
//! TransformOperations::Blend and Rotation::Slerp, gfx::Transform::Blend): by function, so that a spinner's
//! rotate(0) to rotate(360deg) turns once, and by matrix decomposition where only the matrices are known.
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::motion::{interpolate_transform, Animation};
use lilyframe_compiler::node::NodeId;
use lilyframe_compiler::record::{prop, record};
use lilyframe_compiler::ui::UiTransform;
use std::collections::HashMap;

fn page(css: &str, body: &str) -> CompiledPage {
    let html = format!("<!doctype html><html><head><style>body {{ margin: 0 }} {css}</style></head><body>{body}</body></html>");
    compile(&html, CompileOptions { viewport_width: 800.0, viewport_height: 600.0, states: true, best_effort: true, ..CompileOptions::default() })
}

fn named(p: &CompiledPage, name: &str) -> NodeId {
    p.tree.descendants_and_self(p.root.unwrap()).into_iter().find(|&n| p.tree[n].name.as_deref() == Some(name)).unwrap_or_else(|| panic!("no {name}"))
}

fn animation(p: &CompiledPage, name: &str) -> Animation {
    let motion = p.tree[named(p, name)].motion.as_deref().expect("its motion");
    motion.animations.as_ref().expect("its animations")[0].clone()
}

fn close(t: &UiTransform, want: [f64; 10]) -> bool {
    let got = [t.a, t.b, t.c, t.d, t.e, t.f, t.ew, t.fw, t.eh, t.fh];
    got.iter().zip(want).all(|(g, w)| (g - w).abs() < 1e-9)
}

/// Tailwind's `animate-spin`: only a `to` keyframe, the element's own none as its `from`.
const SPIN: &str = "@keyframes spin { to { transform: rotate(360deg) } } #s { width: 20px; height: 20px; animation: spin 1s linear infinite }";

#[test]
fn a_spinner_turns_once_a_cycle() {
    let p = page(SPIN, "<div id=s></div>");
    let a = animation(&p, "s");
    // A quarter of the way: a quarter turn about the box's centre (50% 50%): x' = -y + w/2 + h/2, y' = x - w/2 + h/2.
    let quarter = a.at(0.25).transform;
    assert!(close(&quarter, [0.0, 1.0, -1.0, 0.0, 0.0, 0.0, 0.5, -0.5, 0.5, 0.5]), "{quarter:?}");
    // Halfway: a half turn, not the identity a matrix interpolation gives between two identities.
    let half = a.at(0.5).transform;
    assert!(close(&half, [-1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0]), "{half:?}");
    // At its ends, no turn, still a transformation (the box keeps its stacking context while it runs).
    assert!(close(&a.at(0.0).transform, [1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]));
}

#[test]
fn the_record_carries_the_keyframes_functions() {
    let p = page(SPIN, "<div id=s></div>");
    let id = named(&p, "s");
    let index: HashMap<NodeId, i32> = p.tree.descendants_and_self(p.root.unwrap()).into_iter().enumerate().map(|(i, n)| (n, i as i32)).collect();
    let bytes = record(&p.tree, id, &index);
    // The properties: a u16 count, then each a u16 tag and a u32 length.
    let (mut at, mut tags) = (2usize, Vec::new());
    for _ in 0..u16::from_le_bytes([bytes[0], bytes[1]]) {
        let tag = u16::from_le_bytes([bytes[at], bytes[at + 1]]);
        let len = u32::from_le_bytes(bytes[at + 2..at + 6].try_into().unwrap()) as usize;
        tags.push(tag);
        at += 6 + len;
    }
    let animations = tags.iter().position(|&t| t == prop::ANIMATIONS).expect("ANIMATIONS");
    assert_eq!(tags.get(animations + 1), Some(&prop::ANIMATION_TRANSFORMS), "{tags:?}");
    // A colour animation does not carry them.
    let p = page("@keyframes glow { to { background: red } } #g { animation: glow 1s }", "<div id=g></div>");
    assert!(animation(&p, "g").frames.iter().all(|k| k.transform_source.is_none()));
}

#[test]
fn functions_blend_by_primitive_and_rotations_about_their_axis() {
    // translateX and translate share a primitive; rotate(30deg) to rotate(390deg) turns a full turn on the way.
    let p = page(
        "@keyframes m { from { transform: translateX(10px) rotate(30deg) } to { transform: translate(30px, 20px) rotate(390deg) } } #m { animation: m 1s linear }",
        "<div id=m></div>",
    );
    let half = animation(&p, "m").at(0.5).transform;
    let (s, c) = (210f64.to_radians().sin(), 210f64.to_radians().cos());
    // translate(20px, 10px) rotate(210deg), about the centre.
    assert!((half.a - c).abs() < 1e-9 && (half.b - s).abs() < 1e-9, "{half:?}");
    assert!((half.e - 20.0).abs() < 1e-9 && (half.f - 10.0).abs() < 1e-9, "{half:?}");
    // The translate, rotate and scale properties, each from its none.
    let p = page("@keyframes r { to { rotate: 270deg; scale: 4 } } #r { animation: r 1s linear }", "<div id=r></div>");
    let third = animation(&p, "r").at(1.0 / 3.0).transform;
    // rotate(90deg) scale(2): x' = -2y, y' = 2x.
    assert!((third.a).abs() < 1e-9 && (third.b - 2.0).abs() < 1e-9 && (third.c + 2.0).abs() < 1e-9, "{third:?}");
}

#[test]
fn matrices_blend_by_decomposition() {
    // Known only as matrices (a transition): rotate(90deg) halfway is rotate(45deg), not a shrunken box.
    let r = |deg: f64| {
        let t = deg.to_radians();
        UiTransform::new(t.cos(), t.sin(), -t.sin(), t.cos(), 0.0, 0.0, 0.0, 0.0, 0.0, 0.0)
    };
    let half = interpolate_transform(&UiTransform::IDENTITY, &r(90.0), 0.5);
    let want = r(45.0);
    assert!(close(&half, [want.a, want.b, want.c, want.d, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]), "{half:?}");
    // The shorter way round: from 170° to -170° through 180°.
    let mid = interpolate_transform(&r(170.0), &r(-170.0), 0.5);
    assert!((mid.a + 1.0).abs() < 1e-9 && mid.b.abs() < 1e-9, "{mid:?}");
    // A singular end does not decompose: one or the other, switching halfway.
    let flat = UiTransform::new(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    let squashed = UiTransform::new(1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    assert_eq!(interpolate_transform(&squashed, &r(90.0), 0.4), squashed);
    assert_eq!(interpolate_transform(&squashed, &r(90.0), 0.6), r(90.0));
    let _ = flat;
}

#[test]
fn a_transformed_element_records_its_functions() {
    let p = page("#t { width: 20px; height: 20px; transform: rotate(180deg); transform-origin: left top; transition: transform .2s } #u { width: 20px }", "<div id=t></div><div id=u></div>");
    let t = &p.tree[named(&p, "t")];
    let source = t.transform_source.as_deref().expect("its functions");
    assert_eq!(source.matrix().map(|m| m.to_ui()), Some(t.style.transform));
    let index: HashMap<NodeId, i32> = p.tree.descendants_and_self(p.root.unwrap()).into_iter().enumerate().map(|(i, n)| (n, i as i32)).collect();
    let tags = |id: NodeId| {
        let bytes = record(&p.tree, id, &index);
        let (mut at, mut tags) = (2usize, Vec::new());
        for _ in 0..u16::from_le_bytes([bytes[0], bytes[1]]) {
            tags.push(u16::from_le_bytes([bytes[at], bytes[at + 1]]));
            at += 6 + u32::from_le_bytes(bytes[at + 2..at + 6].try_into().unwrap()) as usize;
        }
        tags
    };
    assert!(tags(named(&p, "t")).contains(&prop::TRANSFORM_SOURCE));
    // An untransformed element records none.
    assert!(p.tree[named(&p, "u")].transform_source.is_none());
    assert!(!tags(named(&p, "u")).contains(&prop::TRANSFORM_SOURCE));
}

#[test]
fn a_state_turning_an_element_gives_it_its_functions() {
    // A chevron turned by :hover: the state's restyle patches the node, its functions with its matrix (else a
    // transition of it falls back to the matrices and swings the box off its centre on the way).
    let css = "#t { width: 20px; height: 100px; transition: transform .4s } #t:hover { transform: rotate(180deg) } \
               #v { width: 20px; height: 20px; transform: rotate(0deg) } #v:hover { transform: rotate(360deg) }";
    let mut p = page(css, "<div id=t></div><div id=v></div>");
    let t = named(&p, "t");
    assert!(p.tree[t].transform_source.is_none());
    let (_, patched) = p.apply_states(Some(t), None, None, false);
    assert!(patched.contains(&t));
    let source = p.tree[t].transform_source.as_deref().expect("its functions while hovered");
    assert_eq!(source.matrix().map(|m| m.to_ui()), Some(p.tree[t].style.transform));
    let hovered = page(&css.replace("#t:hover", "#t"), "<div id=t></div><div id=v></div>");
    assert_eq!(p.tree[t].transform_source, hovered.tree[named(&hovered, "t")].transform_source);
    // Left again: none again.
    p.apply_states(None, None, None, false);
    assert!(p.tree[t].transform_source.is_none());
    // rotate(0) to rotate(360deg), one matrix, other functions: the node is patched and reported.
    let v = named(&p, "v");
    let before = p.tree[v].transform_source.clone();
    let (_, patched) = p.apply_states(Some(v), None, None, false);
    assert!(patched.contains(&v));
    assert_ne!(p.tree[v].transform_source, before);
}

/// An element's important declarations win over its animation (CSS Cascade 5 §6.1; Chromium 152, probed), whichever way
/// the two are written: a shorthand, a logical property; what they do not name still moves.
#[test]
fn an_important_declaration_wins_over_an_animation() {
    let css = "@keyframes turn { from { transform: rotate(90deg) } to { transform: rotate(180deg) } }
        @keyframes grow { from { width: 70px; margin-left: 10px } to { width: 90px; margin-left: 30px } }
        div { height: 9px; width: 50px } #a { transform: none !important; animation: turn 1s } #b { animation: turn 1s }";
    let p = page(css, "<div id=a></div><div id=b></div>");
    let none = animation(&p, "a").at(0.5).transform;
    assert_eq!(none, UiTransform::default());
    assert_ne!(animation(&p, "b").at(0.5).transform, none);
    // (What its first and last keyframes make of its lengths.)
    let ends = |style: &str| {
        let p = page(css, &format!("<div id=c style='animation: grow 1s; {style}'></div>"));
        let a = animation(&p, "c");
        (a.at(0.0).lengths, a.at(1.0).lengths)
    };
    let still = |style: &str| ends(style).0 == ends(style).1;
    assert!(still("width: 44px !important; margin: 0 !important"));
    assert!(still("inline-size: 44px !important; margin-inline-start: 0 !important"));
    assert!(!still("width: 44px !important") && !still("margin: 0 !important"));
    assert!(!still("width: 44px; margin: 0"));
}
