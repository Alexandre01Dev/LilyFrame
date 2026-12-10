//! Kassina's effects, drawn natively from a page to pixels by the CPU renderer (the window's page as FrogLight's
//! `--cpu` draws it): `-webkit-line-clamp`, repeating gradients, a transformation
//! animated with a cubic Bézier, an inline svg's dash animated (its maquette's `ktongue`). The backdrop is tests/
//! kassina_backdrop.rs's: this renderer draws none yet. Needs Windows' fonts for
//! the text of line-clamp (skipped elsewhere).

use super::*;

/// A page drawn at the moments asked for (`frames`: the view's frame counts, 60 a second on its virtual clock, the
/// page's animations started at the first, 0): each moment's pixels, 0x00RRGGBB.
fn drawn_at(html: &str, width: i32, height: i32, frames: &[u64]) -> Vec<Frame> {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("froglight-kassina-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), html).unwrap();
    let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", width as f64, height as f64, Some(ViewOptions::default()))
        .expect("the page");
    let mut host = CpuHost {
        scale: 1.0,
        textures: HashMap::new(),
        keyed: HashMap::new(),
        next: 0,
        glyphs: HashMap::new(),
        images: ImageStore::new(std::mem::take(&mut opened.images)),
        clipboard: None,
    };
    host.images.set_site(opened.site.clone());
    let mut view = opened.view;
    view.motion_virtual_clock = true;
    let mut out = Vec::new();
    for &at in frames {
        view.frames = at;
        let mut list = DrawList::new();
        host.images.begin_frame();
        view.frame(&mut host, &mut list, Rect::new(0.0, 0.0, width as f32, height as f32), 1.0).expect("a frame");
        let mut frame = Frame { w: width, h: height, px: vec![0; (width * height) as usize] };
        Raster { list: &list, host: &host, scale: 1.0, rows: lilyframe_svg::coverage_rows(), runs: true }.draw(&mut frame);
        out.push(frame);
    }
    std::fs::remove_dir_all(&dir).ok();
    out
}

fn rgb(f: &Frame, x: i32, y: i32) -> (i32, i32, i32) {
    let p = f.px[(y * f.w + x) as usize];
    (((p >> 16) & 0xFF) as i32, ((p >> 8) & 0xFF) as i32, (p & 0xFF) as i32)
}

fn near(a: (i32, i32, i32), b: (i32, i32, i32), by: i32) -> bool {
    (a.0 - b.0).abs() <= by && (a.1 - b.1).abs() <= by && (a.2 - b.2).abs() <= by
}

#[test]
fn repeating_gradients_repeat_their_stops() {
    let page = "<!DOCTYPE html><html><body style=\"margin:0\">\
        <div style=\"width:48px;height:10px;background:repeating-linear-gradient(90deg, rgb(255,0,0) 0 6px, rgb(0,0,255) 6px 12px)\"></div>\
        <div style=\"width:40px;height:40px;background:repeating-radial-gradient(circle at 0 0, rgb(255,0,0) 0 5px, rgb(0,0,255) 5px 10px)\"></div>\
        <div style=\"width:48px;height:20px;background:repeating-linear-gradient(-45deg, rgb(0,128,0) 0 6px, color-mix(in srgb, rgb(0,128,0) 30%, white) 6px 12px)\"></div>\
        </body></html>";
    let f = &drawn_at(page, 60, 80, &[0])[0];
    // Linear: 6 px red, 6 px blue, again and again.
    for (x, red) in [(3, true), (9, false), (15, true), (21, false), (39, true), (45, false)] {
        let want = if red { (255, 0, 0) } else { (0, 0, 255) };
        assert_eq!(rgb(f, x, 5), want, "at x {x}");
    }
    // Radial from the corner: rings of 5 px (the pixel's centre at 2.5, 7.5, 12.5, 17.5 px from it).
    for (x, red) in [(2, true), (7, false), (12, true), (17, false)] {
        let want = if red { (255, 0, 0) } else { (0, 0, 255) };
        assert_eq!(rgb(f, x, 10), want, "ring at x {x}");
    }
    // Kassina's stripes, -45deg, a colour-mix() stop: both colours, along a row.
    let row: Vec<(i32, i32, i32)> = (0..48).map(|x| rgb(f, x, 60)).collect();
    assert!(row.iter().any(|&c| near(c, (0, 128, 0), 2)), "{row:?}");
    assert!(row.iter().any(|&c| near(c, (179, 217, 179), 3)), "30 % green over white: {row:?}");
}

#[test]
fn webkit_line_clamp_keeps_its_lines() {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    let text = "word ".repeat(80);
    let page = format!(
        "<!DOCTYPE html><html><body style=\"margin:0;font:16px/20px Arial;color:black\">\
         <p id=two style=\"margin:0;width:100px;display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:2;overflow:hidden\">{text}</p>\
         <p style=\"margin:0;height:20px;background:rgb(0,0,255)\"></p>\
         <p id=three style=\"margin:0;width:100px;display:-webkit-box;-webkit-box-orient:vertical;-webkit-line-clamp:3;overflow:hidden\">{text}</p>\
         <p style=\"margin:0;height:20px;background:rgb(0,0,255)\"></p></body></html>"
    );
    let f = &drawn_at(&page, 120, 200, &[0])[0];
    let inked = |y: i32| (0..100).any(|x| rgb(f, x, y).0 < 128);
    // Two lines (40 px), then the blue bar right under them: the rest of the text is not laid out below.
    assert!(inked(10) && inked(30), "two lines of text");
    assert_eq!(rgb(f, 50, 45), (0, 0, 255), "the bar right after two lines");
    // Three lines (60 px) after it, then the second bar.
    assert!(inked(70) && inked(90) && inked(110), "three lines of text");
    assert_eq!(rgb(f, 50, 125), (0, 0, 255), "the bar right after three lines");
    assert!(!(140..200).any(inked), "nothing past them");
}

#[test]
fn a_transformation_moves_with_its_cubic_bezier() {
    // Kassina's `kpop`: translate() and scale() together, `cubic-bezier(.2, .8, .2, 1)`, kept at its end.
    let page = "<!DOCTYPE html><html><head><style>\
        @keyframes move { from { transform: translate(0, 0) scale(1) } to { transform: translate(40px, 0) scale(2) } }\
        #b { position: absolute; left: 10px; top: 10px; width: 10px; height: 10px; background: rgb(255, 0, 0);\
             animation: move 1000ms cubic-bezier(.2, .8, .2, 1) forwards }\
        </style></head><body style=\"margin:0\"><div id=b></div></body></html>";
    // At 0, 250 ms, 500 ms and 2 s (the virtual clock: 60 frames a second).
    let frames = drawn_at(page, 80, 40, &[0, 15, 30, 120]);
    for (frame, ms) in frames.iter().zip([0.0, 250.0, 500.0, 2000.0]) {
        let p = bezier(0.2, 0.8, 0.2, 1.0, (ms / 1000.0f64).min(1.0));
        // Scaled about its centre (15, 15) by 1 + p, moved by 40p: from 10 + 35p, 10 (1 + p) wide.
        let (left, width) = (10.0 + 35.0 * p, 10.0 * (1.0 + p));
        let red: Vec<i32> = (0..80).filter(|&x| rgb(frame, x, 15) == (255, 0, 0)).collect();
        let (first, last) = (*red.first().expect("the box drawn") as f64, *red.last().unwrap() as f64);
        assert!((first - left).abs() <= 1.0 && (last + 1.0 - (left + width)).abs() <= 1.0, "at {ms} ms (p {p:.3}): {first}..{last}, want {left:.1} + {width:.1}");
    }
    // Not linear: at 250 ms the curve is past half way already.
    assert!(bezier(0.2, 0.8, 0.2, 1.0, 0.25) > 0.5);
}

/// A cubic Bézier timing function's output at `x` (CSS Easing 1 §2.2), its curve's t found by halving.
fn bezier(x1: f64, y1: f64, x2: f64, y2: f64, x: f64) -> f64 {
    let at = |a: f64, b: f64, t: f64| 3.0 * a * t * (1.0 - t) * (1.0 - t) + 3.0 * b * t * t * (1.0 - t) + t * t * t;
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..60 {
        let mid = (low + high) / 2.0;
        if at(x1, x2, mid) < x { low = mid } else { high = mid }
    }
    at(y1, y2, (low + high) / 2.0)
}

#[test]
fn an_inline_svg_dash_animates_as_the_page_runs() {
    // Kassina's mascot sticks its tongue out: `ktongue` (stroke-dashoffset and opacity) on a path of an inline svg.
    let page = "<!DOCTYPE html><html><head><style>\
        .kf-tg{stroke-dasharray:26;stroke-dashoffset:26;animation:ktongue 5s ease-in-out infinite}\
        @keyframes ktongue{0%,62%,78%,100%{stroke-dashoffset:26;opacity:0}66%{stroke-dashoffset:0;opacity:1}72%{stroke-dashoffset:0;opacity:1}}\
        </style></head><body style=\"margin:0\"><svg width=\"40\" height=\"40\" viewBox=\"0 0 40 40\" style=\"display:block\">\
        <path class=\"kf-tg\" d=\"M4 20 L30 20\" stroke=\"#ff0000\" stroke-width=\"8\"/></svg></body></html>";
    // 1 s, 3.5 s (out), 3.2 s (half out), 6 s (in again, the next cycle).
    let frames = drawn_at(page, 40, 40, &[0, 60, 210, 192, 360]);
    let white = (255, 255, 255);
    assert_eq!((rgb(&frames[1], 8, 20), rgb(&frames[1], 25, 20)), (white, white), "hidden at 1 s");
    assert_eq!((rgb(&frames[2], 6, 20), rgb(&frames[2], 28, 20)), ((255, 0, 0), (255, 0, 0)), "out at 3.5 s");
    let half = rgb(&frames[3], 8, 20);
    assert!(near(half, (255, 128, 128), 8), "half opaque at 3.2 s: {half:?}");
    assert_eq!(rgb(&frames[3], 26, 20), white, "and half way out");
    assert_eq!(rgb(&frames[4], 8, 20), white, "back in at 6 s");
}
