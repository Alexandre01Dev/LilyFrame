//! The cache of computed values (`compute::MatchedCache`) against none: each site under a folder compiled with it, its
//! node records written; run again with LF_MATCHED_CACHE=0 and `--against` the first run's folder, the pages whose
//! records differ, and the first nodes and properties that do.
//!
//! `LF_MATCHED_CACHE=0 cargo run --release --example matched_check -- <sites folder> <out folder> [--against <folder>] [filter]`
use lilyframe_compiler::record::{node_section, read_nodes};
use lilyframe_compiler::site::{compile_site, desktop_options, viewport_root};

/// How a page's node records here differ from there: its first six nodes that do (their parent, or their properties).
fn describe_differences(other: &[u8], bytes: &[u8], name: &str) {
    let (a, b) = (read_nodes(other), read_nodes(bytes));
    println!("{name}: {} nodes there, {} here", a.len(), b.len());
    let mut shown = 0;
    for (k, ((pa, x), (pb, y))) in a.iter().zip(&b).enumerate() {
        if pa != pb {
            println!("  node {k}: parent {pa} there, {pb} here");
            shown += 1;
        } else if x != y {
            let tags: Vec<u16> = x.iter().chain(y.iter()).map(|p| p.0).filter(|t| x.iter().find(|p| p.0 == *t) != y.iter().find(|p| p.0 == *t)).collect();
            println!("  node {k}: properties {tags:?} differ");
            shown += 1;
        }
        if shown >= 6 {
            break;
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (folder, out) = (&args[0], &args[1]);
    let against = args.iter().position(|a| a == "--against").map(|i| args[i + 1].clone());
    let filter = args.iter().skip(2).find(|a| !a.starts_with("--") && Some(*a) != against.as_ref());
    std::fs::create_dir_all(out).unwrap();
    let mut entries: Vec<_> = std::fs::read_dir(folder).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).collect();
    entries.sort();
    let (mut pages, mut differ) = (0, 0);
    for dir in entries {
        let name = dir.file_name().unwrap().to_string_lossy().to_string();
        if !dir.join("index.html").exists() || filter.is_some_and(|f| !name.contains(f.as_str())) {
            continue;
        }
        let Ok(mut live) = compile_site(&dir.to_string_lossy(), "index.html", desktop_options(1000.0, 1000.0)) else { continue };
        let Some(root) = viewport_root(&mut live) else { continue };
        let bytes = node_section(&live.tree, root);
        pages += 1;
        std::fs::write(format!("{out}/{name}.bin"), &bytes).unwrap();
        let Some(against) = &against else { continue };
        let Ok(other) = std::fs::read(format!("{against}/{name}.bin")) else { continue };
        if other == bytes {
            continue;
        }
        differ += 1;
        describe_differences(&other, &bytes, &name);
    }
    println!("{pages} pages, {differ} differ");
}
