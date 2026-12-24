//! What is typed goes to what has the focus, and to nothing else. Tab in a text field of a page with scripts moved the
//! window's focus and not the page's: the next field was drawn with it, and the letters went into the field left (the
//! password of a form filled by Tab, in clear in its name). The page moves its focus itself since; here, that a key is
//! dropped whole wherever the window's focus is not the page's, whatever parted them, and a page without scripts.

use std::path::PathBuf;

use lilyframe_host::composing::Composing;
use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::keys;
use lilyframe_host::json::{self, Json};
use lilyframe_host::scripts::{JsWorld, Scripts, host_op};
use lilyframe_host::session::{Input, script_compose, script_input};
use lilyframe_host::view::{View, ViewOptions};

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;

const PAGE: &str = r#"<!doctype html><html><body><input id="name" value="user"><input id="pass" type="password" value="word"><button id="go">go</button>
<input id="off" disabled value="off"><textarea id="area">text</textarea></body></html>"#;

struct Site(PathBuf);

impl Drop for Site {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn draw(view: &mut View) {
    let mut list = DrawList::new();
    view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
}

fn opened(name: &str) -> (Site, lilyframe_host::Opened) {
    opened_as(name, PAGE)
}

fn opened_as(name: &str, page: &str) -> (Site, lilyframe_host::Opened) {
    let base = std::env::temp_dir().join(format!("lilyframe-host-typed-focus-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    std::fs::write(base.join("index.html"), page).unwrap();
    let mut opened = lilyframe_host::open_site(&base.to_string_lossy(), "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    // (Before its first frame, as a host gives it: an iframe that starts without shows nothing.)
    let root = base.to_string_lossy().into_owned();
    opened.view.frame_site = Some(lilyframe_host::frames::FrameSite { root: root.clone(), directory: root });
    draw(&mut opened.view);
    (Site(base), opened)
}

/// What each field holds, in the page's order.
fn values(view: &View) -> String {
    let mut fields: Vec<usize> = view.fields.keys().copied().collect();
    fields.sort_unstable();
    fields.iter().map(|n| view.fields[n].value_string()).collect::<Vec<_>>().join(" ")
}

fn press(view: &mut View, key: i32, mods: i32) {
    view.key(&mut FakeHost, key, keys::PRESS, mods);
    view.key(&mut FakeHost, key, keys::RELEASE, mods);
}

fn letter(view: &mut View, c: char) {
    press(view, c.to_ascii_uppercase() as i32, 0);
    view.text(&mut FakeHost, c as u32);
}

#[test]
fn without_scripts_the_letters_follow_tab() {
    let (_site, mut opened) = opened("tab");
    let view = &mut opened.view;
    press(view, keys::TAB, 0);
    letter(view, 'a');
    press(view, keys::TAB, 0);
    letter(view, 'b');
    assert_eq!(values(view), "a b off text", "each its own, its text selected on arrival");
    press(view, keys::TAB, 0);
    letter(view, 'c');
    assert_eq!(values(view), "a b off text", "a button takes no letter, nor does the field left");
    press(view, keys::TAB, 0);
    letter(view, 'd');
    press(view, keys::TAB, keys::MOD_SHIFT);
    press(view, keys::TAB, keys::MOD_SHIFT);
    letter(view, 'e');
    let (first, second) = (values(view), "a e off ");
    assert!(first.starts_with(second), "{first}");
    // A shortcut, no Tab of the page's.
    for held in [keys::MOD_CONTROL, keys::MOD_ALT, keys::MOD_SUPER] {
        press(view, keys::TAB, held);
    }
    letter(view, 'f');
    assert!(values(view).starts_with("a ef off "), "{}", values(view));
    // The focus moved with no key since (an input method's text, a character's own handler).
    let name = view.fields.keys().copied().min().unwrap();
    view.doc.focus(&view.page, Some(name), false);
    view.text(&mut FakeHost, 'g' as u32);
    assert!(values(view).starts_with("ag ef off ") || values(view).starts_with("ga ef off "), "{}", values(view));
    view.doc.focus(&view.page, None, false);
    view.text(&mut FakeHost, 'h' as u32);
    assert!(!values(view).contains('h'), "nothing has the focus: {}", values(view));
}

/// A world whose DOM gave the focus to an element (`__lily_message`), and that takes nothing of what it hears: what the
/// view does with a key then is the host's alone.
#[derive(Default)]
struct Quiet {
    heard: Vec<String>,
    /// What its next turn changes in the page (the pump's), then what is given to the host.
    turn: Option<String>,
    changes: Option<String>,
}

impl JsWorld for Quiet {
    fn call(&mut self, name: &str, arg: &str) -> Result<String, String> {
        match name {
            "__lily_message" => {
                let id = json::parse(arg).and_then(|m| m.str().map(str::to_string)).unwrap_or_default();
                if id.is_empty() { host_op("blur", "") } else { host_op("focus", &id) };
            }
            "__lily_event" => self.heard.push(arg.to_string()),
            "__lily_pump" => self.changes = self.turn.take(),
            "__lily_mutations" => return Ok(self.changes.take().unwrap_or_else(|| "[]".into())),
            _ => {}
        }
        Ok(String::new())
    }
    fn run_jobs(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn load_bytecode(&mut self, _: &[u8]) -> bool {
        false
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

#[test]
fn a_key_is_dropped_where_the_windows_focus_is_not_the_pages() {
    let (_site, mut opened) = opened("parted");
    let dom = opened.dom.take().unwrap();
    let tree = json::parse(&dom.document).unwrap();
    let mut world = Quiet::default();
    let mut scripts = Scripts::start_with(&mut world, &mut opened.view, &dom, &[], (400.0, 300.0), opened.live.take());
    let view = &mut opened.view;
    draw(view);
    let mut fields: Vec<usize> = view.fields.keys().copied().collect();
    fields.sort_unstable();
    let (name, pass) = (fields[0], fields[1]);
    let go = view.page.nodes.iter().position(|n| n.name.as_deref() == Some("go")).unwrap();
    let tell = |scripts: &mut Scripts, world: &mut Quiet, view: &mut View, id: &str| {
        let id = if id.is_empty() { String::new() } else { js_id(&tree, id).to_string() };
        scripts.post_message(world, view, &json::quote(&id));
        world.heard.clear();
    };
    // Together: as FrogLight gives a key, the page first, and what it leaves to the view.
    tell(&mut scripts, &mut world, view, "name");
    for c in ['a', 'b'] {
        assert!(!script_input(&mut world, &mut scripts, view, Input::Key(c.to_ascii_uppercase() as i32, keys::PRESS, 0, Some(c), false)), "{c}: given");
        view.key(&mut FakeHost, c.to_ascii_uppercase() as i32, keys::PRESS, 0);
        assert!(!script_input(&mut world, &mut scripts, view, Input::Text(c as u32)), "{c}: its text");
        view.text(&mut FakeHost, c as u32);
    }
    assert!(values(view).split(' ').next().is_some_and(|name| name.contains("ab")), "{}", values(view));
    assert_eq!(world.heard.len(), 4, "two keys and two texts: {:?}", world.heard);

    // The page's in the first field, and the window's parted from it before each key: another field, a button, nothing.
    for (page, window, kept) in [("name", Some(pass), Some(name)), ("name", Some(go), Some(name)), ("go", Some(name), Some(go)), ("", Some(pass), None)] {
        tell(&mut scripts, &mut world, view, page);
        let before = values(view);
        let part = |view: &mut View| view.doc.focus(&view.page, window, false);
        part(view);
        assert!(script_input(&mut world, &mut scripts, view, Input::Key('X' as i32, keys::PRESS, 0, Some('x'), false)), "{page}: the key");
        assert_eq!(view.doc.focused().0, kept, "{page}: the window follows the page");
        part(view);
        assert!(script_input(&mut world, &mut scripts, view, Input::Text('x' as u32)), "{page}: the text");
        part(view);
        let committed = Composing::Commit { text: "x".into() };
        assert!(script_compose(&mut world, &mut scripts, view, &committed), "{page}: an input method's");
        part(view);
        assert!(script_input(&mut world, &mut scripts, view, Input::Key(keys::BACKSPACE, keys::REPEAT, 0, None, false)), "{page}: a key held");
        assert_eq!(values(view), before, "{page}: nothing written");
        assert!(world.heard.is_empty(), "{page}: nothing heard: {:?}", world.heard);
        assert!(!script_input(&mut world, &mut scripts, view, Input::Text('x' as u32)), "{page}: the next one is given");
    }
    // Neither takes text: the page's keys as before (a list's, a link's).
    tell(&mut scripts, &mut world, view, "");
    view.doc.focus(&view.page, Some(go), false);
    assert!(!script_input(&mut world, &mut scripts, view, Input::Key(keys::TAB, keys::PRESS, 0, None, false)));
}

/// The page's turn hides the field with the focus: the frame that follows it, which lays it out, has the page asked at once
/// whether it keeps it, once. (Asked at the start of a turn alone, it heard at the caret's next blink, half a second later.)
#[test]
fn a_field_hidden_by_a_turn_is_asked_about_after_its_frame() {
    let (_site, mut opened) = opened("hidden");
    let dom = opened.dom.take().unwrap();
    let tree = json::parse(&dom.document).unwrap();
    let mut world = Quiet::default();
    let mut scripts = Scripts::start_with(&mut world, &mut opened.view, &dom, &[], (400.0, 300.0), opened.live.take());
    let view = &mut opened.view;
    let name = js_id(&tree, "name");
    scripts.post_message(&mut world, view, &json::quote(&name.to_string()));
    for _ in 0..3 {
        scripts.frame(&mut world, view);
        draw(view);
    }
    assert!(world.heard.is_empty(), "it shows: {:?}", world.heard);
    for style in ["display: none", "visibility: hidden"] {
        scripts.post_message(&mut world, view, &json::quote(&name.to_string()));
        world.turn = Some(format!(r#"[{{"o":"attr","i":{name},"n":"style","v":"{style}"}}]"#));
        scripts.frame(&mut world, view);
        assert!(world.turn.is_none() && world.heard.is_empty(), "{style}: never a layout for the question: {:?}", world.heard);
        draw(view);
        assert!(view.wake_at().is_some_and(|at| at <= std::time::Instant::now()), "{style}: the page is woken");
        scripts.frame(&mut world, view);
        assert_eq!(std::mem::take(&mut world.heard), [r#"{"type":"unshown"}"#], "{style}");
        // (This page keeps it: it is not asked for ever.)
        for _ in 0..3 {
            draw(view);
            scripts.frame(&mut world, view);
        }
        assert!(world.heard.is_empty(), "{style}: once: {:?}", world.heard);
        world.turn = Some(format!(r#"[{{"o":"attr","i":{name},"n":"style","v":""}}]"#));
        scripts.frame(&mut world, view);
        draw(view);
    }
}

/// Pages without scripts, one in an iframe of the other: Tab goes into it and out of it, both ways, and so do the letters.
#[test]
fn without_scripts_tab_goes_into_an_iframe_and_out_of_it() {
    let page = r#"<!doctype html><html><body><input id="before" value="before"><iframe style="width:200px;height:60px" srcdoc="<input value=one><input value=two>"></iframe><input id="after" value="after"></body></html>"#;
    let (_site, mut opened) = opened_as("in-and-out", page);
    let view = &mut opened.view;
    for _ in 0..3 {
        draw(view);
    }
    let why: Vec<&str> = (0..view.page.nodes.len()).filter_map(|n| view.iframe_error(n)).collect();
    assert!((0..view.page.nodes.len()).any(|n| view.iframe_view(n).is_some()), "the iframe's page is up: {why:?}");
    for (back, all) in [(false, "before a one b two c after d"), (true, "after e two f one g before h")] {
        view.doc.focus(&view.page, None, false);
        for typed in all.split(' ').skip(1).step_by(2) {
            press(view, keys::TAB, if back { keys::MOD_SHIFT } else { 0 });
            letter(view, typed.chars().next().unwrap());
        }
        assert_eq!(values(view), if back { "h e" } else { "a d" }, "the page's own, backwards: {back}");
    }
}
