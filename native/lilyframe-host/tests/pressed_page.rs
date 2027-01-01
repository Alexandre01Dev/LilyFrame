//! A page of HTML and CSS alone answers its presses itself (`src/ticks.rs`): its boxes are ticked, `:checked` and `:has()`
//! follow, and no scripts' world is asked for; one made later, for a link, keeps the page shown and is told the ticks.
#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;
use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::live::Reopen;
use lilyframe_host::session::Input;
use lilyframe_host::view::View;
use lilyframe_host::{Pointer, PointerKind, keys};

const BOUNDS: Rect = Rect { x: 0.0, y: 0.0, w: 400.0, h: 400.0 };

/// Rows of 20 pixels, one under the other: what is pressed at `20 * row + 10`.
const PAGE: &str = "<!doctype html><style>
body { margin: 0; font: 14px/20px sans-serif } body > * { display: block; height: 20px; margin: 0 } [hidden], .on, .has, .valid { display: none }
#box:checked ~ .on, body:has(#two:checked) .has, #seen:user-valid ~ .valid { display: block }
</style><input type=checkbox id=box hidden><input type=checkbox id=off hidden disabled>
<label for=box id=l0>a hidden box</label>
<label id=l1><input type=radio name=g id=one checked>one</label>
<label id=l2><input type=radio name=g id=two>two</label>
<input type=checkbox id=seen style='width:20px'>
<label for=off id=l4>a disabled one</label>
<button id=l5>nobody listens</button>
<a href='#far' id=l6>a link</a>
<p id=l7>plain words</p>
<div class=on id=on>on</div><div class=has id=has>has</div><div class=valid id=valid>valid</div>";

struct Shown {
    view: View,
    host: FakeHost,
    list: DrawList,
    reopen: Reopen,
    dir: std::path::PathBuf,
}

impl Shown {
    fn new(name: &str, page: &str) -> Shown {
        let dir = std::env::temp_dir().join(format!("lf-pressed-page-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), page).unwrap();
        let folder = dir.to_string_lossy().into_owned();
        let opened = lilyframe_host::open_site(&folder, "index.html", 400.0, 400.0, None).unwrap();
        let reopen = Reopen::new(&folder, "index.html", opened.dom.as_ref().unwrap());
        let mut shown = Shown { view: opened.view, host: FakeHost::default(), list: DrawList::new(), reopen, dir };
        shown.frame();
        shown
    }

    fn frame(&mut self) {
        self.reopen.frame(&mut self.view);
        self.list.clear();
        self.view.frame(&mut self.host, &mut self.list, BOUNDS, 1.0).unwrap();
    }

    /// A row pressed and released: whether it asked for the scripts' world.
    fn press(&mut self, row: usize) -> bool {
        let (x, y) = (10.0, 20.0 * row as f32 + 10.0);
        let wakes = self.reopen.wakes(&mut self.view, &Input::Button(PointerKind::Down, (x, y), 0, 0));
        for kind in [PointerKind::Down, PointerKind::Up] {
            self.view.pointer(&mut self.host, Pointer { kind, x, y, button: 0, notches: 0.0, shift: false });
        }
        self.frame();
        wakes
    }

    fn key(&mut self, key: i32) -> bool {
        let wakes = self.reopen.wakes(&mut self.view, &Input::Key(key, keys::PRESS, 0, None, true));
        self.view.key(&mut self.host, key, keys::PRESS, 0);
        self.view.key(&mut self.host, key, keys::RELEASE, 0);
        self.frame();
        wakes
    }

    /// Those of these elements that are drawn, and of the boxes that are ticked.
    fn now(&mut self) -> String {
        let mut drawn = Vec::new();
        for id in ["one", "two", "seen", "on", "has", "valid"] {
            let nodes = &self.view.page.nodes;
            let at = nodes.iter().position(|n| n.name.as_deref() == Some(id) && (!n.is_toggle() || n.checked));
            if at.and_then(|n| self.view.box_shown(n)).is_some_and(|b| b[3] > 0.0) {
                drawn.push(id);
            }
        }
        drawn.join(" ")
    }
}

impl Drop for Shown {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

#[test]
fn a_press_ticks_its_box_and_asks_for_no_world() {
    let mut page = Shown::new("ticks", PAGE);
    assert_eq!(page.now(), "one");
    for (row, now) in [(0, "one on"), (0, "one"), (2, "two has"), (2, "two has"), (0, "two on has"), (1, "one on"), (3, "one seen on valid"), (4, "one seen on valid"), (5, "one seen on valid"), (7, "one seen on valid")] {
        assert!(!page.press(row), "row {row} asks for the scripts' world");
        assert_eq!(page.now(), now, "after row {row}");
    }
    assert!(page.press(6), "a link is the scripts' world's");
    assert_eq!(page.reopen.compiles, 0, "never compiled again");
}

#[test]
fn the_keys_of_a_box_tick_it() {
    let mut page = Shown::new("keys", PAGE);
    page.press(3);
    assert_eq!(page.now(), "one seen valid");
    assert!(!page.key(keys::SPACE));
    assert_eq!(page.now(), "one valid");
    assert!(!page.key(65) && !page.key(340), "a letter, or Shift, is nothing to a box");
    assert_eq!(page.now(), "one valid");
    page.press(2);
    assert!(page.key(keys::DOWN), "the arrows choose in the group: the scripts' world's");
}

/// Compiled again (a resize that adds or takes boxes), the page is as its user left it.
#[test]
fn a_page_compiled_again_keeps_its_ticks() {
    let mut page = Shown::new("again", PAGE);
    (page.press(0), page.press(2));
    assert_eq!(page.now(), "two on has");
    page.view.recompile_wanted = true;
    page.frame();
    assert_eq!((page.reopen.compiles, page.now().as_str()), (1, "two on has"));
    page.press(0);
    assert_eq!(page.now(), "two has");
    // Another file in its place: what is no more the box that was ticked is not.
    std::fs::write(page.dir.join("index.html"), PAGE.replace("id=two", "id=other")).unwrap();
    page.view.recompile_wanted = true;
    page.frame();
    assert_eq!(page.now(), "", "`one` is as its user left it, `other` as its file has it");
}

/// The world made for a link starts from the page shown: no node of it changes, and it is told what was ticked.
#[test]
fn a_world_made_later_keeps_the_page_and_knows_its_ticks() {
    let mut page = Shown::new("later", PAGE);
    (page.press(0), page.press(2));
    let nodes = page.view.page.nodes.len();
    let reopen = std::mem::replace(&mut page.reopen, Reopen::new("", "", &Default::default()));
    let (dom, site) = reopen.wake(&mut page.view).unwrap();
    let site = site.unwrap();
    assert_eq!((page.view.page.nodes.len(), site.compiles), (nodes, 1), "not compiled again");
    let id = |name: &str| site.js_id(site.dom().find_by_id(0, name).unwrap()).unwrap();
    for name in ["l0", "one", "two", "on", "has"] {
        let place = dom.map.iter().find(|m| m.0 == id(name)).map(|m| m.1 as usize);
        assert_eq!(page.view.page.nodes[place.unwrap_or_else(|| panic!("{name} is not in the map"))].name.as_deref(), Some(name));
    }
    let has = |name: &str| site.dom()[site.dom().find_by_id(0, name).unwrap()].has_attr("checked");
    assert_eq!(["box", "one", "two"].map(has), [true, false, true], "as its user left it");
    assert_eq!(dom.document.matches("\"checked\":").count(), 1, "as its file has it, for the scripts: {}", dom.document);
    assert!(!dom.document.contains("lilyframe-states"));
    assert_eq!(page.now(), "two on has");
}

/// A page nobody said has no scripts (one whose scripts are still to start, one of Froglet's) is not ticked behind their back.
#[test]
fn a_page_whose_world_is_to_come_is_left_to_it() {
    let mut page = Shown::new("world", PAGE);
    let reopen = std::mem::replace(&mut page.reopen, Reopen::new("", "", &Default::default()));
    drop(reopen.wake(&mut page.view).unwrap());
    for kind in [PointerKind::Down, PointerKind::Up] {
        page.view.pointer(&mut page.host, Pointer { kind, x: 10.0, y: 10.0, button: 0, notches: 0.0, shift: false });
    }
    page.list.clear();
    page.view.frame(&mut page.host, &mut page.list, BOUNDS, 1.0).unwrap();
    assert_eq!(page.now(), "one");
}

/// A page compiled again and pressed before its next picture: what the press moves goes all the way, from where it was.
#[test]
fn a_press_before_the_first_picture_of_a_page_compiled_again_moves_all_the_way() {
    const MOVES: &str = "<!doctype html><style>
        body { margin: 0; font: 14px/20px sans-serif } label { display: block; height: 20px } .new { display: none }
        #t { width: 100px; height: 20px; background: rgb(200, 0, 0); transition: all .2s linear } #t b { color: rgb(200, 0, 0); transition: color .2s linear }
        #box:checked ~ #t { width: 300px; background: rgb(0, 0, 200); opacity: .5 } #box:checked ~ #t b { color: rgb(0, 0, 200) }
        @keyframes k { from { width: 0 } to { width: 200px } } #a { width: 50px; height: 20px } #box:checked ~ #a { animation: k .2s linear forwards }
        </style><label for=box>press</label><input type=checkbox id=box hidden><div id=t><b id=w>words</b></div><div id=a></div><div class=new>new</div>";
    // In place, then with a box that comes (the page given another tree).
    for tree in ["", "<style>#box:checked ~ .new { display: block }</style>"] {
        let mut page = Shown::new(if tree.is_empty() { "moves" } else { "moves-tree" }, &format!("{MOVES}{tree}"));
        page.view.motion_virtual_clock = true;
        (0..3).for_each(|_| page.frame());
        page.view.recompile_wanted = true;
        page.reopen.frame(&mut page.view);
        page.view.reflow();
        for kind in [PointerKind::Down, PointerKind::Up] {
            page.view.pointer(&mut page.host, Pointer { kind, x: 10.0, y: 10.0, button: 0, notches: 0.0, shift: false });
        }
        let mut seen = Vec::new();
        for _ in 0..16 {
            page.frame();
            let at = |id: &str| page.view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap();
            let (t, w, a) = (at("t"), at("w"), at("a"));
            let node = &page.view.page.nodes[t];
            let (fill, faded) = (node.style.rgba(), node.group_opacity.unwrap_or(1.0));
            let word = page.view.page.nodes[page.view.page.nodes[w].children[0]].text_style.rgba;
            seen.push((page.view.box_shown(t).unwrap()[2].round(), page.view.box_shown(a).unwrap()[2].round(), fill, word, faded));
        }
        assert_eq!(seen[15], (300.0, 200.0, 0x0000_C8FF, 0x0000_C8FF, 0.5), "its end: {seen:X?}");
        assert!(seen[0].0 < 130.0 && seen[0].1 < 40.0 && seen[0].4 > 0.9, "from where it was: {seen:X?}");
        assert!(seen.windows(2).all(|w| w[0].0 <= w[1].0 && w[0].1 <= w[1].1) && seen.iter().filter(|s| s.0 > 100.0 && s.0 < 300.0).count() >= 9, "the whole way: {seen:X?}");
    }
}
