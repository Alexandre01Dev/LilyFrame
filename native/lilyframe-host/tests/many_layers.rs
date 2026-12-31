//! A box with more pictures than eight (a night sky of 24 stars, each a gradient, over a glow and the sky's own): a node kept
//! its last eight, so each layer drawn past them let go of one drawn a moment before in the same frame. The graphics card drew
//! what its texture had become since: white, or another layer's; and every frame made the lot again.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use lilyframe_host::draw::{DrawList, ItemKind, Rect};
use lilyframe_host::images::ImageStore;
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture, View};

struct Pictures {
    images: ImageStore,
    /// The textures not given back, and their keys.
    held: HashMap<u32, String>,
    sent: u32,
    /// Those asked for by a name of their own (a shape's coverage).
    named: HashMap<String, u32>,
}

impl Textures for Pictures {
    fn texture(&mut self, key: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        if let Some(&texture) = self.named.get(key) {
            return texture;
        }
        make();
        self.sent += 1;
        self.held.insert(self.sent, key.to_owned());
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
    fn image(&mut self, key: &str, rounded: Option<(f32, f32, f32)>, shown: (f32, f32)) -> Option<ImageTexture> {
        let Pictures { images, held, sent, .. } = self;
        images.image(key, rounded, shown, &mut |_, _, _, _| {
            *sent += 1;
            held.insert(*sent, key.to_owned());
            *sent
        })
    }
    fn image_size(&self, key: &str) -> Option<(u32, u32)> {
        self.images.size(key)
    }
    fn image_pending(&self, key: &str) -> bool {
        self.images.pending(key)
    }
    fn image_stays(&self) -> Option<u64> {
        self.images.stays()
    }
    fn image_again(&mut self, texture: u32, stays: u64) -> bool {
        self.images.again(texture, stays)
    }
    fn forget_image(&mut self, key: &str) {
        for texture in self.images.forget(key) {
            self.held.remove(&texture);
        }
    }
    fn raster_unwanted(&mut self, key: &str) {
        self.images.unwanted(key);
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

/// 24 stars, a glow and a sky: 26 layers, `glow` the colour of the middle one.
fn night(glow: &str) -> String {
    let star = |i: u32| format!("radial-gradient(circle at {}% {}%, #fff 1px, #fff0 2px)", 3 + i * 37 % 94, 4 + i * 53 % 90);
    let stars: Vec<String> = (0..24).map(star).collect();
    format!("{}, radial-gradient(52% 46% at 74% 24%, {glow}, transparent), linear-gradient(#0a2738, #11474f 55%, #1c6b70)", stars.join(", "))
}

fn opened(name: &str, style: &str) -> (View, Pictures) {
    opened_with(name, style, "<div id=sky></div><div id=other></div>")
}

fn opened_with(name: &str, style: &str, body: &str) -> (View, Pictures) {
    let base = std::env::temp_dir().join(format!("lilyframe-layers-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(base.join("index.html"), format!("<!doctype html><html><head><style>body {{ margin: 0 }}\n{style}</style></head><body>{body}</body></html>")).unwrap();
    let opened = lilyframe_host::open_site(&base.to_string_lossy(), "index.html", 800.0, 600.0, None).unwrap();
    let mut images = ImageStore::new(opened.images);
    images.set_site(opened.site.clone());
    let mut view = opened.view;
    view.motion_virtual_clock = true;
    let _ = std::fs::remove_dir_all(&base);
    (view, Pictures { images, held: HashMap::new(), sent: 0, named: HashMap::new() })
}

/// A frame, none of whose textures was given back while it was made; and how many gradients it draws.
fn frame(view: &mut View, host: &mut Pictures, name: &str, n: u32) -> usize {
    let mut list = DrawList::new();
    host.images.begin_frame();
    view.frame(host, &mut list, Rect::new(0.0, 0.0, 800.0, 600.0), 2.0).expect("a frame");
    let drawn: Vec<u32> = list.items.iter().filter(|i| i.kind == ItemKind::Image).map(|i| i.texture).collect();
    let gone = drawn.iter().filter(|t| !host.held.contains_key(t)).count();
    assert_eq!(gone, 0, "{name}, frame {n}: of {} pictures drawn, {gone} were given back before the frame was sent", drawn.len());
    let keys: std::collections::HashSet<&String> = drawn.iter().map(|t| &host.held[t]).collect();
    keys.len()
}

const MOVES: &str = "@property --r { syntax: '<length>'; inherits: false; initial-value: 10px } @keyframes grow { from { --r: 10px } to { --r: 90px } }\
    @property --glow { syntax: '<color>'; inherits: false; initial-value: #ffcf5c } @keyframes glow { from { --glow: #ffcf5c } to { --glow: #f58bb4 } }";

#[test]
fn every_layer_of_a_box_is_drawn_with_its_own_picture() {
    // (Made at once, and by workers.)
    for (name, size) in [("small", "width: 60px; height: 50px"), ("large", "width: 384px; height: 440px")] {
        let (mut view, mut host) = opened(name, &format!("#sky {{ {size}; background: {} }}", night("#ffcf5c88")));
        let started = Instant::now();
        let mut n = 0;
        loop {
            let drawn = frame(&mut view, &mut host, name, n);
            n += 1;
            if n > 3 && !view.animating() {
                assert_eq!(drawn, 26, "{name}");
                break;
            }
            assert!(started.elapsed() < Duration::from_secs(20), "{name}: still {drawn} of 26 after {n} frames: {}", view.animating_why());
            std::thread::sleep(Duration::from_millis(3));
        }
        // At rest, none is made again.
        let sent = host.sent;
        for more in 0..5 {
            assert_eq!(frame(&mut view, &mut host, name, n + more), 26, "{name}");
        }
        assert_eq!(host.sent, sent, "{name}: made again at rest");
    }
}

/// One layer of the box changes at each frame, and another box's gradient too: the 25 others stay what they are.
#[test]
fn a_layer_that_changes_leaves_the_others_as_they_are() {
    let style = format!(
        "{MOVES} #sky {{ width: 60px; height: 50px; animation: glow 1s linear both; background: {} }}\
         #other {{ width: 100px; height: 60px; animation: grow 1s linear both; background: radial-gradient(circle, red, blue var(--r)) }}",
        night("var(--glow)")
    );
    let (mut view, mut host) = opened("one-changes", &style);
    for n in 0..5 {
        frame(&mut view, &mut host, "one-changes", n);
    }
    let sent = host.sent;
    for n in 5..45 {
        assert_eq!(frame(&mut view, &mut host, "one-changes", n), 27, "frame {n}");
    }
    let each = f64::from(host.sent - sent) / 40.0;
    println!("{each} pictures sent a frame, {} textures held", host.held.len());
    assert!(each <= 2.0, "{each} pictures sent a frame for two that change");
    assert!(host.held.len() <= 64, "{} textures held", host.held.len());
}

/// 60 boxes, each cut by a shape of its own, on a page that keeps the last 48 shapes: none is let go of while it is drawn, and
/// one that changes has the others drawn as they were.
#[test]
fn every_shape_of_a_page_is_cut_by_its_own_picture() {
    let boxes: String = (0..60).map(|i| format!("<i style='clip-path: polygon({}% 0, 100% {}%, 0 100%)'></i>", i + 5, 95 - i)).collect();
    let style = "i { float: left; width: 40px; height: 30px; background: #c33 } @keyframes w { from { width: 40px } to { width: 70px } } i:first-child { animation: w 1s linear both }";
    let (mut view, mut host) = opened_with("shapes", style, &boxes);
    assert_eq!(frame(&mut view, &mut host, "shapes", 0), 60);
    frame(&mut view, &mut host, "shapes", 1);
    let sent = host.sent;
    for n in 2..32 {
        assert_eq!(frame(&mut view, &mut host, "shapes", n), 60, "frame {n}");
    }
    println!("{} shapes sent in 30 frames, {} textures held", host.sent - sent, host.held.len());
    assert!(host.sent - sent <= 40, "{} shapes sent in 30 frames, where one changes", host.sent - sent);
    assert!(host.held.len() <= 64, "{} textures held", host.held.len());
}
