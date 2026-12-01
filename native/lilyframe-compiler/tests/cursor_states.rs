//! The cursor a state rule gives: its element's text takes it too, as the pointer over a text finds the text's leaf
//! first (the host asks the core for the cursor at the pointer, which stops at the first node that has one). In Blink a
//! text's style is its element's, so `#d:hover { cursor: pointer }` shows the pointer over the text as over the box.
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::{CursorKind, NodeId};

const PAGE: &str = "<style>body{margin:0} #d{width:100px;height:60px} #d:hover{cursor:pointer} #e:hover{cursor:grab}</style>\
<div id=d>hover me</div><div id=e><span>nested</span> text</div>";

fn compiled() -> CompiledPage {
    compile(PAGE, CompileOptions { viewport_width: 640.0, viewport_height: 360.0, states: true, best_effort: true, ..CompileOptions::default() })
}

fn named(p: &CompiledPage, id: &str) -> NodeId {
    p.tree.descendants_and_self(p.root.unwrap()).into_iter().find(|&n| p.tree[n].name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"))
}

/// The text leaves under a node, in order.
fn leaves(p: &CompiledPage, n: NodeId) -> Vec<NodeId> {
    p.tree.descendants_and_self(n).into_iter().filter(|&c| p.tree[c].text.is_some()).collect()
}

#[test]
fn a_hover_cursor_reaches_the_text_of_the_element_and_leaves_with_the_pointer() {
    let mut p = compiled();
    let d = named(&p, "d");
    let text = leaves(&p, d);
    assert_eq!(text.len(), 1);
    assert_eq!(p.tree[text[0]].cursor.keyword, CursorKind::Auto);

    let (_, patched) = p.apply_states(Some(d), None, None, false);
    assert_eq!(p.tree[d].cursor.keyword, CursorKind::Pointer);
    assert_eq!(p.tree[text[0]].cursor.keyword, CursorKind::Pointer, "the text keeps the cursor it had before the hover");
    assert!(patched.contains(&text[0]), "the text's new cursor is not reported to the host");

    let (_, patched) = p.apply_states(None, None, None, false);
    assert_eq!(p.tree[d].cursor.keyword, CursorKind::Auto);
    assert_eq!(p.tree[text[0]].cursor.keyword, CursorKind::Auto);
    assert!(patched.contains(&text[0]));
}

#[test]
fn a_hover_cursor_reaches_every_text_its_element_inherits_to() {
    let mut p = compiled();
    let e = named(&p, "e");
    let text = leaves(&p, e);
    assert_eq!(text.len(), 2);
    p.apply_states(Some(e), None, None, false);
    for t in text {
        assert_eq!(p.tree[t].cursor.keyword, CursorKind::Grab, "{:?}", p.tree[t].text);
    }
}
