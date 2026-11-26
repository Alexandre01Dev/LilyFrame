//! H1 of the security audit of 2026-11-25: a time a page asks for never brings the host down. `setTimeout(f, 1e300)`
//! in a page or one of its iframes was a due time no `Duration` holds: `Scripts::next_wake` panicked, through
//! `lfh_view_animating` (outside any `catch_unwind`) the host's whole process aborted (0xC0000409), and FrogLight died
//! too. A page's world here answers what a hostile or broken bridge could (`__lily_next`, `__lily_pump`): the host keeps
//! a time of its clock, NaN as now, never further than 2^31 - 1 ms ahead (HTML's longest delay), and wakes at it.
//! (The bridge's side, the delays as Edge takes them: lilyframe-jsbridge's
//! `a_timers_delay_is_a_long_as_edge_takes_it_and_never_more_than_the_host_can_wait`.)

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scripts::{JsWorld, MAX_TIMER_DELAY_MS, Scripts, due_time, instant_after};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture, ViewOptions};

struct FakeHost;

impl Textures for FakeHost {
    fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        1
    }
}

impl Host for FakeHost {
    fn glyph(&mut self, _: &str, _: f32, codepoint: u32) -> Option<Glyph> {
        (codepoint != ' ' as u32).then_some(Glyph { texture: 7, width: 8.0, height: 11.0, bearing_x: 0.0, bearing_y: 11.0, uv: Rect::new(0.0, 0.0, 1.0, 1.0) })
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

/// A world whose page asks to be woken at `due` (a time of its clock, as the bridge writes it), however often asked;
/// the number of pumps counted.
#[derive(Clone)]
struct Asks {
    due: String,
    pumps: Rc<RefCell<u32>>,
}

impl JsWorld for Asks {
    fn call(&mut self, name: &str, _: &str) -> Result<String, String> {
        Ok(match name {
            "__lily_next" => self.due.clone(),
            "__lily_pump" => {
                *self.pumps.borrow_mut() += 1;
                self.due.clone()
            }
            "__lily_mutations" => "[]".into(),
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

/// What a page asks, as the bridge of a page with these delays could write it: `setTimeout(f, d)` at the clock 0 is due
/// at `d` (an old bridge kept 1e300 as it was; NaN and the infinities as JavaScript writes them).
const HOSTILE: [&str; 10] = [
    "1e+300",
    "1e300",
    "Infinity",
    "inf",
    "NaN",
    "-1",
    "-Infinity",
    "1.7976931348623157e+308",
    "9007199254740992",
    "2147483648",
];

fn site(name: &str, page: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("lilyframe-host-times-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), page).unwrap();
    dir
}

fn draw(view: &mut lilyframe_host::view::View) {
    let mut list = DrawList::new();
    view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
}

/// The longest a wake may be from now: HTML's longest delay, and a little for the time the test takes.
fn bounded(wake: Instant, asked: &str) {
    let ahead = wake.saturating_duration_since(Instant::now());
    assert!(ahead <= Duration::from_millis(MAX_TIMER_DELAY_MS as u64 + 1), "{asked}: woken {ahead:?} from now");
}

#[test]
fn the_host_keeps_a_time_of_its_clock_whatever_the_page_asks() {
    for now in [0.0, 17.0, 1.0e6] {
        assert_eq!(due_time("", now), None, "nothing asked");
        assert_eq!(due_time("soon", now), None, "no number");
        assert_eq!(due_time("25", now), Some(25.0));
        assert_eq!(due_time(" 25.5 ", now), Some(25.5));
        assert_eq!(due_time("NaN", now), Some(now), "NaN: now");
        assert_eq!(due_time("-1", now), Some(0.0), "the past: due at once");
        assert_eq!(due_time("-Infinity", now), Some(0.0));
        for far in ["1e300", "1e+300", "Infinity", "inf", "1.7976931348623157e+308", "9007199254740992"] {
            assert_eq!(due_time(far, now), Some(now + MAX_TIMER_DELAY_MS), "{far} at {now}");
        }
    }
    // A clock of its own that went wrong is no reason to panic either.
    assert_eq!(due_time("1e300", f64::NAN), Some(MAX_TIMER_DELAY_MS));
    assert_eq!(due_time("1e300", f64::INFINITY), Some(MAX_TIMER_DELAY_MS));
    let origin = Instant::now();
    for ms in [f64::NAN, -1.0, f64::NEG_INFINITY, 0.0] {
        assert_eq!(instant_after(origin, ms), Some(origin), "{ms}");
    }
    assert_eq!(instant_after(origin, 1500.0), origin.checked_add(Duration::from_millis(1500)));
    // No time holds these: none, and no panic.
    for ms in [f64::INFINITY, 1.0e300, f64::MAX] {
        assert_eq!(instant_after(origin, ms), None, "{ms}");
    }
}

#[test]
fn a_page_asking_for_any_time_is_woken_within_htmls_longest_delay() {
    let dir = site("page", "<!doctype html><html><body><p>p</p><script>setTimeout(function () {}, 1e300)</script></body></html>");
    for asked in HOSTILE {
        let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
        draw(&mut opened.view);
        let dom = opened.dom.take().unwrap();
        let mut world = Asks { due: asked.into(), pumps: Rc::default() };
        let mut scripts = Scripts::start_with(&mut world, &mut opened.view, &dom, &[], (400.0, 300.0), opened.live.take());
        for _ in 0..3 {
            let wake = scripts.next_wake().unwrap_or_else(|| panic!("{asked}: a time was asked, the host has none"));
            bounded(wake, asked);
            let _ = scripts.wakes_within(Duration::from_secs(1));
            scripts.frame(&mut world, &mut opened.view);
            draw(&mut opened.view);
        }
        // Due at once (NaN, the past): pumped at each frame; far: not before its time.
        let at_once = matches!(asked, "NaN" | "-1" | "-Infinity");
        assert_eq!(*world.pumps.borrow() > 0, at_once, "{asked}: pumped {} times", world.pumps.borrow());
        if at_once {
            assert!(scripts.next_wake().unwrap() <= Instant::now(), "{asked}: due at once");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_iframe_asking_for_any_time_wakes_its_page_within_htmls_longest_delay() {
    let page = "<!doctype html><html><body><p>p</p>\
        <iframe srcdoc=\"<p>f</p><script>setTimeout(function () {}, 1e300)</script>\" style=\"width:200px;height:60px\"></iframe>\
        <iframe src=\"child.html\" style=\"width:200px;height:60px\"></iframe></body></html>";
    let dir = site("frames", page);
    std::fs::write(dir.join("child.html"), "<!doctype html><p>c</p><script>setTimeout(function () {}, Number.MAX_VALUE)</script>").unwrap();
    for asked in HOSTILE {
        let mut opened = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, Some(ViewOptions::default())).unwrap();
        let frames = Asks { due: asked.into(), pumps: Rc::default() };
        let started = Rc::new(RefCell::new(0u32));
        {
            let (frames, started) = (frames.clone(), started.clone());
            opened.view.worlds = Some(Rc::new(move || {
                *started.borrow_mut() += 1;
                Some(Box::new(frames.clone()) as Box<dyn JsWorld>)
            }));
        }
        opened.view.frame_site = Some(lilyframe_host::frames::FrameSite { root: dir.to_string_lossy().into_owned(), directory: dir.to_string_lossy().into_owned() });
        for _ in 0..3 {
            draw(&mut opened.view);
            // What lfh_view_animating and FrogLight's loop ask of the page: its frames' timers among its wakes.
            if let Some(wake) = opened.view.wake_at() {
                bounded(wake, asked);
            }
            let _ = opened.view.animating();
            let _ = opened.view.frame_timers_due_within(Duration::from_secs(1));
        }
        assert_eq!(*started.borrow(), 2, "{asked}: both iframes run their scripts");
        assert!(opened.view.wake_at().is_some(), "{asked}: the iframes' timers wake the page");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
