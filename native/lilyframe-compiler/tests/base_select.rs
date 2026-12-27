//! `appearance: base-select` (HTML Standard §15.5.16): a drop-down list its page draws, its options in `::picker(select)`
//! while it is open. The values are Edge 159's (27 December 2026: a page set in 16 px, closed, then opened by a press).

use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::html::{ElementId, Picker, DOCUMENT};
use lilyframe_compiler::node::NodeId;
use lilyframe_compiler::ui::{UiDisplay, UiLength};

const OPTIONS: &str = "<option>One<option selected>Two<option disabled>Three<optgroup label=G><option>Four</optgroup>";

fn page(css: &str, body: &str) -> CompiledPage {
    let html = format!("<!doctype html><meta charset=utf-8><style>body {{ font: 16px sans-serif }} select, ::picker(select) {{ appearance: base-select }} {css}</style><body>{body}");
    let mut p = compile(&html, CompileOptions { viewport_width: 800.0, viewport_height: 600.0, states: true, best_effort: true, keep_compilation: true, ..Default::default() });
    p.set_restructures(true);
    p
}

fn select(p: &CompiledPage) -> (ElementId, NodeId) {
    let nodes = p.tree.descendants_and_self(p.root.expect("a page"));
    let node = nodes.into_iter().find(|&n| p.tree[n].tag.as_deref() == Some("select")).expect("its box");
    (p.element_of_node(node).expect("its element"), node)
}

fn told(p: &mut CompiledPage, element: ElementId, pseudo: Option<&str>, name: &str) -> String {
    p.resolved_style(element, pseudo, None, Some(name)).and_then(|mut all| all.pop()).map_or(String::new(), |(_, value)| value)
}

/// The names of the boxes under one that show, by their tags or their pseudo-elements', a text by its text.
fn shown(p: &CompiledPage, node: NodeId) -> Vec<String> {
    let of = |n: &NodeId| {
        let node = &p.tree[*n];
        node.text.clone().map(|text| format!("{text:?}")).or_else(|| node.tag.as_deref().or(node.name.as_deref()).map(str::to_string)).unwrap_or_default()
    };
    p.tree[node].children.iter().filter(|&&n| p.tree[n].style.display != UiDisplay::None).map(of).collect()
}

#[test]
fn a_list_its_page_draws_is_a_box_with_its_choice_and_an_arrow() {
    let mut p = page("", &format!("<select>{OPTIONS}</select>"));
    let (element, node) = select(&p);
    assert_eq!(shown(&p, node), ["\"Two\"", "::picker-icon"]);
    assert_eq!(p.tree[node].style.display, UiDisplay::InlineFlex);
    for (name, value) in [("padding-left", "8px"), ("padding-top", "4px"), ("border-top-width", "1px"), ("border-top-left-radius", "8px"), ("column-gap", "8px"), ("background-color", "rgba(0, 0, 0, 0)"), ("font-size", "16px"), ("user-select", "none"), ("box-sizing", "border-box")] {
        assert_eq!(told(&mut p, element, None, name), value, "{name}");
    }
    assert_eq!(told(&mut p, element, Some("picker(select)"), "display"), "none");
    assert_eq!(told(&mut p, element, Some("picker-icon"), "display"), "block");
    // What its page says wins; a list box, or one that says it no more, is the platform's.
    let mut p = page("select { padding: 0; border-radius: 3px; color: red }", &format!("<select>{OPTIONS}</select>"));
    let (element, _) = select(&p);
    assert_eq!(["padding-left", "border-top-left-radius", "border-top-color"].map(|name| told(&mut p, element, None, name)), ["0px", "3px", "rgb(255, 0, 0)"]);
    for (css, body) in [("select { appearance: auto }", format!("<select>{OPTIONS}</select>")), ("", format!("<select size=3>{OPTIONS}</select>"))] {
        let p = page(css, &body);
        assert!(!shown(&p, select(&p).1).contains(&"::picker-icon".to_string()), "{css}{body}");
    }
}

#[test]
fn its_button_is_shown_in_place_of_its_choice() {
    let p = page("", &format!("<select><button>Pick <b>me</b></button>{OPTIONS}</select>"));
    let (_, node) = select(&p);
    assert_eq!(shown(&p, node), ["button", "::picker-icon"]);
}

#[test]
fn its_options_are_in_its_picker_while_it_is_open() {
    let mut p = page("::picker(select) { color: red } option:checked { font-style: italic }", &format!("<select>{OPTIONS}</select>"));
    let (element, node) = select(&p);
    p.dom[element].picker = Picker::parse(3, "20 60 100 400").map(Box::new);
    let mut changes = lilyframe_compiler::compiler::DomChanges::default();
    changes.attributes.insert(element);
    changes.note_previous(element, "\0prop", None);
    p.restructure(&changes).expect("opened");
    let _ = node;
    let (element, node) = select(&p);
    assert_eq!(shown(&p, node), ["\"Two\"", "::picker-icon", "::picker"]);
    let picker = *p.tree[node].children.last().expect("its picker");
    assert_eq!(shown(&p, picker), ["option", "option", "option", "optgroup"]);
    // A group's label is a row over its options.
    let group = *p.tree[picker].children.last().expect("its group");
    assert_eq!(shown(&p, group), ["::optgroup-label", "option"]);
    let style = p.tree[picker].style.clone();
    assert_eq!((style.inset.left, style.inset.top, style.min_width, style.max_height), (UiLength::Points(20.0), UiLength::Points(60.0), UiLength::Points(100.0), UiLength::Points(400.0)));
    assert!(p.tree[picker].top_layer > 0);
    // Each option with its mark, seen on the chosen one alone, in the colour its picker gives.
    let options: Vec<ElementId> = p.dom.descendants_and_self(DOCUMENT).into_iter().filter(|&e| p.dom[e].tag == "option").collect();
    let marks: Vec<String> = options.iter().map(|&o| told(&mut p, o, Some("checkmark"), "visibility")).collect();
    assert_eq!(marks, ["hidden", "visible", "hidden", "hidden"]);
    assert_eq!(told(&mut p, options[0], None, "color"), "rgb(255, 0, 0)");
    assert_eq!(told(&mut p, options[2], None, "color"), "oklab(0.627966 0.22488 0.125859 / 0.5)");
    assert_eq!(["min-height", "padding-left", "display"].map(|name| told(&mut p, options[0], None, name)), ["24px", "8px", "flex"]);
    // Closed again, they are not rendered.
    p.dom[element].picker = None;
    p.restructure(&changes).expect("closed");
    let (_, node) = select(&p);
    assert_eq!(shown(&p, node), ["\"Two\"", "::picker-icon"]);
}

/// A group without a label has no row for it, nor one with a `<legend>` in its place.
#[test]
fn a_groups_label_is_a_row_where_it_has_one() {
    let labels = |group: &str| {
        let mut p = page("", &format!("<select>{group}</select>"));
        let (element, _) = select(&p);
        p.dom[element].picker = Picker::parse(3, "20 60 100 400").map(Box::new);
        let mut changes = lilyframe_compiler::compiler::DomChanges::default();
        changes.attributes.insert(element);
        changes.note_previous(element, "\0prop", None);
        p.restructure(&changes).expect("opened");
        let nodes = p.tree.descendants_and_self(p.root.expect("a page"));
        nodes.into_iter().filter(|&n| p.tree[n].name.as_deref() == Some("::optgroup-label")).count()
    };
    assert_eq!(["<optgroup label=G><option>a</optgroup>", "<optgroup><option>a</optgroup>", "<optgroup label=G><legend>L</legend><option>a</optgroup>"].map(labels), [1, 0, 0]);
}

/// The first option that can be is `:checked` in a drop-down list that says none, not in a list box.
#[test]
fn the_option_a_drop_down_list_shows_is_checked() {
    let checked = |body: &str| {
        let mut p = page("select { appearance: auto } option:checked { font-style: italic }", body);
        let options: Vec<ElementId> = p.dom.descendants_and_self(DOCUMENT).into_iter().filter(|&e| p.dom[e].tag == "option").collect();
        options.iter().map(|&o| told(&mut p, o, None, "font-style") == "italic").collect::<Vec<_>>()
    };
    assert_eq!(checked("<select><option>a<option>b</select>"), [true, false]);
    assert_eq!(checked("<select><option disabled>a<option>b<option>c</select>"), [false, true, false]);
    assert_eq!(checked("<select><option>a<option selected>b</select>"), [false, true]);
    assert_eq!(checked("<select size=3><option>a<option>b</select>"), [false, false]);
    assert_eq!(checked("<select size=3><option selected>a<option selected>b</select>"), [false, true], "one choice: the last");
    assert_eq!(checked("<select multiple><option selected>a<option selected>b</select>"), [true, true]);
}
