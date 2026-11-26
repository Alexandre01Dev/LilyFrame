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

// The selectors' matching budget (the audits of 2026-11-25: H-1 to H-3, then N-1 to N-4). One count of steps for the
// whole matcher (`selector::MAX_MATCH_STEPS` a pass, `MAX_MATCH_STEPS_PER_SECOND` for a page's passes together), in the
// page's window; past it the page is refused. These tests count steps, never seconds. The C# VsCompiledBordersTests has
// each of them under the same name, with the same numbers.

use lilyframe_compiler::html::{self, DOCUMENT};
use lilyframe_compiler::selector::{self, past_budget, Match, PageWindow, MAX_MATCH_STEPS, MAX_MATCH_STEPS_PER_MINUTE, MAX_MATCH_STEPS_PER_SECOND};

/// A window whose current second has `left` steps left. The second starts an hour from now, so that a compilation slow
/// under load does not begin it again before it ends (its steps then no longer added to `used`, `used - before`
/// overflowed in debug); the C# test helper does the same.
fn window_with(left: u64) -> PageWindow {
    let window = PageWindow::default();
    {
        let mut w = window.borrow_mut();
        (w.since, w.used) = (Some(Instant::now() + Duration::from_secs(3600)), MAX_MATCH_STEPS_PER_SECOND - left);
    }
    window
}

/// What the page's selectors answer on its elements, each `(selector, id)` in turn in one pass of a fresh window, and
/// the steps the pass took.
fn matched(html: &str, asked: &[(&str, &str)]) -> (Vec<Match>, u64) {
    let dom = html::parse(html, false);
    let window = PageWindow::default();
    let pass = selector::start_match_pass(&window, "test");
    let answers = asked
        .iter()
        .map(|(text, id)| {
            let list = selector::parse(text, false).unwrap_or_else(|e| panic!("{text}: {e:?}"));
            let element = dom.find_by_id(DOCUMENT, id).unwrap_or_else(|| panic!("no #{id}"));
            selector::matches(&dom, &list.selectors[0], element, &mut None)
        })
        .collect();
    drop(pass);
    let used = window.borrow().used;
    (answers, used)
}

/// One selector on one element: its answer and its steps.
fn steps(html: &str, text: &str, id: &str) -> (Match, u64) {
    let (answers, used) = matched(html, &[(text, id)]);
    (answers[0], used)
}

/// The page compiled in `window` on a thread with FrogLight's stack, and what `look` reads of it there.
fn compiled_in<T: Send + 'static>(html: String, left: Option<u64>, look: impl FnOnce(&CompiledPage) -> T + Send + 'static) -> (T, u64, Option<String>) {
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || {
            let window = left.map_or_else(PageWindow::default, window_with);
            let before = window.borrow().used;
            let p = compile(&html, CompileOptions { viewport_width: 800.0, viewport_height: 600.0, best_effort: true, states: true, match_window: Some(window.clone()), ..CompileOptions::default() });
            let w = window.borrow();
            (look(&p), w.used - before, w.refused.clone())
        })
        .unwrap()
        .join()
        .unwrap()
}

fn blocks(p: &CompiledPage, name: &str) -> usize {
    p.tree.nodes.iter().filter(|n| n.name.as_deref() == Some(name) && n.style.display == lilyframe_compiler::ui::UiDisplay::Block).count()
}

/// Every kind of step, counted on a small page (the audit's N-2, N-3 and the surviving mutant B3: a text node walked is
/// a step, so that both compilers stop at the same node). The numbers are the rules of `selector::MAX_MATCH_STEPS`.
#[test]
fn the_matching_counts_every_step() {
    // #p's children: b, text, i#a.x, text, i#b, u#c (6 nodes).
    let page = "<body><div id=p><b></b>t<i id=a class=x></i>t<i id=b></i><u id=c></u></div>";
    let one = |text: &str, id: &str| steps(page, text, id);
    // A compound is a step; each ancestor or sibling tried is its compound's.
    assert_eq!(one("i", "a"), (Match::Yes, 1));
    assert_eq!(one("div i", "a"), (Match::Yes, 2));
    assert_eq!(one("x i", "a"), (Match::No, 4), "i, then div, body and html");
    assert_eq!(one("x > i", "a"), (Match::No, 2));
    // A sibling combinator starts from the element's place: its parent's 6 children listed, then each sibling tried.
    assert_eq!(one("b + i", "a"), (Match::Yes, 8));
    assert_eq!(one("b ~ i", "b"), (Match::Yes, 9), "i, the 6 children, then i#a and b");
    // The lists of :is() and :not(): each of their compounds.
    assert_eq!(one(":is(.x, .y)", "a"), (Match::Yes, 2));
    assert_eq!(one(":is(.x, .y)", "b"), (Match::No, 3));
    assert_eq!(one(":not(:is(.x))", "b"), (Match::Yes, 3));
    // A place among the siblings: the parent's children listed, once a pass; a compound that fails before asks nothing.
    assert_eq!(one("i:first-child", "a"), (Match::No, 7));
    assert_eq!(one("u:first-child", "a"), (Match::No, 1));
    assert_eq!(one("u:last-child", "c"), (Match::Yes, 7));
    assert_eq!(one("i:only-of-type", "a"), (Match::No, 7));
    assert_eq!(one(":nth-child(2)", "a"), (Match::Yes, 7));
    assert_eq!(one(":nth-last-child(2)", "b"), (Match::Yes, 7));
    assert_eq!(one(":nth-of-type(2)", "b"), (Match::Yes, 7));
    assert_eq!(one(":nth-last-of-type(2)", "a"), (Match::Yes, 7));
    let (answers, used) = matched(page, &[(":nth-child(2)", "a"), (":nth-child(3)", "b"), ("u:last-child", "c"), ("b + i", "a")]);
    assert_eq!((answers, used), (vec![Match::Yes; 4], 7 + 1 + 1 + 2), "the children listed once for the pass");
    // :nth-child(of S): the element against S, then each sibling walked (the text and b before i#a) and matched.
    assert_eq!(one(":nth-child(1 of i)", "a"), (Match::Yes, 11));
    assert_eq!(one(":nth-child(2 of i)", "b"), (Match::Yes, 1 + 1 + 6 + 4 + 2), "four nodes before it, two of them elements");
    // :has(): each node its candidates walk, text too, and each compound matched on them.
    assert_eq!(one(":has(> i)", "p"), (Match::Yes, 7), "b tried, the text walked, i#a matched with its anchor");
    assert_eq!(one(":has(> s)", "p"), (Match::No, 1 + 6 + 4), "six nodes walked, four of them elements");
    assert_eq!(one(":has(+ u)", "b"), (Match::Yes, 10));
    // :empty: each child looked at.
    assert_eq!(one(":empty", "p"), (Match::No, 2));
    assert_eq!(one(":empty", "a"), (Match::Yes, 1));
    // A rule tried on an element is a step, and one for each name its ancestor filter asks for, whether it is then
    // matched (i, then .b and .a above) or passed over.
    let with = |css: &str| {
        compiled_in(format!("<!DOCTYPE html><style>{css}</style><body><div class=a><div class=b><i></i></div></div>"), None, |_| ()).1
    };
    let base = with("");
    assert_eq!(with(".a .b i { color: red }") - base, 3 + 3);
    assert_eq!(with(".a .zz i { color: red }") - base, 3);
    assert_eq!(with(".a .a .a i { color: red }") - base, 2 + 5, "a name asked for once; i, then .a on div.b, div.a, body and html");
}

/// Blink's statuses stop what no other candidate can change (the surviving mutants S3 to S5: a complete failure across
/// `~`, no parent, no sibling before): the steps of a selector that fails say how far it went.
#[test]
fn a_failure_no_candidate_can_undo_ends_the_walks() {
    // `x i ~ i`: the first sibling tried has no x above, and no other sibling has other ancestors.
    let row = format!("<body>{}<i id=t></i>", "<i></i>".repeat(9));
    assert_eq!(steps(&row, "x i ~ i", "t"), (Match::No, 1 + 10 + 1 + 2), "i, body's 10 children, one sibling, body and html");
    // `x > * > * > b ~ i`: past html there is no parent, for any sibling.
    let row = format!("<body>{}<i id=t></i>", "<b></b>".repeat(9));
    assert_eq!(steps(&row, "x > * > * > b ~ i", "t"), (Match::No, 1 + 10 + 3), "one sibling, body, html");
    // `u + div > b ~ i`: the div has no sibling before it, whichever b is tried.
    let row = format!("<body><div>{}<i id=t></i></div>", "<b></b>".repeat(9));
    assert_eq!(steps(&row, "u + div > b ~ i", "t"), (Match::No, 1 + 10 + 2 + 1), "one sibling, the div, body's one child");
    // The long selectors of P-1 and P-2, by their steps: no candidate is tried twice.
    let chain = |combinator: &str, n: usize| format!("{}i", format!("i {combinator} ").repeat(n - 1));
    let siblings = |n: usize| format!("<body>{}<i id=t></i>", "<i></i>".repeat(n - 1));
    assert_eq!(steps(&siblings(3000), &chain("+", 3000), "t"), (Match::Yes, 6000));
    assert_eq!(steps(&siblings(30), &chain("~", 30), "t"), (Match::Yes, 60));
    assert_eq!(steps(&siblings(15), &chain("~", 30), "t"), (Match::No, 30));
    assert_eq!(steps(&siblings(3000), "x + i ~ i", "t"), (Match::No, 1 + 3000 + 2998 * 2 + 1));
    assert_eq!(steps(&format!("<body><i class=f></i>{}<i id=t></i>", "<i></i>".repeat(4998)), ".f ~ i", "t"), (Match::Yes, 1 + 5000 + 4999));
    let nested = format!("<body>{}<div id=t>", "<div>".repeat(509));
    assert_eq!(steps(&nested, &format!("{}div", "div ".repeat(2999)), "t"), (Match::No, 510 + 2));
}

/// A relative selector of several combinators reaches as far as it has them, no further (the surviving mutants B17,
/// B22 and B23: `:has(> a > b)` and `:has(+ a + b)` answered wrongly, or walked everything).
#[test]
fn has_reaches_as_far_as_its_combinators() {
    let page = "<body><div id=t><u><b></b></u></div><div id=k><u><s><b></b></s></u></div><div id=z><s><u><b></b></u></s></div>\
                <p><i id=a></i><u></u><b></b></p><p><i id=c></i><u></u><s></s><b></b></p><p><i id=d></i><u><b></b></u></p>\
                <p><i id=e></i><s></s><s></s><u></u><b></b></p>";
    let one = |text: &str, id: &str| steps(page, text, id);
    // Two levels down: the children and theirs.
    assert_eq!(one(":has(> u > b)", "t"), (Match::Yes, 1 + (1 + 1) + (1 + 3)), "u walked and tried, b walked and matched through u to its anchor");
    assert_eq!(one(":has(> u > b)", "k"), (Match::No, 1 + (1 + 1) + (1 + 1)), "u and s walked and tried: the b under s is not reached");
    assert_eq!(one(":has(> u > b)", "z").0, Match::No);
    assert_eq!(one(":has(u b)", "k").0, Match::Yes);
    // Two siblings along.
    assert_eq!(one(":has(+ u + b)", "a").0, Match::Yes);
    assert_eq!(one(":has(+ u + b)", "c"), (Match::No, 1 + 4 + (1 + 1) + (1 + 1)), "p's 4 children listed, u and s walked and tried: the b after is not reached");
    assert_eq!(one(":has(+ u > b)", "d").0, Match::Yes);
    assert_eq!(one(":has(+ u > b)", "a").0, Match::No);
    assert_eq!(one(":has(~ u + b)", "e").0, Match::Yes);
    assert_eq!(one(":has(+ u + b)", "e").0, Match::No);
}

/// A pass may take its limit, and not a step more; it starts from nothing, and its steps are counted in its page's
/// second when it ends, whatever ended it (the surviving mutants B9 to B11, B18, B19, B21).
#[test]
fn a_pass_takes_its_limit_and_its_page_keeps_the_count() {
    let page = "<body><div id=p><b></b>t<i id=a class=x></i>t<i id=b></i><u id=c></u></div>";
    let dom = html::parse(page, false);
    let a = dom.find_by_id(DOCUMENT, "a").unwrap();
    let first_child = selector::parse("i:first-child", false).unwrap();
    // The same 7 steps asked of a window: its answer, the pass's steps before it ends, whether it is refused.
    let ask = |window: &PageWindow| {
        let pass = selector::start_match_pass(window, "test");
        let mut why = None;
        let m = selector::matches(&dom, &first_child.selectors[0], a, &mut why);
        (m, pass.steps(), pass.refused(), why)
    };
    // Exactly the limit: answered. One less: past the budget, and the page refused from then on.
    let window = window_with(7);
    assert_eq!(ask(&window), (Match::No, 7, None, None));
    assert_eq!((window.borrow().used, window.borrow().refused.clone()), (MAX_MATCH_STEPS_PER_SECOND, None));
    let window = window_with(6);
    assert_eq!(ask(&window), (Match::Unknown, 7, Some(past_budget()), Some(past_budget())));
    assert_eq!((window.borrow().used, window.borrow().refused.clone()), (MAX_MATCH_STEPS_PER_SECOND + 1, Some(past_budget())));
    // Refused: every later pass is past its budget at once, the next second too.
    window.borrow_mut().since = Some(Instant::now() - Duration::from_secs(5));
    assert_eq!(ask(&window).0, Match::Unknown);
    // A pass starts from nothing and adds its steps to its page's second; a second later the second begins again.
    let window = PageWindow::default();
    assert_eq!(ask(&window), (Match::No, 7, None, None));
    assert_eq!(ask(&window), (Match::No, 7, None, None));
    assert_eq!(window.borrow().used, 14);
    window.borrow_mut().since = Some(Instant::now() - Duration::from_secs(2));
    assert_eq!(ask(&window).1, 7);
    assert_eq!(window.borrow().used, 7);
    // The minute goes on over its seconds: what is left of it is a pass's limit too, to the step, and it begins again a
    // minute later (the audit's decision of 2026-11-26: a page just under the caps does not keep a core busy for ever).
    assert_eq!(window.borrow().minute_used, 21);
    let minute = |since: Instant, left: u64| {
        let window = PageWindow::default();
        {
            let mut w = window.borrow_mut();
            (w.minute_since, w.minute_used) = (Some(since), MAX_MATCH_STEPS_PER_MINUTE - left);
        }
        window
    };
    assert_eq!(ask(&minute(Instant::now(), 7)), (Match::No, 7, None, None));
    let window = minute(Instant::now(), 6);
    assert_eq!(ask(&window), (Match::Unknown, 7, Some(past_budget()), Some(past_budget())));
    assert_eq!(window.borrow().refused, Some(past_budget()));
    let window = minute(Instant::now() - Duration::from_secs(61), 6);
    assert_eq!(ask(&window), (Match::No, 7, None, None));
    assert_eq!(window.borrow().minute_used, 7);
    // A pass's limit is MAX_MATCH_STEPS however much of the second is left, and what is left when it is less.
    assert_eq!(
        past_budget(),
        format!("the selectors' matching past its budget ({MAX_MATCH_STEPS} steps a pass, {MAX_MATCH_STEPS_PER_SECOND} a second, {MAX_MATCH_STEPS_PER_MINUTE} a minute)")
    );
    assert!(MAX_MATCH_STEPS <= MAX_MATCH_STEPS_PER_SECOND && MAX_MATCH_STEPS_PER_SECOND <= MAX_MATCH_STEPS_PER_MINUTE);
    // A pass inside another: its steps are both pages'; the outer one's thread state comes back.
    let (outer, inner) = (PageWindow::default(), PageWindow::default());
    let pass = selector::start_match_pass(&outer, "test");
    assert_eq!(ask(&inner).1, 7);
    assert_eq!((pass.steps(), inner.borrow().used), (7, 7));
    drop(pass);
    assert_eq!(outer.borrow().used, 7);
    // A pass that panics is ended all the same: its steps counted, the thread left without a pass (the next matching
    // has its own budget, and a new pass starts from nothing).
    let window = PageWindow::default();
    let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _pass = selector::start_match_pass(&window, "test");
        selector::matches(&dom, &first_child.selectors[0], a, &mut None);
        panic!("in a pass");
    }));
    assert!(panicked.is_err());
    assert_eq!(window.borrow().used, 7);
    assert_eq!(ask(&PageWindow::default()), (Match::No, 7, None, None));
    // A compilation is a pass of its page's window: its steps counted in it, and past what is left the page is refused,
    // with nothing to draw, whatever best_effort says (N-4).
    let html = "<!DOCTYPE html><style>i:first-child { display: block }</style><body><div><i></i><i></i></div>";
    let (drawn, used, refused) = compiled_in(html.into(), None, |p| (p.root.is_some(), blocks(p, "i")));
    assert_eq!((drawn, refused), ((true, 1), None));
    assert!(used > 0);
    let (drawn, again, _) = compiled_in(html.into(), Some(used), |p| p.root.is_some());
    assert_eq!((drawn, again), (true, used), "the same page, the same steps: exactly what was left");
    let ((drawn, first), over, refused) = compiled_in(html.into(), Some(used - 1), |p| (p.root.is_some(), p.unsupported.first().cloned()));
    assert_eq!((drawn, first, refused), (false, Some(past_budget()), Some(past_budget())));
    assert!(over >= used, "{over}");
}

/// The audit's hostile pages (N-2, N-3), each refused within its pass's steps: the lists inside :has(), the rules tried,
/// the sibling walks and :nth-child(of S) are all counted. An ordinary long page is not near the budget.
#[test]
fn hostile_selectors_are_refused_at_the_budget() {
    let page = |css: &str, body: String| format!("<!DOCTYPE html><style>{css}</style><body>{body}");
    let mut nested = String::from(".none *");
    for _ in 0..5 {
        nested = format!(":is({nested}) *");
    }
    let hostile = [
        ("lists in :has()", page(&format!("body:has({}) {{ color: red }}", nested.trim_end_matches(" *")), "<div>".repeat(100))),
        ("a sibling walk in :has()", page("body:has(:is(.none ~ *)) { color: red }", "<i></i>".repeat(50_000))),
        ("many long rules", page(&format!("{}div {{ color: red }}\n", "div ".repeat(299)).repeat(2000), "<div>".repeat(300))),
        ("a sibling walk", page("x ~ i { color: red }", "<i></i>".repeat(100_000))),
        ("nth-child of a sibling walk", page("i:nth-child(2n+1 of div i ~ i) { color: red }", format!("<div>{}</div>", "<i></i>".repeat(20_000)))),
    ];
    for (name, html) in hostile {
        // With 300,000 steps left of its second: refused there, having taken them and no more than one charge above.
        let ((drawn, first), used, refused) = compiled_in(html, Some(300_000), |p| (p.root.is_some(), p.unsupported.first().cloned()));
        assert_eq!((drawn, first, refused), (false, Some(past_budget()), Some(past_budget())), "{name}");
        assert!(used > 300_000 && used <= 300_000 + 100_001, "{name}: {used}");
    }
    // The first of them with a whole pass: refused at MAX_MATCH_STEPS.
    let ((drawn, _), used, refused) = compiled_in(page(&format!("body:has({}) {{ color: red }}", nested.trim_end_matches(" *")), "<div>".repeat(100)), None, |p| (p.root.is_some(), ()));
    assert_eq!((drawn, refused, used), (false, Some(past_budget()), MAX_MATCH_STEPS + 1));
    // An ordinary long page: 20,000 rows striped, their first and last cells styled; :has() on 20,000 siblings.
    let table = page(
        "tr:nth-child(odd) { color: red } tr:nth-of-type(3n) { color: blue } td:first-child { color: green } td:last-child { color: gray }",
        format!("<table>{}</table>", "<tr><td>a</td><td>b</td><td>c</td></tr>".repeat(20_000)),
    );
    let (drawn, used, refused) = compiled_in(table, None, |p| p.root.is_some());
    assert_eq!((drawn, refused), (true, None));
    assert!(used < MAX_MATCH_STEPS / 2, "{used}");
    let ((drawn, n), used, refused) = compiled_in(page("i:has(+ i) { display: block }", "<i></i>".repeat(20_000)), None, |p| (p.root.is_some(), blocks(p, "i")));
    assert_eq!((drawn, n, refused), (true, 19_999, None));
    assert!(used < MAX_MATCH_STEPS / 4, "{used}");
}

/// N-1: every pass of a page is framed, with the page's window. A storm of class changes keeps :has() answered (each
/// change is a pass that starts from nothing), a page is not charged another page's steps on the same thread, and a
/// change that comes when the page's second is spent refuses the page.
#[test]
fn every_pass_of_a_page_is_framed_with_its_own_window() {
    use lilyframe_compiler::compiler::REFUSED;
    use lilyframe_compiler::ui::UiDisplay;
    let options = |window: &PageWindow| CompileOptions {
        viewport_width: 800.0,
        viewport_height: 600.0,
        states: true,
        keep_compilation: true,
        match_window: Some(window.clone()),
        ..CompileOptions::default()
    };
    // 600 siblings each asking :has(~ .flag) of those after it, the flag last: about 180,000 steps a restyle of them all.
    let html = format!(
        "<!DOCTYPE html><style>i {{ display: block }} i:has(~ .flag) {{ display: none }} .on + i {{ color: red }}</style><body><b id=first></b>{}<i class=flag></i>",
        "<i></i>".repeat(600)
    );
    let hidden = |p: &CompiledPage| p.tree.nodes.iter().filter(|n| n.name.as_deref() == Some("i") && n.style.display == UiDisplay::None).count();
    let window = PageWindow::default();
    let mut p = compile(&html, options(&window));
    assert_eq!(hidden(&p), 600);
    let first = p.dom.find_by_id(DOCUMENT, "first").unwrap();
    let mut most = 0;
    for change in 0..40 {
        let before = window.borrow().used;
        let class = (change % 2 == 0).then(|| "on".to_string());
        assert!(p.restyle_attributes(&[(first, "class".into(), class)]).is_some(), "change {change}");
        // (The second may have begun again: the pass's steps are then all that is counted.)
        let now = window.borrow().used;
        most = most.max(if now >= before { now - before } else { now });
        assert_eq!((hidden(&p), p.refused()), (600, None), "change {change}");
    }
    assert!(most > 100_000, "each change restyles the siblings after it: {most}");
    // Another page on the same thread, in its own window: nothing of the first one's steps.
    let other = PageWindow::default();
    let q = compile(&html, options(&other));
    assert_eq!((hidden(&q), q.refused()), (600, None));
    assert!(other.borrow().used < 2 * most, "{}", other.borrow().used);
    // The page's second spent but for 1,000 steps: the next change goes past it, and the page is refused: the change is
    // not compiled, nothing restyles it after, and it says why.
    p.spend_match_second(MAX_MATCH_STEPS_PER_SECOND - 1000);
    assert_eq!(p.restyle_attributes(&[(first, "class".into(), Some("on".into()))]), None);
    assert_eq!(p.refused(), Some(past_budget()));
    assert_eq!(p.restructure(&Default::default()).err(), Some(REFUSED));
    assert_eq!(p.resize(500.0, 600.0).0, 0);
    assert_eq!(p.apply_states(None, None, None, false).0, 0);
    // The other page is not: a refusal is its page's.
    assert_eq!(q.refused(), None);
    // A restyle past the budget refuses too: a width whose rule walks every sibling of 6,000.
    let html = format!(
        "<!DOCTYPE html><style>@media (max-width: 600px) {{ x ~ i {{ color: red }} }}</style><body>{}",
        "<i></i>".repeat(6000)
    );
    let window = PageWindow::default();
    let mut p = compile(&html, options(&window));
    assert_eq!((p.root.is_some(), p.refused()), (true, None));
    p.spend_match_second(MAX_MATCH_STEPS_PER_SECOND - 1_000_000);
    p.resize(500.0, 600.0);
    assert_eq!(p.refused(), Some(past_budget()));
    assert_eq!(p.resize(800.0, 600.0).0, 0);
}

/// A bundle's state sections are the compiler's own passes, one for each state and each width: counted together, not
/// by the second, 250 million steps in all; past it the page has no sections and says why. Only an offline tool's
/// explicit budget gives more (the audit's decision of 2026-11-26): not what a caller left in the page's window.
#[test]
fn a_bundles_state_passes_are_counted_together() {
    use lilyframe_compiler::selector::{past_bundle_budget, MAX_MATCH_STEPS_A_BUNDLE};
    use lilyframe_compiler::states::{state_sections, state_sections_offline};
    let html = format!("<!DOCTYPE html><style>i:hover {{ color: red }} @media (max-width: 500px) {{ i {{ color: blue }} }}</style><body>{}", "<i>x</i>".repeat(50));
    // The sections with `spent` steps of a bundle's passes taken already, as a host or the C ABI has them (None) or with
    // an offline tool's budget: their deltas and width ranges, their refusal, the steps they took.
    let sections = |spent: u64, offline: Option<Option<u64>>| {
        let window = PageWindow::default();
        let mut p = compile(&html, CompileOptions { viewport_width: 800.0, viewport_height: 600.0, states: true, match_window: Some(window.clone()), ..CompileOptions::default() });
        // The page's second all but spent: its sections' passes are not counted in it.
        p.spend_match_second(MAX_MATCH_STEPS_PER_SECOND - 10);
        let root = p.root.unwrap();
        if spent > 0 {
            // (As a caller that had set a budget of its own in the window: it does not stand.)
            let mut w = window.borrow_mut();
            (w.together, w.used) = (Some(u64::MAX), spent);
        }
        let s = match offline {
            None => state_sections(&mut p, root, 800.0, 600.0),
            Some(budget) => state_sections_offline(&mut p, root, 800.0, 600.0, budget),
        };
        let used = window.borrow().used - spent;
        (s.deltas.len(), s.media.len(), s.refusal.clone(), used)
    };
    let (deltas, media, refusal, used) = sections(0, None);
    assert!(deltas > 0 && media > 0 && used > 0, "{deltas} {media} {used}");
    assert_eq!(refusal, None);
    // More than a second's steps spent, far from a bundle's: its passes go on.
    assert_eq!(sections(MAX_MATCH_STEPS_PER_SECOND + 5, None), (deltas, media, None, used));
    // All but 10 steps of a bundle's passes spent: refused, no sections, and why.
    let (d, m, refusal, _) = sections(MAX_MATCH_STEPS_A_BUNDLE - 10, None);
    assert_eq!((d, m, refusal), (0, 0, Some(past_bundle_budget(MAX_MATCH_STEPS_A_BUNDLE))));
    // The tests' hook lowers the budget, never raises it.
    lilyframe_compiler::states::lower_state_budget_for_tests(Some(u64::MAX));
    let (d, m, refusal, _) = sections(MAX_MATCH_STEPS_A_BUNDLE - 10, None);
    lilyframe_compiler::states::lower_state_budget_for_tests(None);
    assert_eq!((d, m, refusal), (0, 0, Some(past_bundle_budget(MAX_MATCH_STEPS_A_BUNDLE))));
    assert_eq!(
        past_bundle_budget(MAX_MATCH_STEPS_A_BUNDLE),
        "the selectors' matching past a bundle's budget for its state sections (250000000 steps; an offline tool raises it with --state-budget)"
    );
    // An offline tool's budget: more, or no limit, and the sections are made; exactly their steps too; one less, refused.
    assert_eq!(sections(MAX_MATCH_STEPS_A_BUNDLE - 10, Some(Some(MAX_MATCH_STEPS_A_BUNDLE * 4))), (deltas, media, None, used));
    assert_eq!(sections(MAX_MATCH_STEPS_A_BUNDLE - 10, Some(None)), (deltas, media, None, used));
    assert_eq!(sections(0, Some(Some(used))), (deltas, media, None, used));
    let (d, m, refusal, _) = sections(0, Some(Some(used - 1)));
    assert_eq!((d, m, refusal), (0, 0, Some(past_bundle_budget(used - 1))));
}

/// The caps against a real page (the audit's decision of 2026-11-26): the corpus's largest, big-wikipedia-earth, whose
/// compilation took 4,898,418 steps when the caps were set, stays under a third of a pass's budget. Skipped without
/// the corpus (LILYFRAME_CORPUS, or conformance-data beside the checkout).
#[test]
fn the_corpus_largest_page_is_far_from_the_budget() {
    let sites = std::env::var("LILYFRAME_CORPUS").unwrap_or_else(|_| format!("{}/../../../conformance-data/sites", env!("CARGO_MANIFEST_DIR")));
    let folder = format!("{sites}/big-wikipedia-earth");
    if !std::path::Path::new(&folder).join("index.html").exists() {
        eprintln!("skipped: no corpus at {sites}");
        return;
    }
    let (drawn, used, refused) = std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || {
            let window = PageWindow::default();
            let options = CompileOptions { match_window: Some(window.clone()), ..lilyframe_compiler::site::desktop_options(1000.0, 1000.0) };
            let p = lilyframe_compiler::site::compile_site(&folder, "index.html", options).expect("the page");
            let w = window.borrow();
            (p.root.is_some(), w.used, w.refused.clone())
        })
        .unwrap()
        .join()
        .unwrap();
    assert_eq!((drawn, refused), (true, None));
    assert!(used > 1_000_000 && used < MAX_MATCH_STEPS / 3, "{used}");
}

/// P-1: matching from a stack, not one call per compound: the long selectors compile on a 1 MiB thread.
#[test]
fn long_selectors_match_without_recursion() {
    fn on_a_small_stack(html: String) -> usize {
        std::thread::Builder::new()
            .stack_size(1 << 20)
            .spawn(move || {
                let p = compiled(&html);
                p.tree.nodes.iter().filter(|n| n.name.as_deref() == Some("i") && n.style.display == lilyframe_compiler::ui::UiDisplay::Block).count()
            })
            .unwrap()
            .join()
            .unwrap()
    }
    let page = |selector: String, body: String| format!("<!DOCTYPE html><style>{selector} {{ display: block }}</style><body>{body}");
    let chain = |combinator: &str, n: usize| format!("{}i", format!("i {combinator} ").repeat(n - 1));
    // 3,000 compounds after one another: the last of 3,000 siblings, then every one from the 3,000th of 5,000 (of
    // 20,000, 55 million steps: past the budget).
    assert_eq!(on_a_small_stack(page(chain("+", 3000), "<i></i>".repeat(3000))), 1);
    assert_eq!(on_a_small_stack(page(chain("+", 3000), "<i></i>".repeat(5000))), 2001);
    for n in [30, 60] {
        assert_eq!(on_a_small_stack(page(chain("~", n), "<i></i>".repeat(n))), 1);
    }
    assert_eq!(on_a_small_stack(page("x + i ~ i".into(), "<i></i>".repeat(3000))), 0);
    assert_eq!(on_a_small_stack(page(".f ~ i".into(), format!("<i class=f></i>{}", "<i></i>".repeat(4999)))), 4999);
    assert_eq!(on_a_small_stack(format!("<!DOCTYPE html><style>{}div {{ color: red }}</style><body>{}<i></i>", "div ".repeat(2999), "<div>".repeat(510))), 0);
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
