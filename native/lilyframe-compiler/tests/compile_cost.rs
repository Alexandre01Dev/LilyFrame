//! How long pages take to compile, by what is in them, and to compile again for a change of a style sheet. Off by default:
//! `cargo test --release --test compile_cost -- --ignored --nocapture`.

use lilyframe_compiler::compiler::{compile, CompileOptions, DomChanges};
use lilyframe_compiler::html::DOCUMENT;

fn options() -> CompileOptions {
    CompileOptions { viewport_width: 800.0, viewport_height: 600.0, states: true, best_effort: true, keep_compilation: true, ..Default::default() }
}

fn median(mut times: Vec<f64>) -> f64 {
    times.sort_by(f64::total_cmp);
    times[times.len() / 2]
}

#[test]
#[ignore = "a measure"]
fn what_a_page_costs() {
    let rules: String = (0..400).map(|k| format!(".k{k} td {{ padding: {}px; color: rgb({k}, 0, 0) }} .k{k}:hover b {{ color: blue }}", k % 9)).collect();
    let rules = format!("<style id=s></style><style>{rules} table {{ border-collapse: collapse }} .a {{ font-weight: bold; transition: color 1s }}</style>");
    let row = |k: usize| format!("<tr class='r k{}'><td class=a>name {k}</td><td><b>x</b> text</td><td><a href=#>go</a></td></tr>", k % 40);
    let table = format!("<table>{}</table>", (0..900).map(row).collect::<String>());
    let boxes = format!("<div>{}</div>", "<div class=p-x>text</div>".repeat(300));
    let styled: String = (0..2500).map(|k| format!("<div style='margin: {}px; color: rgb({}, 9, 9); border: 1px solid'>t</div>", k % 7, k % 250)).collect();
    let controls = "<input><select><option>a<option>b</select><button>b</button><textarea></textarea>".repeat(400);
    let mut said = Vec::new();
    for (name, body) in [("table", table.clone()), ("styled boxes", styled), ("controls", controls), ("whole", format!("{table}{boxes}"))] {
        let html = format!("<!doctype html>{rules}<body>{body}");
        let times = (0..15).map(|_| {
            let started = std::time::Instant::now();
            let page = compile(&html, options());
            let time = started.elapsed().as_secs_f64() * 1e3;
            assert!(page.tree.nodes.len() > 1000);
            time
        });
        said.push(format!("{name} {:.3} ms", median(times.collect())));
        if name == "whole" {
            let mut p = compile(&html, options());
            p.set_restructures(true);
            let sheet = p.dom.find_by_id(DOCUMENT, "s").expect("its style sheet");
            let times = (0..60).map(|k| {
                p.dom[sheet].text = Some(format!(".p-x {{ color: rgb({k}, 0, 0) }}"));
                let changes = DomChanges { sheets: true, ..DomChanges::default() };
                let started = std::time::Instant::now();
                p.restructure(&changes).expect("in place");
                started.elapsed().as_secs_f64() * 1e3
            });
            said.push(format!("a rule {:.3} ms", median(times.collect())));
        }
    }
    println!("MEASURE {}", said.join(", "));
}
