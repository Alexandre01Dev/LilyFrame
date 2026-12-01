//! The viewport's overscroll-behavior on the y axis (CSS Overscroll Behavior 1 §3): the root element's alone, the body's
//! not propagated; the shorthand's second value, a longhand, var() and the CSS-wide keywords.
use lilyframe_compiler::compiler::{compile, CompileOptions, Overscroll};

fn of(css: &str) -> Overscroll {
    let html = format!("<!DOCTYPE html><html><head><style>{css}</style></head><body><p>text</p></body></html>");
    let page = compile(&html, CompileOptions { best_effort: true, viewport_width: 400.0, viewport_height: 300.0, ..CompileOptions::default() });
    page.viewport.expect("a viewport").overscroll_y
}

#[test]
fn the_roots_y_axis_is_the_viewports() {
    assert_eq!(of(""), Overscroll::Auto);
    assert_eq!(of("html { overscroll-behavior: none }"), Overscroll::None);
    assert_eq!(of("html { overscroll-behavior: auto contain }"), Overscroll::Contain);
    assert_eq!(of("html { overscroll-behavior: contain auto }"), Overscroll::Auto);
    assert_eq!(of("html { overscroll-behavior-y: none }"), Overscroll::None);
    assert_eq!(of("html { overscroll-behavior-block: none }"), Overscroll::None);
    assert_eq!(of("html { overscroll-behavior-x: none }"), Overscroll::Auto);
    assert_eq!(of(":root { --o: none } html { overscroll-behavior-y: var(--o) }"), Overscroll::None);
    // The cascade's order: the last one wins; a CSS-wide keyword is the initial value.
    assert_eq!(of("html { overscroll-behavior: none; overscroll-behavior-y: auto }"), Overscroll::Auto);
    assert_eq!(of("html { overscroll-behavior: none } html { overscroll-behavior: unset }"), Overscroll::Auto);
    // Not the body's, and not inherited by anything.
    assert_eq!(of("body { overscroll-behavior: none }"), Overscroll::Auto);
    assert_eq!(of("p { overscroll-behavior: none }"), Overscroll::Auto);
}

#[test]
fn a_media_query_chooses_it_by_the_windows_width() {
    assert_eq!(of("@media (max-width: 500px) { html { overscroll-behavior: none } }"), Overscroll::None);
    assert_eq!(of("@media (min-width: 500px) { html { overscroll-behavior: none } }"), Overscroll::Auto);
}
