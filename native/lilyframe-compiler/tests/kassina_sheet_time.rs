//! Kassina's maquette sheet (about 1 MB of CSS, its keyframes and its variables) compiled with a page of its classes:
//! how long it takes. Run with KASSINA_SHEET=<maquette.css>, in release (`--release -- --ignored --nocapture`).
use lilyframe_compiler::compiler::{compile, CompileOptions};

#[test]
#[ignore]
fn kassina_sheet_compiles_quickly() {
    let Some(path) = std::env::var_os("KASSINA_SHEET") else { return };
    let sheet = std::fs::read_to_string(path).unwrap();
    // A page of its classes: the first 1,500 distinct ones, each on an element of its own, nested ten deep.
    let mut classes: Vec<String> = Vec::new();
    for part in sheet.split('.').skip(1) {
        let name: String = part.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
        if name.len() > 1 && name.starts_with(|c: char| c.is_ascii_alphabetic()) && !classes.contains(&name) {
            classes.push(name);
            if classes.len() == 1500 {
                break;
            }
        }
    }
    let mut body = String::new();
    for chunk in classes.chunks(10) {
        for c in chunk {
            body.push_str(&format!("<div class=\"{c}\">{c} "));
        }
        body.push_str(&"</div>".repeat(chunk.len()));
    }
    let html = format!("<!DOCTYPE html><html><head><style>{sheet}</style></head><body><div class=\"k-root\">{body}</div></body></html>");
    // The sheet alone (an empty page): its reading, its rules indexed.
    let empty = format!("<!DOCTYPE html><html><head><style>{sheet}</style></head><body></body></html>");
    for run in 0..3 {
        let started = std::time::Instant::now();
        compile(&empty, CompileOptions { best_effort: true, viewport_width: 1440.0, viewport_height: 900.0, ..CompileOptions::default() });
        println!("sheet alone {run}: {:.1} ms", started.elapsed().as_secs_f64() * 1000.0);
    }
    for run in 0..3 {
        let started = std::time::Instant::now();
        let page = compile(&html, CompileOptions { best_effort: true, viewport_width: 1440.0, viewport_height: 900.0, ..CompileOptions::default() });
        println!("run {run}: {} classes, {} nodes, {:.1} ms", classes.len(), page.tree.nodes.len(), started.elapsed().as_secs_f64() * 1000.0);
    }
}
