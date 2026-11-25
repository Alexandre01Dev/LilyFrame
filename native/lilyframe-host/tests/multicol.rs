//! Multi-column containers as FrogLight shows them (document ABI 44): the compiler's MULTICOL record sent with
//! `LF_UI_EXTRA_MULTICOL`, the core's columns, and the rules between them drawn as one side of a border, where the core's
//! `PAINT_COLUMN_RULE` command puts them. Laid out by the real core; needs Windows' fonts (skipped elsewhere).

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture, View, ViewOptions};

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

fn open(page: &str, name: &str, width: f64) -> Option<View> {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return None;
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-multicol-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), page).unwrap();
    Some(lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", width, 600.0, Some(ViewOptions::default())).unwrap().view)
}

fn draw(view: &mut View, width: f32) -> DrawList {
    let mut list = DrawList::new();
    view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, width, 600.0), 1.0).expect("a frame");
    list
}

fn node(view: &View, id: &str) -> usize {
    view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"))
}

const PAGE: &str = r#"<!doctype html><html><body style="margin: 0">
<div id="m" style="columns: 2; column-gap: 20px; column-rule: 4px solid rgb(255, 0, 0); width: 420px">
<div id="a" style="height: 50px; background: rgb(0, 255, 0)"></div><div id="b" style="height: 50px; background: rgb(0, 0, 255)"></div>
</div></body></html>"#;

#[test]
fn a_container_lays_its_children_out_in_columns_and_its_rule_is_drawn_between_them() {
    let Some(mut view) = open(PAGE, "two", 800.0) else { return };
    let m = node(&view, "m");
    assert_eq!(view.page.nodes[m].multicol.map(|c| c.column_count), Some(2));
    let list = draw(&mut view, 800.0);
    let (a, b) = (view.doc.box_of(node(&view, "a")).unwrap(), view.doc.box_of(node(&view, "b")).unwrap());
    // Two columns of 200 (420 less the gap of 20, halved), side by side.
    assert_eq!((a.x, a.y, a.width), (0.0, 0.0, 200.0));
    assert_eq!((b.x, b.y, b.width), (220.0, 0.0, 200.0));
    // One rule in the middle of the gap: 4 px from 208 to 212, as tall as the columns.
    let red: Vec<Rect> = list.items.iter().filter(|i| i.rgba == 0xFF0000FF).map(|i| i.rect).collect();
    assert_eq!(red, vec![Rect::new(208.0, 0.0, 4.0, 50.0)]);
}

#[test]
fn a_rule_of_each_style_is_drawn_as_a_border_side_and_none_not_at_all() {
    for (style, items) in [("dashed", true), ("dotted", true), ("double", true), ("groove", true), ("ridge", true), ("inset", true), ("outset", true), ("none", false), ("hidden", false)] {
        let page = PAGE.replace("4px solid", &format!("6px {style}"));
        let Some(mut view) = open(&page, style, 800.0) else { return };
        let list = draw(&mut view, 800.0);
        // In the gap (207 to 213), whatever its colours (groove, ridge, inset and outset are shades of red).
        let in_gap = list.items.iter().filter(|i| i.rect.x >= 207.0 && i.rect.x + i.rect.w <= 213.0 && i.rect.h > 0.0 && i.rect.y < 50.0).count();
        assert_eq!(in_gap > 0, items, "{style}: {in_gap}");
    }
}

#[test]
fn a_width_that_changes_the_columns_patches_them() {
    // Two columns, one from 600 px down (a media query): the page restyled to the width gives the core its columns again.
    // (The count in a rule: the media query's must win over it, which an inline style would not let it.)
    let page = PAGE.replace("columns: 2; ", "").replace("<html><body", "<html><head><style>#m { columns: 2 } @media (max-width: 600px) { #m { columns: 1 } }</style></head><body");
    let Some(mut view) = open(&page, "resize", 800.0) else { return };
    draw(&mut view, 800.0);
    assert_eq!(view.doc.box_of(node(&view, "b")).unwrap().y, 0.0);
    draw(&mut view, 500.0);
    let m = node(&view, "m");
    assert_eq!(view.page.nodes[m].multicol.map(|c| c.column_count), Some(1));
    // One column: the second child under the first.
    assert_eq!(view.doc.box_of(node(&view, "b")).unwrap().y, 50.0);
}

#[test]
fn a_dotted_rule_as_tall_as_a_huge_container_draws_what_shows() {
    // Security audit E1: a rule is a border side as long as its columns, which the core lets be 1e9 px; a 1 px dotted one
    // 1e8 px tall was 50 million dots. Drawn where they reach the window.
    let page = PAGE.replace("4px solid", "2px dotted").replace("height: 50px; background: rgb(0, 255, 0)", "height: 100000000px; background: rgb(0, 255, 0)");
    let Some(mut view) = open(&page, "tall-rule", 800.0) else { return };
    let started = std::time::Instant::now();
    let list = draw(&mut view, 800.0);
    let took = started.elapsed();
    let red = list.items.iter().filter(|i| i.rgba == 0xFF0000FF).count();
    assert!(red > 50 && red < 1_000, "{red} dots");
    assert!(list.items.len() < 50_000 && took.as_millis() < 500, "{} rectangles, {took:?}", list.items.len());
}

#[test]
fn a_frame_of_many_rules_draws_a_bounded_number_of_dashes() {
    // Security audit N2: 2,000 dotted rules 0.01 px wide under rotate(1deg) drew 16.4 million dots a frame. Rounded to a
    // pixel by the compiler, and a frame draws at most DASHES_PER_FRAME dashes.
    let rules: String = (0..2000)
        .map(|_| r#"<div style="columns: 2; column-rule: 0.01px dotted rgb(255, 0, 0); width: 40px"><div style="height: 3000px"></div><div style="height: 3000px"></div></div>"#)
        .collect();
    let page = format!(r#"<!doctype html><html><body style="margin: 0"><div style="transform: rotate(1deg)">{rules}</div></body></html>"#);
    let Some(mut view) = open(&page, "many-rules", 800.0) else { return };
    let started = std::time::Instant::now();
    let list = draw(&mut view, 800.0);
    let took = started.elapsed();
    eprintln!("2,000 rules, rotated: {} rectangles, {took:?}", list.items.len());
    assert!(list.items.len() < 500_000 && took.as_millis() < 2_000, "{} rectangles, {took:?}", list.items.len());
}
