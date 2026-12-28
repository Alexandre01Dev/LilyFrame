//! What each step of drawing a picture as large as a window costs, where a line and a dot are all it holds:
//! `cargo run --release --example drawing_cost`.
use std::time::Instant;

fn main() {
    let svg = |n: usize| {
        format!(
            r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1280 776" fill="none"><path stroke="#5a87ff" stroke-width="5" stroke-linecap="round" d="M40 640 C 260 420 420 700 640 560 S 1000 380 1240 600" stroke-dasharray="1500" stroke-dashoffset="{}"/><circle cx="{}" cy="560" r="11" fill="#ffd23f"/></svg>"##,
            n * 10 % 1500,
            640 + n % 300
        )
    };
    let (w, h) = (1280u32, 776u32);
    let median = |mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    let mut whole = Vec::new();
    let mut bled = Vec::new();
    let mut held = Vec::new();
    for n in 0..200 {
        let text = svg(n);
        let started = Instant::now();
        let mut rgba = lilyframe_svg::on_this_thread(|| lilyframe_svg::render_in(&text, w, h, 1280.0, 776.0)).expect("drawn");
        whole.push(started.elapsed().as_secs_f64() * 1000.0);
        let started = Instant::now();
        lilyframe_svg::bleed(w as usize, h as usize, &mut rgba);
        bled.push(started.elapsed().as_secs_f64() * 1000.0);
        let started = Instant::now();
        let mut blank = vec![0u8; rgba.len()];
        for page in blank.chunks_mut(4096) {
            page[0] = 1;
        }
        std::hint::black_box(&blank);
        held.push(started.elapsed().as_secs_f64() * 1000.0);
    }
    println!("drawn {:.2} ms, of which bleed {:.2}, its memory asked for {:.2}", median(whole), median(bled), median(held));
}
