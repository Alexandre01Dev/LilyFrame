//! One SVG engine for both hosts, checked: each SVG image a bundle carries drawn at a size (`address|WxH`, rasterized
//! by LilyFrameDesktop when it wrote the bundle, through the core's `lf_svg_*` exports) drawn again here by the engine
//! FrogLight links (`lilyframe_host::svg`, the `lilyframe_svg` crate), and the pixels compared: they differ only when
//! the bundle was written with another version of the engine.
//!
//! `cargo run --release --example svg_check -- page.lfb [more.lfb…]`

use lilyframe_host::bundle::Bundle;

fn main() {
    let (mut same, mut total) = (0usize, 0usize);
    for path in std::env::args().skip(1) {
        let bundle = match Bundle::read_file(std::path::Path::new(&path)) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("{path}: {e}");
                continue;
            }
        };
        let mut keys: Vec<&String> = bundle.images.keys().filter(|k| k.contains('|')).collect();
        keys.sort();
        for key in keys {
            let image = &bundle.images[key];
            let (address, size) = key.rsplit_once('|').unwrap_or((key, ""));
            let Some((w, h)) = size.split_once('x').and_then(|(w, h)| Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?))) else { continue };
            let Some(theirs) = image.rgba() else { continue };
            let Some(bytes) = lilyframe_compiler::site::read_image(address) else {
                println!("{path}: {address}: not readable here");
                continue;
            };
            let text = lilyframe_compiler::site::decode_text(&bytes);
            total += 1;
            let Some(ours) = lilyframe_host::svg::render(&text, w, h) else {
                println!("{path}: {key}: not drawn here");
                continue;
            };
            let differing = ours.chunks(4).zip(theirs.chunks(4)).filter(|(a, b)| a != b).count();
            let worst = ours.iter().zip(&theirs).map(|(a, b)| (*a as i32 - *b as i32).abs()).max().unwrap_or(0);
            if differing == 0 {
                same += 1;
            }
            let shown: String = key.chars().take(100).collect();
            println!("{}: {shown}: {differing} of {} pixels differ (worst {worst})", path.rsplit(['/', '\\']).next().unwrap_or(&path), w * h);
        }
    }
    println!("{same} of {total} SVG images identical");
}
