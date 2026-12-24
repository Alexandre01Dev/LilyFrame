//! A page's panic ends the page (failed.rs): each stage stopped once, what is shown after, and what other pages draw then.

use std::panic::{AssertUnwindSafe, catch_unwind};

use super::*;
use crate::draw::{DrawList, ItemKind, Rect};
use crate::electron::{HELLO, INIT, read_frame, write_frame};
use crate::grants::Grants;
use crate::session::LiveScripts;
use crate::test_host::{FakeHost, TempSite, site_font};
use crate::view_pages::{Placement, ViewPages};

const W: f32 = 400.0;
const H: f32 = 300.0;

/// A page of a red box and one letter. (Its folder is there as long as it draws.)
fn site(tag: &str) -> TempSite {
    let dir = TempSite(std::env::temp_dir().join(format!("lf-failed-{tag}-{}", std::process::id())));
    std::fs::create_dir_all(&dir.0).unwrap();
    let page = format!("<!doctype html><html><head>{}<style>body {{ margin: 0 }} div {{ height: 50px; background: red }}</style></head><body><div>a</div></body></html>", site_font(&dir.0));
    std::fs::write(dir.0.join("index.html"), page).unwrap();
    dir
}

fn open(dir: &TempSite) -> Result<Opened, String> {
    crate::open_site(&dir.0.to_string_lossy(), "index.html", f64::from(W), f64::from(H), Some(ViewOptions::default()))
}

fn frame(view: &mut View) -> DrawList {
    let mut list = DrawList::new();
    view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, W, H), 1.0).expect("a frame");
    list
}

fn letters(list: &DrawList) -> usize {
    list.items.iter().filter(|i| i.kind == ItemKind::Glyph).count()
}

fn is_the_page(list: &DrawList) -> bool {
    letters(list) == 1 && list.items.iter().any(|i| i.rgba == 0xFF00_00FF)
}

fn is_the_page_that_says_so(list: &DrawList) -> bool {
    letters(list) == "This page has stopped working.".replace(' ', "").len() && list.items.iter().all(|i| i.rgba != 0xFF00_00FF)
}

fn none() -> LiveScripts {
    LiveScripts::new(None, None, Vec::new(), None, Grants::none())
}

fn put_out(view: &mut View, broken: Broken) {
    replace(view, &mut none(), none(), &mut Some(()), broken);
}

#[test]
fn a_panic_at_any_stage_ends_that_page_alone() {
    keep_going();
    let dir = site("stages");
    for (name, drawn_before) in [("restyle", true), ("layout", false), ("frame", false), ("frame", true)] {
        let (mut view, mut other) = (open(&dir).unwrap().view, open(&dir).unwrap().view);
        view.document_title = Some("Its title".into());
        view.set_zoom(1.25);
        if drawn_before {
            assert!(is_the_page(&frame(&mut view)), "{name}");
        }
        let serial = view.page_serial;
        fault::arm(name, 0, 1);
        let broken = during(|| {
            if name == "restyle" {
                view.set_color_scheme(true);
            }
            frame(&mut view)
        });
        let Err(broken) = broken else { panic!("{name} was not stopped") };
        assert_eq!(broken.1, name);
        put_out(&mut view, broken);
        assert_eq!((view.failed, view.document_title.as_deref(), view.zoom()), (1, Some("Its title"), 1.25), "{name}");
        assert!(view.page_serial > serial, "{name}: another page, for what is kept of the one before");
        for _ in 0..3 {
            assert!(is_the_page_that_says_so(&frame(&mut view)), "{name}");
        }
        assert!(is_the_page(&frame(&mut other)), "{name}: another page of the program");
        assert!(is_the_page(&frame(&mut open(&dir).unwrap().view)), "{name}: one opened after");
    }
}

/// The bridge lets no panic through a script's question: the script goes on, and the turn it ran in is the page's last.
#[test]
fn a_panic_caught_under_a_script_ends_its_page_all_the_same() {
    keep_going();
    let dir = site("under-a-script");
    let mut view = open(&dir).unwrap().view;
    fault::arm("layout", 0, 1);
    let turn = during(|| {
        assert!(catch_unwind(AssertUnwindSafe(|| frame(&mut view))).is_err());
        "the script went on"
    });
    let Err(broken) = turn else { panic!("the page goes on half changed") };
    assert!(broken.0.is_none() && broken.1 == "layout");
    assert!(during(|| ()).is_ok(), "said once");
    // A turn within a turn (a view's page's, in its window's): the inner one's alone.
    fault::arm("frame", 0, 1);
    assert!(during(|| during(|| frame(&mut view)).is_err()).is_ok_and(|inner| inner));
}

#[test]
fn a_page_that_does_not_open_is_the_one_that_says_so() {
    keep_going();
    let dir = site("opening");
    fault::arm("opening", 0, 1);
    let opened = opening(Some(ViewOptions::default()), (400.0, 300.0), || open(&dir)).unwrap();
    assert!(opened.scripts.is_empty() && opened.dom.is_none() && opened.live.is_none() && opened.site.is_none());
    let mut view = opened.view;
    assert_eq!(view.failed, 1);
    assert!(is_the_page_that_says_so(&frame(&mut view)));
    // What is not a panic is the host's to say, as before.
    assert_eq!(opening(None, (400.0, 300.0), || Err("no such page".into())).err().as_deref(), Some("no such page"));
    assert!(is_the_page(&frame(&mut opening(None, (400.0, 300.0), || open(&dir)).unwrap().view)));
}

/// The page that says so fails too: nothing is drawn from then on, and nothing is tried again.
#[test]
fn a_page_that_fails_again_shows_nothing_and_no_loop_begins() {
    keep_going();
    let dir = site("again");
    let mut view = open(&dir).unwrap().view;
    fault::arm("frame", 0, 2);
    for failed in 1..=2 {
        let Err(broken) = during(|| frame(&mut view)) else { panic!("not stopped") };
        put_out(&mut view, broken);
        assert_eq!(view.failed, failed);
    }
    // (Armed again: no stage is reached.)
    fault::arm("frame", 0, 1);
    assert!(frame(&mut view).items.is_empty() && during(|| frame(&mut view)).is_ok());
    assert!(!view.animating() && view.wake_at().is_none());
    fault::arm("", 0, 0);
    let third = catch_unwind(AssertUnwindSafe(|| put_out(&mut view, Broken(Some(Box::new("the third")), "frame"))));
    assert_eq!(third.unwrap_err().downcast_ref::<&str>(), Some(&"the third"), "a third failure is the program's");
}

/// Two views' pages in a window, one of which fails: the other draws, the main process hears of it on that page's link,
/// and hears nothing of a page loaded there.
#[cfg(unix)]
#[test]
fn a_view_s_page_that_fails_tells_its_main_process_and_the_others_go_on() {
    use std::os::unix::net::UnixStream;
    const FAILS: u64 = 9401;
    const GOES_ON: u64 = 9402;
    keep_going();
    let dir = site("views");
    let (window_side, mut main) = UnixStream::pair().unwrap();
    let main_side = std::thread::spawn(move || {
        assert_eq!(read_frame(&mut main).unwrap().unwrap().0, HELLO);
        write_frame(&mut main, INIT, br#"{"preload":"","url":"app-v://fails/"}"#).unwrap();
        let mut events = Vec::new();
        while let Ok(Some((kind, body))) = read_frame(&mut main) {
            if kind == crate::electron::EVENT {
                events.push(String::from_utf8(body).unwrap());
            }
        }
        events
    });
    let closing = window_side.try_clone().unwrap();
    let close = Box::new(move || drop(closing.shutdown(std::net::Shutdown::Both)));
    crate::electron::connect_page_streams(FAILS, Box::new(window_side.try_clone().unwrap()), Box::new(window_side), "tok", Some(close)).unwrap();
    let mut pages = ViewPages::new(None, Grants::none(), ViewOptions::default());
    let place = |id: u64, x: f32| {
        let bounds = Rect::new(x, 0.0, W, H);
        Placement { id, bounds, clip: bounds, radius: 8.0, transform: None, opacity: 1.0, visible: true, background: 0, plain: false, mirror: None }
    };
    for (id, linked) in [(FAILS, true), (GOES_ON, false)] {
        pages.open_page(&mut FakeHost, id, &dir.0.to_string_lossy(), "index.html", (f64::from(W), f64::from(H)), Some(String::new()), linked).unwrap();
    }
    pages.layout(&[place(FAILS, 0.0), place(GOES_ON, W)]);
    let mut turn = || {
        pages.before_frame(&mut FakeHost);
        let mut list = DrawList::new();
        pages.frame(&mut FakeHost, &mut list, 1.0);
        list
    };
    let red = |list: &DrawList| list.items.iter().filter(|i| i.rgba == 0xFF00_00FF).map(|i| i.rect.x).collect::<Vec<_>>();
    assert_eq!(red(&turn()), [0.0, W]);
    // (The first page's stage: it is drawn first.)
    fault::arm("frame", 0, 1);
    assert_eq!(red(&turn()), [W], "the other is drawn in that very frame, out of the clips of the one that failed");
    for _ in 0..3 {
        let list = turn();
        assert_eq!(red(&list), [W]);
        assert_eq!(letters(&list), 1 + "Thispagehasstoppedworking.".len());
    }
    pages.drop_page(&mut FakeHost, FAILS);
    let events = main_side.join().unwrap();
    let told = |what: &str| events.iter().filter(|e| e.contains(what)).count();
    assert_eq!(events.iter().filter(|e| *e == r#"{"ev":"render-process-gone","reason":"crashed","exitCode":101}"#).count(), 1, "{events:?}");
    assert_eq!(told("did-finish-load"), 1, "of the page itself, before it failed: {events:?}");
}
