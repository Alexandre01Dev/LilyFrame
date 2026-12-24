//! The window has the writing mode and the direction of its page (CSS Writing Modes 3 §8, the principal writing mode): the
//! body's, which the html element then uses too, or the html element's own where the body gives the window nothing. Its
//! vertical bar stays on the right though its lines run right to left (Chromium 152, Edge 159). A change of either
//! compiles the page again; any other change of the two elements keeps them.
use lilyframe_compiler::compiler::{CompileOptions, CompiledPage, DomChanges, compile, compile_dom};
use lilyframe_compiler::html;
use lilyframe_compiler::ui::{UiOverflow, UiTextDirection, UiWritingMode, lot48};

#[path = "support/in_place.rs"]
mod in_place;
use in_place::{id, options, records};

fn page(html: &str, body: &str) -> String {
    format!("<!DOCTYPE html><html id=h {html}><head><style>.c {{ background: #123456; margin: 3px }} @media (min-width: 700px) {{ .w {{ direction: rtl }} .n {{ padding: 3px }} }}</style></head><body id=b {body}><p>a</p></body></html>")
}

/// The window's writing mode, direction and overflow, and the html element's writing mode and direction.
fn window(p: &CompiledPage) -> (UiWritingMode, UiTextDirection, UiOverflow, UiWritingMode, UiTextDirection) {
    let v = p.viewport.as_ref().expect("a viewport");
    let html = &p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("h")).expect("html").style;
    (v.writing_mode, v.text_direction, v.shown_overflow(), html.writing_mode, html.text_direction)
}

#[test]
fn the_window_takes_its_pages_writing_mode_and_direction() {
    let (ltr, rtl) = (UiTextDirection::Ltr, UiTextDirection::Rtl);
    let (horizontal, vertical_lr, vertical_rl) = (UiWritingMode::HorizontalTb, UiWritingMode::VerticalLr, UiWritingMode::VerticalRl);
    let auto = UiOverflow::Auto;
    let on_right = UiOverflow(auto.0 | lot48::OVERFLOW_BAR_ON_RIGHT);
    for (html, body, want) in [
        ("", "", (horizontal, ltr, auto, horizontal, ltr)),
        ("dir=rtl", "", (horizontal, rtl, on_right, horizontal, rtl)),
        ("", "dir=rtl", (horizontal, rtl, on_right, horizontal, rtl)),
        ("dir=rtl", "dir=ltr", (horizontal, ltr, auto, horizontal, ltr)),
        // (The body gives nothing out of an html element with containment, which keeps its own.)
        ("dir=rtl style='contain: layout'", "dir=ltr", (horizontal, rtl, on_right, horizontal, rtl)),
        // (A vertical page's bar is on the right without being told.)
        ("style='writing-mode: vertical-rl'", "", (vertical_rl, ltr, auto, vertical_rl, ltr)),
        ("", "style='writing-mode: vertical-lr; direction: rtl'", (vertical_lr, rtl, auto, vertical_lr, rtl)),
    ] {
        let p = compile(&page(html, body), CompileOptions { best_effort: true, viewport_width: 400.0, viewport_height: 300.0, ..CompileOptions::default() });
        assert_eq!(window(&p), want, "<html {html}> <body {body}>");
    }
}

/// An attribute of the html element or the body changed: `Ok` when the page changed in place is the one compiled whole.
fn changed(html: &str, body: &str, element: &str, attribute: &str, value: &str) -> Result<(), &'static str> {
    let options = || CompileOptions { keep_compilation: true, ..options() };
    let dom = html::parse(&page(html, body), false);
    let mut p = compile_dom(dom.clone(), options());
    let e = id(&dom, element);
    let was = p.dom[e].attr(attribute).map(str::to_string);
    p.dom.nodes[e].set_attr(attribute, value.into());
    let mut changes = DomChanges::default();
    changes.attributes.insert(e);
    changes.note_previous(e, attribute, was.as_deref());
    p.restructure(&changes)?;
    let mut after = dom;
    after.nodes[e].set_attr(attribute, value.into());
    let whole = compile_dom(after, options());
    assert_eq!(window(&p), window(&whole), "<html {html}> <body {body}> {element} {attribute}={value}");
    assert!(records(&p) == records(&whole), "<html {html}> <body {body}> {element} {attribute}={value}");
    Ok(())
}

#[test]
fn a_change_of_direction_compiles_the_page_again_and_another_keeps_it() {
    for (html, body, element, value) in [("", "", "b", "rtl"), ("", "", "h", "rtl"), ("dir=rtl", "", "h", "ltr"), ("dir=rtl", "dir=ltr", "b", "rtl")] {
        assert!(changed(html, body, element, "dir", value).is_err(), "<html {html}> <body {body}> {element} dir={value}");
    }
    for (html, body) in [("dir=rtl", ""), ("", "dir=rtl"), ("dir=rtl", "dir=ltr"), ("", "style='writing-mode: vertical-rl'")] {
        for element in ["h", "b"] {
            changed(html, body, element, "class", "c").unwrap_or_else(|why| panic!("<html {html}> <body {body}> {element}: {why}"));
        }
    }
}

/// In a page changed in place, and in one whose nodes stay (a bundle's).
#[test]
fn a_width_that_turns_the_page_says_it_was_not_applied() {
    for restructures in [false, true] {
        for (html, body) in [("", "class=w"), ("dir=ltr class=w", ""), ("class=w", "dir=ltr")] {
            let mut p = compile(&page(html, body), CompileOptions { best_effort: true, states: true, viewport_width: 600.0, viewport_height: 300.0, ..CompileOptions::default() });
            p.set_restructures(restructures);
            let before = p.unapplied();
            p.resize(650.0, 300.0);
            assert_eq!(p.unapplied(), before, "<html {html}> <body {body}> {restructures}");
            p.resize(800.0, 300.0);
            assert!(p.unapplied() > before, "<html {html}> <body {body}> {restructures}");
        }
        // The body's, which the html element uses, stay through a width that changes another thing of both.
        let mut p = compile(&page("class=n", "class=n dir=rtl"), CompileOptions { best_effort: true, states: true, viewport_width: 600.0, viewport_height: 300.0, ..CompileOptions::default() });
        p.set_restructures(restructures);
        let (before, was) = (p.unapplied(), window(&p));
        p.resize(800.0, 300.0);
        assert_eq!((p.unapplied(), window(&p)), (before, was), "{restructures}");
        assert_eq!(was.4, UiTextDirection::Rtl);
    }
}
