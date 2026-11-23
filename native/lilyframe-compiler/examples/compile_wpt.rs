//! Compiles WPT tests as LilyFrameConformance does and compares each one's node records with the C# tool's
//! (`LilyFrameConformance --wpt <wpt> --dir <dir> --records <records>`).
//!
//! `cargo run --release --example compile_wpt -- <wpt folder> <dir, e.g. css/css-flexbox> <records folder> [--show N]`

use lilyframe_compiler::compiler::{compile, CompileOptions};
use lilyframe_compiler::record::{describe_differences, node_section};
use lilyframe_compiler::site::{decode_text, full_path, image_address, image_size};
use lilyframe_compiler::truetype::TrueType;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

fn walk(dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else {
            out.push(p.to_string_lossy().replace('/', "\\"));
        }
    }
}

fn utf16_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

enum Face {
    Ahem,
    Font(Arc<TrueType>),
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let wpt = full_path(&args[0]);
    let dir = args[1].replace('\\', "/").trim_matches('/').to_string();
    let records = full_path(&args[2]);
    let show = args.iter().position(|a| a == "--show").map_or(10, |i| args[i + 1].parse().unwrap());
    let folder = full_path(&format!("{wpt}\\{}", dir.replace('/', "\\")));

    // The faces text is measured in: Ahem and the system faces Chromium falls back to on Windows.
    let windows = std::env::var("WINDIR").unwrap_or_else(|_| "C:\\Windows".into());
    let mut faces: HashMap<String, Face> = HashMap::new();
    faces.insert("ahem".into(), Face::Ahem);
    for (face, file) in [
        ("times new roman", "times.ttf"), ("times new roman bold", "timesbd.ttf"), ("times new roman italic", "timesi.ttf"),
        ("times new roman bold italic", "timesbi.ttf"), ("arial", "arial.ttf"), ("arial bold", "arialbd.ttf"),
        ("arial italic", "ariali.ttf"), ("arial bold italic", "arialbi.ttf"), ("consolas", "consola.ttf"),
        ("consolas bold", "consolab.ttf"), ("consolas italic", "consolai.ttf"), ("consolas bold italic", "consolaz.ttf"),
        ("courier new", "cour.ttf"), ("courier new bold", "courbd.ttf"), ("courier new italic", "couri.ttf"),
        ("courier new bold italic", "courbi.ttf"), ("comic sans ms", "comic.ttf"), ("comic sans ms bold", "comicbd.ttf"),
        ("comic sans ms italic", "comici.ttf"), ("comic sans ms bold italic", "comicz.ttf"), ("impact", "impact.ttf"),
        ("segoe ui", "segoeui.ttf"), ("segoe ui bold", "segoeuib.ttf"), ("segoe ui italic", "segoeuii.ttf"),
        ("segoe ui bold italic", "segoeuiz.ttf"),
    ] {
        if let Some(font) = TrueType::load(&format!("{windows}\\Fonts\\{file}")) {
            faces.insert(face.into(), Face::Font(Arc::new(font)));
        }
    }
    let known: HashSet<String> = faces.keys().cloned().collect();
    let faces = Rc::new(faces);

    let skipped = ["reference", "support", "crashtests", "interactive", "parsing", "getcomputedstyle", "animation", "resources"];
    let mut files = Vec::new();
    walk(Path::new(&folder), &mut files);
    files.retain(|f| {
        let ext = f.rsplit('.').next().unwrap_or("").to_lowercase();
        matches!(ext.as_str(), "html" | "htm" | "xht" | "xhtml")
    });
    files.sort_by(|a, b| utf16_cmp(a, b));
    let (mut same, mut differ, mut missing, mut both_unsupported) = (0, 0, 0, 0);
    let mut shown = 0;
    let clock = std::time::Instant::now();
    for file in &files {
        let relative = file[folder.len()..].trim_start_matches('\\').replace('\\', "/");
        let segments: Vec<&str> = relative.split('/').collect();
        let file_name = Path::new(file).file_stem().unwrap().to_string_lossy().to_string();
        if segments[..segments.len() - 1].iter().any(|d| skipped.contains(d))
            || file_name.starts_with("ref-")
            || file_name.contains("-ref")
            || file_name.contains("-manual")
            || file_name.ends_with("-notref")
        {
            continue;
        }
        let ext_len = Path::new(file).extension().map_or(0, |e| e.len() + 1);
        let name = relative[..relative.len() - ext_len].to_string();
        let html = String::from_utf8_lossy(&std::fs::read(file).unwrap()).into_owned();
        let html = html.strip_prefix('\u{FEFF}').unwrap_or(&html).to_string();
        let reftest = html.to_ascii_lowercase().contains("rel=\"match\"") || html.to_ascii_lowercase().contains("rel=\"mismatch\"");
        if !reftest && html.contains("testharness.js") && !html.contains("check-layout") && !html.contains("data-expected") {
            continue;
        }
        let directory = file[..file.rfind('\\').unwrap()].to_string();
        let ext = Path::new(file).extension().unwrap().to_string_lossy().to_lowercase();
        let (root, d1) = (wpt.clone(), directory.clone());
        let (root2, d2) = (wpt.clone(), directory.clone());
        let (f1, f2) = (faces.clone(), faces.clone());
        let options = CompileOptions {
            load_stylesheet: Some(Rc::new(move |href: &str| {
                let path = href.split(['?', '#']).next().unwrap_or("");
                let full = full_path(&if let Some(rest) = path.strip_prefix('/') {
                    format!("{root}\\{}", rest.trim_start_matches('/'))
                } else {
                    format!("{d1}\\{path}")
                });
                let url = format!("/{}", full.get(root.len()..).unwrap_or("").trim_start_matches('\\').replace('\\', "/"));
                if url == "/fonts/ahem.css" {
                    return Some("@font-face { font-family: 'Ahem'; }".into());
                }
                let inside = full.to_lowercase().starts_with(&root.to_lowercase());
                Some(if inside { std::fs::read(&full).map(|b| decode_text(&b)).unwrap_or_default() } else { String::new() })
            })),
            font_metrics: Some(Rc::new(move |face: &str, size: f64| match f1.get(face)? {
                Face::Ahem => Some((size, size)),
                Face::Font(font) => {
                    let (a, d, g) = font.line_metrics(size);
                    Some((font.advance('0' as u32, size).unwrap_or(size / 2.0), a + d + g))
                }
            })),
            text_width: Some(Rc::new(move |face: &str, size: f64, text: &str| match f2.get(face)? {
                Face::Ahem => Some(text.encode_utf16().count() as f64 * size),
                Face::Font(font) => {
                    let units: Vec<u32> = text.encode_utf16().map(u32::from).collect();
                    let mut width: f64 = units.iter().map(|&c| font.advance(c, size).unwrap_or(0.0)).sum();
                    if units.len() > 1 {
                        let kerning: HashMap<(u32, u32), f64> = font.kerning_pairs(&units, size).into_iter().map(|(l, r, a)| ((l, r), a)).collect();
                        for i in 1..units.len() {
                            width += kerning.get(&(units[i - 1], units[i])).copied().unwrap_or(0.0);
                        }
                    }
                    Some(width)
                }
            })),
            image_size: Some(Rc::new(move |src: &str| image_address(&root2, &d2, src).and_then(|a| image_size(&a)))),
            font_faces: Some(known.clone()),
            viewport_width: 1000.0,
            viewport_height: 1000.0,
            xhtml: ext == "xht" || ext == "xhtml",
            ..Default::default()
        };
        let page = compile(&html, options);
        let record = format!("{records}\\{}", name.replace('/', "\\"));
        match page.root {
            None => {
                if Path::new(&format!("{record}.unsupported")).exists() {
                    both_unsupported += 1;
                } else if Path::new(&format!("{record}.nodes")).exists() {
                    differ += 1;
                    if shown < show {
                        shown += 1;
                        println!("  {name}: not compiled here ({}), compiled in C#", page.unsupported.join("; "));
                    }
                } else {
                    missing += 1;
                }
            }
            Some(root) => {
                let ours = node_section(&page.tree, root);
                match std::fs::read(format!("{record}.nodes")) {
                    Ok(theirs) if theirs == ours => same += 1,
                    Ok(theirs) => {
                        differ += 1;
                        if shown < show {
                            shown += 1;
                            let at = ours.iter().zip(theirs.iter()).position(|(a, b)| a != b).unwrap_or(ours.len().min(theirs.len()));
                            println!("  {name}: differs at byte {at} ({} here, {} in C#)", ours.len(), theirs.len());
                            for line in describe_differences(&ours, &theirs, 4) {
                                println!("      {}", line.chars().take(240).collect::<String>());
                            }
                        }
                    }
                    Err(_) => {
                        if Path::new(&format!("{record}.unsupported")).exists() {
                            differ += 1;
                            if shown < show {
                                shown += 1;
                                println!("  {name}: compiled here, not in C#");
                            }
                        } else {
                            missing += 1;
                        }
                    }
                }
            }
        }
    }
    println!(
        "{dir}: {same} identical, {both_unsupported} not compiled on either side, {differ} differ, {missing} without a C# record, in {:.1} s",
        clock.elapsed().as_secs_f64()
    );
}
