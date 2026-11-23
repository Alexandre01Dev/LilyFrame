//! Compiles a static site as LilyFrameDesktop does and compares its node records with a C# bundle's.
//!
//! `cargo run --release --example compile_site -- <site folder> [--page index.html] [--size 1000x1000]
//!  [--oracle page.lfb] [--out nodes.bin] [--show N]`

use lilyframe_compiler::record::{node_section, prop};
use lilyframe_compiler::site::{compile_site, desktop_options, viewport_root};
use lilyframe_compiler::ui::STYLE_FIELDS;
use std::time::Instant;

fn section<'a>(bundle: &'a [u8], tag: &[u8; 4]) -> Option<&'a [u8]> {
    if bundle.len() < 16 || &bundle[..8] != b"LFBUNDLE" {
        return None;
    }
    let mut i = 16;
    while i + 16 <= bundle.len() {
        let name = &bundle[i..i + 4];
        let len = u64::from_le_bytes(bundle[i + 8..i + 16].try_into().unwrap()) as usize;
        let body = &bundle[i + 16..i + 16 + len];
        if name == tag {
            return Some(body);
        }
        if name == b"END\0" {
            break;
        }
        i += 16 + len;
    }
    None
}

/// A NODE section as its nodes: (parent, [(tag, bytes)]).
fn nodes(body: &[u8]) -> Vec<(i32, Vec<(u16, Vec<u8>)>)> {
    let count = i32::from_le_bytes(body[0..4].try_into().unwrap()) as usize;
    let mut at = 4;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let parent = i32::from_le_bytes(body[at..at + 4].try_into().unwrap());
        at += 4;
        let props = u16::from_le_bytes(body[at..at + 2].try_into().unwrap()) as usize;
        at += 2;
        let mut list = Vec::with_capacity(props);
        for _ in 0..props {
            let tag = u16::from_le_bytes(body[at..at + 2].try_into().unwrap());
            let len = i32::from_le_bytes(body[at + 2..at + 6].try_into().unwrap()) as usize;
            at += 6;
            list.push((tag, body[at..at + len].to_vec()));
            at += len;
        }
        out.push((parent, list));
    }
    out
}

fn prop_name(tag: u16) -> &'static str {
    match tag {
        prop::STYLE => "style",
        prop::TEXT => "text",
        prop::TEXT_STYLE => "text style",
        prop::STRUT => "strut",
        prop::FLAGS => "flags",
        prop::CURSOR => "cursor",
        prop::FIELD => "field",
        prop::CONTROL => "control",
        prop::TAB_INDEX => "tab index",
        prop::OUTLINE => "outline",
        prop::GRID => "grid",
        prop::GRID_PLACEMENT => "grid placement",
        prop::BORDER_SIDES => "border sides",
        prop::CORNER_RADIUS => "corner radius",
        prop::IMAGE => "image",
        prop::BACKGROUND => "background",
        prop::RADII_PERCENT => "radii %",
        prop::HOVER => "hover",
        prop::PRESSED => "pressed",
        prop::COUNTER => "counter",
        prop::NAME => "name",
        prop::TAG => "tag",
        prop::LABEL => "label",
        prop::HREF => "href",
        prop::Z_INDEX => "z-index",
        prop::SELECTION => "selection",
        prop::MEDIA => "media",
        _ => "?",
    }
}

fn field_at(offset: usize) -> &'static str {
    STYLE_FIELDS.iter().rev().find(|(_, at)| *at <= offset).map_or("?", |f| f.0)
}

fn text_of(props: &[(u16, Vec<u8>)], tag: u16) -> String {
    props.iter().find(|p| p.0 == tag).map(|p| String::from_utf8_lossy(&p.1).into_owned()).unwrap_or_default()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut site = None;
    let mut page = "index.html".to_string();
    let (mut width, mut height) = (1000.0, 1000.0);
    let mut oracle = None;
    let mut out = None;
    let mut show = 12usize;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--page" => {
                page = args[i + 1].clone();
                i += 1;
            }
            "--size" => {
                let (w, h) = args[i + 1].split_once('x').unwrap();
                (width, height) = (w.parse().unwrap(), h.parse().unwrap());
                i += 1;
            }
            "--oracle" => {
                oracle = Some(args[i + 1].clone());
                i += 1;
            }
            "--out" => {
                out = Some(args[i + 1].clone());
                i += 1;
            }
            "--show" => {
                show = args[i + 1].parse().unwrap();
                i += 1;
            }
            other => site = Some(other.to_string()),
        }
        i += 1;
    }
    let site = site.expect("a site folder");
    let clock = Instant::now();
    let mut compiled = compile_site(&site, &page, desktop_options(width, height)).expect("the page");
    let elapsed = clock.elapsed();
    let Some(root) = viewport_root(&mut compiled) else {
        eprintln!("not compiled: {:?}", compiled.unsupported);
        std::process::exit(2);
    };
    let ours = node_section(&compiled.tree, root);
    println!("{site}: {} nodes in {:.1} ms, {} unsupported, {} warnings", i32::from_le_bytes(ours[0..4].try_into().unwrap()), elapsed.as_secs_f64() * 1000.0, compiled.unsupported.len(), compiled.warnings.len());
    if let Some(path) = &out {
        std::fs::write(path, &ours).unwrap();
    }
    let Some(oracle) = oracle else { return };
    let bundle = std::fs::read(&oracle).expect("the oracle bundle");
    let theirs = section(&bundle, b"NODE").expect("a NODE section");
    if theirs == ours.as_slice() {
        println!("NODE identical to the C# bundle ({} bytes)", ours.len());
        return;
    }
    let (a, b) = (nodes(&ours), nodes(theirs));
    println!("NODE differs: {} nodes here, {} in C#", a.len(), b.len());
    let mut shown = 0;
    let mut differing = 0;
    for k in 0..a.len().max(b.len()) {
        let (Some(x), Some(y)) = (a.get(k), b.get(k)) else {
            println!("  node {k}: only on one side");
            break;
        };
        if x == y {
            continue;
        }
        differing += 1;
        if shown >= show {
            continue;
        }
        shown += 1;
        let name = format!("{} '{}'", text_of(&y.1, prop::NAME), text_of(&y.1, prop::TEXT).chars().take(30).collect::<String>());
        if x.0 != y.0 {
            println!("  node {k} {name}: parent {} here, {} in C#", x.0, y.0);
        }
        let tags: Vec<u16> = x.1.iter().map(|p| p.0).collect();
        let their_tags: Vec<u16> = y.1.iter().map(|p| p.0).collect();
        if tags != their_tags {
            println!("  node {k} {name}: props {:?} here, {:?} in C#", tags.iter().map(|&t| prop_name(t)).collect::<Vec<_>>(), their_tags.iter().map(|&t| prop_name(t)).collect::<Vec<_>>());
        }
        for (p, q) in x.1.iter().zip(y.1.iter()) {
            if p.0 != q.0 || p.1 == q.1 {
                continue;
            }
            if p.0 == prop::STYLE && p.1.len() == q.1.len() {
                let mut fields: Vec<&str> = Vec::new();
                for j in 0..p.1.len() {
                    if p.1[j] != q.1[j] {
                        let f = field_at(j);
                        if !fields.contains(&f) {
                            fields.push(f);
                        }
                    }
                }
                let detail: Vec<String> = fields
                    .iter()
                    .map(|f| {
                        let at = STYLE_FIELDS.iter().position(|x| x.0 == *f).unwrap();
                        let start = STYLE_FIELDS[at].1;
                        let end = STYLE_FIELDS.get(at + 1).map_or(p.1.len(), |n| n.1);
                        format!("{f} {:02x?} vs {:02x?}", &p.1[start..end], &q.1[start..end])
                    })
                    .collect();
                println!("  node {k} {name}: style {}", detail.join("; "));
            } else {
                println!("  node {k} {name}: {} {:?} here, {:?} in C#", prop_name(p.0), String::from_utf8_lossy(&p.1), String::from_utf8_lossy(&q.1));
            }
        }
    }
    println!("{differing} nodes differ");
    for reason in compiled.unsupported.iter().take(10) {
        println!("  unsupported: {reason}");
    }
}
