//! `z-index` written with a math function, as Blink reads it (longhands_custom.cc's ZIndex::ParseSingleValue takes
//! css_parsing_utils::ConsumeInteger, a math function of the number type included; CSSMathFunctionValue::ComputeInteger
//! rounds it): Tailwind's `-z-[1]` is `z-index: calc(1 * -1)`, the layer a button's fill is put in under its label
//! (claude.ai's cookie banner). Read as auto before, that fill was painted over the label.
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::NodeId;

fn page(css: &str, body: &str) -> CompiledPage {
    let html = format!("<!doctype html><html><head><style>body {{ margin: 0; font: 16px Arial }} {css}</style></head><body>{body}</body></html>");
    compile(&html, CompileOptions { viewport_width: 800.0, viewport_height: 600.0, states: true, best_effort: true, ..CompileOptions::default() })
}

fn named(p: &CompiledPage, name: &str) -> NodeId {
    p.tree.descendants_and_self(p.root.unwrap()).into_iter().find(|&n| p.tree[n].name.as_deref() == Some(name)).unwrap_or_else(|| panic!("no {name}"))
}

/// The z-index the compiler gives `#name` (what the bundle's record carries, prop::Z_INDEX): None for auto.
fn z(p: &CompiledPage, name: &str) -> Option<i32> {
    p.tree[named(p, name)].z_index
}

#[test]
fn a_z_index_written_with_a_math_function_is_its_integer() {
    let cases: &[(&str, Option<i32>)] = &[
        // Tailwind's negative arbitrary value, and other numbers a math function gives.
        ("calc(1 * -1)", Some(-1)),
        ("calc(-1)", Some(-1)),
        ("calc(2 - 3)", Some(-1)),
        ("calc(10 / 2)", Some(5)),
        ("max(1, 3)", Some(3)),
        ("min(4, calc(2 * 3))", Some(4)),
        ("clamp(0, 50, 9)", Some(9)),
        // Rounded to the nearest integer.
        ("calc(1.4)", Some(1)),
        ("calc(-1.6)", Some(-2)),
        // The literal, as before.
        ("-1", Some(-1)),
        ("+7", Some(7)),
        // Past an int's range: clamped to it.
        ("99999999999", Some(i32::MAX)),
        ("-99999999999", Some(i32::MIN)),
        ("auto", None),
        // A length or a percentage is no integer: the declaration is not z-index's, which stays auto.
        ("calc(1px)", None),
        ("calc(10%)", None),
    ];
    for &(value, expected) in cases {
        let p = page(&format!("#b {{ position: absolute; z-index: {value} }}"), "<div id=b></div>");
        assert_eq!(z(&p, "b"), expected, "z-index: {value}");
    }
}

/// The page's own shape: a button that is a stacking context (relative, isolate) with its fill in a layer of
/// `calc(1 * -1)` and its label in flow. The layer's z-index is -1, so the core paints it under the label.
#[test]
fn a_buttons_fill_layer_of_calc_minus_one_is_under_its_label() {
    let css = ".relative { position: relative } .isolate { isolation: isolate } .absolute { position: absolute } \
               .-z-\\[1\\] { z-index: calc(1 * -1) } .inset-0 { inset: 0 } .fill { background: #efefef }";
    let p = page(css, "<button id=b class='relative isolate'><span id=layer class='absolute -z-[1] inset-0'><span class='absolute inset-0 fill'></span></span><span id=label>Accept</span></button>");
    assert_eq!(z(&p, "layer"), Some(-1));
    assert_eq!(z(&p, "label"), None);
}
