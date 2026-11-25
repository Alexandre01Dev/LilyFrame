//! Three causes of VsCompiled's wrong edges in FrogLight that were in the compilers (the audit's diagnosis of
//! 2026-11-25, diag-bords-vscompiled): an outline invalid after var() drawn, a pseudo-element's clip-path dropped, and
//! :has() not evaluated. The C# host's VsCompiledBordersTests, case for case.
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use std::time::{Duration, Instant};

fn compiled(html: &str) -> CompiledPage {
    compile(html, CompileOptions { viewport_width: 800.0, viewport_height: 600.0, best_effort: true, states: true, ..CompileOptions::default() })
}

fn named<'a>(p: &'a CompiledPage, name: &str) -> &'a lilyframe_compiler::node::Node {
    p.tree.nodes.iter().find(|n| n.name.as_deref() == Some(name)).unwrap_or_else(|| panic!("no {name}"))
}

#[test]
fn a_css_wide_keyword_among_other_tokens_after_var_leaves_the_property_unset() {
    // VS Code's panel tabs: outline: var(--vscode-contrastActiveBorder, unset) solid 1px !important, the variable set only
    // in high contrast. Substituted, `unset solid 1px` is invalid at computed-value time: Edge draws no outline, FrogLight
    // drew 1 px in currentColor. A paint property, then any other, as a lone keyword or a defined variable before.
    let outline = |css: &str| {
        let p = compiled(&format!("<!DOCTYPE html><style>#t {{ {css} }}</style><body><span id=t>Terminal</span>"));
        named(&p, "t").outline.as_ref().map(|o| (o.width, o.rgba))
    };
    assert_eq!(outline("outline: var(--vscode-contrastActiveBorder, unset) solid 1px !important"), None);
    assert_eq!(outline("outline: var(--absent, initial) solid 2px"), None);
    let set = outline("--vscode-contrastActiveBorder: #f38518; outline: var(--vscode-contrastActiveBorder, unset) solid 1px");
    assert!(set.is_some_and(|(w, rgba)| w == 1.0 && rgba == 0xf38518ff), "{set:?}");
    let width = |css: &str| {
        let p = compiled(&format!("<!DOCTYPE html><style>#t {{ display: block; width: 50px; {css} }}</style><body><div id=t>x</div>"));
        named(&p, "t").style.width
    };
    // Unset: width's initial value, auto, where the declaration before it was 50px.
    assert_ne!(width("width: var(--absent, unset) 10px"), lilyframe_compiler::ui::UiLength::Points(50.0));
    assert_eq!(width("width: var(--absent, 20px)"), lilyframe_compiler::ui::UiLength::Points(20.0));
}

#[test]
fn a_pseudo_elements_clip_path_is_its_own() {
    // The active tab's shoulder: an ::after whose shadow clip-path: inset(0) cuts; it spread square past the box.
    let p = compiled(
        "<!DOCTYPE html><style>#a { position: relative; width: 40px; height: 40px } #a::after { content: ''; position: absolute; inset: 0; box-shadow: 20px 20px 0 10px #f00; clip-path: inset(0) } #b::before { content: 'x' }</style><body><div id=a></div><div id=b></div>",
    );
    let after = p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("::after")).expect("::after");
    assert!(after.clip_path.is_some());
    let before = p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("::before")).expect("::before");
    assert!(before.clip_path.is_none());
}

#[test]
fn has_matches_what_its_relative_selectors_reach() {
    // The title bar's search: .command-center-center:has(.compact-mode) > .monaco-toolbar { flex: 1 }, not applied while
    // :has() was not evaluated (the text centred, the toolbar 43 px instead of 486).
    let grow = |css: &str, body: &str| {
        let p = compiled(&format!("<!DOCTYPE html><style>.c {{ display: flex; width: 486px }} {css}</style><body>{body}"));
        named(&p, "t").style.grow
    };
    let vs = r#"<div class=c><div class=toolbar id=t><span class=compact-mode>Search</span></div></div>"#;
    assert_eq!(grow(".c:has(.compact-mode) > .toolbar { flex: 1 }", vs), 1.0);
    assert_eq!(grow(".c:has(.absent) > .toolbar { flex: 1 }", vs), 0.0);
    // A child, the next sibling, a later one; :not(:has()); a list.
    assert_eq!(grow(".c:has(> .toolbar) > .toolbar { flex: 1 }", vs), 1.0);
    assert_eq!(grow(".c:has(> .compact-mode) > .toolbar { flex: 1 }", vs), 0.0);
    let siblings = r#"<div class=c><i id=t></i><b></b><u></u></div>"#;
    assert_eq!(grow("i:has(+ b) { flex: 1 }", siblings), 1.0);
    assert_eq!(grow("i:has(+ u) { flex: 1 }", siblings), 0.0);
    assert_eq!(grow("i:has(~ u) { flex: 1 }", siblings), 1.0);
    assert_eq!(grow("i:not(:has(*)) { flex: 1 }", siblings), 1.0);
    assert_eq!(grow("i:has(a, ~ b u, + b) { flex: 1 }", siblings), 1.0);
    // Its specificity is its argument's: .c:has(#x) beats two classes.
    let both = r#"<div class=c><div class="toolbar x" id=t><span id=x></span></div></div>"#;
    assert_eq!(grow(".c > .toolbar.x { flex: 2 } :has(#x) > .toolbar { flex: 1 }", both), 1.0);
    // Invalid: a :has() in another, a pseudo-element in it, an empty one.
    assert_eq!(grow(".c:has(:has(span)) > .toolbar { flex: 1 }", vs), 0.0);
    assert_eq!(grow(".c:has(span::before) > .toolbar { flex: 1 }", vs), 0.0);
    assert_eq!(grow(".c:has() > .toolbar { flex: 1 }", vs), 0.0);
}

#[test]
fn has_on_a_large_document_stops_at_its_budget() {
    // Each :has() looks under its element: 20,000 elements nested 500 deep, each asking :has(.x) of what is under it,
    // is quadratic. MAX_HAS_CANDIDATES per compilation: past it :has() is unknown, in bounded time.
    use lilyframe_compiler::selector::MAX_HAS_CANDIDATES;
    assert_eq!(MAX_HAS_CANDIDATES, 1_000_000);
    let mut html = String::from("<!DOCTYPE html><style>div:has(.x) { color: red }</style><body>");
    html.push_str(&"<div>".repeat(500));
    html.push_str(&"<div><span></span></div>".repeat(20_000));
    let t = Instant::now();
    let p = std::thread::Builder::new().stack_size(64 << 20).spawn(move || compiled(&html).tree.nodes.len()).unwrap().join().unwrap();
    assert!(p > 20_000);
    assert!(t.elapsed() < Duration::from_secs(30), "{:?}", t.elapsed());
}

#[test]
fn a_pseudo_elements_opacity_and_filter_are_its_own() {
    // As an element's: its opacity (and a filter's opacity()) one picture faded on its node, its colours unfaded (each
    // of them was faded apart, its text over its background showing through); its filter on its node.
    let p = compiled(
        "<!DOCTYPE html><style>#a::after { content: 'x'; opacity: 0.5; background: rgb(255, 0, 0) } #b::before { content: 'y'; filter: grayscale(1) } #c::before { content: 'z' }</style><body><div id=a></div><div id=b></div><div id=c></div>",
    );
    let pseudo = |owner: &str, which: &str| {
        let owner = p.tree.nodes.iter().position(|n| n.name.as_deref() == Some(owner)).unwrap();
        p.tree.descendants_and_self(owner).into_iter().find(|&n| p.tree[n].name.as_deref() == Some(which)).map(|n| &p.tree[n]).unwrap()
    };
    let after = pseudo("a", "::after");
    assert_eq!(after.group_opacity, Some(0.5));
    assert_eq!(after.style.rgba, 0xFF0000FF, "its background faded apart");
    assert!(pseudo("b", "::before").filter.is_some());
    let plain = pseudo("c", "::before");
    assert!(plain.group_opacity.is_none() && plain.filter.is_none());
}
