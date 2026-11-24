//! Decodes WOFF 2.0 fonts with `woff2::to_sfnt` and prints, for each, its sfnt's size, FNV-1a, tables and whether the
//! TrueType reader reads it (to compare with the C# `Woff2.ToSfnt`, which must give the same bytes).
//!
//! `cargo run --release --example woff2_check -- <font.woff2>...`

use std::time::Instant;

fn main() {
    let mut failed = false;
    for file in std::env::args().skip(1) {
        let Ok(woff2) = std::fs::read(&file) else {
            println!("{file}: cannot be read");
            failed = true;
            continue;
        };
        let clock = Instant::now();
        match lilyframe_compiler::woff2::to_sfnt(&woff2) {
            Ok(sfnt) => {
                let ms = clock.elapsed().as_secs_f64() * 1000.0;
                let count = u16::from_be_bytes([sfnt[4], sfnt[5]]) as usize;
                let tags: Vec<String> = (0..count).map(|i| String::from_utf8_lossy(&sfnt[12 + 16 * i..16 + 16 * i]).into_owned()).collect();
                let read = lilyframe_compiler::truetype::TrueType::parse(&sfnt).is_some();
                println!(
                    "{file}: {} -> {} bytes, fnv {:016x}, {ms:.1} ms, read {read}, tables {}",
                    woff2.len(),
                    sfnt.len(),
                    lilyframe_compiler::woff::fnv1a(&sfnt),
                    tags.join(" ")
                );
                failed |= !read;
            }
            Err(e) => {
                println!("{file}: {e}");
                failed = true;
            }
        }
    }
    if failed {
        std::process::exit(1);
    }
}
