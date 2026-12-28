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

/// What a style of its own that changes costs an element masked by an eased gradient, as animejs.com writes them: a stop
/// for each step of the curve, each a calculation of a variable.
#[test]
#[ignore = "a measure"]
fn what_a_changed_style_costs_under_an_eased_mask() {
    const BOXES: usize = 40;
    let stops: Vec<String> = (0..=20).map(|i| format!("rgba(0, 0, 0, {:.3}) calc(var(--from) + {} * (var(--to) - var(--from)))", (i as f64 / 20.0).powi(2), i as f64 / 20.0)).collect();
    let html = format!(
        "<!doctype html><style>.m {{ --from: 10%; --to: 90%; mask-image: linear-gradient(to right, {}); background: linear-gradient(90deg, {}) }}</style><body>{}",
        stops.join(", "),
        stops.join(", "),
        "<div class=m>text</div>".repeat(BOXES)
    );
    let mut p = compile(&html, CompileOptions { viewport_width: 800.0, viewport_height: 600.0, states: true, best_effort: true, keep_compilation: true, ..Default::default() });
    p.set_restructures(true);
    let boxes: Vec<_> = p.dom.descendants_and_self(DOCUMENT).into_iter().filter(|&e| p.dom[e].attr("class") == Some("m")).collect();
    let mut times = Vec::new();
    for turn in 0..40 {
        let mut changes = DomChanges::default();
        for &e in &boxes {
            let before = p.dom[e].attr("style").map(str::to_string);
            p.dom[e].set_attr("style", format!("opacity: {}", f64::from(turn) / 100.0));
            changes.attributes.insert(e);
            changes.previous.insert(e, vec![("style".to_string(), before)]);
        }
        let started = std::time::Instant::now();
        let done = p.restructure(&changes).expect("in place");
        times.push(started.elapsed().as_secs_f64() * 1e6);
        assert!(done.restyled >= BOXES, "{}", done.restyled);
    }
    times.sort_by(f64::total_cmp);
    println!("an eased mask: {:.0} us, {:.1} us a box", times[times.len() / 2], times[times.len() / 2] / BOXES as f64);
}
