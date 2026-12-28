//! Document ABI 45 as the compilers write it (native/lilyframe-compiler/PORT.md; the C# host's Abi45Tests, the same
//! cases): orphans and widows, the form controls' baselines, the stacking contexts the core does not see, elliptical
//! corners and their vertical percentages (RADII_Y_PERCENT), a 976-byte style in the bundle's record, restyles equal to
//! fresh compiles.
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::NodeId;
use lilyframe_compiler::record::{prop, record};
use lilyframe_compiler::ui::*;
use std::collections::HashMap;

#[path = "support/nodes.rs"]
mod nodes;
use nodes::{named, node, prop_of};

fn options(width: f64) -> CompileOptions {
    CompileOptions { viewport_width: width, viewport_height: 600.0, states: true, best_effort: true, ..CompileOptions::default() }
}

fn html(css: &str, body: &str) -> String {
    format!("<!doctype html><html><head><style>body {{ margin: 0; font: 16px Arial }} {css}</style></head><body>{body}</body></html>")
}

fn page(css: &str, body: &str) -> CompiledPage {
    compile(&html(css, body), options(800.0))
}

fn marked(p: &CompiledPage, name: &str) -> bool {
    node(p, name).style.paint_flags.0 & UiPaintFlags::StackingContext.0 != 0
}

fn shape(p: &CompiledPage) -> String {
    let mut out = String::new();
    let mut stack = vec![(p.root.unwrap(), 0usize)];
    while let Some((n, depth)) = stack.pop() {
        let node = &p.tree[n];
        out += &format!("{}{:?}|{:?}|{:?}|{:?}|{:?}\n", " ".repeat(depth), node.name, node.text, *node.style, node.radii_percent, node.radii_y_percent);
        for &c in node.children.iter().rev() {
            stack.push((c, depth + 1));
        }
    }
    out
}

#[test]
fn orphans_and_widows_are_inherited_integers_from_one() {
    let p = page(
        "#a { orphans: 3; widows: 4 } #b { orphans: 2; widows: 1 } #c { orphans: 0; widows: -1 } #d { orphans: 1.5; widows: 99999999 }
         #e { orphans: initial; widows: unset } #f { orphans: +7; widows: 0007 } #g { orphans: calc(3) }",
        "<div id=a><p id=a1>x</p><div id=b>y</div><div id=c>z</div><div id=d>w</div><div id=e>v</div></div><div id=f>u</div><div id=g>t</div>",
    );
    let ow = |name: &str| (node(&p, name).style.orphans, node(&p, name).style.widows);
    assert_eq!(ow("a"), (3, 4));
    // Inherited.
    assert_eq!(ow("a1"), (3, 4));
    // 2, the initial value, is written as 0.
    assert_eq!(ow("b"), (0, 1));
    // 0, a negative and a fraction are invalid (the parent's kept); past the core's bound, 65 535.
    assert_eq!(ow("c"), (3, 4));
    assert_eq!(ow("d"), (3, 65535));
    // initial is 2; unset inherits.
    assert_eq!(ow("e"), (0, 4));
    assert_eq!(ow("f"), (7, 7));
    // A math function's number (Edge 159).
    assert_eq!(ow("g"), (3, 0));
    // The body and a box without them: the initial 2.
    assert_eq!((node(&p, "body").style.orphans, node(&p, "body").style.widows), (0, 0));
}

#[test]
fn form_controls_find_their_baselines_as_blinks_user_agent_style_says() {
    let p = page(
        "#n { appearance: none }",
        "<button id=b>b</button><input id=s type=submit><input id=r type=reset><input id=ib type=button value=x>
         <input id=c type=checkbox><input id=o type=radio><input id=n type=checkbox>
         <input id=t><input id=e type=email><input id=pw type=password><input id=nu type=number><input id=f type=file>
         <input id=d type=date><input id=tm type=time><input id=ra type=range><input id=co type=color>
         <select id=se><option>a</select><select id=lb multiple><option>a</select><textarea id=ta></textarea><div id=dv>d</div>",
    );
    let flags = |name: &str| node(&p, name).style.baseline_flags.0;
    // (A button is a flexible box here, on its last line: 16.)
    for name in ["b", "s", "r", "ib"] {
        assert_eq!(flags(name), 21, "{name}");
    }
    assert_eq!((flags("c"), flags("o")), (3, 3));
    // Without its native appearance, a checkbox is any box.
    assert_eq!(flags("n"), 0);
    for name in ["t", "e", "pw", "nu", "f", "d", "tm", "se"] {
        assert_eq!(flags(name), 1, "{name}");
    }
    assert_eq!(flags("ra"), 2);
    for name in ["co", "lb", "ta", "dv", "body"] {
        assert_eq!(flags(name), 0, "{name}");
    }
}

#[test]
fn stacking_contexts_the_core_does_not_see_are_marked() {
    let cases: &[(&str, bool)] = &[
        ("isolation: isolate", true),
        ("isolation: auto", false),
        ("mix-blend-mode: multiply", true),
        ("mix-blend-mode: normal", false),
        ("opacity: 0.5", true),
        ("opacity: 1", false),
        ("filter: blur(2px)", true),
        ("filter: opacity(0.5)", true),
        ("filter: none", false),
        ("backdrop-filter: blur(2px)", true),
        ("clip-path: inset(10px)", true),
        // Reported, not drawn: still a context.
        ("clip-path: url(#x)", true),
        ("clip-path: none", false),
        ("mask-image: linear-gradient(black, transparent)", true),
        ("contain: paint", true),
        ("contain: layout", true),
        ("contain: strict", true),
        ("contain: content", true),
        ("contain: size", false),
        ("contain: style", false),
        // contain's wide keywords (they changed nothing before).
        ("contain: paint; contain: initial", false),
        // Style and size containment only in Blink 158 (computed_style.h, EffectiveContainment).
        ("container-type: inline-size", false),
        ("content-visibility: auto", true),
        ("content-visibility: visible", false),
        ("perspective: 100px", true),
        ("-webkit-perspective: 100px", true),
        ("perspective: none", false),
        ("transform-style: preserve-3d", true),
        ("transform-style: flat", false),
        ("view-transition-name: hero", true),
        ("view-transition-name: none", false),
        ("will-change: opacity", true),
        ("will-change: scroll-position, transform", true),
        ("will-change: -webkit-mask", true),
        ("will-change: contents", false),
        ("will-change: auto", false),
        // Invalid: ignored.
        ("will-change: all", false),
        ("will-change: 3px", false),
        // z-index only where it applies.
        ("will-change: z-index", false),
        ("will-change: z-index; position: relative", true),
        ("isolation: isolate; isolation: initial", false),
        ("", false),
    ];
    let mut css = String::new();
    let mut body = String::new();
    for (i, (declarations, _)) in cases.iter().enumerate() {
        css += &format!("#k{i} {{ {declarations} }} ");
        body += &format!("<div id=k{i}>x</div>");
    }
    let p = page(&css, &body);
    for (i, (declarations, expected)) in cases.iter().enumerate() {
        assert_eq!(marked(&p, &format!("k{i}")), *expected, "{declarations}");
    }
    // A flex item: will-change: z-index applies; containment does not on an inline box or a table row.
    let p = page(
        "#fx { display: flex } #fi { will-change: z-index } #in { contain: paint } #tr { contain: paint } #ib { display: inline-block; contain: paint }
         #ou { outline: 1px solid; isolation: isolate } #ps::before { content: 'x'; opacity: 0.5 } #pn::before { content: 'y' } #hd { display: none; isolation: isolate }",
        "<div id=fx><div id=fi>a</div></div><span id=in>b</span><table><tr id=tr><td>c</td></tr></table><span id=ib>d</span>
         <div id=ou>e</div><div id=ps></div><div id=pn></div><div id=hd>f</div>",
    );
    assert!(marked(&p, "fi"));
    assert!(!marked(&p, "in"));
    assert!(!marked(&p, "tr"));
    assert!(marked(&p, "ib"));
    // Beside the outline.
    assert_eq!(node(&p, "ou").style.paint_flags.0, UiPaintFlags::Outline.0 | UiPaintFlags::StackingContext.0);
    let pseudo = |owner: &str| {
        let at = named(&p, owner);
        p.tree.descendants_and_self(at).into_iter().find(|&n| p.tree[n].name.as_deref() == Some("::before")).map(|n| &p.tree[n]).unwrap()
    };
    assert!(pseudo("ps").style.paint_flags.0 & UiPaintFlags::StackingContext.0 != 0);
    assert_eq!(pseudo("pn").style.paint_flags.0, 0);
    assert!(!marked(&p, "hd"));
}

/// An inline box is painted in its turn, over a positioned box before it, for what applies to it alone (Edge 159, asked by
/// `elementFromPoint`): a `will-change: transform`, a perspective and a containment do not.
#[test]
fn an_inline_box_is_a_context_for_what_applies_to_it() {
    for (declarations, expected) in [
        ("opacity: .5", true),
        ("filter: blur(0)", true),
        ("isolation: isolate", true),
        ("mix-blend-mode: multiply", true),
        ("clip-path: inset(0)", true),
        ("view-transition-name: a", true),
        ("will-change: opacity", true),
        ("will-change: transform, filter", true),
        ("will-change: transform", false),
        ("will-change: perspective", false),
        ("will-change: rotate, mask, isolation", false),
        ("perspective: 100px", false),
        ("transform-style: preserve-3d", false),
        ("transform: rotate(1deg)", false),
        ("contain: paint", false),
    ] {
        let p = page(&format!("#a {{ {declarations} }}"), "<p>x <a id=a>y</a> z</p>");
        assert_eq!(marked(&p, "a"), expected, "{declarations}");
    }
}

/// A flex or grid item with an integer z-index is a stacking context, positioned or not (CSS Flexbox 1 §4.3, CSS Grid 1
/// §9.5), so it is painted at its z-index: Lunar Client's launch button keeps its label (`z-index: 1`, a static flex
/// item) over its absolutely positioned gradient, which covered it. A static block's z-index applies to nothing.
#[test]
fn a_z_indexed_flex_or_grid_item_is_a_stacking_context() {
    let p = page(
        "#fx { display: flex } #gd { display: grid } .z { z-index: 1 } .a { z-index: auto }",
        "<div id=fx><div id=fz class=z>a</div><div id=fa class=a>b</div></div><div id=gd><div id=gz class=z>c</div></div>
         <div><div id=bz class=z>d</div></div>",
    );
    assert!(marked(&p, "fz"));
    assert!(!marked(&p, "fa"));
    assert!(marked(&p, "gz"));
    assert!(!marked(&p, "bz"));
}

/// A radius past the core's coordinates (LF_UI_MAX_COORDINATE, 1e9) is 1e9: Tailwind 4's `rounded-full`,
/// `calc(infinity * 1px)` minified to `2147483647px`, went to the core as it was, and the core refused the whole batch
/// (status 4, INVALID_STYLE: Claude desktop's window page, once its style sheet was read). Drawn the same: the corners
/// are scaled down to the box.
#[test]
fn a_radius_past_the_cores_coordinates_is_its_largest() {
    let p = page(
        "div { width: 64px; height: 64px }
         #a { border-radius: 2147483647px } #b { border-radius: 5000000000px / 3e12px }
         #c { border-top-left-radius: 2147483647px 10px } #d { border-radius: 12px }
         #e { border-radius: calc(infinity * 1px) }",
        "<div id=a></div><div id=b></div><div id=c></div><div id=d></div><div id=e></div>",
    );
    let corners = |k: UiCorners| [k.top_left, k.top_right, k.bottom_right, k.bottom_left];
    assert_eq!(corners(node(&p, "a").style.radii), [1e9; 4]);
    assert_eq!((corners(node(&p, "b").style.radii), corners(node(&p, "b").style.radii_y)), ([1e9; 4], [0.0; 4]), "both axes 1e9: circular");
    assert_eq!((corners(node(&p, "c").style.radii), corners(node(&p, "c").style.radii_y)), ([1e9, 0.0, 0.0, 0.0], [10.0, 0.0, 0.0, 0.0]));
    assert_eq!(corners(node(&p, "d").style.radii), [12.0; 4]);
    assert_eq!(corners(node(&p, "e").style.radii), [33554428.0; 4]);
}

#[test]
fn elliptical_corners_are_written_on_both_axes() {
    let p = page(
        "div { width: 200px; height: 100px }
         #a { border-radius: 10px / 20px } #b { border-radius: 10px } #c { border-radius: 50% } #d { border-radius: 10px 20px / 5px }
         #e { border-radius: 10px / 0 } #f { border-top-left-radius: 10px 20px } #g { border-radius: 4px; border-top-left-radius: 1px 2px 3px }
         #h { border-radius: 1px / 2px / 3px } #i { border-radius: 10px / 50% } #j { border-radius: 20px; border-bottom-left-radius: 0 10px }
         #k { border-radius: 30% 10px / 20px 40% } #l { border-radius: 8px / 16px } #l > div { border-radius: inherit }",
        "<div id=a></div><div id=b></div><div id=c></div><div id=d></div><div id=e></div><div id=f></div><div id=g></div><div id=h></div>
         <div id=i></div><div id=j></div><div id=k></div><div id=l><div id=l1></div></div>",
    );
    let corners = |k: UiCorners| [k.top_left, k.top_right, k.bottom_right, k.bottom_left];
    let all = |name: &str| {
        let n = node(&p, name);
        (corners(n.style.radii), corners(n.style.radii_y), corners(lilyframe_compiler::node::corners_of(&n.radii_percent)), corners(lilyframe_compiler::node::corners_of(&n.radii_y_percent)))
    };
    const Z: [f64; 4] = [0.0; 4];
    assert_eq!(all("a"), ([10.0; 4], [20.0; 4], Z, Z));
    // Circular: the vertical radius 0, the core taking the horizontal one.
    assert_eq!(all("b"), ([10.0; 4], Z, Z, Z));
    // A percentage of each side: an ellipse on a rectangle.
    assert_eq!(all("c"), (Z, Z, [50.0; 4], [50.0; 4]));
    assert_eq!(all("d"), ([10.0, 20.0, 10.0, 20.0], [5.0; 4], Z, Z));
    // Zero on one axis: square.
    assert_eq!(all("e"), (Z, Z, Z, Z));
    assert_eq!(all("f"), ([10.0, 0.0, 0.0, 0.0], [20.0, 0.0, 0.0, 0.0], Z, Z));
    // Three values: invalid, the shorthand's kept.
    assert_eq!(all("g"), ([4.0; 4], Z, Z, Z));
    assert_eq!(all("h"), (Z, Z, Z, Z));
    assert_eq!(all("i"), ([10.0; 4], Z, Z, [50.0; 4]));
    assert_eq!(all("j"), ([20.0, 20.0, 20.0, 0.0], Z, Z, Z));
    assert_eq!(all("k"), ([0.0, 10.0, 0.0, 10.0], [20.0, 0.0, 20.0, 0.0], [30.0, 0.0, 30.0, 0.0], [0.0, 40.0, 0.0, 40.0]));
    assert_eq!(all("l1"), ([8.0; 4], [16.0; 4], Z, Z));
    // The record: a 976-byte style, RADII_Y_PERCENT beside RADII_PERCENT when a vertical percentage is not zero.
    let index: HashMap<NodeId, i32> = HashMap::new();
    let c = record(&p.tree, named(&p, "c"), &index);
    assert_eq!(prop_of(&c, prop::STYLE).unwrap().len(), 976);
    let fifty: Vec<u8> = [50.0f64; 4].iter().flat_map(|v| v.to_le_bytes()).collect();
    assert_eq!(prop_of(&c, prop::RADII_Y_PERCENT), Some(fifty.clone()));
    assert_eq!(prop_of(&c, prop::RADII_PERCENT), Some(fifty));
    assert_eq!(prop::RADII_Y_PERCENT, 52);
    assert!(prop_of(&record(&p.tree, named(&p, "a"), &index), prop::RADII_Y_PERCENT).is_none());
}

#[test]
fn a_pseudo_elements_backdrop_filter_and_background_clip_are_its_own() {
    // As an element's: a ::before's backdrop-filter (its fill command where its layer goes, on a transparent box too)
    // and its background-clip; a plain one has neither. Both were dropped on a pseudo-element. The C# test of the same name.
    let p = page(
        "#a::before { content: 'x'; backdrop-filter: blur(4px) } #b::before { content: 'y'; background: red; background-clip: content-box; padding: 4px } #c::before { content: 'z' }",
        "<div id=a></div><div id=b></div><div id=c></div>",
    );
    let pseudo = |owner: &str| {
        let at = named(&p, owner);
        p.tree.descendants_and_self(at).into_iter().find(|&n| p.tree[n].name.as_deref() == Some("::before")).map(|n| &p.tree[n]).unwrap()
    };
    let a = pseudo("a");
    assert!(a.backdrop.is_some());
    assert!(a.style.rgba & 0xFF != 0, "a fill command for its layer");
    assert_eq!(pseudo("b").background_clip, lilyframe_compiler::node::BACKGROUND_CLIP_CONTENT_BOX);
    let c = pseudo("c");
    assert!(c.backdrop.is_none() && c.background_clip == lilyframe_compiler::node::BACKGROUND_CLIP_BORDER_BOX);
}

#[test]
fn restyles_patch_the_new_members_as_fresh_compiles_write_them() {
    const CSS: &str = "#h { width: 100px; height: 40px } #h:hover { opacity: 0.5; orphans: 5; border-radius: 10px / 30px }
        #m:hover { isolation: isolate } #r { border-radius: 50% } #r:hover { border-radius: 25% / 10% }
        @media (max-width: 600px) { #w { widows: 3; will-change: opacity; border-radius: 4px 8px } }";
    const BODY: &str = "<div id=h>h</div><div id=m>m</div><div id=r>r</div><div id=w>w</div>";
    let mut p = compile(&html(CSS, BODY), options(800.0));
    for (target, hovered) in [("h", "#h:hover"), ("m", "#m:hover"), ("r", "#r:hover")] {
        let at = named(&p, target);
        p.apply_states(Some(at), None, None, false);
        match target {
            "h" => {
                assert!(marked(&p, "h"));
                assert_eq!(node(&p, "h").style.orphans, 5);
                assert_eq!(node(&p, "h").style.radii_y.top_left, 30.0);
            }
            "m" => assert!(marked(&p, "m")),
            _ => assert_eq!(lilyframe_compiler::node::corners_of(&node(&p, "r").radii_y_percent).top_left, 10.0),
        }
        let fresh = compile(&html(&CSS.replace(hovered, &format!("#{target}")), BODY), options(800.0));
        assert_eq!(shape(&p), shape(&fresh), "{target}");
        p.apply_states(None, None, None, false);
        assert_eq!(shape(&p), shape(&compile(&html(CSS, BODY), options(800.0))), "{target} left");
    }
    assert!(marked(&p, "r") == false);
    for width in [500.0, 800.0, 500.0] {
        p.resize(width, 600.0);
        assert_eq!(shape(&p), shape(&compile(&html(CSS, BODY), options(width))), "at {width}");
    }
    assert!(marked(&p, "w"));
    assert_eq!(node(&p, "w").style.widows, 3);
}

#[test]
fn baseline_source_says_which_baseline_is_on_the_line() {
    let p = page(
        "#f, #b, #i, #u { baseline-source: first } #l { baseline-source: last } #i * { baseline-source: inherit } #u { baseline-source: up }",
        "<div id=f></div><div id=l></div><button id=b>b</button><div id=i><p id=j>x</p></div><div id=u></div><div id=n></div>",
    );
    let flags = |name: &str| node(&p, name).style.baseline_flags.0;
    assert_eq!(["f", "l", "b", "i", "j", "u", "n"].map(flags), [8, 16, 13, 8, 8, 8, 0]);
}
