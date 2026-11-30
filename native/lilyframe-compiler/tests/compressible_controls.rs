//! A form control's own inline size (document ABI 49): a text field, a text area and a menu list are sized by their
//! `size`, `cols` or widest option, never by their value or placeholder, and their min-content width is nothing with a
//! percentage width (Blink `LayoutTextControl::ComputeIntrinsicLogicalWidths`, `LayoutMenuList`). The compiler sends
//! that as inline-size containment with the control's intrinsic width as its `contain-intrinsic-width`, and
//! `LF_UI_CONTAIN_COMPRESSIBLE` for the core's min-content (`flex::Style::compressible`).
//!
//! Seen in VS Code's Problems panel (VsCompiled): its filter, an `<input style="width: 100%">` in a `flex: 1` box, kept
//! its long placeholder's width as its automatic minimum and ran under the panel's icons; Chromium 158 shrinks it.
use std::rc::Rc;

use lilyframe_compiler::compiler::{compile, CompileOptions, CompiledPage};
use lilyframe_compiler::node::Node;
use lilyframe_compiler::ui::{UiContain, UiLength, UiLengthUnit};

fn options() -> CompileOptions {
    CompileOptions {
        viewport_width: 800.0,
        viewport_height: 600.0,
        best_effort: true,
        states: true,
        // 8 px a character: a menu list's widest option is measurable.
        text_width: Some(Rc::new(|_: &str, _: f64, text: &str| Some(text.encode_utf16().count() as f64 * 8.0))),
        ..CompileOptions::default()
    }
}

fn page(css: &str, body: &str) -> CompiledPage {
    compile(&format!("<!doctype html><html><head><style>{css}</style></head><body>{body}</body></html>"), options())
}

fn index(page: &CompiledPage, id: &str) -> usize {
    page.tree.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap_or_else(|| panic!("no #{id}"))
}

fn node<'a>(page: &'a CompiledPage, id: &str) -> &'a Node {
    &page.tree.nodes[index(page, id)]
}

const CONTROL: UiContain = UiContain(UiContain::InlineSize.0 | UiContain::Compressible.0);

/// At 16 px a text field's content box is `round(16 × 0.525) × size + round(16 × 2.7) − round(16 × 0.525)`: 8 × 20 +
/// 43 − 8 = 195 for the default 20, 75 for 5.
const FIELD_20: f64 = 195.0;
const FIELD_5: f64 = 75.0;

#[test]
fn a_text_field_s_intrinsic_width_is_its_size_s_not_its_text_s() {
    let long = "A placeholder far longer than the intrinsic width of any field of twenty characters";
    let p = page(
        "input, textarea { font-size: 16px }",
        &format!(
            "<input id=plain><input id=placeholder placeholder=\"{long}\"><input id=value value=\"{long}\">\
             <input id=five size=5 placeholder=\"{long}\"><input id=search type=search placeholder=\"{long}\">\
             <input id=number type=number placeholder=\"123456789012345678901234567890\">"
        ),
    );
    for id in ["plain", "placeholder", "value", "search", "number"] {
        let s = &node(&p, id).style;
        assert_eq!(s.contain, CONTROL, "#{id}: inline-size containment, compressible");
        assert_eq!(s.contain_intrinsic_width, UiLength::Points(FIELD_20), "#{id}: its size's width, not its text's");
        assert_eq!(s.width, UiLength::Points(FIELD_20), "#{id}: an auto width is the same (content-box)");
    }
    let five = &node(&p, "five").style;
    assert_eq!((five.contain, five.contain_intrinsic_width), (CONTROL, UiLength::Points(FIELD_5)));
}

#[test]
fn a_percentage_width_is_kept_and_the_field_is_compressible() {
    let p = page(
        "input { font-size: 16px }",
        "<input id=full style=\"width: 100%\" placeholder=\"Filter (e.g. text, **/*.ts, !**/node_modules/**)\">\
         <input id=calc style=\"width: calc(100% - 10px)\"><input id=fixed style=\"width: 300px\">\
         <input id=block style=\"display: block; width: 50%\" size=5>",
    );
    let full = &node(&p, "full").style;
    assert_eq!(full.width, UiLength::Percent(100.0));
    assert_eq!((full.contain, full.contain_intrinsic_width), (CONTROL, UiLength::Points(FIELD_20)));
    let calc = &node(&p, "calc").style;
    assert_eq!(calc.width.unit, UiLengthUnit::Calc);
    assert_eq!(calc.contain, CONTROL);
    // A fixed width is the field's own: the containment changes nothing there (its automatic minimum as a flex item
    // is its size's width, as Chromium's).
    let fixed = &node(&p, "fixed").style;
    assert_eq!((fixed.width, fixed.contain), (UiLength::Points(300.0), CONTROL));
    let block = &node(&p, "block").style;
    assert_eq!((block.contain, block.contain_intrinsic_width), (CONTROL, UiLength::Points(FIELD_5)));
}

#[test]
fn a_text_area_is_sized_by_its_columns() {
    let p = page(
        "textarea { font-size: 16px }",
        "<textarea id=area placeholder=\"A placeholder far longer than the intrinsic width of the text area, longer still\"></textarea>\
         <textarea id=wide cols=40 style=\"width: 100%\">A value far longer than the intrinsic width of the text area, longer still</textarea>",
    );
    let area = &node(&p, "area").style;
    assert_eq!(area.contain, CONTROL);
    assert_eq!(area.contain_intrinsic_width.unit, UiLengthUnit::Points);
    // Content-box: its auto width is its intrinsic width (its columns and its scrollbar's room).
    assert_eq!(area.width, area.contain_intrinsic_width);
    let wide = &node(&p, "wide").style;
    assert_eq!((wide.width, wide.contain), (UiLength::Percent(100.0), CONTROL));
    // Twice the columns: 20 more columns of 16 × 0.55 = 8.8 px.
    assert_eq!(wide.contain_intrinsic_width.value - area.contain_intrinsic_width.value, 176.0);
}

#[test]
fn a_menu_list_is_sized_by_its_widest_option() {
    let p = page(
        "",
        "<select id=menu><option>Four</option><option>Sixteen letters.</option></select>\
         <select id=full style=\"width: 100%\"><option>An option label far longer than the room</option></select>",
    );
    let menu = &node(&p, "menu").style;
    assert_eq!(menu.contain, CONTROL);
    let across = menu.padding.left.value + menu.padding.right.value + menu.border.left + menu.border.right;
    // Its widest option, 16 characters of 8 px, is its content box; its border box is that with its padding and border.
    assert_eq!(menu.contain_intrinsic_width, UiLength::Points((128.0 + across).ceil() - across));
    assert_eq!(menu.width, UiLength::Points((128.0 + across).ceil()));
    let full = &node(&p, "full").style;
    assert_eq!((full.width, full.contain), (UiLength::Percent(100.0), CONTROL));
    assert_eq!(full.contain_intrinsic_width, UiLength::Points((320.0 + across).ceil() - across));
}

#[test]
fn the_page_s_own_containment_wins() {
    let p = page(
        "input { font-size: 16px }",
        "<input id=own style=\"contain: inline-size; contain-intrinsic-width: 50px; width: 100%\">\
         <input id=both style=\"contain: size; contain-intrinsic-size: 40px 10px\">",
    );
    let own = &node(&p, "own").style;
    assert_eq!((own.contain, own.contain_intrinsic_width), (CONTROL, UiLength::Points(50.0)));
    let both = &node(&p, "both").style;
    assert_eq!(both.contain, UiContain(UiContain::Size.0 | UiContain::Compressible.0));
    assert_eq!(both.contain_intrinsic_width, UiLength::Points(40.0));
}

#[test]
fn other_boxes_and_controls_are_left_alone() {
    let p = page(
        "",
        "<button id=button style=\"width: 100%\">A button label far longer than the room</button>\
         <input id=check type=checkbox><input id=range type=range style=\"width: 100%\"><input id=submit type=submit value=Go>\
         <div id=div style=\"width: 100%\">A text</div>\
         <select id=list multiple style=\"width: 100%\"><option>One</option><option>Two</option></select>\
         <input id=vertical style=\"writing-mode: vertical-rl\">",
    );
    for id in ["button", "check", "range", "submit", "div", "list", "vertical"] {
        assert_eq!(node(&p, id).style.contain, UiContain::None, "#{id}");
    }
}

#[test]
fn a_restyled_field_keeps_its_intrinsic_width() {
    let mut p = page(
        "input { font-size: 16px } #field { width: 100% } #field:hover { width: 50% } #field:focus { border-color: red; padding: 0 9px }",
        "<input id=field placeholder=\"Filter (e.g. text, **/*.ts, !**/node_modules/**)\">",
    );
    let field = index(&p, "field");
    let (_, patched) = p.apply_states(Some(field), None, Some(field), true);
    assert!(patched.contains(&field), "the states restyle it");
    let s = &p.tree.nodes[field].style;
    assert_eq!(s.width, UiLength::Percent(50.0), "hovered");
    assert_eq!((s.contain, s.contain_intrinsic_width), (CONTROL, UiLength::Points(FIELD_20)), "hovered and focused");
}
