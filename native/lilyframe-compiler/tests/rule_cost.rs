//! What a rule that changes costs for the boxes it reaches: 300 alike, as the control page's table of properties counts.

use lilyframe_compiler::compiler::{compile, CompileOptions, DomChanges};
use lilyframe_compiler::html::DOCUMENT;

/// `cargo test --release --test rule_cost -- --ignored --nocapture`.
#[test]
#[ignore = "a measure"]
fn what_a_changed_rule_costs() {
    const BOXES: usize = 300;
    let html = format!("<!doctype html><style id=s></style><style>p:hover {{ color: red }}</style><body><div>{}</div>", "<div class=p-x>text</div>".repeat(BOXES));
    for (name, rule) in [("a custom property", "--y"), ("a colour", "color"), ("a width", "width"), ("a transition", "transition: --a 1s; --y")] {
        let mut p = compile(&html, CompileOptions { viewport_width: 800.0, viewport_height: 600.0, states: true, best_effort: true, keep_compilation: true, ..Default::default() });
        p.set_restructures(true);
        let sheet = p.dom.find_by_id(DOCUMENT, "s").expect("its style sheet");
        let mut times = Vec::new();
        for turn in 0..60 {
            let value = match name {
                "a colour" => format!("rgb({turn}, 0, 0)"),
                "a width" => format!("{turn}px"),
                _ => turn.to_string(),
            };
            p.dom[sheet].text = Some(format!(".p-x {{ {rule}: {value} }}"));
            let changes = DomChanges { sheets: true, ..DomChanges::default() };
            let started = std::time::Instant::now();
            let done = p.restructure(&changes).expect("in place");
            times.push(started.elapsed().as_secs_f64() * 1e6);
            assert!(done.restyled >= BOXES, "{name}: {}", done.restyled);
        }
        times.sort_by(f64::total_cmp);
        println!("{name}: {:.0} us, {:.1} us a box", times[times.len() / 2], times[times.len() / 2] / BOXES as f64);
    }
}
