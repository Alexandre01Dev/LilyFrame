//! What a `<template>` was written with is a document fragment of a document of its own (HTML §4.12.3): none of its
//! sheets, ids, elements nor files is the page's. `template_contents.html`'s colours are held to Chromium
//! 152.0.7977.30's; then nodes a script takes out of a template, compiled in place, to the same DOM compiled again.
use lilyframe_compiler::compiler::{CompileOptions, CompiledPage, DomChanges, compile_dom};
use lilyframe_compiler::html::{self, DOCUMENT, Dom, ElementId};

#[path = "support/in_place.rs"]
mod in_place;
use in_place::{id, records};

/// (The compilation kept, though no style of these pages depends on a state: it is asked for computed ones.)
fn options() -> CompileOptions {
    CompileOptions { keep_compilation: true, ..in_place::options() }
}

fn computed(page: &mut CompiledPage, e: ElementId, property: &str) -> String {
    page.resolved_style(e, None, None, Some(property)).unwrap().pop().unwrap().1
}

/// The red of each `i`'s colour, with a `b` when it has the background of a sheet in a template.
fn told(page: &mut CompiledPage) -> String {
    let all: Vec<ElementId> = page.dom.descendants_and_self(DOCUMENT).into_iter().filter(|&e| page.dom[e].tag == "i").collect();
    let mut told = Vec::new();
    for e in all {
        let red: String = computed(page, e, "color").chars().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect();
        told.push(red + if computed(page, e, "background-color") == "rgb(6, 0, 0)" { "b" } else { "" });
    }
    told.join(" ")
}

const PAGE: &str = include_str!("template_contents.html");

#[test]
fn a_templates_contents_are_no_part_of_the_page() {
    let mut page = compile_dom(html::parse_with(&format!("<!doctype html>{PAGE}"), false, true), options());
    assert_eq!(told(&mut page), "1 13 1 3 1 5 1 7 1 10 9 1");
    let template = id(&page.dom, "t");
    assert_eq!((page.dom[template].children.len(), page.dom[template].contents.len()), (0, 4));
    for hidden in ["in", "deep"] {
        assert_eq!(page.dom.find_by_id(DOCUMENT, hidden), None, "#{hidden}");
    }
}

/// An XHTML page's templates too (Chromium's XMLDocumentParser gives them contents); an SVG `<template>` is any element.
#[test]
fn an_xml_page_s_templates_have_contents() {
    let page = "<html xmlns='http://www.w3.org/1999/xhtml'><body><template><b id='in'/></template>\
                <svg xmlns='http://www.w3.org/2000/svg'><template><g id='out'/></template></svg></body></html>";
    let dom = html::parse_with(page, true, true);
    assert_eq!(dom.find_by_id(DOCUMENT, "in"), None);
    assert!(dom.find_by_id(DOCUMENT, "out").is_some());
}

/// Templates hold what they were written with, at any depth, and no more once a node is taken out.
#[test]
fn a_template_holds_its_contents() {
    let mut dom = html::parse("<body><template>a<b>b<template><i>c</i></template></b></template>", false);
    let of = |dom: &Dom, e: ElementId| dom[e].held().map(|c| dom[c].tag.clone()).collect::<Vec<_>>().join(" ");
    let outer = dom.find(DOCUMENT, "template").unwrap();
    assert_eq!(of(&dom, outer), "#text b");
    let b = dom[outer].contents[1];
    let inner = dom[b].children[1];
    assert_eq!((of(&dom, b).as_str(), of(&dom, inner).as_str()), ("#text template", "i"));
    let body = dom.find(DOCUMENT, "body").unwrap();
    dom.insert_before(body, b, None);
    assert_eq!((of(&dom, outer).as_str(), of(&dom, body).as_str(), dom[b].parent), ("#text", "template b", Some(body)));
}

/// Nodes a script takes out of a template, as Vue and lit do: the page changed in place is the page compiled again.
#[test]
fn nodes_taken_out_of_a_template_are_the_page_s_from_then_on() {
    let source = "<!doctype html><body><p id=p class=n>x</p><template id=t><style>p { color: rgb(1, 2, 3); height: 9px }</style>\
                  <div id=in class=n><p class=n>in</p></div></template><style>body:has(#in) #p { width: 11px } .n + .n { margin: 5px }</style></body>";
    let mut page = compile_dom(html::parse_with(source, false, true), options());
    let mut dom = page.dom.clone();
    let (body, template, p) = (dom.find(DOCUMENT, "body").unwrap(), id(&dom, "t"), id(&dom, "p"));
    assert_eq!(computed(&mut page, p, "color"), "rgb(0, 0, 0)");
    for (k, color, width) in [(1, "rgb(0, 0, 0)", "11px"), (0, "rgb(1, 2, 3)", "11px")] {
        let node = dom[template].contents[k];
        dom.insert_before(body, node, Some(template));
        let mut changes = DomChanges::default();
        changes.note_children(body, Some(false));
        changes.sheets = dom[node].tag == "style";
        page.dom = dom.clone();
        if page.restructure(&changes).is_err() {
            page = compile_dom(dom.clone(), options());
        }
        assert_eq!(records(&page), records(&compile_dom(dom.clone(), options())), "node {k}");
        assert_eq!((computed(&mut page, p, "color").as_str(), computed(&mut page, p, "width").as_str()), (color, width), "node {k}");
    }
}
