//! Triangles and trapezoids made of borders, and corners where two colours meet: their oblique edges are as smooth as the
//! screen shows a line, still or turned. They were cut in strips a pixel of the page thick, their ends on whole pixels: stairs
//! of two pixels a step on a dense screen, and stripes once turned.

use std::collections::HashMap;

use lilyframe_host::draw::{DrawList, ItemKind, Rect};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture, View};

#[derive(Default)]
struct Pictures {
    named: HashMap<String, u32>,
    held: HashMap<u32, (u32, u32, Vec<u8>)>,
    sent: u32,
}

impl Textures for Pictures {
    fn texture(&mut self, key: &str, w: u32, h: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        if let Some(&texture) = self.named.get(key) {
            return texture;
        }
        let rgba = make();
        assert_eq!(rgba.len(), (w * h * 4) as usize);
        self.sent += 1;
        self.held.insert(self.sent, (w, h, rgba));
        self.named.insert(key.to_owned(), self.sent);
        self.sent
    }
    fn forget_texture(&mut self, key: &str) {
        if let Some(texture) = self.named.remove(key) {
            self.held.remove(&texture);
        }
    }
}

impl Host for Pictures {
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

fn opened(name: &str, body: &str) -> (View, Pictures) {
    let base = std::env::temp_dir().join(format!("lilyframe-oblique-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(base.join("index.html"), format!("<!doctype html><html><head><style>body {{ margin: 0 }} i {{ position: absolute; width: 0; height: 0; border: 0 solid #0000 }} @keyframes w {{ from {{ border-left-width: 20px }} to {{ border-left-width: 90px }} }}</style></head><body>{body}</body></html>")).unwrap();
    let mut view = lilyframe_host::open_site(&base.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap().view;
    view.motion_virtual_clock = true;
    let _ = std::fs::remove_dir_all(&base);
    (view, Pictures::default())
}

fn frame(view: &mut View, host: &mut Pictures, scale: f32) -> DrawList {
    let mut list = DrawList::new();
    view.frame(host, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), scale).expect("a frame");
    assert!(list.items.iter().all(|i| i.kind != ItemKind::Image || host.held.contains_key(&i.texture)), "a picture given back in its frame");
    list
}

/// The colour the list shows at the middle of a pixel, on white: rectangles, and pictures a pixel to a pixel.
fn shown(list: &DrawList, host: &Pictures, (x, y): (u32, u32), scale: f32) -> [f32; 3] {
    let (x, y) = ((x as f32 + 0.5) / scale, (y as f32 + 0.5) / scale);
    let mut under = [255.0f32; 3];
    for item in &list.items {
        let r = item.rect;
        if !(x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h) {
            continue;
        }
        let [red, green, blue, mut alpha] = item.rgba.to_be_bytes().map(f32::from);
        match item.kind {
            ItemKind::Rect => {}
            ItemKind::Image => {
                let (w, h, rgba) = &host.held[&item.texture];
                let at = |from: f32, size: f32, n: u32| ((from / size * n as f32) as u32).min(n - 1);
                alpha *= f32::from(rgba[((at(y - r.y, r.h, *h) * w + at(x - r.x, r.w, *w)) * 4 + 3) as usize]) / 255.0;
            }
            _ => continue,
        }
        for (u, c) in under.iter_mut().zip([red, green, blue]) {
            *u += (c - *u) * alpha / 255.0;
        }
    }
    under
}

/// How much of a pixel is in a polygon of the page (its corners clockwise), 0 to 1.
fn covered(polygon: &[(f32, f32)], (px, py): (u32, u32), scale: f32) -> f32 {
    const N: u32 = 12;
    let inside = |x: f32, y: f32| {
        polygon.iter().zip(polygon.iter().cycle().skip(1)).all(|(a, b)| (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0) >= 0.0)
    };
    let sub = |p: u32, i: u32| (p as f32 + (i as f32 + 0.5) / N as f32) / scale;
    (0..N * N).filter(|i| inside(sub(px, i % N), sub(py, i / N))).count() as f32 / (N * N) as f32
}

#[test]
fn an_oblique_side_covers_each_pixel_as_much_as_its_shape_does() {
    let red = "border-bottom-color: #f00";
    let shapes: [(&str, String, Vec<(f32, f32)>); 5] = [
        ("triangle", format!("border-width: 0 60px 108px; {red}"), vec![(100.0, 50.0), (160.0, 158.0), (40.0, 158.0)]),
        ("trapezoid", format!("border-width: 0 20px 108px; width: 80px; {red}"), vec![(60.0, 50.0), (140.0, 50.0), (160.0, 158.0), (40.0, 158.0)]),
        ("flat", format!("border-width: 0 90px 20px 30px; {red}"), vec![(70.0, 50.0), (160.0, 70.0), (40.0, 70.0)]),
        ("rightwards", "border-width: 40px 0 70px 90px; border-left-color: #f00".to_owned(), vec![(40.0, 50.0), (130.0, 90.0), (40.0, 160.0)]),
        ("leftwards", "border-width: 40px 90px 70px 0; border-right-color: #f00".to_owned(), vec![(130.0, 50.0), (130.0, 160.0), (40.0, 90.0)]),
    ];
    for (name, style, polygon) in shapes {
        for scale in [1.0f32, 2.0] {
            let (mut view, mut host) = opened(&format!("{name}-{scale}"), &format!("<i style='left: 40px; top: 50px; {style}'></i>"));
            let list = frame(&mut view, &mut host, scale);
            let mut worst = 0.0f32;
            for (x, y) in (0..(170.0 * scale) as u32).flat_map(|y| (0..(170.0 * scale) as u32).map(move |x| (x, y))) {
                // (Red on white: its green is what is left of the white.)
                worst = worst.max((shown(&list, &host, (x, y), scale)[1] / 255.0 - (1.0 - covered(&polygon, (x, y), scale))).abs());
            }
            println!("{name} at {scale}: a pixel is wrong by {:.0} % at most, {} items", worst * 100.0, list.items.len());
            assert!(worst <= 0.07, "{name} at {scale}: a pixel is wrong by {:.0} %", worst * 100.0);
        }
    }
}

/// Four opaque colours: they meet on the corners' diagonals, and nothing of what is under shows between two of them.
#[test]
fn two_colours_meet_without_a_gap() {
    let (mut view, mut host) = opened("four", "<i style='left: 20px; top: 20px; width: 90px; height: 60px; border: 30px solid; border-color: #f00 #0f0 #00f #ff0'></i>");
    let list = frame(&mut view, &mut host, 2.0);
    for i in 0..60 {
        // (Along the diagonal from the top left corner: red, yellow, or between them. White has as much blue as red.)
        for x in [40 + i, (40 + i as i32 - 1).max(40) as u32] {
            let [r, g, b] = shown(&list, &host, (x, 40 + i), 2.0);
            assert!(b <= 1.0 && r >= 254.0 && g <= 255.0, "{x}, {}: {r} {g} {b}", 40 + i);
        }
    }
}

/// Turned, a side is one picture: no strip has edges of its own.
#[test]
fn a_turned_triangle_is_one_picture() {
    let (mut view, mut host) = opened("turned", "<i style='left: 40px; top: 50px; border-width: 0 60px 108px; border-bottom-color: #f00; transform: rotate(9deg)'></i>");
    let list = frame(&mut view, &mut host, 2.0);
    let red: Vec<_> = list.items.iter().filter(|i| i.rgba == 0xFF00_00FF).map(|i| i.kind).collect();
    assert_eq!(red, [ItemKind::Image]);
}

/// 80 triangles, one of them another at each frame: none is let go of while it is drawn, the others are drawn as they were.
#[test]
fn many_triangles_keep_their_pictures() {
    let still: String = (0..80).map(|i| format!("<i style='left: {}px; top: {}px; border-width: 0 {}px {}px; border-bottom-color: #f00'></i>", i * 4, i, 5 + i % 40, 6 + i)).collect();
    let (mut view, mut host) = opened("many", &format!("{still}<i style='left: 0; top: 0; border-width: 0 20px 40px 20px; border-bottom-color: #00f; animation: w 1s linear both'></i>"));
    for _ in 0..3 {
        frame(&mut view, &mut host, 2.0);
    }
    let sent = host.sent;
    for _ in 0..30 {
        frame(&mut view, &mut host, 2.0);
    }
    println!("{} sent in 30 frames, {} held", host.sent - sent, host.held.len());
    assert!(host.sent - sent <= 60 && host.held.len() <= 180, "{} sent in 30 frames, {} held", host.sent - sent, host.held.len());
}
