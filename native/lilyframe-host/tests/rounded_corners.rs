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
    // A frame of more rounded boxes than its half, that clip what reaches their corners (each a mask, all in sight), then the page's own such box
    // drawn after it (positioned): the frame is lent half the masks left, the page's box keeps one (the verification's
    // weak point: a frame could spend all of its page's).
    let cards: String = (0..200).map(|_| "<div><p></p></div>").collect();
    let page = format!(
        "<!doctype html><html><body style=\"margin: 0\"><iframe style=\"width: 300px; height: 200px; border: 0\" srcdoc=\"<style>body{{margin:0}}body{{font-size:0}}div{{display:inline-block;width:14px;height:14px;border-radius:4px;overflow:hidden}}p{{margin:0;width:14px;height:14px;background:#0a0}}</style>{cards}\"></iframe>\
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
    assert_eq!(most, (lilyframe_host::draw::MAX_SMALL_ROUNDED_MASKS + lilyframe_host::draw::MAX_ROUNDED_MASKS) as usize / 2, "the frame drew its half of the small ones, then of the others");
    assert!(page_masked, "the page's own rounded box still masked after the frame");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A view of `page` at 680 by 230, its folder (to remove).
fn open_page(name: &str, page: &str) -> (View, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("lilyframe-host-corners-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), page).unwrap();
    let view: View = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 680.0, 230.0, None).unwrap().view;
    (view, dir)
}

fn shapes_of(list: &DrawList) -> Vec<(Item, Shape)> {
    list.items.iter().filter(|i| i.kind == ItemKind::Shape).map(|i| (*i, list.shapes[i.texture as usize - 1])).collect()
}

/// A double, a groove and a ridge border of 6 px around corners of 12.
const LINES: &str = "<!doctype html><style>body{margin:0}div{position:absolute;top:20px;width:200px;height:100px;box-sizing:border-box;border-radius:12px}\
.d{left:20px;border:6px double #123456}.g{left:240px;border:6px groove #808080}.r{left:460px;border:6px ridge #808080}</style>\
<div class=d></div><div class=g></div><div class=r></div>";

#[test]
fn double_groove_and_ridge_borders_round_as_bands_of_shapes() {
    if !fonts() {
        return;
    }
    let list = draw_with("lines-shapes", LINES, &mut ShapesHost);
    let shapes = shapes_of(&list);
    // The double: its outer third and its inner third, two rings of 2 px (never one ring of 6: the step 2
    // verification's mutant T4), the inner one on the box inset by 4, its corners 12 less 4; all four sides, solid.
    let double: Vec<&(Item, Shape)> = shapes.iter().filter(|(i, _)| i.rgba == 0x1234_56FF).collect();
    assert_eq!(double.len(), 2, "{shapes:?}");
    assert_eq!((double[0].0.rect, double[0].1.rx, double[0].1.ry, double[0].1.widths), (Rect::new(20.0, 20.0, 200.0, 100.0), [12.0; 4], [12.0; 4], [2.0; 4]));
    assert_eq!((double[1].0.rect, double[1].1.rx, double[1].1.ry, double[1].1.widths), (Rect::new(24.0, 24.0, 192.0, 92.0), [8.0; 4], [8.0; 4], [2.0; 4]));
    assert!(double.iter().all(|(i, _)| i.thickness == 0.0));
    // The groove and the ridge: two halves of 3 px, the inner one on the box inset by 3, its corners 9; each half two
    // colours, the top and left sides' and the right and bottom sides', the inner half's the outer one's turned round.
    // The outer half reaches a pixel under the inner one (4 px wide, drawn first): no background between them round a
    // corner.
    let mut top_left = Vec::new();
    for left in [240.0, 460.0] {
        let line: Vec<&(Item, Shape)> = shapes.iter().filter(|(i, _)| i.rect.x >= left && i.rect.x < left + 10.0).collect();
        let (outer, inner): (Vec<&(Item, Shape)>, Vec<&(Item, Shape)>) = line.iter().partition(|(i, _)| i.rect.x == left);
        assert_eq!((outer.len(), inner.len()), (2, 2), "{line:?}");
        for (i, s) in &outer {
            assert_eq!((i.rect, s.rx, s.ry, s.widths), (Rect::new(left, 20.0, 200.0, 100.0), [12.0; 4], [12.0; 4], [4.0; 4]));
        }
        for (i, s) in &inner {
            assert_eq!((i.rect, s.rx, s.ry, s.widths), (Rect::new(left + 3.0, 23.0, 194.0, 94.0), [9.0; 4], [9.0; 4], [3.0; 4]));
        }
        let place = |wanted: &(Item, Shape)| shapes.iter().position(|s| s == wanted).unwrap();
        assert!(outer.iter().all(|o| inner.iter().all(|i| place(o) < place(i))), "the outer half under the inner one");
        let colour = |band: &[&(Item, Shape)], sides: u32| band.iter().find(|(i, _)| i.thickness as u32 == sides).map(|(i, _)| i.rgba);
        let (outer_first, outer_last) = (colour(&outer, 1 | 8), colour(&outer, 2 | 4));
        assert!(outer_first.is_some() && outer_last.is_some() && outer_first != outer_last, "{outer:?}");
        assert_eq!((colour(&inner, 1 | 8), colour(&inner, 2 | 4)), (outer_last, outer_first));
        top_left.push(outer_first);
    }
    assert_ne!(top_left[0], top_left[1], "a ridge is a groove turned inside out");
    // Nothing rasterized: the page is its shapes.
    assert!(list.items.iter().all(|i| i.kind != ItemKind::Rect || i.rect.h > 1.0), "{:?}", list.items);
    assert_eq!(shapes.len(), 2 + 4 + 4);
}

/// The frames of a page drawn where the renderer draws no shapes: each frame's time, whether any asked for another,
/// and the last frame's list.
fn plain_frames(name: &str, page: &str, frames: usize) -> (Vec<std::time::Duration>, bool, DrawList) {
    let (mut view, dir) = open_page(name, page);
    let mut list = DrawList::new();
    let (mut times, mut asked) = (Vec::new(), false);
    for _ in 0..frames {
        list.clear();
        let start = std::time::Instant::now();
        view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 680.0, 230.0), 1.0).expect("a frame");
        times.push(start.elapsed());
        asked |= view.animating();
    }
    let _ = std::fs::remove_dir_all(&dir);
    (times, asked, list)
}

/// The median of the frames after the first (which lays the page out).
fn median(times: &[std::time::Duration]) -> std::time::Duration {
    let mut rest = times[1..].to_vec();
    rest.sort();
    rest[rest.len() / 2]
}

#[test]
fn rounded_borders_without_shapes_are_square_bands() {
    if !fonts() {
        return;
    }
    let of_the_double = |list: &DrawList| list.items.iter().filter(|i| i.rgba >> 8 == 0x12_3456).map(|i| i.rect).collect::<Vec<Rect>>();
    // A card's double border where the renderer draws no shapes: a box's bands, its corners square (it was rasterized
    // into runs a pixel high, hundreds of them). No texture, nothing kept, no other frame asked for.
    let (_, asked, list) = plain_frames("lines-plain", LINES, 3);
    let bands = of_the_double(&list);
    assert!(!bands.is_empty() && bands.len() <= 16 && bands.iter().any(|r| r.h > 1.0), "{bands:?}");
    assert!(!asked && list.shapes.is_empty());
    // The same items at every frame.
    let (_, _, again) = plain_frames("lines-plain-again", LINES, 1);
    assert_eq!(again.items.len(), list.items.len());
    // A double circle of 4,000 px, one of 1e6 px, and 3,000 identical ones of 2,000 px: as few bands each.
    let large = "<!doctype html><style>body{margin:0}div{position:absolute;left:0;top:0;width:4000px;height:4000px;box-sizing:border-box;border:6px double #123456;border-radius:50%}</style><div></div>";
    let bands = of_the_double(&draw("double-large", large));
    assert!(!bands.is_empty() && bands.len() <= 16 && bands.iter().any(|r| r.h > 1.0), "{bands:?}");
    let huge = large.replace("4000px", "1000000px").replace("50%", "8px");
    assert!(of_the_double(&draw("double-huge", &huge)).len() <= 16);
    let mut many = String::from("<!doctype html><style>body{margin:0}div{position:absolute;left:0;top:0;width:2000px;height:2000px;box-sizing:border-box;border:6px double #123456;border-radius:50%}</style>");
    for _ in 0..3000 {
        many.push_str("<div></div>");
    }
    assert!(draw("double-many", &many).items.len() <= 3000 * 16);
}

#[test]
fn pages_of_rounded_borders_without_shapes_cost_their_bands_and_ask_for_no_frame() {
    if !fonts() {
        return;
    }
    // The counter-check of 345a2f2, É1: where the renderer draws no shapes these pages were rasterized within a frame's
    // work that cost ten times what it was counted for, at every frame, and a still page asked for frames without end.
    // Now each is its straight bands (dots and dashes within the frame's budget of them), and no frame is asked for.
    let boxes = |count: usize, style: &dyn Fn(usize) -> String| {
        let mut page = String::from("<!doctype html><style>body{margin:0}div{position:absolute;box-sizing:border-box}</style>");
        for k in 0..count {
            page.push_str(&format!("<div style=\"left:{}px;top:{}px;{}\"></div>", (k * 37) % 600, (k * 17) % 180, style(k)));
        }
        page
    };
    let pages: [(&str, String); 4] = [
        // 3,000 small dotted borders of sizes of their own (660 ms a frame, at every frame).
        ("dotted-3000", boxes(3000, &|k| format!("width:{}px;height:{}px;border:{}px dotted #246;border-radius:{}px", 12 + k % 50, 10 + k / 50, 2 + k % 5, 3 + k % 7))),
        // 300 double circles of 200 to 300 px, a still page (2,345 frames asked for in 200 s).
        ("double-300", boxes(300, &|k| format!("width:{0}px;height:{0}px;border:6px double #123456;border-radius:50%", 200 + k % 100 + k / 100))),
        // 5,000 borders, each its four lines, widths, colours and radii (89 ms a frame, frames without end).
        (
            "mixed-5000",
            boxes(5000, &|k| {
                let line = |n: usize| ["solid", "dashed", "dotted", "double", "groove", "ridge", "inset", "outset"][(k / 7 + n * 3) % 8];
                format!(
                    "width:{}px;height:{}px;border-style:{} {} {} {};border-width:{}px {}px {}px {}px;border-color:#{:06x};border-radius:{}px {}px",
                    30 + k % 60,
                    24 + k % 40,
                    line(0),
                    line(1),
                    line(2),
                    line(3),
                    1 + k % 4,
                    2 + k % 3,
                    1 + k % 5,
                    3 + k % 2,
                    0x102030 + k * 37,
                    2 + k % 12,
                    4 + k % 9
                )
            }),
        ),
        // 60 dotted boxes, each its height (113 ms a frame while one of them moved).
        ("dotted-60", boxes(60, &|k| format!("width:120px;height:{}px;border:3px dotted #135;border-radius:14px", 20 + k))),
    ];
    for (name, page) in &pages {
        let (times, asked, list) = plain_frames(name, page, 12);
        eprintln!("{name}: the first frame {:?}, then a median of {:?}, {} items", times[0], median(&times), list.items.len());
        assert!(!asked, "{name}: a still page asked for another frame");
        assert!(list.shapes.is_empty() && !list.items.is_empty(), "{name}");
        // No more items than the frame's dashes and a box's bands (sixteen a box at most).
        let boxes = page.matches("<div").count();
        assert!(list.items.len() <= lilyframe_host::paint::DASHES_PER_FRAME as usize + 16 * boxes + 16, "{name}: {} items", list.items.len());
        // The frame's time is its bands' (measured on a loaded machine: 20 ms would be ten times it).
        if !cfg!(debug_assertions) {
            assert!(median(&times).as_millis() < 20, "{name}: {times:?}");
        }
    }
}

#[test]
fn an_iframes_rounded_border_without_shapes_asks_for_no_frame() {
    if !fonts() {
        return;
    }
    // The counter-check's M1: in an iframe, a circle of 230 px cost more to rasterize than the half of a frame's work the
    // iframe was lent: never rounded, and a frame asked for at every frame (3,000 of 3,000). Its bands now, and no frame.
    let inner = "<style>body{margin:0}div{position:absolute;left:10px;top:10px;width:230px;height:230px;box-sizing:border-box;border:6px double #123456;border-radius:50%}</style><div></div>";
    let page = format!("<!doctype html><html><body style=\"margin: 0\"><iframe style=\"width: 300px; height: 260px; border: 0\" srcdoc=\"{inner}\"></iframe>\
<div style=\"position:absolute;left:320px;top:10px;width:250px;height:200px;box-sizing:border-box;border:4px dotted #654321;border-radius:50%\"></div></body></html>");
    let (mut view, dir) = open_page("iframe-plain", &page);
    let site = dir.to_string_lossy().into_owned();
    view.frame_site = Some(lilyframe_host::frames::FrameSite { root: site.clone(), directory: site });
    let mut list = DrawList::new();
    let mut asked_after = 0;
    for frame in 0..40 {
        list.clear();
        view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 680.0, 280.0), 1.0).expect("a frame");
        // (The iframe's page is made at the first frames; then nothing moves.)
        if frame >= 6 && view.animating() {
            asked_after += 1;
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(asked_after, 0, "frames asked for by a still page");
    // The iframe's circle and the page's are there, as bands.
    assert!(list.items.iter().any(|i| i.rgba >> 8 == 0x12_3456 && i.rect.h > 50.0), "the iframe's circle: {:?}", list.items.len());
    assert!(list.items.iter().any(|i| i.rgba >> 8 == 0x65_4321));
}

#[test]
fn five_thousand_dashed_circles_of_sizes_of_their_own_are_measured_over_frames_then_cost_nothing() {
    if !fonts() {
        return;
    }
    // The step 2 verification's E3: each circle's corners measured again at every frame (304 to 331 ms a frame, without
    // end). A frame measures what its budget holds, the others take their closed form meanwhile; all are kept.
    let mut page = String::from("<!doctype html><style>body{margin:0}div{position:absolute;left:0;top:0;box-sizing:border-box;border:3px dashed #555;border-radius:50%}</style>");
    for k in 0..5000 {
        page.push_str(&format!("<div style=\"width:{0}px;height:{0}px\"></div>", 1500 + k));
    }
    let (mut view, dir) = open_page("dashed-own", &page);
    let mut list = DrawList::new();
    let full = lilyframe_host::rounded::CORNER_WORK_PER_FRAME;
    let mut times = Vec::new();
    let mut measuring = 0;
    for frame in 0..80 {
        list.clear();
        let start = std::time::Instant::now();
        view.frame(&mut ShapesHost, &mut list, Rect::new(0.0, 0.0, 680.0, 230.0), 1.0).expect("a frame");
        if frame > 0 {
            times.push(start.elapsed().as_secs_f64() * 1000.0);
        }
        if list.corner_budget < full {
            measuring = frame + 1;
        }
        let shapes = shapes_of(&list);
        assert_eq!(shapes.len(), 5000);
        assert!(shapes.iter().all(|(_, s)| s.arcs.iter().all(|a| *a > 1000.0 && a.is_finite())), "every corner has a length at every frame");
    }
    assert!(measuring > 5 && measuring < 60, "measured over {measuring} frames, then nothing more");
    assert!(!view.animating());
    times.sort_by(f64::total_cmp);
    eprintln!("5,000 dashed circles of sizes of their own: frames after the first, median {:.2} ms, longest {:.2} ms; measured over {measuring} frames", times[times.len() / 2], times[times.len() - 1]);
    if !cfg!(debug_assertions) {
        assert!(times[times.len() / 2] < 10.0, "{times:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_percentage_radius_makes_an_ellipse_of_a_box_that_is_not_square() {
    if !fonts() {
        return;
    }
    // border-radius: 50% of a box of 130 by 80: each corner 65 across and 40 down (CSS Backgrounds 3 §5.3), an ellipse, as
    // Edge draws it; the host drew circles of 40, a stadium. Its background, its border, the clip of what it holds and
    // its outline all follow.
    let page = "<!doctype html><style>body{margin:0}div{position:absolute;top:20px;width:130px;height:80px;box-sizing:border-box;border-radius:50%}\
.a{left:20px;background:#2a7;border:5px solid #123456;overflow:hidden}.a p{margin:0;width:130px;height:80px;background:#a00}\
.b{left:200px;border:6px ridge #808080;outline:2px solid #00f}\
.c{left:380px;background:#2a7;box-shadow:0 2px 6px #000}\
.d{left:540px;width:80px;background:#2a7}</style>\
<div class=a><p></p></div><div class=b></div><div class=c></div><div class=d></div>";
    let list = draw_with("oval", page, &mut ShapesHost);
    let shapes = shapes_of(&list);
    let at = |rect: Rect, rgba: u32| shapes.iter().find(|(i, _)| i.rect == rect && i.rgba == rgba).unwrap_or_else(|| panic!("{rect:?} {rgba:#x}: {shapes:?}")).1;
    let boxed = Rect::new(20.0, 20.0, 130.0, 80.0);
    // The background and the border ring: 65 by 40 at each corner.
    let fill = at(boxed, 0x22AA_77FF);
    assert_eq!((fill.rx, fill.ry, fill.widths), ([65.0; 4], [40.0; 4], [0.0; 4]));
    let ring = at(boxed, 0x1234_56FF);
    assert_eq!((ring.rx, ring.ry, ring.widths), ([65.0; 4], [40.0; 4], [5.0; 4]));
    // The clip of what it holds: its padding box, each radius less the border beside it and the one above or below it.
    let mask = at(Rect::new(25.0, 25.0, 120.0, 70.0), 0xFFFF_FFFF);
    assert_eq!((mask.rx, mask.ry), ([60.0; 4], [35.0; 4]));
    let begins = list.items.iter().filter(|i| i.kind == ItemKind::LayerBegin).count();
    assert_eq!(begins, 2, "one mask for the child that reaches the corners");
    // The ridge's two halves and the outline around it (2 px outside: each radius 2 more).
    let ridge: Vec<&(Item, Shape)> = shapes.iter().filter(|(i, _)| i.rect.x >= 200.0 && i.rect.x < 210.0).collect();
    assert_eq!(ridge.len(), 4);
    assert!(ridge.iter().all(|(i, s)| if i.rect.x == 200.0 { (s.rx, s.ry) == ([65.0; 4], [40.0; 4]) } else { (s.rx, s.ry) == ([62.0; 4], [37.0; 4]) }), "{ridge:?}");
    let outline = at(Rect::new(198.0, 18.0, 134.0, 84.0), 0x0000_FFFF);
    assert_eq!((outline.rx, outline.ry, outline.widths), ([67.0; 4], [42.0; 4], [2.0; 4]));
    // A box with a shadow is an ellipse as the others (its shadow too: `a_shadow_follows_its_boxs_elliptical_corners`).
    let shadowed = at(Rect::new(380.0, 20.0, 130.0, 80.0), 0x22AA_77FF);
    assert_eq!((shadowed.rx, shadowed.ry), ([65.0; 4], [40.0; 4]));
    // A square box's 50% is a circle: the item it always was too.
    assert!(list.items.iter().any(|i| i.kind == ItemKind::Rect && i.rect == Rect::new(540.0, 20.0, 80.0, 80.0) && i.radius == 40.0));
    // Without shapes, circles as before: nothing takes two radii a corner.
    let list = draw("oval-plain", page);
    assert!(list.shapes.is_empty());
    assert!(list.items.iter().any(|i| i.kind == ItemKind::Rect && i.rect == boxed && i.rgba == 0x22AA_77FF && i.radius == 40.0));
}

/// A host whose renderer draws cut shapes and that keeps the textures it was asked for: their names, sizes and pixels.
#[derive(Default)]
struct KeepingHost {
    made: Vec<(String, u32, u32, Vec<u8>)>,
}

impl Textures for KeepingHost {
    fn texture(&mut self, name: &str, w: u32, h: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        self.made.push((name.to_string(), w, h, make()));
        self.made.len() as u32
    }
}

impl Host for KeepingHost {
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

#[test]
fn a_shadow_follows_its_boxs_elliptical_corners() {
    if !fonts() {
        return;
    }
    // border-radius: 50% of a box of 130 by 80 with a shadow: the box was kept a stadium (circles of 40) because its
    // shadow's texture was made of circles. Both are now the ellipse Edge draws: 65 across, 40 down.
    let page = "<!doctype html><style>body{margin:0}div{position:absolute;top:40px;width:130px;height:80px;border-radius:50%}\
.a{left:20px;background:#2a7;box-shadow:0 0 6px #000}\
.b{left:180px;background:rgba(255,255,255,.3);box-shadow:0 0 12px rgba(0,0,0,.5)}\
.c{left:340px;box-shadow:0 0 0 4px rgba(0,0,255,.5)}\
.d{left:500px;background:#2a7;box-shadow:inset 0 0 6px 2px #000}</style><div class=a></div><div class=b></div><div class=c></div><div class=d></div>";
    let mut host = KeepingHost::default();
    let list = draw_with("oval-shadow", page, &mut host);
    let names = || host.made.iter().map(|t| t.0.as_str()).collect::<Vec<_>>();
    let shapes = shapes_of(&list);
    // The box itself: a shape of both radii.
    let fill = shapes.iter().find(|(i, _)| i.rect == Rect::new(20.0, 40.0, 130.0, 80.0) && i.rgba == 0x22AA_77FF).expect("the box's fill").1;
    assert_eq!((fill.rx, fill.ry), ([65.0; 4], [40.0; 4]));
    // Its shadow's texture: the whole shape (its corners fill it both ways) in a margin of 9 (a deviation of 3), named
    // by both radii.
    let (name, w, h, pixels) = host.made.iter().find(|t| t.0.starts_with("box-shadow#") && t.0.contains(":130x80:65/40:")).unwrap_or_else(|| panic!("{:?}", names()));
    assert!(name.ends_with(":9"), "{name}");
    assert_eq!((*w, *h), (148, 98));
    let alpha = |x: usize, y: usize| pixels[((y + 9) * 148 + x + 9) * 4 + 3];
    assert!(alpha(65, 40) > 250, "its middle: {}", alpha(65, 40));
    // Inside circles of 40 (the stadium) by 2.6 px, outside the ellipse by as much: mostly clear (a stadium's: 200).
    assert!(alpha(25, 5) < 110, "{}", alpha(25, 5));
    // An ellipse is the same in its four quarters.
    for (x, y) in [(104, 5), (25, 74), (104, 74)] {
        assert!(alpha(x, y).abs_diff(alpha(25, 5)) <= 1, "({x}, {y}): {} against {}", alpha(x, y), alpha(25, 5));
    }
    // The translucent box: its shadow is left out of its ellipse, each corner's rectangle (65 by 40) a cut piece of the
    // shadow's texture about the box's middle (where its four corners' ellipses are centred). No layer at all.
    assert_eq!(layer_begins(&list), 0, "{:?}", list.items);
    let cuts = cut_shapes(&list);
    let blurred: Vec<&(Item, Shape)> = cuts.iter().filter(|(_, s)| s.image != 0).collect();
    assert!(blurred.len() >= 4 && blurred.iter().all(|(_, s)| s.cut == [245.0, 80.0, 65.0, 40.0]), "{cuts:?}");
    // The sharp shadow (a spread of 4): its own shape, the box grown by 4 and its radii with it each way, drawn in each
    // corner's rectangle only.
    let sharp: Vec<&(Item, Shape)> = cuts.iter().filter(|(_, s)| s.image == 0).collect();
    assert_eq!(sharp.len(), 4, "{cuts:?}");
    for (item, s) in &sharp {
        assert_eq!((item.rect, s.rx, s.ry, s.cut), (Rect::new(336.0, 36.0, 138.0, 88.0), [69.0; 4], [44.0; 4], [405.0, 80.0, 65.0, 40.0]));
        assert_eq!((s.part.w, s.part.h), (65.0, 40.0));
    }
    // The inset shadow: its padding box's ellipse, and its hole's (a spread of 2 less each way).
    let inset = host.made.iter().find(|t| t.0.starts_with("box-shadow-inset#")).unwrap_or_else(|| panic!("{:?}", names()));
    assert!(inset.0.contains(":65/40:") && inset.0.ends_with(":63/38"), "{}", inset.0);
    // Without cut shapes (the shader's mode 11 alone): each corner's rectangle through a mask, a ring as a shape whose
    // inside is the ellipse (twice the radii, as wide as them).
    let list = draw_with("oval-shadow-masked", page, &mut ShapesHost);
    let rings: Vec<(Item, Shape)> = shapes_of(&list).into_iter().filter(|(i, s)| i.rgba == 0xFFFF_FFFF && s.widths == [40.0, 65.0, 40.0, 65.0]).collect();
    assert_eq!(rings.len(), 8, "four corners of two boxes: {rings:?}");
    assert!(rings.iter().all(|(i, s)| (i.rect.w, i.rect.h) == (260.0, 160.0) && (s.rx, s.ry) == ([130.0; 4], [80.0; 4])), "{rings:?}");
    // Without shapes, circles as before: nothing takes two radii a corner.
    let list = draw("oval-shadow-plain", page);
    assert!(list.shapes.is_empty());
    assert!(list.items.iter().any(|i| i.kind == ItemKind::Rect && i.rect == Rect::new(20.0, 40.0, 130.0, 80.0) && i.rgba == 0x22AA_77FF && i.radius == 40.0));
}

#[test]
fn a_round_buttons_label_is_drawn_without_a_mask() {
    if !fonts() {
        return;
    }
    // A round button as Material Design Lite's (56 by 56, border-radius: 50%, overflow: hidden), its label in its
    // middle. Since a percentage radius clips (`a_round_box_clips_by_its_percentages`), everything in the button is in a
    // corner's square of its circle, and the label went through the clip's mask: its subpixel text came out with the
    // fringes of a transparent target (the fidelity bench: 255 pixels of the label away from Edge on mdl-text-only, none
    // before). The label is inside the circle: no mask. A child that fills the box (the button's ripple) is cut by the
    // circle: masked, and the label drawn as it is all the same (a positioned child is painted after its text).
    let page = "<!doctype html><style>body{margin:0}.fab{position:absolute;top:40px;width:56px;height:56px;border-radius:50%;overflow:hidden;\
background:#ff4081;color:#fff;font:14px/56px Arial;text-align:center}.fab i{position:absolute;left:0;top:0;width:56px;height:56px;background:rgba(255,255,255,.3)}</style>\
<div class=fab style=\"left:100px\">add</div><div class=fab style=\"left:300px\"><i></i>add</div>";
    for (name, host) in [("plain", &mut FakeHost as &mut dyn Host), ("shapes", &mut ShapesHost)] {
        let list = draw_with(&format!("fab-{name}"), page, host);
        let glyphs: Vec<usize> = list.items.iter().enumerate().filter(|(_, i)| i.kind == ItemKind::Glyph).map(|(k, _)| k).collect();
        assert_eq!(glyphs.len(), 6, "{name}: {:?}", list.items);
        // One mask in all (two layers): the second button's ripple. No glyph is inside it: each is drawn after a layer
        // has ended or before any has begun.
        assert_eq!(layer_begins(&list), 2, "{name}: {:?}", list.items);
        let begin = list.items.iter().position(|i| i.kind == ItemKind::LayerBegin).unwrap();
        let end = list.items.iter().rposition(|i| i.kind == ItemKind::LayerEnd).unwrap();
        assert!(glyphs.iter().all(|&g| g < begin || g > end), "{name}: a label inside the mask: {glyphs:?}, the mask {begin}..{end}");
        // The labels are inside their circles (what the clip no longer needs a mask for).
        for (k, &g) in glyphs.iter().enumerate() {
            let (r, cx) = (list.items[g].rect, if k < 3 { 128.0 } else { 328.0 });
            for (x, y) in [(r.x, r.y), (r.x + r.w, r.y), (r.x, r.y + r.h), (r.x + r.w, r.y + r.h)] {
                assert!(((x - cx) * (x - cx) + (y - 68.0) * (y - 68.0)).sqrt() < 27.0, "{name}: the glyph {r:?}");
            }
        }
    }
}

#[test]
fn radii_in_percentages_are_fitted_on_both_axes_together() {
    if !fonts() {
        return;
    }
    // 80% at every corner: 0.8 of the width twice on a side, scaled by 1 / 1.6 on both axes (§5.5): half the width and
    // half the height. 100% 0 100% 0 of 180 by 120: a leaf whose big corners take the whole box.
    let page = "<!doctype html><style>body{margin:0}div{position:absolute;top:20px;background:#2a7}\
.a{left:20px;width:200px;height:100px;border-radius:80%}.b{left:260px;width:180px;height:120px;border-radius:100% 0 100% 0}</style>\
<div class=a></div><div class=b></div>";
    let list = draw_with("oval-fit", page, &mut ShapesHost);
    let shapes = shapes_of(&list);
    assert_eq!(shapes.len(), 2, "{shapes:?}");
    assert_eq!((shapes[0].1.rx, shapes[0].1.ry), ([100.0; 4], [50.0; 4]));
    assert_eq!((shapes[1].1.rx, shapes[1].1.ry), ([180.0, 0.0, 180.0, 0.0], [120.0, 0.0, 120.0, 0.0]));
    // Radii the width holds and the height does not (60 px and 1% at every corner of 200 by 100: 62 across, twice in the
    // width; 61 down, more than half the height): both scaled by the height's 100 / 122. One percentage both ways meets
    // the width and the height alike, so the cases above passed a fit made on the width alone (the counter-check of
    // 345a2f2, its mutant U37).
    let (mut view, dir) = open_page("oval-fit-height", "<!doctype html><style>body{margin:0}div{width:200px;height:100px;border-radius:1%;background:#2a7}</style><div></div>");
    let n = view.page.nodes.iter().position(|n| n.radii_percent.as_deref() == Some(&[1.0; 4])).expect("the box");
    view.page.nodes[n].style.set_radii([60.0; 4]);
    let (rx, ry) = view.page.nodes[n].radii_xy(200.0, 100.0);
    let f = 100.0 / 122.0;
    assert!(rx.iter().all(|r| (r - 62.0 * f).abs() < 1e-9) && ry.iter().all(|r| (r - 61.0 * f).abs() < 1e-9), "{rx:?} {ry:?}");
    // And radii the height holds and the width does not: by the width's.
    let (rx, ry) = view.page.nodes[n].radii_xy(100.0, 200.0);
    assert!(rx.iter().all(|r| (r - 61.0 * f).abs() < 1e-9) && ry.iter().all(|r| (r - 62.0 * f).abs() < 1e-9), "{rx:?} {ry:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_iframe_is_lent_half_of_what_a_frame_may_measure() {
    if !fonts() {
        return;
    }
    // The first frame in which the page's iframe (its srcdoc `inner`) draws something: its list.
    let first_drawn = |name: &str, inner: &str, host: &mut dyn Host, drawn: &dyn Fn(&DrawList) -> bool| {
        let page = format!("<!doctype html><html><body style=\"margin: 0\"><iframe style=\"width: 300px; height: 200px; border: 0\" srcdoc=\"{inner}\"></iframe></body></html>");
        let (mut view, dir) = open_page(name, &page);
        let site = dir.to_string_lossy().into_owned();
        view.frame_site = Some(lilyframe_host::frames::FrameSite { root: site.clone(), directory: site });
        let mut list = DrawList::new();
        for _ in 0..6 {
            list.clear();
            view.frame(host, &mut list, Rect::new(0.0, 0.0, 680.0, 230.0), 1.0).expect("a frame");
            if drawn(&list) {
                break;
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert!(drawn(&list), "the iframe drew");
        list
    };
    // 800 dashed circles of sizes of their own in a frame, more to measure than a whole frame's budget (a circle of r
    // costs about 2√r: 32 to 51 here): the frame measures what half the budget holds, the other circles take their closed
    // form (a quarter circle exactly, the chords a little less), and the page keeps its half.
    let circles: String = (0..800).map(|k| format!("<div style='width:{0}px;height:{0}px'></div>", 500 + k)).collect();
    let inner = format!("<style>body{{margin:0}}div{{position:absolute;left:0;top:0;box-sizing:border-box;border:3px dashed #555;border-radius:50%}}</style>{circles}");
    let list = first_drawn("iframe-corners", &inner, &mut ShapesHost, &|list| !shapes_of(list).is_empty());
    let shapes = shapes_of(&list);
    assert_eq!(shapes.len(), 800);
    let measured = shapes.iter().filter(|(_, s)| s.arcs[0] < std::f32::consts::FRAC_PI_2 * (s.rx[0] - 1.0) - 0.02).count();
    let full = lilyframe_host::rounded::CORNER_WORK_PER_FRAME;
    assert!((300..=520).contains(&measured), "{measured} circles measured in the frame's half of {full}");
    assert!(list.corner_budget >= full / 2 && list.corner_budget < full / 2 + 200, "{} left of {full}", list.corner_budget);
}

#[test]
fn the_frames_scale_reaches_the_list_for_a_dashed_borders_centre_line() {
    if !fonts() {
        return;
    }
    let page = "<!doctype html><style>body{margin:0}div{position:absolute;left:20px;top:20px;width:200px;height:100px;box-sizing:border-box;border:1.5px dashed #555;border-radius:16px}</style><div></div>";
    let arc_at = |scale: f32| {
        let (mut view, dir) = open_page(&format!("scale-{scale}"), page);
        let mut list = DrawList::new();
        view.frame(&mut ShapesHost, &mut list, Rect::new(0.0, 0.0, 680.0, 230.0), scale).expect("a frame");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(list.pixel_scale, scale);
        shapes_of(&list)[0].1
    };
    // The same border, its width in device pixels 1 or 3 (whatever the compiler makes of 1.5 px): its centre line on its
    // outer edge at a scale of 1, a device pixel in at 2: a shorter corner.
    let (one, two) = (arc_at(1.0), arc_at(2.0));
    assert_eq!(one.widths, two.widths);
    assert!(one.arcs[0] > two.arcs[0], "{:?} {:?}", one.arcs, two.arcs);
}

#[test]
fn the_cores_vertical_radii_make_elliptical_corners() {
    if !fonts() {
        return;
    }
    // border-radius: 40px / 20px as a compiler of document ABI 45 writes it: the style's radii 40 across, its radii_y
    // (at 944) 20 down. The core gives each command both; the host draws them where its renderer draws shapes.
    let page = "<!doctype html><style>body{margin:0}div{position:absolute;top:20px;width:160px;height:90px;box-sizing:border-box;border-radius:40px}\
.a{left:20px;background:#2a7;border:5px solid #123456;overflow:hidden}.a p{margin:0;width:160px;height:90px;background:#a00}\
.b{left:220px;background:#2a7;outline:2px solid #00f}\
.c{left:420px;background:#2a7}</style><div class=a><p></p></div><div class=b></div><div class=c></div>";
    let draw_as = |name: &str, host: &mut dyn Host| {
        let (mut view, dir) = open_page(name, page);
        let boxes: Vec<usize> = view.page.nodes.iter().enumerate().filter(|(_, n)| n.style.radii()[0] == 40.0).map(|(i, _)| i).collect();
        assert_eq!(boxes.len(), 3);
        // (The first two boxes; the third stays circular: it writes no vertical radius.)
        for &n in &boxes[..2] {
            for corner in 0..4 {
                view.page.nodes[n].style.set_f64(944 + 8 * corner, 20.0);
            }
            assert_eq!(view.page.nodes[n].style.radii_y(), [20.0; 4]);
        }
        assert_eq!(view.page.nodes[boxes[2]].style.radii_y(), [40.0; 4]);
        let mut list = DrawList::new();
        view.frame(host, &mut list, Rect::new(0.0, 0.0, 680.0, 230.0), 1.0).expect("a frame");
        let _ = std::fs::remove_dir_all(&dir);
        list
    };
    let list = draw_as("abi45", &mut ShapesHost);
    let shapes = shapes_of(&list);
    let at = |rect: Rect, rgba: u32| shapes.iter().find(|(i, _)| i.rect == rect && i.rgba == rgba).unwrap_or_else(|| panic!("{rect:?} {rgba:#x}: {shapes:?}")).1;
    let boxed = Rect::new(20.0, 20.0, 160.0, 90.0);
    let fill = at(boxed, 0x22AA_77FF);
    assert_eq!((fill.rx, fill.ry, fill.widths), ([40.0; 4], [20.0; 4], [0.0; 4]));
    let ring = at(boxed, 0x1234_56FF);
    assert_eq!((ring.rx, ring.ry, ring.widths), ([40.0; 4], [20.0; 4], [5.0; 4]));
    // The clip of what it holds: the core's, each radius less the border beside it or above and below it.
    let mask = at(Rect::new(25.0, 25.0, 150.0, 80.0), 0xFFFF_FFFF);
    assert_eq!((mask.rx, mask.ry), ([35.0; 4], [15.0; 4]));
    // The outline round the second box, 2 px outside: each radius 2 more.
    let outline = at(Rect::new(218.0, 18.0, 164.0, 94.0), 0x0000_FFFF);
    assert_eq!((outline.rx, outline.ry, outline.widths), ([42.0; 4], [22.0; 4], [2.0; 4]));
    // The third box, circular: the item it always was.
    assert!(list.items.iter().any(|i| i.kind == ItemKind::Rect && i.rect == Rect::new(420.0, 20.0, 160.0, 90.0) && i.radius == 40.0), "{:?}", list.items);
    // Without shapes, circles of the horizontal radii, as before.
    let list = draw_as("abi45-plain", &mut FakeHost);
    assert!(list.shapes.is_empty());
    assert!(list.items.iter().any(|i| i.kind == ItemKind::Rect && i.rect == boxed && i.rgba == 0x22AA_77FF && i.radius == 40.0));
}
