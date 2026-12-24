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
    // Chromium's tree: html 1, body 2, then the divs, down to the 513th; those after it beside it (Chromium 152's own dump
    // of 510, 511, 512 and 513 divs, and of 1000 without a body tag: 512 deep, then 513 for all the others).
    let page = |n: usize| format!("<!DOCTYPE html><body>{}x{}", "<div>".repeat(n), "</div>".repeat(n));
    assert_eq!(parsed_depth(&page(100)), 102);
    assert_eq!(parsed_depth(&page(510)), 512);
    assert_eq!(parsed_depth(&page(511)), 513);
    assert_eq!(parsed_depth(&page(512)), 513);
    assert_eq!(parsed_depth(&page(100_000)), 513);
    // An implied html and body counted as Chromium has them.
    assert_eq!(parsed_depth(&format!("{}x", "<div>".repeat(1000))), 513);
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
    // The parser: 510 and 511 nested divs as written, one more beside the deepest.
    let page = |n: usize| format!("<!DOCTYPE html><body>{}x", "<div>".repeat(n));
    assert_eq!(parsed_depth(&page(510)), 512);
    assert_eq!(parsed_depth(&page(511)), 513);
    assert_eq!(parsed_depth(&page(512)), 513);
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

/// The width of `#a`, styled `width: 50px; width: {value}`: 50 px when the value is dropped.
fn width_of(value: &str) -> lilyframe_compiler::ui::UiLength {
    let p = compiled(format!(r#"<!DOCTYPE html><body><div id="a" style="width: 50px; width: {value}">x</div>"#));
    let a = p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("a")).expect("#a");
    a.style.width
}

#[test]
fn nested_math_stops_at_blinks_depth_and_drops_the_declaration() {
    use lilyframe_compiler::ui::UiLength;
    // Each case as Edge 158 reads it (Blink's kMaxExpressionDepth, 100): the outer function 1, each level inside one
    // more; a chain one more for each operation Blink keeps as one.
    let max = lilyframe_compiler::values::MAX_MATH_DEPTH;
    assert_eq!(max, 100);
    on_small_stack(move || {
        let nest = |open: &str, inner: &str, close: &str, n: usize| format!("{}{inner}{}", open.repeat(n), close.repeat(n));
        let joined = |term: &str, k: usize| format!("calc({})", vec![term; k].join(" + "));
        // calc( and 99 parentheses: 100 levels, read; 100 parentheses are not.
        assert_eq!(width_of(&format!("calc({})", nest("(", "10px", ")", max - 1))), UiLength::Points(10.0));
        assert_eq!(width_of(&format!("calc({})", nest("(", "10px", ")", max))), UiLength::Points(50.0));
        // 100 nested calc(), min(), clamp(): read; 101 not.
        for (open, close) in [("calc(", ")"), ("min(", ")"), ("clamp(1px, ", ", 50px)")] {
            assert_eq!(width_of(&nest(open, "10px", close, max)), UiLength::Points(10.0), "{open}");
            assert_eq!(width_of(&nest(open, "10px", close, max + 1)), UiLength::Points(50.0), "{open}");
        }
        // calc( then min(: 99 read, 100 not.
        assert_eq!(width_of(&format!("calc({})", nest("min(", "10px", ")", max - 1))), UiLength::Points(10.0));
        assert_eq!(width_of(&format!("calc({})", nest("min(", "10px", ")", max))), UiLength::Points(50.0));
        // A chain of operations Blink keeps: pixels and percentages that cancel (99 terms read, 100 not), percentages
        // from max() (a comparison of percentages is not simplified), 0px and percentages.
        let cancelling = |k: usize| format!("calc(1px{}{})", " + 1% - 1%".repeat((k - 1) / 2), if k % 2 == 0 { " + 1%" } else { "" });
        // (Its percentages come to nothing, and it is one all the same.)
        let sum = width_of(&cancelling(99));
        assert_eq!((sum.value, sum.calc_percent()), (1.0, f32::MIN_POSITIVE));
        assert_eq!(width_of(&cancelling(100)), UiLength::Points(50.0));
        assert_eq!(width_of(&joined("max(1%, 2%)", 99)), UiLength::Percent(198.0));
        assert_eq!(width_of(&joined("max(1%, 2%)", 100)), UiLength::Points(50.0));
        let zero = |k: usize| format!("calc({})", (0..k).map(|i| if i % 2 == 1 { "1%" } else { "0px" }).collect::<Vec<_>>().join(" + "));
        assert_eq!(width_of(&zero(99)), UiLength::Percent(49.0));
        assert_eq!(width_of(&zero(100)), UiLength::Points(50.0));
        // Chains Blink simplifies have no bound: pixels, percentages, min() of pixels, parentheses, products of numbers.
        assert_eq!(width_of(&joined("1px", 102)), UiLength::Points(102.0));
        assert_eq!(width_of(&joined("1%", 101)), UiLength::Percent(101.0));
        assert_eq!(width_of(&joined("min(1px, 2px)", 101)), UiLength::Points(101.0));
        assert_eq!(width_of(&joined("(1px)", 101)), UiLength::Points(101.0));
        assert_eq!(width_of(&format!("calc(1px{})", " * 1".repeat(101))), UiLength::Points(1.0));
        // Ten thousand and a million levels: dropped, on a stack of 1 MiB.
        for n in [10_000, 1_000_000] {
            let t = Instant::now();
            assert_eq!(width_of(&format!("calc({})", nest("(", "10px", ")", n))), UiLength::Points(50.0), "{n}");
            assert_eq!(width_of(&nest("calc(", "10px", ")", n)), UiLength::Points(50.0), "{n}");
            assert!(t.elapsed() < Duration::from_secs(30), "{n}: {:?}", t.elapsed());
        }
    });
}

/// The properties a deep value is tried in.
const DEEP_PROPERTIES: [&str; 26] = [
    "width", "margin", "padding", "inset", "top", "gap", "flex", "flex-basis", "font-size", "line-height", "letter-spacing",
    "border-radius", "border-width", "outline-offset", "transform", "translate", "filter", "box-shadow", "text-shadow",
    "background-position", "background-size", "grid-template-columns", "opacity", "z-index", "color", "background",
];

/// A deep value in the function a property takes it in (a transform's translate(), a filter's blur()…), else as it is.
fn wrapped_for(property: &str, value: &str) -> String {
    match property {
        "transform" => format!("translate({value})"),
        "filter" => format!("blur({value})"),
        "color" => format!("rgb({value}, 0, 0)"),
        "background" => format!("linear-gradient(red {value}, blue)"),
        "grid-template-columns" => format!("repeat(2, minmax({value}, 1fr))"),
        _ => value.to_string(),
    }
}

#[test]
fn deep_parentheses_in_any_property_compile_on_a_small_stack() {
    // Every property that reads math or functions, a value 100,000 deep (and a million in margins and widths), on a
    // thread of 1 MiB: dropped or read, never an overflow (the audit's C1 asks for the other recursive readers too).
    on_small_stack(|| {
        let deep = |open: &str, close: &str, n: usize| format!("{}10px{}", open.repeat(n), close.repeat(n));
        let mut values = Vec::new();
        for (open, close) in [("calc(", ")"), ("(", ")"), ("min(", ")"), ("max(1px, ", ")"), ("var(--x, ", ")")] {
            values.push(deep(open, close, 100_000));
        }
        let t = Instant::now();
        for value in &values {
            for property in DEEP_PROPERTIES {
                let wrapped = wrapped_for(property, value);
                compiled(format!(r#"<!DOCTYPE html><style>#a {{ {property}: {wrapped} }}</style><body><div id="a">x</div>"#));
            }
        }
        // Values that nest themselves: colours of colours, repeat() of repeat(), shadows; conditions of conditions.
        let n = 100_000;
        for (property, value) in [
            ("color", format!("{}red{}", "color-mix(in srgb, ".repeat(n), ", blue)".repeat(n))),
            ("color", format!("{}red{}", "rgb(from ".repeat(n), " r g b)".repeat(n))),
            ("color", format!("{}red{}", "light-dark(".repeat(n), ", blue)".repeat(n))),
            ("background-image", format!("linear-gradient({}red{}, blue)", "color-mix(in srgb, ".repeat(n), ", blue)".repeat(n))),
            ("grid-template-columns", format!("{}10px{}", "repeat(2, ".repeat(n), ")".repeat(n))),
            ("filter", format!("{}red{}", "drop-shadow(1px 1px ".repeat(n), ")".repeat(n))),
            ("transform", format!("{}1px{}", "translate(".repeat(n), ")".repeat(n))),
        ] {
            compiled(format!(r#"<!DOCTYPE html><style>#a {{ {property}: {value} }}</style><body><div id="a">x</div>"#));
        }
        for rule in ["@media", "@supports", "@container"] {
            let condition = format!("{}(width > 1px){}", "(".repeat(n), ")".repeat(n));
            let condition = if rule == "@supports" { condition.replace("width > 1px", "display: flex") } else { condition };
            compiled(format!(r#"<!DOCTYPE html><style>{rule} {condition} {{ #a {{ color: red }} }} {rule} {}x{} {{ #a {{ color: red }} }}</style><body><div id="a">x</div>"#, "not (".repeat(n), ")".repeat(n)));
        }
        for property in ["width", "margin"] {
            compiled(format!(r#"<!DOCTYPE html><body><div style="{property}: {}">x</div>"#, deep("calc(", ")", 1_000_000)));
        }
        assert!(t.elapsed() < Duration::from_secs(120), "{:?}", t.elapsed());
    });
}

#[test]
fn nested_colours_and_conditions_stop_at_their_depth() {
    use lilyframe_compiler::css_color::{try_parse, MAX_COLOR_DEPTH};
    use lilyframe_compiler::ui::UiLength;
    let max = MAX_COLOR_DEPTH;
    let conditions = lilyframe_compiler::cascade::MAX_CONDITION_DEPTH;
    assert_eq!((max, conditions), (100, 64));
    on_small_stack(move || {
        let named = |s: &str| if s == "red" { Some(0xFF0000FF) } else if s == "blue" { Some(0x0000FFFF) } else { None };
        let around = |open: &str, inner: &str, close: &str, n: usize| format!("{}{inner}{}", open.repeat(n), close.repeat(n));
        // A colour inside 99 others is read, inside 100 it is not: color-mix() and the relative syntax's origin.
        for (open, close) in [("color-mix(in srgb, ", ", blue)"), ("rgb(from ", " r g b)")] {
            assert!(try_parse(&around(open, "red", close, max - 1), &named).is_some(), "{open}");
            assert!(try_parse(&around(open, "red", close, max), &named).is_none(), "{open}");
        }
        // The deepest a colour can nest its parentheses is read: 99 colours round an rgb() whose channel's math is 100 deep.
        let deepest = |math: usize| {
            around("color-mix(in srgb, ", &format!("rgb(calc({}) 0 0)", around("(", "255", ")", math - 1)), ", red)", max - 1)
        };
        assert!(try_parse(&deepest(100), &named).is_some());
        assert!(try_parse(&deepest(101), &named).is_none());
        // Conditions: 64 parentheses read, 65 not; and a too deep one is false whatever `not` stands before it.
        let supports = |n: usize| lilyframe_compiler::cascade::supports(&around("(", "display: flex", ")", n));
        assert!(supports(conditions));
        assert!(!supports(conditions + 1));
        assert!(!lilyframe_compiler::cascade::supports(&format!("not {}", around("(", "display: nonsense", ")", conditions + 1))));
        let media = |query: String| {
            let p = compiled(format!(r#"<!DOCTYPE html><style>#a {{ width: 50px }} @media {query} {{ #a {{ width: 10px }} }}</style><body><div id="a">x</div>"#));
            p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("a")).expect("#a").style.width
        };
        assert_eq!(media(around("(", "min-width: 1px", ")", conditions)), UiLength::Points(10.0));
        assert_eq!(media(around("(", "min-width: 1px", ")", conditions + 1)), UiLength::Points(50.0));
        assert_eq!(media(format!("not all and {}", around("(", "max-width: 1px", ")", conditions + 1))), UiLength::Points(50.0));
        assert_eq!(media(format!("not all and {}", around("(", "max-width: 1px", ")", conditions))), UiLength::Points(10.0));
    });
}

#[test]
fn the_tree_handed_to_the_core_is_no_deeper_than_it_lays_out() {
    // The audit of 2026-11-25, D2: the compiled tree goes as deep as the parser (512); the NODE section the core is
    // handed is flattened to its LF_UI_MAX_DEPTH (read from its header), each node kept in its place and order.
    use lilyframe_compiler::record::{node_section, read_nodes, CORE_MAX_DEPTH};
    on_small_stack(|| {
        for n in [CORE_MAX_DEPTH - 10, CORE_MAX_DEPTH - 2, CORE_MAX_DEPTH, 200, 600, 100_000] {
            let p = compiled(format!("<!DOCTYPE html><body>{}deep{}<p>after</p>", "<div>".repeat(n), "</div>".repeat(n)));
            let root = p.root.expect("a root");
            let order = p.tree.descendants_and_self(root);
            let nodes = read_nodes(&node_section(&p.tree, root));
            assert_eq!(nodes.len(), order.len(), "{n}");
            let (mut depth, mut compiled_depth) = (vec![0usize; nodes.len()], vec![0usize; nodes.len()]);
            let place: std::collections::HashMap<_, _> = order.iter().enumerate().map(|(i, &id)| (id, i)).collect();
            for (i, (parent, _)) in nodes.iter().enumerate() {
                assert!(*parent < i as i32, "{n}: node {i} before its parent");
                depth[i] = if *parent < 0 { 1 } else { depth[*parent as usize] + 1 };
                assert!(depth[i] <= CORE_MAX_DEPTH, "{n}: node {i} at depth {}", depth[i]);
                let own = p.tree[order[i]].parent.and_then(|q| place.get(&q).copied());
                compiled_depth[i] = own.map_or(1, |q| compiled_depth[q] + 1);
                // Under the limit, the node's own parent; past it, beside the deepest.
                if compiled_depth[i] <= CORE_MAX_DEPTH {
                    assert_eq!(*parent, own.map_or(-1, |q| q as i32), "{n}: node {i}");
                } else {
                    assert_eq!(depth[i], CORE_MAX_DEPTH, "{n}: node {i}");
                }
            }
            let deepest = compiled_depth.iter().copied().max().unwrap_or(0);
            assert_eq!(depth.iter().copied().max().unwrap_or(0), deepest.min(CORE_MAX_DEPTH), "{n}");
        }
    });
}

#[test]
fn layer_names_stop_at_their_segments_on_a_small_stack() {
    // The audit of 2026-11-25, N1: each prefix of a layer's name is a layer, registered in a recursion (6 KB of `a.a.….a`
    // overflowed the stack). Now in a loop, and a name of more than 64 segments (its enclosing layers' counted) drops its
    // rule, its rules with it.
    use lilyframe_compiler::cascade::MAX_LAYER_SEGMENTS;
    use lilyframe_compiler::ui::UiLength;
    assert_eq!(MAX_LAYER_SEGMENTS, 64);
    on_small_stack(|| {
        let name = |n: usize| vec!["a"; n].join(".");
        let width = |css: String| {
            let p = compiled(format!(r#"<!DOCTYPE html><style>{css}</style><body><div id="a">x</div>"#));
            p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("a")).expect("#a").style.width
        };
        let ten = UiLength::Points(10.0);
        assert_eq!(width(format!("@layer {} {{ #a {{ width: 10px }} }}", name(64))), ten);
        assert_ne!(width(format!("@layer {} {{ #a {{ width: 10px }} }}", name(65))), ten);
        assert_eq!(width(format!("@layer {} {{ @layer {} {{ #a {{ width: 10px }} }} }}", name(32), name(32))), ten);
        assert_ne!(width(format!("@layer {} {{ @layer {} {{ #a {{ width: 10px }} }} }}", name(32), name(33))), ten);
        // Their order kept: the layer named later wins, a statement naming them first orders them.
        assert_eq!(width(format!("@layer {0}, b; @layer b {{ #a {{ width: 20px }} }} @layer {0} {{ #a {{ width: 10px }} }}", name(64))), UiLength::Points(20.0));
        assert_eq!(width(format!("@layer b, {0}; @layer {0} {{ #a {{ width: 10px }} }} @layer b {{ #a {{ width: 20px }} }}", name(64))), ten);
        // A hundred thousand segments, as a block and as a statement: dropped, at once.
        let t = Instant::now();
        assert_ne!(width(format!("@layer {}; @layer {} {{ #a {{ width: 10px }} }}", name(100_000), name(100_000))), ten);
        assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
    });
}

#[test]
fn variables_expand_once_and_stop_at_blinks_two_mebibytes() {
    // The audit of 2026-11-25, N2: variables that double at each level expanded 2^n times (811 bytes of CSS: 9.8 s,
    // 516 MB). Each custom property is now expanded once at each depth, and a value longer than Blink's
    // kMaxVariableBytes (2 MiB) once substituted is invalid at computed-value time (its ::before has no content).
    use lilyframe_compiler::compiler::MAX_VARIABLE_BYTES;
    assert_eq!(MAX_VARIABLE_BYTES, 2 << 20);
    on_small_stack(|| {
        // The variables on the element (its ::before inherits them), the content on its ::before.
        let before = |css: String| {
            let (vars, content) = css.rsplit_once("content:").expect("a content");
            let p = compiled(format!(r#"<!DOCTYPE html><style>#a {{ {vars} }} #a::before {{ content:{content} }}</style><body><div id="a">x</div>"#));
            p.tree.nodes.iter().filter_map(|n| n.text.as_deref()).find(|t| *t != "x").map(str::len)
        };
        let doubling = |leaf: &str, levels: usize| {
            let mut css = format!("--v0: {leaf}; ");
            for k in 1..=levels {
                css.push_str(&format!("--v{k}: var(--v{0}) var(--v{0}); ", k - 1));
            }
            css
        };
        let t = Instant::now();
        // 2^30 copies: past 2 MiB, refused as soon as it is; 2^18 copies, a quarter of it, kept (an empty custom property
        // is none here: a chain of them stops at its first).
        assert_eq!(before(format!("{} content: 'ok' var(--v30)", doubling("'a'", 30))), None);
        assert_eq!(before(format!("{} content: 'ok' var(--v18)", doubling("'a'", 18))), Some(2 + (1 << 18)));
        assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
        // Exactly 2 MiB once substituted: kept; one byte more: not.
        let string = |n: usize| format!("--s: '{}'; content: var(--s)", "x".repeat(n - 2));
        assert_eq!(before(string(MAX_VARIABLE_BYTES)), Some(MAX_VARIABLE_BYTES - 2));
        assert_eq!(before(string(MAX_VARIABLE_BYTES + 1)), None);
    });
}

#[test]
fn layers_are_kept_by_segment_and_an_empty_segment_drops_the_rule() {
    // The audit of 2026-11-25, N1-bis: each prefix of a name kept whole as a key cost 50 to 70 times the name (64
    // segments of 64 KB: 285 MB). Layers are now found by their parent and their segment. A name with an empty segment
    // is none: Edge 158 drops `@layer a..b` and `@layer .c` (probed), as here.
    use lilyframe_compiler::ui::UiLength;
    on_small_stack(|| {
        let width = |css: String| {
            let p = compiled(format!(r#"<!DOCTYPE html><style>{css}</style><body><div id="a">x</div>"#));
            p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("a")).expect("#a").style.width
        };
        let ten = UiLength::Points(10.0);
        assert_ne!(width("@layer a..b { #a { width: 10px } }".into()), ten);
        assert_ne!(width("@layer .c { #a { width: 10px } }".into()), ten);
        // White space around a dot: no layer name either (Blink's ConsumeCascadeLayerName).
        assert_ne!(width("@layer a. b { #a { width: 10px } }".into()), ten);
        assert_ne!(width("@layer a .b { #a { width: 10px } }".into()), ten);
        assert_eq!(width("@layer d.e { #a { width: 10px } }".into()), ten);
        let long = vec!["a".repeat(64 << 10); 64].join(".");
        let t = Instant::now();
        assert_eq!(width(format!("@layer {long}; @layer {long} {{ #a {{ width: 10px }} }}")), ten);
        assert!(t.elapsed() < Duration::from_secs(10), "{:?}", t.elapsed());
    });
}

#[test]
fn a_colours_prescan_and_its_channels_math_are_each_bounded_on_their_own() {
    // The audit of 2026-11-25, N7 (mutants M4, M6, M7 survived): each bound its own test, not masked by another. The
    // pre-scan: a million nested color-mix() refused at once (without it, each of 100 levels read the 26 MB again). A
    // channel's math, in one colour (its parentheses far under the pre-scan's 200): calc( and 99 parentheses read, 100
    // not; a chain of 99 terms with an origin's channel read, 100 not (Edge 158, probed). The C# test of the same name.
    use lilyframe_compiler::css_color::try_parse;
    on_small_stack(|| {
        let named = |s: &str| if s == "red" { Some(0xFF0000FF) } else { None };
        let around = |open: &str, inner: &str, close: &str, n: usize| format!("{}{inner}{}", open.repeat(n), close.repeat(n));
        let t = Instant::now();
        assert!(try_parse(&around("color-mix(in srgb, ", "red", ", red)", 1_000_000), &named).is_none());
        assert!(t.elapsed() < Duration::from_secs(2), "{:?}", t.elapsed());
        let channel = |parens: usize| format!("rgb(calc({}) 0 0)", around("(", "10", ")", parens));
        assert!(try_parse(&channel(99), &named).is_some());
        assert!(try_parse(&channel(100), &named).is_none());
        let chain = |terms: usize| format!("rgb(from red r g calc(b{}))", " + 1".repeat(terms - 1));
        assert!(try_parse(&chain(99), &named).is_some());
        assert!(try_parse(&chain(100), &named).is_none());
    });
}

#[test]
fn a_resize_restyling_many_deep_elements_orders_them_in_one_walk() {
    // The audit of 2026-11-25, N7 (mutant M9 survived) and D4: a resize restyling 50,000 elements 500 deep ordered them
    // by each one's path from the top (500 steps each, then a sort of those paths); one walk of the document orders them
    // now. Each span is rebuilt alone (cheap), so the order is most of the resize: no slower than 1.5 times the compile
    // (about 0.7 with one walk, 2.2 by the paths).
    let mut html = String::from("<!DOCTYPE html><style>@media (max-width: 500px) { span { color: red } }</style><body>");
    html.push_str(&"<div>".repeat(500));
    html.push_str(&"<span>x</span>".repeat(50_000));
    let t = Instant::now();
    let mut p = compiled(html);
    let compile = t.elapsed();
    let t = Instant::now();
    p.resize(400.0, 600.0);
    let resize = t.elapsed();
    assert!(resize * 2 < compile * 3, "resized in {resize:?}, compiled in {compile:?}");
}

/// A tree as compared, from its root: each node's name, text, style, text style and children (tests/changing_boxes.rs).
fn shape(p: &CompiledPage) -> String {
    let mut out = String::new();
    let mut stack = vec![(p.root.unwrap(), 0usize)];
    while let Some((n, depth)) = stack.pop() {
        let node = &p.tree[n];
        let text_style = if node.text.is_some() { format!("{:?}", node.text_style) } else { String::new() };
        out += &format!("{}{:?}|{:?}|{:?}|{}\n", " ".repeat(depth), node.name, node.text, *node.style, text_style);
        for &c in node.children.iter().rev() {
            stack.push((c, depth + 1));
        }
    }
    out
}

#[test]
fn nested_math_rows_compile_in_a_time_linear_in_them() {
    // The audit's counter-check of 2026-11-25, N5: 2,000 nested mrow compiled in 9.7 s. Each row asked whether each of
    // its children was space-like and what its embellished operator was, each question walking again all that was below:
    // cubic in the 510 rows the parser nests, times the rows it puts beside the deepest. Each element's answer is kept
    // now: 2,000 rows compile about as fast as 2,000 divs (1.3 times; 100 times before). The C# test of the same name.
    let rows = format!("<!DOCTYPE html><body><math>{}<mi>x</mi>{}</math>", "<mrow>".repeat(2000), "</mrow>".repeat(2000));
    let divs = format!("<!DOCTYPE html><body>{}x{}", "<div>".repeat(2000), "</div>".repeat(2000));
    let (math, div) = on_small_stack(move || {
        let t = Instant::now();
        compiled(rows);
        let math = t.elapsed();
        let t = Instant::now();
        compiled(divs);
        (math, t.elapsed())
    });
    assert!(math < div * 10 + Duration::from_millis(200), "rows in {math:?}, divs in {div:?}");
}

#[test]
fn nested_lists_compile_in_a_time_linear_in_them() {
    // N5: 10,000 nested lists compiled in 9.5 s and held 508 MB. Each element walked up to each list's counter to know
    // which were still in scope (256 counters, 512 levels), and each place noted its own copy of the 256. The elements
    // around one are found once now, and a place shares with the one noted before it what did not change: 10,000 lists
    // compile in under four times the time of 10,000 pairs of divs (1.8 times; 5.6 before), 170 MB. The C# test of the
    // same name.
    let lists = format!("<!DOCTYPE html><body>{}x{}", "<ul><li>".repeat(10_000), "</li></ul>".repeat(10_000));
    let divs = format!("<!DOCTYPE html><body>{}x{}", "<div><div>".repeat(10_000), "</div></div>".repeat(10_000));
    // The fastest of three compiles of each, one of each in turn: the other tests run beside this one, and finish.
    let (list, div) = on_small_stack(move || {
        let time = |html: &str| {
            let t = Instant::now();
            compiled(html.to_string());
            t.elapsed()
        };
        let (mut list, mut div) = (Duration::MAX, Duration::MAX);
        for _ in 0..3 {
            list = list.min(time(&lists));
            div = div.min(time(&divs));
        }
        (list, div)
    });
    assert!(list < div * 4, "lists in {list:?}, divs in {div:?}");
}

#[test]
fn what_a_resize_builds_again_starts_from_the_counters_and_rows_of_its_place() {
    // N5's notes, read back: what a resize builds again starts from the counters noted at its place (each sharing with
    // the one before it what did not change, read through at most 16 notes), and the rows' kept answers (what their
    // embellished operator is, whether they are space-like) are what a page compiled at that width finds. Restyled at
    // 400 px, the tree is the one compiled at 400 px: 40 items of lists in lists, each showing all its counters, some
    // setting or resetting one of their own; and rows built again (the math restyled), a child of one gone. A resize that
    // builds that child alone again leaves its row's spaces as they were, with or without what is kept: a gap of its own.
    // The C# test of the same name.
    let mut html = String::from(
        "<!DOCTYPE html><style>li::before { content: counters(list-item, '.') ' ' counter(x) ' ' } .s { counter-set: x 7 } \
         .r { counter-reset: x 3 } @media (max-width: 500px) { li { padding-left: 1px } math { color: #c00 } .h { display: none } }</style><body><ol>",
    );
    for i in 0..40 {
        let class = if i % 3 == 0 { "s" } else { "" };
        html += &format!("<li class={class}>a<ol start={i}><li>b</li><li class=r>c<ol><li>d</li></ol></li></ol></li>");
    }
    html += "</ol><math><mrow><mrow><mo>+</mo><mi class=h>z</mi></mrow><mi>w</mi></mrow></math>";
    let at = |width: f64| {
        compile(&html, CompileOptions { viewport_width: width, viewport_height: 600.0, best_effort: true, states: true, ..CompileOptions::default() })
    };
    let mut p = at(800.0);
    p.set_restructures(true);
    for width in [400.0, 800.0, 400.0] {
        p.resize(width, 600.0);
        let (got, want) = (shape(&p), shape(&at(width)));
        let differs = got.lines().zip(want.lines()).position(|(a, b)| a != b);
        assert!(differs.is_none() && got.lines().count() == want.lines().count(), "at {width}, line {differs:?}: {:?} for {:?}", differs.map(|i| got.lines().nth(i).unwrap().chars().take(300).collect::<String>()), differs.map(|i| want.lines().nth(i).unwrap().chars().take(300).collect::<String>()));
    }
}

#[test]
fn a_documents_var_substitutions_stop_at_their_budget() {
    // The audit's counter-check of 2026-11-25, E-2: N2 bounded what one value expands to, not how often. A string of
    // 1 MiB read by 1,000 sibling divs (12.6 KB of page) took 22 s here, 53 s in C#, each use expanding it again. A
    // compilation (or a restyling pass) substitutes MAX_SUBSTITUTED_BYTES in all; past it a var() is invalid at
    // computed-value time: #first, before them, is 10 px wide, #last, after them, as wide as if it had no width. The
    // C# test of the same name.
    use lilyframe_compiler::compiler::MAX_SUBSTITUTED_BYTES;
    use lilyframe_compiler::ui::UiLength;
    assert_eq!(MAX_SUBSTITUTED_BYTES, 8 << 20);
    on_small_stack(|| {
        let big = format!("'{}'", "a".repeat((1 << 20) - 2));
        let html = format!(
            "<!DOCTYPE html><style>body {{ --big: {big}; --w: 10px }} #first, #last {{ width: var(--w) }} .d {{ margin-left: var(--big) }}</style><body><div id=first>x</div>{}<div id=last>x</div>",
            "<div class=d></div>".repeat(1000)
        );
        let t = Instant::now();
        let p = compiled(html);
        let took = t.elapsed();
        let width = |id: &str| p.tree.nodes.iter().find(|n| n.name.as_deref() == Some(id)).expect(id).style.width;
        assert_eq!(width("first"), UiLength::Points(10.0));
        assert_ne!(width("last"), UiLength::Points(10.0));
        assert!(took < Duration::from_secs(8), "{took:?}");
    });
}

/// Variables doubling at each level from one letter: `--v19` is 1 MiB, `--v21` 4 MiB.
fn doubling(levels: usize) -> String {
    let mut css = String::from("--v0: a;");
    for k in 1..=levels {
        css += &format!(" --v{k}: var(--v{}) var(--v{});", k - 1, k - 1);
    }
    css
}

#[test]
fn refused_and_shorthand_expansions_count_in_the_budget() {
    // The audit of 2026-11-25, E-2-bis: only what a substitution gave back was counted. --v21 (4 MiB, past
    // MAX_VARIABLE_BYTES) was expanded in full at each use and refused, counting nothing: 13.5 s on 1,000 siblings (9.1 s
    // in C#); border: var(--v19) on 1,000 parsed 64 MiB of garbage, 12.2 s. Every level's bytes count now, refused ones
    // too, toward 8 MiB a pass. The C# test of the same name.
    on_small_stack(|| {
        for (property, levels) in [("margin-left", 21), ("border", 19)] {
            let html = format!(
                "<!DOCTYPE html><style>body {{ {} }} .d {{ {property}: var(--v{levels}) }}</style><body>{}",
                doubling(21),
                "<div class=d></div>".repeat(1000)
            );
            let t = Instant::now();
            let p = compiled(html);
            let took = t.elapsed();
            assert!(p.tree.nodes.len() > 1000);
            assert!(took < Duration::from_secs(2), "{property}: {took:?}");
        }
    });
}

#[test]
fn each_pass_has_its_own_substitution_budget() {
    // E-2-bis, the audit's mutant W5: a pass that kept the total of the pass before ran out where a fresh compilation
    // does not. Ten elements substituting a 300 KB value each (600 KB counted: its own level and the declaration's),
    // about 6 MB a pass, then #last's var(--w): five passes in a row, each restyling them all, give it its 10 px. The C#
    // test of the same name.
    use lilyframe_compiler::ui::UiLength;
    on_small_stack(|| {
        let big = format!("'{}'", "a".repeat(300_000));
        let html = format!(
            "<!DOCTYPE html><style>:root {{ --big: {big}; --w: 10px }} .d {{ margin-left: var(--big) }} #last {{ width: var(--w) }} @media (max-width: 600px) {{ .d, #last {{ color: red }} }}</style><body>{}<div id=last>x</div>",
            "<div class=d></div>".repeat(10)
        );
        let mut p = compiled(html);
        let width = |p: &CompiledPage| p.tree.nodes.iter().find(|n| n.name.as_deref() == Some("last")).unwrap().style.width;
        assert_eq!(width(&p), UiLength::Points(10.0));
        for w in [500.0, 800.0, 500.0, 800.0] {
            p.resize(w, 600.0);
            assert_eq!(width(&p), UiLength::Points(10.0), "at {w}");
        }
    });
}

#[test]
fn a_state_or_a_width_past_the_cores_depth_hides_what_flattening_put_beside_it_or_refuses() {
    // The audit's counter-check of 2026-11-25, M-1: N6 held at load only. A :hover or a width giving display: none to an
    // element past the core's depth patched it alone, what flattening put beside it still drawn; and one giving it an
    // effect flattening loses (opacity: 0) was not refused. Now a delta carries what flattening put beside the patched
    // element, hidden with it, and such an effect refuses the page's states. The C# test of the same name.
    use lilyframe_compiler::states::state_sections;
    let page = |style: &str| {
        let mut html = format!("<!DOCTYPE html><style>#x:hover {{ {style} }} @media (max-width: 300px) {{ #x {{ {style} }} }}</style><body>");
        for k in 1..=200 {
            html.push_str(if k == 150 { "<div id=x>" } else { "<div>" });
        }
        html.push_str("SECRET");
        html.push_str(&"</div>".repeat(200));
        compiled(html)
    };
    let count = |delta: &[u8]| i32::from_le_bytes(delta[0..4].try_into().unwrap());
    let mut p = page("display: none");
    let root = p.root.unwrap();
    let x = p.tree.descendants_and_self(root).iter().position(|&n| p.tree[n].name.as_deref() == Some("x")).unwrap();
    let s = state_sections(&mut p, root, 800.0, 600.0);
    assert!(s.refusal.is_none(), "{:?}", s.refusal);
    assert!(s.hover[x] >= 0);
    assert!(count(&s.deltas[s.hover[x] as usize]) > 1, "the hover patched #x alone");
    assert!(s.media.iter().any(|(_, _, d)| count(d) > 1), "the width patched #x alone");
    let mut p = page("opacity: 0");
    let root = p.root.unwrap();
    assert!(state_sections(&mut p, root, 800.0, 600.0).refusal.is_some_and(|why| why.contains("opacity")));
    // An effect flattening keeps (a colour) is no refusal.
    let mut p = page("color: red");
    let root = p.root.unwrap();
    assert!(state_sections(&mut p, root, 800.0, 600.0).refusal.is_none());
}
