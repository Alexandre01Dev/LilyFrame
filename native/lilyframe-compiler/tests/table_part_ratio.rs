//! `aspect-ratio` applies to a table, not to its inner boxes (CSS Sizing 4 §5.1; Edge 159, WPT css-sizing
//! `aspect-ratio/table-element-001`), whose computed value a child still inherits.
use lilyframe_compiler::compiler::{CompileOptions, compile};

fn ratio(id: &str) -> f64 {
    let html = "<!DOCTYPE html><style>#t, #g, #r, #c, #d, #l { aspect-ratio: 2 } #i { display: block; aspect-ratio: inherit }</style>\
        <table id=t><caption id=l></caption><tbody id=g><tr id=r><td id=c><b id=i></b></td><th id=d></th></tr></tbody></table>";
    let p = compile(html, CompileOptions { viewport_width: 800.0, viewport_height: 600.0, best_effort: true, ..CompileOptions::default() });
    p.tree.nodes.iter().find(|n| n.name.as_deref() == Some(id)).unwrap().style.aspect_ratio
}

#[test]
fn a_table_s_inner_boxes_have_no_ratio() {
    assert_eq!(["g", "r", "c", "d"].map(ratio), [0.0; 4]);
    assert_eq!(["t", "l", "i"].map(ratio), [2.0; 3]);
}
