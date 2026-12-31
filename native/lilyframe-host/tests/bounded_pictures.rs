//! A page of a few words may name any length: a border of 2,147,483,647 pixels, a gradient's tile of 1e38. What is drawn of it is
//! what a window shows, not what it names. Each page here is opened, drawn and scrolled as FrogLight does (the real store of
//! pictures, no window), in a program that ends itself past 400 MB: on 31 December 2026 one of them took 22 GB, and the Mac
//! with it.

use lilyframe_host::draw::{DrawList, ItemKind, Rect};
use lilyframe_host::images::ImageStore;
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture, View};
use lilyframe_host::{Pointer, PointerKind};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// The system's allocator, that ends the program rather than let it hold more than `MOST`: whatever a page asks, the machine
/// the tests run on keeps its memory.
struct Capped;
static HELD: AtomicUsize = AtomicUsize::new(0);
const MOST: usize = 400 << 20;

fn took(bytes: usize) {
    if HELD.fetch_add(bytes, Relaxed) + bytes > MOST {
        // (Nothing here may allocate: the page's name was printed before.)
        std::process::abort();
    }
}

// SAFETY: each call is passed on to the system's allocator as it is.
unsafe impl GlobalAlloc for Capped {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        took(layout.size());
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        HELD.fetch_sub(layout.size(), Relaxed);
        unsafe { System.dealloc(at, layout) }
    }
    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        if size > layout.size() {
            took(size - layout.size());
        } else {
            HELD.fetch_sub(layout.size() - size, Relaxed);
        }
        unsafe { System.realloc(at, layout, size) }
    }
}

#[global_allocator]
static CAPPED: Capped = Capped;

struct Pictures {
    images: ImageStore,
    uploads: u32,
}

impl Textures for Pictures {
    fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        self.uploads += 1;
        self.uploads
    }
}

impl Host for Pictures {
    fn glyph(&mut self, _: &str, _: f32, codepoint: u32) -> Option<Glyph> {
        (codepoint != ' ' as u32).then_some(Glyph { texture: 7, width: 8.0, height: 11.0, bearing_x: 0.0, bearing_y: 11.0, uv: Rect::new(0.0, 0.0, 1.0, 1.0) })
    }
    fn image(&mut self, key: &str, rounded: Option<(f32, f32, f32)>, shown: (f32, f32)) -> Option<ImageTexture> {
        let uploads = &mut self.uploads;
        self.images.image(key, rounded, shown, &mut |_, _, _, _| {
            *uploads += 1;
            *uploads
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

fn opened(name: &str, page: &str) -> (std::path::PathBuf, View, Pictures) {
    let base = std::env::temp_dir().join(format!("lilyframe-bounded-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(base.join("index.html"), format!("<!doctype html><meta charset=utf-8>{page}<p>end")).unwrap();
    let opened = lilyframe_host::open_site(&base.to_string_lossy(), "index.html", 800.0, 600.0, None).unwrap();
    let mut images = ImageStore::new(opened.images);
    images.set_site(opened.site.clone());
    (base, opened.view, Pictures { images, uploads: 0 })
}

/// The page's picture in a window of 800 by 600, at `scale`.
fn drawn(view: &mut View, host: &mut Pictures, scale: f32) -> DrawList {
    let mut list = DrawList::new();
    host.images.begin_frame();
    view.frame(host, &mut list, Rect::new(0.0, 0.0, 800.0, 600.0), scale).expect("a frame");
    list
}

/// How many items each of the page's pictures has: at rest, at a screen of two pixels a point, scrolled as far as it goes.
fn most_items(name: &str, page: &str) -> usize {
    println!("{name}");
    let (base, mut view, mut host) = opened(name, page);
    let mut most = 0;
    // (Twice at rest: what a worker makes is there at the second.)
    for (scale, notches) in [(1.0, 0.0), (1.0, 0.0), (2.0, 0.0), (1.0, -1e9), (1.0, 1e9)] {
        std::thread::sleep(std::time::Duration::from_millis(20));
        view.pointer(&mut host, Pointer { kind: PointerKind::Scroll, x: 400.0, y: 300.0, button: 0, notches, shift: false });
        most = most.max(drawn(&mut view, &mut host, scale).items.len());
    }
    let _ = std::fs::remove_dir_all(&base);
    most
}

#[test]
fn a_page_of_a_few_words_draws_what_its_window_shows() {
    let tile = |size: &str| format!("<div style='background: linear-gradient(red, blue) {size} 0 / {size} 9px'>a</div>");
    let lined = |style: &str| format!("<div style='white-space: pre; letter-spacing: 1e6px; text-decoration: underline {style} red'>{}</div>", "word ".repeat(20));
    let pages = [
        // (A side whose corners are cut on their diagonals is drawn a pixel's row at a time.)
        ("table", "<table border=99999999><tr><td>x<td>y</table>".to_owned()),
        ("groove", "<div style='border: 1e8px groove'>a</div>".to_owned()),
        ("outline", "<div style='outline: 1e8px ridge red; outline-offset: -50px'>a</div>".to_owned()),
        ("triangle", "<div style='border: 1e8px solid; border-color: red #0000 blue; width: 0'></div>".to_owned()),
        ("turned", "<div style='transform: rotate(9deg); border: 1e8px groove'>a</div>".to_owned()),
        // (A dithered gradient is drawn by its bands, eight pixels at a time at the least.)
        ("wide-tile", tile("1e38px")),
        ("tan-tile", tile("calc(1px * tan(90deg))")),
        ("far-tile", "<div style='background: linear-gradient(red, blue) -1e9px 0 / 2e9px 9px'>a</div>".to_owned()),
        ("tall", "<div style='height: 1e9px; background: linear-gradient(red, blue)'>a</div>".to_owned()),
        ("tall-turned", "<div style='transform: scale(1.01); height: 1e9px; background: linear-gradient(red, blue)'>a</div>".to_owned()),
        // (Its own pixels: a strip of them is as long as its box, and a tile as large as its page says.)
        ("column-tile", "<div style='width: 700px; height: 400px; background: linear-gradient(red, blue) 0 0 / 9px 1e9px'>a</div>".to_owned()),
        ("round-tall", "<div style='height: 1e9px; background: radial-gradient(red 50%, blue 50%)'>a</div>".to_owned()),
        ("round-wide", "<div style='width: 1e9px; height: 1e9px; background: conic-gradient(red, blue)'>a</div>".to_owned()),
        ("slant-turned", "<div style='transform: rotate(3deg); height: 1e9px; background: linear-gradient(45deg, red 50%, blue 50%)'>a</div>".to_owned()),
        ("masked", "<div style='height: 1e9px; background: red; mask: linear-gradient(red, #0000)'>a</div>".to_owned()),
        ("zoomed", "<div style='zoom: 1e6; width: 70px; height: 40px; background: conic-gradient(red, blue)'>a</div>".to_owned()),
        ("checkbox", "<input type=checkbox style='width: 1e8px; height: 1e8px'>".to_owned()),
        ("dotted", lined("dotted")),
        ("dashed", lined("dashed")),
        ("wavy", lined("wavy")),
        ("thick-wave", "<div style='text-decoration: underline wavy 1e6px red'>word</div>".to_owned()),
    ];
    for (name, page) in pages {
        let items = most_items(name, &page);
        println!("  {items} items");
        assert!(items < 70_000, "{name}: {items} items");
    }
}

/// Past the most a frame draws, the rest is left out, and the console is told, once.
#[test]
fn a_picture_of_too_many_shapes_is_drawn_without_the_rest() {
    let mut list = DrawList::new();
    list.push_clip(Rect::new(0.0, 0.0, 800.0, 600.0));
    list.item_budget = 3;
    list.push_layer(0.5);
    for at in 0..9 {
        list.rect(Rect::new(at as f32, 0.0, 1.0, 1.0), 0xFF00_00FF, 0.0, None);
    }
    list.pop_layer();
    list.pop_clip();
    let kinds: Vec<ItemKind> = list.items.iter().map(|i| i.kind).collect();
    assert_eq!(kinds, [ItemKind::LayerBegin, ItemKind::Rect, ItemKind::Rect, ItemKind::Rect, ItemKind::LayerEnd], "its layers closed all the same");
    list.clear();
    list.rect(Rect::new(0.0, 0.0, 1.0, 1.0), 0xFF00_00FF, 0.0, None);
    assert_eq!(list.items.len(), 1, "the next frame has its own");
}

/// A background's tiles that cover no whole number of pixels (every 10 px, on a screen at 125 %) are drawn one by one: all those
/// the window shows, at the top of a long page as further down, and through a scale or a turn.
#[test]
fn a_page_of_dots_is_covered_wherever_it_is_scrolled() {
    println!("dots");
    let (w, h) = (1600.0f32, 900.0f32);
    for (name, style) in [("plain", ""), ("scaled", "transform: scale(1.1); transform-origin: 0 0;"), ("turned", "transform: rotate(180deg);")] {
        let page = format!("<style>body{{margin:0}}div{{{style}height:9000px;background:radial-gradient(#ccc 1px,#eee 1px) 0 0/10px 10px}}</style><div></div>");
        let (base, mut view, mut host) = opened(name, &page);
        for scroll in [0.0, 2000.0, 7000.0] {
            view.set_scroll_y(scroll);
            let mut list = DrawList::new();
            host.images.begin_frame();
            view.frame(&mut host, &mut list, Rect::new(0.0, 0.0, w, h), 1.25).expect("a frame");
            // (Each tile's middle, where it lands.)
            let mut covered = vec![false; 160 * 90];
            let tiles = list.items.iter().filter(|i| i.kind == ItemKind::Image);
            for bounds in tiles.map(|i| list.drawn_bounds(i.matrix, i.rect)) {
                for y in 0..90 {
                    for x in 0..160 {
                        covered[y * 160 + x] |= bounds.contains(x as f32 * 10.0 + 5.0, y as f32 * 10.0 + 5.0);
                    }
                }
            }
            let bare = covered.iter().filter(|c| !**c).count();
            assert_eq!(bare, 0, "{name}, scrolled by {scroll}: {bare} places of 14,400 with nothing, {} tiles", list.items.len());
        }
        let _ = std::fs::remove_dir_all(&base);
    }
}
