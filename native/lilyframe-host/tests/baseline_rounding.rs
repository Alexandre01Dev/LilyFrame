//! A line's baseline on half a pixel is drawn a pixel lower, not on the even pixel: Chromium snaps a position's half up
//! (`LayoutUnit::Round`), and Edge 158 shows it (the fidelity probe `pitch.html`: lines 22.5 px apart, a box half a pixel
//! down, lines 21.75 px apart; identical to Edge with halves up, two lines a pixel higher with halves to even). VS Code's
//! tabs, 31 px high, centre their label on a half: one line in two was a pixel higher than Edge's. Laid out by the real
//! core; needs Windows' fonts (skipped elsewhere).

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

/// The baselines of the page's lines, top to bottom (each glyph's top and its 11 px above the baseline).
fn baselines(name: &str, page: &str) -> Vec<f32> {
    let dir = std::env::temp_dir().join(format!("lilyframe-host-baseline-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), page).unwrap();
    let mut view: View = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap().view;
    let mut list = DrawList::new();
    view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).expect("a frame");
    let _ = std::fs::remove_dir_all(&dir);
    let mut lines: Vec<f32> = list.items.iter().filter(|i| i.kind == ItemKind::Glyph).map(|i| i.rect.y + 11.0).collect();
    lines.sort_by(f32::total_cmp);
    lines.dedup();
    lines
}

#[test]
fn a_baseline_on_half_a_pixel_is_a_pixel_lower() {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    // Lines 22.5 px apart from a whole pixel: every other baseline on a half. Halves up, they are 23 and 22 px apart in
    // turn, as Edge's; to even, two halves in a row went one up, one down (23, 22, 22, 23, 23).
    let text = "aaa bbb ccc ddd eee fff ggg hhh iii jjj kkk lll mmm nnn ooo ppp qqq rrr";
    let page = format!("<!doctype html><style>body{{margin:0;font:15px Arial}}p{{position:absolute;left:10px;top:10px;margin:0;width:70px;line-height:22.5px}}</style><p>{text}</p>");
    let lines = baselines("pitch", &page);
    assert!(lines.len() >= 7, "{lines:?}");
    assert!(lines.iter().all(|y| y.fract() == 0.0), "on whole pixels: {lines:?}");
    let gaps: Vec<f32> = lines.windows(2).map(|w| w[1] - w[0]).collect();
    assert!(gaps.windows(2).all(|g| g[0] != g[1] && g[0] + g[1] == 45.0), "23 and 22 in turn: {gaps:?}");
    // The same lines in a box half a pixel down: each a pixel lower than half a pixel up, or the same; never higher.
    let lower = baselines("pitch-half", &page.replace("top:10px", "top:10.5px"));
    assert_eq!(lower.len(), lines.len());
    assert!(lines.iter().zip(&lower).all(|(a, b)| *b == *a || *b == *a + 1.0), "{lines:?} then {lower:?}");
    assert!(lines.iter().zip(&lower).any(|(a, b)| *b == *a + 1.0) && lines.iter().zip(&lower).any(|(a, b)| b == a));
    // A label of two lines centred in a box of 31 px, 17 px a line (VS Code's tab): half a pixel off, both lines a pixel
    // lower than in a box of 30, 17 px apart still.
    let tab = |height: u32| {
        baselines(
            &format!("tab-{height}"),
            &format!("<!doctype html><style>body{{margin:0;font:13px Arial}}div{{position:absolute;left:10px;top:10px;display:flex;align-items:center;width:60px;height:{height}px;line-height:17px}}</style><div><span>aaa bbb ccc ddd</span></div>"),
        )
    };
    let (even, odd, next) = (tab(30), tab(31), tab(32));
    assert_eq!((even.len(), odd.len(), next.len()), (2, 2, 2), "{even:?} {odd:?} {next:?}");
    assert_eq!(odd, next, "30.5 is 31 as 31 is: {odd:?} {next:?}");
    assert_eq!(odd, even.iter().map(|y| y + 1.0).collect::<Vec<f32>>(), "{even:?} {odd:?}");
    assert_eq!(odd[1] - odd[0], 17.0);
}
