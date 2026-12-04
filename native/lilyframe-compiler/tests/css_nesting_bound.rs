//! CSS nesting copies the parent rule's selectors into each `&` of a nested rule's selectors, and the compiler writes
//! the result out as text. A few `&` on each of a few levels multiply the length level by level: perf-froglight saw
//! 353 bytes of style sheet allocate 507 MB in `css_parser::replace_ampersand`. These are its regression tests (rule 6b):
//! a nested list longer than `MAX_NESTED_SELECTOR_LEN` drops its rule, and all the selector text a sheet produces stays
//! within its budget (`NESTING_BUDGET_BASE` plus `NESTING_BUDGET_PER_BYTE` per byte of the sheet).

use std::time::{Duration, Instant};

use lilyframe_compiler::css_parser::{
    parse_stylesheet, Rule, MAX_NESTED_SELECTOR_LEN, NESTING_BUDGET_BASE, NESTING_BUDGET_PER_BYTE,
};

/// The bytes of every selector list the sheet's rules hold, nested blocks included.
fn selector_bytes(rules: &[Rule]) -> usize {
    rules
        .iter()
        .map(|rule| match rule {
            Rule::Style { selectors, .. } => selectors.len(),
            Rule::Block { rules, .. } => selector_bytes(rules),
            _ => 0,
        })
        .sum()
}

fn style_selectors(rules: &[Rule]) -> Vec<&str> {
    rules
        .iter()
        .filter_map(|rule| match rule {
            Rule::Style { selectors, .. } => Some(selectors.as_str()),
            _ => None,
        })
        .collect()
}

fn budget(css: &str) -> usize {
    NESTING_BUDGET_BASE + css.len() * NESTING_BUDGET_PER_BYTE
}

/// `.a` with `levels` rules nested in it, each with the selector `&` written `ampersands` times, the deepest declaring
/// a colour.
fn tower(levels: usize, ampersands: usize) -> String {
    let level = format!("{}{{", "&".repeat(ampersands));
    format!(".a{{{}color:red{}}}", level.repeat(levels), "}".repeat(levels))
}

/// Parsed on a thread of its own, with a deadline: the unbounded expansion would take minutes and gigabytes.
fn parse_within(css: String, limit: Duration) -> Vec<Rule> {
    let start = Instant::now();
    let rules = std::thread::spawn(move || parse_stylesheet(&css).rules).join().expect("the parser panicked");
    assert!(start.elapsed() < limit, "parsing took {:?}", start.elapsed());
    rules
}

#[test]
fn ampersands_on_a_few_levels_no_longer_multiply_without_end() {
    // 10 levels of 8 `&`: the deepest list would be ".a" 8^10 times, 2 GiB, in 113 bytes of CSS.
    let css = tower(10, 8);
    assert!(css.len() <= 353, "{}", css.len());
    let rules = parse_within(css.clone(), Duration::from_secs(10));
    assert!(selector_bytes(&rules) <= budget(&css));
    // The levels whose list fits are kept as written: level k is ".a" 8^k times. 2 * 8^5 is exactly the bound; 2 * 8^6
    // is past it, so that rule is dropped with everything nested in it (the colour among them).
    let lengths: Vec<usize> = style_selectors(&rules).iter().map(|s| s.len()).collect();
    assert_eq!(lengths, [2, 16, 128, 1024, 8192, 65536]);
    assert_eq!(MAX_NESTED_SELECTOR_LEN, 65536);
    assert!(style_selectors(&rules).iter().all(|s| s.bytes().all(|b| b == b'.' || b == b'a')));
    assert!(!rules.iter().any(|r| matches!(r, Rule::Style { declarations, .. } if !declarations.is_empty())));
}

#[test]
fn a_list_one_byte_past_the_bound_drops_its_rule_and_one_at_it_is_kept() {
    // One level of `&` repeated to reach the bound exactly with a 4-byte parent, then one byte more.
    let at = MAX_NESTED_SELECTOR_LEN / 4;
    let kept = parse_within(format!(".abc{{{}{{x:y}}}}", "&".repeat(at)), Duration::from_secs(10));
    assert_eq!(style_selectors(&kept).iter().map(|s| s.len()).collect::<Vec<_>>(), [4, MAX_NESTED_SELECTOR_LEN]);
    let dropped = parse_within(format!(".abc{{{}b{{x:y}}}}", "&".repeat(at)), Duration::from_secs(10));
    assert_eq!(style_selectors(&dropped), [".abc"]);
}

#[test]
fn copies_of_a_long_list_between_runs_of_declarations_stay_within_the_budget() {
    // A 20,000-byte list (".a" 5^4 * 16 times), then 2,000 runs of declarations split by nested `b` rules: each run is a
    // rule with its own copy of the list, and each `b` one more, 80 MB in all without the budget.
    let runs = "x:y;b{}".repeat(2000);
    let css = format!(".a{{{}{}{{{runs}{}", "&&&&&{".repeat(4), "&".repeat(16), "}".repeat(6));
    let rules = parse_within(css.clone(), Duration::from_secs(20));
    let total = selector_bytes(&rules);
    assert!(total <= budget(&css), "{total} > {}", budget(&css));
    // The first runs, while the budget lasts, are kept as they were.
    let long: Vec<&str> = style_selectors(&rules).into_iter().filter(|s| s.len() == 2 * 5usize.pow(4) * 16).collect();
    assert!(long.len() >= 32, "{}", long.len());
    assert!(long.len() < 2000);
}

#[test]
fn ordinary_nesting_is_unchanged() {
    let rules = parse_within(
        ".a, .b { &+& { c: d } .e & { f: g } [data-x='&'] { h: i } &[title=\"a&b\"] { j: k } }".to_string(),
        Duration::from_secs(5),
    );
    assert_eq!(
        style_selectors(&rules),
        [
            ".a, .b",
            ":is(.a, .b)+:is(.a, .b)",
            ".e :is(.a, .b)",
            // A `&` only inside an attribute value is not one, but the selector is kept as written, not put under its
            // parent: what the parser did before the bound, kept as it is (a separate fix).
            "[data-x='&']",
            ":is(.a, .b)[title=\"a&b\"]",
        ]
    );
}

#[test]
fn the_budget_is_not_reached_by_a_large_ordinary_sheet() {
    // 20,000 rules with nesting two levels deep, as a framework's output: every rule kept.
    let mut css = String::new();
    for n in 0..20_000 {
        css.push_str(&format!(".c{n} {{ a: b; &:hover {{ c: d; & .e {{ f: g }} }} }}\n"));
    }
    let rules = parse_within(css, Duration::from_secs(20));
    assert_eq!(style_selectors(&rules).len(), 60_000);
}

/// perf-froglight's fuzz artifacts (`cascade_cache` target, on main 2829c8fd): 4 out-of-memory, 1 time-out, 2 slow
/// units. `oom-2a8c2bf1…` is the 353-byte sheet that asked for one allocation of 507 MB. Each is five parts split on NUL
/// (a sheet, a body, two style attributes, a second sheet), replayed as the target does: parsed, then cascaded for the
/// first 64 elements of the body, within the sheet's budget and a few seconds.
#[test]
fn the_fuzzers_artifacts_parse_and_cascade_within_bounds() {
    use lilyframe_compiler::cascade::{Cascade, Media, Origin};
    use lilyframe_compiler::html;

    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/css_nesting");
    let mut names: Vec<_> = std::fs::read_dir(&folder).unwrap().map(|e| e.unwrap().file_name()).collect();
    names.sort();
    assert_eq!(names.len(), 7);
    for name in names {
        let data = std::fs::read(folder.join(&name)).unwrap();
        let name = name.to_string_lossy().into_owned();
        if name.starts_with("oom-2a8c2bf1") {
            assert_eq!(data.len(), 353);
        }
        let Ok(text) = String::from_utf8(data) else { continue };
        let mut parts = text.split('\0');
        let css = parts.next().unwrap_or("").to_string();
        let body = parts.next().unwrap_or("").to_string();
        let first = parts.next().unwrap_or("").to_string();
        let more = parts.nth(1).unwrap_or("").to_string();
        for sheet in [&css, &more] {
            let rules = parse_within(sheet.clone(), Duration::from_secs(5));
            assert!(selector_bytes(&rules) <= budget(sheet), "{name}: {} bytes of selectors", selector_bytes(&rules));
        }
        let start = Instant::now();
        let media = Media { width: 800.0, height: 600.0, dark: false, scripting: true };
        let dom = html::parse_with(&format!("<!doctype html><html><head></head><body>{body}</body></html>"), false, true);
        let mut cascade = Cascade::new(media, None);
        cascade.add(&css, Origin::Author, "sheet", None, None);
        cascade.add(&more, Origin::Author, "more", None, None);
        let inline = if first.is_empty() { None } else { Some(first.as_str()) };
        for e in (0..dom.nodes.len()).filter(|&e| !dom.nodes[e].tag.starts_with('#')).take(64) {
            let _ = cascade.cascade(&dom, e, inline, &mut Vec::new());
        }
        assert!(start.elapsed() < Duration::from_secs(10), "{name}: the cascade took {:?}", start.elapsed());
    }
}
