//! A box under a parent that only scales is painted in rectangles scaled already, and the lengths of its style are not: its
//! background's size and place in pixels, its mask's, the borders and paddings they are held in, a gradient's stops. Each is
//! where it is in the box unscaled, times the scale. (They kept their full size: a square of 40 px in a box at half its size was
//! twice too large and past its end.)

use std::collections::HashMap;

use lilyframe_host::draw::{DrawList, ItemKind, Rect};
use lilyframe_host::images::ImageStore;
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture};

struct Pictures {
    images: ImageStore,
    keys: HashMap<u32, String>,
}

impl Textures for Pictures {
    fn texture(&mut self, _: &str, _: u32, _: u32, _: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        0
    }
}

impl Host for Pictures {
    fn glyph(&mut self, _: &str, _: f32, _: u32) -> Option<Glyph> {
        None
    }
    fn image(&mut self, key: &str, rounded: Option<(f32, f32, f32)>, shown: (f32, f32)) -> Option<ImageTexture> {
        let keys = &mut self.keys;
        self.images.image(key, rounded, shown, &mut |_, _, _, _| {
            let texture = keys.len() as u32 + 1;
            keys.insert(texture, key.to_owned());
            texture
        })
    }
    fn image_size(&self, key: &str) -> Option<(u32, u32)> {
        self.images.size(key)
    }
    fn image_size_in(&self, address: &str, width: f32, height: f32) -> Option<(f32, f32)> {
        self.images.size_in(address, width, height)
    }
    fn image_pending(&self, key: &str) -> bool {
        self.images.pending(key)
    }
    fn has_image(&self, key: &str) -> bool {
        self.images.has(key)
    }
    fn is_svg(&self, address: &str) -> bool {
        self.images.is_svg(address)
    }
    fn clipboard_set(&mut self, _: &str) {}
    fn clipboard_get(&mut self) -> Option<String> {
        None
    }
}

/// Where each picture of the page is drawn, with its clip, and the size it is worked out in (the last of its name).
fn drawn(name: &str, style: &str, transform: &str, text: &str) -> Vec<(Rect, Rect, String)> {
    let base = std::env::temp_dir().join(format!("lilyframe-scaled-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(base.join("dot.svg"), "<svg xmlns='http://www.w3.org/2000/svg' width='30' height='20'><path d='M0 0h30v20z'/></svg>").unwrap();
    let page = format!("<!doctype html><html><head><style>body {{ margin: 0 }} div {{ width: 300px; height: 200px; transform-origin: 0 0; transform: {transform} }} i {{ display: block; {style} }}</style></head><body><div><i></i>{text}</div></body></html>");
    std::fs::write(base.join("index.html"), page).unwrap();
    let opened = lilyframe_host::open_site(&base.to_string_lossy(), "index.html", 800.0, 600.0, None).unwrap();
    let mut images = ImageStore::new(opened.images);
    images.set_site(opened.site.clone());
    images.set_root(Some(&base.to_string_lossy()));
    let (mut view, mut host) = (opened.view, Pictures { images, keys: HashMap::new() });
    let mut list = DrawList::new();
    for _ in 0..40 {
        list.clear();
        view.frame(&mut host, &mut list, Rect::new(0.0, 0.0, 800.0, 600.0), 2.0).expect("a frame");
        if !view.animating() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let _ = std::fs::remove_dir_all(&base);
    let pictures = list.items.iter().filter(|i| i.kind == ItemKind::Image);
    pictures
        .map(|i| {
            let clip = if i.clip >= 0 { list.clips[i.clip as usize] } else { Rect::new(0.0, 0.0, 800.0, 600.0) };
            let size = host.keys[&i.texture].trim_end_matches("|mask").split('|').nth(2).unwrap_or_default().to_owned();
            // (Through its matrix, when it has one.)
            let at = if i.matrix > 0 { list.drawn_bounds(i.matrix, i.rect) } else { i.rect };
            (at, at.intersect(&clip), size)
        })
        .collect()
}

#[test]
fn what_a_box_shows_shrinks_and_grows_with_its_parent() {
    let square = "radial-gradient(circle at 50% 50%, red 9px, blue 12px)";
    let boxes = [
        ("sized", format!("width: 180px; height: 60px; border: 4px solid; background: {square} 20px 10px / 40px 40px no-repeat, {square} 120px 10px / 40px 40px no-repeat")),
        ("edges", format!("width: 180px; height: 60px; background: {square} right 12px bottom 8px / 40px 30px no-repeat")),
        ("natural", "width: 180px; height: 60px; background: url(dot.svg) 8px 6px no-repeat".to_owned()),
        ("origins", format!("width: 160px; height: 60px; border: 6px solid #0000; padding: 10px 14px; background: {square} no-repeat content-box, {square} no-repeat padding-box")),
        ("mask", "width: 200px; height: 80px; background: red; mask: url(dot.svg) 10px 6px / 60px 40px no-repeat".to_owned()),
        ("mask-boxes", "width: 160px; height: 60px; border: 6px solid; padding: 10px; background: red; mask: url(dot.svg) 0 0 / 100% 100% no-repeat content-box".to_owned()),
        ("stops", "width: 200px; height: 100px; background: radial-gradient(circle at 60px 40px, red 20px, blue 50px)".to_owned()),
    ];
    for (name, style) in &boxes {
        let still = drawn(&format!("{name}-1"), style, "none", "");
        assert!(!still.is_empty(), "{name}: nothing drawn");
        // (A text squashed has its box drawn through a matrix, all else in it as laid out.)
        for (kx, ky, text) in [(0.5f32, 0.5f32, ""), (2.0, 2.0, ""), (0.5, 1.5, ""), (0.5, 0.5, "text"), (0.5, 1.5, "text")] {
            let scaled = drawn(&format!("{name}-{kx}-{ky}{text}"), style, &format!("scale({kx}, {ky})"), text);
            assert_eq!(scaled.len(), still.len(), "{name} at {kx}, {ky}");
            for ((r, seen, css), (r1, seen1, css1)) in scaled.iter().zip(&still) {
                // (To the pixel of the screen each edge falls on.)
                let near = |a: &Rect, b: &Rect| {
                    [(a.x, b.x * kx), (a.right(), b.right() * kx), (a.y, b.y * ky), (a.bottom(), b.bottom() * ky)].iter().all(|(a, b)| (a - b).abs() <= 1.01)
                };
                assert!(near(r, r1) && near(seen, seen1), "{name} at {kx}, {ky}: {r:?} seen {seen:?}, unscaled {r1:?} seen {seen1:?}");
                // (What a gradient or a drawing is worked out in: its size on the page.)
                let size = |css: &str| css.split_once('x').and_then(|(w, h)| Some((w.parse::<f32>().ok()?, h.parse::<f32>().ok()?)));
                if let (Some(a), Some(b)) = (size(css), size(css1)) {
                    assert!((a.0 - b.0).abs() <= 1.5 && (a.1 - b.1).abs() <= 1.5, "{name} at {kx}, {ky}: worked out in {css}, unscaled in {css1}");
                }
            }
        }
    }
}
