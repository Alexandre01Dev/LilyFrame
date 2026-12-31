//! The inspector's host side (docs/inspector.md): its protocol answered for a page compiled in the process, its
//! changes and their undoing, what painted a pixel, pick mode and the overlay. The pages have no text, so the tests run
//! with any fonts; each site carries one (`test_host::site_font`), for the frame needs a default face on every system.

use super::*;
use crate::draw::{DrawList, Rect};
use crate::test_host::FakeHost;
use crate::view::ViewOptions;

const WINDOW: Rect = Rect::new(0.0, 0.0, 400.0, 300.0);

/// A card of 200 by 100 with a padding of 5, a border of 2 and a margin of 10, red by its class and blue by its id, and
/// a green bar under it.
const PAGE: &str = "<!doctype html><html><head><style>\
body { margin: 0 }\
.card { width: 200px; height: 100px; margin: 10px; padding: 5px; border: 2px solid black; background: rgb(255, 0, 0) }\
#card { background: rgb(0, 0, 255) }\
.wide { width: 300px }\
</style></head><body><div id=card class=card></div><div id=bar style=\"height: 20px; background: rgb(0, 128, 0)\"></div></body></html>";

struct Opened {
    opened: crate::Opened,
    list: DrawList,
    inspector: Inspector,
    /// Last, so that it goes after the page.
    _site: crate::test_host::TempSite,
}

fn open(tag: &str) -> Opened {
    let dir = std::env::temp_dir().join(format!("lf-inspect-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let page = PAGE.replacen("<head>", &format!("<head>{}", crate::test_host::site_font(&dir)), 1);
    std::fs::write(dir.join("index.html"), page).unwrap();
    let opened = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
    let mut o = Opened { opened, list: DrawList::new(), inspector: Inspector::new(), _site: crate::test_host::TempSite(dir) };
    o.frame();
    o
}

impl Opened {
    /// One frame, its owners tracked; the page compiled again first when a change asked for it.
    fn frame(&mut self) {
        if self.inspector.recompile {
            let live = self.opened.live.as_mut().unwrap();
            self.inspector.recompile_site(live, &mut self.opened.view).expect("compiled again");
        }
        self.list.clear();
        self.list.track_owners = true;
        self.opened.view.frame(&mut FakeHost, &mut self.list, WINDOW, 1.0).expect("a frame");
    }

    fn ask(&mut self, request: &str) -> Json {
        let mut t = Target {
            view: &mut self.opened.view,
            scripts: None,
            live: self.opened.live.as_mut(),
            list: Some(&self.list),
            info: HostInfo { host: "test".into(), title: "Card".into(), ..HostInfo::default() },
        };
        self.inspector.handle(&json::parse(request).expect("a request"), &mut t)
    }

    /// The answer's result, or a failure naming its error.
    #[track_caller]
    fn result(&mut self, request: &str) -> Json {
        let answer = self.ask(request);
        if let Some(e) = answer.get("error") {
            panic!("{request} failed: {e:?}");
        }
        answer.get("result").cloned().expect("a result")
    }

    fn id(&self, html_id: &str) -> String {
        let dom = self.opened.live.as_ref().unwrap().dom();
        NodeRef::Element(dom.find_by_id(DOCUMENT, html_id).expect(html_id)).name()
    }

    fn rect(&mut self, html_id: &str) -> Vec<f64> {
        let node = self.id(html_id);
        let d = self.result(&format!(r#"{{"id":1,"op":"node.describe","node":"{node}"}}"#));
        d.get("box").and_then(|b| b.get("rect")).map(|r| r.array().iter().map(|v| v.num().unwrap()).collect()).unwrap_or_default()
    }

    /// The colour of the topmost rectangle at a point, and the node it was drawn for.
    fn painted(&mut self, x: f32, y: f32) -> (String, String) {
        let p = self.result(&format!(r#"{{"id":1,"op":"paint.at","x":{x},"y":{y}}}"#));
        let items = p.get("items").unwrap().array().to_vec();
        let top = items.iter().find(|i| i.get("kind").and_then(Json::str) == Some("rect")).expect("a rectangle there");
        (top.get("rgba").and_then(Json::str).unwrap().to_string(), top.get("node").and_then(Json::str).unwrap_or("").to_string())
    }

    fn style_attr(&self, html_id: &str) -> Option<String> {
        let dom = self.opened.live.as_ref().unwrap().dom();
        let e = dom.find_by_id(DOCUMENT, html_id).unwrap();
        dom[e].attr("style").map(str::to_string)
    }
}

#[test]
fn node_names_read_back() {
    assert_eq!(NodeRef::parse("e12"), Some(NodeRef::Element(12)));
    assert_eq!(NodeRef::parse("n3"), Some(NodeRef::Core(3)));
    for bad in ["", "e", "x1", "e-1", "e1.5", "f2"] {
        assert_eq!(NodeRef::parse(bad), None, "{bad}");
    }
    assert_eq!(NodeRef::Element(40).name(), "e40");
    assert_eq!(NodeRef::parse(&NodeRef::Core(7).name()), Some(NodeRef::Core(7)));
}

#[test]
fn a_style_attribute_keeps_its_switched_off_declarations_in_comments() {
    let decls = inline_declarations("color: red; /* margin: 0; */ background: url(a;b.png) !important");
    assert_eq!(decls.len(), 3, "{decls:?}");
    assert_eq!((decls[0].property.as_str(), decls[0].value.as_str(), decls[0].disabled), ("color", "red", false));
    assert_eq!((decls[1].property.as_str(), decls[1].disabled), ("margin", true));
    assert_eq!((decls[2].property.as_str(), decls[2].value.as_str(), decls[2].important), ("background", "url(a;b.png)", true));
    let text = inline_text(&decls);
    assert_eq!(text, "color: red; /* margin: 0; */ background: url(a;b.png) !important;");
    assert_eq!(inline_declarations(&text), decls);
    assert!(inline_declarations("").is_empty());
    assert!(inline_declarations("/* unclosed").iter().all(|d| d.disabled));
}

#[test]
fn what_painted_a_point_is_found_through_clips_matrices_and_layers() {
    let mut list = DrawList::new();
    list.rect(Rect::new(0.0, 0.0, 100.0, 100.0), 0xFF00_00FF, 0.0, None);
    list.push_clip(Rect::new(0.0, 0.0, 50.0, 50.0));
    list.rect(Rect::new(0.0, 0.0, 100.0, 100.0), 0x00FF_00FF, 0.0, None);
    list.pop_clip();
    list.push_matrix([1.0, 0.0, 0.0, 1.0, 200.0, 0.0]);
    list.rect(Rect::new(0.0, 0.0, 10.0, 10.0), 0x0000_FFFF, 0.0, None);
    list.pop_matrix();
    list.push_layer(0.5);
    list.rect(Rect::new(300.0, 0.0, 10.0, 10.0), 0xFFFF_FFFF, 0.0, None);
    list.pop_layer();
    list.ring(Rect::new(0.0, 200.0, 100.0, 100.0), 0x0000_00FF, 4.0, 0.0);
    let colours = |x: f32, y: f32| items_at(&list, x, y).iter().map(|&(i, _, _)| list.items[i].rgba).collect::<Vec<_>>();
    assert_eq!(colours(25.0, 25.0), [0x00FF_00FF, 0xFF00_00FF], "the clipped one on top");
    assert_eq!(colours(75.0, 75.0), [0xFF00_00FF], "the clip cuts the green one");
    let moved = items_at(&list, 205.0, 5.0);
    assert_eq!(moved.len(), 1);
    assert_eq!(moved[0].1, Rect::new(200.0, 0.0, 10.0, 10.0), "where the matrix puts it");
    let layered = items_at(&list, 305.0, 5.0);
    assert_eq!((list.items[layered[0].0].rgba, layered[0].2), (0xFFFF_FFFF, 1), "inside one layer");
    assert_eq!(colours(2.0, 250.0), [0x0000_00FF], "a ring's edge");
    assert!(colours(50.0, 250.0).is_empty(), "a ring's hole paints nothing");
    assert!(colours(150.0, 150.0).is_empty());
}

#[test]
fn owner_marks_name_the_view_and_the_node_of_each_item() {
    let mut list = DrawList::new();
    list.rect(Rect::new(0.0, 0.0, 1.0, 1.0), 0xFF, 0.0, None);
    list.mark_owner(Some(9));
    assert!(list.owner_marks.is_empty(), "nothing is kept unless asked");
    list.track_owners = true;
    let before = list.owner_view_enter(7);
    list.mark_owner(Some(3));
    list.rect(Rect::new(0.0, 0.0, 1.0, 1.0), 0xFF, 0.0, None);
    list.mark_owner(Some(3));
    list.rect(Rect::new(0.0, 0.0, 1.0, 1.0), 0xFF, 0.0, None);
    list.mark_owner(Some(4));
    list.mark_owner(Some(5));
    list.rect(Rect::new(0.0, 0.0, 1.0, 1.0), 0xFF, 0.0, None);
    list.owner_view_leave(before);
    list.rect(Rect::new(0.0, 0.0, 1.0, 1.0), 0xFF, 0.0, None);
    assert_eq!(list.owner_of(0), (0, None));
    assert_eq!(list.owner_of(1), (7, Some(3)));
    assert_eq!(list.owner_of(2), (7, Some(3)));
    assert_eq!(list.owner_of(3), (7, Some(5)), "the last mark before an item wins");
    assert_eq!(list.owner_of(4), (0, None));
    list.clear();
    assert!(list.owner_marks.is_empty());
}

#[test]
fn the_tree_and_a_description_read_the_page() {
    let mut o = open("describe");
    let hello = o.result(r#"{"id":1,"op":"hello"}"#);
    assert_eq!(hello.get("kind").and_then(Json::str), Some("page"));
    let features: Vec<&str> = hello.get("features").unwrap().array().iter().filter_map(Json::str).collect();
    for f in ["tree", "rules", "edit", "undo", "paint"] {
        assert!(features.contains(&f), "{f} in {features:?}");
    }
    assert!(!features.contains(&"console"), "no scripts, no console");
    // The document, its html, its body, the card.
    let root = o.result(r#"{"id":2,"op":"tree.root"}"#);
    assert_eq!(root.get("node").and_then(Json::str), Some("e0"));
    let html = root.get("children").unwrap().array().iter().find(|r| r.get("tag").and_then(Json::str) == Some("html")).cloned().expect("html");
    let html_id = html.get("node").and_then(Json::str).unwrap().to_string();
    let kids = o.result(&format!(r#"{{"id":3,"op":"tree.children","node":"{html_id}"}}"#));
    let body = kids.array().iter().find(|r| r.get("tag").and_then(Json::str) == Some("body")).cloned().expect("body");
    let body_id = body.get("node").and_then(Json::str).unwrap().to_string();
    let rows = o.result(&format!(r#"{{"id":4,"op":"tree.children","node":"{body_id}"}}"#));
    let card = o.id("card");
    let row = rows.array().iter().find(|r| r.get("node").and_then(Json::str) == Some(card.as_str())).expect("the card in the body");
    assert_eq!(row.get("shown").and_then(Json::boolean), Some(true));
    let path = o.result(&format!(r#"{{"id":5,"op":"tree.path","node":"{card}"}}"#));
    let path: Vec<&str> = path.array().iter().filter_map(Json::str).collect();
    assert_eq!(path, ["e0", html_id.as_str(), body_id.as_str(), card.as_str()]);

    let d = o.result(&format!(r#"{{"id":6,"op":"node.describe","node":"{card}"}}"#));
    assert_eq!(d.get("label").and_then(Json::str), Some("div#card.card"));
    // Its border box where it is drawn: 200 + 2 × 5 + 2 × 2 wide, at its margin.
    assert_eq!(o.rect("card"), [10.0, 10.0, 214.0, 114.0]);
    let b = d.get("box").unwrap();
    assert_eq!(b.get("padding").unwrap().array().iter().map(|v| v.num().unwrap()).collect::<Vec<_>>(), [5.0; 4]);
    assert_eq!(b.get("margin").unwrap().array().iter().map(|v| v.num().unwrap()).collect::<Vec<_>>(), [10.0; 4]);
    assert_eq!(d.get("layout").and_then(|l| l.get("display")).and_then(Json::str), Some("block"));
    // The rules: its own style first, then #card over .card, whose background #card overrides.
    let rules = d.get("rules").unwrap().array();
    let selectors: Vec<&str> = rules.iter().filter(|r| r.get("origin").and_then(Json::str) != Some("user-agent")).filter_map(|r| r.get("selectors").and_then(Json::str)).collect();
    assert_eq!(selectors, ["element.style", "#card", ".card"]);
    let class_rule = rules.iter().find(|r| r.get("selectors").and_then(Json::str) == Some(".card")).unwrap();
    let background = class_rule.get("declarations").unwrap().array().iter().find(|d| d.get("property").and_then(Json::str) == Some("background")).unwrap();
    assert_eq!(background.get("overridden").and_then(Json::boolean), Some(true));
    let computed = d.get("computed").unwrap();
    assert_eq!(computed.get("background").and_then(|c| c.get("from")).and_then(Json::str), Some("#card"));
    assert_eq!(computed.get("width").and_then(|c| c.get("value")).and_then(Json::str), Some("200px"));
    assert_eq!(d.get("classes").unwrap().array().iter().filter_map(Json::str).collect::<Vec<_>>(), ["card"]);
}

#[test]
fn a_rules_declaration_switched_off_and_edited_shows_and_is_undone() {
    let mut o = open("toggle");
    let card = o.id("card");
    assert_eq!(o.painted(100.0, 50.0), ("#0000ffff".to_string(), card.clone()), "blue, by #card");
    let d = o.result(&format!(r#"{{"id":1,"op":"node.describe","node":"{card}"}}"#));
    let rule = d.get("rules").unwrap().array().iter().find(|r| r.get("selectors").and_then(Json::str) == Some("#card")).cloned().unwrap();
    let rule_id = rule.get("rule").and_then(Json::str).unwrap().to_string();
    let decl = rule.get("declarations").unwrap().array()[0].get("index").and_then(Json::int).unwrap();
    o.result(&format!(r#"{{"id":2,"op":"style.toggle","node":"{card}","rule":"{rule_id}","decl":{decl},"on":false}}"#));
    assert!(o.inspector.recompile, "the page is compiled again");
    o.frame();
    assert_eq!(o.painted(100.0, 50.0).0, "#ff0000ff", "red, by .card, once #card's background is off");
    let d = o.result(&format!(r#"{{"id":3,"op":"node.describe","node":"{card}"}}"#));
    let rule = d.get("rules").unwrap().array().iter().find(|r| r.get("selectors").and_then(Json::str) == Some("#card")).cloned().unwrap();
    assert_eq!(rule.get("declarations").unwrap().array()[0].get("disabled").and_then(Json::boolean), Some(true));
    // Its value edited, then undone twice.
    o.result(&format!(r#"{{"id":4,"op":"style.set","node":"{card}","rule":"{rule_id}","decl":{decl},"property":"background","value":"rgb(255, 255, 0)"}}"#));
    o.frame();
    assert_eq!(o.painted(100.0, 50.0).0, "#ffff00ff");
    assert_eq!(o.inspector.change_labels().len(), 2);
    o.result(r#"{"id":5,"op":"undo"}"#);
    o.frame();
    assert_eq!(o.painted(100.0, 50.0).0, "#ff0000ff", "back to switched off");
    o.result(r#"{"id":6,"op":"undo"}"#);
    o.frame();
    assert_eq!(o.painted(100.0, 50.0).0, "#0000ffff", "back to blue");
    assert!(o.ask(r#"{"id":7,"op":"undo"}"#).get("error").is_some(), "nothing left to undo");
    // A value that is no declaration is refused, and changes nothing.
    assert!(o.ask(&format!(r#"{{"id":8,"op":"style.set","node":"{card}","rule":"{rule_id}","decl":{decl},"property":"background","value":";"}}"#)).get("error").is_some());
    assert!(o.inspector.change_labels().is_empty());
    o.inspector.close();
}

#[test]
fn an_element_hidden_and_removed_is_put_back() {
    let mut o = open("hide");
    let card = o.id("card");
    let bar_y = o.rect("bar")[1];
    assert_eq!(bar_y, 134.0);
    let hidden = o.result(&format!(r#"{{"id":1,"op":"node.hide","node":"{card}","how":"display"}}"#));
    assert_eq!(hidden.get("hidden").and_then(Json::boolean), Some(true));
    assert_eq!(o.style_attr("card").as_deref(), Some("display: none !important;"));
    o.frame();
    assert_eq!(o.rect("bar")[1], 0.0, "the bar takes its place");
    // Hidden again: shown.
    let hidden = o.result(&format!(r#"{{"id":2,"op":"node.hide","node":"{card}","how":"display"}}"#));
    assert_eq!(hidden.get("hidden").and_then(Json::boolean), Some(false));
    o.frame();
    assert_eq!(o.rect("bar")[1], bar_y);
    // Hidden by its visibility: it keeps its room.
    o.result(&format!(r#"{{"id":3,"op":"node.hide","node":"{card}","how":"visibility"}}"#));
    o.frame();
    assert_eq!(o.rect("bar")[1], bar_y);
    assert_ne!(o.painted(100.0, 50.0).1, card, "nothing of it is painted");
    o.result(r#"{"id":4,"op":"undo"}"#);
    o.result(r#"{"id":5,"op":"undo"}"#);
    o.result(r#"{"id":6,"op":"undo"}"#);
    assert_eq!(o.style_attr("card"), None, "the attribute as it was: none");
    // Removed, then put back where it was.
    o.result(&format!(r#"{{"id":7,"op":"node.remove","node":"{card}"}}"#));
    o.frame();
    assert!(o.opened.live.as_ref().unwrap().dom().find_by_id(DOCUMENT, "card").is_none());
    assert_eq!(o.rect("bar")[1], 0.0);
    o.result(r#"{"id":8,"op":"undo"}"#);
    o.frame();
    assert_eq!(o.id("card"), card, "the same element");
    assert_eq!(o.rect("bar")[1], bar_y);
    assert_eq!(o.painted(100.0, 50.0), ("#0000ffff".to_string(), card));
    // The document's element stays.
    let html = o.result(r#"{"id":9,"op":"tree.root"}"#).get("children").unwrap().array().iter().find(|r| r.get("tag").and_then(Json::str) == Some("html")).cloned().unwrap();
    assert!(o.ask(&format!(r#"{{"id":10,"op":"node.remove","node":"{}"}}"#, html.get("node").and_then(Json::str).unwrap())).get("error").is_some());
}

#[test]
fn classes_and_the_style_attribute_are_changed_and_undone() {
    let mut o = open("classes");
    let card = o.id("card");
    o.result(&format!(r#"{{"id":1,"op":"class.toggle","node":"{card}","name":"wide"}}"#));
    o.frame();
    assert_eq!(o.rect("card")[2], 314.0, "300 wide with its padding and border");
    o.result(&format!(r#"{{"id":2,"op":"style.set","node":"{card}","rule":"inline","decl":-1,"property":"height","value":"50px"}}"#));
    o.frame();
    assert_eq!(o.rect("card")[3], 64.0);
    // The attribute's declaration switched off, then back on.
    o.result(&format!(r#"{{"id":3,"op":"style.toggle","node":"{card}","rule":"inline","decl":0,"on":false}}"#));
    assert_eq!(o.style_attr("card").as_deref(), Some("/* height: 50px; */"));
    o.frame();
    assert_eq!(o.rect("card")[3], 114.0);
    let d = o.result(&format!(r#"{{"id":4,"op":"node.describe","node":"{card}"}}"#));
    let inline = d.get("rules").unwrap().array()[0].get("declarations").unwrap().array()[0].clone();
    assert_eq!(inline.get("disabled").and_then(Json::boolean), Some(true));
    for id in 5..8 {
        o.result(&format!(r#"{{"id":{id},"op":"undo"}}"#));
    }
    o.frame();
    assert_eq!(o.rect("card"), [10.0, 10.0, 214.0, 114.0]);
    let dom = o.opened.live.as_ref().unwrap().dom();
    let e = dom.find_by_id(DOCUMENT, "card").unwrap();
    assert_eq!(dom[e].attr("class"), Some("card"));
    assert!(o.ask(&format!(r#"{{"id":9,"op":"class.toggle","node":"{card}","name":"two words"}}"#)).get("error").is_some());
}

#[test]
fn pick_mode_follows_the_pointer_and_a_press_selects() {
    let mut o = open("pick");
    let card = o.id("card");
    assert!(!o.inspector.pick_pointer(&o.opened.view, 100.0, 50.0, false), "not in pick mode: the page's");
    o.result(r#"{"id":1,"op":"overlay.pick","on":true}"#);
    assert!(o.inspector.pick_pointer(&o.opened.view, 100.0, 50.0, false));
    assert_eq!(o.inspector.highlight, NodeRef::parse(&card));
    assert!(o.inspector.pick_pointer(&o.opened.view, 100.0, 50.0, true), "the press is the inspector's");
    assert!(!o.inspector.pick);
    assert_eq!(o.inspector.selected, NodeRef::parse(&card));
    let events: Vec<Json> = o.inspector.take_events().iter().map(|e| json::parse(e).unwrap()).collect();
    let names: Vec<&str> = events.iter().filter_map(|e| e.get("event").and_then(Json::str)).collect();
    assert_eq!(names, ["hovered", "picked"]);
    assert_eq!(events[1].get("node").and_then(Json::str), Some(card.as_str()));
    assert!(o.inspector.take_events().is_empty());
}

/// The page zoomed (Ctrl and the wheel, `--zoom`): the host lays it out for the window over the zoom and draws it that
/// much larger, and the pointer comes in the window's points. Pick mode finds what is under it where the page is drawn,
/// as the page's own events do: at 125 % the card's right edge (page x 220) is under the window's x 275, past the card
/// in the page's units; at 80 % its left edge (page x 12) is under the window's x 9.6, in its margin.
#[test]
fn pick_mode_finds_what_is_drawn_under_the_pointer_at_any_zoom() {
    for (zoom, page) in [(1.0f32, (100.0f32, 50.0f32)), (1.25, (220.0, 50.0)), (0.8, (12.0, 50.0))] {
        let mut o = open(&format!("pick-zoom-{}", (zoom * 100.0) as u32));
        let card = o.id("card");
        o.opened.view.set_zoom(zoom);
        let bounds = Rect::new(0.0, 0.0, WINDOW.w / zoom, WINDOW.h / zoom);
        o.opened.view.frame(&mut FakeHost, &mut o.list, bounds, zoom).expect("a frame");
        o.result(r#"{"id":1,"op":"overlay.pick","on":true}"#);
        let window = (page.0 * zoom, page.1 * zoom);
        assert!(o.inspector.pick_pointer(&o.opened.view, window.0, window.1, false));
        assert_eq!(o.inspector.highlight, NodeRef::parse(&card), "at {}%: hovered", zoom * 100.0);
        assert!(o.inspector.pick_pointer(&o.opened.view, window.0, window.1, true));
        assert_eq!(o.inspector.selected, NodeRef::parse(&card), "at {}%: picked", zoom * 100.0);
        let events: Vec<Json> = o.inspector.take_events().iter().map(|e| json::parse(e).unwrap()).collect();
        let picked = events.iter().find(|e| e.get("event").and_then(Json::str) == Some("picked")).expect("picked");
        let at = (picked.get("x").and_then(Json::num).unwrap(), picked.get("y").and_then(Json::num).unwrap());
        assert!((at.0 - page.0 as f64).abs() < 0.01 && (at.1 - page.1 as f64).abs() < 0.01, "in the page's units: {at:?}");
    }
}

#[test]
fn the_overlay_draws_the_boxes_over_the_frame() {
    let mut o = open("overlay");
    let card = o.id("card");
    o.result(&format!(r#"{{"id":1,"op":"overlay.highlight","node":"{card}"}}"#));
    let before = o.list.items.len();
    let dom = o.opened.live.as_ref().unwrap().dom().clone();
    o.inspector.draw_overlay(&mut o.opened.view, &mut FakeHost, &mut o.list, Some(&dom));
    let drawn = &o.list.items[before..];
    // The margin's top band, the content's rectangle.
    assert!(drawn.iter().any(|i| i.rgba == MARGIN_TINT && i.rect == Rect::new(0.0, 0.0, 234.0, 10.0)), "{drawn:?}");
    assert!(drawn.iter().any(|i| i.rgba == CONTENT_TINT && i.rect == Rect::new(17.0, 17.0, 200.0, 100.0)));
    // The margin and the padding hatched: lines turned 45°, each within its band.
    for (line, band) in [(MARGIN_LINE, Rect::new(0.0, 0.0, 234.0, 134.0)), (PADDING_LINE, Rect::new(12.0, 12.0, 210.0, 110.0))] {
        let lines: Vec<_> = drawn.iter().filter(|i| i.rgba == line).collect();
        assert!(lines.len() > 20, "{line:08x}: {} lines", lines.len());
        assert!(lines.iter().all(|i| i.matrix != 0 && i.clip >= 0));
        for i in &lines {
            let clip = o.list.clips[i.clip as usize];
            assert!(clip.x >= band.x && clip.right() <= band.right() + 0.01 && clip.y >= band.y && clip.bottom() <= band.bottom() + 0.01, "{clip:?}");
        }
    }
    // The page around the box dimmed, the box itself not: above its margin, and beside it.
    let scrim: Vec<Rect> = drawn.iter().filter(|i| i.rgba == SCRIM).map(|i| i.rect).collect();
    assert!(scrim.contains(&Rect::new(0.0, 134.0, 400.0, 166.0)), "{scrim:?}");
    assert!(scrim.contains(&Rect::new(234.0, 0.0, 166.0, 134.0)), "{scrim:?}");
    assert!(scrim.iter().all(|r| r.intersect(&Rect::new(0.0, 0.0, 234.0, 134.0)).is_empty()));
    // Its outline in the accent, glowing out from it.
    assert!(drawn.iter().any(|i| i.rgba == ACCENT && i.rect == Rect::new(10.0, 10.0, 214.0, 114.0)));
    assert!(drawn.iter().any(|i| i.rgba >> 8 == ACCENT >> 8 && i.rgba & 0xFF < 0xFF && i.rect.x < 10.0), "a glow around it");
    // Nothing of it belongs to the page.
    for i in before..o.list.items.len() {
        assert_eq!(o.list.owner_of(i).1, None);
    }
}

#[test]
fn a_models_context_carries_the_selection() {
    let mut o = open("context");
    let card = o.id("card");
    o.result(&format!(r#"{{"id":1,"op":"node.select","node":"{card}"}}"#));
    o.result(&format!(r#"{{"id":2,"op":"node.hide","node":"{}","how":"opacity"}}"#, o.id("bar")));
    let c = o.result(r#"{"id":3,"op":"agent.context"}"#);
    assert_eq!(c.get("selection").and_then(Json::str), Some(card.as_str()));
    let html = c.get("html").and_then(Json::str).unwrap();
    assert!(html.starts_with("<div id=\"card\" class=\"card\">"), "{html}");
    let rules: Vec<&str> = c.get("rules").unwrap().array().iter().filter_map(Json::str).collect();
    assert!(rules.iter().any(|r| r.starts_with(".card { ") && r.contains("~~background: rgb(255, 0, 0);~~")), "{rules:?}");
    assert!(c.get("changes").unwrap().array().len() == 1);
    assert!(c.get("parent").and_then(Json::str).unwrap().ends_with("body"));
}

#[test]
fn agents_are_counted_can_open_the_inspector_and_their_selection_is_announced() {
    let mut o = open("agents");
    assert_eq!(o.result(r#"{"id":1,"op":"hello"}"#).get("agents").and_then(Json::num), Some(0.0));
    // A host counts the agents connected: a UI opened later shows that one is.
    o.inspector.agents = 2;
    assert_eq!(o.result(r#"{"id":2,"op":"hello"}"#).get("agents").and_then(Json::num), Some(2.0));
    // `open`: a request to the host, as `close` is.
    assert!(!o.inspector.open_request);
    o.result(r#"{"id":3,"op":"open"}"#);
    assert!(o.inspector.open_request);
    // The UI's own `node.select` raises no event (it would race with its next one); an agent's is announced by the host.
    let card = o.id("card");
    o.inspector.take_events();
    o.result(&format!(r#"{{"id":4,"op":"node.select","node":"{card}"}}"#));
    assert!(o.inspector.take_events().is_empty());
    o.inspector.selected_by("claude");
    let events = o.inspector.take_events();
    assert_eq!(events.len(), 1);
    let e = json::parse(&events[0]).unwrap();
    assert_eq!(e.get("event").and_then(Json::str), Some("select"));
    assert_eq!(e.get("node").and_then(Json::str), Some(card.as_str()));
    assert_eq!(e.get("by").and_then(Json::str), Some("claude"));
    // An agent connecting and leaving.
    o.inspector.agent(true, "claude");
    assert!(o.inspector.take_events()[0].contains(r#""event":"agent""#));
}

/// The test page as a bundle with no DOM (its picture only, as FrogLight's start-up snapshot writes it): a page the core
/// provider answers for, as it does for any document lilyframe-ui lays out without a DOM.
fn open_core(tag: &str) -> (crate::Opened, DrawList, crate::test_host::TempSite) {
    let dir = std::env::temp_dir().join(format!("lf-inspect-core-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let page = PAGE.replacen("<head>", &format!("<head>{}", crate::test_host::site_font(&dir)), 1);
    std::fs::write(dir.join("index.html"), page).unwrap();
    let mut live = crate::live::LiveSite::open(&dir.to_string_lossy(), "index.html", 400.0, 300.0).unwrap();
    let bytes = live.compile().unwrap().write_page();
    let mut opened = crate::open_bundle(crate::bundle::Bundle::parse(&bytes).unwrap(), Some(ViewOptions::default())).unwrap();
    let mut list = DrawList::new();
    list.track_owners = true;
    opened.view.frame(&mut FakeHost, &mut list, WINDOW, 1.0).expect("a frame");
    (opened, list, crate::test_host::TempSite(dir))
}

#[test]
fn a_page_without_a_dom_is_inspected_through_its_core_nodes() {
    let (mut opened, mut list, _site) = open_core("nodes");
    assert!(opened.live.is_none() && opened.view.page.live().is_none(), "no DOM");
    let mut inspector = Inspector::new();
    let ask = |inspector: &mut Inspector, opened: &mut crate::Opened, list: &DrawList, request: &str| -> Json {
        let mut t = Target { view: &mut opened.view, scripts: None, live: None, list: Some(list), info: HostInfo::default() };
        inspector.handle(&json::parse(request).unwrap(), &mut t)
    };
    // What it offers: the tree, boxes, paint; no rules, no changes.
    let hello = ask(&mut inspector, &mut opened, &list, r#"{"id":1,"op":"hello"}"#);
    let hello = hello.get("result").unwrap();
    assert_eq!(hello.get("kind").and_then(Json::str), Some("core"));
    let features: Vec<&str> = hello.get("features").unwrap().array().iter().filter_map(Json::str).collect();
    for f in ["tree", "overlay", "pick", "describe", "paint"] {
        assert!(features.contains(&f), "{f}: {features:?}");
    }
    for f in ["rules", "edit", "hide", "remove", "console"] {
        assert!(!features.contains(&f), "{f}: {features:?}");
    }
    // What painted the card's middle: a core node, named `n<index>`.
    let painted = ask(&mut inspector, &mut opened, &list, r#"{"id":2,"op":"paint.at","x":100,"y":50}"#);
    let items = painted.get("result").and_then(|r| r.get("items")).unwrap().array().to_vec();
    let top = items.iter().find(|i| i.get("kind").and_then(Json::str) == Some("rect")).expect("a rectangle");
    assert_eq!(top.get("rgba").and_then(Json::str), Some("#0000ffff"), "{top:?}");
    let card = top.get("node").and_then(Json::str).expect("its node").to_string();
    assert!(card.starts_with('n'), "{card}");
    // Its description: the box the core laid out, its values, and no rules.
    let d = ask(&mut inspector, &mut opened, &list, &format!(r#"{{"id":3,"op":"node.describe","node":"{card}"}}"#));
    let d = d.get("result").unwrap_or_else(|| panic!("{d:?}"));
    let rect: Vec<f64> = d.get("box").and_then(|b| b.get("rect")).unwrap().array().iter().map(|v| v.num().unwrap()).collect();
    assert_eq!(rect, vec![10.0, 10.0, 214.0, 114.0]);
    assert!(d.get("rules").map_or(true, |r| r.array().is_empty()));
    // The tree reaches it: its path from the root, and the root's children.
    let path = ask(&mut inspector, &mut opened, &list, &format!(r#"{{"id":4,"op":"tree.path","node":"{card}"}}"#));
    let path: Vec<String> = path.get("result").unwrap().array().iter().filter_map(Json::str).map(str::to_string).collect();
    assert!(path.len() >= 2 && path.last() == Some(&card), "{path:?}");
    let root = ask(&mut inspector, &mut opened, &list, r#"{"id":5,"op":"tree.root"}"#);
    assert!(root.get("result").is_some(), "{root:?}");
    let parent = &path[path.len() - 2];
    let children = ask(&mut inspector, &mut opened, &list, &format!(r#"{{"id":6,"op":"tree.children","node":"{parent}"}}"#));
    assert!(children.get("result").unwrap().array().iter().any(|c| c.get("node").and_then(Json::str) == Some(card.as_str())));
    // A change is refused and says why; the context still names the node.
    let hidden = ask(&mut inspector, &mut opened, &list, &format!(r#"{{"id":7,"op":"node.hide","node":"{card}","how":"opacity"}}"#));
    assert!(hidden.get("error").and_then(Json::str).is_some_and(|e| !e.is_empty()), "{hidden:?}");
    let c = ask(&mut inspector, &mut opened, &list, &format!(r#"{{"id":8,"op":"agent.context","node":"{card}"}}"#));
    assert_eq!(c.get("result").and_then(|r| r.get("selection")).and_then(Json::str), Some(card.as_str()));
    // The overlay outlines it where the core laid it out.
    ask(&mut inspector, &mut opened, &list, &format!(r#"{{"id":9,"op":"overlay.highlight","node":"{card}"}}"#));
    let before = list.items.len();
    inspector.draw_overlay(&mut opened.view, &mut FakeHost, &mut list, None);
    assert!(list.items[before..].iter().any(|i| i.rgba == ACCENT && i.rect == Rect::new(10.0, 10.0, 214.0, 114.0)));
}

#[test]
fn requests_that_cannot_be_answered_say_why() {
    let mut o = open("errors");
    for request in [
        r#"{"id":1,"op":"no.such.thing"}"#,
        r#"{"id":2,"op":"node.describe","node":"x"}"#,
        r#"{"id":3,"op":"node.describe","node":"e999999"}"#,
        r#"{"id":4,"op":"console.eval","code":"1"}"#,
        r#"{"id":5,"op":"style.toggle","node":"e1","rule":"12345","decl":0,"on":false}"#,
    ] {
        let answer = o.ask(request);
        assert!(answer.get("error").and_then(Json::str).is_some_and(|e| !e.is_empty()), "{request}: {answer:?}");
        assert_eq!(answer.get("id"), json::parse(request).unwrap().get("id"));
    }
    let mut t = Target { view: &mut o.opened.view, scripts: None, live: o.opened.live.as_mut(), list: None, info: HostInfo::default() };
    let answers = o.inspector.handle_batch("[{\"id\":1,\"op\":\"hello\"},{\"id\":2,\"op\":\"stats\"}]", &mut t);
    assert_eq!(answers.len(), 2);
    assert!(o.inspector.handle_batch("[{", &mut t)[0].contains("malformed"));
}

#[test]
fn the_ui_is_written_with_the_panels_of_the_folders_named() {
    let root = std::env::temp_dir().join(format!("lily-inspector-ui-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let (ui, more) = (root.join("ui"), root.join("plugins"));
    std::fs::create_dir_all(&more).unwrap();
    std::fs::write(more.join("b.js"), "globalThis.second = 2;").unwrap();
    std::fs::write(more.join("a.js"), "globalThis.first = 1;").unwrap();
    std::fs::write(more.join("notes.txt"), "not a panel").unwrap();
    write_ui(&ui, &[more.clone(), root.join("missing")]).unwrap();
    for (name, text) in ui_files() {
        let source = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("inspector").join(name)).unwrap();
        assert_eq!(*text, source, "{name} as it was packed");
        if of_the_ui(name) {
            assert_eq!(std::fs::read_to_string(ui.join(name)).unwrap(), *text, "{name}");
        }
    }
    let index = ui_file("index.html");
    for name in ["inspector.css", "inspector.js", "plugins.js"] {
        assert!(index.contains(name), "index.html does not load {name}");
    }
    let plugins = std::fs::read_to_string(ui.join("plugins.js")).unwrap();
    let at = |what: &str| plugins.find(what).unwrap_or_else(|| panic!("{what} is not in plugins.js"));
    assert!(at("addPanel") < at("globalThis.first") && at("globalThis.first") < at("globalThis.second"), "the bundled panels first, then by name");
    assert!(!plugins.contains("not a panel"));
    // Written again unchanged, a file is left as it is (a running page's files are not touched).
    let before = std::fs::metadata(ui.join("inspector.js")).unwrap().modified().unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    write_ui(&ui, &[]).unwrap();
    assert_eq!(std::fs::metadata(ui.join("inspector.js")).unwrap().modified().unwrap(), before);
    std::fs::remove_dir_all(&root).unwrap();
}

#[test]
fn each_panel_runs_apart_and_one_that_throws_is_reported() {
    let script = plugins_script(&[("it's.js".to_string(), "throw new Error('no');".to_string()), ("b.js".to_string(), "ok();".to_string())]);
    assert_eq!(script.matches("try { (function () {").count(), 2);
    assert_eq!(script.matches("} catch (e) { console.error('inspector plugin ' + ").count(), 2);
    // A name is a quoted string: a quote in it does not end the script's own.
    assert!(script.contains(&json::quote("it's.js")));
    assert!(script.find("throw new Error").unwrap() < script.find("ok();").unwrap());
}

#[test]
fn the_selection_at_rest_is_outlined_not_covered() {
    let mut o = open("quiet");
    let card = o.id("card");
    o.result(&format!(r#"{{"id":1,"op":"node.select","node":"{card}"}}"#));
    let dom = o.opened.live.as_ref().unwrap().dom().clone();
    let before = o.list.items.len();
    o.inspector.draw_overlay(&mut o.opened.view, &mut FakeHost, &mut o.list, Some(&dom));
    let drawn = &o.list.items[before..];
    let border_box = Rect::new(10.0, 10.0, 214.0, 114.0);
    assert!(!drawn.iter().any(|i| i.rgba == CONTENT_TINT), "its content is not covered: {drawn:?}");
    assert!(!drawn.iter().any(|i| i.rgba == SCRIM), "nor the page dimmed");
    assert!(drawn.iter().any(|i| i.rgba == ACCENT && i.rect == border_box), "it is outlined: {drawn:?}");
    assert_eq!(drawn.iter().filter(|i| i.rgba == 0xFFFF_FFFF && i.rect.w == 6.0).count(), 4, "a handle at each corner");
    // Hovered in the tree, its boxes are drawn again.
    o.result(&format!(r#"{{"id":2,"op":"overlay.highlight","node":"{card}"}}"#));
    let before = o.list.items.len();
    o.inspector.draw_overlay(&mut o.opened.view, &mut FakeHost, &mut o.list, Some(&dom));
    assert!(o.list.items[before..].iter().any(|i| i.rgba == CONTENT_TINT));
    // Left, the selection is quiet again.
    o.result(&format!(r#"{{"id":3,"op":"overlay.highlight","node":"{card}","quiet":true}}"#));
    let before = o.list.items.len();
    o.inspector.draw_overlay(&mut o.opened.view, &mut FakeHost, &mut o.list, Some(&dom));
    assert!(!o.list.items[before..].iter().any(|i| i.rgba == CONTENT_TINT));
}

#[test]
fn a_pick_sends_a_ripple_out_from_the_selection() {
    use std::time::{Duration, Instant};
    let mut o = open("ripple");
    o.inspector.motion = true;
    o.result(r#"{"id":1,"op":"overlay.pick","on":true}"#);
    assert!(o.inspector.pick_pointer(&o.opened.view, 100.0, 50.0, false));
    assert!(o.inspector.glide.pulse.is_none(), "hovering sends none");
    assert!(o.inspector.pick_pointer(&o.opened.view, 100.0, 50.0, true));
    assert!(o.inspector.glide.pulse.is_some() && o.inspector.overlay_moving(), "the press does, and the host draws it");
    // (Drawn now, it is fading in from nothing: the overlay was not drawn while it was hovered.)
    let dom = o.opened.live.as_ref().unwrap().dom().clone();
    o.inspector.draw_overlay(&mut o.opened.view, &mut FakeHost, &mut o.list, Some(&dom));
    // Its first ring has left the border box (10, 10, 214, 114) already, or will within the ripple's time.
    let later = Instant::now() + Duration::from_millis(200);
    let k = o.inspector.glide.pulse(later).unwrap();
    assert!(k > 0.2 && k < 0.5, "{k}");
    let mut l = DrawList::new();
    draw_selection(&mut l, Rect::new(10.0, 10.0, 214.0, 114.0), [0.0; 4], 1.0, 0.0, Some(k));
    assert!(l.items.iter().any(|i| i.kind == ItemKind::Ring && i.rgba >> 8 == ACCENT >> 8 && i.rect.x < 0.0), "a ring well out of the box");
    // Run out, it is gone.
    assert_eq!(o.inspector.glide.pulse(Instant::now() + Duration::from_millis(700)), None);
    // Without motion, no ripple.
    let mut o = open("ripple-still");
    o.result(r#"{"id":1,"op":"overlay.pick","on":true}"#);
    assert!(o.inspector.pick_pointer(&o.opened.view, 100.0, 50.0, true));
    assert!(o.inspector.glide.pulse.is_none() && !o.inspector.overlay_moving());
}

#[test]
fn hatching_stays_in_its_band_and_is_bounded() {
    let mut l = DrawList::new();
    hatch(&mut l, Rect::new(10.0, 20.0, 60.0, 8.0), 0x1122_33FF);
    let n = l.items.len();
    // About one line every HATCH_GAP across the band's diagonal extent.
    let expected = ((60.0f32 + 8.0) * std::f32::consts::FRAC_1_SQRT_2 / HATCH_GAP) as usize;
    assert!(n >= expected && n <= expected + 2, "{n} lines, {expected} expected");
    assert!(l.items.iter().all(|i| i.matrix != 0 && l.clips[i.clip as usize] == Rect::new(10.0, 20.0, 60.0, 8.0)));
    assert!(!l.has_matrix() && l.current_clip().is_none(), "its matrix and clip popped");
    // Nothing for an empty band, at most HATCH_MAX lines for a huge one.
    let mut l = DrawList::new();
    hatch(&mut l, Rect::new(0.0, 0.0, 0.0, 50.0), 0x1122_33FF);
    hatch(&mut l, Rect::new(0.0, 0.0, 50.0, 0.5), 0x1122_33FF);
    assert!(l.items.is_empty());
    hatch(&mut l, Rect::new(0.0, 0.0, 1e6, 1e6), 0x1122_33FF);
    assert_eq!(l.items.len(), HATCH_MAX);
    // A band's four parts cover it exactly, not the inside.
    let (outer, inner) = (Rect::new(0.0, 0.0, 100.0, 50.0), Rect::new(10.0, 5.0, 70.0, 30.0));
    let parts = band_parts(outer, inner);
    let area: f32 = parts.iter().map(|r| r.w * r.h).sum();
    assert_eq!(area, 100.0 * 50.0 - 70.0 * 30.0);
    assert!(parts.iter().all(|r| r.intersect(&inner).is_empty()));
}

#[test]
fn the_tag_points_at_its_box_and_names_its_layout() {
    let bounds = Rect::new(0.0, 0.0, 400.0, 300.0);
    let pill = |l: &DrawList| l.items.iter().find(|i| i.rgba == 0x1418_1FF2 && i.matrix == 0).map(|i| i.rect).unwrap();
    let notch = |l: &DrawList| l.items.iter().find(|i| i.rgba == 0x1418_1FF2 && i.matrix != 0).is_some();
    // Room above: above it, its notch pointing down at it.
    let mut l = DrawList::new();
    let r = Rect::new(40.0, 100.0, 120.0, 40.0);
    draw_tag(&mut FakeHost, &mut l, bounds, r, "div.row", "120 × 40", Some("flex"), 1.0);
    let p = pill(&l);
    assert!(p.bottom() < r.y && p.x == r.x, "{p:?}");
    assert!(notch(&l));
    assert!(l.items.iter().any(|i| i.rgba == 0xA855_F733), "a flex chip");
    // None above: under it.
    let mut l = DrawList::new();
    let r = Rect::new(380.0, 10.0, 20.0, 20.0);
    draw_tag(&mut FakeHost, &mut l, bounds, r, "span", "20 × 20", None, 1.0);
    let p = pill(&l);
    assert!(p.y > r.bottom() && p.right() <= bounds.right() - 4.0 + 0.01, "kept in the view: {p:?}");
    assert!(!l.items.iter().any(|i| i.rgba == 0xA855_F733), "no chip for a box that is not flex or grid");
    // Fading in, it rises towards its box.
    let mut l = DrawList::new();
    let r = Rect::new(40.0, 100.0, 120.0, 40.0);
    draw_tag(&mut FakeHost, &mut l, bounds, r, "div", "1 × 1", None, 0.5);
    let half = l.items.iter().find(|i| i.rgba >> 8 == 0x1418_1F && i.matrix == 0 && i.rect.h == 26.0).map(|i| i.rect).unwrap();
    assert_eq!(half.y, 100.0 - 26.0 - 9.0 - 3.0, "{half:?}");
}

#[test]
fn the_overlay_glides_to_the_next_node_and_fades_in() {
    use std::time::{Duration, Instant};
    assert_eq!(ease_out(0.0), 0.0);
    assert_eq!(ease_out(1.0), 1.0);
    assert_eq!(ease_out(2.0), 1.0);
    assert!(ease_out(0.5) > 0.5, "it starts fast");
    // The glide's curve: faster off the mark still, a little past its end (under 4 %), and back.
    assert_eq!(ease_out_back(0.0), 0.0);
    assert_eq!(ease_out_back(1.0), 1.0);
    assert_eq!(ease_out_back(-1.0), 0.0);
    assert_eq!(ease_out_back(3.0), 1.0);
    assert!(ease_out_back(0.1) > ease_out(0.1));
    let peak = (0..=1000).map(|i| ease_out_back(i as f32 / 1000.0)).fold(0.0f32, f32::max);
    assert!(peak > 1.02 && peak < 1.04, "{peak}");
    let mut last = 0.0;
    for i in 0..=1000 {
        let v = ease_out_back(i as f32 / 1000.0);
        assert!(v >= last || v >= 1.0, "it only turns back past its end");
        last = v;
    }
    let ms = |n: u64| Duration::from_millis(n);
    let (a, b) = (Rect::new(0.0, 0.0, 100.0, 100.0), Rect::new(100.0, 50.0, 200.0, 100.0));
    let t0 = Instant::now();
    let mut g = Glide::default();
    assert_eq!(g.at(a, t0, true), (a, 0.0), "it appears where its node is, and fades in");
    assert_eq!(g.at(a, t0 + ms(400), true), (a, 1.0));
    assert_eq!(g.at(b, t0 + ms(400), true), (a, 1.0), "to the next node, it leaves from where it was");
    assert_eq!(g.fresh(t0 + ms(400)), 1.0, "fresh as it sets off");
    let (half, _) = g.at(b, t0 + ms(465), true);
    let want = glide_rect(a, b, ease_out_back(0.25));
    assert!((half.x - want.x).abs() < 0.5 && (half.w - want.w).abs() < 0.5, "{half:?} {want:?}");
    assert!(half.x > 50.0 && half.x < 100.0);
    assert!(g.fresh(t0 + ms(465)) > 0.0 && g.fresh(t0 + ms(465)) < 1.0);
    assert_eq!(g.fresh(t0 + ms(400 + POP_MS as u64)), 0.0, "settled");
    // Sent elsewhere on its way, it leaves from where it is.
    let c = Rect::new(0.0, 300.0, 10.0, 10.0);
    let (from, _) = g.at(c, t0 + ms(465), true);
    assert!((from.x - half.x).abs() < 0.5 && (from.y - half.y).abs() < 0.5);
    assert_eq!(g.at(c, t0 + ms(1000), true), (c, 1.0));
    // Without motion, at once.
    let mut g = Glide::default();
    assert_eq!(g.at(b, t0, false), (b, 1.0));
    assert_eq!(g.at(a, t0, false), (a, 1.0));
}

#[test]
fn a_label_is_coloured_by_its_parts() {
    let parts = label_parts("div#visitors.value.big");
    let texts: Vec<&str> = parts.iter().map(|(t, _)| t.as_str()).collect();
    assert_eq!(texts, ["div", "#visitors", ".value", ".big"]);
    assert_eq!(parts[0].1, 0xC4A7_FFFF);
    assert_eq!(parts[1].1, 0xFFB8_6BFF);
    assert_eq!(parts[2].1, parts[3].1);
    assert_eq!(label_parts("#text").len(), 1, "a text node's label is one part");
}

#[test]
fn a_path_counts_elements_and_text_so_white_space_cannot_shift_it() {
    // The scripts' DOM keeps white space the parser drops (after a doctype): a path counts only elements, and text that
    // is not white space alone.
    let dom = lilyframe_compiler::html::parse("<!doctype html>\n<html><head></head><body>\n <p>a</p> said <b>x</b></body></html>", false);
    let find = |tag: &str| dom.nodes.iter().position(|e| e.tag == tag).unwrap();
    assert_eq!(path_of(&dom, find("b")), Some(vec![0, 1, 1]));
    assert_eq!(path_of(&dom, find("p")), Some(vec![0, 1, 0]));
    let said = dom.nodes.iter().position(|e| e.is_text() && e.text.as_deref() == Some(" said ")).unwrap();
    assert_eq!(path_of(&dom, said), Some(vec![0, 1, -1]), "the first text of body that is not white space alone");
    let a = dom.nodes.iter().position(|e| e.is_text() && e.text.as_deref() == Some("a")).unwrap();
    assert_eq!(path_of(&dom, a), Some(vec![0, 1, 0, -1]));
}

/// What the inspector is opened on by its program: the first match of a selector, said to its panel as it is greeted, or by an
/// event when it is up already. Nothing for a selector that matches none, nor for a text that is only in the page.
#[test]
fn a_program_opens_it_on_the_first_match_of_a_selector() {
    let mut o = open("select-first");
    let (card, bar) = (o.id("card"), o.id("bar"));
    let selects = |o: &mut Opened, selector: &str, up: bool| {
        let mut t = Target {
            view: &mut o.opened.view,
            scripts: None,
            live: o.opened.live.as_mut(),
            list: Some(&o.list),
            info: HostInfo::default(),
        };
        o.inspector.select_first(&mut t, selector, up)
    };
    let greeted = |o: &mut Opened| o.result(r#"{"id":1,"op":"hello"}"#).get("selected").and_then(Json::str).map(str::to_string);
    for none in ["#zebra", "card", "div[", "", "  "] {
        assert!(!selects(&mut o, none, true), "{none:?}");
    }
    assert_eq!((greeted(&mut o), o.inspector.take_events()), (None, Vec::new()));
    assert!(selects(&mut o, "body div", false));
    assert_eq!((greeted(&mut o), o.inspector.take_events()), (Some(card), Vec::new()), "the first of two");
    assert!(selects(&mut o, "#bar", true));
    let told: Vec<Json> = o.inspector.take_events().iter().map(|e| json::parse(e).unwrap()).collect();
    assert_eq!(told.len(), 1);
    assert_eq!((told[0].get("event").and_then(Json::str), told[0].get("node").and_then(Json::str)), (Some("select"), Some(bar.as_str())));
    assert!(!selects(&mut o, "#zebra", true) && greeted(&mut o) == Some(bar), "what was selected stays");
}

#[test]
fn a_search_takes_a_selector_or_else_finds_the_text() {
    let mut o = open("query");
    let (card, bar) = (o.id("card"), o.id("bar"));
    let nodes = |r: &Json| -> Vec<String> { r.get("nodes").unwrap().array().iter().map(|n| n.get("node").and_then(Json::str).unwrap().to_string()).collect() };
    // A selector: its matches in document order.
    let r = o.result(r#"{"id":1,"op":"node.query","text":"div"}"#);
    assert_eq!((nodes(&r), r.get("how").and_then(Json::str)), (vec![card.clone(), bar.clone()], Some("selector")));
    let r = o.result(r#"{"id":2,"op":"node.query","text":"body > #bar"}"#);
    assert_eq!(nodes(&r), vec![bar.clone()]);
    // No element is a <card>: the text is looked for in tags, attributes and text.
    let r = o.result(r#"{"id":3,"op":"node.query","text":"card"}"#);
    assert_eq!((nodes(&r), r.get("how").and_then(Json::str)), (vec![card.clone()], Some("text")));
    let r = o.result(r#"{"id":4,"op":"node.query","text":"rgb(0, 128"}"#);
    assert_eq!(nodes(&r), vec![bar.clone()]);
    // The labels name what was found; a limit keeps the count whole.
    let r = o.result(r#"{"id":5,"op":"node.query","text":"div","limit":1}"#);
    assert_eq!((nodes(&r).len(), r.get("count").and_then(Json::int)), (1, Some(2)));
    assert_eq!(r.get("nodes").unwrap().array()[0].get("label").and_then(Json::str), Some("div#card.card"));
    // Nothing, and the empty search.
    assert!(nodes(&o.result(r#"{"id":6,"op":"node.query","text":"zebra"}"#)).is_empty());
    assert!(nodes(&o.result(r#"{"id":7,"op":"node.query","text":"  "}"#)).is_empty());
    // The host says it can search.
    let hello = o.result(r#"{"id":8,"op":"hello"}"#);
    assert!(hello.get("features").unwrap().array().iter().any(|f| f.str() == Some("query")));
}

#[test]
fn the_ui_settings_are_kept_by_the_host_and_given_back() {
    let mut o = open("prefs");
    let prefs = |o: &mut Opened| o.result(r#"{"id":1,"op":"hello"}"#).get("prefs").cloned().unwrap();
    assert_eq!(prefs(&mut o), Json::Object(Default::default()), "nothing remembered yet");
    assert_eq!(o.inspector.take_prefs(), None, "nothing to save");
    // Set: the host has something to save, once.
    o.result(r#"{"id":2,"op":"prefs.set","key":"view","value":"console"}"#);
    o.result(r#"{"id":3,"op":"prefs.set","key":"split","value":{"row":0.4}}"#);
    let saved = o.inspector.take_prefs().expect("changed");
    assert_eq!(saved, r#"{"split":{"row":0.4},"view":"console"}"#);
    assert_eq!(o.inspector.take_prefs(), None, "taken");
    // The same value again changes nothing; null forgets.
    o.result(r#"{"id":4,"op":"prefs.set","key":"view","value":"console"}"#);
    assert_eq!(o.inspector.take_prefs(), None);
    o.result(r#"{"id":5,"op":"prefs.set","key":"split","value":null}"#);
    assert_eq!(o.inspector.take_prefs().as_deref(), Some(r#"{"view":"console"}"#));
    // Another inspector, loaded with what was saved, gives it to its UI.
    let mut p = open("prefs");
    p.inspector.load_prefs(r#"{"view":"console","tab":"layout"}"#);
    assert_eq!(prefs(&mut p).get("tab").and_then(Json::str), Some("layout"));
    assert_eq!(p.inspector.take_prefs(), None, "loading is not a change");
    // What is not an object, too big, or a bad name is refused or ignored.
    p.inspector.load_prefs("[1,2]");
    p.inspector.load_prefs("{broken");
    assert_eq!(prefs(&mut p).get("view").and_then(Json::str), Some("console"));
    assert!(p.ask(r#"{"id":6,"op":"prefs.set","key":"","value":1}"#).get("error").is_some());
    assert!(p.ask(r#"{"id":7,"op":"prefs.set","key":"two words","value":1}"#).get("error").is_some());
    let big = format!(r#"{{"id":8,"op":"prefs.set","key":"big","value":"{}"}}"#, "x".repeat(20_000));
    assert!(p.ask(&big).get("error").is_some(), "more than the host keeps");
    assert!(prefs(&mut p).get("big").is_none());
    assert!(p.result(r#"{"id":9,"op":"hello"}"#).get("features").unwrap().array().iter().any(|f| f.str() == Some("prefs")));
}

/// The `device` events raised since the last call, as their JSON.
fn device_events(o: &mut Opened) -> Vec<Json> {
    o.inspector.take_events().iter().filter_map(|e| json::parse(e)).filter(|e| e.get("event").and_then(Json::str) == Some("device")).collect()
}

#[test]
fn device_mode_is_asked_turned_and_zoomed_and_the_ui_is_told() {
    let mut o = open("device");
    let features = |o: &mut Opened| o.result(r#"{"id":1,"op":"hello"}"#).get("features").unwrap().array().iter().filter_map(|f| f.str().map(str::to_string)).collect::<Vec<_>>();
    // A host without device mode: no button for it, and asking says why.
    assert!(!features(&mut o).iter().any(|f| f == "device"));
    let refused = o.ask(r#"{"id":2,"op":"device.set","on":true}"#);
    assert_eq!(refused.get("error").and_then(Json::str), Some("this host has no device mode"));
    o.inspector.offers_device = true;
    assert!(features(&mut o).iter().any(|f| f == "device"));
    // What it starts with: a phone, upright, fitted, off; the devices offered.
    let got = o.result(r#"{"id":3,"op":"device.get"}"#);
    assert_eq!(got.get("on").and_then(Json::boolean), Some(false));
    assert_eq!(got.get("device").and_then(Json::str), Some("iPhone 14 Pro"));
    assert_eq!((got.get("width").and_then(Json::num), got.get("height").and_then(Json::num)), (Some(393.0), Some(852.0)));
    assert_eq!(got.get("zoom").and_then(Json::str), Some("fit"));
    let presets = got.get("presets").unwrap().array().to_vec();
    assert_eq!(presets.len(), device::PRESETS.len());
    assert!(presets.iter().all(|p| p.get("name").is_some() && p.get("width").is_some() && p.get("kind").is_some()));
    // On: the UI is told, and it is remembered.
    let on = o.result(r#"{"id":4,"op":"device.set","on":true}"#);
    assert_eq!(on.get("on").and_then(Json::boolean), Some(true));
    let told = device_events(&mut o);
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].get("on").and_then(Json::boolean), Some(true));
    assert!(o.inspector.take_prefs().expect("remembered").contains(r#""device":{"#));
    // A tablet, then turned: still that tablet, on its side.
    let tablet = o.result(r#"{"id":5,"op":"device.set","device":"ipad mini"}"#);
    assert_eq!((tablet.get("device").and_then(Json::str), tablet.get("kind").and_then(Json::str)), (Some("iPad Mini"), Some("tablet")));
    let turned = o.result(r#"{"id":6,"op":"device.set","rotate":true}"#);
    assert_eq!((turned.get("width").and_then(Json::num), turned.get("height").and_then(Json::num)), (Some(1024.0), Some(768.0)));
    assert_eq!(turned.get("landscape").and_then(Json::boolean), Some(true));
    assert_eq!(turned.get("device").and_then(Json::str), Some("iPad Mini"));
    // A size of its own: Responsive. Within 50 and 4096.
    let sized = o.result(r#"{"id":7,"op":"device.set","width":500}"#);
    assert_eq!(sized.get("device").and_then(Json::str), Some("Responsive"));
    assert_eq!((sized.get("width").and_then(Json::num), sized.get("height").and_then(Json::num)), (Some(500.0), Some(768.0)));
    assert_eq!(sized.get("landscape").and_then(Json::boolean), Some(false));
    let small = o.result(r#"{"id":8,"op":"device.set","width":10,"height":99999}"#);
    assert_eq!((small.get("width").and_then(Json::num), small.get("height").and_then(Json::num)), (Some(50.0), Some(4096.0)));
    // Zoomed, kept within 25 % and 200 %, fitted again.
    assert_eq!(o.result(r#"{"id":9,"op":"device.set","zoom":0.5}"#).get("zoom").and_then(Json::num), Some(0.5));
    assert_eq!(o.result(r#"{"id":10,"op":"device.set","zoom":9}"#).get("zoom").and_then(Json::num), Some(2.0));
    assert_eq!(o.result(r#"{"id":11,"op":"device.set","zoom":"fit"}"#).get("zoom").and_then(Json::str), Some("fit"));
    device_events(&mut o);
    // What is wrong changes nothing and says what was wrong.
    let before = o.inspector.device.clone();
    for bad in [
        r#"{"id":12,"op":"device.set","device":"Nokia 3310"}"#,
        r#"{"id":13,"op":"device.set","width":"wide"}"#,
        r#"{"id":14,"op":"device.set","zoom":-1}"#,
        r#"{"id":15,"op":"device.set","on":"yes","width":300}"#,
    ] {
        assert!(o.ask(bad).get("error").is_some(), "{bad} refused");
    }
    assert_eq!(o.inspector.device, before);
    assert!(device_events(&mut o).is_empty(), "nothing told");
    // The same again tells nothing.
    o.result(r#"{"id":16,"op":"device.set","on":true,"zoom":"fit"}"#);
    assert!(device_events(&mut o).is_empty());
    // The bar's menu: the room under it while it is open; off closes it.
    o.result(r#"{"id":17,"op":"device.set","menu":true}"#);
    assert!(o.inspector.device_menu);
    o.result(r#"{"id":18,"op":"device.set","on":false}"#);
    assert!(!o.inspector.device_menu, "closed with device mode");
    assert_eq!(device_events(&mut o).len(), 1, "off told");
    // The scale the host drew it at is told once, when it changes.
    o.inspector.device_shown(0.79);
    let shown = device_events(&mut o);
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].get("scale").and_then(Json::num), Some(0.79));
    o.inspector.device_shown(0.79);
    assert!(device_events(&mut o).is_empty());
    // The host's own changes (a handle dragged) are kept within the sizes too.
    o.inspector.change_device(|d| (d.width, d.height) = (12.4, 640.6));
    assert_eq!((o.inspector.device.width, o.inspector.device.height), (50.0, 641.0));
    assert_eq!(device_events(&mut o).len(), 1);
}

#[test]
fn device_mode_is_remembered_as_it_was_left() {
    let mut o = open("device-prefs");
    o.inspector.offers_device = true;
    o.result(r#"{"id":1,"op":"device.set","on":true,"device":"iPad Air","rotate":true,"zoom":0.75}"#);
    let saved = o.inspector.take_prefs().expect("remembered");
    let mut p = open("device-prefs");
    p.inspector.load_prefs(&saved);
    p.inspector.device_from_prefs();
    let d = &p.inspector.device;
    assert!(d.on);
    assert_eq!((d.name(), d.width, d.height, d.landscape, d.zoom), ("iPad Air", 1180.0, 820.0, true, Some(0.75)));
    // Responsive, at its size.
    o.result(r#"{"id":2,"op":"device.set","width":640,"height":480,"zoom":"fit"}"#);
    let saved = o.inspector.take_prefs().expect("remembered");
    let mut q = open("device-prefs");
    q.inspector.load_prefs(&saved);
    q.inspector.device_from_prefs();
    let d = &q.inspector.device;
    assert_eq!((d.name(), d.width, d.height, d.landscape, d.zoom), ("Responsive", 640.0, 480.0, false, None));
    // Nothing remembered, or nonsense: as it starts.
    let mut r = open("device-prefs");
    r.inspector.load_prefs(r#"{"device":{"device":"Nokia 3310","on":true}}"#);
    r.inspector.device_from_prefs();
    assert_eq!(r.inspector.device, device::Device::default());
}

#[test]
fn a_device_fits_the_room_never_above_its_size_unless_zoomed() {
    let mut d = device::Device::default();
    assert_eq!(d.scale_for((1000.0, 2000.0)), 1.0, "room to spare: its own size");
    let fit = d.scale_for((800.0, 426.0));
    assert!((fit - 0.5).abs() < 1e-6, "the height decides: {fit}");
    d.zoom = Some(1.5);
    assert_eq!(d.scale_for((100.0, 100.0)), 1.5, "the zoom asked, room or not");
    d.zoom = None;
    assert_eq!(d.scale_for((0.0, 0.0)), 1.0, "no room yet: as it is");
}
