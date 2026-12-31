//! A picture held and moved is the page drawn again at that scroll; the scroll that goes on is the one the page is given
//! after (`held`).

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use crate::draw::{DrawList, Rect};
use crate::held::{HeldPicture, Keeper, Scroll, with_keeper};
use crate::input::scroll_phase::{BEGAN, CHANGED, NONE};
use crate::test_host::FakeHost;
use crate::view::View;
use crate::view_link::Input;

const WINDOW: Rect = Rect { x: 0.0, y: 0.0, w: 400.0, h: 300.0 };

/// A page's folder, there as long as the page: its fonts are read once a text is set in them.
struct Folder(std::path::PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn opened(tag: &str, body: &str) -> (crate::Opened, Folder) {
    let dir = std::env::temp_dir().join(format!("lf-held-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let page = format!("<!doctype html><head><style>body {{ margin: 0; }}</style></head><body>{body}</body>");
    let page = page.replacen("<head>", &format!("<head>{}", crate::test_host::site_font(&dir)), 1);
    std::fs::write(dir.join("index.html"), page).unwrap();
    let opened = crate::open_site(&dir.to_string_lossy(), "index.html", WINDOW.w as f64, WINDOW.h as f64, None).unwrap();
    (opened, Folder(dir))
}

fn frame(view: &mut View) -> DrawList {
    let mut list = DrawList::new();
    view.frame(&mut FakeHost, &mut list, WINDOW, 1.0).unwrap();
    list
}

fn held(view: &mut View) -> HeldPicture {
    view.hold_picture(&mut FakeHost, 300.0, 600.0).expect("a page as its last frame drew it")
}

/// What of a list the window shows, each item with the clip it is seen through.
fn seen(list: &DrawList) -> Vec<String> {
    let round = |r: Rect| format!("{:.0},{:.0} {:.0}x{:.0}", r.x, r.y, r.w, r.h);
    let shown = |r: Rect| r.y < WINDOW.h && r.y + r.h > 0.0;
    list.items
        .iter()
        .filter_map(|i| {
            let clip = usize::try_from(i.clip).ok().map(|c| (list.clips[c], list.clip_rounds[c]));
            let matrix = (i.matrix as usize).checked_sub(1).map(|m| list.matrices[m]);
            // (Where a matrix puts its corner: a held picture moves the matrix, a page drawn again the box under it.)
            let rect = matrix.map_or(i.rect, |m| {
                let (x, y) = (i.rect.x, i.rect.y);
                Rect::new(m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5], i.rect.w, i.rect.h)
            });
            let turned = matrix.map(|m| [m[0], m[1], m[2], m[3]]);
            let clip_shown = clip.is_none_or(|(c, _)| shown(c) && c.h > 0.0);
            (shown(rect) && clip_shown).then(|| {
                let clip = clip.map(|(c, r)| format!("{} rounded {} {:?}", round(c.intersect(&WINDOW)), if r.is_round() { round(r.rect) } else { String::new() }, r.radii));
                format!("{:?} {:08x} {} {turned:?} in {clip:?}", i.kind, i.rgba, round(rect))
            })
        })
        .collect()
}

const PAGE: &str = "
    <div style='position: fixed; top: 0; left: 0; right: 0; height: 30px; background: #112233'>Bar</div>
    <div style='height: 260px; background: #445566'>Top</div>
    <section style='height: 700px; background: #778899'>
      <h2 style='position: sticky; top: 30px; height: 20px; margin: 0; background: #aabbcc'>Kept</h2>
      <div style='margin: 40px; height: 120px; overflow: hidden; border-radius: 12px; background: #ddeeff'>
        <p style='margin: 0; height: 400px; background: #00ff00'>Cut</p></div>
      <div style='width: 80px; height: 40px; transform: rotate(10deg); background: #ff0000'></div>
    </section>
    <div style='height: 1500px; background: #0000ff'>End</div>";

/// A sticky box in another: it moves with it, and by itself.
const NESTED: &str = "
    <div style='height: 260px; background: #445566'>Top</div>
    <section style='height: 700px; background: #778899'>
      <main style='display: contents'><div style='position: sticky; top: 10px; height: 200px; background: #aabbcc'>
        <h2 style='position: sticky; top: 60px; height: 20px; margin: 0; background: #ddeeff'>Kept</h2></div></main>
    </section>
    <div style='height: 1500px; background: #445566'>End</div>";

#[test]
fn a_picture_moved_is_the_page_drawn_there() {
    moved_as_drawn("moved", PAGE);
    moved_as_drawn("nested", NESTED);
}

fn moved_as_drawn(tag: &str, page: &str) {
    let (mut o, _folder) = opened(tag, page);
    let v = &mut o.view;
    frame(v);
    v.set_scroll_y(500.0);
    frame(v);
    let mut picture = held(v);
    assert_eq!(seen(&picture.list), seen(&frame(v)), "as it was");
    for to in [610.0, 700.0, 1040.0, 420.0, 260.0, 210.0, 500.0] {
        assert!(picture.move_to(to));
        v.set_scroll_y(to);
        let drawn = frame(v);
        assert!(!seen(&drawn).is_empty());
        assert_eq!(seen(&picture.list), seen(&drawn), "at {to}");
    }
    assert!(!picture.move_to(500.0), "where it is");
}

/// Scrolled since its last frame, as the fingers do before the scripts have their turn, a page is held as it is drawn there:
/// its sticky boxes too (animejs.com's ring went up with the page for a frame, and came back).
#[test]
fn a_page_scrolled_since_its_last_frame_is_held_where_it_is() {
    for (tag, page) in [("since", PAGE), ("since-nested", NESTED)] {
        let (mut o, _folder) = opened(tag, page);
        let v = &mut o.view;
        frame(v);
        for (from, to) in [(500.0, 560.0), (600.0, 420.0), (0.0, 380.0)] {
            v.set_scroll_y(from);
            frame(v);
            v.set_scroll_y(to);
            let mut picture = held(v);
            let drawn = seen(&frame(v));
            assert_eq!(seen(&picture.list), drawn, "{tag}: from {from} to {to}");
            assert!(picture.move_to(to + 50.0));
            v.set_scroll_y(to + 50.0);
            assert_eq!(seen(&picture.list), seen(&frame(v)), "{tag}: on to {}", to + 50.0);
        }
    }
}

/// A cell or a row that sticks stays in its table, not in its row or its group, and comes back to its own place.
#[test]
fn a_cell_and_a_row_stick_within_their_table() {
    const TABLE: &str = "
        <style>table { border-spacing: 0 } td { padding: 0; height: 100px }</style>
        <div style='height: 200px'></div>
        <table>
          <tbody><tr><td>1</td></tr></tbody>
          <tbody><tr><td>2</td></tr><tr KEPT_ROW><td KEPT_CELL>3</td></tr></tbody>
          <tbody><tr><td>4</td></tr></tbody>
        </table>
        <div style='height: 1500px'></div>";
    for (row, cell) in [("", "style='position: sticky; bottom: 0'"), ("style='position: sticky; bottom: 0'", "")] {
        let page = TABLE.replace("KEPT_ROW", row).replace("KEPT_CELL", cell);
        let (mut o, _folder) = opened("table", &page);
        let v = &mut o.view;
        frame(v);
        let kept = v.sticky_boxes[0];
        let table = v.page.nodes.iter().position(|n| n.style.display() == crate::style::DISPLAY_TABLE).unwrap();
        let top = v.doc.box_of(table).unwrap().y as f32;
        assert_eq!((kept.y - top, kept.before, kept.after), (200.0, 200.0, 100.0), "{row}{cell}");
    }
}

#[test]
fn a_picture_shows_no_further_than_it_was_drawn() {
    let (mut o, _folder) = opened("ends", PAGE);
    let v = &mut o.view;
    v.set_scroll_y(500.0);
    frame(v);
    let mut picture = held(v);
    picture.move_to(5000.0);
    assert_eq!(picture.at(), 1100.0);
    picture.move_to(0.0);
    assert_eq!(picture.at(), 200.0);
    // Nor than the core painted the page: two windows below its top here, the scroll since too short to move that.
    let mut o = opened("band", PAGE);
    let v = &mut o.0.view;
    frame(v);
    v.set_scroll_y(150.0);
    frame(v);
    let mut picture = held(v);
    picture.move_to(5000.0);
    assert_eq!(picture.at(), 600.0);
}

#[test]
fn a_page_changed_since_its_last_frame_is_not_held() {
    let (mut o, _folder) = opened("changed", PAGE);
    let v = &mut o.view;
    assert!(v.hold_picture(&mut FakeHost, 300.0, 600.0).is_none(), "never drawn");
    frame(v);
    held(v);
    // Its text changed, not laid out yet.
    let leaf = v.page.nodes.iter().position(|n| n.text.is_some()).unwrap();
    v.page.nodes[leaf].text = Some("Other".into());
    v.doc.text_changed(&v.page, leaf);
    assert!(v.hold_picture(&mut FakeHost, 300.0, 600.0).is_none());
    frame(v);
    held(v);
}

fn wheel(dy: f64) -> Input {
    Input::Precise { dx: 0.0, dy, phase: CHANGED, momentum: NONE, mods: 0 }
}

/// The page given the events after its script is where the picture was; a new gesture, a key held or a press waits.
#[test]
fn the_scroll_that_goes_on_is_the_one_the_page_is_given() {
    let (mut o, _folder) = opened("goes-on", PAGE);
    let v = &mut o.view;
    frame(v);
    assert!(v.scroll_going_on().is_none(), "nothing scrolls");
    let mut given = |v: &mut View, i: &Input| {
        if let Input::Precise { dx, dy, phase, momentum, .. } = *i {
            v.precise_scroll(&mut FakeHost, 200.0, 200.0, dx as f32, dy as f32, phase, momentum);
        }
    };
    given(v, &Input::Precise { dx: 0.0, dy: 12.0, phase: BEGAN, momentum: NONE, mods: 0 });
    let mut scroll = v.scroll_going_on().expect("the window scrolls");
    let mut waiting = vec![wheel(30.0), Input::Move { x: 1.0, y: 2.0 }, wheel(-5.5)];
    scroll.take(&waiting);
    assert_eq!(scroll.now(), 12.0 + 30.0 - 5.5);
    assert!(!scroll.goes_down());
    waiting.push(wheel(1000.0));
    scroll.take(&waiting);
    let went = scroll.now();
    // Shown there first, then given the events from where it was.
    let base = v.lead_scroll(&mut scroll);
    assert_eq!(v.scroll_y(), went);
    v.restore_scroll(&base);
    assert_eq!(v.scroll_y(), 12.0);
    waiting.iter().for_each(|i| given(v, i));
    v.carry_scroll(&scroll);
    assert_eq!(v.scroll_y(), went);
    for other in [
        Input::Precise { dx: 0.0, dy: 9.0, phase: BEGAN, momentum: NONE, mods: 0 },
        Input::Scroll { dx: 0.0, dy: -1.0, mods: 2 },
        Input::Button { button: 0, action: 1, mods: 0 },
    ] {
        let mut scroll: Scroll = v.scroll_going_on().unwrap();
        scroll.take(&[other.clone(), wheel(50.0)]);
        assert_eq!(scroll.now(), went, "{other:?}");
    }
    v.scroll_was_taken();
    assert!(v.scroll_going_on().is_none(), "a script took it");
}

struct Counts(Rc<RefCell<(u32, u32)>>);

impl Keeper for Counts {
    fn keep(&mut self, _: &mut View) {
        self.0.borrow_mut().0 += 1;
    }
    fn turn(&mut self) {
        self.0.borrow_mut().1 += 1;
    }
}

#[test]
fn a_long_turn_gives_its_keeper_frames_and_a_short_one_none() {
    let counts = Rc::new(RefCell::new((0, 0)));
    let mut keeper = Counts(counts.clone());
    with_keeper(&mut keeper, None, Duration::from_millis(5), crate::held::host_turn);
    assert_eq!(*counts.borrow(), (0, 0), "too short");
    with_keeper(&mut keeper, None, Duration::from_millis(5), || {
        let until = std::time::Instant::now() + Duration::from_millis(200);
        while std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_micros(200));
            crate::held::host_turn();
        }
    });
    let turns = counts.borrow().1;
    assert!((5..=40).contains(&turns), "{turns} turns in 200 ms");
    crate::held::host_turn();
    assert_eq!(counts.borrow().1, turns, "none once the scripts have ended");
}

/// What the window shows of a list, each thing where it is seen, whatever cuts it: `put` says how far down the list each
/// row of points is.
fn parts_seen(list: &DrawList, cut: Rect, by: f32) -> Vec<String> {
    let round = |r: Rect| format!("{:.0},{:.0} {:.0}x{:.0}", r.x, r.y, r.w, r.h);
    list.items
        .iter()
        .filter_map(|i| {
            let r = match (i.matrix as usize).checked_sub(1).map(|m| list.matrices[m]) {
                None => i.rect,
                // (Moved and grown alone, in these pages.)
                Some(m) => Rect::new(m[0] * i.rect.x + m[4], m[3] * i.rect.y + m[5], m[0] * i.rect.w, m[3] * i.rect.h),
            };
            let r = usize::try_from(i.clip).ok().map_or(r, |c| r.intersect(&list.clips[c])).intersect(&cut);
            let r = Rect::new(r.x, r.y + by, r.w, r.h).intersect(&WINDOW);
            // (The bar's thumb waits for the page.)
            (!r.is_empty() && r.x < WINDOW.w - 12.0).then(|| format!("{:?} {:08x} {} {}", i.kind, i.rgba, i.texture, round(r)))
        })
        .collect()
}

/// The page held at `from`, its picture moved by its window as far as it goes each way, against the page drawn there. How
/// far it went, up and down; None when the page gives no such picture.
fn led_as_drawn(tag: &str, page: &str, from: f32) -> Option<(i32, i32)> {
    let (mut opened, _folder) = opened(tag, page);
    let view = &mut opened.view;
    frame(view);
    view.scroll_now(f64::from(from));
    frame(view);
    let tall = held(view).tall(150.0, 200.0, true, WINDOW.w as i32, 0xFFFF_FFFF).ok()?;
    let m = &tall.moves;
    assert!(m.at == m.up && m.at + WINDOW.h as i32 + m.down == m.rows, "{m:?}");
    for row in [m.at - m.up, m.at - m.up / 2, m.at, m.at + 1.min(m.down), m.at + m.down / 2, m.at + m.down] {
        let mut led = parts_seen(&tall.list, Rect::new(0.0, row as f32, WINDOW.w, WINDOW.h), -row as f32);
        // (Nothing of what moves is drawn among the pieces, nor the other way.)
        for p in &m.still {
            led.extend(parts_seen(&tall.list, Rect::new(p.u as f32, p.v as f32, p.w as f32, p.h as f32), (p.y - p.v) as f32));
        }
        view.scroll_now(f64::from(from + (row - m.at) as f32) - f64::from(view.scroll_y()));
        let mut drawn = parts_seen(&frame(view), WINDOW, 0.0);
        led.sort();
        drawn.sort();
        assert_eq!(led, drawn, "{tag}: row {row} of {m:?}");
    }
    Some((m.up, m.down))
}

const LINES: &str = "<style>.b { height: 60px; margin: 10px 40px; background: #0a0 } .c { overflow: hidden; height: 50px } .i { height: 90px; background: #00f }</style>";

fn lines(n: usize) -> String {
    (0..n).map(|i| format!("<div class='b' style='background:#0{:x}{:x}'><div class='c'><div class='i'>line {i}</div></div></div>", i % 16, i / 16)).collect()
}

#[test]
fn a_page_led_by_its_window_is_the_page_drawn_there() {
    // A plain page, whose ends are its picture's.
    let plain = format!("{LINES}<style>html {{ background: #eef }}</style>{}", lines(20));
    assert_eq!(led_as_drawn("led-plain", &plain, 300.0), Some((150, 200)));
    assert_eq!(led_as_drawn("led-top", &plain, 40.0), Some((40, 200)));
    // A bar fixed over it, and one that sticks to its top from the start.
    let bar = "position: FIX; top: 0; left: 0; right: 0; height: 40px; background: #f00; z-index: 5";
    for how in ["fixed", "sticky"] {
        let page = format!("{LINES}<div style='{}'>the bar</div>{}", bar.replace("FIX", how), lines(20));
        assert_eq!(led_as_drawn(&format!("led-{how}"), &page, 300.0), Some((150, 200)), "{how}");
    }
}

#[test]
fn a_page_is_led_no_further_than_a_sticky_box_goes_on_as_it_does() {
    // It sticks at 500 (the ten lines before it, and their margins), and moves with the page before.
    let page = format!("{LINES}{}<div style='position: sticky; top: 0; height: 40px; background: #f00; z-index: 2'>the head</div>{}", lines(7), lines(20));
    let (up, down) = led_as_drawn("led-before", &page, 400.0).unwrap();
    assert!(up == 150 && down > 60 && down < 120, "{up} {down}");
    let (up, down) = led_as_drawn("led-after", &page, 560.0).unwrap();
    assert!(up > 40 && up < 100 && down == 200, "{up} {down}");
}

#[test]
fn a_page_whose_still_parts_are_under_what_moves_is_not_led() {
    // (A picture fixed behind it, and a layer half of which stays.)
    let behind = "position: fixed; inset: 0 100px; background: #ff0";
    assert_eq!(led_as_drawn("led-behind", &format!("{LINES}<div style='{behind}'></div><div style='position: relative; z-index: 1'>{}</div>", lines(20)), 300.0), None);
    let half = format!("{LINES}<div style='opacity: .5'>{}<div style='position: fixed; top: 0; height: 30px; width: 100px; background: #f00'></div>{}</div>", lines(10), lines(10));
    assert_eq!(led_as_drawn("led-layer", &half, 300.0), None);
}

/// Under a bar that blurs what is behind it, the page as it is there: its colours as the page drawn has them under the bar, cut
/// to it, before the bar's own.
#[test]
fn a_bar_that_blurs_what_is_behind_it_has_the_page_under_it() {
    let bar = "position: fixed; top: 0; left: 0; right: 0; height: 40px; background: #ff000080; backdrop-filter: blur(4px); z-index: 5";
    let page = format!("{LINES}<style>html {{ background: #eef }}</style><div style='{bar}'>the bar</div><div style='opacity: .5'>{}</div>{}", lines(6), lines(20));
    for from in [30.0, 300.0, 520.0] {
        let (mut opened, _folder) = opened(&format!("led-blur-{from}"), &page);
        let view = &mut opened.view;
        frame(view);
        view.scroll_now(from);
        let drawn = frame(view);
        let tall = held(view).tall(150.0, 200.0, true, WINDOW.w as i32, 0x1234_56FF).ok().expect("a page to be led");
        let m = &tall.moves;
        let (piece, backdrop) = (m.still[0], |l: &DrawList| l.items.iter().position(|i| i.kind == crate::draw::ItemKind::Backdrop).expect("a backdrop"));
        assert_eq!((piece.x, piece.y, piece.w, piece.h), (0, 0, 400, 40));
        let behind = |l: &DrawList, cut: Rect, by: f32| {
            let mut l = l.clone();
            l.items.truncate(backdrop(&l));
            parts_seen(&l, cut, by).into_iter().filter(|p| !p.starts_with("Layer") && !p.contains("123456ff")).collect::<Vec<_>>()
        };
        let there = behind(&tall.list, Rect::new(0.0, m.rows as f32, 400.0, 40.0), -m.rows as f32);
        assert!(there.len() > 1, "{there:?}");
        assert_eq!(there, behind(&drawn, Rect::new(0.0, 0.0, 400.0, 40.0), 0.0), "at {from}");
    }
}

/// One its window moves is held a window and a half ahead wherever its scroll is, the way it goes: the band the core paints is
/// moved before that. (Another is held as far as its band goes, half a window at least.)
#[test]
fn a_page_its_window_moves_is_held_far_ahead_at_any_scroll() {
    let page = format!("{LINES}{}", lines(200));
    for (tag, down) in [("ahead-down", true), ("ahead-up", false)] {
        let (mut opened, _folder) = opened(tag, &page);
        let view = &mut opened.view;
        frame(view);
        // (Which way is the user's to say, by the wheel.)
        (view.moved_by_window, view.scrolled_down) = (true, down);
        view.scroll_now(if down { 600.0 } else { 9000.0 });
        frame(view);
        for _ in 0..40 {
            view.scroll_now(if down { 170.0 } else { -170.0 });
            frame(view);
            let (at, far) = (view.scroll_y(), 1.5 * WINDOW.h);
            let mut picture = view.hold_picture(&mut FakeHost, far, far).expect("held");
            let to = if down { at + far } else { at - far };
            picture.move_to(to);
            assert_eq!(picture.at(), to, "{tag}: from {at}");
        }
    }
}
