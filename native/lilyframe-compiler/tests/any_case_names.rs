//! Classes and ids match whatever their case in a quirks-mode page (Selectors 4 §4.1; ASCII letters only), and as written
//! in any other: `any_case_names.html` read in both, its colours held to Chromium 152.0.7977.30's; then attributes a script
//! changes, compiled in place, against the same DOM compiled again.
use lilyframe_compiler::compiler::{CompiledPage, DomChanges, compile_dom};
use lilyframe_compiler::html::{self, DOCUMENT, Dom, ElementId};

#[path = "support/in_place.rs"]
mod in_place;
use in_place::{element, id, options, records};

fn computed(page: &mut CompiledPage, e: ElementId, property: &str) -> String {
    page.resolved_style(e, None, None, Some(property)).unwrap().pop().unwrap().1
}

/// The red of each `i`'s colour, with a `b` when `:not(.Six)…` gave it its background.
fn told(page: &mut CompiledPage) -> String {
    let all: Vec<ElementId> = page.dom.descendants_and_self(DOCUMENT).into_iter().filter(|&e| page.dom[e].tag == "i").collect();
    let mut told = Vec::new();
    for e in all {
        let red: String = computed(page, e, "color").chars().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect();
        told.push(red + if computed(page, e, "background-color") == "rgb(6, 0, 0)" { "b" } else { "" });
    }
    told.join(" ")
}

fn open(doctype: &str, body: &str) -> CompiledPage {
    compile_dom(html::parse_with(&format!("{doctype}{body}"), false, true), options())
}

const PAGE: &str = include_str!("any_case_names.html");

/// The class a script gives the page's html element, changed in place.
fn with_js(mut page: CompiledPage) -> CompiledPage {
    let html = page.dom.descendants_and_self(DOCUMENT).into_iter().find(|&e| page.dom[e].tag == "html").unwrap();
    assert!(page.restyle_attributes(&[(html, "class".into(), Some("JS".into()))]).is_some());
    page
}

#[test]
fn names_match_as_chromium_matches_them_in_each_mode() {
    let quirks = "1b 2b 3 4 5b 0 7b 8b 0b 9b 10b 0b 11b 0b 0b 13b 0 15b 0b 17b 18b 0b 0b 19b 20b 21b 0b 22b";
    let standards = "0b 0b 0 0 0b 0b 0b 0b 0b 0b 0b 0b 0b 0b 0b 13b 0 0b 0b 1b 0b 0b 0b 0b 0b 0b 0b 0b";
    for (doctype, wanted) in [("", quirks), ("<!DOCTYPE HTML PUBLIC '-//W3C//DTD HTML 3.2//EN'>", quirks), ("<!doctype html>", standards)] {
        assert_eq!(told(&mut with_js(open(doctype, PAGE))), wanted, "{doctype}");
    }
}

const CHANGED: &str = "<style>.Open .Leaf { width: 11px } #PANEL { height: 12px } .Item:hover { color: red } .Shut + .Next { margin-left: 13px }
    .Has:has(.FLAG) { padding: 14px } [class~=Open] { border: 1px solid } .a:not(.B) { top: 15px }</style>
    <div id=d><div class=leaf>x</div></div><div id=e class=next>y</div><div id=f class=HAS><b id=g>z</b></div><div id=h class=A>w</div>";

/// Attributes changed one after the other, the page compiled in place each time: as the same DOM compiled again.
#[test]
fn names_changed_by_a_script_are_followed_whatever_their_case() {
    for doctype in ["", "<!doctype html>"] {
        let mut page = open(doctype, CHANGED);
        assert_eq!(page.dom.matches_in_any_case(), doctype.is_empty());
        let mut widths = Vec::new();
        for (on, name, value) in [
            ("d", "class", Some("OPEN")), ("d", "class", Some("open")), ("d", "class", Some("Shut x")), ("d", "class", Some("SHUT")), ("d", "class", None),
            ("e", "class", Some("next PANEL")), ("g", "class", Some("Flag")), ("g", "class", Some("flag2")), ("h", "class", Some("a b")), ("h", "class", Some("A")),
            ("h", "id", Some("Panel")), ("Panel", "id", Some("h")), ("d", "class", Some("Open")),
        ] {
            let mut changes = DomChanges::default();
            let e = id(&page.dom, on);
            changes.note_previous(e, name, page.dom[e].attr(name).map(str::to_string).as_deref());
            changes.attributes.insert(e);
            match value {
                Some(v) => page.dom[e].set_attr(name, v.into()),
                None => _ = page.dom[e].remove_attr(name),
            }
            page.dom.name(e);
            page.restructure(&changes).unwrap_or_else(|why| panic!("{on} {name} {value:?}: {why}"));
            let again = compile_dom(page.dom.clone(), options());
            assert!(records(&page) == records(&again), "{doctype} {on} {name}={value:?}");
            let leaf = page.dom.descendants_and_self(DOCUMENT).into_iter().find(|&e| page.dom[e].attr("class") == Some("leaf")).unwrap();
            widths.push(computed(&mut page, leaf, "width") == "11px");
        }
        // (`.Open .Leaf` matches in quirks mode alone, while `#d` has the class, whatever its case.)
        let wanted: Vec<bool> = (0..13).map(|at| doctype.is_empty() && [0, 1, 12].contains(&at)).collect();
        assert_eq!(widths, wanted, "{doctype}");
    }
}

/// An element made by a script has its names too, and a page set to another mode every one of them.
#[test]
fn a_made_element_and_a_mode_set_make_the_names_again() {
    let mut dom: Dom = html::parse("<body>", false);
    let made = element(&mut dom, "p", &[("class", "Foo BAR"), ("id", "Up")], None);
    let names = |dom: &Dom| (dom[made].id_name().map(str::to_string), dom[made].class_names().map(str::to_string), dom[made].attr("class").map(str::to_string));
    let written = |s: &str| Some(s.to_string());
    assert_eq!(names(&dom), (written("up"), written("foo bar"), written("Foo BAR")));
    dom.match_in_any_case(false);
    assert_eq!(names(&dom), (written("Up"), written("Foo BAR"), written("Foo BAR")));
    dom.match_in_any_case(true);
    dom[made].set_attr("class", "low É".into());
    dom.name(made);
    assert_eq!(names(&dom), (written("up"), written("low É"), written("low É")));
}
