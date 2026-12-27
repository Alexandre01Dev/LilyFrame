//! clip-path shapes, backdrop-filter and mix-blend-mode (the C# host's ClipPathTests, BackdropFilterTests and
//! MixBlendModeTests: 9f49e900, db85b9ba, 75fb4adb, 41466609).
use lilyframe_compiler::clip_path::{CIRCLE, ClipLength, ClipPath, INSET, POLYGON};
use lilyframe_compiler::compiler::{CompileOptions, CompiledPage, compile};
use lilyframe_compiler::filter::FilterOpKind;

fn px(v: f64) -> ClipLength {
    ClipLength::new(v, 0.0)
}

fn pc(v: f64) -> ClipLength {
    ClipLength::new(0.0, v)
}

fn page(html: &str) -> CompiledPage {
    compile(html, CompileOptions { best_effort: true, ..CompileOptions::default() })
}

fn node<'a>(page: &'a CompiledPage, id: &str) -> &'a lilyframe_compiler::node::Node {
    &page.tree[page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"))]
}

#[test]
fn polygons_keep_pixels_and_percentages_apart_calc_adds_them() {
    let p = ClipPath::parse("polygon(evenodd, 50% 0, calc(100% - 14px) 100%, 0 calc(50% + 2px))", None).unwrap();
    assert_eq!(p.kind, POLYGON);
    assert!(p.even_odd);
    assert_eq!(p.values, vec![pc(50.0), px(0.0), ClipLength::new(-14.0, 100.0), pc(100.0), px(0.0), ClipLength::new(2.0, 50.0)]);
    // In a 200 × 100 box: x 100, 186, 0; y 0, 100, 52.
    assert!(p.svg(200.0, 100.0, None).contains("points=\"100,0 186,100 0,52 \""));
    assert!(p.svg(200.0, 100.0, None).contains("fill-rule=\"evenodd\""));
}

#[test]
fn circles_and_ellipses_take_their_sides_and_positions() {
    let c = ClipPath::parse("circle(40px at 60% 50%)", None).unwrap();
    assert_eq!(c.kind, CIRCLE);
    assert_eq!(c.values, vec![px(40.0), pc(60.0), pc(50.0)]);
    assert!(c.svg(200.0, 100.0, None).contains("cx=\"120\" cy=\"50\" r=\"40\""));
    // closest-side by default, from the centre: the nearer of 100 across and 50 down.
    assert!(ClipPath::parse("circle()", None).unwrap().svg(200.0, 100.0, None).contains("r=\"50\""));
    // farthest-side across from 30%: 140; closest-side down from 40%: 40.
    let e = ClipPath::parse("ellipse(farthest-side closest-side at 30% 40%)", None).unwrap();
    assert!(e.svg(200.0, 100.0, None).contains("rx=\"140\" ry=\"40\""));
    assert!(ClipPath::parse("circle(10px at left bottom)", None).unwrap().svg(200.0, 100.0, None).contains("cx=\"0\" cy=\"100\""));
    assert!(ClipPath::parse("circle(10px at bottom left)", None).unwrap().svg(200.0, 100.0, None).contains("cx=\"0\" cy=\"100\""));
}

#[test]
fn insets_xywh_and_rect_are_the_same_rounded_rectangle() {
    let inset = ClipPath::parse("inset(10px 20px round 16px)", None).unwrap();
    assert_eq!(inset.kind, INSET);
    assert_eq!(inset.values[..4], [px(10.0), px(20.0), px(10.0), px(20.0)]);
    assert!(inset.values[4..].iter().all(|r| *r == px(16.0)));
    // xywh(20px 10px 160px 80px) and rect(10px 180px 90px 20px) in a 200 × 100 box are inset(10px 20px).
    let svg = inset.svg(200.0, 100.0, None);
    assert_eq!(svg, ClipPath::parse("xywh(20px 10px 160px 80px round 16px)", None).unwrap().svg(200.0, 100.0, None));
    assert_eq!(svg, ClipPath::parse("rect(10px 180px 90px 20px round 16px)", None).unwrap().svg(200.0, 100.0, None));
    // Radii as border-radius gives them: two values, then a slash for the vertical ones.
    let corners = ClipPath::parse("inset(0 round 10px 30px / 20px 5px)", None).unwrap();
    assert_eq!(corners.values[4..], [px(10.0), px(20.0), px(30.0), px(5.0), px(10.0), px(20.0), px(30.0), px(5.0)]);
    // A corner without a radius is a line, not an arc.
    assert!(!ClipPath::parse("inset(5px)", None).unwrap().svg(200.0, 100.0, None).contains(" A"));
}

#[test]
fn a_path_keeps_its_commands_case() {
    let p = ClipPath::parse("path('m10,10 l130,20 z')", Some("path('M10,10 L130,20 Z')")).unwrap();
    assert_eq!(p.path.as_deref(), Some("M10,10 L130,20 Z"));
    assert_eq!(ClipPath::parse("path(\"M0,0 H5 Z\")", None), ClipPath::parse("path(\"M0,0 H5 Z\")", None));
}

#[test]
fn what_is_not_a_basic_shape_is_not_drawn() {
    for value in ["url(#squircle)", "shape(line to 100% 0%)", "polygon(0 0, 10px 10px)", "circle(-5px)", "inset(1px 2px 3px 4px 5px)", "sparkle(1)"] {
        assert!(ClipPath::parse(value, None).is_none(), "{value}");
    }
}

#[test]
fn a_shapes_lengths_are_in_the_elements_units() {
    let page = page("<!DOCTYPE html><html><head><style>#a { clip-path: polygon(0 1em, 100% 0, 100% 100%); font-size: 20px; }</style></head>\
                     <body><div id=\"a\">A</div></body></html>");
    assert_eq!(node(&page, "a").clip_path.as_ref().unwrap().values[1], px(20.0));
}

/// clip: rect() of some area on an absolutely positioned box (CSS 2 §11.1.2): drawn and hit as clip-path: rect() is,
/// its edges from the border box's top and left, auto at the box's edge. On a box in flow it does nothing; a
/// clip-path of the box's own is what is drawn.
#[test]
fn clip_rect_on_a_positioned_box_is_drawn_as_its_clip_path() {
    let page = page(
        "<!DOCTYPE html><html><head><style>\
         div { position: absolute; width: 200px; height: 100px }\
         #a { clip: rect(10px, 180px, auto, 20px) }\
         #b { position: static; clip: rect(10px, 180px, 90px, 20px) }\
         #c { clip: rect(10px 180px 90px 20px); clip-path: circle(10px) }\
         #d { position: fixed; clip: rect(1em auto auto auto); font-size: 20px }\
         </style></head><body><div id=\"a\">A</div><div id=\"b\">B</div><div id=\"c\">C</div><div id=\"d\">D</div></body></html>",
    );
    let a = node(&page, "a").clip_path.as_ref().expect("#a's clip");
    assert_eq!(a.kind, INSET);
    assert_eq!(a.values[..4], [px(10.0), ClipLength::new(-180.0, 100.0), pc(0.0), px(20.0)]);
    // The pointer finds it inside the rectangle only.
    assert!(a.holds(200.0, 100.0, 30.0, 50.0));
    assert!(!a.holds(200.0, 100.0, 190.0, 50.0) && !a.holds(200.0, 100.0, 30.0, 5.0));
    assert!(node(&page, "b").clip_path.is_none(), "a box in flow is not clipped");
    assert_eq!(node(&page, "c").clip_path.as_ref().unwrap().kind, CIRCLE);
    assert_eq!(node(&page, "d").clip_path.as_ref().expect("#d's clip").values[0], px(20.0));
}

#[test]
fn a_backdrop_filter_makes_a_layer_with_its_steps_and_its_opacity() {
    let page = page(
        "<!DOCTYPE html><html><head><style>\
         #a { backdrop-filter: blur(8px) saturate(1.8); background: rgba(255, 255, 255, 0.3); }\
         #b { backdrop-filter: grayscale(1) opacity(0.5); -webkit-backdrop-filter: none; }\
         #c { backdrop-filter: none; }\
         #d { backdrop-filter: url(#x) blur(2px); }\
         </style></head><body><div id=\"a\">A</div><div id=\"b\"></div><div id=\"c\">C</div><div id=\"d\">D</div></body></html>",
    );
    let a = node(&page, "a").backdrop.as_ref().expect("a backdrop");
    assert_eq!(a.filter.ops.len(), 2);
    assert_eq!(a.filter.ops[0].kind, FilterOpKind::Blur);
    assert_eq!(a.opacity, 1.0);
    // (Chromium knows no -webkit-backdrop-filter, which changes nothing.) Its opacity() the filtered picture's alpha; a transparent box still gets a fill command.
    let b = node(&page, "b");
    let backdrop = b.backdrop.as_ref().expect("b's backdrop");
    assert!((backdrop.opacity - 0.5).abs() < 1e-6);
    assert!(backdrop.filter.is_color_only());
    assert_eq!(b.style.rgba, 0x0000_0001);
    assert!(node(&page, "c").backdrop.is_none());
    assert!(page.elements.iter().any(|e| e.not_drawn.iter().any(|n| n == "backdrop-filter: url()")));
    assert!(!page.elements.iter().any(|e| e.not_drawn.iter().any(|n| n == "backdrop-filter")));
}

#[test]
fn a_mix_blend_mode_makes_a_layer_with_its_mode_not_inherited() {
    let page = page(
        "<!DOCTYPE html><html><head><style>\
         #a { mix-blend-mode: multiply; background: #a7c; }\
         #b { mix-blend-mode: color-dodge; }\
         #c { mix-blend-mode: luminosity; }\
         #d { mix-blend-mode: normal; }\
         #e { mix-blend-mode: plus-lighter; }\
         #f { mix-blend-mode: sideways; }\
         </style></head><body><div id=\"a\">A<span id=\"s\">S</span></div><div id=\"b\">B</div><div id=\"c\">C</div><div id=\"d\">D</div>\
         <div id=\"e\">E</div><div id=\"f\">F</div></body></html>",
    );
    assert_eq!(node(&page, "a").blend, 1);
    // Not inherited: what it holds blends inside its picture, normally.
    assert_eq!(node(&page, "s").blend, 0);
    assert_eq!(node(&page, "b").blend, 6);
    assert_eq!(node(&page, "c").blend, 15);
    assert_eq!(node(&page, "d").blend, 0);
    // plus-lighter is reported as not drawn, a screen in its place (a glow on black was a black square); a word that is no
    // mode is invalid (laid over as usual).
    assert_eq!(node(&page, "e").blend, 2);
    assert!(page.elements.iter().any(|e| e.not_drawn.iter().any(|n| n == "mix-blend-mode")));
    assert_eq!(node(&page, "f").blend, 0);
}

#[test]
fn a_pseudo_element_blends_too() {
    let page = page(
        "<!DOCTYPE html><html><head><style>#a { position: relative; }\
         #a::after { content: \"\"; position: absolute; inset: 0; background: #ff4f9a; mix-blend-mode: multiply; }\
         </style></head><body><div id=\"a\">A</div></body></html>",
    );
    assert_eq!(node(&page, "::after").blend, 1);
}

#[test]
fn a_pseudo_element_is_clipped_by_its_clip_path_too() {
    // VS Code's shoulder beside a connected tab: a shadow drawn by ::after, clipped to its box by clip-path: inset(0).
    let page = page(
        "<!DOCTYPE html><html><head><style>#a { position: relative; }         #a::after { content: \"\"; position: absolute; inset: 0; box-shadow: 20px 20px 0 10px #f00; clip-path: inset(0); }         #b::before { content: \"\"; display: block; height: 10px; background: #00f; clip-path: circle(4px at 50% 50%); }         #c::after { content: \"\"; position: absolute; inset: 0; background: #0f0; clip-path: none; }         </style></head><body><div id=\"a\">A</div><div id=\"b\">B</div><div id=\"c\">C</div></body></html>",
    );
    let pseudo: Vec<&lilyframe_compiler::node::Node> = page.tree.nodes.iter().filter(|n| matches!(n.name.as_deref(), Some("::after" | "::before"))).collect();
    assert_eq!(pseudo.len(), 3);
    let inset = pseudo.iter().find(|n| n.shadows.is_some()).unwrap().clip_path.as_ref().expect("the shadowed ::after's clip-path");
    assert_eq!(inset.kind, INSET);
    assert!(inset.values[..4].iter().all(|v| *v == px(0.0)));
    let circle = pseudo.iter().find(|n| n.name.as_deref() == Some("::before")).unwrap().clip_path.as_ref().expect("the ::before's clip-path");
    assert_eq!((circle.kind, circle.values[0]), (CIRCLE, px(4.0)));
    assert_eq!(pseudo.iter().filter(|n| n.clip_path.is_none()).count(), 1, "clip-path: none clips nothing");
}
