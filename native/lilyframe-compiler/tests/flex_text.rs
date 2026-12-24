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

/// The texts of each of the box's items in the core's order, those of an anonymous item joined.
fn items(display: &str, body: &str) -> Vec<String> {
    let html = format!(
        "<!DOCTYPE html><html><head><style>#box {{ display: {display} }} s {{ display: contents }}</style></head><body><div id=box>{body}</div></body></html>"
    );
    let p = compile(&html, CompileOptions { best_effort: true, viewport_width: 400.0, viewport_height: 300.0, ..CompileOptions::default() });
    let nodes = &p.tree.nodes;
    let written = |n: usize| {
        let (mut out, mut walk) = (String::new(), vec![n]);
        while let Some(n) = walk.pop() {
            if nodes[n].style.display == lilyframe_compiler::ui::UiDisplay::None {
                continue;
            }
            out.push_str(if nodes[n].line_break { "/" } else { nodes[n].text.as_deref().unwrap_or("") });
            walk.extend(nodes[n].children.iter().rev());
        }
        out
    };
    let list = nodes.iter().position(|n| n.name.as_deref() == Some("box")).unwrap();
    nodes[list].children.iter().map(|&n| written(n)).filter(|t| !t.is_empty()).collect()
}

#[test]
fn texts_with_no_box_between_them_are_one_item() {
    for display in ["flex", "inline-flex", "grid", "inline-grid"] {
        assert_eq!(items(display, "one <i style='display: none'>no</i> two"), ["one two"], "{display}");
    }
    assert_eq!(items("flex", "a<script></script>b<template>c</template> d"), ["ab d"]);
    // A box out of the flow parts them all the same, and a text beside boxes is an item without a box of ours.
    assert_eq!(items("grid", "a<i style='position: absolute'></i>b"), ["a", "b"]);
    assert_eq!(items("flex", "a <i>b</i> c"), ["a", "b", "c"]);
    // A line break goes with the texts.
    assert_eq!(items("flex", "a<br> b<i>c</i><br>"), ["a/ b", "c", "/"]);
}

#[test]
fn texts_of_boxless_elements_join_those_around_them() {
    assert_eq!(items("flex", "a <s>x</s> <s>y</s>b"), ["a x yb"]);
    assert_eq!(items("flex", "a<s></s> b"), ["a b"]);
    assert_eq!(items("flex", "<s>a <script></script>b</s><i>c</i>"), ["a b", "c"]);
    assert_eq!(items("grid", "<s><s>x</s> <template></template>y </s>z<i>i</i><s> w </s>"), ["x y z", "i", "w"]);
}

/// A lone text with an indent, which is its container's, is in a box that has it (Edge 159, probed on 424 cases): the core
/// has none for a text by itself. Without one it needs no box.
#[test]
fn a_lone_text_has_its_containers_indent() {
    for display in ["flex", "inline-flex", "grid", "inline-grid"] {
        for (indent, boxed) in [("10px", true), ("-5px", true), ("10%", true), ("0", false)] {
            let html = format!(
                "<!DOCTYPE html><div style='text-indent: {indent}'><div id=box style='display: {display}'>one <i>two</i> three</div></div>"
            );
            let p = compile(&html, CompileOptions { best_effort: true, ..CompileOptions::default() });
            let nodes = &p.tree.nodes;
            let list = nodes.iter().find(|n| n.name.as_deref() == Some("box")).unwrap();
            let items: Vec<_> = list.children.iter().map(|&n| &nodes[n]).collect();
            assert_eq!(items.len(), 3, "{display} {indent}");
            for item in [items[0], items[2]] {
                assert_eq!(item.text.is_none(), boxed, "{display} {indent}");
                assert!(!boxed || item.style.text_indent == list.style.text_indent, "{display} {indent}");
            }
        }
    }
}

#[test]
fn an_indented_text_alone_is_in_a_block_of_its_lines() {
    let held = |indent: &str, body: &str| {
        let html = format!("<!DOCTYPE html><div id=box style='display: flex; text-indent: {indent}'>{body}</div>");
        let p = compile(&html, CompileOptions { best_effort: true, viewport_width: 400.0, viewport_height: 300.0, ..CompileOptions::default() });
        let list = p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("box")).unwrap();
        list.children.iter().map(|&n| p.tree[n].name.as_deref().unwrap_or("").to_string()).collect::<Vec<_>>()
    };
    assert_eq!(held("0", "a<i id=i>x</i>b"), ["#text", "i", "#text"]);
    for indent in ["20px", "-9999px", "10%"] {
        assert_eq!(held(indent, "a<i id=i>x</i>b"), ["#text-item", "i", "#text-item"], "{indent}");
    }
}
