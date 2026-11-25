//! A page is untrusted data: however deep its elements, its selectors or its rules nest, it is compiled (and restyled,
//! and written) on a thread of 1 MiB, FrogLight's main thread, in a bounded time, never by overflowing the stack (the
//! audit of 2026-11-25, E5 and E7: 70 nested `<div>`s, 700 nested `:is(`, 1,500 nested `@media` did). The parser nests
//! no deeper than Chromium's 512 (`html::MAX_DEPTH`), `build` keeps a small frame a level, `patch` works from a list, and
//! selectors and rules nest at most 64 deep (`css_parser::MAX_NESTING`). The C# host's UntrustedDepthTests.
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use std::time::{Duration, Instant};

/// Runs `f` on a thread of 1 MiB of stack (an overflow aborts the test process, which fails it).
fn on_small_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::Builder::new().stack_size(1 << 20).spawn(f).unwrap().join().unwrap()
}

fn compiled(html: String) -> CompiledPage {
    compile(&html, CompileOptions { viewport_width: 800.0, viewport_height: 600.0, best_effort: true, states: true, ..CompileOptions::default() })
}

/// The first element of this tag under the document.
fn find(dom: &lilyframe_compiler::html::Dom, tag: &str) -> Option<lilyframe_compiler::html::ElementId> {
    let mut stack = vec![lilyframe_compiler::html::DOCUMENT];
    while let Some(e) = stack.pop() {
        if !dom[e].is_text() && dom[e].tag == tag {
            return Some(e);
        }
        stack.extend(dom[e].children.iter().rev());
    }
    None
}

/// The deepest element of the parsed page (html at 1).
fn parsed_depth(html: &str) -> usize {
    let dom = lilyframe_compiler::html::parse(html, false);
    let mut deepest = 0;
    let mut stack = vec![(lilyframe_compiler::html::DOCUMENT, 0usize)];
    while let Some((e, d)) = stack.pop() {
        if !dom[e].is_text() {
            deepest = deepest.max(d);
        }
        stack.extend(dom[e].children.iter().map(|&c| (c, d + 1)));
    }
    deepest
}

#[test]
fn the_parser_nests_no_deeper_than_chromium() {
    // Chromium's tree: html 1, body 2, then the divs, the 514th deep at most; those after it beside it.
    let page = |n: usize| format!("<!DOCTYPE html><body>{}x{}", "<div>".repeat(n), "</div>".repeat(n));
    assert_eq!(parsed_depth(&page(100)), 102);
    assert_eq!(parsed_depth(&page(512)), 514);
    assert_eq!(parsed_depth(&page(513)), 514);
    assert_eq!(parsed_depth(&page(100_000)), 514);
    // An implied html and body counted as Chromium has them.
    assert_eq!(parsed_depth(&format!("{}x", "<div>".repeat(1000))), 514);
    // The elements past the depth keep their order, beside the deepest one.
    let dom = lilyframe_compiler::html::parse(&format!("<!DOCTYPE html><body>{}<i>a</i><b>b</b>", "<div>".repeat(600)), false);
    let (i, b) = (find(&dom, "i").unwrap(), find(&dom, "b").unwrap());
    assert_eq!(dom[i].parent, dom[b].parent);
}

#[test]
fn nested_elements_compile_restyle_and_write_on_a_small_stack() {
    for (kind, n) in [("div", 100_000), ("span", 20_000), ("table", 5_000), ("list", 5_000), ("math", 2_000), ("svg", 20_000)] {
        let took = on_small_stack(move || {
            let (open, close) = match kind {
                "span" => ("<span>", "</span>"),
                "table" => ("<table><tr><td>", "</td></tr></table>"),
                "list" => ("<ul><li>", "</li></ul>"),
                "math" => ("<mrow>", "</mrow>"),
                "svg" => ("<g>", "</g>"),
                _ => ("<div>", "</div>"),
            };
            let (before, after) = match kind {
                "math" => ("<math>", "<mi>x</mi></math>"),
                "svg" => ("<svg width=\"8\" height=\"8\">", "<rect width=\"8\" height=\"8\"/></svg>"),
                _ => ("", "x"),
            };
            let html = format!(
                "<!DOCTYPE html><style>@media (max-width: 500px) {{ div, span, td, li {{ padding-left: 1px; display: block }} }}</style><body>{before}{}{after}{}",
                open.repeat(n),
                close.repeat(n)
            );
            let t = Instant::now();
            let mut page = compiled(html);
            page.set_restructures(true);
            page.resize(400.0, 600.0);
            let root = page.root.unwrap();
            assert!(!lilyframe_compiler::record::node_section(&page.tree, root).is_empty());
            t.elapsed()
        });
        assert!(took < Duration::from_secs(120), "{kind} x{n}: {took:?}");
    }
}

#[test]
fn a_tree_deeper_than_the_build_goes_is_compiled_to_its_depth() {
    // A tree no parser makes (a script's): its elements past 1024 not compiled, and said so.
    let mut dom = lilyframe_compiler::html::parse("<!DOCTYPE html><body><div id=\"top\"></div>", false);
    let mut at = find(&dom, "div").unwrap();
    for _ in 0..5_000 {
        let child = dom.create(lilyframe_compiler::html::Element::new("div"));
        dom.add(at, child);
        at = child;
    }
    let said = on_small_stack(move || {
        let page = lilyframe_compiler::compiler::compile_dom(dom, CompileOptions { viewport_width: 800.0, viewport_height: 600.0, best_effort: true, ..CompileOptions::default() });
        page.unsupported.iter().any(|u| u.contains("nested deeper than 1024"))
    });
    assert!(said);
}

#[test]
fn nested_selectors_and_rules_stop_at_their_depth() {
    let max = lilyframe_compiler::css_parser::MAX_NESTING;
    let nested = |pseudo: &str, n: usize| format!("{}a{}", format!(":{pseudo}(").repeat(n), ")".repeat(n));
    let nested_is = move |n: usize| nested("is", n);
    let took = on_small_stack(move || {
        let t = Instant::now();
        // As deep as the bound: read; one more: invalid (:not() forgives nothing); a hundred thousand: at once. A
        // forgiving :is() drops its argument that nests too deep and matches nothing there.
        assert!(lilyframe_compiler::selector::parse(&nested("not", max - 1), false).is_ok());
        assert!(lilyframe_compiler::selector::parse(&nested("not", max + 1), false).is_err());
        assert!(lilyframe_compiler::selector::parse(&nested("not", 100_000), false).is_err());
        assert!(lilyframe_compiler::selector::parse(&nested_is(max - 1), false).is_ok());
        let _ = lilyframe_compiler::selector::parse(&nested_is(100_000), false);
        // Rules: a block nested past the bound is dropped, those above it kept.
        let sheet = |n: usize| format!("{}a {{ color: red }}{}", "@media all {".repeat(n), "}".repeat(n));
        let shallow = lilyframe_compiler::css_parser::parse_stylesheet(&sheet(8));
        assert_eq!(shallow.rules.len(), 1);
        let deep = lilyframe_compiler::css_parser::parse_stylesheet(&sheet(100_000));
        assert_eq!(deep.rules.len(), 1);
        // CSS nesting too.
        let nest = |n: usize| format!("a {{ {} color: red {} }}", "& b {".repeat(n), "}".repeat(n));
        let _ = lilyframe_compiler::css_parser::parse_stylesheet(&nest(100_000));
        // And a page of them.
        let page = compiled(format!("<!DOCTYPE html><style>{}{} {{ color: red }}{}</style><body><a>x</a>", "@media all {".repeat(5_000), nested_is(5_000), "}".repeat(5_000)));
        assert!(page.root.is_some());
        t.elapsed()
    });
    assert!(took < Duration::from_secs(30), "{took:?}");
}

/// How deep the rule holding `color: red` sits in blocks (None when it was dropped).
fn red_depth(rules: &[lilyframe_compiler::css_parser::Rule], depth: usize) -> Option<usize> {
    use lilyframe_compiler::css_parser::Rule;
    rules.iter().find_map(|rule| match rule {
        Rule::Style { declarations, .. } if declarations.iter().any(|d| d.property == "color" && d.value.trim() == "red") => Some(depth),
        Rule::Block { rules, .. } => red_depth(rules, depth + 1),
        _ => None,
    })
}

#[test]
fn each_bound_holds_just_under_it_and_stops_just_over_it() {
    let max = lilyframe_compiler::css_parser::MAX_NESTING;
    on_small_stack(move || {
        // Selectors: the top selector and 63 nested :not( are 64 levels.
        let not = |n: usize| format!("{}a{}", ":not(".repeat(n), ")".repeat(n));
        assert!(lilyframe_compiler::selector::parse(&not(max - 1), false).is_ok());
        assert!(lilyframe_compiler::selector::parse(&not(max), false).is_err());
        // Blocks: 63 nested @media keep their rule, 64 drop it (and only it).
        let media = |n: usize| format!("b {{ color: blue }}{}a {{ color: red }}{}", "@media all {".repeat(n), "}".repeat(n));
        assert_eq!(red_depth(&lilyframe_compiler::css_parser::parse_stylesheet(&media(max - 1)).rules, 0), Some(max - 1));
        assert_eq!(red_depth(&lilyframe_compiler::css_parser::parse_stylesheet(&media(max)).rules[1..], 0), None);
        // CSS nesting: 63 nested rules keep their declarations, 64 drop the deepest.
        let nest = |n: usize| format!("a {{ {} color: red {} }}", "& b {".repeat(n), "}".repeat(n));
        let red = |n: usize| {
            lilyframe_compiler::css_parser::parse_stylesheet(&nest(n)).rules.iter().any(|r| {
                matches!(r, lilyframe_compiler::css_parser::Rule::Style { declarations, .. } if declarations.iter().any(|d| d.property == "color"))
            })
        };
        assert!(red(max - 1));
        assert!(!red(max));
    });
    // The parser: 511 and 512 nested divs as written, one more beside the deepest.
    let page = |n: usize| format!("<!DOCTYPE html><body>{}x", "<div>".repeat(n));
    assert_eq!(parsed_depth(&page(511)), 513);
    assert_eq!(parsed_depth(&page(512)), 514);
    assert_eq!(parsed_depth(&page(513)), 514);
    // The build: an element 1,024 below the root is compiled, one 1,025 below is not.
    let too_deep = |below_top: usize| {
        let mut dom = lilyframe_compiler::html::parse("<!DOCTYPE html><body><div></div>", false);
        let mut at = find(&dom, "div").unwrap();
        for _ in 0..below_top {
            let child = dom.create(lilyframe_compiler::html::Element::new("div"));
            dom.add(at, child);
            at = child;
        }
        on_small_stack(move || {
            let page = lilyframe_compiler::compiler::compile_dom(dom, CompileOptions { viewport_width: 800.0, viewport_height: 600.0, best_effort: true, ..CompileOptions::default() });
            page.unsupported.iter().any(|u| u.contains("nested deeper than 1024"))
        })
    };
    // body 1 and the first div 2 below html: 1,022 more make the deepest 1,024.
    assert!(!too_deep(1_022));
    assert!(too_deep(1_023));
}

/// A small generator of the same numbers on every machine (a linear congruential one, Knuth's MMIX constants).
struct Seeded(u64);

impl Seeded {
    fn next(&mut self, below: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) % below
    }
}

#[test]
fn random_nested_markup_compiles_on_a_small_stack() {
    // Seeded: tags of every kind opened deep, closed at random, some unclosed or misclosed, text and styles between.
    const OPEN: &[&str] = &[
        "<div>", "<span>", "<table>", "<tr>", "<td>", "<ul>", "<li>", "<p>", "<b>", "<button>", "<select>", "<option>", "<math>",
        "<mrow>", "<mfrac>", "<svg>", "<g>", "<figure>", "<figcaption>", "<a href=\"#\">", "<label>", "<details>", "<summary>",
        "<span style=\"display: table-cell\">", "<div style=\"display: table\">", "<div style=\"display: contents\">",
    ];
    const CLOSE: &[&str] = &["</div>", "</span>", "</table>", "</tr>", "</td>", "</ul>", "</li>", "</p>", "</b>", "</math>", "</g>", "</svg>"];
    for seed in 0..12u64 {
        let mut random = Seeded(seed);
        let mut html = String::from("<!DOCTYPE html><style>@media (max-width: 500px) { div, span, td, li { display: block; padding: 1px } }</style><body>");
        let count = 2_000 + random.next(4_000) as usize;
        for _ in 0..count {
            match random.next(10) {
                0..=5 => html.push_str(OPEN[random.next(OPEN.len() as u64) as usize]),
                6 => html.push_str(CLOSE[random.next(CLOSE.len() as u64) as usize]),
                7 => html.push_str(" text "),
                8 => html.push_str("<img src=\"\" width=\"20\">"),
                _ => html.push_str(&format!("<i style=\"font-size: {}px\">x</i>", 1 + random.next(40))),
            }
        }
        let took = on_small_stack(move || {
            let t = Instant::now();
            let mut page = compiled(html);
            page.set_restructures(true);
            page.resize(400.0, 600.0);
            page.resize(1200.0, 600.0);
            assert!(page.root.is_some());
            t.elapsed()
        });
        assert!(took < Duration::from_secs(60), "seed {seed}: {took:?}");
    }
}
