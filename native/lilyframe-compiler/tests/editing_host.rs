//! An editing host (`contenteditable`) with nothing in it: as high as a line of its text, where the caret goes.

use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::html::DOCUMENT;

fn page(body: &str) -> CompiledPage {
    compile(&format!("<!doctype html><html><body>{body}</body></html>"), CompileOptions { keep_compilation: true, ..Default::default() })
}

/// The names of the boxes the element `id` holds.
fn held(p: &CompiledPage, id: &str) -> Vec<String> {
    let e = p.dom.find_by_id(DOCUMENT, id).unwrap();
    let node = &p.tree[p.element_nodes().unwrap().of(e)];
    node.children.iter().map(|&n| p.tree[n].name.as_deref().unwrap_or("").to_string()).collect()
}

#[test]
fn an_empty_editing_host_has_a_line() {
    for host in [
        "<div id=e contenteditable></div>",
        "<div id=e contenteditable=TRUE> </div>",
        "<div id=e contenteditable=plaintext-only><b style='position:absolute'>hint</b></div>",
        "<div contenteditable><p contenteditable=false><i id=e contenteditable style='display:inline-block'></i></p></div>",
    ] {
        let p = page(host);
        assert_eq!(held(&p, "e").last().map(String::as_str), Some("::empty-line"), "{host}");
    }
    let p = page("<div id=e contenteditable></div>");
    let line = p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("::empty-line")).unwrap();
    assert_eq!((line.text.as_deref(), line.selectable), (Some("\u{200B}"), false));
    // Margins pass it (`LF_UI_MARGIN_LINE_IF_EMPTY`).
    assert_eq!(line.style.margin_trim.0 & 128, 128);
}

#[test]
fn what_is_no_empty_editing_host_has_none() {
    for host in [
        "<div id=e contenteditable>a</div>",
        "<div id=e contenteditable><br></div>",
        "<div id=e contenteditable><p></p></div>",
        "<div id=e contenteditable=false></div>",
        "<div id=e></div>",
        // Editable, but not where the editing starts; a line of its own is the first box's around it.
        "<div contenteditable>a<p id=e contenteditable></p></div>",
        "<div id=e contenteditable style='display:flex'></div>",
        "a<span id=e contenteditable></span>",
        "<style>#e:empty::before { content: 'Write here' }</style><div id=e contenteditable></div>",
    ] {
        let p = page(host);
        assert!(!held(&p, "e").iter().any(|name| name == "::empty-line"), "{host}: {:?}", held(&p, "e"));
    }
}
