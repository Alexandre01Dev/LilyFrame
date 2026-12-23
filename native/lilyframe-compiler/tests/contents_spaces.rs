//! White space alone in a `display: contents` element (Edge 159, probed): in an inline box it is a space of its line, through
//! others of that kind; between blocks, or in a flex container, it makes no box.
use lilyframe_compiler::compiler::{CompileOptions, compile};

fn texts(body: &str) -> Vec<String> {
    let html = format!("<!DOCTYPE html><style>.k {{ display: contents }} .f {{ display: flex }}</style><div id=box>{body}</div>");
    let p = compile(&html, CompileOptions { best_effort: true, viewport_width: 400.0, viewport_height: 300.0, ..CompileOptions::default() });
    p.tree.nodes.iter().filter_map(|n| n.text.clone()).filter(|t| !t.is_empty()).collect()
}

#[test]
fn a_space_alone_in_a_boxless_element_is_its_lines() {
    assert_eq!(texts("<span>a<i class=k> </i>b</span>"), ["a", " ", "b"]);
    assert_eq!(texts("<span>a<i class=k><i class=k> </i></i>b</span>"), ["a", " ", "b"]);
    assert_eq!(texts("<p>a</p><i class=k> </i><p>b</p>"), ["a", "b"]);
    assert_eq!(texts("<div class=f><p>a</p><i class=k> </i><p>b</p></div>"), ["a", "b"]);
}
