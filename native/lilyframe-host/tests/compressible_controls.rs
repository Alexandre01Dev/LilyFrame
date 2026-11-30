//! Form controls' own inline sizes as FrogLight lays them out (document ABI 49): an HTML page compiled, sent to the real
//! core, its boxes read back. A text field, a text area and a menu list are sized by their `size`, `cols` or widest
//! option, never by their value or placeholder, and with a percentage width their min-content contribution is their
//! border and padding (Blink `LayoutTextControl::ComputeIntrinsicLogicalWidths`, `LayoutMenuList`; CSS Sizing 3
//! §5.2.2). The expected widths are Chromium 158's on the same page. On macOS a field's intrinsic width is Blink's
//! (Arial at 16 px: 166 for 20 characters, 46 for 5; a text area of 20 columns in Menlo, 216; measured in Brave
//! 1.100); elsewhere the compiler's fixed proportions (195 and 75), which are not measured.
//!
//! VS Code's Problems filter ran under the panel's icons: its `<input style="width: 100%">`, in `flex: 1` boxes,
//! kept its placeholder's width as their automatic minimum. Needs the system's fonts (skipped without them).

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

fn fonts() -> bool {
    std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() || std::path::Path::new("/System/Library/Fonts/Supplemental/Arial.ttf").exists()
}

/// The page opened `width` wide and laid out (one frame drawn); None without the system's fonts.
fn open(page: &str, name: &str, width: f64) -> Option<View> {
    if !fonts() {
        return None;
    }
    let dir = std::env::temp_dir().join(format!("lilyframe-host-compressible-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("index.html"), page).unwrap();
    let mut view = lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", width, 600.0, Some(ViewOptions::default())).unwrap().view;
    let mut list = DrawList::new();
    view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, width as f32, 600.0), 1.0).expect("a frame");
    let _ = std::fs::remove_dir_all(&dir);
    Some(view)
}

/// `#id`'s border box: x and width.
fn place(view: &View, id: &str) -> (f64, f64) {
    let n = view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"));
    let b = view.doc.box_of(n).unwrap_or_else(|| panic!("#{id} has no box"));
    (b.x, b.width)
}

fn width(view: &View, id: &str) -> f64 {
    place(view, id).1
}

/// A field of 20 and of 5 characters, its border and padding (8) included: Chromium's on macOS, the compiler's own
/// proportions elsewhere.
const FIELD_20: f64 = if cfg!(target_os = "macos") { 174.0 } else { 203.0 };
const FIELD_5: f64 = if cfg!(target_os = "macos") { 54.0 } else { 83.0 };

const LONG: &str = "A placeholder far longer than the room and than the intrinsic width of any field of twenty characters";

/// The controls' font size, border and padding fixed (8 across), so that their widths are the page's, not the
/// platform's.
const STYLE: &str = "body { margin: 0; font: 12px Arial, sans-serif } .row { display: flex; width: 100px; margin-bottom: 4px } \
    .one { flex: 1 } .fit { overflow: hidden; margin-bottom: 4px } .fit > div { float: left } \
    input, textarea, select { font-size: 16px; border: 1px solid #767676; padding: 0 3px; margin: 0 }";

/// VS Code's panel filter, its rules as views.css and inputBox.css give them: the filter's box `flex: 1` in an action
/// item at most 200 wide, the input `width: 100%` with a placeholder longer than that, the panel's icons after it.
const FILTER: &str = r#"<!doctype html><html><head><style>
body { margin: 0; font: 12px Arial, sans-serif }
.bar { display: flex; height: 35px; align-items: center; justify-content: flex-end }
.item { display: block; position: relative }
.item.f { display: flex; max-width: 200px; min-width: 150px; margin-right: 10px }
.vf { display: flex; align-items: center; flex: 1; position: relative }
.ib { position: relative; display: block; box-sizing: border-box; height: 24px; font-size: 12px; flex: 1 }
.ibw { position: relative; width: 100% }
.ibw > .input { display: inline-block; box-sizing: border-box; width: 100%; height: 100%; padding: 4px 25px 4px 6px; border: none; text-overflow: ellipsis; font: inherit }
.ctl { position: absolute; top: 0; bottom: 0; right: 0; display: flex; align-items: center; width: 20px; background: #888 }
.ico { width: 22px; height: 22px; background: #444; margin: 0 2px }
</style></head><body>
<div class=bar><div class="item f" id=item><div class=vf id=vf><div class=ib id=ib><div class=ibw id=ibw><input class=input id=input placeholder="Filter (e.g. text, **/*.ts, !**/node_modules/**, @source:ts)"></div></div><div class=ctl id=ctl></div></div></div><div class=item><div class=ico id=icon></div></div><div class=item><div class=ico></div></div></div>
</body></html>"#;

#[test]
fn vs_code_s_filter_ends_before_the_panel_s_icons() {
    for bar in [600.0, 330.0, 260.0] {
        let Some(view) = open(FILTER, &format!("filter-{bar}"), bar) else { return };
        let (item_x, item_width) = place(&view, "item");
        let end = item_x + item_width;
        for id in ["vf", "ib", "ibw", "input"] {
            let (x, w) = place(&view, id);
            assert!(x >= item_x && x + w <= end + 1e-6, "{bar}: #{id} at {x} + {w} past the item's end {end}");
        }
        let (icon, _) = place(&view, "icon");
        assert!(end + 10.0 <= icon + 1e-6, "{bar}: the item ends at {end}, its margin past the icons at {icon}");
        // Within its maximum and minimum: the filter takes 200 where the bar has the room, 150 where it does not.
        assert!((150.0..=200.0).contains(&item_width), "{bar}: {item_width}");
        assert_eq!(width(&view, "input"), item_width, "{bar}");
    }
}

#[test]
fn a_field_s_percentage_width_shrinks_in_a_flex_one_item() {
    let page = format!(
        "<!doctype html><html><head><style>{STYLE}</style></head><body>\
         <div class=row><div class=one id=full-item><input id=full style=\"width: 100%; box-sizing: border-box\" placeholder=\"{LONG}\"></div></div>\
         <div class=row><div class=one id=content-item><input id=content style=\"width: 100%\" value=\"{LONG}\"></div></div>\
         <div class=row><div class=one id=half-item><input id=half style=\"width: 50%\" placeholder=\"{LONG}\"></div></div>\
         <div class=row><div class=one id=calc-item><input id=calc style=\"width: calc(100% - 10px)\" placeholder=\"{LONG}\"></div></div>\
         <div class=row><div class=one id=block-item><input id=block style=\"width: 100%; display: block\" placeholder=\"{LONG}\"></div></div>\
         <div class=row><div class=one id=min-item><input id=min style=\"width: 100%; min-width: 120px\" placeholder=\"{LONG}\"></div></div>\
         <div class=row><div class=one id=padded-item><input id=padded style=\"width: 100%; box-sizing: border-box; padding: 0 40px\" placeholder=\"{LONG}\"></div></div>\
         <div class=row><div class=one id=search-item><input id=search type=search style=\"width: 100%; box-sizing: border-box\" placeholder=\"{LONG}\"></div></div>\
         <div class=row><div class=one id=area-item><textarea id=area style=\"width: 100%; box-sizing: border-box\" placeholder=\"{LONG}\"></textarea></div></div>\
         <div class=row><div class=one id=select-item><select id=select style=\"width: 100%; box-sizing: border-box\"><option>{LONG}</option></select></div></div>\
         <div class=row><input id=flexed style=\"width: 100%\" placeholder=\"{LONG}\"></div>\
         </body></html>"
    );
    let Some(view) = open(&page, "shrink", 800.0) else { return };
    for (item, field, widths) in [
        ("full-item", "full", (100.0, 100.0)),
        ("content-item", "content", (100.0, 108.0)),
        ("half-item", "half", (100.0, 58.0)),
        ("calc-item", "calc", (100.0, 98.0)),
        ("block-item", "block", (100.0, 108.0)),
        ("min-item", "min", (128.0, 136.0)),
        ("padded-item", "padded", (100.0, 100.0)),
        ("search-item", "search", (100.0, 100.0)),
        ("area-item", "area", (100.0, 100.0)),
        ("select-item", "select", (100.0, 100.0)),
    ] {
        assert_eq!((width(&view, item), width(&view, field)), widths, "#{field}");
    }
    // The field itself the flex item: its content size suggestion is nothing, so it shrinks to the row.
    assert_eq!(width(&view, "flexed"), 100.0);
}

#[test]
fn a_field_s_intrinsic_width_is_its_size_s_whatever_its_text() {
    let page = format!(
        "<!doctype html><html><head><style>{STYLE}</style></head><body>\
         <div class=fit><div id=value-fit><input id=value style=\"width: 100%\" value=\"{LONG}\"></div></div>\
         <div class=fit><div id=five-fit><input id=five size=5 style=\"width: 100%\" placeholder=\"{LONG}\"></div></div>\
         <div class=fit><div id=auto-fit><input id=auto placeholder=\"{LONG}\"></div></div>\
         <div class=fit><div id=short-fit><input id=short placeholder=\"Hi\"></div></div>\
         <div class=fit><div id=area-fit><textarea id=area style=\"width: 100%\" placeholder=\"{LONG}\"></textarea></div></div>\
         <div class=row id=fixed-row><input id=fixed style=\"width: 300px\" placeholder=\"Short\"></div>\
         <div class=row id=fixed-value-row><input id=fixed-value style=\"width: 300px\" value=\"{LONG}\"></div>\
         <div class=row><input id=auto-item placeholder=\"Hi\"></div>\
         <div style=\"display: inline-block\" id=inline><input id=inline-field placeholder=\"{LONG}\"></div>\
         </body></html>"
    );
    let Some(view) = open(&page, "intrinsic", 800.0) else { return };
    // A float shrinks to its field's max-content contribution: its size's width and its border and padding.
    assert_eq!((width(&view, "value-fit"), width(&view, "value")), (FIELD_20, FIELD_20 + 8.0));
    assert_eq!((width(&view, "five-fit"), width(&view, "five")), (FIELD_5, FIELD_5 + 8.0));
    assert_eq!((width(&view, "auto-fit"), width(&view, "auto")), (FIELD_20, FIELD_20));
    assert_eq!((width(&view, "short-fit"), width(&view, "short")), (FIELD_20, FIELD_20));
    assert_eq!(width(&view, "inline"), FIELD_20);
    // A text area: its columns' width, not its placeholder's.
    let (area_fit, area) = (width(&view, "area-fit"), width(&view, "area"));
    assert!(area_fit < 250.0 && area == area_fit + 8.0, "{area_fit} {area}");
    // Its font is the UA's monospace (Menlo, 16 px): 20 columns of 10 and its scrollbar's 16 (Brave: 216).
    if cfg!(target_os = "macos") {
        assert_eq!(area_fit, 216.0 + 8.0);
    }
    // A flex item: its automatic minimum is its size's width, not its text's, short or long (Chromium 158: its
    // intrinsic width there, for both a short placeholder and a long value).
    assert_eq!(width(&view, "fixed"), FIELD_20);
    assert_eq!(width(&view, "fixed-value"), FIELD_20);
    assert_eq!(width(&view, "auto-item"), FIELD_20);
}

#[test]
fn other_boxes_keep_their_min_content_widths() {
    let page = format!(
        "<!doctype html><html><head><style>{STYLE}</style></head><body>\
         <div class=row><div class=one id=max-item><select id=max style=\"max-width: 100%\"><option>{LONG}</option></select></div></div>\
         <div class=row><div class=one id=contained-item><div id=contained style=\"width: 100%; contain: inline-size; contain-intrinsic-width: 150px; white-space: nowrap\">{LONG}</div></div></div>\
         <div class=row><div class=one id=canvas-item><canvas id=canvas width=300 height=10 style=\"max-width: 100%\"></canvas></div></div>\
         <div class=row><div class=one id=button-item><button id=button style=\"width: 100%; white-space: nowrap\">{LONG}</button></div></div>\
         </body></html>"
    );
    let Some(view) = open(&page, "others", 800.0) else { return };
    // A percentage maximum width does not compress a control (Chromium 158: its widest option's width).
    let (max_item, max) = (width(&view, "max-item"), width(&view, "max"));
    assert!(max_item > 300.0 && max == max_item, "{max_item} {max}");
    // Size containment alone is no control: its contain-intrinsic-width is its minimum (Chromium: 150).
    assert_eq!((width(&view, "contained-item"), width(&view, "contained")), (150.0, 150.0));
    // An image's (a canvas's) percentage maximum width is compressed.
    assert_eq!(width(&view, "canvas-item"), 100.0);
    // A button is no text control: its nowrap label is its minimum.
    let button = width(&view, "button-item");
    assert!(button > 300.0, "{button}");
}

/// A frame drawn again: its draw list.
fn draw(view: &mut View, width: f64) -> DrawList {
    let mut list = DrawList::new();
    view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, width as f32, 600.0), 1.0).expect("a frame");
    list
}

/// `#id`'s border box: x, y, width and height.
fn border_box(view: &View, id: &str) -> (f32, f32, f32, f32) {
    let n = view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"));
    let b = view.doc.box_of(n).unwrap_or_else(|| panic!("#{id} has no box"));
    (b.x as f32, b.y as f32, b.width as f32, b.height as f32)
}

/// The glyphs (`FakeHost`'s texture 7) whose middle is within `top..bottom`, each with the clip it is drawn in.
fn glyphs_between(list: &DrawList, top: f32, bottom: f32) -> Vec<(Rect, Option<Rect>)> {
    list.items
        .iter()
        .filter(|i| i.texture == 7 && (top..bottom).contains(&(i.rect.y + i.rect.h / 2.0)))
        .map(|i| (i.rect, (i.clip >= 0).then(|| list.clips[i.clip as usize])))
        .collect()
}

#[test]
fn a_shrunken_field_s_text_shows_within_its_content_box() {
    // Chromium clips a field's text to its inner editor, the field's content box across, and to the field's padding
    // box down (its `overflow: clip`): a long placeholder or value in a field shrunk to 100 px does not run past it.
    let page = format!(
        "<!doctype html><html><head><style>{STYLE} .row {{ height: 40px; align-items: center }} \
         input {{ padding: 2px 9px 2px 5px }}</style></head><body>\
         <div class=row><div class=one><input id=placeholder style=\"width: 100%; box-sizing: border-box\" placeholder=\"{LONG}\"></div></div>\
         <div class=row><div class=one><input id=value style=\"width: 100%; box-sizing: border-box\" value=\"{LONG}\"></div></div>\
         <div class=row><input id=fixed style=\"width: 60px\" value=\"{LONG}\"></div>\
         </body></html>"
    );
    let Some(mut view) = open(&page, "clip", 800.0) else { return };
    let list = draw(&mut view, 800.0);
    for id in ["placeholder", "value", "fixed"] {
        let (x, y, w, h) = border_box(&view, id);
        let (left, right) = (x + 1.0 + 5.0, x + w - 1.0 - 9.0);
        let glyphs = glyphs_between(&list, y, y + h);
        assert!(glyphs.iter().any(|(r, _)| r.x >= right), "#{id}: its text is longer than its box (the test's premise)");
        for (glyph, clip) in glyphs {
            let clip = clip.unwrap_or_else(|| panic!("#{id}: a glyph at {} drawn unclipped", glyph.x));
            assert!((clip.x - left).abs() < 0.01 && (clip.right() - right).abs() < 0.01, "#{id}: clipped across at {clip:?}, its content box {left}..{right}");
            assert!((clip.y - (y + 1.0)).abs() < 0.01 && (clip.bottom() - (y + h - 1.0)).abs() < 0.01, "#{id}: clipped down at {clip:?}, its padding box");
        }
    }
}

#[test]
fn vs_code_s_filter_text_stops_before_the_panel_s_icons() {
    for bar in [600.0, 260.0] {
        let Some(mut view) = open(FILTER, &format!("filter-text-{bar}"), bar) else { return };
        let list = draw(&mut view, bar);
        let (x, y, w, h) = border_box(&view, "input");
        let (icon, ..) = border_box(&view, "icon");
        let glyphs = glyphs_between(&list, y, y + h);
        assert!(!glyphs.is_empty(), "{bar}: the placeholder is drawn");
        for (glyph, clip) in glyphs {
            let clip = clip.unwrap_or_else(|| panic!("{bar}: a glyph at {} drawn unclipped", glyph.x));
            // Its padding (6 left, 25 right, where VS Code's buttons go) left out, well before the icons.
            assert!((clip.x - (x + 6.0)).abs() < 0.01 && (clip.right() - (x + w - 25.0)).abs() < 0.01, "{bar}: {clip:?}");
            assert!(clip.right() < icon, "{bar}: the placeholder shows up to {}, the icons at {icon}", clip.right());
        }
    }
}

#[test]
fn a_text_area_s_text_keeps_the_core_s_clip() {
    // A text area is its own scroll container (the core clips it at its padding box): no clip of the host's.
    let page = format!(
        "<!doctype html><html><head><style>{STYLE}</style></head><body>\
         <textarea id=area style=\"width: 100px; padding: 0 9px; white-space: pre\">{LONG}</textarea></body></html>"
    );
    let Some(mut view) = open(&page, "area-clip", 800.0) else { return };
    let list = draw(&mut view, 800.0);
    let (x, y, w, h) = border_box(&view, "area");
    for (glyph, clip) in glyphs_between(&list, y, y + h) {
        let clip = clip.unwrap_or_else(|| panic!("a glyph at {} drawn unclipped", glyph.x));
        assert!((clip.x - (x + 1.0)).abs() < 0.01 && (clip.right() - (x + w - 1.0)).abs() < 0.01, "{clip:?}");
    }
}
