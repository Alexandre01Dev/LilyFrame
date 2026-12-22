//! Motion path (CSS Motion Path 1) as the compiler gives it: a path of the box's own in its transformation, one of its
//! containing block's box for the host to place; `transform-box` for what they turn about.
use lilyframe_compiler::compiler::motion_path::{Shape, Start, Track};
use lilyframe_compiler::compiler::transform::TransformSource;
use lilyframe_compiler::compiler::{CompileOptions, compile};
use lilyframe_compiler::ui::UiTransform;

fn of(css: &str, before: &str) -> (UiTransform, Option<TransformSource>) {
    let html = format!("<!DOCTYPE html><html><head><style>#a {{ width: 100px; height: 40px; {css} }}</style></head><body>{before}<div id=\"a\"></div></body></html>");
    let page = compile(&html, CompileOptions { best_effort: true, viewport_width: 400.0, viewport_height: 300.0, ..CompileOptions::default() });
    let node = page.tree.nodes.iter().find(|n| n.name.as_deref() == Some("a")).unwrap();
    (node.style.transform, node.transform_source.as_deref().cloned())
}

/// Where a point of the 100 × 40 box is drawn.
fn drawn(t: UiTransform, x: f64, y: f64) -> (f64, f64) {
    let round = |v: f64| (v * 1000.0).round() / 1000.0 + 0.0;
    (round(t.a * x + t.c * y + t.e + t.ew * 100.0 + t.eh * 40.0), round(t.b * x + t.d * y + t.f + t.fw * 100.0 + t.fh * 40.0))
}

#[test]
fn a_box_is_where_its_path_is_and_turns_with_it() {
    // Its middle, its transform-origin, on the path; turned as it goes down.
    let (t, _) = of("offset-path: path('M 30 0 V 200'); offset-distance: 25%", "");
    assert_eq!((drawn(t, 50.0, 20.0), drawn(t, 100.0, 20.0)), ((30.0, 50.0), (30.0, 100.0)));
    // Its anchor instead, not turned, then its own transform.
    let (t, _) = of("offset: path('M 30 0 V 200') 50px 0deg / left top; transform: translate(5px)", "");
    assert_eq!((drawn(t, 0.0, 0.0), drawn(t, 100.0, 40.0)), ((35.0, 50.0), (135.0, 90.0)));
    // Its zoom is the path's too.
    let (t, _) = of("zoom: 2; offset: path('M 30 0 V 200') 50px 0deg / left top", "");
    assert_eq!(drawn(t, 0.0, 0.0), (60.0, 100.0));
    // `none`, an invalid path: not transformed.
    assert!(of("offset-path: none; offset-distance: 5px", "").0.is_none());
    assert!(of("offset-path: path('L 1 1')", "").0.is_none());
}

#[test]
fn a_path_may_be_an_svg_shape_of_the_page() {
    let svg = "<svg><rect id=\"r\" x=\"10\" width=\"100\" height=\"50\"/><circle id=\"c\" cx=\"50\" cy=\"50\" r=\"40\"/><polyline id=\"p\" points=\"0,0 0,60\"/><g id=\"g\"/></svg>";
    let at = |path: &str| drawn(of(&format!("offset: url({path}) 25% 0deg / 0 0"), svg).0, 0.0, 0.0);
    assert_eq!((at("#r"), at("'#c'"), at("#p")), ((85.0, 0.0), (50.0, 90.0), (0.0, 15.0)));
    // None by that name, one that is no shape: a path of one point, 0 0, a transformation still.
    assert_eq!((at("#none"), at("#g")), ((0.0, 0.0), (0.0, 0.0)));
}

#[test]
fn a_path_of_the_containing_block_waits_for_its_layout() {
    let (t, source) = of("offset-path: ray(45deg sides) padding-box; offset-position: 10px 20%", "");
    assert_eq!(t, UiTransform::IDENTITY);
    let contained = source.unwrap().offset.unwrap().contained.unwrap();
    assert!(matches!(contained.shape, Shape::Ray { contain: false, at: None, .. }) && contained.coord_box == 1);
    assert!(matches!(contained.position, Start::At(x, y) if x.points == 10.0 && y.fraction == 0.2));
    let (_, source) = of("offset-path: circle(2em)", "");
    assert!(matches!(source.unwrap().offset.unwrap().contained.unwrap().shape, Shape::Basic { centred: false, path } if path.values[0].px == 32.0));
}

#[test]
fn an_animation_of_the_distance_follows_the_path() {
    let html = "<!DOCTYPE html><html><head><style>@keyframes go { from { offset-distance: 0 } to { offset-distance: 100% } }\
        #a { width: 100px; height: 40px; offset-path: path('M 0 0 H 100 V 100'); offset-rotate: 0deg; animation: go 1s linear }</style></head>\
        <body><div id=\"a\"></div></body></html>";
    let page = compile(html, CompileOptions { best_effort: true, viewport_width: 400.0, viewport_height: 300.0, ..CompileOptions::default() });
    let node = page.tree.nodes.iter().find(|n| n.name.as_deref() == Some("a")).unwrap();
    let animation = &node.motion.as_ref().unwrap().animations.as_ref().unwrap()[0];
    let middle = |p: f64| drawn(animation.at(p).transform, 50.0, 20.0);
    assert_eq!((middle(0.25), middle(0.5), middle(0.75)), ((50.0, 0.0), (100.0, 0.0), (100.0, 50.0)));
    assert!(matches!(node.transform_source.as_ref().unwrap().offset.as_ref().unwrap().track, Some(Track::Path { .. })));
}

#[test]
fn a_transform_may_be_about_the_content_box() {
    // `transform-box: content-box`: the origin and the percentages of the 50 × 40 box after a border of 30 and a
    // padding of 20.
    let (t, _) = of("border-left: 30px solid; padding-left: 20px; box-sizing: border-box; transform-box: content-box; transform-origin: 0 0; transform: translate(50%) scale(2)", "");
    assert_eq!((drawn(t, 50.0, 0.0), drawn(t, 60.0, 0.0)), ((75.0, 0.0), (95.0, 0.0)));
    let (t, _) = of("border-left: 30px solid; box-sizing: border-box; transform-box: border-box; transform-origin: 0 0; transform: scale(2)", "");
    assert_eq!(drawn(t, 50.0, 0.0), (100.0, 0.0));
}
