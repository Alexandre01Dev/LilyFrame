//! Rounded corners as Edge draws them (VsCompiled's floating cards, the diagnosis of 2026-11-25): each corner its own
//! radius (`border-radius: 8px 0 0 8px` keeps its right corners square) for the background, the border and the outline,
//! and a box with `overflow: hidden` clipping what it holds to its rounded corners (what reaches a corner through a mask,
//! the rest as it is). Laid out by the real core; needs Windows' fonts (skipped elsewhere).

use lilyframe_host::draw::{DrawList, Item, ItemKind, Rect, Shape};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture, View};

struct FakeHost;

/// A host whose renderer draws shapes (the engine's UI shader mode 11).
struct ShapesHost;

impl Textures for ShapesHost {
    fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        1
    }
}

impl Host for ShapesHost {
    fn glyph(&mut self, a: &str, b: f32, c: u32) -> Option<Glyph> {
        FakeHost.glyph(a, b, c)
    }
    fn round_shapes(&self) -> bool {
        true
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

impl Textures for FakeHost {
    fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        1
    }
}

impl Host for FakeHost {
    fn glyph(&mut self, _: &str, _: f32, codepoint: u32) -> Option<Glyph> {
        (codepoint != ' ' as u32).then_some(Glyph { texture: 7, width: 6.0, height: 9.0, bearing_x: 0.0, bearing_y: 9.0, uv: Rect::new(0.0, 0.0, 1.0, 1.0) })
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

fn fonts() -> bool {
    std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists()
}

/// The page's first frame at 680 by 230.
fn draw(name: &str, page: &str) -> DrawList {
    draw_with(name, page, &mut FakeHost)
}

fn draw_with(name: &str, page: &str, host: &mut dyn Host) -> DrawList {
    let dir = std::env::temp_dir().join(format!("lilyframe-host-corners-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), page).unwrap();
    let mut view: View = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 680.0, 230.0, None).unwrap().view;
    let mut list = DrawList::new();
    view.frame(host, &mut list, Rect::new(0.0, 0.0, 680.0, 230.0), 1.0).expect("a frame");
    let _ = std::fs::remove_dir_all(&dir);
    list
}

#[test]
fn a_renderer_that_draws_shapes_gets_each_rounded_box_as_one() {
    if !fonts() {
        return;
    }
    let list = draw_with(
        "shapes",
        r#"<!doctype html><style>body{margin:0;background:#fff}.b{position:absolute;top:10px;width:120px;height:70px;box-sizing:border-box}</style>
<div class="b" style="left:10px;border:2px solid #555;border-radius:0 16px 16px 0"></div>
<div class="b" style="left:140px;border:0;background:#93c5fd;border-radius:0 16px 16px 0"></div>
<div class="b" style="left:270px;border-style:solid;border-width:2px 10px 18px 4px;border-color:#555;border-radius:24px 6px 40px 12px"></div>
<div class="b" style="left:400px;border:8px solid;border-color:#e11d48 #3b82f6 #e11d48 #3b82f6;border-radius:30px"></div>
<div class="b" style="left:530px;border:6px dashed #555;border-radius:20px"></div>"#,
        &mut ShapesHost,
    );
    let shapes: Vec<(&lilyframe_host::draw::Item, lilyframe_host::draw::Shape)> = list
        .items
        .iter()
        .filter(|i| i.kind == ItemKind::Shape)
        .map(|i| (i, list.shapes[i.texture as usize - 1]))
        .collect();
    let at = |x: f32| shapes.iter().filter(move |(i, _)| (i.rect.x - x).abs() < 0.5).collect::<Vec<_>>();
    // The ring on the right only, one shape, nothing clipped.
    let ring = at(10.0);
    assert_eq!(ring.len(), 1);
    assert_eq!((ring[0].1.rx, ring[0].1.widths, ring[0].0.thickness), ([0.0, 16.0, 16.0, 0.0], [2.0; 4], 0.0));
    // The background: one shape, filled.
    let fill = at(140.0);
    assert_eq!((fill.len(), fill[0].1.widths, fill[0].0.rgba), (1, [0.0; 4], 0x93C5_FDFF));
    // Widths of their own (top, right, bottom, left) and corners of their own: one shape.
    let widths = at(270.0);
    assert_eq!((widths.len(), widths[0].1.widths, widths[0].1.rx), (1, [2.0, 10.0, 18.0, 4.0], [24.0, 6.0, 40.0, 12.0]));
    // Two colours: a shape each, its sides (red top and bottom: 1 | 4; blue right and left: 2 | 8).
    let colours = at(400.0);
    let mut masks: Vec<(u32, u32)> = colours.iter().map(|(i, _)| (i.rgba, i.thickness as u32)).collect();
    masks.sort();
    assert_eq!(masks, vec![(0x3B82_F6FF, 2 | 8), (0xE11D_48FF, 1 | 4)]);
    // Dashes: one shape too, each side's line dashed (two bits a side from bit 4), its corners' lengths along the centre
    // line measured (a 20 px corner less half the 6 px width: a quarter of a 17 px circle by Skia's chords).
    let dashed = at(530.0);
    assert_eq!(dashed.len(), 1);
    assert_eq!(dashed[0].0.thickness as u32, 0b0101_0101 << 4);
    let arc = dashed[0].1.arcs[0];
    assert!(arc > 25.0 && arc < 17.0 * std::f32::consts::FRAC_PI_2 + 1e-3, "{arc}");
    assert!(dashed[0].1.arcs.iter().all(|&a| a == arc));
    // No corner pieces through clips, no rasterized runs: every box one item a colour.
    assert!(list.items.iter().all(|i| i.clip < 0 || i.kind != ItemKind::Rect || i.rgba != 0x5555_55FF), "no corner pieces");
}

#[test]
fn a_thousand_large_dashed_circles_cost_a_frame_nothing_much_as_shapes() {
    if !fonts() {
        return;
    }
    // The check of N1-ter's E1: identical dashed circles of 2,000 px, which the rasterizer drew as millions of runs.
    let mut page = String::from("<!doctype html><style>body{margin:0}.c{position:absolute;left:0;top:0;width:2000px;height:2000px;box-sizing:border-box;border:3px dashed #555;border-radius:50%}</style>");
    for _ in 0..1000 {
        page.push_str("<div class=c></div>");
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-corners-circles-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), &page).unwrap();
    let mut view: View = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 680.0, 230.0, None).unwrap().view;
    let mut list = DrawList::new();
    view.frame(&mut ShapesHost, &mut list, Rect::new(0.0, 0.0, 680.0, 230.0), 1.0).expect("a frame");
    let mut times = Vec::new();
    for _ in 0..5 {
        list.clear();
        let start = std::time::Instant::now();
        view.frame(&mut ShapesHost, &mut list, Rect::new(0.0, 0.0, 680.0, 230.0), 1.0).expect("a frame");
        times.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    times.sort_by(f64::total_cmp);
    let shapes = list.items.iter().filter(|i| i.kind == ItemKind::Shape).count();
    eprintln!("1,000 dashed circles of 2,000 px: {} items, {shapes} shapes, frame {:.2} ms (median of 5)", list.items.len(), times[2]);
    assert_eq!(shapes, 1000);
    assert!(list.items.len() < 1100, "one item a circle, not runs: {}", list.items.len());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Whether an item covers a point's pixel as the UI shader draws it (its top corners rounded by `radius`, its bottom ones
/// by `bottom_radius`; a ring hollow), within its clip.
fn covers(list: &DrawList, item: &Item, x: f32, y: f32) -> bool {
    if item.clip >= 0 && !list.clips[item.clip as usize].contains(x, y) {
        return false;
    }
    let r = item.rect;
    if !(x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h) {
        return false;
    }
    let radius = if y < r.y + r.h / 2.0 { item.radius } else { item.bottom_radius }.min(r.w / 2.0).min(r.h / 2.0);
    let cx = if x < r.x + radius { r.x + radius } else if x > r.x + r.w - radius { r.x + r.w - radius } else { x };
    let cy = if y < r.y + radius { r.y + radius } else if y > r.y + r.h - radius { r.y + r.h - radius } else { y };
    let inside = (x - cx).hypot(y - cy) <= radius || radius <= 0.0;
    match item.kind {
        ItemKind::Rect => inside,
        ItemKind::Ring => {
            let t = item.thickness;
            inside && !(x >= r.x + t && x < r.x + r.w - t && y >= r.y + t && y < r.y + r.h - t && {
                let inner = (radius - t).max(0.0);
                let (ix, iy) = (r.x + t, r.y + t);
                let (iw, ih) = (r.w - 2.0 * t, r.h - 2.0 * t);
                let cx = if x < ix + inner { ix + inner } else if x > ix + iw - inner { ix + iw - inner } else { x };
                let cy = if y < iy + inner { iy + inner } else if y > iy + ih - inner { iy + ih - inner } else { y };
                (x - cx).hypot(y - cy) <= inner || inner <= 0.0
            })
        }
        _ => false,
    }
}

/// The colours drawn over a pixel's centre, in order (layer marks left out).
fn drawn_at(list: &DrawList, x: f32, y: f32) -> Vec<u32> {
    list.items.iter().filter(|i| covers(list, i, x + 0.5, y + 0.5)).map(|i| i.rgba).collect()
}

#[test]
fn each_corner_takes_its_own_radius() {
    if !fonts() {
        return;
    }
    // The diagnosis's page 5: a border rounded on the right only, one on the left only, a background on the right only.
    let list = draw(
        "mixed",
        r#"<!doctype html><style>body{margin:0;background:#fff}.b{position:absolute;width:120px;height:70px;box-sizing:border-box;border:2px solid #555}</style>
<div class="b" style="left:10px;top:10px;border-radius:0 16px 16px 0"></div>
<div class="b" style="left:140px;top:10px;border-radius:16px 0 0 16px"></div>
<div class="b" style="left:270px;top:10px;border:0;background:#93c5fd;border-radius:0 16px 16px 0"></div>"#,
    );
    let ring = 0x5555_55FF;
    // Square corners keep their pixel; rounded ones leave it out.
    assert!(drawn_at(&list, 10.0, 10.0).contains(&ring), "the first box's top-left corner is square");
    assert!(!drawn_at(&list, 129.0, 10.0).contains(&ring), "its top-right one is rounded");
    assert!(drawn_at(&list, 10.0, 79.0).contains(&ring), "its bottom-left one is square");
    assert!(!drawn_at(&list, 140.0, 10.0).contains(&ring), "the second box's top-left corner is rounded");
    assert!(drawn_at(&list, 259.0, 10.0).contains(&ring), "its top-right one is square");
    assert!(drawn_at(&list, 259.0, 79.0).contains(&ring), "its bottom-right one is square");
    let fill = 0x93C5_FDFF;
    assert!(drawn_at(&list, 270.0, 10.0).contains(&fill) && drawn_at(&list, 270.0, 79.0).contains(&fill), "the background's left corners are square");
    assert!(!drawn_at(&list, 389.0, 10.0).contains(&fill) && !drawn_at(&list, 389.0, 79.0).contains(&fill), "its right ones are rounded");
    // Nothing is drawn twice: each pixel of each box's ring or background once.
    for (x, y) in [(10.0, 40.0), (60.0, 10.0), (128.0, 40.0), (200.0, 78.0), (271.0, 40.0), (330.0, 40.0), (388.0, 40.0)] {
        let n = drawn_at(&list, x, y).iter().filter(|&&c| c == ring || c == fill).count();
        assert_eq!(n, 1, "({x}, {y}) drawn {n} times");
    }
}

#[test]
fn a_box_clips_what_it_holds_to_its_rounded_corners() {
    if !fonts() {
        return;
    }
    // The diagnosis's page 2: a title band and a footer (positioned) in a card with overflow: hidden and rounded corners.
    let list = draw(
        "clip",
        r#"<!doctype html><style>body{margin:0;background:#f8f8fa;font:13px Arial}
.part{position:absolute;top:20px;left:20px;width:200px;height:120px;box-sizing:border-box;border:1px solid #999;border-radius:12px;overflow:hidden;background:#fff}
.title{height:32px;background:#3b82f6;color:#fff;padding-left:20px;line-height:32px}.foot{position:absolute;left:0;right:0;bottom:0;height:24px;background:#22c55e}
</style><div class="part"><div class="title">x</div><div class="foot"></div></div>"#,
    );
    // Each band is drawn in a mask layer (after its mask, before its end); the text in the middle is not in any layer.
    let at = |rgba: u32| list.items.iter().position(|i| i.rgba == rgba && i.kind == ItemKind::Rect).expect("drawn");
    let depth = |index: usize| {
        list.items[..index].iter().fold(0i32, |d, i| match i.kind {
            ItemKind::LayerBegin => d + 1,
            ItemKind::LayerEnd => d - 1,
            _ => d,
        })
    };
    let masked = |index: usize| list.items[..index].iter().rev().find(|i| i.kind != ItemKind::Rect).is_some_and(|i| i.kind == ItemKind::LayerBegin);
    for band in [0x3B82_F6FF, 0x22C5_5EFF] {
        let i = at(band);
        assert_eq!(depth(i), 2, "the band in its mask's isolated layer");
        assert!(masked(i));
        // Its mask: a rounded rectangle in white, the padding box's corners less the border (11 px).
        let mask = list.items[..i].iter().rev().find(|m| m.kind == ItemKind::Rect && m.rgba == 0xFFFF_FFFF).expect("its mask");
        assert_eq!((mask.rect, mask.radius, mask.bottom_radius), (Rect::new(21.0, 21.0, 198.0, 118.0), 11.0, 11.0));
    }
    let glyph = list.items.iter().position(|i| i.kind == ItemKind::Glyph).expect("the title's text");
    assert_eq!(depth(glyph), 0, "the text in the middle drawn as it is, subpixel, no layer");
    let opened = list.items.iter().filter(|i| i.kind == ItemKind::LayerBegin).count();
    assert_eq!(opened, list.items.iter().filter(|i| i.kind == ItemKind::LayerEnd).count(), "every layer closed");
}

#[test]
fn a_round_box_clips_by_its_percentages() {
    if !fonts() {
        return;
    }
    // border-radius: 50% (the core sees only pixels): an avatar's square picture cut round.
    let list = draw(
        "percent",
        r#"<!doctype html><style>body{margin:0}.a{position:absolute;left:10px;top:10px;width:64px;height:64px;border-radius:50%;overflow:hidden}
.a div{width:64px;height:64px;background:#e11d48}</style><div class="a"><div></div></div>"#,
    );
    let red = list.items.iter().position(|i| i.rgba == 0xE11D_48FF).expect("the picture");
    let mask = list.items[..red].iter().rev().find(|m| m.kind == ItemKind::Rect && m.rgba == 0xFFFF_FFFF).expect("a round mask");
    assert_eq!((mask.rect, mask.radius), (Rect::new(10.0, 10.0, 64.0, 64.0), 32.0));
}

#[test]
fn twenty_thousand_small_distinct_dotted_borders_stay_cheap_as_shapes() {
    if !fonts() {
        return;
    }
    // The check of N1-ter's E2: small dotted borders, each its own size and radius (the rasterizer: 285 to 470 ms a frame).
    let mut page = String::from("<!doctype html><style>body{margin:0}div{position:absolute;box-sizing:border-box;border:2px dotted #555}</style>");
    for k in 0..20_000 {
        page.push_str(&format!(
            "<div style='left:{}px;top:{}px;width:{}px;height:{}px;border-radius:{}px'></div>",
            (k % 100) * 7,
            (k / 100) % 40 * 6,
            12 + k % 17,
            10 + k % 13,
            1 + k % 9
        ));
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-corners-dots-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), &page).unwrap();
    let mut view: View = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 680.0, 230.0, None).unwrap().view;
    let mut list = DrawList::new();
    view.frame(&mut ShapesHost, &mut list, Rect::new(0.0, 0.0, 680.0, 230.0), 1.0).expect("a frame");
    let mut times = Vec::new();
    for _ in 0..5 {
        list.clear();
        let start = std::time::Instant::now();
        view.frame(&mut ShapesHost, &mut list, Rect::new(0.0, 0.0, 680.0, 230.0), 1.0).expect("a frame");
        times.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    times.sort_by(f64::total_cmp);
    let shapes = list.items.iter().filter(|i| i.kind == ItemKind::Shape).count();
    eprintln!("20,000 small dotted borders: {} items, {shapes} shapes, frame {:.2} ms (median of 5)", list.items.len(), times[2]);
    assert!(shapes > 1000, "{shapes}");
    assert!(list.items.iter().all(|i| i.kind != ItemKind::Rect || i.clip < 0), "no rasterized runs");
    if !cfg!(debug_assertions) {
        assert!(times[2] < 100.0, "{times:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A host whose renderer draws cut shapes too (mode 12: a fill less an ellipse, a texture through it).
struct CutShapesHost;

impl Textures for CutShapesHost {
    fn texture(&mut self, a: &str, w: u32, h: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        ShapesHost.texture(a, w, h, make)
    }
}

impl Host for CutShapesHost {
    fn glyph(&mut self, a: &str, b: f32, c: u32) -> Option<Glyph> {
        FakeHost.glyph(a, b, c)
    }
    fn round_shapes(&self) -> bool {
        true
    }
    fn cut_shapes(&self) -> bool {
        true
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

fn layer_begins(list: &DrawList) -> usize {
    list.items.iter().filter(|i| i.kind == ItemKind::LayerBegin).count()
}

fn cut_shapes(list: &DrawList) -> Vec<(Item, Shape)> {
    list.items
        .iter()
        .filter(|i| i.kind == ItemKind::Shape)
        .map(|i| (*i, list.shapes[i.texture as usize - 1]))
        .filter(|(_, s)| s.is_cut())
        .collect()
}

/// Two translucent rounded boxes, one with a blurred shadow, one with a sharp one (a spread ring): Chromium leaves the
/// box's own shape out of its shadow, so in each corner's square the shadow shows only outside the box's curve.
const SHADOWED: &str = "<!doctype html><style>body{margin:0}div{position:absolute;top:40px;width:120px;height:80px;border-radius:16px}\
.a{left:40px;background:rgba(255,255,255,.3);box-shadow:0 4px 12px rgba(0,0,0,.5)}\
.b{left:300px;box-shadow:0 0 0 4px rgba(0,0,255,.5)}</style><div class=a></div><div class=b></div>";

#[test]
fn a_translucent_boxs_shadow_stays_outside_its_curve() {
    if !fonts() {
        return;
    }
    // Without shapes: each corner's square through a mask, a white ring whose inside is the box's curve (its centre the
    // corner moved in by the radius, 16), the square's shadow multiplied by it.
    let list = draw("shadow-curve", SHADOWED);
    for (bx, by) in [(40.0, 40.0), (300.0, 40.0)] {
        for (x, y) in [(bx, by), (bx + 120.0 - 32.0, by), (bx + 120.0 - 32.0, by + 80.0 - 32.0), (bx, by + 80.0 - 32.0)] {
            let ring = list.items.iter().position(|i| {
                i.kind == ItemKind::Ring && i.rgba == 0xFFFF_FFFF && i.rect == Rect::new(x - 16.0, y - 16.0, 64.0, 64.0) && i.thickness == 16.0 && i.radius == 32.0
            });
            let ring = ring.unwrap_or_else(|| panic!("the mask of the corner at ({x}, {y}): {:?}", list.items));
            assert_eq!(list.items[ring - 1].kind, ItemKind::LayerBegin);
            assert_eq!(list.items[ring + 1].kind, ItemKind::LayerMask);
        }
    }
    // With cut shapes: no layer at all; each corner's square a shape (or a piece of one a slice of the texture) leaving
    // that corner's curve out.
    let list = draw_with("shadow-curve-cut", SHADOWED, &mut CutShapesHost);
    assert_eq!(layer_begins(&list), 0, "{:?}", list.items);
    let cuts = cut_shapes(&list);
    for (bx, image) in [(40.0, true), (300.0, false)] {
        for c in [[bx + 16.0, 56.0], [bx + 104.0, 56.0], [bx + 104.0, 104.0], [bx + 16.0, 104.0]] {
            let at: Vec<&(Item, Shape)> = cuts.iter().filter(|(_, s)| s.cut == [c[0], c[1], 16.0, 16.0]).collect();
            assert!(!at.is_empty(), "the corner about {c:?} left out: {cuts:?}");
            assert!(at.iter().all(|(_, s)| (s.image != 0) == image), "a blurred shadow's texture, a sharp one's colour: {at:?}");
        }
    }
    // The sharp shadow: its own rounded shape (the box grown by the spread, its radii too), drawn in each corner's
    // square only.
    let sharp: Vec<&(Item, Shape)> = cuts.iter().filter(|(_, s)| s.image == 0).collect();
    assert_eq!(sharp.len(), 4);
    for (item, s) in &sharp {
        assert_eq!((item.rect, s.rx), (Rect::new(296.0, 36.0, 128.0, 88.0), [20.0; 4]));
        assert_eq!((s.part.w, s.part.h), (16.0, 16.0));
    }
    // Nothing else of the blurred shadow reaches into a corner's square: outside the curve there (at 44, 44), only a cut
    // piece; the plain slices stay on the bands.
    let inside = |r: &Rect, x: f32, y: f32| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h;
    assert!(list.items.iter().all(|i| i.kind != ItemKind::Image || !inside(&i.rect, 44.0, 44.0)));
    assert!(cuts.iter().any(|(i, s)| s.image != 0 && inside(&i.rect, 44.0, 44.0)));
}

#[test]
fn five_thousand_translucent_shadowed_boxes_stay_within_the_frames_masks() {
    if !fonts() {
        return;
    }
    // The verification's E2: each corner of such a box's shadow made a mask of its own, past the frame's budget (5,000
    // boxes, 10,560 layers). Now at most the budget's (two layers a mask) without mode 12, none with it.
    let mut page = String::from("<!doctype html><style>body{margin:0}div{position:absolute;width:24px;height:16px;border-radius:6px;background:rgba(0,90,200,.2);box-shadow:0 1px 3px rgba(0,0,0,.4)}</style>");
    for i in 0..5000 {
        page.push_str(&format!("<div style=\"left:{}px;top:{}px\"></div>", (i * 37) % 640, (i * 17) % 200));
    }
    let bound = 2 * lilyframe_host::draw::MAX_ROUNDED_MASKS as usize;
    for (name, host) in [("plain", &mut FakeHost as &mut dyn Host), ("shapes", &mut ShapesHost)] {
        let list = draw_with(&format!("e2-{name}"), &page, host);
        assert!(layer_begins(&list) <= bound, "{name}: {} layers", layer_begins(&list));
        assert!(layer_begins(&list) > 0, "{name}: the first corners still masked");
    }
    let list = draw_with("e2-cut", &page, &mut CutShapesHost);
    assert_eq!(layer_begins(&list), 0);
    assert!(cut_shapes(&list).len() >= 4 * 5000, "every corner of every box: {}", cut_shapes(&list).len());
}

#[test]
fn unequal_solid_border_widths_round_as_one_shape_or_stay_square_bands() {
    if !fonts() {
        return;
    }
    let page = "<!doctype html><style>body{margin:0}div{position:absolute;left:20px;top:20px;width:200px;height:100px;box-sizing:border-box;\
border-style:solid;border-color:#123456;border-width:2px 4px 6px 8px;border-radius:12px}</style><div></div>";
    // With shapes: one, its four widths and its corners.
    let list = draw_with("unequal-shapes", page, &mut ShapesHost);
    let shapes: Vec<Shape> = list.items.iter().filter(|i| i.kind == ItemKind::Shape).map(|i| list.shapes[i.texture as usize - 1]).collect();
    assert_eq!(shapes.len(), 1, "{:?}", list.items);
    assert_eq!((shapes[0].widths, shapes[0].rx), ([2.0, 4.0, 6.0, 8.0], [12.0; 4]));
    // Without: the four bands it always was (square corners), not the ring rasterized without a budget (the
    // verification's E1: 14 s for a box of 4,000 px).
    let list = draw("unequal-plain", page);
    let border: Vec<Rect> = list.items.iter().filter(|i| i.rgba == 0x1234_56FF).map(|i| i.rect).collect();
    assert_eq!(
        border,
        [Rect::new(20.0, 20.0, 200.0, 2.0), Rect::new(20.0, 114.0, 200.0, 6.0), Rect::new(20.0, 22.0, 8.0, 92.0), Rect::new(216.0, 22.0, 4.0, 92.0)],
        "{:?}",
        list.items
    );
    assert!(list.items.iter().all(|i| i.kind != ItemKind::Image));
}

#[test]
fn a_border_shapes_radii_are_fitted_to_its_box() {
    if !fonts() {
        return;
    }
    // 150 and 10 on a side of 120: CSS scales every radius by 120 / 160 (Backgrounds 3 §5.5).
    let page = "<!doctype html><style>body{margin:0}div{position:absolute;left:20px;top:20px;width:200px;height:120px;box-sizing:border-box;\
border-style:solid;border-color:#123456;border-width:4px 6px;border-radius:150px 10px 10px 10px}</style><div></div>";
    let list = draw_with("fitted-border", page, &mut ShapesHost);
    let shapes: Vec<Shape> = list.items.iter().filter(|i| i.kind == ItemKind::Shape).map(|i| list.shapes[i.texture as usize - 1]).collect();
    assert_eq!(shapes.len(), 1, "{:?}", list.items);
    assert_eq!((shapes[0].rx, shapes[0].ry), ([112.5, 7.5, 7.5, 7.5], [112.5, 7.5, 7.5, 7.5]));
    assert_eq!(shapes[0].widths, [4.0, 6.0, 4.0, 6.0]);
}

#[test]
fn an_iframe_spends_half_of_its_pages_masks_at_most() {
    if !fonts() {
        return;
    }
    // A frame of a hundred rounded boxes that clip what reaches their corners (each a mask), then the page's own such box
    // drawn after it (positioned): the frame is lent half the masks left, the page's box keeps one (the verification's
    // weak point: a frame could spend all of its page's).
    let cards: String = (0..100).map(|_| "<div><p></p></div>").collect();
    let page = format!(
        "<!doctype html><html><body style=\"margin: 0\"><iframe style=\"width: 300px; height: 200px; border: 0\" srcdoc=\"<style>body{{margin:0}}div{{display:inline-block;width:20px;height:20px;border-radius:6px;overflow:hidden}}p{{margin:0;width:20px;height:20px;background:#0a0}}</style>{cards}\"></iframe>\
<div style=\"position: absolute; left: 400px; top: 20px; width: 100px; height: 60px; border-radius: 12px; overflow: hidden\"><p style=\"margin: 0; width: 100px; height: 60px; background: #a00\"></p></div></body></html>"
    );
    let dir = std::env::temp_dir().join(format!("lilyframe-host-corners-iframe-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), &page).unwrap();
    let mut view: View = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 680.0, 230.0, None).unwrap().view;
    let site = dir.to_string_lossy().into_owned();
    view.frame_site = Some(lilyframe_host::frames::FrameSite { root: site.clone(), directory: site });
    let mut list = DrawList::new();
    let (mut most, mut page_masked) = (0, false);
    for _ in 0..6 {
        list.clear();
        view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 680.0, 230.0), 1.0).expect("a frame");
        let masks: Vec<usize> = list.items.iter().enumerate().filter(|(_, i)| i.kind == ItemKind::LayerMask).map(|(k, _)| k).collect();
        // A mask's white rounded rectangle just before its LayerMask: the frame's cards (left of 300) or the page's box.
        let frame_masks = masks.iter().filter(|&&k| list.items[k - 1].rect.x < 300.0).count();
        most = most.max(frame_masks);
        page_masked |= masks.iter().any(|&k| list.items[k - 1].rect == Rect::new(400.0, 20.0, 100.0, 60.0) && list.items[k - 1].rgba == 0xFFFF_FFFF);
    }
    assert_eq!(most, lilyframe_host::draw::MAX_ROUNDED_MASKS as usize / 2, "the frame drew its half");
    assert!(page_masked, "the page's own rounded box still masked after the frame");
    let _ = std::fs::remove_dir_all(&dir);
}
