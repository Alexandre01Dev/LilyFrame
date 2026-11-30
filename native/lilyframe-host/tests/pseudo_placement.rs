//! Two layouts a tree view leans on, in plain pages. A `::before` turned by its own `transform` (a collapsed twistie's
//! chevron, `rotate(-90deg)`) is drawn turned, about its own centre; FrogLight once drew it upright, and VsCompiled drew
//! another glyph instead of turning it (tree.css). And an absolutely positioned box with no offsets sits at its static
//! position: after a float when it was inline-level (the line the float shortens), at the containing block's left
//! when it was block-level (VsCompiled's stickyScrollWidget set its lines' `left` by hand).
use lilyframe_host::draw::{DrawList, ItemKind, Rect};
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

fn open(page: &str, name: &str) -> View {
    let dir = std::env::temp_dir().join(format!("lilyframe-host-pseudo-placement-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), page).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let view = lilyframe_host::open_site(&folder, "index.html", 800.0, 600.0, None).unwrap().view;
    std::fs::remove_dir_all(&dir).ok();
    view
}

fn draw(view: &mut View) -> DrawList {
    let mut list = DrawList::new();
    view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 800.0, 600.0), 1.0).expect("a frame");
    list
}

/// `p` drawn through `m` (`[m11, m12, m21, m22, m31, m32]`, row vectors).
fn map(m: &[f32; 6], (x, y): (f32, f32)) -> (f32, f32) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

#[test]
fn a_before_turned_by_its_own_transform_is_drawn_turned_about_its_centre() {
    // Two twisties, 50px flex boxes centring their ::before (a red V); the second's is turned a quarter left.
    const PAGE: &str = r#"<!doctype html><html><head><style>
body { margin: 0 }
.row { display: flex; height: 60px; gap: 20px; padding-left: 20px; align-items: center }
.tw { font: 40px/1 sans-serif; display: flex; align-items: center; justify-content: center; width: 50px; height: 50px }
.tw::before { content: 'V'; color: rgb(204, 0, 0) }
.tw.collapsed::before { transform: rotate(-90deg) }
</style></head><body><div class="row"><div class="tw"></div><div class="tw collapsed"></div></div></body></html>"#;
    let mut view = open(PAGE, "twistie");
    draw(&mut view);
    let list = draw(&mut view);
    let red: Vec<_> = list.items.iter().filter(|i| i.kind == ItemKind::Glyph && i.rgba == 0xCC0000FF).collect();
    assert_eq!(red.len(), 2, "one chevron a twistie: {red:?}");
    let (open_one, collapsed) = if red[0].rect.x < red[1].rect.x { (red[0], red[1]) } else { (red[1], red[0]) };
    // The open one upright: through no matrix, or through one that only moves it.
    if open_one.matrix != 0 {
        let m = list.matrices[open_one.matrix as usize - 1];
        assert!(near(m[0], 1.0) && near(m[1], 0.0) && near(m[2], 0.0) && near(m[3], 1.0), "the open chevron is turned: {m:?}");
    }
    // The collapsed one through a quarter turn to the left: x' = y, y' = -x, before what moves it.
    assert_ne!(collapsed.matrix, 0, "the collapsed chevron is drawn upright");
    let m = list.matrices[collapsed.matrix as usize - 1];
    assert!(near(m[0], 0.0) && near(m[1], -1.0) && near(m[2], 1.0) && near(m[3], 0.0), "not a quarter turn left: {m:?}");
    // About its own centre: the twistie's (20 + 50 + 20 = 90 to 140 across, 5 to 55 down) holds it, turned.
    let r = collapsed.rect;
    let (cx, cy) = map(&m, (r.x + r.w / 2.0, r.y + r.h / 2.0));
    assert!((90.0..=140.0).contains(&cx) && (5.0..=55.0).contains(&cy), "the turned chevron's centre is at ({cx}, {cy}), outside its twistie");
}

/// The rectangle drawn in `rgba`, the one only.
fn box_of(list: &DrawList, rgba: u32) -> Rect {
    let found: Vec<_> = list.items.iter().filter(|i| i.kind == ItemKind::Rect && i.rgba == rgba).collect();
    assert_eq!(found.len(), 1, "{rgba:08x}: {found:?}");
    found[0].rect
}

#[test]
fn an_absolute_box_with_no_offsets_sits_where_it_would_have_flowed() {
    // Each row a 400px containing block, an 80px float at its left, then an absolute box with no offsets of each
    // display. Chromium: the inline-block and the inline one at 80 (the float shortens their line), the block one at 0.
    const PAGE: &str = r#"<!doctype html><html><head><style>
body { margin: 0 }
.w { position: relative; width: 400px; height: 40px; margin: 10px }
.f { float: left; width: 80px; height: 40px; background: rgb(153, 204, 255) }
.a { position: absolute; width: 100px; height: 20px }
</style></head><body>
<div class="w"><div class="f"></div><div class="a" style="display: inline-block; background: rgb(255, 0, 0)"></div></div>
<div class="w"><div class="f"></div><span class="a" style="background: rgb(0, 255, 0)"></span></div>
<div class="w"><div class="f"></div><div class="a" style="display: block; background: rgb(0, 0, 255)"></div></div>
</body></html>"#;
    let mut view = open(PAGE, "static");
    draw(&mut view);
    let list = draw(&mut view);
    let inline_block = box_of(&list, 0xFF0000FF);
    let inline = box_of(&list, 0x00FF00FF);
    let block = box_of(&list, 0x0000FFFF);
    // Rows at 10, 60 and 110 down (40px each, 10px margins that collapse between them), 10px in from the left.
    assert_eq!((inline_block.x, inline_block.y, inline_block.w), (90.0, 10.0, 100.0), "the inline-block");
    assert_eq!((inline.x, inline.y, inline.w), (90.0, 60.0, 100.0), "the inline");
    assert_eq!((block.x, block.y, block.w), (10.0, 110.0, 100.0), "the block");
}
