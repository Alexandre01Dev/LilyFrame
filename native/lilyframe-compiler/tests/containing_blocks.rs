use lilyframe_compiler::compiler::{compile, CompileOptions};
use lilyframe_compiler::ui::*;

const ABSOLUTES: u32 = 4;
const BOTH: u32 = 4 | 8;
const NO_BASELINE: u32 = 16;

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
    (node.style.contain.0 & !3, node.style.display)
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
