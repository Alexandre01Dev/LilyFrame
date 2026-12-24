//! Outlines under `zoom` (CSS Viewport 1 §5).

use lilyframe_compiler::compiler::{CompileOptions, compile};

/// An outline is drawn in the zoom (Edge 159: `outline: 3px`, `outline-offset: 4px`
/// under `zoom: 2` are 6 and 8 px).
#[test]
fn an_outline_is_drawn_in_the_zoom() {
    let page = "<!DOCTYPE html><style>div{zoom:2;font-size:10px}</style><div id=a style='outline:3px solid red;outline-offset:4px'></div>\
<div id=b style='outline:medium solid red;outline-offset:.5em'></div><div id=c style='outline-style:solid;outline-width:.3em'></div>";
    let options = CompileOptions { best_effort: true, viewport_width: 400.0, viewport_height: 300.0, ..CompileOptions::default() };
    let page = compile(page, options);
    let outline = |id: &str| page.tree.nodes.iter().find(|n| n.name.as_deref() == Some(id)).unwrap().outline.as_ref().map(|o| (o.width, o.offset));
    assert_eq!([outline("a"), outline("b"), outline("c")], [Some((6.0, 8.0)), Some((6.0, 10.0)), Some((6.0, 0.0))]);
}
