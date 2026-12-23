//! CSS Scroll Snap 1's properties, computed to physical sides for the host (record SCROLL_SNAP).
use lilyframe_compiler::compiler::{compile, CompileOptions};
use lilyframe_compiler::node::{ScrollSnap, SnapAlign};

/// What `#t` declares of scroll snapping.
fn snap(css: &str) -> Option<ScrollSnap> {
    let html = format!("<!doctype html><html><head><style>#t {{ {css} }}</style></head><body><div id=t></div></body></html>");
    let p = compile(&html, CompileOptions { viewport_width: 800.0, viewport_height: 600.0, states: true, best_effort: true, ..CompileOptions::default() });
    let t = p.tree.descendants_and_self(p.root.unwrap()).into_iter().find(|&n| p.tree[n].name.as_deref() == Some("t")).expect("#t");
    p.tree[t].snap.as_deref().copied()
}

#[test]
fn a_box_that_snaps_or_is_snapped_to_says_how() {
    let snapping = |css: &str| snap(css).unwrap();
    assert_eq!(snapping("scroll-snap-type: x mandatory"), ScrollSnap { axes: [true, false], mandatory: true, ..ScrollSnap::default() });
    assert_eq!(snapping("scroll-snap-type: both").axes, [true; 2]);
    assert_eq!(snapping("writing-mode: vertical-rl; scroll-snap-type: block").axes, [true, false]);
    assert_eq!(snapping("scroll-snap-align: start").align, [SnapAlign::Start; 2]);
    assert_eq!(snapping("scroll-snap-align: none end; scroll-snap-stop: always"), ScrollSnap { align: [SnapAlign::None, SnapAlign::End], always: true, ..ScrollSnap::default() });
    // Left, top, right, bottom: pixels and a percentage.
    let padded = snapping("scroll-snap-type: y; scroll-padding: 1px 2% calc(3px + 4%); scroll-padding-inline-start: 5px");
    assert_eq!(padded.padding, [[5.0, 0.0], [1.0, 0.0], [0.0, 2.0], [3.0, 4.0]]);
    assert_eq!(snapping("scroll-snap-align: end; font-size: 10px; scroll-margin: -1px 2em; scroll-margin-block-end: 3px").margin, [20.0, -1.0, 20.0, 3.0]);
    assert_eq!(snapping("zoom: 2; scroll-snap-align: end; scroll-margin: 4px").margin, [8.0; 4]);
}

#[test]
fn a_box_that_does_neither_says_nothing_and_a_wrong_value_is_dropped() {
    assert_eq!(snap("scroll-margin: 4px; scroll-padding: 5px; scroll-snap-type: none"), None);
    assert_eq!(snap("scroll-snap-type: mandatory; scroll-snap-align: left"), None);
    let kept = snap("scroll-snap-type: y; scroll-padding: 5px; scroll-padding: -5px; scroll-snap-type: y x").unwrap();
    assert_eq!((kept.axes, kept.padding), ([false, true], [[5.0, 0.0]; 4]));
}
