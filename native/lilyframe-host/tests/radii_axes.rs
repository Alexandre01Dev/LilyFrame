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
    assert_eq!((n.radii_percent, n.radii_y_percent), ([50.0; 4], Some([50.0; 4])));
    // A vertical percentage alone, and a horizontal one alone: the prop either way.
    assert_eq!(node_of("border-radius: 10px / 50%").radii_y_percent, Some([50.0; 4]));
    let n = node_of("border-radius: 50% / 10px");
    assert_eq!((n.radii_percent, n.radii_y_percent), ([50.0; 4], Some([0.0; 4])));
    assert_eq!(node_of("border-radius: 30% 10px / 20px 40%").radii_y_percent, Some([0.0, 40.0, 0.0, 40.0]));
    // No percentage: none.
    assert_eq!(node_of("border-radius: 10px / 20px").radii_y_percent, None);
    assert_eq!(node_of("").radii_y_percent, None);
}
