//! A text centred in a line beside a float that comes after it (python.org's "Donate", drawn over its search field).
use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture};

struct LetterHost;

impl Textures for LetterHost {
    fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        1
    }
}

impl Host for LetterHost {
    fn glyph(&mut self, _: &str, _: f32, _: u32) -> Option<Glyph> {
        Some(Glyph { texture: 7, width: 8.0, height: 11.0, bearing_x: 0.0, bearing_y: 11.0, uv: Rect::new(0.0, 0.0, 1.0, 1.0) })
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

/// An absolute box inside the float changes nothing to where the text goes: its line keeps the room the float leaves.
#[test]
fn a_centred_text_leaves_the_float_after_it_its_room() {
    let dir = std::env::temp_dir().join(format!("lf-float-after-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("index.html"),
        "<!doctype html><style>body{margin:0;font:16px/24px Arial}#c,#o{float:right}#c{text-align:center}\
         b{display:inline-block;width:300px}label{position:absolute}</style>\
         <div id=c><a id=d>Donate</a> <div id=o><b></b><label>Search</label></div></div>",
    )
    .unwrap();
    let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 1000.0, 300.0, None).unwrap();
    let mut list = DrawList::new();
    opened.view.frame(&mut LetterHost, &mut list, Rect::new(0.0, 0.0, 1000.0, 300.0), 1.0).expect("a frame");
    std::fs::remove_dir_all(&dir).ok();
    opened.view.select_all();
    let leaf = opened.view.page.nodes.iter().position(|n| n.text.as_deref() == Some("Donate")).unwrap();
    let text = opened.view.selection.lines_of(leaf)[0].starts[0];
    let c = opened.view.page.nodes.iter().position(|n| n.name.as_deref() == Some("c")).unwrap();
    let left = opened.view.doc.box_of(c).unwrap().x;
    assert!((f64::from(text) - left).abs() < 0.1, "the text at {text}, its container at {left}");
}
