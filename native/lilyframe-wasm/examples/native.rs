//! The same page drawn by the same code compiled for this machine, to compare with what the browser gets:
//! `native <root> <page> <width> <height> <scale> <out.raw> [changes.json]`, the picture in blue, green, red, alpha.
//! `LF_OWN_GLYPHS=1`: its letters drawn by LilyFrame's own rasteriser, as in a browser, not by the system.

use lilyframe_host::record::{Record, from_json_list};
use lilyframe_wasm::page::Page;
use lilyframe_wasm::world::Outside;
use std::time::Instant;

/// The scripts' changes, written down beforehand (web/bench.mjs), made as the scripts start.
struct Told(Vec<Record>);

impl Outside for Told {
    fn call(&mut self, name: &str, arg: &str) -> String {
        if name == "__lily_event" {
            println!("heard {}", arg.split(",\"shiftKey").next().unwrap_or(arg));
        }
        String::new()
    }
    fn changed(&self) -> bool {
        !self.0.is_empty()
    }
    fn changes(&mut self) -> Vec<Record> {
        std::mem::take(&mut self.0)
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |i: usize| args[i].parse::<f32>().expect("a number");
    let told = args.get(6).map(|f| Told(from_json_list(&std::fs::read_to_string(f).expect("changes")).expect("records")));
    let ms = |t: Instant| t.elapsed().as_secs_f64() * 1000.0;
    let t = Instant::now();
    let mut page = Page::open(&args[0], &args[1], (number(2) as u32, number(3) as u32), number(4), 0xFFFF_FFFF, told).expect("the page");
    page.whole = true;
    println!("opened {:.1} ms", ms(t));
    let end = Instant::now();
    for i in 0..400 {
        let t = Instant::now();
        page.lay_out().expect("laid out");
        let laid = ms(t);
        let t = Instant::now();
        let changed: usize = page.draw().iter().map(|p| p.changed.len()).sum();
        if i < 8 {
            println!("frame {i}: {changed} parts, layout {laid:.2} ms, paint {:.2} ms", ms(t));
        }
        if i > 7 && page.wait().is_none_or(|w| w > 1000.0) || ms(end) > 8000.0 {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(16));
    }
    // What is under some points ("x,y x,y"), as the page's scripts hear it.
    for (x, y) in args.get(7).into_iter().flat_map(|p| p.split(' ')).filter_map(|p| p.split_once(',')) {
        page.pointer(0, (x.parse().expect("x"), y.parse().expect("y")), 0, 0.0, 0);
        page.lay_out().expect("laid out");
        page.draw();
    }
    let bytes: Vec<u8> = page.draw()[0].pixels().iter().flat_map(|p| p.to_le_bytes()).collect();
    std::fs::write(&args[5], bytes).expect("written");
}
