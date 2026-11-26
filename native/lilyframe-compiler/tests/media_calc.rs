//! Math in a media query's lengths (`calc()`, `min()`, `max()`, `clamp()`), as Edge 158 reads them (probed with
//! matchMedia at 1119 and 1120 px): Wikipedia's Vector 2022 skin has `@media screen and (max-width:calc(1120px - 1px))`,
//! which never matched before (big-wikipedia-ar-earth's table of contents 960.7 px tall instead of 200). Its lengths are
//! in pixels as a query has them (em and rem the initial 16 px), a percentage or a number is none, and the math is no
//! deeper than MAX_MATH_DEPTH. The C# host's MediaCalcTests.
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::ui::UiLength;

fn compiled(css: &str, width: f64) -> CompiledPage {
    compile(
        &format!(r#"<!DOCTYPE html><style>{css}</style><body><div id="a">x</div>"#),
        CompileOptions { viewport_width: width, viewport_height: 600.0, best_effort: true, states: true, ..CompileOptions::default() },
    )
}

/// Whether `query` matches at `width`: #a is then 10 px wide.
fn matches(query: &str, width: f64) -> bool {
    let p = compiled(&format!("@media {query} {{ #a {{ width: 10px }} }}"), width);
    p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("a")).expect("#a").style.width == UiLength::Points(10.0)
}

#[test]
fn math_in_a_media_querys_lengths_matches_as_edge() {
    // (query, at 1119 px, at 1120 px), as Edge 158's matchMedia answered.
    for (query, narrow, wide) in [
        ("(max-width: calc(1120px - 1px))", true, false),
        ("(min-width: calc(70em - 1px))", true, true),
        ("(max-width: min(1119px, 2000px))", true, false),
        ("(width < calc(1120px))", true, false),
        ("(max-width: calc((1120px - 1px)))", true, false),
        ("(max-width: calc(1119px + 0%))", false, false),
        ("(max-width: calc(1119))", false, false),
    ] {
        assert_eq!(matches(query, 1119.0), narrow, "{query} at 1119");
        assert_eq!(matches(query, 1120.0), wide, "{query} at 1120");
    }
    // Wikipedia's rule, at 1000 px.
    let p = compiled("@media screen and (max-width:calc(1120px - 1px)){ #a { max-height: 200px } }", 1000.0);
    let a = p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("a")).expect("#a");
    assert_eq!(a.style.max_height, UiLength::Points(200.0));
}

#[test]
fn a_calc_breakpoint_is_found_where_edge_has_it() {
    let mut p = compiled("@media screen and (max-width:calc(1120px - 1px)){ #a { width: 10px } }", 1000.0);
    assert!(p.media_breaks(600.0, 300.0, 2000.0).contains(&1120.0), "{:?}", p.media_breaks(600.0, 300.0, 2000.0));
}

#[test]
fn math_in_a_media_query_is_no_deeper_than_math_elsewhere() {
    // As deep as MAX_MATH_DEPTH: read; deeper: no length, the query false; a million deep, on a thread of 1 MiB.
    let max = lilyframe_compiler::values::MAX_MATH_DEPTH;
    std::thread::Builder::new()
        .stack_size(1 << 20)
        .spawn(move || {
            let nested = |n: usize| format!("(max-width: calc({}2000px{}))", "(".repeat(n), ")".repeat(n));
            assert!(matches(&nested(max - 1), 1000.0));
            assert!(!matches(&nested(max), 1000.0));
            assert!(!matches(&nested(1_000_000), 1000.0));
        })
        .unwrap()
        .join()
        .unwrap();
}
