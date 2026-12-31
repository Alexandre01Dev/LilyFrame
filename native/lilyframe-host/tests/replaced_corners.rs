//! What an iframe or a canvas shows is cut at the round corners of its content box, whatever its `overflow` and its window's: an
//! iframe's page was drawn square over its own `border-radius`.

use lilyframe_host::draw::{DrawList, ItemKind, Rect};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture, View};

/// A host whose renderer cuts a clip's round corners itself, as FrogLight's.
struct RoundClips;

impl Textures for RoundClips {
    fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        7
    }
}

impl Host for RoundClips {
    fn glyph(&mut self, _: &str, _: f32, _: u32) -> Option<Glyph> {
        None
    }
    fn image(&mut self, _: &str, _: Option<(f32, f32, f32)>, _: (f32, f32)) -> Option<ImageTexture> {
        None
    }
    fn round_clips(&self) -> bool {
        true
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

fn opened(name: &str, body: &str) -> (View, std::path::PathBuf) {
    let base = std::env::temp_dir().join(format!("lilyframe-corners-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(base.join("index.html"), format!("<!doctype html><html><body style='margin: 0'>{body}</body></html>")).unwrap();
    let mut view = lilyframe_host::open_site(&base.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap().view;
    let site = base.to_string_lossy().into_owned();
    view.frame_site = Some(lilyframe_host::frames::FrameSite { root: site.clone(), directory: site });
    (view, base)
}

/// The rounds of the clip the item that `is` tells is drawn in: its box and its radii.
fn rounds(view: &mut View, is: impl Fn(&lilyframe_host::draw::Item) -> bool) -> (Rect, [f32; 4]) {
    let mut list = DrawList::new();
    for _ in 0..10 {
        list.clear();
        view.frame(&mut RoundClips, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 2.0).expect("a frame");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let item = list.items.iter().find(|i| is(i)).expect("what it shows");
    let round = list.clip_rounds[item.clip as usize];
    (round.rect, round.radii)
}

#[test]
fn an_iframes_page_is_cut_at_its_round_corners() {
    let page = "srcdoc=\"<body style='margin:0;background:#123456'><div style='height:500px'></div></body>\"";
    let red = |i: &lilyframe_host::draw::Item| i.kind == ItemKind::Rect && i.rgba == 0x1234_56FF;
    // (The window of our home page: only the bottom corners, and nothing around cuts.)
    let (mut view, base) = opened("iframe", &format!("<iframe style='display: block; width: 200px; height: 100px; border: 0; border-radius: 0 0 26px 26px' {page}></iframe>"));
    assert_eq!(rounds(&mut view, red), (Rect::new(0.0, 0.0, 200.0, 100.0), [0.0, 0.0, 26.0, 26.0]));
    let _ = std::fs::remove_dir_all(&base);
    // Inside its border and its padding, less them.
    let (mut view, base) = opened("inside", &format!("<iframe style='display: block; width: 200px; height: 100px; border: 4px solid; padding: 6px; border-radius: 30px 8px' {page}></iframe>"));
    assert_eq!(rounds(&mut view, red), (Rect::new(10.0, 10.0, 200.0, 100.0), [20.0, 0.0, 20.0, 0.0]));
    let _ = std::fs::remove_dir_all(&base);
    // Square ones, and those of a box around it still cut it.
    let (mut view, base) = opened("around", &format!("<div style='width: 200px; height: 100px; overflow: hidden; border-radius: 12px'><iframe style='display: block; width: 200px; height: 100px; border: 0' {page}></iframe></div>"));
    assert_eq!(rounds(&mut view, red), (Rect::new(0.0, 0.0, 200.0, 100.0), [12.0; 4]));
    let _ = std::fs::remove_dir_all(&base);
}
