//! What a page says of depth (CSS Transforms 2): `perspective`, `perspective-origin`, `transform-style`,
//! `backface-visibility` in the record DEPTH, the functions in TRANSFORM_SOURCE, and what getComputedStyle answers.
use lilyframe_compiler::compiler::transform::{Length, TransformSource};
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::Depth;
use lilyframe_compiler::record::{prop, record};

#[path = "support/nodes.rs"]
mod nodes;
use nodes::{named, node, prop_of};

fn page(css: &str, body: &str) -> CompiledPage {
    let html = format!("<!doctype html><html><head><style>body {{ margin: 0 }} {css}</style></head><body>{body}</body></html>");
    compile(&html, CompileOptions { viewport_width: 800.0, viewport_height: 600.0, states: true, keep_compilation: true, best_effort: true, ..CompileOptions::default() })
}

fn depth(style: &str) -> Option<Depth> {
    let p = page(&format!("#a {{ width: 100px; height: 100px; {style} }}"), "<div id=a><p>text</p></div>");
    node(&p, "a").depth.as_deref().copied()
}

fn bytes(p: &CompiledPage, name: &str, tag: u16) -> Option<Vec<u8>> {
    let index = p.tree.descendants_and_self(p.root.unwrap()).into_iter().enumerate().map(|(i, n)| (n, i as i32)).collect::<std::collections::HashMap<_, _>>();
    prop_of(&record(&p.tree, named(p, name), &index), tag)
}

const fn at(points: f64, fraction: f64) -> Length {
    Length { points, fraction }
}

#[test]
fn a_box_says_how_those_it_holds_are_seen() {
    let half = (at(0.0, 0.5), at(0.0, 0.5));
    let seen = |perspective, origin| Some(Depth { preserves: false, hides_back: false, perspective: Some(perspective), origin });
    assert_eq!(depth("perspective: 500px"), seen(500.0, half));
    assert_eq!(depth("-webkit-perspective: 500px; -webkit-perspective-origin: left 10px"), seen(500.0, (at(0.0, 0.0), at(10.0, 0.0))));
    assert_eq!(depth("font-size: 20px; perspective: 10em; perspective-origin: 25% 1em"), seen(200.0, (at(0.0, 0.25), at(20.0, 0.0))));
    assert_eq!(depth("zoom: 2; perspective: 100px"), seen(200.0, half));
    assert_eq!(depth("perspective: 0"), seen(0.0, half));
    for none in ["", "perspective: none", "perspective: -1px", "perspective: 50%", "perspective: 5", "perspective-origin: 10px 10px", "display: inline; perspective: 100px", "backface-visibility: visible"] {
        assert_eq!(depth(none), None, "{none}");
    }
    assert_eq!(depth("backface-visibility: hidden").map(|d| (d.preserves, d.hides_back, d.perspective)), Some((false, true, None)));
}

#[test]
fn a_box_broken_into_lines_is_not_transformed() {
    let css = "@keyframes turn { to { transform: rotate(1turn) } } .t { transform: rotate(30deg); translate: 10px; animation: turn 1s } \
        #item, #atom { display: inline } #atom { display: inline-block } #flex { display: flex }";
    let p = page(css, "<p>one <span class=t id=line>two <b>three</b></span> <span class=t id=atom>four</span> <img class=t id=image src=a.png width=9 height=9></p><div id=flex><span class=t id=item>five</span></div>\
        <table><colgroup class=t id=columns><col class=t id=column></colgroup><tr class=t id=row><td class=t id=cell>six</td></tr></table>");
    let turned = |name: &str| {
        let n = node(&p, name);
        let animated = n.motion.as_ref().and_then(|m| m.animations.as_ref()).is_some_and(|a| a[0].fields & lilyframe_compiler::motion::field::TRANSFORM != 0);
        assert_eq!((animated, n.transform_source.is_some()), (!n.style.transform.is_none(), animated), "{name}");
        animated
    };
    assert_eq!(["line", "columns", "column"].map(turned), [false; 3]);
    assert_eq!(["atom", "image", "item", "row", "cell"].map(turned), [true; 5]);
}

#[test]
fn a_generated_box_is_seen_in_depth_too() {
    let css = "#a::before { content: \"x\"; display: block; transform: rotateX(20deg); backface-visibility: hidden } #a::after { content: \"y\"; transform: rotateX(20deg) }";
    let p = page(css, "<div id=a></div>");
    let (before, after) = (node(&p, "::before"), node(&p, "::after"));
    assert!(before.depth.as_ref().is_some_and(|d| d.hides_back) && before.transform_source.as_ref().is_some_and(|t| t.factors().is_some()));
    assert!(after.style.transform.is_none() && after.transform_source.is_none());
}

#[test]
fn a_box_drawn_as_one_picture_flattens_what_it_holds() {
    let preserves = |style: &str| depth(&format!("transform-style: preserve-3d; {style}")).is_some_and(|d| d.preserves);
    for kept in ["", "overflow: clip", "opacity: 1", "will-change: transform", "clip: rect(1px, 2px, 3px, 4px)", "position: relative"] {
        assert!(preserves(kept), "{kept}");
    }
    for flat in [
        "opacity: 0.5", "overflow: hidden", "overflow-y: scroll", "filter: invert(0)", "backdrop-filter: invert(0)", "mix-blend-mode: multiply",
        "clip: rect(1px, 2px, 3px, 4px); position: absolute", "clip-path: circle(40%)", "isolation: isolate", "mask: linear-gradient(black, transparent)",
        "contain: paint", "will-change: opacity", "will-change: transform, filter", "view-transition-name: a", "transform-style: flat",
    ] {
        assert!(!preserves(flat), "{flat}");
    }
}

#[test]
fn a_page_that_only_asks_for_its_own_layer_records_nothing() {
    for hack in ["transform: translateZ(0)", "transform: translate3d(10px, 20%, 0)", "will-change: transform", "transform: translate3d(0, 0, 0) scale(1.5)"] {
        let p = page(&format!("#a {{ {hack} }}"), "<div id=a></div>");
        assert_eq!(bytes(&p, "a", prop::DEPTH), None, "{hack}");
        assert!(node(&p, "a").transform_source.as_deref().is_none_or(|t| t.is_flat()), "{hack}");
    }
}

#[test]
fn the_record_carries_it() {
    let p = page("#a { transform-style: preserve-3d; perspective: 300px; perspective-origin: 10px 75% } #b { transform: rotateY(60deg) translateZ(20px); transform-origin: 0 0 5px }", "<div id=a><div id=b></div></div>");
    let mut want = vec![5u8];
    for v in [300.0f64, 10.0, 0.0, 0.0, 0.75] {
        want.extend(v.to_le_bytes());
    }
    assert_eq!(bytes(&p, "a", prop::DEPTH), Some(want));
    let b = bytes(&p, "b", prop::TRANSFORM_SOURCE).unwrap();
    let numbers: Vec<f64> = b[4..].chunks_exact(8).map(|v| f64::from_le_bytes(v.try_into().unwrap())).collect();
    let source = TransformSource::decode(&numbers).unwrap();
    assert_eq!((source.origin_z, source.is_flat()), (5.0, false));
    // Drawn alone, it is half as wide, and moved by what is nearer the eye: 20 sin 60° less the origin's 5.
    let alone = node(&p, "b").style.transform;
    assert!((alone.a - 0.5).abs() < 1e-9 && (alone.e - 15.0 * 60f64.to_radians().sin()).abs() < 1e-9, "{alone:?}");
}

#[test]
fn computed_styles_are_written_as_chromium_writes_them() {
    let ask = |css: &str, property: &str| {
        let mut p = page(&format!("#a {{ width: 100px; height: 50px; {css} }}"), "<div id=a></div>");
        let e = p.dom.nodes.iter().position(|e| e.id() == Some("a")).unwrap();
        p.resolved_style(e, None, None, Some(property)).unwrap().pop().unwrap().1
    };
    assert_eq!(ask("transform-origin: 10px 20px 30px", "transform-origin"), "10px 20px 30px");
    assert_eq!(ask("backface-visibility: hidden", "backface-visibility"), "hidden");
    assert_eq!(ask("perspective-origin: 5px 100%", "perspective-origin"), "5px 100%");
    for (css, matrix) in [
        ("translateZ(0)", "matrix(1, 0, 0, 1, 0, 0)"),
        ("translateZ(10px)", "matrix3d(1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 10, 1)"),
        ("rotateX(180deg)", "matrix3d(1, 0, 0, 0, 0, -1, 0, 0, 0, 0, -1, 0, 0, 0, 0, 1)"),
        ("rotateX(360deg)", "matrix(1, 0, 0, 1, 0, 0)"),
        ("perspective(100px)", "matrix3d(1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, -0.01, 0, 0, 0, 1)"),
        ("rotateY(30deg)", "matrix3d(0.866025, 0, -0.5, 0, 0, 1, 0, 0, 0.5, 0, 0.866025, 0, 0, 0, 0, 1)"),
    ] {
        assert_eq!(ask(&format!("transform: {css}"), "transform"), matrix, "{css}");
    }
}
