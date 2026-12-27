//! A form control's own inline size (document ABI 49): a text field, a text area and a menu list are sized by their
//! `size`, `cols` or widest option, never by their value or placeholder, and their min-content width is nothing with a
//! percentage width (Blink `LayoutTextControl::ComputeIntrinsicLogicalWidths`, `LayoutMenuList`). The compiler sends
//! that as inline-size containment with the control's intrinsic width as its `contain-intrinsic-width`, and
//! `LF_UI_CONTAIN_COMPRESSIBLE` for the core's min-content (`flex::Style::compressible`); its height too where its content
//! does not make it (a text area, a menu list, a list box, a slider, a check box). Its `width` and `height` stay the page's.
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

/// A control whose content makes neither its width nor its height.
const SIZED: UiContain = UiContain(UiContain::Size.0 | UiContain::Compressible.0);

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
        assert_eq!(s.width, UiLength::Auto, "#{id}: what stretches it does");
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
    assert_eq!(area.contain, SIZED);
    assert_eq!(area.contain_intrinsic_width.unit, UiLengthUnit::Points);
    assert_eq!((area.width, area.height), (UiLength::Auto, UiLength::Auto));
    let wide = &node(&p, "wide").style;
    assert_eq!((wide.width, wide.contain), (UiLength::Percent(100.0), SIZED));
    // Two rows of its line.
    assert!(area.contain_intrinsic_height.value > 0.0);
    assert_eq!(wide.contain_intrinsic_height, area.contain_intrinsic_height);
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
    // Its widest option, 16 characters of 8 px, is its content box.
    assert_eq!((menu.width, menu.contain, menu.contain_intrinsic_width), (UiLength::Auto, SIZED, UiLength::Points(128.0)));
    let full = &node(&p, "full").style;
    assert_eq!((full.width, full.contain), (UiLength::Percent(100.0), SIZED));
    assert_eq!(full.contain_intrinsic_width, UiLength::Points(320.0));
}

#[test]
fn the_page_s_own_containment_wins() {
    let p = page(
        "input { font-size: 16px }",
        "<input id=own style=\"contain: inline-size; contain-intrinsic-width: 50px; width: 100%\">\
         <input id=both style=\"contain: size; contain-intrinsic-size: 40px 10px\">\
         <select id=empty style=\"contain: size\"><option>Sixteen letters.</option></select>",
    );
    let own = &node(&p, "own").style;
    assert_eq!((own.contain, own.contain_intrinsic_width), (CONTROL, UiLength::Points(50.0)));
    let both = &node(&p, "both").style;
    assert_eq!(both.contain, UiContain(UiContain::Size.0 | UiContain::Compressible.0));
    assert_eq!(both.contain_intrinsic_width, UiLength::Points(40.0));
    // Of a list, with the room of its arrow (Chromium 152: 102 px wide with its border for 100).
    let listed = page("", "<select id=list style=\"contain: size; contain-intrinsic-size: 100px 50px\"><option>Sixteen letters.</option></select>");
    let list = &node(&listed, "list").style;
    assert_eq!((list.contain_intrinsic_width, list.contain_intrinsic_height), (UiLength::Points(80.0), UiLength::Points(48.0)));
    // None of that room is left where the size given is 0 (WPT contain-intrinsic-size-032).
    let listed = page("select { padding: 0 }", "<select id=list style=\"contain: size; contain-intrinsic-size: 0px\"><option>a</option></select>");
    let list = &node(&listed, "list").style;
    assert_eq!((list.contain_intrinsic_width, list.contain_intrinsic_height), (UiLength::Points(0.0), UiLength::Points(0.0)));
    assert!([list.padding.left, list.padding.right, list.padding.top, list.padding.bottom].iter().all(|p| p.value == 0.0), "{:?}", list.padding);
    // Size-contained with no size of the page's: as if it had no option.
    let empty = &node(&p, "empty").style;
    assert_eq!((empty.contain, empty.contain_intrinsic_width), (SIZED, UiLength::Points(0.0)));
}

#[test]
fn other_boxes_and_controls_are_left_alone() {
    let p = page(
        "",
        "<button id=button style=\"width: 100%\">A button label far longer than the room</button>\
         <input id=submit type=submit value=Go><div id=div style=\"width: 100%\">A text</div>\
         <input id=vertical style=\"writing-mode: vertical-rl\">",
    );
    for id in ["button", "submit", "div", "vertical"] {
        assert_eq!(node(&p, id).style.contain, UiContain::None, "#{id}");
    }
    // On vertical lines its natural length is its height, and its width is its line's (Chromium 152: 21 by 153).
    let vertical = &node(&p, "vertical").style;
    assert_eq!((vertical.width.unit, vertical.height.unit), (UiLengthUnit::Auto, UiLengthUnit::Points));
}

#[test]
fn a_native_control_has_its_own_size_and_the_page_s_width() {
    let p = page(
        "",
        "<input id=check type=checkbox style=\"padding: 5px; border: 3px solid\"><input id=range type=range style=\"width: 100%\">\
         <input id=zoomed type=radio style=\"zoom: 2\">",
    );
    let check = &node(&p, "check").style;
    assert_eq!((check.width, check.height, check.contain), (UiLength::Auto, UiLength::Auto, SIZED));
    assert_eq!((check.contain_intrinsic_width, check.contain_intrinsic_height), (UiLength::Points(13.0), UiLength::Points(13.0)));
    assert_eq!((check.padding.left, check.border.left), (UiLength::Zero, 0.0), "the native one has neither");
    let zoomed = &node(&p, "zoomed").style;
    assert_eq!(zoomed.contain_intrinsic_width, UiLength::Points(26.0));
    let range = &node(&p, "range").style;
    assert_eq!((range.width, range.contain), (UiLength::Percent(100.0), SIZED));
    assert_eq!((range.contain_intrinsic_width, range.contain_intrinsic_height), (UiLength::Points(129.0), UiLength::Points(16.0)));
    // (A list box needs its font's metrics.)
    let p = compile(
        "<!doctype html><select id=list multiple style=\"width: 100%\"><option>One</option><option>Three</option></select>",
        CompileOptions { font_metrics: Some(Rc::new(|_, _| Some((8.0, 21.0)))), ..options() },
    );
    let list = &node(&p, "list").style;
    assert_eq!((list.width, list.height, list.contain), (UiLength::Percent(100.0), UiLength::Auto, SIZED));
    // Four rows of its options' height, 21 and their padding.
    assert_eq!(list.contain_intrinsic_height, UiLength::Points(4.0 * 22.0));
}

#[test]
fn a_number_field_of_a_known_range_is_as_wide_as_its_numbers() {
    let p = page(
        "input { font-size: 16px }",
        "<input id=plain type=number><input id=ranged type=number min=0 max=1000 size=40><input id=signed type=number min=-5 max=1 step=0.25>\
         <input id=any type=number min=0 max=10 step=any>",
    );
    // 8 a character and 35 beyond them, and the two buttons' 15.
    let width = |id: &str| node(&p, id).style.contain_intrinsic_width.value;
    assert_eq!((width("plain"), width("any")), (FIELD_20, FIELD_20));
    assert_eq!(width("ranged"), 8.0 * 4.0 + 35.0 + 15.0);
    assert_eq!(width("signed"), 8.0 * 5.0 + 35.0 + 15.0, "two before the point, two after it");
}

#[test]
fn a_control_that_is_a_block_is_as_wide_as_its_own_size() {
    let p = page(
        "input, select, textarea { display: block }",
        "<input id=field><select id=menu><option>a</option></select><textarea id=area></textarea><input id=wide style=\"width: 200px\">\
         <div style=\"display: flex\"><input id=item></div><input id=stretched style=\"justify-self: stretch\">",
    );
    for id in ["field", "menu", "area"] {
        assert_eq!(node(&p, id).style.width, UiLength::FitContent, "#{id}");
    }
    assert_eq!(node(&p, "wide").style.width, UiLength::Points(200.0));
    assert_eq!((node(&p, "item").style.width, node(&p, "stretched").style.width), (UiLength::Auto, UiLength::Auto));
}

#[test]
fn a_control_sized_by_its_content_has_no_size_of_its_own() {
    let options = || CompileOptions { font_metrics: Some(Rc::new(|_, _| Some((8.0, 21.0)))), ..options() };
    let body = "<input id=field size=40 value=abc><input id=number type=number min=0 max=1000><textarea id=area cols=50 rows=9>a\nb\n</textarea>\
                <textarea id=none></textarea><select id=menu><option>Four</option><option selected>Sixteen letters.</option></select>\
                <select id=list multiple><option>a</option><option>Three</option></select><select id=empty multiple></select>";
    let p = compile(&format!("<!doctype html><style>input, textarea, select {{ field-sizing: content }}</style>{body}"), options());
    let of = |id: &str| (node(&p, id).style.contain, node(&p, id).style.contain_intrinsic_width.value);
    for id in ["field", "number", "area"] {
        assert_eq!(node(&p, id).style.contain, UiContain::Compressible, "#{id}: its text sizes it");
    }
    // Only its height is its own: the option it shows makes its width.
    assert_eq!(node(&p, "menu").style.contain, UiContain(UiContain::BlockSize.0 | UiContain::Compressible.0));
    // As wide as its widest option, and as high as its options. (Its scrollbar's room is the core's to add: Edge 159,
    // `lilyframe-host/tests/list_box_width.rs`.)
    assert_eq!(of("list"), (CONTROL, 5.0 * 8.0 + 4.0));
    assert_eq!((of("empty").0, node(&p, "empty").style.contain_intrinsic_height.value), (SIZED, 4.0 * 22.0));
    // The line after the last newline, and the one of an empty text area, are there.
    let shown = |id: &str| node(&p, id).field.as_ref().unwrap().shown();
    assert_eq!((shown("area").as_str(), shown("none").as_str()), ("a\nb\n\u{200B}", "\u{200B}"));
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

/// On macOS a field's intrinsic width is Blink's there, from its face's metrics (`mac_field_char_widths`): `size` times
/// the advance of its `x` (rounded when that rounds it up) and room for one character as wide as its ascent, the whole
/// rounded up; a family Blink does not trust takes the width of its `0` and no such room. Values measured in Brave on
/// macOS (Chromium 158), from Arial at 13.333 px (an `x` of 6.665, an ascent of 12.07) and Georgia at 16 px (8.078,
/// 14.67), injected here so that the rule holds on any machine.
mod mac {
    use super::*;
    use lilyframe_compiler::compiler::Platform;

    /// (face, size) → (advance of `x`, advance of `0`, ascent).
    fn metrics(face: &str, size: f64) -> Option<(f64, f64, f64)> {
        let em = |x: f64, zero: f64, ascent: f64| Some((x * size, zero * size, ascent * size));
        match face {
            "arial" | "helvetica" | "courier" | "courier new" => em(0.4999, 0.556, 0.9053),
            "georgia" => em(0.50488, 0.6138, 0.9170),
            // A face named with a leading dot: macOS's internal faces.
            ".applesystemuifont" => em(0.5168, 0.6223, 0.9521),
            _ => None,
        }
    }

    fn platform(platforms: &str, css: &str, body: &str) -> CompiledPage {
        let options = CompileOptions {
            viewport_width: 800.0,
            viewport_height: 600.0,
            best_effort: true,
            states: true,
            platform: Some(Platform { platforms: platforms.into(), target: "native".into() }),
            text_width: Some(Rc::new(|face: &str, size: f64, text: &str| {
                let (x, zero, _) = metrics(face, size)?;
                Some(match text {
                    "x" => x,
                    "0" => zero,
                    _ => text.encode_utf16().count() as f64 * x,
                })
            })),
            font_ascent: Some(Rc::new(|face: &str, size: f64| metrics(face, size).map(|m| m.2))),
            ..CompileOptions::default()
        };
        compile(&format!("<!doctype html><html><head><style>{css}</style></head><body>{body}</body></html>"), options)
    }

    fn intrinsic(page: &CompiledPage, id: &str) -> f64 {
        let s = &node(page, id).style;
        assert!(s.contain == CONTROL || s.contain == SIZED, "#{id}");
        s.contain_intrinsic_width.value
    }

    #[test]
    fn a_field_is_size_x_advances_and_an_ascent_wide() {
        // Arial, 13.333 px: an `x` of 6.665 rounds up to 7; the ascent rounds to 12. Brave: 145, 40 and 12.
        let p = platform(
            "macos",
            "input { font: 13.333px Arial }",
            "<input id=twenty><input id=five size=5><input id=one size=1><input id=percent style=\"width: 100%\" size=5>",
        );
        assert_eq!(intrinsic(&p, "twenty"), 145.0, "7 × 20 + 12 − 7");
        assert_eq!(intrinsic(&p, "five"), 40.0);
        assert_eq!(intrinsic(&p, "one"), 12.0);
        assert_eq!(intrinsic(&p, "percent"), 40.0);
        assert_eq!(node(&p, "twenty").style.width, UiLength::Auto);
    }

    #[test]
    fn an_advance_that_rounds_down_is_kept_whole() {
        // Georgia, 16 px: an `x` of 8.078 stays 8.078 (rounding would shrink it); the whole is rounded up. Brave: 169, 48
        // and 15 (the ascent: nothing of the average is left over once).
        let p = platform("macos", "input { font: 16px Georgia }", "<input id=twenty><input id=five size=5><input id=one size=1>");
        assert_eq!(intrinsic(&p, "twenty"), 169.0, "ceil(8.078 × 20 + 15 − 8.078)");
        assert_eq!(intrinsic(&p, "five"), 48.0);
        assert_eq!(intrinsic(&p, "one"), 15.0);
    }

    #[test]
    fn an_untrusted_family_takes_its_zeros_and_no_room() {
        // Helvetica, 13.333 px: 20 zeros of 7.413. Brave: 149, 38 and 8. The first family only: `Arial, Helvetica` is
        // trusted (Brave: 145), `Courier, Arial` is not. In any case: Brave trusts a lower-case `helvetica` (145), but the
        // computed family here is in lower case already.
        let p = platform(
            "macos",
            "input { font-size: 13.333px } #h, #h5 { font-family: Helvetica } #lower { font-family: helvetica }\
             #second { font-family: Arial, Helvetica } #first { font-family: \"Courier\", Arial } #dot { font-family: \".AppleSystemUIFont\" }",
            "<input id=h><input id=h5 size=5><input id=lower><input id=second><input id=first><input id=dot>",
        );
        assert_eq!(intrinsic(&p, "h"), 149.0, "ceil(7.413 × 20)");
        assert_eq!(intrinsic(&p, "h5"), 38.0);
        assert_eq!(intrinsic(&p, "lower"), 149.0);
        assert_eq!(intrinsic(&p, "second"), 145.0);
        assert_eq!(intrinsic(&p, "first"), 149.0, "Courier's zeros (here Arial's metrics stand in for Courier's)");
        assert_eq!(intrinsic(&p, "dot"), (0.6223 * 13.333 * 20.0_f64).ceil(), "an internal face: its zeros");
    }

    #[test]
    fn a_text_area_is_cols_x_advances_and_a_scrollbar_wide() {
        // Brave: 156 (Arial, 13.333 px: 7 × 20 + 16) and 97 (Georgia, 16 px: ceil(8.078 × 10) + 16), though its
        // overlay scrollbar takes no room.
        let p = platform(
            "macos",
            "textarea { font: 13.333px Arial } #georgia { font: 16px Georgia }",
            "<textarea id=arial></textarea><textarea id=georgia cols=10></textarea>",
        );
        assert_eq!(intrinsic(&p, "arial"), 156.0);
        assert_eq!(intrinsic(&p, "georgia"), 97.0);
    }

    #[test]
    fn elsewhere_the_fixed_proportions_stay() {
        // Not macOS (Windows and Linux take other metrics, not measured here): 7 × 20 + 36 − 7 at 13.333 px.
        let p = platform("windows windows11", "input { font: 13.333px Arial }", "<input id=twenty>");
        assert_eq!(intrinsic(&p, "twenty"), 169.0);
        // An unknown face on macOS: the same.
        let p = platform("macos", "input { font: 13.333px Nowhere }", "<input id=twenty>");
        assert_eq!(intrinsic(&p, "twenty"), 169.0);
    }

    /// This Mac's own fonts, read from their files as the host reads them (`site::text_width`, `site::font_ascent`),
    /// give Brave's widths on this platform (the gap VS Code's Problems filter showed: 177 wide for Brave's 153).
    #[cfg(target_os = "macos")]
    #[test]
    fn this_mac_s_fonts_give_brave_s_widths() {
        use lilyframe_compiler::site;
        let options = CompileOptions {
            text_width: Some(Rc::new(site::text_width)),
            font_ascent: Some(Rc::new(site::font_ascent)),
            font_metrics: Some(Rc::new(site::font_metrics)),
            ..site::desktop_options(800.0, 600.0)
        };
        // (family, size, `size`, Brave's content width); a text area's `cols` in the second list.
        let fields = [
            ("Arial", 13.333, 20, 145.0),
            ("Arial", 13.333, 5, 40.0),
            ("Arial", 16.0, 20, 166.0),
            ("Verdana", 16.0, 20, 196.0),
            ("Verdana", 12.0, 5, 41.0),
            ("Georgia", 16.0, 20, 169.0),
            ("Courier New", 12.0, 20, 147.0),
            ("Menlo", 13.333, 20, 165.0),
            ("Helvetica", 13.333, 20, 149.0),
            ("Times", 16.0, 5, 40.0),
            ("Lucida Grande", 16.0, 20, 203.0),
            ("Trebuchet MS", 16.0, 20, 168.0),
        ];
        let areas = [("monospace", 13.333, 20, 177.0), ("Arial", 13.333, 10, 86.0), ("Verdana", 16.0, 20, 206.0), ("Courier", 16.0, 20, 209.0)];
        let mut body = String::new();
        let mut css = String::new();
        let installed = site::platform_families();
        let known = |family: &str| family == "monospace" || installed.contains(&family.to_lowercase());
        for (i, (family, size, n, _)) in fields.iter().enumerate().filter(|(_, f)| known(f.0)) {
            body += &format!("<input id=f{i} size={n}>");
            css += &format!("#f{i} {{ font: {size}px \"{family}\" }} ");
        }
        for (i, (family, size, n, _)) in areas.iter().enumerate().filter(|(_, a)| known(a.0)) {
            body += &format!("<textarea id=a{i} cols={n}></textarea>");
            let family = if *family == "monospace" { family.to_string() } else { format!("\"{family}\"") };
            css += &format!("#a{i} {{ font: {size}px {family} }} ");
        }
        let p = compile(&format!("<!doctype html><html><head><style>{css}</style></head><body>{body}</body></html>"), options);
        let mut checked = 0;
        for (i, (family, size, n, brave)) in fields.iter().enumerate().filter(|(_, f)| known(f.0)) {
            assert_eq!(intrinsic(&p, &format!("f{i}")), *brave, "{family} {size} px, size {n}");
            checked += 1;
        }
        for (i, (family, size, n, brave)) in areas.iter().enumerate().filter(|(_, a)| known(a.0)) {
            assert_eq!(intrinsic(&p, &format!("a{i}")), *brave, "{family} {size} px, {n} columns");
            checked += 1;
        }
        assert!(checked >= 10, "this Mac has the usual fonts ({checked} checked)");
    }

    /// Windows' own fonts, read from their files (`site::text_width`, `site::font_box_width`), give Edge 158's widths:
    /// `ceil(x × (size - 1) + box)`, the `x` rounded up when it rounds up (Tadpole's statement fields, `size=30` in
    /// Segoe UI at 12.5 px, were 257 wide for Edge's 226 with their padding and border: a line broke in three).
    #[cfg(windows)]
    #[test]
    fn this_windows_s_fonts_give_edge_s_widths() {
        use lilyframe_compiler::site;
        let options = CompileOptions {
            text_width: Some(Rc::new(site::text_width)),
            font_ascent: Some(Rc::new(site::font_ascent)),
            font_metrics: Some(Rc::new(site::font_metrics)),
            ..site::desktop_options(800.0, 600.0)
        };
        let installed = site::platform_families();
        // (family, size, `size`, Edge's content width), measured with no padding nor border.
        let fields = [
            ("Segoe UI", 12.5, 30, 206.0),
            ("Segoe UI", 16.0, 10, 108.0),
            ("Arial", 16.0, 10, 115.0),
            ("Arial", 12.5, 30, 215.0),
            ("Georgia", 12.5, 30, 201.0),
            ("Verdana", 12.0, 30, 231.0),
            ("Tahoma", 13.333, 1, 33.0),
            ("Consolas", 13.333, 30, 228.0),
            ("Courier New", 12.0, 10, 74.0),
            ("Calibri", 10.0, 30, 143.0),
            // Families Blink does not trust, which Windows has under another name; as they are written.
            ("Helvetica", 16.0, 20, 178.0),
            ("Helvetica", 13.333, 20, 149.0),
            ("Times", 16.0, 20, 160.0),
            ("Courier", 16.0, 20, 193.0),
            ("monaco", 16.0, 20, 194.0),
            ("Monaco", 16.0, 20, 160.0),
        ];
        let there = |family: &str| matches!(family, "Helvetica" | "Times" | "Courier" | "monaco" | "Monaco") || installed.contains(&family.to_lowercase());
        let (mut body, mut css) = (String::new(), String::new());
        for (i, (family, size, n, _)) in fields.iter().enumerate().filter(|(_, f)| there(f.0)) {
            body += &format!("<input id=f{i} size={n}>");
            css += &format!("#f{i} {{ font: {size}px \"{family}\" }} ");
        }
        let p = compile(&format!("<!doctype html><html><head><style>{css}</style></head><body>{body}</body></html>"), options);
        let mut checked = 0;
        for (i, (family, size, n, edge)) in fields.iter().enumerate().filter(|(_, f)| there(f.0)) {
            assert_eq!(intrinsic(&p, &format!("f{i}")), *edge, "{family} {size} px, size {n}");
            checked += 1;
        }
        assert!(checked >= 8, "this Windows has the usual fonts ({checked} checked)");
    }
}
