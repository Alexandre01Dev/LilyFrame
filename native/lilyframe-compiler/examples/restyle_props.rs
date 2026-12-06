//! Which node properties a restyle leaves other than the page compiled at that width: each site under a folder compiled
//! at 1000x700, resized (restructuring, as the C# host's live window) to each width, against the page compiled there;
//! per property tag, how many nodes differ and where first.
//!
//! `cargo run --release --example restyle_props -- <sites folder> [page filter]`
use lilyframe_compiler::record::{node_section, read_nodes};
use lilyframe_compiler::site::{compile_site, desktop_options, viewport_root};
use std::collections::BTreeMap;

/// Per property tag, how many nodes differ and where first (four places at most).
type ByTag = BTreeMap<u16, (usize, Vec<String>)>;

/// A node's properties here (`x`) and there (`y`) compared, each tag whose property differs counted (at `place`).
fn count_differences(by_tag: &mut ByTag, x: &[(u16, Vec<u8>)], y: &[(u16, Vec<u8>)], place: impl Fn() -> String) {
    let mut tags: Vec<u16> = x.iter().chain(y.iter()).map(|p| p.0).collect();
    tags.sort();
    tags.dedup();
    for tag in tags {
        let (u, v) = (x.iter().find(|p| p.0 == tag), y.iter().find(|p| p.0 == tag));
        if u != v {
            let e = by_tag.entry(tag).or_default();
            e.0 += 1;
            if e.1.len() < 4 {
                e.1.push(place());
            }
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let folder = &args[0];
    let filter = args.get(1);
    let mut by_tag: ByTag = BTreeMap::new();
    let mut pages = 0;
    let mut structure = 0;
    let mut entries: Vec<_> = std::fs::read_dir(folder).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).collect();
    entries.sort();
    for dir in entries {
        let name = dir.file_name().unwrap().to_string_lossy().to_string();
        if !dir.join("index.html").exists() || name.starts_with("big-") || filter.is_some_and(|f| !name.contains(f.as_str())) {
            continue;
        }
        pages += 1;
        let site = dir.to_string_lossy().to_string();
        let Ok(mut live) = compile_site(&site, "index.html", desktop_options(1000.0, 700.0)) else { continue };
        live.set_restructures(true);
        for width in [390.0, 768.0, 1280.0, 1920.0, 1000.0] {
            live.resize(width, 700.0);
            let Some(root) = viewport_root(&mut live) else { break };
            let Ok(mut fresh) = compile_site(&site, "index.html", desktop_options(width, 700.0)) else { break };
            let Some(fresh_root) = viewport_root(&mut fresh) else { break };
            let (a, b) = (read_nodes(&node_section(&live.tree, root)), read_nodes(&node_section(&fresh.tree, fresh_root)));
            if a.len() != b.len() {
                structure += 1;
                println!("{name} @{width}: {} nodes here, {} there", a.len(), b.len());
                continue;
            }
            for (k, ((pa, x), (pb, y))) in a.iter().zip(&b).enumerate() {
                if pa != pb {
                    by_tag.entry(0).or_default().0 += 1;
                    continue;
                }
                count_differences(&mut by_tag, x, y, || format!("{name} @{width} node {k}"));
            }
        }
    }
    println!("{pages} pages, {structure} page widths with another tree");
    for (tag, (count, at)) in by_tag {
        println!("prop {tag}: {count} nodes ({})", at.join("; "));
    }
}
