//! A fieldset or a button in `display: inline` is one atomic inline-level box, as a replaced element is: Chromium 158's
//! HTMLFieldSetElement::CreateLayoutObject always makes a LayoutFieldset, HTMLButtonElement::CreateLayoutObject a
//! LayoutBlockFlow unless the button is a flex or grid container. An inline box would put the 40x40 box of
//! css/css-display/display-inline-on-block-container.html at 0x0 and the next `<i>` at y 0 instead of 20. A button that is
//! a flex or grid item stays the container's item (blockified). The C# host's UserAgentInlineBlockContainerTests.
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::Node;
use lilyframe_compiler::ui::{UiContain, UiDisplay, UiLength, UiPosition};

fn page(body: &str) -> CompiledPage {
    compile(
        &format!("<!DOCTYPE html><html><head><style>body {{ font: 16px Arial }}</style></head><body>{body}</body></html>"),
        CompileOptions { best_effort: true, viewport_width: 1000.0, ..CompileOptions::default() },
    )
}

fn node<'a>(p: &'a CompiledPage, id: &str) -> &'a Node {
    p.tree.nodes.iter().find(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"))
}

const BOX: &str = "width: 40px; height: 40px; margin: 0; padding: 0; border: none; background: green; display: inline";

#[test]
fn an_inline_fieldset_is_an_atomic_inline() {
    let p = page(&format!("<div><i></i><fieldset id=\"f\" style=\"{BOX}\"></fieldset><i></i></div>"));
    // Its content box as high as its own height leaves it: an inline column flex box, as a button is.
    let f = node(&p, "f");
    assert_eq!(f.style.display, UiDisplay::InlineFlex);
    assert_eq!((f.style.width, f.style.height), (UiLength::Points(40.0), UiLength::Points(40.0)));
    let p = page("<div><i></i><fieldset id=\"f\" style=\"display: inline\"></fieldset></div>");
    assert_eq!(node(&p, "f").style.display, UiDisplay::InlineBlock);
}

#[test]
fn an_inline_button_is_an_atomic_inline() {
    // Its content centred in one anonymous block: an inline column flex box, as a button of display: inline-block is.
    let p = page(&format!("<div><i></i><button id=\"b\" style=\"{BOX}\"></button><i></i></div>"));
    let b = node(&p, "b");
    assert_eq!(b.style.display, UiDisplay::InlineFlex);
    assert_eq!((b.style.width, b.style.height), (UiLength::Points(40.0), UiLength::Points(40.0)));
}

#[test]
fn an_inline_span_stays_inline() {
    let p = page("<div><span id=\"s\" style=\"width: 40px\">x</span></div>");
    assert_eq!(node(&p, "s").style.display, UiDisplay::Inline);
}

#[test]
fn a_button_in_a_flex_or_grid_container_is_its_item() {
    for container in ["flex", "grid"] {
        let p = page(&format!("<div style=\"display: {container}\"><button id=\"b\" style=\"display: inline\">x</button></div>"));
        // Blockified, then a column flex box around its content as any block button.
        assert_eq!(node(&p, "b").style.display, UiDisplay::Flex, "in a {container} container");
    }
}

/// The content box of a button, the anonymous block the compiler puts its content in.
fn content_of<'a>(p: &'a CompiledPage, id: &str) -> &'a Node {
    let button = p.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"));
    p.tree.nodes.iter().skip(button).find(|n| n.name.as_deref() == Some("#button-content")).expect("no #button-content")
}

#[test]
fn an_empty_buttons_content_fills_it_for_its_baseline() {
    // Blink's HTMLButtonElement::AdjustStyle: an empty button's baseline is its content box's bottom
    // (css/css-sizing/stretch/stretch-inline-size-001.html, display-inline-on-block-container.html).
    let p = page(&format!("<div><i></i><button id=\"b\" style=\"{BOX}\"> </button><i></i></div>"));
    assert_eq!(content_of(&p, "b").style.grow, 1.0);
    let p = page("<div><button id=\"b\">OK</button></div>");
    assert_eq!(content_of(&p, "b").style.grow, 0.0);
}

/// A button's anonymous content is no containing block of what is absolute in it: a badge in a `position: relative`
/// button refers to the button (Chromium 158), and percentage heights pass through it.
#[test]
fn a_buttons_content_is_an_anonymous_box() {
    let p = page("<button id=\"b\" style=\"position: relative\"><i style=\"position: absolute; inset: 4px\"></i></button>");
    let content = &content_of(&p, "b").style;
    assert_eq!((content.position, content.contain), (UiPosition::Static, UiContain::Anonymous));
    assert_eq!(content.inset.top, UiLength::Auto);
    assert_eq!(node(&p, "b").style.position, UiPosition::Relative);
}
