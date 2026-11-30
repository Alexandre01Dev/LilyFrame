//! CSS anchor positioning's functions (`anchor()`, `anchor-size()`), which no layout of the engine resolves, are values
//! it drops, as a browser without them drops them: the declaration before one (its fallback) stays, and `@supports`
//! and `CSS.supports` (the host answers the bridge's with `supports` and `supports_declaration`) answer false. Before,
//! `top: 10px; top: anchor(bottom)` kept `anchor(bottom)` and the element sat where `position: absolute` alone put it,
//! and both questions answered true (a known property took any value with a function in it).
use lilyframe_compiler::cascade::{supports, supports_declaration};
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::ui::UiLength;

fn compiled(css: &str) -> CompiledPage {
    compile(
        &format!(r#"<!DOCTYPE html><style>{css}</style><body><div id="a">x</div>"#),
        CompileOptions { viewport_width: 800.0, viewport_height: 600.0, best_effort: true, states: true, ..CompileOptions::default() },
    )
}

fn top_of(css: &str) -> UiLength {
    compiled(css).tree.nodes.iter().find(|n| n.name.as_deref() == Some("a")).expect("#a").style.inset.top
}

#[test]
fn a_value_calling_anchor_positionings_functions_is_dropped_and_its_fallback_stays() {
    assert_eq!(top_of("#a { position: absolute; top: 10px; top: anchor(bottom) }"), UiLength::Points(10.0));
    assert_eq!(top_of("#a { position: absolute; top: 10px; top: calc(anchor(bottom) + 4px) }"), UiLength::Points(10.0));
    assert_eq!(top_of("#a { position: absolute; top: 10px; top: ANCHOR(--a bottom, 4px) }"), UiLength::Points(10.0));
    // The other values of the same property are kept.
    assert_eq!(top_of("#a { position: absolute; top: 10px; top: calc(20px + 2px) }"), UiLength::Points(22.0));
    let p = compiled("#a { position: absolute; top: anchor(bottom) }");
    assert!(p.warnings.iter().any(|w| w.contains("top: anchor(bottom)")), "{:?}", p.warnings);
}

#[test]
fn supports_answers_no_for_anchor_positioning() {
    for condition in ["(top: anchor(top))", "(width: anchor-size(width))", "(top: calc(anchor(top) + 4px))", "(anchor-name: --a)", "(position-anchor: --a)"] {
        assert!(!supports(condition), "{condition}");
    }
    // A keyword or a string that only names an anchor is no call to it.
    for condition in ["(justify-self: anchor-center)", "(top: calc(10px + 2%))"] {
        assert!(supports(condition), "{condition}");
    }
    for property in ["background-image", "cursor", "content"] {
        assert_eq!(supports(&format!("({property}: url('anchor(1).png'))")), supports(&format!("({property}: url('a.png'))")), "{property}");
    }
    assert_eq!(supports("(font-family: 'anchor(1)')"), supports("(font-family: 'a')"));
    let p = compiled("@supports (top: anchor(top)) { #a { width: 10px } } @supports not (top: anchor(top)) { #a { height: 20px } }");
    let a = p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("a")).expect("#a");
    assert_ne!(a.style.width, UiLength::Points(10.0));
    assert_eq!(a.style.height, UiLength::Points(20.0));
}

/// `CSS.supports(property, value)`: a known property by that name in any case, a custom one as it is, and a value it
/// keeps, which is never a condition, a list of declarations or an `!important`.
#[test]
fn supports_declaration_judges_one_value_of_one_property() {
    for (property, value, kept) in [
        ("top", "anchor(top)", false),
        ("TOP", "Anchor(Top)", false),
        ("TOP", "10PX", true),
        ("top", "  10px  ", true),
        ("display", "grid", true),
        ("display", "blocky", false),
        ("anchor-name", "--a", false),
        (" top", "10px", false),
        ("color", "red) or (display: grid", false),
        ("color", "red; display: none", false),
        ("color", "red !important", false),
        ("color", "rgb(1 2 3))", false),
        ("color", "{red}", false),
        ("--x", "anchor(top)", true),
        ("--x", "{ a: b }", true),
        ("--x", "a; b", false),
        ("--x", "'a; b'", true),
    ] {
        assert_eq!(supports_declaration(property, value), kept, "{property}: {value}");
    }
}
