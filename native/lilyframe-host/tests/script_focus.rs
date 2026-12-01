//! A script's `element.focus()` on a page compiled again before that page was laid out: its new document has no boxes
//! until its first layout, so the element is focused right after it (`View::focus_for_script`), as Chromium focuses it
//! once its style and layout are up to date (Element::focus). Before, the focus read past the end of the new document's
//! nodes: "index out of bounds: the len is 0 but the index is 502" in document.rs, in Claude's claude.ai window.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::json::{self, Json};
use lilyframe_host::scripts::{JsWorld, Scripts, host_op};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture, View, ViewOptions};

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

/// A world that, on a message from the page around it (`__lily_message`), asks the host to focus an element, as the
/// bridge's `focus()` does (`hostCall('focus', id)`), its answers kept; it changes nothing in the DOM.
#[derive(Default)]
struct Focuses {
    element: Option<i32>,
    answers: Rc<RefCell<Vec<Option<String>>>>,
}

impl JsWorld for Focuses {
    fn call(&mut self, name: &str, _: &str) -> Result<String, String> {
        if name == "__lily_message"
            && let Some(id) = self.element
        {
            self.answers.borrow_mut().push(host_op("focus", &id.to_string()));
        }
        Ok(if name == "__lily_mutations" { "[]".into() } else { String::new() })
    }
    fn run_jobs(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn load_bytecode(&mut self, _: &[u8]) -> bool {
        false
    }
}

struct Site(PathBuf);

impl Drop for Site {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The JS id of the element with this id attribute in the DOM the scripts were given.
fn js_id(tree: &Json, id: &str) -> i32 {
    fn walk(n: &Json, id: &str) -> Option<i32> {
        if n.get("a").and_then(|a| a.get("id")).and_then(Json::str) == Some(id) {
            return n.get("i").and_then(Json::int).map(|v| v as i32);
        }
        n.get("c").map(Json::array).unwrap_or(&[]).iter().find_map(|c| walk(c, id))
    }
    walk(tree, id).unwrap_or_else(|| panic!("#{id}"))
}

fn draw(view: &mut View) {
    let mut list = DrawList::new();
    view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
}

/// The page's focused node, if it is the field (the page's only one).
fn focused_field(view: &View) -> Option<usize> {
    view.doc.focused().0.filter(|&n| view.page.nodes[n].field.is_some())
}

/// A page with a field, its scripts started and a frame drawn; its field's JS id.
fn opened(name: &str) -> (Site, lilyframe_host::Opened, Scripts, Focuses) {
    let base = std::env::temp_dir().join(format!("lilyframe-host-script-focus-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(base.join("index.html"), "<!doctype html><html><body><p>before</p><input id=field><p>after</p><script>1</script></body></html>").unwrap();
    let site = Site(base.clone());
    let mut opened = lilyframe_host::open_site(&base.to_string_lossy(), "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    draw(&mut opened.view);
    let dom = opened.dom.take().unwrap();
    let field = js_id(&json::parse(&dom.document).unwrap(), "field");
    let mut world = Focuses::default();
    let scripts = Scripts::start_with(&mut world, &mut opened.view, &dom, &[], (400.0, 300.0), opened.live.take());
    world.element = Some(field);
    draw(&mut opened.view);
    assert_eq!(focused_field(&opened.view), None);
    (site, opened, scripts, world)
}

/// The page compiled again at the frame's turn, then, before that frame's layout, a script focuses the field (an
/// answer from the main process, a message, a timer: any call the frame makes first): the field has the focus once the
/// page is laid out.
#[test]
fn a_field_focused_on_a_page_compiled_again_before_its_layout_is_focused_after_it() {
    let (_site, mut opened, mut scripts, mut world) = opened("before-layout");
    opened.view.recompile_wanted = true;
    scripts.frame(&mut world, &mut opened.view);
    assert_eq!(scripts.compiles, 1, "the page compiled again");
    scripts.post_message(&mut world, &mut opened.view, "\"focus\"");
    assert_eq!(world.answers.borrow().len(), 1, "the focus was asked");
    draw(&mut opened.view);
    assert!(focused_field(&opened.view).is_some(), "the field has the focus after the layout");
}

/// Compiled again a second time before any layout: the focus a script gave goes on to the field's node in the newest
/// page (`live` reads the focus still to give before the document's).
#[test]
fn a_field_focused_before_two_compilations_and_a_layout_keeps_the_focus() {
    let (_site, mut opened, mut scripts, mut world) = opened("twice");
    opened.view.recompile_wanted = true;
    scripts.frame(&mut world, &mut opened.view);
    scripts.post_message(&mut world, &mut opened.view, "\"focus\"");
    opened.view.recompile_wanted = true;
    world.element = None;
    scripts.frame(&mut world, &mut opened.view);
    assert_eq!(scripts.compiles, 2, "the page compiled again twice");
    draw(&mut opened.view);
    assert!(focused_field(&opened.view).is_some(), "the field has the focus after the layout");
}

/// A page laid out: the field is focused at once, as before.
#[test]
fn a_field_focused_on_a_laid_out_page_is_focused_at_once() {
    let (_site, mut opened, mut scripts, mut world) = opened("laid-out");
    scripts.post_message(&mut world, &mut opened.view, "\"focus\"");
    assert!(focused_field(&opened.view).is_some(), "the field has the focus");
}
