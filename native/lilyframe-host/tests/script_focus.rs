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
use lilyframe_host::view::{View, ViewOptions};

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;

/// A world that, on a message from the page around it (`__lily_message`), asks the host to focus an element, as the
/// bridge's `focus()` does (`hostCall('focus', id)`), or, on one that says so, to take the focus away, as its `blur()`
/// does (`hostCall('blur')`), its answers kept; it changes nothing in the DOM.
#[derive(Default)]
struct Focuses {
    element: Option<i32>,
    answers: Rc<RefCell<Vec<Option<String>>>>,
}

impl JsWorld for Focuses {
    fn call(&mut self, name: &str, message: &str) -> Result<String, String> {
        if name == "__lily_message"
            && let Some(id) = self.element
        {
            let answer = if message.contains("blur") { host_op("blur", "") } else { host_op("focus", &id.to_string()) };
            self.answers.borrow_mut().push(answer);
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
    std::fs::write(base.join("index.html"), "<!doctype html><html><head><style>form:focus-within{background:#008000}</style></head><body><p>before</p><form><input id=field></form><p>after</p><script>1</script></body></html>").unwrap();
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

/// `element.blur()`: the field's focus goes, and the `:focus-within` of what holds it with it (its background green
/// while the field has the focus); asked before the layout that was to focus the field, that focus is not given.
#[test]
fn a_field_a_script_blurs_leaves_the_focus_and_its_boxs_focus_within() {
    let (_site, mut opened, mut scripts, mut world) = opened("blurred");
    let within = |view: &View| view.page.nodes.iter().any(|n| n.style.rgba() == 0x0080_00ff);
    assert!(!within(&opened.view));
    scripts.post_message(&mut world, &mut opened.view, "\"focus\"");
    draw(&mut opened.view);
    assert!(focused_field(&opened.view).is_some() && within(&opened.view), "focused, its box green");
    scripts.post_message(&mut world, &mut opened.view, "\"blur\"");
    draw(&mut opened.view);
    assert_eq!(opened.view.doc.focused().0, None);
    assert!(!within(&opened.view), "its box green no more");
    opened.view.recompile_wanted = true;
    scripts.frame(&mut world, &mut opened.view);
    scripts.post_message(&mut world, &mut opened.view, "\"focus\"");
    scripts.post_message(&mut world, &mut opened.view, "\"blur\"");
    draw(&mut opened.view);
    assert_eq!(opened.view.doc.focused().0, None, "blurred before the layout that was to focus it");
}

/// What the user types into a field is kept for the page's input handlers: the field's node and its whole value after
/// each edit, and nothing for a value a script set.
#[test]
fn the_text_typed_into_a_field_is_kept_for_the_pages_input_handlers() {
    let (_site, mut opened, mut scripts, mut world) = opened("typed");
    scripts.post_message(&mut world, &mut opened.view, "\"focus\"");
    let field = focused_field(&opened.view).expect("the field has the focus");
    assert!(opened.view.take_field_inputs().is_empty(), "nothing typed yet");
    // (A key makes the view take the focus the page gave as its editing field, as the first one of the user would.)
    opened.view.key(&mut FakeHost, lilyframe_host::keys::END, lilyframe_host::keys::PRESS, 0);
    opened.view.text(&mut FakeHost, 'a' as u32);
    opened.view.text(&mut FakeHost, 'b' as u32);
    assert_eq!(opened.view.take_field_inputs(), vec![(field, "a".to_string()), (field, "ab".to_string())]);
    opened.view.text(&mut FakeHost, 'c' as u32);
    assert_eq!(opened.view.take_field_inputs(), vec![(field, "abc".to_string())]);
    assert!(opened.view.take_field_inputs().is_empty(), "each edit is taken once");
}
