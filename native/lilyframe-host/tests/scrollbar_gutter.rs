//! A page compiled in the process leaves its window's bar the room the bar's style takes, as LilyFrameDesktop compiles
//! with its style's gutter: none for macOS's overlay bar, 15 px for Windows 11's (and 10 px, none, for their thin bars).
//! Before, FrogLight's `--site` always kept 15 px, so a centred page sat 7 px left of Edge's with `--scrollbar macos`.
//! Laid out by the real core; needs Windows' fonts (skipped elsewhere).

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scrollbar::{ScrollbarStyle, Textures};
use lilyframe_host::view::{Glyph, Host, ImageTexture, ViewOptions};

struct FakeHost;

impl Textures for FakeHost {
    fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        1
    }
}

impl Host for FakeHost {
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

/// A page taller than its window, a red column 780 wide centred in it.
const PAGE: &str = r#"<!doctype html><html><head></head><body style="margin: 0">
<div style="width: 780px; margin: 0 auto; height: 2000px; background: red"></div>
</body></html>"#;

/// Where the red column starts once the page is compiled for an 800 by 600 window shown with `bar`.
fn red_x(folder: &str, bar: ScrollbarStyle) -> f32 {
    let options = ViewOptions { scrollbar: bar, ..ViewOptions::default() };
    let mut opened = lilyframe_host::open_site(folder, "index.html", 800.0, 600.0, Some(options)).unwrap();
    let mut list = DrawList::new();
    opened.view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 800.0, 600.0), 1.0).expect("a frame");
    list.items.iter().find(|i| i.rgba == 0xFF0000FF).expect("the red column").rect.x
}

#[test]
fn a_page_compiled_here_leaves_its_bar_the_room_of_the_bars_style() {
    assert_eq!((ScrollbarStyle::windows11().thin_gutter(), ScrollbarStyle::macos().thin_gutter()), (10.0, 0.0));
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-gutter-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), PAGE).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    // An overlay bar takes no room: centred in 800, as Edge with an overlay bar.
    assert_eq!(red_x(&folder, ScrollbarStyle::macos()), 10.0);
    // A classic bar takes 15 px: centred in 785, at 2.5, drawn from the pixel 3.
    assert_eq!(red_x(&folder, ScrollbarStyle::windows11()), 3.0);
}
