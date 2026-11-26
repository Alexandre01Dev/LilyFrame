//! Stacking contexts in the view's paint order (CSS 2 Appendix E, `paint_order.rs`): a positioned box with z-index
//! auto is painted as if it were a context, but the contexts inside it belong to the context it is in. Laid out by
//! the real core; needs Windows' fonts (skipped elsewhere).

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture, View};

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

const BLUE: u32 = 0x3B82F6FF;
const RED: u32 = 0xFF0000FF;
const GREY: u32 = 0xEEEEEEFF;

fn open(page: &str, name: &str) -> Option<View> {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return None;
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-stacking-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), page).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    Some(lilyframe_host::open_site(&folder, "index.html", 800.0, 600.0, None).unwrap().view)
}

/// Where each colour is drawn first in a frame of `page`.
fn first_of(page: &str, name: &str) -> Option<(Option<usize>, Option<usize>, Option<usize>)> {
    first_of_marked(page, name, None)
}

/// As [`first_of`], the page's styles taken as a compiler of document ABI 45 writes them when `marked` is given (it
/// marks the stacking contexts the core does not see), the blue box's parent marked as one when it is true.
fn first_of_marked(
    page: &str,
    name: &str,
    marked: Option<bool>,
) -> Option<(Option<usize>, Option<usize>, Option<usize>)> {
    first_of_as(page, name, marked, false)
}

/// As [`first_of`], the page's styles taken as a compiler before document ABI 45 wrote them (936 bytes: no stacking
/// contexts marked; the in-process compiler marks them since).
fn first_of_older(page: &str, name: &str) -> Option<(Option<usize>, Option<usize>, Option<usize>)> {
    first_of_as(page, name, None, true)
}

fn first_of_as(
    page: &str,
    name: &str,
    marked: Option<bool>,
    older: bool,
) -> Option<(Option<usize>, Option<usize>, Option<usize>)> {
    let mut view = open(page, name)?;
    if older {
        for node in &mut view.page.nodes {
            node.contexts_marked = false;
            let flags = node.style.u32_at(684);
            node.style.set_u32(684, flags & !lilyframe_host::core::PAINT_FLAG_STACKING_CONTEXT);
        }
    }
    if let Some(parent_marked) = marked {
        for node in &mut view.page.nodes {
            node.contexts_marked = true;
        }
        let blue = view.page.nodes.iter().position(|node| node.style.rgba() == BLUE).expect("the blue box");
        let parent = view.page.nodes[blue].parent.expect("its parent");
        if parent_marked {
            let flags = view.page.nodes[parent].style.u32_at(684);
            view.page.nodes[parent].style.set_u32(684, flags | lilyframe_host::core::PAINT_FLAG_STACKING_CONTEXT);
        }
    }
    let mut list = DrawList::new();
    view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 800.0, 600.0), 1.0).expect("a frame");
    let first = |rgba: u32| list.items.iter().position(|item| item.rgba == rgba);
    Some((first(BLUE), first(RED), first(GREY)))
}

/// A grey box (absolute, z-index auto) holding a relative one with `item`'s style around a blue cover of z-index
/// `cover_z`, then a red line with `line`'s style.
fn covered_page(item: &str, cover_z: i32, line: &str) -> String {
    format!(
        r#"<!doctype html><html><body style="margin: 0">
<div style="position: absolute; top: 10px; left: 10px; width: 120px; height: 50px; background: rgb(238, 238, 238)">
<div style="position: relative; width: 70px; height: 50px; {item}"><div style="position: absolute; inset: 0; z-index: {cover_z}; background: rgb(59, 130, 246)"></div></div>
<div style="position: absolute; bottom: 10px; left: 0; width: 100%; height: 4px; {line} background: rgb(255, 0, 0)"></div>
</div></body></html>"#
    )
}

/// Document ABI 45: on a page whose compiler marks the stacking contexts the core does not see, a context of z-index -1
/// in positioned boxes with z-index auto goes under their backgrounds, to the context they are in (as Edge 158 paints
/// it); with its box marked as a context (`isolation: isolate`), it stays in it, over the grey, and so does one of
/// z-index 1, under the later line. A page of an older compiler keeps the negative one in the boxes (the test above).
#[test]
fn a_box_marked_as_a_stacking_context_keeps_its_contexts() {
    let page = covered_page;
    let Some((blue, _, grey)) = first_of_marked(&page("", -1, "z-index: 0;"), "marked-negative", Some(false)) else {
        return;
    };
    assert!(blue.expect("blue") < grey.expect("grey"), "the negative cover under the grey box");
    let Some((blue, red, _)) = first_of_marked(&page("", 1, "z-index: 0;"), "marked-positive", Some(false)) else {
        return;
    };
    assert!(red.expect("red") < blue.expect("blue"), "the cover above the line");
    let Some((blue, _, grey)) = first_of_marked(&page("", -1, "z-index: 0;"), "isolated-negative", Some(true)) else {
        return;
    };
    assert!(grey.expect("grey") < blue.expect("blue"), "the negative cover in its isolated box");
    let Some((blue, red, _)) = first_of_marked(&page("", 1, "z-index: 0;"), "isolated-positive", Some(true)) else {
        return;
    };
    assert!(blue.expect("blue") < red.expect("red"), "the cover in its isolated box, under the line");
}

/// A box of z-index 1 in one positioned with z-index auto goes above a later sibling of that box with z-index 0, or
/// auto (the diagnosis of VsCompiled's borders, cause 4a: the line under the active editor tab drawn over the tab's
/// fill; `pages/9-zindex-scope.html`, cases 2 and 4, as Edge 158). With z-index 0 on the box around it, the box is a
/// context: what it holds stays in it, under the later sibling. One of z-index -1 goes under the positioned box's
/// background, as Edge paints it, now that the in-process compiler marks the contexts the core does not see (document
/// ABI 45); a page of an older compiler kept it in the box, above its background.
#[test]
fn contexts_in_a_positioned_box_with_z_index_auto_are_its_context_s() {
    let page = covered_page;
    // The line of z-index 0, then auto, after the box: the cover above it.
    for (name, line) in [("z0", "z-index: 0;"), ("auto", "")] {
        let Some((blue, red, _)) = first_of(&page("", 1, line), name) else { return };
        let (blue, red) = (blue.expect("blue"), red.expect("red"));
        assert!(red < blue, "{name}: the cover above the line ({red} < {blue})");
    }
    // A cover of z-index -1: under the positioned box's grey background (document ABI 45); kept in it, over its grey
    // background, on an older compiler's page.
    let Some((blue, _, grey)) = first_of(&page("", -1, "z-index: 0;"), "negative") else { return };
    assert!(blue.expect("blue") < grey.expect("grey"), "the negative cover under the grey box");
    let Some((blue, _, grey)) = first_of_older(&page("", -1, "z-index: 0;"), "negative-older") else { return };
    assert!(grey.expect("grey") < blue.expect("blue"), "the negative cover kept in the grey box");
    // The box around it isolated, as the page says it (marked by the compiler): the cover stays in it, over the grey.
    let Some((blue, _, grey)) = first_of(&page("isolation: isolate;", -1, "z-index: 0;"), "negative-isolated") else { return };
    assert!(grey.expect("grey") < blue.expect("blue"), "the negative cover in its isolated box");
    // The box around the cover a context (z-index 0): the cover stays in it, under the later line.
    let Some((blue, red, _)) = first_of(&page("z-index: 0;", 1, "z-index: 0;"), "context") else { return };
    assert!(blue.expect("blue") < red.expect("red"), "the cover in its context, under the line");
}
