//! Draws SVG files as the engine draws them, for comparing with a browser: `render_raw <list> <out folder>`, the list one
//! `<file> <width> <height>` a line (pixels); writes `<out>/<line number>.rgba`: the width and height (u32 little-endian),
//! then the straight RGBA pixels, top row first (nothing when the file is not SVG the engine reads).
use std::io::Write;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (list, out) = (&args[1], std::path::Path::new(&args[2]));
    std::fs::create_dir_all(out).expect("the out folder");
    for (n, line) in std::fs::read_to_string(list).expect("the list").lines().enumerate() {
        let parts: Vec<&str> = line.rsplitn(3, ' ').collect();
        if parts.len() < 3 {
            continue;
        }
        let (file, w, h) = (parts[2], parts[1].parse::<u32>().unwrap_or(0), parts[0].parse::<u32>().unwrap_or(0));
        let Ok(text) = std::fs::read_to_string(file) else { continue };
        let started = std::time::Instant::now();
        let Some(rgba) = lilyframe_svg::render_in(&text, w, h, w as f64, h as f64) else { continue };
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        let mut f = std::fs::File::create(out.join(format!("{n}.rgba"))).expect("an out file");
        f.write_all(&w.to_le_bytes()).unwrap();
        f.write_all(&h.to_le_bytes()).unwrap();
        f.write_all(&rgba).unwrap();
        println!("{n} {ms:.2}");
    }
}
