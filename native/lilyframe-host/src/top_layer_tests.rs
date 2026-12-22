//! Modal dialogs and popovers over the page (`LiveSite`'s "modal", "popoverOpen" and "topLayer" records, the compiler's
//! `Tree::placed`): painted and found by the pointer above everything, out of what holds them, the last opened last.

use crate::draw::{DrawList, Rect};
use crate::record::Record;
use crate::test_host::FakeHost;
use crate::view::{View, ViewOptions};

struct Shown {
    opened: crate::Opened,
    list: DrawList,
}

/// A 400 by 300 window. In #hold (100 by 50 at 20, 20; turned into a containing block by its transform, clipping, a
/// stacking context of its own): the dialogs d and e, the popover p and the panel s; #cover, over all of the page, after it.
const PAGE: &str = "<!doctype html><style>body{margin:0} p:hover{color:red} \
    #hold{position:absolute;left:20px;top:20px;width:100px;height:50px;transform:translate(10px,0);overflow:hidden;z-index:1;opacity:.99;background:#010101} \
    #cover{position:fixed;inset:0;z-index:2147483647;background:#020202} \
    dialog{padding:0;border:0;width:200px;height:100px;background:#030303} dialog::backdrop{background:#040404} \
    #e{width:60px;height:40px;background:#050505} #e::backdrop{background:transparent} \
    #p{padding:0;border:0;margin:0;left:300px;top:200px;width:50px;height:30px;background:#060606} \
    #s{position:absolute;left:5px;top:5px;width:30px;height:20px;background:#070707} #k{position:absolute;left:200px;top:250px;width:50px;height:20px} #cover[hidden]{display:none} #s:focus-visible{background:#080808}</style>\
    <body><div id=hold><dialog id=d></dialog><dialog id=e></dialog><div id=p popover></div><div id=s tabindex=0></div></div><a id=k href=#x></a><div id=cover></div></body>";

impl Shown {
    fn new(tag: &str) -> Shown {
        let dir = std::env::temp_dir().join(format!("lf-top-layer-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), PAGE).unwrap();
        let opened = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        let mut shown = Shown { opened, list: DrawList::new() };
        shown.frame();
        shown
    }

    fn frame(&mut self) {
        self.list = DrawList::new();
        self.opened.view.frame(&mut FakeHost, &mut self.list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
    }

    /// The records of a script's change, each (element, property or attribute, on), brought into the page shown.
    fn change(&mut self, records: &[(&str, &str, bool)]) {
        let live = self.opened.live.as_mut().unwrap();
        for &(name, what, on) in records {
            let id = live.js_id(live.dom().find_by_id(lilyframe_compiler::html::DOCUMENT, name).unwrap()).unwrap();
            let text = match what {
                "open" | "hidden" => format!(r#"{{"o":"attr","i":{id},"n":"{what}","v":{}}}"#, if on { "\"\"" } else { "null" }),
                _ => format!(r#"{{"o":"prop","i":{id},"n":"{what}","v":{on}}}"#),
            };
            live.apply(&Record::from_json(&crate::json::parse(&text).unwrap()));
        }
        let (touched, changes) = (live.take_touched(), live.take_changes());
        let change = self.opened.view.page.live_mut().unwrap().restructure(live.dom(), &touched, &changes).unwrap();
        self.opened.view.rebase(&change).unwrap();
        self.frame();
    }

    /// A script's change of an element's style attribute.
    fn style(&mut self, name: &str, css: &str) {
        let live = self.opened.live.as_mut().unwrap();
        let id = live.js_id(live.dom().find_by_id(lilyframe_compiler::html::DOCUMENT, name).unwrap()).unwrap();
        live.apply(&Record::from_json(&crate::json::parse(&format!(r#"{{"o":"attr","i":{id},"n":"style","v":"{css}"}}"#)).unwrap()));
        self.change(&[]);
    }

    /// The colours of the boxes painted (#010101 as 1, …, 8), in order, each once.
    fn painted(&self) -> Vec<u32> {
        let mut out = Vec::new();
        for item in self.list.items.iter() {
            let c = item.rgba >> 8;
            if item.rgba & 0xff != 0 && (1..=8).any(|k| c == k * 0x010101) && !out.contains(&(c & 0xff)) {
                out.push(c & 0xff);
            }
        }
        out
    }

    /// Where the box of a colour is painted, on screen, within its clip.
    fn at(&self, colour: u32) -> [i32; 4] {
        let item = self.list.items.iter().find(|i| i.rgba >> 8 == colour * 0x010101).unwrap();
        let mut r = item.rect;
        if item.clip >= 0 {
            r = r.intersect(&self.list.clips[item.clip as usize]);
        }
        [r.x, r.y, r.w, r.h].map(|v| v.round() as i32)
    }

    fn found(&self, x: f32, y: f32) -> [String; 2] {
        let view: &View = &self.opened.view;
        let name = |n: Option<usize>| n.and_then(|n| view.page.nodes[n].name.as_deref()).unwrap_or_default().to_string();
        [name(view.node_at(x, y)), name(view.deepest_at(x, y))]
    }
}

#[track_caller]
fn both(shown: &Shown, x: f32, y: f32, expected: &str) {
    assert_eq!(shown.found(x, y), [expected, expected], "node_at, deepest_at at ({x}, {y})");
}

#[test]
fn a_modal_dialog_is_over_the_page_with_its_backdrop_out_of_what_holds_it() {
    let mut shown = Shown::new("modal");
    assert_eq!(shown.painted(), [1, 7, 2]);
    both(&shown, 200.0, 150.0, "cover");
    shown.change(&[("d", "open", true), ("d", "modal", true)]);
    // The backdrop as large as the window, the dialog in its middle, neither moved nor clipped by #hold.
    assert_eq!(shown.painted(), [1, 7, 2, 4, 3]);
    assert_eq!((shown.at(4), shown.at(3)), ([0, 0, 400, 300], [100, 100, 200, 100]));
    both(&shown, 200.0, 150.0, "d");
    both(&shown, 10.0, 10.0, "::backdrop");
    // Closed: the page as it was.
    shown.change(&[("d", "open", false), ("d", "modal", false)]);
    assert_eq!(shown.painted(), [1, 7, 2]);
    both(&shown, 200.0, 150.0, "cover");
    // Shown without being modal, it stays where it is in the page.
    shown.change(&[("d", "open", true)]);
    assert!(!shown.painted().contains(&4));
    both(&shown, 200.0, 150.0, "cover");
}

#[test]
fn an_element_in_full_screen_fills_the_window_over_all() {
    let mut shown = Shown::new("full");
    shown.style("s", "width:30px !important;transform:scale(2);margin:9px");
    shown.change(&[("d", "open", true), ("d", "modal", true)]);
    shown.change(&[("s", "fullscreen", true)]);
    // Out of what holds it, over the open dialog, as large as the window whatever its own style.
    assert_eq!(shown.painted().last(), Some(&7));
    assert_eq!(shown.at(7), [0, 0, 400, 300]);
    both(&shown, 390.0, 290.0, "s");
    shown.change(&[("s", "fullscreen", false)]);
    assert_ne!(shown.at(7), [0, 0, 400, 300]);
    both(&shown, 200.0, 150.0, "d");
}

#[test]
fn the_last_opened_is_over_the_others_whatever_their_order_in_the_page() {
    let mut shown = Shown::new("order");
    shown.change(&[("e", "open", true), ("e", "modal", true)]);
    shown.change(&[("d", "open", true), ("d", "modal", true)]);
    assert_eq!(shown.painted(), [1, 7, 2, 5, 4, 3]);
    both(&shown, 200.0, 150.0, "d");
    // Closed and opened again: over the other.
    shown.change(&[("e", "open", false), ("e", "modal", false)]);
    shown.change(&[("e", "open", true), ("e", "modal", true)]);
    assert_eq!(shown.painted(), [1, 7, 2, 4, 3, 5]);
    both(&shown, 200.0, 150.0, "e");
    both(&shown, 120.0, 120.0, "::backdrop");
}

#[test]
fn a_popover_is_over_the_page_and_its_backdrop_leaves_the_pointer_to_what_is_under() {
    let mut shown = Shown::new("popover");
    shown.change(&[("p", "popoverOpen", true)]);
    assert_eq!(shown.painted(), [1, 7, 2, 6]);
    assert_eq!(shown.at(6), [300, 200, 50, 30]);
    both(&shown, 310.0, 210.0, "p");
    both(&shown, 10.0, 10.0, "cover");
    shown.change(&[("p", "popoverOpen", false)]);
    assert_eq!(shown.painted(), [1, 7, 2]);
}

/// What reacts to the pointer (a link's or a control's hover, the cursor) is not found through a backdrop, nor through a
/// fixed box of the page's own.
#[test]
fn nothing_under_a_backdrop_reacts_to_the_pointer() {
    let mut shown = Shown::new("hover");
    let reacts = |shown: &Shown, x: f32, y: f32| shown.opened.view.hit_at(x, y).and_then(|n| shown.opened.view.page.nodes[n].name.clone()).map(|s| s.to_string());
    assert_eq!(reacts(&shown, 210.0, 260.0), None, "the link #k is under #cover");
    for (look, why) in [("visibility:hidden", "nothing is there"), ("pointer-events:none", "the pointer goes through it"), ("display:none", "it has no box")] {
        shown.style("cover", look);
        assert_eq!(reacts(&shown, 210.0, 260.0).as_deref(), Some("k"), "{why}");
    }
    shown.style("cover", "");
    assert_eq!(reacts(&shown, 210.0, 260.0), None);
    shown.change(&[("cover", "hidden", true)]);
    assert_eq!(reacts(&shown, 210.0, 260.0).as_deref(), Some("k"));
    // With no move of the pointer: what it rests on is hovered no more under the backdrop, and again once it is gone.
    let hovered = |shown: &Shown| shown.opened.view.hovered.and_then(|n| shown.opened.view.page.nodes[n].name.clone()).map(|s| s.to_string());
    shown.opened.view.pointer(&mut FakeHost, crate::Pointer { kind: crate::PointerKind::Move, x: 210.0, y: 260.0, button: 0, notches: 0.0, shift: false });
    assert_eq!(hovered(&shown).as_deref(), Some("k"));
    shown.change(&[("d", "open", true), ("d", "modal", true)]);
    assert_eq!(reacts(&shown, 210.0, 260.0), None);
    assert_eq!(hovered(&shown), None);
    shown.change(&[("d", "open", false), ("d", "modal", false)]);
    assert_eq!(hovered(&shown).as_deref(), Some("k"));
}

/// What a script focuses (a dialog that opens or closes) shows it, `:focus-visible`, as the bridge says.
#[test]
fn a_scripts_focus_is_visible_as_the_bridge_says() {
    let mut shown = Shown::new("ring");
    let s = shown.opened.view.page.nodes.iter().position(|n| n.name.as_deref() == Some("s")).unwrap();
    for (visible, colour) in [(false, 7), (true, 8), (false, 7)] {
        shown.opened.view.focus_for_script(s, visible);
        shown.frame();
        assert_eq!(shown.painted(), [1, colour, 2]);
    }
}

/// A select's list, in the page as the bridge puts it, over the dialog its select is in.
#[test]
fn what_the_scripts_put_in_the_top_layer_is_over_an_open_dialog() {
    let mut shown = Shown::new("panel");
    shown.change(&[("d", "open", true), ("d", "modal", true)]);
    shown.change(&[("s", "topLayer", true)]);
    assert_eq!(shown.painted(), [1, 2, 4, 3, 7]);
    // Its offsets are the window's: the containing block of what is in the top layer.
    assert_eq!(shown.at(7), [5, 5, 30, 20]);
    both(&shown, 10.0, 10.0, "s");
}
