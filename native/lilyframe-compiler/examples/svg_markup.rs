//! Prints the SVG markup the compiler hands the SVG engine for each inline svg of a page (its data: address, decoded):
//! `cargo run --release --example svg_markup -- <site folder> [page] [filter]`.
use lilyframe_compiler::compiler::CompileOptions;

fn unescape(text: &str) -> String {
    let b = text.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len()
            && let Ok(v) = u8::from_str_radix(&text[i + 1..i + 3], 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let page = args.get(2).map_or("index.html", String::as_str);
    let filter = args.get(3).map_or("", String::as_str);
    let compiled = lilyframe_compiler::site::compile_site(&args[1], page, CompileOptions { best_effort: true, ..CompileOptions::default() }).expect("the page");
    for node in compiled.tree.nodes.iter().filter(|n| n.tag.as_deref() == Some("svg")) {
        let Some(image) = node.image.as_ref().or(node.background.as_ref()) else { continue };
        let Some(markup) = image.address.strip_prefix("data:image/svg+xml,") else { continue };
        let markup = unescape(markup);
        if markup.contains(filter) {
            println!("{markup}\n");
        }
    }
}
