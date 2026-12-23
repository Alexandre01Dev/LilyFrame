//! Borders, outlines and the rules between columns: whole pixels of the screen, the page zoomed as it is, rounded down and
//! never under one. The widths are Edge 159's computed ones (2026-12-23, Windows), at each zoom of the page; at 125 and
//! 150 % those of a screen of that scale (`--force-device-scale-factor`) are the same.
use lilyframe_compiler::compiler::{CompileOptions, CompiledPage, DomChanges, compile};

#[path = "support/in_place.rs"]
#[allow(dead_code)]
mod in_place;

const ASKED: [f64; 11] = [0.3, 0.5, 0.8, 1.0, 1.3, 1.5, 1.7, 2.0, 2.5, 3.0, 5.0];
/// In the screen's pixels.
const EDGE: [(f64, [i32; 11]); 6] = [
    (1.0, [1, 1, 1, 1, 1, 1, 1, 2, 2, 3, 5]),
    (0.9, [1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 4]),
    (1.1, [1, 1, 1, 1, 1, 1, 1, 2, 2, 3, 5]),
    (1.25, [1, 1, 1, 1, 1, 1, 2, 2, 3, 3, 6]),
    (1.5, [1, 1, 1, 1, 1, 2, 2, 3, 3, 4, 7]),
    (2.0, [1, 1, 1, 2, 2, 3, 3, 4, 5, 6, 10]),
];
const OFFSETS: [f64; 8] = [-0.3, -0.5, -1.0, -1.5, -2.0, -3.0, 0.0, 0.4];
const EDGE_OFFSETS: [(f64, [i32; 8]); 4] =
    [(1.0, [-1, -1, -1, -1, -2, -3, 0, 1]), (1.25, [-1, -1, -1, -1, -2, -3, 0, 1]), (1.5, [-1, -1, -1, -2, -3, -4, 0, 1]), (0.9, [-1, -1, -1, -1, -1, -2, 0, 1])];

fn page(ratio: Option<f64>) -> CompiledPage {
    let mut html = String::from("<!DOCTYPE html><html><body>");
    for (i, w) in ASKED.iter().enumerate() {
        html += &format!("<div id=b{i} style='border: {w}px solid; outline: {w}px solid; columns: 2; column-rule: {w}px solid'>x</div>");
    }
    for (i, o) in OFFSETS.iter().enumerate() {
        html += &format!("<div id=o{i} style='outline: 1px solid; outline-offset: {o}px'>x</div>");
    }
    compile(&html, CompileOptions { viewport_width: 1000.0, viewport_height: 800.0, best_effort: true, keep_compilation: true, states: true, pixel_ratio: ratio, ..CompileOptions::default() })
}

fn drawn(page: &CompiledPage, ratio: f64) -> ([[i32; 11]; 3], [i32; 8]) {
    let node = |id: String| page.tree.nodes.iter().find(|n| n.name.as_deref() == Some(&id)).unwrap();
    let pixels = |w: f64| {
        assert!((w * ratio - (w * ratio).round()).abs() < 1e-6, "{w} at {ratio}: no whole pixels");
        (w * ratio).round() as i32
    };
    let lines = |of: &dyn Fn(&lilyframe_compiler::node::Node) -> f64| std::array::from_fn(|i| pixels(of(node(format!("b{i}")))));
    (
        [lines(&|n| n.style.border.top), lines(&|n| n.outline.as_ref().unwrap().width), lines(&|n| n.multicol.as_ref().unwrap().rule_width)],
        std::array::from_fn(|i| pixels(node(format!("o{i}")).outline.as_ref().unwrap().offset)),
    )
}

#[test]
fn lines_are_whole_pixels_of_the_screen() {
    for (ratio, widths) in EDGE {
        let (lines, offsets) = drawn(&page(Some(ratio)), ratio);
        assert_eq!(lines, [widths; 3], "at {ratio}");
        if let Some((_, edge)) = EDGE_OFFSETS.iter().find(|(r, _)| *r == ratio) {
            assert_eq!(offsets, *edge, "at {ratio}");
        }
    }
}

/// The page opened at 100 %, zoomed, then back: as it is opened so.
#[test]
fn a_zoom_changes_them() {
    let mut p = page(None);
    let still = drawn(&p, 1.0);
    for (ratio, widths) in EDGE {
        p.set_pixel_ratio(ratio);
        assert_eq!(drawn(&p, ratio).0, [widths; 3], "at {ratio}");
        assert_eq!(p.pixel_ratio_asked(), Some(ratio).filter(|r| r.fract() != 0.0));
    }
    p.set_pixel_ratio(1.0);
    assert_eq!(drawn(&p, 1.0), still);
}

/// What a script adds to a zoomed page is of the same pixels as what was there.
#[test]
fn a_box_a_script_adds_has_them_too() {
    let mut p = page(None);
    p.set_pixel_ratio(1.25);
    let body = p.dom.nodes.iter().position(|e| e.tag == "body").unwrap();
    let added = in_place::element(&mut p.dom, "div", &[("id", "added"), ("style", "border: 2px solid")], Some("x"));
    p.dom.add(body, added);
    p.restructure(&DomChanges { parents: [body].into(), ..Default::default() }).expect("in place");
    let border = p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("added")).unwrap().style.border.top;
    assert!((border - 1.6).abs() < 1e-9, "{border}");
    assert_eq!(drawn(&p, 1.25).0, [EDGE[3].1; 3]);
}
