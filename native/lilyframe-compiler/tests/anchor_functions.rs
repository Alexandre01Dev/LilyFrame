//! CSS anchor positioning's functions (`anchor()`, `anchor-size()`) in the insets and sizes: the compiler keeps them as
//! the element's rules (the host resolves them once laid out, RECORD prop ANCHOR) and compiles the function's fallback,
//! else auto. Elsewhere, or malformed, they are values it drops, as a browser drops them: the declaration before one
//! stays. `@supports` and `CSS.supports` answer as they are kept.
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
fn an_anchored_inset_compiles_its_fallback_and_keeps_its_rule() {
    assert_eq!(top_of("#a { position: absolute; top: 10px; top: anchor(bottom) }"), UiLength::Auto);
    assert_eq!(top_of("#a { position: absolute; top: 10px; top: ANCHOR(--a bottom, 4px) }"), UiLength::Points(4.0));
    // Malformed, or where no layout reads an anchor: dropped, the declaration before stays.
    assert_eq!(top_of("#a { position: absolute; top: 10px; top: anchor(left) }"), UiLength::Points(10.0));
    assert_eq!(top_of("#a { position: absolute; top: 10px; top: calc(anchor(bottom) * 2) }"), UiLength::Points(10.0));
    assert_eq!(top_of("#a { position: absolute; top: 10px; top: calc(20px + 2px) }"), UiLength::Points(22.0));
    let p = compiled("#a { position: absolute; anchor-name: --x; position-anchor: --b; top: calc(anchor(bottom) + 4px); width: anchor-size(width); position-try-fallbacks: flip-block }");
    let a = p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("a")).expect("#a");
    let spec = a.anchor.as_deref().expect("its anchor positioning");
    assert_eq!((spec.names.as_slice(), spec.target.as_deref(), spec.rules.len(), spec.fallbacks.as_slice()), (&["--x".to_string()][..], Some("--b"), 2, &[1u8][..]));
    assert_eq!((spec.rules[0].property, spec.rules[0].along, spec.rules[0].offset), (1, 1.0, 4.0));
    // A later value of the property takes its rule away.
    let p = compiled("#a { position: absolute; top: anchor(--b bottom); top: 5px }");
    assert!(p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("a")).unwrap().anchor.is_none());
}

#[test]
fn supports_answers_as_anchor_positioning_is_kept() {
    for condition in ["(top: anchor(top))", "(width: anchor-size(width))", "(top: calc(anchor(top) + 4px))", "(anchor-name: --a)", "(position-anchor: --a)", "(position-try-fallbacks: flip-block)"] {
        assert!(supports(condition), "{condition}");
    }
    for condition in ["(margin-top: anchor(top))", "(top: anchor(left))", "(anchor-name: a)"] {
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
    assert_eq!(a.style.width, UiLength::Points(10.0));
    assert_ne!(a.style.height, UiLength::Points(20.0));
}

/// `CSS.supports(property, value)`: a known property by that name in any case, a custom one as it is, and a value it
/// keeps, which is never a condition, a list of declarations or an `!important`.
#[test]
fn supports_declaration_judges_one_value_of_one_property() {
    for (property, value, kept) in [
        ("top", "anchor(top)", true),
        ("TOP", "Anchor(Top)", true),
        ("TOP", "10PX", true),
        ("top", "  10px  ", true),
        ("display", "grid", true),
        ("display", "blocky", false),
        ("anchor-name", "--a", true),
        ("margin-top", "anchor(top)", false),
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
