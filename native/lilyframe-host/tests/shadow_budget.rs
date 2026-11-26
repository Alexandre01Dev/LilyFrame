//! box-shadow within a frame's blur budget (audit of 2026-11-25, the check of shadow-negative-blur): a shadow of the
//! largest blur (1,064 px) cost 250 to 280 ms each different one, with no budget a frame, so that twenty boxes of
//! ordinary CSS stopped the host for 5 s. Now a frame spends at most `BLUR_WORK_PER_FRAME` kernel taps on new
//! textures, draws the others from stand-ins and asks for another frame; a texture alone over the budget is made at a
//! lower density. Through the real compiler, core and view; needs Windows' fonts (skipped elsewhere). Timed in release.

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture, View};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Keeps a texture a key, as the hosts do, and counts the shadow textures made.
#[derive(Default)]
struct FakeHost {
    textures: HashMap<String, u32>,
    made: usize,
}

impl Textures for FakeHost {
    fn texture(&mut self, key: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        if let Some(&t) = self.textures.get(key) {
            return t;
        }
        make();
        self.made += usize::from(key.starts_with("box-shadow"));
        let t = 100 + self.textures.len() as u32;
        self.textures.insert(key.to_string(), t);
        t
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

fn open(page: &str, name: &str) -> Option<View> {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return None;
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-shadow-budget-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), page).unwrap();
    Some(lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 1200.0, 900.0, None).unwrap().view)
}

/// Frames until the page has every shadow's texture (no frame asked for); each frame's time, and the host.
fn frames_until_complete(view: &mut View, limit: usize) -> (Vec<Duration>, FakeHost, bool) {
    let mut host = FakeHost::default();
    let mut times = Vec::new();
    let mut list = DrawList::new();
    for _ in 0..limit {
        list.clear();
        let started = Instant::now();
        view.frame(&mut host, &mut list, Rect::new(0.0, 0.0, 1200.0, 900.0), 1.0).expect("a frame");
        times.push(started.elapsed());
        if !view.animating() {
            return (times, host, true);
        }
    }
    (times, host, false)
}

/// `frames_until_complete` on the page opened afresh, up to three times, as long as an attempt's frames do not `fit`
/// (their times also measure the machine's load, other tests' included: the budget bounds the work, which every attempt
/// does alike): the first attempt that fits, else the one whose longest frame was the shortest.
fn best_of_three(page: &str, name: &str, limit: usize, fit: impl Fn(&[Duration]) -> bool) -> Option<(View, Vec<Duration>, FakeHost, bool)> {
    let mut best: Option<(View, Vec<Duration>, FakeHost, bool)> = None;
    let longest = |times: &[Duration]| times.iter().max().copied().unwrap_or_default();
    for attempt in 0..3 {
        let mut view = open(page, &format!("{name}-{attempt}"))?;
        let (times, host, complete) = frames_until_complete(&mut view, limit);
        let fits = fit(&times);
        if best.as_ref().is_none_or(|b| fits || longest(&times) < longest(&b.1)) {
            best = Some((view, times, host, complete));
        }
        if fits {
            break;
        }
    }
    best
}

/// Each frame within 100 ms (in release; a debug build is not timed).
fn each_within_100_ms(times: &[Duration]) -> bool {
    cfg!(debug_assertions) || times.iter().all(|t| t.as_millis() < 100)
}

fn report(label: &str, times: &[Duration], host: &FakeHost) {
    let total: Duration = times.iter().sum();
    let longest = times.iter().max().copied().unwrap_or_default();
    eprintln!("{label}: {} frames, the longest {longest:?}, all {total:?}, {} shadow textures", times.len(), host.made);
}

#[test]
fn twenty_shadows_of_the_largest_blur_take_a_bounded_time_a_frame() {
    // Twenty boxes of different sizes, each with the largest blur CSS keeps (Skia's deviation of 532 px).
    let boxes: String = (0..20)
        .map(|k| format!(r#"<div style="display: inline-block; margin: 4px; width: {}px; height: {}px; box-shadow: 0 0 1064px black"></div>"#, 10 + k, 12 + k))
        .collect();
    let page = format!(r#"<!doctype html><html><body style="margin: 0">{boxes}</body></html>"#);
    let fit = |times: &[Duration]| each_within_100_ms(times) && (cfg!(debug_assertions) || times.iter().sum::<Duration>().as_millis() < 3_000);
    let Some((_, times, host, complete)) = best_of_three(&page, "largest", 200, fit) else { return };
    report("20 shadows blurred 1,064 px", &times, &host);
    assert!(complete, "every shadow's texture made within 200 frames");
    // Each texture made once (the host keeps them by key), and a stand-in for each shadow that waited.
    assert!((20..=40).contains(&host.made), "{} shadow textures", host.made);
    if !cfg!(debug_assertions) {
        assert!(times.iter().all(|t| t.as_millis() < 100), "{times:?}");
        assert!(times.iter().sum::<Duration>().as_millis() < 3_000, "{times:?}");
    }
}

#[test]
fn a_thousand_different_shadows_complete_over_frames_each_within_its_budget() {
    // A thousand boxes, each a shadow of its own (twenty-five blurs and forty heights).
    let boxes: String = (0..1000)
        .map(|k| {
            format!(
                r#"<div style="display: inline-block; margin: 2px; width: 30px; height: {}px; box-shadow: 0 2px {}px rgba(0, 0, 0, .4)"></div>"#,
                8 + k / 25,
                1 + k % 25
            )
        })
        .collect();
    let page = format!(r#"<!doctype html><html><body style="margin: 0">{boxes}</body></html>"#);
    let Some((mut view, times, host, complete)) = best_of_three(&page, "thousand", 400, each_within_100_ms) else { return };
    report("1,000 different shadows", &times, &host);
    assert!(complete, "every shadow's texture made within 400 frames");
    assert!(times.len() > 1, "more than a frame's budget: made over several frames");
    if !cfg!(debug_assertions) {
        assert!(times.iter().all(|t| t.as_millis() < 100), "{times:?}");
    }
    // Complete: the next frame makes nothing and asks for nothing.
    let mut more = FakeHost { textures: host.textures.clone(), made: 0 };
    let mut list = DrawList::new();
    view.frame(&mut more, &mut list, Rect::new(0.0, 0.0, 1200.0, 900.0), 1.0).unwrap();
    assert_eq!(more.made, 0);
    assert!(!view.animating());
}

#[test]
fn twenty_large_inset_shadows_are_made_over_frames_too() {
    // Inset shadows of a large blur in boxes of different sizes: more than a frame's budget together.
    let boxes: String = (0..20)
        .map(|k| format!(r#"<div style="display: inline-block; margin: 4px; width: {}px; height: {}px; box-shadow: inset 0 0 400px 20px black"></div>"#, 200 + k, 150 + k))
        .collect();
    let page = format!(r#"<!doctype html><html><body style="margin: 0">{boxes}</body></html>"#);
    let Some((_, times, host, complete)) = best_of_three(&page, "inset", 200, each_within_100_ms) else { return };
    report("20 inset shadows blurred 400 px", &times, &host);
    assert!(complete, "every inset shadow's texture made within 200 frames");
    assert!(times.len() > 1, "more than a frame's budget: made over several frames");
    assert!(host.made >= 20, "{}", host.made);
    if !cfg!(debug_assertions) {
        assert!(times.iter().all(|t| t.as_millis() < 100), "{times:?}");
    }
}
