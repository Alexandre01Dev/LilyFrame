//! `sibling-index()` and `sibling-count()` (CSS Values 5 §9): an element's place among its parent's element children and
//! how many they are, wherever a number goes; measured in Edge 159, WPT css-values `tree-counting/`.
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage, DomChanges};
use lilyframe_compiler::html::ElementId;
use lilyframe_compiler::ui::UiLengthUnit;

fn compiled(html: &str) -> CompiledPage {
    let mut p = compile(html, CompileOptions { viewport_width: 1000.0, viewport_height: 800.0, states: true, keep_compilation: true, best_effort: true, ..CompileOptions::default() });
    p.set_restructures(true);
    p
}

/// The widths of the elements with an id that starts with `l`, in the tree's order: points, or a percentage below zero.
fn widths(p: &CompiledPage) -> Vec<f64> {
    let named = |n: &usize| p.tree[*n].name.as_deref().is_some_and(|name| name.starts_with('l'));
    let width = |n: usize| {
        let w = p.tree[n].style.width;
        if w.unit == UiLengthUnit::Percent { -w.value } else { w.value }
    };
    p.tree.descendants_and_self(p.root.unwrap()).into_iter().filter(named).map(width).collect()
}

fn id(p: &CompiledPage, name: &str) -> ElementId {
    (0..p.dom.nodes.len()).find(|&e| p.dom[e].attr("id") == Some(name)).unwrap()
}

#[test]
fn an_elements_place_is_a_number_in_its_lengths() {
    // (Texts and comments are no siblings; a hidden element is one.)
    let list = |width: &str| {
        compiled(&format!(
            "<!DOCTYPE html><style>#u > i {{ width: {width} }}</style><div id=u>text<i id=l1></i><!-- c --><i id=l2></i><b hidden></b><i id=l3></i></div>"
        ))
    };
    for (width, expected) in [
        ("calc(10px * sibling-index())", [10.0, 20.0, 40.0]),
        ("calc(100px / sibling-count())", [25.0, 25.0, 25.0]),
        ("calc(100% / sibling-count())", [-25.0, -25.0, -25.0]),
        ("calc(100%/sibling-count())", [-25.0, -25.0, -25.0]),
        ("calc(sibling-index() * 10%)", [-10.0, -20.0, -40.0]),
        ("max(15px, sibling-index() * 1em)", [16.0, 32.0, 64.0]),
        ("calc(1px * (sibling-count() - sibling-index()))", [3.0, 2.0, 0.0]),
    ] {
        assert_eq!(widths(&list(width)), expected, "{width}");
    }
    // Through a custom property, in the element that uses it; other properties; a string says what it says.
    let p = compiled("<!DOCTYPE html><style>div { --w: calc(sibling-index() * 1px) } i { width: var(--w); order: sibling-index() }</style><p></p><div><i id=l1></i><i id=l2></i></div>");
    assert_eq!(widths(&p), [1.0, 2.0]);
    let l2 = p.tree.descendants_and_self(p.root.unwrap()).into_iter().find(|&n| p.tree[n].name.as_deref() == Some("l2")).unwrap();
    assert_eq!(p.tree[l2].style.order, 2);
}

#[test]
fn a_child_added_or_taken_out_moves_the_places_of_the_others() {
    let html = |items: &str| format!("<!DOCTYPE html><style>i {{ width: calc(1px * sibling-index() + 100px * sibling-count()) }}</style><div id=u>{items}</div>");
    let mut p = compiled(&html("<i id=l1></i><i id=l2></i><i id=l3></i>"));
    assert_eq!(widths(&p), [301.0, 302.0, 303.0]);
    let (u, first) = (id(&p, "u"), id(&p, "l1"));
    let mut changes = DomChanges::default();
    changes.parents.insert(u);
    p.dom[u].children.retain(|&c| c != first);
    p.dom[first].parent = None;
    p.restructure(&changes).expect("in place");
    assert_eq!(widths(&p), [201.0, 202.0]);
    p.dom[u].children.push(first);
    p.dom[first].parent = Some(u);
    p.restructure(&changes).expect("in place");
    assert_eq!(widths(&p), [301.0, 302.0, 303.0]);
    assert_eq!(p.tree.descendants_and_self(p.root.unwrap()).into_iter().filter_map(|n| p.tree[n].name.clone()).filter(|n| n.starts_with('l')).map(|n| n.to_string()).collect::<Vec<_>>(), ["l2", "l3", "l1"]);
}

/// A long list's places are found once, not once an element.
#[test]
fn the_places_of_a_long_list_are_found_in_linear_time() {
    let list = |n: usize| {
        let html = format!("<!DOCTYPE html><style>i {{ width: calc(1px * sibling-index()) }}</style><div>{}</div>", "<i><i></i></i>".repeat(n));
        let start = std::time::Instant::now();
        let p = compiled(&html);
        assert!(p.root.is_some());
        start.elapsed()
    };
    list(500);
    let (few, many) = (list(2_000), list(8_000));
    assert!(many < few * 12 + std::time::Duration::from_millis(500), "{few:?} for 2,000 items, {many:?} for 8,000");
}
