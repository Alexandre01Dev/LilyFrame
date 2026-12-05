//! A page drawn away from the window's corner (an Electron WebContentsView's page at its view's bounds, `view_pages.rs`):
//! its scripts hear the pointer in their own client area, as Chromium gives a view's page its events, not at the point
//! of the window it is drawn at.

use std::cell::RefCell;
use std::rc::Rc;

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::PointerKind;
use lilyframe_host::json::{self, Json};
use lilyframe_host::session::{Input, script_input};
use lilyframe_host::view::ViewOptions;

#[path = "support/glyphless_host.rs"]
mod glyphless_host;
use glyphless_host::FakeHost;

/// A world that keeps the events the page's scripts were given.
struct Events(Rc<RefCell<Vec<String>>>);

impl lilyframe_host::scripts::JsWorld for Events {
    fn call(&mut self, name: &str, arg: &str) -> Result<String, String> {
        if name == "__lily_event" {
            self.0.borrow_mut().push(arg.to_owned());
        }
        Ok(if name == "__lily_mutations" { "[]".into() } else { String::new() })
    }
    fn run_jobs(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn load_bytecode(&mut self, _: &[u8]) -> bool {
        true
    }
}

/// The point (`init.x`, `init.y`) of each pointer event of this type the scripts were given.
fn points(events: &[String], kind: &str) -> Vec<(f64, f64)> {
    events
        .iter()
        .filter_map(|e| json::parse(e))
        .filter(|e| e.get("type").and_then(Json::str) == Some(kind))
        .filter_map(|e| {
            let init = e.get("init")?;
            Some((init.get("x")?.num()?, init.get("y")?.num()?))
        })
        .collect()
}

/// A page drawn at (100, 50) of the window: a press, a move, the wheel and the pointer leaving at (130, 70) of the
/// window reach its scripts at (30, 20). Before, they were given the window's point, (130, 70): a WebContentsView's
/// page drawn beside another one heard its clicks offset by its view's corner.
#[test]
fn a_page_drawn_away_from_the_corner_hears_the_pointer_in_its_client_area() {
    let dir = std::env::temp_dir().join(format!("lilyframe-host-client-area-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("index.html"),
        "<!doctype html><html><body style=\"margin:0\"><div id=d style=\"width:300px;height:200px;background:#08f\"></div>\
         <script></script></body></html>",
    )
    .unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let mut opened = lilyframe_host::open_site(&folder, "index.html", 300.0, 200.0, Some(ViewOptions::default())).unwrap();
    let at = Rect::new(100.0, 50.0, 300.0, 200.0);
    let mut list = DrawList::new();
    opened.view.frame(&mut FakeHost, &mut list, at, 1.0).expect("a frame");
    let dom = opened.dom.take().unwrap();
    let events = Rc::new(RefCell::new(Vec::new()));
    let mut world = Events(events.clone());
    let mut scripts = lilyframe_host::scripts::Scripts::start_with(&mut world, &mut opened.view, &dom, &[], (300.0, 200.0), opened.live.take());
    let view = &mut opened.view;
    script_input(&mut world, &mut scripts, view, Input::Move((130.0, 70.0), 0));
    script_input(&mut world, &mut scripts, view, Input::Button(PointerKind::Down, (130.0, 70.0), 0, 0));
    script_input(&mut world, &mut scripts, view, Input::Button(PointerKind::Up, (130.0, 70.0), 0, 0));
    script_input(&mut world, &mut scripts, view, Input::Wheel((130.0, 70.0), (0.0, 100.0), 0));
    script_input(&mut world, &mut scripts, view, Input::Leave((130.0, 70.0), 0));
    let events = events.borrow();
    for kind in ["move", "down", "up", "wheel", "leave"] {
        assert_eq!(points(&events, kind), vec![(30.0, 20.0)], "the {kind} in the page's client area: {events:?}");
    }
    std::fs::remove_dir_all(&dir).ok();
}
