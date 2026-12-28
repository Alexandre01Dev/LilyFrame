//! Pointer Lock's host side (src/pointer_lock.rs): a page's script locks the pointer (the bridge's `pointerLock`), its host
//! then holds the system's and gives that page the movement alone, in the page's own pixels; the pointer is that page's
//! wherever it was left, over an iframe too; an iframe's page locks it as the window's page does, a sandboxed one never
//! has it held; the host takes it back. The script side is the bridge's (`tests_pointer_lock.rs`), the window's FrogLight's
//! (`pointer_hold.rs`).

use std::cell::RefCell;
use std::rc::Rc;

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::json::{self, Json};
use lilyframe_host::scripts::{Dom, JsWorld, Scripts, host_op};
use lilyframe_host::session::{self, Input};
use lilyframe_host::view::View;
use lilyframe_host::{Pointer, PointerKind};

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;

const PAGE: &str = r#"<!doctype html><html><body style="margin: 0"><div id="go" style="height: 100px"></div>
<iframe id="f" src="child.html" style="position: absolute; left: 100px; top: 200px; width: 200px; height: 100px; border: 0"></iframe>
<iframe id="boxed" sandbox="allow-scripts allow-same-origin" src="child.html" style="position: absolute; left: 400px; top: 200px; width: 200px; height: 100px; border: 0"></iframe>
</body></html>"#;
const CHILD: &str = r#"<!doctype html><html><body style="margin: 0"><div style="height: 100px"></div><script>var x = 1;</script></body></html>"#;

/// What each page heard, in order: its name and the event.
type Heard = Rc<RefCell<Vec<(&'static str, String)>>>;

/// A page's world that locks the pointer at each press, as a script's `mousedown` would, and lets go of it when told to.
#[derive(Clone)]
struct Locks {
    name: &'static str,
    heard: Heard,
}

impl JsWorld for Locks {
    fn call(&mut self, name: &str, arg: &str) -> Result<String, String> {
        if name == "__lily_event" {
            let event = json::parse(arg).unwrap();
            let kind = event.get("type").and_then(Json::str).unwrap_or("");
            if matches!(kind, "down" | "move" | "up" | "wheel" | "pointerunlock") {
                self.heard.borrow_mut().push((self.name, arg.into()));
            }
            match kind {
                "down" => _ = host_op("pointerLock", "1"),
                "pointerunlock" => _ = host_op("pointerLock", "0"),
                _ => {}
            }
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

fn draw(view: &mut View) {
    view.frame(&mut FakeHost, &mut DrawList::new(), Rect::new(0.0, 0.0, 800.0 / view.zoom(), 450.0 / view.zoom()), view.zoom()).unwrap();
}

/// Who heard what since this was last asked: the page, the event's type, and the numbers asked of it.
fn heard(all: &Heard, fields: &[&str]) -> Vec<String> {
    all.borrow_mut()
        .drain(..)
        .map(|(who, event)| {
            let e = json::parse(&event).unwrap();
            let init = e.get("init");
            let values: String = fields.iter().filter_map(|f| init?.get(f)?.num()).map(|v| format!(" {}", v.round())).collect();
            format!("{who} {}{values}", e.get("type").and_then(Json::str).unwrap())
        })
        .collect()
}

/// Runs `test` on the page, its scripts started, and those of its iframes.
fn with_page(name: &str, test: impl FnOnce(&mut Locks, &mut Scripts, &mut View, &Heard)) {
    let dir = std::env::temp_dir().join(format!("lilyframe-host-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), PAGE).unwrap();
    std::fs::write(dir.join("child.html"), CHILD).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let mut opened = lilyframe_host::open_site(&folder, "index.html", 800.0, 450.0, None).unwrap();
    let view = &mut opened.view;
    view.frame_site = Some(lilyframe_host::frames::FrameSite { root: folder.clone(), directory: folder.clone() });
    let all = Heard::default();
    let frames = Locks { name: "frame", heard: all.clone() };
    view.worlds = Some(Rc::new(move || Some(Box::new(frames.clone()) as Box<dyn JsWorld>)));
    draw(view);
    let mut world = Locks { name: "page", heard: all.clone() };
    let dom = Dom { href: "file:///index.html".into(), document: r##"{"i":0,"t":"#document","a":{},"c":[]}"##.into(), map: vec![], sources: Default::default() };
    let mut scripts = Scripts::start(&mut world, view, &dom, &[], (800.0, 450.0));
    draw(view);
    draw(view);
    all.borrow_mut().clear();
    test(&mut world, &mut scripts, view, &all);
    std::fs::remove_dir_all(&dir).ok();
}

/// A button as FrogLight gives it: to the page's scripts, then to the view.
fn button(w: &mut Locks, s: &mut Scripts, view: &mut View, kind: PointerKind, at: (f32, f32)) {
    session::script_input(w, s, view, Input::Button(kind, at, 0, 0));
    view.pointer(&mut FakeHost, Pointer { kind, x: at.0, y: at.1, button: 0, notches: 0.0, shift: false });
}

#[test]
fn the_page_that_locks_the_pointer_hears_how_far_the_hand_went() {
    with_page("lock-page", |w, s, view, all| {
        assert!(!view.holds_pointer());
        button(w, s, view, PointerKind::Down, (300.0, 50.0));
        assert!(view.holds_pointer());
        heard(all, &[]);
        let fields = ["x", "y", "movementX", "movementY"];
        session::held_move(w, s, view, (300.0, 50.0), (3000.0, -12.0), 0);
        assert_eq!(heard(all, &fields), ["page move 300 50 3000 -12"]);
        // (Zoomed twice: the hand's points are half as many of the page's pixels, as where the pointer is.)
        view.set_zoom(2.0);
        draw(view);
        session::held_move(w, s, view, (300.0, 50.0), (30.0, -12.0), 0);
        assert_eq!(heard(all, &fields), ["page move 150 25 15 -6"]);
    });
}

#[test]
fn a_locked_pointer_is_the_page_s_over_its_iframes_too() {
    with_page("lock-over", |w, s, view, all| {
        let over = (150.0, 250.0);
        button(w, s, view, PointerKind::Down, (300.0, 50.0));
        button(w, s, view, PointerKind::Up, (300.0, 50.0));
        heard(all, &[]);
        session::script_input(w, s, view, Input::Button(PointerKind::Down, over, 0, 0));
        session::script_input(w, s, view, Input::Button(PointerKind::Up, over, 0, 0));
        view.pointer(&mut FakeHost, Pointer { kind: PointerKind::Up, x: over.0, y: over.1, button: 0, notches: 0.0, shift: false });
        session::script_input(w, s, view, Input::Wheel(over, (0.0, 100.0), 0));
        assert_eq!(heard(all, &[]), ["page down", "page up", "page wheel"]);
    });
}

#[test]
fn the_host_takes_the_pointer_back_and_the_iframe_under_it_has_it_again() {
    with_page("lock-end", |w, s, view, all| {
        button(w, s, view, PointerKind::Down, (300.0, 50.0));
        button(w, s, view, PointerKind::Up, (300.0, 50.0));
        heard(all, &[]);
        session::end_pointer_lock(w, s, view);
        assert!(!view.holds_pointer());
        assert_eq!(heard(all, &[]), ["page pointerunlock"]);
        session::end_pointer_lock(w, s, view);
        assert!(heard(all, &[]).is_empty(), "said once");
        button(w, s, view, PointerKind::Down, (150.0, 250.0));
        assert_eq!(heard(all, &["x", "y"]).last().map(String::as_str), Some("frame down 50 50"));
    });
}

#[test]
fn an_iframe_s_page_locks_the_pointer_and_hears_the_movement_itself() {
    with_page("lock-frame", |w, s, view, all| {
        button(w, s, view, PointerKind::Down, (150.0, 250.0));
        button(w, s, view, PointerKind::Up, (150.0, 250.0));
        assert!(view.holds_pointer(), "its page's window holds it");
        heard(all, &[]);
        session::held_move(w, s, view, (150.0, 250.0), (-700.0, 5.0), 0);
        assert_eq!(heard(all, &["x", "y", "movementX", "movementY"]), ["frame move 50 50 -700 5"]);
        session::end_pointer_lock(w, s, view);
        assert_eq!(heard(all, &[]), ["frame pointerunlock"]);
        assert!(!view.holds_pointer());
    });
}

#[test]
fn a_sandboxed_iframe_never_has_the_system_s_pointer_held() {
    with_page("lock-boxed", |w, s, view, all| {
        button(w, s, view, PointerKind::Down, (450.0, 250.0));
        assert_eq!(heard(all, &["x", "y"]).last().map(String::as_str), Some("frame down 50 50"));
        assert!(!view.holds_pointer());
    });
}
