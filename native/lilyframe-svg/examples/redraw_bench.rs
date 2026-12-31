//! What a drawing as large as a window costs while its shapes move, drawn whole and drawn from the picture before
//! (`render_from`), and that both are the same: `cargo run --release --example redraw_bench`.
use std::time::Instant;

fn main() {
    let svg = |n: usize, every: usize| {
        let shapes: String = (0..84)
            .map(|i| {
                let by = if i % every == 0 { (n as f64 / 7.0 + i as f64).sin() * 20.0 } else { 0.0 };
                let (x, y) = (20 + i % 12 * 100, 40 + i / 12 * 90);
                format!(r##"<path d="M{x} {y}c20-40 60-40 80 0s-60 60-80 0z" fill="hsl({},70%,55%)" stroke="#223" stroke-width="2" transform="translate({by:.3} 0)"/>"##, i * 9)
            })
            .collect();
        format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="1280" height="780" viewBox="0 0 1280 780">{shapes}</svg>"#)
    };
    let (w, h) = (2560u32, 1560u32);
    let median = |mut v: Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    for (name, every) in [("one shape in six", 6), ("all of them", 1)] {
        let (mut whole, mut again, mut bled) = (Vec::new(), Vec::new(), Vec::new());
        let mut kept = None;
        for n in 0..40 {
            let text = svg(n, every);
            let started = Instant::now();
            let mut picture = lilyframe_svg::on_this_thread(|| lilyframe_svg::render_in(&text, w, h, 1280.0, 780.0)).expect("drawn");
            whole.push(started.elapsed().as_secs_f64() * 1000.0);
            let started = Instant::now();
            let drawn = lilyframe_svg::on_this_thread(|| lilyframe_svg::render_from(&text, w, h, 1280.0, 780.0, kept.take())).expect("drawn");
            again.push(started.elapsed().as_secs_f64() * 1000.0);
            assert!(drawn.pixels() == &picture[..], "the same picture");
            kept = Some(drawn);
            let started = Instant::now();
            lilyframe_svg::bleed(w as usize, h as usize, &mut picture);
            bled.push(started.elapsed().as_secs_f64() * 1000.0);
        }
        println!("{name}: drawn whole {:.2} ms on one thread (of which bleed {:.2}), from the one before {:.2}", median(whole), median(bled), median(again));
    }
}
