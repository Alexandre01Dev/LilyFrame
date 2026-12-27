//! A custom property changed on an element that nothing under it reads: what is under it is not built again
//! (`compiler/unread.rs`), and the page is what the same DOM compiled from nothing is.

use lilyframe_compiler::compiler::{compile_dom, CompiledPage, DomChanges};
use lilyframe_compiler::html;

#[path = "support/in_place.rs"]
mod in_place;
use in_place::{id, options, records};

fn page_of(css: &str, under: &str) -> CompiledPage {
    let text = format!(
        "<!doctype html><html><head><style>p:hover {{ color: red }} #x {{ --a: 1px; width: var(--a) }} {css}</style></head>
         <body><div id=x><p>one <b>two</b></p><section id=y>{under}</section></div></body></html>"
    );
    compile_dom(html::parse_with(&text, false, true), options())
}

/// `--a` changed on `#x`: how many nodes were patched. Compared with the same DOM compiled from nothing.
fn changed(page: &mut CompiledPage, value: &str) -> usize {
    let e = id(&page.dom, "x");
    let mut changes = DomChanges::default();
    changes.note_previous(e, "style", page.dom[e].attr("style"));
    page.dom[e].set_attr("style", format!("--a: {value}"));
    changes.attributes.insert(e);
    let r = page.restructure(&changes).expect("in place");
    let (here, fresh) = (records(page), records(&compile_dom(page.dom.clone(), options())));
    assert_eq!(here.len(), fresh.len(), "as many nodes: {value}");
    for (i, (a, b)) in here.iter().zip(&fresh).enumerate() {
        assert!(a == b, "node {i} differs: {value}");
    }
    r.patched.len()
}

#[test]
fn what_reads_a_changed_custom_property_is_built_again_wherever_it_reads_it() {
    for (css, under) in [
        ("p { height: var(--a) }", ""),
        ("p::before { content: 'x'; width: var(--a) }", ""),
        ("* { margin-left: var(--a) }", ""),
        ("#y { --b: calc(var(--a) * 2) } i { padding: var(--b) }", "<i>deep</i>"),
        ("#y { --a: 3px } i { padding: var(--a) }", "<i>its own</i>"),
        ("#y { padding: var(--c, var(--a)) }", ""),
        ("", "<i style='padding: var(--a)'>written on it</i>"),
        ("@keyframes k { to { padding: var(--a) } } i { animation: k 1s }", "<i>moved</i>"),
        ("@container style(--a: 5px) { i { padding: 9px } }", "<i>asked</i>"),
        ("rect { x: var(--a) }", "<svg width=20 height=20><rect width=5 height=5 /></svg>"),
        ("", "<svg width=20 height=20><rect width=5 height=5 style='x: var(--a)' /></svg>"),
        ("@property --a { syntax: '<length>'; inherits: true; initial-value: 0px } i { height: var(--a); display: block }", "<i>typed</i>"),
    ] {
        let mut page = page_of(css, under);
        for value in ["5px", "7px", "initial", "9px"] {
            changed(&mut page, value);
        }
    }
}

#[test]
fn what_does_not_read_it_keeps_its_box_and_is_given_the_value() {
    for css in ["", "@property --a { syntax: '<length>'; inherits: true; initial-value: 0px }", "#y { --b: 4px }"] {
        let mut page = page_of(css, "<i>deep</i>");
        for value in ["5px", "7px"] {
            assert_eq!(changed(&mut page, value), 1, "{css}: the element alone");
            for name in ["x", "y"] {
                let e = id(&page.dom, name);
                assert_eq!(page.resolved_custom(e, None, "--a").as_deref(), Some(value), "{css}: #{name}");
            }
        }
        // (Read from now on: by a style written on an element under it.)
        let y = id(&page.dom, "y");
        let mut changes = DomChanges::default();
        changes.note_previous(y, "style", None);
        page.dom[y].set_attr("style", "height: var(--a)".to_string());
        changes.attributes.insert(y);
        page.restructure(&changes).expect("in place");
        assert!(changed(&mut page, "11px") >= 2, "{css}: both");
    }
}
