//! A box of negative z-index in a stacking context is painted after the context's own background and before its
//! in-flow content (CSS 2.1 Appendix E, steps 1 to 3; Blink's paint_layer_paint_order_iterator.cc gives a context's
//! negative z-order list first, paint_layer_painter.cc paints it before the context's in-flow children), whatever makes
//! the context: isolation, a z-index, opacity, a transform, paint containment. Where its positioned parent is no
//! context, it goes to the nearest context, under that parent's background. Its z-index may be written with a math
//! function: Tailwind's `-z-[1]` is `calc(1 * -1)`, the layer claude.ai's cookie banner puts a button's opaque fill in
//! under its label; read as auto before, the fill was painted over the label, which could not be seen.

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture};

struct FakeHost;

/// The texture every glyph is drawn from.
const GLYPHS: u32 = 7;

impl Textures for FakeHost {
    fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        1
    }
}

impl Host for FakeHost {
    fn glyph(&mut self, _: &str, _: f32, codepoint: u32) -> Option<Glyph> {
        (codepoint != ' ' as u32).then_some(Glyph { texture: GLYPHS, width: 8.0, height: 11.0, bearing_x: 0.0, bearing_y: 11.0, uv: Rect::new(0.0, 0.0, 1.0, 1.0) })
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

/// The fill under the label (rgb, without alpha: opacity may change that).
const FILL: u32 = 0x3B82F6;
/// The parent's own background.
const GREY: u32 = 0xEEEEEE;

/// Where, in a frame of a box with `parent`'s style holding a fill of z-index `z` and a label in flow, the fill, the
/// parent's background and the label's first glyph are drawn first.
fn order(name: &str, parent: &str, z: &str) -> (Option<usize>, Option<usize>, Option<usize>) {
    let page = format!(
        r#"<!doctype html><html><body style="margin: 0">
<div style="position: absolute; top: 10px; left: 10px; width: 200px; height: 40px; background: rgb(238, 238, 238); {parent}">
<div style="position: absolute; inset: 0; z-index: {z}; background: rgb(59, 130, 246)"></div>
<span>Label</span>
</div></body></html>"#
    );
    let dir = std::env::temp_dir().join(format!("lilyframe-host-negative-z-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), page).unwrap();
    let mut view = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 200.0, None).unwrap().view;
    let mut list = DrawList::new();
    view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 400.0, 200.0), 1.0).expect("a frame");
    let _ = std::fs::remove_dir_all(&dir);
    let first = |rgb: u32| list.items.iter().position(|item| item.texture == 0 && item.rgba >> 8 == rgb);
    (first(FILL), first(GREY), list.items.iter().position(|item| item.texture == GLYPHS))
}

#[test]
fn a_negative_z_index_box_is_under_its_contexts_content_and_over_its_background() {
    let contexts = [
        ("isolation", "isolation: isolate;"),
        ("z-index", "z-index: 0;"),
        ("opacity", "opacity: 0.9;"),
        ("transform", "transform: translateX(0);"),
        ("contain", "contain: paint;"),
    ];
    for (name, parent) in contexts {
        for (form, z) in [("literal", "-1"), ("calc", "calc(1 * -1)")] {
            let (fill, grey, label) = order(&format!("{name}-{form}"), parent, z);
            let (fill, grey, label) = (fill.expect("the fill"), grey.expect("the background"), label.expect("the label"));
            assert!(grey < fill, "{name}, z-index {z}: the context's background ({grey}) under the fill ({fill})");
            assert!(fill < label, "{name}, z-index {z}: the fill ({fill}) under the label ({label})");
        }
    }
}

#[test]
fn a_negative_z_index_box_in_a_box_that_is_no_context_goes_under_that_boxs_background() {
    for (form, z) in [("literal", "-1"), ("calc", "calc(1 * -1)")] {
        let (fill, grey, label) = order(&format!("auto-{form}"), "", z);
        let (fill, grey, label) = (fill.expect("the fill"), grey.expect("the background"), label.expect("the label"));
        assert!(fill < grey, "z-index {z}: the fill ({fill}) goes to the page's context, under the box's background ({grey})");
        assert!(grey < label, "z-index {z}: the label ({label}) over the box's background ({grey})");
    }
}
