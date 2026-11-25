//! Outlines drawn where Chromium paints them (document ABI 43): the compiler sets the box's paint flag, the core's display
//! list gives an outline command after the in-flow boxes of its stacking context and before its positioned boxes, and
//! the view draws the ring there, once, no longer over everything at the end. Laid out by the real core; needs Windows'
//! fonts (skipped elsewhere).

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture, View};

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

const BLUE: u32 = 0x0000FFFF;
const RED: u32 = 0xFF0000FF;
const GREEN: u32 = 0x00FF00FF;

fn open(page: &str, name: &str) -> Option<View> {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return None;
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-outlines-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), page).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    Some(lilyframe_host::open_site(&folder, "index.html", 800.0, 600.0, None).unwrap().view)
}

fn draw(view: &mut View) -> DrawList {
    let mut list = DrawList::new();
    view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 800.0, 600.0), 1.0).expect("a frame");
    list
}

fn indices(list: &DrawList, rgba: u32) -> Vec<usize> {
    list.items.iter().enumerate().filter(|(_, i)| i.rgba == rgba).map(|(k, _)| k).collect()
}

#[test]
fn an_in_flow_outline_is_drawn_under_a_positioned_box_after_it() {
    // #a's blue ring, then #p (relative, z-index auto) drawn over it: Chromium paints the in-flow outlines of a stacking
    // context before its positioned boxes.
    const PAGE: &str = r#"<!doctype html><html><body style="margin: 20px">
<div id="a" style="outline: 4px solid rgb(0, 0, 255); width: 100px; height: 50px; background: rgb(0, 255, 0)"></div>
<div id="p" style="position: relative; top: -30px; width: 100px; height: 50px; background: rgb(255, 0, 0)"></div>
</body></html>"#;
    let Some(mut view) = open(PAGE, "order") else { return };
    let a = view.page.nodes.iter().position(|n| n.name.as_deref() == Some("a")).unwrap();
    assert_eq!(view.page.nodes[a].style.u32_at(684), 1, "the outline's paint flag");
    let list = draw(&mut view);
    let (blue, red, green) = (indices(&list, BLUE), indices(&list, RED), indices(&list, GREEN));
    assert!(!blue.is_empty() && !red.is_empty() && !green.is_empty(), "{blue:?} {red:?} {green:?}");
    assert!(green[0] < blue[0], "the box, then its ring");
    assert!(*blue.last().unwrap() < red[0], "the ring under the positioned box: {blue:?} {red:?}");
    // The ring once: 4 px around a 100 by 50 box from (16, 16).
    let ring = blue.iter().map(|&k| list.items[k].rect).fold(None::<Rect>, |u, r| {
        Some(match u {
            None => r,
            Some(u) => {
                let (x, y) = (u.x.min(r.x), u.y.min(r.y));
                Rect::new(x, y, (u.x + u.w).max(r.x + r.w) - x, (u.y + u.h).max(r.y + r.h) - y)
            }
        })
    });
    assert_eq!(ring, Some(Rect::new(16.0, 16.0, 108.0, 58.0)));
    let again = draw(&mut view);
    assert_eq!(indices(&again, BLUE).len(), blue.len(), "drawn once a frame");
}

#[test]
fn an_outline_scrolls_with_its_box_and_is_clipped_by_its_ancestor() {
    // An outlined box in a box that scrolls: its ring where the box is drawn, under the scroller's clip.
    const PAGE: &str = r#"<!doctype html><html><body style="margin: 0">
<div id="s" style="width: 200px; height: 100px; overflow: hidden"><div style="height: 30px"></div>
<div id="o" style="outline: 2px solid rgb(0, 0, 255); width: 50px; height: 20px"></div><div style="height: 400px"></div></div>
</body></html>"#;
    let Some(mut view) = open(PAGE, "clip") else { return };
    let list = draw(&mut view);
    let blue = indices(&list, BLUE);
    assert!(!blue.is_empty());
    let top = blue.iter().map(|&k| list.items[k].rect.y).fold(f32::MAX, f32::min);
    assert_eq!(top, 28.0);
    // Inside the scroller's clip (its padding box, 200 by 100).
    for &k in &blue {
        let clip = list.items[k].clip;
        assert!(clip >= 0, "clipped by its ancestor");
        let r = list.clips[clip as usize];
        assert!(r.w <= 200.0 && r.h <= 100.0, "{r:?}");
    }
}

#[test]
fn a_dotted_or_dashed_outline_far_out_draws_a_bounded_number_of_rectangles() {
    // Security audit E1 (2026-11-25): a dotted outline offset by 1e6 px drew 4 million rectangles a frame (227 ms), 1e8
    // would have drawn 400 million. Its dashes are drawn where they reach the window; transformed, at most 8,192 a side.
    for (style, offset, transform) in [
        ("dotted", "100000px", "none"),
        ("dotted", "1000000px", "none"),
        ("dashed", "100000000px", "none"),
        ("dotted", "1000000000px", "none"),
        ("dotted", "1e12px", "none"),
        ("dashed", "1000000px", "rotate(1deg)"),
        ("dotted", "100000000px", "scale(0.5)"),
    ] {
        let page = format!(
            r#"<!doctype html><html><body style="margin: 50px">
<div style="outline: 1px {style} rgb(0, 0, 255); outline-offset: {offset}; transform: {transform}; width: 100px; height: 50px"></div>
<div style="outline: 1px {style} rgb(0, 0, 255); outline-offset: 10px; width: 100px; height: 50px; margin-top: 40px"></div>
</body></html>"#
        );
        let Some(mut view) = open(&page, "far") else { return };
        let started = std::time::Instant::now();
        let list = draw(&mut view);
        let took = started.elapsed();
        let blue = indices(&list, BLUE).len();
        // The near outline's dashes (about 80) or dots (about 200) always; the far one's few, or 4 sides of at most 8,192.
        assert!(blue >= 50, "{style} {offset} {transform}: {blue}");
        assert!(list.items.len() < 50_000, "{style} {offset} {transform}: {} rectangles", list.items.len());
        assert!(took.as_millis() < 500, "{style} {offset} {transform}: {took:?}");
        eprintln!("{style} {offset} {transform}: {} rectangles, {blue} blue, {took:?}", list.items.len());
    }
}

#[test]
fn a_dotted_border_on_a_box_taller_than_the_window_draws_what_shows() {
    // The same amplification on a border (the core bounds a box to 1e9 px): a 1px dotted side 1e8 px tall is 50 million
    // dots, of which the window shows 300 or so.
    const PAGE: &str = r#"<!doctype html><html><body style="margin: 0">
<div style="border-left: 1px dotted rgb(0, 0, 255); border-top: 1px dotted rgb(0, 0, 255); height: 100000000px; width: 300px"></div>
</body></html>"#;
    let Some(mut view) = open(PAGE, "tall") else { return };
    let started = std::time::Instant::now();
    let list = draw(&mut view);
    let took = started.elapsed();
    let blue = indices(&list, BLUE);
    assert!(blue.len() > 300 && blue.len() < 1_000, "{} dots", blue.len());
    // The top's dots from x 0, one in two pixels, as the whole pattern has them.
    let top: Vec<f32> = blue.iter().map(|&k| list.items[k].rect).filter(|r| r.y == 0.0 && r.h == 1.0 && r.w == 1.0).map(|r| r.x).collect();
    assert!(top.len() >= 100 && top.iter().all(|x| x.fract() == 0.0), "{top:?}");
    assert!(took.as_millis() < 500, "{took:?}");
}

#[test]
fn an_outline_far_out_draws_what_reaches_the_window() {
    // Security audit F3: drawn whole (without the window), a dotted outline offset by 1e6 px is 4 x 8,192 dots, under any
    // bound of a frame; drawn where it shows, none of them. The near one's 200 or so always.
    let page = r#"<!doctype html><html><body style="margin: 50px">
<div style="outline: 1px dotted rgb(0, 0, 255); outline-offset: 1000000px; width: 100px; height: 50px"></div>
<div style="outline: 1px dotted rgb(0, 0, 255); outline-offset: 10px; width: 100px; height: 50px; margin-top: 40px"></div>
</body></html>"#;
    let Some(mut view) = open(page, "far-view") else { return };
    let list = draw(&mut view);
    let blue = indices(&list, BLUE).len();
    assert!((100..1_000).contains(&blue), "{blue}");
}

#[test]
fn a_frame_of_many_outlines_draws_a_bounded_number_of_dashes() {
    // Security audit N2: 4,800 outlines 1e-30 px wide drew 157 million dots a frame (12 to 14 s), 1,000 far ones under a
    // rotation 32.8 million (2 s). A width under a pixel is a pixel; a frame draws at most DASHES_PER_FRAME dashes.
    let thin: String = (0..5000).map(|_| r#"<div style="display: inline-block; width: 10px; height: 10px; margin: 2px; outline: 1e-30px dotted rgb(0, 0, 255)"></div>"#).collect();
    let far: String = (0..1000).map(|_| r#"<div style="width: 10px; height: 10px; outline: 1px dotted rgb(0, 0, 255); outline-offset: 1000000000px"></div>"#).collect();
    for (label, body) in [("thin", thin), ("far, rotated", format!(r#"<div style="transform: rotate(1deg)">{far}</div>"#))] {
        let page = format!(r#"<!doctype html><html><body style="margin: 0">{body}</body></html>"#);
        let Some(mut view) = open(&page, "many-outlines") else { return };
        let started = std::time::Instant::now();
        let list = draw(&mut view);
        let took = started.elapsed();
        eprintln!("{label}: {} rectangles, {took:?}", list.items.len());
        assert!(list.items.len() < 500_000, "{label}: {}", list.items.len());
        assert!(took.as_millis() < 2_000, "{label}: {took:?}");
    }
}

#[test]
fn a_frame_spends_half_of_its_pages_dashes_at_most() {
    // The short check of N2: an iframe of 1,000 far outlines under a rotation spent the whole frame's budget, and its
    // page's dashed border, drawn after it, came out in four solid bands. It may spend half of what is left.
    let far: String = (0..1000).map(|_| r#"<div style='width: 10px; height: 10px; outline: 1px dotted rgb(0, 0, 255); outline-offset: 1000000000px'></div>"#).collect();
    let page = format!(
        r#"<!doctype html><html><body style="margin: 0"><iframe style="width: 300px; height: 200px; border: 0" srcdoc="<div style='transform: rotate(1deg)'>{far}</div>"></iframe>
<div style="position: relative; width: 300px; height: 100px; border: 1px dashed rgb(255, 0, 0)"></div></body></html>"#
    );
    let Some(mut view) = open(&page, "frame-budget") else { return };
    // Its frames' pages are found where FrogLight finds them (a srcdoc needs none, but a site).
    let dir = std::env::temp_dir().to_string_lossy().into_owned();
    view.frame_site = Some(lilyframe_host::frames::FrameSite { root: dir.clone(), directory: dir });
    let mut most_blue = 0;
    let mut red = 0;
    for _ in 0..6 {
        let list = draw(&mut view);
        most_blue = most_blue.max(indices(&list, BLUE).len());
        red = indices(&list, RED).len();
    }
    // The frame's outlines drawn (as much as its half allows), the page's border still dashed.
    assert!(most_blue > 10_000, "the frame drew {most_blue}");
    assert!(red > 50, "the page's border: {red} pieces");
}
