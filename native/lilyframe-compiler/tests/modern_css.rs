//! Modern CSS (2026-12-10): custom properties that refer to each other, cycles among them, CSS Values 4's math functions
//! in declarations, and border-shape (CSS Borders 4 §7) with a rounded polygon (CSS Shapes 1 §3.1), as a page sets them.
use lilyframe_compiler::clip_path::{corner_shape_inside, corner_shape_path, corner_shapes, corners_path, rounded_polygon_path, CORNERS, SHAPE, shape_box, split_shapes, BorderShape, ClipLength, ClipPath, POLYGON, ROUND_POLYGON};
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::{Control, Node};
use lilyframe_compiler::ui::*;

fn page(css: &str, body: &str) -> CompiledPage {
    let html = format!("<!doctype html><html><head><style>body {{ margin: 0 }} {css}</style></head><body>{body}</body></html>");
    compile(&html, CompileOptions { viewport_width: 800.0, viewport_height: 600.0, states: true, best_effort: true, ..CompileOptions::default() })
}

fn node<'a>(p: &'a CompiledPage, name: &str) -> &'a Node {
    let id = p.tree.descendants_and_self(p.root.unwrap()).into_iter().find(|&n| p.tree[n].name.as_deref() == Some(name));
    &p.tree[id.unwrap_or_else(|| panic!("no {name}"))]
}

fn px(v: f64) -> UiLength {
    UiLength { unit: UiLengthUnit::Points, reserved: 0, value: v }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

#[test]
fn custom_properties_refer_to_each_other_through_math_functions() {
    let p = page(
        ".a { font-size: 16px; --check: 1.5em; --gap: 0.25em; --r: calc(var(--check) / 2 + var(--gap)); \
              --c: calc(var(--r) * sqrt(2)); width: var(--c); height: calc(var(--c) * 2); }\
         .b { width: calc(pow(2, 5) * 1px); height: round(up, 10.2px, 4px); }\
         .c { width: calc(hypot(30px, 40px) + abs(-10px)); height: calc(100px * sin(30deg)); }\
         .d { width: max(10px, mod(25px, 7px) * 10); height: clamp(5px, 1px * exp(0) * 20, 15px); }",
        "<div id=a class=a></div><div id=b class=b></div><div id=c class=c></div><div id=d class=d></div>",
    );
    let a = &node(&p, "a").style;
    // --r = 24 / 2 + 4 = 16px, --c = 16√2.
    assert!(close(a.width.value, 16.0 * 2f64.sqrt()), "{:?}", a.width);
    assert!(close(a.height.value, 32.0 * 2f64.sqrt()), "{:?}", a.height);
    assert_eq!(node(&p, "b").style.width, px(32.0));
    assert_eq!(node(&p, "b").style.height, px(12.0));
    assert_eq!(node(&p, "c").style.width, px(60.0));
    assert!(close(node(&p, "c").style.height.value, 50.0));
    assert_eq!(node(&p, "d").style.width, px(40.0));
    assert_eq!(node(&p, "d").style.height, px(15.0));
}

#[test]
fn a_cycle_of_custom_properties_is_invalid_and_a_var_from_outside_takes_its_fallback() {
    let p = page(
        // --a and --b are a cycle: both invalid, --b's fallback inside it not taken.
        ".x { --a: var(--b); --b: var(--a, 7px); --ok: 12px; --bad: var(--none); }\
         #cycle { width: var(--a, 30px); height: var(--b, 40px); }\
         #invalid { width: var(--bad, 50px); height: var(--ok, 1px); }\
         #self { --s: calc(var(--s) + 1px); width: var(--s, 60px); }\
         #outside { --z: var(--a, 70px); width: var(--z); }",
        "<div class=x><div id=cycle></div><div id=invalid></div><div id=self></div><div id=outside></div></div>",
    );
    assert_eq!(node(&p, "cycle").style.width, px(30.0));
    assert_eq!(node(&p, "cycle").style.height, px(40.0));
    // A custom property that refers to an undefined one is invalid: the var()'s fallback.
    assert_eq!(node(&p, "invalid").style.width, px(50.0));
    assert_eq!(node(&p, "invalid").style.height, px(12.0));
    assert_eq!(node(&p, "self").style.width, px(60.0));
    // --z is outside the cycle: its var(--a, 70px) takes the fallback.
    assert_eq!(node(&p, "outside").style.width, px(70.0));
}

/// The card of the brief: a rounded notch in its top left corner around a badge.
const CARD: &str = ".card { font-size: 16px; width: 200px; height: 120px; background: #fff; border: 2px solid #333; border-radius: 12px; \
    --check: 1.5em; --gap: 0.25em; --r: calc(var(--check) / 2 + var(--gap)); --c: calc(var(--r) * sqrt(2)); \
    border-shape: polygon(round var(--r), 0 var(--c), var(--c) calc(var(--c) * 2), calc(var(--c) * 2) var(--c), var(--c) 0, \
    100% 0, 100% 100%, 0 100%); }";

#[test]
fn the_card_s_border_shape_is_a_rounded_polygon_stroked_by_its_border() {
    let p = page(CARD, "<div id=card class=card></div>");
    let card = node(&p, "card");
    let shape = card.border_shape.as_deref().expect("a border-shape");
    assert_eq!((shape.width, shape.rgba), (2.0, 0x3333_33FF));
    assert_eq!(shape.shape.kind, ROUND_POLYGON);
    let c = 16.0 * 2f64.sqrt();
    let v = &shape.shape.values;
    assert_eq!(v.len(), 1 + 2 * 7);
    assert!(close(v[0].px, 16.0), "radius {:?}", v[0]);
    assert!(close(v[2].px, c) && close(v[3].px, c) && close(v[4].px, 2.0 * c) && close(v[11].percent, 100.0));
    // Its radii ignored (CSS Borders 4 §7.5.1); a stacking context, drawn as a layer.
    assert_eq!(card.style.radii.top_left, 0.0);
    assert!(card.clip_path.is_none());
    let svg = shape.svg(200.0, 120.0, None, false);
    assert!(svg.contains("translate(1 1)") && svg.contains("stroke-width=\"2\"") && svg.contains(" A16,16 0 0 "), "{svg}");
}

#[test]
fn border_shape_none_and_what_does_not_parse_draw_a_box() {
    let p = page(
        "#none { border-shape: none } \
         #two { border: 4px solid red; border-shape: polygon(0 0, 100% 0, 50% 100%) polygon(10% 5%, 90% 5%, 50% 90%) } \
         #bad { border-shape: polygon(round -2px, 0 0, 1px 0, 0 1px) } \
         #box { border: 1px solid blue; border-shape: border-box circle(50%) }",
        "<div id=none></div><div id=two></div><div id=bad></div><div id=box></div>",
    );
    assert!(node(&p, "none").border_shape.is_none());
    assert!(node(&p, "two").border_shape.is_some());
    assert!(node(&p, "bad").border_shape.is_none());
    assert!(node(&p, "box").border_shape.is_some());
}

#[test]
fn a_clip_path_polygon_may_round_its_vertices_and_take_any_math() {
    let round = ClipPath::parse("polygon(evenodd round 10px, 0 0, 100% 0, calc((100% - 20px) / 2) 100%)", None).unwrap();
    assert_eq!((round.kind, round.even_odd), (ROUND_POLYGON, true));
    assert_eq!(round.values[0], ClipLength::new(10.0, 0.0));
    assert_eq!(round.values[5], ClipLength::new(-10.0, 50.0));
    let plain = ClipPath::parse("polygon(nonzero, 0 0, 10px 0, 0 10px)", None).unwrap();
    assert_eq!(plain.kind, POLYGON);
    // A round radius is a length, not a percentage; nothing else stands before the points.
    assert!(ClipPath::parse("polygon(round 10%, 0 0, 10px 0, 0 10px)", None).is_none());
    assert!(ClipPath::parse("polygon(round 2px 3px, 0 0, 10px 0, 0 10px)", None).is_none());
}

#[test]
fn each_vertex_s_rounding_is_clamped_to_half_its_shorter_side() {
    // A 10 × 10 square rounded by 100: each corner's arc takes half of each side, a radius of 5.
    let d = rounded_polygon_path(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)], 100.0);
    assert_eq!(d, "M0,5 A5,5 0 0 1 5,0 L5,0 A5,5 0 0 1 10,5 L10,5 A5,5 0 0 1 5,10 L5,10 A5,5 0 0 1 0,5 Z");
    // A right angle rounded by 2: tangent 2 from the vertex.
    let d = rounded_polygon_path(&[(0.0, 0.0), (100.0, 0.0), (0.0, 100.0)], 2.0);
    assert!(d.starts_with("M0,2 A2,2 0 0 1 2,0 L"), "{d}");
    // A concave vertex turns the other way (sweep 0).
    let d = rounded_polygon_path(&[(0.0, 0.0), (50.0, 0.0), (50.0, 50.0), (100.0, 50.0), (100.0, 100.0), (0.0, 100.0)], 4.0);
    assert!(d.contains("A4,4 0 0 0 54,50"), "{d}");
    // No radius: the polygon as it is.
    let shape = BorderShape { shape: ClipPath::parse("polygon(round 0px, 0 0, 10px 0, 0 10px)", None).unwrap(), ..Default::default() };
    assert!(shape.svg(10.0, 10.0, None, true).ends_with("</svg>"));
}

#[test]
fn two_shapes_fill_the_border_between_them_in_their_boxes() {
    let p = page(
        "#diamond { width: 100px; height: 80px; border: 10px solid crimson;             border-shape: polygon(50% 0%, 100% 50%, 50% 100%, 0% 50%) polygon(50% 10%, 90% 50%, 50% 90%, 10% 50%) }          #boxed { border: 4px solid; border-shape: content-box circle(50%) border-box inset(10%) }",
        "<div id=diamond></div><div id=boxed></div>",
    );
    let d = node(&p, "diamond").border_shape.as_deref().expect("two shapes");
    assert!(d.inner.is_some());
    assert_eq!(d.boxes, [shape_box::BORDER, shape_box::PADDING]);
    assert_eq!(d.borders, [10.0, 10.0, 10.0, 10.0]);
    assert_eq!(d.box_of(d.boxes[1], 120.0, 100.0), (10.0, 10.0, 100.0, 80.0));
    let svg = d.svg(120.0, 100.0, None, true);
    assert!(svg.contains("<mask id=\"lf-border-shape\"") && svg.contains("fill=\"#000\""), "{svg}");
    let b = node(&p, "boxed").border_shape.as_deref().expect("boxed");
    assert_eq!(b.boxes, [shape_box::CONTENT, shape_box::BORDER]);
    assert_eq!(split_shapes("circle(1px) circle(2px) circle(3px)").len(), 3);
    assert!(split_shapes("circle(1px) bogus").is_empty());
}

#[test]
fn a_border_shape_s_shadow_is_its_shape_moved_grown_and_blurred() {
    let shape = BorderShape { shape: ClipPath::parse("polygon(0 0, 100% 0, 0 100%)", None).unwrap(), width: 2.0, borders: [2.0; 4], ..Default::default() };
    let outer = shape.shadow_svg(100.0, 50.0, 20.0, None, 4.0, 6.0, 8.0, 3.0, false);
    assert!(outer.contains("stdDeviation=\"4\"") && outer.contains("translate(24 26)") && outer.contains("stroke-width=\"8\""), "{outer}");
    let inset = shape.shadow_svg(100.0, 50.0, 20.0, None, 0.0, 0.0, 0.0, 2.0, true);
    assert!(inset.contains("mask=\"url(#lf-inset)\"") && !inset.contains("feGaussianBlur"), "{inset}");
}

#[test]
fn shape_draws_its_commands_against_the_box() {
    let p = page(
        "#s { width: 200px; height: 100px; clip-path: shape(evenodd from 0 0, line to 100% 0, line by -50% 100%, close); }         #c { width: 200px; height: 100px; clip-path: shape(from 0 50%, curve to 100% 50% with 50% 0, hline to 0, vline by -10px); }         #a { width: 200px; height: 100px; clip-path: shape(from 0 0, arc to 100% 0 of 50% cw large rotate 30deg, close); }         #bad { width: 10px; height: 10px; clip-path: shape(line to 0 0); }",
        "<div id=s></div><div id=c></div><div id=a></div><div id=bad></div>",
    );
    let s = node(&p, "s").clip_path.as_deref().expect("shape()");
    assert_eq!(s.kind, SHAPE);
    assert!(s.even_odd);
    let svg = s.svg(200.0, 100.0, None);
    assert!(svg.contains("d=\"M0,0 L200,0 l-100,100 Z\""), "{svg}");
    let svg = node(&p, "c").clip_path.as_deref().unwrap().svg(200.0, 100.0, None);
    assert!(svg.contains("d=\"M0,50 Q100,0 200,50 H0 v-10\""), "{svg}");
    let svg = node(&p, "a").clip_path.as_deref().unwrap().svg(200.0, 100.0, None);
    // One radius both ways (50% of the width across, of the height down), rotated 30°, large, clockwise.
    assert!(svg.contains("d=\"M0,0 A100,50 30 1 1 200,0 Z\""), "{svg}");
    assert!(node(&p, "bad").clip_path.is_none());
}

#[test]
fn a_border_keeps_its_width_around_each_corner_shape() {
    // Edge 159: a box of 200 px, its radius 60 px, its border 20 px. Where the outer and the inner paths cross the diagonal
    // from the corner, and where the inner one meets the inside of the border's side.
    let length = |px: f64| ClipLength::new(px, 0.0);
    for (k, outer, inner, side) in [
        (4.0, 2.5, 21.7, 60.0), (2.0, 9.5, 26.4, 60.0), (1.0, 17.6, 31.7, 60.0), (0.5, 23.3, 37.4, 62.0), (0.0, 30.0, 44.1, 68.3), (-0.5, 36.8, 50.9, 73.4),
        (-1.0, 42.4, 56.6, 77.5), (-2.0, 50.5, 67.3, 79.9), (-3.0, 55.0, 73.4, 80.0), (f64::NEG_INFINITY, 60.0, 80.0, 80.0),
    ] {
        let shape = corner_shape_path([length(60.0); 4], [length(60.0); 4], [k; 4]);
        let inside = corner_shape_inside([length(60.0); 4], [length(60.0); 4], [k; 4], [20.0; 4], [20.0; 4]);
        let points = |path: &ClipPath| {
            let d = corners_path(&path.values, 200.0, 200.0);
            d.split(' ').filter_map(|w| w.trim_start_matches(['M', 'L']).split_once(',')).filter_map(|(x, y)| Some((x.parse::<f64>().ok()?, y.parse::<f64>().ok()?))).collect::<Vec<_>>()
        };
        // (Of a round one the arc says it: its ends alone are points.)
        let diagonal = |path: &ClipPath, radius: f64, from: f64| {
            let all = points(path);
            if k == 1.0 { return from + radius * (1.0 - 0.5f64.sqrt()); }
            all.iter().filter(|p| p.0 < 100.0 && p.1 < 100.0).min_by(|a, b| (a.0 - a.1).abs().total_cmp(&(b.0 - b.1).abs())).expect("a corner").0
        };
        assert!((diagonal(&shape, 60.0, 0.0) - outer).abs() < 0.7, "{k}: outer {} not {outer}", diagonal(&shape, 60.0, 0.0));
        assert!((diagonal(&inside, 40.0, 20.0) - inner).abs() < 0.7, "{k}: inner {} not {inner}", diagonal(&inside, 40.0, 20.0));
        let met = points(&inside).into_iter().filter(|p| p.0 < 100.0 && (p.1 - 20.0).abs() < 0.01).map(|p| p.0).fold(0.0, f64::max);
        assert!((met - side).abs() < 1.0, "{k}: met at {met}, not {side}");
    }
}

/// Between borders of other widths: where the inside of a corner leaves each of them, in pixels from the box's corner, as Edge 159
/// draws it (a radius of 200, a border of 40 above and of 120 beside; the ends of a full curve are under the borders).
#[test]
fn the_inside_of_a_corner_between_uneven_borders_is_as_edge_draws_it() {
    let length = |px: f64| ClipLength::new(px, 0.0);
    for (k, above, beside) in [(0.0, 224.5, 230.5), (0.5, 210.0, 207.0), (-0.5, 232.5, 255.0), (-1.0, 238.0, 277.0), (f64::NEG_INFINITY, 240.0, 320.0), (2.0, 200.0, 200.0)] {
        let inside = corner_shape_inside([length(200.0); 4], [length(200.0); 4], [k; 4], [120.0; 4], [40.0; 4]);
        let d = corners_path(&inside.values, 1000.0, 1000.0);
        let points: Vec<(f64, f64)> = d.split(' ').filter_map(|w| w.trim_start_matches(['M', 'L']).split_once(',')).filter_map(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?))).collect();
        let first: Vec<(f64, f64)> = points.into_iter().take_while(|p| p.0 < 500.0 && p.1 < 500.0).collect();
        let (side, top) = (first[0], *first.last().unwrap());
        assert!((side.0 - 120.0).abs() < 0.1 && (side.1 - beside).abs() < 3.0, "{k}: beside at {side:?}, not {beside}");
        assert!((top.1 - 40.0).abs() < 0.1 && (top.0 - above).abs() < 3.0, "{k}: above at {top:?}, not {above}");
    }
}

#[test]
fn corner_shape_keywords_are_superellipse_parameters() {
    assert_eq!(corner_shapes("round"), Some([1.0; 4]));
    assert_eq!(corner_shapes("bevel scoop"), Some([0.0, -1.0, 0.0, -1.0]));
    assert_eq!(corner_shapes("squircle notch superellipse(0.5)"), Some([2.0, f64::NEG_INFINITY, 0.5, f64::NEG_INFINITY]));
    assert_eq!(corner_shapes("square superellipse(-infinity) round bevel"), Some([f64::INFINITY, f64::NEG_INFINITY, 1.0, 0.0]));
    assert_eq!(corner_shapes("pointy"), None);
    assert_eq!(corner_shapes("round round round round round"), None);
}

#[test]
fn a_rounded_corner_that_is_not_round_is_drawn_as_a_border_shape() {
    let p = page(
        "div { width: 100px; height: 60px; border: 4px solid red; border-radius: 20px; }         #bevel { corner-shape: bevel; }         #one { corner-top-right-shape: scoop; }         #round { corner-shape: round; }         #square { border-radius: 0; corner-shape: bevel; }",
        "<div id=bevel></div><div id=one></div><div id=round></div><div id=square></div>",
    );
    let bevel = node(&p, "bevel").border_shape.as_deref().expect("bevel draws through a shape");
    assert_eq!(bevel.shape.kind, CORNERS);
    // (Of the corners alone: what passes the box is not cut by them, but where its `overflow` cuts it.)
    assert_eq!(bevel.boxes, [shape_box::CORNERS, shape_box::BORDER]);
    assert_eq!(bevel.width, 4.0);
    // Its own radii are drawn by the shape: the core's are gone.
    assert_eq!(node(&p, "bevel").style.radii.top_left, 0.0);
    let inner = bevel.inner.as_ref().unwrap();
    // (Its corners and the widths it is inside of: `a_border_keeps_its_width_around_each_corner_shape`.)
    assert_eq!((inner.values[0], inner.values[12]), (ClipLength::new(20.0, 0.0), ClipLength::new(4.0, 0.0)));
    // A bevel is a straight cut from one side to the other.
    let svg = bevel.shape.svg(108.0, 68.0, None);
    assert!(svg.contains("M0,20 L1.") || svg.contains("M0,20 L0"), "{svg}");
    assert!(svg.contains("L20,0") || svg.contains("L19.99"), "{svg}");
    let one = node(&p, "one").border_shape.as_deref().unwrap();
    assert_eq!(one.shape.values[8..12].iter().map(|l| l.px).collect::<Vec<_>>(), vec![1.0, -1.0, 1.0, 1.0]);
    assert!(node(&p, "round").border_shape.is_none());
    assert!(node(&p, "square").border_shape.is_none());
}

#[test]
fn container_queries_answer_against_the_nearest_container() {
    let p = page(
        ".wide { width: 600px; container-type: inline-size; container-name: card; }         .narrow { width: 300px; padding: 0 10px; border: 5px solid; box-sizing: border-box; container: side / inline-size; }         .sized { width: 50%; height: 200px; container-type: size; }         .item { height: 1px; }         @container (width > 400px) { .item { height: 2px; } }         @container card (400px <= inline-size <= 700px) { .item { width: 7px; } }         @container side (max-width: 300px) { .item { width: 9px; } }         @container (height > 100px) { .tall { height: 3px; } }         @container (orientation: landscape) and (min-width: 20em) { .land { height: 4px; } }         @container nothing (width > 0) { .item { min-height: 50px; } }",
        "<div class=wide><div id=a class=item></div><div class=narrow><div id=b class=item></div></div></div>         <div class=sized><div id=c class='item tall land'></div></div><div id=d class=item></div>",
    );
    // In a 600 px container.
    assert_eq!(node(&p, "a").style.height, px(2.0));
    assert_eq!(node(&p, "a").style.width, px(7.0));
    // Its nearest container is 300 - 2 × 10 - 2 × 5 = 270 px wide, named side: not over 400, side's query holds.
    assert_eq!(node(&p, "b").style.height, px(1.0));
    assert_eq!(node(&p, "b").style.width, px(9.0));
    // 400 × 200 (half the viewport's 800, its own height): both size queries hold.
    assert_eq!(node(&p, "c").style.height, px(4.0));
    // Outside any container: no query holds; no container named nothing.
    assert_eq!(node(&p, "d").style.height, px(1.0));
    assert_eq!(node(&p, "a").style.min_height, UiLength::Auto);
}

#[test]
fn a_height_query_on_an_inline_size_container_is_false() {
    let p = page(
        ".c { width: 500px; height: 300px; container-type: inline-size; } .x { height: 1px; } @container (height > 10px) { .x { height: 2px; } }",
        "<div class=c><div id=x class=x></div></div>",
    );
    assert_eq!(node(&p, "x").style.height, px(1.0));
}

#[test]
fn container_query_units_are_of_the_nearest_container() {
    let p = page(
        ".c { width: 400px; height: 100px; container-type: size; padding: 10px; }          .i { width: 500px; container-type: inline-size; }         #x { width: 50cqw; height: 50cqh; margin-left: 10cqmin; margin-top: 10cqmax; }         #y { width: 10cqi; height: 10cqb; }         #z { width: 10cqw; }",
        "<div class=c><div id=x></div><div class=i><div id=y></div></div></div><div id=z></div>",
    );
    let x = &node(&p, "x").style;
    assert_eq!(x.width, px(200.0));
    assert_eq!(x.height, px(50.0));
    assert_eq!(x.margin.left, px(10.0));
    assert_eq!(x.margin.top, px(40.0));
    // cqi from the inline-size container (500), cqb from the size one beyond it (100).
    assert_eq!(node(&p, "y").style.width, px(50.0));
    assert_eq!(node(&p, "y").style.height, px(10.0));
    // No container: the viewport's 800.
    assert_eq!(node(&p, "z").style.width, px(80.0));
}

fn schemed(dark: bool, css: &str, body: &str) -> CompiledPage {
    let html = format!("<!doctype html><html><head><style>body {{ margin: 0 }} {css}</style></head><body>{body}</body></html>");
    compile(&html, CompileOptions { viewport_width: 800.0, viewport_height: 600.0, color_scheme_dark: Some(dark), best_effort: true, ..CompileOptions::default() })
}

#[test]
fn light_dark_follows_the_element_s_used_colour_scheme() {
    let css = ":root { color-scheme: light dark; --fg: light-dark(#111111, #eeeeee); }               .a { background-color: light-dark(#ffffff, #000000); border: 1px solid var(--fg); }               .only-light { color-scheme: light; background-color: light-dark(rgb(1, 2, 3), rgb(4, 5, 6)); }               .only-dark { color-scheme: only dark; background-color: light-dark(red, rgb(0, 128, 0)); }               .normal { color-scheme: normal; background-color: light-dark(#0000ff, #ffff00); }";
    let body = "<div id=a class=a>a</div><div id=l class=only-light></div><div id=d class=only-dark></div><div id=n class=normal></div>";
    let light = schemed(false, css, body);
    let dark = schemed(true, css, body);
    assert_eq!(node(&light, "a").style.rgba, 0xFFFF_FFFF);
    assert_eq!(node(&dark, "a").style.rgba, 0x0000_00FF);
    assert_eq!(node(&light, "a").style.border_rgba, 0x1111_11FF);
    assert_eq!(node(&dark, "a").style.border_rgba, 0xEEEE_EEFF);
    // color-scheme: light offers no dark one; only dark, no light one; normal is light.
    assert_eq!(node(&dark, "l").style.rgba, 0x0102_03FF);
    assert_eq!(node(&light, "d").style.rgba, 0x0080_00FF);
    assert_eq!(node(&dark, "n").style.rgba, 0x0000_FFFF);
}

/// A text whose colour no rule gives is CanvasText (CSS Color 4 §6.2, `color`'s initial value): white where the root's used
/// colour scheme is dark, as Chromium's, so that a page of `color-scheme: light dark` reads on its dark background. What
/// is under the root inherits that colour, whatever scheme it takes (Edge 159; Chromium 152 kept the word).
#[test]
fn text_with_no_colour_given_follows_the_used_colour_scheme() {
    let css = ":root { color-scheme: light dark; } .light { color-scheme: light; } .given { color: rgb(1, 2, 3); } .inside { color-scheme: dark; } .dark { color-scheme: dark; }";
    let body = "<p id=t>text</p><p id=l class=light>light</p><p id=g class=given>given <span id=i class=inside>inside</span></p><p id=d class=dark>dark</p>";
    let text = |p: &CompiledPage, id: &str| {
        let n = p.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no {id}"));
        let leaf = p.tree.descendants_and_self(n).into_iter().find(|&c| p.tree[c].text.is_some()).unwrap();
        p.tree[leaf].text_style.rgba
    };
    let (light, dark) = (schemed(false, css, body), schemed(true, css, body));
    assert_eq!(text(&light, "t"), 0x0000_00FF);
    assert_eq!(text(&dark, "t"), 0xFFFF_FFFF);
    // Inherited from the root, in a scheme of its own.
    assert_eq!(text(&dark, "l"), 0xFFFF_FFFF);
    assert_eq!(text(&dark, "g"), 0x0102_03FF);
    assert_eq!(text(&dark, "i"), 0x0102_03FF);
    // The same the other way; at the root, `dark` alone makes it white without a dark platform.
    assert_eq!(text(&light, "d"), 0x0000_00FF);
    let only = schemed(false, ":root { color-scheme: dark }", "<p id=p>dark</p>");
    assert_eq!(text(&only, "p"), 0xFFFF_FFFF);
    let plain = schemed(true, "", "<p id=p>plain</p>");
    assert_eq!(text(&plain, "p"), 0x0000_00FF);
    // The window's canvas the page leaves to the host: Canvas's dark colour where the root's scheme is dark, white
    // otherwise; transparent stays transparent (an iframe, a windowless browser's frames).
    let canvas = |dark: bool, css: &str, given: u32| {
        let mut page = schemed(dark, css, "<p>x</p>");
        let root = lilyframe_compiler::site::viewport_root_in(&mut page, given, false).unwrap();
        page.tree[root].style.rgba
    };
    assert_eq!(canvas(true, ":root { color-scheme: light dark }", 0xFFFF_FFFF), 0x1212_12FF);
    assert_eq!(canvas(false, ":root { color-scheme: light dark }", 0xFFFF_FFFF), 0xFFFF_FFFF);
    assert_eq!(canvas(true, ":root { color-scheme: light dark }", 0), 0);
    assert_eq!(canvas(true, "", 0xFFFF_FFFF), 0xFFFF_FFFF);
    assert_eq!(canvas(true, ":root { color-scheme: dark; background: rgb(1, 2, 3) }", 0xFFFF_FFFF), 0x0102_03FF);
}

/// The system colours, a link and the browser's own controls in a dark used colour scheme, as Chromium has them.
#[test]
fn system_colours_links_and_controls_follow_the_used_colour_scheme() {
    let css = ":root { color-scheme: light dark; }
        #sys { background: Canvas; border: 1px solid ButtonText; outline: 2px solid LinkText; }
        #mix { background-color: color-mix(in srgb, CanvasText 50%, transparent); }
        #image { background: url(Canvas.png) Field; }
        .light { color-scheme: only light; background-color: Canvas; }";
    let body = "<div id=sys></div><div id=mix></div><div id=image></div><div id=light class=light></div><a id=a href=x>link</a>
        <button id=b>b</button><input id=f value=v><textarea id=t>t</textarea><select id=s><option>o</select><input id=c type=color>
        <input id=date type=date><input id=off type=date disabled><button id=own style='background: red'>b</button>";
    // (A select is the browser's own once its text can be measured.)
    let page = |dark: bool| {
        let html = format!("<!doctype html><html><head><style>body {{ margin: 0 }} {css}</style></head><body>{body}</body></html>");
        compile(&html, CompileOptions { viewport_width: 800.0, viewport_height: 600.0, color_scheme_dark: Some(dark), best_effort: true, text_width: Some(std::rc::Rc::new(|_, _, text| Some(text.len() as f64 * 8.0))), ..CompileOptions::default() })
    };
    let (light, dark) = (page(false), page(true));
    let rgba = |p: &CompiledPage, id: &str| node(p, id).style.rgba;
    let border = |p: &CompiledPage, id: &str| node(p, id).style.border_rgba;
    assert_eq!((rgba(&light, "sys"), border(&light, "sys")), (0xFFFF_FFFF, 0x0000_00FF));
    assert_eq!((rgba(&dark, "sys"), border(&dark, "sys")), (0x1212_12FF, 0xFFFF_FFFF));
    assert_eq!(node(&dark, "sys").outline.as_ref().map(|o| o.rgba), Some(0x9E9E_FFFF));
    assert_eq!((rgba(&light, "mix"), rgba(&dark, "mix")), (0x0000_0080, 0xFFFF_FF80));
    assert_eq!(rgba(&dark, "image"), 0x3B3B_3BFF);
    assert_eq!(rgba(&dark, "light"), 0xFFFF_FFFF);
    let ink = |p: &CompiledPage, id: &str| {
        let n = p.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap();
        p.tree.descendants_and_self(n).into_iter().find_map(|c| p.tree[c].text.is_some().then(|| p.tree[c].text_style.rgba)).unwrap()
    };
    assert_eq!((ink(&light, "a"), ink(&dark, "a")), (0x0000_EEFF, 0x9E9E_FFFF));
    assert_eq!((ink(&light, "b"), ink(&dark, "b")), (0x0000_00FF, 0xFFFF_FFFF));
    for (id, control, fill, edge) in [
        ("b", Control::Button, 0x6B6B_6BFF, 0xFFFF_FFFF),
        ("f", Control::TextField, 0x3B3B_3BFF, 0x8585_85FF),
        ("t", Control::TextArea, 0x3B3B_3BFF, 0x8585_85FF),
        ("s", Control::Select, 0x3B3B_3BFF, 0x8585_85FF),
        ("c", Control::ColorWell, 0x6B6B_6BFF, 0x8585_85FF),
        ("date", Control::TextField, 0x3B3B_3BFF, 0x8585_85FF),
        ("off", Control::TextField, 0x3B3B_3BFF, 0x7676_764D),
    ] {
        for page in [&light, &dark] {
            assert_eq!(node(page, id).control, control, "{id}");
        }
        assert_eq!((node(&light, id).control_dark, node(&dark, id).control_dark), (false, true), "{id}");
        assert_eq!((rgba(&dark, id), border(&dark, id)), (fill, edge), "{id}");
    }
    assert_eq!(node(&dark, "f").field.as_ref().unwrap().value_rgba, 0xFFFF_FFFF);
    // One the page paints is the page's box.
    assert_eq!((node(&dark, "own").control, rgba(&dark, "own")), (Control::None, 0xFF00_00FF));
}

/// `<meta name=color-scheme>` is what `color-scheme: normal` is; a page's own color-scheme wins over it.
#[test]
fn the_meta_color_scheme_is_the_page_s_normal() {
    let page = |meta: &str, css: &str| {
        let html = format!("<!doctype html><html><head>{meta}<style>#a {{ background: Canvas }} {css}</style></head><body><div id=a></div></body></html>");
        let p = compile(&html, CompileOptions { viewport_width: 800.0, viewport_height: 600.0, color_scheme_dark: Some(true), best_effort: true, ..CompileOptions::default() });
        node(&p, "a").style.rgba
    };
    let (canvas, white) = (0x1212_12FF, 0xFFFF_FFFF);
    assert_eq!(page("", ""), white);
    assert_eq!(page("<meta name=color-scheme content='light dark'>", ""), canvas);
    assert_eq!(page("<meta name=Color-Scheme content=dark>", "#a { color-scheme: normal }"), canvas);
    assert_eq!(page("<meta name=color-scheme content='only only'><meta name=color-scheme content='light dark'>", ""), canvas);
    assert_eq!(page("<meta name=color-scheme content='light dark'>", ":root { color-scheme: light }"), white);
    // color-scheme is inherited: unset is the parent's.
    assert_eq!(page("", ":root { color-scheme: dark } #a { color-scheme: unset }"), canvas);
}

#[test]
fn small_large_and_dynamic_viewport_units_are_of_their_viewports() {
    let html = "<!doctype html><html><head><style>body { margin: 0 }        #s { width: 10svw; height: 10svh; } #l { width: 10lvw; height: 10lvh; } #d { width: 10dvw; height: 10dvh; }        #v { width: 10vw; height: 10vh; } #m { width: 10svmin; height: 10lvmax; } #i { width: 10dvi; height: 10svb; }        </style></head><body><div id=s></div><div id=l></div><div id=d></div><div id=v></div><div id=m></div><div id=i></div></body></html>";
    let p = compile(
        html,
        CompileOptions {
            viewport_width: 400.0,
            viewport_height: 700.0,
            small_viewport: Some((400.0, 600.0)),
            large_viewport: Some((400.0, 800.0)),
            best_effort: true,
            ..CompileOptions::default()
        },
    );
    let size = |name: &str| (node(&p, name).style.width, node(&p, name).style.height);
    assert_eq!(size("s"), (px(40.0), px(60.0)));
    assert_eq!(size("l"), (px(40.0), px(80.0)));
    assert_eq!(size("d"), (px(40.0), px(70.0)));
    assert_eq!(size("v"), (px(40.0), px(80.0)));
    assert_eq!(size("m"), (px(40.0), px(80.0)));
    assert_eq!(size("i"), (px(40.0), px(60.0)));
}

#[test]
fn registered_custom_properties_inherit_compute_and_fall_back_as_registered() {
    let p = page(
        "@property --size { syntax: '<length>'; inherits: false; initial-value: 10px; }         @property --gap { syntax: '<length>'; inherits: true; initial-value: 3px; }         @property --tint { syntax: '<color>'; inherits: true; initial-value: red; }         @property --bad { syntax: '<length>'; inherits: false; }         .outer { --size: 50px; --gap: 2em; font-size: 10px; }         .inner { font-size: 20px; width: var(--size); height: var(--gap); }         .deep { width: var(--size); }         .invalid { --size: blue; --gap: blue; width: var(--size); height: var(--gap); }         .root-initial { width: var(--gap); background-color: var(--tint); }         .unregistered-bad { --bad: 7px; width: var(--bad, 1px); }",
        "<div class=outer><div id=inner class=inner><div id=deep class=deep></div></div><div id=invalid class=invalid></div></div>         <div id=r class=root-initial></div><div id=u class=unregistered-bad></div>",
    );
    // --size does not inherit: the inner element gets its initial 10px. --gap inherits as computed: 2em of the outer
    // element's 10px font is 20px, not the inner's 40px.
    assert_eq!(node(&p, "inner").style.width, px(10.0));
    assert_eq!(node(&p, "inner").style.height, px(20.0));
    // Below it, the initial value too (the inner element's, shared rather than written again).
    assert_eq!(node(&p, "deep").style.width, px(10.0));
    // Not of their syntax: --size its initial value, --gap its parent's.
    assert_eq!(node(&p, "invalid").style.width, px(10.0));
    assert_eq!(node(&p, "invalid").style.height, px(20.0));
    // Nothing declares them: the initial values.
    assert_eq!(node(&p, "r").style.width, px(3.0));
    assert_eq!(node(&p, "r").style.rgba, 0xFF00_00FF);
    // An @property without initial-value for a typed syntax is invalid: --bad is an ordinary custom property.
    assert_eq!(node(&p, "u").style.width, px(7.0));
}

#[test]
fn an_animated_registered_property_moves_what_reads_it() {
    let p = page(
        "@property --c { syntax: '<color>'; inherits: false; initial-value: black; }         @property --any { syntax: '*'; inherits: false; }         @keyframes tint { to { --c: rgb(200, 100, 0); } }         @keyframes plain { to { --any: red; } }         #a { width: 10px; height: 10px; --c: rgb(0, 0, 0); background-color: var(--c); animation: tint 1s linear; }         #b { width: 10px; height: 10px; background-color: var(--any, blue); animation: plain 1s; }",
        "<div id=a></div><div id=b></div>",
    );
    let a = node(&p, "a").motion.as_ref().and_then(|m| m.animations.as_ref()).expect("an animation of --c");
    let frames = &a[0].frames;
    assert_eq!(frames.len(), 17, "each interval sampled");
    assert_eq!(frames[0].rgba, 0x0000_00FF);
    assert_eq!(frames[8].offset, 0.5);
    assert_eq!(frames[8].rgba, 0x6432_00FF);
    assert_eq!(frames[16].rgba, 0xC864_00FF);
    // The universal syntax does not interpolate: it switches halfway, as one that is not registered.
    let b = node(&p, "b").motion.as_ref().and_then(|m| m.animations.as_ref()).expect("an animation of --any");
    let any = b[0].discrete.iter().find(|d| d.property == "--any").expect("given to what reads it");
    // (Eased: past halfway before the half of its time.)
    assert_eq!([0.0, 0.2, 0.6].map(|at| any.at(at, None)), [None, None, Some("red".into())]);
}

#[test]
fn logical_properties_follow_the_writing_mode_and_the_direction() {
    let p = page(
        "div { width: 50px; height: 50px; border: 0 solid; }         #v { writing-mode: vertical-rl; margin-inline-start: 1px; padding-block-start: 2px; inline-size: 30px;              border-start-start-radius: 3px; border-start-end-radius: 4px; overflow-block: hidden; }         #r { margin-inline: 5px 6px; border-start-start-radius: 7px; float: inline-start; }         #lr { writing-mode: vertical-lr; border-end-end-radius: 8px; padding-block-end: 9px; }         #k { writing-mode: vertical-rl; border-radius: 20px; corner-start-start-shape: bevel; }         #kr { border-radius: 20px; corner-start-end-shape: scoop; }",
        "<div id=v></div><div dir=rtl><div id=r></div><div id=kr></div></div><div id=lr></div><div id=k></div>",
    );
    let v = &node(&p, "v").style;
    // vertical-rl: the inline start is the top, the block start the right, the inline size the height.
    assert_eq!((v.margin.top, v.padding.right, v.height), (px(1.0), px(2.0), px(30.0)));
    assert_eq!((v.radii.top_right, v.radii.bottom_right), (3.0, 4.0));
    let r = &node(&p, "r").style;
    // Right to left (dir=rtl): the inline start is the right.
    assert_eq!((r.margin.right, r.margin.left), (px(5.0), px(6.0)));
    assert_eq!(r.radii.top_right, 7.0);
    assert_eq!(r.float, UiFloat::Right);
    let lr = &node(&p, "lr").style;
    // vertical-lr: the block end is the right, the inline end the bottom.
    assert_eq!(lr.radii.bottom_right, 8.0);
    assert_eq!(lr.padding.right, px(9.0));
    // corner-shape's logical longhands turn as the radii do: start-start is the top right in vertical-rl.
    let k = node(&p, "k").border_shape.as_deref().expect("a bevelled corner");
    assert_eq!(k.shape.values[8..12].iter().map(|l| l.px).collect::<Vec<_>>(), vec![1.0, 0.0, 1.0, 1.0]);
    let kr = node(&p, "kr").border_shape.as_deref().expect("a scooped corner");
    // start-end in right to left is the top left.
    assert_eq!(kr.shape.values[8], ClipLength::new(-1.0, 0.0));
}

#[test]
fn text_wrap_balance_and_pretty_reach_the_core() {
    let p = page(
        "h1 { text-wrap: balance; } p { text-wrap: pretty; } .later { text-wrap: wrap; text-wrap-style: balance; } .reset { text-wrap-style: pretty; text-wrap: wrap; }",
        "<h1 id=h>a title</h1><p id=p>text</p><p id=l class=later>x</p><p id=r class=reset>y</p>",
    );
    let flags = |id: &str| node(&p, id).style.text_flags.0 >> 19;
    assert_eq!((flags("h"), flags("p"), flags("l"), flags("r")), (1, 2, 1, 0));
}

#[test]
fn starting_style_is_what_a_first_style_transitions_from() {
    let p = page(
        "#s { width: 10px; height: 10px; background-color: rgb(0, 0, 255); opacity: 1; transition: opacity 0.5s 0.1s, background-color 1s; }\
         @starting-style { #s { opacity: 0; background-color: rgb(255, 0, 0); } }\
         #n { width: 10px; height: 10px; opacity: 1; }\
         @starting-style { #n { opacity: 0; } }",
        "<div id=s></div><div id=n></div>",
    );
    let a = node(&p, "s").motion.as_ref().and_then(|m| m.animations.as_ref()).expect("entry animations");
    assert_eq!(a.len(), 2, "one per timing: {:?}", a.iter().map(|a| (a.duration, a.delay)).collect::<Vec<_>>());
    let fade = a.iter().find(|a| a.duration == 500.0).expect("the opacity's");
    assert_eq!((fade.delay, fade.fill), (100.0, lilyframe_compiler::motion::Fill::Backwards));
    assert_eq!((fade.frames[0].opacity, fade.frames[1].opacity), (0.0, 1.0));
    let tint = a.iter().find(|a| a.duration == 1000.0).expect("the colour's");
    assert_eq!((tint.frames[0].rgba, tint.frames[1].rgba), (0xFF00_00FF, 0x0000_FFFF));
    // Without a transition, the starting style changes nothing.
    assert!(node(&p, "n").motion.as_ref().and_then(|m| m.animations.as_ref()).is_none());
}

#[test]
fn a_resize_restyles_what_a_container_holds_and_leaves_what_no_container_holds() {
    let mut p = page(
        ".c { width: 50%; container-type: inline-size; } .x { height: 1px; } @container (width > 300px) { .x { height: 2px; } }",
        "<div class=c><div id=in class=x></div></div><div id=out class=x></div>",
    );
    // A 400 px container at 800: the query holds; outside any container it never does.
    assert_eq!(node(&p, "in").style.height, px(2.0));
    assert_eq!(node(&p, "out").style.height, px(1.0));
    let out = p.tree.descendants_and_self(p.root.unwrap()).into_iter().find(|&n| p.tree[n].name.as_deref() == Some("out")).unwrap();
    let (_, patched) = p.resize(500.0, 600.0);
    // 250 px now: what the container holds is computed again; the element under no container is not touched.
    assert_eq!(node(&p, "in").style.height, px(1.0));
    assert_eq!(node(&p, "out").style.height, px(1.0));
    assert!(!patched.contains(&out), "the element under no container was restyled by the resize");
    p.resize(800.0, 600.0);
    assert_eq!(node(&p, "in").style.height, px(2.0));
}

/// `@container` inside `@function` (CSS Mixins 1 §2.1): the container of the element that calls it, or of its pseudo-element's
/// element; without one, its rules are left out.
#[test]
fn a_function_asks_the_container_of_what_calls_it() {
    let p = page(
        "@function --w() { result: 1px; @container (width > 300px) { result: 2px } @container named (width > 100px) { result: 3px } }\
         .big { container-type: inline-size; width: 400px } .small { container: named / inline-size; width: 200px }\
         i, .p::before { display: block; margin-left: --w() } .p::before { content: '' }",
        "<i id=out></i><div class=big><i id=in></i><div class=small><i id=deep></i></div></div><div class='big p' id=p></div>",
    );
    let left = |name: &str| node(&p, name).style.margin.left.value;
    assert_eq!((left("out"), left("in"), left("deep")), (1.0, 2.0, 3.0));
    let before = p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("::before")).expect("a pseudo-element");
    assert_eq!(before.style.margin.left.value, 2.0);
}

/// `mask-mode: luminance`: a gradient's colours become as opaque as they are light, a picture's layer says so to the host.
#[test]
fn a_mask_may_be_by_its_light() {
    use lilyframe_compiler::node::MASK_LUMINANCE;
    let p = page(
        "div { width: 9px; height: 9px } #g { mask-image: linear-gradient(#000, #0f0, rgba(255, 255, 255, .5)); mask-mode: luminance }\
         #s { mask: linear-gradient(red, blue) luminance, url(a.png) } #p { mask-image: url(a.png); mask-mode: luminance } #a { mask-image: linear-gradient(red, blue); mask-mode: alpha }",
        "<div id=g></div><div id=s></div><div id=p></div><div id=a></div>",
    );
    let mask = |name: &str| node(&p, name).mask.as_deref().cloned();
    let light = mask("g").expect("a mask").address;
    assert!(light.contains("#ffffff00") && light.contains("#ffffffb6") && light.contains("#ffffff80"), "{light}");
    let two = mask("s").expect("a mask");
    assert!(two.address.contains("#ffffff36") || two.under.as_deref().is_some_and(|under| under.address.contains("#ffffff36")), "{two:?}");
    assert!(mask("p").is_none_or(|picture| picture.composite & MASK_LUMINANCE != 0));
    assert!(mask("a").expect("a mask").address.contains("#ff0000ff"));
}

/// A gradient as a list's marker: a square of half the font's ascent.
#[test]
fn a_gradient_marks_a_list() {
    let p = page("li { font: 20px serif; list-style-image: linear-gradient(red, blue) }", "<ul><li id=a>x</li></ul>");
    let marker = p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("::marker") && n.background.is_some()).expect("a marker with a picture");
    assert!(lilyframe_compiler::gradient::is_gradient(&marker.background.as_deref().unwrap().address));
    let (w, h) = (marker.style.width.value, marker.style.height.value);
    assert!(w == h && w > 5.0 && w < 12.0, "{w} by {h}");
}

/// The rules in the gaps of a grid, of a flex box and of columns: read for the host where the core has none of its own.
#[test]
fn a_box_with_rules_in_its_gaps_has_them_for_the_host() {
    let p = page(
        "#grid { display: grid; gap: 10px; rule: 2px solid red } #flex { display: flex; column-rule: 3px dotted } #none { display: grid; column-rule-color: red }\
         #plain { columns: 3; column-rule: 1px solid red } #list { columns: 3; column-gap: 8px; column-rule: 1px solid red, 2px solid blue } #block { rule: 2px solid red }",
        "<p id=grid></p><p id=flex></p><p id=none></p><p id=plain></p><p id=list></p><p id=block></p>",
    );
    let rules = |name: &str| node(&p, name).gap_rules.is_some();
    assert_eq!(["grid", "flex", "none", "plain", "list", "block"].map(rules), [true, true, false, false, true, false]);
    assert_eq!(node(&p, "list").gap_rules.as_deref().unwrap().gap, Some(8.0));
    assert_eq!(node(&p, "plain").multicol.as_deref().unwrap().rule_width, 1.0);
    assert_ne!(node(&p, "grid").style.rgba & 0xFF, 0, "a fill command, where the host draws them");
}

/// `@view-transition { navigation: auto }` (CSS View Transitions 2 §2.2): the last rule that holds, and its types.
#[test]
fn a_page_says_whether_its_navigations_have_a_view_transition() {
    let says = |css: &str| page(css, "").navigation_transition();
    let kept = |css: &str| {
        let html = format!("<!doctype html><style>{css}</style><p>x");
        let p = compile(&html, CompileOptions { viewport_width: 800.0, viewport_height: 600.0, keep_compilation: true, ..CompileOptions::default() });
        p.navigation_transition()
    };
    let _ = says;
    assert_eq!(kept("p { color: red }"), None);
    assert_eq!(kept("@view-transition { navigation: auto }").as_deref(), Some(""));
    assert_eq!(kept("@view-transition { navigation: auto; types: slide deep }").as_deref(), Some("slide deep"));
    assert_eq!(kept("@view-transition { navigation: auto } @media (min-width: 9000px) { @view-transition { navigation: none } }").as_deref(), Some(""));
    assert_eq!(kept("@view-transition { navigation: auto } @view-transition { navigation: none }"), None);
}

/// `revert-rule` where a variable is none leaves what the rules under its own gave (Edge 159).
#[test]
fn a_rule_rolled_back_by_a_variable_leaves_the_others() {
    let p = page("#a { width: 30px } div { height: 20px } #a { width: var(--none, revert-rule); height: var(--none, revert-rule) }", "<div id=a></div>");
    let style = &node(&p, "a").style;
    assert_eq!((style.width, style.height), (px(30.0), px(20.0)));
}

/// Two scopes of the same declarations are two scopes: the second's box does not find the first's anchor.
#[test]
fn alike_sisters_have_each_their_own_scope_of_anchors() {
    let p = page(".s { anchor-scope: --n } .a { anchor-name: --n } .t { position: absolute; left: anchor(--n right, 1px) }", "<div class=s><i class=t id=t>x</i><i class=a id=a>x</i></div><div class=s><i class=t id=u>x</i><i class=a id=b>x</i></div>");
    let names = |id: &str| node(&p, id).anchor.as_ref().map(|spec| spec.names.clone()).unwrap_or_default();
    assert!(names("a").len() == 1 && names("a") != names("b"), "{:?} {:?}", names("a"), names("b"));
}

/// `alpha()`: read back as Edge 159 writes it, and drawn; the element's own colour in it too.
#[test]
fn a_colour_takes_another_alpha() {
    use lilyframe_compiler::cascade::supports;
    let html = |css: &str, body: &str| format!("<!doctype html><style>{css}</style>{body}");
    let options = CompileOptions { viewport_width: 800.0, viewport_height: 600.0, states: true, keep_compilation: true, ..CompileOptions::default() };
    let html = html("#a { color: rgb(10, 20, 30); background-color: alpha(from currentcolor / .5) } #b { background-color: alpha(from oklch(.7 .1 200) / .3); fill: rgb(from currentcolor r g b / .5) }", "<div id=a>x</div><div id=b>y</div>");
    let mut p = compile(&html, options);
    let mut read = |id: &str, property: &str| {
        let element = p.dom.find_by_id(lilyframe_compiler::html::DOCUMENT, id).unwrap();
        p.resolved_style(element, None, None, Some(property)).unwrap()[0].1.clone()
    };
    assert_eq!(read("a", "background-color"), "color(srgb 0.0392157 0.0784314 0.117647 / 0.5)");
    assert_eq!(read("b", "background-color"), "oklch(0.7 0.1 200 / 0.3)");
    assert_eq!(read("b", "fill"), "color(srgb 0 0 0 / 0.5)");
    assert!(supports("(color: alpha(from red / 50%))") && supports("(color: alpha(from red / calc(alpha / 2)))"));
    for wrong in ["alpha(from red)", "alpha(red)", "alpha(from red / r)", "alpha(from red .5)"] {
        assert!(!supports(&format!("(color: {wrong})")), "{wrong}");
    }
}
