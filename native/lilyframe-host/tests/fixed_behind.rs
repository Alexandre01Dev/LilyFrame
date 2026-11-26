//! The node at a point of the window (`View::node_at`, what a pointer event's target is found with) when a fixed box
//! with a negative z-index covers the window: it is painted under the other content of its stacking context, and is
//! found there, not before everything. VS Code puts such a box under each of its menus (`.context-view-block`) to keep
//! the pointer from the rest of the window. Needs Windows' fonts.

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture, View, ViewOptions};

#[derive(Default)]
struct FakeHost;

impl Textures for FakeHost {
    fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        1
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

/// A bar and a text; a "context view" of a high z-index holding a full-window fixed box of z-index -1 and a menu of two
/// items (as VS Code's); a fixed box above everything.
const PAGE: &str = "<!doctype html><html><head><style>
body { font: 16px Arial; margin: 0 }
#bar { height: 40px; background: #ddd }
#view { position: absolute; left: 50px; top: 60px; z-index: 2575; width: 0; height: 0 }
#block { position: fixed; left: 0; top: 0; width: 100%; height: 100%; z-index: -1 }
#menu { width: 200px; background: white; border: 1px solid #888 }
.item { height: 24px; line-height: 24px; padding: 0 8px }
#toast { position: fixed; right: 0; bottom: 0; width: 120px; height: 40px; background: #333; z-index: 3000 }
</style></head><body>
<div id=bar><button id=tool>tool</button></div>
<p id=text>text of the page</p>
<div id=view><div id=block></div><div id=menu><div class=item id=one>One</div><div class=item id=two>Two</div></div></div>
<div id=toast>toast</div>
</body></html>";

/// The id of the nearest element with one at or above the node at a point.
fn named(view: &View, x: f32, y: f32) -> String {
    let mut at = view.node_at(x, y);
    while let Some(n) = at {
        if let Some(name) = view.page.nodes[n].name.as_deref() {
            return name.to_string();
        }
        at = view.page.nodes[n].parent;
    }
    "nothing".to_string()
}

#[test]
fn a_fixed_box_of_negative_z_index_is_found_under_the_content_of_its_stacking_context() {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-fixed-behind-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), PAGE).unwrap();
    let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    let mut list = DrawList::new();
    opened.view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
    let view = &opened.view;
    // Over the menu: its items, which are painted over the box (it was the box, at every point of the window).
    assert_eq!(named(view, 100.0, 72.0), "one");
    assert_eq!(named(view, 100.0, 98.0), "two");
    // Beside the menu: the box, which is over the rest of the page (its stacking context is).
    assert_eq!(named(view, 300.0, 200.0), "block");
    assert_eq!(named(view, 20.0, 20.0), "block", "over the bar's button");
    assert_eq!(named(view, 60.0, 50.0), "block", "over the text");
    // A fixed box over everything is still found first.
    assert_eq!(named(view, 380.0, 290.0), "toast");
    std::fs::remove_dir_all(&dir).ok();
}
