//! Prints a hash of every SVG drawn under a folder (at its natural size, and at twice it), and of the form controls drawn
//! through the engine, one line each: run it before and after a change to the engine and diff the outputs to see which
//! pictures it changed. `cargo run --release --example hashes -- <folder> [<folder>...]`
use std::path::{Path, PathBuf};

fn fnv(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for &b in bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, out);
        } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg")) {
            out.push(path);
        }
    }
}

fn main() {
    let mut files = Vec::new();
    for dir in std::env::args().skip(1) {
        walk(Path::new(&dir), &mut files);
    }
    files.sort();
    for file in &files {
        let Ok(text) = std::fs::read_to_string(file) else { continue };
        let (w, h) = lilyframe_svg::natural_size(&text).unwrap_or((64.0, 64.0));
        let (w, h) = ((w.round() as u32).clamp(1, 1024), (h.round() as u32).clamp(1, 1024));
        let one = lilyframe_svg::render_in(&text, w, h, w as f64, h as f64).map_or(0, |p| fnv(&p));
        let two = lilyframe_svg::render_in(&text, w * 2, h * 2, w as f64, h as f64).map_or(0, |p| fnv(&p));
        println!("{:016x} {:016x} {}x{} {}", one, two, w, h, file.display());
    }
    for radio in [false, true] {
        for checked in [false, true] {
            for state in 0..3u8 {
                for disabled in [false, true] {
                    for size in [13.0f32, 16.0, 20.0] {
                        let svg = lilyframe_svg::toggle_svg(radio, checked, state, disabled, size, size);
                        let px = (size * 1.25).round() as u32;
                        let p = lilyframe_svg::render(&svg, px, px).map_or(0, |p| fnv(&p));
                        println!("{p:016x} toggle {radio} {checked} {state} {disabled} {size}");
                    }
                }
            }
        }
    }
    for rgba in [0x0000_00FFu32, 0x8080_80FF, 0xFFFF_FF80] {
        let p = lilyframe_svg::render(&lilyframe_svg::chevron_svg(rgba), 10, 6).map_or(0, |p| fnv(&p));
        let q = lilyframe_svg::render(&lilyframe_svg::chevron_svg(rgba), 20, 12).map_or(0, |p| fnv(&p));
        println!("{p:016x} {q:016x} chevron {rgba:08x}");
    }
}
