//! A shadow tree's style sheets style that tree (CSS Scoping 1): its own elements, its host (`:host`, `:host()`,
//! `:host-context()`), what its slots show (`::slotted()`); the document's style the document's, and the parts a shadow
//! tree names (`::part()`). The page is written flat, as the scripts' DOM gives it: `data-tree` is the shadow tree an
//! element is in, `data-host` the one it hosts.
use lilyframe_compiler::compiler::{CompileOptions, CompiledPage, compile_dom};
use lilyframe_compiler::html::{self, DOCUMENT, Dom};

fn flat(html: &str) -> Dom {
    let mut dom = html::parse(html, false);
    for e in dom.descendants_and_self(DOCUMENT) {
        let number = |name: &str| dom[e].attr(name).and_then(|v| v.parse().ok()).unwrap_or(0);
        let (tree, shadow) = (number("data-tree"), number("data-host"));
        dom[e].tree = tree;
        dom[e].shadow = shadow;
    }
    dom
}

fn compiled(dom: Dom) -> CompiledPage {
    compile_dom(dom, CompileOptions { viewport_width: 800.0, viewport_height: 600.0, best_effort: true, ..CompileOptions::default() })
}

/// The width and the height of the element of this id, in pixels.
fn size(p: &CompiledPage, id: &str) -> (f64, f64) {
    let style = &p.tree.nodes.iter().find(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no {id}")).style;
    (style.width.value, style.height.value)
}

#[test]
fn a_trees_rules_stay_in_it() {
    let p = compiled(flat(
        "<!doctype html><style>div { width: 10px; height: 10px } .in { width: 90px !important }</style>
         <div id=out class=own></div>
         <x-a data-host=5 style='display:block'><style data-tree=5>div { width: 20px } .own { height: 30px }</style>
           <div id=in class='own in' data-tree=5></div><div id=slotted class=own></div></x-a>",
    ));
    assert_eq!(size(&p, "out"), (10.0, 10.0));
    assert_eq!(size(&p, "in"), (20.0, 30.0));
    assert_eq!(size(&p, "slotted"), (10.0, 10.0), "a slotted child is the document's");
}

#[test]
fn a_host_is_styled_from_within_and_the_documents_rules_win() {
    let css = ":host { display: block; width: 40px; height: 41px } :host(.big) { width: 60px } :host-context(.dark) { height: 70px } x-a { width: 1px }";
    let p = compiled(flat(&format!(
        "<!doctype html><style>#b {{ width: 50px }}</style>
         <x-a id=a data-host=5><style data-tree=5>{css}</style></x-a>
         <x-a id=b data-host=6><style data-tree=6>{css}</style></x-a>
         <x-a id=c class=big data-host=7><style data-tree=7>{css}</style></x-a>
         <section class=dark><x-a id=d data-host=8><style data-tree=8>{css}</style></x-a></section>"
    )));
    assert_eq!(size(&p, "a"), (40.0, 41.0));
    assert_eq!(size(&p, "b"), (50.0, 41.0), "the document's rule over the tree's");
    assert_eq!(size(&p, "c"), (60.0, 41.0));
    assert_eq!(size(&p, "d"), (40.0, 70.0));
}

#[test]
fn slotted_children_and_parts_are_reached_from_the_other_tree() {
    let p = compiled(flat(
        "<!doctype html><style>x-a::part(title) { height: 15px } x-a::part(none) { height: 99px } b { display: block; width: 5px }</style>
         <x-a data-host=5 style='display:block'><style data-tree=5>
            ::slotted(b) { height: 25px; width: 25px } ::slotted(i) { height: 26px } h3 { width: 35px; height: 36px } b { height: 99px }</style>
           <h3 id=title part='title other' data-tree=5></h3>
           <slot data-tree=5><b id=child></b></slot></x-a>
         <b id=outside></b>",
    ));
    assert_eq!(size(&p, "title"), (35.0, 15.0));
    assert_eq!(size(&p, "child"), (5.0, 25.0), "the document's rule over ::slotted()");
    assert_eq!(size(&p, "outside").0, 5.0);
}

#[test]
fn adopted_sheets_come_after_the_trees_own() {
    let mut dom = flat(
        "<!doctype html><style>div { width: 10px }</style><div id=out></div>
         <x-a data-host=5 style='display:block'><style data-tree=5>div { width: 20px; height: 21px }</style><div id=a data-tree=5></div></x-a>
         <x-a data-host=6 style='display:block'><div id=b data-tree=6></div></x-a>",
    );
    let shared: std::sync::Arc<str> = "div { width: 30px }".into();
    for e in dom.descendants_and_self(DOCUMENT) {
        if dom[e].shadow != 0 {
            dom[e].adopted = vec![shared.clone()];
        }
    }
    dom[DOCUMENT].adopted = vec!["div { height: 12px }".into()];
    let p = compiled(dom);
    assert_eq!(size(&p, "out"), (10.0, 12.0));
    assert_eq!(size(&p, "a"), (30.0, 21.0));
    assert_eq!(size(&p, "b").0, 30.0);
}

fn built(p: &CompiledPage, id: &str) -> bool {
    p.tree.nodes.iter().any(|n| n.name.as_deref() == Some(id))
}

/// A declarative shadow root (`<template shadowrootmode>`, HTML §13.2.6.4.7) is its host's shadow tree, as one a script
/// attaches: its sheet styles it alone, its slots show the host's children by name (the default one its text and
/// children of no slot), their own content when none is theirs; what no slot takes is not shown. The page is compiled
/// as that flat tree.
#[test]
fn a_declarative_shadow_root_is_its_hosts_shadow_tree() {
    let p = compiled(html::parse(
        "<!doctype html><style>div { width: 10px; height: 10px } b { display: block; width: 5px }</style>
         <div id=host><template shadowrootmode=open><style>div { width: 20px; height: 21px } ::slotted(b) { height: 25px }</style>
           <div id=in></div><slot name=s></slot><slot><i id=fallback>x</i></slot><slot name=t><i id=own>o</i></slot></template>
           <b id=named slot=s></b><b id=unnamed></b><b id=lost slot=nowhere></b></div>
         <div id=out></div>",
        false,
    ));
    assert_eq!(size(&p, "in"), (20.0, 21.0));
    assert_eq!(size(&p, "out"), (10.0, 10.0), "the tree's sheet styles it alone");
    assert_eq!(size(&p, "named"), (5.0, 25.0));
    assert_eq!(size(&p, "unnamed"), (5.0, 25.0));
    assert!(built(&p, "own"), "a slot nothing is assigned to shows its own");
    assert!(!built(&p, "fallback") && !built(&p, "lost"));
    let host = p.dom.find_by_id(DOCUMENT, "host").unwrap();
    assert!(p.dom[host].shadow != 0 && !p.dom[host].children.iter().any(|&c| p.dom[c].tag == "template"));
}

/// Only an HTML element of HTML's list or a custom element hosts one, and only one: another template stays a template,
/// its content not shown; so does one of another mode than open or closed.
#[test]
fn a_template_that_declares_no_shadow_root_stays_a_template() {
    let p = compiled(html::parse(
        "<!doctype html><em><template shadowrootmode=open><b id=a>a</b></template></em>
         <x-y><template shadowrootmode=closed><b id=b>b</b><slot></slot></template><template shadowrootmode=open><b id=c>c</b></template></x-y>
         <div><template shadowrootmode=other><b id=d>d</b></template></div>",
        false,
    ));
    assert!(built(&p, "b"));
    assert!(!built(&p, "a") && !built(&p, "c") && !built(&p, "d"));
    assert!(!p.unsupported.iter().any(|u| u.contains("shadow")), "{:?}", p.unsupported);
}

/// A component put in the page whose sheet has @keyframes and animates its host (Le Monde's consent box: 2,200 elements
/// restyled): it and what is in it, with the other instances of its sheet, not the page.
#[test]
fn a_components_keyframes_restyle_its_instances_alone() {
    use lilyframe_compiler::compiler::DomChanges;
    let css = "@keyframes turn { from { opacity: 0 } } :host { display: block; animation: turn 1s } i { margin: 2px }";
    let page = |two: bool| {
        let second = if two { format!("<x-a id=b data-host=6><style data-tree=6>{css}</style><i data-tree=6>i</i></x-a>") } else { String::new() };
        format!("<!doctype html><html><body id=body>{}<x-b id=a data-host=5><style data-tree=5>i {{ margin: 1px }}</style><i data-tree=5>i</i></x-b>{second}</body></html>", "<p>p</p>".repeat(40))
    };
    let options = || CompileOptions { viewport_width: 800.0, viewport_height: 600.0, best_effort: true, states: true, keep_compilation: true, ..CompileOptions::default() };
    let mut live = compile_dom(flat(&page(false)), options());
    // (The component as the parser gives it, under the live page's body.)
    let whole = flat(&page(true));
    let from = whole.find_by_id(DOCUMENT, "b").unwrap();
    let body = live.dom.find_by_id(DOCUMENT, "body").unwrap();
    fn copy(whole: &Dom, from: usize, to: &mut Dom, parent: usize) {
        let mut e = whole[from].clone();
        let children = std::mem::take(&mut e.children);
        e.parent = None;
        let here = to.create(e);
        to.add(parent, here);
        for c in children {
            copy(whole, c, to, here);
        }
    }
    copy(&whole, from, &mut live.dom, body);
    let r = live.restructure(&DomChanges { sheets: true, parents: [body].into_iter().collect(), ..Default::default() }).expect("in place");
    assert!(r.restyled <= 6, "{} elements restyled", r.restyled);
    let fresh = compile_dom(live.dom.clone(), options());
    let section = |p: &CompiledPage| lilyframe_compiler::record::node_section(&p.tree, p.root.unwrap());
    let differences = lilyframe_compiler::record::describe_differences(&section(&live), &section(&fresh), 8);
    assert!(differences.is_empty(), "{differences:?}");
}

/// What may follow `::slotted()` and `::part()`; another selector takes its whole rule with it.
#[test]
fn few_selectors_follow_slotted_and_part() {
    for (selector, read) in [
        ("::slotted(b)::before", true),
        ("::slotted(b)::before::marker", true),
        ("::slotted(b)::marker", true),
        ("::slotted(b)::backdrop", true),
        ("::slotted(b)::first-letter", false),
        ("::slotted(b)::first-line", false),
        ("::slotted(b)::selection", false),
        ("::slotted(b)::-webkit-scrollbar", false),
        ("::slotted(b)::before:hover", false),
        ("::slotted(b):hover", false),
        ("::slotted(b):first-child", false),
        ("::slotted(b):is(b)", false),
        ("::slotted(b):not(i)::before", false),
    ] {
        let p = compiled(flat(&format!(
            "<!doctype html><x-a data-host=5 style='display:block'><style data-tree=5>{selector}, ::slotted(b) {{ width: 25px }}</style>
               <slot data-tree=5><b id=child></b></slot></x-a>"
        )));
        assert_eq!(size(&p, "child").0 == 25.0, read, "{selector}");
    }
    for (selector, read) in [
        ("::part(a):hover", true),
        ("::part(a):lang(en)", true),
        ("::part(a):is(b)", true),
        ("::part(a)::before", true),
        ("::part(a)::first-letter", true),
        ("::part(a):not(:hover)", true),
        ("::part(a)::first-line", false),
        ("::part(a):first-child", false),
        ("::part(a):nth-of-type(2)", false),
        ("::part(a):empty", false),
        ("::part(a):has(b)", false),
        ("::part(a):root", false),
        ("::part(a):not(:first-child)", false),
        ("::part(a):not(b)", false),
        ("::part(a).b", false),
        ("::part(a) b", false),
    ] {
        let p = compiled(flat(&format!(
            "<!doctype html><style>x-a{selector}, x-a::part(a) {{ width: 25px }}</style>
             <x-a data-host=5 style='display:block'><b id=child part=a data-tree=5></b></x-a>"
        )));
        assert_eq!(size(&p, "child").0 == 25.0, read, "{selector}");
    }
}
