//! Form controls in a vertical writing mode (CSS Writing Modes 4 §7.1): as long along their lines as a horizontal one,
//! as thick across them, the browser's paddings turned with them.
use lilyframe_compiler::compiler::{CompiledPage, compile_dom};
use lilyframe_compiler::html;
use lilyframe_compiler::ui::{UiLength, UiLengthUnit, UiStyle};

#[path = "support/in_place.rs"]
mod in_place;
use in_place::options;

fn page(css: &str, body: &str) -> CompiledPage {
    let source = format!("<!DOCTYPE html><html><head><style>{css}</style></head><body>{body}</body></html>");
    compile_dom(html::parse_with(&source, false, true), options())
}

fn style(page: &CompiledPage, name: &str) -> UiStyle {
    *page.tree.nodes.iter().find(|n| n.name.as_deref() == Some(name)).unwrap_or_else(|| panic!("no {name}")).style
}

/// A box's paddings, left, top, right, bottom.
fn padding(page: &CompiledPage, name: &str) -> [f64; 4] {
    let p = style(page, name).padding;
    [p.left, p.top, p.right, p.bottom].map(|p| {
        assert!(p.unit == UiLengthUnit::Points, "{p:?}");
        p.value
    })
}

const CONTROLS: &str = "<input type=\"range\" id=\"r\"><button id=\"b\">b</button><select id=\"s\"><option>a</select><input id=\"t\"><textarea id=\"a\" cols=\"30\" rows=\"2\"></textarea>\
    <select size=\"3\" id=\"l\"><option id=\"o\">a<optgroup label=\"g\" id=\"g\"><option>b</optgroup></select><input type=\"date\" id=\"d\">";

#[test]
fn a_vertical_control_is_as_long_down_the_page() {
    let points = UiLength::Points;
    for mode in ["vertical-rl", "vertical-lr", "sideways-rl", "sideways-lr"] {
        let p = page(&format!("body {{ writing-mode: {mode} }}"), CONTROLS);
        let range = style(&p, "r");
        assert_eq!((range.width, range.height), (points(16.0), points(129.0)), "{mode}");
        let area = style(&p, "a");
        assert!(area.height.value > 2.0 * area.width.value, "{mode}: {:?} by {:?}", area.width, area.height);
        // A field is as thick as its text.
        let field = style(&p, "t");
        assert!(field.width.unit == UiLengthUnit::Auto && field.height.value > 100.0, "{mode}: {:?} by {:?}", field.width, field.height);
        // The rows of a list stand side by side, each a line thick at least.
        let row = style(&p, "o");
        let sizes = (row.width.unit, row.height.unit, row.min_height.unit);
        assert_eq!(sizes, (UiLengthUnit::Auto, UiLengthUnit::Auto, UiLengthUnit::Auto), "{mode}");
        assert!(row.min_width.value > 13.0, "{mode}: {:?}", row.min_width);
    }
    let p = page("", CONTROLS);
    let range = style(&p, "r");
    assert_eq!((range.contain_intrinsic_width, range.contain_intrinsic_height), (points(129.0), points(16.0)));
}

#[test]
fn the_browsers_paddings_turn_with_the_lines() {
    let p = page("", CONTROLS);
    assert_eq!((padding(&p, "b"), padding(&p, "t")), ([6.0, 1.0, 6.0, 1.0], [2.0, 1.0, 2.0, 1.0]));
    assert_eq!((padding(&p, "s"), padding(&p, "o"), padding(&p, "d")), ([4.0, 1.0, 16.0, 1.0], [2.0, 0.0, 2.0, 1.0], [1.0, 0.0, 0.0, 0.0]));
    let p = page("body { writing-mode: vertical-lr }", CONTROLS);
    assert_eq!((padding(&p, "b"), padding(&p, "t")), ([1.0, 6.0, 1.0, 6.0], [1.0, 2.0, 1.0, 2.0]));
    assert_eq!((padding(&p, "s"), padding(&p, "o"), padding(&p, "d")), ([1.0, 4.0, 1.0, 16.0], [0.0, 2.0, 1.0, 2.0], [0.0, 1.0, 0.0, 0.0]));
    // From the other end, and from the right.
    let p = page("body { writing-mode: vertical-rl; direction: rtl }", CONTROLS);
    assert_eq!((padding(&p, "s"), padding(&p, "o"), padding(&p, "d")), ([1.0, 16.0, 1.0, 4.0], [1.0, 2.0, 0.0, 2.0], [0.0, 0.0, 0.0, 1.0]));
    let p = page("body { direction: rtl }", CONTROLS);
    assert_eq!((padding(&p, "s"), padding(&p, "d")), ([16.0, 1.0, 4.0, 1.0], [0.0, 0.0, 1.0, 0.0]));
    // The page's own are where it says.
    let p = page("body { writing-mode: vertical-lr } button { padding: 1px 2px 3px 4px }", CONTROLS);
    assert_eq!(padding(&p, "b"), [4.0, 1.0, 2.0, 3.0]);
}
