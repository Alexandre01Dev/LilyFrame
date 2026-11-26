//! Document ABI 48 read by the host (bundle format 15): a page whose compiler writes every field of the core's lot
//! (text-align-last, overflow-y, collapsed table tracks, safe alignment, content baselines, flex-line-count,
//! initial-letter) is taken by the real core; the view reads overflow per axis and a float's low byte. Needs Windows'
//! fonts (skipped elsewhere).

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scrollbar::Textures;
use lilyframe_host::style::{OVERFLOW_AUTO, OVERFLOW_VISIBLE};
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

const PAGE: &str = r#"<!doctype html><html><head><style>
body { margin: 0; font: 16px Arial }
#y { width: 100px; height: 50px; overflow-x: visible; overflow-y: hidden }
#c { width: 100px; height: 50px; overflow-x: clip; overflow-y: scroll }
#t { text-align: justify; text-align-last: center; width: 200px }
#f { display: flex; flex-wrap: balance; flex-line-count: 2; align-items: safe center; justify-content: safe end; align-content: baseline }
#g { display: grid; place-content: safe center; place-items: unsafe end }
.collapsed { visibility: collapse }
#l::first-letter { initial-letter: 3 }
</style></head><body>
<div id="y"><div style="height: 200px">y</div></div>
<div id="c"><div style="height: 200px; width: 300px">c</div></div>
<p id="t">One two three four five six seven eight nine ten eleven twelve</p>
<div id="f"><div>a</div><div>b</div><div>c</div></div>
<div id="g"><div>g</div></div>
<table><colgroup class="collapsed"><col></colgroup><tbody class="collapsed"><tr><td>x</td></tr></tbody><tr class="collapsed"><td>y</td></tr></table>
<p id="l">Letter</p>
</body></html>"#;

fn open() -> Option<View> {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return None;
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-lot48-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), PAGE).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    Some(lilyframe_host::open_site(&folder, "index.html", 800.0, 600.0, None).expect("the core takes every field of document ABI 48").view)
}

fn node(view: &View, id: &str) -> usize {
    view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"))
}

#[test]
fn the_core_takes_the_lot_and_the_view_reads_each_axis() {
    let Some(mut view) = open() else { return };
    let mut list = DrawList::new();
    view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 800.0, 600.0), 1.0).expect("a frame");
    assert!(!list.items.is_empty());
    let y = &view.page.nodes[node(&view, "y")].style;
    // visible beside hidden computes to auto: the word holds both axes.
    assert_eq!((y.overflow(), y.overflow_y()), (OVERFLOW_AUTO, 1));
    assert!(y.clips() && y.user_scrolls());
    let c = &view.page.nodes[node(&view, "c")].style;
    assert_eq!((c.overflow(), c.overflow_y()), (4, 2));
    assert!(c.clips() && c.user_scrolls());
    let body = &view.page.nodes[node(&view, "body")].style;
    assert_eq!((body.overflow(), body.overflow_y()), (OVERFLOW_VISIBLE, OVERFLOW_VISIBLE));
    assert!(!body.clips());
    // A letter with an initial-letter does not float.
    let letter = view.page.nodes.iter().find(|n| n.name.as_deref() == Some("::first-letter")).expect("the letter");
    assert_eq!(letter.style.float(), 0);
}

#[test]
fn bundles_of_format_15_and_before_are_read() {
    assert_eq!(lilyframe_host::bundle::VERSION, 15);
    let mut bytes = b"LFBUNDLE".to_vec();
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());
    bytes.extend_from_slice(b"END\0");
    bytes.extend_from_slice(&0u32.to_le_bytes());
    bytes.extend_from_slice(&0u64.to_le_bytes());
    let refused = lilyframe_host::bundle::Bundle::parse(&bytes).err().expect("16 is refused");
    assert!(refused.contains("bundle version 16"), "{refused}");
    bytes[8..12].copy_from_slice(&15u32.to_le_bytes());
    // 15 is taken (this one has no page, which is refused for that).
    assert_eq!(lilyframe_host::bundle::Bundle::parse(&bytes).err().as_deref(), Some("the bundle has no page"));
    bytes[8..12].copy_from_slice(&14u32.to_le_bytes());
    assert_eq!(lilyframe_host::bundle::Bundle::parse(&bytes).err().as_deref(), Some("the bundle has no page"));
}
