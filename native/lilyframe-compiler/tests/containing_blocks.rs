use lilyframe_compiler::compiler::{compile, CompileOptions};
use lilyframe_compiler::ui::*;

const ABSOLUTES: u32 = 4;
const BOTH: u32 = 4 | 8;
const NO_BASELINE: u32 = 16;
const SETTLES: u32 = 1024;

/// What `#a`, its style this, says it holds, and its display.
fn held(tag: &str, style: &str) -> (u32, UiDisplay) {
    of(&format!("<p>x<{tag} id=\"a\" style=\"{style}\">x</{tag}>"))
}

fn of(body: &str) -> (u32, UiDisplay) {
    let page = compile(
        &format!("<!DOCTYPE html><html><body>{body}</body></html>"),
        CompileOptions { viewport_width: 1000.0, viewport_height: 800.0, best_effort: true, ..CompileOptions::default() },
    );
    let node = page.tree.nodes.iter().find(|n| n.name.as_deref() == Some("a")).expect(body);
    (node.style.contain.0 & !(3 | SETTLES), node.style.display)
}

/// The boxes painted from a whole device pixel, with what is in them, as Edge 159 paints them (measured in its captures:
/// lilyframe-ui's paint/tests/settled.rs): not an inline box, nor a table's row where containment does not apply.
#[test]
fn paint_containment_and_transformations_to_come_settle_a_box() {
    let settles = |tag: &str, style: &str| {
        let page = compile(
            &format!("<!DOCTYPE html><html><body><p>x<{tag} id=\"a\" style=\"{style}\">x</{tag}></body></html>"),
            CompileOptions { viewport_width: 1000.0, viewport_height: 800.0, best_effort: true, ..CompileOptions::default() },
        );
        page.tree.nodes.iter().find(|n| n.name.as_deref() == Some("a")).expect(style).style.contain.0 & SETTLES != 0
    };
    for (style, block) in [
        ("contain: paint", true),
        ("contain: content", true),
        ("contain: strict", true),
        ("content-visibility: auto", true),
        ("display: inline-block; contain: paint", true),
        ("will-change: transform", true),
        ("will-change: opacity, rotate", true),
        ("will-change: scale", true),
        ("will-change: perspective", true),
        ("will-change: transform-style", true),
        ("", false),
        ("contain: layout", false),
        ("contain: size", false),
        ("container-type: size", false),
        ("will-change: translate", false),
        ("will-change: offset-path", false),
        ("will-change: opacity", false),
        ("will-change: filter", false),
        ("will-change: contain", false),
        ("will-change: position", false),
        ("will-change: scroll-position", false),
        ("transform: translateZ(0)", false),
        ("position: fixed", false),
        ("position: sticky; top: 0", false),
        ("overflow: auto", false),
        ("opacity: .9; filter: blur(1px); isolation: isolate", false),
        ("display: table-row; contain: paint", false),
    ] {
        assert_eq!(settles("div", style), block, "{style}");
        if !style.starts_with("display") && !style.starts_with("position") {
            assert!(!settles("span", style), "inline: {style}");
        }
    }
}

/// The boxes that are the containing block of their absolute and fixed descendants, as Chromium 152 has them (probed
/// with an `inset: 0` descendant of each).
#[test]
fn filters_transformations_and_containment_hold_absolute_and_fixed_boxes() {
    for (style, block, inline) in [
        ("", 0, 0),
        ("filter: blur(1px)", BOTH, BOTH),
        ("filter: none", 0, 0),
        ("backdrop-filter: blur(1px)", BOTH, BOTH),
        ("will-change: filter", BOTH, BOTH),
        ("will-change: opacity, backdrop-filter", BOTH, BOTH),
        ("perspective: 100px", BOTH, 0),
        ("transform-style: preserve-3d", BOTH, 0),
        ("will-change: transform", BOTH, 0),
        ("will-change: rotate", BOTH, 0),
        ("will-change: contain", BOTH, 0),
        ("will-change: position", ABSOLUTES, ABSOLUTES),
        ("will-change: opacity", 0, 0),
        ("will-change: auto", 0, 0),
        ("contain: layout", BOTH | NO_BASELINE, 0),
        ("contain: paint", BOTH, 0),
        ("contain: content", BOTH | NO_BASELINE, 0),
        ("contain: strict", BOTH | NO_BASELINE, 0),
        ("contain: style", 0, 0),
        ("contain: size", 0, 0),
        ("content-visibility: auto", BOTH | NO_BASELINE, 0),
        ("container-type: inline-size", 0, 0),
    ] {
        assert_eq!((held("div", style).0, held("span", style).0), (block, inline), "{style}");
    }
    // Not inherited; a table's row is no box containment applies to, a cell is one.
    assert_eq!(of("<div style='filter: blur(1px); contain: strict'><div id=a>x</div></div>").0, 0);
    assert_eq!(held("div", "display: table-row; contain: layout").0, 0);
    assert_eq!(held("div", "display: table-row; will-change: transform").0, BOTH);
    assert_eq!(held("div", "display: table-cell; contain: paint").0, BOTH);
    assert_eq!(held("div", "display: contents; filter: blur(1px)").0, 0);
}

/// Size containment is not a table's nor its parts', but a caption's (CSS Contain 2 §3.1); paint containment clips a cell and
/// not a row; the sizes a contained box has instead may be written along its lines.
#[test]
fn containment_leaves_tables_their_sizes() {
    let style = |css: &str| {
        let p = compile(
            &format!("<!DOCTYPE html><html><body><p>x<div id=a style='{css}'>x</div></body></html>"),
            CompileOptions { viewport_width: 1000.0, viewport_height: 800.0, best_effort: true, ..CompileOptions::default() },
        );
        *p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("a")).expect(css).style
    };
    for contain in ["contain: size", "container-type: size"] {
        for (display, sized) in [
            ("block", 3),
            ("inline-block", 3),
            ("grid", 3),
            ("table-caption", 3),
            ("table", 0),
            ("inline-table", 0),
            ("table-cell", 0),
            ("table-row", 0),
            ("table-row-group", 0),
            ("inline", 0),
        ] {
            assert_eq!(style(&format!("display: {display}; {contain}")).contain.0 & 3, sized, "{display} {contain}");
        }
    }
    let clips = |display: &str| style(&format!("display: {display}; contain: paint")).overflow != UiOverflow::Visible;
    assert_eq!(["block", "table-cell", "table-row", "table-row-group"].map(clips), [true, true, false, false]);
    let sizes = |css: &str| {
        let s = style(&format!("contain: size; contain-intrinsic-inline-size: 10px; contain-intrinsic-block-size: auto 20px; {css}"));
        (s.contain_intrinsic_width.value, s.contain_intrinsic_height.value)
    };
    assert_eq!((sizes(""), sizes("writing-mode: vertical-rl")), ((10.0, 20.0), (20.0, 10.0)));
    let sizes = |value: &str| {
        let s = style(&format!("contain: size; contain-intrinsic-size: 1px 2px; contain-intrinsic-size: {value}"));
        (s.contain_intrinsic_width, s.contain_intrinsic_height)
    };
    let points = UiLength::Points;
    for (value, expected) in [
        ("none", (UiLength::Auto, UiLength::Auto)),
        ("none 5px", (UiLength::Auto, points(5.0))),
        ("5px none", (points(5.0), UiLength::Auto)),
        ("auto none auto 5px", (UiLength::Auto, points(5.0))),
        ("auto 5px", (points(5.0), points(5.0))),
        // Refused.
        ("auto", (points(1.0), points(2.0))),
        ("5px auto", (points(1.0), points(2.0))),
        ("-5px", (points(1.0), points(2.0))),
        ("5%", (points(1.0), points(2.0))),
    ] {
        assert_eq!(sizes(value), expected, "{value}");
    }
}

/// Containment and a size query's container make a block a formatting context of its own.
#[test]
fn contained_blocks_are_formatting_contexts() {
    for (style, display) in [
        ("", UiDisplay::Block),
        ("contain: layout", UiDisplay::FlowRoot),
        ("contain: paint", UiDisplay::FlowRoot),
        ("content-visibility: auto", UiDisplay::FlowRoot),
        ("container-type: inline-size", UiDisplay::FlowRoot),
        ("container-type: size", UiDisplay::FlowRoot),
        ("container-type: normal", UiDisplay::Block),
        ("contain: style", UiDisplay::Block),
        ("filter: blur(1px)", UiDisplay::Block),
        ("will-change: contain", UiDisplay::Block),
    ] {
        assert_eq!(held("div", style).1, display, "{style}");
    }
}
