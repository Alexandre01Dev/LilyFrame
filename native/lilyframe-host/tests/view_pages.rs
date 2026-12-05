//! An Electron window's WebContentsViews' pages drawn in the window (`view_pages.rs`): two pages of their own, side by
//! side at their views' bounds, each drawn there within its clip, each hearing the pointer that is over it (in its own
//! client area), a press focusing the one it is on and the keys going to it; one moved over the other then hears the
//! pointer there.

use std::cell::RefCell;
use std::rc::Rc;

use lilyframe_host::PointerKind;
use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::grants::Grants;
use lilyframe_host::Pointer;
use lilyframe_host::json::{self, Json};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture, ViewOptions};
use lilyframe_host::view_pages::{Placement, ViewPages};

struct FakeHost;

impl Textures for FakeHost {
    fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        1
    }
}

impl Host for FakeHost {
    fn glyph(&mut self, _: &str, _: f32, _: u32) -> Option<Glyph> {
        None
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

type Heard = Rc<RefCell<Vec<(u64, String)>>>;

/// A world that keeps the events its page's scripts were given, by the page it was made for.
struct Events(u64, Heard);

impl lilyframe_host::scripts::JsWorld for Events {
    fn call(&mut self, name: &str, arg: &str) -> Result<String, String> {
        if name == "__lily_event" {
            self.1.borrow_mut().push((self.0, arg.to_owned()));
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

/// The pointer events of `kind` page `page` heard, at their client points.
fn heard(events: &Heard, page: u64, kind: &str) -> Vec<(f64, f64)> {
    events
        .borrow()
        .iter()
        .filter(|(p, _)| *p == page)
        .filter_map(|(_, e)| json::parse(e))
        .filter(|e| e.get("class").and_then(Json::str) == Some("pointer") && e.get("type").and_then(Json::str) == Some(kind))
        .filter_map(|e| Some((e.get("init")?.get("x")?.num()?, e.get("init")?.get("y")?.num()?)))
        .collect()
}

fn keys(events: &Heard, page: u64) -> usize {
    events.borrow().iter().filter(|(p, e)| *p == page && e.contains("\"class\":\"keyboard\"")).count()
}

fn site(name: &str, colour: &str) -> String {
    let dir = std::env::temp_dir().join(format!("lilyframe-host-view-pages-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("index.html"),
        format!("<!doctype html><html><body style=\"margin:0;background:{colour}\"><div style=\"height:40px\"></div><script></script></body></html>"),
    )
    .unwrap();
    dir.to_string_lossy().into_owned()
}

fn place(id: u64, x: f32, y: f32) -> Placement {
    Placement {
        id,
        bounds: Rect::new(x, y, 200.0, 100.0),
        clip: Rect::new(0.0, 0.0, 500.0, 300.0),
        visible: true,
        background: lilyframe_host::view_pages::DEFAULT_BACKGROUND,
        plain: false,
    }
}

fn pointer(kind: PointerKind, x: f32, y: f32) -> Pointer {
    Pointer { kind, x, y, button: 0, notches: 0.0, shift: false }
}

/// The colours drawn whose rectangles are within `area` (the page's background, the view's colour under it).
fn colours_within(list: &DrawList, area: Rect) -> Vec<u32> {
    list.items
        .iter()
        // (A page's canvas is drawn a pixel past its sides, its clip cutting it.)
        .filter(|i| i.rect.w > 0.0 && i.rect.x >= area.x - 1.5 && i.rect.right() <= area.right() + 1.5 && i.rect.y >= area.y - 1.5)
        .map(|i| i.rgba)
        .collect()
}

#[test]
fn two_view_pages_are_drawn_at_their_bounds_and_each_hears_its_own_input() {
    let events: Heard = Rc::new(RefCell::new(Vec::new()));
    let made = Rc::new(RefCell::new(0u64));
    let worlds = {
        let (events, made) = (events.clone(), made.clone());
        Rc::new(move || {
            *made.borrow_mut() += 1;
            let page = *made.borrow();
            Some((Box::new(Events(page, events.clone())) as Box<dyn lilyframe_host::scripts::JsWorld>, None))
        })
    };
    let mut pages = ViewPages::new(Some(worlds), Grants::none(), ViewOptions::default());
    let mut host = FakeHost;
    let (left, right) = (site("left", "#ff0000"), site("right", "#0000ff"));
    pages.open_page(&mut host, 1, &left, "index.html", (200.0, 100.0), None, false).unwrap();
    pages.open_page(&mut host, 2, &right, "index.html", (200.0, 100.0), None, false).unwrap();
    // Hidden until the window lays them out.
    assert_eq!(pages.hit(10.0, 10.0), None);
    pages.layout(&[place(1, 0.0, 0.0), place(2, 220.0, 0.0)]);
    // Two frames: laid out and drawn, then their scripts started.
    for _ in 0..2 {
        pages.before_frame(&mut host);
        let mut list = DrawList::new();
        pages.frame(&mut host, &mut list, 1.0);
    }
    let mut list = DrawList::new();
    pages.frame(&mut host, &mut list, 1.0);
    assert!(colours_within(&list, Rect::new(0.0, 0.0, 200.0, 100.0)).contains(&0xFF00_00FF), "the left page drawn at its bounds");
    assert!(colours_within(&list, Rect::new(220.0, 0.0, 200.0, 100.0)).contains(&0x0000_FFFF), "the right page drawn at its bounds");
    assert!(!colours_within(&list, Rect::new(0.0, 0.0, 200.0, 100.0)).contains(&0x0000_FFFF), "nothing of the right page on the left");
    assert_eq!(*made.borrow(), 2, "a world of its own each");

    // A press on the right page: it hears it at its client point, the left one nothing; the window's page is left.
    let route = pages.pointer(&mut host, pointer(PointerKind::Down, 250.0, 30.0), 0);
    assert!(route.taken && route.main_left);
    pages.pointer(&mut host, pointer(PointerKind::Up, 250.0, 30.0), 0);
    assert_eq!(heard(&events, 2, "down"), vec![(30.0, 30.0)]);
    assert!(heard(&events, 1, "down").is_empty());
    assert_eq!(pages.focused(), Some(2), "a press focuses the page");
    // The keys go to it.
    assert!(pages.key(&mut host, 65, 1, 0, Some('a')).is_some());
    assert_eq!((keys(&events, 1), keys(&events, 2)), (0, 1));
    // Between the two views: the window's page's (nobody focused stays focused there until a press on it).
    let route = pages.pointer(&mut host, pointer(PointerKind::Down, 210.0, 30.0), 0);
    assert_eq!(route, Default::default(), "the window's page's press");
    pages.pointer(&mut host, pointer(PointerKind::Up, 210.0, 30.0), 0);
    assert_eq!(pages.focused(), None, "a press on the window's page takes the keys back");
    assert!(pages.key(&mut host, 65, 1, 0, Some('a')).is_none());

    // A press that began on the left page holds the pointer until it is released, wherever it goes.
    pages.pointer(&mut host, pointer(PointerKind::Down, 10.0, 10.0), 0);
    let route = pages.pointer(&mut host, pointer(PointerKind::Move, 300.0, 50.0), 0);
    assert!(route.taken);
    pages.pointer(&mut host, pointer(PointerKind::Up, 300.0, 50.0), 0);
    assert_eq!(heard(&events, 1, "up"), vec![(300.0, 50.0)], "the left page hears the release, from its corner");
    assert!(heard(&events, 2, "up").len() == 1, "the right page heard only its own release");

    // The right view moved over the left one: on top, it hears the pointer there.
    pages.layout(&[place(1, 0.0, 0.0), place(2, 100.0, 50.0)]);
    pages.pointer(&mut host, pointer(PointerKind::Down, 150.0, 60.0), 0);
    pages.pointer(&mut host, pointer(PointerKind::Up, 150.0, 60.0), 0);
    assert_eq!(heard(&events, 2, "down").last(), Some(&(50.0, 10.0)));
    assert_eq!(pages.hit(50.0, 20.0), Some(1), "the left page where the right one is not");
    // Put below it again (the layout's order): the left page is on top.
    pages.layout(&[place(2, 100.0, 50.0), place(1, 0.0, 0.0)]);
    assert_eq!(pages.hit(150.0, 60.0), Some(1));
    // Hidden: never hit, never drawn.
    let mut hidden = place(1, 0.0, 0.0);
    hidden.visible = false;
    pages.layout(&[place(2, 100.0, 50.0), hidden]);
    assert_eq!(pages.hit(50.0, 20.0), None);
    let mut list = DrawList::new();
    pages.frame(&mut host, &mut list, 1.0);
    assert!(!list.items.iter().any(|i| i.rgba == 0xFF00_00FF), "a hidden view's page is not drawn");
    std::fs::remove_dir_all(&left).ok();
    std::fs::remove_dir_all(&right).ok();
}

/// A view's clip (what the views around it leave of it): nothing of its page is drawn past it.
#[test]
fn a_view_page_is_clipped_by_the_views_around_it() {
    let mut pages = ViewPages::new(None, Grants::none(), ViewOptions::default());
    let mut host = FakeHost;
    let folder = site("clipped", "#00ff00");
    pages.open_page(&mut host, 5, &folder, "index.html", (200.0, 100.0), None, false).unwrap();
    let mut p = place(5, 50.0, 0.0);
    p.clip = Rect::new(0.0, 0.0, 120.0, 300.0);
    pages.layout(&[p]);
    let mut list = DrawList::new();
    pages.frame(&mut host, &mut list, 1.0);
    let clip = list.items.iter().find(|i| i.rgba == 0x00FF_00FF).map(|i| i.clip).expect("the page's background drawn");
    assert!(clip >= 0, "drawn within a clip");
    assert_eq!(pages.hit(130.0, 10.0), None, "past its clip, not its page's");
    assert_eq!(pages.hit(110.0, 10.0), Some(5));
    std::fs::remove_dir_all(&folder).ok();
}

/// A view's page not shown yet (its view of no size, or hidden) is laid out all the same until it has loaded: its
/// scripts start and it says it loaded, as Electron loads a hidden view's page. Before, a page never shown never
/// started, and the app's loadURL waited for it forever. Nothing of it is drawn.
#[test]
fn a_view_page_not_shown_yet_loads_unseen() {
    let events: Heard = Rc::new(RefCell::new(Vec::new()));
    let worlds = {
        let events = events.clone();
        Rc::new(move || Some((Box::new(Events(1, events.clone())) as Box<dyn lilyframe_host::scripts::JsWorld>, None)))
    };
    let mut pages = ViewPages::new(Some(worlds), Grants::none(), ViewOptions::default());
    let mut host = FakeHost;
    let folder = site("unseen", "#ff00ff");
    pages.open_page(&mut host, 1, &folder, "index.html", (200.0, 100.0), None, false).unwrap();
    let mut hidden = place(1, 0.0, 0.0);
    hidden.visible = false;
    pages.layout(&[hidden]);
    for _ in 0..3 {
        pages.before_frame(&mut host);
        let mut list = DrawList::new();
        pages.frame(&mut host, &mut list, 1.0);
        assert!(!list.items.iter().any(|i| i.rgba == 0xFF00_FFFF), "nothing of a hidden page drawn");
    }
    assert!(pages.page(1).unwrap().view.frames >= 1, "laid out unseen");
    assert!(pages.page(1).unwrap().loaded(), "its scripts started: it loaded");
    std::fs::remove_dir_all(&folder).ok();
}

/// A loaded page out of sight (its view hidden) asks for no frame for its view's animations: they would change nothing
/// drawn. Before, a hidden page's spinner (Claude desktop's pages, one shown at a time) made the window's loop lay out
/// frames that drew the same picture, thousands a second, as long as it turned. Shown, it is drawn at every frame.
#[test]
fn a_hidden_page_animating_asks_for_no_frame() {
    let dir = std::env::temp_dir().join(format!("lilyframe-host-view-pages-{}-spinner", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("index.html"),
        "<!doctype html><html><head><style>@keyframes turn { to { transform: rotate(360deg) } } \
         .s { width: 20px; height: 20px; background: #f00; animation: turn 1s linear infinite }</style></head>\
         <body style=\"margin:0\"><div class=s></div></body></html>",
    )
    .unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let mut pages = ViewPages::new(None, Grants::none(), ViewOptions::default());
    let mut host = FakeHost;
    pages.open_page(&mut host, 1, &folder, "index.html", (200.0, 100.0), None, false).unwrap();
    let frames = |pages: &mut ViewPages, host: &mut FakeHost| {
        for _ in 0..4 {
            pages.before_frame(host);
            pages.frame(host, &mut DrawList::new(), 1.0);
        }
    };
    pages.layout(&[place(1, 0.0, 0.0)]);
    frames(&mut pages, &mut host);
    assert!(pages.page(1).unwrap().loaded(), "loaded");
    assert!(pages.wants_frame(std::time::Instant::now()), "shown, its spinner turns: a frame at each turn of the loop");
    let mut hidden = place(1, 0.0, 0.0);
    hidden.visible = false;
    pages.layout(&[hidden]);
    frames(&mut pages, &mut host);
    assert!(!pages.wants_frame(std::time::Instant::now()), "hidden, its spinner asks for nothing");
    assert!(pages.wake_at().is_none(), "nor a wake: {:?}", pages.wake_at());
    std::fs::remove_dir_all(&dir).ok();
}

/// A page laid out again at every frame at the same place, as FrogLight's inspector lays out its panel's page, settles:
/// after a few frames it asks for none until something changes. Before, `layout` asked for three frames to settle at
/// every call: with F12 open, scalpel's window drew 640 frames a second without end (125 % of a core, its heap, its
/// glyph atlases and the GPU driver's write-combined memory growing with them). Moved, it settles again.
#[test]
fn a_page_laid_out_again_at_the_same_place_settles() {
    let folder = site("settles", "#00ff00");
    let mut pages = ViewPages::new(None, Grants::none(), ViewOptions::default());
    let mut host = FakeHost;
    pages.open_page(&mut host, 1, &folder, "index.html", (200.0, 100.0), None, false).unwrap();
    let mut asked = 0;
    for _ in 0..20 {
        pages.layout(&[place(1, 0.0, 0.0)]);
        if !pages.wants_frame(std::time::Instant::now()) {
            break;
        }
        asked += 1;
        pages.before_frame(&mut host);
        pages.frame(&mut host, &mut DrawList::new(), 1.0);
    }
    assert!(pages.page(1).unwrap().loaded(), "loaded");
    assert!(asked <= 6, "a page laid out at the same place asked for {asked} frames (3 to settle, then none)");
    assert!(!pages.wants_frame(std::time::Instant::now()), "settled");
    pages.layout(&[place(1, 10.0, 0.0)]);
    assert!(pages.wants_frame(std::time::Instant::now()), "moved: frames to settle at its new place");
    for _ in 0..3 {
        pages.before_frame(&mut host);
        pages.frame(&mut host, &mut DrawList::new(), 1.0);
        pages.layout(&[place(1, 10.0, 0.0)]);
    }
    assert!(!pages.wants_frame(std::time::Instant::now()), "settled at its new place");
    std::fs::remove_dir_all(&folder).ok();
}
