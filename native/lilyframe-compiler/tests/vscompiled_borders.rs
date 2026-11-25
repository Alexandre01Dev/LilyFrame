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
    // is quadratic. MAX_HAS_STEPS per compilation, MAX_HAS_STEPS_PER_SECOND for a page's passes: past them :has() is
    // unknown, in bounded time.
    use lilyframe_compiler::selector::{MAX_HAS_STEPS, MAX_HAS_STEPS_PER_SECOND};
    assert_eq!((MAX_HAS_STEPS, MAX_HAS_STEPS_PER_SECOND), (100_000, 500_000));
    let mut html = String::from("<!DOCTYPE html><style>div:has(.x) { color: red }</style><body>");
    html.push_str(&"<div>".repeat(500));
    html.push_str(&"<div><span></span></div>".repeat(20_000));
    let t = Instant::now();
    let p = std::thread::Builder::new().stack_size(64 << 20).spawn(move || compiled(&html).tree.nodes.len()).unwrap().join().unwrap();
    assert!(p > 20_000);
    assert!(t.elapsed() < Duration::from_secs(30), "{:?}", t.elapsed());
}

/// The page compiled on a thread of its own, how long it took, and what `look` reads of it there.
fn timed<T: Send + 'static>(html: String, look: impl FnOnce(&CompiledPage) -> T + Send + 'static) -> (Duration, T) {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || {
            let t = Instant::now();
            let p = compiled(&html);
            (t.elapsed(), look(&p))
        })
        .unwrap()
        .join()
        .unwrap()
}

fn blocks(p: &CompiledPage, name: &str) -> usize {
    p.tree.nodes.iter().filter(|n| n.name.as_deref() == Some(name) && n.style.display == lilyframe_compiler::ui::UiDisplay::Block).count()
}

/// The audit of 2026-11-25, H-1 and H-2: :has() with a sibling combinator listed every sibling after its element and
/// their subtrees before trying the first, quadratic on a long row of siblings (`i:has(+ i)` on 20,000: 30.8 s), and a
/// relative selector that backtracks did so under each candidate (`body:has(span div div div div div)` on 60 nested
/// divs: 19.6 s). Its candidates are walked as they are tried, only as far as the selector reaches, every node walked
/// and every compound matched a step of the budget. The C# test of the same name.
#[test]
fn has_walks_only_what_its_selector_reaches_and_counts_every_step() {
    use lilyframe_compiler::ui::UiDisplay;
    // + reaches one sibling: every i but the last.
    let (time, n) = timed(format!("<!DOCTYPE html><style>i:has(+ i) {{ display: block }}</style><body>{}", "<i></i>".repeat(20_000)), |p| blocks(p, "i"));
    assert_eq!(n, 19_999);
    assert!(time < Duration::from_secs(10), "+: {time:?}");
    // ~ finds the next sibling first.
    let (time, n) = timed(format!("<!DOCTYPE html><style>i:has(~ i) {{ display: block }}</style><body>{}", "<i></i>".repeat(20_000)), |p| blocks(p, "i"));
    assert_eq!(n, 19_999);
    assert!(time < Duration::from_secs(10), "~: {time:?}");
    // ~ on what is not there walks every later sibling: stopped at the budget, said so. + on what is not there tries
    // one sibling each: no budget spent.
    let past = |p: &CompiledPage| p.unsupported.iter().any(|u| u.contains("past its budget"));
    let (time, over) = timed(format!("<!DOCTYPE html><style>i:has(~ .absent) {{ display: block }}</style><body>{}", "<i></i>".repeat(20_000)), past);
    assert!(over);
    assert!(time < Duration::from_secs(10), "~ .absent: {time:?}");
    let (_, over) = timed(format!("<!DOCTYPE html><style>i:has(+ .absent) {{ display: block }}</style><body>{}", "<i></i>".repeat(20_000)), past);
    assert!(!over, "+ walked past the next sibling");
    let (_, over) = timed(format!("<!DOCTYPE html><style>i:has(> .absent) {{ display: block }}</style><body><i>{}</i>", "<b><u></u></b>".repeat(30_000)), past);
    assert!(!over, "> walked past the children");
    // A relative selector that backtracks: Blink's statuses, at once.
    let (time, _) = timed(format!("<!DOCTYPE html><style>body:has(span div div div div div) {{ display: flex }}</style><body>{}", "<div>".repeat(60)), |_| ());
    assert!(time < Duration::from_secs(2), "backtracking: {time:?}");
    // > reaches the children alone: a grandchild is not tried.
    let (_, displays) = timed("<!DOCTYPE html><style>b:has(> i) { display: block }</style><body><b id=t><u><i></i></u></b><b id=k><i></i></b>".into(), |p| {
        (named(p, "t").style.display, named(p, "k").style.display)
    });
    assert_eq!(displays, (UiDisplay::Inline, UiDisplay::Block));
}

/// H-3: each pass has its own budget (a restyle of a page whose compilation took most of it still evaluates :has()), and
/// a page's passes share MAX_HAS_STEPS_PER_SECOND (a pass that comes when the second is spent gets what is left). The C#
/// test of the same name.
#[test]
fn each_pass_has_its_budget_and_a_pages_second_is_shared() {
    use lilyframe_compiler::selector::{end_has_budget, matches, parse, start_has_budget, HasWindow, Match};
    use lilyframe_compiler::ui::UiDisplay;
    // 100 sections of 300 children, each section's :has(i) finding its i last: about 60,000 steps a pass.
    let body = format!("<div class=s>{}<i></i></div>", "<b></b>".repeat(299)).repeat(100);
    let html = format!("<!DOCTYPE html><style>div:has(i) {{ display: flex }} @media (max-width: 600px) {{ .s {{ color: red }} }}</style><body>{body}");
    let mut p = compiled(&html);
    let flex = |p: &CompiledPage| p.tree.nodes.iter().filter(|n| n.name.as_deref() == Some("div") && n.style.display == UiDisplay::Flex).count();
    assert_eq!(flex(&p), 100);
    for width in [500.0, 800.0, 500.0] {
        p.resize(width, 600.0);
        assert_eq!(flex(&p), 100, "at {width}");
    }
    // A pass when the page's second is nearly spent gets what is left: the sections past it keep :has() unknown.
    p.spend_has_second(490_000);
    p.resize(800.0, 600.0);
    let left = flex(&p);
    assert!(left > 0 && left < 100, "{left}");
    // The page's second nearly spent: a pass gets what is left, and stops there; the next second, all of it.
    let dom = lilyframe_compiler::html::parse(&format!("<body><div id=a>{}<i></i></div>", "<b></b>".repeat(30_000)), false);
    let a = dom.find_by_id(lilyframe_compiler::html::DOCUMENT, "a").unwrap();
    let has = parse("div:has(i)", false).unwrap();
    let mut window = HasWindow { since: Some(Instant::now()), used: 490_000 };
    let mut unknown = None;
    start_has_budget(&mut window);
    assert_eq!(matches(&dom, &has.selectors[0], a, &mut unknown), Match::Unknown);
    end_has_budget(&mut window);
    assert_eq!(window.used, 500_000);
    window.since = Some(Instant::now() - Duration::from_secs(2));
    let mut unknown = None;
    start_has_budget(&mut window);
    assert_eq!(matches(&dom, &has.selectors[0], a, &mut unknown), Match::Yes);
    end_has_budget(&mut window);
    assert!(window.used > 60_000 && window.used < 100_000, "{}", window.used);
}

/// The audit of 2026-11-25, P-1 and P-2: matching recursed once per compound (`i + i + … + i` overflowed a 1 MiB
/// stack) and tried every candidate again under each (`i ~ … ~ i` and `div div … div` took minutes). From a stack,
/// with Blink's statuses: each page compiles on a 1 MiB thread, the long ones in bounded time, the short ones at once.
#[test]
fn long_selectors_match_without_recursion_or_backtracking() {
    fn on_a_small_stack(html: String) -> (Duration, usize) {
        std::thread::Builder::new()
            .stack_size(1 << 20)
            .spawn(move || {
                let t = Instant::now();
                let p = compiled(&html);
                let blocks = p.tree.nodes.iter().filter(|n| n.name.as_deref() == Some("i") && n.style.display == lilyframe_compiler::ui::UiDisplay::Block).count();
                (t.elapsed(), blocks)
            })
            .unwrap()
            .join()
            .unwrap()
    }
    let page = |selector: String, body: String| format!("<!DOCTYPE html><style>{selector} {{ display: block }}</style><body>{body}");
    // 3,000 compounds after one another: the last of 3,000 siblings, then every one from the 3,000th of 20,000.
    let chain = |combinator: &str, n: usize| format!("{}i", format!("i {combinator} ").repeat(n - 1));
    let (time, blocks) = on_a_small_stack(page(chain("+", 3000), "<i></i>".repeat(3000)));
    assert_eq!(blocks, 1);
    assert!(time < Duration::from_secs(5), "{time:?}");
    let (time, blocks) = on_a_small_stack(page(chain("+", 3000), "<i></i>".repeat(20_000)));
    assert_eq!(blocks, 17_001);
    assert!(time < Duration::from_secs(20), "{time:?}");
    // Later siblings: 30 and 60 compounds of ~ on as many siblings, under a second (27.7 s and more than 120 s before).
    for n in [30, 60] {
        let (time, blocks) = on_a_small_stack(page(chain("~", n), "<i></i>".repeat(n)));
        assert_eq!(blocks, 1);
        assert!(time < Duration::from_secs(1), "{n}: {time:?}");
    }
    // A middle compound that matches every earlier sibling and fails after: each one entered from the sibling walk, its
    // index carried along (looked up again, 3,000 siblings took minutes).
    let (time, blocks) = on_a_small_stack(page("x + i ~ i".into(), "<i></i>".repeat(3000)));
    assert_eq!(blocks, 0);
    assert!(time < Duration::from_secs(2), "x + i ~ i: {time:?}");
    // A sibling far back: each i walks back to the first, each sibling's index carried along, not looked up again.
    let (time, blocks) = on_a_small_stack(page(".f ~ i".into(), format!("<i class=f></i>{}", "<i></i>".repeat(4999))));
    assert_eq!(blocks, 4999);
    assert!(time < Duration::from_secs(1), "far back: {time:?}");
    // Ancestors: 3,000 compounds of descendants on 510 nested divs, none matching, under a second (more than 120 s).
    let (time, _) = on_a_small_stack(format!(
        "<!DOCTYPE html><style>{}div {{ color: red }}</style><body>{}<i></i>",
        "div ".repeat(2999),
        "<div>".repeat(510)
    ));
    assert!(time < Duration::from_secs(1), "{time:?}");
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
