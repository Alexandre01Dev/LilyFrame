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
