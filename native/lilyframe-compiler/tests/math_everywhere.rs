//! A value written with a math function is the one it comes to, whatever property reads it (Edge 159's, by
//! getComputedStyle).

use lilyframe_compiler::compiler::{CompileOptions, compile};
use lilyframe_compiler::html::DOCUMENT;

fn computed(property: &str, value: &str) -> String {
    computed_of(property, property, value)
}

/// `name` as computed when `property` is `value`.
fn computed_of(name: &str, property: &str, value: &str) -> String {
    let page = format!("<!DOCTYPE html><style>#a {{ --none: 0; --half: .5; font-size: 20px; border: 1px solid; {property}: {value} }}</style><div id=a>x</div>");
    let options = CompileOptions { best_effort: true, states: true, keep_compilation: true, viewport_width: 400.0, viewport_height: 300.0, ..CompileOptions::default() };
    let mut page = compile(&page, options);
    let node = page.dom.find_by_id(DOCUMENT, "a").unwrap();
    let told = page.resolved_style(node, None, None, None).unwrap();
    told.into_iter().find(|(n, _)| *n == name).unwrap_or_else(|| panic!("no {name}")).1
}

/// animejs.com's black veil over its page, `opacity: calc(var(--overlay-opacity) * .4)`: the declaration was dropped, and the
/// veil drawn whole.
#[test]
fn an_opacity_is_calculated() {
    for (value, is) in [("calc(var(--none) * .4)", "0"), ("calc(var(--half) * .4)", "0.2"), ("calc(50% * .5)", "0.25"), ("min(.5, 1)", "0.5"), ("calc(3 * 1)", "1"), ("calc(-1 * 1)", "0")] {
        assert_eq!(computed("opacity", value), is, "{value}");
    }
}

#[test]
fn a_value_read_whole_is_calculated_first() {
    for (property, value, is) in [
        // (The slash is the calculation's, not the one before the vertical radii.)
        ("border-top-left-radius", "calc(24px / 2)", "12px"),
        ("border-top-left-radius", "calc(1em / 2)", "10px"),
        ("transition-duration", "calc(.6s * 2)", "1.2s"),
        ("transition-delay", "calc(var(--half) * 100ms)", "0.05s"),
        ("orphans", "calc(2 * 3)", "6"),
        ("column-count", "calc(1 + 2)", "3"),
        ("column-count", "calc(5 / 2)", "3"),
        ("z-index", "round(3.2, 1)", "3"),
        ("zoom", "calc(3 / 2)", "1.5"),
        ("color", "rgb(10 20 30 / abs(-.5))", "rgba(10, 20, 30, 0.5)"),
        ("color", "rgb(round(9.7, 1) 20 30)", "rgb(10, 20, 30)"),
        ("background-image", "linear-gradient(calc(24deg * 2), rgb(255, 0, 0), rgb(0, 0, 255) calc(12% * 2))", "linear-gradient(48deg, rgb(255, 0, 0), rgb(0, 0, 255) 24%)"),
    ] {
        assert_eq!(computed(property, value), is, "{property}: {value}");
    }
    let of = |corner: &str| computed_of(corner, "border-radius", "calc(24px / 2) 5px / calc(1em / 2)");
    assert_eq!((of("border-top-left-radius"), of("border-top-right-radius")), ("12px 10px".into(), "5px 10px".into()));
}

/// Tailwind 4 writes a colour's transparency so.
#[test]
fn a_colour_is_mixed_by_a_calculated_share() {
    assert_eq!(computed("background-color", "color-mix(in srgb, red calc(var(--half) * 50%), blue)"), computed("background-color", "color-mix(in srgb, red 25%, blue)"));
}
