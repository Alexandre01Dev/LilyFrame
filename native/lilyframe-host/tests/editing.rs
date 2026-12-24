//! The editing of a page's text as the host lays it out (editing.rs): where a caret is at a place of the DOM, the place
//! nearest a point or on the line above or below, a range's boxes, the caret drawn, the selection of a script and the
//! user's told to it. A world here asks what the bridge asks (0897-editing.js) and gives the records it would.

use std::cell::RefCell;
use std::rc::Rc;

use lilyframe_host::draw::{DrawList, ItemKind, Rect};
use lilyframe_host::json::{self, Json};
use lilyframe_host::session::{Input, script_input};
use lilyframe_host::{Pointer, PointerKind};
use lilyframe_host::scripts::{JsWorld, Scripts, host_op};
use lilyframe_host::selection::SelectionStyle;
use lilyframe_host::view::{View, ViewOptions};

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;

#[derive(Default)]
struct Page {
    records: Vec<String>,
    /// What the next event's handler asks the host, and its answers.
    asks: Vec<(String, String)>,
    answers: Vec<Option<String>>,
    told: Vec<String>,
    answer: String,
}

struct World(Rc<RefCell<Page>>);

impl JsWorld for World {
    fn call(&mut self, name: &str, arg: &str) -> Result<String, String> {
        Ok(match name {
            "__lily_next" | "__lily_pump" => "0".into(),
            "__lily_mutations" => {
                let queued: Vec<String> = self.0.borrow_mut().records.drain(..).collect();
                format!("[{}]", queued.join(","))
            }
            "__lily_event" => {
                let asks = std::mem::take(&mut self.0.borrow_mut().asks);
                for (op, arg) in asks {
                    let answer = host_op(&op, &arg);
                    self.0.borrow_mut().answers.push(answer);
                }
                self.0.borrow().answer.clone()
            }
            "__lily_selection" => {
                self.0.borrow_mut().told.push(arg.into());
                String::new()
            }
            _ => String::new(),
        })
    }
    fn run_jobs(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn load_bytecode(&mut self, _: &[u8]) -> bool {
        false
    }
}

struct Open {
    page: Rc<RefCell<Page>>,
    world: World,
    scripts: Scripts,
    view: View,
    dir: std::path::PathBuf,
    document: Json,
}

impl Drop for Open {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Open {
    fn new(name: &str, body: &str) -> Open {
        let dir = std::env::temp_dir().join(format!("lilyframe-host-editing-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let html = format!("<!doctype html><html><head><style>body {{ margin: 10px; font: 16px/20px sans-serif }} p, pre {{ margin: 0; font: inherit }}</style></head><body>{body}<script>1</script></body></html>");
        std::fs::write(dir.join("index.html"), html).unwrap();
        let options = ViewOptions { caret_blink: std::time::Duration::ZERO, ..ViewOptions::default() };
        let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, Some(options)).unwrap();
        let dom = opened.dom.take().unwrap();
        let page = Rc::new(RefCell::new(Page::default()));
        let mut world = World(page.clone());
        let scripts = Scripts::start_with(&mut world, &mut opened.view, &dom, &[], (400.0, 300.0), opened.live.take());
        let mut it = Open { page, world, scripts, view: opened.view, dir, document: json::parse(&dom.document).unwrap() };
        it.draw();
        it
    }

    fn draw(&mut self) -> DrawList {
        self.scripts.frame(&mut self.world, &mut self.view);
        let mut list = DrawList::new();
        self.view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
        list
    }

    /// The bridge's id of the element with an `id`, or of the text that has `text`.
    fn id(&self, what: &str) -> i32 {
        fn walk(n: &Json, what: &str) -> Option<i64> {
            let own = n.get("a").and_then(|a| a.get("id")).and_then(Json::str) == Some(what) || n.get("x").and_then(Json::str) == Some(what);
            if own {
                return n.get("i")?.int();
            }
            n.get("c").map(Json::array).unwrap_or(&[]).iter().find_map(|c| walk(c, what))
        }
        walk(&self.document, what).unwrap_or_else(|| panic!("{what:?} is not in the page: {:?}", self.document)) as i32
    }

    fn ask(&mut self, op: &str, arg: String) -> Option<String> {
        self.page.borrow_mut().asks.push((op.into(), arg));
        self.scripts.key(&mut self.world, &mut self.view, "keydown", "F13", 0);
        self.page.borrow_mut().answers.pop().unwrap()
    }

    /// Where the caret is at a text's offset: x, top, height.
    fn caret(&mut self, text: &str, offset: usize) -> [f64; 3] {
        let id = self.id(text);
        self.rect(&format!("[\"t\",{id},{offset},false]"))
    }
    fn rect(&mut self, place: &str) -> [f64; 3] {
        let answer = self.ask("edit.rect", place.into()).unwrap_or_else(|| panic!("no caret at {place}"));
        let v: Vec<f64> = json::parse(&answer).unwrap().array().iter().filter_map(Json::num).collect();
        [v[0], v[1], v[2]]
    }

    fn at(&mut self, x: f64, y: f64, step: i32, host: &str) -> String {
        let host = if host.is_empty() { 0 } else { self.id(host) };
        self.ask("edit.at", format!("[{x},{y},{step},{host}]")).unwrap_or_default()
    }

    fn record(&mut self, record: String) {
        self.page.borrow_mut().records.push(record);
        self.scripts.key(&mut self.world, &mut self.view, "keydown", "F13", 0);
    }
}

const LINES: &str = "<div id=e contenteditable style='width:120px'><p>one two three four five six</p><p id=b><br></p><p><span>\u{FEFF}<br></span></p>\
    <p style='white-space:pre-wrap'>x\n\ny</p><p>a  b <b>bold</b>  c</p><p id=none></p></div>";

/// The x of a caret is after the letters before it: only its order and its line are asserted, not a font's widths.
#[test]
fn a_caret_is_at_its_text_wherever_the_line_has_any() {
    let mut o = Open::new("caret", LINES);
    let wrapped = "one two three four five six";
    let line = |r: [f64; 3]| ((r[1] - 10.0) / 20.0).floor() as i32;
    let [x, top, height] = o.caret(wrapped, 0);
    assert_eq!((x, line([x, top, height])), (10.0, 0));
    assert!(height > 14.0 && height <= 20.0, "{height}");
    let three = o.caret(wrapped, 3);
    assert!(three[0] > x + 20.0 && line(three) == 0, "{three:?}");
    // Where a line was cut: the start of the next, or the end of the one before when told so.
    assert_eq!((o.caret(wrapped, 14)[0], line(o.caret(wrapped, 14))), (10.0, 1));
    // An empty line held by a `<br>`, one with a character of no width, an empty one of a preformatted text.
    let (br, zero) = (o.id("b"), "\u{FEFF}");
    let inside = o.rect(&format!("[\"e\",{br},0,false]"));
    assert_eq!((inside[0], line(inside), inside[2]), (10.0, 2, height));
    assert_eq!(inside[1] - 50.0, top - 10.0, "at its line's middle, as a text's");
    for at in 0..2 {
        let r = o.caret(zero, at);
        assert_eq!((r[0], line(r)), (10.0, 3), "{at}");
    }
    let pre = "x\n\ny";
    assert_eq!((0..=4).map(|i| line(o.caret(pre, i))).collect::<Vec<_>>(), [4, 4, 5, 6, 6]);
    assert_eq!([o.caret(pre, 2)[0], o.caret(pre, 3)[0]], [10.0; 2]);
    // White space shown as one space, or not at all; the next text starts where the one before ended.
    let spaced = "a  b ";
    assert_eq!(o.caret(spaced, 2), o.caret(spaced, 3), "the second space shows nothing");
    assert!(o.caret(spaced, 1)[0] < o.caret(spaced, 2)[0]);
    assert_eq!(o.caret(spaced, 5), o.caret("bold", 0));
    assert_eq!(o.caret("bold", 4), o.caret("  c", 0));
    // What is odd is no caret, or the nearest: a text's end, a node that is not there.
    assert_eq!(o.caret(wrapped, 9999), o.caret(wrapped, 27));
    for odd in ["[\"t\",99999,0,false]", "[\"e\",-5,0,false]", "[\"z\",1,0]", "[]", "nonsense", "[\"t\",1e300,1e300,true]", "[\"b\",0,0]"] {
        let _ = o.ask("edit.rect", odd.into());
        let _ = o.ask("edit.at", odd.into());
        let _ = o.ask("edit.rects", odd.into());
    }
}

#[test]
fn a_point_is_at_the_nearest_place_and_a_line_above_or_below() {
    let mut o = Open::new("point", LINES);
    let (wrapped, b) = (o.id("one two three four five six"), o.id("b"));
    let text = |id: i32, at: usize| format!("[\"t\",{id},{at},false]");
    assert_eq!(o.at(11.0, 20.0, 0, "e"), text(wrapped, 0));
    assert_eq!(o.at(-50.0, -50.0, 0, "e"), text(wrapped, 0), "above and left of it all");
    // Each letter's own place, from the caret's.
    for i in [1usize, 5, 9, 13] {
        let [x, top, h] = o.caret("one two three four five six", i);
        assert_eq!(o.at(x + 0.5, top + h / 2.0, 0, "e"), text(wrapped, i), "{i}");
    }
    // Past a cut line's end: before the space it was cut at.
    assert_eq!(o.at(390.0, 20.0, 0, "e"), text(wrapped, 13));
    let [x, top, _] = o.caret("one two three four five six", 9);
    // Down: the same way across on the line below, then the empty one, then up again.
    let below = o.at(x, top + 18.0, 1, "e");
    assert!(below.starts_with(&format!("[\"t\",{wrapped},")) && below != text(wrapped, 9), "{below}");
    let second = o.caret("one two three four five six", 20);
    let empty = o.at(second[0], second[1] + 18.0, 1, "e");
    let br = json::parse(&empty).unwrap().array()[1].int().unwrap() as i32;
    assert!(empty.starts_with("[\"b\",") && br > b, "before its `<br>`: {empty}");
    let r = o.rect(&format!("[\"b\",{br},0,false]"));
    assert_eq!((r[0], (r[1] / 20.0) as i32), (10.0, 2));
    assert!(o.at(200.0, r[1], -1, "e").starts_with(&format!("[\"t\",{wrapped},27")));
    assert_eq!(o.at(10.0, top, -1, "e"), "", "no line above the first");
    // The boxes of a range over the cut: one on each line.
    let boxes = o.ask("edit.rects", format!("[{wrapped},4,18]")).unwrap();
    let boxes = json::parse(&boxes).unwrap();
    let boxes: Vec<Vec<f64>> = boxes.array().iter().map(|b| b.array().iter().filter_map(Json::num).collect()).collect();
    assert_eq!(boxes.len(), 2, "{boxes:?}");
    assert!(boxes[0][0] > 10.0 && boxes[1][0] == 10.0 && boxes[1][1] == boxes[0][1] + 20.0, "{boxes:?}");
    // One place's: a caret's, of no width.
    let caret = o.ask("edit.rects", format!("[{wrapped},4,4]")).unwrap();
    assert!(caret.contains(",0,"), "{caret}");
}

/// The caret drawn: the one thin upright rectangle of a colour the page has nowhere else.
fn drawn(list: &DrawList, rgba: u32) -> Vec<(f32, f32, f32, f32)> {
    list.items.iter().filter(|i| i.kind == ItemKind::Rect && i.rgba == rgba).map(|i| (i.rect.x, i.rect.y, i.rect.w, i.rect.h)).collect()
}

#[test]
fn the_caret_of_the_host_with_the_focus_is_drawn_in_its_colour() {
    let mut o = Open::new("drawn", "<div id=e contenteditable style='caret-color:#ff0000;width:200px'><p>abcd</p><p id=b><br></p></div><div id=p contenteditable style='color:#00aa00'>plain</div>");
    const RED: u32 = 0xFF0000FF;
    assert_eq!(drawn(&o.draw(), RED), []);
    let (e, text, b) = (o.id("e"), o.id("abcd"), o.id("b"));
    let [x, top, height] = o.caret("abcd", 2);
    o.record(format!("{{\"o\":\"dsel\",\"a\":[\"t\",{text},2],\"f\":[\"t\",{text},2],\"e\":{e},\"u\":false}}"));
    assert_eq!(drawn(&o.draw(), RED), [((x as f32).floor(), top as f32, 1.0, height as f32)]);
    // In the empty line; not when there is a selection, nor out of a host with the focus.
    o.record(format!("{{\"o\":\"dsel\",\"a\":[\"e\",{b},0],\"f\":[\"e\",{b},0],\"e\":{e}}}"));
    assert_eq!(drawn(&o.draw(), RED), [(10.0, top as f32 + 20.0, 1.0, height as f32)]);
    o.record(format!("{{\"o\":\"dsel\",\"a\":[\"t\",{text},1],\"f\":[\"t\",{text},3],\"e\":{e}}}"));
    let selected = o.draw();
    assert_eq!(drawn(&selected, RED), []);
    assert_eq!(o.view.selected_text(), "bc", "a script's selection is the page's");
    o.record(format!("{{\"o\":\"dsel\",\"a\":[\"t\",{text},1],\"f\":[\"t\",{text},1],\"e\":null}}"));
    assert_eq!(drawn(&o.draw(), RED), []);
    // No `caret-color`: the text's.
    let (p, plain) = (o.id("p"), o.id("plain"));
    o.record(format!("{{\"o\":\"dsel\",\"a\":[\"t\",{plain},0],\"f\":[\"t\",{plain},0],\"e\":{p}}}"));
    assert_eq!(drawn(&o.draw(), 0x00AA00FF).len(), 1);
    o.record("{\"o\":\"dsel\"}".into());
    assert_eq!(drawn(&o.draw(), 0x00AA00FF), []);
    // Nodes that are not there: no caret, and nothing breaks.
    o.record("{\"o\":\"dsel\",\"a\":[\"t\",9999,1],\"f\":[\"b\",-1,4],\"e\":12345}".into());
    o.draw();
}

/// The system's selection is seen through, as Chromium paints it: the same on white, its text kept readable on a dark
/// page. A page's `::selection` is as it wrote it, with no background of the system's when it gives none (Brave's pixels).
#[test]
fn what_is_selected_is_seen_through_its_colour() {
    let mut o = Open::new(
        "seen",
        "<style>body { background: #111; color: #eee } #r::selection { background: #ff0000 } #b::selection { background: #3366ff } #t::selection { background: rgba(255,0,0,.3) } #n::selection { background: transparent } #c::selection { color: #00ff00 }</style><p>none</p><p id=r>opaque</p><p id=b>bluish</p><p id=t>through</p><p id=n>nothing</p><p id=c>colour</p>",
    );
    let system = SelectionStyle::platform().background;
    for (text, rgba, painted) in [("none", system, 1), ("opaque", 0xFF0000FF, 1), ("bluish", 0x3366FFFF, 1), ("through", 0xFF00004D, 1), ("nothing", system, 0), ("colour", system, 0)] {
        let id = o.id(text);
        o.record(format!("{{\"o\":\"dsel\",\"a\":[\"t\",{id},0],\"f\":[\"t\",{id},4],\"e\":null}}"));
        assert_eq!(drawn(&o.draw(), rgba).len(), painted, "{text}");
    }
    if cfg!(target_os = "macos") {
        assert_eq!(system, 0x80BCFE99);
    }
}

#[test]
fn the_caret_follows_a_text_that_changes_under_it() {
    let mut o = Open::new("changes", "<div id=e contenteditable style='caret-color:#ff0000'>ab</div>");
    let (e, text) = (o.id("e"), o.id("ab"));
    let at = |n: usize| format!("{{\"o\":\"dsel\",\"a\":[\"t\",{text},{n}],\"f\":[\"t\",{text},{n}],\"e\":{e},\"u\":false}}");
    o.record(at(2));
    let before = drawn(&o.draw(), 0xFF0000FF);
    // A letter typed: the text's record, then the caret's.
    o.page.borrow_mut().records.push(format!("{{\"o\":\"data\",\"i\":{text},\"x\":\"abW\"}}"));
    o.record(at(3));
    let after = drawn(&o.draw(), 0xFF0000FF);
    assert!(after.len() == 1 && after[0].0 > before[0].0 + 5.0, "{before:?} {after:?}");
}

/// The line an empty editing host has (`::empty-line`) is where its caret stands, and no text of the page.
#[test]
fn the_caret_of_an_empty_host_is_in_its_line() {
    let mut o = Open::new("empty", "<div id=e contenteditable style='caret-color:#ff0000'></div><p>after</p>");
    let e = o.id("e");
    let [x, top, height] = o.rect(&format!("[\"e\",{e},0,false]"));
    let [after_x, after_top, after_height] = o.caret("after", 0);
    assert_eq!((x, top + 20.0, height), (after_x, after_top, after_height));
    o.record(format!("{{\"o\":\"dsel\",\"a\":[\"e\",{e},0],\"f\":[\"e\",{e},0],\"e\":{e}}}"));
    assert_eq!(drawn(&o.draw(), 0xFF0000FF), [(10.0, top as f32, 1.0, height as f32)]);
    // Nothing of that line's is a place in a text.
    assert!(!o.at(12.0, 20.0, 0, "e").contains("\"t\""));
}

#[test]
fn a_caret_scrolled_out_of_its_box_is_cut() {
    let mut o = Open::new("scrolled", "<div style='height:40px;overflow:auto'><div id=e contenteditable style='caret-color:#ff0000'><p>a</p><p>b</p><p>c</p><p>last</p></div></div>");
    let (e, text) = (o.id("e"), o.id("last"));
    o.record(format!("{{\"o\":\"dsel\",\"a\":[\"t\",{text},0],\"f\":[\"t\",{text},0],\"e\":{e}}}"));
    let list = o.draw();
    let caret = list.items.iter().find(|i| i.rgba == 0xFF0000FF);
    // (Not in the list at all, or under a clip it is out of.)
    assert!(caret.is_none_or(|c| c.clip >= 0 && list.clips[c.clip as usize].bottom() <= c.rect.y), "{caret:?}");
}

/// The character of a text control nearest a point, for the page's own press in it: by its rank, on the line the point is
/// on, the text scrolled as it is; its text is never given.
#[test]
fn a_point_is_at_a_character_of_a_field() {
    let mut o = Open::new(
        "field",
        "<style>input, textarea { display: block; width: 100px; height: 20px; margin: 0; padding: 0; border: 0; font: inherit } textarea { height: 60px }</style>\
         <input id=i value='abcdef'><textarea id=t>one two three four</textarea><input id=p type=password value='secret'>\
         <input id=h placeholder=hint><input id=l value='abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyz'>\
         <textarea id=b>ab&#10;cd</textarea><p id=none>text</p>",
    );
    let at = |o: &mut Open, id: &str, x: f64, y: f64| {
        let id = o.id(id);
        o.ask("edit.field", format!("[{x},{y},{id}]"))
    };
    let rank = |v: Option<String>| v.unwrap().parse::<usize>().unwrap();
    let mut before = 0;
    for x in 0..12 {
        let now = rank(at(&mut o, "i", 10.0 + 10.0 * x as f64, 15.0));
        assert!(now >= before && now <= 6, "{now} after {before} at {x}");
        before = now;
    }
    assert_eq!(before, 6, "past its end");
    // (Above its text is its start and below it its end on macOS; elsewhere, its nearest line.)
    let mac = cfg!(target_os = "macos");
    assert_eq!(rank(at(&mut o, "i", -50.0, 500.0)), if mac { 6 } else { 0 }, "below it");
    assert_eq!(rank(at(&mut o, "i", 500.0, 0.0)), if mac { 0 } else { 6 }, "above it");
    let (first, second) = (rank(at(&mut o, "t", 10.0, 35.0)), rank(at(&mut o, "t", 10.0, 55.0)));
    assert!(first == 0 && second > 4 && second <= 14, "the second line starts at {second}");
    assert_eq!(rank(at(&mut o, "p", 500.0, 98.0)), 6, "bullets are counted, the text is not told");
    assert_eq!(rank(at(&mut o, "h", 500.0, 118.0)), 0, "a placeholder is no text");
    assert!(rank(at(&mut o, "l", 60.0, 138.0)) < 20);
    assert_eq!(rank(at(&mut o, "b", 500.0, 158.0)), 2, "past the end of a line is before its break");
    assert_eq!(rank(at(&mut o, "b", 10.0, 178.0)), 3);
    assert_eq!(rank(at(&mut o, "b", 10.0, 200.0)), if mac { 5 } else { 3 }, "below its last line");
    assert_eq!(at(&mut o, "none", 10.0, 10.0), None);
    for odd in ["", "[]", "[1]", "[1,2]", "[1,2,99999999999]", "[1,2,-4]", "[1e39,-1e39,3]", "{}", "[\"a\",1,2]"] {
        let _ = o.ask("edit.field", odd.into());
    }
}

/// What a script selects is in the DOM's units: past an emoji the field's caret was one character too far for each.
#[test]
fn a_fields_selection_is_counted_in_the_doms_units() {
    let mut o = Open::new("units", "<input id=i value='a\u{1F600}b\u{1F600}c'>");
    let id = o.id("i");
    let n = *o.view.fields.keys().next().expect("a field");
    for (start, end, ranks) in [(0, 0, (0, 0)), (1, 3, (1, 2)), (4, 4, (3, 3)), (6, 7, (4, 5)), (7, 1, (5, 1)), (2, 99, (1, 5))] {
        o.record(format!("{{\"o\":\"sel\",\"i\":{id},\"s\":{start},\"e\":{end}}}"));
        let f = &o.view.fields[&n];
        assert_eq!((f.anchor, f.caret), ranks, "{start},{end}");
    }
}

/// A press in a text control the scripts placed the caret in is theirs: the view's own went nowhere the page knew of.
#[test]
fn a_press_the_scripts_placed_in_a_field_is_not_the_views() {
    let mut o = Open::new("pressed", "<input id=i value='abcdef' style='display:block;width:200px;margin:0;padding:0;border:0;font:inherit'>");
    let id = o.id("i");
    let n = *o.view.fields.keys().next().expect("a field");
    o.record(format!("{{\"o\":\"sel\",\"i\":{id},\"s\":2,\"e\":2}}"));
    for (answer, caret) in [("editing", 2), ("", 6)] {
        o.page.borrow_mut().answer = answer.into();
        for kind in [PointerKind::Down, PointerKind::Up] {
            script_input(&mut o.world, &mut o.scripts, &mut o.view, Input::Button(kind, (150.0, 15.0), 0, 0));
            o.view.pointer(&mut FakeHost, Pointer { kind, x: 150.0, y: 15.0, button: 0, notches: 0.0, shift: false });
        }
        assert_eq!(o.view.fields[&n].caret, caret, "answered {answer:?}");
    }
}

#[test]
fn what_the_user_selects_is_told_to_the_scripts() {
    let mut o = Open::new("user", "<p id=t>some words here</p><div id=e contenteditable>edited</div>");
    let text = o.id("some words here");
    let [x, top, _] = o.caret("some words here", 5);
    let [x2, ..] = o.caret("some words here", 10);
    let y = top as f32 + 5.0;
    // (As froglight gives a window's pointer: the scripts first, then the view.)
    let press = |o: &mut Open, kind: PointerKind, x: f32, y: f32| {
        let input = if kind == PointerKind::Move { Input::Move((x, y), 0) } else { Input::Button(kind, (x, y), 0, 0) };
        script_input(&mut o.world, &mut o.scripts, &mut o.view, input);
        o.view.pointer(&mut FakeHost, Pointer { kind, x, y, button: 0, notches: 0.0, shift: false });
    };
    press(&mut o, PointerKind::Down, x as f32 + 0.5, y);
    press(&mut o, PointerKind::Move, x2 as f32 + 0.5, y);
    press(&mut o, PointerKind::Up, x2 as f32 + 0.5, y);
    o.draw();
    assert_eq!(o.view.selected_text(), "words");
    assert_eq!(o.page.borrow().told.last().unwrap(), &format!("[[\"t\",{text},5,false],[\"t\",{text},10,false]]"));
    // Told once, and what a script then selects is not told back.
    let told = o.page.borrow().told.len();
    o.draw();
    o.record(format!("{{\"o\":\"dsel\",\"a\":[\"t\",{text},4],\"f\":[\"t\",{text},0],\"e\":null}}"));
    o.draw();
    assert_eq!(o.view.selected_text(), "some");
    assert_eq!(o.page.borrow().told.len(), told);
    // A press the page's editing took: the view selects nothing with it.
    let [x, top, _] = o.caret("edited", 1);
    o.page.borrow_mut().answer = "editing".into();
    press(&mut o, PointerKind::Down, x as f32 + 0.5, top as f32 + 5.0);
    press(&mut o, PointerKind::Move, x as f32 + 30.0, top as f32 + 5.0);
    o.draw();
    assert_eq!(o.view.selected_text(), "some", "as the scripts left it");
}
