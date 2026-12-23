//! A marquee as Chromium 158's html.css (l. 82) sets it: `marquee { display: inline-block; width:
//! -webkit-fill-available; }`. An inline box would drop the author's width and height (an empty one is 0x0), as in
//! css/css-grid/abspos/grid-positioned-item-dynamic-change-005.html, positioned-grid-descendants-017.html and
//! positioned-grid-items-023.html, where a 25x25 marquee is the positioned item. The C# host's UserAgentMarqueeTests.
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::Node;
use lilyframe_compiler::ui::{UiDisplay, UiLength, UiOverflow, UiWhiteSpace};

fn page(body: &str) -> CompiledPage {
    compile(
        &format!("<!DOCTYPE html><html><head><style>body {{ font: 16px Arial }}</style></head><body>{body}</body></html>"),
        CompileOptions { best_effort: true, viewport_width: 1000.0, ..CompileOptions::default() },
    )
}

fn node<'a>(p: &'a CompiledPage, id: &str) -> &'a Node {
    p.tree.nodes.iter().find(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"))
}

#[test]
fn a_marquee_is_an_inline_block_filling_its_line() {
    let p = page("<marquee id=\"m\"></marquee>");
    let m = node(&p, "m");
    assert_eq!(m.style.display, UiDisplay::InlineBlock);
    assert_eq!(m.style.width, UiLength::Stretch);
}

/// On one line, cut to its box, whose bottom is its baseline then (Blink's HTMLMarqueeElement, whose shadow tree says so;
/// Chromium 152, WPT filter-effects `filter-url-to-non-existent-filter-001`); one that goes up or down wraps.
#[test]
fn a_marquee_cuts_its_one_line() {
    let p = page("<marquee id=\"m\">a b</marquee><marquee id=\"u\" direction=\"Up\">a b</marquee>");
    let of = |id: &str| node(&p, id).style.overflow;
    assert!(of("m") == UiOverflow::Hidden && of("u") != UiOverflow::Visible, "{:?}", of("u"));
    let texts: Vec<UiWhiteSpace> = p.tree.nodes.iter().filter(|n| n.text.is_some()).map(|n| n.style.white_space).collect();
    assert_eq!((texts.len(), texts[0] != texts[1]), (2, true));
}

#[test]
fn the_authors_width_and_height_apply_to_a_marquee() {
    let p = page("<marquee id=\"m\" style=\"width: 25px; height: 25px\"></marquee>");
    let m = node(&p, "m");
    assert_eq!(m.style.display, UiDisplay::InlineBlock);
    assert_eq!((m.style.width, m.style.height), (UiLength::Points(25.0), UiLength::Points(25.0)));
}
