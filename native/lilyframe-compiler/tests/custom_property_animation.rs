//! Custom properties in keyframes: an unregistered one does not interpolate (CSS Properties and Values API 1 §2.3), so
//! that its keys are recorded for the host to switch (ANIMATION_CUSTOM), where a rule, a keyframe or an attribute under
//! the element reads it.
use lilyframe_compiler::compiler::{compile, CompileOptions};

/// The custom properties the animations of `#t` record, with each key's offset and value.
fn recorded(css: &str, body: &str) -> Vec<(String, Vec<(f64, Option<String>)>)> {
    let html = format!("<!doctype html><html><head><style>#t {{ animation: a 1s }} {css}</style></head><body>{body}</body></html>");
    let p = compile(&html, CompileOptions { viewport_width: 800.0, viewport_height: 600.0, states: true, best_effort: true, ..CompileOptions::default() });
    let t = p.tree.descendants_and_self(p.root.unwrap()).into_iter().find(|&n| p.tree[n].name.as_deref() == Some("t")).expect("#t");
    let animations = p.tree[t].motion.as_ref().and_then(|m| m.animations.clone()).unwrap_or_default();
    let keys = |d: lilyframe_compiler::motion::Discrete| (d.property, d.keys.into_iter().map(|(at, _, value)| (at, value)).collect());
    animations.into_iter().flat_map(|a| a.discrete).map(keys).collect()
}

#[test]
fn a_custom_property_that_is_read_is_recorded_with_its_keys() {
    let frames = "@keyframes a { from { --x: 1px } to { --x: 2px } }";
    let whole = vec![("--x".to_string(), vec![(0.0, Some("1px".to_string())), (1.0, Some("2px".to_string()))])];
    // Read by a rule for something under it, by a style attribute under it, by another variable, by a keyframe.
    assert_eq!(recorded(&format!("{frames} p {{ width: var( --x , 3px) }}"), "<div id=t><p></p></div>"), whole);
    assert_eq!(recorded(frames, "<div id=t><p style='width: calc(2 * VAR(--x))'></p></div>"), whole);
    assert_eq!(recorded(&format!("{frames} p {{ --y: var(--z, var(--x)) }}"), "<div id=t></div>"), whole);
    assert_eq!(recorded(&format!("{frames} @keyframes b {{ to {{ width: var(--x) }} }}"), "<div id=t></div>"), whole);
    // The element's own value where no keyframe gives one.
    let half = "@keyframes a { 50% { --x: 1px } } p { width: var(--x) }";
    assert_eq!(recorded(half, "<div id=t></div>"), [("--x".to_string(), vec![(0.0, None), (0.5, Some("1px".to_string())), (1.0, None)])]);
}

#[test]
fn a_custom_property_that_nothing_reads_is_told_to_scripts_and_a_registered_one_moves_from_one_to_the_other() {
    let frames = "@keyframes a { from { --x: 1px } to { --x: 2px } }";
    assert_eq!(recorded(&format!("{frames} p {{ width: var(--xy); --x: 4px }}"), "<div id=t><p style='--x: 5px'></p></div>"), [("\u{2}--x".to_string(), vec![(0.0, Some("1px".to_string())), (1.0, Some("2px".to_string()))])]);
    let registered = "@property --x { syntax: '<length>'; inherits: true; initial-value: 0px }";
    // (Read under the element: Edge 159 moves it there too. Its keys are marked as those of a type, and computed.)
    let typed = |v: &str| Some(format!("\u{1}{v}"));
    assert_eq!(recorded(&format!("{registered} {frames} p {{ width: var(--x) }}"), "<div id=t><p></p></div>"), [("--x".to_string(), vec![(0.0, typed("1px")), (1.0, typed("2px"))])]);
    // By the element alone, for what its host moves by itself: sampled there, nothing is given at each frame but to scripts.
    assert_eq!(recorded(&format!("{registered} {frames} #t {{ width: var(--x) }}"), "<div id=t></div>"), [("\u{2}--x".to_string(), vec![(0.0, typed("1px")), (1.0, typed("2px"))])]);
}
