//! The vertical radii's percentages from the bundle (document ABI 45, format 14, prop 52 RADII_Y_PERCENT): read into the
//! node beside the horizontal ones, written whenever a box has a percentage on either axis, absent otherwise (a host
//! applies an older bundle's horizontal percentages to both axes). Their resolution and drawing are the view's
//! (lily/host-abi45's Node::radii_xy).
use lilyframe_compiler::compiler::{compile, CompileOptions};
use lilyframe_compiler::record::record;
use lilyframe_host::page::Node;
use std::collections::HashMap;

fn node_of(css: &str) -> Node {
    let page = compile(
        &format!("<!doctype html><style>body {{ margin: 0 }} #t {{ width: 200px; height: 100px; {css} }}</style><body><div id=t></div>"),
        CompileOptions { viewport_width: 800.0, viewport_height: 600.0, ..CompileOptions::default() },
    );
    let id = page.tree.descendants_and_self(page.root.unwrap()).into_iter().find(|&n| page.tree[n].name.as_deref() == Some("t")).unwrap();
    Node::from_record(&record(&page.tree, id, &HashMap::new())).expect("a node")
}

#[test]
fn vertical_percentages_come_with_the_record() {
    let n = node_of("border-radius: 50%");
    assert!(n.contexts_marked, "a 976-byte style");
    assert_eq!((n.radii_percent.as_deref().copied(), n.radii_y_percent.as_deref().copied()), (Some([50.0; 4]), Some([50.0; 4])));
    // A vertical percentage alone, and a horizontal one alone: the prop either way.
    assert_eq!(node_of("border-radius: 10px / 50%").radii_y_percent.as_deref(), Some(&[50.0; 4]));
    let n = node_of("border-radius: 50% / 10px");
    assert_eq!((n.radii_percent.as_deref().copied(), n.radii_y_percent.as_deref().copied()), (Some([50.0; 4]), Some([0.0; 4])));
    assert_eq!(node_of("border-radius: 30% 10px / 20px 40%").radii_y_percent.as_deref(), Some(&[0.0, 40.0, 0.0, 40.0]));
    // No percentage: none.
    assert_eq!(node_of("border-radius: 10px / 20px").radii_y_percent, None);
    assert_eq!(node_of("").radii_y_percent, None);
}

/// A box of 200 by 100: each corner's radius across and down as `Node::radii_xy` resolves them.
fn xy(css: &str) -> ([f64; 4], [f64; 4]) {
    node_of(css).radii_xy(200.0, 100.0)
}

#[test]
fn a_corners_vertical_radius_is_its_own_px_and_its_own_percentage() {
    // One radius a corner: a circle, whatever it is made of.
    assert_eq!(xy("border-radius: 10px"), ([10.0; 4], [10.0; 4]));
    // Two: across and down.
    assert_eq!(xy("border-radius: 40px / 20px"), ([40.0; 4], [20.0; 4]));
    // A percentage is of the width across and of the height down: an ellipse of a box that is not square.
    assert_eq!(xy("border-radius: 50%"), ([100.0; 4], [50.0; 4]));
    assert_eq!(xy("border-radius: 25%"), ([50.0; 4], [25.0; 4]));
    // Px across and a percentage down: no px down (the horizontal 10 is not taken for it).
    assert_eq!(xy("border-radius: 10px / 50%"), ([10.0; 4], [50.0; 4]));
    assert!(node_of("border-radius: 10px / 50%").radii_have_percent());
    // A percentage across and px down.
    assert_eq!(xy("border-radius: 50% / 10px"), ([100.0; 4], [10.0; 4]));
    // Each corner its own: 30% and 10px across, 20px and 40% down (top-left and bottom-right, top-right and bottom-left).
    assert_eq!(xy("border-radius: 30% 10px / 20px 40%"), ([60.0, 10.0, 60.0, 10.0], [20.0, 40.0, 20.0, 40.0]));
    // Too large for a side: scaled down together (two corners of 80% across a width).
    assert_eq!(xy("border-radius: 80% / 40%"), ([100.0; 4], [25.0; 4]));
    // No percentage, no host resolution.
    assert!(!node_of("border-radius: 40px / 20px").radii_have_percent() && !node_of("").radii_have_percent());
}

#[test]
fn an_older_bundles_percentage_goes_both_ways_and_a_radius_of_none_is_square() {
    // A bundle before format 14 wrote one percentage a corner (no prop 52): the width's across, the height's down.
    let mut n = node_of("border-radius: 50%");
    n.radii_y_percent = None;
    assert_eq!(n.radii_xy(200.0, 100.0), ([100.0; 4], [50.0; 4]));
    // No px down with the same percentage both ways (none here): a corner written with one radius, a circle of its px;
    // with another percentage down, that percentage alone.
    let mut n = node_of("border-radius: 10px / 50%");
    n.radii_y_percent = Some(Box::new([0.0, 50.0, 50.0, 0.0]));
    assert_eq!(n.radii_xy(200.0, 100.0), ([10.0; 4], [10.0, 50.0, 50.0, 10.0]));
    // No radius one way: a square corner, none the other way either.
    let mut n = node_of("border-radius: 50% / 10px");
    n.radii_percent = Some(Box::new([0.0, 50.0, 0.0, 50.0]));
    assert_eq!(n.radii_xy(200.0, 100.0), ([0.0, 100.0, 0.0, 100.0], [0.0, 10.0, 0.0, 10.0]));
}
