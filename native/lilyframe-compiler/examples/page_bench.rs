//! What a saved page costs, compiled then changed as its scripts change it: `cargo run --release --example page_bench --
//! <page.html> <a folder of its style sheets, `map.txt` naming each: address, tab, file> <a tag> [copies] [rounds]`.
//! Each round puts copies of the page's elements of that tag (its comments, its cards) after the last of them, as a
//! script does when more of them load, and compiles the change in place. The times are those of the compiler alone: no
//! layout, no window. LF_DENSE=1 builds what is not displayed too (`CompileOptions::sparse_hidden`).
use lilyframe_compiler::compiler::{compile_dom, CompileOptions, DomChanges};
use lilyframe_compiler::html::{self, Dom, Element, ElementId, DOCUMENT};
use std::time::Instant;

fn copy(dom: &mut Dom, from: ElementId) -> ElementId {
    let mut made = Element::new(&dom[from].tag);
    made.text = dom[from].text.clone();
    for (k, v) in dom[from].attributes.clone() {
        made.set_attr(&k, v.to_string());
    }
    let made = dom.create(made);
    for c in dom[from].children.clone() {
        let child = copy(dom, c);
        dom.add(made, child);
    }
    made
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [file, sheets, tag, rest @ ..] = &args[..] else { panic!("page_bench <page.html> <style sheets' folder> <tag> [copies] [rounds] [first compiles]") };
    let number = |i: usize, or: usize| rest.get(i).and_then(|a| a.parse().ok()).unwrap_or(or);
    let (copies, rounds) = (number(0, 30), number(1, 5));
    let map: std::collections::HashMap<String, String> = std::fs::read_to_string(format!("{sheets}/map.txt"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(address, name)| (address.to_string(), format!("{sheets}/{name}")))
        .collect();
    let options = CompileOptions {
        load_stylesheet: Some(std::rc::Rc::new(move |href: &str| map.get(href).and_then(|f| std::fs::read_to_string(f).ok()))),
        keep_compilation: true,
        sparse_hidden: std::env::var_os("LF_DENSE").is_none(),
        ..lilyframe_compiler::site::desktop_options(1280.0, 800.0)
    };
    let text = std::fs::read_to_string(file).expect("the page");
    let ms = |t: Instant| t.elapsed().as_secs_f64() * 1000.0;
    // (The first compile alone, over and over: what a profiler looks at.)
    for _ in 1..number(2, 1) {
        let dom = html::parse_with(&text, false, true);
        let t = Instant::now();
        let page = compile_dom(dom, options.clone());
        println!("compiled in {:.0} ms, {} nodes", ms(t), page.tree.nodes.len());
    }
    let t = Instant::now();
    let dom = html::parse_with(&text, false, true);
    let parsed = ms(t);
    let t = Instant::now();
    let mut page = compile_dom(dom, options);
    let of = |dom: &Dom| dom.descendants_and_self(DOCUMENT).into_iter().filter(|&e| !dom[e].is_text()).count();
    println!("read in {parsed:.0} ms, compiled in {:.0} ms: {} elements, {} with a node, {} nodes", ms(t), of(&page.dom), page.element_nodes().map_or(0, |m| m.len()), page.tree.nodes.len());
    let all: Vec<ElementId> = page.dom.descendants_and_self(DOCUMENT).into_iter().filter(|&e| page.dom[e].tag == *tag).collect();
    let home = page.dom[*all.last().expect("an element of this tag")].parent.unwrap();
    let models: Vec<ElementId> = all.into_iter().filter(|&e| page.dom[e].parent == Some(home)).take(20).collect();
    for round in 1..=rounds {
        for k in 0..copies {
            let made = copy(&mut page.dom, models[k % models.len()]);
            page.dom.add(home, made);
        }
        let t = Instant::now();
        let r = page.restructure(&DomChanges { parents: [home].into(), ..Default::default() }).expect("compiled in place");
        println!("round {round}: {copies} more in {:.1} ms: {} elements restyled, {} nodes changed; {} elements, {} with a node", ms(t), r.restyled, r.count, of(&page.dom), page.element_nodes().map_or(0, |m| m.len()));
    }
}
