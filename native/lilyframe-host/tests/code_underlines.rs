//! A code line's underlines as Edge draws them (Tadpole's code panel underlines a compile error's tokens): the line's
//! indent, a span of white space alone, is underlined too, and `text-underline-offset` moves the line down from the
//! baseline. Laid out by the real core; needs Windows' fonts (skipped elsewhere).

use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::view::View;

#[path = "support/fake_host.rs"]
mod fake_host;
use fake_host::FakeHost;

fn draw(view: &mut View) -> DrawList {
    let mut list = DrawList::new();
    view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 400.0, 200.0), 1.0).expect("a frame");
    list
}

/// The rects drawn in this colour, left to right then top to bottom.
fn rects(list: &DrawList, rgba: u32) -> Vec<Rect> {
    let mut out: Vec<Rect> = list.items.iter().filter(|i| i.rgba == rgba).map(|i| i.rect).collect();
    out.sort_by(|a, b| (a.y, a.x).partial_cmp(&(b.y, b.x)).unwrap());
    out
}

fn open(name: &str, body: &str) -> lilyframe_host::Opened {
    let dir = std::env::temp_dir().join(format!("lilyframe-host-code-underlines-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let page = format!(
        "<!doctype html><html><head><style>body {{ margin: 0 }} pre {{ margin: 0; font: 16px/24px Arial }} \
         .e {{ text-decoration: underline; text-decoration-color: #ff0000 }} .b {{ text-decoration-color: #0000ff }} \
         .o {{ text-underline-offset: 4px }}</style></head><body>{body}</body></html>"
    );
    std::fs::write(dir.join("index.html"), page).unwrap();
    lilyframe_host::open_site(&dir.to_string_lossy(), "index.html", 400.0, 200.0, None).unwrap()
}

#[test]
fn a_code_line_s_indent_is_underlined_with_its_tokens() {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    let mut opened = open("indent", r#"<pre><span><span class="e">    </span><span class="e">ab</span></span></pre>"#);
    let red = rects(&draw(&mut opened.view), 0xFF0000FF);
    assert!(!red.is_empty(), "no underline");
    // From the line's start (the indent's) to the token's end, on one line.
    assert!(red[0].x.abs() < 0.5, "the indent is not underlined: {red:?}");
    assert!(red.iter().all(|r| (r.y - red[0].y).abs() < 0.5), "{red:?}");
}

#[test]
fn text_underline_offset_moves_the_underline_down_from_the_baseline() {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    let mut opened = open("offset", r#"<pre><span class="e">abc</span><span class="e b o">abc</span></pre>"#);
    let list = draw(&mut opened.view);
    let (auto, moved) = (rects(&list, 0xFF0000FF), rects(&list, 0x0000FFFF));
    assert!(!auto.is_empty() && !moved.is_empty(), "{auto:?} {moved:?}");
    // At 16 px Edge draws the automatic underline a pixel under the baseline (half its 1.6 px thickness, rounded up),
    // and one offset 4px four pixels under it: three pixels lower.
    assert!((moved[0].y - auto[0].y - 3.0).abs() < 0.5, "auto {auto:?}, offset {moved:?}");
}

/// `text-decoration-thickness` (Kassina's 6px links): the line drawn that thick, rounded to whole pixels, and moved down
/// by Blink's gap under the baseline, max(1, ceil(thickness / 2)): at 16 px the automatic 1.6 px line is a pixel under
/// the baseline, a 6px one three pixels under it and six pixels thick, a 1px one a pixel under it and one thick (Edge).
#[test]
fn text_decoration_thickness_sets_the_line_s_thickness_and_its_gap() {
    if !std::path::Path::new("C:/Windows/Fonts/arial.ttf").exists() {
        return;
    }
    let mut opened = open(
        "thickness",
        r#"<pre><span class="e">abc</span><span class="e b" style="text-decoration-thickness: 6px">abc</span><span class="e" style="text-decoration-color: #00ff00; text-decoration-thickness: 1px">abc</span></pre>"#,
    );
    let list = draw(&mut opened.view);
    let (auto, six, one) = (rects(&list, 0xFF0000FF), rects(&list, 0x0000FFFF), rects(&list, 0x00FF00FF));
    assert!(!auto.is_empty() && !six.is_empty() && !one.is_empty(), "{auto:?} {six:?} {one:?}");
    assert!((six[0].h - 6.0).abs() < 0.01 && (one[0].h - 1.0).abs() < 0.01, "six {six:?}, one {one:?}");
    assert!((six[0].y - auto[0].y - 2.0).abs() < 0.5, "auto {auto:?}, six {six:?}");
    assert!((one[0].y - auto[0].y).abs() < 0.5, "auto {auto:?}, one {one:?}");
}
