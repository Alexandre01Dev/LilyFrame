//! A marquee as Chromium 158's html.css (l. 82) sets it: `marquee { display: inline-block; width:
//! -webkit-fill-available; }`. An inline box would drop the author's width and height (an empty one is 0x0), as in
//! css/css-grid/abspos/grid-positioned-item-dynamic-change-005.html, positioned-grid-descendants-017.html and
//! positioned-grid-items-023.html, where a 25x25 marquee is the positioned item. The C# host's UserAgentMarqueeTests.
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::Node;
use lilyframe_compiler::ui::{UiDisplay, UiLength};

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

#[test]
fn the_authors_width_and_height_apply_to_a_marquee() {
    let p = page("<marquee id=\"m\" style=\"width: 25px; height: 25px\"></marquee>");
    let m = node(&p, "m");
    assert_eq!(m.style.display, UiDisplay::InlineBlock);
    assert_eq!((m.style.width, m.style.height), (UiLength::Points(25.0), UiLength::Points(25.0)));
}
