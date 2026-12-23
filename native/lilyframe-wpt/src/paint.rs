//! One page drawn to a picture, its boxes alone (`lilyframe-wpt paint`): what paint-compare.py compares with Chromium.

use lilyframe_host::draw::{DrawList, ItemKind, Rect};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::view::{Glyph, Host, ImageTexture};
struct Bare;
impl Textures for Bare { fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 { make(); 1 } }
impl Host for Bare {
    fn glyph(&mut self, _: &str, _: f32, _: u32) -> Option<Glyph> { None }
    fn image(&mut self, _: &str, _: Option<(f32, f32, f32)>, _: (f32, f32)) -> Option<ImageTexture> { None }
    fn image_size(&self, _: &str) -> Option<(u32, u32)> { None }
    fn has_image(&self, _: &str) -> bool { false }
    fn is_svg(&self, _: &str) -> bool { false }
    fn clipboard_set(&mut self, _: &str) {}
    fn clipboard_get(&mut self) -> Option<String> { None }
}
/// Draws `page` (a path from the checkout's root) in an 800 x 600 window to the picture `out` (PPM), each `scrolls`
/// (`id=x,y`, the window's `@=x,y`) scrolled so. Boxes only: no text, no picture, square corners, no layer's effect; what
/// it only approximates is said on stderr.
pub fn paint(wpt: &str, page: &str, out: &str, scrolls: &[String]) {
    lilyframe_host::set_color_scheme(Some(false));
    lilyframe_compiler::fallback::set_embedder_defaults(true);
    let (w, h) = (800usize, 600usize);
    let mut live = lilyframe_host::live::LiveSite::open(&lilyframe_compiler::site::full_path(wpt), page, w as f64, h as f64).expect("open");
    let mut bar = lilyframe_host::scrollbar::ScrollbarStyle::windows11();
    bar.gutter = 0.0;
    live.set_gutters(&bar);
    let bundle = live.compile_inspected(|_| {}).expect("compile");
    let mut view = lilyframe_host::open_bundle(bundle, None).expect("bundle").view;
    view.lay_out_in_motion(w as f64, h as f64).ok().expect("layout");
    let mut list = DrawList::new();
    let window = Rect::new(0.0, 0.0, w as f32, h as f32);
    view.frame(&mut Bare, &mut list, window, 1.0).ok().expect("frame");
    for s in scrolls {
        let (id, at) = s.split_once('=').unwrap();
        let (x, y) = at.split_once(',').unwrap();
        let (x, y): (f64, f64) = (x.parse().unwrap(), y.parse().unwrap());
        if id == "@" { view.set_scroll_y(y as f32); view.set_scroll_x(x as f32); continue; }
        match view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)) {
            Some(n) => { if view.doc.scroll(n, x, y).is_none_or(|s| s.y != y || s.x != x) { eprintln!("scroll of {id} clamped") } }
            None => eprintln!("no node {id}"),
        }
    }
    for _ in 0..3 { list.clear(); view.frame(&mut Bare, &mut list, window, 1.0).ok().expect("frame"); }
    let mut px = vec![255u8; w * h * 3];
    let mut other = std::collections::BTreeSet::new();
    for i in &list.items {
        if i.rect == window || i.rect.w > w as f32 && i.rect.x < 0.0 { continue; }
        // (LilyFrame's own overlay scroll bars.)
        if i.kind == ItemKind::Rect && i.radius > 0.0 && i.rect.w.min(i.rect.h) <= 8.0 && i.rgba >> 8 == 0 { continue; }
        if i.kind.is_layer_mark() || !matches!(i.kind, ItemKind::Rect) || i.matrix != 0 { other.insert(format!("{:?} matrix {}", i.kind, i.matrix)); }
        if i.kind.is_layer_mark() || matches!(i.kind, ItemKind::Image) { continue; }
        let clip = usize::try_from(i.clip).ok().map(|c| list.clips[c]);
        let m = (i.matrix != 0).then(|| list.matrices[i.matrix as usize - 1]);
        let alpha = (i.rgba & 255) as f32 / 255.0;
        for y in 0..h { for x in 0..w {
            let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
            let inside = |r: Rect, x: f32, y: f32| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h;
            if clip.is_some_and(|c| !inside(c, cx, cy)) { continue; }
            let (ux, uy) = match m { None => (cx, cy), Some([a, b, c, d, e, f]) => {
                let det = a * d - b * c; let (px, py) = (cx - e, cy - f); ((px * d - py * c) / det, (py * a - px * b) / det) } };
            if !inside(i.rect, ux, uy) { continue; }
            let t = i.thickness;
            if t > 0.0 && inside(Rect::new(i.rect.x + t, i.rect.y + t, i.rect.w - 2.0 * t, i.rect.h - 2.0 * t), ux, uy) { continue; }
            for c in 0..3 { let v = (i.rgba >> (24 - 8 * c) & 255) as f32; let p = &mut px[(y * w + x) * 3 + c]; *p = (v * alpha + *p as f32 * (1.0 - alpha)).round() as u8; }
        } }
    }
    if !other.is_empty() { eprintln!("other items: {other:?}"); }
    let mut bytes = format!("P6 {w} {h} 255\n").into_bytes(); bytes.extend(px);
    std::fs::write(out, bytes).unwrap();
}
