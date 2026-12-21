//! A text of `-webkit-font-smoothing: antialiased` asks its host for glyphs without the system's font smoothing, and the
//! next text for smoothed ones again.
use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture};

/// A host that notes how each letter was asked for.
#[derive(Default)]
struct NotingHost {
    unsmoothed: bool,
    asked: Vec<(char, bool)>,
}

impl Textures for NotingHost {
    fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        1
    }
}

impl Host for NotingHost {
    fn glyph(&mut self, _: &str, _: f32, codepoint: u32) -> Option<Glyph> {
        self.asked.push((char::from_u32(codepoint).unwrap(), self.unsmoothed));
        Some(Glyph { texture: 7, width: 8.0, height: 11.0, bearing_x: 0.0, bearing_y: 11.0, uv: Rect::new(0.0, 0.0, 1.0, 1.0) })
    }
    fn smooth_text(&mut self, smooth: bool) {
        self.unsmoothed = !smooth;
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

#[test]
fn an_antialiased_text_is_drawn_without_the_systems_smoothing() {
    let dir = std::env::temp_dir().join(format!("lilyframe-host-font-smoothing-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("index.html"),
        "<!DOCTYPE html><style>.l{-webkit-font-smoothing:antialiased}.t{transform:rotate(3deg)}</style>\
         <p>a</p><p class=l>b<b>c</b></p><p>d</p><p class=\"l t\">e</p><p class=t>f</p>",
    )
    .unwrap();
    let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap();
    let (mut host, mut list) = (NotingHost::default(), DrawList::new());
    opened.view.frame(&mut host, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
    std::fs::remove_dir_all(&dir).ok();
    let mut asked = host.asked.clone();
    asked.sort();
    asked.dedup();
    assert_eq!(asked, [('a', false), ('b', true), ('c', true), ('d', false), ('e', true), ('f', false)]);
    assert!(!host.unsmoothed, "left smoothed for what the host draws of its own");
}
