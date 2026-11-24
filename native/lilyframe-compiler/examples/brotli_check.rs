//! Checks `brotli::decompress` against the reference encoder: every `<name>.br` in a folder is decompressed and compared
//! with `<name>` beside it (streams made by Node's `zlib.brotliCompressSync`, say, at any quality and window).
//!
//! `cargo run --release --example brotli_check -- <folder>`

use std::time::Instant;

fn main() {
    let folder = std::env::args().nth(1).expect("a folder of <name>.br and <name> files");
    let (mut checked, mut failed, mut bytes) = (0, 0, 0usize);
    let clock = Instant::now();
    let mut entries: Vec<_> = std::fs::read_dir(&folder).expect("the folder").flatten().map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        if path.extension().and_then(|e| e.to_str()) != Some("br") {
            continue;
        }
        let original = path.with_extension("");
        let (Ok(stream), Ok(expected)) = (std::fs::read(&path), std::fs::read(&original)) else { continue };
        checked += 1;
        bytes += expected.len();
        let started = Instant::now();
        let result = lilyframe_compiler::brotli::decompress(&stream, 1 << 30);
        let ms = started.elapsed().as_secs_f64() * 1000.0;
        if std::env::var_os("BROTLI_CHECK_TIMES").is_some() {
            println!("{ms:8.1} ms {:>9} bytes {}", expected.len(), path.file_name().unwrap().to_string_lossy());
        }
        match result {
            Ok(out) if out == expected => {}
            Ok(out) => {
                failed += 1;
                let at = out.iter().zip(&expected).position(|(a, b)| a != b).unwrap_or(out.len().min(expected.len()));
                println!("DIFFERS {}: {} bytes vs {}, first difference at {at}", path.display(), out.len(), expected.len());
            }
            Err(e) => {
                failed += 1;
                println!("FAILED {}: {e}", path.display());
            }
        }
    }
    println!("{checked} streams, {failed} failed, {:.1} MB in {:.2} s", bytes as f64 / 1e6, clock.elapsed().as_secs_f64());
    if failed > 0 {
        std::process::exit(1);
    }
}
