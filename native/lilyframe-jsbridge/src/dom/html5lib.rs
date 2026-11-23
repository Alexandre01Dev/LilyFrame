//! html5lib-tests' tree-construction tests (the corpus, fetched by tools/fetch-corpus.sh) run against the parser: the
//! tree each test expects, in its own notation, against ours. `cargo test --release html5lib -- --nocapture` prints the
//! score per file; skipped when the corpus is not there. Scripting is on (the #script-off tests are skipped).

#![cfg(test)]

use super::treebuilder::{parse_document, parse_fragment};
use super::*;

/// The html5lib notation of a tree: one line per node, two spaces of indent per level.
fn dump(dom: &Dom, root: Id, depth: usize, out: &mut String) {
    for child in dom.children(root) {
        let indent = "  ".repeat(depth);
        let n = dom.node(child);
        match n.kind {
            ELEMENT => {
                let name = match n.ns {
                    NS_SVG => format!("svg {}", dom.local_name(child)),
                    NS_MATHML => format!("math {}", dom.local_name(child)),
                    _ => dom.local_name(child).to_string(),
                };
                out.push_str(&format!("| {indent}<{name}>\n"));
                let mut attrs: Vec<(String, String)> = dom
                    .attrs(child)
                    .iter()
                    .map(|a| {
                        let local = dom.atoms.get(a.local);
                        let name = match a.ns {
                            NS_XLINK => format!("xlink {local}"),
                            NS_XML => format!("xml {local}"),
                            NS_XMLNS => format!("xmlns {local}"),
                            _ => local.to_string(),
                        };
                        (name, a.value.clone())
                    })
                    .collect();
                attrs.sort();
                for (k, v) in attrs {
                    out.push_str(&format!("| {indent}  {k}=\"{v}\"\n"));
                }
                if let Some(&contents) = dom.templates.get(&child) {
                    out.push_str(&format!("| {indent}  content\n"));
                    dump(dom, contents, depth + 2, out);
                }
                dump(dom, child, depth + 1, out);
            }
            TEXT => out.push_str(&format!("| {indent}\"{}\"\n", dom.data(child))),
            COMMENT => out.push_str(&format!("| {indent}<!-- {} -->\n", dom.data(child))),
            DOCTYPE => {
                let (public, system) = dom.doctype_ids.get(&child).cloned().unwrap_or_default();
                let name = dom.local_name(child);
                if public.is_empty() && system.is_empty() {
                    out.push_str(&format!("| {indent}<!DOCTYPE {name}>\n"));
                } else {
                    out.push_str(&format!("| {indent}<!DOCTYPE {name} \"{public}\" \"{system}\">\n"));
                }
            }
            _ => {}
        }
    }
}

struct Case {
    data: String,
    fragment: Option<String>,
    script_off: bool,
    expected: String,
}

fn cases(text: &str) -> Vec<Case> {
    let mut out = Vec::new();
    for block in text.split("\n#data\n").map(|b| b.strip_prefix("#data\n").unwrap_or(b)) {
        let mut data = String::new();
        let mut fragment = None;
        let mut script_off = false;
        let mut expected = String::new();
        let mut section = "data";
        for line in block.split('\n') {
            match line {
                "#errors" | "#new-errors" | "#document" | "#document-fragment" | "#script-off" | "#script-on" => {
                    section = line;
                    if line == "#script-off" {
                        script_off = true;
                    }
                    continue;
                }
                _ => {}
            }
            match section {
                "data" => {
                    if !data.is_empty() {
                        data.push('\n');
                    }
                    data.push_str(line);
                }
                "#document-fragment" => fragment = Some(line.to_string()),
                "#document" => {
                    if line.starts_with('|') || (!expected.is_empty() && !line.is_empty()) {
                        if !line.starts_with('|') {
                            // A multi-line text node continues.
                            expected.pop();
                            expected.push('\n');
                        }
                        expected.push_str(line);
                        expected.push('\n');
                    }
                }
                _ => {}
            }
        }
        if !data.is_empty() || !expected.is_empty() {
            out.push(Case { data, fragment, script_off, expected });
        }
    }
    out
}

fn run_case(case: &Case) -> String {
    let mut dom = Dom::new();
    let mut out = String::new();
    match &case.fragment {
        None => {
            let doc = dom.create_document();
            parse_document(&mut dom, doc, &case.data);
            dump(&dom, doc, 0, &mut out);
        }
        Some(context) => {
            let doc = dom.create_document();
            let (ns, name) = match context.split_once(' ') {
                Some(("svg", n)) => (NS_SVG, n),
                Some(("math", n)) => (NS_MATHML, n),
                _ => (NS_HTML, context.as_str()),
            };
            let element = dom.create_element(doc, ns, "", name);
            let fragment = parse_fragment(&mut dom, element, doc, &case.data);
            dump(&dom, fragment, 0, &mut out);
        }
    }
    out
}

#[test]
fn html5lib_tree_construction() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../jsbridge-corpus/html5lib-tests/tree-construction");
    let Ok(entries) = std::fs::read_dir(&folder) else {
        println!("html5lib-tests not here ({}): skipped", folder.display());
        return;
    };
    let mut files: Vec<_> = entries.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "dat")).collect();
    files.sort();
    let (mut passed, mut total) = (0, 0);
    let mut failures = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap().replace("\r\n", "\n");
        let (mut p, mut t) = (0, 0);
        for case in cases(&text) {
            if case.script_off {
                continue;
            }
            t += 1;
            let got = std::panic::catch_unwind(|| run_case(&case)).unwrap_or_else(|_| "(panicked)\n".to_string());
            if got.trim_end() == case.expected.trim_end() {
                p += 1;
            } else if failures.len() < 12 {
                failures.push(format!("{}: {:?}\n--- expected\n{}--- got\n{}", file.file_name().unwrap().to_string_lossy(), case.data, case.expected, got));
            }
        }
        println!("{:40} {p:4} / {t:4}", file.file_name().unwrap().to_string_lossy());
        passed += p;
        total += t;
    }
    println!("html5lib tree construction: {passed} / {total} ({:.1} %)", 100.0 * passed as f64 / total.max(1) as f64);
    for f in failures {
        println!("{f}");
    }
}
