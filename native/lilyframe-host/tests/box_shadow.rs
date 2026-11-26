//! box-shadow in the draw list, as the C# host's LilyShadowPainter draws it: outer shadows under the box's background
//! (a blurred texture laid in nine slices, its middle stretched), inset ones over it inside the padding box; the texture
//! made once per size, radius and blur. Needs Windows' fonts (skipped elsewhere).

use lilyframe_host::draw::{DrawList, ItemKind, Rect};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture, ViewOptions};

/// Gives each texture key a number and keeps what it was made of.
#[derive(Default)]
struct FakeHost {
    textures: Vec<(String, u32, u32, Vec<u8>)>,
    /// How many times a shadow texture was asked for.
    shadow_calls: usize,
}

impl Textures for FakeHost {
    fn texture(&mut self, key: &str, width: u32, height: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        if key.starts_with("box-shadow") {
            self.shadow_calls += 1;
        }
        if let Some(i) = self.textures.iter().position(|t| t.0 == key) {
            return 100 + i as u32;
        }
        let pixels = make();
        self.textures.push((key.to_string(), width, height, pixels));
        100 + self.textures.len() as u32 - 1
    }
}

impl Host for FakeHost {
    fn glyph(&mut self, _: &str, _: f32, codepoint: u32) -> Option<Glyph> {
        (codepoint != ' ' as u32).then_some(Glyph { texture: 7, width: 8.0, height: 11.0, bearing_x: 0.0, bearing_y: 11.0, uv: Rect::new(0.0, 0.0, 1.0, 1.0) })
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

const PAGE: &str = "<!doctype html><html><head><style>
body { margin: 0; background: white; font: 16px Arial }
#b { position: absolute; left: 40px; top: 30px; width: 200px; height: 100px; background: rgb(0, 128, 0); border: 2px solid rgb(0, 0, 255);
     box-shadow: 4px 6px 8px rgba(0, 0, 0, 0.5), inset 0 0 4px rgb(255, 0, 0) }
#flat { position: absolute; left: 40px; top: 200px; width: 50px; height: 50px; background: rgb(0, 128, 0); box-shadow: 3px 3px rgb(255, 0, 255) }
#clear { position: absolute; left: 250px; top: 30px; width: 100px; height: 60px; box-shadow: 0 0 6px rgb(0, 0, 128) }
</style></head><body><div id=b></div><div id=flat></div><div id=clear></div></body></html>";

/// A folder of its own for each page written: the tests run in parallel, and one folder a process was emptied by a test
/// while another still read its page (an intermittent failure).
fn site_folder(name: &str) -> std::path::PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("lilyframe-host-{name}-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), PAGE).unwrap();
    dir
}

fn frame(host: &mut FakeHost) -> Vec<lilyframe_host::draw::Item> {
    let dir = site_folder("box-shadow");
    let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    let mut list = DrawList::new();
    opened.view.frame(host, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
    std::fs::remove_dir_all(&dir).ok();
    list.items.clone()
}

#[test]
fn outer_shadows_are_drawn_under_the_background_and_inset_ones_over_it() {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    let mut host = FakeHost::default();
    let items = frame(&mut host);
    let background = items.iter().position(|i| i.kind == ItemKind::Rect && i.rgba == 0x0080_00FF && i.rect.x == 40.0).expect("#b's background");
    let border = items.iter().position(|i| i.rgba == 0x0000_FFFF).expect("#b's border");
    // The outer shadow: its texture tinted with its colour, before the background, its box moved by (4, 6) and grown by
    // the blur's three deviations (sigma 4, margin 12): from (40 + 4 - 12, 30 + 6 - 12).
    let outer: Vec<usize> = (0..items.len()).filter(|&i| items[i].kind == ItemKind::Image && items[i].rgba == 0x0000_0080).collect();
    assert!(!outer.is_empty(), "the outer shadow drawn");
    assert!(outer.iter().all(|&i| i < background), "under the background");
    let left = outer.iter().map(|&i| items[i].rect.x).fold(f32::MAX, f32::min);
    let top = outer.iter().map(|&i| items[i].rect.y).fold(f32::MAX, f32::min);
    let right = outer.iter().map(|&i| items[i].rect.x + items[i].rect.w).fold(f32::MIN, f32::max);
    let bottom = outer.iter().map(|&i| items[i].rect.y + items[i].rect.h).fold(f32::MIN, f32::max);
    assert_eq!((left, top, right, bottom), (32.0, 24.0, 32.0 + 204.0 + 24.0, 24.0 + 104.0 + 24.0), "its slices cover the blurred box");
    assert_eq!(outer.len(), 9, "nine slices: the box is larger than the texture");
    // The inset shadow: over the background, under the border, inside the padding box (42, 32, 200 by 100).
    let inset: Vec<usize> = (0..items.len()).filter(|&i| items[i].kind == ItemKind::Image && items[i].rgba == 0xFF00_00FF).collect();
    assert!(!inset.is_empty(), "the inset shadow drawn");
    assert!(inset.iter().all(|&i| i > background && i < border), "over the background, under the border");
    let left = inset.iter().map(|&i| items[i].rect.x).fold(f32::MAX, f32::min);
    let right = inset.iter().map(|&i| items[i].rect.x + items[i].rect.w).fold(f32::MIN, f32::max);
    assert_eq!((left, right), (42.0, 242.0), "inside the padding box");
    // A shadow without blur is the box moved: one rectangle, no texture.
    let flat = items.iter().position(|i| i.kind == ItemKind::Rect && i.rgba == 0xFF00_FFFF).expect("#flat's shadow");
    assert_eq!(items[flat].rect, Rect::new(43.0, 203.0, 50.0, 50.0));
    // Three textures: #b's outer one (its middle region and margin, white, alpha falling off) and inset one, #clear's.
    assert_eq!(host.textures.len(), 3, "{:?}", host.textures.iter().map(|t| &t.0).collect::<Vec<_>>());
    let (_, w, h, ref px) = host.textures[0];
    assert_eq!((w, h), (26 + 24, 26 + 24), "a square box's middle region (2 (0 + 12) + 2 wide) in its margin of 12");
    let alpha = |x: u32, y: u32| px[((y * w + x) * 4 + 3) as usize];
    assert_eq!(alpha(w / 2, h / 2), 255, "covered in its middle");
    assert_eq!(alpha(0, 0), 0, "empty at the margin's corner");
}

/// A box whose background does not cover its shadow (none here): the shadow left out of the box, as Chromium clips it
/// out of the border box; drawn around it.
#[test]
fn a_shadow_is_left_out_of_a_transparent_box() {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    let mut host = FakeHost::default();
    let items = frame(&mut host);
    let shadow: Vec<_> = items.iter().filter(|i| i.kind == ItemKind::Image && i.rgba == 0x0000_80FF).collect();
    assert!(!shadow.is_empty(), "drawn around the box");
    for i in &shadow {
        let (x0, y0) = (i.rect.x.max(250.0), i.rect.y.max(30.0));
        let (x1, y1) = ((i.rect.x + i.rect.w).min(350.0), (i.rect.y + i.rect.h).min(90.0));
        assert!(x1 <= x0 || y1 <= y0, "nothing inside the box: {:?}", i.rect);
    }
    let area: f32 = shadow.iter().map(|i| i.rect.w * i.rect.h).sum();
    assert_eq!(area, (100.0 + 18.0) * (60.0 + 18.0) - 100.0 * 60.0, "all of the blurred box but the box (sigma 3, margin 9)");
}

/// A view makes each of its shadows' textures once, however many frames draw it. Another view of the same page makes
/// its own (shadow-cache-evict's short check, E1: a texture shared by name between two views was given back by one
/// while the other drew it).
#[test]
fn the_same_shadow_twice_makes_one_texture() {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    let mut host = FakeHost::default();
    let dir = site_folder("box-shadow-twice");
    let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    let mut draw = |host: &mut FakeHost| {
        let mut list = DrawList::new();
        opened.view.frame(host, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
        list.items.clone()
    };
    let first = draw(&mut host);
    let made = host.textures.len();
    assert!(made > 0);
    let second = draw(&mut host);
    assert_eq!(host.textures.len(), made, "no new texture for the same shadows");
    let images = |items: &[lilyframe_host::draw::Item]| items.iter().filter(|i| i.kind == ItemKind::Image).count();
    assert_eq!(images(&first), images(&second));
    std::fs::remove_dir_all(&dir).ok();
    // Another view of the same page, the same host: textures of its own.
    let other = frame(&mut host);
    assert_eq!(host.textures.len(), 2 * made, "a view shares no shadow texture with another");
    assert_eq!(images(&first), images(&other));
}

/// A view finds its shadow textures again without asking the host (no key string made, nothing allocated for them at
/// steady state).
#[test]
fn a_second_frame_asks_the_host_for_no_shadow_texture() {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    let dir = site_folder("box-shadow-again");
    let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    let mut host = FakeHost::default();
    let mut list = DrawList::new();
    opened.view.frame(&mut host, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
    let first = host.shadow_calls;
    assert_eq!(first, 3, "#b's outer and inset textures, #clear's");
    let mut again = DrawList::new();
    opened.view.frame(&mut host, &mut again, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a second frame");
    assert_eq!(host.shadow_calls, first, "found in the view's cache");
    let shadows = |l: &DrawList| l.items.iter().filter(|i| i.kind == ItemKind::Image && i.texture >= 100).count();
    assert_eq!(shadows(&list), shadows(&again), "the same slices drawn");
    std::fs::remove_dir_all(&dir).ok();
}
