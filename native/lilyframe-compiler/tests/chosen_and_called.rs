//! `if()` (CSS Values 5 §8) and the page's own `@function` (CSS Mixins 1), in whatever property reads them: Edge 159's
//! answers, each asked of it.

use lilyframe_compiler::cascade::{supports, supports_declaration};
use lilyframe_compiler::compiler::{CompileOptions, CompiledPage, compile};
use lilyframe_compiler::html::DOCUMENT;

fn page(css: &str, body: &str) -> CompiledPage {
    let options = CompileOptions { best_effort: true, states: true, keep_compilation: true, viewport_width: 400.0, viewport_height: 300.0, ..CompileOptions::default() };
    compile(&format!("<!DOCTYPE html><style>{css}</style>{body}"), options)
}

fn told(page: &mut CompiledPage, id: &str, name: &str) -> String {
    let node = page.dom.find_by_id(DOCUMENT, id).unwrap();
    let told = page.resolved_style(node, None, None, None).unwrap();
    told.into_iter().find(|(n, _)| *n == name).unwrap_or_else(|| panic!("no {name}")).1
}

/// `property` as computed of an element with these declarations, in a page with these rules before.
fn computed(rules: &str, declarations: &str, property: &str) -> String {
    let mut page = page(&format!("{rules} #a {{ --k: 1; font-size: 20px; {declarations} }}"), "<div id=a>x</div>");
    told(&mut page, "a", property)
}

fn width(rules: &str, declarations: &str, value: &str) -> String {
    computed(rules, &format!("{declarations}; width: {value}"), "width")
}

#[test]
fn an_if_gives_its_first_branch_that_holds() {
    for (value, is) in [
        ("if(style(--k: 1): 10px)", "10px"),
        ("if(style(--k: 2): 10px)", "auto"),
        ("if()", "auto"),
        ("if(style(--k: 1): )", "auto"),
        ("10px if(style(--k:2): 1px)", "auto"),
        ("10px if(style(--k:1): )", "10px"),
        ("if(style(--k: 1): 10px else: 2px)", "auto"),
        ("if(style(--k: 2): 10px; style(--k: 1): 20px; else: 30px)", "20px"),
        ("if(style(--k:2): 10px; else: 30px;)", "30px"),
        ("IF(ELSE: 10px)", "10px"),
        ("if(style(--k: 1): if(style(--k: 2): 1px; else: 2px); else: 3px)", "2px"),
        ("calc(1px + if(style(--k: 1): 10px; else: 30px) * 2)", "21px"),
        // What is asked.
        ("if(style(--k): 10px; else: 30px)", "10px"),
        ("if(style(--none): 10px; else: 30px)", "30px"),
        ("if(not style(--none): 10px; else: 30px)", "10px"),
        ("if(style(--k: 1) and style(--none): 10px; else: 30px)", "30px"),
        ("if((style(--k: 1) or style(--none)) and media(width > 100px): 10px; else: 30px)", "10px"),
        ("if(style((--k: 1) and (not (--z: 1))): 10px; else: 30px)", "10px"),
        ("if(media(width < 100px): 10px; else: 30px)", "30px"),
        ("if(media(print): 10px; else: 30px)", "30px"),
        ("if(media((width > 10px) and (height > 10px)): 10px; else: 30px)", "10px"),
        ("if(supports(display: grid): 10px; else: 30px)", "10px"),
        ("if(supports(color: foo): 10px; else: 30px)", "30px"),
        ("if(supports((display:grid) and (selector(:has(a)))): 10px; else: 30px)", "10px"),
        // (What is not known is neither.)
        ("if(foo(1): 10px; else: 30px)", "30px"),
        ("if(not foo(1): 10px; else: 30px)", "30px"),
        ("if(style(font-size: 20px): 10px; else: 30px)", "30px"),
        ("if(style(--k > 0): 10px; else: 30px)", "10px"),
        ("if(style(0 < --k <= 1): 10px; else: 30px)", "10px"),
        ("if(style(1px < --k): 10px; else: 30px)", "30px"),
        ("if(style(--k: initial): 10px; else: 30px)", "30px"),
        ("if(style(--none: initial): 10px; else: 30px)", "10px"),
    ] {
        assert_eq!(width("", "", value), is, "{value}");
    }
    assert_eq!(width("", "--l: 21px", "if(style(--l > 1em): 10px; else: 30px)"), "10px");
    assert_eq!(width("", "--l: 19px", "if(style(--l > 1em): 10px; else: 30px)"), "30px");
    assert_eq!(width("", "--m: 1", "if(style(--k: var(--m)): 10px; else: 30px)"), "10px");
    let length = "@property --p { syntax: '<length>'; inherits: true; initial-value: 0px }";
    assert_eq!(width(length, "--p: 20px", "if(style(--p: 1em): 10px; else: 30px)"), "10px");
    // Asked of the property it is the value of: no value.
    assert_eq!(width("", "--x: if(style(--x: 1): 10px; else: 30px)", "var(--x, 7px)"), "7px");
}

#[test]
fn an_if_is_read_in_any_property() {
    for (property, value, is) in [
        ("color", "if(style(--k: 1): #800080; else: red)", "rgb(128, 0, 128)"),
        ("opacity", "calc(if(style(--k: 1): .5; else: 1) / 2)", "0.25"),
        ("z-index", "if(style(--k: 1): 3; else: 1)", "3"),
        ("background-image", "linear-gradient(if(style(--k: 1): red; else: blue), blue)", "linear-gradient(rgb(255, 0, 0), rgb(0, 0, 255))"),
        ("border-top-width", "if(style(--k: 1): 4px; else: 1px)", "4px"),
        ("transition-duration", "if(style(--k: 1): 2s; else: 1s)", "2s"),
    ] {
        assert_eq!(computed("", &format!("border-top-style: solid; {property}: {value}"), property), is, "{property}: {value}");
    }
    assert_eq!(computed("", "margin: 1px if(style(--k: 1): 4px; else: 1px)", "margin-left"), "4px");
    // The one before it stays where no branch holds? No: it is known only once computed.
    assert_eq!(computed("", "z-index: 5; z-index: if(style(--k: 2): 3)", "z-index"), "auto");
    let mut inline = page("", "<div id=a style='--k: 1; width: if(style(--k: 1): 10px; else: 30px); height: 5px'>x</div>");
    assert_eq!((told(&mut inline, "a", "width"), told(&mut inline, "a", "height")), ("10px".into(), "5px".into()));
    assert!(supports("(width: if(else: 1px))") && supports_declaration("color", "if(style(--a): red; else: blue)") && supports_declaration("width", "--mine(2)"));
}

#[test]
fn a_media_query_of_an_if_is_asked_again_when_the_window_changes() {
    let mut page = page("#a { width: if(media(width > 500px): 10px; else: 30px) } #b { width: --f() } @function --f() { result: 1px; @media (width > 500px) { result: 2px } }", "<div id=a></div><div id=b></div>");
    assert_eq!((told(&mut page, "a", "width"), told(&mut page, "b", "width")), ("30px".into(), "1px".into()));
    page.resize(600.0, 300.0);
    assert_eq!((told(&mut page, "a", "width"), told(&mut page, "b", "width")), ("10px".into(), "2px".into()));
}

#[test]
fn a_function_gives_its_result() {
    for (rules, declarations, value, is) in [
        ("@function --f() { result: 10px }", "", "--f()", "10px"),
        ("@function --f() { result: 10px }", "", "--F()", "auto"),
        ("@function --f() { result: 10px }", "", "--g()", "auto"),
        // Its arguments: as many as it has parameters, those without a default given.
        ("@function --f() { result: 10px }", "", "--f(1)", "auto"),
        ("@function --f(--a) { result: 10px }", "", "--f()", "auto"),
        ("@function --f(--a: 3px) { result: var(--a, 7px) }", "", "--f()", "3px"),
        ("@function --f(--a, --b: var(--a)) { result: calc(var(--a) + var(--b)) }", "", "--f(1px)", "2px"),
        ("@function --f(--a) { result: max(var(--a)) }", "", "--f({1px, 2px})", "2px"),
        ("@function --f(--a) { result: calc(var(--a) * 2) }", "", "--f(1px + 1px)", "3px"),
        ("@function --f(--a: 4px) { result: var(--a) }", "", "--f(var(--none))", "4px"),
        ("@function --f(--a) { result: var(--a, 5px) }", "", "--f(var(--none))", "5px"),
        ("@function --f(--a) { result: var(--a) }", "--a: 9px", "--f(var(--a))", "9px"),
        ("@function --f(--a, --a) { result: 5px }", "", "--f(1)", "auto"),
        // Its types.
        ("@function --f(--a <length>: 9px) { result: var(--a) }", "", "--f(abc)", "9px"),
        ("@function --f(--a <length>) { result: calc(var(--a) * 2) }", "", "--f(1em)", "40px"),
        ("@function --f(--a <length>) { result: calc(var(--a) * 2) }", "", "--f(1px + 1px)", "auto"),
        ("@function --f(--a type(<length> | <number>)) { result: var(--a) }", "", "--f(5px)", "5px"),
        ("@function --f() returns <length> { result: 10 }", "", "--f()", "auto"),
        ("@function --f() returns type(<length> | <percentage>) { result: 10px }", "", "--f()", "10px"),
        // Its own custom properties, and those of the element.
        ("@function --f() { --l: 4px; result: calc(var(--l) * 2) }", "--l: 9px", "--f()", "8px"),
        ("@function --f() { result: calc(var(--l) * 2) }", "--l: 9px", "--f()", "18px"),
        ("@function --f(--a) { --a: calc(var(--a) * 2); result: var(--a, 5px) }", "", "--f(1px)", "5px"),
        ("@function --f() { --l: inherit; result: var(--l) }", "--l: 9px", "--f()", "9px"),
        ("@function --f() { --l: initial; result: var(--l, 3px) }", "--l: 9px", "--f()", "3px"),
        ("@function --f() { result: 1px; @media (width > 10px) { result: 2px } }", "", "--f()", "2px"),
        ("@function --f() { @media (width > 10px) { result: 2px } result: 1px }", "", "--f()", "1px"),
        ("@function --f() { result: 1px; @supports (display: grid) { --z: 3px; result: var(--z) } }", "", "--f()", "3px"),
        // Which one of a name.
        ("@function --f() { result: 1px } @function --f() { result: 2px }", "", "--f()", "2px"),
        ("@layer a, b; @layer b { @function --f() { result: 1px } } @layer a { @function --f() { result: 2px } }", "", "--f()", "1px"),
        ("@function --f() { result: 1px } @layer a { @function --f() { result: 2px } }", "", "--f()", "1px"),
        ("@function --f() { result: 1px } @media print { @function --f() { result: 2px } }", "", "--f()", "1px"),
        // One in another, and in itself: no value.
        ("@function --f() { result: --g() } @function --g() { result: 6px }", "", "--f()", "6px"),
        ("@function --f(--a) { result: calc(var(--a) + 1px) }", "", "--f(--f(1px))", "3px"),
        ("@function --f() { result: --f() }", "--q: --f()", "var(--q, 8px)", "8px"),
        ("@function --f(--x) { result: if(style(--x: 0): 1px; else: --f(0)) }", "", "--f(0)", "1px"),
        ("@function --f(--x) { result: if(style(--x: 0): 1px; else: --f(0)) }", "", "--f(1)", "auto"),
        ("@function --f { result: 1px }", "", "--f()", "auto"),
    ] {
        assert_eq!(width(rules, declarations, value), is, "{rules} {declarations} {value}");
    }
    assert_eq!(computed("@function --f(--c <color>) returns <color> { result: color-mix(in srgb, var(--c), blue) }", "color: --f(red)", "color"), "rgb(128, 0, 128)");
}

/// Calls that double at each level, of nothing or of a long text, end.
#[test]
fn functions_that_multiply_are_bounded() {
    for result in ["", "if(style(--none): 1)", "aaaaaaaaaaaaaaaaaaaa"] {
        let mut rules: String = (0..30).map(|n| format!("@function --f{n}() {{ result: --f{}() --f{}() }}", n + 1, n + 1)).collect();
        rules += &format!("@function --f30() {{ result: {result} }}");
        let started = std::time::Instant::now();
        assert_eq!(width(&rules, "", "--f0()"), "auto");
        assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
    }
}

/// An attribute is not told by which address an `if()` asks for.
#[test]
fn an_if_on_an_attribute_chooses_no_address() {
    let of = |value: &str| {
        let mut page = page(&format!("#a {{ --v: attr(data-v type(*)); background-image: {value} }}"), "<div id=a data-v=1></div>");
        told(&mut page, "a", "background-image")
    };
    assert_eq!(of("if(style(--v: 1): url(https://a.test/1); else: url(https://a.test/2))"), "none");
    assert_eq!(of("if(style(--v: 1): linear-gradient(red, red); else: none)"), "linear-gradient(rgb(255, 0, 0), rgb(255, 0, 0))");
}
