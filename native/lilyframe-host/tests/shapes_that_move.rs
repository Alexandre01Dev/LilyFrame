//! The shapes boxes are cut by (`clip-path`), on a page that scrolls by fractions of a pixel: their rasters are not made again at
//! each picture, and are those of a page at rest once it stands still.

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture, View};
use std::collections::HashMap;

/// The textures it has, and all those made, by their names and pixels.
#[derive(Default)]
struct Kept {
    has: HashMap<String, u32>,
    made: Vec<(String, u32)>,
}

impl Textures for Kept {
    fn texture(&mut self, key: &str, width: u32, height: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        if let Some(&t) = self.has.get(key) {
            return t;
        }
        assert_eq!(make().len(), width as usize * height as usize * 4, "{key}");
        self.made.push((key.to_owned(), width * height));
        self.has.insert(key.to_owned(), self.made.len() as u32);
        self.made.len() as u32
    }
    fn forget_texture(&mut self, key: &str) {
        self.has.remove(key);
    }
}

impl Host for Kept {
    fn glyph(&mut self, _: &str, _: f32, _: u32) -> Option<Glyph> {
        None
    }
    fn image(&mut self, _: &str, _: Option<(f32, f32, f32)>, _: (f32, f32)) -> Option<ImageTexture> {
        None
    }
    fn image_size(&self, _: &str) -> Option<(u32, u32)> {
        None
    }
    fn has_image(&self, _: &str) -> bool {
        false
    }
    fn is_svg(&self, _: &str) -> bool {
        false
    }
    fn clipboard_set(&mut self, _: &str) {}
    fn clipboard_get(&mut self) -> Option<String> {
        None
    }
}

fn page(name: &str, clip: &str) -> View {
    let base = std::env::temp_dir().join(format!("lilyframe-shapes-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    let html = format!("<!doctype html><style>body {{ margin: 0; height: 9000px }} div {{ {clip}; background: #0a0 }}</style><div></div>");
    std::fs::write(base.join("index.html"), html).unwrap();
    let opened = lilyframe_host::open_site(&base.to_string_lossy(), "index.html", 400.0, 500.0, None).unwrap();
    let _ = std::fs::remove_dir_all(base);
    opened.view
}

fn draw(view: &mut View, host: &mut Kept, y: f32) -> DrawList {
    view.set_scroll_y(y);
    let mut list = DrawList::new();
    view.frame(host, &mut list, Rect::new(0.0, 0.0, 400.0, 500.0), 2.0).expect("a frame");
    list
}

#[test]
fn a_shape_scrolled_by_fractions_of_a_pixel_is_made_once() {
    let clip = "width: 200px; height: 200px; margin-top: 260px; clip-path: polygon(50% 0, 100% 100%, 0 100%)";
    let (mut view, mut host) = (page("small", clip), Kept::default());
    for step in 0..40 {
        let list = draw(&mut view, &mut host, step as f32 * 3.37);
        assert!(list.items.iter().any(|i| i.texture != 0), "drawn at each step");
    }
    // (As it stands at the first, then its box's own.)
    assert!(host.made.len() <= 3, "{} made in 40 pictures", host.made.len());
    // At rest: the raster of a page that never moved.
    std::thread::sleep(std::time::Duration::from_millis(130));
    let at = 39.0 * 3.37;
    draw(&mut view, &mut host, at);
    draw(&mut view, &mut host, at);
    let (mut still, mut other) = (page("still", clip), Kept::default());
    draw(&mut still, &mut other, at);
    draw(&mut still, &mut other, at);
    assert_eq!(host.made.last(), other.made.last(), "the last one made");
}

#[test]
fn a_shape_larger_than_the_window_is_drawn_in_parts() {
    // (froglet.run's: all but a corner of its box, reaching far past it.)
    let clip = "width: 300px; height: 2400px; clip-path: polygon(-900px -900px, 1300px -900px, 1300px 3000px, 210px 3000px, 210px 161.5px, -900px 161.5px)";
    let (mut view, mut host) = (page("large", clip), Kept::default());
    for step in 0..40 {
        let list = draw(&mut view, &mut host, step as f32 * 7.13);
        assert!(list.items.iter().filter(|i| i.rgba == 0xFFFF_FFFF).count() > 1, "its flat squares, step {step}");
    }
    let largest = host.made.iter().map(|(_, pixels)| *pixels).max().unwrap_or(0);
    assert!(largest <= 400_000, "{largest} pixels in one texture, where the shape has {}", 928 * 2 * 1056);
}

/// The same at each step of a long scroll, another raster each time: those gone by are given back, whatever their number.
#[test]
fn a_large_shape_s_rasters_gone_by_are_not_kept() {
    let clip = "width: 300px; height: 2400px; clip-path: polygon(-900px -900px, 1300px -900px, 1300px 3000px, 210px 3000px, 210px 161.5px, -900px 161.5px)";
    let (mut view, mut host) = (page("long", clip), Kept::default());
    let mut most = 0;
    for step in 0..120 {
        draw(&mut view, &mut host, step as f32 * 7.13);
        let held = host.made.iter().enumerate().filter(|(i, (key, _))| host.has.get(key) == Some(&(*i as u32 + 1))).map(|(_, (_, pixels))| u64::from(*pixels)).sum::<u64>();
        most = most.max(held);
    }
    let largest = host.made.iter().map(|(_, pixels)| u64::from(*pixels)).max().unwrap_or(0);
    println!("{} made, {largest} pixels the largest, {most} held at most", host.made.len());
    assert!(most <= (1 << 20) + 2 * largest, "{most} pixels held, of {} rasters", host.made.len());
}

/// Put together again, the parts of a shape are its raster, wherever it starts in a pixel.
#[test]
fn a_shape_s_parts_are_its_raster() {
    for (n, phase) in [0.0, 0.18695, 0.3772, 0.5, 0.858_978].into_iter().enumerate() {
        let (w, h) = (1408u32, 928u32);
        let svg = format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" preserveAspectRatio=\"none\" viewBox=\"-144 {} {} {}\"><polygon fill=\"#fff\" points=\"-3000,-4000 6000,-4000 6000,6000 310.4,6000 290,161.5 -3000,140 \"/></svg>",
            -88.0 - phase,
            f64::from(w) / 2.0,
            f64::from(h) / 2.0
        );
        let whole = lilyframe_host::svg::render(&svg, w, h).unwrap();
        let parts = lilyframe_host::svg::plain::parts(&svg, w, h, 0.0, 0.0).expect("mostly flat");
        let mut again = vec![0u8; whole.len()];
        let row = |x: u32, y: u32| (y as usize * w as usize + x as usize) * 4;
        for &([x, y, wide, high], rgba) in &parts.flat {
            for line in y..y + high {
                again[row(x, line)..row(x, line) + wide as usize * 4].as_chunks_mut::<4>().0.fill(rgba.to_be_bytes());
            }
        }
        for &([x, y, wide, high], [left, top]) in &parts.crossed {
            for line in 0..high {
                let from = ((top + line) as usize * parts.width as usize + left as usize) * 4;
                again[row(x, y + line)..row(x, y + line) + wide as usize * 4].copy_from_slice(&parts.pixels[from..from + wide as usize * 4]);
            }
        }
        let differs = whole.as_chunks::<4>().0.iter().zip(again.as_chunks::<4>().0).filter(|(a, b)| a[3] != b[3] || a[3] != 0 && a != b).count();
        assert_eq!(differs, 0, "phase {n}: pixels that differ");
    }
}
