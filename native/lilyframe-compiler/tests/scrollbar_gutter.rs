//! `scrollbar-gutter` in the overflow word the core reads (its bits 12 and 13), and the viewport's: the root element's,
//! never the body's (CSS Overflow 3 §3.3; WPT css-overflow `scrollbar-gutter-propagation-*`). A script that changes it: `incremental.rs`.
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::ui::{lot48, UiOverflow};

const STABLE: u32 = lot48::OVERFLOW_GUTTER_STABLE;
const BOTH: u32 = STABLE | lot48::OVERFLOW_GUTTER_BOTH_EDGES;

fn compiled(css: &str) -> CompiledPage {
    let html = format!("<!DOCTYPE html><html><head><style>{css}</style></head><body><div id=\"d\"></div></body></html>");
    compile(&html, CompileOptions { viewport_width: 1000.0, viewport_height: 800.0, best_effort: true, ..CompileOptions::default() })
}

fn word(p: &CompiledPage, id: &str) -> u32 {
    let n = p.tree.descendants_and_self(p.root.unwrap()).into_iter().find(|&n| p.tree[n].name.as_deref() == Some(id)).unwrap();
    p.tree[n].style.overflow.0
}

#[test]
fn a_box_says_its_gutter_beside_its_overflow() {
    let auto = UiOverflow::Auto.0;
    for (value, bits) in [
        ("auto", 0),
        ("stable", STABLE),
        ("stable both-edges", BOTH),
        ("BOTH-EDGES Stable", BOTH),
        ("both-edges", 0),
        ("stable stable", 0),
        ("auto both-edges", 0),
        ("inherit", 0),
    ] {
        let p = compiled(&format!("#d {{ overflow: auto; scrollbar-gutter: {value} }}"));
        assert_eq!(word(&p, "d"), auto | bits, "{value}");
    }
    let p = compiled("#d { overflow: hidden auto; scrollbar-gutter: stable }");
    assert_eq!(lot48::overflow_axes(UiOverflow(word(&p, "d"))), (UiOverflow::Hidden, UiOverflow::Auto));
}

#[test]
fn the_viewports_gutter_is_the_root_elements() {
    let auto = UiOverflow::Auto.0;
    for (css, expected) in [
        ("html { scrollbar-gutter: stable }", auto | STABLE),
        ("html { scrollbar-gutter: stable both-edges; overflow: hidden }", UiOverflow::Hidden.0 | BOTH),
        ("html { scrollbar-gutter: stable } body { overflow: hidden }", UiOverflow::Hidden.0 | STABLE),
        ("body { scrollbar-gutter: stable }", auto),
        ("body { scrollbar-gutter: stable; overflow: hidden }", UiOverflow::Hidden.0),
    ] {
        assert_eq!(compiled(css).viewport.unwrap().overflow.0, expected, "{css}");
    }
}

/// The width of `#d`, and the root's font size, in a page of these rules.
fn sizes(css: &str, d: &str) -> (f64, f64) {
    let p = compiled(&format!("{css} #d {{ {d} }}"));
    let n = p.tree.descendants_and_self(p.root.unwrap()).into_iter().find(|&n| p.tree[n].name.as_deref() == Some("d")).unwrap();
    (p.tree[n].style.width.value, p.tree[n].style.height.value)
}

/// The viewport's units are of the room its permanent scrollbars leave: the root element's `overflow: scroll` and stable
/// gutters, on their own axes (Edge 159, probed; WPT css-values `viewport-units-gutter-*`).
#[test]
fn viewport_units_leave_the_permanent_scrollbars_out() {
    let box_ = "width: 100vw; height: 100vh";
    for (html, expected) in [
        ("", (1000.0, 800.0)),
        ("overflow: auto", (1000.0, 800.0)),
        ("overflow: scroll", (985.0, 785.0)),
        ("overflow-y: scroll", (985.0, 800.0)),
        ("overflow-x: scroll", (1000.0, 785.0)),
        ("scrollbar-gutter: stable", (985.0, 800.0)),
        ("scrollbar-gutter: stable both-edges", (970.0, 800.0)),
        ("scrollbar-gutter: stable; writing-mode: vertical-rl", (1000.0, 785.0)),
        ("overflow-y: scroll; scrollbar-width: thin", (990.0, 800.0)),
        ("overflow-y: scroll; scrollbar-width: none", (1000.0, 800.0)),
    ] {
        assert_eq!(sizes(&format!("html {{ {html} }}"), box_), expected, "{html}");
    }
    // Nor a bar the page draws, but where the standard properties win over it.
    assert_eq!(sizes("html { overflow-y: scroll } html::-webkit-scrollbar { width: 300px }", box_), (1000.0, 800.0));
    assert_eq!(sizes("html { overflow-y: scroll } html::-webkit-scrollbar { background: red }", box_), (1000.0, 800.0));
    assert_eq!(sizes("html { overflow-y: scroll; scrollbar-width: thin } html::-webkit-scrollbar { width: 300px }", box_), (990.0, 800.0));
    // Not the body's; the other units; the root's own lengths, but its font size, found before.
    assert_eq!(sizes("body { overflow-y: scroll }", box_), (1000.0, 800.0));
    assert_eq!(sizes("html { overflow-y: scroll }", "width: 100svw; height: 100cqw"), (985.0, 985.0));
    assert_eq!(sizes("html { overflow-y: scroll; font-size: 10vw }", "width: 1rem; height: 100dvw"), (100.0, 985.0));
    let p = compiled("html { overflow-y: scroll; width: 100vw }");
    assert_eq!(p.tree[p.root.unwrap()].style.width.value, 985.0);
}

#[test]
fn a_width_that_gives_the_root_a_scrollbar_changes_the_units() {
    let css = "@media (max-width: 599px) { html { overflow-y: scroll } } #d { width: 100vw }";
    let html = format!("<!DOCTYPE html><html><head><style>{css}</style></head><body><div id=\"d\"></div></body></html>");
    let at = |width| compile(&html, CompileOptions { viewport_width: width, viewport_height: 800.0, states: true, best_effort: true, ..CompileOptions::default() });
    let mut p = at(1000.0);
    p.set_restructures(true);
    let d = p.tree.descendants_and_self(p.root.unwrap()).into_iter().find(|&n| p.tree[n].name.as_deref() == Some("d")).unwrap();
    for (width, expected) in [(500.0, 485.0), (1000.0, 1000.0), (590.0, 575.0)] {
        p.resize(width, 800.0);
        assert_eq!(p.tree[d].style.width.value, expected, "at {width}");
    }
}
