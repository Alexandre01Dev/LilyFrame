//! CSS nesting's `&` copies the parent's selectors: whatever the style sheet, the selector text its rules hold stays
//! within the sheet's budget (perf-froglight's 353 bytes reached
//! 507 MB before the bound). Run with `-rss_limit_mb=512`: an expansion past the budget is then a crash, not a slowdown.

#![no_main]

use libfuzzer_sys::fuzz_target;
use lilyframe_compiler::css_parser::{parse_stylesheet, Rule, NESTING_BUDGET_BASE, NESTING_BUDGET_PER_BYTE};

fn check(rules: &[Rule], total: &mut usize) {
    for rule in rules {
        match rule {
            Rule::Style { selectors, .. } => {
                // A top-level list is the sheet's own text (`&` as `:root`), so only the budget bounds it.
                *total += selectors.len();
            }
            Rule::Block { rules, .. } => check(rules, total),
            _ => {}
        }
    }
}

fuzz_target!(|data: &[u8]| {
    let Ok(css) = std::str::from_utf8(data) else { return };
    let sheet = parse_stylesheet(css);
    let mut total = 0;
    check(&sheet.rules, &mut total);
    assert!(total <= NESTING_BUDGET_BASE + css.len() * NESTING_BUDGET_PER_BYTE, "{total} bytes of selectors");
});
