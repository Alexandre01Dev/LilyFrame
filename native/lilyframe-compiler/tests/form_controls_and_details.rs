//! Three faults seen against Edge 158 on the corpus (pico-html, bs5-list-groups), each with the page that showed it:
//! - a closed `<details>` showed all its content (Pico's dropdown list, a block inside its inline `<details>`);
//! - an inline box around a block kept its vertical margins once laid out as a block (Pico's `nav details.dropdown {
//!   display: inline; margin: -1rem 0 }` around its block `<summary>`: the "Theme" button 17 px too high);
//! - a checkbox or a radio button with `appearance: none` was drawn as the system's control (Pico's `role=switch`, a pill
//!   with a round thumb in `::before`; Bootstrap's `.form-check-input`, a light rounded square).
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::{Control, Node};
use lilyframe_compiler::ui::{UiDisplay, UiLength};

fn page(css: &str, body: &str) -> CompiledPage {
    compile(
        &format!("<!doctype html><html><head><style>{css}</style></head><body>{body}</body></html>"),
        CompileOptions { best_effort: true, ..CompileOptions::default() },
    )
}

fn node<'a>(page: &'a CompiledPage, id: &str) -> &'a Node {
    page.tree.nodes.iter().find(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"))
}

fn has(page: &CompiledPage, id: &str) -> bool {
    page.tree.nodes.iter().any(|n| n.name.as_deref() == Some(id))
}

/// The text a node's subtree would draw (its leaves', display: none ones left out).
fn shown_text(page: &CompiledPage, id: &str) -> String {
    fn walk(page: &CompiledPage, n: usize, out: &mut String) {
        let node = &page.tree[n];
        if node.style.display == UiDisplay::None {
            return;
        }
        if let Some(t) = &node.text {
            out.push_str(t);
        }
        for &c in &node.children {
            walk(page, c, out);
        }
    }
    let n = page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap();
    let mut out = String::new();
    walk(page, n, &mut out);
    out
}

#[test]
fn a_closed_details_shows_its_first_summary_only() {
    let p = page(
        "#d3 > * { display: block }",
        "<details id=d1><summary id=s1>One</summary><p id=p1>hidden one</p>loose text<ul id=u1><li>hidden item</li></ul></details>\
         <details id=d2 open><summary id=s2>Two</summary><p id=p2>shown two</p></details>\
         <details id=d3><summary id=s3>Three</summary><div id=v3>hidden whatever the page displays it as</div><summary id=s3b>second summary</summary></details>\
         <details id=d4><p id=p4>no summary, hidden</p></details>",
    );
    assert_eq!(shown_text(&p, "d1").trim(), "One", "a closed one: its summary, not its paragraph, its own text or its list");
    assert_eq!(node(&p, "p1").style.display, UiDisplay::None);
    assert_eq!(node(&p, "u1").style.display, UiDisplay::None);
    assert_ne!(node(&p, "s1").style.display, UiDisplay::None);
    assert_eq!(shown_text(&p, "d2").trim(), "Twoshown two", "an open one: all of it (its summary, then its paragraph)");
    assert_ne!(node(&p, "p2").style.display, UiDisplay::None);
    // The page's own display for the content does not show it (it is in a slot that is not rendered); a second summary
    // is content like the rest.
    assert_eq!(shown_text(&p, "d3").trim(), "Three");
    assert_eq!(node(&p, "v3").style.display, UiDisplay::None);
    assert_eq!(node(&p, "s3b").style.display, UiDisplay::None);
    assert_eq!(shown_text(&p, "d4").trim(), "", "one without a summary shows nothing of its content");
    assert!(has(&p, "p4"), "built all the same (opened by a script, it is there)");
}

#[test]
fn an_inline_box_around_a_block_keeps_no_vertical_margin() {
    let p = page(
        "#wrap { display: inline; margin: -16px 7px } #plain { display: inline; margin: -16px 7px } #block { display: block; margin: -16px 7px }",
        "<div><span id=wrap><div id=inner>a block in an inline box</div></span></div>\
         <div><span id=plain>inline content only</span></div><div id=block>a block</div>",
    );
    // Laid out as a block (the approximation): the margins an inline box never has are gone, its horizontal ones kept.
    let wrap = &node(&p, "wrap").style;
    assert_eq!(wrap.display, UiDisplay::Block);
    assert_eq!((wrap.margin.top, wrap.margin.bottom), (UiLength::default(), UiLength::default()));
    assert_eq!((wrap.margin.left.value, wrap.margin.right.value), (7.0, 7.0));
    // An inline box left inline, and a block, are as before.
    assert_eq!(node(&p, "plain").style.display, UiDisplay::Inline);
    let block = &node(&p, "block").style;
    assert_eq!((block.margin.top.value, block.margin.bottom.value), (-16.0, -16.0));
    // Pico's case: the inline <details> around its block <summary>, its list hidden.
    let pico = page(
        "nav li { display: inline-block; padding: 16px } nav details { display: inline; margin: -16px 0 }",
        "<nav><ul><li id=li><details id=d><summary id=s>Theme</summary><ul id=list><li>Auto</li></ul></details></li></ul></nav>",
    );
    let d = &node(&pico, "d").style;
    assert_eq!((d.margin.top, d.margin.bottom), (UiLength::default(), UiLength::default()), "{:?}", d.display);
}

#[test]
fn a_toggle_with_appearance_none_is_the_pages_box() {
    let p = page(
        "#switch { appearance: none; width: 36px; height: 20px; border: 3px solid #c2c7d0; border-radius: 20px; background-color: #c2c7d0 }\
         #switch::before { display: block; height: 100%; aspect-ratio: 1; border-radius: 50%; background: white; content: '' }\
         #check { -webkit-appearance: none; appearance: none; width: 16px; height: 16px; border: 1px solid #dee2e6; border-radius: 4px }\
         #radio { appearance: none; width: 16px; height: 16px; border-radius: 50% }",
        "<input type=checkbox role=switch id=switch><input type=checkbox id=check checked><input type=radio id=radio>\
         <input type=checkbox id=native><input type=radio id=nativeradio checked>",
    );
    // The page's own: still a toggle (a click checks it), its look the page's, its ::before built in it.
    let s = node(&p, "switch");
    assert_eq!(s.control, Control::Checkbox);
    assert!(s.page_look);
    assert_eq!((s.style.width.value, s.style.height.value), (36.0, 20.0), "the page's size");
    assert_eq!(s.children.len(), 1, "its ::before, a box in it");
    assert_ne!(p.tree[s.children[0]].style.display, UiDisplay::None);
    let c = node(&p, "check");
    assert!(c.page_look && c.control == Control::Checkbox && c.checked);
    let r = node(&p, "radio");
    assert!(r.page_look && r.control == Control::Radio);
    // The system's control, as before: not the page's look, nothing built in it.
    let n = node(&p, "native");
    assert!(!n.page_look && n.control == Control::Checkbox && n.children.is_empty());
    let nr = node(&p, "nativeradio");
    assert!(!nr.page_look && nr.control == Control::Radio && nr.checked);
}
