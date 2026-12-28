//! The borders of HTML's old table attributes, `border`, `bordercolor`, `rules` and `frame`, as Blink maps them
//! (`html_table_element.cc`).
use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::ui::*;

/// The borders (top, right, bottom, left) of a table with these attributes, of its cell, its body and its column group; and
/// whether its borders collapse.
fn borders(attributes: &str, css: &str) -> ([UiEdges; 4], bool) {
    let html = format!(
        "<!DOCTYPE html><style>{css}</style><table id=t {attributes}><colgroup id=g><col></colgroup><tbody id=b><tr><td id=c>x</td></tr></tbody></table>"
    );
    let p: CompiledPage = compile(&html, CompileOptions { viewport_width: 800.0, viewport_height: 600.0, best_effort: true, ..CompileOptions::default() });
    let style = |id: &str| &p.tree.nodes.iter().find(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}")).style;
    (["t", "c", "b", "g"].map(|id| style(id).border), style("t").border_collapse == UiBorderCollapse::Collapse)
}

fn edges(top: f64, right: f64, bottom: f64, left: f64) -> UiEdges {
    UiEdges { left, top, right, bottom }
}

#[test]
fn a_table_s_rules_are_its_cells_borders() {
    let (none, all) = (edges(0.0, 0.0, 0.0, 0.0), edges(1.0, 1.0, 1.0, 1.0));
    assert_eq!(borders("", ""), ([none; 4], false));
    assert_eq!(borders("border=3", ""), ([edges(3.0, 3.0, 3.0, 3.0), all, none, none], false));
    assert_eq!(borders("rules=ALL", ""), ([none, all, none, none], true));
    assert_eq!(borders("rules=rows", "").0[1], edges(1.0, 0.0, 1.0, 0.0));
    assert_eq!(borders("rules=cols", "").0[1], edges(0.0, 1.0, 0.0, 1.0));
    assert_eq!(borders("rules=groups border=1", "").0, [all, none, edges(1.0, 0.0, 1.0, 0.0), edges(0.0, 1.0, 0.0, 1.0)]);
    assert_eq!(borders("rules=none border=1", ""), ([all, none, none, none], true));
    assert_eq!(borders("rules=some", ""), ([none; 4], false));
    // The page's own rules win.
    assert_eq!(borders("rules=all", "* { border: 0 none }"), ([none; 4], true));
}

#[test]
fn a_table_s_frame_is_the_sides_it_names() {
    let of = |frame: &str| borders(&format!("frame={frame} border=5"), "").0[0];
    assert_eq!(of("above"), edges(1.0, 0.0, 0.0, 0.0));
    assert_eq!(of("vsides"), edges(0.0, 1.0, 0.0, 1.0));
    assert_eq!(of("rhs"), edges(0.0, 1.0, 0.0, 0.0));
    assert_eq!(of("border"), edges(1.0, 1.0, 1.0, 1.0));
    assert_eq!(of("void"), edges(0.0, 0.0, 0.0, 0.0));
}

/// The borders the `border` attribute gives are shades of the text's colour, a table's as its cells' (Edge 159, by photo): the
/// lighter one on a table's top and a cell's bottom.
#[test]
fn a_tables_borders_are_shades_of_its_text() {
    let sides = |css: &str| {
        let html = format!("<!DOCTYPE html><style>{css}</style><table id=t border=1><tr><td id=c>x</table>");
        let p: CompiledPage = compile(&html, CompileOptions { viewport_width: 800.0, viewport_height: 600.0, best_effort: true, ..CompileOptions::default() });
        ["t", "c"].map(|id| {
            let node = p.tree.nodes.iter().find(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"));
            let sides = node.border_sides.as_ref().expect("two colours");
            (sides.top.rgba, sides.bottom.rgba)
        })
    };
    let (light, dark) = (0xA8A8A8FF, 0x545454FF);
    assert_eq!(sides(""), [(light, dark), (dark, light)]);
    assert_eq!(sides("body { color: #000 }"), [(light, dark), (dark, light)]);
    assert_eq!(sides("body { color: #fff }"), [(0xFFFFFFFF, 0xABABABFF), (0xABABABFF, 0xFFFFFFFF)]);
    assert_eq!(sides("td { border-color: red }")[1], (0xAB0000FF, 0xFF0000FF));
}
