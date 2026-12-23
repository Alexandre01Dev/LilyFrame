//! `text-box-trim`, `text-box-edge` and `text-box` (CSS Inline 3 §5) as the core is told them: `LF_UI_TEXT_BOX_*` in the
//! style's `margin_trim`, and what Chromium 152 takes of them.
use lilyframe_compiler::compiler::{compile, CompileOptions};

const START: u32 = 1 << 8;
const END: u32 = 1 << 9;
const CAP: u32 = 1 << 10;
const EX: u32 = 1 << 11;
const ALPHABETIC: u32 = 1 << 12;

/// The bits of `#b` in `#a`, their styles these.
fn bits(outer: &str, inner: &str) -> [u32; 2] {
    let page = compile(
        &format!("<!DOCTYPE html><html><body><div id=\"a\" style=\"{outer}\"><div id=\"b\" style=\"{inner}\">x</div></div></body></html>"),
        CompileOptions { viewport_width: 1000.0, viewport_height: 800.0, best_effort: true, ..CompileOptions::default() },
    );
    ["a", "b"].map(|id| page.tree.nodes.iter().find(|n| n.name.as_deref() == Some(id)).expect(id).style.margin_trim.0)
}

#[test]
fn a_block_says_what_it_trims_and_its_lines_edges() {
    for (style, expected) in [
        ("text-box-trim: trim-start", START),
        ("text-box-trim: trim-both; text-box-edge: cap alphabetic", START | END | CAP | ALPHABETIC),
        ("text-box: trim-end ex text", END | EX),
        ("text-box: ex text trim-end", END | EX),
        // Edges alone trim both, `auto` ones none.
        ("text-box: cap alphabetic", START | END | CAP | ALPHABETIC),
        ("text-box: text", START | END),
        ("text-box: trim-start", START),
        ("text-box: none ex alphabetic", EX | ALPHABETIC),
        ("text-box: cap text; text-box: normal", 0),
        ("margin-trim: block; text-box: trim-start", 5 | START),
        ("text-box: trim-start; margin-trim: block", 5 | START),
    ] {
        assert_eq!(bits(style, "")[0], expected, "{style}");
    }
}

/// The edges are inherited, the trim is not.
#[test]
fn the_edges_are_inherited() {
    assert_eq!(bits("text-box: cap alphabetic", ""), [START | END | CAP | ALPHABETIC, CAP | ALPHABETIC]);
    assert_eq!(bits("text-box: cap alphabetic", "text-box-edge: auto")[1], 0);
    assert_eq!(bits("text-box: trim-end ex text", "text-box-trim: inherit")[1], END | EX);
    assert_eq!(bits("text-box: trim-end ex text", "text-box: unset")[1], EX);
}

#[test]
fn an_invalid_value_is_dropped() {
    for value in ["cap", "ex", "alphabetic", "trim-both cap", "text ideographic", "ideographic", "alphabetic text", "start", "trim-start trim-end", "normal text"] {
        assert_eq!(bits(&format!("text-box: ex text; text-box: {value}"), "")[0], START | END | EX, "{value}");
    }
    assert_eq!(bits("text-box-trim: trim-end; text-box-trim: cap text", "")[0], END);
    assert_eq!(bits("text-box-edge: ex text; text-box-edge: trim-both", "")[0], EX);
}
