//! The texts of a flex or grid container that no element parts are one item (CSS Flexbox 1 §4): a comment between two is
//! not an element. React writes `Hello <!-- -->Ada`, whose space was lost as each text was an item of its own.
use lilyframe_compiler::compiler::{CompileOptions, compile};

fn texts(display: &str, body: &str) -> Vec<String> {
    let html = format!("<!DOCTYPE html><html><head><style>#box {{ display: {display} }}</style></head><body><div id=box>{body}</div></body></html>");
    let p = compile(&html, CompileOptions { best_effort: true, viewport_width: 400.0, viewport_height: 300.0, ..CompileOptions::default() });
    p.tree.nodes.iter().filter_map(|n| n.text.clone()).filter(|t| !t.is_empty()).collect()
}

#[test]
fn texts_a_comment_parts_are_one_item() {
    assert_eq!(texts("flex", "Hello <!-- -->Ada<!-- -->, <!-- -->you"), ["Hello Ada, you"]);
    assert_eq!(texts("inline-grid", "a<!-- --> <!-- -->b"), ["a b"]);
    // An element between two parts them, a space alone between elements is no item.
    assert_eq!(texts("flex", "a<!-- --> b<i>c</i> <!-- --> <i>d</i> e<!-- --> f"), ["a b", "c", "d", "e f"]);
}
