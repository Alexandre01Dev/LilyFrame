//! A scrolling box's bars over all it clips, positioned rows too (painted after its in-flow content, its clip pushed
//! again around them: drawn where its own clip closed, its bars went under them), and in the macOS overlay look's
//! colours for what is behind them: a light thumb over a dark box, a dark one over a light box (as Chromium and AppKit).
//! Laid out by the real core with the system's fonts (skipped without them).

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::scrollbar::{ScrollbarStyle, Textures};
use lilyframe_host::view::{Glyph, Host, ImageTexture, View, ViewOptions};
use lilyframe_host::{Pointer, PointerKind};

struct FakeHost;

impl Textures for FakeHost {
    fn texture(&mut self, _: &str, _: u32, _: u32, make: &mut dyn FnMut() -> Vec<u8>) -> u32 {
        make();
        1
    }
}

impl Host for FakeHost {
    fn glyph(&mut self, _: &str, _: f32, _: u32) -> Option<Glyph> {
        None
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
    std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() || std::path::Path::new("/System/Library/Fonts").exists()
}

/// A page whose box `#list` scrolls over `background`, a positioned green row in it (and an in-flow red one).
fn page(background: &str) -> String {
    format!(
        r#"<!doctype html><html><head></head><body style="margin: 0; background: {background}">
<div id="list" style="width: 200px; height: 100px; overflow: auto">
<div style="height: 30px; background: #ff0000"></div>
<div style="position: relative; height: 400px; background: #00ff00"></div>
</div>
</body></html>"#
    )
}

fn open(name: &str, html: &str) -> lilyframe_host::Opened {
    let dir = std::env::temp_dir().join(format!("lilyframe-host-box-bars-over-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), html).unwrap();
    let folder = dir.to_string_lossy().into_owned();
    let options = ViewOptions { scrollbar: ScrollbarStyle::macos(), ..ViewOptions::default() };
    lilyframe_host::open_site(&folder, "index.html", 800.0, 600.0, Some(options)).expect("the page opens")
}

fn draw(view: &mut View) -> DrawList {
    let mut list = DrawList::new();
    view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 800.0, 600.0), 1.0).expect("a frame");
    list
}

fn node(view: &View, id: &str) -> usize {
    view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"))
}

/// The box's thumb as drawn: its index in the list and its colour.
fn thumb(view: &View, list: &DrawList, id: &str) -> (usize, u32) {
    let b = node(view, id);
    let &(_, upright, _, _) = view.box_geometry.iter().find(|g| g.0 == b).expect("the box's bars");
    assert!(upright.shown, "{upright:?}");
    let at = list.items.iter().rposition(|i| i.rect == upright.thumb).expect("the thumb drawn");
    (at, list.items[at].rgba)
}

#[test]
fn a_box_bars_go_over_the_positioned_rows_it_clips() {
    if !fonts() {
        return;
    }
    let mut opened = open("order", &page("#ffffff"));
    let view = &mut opened.view;
    let list = draw(view);
    let green = list.items.iter().position(|i| i.rgba == 0x00FF00FF).expect("the positioned row");
    let red = list.items.iter().position(|i| i.rgba == 0xFF0000FF).expect("the in-flow row");
    let (at, _) = thumb(view, &list, "list");
    assert!(red < green, "the positioned row after the in-flow one");
    assert!(at > green, "the thumb ({at}) over the positioned row ({green})");
}

#[test]
fn the_overlay_look_follows_the_background_behind_the_box() {
    if !fonts() {
        return;
    }
    let mut dark = open("dark", &page("#1e1e1e"));
    let list = draw(&mut dark.view);
    let (_, rgba) = thumb(&dark.view, &list, "list");
    assert_eq!(rgba & 0xFFFF_FF00, 0xFFFF_FF00, "a light thumb over a dark page: {rgba:08X}");

    let mut light = open("light", &page("#f4f4f4"));
    let list = draw(&mut light.view);
    let (_, rgba) = thumb(&light.view, &list, "list");
    assert_eq!(rgba & 0xFFFF_FF00, 0, "a dark thumb over a light page: {rgba:08X}");
}

/// An app's page (Electron's windows, `--app`) leaves no room beside a scrolling box for an overlay bar, as a site's
/// does: its first compilation took the default 15 px gutter, the box's rows 185 px wide, until a recompile.
#[test]
fn an_app_page_leaves_no_gutter_for_an_overlay_bar() {
    if !fonts() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-box-bars-over-app-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), page("#ffffff")).unwrap();
    let options = ViewOptions { scrollbar: ScrollbarStyle::macos(), ..ViewOptions::default() };
    let folder = dir.to_string_lossy().into_owned();
    let mut opened = lilyframe_host::open_app_as(&folder, "index.html", 800.0, 600.0, Some(options), false, |_| None).expect("the app opens");
    let view = &mut opened.view;
    let b = node(view, "list");
    assert_eq!(view.page.nodes[b].style.scrollbar_width(), 0.0, "no gutter for an overlay bar");
    let list = draw(view);
    let green = list.items.iter().find(|i| i.rgba == 0x00FF00FF).expect("the positioned row");
    assert_eq!(green.rect.w, 200.0, "the row as wide as its box: {:?}", green.rect);
}

/// Boxes asking for their own bars, stacked 100 px apart on a white page: none drawn, thin, coloured (another thumb
/// colour hovered), the page's own (`::-webkit-scrollbar`, 8 px).
const OWN_BARS: &str = r#"<!doctype html><html><head><style>
  .box { width: 200px; height: 100px; overflow: auto }
  .box > div { height: 400px }
  #none { scrollbar-width: none }
  #thin { scrollbar-width: thin }
  #coloured { scrollbar-color: #336699 #112233 }
  #coloured:hover { scrollbar-color: #993366 #112233 }
  .w::-webkit-scrollbar { width: 8px }
  .w::-webkit-scrollbar-thumb { background: #888888; border-radius: 4px }
</style></head><body style="margin: 0; background: #ffffff">
<div class="box" id="none"><div></div></div><div class="box" id="thin"><div></div></div>
<div class="box" id="coloured"><div></div></div><div class="box w" id="webkit"><div></div></div>
</body></html>"#;

/// The box's vertical bar's geometry as last drawn.
fn bar_of(view: &View, id: &str) -> Option<lilyframe_host::scrollbar::Geometry> {
    let b = node(view, id);
    view.box_geometry.iter().find(|g| g.0 == b).map(|g| g.1)
}

#[test]
fn scrollbar_width_none_hides_a_box_bars_and_it_still_scrolls() {
    if !fonts() {
        return;
    }
    let mut opened = open("none", OWN_BARS);
    let view = &mut opened.view;
    draw(view);
    let b = node(view, "none");
    assert!(view.page.nodes[b].scrollbar.as_ref().is_some_and(|s| s.hidden), "{:?}", view.page.nodes[b].scrollbar);
    assert!(bar_of(view, "none").is_none(), "no bar drawn nor hit");
    assert!(view.doc.scroll_state(b).is_some_and(|s| s.max_y > 0.0), "it still scrolls");
    // The other boxes keep theirs.
    assert!(bar_of(view, "thin").is_some() && bar_of(view, "webkit").is_some());
}

#[test]
fn thin_and_coloured_bars_take_their_look() {
    if !fonts() {
        return;
    }
    let mut opened = open("thin", OWN_BARS);
    let view = &mut opened.view;
    let list = draw(view);
    // Thin over the overlay look: a 5 px thumb (7 px stock), in the look's colour over the white page.
    let thin = bar_of(view, "thin").expect("the thin box's bar");
    assert_eq!(thin.thumb.w, 5.0, "{thin:?}");
    let (_, rgba) = thumb(view, &list, "thin");
    assert_eq!(rgba, ScrollbarStyle::macos().thumb, "the stock dark thumb over a light page");
    // scrollbar-color: its thumb's colour.
    let (_, rgba) = thumb(view, &list, "coloured");
    assert_eq!(rgba, 0x336699FF);
    // The page's own: as wide as its ::-webkit-scrollbar, its thumb's colour, laid out beside its rows.
    let w = node(view, "webkit");
    assert_eq!(view.page.nodes[w].style.scrollbar_width(), 8.0);
    let webkit = bar_of(view, "webkit").expect("the webkit box's bar");
    assert_eq!(webkit.thumb.w, 8.0, "{webkit:?}");
    let (_, rgba) = thumb(view, &list, "webkit");
    assert_eq!(rgba, 0x888888FF);
}

#[test]
fn a_hovered_box_takes_its_hovered_scrollbar_color() {
    if !fonts() {
        return;
    }
    let mut opened = open("hover", OWN_BARS);
    let view = &mut opened.view;
    draw(view);
    view.pointer(&mut FakeHost, Pointer { kind: PointerKind::Move, x: 100.0, y: 250.0, button: 0, notches: 0.0, shift: false });
    draw(view);
    let list = draw(view);
    let (_, rgba) = thumb(view, &list, "coloured");
    assert_eq!(rgba, 0x993366FF, "the :hover rule's thumb: {rgba:08X}");
}

/// A box's bars stay inside its clip, its padding box rounded as its inner border (Chromium's): drawn after the clip
/// closed, a track (a pixel longer at each end, for the window's edges) covered the box's border and corners.
#[test]
fn a_box_bars_are_clipped_to_its_rounded_padding_box() {
    if !fonts() {
        return;
    }
    let html = r#"<!doctype html><html><head><style>
  .box { width: 200px; height: 100px; overflow: auto; border: 4px solid #ff00ff; border-radius: 12px }
  .box > div { height: 400px }
  .box::-webkit-scrollbar { width: 10px }
  .box::-webkit-scrollbar-thumb { background: #888888 }
  .box::-webkit-scrollbar-track { background: #00ffff }
</style></head><body style="margin: 0; padding: 20px; background: #ffffff">
<div class="box" id="list"><div></div></div>
</body></html>"#;
    let mut opened = open("clipped", html);
    let view = &mut opened.view;
    let list = draw(view);
    let track = list.items.iter().find(|i| i.rgba == 0x00FFFFFF).expect("the track drawn");
    assert!(track.clip >= 0, "the track drawn inside a clip");
    let clip = list.clips[track.clip as usize];
    // The padding box: inside the 4 px border of the box at (20, 20), 208 by 108.
    assert_eq!((clip.x, clip.y, clip.w, clip.h), (24.0, 24.0, 200.0, 100.0), "the box's padding box: {clip:?}");
    // The very clip its thumb is drawn in, as its content is (rounded by the list's mask).
    let thumb = list.items.iter().find(|i| i.rgba == 0x888888FF).expect("the thumb");
    assert_eq!(thumb.clip, track.clip, "the thumb in the same clip");
}
